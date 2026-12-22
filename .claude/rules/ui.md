---
paths:
  - "ui/**"
---
# Screen rules
- Follow the VoucherFlow look: Ubuntu headings, Montserrat text, Ubuntu Mono figures, one orange accent. Tokens are at the top of `ui/app.css`.
- One file per screen in `ui/screens/`. A screen draws from the year bundle and never computes a figure.
- Put text into the page through `esc()` or `textContent`. Ledger names come from client files and are not trusted.
- A disabled command says why beside it. Statement figures are never editable.
