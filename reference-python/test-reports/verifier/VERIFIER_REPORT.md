# VERIFIER REPORT: ITFL FY 2025-26 run (r3)

Verifier: independent. I worked only from the outputs and the sources (published 17th Annual Report and AGM Notice, MAPPED_TB.csv, answer_key.md, GAS templates). Date: 7 Dec 2026.
Amounts are in Rs crore unless stated. Page refs are PDF page markers in `ITFL_17th_Annual_Report.txt` (AR) or `ITFL_17th_AGM_Notice.txt` (Notice); "L" is the text line.

## Scores (4 = minimum to ship)

| Deliverable | Score | Ship? |
|---|---|---|
| ITFL_FY26_Mapped_TB.xlsx | 4 | Yes |
| ITFL_FY26_FS_linked.xlsx | 2 | No: back to L1 |
| ITFL_FY26_Independent_Auditors_Report.docx | 3 | No: back to L2 |
| ITFL_FY26_Boards_Report.docx | 3 | No: back to L2 |
| ITFL_FY26_AGM_Notice.docx | 3 | No: back to L2 |
| Engine lane (tests + B1/B4) | 4 | Yes, with the caveat in section 5 |

## How I checked (scripts in this folder)

- `v1_recompute_tb.py`: recomputes every answer-key figure from MAPPED_TB.csv using my own Schedule III logic, without the workbook.
- `v3_excel_recalc.ps1`: opens a copy in real Excel, runs CalculateFullRebuild, probes for circular references, saves `recalc_linked.xlsx` and exports `ITFL_FY26_FS_linked_render.pdf` (162 pages). With `-BumpRow` it changes one TB cell (`recalc_linked_bump.xlsx`).
- `v4_compare_workbook.py`: compares the recalculated values with the key, scans for errors and constants, and compares the bumped copy with the original.
- `v5_render_png.py`: renders PDF pages to `png/` so I could look at them.
- `v6_docx_text.py`: dumps the Word deliverables to `.txt` for line-by-line reading against the source.
- `v7_word_pdf.ps1`: Word COM render. It hung on a Word dialog and I killed my own Word process, so the Word layout was **not** rendered: [UNVERIFIED]. I checked the docx content and footer fields (PAGE / NUMPAGES present) from the XML instead.

## 1. Figure check

**From the TB, independent of the workbook (v1)** [VERIFIED]: the TB nets to 0 for both CY and PY.
- CY: all 21 figures I could derive tie to the key exactly (total assets 438.98, equity 183.92, liabilities 255.06, revenue 377.67, other income 4.14, total expenses 345.38, EBITDA 36.43, PBT 3.29 / 2.71, deferred tax 7.62, PAT (4.91), OCI (0.39) / 0.10 / (0.29), TCI (5.20), closing cash 0.05).
- PY: the documented rounding ledger (Rs 1,00,000 debit) moves these PY figures by 0.01: total expenses 347.48, EBITDA (2.12), PBT (41.02), PAT (42.67), TCI (42.77), equity 182.81, liabilities 259.53. All other PY figures tie.
- Undocumented consequence: the answer key says PY "total equity-and-liabilities tie", which is true, but PY total equity (182.81 vs 182.82) and PY total liabilities (259.53 vs 259.52) are also each off by 0.01. The face and SOCE show 182.81, not the published 182.82.

**Workbook after Excel recalc (v4)** [VERIFIED]:
- BS, PL, OCI, TCI and EPS (CY and PY): equal to my TB recompute. CY ties to the key. PY is within the documented 0.01 ledger.
- EBITDA: **not presented** anywhere in the workbook. The published PL (AR p56) shows it.
- PL "Total expenses" is 378.52 / 386.38 (Schedule III basis, including D&A and finance costs). That is valid presentation, but the key's 345.38 cannot be read from any cell. L1's own `linked_xlsx_check.csv` marks it "PASS" using a figure it computed itself.
- **CFS, CY: fails.** Workbook vs published (AR p57): operating 23.73 vs 19.42 (+4.31), investing (8.18) vs (6.97) (−1.21), financing (28.35) vs (25.25) (−3.10). Net (12.80), opening 12.85 and closing 0.05 tie.
- **CFS, PY: absent.** D32, D39, D51 = 0 and D53/D54 are blank, against published 19.24 / 8.26 / (14.89) / 12.61 / 0.24.
- L1's self-check CSV leaves out every CFS section line and EBITDA, so these failures were not reported.
- **SOCE, PY: wrong.** Workbook opening at 1 Apr 2024 is share capital 9.14, premium 105.64, warrants 18.70, total equity 225.58, with "issues" of 0. Published (AR p58, L4049-4063) is 8.86, 95.92, 0.00, total 196.88, with issues of 0.28 + 9.72 + 18.70. The PY opening is overstated by 28.70 and the PY movements are missing.
- SOCE CY: opening 182.82 and closing 183.92 tie to the published SOCE.
- SOCE!B27 (a "must be 0" check) shows (0.01) in red on the printed page [VERIFIED render p6].

