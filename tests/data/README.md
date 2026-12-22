# Test data

| File | What it is |
|---|---|
| `meridian.csv` | Meridian Home Appliances Limited. Synthetic, every name and figure invented. Answer key: `reference-python/live-test/synthetic/DIV2/answer_key.md` |
| `indian_terrain_fy26.csv` | Indian Terrain Fashions Limited, standalone, FY 2025-26. Built from its published 17th Annual Report. Answer key: `reference-python/live-test/indian-terrain-fy26/answer_key.md` |
| `birlanu_fy26.csv` | BirlaNu Limited, standalone, FY 2025-26, 202 ledgers. Built from its published annual report. Used for last year's opening equity, tax on two items of other comprehensive income, and the note tables |

Published rounding: last year's current liabilities add to 212.87 crore against a printed 212.86, so the trial balance carries a ledger of ₹1,00,000 named "Rounding difference". Last year's expenses, profit, equity and liabilities may therefore differ from print by 0.01 crore.

`formats/` holds the formats outside Ind AS. `*_two_years.csv` are our own invented books that tally in both years, with the head each ledger should get. `*_one_year.csv` are the synthetic trial balances the office gave; they tally. The two LLP workbooks do not tally, by ₹ 73,70,000 and ₹ 1,68,00,000, on purpose: they prove that such a file is never approved or locked.

`tests/files/` holds the files that go out with the program. Files 1 to 3 carry Meridian's figures without codes: one tallies, one is out by ₹ 2, one by ₹ 73,70,000. Files 4 to 9 are the two-year books of `formats/`. `data/trial.json` is the test list of the T1 screen and of the user guide; after changing it or a screen, walk the screens and run `docs/guide/build_guide.py`.
