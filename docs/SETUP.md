# Setup

## To use the app
Start `finstruct.exe` and open http://127.0.0.1:7118. Data stays in the `FinStruct` folder of your user profile; set `FINSTRUCT_DATA` to use another folder. Nothing is sent to the internet.

## To develop
1. Install Rust 1.90 or newer from https://rustup.rs. On Windows also install the "Desktop development with C++" build tools, which compile the bundled SQLite.
2. `cargo test --workspace`
3. `cargo run -p finstruct`

Optional: Node 20+ and Chrome for the screen walk (`tests/e2e/run.mjs`), LibreOffice for the second workbook check, Python 3 for `plan/build_plan.py`.

| Variable | Meaning | Default |
|---|---|---|
| `FINSTRUCT_DATA` | Folder for the database | `FinStruct` in the user profile |
| `FINSTRUCT_PORT` | Port on 127.0.0.1 | 7118 |

## With Claude Code
`CLAUDE.md` holds the standing rules, `.claude/rules/` the rules per part, `.claude/skills/` the parity check and the app walk, and `.claude/settings.json` the permissions. Pushing always asks first.
