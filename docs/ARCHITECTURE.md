# Architecture

```
screens (ui/)  ->  local server (crates/app)  ->  engine (crates/engine)
                     | guard, sign-in, lock          ^
                     | audit chain, SQLite           |
                     +-> agents (crates/agents) -----+
                     +-> linked Excel (crates/workbook)
```

- **Engine.** Pure functions over `Books`: ledgers with confirmed codes, posted entries, cash flow reclassifications and facts. Returns statements with every line's key, note and both years in paise.
- **Agents.** The orchestrator runs Intake, then the voters in parallel, then the evaluator, and stops at the person gate. After a person confirms every ledger and settles each wrong-side balance it runs Disclosure and the Verifier. Agents get data in and return proposals; they hold no session and no database handle.
- **Verifier.** Adds up the trial balance a second way, by balance side and statement only, and compares it with the engine. It also recalculates the linked workbook and compares every statement cell.
- **Server.** Listens on 127.0.0.1 only. Each write passes one guard: who is signed in, what the role may do, and whether the year is locked. Each write adds a row to the audit chain, where every row carries the fingerprint of the row before it.
- **Workbook.** Written twice: once to be recalculated, then again with the results stored, so that a viewer that does not calculate still shows figures.

## Decisions
| Decision | Reason |
|---|---|
| Prototype 1 opens in the browser | The window (Tauri 2) wraps the same server later without a change to the screens |
| Database is not yet encrypted | Prototype 1 is for synthetic data. Encryption per client file comes before any client data |
| Masters and rules are data files | A change in the law is a data change with a date and a source |
