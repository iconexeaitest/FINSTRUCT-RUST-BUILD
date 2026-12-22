# S1 — Mapping masters report

Prepared by tax-ca-agent, 12-11-2026. Files: `app/backend/masters/{DIV1,DIV2,LLP,PROP,PART,AOP,NPO}.json`; check: `app/tests/test_masters.py`; legacy code map: `plan/evidence/S1-legacy-code-crosswalk.json` (FinStruct 1.0 code to new code, per format; every target verified to exist).

All sources were readable; nothing is marked "drafted" for a missing source. The second PROP zip, `NCE PROP PSP FS GAS(1).zip`, is byte-identical to the first.

## Line counts

| Format | Lines | office | added | drafted | Statements |
|---|---|---|---|---|---|
| DIV1 | 191 | 150 | 41 | 0 | BS 114, PL 77; CF derived |
| DIV2 | 183 | 0 | 0 | 183 | BS 114, PL 46, OCI 9, SOCE 14; CF derived |
| LLP | 149 | 129 | 20 | 0 | BS 96, PL 53; CF derived |
| PROP | 54 | 40 | 14 | 0 | BS 41, PL 13; CF derived |
| PART | 64 | 48 | 16 | 0 | BS 46, PL 18; CF derived |
| AOP | 58 | 54 | 4 | 0 | BS 23, IE 23, RP 12; CF derived |
| NPO | 61 | 43 | 18 | 0 | BS 29, IE 17, RP 15; CF derived |

Check on DIV1: office 150 = 140 Apps Script lines (MasterDB.gs re-parsed with its own addRow numbering; count asserted) + 10 lines taken from the Python master. LLP office 129 = every row of SchIII_Master_LLP (count asserted).

How to read cf_class (for the S4 engine). PROFIT means the line is inside profit before tax and gets no adjustment. OPERATING_NONCASH is added back; its BS partners (accumulated depreciation, bad-debt allowance) are eliminated against it. TAX covers every income-tax line on the P&L and BS (current, deferred, DTA/DTL, advance tax, MAT); it nets to taxes paid, so deferred tax cancels out. CASH lines define cash and cash equivalents for the tie-out. `normal_balance` on RP lines gives the side of the account: DR is receipts, CR is payments.

## Office-source disagreements resolved (Apps Script preferred)

DIV1 (Python `master_db.py` against `FS_Tool_GApps_v2/MasterDB.gs`)
- Codes: EL001–034 match in both. AS and PL do not: Python CO_AS001–033 and CO_IN/EX* point to different lines. The Apps Script codes are used, with a `CO_` prefix (for example CO_AS005 is now Furniture and fixtures, where Python had Accumulated amortisation). Old codes are mapped in the crosswalk.
- PPE: Python uses a gross block and accumulated depreciation; Apps Script uses one line per asset class. Apps Script is used. Python's accumulated depreciation and accumulated amortisation lines are kept (CO_AS046/047), because TB ledgers carry them.
- Note numbers: Python runs 3–29 with one extra note (Other long-term liabilities = 6). Apps Script Engine_Notes runs 3–28. Apps Script is used. Lines that have no note in the Apps Script tool (CWIP, DTA/DTL, current investments, tax) are left null.
- Kept from Python because Apps Script lacks them: other non-current investments, LT loans to related parties, long-term trade receivables, other non-current assets, allowance for doubtful debts, savings accounts, deposits of up to 3 months, and "Less: Excise duty". Python's label was "Excise Duty / GST"; GST is dropped because it never forms part of revenue.
- CO_AS037 "Balances with banks — deposit accounts" is classed INVESTING, not CASH. CO_AS054 (deposits of up to 3 months, from Python) is the CASH line. See decision 3.

LLP (Python LL_*, 27 lines, against SchIII_Master_LLP, 129 lines)
- SchIII codes are used with an `LL_` prefix. Python LL_EL002–AS017 and LL_IN/EX* collide and are mapped in the crosswalk.
- The same workbook has a second, larger sheet, `LLP_Master` (159 rows, codes EL-01 style), which differs from SchIII_Master_LLP. As briefed, SchIII_Master_LLP is followed. Format-required lines missing from it were added, using LLP_Master wording where one existed.
- SchIII puts interest on partners' capital under Partners' remuneration; LLP_Master puts it under Finance costs. SchIII is followed (decision 5).

