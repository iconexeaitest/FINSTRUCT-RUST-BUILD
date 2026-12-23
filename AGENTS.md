# FinStruct

Trial balance in; statements, notes, cash flow and reports out, for Indian entities. This repository currently holds only `reference-python/` (FastAPI, SQLite, plain HTML/JS) with test data, answer keys and verifier reports. There is no Rust code yet. Treat the Python app as the reference behaviour unless told otherwise.

## Commands (from `reference-python/app`)
- Set up: `python -m venv .venv`, then `.venv\Scripts\python.exe -m pip install -r requirements-dev.txt`
- Test: `.venv\Scripts\python.exe -m pytest -q` (about 3.5 minutes)
- Browser mode: `.venv\Scripts\python.exe launch.py`

## Read first, when relevant
`reference-python/CHECKPOINT-2026-12-07.md` (latest state and open verifier items), then `HANDOFF.md`, then `PLAN.md`. HANDOFF lists EPS, tax computation, R&P and consolidation as not built; the later checkpoint and the code show them built. Paths starting `D:\` are the owner's PC.

## Two rules that decide everything else
1. Code computes every figure. Each figure on a statement traces to trial balance ledgers plus approved adjustments.
2. Agents read and propose; people approve. An agent never confirms a mapping, posts an entry, picks an audit opinion, locks or signs off.

## Accuracy
- Answer keys are the oracle. A change that moves a figure in an answer key is a finding to report, not a key to edit.
- Statutory references: verify against the current text and record source and checked-on date. Mark unverified ones.
- Never invent facts, names, dates or registration numbers in report text.

## Working rules
- Do what was asked; list other ideas at the end.
- Run the tests for what you changed, once, and the full suite once at the end.
- Independent verification of a deliverable: score out of 5, pass at 4, at most two correction loops.
- Test runs go in `output_run_<date>/` with `1_input`, `2_process_files`, `3_process_reports`, `4_output_files`.
- `.gitattributes` keeps line endings byte for byte; do not normalise them.
- Report what changed, what you assumed and what you did not test. No step-by-step narration.
