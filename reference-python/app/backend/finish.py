"""Finish (S10): exports (Excel, Word, PDF), edits of drafts with a log, maker / checker sign-off and lock, year-end
rollover, and the portable client file (export and import).

* Exports read the statements exactly as persisted by statements.generate (fs_line, note), so the exported figures are
  the figures on screen. An export is refused unless the saved statements are current and every tie-out passed.
* Sign-off (approve class) needs: frozen TB, approved statements, current statements, and the review agent finding
  nothing open. It locks the engagement: every write, propose or approve tool except the finish tools refuses (see
  harness.call_as) until an administrator unlocks it with a reason. The unlock is logged.
* Rollover creates next year's engagement from a locked one: mappings, the prior-year column (carried per ledger key and
  filled in when the new trial balance is imported), the asset register rolled forward. Nothing is posted.
"""
import base64
import csv
import datetime as _dt
import hashlib
import io
import json
import os
import re
import zipfile

from . import db, fixedassets, intake, profile, settings, statements
from .agents import engagement as ag
from .harness import tool
from .intake import _eng_or_403

TITLES = {"BS": "Balance Sheet", "PL": "Statement of Profit and Loss", "OCI": "Statement of Other Comprehensive Income",
          "SOCE": "Statement of Changes in Equity", "CF": "Cash Flow Statement"}
ORDER = ["BS", "PL", "OCI", "CF", "SOCE"]
UNIT_LABEL = {"rupees": "Amount in Rupees", "thousands": "Amount in Rupees thousands", "lakhs": "Amount in Rupees lakhs",
              "crores": "Amount in Rupees crores"}
DOC_TYPES = ("AUDITOR_REPORT", "BOARD_REPORT", "AGM_NOTICE")


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


def inr(v):
    """Indian digit grouping, two decimals, brackets for negatives, a dash for nil, blank for none."""
    if v is None:
        return ""
    if abs(v) < 0.005:
        return "-"
    s = f"{abs(v):.2f}"
    whole, frac = s.split(".")
    if len(whole) > 3:
        head, tail = whole[:-3], whole[-3:]
        parts = []
        while len(head) > 2:
            parts.insert(0, head[-2:])
            head = head[:-2]
        if head:
            parts.insert(0, head)
        whole = ",".join(parts + [tail])
    return f"({whole}.{frac})" if v < 0 else f"{whole}.{frac}"


_CTRL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f]")


def _clean(o):
    """Strip control characters from every string (they break Excel and Word files)."""
    if isinstance(o, str):
        return _CTRL.sub("", o)
    if isinstance(o, list):
        return [_clean(x) for x in o]
    if isinstance(o, dict):
        return {k: _clean(v) for k, v in o.items()}
    return o


