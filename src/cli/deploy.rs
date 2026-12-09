use std::collections::HashMap;
use std::path::{Path, PathBuf};

use clap::Args;

use crate::build::{self, BuildOptions};
use crate::cli::{perf, prompt};
use crate::config::{DeployTarget, SiteConfig};
use crate::deploy;
use crate::error::PageError;
use crate::output::human;
use crate::output::CommandOutput;

#[derive(Args)]
pub struct DeployArgs {
    /// Deploy target override (github-pages, cloudflare, netlify)
    #[arg(short, long)]
    pub target: Option<String>,

    /// Build before deploying
    #[arg(long, default_value = "true")]
    pub build: bool,

    /// Show what would be done without actually deploying
    #[arg(long)]
    pub dry_run: bool,

    /// Deploy to a preview/staging URL instead of production
    #[arg(long)]
    pub preview: bool,

    /// Override base_url for this deploy (e.g., `https://example.com`)
    #[arg(long)]
    pub base_url: Option<String>,

    /// Run guided deploy setup: create project, configure CI, set domain
    #[arg(long)]
    pub setup: bool,

    /// Set up a custom domain for deployment
    #[arg(long)]
    pub domain: Option<String>,

    /// Verify deployment after it completes
    #[arg(long)]
    pub verify: bool,

    /// Skip pre-flight checks
    #[arg(long)]
    pub skip_checks: bool,

    /// Skip auto-commit and push (overrides deploy.auto_commit)
    #[arg(long)]
    pub no_commit: bool,
}

pub(crate) const GITHUB_PAGES_NO_PREVIEW: &str = "GitHub Pages has no preview deploys: publishing from this branch (or with --preview) would replace the live site. Merge to main and deploy from there, or preview with `seite serve` (if your default branch is not main or master, deploy with --no-commit)";

