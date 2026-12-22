"""Linked Excel workbook (xl_linked.py): formulas, not values, on the statements and notes; recalculated totals tie
to the app's own statements on a small SYNTHETIC TB; a TB change flows through."""
import os

import pytest
from openpyxl import load_workbook

from tests.conftest import fresh_data_dir
from tests.test_statements import DIV1_PY, DIV1_TB, DIV2_PY, DIV2_TB, _add_py, _gen, _row, _setup
from tests.xl_recalc import Recalc

APP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def _build(tmp_path, rows, py, division):
    from backend import harness, xl_linked
    eng, _ = _setup(harness, rows, division)
    _add_py(eng, py)
    path = str(tmp_path / f"linked_{division}.xlsx")
    info = xl_linked.build_linked_workbook(eng, path, units="rupees")
    return eng, path, info


def _labelled(path, sheet, label):
    ws = load_workbook(path)[sheet]
    for r in ws.iter_rows(min_row=1):
        if isinstance(r[0].value, str) and r[0].value.strip().startswith(label):
            return r[0].row
    raise AssertionError(f"{label} not on {sheet}")


def test_statements_and_notes_are_formulas_not_values(tmp_path):
    with fresh_data_dir():
        _, path, info = _build(tmp_path, DIV2_TB, DIV2_PY, "DIV2")
        wb = load_workbook(path)
        assert ["Company_Info", "BS", "PL", "SOCE", "CFS"] == wb.sheetnames[:5]
        assert {"Mapped_TB", "SchIII_Master", "Adjustments"} <= set(wb.sheetnames)
        assert [c.value for c in wb["Mapped_TB"][1]][:15] == [
            "REF CODE", "BS / PL", "Sch III GROUP", "SUB-GROUP", "HEADING", "Sub-Heading (MAPPING)", "Name as per Books (TB)",
            "Opening Balance", "Debit Transactions", "Credit Transactions", "Closing Bal (Book)", "Adj Debit", "Adj Credit",
            "FINAL CLOSING (CY)", "Prev Year Figure"]
        for name in ("BS", "PL", "SOCE", "CFS"):
            ws = wb[name]
            assert str(ws["A1"].value).startswith("=") and str(ws["A3"].value).startswith("=")
            nums = [c.value for row in ws.iter_rows(min_row=7, min_col=2, max_col=4) for c in row
                    if isinstance(c.value, (int, float)) and c.value != 0 and c.column > 2]
            assert not nums, f"{name} carries typed amounts: {nums[:5]}"
        for sheet in info["notes"].values():
            ws = wb[sheet]
            for row in ws.iter_rows(min_row=3, min_col=2, max_col=3):
                for c in row:
                    assert c.value is None or str(c.value).startswith("="), (sheet, c.coordinate, c.value)
        tb = wb["Mapped_TB"]
        assert tb["N2"].value.startswith("=") and tb["B2"].value.startswith("=") and tb["L2"].value.startswith("=")


def test_div2_recalculated_totals_tie_to_the_app_and_every_check_is_zero(tmp_path):
    with fresh_data_dir():
        from backend import harness
        eng, path, info = _build(tmp_path, DIV2_TB, DIV2_PY, "DIV2")
        app = _gen(harness, eng)
        x = Recalc(path)
        bs, pl = app["statements"]["BS"], app["statements"]["PL"]
        assert x.value("BS_ASSETS_CY") == pytest.approx(_row(bs, "Total assets")["amount"])
        assert x.value("BS_ASSETS_PY") == pytest.approx(_row(bs, "Total assets")["py_amount"])
        assert x.value("PAT_CY") == pytest.approx(_row(pl, "Profit for the year")["amount"])
        assert x.value("PAT_PY") == pytest.approx(250000.0)
        assert x.value("OCI_CY") == pytest.approx(30000.0)
        assert x.value("TCI_CY") == pytest.approx(x.value("PAT_CY") + 30000.0)
        assert x.value("CASH_CLOSE_CY") == pytest.approx(210000.0)
        r = _labelled(path, "BS", "Check:")
        assert x.value(f"BS!C{r}") == 0 and x.value(f"BS!D{r}") == 0
        assert x.value("Mapped_TB!R1") == 0 and x.value("Mapped_TB!R2") == 0
        r = _labelled(path, "CFS", "Check:")
        assert x.value(f"CFS!C{r}") == 0
        r = _labelled(path, "SOCE", "Check: closing total equity less Balance Sheet total equity, current")
        assert x.value(f"SOCE!B{r}") == 0 and x.value(f"SOCE!B{r + 1}") == 0
        # note numbers follow the app's generated notes
        assert {n["no"]: n["title"] for n in app["notes"] if n["no"] != info["eps_note"]} == {
            no: load_workbook(path)[s]["A1"].value.split(": ", 1)[1] for no, s in info["notes"].items()}