def xl_format(v):
    """Excel number format with Indian grouping chosen for the size of this value (brackets for negatives)."""
    n = len(str(int(abs(v))))
    core = "0.00" if n <= 3 else "\\,".join(["##"] * ((n - 2) // 2) + ["##0"]) + ".00"
    return f"({core})" if v < 0 else core


def _eset(eng_id):
    return ag._eset(eng_id)


def _locked(eng_id):
    r = db.q1("SELECT status FROM engagement WHERE id=?", (eng_id,))
    return bool(r) and r["status"] == "locked"


def exports_dir(eng_id):
    d = os.path.join(db.DATA_DIR, "engagements", str(eng_id), "exports")
    os.makedirs(d, exist_ok=True)
    return d


# ------------------------------------------------------------------------------------------------- pack to export
def load_pack(eng_id):
    ok, why = statements.fs_current(eng_id)
    if not ok:
        raise ValueError(f"Cannot export: {why}")
    e = db.q1("SELECT * FROM engagement WHERE id=?", (eng_id,))
    client = db.q1("SELECT name FROM client WHERE id=?", (e["client_id"],))["name"]
    rows = db.q("SELECT statement, head AS kind, label, note, amount, py_amount FROM fs_line WHERE eng_id=? ORDER BY sort_order", (eng_id,))
    st = {}
    for r in rows:
        st.setdefault(r["statement"], []).append(r)
    notes = [json.loads(n["body"]) for n in db.q("SELECT body FROM note WHERE eng_id=? ORDER BY id", (eng_id,))]
    ties = db.q1("SELECT value FROM fact WHERE eng_id=? AND key='_fs_ties'", (eng_id,))
    s = _eset(eng_id)
    cin = db.q1("SELECT value FROM fact WHERE eng_id=? AND key='cin'", (eng_id,))
    fy_end = f"31 March {int(e['fy'][:4]) + 1}"
    signed = s.get("signoff")
    from . import masters_loader
    ptitle = statements.PL_TITLE.get(masters_loader.format_for_engagement(e["entity_type"], e["division"]))
    return _clean({"extra": _extra_sections(eng_id), "titles": {"PL": ptitle} if ptitle else {}, "eng": e, "client": client, "cin": json.loads(cin["value"]) if cin else None, "fy_end": fy_end,
            "units": UNIT_LABEL[s.get("units") or "rupees"], "statements": st, "notes": notes,
            "ties": json.loads(ties["value"]) if ties else [], "signoff": signed,
            "status": ("Signed off by %s on %s" % (signed["by"], signed["at"])) if signed and _locked(eng_id) else "DRAFT - not signed off",
            "drafts": _drafts(eng_id)})


def _extra_sections(eng_id):
    """Receipts and Payments and the consolidated statements, only when generated and still current."""
    from . import consol, rp
    out = []
    try:
        r = rp.get(eng_id)
    except ValueError:
        r = None
    if r and r.get("generated") and r.get("current") and not r.get("blocked"):
        st = r["statement"]
        out.append({"sheet": "R&P", "title": st["title"], "rows": st["rows"]})
    try:
        c = consol.get(eng_id)
    except ValueError:
        c = None
    if c and c.get("generated") and c.get("current") and not c.get("blocked"):
        fy_end = f"31 March {int(c['fy'][:4]) + 1}"
        for key, st in c["statements"].items():
            out.append({"sheet": f"Consol {key}", "title": f"{st['title']} {'as at' if key == 'BS' else 'for the year ended'} {fy_end}", "rows": st["rows"]})
    return out


def _drafts(eng_id):
    out = {}
    for d in db.q("SELECT doc_type, path FROM document WHERE eng_id=?", (eng_id,)):
        if d["doc_type"] in DOC_TYPES:
            try:
                out[d["doc_type"]] = open(d["path"], encoding="utf-8").read()
            except OSError:
                pass
    return out


def _head(pk, key):
    t = pk.get("titles", {}).get(key) or TITLES[key]
    return f"{t} as at {pk['fy_end']}" if key == "BS" else f"{t} for the year ended {pk['fy_end']}"


def _has_py(rows):
    return any(r["py_amount"] is not None for r in rows)


# ------------------------------------------------------------------------------------------------- Excel
def build_xlsx(pk, path):
    import openpyxl
    from openpyxl.styles import Alignment, Font
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Cover"
    for i, line in enumerate([pk["client"], f"Financial statements for the year ended {pk['fy_end']}", pk["units"], pk["status"],
                              f"CIN: {pk['cin']}" if pk["cin"] else "", f"Statements fingerprint: {statements.fs_hash(pk['eng']['id'])}"], 1):
        ws.cell(i, 1, line).font = Font(bold=(i <= 2))
    ws.column_dimensions["A"].width = 90
    def put(c, v):
        c.value = v
        if v is not None:
            c.number_format = xl_format(v)
            c.alignment = Alignment(horizontal="right")

    for key in [k for k in ORDER if k in pk["statements"]]:
        rows = pk["statements"][key]
        ws = wb.create_sheet(key)
        ws.append([_head(pk, key)])
        ws["A1"].font = Font(bold=True)
        py = _has_py(rows)
        ws.append(["Particulars", "Note", "Current year"] + (["Previous year"] if py else []))
        for c in ws[2]:
            c.font = Font(bold=True)
        for r in rows:
            ws.append([r["label"], r["note"], None] + ([None] if py else []))
            n = ws.max_row
            if r["kind"] in ("sec", "group", "sub", "total"):
                for c in ws[n]:
                    c.font = Font(bold=True)
            if r["amount"] is not None:
                put(ws.cell(n, 3), r["amount"])
            if py and r["py_amount"] is not None:
                put(ws.cell(n, 4), r["py_amount"])
        ws.column_dimensions["A"].width = 70
        ws.column_dimensions["C"].width = 20
        ws.column_dimensions["D"].width = 20
    for sec in pk.get("extra", []):
        rows = sec["rows"]
        ws = wb.create_sheet(sec["sheet"])
        ws.append([sec["title"]])
        ws["A1"].font = Font(bold=True)
        py = _has_py(rows)
        ws.append(["Particulars", "Note", "Current year"] + (["Previous year"] if py else []))
        for c in ws[2]:
            c.font = Font(bold=True)
        for r in rows:
            ws.append([r["label"], r.get("note"), None] + ([None] if py else []))
            n = ws.max_row
            if r["kind"] in ("sec", "group", "sub", "total"):
                for c in ws[n]:
                    c.font = Font(bold=True)
            if r.get("amount") is not None:
                put(ws.cell(n, 3), r["amount"])
            if py and r.get("py_amount") is not None:
                put(ws.cell(n, 4), r["py_amount"])
        ws.column_dimensions["A"].width = 70
        ws.column_dimensions["C"].width = 20
        ws.column_dimensions["D"].width = 20
    ws = wb.create_sheet("Notes")
    ws.append(["Note", "Particulars", "Current year", "Previous year"])
    for c in ws[1]:
        c.font = Font(bold=True)
    for n in pk["notes"]:
        ws.append([n["no"], n["title"]])
        ws[ws.max_row][1].font = Font(bold=True)
        for r in n["rows"]:
            ws.append([None, r["label"], None, None])
            if r["amount"] is not None:
                put(ws.cell(ws.max_row, 3), r["amount"])
            if r.get("py_amount") is not None:
                put(ws.cell(ws.max_row, 4), r["py_amount"])
        ws.append([None, "Total", None, None])
        put(ws.cell(ws.max_row, 3), n["total"])
        if n.get("py_total") is not None:
            put(ws.cell(ws.max_row, 4), n["py_total"])
    ws.column_dimensions["B"].width = 80
    ws.column_dimensions["C"].width = 20
    ws.column_dimensions["D"].width = 20
    ws = wb.create_sheet("Tie-outs")
    ws.append(["Check", "Left", "Right", "Difference", "Result"])
    for t in pk["ties"]:
        ws.append([t["what"], t["left"], t["right"], t["diff"], "Pass" if t["ok"] else "FAIL"])
    ws.column_dimensions["A"].width = 80
    for sheet in wb.worksheets:      # text that starts like a formula stays text
        for row in sheet.iter_rows():
            for c in row:
                if isinstance(c.value, str) and c.value[:1] in ("=", "+", "-", "@"):
                    c.data_type = "s"
    wb.save(path)


# ------------------------------------------------------------------------------------------------- Word
def _md_blocks(text):
    for line in text.splitlines():
        s = line.rstrip()
        if not s.strip() or s.strip().startswith("<!--"):
            continue
        s = s.replace("**", "")
        if s.startswith("#"):
            lvl = len(s) - len(s.lstrip("#"))
            yield ("h", min(lvl, 3), s.lstrip("# ").strip())
        elif s.lstrip().startswith("- "):
            yield ("li", 0, s.lstrip()[2:])
        elif s.startswith(">"):
            yield ("p", 0, s.lstrip("> ").strip())
        else:
            yield ("p", 0, s.strip())


def build_docx(pk, path):
    from docx import Document
    from docx.enum.text import WD_ALIGN_PARAGRAPH
    d = Document()
    d.add_heading(pk["client"], 0)
    d.add_paragraph(f"Financial statements for the year ended {pk['fy_end']}")
    d.add_paragraph(pk["units"])
    p = d.add_paragraph(pk["status"])
    p.runs[0].bold = True

    def table(headers, data, bold_rows=()):
        t = d.add_table(rows=1, cols=len(headers))
        t.style = "Table Grid"
        for i, h in enumerate(headers):
            t.rows[0].cells[i].text = h
            t.rows[0].cells[i].paragraphs[0].runs[0].bold = True
        for ri, row in enumerate(data):
            cells = t.add_row().cells
            for i, v in enumerate(row):
                cells[i].text = "" if v is None else str(v)
                if i >= 1:
                    cells[i].paragraphs[0].alignment = WD_ALIGN_PARAGRAPH.RIGHT
                if ri in bold_rows:
                    for run in cells[i].paragraphs[0].runs:
                        run.bold = True

    for key in [k for k in ORDER if k in pk["statements"]]:
        rows = pk["statements"][key]
        d.add_page_break()
        d.add_heading(_head(pk, key), 1)
        py = _has_py(rows)
        table(["Particulars", "Note", "Current year"] + (["Previous year"] if py else []),
              [[r["label"], r["note"], inr(r["amount"])] + ([inr(r["py_amount"])] if py else []) for r in rows],
              bold_rows={i for i, r in enumerate(rows) if r["kind"] in ("sec", "group", "sub", "total")})
    for sec in pk.get("extra", []):
        rows = sec["rows"]
        d.add_page_break()
        d.add_heading(sec["title"], 1)
        py = _has_py(rows)
        table(["Particulars", "Note", "Current year"] + (["Previous year"] if py else []),
              [[r["label"], r.get("note"), inr(r.get("amount"))] + ([inr(r.get("py_amount"))] if py else []) for r in rows],
              bold_rows={i for i, r in enumerate(rows) if r["kind"] in ("sec", "group", "sub", "total")})
    if pk["notes"]:
        d.add_page_break()
        d.add_heading("Notes", 1)
        for n in pk["notes"]:
            d.add_heading(f"Note {n['no']}: {n['title']}", 2)
            py = n.get("py_total") is not None
            table(["Particulars", "Current year"] + (["Previous year"] if py else []),
                  [[r["label"], inr(r["amount"])] + ([inr(r.get("py_amount"))] if py else []) for r in n["rows"]]
                  + [["Total", inr(n["total"])] + ([inr(n.get("py_total"))] if py else [])], bold_rows={len(n["rows"])})
    for typ in DOC_TYPES:
        if typ in pk["drafts"]:
            d.add_page_break()
            for kind, lvl, txt in _md_blocks(pk["drafts"][typ]):
                if kind == "h":
                    d.add_heading(txt, lvl)
                elif kind == "li":
                    d.add_paragraph(txt, style="List Bullet")
                else:
                    d.add_paragraph(txt)
    d.save(path)


# ------------------------------------------------------------------------------------------------- PDF
def build_pdf(pk, path):
    from reportlab.lib import colors
    from reportlab.lib.pagesizes import A4
    from reportlab.lib.styles import getSampleStyleSheet
    from reportlab.lib.units import mm
    from reportlab.platypus import PageBreak, Paragraph, SimpleDocTemplate, Spacer, Table, TableStyle
    from xml.sax.saxutils import escape
    ss = getSampleStyleSheet()
    story = [Paragraph(escape(pk["client"]), ss["Title"]), Paragraph(escape(f"Financial statements for the year ended {pk['fy_end']}"), ss["Normal"]),
             Paragraph(escape(pk["units"]), ss["Normal"]), Paragraph("<b>%s</b>" % escape(pk["status"]), ss["Normal"])]

    def tbl(headers, data, bold_rows):
        t = Table([headers] + data, colWidths=[None] + [32 * mm] * (len(headers) - 1) if len(headers) > 2 else None, repeatRows=1)
        style = [("FONTNAME", (0, 0), (-1, 0), "Helvetica-Bold"), ("FONTSIZE", (0, 0), (-1, -1), 8.5), ("ALIGN", (1, 0), (-1, -1), "RIGHT"),
                 ("LINEBELOW", (0, 0), (-1, 0), 0.8, colors.black)]
        for i in bold_rows:
            style += [("FONTNAME", (0, i + 1), (-1, i + 1), "Helvetica-Bold"), ("LINEABOVE", (0, i + 1), (-1, i + 1), 0.4, colors.grey)]
        t.setStyle(TableStyle(style))
        return t

    for key in [k for k in ORDER if k in pk["statements"]]:
        rows = pk["statements"][key]
        py = _has_py(rows)
        story += [PageBreak(), Paragraph(escape(_head(pk, key)), ss["Heading2"]), Spacer(1, 4)]
        data = [[Paragraph(escape(r["label"]), ss["BodyText"]), "" if r["note"] is None else str(r["note"]), inr(r["amount"])] + ([inr(r["py_amount"])] if py else []) for r in rows]
        story.append(tbl(["Particulars", "Note", "Current year"] + (["Previous year"] if py else []), data,
                         [i for i, r in enumerate(rows) if r["kind"] in ("sec", "group", "sub", "total")]))
    for sec in pk.get("extra", []):
        rows = sec["rows"]
        py = _has_py(rows)
        story += [PageBreak(), Paragraph(escape(sec["title"]), ss["Heading2"]), Spacer(1, 4)]
        data = [[Paragraph(escape(r["label"]), ss["BodyText"]), "" if r.get("note") is None else str(r["note"]), inr(r.get("amount"))] + ([inr(r.get("py_amount"))] if py else []) for r in rows]
        story.append(tbl(["Particulars", "Note", "Current year"] + (["Previous year"] if py else []), data,
                         [i for i, r in enumerate(rows) if r["kind"] in ("sec", "group", "sub", "total")]))
    if pk["notes"]:
        story += [PageBreak(), Paragraph("Notes", ss["Heading2"])]
        for n in pk["notes"]:
            py = n.get("py_total") is not None
            data = [[Paragraph(escape(r["label"]), ss["BodyText"]), inr(r["amount"])] + ([inr(r.get("py_amount"))] if py else []) for r in n["rows"]]
            data.append(["Total", inr(n["total"])] + ([inr(n.get("py_total"))] if py else []))
            story += [Paragraph(escape(f"Note {n['no']}: {n['title']}"), ss["Heading4"]),
                      tbl(["Particulars", "Current year"] + (["Previous year"] if py else []), data, [len(data) - 1]), Spacer(1, 6)]
    for typ in DOC_TYPES:
        if typ in pk["drafts"]:
            story.append(PageBreak())
            for kind, lvl, txt in _md_blocks(pk["drafts"][typ]):
                story.append(Paragraph(escape(("• " if kind == "li" else "") + txt), ss["Heading%d" % (lvl + 1)] if kind == "h" else ss["BodyText"]))

    def footer(c, doc):
        c.setFont("Helvetica", 7.5)
        c.drawString(15 * mm, 8 * mm, f"{pk['client']} - {pk['status']}")
        c.drawRightString(195 * mm, 8 * mm, f"Page {doc.page}")
    SimpleDocTemplate(path, pagesize=A4, leftMargin=15 * mm, rightMargin=15 * mm, topMargin=15 * mm, bottomMargin=16 * mm).build(story, onFirstPage=footer, onLaterPages=footer)


BUILDERS = {"xlsx": build_xlsx, "docx": build_docx, "pdf": build_pdf}


def _fname(pk, ext):
    base = re.sub(r"[^A-Za-z0-9_.-]+", "_", f"{pk['client']}_FY{pk['eng']['fy']}_FS").strip("_")
    return f"{base}{'' if pk['status'].startswith('Signed') else '_DRAFT'}.{ext}"


def _sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 16), b""):
            h.update(b)
    return h.hexdigest()


