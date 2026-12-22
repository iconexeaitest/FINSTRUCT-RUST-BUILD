# FinStruct 2 end-to-end test: Indian Terrain Fashions Ltd FY 2025-26 (DIV2) - bugs and gaps

Test install: throwaway data dir, port 8791, server stopped after the run. No code changed.
Method: UI for every step; the Reports facts form was filled by a DOM script that sets each row and clicks its own Save button (UI path, scripted). No direct API calls were made.

## B1 - OCI net loss cannot be presented (severity: High, blocks statements)
Steps: import MAPPED_TB.csv; confirm mappings; open Statements; tie the adverse ledgers as "Keep on this line, netted" (remeasurement loss 0.39 Dr on A(i), OCI tax credit 0.10 Cr on A(ii)).
Expected: OCI loss (0.29) shown, statements generate.
Actual: "2 line(s) net to a balance opposite to their nature after netting ... reclassify the ledgers so the line is not adverse." Any company with an OCI loss is stuck. Workaround used (labelled in the edit log): remeasurement ledger reclassified to IA_OC005, so net OCI (0.29) and TCI tie, but the single OCI line is captioned "A (ii) Income tax relating to items that will not be reclassified". PAT, TCI and EPS unaffected.

## B2 - Total detection drops a real ledger (severity: Medium)
Steps: Intake on MAPPED_TB.csv.
Actual: "Net impairment losses on financial and contract assets (Note 29)" (row 80) treated as a totals row and left out; the user must tick "keep as a ledger" and re-run. The ledger has a Ref code (mapped TB), so the name-based guess should not apply.

## B3 - Cash flow derived from TB differs from published and has no prior year (severity: Medium, expected limitation)
CY CFO 23.73 vs 19.42, CFI (8.18) vs (6.97), CFF (28.35) vs (25.25); net change, opening and closing cash tie (12.80, 12.85, 0.05). Cause: non-cash items (lease additions/terminations, MSME interest accrual, lease-termination gain) cannot be seen from two balance sheets; the financing variance (3.10) is close to lease principal derived 13.03 vs published 9.92. Also: the non-cash OCI movement (0.29) is placed in investing activities; the statement shows the current year only, so PY CFO/CFI/CFF could not be compared.

## B4 - Statement of changes in equity (severity: Medium)
Opening balances nil and a plug "Dividends, transfers and other changes (derived: closing less opening)" of 178.99 cr in other equity; only the current year column. The TB carries opening retained earnings as a ledger, which the SOCE does not use.

## B5 - Reports: no inputs for CARO remarks, IFC opinion and several AGM/Board items (severity: Medium)
CARO annexure clauses 3(i)-3(xxi) are placeholders only. Annexure B (IFC, s.143(3)(i)) exists as a heading plus one placeholder; no fact to record the unmodified IFC opinion. No slots for book closure, e-voting dates/EVSN, CSR amounts, or the Board report date (the Board report is dated with the FS approval date 2026-05-16; published 01-08-2026).

## B6 - AGM notice explanatory statement numbered "Item 1" (severity: Low)
Special business is item 3 in the notice but the section 102 statement is headed "Item 1".

## B7 - Auditor's report cosmetics (severity: Low)
Dates print as 2026-05-16 (ISO) in all drafts; the signature block repeats "Chartered Accountants" (the firm name already contains it).

## B8 - Tax module needs data the source does not give (severity: Low, informational)
With regime 115BAA and no tax-block data: current tax "n/a", proposed deferred tax 0.00 vs TB 7.62 (two error findings stay open), reconciliation shows 6.94 cr unexplained. No items were invented. The current-tax working cites "Note 30" for the depreciation ledgers (ledger-name text) while the statements number it Note 34.

## B9 - Disclosure checklist note numbers differ from statements (severity: Low)
The checklist uses master numbering (Note 14 Other financial assets) while the generated statements number the same note 5.

## B10 - Hidden login field keeps the setup password (severity: Low, hygiene)
After first-run setup the hidden "Normal user password" input still holds the typed value in the DOM; the admin password field is cleared.

## Not bugs, recorded
- Total expenses: answer key 345.38 / 347.47 is the company's subtotal before finance costs and depreciation; app 378.52 / 386.38 adds those (ties). PY 0.01 differences are the published-rounding ledger noted in the answer key.
- Mapping confirmation needed no second user (maker/checker applies at sign-off, not exercised: 5 findings open, TB not frozen).
