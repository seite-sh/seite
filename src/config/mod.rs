pub mod defaults;
pub mod embeds;
pub mod unknown_keys;

pub use embeds::{CommentsProvider, CommentsSection, NewsletterProvider, NewsletterSection};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{PageError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteConfig {
    pub site: SiteSection,
    pub collections: Vec<CollectionConfig>,
    #[serde(default)]
    pub build: BuildSection,
    #[serde(default)]
    pub deploy: DeploySection,
    #[serde(default)]
    pub languages: BTreeMap<String, LanguageConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub images: Option<ImageSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analytics: Option<AnalyticsSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust: Option<TrustSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactSection>,
    /// `[comments]`: giscus/utterances embed (`comments()` shortcode,
    /// `seite/comments.html` partial). See `embeds`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comments: Option<CommentsSection>,
    /// `[newsletter]`: Buttondown/Kit subscribe form (`newsletter()`
    /// shortcode, `seite/newsletter.html` partial). See `embeds`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub newsletter: Option<NewsletterSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<AccessSection>,
    /// `[[taxonomies]]`: term groupings beyond the implicit `tags` (e.g.
    /// categories). See `crate::build::taxonomy`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub taxonomies: Vec<TaxonomyConfig>,
    /// `[check]`: options for `seite check` (external link checking).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<CheckSection>,
    /// `[og]`: generated social preview cards (`og:image`), see
    /// `crate::build::og`. Absent = off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og: Option<OgSection>,
}

/// One `[[taxonomies]]` entry. Pages assign terms with a top-level frontmatter
/// list named after the taxonomy (`categories: [rust, web]`). `tags` is always
/// available without configuration; listing it here opts it into the same
/// options (per-term feeds, pagination, template overrides).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaxonomyConfig {
    pub name: String,
    /// Display name (default: the name, title-cased).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// URL prefix of the term index (default: `/<name>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_prefix: Option<String>,
    /// Per-term RSS + Atom feeds (default: true for every configured taxonomy).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<bool>,
    /// Items per term page. None means one page per term.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paginate: Option<usize>,
    /// Template for the term index (default: `taxonomy.html`; `tags.html` for tags).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// Template for each term page (default: `term.html`; `tag.html` for tags).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_template: Option<String>,
}

/// Per-language overrides for site metadata.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LanguageConfig {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionConfig {
    pub name: String,
    pub label: String,
    pub directory: String,
    #[serde(default)]
    pub has_date: bool,
    #[serde(default)]
    pub has_rss: bool,
    #[serde(default)]
    pub listed: bool,
    /// Keep this collection out of every public discovery surface (sitemap,
    /// llms.txt, llms-full.txt, search index, feeds, and the homepage listing)
    /// while still building its hub and item pages. Site-level password access
    /// can gate it on Cloudflare Pages. Stamps `noindex, nofollow` on every page.
    /// Independent of `listed`: the hub renders even when the collection is
    /// hidden from the homepage.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Password credential group used when site-level password access is enabled.
    /// Private collections default to their collection name. Collections sharing
    /// a group share a password and authentication cookie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_group: Option<String>,
    #[serde(default)]
    pub url_prefix: String,
    #[serde(default)]
    pub nested: bool,
    pub default_template: String,
    /// Number of items per paginated page. None means no pagination.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paginate: Option<usize>,
    /// Deploy this collection to its own subdomain. When set, the collection gets
    /// its own output directory, base_url, sitemap, RSS, discovery files, and search index.
    /// Value is the subdomain prefix: `"docs"` → `docs.example.com`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subdomain: Option<String>,
    /// Explicit base URL for this subdomain collection.
    /// Overrides the auto-derived `{subdomain}.{base_domain}` URL.
    /// Only meaningful when `subdomain` is set.
    /// Example: `"https://docs.example.com"` avoids `www`-prefix issues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subdomain_base_url: Option<String>,
    /// Cloudflare/Netlify project name for this subdomain's deploy.
    /// Only used when `subdomain` is set. Falls back to the global `deploy.project`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deploy_project: Option<String>,
    /// Override `[build] related` for this collection (`0` disables `page.related`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related: Option<usize>,
    /// Typed frontmatter schema (`[collections.fields.<name>]`), validated by
    /// `seite build`/`check` (see `crate::content::schema`). Empty = no schema.
    #[serde(default, skip_serializing_if = "indexmap::IndexMap::is_empty")]
    pub fields: indexmap::IndexMap<String, crate::content::schema::FieldSchema>,
    /// Warn (`frontmatter-schema-unknown`) about frontmatter keys the schema
    /// does not declare.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict_fields: bool,
}

impl CollectionConfig {
    pub fn preset_posts() -> Self {
        Self {
            name: "posts".into(),
            label: "Posts".into(),
            directory: "posts".into(),
            has_date: true,
            has_rss: true,
            listed: true,
            url_prefix: "/posts".into(),
            nested: false,
            default_template: "post.html".into(),
            paginate: None,
            subdomain: None,
            subdomain_base_url: None,
            deploy_project: None,
            private: false,
            access_group: None,
            related: None,
            fields: crate::content::schema::preset_fields("posts"),
            strict_fields: false,
        }
    }

    pub fn preset_docs() -> Self {
        Self {
            name: "docs".into(),
            label: "Documentation".into(),
            directory: "docs".into(),
            has_date: false,
            has_rss: false,
            listed: true,
            url_prefix: "/docs".into(),
            nested: true,
            default_template: "doc.html".into(),
            paginate: None,
            subdomain: None,
            subdomain_base_url: None,
            deploy_project: None,
            private: false,
            access_group: None,
            related: None,
            fields: crate::content::schema::preset_fields("docs"),
            strict_fields: false,
        }
    }

    pub fn preset_pages() -> Self {
        Self {
            name: "pages".into(),
            label: "Pages".into(),
            directory: "pages".into(),
            has_date: false,
            has_rss: false,
            listed: false,
            url_prefix: "".into(),
            nested: false,
            default_template: "page.html".into(),
            paginate: None,
            subdomain: None,
            subdomain_base_url: None,
            deploy_project: None,
            private: false,
            access_group: None,
            related: None,
            fields: crate::content::schema::preset_fields("pages"),
            strict_fields: false,
        }
    }

    pub fn preset_changelog() -> Self {
        Self {
            name: "changelog".into(),
            label: "Changelog".into(),
            directory: "changelog".into(),
            has_date: true,
            has_rss: true,
            listed: true,
            url_prefix: "/changelog".into(),
            nested: false,
            default_template: "changelog-entry.html".into(),
            paginate: None,
            subdomain: None,
            subdomain_base_url: None,
            deploy_project: None,
            private: false,
            access_group: None,
            related: None,
            fields: crate::content::schema::preset_fields("changelog"),
            strict_fields: false,
        }
    }

    pub fn preset_roadmap() -> Self {
        Self {
            name: "roadmap".into(),
            label: "Roadmap".into(),
            directory: "roadmap".into(),
            has_date: false,
            has_rss: false,
            listed: true,
            url_prefix: "/roadmap".into(),
            nested: false,
            default_template: "roadmap-item.html".into(),
            paginate: None,
            subdomain: None,
            subdomain_base_url: None,
            deploy_project: None,
            private: false,
            access_group: None,
            related: None,
            fields: crate::content::schema::preset_fields("roadmap"),
            strict_fields: false,
        }
    }

