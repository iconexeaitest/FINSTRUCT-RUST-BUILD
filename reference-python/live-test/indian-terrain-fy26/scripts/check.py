"""Verify MAPPED_TB.csv: header, codes, integer rupees, CY and PY sums = 0, rounding ledger size, and roll-ups vs published totals.

Run:  app\\.venv\\Scripts\\python.exe -I scripts\\check.py     (exit code 0 = all hard checks pass)
"""
import csv
import sys
from collections import defaultdict
from decimal import Decimal as D
from pathlib import Path

WORK = Path(__file__).resolve().parent.parent
MASTER = Path(r"D:\Claude projects\projects\finance\FinStruct (FS Builder)\app\templates\Master-codes-DIV2.csv")
UNIT = 100_000            # 0.01 crore = published rounding unit, in rupees
fails = []


def hard(ok, msg):
    print(("PASS  " if ok else "FAIL  ") + msg)
    if not ok:
        fails.append(msg)


# ---- master
master = {r["Code"]: r for r in csv.DictReader(open(MASTER, encoding="utf-8-sig"))}

# ---- TB
raw = open(WORK / "MAPPED_TB.csv", "rb").read()
text = raw.decode("utf-8-sig")
first = text.splitlines()[0]
hard(first == "Ref code,Name as per Books,Final Closing CY,Prev Year Figure", "header exactly matches template")
rows = list(csv.DictReader(text.splitlines(), skipinitialspace=False))
hard(len(rows) > 0, f"{len(rows)} ledger rows")
names = [r["Name as per Books"] for r in rows]
hard(len(names) == len(set(names)), "ledger names unique")
bad = [r["Ref code"] for r in rows if r["Ref code"] not in master]
hard(not bad, f"all codes exist in Master-codes-DIV2.csv {bad}")
ints = all(r["Final Closing CY"].lstrip("-").isdigit() and r["Prev Year Figure"].lstrip("-").isdigit() for r in rows)
hard(ints, "all amounts are whole rupees")
cy = {i: int(r["Final Closing CY"]) for i, r in enumerate(rows)}
py = {i: int(r["Prev Year Figure"]) for i, r in enumerate(rows)}
hard(sum(cy.values()) == 0, f"CY sum = {sum(cy.values())}")
hard(sum(py.values()) == 0, f"PY sum = {sum(py.values())}")

rd = [i for i, r in enumerate(rows) if r["Name as per Books"] == "Rounding difference (published rounding)"]
hard(len(rd) == 1, "exactly one 'Rounding difference (published rounding)' ledger")
i = rd[0]
limit = UNIT * len(rows)
print(f"INFO  residual rounding ledger: CY {cy[i]:,} INR, PY {py[i]:,} INR; allowed < {limit:,} (1 published unit {UNIT:,} x {len(rows)} lines)")
hard(abs(cy[i]) < limit and abs(py[i]) < limit, "rounding residual below limit")
hard(master[rows[i]["Ref code"]]["Heading"] == "Other expenses", "rounding ledger mapped to an Other expenses code")
adj = [(r["Name as per Books"], cy[k], py[k]) for k, r in enumerate(rows) if r["Name as per Books"].startswith("Rounding to published total")]
for n, a, b in adj:
    print(f"INFO  in-caption rounding: {n}: CY {a:,} PY {b:,}")

# ---- roll-ups from the TB (credit shown positive for liabilities/equity/income)
def roll(col, pred):
    return sum(col[k] for k, r in enumerate(rows) if pred(master[r["Ref code"]]))


def grp(col, group_prefix):
    return roll(col, lambda m: m["Group"].startswith(group_prefix))


def calc(col):
    out = {}
    out["Total assets"] = roll(col, lambda m: m["Statement"] == "BS" and m["Code"].startswith("IA_AS"))
    eq_codes = lambda m: m["Group"] == "Equity"
    out["Total liabilities"] = -roll(col, lambda m: m["Statement"] == "BS" and m["Code"].startswith("IA_EL") and m["Group"] != "Equity")
    revenue = -roll(col, lambda m: m["Heading"] == "Revenue from operations")
    pl_income = -roll(col, lambda m: m["Statement"] == "PL" and m["Group"] == "Income")
    out["Revenue from operations"] = revenue
    out["Other income"] = pl_income - revenue
    out["Total income"] = pl_income
    exp_all = roll(col, lambda m: m["Statement"] == "PL" and m["Group"] == "Expenses")
    da = roll(col, lambda m: m["Heading"] == "Depreciation and amortisation expense")
    fin = roll(col, lambda m: m["Heading"] == "Finance costs")
    out["Total expenses"] = exp_all - da - fin
    out["EBITDA"] = pl_income - out["Total expenses"]
    out["PBT before exceptional"] = out["EBITDA"] - da - fin
    exc = roll(col, lambda m: m["Heading"] == "Exceptional items")
    out["PBT after exceptional"] = out["PBT before exceptional"] - exc
    out["Current tax"] = roll(col, lambda m: m["Code"] == "IA_PL042")
    out["Deferred tax"] = roll(col, lambda m: m["Code"] == "IA_PL043")
    out["PAT"] = -roll(col, lambda m: m["Statement"] == "PL")
    out["OCI net"] = -roll(col, lambda m: m["Statement"] == "OCI")
    out["TCI"] = out["PAT"] + out["OCI net"]
    # closing equity = TB equity (credit +) incl. opening RE, plus profit and OCI of the year
    out["Total equity"] = -roll(col, lambda m: m["Group"] == "Equity") + out["TCI"]
    out["Total equity and liabilities"] = out["Total equity"] + out["Total liabilities"]
    return out


