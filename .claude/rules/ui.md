---
paths:
  - "ui/**"
---
# Screen rules
- Follow the VoucherFlow look: Ubuntu headings, Montserrat text, Ubuntu Mono figures, one accent (slate by default; orange and aubergine can be chosen). Tokens are at the top of `ui/app.css`.
- A title, a caption and a signatory come from the bundle (`format_name`, `result_title`, `heads`), because they differ by format. Do not write "company" or "shareholders" for every client.
- One file per screen in `ui/screens/`. A screen draws from the year bundle and never computes a figure.
- Put text into the page through `esc()` or `textContent`. Ledger names come from client files and are not trusted.
- Statements are one vertical column. Details, votes and ledgers behind a line go to full view, not on the first screen.
- No shortcut signs, locks or unlocks. The list of shortcuts is `KEYS` in `ui/app.js`.
- A disabled command says why beside it. Statement figures are never editable.
