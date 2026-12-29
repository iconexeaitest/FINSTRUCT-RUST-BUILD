"""Makes the user guide from data/trial.json and the pictures of the screen walks.

    SCALE=2 node tests/e2e/walk.mjs <address> <pictures> stand-ins
    SCALE=2 DATA_TO=<folder> node tests/e2e/formats.mjs <address> <pictures 2>      (on a new, empty data folder)
    SCALE=2 node tests/e2e/reports.mjs <address> <pictures 3>                      (on a new, empty data folder)
    SCALE=2 node tests/e2e/library.mjs <address> <pictures 4>                      (on a new, empty data folder)
    SCALE=2 node tests/e2e/signin.mjs <address> <pictures 5>                       (on a new, empty data folder)
    python3 docs/guide/build_guide.py <pictures 5> <pictures> <pictures 2> <pictures 3> <pictures 4>
"""
import glob
import io
import json
import re
import sys
from itertools import groupby
from pathlib import Path

from docx import Document
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml import OxmlElement, parse_xml
from docx.oxml.ns import qn
from docx.shared import Cm, Pt, RGBColor
from PIL import Image

HERE = Path(__file__).resolve().parent
PICTURES = [Path(p) for p in sys.argv[1:]]
TESTS = json.loads((HERE.parents[1] / "data/trial.json").read_text(encoding="utf-8"))
CAPTIONS = {re.sub(r"^\d+-|\.png$", "", s["file"]): s["text"] for p in reversed(PICTURES) for s in json.loads((p / "stages.json").read_text())}

doc = Document()
page = doc.sections[0]
page.page_width, page.page_height = Cm(21), Cm(29.7)
page.left_margin = page.right_margin = Cm(2)
page.top_margin, page.bottom_margin = Cm(2.2), Cm(1.8)


def style(name, size, bold=None, before=0, after=6):
    s = doc.styles[name]
    s.font.name, s.font.size = "Arial", Pt(size)
    if bold is not None:
        s.font.bold, s.font.color.rgb = bold, RGBColor(0x26, 0x13, 0x1F)
    fonts = s.element.get_or_add_rPr().find(qn("w:rFonts"))
    for a in [a for a in fonts.attrib if "heme" in a]:
        del fonts.attrib[a]
    for a in ("ascii", "hAnsi", "cs", "eastAsia"):
        fonts.set(qn("w:" + a), "Arial")
    s.paragraph_format.space_before, s.paragraph_format.space_after = Pt(before), Pt(after)


for name, size, bold, before, after in [("Normal", 12, None, 0, 6), ("Title", 14, True, 0, 4), ("Heading 1", 14, True, 14, 6), ("Heading 2", 14, True, 12, 4),
                                        ("List Number", 12, None, 0, 3), ("List Bullet", 12, None, 0, 3), ("Header", 12, None, 0, 0), ("Footer", 12, None, 0, 0)]:
    style(name, size, bold, before, after)


def para(text, kind=None, keep=False):
    p = doc.add_paragraph(style=kind)
    for i, part in enumerate(text.split("**")):
        p.add_run(part).bold = bool(i % 2) or None
    p.paragraph_format.keep_with_next = keep
    return p


def heading(text, level):
    p = doc.add_heading(text, level)
    if level == 1:
        border = parse_xml('<w:pBdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:bottom w:val="single" w:sz="12" w:space="3" w:color="2F6F8F"/></w:pBdr>')
        p._p.get_or_add_pPr().insert_element_before(border, "w:shd", "w:tabs", "w:spacing", "w:ind", "w:jc", "w:outlineLvl")


def numbered(items):
    for i, text in enumerate(items, 1):
        p = para(f"{i}.\t{text}")
        p.paragraph_format.left_indent, p.paragraph_format.first_line_indent, p.paragraph_format.space_after = Cm(0.9), Cm(-0.9), Pt(3)
        p.paragraph_format.tab_stops.add_tab_stop(Cm(0.9))


def picture(name):
    file = next(f for p in PICTURES for f in glob.glob(str(p / f"[0-9][0-9]-{name}.png")))
    im = Image.open(file).convert("RGB")
    im = im.resize((1600, round(im.height * 1600 / im.width)), Image.LANCZOS)
    data = io.BytesIO()
    im.save(data, "JPEG", quality=82)
    data.seek(0)
    p = doc.add_paragraph()
    p.paragraph_format.keep_with_next, p.paragraph_format.space_after = True, Pt(2)
    p.add_run().add_picture(data, width=Cm(17))
    p._p.find(".//" + qn("wp:docPr")).set("descr", CAPTIONS[name])
    para(CAPTIONS[name]).paragraph_format.space_after = Pt(10)


