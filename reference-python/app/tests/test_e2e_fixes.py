"""Regression tests for the end-to-end bugs found on a listed company's Division II data (test-reports/e2e_bugs.md,
B1-B4, B8-B10). SYNTHETIC figures shaped like that case: an OCI loss with its tax credit, an exceptional gain, a
retained-earnings ledger that holds the opening balance, and prior-year and prior-year-opening columns."""
import csv
import os

import pytest

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_PY, DIV1_TB

APP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# (ledger, code, CY final, PY final, PY opening). Debit +, credit -. Each column balances.
TB = [
    ("Equity share capital", "IA_EL001", -500000, -500000, -400000),
    ("Securities premium", "IA_EL002", -150000, -100000, 0),
    ("Retained earnings - opening balance", "IA_EL006", -190000, -100000, -100000),
    ("Term loan - bank", "IA_EL017", -300000, -400000, -200000),
    ("Gratuity provision", "IA_EL027", -60000, -40000, -30000),
    ("Sundry creditors", "IA_EL038", -200000, -150000, -100000),
    ("Deferred tax liability", "IA_EL029", -20000, 0, 0),
    ("Plant and equipment", "IA_AS003", 1200000, 1000000, 700000),
    ("Accumulated depreciation", "IA_AS008", -300000, -200000, -100000),
    ("Sundry debtors", "IA_AS042", 300000, 250000, 150000),
    ("Cash in hand", "IA_AS046", 621000, 330000, 80000),
    ("Sales", "IA_PL001", -2000000, -1500000, 0),
    ("Office expenses", "IA_PL040", 1500000, 1300000, 0),
    ("Depreciation on PPE (Note 30)", "IA_PL023", 100000, 100000, 0),
    ("Profit on sale of land - exceptional", "IA_PL041", -50000, 0, 0),
    ("Deferred tax charge", "IA_PL043", 20000, 0, 0),
    ("Remeasurement loss on gratuity", "IA_OC001", 39000, 13000, 0),
    ("Tax on remeasurement", "IA_OC005", -10000, -3000, 0),
]


def _setup(harness, with_py_opening=True):
    from backend import db
    assert all(sum(r[i] for r in TB) == 0 for i in (2, 3, 4))
    c = harness.call_as("client.create", "tester", "admin", {"name": f"E2E Co {with_py_opening}"})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY",
                       division="DIV2", fy="2025-26", our_role="AUDIT")["eng_id"]
    for name, code, fin, py, pyo in TB:
        tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing, py_final, py_opening) "
                   "VALUES (?,?,?,?,?,?,?,?)", (eng, name, "", 0, fin, fin, py, pyo if with_py_opening else None))
        db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')",
             (eng, tid, code))
    return eng


def _gen(harness, eng):
    return harness.call_as("statements.generate", "tester", "maker", {"eng_id": eng, "units": "rupees"})


def _row(st, label, start=None):
    rows = st["rows"]
    if start:
        rows = rows[next(i for i, r in enumerate(rows) if r["label"] == start):]
    return next(r for r in rows if r["label"] == label)


# ------------------------------------------------------------------ B1: lines that may carry either sign
def test_b1_oci_loss_and_exceptional_gain_present_signed_without_blocking():
    with fresh_data_dir():
        from backend import harness
        eng = _setup(harness)
        g = harness.call_as("statements.gate", "t", "maker", {"eng_id": eng})
        assert g["ok"], g["reasons"]
        assert harness.call_as("statements.adverse_list", "t", "maker", {"eng_id": eng})["open"] == 0
        out = _gen(harness, eng)
        assert not out["blocked"] and out["ties_ok"], [t for t in out["tie_outs"] if not t["ok"]]
        oci = out["statements"]["OCI"]
        assert _row(oci, "A (i) Items that will not be reclassified to profit or loss")["amount"] == -39000.0
        assert _row(oci, "A (ii) Income tax relating to items that will not be reclassified to profit or loss")["amount"] == 10000.0
        assert _row(oci, "Other comprehensive income for the year")["amount"] == -29000.0
        assert _row(oci, "Other comprehensive income for the year")["py_amount"] == -10000.0
        assert _row(out["statements"]["PL"], "Exceptional items")["amount"] == -50000.0
        # 2,000,000 - 1,600,000 + 50,000 exceptional gain - 20,000 tax
        assert _row(out["statements"]["PL"], "Profit for the year")["amount"] == 430000.0
        assert _row(oci, "Total comprehensive income for the year")["amount"] == 401000.0


def test_b1_signed_flag_is_master_metadata():
    from backend import masters_loader, statements
    lines = masters_loader.master_lines("DIV2")
    assert all(ln.get("signed") for ln in lines if ln["statement"] == "OCI")
    assert all(ln.get("signed") for ln in lines if ln["heading"] in ("Exceptional items", "Other equity")
               or ln["heading"].startswith("Changes in inventories"))
    assert not any(ln.get("signed") for ln in lines if ln["heading"] == "Trade payables")
    assert not hasattr(statements, "SIGNED_HEADINGS")


