# ==============================================================================
# Tools Suite Deterministic Ordered Stop Script (PowerShell / Windows)
# ==============================================================================
param(
    [switch]$Quiet,
    [switch]$KeepLogger,
    [int[]]$FallbackPorts = @(8001, 5180)
)

$ErrorActionPreference = "Continue"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$pidFile = Join-Path $root ".pids"

function Write-StopLog {
    param([string]$Message, [string]$Color = "Yellow")
    if (-not $Quiet) { Write-Host $Message -ForegroundColor $Color }
}

function Stop-PidTree {
    param([int]$TargetPid, [string]$Label)
    if (-not $TargetPid -or $TargetPid -le 4) { return }
    $proc = Get-Process -Id $TargetPid -ErrorAction SilentlyContinue
    if ($null -eq $proc) { return }
    Write-StopLog "  [$Label] Stopping PID $TargetPid ($($proc.ProcessName))..." "Yellow"
    & taskkill.exe /PID $TargetPid /T /F 2>$null | Out-Null
    Stop-Process -Id $TargetPid -Force -ErrorAction SilentlyContinue
}

$loggerPid = 0
$loggerOwned = $false
$loggerPort = 9428
$shipperPid = 0
$backendPid = 0
$frontendPid = 0
$stopSentinel = ""
$flushDoneFile = ""
$appPorts = @() + $FallbackPorts

if (Test-Path $pidFile) {
    try {
        $d = Get-Content -Path $pidFile -Raw | ConvertFrom-Json
        if ($d.logger_pid)      { $loggerPid     = [int]$d.logger_pid }
        if ($null -ne $d.logger_owned) { $loggerOwned = [bool]$d.logger_owned }
        if ($d.logger_port)     { $loggerPort    = [int]$d.logger_port }
        if ($d.shipper_pid)     { $shipperPid    = [int]$d.shipper_pid }
        if ($d.backend_pid)     { $backendPid    = [int]$d.backend_pid }
        if ($d.frontend_pid)    { $frontendPid   = [int]$d.frontend_pid }
        if ($d.stop_sentinel)   { $stopSentinel  = [string]$d.stop_sentinel }
        if ($d.flush_done_file) { $flushDoneFile = [string]$d.flush_done_file }
        if ($d.backend_port)    { $appPorts += [int]$d.backend_port }
        if ($d.frontend_port)   { $appPorts += [int]$d.frontend_port }
    } catch {}
}

$appPorts = @($appPorts | Where-Object { $_ -ne $loggerPort } | Select-Object -Unique)

Write-StopLog "[1/3] Stopping application services..." "Cyan"
Stop-PidTree -TargetPid $frontendPid -Label "Frontend"
Stop-PidTree -TargetPid $backendPid  -Label "Backend"

foreach ($port in $appPorts) {
    $conns = Get-NetTCPConnection -State Listen -LocalPort $port -ErrorAction SilentlyContinue
    foreach ($c in $conns) {
        if ($c.OwningProcess -gt 4) {
            Stop-PidTree -TargetPid ([int]$c.OwningProcess) -Label "Port $port"
        }
    }
}

# Confirm all app PIDs & ports are dead before flushing/stopping logger
$allDead = $false
for ($i = 0; $i -lt 50; $i++) {
    $alive = $false
    foreach ($p in @($frontendPid, $backendPid)) {
        if ($p -gt 4 -and (Get-Process -Id $p -ErrorAction SilentlyContinue)) { $alive = $true }
    }
    foreach ($port in $appPorts) {
        if (Get-NetTCPConnection -State Listen -LocalPort $port -ErrorAction SilentlyContinue) { $alive = $true }
    }
    if (-not $alive) { $allDead = $true; break }
    Start-Sleep -Milliseconds 100
}

if (-not $allDead) {
    Write-StopLog "  [WARN] Some app processes lingered; keeping VictoriaLogs alive." "Red"
    exit 1
}

Write-StopLog "[2/3] Flushing log shipper..." "Cyan"
if ($stopSentinel) {
    New-Item -ItemType File -Path $stopSentinel -Force | Out-Null
    if ($flushDoneFile) {
        for ($i = 0; $i -lt 30; $i++) {
            if (Test-Path $flushDoneFile) { break }
            Start-Sleep -Milliseconds 100
        }
    }
}
Stop-PidTree -TargetPid $shipperPid -Label "Shipper"
foreach ($sentinelPath in @($stopSentinel, $flushDoneFile)) {
    if ($sentinelPath -and (Test-Path $sentinelPath)) {
        Remove-Item -Path $sentinelPath -Force -ErrorAction SilentlyContinue
    }
}

Write-StopLog "[3/3] Finalizing VictoriaLogs..." "Cyan"
$otherShippers = Get-CimInstance Win32_Process -Filter "Name='powershell.exe'" -ErrorAction SilentlyContinue |
    Where-Object { $_.CommandLine -like "*ship-logs.ps1*" -and $_.ProcessId -ne $shipperPid }
if ($otherShippers) {
    Write-StopLog "  [VictoriaLogs] Other active log shipper(s) detected; keeping shared VictoriaLogs (PID $loggerPid) running." "DarkGray"
} elseif (-not $KeepLogger -and $loggerOwned -and $loggerPid -gt 4) {
    Stop-PidTree -TargetPid $loggerPid -Label "VictoriaLogs"
} elseif ($loggerPid -gt 4) {
    Write-StopLog "  [VictoriaLogs] Shared/KeepLogger active; leaving PID $loggerPid running." "DarkGray"
}

if (Test-Path $pidFile) { Remove-Item -Path $pidFile -Force -ErrorAction SilentlyContinue }
Write-StopLog "Stopped cleanly." "Green"
