"""Indian Terrain Fashions FY 2025-26: build the linked Excel FS workbook from MAPPED_TB.csv through the app, recalculate
it (pycel) and compare every answer_key.md figure.

Run:  app\\.venv\\Scripts\\python.exe -I scripts\\make_linked.py      (from the work folder)
Writes test-reports\\outputs\\ITFL_FY26_FS_linked.xlsx, ...\\ITFL_FY26_Mapped_TB.xlsx and test-reports\\linked_xlsx_check.csv.
Uses a throwaway database in a temp folder (never app\\data). Exit code 0 = every figure within 0.01 crore.
"""
import csv
import os
import shutil
import sys
import tempfile
from pathlib import Path

WORK = Path(__file__).resolve().parent.parent
PROJ = WORK.parent.parent
APP = PROJ / "app"
OUT = PROJ / "test-reports" / "outputs"
TOL = 0.01 + 1e-9

os.environ["FINSTRUCT_DATA"] = tempfile.mkdtemp(prefix="itfl_linked_")
os.environ.setdefault("FINSTRUCT_ALLOW_HOSTS", "1")
sys.path.insert(0, str(APP))
sys.path.insert(0, str(APP / "tools"))

import backend.main  # noqa: E402,F401 - registers every tool
from backend import db, harness, statements, xl_linked  # noqa: E402
from make_tb_templates import build_workbook  # noqa: E402
from tests.xl_recalc import Recalc  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common as c  # noqa: E402  - source text, page / line lookup

FACTS = {
    "cin": "L18101TN2009PLC073017",
    "registered_office": "Survey No 549/2 & 232, Plot No.4, Thirukkachiyur & Sengundram Industrial Area, Singaperumal Koil Post, "
                         "Chengalpattu, Tamil Nadu - 603204",
    "firm_name": "SRSV & Associates", "firm_frn": "015041S", "partner_name": "V. Rajeswaran", "membership_no": "020881",
    "udin": "26020881VICNXJ1953", "place": "Chennai", "report_date": "2026-05-16",
    "directors_names": "V. Rajagopal - Chairman & Whole Time Director (DIN 00003625)\n"
                       "Charath Ram Narsimhan - Managing Director & CEO (DIN 06497859)",
    "eps_weighted_shares_basic": 49908139, "eps_weighted_shares_basic_py": 44995483,
    "eps_dilutive_potential_shares": 0, "eps_dilutive_potential_shares_py": 0, "eps_face_value": 2,
}
SRC = "17th Annual Report FY 2025-26 (standalone), see facts.json"
CFS_START = c.find(r"^STATEMENT OF CASH FLOWS FOR THE YEAR ENDED 31ST MARCH 2026")
SOCE_START = c.find(r"^STATEMENT OF CHANGES IN EQUITY FOR THE YEAR ENDED 31ST MARCH 2026")
NOTE2A = c.find(r"^2A - Right of use assets")


def ref(pattern, start=1):
    n = c.find(pattern, start)
    return f"AR p{c.page_of[n]} L{n}"


def cr(x):
    return int(round(x * 10_000_000))


# Company_Info cells read from the signature block of the published statements (verified in the text)
SIGN = CFS_START
COMPANY = {"DIR1_NAME": "V. Rajagopal", "DIR1_DESIG": "Chairman & Whole Time Director", "DIR1_DIN": "00003625",
           "DIR2_NAME": "Charath Ram Narsimhan", "DIR2_DESIG": "Managing Director & CEO", "DIR2_DIN": "06497859",
           "CFO_NAME": "Sheikh Sahenawaz", "CS_NAME": "Sainath Sundaram", "CS_MNO": "F12981",
           "CHECK_TOL": 0.01}
COMPANY_SRC = {"DIR1": ref(r"Chairman +& Whole Time Director", SIGN), "DIR2": ref(r"Managing Director & CEO", SIGN),
               "CFO": ref(r"Sheikh Sahenawaz", SIGN), "CS": ref(r"Membership No[.] F12981", SIGN)}

