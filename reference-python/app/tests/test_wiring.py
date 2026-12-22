"""The R&P and consolidation outputs reach the export pack, and the new tables round-trip through the client file.
All data is SYNTHETIC."""
import json
import zipfile

from tests.conftest import fresh_data_dir
from tests.test_consol import PARENT, SUB, _eng as _co_eng, _gen as _co_gen, _pair, _sub
from tests.test_rp import CY_BOOK, NPO_TB, _gen as _rp_gen, _imp, _setup as _rp_setup


def test_tools_are_registered_by_the_app():
    import backend.main  # noqa: F401
    from backend import harness
    for name in ("eps.compute", "tax.inputs", "tax.current", "tax.deferred", "tax.reconciliation", "rp.generate", "rp.get",
                 "rp.import_cashbook", "consol.group_create", "consol.eliminations", "consol.generate", "consol.get"):
        assert name in harness.REGISTRY, name


def test_rp_in_pack_exports_and_round_trips(tmp_path):
    with fresh_data_dir():
        from backend import db, finish, harness
        eng = _rp_setup(harness)
        st = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        assert not st["blocked"], st.get("reasons")
        assert finish.load_pack(eng)["extra"] == []
        _imp(harness, eng, CY_BOOK)
        out = _rp_gen(harness, eng)
        assert out["blocked"] is False
        pk = finish.load_pack(eng)
        assert [x["sheet"] for x in pk["extra"]] == ["R&P"]
        want = [(r["label"], r["amount"]) for r in out["statement"]["rows"]]
        import openpyxl
        x = harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "xlsx"})
        ws = openpyxl.load_workbook(x["path"])["R&P"]
        assert [(r[0], r[2]) for r in ws.iter_rows(min_row=3, values_only=True)] == want
        for fmt in ("docx", "pdf"):
            assert harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": fmt})["path"]
        cid = db.q1("SELECT client_id FROM engagement WHERE id=?", (eng,))["client_id"]
        exp = harness.call_as("finish.client_export", "a", "admin", {"client_id": cid})
        with zipfile.ZipFile(exp["path"]) as z:
            T = json.loads(z.read("client.json"))["engagements"][0]["tables"]
        assert len(T["rp_cashbook"]) == 5 and len(T["rp_import"]) == 1 and len(T["rp_result"]) == 1
        imp = harness.call_as("finish.client_import", "a", "admin", {"path": exp["path"]})
        new = db.q1("SELECT id FROM engagement WHERE client_id=?", (imp["client_id"],))["id"]
        assert db.q1("SELECT COUNT(*) n FROM rp_cashbook WHERE eng_id=?", (new,))["n"] == 5
        assert db.q1("SELECT rows FROM rp_import WHERE eng_id=? AND year='CY'", (new,))["rows"] == 5
        assert db.q1("SELECT payload FROM rp_result WHERE eng_id=?", (new,))["payload"] == db.q1("SELECT payload FROM rp_result WHERE eng_id=?", (eng,))["payload"]


def test_stale_rp_is_not_exported():
    with fresh_data_dir():
        from backend import db, finish, harness
        eng = _rp_setup(harness)
        harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        _imp(harness, eng, CY_BOOK)
        assert _rp_gen(harness, eng)["blocked"] is False
        _imp(harness, eng, CY_BOOK.replace("300000", "310000"))
        assert finish.load_pack(eng)["extra"] == []


def test_consolidation_in_pack_and_tax_tables_round_trip():
    with fresh_data_dir():
        from backend import db, finish, harness
        p = _co_eng(harness, "P Ltd", PARENT)
        s = _co_eng(harness, "S Ltd", SUB)
        db.x("INSERT INTO tax_setting(eng_id, regime, evidence) VALUES (?,?,?)", (p, "normal", "synthetic"))
        db.x("INSERT INTO tax_item(eng_id, kind, section, description, amount, reason) VALUES (?,?,?,?,?,?)", (p, "disallowance", "37(1)", "Penalty", 1000, "synthetic"))
        assert not harness.call_as("statements.generate", "u", "maker", {"eng_id": p})["blocked"]
        harness.call_as("consol.group_create", "u", "maker", {"eng_id": p, "subsidiaries": [_sub(s)]})
        _pair(harness, p, s)
        assert _co_gen(harness, p)["blocked"] is False
        pk = finish.load_pack(p)
        assert [x["sheet"] for x in pk["extra"]] == ["Consol BS", "Consol PL"]
        import openpyxl
        x = harness.call_as("finish.export", "u", "maker", {"eng_id": p, "fmt": "xlsx"})
        ws = openpyxl.load_workbook(x["path"])["Consol BS"]
        assert ("Total assets", 804000.0) in [(r[0], r[2]) for r in ws.iter_rows(min_row=3, values_only=True)]
        for fmt in ("docx", "pdf"):
            assert harness.call_as("finish.export", "u", "maker", {"eng_id": p, "fmt": fmt})["path"]
        cid = db.q1("SELECT client_id FROM engagement WHERE id=?", (p,))["client_id"]
        exp = harness.call_as("finish.client_export", "a", "admin", {"client_id": cid})
        imp = harness.call_as("finish.client_import", "a", "admin", {"path": exp["path"]})
        newp, news = db.q1("SELECT id FROM engagement WHERE client_id=?", (imp["client_id"],))["id"], s
        assert db.q1("SELECT regime FROM tax_setting WHERE eng_id=?", (newp,))["regime"] == "normal"
        assert db.q1("SELECT description FROM tax_item WHERE eng_id=?", (newp,))["description"] == "Penalty"
        g = db.q1("SELECT * FROM consol_group WHERE parent_eng_id=?", (newp,))
        assert g and db.q1("SELECT eng_id FROM consol_member WHERE group_id=?", (g["id"],))["eng_id"] == news
        el = db.q1("SELECT eng_a, eng_b FROM consol_elim WHERE group_id=?", (g["id"],))
        assert (el["eng_a"], el["eng_b"]) == (newp, news)
