"""S10: exported figures equal the figures on screen (Excel, Word, PDF); sign-off locks; rollover carries the prior-year
column; the client file round-trips. All data is SYNTHETIC."""
import json
import os
import re

import pytest

from tests.conftest import fresh_data_dir
from tests.test_agents import _drive, _eng, _folder, _register
from tests.test_statements import DIV1_TB, _gen, _row


def _signed(harness, tmp_path, name="Finish Co"):
    eng = _eng(harness, name=name)
    _register(harness, eng)
    r = _drive(harness, eng, _folder(tmp_path))
    assert r["complete"]
    return eng


def test_indian_grouping_brackets_and_nil():
    from backend.finish import inr
    assert inr(1234567.5) == "12,34,567.50" and inr(-100000) == "(1,00,000.00)" and inr(0) == "-" and inr(None) == "" and inr(999.99) == "999.99"
    assert inr(123456789.1) == "12,34,56,789.10"


def test_exports_equal_the_figures_on_screen(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        from backend.finish import inr
        eng = _signed(harness, tmp_path)
        screen = harness.call_as("statements.generate", "u", "maker", {"eng_id": eng})
        # Excel: every row of every statement, label and both columns, exactly
        x = harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "xlsx"})
        import openpyxl
        wb = openpyxl.load_workbook(x["path"])
        for key, st in screen["statements"].items():
            ws = wb[key]
            got = [(r[0], r[2], r[3] if ws.max_column >= 4 else None) for r in ws.iter_rows(min_row=3, values_only=True)]
            want = [(r["label"], r.get("amount"), r.get("py_amount")) for r in st["rows"]]
            assert got == want, key
        notes = {}
        cur = None
        for r in wb["Notes"].iter_rows(min_row=2, values_only=True):
            if r[0] is not None:
                cur = r[0]
                notes[cur] = {}
            elif r[1] == "Total":
                notes[cur]["Total"] = r[2]
            else:
                notes[cur][r[1]] = r[2]
        for n in screen["notes"]:
            assert notes[n["no"]]["Total"] == n["total"]
            assert {r["label"]: r["amount"] for r in n["rows"]} == {k: v for k, v in notes[n["no"]].items() if k != "Total"}
        assert wb["Cover"]["A4"].value == "DRAFT - not signed off"
        # Word: the formatted amount in every table row
        d = harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "docx"})
        from docx import Document
        doc = Document(d["path"])
        cells = [[c.text for c in row.cells] for t in doc.tables for row in t.rows]
        for key, st in screen["statements"].items():
            for r in st["rows"]:
                if r.get("amount") is not None:
                    assert any(c[0] == r["label"] and c[2] == inr(r["amount"]) for c in cells), (key, r["label"])
        # PDF: every formatted amount of the balance sheet and profit and loss appears in the text
        p = harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "pdf"})
        from pypdf import PdfReader
        text = re.sub(r"\s+", " ", " ".join(pg.extract_text() for pg in PdfReader(p["path"]).pages))
        for key in ("BS", "PL"):
            for r in screen["statements"][key]["rows"]:
                if r.get("amount") not in (None, 0):
                    assert inr(r["amount"]) in text, (key, r["label"], inr(r["amount"]))
        assert "DRAFT - not signed off" in text
        assert all(os.path.isfile(f["path"]) for f in (x, d, p)) and x["signed_off"] is False   # exported before sign-off


def test_export_refused_when_statements_are_stale_or_a_tie_fails():
    with fresh_data_dir():
        from backend import harness
        from tests.test_statements import _setup
        eng, ids = _setup(harness, DIV1_TB, "DIV1")
        with pytest.raises(ValueError):
            harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "pdf"})           # nothing generated
        _gen(harness, eng)
        harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "xlsx"})
        harness.call_as("adjust.post", "u", "maker", {"eng_id": eng, "narration": "Late entry", "lines": [
            {"tb_line_id": ids["Salaries"], "debit": 10}, {"tb_line_id": ids["Cash in hand"], "credit": 10}]})
        with pytest.raises(ValueError):
            harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "xlsx"})           # the TB moved