def tick(cell):
    """A box that Word ticks with a click."""
    cell.paragraphs[0].alignment = WD_ALIGN_PARAGRAPH.CENTER
    cell.paragraphs[0]._p.append(parse_xml(
        '<w:sdt xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:sdtPr>'
        '<w14:checkbox><w14:checked w14:val="0"/><w14:checkedState w14:val="2612" w14:font="MS Gothic"/><w14:uncheckedState w14:val="2610" w14:font="MS Gothic"/></w14:checkbox></w:sdtPr>'
        '<w:sdtContent><w:r><w:rPr><w:rFonts w:ascii="MS Gothic" w:hAnsi="MS Gothic" w:eastAsia="MS Gothic" w:hint="eastAsia"/><w:sz w:val="24"/></w:rPr><w:t>\u2610</w:t></w:r></w:sdtContent></w:sdt>'))


def table(rows, widths, ticks=()):
    t = doc.add_table(rows=0, cols=len(widths))
    t.style, t.autofit = "Table Grid", False
    for i, row in enumerate(rows):
        cells = t.add_row().cells
        for j, text in enumerate(row):
            cells[j].width = Cm(widths[j])
            p = cells[j].paragraphs[0]
            p.paragraph_format.space_after = Pt(2)
            if i and j in ticks:
                tick(cells[j])
                continue
            p.add_run(text).bold = i == 0 or None
            if i == 0:
                cells[j]._tc.get_or_add_tcPr().append(parse_xml('<w:shd xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" w:val="clear" w:fill="E6EEF2"/>'))
        pr = t.rows[-1]._tr.get_or_add_trPr()
        pr.append(OxmlElement("w:cantSplit"))
        if i == 0:
            pr.append(OxmlElement("w:tblHeader"))
    for column, w in zip(t.columns, widths):
        column.width = Cm(w)
    doc.add_paragraph().paragraph_format.space_after = Pt(0)


def field(p, code):
    for kind in ("begin", None, "end"):
        e = OxmlElement("w:fldChar" if kind else "w:instrText")
        if kind:
            e.set(qn("w:fldCharType"), kind)
        else:
            e.text = code
        p.add_run()._r.append(e)


page.header.paragraphs[0].add_run("FinStruct version 4.1: user guide and test checklist")
foot = page.footer.paragraphs[0]
foot.add_run("Every company and figure in the pictures is invented. Page ")
field(foot, "PAGE")
doc.core_properties.title, doc.core_properties.author = "FinStruct version 4.1: user guide and test checklist", "FinStruct"

para("FinStruct version 4.1: user guide and test checklist", "Title")
para("FinStruct turns a trial balance into financial statements, and prepares the auditor's report, the Board's report and the AGM notice. It does this for **companies, LLPs, proprietors, partnership firms, AOPs and trusts**, from any layout of trial balance, with a working behind each adjustment. Every file comes as Excel, Word or PDF. This guide takes you through one full year, stage by stage. Each stage is also a test, and the checklist in part 4 has a box for each.")

heading("1. Install, first start and sign-in", 1)
para("**To try FinStruct, use the practice office.** Its sign-ins are ready:", keep=True)
table([["Name", "Password", "Part"], ["Preparer", "Prepare@2026", "Prepares the work"], ["Reviewer", "Review@2026", "Checks and signs"]], [4, 5, 8])
para("Everybody who has this guide knows these passwords. It starts with seven sample clients, one of each kind, with their trial balances in place. Use it for these and the test files only. Your **own office** has your own names and passwords, and the two never share a client.")
numbered(["Unzip the download and open **FinStruct-4.1.1-setup-x64.exe**. The program is not signed yet, so Windows may say \"Windows protected your PC\". Choose **More info**, then **Run anyway**.",
          "Open FinStruct from the desktop or the Start menu. It opens in its own window. It uses no browser and opens no web address on your computer.",
          "Choose **Open the practice office**, then **Sign in** beside Preparer or Reviewer. To change the person, click the name at the top right and sign out."])
picture("practice")
para("**To set up your own office**, before you load a real client:", keep=True)
numbered(["If you used version 3 on this computer, close it and choose **Bring in a copy of version 3 data**. Your sign-ins, clients and signed years come over, and version 3 stays as it is. Skip the next steps and sign in.",
          "Enter a name and a password for the **preparer**, and another name and another password for the **reviewer**. Each password needs at least 10 characters.",
          "Under **Where the data is kept**, choose the folder for your client data. The reviewer can change it later in Settings.",
          "Choose **Save and start**, then sign in as the preparer."])
para("Write both passwords down and keep them safe. Click your name at the top right to change your password.")
picture("first-start")
para("**If you forget a password**, choose **Forgot the password** on the sign-in screen and give the recovery key. The reviewer finds the key in Settings, under Office and security. Note it on the first day and keep it away from this computer: whoever has it can set a new password.")
para("**If you have neither a password nor the recovery key**, close FinStruct, press Windows and R, open **%LOCALAPPDATA%** and rename the folder **FinStruct 4** to **FinStruct 4 old**. The next start is a first start. Do not delete the folder: it holds your clients, and it opens again under its old name.")

