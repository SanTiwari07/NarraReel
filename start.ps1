<#
.SYNOPSIS
  Start NarraReel with one command.

.DESCRIPTION
  Sets everything up the first time (Python ML virtual environment, web app build, and optional
  native Rust binary), then starts the server and opens NarraReel in your browser.
  Uses the native Rust server automatically when built; pass -BuildRust to compile it, or -Python
  to run the fallback Python server.

  Run it from PowerShell:      .\start.ps1
  Build native Rust binary:    .\start.ps1 -BuildRust
  If Windows blocks scripts:   powershell -ExecutionPolicy Bypass -File .\start.ps1

.PARAMETER Port
  Port to serve on (default 8765).

.PARAMETER NoBrowser
  Do not open the browser automatically.

.PARAMETER Rebuild
  Rebuild the web app even if it is already built (use after changing files in frontend/).

.PARAMETER Update
  Reinstall the Python packages (use after pulling new code).

.PARAMETER BuildRust
  Build (or rebuild) the native Rust release binary before starting.

.PARAMETER Python
  Force the Python FastAPI/Uvicorn fallback server even if the Rust binary is built.
#>
[CmdletBinding()]
param(
    [int]$Port = 8765,
    [switch]$NoBrowser,
    [switch]$Rebuild,
    [switch]$Update,
    [switch]$BuildRust,
    [switch]$Python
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

# A guided installation owns its model directory, Python worker and voice choice.
# Do not create a second environment or rebuild with the online default.
$guided = Join-Path $PSScriptRoot '.narrareel\setup.json'
if (Test-Path -LiteralPath $guided -PathType Leaf) {
    $setupPython = Join-Path $PSScriptRoot '.narrareel\venv\Scripts\python.exe'
    if (-not (Test-Path -LiteralPath $setupPython -PathType Leaf)) {
        Fail 'The guided environment is missing. Run python scripts/setup_narrareel.py install --engine <your engine> again.'
    }
    $choice = Get-Content -Raw -LiteralPath $guided | ConvertFrom-Json
    if ($BuildRust -or $Rebuild -or $Update) {
        $runtime = if ($BuildRust -or $choice.native) { 'rust' } else { 'python' }
        Run $setupPython @('scripts/setup_narrareel.py', 'install', '--engine', $choice.choice, '--runtime', $runtime)
    }
    $launch = @('scripts/setup_narrareel.py', 'start', '--port', "$Port")
    if ($Python) { $launch += '--python' }
    if ($NoBrowser) { $launch += '--no-browser' }
    & $setupPython @launch
    exit $LASTEXITCODE
}

# 1. Native Rust binary (optional build, preferred at runtime) -------------------------------
$rustExe = Join-Path $PSScriptRoot 'rust\target\release\narrareel.exe'
if ($BuildRust) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Fail 'Rust (cargo) was not found. Install it with: winget install Rustlang.Rustup  (then open a new terminal)'
    }
    Say 'Building native Rust release binary...'
    Run 'cargo' @('build', '--release', '--manifest-path', 'rust\Cargo.toml')
}
$useRust = (-not $Python) -and (Test-Path $rustExe)

# 2. Python virtual environment (ML sidecar & fallback server) -------------------------------
$venvPython = Join-Path $PSScriptRoot 'venv\Scripts\python.exe'
$dotVenvPython = Join-Path $PSScriptRoot '.venv\Scripts\python.exe'
if ($useRust -and -not [string]::IsNullOrWhiteSpace($env:NARRAREEL_PYTHON)) {
    if (-not (Test-Path -LiteralPath $env:NARRAREEL_PYTHON -PathType Leaf)) {
        Fail 'NARRAREEL_PYTHON must point to an existing Python executable.'
    }
    $venvPython = (Resolve-Path -LiteralPath $env:NARRAREEL_PYTHON).Path
} elseif (-not (Test-Path $venvPython) -and (Test-Path $dotVenvPython)) {
    $venvPython = $dotVenvPython
}
if (-not (Test-Path -LiteralPath $venvPython)) {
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

# 3. Python packages -------------------------------------------------------------------------
$ErrorActionPreference = 'Continue'   # PowerShell 5.1 treats a native command's stderr as an error otherwise
# The checkout itself makes "import narrareel" succeed even in a brand-new environment.
$imports = 'import edge_tts, fontTools, numpy, PIL, pydantic, typer, narrareel.engines.ml_worker'
if (-not $useRust) { $imports += ', fastapi, uvicorn, sse_starlette, multipart' }
& $venvPython -c $imports 2>$null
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
    $installTarget = if ($useRust) { '.' } else { '.[server]' }
    Say "Installing NarraReel Python packages ($installTarget)..."
    Run $venvPython @('-m', 'pip', 'install', '--disable-pip-version-check', '-e', $installTarget)
}

# 4. Web app (frontend) ----------------------------------------------------------------------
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

# 5. ffmpeg (needed to make videos) ----------------------------------------------------------
if (-not (Get-Command ffmpeg -ErrorAction SilentlyContinue)) {
    Warn 'ffmpeg was not found. The app will open, but making videos needs it.'
    Warn 'Install it with: winget install Gyan.FFmpeg  (then open a new terminal)'
}

# 6. Start -----------------------------------------------------------------------------------
$listener = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue
if ($listener) {
    Fail "Port $Port is already in use. NarraReel may already be running at http://127.0.0.1:$Port - or pick another port: .\start.ps1 -Port 8766"
}

if ($useRust) {
    $env:NARRAREEL_PYTHON = $venvPython
    $env:NARRAREEL_ROOT = $PSScriptRoot
    Say "Starting NarraReel (native Rust server) at http://127.0.0.1:$Port  (press Ctrl+C to stop)"
    $serveArgs = @('serve', '--port', "$Port")
    if (-not $NoBrowser) { $serveArgs += '--open' }
    & $rustExe @serveArgs
    exit $LASTEXITCODE
}

if (-not $Python) {
    Warn 'Native Rust binary not built yet; starting Python fallback server. Run .\start.ps1 -BuildRust to enable Rust.'
}
Say "Starting NarraReel (Python server) at http://127.0.0.1:$Port  (press Ctrl+C to stop)"
$serveArgs = @('-m', 'narrareel', 'serve', '--port', "$Port")
if (-not $NoBrowser) { $serveArgs += '--open' }
& $venvPython @serveArgs
exit $LASTEXITCODE
