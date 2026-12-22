"""Linked Excel financial statements in the office's Google Apps Script FS template format (FS_Tool_GApps).

Every figure on the statements and notes is a live formula: Mapped_TB (the 15-column working trial balance of
Engine_WTB.gs) feeds the notes by SUMIFS on the REF CODE, the notes feed the face statements, and the headers read
Company_Info. An auditor can change a TB amount, a ref code, an adjustment or the units and watch it flow through.

Formats plug in through FORMATS below (DIV1 and DIV2 today). The note set and its numbering follow
statements.generate: a note is shown when its heading is not nil in either year, numbered from 3 in master order,
with EPS taking the next number.
"""
import datetime as _dt
import os
import re
from copy import copy
from decimal import ROUND_HALF_UP, Decimal

from openpyxl import Workbook
from openpyxl.formatting.rule import FormulaRule
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
from openpyxl.workbook.defined_name import DefinedName
from openpyxl.worksheet.datavalidation import DataValidation

from . import applicability, db, masters_loader, statements
from .harness import tool
from .intake import _eng_or_403

ZERO = Decimal(0)
UNITS = {"rupees": ("Rupees", 1), "thousand": ("Thousands", 1000), "lakh": ("Lakhs", 100000), "crore": ("Crores", 10000000)}
UNIT_ALIASES = {"thousands": "thousand", "lakhs": "lakh", "crores": "crore", "rupee": "rupees"}

# per-format presentation; a new master plugs in here
FORMATS = {
    "DIV1": {"assets_first": False, "eq_group": "Shareholders' funds", "eq_head": "Reserves and surplus",
             "retained": ("surplus in the statement of profit",), "oci": False, "soce": False},
    "DIV2": {"assets_first": True, "eq_group": "Equity", "eq_head": "Other equity",
             "retained": ("retained earnings",), "oci": True, "soce": True},
}

NAVY, LAVENDER, GREY, BAND, YELLOW = "1A237E", "E8EAF6", "F5F5F5", "E3F2FD", "FFF59D"
AMT = '#,##0.00;(#,##0.00);"-"'
TB_FMT = "#,##0.00"
WHITE_BOLD = Font(bold=True, color="FFFFFF")
BOLD = Font(bold=True)
THIN, DOUBLE = Side(style="thin"), Side(style="double")
RED_FILL, GREEN_FILL = PatternFill("solid", fgColor="FFCDD2"), PatternFill("solid", fgColor="C8E6C9")

INPUT_BLUE, INK = "0000FF", "000000"
STYLE_PRESETS = {
    # fills: coloured bands and shading; font/size None keeps the template's Calibri 11
    "big4": {"fills": False, "font": "Arial", "font_size": 9, "borders": "thin", "gridlines": False},
    "classic_gas": {"fills": True, "font": None, "font_size": None, "borders": "thin", "gridlines": False},
    "minimal": {"fills": False, "font": "Calibri", "font_size": 10, "borders": "hairline", "gridlines": False},
}
STYLE_BORDERS = ("none", "thin", "hairline", "box")
WORKING_SHEETS = ("Mapped_TB", "SchIII_Master", "Adjustments")


def resolve_style(style="big4", overrides=None):
    """`style` is a preset name or a dict {"preset": name, font, font_size, gridlines, borders}; `overrides` (same keys)
    wins over the preset. Returns the full settings dict, or raises ValueError for anything unknown."""
    given = dict(style) if isinstance(style, dict) else {"preset": style}
    given.update({k: v for k, v in (overrides or {}).items() if v is not None})
    name = given.pop("preset", None) or "big4"
    if name not in STYLE_PRESETS:
        raise ValueError(f"Style preset must be one of {', '.join(STYLE_PRESETS)}")
    unknown = set(given) - {"font", "font_size", "gridlines", "borders"}
    if unknown:
        raise ValueError(f"Unknown style option(s): {', '.join(sorted(unknown))}")
    out = {"preset": name, **STYLE_PRESETS[name]}
    for k, v in given.items():
        if v not in (None, ""):
            out[k] = v
    if out["borders"] not in STYLE_BORDERS:
        raise ValueError(f"Borders must be one of {', '.join(STYLE_BORDERS)}")
    out["gridlines"] = bool(out["gridlines"])
    if out["font_size"] is not None:
        try:
            out["font_size"] = float(out["font_size"])
        except (TypeError, ValueError):
            raise ValueError("Font size must be a number") from None
        if not 6 <= out["font_size"] <= 16:
            raise ValueError("Font size must be between 6 and 16")
    return out


def _rgb(color):
    return (getattr(color, "rgb", None) or "")[-6:] if isinstance(getattr(color, "rgb", None), str) else ""


def _apply_style(wb, st):
    """Restyle every sheet after the build: the builders paint the classic look, this strips the fills / rewrites
    fonts and rules to the chosen preset and overrides. Formulas and values are never touched."""
    hair = Side(style="hair")
    for ws in wb.worksheets:
        ws.sheet_view.showGridLines = st["gridlines"]
        if not st["fills"]:
            ws.sheet_properties.tabColor = None
        statement = ws.title not in WORKING_SHEETS
        if st["fills"] and not st["font"] and not st["font_size"] and st["borders"] == "thin":
            continue
        for row in ws.iter_rows():
            for c in row:
                fill = _rgb(c.fill.fgColor) if c.fill.fill_type == "solid" else ""
                font, border = copy(c.font), c.border
                top, bottom, left, right = border.top, border.bottom, border.left, border.right
                if not st["fills"] and fill:
                    c.fill = PatternFill()
                    if fill == YELLOW:
                        font.color = INPUT_BLUE
                    elif fill in (NAVY, LAVENDER, "880E4F", "E65100"):
                        if fill in (NAVY, "880E4F", "E65100"):
                            font.color = INK
                            font.b = True
                        if (bottom is None or bottom.style in (None, "double")) and c.value is not None:
                            bottom = Side(style="thin")
                    elif _rgb(font.color) == "FFFFFF":
                        font.color = INK
                if not st["fills"]:
                    if _rgb(font.color) in (NAVY, "FFFFFF"):
                        font.color = INK
                    elif _rgb(font.color) == "555555":
                        font.color = "595959"
                    if top and top.style == "thin" and bottom and bottom.style == "thin":
                        bottom = None                      # subtotal: one rule above
                    if bottom and bottom.style == "double" and not top and not fill and c.value is not None:
                        top = Side(style="thin")           # grand total: rule above, double rule below
                if st["font"] or st["font_size"]:
                    if c.value is not None:
                        orig = font.sz or 11
                        if st["font"]:
                            font.name, font.scheme = st["font"], None      # a theme scheme would override the name
                        if st["font_size"]:
                            font.sz = st["font_size"] + (orig - 11 if orig != 11 else 0)
                mode = st["borders"]
                if mode == "none":
                    top = bottom = left = right = None
                elif mode == "hairline":
                    top, bottom, left, right = (hair if x is not None and x.style else None for x in (top, bottom, left, right))
                elif mode == "box" and statement and c.column > 2 and c.value is not None and c.row > 6                         and isinstance(c.value, str) and c.value.startswith("="):
                    top = bottom = left = right = Side(style="thin")
                c.font = font
                c.border = Border(top=top, bottom=bottom, left=left, right=right)


TB_HEADERS = ["REF CODE", "BS / PL", "Sch III GROUP", "SUB-GROUP", "HEADING", "Sub-Heading (MAPPING)",
              "Name as per Books (TB)", "Opening Balance", "Debit Transactions", "Credit Transactions",
              "Closing Bal (Book)", "Adj Debit", "Adj Credit", "FINAL CLOSING (CY)", "Prev Year Figure"]
TB_WIDTHS = [80, 50, 160, 130, 180, 280, 260, 110, 110, 110, 110, 80, 80, 110, 110]
MASTER_HEADERS = ["UNIQUE_CODE", "GROUP", "HEADING", "SUB_HEADING", "BS_PL_TAG", "FULL_LOOKUP_NAME", "SIDE",
                  "NORMAL_BALANCE", "NOTE", "CF_CLASS", "ORDER"]
ADJ_HEADERS = ["Entry ID", "Ledger Name", "Dr/Cr", "Debit Amount", "Credit Amount", "Narration", "Date"]
ADJ_ROWS = 500


def _fill(c):
    return PatternFill("solid", fgColor=c)


def _px(w):
    return round(w / 7, 1)


def _units(units):
    u = UNIT_ALIASES.get((units or "crore").lower(), (units or "crore").lower())
    if u not in UNITS:
        raise ValueError(f"Units must be one of {', '.join(UNITS)}")
    return u


def coef(ln):
    """+1 when the line's heading is debit-natured (assets, expenses, tax), -1 when credit-natured: the note shows
    coef x signed TB balance, so a normal balance is positive and an adverse one stays visible as a negative."""
    if ln["statement"] == "BS":
        return 1 if ln["side"] == "ASSETS" else -1
    g = (ln["group"] or "").lower()
    if ln["statement"] == "OCI" or g == "income" or g.startswith("discontinu"):
        return -1
    return 1


def _sumifs(codes, col):
    return "+".join(f'SUMIFS({col},TB_CODE,"{c}")' for c in codes) or "0"


def _signed(codes, col, sign):
    s = _sumifs(codes, col)
    if len(codes) > 1:
        s = f"({s})"
    return f"={'-' if sign < 0 else ''}{s}/Divisor"


def _catch_all(sub):
    s = (sub or "").lower()
    return "miscellaneous" in s or "specify" in s or s.startswith("others")


def _ledger_label(name):
    return re.sub(r"\s*\((?:Note|Notes)\s[^)]*\)\s*$", "", name or "").strip()


def _crit(name):
    """SUMIFS criterion matching a ledger name exactly: wildcards escaped, an '=' prefix so a name that starts
    with < > = is not read as an operator."""
    v = (name or "").replace("~", "~~").replace("*", "~*").replace("?", "~?").replace('"', '""')
    return f'"={v}"'


def _sheet_name(n, title):
    return f"Note_{n}_" + re.sub(r"[^A-Za-z0-9]+", "_", title).strip("_")[:22]


def _print_setup(ws):
    ws.page_setup.orientation = "portrait"
    ws.page_setup.paperSize = ws.PAPERSIZE_A4
    ws.sheet_properties.pageSetUpPr.fitToPage = True
    ws.page_setup.fitToWidth = 1
    ws.page_setup.fitToHeight = 0
    ws.print_options.gridLines = False
    ws.sheet_view.showGridLines = False


def _check_format(ws, cell, quiet=False, tol=False):
    """Red when the check is out; green when it is in, unless `quiet` (the no-fill output styles). `tol` adds the
    Company_Info rounding tolerance to the threshold."""
    limit = "0.005+N(CHECK_TOL)" if tol else "0.005"
    ws.conditional_formatting.add(cell, FormulaRule(formula=[f"ABS(N({cell}))>{limit}"], fill=RED_FILL, font=Font(bold=True, color="B71C1C")))
    if not quiet:
        ws.conditional_formatting.add(cell, FormulaRule(formula=[f"ABS(N({cell}))<={limit}"], fill=GREEN_FILL))


# ------------------------------------------------------------------------------------------------- data
def _fy_ends(fy):
    y = int(fy[:4]) + 1
    return f"31st March, {y}", f"31st March, {y - 1}"


