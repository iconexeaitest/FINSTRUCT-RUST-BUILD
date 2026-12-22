# FinStruct 2 — production beta 1 plan (08-12-2026)

Order: plan → execute → test → output. Harness: Coordinator (this session) → Workers (code-agent / research-agent, one owner per file) → independent Verifier (outputs + sources only, scores 1–5, ship ≥ 4, max 2 loops).

## Wave A (parallel)
| Worker | Owns | Delivers |
|---|---|---|
| W1 code-agent | `xl_linked.py`, `test-reports/linked_xlsx_check.csv` | Verifier loop-1 fixes 1–10 (CFS OCI→operating, lease non-cash block to 19.42/(6.97)/(25.25), PY_Inputs for PY CFS + SOCE openings, EBITDA, signatories from source, FRN auditor side, widths/print areas, Misc split, notes cleanup). **Output styles**: `style=` presets `big4` (default: no fills, thin rules, Arial 9, hairline totals), `classic_gas`, `minimal`; grid / font / border overrides. PNG sample per preset. |
| W2 code-agent | `word_reports.py`, new `opinion.py`, `test-reports/outputs/reports_check.md` | Word loop-1 fixes (CARO vii(a), i(b), iii(b), xi(b), xvi(d), KAM inventory, BR PY table, scrutiniser, Reg 36(3) annexure, Maternity Benefit, Annexures I–III, page refs). Board's report as styled docx (Heading 1–3 styles, auto TOC field). **Opinion engine**: FS metrics → triggers (net-worth negative / declining trend, going concern indicators, losses, defaults, CARO triggers) → proposed opinion type + EoM / Other Matter; user-defined rules; free-text "mild" qualifier in the opinion paragraph; BR comments on any modification (s.134(3)(f)). Proposal only — a person confirms. |
| W4 research-agent | `live-test/synthetic/`, `plan/market-comparison.md` | Market comparison (named tools, sourced, dated) + differentiators. Synthetic TB + facts + answer key for DIV1, DIV2, LLP, PART, PROP, AOP, NPO modelled on public cases (source cited per case, figures synthetic and labelled so). |

## Wave B (parallel with A; disjoint files)
| W3 code-agent | `main.py`, `frontend/`, `statements.py`, `rp.py`, `client.py`, `fixedassets.py`, `settings.py`, new `ai_corner.py` |
|---|---|
| R&P only for non-company entities. CFS optional/mandatory from client master (exempt class flag). Client-master output-style fields passed to `xl_linked.build_linked_workbook(style=...)`. Depreciation section: TB is the single source; FA register / schedule routes from TB codes only, with a TB-vs-schedule tie. Reporting workflow screen FS → IAR (opinion proposal + rules + mild comment) → BR. AI corner: provider-agnostic (Anthropic / OpenAI-compatible / local endpoint), key in vault, masking + "what was sent" log, never writes to the books. Default first-run admin (documented, forced change at first login). |

## Test and verify
Full pytest green (≥ 435 + new). Independent verifier re-scores loop-1 deliverables and beta-1 features. reviewer-agent on the diff; browser-agent drives all seven synthetic entities + ITFL end to end and screenshots each stage.

## Output
`output_run_2026-12-08\` 1_input / 2_process_files / 3_process_reports / 4_output_files; Word test-run report (screenshot per stage, summary per non-working aspect); HTML summary; `dist\make_docs.py` user guide; README with initial login; rebuilt installer and app installed on this PC; guardrail + agent conformance check.
