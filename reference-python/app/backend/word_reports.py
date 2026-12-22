"""Word (.docx) reports: the Independent Auditor's Report with Annexure A (CARO 2020) and Annexure B (internal financial
controls, s.143(3)(i)), the Board's Report and the AGM Notice, in the form an Indian practice files them.

Nothing is printed that the user has not answered: every fact the text depends on is read from the engagement facts, and a
missing one is listed in "missing". Without allow_draft the file is not written while anything is missing; with it a
DRAFT file is written and each gap shows as "[Not yet answered: ...]" so it cannot be mistaken for final text.
Figures come from the generated statements (finish.load_pack); the app never computes the report wording from a model.

Wording follows SA 700 (Revised), SA 701, SA 705 (Revised), SA 706 (Revised), SA 720 (Revised), SA 570 (Revised), CARO 2020
paragraph 3, the ICAI Guidance Note on Audit of Internal Financial Controls over Financial Reporting, s.134 of the Companies
Act 2013 with Rule 8 of the Companies (Accounts) Rules 2014, s.101-102 and s.108 with Rule 20 of the Companies (Management
and Administration) Rules 2014, and Secretarial Standard SS-2.

Structure: every report uses real Word styles (Title, Heading 1-3, toc 1-3); the Board's report carries a TOC field (Word refreshes the page
numbers on opening because settings.xml sets updateFields). Text conventions in fact values: a CARO remark starting "REPLACE:" prints instead of
the standard clause wording (the lines before the first ' | ' line become the clause, the rest a table); a line "H2: ..." / "H3: ..." in a
Board's report annexure prints as a Heading 2 / 3. (A leading '#' cannot be used: textsafe strips it.)
The opinion type, Emphasis of Matter, Other Matter, going-concern paragraph, "subject to" comment and the Board's s.134(3)(f) reply come from the
decision a person confirmed in opinion.py when there is one, otherwise from the opinion facts.
"""
import datetime as _dt
import os
import re

from . import applicability, db
from .harness import tool
from .intake import _eng_or_403
from .reports import resolve_report_profile

applicability.DEFS.update({   # beta 1: registered here (this module owns the report facts it adds)
    "highlights_py_published": (applicability.TEXT, "Board's report highlights, previous year as published / audited, one 'label: amount' per line in the "
                                                    "report's units (e.g. 'EBITDA: (2.11)'); labels: Revenue from operations, Other income, Total income, EBITDA, "
                                                    "Finance costs, Depreciation, Profit before exceptional items and tax, Exceptional items, Profit before tax, "
                                                    "Tax expense, Profit for the year, Other comprehensive income, Total comprehensive income. A line left out "
                                                    "keeps the ledger figure"),
})
applicability._GROUP["highlights_py_published"] = "Board's report"

MONTHS = ("January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December")
WEEKDAYS = ("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")
GAP = "[Not yet answered: "
DOCS = ("auditor", "board", "notice")
FILE_TITLES = {"auditor": "Independent_Auditors_Report", "board": "Boards_Report", "notice": "AGM_Notice"}
UNIT_WORDS = {"rupees": "₹", "thousands": "₹ in thousand", "lakhs": "₹ in lakh", "crores": "₹ in crore"}


# ------------------------------------------------------------------------------------------------- formatting
def fmt_date(v, weekday=False):
    """The one date format used in every report: 16 May 2026 (optionally 'Wednesday, 9 September 2026')."""
    d = v if isinstance(v, _dt.date) else _dt.date.fromisoformat(str(v))
    s = f"{d.day} {MONTHS[d.month - 1]} {d.year}"
    return f"{WEEKDAYS[d.weekday()]}, {s}" if weekday else s


def fmt_amount(x, dp=2):
    """Indian digit grouping (12,34,567.89); negatives in brackets; a dash for nil."""
    if x is None:
        return ""
    if round(float(x), dp) == 0:
        return "-"
    neg = x < 0
    whole, _, frac = f"{abs(float(x)):.{dp}f}".partition(".")
    if len(whole) > 3:
        head, groups = whole[:-3], []
        while len(head) > 2:
            groups.insert(0, head[-2:])
            head = head[:-2]
        whole = ",".join(([head] if head else []) + groups + [whole[-3:]])
    s = whole + (f".{frac}" if frac else "")
    return f"({s})" if neg else s


def fmt_money(x, units="rupees"):
    """'₹ 10.13 crore' for an amount already in the given units."""
    word = {"rupees": "", "thousands": " thousand", "lakhs": " lakh", "crores": " crore"}[units]
    return f"₹ {fmt_amount(x)}{word}"


def ordinal(n):
    n = int(n)
    suf = "th" if 10 <= n % 100 <= 20 else {1: "st", 2: "nd", 3: "rd"}.get(n % 10, "th")
    return f"{n}{suf}"


NUMBER_WORDS = ("zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve")


