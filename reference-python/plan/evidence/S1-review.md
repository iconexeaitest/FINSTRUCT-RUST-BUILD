# S1 — Reviewer findings (read-only)

Reviewed: `app/backend/schemas/rules.json` (37 entries), seven masters in `app/backend/masters/`,
`plan/evidence/S1-legacy-code-crosswalk.json`. Method: programmatic checks (`.venv` Python,
throwaway scripts under `%TEMP%`) plus manual read-back of flagged lines; WebFetch spot-checks of
cited sources; a stdlib zlib-based PDF text extractor for the two ICAI PDFs when WebFetch returned
unreadable binary.

## Per-master checks and finding counts

| Master | Line count matches report | Checks run | Findings |
|---|---|---|---|
| DIV1 | 191 ✓ | side/normal_balance, current flag, cf_class on depreciation/interest/tax/WC/investing/financing/cash, note gaps/clashes, order sequence vs Sch III Div I | 0 new (existing contra-accounts, reserve transfers, note groupings all correct) |
| DIV2 | 183 ✓ | as above + OCI (9 lines), SOCE (14 lines), financial-asset/liability sub-grouping, current flag within shared headings (Investments/Receivables/Borrowings repeat under non-current and current with correct `group`) | 0 new |
| LLP | 149 ✓ | as above vs ICAI LLP GN presentation | 0 new |
| PROP | 54 ✓ | capital account contra (drawings), cf_class | 0 new |
| PART | 64 ✓ | partners' capital/current contra, cf_class, appropriation note 29 | 0 new |
| AOP | 58 ✓ | RWA-style BS (no current/non-current split outside current-assets block — correct for this format), RP statement cf_class=NONE except cash | 0 new |
| NPO | 61 ✓ | as AOP; corpus fund / earmarked funds presentation | 0 new |

(1) BS integrity: checked — every ASSETS/CR and EQUITY_LIAB/DR line is a legitimate contra account
(accumulated depreciation/amortisation, allowance for doubtful debts/ECL, drawings). Current/non-current
flags are internally consistent within every heading group across all seven masters; no mismatches
against heading text ("long-term"/"short-term"). Nothing found.

(2) cf_class: checked depreciation, interest, tax, dividends, borrowings, share capital, investments,
cash lines across all formats. Internally consistent (e.g. reserve transfers correctly NONE, Securities
premium correctly FINANCING, Surplus in P&L correctly PROFIT). The one already-flagged open question
(CO_AS037 / LL_AS038 bank deposit accounts classed INVESTING, not CASH) is correct per AS 3's definition
of cash equivalents (≤3 months); confirmed, not a defect. Nothing new found.

(3) Format correctness: DIV1 BS/PL heading sequence matches Schedule III Division I Part I/II exactly
(moderate-high confidence, not independently re-read against the gazette text this session). DIV2 carries
OCI, SOCE and financial-asset/liability sub-lines — not Division I presentation reused. Nothing found.

(4) Duplicates/orphans/order: no duplicate codes, no (statement, order) clashes, no note-number gaps in
any of the seven masters. Multi-heading notes are legitimate note aggregations (e.g. Note 4 = all
reserve sub-lines), not orphans. Nothing found.

(5) Legacy crosswalk: sampled all 76 changed DIV1 entries and all 55 changed LLP entries (131 total,
>>30 required) against `existing/.../core/master_db.py` old labels, plus all changed PROP/PART/NPO
entries. Findings below.

(6) rules.json: 37 entries, all have authority + (source_url or explicit "unverified"). No verified
entry lacks a source_url. Small-company limits entry marked "unverified" consistently in both
`rules.json` and `S1-rules-report.md`. Spot-checked 6 "verified" topics (ind_as net worth, Schedule II,
income-tax depreciation, ICAI NCE, ICAI LLP GN, UDIN): UDIN re-confirmed by direct fetch of
icai.org/post/15671 (phased 1 Feb/1 Apr/1 Jul 2019, membership-number-then-UDIN — matches). The two ICAI
PDFs downloaded but use subset-encoded fonts that defeated a stdlib-only (zlib) text extractor — no
PDF library could be installed in this sandbox. incometaxindia.gov.in returned HTTP 403 to every fetch
attempt (both WebFetch and curl with a browser user-agent), unlike the original S1 research session.
These 19 "verified" JSON entries (Schedule II ×9, income-tax depreciation ×3, ICAI NCE ×3, ICAI LLP GN
×2) are marked **not re-verified this session** — not disputed, just not independently re-opened.

## Findings (see ReportFindings for detail and severity)

1. Legacy crosswalk, DIV1: `CO_AS001` (old aggregate PPE gross block) and `CO_AS004` (old aggregate
   intangible gross block) map to one narrow new sub-class each (`CO_AS010` "Other assets", `CO_AS014`
   "Other intangible assets") instead of being split or flagged for manual split.
2. Legacy crosswalk, LLP: `LL_AS010` (old PPE **net block**) and `LL_AS011` (old intangibles **net
   block**) map to `LL_AS101`/`LL_AS103`, which are **gross-cost** sub-class lines in the new schema
   (depreciation is a separate contra line, LL_AS102). A carried-forward net amount would land in a
   gross-cost line with no offsetting accumulated depreciation.
3. Legacy crosswalk, DIV1: `CO_EX021A` ("Commission to Employees" in the old schema) maps to
   `CO_PL022` "Bonus and incentives" — the new DIV1 master has no "Commission" sub-heading at all.
4. Legacy crosswalk, LLP: `LL_AS015` (old single "Trade Receivables" bucket) defaults to the
   "outstanding for a period less than six months" ageing bucket rather than an unclassified/pending
   placeholder.

## Could not check

- Primary gazette/Act text for any of the 31 "unverified" rules.json entries (session-level network
  restriction to mca.gov.in/egazette.gov.in/indiacode.nic.in and incometaxindia.gov.in, consistent with
  the original S1 research session's own experience, plus two WebFetch denials for archive.org in this
  session specifically).
- Full text of the two ICAI Guidance Note PDFs (icai.org-hosted; subset-font encoding, no PDF library
  available to install under this session's sandbox policy).
- Whether the crosswalk is actually consumed at runtime for returning-client mapping carryover (would
  make findings 1–4 above live defects) — not traced into `backend/` code this session; flagged as a
  question for the user/tax-ca-agent.
