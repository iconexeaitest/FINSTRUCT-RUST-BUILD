"""Shared helpers: load the extracted annual-report text, map line -> PDF page / printed folio, parse face statements."""
import re
from decimal import Decimal
from pathlib import Path

WORK = Path(__file__).resolve().parent.parent
SRC = WORK / "source" / "ITFL_17th_Annual_Report.txt"
MASTER = Path(r"D:\Claude projects\projects\finance\FinStruct (FS Builder)\app\templates\Master-codes-DIV2.csv")

LINES = SRC.read_text(encoding="utf-8").splitlines()          # LINES[i] is source line i+1
_MARK = re.compile(r"^===== PAGE (\d+) =====")

# page_of[line_no] = pdf page ; folio_of[pdf page] = printed folio (or "")
page_of = {}
folio_of = {}
_cur = 0
for _i, _l in enumerate(LINES, start=1):
    _m = _MARK.match(_l)
    if _m:
        _cur = int(_m.group(1))
        folio_of[_cur] = ""
        for _k in range(_i, min(_i + 5, len(LINES))):
            if re.fullmatch(r"\d{1,3}", LINES[_k].strip()):
                folio_of[_cur] = LINES[_k].strip()
                break
    page_of[_i] = _cur


def find(pattern, start=1, end=None, flags=0):
    """First source line number >= start matching regex `pattern` (search, not match). Raises if absent."""
    end = end or len(LINES)
    rx = re.compile(pattern, flags)
    for n in range(start, end + 1):
        if rx.search(LINES[n - 1]):
            return n
    raise LookupError(f"anchor not found: {pattern!r} from line {start}")


def loc(pattern, start=1, end=None, flags=0):
    n = find(pattern, start, end, flags)
    p = page_of[n]
    return {"line": n, "pdf_page": p, "printed_folio": folio_of.get(p, "")}


NUM = r"\(?-?[\d,]+\.\d+\)?|-"
FACE_RX = re.compile(rf"^(?P<label>.+?)\s+(?:(?P<note>\d+A?)\s+)?(?P<cy>{NUM})\s+(?P<py>{NUM})\s*$")


def to_dec(tok):
    """Published token -> Decimal as printed: '(3.98)' -> -3.98, '-' -> 0."""
    t = tok.strip()
    if t == "-":
        return Decimal(0)
    neg = t.startswith("(") and t.endswith(")")
    t = t.strip("()").replace(",", "")
    d = Decimal(t)
    return -d if neg else d


def parse_face(first_line, last_line):
    rows = []
    for n in range(first_line, last_line + 1):
        s = LINES[n - 1].strip()
        m = FACE_RX.match(s)
        if not m:
            continue
        label = re.sub(r"\s+", " ", m.group("label")).strip()
        rows.append({
            "line": n, "label": label, "note": m.group("note") or "",
            "cy_raw": m.group("cy"), "py_raw": m.group("py"),
            "cy": to_dec(m.group("cy")), "py": to_dec(m.group("py")),
            "pdf_page": page_of[n], "printed_folio": folio_of.get(page_of[n], ""),
        })
    return rows


def crore_to_rupees(d):
    r = Decimal(d) * Decimal(10_000_000)
    assert r == r.to_integral_value(), d
    return int(r)
