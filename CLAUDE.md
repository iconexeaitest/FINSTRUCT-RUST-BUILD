# FinStruct (Rust rebuild)

FinStruct turns a trial balance into financial statements for an Indian CA office: Schedule III for companies, and the LLP, proprietor, partnership, AOP and not-for-profit formats. This is a rebuild in Rust of the Python app kept under `reference-python/`. The Python app is reference only: never edit it, and keep it until the Rust results match.

## Rules that decide everything

1. The trial balance is the only source of figures. It must sum to zero in both years, or be out by no more than the office's limit (₹ 3 as it comes; the reviewer types any amount on S1, tab Tolerance). An accepted difference is shown and recorded, never put into a ledger. A figure changes only through a mapping, a posted entry or a new trial balance.
2. Never invent a fact. A fact that the trial balance cannot hold is asked for, and shown as missing until a person answers.
3. Agents read and propose. Only a signed-in person confirms a mapping, posts an entry, answers a fact, signs or locks. The server enforces this in `guard` in `crates/app/src/actions.rs`; no screen check replaces it.
4. The preparer cannot sign. The reviewer cannot draft an entry or map a ledger, but may change workings, notes and policies with a reason (`Need::Override` in `actions.rs`); the audit trail keeps the reason, the old and the new value. A locked year refuses every write. A file outside the limit is never accepted, so such a year can never be sent, signed or locked.
5. Money is a whole number of paise (`i64`). No floating point in the engine. Round only when showing.
6. Receipts and Payments is for AOPs and not-for-profit clients, from the cash book, never worked out from the trial balance. An Ind AS company always gets a cash flow statement. Any other client may leave it out, only with a reason a person gives (fact `cf.omit`).
7. The client decides the format (`own_format` in `crates/app/src/model.rs`), and for an Ind AS company the financial year does (`formats`): Division II to FY 2025-26, a choice for FY 2026-27, Ind AS 118 from FY 2027-28. Ind AS 118 pages are drafts and cannot be signed until the law check in `docs/IND_AS_118.md` is closed.
8. Statements are vertical: particulars, note, this year, last year. A screen shows one thing at a time, and detail goes to full view. One main panel at full width; details slide over it only when opened; a name is never cut; the command bar has the main button, one more, and the rest under More. Check 900, 1,100, 1,280 and 1,440 px. Every screen can be made larger, fitted or shown without the menu (`setZoom`, `S.whole` in `ui/app.js`); widths are container queries, and `innerWidth` is divided by `zoomed()`.
9. The installed program opens no port and no browser. Its window hands requests to the server code in memory (`crates/app/src/window.rs`). Never add a listener, a remote page or a Tauri command to it. An official text opens in the person's own browser, only from a link in the library or on a reference template. The port exists only in the development server.
10. A person chooses the data folder (`crates/app/src/place.rs`). A move copies, compares, then changes over; it never deletes the old file. When the folder is away, stop and ask; never make an empty database in its place. Version 4 stands beside version 3: version 3 data comes in only as a copy (`bring_copy`), and its files and its key are never written.
11. Every ledger has one cash flow class. It follows from the head and a person may change it. The cash flow must still tie to cash.
12. A note follows the layout that listed companies publish (`crates/engine/src/notes.rs`); the formats outside Ind AS follow the captions in `data/masters/FORMATS.json`. A cell the trial balance cannot fill is asked for. Never work a figure backwards to make a table tie. Take layouts from published annual reports, never their text.
13. Every adjustment can have a working (`crates/engine/src/workings.rs`, `data/masters/WORKINGS.json`). A working proposes an entry; the preparer drafts it and the reviewer posts it. Tax and deferred tax come last. One that is out of date stops signing. A type made by the office needs the reviewer's approval before its first use.
14. A new trial balance after posted entries asks, entry by entry, whether the client passed them. Openings are compared with last year's closing. Neither is ever decided by the program.
15. Ratios are always worked out and shown on F5. The client's answer to "Do you want to print ratios?" decides whether the files carry them.
16. Branches belong to one legal entity. What does not agree between two branches becomes a ledger that says so; it is never written off. A group is a client of its own beside the parent (`crates/engine/src/group.rs`, `crates/app/src/group.rs`, screen C4): it adds up the final closing of each entity's year, and every elimination is a drafted entry that the reviewer posts. The heads with `group_only` are never offered to an ordinary client. What C4 refuses is listed there; do not let it through without the calculation behind it.
17. Files go where a person chooses. The client's folder is offered: client, year, then Trial balance, Working papers, Financial statements or Reports (`crates/app/src/files.rs`). Every file leaves through `out::make`.
18. An outside AI model is off until the reviewer turns it on, per office and per client. It gets masked words only, and its vote has no score: it cannot change a head, a hold or a status.
19. The signing CA comes from S1, or from the answers of that client's year; the UDIN is per client year, entered on G2 by the reviewer, also after the lock (`udin` in `crates/reports/src/lib.rs`, `Books::signatures`). What is missing is printed blank, never invented. Files are named Company_FS_FY2025-26_V1 (`version` in `crates/app/src/out.rs`).
20. The template is the office's own Mapped_TB: headings in row 1, ledgers from row 2, the same columns in the same order, plus CFS classification (`crates/engine/src/wtb.rs`). W1 and every file of it show opening, transactions, closing in the books, adjustments and final closing. What a file did not hold is asked for; net movement is filled in only at a person's word, and says so (`fill_moves` in `crates/app/src/intake.rs`).

