# Answer key - SYNTHETIC PART dataset (73 ledgers)

All figures are SYNTHETIC. Hand-computed and cross-footed; run `tbcheck.py --write-keys` to regenerate from TB.csv. INR, whole rupees; brackets = negative.

| Item | CY (INR) | PY (INR) |
|---|---:|---:|
| Total assets | 104,220,000 | 90,800,000 |
| Partners' funds (capital + current + reserve, net of drawings, incl. year's profit) | 49,070,000 | 37,400,000 |
| Other liabilities | 55,150,000 | 53,400,000 |
| Revenue (sales) | 255,000,000 | 230,000,000 |
| Total income | 257,200,000 | 231,850,000 |
| Profit before tax (after partners' remuneration and interest on capital) | 11,820,000 | 11,000,000 |
| Tax expense | 3,550,000 | 3,300,000 |
| Profit after tax | 8,270,000 | 7,700,000 |
| Depreciation | 2,100,000 | 1,900,000 |
| Cash profit = PAT + depreciation | 10,370,000 | 9,600,000 |

Notes: interest on capital (2.40 million) and working partners' remuneration (5.20 million CY, 4.80 million PY) are P&L debits with the credit in NC_EL002 (current accounts). Profit share is NOT pre-posted: the P&L carries the profit and the PT_EX006 appropriation line is deliberately absent (the TB would otherwise double count it). Partners' current accounts opening CY 15,400,000 = PY opening 4,000,000 + credits 7,200,000 + PY PAT 7,700,000 - PY drawings 3,500,000. Stock uses opening and closing legs; closing stock also sits on the balance sheet.
