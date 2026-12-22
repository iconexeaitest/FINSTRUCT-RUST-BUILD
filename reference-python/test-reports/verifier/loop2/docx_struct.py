import docx, zipfile, re, pathlib, collections
O=pathlib.Path(__file__).resolve().parents[2]/"outputs"
for n in ["ITFL_FY26_Independent_Auditors_Report","ITFL_FY26_Boards_Report","ITFL_FY26_AGM_Notice"]:
    p=O/f"{n}.docx"; d=docx.Document(p)
    c=collections.Counter(par.style.name for par in d.paragraphs)
    x=zipfile.ZipFile(p).read("word/document.xml").decode("utf8")
    print(n, dict(c))
    print("  TOC field:", bool(re.search(r'instrText[^>]*>\s*TOC', x)), "| sdt docPartGallery TOC:", 'Table of Contents' in x, "| fldSimple TOC:", 'fldSimple w:instr=" TOC' in x or 'w:instr="TOC' in x)
    print("  updateFields:", 'updateFields' in zipfile.ZipFile(p).read("word/settings.xml").decode())
    print("  placeholders:", re.findall(r'\[(?:TBD|XX+|INSERT|PLACEHOLDER)[^\]]*\]|\{\{[^}]+\}\}|XXXX|lorem', x, re.I)[:5])
