# Data protection

What FinStruct does to protect client data, set against section 8 of the Digital Personal Data Protection Act, 2023 and rule 6 of the Rules of 2025.

**This page is not a certificate.** It describes controls in the program. Compliance is a duty of the office and depends on its own computers, contracts and habits. No outside penetration test was made. Settle the points of law with an adviser, and read the Act and the Rules in the official text before quoting them: [India Code](https://www.indiacode.nic.in/) and [e-Gazette](https://egazette.gov.in/).

The state of each control in the running program is on S1, tab Data protection. It is read from the program each time, so it can say that something is not in force.

## The two things the office asked for

| Asked | In the program |
|---|---|
| AES at storage | The database, its journal and its backups: AES-256-CBC with an HMAC-SHA512 seal on each page (SQLCipher). Saved Excel, Word and PDF files are **not** covered; see below |
| TLS in transit | Zoho Books and cloud AI: https only, certificates checked, no redirects. An AI model on another computer: https only. **Tally has no TLS**: on this computer nothing crosses a network; another computer is refused until the reviewer gives a reason |

A hash such as SHA-256 is not encryption. It is used for the chain of the audit trail and for fingerprints, and Argon2id for passwords.

## Section 8 and rule 6

| Duty | What the program does | Where | Limit |
|---|---|---|---|
| Encryption, masking: s.8(5), rule 6(1)(a) | AES-256 as above. The key is random, 256 bits, in Windows Credential Manager. The reviewer can change it. AI sees masked words only | `db.rs`, `secrets.rs`, `ai.rs` | Whoever uses the same Windows sign-in can reach the key. The key before the last change stays in Credential Manager for older backups |
| Files outside the database | The copy of the trial balance can be switched off. Windows can be asked to encrypt each saved file (EFS), and a failure is shown | `files.rs`, `window.rs` | EFS does not work on Windows Home or on many network drives. BitLocker remains the main answer |
| Access control: rule 6(1)(b) | Two people with their own sign-in and role, checked on the server for every change. Five wrong tries in a row make everybody wait 30 seconds. The window closes after the idle time. Showing or changing the key asks for the password again | `web.rs`, `actions.rs`, `people.rs` | Both people can read every client of the office |
| Logs, monitoring, review: rule 6(1)(c) | Changes, files given out, sign-ins, refused sign-ins and the first opening of a client by each person each day are in the audit trail. A chain of hashes shows a change. The reviewer reads the list on S1, Change log | `db.rs`, `web.rs` | The chain has no key of its own: somebody with the database key could write it anew. When a report is signed, the trail keeps the last line and its fingerprint in the entry "Report signed". It is on G2, tab Audit trail, and in the audit trail file, so a copy of that file kept by the office shows a later change. It is not printed on the reports, which are statutory papers |
| Continued work, backups: rule 6(1)(d) | A backup every day and at signing. S1 warns when it lies on the same drive, tests a backup page by page and against the present trail, and deletes old ones only at the reviewer's word | `settings.rs` | "Same drive" means the same drive letter or share. Two letters can be one disk |
| Logs for one year: rule 6(1)(e) | The program never deletes a line of the trail | `db.rs` | Erasing a client empties the words of its lines; time, person and action stay |
| Processors: rule 6(1)(f) | Nothing leaves the computer unless Zoho Books, Tally or AI is turned on. The agent for due dates sends only the address of a Government page, when it is turned on and a person presses the button | S1 | Contracts are for the office |
| Breach notice: s.8(6), rule 7 | The trail shows who came in and what was opened and given out | S1, G2 | The notices are for the office. The program does not find or report a breach |
| Erasure: s.8(7), rule 8 | The reviewer erases a client on C1 by typing its name and a reason. All its rows go, the free space of the file is cleared, and the copies that still hold it are listed | `erase.rs` | See below |

## Erasing a client

- A client with a year that was ever signed is kept for the years set on S1, 7 as it comes and never below 1, from the last work on any of its years. Any other client is kept for one year.
- Its lines in the audit trail lose their words and keep their place, so the chain can still be checked. One new line gives the client's number, the number of emptied lines and the reason, without the name.
- The program does not touch backups, client folders or files sent out. It lists the backups that hold the client, and those it cannot open. A backup folder used before is not known to it.
- What the office made from a client and uses for all stays: firm rules (words, which can be a name), approved report formats and own working types.
- A line of version 4.0 for a client saved under an earlier name, and never opened with a year under that name, keeps that name.

## What the office does itself

BitLocker on every drive, one Windows sign-in for each person, contracts with processors, a plan for a breach, a written period for keeping clients, backups in a second place with a test each quarter, the recovery key on paper in a safe, and a monthly look at the audit trail. The same list is on S1.

## Known and open

- The installer is not signed by a certificate; its SHA-256 lies beside it.
- Advisory [RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459) on the SQLite inside SQLCipher needs a prepared `-wal` file beside the database. FinStruct refuses to open the data while such a file is there. An upgrade follows when a corrected SQLCipher is out.
- The review of 28-12-2026 lists four libraries as no longer maintained: chrono, rustybuzz, ttf-parser and unsafe-libyaml. No hole in them is reported.
- The code for Windows alone (Credential Manager, EFS, the window) is compiled and tested on Windows only.
