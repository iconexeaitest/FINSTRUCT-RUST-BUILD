"""Regression tests for the reviewer findings on S10 (13-11-2026)."""
import csv
import hashlib
import json
import os
import zipfile

import pytest

from tests.conftest import fresh_data_dir
from tests.test_finish import _signed
from tests.test_statements import DIV1_TB


def test_excel_number_formats_group_the_indian_way_for_every_size():
    from backend.finish import xl_format
    assert xl_format(5) == "0.00" and xl_format(-5) == "(0.00)"
    assert xl_format(1234) == "##\\,##0.00" and xl_format(123456) == "##\\,##\\,##0.00"
    assert xl_format(12345678) == "##\\,##\\,##\\,##0.00"
    assert xl_format(-1499242200) == "(##\\,##\\,##\\,##\\,##0.00)"
    assert xl_format(150124220000) == "##\\,##\\,##\\,##\\,##\\,##0.00"


def test_formula_like_labels_stay_text_and_control_characters_are_stripped(tmp_path):
    with fresh_data_dir():
        from backend import harness
        eng = _signed(harness, tmp_path)
        spec = harness.call_as("layout.starter", "u", "maker", {"eng_id": eng})["spec"]
        for it in spec["statements"]["BS"]:
            if it["type"] == "line" and it["label"] == "Share capital":
                it["label"] = '=HYPERLINK("http://evil.example","Capital")'
            if it["type"] == "line" and it["label"] == "Trade payables":
                it["label"] = "Pay\x07ables"
        harness.call_as("layout.save", "u", "maker", {"eng_id": eng, "name": "Odd", "spec": spec})
        harness.call_as("statements.generate", "u", "maker", {"eng_id": eng, "layout": "Odd"})
        import openpyxl
        x = harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "xlsx"})
        ws = openpyxl.load_workbook(x["path"])["BS"]
        cell = next(c for row in ws.iter_rows() for c in row if isinstance(c.value, str) and c.value.startswith("=HYPERLINK"))
        assert cell.data_type == "s"
        assert any(c.value == "Payables" for row in ws.iter_rows() for c in row)
        for fmt in ("docx", "pdf"):
            harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": fmt})


def test_one_person_cannot_approve_and_sign_off_unless_the_office_allows_it(tmp_path):
    with fresh_data_dir():
        from backend import harness, settings
        eng = _signed(harness, tmp_path)
        with pytest.raises(ValueError) as ex:
            harness.call_as("finish.signoff", "c", "checker", {"eng_id": eng})
        assert "cannot also sign off" in str(ex.value)
        settings.office_set("signoff_same_person_allowed", "yes")
        assert harness.call_as("finish.signoff", "c", "checker", {"eng_id": eng})["by"] == "c"


def test_unlock_moves_signed_exports_aside(tmp_path):
    with fresh_data_dir():
        from backend import harness
        eng = _signed(harness, tmp_path)
        harness.call_as("finish.signoff", "d", "checker", {"eng_id": eng})
        harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "pdf"})
        names = [f["name"] for f in harness.call_as("finish.exports", "u", "maker", {"eng_id": eng})["files"]]
        assert any(n.endswith(".pdf") and "_DRAFT" not in n for n in names)
        harness.call_as("finish.unlock", "a", "admin", {"eng_id": eng, "reason": "Client sent a corrected invoice"})
        names = [f["name"] for f in harness.call_as("finish.exports", "u", "maker", {"eng_id": eng})["files"]]
        assert not any(n.endswith(".pdf") for n in names)


