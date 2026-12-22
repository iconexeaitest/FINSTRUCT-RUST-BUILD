"""S3/S6 stage checks for company statements (Division I and Division II). All data here is SYNTHETIC.

Rules under test: the TB is the single point of change (signed, debit +, credit -); statement figures are absolute
(normal-direction) values; an adverse balance (asset in credit, liability in debit...) blocks generation until the
user ties it; the agent role can write nothing; every tie-out holds.
"""
import pytest

from tests.conftest import fresh_data_dir

# (ledger, master code, signed final closing, opening). Debit +, credit -.
DIV1_TB = [
    ("Equity share capital", "CO_EL001", -500000, 0),
    ("General reserve", "CO_EL006", -120000, 0),
    ("Term loan - bank", "CO_EL010", -400000, 0),
    ("Sundry creditors", "CO_EL026", -300000, 0),
    ("Freehold land", "CO_AS001", 900000, 0),
    ("Plant and machinery", "CO_AS004", 600000, 0),
    ("Accumulated depreciation", "CO_AS046", -100000, 0),
    ("Closing stock - finished goods", "CO_AS030", 150000, 0),
    ("Sundry debtors", "CO_AS121", 400000, 0),
    ("Cash in hand", "CO_AS035", 50000, 0),
    ("Sales", "CO_PL001", -2000000, 0),
    ("Salaries", "CO_PL021", 500000, 0),
    ("Office expenses", "CO_PL057", 700000, 0),
    ("Income tax - current", "CO_PL058", 120000, 0),
]
DIV2_TB = [
    ("Equity share capital", "IA_EL001", -500000, -500000),
    ("Retained earnings", "IA_EL006", -80000, -80000),
    ("Term loan - bank", "IA_EL017", -400000, 0),
    ("Sundry creditors", "IA_EL038", -300000, 0),
    ("Plant and equipment", "IA_AS003", 1500000, 0),
    ("Accumulated depreciation", "IA_AS008", -100000, 0),
    ("Sundry debtors", "IA_AS042", 400000, 0),
    ("Cash in hand", "IA_AS046", 210000, 0),
    ("Sales", "IA_PL001", -2000000, 0),
    ("Office expenses", "IA_PL040", 1200000, 0),
    ("Income tax - current", "IA_PL042", 100000, 0),
    ("Remeasurement of defined benefit plans", "IA_OC001", -30000, 0),
]


def _setup(harness, rows, division):
    from backend import db
    c = harness.call_as("client.create", "tester", "admin", {"name": f"Stmt Co {division} {len(rows)}"})
    e = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY",
                      division=division, fy="2025-26", our_role="COMPILATION")
    eng = e["eng_id"]
    ids = {}
    for name, code, fin, opening in rows:
        tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing) VALUES (?,?,?,?,?,?)",
                   (eng, name, "", opening, fin, fin))
        db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')",
             (eng, tid, code))
        ids[name] = tid
    return eng, ids


def _gen(harness, eng, role="maker", units="rupees"):
    return harness.call_as("statements.generate", "tester", role, {"eng_id": eng, "units": units})


def _row(stmt, label):
    return next(r for r in stmt["rows"] if r["label"] == label)


def test_div1_happy_path_statements_and_ties():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        out = _gen(harness, eng)
        assert out["blocked"] is False
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        st = out["statements"]
        assert _row(st["PL"], "Total income")["amount"] == 2000000.0
        assert _row(st["PL"], "Profit before tax")["amount"] == 800000.0
        assert _row(st["PL"], "Profit for the year")["amount"] == 680000.0
        bs = st["BS"]
        assert _row(bs, "Total assets")["amount"] == 2000000.0
        assert _row(bs, "Total equity and liabilities")["amount"] == 2000000.0
        # the contra line is subtracted inside its heading: PPE = 900,000 + 600,000 - 100,000
        ppe = _row(bs, "Property, Plant and Equipment")
        assert ppe["amount"] == 1400000.0 and ppe["note"] == 7
        # profit is folded into reserves by code: 120,000 + 680,000
        assert _row(bs, "Reserves and surplus")["amount"] == 800000.0
        note = next(n for n in out["notes"] if n["title"] == "Property, Plant and Equipment")
        assert note["total"] == note["face"] == 1400000.0
        assert any(r["label"].startswith("Less: Accumulated") and r["amount"] == -100000.0 for r in note["rows"])