# Non-cash transactions and reclassifications for the current-year cash flow (Ind AS 7.43), each from the published
# report. Amount in crore; moved from one activity to the other, so net cash is unchanged.
LEASE_DERIVED = round(31.20 + 2.39 - 9.92 - 18.17 - 3.99, 2)
CFS_ADJ = [
    ("Right-of-use assets acquired under new leases (non-cash)", "FINANCING", "INVESTING", 2.39,
     f"Note 2A additions 2.39 ({ref(r'^Additions  2[.]39', NOTE2A)})"),
    ("Right-of-use assets derecognised on lease remeasurement and modification (non-cash)", "INVESTING", "FINANCING", 3.99,
     f"Note 2A remeasurement / modification (3.99) ({ref(r'^ [(]3[.]99[)]', NOTE2A)})"),
    ("Lease liabilities derecognised in excess of the right-of-use assets (gain on termination of leases, non-cash)",
     "OPERATING", "FINANCING", LEASE_DERIVED,
     f"DERIVED from published figures: lease liabilities 31.20 + additions 2.39 - principal paid 9.92 - closing 18.17 - ROU derecognised 3.99 "
     f"= {LEASE_DERIVED:.2f}; includes the gain on termination of leases 1.10 ({ref(r'^Gain on termination of leases', CFS_START)}); "
     f"Note 16 ({ref(r'^Total  18[.]17  31[.]20')}), principal ({ref(r'^Principal elements of lease payments', CFS_START)})"),
    ("Interest from employee loans and recoveries from franchisee stores (received; investing)", "OPERATING", "INVESTING", 0.14,
     f"Published cash flow ({ref(r'^Interest income from employee loans', CFS_START)})"),
    ("Unwinding of discount on security deposits (non-cash; not received)", "INVESTING", "OPERATING", 0.49,
     f"Published cash flow ({ref(r'^Interest on fair valuation of security deposits', CFS_START)})"),
    ("Loans to employees (investing, as in the published cash flow)", "INVESTING", "OPERATING", 0.06,
     f"Published cash flow ({ref(r'^Loans to employees and related parties', CFS_START)})"),
    ("Increase in fixed deposits with banks (other financial assets; operating, as in the published cash flow)",
     "OPERATING", "INVESTING", 2.92,
     f"INFERRED classification: Note 9 fixed deposits 33.74 - 30.82 = 2.92 ({ref(r'Fixed Deposits with Bank', 4685)}); "
     f"the published investing section has no deposit line ({ref(r'^Net cash [(]used in[)]/generated from investing', CFS_START)})"),
]