## 2. Formula audit (linked workbook) [VERIFIED]

- **Errors:** none (#REF!, #VALUE!, #DIV/0! and #NAME? scanned on every sheet after the Excel recalc). Excel reports no circular references.
- **Constants:** 39 numeric constants on BS/PL/SOCE/CFS/Note sheets. 35 are note-number labels in column B. SOCE!E12 and E21 are labelled input cells. SOCE!E13 and E22 hold a hard-coded 0 in a row labelled "(derived)", which is neither an input nor a formula (minor).
- **Cells shaded as inputs but filled with formulas:** SOCE!B17, C17, D17 and F17 carry yellow input shading but hold `=-SUMIFS(TB_PY…)`. These are the wrong PY opening values above.
- **Traces** (face, then note, then TB):
  - BS!C19 trade receivables 247.51 → Note_9!B9 → TB IA_AS042/043/045 = 2,475.1 + 99.1 − 99.1 mn. OK.
  - PL!C15 employee benefits 23.52 → Note_32!B8 → IA_PL014-018 = 21.87 + 0.54 + 0.49 + 0.62. OK.
  - BS!C44 trade payables 76.74 → Note_23!B5 → IA_EL037 + EL038 = 54.22 + 22.52. OK.
- **Flow-through test:** Mapped_TB!K13 (inventories) +1,00,00,000. Result: N13 +1e7 → Note_7!B9 74.73→75.73 → BS!C16, C25, C26 +1.00 → BS!C52 check = 1, TB check R1 = 1e7, CFS!C22 (3.98)→(4.98), CFS!C57 = −1. Pass.

## 3. Format against the GAS standard (rendered PDF, pages 2-9 viewed)

Matches GAS [VERIFIED]:
- Header block: CAPS name, office line in italics, title with year, italic units line.
- Columns: Particulars | Note | CY | PY.
- Header band fill E8EAF6.
- Double borders on the main totals.
- Number format `#,##0.00;(#,##0.00);"-"`.
- One sheet per note, with a navy 1A237E title band.

Rejects [VERIFIED by render unless tagged]:
1. **Column headings clipped** on BS/PL/CFS: "\s at 31st March, 2026", "ided 31st March". Columns C and D are 18 wide (GAS uses 160px).
2. **Signature block prints "0"** for the CFO and CS because `=CFO_NAME` and `=CS_NAME` point at blank cells. GAS prints the CFO/CS row only when a name exists. The names are in the source: CFO Sheikh Sahenawaz; CS Sainath Sundaram, M.No. F12981 (AR p55 L3836-3838; AR L1111-1113).
3. **Wrong designations:** both directors print as "Director". Published: Venkatesh Rajagopal, Chairman & Whole Time Director; Charath Ram Narsimhan, Managing Director & CEO (AR p55).
4. **Sign date prints "2026-05-16"** (ISO) on every statement. This is the same defect as B7, which is fixed in Word but not in Excel. Company_Info!B19 is a text string.
5. **FRN prints under the company name** (board side, BS!C59 / PL!C51 / SOCE!C34 / CFS!C65). GAS does the same (Engine_FS.gs L110), but it misattributes the auditor's FRN; published has "ICAI Firm Reg No.015041S" on the auditor side.
6. **Statements split across pages:** the BS signature block falls onto its own page (render p3). There is no print area and no fit-to-1-page-tall on the statement sheets (fitToHeight = 0).
7. **No print areas on Mapped_TB, SchIII_Master or Adjustments**, so the PDF is 162 pages, about 120 of them master and TB rows.
8. **Notes:**
   - No company/units header and no footer.
   - Internal ref codes (IA_AS001…) print in column D.
   - Nil template lines print (Land, Buildings, Bearer plants…).
   - Placeholder captions print: "Others (specify nature)" 4.72, which is electrical installations plus the 0.03 rounding.
   - Note 35 "Miscellaneous expenses" is 79.68 of 103.48. It lumps selling commission 30.06, showroom support 11.30, advertisement 8.92, MSME interest 3.95 and director remuneration 1.68. Schedule III Div II requires separate disclosure of items above 1% of revenue or Rs 10 lakh [INFERRED rule; amounts VERIFIED from TB].
9. **No Note 1/2** (corporate information, accounting policies) sheet, although GAS builds one (Engine_Notes.gs L140-160). Note numbers 3-36 do not match the published 2-34, while the IAR cites the published numbers (see 4.4).
10. **Face presentation:** trade payables show only the total 76.74. Schedule III Div II and the published BS split MSE dues 54.22 and others 22.52 on the face.
11. **SOCE** signature name clipped ("Venkatesh Rajagop"); check-row labels truncated (render p6).

## 4. Word reports against the published text

### 4.1 Independent Auditor's Report (AR p48-53): score 3

Present [VERIFIED]:
- Opinion, Basis (SA 700), KAMs A-D (SA 701), Other Information (SA 720), Management and Auditor responsibilities.
- s.143(3)(a)-(g) as published; Rule 11 i-vi = Rule 11(a), (b), (c), (e), (f), (g).
- CARO 3(i)-(xxi), every clause present. Annexure B (IFC GN) sections all present.
- Firm SRSV & Associates, FRN 015041S, V. Rajeswaran M.No. 020881, UDIN 26020881VICNXJ1953 (AR p52-53 L3840-3843).
- Date "16 May 2026"; KAM 12.18; CARO table 0.52 / 7.33 / 2.55 / 1.78 (sums to 12.18); loans 0.28 / 0.17; cash loss 33.34 PY; 49,48,537 warrants.
- No SA 705/706 paragraph, which is correct because the published report has none.

Rejects:
- **CARO 3(vii)(a) opinion changed:** the deliverable says "has generally been regular". Published (AR p51): "is regular". "Generally" signals delays the auditor did not report. Fix in `word_reports.py`, CARO vii(a) text: use "is regular" when the fact is unmodified.
- **KAM 3 (inventory) drops a scope statement:** published has "Auditors did not participate in the Physical Verification of Inventory" (AR p48). Restore it.
- **CARO 3(iii)(b) adds facts:** "investments made, guarantees provided, security given" is not in the source, which covers only the terms of loans (AR p51). Delete the added words.
- **CARO 3(xi)(b):** "No report … has been filed" vs published "was not required to be filed" (AR p51). Use the source wording.
- **CARO 3(xvi)(d):** the caveat "We have not, however, separately evaluated…" is omitted (AR p51).
- **CARO 3(i)(b):** "over a period of three years" is omitted (AR p50).
- These lesser omissions are [VERIFIED].
- **No page refs.** Harness L2 check 7 requires every entity fact to carry a published page ref. The docx has none and `reports_check.md` does not exist anywhere under the project. Fails.

### 4.2 Board's Report (AR p13-25): score 3

- **Internal contradiction:** the summary table prints PY EBITDA (2.12), PBT (41.02), PAT (42.67) and TCI (42.77), labelled "figures from the audited financial statements". The narrative in para 2 says (2.11) and (41.01). Published (AR L920-932): (2.11), (41.01), (42.66), (42.76).
  - Fix: take the Board's-report PY figures from the published / audited values, or drop the PY rounding ledger from the highlights source.
- **Dangling cross-references:** Annexure I, II and III are referred to but not included.
- **Omitted statement:** the Maternity Benefit Act 1961 compliance statement is in the published report (AR L1595-1597) but missing here. It is required by Rule 8(5) as amended in 2025 [INFERRED rule].
- **POSH:** "pending > 90 days: Nil" is collapsed into one phrase. Acceptable.
- **No page refs.**
- Facts checked and correct [VERIFIED]: DINs 00003565 / 07812320 / 10664467; demise 24 Nov 2025; 21 Apr 2026; postal ballot 29 May 2026; re-appointment w.e.f. 8 Aug 2026; board meetings 27 May, 12 Aug, 10 Nov 2025 and 5 Feb 2026; NRC policy 14 Aug 2023; BP & Associates P2015TN040200 (16th AGM, 29 Sep 2025); SRSV second term from the 15th AGM (16 Sep 2024) to the 20th AGM (2029); forex outgo 13.65 / 23.83; transfer to reserves 0.11; 25.20% = Rs 6,30,00,045; Ind AS from 1 Apr 2017; 10.88%; report date 1 Aug 2026.

### 4.3 AGM Notice (Notice p1-…): score 3

Verified correct [VERIFIED]:
- 9 Sep 2026, Wednesday, 11:00; book closure 3-9 Sep; e-voting 4 Sep 09:00 to 8 Sep 17:00; cut-off 2 Sep; EVSN 260807013; MCA GC 3/2025 dated 22 Sep 2025.
- 13th AGM 9 Sep 2022; age 71; Bangalore University; Regulations 17(1A), (1C), (1D); item 3 numbering matches the s.102 statement.
- Weekdays recomputed; all correct.

Rejects:
- **Fact not in the source [INFERRED]:** "The Board has appointed Mr. K. J. Chandra Mouli … as the Scrutinizer". The Notice gives only the email chandramouli@bpcorpadvisors.com (L482). The name comes from the secretarial audit report (AR L3157), not from an appointment statement. Either remove the name or tag it.
- **Missing annexure:** the Regulation 36(3) / SS-2 profile of Mrs. Rama Rajagopal, which the source's s.102 statement refers to (Notice L590-592).

### 4.4 Cross-deliverable

The IAR and Board's report cite the published note numbers (Note 7 receivables, 40 contingent liabilities, 2A leases, 6 investments, 15 and 44(iv)). The linked FS numbers receivables 9, investments 8 and ROU 4. A pack issued together would cross-refer to the wrong notes [VERIFIED].

## 5. Engine lane

- **Full suite:** `pytest -q` gives **435 passed**, 0 failed (283.9 s) [VERIFIED].
- **Coverage of B1-B10:** `test_e2e_fixes.py` covers B1-B4 and B8-B10. B5-B7 are covered in `test_word_reports.py` (placeholders, one date format, item numbering, "Chartered Accountants" once). All of B1-B10 have tests.
- **B1 OCI in the linked workbook** [VERIFIED]: A(i) (0.39) / (0.13) and A(ii) 0.10 / 0.03, net (0.29) / (0.10), signed correctly. This matches AR p56.
- **B4 SOCE opening:**
  - CY opening ties to the published SOCE (RE 41.33, total 182.82).
  - The PY column is wrong (see section 1) because neither the ITFL TB nor the workbook has the "Opening PY" column the engine fix relies on.
- **B3 contradiction:** the engine test asserts OCI is *operating, not investing*. The linked workbook still places OCI in **investing** (CFS!A37/C37 = (0.29)).
- **No fresh ITFL re-run:** the only engine ITFL output is `Indian_Terrain_Fashions_Ltd_FY2025-26_FS_DRAFT.xlsx`, dated 26 Nov, which still shows the B4 plug of 178.99 and OCI in investing. Harness L3 check 2 ("ITFL re-run: OCI, TCI, equity tie") has no current evidence [UNVERIFIED].

## 6. Rejects with exact fixes (L1 linked workbook, `app/backend/xl_linked.py`)

1. **CFS: OCI in the wrong section.** Remove CFS row 37 (OCI in investing). Add an operating adjustment `=-OCI_CY`, gross of tax, next to the provisions movement, matching engine B3.
2. **CFS: lease and ROU movements.** Separate lease additions and terminations. Lease principal = −(opening + interest + additions − terminations − closing), or an input row with offset as the engine's `cfs.adjustments` does.
   - Add back gain on lease termination (1.10) and MSME interest (3.95) in operating.
   - Target: (A) 19.42, (B) (6.97), (C) (25.25).
   - Until then, label CFS sections "derived, not agreed to published" [INFERRED causes].
3. **CFS PY:** fill D7:D55 from the published PY CFS as labelled inputs, or add a PY-opening TB column. Today every PY total shows 0.
4. **SOCE PY:** make B17, C17, D17 and F17 true inputs, prefilled from published values (8.86, 95.92, 8.01, 0.00), and derive row 22 (0.28, 9.72, 0, 18.70) as `=closing − opening`. Alternatively, read an Opening-PY TB column.
5. **PL:** add an EBITDA line (= PBT before exceptional + finance costs + D&A), as the published PL and the Board's report show it.
6. **Company_Info:**
   - B19: store a date value and format it `d mmmm yyyy`.
   - B22 = "Chairman & Whole Time Director"; B25 = "Managing Director & CEO"; B21 = "V. Rajagopal" (the name as signed on AR p55).
   - B27 = Sheikh Sahenawaz; B28 = Sainath Sundaram; B29 = F12981.
   - Wrap `=CFO_NAME` and `=CS_NAME` in `IF(CFO_NAME="","",CFO_NAME)`.
7. **Signature footer:** move "Firm Reg No" from column C to column A, under "Chartered Accountants", on BS, PL, SOCE and CFS.
8. **Print setup:**
   - Statement sheets: widen C:D to at least 24 and set fitToHeight = 1.
   - Set print areas on note sheets (A:C only, hiding the code column).
   - Exclude Mapped_TB, SchIII_Master and Adjustments from print, or set their print areas.
9. **Notes:**
   - Hide nil rows.
   - Replace "Others (specify nature)" with ledger captions.
   - Break Note 35 "Miscellaneous expenses" into lines above 1% of revenue (3.78 cr).
   - Add a Note 1/2 sheet as GAS does.
   - Split trade payables MSE / others on the BS face.
10. **Self-check:** add the CFS A/B/C, opening cash, EBITDA and PY SOCE lines to `linked_xlsx_check.csv`.

L2 fixes are listed in sections 4.1-4.3. They are all wording or content changes in `app/backend/word_reports.py` templates and the facts input: CARO vii(a), KAM 3, CARO iii(b), xi(b), xvi(d), i(b); Board's-report PY highlights; annexures; Maternity Benefit statement; Scrutinizer name; Reg 36(3) annexure; page-ref trail (`reports_check.md`).
