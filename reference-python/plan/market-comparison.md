# FinStruct 2 - market comparison (Indian financial statement preparation / audit tools)

Accessed 2026-12-08 via web search and page fetch. Vendor pages are self-reported marketing; nothing here was tested hands-on. Anything I could not confirm is marked [UNVERIFIED]. No tool was found that I could not name; none is invented.

## Comparison

| Tool | What it does (as published) | Price (public) | Source |
|---|---|---|---|
| AssureAI (Bengaluru; exists, confirmed) | Cloud audit-automation suite for CA firms. Tally import, OB validation, rule-based ledger auto-mapping, ageing and ratio reports, audit sampling, 3CD annexure, financial statements with notes, multi-division consolidation, engagement workflow. Release notes (2022, Jun 2025, Jul 2026) show revised Schedule III statements, draft vs final with signatories, stale sub-schedule flags, PDF/Word/Excel export, and a new Non-Corporate/NPO format (NPO funds schedule "upcoming"). ICAI lists it at discounted rates for members. | Standard Rs 49,999 + GST; Premium Rs 74,999 + GST (Techjockey listing; vendor says price depends on users and deployment). Period (annual?) not stated [UNVERIFIED]. | techjockey.com/detail/assureai; assureai.productfruits.help (release notes, Jul 2026); ICAI listing bs.icai.org/?p=2818 |
| TallyPrime Schedule III add-on (Division I) and NCE add-on | Excel-based add-on: export TB from Tally, ledgers mostly pre-mapped, complete notes, produce Schedule III Division I statements in PDF/Excel. Separate add-on for non-corporate entities per ICAI guidance. Needs TallyPrime 7.1+, active TSS, Excel 2016+. Does not combine multiple companies. Prior-year comparatives are awkward if PY is a separate Tally company. Division II (Ind AS) not covered per the pages read. | Not stated on pages read; sits behind TSS subscription [UNVERIFIED] | help.tallysolutions.com/prepare-fs-for-schedule-iii-for-division-i/; tallysolutions.com/smart-moves/expert-insights/trial-balance-to-schedule-iii-financial-statements/ |
| finrep.ai | Ind AS Division II statements: BS, P&L with OCI, SOCE, cash flow, notes; per-entity rounding scale; AI note adaptation; disclosure-checklist agent; roll-forward. Claims SOC 2 Type II and ISO 27001. Cloud. | Not published; free trial offered | finrep.ai/products/financial-statements-automation/ind-as-schedule-iii-statements |
| Black Horse (ICAI-listed) | Listing says: Schedule 3 automation tool for non-Ind AS entities, a non-corporate balance sheet tool, input from Tally or Excel TB. Brochure text could not be read by my fetch. | [UNVERIFIED] | ai.icai.org (Black Horse Brochure 2024, PDF); search snippet only |
| Schedule III Balance Sheet Builder (TaxGuru) | Non-Ind AS balance sheet and statements tool importing Tally ledger balances. Vendor and terms not checked. | [UNVERIFIED] | taxguru.in listing (search result only) |
| Winman CA-ERP | CA office suite incl. income tax, balance sheet and audit report modules. Schedule III output not confirmed. | One Rs 14,830 figure on a third-party page, garbled; [UNVERIFIED] | winmansoftware.com; freedom251.com/apps/winman/ |
| CaseWare Working Papers | Audit engagement platform, includes financial statement builds. No India Schedule III support found. | Quote-only | caseware.com/sg/products/working-papers/; enterprisedna.co/omni/instead-of/caseware/pricing |
| Saral, Spectrum, Computax, Zoho Books | Searched; I found no Schedule III statement-generation module for these. | n/a | no source; do not claim either way |

## Reading the market

- Cloud tools (AssureAI, finrep.ai) win on workflow and AI; FinStruct's edge is that client TBs never leave the CA's PC.
- Tally add-on is the incumbent for Division I, but needs Tally data and TSS; it covers fewer entity types.
- No tool I found covers all seven entity types plus auditor's report, CARO and Board's report from one TB. That is a claim about what I found, not a market-wide fact.

## Differentiators FinStruct can claim or should add

1. **Claim: local-only.** TB, notes and report never leave the PC; no subscription cloud, no per-user fee. (AssureAI, finrep.ai are cloud.)
2. **Claim: seven entity types from one mapped TB** (Div I, Div II, LLP, partnership, proprietorship, AOP, trust/NPO) with a Ref-code template per type.
3. **Claim: the full reporting chain**, statements, notes, cash flow, auditor's report, CARO, Board's report, with the opinion proposal left for a person to confirm.
4. **Claim: tool-agnostic input.** Any Excel/CSV TB, not tied to Tally or TSS.
5. **Claim: linked Excel output** with formulas and selectable output styles (big4, classic, minimal).
6. **Add: Tally XML/CSV import** to close the gap with AssureAI and Tally add-on.
7. **Add: roll-forward and signed-version lock** (finrep.ai and AssureAI have these), plus an audit trail of mapping changes.
8. **Add: stale-schedule flags and a ratio check** (AssureAI has them), and a published price list, since most rivals hide pricing.
