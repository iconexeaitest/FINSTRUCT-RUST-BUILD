"""EPS (AS 20 for Division I, Ind AS 33 for Division II) on the face of the P&L and in its note. SYNTHETIC data only.

Expected figures are worked by hand in the comments; the profit for the year comes from tests/test_statements.py
(DIV1_TB: income 20,00,000 - expenses 12,00,000 - tax 1,20,000 = 6,80,000).
"""
from backend import eps, taxcomp  # noqa: F401 - importing registers the eps.* and tax.* tools
from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_TB, DIV2_TB, _setup

# Prior-year column for DIV1_TB (signed, Dr +). Balances: liabilities -12,20,000; assets +17,70,000; P&L -5,50,000 => 0.
# Prior-year profit = 15,00,000 - 4,00,000 - 5,00,000 - 50,000 = 5,50,000.
PY = {"Equity share capital": -500000, "General reserve": -120000, "Term loan - bank": -400000, "Sundry creditors": -200000,
      "Freehold land": 900000, "Plant and machinery": 600000, "Accumulated depreciation": -50000,
      "Closing stock - finished goods": 100000, "Sundry debtors": 200000, "Cash in hand": 20000, "Sales": -1500000,
      "Salaries": 400000, "Office expenses": 500000, "Income tax - current": 50000}


def _fact(harness, eng, key, value):
    harness.call_as("applicability.set_fact", "tester", "maker", {"eng_id": eng, "key": key, "value": value, "evidence": "Register of members"})


def _gen(harness, eng):
    return harness.call_as("statements.generate", "tester", "maker", {"eng_id": eng})


def _eps_rows(out):
    rows = out["statements"]["PL"]["rows"]
    return {r["label"]: r for r in rows if r["label"] in ("Basic (Rs)", "Diluted (Rs)")}, rows


def test_eps_blank_and_gap_when_share_facts_missing():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        out = _gen(harness, eng)
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        eps_rows, rows = _eps_rows(out)
        assert eps_rows["Basic (Rs)"]["amount"] is None          # blank, never 0
        assert eps_rows["Diluted (Rs)"]["amount"] is None
        assert any("weighted average number of equity shares" in g for g in out["gaps"])
        assert any("Face value" in g for g in out["gaps"])
        assert not any("EPS is not produced" in w for w in out["warnings"])
        note = next(n for n in out["notes"] if n.get("kind") == "eps")
        assert note["total"] is None and note["title"] == "Earnings per share (AS 20)"


def test_eps_basic_and_diluted_div1():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        _fact(harness, eng, "eps_weighted_shares_basic", 50000)
        _fact(harness, eng, "eps_dilutive_potential_shares", 10000)
        _fact(harness, eng, "eps_preference_dividend", 20000)
        _fact(harness, eng, "eps_face_value", 10)
        out = _gen(harness, eng)
        eps_rows, rows = _eps_rows(out)
        # basic = (6,80,000 - 20,000) / 50,000 = 6,60,000 / 50,000 = 13.20
        assert eps_rows["Basic (Rs)"]["amount"] == 13.20
        # diluted = 6,60,000 / (50,000 + 10,000) = 11.00
        assert eps_rows["Diluted (Rs)"]["amount"] == 11.00
        assert any(r["label"] == "Earnings per equity share (face value Rs 10.00 each)" for r in rows)
        note = next(n for n in out["notes"] if n.get("kind") == "eps")
        by = {r["label"]: r["amount"] for r in note["rows"]}
        assert by["Profit used for basic EPS"] == 660000.0
        assert by["Weighted average number of equity shares (diluted)"] == 60000.0
        assert eps_rows["Basic (Rs)"]["note"] == note["no"]
        assert out["gaps"] == []
        assert out["ties_ok"]


def test_eps_units_do_not_scale_eps():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        _fact(harness, eng, "eps_weighted_shares_basic", 50000)
        _fact(harness, eng, "eps_dilutive_potential_shares", 0)
        out = harness.call_as("statements.generate", "tester", "maker", {"eng_id": eng, "units": "lakhs"})
        eps_rows, _ = _eps_rows(out)
        assert eps_rows["Basic (Rs)"]["amount"] == 13.60          # 6,80,000 / 50,000, in rupees even when statements are in lakhs
        assert eps_rows["Diluted (Rs)"]["amount"] == 13.60


def test_antidilutive_potential_shares_are_ignored():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        _fact(harness, eng, "eps_weighted_shares_basic", 50000)
        _fact(harness, eng, "eps_dilutive_potential_shares", 10000)
        _fact(harness, eng, "eps_dilutive_profit_adjustment", 300000)
        out = _gen(harness, eng)
        eps_rows, _ = _eps_rows(out)
        # basic 6,80,000 / 50,000 = 13.60; diluted would be 9,80,000 / 60,000 = 16.33 > basic => antidilutive => 13.60
        assert eps_rows["Basic (Rs)"]["amount"] == 13.60
        assert eps_rows["Diluted (Rs)"]["amount"] == 13.60
        assert any("antidilutive" in w for w in out["warnings"])


def test_eps_prior_year_column():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = _setup(harness, DIV1_TB, "DIV1")
        for name, v in PY.items():
            db.x("UPDATE tb_line SET py_final=? WHERE id=?", (v, ids[name]))
        _fact(harness, eng, "eps_weighted_shares_basic", 50000)
        _fact(harness, eng, "eps_dilutive_potential_shares", 0)
        out = _gen(harness, eng)
        eps_rows, _ = _eps_rows(out)
        assert eps_rows["Basic (Rs)"]["py_amount"] is None       # PY share facts missing: blank, with a gap
        assert any(g.startswith("Prior year") for g in out["gaps"])
        _fact(harness, eng, "eps_weighted_shares_basic_py", 50000)
        _fact(harness, eng, "eps_dilutive_potential_shares_py", 0)
        out = _gen(harness, eng)
        eps_rows, _ = _eps_rows(out)
        # PY basic = 5,50,000 / 50,000 = 11.00; CY 13.60
        assert eps_rows["Basic (Rs)"]["py_amount"] == 11.00
        assert eps_rows["Diluted (Rs)"]["py_amount"] == 11.00
        assert eps_rows["Basic (Rs)"]["amount"] == 13.60


def test_eps_div2_uses_ind_as_33():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        _fact(harness, eng, "eps_weighted_shares_basic", 40000)
        _fact(harness, eng, "eps_dilutive_potential_shares", 0)
        out = _gen(harness, eng)
        # DIV2_TB profit: 20,00,000 - 12,00,000 - 1,00,000 = 7,00,000 (OCI is not in EPS); 7,00,000 / 40,000 = 17.50
        eps_rows, _ = _eps_rows(out)
        assert eps_rows["Basic (Rs)"]["amount"] == 17.50
        assert next(n for n in out["notes"] if n.get("kind") == "eps")["title"] == "Earnings per share (Ind AS 33)"
        r = harness.call_as("eps.compute", "tester", "agent", {"eng_id": eng})
        assert r["total"] == 17.50


def test_non_company_has_no_eps():
    from tests.test_noncorporate import _setup as nc_setup
    with fresh_data_dir():
        from backend import harness
        eng, _, _ = nc_setup(harness, "LLP")
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        assert not any(r["label"] in ("Basic (Rs)", "Diluted (Rs)") for r in out["statements"]["PL"]["rows"])
        assert "gaps" not in out
