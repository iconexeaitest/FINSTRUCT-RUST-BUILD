"""Regression tests for the reviewer findings on the non-company entities (13-11-2026). SYNTHETIC data only."""
import pytest

from tests.conftest import fresh_data_dir


def mk(harness, et, rows, py=None, role="AUDIT", name="NCE Review"):
    from backend import db
    c = harness.call_as("client.create", "t", "admin", {"name": name})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type=et, fy="2025-26", our_role=role)["eng_id"]
    ids = {}
    for n, code, fin in rows:
        tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing, py_final) VALUES (?,?,?,?,?,?,?)",
                   (eng, n, "", 0, fin, fin, (py or {}).get(n)))
        db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
        ids[n] = tid
    return eng, ids


def gen(harness, eng):
    return harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})


def row(out, stmt, label):
    return next(r for r in out["statements"][stmt]["rows"] if r["label"] == label)


def test_drawings_can_exceed_opening_capital_without_a_false_block():
    with fresh_data_dir():
        from backend import harness
        # capital 100,000 Cr, drawings 150,000 Dr, profit 200,000: closing capital is 150,000 Cr
        eng, _ = mk(harness, "PROPRIETORSHIP", [("Capital", "NC_EL001", -100000), ("Drawings", "NC_AS003", 150000), ("Plant", "NC_AS012", 100000),
                                                ("Cash", "NC_AS015", 50000), ("Sales", "NC_IN001", -500000), ("Admin", "NC_EX009", 300000)])
        out = gen(harness, eng)
        assert not out["blocked"], out.get("reasons")


def test_a_loss_making_llp_with_a_debit_current_account_passes_in_both_years():
    with fresh_data_dir():
        from backend import harness
        rows = [("Contribution", "LL_EL001", -500000), ("Loan", "LL_EL007", -400000), ("Land", "LL_AS001", 450000), ("Cash", "LL_AS036", 450000),
                ("Sales", "LL_PL001", -200000), ("Stores", "LL_PL105", 500000)]
        # assets 900,000 = contribution 500,000 + loan 400,000 + result (-300,000) + current account 300,000 (Cr): set the current account in Cr
        rows[0] = ("Contribution", "LL_EL001", -500000)
        rows += [("Current account", "LL_EL002", -300000)]
        py = {n: v for n, _, v in rows}
        eng, _ = mk(harness, "LLP", rows, py=py)
        out = gen(harness, eng)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        assert next(t for t in out["tie_outs"] if t["name"] == "py_no_adverse")["ok"]


def test_aop_members_fund_movement_reaches_the_cash_flow():
    with fresh_data_dir():
        from backend import harness
        rows = [("Members fund", "AO_EL001", -300000), ("Creditors", "AO_EL020", -50000), ("Fixed assets", "AO_AS009", 150000), ("Cash", "AO_AS011", 300000),
                ("Income", "AO_IN001", -400000), ("Expenses", "AO_EX010", 300000)]
        py = {"Members fund": -200000, "Creditors": -50000, "Fixed assets": 150000, "Cash": 200000, "Income": -400000, "Expenses": 300000}
        eng, _ = mk(harness, "AOP_BOI", rows, py=py)
        out = gen(harness, eng)
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        assert next(r for r in out["statements"]["CF"]["rows"] if r["label"].startswith("Cash and cash equivalents at the end"))["amount"] == 300000.0


def test_section_144_finding_is_for_companies_only():
    with fresh_data_dir():
        from backend import harness
        eng, _ = mk(harness, "LLP", [("Contribution", "LL_EL001", -500000), ("Land", "LL_AS001", 500000)], role="AUDIT_WITH_DRAFTING")
        from backend import db
        r = harness.call_as("agent.run", "bot", "agent", {"eng_id": eng, "graph_name": "audit_report"})
        assert not any(f["code"] == "s144_note" for f in r["findings"])


def test_a_generic_holding_subsidiary_fact_does_not_force_the_top_size_class():
    with fresh_data_dir():
        from backend import harness
        eng, _ = mk(harness, "PARTNERSHIP", [("Capital", "PT_EL001", -100000), ("Cash", "NC_AS015", 100000)])
        for k, v in dict(is_listed=False, is_bank_or_insurance=False, holding_or_subsidiary=True, holding_or_subsidiary_of_larger=False,
                         turnover_prev_year=10000000, max_borrowings_any=1000).items():
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "synthetic"})
        d = {x["name"]: x for x in harness.call_as("applicability.run", "u", "maker", {"eng_id": eng})["decisions"]}
        assert d["size_class"]["result"] == "MSME"
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "holding_or_subsidiary_of_larger", "value": True, "evidence": "synthetic"})
        d = {x["name"]: x for x in harness.call_as("applicability.run", "u", "maker", {"eng_id": eng})["decisions"]}
        assert d["size_class"]["result"] == "Large"


def test_receipts_and_payments_lines_are_never_offered_or_proposed():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = mk(harness, "NPO", [("Donations received", "TR_IN014", -100000), ("Cash", "TR_AS009", 100000)])
        db.x("DELETE FROM mapping WHERE eng_id=?", (eng,))
        harness.call_as("mapping.propose_all", "u", "maker", {"eng_id": eng})
        lst = harness.call_as("mapping.list", "u", "maker", {"eng_id": eng})
        assert not any(".RP" in l["code"] or "_RP" in l["code"] for l in lst["lines"])
        assert not any(r["code"] and "_RP" in r["code"] for r in lst["rows"])


def test_npo_register_with_intangibles_ties_to_the_single_fixed_assets_line():
    with fresh_data_dir():
        from backend import harness
        from tests.test_fixedassets import A
        eng, _ = mk(harness, "NPO", [("Corpus", "TR_EL001", -400000), ("Fixed assets", "TR_AS007", 400000)])
        harness.call_as("fa.save_asset", "u", "maker", {"eng_id": eng, "asset": A(description="Building", cost_open=300000, method="NONE", life_years=0)})
        harness.call_as("fa.save_asset", "u", "maker", {"eng_id": eng, "asset": A(kind="INTANGIBLE", description="Software", cost_open=100000, method="NONE", life_years=0, residual_pct=0)})
        out = gen(harness, eng)
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]


def test_aop_tax_is_below_the_before_tax_subtotal():
    with fresh_data_dir():
        from backend import db, harness, masters_loader
        tax = next(l["code"] for l in masters_loader.master_lines("AOP") if l["heading"] == "Tax expense")
        eng, _ = mk(harness, "AOP_BOI", [("Fund", "AO_EL001", -120000), ("Fixed assets", "AO_AS009", 100000), ("Cash", "AO_AS011", 120000),
                                          ("Income", "AO_IN001", -400000), ("Expenses", "AO_EX010", 280000), ("Tax", tax, 20000)])
        out = gen(harness, eng)
        assert out["ties_ok"]
        assert row(out, "PL", "Surplus / (deficit) before tax")["amount"] == 120000.0
        assert row(out, "PL", "Surplus / (deficit) for the year")["amount"] == 100000.0
