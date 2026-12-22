# Apps Script alignment note (FinStruct 2)

Source: the user's Apps Script tools, read-only. Short names: **CO** = `FS_Tool_GApps` (Engine_WTB, Engine_FS, Engine_Notes, Helpers, Security_Lifecycle, PPE_Engine, MasterDB, Code, ImportTB.html, UserGuide); **NCE** = AOP/NPO/PART/PROP tools (`02_Helpers`, `03_SetupSheets`, `04_TrialBalance`, `05`-`08`, `11_RolloverEngine`). Current app: `app/backend/importer.py`, `intake.py`, `mapping_engine.py`, `mapping.py`, `plan/design/S2.md`. Where the code does not show a behaviour, this note says "not shown in code".

**Not read (blocked):** `ICAI_LLPFS_TEMPLATE_V2.xlsx`, `BIG LLP_SAMPLE_TB.xlsx`, `SMALL LLP_SAMPLE_TB.xlsx`. This run had no shell or spreadsheet reader, so the LLP sheets (Mapped_TB, LLP_Master, Adj_Entries, DASHBOARD, GUIDE, Config) and the sample-TB titles and rows are unverified. LLP is therefore absent below. A second pass with a reader is needed.

Two other gaps: no "three-step CFS pipeline" exists in the code (CO `_Generate_CFS` in Engine_FS.gs is one function), and the user guide text is the only place some intent is stated.

## 1. TB format

**CO working TB (sheet `Mapped_TB`, `Prepare_TB_Manual` in Engine_WTB.gs), 15 columns in order:** A Ref code, B BS/PL, C Group, D Heading, E Sub-heading (A-E formulas from the master by lookup), F Sub-Heading (MAPPING, dropdown), G Name as per Books, H Opening, I Debit Transactions, J Credit Transactions, K Closing Bal (Book), L Adj Debit, M Adj Credit, N FINAL CLOSING (CY), O Prev Year Figure.
- **Amount column:** K is the only mandatory input. H, I, J are "optional, not used in FS generation" (`wtbDeepDive`, UserGuide.gs). Every statement reads N (CY) or O (PY) via `sumTB`/`sumTBExact`.
- **FINAL CLOSING:** N = K + L - M (formula in `Prepare_TB_Manual`). L and M are `SUMIF` over `Adjustment_Entries` Debit/Credit, matched on **ledger name** (G = adjustment column B, exact text).
- **Sign:** one signed column. Positive = Dr (assets, expenses); negative = Cr (liabilities, income) (ImportTB.html warning; `signageRules` in UserGuide.gs). No bracket-text parsing and no Dr/Cr suffix parsing: values are pasted as numbers.
- **PY:** column O is typed or filled by rollover. `importPYData` (Security_Lifecycle.gs) copies the prior file's column N into O, matched by upper-cased trimmed ledger name; unmatched stay blank and are reported.
- **Group heading rows, subtotal rows, "Profit and Loss transfer" or balancing rows:** not handled in code. Only blank-ledger rows are skipped (`Validate_Mapping`, `getTBHealthStatus`). A heading row with no amount contributes zero.
- **Import:** `Prepare_TB_Manual` then paste into G, K, O (ImportTB.html "Method A"), or `importTB_FromSheet(sheet, ledgerCol, balanceCol, hasHeader)`, which copies two columns by column number into G and K. There is no CSV parser in the script; "CSV" means a sheet the user has already opened in the workbook. Column order is fixed by number; no header detection.

**NCE TB (sheet `TrialBalance`):** 5 columns: Ledger Name, CY Dr, CY Cr, PY Dr, PY Cr (`_tb`, `importTrialBalance` text). `buildTBMap` (02_Helpers.gs) nets each year as Dr - Cr, so Dr positive, Cr negative. Ledger names must match MappingMaster exactly and case-sensitively. PY comes from the PY columns of the same sheet. No adjustment sheet exists in NCE.

## 2. Mapping and validation