PROP / PART (Python NC_/PR_/PT_ against NCE_PROP v2.0 / NCE_PART v1.0)
- Apps Script has no codes; Python codes are kept wherever a line matches. Apps Script groups with no Python line got new PR_/PT_ codes, still origin office.
- Borrowings: Python splits by security (Secured / Unsecured loans); Apps Script splits by maturity (long-term / short-term). Apps Script is used, so NC_EL005/006 now sit under long-term borrowings. Python had PR_EL005 (LT borrowings) wrongly under Current liabilities; it is moved to Non-current.
- PROP: Python NC_EL011 "Provision for tax" is dropped, because the Apps Script tool states the proprietor is taxed personally (crosswalk null). PR_AS002 duplicated NC_AS013 (intangibles) and is merged into it.
- PART: Python NC_EL001 "Capital as at beginning" is replaced by the Apps Script fixed and fluctuating capital accounts (PT_EL001/003). The Apps Script face line "Provision for Income Tax" cites the appropriation note (29); it is placed under Short-term provisions, note 10. The deferred tax row on the Apps Script face is kept (PT_EX008).
- Note numbers follow Apps Script `CFG.NOTE` (PROP 1–26, PART 1–29), not Python's.

AOP / NPO (Python AO_/TR_ against NCE_AOP v1.0 / NCE_NPO v1.0)
- Apps Script groups are used. Member deposits and advances from members move from Python's "Unsecured loans" and "OCL" to Current liabilities > Member deposits (note 7). Parking charges move to Other income, and common-area electricity to Maintenance expenses. Notes 15–20 follow Apps Script; Python used 13–19.
- NPO duplicates in Python (TR_IN001/IN013 corpus donations, IN002/IN014 general donations, IN003/IN015 fees, EX001/EX010 programme, EX002/EX012 staff) are merged into the later code; the crosswalk covers them.
- Office tool defect: NPO `08_ReceiptPayment.gs` is a copy of the AOP file. It reads "Maintenance Income" and "member deposits", so grants and donations never reach the NPO R&P. The NPO RP lines were therefore drafted as added. Also, the PART appropriation section repeats partner remuneration that is already charged above profit (07_ProfitLoss.gs lines 113–114), which double-counts it on display.

## Lines added and why (one reason per group of lines)

- DIV1 equity: debenture redemption reserve, revaluation reserve, share options outstanding, money received against share warrants. These are Schedule III Div I reserve and face items the office master lacks.
- DIV1 borrowings: deferred payment liabilities, long-term maturities of finance lease obligations, short-term deposits. These are Schedule III sub-classifications of borrowings.
- DIV1 other current liabilities: current maturities of finance lease obligations, interest accrued but not due, income received in advance, unpaid dividends, application money due for refund, unpaid matured deposits and debentures. All are listed OCL items in Schedule III Div I. The 2021 amendment moved current maturities of long-term debt into short-term borrowings, and the office master already does this.
- DIV1 other liabilities and provisions: long-term trade payables (an OLTL item); short-term provision for employee benefits (a provisions sub-class).
- DIV1 assets: intangible assets under development (face item from the 2021 amendment); investment property, preference shares, government or trust securities and partnership firms (investment classes); bank deposits over 12 months; cheques and drafts on hand, earmarked balances and margin money (cash note items); short-term loans to related parties.
- DIV1 P&L: grants or donations (section 8 companies); foreign exchange gain and loss; raw materials opening stock, purchases and closing stock (TBs carry these, and the cost of materials note shows them); ESOP expense; auditor payments for taxation, company law, other services and reimbursement; exceptional items, extraordinary items and discontinuing operations (face items).
- LLP: other long-term and short-term borrowings; finance-lease current maturities; interest accrued and due; current advances from customers; other tangible and other intangible assets; accumulated depreciation and amortisation (TB ledgers); investment property; other non-current and other current investments; loans to partners; long-term trade receivables; stores and spares; bad-debt allowance and its provision; deposits of up to 3 months; cheques on hand; profit on sale of PPE (cash flow needs it).
- PROP and PART: capital introduced (PROP); DTL and DTA and advance tax (PART, a taxable firm); other long-term liabilities; intangible assets under development; capital advances; current investments; raw materials, WIP and finished goods; bad-debt allowance; other bank balances; interest income (cash flow); raw materials consumed; exceptional and extraordinary items. These are face items or sub-classes in the GN for non-corporate entities.
- AOP: provision for tax, advance tax, current tax (an AOP can be a taxable entity) and interest on loans (the office BS has loans but the I&E has no interest line).
- NPO: provision for employee benefits; CWIP; interest on loans; the 15 RP heads (because of the office defect above).

## For the user's decision

