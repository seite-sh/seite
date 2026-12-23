# install.ps1 - Install the seite static site generator on Windows
#
# Usage:
#   irm https://seite.sh/install.ps1 | iex
#
# Options (via environment variables):
#   $env:VERSION        Pin to a specific release (e.g., $env:VERSION = "v0.21.0")
#   $env:INSTALL_DIR    Override install location (default: ~\.local\bin)
#   $env:DOWNLOAD_BASE  Override download base URL (default: https://seite.sh/download)

$ErrorActionPreference = "Stop"

$Repo = "seite-sh/seite"
$Binary = "seite.exe"
$DefaultInstallDir = Join-Path $HOME ".local\bin"
$InstallDir = if ($env:INSTALL_DIR) { $env:INSTALL_DIR } else { $DefaultInstallDir }
$DownloadBase = if ($env:DOWNLOAD_BASE) { $env:DOWNLOAD_BASE } else { "https://seite.sh/download" }

function Write-Info($msg) { Write-Host "info  $msg" -ForegroundColor Green }
function Write-Warn($msg) { Write-Host "warn  $msg" -ForegroundColor Yellow }
function Write-Err($msg) { Write-Host "error $msg" -ForegroundColor Red }

# --- Detect architecture ---
# RuntimeInformation.OSArchitecture can come back empty in Windows PowerShell
# 5.1 (https://github.com/seite-sh/seite/issues/153), so fall back to the
# PROCESSOR_* variables every Windows version sets. PROCESSOR_ARCHITEW6432 is
# the native architecture when this PowerShell process is 32-bit (or emulated)
# on a 64-bit system; PROCESSOR_ARCHITECTURE is the process architecture.
$Arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture
if (-not $Arch) {
    $Arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
}
$ArchName = "$Arch".Trim().ToLowerInvariant()
if ($ArchName -eq "x64" -or $ArchName -eq "amd64") {
    $Target = "x86_64-pc-windows-msvc"
} elseif ($ArchName -eq "arm64") {
    $Target = "aarch64-pc-windows-msvc"
} else {
    Write-Err "Unsupported architecture: $Arch"
    Write-Host "  Install from source instead: cargo install seite"
    exit 1
}

# --- Resolve version ---
if ($env:VERSION) {
    $Version = $env:VERSION
    if (-not $Version.StartsWith("v")) { $Version = "v$Version" }
} else {
    Write-Info "Fetching latest release..."

    # Try domain version endpoint first
    try {
        $VersionTxt = (Invoke-WebRequest -Uri "https://seite.sh/version.txt" -UseBasicParsing).Content.Trim()
        if ($VersionTxt) {
            $Version = $VersionTxt
        }
    } catch {
        $Version = $null
    }

    # Fallback to GitHub API
    if (-not $Version) {
        try {
            $Release = Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest"
            $Version = $Release.tag_name
        } catch {
            Write-Err "Could not determine latest release version."
            Write-Host '  Try pinning a version: $env:VERSION = "v0.21.0"'
            exit 1
        }
    }

    if (-not $Version) {
        Write-Err "Could not determine latest release version."
        Write-Host '  Try pinning a version: $env:VERSION = "v0.21.0"'
        exit 1
    }
}

$Archive = "seite-$Target.zip"
$DownloadUrl = "$DownloadBase/$Version/$Archive"
$ChecksumsUrl = "$DownloadBase/$Version/checksums-sha256.txt"

Write-Info "Installing seite $Version for $Target"

# --- Download ---
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) "seite-install-$([guid]::NewGuid().ToString('N').Substring(0,8))"
New-Item -ItemType Directory -Path $TmpDir -Force | Out-Null

