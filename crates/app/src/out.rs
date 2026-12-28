//! Every file the program gives out, in one place: what it holds, where it belongs, and in which forms it comes.
use crate::branches;
use crate::files::{self, Kind};
use crate::model::{dberr, fingerprint, load, signed, Res, Year};
use crate::{db, policies, ratios, reports, study, work};
use finstruct_engine::{build, money::show, workings, wtb, Books, Unit};
use finstruct_reports::{
    self as paper,
    doc::{Block, Doc, Style},
    statements,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::PathBuf;

pub struct Out {
    pub name: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    /// Final, or still a draft.
    pub signed: bool,
    pub folder: Option<PathBuf>,
}

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// What can be saved, its name on the file and the folder it belongs in.
const LIST: [(&str, &str, &str, Kind); 13] = [
    ("statements", "Financial statements", "FS", Kind::Statements),
    ("tb", "Trial balance", "TB", Kind::TrialBalance),
    ("workings", "Workings", "Workings", Kind::WorkingPapers),
    ("entries", "Entries to pass in the books", "Entries", Kind::WorkingPapers),
    ("branches", "Branch statements", "Branches", Kind::Statements),
    ("group", "Consolidation worksheet", "Consolidation", Kind::WorkingPapers),
    ("aoc1", "Form AOC-1", "AOC1", Kind::Statements),
    ("policies", "Accounting policies", "Policies", Kind::WorkingPapers),
    ("ratios", "Ratios", "Ratios", Kind::WorkingPapers),
    ("provisions", "Provisions quoted", "Provisions", Kind::WorkingPapers),
    ("auditor", "", "AuditReport", Kind::Reports),
    ("board", "", "BoardReport", Kind::Reports),
    ("notice", "", "AGMNotice", Kind::Reports),
];

/// The version of a file. It is the same in Excel, Word and PDF, and goes up by one when what the file says has changed.
fn version(c: &Connection, y: &Year, what: &str, says: &str) -> Res<i64> {
    use sha2::{Digest, Sha256};
    let print = db::hex(&Sha256::digest(says.as_bytes()));
    let last: Option<(i64, String)> = c
        .query_row("SELECT no,print FROM versions WHERE year=?1 AND what=?2 ORDER BY no DESC LIMIT 1", params![y.id, what], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(dberr)?;
    match last {
        Some((no, p)) if p == print => Ok(no),
        last => {
            let no = last.map_or(1, |l| l.0 + 1);
            c.execute("INSERT INTO versions(year,what,no,print,at) VALUES(?1,?2,?3,?4,?5)", params![y.id, what, no, print, db::now()]).map_err(dberr)?;
            Ok(no)
        }
    }
}

fn text(t: impl Into<String>) -> String {
    t.into()
}

fn front(y: &Year, title: &str) -> Doc {
    let mut d = Doc::default();
    d.title(title);
    d.styled(format!("{}, year ended 31 March {}", y.client.prints, y.year_end), Style::Centre);
    d
}

fn table(head: &[&str], rows: Vec<Vec<String>>, widths: Vec<u32>, figures: Vec<usize>, bold: Vec<usize>) -> Block {
    Block::Table { head: head.iter().map(|h| h.to_string()).collect(), rows, widths, figures, bold }
}

fn tb(y: &Year, books: &Books) -> Doc {
    let mut d = front(y, "Working trial balance");
    d.wide = true;
    d.styled("In rupees, credits in brackets. Opening + debit − credit = closing in the books; + adjustment debit − adjustment credit = final closing", Style::Under);
    let rows = wtb::rows(books);
    if let Some(t) = Some(books.moves_note.as_str()).filter(|t| !t.is_empty()).or(wtb::lacks_text(&rows)) {
        d.styled(t, Style::Under);
    }
    let some = |v: Option<i64>| v.map(show).unwrap_or_default();
    let mut out: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            vec![
                r.name.clone(),
                r.sub.rsplit(" > ").next().unwrap_or_default().to_string(),
                some(r.open),
                some(r.dr),
                some(r.cr),
                show(r.book),
                show(r.file_adj[0] + r.our_adj[0]),
                show(r.file_adj[1] + r.our_adj[1]),
                show(r.fin),
                show(r.py),
                r.flow.clone(),
            ]
        })
        .collect();
    let mut total = vec![text("Total"), String::new()];
    total.extend(wtb::totals(&rows).map(show));
    total.push(String::new());
    out.push(total);
    let last = out.len() - 1;
    let head = [
        "Name as per Books (TB)",
        "Sub-Heading (MAPPING)",
        "Opening Balance",
        "Debit Transactions",
        "Credit Transactions",
        "Closing Bal (Book)",
        "Adj Debit",
        "Adj Credit",
        "FINAL CLOSING (CY)",
        "Prev Year Figure",
        "CFS classification",
    ];
    d.blocks.push(table(&head, out, vec![14, 14, 9, 9, 9, 10, 9, 9, 10, 10, 7], (2..10).collect(), vec![last]));
    d
}

