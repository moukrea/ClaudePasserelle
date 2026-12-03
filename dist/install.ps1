# Claude Passerelle installer for Windows. Installs or updates, for the current user only.
#
#   irm https://github.com/moukrea/ClaudePasserelle/releases/latest/download/install.ps1 | iex
#
# The daemon then installs itself and the app in %LOCALAPPDATA%\Programs\ClaudePasserelle, starts with
# your Windows session, adds a Start menu shortcut and wires Claude Code (`passerelle install`),
# backing up %USERPROFILE%\.claude\settings.json before touching it.
#
# Options (environment):
#   PASSERELLE_VERSION=1.2.3     a given release instead of the latest
#   PASSERELLE_ARCHIVE=path      install from a local archive (development)
#   PASSERELLE_NO_LAUNCH=1       do not open the app at the end

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$repo = 'moukrea/ClaudePasserelle'
$asset = 'claude-passerelle-windows-x86_64.zip'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\ClaudePasserelle'
$tmp = Join-Path ([IO.Path]::GetTempPath()) ('passerelle-' + [guid]::NewGuid())
New-Item -ItemType Directory -Force -Path $tmp | Out-Null

try {
    $zip = Join-Path $tmp $asset
    if ($env:PASSERELLE_ARCHIVE) {
        Copy-Item $env:PASSERELLE_ARCHIVE $zip
    } else {
        if ($env:PASSERELLE_VERSION) {
            $base = "https://github.com/$repo/releases/download/v$($env:PASSERELLE_VERSION.TrimStart('v'))"
        } else {
            $base = "https://github.com/$repo/releases/latest/download"
        }
        try { Write-Host 'Downloading Claude Passerelle...' } catch { }
        Invoke-WebRequest "$base/$asset" -OutFile $zip -UseBasicParsing
        Invoke-WebRequest "$base/SHA256SUMS" -OutFile (Join-Path $tmp 'SHA256SUMS') -UseBasicParsing
        $line = Get-Content (Join-Path $tmp 'SHA256SUMS') | Where-Object { $_ -like "* $asset" } | Select-Object -First 1
        if (-not $line) { throw 'the release has no checksum for this download' }
        $want = ($line -split ' ')[0].ToLower()
        $got = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
        if ($want -ne $got) { throw 'the download is corrupted (checksum mismatch)' }
    }

    if (-not (Get-Command claude -ErrorAction SilentlyContinue)) {
        try { Write-Warning 'Claude Code (claude) was not found on this machine: install it first, Claude Passerelle routes its requests.' } catch { }
    }

    # Stop the running copies (the window and the service) so their files can be replaced.
    Get-Process -Name passerelle-app, passerelle -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 800

    $x = Join-Path $tmp 'x'
    Expand-Archive -Path $zip -DestinationPath $x -Force

    # The daemon copies itself and the app to $dir, puts $dir on your PATH, adds the Start menu
    # shortcut and the session start entry, waits for the proxy to answer, then wires Claude Code.
    try { Write-Host 'Installing Claude Passerelle...' } catch { }
    & (Join-Path $x 'passerelle.exe') install
    if ($LASTEXITCODE -ne 0) { throw "passerelle install failed; run '$dir\passerelle.exe doctor' for details" }

    if (-not $env:PASSERELLE_NO_LAUNCH) {
        Start-Process -FilePath (Join-Path $dir 'passerelle-app.exe')
    }
    try { Write-Host 'Claude Passerelle is installed. New Claude Code sessions go through it.' -ForegroundColor Green } catch { }
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
