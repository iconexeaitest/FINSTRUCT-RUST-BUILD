"""Build extracted_figures.csv, MAPPED_TB.csv (+ provenance), answer_key.md, facts.json from the 17th Annual Report text.

Run:  app\\.venv\\Scripts\\python.exe -I scripts\\build.py      (from the work folder)
All figures are rupees crore as published (2 decimals); TB values are converted exactly (x 1e7).
"""
import csv
import json
import re
import sys
from decimal import Decimal as D
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import common as c  # noqa: E402

W = c.WORK
CR = c.crore_to_rupees

# ------------------------------------------------------------------ face statements (parsed, not typed)
BS = {r["line"]: r for r in c.parse_face(3851, 3899)}
PL = {r["line"]: r for r in c.parse_face(3922, 3960)}
CF = {r["line"]: r for r in c.parse_face(3984, 4029)}


def face(line):
    r = {**BS, **PL, **CF}[line]
    return r


# face line -> (sign of TB debit-plus representation relative to printed number, label for messages)
# sign +1: printed positive = debit (assets, expenses); -1: printed positive = credit (equity, liabilities, income;
# also items printed income-signed such as exceptional items and OCI)
FACE_SIGN = {
    3856: +1, 3857: +1, 3859: +1, 3860: +1, 3863: +1, 3865: +1, 3866: +1, 3867: +1, 3868: +1, 3869: +1, 3870: +1, 3871: +1,
    3876: -1, 3882: -1, 3883: -1, 3884: -1, 3885: -1,
    3889: -1, 3890: -1, 3892: -1, 3893: -1, 3894: -1, 3895: -1, 3896: -1,
    3929: -1, 3930: -1,
    3933: +1, 3934: +1, 3935: +1, 3936: +1, 3937: +1, 3941: +1, 3942: +1,
    3944: -1,                       # exceptional items printed (0.58) = income-signed -> expense is debit
    3947: +1, 3948: +1, 3949: +1,
    3954: -1, 3955: -1,             # OCI printed income-signed: (0.39) loss = debit ; 0.10 tax credit = credit
}

# note start anchors (for page refs)
NOTE_ANCHOR = {
    "2": r"^2\. PROPERTY, PLANT", "2A": r"^2A - Right of use", "3": r"^3\. Other Financial Assets", "4": r"^4\. Deferred Tax",
    "5": r"^5\. Inventories", "6": r"^6\. Investments", "7": r"^7\. Trade receivables", "8": r"^8\. Cash and cash equivalents",
    "9": r"^9\. Bank Balances", "10": r"^10\. Loans", "11": r"^11\. Current Tax Assets", "12": r"^12\. Other Current assets",
    "13": r"^13\. Equity share capital", "14": r"^14\. Other Equity", "15": r"^15\. Borrowings", "16": r"^16\. Lease Liabilities",
    "17": r"^17\. Other Financial Liabilities", "18": r"^18\. NON-CURRENT PROVISIONS", "19": r"^19\. Trade payables",
    "20": r"^20\. Other financial liabilities", "21": r"^21\. Customer Loyalty", "22": r"^22\. Provisions",
    "23": r"^23\. Revenue from Operations", "24": r"^24\. Other income", "25": r"^25\. Purchase of finished goods",
    "26": r"^26\. \(Increase\) / Decrease", "27": r"^27\. Garment Processing", "28": r"^28\. Employee Benefits Expense",
    "29": r"^29\. Other Expenses", "30": r"^30\. Depreciation", "31": r"^31\. Finance Costs", "32": r"^32\. Other Comprehensive",
    "33": r"^33\. Income tax expense", "42": r"^42\. Exceptional Items", "face": None,
}
NOTE_LINE = {k: c.find(v, 4685) for k, v in NOTE_ANCHOR.items() if v}


def page_for(note, anchor):
    if note == "face" or note not in NOTE_LINE:
        return None
    start = NOTE_LINE[note]
    n = c.find(anchor, start) if anchor else start
    return {"line": n, "pdf_page": c.page_of[n], "printed_folio": c.folio_of[c.page_of[n]]}


# ------------------------------------------------------------------ ledger table
# (code, ledger name, CY crore, PY crore, note, anchor-regex-or-None, face line it rolls up to)
# Sign convention is applied below: value is entered as the PRINTED POSITIVE amount and `kind` decides the sign.
# A = asset/expense-type (debit +), L = liability/equity/income-type (credit -)
LEDGERS = []


