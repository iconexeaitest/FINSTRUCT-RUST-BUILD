"""Receipts and Payments Account (rp.*). SYNTHETIC data only; every expected figure is worked by hand in the comments."""
import base64

import pytest

import backend.rp  # noqa: F401 - registers the rp.* tools (main.py does not import it yet)
from tests.conftest import fresh_data_dir

# NPO trial balance: (ledger, code, opening, final closing), debit positive.
#   opening cash and bank = 20,000 + 180,000 = 200,000; closing = 15,000 + 155,000 = 170,000
#   opening TB: -500,000 + 300,000 + 20,000 + 180,000 = 0; closing TB sums to 0 as well
NPO_TB = [("Corpus fund", "TR_EL001", -500000, -500000), ("Outstanding expenses", "TR_EL006", 0, -40000),
          ("Fixed assets at cost", "TR_AS007", 300000, 400000), ("Cash in hand", "TR_AS009", 20000, 15000),
          ("SBI savings", "TR_AS010", 180000, 155000), ("Government grants", "TR_IN010", 0, -300000),
          ("General donations", "TR_IN014", 0, -100000), ("Staff salaries", "TR_EX012", 0, 250000),
          ("Programme expenses", "TR_EX010", 0, 120000)]

# Cash-book: receipts 300,000 + 100,000 = 400,000; payments 210,000 + 120,000 + 100,000 = 430,000
#   200,000 + 400,000 - 430,000 = 170,000 = TB closing cash and bank
CY_BOOK = """Date,Head,Type,Amount
15-05-2025,Grants received,Receipt,300000
01-06-2025,TR_RP003,Receipt,"1,00,000"
31-03-2026,Staff salaries paid,Payment,210000
10-10-2025,Programme / project expenses paid,Payment,120000
12-12-2025,Purchase of fixed assets,Payment,100000
"""


def _b64(text):
    return base64.b64encode(text.encode()).decode()


def _setup(harness, entity="NPO", tb=NPO_TB, py=None):
    from backend import db
    c = harness.call_as("client.create", "t", "admin", {"name": f"RP {entity} Trust {len(tb)}"})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type=entity, fy="2025-26",
                       our_role="AUDIT")["eng_id"]
    for name, code, op, fin in tb:
        tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, opening, closing, final_closing, py_final) VALUES (?,?,?,?,?,?,?)",
                   (eng, name, "", op, fin, fin, (py or {}).get(name)))
        db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,'user',1.0,'confirmed')", (eng, tid, code))
    db.x("INSERT INTO raw_file(eng_id, kind, name, sha256, size, rows) VALUES (?,?,?,?,?,?)", (eng, "TB", "SYNTHETIC_TB.csv", f"rp{eng}", 1, len(tb)))
    return eng


def _imp(harness, eng, text, year="CY", opening=None, name="cashbook.csv"):
    args = {"eng_id": eng, "filename": name, "content_b64": _b64(text), "year": year}
    if opening is not None:
        args["opening"] = opening
    return harness.call_as("rp.import_cashbook", "u", "maker", args)


def _gen(harness, eng, **kw):
    return harness.call_as("rp.generate", "u", "maker", {"eng_id": eng, **kw})


def _row(rows, label, nth=0):
    return [r for r in rows if r["label"] == label][nth]


