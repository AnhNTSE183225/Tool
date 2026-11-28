# ==============================================================================
# Tools Suite Zero-Assumption Production Build Script (PowerShell / Windows)
# ==============================================================================
param(
    [switch]$Clean,
    [switch]$SkipFrontend,
    [switch]$SkipBackend
)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$frontendDir = Join-Path $root "frontend"
$backendDir = Join-Path $root "backend"
$stopScript = Join-Path $root "stop.ps1"

$sw = [System.Diagnostics.Stopwatch]::StartNew()

Write-Host ""
Write-Host "==================================================================" -ForegroundColor Cyan
Write-Host "       Tools Suite ZERO-ASSUMPTION PRODUCTION BUILD" -ForegroundColor Cyan
Write-Host "==================================================================" -ForegroundColor Cyan
Write-Host ""

function Refresh-SessionPath {
    $machinePath = [System.Environment]::GetEnvironmentVariable("Path", "Machine")
    $userPath = [System.Environment]::GetEnvironmentVariable("Path", "User")
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    $env:Path = "$cargoBin;$userPath;$machinePath"
}

function Test-CommandExists {
    param([string]$CommandName)
    $cmd = Get-Command $CommandName -ErrorAction SilentlyContinue | Select-Object -First 1
    return $null -ne $cmd
}

function Install-ViaWinget {
    param([string]$PackageId, [string]$DisplayName, [string]$ExtraArgs = "")
    if (-not (Test-CommandExists "winget")) { return $false }
    Write-Host "  [AUTO-INSTALL] Installing $DisplayName ($PackageId) via winget..." -ForegroundColor Yellow
    $argList = "install --id $PackageId --exact --silent --accept-package-agreements --accept-source-agreements $ExtraArgs"
    $proc = Start-Process -FilePath "winget" -ArgumentList $argList -Wait -PassThru -NoNewWindow
    Refresh-SessionPath
    return ($proc.ExitCode -eq 0)
}

function Throw-MissingDependency {
    param([string]$DependencyName, [string]$Purpose, [string]$DownloadUrl, [string]$InstallCommand)
    Write-Host ""
    Write-Host " [ERROR] FATAL: MISSING REQUIRED BUILD ENVIRONMENT DEPENDENCY" -ForegroundColor Red
    Write-Host "  Missing Component : $DependencyName" -ForegroundColor Yellow
    Write-Host "  Required For      : $Purpose" -ForegroundColor Gray
    Write-Host "  Download URL      : $DownloadUrl" -ForegroundColor Cyan
    Write-Host "  Manual Command    : $InstallCommand" -ForegroundColor Green
    throw "Build aborted: Missing dependency '$DependencyName'."
}

function Test-MsvcLinkerInstalled {
    if (Test-CommandExists "cl.exe") { return $true }
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $vcPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
        if ($vcPath) { return $true }
    }
    return $false
}

Write-Host "[Phase 0] Running Zero-Assumption Toolchain & Dependency Checklist..." -ForegroundColor Cyan
Refresh-SessionPath

if (-not (Test-CommandExists "git")) {
    if (-not (Install-ViaWinget -PackageId "Git.Git" -DisplayName "Git SCM") -or -not (Test-CommandExists "git")) {
        Throw-MissingDependency -DependencyName "Git" -Purpose "Source control & Cargo dependencies" -DownloadUrl "https://git-scm.com/download/win" -InstallCommand "winget install Git.Git"
    }
}
Write-Host "  [OK] Git SCM verified" -ForegroundColor Green

