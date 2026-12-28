# Installs FinStruct as a person would, then checks the installed program: it opens its own window, listens on no
# port, ignores an attempt to steer its window from outside, and leaves the data alone when it is removed.
# A stand-in for version 3 (program, registry, shortcuts, data) must be the same after every step.
# With -Before, that older installer goes in first, makes its data, and the new one goes over it.
param([Parameter(Mandatory)][string]$Setup, [string]$Before)
$ErrorActionPreference = 'Stop'
$title = 'FinStruct 4.1'
$old = 'FinStruct 4.0'
$folder = "$env:LOCALAPPDATA\Programs\FinStruct 4"
$program = "$folder\FinStruct.exe"
# The usual place, so that this also proves where the program puts its data by itself.
$data = "$env:LOCALAPPDATA\FinStruct 4"
$desktop = [Environment]::GetFolderPath('Desktop')
$menu = [Environment]::GetFolderPath('Programs')
Remove-Item Env:FINSTRUCT_DATA -ErrorAction SilentlyContinue

$files3 = "$env:LOCALAPPDATA\Programs\FinStruct\FinStruct.exe", "$env:LOCALAPPDATA\Programs\FinStruct\Uninstall.exe",
          "$env:LOCALAPPDATA\FinStruct\finstruct.db", "$desktop\FinStruct.lnk", "$menu\FinStruct.lnk"
$keys3 = 'HKCU:\Software\FinStruct', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\FinStruct'
foreach ($x in $files3 + $keys3 + $folder + $data) { if (Test-Path $x) { throw "This check is for a clean computer. It found $x" } }
foreach ($f in $files3) {
    New-Item -ItemType Directory -Force (Split-Path $f) | Out-Null
    Set-Content $f "Version 3 stand-in for $f"
}
foreach ($k in $keys3) {
    New-Item -Force $k | Out-Null
    New-ItemProperty $k 'Program' -Value "$env:LOCALAPPDATA\Programs\FinStruct" | Out-Null
}
function Version3 {
    $all = foreach ($d in "$env:LOCALAPPDATA\Programs\FinStruct", "$env:LOCALAPPDATA\FinStruct") {
        Get-ChildItem $d -Recurse -Force | Sort-Object FullName | ForEach-Object { "$($_.FullName) $($_.LastWriteTimeUtc.Ticks)" }
    }
    $all += foreach ($f in $files3) { "$f $((Get-FileHash $f).Hash)" }
    $all += foreach ($k in $keys3) { $r = Get-Item $k; $r.GetValueNames() | ForEach-Object { "$k $_ $($r.GetValue($_))" } }
    $all -join "`n"
}
$before = Version3
function Same3([string]$when) { if ((Version3) -ne $before) { throw "Version 3 was changed $when.`nBefore:`n$before`nAfter:`n$(Version3)" } }

# Asked to go into the folder of version 3, the installer refuses. /D comes last and takes no quotes.
$r = Start-Process $Setup "/S /D=$env:LOCALAPPDATA\Programs\FinStruct" -Wait -PassThru
if ($r.ExitCode -eq 0) { throw 'The installer accepted the folder of version 3' }
Same3 'by a refused installation'

# Version 4.0 is used once, so that there is data to keep.
if ($Before) {
    $r = Start-Process $Before '/S' -Wait -PassThru
    if ($r.ExitCode) { throw "Version 4.0 ended with $($r.ExitCode)" }
    $p = Start-Process $program -PassThru
    foreach ($i in 1..60) { Start-Sleep 1; $p.Refresh(); if ($p.MainWindowTitle -eq $old) { break } }
    if ($p.HasExited -or $p.MainWindowTitle -ne $old) { throw "Version 4.0 did not open: '$($p.MainWindowTitle)'" }
    Start-Sleep 8
    $p.CloseMainWindow() | Out-Null
    if (-not $p.WaitForExit(20000)) { throw 'Version 4.0 did not close' }
    if (-not (Test-Path "$data\finstruct.db")) { throw 'Version 4.0 made no database' }
    $made = (Get-Item "$data\finstruct.db").CreationTimeUtc
}

$r = Start-Process $Setup '/S' -Wait -PassThru
if ($r.ExitCode) { throw "The installer ended with $($r.ExitCode)" }
foreach ($x in $program, "$desktop\$title.lnk", "$menu\$title.lnk") { if (-not (Test-Path $x)) { throw "Not installed: $x" } }
Same3 'by the installation'
if ($Before) {
    foreach ($x in "$desktop\$old.lnk", "$menu\$old.lnk") { if (Test-Path $x) { throw "Left from version 4.0: $x" } }
    if ((Get-Item "$data\finstruct.db").CreationTimeUtc -ne $made) { throw 'The database of version 4.0 was replaced' }
}

$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9555'
$p = Start-Process $program -PassThru
foreach ($i in 1..60) { Start-Sleep 1; $p.Refresh(); if ($p.MainWindowTitle -eq $title) { break } }
if ($p.HasExited -or $p.MainWindowTitle -ne $title) { throw "The window did not open: '$($p.MainWindowTitle)'" }
Start-Sleep 8
if (-not (Test-Path "$data\finstruct.db")) { throw 'The database was not made' }
if ($Before -and (Get-Item "$data\finstruct.db").CreationTimeUtc -ne $made) { throw 'Version 4.1 did not keep the data of version 4.0' }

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
if ($q.MainWindowTitle -eq $title) { throw 'The data was opened twice' }
Stop-Process -Id $q.Id -ErrorAction SilentlyContinue

$p.CloseMainWindow() | Out-Null
if (-not $p.WaitForExit(20000)) { throw 'The program did not close' }
Same3 'by the program'
Start-Process "$folder\Uninstall.exe" '/S' -Wait
foreach ($i in 1..20) { if (-not (Test-Path $program)) { break }; Start-Sleep 1 }
foreach ($x in $program, "$desktop\$title.lnk", "$menu\$title.lnk", 'HKCU:\Software\FinStruct 4') { if (Test-Path $x) { throw "Not removed: $x" } }
if (-not (Test-Path "$data\finstruct.db")) { throw 'Removing the program removed the data' }
Same3 'by the removal'

# The stand-in goes again.
foreach ($x in $keys3 + "$env:LOCALAPPDATA\Programs\FinStruct" + "$env:LOCALAPPDATA\FinStruct" + "$desktop\FinStruct.lnk" + "$menu\FinStruct.lnk") { Remove-Item $x -Recurse -Force }
"Installed beside version 3, opened in its own window ($($family.Count) processes, no open port), closed, removed. The data stayed, and version 3 is unchanged."