def test_receipts_and_payments_ties_to_tb_cash_and_bank():
    with fresh_data_dir():
        from backend import harness
        eng = _setup(harness)
        imp = _imp(harness, eng, CY_BOOK)
        assert imp["rows"] == 5 and imp["receipts"] == 400000.0 and imp["payments"] == 430000.0
        assert imp["heads_not_in_master"] == ["Staff salaries paid"]
        out = _gen(harness, eng)
        assert out["blocked"] is False and out["ties_ok"]
        rows = out["statement"]["rows"]
        assert all(r["statement"] == "RP" and {"kind", "label", "amount", "py_amount", "note"} <= set(r) for r in rows)
        assert _row(rows, "Cash on hand")["amount"] == 20000.0                 # opening
        assert _row(rows, "Cash on hand", 1)["amount"] == 15000.0              # closing
        assert _row(rows, "Total opening cash and bank")["amount"] == 200000.0
        assert _row(rows, "Donations received")["amount"] == 100000.0           # TR_RP003 resolved to its master label
        assert _row(rows, "Total receipts")["amount"] == 400000.0
        assert _row(rows, "Total payments")["amount"] == 430000.0
        assert _row(rows, "Total closing cash and bank")["amount"] == 170000.0
        # both sides of the account: 200,000 + 400,000 = 600,000 = 430,000 + 170,000
        assert _row(rows, "Total (opening balances and receipts)")["amount"] == 600000.0
        assert _row(rows, "Total (payments and closing balances)")["amount"] == 600000.0
        labels = [r["label"] for r in rows]
        # master heads in master order, the office's own head after them
        assert labels.index("Programme / project expenses paid") < labels.index("Purchase of fixed assets") < labels.index("Staff salaries paid")
        got = harness.call_as("rp.get", "u", "maker", {"eng_id": eng})
        assert got["generated"] and got["current"] and got["statement"]["rows"] == rows


def test_cash_mismatch_blocks_with_the_difference_and_is_not_forced():
    with fresh_data_dir():
        from backend import harness
        eng = _setup(harness)
        # fixed assets paid 99,000 instead of 100,000: 200,000 + 400,000 - 429,000 = 171,000; TB says 170,000; gap +1,000
        _imp(harness, eng, CY_BOOK.replace("Purchase of fixed assets,Payment,100000", "Purchase of fixed assets,Payment,99000"))
        out = _gen(harness, eng)
        assert out["blocked"] is True
        g = out["gaps"][0]
        assert g["year"] == "CY" and g["computed_closing"] == 171000.0 and g["tb_closing"] == 170000.0 and g["difference"] == 1000.0
        assert "1,000.00" in out["reasons"][0]
        assert harness.call_as("rp.get", "u", "maker", {"eng_id": eng})["generated"] is False


def test_bad_rows_are_all_reported_and_nothing_is_stored():
    with fresh_data_dir():
        from backend import db, harness
        eng = _setup(harness)
        bad = """Date,Head,Type,Amount
15-05-2025,Grants received,Payment,300000
01-06-2026,Donations received,Receipt,100000
,Rent paid,Paid,5000
,Rent paid,Payment,-5000
,Total,Payment,5000
,Opening balance cash,Receipt,5000
"""
        with pytest.raises(ValueError) as ex:
            _imp(harness, eng, bad)
        msg = str(ex.value)
        assert "Row 2" in msg and "receipt head in the master" in msg       # master receipt head typed as a payment
        assert "Row 3" in msg and "outside the year" in msg
        assert "Row 4" in msg and "Type must be Receipt or Payment" in msg
        assert "Row 5" in msg and "more than nil" in msg
        assert "Row 6" in msg and "total row" in msg
        assert "Row 7" in msg and "trial balance" in msg
        assert db.q1("SELECT COUNT(*) n FROM rp_cashbook WHERE eng_id=?", (eng,))["n"] == 0
        with pytest.raises(ValueError, match="missing: type"):
            _imp(harness, eng, "Head,Amount\nGrants received,100\n")


def test_capital_revenue_column_groups_heads_and_must_be_complete():
    with fresh_data_dir():
        from backend import harness
        eng = _setup(harness)
        book = """Head,Type,Amount,Capital/Revenue
Grants received,Receipt,300000,Revenue
Donations received,Receipt,100000,Revenue
Staff salaries paid,Payment,210000,Revenue
Programme / project expenses paid,Payment,120000,Revenue
Purchase of fixed assets,Payment,100000,Capital
"""
        _imp(harness, eng, book)
        rows = _gen(harness, eng)["statement"]["rows"]
        labels = [r["label"] for r in rows]
        assert "Revenue receipts" in labels and "Revenue payments" in labels and "Capital payments" in labels
        assert "Capital receipts" not in labels
        assert labels.index("Capital payments") < labels.index("Purchase of fixed assets")
        with pytest.raises(ValueError, match="some rows and blank on others"):
            _imp(harness, eng, book.replace("100000,Capital", "100000,"))