## Where things are

| Path | What it holds |
|---|---|
| `crates/engine` | Pure calculation: money, trial balance reading, statements, cash flow, notes, checks. No database, no network |
| `crates/agents` | Orchestrator, mapping swarm, guardrail, memory, knowledge, security, evaluator, disclosure, verifier, learner. Depends on the engine only |
| `crates/reports` | Auditor's report with CARO and controls annexures, Board's report, AGM notice: which apply, opinion signs, checks against the figures, Word files. No database |
| `crates/connect` | TallyPrime and Zoho Books, read only. Stand-in servers for tests |
| `crates/workbook` | Linked Excel writer and its recalculation check |
| `crates/app` | Routes, database, sign-in, guard, audit chain, data folder. Builds `finstruct`, the development server |
| `crates/desktop` | The program for users: `FinStruct.exe`, one Tauri 2 window around `crates/app` |
| `installer/` | NSIS script, the check that installs, opens and removes the program on Windows, and `publish.sh` for `installers/FinStruct-4.1/`, `licences.py` for `data/THIRD_PARTY.txt` |
| `ui/` | Screens: plain HTML, CSS and JavaScript, one file per screen |
| `data/` | Masters and rules as data. Each rule carries its source. `trial.json` is the test list of T1 and of the user guide |
| `docs/`, `plan/` | Architecture, setup, law notes, build plan and tracker |

## Commands

```
cargo test --workspace            # all tests, parity included
cargo run -p finstruct            # development: the screens in a browser on http://127.0.0.1:7118
cargo run -p finstruct-desktop    # the program's own window (Linux needs libwebkit2gtk-4.1-dev)
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo run -p finstruct-connect --example standin    # Tally on 9000, Zoho Books on 9100
node tests/e2e/walk.mjs http://127.0.0.1:7118/ output_run_<date>/screens   # empty data folder
node tests/e2e/formats.mjs http://127.0.0.1:7118/ <pictures>   # every format outside Ind AS, four widths
node tests/e2e/reports.mjs http://127.0.0.1:7118/ <pictures>   # the three reports, to signed Word files
node tests/e2e/library.mjs http://127.0.0.1:7118/ <pictures>   # search, quote, recall
node tests/e2e/v3.mjs http://127.0.0.1:7118/ <pictures>        # version 3, with the owner's own files
node tests/e2e/v4.mjs http://127.0.0.1:7118/ <pictures> [part]  # version 4, one function for each part
node tests/e2e/signin.mjs http://127.0.0.1:7118/ <pictures>    # practice office, first start, passwords
python3 docs/guide/build_guide.py <pictures of signin> <pictures of walk> <pictures of formats> <pictures of reports> <pictures of library> <pictures of v3> <pictures of v4>
node tests/e2e/samples.mjs http://127.0.0.1:7118/ <pictures>   # practice office: every sample, trial balance to balance sheet
node tests/e2e/protect.mjs http://127.0.0.1:7118/ <pictures>   # data protection, idle lock, keys, erasure
node tests/e2e/release.mjs http://127.0.0.1:7118/ <pictures>   # first steps, full set, About and support file
node tests/e2e/entities.mjs http://127.0.0.1:7118/ <folder> <case>   # ten kinds of client, trial balance to locked year
node tests/e2e/group.mjs http://127.0.0.1:7118/ <pictures> [1|2]   # a group, from four files to signed statements
node tests/e2e/learn.mjs http://127.0.0.1:7118/ <pictures>     # own due dates, lessons
node tests/e2e/release.mjs http://127.0.0.1:7118/ <pictures>   # first steps, full set, About
node tests/e2e/help.mjs http://127.0.0.1:7118/   # takes the pictures of the help again; build afterwards
python3 plan/build_plan.py        # rebuild plan/index.html from plan/progress.json
```

## Scope: version 4.1, on top of version 4

Version 4.1 adds: consolidated statements for Divisions I and II with AOC-1 and segments (C4), own due dates and the agent that looks for changed ones (`duedates.rs`; off until the reviewer turns it on, Government sites only, sends nothing about a client), learning agents (`crates/agents/src/lessons.rs`, `learn.rs`, tab "What it has learnt" on G1), data protection (`docs/SECURITY.md`), first steps, the full set of files, About. A lesson is offered by a person's decision, tried on past years, approved by the reviewer, marked down after a miss and paused after two in ten uses; it proposes and never decides. A year signed in 4.0 prints as it was signed (`Books::new_layout`). `[publish 4.1]` in a head commit puts the installer and the zip with guide and test report into `installers/FinStruct-4.1/`.


