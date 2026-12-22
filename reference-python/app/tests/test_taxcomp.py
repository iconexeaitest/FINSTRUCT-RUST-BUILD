"""Current tax, deferred tax and the effective tax rate reconciliation (taxcomp.py). SYNTHETIC data only; every expected
figure is worked by hand in the comments.

TAX_TB (Division I, signed, Dr +):
  P&L: sales 30,00,000 - salaries 15,00,000 - depreciation 1,00,000 - office 4,00,000 => PBT 10,00,000;
       current tax 2,40,000 + deferred tax 10,000 => tax expense 2,50,000.
  BS:  liabilities/equity -17,60,000 (incl. DTL -10,000); assets: plant 10,00,000 - acc. dep 1,00,000 + debtors 7,00,000
       + cash 9,10,000 = 25,10,000. Total: -17,60,000 + 25,10,000 - 7,50,000 (P&L) = 0.
Register: one plant row, cost 10,00,000, SLM, nil residual, 10 years => book depreciation 1,00,000, book WDV 9,00,000;
  tax block plant_machinery_general (15%), opening WDV 10,00,000 => tax depreciation 1,50,000, tax WDV 8,50,000.
"""
from decimal import Decimal

import pytest

from backend import eps, taxcomp  # noqa: F401 - importing registers the tax.* tools
from tests.conftest import fresh_data_dir
from tests.test_statements import _setup

TAX_TB = [
    ("Equity share capital", "CO_EL001", -1000000, 0),
    ("General reserve", "CO_EL006", -200000, 0),
    ("Sundry creditors", "CO_EL026", -300000, 0),
    ("Provision for income tax", "CO_EL032", -250000, 0),
    ("Deferred tax liability", "CO_EL016", -10000, 0),
    ("Plant and machinery", "CO_AS004", 1000000, 0),
    ("Accumulated depreciation", "CO_AS046", -100000, 0),
    ("Sundry debtors", "CO_AS121", 700000, 0),
    ("Cash in hand", "CO_AS035", 910000, 0),
    ("Sales", "CO_PL001", -3000000, 0),
    ("Salaries", "CO_PL021", 1500000, 0),
    ("Depreciation", "CO_PL033", 100000, 0),
    ("Office expenses", "CO_PL057", 400000, 0),
    ("Income tax - current", "CO_PL058", 240000, 0),
    ("Deferred tax", "CO_PL059", 10000, 0),
]


def _call(harness, name, role="maker", **kw):
    return harness.call_as(name, "tester", role, kw)


def _eng(harness, register=True, division="DIV1"):
    eng, _ = _setup(harness, TAX_TB, division)
    if register:
        _call(harness, "fa.save_asset", eng_id=eng, asset={"kind": "PPE", "description": "Plant", "cost_open": 1000000, "accdep_open": 0,
                                                            "life_years": 10, "residual_pct": 0, "method": "SLM",
                                                            "it_rate_key": "plant_machinery_general"})
        _call(harness, "fa.save_block", eng_id=eng, rate_key="plant_machinery_general", wdv_open=1000000)
    return eng


def _items(harness, eng):
    _call(harness, "tax.save_item", eng_id=eng, item={"kind": "disallowance", "section": "37(1)", "description": "Penalty for late filing",
                                                       "amount": 20000, "reason": "Penalty for an offence: not allowable"})
    _call(harness, "tax.save_item", eng_id=eng, item={"kind": "disallowance", "section": "43B", "description": "Bonus unpaid by due date",
                                                       "amount": 30000, "reason": "Allowed only on payment", "temporary": True})


def _row(out, ref):
    return next(r for r in out["rows"] if r["ref"] == ref)


def test_115baa_rate_is_25_168_percent():
    # 22% x 1.10 (surcharge) x 1.04 (cess) = 25.168%
    rate = taxcomp.effective_rate(Decimal(22), Decimal(10), Decimal(1000000))
    assert rate == Decimal("25.168")
    # 115BAB: 15 x 1.10 x 1.04 = 17.16%
    assert taxcomp.effective_rate(Decimal(15), Decimal(10), Decimal(0)) == Decimal("17.16")


def test_surcharge_marginal_relief():
    # 1,00,50,000 at 25%: tax 25,12,500; surcharge 7% 1,75,875 => 26,88,375. Cap: tax on 1 crore 25,00,000 + 50,000 = 25,50,000.
    # Relief 1,38,375; cess 4% on 25,50,000 = 1,02,000; total 26,52,000.
    t = taxcomp._tax_on(Decimal(10050000), Decimal(25), None)
    assert (t["tax"], t["surcharge"], t["relief"], t["cess"], t["total"]) == (Decimal(2512500), Decimal(175875), Decimal(138375),
                                                                               Decimal(102000), Decimal(2652000))
    # 10,01,00,000 at 30%: tax 3,00,30,000; surcharge 12% 36,03,600 => 3,36,33,600. Cap: 10 crore x 30% x 1.07 = 3,21,00,000
    # + 1,00,000 = 3,22,00,000 => relief 14,33,600.
    t = taxcomp._tax_on(Decimal(100100000), Decimal(30), None)
    assert t["relief"] == Decimal(1433600) and t["surcharge_rate"] == Decimal(12)
    # 50,00,000: no surcharge
    t = taxcomp._tax_on(Decimal(5000000), Decimal(25), None)
    assert t["surcharge"] == 0 and t["total"] == Decimal(1300000)


