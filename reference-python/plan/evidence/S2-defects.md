# S2 Intake and mapping — defects and decisions

## Defects found and fixed during build

1. **SECTION8 + division rejected by `engagement.create`.** S0's `client.py` only lets `entity_type=="COMPANY"`
   carry a division; a Section 8 engagement always stores `division=NULL`. The first draft of
   `masters_loader.format_for_engagement` required a division for both COMPANY and SECTION8, so creating a
   Section 8 engagement in a test raised `ValueError`. Fixed: SECTION8 defaults to the DIV1 (Schedule III)
   master when no division is stored, since Schedule III Division I is the ordinary case for a Section 8
   company. This is a reasonable default, not a correctness claim about every Section 8 company — flagged for
   S7 (Applicability) to revisit once "our role"/division gating for Section 8 is designed properly.

2. **Column-map "remembered per client" never fired.** The first draft of `intake.run`'s pre-check checked
   `sniff.confident` before looking up the client's remembered column map, so a client's second TB with the
   same unrecognised header shape asked the wizard again instead of reusing the saved mapping. Fixed by
   checking the remembered map whenever the importer is not already confident, before falling back to
   `needs_wizard`. Caught by `test_needs_wizard_then_resolves_with_column_map_and_is_remembered`.

3. **`classify_kind`'s `\btb\b` missed the office's own sample file names.** Python's `\b` treats `_` as a
   word character, so `"BIG LLP_SAMPLE_TB.xlsx"` (the real `ref files/` sample) has no boundary between `_`
   and `T` and was classed `OTHER`, not `TB`. Found in browser testing (the Intake Preview-folder button
   showed "OTHER" for the sample file), not by the unit tests, because every synthetic test fixture used names
   like `SYNTHETIC_TB.csv` with a space or nothing before `TB`. Fixed with lookaround patterns
   (`(?<![a-z])tb(?![a-z])`) that only exclude a letter immediately touching "tb"/"far", and added
   `test_classify_kind_underscore_before_tb_is_not_a_word_boundary_miss` to `test_intake.py`. `intake.run`'s
   actual classification also falls back to content-sniffing when the name does not match, so this only
   affected the lightweight `intake.scan_folder` preview and a possible `OTHER` misclassification for a
   same-named real file with no recognisable TB layout - it never caused a defect in whether a file was
   actually imported.

## Observation, not a defect: the office's own sample TBs do not balance