fn workings_doc(y: &Year, done: &[work::Done]) -> Res<Doc> {
    if done.is_empty() {
        return Err("There are no workings in this year".into());
    }
    let mut d = front(y, "Workings behind the adjustments");
    d.wide = true;
    d.blocks.push(Block::Contents);
    for x in done {
        let (w, k) = (&x.working, &x.worked);
        d.annexure(w.title.clone());
        d.styled(format!("{}{}", w.spec.standard, if w.spec.standard.is_empty() { "Amounts in rupees" } else { ". Amounts in rupees" }), Style::Under);
        let used = |f: &&workings::Field| f.formats.is_empty() || f.formats.contains(&y.kind());
        let ledger = |t: &str| t.split(';').map(|p| workings::ledger_name(p).0).collect::<Vec<_>>().join("; ");
        let shown = |f: &workings::Field, s: Option<&workings::Shown>| {
            s.map(|s| if matches!(f.kind, workings::Kind::Ledger | workings::Kind::Ledgers) { ledger(&s.text) } else { s.text.clone() }).unwrap_or_default()
        };
        let two = |fields: &[workings::Field], from: &std::collections::BTreeMap<String, workings::Shown>| -> Vec<Vec<String>> {
            fields.iter().filter(used).map(|f| vec![f.label.clone(), shown(f, from.get(&f.key))]).filter(|r| !r[1].is_empty()).collect()
        };
        let asked = two(&w.spec.asks, &k.asks);
        if !asked.is_empty() {
            d.blocks.push(table(&["Given", ""], asked, vec![60, 40], vec![], vec![]));
        }
        for (g, o) in w.spec.tables.iter().zip(&k.tables).filter(|t| !t.1.rows.is_empty()) {
            let cols: Vec<&workings::Field> = g.cols.iter().filter(used).collect();
            let number = |f: &workings::Field| matches!(f.kind, workings::Kind::Money | workings::Kind::Percent | workings::Kind::Number | workings::Kind::Date);
            d.sub(g.title.clone());
            // A sheet of paper holds about nine columns, so a wide register goes on below with its first column again.
            let (first, rest) = cols.split_first().map(|(a, b)| (*a, b)).ok_or("A table has no columns")?;
            for part in rest.chunks(9).collect::<Vec<_>>() {
                let part: Vec<&workings::Field> = std::iter::once(first).chain(part.iter().copied()).collect();
                let mut rows: Vec<Vec<String>> = o.rows.iter().map(|r| part.iter().map(|f| shown(f, r.get(&f.key))).collect()).collect();
                let mut bold = vec![];
                if part.iter().any(|f| o.totals.contains_key(&f.key)) {
                    bold.push(rows.len());
                    rows.push(part.iter().enumerate().map(|(i, f)| o.totals.get(&f.key).cloned().unwrap_or(if i == 0 { text("Total") } else { String::new() })).collect());
                }
                let head: Vec<&str> = part.iter().map(|f| f.label.as_str()).collect();
                d.blocks.push(table(
                    &head,
                    rows,
                    part.iter().map(|f| if number(f) { 10 } else { 13 }).collect(),
                    part.iter().enumerate().filter(|f| number(f.1)).map(|f| f.0).collect(),
                    bold,
                ));
            }
        }
        let results = two(&w.spec.figures, &k.figures);
        if !results.is_empty() {
            d.sub("Result");
            d.blocks.push(table(&["Figure", ""], results, vec![70, 30], vec![1], vec![]));
        }
        let steps: Vec<Vec<String>> = x.steps.iter().flatten().map(|s| vec![s.name.clone(), show(s.now), show(s.step), show(s.after)]).collect();
        if !steps.is_empty() {
            d.sub("The books and this working");
            d.blocks.push(table(&["Ledger", "In the books now", "Entry", "After it"], steps, vec![46, 18, 18, 18], vec![1, 2, 3], vec![]));
        }
        d.para(format!("State: {}", x.state(y).1));
        if !w.data.remark.trim().is_empty() {
            d.para(format!("Remark: {}", w.data.remark.trim()));
        }
        d.styled(format!("Prepared by {}, {}", w.by, w.at), Style::Italic);
    }
    Ok(d)
}