    pub fn preset_trust() -> Self {
        Self {
            name: "trust".into(),
            label: "Trust Center".into(),
            directory: "trust".into(),
            has_date: false,
            has_rss: false,
            listed: true,
            url_prefix: "/trust".into(),
            nested: true,
            default_template: "trust-item.html".into(),
            paginate: None,
            subdomain: None,
            subdomain_base_url: None,
            deploy_project: None,
            private: false,
            access_group: None,
            related: None,
            fields: crate::content::schema::preset_fields("trust"),
            strict_fields: false,
        }
    }

    pub fn from_preset(name: &str) -> Option<Self> {
        match name {
            "posts" => Some(Self::preset_posts()),
            "docs" => Some(Self::preset_docs()),
            "pages" => Some(Self::preset_pages()),
            "changelog" => Some(Self::preset_changelog()),
            "roadmap" => Some(Self::preset_roadmap()),
            "trust" => Some(Self::preset_trust()),
            _ => None,
        }
    }

    /// Access group for a private collection. Public collections never resolve
    /// to a group, even if an unused `access_group` value was configured.
    pub fn resolved_access_group(&self) -> Option<&str> {
        if !self.private {
            return None;
        }
        Some(self.access_group.as_deref().unwrap_or(&self.name))
    }
}

pub(crate) fn normalize_access_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        "/".into()
    } else if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

/// Find a collection by name, supporting singular→plural normalization.
pub fn find_collection<'a>(
    name: &str,
    collections: &'a [CollectionConfig],
) -> Option<&'a CollectionConfig> {
    let normalized = match name {
        "post" => "posts",
        "doc" => "docs",
        "page" => "pages",
        other => other,
    };
    collections.iter().find(|c| c.name == normalized)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteSection {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "defaults::base_url")]
    pub base_url: String,
    #[serde(default = "defaults::language")]
    pub language: String,
    #[serde(default)]
    pub author: String,
    /// Time zone for scheduled publishing (`date` in the future, `expires`):
    /// an IANA name (`Europe/Berlin`) or a fixed offset (`+02:00`). Unset: the
    /// machine's local date (`seite init` writes the detected system zone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSection {
    #[serde(default = "defaults::output_dir")]
    pub output_dir: String,
    #[serde(default = "defaults::content_dir")]
    pub content_dir: String,
    #[serde(default = "defaults::template_dir")]
    pub template_dir: String,
    #[serde(default = "defaults::static_dir")]
    pub static_dir: String,
    #[serde(default = "defaults::data_dir")]
    pub data_dir: String,
    #[serde(default = "defaults::public_dir")]
    pub public_dir: String,
    /// Minify CSS and JS files during build. Default: false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub minify: bool,
    /// Add content-hash fingerprints to static filenames and write asset-manifest.json. Default: false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fingerprint: bool,
    /// Enable math/LaTeX rendering ($inline$ and $$display$$ blocks). Default: false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub math: bool,
    /// Render fenced ```mermaid blocks as client-side Mermaid diagrams. Default: false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mermaid: bool,
    /// Maximum `page.related` items per page (default 3; `0` disables).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related: Option<usize>,
    /// Build future-dated content (scheduled posts) too. Default: false
    /// (`seite build --future` sets it for one build; `seite serve` always does).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub future: bool,
    /// Scheduled publishing for dated collections: hide posts dated in the
    /// future until their date, and `expires:` posts after theirs. Default:
    /// false (`seite init` turns it on for new sites).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub schedule: bool,
    /// Client-side search: `"full"` (full-text index under `search/` plus
    /// `search-index.json`), `"basic"` (`search-index.json` only: titles,
    /// descriptions, tags) or `false` (no index, no search box). Absent =
    /// `"basic"`, so existing sites build unchanged; `seite init` writes
    /// `"full"`. See `crate::build::search`.
    #[serde(default, skip_serializing_if = "SearchMode::is_basic")]
    pub search: SearchMode,
    /// `[build.tailwind]`: compile a Tailwind CSS v4 entry file with the
    /// standalone CLI. Absent = off. See `crate::build::tailwind`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tailwind: Option<TailwindSection>,
}

/// `[build.tailwind]`: Tailwind CSS v4 through the standalone CLI (no Node).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TailwindSection {
    /// The CSS entry file (with `@import "tailwindcss";`), relative to the
    /// site root. It is compiled instead of being copied raw.
    #[serde(default = "defaults::tailwind_input")]
    pub input: String,
    /// Where the compiled CSS goes, relative to the output's `static/`
    /// directory (default `css/tailwind.css` → `/static/css/tailwind.css`),
    /// fingerprinted like every other static file.
    #[serde(default = "defaults::tailwind_output")]
    pub output: String,
    /// Only accepted when it names the pinned version: seite.toml never
    /// chooses which program seite runs (a cloned repo could otherwise make
    /// `seite check` in an agent hook run anything). Read only to report a
    /// located `config-invalid` pointing at `SEITE_TAILWIND_BIN`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Always rejected (`config-invalid`): use the `SEITE_TAILWIND_BIN`
    /// environment variable instead. Read only to report it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary: Option<String>,
    /// Runtime only: never run Tailwind at all and report nothing about it;
    /// the input is copied as-is (`seite check`/`audit`, agent hooks, MCP
    /// check/audit tools: everything but real builds).
    #[serde(skip)]
    pub never_run: bool,
}

impl Default for TailwindSection {
    fn default() -> Self {
        Self {
            input: defaults::tailwind_input(),
            output: defaults::tailwind_output(),
            version: None,
            binary: None,
            never_run: false,
        }
    }
}

/// `[build] search`: which client-side search index the build writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchMode {
    /// Full-text index (`search/meta.json`, term shards, page fragments)
    /// plus the basic `search-index.json`.
    Full,
    /// `search-index.json` only (title, description, tags).
    #[default]
    Basic,
    /// No search index and no search box.
    Off,
}

impl SearchMode {
    pub fn is_basic(&self) -> bool {
        *self == SearchMode::Basic
    }

    /// The value templates see as `search_mode`.
    pub fn as_str(&self) -> &'static str {
        match self {
            SearchMode::Full => "full",
            SearchMode::Basic => "basic",
            SearchMode::Off => "off",
        }
    }
}

impl Serialize for SearchMode {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            SearchMode::Off => s.serialize_bool(false),
            other => s.serialize_str(other.as_str()),
        }
    }
}

impl<'de> Deserialize<'de> for SearchMode {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Bool(bool),
            Str(String),
        }
        match Raw::deserialize(d)? {
            Raw::Bool(true) => Ok(SearchMode::Full),
            Raw::Bool(false) => Ok(SearchMode::Off),
            Raw::Str(s) => match s.as_str() {
                "full" => Ok(SearchMode::Full),
                "basic" => Ok(SearchMode::Basic),
                "off" => Ok(SearchMode::Off),
                other => Err(serde::de::Error::custom(format!(
                    "invalid search mode \"{other}\": expected \"full\", \"basic\" or false"
                ))),
            },
        }
    }
}