def test_a_tb_change_flows_through_notes_statements_and_cash_flow(tmp_path):
    with fresh_data_dir():
        _, path, _ = _build(tmp_path, DIV2_TB, DIV2_PY, "DIV2")
        x = Recalc(path)
        pat, assets = x.value("PAT_CY"), x.value("BS_ASSETS_CY")
        tb = load_workbook(path)["Mapped_TB"]
        rows = {tb[f"G{r}"].value: r for r in range(2, 20) if tb[f"G{r}"].value}
        x.set(f"Mapped_TB!K{rows['Office expenses']}", 1200000 + 1000)
        x.set(f"Mapped_TB!K{rows['Cash in hand']}", 210000 - 1000)
        assert x.value("PAT_CY") == pytest.approx(pat - 1000)
        assert x.value("BS_ASSETS_CY") == pytest.approx(assets - 1000)
        assert x.value("CASH_CLOSE_CY") == pytest.approx(209000.0)
        r = _labelled(path, "BS", "Check:")
        assert x.value(f"BS!C{r}") == 0


def test_div1_recalculated_totals_tie(tmp_path):
    with fresh_data_dir():
        from backend import harness
        eng, path, _ = _build(tmp_path, DIV1_TB, DIV1_PY, "DIV1")
        app = _gen(harness, eng)
        x = Recalc(path)
        assert "SOCE" not in load_workbook(path).sheetnames
        assert x.value("BS_EL_CY") == pytest.approx(_row(app["statements"]["BS"], "Total equity and liabilities")["amount"])
        assert x.value("PAT_PY") == pytest.approx(410000.0)
        assert x.value("CASH_CLOSE_CY") == pytest.approx(50000.0)
        r = _labelled(path, "BS", "Check:")
        assert x.value(f"BS!C{r}") == 0 and x.value(f"BS!D{r}") == 0


def test_export_tool_writes_to_the_exports_folder(tmp_path):
    with fresh_data_dir():
        from backend import finish, harness
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        out = harness.call_as("xl.linked_export", "u", "maker", {"eng_id": eng, "units": "lakh"})
        assert os.path.dirname(out["path"]) == finish.exports_dir(eng) and os.path.isfile(out["path"])
        assert out["units"] == "lakh"
        with pytest.raises(ValueError):
            harness.call_as("xl.linked_export", "u", "maker", {"eng_id": eng, "units": "dozens"})


def test_mapped_tb_template_uses_the_15_column_layout_and_imports(tmp_path):
    with fresh_data_dir():
        from backend import db, harness
        wb = load_workbook(os.path.join(APP, "templates", "Mapped-TB-template-DIV1.xlsx"))
        assert wb.sheetnames[:3] == ["Mapped_TB", "SchIII_Master", "Adjustments"]
        ws = wb["Mapped_TB"]
        assert ws["A1"].value == "REF CODE" and ws["G1"].value == "Name as per Books (TB)" and ws["N1"].value == "FINAL CLOSING (CY)"
        for i, (name, code, fin, _) in enumerate(DIV1_TB):
            r = 2 + i
            ws[f"A{r}"], ws[f"G{r}"], ws[f"K{r}"], ws[f"O{r}"] = code, name, fin, DIV1_PY[name]
        d = tmp_path / "tpl"
        d.mkdir()
        wb.save(d / "TB_filled.xlsx")
        c = harness.call_as("client.create", "t", "admin", {"name": "Template Co"})
        eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV1",
                           fy="2025-26", our_role="AUDIT")["eng_id"]
        out = harness.call_as("intake.run", "u", "maker", {"eng_id": eng, "folder": str(d)})
        assert out["status"] == "done", out.get("blocked_reason")
        got = {r["ledger_name"]: (r["code"], r["final_closing"], r["py_final"]) for r in db.q(
            "SELECT t.ledger_name, t.final_closing, t.py_final, m.code FROM tb_line t JOIN mapping m ON m.tb_line_id=t.id WHERE t.eng_id=?", (eng,))}
        assert got == {n: (c, float(f), float(DIV1_PY[n])) for n, c, f, _ in DIV1_TB}