- **List source (CO):** hidden sheet `SchIII_Master`, columns Code, Group, Heading, Sub_Heading, BS_PL_Tag, Full_Lookup_Name = `Group > Heading > Sub_Heading` (`getSchIIIData`, MasterDB.gs). Named range `SchIII_Lookup`.
- **How the user maps (CO):** a strict dropdown in column F (`requireValueInRange`, `setAllowInvalid(false)`). No automatic keyword matching. One manual choice per ledger.
- **How mapping feeds statements (CO):** `sumTB(keyword, usePY)` sums N/O where column F **contains** the keyword, case-insensitive (substring). `sumTBExact(group, heading)` also uses `includes` on group and heading, so "exact" is a misnomer. BS and P&L lines call `sumTB('Trade Payables')` and similar, hard-coded strings that must be substrings of master lookup names. Risk: overlapping keywords (for example 'Purchases', 'Other Income', 'Share Capital') match more than one line; code does not guard this.
- **How the user maps (NCE):** a **per-entity MappingMaster sheet** with columns Ledger Name, Group, Sub-Group, Note No, Line Label, seeded by `_mapping` in 03_SetupSheets.gs and edited by the user. The Group string drives the statement (`tbMap[group]`). The note number is a column in the map.
- **Validation (CO):**
  - `Validate_Mapping` (menu 5a): flags unmapped ledgers (blank F and |N| > 0.5, red), "adverse" balances by regex on the mapping text (asset/expense with negative N, liability/income with positive N; yellow), and net diff of all N (tolerance < 1). Messages only.
  - `preGenCheck` (Helpers.gs, runs before BS/P&L/CFS): blocks only if `Mapped_TB` is missing, Company Name is empty, or Financial Year is empty. **It does not check mapping, adverse balances or TB balance.**
  - `getTBHealthStatus` returns mapped, total, diff for the dashboard. `validateTBSilently` sets the dashboard tick: zero unmapped and |diff| < 1.
- **Validation (NCE):** `validateMapping` (04_TrialBalance.gs) reports unmapped names, and CY and PY Dr vs Cr (tolerance 1). It is a separate menu item; generators do not call it. `buildTBMap` silently drops a ledger not in MappingMaster. The BS prints a red "BS does not balance" row if |diff| > 1 (06_BalanceSheet.gs).
- **What blocks generation:** nothing about the data, in either tool. Only the three CO setup checks above.

## 3. Adjustments and profit transfer (CO only)

- `ensureAdjustmentSheet` creates `Adjustment_Entries`: Entry ID, Ledger Name, Dr/Cr, Debit Amount, Credit Amount, Narration, Date. Entries reach N through the `SUMIF` in L and M.
- `Post_Profit_Transfer` asks for PAT by prompt (positive profit, negative loss), then posts two lines under ID `AJE-PAT-HHmm`. Profit: Dr "Profit & Loss Transfer A/c", Cr "Retained Earnings / Surplus in P&L". Loss: reversed. The amount is typed by the user, **not computed from the TB**.
- `Post_Depreciation_Entry` (PPE_Engine.gs) sums register column J and posts Dr "Depreciation & Amortisation Expense", Cr "Accumulated Depreciation / Asset A/c", ID `AJE-DEP-`.
- **Caveat:** an adjustment only lands if its ledger name equals a column G name in `Mapped_TB`. Code does not warn about an adjustment whose ledger is absent (not shown in code). The wording of the posted ledger names is fixed text.
- NCE: no adjustment sheet or profit transfer. The surplus is shown on the I&E/P&L and the BS has a blank "Add: Surplus" row (06_BalanceSheet.gs). In PROP, 05_NotesEngine.gs leaves the net-profit line blank with a cell note "update after P&L generation".

## 4. Statement generation

