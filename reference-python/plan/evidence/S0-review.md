# S0 Foundation — reviewer-agent pass

Read-only review. `app\.venv\Scripts\python.exe` used throughout; DB tamper test run on a file copy under
`%TEMP%` (never touched the real repo).

## 1. Security
- Reproduced: Host-header guard returns 421 on an unrecognised Host; Origin guard returns 403 on a cross-site
  POST; same-origin POST succeeds. (`backend/main.py` `guard()`.)
- Reproduced: `actor` cannot be smuggled through the tool-call body — `main.py` strips it before dispatch and
  the audit row records the real session actor, not the smuggled one.
- Reproduced: password hashing (PBKDF2-HMAC-SHA256, 310k, per-user salt, `hmac.compare_digest`), vault
  (AES-256-GCM, HKDF per-client key, ciphertext does not contain plaintext), lockout and timing-safe
  unknown-user path all behave as claimed.
- Found: `client.list` / `engagement.list` ignore the `user_client` restriction entirely — a maker restricted
  to one client still sees every client's name/PAN/engagements through these two read tools (findings below).
- Checked, no SQL built by string formatting from request input (grep for f-string/`.format`/`%` SQL — only
  hit is the migration helper, which only ever substitutes hardcoded table/column names from `MIGRATIONS`,
  empty in S0).
- Checked, nothing logged: `grep` of all `log.*` calls — only two call sites, neither includes headers,
  body or password.
- Checked, no upload/zip handling code remains (dependencies for it are dropped from requirements.txt).

## 2. Harness / audit
- Reproduced: `agent` role cannot be assigned to any HTTP-reachable user (`settings.ROLES` excludes it;
  `create_user`/`user_update` reject it) — no path from the API gives a session that role.
- Reproduced (unit + HTTP): agent-role direct harness calls to `client.create`, `engagement.create`,
  `user.update` all raise `PermissionDenied`; read tools succeed.
- Reproduced: `verify_chain()` is `{"ok": True}` on an untouched copy of a real `.db` file and correctly
  reports `{"ok": False, "broken_at": <id>}` after editing one `audit.outp` value in that copied file.
- Checked: every non-read tool call is audited, read calls are not (unit tests + my own HTTP run agree).

## 3. Schema / client-engagement correctness
- Reproduced: invalid entity type, missing/extra division, duplicate `(client_id, fy)`, unknown `our_role`
  all rejected with `ValueError`→400; schema script is idempotent on a fresh file; FK/WAL pragmas on.
- Checked, nothing found beyond item below: entity/division/role validation matches PLAN.md.

## 4. Leftover GST / dead code
- Found: `frontend/app.css` lines 51-52 still carry ARW's GST-reconciliation status classes
  (`.s-GSTIN`, `.s-INVNO`, `.s-TAX`, `.s-TAXABLE`, `.s-INVAMT`, `.s-EXACT/.s-PARTIAL/.s-ONLY_PORTAL/...`) —
  unreferenced by any FinStruct JS, contradicting the S0 design doc's claim that `app.css` is "unchanged
  from ARW (no ARW-specific strings)".
- Found: `backend/masters/*.json` (all 7 formats, with statutory "authority" citations) and
  `tests/test_masters.py` exist in the repo and run (57 of the 92 passing tests), but neither is mentioned in
  `plan/design/S0.md`'s file list or `plan/evidence/S0-defects.md`, and this is explicitly S1 scope per
  PLAN.md's stage table (own stage check: "each rule has an official source... user signs the list"). None of
  these masters have been through that sign-off.

## 5. Frontend shell
- Checked: created a client via the API with name `<img src=x onerror=alert(1)>` and confirmed the API
  stores and returns it raw (no server-side sanitisation) — so the only protection is at render time. Read
  every place `app.js`/`grid.js` inserts that value via `innerHTML` (`vClients`, `showSelected`,
  `vPlaceholder`, grid cell/title rendering) and confirmed each one passes it through `esc()` first. Did not
  render this in an actual browser DOM (no GUI available in this shell) to watch the payload fail to fire;
  the code-level trace is consistent and found no gap, but this is one step short of a live reproduction.
- Not independently reproduced in a live browser window (pywebview/WebView2 not available in this shell);
  relied on reading `app.js`/`grid.js`/`index.html` and exercising the same API calls the UI makes.

## Not tested
- Live desktop-mode window (pywebview) and live browser-mode golden path — no GUI available here; reviewed
  `desktop.py`/`launch.py`/`bridge.js` statically only, consistent with the builder's manual walkthrough.
- `backup.now`/`backup.list`, `office_setting` get/set — exist, no dedicated tests, low risk for S0 scope.