# ---------------------------------------------------------------------------------------- output styles
def _build_with(tmp_path, name, rows=None, py=None, division="DIV2", **kw):
    from backend import harness, xl_linked
    eng, _ = _setup(harness, rows or DIV2_TB, division)
    _add_py(eng, py or DIV2_PY)
    path = str(tmp_path / f"{name}.xlsx")
    info = xl_linked.build_linked_workbook(eng, path, units="rupees", **kw)
    return eng, path, info


def _solid_fills(ws):
    return {c.coordinate for row in ws.iter_rows() for c in row if c.fill.fill_type == "solid"}


def test_style_presets_big4_classic_minimal(tmp_path):
    with fresh_data_dir():
        _, p_big, info = _build_with(tmp_path, "big4")
        assert info["style"]["preset"] == "big4"
        _, p_gas, _ = _build_with(tmp_path, "gas", style="classic_gas")
        _, p_min, _ = _build_with(tmp_path, "min", style="minimal")
        big, gas, mini = load_workbook(p_big), load_workbook(p_gas), load_workbook(p_min)
        for name in ("BS", "PL", "SOCE", "CFS", "Company_Info"):
            assert not _solid_fills(big[name]) and not _solid_fills(mini[name]), name
            assert _solid_fills(gas[name]), name
            for wb in (big, gas, mini):
                assert wb[name].sheet_view.showGridLines is False
        r = _labelled(p_big, "BS", "TOTAL ASSETS")
        assert (big["BS"][f"A{r}"].font.name, big["BS"][f"A{r}"].font.sz) == ("Arial", 9)
        assert (mini["BS"][f"A{r}"].font.name, mini["BS"][f"A{r}"].font.sz) == ("Calibri", 10)
        assert gas["BS"][f"A{r}"].font.sz in (None, 11)
        assert big["BS"][f"C{r}"].border.bottom.style == "double" and big["BS"][f"C{r}"].border.top.style == "thin"
        assert mini["BS"][f"C{r}"].border.bottom.style == "hair"
        assert big["BS"]["A6"].border.bottom.style == "thin"
        # inputs stay recognisable without a fill: blue text
        assert big["Company_Info"]["B5"].font.color.rgb.endswith("0000FF")
        assert not big["Company_Info"]["B5"].fill.fill_type
        # every formula is identical whatever the look
        for name in ("BS", "PL", "CFS", "SOCE"):
            f = lambda wb: [c.value for row in wb[name].iter_rows() for c in row if isinstance(c.value, str) and c.value.startswith("=")]  # noqa: E731
            assert f(big) == f(gas) == f(mini)


def test_style_overrides_and_validation(tmp_path):
    with fresh_data_dir():
        _, p, info = _build_with(tmp_path, "ov", style={"preset": "big4", "font": "Cambria", "font_size": 10, "gridlines": True,
                                                         "borders": "none"})
        wb = load_workbook(p)
        r = _labelled(p, "BS", "TOTAL ASSETS")
        c = wb["BS"][f"A{r}"]
        assert (c.font.name, c.font.sz) == ("Cambria", 10)
        assert wb["BS"].sheet_view.showGridLines is True
        b = wb["BS"][f"C{r}"].border
        assert all(side is None or side.style is None for side in (b.top, b.bottom, b.left, b.right))
        _, p2, _ = _build_with(tmp_path, "ov2", style="classic_gas", style_overrides={"font": "Verdana", "font_size": 8})
        assert load_workbook(p2)["BS"][f"A{r}"].font.name == "Verdana"
        from backend import xl_linked
        for bad in ("neon", {"preset": "big4", "borders": "wavy"}, {"preset": "big4", "colour": "red"}, {"preset": "big4", "font_size": 99}):
            with pytest.raises(ValueError):
                xl_linked.resolve_style(bad)


def test_export_tool_accepts_a_style(tmp_path):
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        out = harness.call_as("xl.linked_export", "u", "maker", {"eng_id": eng, "units": "lakh", "style": "minimal"})
        assert out["style"] == "minimal"
        assert load_workbook(out["path"])["BS"].sheet_view.showGridLines is False


