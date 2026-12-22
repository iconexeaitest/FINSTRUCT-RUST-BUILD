# Setup

## To use the app
Start `finstruct.exe` and open http://127.0.0.1:7118. Data stays in the `FinStruct` folder of your user profile; set `FINSTRUCT_DATA` to use another folder. Nothing is sent to the internet unless you connect Zoho Books or turn on cloud AI in Settings.

The program is not signed, so Windows may show "Windows protected your PC". Choose More info, then Run anyway. Settings (S1) hold the units, rounding, trial balance limit, AI corner, connectors and backups. The database and its backups are encrypted; the key is in Windows Credential Manager. Settings shows a recovery key to the reviewer: keep it away from the computer. To open the data on another computer, save it as `recovery-key.txt` beside `finstruct.db`; FinStruct reads it once and removes it. Exported Excel files are not encrypted.

## To develop
1. Install Rust 1.90 or newer from https://rustup.rs. On Windows also install the "Desktop development with C++" build tools, which compile the bundled SQLCipher, and Perl, which its OpenSSL needs (Strawberry Perl).
2. `cargo test --workspace`
3. `cargo run -p finstruct`

Optional: Node 20+ and Chrome for the screen walk (`tests/e2e/walk.mjs`), LibreOffice for the second workbook check, Python 3 for `plan/build_plan.py`.

| Variable | Meaning | Default |
|---|---|---|
| `FINSTRUCT_DATA` | Folder for the database | `FinStruct` in the user profile |
| `FINSTRUCT_PORT` | Port on 127.0.0.1 | 7118 |
| `FINSTRUCT_DB_KEY` | Database key of 64 hex digits, outside Windows only | made for one run |
| `FINSTRUCT_NO_BROWSER` | Set to anything: do not open the browser | not set |
| `FINSTRUCT_ZOHO_STANDIN` | Address of the test stand-in for Zoho Books | not set |

## Connectors
- **Tally:** open the company in TallyPrime, then F1, Settings, Connectivity: act as Both or Server, port 9000. Use "From Tally" on C2.
- **Zoho Books:** an administrator makes a Self Client at the Zoho API console and pastes the ID, secret and code on C2 once.
- **Zoho Schedule III reports:** Zoho publishes no address for them. Enter the report names if you know them, or export the reports and open the files on C2.

Both were tested against stand-ins only. A test with a live TallyPrime and a live Zoho Books organisation is open.

## With Claude Code
`CLAUDE.md` holds the standing rules, `.claude/rules/` the rules per part, `.claude/skills/` the parity check and the app walk, and `.claude/settings.json` the permissions. Pushing always asks first.