@tool("finish.export", "write", "Export the current statements, notes and drafts to Excel, linked Excel, Word, Word reports or PDF")
def export(eng_id: int, fmt: str, actor=None):
    _eng_or_403(eng_id, actor)
    if fmt in ("linked_xlsx", "xl_linked"):
        ok, why = statements.fs_current(eng_id)
        if not ok:
            raise ValueError(f"Cannot export: {why}")
        from . import client as client_master
        res = client_master.linked_export_styled(eng_id, _eset(eng_id).get("units") or "rupees", actor=actor)
        res["signed_off"] = _locked(eng_id)
        return res
    if fmt == "word_reports":
        ok, why = statements.fs_current(eng_id)
        if not ok:
            raise ValueError(f"Cannot export: {why}")
        from . import word_reports
        res = word_reports.word_export(eng_id, allow_draft=not _locked(eng_id), actor=actor)
        return {"documents": res["documents"], "ok": res["ok"], "signed_off": _locked(eng_id)}
    if fmt not in BUILDERS:
        raise ValueError("Format must be xlsx, linked_xlsx, docx, word_reports or pdf")
    pk = load_pack(eng_id)
    path = os.path.join(exports_dir(eng_id), _fname(pk, fmt))
    BUILDERS[fmt](pk, path)
    sha = _sha(path)
    db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
         (eng_id, "export", 0, fmt, None, sha, actor, None, pk["status"], _now()))
    return {"name": os.path.basename(path), "path": path, "sha256": sha, "bytes": os.path.getsize(path),
            "download": f"/api/download/{eng_id}/{os.path.basename(path)}", "signed_off": pk["status"].startswith("Signed")}