1. RP heads (AOP, NPO) and DIV2 SOCE opening and closing rows are derived presentation lines, not ledger targets. The BS "Profit and loss transfer account" (CO_AS045, LL_AS045) is a clearing line that should not print on the face. Should S2 hide these from the mapping drop-down? The schema has no flag for this.
2. Partners' and proprietor's capital and current accounts are tagged FINANCING, but they also carry the profit credit (a PROFIT line). The S4 engine must take CY amounts for these flow lines rather than CY minus PY.
3. Office deposit lines (DIV1 CO_AS037, LLP LL_AS038) are classed INVESTING. Under AS 3, cash equivalents are generally deposits of up to 3 months; separate CASH lines were provided for those. Confirm, because this changes the CFS cash figure for clients whose bank FD ledgers are mapped there.
4. The NCE face item is printed as "Cash and cash equivalents" (office wording); the LLP uses "Cash and bank balances" (office). I could not confirm which term the 2023 GN for non-corporate entities uses.
5. Interest on partners' capital: expense above profit (LLP office) or appropriation (PART office)? I have kept each office's choice. The GN treatment needs confirming.
6. LLP note numbers are not in the template's master sheet. They were inferred from the GUIDE sheet ranges (3, 4–10, 11, 12–18, 19–25). Partners' remuneration, DTA/DTL, CWIP and current investments have no note.
7. NPO: corpus donations appear both as a Corpus Fund credit (TR_EL027) and as I&E income (TR_IN013), because both are in the office tool. My understanding is that the Technical Guide credits corpus donations directly to the Corpus Fund, so TR_IN013 should probably go. The surplus is sent to "Reserves and surplus — I&E account"; the office text says "Corpus / General Fund". The TG formats themselves were not verified in S1.
8. AOP master is RWA-style (maintenance income). A business AOP or BOI needs a P&L in the PART layout. Should there be a second AOP variant?
9. Whether NPOs need a cash flow statement as well as R&P. "CF" is listed because the office tool has an optional one.
10. "Provision for dividend" (CO_EL033) is kept from the office source. Under revised AS 4, proposed dividends are not provided for; it should be retired unless it is used for declared-but-unpaid dividends.
11. DIV2 is entirely drafted (183 lines, codes IA_*). It still needs the S6 published-report check, in particular the OCI tax lines (TAX) and the treatment of FVOCI movements in cash flow (OCI lines are NONE, so the engine must strip fair-value changes out of investment movements).

## Test output

`app\.venv\Scripts\python.exe -m pytest app\tests\test_masters.py -q -p no:cacheprovider --disable-warnings`, run from the FinStruct folder:

```
.........................................................                [100%]
57 passed, 2 warnings in 0.13s
```

(The 2 warnings are FastAPI `on_event` deprecation notices raised by `conftest.py` importing `backend.main`, which another agent owns. They are not from the masters test. 57 = 1 file-presence test + 8 checks × 7 formats.)

## Crosswalk correction after review (2026-11-12)

The crosswalk entries are now objects: `old_heading`, `old_sub_heading`, `action` (`map` or `manual_review`), `target`, and `reason`. A `manual_review` entry has `target: null`, so the app must ask the user and not guess. There are 306 entries: 229 `map` and 77 `manual_review` (DIV1 7, LLP 37, PROP 12, PART 14, AOP 1, NPO 6). No master line was added.

- Review findings 1–4 are all now `manual_review`: LL_AS010/011, CO_AS001/004, CO_EX021A and LL_AS015. The new DIV1 master has no commission line, and "Commission and brokerage" (CO_PL048) is a different item. The likely home is Salaries and wages (CO_PL021), which the reason text says.
- The same pattern was found elsewhere and flagged:
  - Net-block fixed assets mapped to "at cost" or "Other" lines (NC_AS012 in LLP, PROP and PART; NC_AS013 in LLP; AO_AS009; TR_AS007).
  - Unaged receivables and creditors without an MSME split mapped to bucket lines.
  - Loans with no maturity split mapped to long-term lines (a CC/OD would land in long-term borrowings).
  - Aggregate old lines mapped to one narrow line: bank balances, investments, other income, purchases, opening and closing stock, finance costs, LLP staff costs, partners' remuneration, depreciation and amortisation, other expenses, CO_EX029 repairs, CO_EX035 audit fees, CO_IN007 profit on sale of assets, CO_EX004 excise/GST, and NPO corpus investments, programme expenses and staff costs.
  - Capital, profit and drawings lines that moved between capital and current accounts (PART NC_EL001/002/AS003, LLP NC_EL002, NPO TR_EL001).
  - The PROP NC_EL011 entry, which was null.
- Kept as `map` on purpose: PROP/PART NC_AS013 and PR_AS002 (net intangibles). Those masters have no accumulated amortisation line, so the "Intangible assets" line holds net.
- `test_masters.py` now checks the crosswalk. Every `map` target must exist in the format's master. Every `manual_review` entry must have a null target and a one-line reason. Using label heuristics, no `map` entry may send a net or aggregate old line to a gross, "Other" or ageing/MSME line. It also pins the four review findings. On a check run with the original targets restored, the heuristic flags 22 entries, including findings 1, 2 and 4. Finding 3 is a matter of meaning and is covered only by the pin.

Further points for the user's decision:

12. LL_EL030 is labelled "net of advance tax", but advance tax has its own asset line (LL_AS041), so the gross provision sits under a "net" label.
13. AOP has only one investment line, "against earmarked funds", so non-earmarked FDs go there too.
14. PART has no profit-credit or drawings line under fluctuating capital accounts.