if (-not $SkipBackend -and (Test-Path $backendDir)) {
    if (-not (Test-MsvcLinkerInstalled)) {
        $installed = Install-ViaWinget -PackageId "Microsoft.VisualStudio.2022.BuildTools" -DisplayName "Visual Studio 2022 C++ Build Tools (MSVC Linker)" -ExtraArgs '--override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"'
        if (-not $installed -or -not (Test-MsvcLinkerInstalled)) {
            Throw-MissingDependency -DependencyName "MSVC C++ Build Tools" -Purpose "Rust native linking on Windows" -DownloadUrl "https://visualstudio.microsoft.com/visual-cpp-build-tools/" -InstallCommand "winget install Microsoft.VisualStudio.2022.BuildTools --override `"--passive --add Microsoft.VisualStudio.Workload.VCTools`""
        }
    }
    Write-Host "  [OK] MSVC C++ Linker verified" -ForegroundColor Green

    if (-not (Test-CommandExists "cargo")) {
        if (-not (Install-ViaWinget -PackageId "Rustlang.Rustup" -DisplayName "Rust Toolchain") -or -not (Test-CommandExists "cargo")) {
            Throw-MissingDependency -DependencyName "Rust Toolchain (cargo/rustc)" -Purpose "Compiling Rust backend" -DownloadUrl "https://rustup.rs/" -InstallCommand "winget install Rustlang.Rustup"
        }
    }
    Write-Host "  [OK] Rust Toolchain verified: $(rustc --version)" -ForegroundColor Green
}

if (-not $SkipFrontend -and (Test-Path $frontendDir)) {
    if (-not (Test-CommandExists "node")) {
        if (-not (Install-ViaWinget -PackageId "OpenJS.NodeJS.LTS" -DisplayName "Node.js LTS") -or -not (Test-CommandExists "node")) {
            Throw-MissingDependency -DependencyName "Node.js LTS" -Purpose "Frontend build & Vite preview" -DownloadUrl "https://nodejs.org/" -InstallCommand "winget install OpenJS.NodeJS.LTS"
        }
    }
    Write-Host "  [OK] Node.js verified: $(node --version)" -ForegroundColor Green

    if (-not (Test-CommandExists "pnpm.cmd")) {
        try { & corepack enable 2>$null; & corepack prepare pnpm@latest --activate 2>$null } catch {}
        Refresh-SessionPath
        if (-not (Test-CommandExists "pnpm.cmd")) {
            $null = Install-ViaWinget -PackageId "pnpm.pnpm" -DisplayName "pnpm"
        }
        if (-not (Test-CommandExists "pnpm.cmd")) {
            Throw-MissingDependency -DependencyName "pnpm" -Purpose "Frontend package management" -DownloadUrl "https://pnpm.io/installation" -InstallCommand "corepack enable && corepack prepare pnpm@latest --activate"
        }
    }
    Write-Host "  [OK] pnpm verified: $(pnpm --version)" -ForegroundColor Green
}

if (Test-Path $stopScript) {
    Write-Host "[Pre-Build] Stopping active services to unlock binaries..." -ForegroundColor Yellow
    & $stopScript -Quiet
}

if ($Clean) {
    Write-Host "[Clean] Removing previous build artifacts..." -ForegroundColor Yellow
    $dist = Join-Path $frontendDir "dist"
    if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
    $target = Join-Path $backendDir "target"
    if (Test-Path $target) { Remove-Item -Recurse -Force $target }
}

if (-not $SkipFrontend) {
    Write-Host "[Step 1/2] Building SolidJS Frontend Production Bundle..." -ForegroundColor Magenta
    Push-Location $frontendDir
    try {
        if ($Clean -or -not (Test-Path (Join-Path $frontendDir "node_modules"))) {
            & pnpm.cmd install --frozen-lockfile
            if ($LASTEXITCODE -ne 0) {
                & pnpm.cmd install
                if ($LASTEXITCODE -ne 0) { throw "pnpm install failed." }
            }
        }
        & pnpm.cmd run build
        if ($LASTEXITCODE -ne 0) { throw "Frontend build failed." }
    } finally {
        Pop-Location
    }
    if (-not (Test-Path (Join-Path $frontendDir "dist\index.html"))) {
        throw "frontend/dist/index.html missing after build."
    }
    Write-Host "  Frontend build succeeded!" -ForegroundColor Green
}

if (-not $SkipBackend) {
    Write-Host "[Step 2/2] Compiling Rust Backend (--release, Shared Cargo Target Cache)..." -ForegroundColor Cyan
    Push-Location $backendDir
    try {
        $meta = & cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
        $localTargetDir = Join-Path $backendDir "target"
        $cargoTargetDir = $meta.target_directory
        if ([System.IO.Path]::GetFullPath($cargoTargetDir) -ieq [System.IO.Path]::GetFullPath($localTargetDir)) {
            $env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA "cargo-target"
            $cargoTargetDir = $env:CARGO_TARGET_DIR
        }

        $pkg = $meta.packages | Select-Object -First 1
        $pkgName = $pkg.name

        if ($Clean) {
            if ($pkgName) { & cargo clean -p $pkgName } else { & cargo clean }
        }

        & cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "Cargo release build failed." }

        $builtExe = Join-Path $cargoTargetDir "release\backend.exe"
        if (-not (Test-Path $builtExe)) {
            throw "Expected binary missing at $builtExe after build."
        }
        $localReleaseDir = Join-Path $localTargetDir "release"
        if (-not (Test-Path $localReleaseDir)) {
            New-Item -ItemType Directory -Path $localReleaseDir -Force | Out-Null
        }
        $localExe = Join-Path $localReleaseDir "backend.exe"
        if ([System.IO.Path]::GetFullPath($builtExe) -ine [System.IO.Path]::GetFullPath($localExe)) {
            Copy-Item -Path $builtExe -Destination $localExe -Force
        }
    } finally {
        Pop-Location
    }
    if (-not (Test-Path (Join-Path $backendDir "target\release\backend.exe"))) {
        throw "backend/target/release/backend.exe missing after build."
    }
    Write-Host "  Backend release build succeeded!" -ForegroundColor Green
}

$sw.Stop()
$elapsed = [Math]::Round($sw.Elapsed.TotalSeconds, 1)
Write-Host ""
Write-Host "==================================================================" -ForegroundColor Green
Write-Host "  Tools Suite Production Build Completed in ${elapsed}s!" -ForegroundColor Green
Write-Host "==================================================================" -ForegroundColor Green
Write-Host "  Run .\start.ps1 to launch detached, or .\start.ps1 -Foreground" -ForegroundColor Cyan
