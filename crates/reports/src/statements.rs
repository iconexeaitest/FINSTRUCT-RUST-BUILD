//! The financial statements and their notes as a paper, for Word and PDF. Every figure comes from the engine's pack;
//! the same statements can follow each other in more than one unit.
use crate::doc::{Block, Doc, Style};
use finstruct_engine::notes::{Cell, Table};
use finstruct_engine::statements::{Line, RowKind, Sheet};
use finstruct_engine::{Books, Format, Pack, Paise, Unit};

const OPEN: &str = "To be filled";

fn amount(b: &Books, unit: Unit, v: Option<Paise>) -> String {
    v.map_or(OPEN.into(), |v| b.look.text(unit, v))
}

fn rows_of(b: &Books, unit: Unit, lines: &[Line], rows: &mut Vec<Vec<String>>, bold: &mut Vec<usize>) {
    for l in lines {
        // A line that is nil in both years is left out, as Schedule III lets a company do.
        if l.kind == RowKind::Line && l.cy == Some(0) && l.py == Some(0) {
            continue;
        }
        let head = matches!(l.kind, RowKind::Section | RowKind::Group);
        if l.kind != RowKind::Line {
            bold.push(rows.len());
        }
        let py = if l.py.is_none() && !l.py_fact && !head { String::new() } else { amount(b, unit, l.py) };
        rows.push(if head {
            vec![l.label.clone(), String::new(), String::new(), String::new()]
        } else {
            vec![l.label.clone(), l.note.map(|n| n.to_string()).unwrap_or_default(), amount(b, unit, l.cy), py]
        });
    }
    // A heading with nothing below it says nothing.
    let mut i = 0;
    while i < rows.len() {
        let empty = |r: &Vec<String>| r[1..].iter().all(String::is_empty);
        if empty(&rows[i]) && rows.get(i + 1).is_none_or(empty) && !b.look.zero && rows.get(i + 1).is_none() {
            rows.remove(i);
            bold.retain(|x| *x != i);
            continue;
        }
        i += 1;
    }
}

fn statement(doc: &mut Doc, b: &Books, unit: Unit, title: &str, sheets: &[&Sheet], cols: [String; 2]) {
    doc.annexure(title);
    doc.styled(format!("Amounts in {}{}", unit.label(), if unit == Unit::Rupee { ", in full" } else { "" }), Style::Under);
    let (mut rows, mut bold) = (Vec::new(), Vec::new());
    for s in sheets {
        rows_of(b, unit, &s.lines, &mut rows, &mut bold);
    }
    let [cy, py] = cols;
    doc.blocks.push(Block::Table { head: vec!["Particulars".into(), "Note".into(), cy, py], rows, widths: vec![52, 8, 20, 20], figures: vec![1, 2, 3], bold });
    for t in b.footnotes() {
        doc.para(t);
    }
}

/// One table of a note, as the screen shows it.
pub fn table(b: &Books, unit: Unit, t: &Table) -> Block {
    let look = finstruct_engine::Look { decimals: 0, ..b.look.clone() };
    let text = |c: &Cell| match c {
        Cell::Blank => String::new(),
        Cell::Text { text } => text.clone(),
        Cell::Words { text, need, .. } => text.clone().unwrap_or(if *need { OPEN.into() } else { String::new() }),
        Cell::Calc { text, .. } => text.clone(),
        Cell::Figure { line, count: true, .. } => line.cy.map_or(OPEN.into(), |v| look.text(Unit::Rupee, v * 100)),
        Cell::Figure { line, .. } => amount(b, unit, line.cy),
    };
    let n = t.cols.len();
    let words = |i: usize| t.rows.iter().any(|r| matches!(r.cells.get(i), Some(Cell::Text { .. } | Cell::Words { .. })));
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut bold = Vec::new();
    for r in &t.rows {
        if r.kind != RowKind::Line {
            bold.push(rows.len());
        }
        let mut row = vec![r.label.clone()];
        row.extend(r.cells.iter().map(text));
        row.resize(n + 1, String::new());
        rows.push(row);
    }
    let mut head = vec!["Particulars".to_string()];
    head.extend(t.cols.iter().cloned());
    let first = if n > 5 { 20 } else { 34 };
    let mut widths = vec![first];
    widths.extend((0..n).map(|i| if words(i) { 100 * 3 / (2 * n as u32) } else { 100 / n as u32 }.min(26)));
    Block::Table { head, rows, widths, figures: (0..n).filter(|i| !words(*i)).map(|i| i + 1).collect(), bold }
}

fn note_words(doc: &mut Doc, b: &Books, title: &str, key: &str) {
    doc.sub(title);
    match b.facts.get(key).filter(|t| !t.trim().is_empty()) {
        Some(t) => doc.words(t, 0),
        None => doc.para(OPEN),
    }
}