# ---------------------------------------------------------------------------------------- cash flow, PY inputs, notes
def _cfs_label_row(wb, label):
    ws = wb["CFS"]
    return next(r[0].row for r in ws.iter_rows(min_row=7) if isinstance(r[0].value, str) and r[0].value.strip().startswith(label))


def test_cfs_sections_foot_and_adjustments_reclassify_without_changing_net_cash(tmp_path):
    with fresh_data_dir():
        from backend import harness, xl_linked
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        _add_py(eng, DIV2_PY)
        base = str(tmp_path / "a.xlsx")
        xl_linked.build_linked_workbook(eng, base, units="rupees")
        harness.call_as("cfs.adjustments_save", "u", "maker", {"eng_id": eng, "description": "Lease additions (non-cash)",
                        "from_activity": "OPERATING", "to_activity": "INVESTING", "amount": 10000.0, "reason": "synthetic test reclassification"})
        moved = str(tmp_path / "b.xlsx")
        xl_linked.build_linked_workbook(eng, moved, units="rupees")
        a, b = Recalc(base), Recalc(moved)
        assert a.value("CFO_CY") + a.value("CFI_CY") + a.value("CFF_CY") == pytest.approx(a.value("NET_CY"))
        assert a.value("CASH_OPEN_CY") + a.value("NET_CY") == pytest.approx(a.value("CASH_CLOSE_CY")) == pytest.approx(210000.0)
        assert b.value("CFO_CY") == pytest.approx(a.value("CFO_CY") - 10000)
        assert b.value("CFI_CY") == pytest.approx(a.value("CFI_CY") + 10000)
        assert b.value("NET_CY") == pytest.approx(a.value("NET_CY"))
        wb = load_workbook(base)
        # OCI is an operating item, never an investing line
        assert not any("other comprehensive" in str(r[0].value).lower() for r in wb["CFS"].iter_rows(min_row=_cfs_label_row(wb, "B.") + 1,
                       max_row=_cfs_label_row(wb, "Net cash from / (used in) investing")) if r[0].value
                       and wb["CFS"][f"C{r[0].row}"].value not in (None, "=0"))
        assert _cfs_label_row(wb, "Other comprehensive income items") < _cfs_label_row(wb, "Net cash from / (used in) operating")


def test_py_inputs_fill_the_comparative_cfs_and_soce_with_sources(tmp_path):
    with fresh_data_dir():
        pyin = {"cfs:Operating activities:Profit / (loss) before tax": (-1234000, "Last year's audited cash flow, page 4"),
                "cfs:opening cash": (60000, "Last year's audited cash flow, page 4"),
                "soce:Equity share capital": (450000, "Last year's audited SOCE, page 5"),
                "cfs:Nonsense:Not a line": (1, "unused")}
        _, p, info = _build_with(tmp_path, "pyin", py_inputs=pyin)
        assert info["unused_py_inputs"] == ["cfs:Nonsense:Not a line"]
        x = Recalc(p)
        wb = load_workbook(p)
        r = _cfs_label_row(wb, "Profit / (loss) before tax")
        assert x.value(f"CFS!D{r}") == pytest.approx(-1234000)
        assert x.value("CASH_OPEN_PY") == pytest.approx(60000)
        py = wb["PY_Inputs"]
        srcs = {py[f"B{i}"].value: py[f"D{i}"].value for i in range(5, py.max_row + 1) if py[f"B{i}"].value}
        assert srcs["Profit / (loss) before tax"] == "Last year's audited cash flow, page 4"
        assert any("Equity share capital" in k and "page 5" in v for k, v in srcs.items())
        # a figure with no supplied source is an empty, labelled input - not a silent constant
        assert all(py[f"C{i}"].value is None for i in range(5, py.max_row + 1) if "enter from" in str(py[f"D{i}"].value))