@tool("finish.exports", "read", "Files already exported for this engagement")
def exports(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    d = exports_dir(eng_id)
    return {"files": [{"name": f, "bytes": os.path.getsize(os.path.join(d, f)), "download": f"/api/download/{eng_id}/{f}"} for f in sorted(os.listdir(d))]}


# ------------------------------------------------------------------------------------------------- edits and log
@tool("finish.edit_document", "write", "Replace the text of a draft report; the previous text is kept and the change is logged")
def edit_document(eng_id: int, doc_type: str, text: str, reason: str, actor=None):
    _eng_or_403(eng_id, actor)
    if doc_type not in DOC_TYPES:
        raise ValueError("Choose the auditor's report, the Board's report or the AGM notice")
    if len((reason or "").strip()) < 5:
        raise ValueError("Give the reason for the edit")
    if not (text or "").strip():
        raise ValueError("The text cannot be empty")
    d = db.q1("SELECT * FROM document WHERE eng_id=? AND doc_type=?", (eng_id, doc_type))
    if not d:
        raise ValueError("That draft has not been created yet")
    old = open(d["path"], encoding="utf-8").read()
    hist = os.path.join(os.path.dirname(d["path"]), "history")
    os.makedirs(hist, exist_ok=True)
    with open(os.path.join(hist, f"{doc_type.lower()}-{_dt.datetime.now():%Y%m%d-%H%M%S}.md"), "w", encoding="utf-8") as f:
        f.write(old)
    with open(d["path"], "w", encoding="utf-8") as f:
        f.write(text)
    new_sha = hashlib.sha256(text.encode("utf-8")).hexdigest()
    with db.tx():
        db.x("UPDATE document SET sha256=?, edited=1 WHERE id=?", (new_sha, d["id"]))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "document", d["id"], doc_type, d["sha256"], new_sha, actor, None, reason.strip(), _now()))
    return {"ok": True, "sha256": new_sha}


@tool("finish.get_document", "read", "Text of a draft report")
def get_document(eng_id: int, doc_type: str, actor=None):
    _eng_or_403(eng_id, actor)
    d = db.q1("SELECT path FROM document WHERE eng_id=? AND doc_type=?", (eng_id, doc_type))
    if not d or doc_type not in DOC_TYPES:
        raise ValueError("That draft has not been created yet")
    return {"text": open(d["path"], encoding="utf-8").read()}


@tool("finish.edit_log", "read", "Every logged edit, export, sign-off and unlock on this engagement")
def edit_log(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    return {"rows": db.q("SELECT * FROM edit_log WHERE eng_id=? ORDER BY id DESC", (eng_id,))}


# ------------------------------------------------------------------------------------------------- sign-off and lock
def signoff_blockers(eng_id, run_review=False):
    why = []
    if not ag.is_frozen(eng_id):
        why.append("The trial balance is not frozen")
    if not ag.is_approved(eng_id):
        why.append("The statements are not approved")
    if run_review:
        ag.run_agent(eng_id, "review", actor="agent")
    n = db.q1("SELECT COUNT(*) n FROM finding WHERE eng_id=? AND status='open'", (eng_id,))["n"]
    if n:
        why.append(f"{n} finding(s) are open")
    return why


@tool("finish.status", "read", "Sign-off, lock and what still stands in the way")
def status(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    s = _eset(eng_id)
    return {"locked": _locked(eng_id), "signoff": s.get("signoff"), "blockers": signoff_blockers(eng_id) if not _locked(eng_id) else [],
            "frozen": ag.is_frozen(eng_id), "approved": ag.is_approved(eng_id)}


@tool("finish.signoff", "approve", "Checker's sign-off: runs the review, then locks the engagement")
def signoff(eng_id: int, note: str = "", actor=None):
    _eng_or_403(eng_id, actor)
    if _locked(eng_id):
        raise ValueError("Already signed off and locked")
    why = signoff_blockers(eng_id, run_review=True)
    if why:
        raise ValueError("Cannot sign off: " + "; ".join(why))
    s = _eset(eng_id)
    same_ok = str(settings.office_get("signoff_same_person_allowed", "")).strip().lower() in ("1", "true", "yes")
    if s.get("approved_by") and actor == s.get("approved_by") and not same_ok:
        raise ValueError("The person who approved the statements cannot also sign off; ask another checker or administrator "
                         "(a one-person office may set the office setting signoff_same_person_allowed)")
    rec = {"by": actor, "at": _now(), "note": (note or "").strip(), "approved_by": s.get("approved_by"), "frozen_by": s.get("frozen_by"),
           "stamp": statements.stamp(eng_id), "fs_hash": statements.fs_hash(eng_id)}
    with db.tx():
        ag._eset_put(eng_id, signoff=rec)
        db.x("UPDATE engagement SET status='locked' WHERE id=?", (eng_id,))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "engagement", eng_id, "status", "open", "locked", actor, None, rec["note"] or "sign-off", rec["at"]))
    try:
        profile.backup_now("signoff")
    except Exception:  # noqa: BLE001 - a failed backup never undoes a sign-off; it is reported
        rec["backup"] = "failed"
    return rec


@tool("finish.unlock", "admin", "Administrator lifts the lock, with a reason (also withdraws the sign-off)")
def unlock(eng_id: int, reason: str, actor=None):
    _eng_or_403(eng_id, actor)
    if len((reason or "").strip()) < 5:
        raise ValueError("Give the reason for unlocking")
    if not _locked(eng_id):
        raise ValueError("The engagement is not locked")
    with db.tx():
        ag._eset_put(eng_id, signoff=None, approved=None, approved_fs=None)
        db.x("UPDATE engagement SET status='open' WHERE id=?", (eng_id,))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "engagement", eng_id, "status", "locked", "open", actor, None, reason.strip(), _now()))
        d = exports_dir(eng_id)
        aside = os.path.join(d, "superseded")
        for f in os.listdir(d):    # files made while signed off are no longer the signed figures
            if os.path.isfile(os.path.join(d, f)) and "_DRAFT." not in f:
                os.makedirs(aside, exist_ok=True)
                os.replace(os.path.join(d, f), os.path.join(aside, f"{_dt.datetime.now():%Y%m%d-%H%M%S}-{f}"))
    return {"ok": True}


