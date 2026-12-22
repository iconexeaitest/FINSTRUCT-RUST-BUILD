"""Regression tests for the 14 findings of plan/evidence/S2-review.md (F1-F14). Each one was run against the
unfixed S2 code first and failed there (see plan/evidence/S2-defects.md); all trial balances are synthetic."""
import base64
import csv
import os
import time

import pytest

from tests.conftest import fresh_data_dir

HD = ["Particulars", "Closing Balance"]


def _csv(path, rows):
    with open(path, "w", newline="", encoding="utf-8") as f:
        csv.writer(f).writerows(rows)


def _eng(h, entity_type="LLP", fy="2025-26", client_id=None, name="Fix Co", division=None):
    if client_id is None:
        client_id = h.call_as("client.create", "tester", "admin", {"name": name})["client_id"]
    e = h.call("engagement.create", role="admin", client_id=client_id, entity_type=entity_type, division=division,
               fy=fy, our_role="AUDIT")["eng_id"]
    return client_id, e


def _run(h, eng, folder, role="maker", **kw):
    return h.call_as("intake.run", "tester", role, {"eng_id": eng, "folder": str(folder), **kw})


def _call(h, tool, role="maker", **kw):
    return h.call_as(tool, "tester", role, kw)


def _tb_line(eng, name, amount):
    from backend import db
    return db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, final_closing) VALUES (?,?,?,?)",
                (eng, name, "", amount))


def _confirmed(eng, tb_id, code, source="user"):
    from backend import db
    db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status) VALUES (?,?,?,?,1.0,'confirmed')",
         (eng, tb_id, code, source))


# ------------------------------------------------------------------------------------------------ F1
def test_f1_reimport_keeps_confirmed_mappings_with_the_right_ledgers(tmp_path):
    with fresh_data_dir():
        from backend import db, harness as h
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD, ["Freehold land", "1000"], ["Capital", "(600)"], ["Bank loan", "(400)"]])
        assert _run(h, e, tmp_path)["status"] == "done"
        ids = {r["ledger_name"]: r["tb_line_id"] for r in _call(h, "mapping.list", eng_id=e)["rows"]}
        _call(h, "mapping.confirm", eng_id=e, tb_line_id=ids["Freehold land"], code="LL_AS001")
        _call(h, "mapping.confirm", eng_id=e, tb_line_id=ids["Capital"], code="LL_EL001")
        _call(h, "mapping.confirm", eng_id=e, tb_line_id=ids["Bank loan"], code="LL_EL007")
        os.remove(tmp_path / "TB.csv")
        _csv(tmp_path / "TB.csv", [HD, ["Creditors", "(500)"], ["Cash", "700"], ["Freehold land", "500"],
                                    ["Capital", "(700)"]])
        out = _run(h, e, tmp_path)
        assert out["status"] == "done"
        assert out["remap"] == {"carried": 2, "dropped": 1, "new": 2}
        rows = {r["ledger_name"]: r for r in _call(h, "mapping.list", eng_id=e)["rows"]}
        assert rows["Freehold land"]["status"] == "confirmed" and rows["Freehold land"]["code"] == "LL_AS001"
        assert rows["Capital"]["status"] == "confirmed" and rows["Capital"]["code"] == "LL_EL001"
        assert rows["Cash"]["status"] != "confirmed" and rows["Creditors"]["status"] != "confirmed"
        assert not db.q("SELECT 1 FROM mapping m LEFT JOIN tb_line t ON t.id=m.tb_line_id "
                        "WHERE m.eng_id=? AND t.id IS NULL", (e,))


def test_f1_tb_line_ids_are_never_reused(tmp_path):
    with fresh_data_dir():
        from backend import db, harness as h
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD, ["A", "10"], ["B", "(10)"]])
        _run(h, e, tmp_path)
        old_max = max(r["id"] for r in db.q("SELECT id FROM tb_line WHERE eng_id=?", (e,)))
        os.remove(tmp_path / "TB.csv")
        _csv(tmp_path / "TB.csv", [HD, ["B", "(10)"], ["A", "10"]])
        _run(h, e, tmp_path)
        assert min(r["id"] for r in db.q("SELECT id FROM tb_line WHERE eng_id=?", (e,))) > old_max