# Comparative cash flow, carried from the published FY 2025-26 report (comparative column), placed on the workbook's lines
PY_CFS = [  # (section, label prefix, crore, source)
    ("Operating activities", "Profit / (loss) before tax", -41.01, ref(r"^Profit / [(]Loss[)] before income tax", CFS_START)),
    ("Operating activities", "Add: Depreciation, amortisation and impairment", 21.24,
     f"D&A 17.94 + impairment 3.30 ({ref(r'^Depreciation and amortisation expense  14[.]08', CFS_START)}; {ref(r'^Net impairment losses', CFS_START)})"),
    ("Operating activities", "Add: Finance costs", 20.96, ref(r"^Finance costs  19[.]06", CFS_START)),
    ("Operating activities", "Less: Interest, dividend and other income", -3.10,
     f"unwinding (0.62) + sale of investments (0.43) + bank interest (2.05) ({ref(r'^Interest income on bank deposits', CFS_START)})"),
    ("Operating activities", "Lease liabilities derecognised", -1.34, ref(r"^Gain on termination of leases", CFS_START)),
    ("Operating activities", "Interest from employee loans", -0.32, ref(r"^Interest income from employee loans", CFS_START)),
    ("Operating activities", "Other non-cash adjustments", 3.94, f"Interest on late payment to MSMEs ({ref(r'^Interest on late payment to MSME', CFS_START)})"),
    ("Operating activities", "(Increase) / decrease in trade receivables", 37.41, ref(r"^[(]Increase[)]/Decrease in trade receivables", CFS_START)),
    ("Operating activities", "(Increase) / decrease in other financial assets", 2.88, ref(r"^[(]Increase[)]/Decrease +in other financial assets", CFS_START)),
    ("Operating activities", "(Increase) / decrease in inventories", 26.71, ref(r"^[(]Increase[)]/Decrease in inventories", CFS_START)),
    ("Operating activities", "(Increase) / decrease in other current assets", -3.93, ref(r"^[(]Increase[)] in other assets", CFS_START)),
    ("Operating activities", "Increase / (decrease) in trade payables", -74.23, ref(r"^Increase/[(]Decrease[)] in trade payables", CFS_START)),
    ("Operating activities", "Increase / (decrease) in other financial liabilities", 34.27, ref(r"^Increase/[(]Decrease[)] in other financial liabilities", CFS_START)),
    ("Operating activities", "Increase / (decrease) in provisions", -3.31, ref(r"^Increase/[(]Decrease[)] in other liabilities & provisions", CFS_START)),
    ("Operating activities", "Increase / (decrease) in other current liabilities", -0.86, f"deferred revenue ({ref(r'^Deferred revenue', CFS_START)})"),
    ("Operating activities", "Income taxes paid", -0.07, ref(r"^Income taxes paid", CFS_START)),
    ("Investing activities", "Purchase / (sale) of property", 5.88,
     f"PPE (3.24) + investments purchased (7.67) + sold 16.79 ({ref(r'^Payments for property, plant', CFS_START)} to {ref(r'^Proceeds from sale of investments', CFS_START)})"),
    ("Investing activities", "Interest, dividend and other income received", 2.37,
     f"employee loans 0.32 + bank deposits 2.05 ({ref(r'^Interest received from banks deposits', CFS_START)})"),
    ("Investing activities", "Loans to employees", 0.01, f"loans given (0.24) + repaid 0.25 ({ref(r'^Repayment of loans by employees', CFS_START)})"),
    ("Financing activities", "Proceeds / (repayment) - equity share capital", 0.28, ref(r"^Proceeds from issues of shares", CFS_START)),
    ("Financing activities", "Proceeds / (repayment) - borrowings", -7.65,
     f"long term (1.22) + short term (6.43) ({ref(r'^Repayment of long term borrowings', CFS_START)})"),
    ("Financing activities", "Proceeds / (repayment) - lease liabilities", -14.98, ref(r"^Principal elements of lease payments", CFS_START)),
    ("Financing activities", "Securities premium, warrants", 28.42,
     f"warrants 18.70 + premium 9.72 ({ref(r'^Proceeds from  warrants', CFS_START)})"),
    ("Financing activities", "Finance costs paid", -20.96, ref(r"^Interest paid", CFS_START)),
]
PY_CASH_OPEN = (0.24, ref(r"^Cash and cash equivalents at the beginning of the financial year", CFS_START))
PY_SOCE_OPEN = {"Equity share capital": (8.86, ref(r"^Balance as at 31st March, 2024  8[.]86", SOCE_START)),
                "Securities premium": (95.92, ref(r"^Balance as at 01st April, 2024  95[.]92", SOCE_START)),
                "Capital reserve": (8.01, ref(r"^Balance as at 01st April, 2024  95[.]92", SOCE_START)),
                "Money received against share warrants": (0.00, ref(r"^Balance as at 01st April, 2024  95[.]92", SOCE_START))}

def py_inputs():
    out = {f"cfs:{sec}:{label}": (cr(v), f"ITFL 17th AR FY2025-26, comparative column: {src}") for sec, label, v, src in PY_CFS}
    out["cfs:opening cash"] = (cr(PY_CASH_OPEN[0]), f"ITFL 17th AR FY2025-26: {PY_CASH_OPEN[1]}")
    for name, (v, src) in PY_SOCE_OPEN.items():
        out["soce:" + name] = (cr(v), f"ITFL 17th AR FY2025-26 SOCE: {src}")
    return out


