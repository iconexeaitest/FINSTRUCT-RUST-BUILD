# S2 review (independent)

Method: read all new code; ran the suite (155 passed, matches claim); built throwaway TBs and engagements in
temp data folders (FINSTRUCT_DATA under %TEMP%) and drove importer, harness tools and engine directly. Nothing
under `app\` was modified. Scripts: %TEMP%\fs_rev\r1..r4.py.

## Claims checked
- 155 tests pass: confirmed. Agent role denied on mapping.confirm, confirm_all_above, intake.run, intake.upload: confirmed.
- Client scope: restricted user denied on all 10 new tools for another client's engagement. Checked, nothing found.
- Unbalanced TB ends "blocked": true for ordinary imbalance, but NOT for NaN amounts (F4) or sub-rupee gaps (F11).
- Re-import "replaces": tb_line is replaced, but confirmed mappings are not (F1, reproduced).
- manual_review never auto-mapped: true as coded, but the lookup is the wrong direction (F2).

## Reproduced defects (see ReportFindings for line numbers)
F1 Re-import re-attaches old confirmed mappings to different ledgers (tb_line ids restart at 1). Cash became "confirmed" as Capital's line.
F2 Crosswalk applied to this tool's own codes: LL_EL002 silently becomes LL_EL006 at 0.95; 10 valid LLP codes become "no proposal".
F3 Opening+Debit+Credit (no closing column) drops opening: Cash 500 open becomes 200 not 700. Balanced, so no block.
F4 "nan" cell: TB "done", NaN stored as NULL, intake.tb_summary raises TypeError.
F5 Subtotal rows ("Total Assets", "Total:") imported as ledgers; if Dr and Cr subtotals offset, TB still "balanced".
F6 Unparseable amounts become 0.0 silently: unicode minus, trailing minus, "(1,234) Cr", "Cr 1,234", "1 234". "1.234,56" reads as 1.23456.
F7 Tally XML with no CLOSINGBALANCE imports all zeros as "done/balanced". Tally's Dr-negative sign not verified (no real export).
F8 Two TB files in one folder: last one wins silently (older TB_old.csv overwrote TB.csv).
F9 intake.run filenames=[absolute or ..\ path] reads any file on disk (CSV/TXT/XLSX/XML contents shown as ledgers).
F10 Fuzzy/exact overconfidence: "Advance from suppliers" -> asset line 0.90, "Loans to partners" -> liability "Loans from partners" 0.89; "Trade payables" 1.0 to one MSME ageing bucket; LLP "Provision for tax" -> gratuity 0.77. Engine never looks at Dr/Cr sign.
F11 BALANCE_TOLERANCE = 1.0 rupee: 0.90 imbalance passes as "balanced". Hard-coded, floats not paise.
F12 propose_for_engagement scans every confirmed mapping in the office per ledger: 1000 ledgers vs 20k confirmed took 317 s.
F13 Last-year lookup also picks later-FY engagements. confirm_all_above has no lower bound (-5 confirms all) and the audit row holds only a digest, so which rows were confirmed and by whom is not recoverable (mapping has no confirmed_by).
F14 agent role can call intake.scan_folder (class "read") on any folder: lists, hashes and parses everything. mapping.summary.blocks_next ignores an unbalanced TB / empty TB.

## Areas
1 Money integrity: F1, F3-F8, F11. Checked fine: Indian grouping, brackets, Dr/Cr suffix, "-" and blank, paise, group heading rows with no amounts.
2 Security: F9, F14. Checked, nothing found: XXE (external entity rejected), entity expansion (rejected by expat limit), SQL (all parameterised), upload name sanitising (traversal/ADS stripped; ".." gives a 500).
3 Harness and roles: agent cannot confirm or write; confirms audited as maker:user but weakly (F13).
4 Engine: F2, F10, F12, F13. Promotion by distinct clients: checked, correct (3 engagements of one client = no promotion; 3 clients = promoted; other format not leaked).
5 Frontend: static read only. All ledger/group/file text goes through esc(); CSP script-src self. Checked, nothing found. Engagement switch only via Clients, which re-renders. Banner gap: see F14.

## Not tested
- Browser console errors (no browser run). Zip-bomb XLSX and multi-GB CSV (no size cap seen in code; unreproduced).
- Real Tally export; XLSX with multiple sheets (wb.active only is read, code-evident); formulas without cached values read as blank.
- PLAN agent row 1 says FY and entity type are proposed; intake.py does not do this (spec gap, not run).
