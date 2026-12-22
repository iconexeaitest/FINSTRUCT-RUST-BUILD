# S0 Foundation — defects met and fixes

| # | Defect | Where found | Fix |
|---|---|---|---|
| 1 | `harness.call()`'s own first positional parameter is itself named `name` (the tool's registry key). Any tool whose own parameter is also called `name` (`client.create`) cannot be reached through `call(**kwargs)` — Python raises `TypeError: call() got multiple values for argument 'name'`. The same applies to tool parameters called `role` (`user.create`, `user.update`), which collide with `call()`'s caller-role parameter. | Writing `tests/test_harness.py`, `tests/test_client_engagement.py`, `tests/test_audit_chain.py` | Not a bug in `harness.py` itself — `call_as(name, actor, role, kwargs)` already exists in the ARW design for exactly this case (tool arguments as a plain dict). Updated every test that calls `client.create` or sets a user's `role` to use `call_as()` instead of `call(**kwargs)`, and documented the collision in a comment at the top of `test_harness.py`. No production code changed. |
| 2 | The display-control buttons used DOM ids `dA-`, `dA+`, `dZ-`, `dZ+` (`app.js` `dispBar()`). `document.querySelector("#dA+")` is not a valid CSS selector (`+` is the sibling combinator, `-` is fine alone but the combination still broke the handler wiring) — clicking "Sign in" threw `Failed to execute 'querySelector' on 'Document': '#dA+' is not a valid selector.` after a successful `/api/setup` call, leaving the user stuck on the sign-in screen with no visible error. | Browser-mode golden path, first run through the Claude Browser pane | Renamed the ids to `dAMinus`, `dAPlus`, `dZMinus`, `dZPlus`, `dZReset`, `dTheme` in `app/frontend/app.js` (`dispBar()`). Re-ran the golden path: sign-in now completes and the shell loads. |
| 3 | The Clients screen's grid (`.grid{height:100%}`) filled the entire content area, pushing the "Selected engagement" summary panel below the fold with no visible scrollbar on the outer container, so switching engagements looked like nothing happened. | Browser-mode golden path, verifying the engagement switcher | Wrapped the grid and the summary panel in a flex column (`flex:1 1 auto;min-height:0` on the grid, `flex:none` on the panel) in `vClients()` so both are visible without scrolling. Confirmed by screenshot after the fix. |

## 4. Confidentiality: list tools ignored the `user_client` restriction

Found by an independent reviewer pass (`plan/evidence/S0-review.md` section 1): a non-admin user restricted
to one client via `user.clients` could still see every client and engagement through `client.list` and
`engagement.list` called with no `client_id`. Root cause: `backend/main.py` `_check_scope` only checks a
`client_id`/`eng_id` the *request body* happens to supply, and `settings.can_access` returns `True` when no
id is given — a parameterless list call never hits either check. `client.get` and `engagement.get` had no
scope check at all (any client/engagement id, assigned or not, returned data).

**Fix** (`backend/settings.py`, `backend/client.py`): added `settings.visible_client_ids(user)` — `None` when
the user sees every client (admin, or a non-admin with no `user_client` rows: the documented small-office
default, same rule as `can_access`), otherwise the restricted set of ids, looked up from the `app_user` /
`user_client` tables by username. `client_list`, `client_get`, `engagement_list` and `engagement_get` now take
an `actor` parameter — the harness mechanism (`harness.call_as` injects `actor` from the session into any
tool whose signature declares it; `tool()` never exposes `actor` as a caller-supplied parameter) — and filter
or reject through `visible_client_ids(actor)` rather than trusting anything in the request body.
`client.get`/`engagement.get` now raise `harness.PermissionDenied` (HTTP 403) for an existing but unassigned
client/engagement, instead of silently returning it. `main.py`'s existing body-level `_check_scope` and
`harness.audit()` behaviour are unchanged. These were the only four registered read tools returning client or
engagement data (`backend/profile.py`'s `backup.*` and `backend/settings.py`'s `user.*` are `admin`-class and
unaffected).

Also removed the unused GST-reconciliation status classes (`.s-GSTIN`, `.s-INVNO`, `.s-DATE`, `.s-TAX`,
`.s-TAXABLE`, `.s-INVAMT`, `.s-EXACT`, `.s-PARTIAL`, `.s-ONLY_PORTAL`, `.s-ONLY_BOOKS`, `.s-MULTIPLE`) from
`frontend/app.css` — confirmed by grep that no FinStruct JS references any of them.

New tests: `tests/test_client_scope.py` (restricted user sees only its assigned client/engagements via
`client.list`/`engagement.list`, both at the harness level and through the HTTP API; an unrestricted
non-admin and an admin see every client; a restricted user gets `PermissionDenied`/403 for `client.get` and
`engagement.get` of an unassigned client) and `tests/test_host_origin_guard.py` (the Host-header guard and
the Origin guard, each exercised with `FINSTRUCT_ALLOW_HOSTS` removed for that test via `monkeypatch.delenv`,
so the guard that the rest of the suite bypasses is actually enabled). Verified by temporarily reverting
`backend/client.py` to its pre-fix form: the three scope-sensitive tests in `test_client_scope.py` failed
(`DID NOT RAISE PermissionDenied`, and `client.list` returning both clients instead of one) before the fix
was restored.

No other defects were met in this pass. The full pytest run (`plan/evidence/S0-test.txt`) is green after all
fixes (98 tests: the original 35 plus S1's `test_masters.py` plus the two new files above); no test needed
to change because of defect 2 or 3 (both were caught manually in the browser, not by the suite — the suite
does not drive `app.js`, which has no JS test harness in S0).
