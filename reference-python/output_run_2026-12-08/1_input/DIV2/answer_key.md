# Answer key - SYNTHETIC DIV2 dataset (92 ledgers, Ind AS)

All figures are SYNTHETIC. Hand-computed and cross-footed; run `tbcheck.py --write-keys` to regenerate from TB.csv. INR, whole rupees; brackets = negative.

| Item | CY (INR) | PY (INR) |
|---|---:|---:|
| Total assets | 621,900,000 | 573,450,000 |
| Total equity | 277,300,000 | 229,350,000 |
| Other liabilities (non-equity) | 344,600,000 | 344,100,000 |
| Revenue from operations | 600,000,000 | 554,500,000 |
| Total income | 603,400,000 | 557,400,000 |
| PBT | 65,050,000 | 50,100,000 |
| Tax expense (current + deferred) | 16,000,000 | 11,700,000 |
| PAT | 49,050,000 | 38,400,000 |
| OCI net of tax | (1,100,000) | (650,000) |
| Total comprehensive income | 47,950,000 | 37,750,000 |
| Depreciation and amortisation | 26,300,000 | 25,300,000 |
| Cash profit = PAT + depreciation | 75,350,000 | 63,700,000 |

Notes: opening retained earnings CY 59,350,000 = PY opening 21,600,000 + PY PAT 38,400,000 - PY OCI 650,000. OCI ledgers (IA_OC001, IA_OC005) are in the TB as signed ledgers and fall into retained earnings, as in the ITFL set. Stock: raw materials sit inside cost of materials consumed (single ledger); FG and WIP use opening and closing legs.