- **Order (CO menu, Code.gs):** Step 6 BS, P&L, CFS; Step 7 BS notes (3-19), P&L notes (20-28), Notes 1-2 policies; Step 8 extra disclosures (ageing, share capital, borrowings, deferred tax). BS and P&L are independent calls; CFS reads the same N and O columns, not the generated BS.
- **Line value:** `bsLine`/`plLine` take `abs(sumTB(key))` for CY and PY, divided by the rounding factor (`formatAmt`: `round(val/div, 2)`). Rounding factor and FY come from Company_Data (`Get_Rounding_Factor`, default 1; `Get_Current_FY`, default '2024-25').
- **Sign flips:** none per line. Everything is `Math.abs` (UserGuide `signageRules` says so). Totals: expenses summed by abs; PBT = revenue abs - expenses abs; PAT = PBT - tax abs. Total Assets = abs(NCA) + abs(CA) by `sumTB('Non-Current Assets')`. **Total Liabilities is a placeholder returning 0** (`sumSection` in Engine_FS.gs), so Total (I) is not a real sum, and no BS balance check exists in CO.
- **Note numbers:** hard-coded in the engine (Share Capital 3 ... Other Current Assets 19; Revenue 20 ... Other Expenses 28), repeated in Engine_Notes.gs. Not read from the master.
- **Notes:** `generateNoteSheets` filters TB rows whose column F contains the note key, groups by column D, shows abs per group, one sheet per note (`Note_n_...`). Total is the sum of absolute values.
- **EPS:** Basic = PAT x divisor / `Equity_Shares_Outstanding` (Company_Data); Diluted is the identical formula; 'N/A' if shares = 0. Weighted average and dilution: not shown in code.
- **CFS (`_Generate_CFS`, indirect):** PBT; add depreciation and finance cost; deduct interest income and profit on sale; working-capital deltas from the PY column (assets PY - CY, liabilities CY - PY); tax paid = tax expense; investing = changes in PPE, intangibles, NC investments plus interest; financing = changes in borrowings and share capital less finance cost; dividends 0 ("leave for user"). Opening cash = abs of PY cash; closing = abs of CY cash. Net change is **not** reconciled to closing less opening in code. Note 17 reference is a text string.
- **Master drives vs hard-coded:** the master drives only the dropdown list and columns A-E. Statement line order, labels, keyword strings, note numbers, totals and CFS logic are hard-coded per entity (CO engine, NCE per-entity `06`/`07` files with `CFG.NOTE.*` in 00_Config). NCE generators are separate files per entity type.

## 5. Lifecycle (rules only)

- **Lock:** `Lock_System` protects BS, P&L, CFS sheets to the owner and hides Company_Data, master, audit and Note/IT/PPE sheets. `Unlock_System` needs the admin password (constant in Code.gs, overridable by Company_Data `Admin_Password`); a failed attempt is logged.
- **Draft:** `Save_Draft` copies the whole workbook to Drive as `<Co>_FS_<FY>_Draft_<date>`.
- **Finalise:** `Finalize_Project` asks confirmation, locks, saves `..._FINAL_<date>`, writes Status=FINAL, Finalized_Date, Finalized_By. It does not run validation first (not shown in code).
- **Rollover:** CO `Import_Rollover_Data` pulls PY from a FINAL file by ledger name (see 1). NCE `runRollover` (11_RolloverEngine.gs) has FULL (CY to PY, clear CY, bump FY), CARRY (BS ledgers net to PY, P&L cleared) and RESET. Its CARRY P&L group list uses company-style names, not NCE groups such as "Maintenance Income", so P&L ledgers in NCE would be treated as BS (see questions).
- **Audit log:** CO `Log_Audit_Entry` appends timestamp, user, action to hidden `Audit_Log`; silent on failure. NCE `logAudit` is similar.

## 6. Where FinStruct 2 differs