# ------------------------------------------------------------------------------------------------ F2
FORMAT_CASES = [("COMPANY", "DIV1", "DIV1"), ("COMPANY", "DIV2", "DIV2"), ("LLP", None, "LLP"),
                ("PROPRIETORSHIP", None, "PROP"), ("PARTNERSHIP", None, "PART"), ("AOP_BOI", None, "AOP"),
                ("NPO", None, "NPO")]


@pytest.mark.parametrize("entity_type,division,fmt", FORMAT_CASES)
def test_f2_every_current_master_code_is_found_in_last_year_without_the_crosswalk(entity_type, division, fmt):
    with fresh_data_dir():
        from backend import db, harness as h, mapping_engine, masters_loader
        lines = [ln for ln in masters_loader.master_lines(fmt) if ln["statement"] not in ("RP", "SOCE")]   # statement-only lines are never mapped
        cid, e1 = _eng(h, entity_type, "2024-25", division=division)
        for ln in lines:
            _confirmed(e1, _tb_line(e1, f"Zq ledger {ln['code']}", 100.0), ln["code"])
        _, e2 = _eng(h, entity_type, "2025-26", client_id=cid, division=division)
        wrong = []
        for ln in lines:
            p = mapping_engine.propose_one(cid, e2, fmt, f"Zq ledger {ln['code']}", lines)
            if p["code"] != ln["code"] or p["source"] != "client_last_year":
                wrong.append((ln["code"], p))
        assert not wrong, wrong[:5]


def test_f2_legacy_code_goes_through_the_crosswalk_to_the_entry_target_and_manual_review_stops():
    with fresh_data_dir():
        from backend import harness as h, mapping_engine, masters_loader
        lines = masters_loader.master_lines("LLP")
        cw = mapping_engine.load_crosswalk()["formats"]["LLP"]
        mapped = next(k for k, v in cw.items() if v["action"] == "map" and v["target"] != k)
        manual = next(k for k, v in cw.items() if v["action"] == "manual_review")
        cid, e1 = _eng(h, "LLP", "2024-25")
        _confirmed(e1, _tb_line(e1, "Legacy mapped", 1.0), mapped, source="legacy_v1")
        _confirmed(e1, _tb_line(e1, "Legacy manual", 1.0), manual, source="legacy_v1")
        _, e2 = _eng(h, "LLP", "2025-26", client_id=cid)
        p = mapping_engine.propose_one(cid, e2, "LLP", "Legacy mapped", lines)
        assert p["code"] == cw[mapped]["target"] and p["source"] == "client_last_year_crosswalk"
        p = mapping_engine.propose_one(cid, e2, "LLP", "Legacy manual", lines)
        assert p["code"] is None and p["source"] == "manual_review"


# ------------------------------------------------------------------------------------------------ F3
def test_f3_opening_debit_credit_without_closing_column_computes_closing(tmp_path):
    from backend import importer
    p = tmp_path / "odc.csv"
    _csv(p, [["Particulars", "Opening Balance", "Debit", "Credit"], ["Cash", "500", "300", "100"],
             ["Capital", "(500)", "100", "300"]])
    r = importer.detect_and_parse(str(p), "odc.csv")
    rows = {x["ledger_name"]: x for x in r["rows"]}
    assert rows["Cash"]["closing"] == 700.0 and rows["Cash"]["final_closing"] == 700.0
    assert rows["Capital"]["closing"] == -700.0
    assert r["diff"] == 0