def A(code, name, cy, py, note, anchor=None, fl=None):
    LEDGERS.append(dict(code=code, name=name, cy=D(cy), py=D(py), side=+1, note=note, anchor=anchor, fl=fl))


def L(code, name, cy, py, note, anchor=None, fl=None):
    LEDGERS.append(dict(code=code, name=name, cy=D(cy), py=D(py), side=-1, note=note, anchor=anchor, fl=fl))


# --- Non-current assets
A("IA_AS003", "Plant and equipment - gross block (Note 2)", "1.81", "1.81", "2", None, 3856)
A("IA_AS065", "Electrical installation - gross block (Note 2)", "4.69", "3.88", "2", None, 3856)
A("IA_AS006", "Office equipment - gross block (Note 2)", "0.98", "0.98", "2", None, 3856)
A("IA_AS007", "Computers - gross block (Note 2)", "1.44", "1.44", "2", None, 3856)
A("IA_AS005", "Vehicles - gross block (Note 2)", "0.69", "0.69", "2", None, 3856)
A("IA_AS004", "Furniture and fixtures - gross block (Note 2)", "50.90", "50.07", "2", None, 3856)
A("IA_AS008", "Accumulated depreciation - PPE, all classes (Note 2)", "-46.32", "-41.30", "2", None, 3856)
A("IA_AS009", "Right-of-use assets - Buildings, net carrying amount (Note 2A)", "14.12", "24.41", "2A", None, 3857)
A("IA_AS009", "Right-of-use assets - Fixtures, net carrying amount (Note 2A)", "0.45", "0.83", "2A", None, 3857)
A("IA_AS028", "Security deposits - showroom leases (Note 3)", "13.03", "13.84", "3", None, 3859)
A("IA_AS030", "Deferred tax assets (net) (Note 4)", "10.98", "18.60", "4", None, 3860)
# --- Current assets
A("IA_AS038", "Inventories - finished goods / bought-out goods (Note 5)", "74.73", "70.75", "5", None, 3863)
A("IA_AS040", "Investment in SBI Magnum Ultra Short Duration Fund - Growth (Note 6)", "2.47", "0.30", "6", r"SBI Magnum", 3865)
A("IA_AS040", "Investment in Aditya Birla Sun Life Savings Fund - Growth (Note 6)", "0.81", "0.01", "6", r"Aditya Birla", 3865)
A("IA_AS040", "Investment in Axis Corporate Debt Fund - Growth (Note 6)", "2.11", "0", "6", r"Axis Corporate", 3865)
A("IA_AS040", "Investment in ICICI Prudential Corporate Bond Fund - Growth (Note 6)", "2.73", "0", "6", r"ICICI Prudential", 3865)
A("IA_AS042", "Trade receivables - considered good, unsecured (Note 7)", "247.51", "236.64", "7", r"Trade receivables considered good", 3866)
A("IA_AS043", "Trade receivables - significant increase in credit risk (Note 7)", "9.91", "9.91", "7", r"significant increase in credit risk", 3866)
A("IA_AS045", "Loss allowance on trade receivables (Note 7)", "-9.91", "-9.91", "7", r"Less: Loss Allowance", 3866)
A("IA_AS047", "Balances with banks - current accounts (Note 8)", "0.04", "12.85", "8", r"In Current Accounts", 3867)
A("IA_AS046", "Cash on hand (Note 8)", "0.01", "0", "8", r"Cash on hand", 3867)
A("IA_AS050", "Fixed deposits with banks (Note 9)", "33.74", "30.82", "9", r"Fixed Deposits with Bank", 3868)
A("IA_AS053", "Loans and advances to employees (Note 10)", "0.17", "0.11", "10", r"Loans and advances to Employees", 3869)
A("IA_AS058", "TDS and TCS recoverable (Note 11)", "1.45", "1.03", "11", r"TDS & TCS", 3870)
A("IA_AS060", "Prepaid expenses (Note 12)", "1.42", "1.77", "12", r"Prepaid expenses", 3871)
A("IA_AS059", "Advances to suppliers (Note 12)", "3.49", "4.58", "12", r"Advances to suppliers", 3871)
A("IA_AS061", "GST receivable (Note 12)", "15.36", "8.22", "12", r"Tax Receivable - GST", 3871)
A("IA_AS059", "Travel advance to employees (Note 12)", "0.13", "0", "12", r"Travel advance", 3871)

