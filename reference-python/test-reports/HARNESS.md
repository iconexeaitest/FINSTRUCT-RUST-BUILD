# FinStruct 2 — r3 run harness (Coordinator / Workers / Verifier)

Jurisdiction: India. As-at: FY 2025-26 (1 Apr 2025 – 31 Mar 2026, Indian FY). Audience: statutory auditor / CA office.
Primary sources: ITFL 17th Annual Report (indianterrain.com investor page, `live-test/indian-terrain-fy26/source/`), user's GAS templates (`ref files/FS_Tool_GApps_v2.zip`, NCE zips), ICAI GN on CARO (`ref files/law/`), Schedule III Div II, e-filing portal for AY 2026-27 rates.
Plan taken (user asked to build without a stop): lanes below run in parallel; the Verifier runs only after all three hand in.

## Lanes and acceptance checks (a stranger can audit these)

| Lane | Owned output | Acceptance checks |
|---|---|---|
| L1 Linked Excel | `app/backend/xl_linked.py`, `outputs/ITFL_FY26_FS_linked.xlsx`, `outputs/ITFL_FY26_Mapped_TB.xlsx`, updated TB templates | 1) Zero hard-coded amounts on BS/PL/SOCE/CFS/Note sheets (every amount is a formula). 2) After recalculation, every `answer_key.md` figure ties CY and PY to 0.01 cr. 3) TB check (N col sum) = 0 and BS check cell = 0. 4) GAS format: header block, Particulars/Note/CY/PY, #e8eaf6 header band, double-underlined totals, one sheet per note with navy title band, dual signature footer. 5) Changing one TB cell flows to note, face and totals. |
| L2 Word reports | `app/backend/word_reports.py`, `outputs/ITFL_FY26_Independent_Auditors_Report.docx`, `_Boards_Report.docx`, `_AGM_Notice.docx`, `reports_check.md` | 1) IAR has SA 700/701/720 sections, s.143(3)(a)–(i), Rule 11(a)–(g), s.197(16). 2) CARO 3(i)–(xxi) complete; no placeholder text. 3) IFC Annexure has all GN sections. 4) Board's report covers s.134(3) / Rule 8 items; highlights tie to the FS. 5) Notice item numbers match the s.102 statement. 6) Dates read "16 May 2026"; "Chartered Accountants" once. 7) Every entity fact carries a page ref to the published report. |
| L3 Engine fixes | statements/intake/taxcomp/disclosure/app.js changes, `tests/test_e2e_fixes.py` | 1) B1–B10 each have a regression test. 2) ITFL re-run: OCI, TCI and equity tie to the answer key. 3) Full pytest green. |

## Tags
Every figure or fact in a deliverable is one of: **[VERIFIED]** (read in the primary source or recomputed), **[INFERRED]** (derived; step stated), **[UNVERIFIED]** (not confirmed — never filled in).

## Verifier (independent; gets outputs + sources, never worker reasoning)
- Recomputes every answer-key figure from `MAPPED_TB.csv` with its own script.
- Recalculates the linked workbook (LibreOffice headless), renders it to PDF and looks at the pages for clipping, overlap and format drift from the GAS standard.
- Scans the formula references: no hard-coded amounts, no #REF!, no circular references.
- Reads the Word reports against the published ITFL reports section by section.
- Scores each deliverable 1–5 against the checks above. 4 is the minimum to ship. A score of 1–3 goes back to its lane with the exact fix.

## Circuit breaker
At most 2 revision loops per lane. If a check still fails, stop and report the exact gap to the user.

## Delivery order (user's)
1. Mapped TB with ITFL figures.
2. Linked FS workbook.
3. Auditor's report and Board's report.
4. User guide update.
5. Word test report with screenshots.
6. HTML summary.
7. Audit trail: lanes, re-tested calculations, verified vs unverified, caveats, decisions needed.
