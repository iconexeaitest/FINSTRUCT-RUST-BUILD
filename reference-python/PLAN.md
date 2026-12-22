# FinStruct 2 — Build Specification

Status: revised after user decisions · 12-11-2026
This file is what builder agents read. The visual version is `plan/index.html`; live progress is `plan/progress.js`.

Sources read:
- `existing/` — FinStruct 1.0.0 MVP (Python + Tkinter).
- `../../tax/GSTR 9 tool/ARW_v7.0.zip` — ARW v7: desktop shell, bridge, tool harness, agent graph, guardrails.
- `ref files/` — the office's Google Apps Script FS builders: `FS_Tool_GApps_v2.zip` (company, Schedule III), `NCE PROP PSP FS GAS.zip` (proprietorship, partnership), `NCE AOP NPO FS GAS.zip` (AOP, NPO), `ICAI_LLPFS_TEMPLATE_V2.xlsx` (LLP master and mapped TB), `BIG LLP_SAMPLE_TB.xlsx`, `SMALL LLP_SAMPLE_TB.xlsx`.

Statutory references here are from memory. Stage S1 verifies each against the current text before any format or template is frozen.

## Goal

A local Windows desktop app. The user points it at a trial balance file or folder; the app acts as the office's finance professional and, with the user confirming the mapping and approving each stage, produces: Balance Sheet, Statement of Profit and Loss (or Income and Expenditure), Cash Flow Statement where applicable, Statement of Changes in Equity for Ind AS companies, Notes, Independent Auditor's Report, Board's Report and AGM Notice.

## Decisions (settled by the user, 12-11-2026)

| # | Decision |
|---|---|
| 1 | Language model is the user's choice in Settings: Off, Claude API, or a local model. Default Off. The app must be fully usable when Off. |
| 2 | Companies under both Schedule III Division I (AS) and Division II (Ind AS). The user picks the division when creating the company profile. |
| 3 | Answer keys: the office supplies anonymised signed packs once the full tool is ready. Until then, a listed company's published annual report is turned into a trial balance, run through the app, and the output compared with the published statements. |
| 4 | The office is preparer for some clients and auditor for others, and for some both. Each engagement records "our role": compilation only, audit only, or audit with drafting support. |

## Two rules that decide everything else

1. Numbers are computed by code, never by a language model. Every figure on a statement traces to TB ledgers plus approved adjustments.
2. Agents read and propose; people approve. The agent role may call only read and propose tools. It cannot confirm a mapping, post an entry, choose an audit opinion, lock or sign off.

## Architecture

| Layer | Decision | Taken from |
|---|---|---|
| Window | pywebview on Edge WebView2, engine in process, no network port, one instance per data folder | ARW `desktop.py`, `backend/desktop_bridge.py` |
| Browser mode | 127.0.0.1 fallback; also the route for automated screen tests | ARW `launch.py` |
| Engine | Python 3.12, FastAPI, SQLite | ARW |
| Screens | Plain HTML/CSS/JS. Top bar: client and FY switcher, step, display controls. Side navigation by step. Grid in the main area. Status bar. Agent panel on the right | ARW `frontend/` |
| Harness | Every operation a registered tool: read / propose / write / approve / admin. Roles: maker, checker, admin, agent. Hash-chained audit | ARW `backend/harness.py` |
| Agent runner | Graph of plain functions: compute → test → ask → cite. Facts with evidence, findings with law references, precedents | ARW `backend/agents/graph.py` |
| Masters and formats | Company Div I, LLP, PROP, PART, AOP, NPO masters and statement layouts | `ref files/` Apps Script tools, FinStruct `core/master_db.py` |
| TB import | CSV, Excel, Tally XML; the office layout (name, opening, Dr, Cr, closing, adj Dr, adj Cr, final closing; credits in brackets; group heading rows) | FinStruct `core/tb_importer.py`, `ref files/*SAMPLE_TB.xlsx` |
| Rewritten | Depreciation, cash flow, validation, model layer, encryption handling | new |
| Dropped | Tkinter GUI, sentence-transformers, the unused layouts in FinStruct `fs_engine.py` | — |

Side navigation: Clients · Intake · Mapping · Adjustments · Fixed assets · Statements · Notes · Reports · Review · Finish · Law library · Settings.

## Agents: job start and job end

An agent's job ends at its proposals. A stage of the engagement closes only when the user acts.