# --- Equity (Retained earnings added below as derived opening balance)
L("IA_EL001", "Equity share capital (Note 13)", "10.13", "9.14", "13", r"fully paid equity shares", 3876)
L("IA_EL002", "Securities premium (Note 14)", "129.65", "105.64", "14", r"^Share Premium", None)
L("IA_EL004", "Capital reserve (Note 14)", "8.01", "8.01", "14", r"^Capital Reserve", None)
L("IA_EL016", "Money received against share warrants (Note 14)", "0", "18.70", "14", r"Money received against share warrants", None)

# --- Non-current liabilities
L("IA_EL017", "Term loans from banks - non-current (Note 15)", "0", "1.13", "15", r"Term loans from banks", 3882)
L("IA_EL022", "Lease liabilities - non-current (Note 16)", "10.94", "17.79", "16", r"Non Current", 3883)
L("IA_EL025", "Security deposits received from franchisee stores and distributors (Note 17)", "23.77", "25.94", "17", None, 3884)
L("IA_EL027", "Provision for gratuity - non-current (Note 18)", "2.28", "1.80", "18", None, 3885)
# --- Current liabilities
L("IA_EL032", "Cash credit - State Bank of India (Note 15)", "59.35", "59.28", "15", r"Cash Credit from State Bank", 3889)
L("IA_EL032", "Cash credit - Yes Bank (Note 15)", "23.11", "24.57", "15", r"Cash Credit from Yes Bank", 3889)
L("IA_EL033", "Current maturities of long-term borrowings - SBI GECL (Note 15)", "1.11", "1.13", "15", r"SBI - GCEL", 3889)
L("IA_EL033", "Current maturities of long-term borrowings - ICICI Bank vehicle loan (Note 15)", "0.03", "0.06", "15", r"ICICI Bank Limited - Vehicle Loan", 3889)
L("IA_EL036", "Lease liabilities - current (Note 16)", "7.23", "13.41", "16", r"^Current", 3890)
L("IA_EL037", "Trade payables - micro and small enterprises (Note 19)", "54.22", "49.11", "19", r"Trade payables : Micro", 3892)
L("IA_EL038", "Trade payables - others (Note 19)", "22.52", "10.31", "19", r"Trade Payables : Others", 3893)
L("IA_EL042", "Salaries, wages and other benefits payable (Note 20)", "2.26", "2.15", "20", r"Salaries, Wages", 3894)
L("IA_EL044", "Accrued expenses / other financial liabilities (Note 20)", "45.46", "49.85", "20", r"Accrued expenses", 3894)
L("IA_EL046", "Customer loyalty programme - contract liability (Note 21)", "0.89", "1.57", "21", r"As at the end of the year", 3895)
L("IA_EL048", "Provision for unavailed leave - current (Note 22)", "1.43", "1.07", "22", r"unavailed leave", 3896)
L("IA_EL048", "Provision for gratuity - current (Note 22)", "0.46", "0.36", "22", r"Provision for gratuity", 3896)