# ------------------------------------------------------------------------------------------------- rollover
_OCI_RESERVE_SUB = "other items of other comprehensive income"


def _carry_targets(lines):
    """Where last year's profit (and OCI) lands in next year's opening equity, found by meaning in the master.
    Returns (profit_target, folded, oci_target). `folded` is the set of codes that all roll into profit_target's opening
    (a capital / current account laid out as 'balance b/f', 'Add: profit', 'Less: drawings')."""
    prof = [ln for ln in lines.values() if ln["statement"] == "BS" and ln.get("cf_class") == "PROFIT"]
    if len(prof) != 1:
        return None, set(), None
    p = prof[0]
    folded, target = set(), p
    if (p.get("sub_heading") or "").lower().startswith("add:"):
        same = [ln for ln in lines.values() if ln["statement"] == "BS" and (ln["group"], ln["heading"]) == (p["group"], p["heading"])]
        bf = sorted((ln for ln in same if "beginning of the year" in (ln.get("sub_heading") or "").lower()), key=lambda x: x["order"])
        if bf:
            target, folded = bf[0], {ln["code"] for ln in same}
    oci = None
    if p["heading"] == "Other equity":
        oci = next((ln for ln in lines.values() if ln["statement"] == "BS" and ln["heading"] == p["heading"]
                    and (ln.get("sub_heading") or "").lower().startswith(_OCI_RESERVE_SUB)), None)
    return target, folded, oci


_MULTI_OWNER = ("PART", "AOP")      # the profit belongs to several partners / members, never to one ledger by default
_OCI_ROUTES = (("remeasurement", "defined benefit"), ("equity instruments through other comprehensive income",),
               ("debt instruments through other comprehensive income",), ("revaluation surplus",), ("cash flow hedge",),
               ("exchange differences",))


def parse_profit_ratio(text):
    """'A current account:60, B current account:40' -> {'a current account': 0.6, ...}. Names are the partners' (members')
    ledger names as in the trial balance; the numbers are any positive shares and are scaled to 1. None when unusable."""
    shares = {}
    for part in (text or "").replace(";", ",").replace("\n", ",").split(","):
        if not part.strip():
            continue
        name, sep, val = part.rpartition(":")
        name = " ".join(name.split()).lower()
        try:
            v = float(val.strip().rstrip("%"))
        except ValueError:
            return None
        if not sep or not name or name in shares or v < 0 or v != v:
            return None
        shares[name] = v
    total = sum(shares.values())
    if not shares or total <= 0:
        return None
    return {k: v / total for k, v in shares.items()}


def _oci_reserves(lines, fallback):
    """OCI line code -> the Other equity reserve it accumulates in, matched by meaning in the master; anything without a
    reserve of its own goes to the fallback ('Other items of other comprehensive income')."""
    reserves = [ln for ln in lines.values() if ln["statement"] == "BS" and ln["heading"] == "Other equity"]
    route = {}
    for ln in lines.values():
        if ln["statement"] != "OCI" or ln.get("cf_class") == "TAX":
            continue
        sub = (ln.get("sub_heading") or "").lower()
        keys = next((k for k in _OCI_ROUTES if all(w in sub for w in k)), None)
        hit = [r for r in reserves if keys and all(w in (r.get("sub_heading") or "").lower() for w in keys)]
        route[ln["code"]] = hit[0] if len(hit) == 1 else fallback
    return route


def _opening_balances(old_rows, maps, lines, pat, oci, fmt=None, ratio_text=None, fy=""):
    """Opening balance (signed like the TB) for each prior-year ledger, extra ledgers for amounts that have no ledger of their
    own to open in, and findings the user must clear. Opening = prior closing + prior profit after tax (+ OCI, reserve by
    reserve, for Division II). For partners / members each ledger opens at its own closing and the profit is shared by the
    profit_ratio fact; without one it waits on its own 'to be allocated' ledger."""
    opening = {}
    for t in old_rows:
        m = maps.get(t["id"])
        ln = lines.get(m["code"]) if m else None
        opening[t["id"]] = float(t["final_closing"] or 0) if (ln and ln["statement"] == "BS") else 0.0
    target, folded, oci_t = _carry_targets(lines)
    extras, findings = [], []

    def sign(ln):
        return 1 if (ln.get("normal_balance") or "DR") == "DR" else -1

    def ledgers_of(codes):
        return [t for t in old_rows if maps.get(t["id"]) and maps[t["id"]]["code"] in codes]

    def signed(ln, amount):
        return round(amount * sign(ln) * statements._gs(ln), 2)

    def credit(ln, amount, absorb, name):
        if absorb:
            for t in ledgers_of(absorb):
                opening[t["id"]] = 0.0
        host = ledgers_of({ln["code"]})
        if host:
            opening[host[0]["id"]] = round(opening[host[0]["id"]] + signed(ln, amount), 2)
        elif round(signed(ln, amount), 2):
            extras.append({"ln": ln, "opening": signed(ln, amount), "name": name})

    if target is not None and fmt in _MULTI_OWNER:
        pat = round(float(pat), 2)
        hosts = ledgers_of({target["code"]})
        names = [" ".join((t["ledger_name"] or "").split()).lower() for t in hosts]
        shares = parse_profit_ratio(ratio_text)
        usable = bool(shares) and len(set(names)) == len(names) and set(shares) == set(names)
        if pat and usable:
            total, left = signed(target, pat), signed(target, pat)
            for i, (t, nm) in enumerate(zip(hosts, names)):
                part = left if i == len(hosts) - 1 else round(total * shares[nm], 2)
                left = round(left - part, 2)
                opening[t["id"]] = round(opening[t["id"]] + part, 2)
        elif pat and fmt == "AOP" and len(hosts) == 1 and not ratio_text:
            opening[hosts[0]["id"]] = round(opening[hosts[0]["id"]] + signed(target, pat), 2)     # a single members' fund
        elif pat:
            label = f"Profit for FY {fy} to be allocated"
            extras.append({"ln": target, "opening": signed(target, pat), "name": label})
            why = ("the profit_ratio fact on last year's engagement does not name exactly these ledgers: "
                   + ", ".join(t["ledger_name"] for t in hosts)) if ratio_text else "no profit-sharing ratio (profit_ratio fact) was recorded"
            findings.append({"code": "rollover_profit_unallocated", "amount": pat,
                             "title": f"Allocate last year's profit of {pat:,.2f} rupees among the partners / members",
                             "detail": f"It opens on the ledger '{label}' because {why}. Each partner's / member's account opens "
                                       "at its own closing balance; move this amount into their accounts in the agreed ratio."})
        moved = [t for t in ledgers_of(folded - {target["code"]}) if float(t["final_closing"] or 0)]
        if moved:
            findings.append({"code": "rollover_movements_carried", "amount": None,
                             "title": "Close last year's share-of-profit and drawings ledgers into each account",
                             "detail": "These ledgers open at their own closing balance, not merged into any one account: "
                                       + ", ".join(t["ledger_name"] for t in moved) + "."})
    elif target is not None:
        carried = 0.0
        for t in ledgers_of(folded):
            ln = lines[maps[t["id"]]["code"]]
            carried += float(t["final_closing"] or 0) * sign(ln) * statements._gs(ln)
        credit(target, round(carried, 2) + float(pat), folded, f"Opening balance b/f (profit of FY {fy})")
    if oci_t is not None and oci != 0:
        route = _oci_reserves(lines, oci_t)
        by_reserve, tax = {}, {}
        for t in old_rows:
            ln = lines.get(maps[t["id"]]["code"]) if maps.get(t["id"]) else None
            if not ln or ln["statement"] != "OCI" or not float(t["final_closing"] or 0):
                continue
            amt = -float(t["final_closing"])     # OCI reads credit-positive
            sec = (ln["heading"] or "").split(" ")[0]
            if ln.get("cf_class") == "TAX":
                tax[sec] = tax.get(sec, 0.0) + amt
            else:
                r = route.get(ln["code"], oci_t)
                by_reserve.setdefault(r["code"], [r, 0.0, set()])
                by_reserve[r["code"]][1] += amt
                by_reserve[r["code"]][2].add(sec)
        for sec, amt in tax.items():     # tax follows its section's reserve when only one item there moved
            own = [v for v in by_reserve.values() if sec in v[2]]
            r = own[0][0] if len(own) == 1 and len(own[0][2]) == 1 else oci_t
            by_reserve.setdefault(r["code"], [r, 0.0, set()])
            by_reserve[r["code"]][1] += amt
        for r, amt, _ in by_reserve.values():
            if round(amt, 2):
                credit(r, round(amt, 2), set(), f"Opening balance b/f ({r['sub_heading'].split(' (')[0]}, OCI of FY {fy})")
    return opening, extras, findings