def _load(eng_id, e):
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    if fmt not in FORMATS:
        raise ValueError(f"The linked workbook supports {', '.join(FORMATS)} engagements; this one is {fmt}")
    lines = [ln for ln in masters_loader.master_lines(fmt) if ln.get("statement") not in ("RP", "SOCE")]
    by_code = {ln["code"]: ln for ln in lines}
    tb = db.q("SELECT t.*, m.code, m.status FROM tb_line t LEFT JOIN mapping m ON m.tb_line_id=t.id "
              "WHERE t.eng_id=? ORDER BY t.id", (eng_id,))
    adj = db.q("SELECT a.entry_no, a.debit, a.credit, a.narration, a.created, a.tb_line_id, t.ledger_name FROM tb_adjustment a "
               "JOIN tb_line t ON t.id=a.tb_line_id WHERE a.eng_id=? ORDER BY a.entry_no, a.id", (eng_id,))
    posted = {}
    for a in adj:
        p = posted.setdefault(a["tb_line_id"], [ZERO, ZERO])
        p[0] += Decimal(str(a["debit"] or 0))
        p[1] += Decimal(str(a["credit"] or 0))
    rows, cy, py = [], {}, {}
    for t in tb:
        code = t["code"] if (t["status"] == "confirmed" and t["code"] in by_code) else None
        fin = Decimal(repr(float(t["final_closing"] or 0)))
        dr, cr = posted.get(t["id"], (ZERO, ZERO))
        pyv = None if t.get("py_final") is None else Decimal(repr(float(t["py_final"])))
        moves = [t.get(k) or 0 for k in ("opening", "debit", "credit")]
        rows.append({"code": code, "name": t["ledger_name"], "book": fin - dr + cr, "py": pyv,
                     "moves": moves if any(moves) else None})
        if code:
            cy[code] = cy.get(code, ZERO) + fin
            py[code] = py.get(code, ZERO) + (pyv or ZERO)
    return {"e": e, "fmt": fmt, "spec": FORMATS[fmt], "lines": lines, "by_code": by_code, "rows": rows, "adj": adj,
            "cy": cy, "py": py, "has_py": any(r["py"] is not None for r in rows)}


def _headings(d):
    """Ordered headings per statement with their master lines and CY/PY amounts (coef applied)."""
    heads = {}
    for ln in sorted(d["lines"], key=lambda x: x["order"]):
        k = (ln["statement"], ln["side"], ln["group"], ln["heading"])
        h = heads.setdefault(k, {"statement": ln["statement"], "side": ln["side"], "group": ln["group"], "heading": ln["heading"],
                                 "current": ln.get("current"), "note": ln.get("note"), "order": ln["order"], "lines": [],
                                 "cy": ZERO, "py": ZERO})
        h["lines"].append(ln)
        h["cy"] += d["cy"].get(ln["code"], ZERO) * coef(ln)
        h["py"] += d["py"].get(ln["code"], ZERO) * coef(ln)
    return list(heads.values())


def _q(x, div):
    return (x / div).quantize(Decimal("0.01"), rounding=ROUND_HALF_UP)


