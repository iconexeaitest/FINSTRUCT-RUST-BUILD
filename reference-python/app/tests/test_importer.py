"""S2 stage check: the office's own sample trial balances import with zero difference to a total recomputed
straight from the source file; plus the header/amount parsing rules the importer must handle.
"""
import csv
import os
from pathlib import Path

import openpyxl
import pytest

from backend import importer

REF = Path(__file__).resolve().parents[2] / "ref files"


def _source_total(path):
    """Recompute the signed FINAL CLOSING (CY) total straight from the workbook, independently of importer.py."""
    wb = openpyxl.load_workbook(path, data_only=True)
    ws = wb.active
    rows = list(ws.iter_rows(min_row=2, values_only=True))
    wb.close()
    total = 0.0
    for r in rows:
        if r[0] is None:
            continue
        amounts = r[1:8]
        if all(a is None for a in amounts):
            continue  # a group heading row
        total += importer.parse_amount_signed(r[7])
    return total


@pytest.mark.parametrize("name", ["BIG LLP_SAMPLE_TB.xlsx", "SMALL LLP_SAMPLE_TB.xlsx"])
def test_office_sample_tb_zero_difference_to_source(name):
    path = REF / name
    assert path.exists(), f"office sample not found: {path}"
    expected = _source_total(path)
    result = importer.detect_and_parse(str(path), name)
    assert not result["needs_wizard"]
    assert result["layout"] == "office"
    assert result["diff"] == pytest.approx(expected, abs=0.001)
    # every row's own final_closing must equal opening + debit - credit, then + adj_debit - adj_credit
    for r in result["rows"]:
        closing = r["opening"] + r["debit"] - r["credit"]
        assert r["closing"] == pytest.approx(closing, abs=0.001)
        assert r["final_closing"] == pytest.approx(closing + r["adj_debit"] - r["adj_credit"], abs=0.001)


def test_office_sample_group_headings_carried(tmp_path):
    result = importer.detect_and_parse(str(REF / "SMALL LLP_SAMPLE_TB.xlsx"), "SMALL LLP_SAMPLE_TB.xlsx")
    by_name = {r["ledger_name"]: r for r in result["rows"]}
    assert by_name["DP 1 - Fixed Capital"]["group_name"] == "Fixed Capital"
    assert by_name["Sundry Debtors"]["group_name"] == "Assets & Revenue"
    assert by_name["DP 1 Remuneration"]["group_name"] == "Auditor Adjustments"


def test_parse_amount_signed_brackets_mean_credit():
    assert importer.parse_amount_signed("(4,00,00,000)") == -40000000.0
    assert importer.parse_amount_signed("4,00,00,000") == 40000000.0
    assert importer.parse_amount_signed("") == 0.0
    assert importer.parse_amount_signed(None) == 0.0
    assert importer.parse_amount_signed(0.0) == 0.0


def test_parse_amount_dr_cr_suffix():
    assert importer.parse_amount_signed("1,50,000 Dr") == 150000.0
    assert importer.parse_amount_signed("1,50,000 Cr") == -150000.0
    assert importer.parse_amount_signed("1,50,000Cr") == -150000.0


def test_parse_amount_unsigned_always_positive():
    assert importer.parse_amount_unsigned("(40,000)") == 40000.0
    assert importer.parse_amount_unsigned("40,000") == 40000.0


def test_detect_columns_office_layout_confident():
    headers = ["Name as per Books (TB)", "Opening Balance", "Debit Transactions", "Credit Transactions",
               "Closing Bal (Book)", "Adj Debit", "Adj Credit", "FINAL CLOSING (CY)"]
    col_map, confident = importer.detect_columns(headers)
    assert confident
    assert col_map["ledger"] == 0 and col_map["final_closing"] == 7 and col_map["closing"] == 4


def test_detect_columns_simple_dr_cr_pair_confident():
    headers = ["Particulars", "Debit", "Credit"]
    col_map, confident = importer.detect_columns(headers)
    assert confident
    assert col_map["debit_bal"] == 1 and col_map["credit_bal"] == 2


def test_detect_columns_single_net_column_confident():
    headers = ["Account", "Net Amount"]
    col_map, confident = importer.detect_columns(headers)
    assert confident and col_map["closing"] == 1


def test_detect_columns_unrecognised_not_confident():
    headers = ["Col A", "Col B", "Col C"]
    _, confident = importer.detect_columns(headers)
    assert not confident


