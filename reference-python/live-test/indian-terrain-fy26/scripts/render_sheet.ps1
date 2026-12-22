# Usage: powershell -File render_sheet.ps1 -Xlsx <workbook> -Sheet BS -Pdf <out.pdf>
# Opens the workbook in Excel (calculates it), exports one sheet to PDF using the sheet's own print setup.
param([string]$Xlsx, [string]$Sheet, [string]$Pdf)
$xl = New-Object -ComObject Excel.Application
$xl.Visible = $false
$xl.DisplayAlerts = $false
try {
    $wb = $xl.Workbooks.Open($Xlsx)
    $xl.CalculateFullRebuild()
    $ws = $wb.Worksheets.Item($Sheet)
    $ws.ExportAsFixedFormat(0, $Pdf)
    $wb.Close($false)
} finally {
    $xl.Quit()
    [System.Runtime.InteropServices.Marshal]::ReleaseComObject($xl) | Out-Null
}
