"""Own templates for the three parts of the auditor's report (from the office's earlier prototype): the independent
auditor's report (IAR), the CARO annexure and the internal financial controls annexure (ICOFR).

Each part has a source: "builtin" (this app's draft, based on the ICAI illustration and the verified rule texts),
"custom" (the office's own Word file) or "previous" (last year's signed report). A template is read as text from the
.docx; it never overwrites the facts. Tags the office can put in a template:

  {{company}} {{fy}} {{fy_end}} {{prev_fy_end}} {{cin}} {{registered_office}} {{firm_name}} {{firm_frn}} {{partner_name}}
  {{membership_no}} {{udin}} {{place}} {{report_date}} {{opinion_type}}
  {{legal}}         the generated "Report on Other Legal and Regulatory Requirements" (section 143(3) matters and the
                    verified Rule 11 matters from the facts)
  {{signature}}     the firm / partner / UDIN / place / date block
  {{caro_annexure}} {{icofr_annexure}}   the generated annexures

A tag with no fact behind it stays visible as [[tag]]. Last year's report (source "previous") has its year-end dates
and financial-year labels rolled forward by exact text replacement; every other figure in it is listed for the person
to check, never changed.
"""
import datetime as _dt
import hashlib
import json
import re

from . import db
from .harness import tool
from .intake import _eng_or_403

PARTS = ("IAR", "CARO", "ICOFR")
MAX_TEXT = 400_000


def _now():
    return _dt.datetime.now().isoformat(timespec="seconds")


W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def _run_text(el):
    """Visible text of a paragraph or cell: runs marked hidden are skipped."""
    out = []
    for r in el.iter(W + "r"):
        rpr = r.find(W + "rPr")
        if rpr is not None and rpr.find(W + "vanish") is not None:
            continue
        out.append("".join(t.text or "" for t in r.iter(W + "t")))
    return "".join(out)


def read_docx_text(path):
    import zipfile
    with zipfile.ZipFile(path) as z:         # the expanded size is what costs time: refuse a bomb before parsing
        if sum(i.file_size for i in z.infolist()) > 40 * 2 ** 20 or any(i.file_size > 30 * 2 ** 20 for i in z.infolist()):
            raise ValueError("That Word file is too large when opened")
    from docx import Document
    d = Document(path)
    out = []
    for block in d.element.body.iterchildren():
        tag = block.tag.rsplit("}", 1)[-1]
        if tag == "p":
            txt = _run_text(block)
            style = block.xpath(".//w:pStyle/@w:val")
            if style and style[0].lower().startswith("heading"):
                lvl = "".join(ch for ch in style[0] if ch.isdigit()) or "2"
                txt = "#" * min(int(lvl) + 1, 4) + " " + txt
            out.append(txt)
        elif tag == "tbl":
            for tr in block.iter(W + "tr"):
                out.append(" | ".join(_run_text(tc) for tc in tr.iter(W + "tc")))
    from . import textsafe
    # headings keep their # signs: the clean() step is for markers and tags only
    cleaned = []
    for line in "\n".join(out).splitlines():
        lead = re.match(r"^(#{1,4} )", line)
        cleaned.append((lead.group(1) if lead else "") + textsafe.clean_template(line[len(lead.group(1)) if lead else 0:]))
    return "\n".join(cleaned).strip()


@tool("template.import", "write", "Use your own Word file (or last year's report) for one part of the auditor's report")
def import_template(eng_id: int, part: str, source: str, path: str, actor=None):
    _eng_or_403(eng_id, actor)
    if part not in PARTS:
        raise ValueError("Part must be IAR, CARO or ICOFR")
    if source not in ("custom", "previous"):
        raise ValueError("Source must be custom or previous")
    if not str(path).lower().endswith(".docx"):
        raise ValueError("Choose a Word (.docx) file")
    import os
    if not os.path.isfile(path):
        raise ValueError("That file does not exist")
    if os.path.getsize(path) > 20 * 2 ** 20:
        raise ValueError("That file is too large")
    text = read_docx_text(path)
    if not text:
        raise ValueError("The Word file has no text")
    if len(text) > MAX_TEXT:
        raise ValueError("The Word file has too much text")
    with db.tx():
        db.x("DELETE FROM report_template WHERE eng_id=? AND part=?", (eng_id, part))
        db.x("INSERT INTO report_template(eng_id, part, source, text, filename, sha256, created_by, created) VALUES (?,?,?,?,?,?,?,?)",
             (eng_id, part, source, text, os.path.basename(path), hashlib.sha256(text.encode("utf-8")).hexdigest(), actor, _now()))
    return {"ok": True, "chars": len(text), "tags": sorted(set(re.findall(r"\{\{(\w+)\}\}", text)))}


@tool("template.clear", "write", "Go back to the built-in draft for one part")
def clear(eng_id: int, part: str, actor=None):
    _eng_or_403(eng_id, actor)
    db.x("DELETE FROM report_template WHERE eng_id=? AND part=?", (eng_id, part))
    return {"ok": True}


@tool("template.list", "read", "Which source each part of the auditor's report uses")
def list_(eng_id: int, actor=None):
    _eng_or_403(eng_id, actor)
    rows = {r["part"]: r for r in db.q("SELECT part, source, filename, created_by, created, length(text) AS chars FROM report_template WHERE eng_id=?", (eng_id,))}
    return {"parts": [{"part": p, **(rows.get(p) or {"source": "builtin"})} for p in PARTS]}