def test_f3_explicit_closing_wins_and_a_mismatch_is_a_warning(tmp_path):
    from backend import importer
    p = tmp_path / "odcc.csv"
    _csv(p, [["Particulars", "Opening Balance", "Debit", "Credit", "Closing Balance"],
             ["Cash", "500", "300", "100", "800"], ["Capital", "(500)", "100", "300", "(700)"]])
    r = importer.detect_and_parse(str(p), "odcc.csv")
    rows = {x["ledger_name"]: x for x in r["rows"]}
    assert rows["Cash"]["closing"] == 800.0
    assert any("Cash" in w and "opening" in w for w in r["warnings"])
    assert not any("Capital" in w for w in r["warnings"])


# ------------------------------------------------------------------------------------------------ F4
@pytest.mark.parametrize("bad", ["nan", "inf", "Infinity", "-Infinity"])
def test_f4_non_finite_amount_fails_the_load_naming_row_and_cell(tmp_path, bad):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD, ["Cash", "100"], ["Capital", "(100)"], ["Suspense", bad]])
        out = _run(h, e, tmp_path)
        assert out["status"] == "blocked"
        assert "row 4" in out["blocked_reason"] and "Closing Balance" in out["blocked_reason"]
        assert _call(h, "intake.tb_summary", eng_id=e)["lines"] == 0


def test_f4_tb_summary_survives_a_null_amount():
    with fresh_data_dir():
        from backend import db, harness as h
        _, e = _eng(h)
        db.x("INSERT INTO tb_line(eng_id, ledger_name, final_closing) VALUES (?,?,NULL)", (e, "Broken"))
        db.x("INSERT INTO tb_line(eng_id, ledger_name, final_closing) VALUES (?,?,?)", (e, "Fine", 5.0))
        s = _call(h, "intake.tb_summary", eng_id=e)
        assert s["null_lines"] == 1 and not s["balanced"]


# ------------------------------------------------------------------------------------------------ F5
def test_f5_summary_rows_are_excluded_and_listed(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD, ["Cash", "100"], ["Debtors", "200"], ["Total Assets", "300"],
                                    ["Capital", "(300)"], ["Total Liabilities:", "(300)"], ["- Grand Total -", "0"],
                                    ["Brought forward", "5"], ["Net Sales", "(9)"]])
        out = _run(h, e, tmp_path)
        assert out["status"] == "done"
        assert [x["name"] for x in out["excluded_rows"]] == ["Total Assets", "Total Liabilities:", "- Grand Total -",
                                                             "Brought forward", "Net Sales"]
        assert any(f["code"] == "TB_ROWS_EXCLUDED" for f in out["findings"])
        names = [r["ledger_name"] for r in _call(h, "mapping.list", eng_id=e)["rows"]]
        assert sorted(names) == ["Capital", "Cash", "Debtors"]


def test_f5_a_real_ledger_named_total_sales_can_be_kept_after_confirmation(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD, ["Cash", "100"], ["Total Sales", "(100)"]])
        first = _run(h, e, tmp_path)
        assert first["status"] == "blocked" and [x["name"] for x in first["excluded_rows"]] == ["Total Sales"]
        second = _run(h, e, tmp_path, include_excluded=["Total Sales"])
        assert second["status"] == "done" and second["excluded_rows"] == []


# ------------------------------------------------------------------------------------------------ F6
@pytest.mark.parametrize("text,expected", [("−1,234", -1234.0), ("1,234-", -1234.0), ("(1,234) Cr", -1234.0),
                                           ("Cr 1,234", -1234.0), ("1,234 Dr", 1234.0), ("1 234", 1234.0),
                                           ("1,23,456.50", 123456.5), ("(1,234)", -1234.0), ("-", 0.0), ("", 0.0)])
def test_f6_accepted_amount_formats(text, expected):
    from backend import importer
    assert importer.parse_amount_signed(text) == expected


@pytest.mark.parametrize("text", ["1.234,56", "N/A", "12,34", "nan", "1e3", "abc", "(1,234) Dr", "1,234 Cr-"])
def test_f6_ambiguous_or_unreadable_amounts_are_rejected_not_zero(text):
    from backend import importer
    with pytest.raises(ValueError):
        importer.parse_amount_signed(text)