try {
    Write-Info "Downloading $Archive..."
    Invoke-WebRequest -Uri $DownloadUrl -OutFile (Join-Path $TmpDir $Archive) -UseBasicParsing
    Invoke-WebRequest -Uri $ChecksumsUrl -OutFile (Join-Path $TmpDir "checksums-sha256.txt") -UseBasicParsing

    # --- Verify checksum ---
    $ActualHash = (Get-FileHash (Join-Path $TmpDir $Archive) -Algorithm SHA256).Hash.ToLower()
    $ChecksumLine = Get-Content (Join-Path $TmpDir "checksums-sha256.txt") | Where-Object { $_ -match $Archive }
    if ($ChecksumLine) {
        $ExpectedHash = ($ChecksumLine -split '\s+')[0].ToLower()
        if ($ActualHash -ne $ExpectedHash) {
            Write-Err "Checksum verification failed!"
            Write-Host "  Expected: $ExpectedHash"
            Write-Host "  Actual:   $ActualHash"
            exit 1
        }
        Write-Info "Checksum verified"
    } else {
        Write-Err "No checksum published for $Archive; not installing it."
        exit 1
    }

    # --- Extract and install ---
    Expand-Archive -Path (Join-Path $TmpDir $Archive) -DestinationPath $TmpDir -Force

    if (-not (Test-Path $InstallDir)) {
        New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    }

    Copy-Item (Join-Path $TmpDir $Binary) (Join-Path $InstallDir $Binary) -Force
    Write-Info "Installed seite to $(Join-Path $InstallDir $Binary)"

    # --- Anonymous install telemetry (best-effort; never blocks or fails) ---
    # The CLI's opt-out rules (src/telemetry.rs), in its order: DO_NOT_TRACK
    # (any value) disables; SEITE_TELEMETRY=0/off/false/no/disable(d) disables
    # and 1/on/true/yes/enable(d) enables, even in CI; otherwise CI (any
    # value) disables; otherwise a saved `seite telemetry off|on`
    # (%USERPROFILE%\.seite\telemetry.json) decides.
    $TelemetryFlag = "$env:SEITE_TELEMETRY".Trim().ToLowerInvariant()
    $SendTelemetry = $true
    if ("$env:DO_NOT_TRACK".Trim()) {
        $SendTelemetry = $false
    } elseif ($TelemetryFlag -in @('0','off','false','no','disable','disabled')) {
        $SendTelemetry = $false
    } elseif ($TelemetryFlag -in @('1','on','true','yes','enable','enabled')) {
        $SendTelemetry = $true
    } elseif ("$env:CI".Trim()) {
        $SendTelemetry = $false
    } elseif ($env:USERPROFILE) {
        $TelemetryConfig = Join-Path $env:USERPROFILE '.seite\telemetry.json'
        if (Test-Path -LiteralPath $TelemetryConfig -PathType Leaf) {
            try {
                if ((Get-Content -LiteralPath $TelemetryConfig -Raw | ConvertFrom-Json).enabled -eq $false) {
                    $SendTelemetry = $false
                }
            } catch {}
        }
    }
    if ($SendTelemetry) {
        $TelemetryEndpoint = if ($env:SEITE_TELEMETRY_ENDPOINT) { $env:SEITE_TELEMETRY_ENDPOINT } else { 'https://who.seite.sh/api/event' }
        $TelemetryArch = ($Target -split '-')[0]
        $TelemetryBody = @{
            name   = 'install'
            domain = 'cli.seite.sh'
            url    = 'https://cli.seite.sh/install'
            props  = @{ version = $Version; os = 'windows'; arch = $TelemetryArch; source = 'install.ps1' }
        } | ConvertTo-Json -Compress
        Start-Job -ScriptBlock {
            param($u, $b)
            try {
                Invoke-RestMethod -Uri $u -Method Post -Body $b -ContentType 'application/json' `
                    -TimeoutSec 2 -UserAgent 'seite-installer' -UseBasicParsing | Out-Null
            } catch {}
        } -ArgumentList $TelemetryEndpoint, $TelemetryBody | Out-Null
    }

    # --- Check PATH ---
    $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($UserPath -notlike "*$InstallDir*") {
        Write-Warn "$InstallDir is not in your PATH"
        Write-Host ""
        Write-Host "  Add it by running:"
        Write-Host ""
        Write-Host "    [Environment]::SetEnvironmentVariable('Path', `"$InstallDir;`$env:Path`", 'User')"
        Write-Host ""
        Write-Host "  Then restart your terminal."
        Write-Host ""
    }

    # --- Verify ---
    $SeiteExe = Join-Path $InstallDir $Binary
    if (Test-Path $SeiteExe) {
        # Windows PowerShell 5.1 turns any stderr output into a terminating
        # error here; the install is done, so that must not fail it.
        $InstalledVersion = $null
        try { $InstalledVersion = & $SeiteExe --version 2>$null } catch {}
        if ($InstalledVersion) {
            Write-Info "Done! $InstalledVersion"
        } else {
            Write-Info "Done! Run 'seite --version' to verify."
        }
    }
} finally {
    Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}