def test_company_info_date_signatories_and_frn_under_the_auditor(tmp_path):
    with fresh_data_dir():
        from backend import harness
        eng, _ = _setup(harness, DIV2_TB, "DIV2")
        _add_py(eng, DIV2_PY)
        for k, v in (("firm_name", "Test & Co"), ("firm_frn", "123456S"), ("report_date", "2026-05-16"), ("place", "Chennai")):
            harness.call_as("applicability.set_fact", "u", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": "synthetic"})
        from backend import xl_linked
        path = str(tmp_path / "ci.xlsx")
        xl_linked.build_linked_workbook(eng, path, units="rupees", company={"DIR1_NAME": "A. Director", "DIR1_DESIG": "Chairman",
                                                                           "CFO_NAME": "B. Officer", "CHECK_TOL": 0.01})
        wb = load_workbook(path)
        ci = wb["Company_Info"]
        key_row = {ci[f"A{r}"].value: r for r in range(4, 45) if ci[f"A{r}"].value}
        d = ci[f"B{key_row['Date of signature']}"]
        assert d.value.year == 2026 and d.number_format == "d mmmm yyyy"
        assert ci[f"B{key_row['Director 1 - designation']}"].value == "Chairman"
        for name in ("BS", "PL", "SOCE", "CFS"):
            ws = wb[name]
            col_a = {r: str(ws[f"A{r}"].value) for r in range(1, ws.max_row + 1) if ws[f"A{r}"].value}
            ca = next(r for r, v in col_a.items() if v == "Chartered Accountants")
            assert "ICAI Firm Reg No." in col_a[ca + 1] or "AUD_FRN" in col_a[ca + 1], name
            assert ws.page_setup.fitToHeight == 1 and ws.column_dimensions["C"].width >= 18


def test_trade_payables_msme_split_and_miscellaneous_threshold(tmp_path):
    rows = DIV2_TB + [("MSE creditors", "IA_EL037", -50000, 0), ("Stationery", "IA_PL040", 5000, 0)]
    with fresh_data_dir():
        _, p, info = _build_with(tmp_path, "tp", rows=rows)
        wb = load_workbook(p)
        ws = wb["BS"]
        r = next(x[0].row for x in ws.iter_rows() if str(x[0].value).strip().endswith(") Trade payables"))
        assert ws[f"C{r}"].value is None
        assert str(ws[f"A{r + 1}"].value).strip().startswith("Total outstanding dues of micro enterprises")
        assert str(ws[f"A{r + 2}"].value).strip().startswith("Total outstanding dues of creditors other than micro")
        assert str(ws[f"C{r + 1}"].value).startswith("=Note_") and str(ws[f"C{r + 2}"].value).startswith("=Note_")
        x = Recalc(p)
        assert x.value(f"BS!C{r + 1}") == pytest.approx(50000) and x.value(f"BS!C{r + 2}") == pytest.approx(300000)
        note = next(s for s in info["notes"].values() if "Other_expenses" in s or "Miscellaneous" in s)
        labels = [str(c.value) for c in wb[note]["A"] if c.value]
        assert "Office expenses" in labels and "Stationery" not in labels
        assert any(v.startswith("Miscellaneous expenses (each ledger not exceeding 1%") for v in labels)
        assert x.value(f"{note}!B{labels.index('TOTAL') + 1}") == pytest.approx(1205000)
        assert all(wb[s].column_dimensions["D"].hidden for s in info["notes"].values())
        assert "Note_1_2_Accounting_Policies" in wb.sheetnames


def test_cfs_sheets_follow_the_client_master_cfs_mode(tmp_path):
    with fresh_data_dir():
        from backend import db, harness, xl_linked
        eng, _ = _setup(harness, DIV1_TB, "DIV1")
        _add_py(eng, DIV1_PY)
        cid = db.q1("SELECT client_id FROM engagement WHERE id=?", (eng,))["client_id"]
        on = xl_linked.build_linked_workbook(eng, str(tmp_path / "on.xlsx"), units="rupees")
        assert on["cfs"] is True and {"CFS", "CFS_Adjustments"} <= set(load_workbook(str(tmp_path / "on.xlsx")).sheetnames)
        harness.call_as("client.master_save", "u", "maker", {"client_id": cid, "cfs_mode": "off"})
        off = xl_linked.build_linked_workbook(eng, str(tmp_path / "off.xlsx"), units="rupees")
        names = set(load_workbook(str(tmp_path / "off.xlsx")).sheetnames)
        assert off["cfs"] is False and not ({"CFS", "CFS_Adjustments"} & names) and {"BS", "PL", "Mapped_TB"} <= names
        forced = xl_linked.build_linked_workbook(eng, str(tmp_path / "forced.xlsx"), units="rupees", include_cfs=True)
        assert forced["cfs"] is True and "CFS" in load_workbook(str(tmp_path / "forced.xlsx")).sheetnames
        out = harness.call_as("xl.linked_export", "u", "maker", {"eng_id": eng, "units": "rupees"})
        assert out["cfs"] is False and "CFS" not in load_workbook(out["path"]).sheetnames
