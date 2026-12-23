# Tests for install.ps1: whole installs against a local release server.
#
# Usage (run it with both; each tests the PowerShell that runs it):
#   powershell -NoProfile -ExecutionPolicy Bypass -File tests/install.ps1
#   pwsh -NoProfile -File tests/install.ps1
#
# Keep this file ASCII: Windows PowerShell 5.1 reads it as ANSI.

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$Installer = Join-Path $Root "install.ps1"
$Shell = (Get-Process -Id $PID).Path
$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) "seite-install-test-$([guid]::NewGuid().ToString('N'))"
$Release = Join-Path $Tmp "release\v9.9.9"
$script:Failed = 0

function Check($Name, $Ok, $Detail) {
    if ($Ok) {
        Write-Host "  PASS: $Name"
    } else {
        $script:Failed++
        Write-Host "  FAIL: $Name"
        Write-Host ($Detail | Out-String)
    }
}

# Run an installer script in its own process, as a user would.
function Install($Name, $Script) {
    $env:INSTALL_DIR = Join-Path $Tmp $Name
    # 5.1 turns a child's stderr into errors; judge by the exit code.
    $ErrorActionPreference = "Continue"
    $Output = & $Shell -NoProfile -ExecutionPolicy Bypass -File $Script 2>&1
    $Code = $LASTEXITCODE
    $ErrorActionPreference = "Stop"
    return [pscustomobject]@{
        Code   = $Code
        Output = $Output
        Exe    = Join-Path $env:INSTALL_DIR "seite.exe"
    }
}

$Server = $null
try {
    Write-Host "=== install.ps1 tests (PowerShell $($PSVersionTable.PSVersion)) ==="

    # Any real program will do as the "binary"; both architectures get it.
    New-Item -ItemType Directory -Path $Release -Force | Out-Null
    $Binary = Join-Path $Tmp "seite.exe"
    Copy-Item (Join-Path $env:SystemRoot "System32\whoami.exe") $Binary
    $Archives = "seite-x86_64-pc-windows-msvc.zip", "seite-aarch64-pc-windows-msvc.zip"
    foreach ($Name in $Archives) {
        Compress-Archive -Path $Binary -DestinationPath (Join-Path $Release $Name)
    }
    $Expected = (Get-FileHash $Binary).Hash
    $Sums = Join-Path $Release "checksums-sha256.txt"
    $Good = $Archives | ForEach-Object {
        "$((Get-FileHash (Join-Path $Release $_)).Hash.ToLower())  $_"
    }

    $Listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, 0)
    $Listener.Start()
    $Port = $Listener.LocalEndpoint.Port
    $Listener.Stop()
    $Server = Start-Process python -PassThru -WindowStyle Hidden -ArgumentList @(
        "-m", "http.server", $Port, "--bind", "127.0.0.1", "--directory", "`"$(Join-Path $Tmp 'release')`""
    )
    $env:DOWNLOAD_BASE = "http://127.0.0.1:$Port"
    $env:VERSION = "9.9.9"
    $env:DO_NOT_TRACK = "1"
    Set-Content -Path $Sums -Value $Good -Encoding Ascii
    for ($i = 0; ; $i++) {
        try {
            Invoke-WebRequest "$env:DOWNLOAD_BASE/v9.9.9/checksums-sha256.txt" -UseBasicParsing | Out-Null
            break
        } catch {
            if ($i -ge 50) { throw "the release server never came up" }
            Start-Sleep -Milliseconds 200
        }
    }

    $R = Install "good" $Installer
    Check "installs the binary" (($R.Code -eq 0) -and (Test-Path $R.Exe) -and ((Get-FileHash $R.Exe).Hash -eq $Expected)) $R.Output

    # Issue 153: some 5.1 sessions return no OSArchitecture.
    $Source = [System.IO.File]::ReadAllText($Installer)
    $Detect = '[System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture'
    $NoArch = Join-Path $Tmp "install-no-arch.ps1"
    [System.IO.File]::WriteAllText($NoArch, $Source.Replace($Detect, '$null'))
    Check "the architecture line is where this test expects it" ($Source.Split(@($Detect), [StringSplitOptions]::None).Length -eq 2) "update `$Detect"
    $R = Install "no-arch" $NoArch
    Check "installs when OSArchitecture is empty" (($R.Code -eq 0) -and (Test-Path $R.Exe)) $R.Output

    Set-Content -Path $Sums -Value ($Archives | ForEach-Object { "$('0' * 64)  $_" }) -Encoding Ascii
    $R = Install "tampered" $Installer
    Check "refuses a wrong checksum" (($R.Code -ne 0) -and -not (Test-Path $R.Exe)) $R.Output

    Set-Content -Path $Sums -Value "$('0' * 64)  another-file.zip" -Encoding Ascii
    $R = Install "unlisted" $Installer
    Check "refuses an archive without a checksum" (($R.Code -ne 0) -and -not (Test-Path $R.Exe)) $R.Output
} finally {
    if ($Server) { Stop-Process -Id $Server.Id -Force -ErrorAction SilentlyContinue }
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}

if ($script:Failed) {
    Write-Host "$($script:Failed) failed"
    exit 1
}
Write-Host "All passed"
