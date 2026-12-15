<#
.SYNOPSIS
  Start NarraReel with one command.

.DESCRIPTION
  Sets everything up the first time (virtual environment, Python packages, web app build),
  then starts the server and opens NarraReel in your browser. Later runs start in seconds.

  Run it from PowerShell:      .\start.ps1
  If Windows blocks scripts:   powershell -ExecutionPolicy Bypass -File .\start.ps1

.PARAMETER Port
  Port to serve on (default 8765).

.PARAMETER NoBrowser
  Do not open the browser automatically.

.PARAMETER Rebuild
  Rebuild the web app even if it is already built (use after changing files in frontend/).

.PARAMETER Update
  Reinstall the Python packages (use after pulling new code).
#>
[CmdletBinding()]
param(
    [int]$Port = 8765,
    [switch]$NoBrowser,
    [switch]$Rebuild,
    [switch]$Update
)

$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

function Say($msg)  { Write-Host "==> $msg" -ForegroundColor Cyan }
function Warn($msg) { Write-Host "!!  $msg" -ForegroundColor Yellow }
function Fail($msg) {
    Write-Host ""
    Write-Host "ERROR: $msg" -ForegroundColor Red
    exit 1
}
# Run a native command and stop if it fails.
function Run([string]$exe, [string[]]$arguments) {
    & $exe @arguments
    if ($LASTEXITCODE -ne 0) { Fail "Command failed: $exe $($arguments -join ' ')" }
}

# 1. Python virtual environment --------------------------------------------------------------
$venvPython = Join-Path $PSScriptRoot 'venv\Scripts\python.exe'
if (-not (Test-Path $venvPython)) {
    Say 'Creating virtual environment (first run only)...'
    $launcher = $null
    foreach ($candidate in @(@('py', '-3'), @('python'))) {
        if (Get-Command $candidate[0] -ErrorAction SilentlyContinue) { $launcher = $candidate; break }
    }
    if (-not $launcher) {
        Fail 'Python 3.10+ was not found. Install it with: winget install Python.Python.3.12'
    }
    $pyArgs = @()
    if ($launcher.Count -gt 1) { $pyArgs += $launcher[1..($launcher.Count - 1)] }
    $pyArgs += @('-m', 'venv', 'venv')
    Run $launcher[0] $pyArgs
}

# 2. Python packages -------------------------------------------------------------------------
$ErrorActionPreference = 'Continue'   # PowerShell 5.1 treats a native command's stderr as an error otherwise
& $venvPython -c "import fastapi, uvicorn, sse_starlette, narrareel" 2>$null
$needInstall = ($LASTEXITCODE -ne 0) -or $Update
$ErrorActionPreference = 'Stop'
if ($needInstall) {
    # Environments made by other tools (e.g. uv) may not include pip.
    $ErrorActionPreference = 'Continue'
    & $venvPython -m pip --version *> $null
    $hasPip = ($LASTEXITCODE -eq 0)
    $ErrorActionPreference = 'Stop'
    if (-not $hasPip) {
        Say 'Adding pip to the virtual environment...'
        Run $venvPython @('-m', 'ensurepip', '--upgrade')
    }
    Say 'Installing NarraReel and its packages (this can take a few minutes the first time)...'
    Run $venvPython @('-m', 'pip', 'install', '--disable-pip-version-check', '-e', '.[server]')
}

# 3. Web app (frontend) ----------------------------------------------------------------------
$staticIndex = Join-Path $PSScriptRoot 'narrareel\server\static\index.html'
if ($Rebuild -or -not (Test-Path $staticIndex)) {
    if (-not (Get-Command npm -ErrorAction SilentlyContinue)) {
        Fail 'The web app is not built and Node.js was not found. Install it with: winget install OpenJS.NodeJS.LTS  (then open a new terminal)'
    }
    Say 'Building the web app...'
    Push-Location (Join-Path $PSScriptRoot 'frontend')
    try {
        if ($Rebuild -or -not (Test-Path 'node_modules')) { Run 'npm' @('ci') }
        Run 'npm' @('run', 'build:wheel')
    } finally {
        Pop-Location
    }
}

# 4. ffmpeg (needed to make videos) ----------------------------------------------------------
if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) {
    Warn 'ffmpeg was not found. The app will open, but making videos needs it.'
    Warn 'Install it with: winget install Gyan.FFmpeg  (then open a new terminal)'
}

# 5. Start -----------------------------------------------------------------------------------
$listener = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue
if ($listener) {
    Fail "Port $Port is already in use. NarraReel may already be running at http://127.0.0.1:$Port - or pick another port: .\start.ps1 -Port 8766"
}

Say "Starting NarraReel at http://127.0.0.1:$Port  (press Ctrl+C to stop)"
$serveArgs = @('-m', 'narrareel', 'serve', '--port', "$Port")
if (-not $NoBrowser) { $serveArgs += '--open' }
& $venvPython @serveArgs
exit $LASTEXITCODE