def test_units_round_per_line_and_totals_from_unrounded():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        out = _gen(harness, eng, units="lakhs")
        assert _row(out["statements"]["PL"], "Profit for the year")["amount"] == 6.8
        assert out["ties_ok"]
        with pytest.raises(ValueError):
            _gen(harness, eng, units="millions")


def test_blocked_when_tb_unbalanced_or_ledger_unconfirmed():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = _setup(harness, DIV1_TB, "DIV1")
        db.x("UPDATE tb_line SET final_closing=final_closing+5000 WHERE id=?", (ids["Cash in hand"],))
        out = _gen(harness, eng)
        assert out["blocked"] and any("does not balance" in r for r in out["reasons"])
        db.x("UPDATE tb_line SET final_closing=final_closing-5000 WHERE id=?", (ids["Cash in hand"],))
        db.x("UPDATE mapping SET status='proposed' WHERE tb_line_id=?", (ids["Sales"],))
        out = _gen(harness, eng)
        assert out["blocked"] and any("not confirmed" in r for r in out["reasons"])


def _with_adverse(harness):
    """A creditor in debit (+50,000) funded by 50,000 more share capital: the TB still balances."""
    rows = DIV1_TB + [("Creditor with advance paid", "CO_EL026", 50000, 0)]
    rows = [(n, c, (f - 50000 if n == "Equity share capital" else f), o) for n, c, f, o in rows]
    return _setup(harness, rows, "DIV1")


def test_adverse_balance_blocks_until_tied_by_netting_then_voids_on_change():
    with fresh_data_dir():
        from backend import harness
        eng, ids = _with_adverse(harness)
        g = harness.call_as("statements.gate", "tester", "maker", {"eng_id": eng})
        assert not g["ok"] and g["adverse_open"] == 1
        out = _gen(harness, eng)
        assert out["blocked"] and any("opposite to the nature" in r for r in out["reasons"])
        lst = harness.call_as("statements.adverse_list", "tester", "maker", {"eng_id": eng})
        assert lst["rows"][0]["ledger_name"] == "Creditor with advance paid" and lst["rows"][0]["balance_side"] == "DR"
        assert any(c["code"] == "CO_AS038" for c in lst["rows"][0]["candidates"])
        with pytest.raises(ValueError):  # a reason is mandatory
            harness.call_as("statements.adverse_resolve", "tester", "maker",
                            {"eng_id": eng, "tb_line_id": ids["Creditor with advance paid"], "action": "net", "reason": "ok"})
        harness.call_as("statements.adverse_resolve", "tester", "maker",
                        {"eng_id": eng, "tb_line_id": ids["Creditor with advance paid"], "action": "net",
                         "reason": "Advance to the same supplier, set off against its dues"})
        out = _gen(harness, eng)
        assert not out["blocked"] and out["ties_ok"]
        # netted inside the line: payables 300,000 - 50,000 = 250,000 and the sheet balances
        assert _row(out["statements"]["BS"], "Trade payables")["amount"] == 250000.0
        assert _row(out["statements"]["BS"], "Total assets")["amount"] == 2000000.0
        # TB changes after the tie: the tie is void
        harness.call_as("adjust.post", "tester", "maker", {"eng_id": eng, "narration": "Correction of advance", "lines": [
            {"tb_line_id": ids["Creditor with advance paid"], "debit": 1000},
            {"tb_line_id": ids["Cash in hand"], "credit": 1000}]})
        assert _gen(harness, eng)["blocked"]