/// The printed list for the client's accountant: what to pass, and what not to.
fn entries(y: &Year) -> Res<Doc> {
    let mut d = front(y, "Entries to pass in the books");
    d.styled("Please pass these entries in the books of the year and send the new trial balance", Style::Under);
    let mut n = 0;
    for e in y.entries.iter().filter(|e| e.status == "posted" && matches!(e.kind.as_str(), "books" | "reverse")) {
        n += 1;
        d.sub(format!("E-{:02}{}", e.no, if e.reverse_next { " (to be turned round on 1 April)" } else { "" }));
        let mut rows: Vec<Vec<String>> = e
            .lines
            .iter()
            .filter(|l| l.cy != 0)
            .map(|l| {
                vec![
                    if l.cy < 0 { format!("To {}", l.name) } else { l.name.clone() },
                    if l.cy > 0 { show(l.cy) } else { String::new() },
                    if l.cy < 0 { show(-l.cy) } else { String::new() },
                ]
            })
            .collect();
        let sum = show(e.lines.iter().map(|l| l.cy.max(0)).sum());
        rows.push(vec![text("Total"), sum.clone(), sum]);
        let last = rows.len() - 1;
        d.blocks.push(table(&["Ledger", "Debit ₹", "Credit ₹"], rows, vec![60, 20, 20], vec![1, 2], vec![last]));
        d.styled(format!("({})", e.narration), Style::Italic);
        d.para(format!("Made by {}, checked by {}", e.maker, e.checker.clone().unwrap_or_default()));
    }
    let not: Vec<Vec<String>> = y
        .entries
        .iter()
        .filter(|e| e.status == "waived")
        .map(|e| {
            vec![
                format!("E-{:02}", e.no),
                e.narration.clone(),
                e.lines.iter().filter(|l| l.cy != 0).map(|l| format!("{} {}", l.name, signed(l.cy))).collect::<Vec<_>>().join("; "),
                e.reason.clone().unwrap_or_default(),
            ]
        })
        .collect();
    if !not.is_empty() {
        d.sub("Differences found and left unadjusted");
        d.blocks.push(table(&["No.", "What", "Amounts", "Reason"], not, vec![8, 32, 34, 26], vec![], vec![]));
    } else if n == 0 {
        return Err("There is no posted entry for the client's books".into());
    }
    Ok(d)
}