def test_current_tax_115baa_schedule_and_tb_difference():
    with fresh_data_dir():
        from backend import db, harness
        eng = _eng(harness)
        _call(harness, "tax.save_settings", eng_id=eng, regime="115BAA", evidence="Form 10-IC filed AY 2020-21")
        _items(harness, eng)
        out = _call(harness, "tax.current", role="agent", eng_id=eng)      # a propose tool: the agent may call it
        assert _row(out, "A")["amount"] == 1000000.0          # PBT
        assert _row(out, "B")["amount"] == 100000.0           # book depreciation from the P&L
        assert _row(out, "C")["amount"] == 150000.0           # 15% of 10,00,000 from the tax block
        assert _row(out, "D")["amount"] == 50000.0            # 20,000 + 30,000
        # total income = 10,00,000 + 1,00,000 - 1,50,000 + 50,000 = 10,00,000
        assert out["total_income"] == 1000000.0
        assert _row(out, "I")["amount"] == 220000.0           # 22%
        assert _row(out, "J")["amount"] == 22000.0            # 10% flat
        assert _row(out, "K")["amount"] == 9680.0             # 4% of 2,42,000
        assert out["proposed_current_tax"] == 251680.0        # 25.168% of 10,00,000
        assert out["tb_current_tax"] == 240000.0
        assert out["difference"] == 11680.0 and out["difference_flag"] is True
        assert any("does not apply under s.115BAA" in r["label"] for r in out["rows"])
        f = db.q("SELECT code FROM finding WHERE eng_id=? AND source='tax_current'", (eng,))
        assert [x["code"] for x in f] == ["tax_current_diff"]
        assert not db.q("SELECT 1 FROM tb_adjustment WHERE eng_id=?", (eng,))    # nothing is posted


def test_current_tax_normal_regime_and_mat():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _items(harness, eng)
        _call(harness, "tax.save_settings", eng_id=eng, regime="normal", evidence="Last return")
        out = _call(harness, "tax.current", eng_id=eng)
        assert out["proposed_current_tax"] is None and any("400 crore" in g for g in out["gaps"])
        _call(harness, "tax.save_settings", eng_id=eng, regime="normal", evidence="Last return", turnover_within_limit=True)
        out = _call(harness, "tax.current", eng_id=eng)
        # 25% of 10,00,000 = 2,50,000; no surcharge (below 1 crore); cess 10,000 => 2,60,000
        # MAT on PBT proxy: 15% of 10,00,000 = 1,50,000 + cess 6,000 = 1,56,000 < 2,60,000 => normal provisions
        assert out["proposed_current_tax"] == 260000.0 and out["mat"] == 156000.0
        assert out["basis"] == "normal provisions"
        _call(harness, "tax.save_settings", eng_id=eng, regime="normal", evidence="Last return", turnover_within_limit=True,
              mat_book_profit=2000000)
        out = _call(harness, "tax.current", eng_id=eng)
        # MAT: 15% of 20,00,000 = 3,00,000 + cess 12,000 = 3,12,000 > 2,60,000 => MAT payable; credit 52,000
        assert out["proposed_current_tax"] == 312000.0
        assert any("52,000.00" in w for w in out["warnings"])


def test_tax_depreciation_gap_without_blocks():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness, register=False)
        _call(harness, "tax.save_settings", eng_id=eng, regime="115BAA", evidence="Form 10-IC")
        out = _call(harness, "tax.current", eng_id=eng)
        assert out["proposed_current_tax"] is None and any("Tax depreciation" in g for g in out["gaps"])
        _call(harness, "tax.save_settings", eng_id=eng, regime="115BAA", evidence="Form 10-IC", tax_depreciation=150000)
        out = _call(harness, "tax.current", eng_id=eng)
        # 10,00,000 + 1,00,000 - 1,50,000 = 9,50,000 x 25.168% = 2,39,096
        assert out["proposed_current_tax"] == 239100.0          # rounded to the nearest Rs 10 (s.288B)
        assert out["total_income"] == 950000.0


