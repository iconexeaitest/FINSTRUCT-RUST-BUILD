"""Validate the synthetic trial balances and (optionally) write answer_key.md for each.

Run (from anywhere):
    "D:\\Claude projects\\projects\\finance\\FinStruct (FS Builder)\\app\\.venv\\Scripts\\python.exe" tbcheck.py            # validate only
    ... tbcheck.py --write-keys                                                                                           # validate and (re)write answer_key.md

Convention (same as the app): debit = plus, credit = minus, whole rupees.
Checks per TYPE folder (DIV1 DIV2 LLP PART PROP AOP NPO):
  1. header is exactly: Ref code,Name as per Books,Final Closing CY,Prev Year Figure
  2. every Ref code exists in app/templates/Master-codes-<TYPE>.csv (and in app/backend/masters/<TYPE>.json)
  3. CY column sums to 0 and PY column sums to 0
  4. 40 to 120 ledgers; at least one depreciation ledger; at least one credit balance;
     at least one party-named ledger; TB-derived assets = liabilities + equity in both years
  5. TYPE-specific: DIV1 stress (negative and falling net worth, cash loss in CY); NPO has cash/bank ledgers for R&P
Exit code 1 if any check fails.
"""
import csv
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]  # FinStruct (FS Builder)
TEMPLATES = ROOT / "app" / "templates"
MASTERS = ROOT / "app" / "backend" / "masters"
TYPES = ["DIV1", "DIV2", "LLP", "PART", "PROP", "AOP", "NPO"]
HEADER = ["Ref code", "Name as per Books", "Final Closing CY", "Prev Year Figure"]

EQUITY_GROUPS = {
    "Shareholders' funds", "Equity", "Partners' funds", "Proprietor's funds",
    "Members' funds", "Corpus fund", "Earmarked funds", "Reserves and surplus",
}
PARTY_RE = re.compile(
    r"\b(Mr|Mrs|Ms|Dr|Ltd|Pvt|Traders|Mills|Distributors|Services|Foundation|Holdings|Co)\b")