impl Default for BuildSection {
    fn default() -> Self {
        Self {
            output_dir: defaults::output_dir(),
            content_dir: defaults::content_dir(),
            template_dir: defaults::template_dir(),
            static_dir: defaults::static_dir(),
            data_dir: defaults::data_dir(),
            public_dir: defaults::public_dir(),
            minify: false,
            fingerprint: false,
            math: false,
            mermaid: false,
            related: None,
            future: false,
            schedule: false,
            search: SearchMode::Basic,
            tailwind: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploySection {
    #[serde(default)]
    pub target: DeployTarget,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Auto-commit and push before deploying. Default: true.
    #[serde(default = "crate::config::defaults::bool_true")]
    pub auto_commit: bool,
    /// Serve a page's markdown copy to requests whose `Accept` header prefers
    /// `text/markdown` (Cloudflare Pages: a generated `_worker.js`, so every
    /// request becomes a Functions invocation). Default: false. Sites with
    /// `[access]` get negotiation without it (their Worker already runs).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub markdown_negotiation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AccessMode {
    Password,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AccessSection {
    pub mode: AccessMode,
    #[serde(default = "defaults::access_session_hours")]
    pub session_hours: u32,
}

/// Cloudflare secret binding used for one password group.
pub fn password_secret_binding(group: &str) -> String {
    format!("SEITE_PASSWORD_{}", secret_binding_suffix(group))
}

/// Cloudflare secret binding used to sign sessions for one password group.
pub fn session_secret_binding(group: &str) -> String {
    format!("SEITE_SESSION_SECRET_{}", secret_binding_suffix(group))
}

fn secret_binding_suffix(group: &str) -> String {
    group
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

impl Default for AccessSection {
    fn default() -> Self {
        Self {
            mode: AccessMode::Password,
            session_hours: defaults::access_session_hours(),
        }
    }
}

impl Default for DeploySection {
    fn default() -> Self {
        Self {
            target: DeployTarget::default(),
            repo: None,
            project: None,
            domain: None,
            auto_commit: true,
            markdown_negotiation: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum DeployTarget {
    #[default]
    GithubPages,
    Cloudflare,
    Netlify,
    /// No host chosen yet (`seite init`'s "decide later"): no CI workflow is
    /// generated, and `seite deploy` asks for `--setup --target <host>`.
    #[serde(rename = "none")]
    Undecided,
}

impl DeployTarget {
    /// The `seite.toml` / `--target` spelling.
    pub fn as_str(&self) -> &'static str {
        match self {
            DeployTarget::GithubPages => "github-pages",
            DeployTarget::Cloudflare => "cloudflare",
            DeployTarget::Netlify => "netlify",
            DeployTarget::Undecided => "none",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageSection {
    /// Generate resized copies at these widths (pixels). Default: [480, 800, 1200].
    #[serde(default = "defaults::image_widths")]
    pub widths: Vec<u32>,
    /// JPEG/WebP quality (1-100). Default: 80.
    #[serde(default = "defaults::image_quality")]
    pub quality: u8,
    /// Add loading="lazy" to img tags. Default: true.
    #[serde(default = "defaults::bool_true")]
    pub lazy_loading: bool,
    /// Generate WebP copies alongside originals. Default: true.
    #[serde(default = "defaults::bool_true")]
    pub webp: bool,
    /// Generate AVIF copies alongside originals. Default: false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub avif: bool,
    /// AVIF quality (1-100). Default: 70 (AVIF compresses better than WebP, so lower is OK).
    #[serde(default = "defaults::avif_quality")]
    pub avif_quality: u8,
}

impl Default for ImageSection {
    fn default() -> Self {
        Self {
            widths: defaults::image_widths(),
            quality: defaults::image_quality(),
            lazy_loading: true,
            webp: true,
            avif: false,
            avif_quality: defaults::avif_quality(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AnalyticsProvider {
    Google,
    Gtm,
    Plausible,
    Fathom,
    Umami,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsSection {
    /// Analytics provider: "google", "gtm", "plausible", "fathom", "umami"
    pub provider: AnalyticsProvider,
    /// Measurement/tracking ID (e.g., "G-XXXXXXX", "GTM-XXXXX", site ID)
    pub id: String,
    /// Show a cookie consent banner and gate analytics on user consent. Default: false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cookie_consent: bool,
    /// Custom script URL (required for Umami, optional for others).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_url: Option<String>,
    /// Plausible script extensions (e.g., ["tagged-events", "outbound-links"]).
    /// Appended to the script filename: script.tagged-events.outbound-links.js
    /// Only used when provider is "plausible" and script_url is not set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<String>,
}

/// Trust center configuration for compliance hub features.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrustSection {
    /// Company name displayed on the trust center (defaults to site.title).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    /// Active compliance frameworks (e.g., ["soc2", "iso27001"]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frameworks: Vec<String>,
}

/// Contact form provider for static site form handling.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ContactProvider {
    Formspree,
    Web3forms,
    Netlify,
    Hubspot,
    Typeform,
}

/// Contact form configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContactSection {
    /// Contact form provider.
    pub provider: ContactProvider,
    /// Provider-specific identifier:
    /// - Formspree: form ID (e.g., "xpznqkdl")
    /// - Web3Forms: access key
    /// - Netlify: form name (e.g., "contact")
    /// - HubSpot: "{portalId}/{formGuid}"
    /// - Typeform: form ID (e.g., "abc123XY")
    pub endpoint: String,
    /// HubSpot region (default: "na1"). Set to "eu1" for EU data center.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// Custom success/thank-you redirect URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect: Option<String>,
    /// Email subject line prefix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
}

/// `[check]`: options for `seite check --external`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CheckSection {
    /// Hosts never checked by `seite check --external` (a host also matches
    /// its subdomains). Added to the built-in list of hosts that block bots
    /// (linkedin.com, twitter.com, x.com, instagram.com, facebook.com).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_skip: Vec<String>,
    /// Per-request timeout in seconds for `seite check --external`. Default: 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_timeout: Option<u64>,
}

/// `[og]`: social preview cards generated at build time (`dist/og/*.png`).
/// See `crate::build::og`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OgSection {
    /// Generate cards. Default: true once `[og]` is present.
    #[serde(default = "defaults::bool_true")]
    pub generate: bool,
    /// Card layout: `default`, `minimal` or `bold`.
    #[serde(default)]
    pub template: OgTemplate,
    /// Card colors (`#rgb` / `#rrggbb`). Default: `data/brand.yaml`
    /// `colors.background` / `colors.text` / `colors.primary`, else the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    /// Logo drawn on every card (SVG or PNG), relative to the site root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// A `.ttf`/`.otf` font (relative to the site root) used instead of the
    /// bundled Inter, e.g. one with CJK glyphs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// Runtime only: compute card URLs and validate, but write no PNGs
    /// (`seite check`'s scratch build).
    #[serde(skip)]
    pub skip_render: bool,
}

impl Default for OgSection {
    fn default() -> Self {
        Self {
            generate: true,
            template: OgTemplate::default(),
            background: None,
            foreground: None,
            accent: None,
            logo: None,
            font: None,
            skip_render: false,
        }
    }
}

/// Built-in social card layouts (`[og] template`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OgTemplate {
    #[default]
    Default,
    Minimal,
    Bold,
}

impl OgTemplate {
    pub fn as_str(self) -> &'static str {
        match self {
            OgTemplate::Default => "default",
            OgTemplate::Minimal => "minimal",
            OgTemplate::Bold => "bold",
        }
    }
}

/// Resolved absolute paths for the project directories.
#[derive(Clone)]
pub struct ResolvedPaths {
    pub root: PathBuf,
    pub output: PathBuf,
    pub content: PathBuf,
    pub templates: PathBuf,
    pub static_dir: PathBuf,
    pub data_dir: PathBuf,
    pub public_dir: PathBuf,
    /// Directory holding each subdomain collection's output
    /// (`{root}/dist-subdomains`). Kept separate from `root` so an output-only
    /// redirect (e.g. `seite check` building into a scratch dir) still reads
    /// sources from the real site.
    pub subdomain_output_root: PathBuf,
}

impl ResolvedPaths {
    /// Output directory for a subdomain collection (e.g., `{root}/dist-subdomains/docs/`).
    pub fn subdomain_output(&self, collection_name: &str) -> PathBuf {
        self.subdomain_output_root.join(collection_name)
    }
}

impl SiteConfig {
    /// Returns true if the site has any non-default languages configured.
    pub fn is_multilingual(&self) -> bool {
        !self.languages.is_empty()
    }

    /// All language codes: default language first, then configured extras.
    pub fn all_languages(&self) -> Vec<String> {
        let mut langs = vec![self.site.language.clone()];
        for key in self.languages.keys() {
            if *key != self.site.language {
                langs.push(key.clone());
            }
        }
        langs
    }

    /// The set of configured non-default language codes (for filename detection).
    pub fn configured_lang_codes(&self) -> std::collections::HashSet<&str> {
        self.languages.keys().map(|s| s.as_str()).collect()
    }

    /// Get the site title for a specific language, falling back to the default.
    pub fn title_for_lang(&self, lang: &str) -> &str {
        if lang == self.site.language {
            &self.site.title
        } else {
            self.languages
                .get(lang)
                .and_then(|l| l.title.as_deref())
                .unwrap_or(&self.site.title)
        }
    }

    /// Get the site description for a specific language, falling back to the default.
    pub fn description_for_lang(&self, lang: &str) -> &str {
        if lang == self.site.language {
            &self.site.description
        } else {
            self.languages
                .get(lang)
                .and_then(|l| l.description.as_deref())
                .unwrap_or(&self.site.description)
        }
    }

    /// Load config from a `seite.toml` file.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Err(PageError::ConfigNotFound {
                path: path.to_path_buf(),
            });
        }
        let contents = std::fs::read_to_string(path)?;
        let config: SiteConfig =
            toml::from_str(&contents).map_err(|e| PageError::ConfigInvalid {
                message: e.to_string(),
            })?;
        config.validate_subdomains()?;
        config.validate_access()?;
        config.validate_content_model(None)?;
        Ok(config)
    }

    /// Like [`load`](Self::load), but also returns non-fatal problems found in
    /// the file — currently `config-unknown-key` warnings for keys the schema
    /// does not know (typos such as `minfy`), each with its line and a
    /// did-you-mean hint. A TOML syntax/type error is returned as a located
    /// `config-invalid` diagnostic (`PageError::Diagnostics`).
    pub fn load_with_diagnostics(
        path: &Path,
    ) -> Result<(Self, Vec<crate::diagnostics::Diagnostic>)> {
        if !path.exists() {
            return Err(PageError::ConfigNotFound {
                path: path.to_path_buf(),
            });
        }
        let contents = std::fs::read_to_string(path)?;
        let file_name = path.file_name().map(Path::new).unwrap_or(path);
        let config: SiteConfig = toml::from_str(&contents).map_err(|e| {
            let mut d = crate::diagnostics::Diagnostic::error(
                "config-invalid",
                format!("invalid config: {}", e.message().trim()),
            )
            .with_file(file_name);
            if let Some(span) = e.span() {
                let (line, column) = crate::diagnostics::line_col_at(&contents, span.start);
                d = d.with_line(line).with_column(column);
            }
            PageError::Diagnostics(d.into())
        })?;
        config.validate_subdomains()?;
        config.validate_access()?;
        config.validate_content_model(Some((&contents, file_name)))?;
        let mut warnings = unknown_keys::unknown_key_diagnostics(&contents, file_name);
        // Taxonomy URL collisions are errors (pages would overwrite each
        // other); reserved taxonomy names are warnings.
        let (errors, taxonomy_warnings): (Vec<_>, Vec<_>) =
            crate::build::taxonomy::config_diagnostics(&config, Some(&contents))
                .into_iter()
                .partition(|d| d.severity == crate::diagnostics::Severity::Error);
        if !errors.is_empty() {
            let mut all = crate::diagnostics::Diagnostics::new();
            all.extend(errors);
            return Err(PageError::Diagnostics(all));
        }
        warnings.extend(taxonomy_warnings);
        Ok((config, warnings))
    }

    /// Frontmatter schemas (`[collections.fields.*]`) and `[site] timezone`.
    /// With the config `source`, errors are located `config-invalid`
    /// diagnostics; without it, plain `ConfigInvalid` errors.
    fn validate_content_model(&self, source: Option<(&str, &Path)>) -> Result<()> {
        let problem = crate::content::schedule::validate_timezone(self.site.timezone.as_deref())
            .err()
            .map(|message| (message, "timezone".to_string()))
            .or_else(|| crate::content::schema::validate_config(self).err())
            .or_else(|| crate::build::tailwind::validate_config(self).err())
            .or_else(|| embeds::validate_config(self).err())
            .or_else(|| self.validate_dirs().err());
        let Some((message, key)) = problem else {
            return Ok(());
        };
        match source {
            None => Err(PageError::ConfigInvalid { message }),
            Some((contents, file)) => {
                let mut d = crate::diagnostics::Diagnostic::error(
                    "config-invalid",
                    format!("invalid config: {message}"),
                )
                .with_file(file);
                if let Some(line) = crate::content::schema::config_line(contents, &key) {
                    d = d.with_line(line);
                }
                Err(PageError::Diagnostics(d.into()))
            }
        }
    }

    /// Every directory setting stays inside the project, and the output
    /// directory (emptied by every full build) holds no source directory, so a
    /// cloned repository's `seite.toml` can neither delete nor publish files
    /// outside it: `output_dir = "../x"` would empty `../x`, `public_dir = "/"`
    /// would copy the disk into `dist/`.
    fn validate_dirs(&self) -> std::result::Result<(), (String, String)> {
        let b = &self.build;
        let dirs = [
            ("output_dir", &b.output_dir),
            ("content_dir", &b.content_dir),
            ("template_dir", &b.template_dir),
            ("static_dir", &b.static_dir),
            ("data_dir", &b.data_dir),
            ("public_dir", &b.public_dir),
        ];
        for (name, value) in dirs {
            if let Some(why) = dir_outside_project(value, false) {
                return Err((
                    format!("[build] {name} = \"{value}\" {why}"),
                    format!("[build]{name}"),
                ));
            }
        }
        let out = dir_components(&b.output_dir);
        if matches!(out.first().map(String::as_str), Some(".git" | ".seite")) {
            return Err((
                format!(
                    "[build] output_dir = \"{}\" is inside {}, which every build would empty",
                    b.output_dir, out[0]
                ),
                "[build]output_dir".into(),
            ));
        }
        for (name, value) in &dirs[1..] {
            // Output inside a source dir copies itself into the next build.
            if out.starts_with(&dir_components(value)) {
                return Err((
                    format!(
                        "[build] output_dir = \"{}\" is inside {name} = \"{value}\": the next build would copy the output into itself; pick a separate directory (e.g. \"dist\")",
                        b.output_dir
                    ),
                    "[build]output_dir".into(),
                ));
            }
            if dir_components(value).starts_with(&out) {
                return Err((
                    format!(
                        "[build] output_dir = \"{}\" contains {name} = \"{value}\": every build empties the output directory, so pick a separate one (e.g. \"dist\")",
                        b.output_dir
                    ),
                    "[build]output_dir".into(),
                ));
            }
        }
        for c in &self.collections {
            if let Some(why) = dir_outside_project(&c.directory, true) {
                return Err((
                    format!(
                        "collection '{}': directory = \"{}\" {why}",
                        c.name, c.directory
                    ),
                    "directory".into(),
                ));
            }
            // Names, URL prefixes and language codes become output paths
            // (`dist-subdomains/<name>/`, `dist/<url_prefix>/`, `dist/<lang>/`).
            if !is_plain_identifier(&c.name) {
                return Err((
                    format!("collection name \"{}\" {IDENTIFIER_RULE}", c.name),
                    "name".into(),
                ));
            }
            if let Some(why) = url_path_problem(&c.url_prefix) {
                return Err((
                    format!(
                        "collection '{}': url_prefix = \"{}\" {why}",
                        c.name, c.url_prefix
                    ),
                    "url_prefix".into(),
                ));
            }
        }
        let projects = std::iter::once(("[deploy]project", self.deploy.project.as_deref())).chain(
            self.collections
                .iter()
                .map(|c| ("deploy_project", c.deploy_project.as_deref())),
        );
        for (key, project) in projects {
            if let Some(p) = project.filter(|p| !is_project_name(p)) {
                let name = key.trim_start_matches("[deploy]");
                return Err((format!("{name} = \"{p}\" {PROJECT_RULE}"), key.to_string()));
            }
        }
        if let Some(domain) = self.deploy.domain.as_deref().filter(|d| !is_domain_name(d)) {
            return Err((
                format!("[deploy] domain = \"{domain}\" must be a host name like `example.com` (letters, digits, `-`, `.`)"),
                "[deploy]domain".into(),
            ));
        }
        for t in &self.taxonomies {
            if !is_plain_identifier(&t.name) {
                return Err((
                    format!("taxonomy name \"{}\" {IDENTIFIER_RULE}", t.name),
                    "name".into(),
                ));
            }
            if let Some(why) = t.url_prefix.as_deref().and_then(url_path_problem) {
                return Err((
                    format!(
                        "taxonomy '{}': url_prefix = \"{}\" {why}",
                        t.name,
                        t.url_prefix.as_deref().unwrap_or_default()
                    ),
                    "url_prefix".into(),
                ));
            }
        }
        for code in self.languages.keys() {
            if !is_plain_identifier(code) {
                return Err((
                    format!("language code \"{code}\" {IDENTIFIER_RULE}"),
                    format!("[languages.{code}]"),
                ));
            }
        }
        Ok(())
    }

    fn validate_access(&self) -> Result<()> {
        let Some(access) = &self.access else {
            return Ok(());
        };

        if !(1..=8760).contains(&access.session_hours) {
            return Err(PageError::ConfigInvalid {
                message: "access.session_hours must be between 1 and 8760".into(),
            });
        }

        let mut bindings = std::collections::HashMap::<String, String>::new();
        let mut main_paths = std::collections::HashMap::<String, (String, String)>::new();
        for collection in &self.collections {
            let Some(group) = collection.resolved_access_group() else {
                continue;
            };
            if group.is_empty()
                || !group
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err(PageError::ConfigInvalid {
                    message: format!(
                        "access_group '{group}' on collection '{}' must contain only ASCII letters, digits, '_' or '-'",
                        collection.name
                    ),
                });
            }
            let binding = password_secret_binding(group);
            if let Some(previous) = bindings.insert(binding.clone(), group.to_string()) {
                if previous != group {
                    return Err(PageError::ConfigInvalid {
                        message: format!(
                            "access groups '{previous}' and '{group}' map to the same Cloudflare secret binding '{binding}'; rename one group"
                        ),
                    });
                }
            }
            if collection.subdomain.is_none() {
                let prefix = normalize_access_prefix(&collection.url_prefix);
                if let Some((previous_group, previous_collection)) = main_paths.get(&prefix) {
                    if previous_group != group {
                        return Err(PageError::ConfigInvalid {
                            message: format!(
                                "collections '{previous_collection}' and '{}' assign the same password-protected path '{prefix}' to different access groups ('{previous_group}' and '{group}')",
                                collection.name
                            ),
                        });
                    }
                } else {
                    main_paths.insert(prefix, (group.to_string(), collection.name.clone()));
                }
            }
        }

        Ok(())
    }

    /// Sorted, unique password groups used by private collections when access
    /// control is enabled.
    pub fn password_access_groups(&self) -> Vec<&str> {
        if self.access.is_none() {
            return Vec::new();
        }
        self.collections
            .iter()
            .filter_map(CollectionConfig::resolved_access_group)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Validate subdomain configuration.
    fn validate_subdomains(&self) -> Result<()> {
        let mut seen = std::collections::HashSet::new();
        for c in &self.collections {
            if let Some(ref sub) = c.subdomain {
                if !seen.insert(sub.as_str()) {
                    return Err(PageError::ConfigInvalid {
                        message: format!("duplicate subdomain '{sub}' on collection '{}'", c.name),
                    });
                }
            }
            if c.deploy_project.is_some() && c.subdomain.is_none() {
                return Err(PageError::ConfigInvalid {
                    message: format!(
                        "deploy_project on collection '{}' requires subdomain to be set",
                        c.name
                    ),
                });
            }
            if c.subdomain_base_url.is_some() && c.subdomain.is_none() {
                return Err(PageError::ConfigInvalid {
                    message: format!(
                        "subdomain_base_url on collection '{}' requires subdomain to be set",
                        c.name
                    ),
                });
            }
            if let Some(ref url) = c.subdomain_base_url {
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    return Err(PageError::ConfigInvalid {
                        message: format!(
                            "subdomain_base_url on collection '{}' must start with http:// or https://",
                            c.name
                        ),
                    });
                }
            }
        }
        Ok(())
    }

    /// Returns collections that have a subdomain configured.
    pub fn subdomain_collections(&self) -> Vec<&CollectionConfig> {
        self.collections
            .iter()
            .filter(|c| c.subdomain.is_some())
            .collect()
    }

    /// Returns collections that do NOT have a subdomain (belong to the main site).
    pub fn main_site_collections(&self) -> Vec<CollectionConfig> {
        self.collections
            .iter()
            .filter(|c| c.subdomain.is_none())
            .cloned()
            .collect()
    }

    /// Whether any collection uses subdomains.
    pub fn has_subdomains(&self) -> bool {
        self.collections.iter().any(|c| c.subdomain.is_some())
    }

    /// Extract the base domain from `base_url` (e.g., `"https://example.com"` → `"example.com"`).
    pub fn base_domain(&self) -> Option<String> {
        let url = self.site.base_url.trim_end_matches('/');
        url.strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .map(|after| after.split('/').next().unwrap_or(after).to_string())
    }

    /// Compute the subdomain base_url for a collection.
    ///
    /// If `collection.subdomain_base_url` is set, returns that (trimmed of trailing slash).
    /// Otherwise derives it from `{subdomain}.{base_domain}`.
    pub fn subdomain_base_url(&self, collection: &CollectionConfig) -> String {
        // Explicit override takes priority
        if let Some(ref explicit) = collection.subdomain_base_url {
            return explicit.trim_end_matches('/').to_string();
        }
        // Fall back to auto-derivation
        let subdomain = collection.subdomain.as_deref().unwrap_or("");
        let scheme = if self.site.base_url.starts_with("https://") {
            "https"
        } else {
            "http"
        };
        if let Some(domain) = self.base_domain() {
            format!("{scheme}://{subdomain}.{domain}")
        } else {
            format!("{scheme}://{subdomain}.localhost")
        }
    }

    /// Build a map of URL prefixes → absolute subdomain URLs for link rewriting.
    ///
    /// For each collection with `subdomain` set, maps its `url_prefix` (e.g., `"/docs"`)
    /// to the subdomain base URL (e.g., `"https://docs.example.com"`). Collections with
    /// empty `url_prefix` are skipped (can't match on empty prefix).
    pub fn subdomain_rewrite_map(&self) -> std::collections::HashMap<String, String> {
        let mut map = std::collections::HashMap::new();
        for c in &self.collections {
            if c.subdomain.is_some() && !c.url_prefix.is_empty() {
                let prefix = if c.url_prefix.starts_with('/') {
                    c.url_prefix.clone()
                } else {
                    format!("/{}", c.url_prefix)
                };
                map.insert(prefix, self.subdomain_base_url(c));
            }
        }
        map
    }

    /// Build a reverse rewrite map for a subdomain site: maps main-site collection
    /// prefixes to their absolute URLs on the main site.
    ///
    /// Used when building subdomain sites so links to other collections resolve
    /// to the main site domain.
    pub fn reverse_subdomain_rewrite_map(
        &self,
        exclude_collection: &str,
    ) -> std::collections::HashMap<String, String> {
        let mut map = std::collections::HashMap::new();
        let base_url = self.site.base_url.trim_end_matches('/');
        for c in &self.collections {
            if c.name == exclude_collection {
                continue;
            }
            // Subdomain collections get their resolved subdomain URL
            if c.subdomain.is_some() {
                if !c.url_prefix.is_empty() {
                    let prefix = if c.url_prefix.starts_with('/') {
                        c.url_prefix.clone()
                    } else {
                        format!("/{}", c.url_prefix)
                    };
                    map.insert(prefix, self.subdomain_base_url(c));
                }
                continue;
            }
            // Main-site collections: map prefix → base_url + prefix
            if !c.url_prefix.is_empty() {
                let prefix = if c.url_prefix.starts_with('/') {
                    c.url_prefix.clone()
                } else {
                    format!("/{}", c.url_prefix)
                };
                map.insert(prefix.clone(), format!("{base_url}{prefix}"));
            }
        }
        map
    }

    /// Whether social cards are generated (`[og]` present with `generate`
    /// not set to false).
    pub fn og_enabled(&self) -> bool {
        self.og.as_ref().is_some_and(|og| og.generate)
    }

    /// Extract the URL path prefix from `base_url`.
    ///
    /// For GitHub Pages project sites and other subpath deployments:
    /// - `"https://user.github.io/repo"` → `"/repo"`
    /// - `"https://user.github.io/repo/"` → `"/repo"`
    /// - `"https://example.com"` → `""`
    /// - `"https://example.com/"` → `""`
    pub fn base_path(&self) -> String {
        let url = self.site.base_url.trim_end_matches('/');
        if let Some(after_scheme) = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
        {
            if let Some(slash_pos) = after_scheme.find('/') {
                return after_scheme[slash_pos..].to_string();
            }
        }
        String::new()
    }

    /// Resolve all directory paths relative to the project root.
    pub fn resolve_paths(&self, project_root: &Path) -> ResolvedPaths {
        ResolvedPaths {
            root: project_root.to_path_buf(),
            output: project_root.join(&self.build.output_dir),
            content: project_root.join(&self.build.content_dir),
            templates: project_root.join(&self.build.template_dir),
            static_dir: project_root.join(&self.build.static_dir),
            data_dir: project_root.join(&self.build.data_dir),
            public_dir: project_root.join(&self.build.public_dir),
            subdomain_output_root: project_root.join("dist-subdomains"),
        }
    }
}

/// Why `value` (a directory relative to the project, or to the content
/// directory) could point outside it, or `None` when it can't: it must be
/// relative, without `..`, a drive prefix or backslashes, and (unless
/// `allow_empty`) name a directory below the root.
pub fn dir_outside_project(value: &str, allow_empty: bool) -> Option<&'static str> {
    use std::path::Component;
    if value.contains(['\\', '\0']) {
        return Some("must not contain backslashes");
    }
    let mut named = false;
    for part in Path::new(value).components() {
        match part {
            Component::Normal(_) => named = true,
            Component::CurDir => {}
            Component::ParentDir => return Some("must stay inside the project (no `..`)"),
            Component::RootDir | Component::Prefix(_) => {
                return Some("must be a path relative to the project")
            }
        }
    }
    (!named && !allow_empty).then_some("must name a directory inside the project")
}

/// A Cloudflare Pages project or Netlify site name/ID: lowercase letters,
/// digits and `-`, 1–63 characters. These reach `wrangler`/`netlify`
/// argument lists (on Windows through a `.cmd` shim) and API URLs.
pub fn is_project_name(value: &str) -> bool {
    (1..=63).contains(&value.len())
        && value.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A host name for `[deploy] domain` (passed to `netlify domains:add` and
/// Cloudflare's API): dot-separated labels of letters, digits and `-`, no
/// label starting or ending with `-`.
pub fn is_domain_name(value: &str) -> bool {
    value.len() <= 253
        && value.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
}

const PROJECT_RULE: &str = "must be lowercase letters, digits or `-` (at most 63)";

const IDENTIFIER_RULE: &str =
    "must be letters, digits, `-` or `_` (it becomes part of output paths)";

/// A collection/taxonomy name or language code: starts with a letter or
/// digit, then letters, digits, `-`, `_`.
fn is_plain_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Why a URL prefix (`/blog`, `/docs/v2`, or empty) could address files
/// outside the output directory, or `None`: no `.`/`..`/empty segment, no
/// backslash, NUL or `:` (a Windows drive prefix such as `C:`), and every
/// path component a plain name on this platform.
fn url_path_problem(value: &str) -> Option<&'static str> {
    if value.contains(['\\', '\0', ':']) {
        return Some("must not contain backslashes or `:`");
    }
    let trimmed = value.trim_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let bad_segment = trimmed
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..");
    let not_plain = Path::new(trimmed)
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)));
    (bad_segment || not_plain)
        .then_some("must be a URL path like `/blog` (no `.`, `..` or empty segments)")
}

