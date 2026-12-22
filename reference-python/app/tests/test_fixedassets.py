"""S4: Schedule II and income-tax block depreciation reproduce hand-computed figures; validation; posting; tie to the BS."""
from decimal import Decimal

import pytest

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_TB, _gen, _setup

FY = "2025-26"


def A(**k):
    base = dict(kind="PPE", description="Plant", cost_open=0, accdep_open=0, add_cost=0, del_cost=0, del_accdep=0,
                life_years=15, residual_pct=5, method="SLM")
    base.update(k)
    return base


def dep(**k):
    from backend import fixedassets
    row = fixedassets._check(A(**k))
    return fixedassets.depreciate(row, FY)


def test_slm_opening_addition_and_disposal_hand_computed():
    r = dep(cost_open=1000000, accdep_open=200000)
    assert r["dep"] == Decimal("63333.33")                      # 1,000,000 x 95% / 15
    r = dep(add_cost=600000, add_date="2025-10-01")            # 182 days of 365
    assert r["dep"] == Decimal("18947.95") and r["net_close"] == Decimal("600000") - Decimal("18947.95")
    r = dep(cost_open=500000, accdep_open=300000, del_cost=500000, del_accdep=300000, del_date="2025-07-01",
            life_years=10, proceeds=150000)                    # 91 days
    assert r["dep"] == Decimal("11842.47") and r["cost_close"] == 0 and r["net_close"] == 0
    assert "loss" in r["notes"][0] and "38,157.53" in r["notes"][0]


def test_depreciation_is_capped_at_residual_value():
    r = dep(cost_open=100000, accdep_open=94000, life_years=10)
    assert r["dep"] == Decimal("1000.00")                      # only 95,000 - 94,000 left to depreciate


def test_wdv_method_and_not_depreciated_land():
    r = dep(cost_open=1000000, life_years=5, method="WDV")
    assert abs(float(r["dep"]) - 1000000 * (1 - 0.05 ** 0.2)) < 1
    r = dep(cost_open=900000, method="NONE", life_years=0)
    assert r["dep"] == 0 and r["net_close"] == 900000


def test_validation_residual_cap_life_reason_and_dates():
    from backend import fixedassets
    with pytest.raises(ValueError):
        fixedassets._check(A(residual_pct=10))
    with pytest.raises(ValueError):                              # catalogue says 15 years for general plant
        fixedassets._check(A(life_key="plant_machinery_general", life_years=12))
    ok = fixedassets._check(A(life_key="plant_machinery_general", life_years=12, life_reason="Double shift working"))
    assert ok["life_years"] == 12.0
    assert fixedassets._check(A(life_key="plant_machinery_general", life_years=0))["life_years"] == 15.0
    with pytest.raises(ValueError):
        fixedassets._check(A(add_cost=100, add_date=None))
    with pytest.raises(ValueError):
        fixedassets._check(A(cost_open=100, accdep_open=200))


def test_income_tax_block_with_180_day_rule():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        for d, c, dt in (("Plant A", 600000, "2025-10-01"), ("Plant B", 200000, "2026-01-15")):
            harness.call_as("fa.save_asset", "t", "maker", {"eng_id": eng, "asset": A(
                description=d, add_cost=c, add_date=dt, it_rate_key="plant_machinery_general")})
        harness.call_as("fa.save_block", "t", "maker", {"eng_id": eng, "rate_key": "plant_machinery_general",
                                                        "wdv_open": 1000000, "proceeds": 100000})
        out = harness.call_as("fa.compute", "t", "maker", {"eng_id": eng})
        b = out["blocks"][0]
        # 15% x (1,000,000 + 600,000 - 100,000) + 15% x 50% x 200,000
        assert b["dep"] == 240000.0 and b["wdv_close"] == 1460000.0
        assert out["tax_citation"].startswith("Income-tax Act 1961")


def test_post_depreciation_once_and_register_ties_to_balance_sheet():
    with fresh_data_dir():
        from backend import db, harness, masters_loader
        eng, ids = _setup(harness, DIV1_TB, "DIV1")

        def save(**k):
            return harness.call_as("fa.save_asset", "t", "maker", {"eng_id": eng, "asset": A(**k)})

        save(description="Freehold land", cost_open=900000, method="NONE", life_years=0)
        save(description="Plant", cost_open=600000, accdep_open=100000)
        out = _gen(harness, eng)
        tie = next(t for t in out["tie_outs"] if t["name"] == "register_ppe")
        # register shows 38,000 more depreciation than the TB has booked, so the tie fails until it is posted
        assert not tie["ok"] and tie["right"] == 1400000.0 and tie["left"] == 1362000.0
        r = harness.call_as("fa.post_depreciation", "t", "maker", {
            "eng_id": eng, "dep_ledger": "Depreciation", "accdep_ledger_id": ids["Accumulated depreciation"]})
        assert r["amount"] == 38000.0
        with pytest.raises(ValueError):
            harness.call_as("fa.post_depreciation", "t", "maker", {
                "eng_id": eng, "dep_ledger": "Depreciation", "accdep_ledger_id": ids["Accumulated depreciation"]})
        new = db.q1("SELECT id FROM tb_line WHERE eng_id=? AND ledger_name='Depreciation'", (eng,))
        code = next(ln["code"] for ln in masters_loader.master_lines("DIV1") if ln["heading"] == "Depreciation and amortisation expense")
        harness.call_as("mapping.confirm", "t", "maker", {"eng_id": eng, "tb_line_id": new["id"], "code": code})
        out = _gen(harness, eng)
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        assert next(t for t in out["tie_outs"] if t["name"] == "register_ppe")["right"] == 1362000.0


def test_agent_cannot_write_register():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("fa.save_asset", "t", "agent", {"eng_id": eng, "asset": A()})
        assert harness.call_as("fa.catalog", "t", "agent", {})["residual_max_pct"] == 5