def test_signoff_locks_everything_and_unlock_is_admin_only_and_logged(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _signed(harness, tmp_path)
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("finish.signoff", "m", "maker", {"eng_id": eng})
        rec = harness.call_as("finish.signoff", "d", "checker", {"eng_id": eng, "note": "Signed off in the synthetic test"})
        assert rec["by"] == "d" and db.q1("SELECT status FROM engagement WHERE id=?", (eng,))["status"] == "locked"
        for name, args in (("adjust.post", {"narration": "Post lock", "lines": []}), ("statements.generate", {}), ("mapping.propose_all", {}),
                           ("fa.save_asset", {"asset": {}}), ("applicability.set_fact", {"key": "place", "value": "X", "evidence": "abc"}),
                           ("finish.edit_document", {"doc_type": "BOARD_REPORT", "text": "x", "reason": "reason"}), ("agent.run", {"graph_name": "review"})):
            with pytest.raises(harness.PermissionDenied) as ex:
                harness.call_as(name, "u", "maker" if name != "agent.run" else "agent", {"eng_id": eng, **args})
            assert "locked" in str(ex.value)
        out = harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "pdf"})       # exports still work, and say so
        assert out["signed_off"] and not out["name"].endswith("_DRAFT.pdf")
        assert harness.call_as("finish.status", "u", "maker", {"eng_id": eng})["locked"]
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("finish.unlock", "c", "checker", {"eng_id": eng, "reason": "Need to correct"})
        with pytest.raises(ValueError):
            harness.call_as("finish.unlock", "a", "admin", {"eng_id": eng, "reason": "no"})
        harness.call_as("finish.unlock", "a", "admin", {"eng_id": eng, "reason": "Client sent a corrected invoice"})
        log = harness.call_as("finish.edit_log", "u", "maker", {"eng_id": eng})["rows"]
        assert any(r["new_value"] == "open" and r["reason"] == "Client sent a corrected invoice" for r in log)
        from backend.agents import engagement
        assert not engagement.is_approved(eng)                                                   # the approval went with the lock
        harness.call_as("adjust.post", "u", "maker", {"eng_id": eng, "narration": "After unlock", "lines": [
            {"ledger_name": "Salaries", "debit": 1}, {"ledger_name": "Cash in hand", "credit": 1}]})


def test_signoff_refused_while_findings_are_open():
    with fresh_data_dir():
        from backend import harness
        from tests.test_agents import _stage
        eng, _ = _stage(harness, DIV1_TB)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        _gen(harness, eng)
        harness.call_as("statements.approve", "c", "checker", {"eng_id": eng})
        from backend import db
        db.x("INSERT INTO finding(eng_id, source, code, severity, title, detail, status) VALUES (?,?,?,?,?,?,'open')", (eng, "a_disclosure", "x", "warn", "Open item", "d"))
        with pytest.raises(ValueError) as ex:
            harness.call_as("finish.signoff", "d", "checker", {"eng_id": eng})
        assert "finding(s) are open" in str(ex.value)


def test_edit_document_keeps_history_and_logs(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _signed(harness, tmp_path)
        d = db.q1("SELECT path FROM document WHERE eng_id=? AND doc_type='BOARD_REPORT'", (eng,))
        old = open(d["path"], encoding="utf-8").read()
        harness.call_as("finish.edit_document", "u", "maker", {"eng_id": eng, "doc_type": "BOARD_REPORT", "text": old + "\nAdded paragraph.", "reason": "Wording agreed with the director"})
        assert open(d["path"], encoding="utf-8").read().endswith("Added paragraph.")
        hist = os.listdir(os.path.join(os.path.dirname(d["path"]), "history"))
        assert len(hist) == 1 and open(os.path.join(os.path.dirname(d["path"]), "history", hist[0]), encoding="utf-8").read() == old
        log = harness.call_as("finish.edit_log", "u", "maker", {"eng_id": eng})["rows"]
        assert any(r["tbl"] == "document" and r["reason"] == "Wording agreed with the director" for r in log)


def test_rollover_opens_next_year_with_prior_year_equal_to_last_years_closing(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _signed(harness, tmp_path)
        with pytest.raises(ValueError):                                                          # only from a signed-off year
            harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})
        harness.call_as("finish.signoff", "d", "checker", {"eng_id": eng})
        before = {(r["statement"], r["label"]): r["amount"] for r in db.q("SELECT statement, label, amount FROM fs_line WHERE eng_id=?", (eng,))}
        r = harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})
        new = r["eng_id"]
        assert r["fy"] == "2026-27"
        with pytest.raises(ValueError):
            harness.call_as("finish.rollover", "u", "maker", {"eng_id": eng})                    # not twice
        out = harness.call_as("statements.generate", "u", "maker", {"eng_id": new})
        assert not out["blocked"], out.get("reasons")
        for st in ("BS", "PL"):
            for row in out["statements"][st]["rows"]:
                if row["kind"] in ("line", "total") and row.get("py_amount"):
                    assert before[(st, row["label"])] == row["py_amount"], (st, row["label"])
        assert any(row.get("py_amount") for row in out["statements"]["BS"]["rows"])
        # the asset register rolled forward: closing becomes opening
        assert db.q1("SELECT COUNT(*) n FROM fa_asset WHERE eng_id=?", (new,))["n"] >= 1
        # importing next year's file fills the prior-year column from the carry
        import csv
        d = tmp_path / "next"
        d.mkdir()
        with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(["Ledger", "Final Closing CY"])
            for name, code, fin, _ in DIV1_TB:
                w.writerow([name, fin])
            w.writerow(["Depreciation", 38000])
        # keep the TB balanced: depreciation was posted last year, so this year's file drops it by crediting accumulated depreciation
        with open(d / "SYNTHETIC_TB.csv", "w", newline="", encoding="utf-8") as fh:
            w = csv.writer(fh)
            w.writerow(["Ledger", "Final Closing CY"])
            for name, code, fin, _ in DIV1_TB:
                w.writerow([name, fin])
        harness.call_as("intake.run", "u", "maker", {"eng_id": new, "folder": str(d)})
        pys = db.q("SELECT ledger_name, py_final FROM tb_line WHERE eng_id=? AND ledger_name IN ('Sales', 'Cash in hand')", (new,))
        assert all(p["py_final"] is not None for p in pys)