# --- P&L: income (credit)
L("IA_PL001", "Sale of goods (Note 23)", "380.84", "343.53", "23", r"^Sale of goods", 3929)
L("IA_PL001", "Revenue from redemption of loyalty points - deduction (Note 23)", "-3.17", "-2.93", "23", r"redemption of loyalty", 3929)
L("IA_PL049", "Gain on sale of investments (Note 24)", "0.52", "0.43", "24", r"Gain on sale of investments", 3930)
L("IA_PL009", "Gain on termination of leases (Note 24)", "1.10", "1.34", "24", r"Gain on termination", 3930)
L("IA_PL004", "Interest income - bank deposits (Note 24)", "1.89", "2.05", "24", r"^Interest income", 3930)
L("IA_PL004", "Unwinding of discount on security deposits (Note 24)", "0.49", "0.62", "24", r"Unwinding of discount", 3930)
L("IA_PL009", "Other income - employee loans interest and franchisee store recoveries (Note 24)", "0.14", "0.32", "24", r"^Other income", 3930)
# --- P&L: expenses (debit)
A("IA_PL011", "Purchase of stock-in-trade (Note 25)", "220.83", "183.39", "25", r"Purchase of stock-in-trade", 3933)
A("IA_PL012", "Changes in inventories of finished goods and bought-out goods - net (Note 26)", "-3.98", "26.71", "26", r"Total changes", 3934)
A("IA_PL010", "Garment re-processing charges (Note 27)", "1.53", "1.87", "27", r"Garment Re-Processing", 3935)
A("IA_PL014", "Salaries, wages and bonus (Note 28)", "21.87", "20.84", "28", r"Salaries, wages and bonus", 3936)
A("IA_PL015", "Contribution to provident and other funds (Note 28)", "0.54", "0.60", "28", r"Contribution to provident", 3936)
A("IA_PL016", "Gratuity (Note 28)", "0.49", "0.40", "28", r"^Gratuity", 3936)
A("IA_PL018", "Staff welfare expenses (Note 28)", "0.62", "0.46", "28", r"Staff welfare", 3936)
OE = [  # Note 29 other expenses
    ("IA_PL040", "Advertisement", "8.92", "10.00", r"Advertisement"),
    ("IA_PL034", "Auditor's remuneration", "0.16", "0.22", r"Auditor's remuneration"),
    ("IA_PL040", "Books, periodicals and subscriptions", "0.15", "0.27", r"Books, periodicals"),
    ("IA_PL040", "Communication expenses", "1.76", "1.05", r"Communication expenses"),
    ("IA_PL033", "Consultancy charges", "2.85", "3.17", r"Consultancy charges"),
    ("IA_PL040", "Distribution costs", "4.10", "5.84", r"Distribution costs"),
    ("IA_PL040", "Entertainment and sales promotion expenses", "3.63", "3.81", r"Entertainment"),
    ("IA_PL030", "Insurance", "0.43", "0.41", r"^ ?Insurance"),
    ("IA_PL040", "Showroom support services", "11.30", "11.61", r"Showroom support"),
    ("IA_PL040", "Other operational expenses", "4.21", "3.99", r"Other operational"),
    ("IA_PL028", "Rent, rates and taxes", "11.63", "12.14", r"Rent, rates and taxes"),
    ("IA_PL040", "Remuneration to directors", "1.68", "1.68", r"Remuneration to directors"),
    ("IA_PL040", "Selling commission", "30.06", "30.93", r"Selling commission"),
    ("IA_PL040", "Selling expenditure", "8.02", "9.71", r"Selling expenditure"),
    ("IA_PL029", "Showroom maintenance", "2.58", "3.70", r"Showroom maintenance"),
    ("IA_PL040", "Cash collection and credit card charges", "1.90", "2.35", r"Cash collection"),
    ("IA_PL036", "Net impairment losses on financial and contract assets", "0", "3.30", r"Net impairment losses"),
    ("IA_PL040", "Interest on delayed payment to MSMEs", "3.95", "3.94", r"Interest on delayed payment"),
    ("IA_PL039", "Loss on foreign exchange translation", "1.18", "0.81", r"Loss on foreign exchange"),
    ("IA_PL032", "Traveling and conveyance", "4.97", "4.27", r"Traveling & conveyance"),
]
for code, nm, cy, py, anc in OE:
    A(code, f"{nm} (Note 29)", cy, py, "29", anc, 3937)
A("IA_PL023", "Depreciation of property, plant and equipment (Note 30)", "5.02", "5.30", "30", r"Depreciation of property", 3941)
A("IA_PL024", "Amortisation of right-of-use assets (Note 30)", "9.06", "12.64", "30", r"Amortisation of right of use", 3941)
A("IA_PL019", "Interest expense on working capital and others (Note 31)", "15.51", "15.75", "31", r"Interest expense on working", 3942)
A("IA_PL020", "Interest expense on lease liabilities (Note 31)", "2.65", "4.33", "31", r"Interest expense on lease", 3942)
A("IA_PL021", "Other borrowing costs (Note 31)", "0.90", "0.88", "31", r"Other borrowing costs", 3942)
A("IA_PL041", "Exceptional item - gratuity, new labour codes (Note 42)", "0.58", "0", "42", None, 3944)
A("IA_PL042", "Current tax (Note 33)", "0", "0", "33", r"Total current tax", 3947)
A("IA_PL043", "Deferred tax (Note 33)", "7.62", "1.65", "33", r"Total deferred tax", 3948)
# --- OCI
A("IA_OC001", "Remeasurements of post-employment benefit obligations - OCI (Note 32)", "0.39", "0.13", "face", None, 3954)
L("IA_OC005", "Income tax relating to remeasurements - OCI (Note 32)", "0.10", "0.03", "face", None, 3955)