fn branch_doc(c: &Connection, y: &Year, books: &Books, units: &[Unit]) -> Res<Doc> {
    let all = branches::list(c, y.id)?;
    if all.is_empty() {
        return Err("This year has no branches".into());
    }
    let pairs = branches::pairs(c, y.id, &all)?;
    let s = branches::side_by_side(y, books, &all, &pairs);
    let mut d = front(y, "Statements by branch");
    d.wide = true;
    for unit in units {
        let tail = if units.len() > 1 { format!(", in {}", unit.label()) } else { String::new() };
        for (title, rows) in [(format!("{} by branch{tail}", books.result_title()), &s.pl), (format!("Balance sheet by branch{tail}"), &s.bs)] {
            d.annexure(title);
            d.styled(format!("Amounts in {}", unit.label()), Style::Under);
            let mut head = vec!["Particulars"];
            head.extend(s.cols.iter().map(String::as_str));
            let cells = rows
                .iter()
                .map(|r| {
                    let mut v = vec![r.label.clone()];
                    v.extend(r.cells.iter().map(|x| books.look.text(*unit, *x)));
                    v.resize(head.len(), String::new());
                    v
                })
                .collect();
            let mut widths = vec![28];
            widths.extend(s.cols.iter().map(|_| 72 / s.cols.len() as u32));
            let bold = rows.iter().enumerate().filter(|r| r.1.kind != "line").map(|r| r.0).collect();
            d.blocks.push(table(&head, cells, widths, (1..head.len()).collect(), bold));
        }
    }
    if !pairs.is_empty() {
        d.annexure("Accounts between branches");
        let name = |id: i64| all.iter().find(|b| b.id == id).map_or("", |b| b.name.as_str());
        let rows = pairs
            .iter()
            .map(|p| {
                vec![format!("{}: {}", name(p.a), p.a_ledger), show(p.amounts[0]), format!("{}: {}", name(p.b), p.b_ledger), show(p.amounts[1]), show(p.left[0]), p.reason.clone()]
            })
            .collect();
        d.blocks.push(table(&["One side", "₹", "Other side", "₹", "Difference ₹", "Reason"], rows, vec![24, 12, 24, 12, 12, 16], vec![1, 3, 4], vec![]));
    }
    if !s.unmapped.is_empty() {
        d.para(format!("Not in the columns, because no head is confirmed for them: {}", s.unmapped.join(", ")));
    }
    Ok(d)
}

fn policy_doc(c: &Connection, y: &Year, books: &Books) -> Res<Doc> {
    let mut d = front(y, "Accounting policies");
    let rows: Vec<_> = policies::view(c, y, books)?.into_iter().filter(|r| r.status != "new").collect();
    if rows.is_empty() {
        return Err("No policy is worded yet".into());
    }
    for r in rows {
        d.sub(r.title.clone());
        r.text.lines().for_each(|l| d.para(l));
        let by = match (&r.checker, r.status.as_str()) {
            (Some(who), "accepted") => format!("Worded by {}, accepted by {who}", r.maker),
            _ => format!("Worded by {}, not accepted yet", r.maker),
        };
        d.styled(by, Style::Italic);
    }
    Ok(d)
}

pub fn ratio_table(list: &[ratios::Ratio]) -> Block {
    let rows = list.iter().map(|r| vec![r.name.clone(), r.over.clone(), r.under.clone(), r.cy.clone(), r.py.clone(), r.change.clone(), r.why.clone()]).collect();
    table(&["Ratio", "Numerator", "Denominator", "This year", "Last year", "Change", "Reason for a change above 25%"], rows, vec![18, 22, 22, 9, 9, 8, 12], vec![3, 4, 5], vec![])
}

fn ratio_doc(c: &Connection, y: &Year, books: &Books) -> Res<Doc> {
    let all = ratios::view(c, y, books)?;
    let mut d = front(y, "Ratios");
    d.wide = true;
    let part = |own: bool| all.iter().filter(|r| (r.set == "own") == own).cloned().collect::<Vec<_>>();
    d.blocks.push(ratio_table(&part(false)));
    // The working paper behind the report on clause 3(xix). It does not go into the auditor's report.
    let caro: Vec<_> = all.iter().filter(|r| r.caro).cloned().collect();
    if y.kind().is_company() && !caro.is_empty() {
        d.sub("Considered for clause 3(xix) of CARO 2020");
        d.blocks.push(ratio_table(&caro));
    }
    if !part(true).is_empty() {
        d.sub("Ratios of the office's own");
        d.blocks.push(ratio_table(&part(true)));
    }
    Ok(d)
}