def test_prior_year_column_checked_when_opening_entered():
    with fresh_data_dir():
        from backend import harness
        py = {"Cash in hand": 20000, "SBI savings": 180000, "Corpus fund": -500000, "Fixed assets at cost": 300000}
        eng = _setup(harness, py=py)
        _imp(harness, eng, CY_BOOK)
        # PY: opening 180,000 + receipts 50,000 - payments 30,000 = 200,000 = PY closing per TB (20,000 + 180,000)
        pybook = "Date,Head,Type,Amount\n10-01-2025,Donations received,Receipt,50000\n,Administrative expenses paid,Payment,30000\n"
        _imp(harness, eng, pybook, year="PY", opening=180000)
        out = _gen(harness, eng)
        assert out["blocked"] is False and out["has_py"] and out["ties_ok"]
        rows = out["statement"]["rows"]
        assert _row(rows, "Total opening cash and bank")["py_amount"] == 180000.0
        assert _row(rows, "Donations received")["py_amount"] == 50000.0
        assert _row(rows, "Grants received")["py_amount"] == 0.0
        assert _row(rows, "Administrative expenses paid")["amount"] == 0.0
        assert _row(rows, "Total closing cash and bank")["py_amount"] == 200000.0
        assert _row(rows, "Cash on hand", 1)["py_amount"] == 20000.0
        assert any(t["name"] == "rp_opening_is_py_closing" and t["ok"] for t in out["tie_outs"])
        # wrong PY opening 170,000: 170,000 + 20,000 = 190,000 against 200,000; gap -10,000
        _imp(harness, eng, pybook, year="PY", opening=170000)
        out = _gen(harness, eng)
        assert out["blocked"] and out["gaps"][0]["year"] == "PY" and out["gaps"][0]["difference"] == -10000.0
        # without an opening it is derived (200,000 - 50,000 + 30,000 = 180,000) and the account says it is unchecked
        _imp(harness, eng, pybook, year="PY")
        out = _gen(harness, eng)
        assert not out["blocked"] and _row(out["statement"]["rows"], "Total opening cash and bank")["py_amount"] == 180000.0
        assert any("derived" in w for w in out["warnings"])


def test_stale_after_tb_change_and_entity_and_role_limits():
    with fresh_data_dir():
        from backend import db, harness
        eng = _setup(harness)
        _imp(harness, eng, CY_BOOK)
        assert not _gen(harness, eng)["blocked"]
        db.x("UPDATE tb_line SET final_closing=final_closing+1 WHERE eng_id=? AND ledger_name='Staff salaries'", (eng,))
        got = harness.call_as("rp.get", "u", "maker", {"eng_id": eng})
        assert got["generated"] and got["current"] is False
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("rp.generate", "bot", "agent", {"eng_id": eng})
        with pytest.raises(ValueError, match="opening only for the prior year"):
            _imp(harness, eng, CY_BOOK, opening=1)
        c = harness.call_as("client.create", "t", "admin", {"name": "RP company"})
        co = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1",
                          fy="2025-26", our_role="AUDIT")["eng_id"]
        with pytest.raises(ValueError, match="not prepared for companies"):
            harness.call_as("rp.get", "u", "maker", {"eng_id": co})


def test_aop_uses_its_own_master_heads():
    with fresh_data_dir():
        from backend import harness
        # opening 50,000; receipts 400,000; payments 250,000 -> closing 200,000 = TB cash
        tb = [("Members fund", "AO_EL001", -50000, -200000), ("Sundry creditors aop", "AO_EL020", 0, -50000),
              ("Fixed assets at cost", "AO_AS009", 0, 150000), ("Cash in hand", "AO_AS011", 50000, 200000),
              ("Maintenance charges", "AO_IN001", 0, -400000), ("Security and housekeeping", "AO_EX010", 0, 300000)]
        eng = _setup(harness, "AOP_BOI", tb)
        _imp(harness, eng, "Head,Type,Amount\nMaintenance receipts,Receipt,400000\nMaintenance expenses paid,Payment,250000\n")
        out = _gen(harness, eng)
        assert not out["blocked"] and out["format"] == "AOP"
        assert _row(out["statement"]["rows"], "Total closing cash and bank")["amount"] == 200000.0
