"""LLP, partnership, proprietorship, AOP and trust / NPO: statements, applicability, auditor's report and the whole pipeline.
SYNTHETIC data only."""
import csv
import os

import pytest

from tests.conftest import fresh_data_dir

# entity -> (entity_type, rows (name, code, signed balance), expectations)
CASES = {
    "LLP": ("LLP", [("Partners contribution", "LL_EL001", -500000), ("Term loan bank", "LL_EL007", -300000), ("Sundry creditors LLP", "LL_EL023", -200000),
                    ("Freehold land", "LL_AS001", 700000), ("Cash in hand", "LL_AS036", 640000), ("Sales", "LL_PL001", -1000000),
                    ("Stores consumed", "LL_PL105", 400000), ("Salary to working partners", "LL_PL040", 200000), ("Income tax current", "LL_PL046", 60000)],
            dict(profit=340000.0, total=1340000.0, pl="Statement of Profit and Loss", pbt_label="Profit before partners' remuneration and tax", pbt=600000.0)),
    "PARTNERSHIP": ("PARTNERSHIP", [("Fixed capital", "PT_EL001", -400000), ("Current accounts", "PT_EL002", -100000), ("Sundry creditors firm", "PT_EL013", -150000),
                                     ("Plant", "NC_AS012", 500000), ("Cash in hand", "NC_AS015", 480000), ("Sales", "NC_IN001", -800000),
                                     ("Administrative expenses", "NC_EX009", 300000), ("Remuneration to working partners", "PT_EX004", 120000),
                                     ("Profit transferred to partners", "PT_EX006", 50000)],
                    dict(profit=330000.0, total=980000.0, pl="Statement of Profit and Loss", pbt_label="Profit available for appropriation", pbt=380000.0)),
    "PROPRIETORSHIP": ("PROPRIETORSHIP", [("Proprietor capital", "NC_EL001", -300000), ("Sundry creditors prop", "PR_EL011", -100000), ("Plant", "NC_AS012", 250000),
                                          ("Cash in hand", "NC_AS015", 300000), ("Sales", "NC_IN001", -500000), ("Administrative expenses", "NC_EX009", 350000)],
                       dict(profit=150000.0, total=550000.0, pl="Statement of Profit and Loss", pbt_label="Profit before tax", pbt=150000.0)),
    "AOP_BOI": ("AOP_BOI", [("Members fund", "AO_EL001", -200000), ("Sundry creditors aop", "AO_EL020", -50000), ("Fixed assets at cost", "AO_AS009", 150000),
                            ("Cash in hand", "AO_AS011", 200000), ("Maintenance charges", "AO_IN001", -400000), ("Security and housekeeping", "AO_EX010", 300000)],
                dict(profit=100000.0, total=350000.0, pl="Income and Expenditure Account", pbt_label="Surplus / (deficit) before tax", pbt=100000.0)),
    "NPO": ("NPO", [("Corpus fund", "TR_EL001", -500000), ("Outstanding expenses", "TR_EL006", -40000), ("Fixed assets at cost", "TR_AS007", 400000),
                    ("Cash in hand", "TR_AS009", 170000), ("Government grants", "TR_IN010", -300000), ("General donations", "TR_IN014", -100000),
                    ("Staff salaries", "TR_EX012", 250000), ("Programme expenses", "TR_EX010", 120000)],
            dict(profit=30000.0, total=570000.0, pl="Income and Expenditure Account", pbt_label="Surplus / (deficit) before tax", pbt=30000.0)),
}


def _setup(harness, key, role="AUDIT"):
    from backend import db
    et, rows, exp = CASES[key]
    c = harness.call_as("client.create", "t", "admin", {"name": f"NC {key} Co"})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type=et, fy="2025-26", our_role=role)["eng_id"]
    ids = {}
    for name, code, fin in rows:
        tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing) VALUES (?,?,?,?,?,?)", (eng, name, "", 0, fin, fin))
        db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
        ids[name] = tid
    db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)", (eng, "TB", "SYNTHETIC_TB.csv", f"s{eng}", 1, len(rows)))
    return eng, ids, exp


def _row(out, stmt, label):
    return next(r for r in out["statements"][stmt]["rows"] if r["label"] == label)


@pytest.mark.parametrize("key", list(CASES))
def test_statements_for_each_entity_family(key):
    with fresh_data_dir():
        from backend import harness
        eng, _, exp = _setup(harness, key)
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        assert not out["blocked"], out.get("reasons")
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        assert out["statements"]["PL"]["title"] == exp["pl"]
        assert _row(out, "BS", "Total assets")["amount"] == exp["total"] == _row(out, "BS", "Total equity and liabilities")["amount"]
        final = "Surplus / (deficit) for the year" if "Income" in exp["pl"] else "Profit for the year"
        assert _row(out, "PL", final)["amount"] == exp["profit"]
        assert _row(out, "PL", exp["pbt_label"])["amount"] == exp["pbt"]
        assert all(n["total"] == n["face"] for n in out["notes"])


def test_partnership_appropriation_and_cash_flow_reconcile():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids, _ = _setup(harness, "PARTNERSHIP")
        py = {"Fixed capital": -400000, "Current accounts": -60000, "Sundry creditors firm": -100000, "Plant": 450000, "Cash in hand": 420000,
              "Sales": -700000, "Administrative expenses": 250000, "Remuneration to working partners": 100000, "Profit transferred to partners": 40000}
        for n, v in py.items():
            db.x("UPDATE tb_line SET py_final=? WHERE eng_id=? AND ledger_name=?", (v, eng, n))
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        cf = out["statements"]["CF"]["rows"]
        assert any(r["label"].startswith("Appropriations of profit") for r in cf)
        assert next(r for r in cf if r["label"].startswith("Cash and cash equivalents at the end"))["amount"] == 480000.0