Test: `app\.venv\Scripts\python.exe -m pytest app\tests\test_masters.py -q -p no:cacheprovider --disable-warnings` gives `65 passed, 2 warnings`.

## Second pass against ICAI guides (12-11-2026)

Prepared by tax-ca-agent. All six PDFs in `ref files/law/` were readable with pdfplumber; none was skipped. Page references are **PDF page numbers** (the page counter of the file), not the printed folio. Short names used below:

- **GN-II**: Guidance Note on Division II – Ind AS Schedule III (Revised January 2022). Printed folio = PDF page − 17.
- **GN-I**: Guidance Note on Division I – Non Ind AS Schedule III (Revised January 2022). Printed folio = PDF page − 17.
- **GN-NCE**: Guidance Note on Financial Statements of Non-Corporate Entities (August 2023). **FAQ**: FAQs on GN-NCE (August 2025). **BGM**: Background Material on Non-Corporate Entities (September 2026).
- **GN-LLP**: Guidance Note on Financial Statements of LLPs.

What changed in the files: all seven masters (schema, file names and existing codes are unchanged; no code was reused); `app/tests/test_masters.py` (`verified-icai` was added to `ORIGINS`, and the DIV2 origin rule now accepts `drafted`, `verified-icai` or `added` and still rejects `office`); and two NPO entries in the crosswalk (see decision 7). For masters other than DIV2, `origin` is left as it was (`office`/`added`), because it records provenance. Confirmation is reported in the counts below.

### Per-master counts

Before and after counts were computed by diffing the files against a pre-edit copy. For every master, before + added − removed = after.

| Master | Guide | Lines before | Confirmed unchanged | Relabelled / moved | Added | Removed | Lines after |
|---|---|---|---|---|---|---|---|
| DIV2 | GN-II | 183 | 167 | 16 | 52 | 0 | 235 |
| DIV1 | GN-I | 191 | 180 | 11 | 20 | 0 | 211 |
| LLP | GN-LLP | 149 | 143 | 6 | 16 | 0 | 165 |
| PROP | GN-NCE, BGM | 54 | 51 | 3 | 32 | 0 | 86 |
| PART | GN-NCE, BGM | 64 | 59 | 5 | 34 | 0 | 98 |
| AOP | GN-NCE, FAQ | 58 | 22 | 36 | 5 | 0 | 63 |
| NPO | FAQ, BGM (see note) | 61 | 60 | 0 | 0 | 1 | 60 |

"Relabelled / moved" means the group, heading or sub-heading changed (sometimes with order, note or cf_class). In every case the code keeps its meaning.

NPO note: FAQ Q6 (p10) says NPOs follow the ICAI Technical Guide on Accounting for NPOs, not GN-NCE. That guide is not in the folder, so the NPO layout is **not verified**. The only NPO change made is the corpus-donation point, which is answered by BGM.

### DIV2 (largest risk) — line-by-line result

- Origins are now: 159 `verified-icai`, 52 `added` and 24 `drafted`.
- All 183 original lines were checked against the face format (p172–175, p210–212), the notes (p184–200, p212–215) and the body guidance.
- The face structure matches p172–175 and the illustrative statements (p230–232, p241–242): non-current financial assets (iv) "Others" (p34), "Bank balances other than (iii)" (p173), lease liabilities (ia) (p174), held-for-sale lines (p231–232) and current tax assets/liabilities.
- Current/non-current flags were confirmed against GI 1–3 (p183). DTA/DTL are always non-current (p33). Excess tax paid that is not recoverable within 12 months is non-current (p66). Bank deposits are non-current only if remaining maturity exceeds 12 months (p57).
- Normal balances were checked line by line. None was wrong.
- **Cash-flow classes:** GN-II prescribes no cash-flow format; the cash flow follows Ind AS 7 (p171). Only the CASH boundary can be confirmed from the guide: deposits of up to 3 months' original maturity are cash equivalents, while margin money and 3–12-month deposits are "other bank balances" (p64–65). The other cf_class values were reviewed on Ind AS 7 principles but are not "verified" by this guide.

Relabels / moves (16), each with its page:

