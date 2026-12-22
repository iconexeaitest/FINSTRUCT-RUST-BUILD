# Verifier: open a COPY of the linked workbook in real Excel, full recalc, save values copy + PDF.
# Optional flow-through test: -Bump sets Mapped_TB!K<row> (book closing CY) += amount before recalc.
param([string]$Src, [string]$OutXlsx, [string]$OutPdf = "", [int]$BumpRow = 0, [double]$BumpAmt = 0)
$ErrorActionPreference = "Stop"
Copy-Item -LiteralPath $Src -Destination $OutXlsx -Force
$xl = New-Object -ComObject Excel.Application
$xl.Visible = $false; $xl.DisplayAlerts = $false
try {
  $wb = $xl.Workbooks.Open($OutXlsx)
  if ($BumpRow -gt 0) {
    $c = $wb.Worksheets.Item("Mapped_TB").Range("K$BumpRow")
    $c.Value2 = [double]$c.Value2 + $BumpAmt
  }
  $xl.CalculateFullRebuild()
  # circular reference probe
  $circ = $null
  try { $circ = $wb.Worksheets.Item(1).CircularReference } catch {}
  if ($circ -ne $null) { Write-Output ("CIRCULAR: " + $circ.Address()) } else { Write-Output "CIRCULAR: none" }
  $wb.Save()
  if ($OutPdf -ne "") { $wb.ExportAsFixedFormat(0, $OutPdf) ; Write-Output "PDF: $OutPdf" }
  $wb.Close($false)
} finally { $xl.Quit(); [System.Runtime.InteropServices.Marshal]::ReleaseComObject($xl) | Out-Null }
