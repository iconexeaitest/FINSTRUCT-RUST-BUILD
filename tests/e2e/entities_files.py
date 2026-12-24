#!/usr/bin/env python3
"""Opens the files that entities.mjs saved and compares them with the answer key. Prints a JSON list of checks.

    python3 -I entities_files.py <folder of files> <key.json> <JSON about the client>

openpyxl reads Excel, python-docx Word, pdftotext PDF. LibreOffice, where it is there, works the workbook out again.
"""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from docx import Document
from openpyxl import load_workbook

folder, about = Path(sys.argv[1]), json.loads(sys.argv[3])
key = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))[about["case"]]["after"]
out = []


def check(stage, expected, found):
    out.append({"stage": stage, "expected": expected, "found": found})


def indian(paise):
    r, p = divmod(abs(paise), 100)
    s = str(r)
    head, tail = s[:-3], s[-3:]
    parts = []
    while head:
        parts.insert(0, head[-2:])
        head = head[:-2]
    text = ",".join([*parts, tail]) + f".{p:02d}"
    return f"({text})" if paise < 0 else text


def word(path):
    d = Document(path)
    text = [p.text for p in d.paragraphs]
    for t in d.tables:
        for row in t.rows:
            text.append("  ".join(c.text for c in row.cells))
            for c in row.cells:
                for inner in c.tables:
                    text += ["  ".join(x.text for x in r.cells) for r in inner.rows]
    for s in d.sections:
        for part in (s.header, s.footer):
            text += [p.text for p in part.paragraphs]
    return "\n".join(text)


def pdf(path):
    return subprocess.run(["pdftotext", "-layout", str(path), "-"], capture_output=True, text=True, check=True).stdout


def flat(text):
    return " ".join(text.replace("\u00a0", " ").split())


def numbers(path):
    found = set()
    for ws in load_workbook(path, data_only=True).worksheets:
        for row in ws.iter_rows(values_only=True):
            found |= {round(v * 100) for v in row if isinstance(v, (int, float)) and not isinstance(v, bool)}
    return found


want = {}
for col, year in (("cy", "this year"), ("py", "last year")):
    for k in ("total_assets", "total_other_side", "income", "after_tax"):
        want[f"{k}, {year}"] = key[col][k]
    if not about["no_tax"]:
        want[f"before_tax, {year}"] = key[col]["before_tax"]
    for t, v in key[col]["notes"].items():
        want[f"note {t}, {year}"] = v
if about["cash_flow"]:
    want["closing_cash, this year"] = key["cy"]["closing_cash"]

files = sorted(folder.iterdir())
statements = [f for f in files if "_FS_" in f.name]
check("Statements are named as the rules say", 3, len([f for f in statements if "_FS_FY2025-26_V" in f.name]))
for f in files:
    check(f"{f.name}: no DRAFT in the name", False, "draft" in f.name.lower())

for f in statements:
    if f.suffix == ".xlsx":
        have = numbers(f)
        check("Excel: totals of the key", [], [k for k, v in want.items() if v not in have])
        formulas = sum(isinstance(c.value, str) and c.value.startswith("=") for ws in load_workbook(f).worksheets for r in ws.iter_rows() for c in r)
        check("Excel: the statements are formulas", True, formulas > 100)
        text = flat(" ".join(str(c) for ws in load_workbook(f, data_only=True).worksheets for r in ws.iter_rows(values_only=True) for c in r if c is not None))
        if shutil.which("soffice"):
            with tempfile.TemporaryDirectory() as d:
                subprocess.run(["soffice", f"-env:UserInstallation=file://{d}/profile", "--headless", "--convert-to", "xlsx:Calc MS Excel 2007 XML", "--outdir", d, str(f)], capture_output=True, timeout=240, check=True)
                again = Path(d) / f.name
                have = numbers(again)
                check("Excel, worked out again by LibreOffice: totals of the key", [], [k for k, v in want.items() if v not in have])
                bad = [f"{ws.title}!{c.coordinate} {c.value}" for ws in load_workbook(again, data_only=True).worksheets for r in ws.iter_rows() for c in r if isinstance(c.value, str) and c.value.startswith("#")]
                check("Excel, worked out again: no error value", [], bad[:5])
    else:
        text = flat(word(f) if f.suffix == ".docx" else pdf(f))
        # A loss is printed in brackets, or as an amount beside the word loss.
        check(f"{f.suffix[1:]}: totals of the key", [], [k for k, v in want.items() if indian(v) not in text and indian(abs(v)) not in text])
        check(f"{f.suffix[1:]}: cash flow statement", about["cash_flow"], "operating activities" in text.lower())
    kind = f.suffix[1:]
    missing = [w for w in (about["name"], about["firm"], about["signer"], "Place", "Membership", about["udin"]) if w.lower() not in text.lower()]
    check(f"{kind}: client and signatory block", [], missing)
    check(f"{kind}: receipts and payments", about["receipts"], "receipts and payments" in text.lower())
    check(f"{kind}: not marked as a draft", False, "DRAFT" in text)

for f in files:
    if any(k in f.name for k in ("AuditReport", "BoardReport", "BoardsReport", "Notice")) and f not in statements:
        text = flat(word(f) if f.suffix == ".docx" else pdf(f))
        check(f"{f.name}: client named", True, about["name"].lower() in text.lower())
        check(f"{f.name}: nothing left open", False, "Not yet answered" in text or "DRAFT" in text)
        if "AuditReport" in f.name:
            check(f"{f.name}: signatory block", [], [w for w in (about["firm"], about["signer"], "000000S", "Date:", "Place:", about["udin"]) if w.lower() not in text.lower()])
        else:
            check(f"{f.name}: signatory block", True, "DIN" in text or "Membership" in text or "Director" in text or "Chairperson" in text)
print(json.dumps(out))
