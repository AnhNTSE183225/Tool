# ==============================================================================
# Tools Suite Production Runner (Detached by default + Shared VictoriaLogs)
# ==============================================================================
param(
    [switch]$Foreground,
    [int]$BackendPort = 8001,
    [int]$FrontendPort = 5180,
    [int]$LoggerPort = 9428,
    [switch]$SkipLogger
)

$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$utf8NoBom = [System.Text.UTF8Encoding]::new($false)

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$appName = Split-Path -Leaf $root
$pidFile = Join-Path $root ".pids"
$stopScript = Join-Path $root "stop.ps1"
$buildScript = Join-Path $root "build.ps1"
$frontendDir = Join-Path $root "frontend"
$backendDir = Join-Path $root "backend"
$logsDir = Join-Path $root ".logs"

function Find-TechstackHelper {
    param([string]$RelativePath)
    $candidates = @(
        (Join-Path $root $RelativePath),
        "C:\GIT\TECHSTACK\$RelativePath"
    )
    foreach ($cand in $candidates) {
        if ($cand -and (Test-Path $cand)) { return $cand }
    }
    return $null
}

function Find-VictoriaLogsExe {
    $localExe = Join-Path $env:LOCALAPPDATA "VictoriaLogs\bin\victoria-logs-prod.exe"
    if (Test-Path $localExe) { return $localExe }
    $cmd = Get-Command victoria-logs-prod.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cmd) { return $cmd.Source }
    return $null
}

function Test-VictoriaLogsHealthy {
    param([int]$Port)
    try {
        $resp = Invoke-WebRequest -Uri "http://127.0.0.1:$Port/health" -UseBasicParsing -DisableKeepAlive -TimeoutSec 1 -ErrorAction SilentlyContinue
        return ($null -ne $resp -and $resp.StatusCode -eq 200)
    } catch {
        return $false
    }
}

if (Test-Path $stopScript) {
    & $stopScript -Quiet
}

$frontendDist = Join-Path $frontendDir "dist\index.html"
$backendExe = Join-Path $backendDir "target\release\backend.exe"
if ((-not (Test-Path $frontendDist)) -or (-not (Test-Path $backendExe))) {
    Write-Host "Production artifacts missing. Running .\build.ps1 first..." -ForegroundColor Yellow
    & $buildScript
    if ($LASTEXITCODE -ne 0) { throw "Build failed." }
}

if (-not (Test-Path $logsDir)) { New-Item -ItemType Directory -Path $logsDir -Force | Out-Null }

$backendOutLog  = Join-Path $logsDir "backend.out.log"
$backendErrLog  = Join-Path $logsDir "backend.err.log"
$frontendOutLog = Join-Path $logsDir "frontend.out.log"
$frontendErrLog = Join-Path $logsDir "frontend.err.log"
$shipperOutLog  = Join-Path $logsDir "shipper.out.log"
$shipperErrLog  = Join-Path $logsDir "shipper.err.log"
$vlInNull       = Join-Path $logsDir ".vl.stdin"
$shipInNull     = Join-Path $logsDir ".ship.stdin"
$backInNull     = Join-Path $logsDir ".back.stdin"
$frontInNull    = Join-Path $logsDir ".front.stdin"
$stopSentinel   = Join-Path $logsDir ".stop-shipper"
$flushDoneFile  = Join-Path $logsDir ".shipper-flushed"
$shipperCfgPath = Join-Path $logsDir "shipper.config.json"

foreach ($stale in @($stopSentinel, $flushDoneFile)) {
    if (Test-Path $stale) { Remove-Item -Path $stale -Force -ErrorAction SilentlyContinue }
}
foreach ($logFile in @($backendOutLog, $backendErrLog, $frontendOutLog, $frontendErrLog, $shipperOutLog, $shipperErrLog, $vlInNull, $shipInNull, $backInNull, $frontInNull)) {
    [System.IO.File]::WriteAllText($logFile, "", $utf8NoBom)
}

$loggerPid = 0
$loggerOwned = $false
$shipperPid = 0