# ------------------------------------------------------------------ B2: a coded row is never a "total"
def test_b2_row_with_ref_code_is_not_dropped_as_a_total(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        c = harness.call_as("client.create", "t", "admin", {"name": "Coded Total Co"})
        eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1",
                           fy="2025-26", our_role="AUDIT")["eng_id"]
        rows = [[code, name, fin, DIV1_PY[name]] for name, code, fin, _ in DIV1_TB]
        office_code = next(code for name, code, _, _ in DIV1_TB if name == "Office expenses")
        rows.append([office_code, "Net impairment losses on financial and contract assets (Note 29)", 0, 330000])
        rows.append(["", "Total", 0, 0])
        rows[-3][3] -= 330000      # keep the prior-year column in balance
        d = tmp_path / "in"
        d.mkdir()
        with open(d / "MAPPED_TB.csv", "w", newline="", encoding="utf-8-sig") as fh:
            w = csv.writer(fh)
            w.writerow(["Ref code", "Name as per Books", "Final Closing CY", "Prev Year Figure"])
            w.writerows(rows)
        out = harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": str(d)})
        assert out["status"] == "done", out.get("blocked_reason")
        names = {r["ledger_name"] for r in db.q("SELECT ledger_name FROM tb_line WHERE eng_id=?", (eng,))}
        assert "Net impairment losses on financial and contract assets (Note 29)" in names
        assert "Total" not in names
        ex = db.q1("SELECT detail FROM finding WHERE eng_id=? AND code='TB_ROWS_EXCLUDED'", (eng,))
        assert ex and "Total" in ex["detail"] and "Net impairment" not in ex["detail"]


# ------------------------------------------------------------------ B3: cash flow
def test_b3_oci_is_operating_not_investing_and_py_cash_flow_from_opening_py():
    with fresh_data_dir():
        from backend import harness
        eng = _setup(harness)
        out = _gen(harness, eng)
        cf = out["statements"]["CF"]
        labels = [r["label"] for r in cf["rows"]]
        inv = labels[labels.index("B. Cash flows from investing activities"):labels.index("C. Cash flows from financing activities")]
        assert not any("comprehensive income" in x.lower() for x in inv)
        assert _row(cf, "Other comprehensive income items (non-cash; part of the provisions movement)")["amount"] == -39000.0
        ties = {t["name"]: t for t in out["tie_outs"]}
        assert ties["cfs_cash"]["ok"] and ties["cfs_cash_py"]["ok"]
        assert _row(cf, "Net increase / (decrease) in cash and cash equivalents (A+B+C)")["amount"] == 291000.0
        assert _row(cf, "Net increase / (decrease) in cash and cash equivalents (A+B+C)")["py_amount"] == 250000.0
        assert _row(cf, "Cash and cash equivalents at the beginning of the year")["py_amount"] == 80000.0
        assert _row(cf, "Net cash from operating activities")["py_amount"] is not None


def test_b3_without_opening_py_the_py_cash_flow_is_blank_with_a_gap_note():
    with fresh_data_dir():
        from backend import harness
        eng = _setup(harness, with_py_opening=False)
        out = _gen(harness, eng)
        assert out["ties_ok"]
        cf = out["statements"]["CF"]
        assert all(r.get("py_amount") is None for r in cf["rows"])
        assert any(w.startswith("Prior-year cash flow not computed") for w in out["warnings"])
        assert any("Opening PY" in g for g in out["gaps"])


def test_b3_cash_flow_adjustments_move_between_activities_and_are_disclosed():
    with fresh_data_dir():
        from backend import harness
        eng = _setup(harness)
        before = _gen(harness, eng)["statements"]["CF"]
        call = lambda name, **kw: harness.call_as(name, "u", "maker", {"eng_id": eng, **kw})  # noqa: E731
        with pytest.raises(ValueError):
            call("cfs.adjustments_save", description="x", from_activity="FINANCING", to_activity="FINANCING", amount=1, reason="same side")
        with pytest.raises(ValueError):
            call("cfs.adjustments_save", description="x", from_activity="FINANCING", to_activity="INVESTING", amount=0, reason="zero amount")
        call("cfs.adjustments_save", description="Right-of-use assets acquired under new leases", from_activity="FINANCING",
             from_line="Proceeds / (repayment) - borrowings", to_activity="INVESTING", amount=100000, reason="Non-cash lease addition")
        lst = call("cfs.adjustments_list")["rows"]
        assert len(lst) == 1 and lst[0]["year"] == "CY"
        out = _gen(harness, eng)
        assert out["ties_ok"]
        cf = out["statements"]["CF"]
        tot = lambda st, lab: _row(st, lab)["amount"]  # noqa: E731
        assert tot(cf, "Net cash from investing activities") == tot(before, "Net cash from investing activities") + 100000
        assert tot(cf, "Net cash from financing activities") == tot(before, "Net cash from financing activities") - 100000
        net = "Net increase / (decrease) in cash and cash equivalents (A+B+C)"
        assert tot(cf, net) == tot(before, net)
        assert any(r["label"].startswith("Right-of-use assets acquired under new leases (financing to investing)") for r in cf["rows"])
        call("cfs.adjustments_delete", id=lst[0]["id"])
        assert call("cfs.adjustments_list")["rows"] == []


