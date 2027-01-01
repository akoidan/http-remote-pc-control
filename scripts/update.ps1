# Replaces a running http-remote-pc-control on this PC and starts the new one with the same arguments.
# Goes back to the old exe if the new one doesn't work. Must run as Administrator. Writes update.log next to itself.
#   update.ps1 -New C:\Users\me\Downloads\new.exe -Version 3.0.1 [-Port 5525]
# To start it with the API of the server use conhost.exe --headless powershell.exe ..., PowerShell exits without a console.
param([Parameter(Mandatory)] [string] $New, [Parameter(Mandatory)] [string] $Version, [int] $Port = 5525)
$ErrorActionPreference = 'Stop'

function Write-Log([string] $Text) {
    Add-Content -Path (Join-Path $PSScriptRoot 'update.log') -Encoding utf8 -Value "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $Text"
}

function Get-Listener {
    $connection = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($connection) { [int] $connection.OwningProcess }
}

function Wait-Until([scriptblock] $Condition, [int] $Seconds) {
    $end = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $end) {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 200
    }
    return $false
}

# True if it still works a few seconds after the start.
function Start-Server {
    $options = @{ FilePath = $script:exe; WorkingDirectory = $script:folder; PassThru = $true }
    if ($script:arguments) { $options.ArgumentList = $script:arguments }
    $started = Start-Process @options
    $works = (Wait-Until { (Get-Listener) -eq $started.Id -or $started.HasExited } 15) -and -not $started.HasExited
    if ($works) { Start-Sleep 3; $works = (Get-Listener) -eq $started.Id }
    if (-not $works -and -not $started.HasExited) { Stop-Process -Id $started.Id -Force; $started.WaitForExit() }
    return $works
}

try {
    $running = Get-Listener
    if (-not $running) { throw "nothing listens on port $Port" }
    $process = Get-CimInstance Win32_Process -Filter "ProcessId=$running"
    $exe = $process.ExecutablePath
    if (-not $exe) { throw "can't read the path of process $running, not an Administrator?" }
    $folder = Split-Path $exe
    # everything after the exe, which can be in quotes
    $arguments = ($process.CommandLine -replace '^\s*("[^"]*"|\S+)\s*', '').Trim()
    $backup = [IO.Path]::ChangeExtension($exe, '.old.exe')
    Write-Log "Running: $exe $arguments"
    if ($arguments -match '--cert-dir[ =](?!"?([A-Za-z]:|\\\\))') { throw "--cert-dir isn't a full path, it may not be found after a restart" }

    $found = (& $New --version | Out-String).Trim()
    if ($found -ne "http-remote-pc-control $Version") { throw "$New is `"$found`", expected $Version" }

    Stop-Process -Id $running -Force
    if (-not (Wait-Until { -not (Get-Process -Id $running -ErrorAction SilentlyContinue) } 10)) { throw "process $running doesn't stop" }
    try {
        Move-Item $exe $backup -Force
        Move-Item $New $exe
        if (-not (Start-Server)) { throw 'the new version does not work' }
        Write-Log "Updated to $Version"
    } catch {
        Write-Log "Going back: $_"
        if (Test-Path $backup) { Move-Item $backup $exe -Force }
        if (Start-Server) { Write-Log 'The old version is running again' } else { Write-Log 'The old version does not start either' }
        exit 1
    }
} catch {
    Write-Log "Nothing changed: $_"
    exit 1
}