if (-not $SkipLogger) {
    $vlExe = Find-VictoriaLogsExe
    if (-not $vlExe) {
        $installPs1 = Find-TechstackHelper -RelativePath "observability\install.ps1"
        if ($installPs1) {
            & $installPs1
            $vlExe = Find-VictoriaLogsExe
        }
    }

    if ($vlExe) {
        if (Test-VictoriaLogsHealthy -Port $LoggerPort) {
            $existingConn = Get-NetTCPConnection -State Listen -LocalPort $LoggerPort -ErrorAction SilentlyContinue | Select-Object -First 1
            if ($existingConn) { $loggerPid = [int]$existingConn.OwningProcess }
            Write-Host "[Observability] Reusing existing VictoriaLogs on 127.0.0.1:$LoggerPort (PID: $loggerPid)." -ForegroundColor DarkGray
        } else {
            $vlDataDir = Join-Path $env:LOCALAPPDATA "VictoriaLogs\data"
            if (-not (Test-Path $vlDataDir)) { New-Item -ItemType Directory -Path $vlDataDir -Force | Out-Null }
            $vlOutLog = Join-Path $logsDir "victoria-logs.out.log"
            $vlErrLog = Join-Path $logsDir "victoria-logs.err.log"

            Write-Host "[1/3] Starting VictoriaLogs on 127.0.0.1:$LoggerPort..." -ForegroundColor Cyan
            $vlProc = Start-Process `
                -FilePath $vlExe `
                -ArgumentList @("-storageDataPath=`"$vlDataDir`"", "-retentionPeriod=30d", "-httpListenAddr=127.0.0.1:$LoggerPort", "-loggerFormat=json") `
                -WorkingDirectory $root `
                -RedirectStandardInput $vlInNull `
                -RedirectStandardOutput $vlOutLog `
                -RedirectStandardError $vlErrLog `
                -WindowStyle Hidden `
                -PassThru

            $loggerPid = $vlProc.Id
            $loggerOwned = $true
            $vlHealthy = $false
            for ($i = 0; $i -lt 50; $i++) {
                Start-Sleep -Milliseconds 100
                if (Test-VictoriaLogsHealthy -Port $LoggerPort) { $vlHealthy = $true; break }
                if ($vlProc.HasExited) { break }
            }
            if (-not $vlHealthy) {
                throw "VictoriaLogs (PID $loggerPid) failed to become healthy on http://127.0.0.1:$LoggerPort/health. See $vlErrLog."
            }
        }

        $shipperScript = Find-TechstackHelper -RelativePath "observability\ship-logs.ps1"
        if ($shipperScript) {
            $shipperCfg = [ordered]@{
                app             = $appName
                stop_sentinel   = $stopSentinel
                flush_done_file = $flushDoneFile
                sources         = @(
                    @{ service = "backend";  stream = "stdout"; path = $backendOutLog },
                    @{ service = "backend";  stream = "stderr"; path = $backendErrLog },
                    @{ service = "frontend"; stream = "stdout"; path = $frontendOutLog },
                    @{ service = "frontend"; stream = "stderr"; path = $frontendErrLog }
                )
            }
            [System.IO.File]::WriteAllText($shipperCfgPath, ($shipperCfg | ConvertTo-Json -Depth 5), $utf8NoBom)

            $shipProc = Start-Process `
                -FilePath "powershell.exe" `
                -ArgumentList @("-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", "`"$shipperScript`"", "-ConfigPath", "`"$shipperCfgPath`"", "-IngestUrl", "`"http://127.0.0.1:$LoggerPort/insert/jsonline?_stream_fields=app,service,host&_msg_field=message&_time_field=timestamp`"") `
                -WorkingDirectory $root `
                -RedirectStandardInput $shipInNull `
                -RedirectStandardOutput $shipperOutLog `
                -RedirectStandardError $shipperErrLog `
                -WindowStyle Hidden `
                -PassThru
            $shipperPid = $shipProc.Id
        }
    }
}

$prevProfile = $env:PROFILE
$prevLogFormat = $env:LOG_FORMAT
$prevRustBacktrace = $env:RUST_BACKTRACE
$prevAppServerPort = $env:APP__SERVER__PORT

Write-Host "Starting Tools Suite (Backend: $BackendPort, Frontend: $FrontendPort)..." -ForegroundColor Green

try {
    $env:PROFILE = "PROD"
    if (-not $env:LOG_FORMAT) { $env:LOG_FORMAT = "json" }
    if (-not $env:RUST_BACKTRACE) { $env:RUST_BACKTRACE = "1" }
    $env:APP__SERVER__PORT = "$BackendPort"

    $backProc = Start-Process `
        -FilePath $backendExe `
        -WorkingDirectory $backendDir `
        -RedirectStandardInput $backInNull `
        -RedirectStandardOutput $backendOutLog `
        -RedirectStandardError $backendErrLog `
        -WindowStyle Hidden `
        -PassThru
} finally {
    $env:PROFILE = $prevProfile
    $env:LOG_FORMAT = $prevLogFormat
    $env:RUST_BACKTRACE = $prevRustBacktrace
    $env:APP__SERVER__PORT = $prevAppServerPort
}

$nodeExe = (Get-Command node.exe -CommandType Application | Select-Object -First 1).Source
$viteBin = Join-Path $frontendDir "node_modules\vite\bin\vite.js"
$frontProc = Start-Process `
    -FilePath $nodeExe `
    -ArgumentList @("`"$viteBin`"", "preview", "--port", "$FrontendPort", "--host") `
    -WorkingDirectory $frontendDir `
    -RedirectStandardInput $frontInNull `
    -RedirectStandardOutput $frontendOutLog `
    -RedirectStandardError $frontendErrLog `
    -WindowStyle Hidden `
    -PassThru

$pidPayload = [ordered]@{
    logger_pid      = $loggerPid
    logger_owned    = $loggerOwned
    logger_port     = $LoggerPort
    shipper_pid     = $shipperPid
    backend_pid     = $backProc.Id
    frontend_pid    = $frontProc.Id
    backend_port    = $BackendPort
    frontend_port   = $FrontendPort
    logs_dir        = $logsDir
    stop_sentinel   = $stopSentinel
    flush_done_file = $flushDoneFile
    started_at      = (Get-Date).ToString("o")
}
[System.IO.File]::WriteAllText($pidFile, ($pidPayload | ConvertTo-Json -Depth 4), $utf8NoBom)

$ready = $false
for ($i = 0; $i -lt 80; $i++) {
    Start-Sleep -Milliseconds 100
    try {
        $b = Invoke-WebRequest -Uri "http://127.0.0.1:$BackendPort/api/status" -UseBasicParsing -DisableKeepAlive -TimeoutSec 1 -ErrorAction SilentlyContinue
        $f = Invoke-WebRequest -Uri "http://127.0.0.1:$FrontendPort" -UseBasicParsing -DisableKeepAlive -TimeoutSec 1 -ErrorAction SilentlyContinue
        if ($b.StatusCode -eq 200 -and $f.StatusCode -eq 200) {
            $ready = $true
            break
        }
    } catch {}
}

if (-not $ready) {
    Write-Host "WARNING: Services started but readiness probe timed out. Check $logsDir." -ForegroundColor Yellow
} else {
    Write-Host "  UI:      http://localhost:$FrontendPort" -ForegroundColor Cyan
    Write-Host "  API:     http://127.0.0.1:$BackendPort/api/status" -ForegroundColor DarkGray
    Write-Host "  Logs UI: http://127.0.0.1:$LoggerPort/select/vmui/" -ForegroundColor DarkGray
}

if (-not $Foreground) {
    Write-Host "Running in detached mode. Use .\stop.ps1 to stop." -ForegroundColor Green
    exit 0
}

Write-Host "Foreground mode active (Ctrl+C to stop)..." -ForegroundColor Yellow
$tailStates = @(
    [PSCustomObject]@{ Prefix = "Backend";  Color = "Cyan";    Path = $backendOutLog;  Offset = [long]0; Carry = "" },
    [PSCustomObject]@{ Prefix = "Backend";  Color = "Red";     Path = $backendErrLog;  Offset = [long]0; Carry = "" },
    [PSCustomObject]@{ Prefix = "Frontend"; Color = "Magenta"; Path = $frontendOutLog; Offset = [long]0; Carry = "" },
    [PSCustomObject]@{ Prefix = "Frontend"; Color = "Red";     Path = $frontendErrLog; Offset = [long]0; Carry = "" }
)

function Drain-LiveConsoleLogs {
    param([array]$States)
    foreach ($st in $States) {
        if (-not (Test-Path $st.Path)) { continue }
        try {
            $fs = [System.IO.File]::Open($st.Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete)
            try {
                if ($fs.Length -lt $st.Offset) { $st.Offset = 0; $st.Carry = "" }
                if ($fs.Length -gt $st.Offset) {
                    $fs.Seek($st.Offset, [System.IO.SeekOrigin]::Begin) | Out-Null
                    $remaining = [int][Math]::Min(($fs.Length - $st.Offset), 262144)
                    $buf = New-Object byte[] $remaining
                    $read = $fs.Read($buf, 0, $remaining)
                    $st.Offset += $read
                    if ($read -gt 0) {
                        $parts = ($st.Carry + $utf8NoBom.GetString($buf, 0, $read)).Split("`n")
                        for ($i = 0; $i -lt ($parts.Length - 1); $i++) {
                            $line = $parts[$i].TrimEnd("`r")
                            if ($line) { Write-Host "[$($st.Prefix)] $line" -ForegroundColor $st.Color }
                        }
                        $st.Carry = $parts[$parts.Length - 1]
                    }
                }
            } finally { $fs.Dispose() }
        } catch {}
    }
}

$script:shutdownRequested = $false
try {
    trap [System.Management.Automation.PipelineStoppedException] {
        $script:shutdownRequested = $true
        Write-Host "`nCtrl+C detected. Stopping apps cleanly..." -ForegroundColor Yellow
        continue
    }
    while (-not $script:shutdownRequested) {
        Drain-LiveConsoleLogs -States $tailStates
        if (-not (Get-Process -Id $backProc.Id -ErrorAction SilentlyContinue)) {
            Drain-LiveConsoleLogs -States $tailStates
            Write-Host "Backend process (PID $($backProc.Id)) terminated." -ForegroundColor Red
            break
        }
        if (-not (Get-Process -Id $frontProc.Id -ErrorAction SilentlyContinue)) {
            Drain-LiveConsoleLogs -States $tailStates
            Write-Host "Frontend process (PID $($frontProc.Id)) terminated." -ForegroundColor Red
            break
        }
        Start-Sleep -Milliseconds 150
    }
} finally {
    & $stopScript -Quiet
}
