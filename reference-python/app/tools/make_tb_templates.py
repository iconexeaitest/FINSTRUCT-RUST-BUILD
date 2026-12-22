"""Builds the mapped trial balance templates, one per entity type, into app/templates/ (xlsx and csv).
Run:  .venv\\Scripts\\python.exe tools\\make_tb_templates.py
The xlsx follows the office's Google Apps Script working trial balance (Engine_WTB.gs): a 15-column Mapped_TB sheet
(REF CODE input with a drop-down; B-F looked up from SchIII_Master; L/M summed from Adjustments; N = K + L - M), the
SchIII_Master sheet, an Adjustments sheet and a How to fill sheet. FinStruct reads REF CODE, the ledger name, the
amounts and the prior-year column; the lookup columns are for the preparer's eyes."""
import csv
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
APP = os.path.dirname(HERE)
sys.path.insert(0, APP)

from openpyxl import Workbook  # noqa: E402
from openpyxl.styles import Alignment, Font  # noqa: E402

from backend import masters_loader  # noqa: E402
from backend.xl_linked import write_adj_sheet, write_master_sheet, write_tb_sheet  # noqa: E402

OUT = os.path.join(APP, "templates")
LABEL = {
    "DIV1": "Company - Schedule III Division I (non Ind AS)", "DIV2": "Company - Schedule III Division II (Ind AS)",
    "LLP": "LLP", "PART": "Partnership firm", "PROP": "Proprietorship", "AOP": "AOP / BOI",
    "NPO": "Trust / society / NPO",
}
CSV_HEAD = ["Ref code", "Name as per Books", "Final Closing CY", "Prev Year Figure"]
GUIDE = [
    "HOW TO FILL THIS MAPPED TRIAL BALANCE ({label})",
    "",
    "1. One row per ledger on Mapped_TB, from row 2. Column A (REF CODE) is the master line the ledger belongs to: pick it from the drop-down. Columns B-F show what you picked.",
    "2. Column G is the ledger name as in your books. Keep one row per ledger; do not add totals or blank separator rows.",
    "3. Signs: debit is plus, credit is minus, in every amount column. Assets and expenses are normally plus; liabilities, capital and income are normally minus.",
    "4. Column K (Closing Bal (Book)) is the year-end balance. Opening, Debit and Credit Transactions (H-J) are optional.",
    "5. Adjustments: enter each entry on the Adjustments sheet (Ledger Name exactly as in column G, debit or credit amount). Columns L and M add them up; N = K + L - M is the final closing.",
    "6. Prev Year Figure (column O) is last year's final closing for the same ledger, with the same sign rule. Leave blank if there is none.",
    "7. The total of column N must be zero (debits equal credits). The check cell R1 turns red if it is not; R2 checks column O.",
    "8. REF CODE is optional per row (a red cell). A ledger with no REF CODE is mapped by FinStruct in the usual way (it proposes, you confirm).",
    "9. In FinStruct: open the engagement > Intake > choose this file. A wrong REF CODE stops the load and lists the rows.",
    "   REF CODEs arrive as proposals marked 'file': you still confirm them on the Mapping screen (Confirm all above 99% does it in one click).",
    "10. Use the template for the right entity type: the codes differ for each. SchIII_Master lists every code allowed for {label}.",
    "11. CSV users: use the .csv template of the same name. It has four columns: Ref code, Name as per Books, Final Closing CY, Prev Year Figure.",
]


def master_rows(fmt):
    out = []
    for ln in masters_loader.master_lines(fmt):
        if ln.get("statement") in ("RP", "SOCE"):
            continue
        out.append((ln["code"], ln.get("statement") or "", ln.get("heading") or "", ln.get("sub_heading") or "",
                    ln.get("group") or ""))
    return out


def build_workbook(fmt, rows=None):
    """The template workbook; `rows` = [{"code", "name", "book", "py"}] fills it (used for worked examples)."""
    lines = [ln for ln in masters_loader.master_lines(fmt) if ln.get("statement") not in ("RP", "SOCE")]
    wb = Workbook()
    ws = wb.active
    ws.title = "Mapped_TB"
    ms = wb.create_sheet("SchIII_Master")
    mlast = write_master_sheet(ms, lines)
    write_tb_sheet(ws, rows or [], mlast)
    write_adj_sheet(wb.create_sheet("Adjustments"), [])
    gs = wb.create_sheet("How to fill")
    for i, t in enumerate(GUIDE, 1):
        gs.cell(row=i, column=1, value=t.format(label=LABEL[fmt])).alignment = Alignment(wrap_text=True)
    gs["A1"].font = Font(bold=True, size=12)
    gs.column_dimensions["A"].width = 130
    return wb


def build(fmt):
    rows = master_rows(fmt)
    build_workbook(fmt).save(os.path.join(OUT, f"Mapped-TB-template-{fmt}.xlsx"))
    with open(os.path.join(OUT, f"Mapped-TB-template-{fmt}.csv"), "w", encoding="utf-8-sig", newline="") as fh:
        csv.writer(fh).writerow(CSV_HEAD)
    with open(os.path.join(OUT, f"Master-codes-{fmt}.csv"), "w", encoding="utf-8-sig", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(("Code", "Statement", "Heading", "Sub-heading", "Group"))
        w.writerows(rows)
    return len(rows)


def main():
    os.makedirs(OUT, exist_ok=True)
    for fmt in masters_loader.FORMATS:
        print(fmt, build(fmt), "codes")
    with open(os.path.join(OUT, "READ-ME.txt"), "w", encoding="utf-8") as fh:
        fh.write("MAPPED TRIAL BALANCE TEMPLATES\n\nPick the file for your entity type:\n")
        for fmt in masters_loader.FORMATS:
            fh.write(f"  Mapped-TB-template-{fmt}.xlsx / .csv   {LABEL[fmt]}\n")
        fh.write("\nColumn A (Ref code) names the master line for each ledger. Master-codes-<type>.csv lists every allowed code.\n"
                 "Debit is plus, credit is minus. FinStruct reads the Ref code as your proposal and you still confirm it.\n"
                 "Open the xlsx 'How to fill' sheet for the full steps.\n")


if __name__ == "__main__":
    main()