def test_f6_every_unreadable_cell_is_listed_and_nothing_is_loaded(tmp_path):
    with fresh_data_dir():
        from backend import harness as h, importer
        p = tmp_path / "TB.csv"
        _csv(p, [HD, ["Cash", "1.234,56"], ["Fine", "10"], ["Capital", "N/A"]])
        with pytest.raises(importer.TBParseError) as ex:
            importer.detect_and_parse(str(p), "TB.csv")
        assert [(x["row"], x["value"]) for x in ex.value.errors] == [(2, "1.234,56"), (4, "N/A")]
        _, e = _eng(h)
        out = _run(h, e, tmp_path)
        assert out["status"] == "blocked" and len(out["parse_errors"]) == 2
        assert "row 2" in out["blocked_reason"] and "row 4" in out["blocked_reason"]
        assert _call(h, "intake.tb_summary", eng_id=e)["lines"] == 0


def test_f6_totals_are_decimal_exact(tmp_path):
    from backend import importer
    p = tmp_path / "TB.csv"
    _csv(p, [HD] + [["L%d" % i, "0.1"] for i in range(10)] + [["Cr", "(1.00)"]])
    assert importer.detect_and_parse(str(p), "TB.csv")["diff"] == 0


# ------------------------------------------------------------------------------------------------ F7
def _tally(path, ledgers):
    body = "".join(f"<LEDGER NAME='{n}'><PARENT>{g}</PARENT>"
                   + (f"<OPENINGBALANCE>{o}</OPENINGBALANCE>" if o is not None else "")
                   + (f"<CLOSINGBALANCE>{c}</CLOSINGBALANCE>" if c is not None else "") + "</LEDGER>"
                   for n, g, o, c in ledgers)
    path.write_text(f"<ENVELOPE>{body}</ENVELOPE>", encoding="utf-8")


