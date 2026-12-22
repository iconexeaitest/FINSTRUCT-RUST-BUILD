# VERIFIER REPORT, LOOP 2: ITFL FY 2025-26 run (r3)

Verifier: independent. I worked only from the outputs and the sources (17th Annual Report and AGM Notice text/PDF, MAPPED_TB.csv, answer_key.md, synthetic TB folders). I did not read any worker reasoning. Date: 8 Dec 2026.
Amounts are in Rs crore unless stated. "AR L" / "Notice L" means a line in `ITFL_17th_Annual_Report.txt` / `ITFL_17th_AGM_Notice.txt`.
Loop-2 evidence is in `test-reports/verifier/loop2/`.

## Scores (4 = ship)

| Deliverable | Loop 1 | Loop 2 | Ship? |
|---|---|---|---|
| ITFL_FY26_FS_linked.xlsx | 2 | **3** | No: back to L1 (last loop under the circuit breaker) |
| Style samples (big4 / classic_gas / minimal) | n/a | 4 | Yes. big4 is restrained: no fills, Arial, rules only on totals |
| ITFL_FY26_Independent_Auditors_Report.docx | 3 | 4 | Yes (cross-ref caveat X1) |
| ITFL_FY26_Boards_Report.docx | 3 | 4 | Yes (minor items B1-B4) |
| ITFL_FY26_AGM_Notice.docx | 3 | 4 | Yes |
| reports_check.md | absent | 4 | Yes (tag caveat R1) |
| linked_xlsx_check.csv | n/a (incomplete) | 4 | Yes |
| Synthetic datasets (7) | n/a | 4 | Yes (plausibility caveats S1-S3) |
| plan/market-comparison.md | n/a | 4 | Yes (one overstated claim M1) |

## How I checked (loop-2 scripts)

- `v1_recompute_tb.py` (re-run): TB nets to 0 for CY and PY. All 21 CY figures tie to the key. PY figures still differ by 0.01 because of the documented rounding ledger [VERIFIED].
- `v3_excel_recalc.ps1` → `loop2/recalc_linked.xlsx`, `loop2/FS_linked_render.pdf`. Excel CalculateFullRebuild ran with **no circular references** [VERIFIED].
- Bump test: Mapped_TB!K13 +1,00,00,000 → `loop2/recalc_linked_bump.xlsx`. Flow: N13 +1e7 → BS!C16 74.73→75.73 → C25/C26 +1.00 → BS!C54 check = 1, TB R1 = 1e7, CFS!C27 (3.98)→(4.98), CFS!C36 19.42→18.42, CFS!C69 = −1. **Pass** [VERIFIED].
- `loop2/l2_dump.py`, `loop2/l2_scan.py`, `loop2/notes_dump.txt`: recalculated values, error scan, constants, print setup, hidden rows.
- `loop2/v6b_docx_text.py`, `loop2/docx_struct.py`: text dumps, style census and TOC-field check.
- Word COM render to PDF (`loop2/*.pdf`; this time it did not hang). Board's report 16 pp, IAR 14 pp, Notice 6 pp. I viewed the TOC page and IAR p1 [VERIFIED].
- `loop2/refcheck.py`: checks every reports_check.md line ref against the page markers. I also read 26 of the cited lines by eye.
- `loop2/synth_check.py`: my own TB recompute for the 7 synthetic sets. I also ran their `tbcheck.py` in validate-only mode, which exits 0.
- Web: 5 market claims checked (AssureAI price, ICAI listing, Tally add-on prerequisites, Tally TSS, finrep.ai features).

## 1. Loop-1 reject items: status

### Linked workbook (section 3 and section 6 of the loop-1 report)

