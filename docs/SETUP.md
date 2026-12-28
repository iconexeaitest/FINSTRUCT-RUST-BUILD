# Setup

## To use the app
Unzip `FinStruct-4.1-x64.zip` from the folder `installers/FinStruct-4.1/` of the repository. It holds the installer, the user guide and the test report. Run `FinStruct-4.1-setup-x64.exe`. It installs FinStruct 4.1 for the signed-in Windows user, without administrator rights, and adds shortcuts named FinStruct 4.1. Over version 4.0 it replaces the program and its shortcuts, and the data stays. FinStruct opens in its own window; no browser is used and no port is opened. It needs 64-bit Windows 10 or 11 and the WebView2 Runtime, which Windows 11 has and most Windows 10 computers got through updates.

At the first start you choose the data folder. The reviewer can change it later in Settings (S1, Office and security). On a network or synced folder, open FinStruct on one computer at a time. Removing the program leaves the data.

**Beside version 3.** Both can be installed and used on one computer. Nothing of version 3 is changed.

| | Version 3 | Version 4 |
|---|---|---|
| Program | `%LOCALAPPDATA%\Programs\FinStruct` | `%LOCALAPPDATA%\Programs\FinStruct 4` |
| Usual data folder | `%LOCALAPPDATA%\FinStruct` | `%LOCALAPPDATA%\FinStruct 4` |
| Keys in Credential Manager | `FinStruct/...` | `FinStruct4/...` |

To go on with your version 3 work, close version 3 and choose Bring in a copy of version 3 data on the first screen, before you set up the two people. Names, passwords, clients, signed years and the audit trail come over. The keys of Zoho Books and AI, the client folders and the backup folder are set again. Work done later in one version does not reach the other. On another computer the copy asks for the recovery key of version 3. Data that is older than version 3 is opened in version 3 once, and then brought in.

Nothing is sent to the internet unless you connect Zoho Books or turn on cloud AI in Settings.

The program is not signed, so Windows may show "Windows protected your PC". Choose More info, then Run anyway. Settings (S1) hold the units, rounding, trial balance limit, AI corner, connectors and backups. The database and its backups are encrypted; the key is in Windows Credential Manager. Settings shows a recovery key to the reviewer, who gives the password again for it: keep it away from the computer. To open the data on another computer, save it as `recovery-key.txt` beside `finstruct.db`, choose that folder on the first screen and then Use data already in this folder; FinStruct reads the key once and removes the file, and stops with a message when it cannot remove it. Saved Excel, Word and PDF files are not encrypted by FinStruct: keep them on a drive with BitLocker. What protects the data, and what the office does itself, is in [SECURITY.md](SECURITY.md) and on S1, tab Data protection.

**Data from version 4.0** opens as it is. Four things are stricter: a local AI model on another computer needs an https address; Tally on another computer waits for the reviewer's reason; the AI key is removed when the service or its address changes; and a file `finstruct.db-wal` beside the data stops the start, because FinStruct never makes one.

**A new encryption key.** On S1, Office and security, the reviewer can change the key. Write the new recovery key down and keep the old one too: backups made before the change open only with the old one. On the development server outside Windows the key lives in memory, so give the new one in `FINSTRUCT_DB_KEY` at the next start.

## To develop
1. Install Rust 1.92 or newer from https://rustup.rs. On Windows also install the "Desktop development with C++" build tools, which compile the bundled SQLCipher, and Perl, which its OpenSSL needs (Strawberry Perl).
2. `cargo test --workspace`
3. `cargo run -p finstruct` for the screens in a browser, or `cargo run -p finstruct-desktop` for the window. On Linux the window needs `libwebkit2gtk-4.1-dev`.

Optional: Node 20+ and Chrome for the screen walk (`tests/e2e/walk.mjs`), LibreOffice for the second workbook check, Python 3 for `plan/build_plan.py`.

| Variable | Meaning | Default |
|---|---|---|
| `FINSTRUCT_DATA` | Folder used in place of the usual one | `FinStruct 4` in the user profile |
| `FINSTRUCT_PORT` | Port of the development server on 127.0.0.1 | 7118 |
| `FINSTRUCT_DB_KEY` | Database key of 64 hex digits, outside Windows only | made for one run |
| `FINSTRUCT_ZOHO_STANDIN` | Address of the test stand-in for Zoho Books. Read in a debug build only | not set |

## To give out an installer
Every push to a branch other than `main` builds and tests the installer. To put it into `installers/FinStruct-4.1/`, write `[publish 4.1]` in the message of the last commit of the push. The build stops at once when `docs/guide/FinStruct version 4.1 - User guide.docx` or `docs/test-report/FinStruct version 4.1 - Test report.docx` is missing. When both jobs pass, the workflow commits the installer, its SHA-256, the zip and a README to the branch as it is then (`installer/publish.sh`), so pull before the next push. The folder holds the newest installer only. It never publishes to `main`.

## Before a release
- Fill in `data/masters/MAKER.json`: maker, support contact, licence terms and privacy notice. H2, tab About, says which lines are blank.
- After a change of `Cargo.lock`, run `python3 installer/licences.py`. It writes `data/THIRD_PARTY.txt`, which goes with the program; a test compares the two.

## Connectors
- **Tally:** open the company in TallyPrime, then F1, Settings, Connectivity: act as Both or Server, port 9000. Use "From Tally" on C2. The address and the port are set by the reviewer on S1. Tally on another computer sends plain text over the network, so the reviewer allows it on S1, Data protection, with a reason.
- **Zoho Books:** an administrator makes a Self Client at the Zoho API console and pastes the ID, secret and code on C2 once.
- **Zoho Schedule III reports:** Zoho publishes no address for them. Enter the report names if you know them, or export the reports and open the files on C2.

Both were tested against stand-ins only. A test with a live TallyPrime and a live Zoho Books organisation is open.

## With Claude Code
`CLAUDE.md` holds the standing rules, `.claude/rules/` the rules per part, `.claude/skills/` the parity check and the app walk, and `.claude/settings.json` the permissions. Pushing always asks first.