pub fn run(args: &DeployArgs, site_filter: Option<&str>) -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;

    // Check for workspace context
    if let Some(ws_root) = crate::workspace::find_workspace_root(&cwd) {
        let ws_config =
            crate::workspace::WorkspaceConfig::load(&ws_root.join("seite-workspace.toml"))?;

        let opts = crate::workspace::deploy::WorkspaceDeployOptions {
            site_filter: site_filter.map(String::from),
            build: args.build,
            dry_run: args.dry_run,
            preview: args.preview,
            base_url: args.base_url.clone(),
            verify: args.verify,
            skip_checks: args.skip_checks,
            no_commit: args.no_commit,
        };

        return crate::workspace::deploy::deploy_workspace(&ws_config, &ws_root, &opts);
    }

    // Standalone mode
    if site_filter.is_some() {
        human::warning("--site flag ignored (not in a workspace)");
    }

    let config_path = PathBuf::from("seite.toml");
    let mut config = SiteConfig::load(&config_path)?;
    let mut paths = config.resolve_paths(&cwd);

    let target_str = resolve_target_str(args, &config);
    // `[deploy] target = "none"` ("decide later" at `seite init`): every mode
    // below needs a host, so ask for one instead of guessing.
    if target_str == DeployTarget::Undecided.as_str() {
        let message = if args.target.is_some() {
            "`none` isn't a host to deploy to. Pass `--target github-pages`, `cloudflare` or `netlify`.".to_string()
        } else {
            deploy::NO_DEPLOY_TARGET_HINT.to_string()
        };
        return Err(PageError::Deploy(message).into());
    }

    // --- Domain setup mode ---
    if let Some(ref domain) = args.domain {
        return run_domain_setup(domain, &target_str, &config, &config_path);
    }

    // --- Setup mode ---
    if args.setup {
        return run_setup(&target_str, &config, &paths, &config_path);
    }

    // Production vs preview (and the GitHub Pages refusal) is decided from
    // the current branch before anything is committed, pushed or uploaded.
    let plan = plan_deploy(args, &config, &paths.root);

    // --- Dry run ---
    if args.dry_run {
        return run_dry_run(&target_str, &config, &paths, args, &plan);
    }

    plan.refuse_github_pages_preview(&target_str)?;

    // --- Pre-flight checks with interactive recovery ---
    if !args.skip_checks {
        let checks = deploy::preflight(&config, &paths, &target_str);
        let all_passed = deploy::print_preflight(&checks);
        if !all_passed {
            // base_url warning is non-fatal if --base-url override is provided
            let only_base_url_failed = checks.iter().all(|c| c.passed || c.name == "Base URL");
            if only_base_url_failed && args.base_url.is_some() {
                human::info("base_url check overridden via --base-url flag");
            } else {
                // Try to interactively fix each failed check
                let unresolved =
                    run_interactive_recovery(&checks, &config, &paths, &target_str, &config_path)?;

                if !unresolved.is_empty() {
                    // Some checks still failing — check if it's only base_url
                    let only_base_url = unresolved.iter().all(|name| name == "Base URL");
                    if only_base_url {
                        human::warning(
                            "Deploying with localhost base_url. Use --base-url to override.",
                        );
                        // Must be decided before auto-commit/push, build and upload.
                        let cont = prompt::confirm_or_fail(
                            "Deploy with a localhost base_url anyway?",
                            true,
                            "deploy with a localhost base_url, or pass --base-url",
                        )?;
                        if !cont {
                            return Err(PageError::Deploy(
                                "base_url points at localhost — set it in seite.toml or pass --base-url"
                                    .into(),
                            )
                            .into());
                        }
                    } else {
                        crate::human_println!();
                        human::error("Some pre-flight checks could not be resolved:");
                        for name in &unresolved {
                            human::info(&format!("  - {name}"));
                        }
                        // --yes applies fixes but must not upload protected
                        // files to a project that can fail open; only a human
                        // answer or --skip-checks may accept that risk.
                        if prompt::assume_yes()
                            && unresolved.iter().any(|n| n == deploy::FAIL_CLOSED_CHECK)
                        {
                            return Err(PageError::Deploy(format!(
                                "'{}' is unresolved — --yes never deploys protected content to a project that may fail open. Fix it above, or pass --skip-checks to override",
                                deploy::FAIL_CLOSED_CHECK
                            ))
                            .into());
                        }
                        // Must be decided before auto-commit/push, build and upload.
                        let cont = prompt::confirm_or_fail(
                            "Continue deploying anyway?",
                            false,
                            "deploy despite failed pre-flight checks, or pass --skip-checks",
                        )?;
                        if !cont {
                            return Err(PageError::Deploy(
                                "pre-flight checks failed — fix the issues above before deploying"
                                    .into(),
                            )
                            .into());
                        }
                    }
                }

                // Reload config in case it was updated (e.g., base_url fix, project creation)
                if let Ok(reloaded) = SiteConfig::load(&config_path) {
                    paths = reloaded.resolve_paths(&std::env::current_dir()?);
                    config = reloaded;
                }
            }
        }
    }

    // Pre-flight fixes can change the repository (e.g. `git init`) or the
    // config: decide again, still before committing or pushing anything.
    let plan = plan_deploy(args, &config, &paths.root);
    plan.refuse_github_pages_preview(&target_str)?;
    if plan.auto_preview {
        if let Some(ref branch) = plan.branch {
            human::info(&format!("On branch '{branch}' — deploying as preview"));
        }
    }
    let preview = plan.preview;

    // --- Auto-commit and push ---
    if let Some(ref reason) = plan.commit_skipped {
        human::warning(&format!("Auto-commit skipped: {reason}"));
    } else if plan.commit_and_push {
        match deploy::auto_commit_and_push(&paths) {
            Ok(result) => {
                if result.committed {
                    human::success(&format!("Committed and pushed to {}", result.branch));
                } else {
                    human::info(&format!(
                        "No uncommitted changes, pushed to {}",
                        result.branch
                    ));
                }
            }
            Err(e) => {
                human::warning(&format!("Auto-commit skipped: {e}"));
            }
        }
    }

    // --- Resolve base_url for this deploy ---
    let deploy_base_url = deploy::resolve_deploy_base_url(&config, args.base_url.as_deref());

    // --- Build ---
    if args.build {
        human::info("Building site...");
        // If base_url override is specified, we need to temporarily update the config
        let build_config = if args.base_url.is_some() {
            let mut c = config.clone();
            c.site.base_url = deploy_base_url.clone();
            c
        } else {
            config.clone()
        };
        let opts = BuildOptions {
            include_drafts: false,
            incremental: false,
        };
        let result = build::build_site(&build_config, &paths, &opts)?;
        human::success(&result.stats.human_display());
    }

    // --- Deploy ---
    let deploy_url = match target_str.as_str() {
        "github-pages" => {
            human::info("Deploying to GitHub Pages...");
            deploy::deploy_github_pages(&config, &paths, config.deploy.repo.as_deref())?;
            // Infer the deploy URL from base_url or repo
            Some(deploy_base_url.clone())
        }
        "cloudflare" => {
            human::info(if preview {
                "Deploying preview to Cloudflare Pages..."
            } else {
                "Deploying to Cloudflare Pages..."
            });
            let project = resolve_cloudflare_project(&config, &paths)?;
            deploy::deploy_cloudflare(&paths, &project, preview)?
        }
        "netlify" => {
            human::info(if preview {
                "Deploying preview to Netlify..."
            } else {
                "Deploying to Netlify..."
            });
            deploy::deploy_netlify(&paths, config.deploy.project.as_deref(), preview)?
        }
        other => {
            return Err(PageError::Deploy(format!(
                "unknown deploy target: '{other}'. Valid targets: github-pages, cloudflare, netlify"
            ))
            .into());
        }
    };

    if preview {
        if let Some(ref url) = deploy_url {
            human::success(&format!("Preview deployed: {url}"));
        } else {
            human::success("Preview deployed (check CLI output above for URL)");
        }
    } else {
        human::success("Deployed successfully");
        if let Some(ref url) = deploy_url {
            human::info(&format!("Live at: {url}"));
        }
    }

    // --- Deploy subdomain collections ---
    // A subdomain that didn't deploy fails the command (after the rest ran):
    // it may hold password-protected content that is now out of date.
    let mut subdomain_failures: Vec<String> = Vec::new();
    for collection in config.subdomain_collections() {
        let subdomain = collection.subdomain.as_ref().unwrap();
        let subdomain_output = paths.subdomain_output(&collection.name);

        if !subdomain_output.exists() {
            human::warning(&format!(
                "Subdomain output for '{subdomain}' not found at {} — skipping",
                subdomain_output.display()
            ));
            subdomain_failures.push(format!("{subdomain}: no build output"));
            continue;
        }

        let sub_url = config.subdomain_base_url(collection);
        human::info(&format!("Deploying subdomain: {sub_url}"));

        let mut sub_paths = paths.clone();
        sub_paths.output = subdomain_output;

        match target_str.as_str() {
            "github-pages" => {
                human::warning(&format!(
                    "GitHub Pages does not support per-collection subdomains. \
                     Skipping deploy for '{subdomain}'. Consider Cloudflare Pages or Netlify."
                ));
            }
            "cloudflare" => {
                let project = collection
                    .deploy_project
                    .as_deref()
                    .or(config.deploy.project.as_deref());
                if let Some(proj) = project {
                    match deploy::deploy_cloudflare(&sub_paths, proj, preview) {
                        Ok(Some(url)) => human::success(&format!("  Subdomain deployed: {url}")),
                        Ok(None) => human::success(&format!("  Subdomain '{subdomain}' deployed")),
                        Err(e) => {
                            human::error(&format!("  Subdomain '{subdomain}' deploy failed: {e}"));
                            subdomain_failures.push(format!("{subdomain}: {e}"));
                        }
                    }
                } else {
                    human::warning(&format!(
                        "No deploy_project for subdomain '{subdomain}'. \
                         Set deploy_project on the collection or deploy.project globally."
                    ));
                    subdomain_failures.push(format!("{subdomain}: no deploy_project"));
                }
            }
            "netlify" => {
                let project = collection
                    .deploy_project
                    .as_deref()
                    .or(config.deploy.project.as_deref());
                match deploy::deploy_netlify(&sub_paths, project, preview) {
                    Ok(Some(url)) => human::success(&format!("  Subdomain deployed: {url}")),
                    Ok(None) => human::success(&format!("  Subdomain '{subdomain}' deployed")),
                    Err(e) => {
                        human::error(&format!("  Subdomain '{subdomain}' deploy failed: {e}"));
                        subdomain_failures.push(format!("{subdomain}: {e}"));
                    }
                }
            }
            _ => {}
        }
    }

    // --- Post-deploy verification ---
    if args.verify || !preview {
        // Auto-verify on production deploys, skip on preview unless --verify
        if let Some(ref url) = deploy_url {
            if !preview || args.verify {
                human::info("Verifying deployment...");
                let results = deploy::verify_deployment(url);
                deploy::print_verification(&results);
            }
        }
    }

    // --- Auto PageSpeed audit on production deploys ---
    if !preview {
        if let Some(ref url) = deploy_url {
            perf::run_for_deploy(url);
        }
    }

    crate::output::json::set_data(serde_json::json!({
        "target": target_str,
        "url": deploy_url,
        "preview": preview,
        "mode": if preview { "preview" } else { "production" },
        "dry_run": false,
        "branch": plan.branch,
        "auto_preview": plan.auto_preview,
        "commit_and_push": plan.commit_and_push,
        "subdomain_failures": subdomain_failures,
    }));
    if !subdomain_failures.is_empty() {
        return Err(PageError::Deploy(format!(
            "{} subdomain deploy(s) failed: {}",
            subdomain_failures.len(),
            subdomain_failures.join("; ")
        ))
        .into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Subcommand handlers
// ---------------------------------------------------------------------------

fn run_domain_setup(
    domain: &str,
    target_str: &str,
    config: &SiteConfig,
    config_path: &Path,
) -> anyhow::Result<()> {
    let target = match target_str {
        "github-pages" => DeployTarget::GithubPages,
        "cloudflare" => DeployTarget::Cloudflare,
        "netlify" => DeployTarget::Netlify,
        other => {
            return Err(PageError::Deploy(format!("unknown target: {other}")).into());
        }
    };

    // Strip protocol for the domain field (store just the domain)
    let clean_domain = domain
        .strip_prefix("https://")
        .or_else(|| domain.strip_prefix("http://"))
        .unwrap_or(domain)
        .trim_end_matches('/');

    let setup = deploy::domain_setup_instructions(clean_domain, &target, config);
    deploy::print_domain_setup(&setup);

    // Update seite.toml with base_url and deploy.domain
    let new_base_url = if domain.starts_with("http") {
        domain.to_string()
    } else {
        format!("https://{domain}")
    };

    let mut updates = HashMap::new();
    updates.insert("base_url".to_string(), new_base_url.clone());
    updates.insert("domain".to_string(), clean_domain.to_string());
    deploy::update_deploy_config(config_path, &updates)?;
    human::success(&format!(
        "Updated base_url to '{new_base_url}' and deploy.domain to '{clean_domain}' in seite.toml"
    ));

    // Offer to attach the domain to the platform
    match target {
        DeployTarget::Cloudflare => {
            if let Some(ref project) = config.deploy.project {
                let attach = confirm_side_effect(&format!(
                    "Attach '{clean_domain}' to Cloudflare Pages project '{project}'?"
                ));
                if attach {
                    match deploy::cloudflare_attach_domain(project, clean_domain) {
                        Ok(true) => human::success(&format!(
                            "Domain '{clean_domain}' attached to project '{project}'"
                        )),
                        Ok(false) => human::warning(
                            "Could not attach domain — add it manually in the Cloudflare dashboard",
                        ),
                        Err(e) => human::warning(&format!(
                            "API call failed: {e} — add the domain manually"
                        )),
                    }
                }
            } else {
                human::info(
                    "Set deploy.project in seite.toml to enable automatic domain attachment",
                );
            }
        }
        DeployTarget::Netlify => {
            let paths = config.resolve_paths(&std::env::current_dir()?);
            let attach = confirm_side_effect(&format!("Add '{clean_domain}' to Netlify site?"));
            if attach {
                match deploy::netlify_add_domain(&paths, clean_domain) {
                    Ok(true) => {
                        human::success(&format!("Domain '{clean_domain}' added to Netlify site"))
                    }
                    Ok(false) => {
                        human::warning("Could not add domain — run `netlify domains:add` manually")
                    }
                    Err(e) => human::warning(&format!("Failed: {e}")),
                }
            }
        }
        DeployTarget::GithubPages => {
            human::info("CNAME file will be auto-generated during deploy");
        }
        // `run` refuses `none` before domain setup.
        DeployTarget::Undecided => {}
    }

    Ok(())
}

fn run_setup(
    target_str: &str,
    config: &SiteConfig,
    paths: &crate::config::ResolvedPaths,
    config_path: &Path,
) -> anyhow::Result<()> {
    human::header(&format!("Setting up deployment for {target_str}"));

    let mut config_updates = HashMap::new();
    config_updates.insert("target".to_string(), target_str.to_string());

    match target_str {
        "github-pages" => {
            // `gh repo create` makes a public repository: only a human
            // answer creates it, never --yes or a non-TTY run.
            let confirm_public_repo = |name: &str| {
                !prompt::assume_yes()
                    && prompt::is_interactive()
                    && prompt::confirm(
                        &format!(
                            "Create a PUBLIC GitHub repository '{name}' and push this site's source to it?"
                        ),
                        false,
                    )
                    .unwrap_or(false)
            };
            deploy::deploy_init_github_pages(paths, &confirm_public_repo)?;

            // Generate workflow
            let workflow_dir = paths.root.join(".github/workflows");
            crate::safe_fs::create_dir_all(&paths.root, &workflow_dir)?;
            let workflow = deploy::generate_github_actions_workflow(config);
            crate::safe_fs::write(&paths.root, &workflow_dir.join("deploy.yml"), &workflow)?;
            human::success("Created .github/workflows/deploy.yml");
        }
        "cloudflare" => {
            let project = deploy::deploy_init_cloudflare(paths, config.deploy.project.as_deref())?;
            config_updates.insert("project".to_string(), project.clone());

            // Generate workflow
            let workflow_dir = paths.root.join(".github/workflows");
            crate::safe_fs::create_dir_all(&paths.root, &workflow_dir)?;
            // The workflow deploys to the project just set up (written to
            // seite.toml below), not to a placeholder.
            let mut workflow_config = config.clone();
            workflow_config.deploy.project = Some(project.clone());
            let workflow = deploy::generate_cloudflare_workflow(&workflow_config);
            crate::safe_fs::write(&paths.root, &workflow_dir.join("deploy.yml"), &workflow)?;
            human::success("Created .github/workflows/deploy.yml");

            human::info("Set these GitHub secrets for CI:");
            human::info("  CLOUDFLARE_API_TOKEN  — create at https://dash.cloudflare.com/profile/api-tokens");
            human::info("  CLOUDFLARE_ACCOUNT_ID — found in your Cloudflare dashboard");
        }
        "netlify" => {
            let site_name = deploy::deploy_init_netlify(paths)?;
            config_updates.insert("project".to_string(), site_name);

            // Generate netlify.toml
            let netlify_config = deploy::generate_netlify_config(config);
            crate::safe_fs::write(
                &paths.root,
                &paths.root.join("netlify.toml"),
                &netlify_config,
            )?;
            human::success("Created netlify.toml");
            // No GitHub Actions workflow: Netlify's git builds run
            // netlify.toml, and a workflow as well would deploy twice.
            human::info(
                "Link the repository in Netlify to build netlify.toml on every push, or deploy from here with `seite deploy` (https://seite.sh/docs/deployment#netlify)",
            );
        }
        other => {
            return Err(PageError::Deploy(format!(
                "unknown deploy target: '{other}'. Valid targets: github-pages, cloudflare, netlify"
            ))
            .into());
        }
    }

    // Update seite.toml
    deploy::update_deploy_config(config_path, &config_updates)?;
    human::success("Updated seite.toml with deploy configuration");

    // Auto-create projects for subdomain collections
    let subdomain_collections = config.subdomain_collections();
    if !subdomain_collections.is_empty() {
        let main_project = config_updates.get("project").cloned().unwrap_or_else(|| {
            paths
                .root
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("my-site")
                .to_string()
        });

        match target_str {
            "github-pages" => {
                human::warning("GitHub Pages does not support per-collection subdomain deploys.");
                human::info("Consider using Cloudflare Pages or Netlify for subdomain support.");
            }
            "cloudflare" => {
                crate::human_println!();
                human::header("Setting up subdomain deploy projects");
                for collection in &subdomain_collections {
                    let subdomain = collection.subdomain.as_ref().unwrap();
                    let project_name = format!("{main_project}-{subdomain}");
                    if let Ok(name) = deploy::deploy_init_cloudflare_project(&project_name) {
                        deploy::update_collection_deploy_project(
                            config_path,
                            &collection.name,
                            &name,
                        )?;
                        human::success(&format!(
                            "Collection '{}' → Cloudflare project '{name}'",
                            collection.name
                        ));
                    }
                }
            }
            "netlify" => {
                crate::human_println!();
                human::header("Setting up subdomain deploy projects");
                for collection in &subdomain_collections {
                    let subdomain = collection.subdomain.as_ref().unwrap();
                    let project_name = format!("{main_project}-{subdomain}");
                    if let Ok(name) = deploy::deploy_init_netlify_project(&project_name) {
                        deploy::update_collection_deploy_project(
                            config_path,
                            &collection.name,
                            &name,
                        )?;
                        human::success(&format!(
                            "Collection '{}' → Netlify site '{name}'",
                            collection.name
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    // Password-protected projects must fail closed, or Cloudflare serves the
    // protected static files without the Worker once the free Workers request
    // quota runs out.
    if target_str == "cloudflare" && !config.password_access_groups().is_empty() {
        crate::human_println!();
        human::header("Securing password-protected projects");
        let updated = SiteConfig::load(config_path).unwrap_or_else(|_| config.clone());
        let projects = deploy::protected_cloudflare_projects(&updated, paths);
        if projects.is_empty() {
            human::warning(
                "Could not determine which Cloudflare Pages projects hold protected content.",
            );
            for line in deploy::fail_closed_manual_instructions(&projects) {
                human::info(&format!("  {line}"));
            }
        }
        // Setup files written above (such as a GitHub Actions workflow) upload
        // with wrangler directly and never run the pre-flight check, so a
        // project that may fail open must fail setup, not just warn.
        if projects.is_empty() || !deploy::ensure_fail_closed(&projects) {
            return Err(PageError::Deploy(
                "password-protected Cloudflare Pages projects are not confirmed to fail closed. Files created above (such as .github/workflows/deploy.yml) would upload protected content to a project that may fail open. Set Fail closed as shown above, then re-run `seite deploy --setup`".into(),
            )
            .into());
        }
    }

    // Offer contact form setup if not already configured
    if config.contact.is_none() {
        crate::human_println!();
        // Optional extra: only offered to a human at a terminal.
        let add_contact = prompt::is_interactive()
            && prompt::confirm("Would you like to add a contact form?", false)?;
        if add_contact {
            let setup_args = crate::cli::contact::SetupArgs {
                provider: None,
                endpoint: None,
                region: None,
                redirect: None,
                subject: None,
            };
            let contact = crate::cli::contact::prompt_contact_config(&setup_args, config)?;

            // Write [contact] section to seite.toml
            let contents = std::fs::read_to_string(config_path)?;
            let mut doc: toml::Table = contents
                .parse()
                .map_err(|e: toml::de::Error| anyhow::anyhow!("failed to parse seite.toml: {e}"))?;
            let contact_value = toml::Value::try_from(&contact)?;
            doc.insert("contact".to_string(), contact_value);
            let new_contents = toml::to_string_pretty(&doc)?;
            let site_root = config_path.parent().unwrap_or(Path::new("."));
            crate::safe_fs::write(site_root, config_path, new_contents)?;
            human::success("Added [contact] section to seite.toml");
        }
    }

    crate::human_println!();
    human::info("Setup complete. Next steps:");
    human::info("  1. Set your production URL:  seite deploy --domain example.com");
    human::info("  2. Deploy:                   seite deploy");

    Ok(())
}

fn run_dry_run(
    target_str: &str,
    config: &SiteConfig,
    paths: &crate::config::ResolvedPaths,
    args: &DeployArgs,
    plan: &DeployPlan,
) -> anyhow::Result<()> {
    human::info(&format!("Dry run: would deploy to {target_str}"));

    // Run pre-flight checks even in dry-run
    let checks = deploy::preflight(config, paths, target_str);
    deploy::print_preflight(&checks);
    crate::output::json::set_data(serde_json::json!({
        "target": target_str,
        "dry_run": true,
        "preview": plan.preview,
        "mode": if plan.preview { "preview" } else { "production" },
        "branch": plan.branch,
        "auto_preview": plan.auto_preview,
        "commit_and_push": plan.commit_and_push,
        "output_dir": paths.output.display().to_string(),
        "checks": checks
            .iter()
            .map(|c| serde_json::json!({ "name": c.name, "passed": c.passed, "message": c.message }))
            .collect::<Vec<_>>(),
    }));

    // The real deploy would refuse here, before committing or pushing.
    plan.refuse_github_pages_preview(target_str)?;

    if let Some(ref branch) = plan.branch {
        human::info(&format!(
            "  Source branch: {branch}{}",
            if plan.auto_preview {
                " (not main/master: deploys as a preview)"
            } else {
                ""
            }
        ));
    }
    if plan.commit_and_push {
        human::info(&format!(
            "  Git: would commit all changes and push {}",
            plan.branch.as_deref().unwrap_or("the current branch")
        ));
    } else if let Some(ref reason) = plan.commit_skipped {
        human::info(&format!("  Git: auto-commit would be skipped ({reason})"));
    } else {
        human::info("  Git: no commit or push (--no-commit or deploy.auto_commit = false)");
    }

    match target_str {
        "github-pages" => {
            let repo_url = config
                .deploy
                .repo
                .as_deref()
                .unwrap_or("(auto-detect from git remote)");
            human::info(&format!("  Repository: {repo_url}"));
            human::info(&format!("  Output dir: {}", paths.output.display()));
            human::info("  Publish branch: gh-pages (force push)");
            human::info("  Mode: production");
            human::info("  Files: .nojekyll (auto-generated)");
            if let Some(domain) = deploy::extract_custom_domain(&config.site.base_url) {
                if !domain.ends_with(".github.io")
                    && !domain.contains("localhost")
                    && !domain.contains("127.0.0.1")
                {
                    human::info(&format!("  CNAME: {domain} (auto-generated)"));
                }
            }
        }
        "cloudflare" => {
            let detected = deploy::detect_cloudflare_project(paths);
            let project = config
                .deploy
                .project
                .as_deref()
                .or(detected.as_deref())
                .unwrap_or("(not configured — set deploy.project in seite.toml)");
            human::info(&format!("  Project: {project}"));
            human::info(&format!("  Output dir: {}", paths.output.display()));
            if plan.preview {
                human::info("  Mode: preview (non-production)");
            } else {
                human::info("  Mode: production");
            }
        }
        "netlify" => {
            let site_id = config
                .deploy
                .project
                .as_deref()
                .unwrap_or("(auto-detect or set deploy.project in seite.toml)");
            human::info(&format!("  Site ID/name: {site_id}"));
            human::info(&format!("  Output dir: {}", paths.output.display()));
            if plan.preview {
                human::info("  Mode: preview (draft deploy)");
            } else {
                human::info("  Mode: production");
            }
        }
        other => {
            return Err(PageError::Deploy(format!(
                "unknown deploy target: '{other}'. Valid targets: github-pages, cloudflare, netlify"
            ))
            .into());
        }
    }

    if let Some(ref base_url) = args.base_url {
        human::info(&format!("  Base URL override: {base_url}"));
    }

    // Show subdomain deploy plan
    let subdomain_collections = config.subdomain_collections();
    if !subdomain_collections.is_empty() {
        crate::human_println!();
        human::info("Subdomain deploys:");
        for c in &subdomain_collections {
            let subdomain_url = config.subdomain_base_url(c);
            let subdomain_output = paths.subdomain_output(&c.name);
            let project = c
                .deploy_project
                .as_deref()
                .or(config.deploy.project.as_deref())
                .unwrap_or("(not configured)");
            human::info(&format!("  {subdomain_url}:"));
            human::info(&format!("    Output: {}", subdomain_output.display()));
            human::info(&format!("    Project: {project}"));
            if target_str == "github-pages" {
                human::warning(
                    "    GitHub Pages does not support per-collection subdomains. \
                     Consider Cloudflare Pages or Netlify.",
                );
            }
        }
    }

    human::success("Dry run complete (no changes made)");
    Ok(())
}

// ---------------------------------------------------------------------------
// Deploy plan
// ---------------------------------------------------------------------------

/// What `seite deploy` will do, decided from the config, the flags and the
/// current branch before anything is committed, pushed, built or uploaded.
/// `--dry-run` reports the same plan.
struct DeployPlan {
    /// The checked-out branch (`None` outside a git repository).
    branch: Option<String>,
    /// Deploy as a preview (`--preview`, or a non-main branch with auto-commit).
    preview: bool,
    /// `preview` was turned on because the branch is not main/master.
    auto_preview: bool,
    /// Commit all changes and push the branch before deploying.
    commit_and_push: bool,
    /// Why auto-commit is on but cannot run (e.g. not a git repository).
    commit_skipped: Option<String>,
}

impl DeployPlan {
    /// GitHub Pages has one site per repository: a "preview" would
    /// force-push the branch's build to the live gh-pages site.
    fn refuse_github_pages_preview(&self, target: &str) -> anyhow::Result<()> {
        if self.preview && target == "github-pages" {
            return Err(PageError::Deploy(GITHUB_PAGES_NO_PREVIEW.into()).into());
        }
        Ok(())
    }
}

fn plan_deploy(args: &DeployArgs, config: &SiteConfig, root: &Path) -> DeployPlan {
    let wants_commit = config.deploy.auto_commit && !args.no_commit;
    let mut plan = DeployPlan {
        branch: None,
        preview: args.preview,
        auto_preview: false,
        commit_and_push: false,
        commit_skipped: None,
    };
    match deploy::current_branch(root) {
        Ok((branch, is_main)) => {
            // Non-main branches deploy as previews when seite commits and
            // pushes them (`--no-commit` deploys the working tree as asked).
            if wants_commit && !is_main && !args.preview {
                plan.preview = true;
                plan.auto_preview = true;
            }
            plan.commit_and_push = wants_commit;
            plan.branch = Some(branch);
        }
        Err(e) => {
            if wants_commit {
                plan.commit_skipped = Some(e.to_string());
            }
        }
    }
    plan
}

// ---------------------------------------------------------------------------
// Interactive recovery
// ---------------------------------------------------------------------------

/// Why the "Git remote" auto-fix (`gh repo create`) must not run.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RepoCreationBlocked {
    /// `--yes` or a non-TTY run: nobody was asked.
    NotAsked,
    /// GitHub Pages from a branch other than main/master.
    WrongBranch(String),
}

impl RepoCreationBlocked {
    fn message(&self) -> String {
        match self {
            Self::NotAsked => "Not creating a GitHub repository without asking (it would be public): create it yourself, or run `seite deploy` without --yes".into(),
            Self::WrongBranch(branch) => format!(
                "Not creating a GitHub repository from branch '{branch}': GitHub Pages deploys only from main or master"
            ),
        }
    }
}

/// Creating a public GitHub repository publishes the site's source: only a
/// human answer does that, never `--yes` or a non-TTY run, and not from a
/// branch GitHub Pages would refuse to deploy. `branch` yields the current
/// branch and whether it is main/master (`None` outside a git repository);
/// it is only consulted for GitHub Pages.
fn repo_creation_blocked(
    target: &str,
    assume_yes: bool,
    interactive: bool,
    branch: impl FnOnce() -> Option<(String, bool)>,
) -> Option<RepoCreationBlocked> {
    if assume_yes || !interactive {
        return Some(RepoCreationBlocked::NotAsked);
    }
    if target == "github-pages" {
        if let Some((branch, false)) = branch() {
            return Some(RepoCreationBlocked::WrongBranch(branch));
        }
    }
    None
}

/// For each failed pre-flight check, offer the user an auto-fix or show manual instructions.
/// Returns a list of check names that are still unresolved after the recovery loop.
fn run_interactive_recovery(
    checks: &[deploy::PreflightCheck],
    config: &SiteConfig,
    paths: &crate::config::ResolvedPaths,
    target: &str,
    config_path: &std::path::Path,
) -> anyhow::Result<Vec<String>> {
    let mut unresolved = Vec::new();

    crate::human_println!();
    for check in checks {
        if check.passed {
            continue;
        }

        if check.name == "Git remote" {
            let branch = || deploy::current_branch(&paths.root).ok();
            match repo_creation_blocked(
                target,
                prompt::assume_yes(),
                prompt::is_interactive(),
                branch,
            ) {
                Some(blocked @ RepoCreationBlocked::NotAsked) => {
                    human::info(&blocked.message());
                    if let Some(fix) = deploy::try_fix_check(check, paths, target) {
                        print_manual_instructions(&fix.manual_instructions);
                    }
                    unresolved.push(check.name.clone());
                    continue;
                }
                Some(blocked @ RepoCreationBlocked::WrongBranch(_)) => {
                    human::info(&blocked.message());
                    unresolved.push(check.name.clone());
                    continue;
                }
                None => {}
            }
        }
        let fix = deploy::try_fix_check(check, paths, target);
        match fix {
            Some(fix_action) if !fix_action.prompt.is_empty() => {
                // We have an auto-fix available — ask the user
                // Auto-fixes have side effects (installs, git init, project
                // creation): only run them when a human agrees or --yes is set.
                let do_fix = if prompt::is_interactive() || prompt::assume_yes() {
                    prompt::confirm(&fix_action.prompt, true).unwrap_or(false)
                } else {
                    human::info(&format!(
                        "Skipping auto-fix for '{}' (not interactive; pass --yes to apply fixes)",
                        check.name
                    ));
                    false
                };

                if do_fix {
                    match deploy::execute_fix(&check.name, paths, config, config_path) {
                        Ok(true) => {
                            // Verify the fix worked
                            let recheck = deploy::recheck(&check.name, config, paths, target);
                            if recheck.passed {
                                crate::human_println!(
                                    "  {} {}: {}",
                                    console::style("✓").green(),
                                    recheck.name,
                                    recheck.message
                                );
                            } else {
                                crate::human_println!(
                                    "  {} {}: {}",
                                    console::style("✗").red(),
                                    recheck.name,
                                    recheck.message
                                );
                                unresolved.push(check.name.clone());
                            }
                        }
                        Ok(false) => {
                            human::warning(&format!("Could not fix: {}", check.name));
                            print_manual_instructions(&fix_action.manual_instructions);
                            unresolved.push(check.name.clone());
                        }
                        Err(e) => {
                            human::error(&format!("Fix failed: {e}"));
                            print_manual_instructions(&fix_action.manual_instructions);
                            unresolved.push(check.name.clone());
                        }
                    }
                } else {
                    // User declined — show manual instructions
                    print_manual_instructions(&fix_action.manual_instructions);
                    unresolved.push(check.name.clone());
                }
            }
            Some(fix_action) => {
                // No auto-fix prompt (empty prompt = can't auto-fix but has instructions)
                print_manual_instructions(&fix_action.manual_instructions);
                unresolved.push(check.name.clone());
            }
            None => {
                // No fix available at all
                unresolved.push(check.name.clone());
            }
        }
    }

    Ok(unresolved)
}

fn print_manual_instructions(instructions: &[String]) {
    for instruction in instructions {
        human::info(&format!("  {instruction}"));
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Ask before an optional remote side effect (default yes). Without a terminal
/// and without `--yes`, the step is skipped (never performed silently).
fn confirm_side_effect(question: &str) -> bool {
    if prompt::is_interactive() || prompt::assume_yes() {
        return prompt::confirm(question, true).unwrap_or(false);
    }
    human::info(&format!(
        "Skipped: {question} (not interactive; pass --yes to do this automatically)"
    ));
    false
}

fn resolve_target_str(args: &DeployArgs, config: &SiteConfig) -> String {
    args.target
        .clone()
        .unwrap_or_else(|| config.deploy.target.as_str().to_string())
}

fn resolve_cloudflare_project(
    config: &SiteConfig,
    paths: &crate::config::ResolvedPaths,
) -> anyhow::Result<String> {
    match config.deploy.project.as_deref() {
        Some(p) => Ok(p.to_string()),
        None => deploy::detect_cloudflare_project(paths).ok_or_else(|| {
            PageError::Deploy(
                "no project name configured. Set deploy.project in seite.toml, \
                 or run `seite deploy --setup` to configure"
                    .into(),
            )
            .into()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(branch: &str, is_main: bool) -> impl FnOnce() -> Option<(String, bool)> {
        let branch = branch.to_string();
        move || Some((branch, is_main))
    }

    #[test]
    fn repo_creation_needs_a_human_answer() {
        for target in ["github-pages", "cloudflare", "netlify"] {
            // --yes, or nobody to ask: never, whatever the branch.
            for (yes, interactive) in [(true, true), (true, false), (false, false)] {
                assert_eq!(
                    repo_creation_blocked(target, yes, interactive, on("feature", false)),
                    Some(RepoCreationBlocked::NotAsked),
                    "{target} yes={yes} interactive={interactive}"
                );
            }
        }
        assert!(RepoCreationBlocked::NotAsked
            .message()
            .contains("it would be public"));
    }

    #[test]
    fn repo_creation_for_github_pages_only_from_main() {
        assert_eq!(
            repo_creation_blocked("github-pages", false, true, on("feature", false)),
            Some(RepoCreationBlocked::WrongBranch("feature".into()))
        );
        assert_eq!(
            RepoCreationBlocked::WrongBranch("feature".into()).message(),
            "Not creating a GitHub repository from branch 'feature': GitHub Pages deploys only from main or master"
        );
        assert_eq!(
            repo_creation_blocked("github-pages", false, true, on("main", true)),
            None
        );
        // Not a git repository (yet): the fix may run.
        assert_eq!(
            repo_creation_blocked("github-pages", false, true, || None),
            None
        );
        // Other targets deploy previews from any branch; the branch isn't
        // even looked up.
        for target in ["cloudflare", "netlify"] {
            assert_eq!(
                repo_creation_blocked(target, false, true, || -> Option<(String, bool)> {
                    panic!("branch looked up for {target}")
                }),
                None
            );
        }
    }
}