- IA_AS001 "Freehold land" → "Land" (p184; p37 para 8.1.1.6).
- IA_AS017 → "Others (specify nature)" (p185).
- IA_AS025 → "Considered good — unsecured" (p48, p51). The non-current trade receivables needed the four-way sub-classification.
- IA_AS057 "Unbilled revenue" moved from Other financial assets to Trade receivables as "Unbilled receivables (unconditional right to consideration)". GN-II puts unbilled receivables in trade receivables, with an "Unbilled" column (p54).
- IA_EL013 → "Remeasurement of defined benefit plans (separate column under Reserves and Surplus)". It is part of retained earnings or a separate R&S column, not "other items of OCI" (p89, p182).
- IA_EL017 → "Term loans — from banks"; secured/unsecured is a separate sub-classification (p90–91).
- IA_EL021, IA_EL034 → "Other loans (specify nature)" (p90, p98).
- IA_EL026, IA_EL044 → "Others (specify nature)" (p96, p100).
- IA_EL031 → "Advances (contract liabilities)" (p97).
- IA_EL046 → "Revenue received in advance (contract liabilities)" (p100).
- IA_PL004 → interest income on assets at amortised cost. Interest on amortised-cost and FVOCI assets must be shown separately (p136).
- IA_PL009 → "Other non-operating income (net of directly attributable expenses)" (p136).
- IA_PL036 ECL allowance moved from Other expenses to its own face heading "Impairment losses" (p133, Ind AS 1 para 82; illustrative P&L p241).
- IA_SE009 → "Transfer to / from retained earnings" (p69).

Added (52), grouped:

- **PPE:** bearer plants and "Others" (p184).
- **Goodwill:** accumulated impairment (gross and net reconciliation, p184, p38).
- **Intangibles:** five missing classes (p185).
- **Investments:** investment in partnership firms (p47).
- **Non-current trade receivables:** secured, SICR, credit impaired, and the ECL allowance as a single deduction (p48–53).
- **Loans:** other loans and a loan ECL allowance, non-current and current (p55–57, p65–66).
- **Other financial assets:** application money paid towards securities (p48).
- **DTA:** MAT credit entitlement grouped with DTA (p148).
- **Other non-current and current assets:** advances to related parties and non-financial security deposits (p59–60, p66–67).
- **Inventories:** loose tools (p60).
- **Current investments:** other current investments (p61).
- **Equity:** "Instruments entirely equity in nature" as a face line (p70–71, p231); debenture redemption reserve (p195); "Other items of OCI (specify nature)" (p68).
- **Non-current borrowings:** term loans from other parties, deferred payment liabilities, deposits (p90), and redeemable preference shares as borrowings (GI 9, p209).
- **Current borrowings:** loans repayable on demand from other parties, and deposits (p98).
- **Other current financial liabilities:** refundable application money, unpaid matured deposits, unpaid matured debentures (p99–100).
- **Other current liabilities:** "Other advances" (p100).
- **Revenue:** grants or donations for section 8 companies (p134).
- **Other income:** FVOCI interest (p136), net gain on sale of investments (p214(g)), share of profit from partnership firms (p137).
- **Gains and losses on derecognition** of amortised-cost financial assets as separate face lines (p133, p241).
- **Excise duty** as an expense face line (p135, p241).
- **Finance costs:** dividend on redeemable preference shares (p143–144), exchange differences treated as borrowing cost (p144–145), and interest on shortfall of advance tax (p147).
- **Other expenses:** net loss on FVTPL assets (p145–146).
- **Tax:** MAT credit grouped with deferred tax (p148).
- **OCI:** "Others (specify nature)" under A and B (p149–150).

The 24 lines still `drafted` were each checked. None is named in the guide; each is a permitted "specify nature" breakdown, or a TB-level split of a named head that the guide does not list:

- IA_AS007 Computers (a PPE "Others" class, p184).
- IA_AS055 Interest accrued on deposits and IA_AS059 Advances to suppliers ("Others", p66).
- IA_EL025 and IA_EL043 Security deposits received (OFL "Others" when a financial liability, otherwise OCL "Others", p100).
- IA_EL030 and IA_EL047 Deferred government grants ("Others" of other liabilities, p97, p100).
- IA_EL042 Employee benefits payable (OFL "Others").
- IA_PL016 Gratuity, and IA_PL024 Depreciation on right-of-use assets (p145 names PPE, investment property and intangibles only).
- IA_PL027–033, IA_PL037, IA_PL038 and IA_PL040: Other expenses items. Division II has no list of these; Note 7(c) disclosure applies (p214).
- IA_SE010–013: "Any other change (to be specified)" rows (p69).

No original DIV2 line was found to be wrong in kind, so none was removed. Right-of-use assets are kept as a separate heading; this is the Ind AS 116 option cited at p37 para 8.1.1.8. Investments are kept by Ind AS 107 measurement category; this is the grouping p45–46 permits.

### DIV1 — changes

- **Caption:** GN-I para 6.4 (p22–23) resolves the AS 3 conflict by renaming the caption "Cash and bank balances", with sub-heads "Cash and cash equivalents" and "Other bank balances". The eight cash lines now use that heading.
  - CO_AS037 "deposit accounts" → "Deposits with original maturity of more than three months (other bank balances)". It stays INVESTING.
  - CO_AS108 and CO_AS109 are marked as other bank balances (p73, p178–179).