# answer_key.md figure -> (CY, PY, how the workbook value is read)
KEY = [
    ("Total assets", 438.98, 442.34, ("name", "BS_ASSETS")),
    ("Total equity", 183.92, 182.82, ("name", "BS_EQUITY")),
    ("Total liabilities", 255.06, 259.52, ("name", "BS_LIABILITIES")),
    ("Total equity and liabilities", 438.98, 442.34, ("name", "BS_EL")),
    ("Revenue from operations", 377.67, 340.60, ("pl", "I. Revenue from operations")),
    ("Other income", 4.14, 4.76, ("pl", "II. Other income")),
    ("Total income", 381.81, 345.36, ("name", "TOTAL_INCOME")),
    ("Total expenses (published basis: total income less EBITDA)", 345.38, 347.47, ("exp_pub", None)),
    ("EBITDA", 36.43, -2.11, ("name", "EBITDA")),
    ("PBT before exceptional items", 3.29, -41.01, ("name", "PBT_PRE")),
    ("PBT after exceptional items", 2.71, -41.01, ("name", "PBT")),
    ("Current tax", 0.00, 0.00, ("pl", "(a) Current tax")),
    ("Deferred tax", 7.62, 1.65, ("pl", "(b) Deferred tax")),
    ("Total tax expense", 7.62, 1.65, ("name", "TAX")),
    ("PAT (loss for the year)", -4.91, -42.66, ("name", "PAT")),
    ("OCI for the year, net of tax", -0.29, -0.10, ("name", "OCI")),
    ("Total comprehensive income", -5.20, -42.76, ("name", "TCI")),
    ("EPS basic (INR)", -0.98, -9.48, ("name", "EPS_BASIC")),
    ("EPS diluted (INR)", -0.98, -9.48, ("name", "EPS_DILUTED")),
    ("CFS: net cash from operating activities", 19.42, 19.24, ("name", "CFO")),
    ("CFS: net cash from investing activities", -6.97, 8.26, ("name", "CFI")),
    ("CFS: net cash from financing activities", -25.25, -14.89, ("name", "CFF")),
    ("CFS: net increase / (decrease) in cash", -12.80, 12.61, ("name", "NET")),
    ("CFS: cash and cash equivalents - opening", 12.85, 0.24, ("name", "CASH_OPEN")),
    ("Cash and cash equivalents - closing", 0.05, 12.85, ("name", "CASH_CLOSE")),
]
# published SOCE (AR p58): (component column header, row label prefix, CY, PY)
SOCE_KEY = [
    ("Equity share capital", "Balance at the beginning", 9.14, 8.86), ("Equity share capital", "Issue of shares", 0.99, 0.28),
    ("Equity share capital", "Balance at the end", 10.13, 9.14),
    ("Securities premium", "Balance at the beginning", 105.64, 95.92), ("Securities premium", "Issue of shares", 24.01, 9.72),
    ("Securities premium", "Balance at the end", 129.65, 105.64),
    ("Capital reserve", "Balance at the beginning", 8.01, 8.01), ("Capital reserve", "Balance at the end", 8.01, 8.01),
    ("Retained earnings", "Balance at the beginning", 41.33, 84.09), ("Retained earnings", "Profit / (loss)", -4.91, -42.66),
    ("Retained earnings", "Other comprehensive", -0.29, -0.10), ("Retained earnings", "Balance at the end", 36.13, 41.33),
    ("Money received against share warrants", "Balance at the beginning", 18.70, 0.00),
    ("Money received against share warrants", "Issue of shares", -18.70, 18.70),
    ("Money received against share warrants", "Balance at the end", 0.00, 18.70),
    ("Total other equity", "Balance at the beginning", 173.68, 188.02), ("Total other equity", "Balance at the end", 173.79, 173.68),
    ("Total equity", "Balance at the end", 183.92, 182.82),
]