# ------------------------------------------------------------------ B4: changes in equity
def test_b4_soce_opening_from_tb_with_prior_year_and_no_plug():
    with fresh_data_dir():
        from backend import db, harness
        eng = _setup(harness)
        out = _gen(harness, eng)
        assert out["ties_ok"]
        so = out["statements"]["SOCE"]
        labels = [r["label"] for r in so["rows"]]
        assert not any("derived" in x or "Unexplained" in x or "not in the trial balance" in x for x in labels)
        sc_open = _row(so, "Balance at the beginning of the year")
        assert (sc_open["amount"], sc_open["py_amount"]) == (500000.0, 400000.0)
        oe = "B. Other equity"
        assert (_row(so, "Balance at the beginning of the year", oe)["amount"], _row(so, "Balance at the beginning of the year", oe)["py_amount"]) == (290000.0, 100000.0)
        assert _row(so, "Other comprehensive income for the year", oe)["amount"] == -29000.0
        assert _row(so, "Issue of shares, warrants and other capital transactions", oe)["py_amount"] == 100000.0
        end = _row(so, "Balance at the end of the year", oe)
        # 150,000 premium + 190,000 opening RE + 430,000 profit - 29,000 OCI; PY 100,000 + 100,000 + 100,000 - 10,000
        assert (end["amount"], end["py_amount"]) == (741000.0, 290000.0)
        assert not db.q("SELECT 1 FROM finding WHERE eng_id=? AND code='SOCE_UNEXPLAINED'", (eng,))


def test_b4_genuine_residual_is_an_unexplained_difference_finding():
    with fresh_data_dir():
        from backend import db, harness
        eng = _setup(harness)
        # a reserve that exists only this year: the prior column is there, but this ledger has no prior balance
        db.x("UPDATE tb_line SET py_final=NULL WHERE eng_id=? AND ledger_name='Securities premium'", (eng,))
        db.x("UPDATE tb_line SET py_final=py_final-100000 WHERE eng_id=? AND ledger_name='Sundry creditors'", (eng,))
        out = _gen(harness, eng)
        so = out["statements"]["SOCE"]
        assert _row(so, "Unexplained difference", "B. Other equity")["amount"] == 150000.0
        f = db.q("SELECT severity, detail FROM finding WHERE eng_id=? AND code='SOCE_UNEXPLAINED' AND status='open'", (eng,))
        assert len(f) == 1 and "150,000.00" in f[0]["detail"]


# ------------------------------------------------------------------ B8: tax working
def test_b8_tax_cites_generated_note_and_no_block_data_is_a_warning_not_an_error():
    with fresh_data_dir():
        from backend import db, harness
        eng = _setup(harness)
        call = lambda name, **kw: harness.call_as(name, "u", "maker", {"eng_id": eng, **kw})  # noqa: E731
        call("tax.save_settings", regime="115BAA", evidence="Form 10-IC filed")
        out = _gen(harness, eng)
        dep_note = _row(out["statements"]["PL"], "Depreciation and amortisation expense")["note"]
        cur = call("tax.current")
        src = next(r for r in cur["rows"] if r["ref"] == "B")["source"]
        assert f"Note {dep_note}" in src and "Note 30" not in src
        assert cur["status"] == "WARN" and cur["status_text"].startswith("Not computed")
        dfr = call("tax.deferred")
        assert dfr["status"] == "WARN" and dfr["status_text"].startswith("Not computed")
        assert dfr["tb_pl_deferred"] == 20000.0 and dfr["pl_difference_flag"] is None
        sev = {r["severity"] for r in db.q("SELECT severity FROM finding WHERE eng_id=? AND source LIKE 'tax_%' AND status='open'", (eng,))}
        assert "error" not in sev


# ------------------------------------------------------------------ B9: checklist numbering
def test_b9_checklist_uses_generated_note_numbers():
    with fresh_data_dir():
        from backend import harness
        eng = _setup(harness)
        out = _gen(harness, eng)
        gen = {n["title"]: n["no"] for n in out["notes"]}
        rows = harness.call_as("disclosure.checklist", "u", "maker", {"eng_id": eng})["rows"]
        ppe = next(r for r in rows if r["kind"] == "note" and r["title"] == "Property, Plant and Equipment")
        assert ppe["ref"] == gen["Property, Plant and Equipment"] and ppe["master_note"] == 3
        dep = next(r for r in rows if r["kind"] == "note" and r["title"] == "Depreciation and amortisation expense")
        assert dep["ref"] == _row(out["statements"]["PL"], "Depreciation and amortisation expense")["note"]
        assert dep["ref"] != dep["master_note"]


# ------------------------------------------------------------------ B10: setup password left in the DOM
def test_b10_setup_clears_and_removes_the_normal_user_password_field():
    js = open(os.path.join(APP, "frontend", "app.js"), encoding="utf-8").read()
    i = js.index('S.setup = false; $("#lp").value = "";')
    after = js[i:i + 300]
    assert '"#sp"' in after and 'el.value = ""' in after and ".remove()" in after
