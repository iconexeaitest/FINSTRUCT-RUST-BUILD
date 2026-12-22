# Verifier: render the Word deliverables to PDF with Word (read-only open), output into verifier folder.
param([string]$OutDir)
$ErrorActionPreference = "Stop"
$src = Join-Path (Split-Path $OutDir -Parent) "outputs"
$w = New-Object -ComObject Word.Application
$w.Visible = $false; $w.DisplayAlerts = 0
try {
  foreach ($n in @("ITFL_FY26_Independent_Auditors_Report", "ITFL_FY26_Boards_Report", "ITFL_FY26_AGM_Notice")) {
    $d = $w.Documents.Open((Join-Path $src "$n.docx"), $false, $true)
    $d.Fields.Update() | Out-Null
    $pdf = Join-Path $OutDir "$n.pdf"
    $d.SaveAs2($pdf, 17)
    Write-Output ("$n pages=" + $d.ComputeStatistics(2))
    $d.Close(0)
  }
} finally { $w.Quit(); [System.Runtime.InteropServices.Marshal]::ReleaseComObject($w) | Out-Null }