| # | Loop-1 item | Status | Evidence |
|---|---|---|---|
| 1 | CFS: OCI in investing | **Fixed** | Investing has no OCI row. OCI (0.39) is an operating adjustment at CFS!C14 |
| 2 | CFS CY sections wrong (23.73 / (8.18) / (28.35)) | **Fixed, within 0.01** | A 19.42 (C36); B (6.98) (C48, published (6.97)); C (25.24) (C63, published (25.25)); net (12.80). See AR L4007, L4017, L4026 |
| 3 | CFS PY absent | **Fixed** | D36 19.24, D48 8.26, D63 (14.89), D65 12.61, D66 0.24, from PY_Inputs with AR page/line refs |
| 4 | SOCE PY opening wrong | **Fixed** | Row 17: 8.86 / 95.92 / 8.01 / 84.09 / 0 = 196.88. Row 22: issues 0.28 / 9.72 / 18.70. Matches AR p58 |
| 5 | No EBITDA | **Fixed** | PL!C23 36.43 / (2.12) |
| 6 | Company_Info: date, designations, CFO/CS | **Fixed** | B20 is a real date; faces print "16 May 2026". Designations: Chairman & Whole Time Director, Managing Director & CEO. CFO Sheikh Sahenawaz, CS Sainath Sundaram F12981. DINs 00003625 / 06497859 match AR L2451 |
| 7 | FRN on board side | **Fixed** | BS!A62 "ICAI Firm Reg No. 015041S" on the auditor side |
| 8 | Print setup | **Fixed** | Statements fitToPage 1x1, C:D width 30. Every sheet is one page except SchIII_Master (4) and Mapped_TB (2). Notes print A:C, and the code column D is hidden |
| 9a | Nil rows print | **Fixed** | 89 of 90 nil note rows hidden |
| 9b | "Others (specify nature)" | **Partly** | Caption is gone, but Note 3 row 12 now prints "Rounding to published total ... (note figures do not add to face)" 0.03 / 0.02, and the label is clipped |
| 9c | Note 35 lumping | **Fixed** | Split into 16 lines. "Miscellaneous" 5.49 is labelled as ledgers each not exceeding 1% of revenue |
| 9d | No Note 1/2 | **Partly** | The sheet exists, but 2.2-2.9 are "[UNVERIFIED - not entered]" stubs |
| 9e | Notes lack company/units header and footer | **Not fixed** | 0 of 34 note sheets have a header or footer, and no units line (render p7) |
| 10 | Trade payables MSE split on face | **Fixed** | BS rows 45-46: 54.22 / 22.52 |
| 11 | SOCE clipping | **Partly** | The name fits. "Chairman & Whole Time" is still clipped, and the B27 label is cut ("(must i") (render p4) |
| — | SOCE!B27 check prints (0.01) | **Not fixed** | Same PY rounding-ledger cause. The self-check flags it honestly |
| — | Self-check missing CFS / EBITDA / SOCE PY | **Fixed** | linked_xlsx_check.csv has 95 rows, including CFS, EBITDA and SOCE PY |
| — | SOCE!E13/E22 hard-coded 0 | **Fixed** | Only E12/E21 (labelled dividend inputs) remain as constants. The other 35 constants are column-B note numbers |

### Word reports