FACE_FOR_OE = 3937


def signed(led, which):
    v = led[which]
    # A(...) entries: printed positive = debit. L(...) entries: printed positive = credit, so negate.
    return v if led["side"] == +1 else -v


# ------------------------------------------------------------------ derived: retained earnings (opening) from SOCE
PAT_CY, PAT_PY = face(3951)["cy"], face(3951)["py"]          # (4.91), (42.66)
OCI_CY, OCI_PY = face(3956)["cy"], face(3956)["py"]          # (0.29), (0.10)
RE_CLOSE_CY, RE_CLOSE_PY = D("36.13"), D("41.33")             # Note 14(b) / SOCE closing balances
RE_OPEN_CY = RE_CLOSE_CY - PAT_CY - OCI_CY
RE_OPEN_PY = RE_CLOSE_PY - PAT_PY - OCI_PY
soce_open_cy = D("41.33")   # SOCE: balance 01-Apr-2025
soce_open_py = D("84.09")   # SOCE: balance 01-Apr-2024
assert RE_OPEN_CY == soce_open_cy, (RE_OPEN_CY, soce_open_cy)
assert RE_OPEN_PY == soce_open_py, (RE_OPEN_PY, soce_open_py)
L("IA_EL006", "Retained earnings - opening balance (SOCE / Note 14(b))", str(RE_OPEN_CY), str(RE_OPEN_PY), "14", r"Opening balance", None)
LEDGERS[-1]["derived"] = "closing RE less profit and OCI of the year; equals SOCE opening balance"

# ------------------------------------------------------------------ rounding to published face totals (inside the caption)
adjustments = []
by_face = {}
for led in LEDGERS:
    if led["fl"] is not None:
        by_face.setdefault(led["fl"], []).append(led)
for fl, leds in by_face.items():
    sign = FACE_SIGN[fl]
    for which in ("cy", "py"):
        want = sign * face(fl)[which]                  # expected sum of signed TB values for this caption
        got = sum(signed(l, which) for l in leds)
        led_adj = want - got
        if led_adj != 0:
            adjustments.append((fl, which, led_adj, {3856: "IA_AS065"}.get(fl, leds[0]["code"])))

adj_ledgers = {}
for fl, which, amt, code in adjustments:
    key = (fl, code)
    if key not in adj_ledgers:
        label = re.sub(r"^\(?[a-z]\)\s*|^[ivx]+\)\s*", "", face(fl)["label"])
        adj_ledgers[key] = dict(code=code, name=f"Rounding to published total - {label} (note figures do not add to face)",
                                cy=D(0), py=D(0), side=+1, note="face", anchor=None, fl=fl, derived="rounding adjustment inside caption")
    adj_ledgers[key][which] += amt
for led in adj_ledgers.values():
    LEDGERS.append(led)

# ------------------------------------------------------------------ residual rounding ledger (other expenses)
tot_cy = sum(signed(l, "cy") for l in LEDGERS)
tot_py = sum(signed(l, "py") for l in LEDGERS)
resid_cy, resid_py = -tot_cy, -tot_py
LEDGERS.append(dict(code="IA_PL040", name="Rounding difference (published rounding)", cy=resid_cy, py=resid_py, side=+1,
                    note="face", anchor=None, fl=None, derived="residual so that TB sums to zero"))

# ------------------------------------------------------------------ write MAPPED_TB.csv (+ provenance)
codes = {r["Code"] for r in csv.DictReader(open(c.MASTER, encoding="utf-8-sig"))}
rows = []
for led in LEDGERS:
    assert led["code"] in codes, led["code"]
    cy_r, py_r = CR(signed(led, "cy")), CR(signed(led, "py"))
    rows.append((led["code"], led["name"], cy_r, py_r, led))

