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
    ("Equity share capital", "CO_EL001", "IA_EL001", -1000, -1000), ("Retained earnings", "CO_EL007", "IA_EL006", -800, -800),
    ("Sales to Sterling", "CO_PL001", "IA_PL001", -500, 0), ("Sales", "CO_PL001", "IA_PL001", -1000, 0), ("Purchases", "CO_PL014", "IA_PL011", 1110, 0),
    ("Change in stock", "CO_PL020", "IA_PL013", -20, 0), ("Current tax", "CO_PL058", "IA_PL042", 110, 0), ("Stock-in-trade", "CO_AS031", "IA_AS038", 100, 80),
    ("Due from Sterling", "CO_AS034", "IA_AS042", 120, 0), ("Bank", "CO_AS036", "IA_AS047", 280, 120), ("Shares in Sterling", "CO_AS016", "IA_AS021", 900, 900),
    ("Shares in Falcon", "CO_AS016", "IA_AS021", 400, 400), ("Shares in Arcadia", "CO_AS017", "IA_AS021", 300, 300)]
STERLING = [
    ("Equity share capital", "CO_EL001", "IA_EL001", -600, -600), ("Retained earnings", "CO_EL007", "IA_EL006", -400, -400), ("Sales", "CO_PL001", "IA_PL001", -1200, 0),
    ("Purchases from Udaan", "CO_PL014", "IA_PL011", 500, 0), ("Purchases", "CO_PL014", "IA_PL011", 480, 0), ("Change in stock", "CO_PL020", "IA_PL013", -100, 0),
    ("Depreciation", "CO_PL033", "IA_PL023", 50, 0), ("Current tax", "CO_PL058", "IA_PL042", 70, 0), ("Plant", "CO_AS004", "IA_AS003", 500, 500),
    ("Accumulated depreciation", "CO_AS046", "IA_AS008", -50, 0), ("Stock-in-trade", "CO_AS031", "IA_AS038", 250, 150), ("Debtors", "CO_AS034", "IA_AS042", 200, 0),
    ("Bank", "CO_AS036", "IA_AS047", 415, 350), ("Due to Udaan", "CO_EL026", "IA_EL038", -115, 0)]
# In lakh of dollars.
FALCON = [
    ("Equity share capital", "CO_EL001", "IA_EL001", -4, -4), ("Retained earnings", "CO_EL007", "IA_EL006", -1, -1), ("Sales", "CO_PL001", "IA_PL001", -8, 0),
    ("Office costs", "CO_PL049", "IA_PL031", 7, 0), ("Debtors", "CO_AS034", "IA_AS042", 2.5, 2), ("Bank", "CO_AS036", "IA_AS047", 3.5, 3)]

here = Path(__file__).parent
for name, rows in (("udaan", UDAAN), ("sterling", STERLING), ("falcon", FALCON)):
    for y in (3, 4):
        assert abs(sum(r[y] for r in rows)) < 1e-9, (name, y)
    for d, code in ((1, 1), (2, 2)):
        book = Workbook()
        ws = book.active
        ws.title = "Mapped_TB"
        ws.append(HEAD)
        for r in rows:
            v = [round(x * LAKH, 2) for x in r[3:]]
            ws.append([r[code], None, None, None, None, None, r[0], None, None, None, v[0], None, None, v[0], v[1], None])
        ws.column_dimensions["G"].width = 34
        book.save(here / f"{name}_{d}.xlsx")
