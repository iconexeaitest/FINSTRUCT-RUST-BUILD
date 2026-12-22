"""Mapped trial balance (Ref code column), the shipped templates, and the intake / database robustness fixes. SYNTHETIC data only."""
import csv
import os
import sqlite3

import pytest

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_PY, DIV1_TB

APP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def _eng(harness, name="Mapped Co"):
    c = harness.call_as("client.create", "t", "admin", {"name": name})
    return harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1",
                        fy="2025-26", our_role="AUDIT")["eng_id"]


def _csv(tmp_path, rows, name="MAPPED_TB.csv"):
    d = tmp_path / "in"
    d.mkdir(exist_ok=True)
    with open(d / name, "w", newline="", encoding="utf-8-sig") as fh:
        w = csv.writer(fh)
        w.writerow(["Ref code", "Name as per Books", "Final Closing CY", "Prev Year Figure"])
        w.writerows(rows)
    return str(d)


def _good_rows():
    return [[code, name, fin, DIV1_PY[name]] for name, code, fin, _ in DIV1_TB]


def test_mapped_csv_loads_codes_as_proposals(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _eng(harness)
        out = harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": _csv(tmp_path, _good_rows())})
        assert out["status"] == "done", out.get("blocked_reason")
        rows = db.q("SELECT t.ledger_name, m.code, m.source, m.status FROM tb_line t JOIN mapping m ON m.tb_line_id=t.id WHERE t.eng_id=?", (eng,))
        assert len(rows) == len(DIV1_TB)
        assert {r["source"] for r in rows} == {"tb_file"} and {r["status"] for r in rows} == {"proposed"}
        assert {r["ledger_name"]: r["code"] for r in rows} == {n: c for n, c, _, _ in DIV1_TB}
        assert db.q1("SELECT py_final FROM tb_line WHERE eng_id=? AND ledger_name=?", (eng, DIV1_TB[0][0]))["py_final"] is not None


def test_bad_ref_code_blocks_before_loading(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _eng(harness)
        rows = _good_rows()
        rows[1][0] = "NOT_A_CODE"
        out = harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": _csv(tmp_path, rows)})
        assert out["status"] == "blocked" and "NOT_A_CODE" in out["blocked_reason"]
        assert db.q1("SELECT COUNT(*) n FROM tb_line WHERE eng_id=?", (eng,))["n"] == 0


def test_rows_without_ref_code_are_still_proposed(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        eng = _eng(harness)
        rows = _good_rows()
        rows[0][0] = ""
        out = harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": _csv(tmp_path, rows)})
        assert out["status"] == "done"
        srcs = {r["ledger_name"]: r["source"] for r in db.q("SELECT t.ledger_name, m.source FROM tb_line t JOIN mapping m ON m.tb_line_id=t.id WHERE t.eng_id=?", (eng,))}
        assert srcs[DIV1_TB[0][0]] != "tb_file" and srcs[DIV1_TB[1][0]] == "tb_file"


def test_template_xlsx_without_cached_formulas_loads(tmp_path):
    """The xlsx template is written by openpyxl, so its formula cells have no cached values: still readable."""
    with fresh_data_dir():
        from openpyxl import load_workbook
        from backend import db, harness
        eng = _eng(harness)
        wb = load_workbook(os.path.join(APP, "templates", "Mapped-TB-template-DIV1.xlsx"))
        ws = wb["Mapped_TB"]
        for i, (name, code, fin, _) in enumerate(DIV1_TB):
            r = 2 + i
            ws[f"A{r}"], ws[f"G{r}"], ws[f"K{r}"], ws[f"O{r}"] = code, name, fin, DIV1_PY[name]
        d = tmp_path / "x"
        d.mkdir()
        wb.save(d / "TB_filled.xlsx")
        out = harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": str(d)})
        assert out["status"] == "done", out.get("blocked_reason")
        assert db.q1("SELECT COUNT(*) n FROM mapping WHERE eng_id=? AND source='tb_file'", (eng,))["n"] == len(DIV1_TB)


def test_every_template_exists_and_codes_are_in_its_master():
    from openpyxl import load_workbook
    from backend import masters_loader
    for fmt in masters_loader.FORMATS:
        wb = load_workbook(os.path.join(APP, "templates", f"Mapped-TB-template-{fmt}.xlsx"))
        codes = {r[0].value for r in wb["SchIII_Master"].iter_rows(min_row=2) if r[0].value}
        assert codes == {ln["code"] for ln in masters_loader.master_lines(fmt) if ln.get("statement") not in ("RP", "SOCE")}
        assert os.path.isfile(os.path.join(APP, "templates", f"Mapped-TB-template-{fmt}.csv"))


def test_failed_write_does_not_leave_a_transaction_open():
    with fresh_data_dir():
        from backend import db
        db.x("INSERT INTO client(name) VALUES ('dup')") if False else None
        c = db.connect()
        db.x("CREATE TABLE IF NOT EXISTS t_u(a INTEGER UNIQUE)")
        db.x("INSERT INTO t_u(a) VALUES (1)")
        with pytest.raises(sqlite3.IntegrityError):
            db.x("INSERT INTO t_u(a) VALUES (1)")
        assert not c.in_transaction


def test_store_raw_file_survives_a_duplicate_insert(tmp_path, monkeypatch):
    with fresh_data_dir():
        from backend import db, harness, intake
        eng = _eng(harness)
        p = tmp_path / "a.csv"
        p.write_text("Ledger,Final Closing CY\nCash,1\n", encoding="utf-8")
        first, sha, dup = intake._store_raw_file(eng, str(p), "a.csv", "TB")
        assert not dup
        real = db.q1
        calls = {"n": 0}

        def blind(sql, args=()):      # the duplicate check misses the row, as in a race with another request
            if "FROM raw_file" in sql and calls["n"] == 0:
                calls["n"] += 1
                return None
            return real(sql, args)
        monkeypatch.setattr(db, "q1", blind)
        again, _, dup2 = intake._store_raw_file(eng, str(p), "a.csv", "TB")
        assert again == first and dup2


SAMPLES = [("1-Company-DivisionI-NonIndAS", "COMPANY", "DIV1"), ("2-Company-DivisionII-IndAS", "COMPANY", "DIV2"),
           ("3-LLP", "LLP", None), ("4-Partnership", "PARTNERSHIP", None), ("5-Proprietorship", "PROPRIETORSHIP", None),
           ("6-AOP-BOI", "AOP_BOI", None), ("7-Trust-NPO", "NPO", None)]


@pytest.mark.parametrize("folder,et,div", SAMPLES)
def test_pack_mapped_samples_load_and_agree_with_the_answer_key(folder, et, div):
    d = os.path.join(os.path.dirname(APP), "dist", "pack-src", "sample-data", folder)
    if not os.path.isdir(d):
        pytest.skip("pack sources not present")
    with fresh_data_dir():
        from backend import db, harness
        c = harness.call_as("client.create", "t", "admin", {"name": f"S {folder}"})
        kw = dict(client_id=c["client_id"], entity_type=et, fy="2025-26", our_role="AUDIT")
        if div:
            kw["division"] = div
        eng = harness.call("engagement.create", role="admin", **kw)["eng_id"]
        out = harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": os.path.join(d, "mapped-version")})
        assert out["status"] == "done", out.get("blocked_reason")
        key = {r["Ledger"]: r["Master line code"] for r in csv.DictReader(open(os.path.join(d, "MAPPING-ANSWER-KEY.csv"), encoding="utf-8-sig"))}
        got = {r["ledger_name"]: r["code"] for r in db.q("SELECT t.ledger_name, m.code FROM tb_line t JOIN mapping m ON m.tb_line_id=t.id WHERE t.eng_id=?", (eng,))}
        assert got == key