def main():
    c = harness.call_as("client.create", "live", "admin", {"name": "Indian Terrain Fashions Limited"})
    eng = harness.call("engagement.create", role="admin", client_id=c["client_id"], entity_type="COMPANY", division="DIV2",
                       fy="2025-26", our_role="AUDIT")["eng_id"]
    folder = tempfile.mkdtemp(prefix="itfl_in_")
    shutil.copy(WORK / "MAPPED_TB.csv", folder)
    out = harness.call_as("intake.run", "live", "maker", {"eng_id": eng, "folder": folder})
    assert out["status"] == "done", out.get("blocked_reason")
    harness.call_as("mapping.confirm_all_above", "live", "maker", {"eng_id": eng, "min_confidence": 0.99})
    file_code = {r["Name as per Books"]: r["Ref code"] for r in csv.DictReader(open(WORK / "MAPPED_TB.csv", encoding="utf-8-sig"))}
    for t in db.q("SELECT t.id, t.ledger_name, m.code, m.confidence FROM tb_line t JOIN mapping m ON m.tb_line_id=t.id "
                  "WHERE t.eng_id=? AND m.status<>'confirmed'", (eng,)):
        print(f"confirming file code below 99%: {t['ledger_name']} -> {file_code[t['ledger_name']]} (proposal {t['code']}, {t['confidence']})")
        harness.call_as("mapping.confirm", "live", "maker", {"eng_id": eng, "tb_line_id": t["id"], "code": file_code[t["ledger_name"]]})
    left = db.q1("SELECT COUNT(*) n FROM mapping WHERE eng_id=? AND status<>'confirmed'", (eng,))["n"]
    assert left == 0, f"{left} mappings unconfirmed"
    for k, v in FACTS.items():
        harness.call_as("applicability.set_fact", "live", "maker", {"eng_id": eng, "key": k, "value": v, "evidence": SRC})
    for a in harness.call_as("statements.adverse_list", "live", "maker", {"eng_id": eng})["rows"]:
        print(f"adverse ledger kept netted (as published): {a['ledger_name']} {a['amount']:,.0f}")
        harness.call_as("statements.adverse_resolve", "live", "maker", {"eng_id": eng, "tb_line_id": a["tb_line_id"], "action": "net",
                        "reason": "Netted within its line exactly as in the published standalone statements"})
    app = harness.call_as("statements.generate", "live", "maker", {"eng_id": eng, "units": "crores"})
    assert not app["blocked"], app.get("reasons")

    for desc, frm, to, amt, why in CFS_ADJ:
        harness.call_as("cfs.adjustments_save", "live", "maker", {"eng_id": eng, "description": desc, "from_activity": frm,
                        "to_activity": to, "amount": cr(amt), "reason": why})

    OUT.mkdir(parents=True, exist_ok=True)
    fs_path = OUT / "ITFL_FY26_FS_linked.xlsx"
    style = os.environ.get("ITFL_STYLE", "big4")
    if os.environ.get("ITFL_PATH"):
        fs_path = Path(os.environ["ITFL_PATH"])
    info = xl_linked.build_linked_workbook(eng, str(fs_path), units="crore", company=COMPANY, py_inputs=py_inputs(),
                                           **({"style": style} if style != "none" else {}))
    print("unused py_inputs:", info.get("unused_py_inputs"))
    samples = OUT / "style_samples"
    samples.mkdir(exist_ok=True)
    for preset in xl_linked.STYLE_PRESETS:
        xl_linked.build_linked_workbook(eng, str(samples / f"ITFL_FY26_FS_linked_{preset}.xlsx"), units="crore", company=COMPANY,
                                        py_inputs=py_inputs(), style=preset)
    tb_rows = [{"code": r["Ref code"], "name": r["Name as per Books"], "book": int(r["Final Closing CY"]),
                "py": int(r["Prev Year Figure"])} for r in csv.DictReader(open(WORK / "MAPPED_TB.csv", encoding="utf-8-sig"))]
    build_workbook("DIV2", tb_rows).save(OUT / "ITFL_FY26_Mapped_TB.xlsx")

    app_notes = {n["no"]: n["title"] for n in app["notes"]}
    wb_notes = {no: s for no, s in info["notes"].items()}
    mism = [(no, app_notes.get(no), s) for no, s in wb_notes.items() if not app_notes.get(no) or
            not s.startswith(f"Note_{no}_")]
    print(f"notes: workbook {sorted(wb_notes)} / app {sorted(app_notes)}; EPS note {info['eps_note']}; mismatches {mism}")

    x = Recalc(str(fs_path))
    from openpyxl import load_workbook
    wb = load_workbook(fs_path)
    pl_rows = {str(r[0].value).strip(): r[0].row for r in wb["PL"].iter_rows(min_row=7) if r[0].value}

    def pl(label, col):
        row = next(v for k, v in pl_rows.items() if k.startswith(label))
        return x.value(f"PL!{col}{row}")

    def get(kind, arg, yr):
        col = "C" if yr == "CY" else "D"
        if kind == "name":
            return x.value(f"{arg}_{yr}")
        if kind == "pl":
            return pl(arg, col)
        if kind == "exp_pub":
            return x.value(f"TOTAL_INCOME_{yr}") - x.value(f"EBITDA_{yr}")
        if kind == "ebitda_exp":
            return pl("Total expenses", col) - pl("Depreciation and amortisation expense", col) - pl("Finance costs", col)
        if kind == "cash":
            return x.value("CASH_CLOSE_CY") if yr == "CY" else x.value(f"CFS!D{wb.defined_names['CASH_CLOSE_CY'].attr_text.split('$')[-1]}")

    rows, fails = [], 0
    for label, kcy, kpy, (kind, arg) in KEY:
        for yr, k in (("CY", kcy), ("PY", kpy)):
            v = float(get(kind, arg, yr))
            shown = round(v + 0.0, 2)
            ok = abs(shown - k) <= TOL
            fails += not ok
            rows.append({"figure": label, "year": "FY2025-26" if yr == "CY" else "FY2024-25", "answer_key": f"{k:.2f}",
                         "workbook": f"{shown:.2f}", "workbook_unrounded": f"{v:.6f}", "diff": f"{shown - k:.2f}",
                         "result": "PASS" if ok else "FAIL"})
    soce = wb["SOCE"]
    hdr = {str(soce.cell(row=6, column=i).value).strip(): soce.cell(row=6, column=i).column_letter for i in range(2, soce.max_column + 1)
           if soce.cell(row=6, column=i).value}
    starts = [r for r in range(7, soce.max_row + 1) if str(soce[f"A{r}"].value).startswith('="For the year ended')]
    for (comp, prefix, kcy, kpy) in SOCE_KEY:
        for yr, k, start in (("CY", kcy, starts[0]), ("PY", kpy, starts[1])):
            row = next(r for r in range(start + 1, start + 9) if str(soce[f"A{r}"].value).startswith(prefix))
            v = x.value(f"SOCE!{hdr[comp]}{row}")
            v = 0.0 if v is None else float(v)
            shown = round(v + 0.0, 2)
            ok = abs(shown - k) <= TOL
            fails += not ok
            rows.append({"figure": f"SOCE: {comp} - {prefix}", "year": "FY2025-26" if yr == "CY" else "FY2024-25", "answer_key": f"{k:.2f}",
                         "workbook": f"{shown:.2f}", "workbook_unrounded": f"{v:.6f}", "diff": f"{shown - k:.2f}",
                         "result": "PASS" if ok else "FAIL"})
    checks = []
    for sheet in ("BS", "SOCE", "CFS"):
        for r in wb[sheet].iter_rows(min_row=7):
            if isinstance(r[0].value, str) and r[0].value.startswith("Check:"):
                for col in ("B", "C", "D"):
                    f = wb[sheet][f"{col}{r[0].row}"].value
                    if isinstance(f, str) and f.startswith("="):
                        checks.append((f"{sheet}!{col}{r[0].row} {r[0].value}", x.value(f"{sheet}!{col}{r[0].row}")))
    checks += [("Mapped_TB!R1 TB total CY", x.value("Mapped_TB!R1")), ("Mapped_TB!R2 TB total PY", x.value("Mapped_TB!R2"))]
    for name, v in checks:
        rows.append({"figure": f"CHECK {name}", "year": "", "answer_key": "0.00", "workbook": f"{float(v):.2f}",
                     "workbook_unrounded": f"{float(v):.6f}", "diff": f"{float(v):.2f}", "result": "PASS" if abs(float(v)) < 0.005 else "FLAG"})
    report = PROJ / "test-reports" / "linked_xlsx_check.csv"
    with open(report, "w", newline="", encoding="utf-8") as fh:
        w = csv.DictWriter(fh, fieldnames=list(rows[0]))
        w.writeheader()
        w.writerows(rows)
    for r in rows:
        print(f"{r['result']:5s} {r['figure'][:70]:70s} {r['year']:10s} key {r['answer_key']:>9s} wb {r['workbook']:>9s} diff {r['diff']}")
    print(f"\n{fs_path}\n{OUT / 'ITFL_FY26_Mapped_TB.xlsx'}\n{report}")
    print("ALL FIGURES WITHIN 0.01 CRORE" if not fails else f"{fails} FIGURE(S) OUTSIDE 0.01 CRORE")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