# ------------------------------------------------------------------------------------------------- composing
def _roll_dates(text, fy):
    """Move last year's report forward one year: a year-end date or financial-year label for last year becomes this year's, and one
    for the year before becomes last year's, in one pass (so nothing is moved twice). Other figures and years are only listed."""
    y = int(fy[:4]) + 1                 # this year ends 31 March y
    py = y - 1
    counts = [0]

    def shift(year):
        return py if year == py - 1 else y if year == py else None

    def date_cb(m):
        new = shift(int(m.group("y")))
        if new is None:
            return m.group(0)
        counts[0] += 1
        return m.group(0)[:m.start("y") - m.start()] + str(new) + m.group(0)[m.end("y") - m.start():]
    mon = r"(?:Mar(?:ch)?)"
    forms = [rf"31(?:st)?\s+{mon}\.?,?\s+(?P<y>20\d\d)", rf"{mon}\s+31(?:st)?,?\s+(?P<y>20\d\d)", r"31[-/.]0?3[-/.](?P<y>20\d\d)",
             r"(?P<y>20\d\d)-03-31", rf"31-{mon}-(?P<y>20\d\d)"]
    for f in forms:
        text = re.sub(f"(?<![\\w-]){f}(?![\\w-])", date_cb, text, flags=re.I)

    def fy_cb(m):
        a = int(m.group("a"))
        if shift(a + 1) is None:
            return m.group(0)
        counts[0] += 1
        na = a + 1
        b = m.group("b")
        return f"{na}-{(str(na + 1)[2:] if len(b) == 2 else str(na + 1))}"
    text = re.sub(r"(?<![\w-])(?P<a>20\d\d)-(?P<b>\d{2}|\d{4})(?![\w-])", fy_cb, text)
    left = sorted(set(re.findall(r"(?<![\w.])\d[\d,]*(?:\.\d+)?(?![\w])", text)))
    left = [x for x in left if len(x.replace(",", "")) > 3]       # years are listed too: they are what a reviewer wants to see
    return text, counts[0], left[:40]


def _tags(c):
    fy_end = f"31 March {int(c.e['fy'][:4]) + 1}"
    g = lambda k: str(c.f[k]["value"]) if k in c.f else None  # noqa: E731
    return {"company": c.client, "fy": c.e["fy"], "fy_end": fy_end, "prev_fy_end": f"31 March {int(c.e['fy'][:4])}",
            "cin": g("cin"), "registered_office": g("registered_office"), "firm_name": g("firm_name"), "firm_frn": g("firm_frn"),
            "partner_name": g("partner_name"), "membership_no": g("membership_no"), "udin": g("udin"), "place": g("place"),
            "report_date": g("report_date"), "opinion_type": g("opinion_type")}


def _render(row, c, blocks):
    text = row["text"]
    notes = []
    if row["source"] == "previous":
        text, n, left = _roll_dates(text, c.e["fy"])
        notes.append(f"Rolled forward {n} date / year label(s) from last year's report; check these figures yourself: {', '.join(left) or 'none found'}")
    tags = _tags(c)

    def sub(m):
        k = m.group(1)
        if k in blocks:
            return blocks[k]
        v = tags.get(k)
        if v is None:
            c.missing.append(f"Template tag {{{{{k}}}}} has no fact behind it")
            return f"[[{k}]]"
        return v
    return re.sub(r"\{\{(\w+)\}\}", sub, text), notes


SEG = re.compile(r"<!--(/?)(IAR|LEGAL|SIGN|CARO|ICOFR)-->\n?")


def compose(text, c):
    """text: the built-in draft with <!--PART--> markers. Returns the assembled draft (markers removed)."""
    rows = {r["part"]: r for r in db.q("SELECT * FROM report_template WHERE eng_id=?", (c.eng_id,))}
    seg = {}
    for part in ("IAR", "LEGAL", "SIGN", "CARO", "ICOFR"):
        m = re.search(rf"<!--{part}-->\n?(.*?)<!--/{part}-->\n?", text, re.S)
        seg[part] = m.group(1) if m else ""
    blocks = {"legal": seg["LEGAL"], "signature": seg["SIGN"], "caro_annexure": "" if "CARO" in rows else seg["CARO"],
              "icofr_annexure": "" if "ICOFR" in rows else seg["ICOFR"]}
    notes = []
    out = {}
    consumed = set()
    if "IAR" in rows:
        body, n = _render(rows["IAR"], c, blocks)
        notes += n
        for tag, part in (("legal", "LEGAL"), ("signature", "SIGN"), ("caro_annexure", "CARO"), ("icofr_annexure", "ICOFR")):
            if "{{" + tag + "}}" in rows["IAR"]["text"]:
                consumed.add(part)
        out["IAR"] = body + "\n"
    else:
        out["IAR"] = seg["IAR"]
    for part in ("CARO", "ICOFR"):
        if part in rows:
            body, n = _render(rows[part], c, blocks)
            notes += n
            out[part] = body + "\n"
            consumed.discard(part)
        else:
            out[part] = seg[part]
    head = text.split("<!--IAR-->")[0] if "<!--IAR-->" in text else ""
    tail_start = text.rfind("<!--/ICOFR-->")
    tail = text[tail_start + len("<!--/ICOFR-->"):] if tail_start >= 0 else text[text.rfind("<!--/CARO-->") + len("<!--/CARO-->"):] if "<!--/CARO-->" in text else ""
    # section 144 note and anything after the last marker stays
    parts = [head, out["IAR"]]
    for part in ("LEGAL", "SIGN"):
        if part not in consumed:
            parts.append(seg[part])
    for part in ("CARO", "ICOFR"):
        if part in rows or part not in consumed:
            parts.append(out.get(part, seg[part]) if part in rows else seg[part])
    parts.append(tail)
    res = "".join(parts)
    if notes:
        res = "> Template notes: " + " ".join(notes) + "\n\n" + res
    return SEG.sub("", res)