`ref files/BIG LLP_SAMPLE_TB.xlsx` and `SMALL LLP_SAMPLE_TB.xlsx` were checked independently (recomputing the
signed FINAL CLOSING (CY) total straight from the workbook, outside the importer) before any code was written
for the balance check. BIG's debit total is Rs. 1,32,62,00,000 against a credit total of Rs. 1,34,30,00,000 -
a difference of Rs. 1,68,00,000; SMALL differs by Rs. 73,70,000. A trial balance that includes every nominal
(P&L) ledger should debit-equal-credit by the structure of double-entry alone, with no "current year profit"
plug needed - so this looks like the two sample workbooks were typed by hand for layout illustration rather
than derived from genuine ledger postings, not a parsing error on FinStruct's side. The importer reads both
files with **zero difference to a total independently recomputed from the source file** (`test_importer.py`),
which is the literal stage check in PLAN.md; the Intake agent then correctly reports `status: "blocked"` for
both, naming the file and the exact rupee difference, which is also exactly what PLAN.md asks for ("otherwise
ends 'blocked' naming the file and reason"). Confirmed live in the browser: Intake showed
"Blocked: BIG LLP_SAMPLE_TB.xlsx: debit total differs from credit total by 16,800,000.00" with debit/credit
totals Rs. 1,32,62,00,000 / Rs. 1,34,30,00,000 shown in the Trial balance panel. No fix is possible or
appropriate here without inventing a profit-transfer figure that is not in the source file, which rule 1 of
PLAN.md forbids.

## Not exercised

- Tally XML import is covered by a unit test fixture only, not a real Tally export (none was supplied in
  `ref files/`).
- Window (pywebview/WebView2) mode was not tried, same as S0; only browser mode was driven live.
- The office-learned promotion threshold was exercised with the office_setting default (3) in a unit test;
  not exercised through the UI (there is no Settings screen yet to change it - S0/S9 territory).
- Desktop drag-and-drop and the file-picker upload path (`intake.upload`) are covered by a unit test
  (`test_upload_then_run_without_a_folder`) and are wired into the Intake screen, but were not driven through
  the actual browser file-picker dialog (the sandboxed browser cannot script a native OS file dialog); the
  folder-path path was driven live instead, and both paths call the identical `intake.run` tool.

## Review findings F1-F14 (plan/evidence/S2-review.md) - fixed 2026-11-13

Regression tests are in `app/tests/test_s2_review_fixes.py` (66 cases). Method: the new file was run against a
copy of the S2 code taken before any fix (59 of 66 cases failed there; the 7 that passed are the 5 amount formats the old parser
already read, the DIV2 case where no crosswalk exists, and the legacy-crosswalk behaviour test); after the fixes all 66 pass,
and the full suite is 232 passed (`plan/evidence/S2-test.txt`).

- F1 Re-import re-attached mappings to other ledgers: failed before, passes after. Mappings are now carried by ledger
  identity (normalised name + group); the result reports carried / dropped / new; `tb_line` and `mapping` are
  AUTOINCREMENT (migrated in `db._migrate`) so ids are never reused. Browser: two re-imports with changed row order kept
  Freehold land and Capital confirmed on the right ledgers.
- F2 Crosswalk applied to this tool's own codes: failed before (6 of 7 formats), passes after. Crosswalk only for prior
  mappings marked `source='legacy_v1'`; manual_review is never proposed. Two older tests in test_mapping_engine.py now mark
  their prior mapping `legacy_v1`, as the old tests relied on the bug.
- F3 Opening+Debit+Credit dropped opening: failed before, passes after. Closing = opening + debit - credit; an explicit
  closing column wins and a mismatch is a warning.
- F4 NaN stored as NULL / tb_summary TypeError: failed before, passes after. Non-finite values fail the load naming row and
  cell; `tb_summary` counts NULL lines and reports not balanced.
- F5 Subtotal rows imported as ledgers: failed before, passes after. Summary-looking rows are left out, listed in the
  result and a TB_ROWS_EXCLUDED finding; `include_excluded` keeps a real ledger such as "Total Sales".
- F6 Unparseable amounts became 0: failed before, passes after. Strict Decimal parser; ambiguous formats fail the load with
  every row and cell listed; sums are exact Decimal.
- F7 Tally: failed before, passes after. Missing closing balance blocks (unless accepted as nil); first Tally import per
  client asks the sign question with group totals and an Assets-versus-Liabilities check, remembered in client settings.
- F8 Two TB files, last wins silently: failed before, passes after. Blocked and listed; `tb_file` chooses.
- F9 Path escape, no caps, one sheet: failed before, passes after. realpath containment, absolute/`..` refused, links that
  leave the folder refused (tested with a directory junction), `intake_max_file_mb` (100) and `intake_max_rows` (100000)
  settings, multi-sheet workbooks read the first sheet with a recognisable header and list the sheets; `sheet` chooses one.
- F10 Over-confident matches: failed before, passes after. Dr/Cr balance vs master `normal_balance` and direction words
  (to/from, receivable/payable, paid/received) give a visible warning and cap confidence at 0.49; headings with several
  sub-lines are proposed as heading only (no code); content-word check stops "Provision for tax" -> gratuity.
- F11 Tolerance hard-coded float: failed before, passes after. Office setting `tb_balance_tolerance` (default 1.00) on
  Decimal totals; every message shows the difference; exact zero is reported distinctly from within tolerance.
- F12 Office-learned scan per ledger: failed before (357.97 s for 1000 ledgers vs 20,000 mappings, bound 20 s), passes after
  (a few seconds). Mappings loaded once per run into dicts.
- F13 Later-FY lookup, unbounded bulk confirm, no audit of who: failed before, passes after. Earlier FY only; confidence
  must be 0.5-1.0; manual_review and warned rows skipped; `confirmed_by` / `confirmed_at` added; `edit_log` rows record each
  confirmation and a bulk summary with count and threshold (the hash-chained audit row itself stores digests only).
- F14 Agent could scan any folder; summary ignored TB state: failed before, passes after. `intake.scan_folder` is class
  write (agent role refused); `mapping.summary.blocks_next` is true for an empty or unbalanced TB with the exact difference
  in `block_reasons`, shown as a banner on Mapping (seen in the browser: "debit and credit differ by 500.75").
- Intake proposal (PLAN agent row 1): done, simple. FY is read from the file name or header text (2025-26, FY25, 31 March
  2026) and the entity type comes from the engagement; both are shown as a proposal, with a warning finding if the FY differs
  from the engagement. It never writes anything.

Deferred / limits: FY25 is read as the year ending March 2025 (stated in the proposal text). The Tally group-to-asset/liability
check uses Tally's standard group names only; custom groups count as unknown. Real Tally exports and window mode are still
untested. The sign-convention default (debit negative) follows the documented convention and is confirmed by the user once per client.