def test_adverse_reclassify_moves_the_ledger_to_a_line_of_the_right_nature():
    with fresh_data_dir():
        from backend import harness
        eng, ids = _with_adverse(harness)
        tid = ids["Creditor with advance paid"]
        with pytest.raises(ValueError):  # a liability line cannot take a debit balance
            harness.call_as("statements.adverse_resolve", "tester", "maker",
                            {"eng_id": eng, "tb_line_id": tid, "action": "reclass", "code": "CO_EL027", "reason": "wrong way"})
        harness.call_as("statements.adverse_resolve", "tester", "maker",
                        {"eng_id": eng, "tb_line_id": tid, "action": "reclass", "code": "CO_AS038",
                         "reason": "Advance paid to supplier, an asset"})
        out = _gen(harness, eng)
        assert not out["blocked"] and out["ties_ok"]
        assert _row(out["statements"]["BS"], "Trade payables")["amount"] == 300000.0
        assert _row(out["statements"]["BS"], "Total assets")["amount"] == 2050000.0


def test_line_that_nets_adverse_after_netting_is_blocked():
    with fresh_data_dir():
        from backend import harness
        # creditors 30,000 Cr and another creditor ledger 50,000 Dr net to 20,000 Dr; capital absorbs the 320,000
        rows = [(n, c, (-30000 if n == "Sundry creditors" else f), o) for n, c, f, o in DIV1_TB]
        rows += [("Creditor in debit", "CO_EL026", 50000, 0)]
        rows = [(n, c, (f - 320000 if n == "Equity share capital" else f), o) for n, c, f, o in rows]
        eng, ids = _setup(harness, rows, "DIV1")
        assert harness.call_as("statements.gate", "tester", "maker", {"eng_id": eng})["tb"]["balanced"]
        harness.call_as("statements.adverse_resolve", "tester", "maker",
                        {"eng_id": eng, "tb_line_id": ids["Creditor in debit"], "action": "net", "reason": "Set off advance"})
        g = harness.call_as("statements.gate", "tester", "maker", {"eng_id": eng})
        assert not g["ok"] and g["adverse_open"] == 0
        assert g["adverse_lines"] and g["adverse_lines"][0]["amount"] == -20000.0
        assert _gen(harness, eng)["blocked"]


def test_agent_role_has_no_write_tool_in_statements_or_adjustments():
    with fresh_data_dir():
        from backend import harness
        eng, ids = _setup(harness, DIV1_TB, "DIV1")
        for name, args in (("statements.generate", {"eng_id": eng}),
                           ("statements.adverse_resolve", {"eng_id": eng, "tb_line_id": 1, "action": "net", "reason": "xxxxxx"}),
                           ("adjust.post", {"eng_id": eng, "narration": "xxxxxx", "lines": []}),
                           ("adjust.delete", {"eng_id": eng, "entry_no": 1, "reason": "xxxxxx"})):
            with pytest.raises(harness.PermissionDenied):
                harness.call_as(name, "tester", "agent", args)
        # the agent may read the gate
        assert harness.call_as("statements.gate", "tester", "agent", {"eng_id": eng})["ok"]