def test_rollover_keeps_ledgers_the_new_file_drops(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _signed(harness, tmp_path)
        harness.call_as("finish.signoff", "d", "checker", {"eng_id": eng})
        parent_profit = db.q1("SELECT amount FROM fs_line WHERE eng_id=? AND statement='PL' AND label='Profit for the year'", (eng,))["amount"]
        new = harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})["eng_id"]
        d = tmp_path / "nextyear"
        d.mkdir()
        with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(["Ledger", "Final Closing CY"])
            for name, code, fin, _ in DIV1_TB:               # the depreciation ledger created last year is NOT in this file
                w.writerow([name, fin])
        harness.call_as("intake.run", "u", "maker", {"eng_id": new, "folder": str(d)})
        assert db.q1("SELECT COUNT(*) n FROM tb_line WHERE eng_id=? AND ledger_name='Depreciation'", (new,))["n"] == 1
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": new})
        pl = next(r for r in out["statements"]["PL"]["rows"] if r["label"] == "Profit for the year")
        assert pl["py_amount"] == parent_profit


def test_rollover_keeps_duplicate_ledger_names_apart(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        from tests.test_agents import _stage
        eng, _ = _stage(harness, DIV1_TB)
        for amt in (500, 700):
            db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, ledger_key, final_closing) VALUES (?,?,?,?,?)", (eng, "Dup ledger", "", "dup ledger|", amt))
        db.x("UPDATE engagement SET status='locked' WHERE id=?", (eng,))
        new = harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})["eng_id"]
        carry = sorted(r["py_final"] for r in db.q("SELECT py_final FROM py_carry WHERE eng_id=? AND ledger_name='Dup ledger'", (new,)))
        assert carry == [500.0, 700.0]
        d = tmp_path / "dups"
        d.mkdir()
        with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(["Ledger", "Final Closing CY"])
            for name, code, fin, _ in DIV1_TB:
                w.writerow([name, fin])
            w.writerow(["Dup ledger", 0])
            w.writerow(["Dup ledger", 0])
        harness.call_as("intake.run", "u", "maker", {"eng_id": new, "folder": str(d)})
        got = sorted(r["py_final"] for r in db.q("SELECT py_final FROM tb_line WHERE eng_id=? AND ledger_name='Dup ledger'", (new,)))
        assert got == [500.0, 700.0]


def test_a_crafted_client_file_cannot_inject_sql_and_repeated_imports_get_distinct_names(tmp_path):
    with fresh_data_dir():
        from backend import db, harness, settings
        eng = _signed(harness, tmp_path)
        cid = db.q1("SELECT client_id FROM engagement WHERE id=?", (eng,))["client_id"]
        settings.create_user("victim", "Synthetic-Pass-2026", "maker")
        out = harness.call_as("finish.client_export", "a", "admin", {"client_id": cid})
        with zipfile.ZipFile(out["path"]) as z:
            data = json.loads(z.read("client.json"))
        row = data["engagements"][0]["tables"]["note"][0]
        row["code) SELECT ?, pwhash FROM app_user WHERE ? --"] = 1
        raw = json.dumps(data).encode()
        bad = str(tmp_path / "crafted.zip")
        with zipfile.ZipFile(bad, "w") as zo:
            zo.writestr("client.json", raw)
            zo.writestr("manifest.json", json.dumps({"sha256": hashlib.sha256(raw).hexdigest(), "engagements": 1}))
        imp = harness.call_as("finish.client_import", "a", "admin", {"path": bad})
        notes = db.q("SELECT code FROM note WHERE eng_id=(SELECT id FROM engagement WHERE client_id=?)", (imp["client_id"],))
        assert notes and not any("$" in str(n["code"]) for n in notes)
        a = harness.call_as("finish.client_import", "a", "admin", {"path": out["path"]})
        b = harness.call_as("finish.client_import", "a", "admin", {"path": out["path"]})
        assert a["name"] != b["name"]
        e2 = db.q1("SELECT settings FROM engagement WHERE client_id=?", (a["client_id"],))
        assert "imported_from_file" in json.loads(e2["settings"])
        assert db.q1("SELECT raw_file_id FROM tb_line WHERE eng_id=(SELECT id FROM engagement WHERE client_id=?) LIMIT 1", (a["client_id"],))["raw_file_id"] is None
