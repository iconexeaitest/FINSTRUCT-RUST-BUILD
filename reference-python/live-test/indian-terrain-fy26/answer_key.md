# Answer key - Indian Terrain Fashions Ltd, standalone, FY 2025-26 (comparative FY 2024-25)

Source: 17th Annual Report, standalone financial statements. Units: INR crore, as published (2 decimals, brackets = negative). Page refs are PDF page numbers (the `===== PAGE n =====` markers); printed folio in brackets.

| Item | FY 2025-26 | FY 2024-25 | Source caption | PDF page |
|---|---|---|---|---|
| Total assets | 438.98 | 442.34 | Total Assets (text line 3873) | 55 (folio 50) |
| Total equity | 183.92 | 182.82 | Total equity (text line 3878) | 55 (folio 50) |
| Total liabilities | 255.06 | 259.52 | Total liabilities (text line 3898) | 55 (folio 50) |
| Total equity and liabilities | 438.98 | 442.34 | Total equity and liabilities (text line 3899) | 55 (folio 50) |
| Revenue from operations | 377.67 | 340.60 | Revenue from operations (text line 3929) | 56 (folio 51) |
| Other income | 4.14 | 4.76 | Other income (text line 3930) | 56 (folio 51) |
| Total income | 381.81 | 345.36 | Total Income (text line 3931) | 56 (folio 51) |
| Total expenses | 345.38 | 347.47 | Total expenses (text line 3938) | 56 (folio 51) |
| EBITDA | 36.43 | (2.11) | Earnings before interest, tax, depreciation and amortisation (EBITDA) (text line 3939) | 56 (folio 51) |
| PBT before exceptional items | 3.29 | (41.01) | Profit / (Loss) before tax (text line 3943) | 56 (folio 51) |
| Exceptional items (as printed; negative = charge) | (0.58) | - | Exceptional items (text line 3944) | 56 (folio 51) |
| PBT after exceptional items | 2.71 | (41.01) | Profit / (Loss) before tax (text line 3945) | 56 (folio 51) |
| Current tax | - | - | Current tax (text line 3947) | 56 (folio 51) |
| Deferred tax | 7.62 | 1.65 | Deferred tax (text line 3948) | 56 (folio 51) |
| Total tax expense | 7.62 | 1.65 | Total Tax Expense (text line 3950) | 56 (folio 51) |
| PAT (loss for the year) | (4.91) | (42.66) | Profit / (Loss) for the Year (text line 3951) | 56 (folio 51) |
| OCI before tax: remeasurement of post-employment obligations | (0.39) | (0.13) | Remeasurements of post-employment benefit obligations (text line 3954) | 56 (folio 51) |
| OCI tax | 0.10 | 0.03 | Income tax relating to the above item (text line 3955) | 56 (folio 51) |
| OCI for the year, net of tax | (0.29) | (0.10) | Other Comprehensive Income for the Year, net of tax (text line 3956) | 56 (folio 51) |
| Total comprehensive income / (loss) | (5.20) | (42.76) | Total comprehensive Income/(Loss) for the year (text line 3957) | 56 (folio 51) |
| EPS basic (INR) | (0.98) | (9.48) | Basic in ` per share (text line 3959) | 56 (folio 51) |
| EPS diluted (INR) | (0.98) | (9.48) | Diluted in ` per share (text line 3960) | 56 (folio 51) |
| Net cash from operating activities | 19.42 | 19.24 | Net cash generated from operating activities (text line 4007) | 57 (folio 52) |
| Net cash from investing activities | (6.97) | 8.26 | Net cash (used in)/generated from investing activities (text line 4017) | 57 (folio 52) |
| Net cash from financing activities | (25.25) | (14.89) | Net cash generated from/(used in) financing activities (text line 4026) | 57 (folio 52) |
| Net increase/(decrease) in cash and cash equivalents | (12.80) | 12.61 | Net increase / (decrease) in cash and cash equivalents (text line 4027) | 57 (folio 52) |
| Cash and cash equivalents - opening | 12.85 | 0.24 | Cash and cash equivalents at the beginning of the financial year (text line 4028) | 57 (folio 52) |
| Cash and cash equivalents - closing | 0.05 | 12.85 | Cash and cash equivalents at end of the year (text line 4029) | 57 (folio 52) |

## Presentation differences to expect in the FinStruct DIV2 output (not errors in the source)

- Net impairment losses on financial and contract assets (PY 3.30) is mapped to IA_PL036 (separate Impairment losses heading in the master); in the published Note 29 it sits inside Other expenses (PY 113.20).
- Garment processing costs (1.53 / 1.87) is mapped to IA_PL010 (Cost of materials consumed) because the master has no job-work line; judgement, flag for review.
- Changes in inventories is a single net ledger on IA_PL012 (the master has gross opening/closing codes only; a TB that carries closing stock on the balance sheet cannot also carry both gross P&L legs and sum to zero). The app treats this heading as signed.
- Customer loyalty programme (0.89 / 1.57) is shown by the company as a separate current liability line; mapped to IA_EL046 (Other current liabilities - contract liabilities).
- Retained earnings in the TB is the OPENING balance (CY 41.33, PY 84.09); closing RE (36.13 / 41.33) arises after profit and OCI.
- TB-derived figures tie to this key exactly for FY 2025-26. For FY 2024-25 the published current-liability lines add to 212.87 against a printed subtotal of 212.86, so the TB needs a debit of INR 1,00,000 in the ledger 'Rounding difference (published rounding)' (Other expenses): TB-derived PY total expenses, EBITDA, PBT, PAT and TCI differ from the key by 0.01 crore; PY total assets and total equity-and-liabilities tie.
- Three captions needed in-caption rounding ledgers (note detail does not add to the face): PPE (+0.03 CY, +0.02 PY), ROU assets (-0.01 PY), current investments (+0.01 CY).
- Deferred tax on face = 7.62 / 1.65; Note 4 shows 7.52 / 1.61 charged to profit or loss plus OCI items. Face figures are used.

## Published-figure inconsistencies found while extracting (source issues, not mapping errors)

- PY (31-Mar-2025) current liabilities: line items add to 212.87, subtotal printed 212.86 (0.01 rounding).
- Note 2 PPE: class columns do not add to the Total column (CY gross 60.51 vs 60.53; carrying 14.19 vs 14.22; PY gross 58.87 vs 58.89; carrying 17.57 vs 17.59).
- Note 2A ROU PY: Building 24.41 + Fixtures 0.83 = 25.24 vs total 25.23.
- Note 6 CY: mutual-fund lines add to 8.12 vs 8.13.
- Note 4 vs face: DTA movement 18.60 -> 10.98 = 7.62 equals the face deferred-tax charge, yet the face also shows OCI tax credit 0.10; Note 4 splits 7.52 (P&L) and 0.10 (OCI).