- **Security deposits:** CO_AS022 moved from Long-term loans and advances to Other non-current assets. The 2021 amendment inserted M(ia) "Security Deposits" and omitted L(i)(b) (p173–174; body p66).
- **Borrowings:** CO_EL011 → "Term loans from other parties (including financial institutions)" (p166). CO_EL015 → "Other loans and advances (specify nature)" (p167).
- **Added (20):**
  - Loans repayable on demand from other parties (p168).
  - Four intangible classes (p172).
  - Provision for diminution in value of investments, on the BS and the P&L (p173, p61).
  - Allowances for doubtful loans and advances, long-term and short-term (p173, p179).
  - Long-term trade receivables: doubtful, and its allowance (p174–175).
  - Loose tools (p176).
  - Trade receivables "Secured, considered good / Unsecured, considered good / Doubtful" (p178).
  - Unbilled revenue in Other current assets (p74).
  - Finance cost "Applicable net loss on foreign currency" (p190–191, p114).
  - Consumption of stores and spare parts (p192, p115).
  - Auditor "for management services" (p191).
  - Prior period items (p192).

### LLP — changes

- **LL_PL043 interest on partners' capital:** moved from Partners' remuneration to Finance costs (FINANCING). GN-LLP Part II GI 3(b) (p38) and illustrative note 24 (p81) say so.
- **LL_PL040–042:** moved to their own face group "Partners' remuneration", placed after extraordinary items and before tax (item X, p36, p56).
- **LL_AS038:** → 3–12-month deposits as other bank balances (Note Q, p33; p77–78).
- **LL_AS022 security deposits:** moved to Other non-current assets (Note M, p31).
- **Added (16):**
  - Deferred payment liabilities (p26).
  - Loans repayable on demand from other parties (p27).
  - Three intangible classes (p29).
  - Investment in preference shares (p30).
  - Deposits of more than 12 months (p31).
  - Loose tools (p32).
  - Earmarked balances, and margin money / lien (p33).
  - Less: excise duty (p37).
  - Net loss on foreign currency as a finance cost (p38).
  - Consumption of stores, repairs to buildings, repairs to machinery, prior period items (p39).

### PROP and PART — changes (GN-NCE)

- **Both:**
  - NC_AS015 and NC_AS016 moved under the face caption "Cash and bank balances" (p25, p34). PR_AS109 and PT_AS109 → 3–12-month deposits as other bank balances (Note Q, p34).
  - Added lines, by note: borrowing classes (Note C, p28; Note E, p28–29); other current liability items (Note G, p29–30); short-term provision for employee benefits (Note H, p30); seven PPE classes (Note I, p30); loans and advances to related parties (Note L, p32); security deposits and deposits of more than 12 months as Other non-current assets (Note M, p32); stores and spares, and loose tools (Note O, p33); deposits up to 3 months, cheques on hand, earmarked balances and margin money (Note Q, p34); other operating revenues, dividend income and net gain on sale of investments (GI 2 and 4, p39); discontinuing operations (face XIV–XVI, p37–38).
- **PART only:**
  - PT_EX005 interest on partners' capital moved from "Appropriation of profit" to Finance costs (FINANCING). GN-NCE GI 3(b) (p39) and illustrative note 24 (p76) say so; the BGM partnership case maps it the same way (p85).
  - PT_EX004 moved to its own face group "Partners' remuneration", placed before tax (p37; BGM p86).
  - Added: excess/short tax of earlier years (illustrative p52) and tax on discontinuing operations.
- **PROP:** no tax lines were added. The BGM proprietor case confirms there is no appropriation and no salary or interest to the proprietor, and that tax paid from business funds is drawings (p39, p43).

### AOP — changes (GN-NCE applies to AOPs, BOIs and RWAs: GN-NCE p13, FAQ p7)

- **BS regrouped to the GN-NCE structure:** "Members' funds" (the wording permitted by GI 1(b), p22), then non-current and current liabilities and assets. Current/non-current classification is required (GI 1–3, p26).
  - Loans → Long-term borrowings.
  - Sundry creditors → Trade payables.
  - Tax provision → Short-term provisions.
  - Fixed assets → Property, Plant and Equipment.
  - Investments → Non-current investments.
  - Maintenance dues → Trade receivables.
  - Loans and advances and advance tax → Short-term loans and advances.
- **Earmarked funds:** kept as an additional face line inside Members' funds (additions allowed: p23; FAQ Q7, p10–11).
- **I&E headings aligned to the Part II face items:** Part II applies to an I&E account (GI 1, p39).
  - Maintenance income → Revenue from operations.
  - Salaries → Employee benefits expense.
  - Establishment (security), maintenance and administrative lines → Other expenses, note 18.
  - Depreciation → Depreciation and amortisation expense.
