---
name: run-app
description: Start FinStruct locally with the synthetic company and walk through every screen.
---
1. `FINSTRUCT_DATA=$(mktemp -d) cargo run -p finstruct` starts on http://127.0.0.1:7118 with an empty data folder.
2. Create the two sign-ins, then choose "Open the sample company".
3. Walk C1, C2, M1, M2, N1, F1, F2, F3, F4, G1, G2. The four held ledgers on M1 need an answer before statements open.
4. Sign in as the reviewer to lock. The preparer's sign-in must be refused.
5. `node tests/e2e/run.mjs` does the same walk and writes a screenshot per stage to `output_run_<date>/`.