def test_deferred_tax_dtl_from_depreciation_and_items():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _call(harness, "tax.save_settings", eng_id=eng, regime="115BAA", evidence="Form 10-IC", ppe_opening_dt=0)
        _call(harness, "tax.save_item", eng_id=eng, item={"kind": "temporary", "section": "43B", "description": "Bonus unpaid",
                                                           "amount": 30000, "direction": "deductible", "reason": "Allowed on payment"})
        _call(harness, "tax.save_item", eng_id=eng, item={"kind": "temporary", "description": "Business loss carried forward",
                                                           "amount": 100000, "direction": "deductible", "recognise": False,
                                                           "reason": "No virtual certainty of future profit"})
        out = _call(harness, "tax.deferred", eng_id=eng)
        assert out["rate"] == 25.168
        ppe = next(r for r in out["rows"] if r["ref"] == "P")
        # book WDV 9,00,000 - tax WDV 8,50,000 = 50,000 taxable => DTL 50,000 x 25.168% = 12,584
        assert ppe["difference"] == 50000.0 and ppe["nature"] == "liability" and ppe["deferred_tax"] == -12584.0
        # bonus: 30,000 x 25.168% = 7,550.40 DTA; loss: 25,168 not recognised
        assert out["dta"] == 7550.40 and out["dtl"] == 12584.0 and out["unrecognised"] == 25168.0
        # closing net = 7,550.40 - 12,584 = -5,033.60; opening nil => P&L charge 5,033.60
        assert out["closing_net"] == -5033.60 and out["pl_charge"] == 5033.60
        # TB: deferred tax charge 10,000 => difference -4,966.40; TB net DTL -10,000 => difference 4,966.40
        assert out["pl_difference"] == -4966.40 and out["pl_difference_flag"]
        assert out["bs_difference"] == 4966.40
        # an OCI item: taxable 10,000 => DTL 2,516.80, all of the movement through OCI
        _call(harness, "tax.save_item", eng_id=eng, item={"kind": "temporary", "description": "Fair value gain on FVOCI equity",
                                                           "amount": 10000, "direction": "taxable", "oci_dt": -2516.80,
                                                           "reason": "Gain recognised in OCI"})
        out = _call(harness, "tax.deferred", eng_id=eng)
        # closing -7,550.40; OCI movement -2,516.80; P&L movement -5,033.60 => charge unchanged at 5,033.60
        assert out["closing_net"] == -7550.40 and out["oci_movement"] == -2516.80 and out["pl_charge"] == 5033.60


def test_reconciliation_and_tax_note():
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        _call(harness, "tax.save_settings", eng_id=eng, regime="115BAA", evidence="Form 10-IC")
        _items(harness, eng)
        r = _call(harness, "tax.reconciliation", role="agent", eng_id=eng)
        # expected 10,00,000 x 25.168% = 2,51,680; penalty (permanent) 20,000 x 25.168% = 5,033.60
        # tax expense 2,50,000; other = 2,50,000 - 2,51,680 - 5,033.60 = -6,713.60; ETR 25.00%
        assert r["expected_tax"] == 251680.0 and r["tax_expense"] == 250000.0
        assert any(x["amount"] == 5033.60 for x in r["rows"] if "not deductible" in x["label"])
        assert not any("Bonus" in x["label"] for x in r["rows"])     # 43B is temporary: no permanent effect
        assert r["unexplained"] == -6713.60 and r["effective_tax_rate"] == 25.0
        out = harness.call_as("statements.generate", "tester", "maker", {"eng_id": eng})
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        tn = next(n for n in out["notes"] if n.get("kind") == "tax")
        assert tn["total"] == 250000.0 == tn["face"]
        assert {x["label"]: x["amount"] for x in tn["rows"]} == {"Current tax": 240000.0, "Deferred tax": 10000.0}
        assert tn["computation"]["current"]["proposed_current_tax"] == 251680.0
        face = next(x for x in out["statements"]["PL"]["rows"] if x["label"] == "Tax expense")
        assert face["note"] == tn["no"]


def test_permissions_and_entity_scope():
    from tests.test_noncorporate import _setup as nc_setup
    with fresh_data_dir():
        from backend import harness
        eng = _eng(harness)
        with pytest.raises(harness.PermissionDenied):
            _call(harness, "tax.save_settings", role="agent", eng_id=eng, regime="115BAA", evidence="Form 10-IC")
        with pytest.raises(ValueError):
            _call(harness, "tax.save_settings", eng_id=eng, regime="115BAC", evidence="x" * 5)
        with pytest.raises(ValueError):
            _call(harness, "tax.save_item", eng_id=eng, item={"kind": "disallowance", "description": "No section", "amount": 1, "reason": "no reason given"})
        with pytest.raises(ValueError):
            _call(harness, "tax.current", eng_id=eng)        # no settings saved
        llp, _, _ = nc_setup(harness, "LLP")
        with pytest.raises(ValueError):
            _call(harness, "tax.inputs", eng_id=llp)