/// The statements, then the notes, once for each unit.
pub fn financials(b: &Books, pack: &Pack, units: &[Unit]) -> Doc {
    let mut doc = Doc::default();
    let y = b.year_end;
    let at = [format!("As at 31 March {y}"), format!("As at 31 March {}", y - 1)];
    let of = [format!("Year ended 31 March {y}"), format!("Year ended 31 March {}", y - 1)];
    doc.title(b.company.clone());
    doc.styled(format!("Financial statements for the year ended 31 March {y}"), Style::Centre);
    doc.styled(b.format.name(), Style::Under);
    if units.len() > 1 {
        doc.styled(
            format!("The statements are given twice: in {}, and once more in {}.", units[0].label(), if units[1] == Unit::Rupee { "full rupees" } else { units[1].label() }),
            Style::Under,
        );
    }
    doc.blocks.push(Block::Contents);
    for (n, unit) in units.iter().enumerate() {
        let tail = if n > 0 { format!(", in {}", if *unit == Unit::Rupee { "full rupees" } else { unit.label() }) } else { String::new() };
        statement(&mut doc, b, *unit, &format!("Balance sheet as at 31 March {y}{tail}"), &[&pack.bs], at.clone());
        let new = b.format == Format::Div2 && y >= 2028;
        let title = format!("{} for the year ended 31 March {y}{tail}", b.format.result_title());
        if new {
            statement(&mut doc, b, *unit, &title, &[&pack.pl118], of.clone());
        } else {
            statement(&mut doc, b, *unit, &title, &[&pack.pl, &pack.oci], of.clone());
        }
        if b.format.is_company() {
            let eps = |v: Option<Paise>| v.map_or(OPEN.into(), finstruct_engine::money::show);
            let rows = [("Basic", pack.eps.basic), ("Diluted", pack.eps.diluted)].map(|(k, v)| vec![k.to_string(), eps(v[0]), eps(v[1])]).to_vec();
            doc.blocks.push(Block::Table {
                head: vec!["Earnings per equity share (₹)".into(), of[0].clone(), of[1].clone()],
                rows,
                widths: vec![60, 20, 20],
                figures: vec![1, 2],
                bold: vec![],
            });
        }
        if b.format == Format::Div2 {
            statement(&mut doc, b, *unit, &format!("Statement of changes in equity for the year ended 31 March {y}{tail}"), &[&pack.soce], of.clone());
        }
        if b.cash_flow_left_out().is_none() && !pack.cfs.lines.is_empty() {
            statement(&mut doc, b, *unit, &format!("Cash flow statement for the year ended 31 March {y}{tail}"), &[&pack.cfs], of.clone());
        }
        doc.annexure(format!("Notes to the financial statements{tail}"));
        doc.styled(format!("Amounts in {}", unit.label()), Style::Under);
        note_words(&mut doc, b, "1. Corporate information", "note.corporate");
        note_words(&mut doc, b, if b.format == Format::Div2 { "2. Material accounting policies" } else { "2. Significant accounting policies" }, "note.policies");
        for s in &pack.notes {
            doc.sub(format!("{}. {}", s.note.unwrap_or(0), s.title));
            let (mut rows, mut bold) = (Vec::new(), Vec::new());
            rows_of(b, *unit, &s.lines, &mut rows, &mut bold);
            if !rows.is_empty() {
                bold.retain(|i| *i < rows.len());
                let rows: Vec<Vec<String>> = rows
                    .into_iter()
                    .map(|mut r| {
                        r.remove(1);
                        r
                    })
                    .collect();
                doc.blocks.push(Block::Table {
                    head: vec!["Particulars".into(), format!("31 March {y}"), format!("31 March {}", y - 1)],
                    rows,
                    widths: vec![60, 20, 20],
                    figures: vec![1, 2],
                    bold,
                });
            }
            for t in s.tables.iter().filter(|t| t.left_out.is_none()) {
                doc.styled(t.title.clone(), Style::Bold);
                doc.blocks.push(table(b, *unit, t));
            }
            if s.title == "Equity share capital" {
                note_words(&mut doc, b, "Rights attached to the shares", "note.shares");
            }
        }
        note_words(&mut doc, b, "Contingent liabilities and commitments", "note.contingent");
    }
    let l = &b.look;
    let mut left = vec!["As per our report of even date".to_string()];
    if !l.firm.is_empty() {
        left.push(format!("For {}", l.firm));
        left.push("Chartered Accountants".into());
    }
    if !l.firm_no.is_empty() {
        left.push(format!("Firm Registration No. {}", l.firm_no));
    }
    left.extend(["".into(), "".into(), "Partner".into(), format!("Place: {}", l.place), "Date:".into()]);
    let who = if b.format.is_company() { "For and on behalf of the Board of Directors" } else { "For and on behalf of the entity" };
    doc.sign(left, vec![who.into(), b.company.clone(), "".into(), "".into(), "".into(), "Name and designation".into()]);
    doc
}
