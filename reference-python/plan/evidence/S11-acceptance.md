# S11 acceptance record (13-11-2026)

Scope: companies only (Division I and Division II). Synthetic data only.

## What was run
1. Division I company, folder to signed-off pack: `tests/test_agents.py::test_synthetic_folder_to_full_draft_pack` and `tests/test_finish.py` (autopilot through every gate, review, sign-off, Excel / Word / PDF export, rollover, client file).
2. Division II (Ind AS) company, same path including OCI, SOCE, cash flow, export and rollover: `tests/test_acceptance.py`.
3. Browser mode (built-in browser, server on 127.0.0.1): signed in, opened the signed-off Division I engagement and visited all 13 screens (Clients, Intake, Mapping, Adjustments, Fixed assets, Statements, Notes, Reports, Review, Finish, Assistant, Law library, Settings). Every screen rendered with its content; no script error and no console error; the lock refused a Generate with its message; the Law library listed 42 rules and filtered. Screenshots could not be taken (the browser pane was not on screen); text was read from the page instead.

## Not done (stated, not hidden)
- No LLP, partnership, proprietorship, AOP / BOI or trust / NPO case: those formats are not built.
- The S6 listed-company test (a published annual report turned into a trial balance and compared line by line) was not run: no published report data was supplied.
- No office answer packs were available.
- Window mode (pywebview) and the Windows Save dialog were not tried.
- No live Claude or local-model call was made.
- The auditor's report wording is not verified against the current ICAI format (the report carries a banner saying so).

## Acceptance
Pending the user's own acceptance: the sections above are what was and was not shown.