def test_f7_first_tally_import_asks_for_the_sign_convention_with_a_preview(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        cid, e = _eng(h)
        _tally(tmp_path / "export.xml", [("Cash", "Bank Accounts", None, "-500"), ("Capital", "Capital Account", None, "500")])
        q = _run(h, e, tmp_path)
        assert q["status"] == "needs_tally_sign" and "negative" in q["question"]
        assert q["preview"]["sanity"] == "ok"
        assert _call(h, "intake.tb_summary", eng_id=e)["lines"] == 0
        out = _run(h, e, tmp_path, tally_debit_negative=True)
        assert out["status"] == "done"
        from backend import db
        got = {r["ledger_name"]: r["final_closing"] for r in db.q("SELECT * FROM tb_line WHERE eng_id=?", (e,))}
        assert got == {"Cash": 500.0, "Capital": -500.0}
        _, e2 = _eng(h, fy="2026-27", client_id=cid)
        assert _run(h, e2, tmp_path)["status"] == "done"  # confirmed once per client, not asked again


def test_f7_inverted_convention_is_flagged_in_the_preview(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _tally(tmp_path / "export.xml", [("Cash", "Bank Accounts", None, "500"), ("Capital", "Capital Account", None, "-500")])
        q = _run(h, e, tmp_path)
        assert q["preview"]["sanity"] == "inverted"
        out = _run(h, e, tmp_path, tally_debit_negative=True)
        assert any(f["code"] == "TB_TALLY_SIGN_CHECK" for f in out["findings"])


def test_f7_ledger_without_closing_balance_is_reported_not_zeroed(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _tally(tmp_path / "export.xml", [("Cash", "Bank Accounts", "-500", None), ("Capital", "Capital Account", "500", None)])
        out = _run(h, e, tmp_path, tally_debit_negative=True)
        assert out["status"] == "blocked" and "no closing balance" in out["blocked_reason"]
        assert _call(h, "intake.tb_summary", eng_id=e)["lines"] == 0
        ok = _run(h, e, tmp_path, tally_debit_negative=True, accept_missing_closing=True)
        assert ok["status"] == "done"
        assert any(f["code"] == "TB_TALLY_NO_CLOSING_ACCEPTED" for f in ok["findings"])


# ------------------------------------------------------------------------------------------------ F8
def test_f8_several_tb_files_are_never_picked_silently(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD, ["Cash", "100"], ["Capital", "(100)"]])
        _csv(tmp_path / "TB_old.csv", [HD, ["Cash", "999"], ["Capital", "(999)"], ["X", "0"]])
        out = _run(h, e, tmp_path)
        assert out["status"] == "blocked"
        assert "TB.csv" in out["blocked_reason"] and "TB_old.csv" in out["blocked_reason"]
        assert sorted(out["tb_files"]) == ["TB.csv", "TB_old.csv"]
        assert _call(h, "intake.tb_summary", eng_id=e)["lines"] == 0
        chosen = _run(h, e, tmp_path, tb_file="TB.csv")
        assert chosen["status"] == "done" and _call(h, "intake.tb_summary", eng_id=e)["lines"] == 2


# ------------------------------------------------------------------------------------------------ F9
def test_f9_absolute_and_parent_paths_in_filenames_are_refused(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        secret = tmp_path / "outside_secret.csv"
        _csv(secret, [HD, ["TOPSECRET", "5"], ["Other", "(5)"]])
        inc = os.path.join(os.environ["FINSTRUCT_DATA"], "engagements", str(e), "incoming")
        for fn in (str(secret), os.path.relpath(secret, inc), "..\\x.csv", "../x.csv"):
            with pytest.raises(ValueError):
                _call(h, "intake.run", eng_id=e, filenames=[fn])
        assert _call(h, "intake.tb_summary", eng_id=e)["lines"] == 0


def test_f9_a_link_that_leaves_the_folder_is_refused(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        outside = tmp_path / "outside"
        outside.mkdir()
        _csv(outside / "secret.csv", [HD, ["TOPSECRET", "5"], ["Other", "(5)"]])
        folder = tmp_path / "chosen"
        folder.mkdir()
        _csv(folder / "TB.csv", [HD, ["Cash", "1"], ["Capital", "(1)"]])
        try:
            os.symlink(outside / "secret.csv", folder / "link.csv")
        except (OSError, NotImplementedError):
            import subprocess
            made = subprocess.run(["cmd", "/c", "mklink", "/J", str(folder / "linked"), str(outside)],
                                  capture_output=True) if os.name == "nt" else None
            if made is None or made.returncode != 0:
                pytest.skip("this account cannot create symlinks or junctions")
        with pytest.raises(ValueError, match="outside"):
            _run(h, e, folder)


def test_f9_file_size_and_row_caps_give_clear_errors(tmp_path):
    with fresh_data_dir():
        from backend import harness as h, settings
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD] + [["L%d" % i, "1"] for i in range(10)])
        settings.office_set("intake_max_rows", 5)
        with pytest.raises(ValueError, match="rows"):
            _run(h, e, tmp_path)
        settings.office_set("intake_max_rows", 1000)
        settings.office_set("intake_max_file_mb", 0.00001)
        with pytest.raises(ValueError, match="MB"):
            _run(h, e, tmp_path)
        with pytest.raises(ValueError, match="MB"):
            _call(h, "intake.upload", eng_id=e, filename="a.csv", content_b64=base64.b64encode(b"x" * 100).decode())


def test_f9_multi_sheet_workbook_reads_the_header_sheet_and_lists_sheets(tmp_path):
    import openpyxl
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        wb = openpyxl.Workbook()
        cover = wb.active
        cover.title = "Cover"
        cover.append(["Prepared by", "Someone"])
        tb = wb.create_sheet("TB")
        tb.append(HD)
        tb.append(["Cash", 100])
        tb.append(["Capital", -100])
        other = wb.create_sheet("Other TB")
        other.append(HD)
        other.append(["Stock", 7])
        other.append(["Capital2", -7])
        wb.save(tmp_path / "Books TB.xlsx")
        out = _run(h, e, tmp_path)
        assert out["status"] == "done" and out["sheets"] == ["Cover", "TB", "Other TB"] and out["sheet"] == "TB"
        assert sorted(r["ledger_name"] for r in _call(h, "mapping.list", eng_id=e)["rows"]) == ["Capital", "Cash"]
        out2 = _run(h, e, tmp_path, sheet={"Books TB.xlsx": "Other TB"})
        assert out2["sheet"] == "Other TB"
        assert sorted(r["ledger_name"] for r in _call(h, "mapping.list", eng_id=e)["rows"]) == ["Capital2", "Stock"]


# ------------------------------------------------------------------------------------------------ F10
def _lines(fmt="LLP"):
    from backend import masters_loader
    return masters_loader.master_lines(fmt), {ln["code"]: ln for ln in masters_loader.master_lines(fmt)}


def test_f10_directional_names_are_not_matched_to_the_opposite_direction_at_high_confidence():
    with fresh_data_dir():
        from backend import mapping_engine as me
        lines, by = _lines()
        for name, amount in (("Advance from suppliers", -100.0), ("Loans to partners", 100.0),
                             ("Advance to customers", 100.0), ("Loans from partners", -100.0)):
            p = me.propose_one(1, 999, "LLP", name, lines, amount=amount)
            want = "DR" if " to " in f" {name.lower()} " else "CR"
            if p["code"] and p["confidence"] >= 0.5:
                assert by[p["code"]]["normal_balance"] == want, (name, p)


def test_f10_balance_direction_against_the_line_is_warned_and_capped():
    with fresh_data_dir():
        from backend import mapping_engine as me
        lines, _ = _lines()
        bad = me.propose_one(1, 999, "LLP", "Partners' current account", lines, amount=500.0)
        assert bad["code"] == "LL_EL002" and "warning" in bad and bad["confidence"] < 0.5
        ok = me.propose_one(1, 999, "LLP", "Partners' current account", lines, amount=-500.0)
        assert "warning" not in ok and ok["confidence"] == 1.0


def test_f10_heading_with_several_sub_lines_is_not_auto_picked():
    with fresh_data_dir():
        from backend import mapping_engine as me
        lines, _ = _lines()
        p = me.propose_one(1, 999, "LLP", "Trade payables", lines, amount=-100.0)
        assert p["code"] is None and p["source"] == "heading_only" and p["confidence"] < 0.5 and p["note"]


def test_f10_provision_for_tax_is_not_proposed_as_gratuity():
    with fresh_data_dir():
        from backend import mapping_engine as me
        lines, _ = _lines()
        p = me.propose_one(1, 999, "LLP", "Provision for tax", lines, amount=-100.0)
        assert p["code"] not in ("LL_EL016", "LL_EL017")


def test_f10_warned_rows_show_in_the_list_and_are_skipped_by_bulk_confirm():
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _tb_line(e, "Partners' current account", 500.0)  # debit balance on a credit line
        _tb_line(e, "Freehold land", 500.0)
        _call(h, "mapping.propose_all", eng_id=e)
        rows = {r["ledger_name"]: r for r in _call(h, "mapping.list", eng_id=e)["rows"]}
        assert rows["Partners' current account"]["warning"] and not rows["Freehold land"]["warning"]
        out = _call(h, "mapping.confirm_all_above", eng_id=e, min_confidence=0.5)
        assert out["confirmed"] == 1  # the warned row is capped below the bulk floor
        from backend import db
        db.x("UPDATE mapping SET confidence=1.0 WHERE status='proposed'")
        out = _call(h, "mapping.confirm_all_above", eng_id=e, min_confidence=0.5)
        assert out["confirmed"] == 0 and out["skipped_warned"] == 1  # and skipped even if its confidence were high


# ------------------------------------------------------------------------------------------------ F11
def test_f11_tolerance_is_a_setting_and_the_difference_is_always_shown(tmp_path):
    with fresh_data_dir():
        from backend import harness as h, settings
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD, ["Cash", "100.90"], ["Capital", "(100)"]])
        settings.office_set("tb_balance_tolerance", 0.5)
        out = _run(h, e, tmp_path)
        assert out["status"] == "blocked" and "0.90" in out["blocked_reason"]
        s = _call(h, "intake.tb_summary", eng_id=e)
        assert s["diff_status"] == "unbalanced" and not s["balanced"]
        settings.office_set("tb_balance_tolerance", 1.0)
        out = _run(h, e, tmp_path)
        assert out["status"] == "done"
        assert any(f["code"] == "TB_WITHIN_TOLERANCE" and "0.90" in f["detail"] for f in out["findings"])
        assert _call(h, "intake.tb_summary", eng_id=e)["diff_status"] == "within_tolerance"