| # | Agent | Job starts when | Agent does | Job ends when | Then the user |
|---|---|---|---|---|---|
| 0 | Autopilot | The user points to a folder or uploads files and presses Run | Runs agents 1–9 in order, resuming after each answer | A complete draft pack exists, or the first gate that needs a person is reached and the question queue is shown | Answers the queue, presses Resume |
| 1 | Intake | Files arrive for an engagement | Classifies each file (TB, prior-year FS, asset register, ageing, other), detects layout, FY and sign convention, loads the TB | Every file is stored with its hash and class; TB total equals the source and debits equal credits; entity type and FY are proposed. Otherwise ends "blocked" naming the file and reason | Confirms entity type and FY |
| 2 | Mapping | A TB is loaded or re-imported | Proposes a code per ledger: this client's last year → office-learned → exact → fuzzy → language model | Every ledger carries a proposal with its source and confidence | Confirms or changes each mapping; none may stay unconfirmed |
| 3 | Applicability | The profile is saved, or the mapped TB changes | Decides framework (Div I, Div II, non-corporate format and size level), which statements and reports apply, which reliefs | The applicability sheet is issued and every deciding fact has an answer with evidence | Answers missing facts (paid-up capital, turnover, borrowings, holding or subsidiary, listed) |
| 4 | Closing | Mapping is fully confirmed and the asset register is loaded | Proposes depreciation, current tax, deferred tax, current / non-current split, regrouping, profit transfer | Each proposed entry is listed with its working | Posts or rejects each; then freezes the adjusted TB |
| 5 | Statements | The adjusted TB is frozen | Builds the face statements and notes, runs the tie-outs | All tie-outs pass and the draft is issued; or ends "blocked" with one finding per failed tie-out | Reviews; maker marks statements approved |
| 6 | Disclosure | A draft set of statements exists | Walks the disclosure checklist; asks one question at a time for facts the TB cannot hold | Every checklist item is disclosed, not applicable with a reason, or open | Answers, or accepts open items onto the cover sheet |
| 7 | Audit report | Statements are approved and our role includes audit | Assembles the draft: format, CARO clauses, Rule 11 matters, annexures, from facts and findings | The draft holds every required paragraph with its facts filled | Signing auditor selects the opinion, basis, emphasis of matter, KAM, date, place, UDIN |
| 8 | Secretarial | The entity is a company and statements are approved | Drafts Board's Report and AGM Notice with explanatory statement; checks the date chain and clear days | Both drafts exist and the date chain is valid, or a finding names the break | Fills directors, meetings, dividend, resolutions, dates |
| 9 | Review | Any document changes, and always before sign-off | Cross-checks the pack: figures in reports equal the FS, names / CIN / dates agree, CY vs PY variances above threshold are explained, opening equals last year's approved closing | No finding is open | Accepts, rejects or resolves each finding; checker signs off and locks |

Self-learning (offered, never applied silently):
- Mappings: kept per client; promoted to the office list after the same mapping is confirmed for several clients.
- Precedents: how the office settled a kind of finding is offered next time, for any client.
- Facts: answers with evidence carry to next year; asked again only if marked yearly.
- Wording: a rewritten note or paragraph can be saved as the office template for that entity type.
- Measurement: each run records proposals accepted and changed, per source.

Language model layer (Settings: Off / Claude API / Local):
- Tasks: mapping what rules cannot resolve, reading a prior-year FS PDF, drafting narrative, a chat panel over read and propose tools.
- Claude: Haiku 5.5 for mapping and extraction, Opus 5.5 for drafting and chat. Local: an Ollama-compatible endpoint. The builder loads the `claude-api` skill before writing this layer.
- Checks: returned codes must exist in the master; every number, section and date in drafted text must be in the source data, otherwise the template text is used.
- Masking when a remote model is on: party names, PAN, CIN, addresses removed; ledger names and amounts are sent. Each call is in the audit log.

## Entity coverage

| Entity | Face statements | CFS | Auditor's report | Board's Report | AGM Notice | Format authority |
|---|---|---|---|---|---|---|
| Company, Division I (AS) | BS, SPL | Yes, except OPC, small, dormant | SA 700 series, s. 143(3), CARO 2020 where applicable, Rule 11 | s. 134; abridged for small / OPC | ss. 96, 101, 102; not OPC | Schedule III Div I |
| Company, Division II (Ind AS) | BS, SPL with OCI, SOCE | Yes (Ind AS 7) | As above; KAM for listed | s. 134 | As above | Schedule III Div II |
| Section 8 company | BS, I&E | As per its division | As above; CARO not applicable | Yes | Yes | Schedule III |
| LLP | BS, SPL, partners' accounts | Per ICAI format and size | SA 700 series, where audited | No | No | ICAI Guidance Note, LLPs |
| Partnership, proprietorship, AOP / BOI | BS, SPL or I&E, capital accounts | Per ICAI size level | SA 700 series, where audited | No | No | ICAI Guidance Note, non-corporate entities |
| Trust / NPO | BS, I&E, Receipts and Payments | Per ICAI size level | SA 700 series | No | No | ICAI Technical Guide, NPOs |