def test_client_file_round_trip_keeps_the_signed_off_state(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        from backend.agents import engagement
        eng = _signed(harness, tmp_path)
        harness.call_as("finish.signoff", "d", "checker", {"eng_id": eng})
        cid = db.q1("SELECT client_id FROM engagement WHERE id=?", (eng,))["client_id"]
        with pytest.raises(harness.PermissionDenied):
            harness.call_as("finish.client_import", "m", "maker", {"path": "x"})
        out = harness.call_as("finish.client_export", "a", "admin", {"client_id": cid})
        imp = harness.call_as("finish.client_import", "a", "admin", {"path": out["path"]})
        assert imp["name"].startswith("Finish Co (imported")
        new = db.q1("SELECT id, status FROM engagement WHERE client_id=?", (imp["client_id"],))
        assert new["status"] == "locked"
        for t in ("tb_line", "mapping", "fs_line", "note", "fa_asset", "finding", "document"):
            assert db.q1(f"SELECT COUNT(*) n FROM {t} WHERE eng_id=?", (new["id"],))["n"] == db.q1(f"SELECT COUNT(*) n FROM {t} WHERE eng_id=?", (eng,))["n"], t
        assert engagement.is_frozen(new["id"]) and engagement.is_approved(new["id"])             # fingerprints are content based
        assert all(os.path.isfile(d["path"]) for d in db.q("SELECT path FROM document WHERE eng_id=?", (new["id"],)))
        # a tampered file is refused
        import zipfile
        bad = str(tmp_path / "bad.zip")
        with zipfile.ZipFile(out["path"]) as zi, zipfile.ZipFile(bad, "w") as zo:
            zo.writestr("client.json", zi.read("client.json").replace(b"Finish Co", b"Other Co"))
            zo.writestr("manifest.json", zi.read("manifest.json"))
        with pytest.raises(ValueError):
            harness.call_as("finish.client_import", "a", "admin", {"path": bad})


def test_download_endpoint_needs_a_session_and_blocks_path_tricks(tmp_path):
    with fresh_data_dir():
        from fastapi.testclient import TestClient
        from backend import harness, main, settings
        from tests.test_agents import _stage
        settings.create_user("admin1", "Synthetic-Pass-2026", "admin")
        tok = settings.login("admin1", "Synthetic-Pass-2026")["token"]
        eng, _ = _stage(harness, DIV1_TB)
        harness.call_as("closing.freeze", "c", "checker", {"eng_id": eng})
        _gen(harness, eng)
        x = harness.call_as("finish.export", "u", "maker", {"eng_id": eng, "fmt": "xlsx"})
        c = TestClient(main.app)
        assert c.get(x["download"]).status_code == 401
        r = c.get(x["download"], headers={"X-FinStruct-Token": tok})
        assert r.status_code == 200 and r.content[:2] == b"PK"
        assert c.get(f"/api/download/{eng}/..%2Ffinstruct.db", headers={"X-FinStruct-Token": tok}).status_code in (400, 404)
        assert c.get(f"/api/download/{eng}/nothing.xlsx", headers={"X-FinStruct-Token": tok}).status_code == 404