@tool("finish.rollover", "write", "Open next year's engagement from a signed-off one (mappings, prior-year column, asset register)")
def rollover(eng_id: int, actor=None):
    e = _eng_or_403(eng_id, actor)
    if not _locked(eng_id):
        raise ValueError("Roll over only from a signed-off (locked) engagement")
    y = int(e["fy"][:4]) + 1
    nfy = f"{y}-{str(y + 1)[2:]}"
    if db.q1("SELECT 1 x FROM engagement WHERE client_id=? AND fy=?", (e["client_id"], nfy)):
        raise ValueError(f"This client already has an engagement for {nfy}")
    s = _eset(eng_id)
    from . import fixedassets as fa, mapping_engine, masters_loader
    fmt = masters_loader.format_for_engagement(e["entity_type"], e["division"])
    lines = {ln["code"]: ln for ln in masters_loader.master_lines(fmt)}
    pack = statements._build(statements._load(eng_id, e), "rupees")["pack"]
    pat, oci = pack["pat"], pack["oci"]
    old_rows = db.q("SELECT * FROM tb_line WHERE eng_id=? ORDER BY id", (eng_id,))
    maps = {m["tb_line_id"]: m for m in db.q("SELECT * FROM mapping WHERE eng_id=?", (eng_id,))}
    from . import applicability
    ratio = (applicability.get_facts(eng_id).get("profit_ratio") or {}).get("value")
    openings, extras, findings = _opening_balances(old_rows, maps, lines, pat, oci, fmt, ratio, e["fy"])
    with db.tx():
        new_settings = {k: s[k] for k in ("units", "layout", "notes_mode") if s.get(k) is not None}
        new_settings.update({"rolled_from": eng_id, "py_profit_carried": round(float(pat), 2), "py_oci_carried": round(float(oci), 2)})
        new = db.x("INSERT INTO engagement(client_id, entity_type, division, fy, our_role, status, settings, created) VALUES (?,?,?,?,?,'open',?,?)",
                   (e["client_id"], e["entity_type"], e["division"], nfy, e["our_role"],
                    json.dumps(new_settings), _now()))
        n, ordinal = 0, {}
        for t in old_rows:
            m = maps.get(t["id"])
            k = ordinal.get(t["ledger_key"], 0)
            ordinal[t["ledger_key"]] = k + 1
            opening = openings[t["id"]]
            tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, ledger_key, opening, closing, final_closing, py_final) VALUES (?,?,?,?,?,0,0,?)",
                       (new, t["ledger_name"], t["group_name"], t["ledger_key"], opening, t["final_closing"]))
            db.x("INSERT OR REPLACE INTO py_carry(eng_id, ledger_key, py_final, ledger_name, group_name, code, opening) VALUES (?,?,?,?,?,?,?)",
                 (new, f"{t['ledger_key']}#{k}", t["final_closing"], t["ledger_name"], t["group_name"], m["code"] if (m and m["status"] == "confirmed") else None, opening))
            if m and m["status"] == "confirmed":
                db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status, ledger_key, confirmed_by, confirmed_at, note) "
                     "VALUES (?,?,?,?,1.0,'confirmed',?,?,?,?)", (new, tid, m["code"], "rollover", t["ledger_key"], actor, _now(), f"carried from FY {e['fy']}"))
            n += 1
        for x in extras:       # the equity line has no ledger of its own: last year's profit needs one to open from
            ln = x["ln"]
            name = x["name"]
            key = mapping_engine.ledger_identity(name, ln["group"])
            tid = db.x("INSERT INTO tb_line(eng_id, ledger_name, group_name, ledger_key, opening, closing, final_closing, py_final) VALUES (?,?,?,?,?,0,0,0)",
                       (new, name, ln["group"], key, x["opening"]))
            db.x("INSERT OR REPLACE INTO py_carry(eng_id, ledger_key, py_final, ledger_name, group_name, code, opening, synthetic) VALUES (?,?,?,?,?,?,?,1)",
                 (new, f"{key}#0", 0.0, name, ln["group"], ln["code"], x["opening"]))
            db.x("INSERT INTO mapping(eng_id, tb_line_id, code, source, confidence, status, ledger_key, confirmed_by, confirmed_at, note) "
                 "VALUES (?,?,?,?,1.0,'confirmed',?,?,?,?)", (new, tid, ln["code"], "rollover", key, actor, _now(), f"opening balance carried from FY {e['fy']}"))
            n += 1
        for f in findings:
            db.x("INSERT INTO finding(eng_id, source, code, severity, title, detail, amount, status, updated) VALUES (?,?,?,?,?,?,?,'open',?)",
                 (new, "rollover", f["code"], "warn", f["title"], f["detail"], f["amount"], _now()))
        # asset register rolled forward: closing becomes opening, no events
        rolled = 0
        for a in fa._asset_rows(eng_id):
            r = fa.depreciate(a, e["fy"])
            if r["cost_close"] > 0:
                db.x("INSERT INTO fa_asset(eng_id, kind, category, description, cost_open, accdep_open, life_key, life_years, life_reason, residual_pct, method, it_rate_key) "
                     "VALUES (?,?,?,?,?,?,?,?,?,?,?,?)", (new, a["kind"], a["category"], a["description"], float(r["cost_close"]), float(r["accdep_close"]),
                                                          a["life_key"], a["life_years"], a["life_reason"], a["residual_pct"], a["method"], a["it_rate_key"]))
                rolled += 1
        _, _, _, blocks, _, _ = fa.compute_all(eng_id, e["fy"])
        for b in blocks:
            db.x("INSERT OR REPLACE INTO fa_block(eng_id, rate_key, wdv_open, proceeds) VALUES (?,?,?,0)", (new, b["rate_key"], float(b["wdv_close"])))
        db.x("INSERT INTO edit_log(eng_id, tbl, row_id, field, old_value, new_value, actor, role, reason, at) VALUES (?,?,?,?,?,?,?,?,?,?)",
             (eng_id, "engagement", new, "rollover", e["fy"], nfy, actor, None, "year-end rollover", _now()))
    return {"eng_id": new, "fy": nfy, "ledgers": n, "assets": rolled, "warnings": [f["title"] for f in findings],
            "profit_carried": round(float(pat), 2), "oci_carried": round(float(oci), 2),
            "opening_reserves_carried": round(float(pat) + float(oci), 2),
            "note": "The prior-year column is carried by ledger and fills in when you import next year's trial balance. Opening reserves "
                    "(or the partners', proprietor's or members' account, or the general fund) are last year's closing balance plus last year's "
                    f"profit after tax ({float(pat):,.2f} rupees){' and other comprehensive income' if float(oci) else ''}; "
                    "an opening column in your new trial balance file overrides them."}


