# Architecture

```
screens (ui/)  ->  local server (crates/app)  ->  engine (crates/engine)
                     | guard, sign-in, lock          ^
                     | audit chain, SQLite           |
                     +-> agents (crates/agents) -----+
                     +-> linked Excel (crates/workbook)
                     +-> Tally, Zoho Books (crates/connect)
```

- **Engine.** Pure functions over `Books`: ledgers with confirmed codes, posted entries, cash flow reclassifications and facts. Returns statements with every line's key, note and both years in paise.
- **Agents.** The orchestrator is a supervisor with a fixed order: Intake, Security (holds names with formulas, instructions or hidden text), then the swarm in parallel (Memory: firm rules and past confirmations; Knowledge: Schedule III library and the group in the books; File reader; Name matcher), then the Evaluator, then the Guardrail, which can only hold. It stops at the person gate. After a person confirms every ledger and settles each wrong-side balance it runs Disclosure and the Verifier. Agents get data in and return proposals; they hold no session and no database handle. No outside framework or AI model is used, so the same books always give the same run.
- **Verifier.** Adds up the trial balance a second way, by balance side and statement only, and compares it with the engine. It also recalculates the linked workbook and compares every statement cell.
- **Server.** Listens on 127.0.0.1 only. Each write passes one guard: who is signed in, what the role may do, and whether the year is locked. Each write adds a row to the audit chain, where every row carries the fingerprint of the row before it.
- **Cash flow.** Each ledger has one class and line, from its head (`cashflow::flow_for`) or from a person (`Ledger::flow`). A changed class takes the amount out of one line and puts it in another, so the total cannot move. Non-cash items, tax and reserves have no class to choose. Part of an amount moves through a reclassification.
- **Connectors.** Tally is read over its XML port, on this computer or the office network only. Zoho Books is read with a read-only sign-in kept in Windows Credential Manager. Both give the same preview as a file, and a person accepts it. Zoho's own balance sheet and profit and loss are read for comparison only.
- **Workbook.** Written twice: once to be recalculated, then again with the results stored, so that a viewer that does not calculate still shows figures.

## Decisions
| Decision | Reason |
|---|---|
| Prototype 1 opens in the browser | The window (Tauri 2) wraps the same server later without a change to the screens |
| One database encrypted with SQLCipher (AES-256), key in Windows Credential Manager | The way VoucherFlow does it. The reviewer keeps a recovery key. Exported Excel files are not encrypted |
| Masters and rules are data files | A change in the law is a data change with a date and a source |

## Placeholders

A table that waits for client records (ageing, loan terms, leases, gratuity, risk, related parties) is a placeholder on N1. A person fills it, marks it not applicable with a reason, or adds one of their own (`custom.1` to `custom.20`). Blank ones stop signing by default. The office (S1, Checks) or the client (C1) can choose Warn only: the reviewer then gives a reason and the count goes into the audit trail. A table that does not agree with the books always stops signing; a difference of one unit in the last printed digit is shown and accepted as rounding.