/// The named components of a relative directory, lowercased (macOS and
/// Windows file systems are case-insensitive).
fn dir_components(value: &str) -> Vec<String> {
    Path::new(value)
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(part) => Some(part.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_names_are_validated() {
        for ok in ["my-site", "site2", "a"] {
            assert!(is_project_name(ok), "{ok}");
        }
        for bad in [
            "x&calc",
            "My-Site",
            "-x",
            "",
            "a b",
            "x\"y",
            &"a".repeat(64),
        ] {
            assert!(!is_project_name(bad), "{bad}");
        }
        let mut config = make_config("https://example.com", vec![]);
        config.deploy.project = Some("x&calc".into());
        assert!(config.validate_dirs().is_err());
    }

    #[test]
    fn url_path_problem_rules() {
        for ok in ["", "/", "/blog", "/docs/v2/", "blog"] {
            assert_eq!(url_path_problem(ok), None, "{ok}");
        }
        for bad in ["/../x", "/a/./b", "/a//b", "/C:/x", "C:", "/a\\b", "/x\0"] {
            assert!(url_path_problem(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn dir_outside_project_rules() {
        for ok in ["dist", "./dist", "out/site", "public"] {
            assert_eq!(dir_outside_project(ok, false), None, "{ok}");
        }
        for bad in ["../dist", "/var/www", "a/../../b", "", ".", "a\\b"] {
            assert!(dir_outside_project(bad, false).is_some(), "{bad}");
        }
        assert_eq!(dir_outside_project("", true), None);
    }

    #[test]
    fn output_dir_must_not_hold_sources() {
        let mut config = make_config("https://example.com", vec![]);
        for (out, content) in [
            ("content", "content"),
            ("site", "site/content"),
            ("Content", "content"),
            (".git/x", "content"),
            ("content/out", "content"),
        ] {
            config.build.output_dir = out.into();
            config.build.content_dir = content.into();
            assert!(config.validate_dirs().is_err(), "{out} / {content}");
        }
        config.build.output_dir = "dist".into();
        config.build.content_dir = "content".into();
        assert!(config.validate_dirs().is_ok());
    }

    fn make_config(base_url: &str, collections: Vec<CollectionConfig>) -> SiteConfig {
        SiteConfig {
            site: SiteSection {
                title: "Test".into(),
                description: "".into(),
                base_url: base_url.into(),
                language: "en".into(),
                author: "".into(),
                timezone: None,
            },
            collections,
            build: BuildSection::default(),
            deploy: DeploySection::default(),
            languages: BTreeMap::new(),
            images: None,
            analytics: None,
            trust: None,
            contact: None,
            comments: None,
            newsletter: None,
            access: None,
            taxonomies: Vec::new(),
            check: None,
            og: None,
        }
    }

    fn posts_collection() -> CollectionConfig {
        CollectionConfig::preset_posts()
    }

    fn docs_collection_with_subdomain() -> CollectionConfig {
        let mut c = CollectionConfig::preset_docs();
        c.subdomain = Some("docs".into());
        c
    }

    #[test]
    fn test_collection_private_defaults_false() {
        assert!(!CollectionConfig::preset_trust().private);
        let toml =
            "name = \"x\"\nlabel = \"X\"\ndirectory = \"x\"\ndefault_template = \"t.html\"\n";
        let c: CollectionConfig = toml::from_str(toml).unwrap();
        assert!(!c.private);
    }

    #[test]
    fn test_collection_private_parses_from_toml() {
        let toml = "name = \"trust\"\nlabel = \"Trust\"\ndirectory = \"trust\"\ndefault_template = \"trust-item.html\"\nprivate = true\n";
        let c: CollectionConfig = toml::from_str(toml).unwrap();
        assert!(c.private);
    }

    #[test]
    fn test_collection_private_false_is_not_serialized() {
        // Byte-identical seite.toml: `private = false` must be omitted.
        let toml = toml::to_string(&CollectionConfig::preset_posts()).unwrap();
        assert!(!toml.contains("private"), "serialized: {toml}");
    }

    #[test]
    fn test_password_access_parses_with_default_session() {
        let source = r#"
[site]
title = "Protected"
base_url = "https://example.com"

[access]
mode = "password"

[[collections]]
name = "members"
label = "Members"
directory = "members"
default_template = "page.html"
url_prefix = "/members"
private = true
access_group = "staff"
"#;

        let config: SiteConfig = toml::from_str(source).unwrap();
        let access = config.access.as_ref().unwrap();
        assert_eq!(access.mode, AccessMode::Password);
        assert_eq!(access.session_hours, 168);
        assert_eq!(config.collections[0].resolved_access_group(), Some("staff"));
    }

    #[test]
    fn test_private_collection_defaults_access_group_to_collection_name() {
        let mut collection = CollectionConfig::preset_docs();
        collection.private = true;
        assert_eq!(collection.resolved_access_group(), Some("docs"));
    }

    #[test]
    fn test_public_collection_has_no_resolved_access_group() {
        let collection = CollectionConfig::preset_docs();
        assert_eq!(collection.resolved_access_group(), None);
    }

    #[test]
    fn test_password_access_groups_are_unique_and_sorted() {
        let mut alpha = CollectionConfig::preset_docs();
        alpha.private = true;
        alpha.access_group = Some("shared".into());
        let mut beta = CollectionConfig::preset_posts();
        beta.private = true;
        beta.access_group = Some("shared".into());
        let mut gamma = CollectionConfig::preset_pages();
        gamma.private = true;
        gamma.access_group = Some("admin".into());

        let mut config = make_config("https://example.com", vec![alpha, beta, gamma]);
        config.access = Some(AccessSection::default());

        assert_eq!(config.password_access_groups(), vec!["admin", "shared"]);
    }

    #[test]
    fn test_access_validation_rejects_invalid_session_duration() {
        let mut config = make_config("https://example.com", vec![]);
        config.access = Some(AccessSection {
            mode: AccessMode::Password,
            session_hours: 0,
        });

        let err = config.validate_access().unwrap_err();
        assert!(err.to_string().contains("session_hours"));
    }

    #[test]
    fn test_access_validation_rejects_unsafe_group_name() {
        let mut collection = CollectionConfig::preset_docs();
        collection.private = true;
        collection.access_group = Some("team alpha".into());
        let mut config = make_config("https://example.com", vec![collection]);
        config.access = Some(AccessSection::default());

        let err = config.validate_access().unwrap_err();
        assert!(err.to_string().contains("access_group"));
    }

    #[test]
    fn test_access_validation_rejects_secret_binding_collisions() {
        let mut first = CollectionConfig::preset_posts();
        first.private = true;
        first.access_group = Some("team-alpha".into());
        let mut second = CollectionConfig::preset_docs();
        second.private = true;
        second.access_group = Some("team_alpha".into());
        let mut config = make_config("https://example.com", vec![first, second]);
        config.access = Some(AccessSection::default());

        let err = config.validate_access().unwrap_err();
        assert!(err.to_string().contains("same Cloudflare secret binding"));
    }

    #[test]
    fn test_access_validation_rejects_conflicting_main_site_prefixes() {
        let mut first = CollectionConfig::preset_posts();
        first.private = true;
        first.url_prefix = "/members/".into();
        first.access_group = Some("members".into());
        let mut second = CollectionConfig::preset_docs();
        second.private = true;
        second.url_prefix = "members".into();
        second.access_group = Some("staff".into());
        let mut config = make_config("https://example.com", vec![first, second]);
        config.access = Some(AccessSection::default());

        let err = config.validate_access().unwrap_err();
        assert!(err.to_string().contains("same password-protected path"));
    }

    #[test]
    fn test_access_validation_allows_same_prefix_for_separate_subdomains() {
        let mut first = CollectionConfig::preset_posts();
        first.private = true;
        first.url_prefix = "/members".into();
        first.access_group = Some("members".into());
        first.subdomain = Some("members".into());
        let mut second = CollectionConfig::preset_docs();
        second.private = true;
        second.url_prefix = "/members".into();
        second.access_group = Some("staff".into());
        second.subdomain = Some("staff".into());
        let mut config = make_config("https://example.com", vec![first, second]);
        config.access = Some(AccessSection::default());

        assert!(config.validate_access().is_ok());
    }

    #[test]
    fn test_subdomain_collections_filter() {
        let config = make_config(
            "https://example.com",
            vec![posts_collection(), docs_collection_with_subdomain()],
        );
        let subs = config.subdomain_collections();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].name, "docs");
    }

    #[test]
    fn test_main_site_collections_filter() {
        let config = make_config(
            "https://example.com",
            vec![posts_collection(), docs_collection_with_subdomain()],
        );
        let main = config.main_site_collections();
        assert_eq!(main.len(), 1);
        assert_eq!(main[0].name, "posts");
    }

    #[test]
    fn test_has_subdomains_true() {
        let config = make_config(
            "https://example.com",
            vec![posts_collection(), docs_collection_with_subdomain()],
        );
        assert!(config.has_subdomains());
    }

    #[test]
    fn test_has_subdomains_false() {
        let config = make_config("https://example.com", vec![posts_collection()]);
        assert!(!config.has_subdomains());
    }

    #[test]
    fn test_base_domain_https() {
        let config = make_config("https://example.com", vec![]);
        assert_eq!(config.base_domain(), Some("example.com".into()));
    }

    #[test]
    fn test_base_domain_http_localhost() {
        let config = make_config("http://localhost:3000", vec![]);
        assert_eq!(config.base_domain(), Some("localhost:3000".into()));
    }

    #[test]
    fn test_base_domain_with_path() {
        let config = make_config("https://user.github.io/repo", vec![]);
        assert_eq!(config.base_domain(), Some("user.github.io".into()));
    }

    #[test]
    fn test_subdomain_base_url() {
        let docs = docs_collection_with_subdomain();
        let config = make_config("https://example.com", vec![docs.clone()]);
        assert_eq!(config.subdomain_base_url(&docs), "https://docs.example.com");
    }

    #[test]
    fn test_subdomain_base_url_http() {
        let docs = docs_collection_with_subdomain();
        let config = make_config("http://localhost:3000", vec![docs.clone()]);
        assert_eq!(
            config.subdomain_base_url(&docs),
            "http://docs.localhost:3000"
        );
    }

    #[test]
    fn test_subdomain_base_url_explicit_override() {
        let mut docs = docs_collection_with_subdomain();
        docs.subdomain_base_url = Some("https://docs.example.com".into());
        let config = make_config("https://www.example.com", vec![docs.clone()]);
        assert_eq!(config.subdomain_base_url(&docs), "https://docs.example.com");
    }

    #[test]
    fn test_subdomain_base_url_explicit_strips_trailing_slash() {
        let mut docs = docs_collection_with_subdomain();
        docs.subdomain_base_url = Some("https://docs.example.com/".into());
        let config = make_config("https://example.com", vec![docs.clone()]);
        assert_eq!(config.subdomain_base_url(&docs), "https://docs.example.com");
    }

    #[test]
    fn test_validate_subdomain_base_url_without_subdomain() {
        let mut posts = posts_collection();
        posts.subdomain_base_url = Some("https://blog.example.com".into());
        let config = make_config("https://example.com", vec![posts]);
        let err = config.validate_subdomains().unwrap_err();
        assert!(err.to_string().contains("requires subdomain to be set"));
    }

    #[test]
    fn test_validate_subdomain_base_url_invalid_scheme() {
        let mut docs = docs_collection_with_subdomain();
        docs.subdomain_base_url = Some("ftp://docs.example.com".into());
        let config = make_config("https://example.com", vec![docs]);
        let err = config.validate_subdomains().unwrap_err();
        assert!(err.to_string().contains("must start with http://"));
    }

    #[test]
    fn test_validate_subdomains_duplicate() {
        let mut docs2 = CollectionConfig::preset_pages();
        docs2.subdomain = Some("docs".into());
        let config = make_config(
            "https://example.com",
            vec![docs_collection_with_subdomain(), docs2],
        );
        let err = config.validate_subdomains().unwrap_err();
        assert!(err.to_string().contains("duplicate subdomain 'docs'"));
    }

    #[test]
    fn test_validate_deploy_project_without_subdomain() {
        let mut posts = posts_collection();
        posts.deploy_project = Some("my-project".into());
        let config = make_config("https://example.com", vec![posts]);
        let err = config.validate_subdomains().unwrap_err();
        assert!(err.to_string().contains("requires subdomain"));
    }

    #[test]
    fn test_validate_subdomains_ok() {
        let config = make_config(
            "https://example.com",
            vec![posts_collection(), docs_collection_with_subdomain()],
        );
        assert!(config.validate_subdomains().is_ok());
    }

    #[test]
    fn test_subdomain_config_deserialization() {
        let toml = r#"
[site]
title = "Test"
base_url = "https://example.com"

[[collections]]
name = "docs"
label = "Docs"
directory = "docs"
url_prefix = "/docs"
default_template = "doc.html"
subdomain = "docs"
subdomain_base_url = "https://docs.example.com"
deploy_project = "my-docs"
"#;
        let config: SiteConfig = toml::from_str(toml).unwrap();
        assert_eq!(config.collections[0].subdomain, Some("docs".into()));
        assert_eq!(
            config.collections[0].subdomain_base_url,
            Some("https://docs.example.com".into())
        );
        assert_eq!(config.collections[0].deploy_project, Some("my-docs".into()));
    }

    #[test]
    fn test_subdomain_output_path() {
        let paths = ResolvedPaths {
            root: PathBuf::from("/project"),
            output: PathBuf::from("/project/dist"),
            content: PathBuf::from("/project/content"),
            templates: PathBuf::from("/project/templates"),
            static_dir: PathBuf::from("/project/static"),
            data_dir: PathBuf::from("/project/data"),
            public_dir: PathBuf::from("/project/public"),
            subdomain_output_root: PathBuf::from("/project/dist-subdomains"),
        };
        assert_eq!(
            paths.subdomain_output("docs"),
            PathBuf::from("/project/dist-subdomains/docs")
        );
    }
}
