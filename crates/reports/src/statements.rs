//! The financial statements and their notes as a paper, for Word and PDF. Every figure comes from the engine's pack;
//! the same statements can follow each other in more than one unit.
use crate::doc::{Block, Doc, Style};
use finstruct_engine::notes::{self, Cell, Table};
use finstruct_engine::statements::{Line, RowKind, Sheet};
use finstruct_engine::{Books, Format, Pack, Paise, Unit, CONTINGENT};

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
    while !b.look.zero && rows.last().is_some_and(|r| r[1..].iter().all(String::is_empty)) {
        rows.pop();
    }
    bold.retain(|x| *x < rows.len());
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
    footnotes(doc, b, unit);
}

/// What is said below a statement. In exact figures nothing is rounded.
fn footnotes(doc: &mut Doc, b: &Books, unit: Unit) {
    let exact = unit == Unit::Rupee && b.look.decimals == 2;
    b.footnotes().into_iter().filter(|t| !(exact && t.starts_with("Figures are rounded"))).for_each(|t| doc.para(t));
}

/// The ratios print without the amounts they come from; those stand in a table of their own, in three columns.
fn ratios(doc: &mut Doc, b: &Books, unit: Unit, t: &Table) {
    let at = t.rows.iter().position(|r| r.kind != RowKind::Line).unwrap_or(t.rows.len());
    let mut list = t.clone();
    let from = list.rows.split_off(at);
    doc.styled(t.title.clone(), Style::Bold);
    doc.blocks.push(table(b, unit, &list));
    let Some((title, rows)) = from.split_first() else { return };
    let rows = rows.iter().map(|r| notes::Row { cells: r.cells.get(2..4).unwrap_or(&r.cells).to_vec(), ..r.clone() }).collect();
    doc.styled(format!("{} (amounts in {})", title.label, unit.label()), Style::Bold);
    doc.blocks.push(table(b, unit, &Table { cols: t.cols.get(2..4).unwrap_or(&t.cols).to_vec(), rows, ..list }));
}

/// The place to sign, the same as below each statement in the workbook, with room for a signature.
fn sign(doc: &mut Doc, b: &Books) {
    let (left, right) = b.signatures().into_iter().map(|[a, c]| (a, c)).unzip();
    doc.sign(left, right);
}

/// Below a statement: that the notes belong to it, then the place to sign.
fn below(doc: &mut Doc, b: &Books, pack: &Pack) {
    if let Some(t) = b.with_notes(pack) {
        doc.para(t);
    }
    sign(doc, b);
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
    // Two columns of figures leave room for whole words in the first one.
    let first = match n {
        1 | 2 if !(0..n).any(words) => 60,
        0..=5 => 34,
        // Names of companies stand in whole words.
        _ if b.new_layout() && (0..n).all(words) => 36,
        _ => 20,
    };
    let mut widths = vec![first];
    widths.extend((0..n).map(|i| if words(i) { 100 * 3 / (2 * n as u32) } else { 100 / n as u32 }.min(26)));
    Block::Table { head, rows, widths, figures: (0..n).filter(|i| !words(*i)).map(|i| i + 1).collect(), bold }
}

/// The name of a statement inside a sentence: "Cash Flow Statement".
pub(crate) fn capitals(title: &str) -> String {
    title.trim_start_matches("Consolidated ").into()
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
    let mut doc = Doc { full_size: b.new_layout(), ..Doc::default() };
    let y = b.year_end;
    let at = [format!("As at 31 March {y}"), format!("As at 31 March {}", y - 1)];
    let of = [format!("Year ended 31 March {y}"), format!("Year ended 31 March {}", y - 1)];
    doc.title(b.company.clone());
    doc.styled(b.titled(&format!("Financial statements for the year ended 31 March {y}")).replace("Consolidated F", "Consolidated f"), Style::Centre);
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
        statement(&mut doc, b, *unit, &b.titled(&format!("Balance sheet as at 31 March {y}{tail}")), &[&pack.bs], at.clone());
        below(&mut doc, b, pack);
        let new = b.format == Format::Div2 && y >= 2028;
        let title = b.titled(&format!("{} for the year ended 31 March {y}{tail}", b.result_title()));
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
        below(&mut doc, b, pack);
        if b.format == Format::Div2 {
            statement(&mut doc, b, *unit, &b.titled(&format!("Statement of changes in equity for the year ended 31 March {y}{tail}")), &[&pack.soce], of.clone());
            below(&mut doc, b, pack);
        }
        if b.cash_flow_left_out().is_none() && !pack.cfs.lines.is_empty() {
            // A year signed before version 4.1 prints as it was signed.
            let title = if b.new_layout() { &pack.cfs.title } else { "Cash flow statement" };
            statement(&mut doc, b, *unit, &format!("{title} for the year ended 31 March {y}{tail}"), &[&pack.cfs], of.clone());
            below(&mut doc, b, pack);
        }
        doc.annexure(b.titled(&format!("Notes to the financial statements{tail}")));
        doc.styled(format!("Amounts in {}", unit.label()), Style::Under);
        if b.new_layout() {
            footnotes(&mut doc, b, *unit);
        }
        note_words(&mut doc, b, "1. Corporate information", "note.corporate");
        note_words(&mut doc, b, if b.format == Format::Div2 { "2. Material accounting policies" } else { "2. Significant accounting policies" }, "note.policies");
        for s in &pack.notes {
            if s.title == CONTINGENT {
                note_words(&mut doc, b, &format!("{}. {CONTINGENT}", s.note.unwrap_or(0)), "note.contingent");
                continue;
            }
            doc.sub(format!("{}. {}", s.note.unwrap_or(0), s.title));
            let (mut rows, mut bold) = (Vec::new(), Vec::new());
            rows_of(b, *unit, &s.lines, &mut rows, &mut bold);
            if !rows.is_empty() {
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
                if t.id == "ratios" && b.new_layout() {
                    ratios(&mut doc, b, *unit, t);
                    continue;
                }
                // Eight columns of figures are given as two tables that can be read.
                if t.cols.len() == 8 && t.id.starts_with("group-net") {
                    for (part, what) in [(0..4, "net assets and profit"), (4..8, "comprehensive income")] {
                        let rows = t.rows.iter().map(|r| notes::Row { cells: r.cells.get(part.clone()).unwrap_or(&r.cells).to_vec(), ..r.clone() }).collect();
                        doc.styled(format!("{}: {what}", t.title), Style::Bold);
                        doc.blocks.push(table(b, *unit, &Table { cols: t.cols[part].to_vec(), rows, ..t.clone() }));
                    }
                    continue;
                }
                doc.styled(t.title.clone(), Style::Bold);
                doc.blocks.push(table(b, *unit, t));
            }
            if s.title == "Equity share capital" || (b.new_layout() && s.title == "Share capital") {
                note_words(&mut doc, b, "Rights attached to the shares", "note.shares");
            }
        }
        if !b.new_layout() {
            note_words(&mut doc, b, CONTINGENT, "note.contingent");
        }
        // The notes are signed too, in each unit in which they are given.
        if b.new_layout() || n + 1 == units.len() {
            sign(&mut doc, b);
        }
    }
    doc
}
