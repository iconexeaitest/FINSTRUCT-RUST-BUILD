# Architecture

```
window (crates/desktop)
  screens (ui/)  ->  server code (crates/app)  ->  engine (crates/engine)
                     | guard, sign-in, lock          ^
                     | audit chain, SQLite           |
                     +-> agents (crates/agents) -----+
                     +-> linked Excel (crates/workbook)
                     +-> reports in Word (crates/reports)
                     +-> Tally, Zoho Books (crates/connect)
```

- **Engine.** Pure functions over `Books`: ledgers with confirmed codes, posted entries, cash flow reclassifications and facts. Returns statements with every line's key, note and both years in paise.
- **Agents.** The orchestrator is a supervisor with a fixed order: Intake, Security (holds names with formulas, instructions or hidden text), then the swarm in parallel (Memory: firm rules and past confirmations; Knowledge: Schedule III library and the group in the books; File reader; Name matcher), then the Evaluator, then the Guardrail, which can only hold. It stops at the person gate. After a person confirms every ledger and settles each wrong-side balance it runs Disclosure and the Verifier. Agents get data in and return proposals; they hold no session and no database handle. No outside framework or AI model is used, so the same books always give the same run.
- **Verifier.** Adds up the trial balance a second way, by balance side and statement only, and compares it with the engine. It also recalculates the linked workbook and compares every statement cell.
- **Window.** The installed program is one Tauri 2 window. The page asks for `finstruct://localhost/...`; the web view hands the request to the program in memory, and `Door` (`crates/app/src/window.rs`) passes it to the same routes. No port is open, so a browser, a website or another computer has nothing to connect to. The sign-in stays in `Door` and never reaches the page. The window can show no other address, has no Tauri commands, and removes the settings through which another program could open the web view for debugging. A program that already runs as the same Windows user can still read what that user can: that is the limit of any desktop program, and the reason the file on the disk is encrypted.
- **Server code.** Only the development server listens, on 127.0.0.1. Each write passes one guard: who is signed in, what the role may do, and whether the year is locked. Each write adds a row to the audit chain, where every row carries the fingerprint of the row before it.
- **Sign-ins.** Each office has one preparer and one reviewer; passwords are kept as Argon2 hashes. The practice office is a second database, `practice office/finstruct.db` in the usual folder, with sign-ins that are printed on the screen. It has no keys, no connectors and no move of its folder, and a change between the offices signs everybody out. The recovery key, which only the reviewer can show, also sets a new password at the sign-in screen; that is written to the audit trail. The key is the same for every database of one Windows user, so whoever has it can enter each of them.
- **Cash flow.** Each ledger has one class and line, from its head (`cashflow::flow_for`) or from a person (`Ledger::flow`). A changed class takes the amount out of one line and puts it in another, so the total cannot move. Non-cash items, tax and reserves have no class to choose. Part of an amount moves through a reclassification.
- **Connectors.** Tally is read over its XML port, on this computer or the office network only. Zoho Books is read with a read-only sign-in kept in Windows Credential Manager. Both give the same preview as a file, and a person accepts it. Zoho's own balance sheet and profit and loss are read for comparison only.
- **Workbook.** Written twice: once to be recalculated, then again with the results stored, so that a viewer that does not calculate still shows figures.

- **Reports.** `crates/reports` takes the books, the statements and the answers, and returns the questions, which reports apply, signs for a modified opinion, differences from the figures and the document. The same document is shown on screen and written to Word. The server code keeps the answers with their person, time and source (`answers`), offers figures and earlier answers without taking them, and keeps each signed document as it was signed (`signed`). The opinion carries the fingerprint of the books, so a changed figure asks for it again. Which reports apply is compared with the Python app on 400 random clients.

- **Import.** `tb::look` reads any sheet, finds the heading row and suggests what each column holds. A person corrects it (C2). The choice is kept per client with the headings, and is used again only when they are the same. `intake.rs` accepts the figures, compares openings with last year and rolls a year over.
- **Workings.** A page is data: what is asked, tables, figures with formulas, and the lines of an entry. `calc.rs` works in whole numbers with nine places, with limits on length and size. `work.rs` keeps the pages, drafts entries and says whether the books still agree.
- **Layout of version 4.1.** `more.rs` adds notes and questions that version 4.0 did not have. `Year::marks` puts the facts `layout` and `entity` on the books of every year, but not on one that was signed in version 4.0 (its `kept` has no layout): that year prints as it was signed until it is unlocked. `more::apart` compares notes with statements and asks for a reason (`why.*`) where they differ.
- **Files.** `out::make` is the one way out. Statements, workings and lists are one `Doc`, written by `word.rs` and `pdf.rs` (Arimo, embedded). The window opens the system's Save As in the client's folder.

- **Library.** The entries are data in the program. A quote (`quotes`) keeps a copy of the entry, the note, the person and a remark. `study::view` gives the quotes, the entries that fit each note by its caption, and what was quoted before for the same kind of note. The official text opens by entry and link number, so the page cannot name an address.

- **Formats and templates.** `reports/format.rs` compares the paragraphs of a Word file with the program's own and keeps words only. `look.rs` sets letters, letterhead and order. `templates.rs` reads the traits of a reference file, compares them with the client and suggests; the file stays in the office's database.
- **Assistant.** `assist.rs` finds the best entry in the help (`data/help/HELP.json`), the library and the open year, on this computer and without a model. It answers with a source or says that it does not know. It can change nothing.
- **Preparation run.** `prepare.rs` calls the agents in a fixed order after an import and lists what each one found and who has to act.
- **Change by the reviewer.** `act` keeps the work before and after such a change and writes both into the audit row with the reason. The year stays with the reviewer.

## Decisions
| Decision | Reason |
|---|---|
| Prototype 1 opened in the browser; from prototype 2 the program has its own window | The office asked for it for security. The screens and routes did not change |
| The data folder is chosen by a person, and remembered in `data-folder.txt` in the usual folder | As in VoucherFlow. The usual folder is always there, also when the chosen drive is not |
| The database is held by one program at a time, with no side files | The folder may be on a network drive, where SQLite's shared log is not safe |
| One database encrypted with SQLCipher (AES-256), key in Windows Credential Manager | The way VoucherFlow does it. The reviewer keeps a recovery key. Exported Excel files are not encrypted |
| Masters and rules are data files | A change in the law is a data change with a date and a source |

## Placeholders

A table that waits for client records (ageing, loan terms, leases, gratuity, risk, related parties) is a placeholder on N1. A person fills it, marks it not applicable with a reason, or adds one of their own (`custom.1` to `custom.20`). Blank ones stop signing by default. The office (S1, Checks) or the client (C1) can choose Warn only: the reviewer then gives a reason and the count goes into the audit trail. A table that does not agree with the books always stops signing; a difference of one unit in the last printed digit is shown and accepted as rounding.
