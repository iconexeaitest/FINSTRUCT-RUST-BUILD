# Creates (install) or removes (uninstall) the FinStruct shortcuts on the Desktop and in the Start menu for this Windows user.
param([string]$App, [switch]$Remove)
$desk = [Environment]::GetFolderPath('Desktop')
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'FinStruct'
if ($Remove) {
    Remove-Item (Join-Path $desk 'FinStruct.lnk') -ErrorAction SilentlyContinue
    Remove-Item $menu -Recurse -ErrorAction SilentlyContinue
    exit 0
}
New-Item -ItemType Directory -Force -Path $menu | Out-Null
$sh = New-Object -ComObject WScript.Shell
function Link($file, $target, $arguments, $desc) {
    $l = $sh.CreateShortcut($file)
    $l.TargetPath = $target; $l.Arguments = $arguments; $l.WorkingDirectory = $App; $l.Description = $desc
    $l.IconLocation = (Join-Path $App 'frontend\icon\finstruct.ico') + ',0'
    $l.Save()
}
$w = Join-Path $App '.venv\Scripts\pythonw.exe'
$p = Join-Path $App '.venv\Scripts\python.exe'
$main = '"' + (Join-Path $App 'desktop.py') + '"'
Link (Join-Path $desk 'FinStruct.lnk') $w $main 'FinStruct - Financial Statement Builder'
Link (Join-Path $menu 'FinStruct.lnk') $w $main 'FinStruct - Financial Statement Builder'
Link (Join-Path $menu 'FinStruct (browser mode).lnk') $p ('"' + (Join-Path $App 'launch.py') + '"') 'FinStruct in a browser window, if the desktop window cannot start'