with open(W / "MAPPED_TB.csv", "w", encoding="utf-8-sig", newline="") as f:
    w = csv.writer(f, lineterminator="\r\n")
    w.writerow(["Ref code", "Name as per Books", "Final Closing CY", "Prev Year Figure"])
    for code, name, cy_r, py_r, _ in rows:
        w.writerow([code, name, cy_r, py_r])

with open(W / "MAPPED_TB_provenance.csv", "w", encoding="utf-8-sig", newline="") as f:
    w = csv.writer(f, lineterminator="\r\n")
    w.writerow(["Ref code", "Name as per Books", "CY crore (TB sign)", "PY crore (TB sign)", "Note", "PDF page", "Printed folio", "Kind"])
    for code, name, cy_r, py_r, led in rows:
        pg = page_for(led["note"], led["anchor"]) if led["note"] != "face" else None
        if led["note"] == "face" and led["fl"]:
            fr = face(led["fl"])
            pg = {"pdf_page": fr["pdf_page"], "printed_folio": fr["printed_folio"]}
        kind = led.get("derived") or "published (note/face figure)"
        w.writerow([code, name, f"{D(cy_r)/D(10_000_000):.2f}", f"{D(py_r)/D(10_000_000):.2f}", led["note"],
                    pg["pdf_page"] if pg else "", pg["printed_folio"] if pg else "", kind])

# ------------------------------------------------------------------ extracted_figures.csv
out = []


def add(section, item, note, cy, py, unit, cy_raw, py_raw, page, folio, line, comment=""):
    out.append([section, item, note, cy, py, unit, cy_raw, py_raw, page, folio, line, comment])


def fmt(d):
    return f"{d:.2f}"


bs_sec = {}
for ln, r in BS.items():
    sec = "BS - Assets" if ln <= 3873 else ("BS - Equity" if ln <= 3878 else ("BS - Non-current liabilities" if ln <= 3886 else
          ("BS - Current liabilities" if ln <= 3897 else "BS - Totals")))
    add(sec, r["label"], r["note"], fmt(r["cy"]), fmt(r["py"]), "INR crore", r["cy_raw"], r["py_raw"], r["pdf_page"], r["printed_folio"], ln)
for ln, r in PL.items():
    sec = "P&L"
    if ln >= 3954 and ln <= 3957:
        sec = "P&L - OCI/TCI"
    if ln in (3959, 3960):
        sec = "P&L - EPS"
    unit = "INR per share" if ln in (3959, 3960) else "INR crore"
    add(sec, r["label"], r["note"], fmt(r["cy"]), fmt(r["py"]), unit, r["cy_raw"], r["py_raw"], r["pdf_page"], r["printed_folio"], ln)
for ln, r in CF.items():
    add("Cash flow", r["label"], r["note"], fmt(r["cy"]), fmt(r["py"]), "INR crore", r["cy_raw"], r["py_raw"], r["pdf_page"], r["printed_folio"], ln,
        "totals: 4005,4007,4017,4026,4027-4029" if ln in (4007,) else "")

# SOCE (equity share capital + other equity)
soce_cols = ["Share Premium", "Capital reserve", "Retained earnings", "Share warrants", "Total"]
for ln in range(4049, 4054):
    s = c.LINES[ln - 1].strip()
    m = re.match(r"^(Balance as at [^\d]*?\d.*?|Changes in equity share capital.*?)\s+(?:13\s+)?([\d.]+)\s*$", s)
    if m:
        add("SOCE - Equity share capital", re.sub(r"\s+", " ", m.group(1)).strip(), "13", "", "", "INR crore", m.group(2), "", c.page_of[ln],
            c.folio_of[c.page_of[ln]], ln, "single-column SOCE row; value in cy_raw")