# ------------------------------------------------------------------------------------------------- client file
TABLES_BY_ENG = ["tb_line", "mapping", "adjustment", "tb_adjustment", "adverse_decision", "fa_asset", "fa_block", "fa_post", "fs_line",
                 "note", "document", "fact", "finding", "edit_log", "raw_file", "py_carry", "report_template",
                 "rp_import", "rp_cashbook", "rp_result", "tax_setting", "tax_item"]


def _consol_rows(eng_id):
    g = db.q1("SELECT * FROM consol_group WHERE parent_eng_id=?", (eng_id,))
    if not g:
        return None
    members = db.q("SELECT * FROM consol_member WHERE group_id=?", (g["id"],))
    elims = db.q("SELECT * FROM consol_elim WHERE group_id=?", (g["id"],))
    ids = {m["eng_id"] for m in members} | {x[k] for x in elims for k in ("eng_a", "eng_b") if x[k] is not None}
    refs = {}
    for i in ids:
        r = db.q1("SELECT c.name, c.pan, e.fy FROM engagement e JOIN client c ON c.id=e.client_id WHERE e.id=?", (i,))
        if r:
            refs[str(i)] = r
    return {"consol_group": [g], "consol_member": members, "consol_elim": elims, "eng_refs": refs,
            "consol_result": db.q("SELECT * FROM consol_result WHERE group_id=?", (g["id"],))}


@tool("finish.client_export", "write", "Write one client's whole file (all years) to a portable zip")
def client_export(client_id: int, actor=None):
    from . import settings
    ids = settings.visible_client_ids(actor)
    if ids is not None and client_id not in ids:
        from .harness import PermissionDenied
        raise PermissionDenied("This client is not assigned to you")
    c = db.q1("SELECT name, pan, settings FROM client WHERE id=?", (client_id,))
    if not c:
        raise ValueError("No such client")
    data = {"format": "finstruct-client-file-1", "exported": _now(), "client": c, "layouts": db.q("SELECT name, fmt, spec FROM layout WHERE client_id=?", (client_id,)), "engagements": []}
    files = {}
    for e in db.q("SELECT * FROM engagement WHERE client_id=? ORDER BY fy", (client_id,)):
        item = {"engagement": e, "tables": {t: db.q(f"SELECT * FROM {t} WHERE eng_id=?", (e["id"],)) for t in TABLES_BY_ENG}}
        item["consol"] = _consol_rows(e["id"])
        for d in item["tables"]["document"]:
            try:
                files[d["path"]] = base64.b64encode(open(d["path"], "rb").read()).decode()
            except OSError:
                pass
        data["engagements"].append(item)
    data["files"] = files
    raw = json.dumps(data, default=str).encode("utf-8")
    manifest = {"sha256": hashlib.sha256(raw).hexdigest(), "engagements": len(data["engagements"])}
    d = os.path.join(db.DATA_DIR, "client_files")
    os.makedirs(d, exist_ok=True)
    path = os.path.join(d, re.sub(r"[^A-Za-z0-9_.-]+", "_", c["name"]) + f"-{_dt.datetime.now():%Y%m%d-%H%M%S}.zip")
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("client.json", raw)
        z.writestr("manifest.json", json.dumps(manifest))
    return {"path": path, **manifest}


_VALID_COLS = {}


def _cols(tbl, row, skip):
    """Column names come from a file: only real columns of the real table are ever put into SQL."""
    if tbl not in _VALID_COLS:
        _VALID_COLS[tbl] = {r["name"] for r in db.q(f"PRAGMA table_info({tbl})")}
    return [k for k in row if k not in skip and k in _VALID_COLS[tbl]]


MAX_CLIENT_FILE = 500 * 2 ** 20