heading("2. Who does what, and where", 1)
table([["Person", "Can do", "Cannot do"],
       ["Preparer", "Add clients, import the trial balance, confirm heads, draft entries, enter facts and notes, answer the report questions, send for review", "Post entries, sign, lock, change settings"],
       ["Reviewer", "Post or reject entries, change workings, notes and policies with a reason, confirm the opinion, return the year, sign and lock, sign the reports, unlock with a reason, change settings", "Draft an entry or change the mapping"]], [2.8, 8.2, 6])
table([["Screen", "Use it to"], ["H1 Home", "See every client and what waits for a person"], ["C1 Client master", "Enter the client, the year and the format"], ["C2 Trial balance import", "Read a file of any layout, TallyPrime or Zoho Books, match the columns, and bring in last year"], ["C3 Branches", "Combine branch trial balances, or prepare them branch by branch"],
       ["M1 Mapping", "Give each ledger its Schedule III head"], ["W1 Working trial balance", "Follow every ledger from opening through transactions and adjustments to final closing"], ["W2 Workings", "Work out depreciation, leases, tax, deferred tax and your own types"], ["M2 Adjustments", "Correct wrong-side balances and pass entries, in seven cases"], ["N1 Notes", "Enter facts and fill the note tables"], ["N2 Accounting policies", "Word each policy, and accept it as the reviewer"],
       ["F1 to F4", "Read the balance sheet, profit and loss and cash flow, and for Ind AS companies the changes in equity"], ["F5 Ratios", "See every ratio, and decide whether the files print them"], ["O1 Files", "Save every file of the year as Excel, Word or PDF"], ["R1 to R4", "Answer the questions, confirm the opinion and sign the auditor's report, the Board's report and the AGM notice"], ["G1 Agent run", "See what each built-in agent did"], ["G2 Review and lock", "Send, sign, lock, and read the audit trail"],
       ["L1 Reference library", "Find a provision in simple words, open its official text and quote it beside a note"], ["H2 Help", "Read each screen in simple words, follow a full year for your type of client, and ask a question"], ["S1 Settings", "Set rounding, limits, AI and backups"], ["T1 Test tracker", "Record the result of each test in this guide"]], [6, 11])
para("Useful keys: **Ctrl K** goes to a screen, **Ctrl Enter** presses the main button, **Alt Enter** opens the full view, **Esc** goes back, **Ctrl +** and **Ctrl -** change the size, and **F1** lists the rest.")

heading("3. One full year, step by step", 1)
para("Use the files in the **Test files** folder, or the sample clients of the practice office, before you load a real client. All their figures are invented.")
for area, tests in groupby(TESTS, key=lambda t: t["area"]):
    for t in tests:
        heading(f"{t['id']}. {t['title']}", 2)
        para(f"{area}. " + ("Done by both people." if t["who"] == "Both" else f"Done by the {t['who'].lower()}."), keep=True)
        para("**Do this**", keep=True)
        numbered(t["do"])
        para("**You should see**", keep=True)
        for s in t["see"]:
            para(s, "List Bullet")
        for name in t["pictures"]:
            if name not in ("first-start", "practice"):
                picture(name)

doc.add_page_break()
heading("4. Test checklist", 1)
para("Click a box to tick it. The **Test tracker** screen (T1) holds the same list, keeps your results with the name and time, and saves them as a file you can send back.")
picture("tracker")
table([["Test", "What to test", "Passed", "Failed", "What you found"]] + [[t["id"], t["title"], "", "", ""] for t in TESTS], [1.4, 6.6, 1.9, 1.8, 5.3], ticks=(2, 3))

heading("5. Before you use a real client", 1)
for s in ["Compare every total with the signed statements of that year before you rely on a figure.",
          "The database on your computer is encrypted. A saved file is not, unless Settings turns on Windows encryption, so keep it on an encrypted drive.",
          "As the reviewer, open Settings and note the recovery key. Keep it away from this computer.",
          "Leave the AI corner off unless you decide to use it. The built-in agents work without it and send nothing out.",
          "TallyPrime and Zoho Books were tested only against stand-ins, not against a live company. Check the totals after reading.",
          "Read each report in full before it is issued. The wording is our own summary of what the Standards on Auditing and the Companies Act ask for, and the person who signs answers for it.",
          "The library summarises the law in simple words. Read the official text before you rely on an entry.",
          "The page numbers in the contents list of a Word report are corrected by Word when you open the file and agree to update it.",
          "The due dates come from the law as we read it in December 2026. Check a date with the official notice before you rely on it.",
          "Consolidated statements are new. Compare the first group with your own working before you rely on it. A subsidiary sold in the year, control reached in steps and a group within a group are refused.",
          "Sheets for the physical verification of assets are not built yet."]:
    para(s, "List Bullet")

out = HERE / "FinStruct version 4.1 - User guide.docx"
doc.save(out)
print(out, out.stat().st_size // 1024, "KB")