for ln in list(range(4057, 4064)) + list(range(4064, 4071)):
    s = c.LINES[ln - 1].strip()
    toks = re.findall(r"\(?[\d,]+\.\d+\)?|(?<=\s)-(?=\s|$)", s)
    if len(toks) != 5:
        continue
    label = re.sub(r"\s+", " ", re.split(r"\s{2,}|\s+(?=\d+\s|\(?-?[\d,]+\.\d|-\s)", s)[0]).strip()
    label = s[: s.find(toks[0])].strip() if toks[0] in s else label
    label = re.sub(r"\s+(14|32)$", "", label)
    side = "PY" if ln <= 4063 else "CY"
    for col, tk in zip(soce_cols, toks):
        add("SOCE - Other equity", f"{label} - {col}", "", fmt(c.to_dec(tk)) if side == "CY" else "", fmt(c.to_dec(tk)) if side == "PY" else "",
            "INR crore", tk if side == "CY" else "", tk if side == "PY" else "", c.page_of[ln], c.folio_of[c.page_of[ln]], ln,
            f"SOCE row for FY {'2025-26' if side == 'CY' else '2024-25'}")

# shares, face value, EPS detail
def num_line(pattern, start=3900):
    return c.loc(pattern, start)


for item, pat, cy, py, unit, cmt in [
    ("Equity shares outstanding at end of year (number)", r"Balance as at 31st March, 2026\s+50,667,367", "50667367", "45718830", "number", "Note 13.1; PY = balance as at 01-Apr-2025 line"),
    ("Face value per equity share", r"Face value per equity share", "2.00", "2.00", "INR per share", "Note 34"),
    ("Weighted average shares for basic EPS", r"Weighted average number of equity shares for calculation", "49908139", "44995483", "number", "Note 34"),
    ("Paid-up equity share capital (exact, per Board's Report)", r"10,13,34,734", "101334734", "", "INR", "Board's Report: 5,06,67,367 x INR 2"),
    ("Authorised share capital (6,00,00,000 shares of INR 2)", r"Authorised equity share capital", "12.00", "12.00", "INR crore", "Note 13"),
    ("EPS - diluted weighted average shares", r"Diluted EPS amounts", "", "", "", "Not separately stated; face shows diluted EPS = basic EPS"),
]:
    try:
        lc = num_line(pat, 1 if "Board" in cmt else 3900)
    except LookupError:
        continue
    if unit:
        add("Share data", item, "13/34", cy, py, unit, cy, py, lc["pdf_page"], lc["printed_folio"], lc["line"], cmt)

# ledger-level note figures
for code, name, cy_r, py_r, led in rows:
    pg = page_for(led["note"], led["anchor"]) if led["note"] != "face" else None
    if led["note"] == "face" and led.get("fl"):
        fr = face(led["fl"])
        pg = {"pdf_page": fr["pdf_page"], "printed_folio": fr["printed_folio"], "line": fr["line"]}
    add("Note detail -> TB ledger", name, led["note"], fmt(D(cy_r) / D(10_000_000)), fmt(D(py_r) / D(10_000_000)), "INR crore (TB sign: debit +)",
        "", "", pg["pdf_page"] if pg else "", pg["printed_folio"] if pg else "", pg["line"] if pg else "",
        led.get("derived", f"mapped to {code}"))

with open(W / "extracted_figures.csv", "w", encoding="utf-8-sig", newline="") as f:
    w = csv.writer(f, lineterminator="\r\n")
    w.writerow(["section", "line_item", "note_no", "cy_FY2025-26", "py_FY2024-25", "unit", "cy_as_published", "py_as_published",
                "pdf_page", "printed_folio", "text_line", "comment"])
    w.writerows(out)

# ------------------------------------------------------------------ answer_key.md
def ak(label, line, unit="INR crore"):
    r = face(line)
    return (f"| {label} | {r['cy_raw']} | {r['py_raw']} | {r['label']} (text line {line}) | {r['pdf_page']} (folio {r['printed_folio']}) |")


