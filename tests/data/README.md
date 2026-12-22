# Test data

| File | What it is |
|---|---|
| `meridian.csv` | Meridian Home Appliances Limited. Synthetic, every name and figure invented. Answer key: `reference-python/live-test/synthetic/DIV2/answer_key.md` |
| `indian_terrain_fy26.csv` | Indian Terrain Fashions Limited, standalone, FY 2025-26. Built from its published 17th Annual Report. Answer key: `reference-python/live-test/indian-terrain-fy26/answer_key.md` |
| `birlanu_fy26.csv` | BirlaNu Limited, standalone, FY 2025-26, 202 ledgers. Built from its published annual report. Used for last year's opening equity, tax on two items of other comprehensive income, and the note tables |

Published rounding: last year's current liabilities add to 212.87 crore against a printed 212.86, so the trial balance carries a ledger of ₹1,00,000 named "Rounding difference". Last year's expenses, profit, equity and liabilities may therefore differ from print by 0.01 crore.

`tests/files/` holds the three files that go out with the program. They carry Meridian's figures without codes: one tallies, one is out by ₹ 2, one by ₹ 73,70,000. `data/trial.json` is the test list of the T1 screen and of the user guide; after changing it or a screen, walk the screens and run `docs/guide/build_guide.py`.