Findings from S1 (see `plan/evidence/S1-rules-report.md`) that the build must follow:
- Size classification is three separate schemes, not one: non-corporate entities other than LLPs use ICAI's two categories, Large and MSME (cash flow mandatory only for Large); LLPs still use Levels I–IV under the LLP Guidance Note; NPOs follow the ICAI Technical Guide. Hold them as separate rule sets.
- Small company limits are read from `rules.json` (reported as Rs. 10 crore paid-up capital and Rs. 100 crore turnover from 1 December 2025; primary gazette text still to be read).
- Income-tax depreciation is cited u/s 32 of the 1961 Act for FY 2025-26 and u/s 33 of the Income-tax Act 2025 from FY 2026-27. The citation is picked by FY.
- Schedule II splits computers: servers and networks 6 years, end-user devices 3 years. The asset master carries both.

Thresholds (small company, CARO, IFC reporting, Ind AS net worth, size levels) live in `backend/schemas/rules.json`, each with source and "checked on" date. None in code.

"Our role" gating: audit-report screens open only when the role includes audit. Where the office both drafts and audits a company, the app shows the s. 144 note, keeps management's responsibility paragraph, and requires the board approval date before the report date. It warns; it does not block.

## Tie-outs that block export

- Total assets = total equity and liabilities, CY and PY.
- Profit per SPL = movement in reserves before appropriations. Div II: SOCE closing = BS equity; OCI per SPL = OCI movement in SOCE.
- Net cash movement per CFS = change in cash and cash equivalents per BS.
- Every note total = its face line. PPE note = register = BS.
- PY column = last year's approved CY where last year is in the app; differences listed as regroupings with a reason.
- Sum of mapped ledgers = TB total; no unmapped or unconfirmed ledger.

A failed check is a finding on the Review screen, never a row inside a statement.

## Stages

Every stage passes five gates in order. The builder updates `plan/progress.js` at each gate.

| Gate | What happens | Evidence |
|---|---|---|
| Design | Builder writes `plan/design/S<n>.md` (one page: files, schema, tool names, tests to be written) | The file |
| Build | Code written to the design | Files listed in the design exist |
| Test | Stage check and full `pytest` run | Test output saved to `plan/evidence/S<n>-test.txt` |
| Debug | Failures fixed; each defect and fix logged in `plan/evidence/S<n>-defects.md` | Green re-run |
| Confirm | `reviewer-agent` pass, then the user confirms | Reviewer findings closed; user's yes |

| Stage | Scope | Stage check (must pass) | Builder |
|---|---|---|---|
| S0 Foundation | Shell, bridge, harness, db, vault, auth, audit, grid, installer from ARW; strip GST; schema: client, engagement (entity, division, FY, our role), raw_file, tb_line, mapping, adjustment, ppe_asset, fs_line, note, document, fact, finding, precedent, agent_run, edit_log, audit, rules | Opens in window and browser mode; bridge and security tests pass; audit chain verifies | code-agent · sonnet |
| S1 Rules and formats | Verify every statutory reference and threshold; write `rules.json`, law seed, and one mapping master per format (Div I, Div II, LLP, PROP, PART, AOP, NPO) from `ref files/` and FinStruct `master_db.py` | Each rule has an official source and date; each master loads and has unique codes; user signs the list | research-agent · sonnet, then tax-ca-agent · opus |
| S2 Intake and mapping | Folder intake, file classing, importers incl. the office TB layout, mapping wizard, mapping engine (rules + learned), Mapping screen | `ref files/` LLP sample TBs import with zero difference; synthetic TBs for every entity type import clean; unconfirmed ledger blocks the next step | code-agent · sonnet |
| S3 Statements, Div I and non-corporate | Renderer from master metadata: BS, SPL, I&E, R&P, partners' and proprietor's capital; rounding; PY column | Golden files per entity type; BS balances on every synthetic case; LLP output agrees with `ICAI_LLPFS_TEMPLATE_V2.xlsx` layout | code-agent · opus |
| S4 Fixed assets, closing, cash flow | Schedule II depreciation (useful life, residual value, pro-rata, cap), Income-tax block method with 180-day rule, closing entries, AS 3 cash flow | Worked depreciation cases reproduce to the rupee; CFS reconciles to cash, CY and PY, on every case | code-agent · opus |
| S5 Notes and disclosures | Notes engine, policies, ageing, share capital reconciliation, borrowings, deferred tax, ratios, disclosure checklist per entity | Every note ties to its face line; checklist complete per entity type | code-agent · opus |
| S6 Division II (Ind AS) | Div II master and layouts, OCI, SOCE, Ind AS 7 cash flow, Ind AS note set | Published annual report test: a listed company's standalone statements → derived TB → app output equals the published BS, SPL, SOCE and CFS line by line (differences listed and explained) | code-agent · opus |
| S7 Reports | Applicability engine; Auditor's Report (unmodified, modified, CARO and IFC annexures, Rule 11), Board's Report (full, abridged), AGM Notice; "our role" gating | Matrix test per entity, division and size; date-chain and clear-days tests; role gating test | code-agent · sonnet, tax-ca-agent · opus review |
| S8 Agents and Autopilot | Graphs 0–9 with the start and end conditions above; facts, findings, precedents; agent panel; Review screen | From a synthetic folder to a full draft pack; each planted error raises its finding; precedent offered on second occurrence; audit log shows no write or approve by the agent role | code-agent · opus |
| S9 Model layer | Provider setting (Off / Claude / Local), masking, grounding checks, chat panel | All tests pass with model Off; with a model on, mapping eval is not worse and no ungrounded figure survives | code-agent · opus |
| S10 Finish | Excel, Word, PDF exports; user edit log; maker / checker sign-off and lock; rollover; client file; backup; installer | Exported figures equal on-screen figures for every statement; rolled year opens with PY = prior CY | code-agent · sonnet |
| S11 Acceptance | End-to-end in browser mode: one case per entity family and the S6 listed-company case; office packs when supplied | browser-agent report with screenshots, no console errors; user accepts | browser-agent · opus |

