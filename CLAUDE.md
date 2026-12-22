# FinStruct (Rust rebuild)

FinStruct turns a trial balance into Schedule III financial statements for an Indian CA office. This is a rebuild in Rust of the Python app kept under `reference-python/`. The Python app is reference only: never edit it, and keep it until the Rust results match.

## Rules that decide everything

1. The trial balance is the only source of figures. It must sum to zero in both years, or be out by no more than the office's limit (nil to ₹ 3, set on S1). An accepted difference is shown and recorded, never put into a ledger. A figure changes only through a mapping, a posted entry or a new trial balance.
2. Never invent a fact. A fact that the trial balance cannot hold is asked for, and shown as missing until a person answers.
3. Agents read and propose. Only a signed-in person confirms a mapping, posts an entry, answers a fact, signs or locks. The server enforces this in `guard` in `crates/app/src/actions.rs`; no screen check replaces it.
4. The preparer cannot sign and the reviewer cannot edit. A locked year refuses every write.
5. Money is a whole number of paise (`i64`). No floating point in the engine. Round only when showing.
6. Receipts and Payments is for non-company entities only. A company gets a cash flow statement as its client master says.
7. The financial year decides the format (`formats` in `crates/app/src/model.rs`): Division II to FY 2025-26, a choice for FY 2026-27, Ind AS 118 from FY 2027-28. Ind AS 118 pages are drafts and cannot be signed until the law check in `docs/IND_AS_118.md` is closed.
8. Statements are vertical: particulars, note, this year, last year. A screen shows one thing at a time, and detail goes to full view. One main panel at full width; details slide over it only when opened; a name is never cut; the command bar has the main button, one more, and the rest under More. Check 900, 1,100, 1,280 and 1,440 px.
9. Every ledger has one cash flow class. It follows from the head and a person may change it. The cash flow must still tie to cash.
10. A note follows the layout that listed companies publish (`crates/engine/src/notes.rs`). A cell the trial balance cannot fill is asked for. Never work a figure backwards to make a table tie. Take layouts from published annual reports, never their text.
11. An outside AI model is off until the reviewer turns it on, per office and per client. It gets masked words only, and its vote has no score: it cannot change a head, a hold or a status.

## Where things are

| Path | What it holds |
|---|---|
| `crates/engine` | Pure calculation: money, trial balance reading, statements, cash flow, notes, checks. No database, no network |
| `crates/agents` | Orchestrator, mapping swarm, guardrail, memory, knowledge, security, evaluator, disclosure, verifier, learner. Depends on the engine only |
| `crates/connect` | TallyPrime and Zoho Books, read only. Stand-in servers for tests |
| `crates/workbook` | Linked Excel writer and its recalculation check |
| `crates/app` | Local server, database, sign-in, guard, audit chain. Builds the `finstruct` program |
| `ui/` | Screens: plain HTML, CSS and JavaScript, one file per screen |
| `data/` | Masters and rules as data. Each rule carries its source |
| `docs/`, `plan/` | Architecture, setup, law notes, build plan and tracker |

## Commands

```
cargo test --workspace            # all tests, parity included
cargo run -p finstruct            # start on http://127.0.0.1:7118
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo run -p finstruct-connect --example standin    # Tally on 9000, Zoho Books on 9100
node tests/e2e/walk.mjs http://127.0.0.1:7118/ output_run_<date>/screens   # empty data folder
python3 plan/build_plan.py        # rebuild plan/index.html from plan/progress.json
```

## Working here

- Read `docs/ARCHITECTURE.md` before changing a crate boundary and `plan/progress.json` before starting a stage.
- Every change to a figure needs a test against an answer key. See the `parity-check` skill.
- A bug fix starts with a test that fails.
- Update `plan/progress.json` when a step is finished, with the evidence, then rebuild the plan page.
- A connector secret never enters the repository, the database, a log or the audit trail.
- Test data is synthetic or published. Never commit client data, databases, keys or passwords.
- Indian formats: 1,23,456.00 grouping, brackets for negatives, dd-mm-yyyy dates, British spelling.
- Screen text is plain and short. Refer to screens by their code (C1, M1, F2).