/// Each table becomes a sheet, named after the heading above it.
fn sheets(doc: &Doc) -> Vec<finstruct_workbook::List> {
    let (mut title, mut page, mut out) = (String::new(), String::new(), Vec::new());
    for b in &doc.blocks {
        match b {
            Block::Title { text, .. } => (page, title) = (text.clone(), text.clone()),
            Block::Heading { text, .. } => title = text.clone(),
            Block::Table { head, rows, widths, figures, bold } => out.push(finstruct_workbook::List {
                name: title.clone(),
                title: if page == title { title.clone() } else { format!("{page}: {title}") },
                head: head.clone(),
                rows: rows.clone(),
                figures: figures.clone(),
                bold: bold.clone(),
                widths: widths.clone(),
            }),
            _ => {}
        }
    }
    out
}

/// The units of a figure set. A year kept in full rupees shows lakhs as its rounded set.
fn units(y: &Year, set: &str) -> Vec<Unit> {
    let rounded = if y.unit == Unit::Rupee { Unit::Lakh } else { y.unit };
    match set {
        "rupees" => vec![Unit::Rupee],
        "rounded" => vec![rounded],
        _ => vec![rounded, Unit::Rupee],
    }
}

pub fn make(c: &Connection, id: i64, what: &str, form: &str, set: &str) -> Res<Out> {
    let y = load(c, id)?;
    let (_, name, short, kind) = LIST.iter().find(|x| x.0 == what).ok_or("There is no such file")?;
    let folder = files::year(c, &y.client, y.year_end, *kind);
    let locked = y.locked.is_some();
    // Company_FS_FY2025-26_V1. A draft says so on its pages.
    let client = files::safe(&y.client.name.replace(" (consolidated)", " Consolidated"));
    let file = |says: &str| -> Res<String> { Ok(format!("{}_{short}_FY{}-{:02}_V{}.{form}", client, y.year_end - 1, y.year_end % 100, version(c, &y, what, says)?)) };
    let of_books = || format!("{} {:?} {locked}", fingerprint(&y.books()), y.signer);
    let written = |doc: &Doc, title: &str, signed: bool, mark: &str| -> Res<Out> {
        let mark = (!signed).then_some(mark);
        let (mime, bytes) = match form {
            "docx" => (DOCX, paper::docx(doc, title, &y.client.prints, mark)?),
            "pdf" => ("application/pdf", paper::pdf(doc, title, &y.client.prints, mark)?),
            _ => (XLSX, finstruct_workbook::lists(&y.client.prints, &sheets(doc))?),
        };
        // Rounded or full rupees is a choice of the reader, not another version.
        let says = if matches!(what, "statements" | "tb" | "branches") { of_books() } else { format!("{} {signed}", serde_json::json!(doc)) };
        Ok(Out { name: file(&says)?, mime, bytes, signed, folder: folder.clone() })
    };
    if !["xlsx", "docx", "pdf"].contains(&form) {
        return Err("A file comes as Excel, Word or PDF".into());
    }
    if matches!(what, "auditor" | "board" | "notice") {
        if form == "xlsx" {
            return Err("A report comes as Word or PDF".into());
        }
        let (title, signed, doc) = reports::doc(c, id, what)?;
        return written(&doc, title, signed, "DRAFT, not signed");
    }
    if !y.mapped() {
        return Err("Confirm the mapping first".into());
    }
    let books = y.books();
    const MARK: &str = "DRAFT, year not signed";
    let doc = match (what, form) {
        ("statements", "xlsx") => {
            let done = work::run(&books, &y, work::list(c, id)?);
            let envs: Vec<_> = done.iter().map(|d| work::env(&books, &y, &d.others)).collect();
            let x = finstruct_workbook::export_with(&books, &build(&books), !locked, &work::for_export(&y, &done, &envs))?;
            if !x.differences.is_empty() {
                return Err(format!("The workbook does not agree with the statements in {} cells, so it was not given out", x.differences.len()));
            }
            return Ok(Out { name: file(&of_books())?, mime: XLSX, bytes: x.bytes, signed: locked, folder });
        }
        ("tb", "xlsx") => {
            let bytes = finstruct_workbook::template(y.kind(), &y.client.prints, y.year_end, &wtb::rows(&books))?;
            return Ok(Out { name: file(&of_books())?, mime: XLSX, bytes, signed: locked, folder });
        }
        ("group", "xlsx") => {
            let s = y.group.as_ref().ok_or("This year is not a group")?;
            let (rows, entries) = crate::group::for_file(&y, s);
            let x = finstruct_workbook::worksheet(&y.client.prints, y.year_end, &s.parts(), &s.outcome, &rows, &entries)?;
            if !x.differences.is_empty() {
                return Err(format!("The worksheet does not agree with the group in {} cells, so it was not given out. First: {}", x.differences.len(), x.differences[0]));
            }
            return Ok(Out { name: file(&of_books())?, mime: XLSX, bytes: x.bytes, signed: locked, folder });
        }
        ("group", _) => return Err("The worksheet comes as Excel".into()),
        ("aoc1", _) => crate::aoc1::doc(&y, y.group.as_ref().ok_or("Only a group has Form AOC-1")?, Doc { full_size: true, ..front(&y, "Form AOC-1") })?,
        ("statements", _) => statements::financials(&books, &build(&books), &units(&y, set)),
        ("tb", _) => tb(&y, &books),
        ("workings", _) => workings_doc(&y, &work::run(&books, &y, work::list(c, id)?))?,
        ("entries", _) => entries(&y)?,
        ("branches", _) => branch_doc(c, &y, &books, &units(&y, set))?,
        ("policies", "xlsx") | ("provisions", "xlsx") => return Err("This comes as Word or PDF".into()),
        ("policies", _) => policy_doc(c, &y, &books)?,
        ("ratios", _) => ratio_doc(c, &y, &books)?,
        _ => study::paper(c, &y)?,
    };
    written(&doc, name, locked, MARK)
}

