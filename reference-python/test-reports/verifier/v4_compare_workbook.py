"""Verifier script 4: read the Excel-recalculated copy (data_only), compare to answer key and to v1 TB recompute;
scan for errors / hard-coded constants; compare bumped copy for flow-through."""
import json, pathlib, re
import openpyxl

V = pathlib.Path(__file__).resolve().parent
ROOT = V.parents[1]
vals = openpyxl.load_workbook(V / "recalc_linked.xlsx", data_only=True)
bump = openpyxl.load_workbook(V / "recalc_linked_bump.xlsx", data_only=True)
form = openpyxl.load_workbook(ROOT / "test-reports/outputs/ITFL_FY26_FS_linked.xlsx")

def nm(wb, name):
    d = form.defined_names[name]
    (sh, ref), = list(d.destinations)
    return wb[sh][ref.replace("$", "")].value

KEY = [("BS_ASSETS", 438.98, 442.34), ("BS_EQUITY", 183.92, 182.82), ("BS_LIABILITIES", 255.06, 259.52),
       ("BS_EL", 438.98, 442.34), ("TOTAL_INCOME", 381.81, 345.36), ("PBT_PRE", 3.29, -41.01),
       ("PBT", 2.71, -41.01), ("TAX", 7.62, 1.65), ("PAT", -4.91, -42.66), ("OCI", -0.29, -0.10),
       ("TCI", -5.20, -42.76), ("EPS_BASIC", -0.98, -9.48), ("EPS_DILUTED", -0.98, -9.48)]
print("== Named totals vs answer key (Excel recalculated) ==")
for n, kc, kp in KEY:
    c, p = nm(vals, n + "_CY"), nm(vals, n + "_PY")
    f = lambda x, k: "OK" if isinstance(x, (int, float)) and abs(x - k) < 0.005 else (f"d={x-k:+.4f}" if isinstance(x, (int, float)) else f"VAL={x!r}")
    print(f"{n:15s} CY {c!r:>22} key {kc:8.2f} {f(c,kc):10s} | PY {p!r:>22} key {kp:8.2f} {f(p,kp)}")

ws = vals["PL"]
print("PL rows:")
for r in range(7, 44):
    a = ws.cell(r, 1).value
    if a: print(f"  {r:3d} {str(a)[:70]:70s} {ws.cell(r,3).value!r:>24} {ws.cell(r,4).value!r:>24}")
ws = vals["BS"]
print("BS rows:")
for r in range(7, 53):
    a = ws.cell(r, 1).value
    if a: print(f"  {r:3d} {str(a)[:70]:70s} {ws.cell(r,3).value!r:>24} {ws.cell(r,4).value!r:>24}")
for s in ("SOCE", "CFS"):
    ws = vals[s]; print(s, "rows:")
    for r in range(6, ws.max_row + 1):
        row = [ws.cell(r, c).value for c in range(1, ws.max_column + 1)]
        if any(v is not None for v in row[1:]) and row[0] and not str(row[0]).startswith(("As per", "For ")):
            print(f"  {r:3d} {str(row[0])[:60]:60s}", [round(v, 4) if isinstance(v, float) else v for v in row[1:]])
print("Header text:", [vals["BS"].cell(r, 1).value for r in range(1, 5)])
print("Signature date cell:", vals["BS"]["A74"].value, "|", vals["BS"]["C59"].value)

# error scan and hard-coded constants
print("== error / constant scan ==")
STATEMENTS = [s for s in form.sheetnames if s in ("BS", "PL", "SOCE", "CFS") or s.startswith("Note_")]
errs, consts = [], []
for s in form.sheetnames:
    for row in vals[s].iter_rows():
        for c in row:
            if isinstance(c.value, str) and re.match(r"#(REF!|VALUE!|DIV/0!|NAME\?|N/A|NUM!|NULL!)", c.value):
                errs.append(f"{s}!{c.coordinate}={c.value}")
for s in STATEMENTS:
    for row in form[s].iter_rows():
        for c in row:
            if isinstance(c.value, (int, float)) and not isinstance(c.value, bool):
                consts.append(f"{s}!{c.coordinate}={c.value}")
print("errors:", errs or "none")
print("numeric constants on statement/note sheets:", len(consts))
print("  ", consts)

print("== flow-through: Mapped_TB!K13 (IA_AS038 inventories) +1,00,00,000 ==")
pairs = [("Mapped_TB", "N13"), ("Mapped_TB", "R1"), ("Note_7_Inventories", "B9"), ("BS", "C16"), ("BS", "C25"), ("BS", "C26"),
         ("BS", "C52"), ("CFS", "C22"), ("CFS", "C32"), ("CFS", "C53"), ("CFS", "C57")]
for s, a in pairs:
    print(f"  {s}!{a}: before {vals[s][a].value!r}  after {bump[s][a].value!r}")