Version 4 adds: own report formats, reference templates and look (R2 to R4, tab Format), due dates (R1, tab Dates; data in `data/masters/DATES.json`), help menu and assistant (H2), preparation run (`prepare.rs`), changes by the reviewer with a reason, size and full view on every screen, installation beside version 3. A push whose head commit says `[publish 4.1]` puts the tested installer and the zip into `installers/FinStruct-4.1/`; `installers/FinStruct-4.0/` stays. The support file and the About page are in `crates/app/src/about.rs`; the maker's details in `data/masters/MAKER.json` stay blank until the owner gives them. ICAI text never enters the repository: a reference file is the office's own copy.

Version 3 adds: any layout of trial balance with columns matched by a person (C2), the sixteen-column working trial balance (W1), workings and own types (W2), seven adjustment cases (M2), policies (N2), ratios (F5), branches (C3), roll-over (C1), files as Excel, Word and PDF (O1). Next: physical verification sheets for the asset register.

Prototype 2, in this order: formats outside Ind AS (built), own window with installer and data folder (built), auditor's report, Board's report and AGM notice (built), reference library with citations beside notes (built), open points on F3 and F4 (built). Help menu and the chart of clients by category come last, after the full build.

A report takes every figure and note number from the statements. An unanswered question decides nothing and is marked in the draft. The program only points to signs for a modified opinion; the reviewer confirms the opinion, and it holds only for the figures it was given on. A report is signed only on a locked year, with no open answer and no unexplained difference. Unlocking takes the signatures back. An answer is tested against the books, the notes and the other answers in `decide::conflicts`; when a clause can be false for a client, add a test there, not only a better sample. One matter told in a statement and in a note with two amounts asks for a reason (`apart_in_notes` in `crates/engine/src/facts.rs`). A policy never says "as stated in the note": the client's method is asked for in square brackets. Questions, wording and limits are in `data/masters/REPORTS.json`, in our own words, each with its source.

A conflict closes in one of three ways (`Conflict::rule`). A warning takes a reason, kept on file. When two papers of one year contradict each other (`both.*`), an answer is changed or an explanation of at least 40 characters is printed: in the Board's report, or in the notes of the notice. What the law or plain logic does not allow (`must.*`) closes only with another answer. Nothing is signed while one is open. The Board's report builds the annual report on CSR from the answers and waits for Form MR-3 to be named; the office attaches the secretarial auditor's paper itself.

A report can carry the office's own wording (`crates/reports/src/format.rs`, `crates/app/src/formats.rs`, tab Format on R2 to R4), read from a Word file or from last year. It changes words only: names, dates, amounts, the opinion, the order and the signatures come from the program. A paragraph is used only while the program's paragraph behind it says the same; one that only the format has is asked about every year. The preparer decides, the reviewer approves each version, and an approved version never changes. Without a format the text is that of version 3, letter for letter (`tests/data/reports/v3_prints.json`; never take these prints again).

A library entry (`data/masters/STUDY.json`) is a summary in our own words with a link to an official site; ids are permanent and a changed entry gets a new version. A quote keeps the entry as it was. Between clients the memory agent shares only the kind of disclosure and the entry id (`crates/app/src/study.rs`).

## Working here

- Read `docs/ARCHITECTURE.md` before changing a crate boundary and `plan/progress.json` before starting a stage.
- Every change to a figure needs a test against an answer key. See the `parity-check` skill.
- A bug fix starts with a test that fails.
- Update `plan/progress.json` when a step is finished, with the evidence, then rebuild the plan page.
- The practice office (`crates/app/src/people.rs`) has printed sign-ins and starts with seven sample clients (`crates/app/src/samples.rs`), their trial balances saved at once. Test what a user finds on opening it, not only what a script can reach. A new action that uses a key, a connector or an outside service goes on its `refused_in_practice` list.
- A new table with a client or a year column goes on `TABLES` in `crates/app/src/erase.rs`, so that erasing a client takes it too. Controls and their limits are in `docs/SECURITY.md`.
- A connector secret never enters the repository, the database, a log or the audit trail.
- Test an import with the owner's own files in `tests/files/users`, unedited, before any handover.
- Push to a prototype branch, never to `main`. A push builds and tests the installer on Windows.
- F4 is only for Ind AS companies; other formats show movements in their notes.
- After changing a screen or `data/trial.json`, walk the screens and rebuild the guide.
- Test data is synthetic or published. Never commit client data, databases, keys or passwords.
- Indian formats: 1,23,456.00 grouping, brackets for negatives, dd-mm-yyyy dates, British spelling.
- Screen text is plain and short. Refer to screens by their code (C1, M1, F2).