- **Added (5):** short-term borrowings; deposits of more than 12 months and security deposits as Other non-current assets (p32); deposits up to 3 months (CASH) and 3–12-month deposits including earmarked ones (other bank balances) (p34).
- **R&P lines:** unchanged. GN-NCE lists the balance sheet, the P&L, the cash flow statement where applicable, and notes (p15). The R&P is therefore an office supplementary statement.

### Open decisions — resolved by the PDFs

- **3. Fixed deposits.** They are **not investments**. Deposits of 3 months or less (original maturity) are cash equivalents. Deposits of 3–12 months, and earmarked or margin-money balances, are "Other bank balances". Deposits of more than 12 months are other non-current assets (non-corporate formats) or other financial assets (Ind AS).
  - Sources: GN-I p22–23 and p73; GN-NCE p32 (M(ii)) and p34 (Q(ii)); GN-LLP p31 and p33; GN-II p57 and p64–65; BGM MCQ 27 (p25).
  - Implemented as above. CO_AS037 and LL_AS038 keep their INVESTING class.
  - One exception seen: in the BGM gratuity-trust case, term deposits beyond 12 months are shown as non-current investments (p62). This is specific to an investment-holding trust.
- **4. Caption.** "Cash and bank balances" is the face caption for non-corporate entities (GN-NCE p25, p34) and LLPs (GN-LLP p23, p33). GN-I (p22–23) also requires it for DIV1. DIV2 keeps "Cash and cash equivalents" plus "Bank balances other than (iii)" (GN-II p173, p64).
- **5. Interest on partners' capital.** It is a **finance cost**, not an appropriation: GN-NCE GI 3(b) (p39) and illustrative note 24 (p76); GN-LLP GI 3(b) (p38) and note 24 (p81); BGM p85. Partners' remuneration is a separate face line X, placed before tax (GN-NCE p37; GN-LLP p36). PART and LLP are fixed.
- **7. NPO corpus donations.** Corpus donations received with a specific direction are credited directly to the Corpus Fund and are not routed through I&E (BGM MCQ 24, p24).
  - TR_IN013 has been **removed** from NPO.
  - The crosswalk entries TR_IN001 and TR_IN013 now `map` to TR_EL027 ("Add: Corpus donations received during the year"), with a reason line.
  - Caveat: FAQ Q6 (p10) sends NPOs to the NPO Technical Guide, which is not in the folder. Where the I&E surplus goes (decision 7, second half) is still open.
- **8. Business AOP.** GN-NCE covers business AOPs and BOIs with the same balance sheet and P&L. It uses "members' funds" wording (p22), "partners' remuneration — wherever applicable" (p37) and "interest on partners'/members' capital" under finance costs (p39). A business AOP therefore uses the PART layout with members' labels. The present AOP master stays RWA-style. Building the variant is a structure gap (below), and the user must decide.
- **12. LL_EL030 "net of advance tax".** The label is right. The illustrative provisions note shows "Provision for Income tax [net of advance tax of Rs __]" (GN-LLP p62; GN-NCE p58). The BGM maps the advance-tax ledger into that line (p81). The S4 engine must offset LL_AS041 into LL_EL030 and print the advance-tax amount in the label. The same applies to PART NC_EL011 against PT_AS110. See Structure gaps.
- **13. AOP fixed deposits.** Fixed deposits belong under Cash and bank balances or Other non-current assets by maturity (GN-NCE p32, p34). Lines AO_AS102–AO_AS104 were added. AO_AS010 is unchanged, because the crosswalk sends legacy "Investments – FDs / Bonds" there. The user should re-map FD ledgers away from it.

### Open decisions — not settled by the PDFs (left open)

- **1. Hide derived lines.** This is an app design question; no guide addresses it.
- **2. cf_class of capital and current accounts.** This is engine logic. The guides only prescribe the Note A movement columns: GN-NCE p27, p53–54; GN-LLP p25.
- **6. LLP note numbers.** The illustrative GN-LLP P&L numbers notes 19–26, with "Changes in inventories" as note 22 (p55). The master's P&L notes from employee benefits onwards are one lower. The office numbering was kept; the user should decide.
- **7 (second half). Destination of the NPO surplus.** The NPO Technical Guide is not available.
- **9. NPO cash flow.** Not settled for NPOs (FAQ p10). For non-corporate entities generally, AS 3 is not mandatory for MSMEs (FAQ p17; GN-NCE p20; GN-LLP p18).
- **10. Provision for dividend (CO_EL033).** Partly answered. GN-I still lists "Provision for dividend" as an example of other short-term provisions (p54). It also requires proposed dividends to be disclosed in the notes (p75; Note U, p180). The GN does not itself forbid providing a proposed dividend; that point comes from AS 4, which is not in the folder. The line is kept; the user should decide.
- **11. DIV2.** Now 159 lines are verified. The S6 published-report check is still due. GN-II allows OCI either net of tax or with one aggregate tax amount per section (p151); the master uses the aggregate option, which is compliant. The treatment of FVOCI movements in the cash flow is not addressed by GN-II (cash flow per Ind AS 7, p171).
- **14. PART fluctuating capital.** GN-NCE applies the same movement columns (capital introduced, remuneration, interest, withdrawals, share of profit) to both capital and current accounts, per partner (p27, p53–54). That is a columnar note the master cannot express, so no lines were added.