/// Every file that this year can give, made before the first one is saved, and what is left out with the reason.
pub struct Set {
    pub files: Vec<Out>,
    pub left: Vec<(String, String)>,
}

pub fn full_set(c: &Connection, id: i64, forms: &[String], set: &str) -> Res<Set> {
    if forms.is_empty() {
        return Err("Tick at least one of Excel, Word and PDF".into());
    }
    let y = load(c, id)?;
    if !y.mapped() {
        return Err("Confirm the mapping first".into());
    }
    let company = matches!(y.client.entity.as_str(), "COMPANY" | "SECTION8");
    let mut s = Set { files: vec![], left: vec![] };
    for (what, name, ..) in LIST {
        if (matches!(what, "board" | "notice") && !company) || (what == "branches" && branches::list(c, id)?.is_empty()) {
            continue;
        }
        let name = match what {
            "auditor" => "Auditor's report",
            "board" => "Board's report",
            "notice" => "AGM notice",
            _ => name,
        };
        for form in ["xlsx", "docx", "pdf"].into_iter().filter(|f| forms.iter().any(|x| x == f)) {
            if form == "xlsx" && matches!(what, "auditor" | "board" | "notice" | "policies" | "provisions") {
                continue;
            }
            match make(c, id, what, form, set) {
                Ok(o) => s.files.push(o),
                // The statements and the trial balance are never left out quietly.
                Err(e) if matches!(what, "statements" | "tb") => return Err(e),
                Err(e) => {
                    s.left.push((name.into(), e));
                    break;
                }
            }
        }
    }
    Ok(s)
}