def test_f11_exact_zero_is_reported_distinctly(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _csv(tmp_path / "TB.csv", [HD, ["Cash", "100.10"], ["Capital", "(100.10)"]])
        _run(h, e, tmp_path)
        s = _call(h, "intake.tb_summary", eng_id=e)
        assert s["diff_status"] == "exact" and s["balanced"] and s["diff"] == 0


# ------------------------------------------------------------------------------------------------ F12
def test_f12_office_learned_is_loaded_once_1000_ledgers_vs_20000_mappings():
    with fresh_data_dir():
        from backend import db, harness as h, mapping_engine
        cid, ep = _eng(h, fy="2025-26", name="Perf")
        c = db.connect()
        c.executemany("INSERT INTO tb_line(eng_id,ledger_name,group_name,final_closing) VALUES (?,?,?,?)",
                      [(ep, f"Ledger number {i} foo", "", 1.0) for i in range(1000)])
        c.commit()
        for j in range(20):
            _, e = _eng(h, name=f"Other {j}")
            c.executemany("INSERT INTO tb_line(eng_id,ledger_name,group_name,final_closing) VALUES (?,?,?,?)",
                          [(e, f"Ledger number {i} foo" if i < 3 else f"Other {j} {i}", "", 1.0) for i in range(1000)])
            c.execute("INSERT INTO mapping(eng_id,tb_line_id,code,source,confidence,status) "
                      "SELECT eng_id,id,'LL_AS001','user',1.0,'confirmed' FROM tb_line WHERE eng_id=?", (e,))
            c.commit()
        t0 = time.time()
        out = mapping_engine.propose_for_engagement(ep)
        elapsed = time.time() - t0
        assert out["proposed"] == 1000
        assert elapsed < 20, f"{elapsed:.1f}s"
        learned = db.q1("SELECT source, code FROM mapping m JOIN tb_line t ON t.id=m.tb_line_id "
                        "WHERE t.eng_id=? AND t.ledger_name='Ledger number 1 foo'", (ep,))
        assert learned == {"source": "office_learned", "code": "LL_AS001"}


# ------------------------------------------------------------------------------------------------ F13
def test_f13_last_year_uses_only_earlier_financial_years():
    with fresh_data_dir():
        from backend import harness as h, mapping_engine, masters_loader
        lines = masters_loader.master_lines("LLP")
        cid, ea = _eng(h, fy="2024-25")
        _, eb = _eng(h, fy="2026-27", client_id=cid)
        _confirmed(eb, _tb_line(eb, "Zeta ledger", 1.0), "LL_AS001")
        _tb_line(ea, "Zeta ledger", 1.0)
        p = mapping_engine.propose_one(cid, ea, "LLP", "Zeta ledger", lines)
        assert p["source"] != "client_last_year"


@pytest.mark.parametrize("bad", [-5, 0.0, 0.4, 1.5, "x"])
def test_f13_bulk_confirm_validates_the_confidence(bad):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        _tb_line(e, "Freehold land", 1.0)
        _call(h, "mapping.propose_all", eng_id=e)
        with pytest.raises(ValueError):
            _call(h, "mapping.confirm_all_above", eng_id=e, min_confidence=bad)


def test_f13_bulk_confirm_skips_manual_review_and_records_who_and_the_threshold():
    with fresh_data_dir():
        from backend import db, harness as h
        _, e = _eng(h)
        t1, t2 = _tb_line(e, "Freehold land", 1.0), _tb_line(e, "Review me", 1.0)
        db.x("INSERT INTO mapping(eng_id,tb_line_id,code,source,confidence,status) VALUES (?,?,'LL_AS001','exact',1.0,'proposed')", (e, t1))
        db.x("INSERT INTO mapping(eng_id,tb_line_id,code,source,confidence,status) VALUES (?,?,'LL_AS001','manual_review',0.95,'proposed')", (e, t2))
        out = _call(h, "mapping.confirm_all_above", eng_id=e, min_confidence=0.9)
        assert out["confirmed"] == 1 and out["skipped_manual_review"] == 1
        m = db.q1("SELECT * FROM mapping WHERE tb_line_id=?", (t1,))
        assert m["confirmed_by"] == "tester" and m["confirmed_at"]
        log = db.q1("SELECT * FROM edit_log WHERE eng_id=? AND field='bulk_confirm'", (e,))
        assert '"count": 1' in log["new_value"] and '"min_confidence": 0.9' in log["new_value"]
        assert "tester" in log["reason"] and "0.90" in log["reason"]


def test_f13_single_confirm_records_who_and_when():
    with fresh_data_dir():
        from backend import db, harness as h
        _, e = _eng(h)
        t = _tb_line(e, "Freehold land", 1.0)
        _call(h, "mapping.confirm", eng_id=e, tb_line_id=t, code="LL_AS001")
        m = db.q1("SELECT * FROM mapping WHERE tb_line_id=?", (t,))
        assert m["confirmed_by"] == "tester" and m["confirmed_at"]
        assert db.q1("SELECT 1 x FROM edit_log WHERE eng_id=? AND field='confirm'", (e,))


# ------------------------------------------------------------------------------------------------ F14
def test_f14_agent_role_cannot_scan_folders(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        with pytest.raises(h.PermissionDenied):
            _call(h, "intake.scan_folder", role="agent", eng_id=e, folder=str(tmp_path))


def test_f14_summary_blocks_next_on_an_empty_or_unbalanced_tb():
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h)
        s = _call(h, "mapping.summary", eng_id=e)
        assert s["blocks_next"] and any("No trial balance" in r for r in s["block_reasons"])
        t1, t2 = _tb_line(e, "Freehold land", 1000.0), _tb_line(e, "Partners' current account", -700.0)
        _call(h, "mapping.confirm", eng_id=e, tb_line_id=t1, code="LL_AS001")
        _call(h, "mapping.confirm", eng_id=e, tb_line_id=t2, code="LL_EL002")
        s = _call(h, "mapping.summary", eng_id=e)
        assert s["unconfirmed"] == 0 and s["blocks_next"]
        assert any("300.00" in r for r in s["block_reasons"])


# ------------------------------------------------------------------------------------------------ proposal
def test_intake_proposes_fy_and_entity_type_for_the_user_to_confirm(tmp_path):
    with fresh_data_dir():
        from backend import harness as h
        _, e = _eng(h, fy="2025-26")
        _csv(tmp_path / "Trial Balance FY24.csv", [HD, ["Cash", "1"], ["Capital", "(1)"]])
        out = _run(h, e, tmp_path)
        p = out["proposal"]
        assert p["fy"] == "2023-24" and p["entity_type"] == "LLP" and p["fy_matches_engagement"] is False
        assert any(f["code"] == "TB_FY_MISMATCH" for f in out["findings"])
        os.remove(tmp_path / "Trial Balance FY24.csv")
        _csv(tmp_path / "TB 2025-26.csv", [HD, ["Cash", "2"], ["Capital", "(2)"]])
        assert _run(h, e, tmp_path)["proposal"]["fy"] == "2025-26"