| Item | Status | Evidence (loop2/*.txt line) |
|---|---|---|
| CARO vii(a) "generally" | **Fixed** | IAR L85 "is regular" |
| KAM 3 scope statement | **Fixed** | IAR L14 "Auditors did not participate in the physical verification of inventory" |
| CARO iii(b) added words | **Fixed** | IAR L77 covers terms of loans only |
| CARO xi(b) wording | **Fixed** | IAR L106 "was not required to be filed" |
| CARO xvi(d) caveat | **Fixed** | IAR L118 "We have not, however, separately evaluated…" |
| CARO i(b) three years | **Fixed** | IAR L64 |
| No page refs / reports_check.md missing | **Fixed** | 164 facts, all with page + line. All 164 line refs fall on the cited page |
| BR PY highlights contradiction | **Fixed** | Table shows (2.11) / (41.01) / (42.66) / (42.76) as published, with a note explaining the 0.01 gap to the FS |
| BR Annexures I-III dangling | **Fixed** | All three are included. Annexure I figures (14:1, 11:1, 20%, 12%, 16.08%, 263, 11.31%) match AR L1668-1679 |
| BR Maternity Benefit statement | **Fixed** | Section 31 |
| Notice scrutinizer name | **Fixed** | Note 10 gives only the e-mail (Notice L482) |
| Notice Reg 36(3) annexure | **Fixed** | Profile table matches AR L850-882 (DOB 6 Aug 1955, 83,66,930 shares, Rs 2.60 lakh sitting fees, Celebrity Fashions) |
| Cross-deliverable note numbers (loop-1 4.4) | **Not fixed** | X1 below |

## 2. Figures: my recalc against linked_xlsx_check.csv [VERIFIED]

Every "workbook" value in the CSV equals my Excel-recalculated value. I compared the BS, PL, SOCE (CY and PY) and CFS A/B/C/net/opening/closing lines one by one against `loop2/dump_face.txt`.
- The CSV marks the PY 0.01 differences and the CFS B/C 0.01 differences as PASS. That is within the 0.01 harness tolerance.
- It FLAGs SOCE!B27 (0.01) correctly.
- The PY 0.01 differences are the documented rounding ledger. The CFS B/C 0.01 is a rounding split: workbook "premium" 5.32 against published 5.31, with the offset in investing.

## 3. New or remaining defects

### Linked workbook (score 3)

- **W1, CFS face presentation.** CFS_Adjustments reclassifications print as offsetting line pairs on the face. Examples:
  - "Right-of-use assets acquired under new leases (non-cash)" shows +2.39 in investing and (2.39) in financing (C41/C59).
  - Remeasurement 3.99 shows in both sections (C42/C60).
  - "Loans to employees (investing, as in the published cash flow)" prints in the **operating** section (C18).
  - "Increase in fixed deposits … (operating …)" shows (2.92) in operating and +2.92 in investing (C19/C46).

  Ind AS 7 para 43 says non-cash transactions are left out of the statement and disclosed elsewhere [INFERRED rule]. The labels also read as engineering notes. The section totals are right; the face is not presentable.
- **W2, PL caption placeholder.** PL!A42 reads "(face value ₹ per share as in Company_Info)". It should be "face value ₹2 per share" (=FACE_VALUE).
- **W3, PY internal inconsistency.** CFS!D8 PY PBT (41.01) comes from the published PY CFS, while PL!D25 shows (41.02). The cause is the same TB rounding ledger.
- **W4, Note 31 caption.** "Inventories at the beginning of the year (3.98) / 26.71" is the net change, not the opening stock. It should show opening 70.75, closing 74.73, net (3.98).
- **W5, Note 16 mixes bases.** Premium 129.65 is the closing balance, but retained earnings 41.33 is the opening balance, and no "opening/closing" labels are given.
- **W6, GAS check 4 (default deliverable).** The `ITFL_FY26_FS_linked.xlsx` in outputs is byte-identical in size to the big4 sample (198,810 bytes). It has no E8EAF6 header band and no navy 1A237E note title band (BS!A6 and Note_3!A1 have no fill). Those exist only in classic_gas. Either name classic_gas as the harness format or change the check.
- W7: notes still have no company/units header or footer (item 9e). The Note 3 rounding row prints. Note 2 is mostly stubs.
- W8: "Check … must be 0" rows print on the BS, SOCE and CFS faces. They are fine in a draft but should not print in a signed set.
- Classic_gas render: the second trade-payables caption is clipped at column A (BS_classic_gas.png).

### Cross-deliverable

- **X1.** The IAR cites published note numbers that do not exist, or point elsewhere, in the linked FS:
  - "Refer Note 40" (IAR L12, L48), Note 7 receivables (L13), Note 2A leases (L15).
  - Board's report s.10 cites "Note 6" investments.
  - Linked FS: receivables are Note 9, investments Note 8, ROU Note 4, and there is no Note 40.

  This is correct against the published AR, but a pack issued from this tool would mis-cross-refer.

### Board's report (4)

- B1: The table caption "(g) Excess amount for set off (Rs. crore)" is styled Heading 3, so it appears in the TOC (render p2).
- B2: MR-3 is pasted verbatim with extraction artifacts. Sentences are fused ("…Regulations, 2021 We further report that…") and a line breaks mid-sentence ("…except" / "w.e.f 21 April 2026"). The typos come from the source.
- B3: "Rs." and "₹" are mixed.
- B4 (source issue, info): the Notice annexure says "Held 5; attended 4" (copied from AR L877-878), while the Board's report says four meetings (AR L1095). The contradiction is in the published source; flag it, don't silently pick one.
- Headings: 41 H1, 11 H2, 1 H3, all real styles. The TOC field is present, and Word renders it with page numbers [VERIFIED].

### reports_check.md (4)

- R1: Derived booleans are tagged VERIFIED on an indirect phrase. Examples: `is_section8`, `is_startup`, `special_act` rest on the CIN; `is_dormant` rests on "apparel and retail". Under HARNESS these are [INFERRED] and should be tagged so.

### Synthetic datasets (4)

All 7 balance to 0 in CY and PY, and every code is in its master. Every answer-key line I recomputed ties:
- assets
- equity / funds
- other liabilities
- revenue
- total income
- PBT / PAT
- tax
- depreciation
- cash profit
- OCI / TCI (DIV2)
- roll-forward notes

NPO funds 70.05 plus other liabilities 20.90 is correct, with capital grants 6.50 treated as a liability. The SYNTHETIC label is in every facts.json and answer_key.md.
- S1: LLP current tax 4.2 mn on PBT 19.05 mn is 22%. LLPs pay 30% plus cess, and surcharge above Rs 1 crore, about 31-35% [INFERRED]. Implausible.
- S2: PART tax is exactly 30% of PBT and ignores the 12% surcharge for income above Rs 1 crore plus cess [INFERRED]. Minor.
- S3: SOURCES.md still says "`tbcheck.py` … was NOT executed". That is stale: it runs and exits 0. TB.csv files carry no SYNTHETIC marker, so a TB copied out alone is unlabelled.

### market-comparison.md (4)

Spot-checked [VERIFIED by web, 8 Dec 2026]:
1. AssureAI Standard Rs 49,999 / Premium Rs 74,999 excl. taxes (techjockey). True.
2. AssureAI is an ICAI member offer (bs.icai.org/?p=2818: 50% off year 1, 40% after). True. Black Horse is not on that page; the document attributes it to ai.icai.org, which I did not check.
3. Tally add-on needs TallyPrime 7.1+ and Excel 2016+ (help.tallysolutions.com). True.
4. The add-on needs valid TSS and is single-company only in Release 7.1 (Tally FAQ, via search). True.
5. finrep.ai offers rounding scale, a disclosure-checklist agent, roll-forward, SOC 2 Type II + ISO 27001, a free trial, and no published price. True.

No invented product, feature or price found.
- **M1 (overstated):** "Prior-year comparatives are awkward if PY is a separate Tally company". The help page has an explicit "Previous Year data is in a separate Company" option. Soften or remove.

## 4. Exact fixes for the workbook (score < 4): `app/backend/xl_linked.py`

1. **W1:** Remove CFS rows 41-47 and 59-61 and the reclassification pairs in rows 14-19. Fold each reclassification into its target line before printing:
   - ROU additions and remeasurement net out of investing and financing.
   - Gain on lease termination becomes one operating add-back with the label "Gain on termination of leases".
   - FD increase goes into operating "(Increase) in other financial assets".
   - Loans to employees go into the investing line only.

   Add a "Non-cash investing and financing transactions" footnote listing ROU additions 2.39 and remeasurement 3.99. Target section totals stay 19.42 / (6.97) / (25.25).
2. **W2:** PL!A42 = `="XIII. Earnings per equity share (face value ₹"&FACE_VALUE&" per share)"`.
3. **W3:** Take the CFS PY PBT from `PBT_PY`, or take the PL PY from published values. One PY basis for the whole pack.
4. **W4:** Note 31 rows: opening inventories (PY closing), closing inventories (CY closing), net change.
5. **W5:** Note 16: show opening / additions / closing per reserve, or closing balances only.
6. **W6:** Make classic_gas the default output for the harness check, or amend HARNESS check 4 to "the selected style". Pick one.
7. **W7:** Add the header block (company name, units line) and a footer to every note sheet. Drop the rounding row from the printed note, or label it "Rounding difference". Flag the Note 2 stubs in the cover sheet rather than on the printed note.
8. **W8:** Put the check rows outside the print area. Widen SOCE C and D to at least 26, or wrap the designation text.

## 5. Pack-level fix (X1)

Either renumber the linked-FS notes to the published scheme (2-34, 2A), or generate the IAR and Board's report note references from the workbook note map, so a single pack cross-refers correctly.
