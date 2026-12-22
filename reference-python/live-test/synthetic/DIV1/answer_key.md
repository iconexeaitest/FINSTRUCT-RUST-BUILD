# Answer key - SYNTHETIC DIV1 dataset (80 ledgers) - STRESS CASE

All figures are SYNTHETIC. Hand-computed and cross-footed; run `tbcheck.py --write-keys` to regenerate from TB.csv. INR, whole rupees; brackets = negative.

| Item | CY (INR) | PY (INR) |
|---|---:|---:|
| Total assets (net of accumulated depreciation and allowance) | 276,700,000 | 307,400,000 |
| Equity / net worth | (37,800,000) | (11,300,000) |
| Other liabilities (non-equity) | 314,500,000 | 318,700,000 |
| Revenue from operations | 243,000,000 | 268,500,000 |
| Total income | 243,900,000 | 269,200,000 |
| PBT | (26,500,000) | (1,150,000) |
| Tax expense | 0 | 0 |
| PAT | (26,500,000) | (1,150,000) |
| Depreciation and amortisation | 12,200,000 | 12,700,000 |
| Cash profit / (cash loss) = PAT + depreciation | (14,300,000) | 11,550,000 |

Stress triggers built in (for the opinion engine and CARO):
- Net worth negative in both years and falling: (1.13) crore to (3.78) crore. Paid-up capital plus premium 7.00 crore, accumulated deficit 10.78 crore at CY end.
- Cash loss in CY of 1.43 crore (PAT less 1.22 crore depreciation); a cash profit of 1.16 crore in PY. CARO 3(xvii) trigger.
- Current liabilities far exceed current assets (current ratio below 1).
- Interest accrued and due on term loan rose 0.30 crore to 0.75 crore (possible default, CARO 3(ix) check).
- Receivables over six months up 1.40 crore to 2.10 crore with a rising allowance; statutory dues rising.
- Opening deficit CY (8.13 crore) = closing deficit PY (80,150,000 + 1,150,000 = 81,300,000).
- Gross legs used for stock (opening and closing in P&L, closing on balance sheet); the ITFL answer key notes the app handled a single net ledger, so watch this one.
