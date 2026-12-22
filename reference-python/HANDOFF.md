# FinStruct 2 - revised hand-off (13-11-2026)

Local Windows app for an Indian CA office: trial balance in; statements, notes, cash flow, reports and exports out.
**Entities built:** companies (Schedule III Division I and Division II / Ind AS), LLPs, partnership firms, proprietorships, AOPs / BODs, and trusts / NPOs (also used for societies).
Not built for any entity: consolidated statements, EPS, current and deferred tax computation, Receipts and Payments account (needs cash-book data, not a trial balance).

## Test pack for circulation
`dist/FinStruct2-test-pack-2026-11-13-r2.zip` (README, illustrated HTML guide, Word guide, feedback form, seven sample trial balances with answer keys, the app). Rebuild with `app\.venv\Scripts\python.exe dist\make_docs.py` then `distuild_package.py`. Tested: the extracted pack loads and all seven samples import, map, generate with all tie-outs passing. Not tested: install.bat on a clean PC.

## Version 2026-11-13b (tester feedback)
- `install.bat` now installs Python 3.12 per user when none is found (python.org installer, winget second), accepts any Python 3.10 or newer, and if pip has no wheels for that Python it rebuilds `.venv` on 3.12. Tested on a PC that has Python 3.11; the no-Python path is written but not run on a clean PC.
- Mapped trial balance: a `Ref code` column is read as the master line (`importer` role `master_code`); codes are validated against the entity's master (bad code blocks the load) and arrive as proposals with source `tb_file`, confirmed by a person. Templates per entity: `app/templates/` (built by `app/tools/make_tb_templates.py`, copied into the pack as `Mapped TB templates`). Blank formula cells (closing, final closing) fall back to opening+movement and closing+adjustments.
- Fixed from the tester log: a failed write now rolls back (it left a transaction open, so later calls saw "database is locked"); a duplicate `raw_file` insert reuses the stored row.

## Run it
- Tests: `cd app` then `.venv\Scripts\python.exe -m pytest -q` (about 3 minutes; all pass at hand-off).
- App: `app\FinStruct.bat` (window mode, not yet tried on a real PC) or `app\launch.py` (browser mode, tried).
- Browser server for manual testing: set `FINSTRUCT_PORT` and `FINSTRUCT_DATA` (a scratch folder), then `.venv\Scripts\python.exe -m uvicorn backend.main:app --host 127.0.0.1 --port <port>`.
- Packages: `app\requirements.txt` (runtime, pinned, wheels only) and `requirements-dev.txt` (tests).

## What each entity family gets
| Family | Face statements | Notes | Cash flow | Reports |
|---|---|---|---|---|
| Company Div I / Div II | BS, SPL (+ OCI and SOCE for Div II) | yes | when the prior year is supplied; required unless exempt (small, OPC, dormant, start-up) | Auditor's report with CARO annexure, Board's report (full or abridged), AGM notice |
| LLP | BS, SPL with partners' remuneration line | yes | Level I only (AS 3 does not apply to Levels II-IV) | Auditor's report (draft; legal paragraph left to the auditor); audit threshold decision (Rule 24) |
| Partnership | BS, SPL with remuneration and appropriation lines | yes | Large entities only | Auditor's report (draft) |
| Proprietorship, AOP / BOI | BS, SPL (AOP: Income and Expenditure) | yes | Large entities only | Auditor's report (draft) |
| Trust / NPO | BS, Income and Expenditure | yes | rule not in the verified set: shown as undetermined | Auditor's report (draft) |
The year's profit or surplus is folded into the entity's own equity line by code (reserves, partners' current account, capital account...). A custom layout can move it.

## What exists (stage detail in `plan/design/` and `plan/evidence/`)
S0 shell, harness (tool classes read / propose / write / approve / admin; the agent role gets read and propose only), audit chain, vault. S1 rules (`schemas/rules.json`, now 45 records, source and checked-on date each) and masters.
S2 intake and mapping. S3 statements, adverse-balance gate, adjustments, prior year, cash flow. S4 fixed assets. S5 notes in master order with blanks, face-only mode, own layouts.
S7 applicability, auditor's report, Board's report, AGM notice, date checks. S8 agents 1-9 with autopilot, findings, precedents, freeze and approve. S9 optional language-model layer and own Word templates for the audit report. S10 exports, sign-off and lock, rollover, client file. S11 acceptance record: `plan/evidence/S11-acceptance.md`.

## Test it next with synthetic data (suggested order)
1. Helpers: `tests/test_statements.py` (company TBs and prior-year sets), `tests/test_noncorporate.py` (one TB per family), `tests/test_agents.py` (`_folder` makes a CSV folder, `_drive` plays a person through every gate). Build larger TBs: hundreds of ledgers, brackets for credits, group heading rows, duplicate names, party-named ledgers, an unbalanced TB, opening balances, a prior-year column, Tally XML.
2. A stress check already exists in the reviewer's method: generate a TB from every line of each master with random balanced amounts and confirm ties (all five non-company masters and both company masters passed without a prior year; fixes were applied for the prior-year cases).
3. Browser pass on a seeded scratch folder for each family; tie each statement to the TB by hand.
4. Window mode on a real PC, the Save dialog, `install.bat` on a clean machine.
5. Language model with a real key and with a local endpoint; read the "what was sent" log for leaks.
6. A listed company's published annual report turned into a trial balance (the S6 test in PLAN.md) and the office's answer packs, when supplied.

## Known limits and open items
- Size, cash flow and audit decisions for non-companies use the numeric forms of the verified texts (`icai_nce.msme_limits`, `icai_llp_gn.level_limits`, `llp_audit.limits`). Boundaries: the code treats "above" a limit as the test for the higher level; the text does not say which side an exact boundary belongs to. The LLP audit test uses the preceding year's turnover, the rule says "in any financial year". MSME turnover should exclude other income (the fact label says so; the app cannot check it).
- Presentation of partners' remuneration and appropriation lines (position in the account) is the app's own and not taken from a verified source; use a custom layout to match the office's format.
- An LLP / firm / trust auditor's report is a draft with the statutory paragraph left as a placeholder: the laws that apply to those entities are not in the verified rule set. Company reports follow the 2014 ICAI illustration and the verified Rule 11 / CARO headings; `audit_report.template_status` is unverified. Confirm against the current ICAI formats before signing.
- Depreciation uses Schedule II lives (companies). Other entities choose their own lives (a reason is asked only when a catalogue class is used). Income-tax Act 2025 rates for tax year 2026-27 onward are not checked.
- Disclosure checklist covers only items tied to verified rules. A fuller one needs the ICAI guides in `ref files/law/` read first.
- Rollover does not add last year's profit to opening reserves. Re-importing a trial balance withdraws adjustment entries and depreciation postings (logged); post them again.
- Language model: real Claude / local calls untested; names unrelated to the entered facts can pass masking (add words to the mask list).
- Window mode, Save dialog and installer untested. Screenshots were not possible in the browser pane; page text was read instead.
- Settings screen is minimal (users, tolerances); model settings are on the Assistant screen.
