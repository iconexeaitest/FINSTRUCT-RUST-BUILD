"""Dump paragraph + table text of the Word deliverables (in body order) to verifier/*.txt for line-by-line review."""
import pathlib, sys
import docx
from docx.table import Table
from docx.text.paragraph import Paragraph

V = pathlib.Path(__file__).resolve().parent.parent
OUT = V.parents[0] / "outputs"
for name in ["ITFL_FY26_Independent_Auditors_Report", "ITFL_FY26_Boards_Report", "ITFL_FY26_AGM_Notice"]:
    d = docx.Document(OUT / f"{name}.docx")
    lines = []
    for el in d.element.body.iterchildren():
        tag = el.tag.split("}")[1]
        if tag == "p":
            p = Paragraph(el, d)
            if p.text.strip():
                lines.append(f"[{p.style.name}] {p.text}")
        elif tag == "tbl":
            for row in Table(el, d).rows:
                cells = []
                for c in row.cells:
                    t = c.text.strip().replace("\n", " / ")
                    if not cells or cells[-1] != t:
                        cells.append(t)
                lines.append("  | " + " | ".join(cells))
    for s in d.sections:
        for p in s.header.paragraphs + s.footer.paragraphs:
            if p.text.strip():
                lines.append(f"[HDR/FTR] {p.text}")
    (V / "loop2" / f"{name}.txt").write_text("\n".join(lines), encoding="utf-8")
    print(name, len(lines), "lines")