ak_lines = [
    "# Answer key - Indian Terrain Fashions Ltd, standalone, FY 2025-26 (comparative FY 2024-25)",
    "",
    "Source: 17th Annual Report, standalone financial statements. Units: INR crore, as published (2 decimals, brackets = negative). "
    "Page refs are PDF page numbers (the `===== PAGE n =====` markers); printed folio in brackets.",
    "",
    "| Item | FY 2025-26 | FY 2024-25 | Source caption | PDF page |",
    "|---|---|---|---|---|",
    ak("Total assets", 3873), ak("Total equity", 3878), ak("Total liabilities", 3898), ak("Total equity and liabilities", 3899),
    ak("Revenue from operations", 3929), ak("Other income", 3930), ak("Total income", 3931), ak("Total expenses", 3938),
    ak("EBITDA", 3939), ak("PBT before exceptional items", 3943), ak("Exceptional items (as printed; negative = charge)", 3944),
    ak("PBT after exceptional items", 3945), ak("Current tax", 3947), ak("Deferred tax", 3948), ak("Total tax expense", 3950),
    ak("PAT (loss for the year)", 3951), ak("OCI before tax: remeasurement of post-employment obligations", 3954),
    ak("OCI tax", 3955), ak("OCI for the year, net of tax", 3956), ak("Total comprehensive income / (loss)", 3957),
    ak("EPS basic (INR)", 3959), ak("EPS diluted (INR)", 3960),
    ak("Net cash from operating activities", 4007), ak("Net cash from investing activities", 4017),
    ak("Net cash from financing activities", 4026), ak("Net increase/(decrease) in cash and cash equivalents", 4027),
    ak("Cash and cash equivalents - opening", 4028), ak("Cash and cash equivalents - closing", 4029),
    "",
    "## Presentation differences to expect in the FinStruct DIV2 output (not errors in the source)",
    "",
    "- Net impairment losses on financial and contract assets (PY 3.30) is mapped to IA_PL036 (separate Impairment losses heading in the master); "
    "in the published Note 29 it sits inside Other expenses (PY 113.20).",
    "- Garment processing costs (1.53 / 1.87) is mapped to IA_PL010 (Cost of materials consumed) because the master has no job-work line; judgement, flag for review.",
    "- Changes in inventories is a single net ledger on IA_PL012 (the master has gross opening/closing codes only; a TB that carries closing stock on the "
    "balance sheet cannot also carry both gross P&L legs and sum to zero). The app treats this heading as signed.",
    "- Customer loyalty programme (0.89 / 1.57) is shown by the company as a separate current liability line; mapped to IA_EL046 (Other current liabilities - contract liabilities).",
    "- Retained earnings in the TB is the OPENING balance (CY 41.33, PY 84.09); closing RE (36.13 / 41.33) arises after profit and OCI.",
    "- TB-derived figures tie to this key exactly for FY 2025-26. For FY 2024-25 the published current-liability lines add to 212.87 against a printed subtotal of 212.86, so the TB needs a "
    "debit of INR 1,00,000 in the ledger 'Rounding difference (published rounding)' (Other expenses): TB-derived PY total expenses, EBITDA, PBT, PAT and TCI differ from the key by 0.01 crore; PY total assets and total equity-and-liabilities tie.",
    "- Three captions needed in-caption rounding ledgers (note detail does not add to the face): PPE (+0.03 CY, +0.02 PY), ROU assets (-0.01 PY), current investments (+0.01 CY).",
    "- Deferred tax on face = 7.62 / 1.65; Note 4 shows 7.52 / 1.61 charged to profit or loss plus OCI items. Face figures are used.",
    "",
    "## Published-figure inconsistencies found while extracting (source issues, not mapping errors)",
    "",
    "- PY (31-Mar-2025) current liabilities: line items add to 212.87, subtotal printed 212.86 (0.01 rounding).",
    "- Note 2 PPE: class columns do not add to the Total column (CY gross 60.51 vs 60.53; carrying 14.19 vs 14.22; PY gross 58.87 vs 58.89; carrying 17.57 vs 17.59).",
    "- Note 2A ROU PY: Building 24.41 + Fixtures 0.83 = 25.24 vs total 25.23.",
    "- Note 6 CY: mutual-fund lines add to 8.12 vs 8.13.",
    "- Note 4 vs face: DTA movement 18.60 -> 10.98 = 7.62 equals the face deferred-tax charge, yet the face also shows OCI tax credit 0.10; Note 4 splits 7.52 (P&L) and 0.10 (OCI).",
]
(W / "answer_key.md").write_text("\n".join(ak_lines) + "\n", encoding="utf-8")

# ------------------------------------------------------------------ summary to stdout
print(f"ledgers: {len(rows)}")
print("rounding adjustments inside captions (crore):")
for fl, which, amt, code in adjustments:
    print(f"  face line {fl} ({face(fl)['label']}) {which}: {amt}")
print(f"residual rounding ledger: CY {resid_cy} crore = {CR(resid_cy)} INR ; PY {resid_py} crore = {CR(resid_py)} INR")