## Builder brief (used for every stage)

The stage row above supplies TASK, the stage check and the model. The rest is constant:

```
ROLE: Senior Python engineer building an accounting desktop app for an Indian CA office.
CONTEXT: Read D:\Claude projects\projects\finance\FinStruct (FS Builder)\PLAN.md in full first.
  App root: D:\Claude projects\projects\finance\FinStruct (FS Builder)\app\
  ARW source to copy from: D:\Claude projects\projects\tax\GSTR 9 tool\ARW_v7.0.zip
  Old tool: ...\FinStruct (FS Builder)\existing\   Office references: ...\FinStruct (FS Builder)\ref files\
  Earlier stages' designs: ...\FinStruct (FS Builder)\plan\design\
TASK: Deliver stage S<n> "<name>": <scope from the stage table>.
INPUTS: the paths above; plan/design/S<n-1>.md for what already exists.
CONSTRAINTS: Work only inside app\ and plan\. Do not modify existing\, ref files\ or anything outside the FinStruct folder.
  The two rules in PLAN.md hold in all code. No threshold or statutory figure in code: read rules.json.
  Pin dependency versions. Synthetic data only; mark it synthetic. Indian number format and spelling.
  Pass the five gates in order and update plan/progress.js at each (set the gate to "doing", then "done", with a one-line note).
OUTPUT CONTRACT: plan/design/S<n>.md (one page), code and tests under app\, plan/evidence/S<n>-test.txt,
  plan/evidence/S<n>-defects.md, and a reply under 200 words: what was built, test counts, open issues.
DONE WHEN: the stage check in PLAN.md passes and the full pytest run is green, both shown in the evidence file.
IF BLOCKED: set the gate to "blocked" in progress.js with the reason, state the gap in the reply and stop. Never invent a figure, format or legal reference.
```

After each stage: `reviewer-agent` (sonnet, fresh context) verifies by running the tests and reading the diff; findings go back to `code-agent`; then the user confirms.

## Risks

| Risk | Response |
|---|---|
| Out-of-date threshold or format | S1 before any template is frozen; `rules.json` with source and date |
| Ind AS breadth (financial instruments, leases, revenue) | S6 covers presentation and the standard note set; measurement workings stay with the user as adjustments |
| Published-report test hides mapping errors, because the TB is derived from the answer | The derived TB is built at ledger level with realistic names by a separate agent that does not see the app's master; the office packs replace it later |
| Office drafts and audits the same company | "Our role" field, s. 144 note, board approval date required before the report date |
| TB lacks disclosure facts | Disclosure agent asks; upload templates for ageing and related parties; open items on the cover sheet |
| Client data sent to a remote model | Off by default, masked, per-engagement switch, logged |

## Out of scope for v1

Division III (NBFC), consolidated statements, AOC-4 / XBRL, LLP Form 8, Form 3CD, Form 10B, bookkeeping, posting to Tally or Zoho, live Tally and Zoho connectors.