def load_master(t):
    m = {}
    with open(TEMPLATES / f"Master-codes-{t}.csv", encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            m[r["Code"]] = r
    js = json.load(open(MASTERS / f"{t}.json", encoding="utf-8"))
    jcodes = {ln["code"] for ln in js["lines"]}
    return m, jcodes


def read_tb(t):
    path = HERE / t / "TB.csv"
    with open(path, encoding="utf-8", newline="") as f:
        rdr = csv.reader(f)
        header = next(rdr)
        rows = [r for r in rdr if r]
    return header, rows


def is_asset(group):
    g = group.lower()
    return "assets" in g or group == "Investments"


def totals(rows, master, col):
    """col = 2 (CY) or 3 (PY). Returns dict of key figures in rupees."""
    bs_asset = bs_equity = bs_other = 0
    pl = {}
    oci = 0
    income = revenue = 0
    tax = 0
    dep = 0
    for r in rows:
        code, name, v = r[0], r[1], int(r[col])
        m = master[code]
        st, grp, head = m["Statement"], m["Group"], m["Heading"]
        if st == "BS":
            if is_asset(grp):
                bs_asset += v
            elif grp in EQUITY_GROUPS:
                bs_equity += v
            else:
                bs_other += v
        elif st == "OCI":
            oci += v
        elif st == "PL":
            pl[grp] = pl.get(grp, 0) + v
            if grp == "Income":
                income += -v
                if head != "Other income":
                    revenue += -v
            if grp == "Tax expense":
                tax += v
            if "depreciation" in head.lower() or "depreciation" in name.lower() or "amortisation" in name.lower():
                if grp == "Expenses" or grp == "Expenditure":
                    dep += v
    pl_total = sum(pl.values())
    tax_total = pl.get("Tax expense", 0)
    pbt = -(pl_total - tax_total)
    pat = -pl_total
    equity = -bs_equity + pat - oci
    return {
        "total_assets": bs_asset,
        "equity": equity,
        "other_liabilities": -bs_other,
        "revenue": revenue,
        "total_income": income,
        "pbt": pbt,
        "tax": tax_total,
        "pat": pat,
        "oci": -oci,
        "tci": pat - oci,
        "dep": dep,
        "cash_profit": pat + dep,
    }


def crore(x):
    return f"{x / 1e7:,.2f}"


def check(t, write_keys):
    errs = []
    master, jcodes = load_master(t)
    header, rows = read_tb(t)
    if header != HEADER:
        errs.append(f"header {header}")
    bad = [r[0] for r in rows if r[0] not in master]
    if bad:
        errs.append(f"codes not in master csv: {sorted(set(bad))}")
    badj = [r[0] for r in rows if r[0] not in jcodes]
    if badj:
        errs.append(f"codes not in master json: {sorted(set(badj))}")
    if errs:
        return errs, None
    for r in rows:
        if len(r) != 4:
            errs.append(f"bad row {r}")
    cy_sum = sum(int(r[2]) for r in rows)
    py_sum = sum(int(r[3]) for r in rows)
    if cy_sum != 0:
        errs.append(f"CY sum {cy_sum}")
    if py_sum != 0:
        errs.append(f"PY sum {py_sum}")
    n = len(rows)
    if not 40 <= n <= 120:
        errs.append(f"ledger count {n}")
    if not any("depreciation" in r[1].lower() for r in rows):
        errs.append("no depreciation ledger")
    if not any(int(r[2]) < 0 or int(r[3]) < 0 for r in rows if master[r[0]]["Statement"] == "BS"):
        errs.append("no credit balance")
    if not any(PARTY_RE.search(r[1]) for r in rows):
        errs.append("no party-named ledger")
    cy, py = totals(rows, master, 2), totals(rows, master, 3)
    for lab, k in (("CY", cy), ("PY", py)):
        if k["total_assets"] != k["equity"] + k["other_liabilities"]:
            errs.append(f"{lab} assets {k['total_assets']} != equity {k['equity']} + liabilities {k['other_liabilities']}")
    if t == "DIV1":
        if not (cy["equity"] < 0 and py["equity"] < 0 and cy["equity"] < py["equity"]):
            errs.append("DIV1 stress: net worth not negative and falling")
        if not cy["cash_profit"] < 0:
            errs.append("DIV1 stress: no cash loss in CY")
    if t == "NPO":
        have = {r[0] for r in rows}
        if not {"TR_AS009", "TR_AS010"} <= have:
            errs.append("NPO: cash/bank ledgers missing for R&P")
    info = {"n": n, "cy": cy, "py": py, "neg": sum(1 for r in rows if int(r[2]) < 0)}
    if write_keys and not errs:
        write_key(t, cy, py, n)
    return errs, info


LABELS = {
    "DIV1": ("Net worth (equity)", "PBT", "PAT"),
    "DIV2": ("Total equity", "PBT", "PAT"),
    "LLP": ("Partners' funds (contribution + current + surplus)", "Profit before tax (after partners' remuneration and interest on capital)", "PAT"),
    "PART": ("Partners' funds (capital + current + reserve, net of drawings)", "Profit before tax (after partners' remuneration and interest on capital)", "Profit after tax"),
    "PROP": ("Proprietor's capital (closing)", "Net profit (no tax ledger in this master)", "Net profit"),
    "AOP": ("Members' funds (fund + sinking + repairs + surplus)", "Surplus before tax", "Surplus after tax"),
    "NPO": ("Funds (corpus + earmarked + reserves + accumulated surplus)", "Surplus / (deficit)", "Surplus / (deficit) after tax"),
}


def write_key(t, cy, py, n):
    eq, pbt, pat = LABELS[t]
    rows = [
        ("Total assets (net of accumulated depreciation and allowances)", "total_assets"),
        (eq, "equity"),
        ("Other liabilities (non-equity, incl. loans, capital grants)", "other_liabilities"),
        ("Revenue (Income group excluding the 'Other income' heading)", "revenue"),
        ("Total income", "total_income"),
        (pbt, "pbt"),
        ("Tax expense", "tax"),
        (pat, "pat"),
        ("Depreciation and amortisation (from ledgers)", "dep"),
        ("Cash profit/(loss) = PAT + depreciation", "cash_profit"),
    ]
    if t == "DIV2":
        rows.insert(8, ("OCI, net (loss negative)", "oci"))
        rows.insert(9, ("Total comprehensive income", "tci"))
    lines = [
        f"# Answer key - SYNTHETIC {t} dataset ({n} ledgers)",
        "",
        "All figures are SYNTHETIC. Generated by `tbcheck.py --write-keys` from TB.csv and the app's master codes.",
        "INR, whole rupees; brackets = negative. CY = current year, PY = previous year.",
        "",
        "| Item | CY (INR) | PY (INR) | CY (INR crore) | PY (INR crore) |",
        "|---|---:|---:|---:|---:|",
    ]
    for lab, k in rows:
        def f(x):
            return f"({abs(x):,})" if x < 0 else f"{x:,}"

        def c(x):
            return f"({crore(abs(x))})" if x < 0 else crore(x)
        lines.append(f"| {lab} | {f(cy[k])} | {f(py[k])} | {c(cy[k])} | {c(py[k])} |")
    lines += [
        "",
        "Checks passed: both years sum to zero; assets = equity + other liabilities; codes valid against the master.",
        "Profit is shown in the TB as open P&L ledgers (not yet closed into capital); the opening capital / surplus ledger is the prior-year closing balance.",
    ]
    (HERE / t / "answer_key.md").write_text("\n".join(lines) + "\n", encoding="utf-8")


def main():
    write_keys = "--write-keys" in sys.argv
    failed = False
    for t in TYPES:
        errs, info = check(t, write_keys)
        if errs:
            failed = True
            print(f"{t}: FAIL")
            for e in errs:
                print("   -", e)
        else:
            cy, py = info["cy"], info["py"]
            print(f"{t}: OK  ledgers={info['n']} credit-balance ledgers={info['neg']}  "
                  f"assets CY {cy['total_assets']:,} PY {py['total_assets']:,}  "
                  f"equity CY {cy['equity']:,} PY {py['equity']:,}  PAT CY {cy['pat']:,} PY {py['pat']:,}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
