# Installs FinStruct as a person would, then checks the installed program: it opens its own window, listens on no
# port, ignores an attempt to steer its window from outside, and leaves the data alone when it is removed.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
$program = "$env:LOCALAPPDATA\Programs\FinStruct\FinStruct.exe"
$data = Join-Path $env:RUNNER_TEMP 'installed data'
Start-Process $Setup '/S' -Wait
if (-not (Test-Path $program)) { throw 'The program was not installed' }

$env:FINSTRUCT_DATA = $data
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9555'
$p = Start-Process $program -PassThru
foreach ($i in 1..60) { Start-Sleep 1; $p.Refresh(); if ($p.MainWindowTitle -eq 'FinStruct') { break } }
if ($p.HasExited -or $p.MainWindowTitle -ne 'FinStruct') { throw "The window did not open: '$($p.MainWindowTitle)'" }
Start-Sleep 8
if (-not (Test-Path "$data\finstruct.db")) { throw 'The database was not made' }

# The program and everything it started, the web view included.
$all = Get-CimInstance Win32_Process
$family = @($p.Id)
do { $n = $family.Count; $family = @($family + ($all | Where-Object { $family -contains $_.ParentProcessId }).ProcessId | Select-Object -Unique) } while ($family.Count -gt $n)
if ($family.Count -lt 2) { throw 'The web view did not start' }
$open = Get-NetTCPConnection -State Listen | Where-Object { $family -contains $_.OwningProcess }
if ($open) { throw "A port is open: $($open.LocalPort -join ', ')" }

# A second start says that the program is open; it does not open the data twice.
$q = Start-Process $program -PassThru
Start-Sleep 12; $q.Refresh()
if ($q.MainWindowTitle -eq 'FinStruct') { throw 'The data was opened twice' }
Stop-Process -Id $q.Id -ErrorAction SilentlyContinue

$p.CloseMainWindow() | Out-Null
if (-not $p.WaitForExit(20000)) { throw 'The program did not close' }
Start-Process "$env:LOCALAPPDATA\Programs\FinStruct\Uninstall.exe" '/S' -Wait
foreach ($i in 1..20) { if (-not (Test-Path $program)) { break }; Start-Sleep 1 }
if (Test-Path $program) { throw 'The program was not removed' }
if (-not (Test-Path "$data\finstruct.db")) { throw 'Removing the program removed the data' }
"Installed, opened in its own window ($($family.Count) processes, no open port), closed, removed. The data stayed."