calc_cy, calc_py = calc(cy), calc(py)

# ---- published figures from extracted_figures.csv (by text line)
pub = {}
for r in csv.DictReader(open(WORK / "extracted_figures.csv", encoding="utf-8-sig")):
    if r["text_line"] and r["cy_FY2025-26"] and r["section"] in ("BS - Totals", "BS - Assets", "BS - Equity", "BS - Non-current liabilities",
                                                                    "BS - Current liabilities", "P&L", "P&L - OCI/TCI"):
        pub[int(r["text_line"])] = (D(r["cy_FY2025-26"]) * 10_000_000, D(r["py_FY2024-25"]) * 10_000_000)
MAP = [("Total assets", 3873, 1), ("Total equity", 3878, 1), ("Total liabilities", 3898, 1), ("Total equity and liabilities", 3899, 1),
       ("Revenue from operations", 3929, 1), ("Other income", 3930, 1), ("Total income", 3931, 1), ("Total expenses", 3938, 1),
       ("EBITDA", 3939, 1), ("PBT before exceptional", 3943, 1), ("PBT after exceptional", 3945, 1),
       ("Current tax", 3947, 1), ("Deferred tax", 3948, 1), ("PAT", 3951, 1), ("OCI net", 3956, 1), ("TCI", 3957, 1)]
print("\n%-30s %16s %16s %12s | %16s %16s %12s" % ("Roll-up vs published (INR)", "CY TB", "CY published", "CY diff", "PY TB", "PY published", "PY diff"))
for lab, ln, _ in MAP:
    pc, pp = pub[ln]
    dc, dp = calc_cy[lab] - pc, calc_py[lab] - pp
    print("%-30s %16s %16s %12s | %16s %16s %12s" % (lab, f"{calc_cy[lab]:,}", f"{int(pc):,}", f"{int(dc):,}", f"{calc_py[lab]:,}", f"{int(pp):,}", f"{int(dp):,}"))
    hard(dc == 0, f"CY {lab} equals published")
    hard(abs(dp) <= UNIT, f"PY {lab} within one published unit of published (diff {int(dp):,})")

# caption-level: every BS face line ties (using TB roll-up by heading)
def cap(col, heading_prefix, group_contains=None, codes=None):
    return roll(col, lambda m: (codes is None or m["Code"] in codes) and m["Statement"] == "BS" and m["Heading"].startswith(heading_prefix)
                and (group_contains is None or group_contains in m["Group"]))


CAP = [("Property, plant and equipment", "Property, Plant", None, 3856, 1), ("Right-of-use assets", "Right-of-use", None, 3857, 1),
       ("Inventories", "Inventories", None, 3863, 1), ("Investments (current)", "Investments", "Current", 3865, 1),
       ("Trade receivables (current)", "Trade receivables", "Current", 3866, 1), ("Cash and cash equivalents", "Cash and cash equivalents", None, 3867, 1),
       ("Bank balances other", "Bank balances other", None, 3868, 1), ("Loans (current)", "Loans", "Current", 3869, 1),
       ("Current tax assets", "Current tax assets", None, 3870, 1), ("Other current assets", "Other current assets", None, 3871, 1),
       ("Equity share capital", "Equity share capital", None, 3876, -1),
       ("Borrowings NC", "Borrowings", "Non-current", 3882, -1), ("Lease liabilities NC", "Lease liabilities", "Non-current", 3883, -1),
       ("Other fin. liab. NC", "Other financial liabilities", "Non-current", 3884, -1), ("Provisions NC", "Provisions", "Non-current", 3885, -1),
       ("Borrowings C", "Borrowings", "Current", 3889, -1), ("Lease liabilities C", "Lease liabilities", "Current", 3890, -1),
       ("Trade payables MSE", None, None, 3892, -1), ("Trade payables other", None, None, 3893, -1),
       ("Other fin. liab. C", "Other financial liabilities", "Current", 3894, -1), ("Customer loyalty", "Other current liabilities", None, 3895, -1),
       ("Provisions C", "Provisions", "Current", 3896, -1)]
print("\nCaption tie-outs (BS face lines), difference in INR (CY / PY):")
for lab, head, gc, ln, sg in CAP:
    if lab == "Trade payables MSE":
        f = lambda col: -roll(col, lambda m: m["Code"] == "IA_EL037")
    elif lab == "Trade payables other":
        f = lambda col: -roll(col, lambda m: m["Code"] == "IA_EL038")
    elif lab == "Inventories":
        f = lambda col: cap(col, "Inventories")
    else:
        f = lambda col, head=head, gc=gc, sg=sg: sg * cap(col, head, gc)
    pc, pp = pub[ln]
    dc, dp = f(cy) - pc, f(py) - pp
    flag = "" if (dc == 0 and dp == 0) else "  <-- differs"
    print(f"  {lab:32s} {int(dc):>10,} / {int(dp):>10,}{flag}")
    hard(dc == 0 and dp == 0, f"caption {lab} ties to face")

print("\nDone.")
if fails:
    print(f"\n{len(fails)} CHECK(S) FAILED")
    sys.exit(1)
print("\nALL HARD CHECKS PASSED")