New points for the user:

- **15.** DIV1 trade receivables: Division I now requires secured / unsecured / doubtful plus a separate ageing schedule (GN-I p177–178). The old "six months" split (CO_AS033/034) applies only to non-corporate entities and LLPs (GN-NCE p33; GN-LLP p32). CO_AS120–122 were added. CO_AS033/034 are kept, because crosswalk entries map there. Decide whether to retire them.
- **16.** CO_PL031 "Bank charges and guarantee commission" sits under finance costs. GN-I treats only borrowing-related charges as other borrowing costs (p114). The BGM, however, maps "Bank charges and other borrowing costs" to finance costs (p85). It was left unchanged, because the crosswalk maps the old "Bank Charges" there.
- **17.** PROP and PART lines "Security deposits and advances" (PR_AS003/PT_AS003) combine Note M security deposits with loans and advances. Separate "Security deposits" lines now exist; re-map where the TB allows.
- **18.** AOP AO_IN012 "Sinking fund contribution" is treated as I&E income. Whether it should be credited directly to the sinking fund (as corpus is) is not settled by GN-NCE.

### Structure gaps (the presentation structure cannot express these)

1. **SOCE matrix.** GN-II's SOCE is a matrix with one column per component of other equity (p177–182, p68) and rows for "Restated balance" and "Balance at the end". It also needs a separate block for instruments entirely equity in nature (p72, p233–234). The master's SOCE is one-dimensional rows and has no instruments block.
2. **Two-dimensional classifications.** A line can carry only one dimension, so these cannot be expressed:
   - Receivables: credit quality × ageing, disputed/undisputed, with "Unbilled" and "Not due" columns (GN-II p187–188, p54; GN-I p174–178; GN-NCE p33–34).
   - Loans: related party/others × credit quality (GN-II p55–56).
   - Borrowings: class × secured/unsecured, with current and non-current portions per class (GN-II p90–91, p98–99; GN-NCE p55–56).
   - Trade payables ageing (GN-II p95, p199).
   - CWIP and intangibles-under-development ageing (GN-II p203–204).
   - Investments: measurement category × nature × relationship (GN-II p45–46); trade/other investments in Division I and non-corporate formats (GN-I p172; GN-NCE p31).
3. **Movement reconciliations.** PPE, intangibles, investment property and goodwill need movement data (additions, disposals, depreciation, impairment), not just TB balances (GN-II p184–185; GN-NCE p30).
4. **Per-partner and per-owner capital and current account note.** This is columnar (GN-NCE p27, p53–54; GN-LLP p25).
5. **Cross-side netting.** The provision for income tax must be shown net of advance tax (GN-LLP p62; GN-NCE p58), which nets a liability line against an asset line.
6. **Sub-heads within "Cash and bank balances".** The schema has no sub-group level. The renderer should treat CASH lines as "Cash and cash equivalents" and the lines marked "(other bank balances)" as the second sub-head (GN-I p23; GN-NCE p72).
7. **Debit-balance reclassification.** A cash credit account with a debit balance is shown inside cash and cash equivalents (GN-NCE p72; GN-LLP p77). This needs sign-based reclassification of a liability ledger.
8. **EPS.** EPS figures (GN-II p211–212; GN-I p190) are computed, not ledger lines. There is no statement slot for them.
9. **Regulatory deferral account balances.** GN-II requires them after sub-totals, outside current/non-current, with a P&L movement line (p104, p209, p215). Placement cannot be expressed, so no lines were added.
10. **Consolidated-only items.** Non-controlling interests, share of OCI of associates and joint ventures, and equity-method investments (GN-II p213, p216) are not covered; the masters are standalone only.
11. **Size-dependent lines.** For MSME non-corporate entities: the cash flow statement (AS 3), deferred tax (the AS 22 relaxation to current tax only) and discontinuing operations (AS 24) do not apply (FAQ p17, p19). The masters have no applicability flag, and the `statements` list cannot make "CF" conditional. GN-LLP still states the older Level II–IV wording for CF (p18).
12. **Business AOP or BOI variant.** It needs an eighth master or a variant mechanism. The file set is fixed at seven (`test_all_seven_files_present`).

### Test output after the second pass

`app\.venv\Scripts\python.exe -m pytest app\tests\test_masters.py -q -p no:cacheprovider --disable-warnings` was run after each master was edited. The final run gives `65 passed, 2 warnings`. The two warnings are the FastAPI `on_event` deprecation notices noted earlier.