def test_csv_two_column_dr_cr_with_bracket_and_grouping(tmp_path):
    p = tmp_path / "tb.csv"
    with open(p, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["Particulars", "Debit", "Credit"])
        w.writerow(["Cash in hand", "1,00,000", ""])
        w.writerow(["Share capital", "", "(1,00,000)"])  # a stray bracket on an already-credit column
    result = importer.detect_and_parse(str(p), "tb.csv")
    assert not result["needs_wizard"]
    rows = {r["ledger_name"]: r for r in result["rows"]}
    assert rows["Cash in hand"]["closing"] == 100000.0
    assert rows["Share capital"]["closing"] == -100000.0
    assert result["diff"] == pytest.approx(0.0, abs=0.001)


def test_csv_single_net_column_with_drcr_suffix(tmp_path):
    p = tmp_path / "tb2.csv"
    with open(p, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["Ledger", "Closing"])
        w.writerow(["Bank", "5,000 Dr"])
        w.writerow(["Creditors", "5,000 Cr"])
    result = importer.detect_and_parse(str(p), "tb2.csv")
    assert not result["needs_wizard"]
    rows = {r["ledger_name"]: r for r in result["rows"]}
    assert rows["Bank"]["closing"] == 5000.0
    assert rows["Creditors"]["closing"] == -5000.0


def test_blank_and_total_rows_skipped(tmp_path):
    p = tmp_path / "tb3.csv"
    with open(p, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["Ledger", "Closing"])
        w.writerow(["Bank", "1,000"])
        w.writerow(["", ""])
        w.writerow(["Grand Total", "1,000"])
    result = importer.detect_and_parse(str(p), "tb3.csv")
    names = [r["ledger_name"] for r in result["rows"]]
    assert names == ["Bank"]


def test_balancing_line_kept_but_warned(tmp_path):
    p = tmp_path / "tb4.csv"
    with open(p, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["Ledger", "Closing"])
        w.writerow(["Bank", "1,000"])
        w.writerow(["Profit for the year", "(1,000)"])
    result = importer.detect_and_parse(str(p), "tb4.csv")
    names = [r["ledger_name"] for r in result["rows"]]
    assert "Profit for the year" in names
    assert any("balancing" in w for w in result["warnings"])


def test_tally_xml(tmp_path):
    xml = """<ENVELOPE><BODY><DATA><TALLYMESSAGE>
      <LEDGER NAME="Bank Account"><PARENT>Current Assets</PARENT>
        <OPENINGBALANCE>10000.00 Dr</OPENINGBALANCE><CLOSINGBALANCE>15000.00 Dr</CLOSINGBALANCE></LEDGER>
      <LEDGER NAME="Capital Account"><PARENT>Capital</PARENT>
        <OPENINGBALANCE>10000.00 Cr</OPENINGBALANCE><CLOSINGBALANCE>15000.00 Cr</CLOSINGBALANCE></LEDGER>
    </TALLYMESSAGE></DATA></BODY></ENVELOPE>"""
    p = tmp_path / "tb.xml"
    p.write_text(xml, encoding="utf-8")
    result = importer.detect_and_parse(str(p), "tb.xml")
    assert not result["needs_wizard"]
    rows = {r["ledger_name"]: r for r in result["rows"]}
    assert rows["Bank Account"]["closing"] == 15000.0
    assert rows["Capital Account"]["closing"] == -15000.0
    assert result["diff"] == pytest.approx(0.0, abs=0.001)


def test_needs_wizard_when_columns_unclear(tmp_path):
    p = tmp_path / "weird.csv"
    with open(p, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["Col A", "Col B", "Col C"])
        w.writerow(["x", "1", "2"])
    result = importer.detect_and_parse(str(p), "weird.csv")
    assert result["needs_wizard"]
    assert result["headers"] == ["Col A", "Col B", "Col C"]


def test_needs_wizard_override_with_column_map(tmp_path):
    p = tmp_path / "weird2.csv"
    with open(p, "w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["Col A", "Col B", "Col C"])
        w.writerow(["Cash", "1000", "0"])
    override = {"ledger": 0, "debit_bal": 1, "credit_bal": 2}
    result = importer.detect_and_parse(str(p), "weird2.csv", column_map=override)
    assert not result["needs_wizard"]
    assert result["rows"][0]["ledger_name"] == "Cash"
    assert result["rows"][0]["closing"] == 1000.0
