"""The trial balances of the worked example on consolidation, as Excel files in the office's own layout.
   python3 tests/files/v41/group.py
Three entities in each division: the parent and a subsidiary in rupees, a subsidiary abroad in US dollars. The associate
gives its result only, so it has no file. Every name is invented."""
from pathlib import Path
from openpyxl import Workbook

HEAD = ["REF CODE", "BS / PL", "Sch III GROUP", "SUB-GROUP", "HEADING", "Sub-Heading (MAPPING)", "Name as per Books (TB)", "Opening Balance", "Debit Transactions",
        "Credit Transactions", "Closing Bal (Book)", "Adj Debit", "Adj Credit", "FINAL CLOSING (CY)", "Prev Year Figure", "CFS classification"]
LAKH = 100_000
# Ledger, head in Division I, head in Division II, this year and last year. Debits are positive.
UDAAN = [
    ("Equity share capital", "CO_EL001", "IA_EL001", -1000, -1000), ("Retained earnings", "CO_EL007", "IA_EL006", -550, -445),
    ("Gratuity payable", "CO_EL018", "IA_EL027", -41, -36.5), ("Gratuity payable within a year", "CO_EL116", "IA_EL048", -4, -3.5), ("Creditors, micro and small enterprises", "CO_EL025", "IA_EL037", -30, -25),
    ("Creditors, others", "CO_EL026", "IA_EL038", -140, -125), ("Salaries payable", "CO_EL029", "IA_EL042", -20, -25), ("GST and TDS payable", "CO_EL028", "IA_EL045", -15, -35),
    ("Sales to Sterling", "CO_PL001", "IA_PL001", -500, 0), ("Sales", "CO_PL001", "IA_PL001", -1000, -1200), ("Purchases", "CO_PL014", "IA_PL011", 800, 790),
    ("Opening stock-in-trade", "CO_PL017", "IA_PL012", 80, 70), ("Closing stock-in-trade", "CO_PL020", "IA_PL013", -100, -80), ("Salaries", "CO_PL021", "IA_PL014", 130, 110), ("Provident fund", "CO_PL023", "IA_PL015", 12, 10),
    ("Gratuity", "CO_PL024", "IA_PL016", 5, 5), ("Power", "CO_PL035", "IA_PL027", 48, 44), ("Rent", "CO_PL039", "IA_PL028", 36, 34), ("Insurance", "CO_PL041", "IA_PL030", 8, 7),
    ("Legal and professional fees", "CO_PL045", "IA_PL033", 14, 12), ("Audit fee", "CO_PL046", "IA_PL034", 5, 4), ("Freight outward", "CO_PL049", "IA_PL040", 52, 49),
    ("Current tax", "CO_PL058", "IA_PL042", 110, 40), ("Stock-in-trade", "CO_AS031", "IA_AS038", 100, 80), ("Due from Sterling", "CO_AS034", "IA_AS042", 120, 0),
    ("Bank", "CO_AS036", "IA_AS047", 280, 120), ("Shares in Sterling", "CO_AS016", "IA_AS021", 900, 900), ("Shares in Falcon", "CO_AS016", "IA_AS021", 400, 400),
    ("Shares in Arcadia", "CO_AS017", "IA_AS021", 300, 300)]
STERLING = [
    ("Equity share capital", "CO_EL001", "IA_EL001", -600, -600), ("Retained earnings", "CO_EL007", "IA_EL006", -400, -338), ("Sales", "CO_PL001", "IA_PL001", -1200, -900),
    ("Purchases from Udaan", "CO_PL014", "IA_PL011", 500, 0), ("Purchases", "CO_PL014", "IA_PL011", 290, 610), ("Opening stock-in-trade", "CO_PL017", "IA_PL012", 150, 140), ("Closing stock-in-trade", "CO_PL020", "IA_PL013", -250, -150),
    ("Salaries", "CO_PL021", "IA_PL014", 110, 95), ("Provident fund", "CO_PL023", "IA_PL015", 10, 8), ("Power", "CO_PL035", "IA_PL027", 45, 40), ("Rent", "CO_PL039", "IA_PL028", 15, 14),
    ("Audit fee", "CO_PL046", "IA_PL034", 3, 3), ("Freight outward", "CO_PL049", "IA_PL040", 7, 6),
    ("Depreciation", "CO_PL033", "IA_PL023", 50, 50), ("Current tax", "CO_PL058", "IA_PL042", 70, 22), ("Plant", "CO_AS004", "IA_AS003", 500, 500),
    ("Accumulated depreciation", "CO_AS046", "IA_AS008", -50, 0), ("Stock-in-trade", "CO_AS031", "IA_AS038", 250, 150), ("Debtors", "CO_AS034", "IA_AS042", 200, 0),
    ("Bank", "CO_AS036", "IA_AS047", 415, 350), ("Due to Udaan", "CO_EL026", "IA_EL038", -115, 0)]
# In lakh of dollars.
FALCON = [
    ("Equity share capital", "CO_EL001", "IA_EL001", -4, -4), ("Retained earnings", "CO_EL007", "IA_EL006", -1, -0.7), ("Sales", "CO_PL001", "IA_PL001", -8, -6.5),
    ("Purchases", "CO_PL014", "IA_PL011", 4.6, 4), ("Salaries", "CO_PL021", "IA_PL014", 1.5, 1.3), ("Rent", "CO_PL039", "IA_PL028", 0.5, 0.5),
    ("Legal and professional fees", "CO_PL045", "IA_PL033", 0.4, 0.4), ("Debtors", "CO_AS034", "IA_AS042", 2.5, 2), ("Bank", "CO_AS036", "IA_AS047", 3.5, 3)]

# The parent recognises deferred tax on its gratuity, at 25.168%: 36, 40 and 45 lakh at the three year ends.
RATE = 0.25168
DEFERRED = [("Deferred tax asset", "CO_AS021", "IA_AS030", 45 * RATE, 40 * RATE), ("Deferred tax", "CO_PL059", "IA_PL043", -5 * RATE, -4 * RATE), ("Retained earnings", "CO_EL007", "IA_EL006", -550 - 40 * RATE, -445 - 36 * RATE)]
here = Path(__file__).parent
for name, rows in (("udaan", UDAAN), ("sterling", STERLING), ("falcon", FALCON)):
    for y in (3, 4):
        assert abs(sum(r[y] for r in rows)) < 1e-9, (name, y)
    for d, code in ((1, 1), (2, 2)):
        book = Workbook()
        ws = book.active
        ws.title = "Mapped_TB"
        ws.append(HEAD)
        new = DEFERRED if name == "udaan" else []
        for r in [r for r in rows if r[0] not in [n[0] for n in new]] + new:
            v = [round(x * LAKH, 2) for x in r[3:]]
            ws.append([r[code], None, None, None, None, None, r[0], None, None, None, v[0], None, None, v[0], v[1], None])
        ws.column_dimensions["G"].width = 34
        book.save(here / f"{name}_{d}.xlsx")