def test_adjustment_entry_is_balanced_moves_tb_and_new_ledger_waits_for_confirmation():
    with fresh_data_dir():
        from backend import db, harness
        eng, ids = _setup(harness, DIV1_TB, "DIV1")
        before = harness.call_as("statements.generate", "tester", "maker", {"eng_id": eng})
        with pytest.raises(ValueError):  # does not balance
            harness.call_as("adjust.post", "tester", "maker", {"eng_id": eng, "narration": "Depreciation for the year", "lines": [
                {"ledger_name": "Depreciation", "debit": 60000}, {"tb_line_id": ids["Accumulated depreciation"], "credit": 50000}]})
        with pytest.raises(ValueError):  # a line cannot carry both
            harness.call_as("adjust.post", "tester", "maker", {"eng_id": eng, "narration": "Depreciation for the year", "lines": [
                {"ledger_name": "Depreciation", "debit": 60000, "credit": 1}, {"tb_line_id": ids["Accumulated depreciation"], "credit": 60000}]})
        r = harness.call_as("adjust.post", "tester", "maker", {"eng_id": eng, "narration": "Depreciation for the year", "lines": [
            {"ledger_name": "Depreciation", "debit": 60000}, {"tb_line_id": ids["Accumulated depreciation"], "credit": 60000}]})
        assert r["new_ledgers"] == 1
        acc = db.q1("SELECT final_closing, adj_credit FROM tb_line WHERE id=?", (ids["Accumulated depreciation"],))
        assert acc["final_closing"] == -160000.0 and acc["adj_credit"] == 60000.0
        # the new ledger is unconfirmed, so statements stay blocked until the user maps it
        assert _gen(harness, eng)["blocked"]
        new = db.q1("SELECT id FROM tb_line WHERE eng_id=? AND ledger_name='Depreciation'", (eng,))
        harness.call_as("mapping.confirm", "tester", "maker", {"eng_id": eng, "tb_line_id": new["id"], "code": "CO_PL070"}) \
            if db.q1("SELECT 1 x FROM mapping WHERE 0") else None
        from backend import masters_loader
        dep = next(ln["code"] for ln in masters_loader.master_lines("DIV1")
                   if ln["heading"] == "Depreciation and amortisation expense")
        harness.call_as("mapping.confirm", "tester", "maker", {"eng_id": eng, "tb_line_id": new["id"], "code": dep})
        after = _gen(harness, eng)
        assert not after["blocked"] and after["ties_ok"]
        assert _row(after["statements"]["PL"], "Profit for the year")["amount"] == 620000.0
        assert _row(after["statements"]["BS"], "Total assets")["amount"] == 1940000.0
        assert before["totals"]["profit_for_year"] == 680000.0
        # removing the entry reverses it exactly
        harness.call_as("adjust.delete", "tester", "maker", {"eng_id": eng, "entry_no": r["entry_no"], "reason": "Posted twice by mistake"})
        acc = db.q1("SELECT final_closing, adj_credit FROM tb_line WHERE id=?", (ids["Accumulated depreciation"],))
        assert acc["final_closing"] == -100000.0 and acc["adj_credit"] == 0.0


def test_div2_statements_oci_soce_and_ties():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        out = _gen(harness, eng)
        assert out["blocked"] is False and out["format"] == "DIV2"
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        st = out["statements"]
        assert set(st) == {"BS", "PL", "OCI", "SOCE"}
        assert _row(st["PL"], "Profit for the year")["amount"] == 700000.0
        assert _row(st["OCI"], "Total comprehensive income for the year")["amount"] == 730000.0
        bs = st["BS"]
        assert _row(bs, "Total assets")["amount"] == 2010000.0
        assert _row(bs, "Total equity and liabilities")["amount"] == 2010000.0
        assert _row(bs, "Other equity")["amount"] == 810000.0     # 80,000 + 700,000 + 30,000
        soce = st["SOCE"]["rows"]
        assert [r["amount"] for r in soce if r["label"] == "Balance at the end of the year"] == [500000.0, 810000.0]
        assert [r["amount"] for r in soce if r["label"] == "Balance at the beginning of the year"] == [500000.0, 80000.0]
        assert not any("opening" in w and "cannot be derived" in w for w in out["warnings"])


def test_div2_without_opening_balances_warns_that_soce_cannot_be_derived():
    with fresh_data_dir():
        from backend import harness
        rows = [(n, c, f, 0) for n, c, f, o in DIV2_TB]
        eng, _ = _setup(harness, rows, "DIV2")
        out = _gen(harness, eng)
        assert not out["blocked"] and out["ties_ok"]
        assert any("no opening balances" in w for w in out["warnings"])