@tool("finish.client_import", "admin", "Load a client file written by finish.client_export (administrator)")
def client_import(path: str, actor=None):
    if not os.path.isfile(path):
        raise ValueError("That file does not exist")
    with zipfile.ZipFile(path) as z:
        if z.getinfo("client.json").file_size > MAX_CLIENT_FILE:
            raise ValueError("The client file is too large to load")
        raw = z.read("client.json")
        man = json.loads(z.read("manifest.json"))
    if hashlib.sha256(raw).hexdigest() != man["sha256"]:
        raise ValueError("The client file is damaged: its fingerprint does not match")
    data = json.loads(raw)
    if data.get("format") != "finstruct-client-file-1":
        raise ValueError("Not a FinStruct client file")
    name = data["client"]["name"]
    if db.q1("SELECT 1 x FROM client WHERE name=?", (name,)):
        base, i = f"{name} (imported {_dt.date.today():%d-%m-%Y})", 1
        name = base
        while db.q1("SELECT 1 x FROM client WHERE name=?", (name,)):
            i += 1
            name = f"{base} {i}"
    with db.tx():
        cid = db.x("INSERT INTO client(name, pan, settings) VALUES (?,?,?)", (name, data["client"]["pan"], data["client"]["settings"]))
        for L in data["layouts"]:
            db.x("INSERT INTO layout(client_id, name, fmt, spec, updated, updated_by) VALUES (?,?,?,?,?,?)", (cid, L["name"], L["fmt"], L["spec"], _now(), actor))
        engmap = {}
        for item in data["engagements"]:
            e = item["engagement"]
            es = json.loads(e["settings"] or "{}")
            es["imported_from_file"] = _now()      # the sign-off inside was not made on this install
            ne = db.x("INSERT INTO engagement(client_id, entity_type, division, fy, our_role, status, settings, created) VALUES (?,?,?,?,?,?,?,?)",
                      (cid, e["entity_type"], e["division"], e["fy"], e["our_role"], e["status"], json.dumps(es), e["created"]))
            T = item["tables"]
            idmap = {}
            for r in T["tb_line"]:
                cols = _cols("tb_line", r, ("id", "eng_id", "raw_file_id"))
                idmap[r["id"]] = db.x(f"INSERT INTO tb_line(eng_id, {', '.join(cols)}) VALUES (?, {', '.join('?' * len(cols))})", (ne, *[r[k] for k in cols]))
            for tbl in ("mapping", "tb_adjustment", "adverse_decision"):
                for r in T[tbl]:
                    if r["tb_line_id"] not in idmap:
                        continue
                    cols = _cols(tbl, r, ("id", "eng_id", "tb_line_id"))
                    db.x(f"INSERT INTO {tbl}(eng_id, tb_line_id, {', '.join(cols)}) VALUES (?, ?, {', '.join('?' * len(cols))})", (ne, idmap[r["tb_line_id"]], *[r[k] for k in cols]))
            for tbl in ("adjustment", "fa_asset", "fa_block", "fa_post", "fs_line", "note", "fact", "finding", "edit_log", "raw_file", "py_carry", "report_template",
                        "rp_import", "rp_cashbook", "rp_result", "tax_setting", "tax_item"):
                for r in T.get(tbl, []):
                    r = dict(r)
                    if tbl == "adjustment" and r.get("payload"):
                        pl = json.loads(r["payload"])
                        if pl.get("accdep_ledger_id") in idmap:
                            pl["accdep_ledger_id"] = idmap[pl["accdep_ledger_id"]]
                        r["payload"] = json.dumps(pl)
                    cols = _cols(tbl, r, ("id", "eng_id"))
                    db.x(f"INSERT OR REPLACE INTO {tbl}(eng_id, {', '.join(cols)}) VALUES (?, {', '.join('?' * len(cols))})", (ne, *[r[k] for k in cols]))
            engmap[e["id"]] = ne
            for r in T["document"]:
                npath = os.path.join(db.DATA_DIR, "engagements", str(ne), "reports", os.path.basename(r["path"]))
                os.makedirs(os.path.dirname(npath), exist_ok=True)
                if r["path"] in data["files"]:
                    with open(npath, "wb") as fh:
                        fh.write(base64.b64decode(data["files"][r["path"]]))
                db.x("INSERT INTO document(eng_id, raw_file_id, doc_type, title, path, sha256, stamp) VALUES (?,?,?,?,?,?,?)",
                     (ne, None, r["doc_type"], r["title"], npath, r["sha256"], r.get("stamp")))
        warnings = [w for w in (_import_consol(item.get("consol"), engmap, actor) for item in data["engagements"]) if w]
    return {"client_id": cid, "name": name, "engagements": len(data["engagements"]), "warnings": warnings}


def _import_consol(c, engmap, actor):
    """Subsidiaries are usually other clients' engagements: one in this file is remapped, one already on this install is
    found by its client's name (and PAN, where both sides have one) and financial year, and must be the only match. Engagement
    ids from another install mean nothing here, so an id is never kept as it is. Anything not found drops the group with a
    warning. The saved result is not carried (it would be stale against the new parent)."""
    if not c or not c["consol_group"]:
        return None
    g = c["consol_group"][0]
    refs = c.get("eng_refs") or {}

    def res(i):
        if i in engmap:
            return engmap[i]
        ref = refs.get(str(i))
        if not ref or not ref.get("name") or not ref.get("fy"):
            return None
        hits = db.q("SELECT e.id, c.pan FROM engagement e JOIN client c ON c.id=e.client_id WHERE c.name=? AND e.fy=?", (ref["name"], ref["fy"]))
        if ref.get("pan"):
            hits = [h for h in hits if not h["pan"] or h["pan"].strip().upper() == ref["pan"].strip().upper()]
        return hits[0]["id"] if len(hits) == 1 else None
    if g["parent_eng_id"] not in engmap:
        return "The consolidation group's parent engagement is not in the file; the group was not loaded."
    missing = sorted({(refs.get(str(i)) or {}).get("name") or f"engagement {i}"
                      for i in [m["eng_id"] for m in c["consol_member"]] + [x[k] for x in c["consol_elim"] for k in ("eng_a", "eng_b")]
                      if res(i) is None})
    if missing:
        return (f"Consolidation group for FY {g['fy']} was not loaded: no single matching engagement on this install for "
                f"{', '.join(missing)} (matched by client name, PAN and financial year). Set the group up again on the Consolidation screen.")
    gid = db.x("INSERT INTO consol_group(parent_eng_id, fmt, fy, updated_by, updated) VALUES (?,?,?,?,?)",
               (engmap[g["parent_eng_id"]], g["fmt"], g["fy"], actor, _now()))
    for m in c["consol_member"]:
        cols = _cols("consol_member", m, ("group_id", "eng_id"))
        db.x(f"INSERT INTO consol_member(group_id, eng_id, {', '.join(cols)}) VALUES (?, ?, {', '.join('?' * len(cols))})",
             (gid, res(m["eng_id"]), *[m[k] for k in cols]))
    for x in c["consol_elim"]:
        cols = _cols("consol_elim", x, ("id", "group_id", "eng_a", "eng_b"))
        db.x(f"INSERT INTO consol_elim(group_id, eng_a, eng_b, {', '.join(cols)}) VALUES (?, ?, ?, {', '.join('?' * len(cols))})",
             (gid, res(x["eng_a"]), res(x["eng_b"]), *[x[k] for k in cols]))