| Area | Apps Script | Current app | Recommendation |
|---|---|---|---|
| TB amount column | One signed K; N = K + Adj Dr - Adj Cr. H/I/J unused (CO) | Role detection incl. opening, movement, closing, adj, final_closing; derives missing ones (`importer._parse_rows`) | Keep ours: superset. Confirm that statements read `final_closing` only |
| Sign convention | +Dr / -Cr numbers only (CO); Dr-Cr per year (NCE) | Same, plus brackets, Dr/Cr suffix, split Dr/Cr columns | Keep ours; add nothing |
| Column detection | Fixed column numbers; no headers | Header-role detection plus wizard and remembered column map | Keep ours |
| Group heading rows | Not handled | Row with a name and no amounts becomes the carried group | Keep ours |
| Balancing / profit-transfer row | Posted as an adjustment from a typed PAT (CO); none in NCE | Pattern-matched, kept as an ordinary ledger with a warning (`BALANCING_LINE_PATTERN`) | Adopt intent, not the typed amount: compute PAT from mapped P&L, never ask for it. Needs user answer (Q2) |
| Mapping UI | Strict dropdown from master lookup name (CO); per-entity sheet keyed by exact ledger name (NCE) | Proposals (last year, office-learned, exact, fuzzy), human confirms (`mapping.py`) | Keep ours; keep dropdown-only choice on confirm (we validate code is in master) |
| Unmapped handling | Warning only (CO); silently dropped (NCE); never blocks generation | `blocks_next` while any ledger is unconfirmed (`mapping.summary`) | Keep ours: stricter and safer |
| TB imbalance | Message in validation; not a gate | Blocking finding, tolerance 1 rupee (`intake`) | Keep ours; same tolerance as `Validate_Mapping` |
| Adverse balance | Regex warning on mapping text (CO) | Not present in files read | Adopt as a warning by master nature (needs master side flag) |
| Adjustments | Ledger-name `SUMIF` sheet, with AJE IDs | `adj_debit`/`adj_credit` only imported from file; no adjustment entry screen in files read | Adopt: an adjustments table keyed by ledger line id (not name), with Dr=Cr check |
| Line value | `abs(sum)` per line, hides wrong-way balances | Not yet built in files read | Do not adopt abs everywhere. Use master side (debit/credit) to sign, flag wrong-way lines |
| Keyword matching in sums | Substring on lookup text | Code-based mapping to master line | Keep ours: exact code; substring is the Apps Script weak point |
| Totals and BS check | CO total liabilities is a stub, no check; NCE checks diff > 1 | Not built yet | Adopt NCE check; make it blocking |
| Note numbers | Hard-coded | From master (assumed; not read here) | Keep from master |
| Rounding | One factor (Company_Data), applied per line | Not read | Adopt a single factor; round per line, state how totals handle rounding (Q5) |
| CFS | Single function; hard-coded keys; no reconcile | Not built yet | Adopt method (indirect, PY deltas), add reconciliation and tie to cash |
| EPS | PAT / shares, diluted same | Not built yet | Adopt only as basic; weighted average needed |
| PY | Typed or rollover by ledger name | `py_net` role detected | Keep ours; link by confirmed mapping code, not name |
| Lock / finalise | Sheet protection and file copy | Not read | Adopt the rules (lock after finalise, password-gated unlock, audit entry) |
| Audit log | Free-text action | `agent_run`, `finding`, harness tool log | Keep ours |

## 7. Ind AS (Division II)

**Carries over unchanged:** TB format and sign rule; import and wizard; adjustments and profit transfer idea; mapping to master; unmapped and imbalance gates; rounding factor; PY handling; note-per-line pattern; indirect CFS skeleton; lock, finalise, rollover, audit.

**Must be new (not in any Apps Script file):**
- Statement of changes in equity (SOCE), both the equity and other equity components.
- Other comprehensive income and total comprehensive income, so the P&L ends in two parts.
- Financial-instrument classes (amortised cost, FVTPL, FVOCI) in master, notes and presentation.
- EPS under Ind AS 33: weighted shares, dilutive instruments, continuing and discontinued split.
- Division II line set and current/non-current split, plus additional disclosures from the ICAI Ind AS guidance; not designed here.

## 8. Questions only the user can answer

1. Should generation ever proceed with unmapped ledgers or an unbalanced TB, as CO allows, or is a hard block right?
2. Should a profit-and-loss transfer row in an imported TB be (a) excluded, (b) kept, or (c) replaced by a computed entry? CO has the typed-PAT route only.
3. NCE BS adds liabilities with raw Dr-Cr signs while assets are positive, then tests liabilities minus assets (06_BalanceSheet.gs); as written that difference is not zero for a balanced TB. Is the sheet in use as is, or is a sign flip applied somewhere outside these files?
4. NCE CARRY rollover lists company-style P&L groups; is that intended for NCE entities?
5. Rounding: round each line and let totals differ, or round totals from unrounded sums?
6. Is Company-tool EPS diluted equal to basic by design?
7. LLP: which of the three LLP files is the settled format, and what do the sample TBs' sheet titles ask for? (Not read in this run.)
8. Does CFS need a hard reconciliation of net change to closing less opening cash?
