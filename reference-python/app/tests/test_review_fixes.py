"""Regression tests for the reviewer findings on S3-S7 (13-11-2026)."""
import copy

import pytest

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_PY, DIV1_TB, _add_py, _gen, _setup
from tests.test_reports import SMALL, _eng, _facts


def test_heading_that_nets_adverse_after_contra_lines_is_blocked():
    with fresh_data_dir():
        from backend import harness
        # accumulated depreciation 2,000,000 against gross cost 1,500,000: every ledger is normal, the heading is not
        rows = [(n, c, (-2000000 if n == "Accumulated depreciation" else (1950000 if n == "Cash in hand" else f)), o) for n, c, f, o in DIV1_TB]
        eng, _ = _setup(harness, rows, "DIV1")
        g = harness.call_as("statements.gate", "t", "maker", {"eng_id": eng})
        assert g["tb"]["balanced"] and g["adverse_open"] == 0
        assert not g["ok"] and any("after contra" in x["label"] for x in g["adverse_lines"])
        assert _gen(harness, eng)["blocked"]


def test_prior_year_that_nets_wrong_fails_a_tie_out():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        py = dict(DIV1_PY, **{"Sundry debtors": -30000, "Cash in hand": 260000})
        _add_py(eng, py)
        out = _gen(harness, eng)
        t = next(x for x in out["tie_outs"] if x["name"] == "py_no_adverse")
        assert not t["ok"] and not out["ties_ok"]


def test_layout_with_a_wrong_op_is_rejected():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        spec = harness.call_as("layout.starter", "t", "maker", {"eng_id": eng})["spec"]
        for it in spec["statements"]["PL"]:
            if it["type"] == "line" and it["label"] == "Employee benefits expense":
                it["op"] = "+"
        with pytest.raises(ValueError):
            harness.call_as("layout.save", "t", "maker", {"eng_id": eng, "name": "Bad", "spec": spec})


def test_reports_refuse_stale_statements():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _facts(harness, eng, SMALL)
        _gen(harness, eng)
        ok = harness.call_as("reports.board_draft", "t", "maker", {"eng_id": eng})
        assert "680,000.00" in ok["text"]
        harness.call_as("adjust.post", "t", "maker", {"eng_id": eng, "narration": "Extra expense", "lines": [
            {"ledger_name": "Salaries", "debit": 150000}, {"ledger_name": "Cash in hand", "credit": 150000}]})
        stale = harness.call_as("reports.board_draft", "t", "maker", {"eng_id": eng})
        assert "680,000.00" not in stale["text"] and any("generate again" in m for m in stale["missing"])


def test_wdv_with_nil_residual_rejected_and_block_without_saved_row_still_computed():
    with fresh_data_dir():
        from backend import fixedassets, harness
        with pytest.raises(ValueError):
            fixedassets._check(dict(kind="INTANGIBLE", description="x", method="WDV", residual_pct=0, life_years=5))
        with pytest.raises(ValueError):
            fixedassets._check(dict(kind="PPE", description="x", cost_open="12,0x0", life_years=5))
        with pytest.raises(ValueError):
            fixedassets._check(dict(kind="PPE", description="x", cost_open="inf", life_years=5))
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        harness.call_as("fa.save_asset", "t", "maker", {"eng_id": eng, "asset": dict(
            description="New plant", add_cost=100000, add_date="2025-06-01", life_years=15, residual_pct=5, method="SLM",
            it_rate_key="plant_machinery_general")})
        out = harness.call_as("fa.compute", "t", "maker", {"eng_id": eng})
        assert out["tax_depreciation"] == 15000.0 and out["blocks"][0]["wdv_open"] == 0.0


def test_negative_reserves_allowed_and_small_company_not_decided_before_effective_date():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _facts(harness, eng, dict(SMALL, reserves_surplus=-150000))
        with pytest.raises(ValueError):
            harness.call_as("applicability.set_fact", "t", "maker", {"eng_id": eng, "key": "paid_up_capital", "value": "nan", "evidence": "abc"})
        d = {x["name"]: x for x in harness.call_as("applicability.run", "t", "maker", {"eng_id": eng})["decisions"]}
        assert d["small_company"]["result"] is True          # FY 2025-26 ends after 1 Dec 2025
    with fresh_data_dir():
        from backend import db, harness
        eng = _eng(harness)
        db.x("UPDATE engagement SET fy='2024-25' WHERE id=?", (eng,))
        _facts(harness, eng, SMALL)
        d = {x["name"]: x for x in harness.call_as("applicability.run", "t", "maker", {"eng_id": eng})["decisions"]}
        assert d["small_company"]["result"] is None and "not loaded" in d["small_company"]["why"]


def test_agm_gap_uses_calendar_months_and_triage_survives_a_recheck():
    with fresh_data_dir():
        from backend import db, harness
        eng = _eng(harness)
        _facts(harness, eng, dict(SMALL, previous_agm_date="2024-02-29", agm_date="2025-05-30", board_approval_date="2025-05-01", report_date="2025-05-02"))
        codes = {x["code"] for x in harness.call_as("reports.check_dates", "t", "maker", {"eng_id": eng})["findings"]}
        assert "agm_gap" in codes
        db.x("UPDATE finding SET status='resolved', remark='client confirmed' WHERE eng_id=? AND code='agm_gap'", (eng,))
        harness.call_as("reports.check_dates", "t", "agent", {"eng_id": eng})
        f = db.q1("SELECT status, remark FROM finding WHERE eng_id=? AND code='agm_gap'", (eng,))
        assert f["status"] == "resolved" and f["remark"] == "client confirmed"


def test_cash_flow_classifies_each_line_not_the_first_line_of_a_heading():
    with fresh_data_dir():
        from backend import harness, masters_loader
        # a deposit with more than 12 months maturity sits in the 'Cash and bank balances' heading but is an investing line
        dep = next(ln for ln in masters_loader.master_lines("DIV1") if ln["sub_heading"].startswith("Deposits with original maturity of more"))
        eng, ids = _setup(harness, DIV1_TB + [("Fixed deposit", dep["code"], 30000, 0)], "DIV1")
        # keep the TB balanced: take 30,000 out of cash and put it in the deposit in the current year only
        from backend import db
        db.x("UPDATE tb_line SET final_closing=final_closing-30000 WHERE id=?", (ids["Cash in hand"],))
        py = dict(DIV1_PY, **{"Fixed deposit": 0})
        _add_py(eng, py)
        db.x("UPDATE tb_line SET py_final=0 WHERE eng_id=? AND ledger_name='Fixed deposit'", (eng,))
        out = _gen(harness, eng)
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
