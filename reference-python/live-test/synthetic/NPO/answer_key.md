# Answer key - SYNTHETIC NPO dataset (65 ledgers, education trust with FCRA and CSR grants) - R&P CASE

All figures are SYNTHETIC. Hand-computed and cross-footed; run `tbcheck.py --write-keys` to regenerate from TB.csv. INR, whole rupees; brackets = negative.

| Item | CY (INR) | PY (INR) |
|---|---:|---:|
| Total assets | 90,950,000 | 89,370,000 |
| Funds (corpus + earmarked + reserves + accumulated surplus, incl. year's result) | 70,050,000 | 68,170,000 |
| Other liabilities (capital grants 6.50 million, loans, current liabilities) | 20,900,000 | 21,200,000 |
| Revenue (all income except interest) | 39,650,000 | 34,020,000 |
| Total income | 41,250,000 | 35,420,000 |
| Surplus / (deficit) for the year | 880,000 | (1,030,000) |
| Tax expense | 0 | 0 |
| Depreciation | 1,600,000 | 1,450,000 |
| Cash surplus = surplus + depreciation | 2,480,000 | 420,000 |

Receipts and Payments test (derived from the two TB columns): cash and bank ledgers are TR_AS009 cash on hand (60,000 CY, 55,000 PY), TR_AS010 banks (3,290,000 CY, 3,975,000 PY) and TR_AS023 FCRA bank (2,400,000 CY, 2,900,000 PY). Closing cash and bank CY 5,750,000; opening (PY closing) 6,930,000; net decrease 1,180,000. R&P must open at 6,930,000 and close at 5,750,000, with FCRA receipts (9.00 million) shown separately.

Notes: opening accumulated surplus CY 37,670,000 = PY opening 38,700,000 - PY deficit 1,030,000. Corpus donations received CY 1,000,000, corpus FDs 18.00 million plus government securities 3.00 million = corpus 21.00 million. FCRA income CY 9,000,000 (7.50 million from one UK donor, 1.50 million others). The CSR receivable and the trustee loan are party-named.