# ------------------------------------------------------------------------------------------------- builder
class _Book:
    def __init__(self, d, units, st):
        self.d, self.spec, self.st = d, d["spec"], st
        self.note_rows = {}
        self.units = units
        self.div = Decimal(UNITS[units][1])
        self.wb = Workbook()
        self.pending = []          # (ws, cell, key, col) filled once the P&L cells exist
        self.names = {}

    def name(self, n, ref):
        self.wb.defined_names[n] = DefinedName(n, attr_text=ref)
        self.names[n] = ref

    # ---------- Company_Info
    def company_info(self, facts, client_name, overrides=None):
        ws = self.wb.active
        ws.title = "Company_Info"
        ws.sheet_properties.tabColor = NAVY
        f = {k: v["value"] for k, v in facts.items()}
        cy_end, py_end = _fy_ends(self.d["e"]["fy"])
        dirs = [x.strip() for x in str(f.get("directors_names") or "").splitlines() if x.strip()]

        def din(s):
            m = re.search(r"DIN[:\s.]*([0-9]{8})", s or "")
            return m.group(1) if m else ""

        def bare(s):
            return re.sub(r"\s*[\(,-]?\s*DIN[:\s.]*[0-9]{8}\)?", "", s or "").strip()

        def person(i):     # "Name - Designation (DIN 12345678)" -> name, designation, DIN
            if len(dirs) <= i:
                return "", "", ""
            name, _, desig = bare(dirs[i]).partition(" - ")
            return name.strip(), desig.strip() or "Director", din(dirs[i])
        d1, d2 = person(0), person(1)
        sign_date = f.get("report_date", "") or f.get("board_approval_date", "")
        try:
            sign_date = _dt.date.fromisoformat(sign_date) if sign_date else None
        except ValueError:
            pass
        rows = [
            ("Company", None, None),
            ("CO_NAME", "Company name", client_name),
            ("CO_CIN", "CIN", f.get("cin", "")),
            ("CO_OFFICE", "Registered office", f.get("registered_office", "")),
            ("FY_END", "Financial year end (current year)", cy_end),
            ("PY_END", "Financial year end (previous year)", py_end),
            ("UNITS_TEXT", "Units of presentation (Rupees / Thousands / Lakhs / Crores)", UNITS[self.units][0]),
            ("Divisor", "Divisor (follows the units)", None),
            ("CHECK_TOL", "Rounding tolerance for the check cells (in the units above; blank = exact)", None),
            ("Auditor", None, None),
            ("AUD_FIRM", "Auditor's firm", f.get("firm_name", "")),
            ("AUD_FRN", "Firm registration number", f.get("firm_frn", "")),
            ("AUD_PARTNER", "Signing partner", f.get("partner_name", "")),
            ("AUD_MNO", "Membership number", f.get("membership_no", "")),
            ("AUD_UDIN", "UDIN", f.get("udin", "")),
            ("SIGN_PLACE", "Place of signature", f.get("place", "") or f.get("board_place", "")),
            ("SIGN_DATE", "Date of signature", sign_date),
            ("Board of Directors", None, None),
            ("DIR1_NAME", "Director 1 - name", d1[0]),
            ("DIR1_DESIG", "Director 1 - designation", d1[1]),
            ("DIR1_DIN", "Director 1 - DIN", d1[2]),
            ("DIR2_NAME", "Director 2 - name", d2[0]),
            ("DIR2_DESIG", "Director 2 - designation", d2[1]),
            ("DIR2_DIN", "Director 2 - DIN", d2[2]),
            ("CFO_NAME", "Chief Financial Officer", ""),
            ("CS_NAME", "Company Secretary", ""),
            ("CS_MNO", "Company Secretary - membership number", ""),
            ("Earnings per share", None, None),
            ("EPS_SH_CY", "Weighted average equity shares - basic (current year)", f.get("eps_weighted_shares_basic")),
            ("EPS_SH_PY", "Weighted average equity shares - basic (previous year)", f.get("eps_weighted_shares_basic_py")),
            ("EPS_DIL_CY", "Dilutive potential equity shares (current year)", f.get("eps_dilutive_potential_shares") or 0),
            ("EPS_DIL_PY", "Dilutive potential equity shares (previous year)", f.get("eps_dilutive_potential_shares_py") or 0),
            ("FACE_VALUE", "Face value per equity share (Rs)", f.get("eps_face_value")),
        ]
        ov = overrides or {}
        rows = [(k, lab, ov.get(k, v)) for k, lab, v in rows]
        ws["A1"], ws["A2"] = "COMPANY INFORMATION", "Yellow cells are inputs: every statement header, signature and EPS reads them."
        ws["A1"].font = Font(bold=True, size=14, color=NAVY)
        ws["A2"].font = Font(italic=True, color="555555")
        r = 4
        for key, label, val in rows:
            if label is None:
                ws.cell(row=r, column=1, value=key).font = WHITE_BOLD
                for c in (1, 2):
                    ws.cell(row=r, column=c).fill = _fill(NAVY)
                r += 1
                continue
            ws.cell(row=r, column=1, value=label)
            c = ws.cell(row=r, column=2)
            if key == "Divisor":
                u = f"$B${self._units_row}"
                c.value = f'=IF({u}="Crores",10000000,IF({u}="Lakhs",100000,IF({u}="Thousands",1000,1)))'
                c.number_format = "#,##0"
                c.font = BOLD
            else:
                c.value = val if val not in (None, "") else None
                c.fill = _fill(YELLOW)
                if key == "SIGN_DATE":
                    c.number_format = "d mmmm yyyy"
                if key == "CHECK_TOL":
                    c.number_format = "0.00"
                if key.startswith("EPS_") or key == "FACE_VALUE":
                    c.number_format = "#,##0.00" if key == "FACE_VALUE" else "#,##0"
            if key == "UNITS_TEXT":
                self._units_row = r
                dv = DataValidation(type="list", formula1='"Rupees,Thousands,Lakhs,Crores"', allow_blank=False)
                ws.add_data_validation(dv)
                dv.add(c)
            ws.cell(row=r, column=3, value=key).font = Font(color="9E9E9E", size=8)
            self.name(key, f"Company_Info!$B${r}")
            r += 1
        ws.column_dimensions["A"].width = 58
        ws.column_dimensions["B"].width = 70
        ws.column_dimensions["C"].width = 14
        _print_setup(ws)

    # ---------- SchIII_Master
    def master(self):
        self.mlast = write_master_sheet(self.wb.create_sheet("SchIII_Master"), self.d["lines"])
        self.name("SchIII_Lookup", f"SchIII_Master!$F$2:$F${self.mlast}")

    # ---------- Mapped_TB and Adjustments
    def mapped_tb(self):
        ws = self.wb.create_sheet("Mapped_TB")
        self.tlast = write_tb_sheet(ws, self.d["rows"], self.mlast, quiet=not self.st["fills"])
        self.name("TB_CODE", f"Mapped_TB!$A$2:$A${self.tlast}")
        self.name("TB_CY", f"Mapped_TB!$N$2:$N${self.tlast}")
        self.name("TB_PY", f"Mapped_TB!$O$2:$O${self.tlast}")
        self.name("TB_NAME", f"Mapped_TB!$G$2:$G${self.tlast}")
        return ws

    def adjustments(self):
        write_adj_sheet(self.wb.create_sheet("Adjustments"), self.d["adj"], quiet=not self.st["fills"])

    # ---------- PY_Inputs: comparative-year figures the TB cannot carry, taken from last year's audited statements
    def py_inputs_sheet(self):
        ws = self.wb.create_sheet("PY_Inputs")
        ws.sheet_properties.tabColor = "F9A825"
        ws["A1"] = "PREVIOUS-YEAR INPUTS (from last year's audited financial statements)"
        ws["A1"].font = Font(bold=True, size=13, color=NAVY)
        ws["A2"] = ("Amounts in rupees, signed as they are presented (inflow / balance positive). The trial balance holds only the "
                    "two year-end balances, so the comparative cash flow and the opening equity of the comparative year come from here.")
        ws["A2"].font = Font(italic=True, color="555555")
        for i, h in enumerate(("Section", "Line", "Amount (₹)", "Source (document, page)"), 1):
            c = ws.cell(row=4, column=i, value=h)
            c.font, c.fill = WHITE_BOLD, _fill(NAVY)
        for col, w in zip("ABCD", (30, 80, 20, 60)):
            ws.column_dimensions[col].width = w
        ws.freeze_panes = "A5"
        self.pyws, self.py_row = ws, 5

    def _input_for(self, key):
        """Exact key first, else the longest supplied key that is a prefix of this row's key (each supplied input is used once)."""
        pick = key if key in self.inputs else max((k for k in self.inputs if key.startswith(k) and k not in self.used_inputs),
                                                  key=len, default=None)
        if pick is None:
            return None, None
        self.used_inputs.add(pick)
        return self.inputs[pick]

    def py_input(self, section, label, default, key):
        """One yellow input row; returns its absolute reference. `default` (a formula or None) applies when no
        value was supplied for `key`."""
        ws, r = self.pyws, self.py_row
        val, src = self._input_for(key)
        ws.cell(row=r, column=1, value=section)
        ws.cell(row=r, column=2, value=label)
        c = ws.cell(row=r, column=3, value=val if val is not None else default)
        c.fill, c.number_format = _fill(YELLOW), "#,##0.00;(#,##0.00)"
        ws.cell(row=r, column=4, value=src or ("default: no movement in the comparative year - replace from last year's audited SOCE"
                                               if default else "enter from last year's audited statements"))
        self.py_row += 1
        return f"PY_Inputs!$C${r}"

    # ---------- Note 1 and 2: corporate information and accounting policies (GAS Engine_Notes layout)
    POLICY_TITLES = (("basis_of_measurement", "2.2 Basis of measurement"), ("revenue_recognition", "2.3 Revenue recognition"),
                     ("property_plant_equipment", "2.4 Property, plant and equipment"), ("depreciation", "2.5 Depreciation"),
                     ("inventories", "2.6 Inventories"), ("income_tax", "2.7 Income tax"),
                     ("employee_benefits", "2.8 Employee benefits"), ("foreign_currency", "2.9 Foreign currency"))

    def note_1_2(self, policies):
        ws = self.wb.create_sheet("Note_1_2_Accounting_Policies")
        ws.sheet_properties.tabColor = "37474F"
        ws["A1"] = "Note 1: Corporate information and Note 2: Significant accounting policies"
        ws["A1"].font, ws["A1"].fill = Font(bold=True, size=12, color="FFFFFF"), _fill(NAVY)
        div2 = self.spec["oci"]
        basis = ("These financial statements have been prepared in accordance with the Indian Accounting Standards (Ind AS) notified under "
                 "Section 133 of the Companies Act, 2013 read with the Companies (Indian Accounting Standards) Rules, 2015, as amended, and "
                 "are presented in the format of Division II of Schedule III to the Act." if div2 else
                 "These financial statements have been prepared in accordance with the Accounting Standards notified under Section 133 of the "
                 "Companies Act, 2013 read with Rule 7 of the Companies (Accounts) Rules, 2014, and are presented in the format of "
                 "Division I of Schedule III to the Act.")
        rows = [("NOTE 1: CORPORATE INFORMATION", None, "head"),
                (None, '=CO_NAME&" (the Company)"&IF(CO_CIN="","",", CIN "&CO_CIN)&IF(CO_OFFICE="","",", has its registered office at "&CO_OFFICE)'
                       '&". These financial statements are for the year ended "&FY_END&"."', "text"),
                ("NOTE 2: SIGNIFICANT ACCOUNTING POLICIES", None, "head"),
                ("2.1 Basis of preparation", basis, "text")]
        given = policies or {}
        for key, title in self.POLICY_TITLES:
            txt = given.get(key)
            rows.append((title if txt else f"{title}  [UNVERIFIED - not entered; to be completed from the entity's accounting policies]",
                         txt, "input"))
        r = 2
        for title, body, kind in rows:
            if title:
                c = ws.cell(row=r, column=1, value=title)
                c.font = BOLD
                if kind == "head":
                    c.fill = _fill(LAVENDER)
                r += 1
            if kind != "head":
                c = ws.cell(row=r, column=1, value=body)
                c.alignment = Alignment(wrap_text=True, vertical="top")
                if kind == "input":
                    c.fill = _fill(YELLOW)
                text_len = len(body) if isinstance(body, str) and not body.startswith("=") else 330
                ws.row_dimensions[r].height = max(18, 13 * (text_len // 120 + 1))
                r += 2 if kind == "text" and not title else 1
        ws.column_dimensions["A"].width = 120
        _print_setup(ws)
        ws.print_area = f"A1:A{r}"

    # ---------- common sheet furniture
    def header(self, ws, title_formula, py_label=True, as_at=True, widths=(64, 8, 30, 30)):
        ws["A1"] = "=UPPER(CO_NAME)"
        ws["A1"].font = Font(bold=True, size=14)
        ws["A2"] = "=CO_OFFICE"
        ws["A2"].font = Font(italic=True, size=11)
        ws["A3"] = title_formula
        ws["A3"].font = Font(bold=True, size=12)
        ws["A4"] = '="(All amounts in Indian ₹ "&UNITS_TEXT&", unless otherwise stated)"'
        ws["A4"].font = Font(italic=True, color="555555")
        pre = '"As at "&' if as_at else '"Year ended "&'
        heads = ["Particulars", "Note", f"={pre}FY_END", f"={pre}PY_END" if py_label else None]
        for i, h in enumerate(heads, 1):
            c = ws.cell(row=6, column=i, value=h)
            c.font, c.fill = BOLD, _fill(LAVENDER)
            c.border = Border(bottom=DOUBLE)
            if i > 2:
                c.alignment = Alignment(horizontal="right")
        for col, w in zip("ABCD", widths):
            ws.column_dimensions[col].width = w
        _print_setup(ws)
        return 7

    def footer(self, ws, r):
        r += 2
        ws.merge_cells(start_row=r, start_column=1, end_row=r, end_column=4)
        c = ws.cell(row=r, column=1, value="The accompanying notes form an integral part of the financial statements.")
        c.font, c.alignment = Font(italic=True), Alignment(horizontal="center")
        r += 3
        def opt(name, pre=""):      # prints nothing when the Company_Info cell is blank
            return f'=IF({name}="","",' + (f'"{pre}"&' if pre else "") + f'{name})'
        put = [
            (0, "As per our report of even date", "For and on behalf of the Board of Directors", None, True),
            (1, '="For "&AUD_FIRM', "=UPPER(CO_NAME)", None, True),
            (1, "Chartered Accountants", None, None, False),
            (1, opt("AUD_FRN", "ICAI Firm Reg No. "), None, None, False),
            (4, opt("AUD_PARTNER"), opt("DIR1_NAME"), opt("DIR2_NAME"), True),
            (1, "Partner", opt("DIR1_DESIG"), opt("DIR2_DESIG"), False),
            (1, opt("AUD_MNO", "Membership No. "), opt("DIR1_DIN", "DIN: "), opt("DIR2_DIN", "DIN: "), False),
            (3, None, opt("CFO_NAME"), opt("CS_NAME"), True),
            (1, None, '=IF(CFO_NAME="","","Chief Financial Officer")', '=IF(CS_NAME="","","Company Secretary")', False),
            (1, None, None, opt("CS_MNO", "Membership No. "), False),
            (2, opt("SIGN_PLACE", "Place: "), opt("SIGN_PLACE", "Place: "), None, False),
            (1, '=IF(SIGN_DATE="","","Date: "&TEXT(SIGN_DATE,"d mmmm yyyy"))', '=IF(SIGN_DATE="","","Date: "&TEXT(SIGN_DATE,"d mmmm yyyy"))', None, False),
        ]
        for step, a, c3, c4, bold in put:
            r += step
            for col, v in ((1, a), (3, c3), (4, c4)):
                if v is not None:
                    cell = ws.cell(row=r, column=col, value=v)
                    cell.font = Font(bold=bold)
        ws.print_area = f"A1:D{r}"
        ws.print_title_rows = "6:6"
        ws.page_setup.fitToHeight = 1
        return r

    def amt(self, ws, r, cy, py, bold=False, top=False, double=False):
        for col, v in ((3, cy), (4, py)):
            if v is None:
                continue
            c = ws.cell(row=r, column=col, value=v)
            c.number_format = AMT
            c.font = Font(bold=bold)
            if top or double:
                c.border = Border(top=THIN if top else None, bottom=DOUBLE if double else None)

    # ---------- notes
    def notes(self, heads):
        """One sheet per shown note (GAS Engine_Notes layout). Returns {heading key: (sheet, total row)}."""
        div = self.div
        eqh = self.spec["eq_head"]
        rev_h = next((x for x in heads if x["statement"] == "PL" and x["heading"] == "Revenue from operations"), None)
        rev = (abs(rev_h["cy"]), abs(rev_h["py"])) if rev_h is not None else None
        derived_extra = {}
        for h in heads:
            if h["statement"] == "BS" and h["heading"] == eqh:
                derived_extra[id(h)] = True
        shown = []
        for h in heads:
            if h["note"] is None:
                continue
            nz = _q(h["cy"], div) != 0 or _q(h["py"], div) != 0
            if id(h) in derived_extra:
                nz = nz or self._pat_nonzero
            if nz:
                shown.append(h)
        shown.sort(key=lambda h: h["note"])
        self.note_no = {id(h): 3 + i for i, h in enumerate(shown)}
        out = {}
        for h in shown:
            n = self.note_no[id(h)]
            ws = self.wb.create_sheet(_sheet_name(n, h["heading"]))
            ws.sheet_properties.tabColor = "37474F"
            ws.merge_cells("A1:C1")
            ws["A1"] = f"Note {n}: {h['heading']}"
            ws["A1"].font, ws["A1"].fill = Font(bold=True, size=12, color="FFFFFF"), _fill(NAVY)
            pre = '"As at "&' if h["statement"] == "BS" else '"Year ended "&'
            for i, v in enumerate(("Particulars", f"={pre}FY_END", f"={pre}PY_END"), 1):
                c = ws.cell(row=2, column=i, value=v)
                c.font, c.fill = BOLD, _fill(LAVENDER)
                if i > 1:
                    c.alignment = Alignment(horizontal="right")
            r = 3
            for ln in h["lines"]:
                code, sg = ln["code"], coef(ln)
                names = list(dict.fromkeys(x["name"] for x in self.d["rows"] if x["code"] == code))
                nil = _q(self.d["cy"].get(code, ZERO), div) == 0 and _q(self.d["py"].get(code, ZERO), div) == 0
                if _catch_all(ln["sub_heading"]) and names:
                    # a catch-all line (miscellaneous, others) is shown by ledger caption, as the published note does;
                    # miscellaneous expenses show only the ledgers above 1% of revenue from operations and total the rest;
                    # the last row picks up ledgers added to the line later, so the note still totals the TB
                    amounts = {nm: [sum((x["book"] for x in self.d["rows"] if x["code"] == code and x["name"] == nm), ZERO),
                                    sum((x["py"] or ZERO for x in self.d["rows"] if x["code"] == code and x["name"] == nm), ZERO)]
                               for nm in names}
                    misc = "miscellaneous" in ln["sub_heading"].lower() and rev is not None
                    shown_names = [nm for nm in names if not misc or abs(amounts[nm][0]) > rev[0] / 100 or abs(amounts[nm][1]) > rev[1] / 100]
                    first = r
                    for nm in shown_names:
                        ws.cell(row=r, column=1, value=_ledger_label(nm))
                        for col, tb in ((2, "TB_CY"), (3, "TB_PY")):
                            ws.cell(row=r, column=col, value=f'={"-" if sg < 0 else ""}SUMIFS({tb},TB_CODE,"{code}",TB_NAME,{_crit(nm)})/Divisor')
                        ws.cell(row=r, column=4, value=code).font = Font(color="9E9E9E", size=8)
                        self.note_rows[(id(h), code, nm)] = r
                        if all(_q(v, div) == 0 for v in amounts[nm]):
                            ws.row_dimensions[r].hidden = True
                        r += 1
                    ws.cell(row=r, column=1, value=("Miscellaneous expenses (each ledger not exceeding 1% of revenue from operations)" if misc
                                                   else f"{ln['sub_heading']} - other ledgers"))
                    for col, tb, cl in ((2, "TB_CY", "B"), (3, "TB_PY", "C")):
                        rest = f"-SUM({cl}{first}:{cl}{r - 1})" if r > first else ""
                        ws.cell(row=r, column=col, value=f"{_signed([code], tb, sg)}{rest}")
                    ws.cell(row=r, column=4, value=code).font = Font(color="9E9E9E", size=8)
                    rest_nil = misc and all(_q(sum((amounts[nm][i] for nm in names if nm not in shown_names), ZERO), div) == 0 for i in (0, 1))
                    if not misc or rest_nil:
                        ws.row_dimensions[r].hidden = True
                    r += 1
                    continue
                self.note_rows[(id(h), code)] = r
                ws.cell(row=r, column=1, value=ln["sub_heading"])
                ws.cell(row=r, column=2, value=_signed([code], "TB_CY", sg))
                ws.cell(row=r, column=3, value=_signed([code], "TB_PY", sg))
                ws.cell(row=r, column=4, value=code).font = Font(color="9E9E9E", size=8)
                if nil:
                    ws.row_dimensions[r].hidden = True       # nil template line: kept live, not printed
                r += 1
            if id(h) in derived_extra:
                ws.cell(row=r, column=1, value="Profit / (loss) for the year (from the Statement of Profit and Loss)")
                self.pending += [(ws, f"B{r}", "PAT_CY"), (ws, f"C{r}", "PAT_PY")]
                r += 1
                if self.spec["oci"]:
                    ws.cell(row=r, column=1, value="Other comprehensive income for the year (net of tax)")
                    self.pending += [(ws, f"B{r}", "OCI_CY"), (ws, f"C{r}", "OCI_PY")]
                    r += 1
            for rr in range(3, r):
                for col in (2, 3):
                    ws.cell(row=rr, column=col).number_format = AMT
            ws.cell(row=r, column=1, value="TOTAL")
            ws.cell(row=r, column=2, value=f"=SUM(B3:B{r - 1})")
            ws.cell(row=r, column=3, value=f"=SUM(C3:C{r - 1})")
            for col in (1, 2, 3):
                c = ws.cell(row=r, column=col)
                c.font, c.fill = BOLD, _fill(GREY)
                c.border = Border(top=THIN, bottom=THIN)
                if col > 1:
                    c.number_format = AMT
            ws.column_dimensions["A"].width = 60
            ws.column_dimensions["B"].width = 20
            ws.column_dimensions["C"].width = 20
            ws.column_dimensions["D"].width = 11
            ws.column_dimensions["D"].hidden = True       # REF CODE column: working only, not printed
            ws.freeze_panes = "A3"
            _print_setup(ws)
            ws.print_area = f"A1:C{r}"
            ws.print_title_rows = "1:2"
            out[id(h)] = (ws.title, r)
        return out

    def face_value(self, h, note_cells, col):
        """Formula for a heading's face amount: the note TOTAL when it has a note sheet, else the TB directly."""
        if id(h) in note_cells:
            sheet, r = note_cells[id(h)]
            return f"={sheet}!{'B' if col == 'CY' else 'C'}{r}"
        sign_groups = {}
        for ln in h["lines"]:
            sign_groups.setdefault(coef(ln), []).append(ln["code"])
        tbcol = "TB_CY" if col == "CY" else "TB_PY"
        parts = []
        for s, codes in sign_groups.items():
            parts.append(_signed(codes, tbcol, s)[1:])
        f = "=" + "+".join(parts)
        if h["statement"] == "BS" and h["heading"] == self.spec["eq_head"]:
            f += f"+PAT_{col}" + (f"+OCI_{col}" if self.spec["oci"] else "")
        return f


def write_master_sheet(ws, lines):
    """SchIII_Master (MasterDB.gs columns, plus the fields the statements need). Returns the last row."""
    ws.sheet_properties.tabColor = "880E4F"
    for i, h in enumerate(MASTER_HEADERS, 1):
        c = ws.cell(row=1, column=i, value=h)
        c.font, c.fill = WHITE_BOLD, _fill("880E4F")
    for r, ln in enumerate(lines, 2):
        vals = [ln["code"], ln["group"], ln["heading"], ln["sub_heading"], ln["statement"],
                f"{ln['heading']} | {ln['sub_heading']}", ln.get("side") or "", ln.get("normal_balance") or "",
                ln.get("note"), ln.get("cf_class") or "", ln.get("order")]
        for i, v in enumerate(vals, 1):
            ws.cell(row=r, column=i, value=v)
    for col, w in zip("ABCDEFGHIJK", (12, 34, 40, 50, 8, 70, 12, 10, 6, 18, 8)):
        ws.column_dimensions[col].width = w
    ws.freeze_panes = "B2"
    _print_setup(ws)
    ws.page_setup.orientation = "landscape"
    ws.print_area = f"A1:F{len(lines) + 1}"
    ws.print_title_rows = "1:1"
    return len(lines) + 1


def write_tb_sheet(ws, rows, mlast, extra_rows=200, min_rows=1000, quiet=False):
    """The 15-column Mapped_TB of Engine_WTB.gs: A REF CODE is the input; B-F look the code up in SchIII_Master;
    L/M add the Adjustments sheet; N = K + L - M. Shared by the linked FS workbook and the TB templates."""
    ws.sheet_properties.tabColor = "004D40"
    for i, h in enumerate(TB_HEADERS, 1):
        c = ws.cell(row=1, column=i, value=h)
        c.font, c.fill = Font(bold=True, color="FFFFFF", size=10), _fill(NAVY)
        c.alignment = Alignment(wrap_text=True, vertical="center")
    ws.row_dimensions[1].height = 45
    for i, w in enumerate(TB_WIDTHS, 1):
        ws.column_dimensions[ws.cell(row=1, column=i).column_letter].width = _px(w)
    ws.freeze_panes = "G2"
    last = max(min_rows, len(rows) + extra_rows) + 1
    mr = f"SchIII_Master!$A$2:$A${mlast}"
    for r in range(2, last + 1):
        for col, src in (("B", "E"), ("C", "B"), ("D", "C"), ("E", "D"), ("F", "F")):
            ws[f"{col}{r}"] = (f'=IF($A{r}="","",IFERROR(INDEX(SchIII_Master!${src}$2:${src}${mlast},'
                               f'MATCH($A{r},{mr},0)),"not in master"))')
        ws[f"L{r}"] = f'=IF($G{r}="","",SUMIF(Adjustments!$B$2:$B${ADJ_ROWS + 1},$G{r}&"",Adjustments!$D$2:$D${ADJ_ROWS + 1}))'
        ws[f"M{r}"] = f'=IF($G{r}="","",SUMIF(Adjustments!$B$2:$B${ADJ_ROWS + 1},$G{r}&"",Adjustments!$E$2:$E${ADJ_ROWS + 1}))'
        ws[f"N{r}"] = f'=IF($G{r}="","",K{r}+L{r}-M{r})'
        for col in "HIJKLMNO":
            ws[f"{col}{r}"].number_format = TB_FMT
    for r, row in enumerate(rows, 2):
        ws[f"A{r}"] = row.get("code")
        ws[f"G{r}"] = row["name"]
        if row.get("moves"):
            ws[f"H{r}"], ws[f"I{r}"], ws[f"J{r}"] = row["moves"]
        ws[f"K{r}"] = float(row["book"]) if row.get("book") is not None else None
        ws[f"O{r}"] = float(row["py"]) if row.get("py") is not None else None
    dv = DataValidation(type="list", formula1=f"=SchIII_Master!$A$2:$A${mlast}", allow_blank=True, showErrorMessage=True,
                        errorTitle="REF CODE", error="Pick a code from SchIII_Master, or leave it blank.")
    ws.add_data_validation(dv)
    dv.add(f"A2:A{last}")
    ws.conditional_formatting.add(f"A2:A{last}", FormulaRule(formula=['AND($A2="",$G2<>"")'], fill=RED_FILL))
    ws.conditional_formatting.add(f"B2:F{last}", FormulaRule(formula=['B2="not in master"'], fill=RED_FILL))
    t = last + 1
    ws[f"G{t}"] = "TOTAL"
    for col in "HIJKLMNO":
        ws[f"{col}{t}"] = f"=SUM({col}2:{col}{last})"
        ws[f"{col}{t}"].number_format = TB_FMT
    for col in "GHIJKLMNO":
        ws[f"{col}{t}"].font = BOLD
        ws[f"{col}{t}"].border = Border(top=THIN, bottom=DOUBLE)
    ws["Q1"] = "Check: FINAL CLOSING (CY) total must be 0"
    ws["R1"] = f"=ROUND(SUM(N2:N{last}),2)"
    ws["Q2"] = "Check: Prev Year Figure total must be 0"
    ws["R2"] = f"=ROUND(SUM(O2:O{last}),2)"
    for c in ("Q1", "Q2"):
        ws[c].font = BOLD
    for c in ("R1", "R2"):
        ws[c].number_format = TB_FMT
        _check_format(ws, c, quiet)
    ws.column_dimensions["Q"].width = 40
    ws.column_dimensions["R"].width = 16
    ws.auto_filter.ref = f"A1:O{last}"
    _print_setup(ws)
    ws.page_setup.orientation = "landscape"
    ws.print_area = f"A1:O{len(rows) + 1}" if rows else "A1:O1"
    ws.print_title_rows = "1:1"
    return last


def write_adj_sheet(ws, adj, quiet=False):
    ws.sheet_properties.tabColor = "E65100"
    for i, h in enumerate(ADJ_HEADERS, 1):
        c = ws.cell(row=1, column=i, value=h)
        c.font, c.fill = WHITE_BOLD, _fill("E65100")
    for r, a in enumerate(adj, 2):
        dr, cr = float(a["debit"] or 0), float(a["credit"] or 0)
        vals = [f"AJE-{a['entry_no']}", a["ledger_name"], "Dr" if dr else "Cr", dr or None, cr or None, a["narration"],
                (a["created"] or "")[:10]]
        for i, v in enumerate(vals, 1):
            ws.cell(row=r, column=i, value=v)
    dv = DataValidation(type="list", formula1='"Dr,Cr"', allow_blank=True)
    ws.add_data_validation(dv)
    dv.add(f"C2:C{ADJ_ROWS + 1}")
    for r in range(2, ADJ_ROWS + 2):
        for col in "DE":
            ws[f"{col}{r}"].number_format = TB_FMT
    ws["I1"] = "Check: debits - credits must be 0"
    ws["J1"] = f"=ROUND(SUM(D2:D{ADJ_ROWS + 1})-SUM(E2:E{ADJ_ROWS + 1}),2)"
    ws["I1"].font = BOLD
    _check_format(ws, "J1", quiet)
    ws.freeze_panes = "A2"
    _print_setup(ws)
    ws.page_setup.orientation = "landscape"
    ws.print_area = f"A1:G{max(len(adj) + 1, 2)}"
    for col, w in zip("ABCDEFGHIJ", (14, 50, 8, 16, 16, 50, 12, 3, 32, 14)):
        ws.column_dimensions[col].width = w


# ------------------------------------------------------------------------------------------------- statements
def _bs(bk, heads, note_cells):
    spec = bk.spec
    ws = bk.wb.create_sheet("BS", 1)
    ws.sheet_properties.tabColor = "1B5E20"
    r = bk.header(ws, '="Balance Sheet as at "&FY_END')
    bs = [h for h in heads if h["statement"] == "BS"]

    def shown(h):
        return id(h) in note_cells or _q(h["cy"], bk.div) != 0 or _q(h["py"], bk.div) != 0 or h["heading"] == spec["eq_head"]

    totals = {}

    def side(side_key, title):
        nonlocal r
        c = ws.cell(row=r, column=1, value=title.upper())
        c.font, c.fill = BOLD, _fill(BAND)
        r += 1
        parents = []
        for h in bs:
            if h["side"] != side_key or not shown(h):
                continue
            par = h["group"] if h["current"] is None else (
                ("Non-current " if h["current"] is False else "Current ") + ("assets" if side_key == "ASSETS" else "liabilities"))
            if not parents or parents[-1][0] != par:
                parents.append((par, []))
            parents[-1][1].append(h)
        subs = []
        for p_i, (par, hs) in enumerate(parents, 1):
            ws.cell(row=r, column=1, value=f"({p_i}) {par}").font = BOLD
            ws.cell(row=r, column=1).fill = _fill(GREY)
            r += 1
            first = r
            fin_open = None
            letter = 0
            for h in hs:
                fin = "Financial assets" if "Financial assets" in (h["group"] or "") else \
                      "Financial liabilities" if "Financial liabilities" in (h["group"] or "") else None
                if fin and fin != fin_open:
                    letter += 1
                    ws.cell(row=r, column=1, value=f"   ({chr(96 + letter)}) {fin}")
                    r += 1
                if fin:
                    label = f"         ({_roman(sum(1 for x in hs[:hs.index(h) + 1] if fin in (x['group'] or '')))}) {h['heading']}"
                else:
                    letter += 1
                    label = f"   ({chr(96 + letter)}) {h['heading']}"
                fin_open = fin
                ws.cell(row=r, column=1, value=label)
                if id(h) in note_cells:
                    ws.cell(row=r, column=2, value=bk.note_no[id(h)]).alignment = Alignment(horizontal="center")
                split = id(h) in note_cells and len(h["lines"]) > 1 and any("micro enterprises" in x["sub_heading"].lower() for x in h["lines"])                     and all((id(h), x["code"]) in bk.note_rows for x in h["lines"])
                if not split:
                    bk.amt(ws, r, bk.face_value(h, note_cells, "CY"), bk.face_value(h, note_cells, "PY"))
                r += 1
                if split:      # Schedule III: trade payables are shown as micro and small enterprises, then others
                    for x in h["lines"]:
                        ws.cell(row=r, column=1, value=f"          {x['sub_heading']}")
                        nr = bk.note_rows[(id(h), x["code"])]
                        bk.amt(ws, r, f"={note_cells[id(h)][0]}!B{nr}", f"={note_cells[id(h)][0]}!C{nr}")
                        r += 1
            ws.cell(row=r, column=1, value=f"Total {par.lower()}").font = BOLD
            bk.amt(ws, r, f"=SUM(C{first}:C{r - 1})", f"=SUM(D{first}:D{r - 1})", bold=True, top=True)
            subs.append((par, r))
            r += 1
        return subs

    def grand(label, cells):
        nonlocal r
        ws.cell(row=r, column=1, value=label).font = BOLD
        bk.amt(ws, r, "=" + "+".join(f"C{x}" for x in cells) if cells else "=0",
               "=" + "+".join(f"D{x}" for x in cells) if cells else "=0", bold=True, double=True)
        r += 1
        return r - 1

    def assets():
        nonlocal r
        subs = side("ASSETS", "Assets")
        totals["assets"] = grand("TOTAL ASSETS", [x for _, x in subs])
        r += 1

    def eq_liab():
        nonlocal r
        subs = side("EQUITY_LIAB", "Equity and liabilities")
        eq = [x for p, x in subs if p == spec["eq_group"]]
        li = [x for p, x in subs if p != spec["eq_group"]]
        if spec["oci"]:
            totals["equity"] = eq[0] if eq else grand("Total equity", eq)
            totals["liabilities"] = grand("Total liabilities", li)
            totals["el"] = grand("TOTAL EQUITY AND LIABILITIES", [totals["equity"], totals["liabilities"]])
        else:
            totals["equity"] = eq[0] if eq else None
            totals["el"] = grand("TOTAL EQUITY AND LIABILITIES", [x for _, x in subs])
        r += 1

    if spec["assets_first"]:
        assets()
        eq_liab()
    else:
        eq_liab()
        assets()
    ws.cell(row=r, column=1, value="Check: total assets less total equity and liabilities (must be 0)").font = Font(bold=True, italic=True)
    bk.amt(ws, r, f"=ROUND(C{totals['assets']}-C{totals['el']},2)", f"=ROUND(D{totals['assets']}-D{totals['el']},2)", bold=True)
    for col in "CD":
        _check_format(ws, f"{col}{r}", quiet=not bk.st["fills"], tol=True)
    bk.bs_check_row = r
    bk.bs_totals = totals
    for k, v in totals.items():
        if v:
            bk.name(f"BS_{k.upper()}_CY", f"BS!$C${v}")
            bk.name(f"BS_{k.upper()}_PY", f"BS!$D${v}")
    bk.footer(ws, r)


def _roman(n):
    return ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii"][n - 1] if 0 < n <= 12 else str(n)


def _pl(bk, heads, note_cells):
    spec = bk.spec
    ws = bk.wb.create_sheet("PL", 2)
    ws.sheet_properties.tabColor = "4A148C"
    r = bk.header(ws, '="Statement of Profit and Loss for the year ended "&FY_END', as_at=False)
    pl = [h for h in heads if h["statement"] == "PL"]

    def nz(h):
        return id(h) in note_cells or _q(h["cy"], bk.div) != 0 or _q(h["py"], bk.div) != 0

    cells, exp_rows = {}, {}
    roman = iter(["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV", "XV", "XVI", "XVII"])

    def line(label, h, indent="   "):
        nonlocal r
        ws.cell(row=r, column=1, value=f"{indent}{label}")
        if id(h) in note_cells:
            ws.cell(row=r, column=2, value=bk.note_no[id(h)]).alignment = Alignment(horizontal="center")
        bk.amt(ws, r, bk.face_value(h, note_cells, "CY"), bk.face_value(h, note_cells, "PY"))
        r += 1
        return r - 1

    def total(label, fcy, fpy, key=None, double=False, band=False):
        nonlocal r
        c = ws.cell(row=r, column=1, value=label)
        c.font = BOLD
        if band:
            for col in (1, 2, 3, 4):
                ws.cell(row=r, column=col).fill = _fill(GREY)
        bk.amt(ws, r, fcy, fpy, bold=True, top=True, double=double)
        if key:
            cells[key] = r
            bk.name(f"{key}_CY", f"PL!$C${r}")
            bk.name(f"{key}_PY", f"PL!$D${r}")
        r += 1
        return r - 1

    def rng(a, b, col):
        return f"=SUM({col}{a}:{col}{b})" if b >= a else "=0"

    inc = [h for h in pl if h["group"] == "Income" and nz(h)]
    first = r
    for h in inc:
        ws.cell(row=r, column=1, value=f"{next(roman)}. {h['heading']}")
        if id(h) in note_cells:
            ws.cell(row=r, column=2, value=bk.note_no[id(h)]).alignment = Alignment(horizontal="center")
        bk.amt(ws, r, bk.face_value(h, note_cells, "CY"), bk.face_value(h, note_cells, "PY"))
        r += 1
    ti = total(f"{next(roman)}. Total income", rng(first, r - 1, "C"), rng(first, r - 1, "D"), "TOTAL_INCOME", band=True)
    r += 1
    ws.cell(row=r, column=1, value=f"{next(roman)}. Expenses").font = BOLD
    r += 1
    first = r
    for h in pl:
        if h["group"] in statements.EXP_GROUPS and nz(h):
            exp_rows[h["heading"]] = line(h["heading"], h)
    te = total("Total expenses", rng(first, r - 1, "C"), rng(first, r - 1, "D"), "TOTAL_EXPENSES", band=True)
    r += 1
    pre = total(f"{next(roman)}. Profit / (loss) before exceptional items and tax", f"=C{ti}-C{te}", f"=D{ti}-D{te}", "PBT_PRE")
    addback = [v for k, v in exp_rows.items() if k == "Finance costs" or k.startswith("Depreciation")]
    ws.cell(row=r, column=1, value="   EBITDA (profit before exceptional items and tax + finance costs + depreciation and amortisation)").font = Font(italic=True)
    bk.amt(ws, r, f"=C{pre}" + "".join(f"+C{x}" for x in addback), f"=D{pre}" + "".join(f"+D{x}" for x in addback))
    bk.name("EBITDA_CY", f"PL!$C${r}")
    bk.name("EBITDA_PY", f"PL!$D${r}")
    r += 1
    first = r
    for h in pl:
        if (h["group"] or "").startswith("Exceptional") and nz(h):
            line(h["heading"], h, indent=f"{next(roman)}. ")
    exc = (first, r - 1)
    pbt_c = f"=C{pre}" + (f"-SUM(C{exc[0]}:C{exc[1]})" if exc[1] >= exc[0] else "")
    pbt_p = f"=D{pre}" + (f"-SUM(D{exc[0]}:D{exc[1]})" if exc[1] >= exc[0] else "")
    pbt = total(f"{next(roman)}. Profit / (loss) before tax", pbt_c, pbt_p, "PBT")
    r += 1
    ws.cell(row=r, column=1, value=f"{next(roman)}. Tax expense").font = BOLD
    r += 1
    first = r
    for h in pl:
        if h["group"] != "Tax expense":
            continue
        for i, ln in enumerate(h["lines"]):
            v_cy, v_py = bk.d["cy"].get(ln["code"], ZERO), bk.d["py"].get(ln["code"], ZERO)
            if i < 2 or _q(v_cy, bk.div) != 0 or _q(v_py, bk.div) != 0:     # current and deferred tax always shown
                ws.cell(row=r, column=1, value=f"   ({chr(97 + r - first)}) {ln['sub_heading']}")
                bk.amt(ws, r, _signed([ln["code"]], "TB_CY", coef(ln)), _signed([ln["code"]], "TB_PY", coef(ln)))
                cells.setdefault("tax_lines", []).append((ln["sub_heading"], r))
                r += 1
    # tax lines that are nil and hidden still have to reach the profit: the total reads the whole tax heading
    tax_heads = [h for h in pl if h["group"] == "Tax expense"]
    tcy = "=" + ("+".join(bk.face_value(h, {}, "CY")[1:] for h in tax_heads) or "0")
    tpy = "=" + ("+".join(bk.face_value(h, {}, "PY")[1:] for h in tax_heads) or "0")
    tax = total("Total tax expense", tcy, tpy, "TAX")
    cont = total(f"{next(roman)}. Profit / (loss) for the year from continuing operations", f"=C{pbt}-C{tax}", f"=D{pbt}-D{tax}", "PAT_CONT")
    first = r
    for h in pl:
        if (h["group"] or "").lower().startswith("discontinu") and nz(h):
            line(h["heading"], h, indent=f"{next(roman)}. ")
    disc = f"+SUM(C{first}:C{r - 1})" if r > first else ""
    pat = total(f"{next(roman)}. Profit / (loss) for the year", f"=C{cont}{disc}", f"=D{cont}{disc.replace('C', 'D')}", "PAT", double=True)
    if spec["oci"]:
        r += 1
        ws.cell(row=r, column=1, value=f"{next(roman)}. Other comprehensive income").font = BOLD
        r += 1
        first = r
        for h in heads:
            if h["statement"] == "OCI":
                line(h["heading"], h)
        oci = total("Other comprehensive income for the year, net of tax", rng(first, r - 1, "C"), rng(first, r - 1, "D"), "OCI")
        total(f"{next(roman)}. Total comprehensive income for the year", f"=C{pat}+C{oci}", f"=D{pat}+D{oci}", "TCI", double=True)
    r += 1
    eps_no = max(bk.note_no.values()) + 1 if bk.note_no else 3
    bk.eps_no = eps_no
    ws.cell(row=r, column=1, value=f"{next(roman)}. Earnings per equity share (face value ₹ per share as in Company_Info)").font = BOLD
    r += 1
    for key, label, pfx in (("EPS_BASIC", "   (a) Basic (₹)", "B"), ("EPS_DILUTED", "   (b) Diluted (₹)", "D")):
        ws.cell(row=r, column=1, value=label)
        ws.cell(row=r, column=2, value=eps_no).alignment = Alignment(horizontal="center")
        for col, yr in (("C", "CY"), ("D", "PY")):
            sh, dil, p = f"EPS_SH_{yr}", f"EPS_DIL_{yr}", f"PAT_{yr}*Divisor"
            if key == "EPS_BASIC":
                f = f'=IF(N({sh})>0,ROUND({p}/{sh},2),"n/a")'
            else:   # potential shares that would reduce a loss per share are antidilutive: diluted = basic
                f = (f'=IF(N({sh})>0,IF({p}/({sh}+N({dil}))>{p}/{sh},ROUND({p}/{sh},2),'
                     f'ROUND({p}/({sh}+N({dil})),2)),"n/a")')
            c = ws.cell(row=r, column=3 if col == "C" else 4, value=f)
            c.number_format = '0.00;(0.00);"-"'
            bk.name(f"{key}_{yr}", f"PL!${col}${r}")
        r += 1
    bk.footer(ws, r)
    return cells


def _eps_note(bk):
    ws = bk.wb.create_sheet(_sheet_name(bk.eps_no, "Earnings per share"))
    ws.sheet_properties.tabColor = "37474F"
    ws.merge_cells("A1:C1")
    ws["A1"] = f"Note {bk.eps_no}: Earnings per share"
    ws["A1"].font, ws["A1"].fill = Font(bold=True, size=12, color="FFFFFF"), _fill(NAVY)
    for i, v in enumerate(("Particulars", '="Year ended "&FY_END', '="Year ended "&PY_END'), 1):
        c = ws.cell(row=2, column=i, value=v)
        c.font, c.fill = BOLD, _fill(LAVENDER)
    rows = [('="Profit / (loss) for the year (₹ "&UNITS_TEXT&")"', "=PAT_CY", "=PAT_PY", AMT),
            ("Profit / (loss) for the year (₹)", "=PAT_CY*Divisor", "=PAT_PY*Divisor", "#,##0;(#,##0)"),
            ("Weighted average number of equity shares - basic", "=EPS_SH_CY", "=EPS_SH_PY", "#,##0"),
            ("Dilutive potential equity shares", "=N(EPS_DIL_CY)", "=N(EPS_DIL_PY)", "#,##0"),
            ("Basic EPS (₹)", "=EPS_BASIC_CY", "=EPS_BASIC_PY", '0.00;(0.00)'),
            ("Diluted EPS (₹)", "=EPS_DILUTED_CY", "=EPS_DILUTED_PY", '0.00;(0.00)'),
            ("Face value per equity share (₹)", "=FACE_VALUE", "=FACE_VALUE", "0.00")]
    for r, (a, b, c, fmt) in enumerate(rows, 3):
        ws.cell(row=r, column=1, value=a)
        for col, v in ((2, b), (3, c)):
            ws.cell(row=r, column=col, value=v).number_format = fmt
    ws.column_dimensions["A"].width = 60
    ws.column_dimensions["B"].width = 20
    ws.column_dimensions["C"].width = 20
    _print_setup(ws)


def _soce(bk, heads, note_cells):
    """Ind AS SOCE as a matrix: equity share capital, each other-equity component, totals; current year and
    previous year blocks. The retained earnings ledger in the TB holds the opening balance (profit is derived)."""
    ws = bk.wb.create_sheet("SOCE", 3)
    ws.sheet_properties.tabColor = "0D47A1"
    bk.header(ws, '="Statement of Changes in Equity for the year ended "&FY_END', as_at=False)
    for col in "ABCD":
        ws.cell(row=6, column=ord(col) - 64).value = None
        ws.cell(row=6, column=ord(col) - 64).fill = PatternFill()
        ws.cell(row=6, column=ord(col) - 64).border = Border()
    esc = [ln for h in heads if h["statement"] == "BS" and h["heading"] == "Equity share capital" for ln in h["lines"]]
    inst = [ln for h in heads if h["statement"] == "BS" and h["heading"] == "Instruments entirely equity in nature" for ln in h["lines"]]
    oe = [ln for h in heads if h["statement"] == "BS" and h["heading"] == bk.spec["eq_head"] for ln in h["lines"]]
    re_ln = next((ln for ln in oe if any(k in ln["sub_heading"].lower() for k in bk.spec["retained"])), None)
    comps = [ln for ln in oe if ln is re_ln or _q(bk.d["cy"].get(ln["code"], ZERO), bk.div) != 0
             or _q(bk.d["py"].get(ln["code"], ZERO), bk.div) != 0]
    cols = [("Equity share capital", [ln["code"] for ln in esc], "share")]
    if any(_q(bk.d["cy"].get(ln["code"], ZERO), bk.div) or _q(bk.d["py"].get(ln["code"], ZERO), bk.div) for ln in inst):
        cols.append(("Instruments entirely equity in nature", [ln["code"] for ln in inst], "share"))
    first_oe = len(cols)
    for ln in comps:
        cols.append((ln["sub_heading"], [ln["code"]], "re" if ln is re_ln else "res"))
    n = len(cols)
    tot_oe_col, tot_col = n + 2, n + 3     # columns B.. hold components (index 0 -> column 2)
    letter = lambda i: ws.cell(row=1, column=i).column_letter  # noqa: E731
    r = 6
    hdr = ["Particulars"] + [c[0] for c in cols] + ["Total other equity", "Total equity"]
    for i, h in enumerate(hdr, 1):
        c = ws.cell(row=r, column=i, value=h)
        c.font, c.fill = BOLD, _fill(LAVENDER)
        c.alignment = Alignment(wrap_text=True, horizontal="center" if i > 1 else "left", vertical="center")
        c.border = Border(bottom=DOUBLE)
    ws.row_dimensions[r].height = 48
    r += 1
    checks = {}
    for yr, close_col, open_col, label_end, label_start in (("CY", "TB_CY", "TB_PY", "FY_END", "PY_END"), ("PY", "TB_PY", None, "PY_END", None)):
        c = ws.cell(row=r, column=1, value=f'="For the year ended "&{label_end}')
        c.font, c.fill = BOLD, _fill(BAND)
        r += 1
        r_open, r_pat, r_oci, r_tci, r_div, r_oth, r_close = range(r, r + 7)
        labels = ["Balance at the beginning of the year", "Profit / (loss) for the year",
                  "Other comprehensive income for the year (net of tax)", "Total comprehensive income for the year",
                  "Dividends paid (input, enter as a positive amount)",
                  "Issue of shares, premium, warrants and other transfers (closing less opening)", "Balance at the end of the year"]
        for i, lab in enumerate(labels):
            ws.cell(row=r + i, column=1, value=lab)
        for i, (name, codes, kind) in enumerate(cols):
            cl = letter(i + 2)
            sign_close = _signed(codes, close_col, -1)
            if kind == "re":
                # TB ledger holds the opening; previous year's opening is the PY column of the same ledger
                ws[f"{cl}{r_open}"] = f"{sign_close}+N({cl}{r_div})"
                ws[f"{cl}{r_pat}"] = f"=PAT_{yr}"
                ws[f"{cl}{r_oci}"] = f"=OCI_{yr}"
                ws[f"{cl}{r_div}"] = 0
                ws[f"{cl}{r_div}"].fill = _fill(YELLOW)
            else:
                if open_col:
                    ws[f"{cl}{r_open}"] = _signed(codes, open_col, -1)
                else:      # opening of the comparative year is not in the TB: carried from last year's audited SOCE
                    ref = bk.py_input("Statement of changes in equity", f"{name}: balance at the beginning of the previous year",
                                      _signed(codes, "TB_PY", -1).replace("/Divisor", ""), "soce:" + name)
                    ws[f"{cl}{r_open}"] = f"={ref}/Divisor"
                ws[f"{cl}{r_oth}"] = f"{sign_close}-{cl}{r_open}"
            ws[f"{cl}{r_tci}"] = f"=N({cl}{r_pat})+N({cl}{r_oci})"
            ws[f"{cl}{r_close}"] = f"=N({cl}{r_open})+N({cl}{r_tci})-N({cl}{r_div})+N({cl}{r_oth})"
        a, b = letter(first_oe + 2), letter(n + 1)
        for rr in range(r_open, r_close + 1):
            ws[f"{letter(tot_oe_col)}{rr}"] = f"=SUM({a}{rr}:{b}{rr})" if n > first_oe else "=0"
            ws[f"{letter(tot_col)}{rr}"] = f"=SUM(B{rr}:{letter(first_oe + 1)}{rr})+{letter(tot_oe_col)}{rr}"
            for ci in range(2, tot_col + 1):
                ws.cell(row=rr, column=ci).number_format = AMT
        for ci in range(1, tot_col + 1):
            cc = ws.cell(row=r_close, column=ci)
            cc.font = BOLD
            cc.border = Border(top=THIN, bottom=DOUBLE)
        if yr == "CY":
            re_i = next((i for i, c in enumerate(cols) if c[2] == "re"), None)
            checks["re_link"] = letter(re_i + 2) if re_i is not None else None
            checks["cy_open_row"] = r_open
        else:
            checks["py_close_row"] = r_close
        checks[f"close_{yr}"] = f"{letter(tot_col)}{r_close}"
        checks[f"div_{yr}"] = f"{checks['re_link']}{r_div}" if checks.get("re_link") else None
        r = r_close + 2
    ws.cell(row=r, column=1, value="Check: closing total equity less Balance Sheet total equity, current year (must be 0)").font = Font(bold=True, italic=True)
    ws.cell(row=r, column=2, value=f"=ROUND({checks['close_CY']}-BS_EQUITY_CY,2)").number_format = AMT
    _check_format(ws, f"B{r}", quiet=not bk.st["fills"], tol=True)
    r += 1
    ws.cell(row=r, column=1, value="Check: closing total equity less Balance Sheet total equity, previous year (must be 0)").font = Font(bold=True, italic=True)
    ws.cell(row=r, column=2, value=f"=ROUND({checks['close_PY']}-BS_EQUITY_PY,2)").number_format = AMT
    _check_format(ws, f"B{r}", quiet=not bk.st["fills"], tol=True)
    if checks.get("re_link"):
        r += 1
        cl = checks["re_link"]
        ws.cell(row=r, column=1, value="Check: retained earnings at the end of the previous year less opening of the current year (must be 0)").font = Font(bold=True, italic=True)
        ws.cell(row=r, column=2, value=f"=ROUND({cl}{checks['py_close_row']}-{cl}{checks['cy_open_row']},2)").number_format = AMT
        _check_format(ws, f"B{r}", quiet=not bk.st["fills"], tol=True)
        bk.name("DIVIDENDS_CY", f"SOCE!${cl}${checks['div_CY'][len(cl):]}")
    ws.column_dimensions["A"].width = 72
    for ci in range(2, tot_col + 1):
        ws.column_dimensions[letter(ci)].width = 18
    end = bk.footer(ws, r)
    ws.page_setup.orientation = "landscape"
    ws.print_area = f"A1:{letter(tot_col)}{end}"


ACTIVITIES = ("OPERATING", "INVESTING", "FINANCING")
CFS_ADJ_SPARE = 15


def _cfs_adj_sheet(bk):
    """CFS_Adjustments: non-cash transactions and reclassifications the two balance sheets cannot show (Ind AS 7.43).
    Each row moves an amount from one activity to another, so net cash never changes. Seeded from the app's
    cash flow adjustments (cfs.adjustments_save)."""
    ws = bk.wb.create_sheet("CFS_Adjustments")
    ws.sheet_properties.tabColor = "BF360C"
    ws["A1"] = "NON-CASH ADJUSTMENTS AND RECLASSIFICATIONS FOR THE CASH FLOW (current year)"
    ws["A1"].font = Font(bold=True, size=13, color=NAVY)
    ws["A2"] = ("Amount in rupees. 'From' loses the amount and 'To' gains it, so net cash is unchanged. Yellow cells are inputs; "
                "the spare rows at the foot feed the cash flow too.")
    ws["A2"].font = Font(italic=True, color="555555")
    for i, h in enumerate(("Description", "From activity", "To activity", "Amount (₹)", "Source / reason"), 1):
        c = ws.cell(row=3, column=i, value=h)
        c.font, c.fill = WHITE_BOLD, _fill(NAVY)
    rows = db.q("SELECT description, from_activity, to_activity, amount, reason FROM cfs_adjustment WHERE eng_id=? AND year='CY' "
                "ORDER BY id", (bk.d["e"]["id"],))
    seeded = []
    r = 4
    for a in rows:
        for i, v in enumerate((a["description"], a["from_activity"], a["to_activity"], a["amount"], a["reason"]), 1):
            ws.cell(row=r, column=i, value=v)
        seeded.append((r, a["description"], a["from_activity"], a["to_activity"]))
        r += 1
    spare = (r, r + CFS_ADJ_SPARE - 1)
    last = spare[1]
    dv = DataValidation(type="list", formula1='"OPERATING,INVESTING,FINANCING"', allow_blank=True)
    ws.add_data_validation(dv)
    dv.add(f"B4:C{last}")
    for rr in range(4, last + 1):
        for col in "ABCDE":
            ws[f"{col}{rr}"].fill = _fill(YELLOW)
        ws[f"D{rr}"].number_format = "#,##0.00;(#,##0.00)"
    for col, w in zip("ABCDE", (60, 16, 16, 20, 80)):
        ws.column_dimensions[col].width = w
    ws.freeze_panes = "A4"
    ws.print_area = f"A1:E{last}"
    _print_setup(ws)
    ws.page_setup.orientation = "landscape"
    return seeded, spare


def _cfs(bk, heads, note_cells):
    """Indirect method from the TB: every current-year figure is SUMIFS on the two TB columns (movements), a P&L cell
    or a CFS_Adjustments row. The classification follows the master's cf_class per line, as statements._cfs does.
    The comparative column comes from PY_Inputs (last year's audited cash flow)."""
    seeded, spare = _cfs_adj_sheet(bk)
    ws = bk.wb.create_sheet("CFS", 4 if bk.spec["soce"] else 3)
    ws.sheet_properties.tabColor = "BF360C"
    r = bk.header(ws, '="Cash Flow Statement for the year ended "&FY_END', as_at=False, widths=(84, 4, 30, 30))
    lines = bk.d["lines"]
    eqh = bk.spec["eq_head"]
    head_cls = {}
    for ln in sorted(lines, key=lambda x: x["order"]):
        if ln["statement"] == "BS" and ln["cf_class"] not in ("NONE", "OPERATING_NONCASH"):
            head_cls.setdefault((ln["side"], ln["group"], ln["heading"]), ln["cf_class"])
    buckets, cash_codes, eq_codes = {}, [], []
    for ln in sorted(lines, key=lambda x: x["order"]):
        if ln["statement"] != "BS":
            continue
        k = (ln["side"], ln["group"], ln["heading"])
        cls = ln["cf_class"]
        if cls in ("NONE", "OPERATING_NONCASH"):
            cls = head_cls.get(k, cls)
        if cls == "PROFIT":
            cls = "FINANCING" if ln["side"] == "EQUITY_LIAB" and ln.get("current") is None else "OPERATING_WC"
        if cls == "CASH":
            cash_codes.append(ln["code"])
            continue
        if ln["heading"] == eqh:
            eq_codes.append(ln["code"])
            continue
        if cls == "NONE" and ln["side"] == "EQUITY_LIAB":
            cls = "FINANCING"
        if cls not in ("OPERATING_WC", "INVESTING", "FINANCING", "TAX"):
            cls = "OPERATING_WC"      # anything unclassified stays in operating so cash always reconciles
        buckets.setdefault((cls, ln["side"], ln["heading"] + statements._fin_tag(ln["group"])), []).append(ln["code"])
    pl_by_cls = {}
    for ln in lines:
        g = ln["group"] or ""
        if ln["statement"] == "PL" and (g in ("Income",) + statements.EXP_GROUPS or g.startswith("Exceptional")):
            pl_by_cls.setdefault(ln["cf_class"], []).append(ln["code"])
    tax_pl = [ln["code"] for ln in lines if ln["statement"] == "PL" and ln["group"] == "Tax expense"]
    oci = {"OPERATING": [], "TAX": [], "INVESTING": []}
    for ln in lines:
        if ln["statement"] == "OCI":
            oci["INVESTING" if ln["cf_class"] == "INVESTING" else "TAX" if ln["cf_class"] == "TAX" else "OPERATING"].append(ln["code"])

    def mv(codes):       # movement shown in the cash flow: previous year balance less current (signed TB, Dr +)
        return f"=({_sumifs(codes, 'TB_PY')}-({_sumifs(codes, 'TB_CY')}))/Divisor" if codes else "=0"

    def flow(codes):
        return f"=({_sumifs(codes, 'TB_CY')})/Divisor" if codes else "=0"

    sec_name = {"OPERATING": "Operating activities", "INVESTING": "Investing activities", "FINANCING": "Financing activities"}

    def nil_codes(codes):
        return all(_q(bk.d["cy"].get(c, ZERO), bk.div) == 0 and _q(bk.d["py"].get(c, ZERO), bk.div) == 0 for c in codes)

    def row(label, f, bold=False, section="", py=True, codes=None):
        """`codes` (the TB codes behind the line): a line nil in both years with no previous-year input is hidden, kept live."""
        nonlocal r
        ws.cell(row=r, column=1, value=label).font = Font(bold=bold)
        c = ws.cell(row=r, column=3, value=f)
        c.number_format, c.font = AMT, Font(bold=bold)
        if py:
            ref = bk.py_input(f"Cash flow - {section}", label.strip(), None, f"cfs:{section}:{label.strip()}")
            d = ws.cell(row=r, column=4, value=f"={ref}/Divisor")
            d.number_format = AMT
            if codes is not None and nil_codes(codes) and bk.pyws[ref.split("!")[1].replace("$", "")].value in (None, 0):
                ws.row_dimensions[r].hidden = True
        r += 1
        return r - 1

    def sec(title):
        nonlocal r
        c = ws.cell(row=r, column=1, value=title)
        c.font, c.fill = BOLD, _fill(BAND)
        r += 1

    def tot(label, a, b):
        nonlocal r
        ws.cell(row=r, column=1, value=label).font = BOLD
        for col in "CD":
            c = ws[f"{col}{r}"]
            c.value, c.number_format, c.font = f"=SUM({col}{a}:{col}{b})", AMT, BOLD
            c.border = Border(top=THIN, bottom=THIN)
        r += 1
        return r - 1

    def adj_lines(act):
        for ar, desc, fa, ta in seeded:
            if act in (fa, ta):
                row(f"   {desc}", f'=(IF(CFS_Adjustments!$C${ar}="{act}",N(CFS_Adjustments!$D${ar}),0)'
                             f'-IF(CFS_Adjustments!$B${ar}="{act}",N(CFS_Adjustments!$D${ar}),0))/Divisor', section=sec_name[act])
        a, b = spare
        row(f"   Other non-cash adjustments and reclassifications ({act.lower()}, CFS_Adjustments spare rows)",
            f'=(SUMIFS(CFS_Adjustments!$D${a}:$D${b},CFS_Adjustments!$C${a}:$C${b},"{act}")'
            f'-SUMIFS(CFS_Adjustments!$D${a}:$D${b},CFS_Adjustments!$B${a}:$B${b},"{act}"))/Divisor', section=sec_name[act])

    S = sec_name["OPERATING"]
    sec("A. CASH FLOW FROM OPERATING ACTIVITIES")
    a0 = row("Profit / (loss) before tax", "=PBT_CY", section=S)
    disc = [ln["code"] for ln in lines if ln["statement"] == "PL" and (ln["group"] or "").lower().startswith("discontinu")]
    if disc:
        row("Profit / (loss) from discontinued operations", _signed(disc, "TB_CY", -1), section=S, codes=disc)
    ws.cell(row=r, column=1, value="Adjustments for:").font = Font(italic=True)
    r += 1
    dep = row("   Add: Depreciation, amortisation and impairment", flow(pl_by_cls.get("OPERATING_NONCASH", [])), section=S)
    fin = row("   Add: Finance costs", flow(pl_by_cls.get("FINANCING", [])), section=S)
    inv_inc = row("   Less: Interest, dividend and other income shown under investing activities", flow(pl_by_cls.get("INVESTING", [])), section=S)
    if bk.spec["oci"] and oci["OPERATING"]:
        # OCI is outside profit before tax but its balance-sheet side (the defined benefit provision) is in the
        # provisions movement below, so it is reversed here in operating, as statements._cfs does
        row("   Other comprehensive income items (non-cash; part of the provisions movement)", _signed(oci["OPERATING"], "TB_CY", -1), section=S)
    adj_lines("OPERATING")
    op = tot("Operating profit before working capital changes", a0, r - 1)
    ws.cell(row=r, column=1, value="Changes in working capital:").font = Font(italic=True)
    r += 1
    w0 = r
    for (cls, sd, lab), codes in buckets.items():
        if cls == "OPERATING_WC":
            row(("   (Increase) / decrease in " if sd == "ASSETS" else "   Increase / (decrease) in ") + lab.lower(), mv(codes), section=S,
                codes=codes)
    cgo = row("Cash generated from operations", f"=C{op}" + (f"+SUM(C{w0}:C{r - 1})" if r > w0 else ""), bold=True, py=False)
    ws[f"D{cgo}"] = f"=D{op}" + (f"+SUM(D{w0}:D{cgo - 1})" if cgo > w0 else "")
    ws[f"D{cgo}"].number_format, ws[f"D{cgo}"].font = AMT, BOLD
    tax_bs = [c for (cls, _, _), codes in buckets.items() if cls == "TAX" for c in codes]
    oci_tax = f"+{_signed(oci['TAX'], 'TB_CY', -1)[1:]}" if (bk.spec["oci"] and oci["TAX"]) else ""
    row("   Income taxes paid (net of refunds)",
        f"=-({_sumifs(tax_pl, 'TB_CY')})/Divisor{oci_tax}+({_sumifs(tax_bs, 'TB_PY')}-({_sumifs(tax_bs, 'TB_CY')}))/Divisor", section=S)
    cfo = tot("Net cash from / (used in) operating activities (A)", cgo, r - 1)
    bk.name("CFO_CY", f"CFS!$C${cfo}")
    bk.name("CFO_PY", f"CFS!$D${cfo}")
    r += 1
    S = sec_name["INVESTING"]
    sec("B. CASH FLOW FROM INVESTING ACTIVITIES")
    b0 = r
    inv_bs = [c for (cls, _, _), codes in buckets.items() if cls == "INVESTING" for c in codes]
    row("   Purchase / (sale) of property, plant, equipment, intangibles and investments (net of depreciation)",
        f"{mv(inv_bs)}-C{dep}", section=S)
    row("   Interest, dividend and other income received", f"=-C{inv_inc}", section=S)
    if bk.spec["oci"] and oci["INVESTING"] and not nil_codes(oci["INVESTING"]):
        row("   Fair value changes on instruments through other comprehensive income (non-cash)", _signed(oci["INVESTING"], "TB_CY", -1), section=S)
    adj_lines("INVESTING")
    cfi = tot("Net cash from / (used in) investing activities (B)", b0, r - 1)
    bk.name("CFI_CY", f"CFS!$C${cfi}")
    bk.name("CFI_PY", f"CFS!$D${cfi}")
    r += 1
    S = sec_name["FINANCING"]
    sec("C. CASH FLOW FROM FINANCING ACTIVITIES")
    c0 = r
    for (cls, sd, lab), codes in buckets.items():
        if cls == "FINANCING":
            row(("   Proceeds / (repayment) - " if sd == "EQUITY_LIAB" else "   (Increase) / decrease in ") + lab.lower(), mv(codes), section=S,
                codes=codes)
    div_ref = "N(DIVIDENDS_CY)" if "DIVIDENDS_CY" in bk.names else "0"
    if bk.spec["soce"]:
        row("   Dividends paid", f"=-{div_ref}", section=S)
    row("   Securities premium, warrants and other movements in reserves",
        f"{mv(eq_codes)}-PAT_PY" + ("-OCI_PY" if bk.spec["oci"] else "") + (f"+{div_ref}" if bk.spec["soce"] else ""), section=S)
    row("   Finance costs paid", f"=-C{fin}", section=S)
    adj_lines("FINANCING")
    cff = tot("Net cash from / (used in) financing activities (C)", c0, r - 1)
    bk.name("CFF_CY", f"CFS!$C${cff}")
    bk.name("CFF_PY", f"CFS!$D${cff}")
    r += 1
    net = row("Net increase / (decrease) in cash and cash equivalents (A+B+C)", f"=C{cfo}+C{cfi}+C{cff}", bold=True, py=False)
    ws[f"D{net}"] = f"=D{cfo}+D{cfi}+D{cff}"
    ws[f"D{net}"].number_format, ws[f"D{net}"].font = AMT, BOLD
    op_c = row("Cash and cash equivalents at the beginning of the year", f"=({_sumifs(cash_codes, 'TB_PY')})/Divisor", py=False)
    ref = bk.py_input("Cash flow - Cash", "Cash and cash equivalents at the beginning of the previous year", None, "cfs:opening cash")
    ws[f"D{op_c}"] = f"={ref}/Divisor"
    ws[f"D{op_c}"].number_format = AMT
    cl = row("Cash and cash equivalents at the end of the year", f"=C{net}+C{op_c}", bold=True, py=False)
    ws[f"D{cl}"] = f"=D{net}+D{op_c}"
    for col in "CD":
        ws[f"{col}{cl}"].number_format, ws[f"{col}{cl}"].font = AMT, BOLD
        ws[f"{col}{cl}"].border = Border(top=THIN, bottom=DOUBLE)
    for k, rr in (("NET", net), ("CASH_OPEN", op_c), ("CASH_CLOSE", cl)):
        bk.name(f"{k}_CY", f"CFS!$C${rr}")
        bk.name(f"{k}_PY", f"CFS!$D${rr}")
    cash_head = next((h for h in heads if h["statement"] == "BS" and any(ln["code"] in cash_codes for ln in h["lines"])), None)
    if cash_head is not None:
        r += 1
        ws.cell(row=r, column=1, value="Check: closing cash per cash flow less cash and cash equivalents note (must be 0)").font = Font(bold=True, italic=True)
        for col, yr in (("C", "CY"), ("D", "PY")):
            ws[f"{col}{r}"] = f"=ROUND({col}{cl}-({bk.face_value(cash_head, note_cells, yr)[1:]}),2)"
            ws[f"{col}{r}"].number_format = AMT
            _check_format(ws, f"{col}{r}", quiet=not bk.st["fills"], tol=True)
        bk.cfs_check = r
    r += 1
    ws.cell(row=r, column=1, value="Non-cash transactions and reclassifications are listed on CFS_Adjustments; the previous-year column "
                                   "is carried from last year's audited cash flow (PY_Inputs).").font = Font(italic=True, color="555555")
    bk.footer(ws, r)


# ------------------------------------------------------------------------------------------------- entry point
def build_linked_workbook(eng_id, path, units="crore", company=None, py_inputs=None, style="big4", style_overrides=None,
                          policies=None, include_cfs=None):
    """`company` overrides Company_Info cells by name (CFO_NAME, DIR1_DESIG, CHECK_TOL...); `py_inputs` maps PY_Inputs
    keys ("soce:<component>", "cfs:<section>:<line label or its start>", "cfs:opening cash") to (amount in rupees, source).
    `style` is a preset (big4, classic_gas, minimal) or a dict {preset, font, font_size, gridlines, borders};
    `style_overrides` carries the same options and wins over the preset. `policies` fills Note 2 (see POLICY_TITLES).
    `include_cfs` None follows the client master's cfs_mode (statements.cfs_policy): the CFS and CFS_Adjustments sheets are
    left out when it resolves to off; True/False forces it (the CFS still needs a prior-year column)."""
    st = resolve_style(style, style_overrides)
    e = db.q1("SELECT * FROM engagement WHERE id=?", (eng_id,))
    if not e:
        raise ValueError("No such engagement")
    u = _units(units)
    d = _load(eng_id, e)
    if include_cfs is None:
        include_cfs = statements.cfs_policy(eng_id, e, d["has_py"])["effective"] != "off"
    include_cfs = bool(include_cfs) and d["has_py"]
    client = db.q1("SELECT name FROM client WHERE id=?", (e["client_id"],))["name"]
    bk = _Book(d, u, st)
    heads = _headings(d)
    pl_cy = sum((d["cy"].get(ln["code"], ZERO) for ln in d["lines"] if ln["statement"] in ("PL", "OCI")), ZERO)
    pl_py = sum((d["py"].get(ln["code"], ZERO) for ln in d["lines"] if ln["statement"] in ("PL", "OCI")), ZERO)
    bk._pat_nonzero = _q(pl_cy, bk.div) != 0 or _q(pl_py, bk.div) != 0
    bk.inputs, bk.used_inputs = py_inputs or {}, set()
    bk.company_info(applicability.get_facts(eng_id), client, company)
    bk.note_1_2(policies)
    note_cells = bk.notes(heads)
    _bs(bk, heads, note_cells)
    _pl(bk, heads, note_cells)
    for ws, cell, key in bk.pending:
        ws[cell] = f"={key}"
    _eps_note(bk)
    bk.py_inputs_sheet()
    if bk.spec["soce"]:
        _soce(bk, heads, note_cells)
    if include_cfs:
        _cfs(bk, heads, note_cells)
    bk.master()
    bk.mapped_tb()
    bk.adjustments()
    bk.pyws.print_area = f"A1:D{max(bk.py_row - 1, 4)}"
    _print_setup(bk.pyws)
    bk.pyws.page_setup.orientation = "landscape"
    _apply_style(bk.wb, st)
    bk.wb.calculation.fullCalcOnLoad = True
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    bk.wb.save(path)
    return {"path": path, "format": d["fmt"], "units": u, "notes": {bk.note_no[k]: t for k, (t, _) in note_cells.items()},
            "eps_note": bk.eps_no, "ledgers": len(d["rows"]), "unmapped": sum(1 for r in d["rows"] if not r["code"]),
            "has_py": d["has_py"], "cfs": include_cfs, "unused_py_inputs": sorted(set(bk.inputs) - bk.used_inputs), "style": st}


@tool("xl.linked_export", "write", "Export the statements as a linked Excel workbook (Mapped_TB -> notes -> statements, all formulas)")
def linked_export(eng_id: int, units: str = "crore", style="big4", include_cfs: bool = None, actor=None):
    from . import finish
    e = _eng_or_403(eng_id, actor)
    client = db.q1("SELECT name FROM client WHERE id=?", (e["client_id"],))["name"]
    safe = re.sub(r"[^A-Za-z0-9]+", "_", client).strip("_") or "Company"
    path = os.path.join(finish.exports_dir(eng_id), f"{safe}_FY{e['fy']}_FS_linked.xlsx")
    out = build_linked_workbook(eng_id, path, units, style=style, include_cfs=include_cfs)
    sha = finish._sha(path)
    db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
         (eng_id, "export", 0, "xlsx_linked", None, sha, actor, None, "linked workbook",
          _dt.datetime.now().isoformat(timespec="seconds")))
    return {"name": os.path.basename(path), "path": path, "sha256": sha, "bytes": os.path.getsize(path),
            "download": f"/api/download/{eng_id}/{os.path.basename(path)}", "format": out["format"], "units": out["units"],
            "notes": out["notes"], "unmapped": out["unmapped"], "style": out["style"]["preset"], "cfs": out["cfs"]}