# ------------------------------------------------------------------ prior-year column and cash flow
DIV1_PY = {"Equity share capital": -500000, "General reserve": -40000, "Term loan - bank": -300000,
           "Sundry creditors": -330000, "Freehold land": 900000, "Plant and machinery": 400000,
           "Accumulated depreciation": -50000, "Closing stock - finished goods": 100000, "Sundry debtors": 200000,
           "Cash in hand": 30000, "Sales": -1500000, "Salaries": 400000, "Office expenses": 600000,
           "Income tax - current": 90000}


def _add_py(eng, py):
    from backend import db
    for name, v in py.items():
        db.x("UPDATE tb_line SET py_final=? WHERE eng_id=? AND ledger_name=?", (v, eng, name))


def test_prior_year_column_and_cash_flow_reconcile():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        _add_py(eng, DIV1_PY)
        out = _gen(harness, eng)
        assert not out["blocked"] and out["has_py"]
        assert out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        names = {t["name"] for t in out["tie_outs"]}
        assert {"bs_balances_py", "profit_ties_py", "cfs_cash"} <= names
        bs, pl = out["statements"]["BS"], out["statements"]["PL"]
        assert _row(bs, "Total assets")["py_amount"] == 1580000.0
        assert _row(pl, "Profit for the year")["py_amount"] == 410000.0
        cf = out["statements"]["CF"]
        assert _row(cf, "Net cash from operating activities")["amount"] == 400000.0
        assert _row(cf, "Net cash from investing activities")["amount"] == -150000.0
        assert _row(cf, "Net cash from financing activities")["amount"] == -230000.0
        assert _row(cf, "Cash and cash equivalents at the end of the year")["amount"] == 50000.0
        ppe = next(n for n in out["notes"] if n["title"] == "Property, Plant and Equipment")
        assert ppe["total"] == 1400000.0 and ppe["py_total"] == 1250000.0


def test_without_prior_year_there_is_no_cash_flow_and_a_warning():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        out = _gen(harness, eng)
        assert "CF" not in out["statements"] and not out["has_py"]
        assert any("No prior-year column" in w for w in out["warnings"])


def test_cash_flow_flags_a_prior_year_that_does_not_balance():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        py = dict(DIV1_PY, **{"Cash in hand": 35000})
        _add_py(eng, py)
        out = _gen(harness, eng)
        assert not out["ties_ok"]
        assert not next(t for t in out["tie_outs"] if t["name"] == "bs_balances_py")["ok"]


def test_importer_reads_the_prior_year_column(tmp_path):
    import csv
    from backend import importer
    f = tmp_path / "SYNTHETIC_TB.csv"
    with open(f, "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["Ledger", "Final Closing CY", "Prev Year Figure"])
        w.writerow(["Cash", "100", "80"])
        w.writerow(["Capital", "(100)", "(80)"])
        w.writerow(["New ledger", "0", ""])
    res = importer.detect_and_parse(str(f), "SYNTHETIC_TB.csv")
    rows = {r["ledger_name"]: r for r in (res["rows"] if isinstance(res, dict) else res.rows)}
    assert rows["Cash"]["py_final"] == 80.0 and rows["Capital"]["py_final"] == -80.0
    assert rows["New ledger"]["py_final"] is None


DIV2_PY = {"Equity share capital": -500000, "Retained earnings": -50000, "Term loan - bank": -300000,
           "Sundry creditors": -250000, "Plant and equipment": 1200000, "Accumulated depreciation": -60000,
           "Sundry debtors": 150000, "Cash in hand": 60000, "Sales": -1000000, "Office expenses": 700000,
           "Income tax - current": 50000}


def test_div2_prior_year_and_cash_flow_with_oci_reconcile():
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        _add_py(eng, DIV2_PY)
        out = _gen(harness, eng)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        cf = out["statements"]["CF"]
        assert _row(cf, "Cash and cash equivalents at the end of the year")["amount"] == 210000.0
        assert _row(out["statements"]["PL"], "Profit for the year")["py_amount"] == 250000.0
