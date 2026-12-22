# FinStruct 2 — checkpoint 07-12-2026 (r3 → production beta 1)

Root: `D:\Claude projects\projects\finance\FinStruct (FS Builder)\`. App: `app\` (FastAPI + SQLite; python `app\.venv\Scripts\python.exe`; tests `-m pytest -q`, last green 435). Not a git repo; backup `_backup-pre-r3-2026-11-26.zip`. Read `HANDOFF.md`, `test-reports\HARNESS.md`, `test-reports\verifier\VERIFIER_REPORT.md` first.

## Built in r3 (done)
- EPS (`eps.py`), current/deferred tax + reconciliation (`taxcomp.py`), R&P account (`rp.py`), consolidation (`consol.py`), disclosure checklist (`disclosure.py`), rollover carries profit to reserves (`finish.py`), TB template download, all wired in UI and exports.
- E2E bug fixes B1–B10: signed OCI lines, SOCE openings from TB, CFS adjustments tool, note numbering (`tests/test_e2e_fixes.py`).
- `xl_linked.py`: GAS-format linked workbook (15-col Mapped_TB, SchIII_Master, Adjustments, one sheet per note, BS/PL/SOCE/CFS all formulas). Recalc via pycel (`tests/xl_recalc.py`). All 19 answer-key figures tie CY/PY.
- `word_reports.py`: IAR (SA 700/701/705/706/720, 143(3), Rule 11, 197(16), CARO 3(i)–(xxi), IFC annexure), Board's report, AGM notice; 120 new facts.
- Live data: Indian Terrain FY26 (`live-test\indian-terrain-fy26\`: MAPPED_TB.csv, facts.json, answer_key.md, source PDF/txt). Outputs in `test-reports\outputs\`.

## Open from verifier loop 1 (scores: TB 4, linked xlsx 2, IAR 3, BR 3, Notice 3, engine 4)
Linked xlsx (`xl_linked.py`, partly edited — was replacing `_cfs`):
1. OCI out of investing into operating.
2. A non-cash input block for leases with source pages, so CFS ties to 19.42 / (6.97) / (25.25).
3. A PY_Inputs sheet for PY CFS and SOCE openings (8.86 / 95.92 / 0 plus PY share issue).
4. EBITDA line.
5. Signatures: real dates, designations, CFO Sheikh Sahenawaz, CS Sainath Sundaram F12981. Verify each against the source.
6. FRN on the auditor side.
7. Widths and print areas.
8. Split Misc expenses of 79.68 cr into the published heads.
9. Extend `linked_xlsx_check.csv`.
10. Fresh engine exports.

Word (`word_reports.py`):
1. CARO vii(a) "is regular".
2. Inventory KAM sentence.
3. BR prior-year table vs text (0.01).
4. Scrutiniser as the source states.
5. Reg 36(3) director annexure; RTA/KYC notes.
6. s.177(8), Maternity Benefit, ESOP, insider trading, Annexures I–III.
7. `reports_check.md` with page refs.

Then re-run the independent verifier. Gate: score 4 or more; at most 2 loops.

## User feedback for production beta 1 (07-12-2026) — plan first, then build
1. R&P only for non-company entities (trusts, AOPs, individuals, as a cross-check). Companies get the CFS, which is optional for exempt companies and mandatory for the rest, driven by client master data.
2. FS_Linked output in Big4 style: no gaudy fills. Add output-style options in client master or reports (grid, font, borders), with a sample screenshot.
3. Board's report: a properly styled docx with headings and an automatic TOC.
4. Auditor's report reasoning:
   - The workflow is FS → auditor's report → Board's report, and the BR comments on the auditor's opinion where needed.
   - Define FS-based metrics or triggers (negative net worth trend, going concern, losses, defaults, CARO triggers) that propose an opinion type, emphasis of matter or other matter.
   - User-defined rules, plus free-text "mild" comments in the opinion paragraph (e.g. "subject to shareholders' funds negative in increasing trend").
   - A full reporting workflow after the FS.
5. Depreciation section: the TB is the single source of truth, and all routing flows from the TB (the GAS approach).
6. Compare market tools (e.g. assure.ai and similar) and add simple differentiators.
7. An AI corner: plug any AI API internally, like the GSTR-9 ARW cloud tool.
8. Synthetic datasets for each entity type (DIV1, DIV2, LLP, PART, PROP, AOP, NPO), built from web-sourced similar cases, then tested end to end.
9. Deliverable: production beta 1.

## Standing rules
- No step narration; give a final short summary.
- Token economy.
- Accuracy is a strict guardrail.
- Harness: Coordinator, then Workers, then an independent Verifier.
- Each test run goes in `output_run_<date>\` with 1_input, 2_process_files, 3_process_reports and 4_output_files. Add a Word report with a screenshot per stage, a summary per non-working aspect, an HTML summary and an updated user guide.
- Check that the guardrails work (TB sums to zero, adverse gate, only humans confirm mapping, maker/checker, lock, no invented facts) and that each agent did its intended job.
- Fork to a new chat when the context grows large.