def test_adverse_balance_gate_applies_to_every_family():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids, _ = _setup(harness, "NPO")
        db.x("UPDATE tb_line SET final_closing=-170000 WHERE id=?", (ids["Cash in hand"],))      # cash in credit
        db.x("UPDATE tb_line SET final_closing=final_closing+340000 WHERE id=?", (ids["Corpus fund"],))
        r = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        assert r["blocked"] and any("opposite" in x for x in r["reasons"])


def test_applicability_for_llp_nce_and_npo():
    with fresh_data_dir():
        from backend import harness
        eng, _, _ = _setup(harness, "LLP")

        def run():
            return {d["name"]: d for d in harness.call_as("applicability.run", "u", "maker", {"eng_id": eng})["decisions"]}
        assert run()["size_class"]["result"] is None and "turnover_prev_year" in run()["size_class"]["missing"]
        for k, v in dict(is_listed=False, is_bank_or_insurance=False, holding_or_subsidiary_of_larger=False, turnover_prev_year=300000000,
                         max_borrowings_any=30000000, partners_contribution=3000000).items():
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "synthetic"})
        d = run()
        assert d["size_class"]["result"] == "Level III" and d["cash_flow_required"]["result"] is False and d["audit_required"]["result"] is True
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "partners_contribution", "value": 2000000, "evidence": "synthetic"})
        assert run()["audit_required"]["result"] is False                                    # contribution within Rs 25 lakh: exempt
        harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": "turnover_prev_year", "value": 3000000000, "evidence": "synthetic"})
        d = run()
        assert d["size_class"]["result"] == "Level I" and d["cash_flow_required"]["result"] is True
    with fresh_data_dir():
        from backend import harness
        eng, _, _ = _setup(harness, "PARTNERSHIP")
        for k, v in dict(is_listed=False, is_bank_or_insurance=False, holding_or_subsidiary_of_larger=False, turnover_prev_year=2000000000, max_borrowings_any=600000000).items():
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "synthetic"})
        d = {x["name"]: x for x in harness.call_as("applicability.run", "u", "maker", {"eng_id": eng})["decisions"]}
        assert d["size_class"]["result"] == "Large" and d["cash_flow_required"]["result"] is True        # borrowings above Rs 50 crore
    with fresh_data_dir():
        from backend import harness
        eng, _, _ = _setup(harness, "NPO")
        d = {x["name"]: x for x in harness.call_as("applicability.run", "u", "maker", {"eng_id": eng})["decisions"]}
        assert d["size_class"]["result"] == "Technical Guide formats" and d["cash_flow_required"]["result"] is None


def test_auditor_report_for_other_entities_has_no_companies_act_paragraphs_and_no_board_report():
    with fresh_data_dir():
        from backend import harness
        eng, _, _ = _setup(harness, "LLP")
        harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        t = harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})["text"]
        assert "To the Partners of NC LLP Co" in t and "Report on the Audit of the Financial Statements" in t
        for banned in ("CARO", "Rule 11", "section 143(3)", "Annexure A", "Companies (Auditor"):
            assert banned not in t, banned
        assert "<!--" not in t and "DRAFT FOR THE SIGNING AUDITOR" in t
        for name in ("reports.board_draft", "reports.agm_draft"):
            with pytest.raises(ValueError):
                harness.call_as(name, "u", "maker", {"eng_id": eng})
    with fresh_data_dir():
        from backend import harness
        eng, _, _ = _setup(harness, "NPO", role="COMPILATION")
        harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        with pytest.raises(ValueError):
            harness.call_as("reports.auditor_draft", "u", "maker", {"eng_id": eng})


def test_llp_end_to_end_pack_with_exports_and_rollover(tmp_path, monkeypatch):
    with fresh_data_dir():
        from backend import db, harness
        from tests import test_agents as ta
        from tests.test_fixedassets import A
        et, rows, exp = CASES["LLP"]
        monkeypatch.setattr(ta, "KNOWN", {n: c for n, c, _ in rows})
        monkeypatch.setitem(ta.FACTS, "partners_contribution", 3000000)
        monkeypatch.setitem(ta.FACTS, "holding_or_subsidiary_of_larger", False)
        c = harness.call_as("client.create", "t", "admin", {"name": "LLP Acceptance"})
        eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="LLP", fy="2025-26", our_role="AUDIT")["eng_id"]
        d = tmp_path / "in"
        d.mkdir()
        with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(["Ledger", "Final Closing CY"])
            for n, _, v in rows:
                w.writerow([n, v])
        harness.call_as("fa.save_asset", "u", "maker", {"eng_id": eng, "asset": A(description="Land", cost_open=700000, method="NONE", life_years=0)})
        r = ta._drive(harness, eng, str(d))
        assert r["complete"], r
        docs = {x["doc_type"] for x in db.q("SELECT doc_type FROM document WHERE eng_id=?", (eng,))}
        assert docs == {"AUDITOR_REPORT"}                                                    # no Board's report or AGM notice for an LLP
        harness.call_as("finish.signoff", "d", "checker", {"eng_id": eng})
        for fmt in ("xlsx", "docx", "pdf"):
            assert os.path.getsize(harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": fmt})["path"]) > 2000
        assert harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})["fy"] == "2026-27"