def roman(n):
    out = ""
    for v, s in ((10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")):
        while n >= v:
            out, n = out + s, n - v
    return out


def firm_display(name):
    """'SRSV & Associates, Chartered Accountants' -> 'SRSV & Associates' (the block prints 'Chartered Accountants' once)."""
    return re.sub(r"[,\s]*\(?\s*chartered\s+accountants?\s*\)?\s*$", "", str(name), flags=re.I).strip()


def blocks(text):
    """Split a multi-item text fact into items: blocks separated by a line '---'; without one, each line is an item."""
    t = str(text or "").strip()
    if not t:
        return []
    if re.search(r"(?m)^\s*-{3,}\s*$", t):
        return [b.strip() for b in re.split(r"(?m)^\s*-{3,}\s*$", t) if b.strip()]
    ls = [x.strip() for x in t.splitlines() if x.strip()]
    if len(ls) > 1 and re.match(r"(?i)^(special|ordinary)\s+resolution\s*:?$", ls[1]):
        return [t]
    return ls


def lines(text):
    return [x.strip() for x in str(text or "").splitlines() if x.strip()]


# ------------------------------------------------------------------------------------------------- facts reader
class Facts:
    def __init__(self, eng_id, actor):
        self.e = _eng_or_403(eng_id, actor)
        self.eng_id = eng_id
        self.f = applicability.get_facts(eng_id)
        self.dec = {d["name"]: d for d in applicability.decide(self.e, self.f)}
        cl = db.q1("SELECT * FROM client WHERE id=?", (self.e["client_id"],))
        self.company = cl["name"]
        eng_with_cl = dict(self.e)
        if cl and "date_of_incorporation" in cl.keys() and cl["date_of_incorporation"] and not eng_with_cl.get("date_of_incorporation"):
            eng_with_cl["date_of_incorporation"] = cl["date_of_incorporation"]
        self.profile = resolve_report_profile(eng_with_cl, self.f, self.dec)
        self.missing = []
        self.draft_count = 0
        y = int(self.e["fy"][:4]) + 1
        self.fy_end = _dt.date(y, 3, 31)
        self.fy_label, self.py_label = f"{y - 1}-{str(y)[2:]}", f"{y - 2}-{str(y - 1)[2:]}"

    @property
    def decision(self):
        """The opinion decision a person confirmed (opinion.py), or None; when present it replaces the opinion facts below."""
        if not hasattr(self, "_decision"):
            from . import opinion
            self._decision = opinion.get_decision(self.eng_id)
        return self._decision

    def opinion_type(self):
        return self.decision["opinion"] if self.decision else self.need("opinion_type")

    def _gaps(self, ls):
        """A placeholder left in the confirmed decision's text (e.g. the going-concern note number) keeps the report a draft."""
        for x in ls:
            for m in re.finditer(r"\[Not yet answered: ([^\]]*)\]", x):
                self.missing.append(m.group(1))
        return ls

    def basis_lines(self):
        if self.decision:
            return self._gaps(lines(self.decision.get("basis")) or [self.gap("Basis for the modified opinion (SA 705): state it in the confirmed opinion decision")])
        return lines(self.need("opinion_basis", "required for a modified opinion"))

    def gc_lines(self):
        return self._gaps(lines(self.decision.get("gc_para") if self.decision else self.v("going_concern_uncertainty")))

    def eom_lines(self):
        return self._gaps(lines("\n".join(self.decision.get("eom") or [])) if self.decision else lines(self.v("emphasis_of_matter")))

    def om_lines(self):
        return self._gaps(lines("\n".join(self.decision.get("om") or [])) if self.decision else lines(self.v("other_matter")))

    def mild_clause(self):
        """', subject to ...' inserted in the opinion paragraph when the person confirmed a mild comment (SA 705 has no 'subject to' opinion: opinion.py warns)."""
        t = (self.decision or {}).get("mild_comment", "").strip().rstrip(".")
        if not t:
            return ""
        return ", " + (t if re.match(r"(?i)^(subject to|except|but|with|save)\b", t) else "subject to " + t)

    @property
    def is_first_year(self):
        return self.profile["is_first_year"]

    def first_year_note(self):
        doi = self.profile.get("date_of_incorporation")
        when = f" on {fmt_date(doi)}" if doi else ""
        return (f"This being the first financial year of the {self.profile['entity_noun']} since its "
                f"{self.profile['incorporation_term']}{when}, no comparative figures for the previous year are presented.")

    def has(self, k):
        return k in self.f

    def v(self, k, default=None):
        return self.f[k]["value"] if k in self.f else default

    def need(self, k, why=""):
        """The value, or a recorded gap (and the gap marker for a draft)."""
        if k in self.f:
            return self.f[k]["value"]
        lab = applicability.DEFS[k][1]
        self.missing.append(lab + (f" ({why})" if why else ""))
        return GAP + lab + "]"

    def gap(self, label):
        self.missing.append(label)
        return GAP + label + "]"

    def date(self, k, weekday=False):
        x = self.need(k)
        return x if str(x).startswith(GAP) else fmt_date(x, weekday)

    def status(self, k):
        x = self.need(k)
        return (None, x) if isinstance(x, str) else (x["status"], x.get("remark") or "")

    def decided(self, name, label):
        r = self.dec[name]["result"]
        if r is None:
            self.missing.append(f"Decision needed: {label} (missing facts: {', '.join(self.dec[name]['missing'])})")
        return r

    @property
    def listed(self):
        return self.v("is_listed") is True

    @property
    def public(self):
        return self.v("is_public") is True


def _pack(F):
    """Statements and unit label from the generated statements; a gap when they are not current."""
    from . import finish
    try:
        pk = finish.load_pack(F.eng_id)
    except ValueError as ex:
        F.missing.append(f"Current statements: {ex}")
        return None
    pk["units_key"] = {v: k for k, v in finish.UNIT_LABEL.items()}.get(pk["units"], "rupees")
    return pk


def _line(pk, *labels):
    if not pk:
        return None, None
    for lab in labels:
        for rows in pk["statements"].values():
            for r in rows:
                if r["label"] == lab and r["amount"] is not None:
                    return r["amount"], r["py_amount"]
    return None, None


# ------------------------------------------------------------------------------------------------- docx builder
class Doc:
    def __init__(self, company, draft_count=0):
        from docx import Document
        from docx.enum.text import WD_ALIGN_PARAGRAPH
        from docx.oxml.ns import qn
        from docx.shared import Cm, Pt
        self.Pt, self.Cm, self.qn, self.AL = Pt, Cm, qn, WD_ALIGN_PARAGRAPH
        self.d = Document()
        sec = self.d.sections[0]
        sec.page_height, sec.page_width = Cm(29.7), Cm(21.0)
        for side in ("left_margin", "right_margin", "top_margin", "bottom_margin"):
            setattr(sec, side, Cm(2.54))
        st = self.d.styles["Normal"]
        st.font.name, st.font.size = "Cambria", Pt(11)
        st.element.rPr.rFonts.set(qn("w:eastAsia"), "Cambria")
        pf = st.paragraph_format
        pf.line_spacing, pf.space_after, pf.space_before, pf.alignment = 1.15, Pt(6), Pt(0), WD_ALIGN_PARAGRAPH.JUSTIFY
        self.headings = []
        self._toc_anchor = None
        self._style_setup()
        hp = sec.header.paragraphs[0]
        hp.alignment = WD_ALIGN_PARAGRAPH.CENTER
        r = hp.add_run(company.upper())
        r.bold, r.font.size = True, Pt(9)
        if draft_count:
            r2 = hp.add_run(f"\nDRAFT: {draft_count} matter(s) not yet answered")
            r2.bold, r2.font.size = True, Pt(9)
        fp = sec.footer.paragraphs[0]
        fp.alignment = WD_ALIGN_PARAGRAPH.CENTER
        for part in ("Page ", "PAGE", " of ", "NUMPAGES"):
            if part.isupper():
                self._field(fp, part)
            else:
                fp.add_run(part).font.size = Pt(9)

    def _style_setup(self):
        """Real Word styles (Title, Heading 1-3, TOC 1-3) in the report face; the python-docx template's theme fonts and blue are removed."""
        from docx.enum.style import WD_STYLE_TYPE
        from docx.enum.text import WD_TAB_ALIGNMENT, WD_TAB_LEADER
        from docx.oxml import OxmlElement
        from docx.shared import RGBColor
        st = self.d.styles

        def face(style, size, bold=True):
            style.font.name, style.font.size, style.font.bold = "Cambria", self.Pt(size), bold
            style.font.italic = False
            style.font.color.rgb = RGBColor(0, 0, 0)
            rf = style.element.get_or_add_rPr().get_or_add_rFonts()
            for a in ("w:asciiTheme", "w:hAnsiTheme", "w:eastAsiaTheme", "w:cstheme"):
                if rf.get(self.qn(a)) is not None:
                    del rf.attrib[self.qn(a)]
            rf.set(self.qn("w:ascii"), "Cambria")
            rf.set(self.qn("w:hAnsi"), "Cambria")
            rf.set(self.qn("w:eastAsia"), "Cambria")
            rf.set(self.qn("w:cs"), "Cambria")
        t = st["Title"]
        face(t, 13)
        t.paragraph_format.alignment = self.AL.CENTER
        t.paragraph_format.space_before, t.paragraph_format.space_after = self.Pt(0), self.Pt(6)
        ppr = t.element.get_or_add_pPr()
        for b in ppr.findall(self.qn("w:pBdr")):
            ppr.remove(b)
        for lvl, size, before in ((1, 11, 10), (2, 11, 8), (3, 11, 6)):
            h = st[f"Heading {lvl}"]
            face(h, size)
            h.font.italic = lvl == 3
            pf = h.paragraph_format
            pf.alignment, pf.space_before, pf.space_after, pf.keep_with_next = self.AL.LEFT, self.Pt(before), self.Pt(4), True
            pf.left_indent = None
        for lvl in (1, 2, 3):
            name = f"toc {lvl}"
            try:
                ts = st[name]
            except KeyError:
                ts = st.add_style(name, WD_STYLE_TYPE.PARAGRAPH)
                ts.element.set(self.qn("w:styleId"), f"TOC{lvl}")
                ts.base_style = st["Normal"]
            ts.font.name, ts.font.size = "Cambria", self.Pt(10)
            ts.paragraph_format.left_indent = self.Cm(0.6 * (lvl - 1))
            ts.paragraph_format.space_after = self.Pt(2)
            ts.paragraph_format.alignment = self.AL.LEFT
            ts.paragraph_format.tab_stops.add_tab_stop(self.Cm(15.9), WD_TAB_ALIGNMENT.RIGHT, WD_TAB_LEADER.DOTS)
        settings = self.d.settings.element
        if settings.find(self.qn("w:updateFields")) is None:
            uf = OxmlElement("w:updateFields")
            uf.set(self.qn("w:val"), "true")
            settings.append(uf)

    def toc(self, title="Contents"):
        """Reserve the place of the table of contents; save() fills it from the headings and Word refreshes the page numbers on opening."""
        p = self.d.add_paragraph()
        p.alignment = self.AL.CENTER
        self._runs(p, title.upper(), bold=True)
        self._toc_anchor = self.d.add_paragraph()

    def _fill_toc(self):
        from docx.oxml import OxmlElement
        anchor = self._toc_anchor
        if anchor is None or not self.headings:
            return
        parent = anchor._p.getparent()
        paras = []
        for i, (lvl, text) in enumerate(self.headings):
            p = self.d.add_paragraph(style=f"toc {lvl}")
            r = p.add_run()
            if i == 0:
                for kind, code in (("begin", None), (None, 'TOC \\o "1-3" \\h \\z \\u'), ("separate", None)):
                    if kind:
                        el = OxmlElement("w:fldChar")
                        el.set(self.qn("w:fldCharType"), kind)
                    else:
                        el = OxmlElement("w:instrText")
                        el.set(self.qn("xml:space"), "preserve")
                        el.text = f" {code} "
                    r._r.append(el)
            p.add_run(text)
            if i == len(self.headings) - 1:
                r2 = p.add_run()
                el = OxmlElement("w:fldChar")
                el.set(self.qn("w:fldCharType"), "end")
                r2._r.append(el)
            paras.append(p)
        for p in paras:
            anchor._p.addprevious(p._p)
        parent.remove(anchor._p)
        self._toc_anchor = None

    def _field(self, p, code):
        from docx.oxml import OxmlElement
        r = p.add_run()
        r.font.size = self.Pt(9)
        for kind, text in (("begin", None), (None, code), ("separate", None), (None, "1"), ("end", None)):
            if kind:
                el = OxmlElement("w:fldChar")
                el.set(self.qn("w:fldCharType"), kind)
            elif text == code:
                el = OxmlElement("w:instrText")
                el.set(self.qn("xml:space"), "preserve")
                el.text = f" {code} "
            else:
                el = OxmlElement("w:t")
                el.text = text
            r._r.append(el)

    def _runs(self, p, text, bold=False, italic=False, size=None):
        for i, part in enumerate(re.split(r"(\*\*.+?\*\*)", str(text))):
            if not part:
                continue
            b = part.startswith("**") and part.endswith("**")
            r = p.add_run(part[2:-2] if b else part)
            r.bold, r.italic = bold or b, italic
            if size:
                r.font.size = self.Pt(size)
            if GAP in part:
                from docx.enum.text import WD_COLOR_INDEX
                r.font.highlight_color = WD_COLOR_INDEX.YELLOW
        return p

    def title(self, text, size=13, space_before=0, heading=False):
        """The document title (style Title); heading=True makes it a centred Heading 1 (annexure and statement titles)."""
        p = self.d.add_paragraph(style="Heading 1" if heading else "Title")
        p.alignment = self.AL.CENTER
        p.paragraph_format.space_before = self.Pt(space_before)
        p.paragraph_format.keep_with_next = True
        caps = re.sub(r"(?<![A-Z\d])(\d+)(ST|ND|RD|TH)(?![A-Z])", lambda m: m.group(1) + m.group(2).lower(), text.upper())
        if heading:
            self.headings.append((1, caps))
        return self._runs(p, caps, bold=True, size=size if not heading else None)

    def centre(self, text, bold=False, italic=False):
        p = self.d.add_paragraph()
        p.alignment = self.AL.CENTER
        return self._runs(p, text, bold=bold, italic=italic)

    def _heading(self, level, text, number=None, upper=False):
        p = self.d.add_paragraph(style=f"Heading {level}")
        if number is not None:
            p.paragraph_format.left_indent = self.Cm(0.9)
            p.paragraph_format.first_line_indent = self.Cm(-0.9)
            text = f"{number}.\t{text}"
        text = text.upper() if upper else text
        self.headings.append((level, text.replace("\t", " ")))
        return self._runs(p, text, bold=True)

    def heading(self, text, number=None):
        return self._heading(1, text, number, upper=True)

    def sub(self, text):
        return self._heading(2, text)

    def sub3(self, text):
        return self._heading(3, text)

    def para(self, text, indent=0.0, bold=False, italic=False, align=None):
        p = self.d.add_paragraph()
        if indent:
            p.paragraph_format.left_indent = self.Cm(indent)
        if align == "center":
            p.alignment = self.AL.CENTER
        elif align == "left":
            p.alignment = self.AL.LEFT
        return self._runs(p, text, bold=bold, italic=italic)

    def item(self, label, text, level=0, bold=False):
        """Numbered paragraph with a hanging indent: '(a)<tab>text'."""
        p = self.d.add_paragraph()
        step = 0.9
        p.paragraph_format.left_indent = self.Cm(step * (level + 1))
        p.paragraph_format.first_line_indent = self.Cm(-step)
        p.paragraph_format.tab_stops.add_tab_stop(self.Cm(step * (level + 1)))
        self._runs(p, f"{label}\t", bold=bold)
        return self._runs(p, text)

    def bullet(self, text, level=0):
        return self.item("•", text, level)

    def table(self, header, rows, widths=None, numeric=(), first_bold=False, total_rows=()):
        from docx.enum.table import WD_TABLE_ALIGNMENT
        from docx.oxml import OxmlElement
        t = self.d.add_table(rows=1, cols=len(header))
        t.style = "Table Grid"
        t.alignment = WD_TABLE_ALIGNMENT.CENTER
        for i, h in enumerate(header):
            c = t.rows[0].cells[i]
            c.text = ""
            p = c.paragraphs[0]
            p.alignment = self.AL.RIGHT if i in numeric else self.AL.CENTER
            self._runs(p, h, bold=True, size=10)
            shd = OxmlElement("w:shd")
            shd.set(self.qn("w:val"), "clear")
            shd.set(self.qn("w:color"), "auto")
            shd.set(self.qn("w:fill"), "D9D9D9")
            c._tc.get_or_add_tcPr().append(shd)
        trh = t.rows[0]._tr.get_or_add_trPr()
        th = OxmlElement("w:tblHeader")
        th.set(self.qn("w:val"), "true")
        trh.append(th)
        for ri, row in enumerate(rows):
            cells = t.add_row().cells
            for i, val in enumerate(row):
                cells[i].text = ""
                parts = str(val).split("\n")
                for j, part in enumerate(parts):
                    p = cells[i].paragraphs[0] if j == 0 else cells[i].add_paragraph()
                    p.paragraph_format.space_after = self.Pt(2)
                    p.alignment = self.AL.RIGHT if i in numeric else self.AL.LEFT
                    self._runs(p, part, bold=(first_bold and i == 0 and j == 0) or ri in total_rows, size=10)
        if widths:
            for row in t.rows:
                for i, w in enumerate(widths):
                    row.cells[i].width = self.Cm(w)
        self.d.add_paragraph().paragraph_format.space_after = self.Pt(2)
        return t

    def signature(self, right, left):
        """Borderless two-column block: Place / Date on the left, signatory on the right."""
        t = self.d.add_table(rows=1, cols=2)
        t.autofit = True
        lc, rc = t.rows[0].cells
        for cell, rows, align in ((lc, left, self.AL.LEFT), (rc, right, self.AL.LEFT)):
            cell.text = ""
            for i, (txt, bold) in enumerate(rows):
                p = cell.paragraphs[0] if i == 0 else cell.add_paragraph()
                p.alignment = align
                p.paragraph_format.space_after = self.Pt(0)
                p.paragraph_format.keep_with_next = True
                self._runs(p, txt, bold=bold)
        lc.width, rc.width = self.Cm(7.5), self.Cm(8.5)
        from docx.enum.table import WD_CELL_VERTICAL_ALIGNMENT
        lc.vertical_alignment = WD_CELL_VERTICAL_ALIGNMENT.BOTTOM
        self.d.add_paragraph()

    def page_break(self):
        from docx.enum.text import WD_BREAK
        self.d.add_paragraph().add_run().add_break(WD_BREAK.PAGE)

    def text(self):
        out = [p.text for p in self.d.paragraphs]
        for t in self.d.tables:
            for row in t.rows:
                out.append(" | ".join(c.text for c in row.cells))
        return "\n".join(out)

    def save(self, path):
        self._fill_toc()
        self.d.save(path)


def _remark_into(doc, remark, indent=0.9):
    """Remark lines print as paragraphs; each run of lines containing ' | ' prints as a bordered table whose first row is the header."""
    run = []

    def flush():
        if not run:
            return
        rows = [[c.strip() for c in x.split(" | ")] for x in run]
        width = max(len(r) for r in rows)
        rows = [r + [""] * (width - len(r)) for r in rows]
        head, body = rows[0], rows[1:]
        num = tuple(i for i in range(width) if body and all(re.fullmatch(r"[\d,().\-% :]+|nil|na|-+", (r[i] or "-").lower()) for r in body))
        doc.table(head, body or [[""] * width], numeric=num)
        run.clear()
    for x in lines(remark):
        if " | " in x:
            run.append(x)
        else:
            flush()
            doc.para(x, indent=indent)
    flush()


# ================================================================================================= AUDITOR'S REPORT
CARO_MAIN = {
    "i": "In respect of the Company's Property, Plant and Equipment and Intangible Assets:",
    "ii": "In respect of the Company's inventories and working capital limits:",
    "iii": "In respect of investments made, guarantees or security provided and loans or advances in the nature of loans granted:",
    "vii": "In respect of statutory dues:",
    "ix": "In respect of loans and other borrowings:",
    "x": "In respect of moneys raised by issue of securities:",
    "xi": "In respect of fraud and whistle-blower complaints:",
    "xiv": "In respect of internal audit:",
    "xvi": "In respect of the Reserve Bank of India Act, 1934:",
    "xx": "In respect of Corporate Social Responsibility:",
}
LEAD = "In our opinion and according to the information and explanations given to us, "
CARO_TEXT = {   # key: (affirmative, negative, default reason when not applicable)
    "caro_i_a_ppe": ("The Company has maintained proper records showing full particulars, including quantitative details and situation of Property, Plant and Equipment.",
                     "The Company does not hold any Property, Plant and Equipment and accordingly the reporting under clause 3(i)(a)(A) of the Order is not applicable.", None),
    "caro_i_a_intangibles": ("The Company has maintained proper records showing full particulars of intangible assets.",
                             "The Company does not have any intangible assets and accordingly the reporting under clause 3(i)(a)(B) of the Order is not applicable.", None),
    "caro_i_b": ("The Company has a regular programme of physical verification of its Property, Plant and Equipment under which the assets are verified in a phased manner, "
                 "which, in our opinion, is reasonable having regard to the size of the Company and the nature of its assets. In accordance with this programme, certain "
                 "Property, Plant and Equipment were verified during the year and no material discrepancies were noticed on such verification.",
                 "The Property, Plant and Equipment were physically verified by the management during the year and the following material discrepancies were noticed:", None),
    "caro_i_c": ("The title deeds of all the immovable properties (other than properties where the Company is the lessee and the lease agreements are duly executed in favour "
                 "of the lessee) disclosed in the financial statements are held in the name of the Company.",
                 "The Company does not own any immovable property (other than properties where the Company is the lessee and the lease agreements are duly executed in favour "
                 "of the lessee) and accordingly the reporting under clause 3(i)(c) of the Order is not applicable.", None),
    "caro_i_d": ("The Company has not revalued its Property, Plant and Equipment (including Right-of-Use assets) or intangible assets or both during the year.",
                 "The Company has revalued its Property, Plant and Equipment / intangible assets during the year as under:", None),
    "caro_i_e": ("No proceedings have been initiated or are pending against the Company for holding any benami property under the Prohibition of Benami Property "
                 "Transactions Act, 1988 (45 of 1988) and the rules made thereunder.",
                 "The following proceedings have been initiated or are pending against the Company for holding benami property under the Prohibition of Benami Property "
                 "Transactions Act, 1988 (45 of 1988) and the rules made thereunder:", None),
    "caro_ii_a": ("The inventory has been physically verified by the management at reasonable intervals during the year. In our opinion, the coverage and the procedure of such "
                  "verification by the management is appropriate and no discrepancies of 10% or more in the aggregate for each class of inventory were noticed.",
                  "The Company does not hold any inventory and accordingly the reporting under clause 3(ii)(a) of the Order is not applicable.", None),
    "caro_ii_b": ("The Company has been sanctioned working capital limits in excess of five crore rupees, in aggregate, from banks or financial institutions on the basis of "
                  "security of current assets during the year. The quarterly returns or statements filed by the Company with such banks or financial institutions are in "
                  "agreement with the books of account of the Company.",
                  "The Company has not been sanctioned working capital limits in excess of five crore rupees, in aggregate, from banks or financial institutions on the basis "
                  "of security of current assets at any point of time during the year and accordingly the reporting under clause 3(ii)(b) of the Order is not applicable.", None),
    "caro_iii_a": ("During the year the Company has provided loans, advances in the nature of loans, stood guarantee or provided security as under:",
                   "During the year the Company has not provided any loans or advances in the nature of loans, or stood guarantee, or provided security to any company, firm, "
                   "limited liability partnership or any other party and accordingly the reporting under clause 3(iii)(a) of the Order is not applicable.", None),
    "caro_iii_b": ("The terms and conditions of the grant of all loans and advances in the nature of loans are not prejudicial to the Company's interest.",
                   "The Company has not made any investments, provided guarantees or security, or granted loans or advances in the nature of loans during the year and "
                   "accordingly the reporting under clause 3(iii)(b) of the Order is not applicable.", None),
    "caro_iii_c": ("In respect of loans and advances in the nature of loans, the schedule of repayment of principal and payment of interest has been stipulated and the "
                   "repayments or receipts are regular.",
                   "The Company has not granted any loans or advances in the nature of loans and accordingly the reporting under clause 3(iii)(c) of the Order is not applicable.", None),
    "caro_iii_d": ("There is no amount overdue for more than ninety days in respect of loans and advances in the nature of loans granted by the Company.",
                   "The Company has not granted any loans or advances in the nature of loans and accordingly the reporting under clause 3(iii)(d) of the Order is not applicable.", None),
    "caro_iii_e": ("No loan or advance in the nature of loan granted which has fallen due during the year has been renewed or extended, and no fresh loans have been granted "
                   "to settle the overdues of existing loans given to the same parties.",
                   "The Company has not granted any loans or advances in the nature of loans and accordingly the reporting under clause 3(iii)(e) of the Order is not applicable.", None),
    "caro_iii_f": ("The Company has not granted any loans or advances in the nature of loans either repayable on demand or without specifying any terms or period of repayment.",
                   "The Company has not granted any loans or advances in the nature of loans and accordingly the reporting under clause 3(iii)(f) of the Order is not applicable.", None),
    "caro_iv": ("In respect of loans, investments, guarantees and security, the Company has complied with the provisions of sections 185 and 186 of the Act, as applicable.",
                "The Company has not granted any loans, made investments or provided guarantees or security covered by sections 185 and 186 of the Act and accordingly the "
                "reporting under clause 3(iv) of the Order is not applicable.", None),
    "caro_v": ("The Company has not accepted any deposits or amounts which are deemed to be deposits within the meaning of sections 73 to 76 or any other relevant provisions "
               "of the Act and the rules made thereunder, and accordingly the reporting under clause 3(v) of the Order is not applicable.",
               "In respect of deposits accepted, or amounts deemed to be deposits, we report as under:", None),
    "caro_vi": ("We have broadly reviewed the cost records maintained by the Company pursuant to the rules made by the Central Government for the maintenance of cost records "
                "under section 148(1) of the Act and are of the opinion that, prima facie, the prescribed accounts and records have been made and maintained. We have not, "
                "however, made a detailed examination of the cost records with a view to determining whether they are accurate or complete.",
                "The Central Government has not specified the maintenance of cost records under section 148(1) of the Act for any of the products or services of the "
                "Company and accordingly the reporting under clause 3(vi) of the Order is not applicable.", None),
    "caro_vii_a": ("The Company is regular in depositing undisputed statutory dues, including Goods and Services Tax, provident fund, employees' state insurance, "
                   "income-tax, duty of customs, cess and other statutory dues applicable to it with the appropriate authorities. There were no undisputed amounts payable "
                   "in respect of such statutory dues in arrears as at the end of the year for a period of more than six months from the date they became payable.",
                   "The following undisputed statutory dues were in arrears as at the end of the year for a period of more than six months from the date they became payable:", None),
    "caro_vii_b": ("The particulars of statutory dues referred to in sub-clause (a) which have not been deposited on account of any dispute are as under:",
                   "There are no statutory dues referred to in sub-clause (a) which have not been deposited on account of any dispute.", None),
    "caro_viii": ("There were no transactions relating to previously unrecorded income that have been surrendered or disclosed as income during the year in the tax "
                  "assessments under the Income Tax Act, 1961 and accordingly the reporting under clause 3(viii) of the Order is not applicable.",
                  "The following transactions not recorded in the books of account have been surrendered or disclosed as income during the year in the tax assessments under "
                  "the Income Tax Act, 1961:", None),
    "caro_ix_a": ("The Company has not defaulted in the repayment of loans or other borrowings or in the payment of interest thereon to any lender during the year.",
                  "The Company has not taken any loans or other borrowings from any lender and accordingly the reporting under clause 3(ix)(a) of the Order is not applicable.", None),
    "caro_ix_b": ("The Company has not been declared a wilful defaulter by any bank or financial institution or government or government authority.",
                  "The Company has not taken any loans or other borrowings and accordingly the reporting under clause 3(ix)(b) of the Order is not applicable.", None),
    "caro_ix_c": ("The term loans were applied for the purposes for which the loans were obtained.",
                  "The Company has not obtained any term loans during the year and accordingly the reporting under clause 3(ix)(c) of the Order is not applicable.", None),
    "caro_ix_d": ("On an overall examination of the financial statements of the Company, no funds raised on a short-term basis have been used for long-term purposes by the Company.",
                  "The Company has not raised any funds on a short-term basis and accordingly the reporting under clause 3(ix)(d) of the Order is not applicable.", None),
    "caro_ix_e": ("On an overall examination of the financial statements of the Company, the Company has not taken any funds from any entity or person on account of or to meet "
                  "the obligations of its subsidiaries, associates or joint ventures.",
                  "The Company does not have any subsidiary, associate or joint venture and accordingly the reporting under clause 3(ix)(e) of the Order is not applicable.", None),
    "caro_ix_f": ("The Company has not raised loans during the year on the pledge of securities held in its subsidiaries, joint ventures or associate companies.",
                  "The Company does not have any subsidiary, associate or joint venture and accordingly the reporting under clause 3(ix)(f) of the Order is not applicable.", None),
    "caro_x_a": ("The moneys raised by way of initial public offer or further public offer (including debt instruments) during the year were applied for the purposes for "
                 "which they were raised.",
                 "The Company has not raised any moneys by way of initial public offer or further public offer (including debt instruments) during the year and accordingly "
                 "the reporting under clause 3(x)(a) of the Order is not applicable.", None),
    "caro_x_b": ("During the year the Company has made a preferential allotment or private placement of shares or convertible debentures (fully, partially or optionally "
                 "convertible). The requirements of sections 42 and 62 of the Act, as applicable, have been complied with and the funds raised have been used for the "
                 "purposes for which they were raised, as detailed below:",
                 "During the year the Company has not made any preferential allotment or private placement of shares or convertible debentures (fully, partially or optionally "
                 "convertible) and accordingly the reporting under clause 3(x)(b) of the Order is not applicable.", None),
    "caro_xi_a": ("No fraud by the Company and no material fraud on the Company has been noticed or reported during the year.",
                  "The following fraud by the Company / material fraud on the Company has been noticed or reported during the year:", None),
    "caro_xi_b": ("A report under sub-section (12) of section 143 of the Act in Form ADT-4, as prescribed under rule 13 of the Companies (Audit and Auditors) "
                  "Rules, 2014, was not required to be filed with the Central Government. Accordingly, the reporting under clause 3(xi)(b) of the Order is not applicable.",
                  "A report under sub-section (12) of section 143 of the Act has been filed in Form ADT-4 with the Central Government as under:", None),
    "caro_xi_c": ("As represented to us by the management, no whistle-blower complaints have been received by the Company during the year.",
                  "We have taken into consideration the whistle-blower complaints received by the Company during the year while determining the nature, timing and extent "
                  "of our audit procedures:", None),
    "caro_xii": ("The Company is a Nidhi Company and has complied with the Net Owned Funds to Deposits ratio, maintains ten per cent unencumbered term deposits, and has not "
                 "defaulted in payment of interest on deposits or repayment thereof.",
                 "The Company is a Nidhi Company; our report on clauses 3(xii)(a) to (c) of the Order is as under:", "the Company is not a Nidhi Company"),
    "caro_xiii": ("The Company is in compliance with sections 177 and 188 of the Act, where applicable, for all transactions with the related parties and the details of "
                  "related party transactions have been disclosed in the financial statements as required by the applicable accounting standards.",
                  "The Company has not entered into any transactions with related parties covered by sections 177 and 188 of the Act and accordingly the reporting under "
                  "clause 3(xiii) of the Order is not applicable.", None),
    "caro_xiv_a": ("The Company has an internal audit system commensurate with the size and nature of its business.",
                   "The Company is not required to have an internal audit system under section 138 of the Act and accordingly the reporting under clause 3(xiv)(a) of the "
                   "Order is not applicable.", None),
    "caro_xiv_b": ("We have considered the reports of the internal auditors for the period under audit issued to the Company till the date of our report.",
                   "The Company did not have an internal audit for the year and accordingly the reporting under clause 3(xiv)(b) of the Order is not applicable.", None),
    "caro_xv": ("The Company has not entered into any non-cash transactions with its directors or persons connected with its directors and accordingly the provisions of "
                "section 192 of the Act are not applicable to the Company.",
                "The Company has entered into the following non-cash transactions with directors or persons connected with them, and the provisions of section 192 of "
                "the Act have been complied with:", None),
    "caro_xvi_a": ("The Company is required to be registered under section 45-IA of the Reserve Bank of India Act, 1934 and the registration has been obtained.",
                   "The Company is not required to be registered under section 45-IA of the Reserve Bank of India Act, 1934 and accordingly the reporting under clause "
                   "3(xvi)(a) of the Order is not applicable.", None),
    "caro_xvi_b": ("The Company has not conducted any Non-Banking Financial or Housing Finance activities during the year and accordingly the reporting under clause "
                   "3(xvi)(b) of the Order is not applicable.",
                   "The Company has conducted Non-Banking Financial or Housing Finance activities during the year with a valid Certificate of Registration from the Reserve "
                   "Bank of India as per the Reserve Bank of India Act, 1934.", None),
    "caro_xvi_c": ("The Company is not a Core Investment Company (CIC) as defined in the regulations made by the Reserve Bank of India and accordingly the reporting under "
                   "clause 3(xvi)(c) of the Order is not applicable.",
                   "The Company is a Core Investment Company (CIC) as defined in the regulations made by the Reserve Bank of India, and we report as under:", None),
    "caro_xvi_d": ("According to the information and explanations provided by the management, the Group does not have any CIC as part of the Group. We have not, "
                   "however, separately evaluated whether the information provided by the management is accurate and complete. Accordingly, the reporting under "
                   "clause 3(xvi)(d) of the Order is not applicable.",
                   "The Group has the following Core Investment Companies as part of the Group:", None),
    "caro_xvii": ("The Company has not incurred cash losses in the current financial year or in the immediately preceding financial year.",
                  "In respect of cash losses we report as under:", None),
    "caro_xviii": ("There has been no resignation of the statutory auditors during the year and accordingly the reporting under clause 3(xviii) of the Order is not applicable.",
                   "There has been a resignation of the statutory auditors during the year and we have taken into consideration the issues, objections or concerns raised "
                   "by the outgoing auditors:", None),
    "caro_xix": ("On the basis of the financial ratios, ageing and expected dates of realisation of financial assets and payment of financial liabilities, other information "
                 "accompanying the financial statements, our knowledge of the Board of Directors and management plans and based on our examination of the evidence "
                 "supporting the assumptions, nothing has come to our attention which causes us to believe that any material uncertainty exists as on the date of the "
                 "audit report that the Company is not capable of meeting its liabilities existing at the date of the Balance Sheet as and when they fall due within a "
                 "period of one year from the Balance Sheet date. We, however, state that this is not an assurance as to the future viability of the Company. We further "
                 "state that our reporting is based on the facts up to the date of the audit report and we neither give any guarantee nor any assurance that all "
                 "liabilities falling due within a period of one year from the Balance Sheet date will get discharged by the Company as and when they fall due.",
                 "In respect of the Company's capability of meeting its liabilities within one year of the Balance Sheet date we report as under:", None),
    "caro_xx_a": ("In respect of other than ongoing projects, the Company has transferred the unspent amount to a Fund specified in Schedule VII to the Act within a period "
                  "of six months of the expiry of the financial year in compliance with the second proviso to sub-section (5) of section 135 of the Act.",
                  "There is no unspent amount under sub-section (5) of section 135 of the Act in respect of other than ongoing projects and accordingly the reporting "
                  "under clause 3(xx)(a) of the Order is not applicable.", "the provisions of section 135 of the Act are not applicable to the Company"),
    "caro_xx_b": ("The amount remaining unspent under sub-section (5) of section 135 of the Act pursuant to ongoing projects has been transferred to a special account in "
                  "compliance with the provisions of sub-section (6) of section 135 of the Act.",
                  "There is no unspent amount under sub-section (5) of section 135 of the Act pursuant to ongoing projects and accordingly the reporting under clause "
                  "3(xx)(b) of the Order is not applicable.", "the provisions of section 135 of the Act are not applicable to the Company"),
    "caro_xxi": ("There have been no qualifications or adverse remarks by the respective auditors in the Companies (Auditor's Report) Order reports of the companies "
                 "included in the consolidated financial statements.",
                 "The qualifications or adverse remarks by the respective auditors in the CARO reports of the companies included in the consolidated financial "
                 "statements are as under:", "the reporting under clause 3(xxi) of the Order is applicable only to consolidated financial statements"),
}


def _split_ref(ref):
    """'i(a)(A)' -> ('i', ['a', 'A'])"""
    main = ref.split("(")[0]
    return main, re.findall(r"\(([^)]+)\)", ref)


def _caro_annexure(doc, F, fsname):
    doc.page_break()
    doc.title("Annexure A to the Independent Auditor's Report", heading=True)
    doc.centre(f"(Referred to in paragraph 1 under 'Report on Other Legal and Regulatory Requirements' section of our report to the Members of "
               f"{F.company} of even date on the {fsname} for the year ended {fmt_date(F.fy_end)})", italic=True)
    doc.para("To the best of our information and according to the explanations provided to us by the Company and the books of account and records examined by us "
             "in the normal course of audit, we state that:")
    seen_main, seen_sub = None, None
    for key, ref, _lab, _need in applicability.CARO_ITEMS:
        main, subs = _split_ref(ref)
        st, remark = F.status(key)
        aff, neg, na = CARO_TEXT[key]
        replacing = st in ("affirmative", "negative") and remark.startswith("REPLACE:")
        if replacing:
            rl = lines(remark[len("REPLACE:"):])
            cut = next((i for i, x in enumerate(rl) if " | " in x), len(rl))
            aff = neg = " ".join(rl[:cut])
            remark = "\n".join(rl[cut:])
        if st is None:
            body = remark
        elif st == "affirmative":
            body = aff
        elif st == "negative":
            body = neg
        elif st == "not_applicable":
            reason = remark or na
            if not reason:
                body = F.gap(f"CARO {applicability.caro_ref(ref)}: reason it is not applicable")
            else:
                reason = reason.rstrip(".")
                body = f"{LEAD}{reason[0].lower() + reason[1:] if not reason[:2].isupper() else reason}. Accordingly, the reporting under clause {applicability.caro_ref(ref)} of the Order is not applicable."
            remark = ""
        else:
            body, remark = remark, ""
        label_main = f"({main})"
        if main != seen_main:
            seen_main, seen_sub = main, None
            if not subs:
                doc.item(label_main, body, 0)
                if remark and st in ("affirmative", "negative"):
                    _remark_into(doc, remark, 0.9)
                continue
            doc.item(label_main, CARO_MAIN.get(main, ""), 0)
        if len(subs) == 2:
            if subs[0] != seen_sub:
                doc.item(f"({subs[0]})", "", 1)
            doc.item(f"({subs[1]})", body, 2)
        else:
            doc.item(f"({subs[0]})", body, 1)
        seen_sub = subs[0]
        if remark and st in ("affirmative", "negative"):
            _remark_into(doc, remark, 1.8)


def _auditor_signature(doc, F):
    firm = firm_display(F.need("firm_name"))
    doc.signature([(f"For {firm}", True), ("Chartered Accountants", False), (f"Firm Registration No. {F.need('firm_frn')}", False), ("", False), ("", False),
                   (str(F.need("partner_name")), True), ("Partner", False), (f"Membership No. {F.need('membership_no')}", False), (f"UDIN: {F.need('udin')}", False)],
                  [(f"Place: {F.need('place')}", False), (f"Date: {F.date('report_date')}", False)])


PUBLISHED_KEYS = (("rev", "revenue from operations"), ("oi", "other income"), ("ti", "total income"), ("ebitda", "ebitda"),
                  ("fc", "finance costs"), ("da", "depreciation"), ("pbe", "profit before exceptional"), ("exc", "exceptional items"),
                  ("pbt", "profit before tax"), ("tax", "tax expense"), ("pat", "profit for the year"), ("oci", "other comprehensive income"),
                  ("tci", "total comprehensive income"))


def _published_py(F):
    """Previous-year highlights as printed in the audited / published statements (one 'label: value' per line, in the report's units);
    the Board's report prints these in place of the figures derived from the ledger when the two differ by rounding. A line that does
    not read as 'label: number' is ignored."""
    out = {}
    for ln in lines(F.v("highlights_py_published")):
        lab, sep, val = ln.partition(":")
        val = val.strip().replace(",", "")
        m = re.fullmatch(r"\(?-?\d+(?:\.\d+)?\)?", val) if sep else None
        if not m:
            continue
        num = float(val.strip("()").lstrip("-"))
        num = -num if val.startswith("(") or val.startswith("-") else num
        for key, start in PUBLISHED_KEYS:
            if lab.strip().lower().startswith(start):
                out[key] = num
                break
    return out


def _kams(F):
    raw = str(F.v("key_audit_matters") or "").strip()
    if raw.lower() in ("none", "nil"):
        return []
    out = []
    for b in [x.strip() for x in re.split(r"(?m)^\s*-{3,}\s*$", raw) if x.strip()]:
        if "||" not in b:
            out.append((b, F.gap("How the audit addressed the key audit matter (add '||' and the response)")))
        else:
            m, h = b.split("||", 1)
            out.append((m.strip(), h.strip()))
    return out


def _build_auditor_nce(F, pk):
    """Independent Auditor's Report (.docx) for LLP, Partnership, Proprietorship, AOP/BOI, Trust and NPO."""
    op = F.opinion_type()
    op = op if op in ("unmodified", "qualified", "adverse", "disclaimer") else "unmodified"
    opword = {"unmodified": "", "qualified": "Qualified ", "adverse": "Adverse ", "disclaimer": "Disclaimer of "}[op]
    stm = set(pk["statements"]) if pk else set()
    pl_name = F.profile["pl_title"]
    comp = [f"the Balance Sheet as at {fmt_date(F.fy_end)}", f"the {pl_name}"] + (["the Cash Flow Statement"] if "CF" in stm else [])
    comp_txt = ", ".join(comp[:-1]) + " and " + comp[-1] if len(comp) > 1 else comp[0]
    who = F.profile["addressee"]
    noun = F.profile["entity_noun"]
    doc = Doc(F.company, F.draft_count)
    doc.title("Independent Auditor's Report")
    doc.centre(f"To the {who} of {F.company}", bold=True)
    doc.heading("Report on the Audit of the Financial Statements")
    doc.sub(f"{opword}Opinion")
    if op == "disclaimer":
        doc.para(f"We were engaged to audit the accompanying financial statements of {F.company} (\"the {noun}\"), which comprise {comp_txt} for the year then ended, "
                 f"and notes to the financial statements, including a summary of significant accounting policies and other explanatory information.")
        doc.para(f"We do not express an opinion on the accompanying financial statements of the {noun}. Because of the significance of the matter described in the "
                 f"Basis for Disclaimer of Opinion section of our report, we have not been able to obtain sufficient appropriate audit evidence to provide a basis for an audit opinion.")
    else:
        doc.para(f"We have audited the accompanying financial statements of {F.company} (\"the {noun}\"), which comprise {comp_txt} for the year then ended, "
                 f"and notes to the financial statements, including a summary of significant accounting policies and other explanatory information.")
        frame = f"in accordance with {F.profile['framework_label']} and the Accounting Standards issued by the Institute of Chartered Accountants of India (ICAI), to the extent applicable"
        if op == "unmodified":
            doc.para(f"In our opinion and to the best of our information and according to the explanations given to us, the aforesaid financial statements give a true and fair view "
                     f"in conformity with the {frame}{F.mild_clause()}, of the state of affairs of the {noun} as at {fmt_date(F.fy_end)}, its surplus / profit or deficit / loss"
                     + (" and its cash flows" if "CF" in stm else "") + " for the year ended on that date.")
        elif op == "qualified":
            doc.para(f"In our opinion and to the best of our information and according to the explanations given to us, except for the effects of the matter described in the "
                     f"Basis for Qualified Opinion section of our report, the aforesaid financial statements give a true and fair view in conformity with the {frame}{F.mild_clause()}, "
                     f"of the state of affairs of the {noun} as at {fmt_date(F.fy_end)}.")
        else:
            doc.para(f"In our opinion and to the best of our information and according to the explanations given to us, because of the significance of the matter discussed in the "
                     f"Basis for Adverse Opinion section of our report, the aforesaid financial statements do not give a true and fair view in conformity with the {frame}.")
    doc.sub(f"Basis for {opword}Opinion")
    if op != "unmodified":
        for x in F.basis_lines():
            doc.para(x)
    if op == "disclaimer":
        doc.para("We are independent of the entity in accordance with the Code of Ethics issued by the Institute of Chartered Accountants of India (\"ICAI\") "
                 "and we have fulfilled our other ethical responsibilities in accordance with these requirements and the ICAI's Code of Ethics.")
    else:
        doc.para(f"We conducted our audit in accordance with the Standards on Auditing (SAs) issued by the ICAI. Our responsibilities under those Standards are further described "
                 f"in the Auditor's Responsibilities for the Audit of the Financial Statements section of our report. We are independent of the {noun} in accordance with the "
                 f"Code of Ethics issued by the ICAI together with the ethical requirements that are relevant to our audit of the financial statements under {F.profile['governing_law']}, "
                 f"and we have fulfilled our other ethical responsibilities in accordance with these requirements and the ICAI's Code of Ethics. We believe that the audit evidence "
                 f"we have obtained is sufficient and appropriate to provide a basis for our {opword.lower()}opinion.")
    if F.gc_lines():
        doc.sub("Material Uncertainty Related to Going Concern")
        for x in F.gc_lines():
            doc.para(x)
        doc.para("Our opinion is not modified in respect of this matter.")
    if F.eom_lines():
        doc.sub("Emphasis of Matter")
        for x in F.eom_lines():
            doc.para(x)
        doc.para("Our opinion is not modified in respect of this matter.")
    if F.is_first_year:
        doc.sub("Other Matter")
        doc.para(F.first_year_note())
    doc.sub(f"Responsibilities of {who} for the Financial Statements")
    doc.para(f"The {who} of the {noun} are responsible for the preparation and fair presentation of these financial statements in accordance with {F.profile['framework_label']}, "
             f"and for such internal control as the {who} determine is necessary to enable the preparation of financial statements that are free from material misstatement, "
             f"whether due to fraud or error.")
    doc.sub("Auditor's Responsibilities for the Audit of the Financial Statements")
    doc.para("Our objectives are to obtain reasonable assurance about whether the financial statements as a whole are free from material misstatement, whether due to fraud or error, "
             "and to issue an auditor's report that includes our opinion. Reasonable assurance is a high level of assurance, but is not a guarantee that an audit conducted in accordance "
             "with SAs will always detect a material misstatement when it exists.")
    doc.heading("Report on Other Legal and Regulatory Requirements")
    aud = F.dec.get("audit_required")
    if aud and aud.get("why"):
        doc.para(f"Audit requirement: {aud['why']}.")
    if F.profile["is_llp"]:
        doc.para("As required by Rule 24 of the Limited Liability Partnership Rules, 2009 read with the Limited Liability Partnership Act, 2008, we report that we have obtained all "
                 "the information and explanations which to the best of our knowledge and belief were necessary for the purposes of our audit, and in our opinion proper books of account "
                 "have been kept by the LLP so far as appears from our examination of those books and the Balance Sheet and Statement of Income and Expenditure dealt with by this report "
                 "are in agreement with the books of account.")
    else:
        doc.para(f"We have obtained all the information and explanations which to the best of our knowledge and belief were necessary for the purposes of our audit. "
                 f"In our opinion, proper books of account have been kept by the {noun} so far as appears from our examination of those books, and the financial statements "
                 f"dealt with by this report are in agreement with the books of account.")
    _auditor_signature(doc, F)
    return doc


def build_auditor(F):
    pk = _pack(F)
    if F.e["our_role"] not in ("AUDIT", "AUDIT_WITH_DRAFTING"):
        raise ValueError("The auditor's report is for engagements where our role includes audit")
    if not F.profile["is_company"]:
        return _build_auditor_nce(F, pk)
    standalone = F.v("report_on_standalone") is True
    fsname = "Standalone Financial Statements" if standalone else "Financial Statements"
    fsl = fsname.lower() if not standalone else "standalone financial statements"
    ind_as = F.profile["accounting_framework"] == "IND_AS"
    op = F.opinion_type()
    op = op if op in ("unmodified", "qualified", "adverse", "disclaimer") else "unmodified"
    opword = {"unmodified": "", "qualified": "Qualified ", "adverse": "Adverse ", "disclaimer": "Disclaimer of "}[op]
    stm = set(pk["statements"]) if pk else set()
    pat, _ = _line(pk, "Profit for the year", "Profit/(Loss) for the year", "Profit / (Loss) for the year")
    tci, _ = _line(pk, "Total comprehensive income for the year")
    loss = pat is not None and pat < 0
    pl_title = f"the {F.profile['pl_title']}" + (" (including Other Comprehensive Income)" if "OCI" in stm else "")
    comp = ([f"the Balance Sheet as at {fmt_date(F.fy_end)}", pl_title]
            + (["the Statement of Changes in Equity"] if "SOCE" in stm else []) + (["the Statement of Cash Flows"] if "CF" in stm else []))
    comp_txt = ", ".join(comp[:-1]) + " and " + comp[-1] if len(comp) > 1 else comp[0]
    caro = False if F.profile["is_section8"] else F.decided("caro_applies", "CARO 2020")
    ifc = F.decided("ifc_reporting_applies", "internal financial controls reporting")
    doc = Doc(F.company, F.draft_count)
    doc.title("Independent Auditor's Report")
    doc.centre(f"To the Members of {F.company}", bold=True)
    doc.heading(f"Report on the Audit of the {fsname}")
    doc.sub(f"{opword}Opinion")
    if op == "disclaimer":
        doc.para(f"We were engaged to audit the accompanying {fsl} of {F.company} (\"the Company\"), which comprise {comp_txt} for the year then ended, and notes to "
                 f"the {fsl}, including a summary of material accounting policies and other explanatory information.")
        doc.para(f"We do not express an opinion on the accompanying {fsl} of the Company. Because of the significance of the matter described in the Basis for Disclaimer "
                 f"of Opinion section of our report, we have not been able to obtain sufficient appropriate audit evidence to provide a basis for an audit opinion on these {fsl}.")
    else:
        doc.para(f"We have audited the accompanying {fsl} of {F.company} (\"the Company\"), which comprise {comp_txt} for the year then ended, and notes to the {fsl}, "
                 f"including a summary of material accounting policies and other explanatory information (hereinafter referred to as \"the {fsname}\").")
        if ind_as:
            frame = ("in conformity with the Indian Accounting Standards prescribed under section 133 of the Act read with the Companies (Indian Accounting Standards) "
                     "Rules, 2015, as amended (\"Ind AS\"), and other accounting principles generally accepted in India")
            res = (f"of the state of affairs of the Company as at {fmt_date(F.fy_end)}, its {'loss' if loss else 'profit'} and total comprehensive "
                   f"{'loss' if (tci is not None and tci < 0) else 'income'}, its changes in equity and its cash flows for the year ended on that date")
        else:
            frame = ("in conformity with the Accounting Standards prescribed under section 133 of the Act read with the Companies (Accounting Standards) Rules, 2021, "
                     "and other accounting principles generally accepted in India")
            res = f"of the state of affairs of the Company as at {fmt_date(F.fy_end)}, its {'loss' if loss else 'profit'}" + (" and its cash flows" if "CF" in stm else "") + " for the year ended on that date"
        if op == "unmodified":
            doc.para(f"In our opinion and to the best of our information and according to the explanations given to us, the aforesaid {fsl} give the information required "
                     f"by the Companies Act, 2013 (\"the Act\") in the manner so required and give a true and fair view {frame}{F.mild_clause()}, {res}.")
        elif op == "qualified":
            doc.para(f"In our opinion and to the best of our information and according to the explanations given to us, except for the effects of the matter described "
                     f"in the Basis for Qualified Opinion section of our report, the aforesaid {fsl} give the information required by the Companies Act, 2013 (\"the Act\") "
                     f"in the manner so required and give a true and fair view {frame}{F.mild_clause()}, {res}.")
        else:
            doc.para(f"In our opinion and to the best of our information and according to the explanations given to us, because of the significance of the matter "
                     f"discussed in the Basis for Adverse Opinion section of our report, the aforesaid {fsl} do not give the information required by the Companies Act, "
                     f"2013 (\"the Act\") in the manner so required and do not give a true and fair view {frame}, {res}.")
    doc.sub(f"Basis for {opword}Opinion")
    if op != "unmodified":
        for x in F.basis_lines():
            doc.para(x)
    if op == "disclaimer":
        doc.para("We are independent of the Company in accordance with the Code of Ethics issued by the Institute of Chartered Accountants of India (\"ICAI\") together "
                 "with the ethical requirements that are relevant to our audit of the financial statements under the provisions of the Act and the Rules made thereunder, "
                 "and we have fulfilled our other ethical responsibilities in accordance with these requirements and the ICAI's Code of Ethics.")
    else:
        doc.para(f"We conducted our audit in accordance with the Standards on Auditing (SAs) specified under section 143(10) of the Act. Our responsibilities under those "
                 f"Standards are further described in the Auditor's Responsibilities for the Audit of the {fsname} section of our report. We are independent of the "
                 f"Company in accordance with the Code of Ethics issued by the Institute of Chartered Accountants of India (\"ICAI\") together with the ethical "
                 f"requirements that are relevant to our audit of the {fsl} under the provisions of the Act and the Rules made thereunder, and we have fulfilled our "
                 f"other ethical responsibilities in accordance with these requirements and the ICAI's Code of Ethics. We believe that the audit evidence we have "
                 f"obtained is sufficient and appropriate to provide a basis for our {opword.lower()}opinion on the {fsl}.")
    if F.gc_lines():
        doc.sub("Material Uncertainty Related to Going Concern")
        for x in F.gc_lines():
            doc.para(x)
        doc.para("Our opinion is not modified in respect of this matter.")
    if F.eom_lines():
        doc.sub("Emphasis of Matter")
        for x in F.eom_lines():
            doc.para(x)
        doc.para("Our opinion is not modified in respect of this matter.")
    if F.is_first_year:
        doc.sub("Other Matter")
        doc.para(F.first_year_note())
    kams = []
    if op != "disclaimer":
        if F.listed and not F.has("key_audit_matters"):
            F.need("key_audit_matters", "SA 701: required for a listed company")
        kams = _kams(F)
        if F.has("key_audit_matters"):
            doc.sub("Key Audit Matters")
            if kams:
                doc.para(f"Key audit matters are those matters that, in our professional judgment, were of most significance in our audit of the {fsl} of the current "
                         f"period. These matters were addressed in the context of our audit of the {fsl} as a whole, and in forming our opinion thereon, and we do not "
                         f"provide a separate opinion on these matters." + (" In addition to the matter described in the Basis for "
                         f"{opword}Opinion section, we have determined the matters described below to be the key audit matters to be communicated in our report."
                         if op != "unmodified" else " We have determined the matters described below to be the key audit matters to be communicated in our report."))
                rows = []
                for i, (m, h) in enumerate(kams, 1):
                    ml = m.splitlines()
                    rows.append([str(i), "**" + ml[0].strip() + "**" + ("\n" + "\n".join(x.strip() for x in ml[1:] if x.strip()) if len(ml) > 1 else ""),
                                 "\n".join(x.strip() for x in h.splitlines() if x.strip())])
                doc.table(["Sl. No.", "Key Audit Matter", "How our audit addressed the key audit matter"], rows, widths=[1.3, 7.0, 7.6])
            else:
                doc.para("We have determined that there are no key audit matters to communicate in our report.")
    if op != "disclaimer":
        doc.sub(f"Information Other than the {fsname} and Auditor's Report Thereon")
        st, rem = F.status("other_information")
        doc.para("The Company's Board of Directors is responsible for the other information. The other information comprises the information included in the Board's "
                 "Report including Annexures to the Board's Report" + (", Management Discussion and Analysis, Corporate Governance Report and Business Responsibility "
                 "and Sustainability Report" if F.listed else "") + f", but does not include the {fsl} and our auditor's report thereon.")
        doc.para(f"Our opinion on the {fsl} does not cover the other information and we do not express any form of assurance conclusion thereon.")
        doc.para(f"In connection with our audit of the {fsl}, our responsibility is to read the other information and, in doing so, consider whether the other information "
                 f"is materially inconsistent with the {fsl} or our knowledge obtained during the course of our audit or otherwise appears to be materially misstated.")
        if st == "not_yet_received":
            doc.para("The other information is expected to be made available to us after the date of this auditor's report. When we read the other information, if we "
                     "conclude that there is a material misstatement therein, we are required to communicate the matter to those charged with governance and take "
                     "necessary actions, as applicable under the relevant laws and regulations.")
        elif st == "misstated":
            doc.para("If, based on the work we have performed, we conclude that there is a material misstatement of this other information, we are required to report "
                     "that fact. We have to report the following in this regard:")
            _remark_into(doc, rem, 0)
        elif st == "nothing_to_report":
            doc.para("If, based on the work we have performed, we conclude that there is a material misstatement of this other information, we are required to report "
                     "that fact. We have nothing to report in this regard.")
        else:
            doc.para(rem)
    doc.sub(f"Management's and Board of Directors' Responsibilities for the {fsname}")
    doc.para(f"The Company's Board of Directors is responsible for the matters stated in section 134(5) of the Act with respect to the preparation of these {fsl} that "
             f"give a true and fair view of the financial position, financial performance{', total comprehensive income, changes in equity' if ind_as else ''} and cash "
             f"flows of the Company in accordance with the accounting principles generally accepted in India, including the "
             f"{'Indian Accounting Standards (Ind AS)' if ind_as else 'Accounting Standards'} specified under section 133 of the Act. This responsibility also includes "
             f"maintenance of adequate accounting records in accordance with the provisions of the Act for safeguarding the assets of the Company and for preventing and "
             f"detecting frauds and other irregularities; selection and application of appropriate accounting policies; making judgments and estimates that are "
             f"reasonable and prudent; and design, implementation and maintenance of adequate internal financial controls that were operating effectively for ensuring "
             f"the accuracy and completeness of the accounting records, relevant to the preparation and presentation of the {fsl} that give a true and fair view and "
             f"are free from material misstatement, whether due to fraud or error.")
    doc.para(f"In preparing the {fsl}, management and the Board of Directors are responsible for assessing the Company's ability to continue as a going concern, "
             f"disclosing, as applicable, matters related to going concern and using the going concern basis of accounting unless management either intends to liquidate "
             f"the Company or to cease operations, or has no realistic alternative but to do so.")
    doc.para("The Board of Directors is also responsible for overseeing the Company's financial reporting process.")
    doc.sub(f"Auditor's Responsibilities for the Audit of the {fsname}")
    if op == "disclaimer":
        doc.para(f"Our responsibility is to conduct an audit of the Company's {fsl} in accordance with Standards on Auditing and to issue an auditor's report. However, "
                 f"because of the matter described in the Basis for Disclaimer of Opinion section of our report, we were not able to obtain sufficient appropriate audit "
                 f"evidence to provide a basis for an audit opinion on these {fsl}.")
    else:
        doc.para(f"Our objectives are to obtain reasonable assurance about whether the {fsl} as a whole are free from material misstatement, whether due to fraud or error, "
                 f"and to issue an auditor's report that includes our opinion. Reasonable assurance is a high level of assurance, but is not a guarantee that an audit "
                 f"conducted in accordance with SAs will always detect a material misstatement when it exists. Misstatements can arise from fraud or error and are "
                 f"considered material if, individually or in the aggregate, they could reasonably be expected to influence the economic decisions of users taken on "
                 f"the basis of these {fsl}.")
        doc.para("As part of an audit in accordance with SAs, we exercise professional judgment and maintain professional skepticism throughout the audit. We also:")
        doc.bullet(f"Identify and assess the risks of material misstatement of the {fsl}, whether due to fraud or error, design and perform audit procedures responsive "
                   f"to those risks, and obtain audit evidence that is sufficient and appropriate to provide a basis for our opinion. The risk of not detecting a material "
                   f"misstatement resulting from fraud is higher than for one resulting from error, as fraud may involve collusion, forgery, intentional omissions, "
                   f"misrepresentations, or the override of internal control.")
        doc.bullet("Obtain an understanding of internal control relevant to the audit in order to design audit procedures that are appropriate in the circumstances. "
                   + ("Under section 143(3)(i) of the Act, we are also responsible for expressing our opinion on whether the Company has adequate internal financial "
                      "controls with reference to financial statements in place and the operating effectiveness of such controls." if ifc is not False else
                      "Reporting on internal financial controls under section 143(3)(i) of the Act is not applicable to the Company, and we do not express an opinion "
                      "on the effectiveness of the Company's internal control."))
        doc.bullet("Evaluate the appropriateness of accounting policies used and the reasonableness of accounting estimates and related disclosures made by management.")
        doc.bullet(f"Conclude on the appropriateness of management's use of the going concern basis of accounting and, based on the audit evidence obtained, whether a "
                   f"material uncertainty exists related to events or conditions that may cast significant doubt on the Company's ability to continue as a going concern. "
                   f"If we conclude that a material uncertainty exists, we are required to draw attention in our auditor's report to the related disclosures in the {fsl} "
                   f"or, if such disclosures are inadequate, to modify our opinion. Our conclusions are based on the audit evidence obtained up to the date of our "
                   f"auditor's report. However, future events or conditions may cause the Company to cease to continue as a going concern.")
        doc.bullet(f"Evaluate the overall presentation, structure and content of the {fsl}, including the disclosures, and whether the {fsl} represent the underlying "
                   f"transactions and events in a manner that achieves fair presentation.")
        doc.para(f"Materiality is the magnitude of misstatements in the {fsl} that, individually or in aggregate, makes it probable that the economic decisions of a "
                 f"reasonably knowledgeable user of the {fsl} may be influenced. We consider quantitative materiality and qualitative factors in (i) planning the scope of "
                 f"our audit work and in evaluating the results of our work; and (ii) to evaluate the effect of any identified misstatements in the {fsl}.")
    doc.para("We communicate with those charged with governance regarding, among other matters, the planned scope and timing of the audit and significant audit "
             "findings, including any significant deficiencies in internal control that we identify during our audit.")
    doc.para("We also provide those charged with governance with a statement that we have complied with relevant ethical requirements regarding independence, and to "
             "communicate with them all relationships and other matters that may reasonably be thought to bear on our independence, and where applicable, related safeguards.")
    if kams:
        doc.para(f"From the matters communicated with those charged with governance, we determine those matters that were of most significance in the audit of the {fsl} "
                 f"of the current period and are therefore the key audit matters. We describe these matters in our auditor's report unless law or regulation precludes "
                 f"public disclosure about the matter or when, in extremely rare circumstances, we determine that a matter should not be communicated in our report "
                 f"because the adverse consequences of doing so would reasonably be expected to outweigh the public interest benefits of such communication.")
    if F.om_lines():
        doc.sub("Other Matter")
        for x in F.om_lines():
            doc.para(x)
        doc.para("Our opinion is not modified in respect of this matter.")

    # ---- Report on Other Legal and Regulatory Requirements
    doc.heading("Report on Other Legal and Regulatory Requirements")
    if caro is True:
        doc.item("1.", "As required by the Companies (Auditor's Report) Order, 2020 (\"the Order\"), issued by the Central Government of India in terms of sub-section (11) "
                       "of section 143 of the Act, we give in **Annexure A** a statement on the matters specified in paragraphs 3 and 4 of the Order, to the extent applicable.")
    elif caro is False:
        why = F.dec["caro_applies"]["why"].split(":")[0]
        doc.item("1.", f"In our opinion and according to the information and explanations given to us, the Companies (Auditor's Report) Order, 2020 (\"the Order\"), "
                       f"issued by the Central Government of India in terms of sub-section (11) of section 143 of the Act, is not applicable to the Company "
                       f"({why.lower()}).")
    else:
        doc.item("1.", F.gap("CARO 2020 applicability"))
    doc.item("2.", "As required by section 143(3) of the Act, we report that:")
    ex = {"qualified": "except for the effects of the matter described in the Basis for Qualified Opinion section above, ",
          "adverse": "", "disclaimer": "", "unmodified": ""}[op]
    L = []
    if op == "disclaimer":
        L.append("As described in the Basis for Disclaimer of Opinion section, we have sought but were unable to obtain all the information and explanations which to the "
                 "best of our knowledge and belief were necessary for the purposes of our audit.")
    else:
        L.append("We have sought and obtained all the information and explanations which to the best of our knowledge and belief were necessary for the purposes of our audit.")
    L.append(f"In our opinion, {ex}proper books of account as required by law have been kept by the Company so far as it appears from our examination of those books.")
    L.append(f"The Balance Sheet, the Statement of Profit and Loss{' (including Other Comprehensive Income)' if 'OCI' in stm else ''}"
             f"{', the Statement of Changes in Equity' if 'SOCE' in stm else ''}{' and the Statement of Cash Flows' if 'CF' in stm else ''} dealt with by this "
             f"Report are in agreement with the books of account.")
    std = "Ind AS" if ind_as else "Accounting Standards"
    if op == "adverse":
        L.append(f"In our opinion, because of the significance of the matter described in the Basis for Adverse Opinion section above, the aforesaid {fsl} do not "
                 f"comply with the {std} specified under section 133 of the Act.")
    elif op == "disclaimer":
        L.append(f"Due to the possible effects of the matter described in the Basis for Disclaimer of Opinion section above, we are unable to state whether the "
                 f"aforesaid {fsl} comply with the {std} specified under section 133 of the Act.")
    else:
        L.append(f"In our opinion, {ex}the aforesaid {fsl} comply with the {std} specified under section 133 of the Act.")
    if F.v("s143_3_e_observations"):
        L.append(F.v("s143_3_e_observations"))
    dq = F.need("directors_not_disqualified")
    if dq is False:
        L.append(f"On the basis of the written representations received from the directors as on {fmt_date(F.fy_end)} taken on record by the Board of Directors, the "
                 f"following directors are disqualified as on {fmt_date(F.fy_end)} from being appointed as a director in terms of section 164(2) of the Act: "
                 f"{F.need('directors_disqualified_details')}")
    else:
        L.append(f"On the basis of the written representations received from the directors as on {fmt_date(F.fy_end)} taken on record by the Board of Directors, none "
                 f"of the directors is disqualified as on {fmt_date(F.fy_end)} from being appointed as a director in terms of section 164(2) of the Act.")
    if F.v("s143_3_g_remark"):
        L.append(F.v("s143_3_g_remark"))
    ifc_letter = chr(ord("a") + len(L))
    if ifc is True:
        iop = F.need("ifc_opinion")
        L.append("With respect to the adequacy of the internal financial controls with reference to financial statements of the Company and the operating effectiveness "
                 "of such controls, refer to our separate Report in **Annexure B**." + (f" Our report expresses {'an' if iop in ('unmodified', 'adverse') else 'a'} "
                 f"{'disclaimer of' if iop == 'disclaimer' else iop} opinion on the adequacy and operating effectiveness of the Company's internal financial controls "
                 f"with reference to financial statements." if iop in ("unmodified", "qualified", "adverse", "disclaimer") else ""))
    elif ifc is False:
        L.append("In our opinion and according to the information and explanations given to us, reporting on the adequacy of the internal financial controls with "
                 "reference to financial statements and the operating effectiveness of such controls under section 143(3)(i) of the Act is not applicable to the "
                 "Company by virtue of the exemption in notification G.S.R. 583(E) dated 13 June 2017.")
    else:
        L.append(F.gap("Internal financial controls reporting applicability"))
    st, rem = F.status("managerial_remuneration")
    mr = {"compliant": "In our opinion and to the best of our information and according to the explanations given to us, the remuneration paid by the Company to its "
                       "directors during the year is in accordance with the provisions of section 197 read with Schedule V of the Act.",
          "excess": f"The remuneration paid by the Company to its directors during the year is in excess of the limits laid down under section 197 of the Act, as "
                    f"under: {rem}",
          "not_applicable": "The Company is a private company and accordingly the requirements prescribed under section 197 of the Act are not applicable."
          + (f" {rem}" if rem else "")}.get(st, rem)
    L.append("With respect to the other matters to be included in the Auditor's Report in accordance with the requirements of section 197(16) of the Act, as amended: " + mr)
    for i, x in enumerate(L):
        doc.item(f"({chr(ord('a') + i)})", x, 1)
    r11 = chr(ord("a") + len(L))
    doc.item(f"({r11})", "With respect to the other matters to be included in the Auditor's Report in accordance with Rule 11 of the Companies (Audit and Auditors) "
                         "Rules, 2014, as amended, in our opinion and to the best of our information and according to the explanations given to us:", 1)
    pl = F.need("pending_litigation")
    note = F.v("pending_litigation_note")
    R = [{"none": "The Company does not have any pending litigations which would impact its financial position.",
          "disclosed": f"The Company has disclosed the impact of pending litigations on its financial position in its {fsl}"
                       + (f" - Refer Note {note} to the {fsl}." if note else "."),
          "not_disclosed": "The Company has not disclosed the impact of pending litigations on its financial position in its financial statements."}.get(pl, pl)]
    fl = F.need("foreseeable_losses")
    R.append({"none": "The Company did not have any long-term contracts including derivative contracts for which there were any material foreseeable losses.",
              "provided": "The Company has made provision, as required under the applicable law or accounting standards, for material foreseeable losses, if any, on "
                          "long-term contracts including derivative contracts.",
              "not_provided": "The Company has not made provision, as required under the applicable law or accounting standards, for material foreseeable losses on "
                              "long-term contracts including derivative contracts."}.get(fl, fl))
    ie = F.need("iepf_delay")
    R.append({"none_due": "There were no amounts which were required to be transferred to the Investor Education and Protection Fund by the Company.",
              "no_delay": "There has been no delay in transferring amounts, required to be transferred, to the Investor Education and Protection Fund by the Company.",
              "delay": None}.get(ie, ie) or ("There has been a delay in transferring amounts, required to be transferred, to the Investor Education and "
                                             f"Protection Fund by the Company: {F.need('iepf_delay_details', 'required when there is a delay')}"))
    fr = F.need("funds_representation")
    if fr == "exception":
        R.append(f"(a) to (c): {F.need('funds_exception_details', 'required for an exception')}")
    else:
        R.append(fr if str(fr).startswith(GAP) else
                 "(a) The management has represented that, to the best of its knowledge and belief, no funds (which are material either individually or in the "
                 "aggregate) have been advanced or loaned or invested (either from borrowed funds or share premium or any other sources or kind of funds) by the "
                 "Company to or in any other person or entity, including foreign entities (\"Intermediaries\"), with the understanding, whether recorded in writing or "
                 "otherwise, that the Intermediary shall, whether, directly or indirectly lend or invest in other persons or entities identified in any manner "
                 "whatsoever by or on behalf of the Company (\"Ultimate Beneficiaries\") or provide any guarantee, security or the like on behalf of the Ultimate "
                 "Beneficiaries.\n(b) The management has represented that, to the best of its knowledge and belief, no funds (which are material either individually "
                 "or in the aggregate) have been received by the Company from any person or entity, including foreign entities (\"Funding Parties\"), with the "
                 "understanding, whether recorded in writing or otherwise, that the Company shall, whether, directly or indirectly, lend or invest in other persons or "
                 "entities identified in any manner whatsoever by or on behalf of the Funding Party (\"Ultimate Beneficiaries\") or provide any guarantee, security "
                 "or the like on behalf of the Ultimate Beneficiaries.\n(c) Based on the audit procedures that have been considered reasonable and appropriate in the "
                 "circumstances, nothing has come to our notice that has caused us to believe that the representations under sub-clause (a) and (b) contain any "
                 "material misstatement.")
    dv = F.need("dividend")
    dd = F.v("dividend_details")
    R.append({"none": "The Company has not declared or paid any dividend during the year.",
              "compliant": "The dividend declared or paid during the year by the Company is in compliance with section 123 of the Act." + (f" {dd}" if dd else ""),
              "non_compliant": None}.get(dv, dv) or ("The dividend declared or paid during the year by the Company is not in compliance with section 123 of the "
                                                     f"Act: {F.need('dividend_details', 'required when not compliant')}"))
    at = F.need("audit_trail")
    R.append({"operated": f"Based on our examination, which included test checks, the Company has used accounting software for maintaining its books of account for "
                          f"the financial year ended {fmt_date(F.fy_end)} which has a feature of recording audit trail (edit log) facility and the same has operated "
                          f"throughout the year for all relevant transactions recorded in the software. Further, during the course of our audit we did not come across "
                          f"any instance of the audit trail feature being tampered with, and the audit trail has been preserved by the Company as per the statutory "
                          f"requirements for record retention.",
              "not_operated": None, "not_applicable": None}.get(at, at)
             or (f"Based on our examination, which included test checks, the audit trail (edit log) facility did not operate as required: "
                 f"{F.need('audit_trail_details', 'required when it did not operate')}" if at == "not_operated"
                 else str(F.need("audit_trail_details", "state why the audit trail reporting does not apply"))))
    for i, x in enumerate(R, 1):
        parts = str(x).split("\n")
        doc.item(f"{roman(i)}.", parts[0], 2)
        for extra in parts[1:]:
            doc.para(extra, indent=2.7)
    _auditor_signature(doc, F)
    if caro is True:
        _caro_annexure(doc, F, fsname)
        _auditor_signature(doc, F)
    if ifc is True:
        _ifc_annexure(doc, F, fsname, fsl, ifc_letter)
        _auditor_signature(doc, F)
    return doc


def _ifc_annexure(doc, F, fsname, fsl, letter):
    iop = F.need("ifc_opinion")
    iop = iop if iop in ("unmodified", "qualified", "adverse", "disclaimer") else "unmodified"
    asat = fmt_date(F.fy_end)
    doc.page_break()
    doc.title("Annexure B to the Independent Auditor's Report", heading=True)
    doc.centre(f"(Referred to in paragraph 2({letter}) under 'Report on Other Legal and Regulatory Requirements' section of our report to the Members of "
               f"{F.company} of even date)", italic=True)
    doc.sub("Report on the Internal Financial Controls with reference to the aforesaid Financial Statements under Clause (i) of Sub-section 3 of Section 143 of the "
            "Companies Act, 2013 (\"the Act\")")
    doc.para(f"We {'were engaged to audit' if iop == 'disclaimer' else 'have audited'} the internal financial controls with reference to financial statements of "
             f"{F.company} (\"the Company\") as of {asat} in conjunction with our audit of the {fsl} of the Company for the year ended on that date.")
    doc.sub("Management's Responsibility for Internal Financial Controls")
    doc.para("The Company's management and Board of Directors are responsible for establishing and maintaining internal financial controls based on the internal control "
             "with reference to financial statements criteria established by the Company considering the essential components of internal control stated in the "
             "Guidance Note on Audit of Internal Financial Controls over Financial Reporting issued by the Institute of Chartered Accountants of India (\"the Guidance "
             "Note\"). These responsibilities include the design, implementation and maintenance of adequate internal financial controls that were operating effectively "
             "for ensuring the orderly and efficient conduct of its business, including adherence to the Company's policies, the safeguarding of its assets, the "
             "prevention and detection of frauds and errors, the accuracy and completeness of the accounting records, and the timely preparation of reliable financial "
             "information, as required under the Act.")
    doc.sub("Auditor's Responsibility")
    if iop == "disclaimer":
        doc.para("Our responsibility is to express an opinion on the Company's internal financial controls with reference to financial statements based on our audit "
                 "conducted in accordance with the Guidance Note and the Standards on Auditing, prescribed under section 143(10) of the Act, to the extent applicable to "
                 "an audit of internal financial controls. Because of the matter described in the Disclaimer of Opinion paragraph below, we were not able to obtain "
                 "sufficient appropriate audit evidence to provide a basis for an audit opinion on internal financial controls with reference to financial statements.")
    else:
        doc.para("Our responsibility is to express an opinion on the Company's internal financial controls with reference to financial statements based on our audit. "
                 "We conducted our audit in accordance with the Guidance Note and the Standards on Auditing, prescribed under section 143(10) of the Act, to the extent "
                 "applicable to an audit of internal financial controls. Those Standards and the Guidance Note require that we comply with ethical requirements and plan "
                 "and perform the audit to obtain reasonable assurance about whether adequate internal financial controls with reference to financial statements were "
                 "established and maintained and whether such controls operated effectively in all material respects.")
        doc.para("Our audit involves performing procedures to obtain audit evidence about the adequacy of the internal financial controls with reference to financial "
                 "statements and their operating effectiveness. Our audit of internal financial controls with reference to financial statements included obtaining an "
                 "understanding of such internal financial controls, assessing the risk that a material weakness exists, and testing and evaluating the design and "
                 "operating effectiveness of internal control based on the assessed risk. The procedures selected depend on the auditor's judgement, including the "
                 "assessment of the risks of material misstatement of the financial statements, whether due to fraud or error.")
        doc.para("We believe that the audit evidence we have obtained is sufficient and appropriate to provide a basis for our "
                 f"{'' if iop == 'unmodified' else iop + ' '}audit opinion on the Company's internal financial controls with reference to financial statements.")
    doc.sub("Meaning of Internal Financial Controls with reference to Financial Statements")
    doc.para("A company's internal financial control with reference to financial statements is a process designed to provide reasonable assurance regarding the "
             "reliability of financial reporting and the preparation of financial statements for external purposes in accordance with generally accepted accounting "
             "principles. A company's internal financial control with reference to financial statements includes those policies and procedures that (1) pertain to the "
             "maintenance of records that, in reasonable detail, accurately and fairly reflect the transactions and dispositions of the assets of the company; (2) "
             "provide reasonable assurance that transactions are recorded as necessary to permit preparation of financial statements in accordance with generally "
             "accepted accounting principles, and that receipts and expenditures of the company are being made only in accordance with authorisations of management "
             "and directors of the company; and (3) provide reasonable assurance regarding prevention or timely detection of unauthorised acquisition, use, or "
             "disposition of the company's assets that could have a material effect on the financial statements.")
    doc.sub("Inherent Limitations of Internal Financial Controls with reference to Financial Statements")
    doc.para("Because of the inherent limitations of internal financial controls with reference to financial statements, including the possibility of collusion or "
             "improper management override of controls, material misstatements due to error or fraud may occur and not be detected. Also, projections of any "
             "evaluation of the internal financial controls with reference to financial statements to future periods are subject to the risk that the internal "
             "financial control with reference to financial statements may become inadequate because of changes in conditions, or that the degree of compliance "
             "with the policies or procedures may deteriorate.")
    crit = ("based on the internal control with reference to financial statements criteria established by the Company considering the essential components of "
            "internal control stated in the Guidance Note")
    if iop != "unmodified":
        head = {"qualified": "Basis for Qualified Opinion", "adverse": "Basis for Adverse Opinion", "disclaimer": "Basis for Disclaimer of Opinion"}[iop]
        doc.sub(head)
        if iop != "disclaimer":
            doc.para(f"According to the information and explanations given to us and based on our audit, the following material weakness(es) has / have been "
                     f"identified as at {asat}:")
        _remark_into(doc, F.need("ifc_basis", "required for a modified IFC opinion"), 0)
        if iop != "disclaimer":
            doc.para("A 'material weakness' is a deficiency, or a combination of deficiencies, in internal financial controls with reference to financial statements, "
                     "such that there is a reasonable possibility that a material misstatement of the Company's annual or interim financial statements will not be "
                     "prevented or detected on a timely basis.")
    doc.sub({"unmodified": "Opinion", "qualified": "Qualified Opinion", "adverse": "Adverse Opinion", "disclaimer": "Disclaimer of Opinion"}[iop])
    if iop == "unmodified":
        doc.para(f"In our opinion, to the best of our information and according to the explanations given to us, the Company has, in all material respects, an "
                 f"adequate internal financial controls system with reference to financial statements and such internal financial controls with reference to "
                 f"financial statements were operating effectively as at {asat}, {crit}.")
    elif iop == "qualified":
        doc.para(f"In our opinion, to the best of our information and according to the explanations given to us, except for the effects of the material weakness(es) "
                 f"described above on the achievement of the objectives of the control criteria, the Company has maintained, in all material respects, adequate "
                 f"internal financial controls with reference to financial statements and such internal financial controls were operating effectively as at {asat}, {crit}.")
        doc.para(f"We have considered the material weakness(es) identified and reported above in determining the nature, timing, and extent of audit tests applied in "
                 f"our audit of the {fsl} of the Company for the year ended {asat}, and the material weakness(es) does / do not affect our opinion on the {fsl}.")
    elif iop == "adverse":
        doc.para(f"In our opinion, to the best of our information and according to the explanations given to us, because of the effects of the material weakness(es) "
                 f"described above on the achievement of the objectives of the control criteria, the Company has not maintained adequate internal financial controls "
                 f"with reference to financial statements as at {asat}, {crit}.")
    else:
        doc.para(f"Because of the significance of the matter described in the Basis for Disclaimer of Opinion paragraph above, we were unable to obtain sufficient "
                 f"appropriate audit evidence to provide a basis for our opinion whether the Company had adequate internal financial controls with reference to "
                 f"financial statements and whether such internal financial controls were operating effectively as at {asat}, and accordingly we do not express an opinion.")


# ================================================================================================= BOARD'S REPORT
def _auditor_remarks(F):
    """The Board's reply to the Statutory Auditors' report. With a confirmed opinion decision that modifies the opinion or adds an Emphasis of Matter,
    Other Matter or going-concern paragraph, it states them and gives the explanation s.134(3)(f) requires (a gap while the Board has not given one)."""
    d = F.decision
    if not d or (d["opinion"] == "unmodified" and not (d.get("eom") or d.get("om") or d.get("gc_para"))):
        return lines(F.need("auditor_remarks_reply"))
    names = {"qualified": "a qualified opinion", "adverse": "an adverse opinion", "disclaimer": "a disclaimer of opinion"}
    out = []
    if d["opinion"] != "unmodified":
        out.append(f"The Statutory Auditors' Report on the financial statements contains {names[d['opinion']]}. The basis stated by the Statutory Auditors is as follows:")
        out += F.basis_lines()
    else:
        out.append("The Statutory Auditors' Report on the financial statements contains no qualification, reservation or adverse remark. It draws attention to the "
                   "following matter(s), in respect of which the opinion is not modified:")
    for head, items in (("Emphasis of Matter", F.eom_lines()), ("Material uncertainty related to going concern", F.gc_lines()), ("Other Matter", F.om_lines())):
        if items:
            out.append(f"{head}:")
            out += items
    expl = lines(d.get("board_explanation"))
    out.append("Explanation of the Board under section 134(3)(f) of the Act:")
    out += expl or [F.gap("Board's explanation or comments on the Statutory Auditors' modification / emphasis (section 134(3)(f)): enter it with the opinion decision")]
    return out


def _sec(doc, n, head, text_or_list):
    doc.heading(head, n[0])
    n[0] += 1
    for x in ([text_or_list] if isinstance(text_or_list, str) else text_or_list):
        for y in lines(x):
            doc.para(y)


def _nil_or(F, key, none_text):
    st, rem = F.status(key)
    return none_text if st == "none" else rem


def build_board(F):
    if not F.profile["has_board_report"]:
        raise ValueError("The Board's report is only for companies")
    pk = _pack(F)
    F.decided("board_report", "Board's report type")
    doc = Doc(F.company, F.draft_count)
    uk = pk["units_key"] if pk else "rupees"
    div = {"rupees": 1, "thousands": 1e3, "lakhs": 1e5, "crores": 1e7}[uk]
    unit = UNIT_WORDS[uk]
    doc.title("Board's Report")
    doc.toc()
    doc.para("Dear Members,", align="left")
    num = F.need("agm_number")
    ar = f"{ordinal(num)} Annual Report" if isinstance(num, int) else f"Annual Report {num}"
    doc.para(f"Your Directors have pleasure in presenting the {ar} of the Company together with the audited financial statements for the financial year ended "
             f"{fmt_date(F.fy_end)} and the Auditors' Report thereon.")
    n = [1]
    doc.heading("Financial summary and highlights", n[0])
    n[0] += 1
    if F.is_first_year:
        doc.para(f"The Company's financial performance for its first financial year ended {fmt_date(F.fy_end)} is summarised below:")
        doc.para(F.first_year_note(), italic=True, align="left")
    else:
        doc.para(f"The Company's financial performance for the year ended {fmt_date(F.fy_end)} compared with the previous year is summarised below:")
    rows = []
    rev = _line(pk, "Revenue from operations")
    oi = _line(pk, "Other income")
    ti = _line(pk, "Total income", "Total revenue")
    fc = _line(pk, "Finance costs")
    da = _line(pk, "Depreciation and amortisation expense", "Depreciation and amortization expense")
    pbe = _line(pk, "Profit before exceptional items and tax", "Profit before exceptional and extraordinary items and tax")
    exc = _line(pk, "Exceptional items")
    pbt = _line(pk, "Profit before tax")
    tax = _line(pk, "Tax expense")
    pat = _line(pk, "Profit for the year", "Profit for the period")
    oci = _line(pk, "Other comprehensive income for the year")
    tci = _line(pk, "Total comprehensive income for the year")
    eb = (None, None)
    if pbe[0] is not None and fc[0] is not None and da[0] is not None:
        eb = (pbe[0] + fc[0] + da[0], None if pbe[1] is None else pbe[1] + (fc[1] or 0) + (da[1] or 0))
    published = _published_py(F)
    for key, lab, (cy, py), bold in (("rev", "Revenue from operations", rev, False), ("oi", "Other income", oi, False), ("ti", "Total income", ti, True),
                                     ("ebitda", "Earnings before interest, tax, depreciation and amortisation (EBITDA)", eb, True),
                                     ("fc", "Less: Finance costs", fc, False), ("da", "Less: Depreciation and amortisation expense", da, False),
                                     ("pbe", "Profit / (loss) before exceptional items and tax", pbe, True), ("exc", "Less: Exceptional items", exc, False),
                                     ("pbt", "Profit / (loss) before tax", pbt, True), ("tax", "Less: Tax expense", tax, False),
                                     ("pat", "Profit / (loss) for the year", pat, True), ("oci", "Other comprehensive income (net of tax)", oci, False),
                                     ("tci", "Total comprehensive income for the year", tci, True)):
        if cy is not None:
            rows.append((lab, fmt_amount(cy), fmt_amount(published.get(key, py)), bold))
    if rows:
        if F.is_first_year:
            doc.table(["Particulars", f"FY {F.fy_label}"], [(r[0], r[1]) for r in rows], widths=[12.5, 3.5], numeric=(1,),
                      total_rows=tuple(i for i, r in enumerate(rows) if r[3]))
        else:
            doc.table(["Particulars", f"FY {F.fy_label}", f"FY {F.py_label}"], [r[:3] for r in rows], widths=[10.0, 3.0, 3.0], numeric=(1, 2),
                      total_rows=tuple(i for i, r in enumerate(rows) if r[3]))
        doc.para(f"({unit}; figures from the audited financial statements)", italic=True, align="left")
        if F.v("highlights_note"):
            doc.para(F.v("highlights_note"), italic=True, align="left")
    _sec(doc, n, "State of the Company's affairs", F.need("state_of_affairs"))
    st, rem = F.status("change_in_nature")
    _sec(doc, n, "Change in the nature of business", "There has been no change in the nature of business of the Company during the year." if st == "none" else rem)
    _sec(doc, n, "Dividend", F.need("dividend_recommended"))
    _sec(doc, n, "Transfer to reserves", F.need("transfer_to_reserves"))
    _sec(doc, n, "Employee stock options and sweat equity",
         _nil_or(F, "esop", "The Company has not issued any shares under an employee stock option scheme, sweat equity shares or shares with differential "
                            "voting rights during the year, and has no employee stock option scheme."))
    cap = _line(pk, "Equity share capital", "Share capital")
    sc = [f"The paid-up equity share capital of the Company as at {fmt_date(F.fy_end)} was {fmt_money(cap[0], uk)}"
          + (f" ({fmt_money(cap[1], uk)} as at {fmt_date(F.fy_end.replace(year=F.fy_end.year - 1))})." if (cap[1] is not None and not F.is_first_year) else ".")
          if cap[0] is not None else "", F.need("share_capital_note")]
    _sec(doc, n, "Share capital", [x for x in sc if x])
    _sec(doc, n, "Material changes and commitments affecting the financial position", F.need("material_changes"))
    _sec(doc, n, "Deposits", _nil_or(F, "deposits_board", "The Company has not accepted any deposits within the meaning of Chapter V of the Act read with the Companies "
                                                           "(Acceptance of Deposits) Rules, 2014 during the year, and no deposits were outstanding at the beginning or the end of the year."))
    _sec(doc, n, "Particulars of loans, guarantees and investments under section 186", F.need("loans_guarantees_186"))
    _sec(doc, n, "Contracts and arrangements with related parties", F.need("related_party_aoc2"))
    _sec(doc, n, "Subsidiaries, joint ventures and associate companies", F.need("subsidiaries_jv"))
    doc.heading("Conservation of energy, technology absorption, foreign exchange earnings and outgo", n[0])
    n[0] += 1
    doc.para("The particulars required under section 134(3)(m) of the Act read with Rule 8(3) of the Companies (Accounts) Rules, 2014 are given below:")
    doc.sub("Conservation of energy")
    doc.para(str(F.need("energy_conservation")))
    doc.sub("Technology absorption")
    doc.para(str(F.need("technology_absorption")))
    doc.sub("Foreign exchange earnings and outgo")
    show = lambda x: x if isinstance(x, str) else ("Nil" if not x else fmt_amount(x / div))  # noqa: E731
    if F.is_first_year:
        fx = [F.need(k) for k in ("forex_earnings", "forex_outgo")]
        doc.table(["Particulars", f"FY {F.fy_label}"], [["Foreign exchange earnings", show(fx[0])],
                                                        ["Foreign exchange outgo", show(fx[1])]], widths=[12.5, 3.5], numeric=(1,))
    else:
        fx = [F.need(k) for k in ("forex_earnings", "forex_earnings_py", "forex_outgo", "forex_outgo_py")]
        doc.table(["Particulars", f"FY {F.fy_label}", f"FY {F.py_label}"], [["Foreign exchange earnings", show(fx[0]), show(fx[1])],
                                                                             ["Foreign exchange outgo", show(fx[2]), show(fx[3])]], widths=[10.0, 3.0, 3.0], numeric=(1, 2))
    doc.para(f"({unit})", italic=True, align="left")
    _sec(doc, n, "Risk management", F.need("risk_management"))
    csr = F.need("csr_applicable")
    if csr is True:
        ob, sp = F.need("csr_obligation"), F.need("csr_spent")
        t = [f"The provisions of section 135 of the Act apply to the Company for the financial year {F.fy_label}."]
        if not isinstance(ob, str) and not isinstance(sp, str):
            t.append(f"The CSR obligation for the year (two per cent of the average net profits of the three immediately preceding financial years) was "
                     f"{fmt_money(ob / div, uk)} and the amount spent was {fmt_money(sp / div, uk)}"
                     + (f", leaving {fmt_money((ob - sp) / div, uk)} unspent." if ob > sp else "."))
        t.append(F.need("csr_details"))
        _sec(doc, n, "Corporate social responsibility", t)
    elif csr is False:
        _sec(doc, n, "Corporate social responsibility", [f"The provisions of section 135 of the Act relating to corporate social responsibility are not applicable to "
                                                         f"the Company for the financial year {F.fy_label}."] + ([F.v("csr_details")] if F.v("csr_details") else []))
    else:
        _sec(doc, n, "Corporate social responsibility", csr)
    _sec(doc, n, "Directors and key managerial personnel", [F.need("director_changes"), F.need("kmp_details")])
    bm = F.need("board_meetings")
    bmt = (f"During the year, {NUMBER_WORDS[bm] if isinstance(bm, int) and bm < len(NUMBER_WORDS) else bm} ({bm}) meetings of the Board of Directors were held"
           + f", on {F.need('board_meeting_dates')}.") if isinstance(bm, int) else bm
    _sec(doc, n, "Meetings of the Board", bmt)
    if F.public:
        idd = F.need("independent_directors_declaration")
        _sec(doc, n, "Declaration by independent directors",
             "All the independent directors have given declarations under section 149(7) of the Act that they meet the criteria of independence laid down in section "
             "149(6) of the Act" + (" and Regulation 16(1)(b) of the SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015" if F.listed else "")
             + ". In the opinion of the Board, the independent directors possess the requisite integrity, expertise and experience." if idd is True else
             (F.gap("Declarations of independence not received: state the position") if idd is False else idd))
        _sec(doc, n, "Annual evaluation of the Board, its committees and directors", F.need("board_evaluation"))
        rp = F.need("remuneration_policy") if F.listed else F.v("remuneration_policy")
        if rp:
            _sec(doc, n, "Nomination and remuneration policy", rp)
    if F.listed:
        _sec(doc, n, "Particulars of remuneration of directors and employees", F.need("managerial_remuneration_ratio"))
    pat_cy = pat[0]
    doc.heading("Directors' responsibility statement", n[0])
    n[0] += 1
    doc.para("Pursuant to section 134(3)(c) read with section 134(5) of the Act, the Directors, to the best of their knowledge and belief, confirm that:")
    drs = ["in the preparation of the annual accounts, the applicable accounting standards had been followed along with proper explanation relating to material departures;",
           f"the Directors had selected such accounting policies and applied them consistently and made judgments and estimates that are reasonable and prudent so as "
           f"to give a true and fair view of the state of affairs of the Company at the end of the financial year and of the "
           f"{'loss' if pat_cy is not None and pat_cy < 0 else 'profit'} of the Company for that period;",
           "the Directors had taken proper and sufficient care for the maintenance of adequate accounting records in accordance with the provisions of the Act for "
           "safeguarding the assets of the Company and for preventing and detecting fraud and other irregularities;",
           "the Directors had prepared the annual accounts on a going concern basis;"]
    if F.listed:
        drs.append("the Directors had laid down internal financial controls to be followed by the Company and such internal financial controls are adequate and were "
                   "operating effectively; and")
    drs.append("the Directors had devised proper systems to ensure compliance with the provisions of all applicable laws and such systems were adequate and operating effectively.")
    if not F.listed:
        drs[-2] = drs[-2].rstrip(";") + "; and"
    for i, x in enumerate(drs):
        doc.item(f"({chr(ord('a') + i)})", x, 0)
    _sec(doc, n, "Internal financial controls", F.need("ifc_board_statement"))
    if F.listed or F.public or F.has("audit_committee"):
        _sec(doc, n, "Audit committee", F.need("audit_committee", "section 177(8)"))
    doc.heading("Auditors and auditors' reports", n[0])
    n[0] += 1
    doc.sub("Statutory auditors")
    for x in lines(F.need("statutory_auditor_appointment")):
        doc.para(x)
    for x in _auditor_remarks(F):
        doc.para(x)
    if F.listed or F.has("secretarial_auditor"):
        doc.sub("Secretarial auditors")
        for x in lines(F.need("secretarial_auditor")):
            doc.para(x)
    if F.has("internal_auditor") or F.listed:
        doc.sub("Internal auditors")
        for x in lines(F.need("internal_auditor")):
            doc.para(x)
    doc.sub("Cost records and cost audit")
    for x in lines(F.need("cost_records")):
        doc.para(x)
    _sec(doc, n, "Reporting of frauds by auditors", F.need("frauds_reported"))
    _sec(doc, n, "Significant and material orders passed by regulators, courts or tribunals", F.need("significant_orders"))
    if F.listed or F.has("vigil_mechanism"):
        _sec(doc, n, "Vigil mechanism", F.need("vigil_mechanism"))
    if F.listed:
        _sec(doc, n, "Prevention of insider trading", F.need("insider_trading_code"))
    _sec(doc, n, "Prevention of sexual harassment at the workplace",
         _nil_or(F, "posh", "The Company has complied with the provisions relating to the constitution of the Internal Complaints Committee under the Sexual Harassment "
                            "of Women at Workplace (Prevention, Prohibition and Redressal) Act, 2013. No complaints were received, disposed of or pending during the year."))
    mb = F.need("maternity_benefit")
    _sec(doc, n, "Compliance with the Maternity Benefit Act, 1961",
         "The Company has complied with the provisions of the Maternity Benefit Act, 1961." if mb is True else
         (F.gap("Maternity Benefit Act: the Company has not complied; state the position") if mb is False else mb))
    url = F.need("annual_return_url")
    _sec(doc, n, "Annual return", f"Pursuant to sections 92(3) and 134(3)(a) of the Act, the annual return of the Company for the financial year {F.fy_label} is "
                                  f"available on the Company's website at {url}.")
    if F.v("secretarial_standards") is True:
        _sec(doc, n, "Compliance with secretarial standards", "The Company has complied with the applicable Secretarial Standards on Meetings of the Board of Directors "
                                                              "(SS-1) and General Meetings (SS-2) issued by the Institute of Company Secretaries of India.")
    _sec(doc, n, "Proceedings under the Insolvency and Bankruptcy Code, 2016",
         _nil_or(F, "ibc_proceedings", "No application was made and no proceeding is pending against the Company under the Insolvency and Bankruptcy Code, 2016 during the year."))
    _sec(doc, n, "One-time settlement with banks or financial institutions",
         _nil_or(F, "one_time_settlement", "There was no one-time settlement with any bank or financial institution during the year; the disclosure of the difference "
                                           "between the valuation at the time of one-time settlement and the valuation while taking the loan does not arise."))
    if F.listed:
        _sec(doc, n, "Management discussion and analysis", "The Management Discussion and Analysis Report for the year, as required under Regulation 34(2)(e) of the "
                                                           "SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015, forms part of the Annual Report.")
        _sec(doc, n, "Corporate governance", "The Report on Corporate Governance, together with the certificate on compliance with the conditions of corporate "
                                             "governance under Schedule V of the SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015, forms part "
                                             "of the Annual Report.")
        br = F.need("brsr_applicable")
        if br is True:
            _sec(doc, n, "Business responsibility and sustainability report", "The Business Responsibility and Sustainability Report under Regulation 34(2)(f) of the "
                                                                              "SEBI (Listing Obligations and Disclosure Requirements) Regulations, 2015 forms part of the Annual Report.")
    _sec(doc, n, "Acknowledgement", "Your Directors place on record their appreciation of the continued support of the shareholders, customers, suppliers, bankers, "
                                    "business associates and regulatory authorities, and of the contribution made by the employees of the Company at all levels.")
    doc.signature([("For and on behalf of the Board of Directors", True), (F.company, True), ("", False), ("", False), (str(F.need("chairman_name")), True),
                   (str(F.need("chairman_designation")), False), (f"DIN: {F.need('chairman_din')}", False)],
                  [(f"Place: {F.need('board_place')}", False), (f"Date: {F.date('board_report_date')}", False)])
    for b in blocks(F.v("board_annexures")) if re.search(r"(?m)^\s*-{3,}\s*$", str(F.v("board_annexures") or "")) else (
            [F.v("board_annexures")] if F.has("board_annexures") else []):
        ls = lines(b)
        doc.page_break()
        doc.title(ls[0], heading=True)
        run = []
        for x in ls[1:]:
            m = re.match(r"^H([23]):\s+(.*)$", x)
            if m:
                _remark_into(doc, "\n".join(run), 0)
                run = []
                (doc.sub if m.group(1) == "2" else doc.sub3)(m.group(2))
            else:
                run.append(x)
        _remark_into(doc, "\n".join(run), 0)
    return doc


# ================================================================================================= AGM NOTICE
def _items(text):
    """Business items: (title, resolution type, resolution text) from the block format, or titles one per line."""
    out = []
    for b in blocks(text):
        ls = lines(b)
        kind, body = None, []
        for x in ls[1:]:
            m = re.match(r"(?i)^(special|ordinary)\s+resolution\s*:?\s*$", x)
            if m and kind is None and not body:
                kind = m.group(1).capitalize()
            else:
                body.append(x)
        out.append((ls[0].rstrip(":"), kind, body))
    return out


def _resolution(doc, kind, body, level=1):
    doc.para(f"To consider and, if thought fit, to pass the following resolution as {'an' if kind == 'Ordinary' else 'a'} **{kind} Resolution**:", indent=0.9 * level)
    for i, x in enumerate(body):
        t = x.strip().strip('"“”')
        if i == 0:
            t = "“" + t
        if i == len(body) - 1:
            t = t + "”"
        doc.para(t, indent=0.9 * level, italic=False)


def date_checks(F):
    """Rule 20 and s.91 checks on the notice dates; returned with the export, not printed."""
    out = []
    g = lambda k: _dt.date.fromisoformat(F.v(k)) if F.has(k) else None  # noqa: E731
    agm, ef, et, cut, bf, bt, br, nd = (g(k) for k in ("agm_date", "evoting_from", "evoting_to", "cutoff_date", "book_closure_from", "book_closure_to",
                                                       "board_report_date", "notice_date"))
    if br and br <= F.fy_end:
        out.append("The Board's report date is on or before the year end")
    if agm and ef and et:
        if et != agm - _dt.timedelta(days=1):
            out.append("Remote e-voting must close at 5:00 p.m. on the day before the AGM (Rule 20(4)(v))")
        if (et - ef).days + 1 < 3:
            out.append("Remote e-voting must stay open for at least three days (Rule 20(4)(v))")
    if agm and cut and cut < agm - _dt.timedelta(days=7):
        out.append("The cut-off date may not be earlier than seven days before the AGM (Rule 20(4)(vii))")
    if bf and bt and bt < bf:
        out.append("Book closure ends before it starts")
    if bf and bt and (bt - bf).days + 1 > 30:
        out.append("Book closure exceeds 30 days at a time (section 91)")
    if nd and agm and (agm - nd).days - 1 < 21 and not F.v("short_notice_consent"):
        out.append("Fewer than 21 clear days between the notice and the AGM (section 101)")
    return out


def build_notice(F):
    if F.decided("agm_required", "AGM") is False:
        raise ValueError("A one person company need not hold an AGM; no notice is written")
    doc = Doc(F.company, F.draft_count)
    num = F.need("agm_number")
    nth = ordinal(num) if isinstance(num, int) else num
    vc = F.need("agm_mode") == "vc_oavm"
    standalone = F.v("report_on_standalone") is True
    doc.title(f"Notice of the {nth} Annual General Meeting")
    doc.para("To\nThe Members of " + F.company, align="left")
    doc.para(f"CIN: {F.need('cin')}  |  Registered office: {F.need('registered_office')}", align="left")
    where = ("through Video Conferencing (\"VC\") / Other Audio-Visual Means (\"OAVM\")" if vc else f"at {F.need('agm_venue')}")
    doc.para(f"NOTICE is hereby given that the {nth} Annual General Meeting (\"AGM\") of the Members of {F.company} (\"the Company\") will be held on "
             f"{F.date('agm_date', weekday=True)} at {F.need('agm_time')} {where} to transact the following business:")
    doc.heading("Ordinary business")
    fsw = "audited standalone financial statements" if standalone else "audited financial statements"
    doc.item("1.", f"To receive, consider and adopt the {fsw} of the Company for the financial year ended {fmt_date(F.fy_end)}, together with the reports of the Board "
                   f"of Directors and the Auditors thereon.", 0, bold=True)
    _resolution(doc, "Ordinary", [f"RESOLVED THAT the {fsw} of the Company for the financial year ended {fmt_date(F.fy_end)}, together with the reports of the Board "
                                  f"of Directors and the Auditors thereon, as circulated to the Members, be and are hereby received, considered and adopted."])
    no = 2
    for title, kind, body in _items(F.v("ordinary_business_extra")):
        doc.item(f"{no}.", title, 0, bold=True)
        if body:
            _resolution(doc, kind or "Ordinary", body)
        no += 1
    special = _items(F.v("special_business"))
    special_nos = []
    if special:
        doc.heading("Special business")
        for title, kind, body in special:
            doc.item(f"{no}.", title, 0, bold=True)
            if not kind:
                F.gap(f"Item {no}: say 'Special resolution' or 'Ordinary resolution' on the line after the title")
            if body:
                _resolution(doc, kind or "Special", body)
            else:
                doc.para(F.gap(f"Item {no}: resolution text"), indent=0.9)
            special_nos.append(no)
            no += 1
    doc.signature([("By order of the Board of Directors", True), (f"For {F.company}", True), ("", False), ("", False), (str(F.need("notice_signatory")), True),
                   (str(F.need("notice_signatory_designation")), False), (f"Membership No. {F.need('notice_signatory_membership')}", False)],
                  [(f"Place: {F.need('board_place')}", False), (f"Date: {F.date('notice_date')}", False)])

    # ---- notes (SS-2, s.102, s.105, s.108 / Rule 20, s.91, Reg 36 and 44 for listed companies)
    doc.heading("Notes")
    N = []
    if vc:
        N.append(f"The Ministry of Corporate Affairs, by its {F.need('vc_circular')} read with the earlier circulars on the subject (\"MCA Circulars\"), has permitted "
                 f"the holding of the AGM through VC / OAVM without the physical presence of the Members at a common venue. In compliance with the MCA Circulars and "
                 f"the applicable provisions of the Companies Act, 2013 (\"the Act\")" + (" and the SEBI (Listing Obligations and Disclosure Requirements) Regulations, "
                 "2015 (\"Listing Regulations\")" if F.listed else "") + ", the AGM is being held through VC / OAVM. The registered office of the Company shall be "
                 "deemed to be the venue of the AGM.")
        N.append("As the AGM is held through VC / OAVM, the physical attendance of Members has been dispensed with and the facility for the appointment of proxies "
                 "is not available; the Proxy Form and the Attendance Slip are not annexed to this Notice. Corporate Members may, under section 113 of the Act, "
                 "authorise their representatives to attend the AGM through VC / OAVM and to vote through e-voting.")
        N.append("Members attending the AGM through VC / OAVM shall be counted for the purpose of reckoning the quorum under section 103 of the Act.")
    else:
        N.append("A MEMBER ENTITLED TO ATTEND AND VOTE AT THE MEETING IS ENTITLED TO APPOINT A PROXY TO ATTEND AND VOTE INSTEAD OF HIMSELF OR HERSELF AND THE PROXY NEED "
                 "NOT BE A MEMBER OF THE COMPANY. The instrument appointing the proxy, in order to be effective, must be deposited at the registered office of the "
                 "Company, duly completed and signed, not less than forty-eight hours before the commencement of the meeting. A person can act as proxy on behalf of "
                 "Members not exceeding fifty and holding in the aggregate not more than ten per cent of the total share capital of the Company carrying voting rights.")
        N.append("Corporate Members intending to send their authorised representatives to attend the meeting are requested to send a certified copy of the Board "
                 "resolution authorising them to attend and vote on their behalf, under section 113 of the Act.")
        N.append("Members, proxies and authorised representatives are requested to bring the enclosed Attendance Slip, duly completed and signed, to the meeting. "
                 "The route map to the venue, including a prominent landmark, is annexed to this Notice.")
    if special_nos:
        nos = ", ".join(map(str, special_nos[:-1])) + (" and " if len(special_nos) > 1 else "") + str(special_nos[-1])
        N.append(f"The Explanatory Statement under section 102 of the Act setting out the material facts concerning the special business under Item No{'s' if len(special_nos) > 1 else ''}. "
                 f"{nos} of this Notice is annexed hereto.")
    if F.has("director_reappointment_details"):
        N.append("The details of the Directors seeking appointment or re-appointment at this AGM, as required by Secretarial Standard-2 on General Meetings"
                 + (" and Regulation 36(3) of the Listing Regulations" if F.listed else "") + ", are annexed to this Notice.")
    if F.listed or F.has("book_closure_from"):
        N.append(f"The Register of Members and the Share Transfer Books of the Company will remain closed from {F.date('book_closure_from', weekday=True)} to "
                 f"{F.date('book_closure_to', weekday=True)} (both days inclusive) for the purpose of the AGM.")
    N.append("The Register of Directors and Key Managerial Personnel and their shareholding maintained under section 170 of the Act, the Register of Contracts or "
             "Arrangements in which Directors are interested maintained under section 189 of the Act, and the documents referred to in this Notice and the Explanatory "
             "Statement will be available for inspection by the Members" + (" electronically" if vc else " at the registered office of the Company during business hours")
             + " up to the date of the AGM" + (f"; Members may write to {F.v('company_email')}" if F.has("company_email") else "") + ".")
    ev = True if F.listed else F.need("evoting_offered")
    if ev is True:
        agency = F.need("evoting_agency")
        N.append(f"In compliance with section 108 of the Act read with Rule 20 of the Companies (Management and Administration) Rules, 2014"
                 + (" and Regulation 44 of the Listing Regulations" if F.listed else "") + f", the Company is providing the facility of remote e-voting to its "
                 f"Members through {agency}. The remote e-voting period begins on {F.date('evoting_from', weekday=True)} at {F.need('evoting_start_time')} (IST) and "
                 f"ends on {F.date('evoting_to', weekday=True)} at 5:00 p.m. (IST), after which the remote e-voting module shall be disabled. A person whose name is "
                 f"recorded in the Register of Members or in the register of beneficial owners maintained by the depositories as on the cut-off date, "
                 f"{F.date('cutoff_date', weekday=True)}, alone shall be entitled to vote, and voting rights shall be in proportion to the shares held on that date. "
                 f"The Electronic Voting Sequence Number (EVSN) is {F.need('evsn')}.")
        N.append("Members who have cast their vote by remote e-voting may attend the AGM but shall not be entitled to vote again. Members attending the AGM who have not "
                 "cast their vote by remote e-voting shall be able to vote " + ("through the e-voting system during the AGM." if vc else "at the AGM."))
        scr = str(F.need("scrutinizer"))
        who_scr = (f"the Scrutinizer ({scr})" if re.match(r"(?i)^e-?mail", scr) or scr.startswith(GAP)
                   else f"{scr}, appointed by the Board as the Scrutinizer,")
        N.append(f"The voting process shall be scrutinised by {who_scr}. Within two working days of the conclusion of the AGM the Scrutinizer shall make a "
                 f"consolidated Scrutinizer's Report of the total votes cast in favour or against, to the Chairman or a person authorised by the Chairman in "
                 f"writing, who shall forthwith declare the results of the voting. The results, along with the Scrutinizer's Report, shall be placed on the "
                 f"Company's website" + (f" ({F.v('company_website')})" if F.has("company_website") else "") + f" and on the website of {agency}"
                 + (" and communicated to the stock exchanges where the shares of the Company are listed." if F.listed else "."))
    if vc:
        N.append("Since the AGM is held through VC / OAVM, the route map is not annexed to this Notice.")
        N.append("The Notice and the Annual Report are being sent only by electronic mode to Members whose e-mail addresses are registered with the Company or the "
                 "depositories" + (f", and are available on the Company's website ({F.v('company_website')})" if F.has("company_website") else "") + ".")
    if F.listed:
        rta = F.need("rta_name")
        N.append(f"Members holding shares in physical form are advised to dematerialise them; under Regulation 40 of the Listing Regulations, requests for "
                 f"transfer, transmission and transposition of securities are processed only in dematerialised form. Members may contact the Company or its "
                 f"Registrar and Share Transfer Agent, {rta}, for assistance.")
        N.append("Members holding shares in physical form are requested to furnish their PAN, KYC details, bank details and nomination to the Registrar and Share "
                 "Transfer Agent in the forms prescribed by SEBI (Form ISR-1 and related forms); service requests are processed only for KYC-compliant folios. "
                 "Members holding shares in electronic form should update these details with their Depository Participants.")
        N.append("Under section 72 of the Act read with Rule 19(1) of the Companies (Share Capital and Debentures) Rules, 2014, Members holding shares in physical "
                 "form may file their nomination in Form SH-13 with the Registrar and Share Transfer Agent; Members holding shares in electronic form may file it "
                 "with their Depository Participants.")
        N.append("Members who have not registered their e-mail addresses are requested to register them with their Depository Participants (electronic holdings) "
                 "or the Registrar and Share Transfer Agent (physical holdings) to receive the Annual Report, notices and other communications electronically.")
    N += lines(F.v("additional_notes"))
    N.append(f"Subject to receipt of the requisite number of votes, the resolutions shall be deemed to be passed on the date of the AGM, {F.date('agm_date', weekday=True)}.")
    for i, x in enumerate(N, 1):
        doc.item(f"{i}.", x, 0)

    # ---- explanatory statement: same item numbers as the notice
    if special:
        doc.page_break()
        doc.title("Explanatory Statement under section 102 of the Companies Act, 2013", heading=True)
        doc.para(f"The following Explanatory Statement sets out all material facts relating to the special business mentioned in the accompanying Notice dated "
                 f"{F.date('notice_date')}.")
        es = blocks(F.v("explanatory_statement")) if re.search(r"(?m)^\s*-{3,}\s*$", str(F.v("explanatory_statement") or "")) \
            else ([str(F.v("explanatory_statement")).strip()] if F.has("explanatory_statement") else [])
        if len(es) != len(special):
            F.gap(f"Explanatory statement: {len(special)} special business item(s) but {len(es)} statement block(s); give one block per item, separated by '---'")
        for k, (title, kind, _body) in enumerate(special):
            doc.sub(f"Item No. {special_nos[k]}: {title}")
            for x in lines(es[k]) if k < len(es) else [GAP + "explanatory statement]"]:
                doc.para(x)
    if F.has("director_reappointment_details"):
        doc.page_break()
        doc.title("Annexure to the Notice", heading=True)
        doc.centre("Information about the Directors seeking appointment or re-appointment at the AGM, under "
                   + ("Regulation 36(3) of the Listing Regulations and " if F.listed else "") + "Secretarial Standard-2 on General Meetings", italic=True)
        rows = [[a.strip(), b.strip()] for a, _, b in (x.partition(":") for x in lines(F.v("director_reappointment_details")))]
        doc.table(["Particulars", "Details"], rows, widths=[6.0, 10.0])
    return doc


BUILDERS = {"auditor": build_auditor, "board": build_board, "notice": build_notice}


# ================================================================================================= tool
@tool("reports.word_export", "write", "Write the auditor's report, Board's report and AGM notice as Word files (blocked while answers are missing)")
def word_export(eng_id: int, docs: list = None, allow_draft: bool = False, actor=None):
    from . import finish
    probe = Facts(eng_id, actor)
    if docs is None:
        docs = list(DOCS) if probe.profile["is_company"] else ["auditor"]
    else:
        docs = list(docs)
    bad = [d for d in docs if d not in DOCS]
    if bad:
        raise ValueError(f"Unknown document(s): {', '.join(bad)}; choose from {', '.join(DOCS)}")
    if not probe.profile["is_company"] and any(d in ("board", "notice") for d in docs):
        raise ValueError("The Board's report and AGM notice are only for companies")
    out = {}
    for name in docs:
        F = Facts(eng_id, actor)
        doc = BUILDERS[name](F)
        missing = sorted(set(F.missing))
        res = {"missing": missing}
        if name == "notice":
            res["date_checks"] = date_checks(F)
        if missing and not allow_draft:
            res.update(written=False, path=None)
        else:
            if missing:
                G = Facts(eng_id, actor)
                G.draft_count = len(missing)
                doc = BUILDERS[name](G)
            safe = re.sub(r"[^A-Za-z0-9]+", "_", F.company).strip("_")
            fn = f"{safe}_FY{F.fy_label}_{FILE_TITLES[name]}{'_DRAFT' if missing else ''}.docx"
            path = os.path.join(finish.exports_dir(eng_id), fn)
            doc.save(path)
            res.update(written=True, path=path, draft=bool(missing))
        out[name] = res
    return {"documents": out, "ok": all(r["written"] and not r.get("draft") for r in out.values())}

