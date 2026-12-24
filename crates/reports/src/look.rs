//! What a person may set about the look of a report: the letters of the Word file, a letterhead, and the order of the
//! sections of the Board's report. No word of the report itself changes. The auditor's report keeps the order of SA 700.
use crate::doc::{Block, Doc, Style};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub const FONTS: [&str; 8] = ["Arial", "Aptos", "Aptos Narrow", "Bookman Old Style", "Calibri", "Cambria", "Open Sans", "Times New Roman"];

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Look {
    /// Empty: Arial.
    pub font: String,
    pub letterhead: Vec<String>,
    /// Titles of sections without their number, first to last. Empty: the program's order.
    pub order: Vec<String>,
}

impl Look {
    pub fn clean(self, kind: &str) -> Result<Self, String> {
        if !self.font.is_empty() && !FONTS.contains(&self.font.as_str()) {
            return Err("Choose the letters from the list".into());
        }
        let letterhead: Vec<String> = self.letterhead.iter().map(|l| crate::read_docx::tidy(l).replace("**", "")).filter(|l| !l.is_empty()).collect();
        if letterhead.len() > 6 || letterhead.iter().any(|l| l.chars().count() > 120) {
            return Err("A letterhead has at most 6 lines of 120 letters each".into());
        }
        if !self.order.is_empty() && kind != "board" {
            return Err("Only the sections of the Board's report can change places. The auditor's report follows SA 700".into());
        }
        if self.order.len() > 60 || self.order.iter().any(|l| l.chars().count() > 200) {
            return Err("The order of the sections could not be read".into());
        }
        Ok(Look { letterhead, ..self })
    }
    pub fn plain(&self) -> bool {
        *self == Look::default()
    }
}

fn numbered(text: &str) -> Option<&str> {
    text.split_once(". ").filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map(|x| x.1)
}

/// First and last block of each numbered section, with its title.
fn sections(doc: &Doc) -> Vec<(usize, usize, String)> {
    let mut out: Vec<(usize, usize, String)> = Vec::new();
    let mut inside = false;
    for (i, b) in doc.blocks.iter().enumerate() {
        match b {
            Block::Heading { level: 1, text } if numbered(text).is_some() => {
                out.push((i, i, numbered(text).unwrap_or_default().into()));
                inside = true;
            }
            Block::Sign { .. } | Block::Title { .. } | Block::Break => inside = false,
            _ if inside => out.last_mut().expect("a section is open").1 = i,
            _ => {}
        }
    }
    out
}

pub fn titles(doc: &Doc) -> Vec<String> {
    sections(doc).into_iter().map(|s| s.2).collect()
}

/// Puts the sections in a person's order and numbers them again. A section the order does not name stays behind the one
/// it follows in the program's order, so nothing is ever lost.
pub fn arrange(doc: &mut Doc, order: &[String]) {
    let all = sections(doc);
    let (Some(first), Some(last)) = (all.first().map(|s| s.0), all.last().map(|s| s.1)) else { return };
    // The last section ends with the closing lines before the signature. They stay where they are.
    if order.is_empty() || all.windows(2).any(|w| w[0].1 + 1 != w[1].0) {
        return;
    }
    let mut row: Vec<usize> = Vec::new();
    for t in order {
        if let Some(n) = all.iter().position(|s| s.2 == *t).filter(|n| !row.contains(n)) {
            row.push(n);
        }
    }
    for n in 0..all.len() {
        if !row.contains(&n) {
            let at = n.checked_sub(1).and_then(|b| row.iter().position(|x| *x == b)).map_or(0, |p| p + 1);
            row.insert(at, n);
        }
    }
    let mut from: Vec<usize> = (0..first).collect();
    from.extend(row.iter().flat_map(|n| all[*n].0..=all[*n].1));
    from.extend(last + 1..doc.blocks.len());
    let mut no = 0;
    doc.blocks = from
        .iter()
        .map(|i| match &doc.blocks[*i] {
            Block::Heading { level: 1, text } if numbered(text).is_some() => {
                no += 1;
                Block::Heading { level: 1, text: format!("{no}. {}", numbered(text).unwrap_or_default()) }
            }
            b => b.clone(),
        })
        .collect();
    for o in doc.own.iter_mut().chain(&mut doc.formed) {
        o.block = from.iter().position(|i| *i == o.block).unwrap_or(o.block);
    }
}

/// The report as it goes on paper, with the letterhead over it.
pub(crate) fn on_paper(doc: &Doc) -> Cow<'_, Doc> {
    match doc.look.as_ref().filter(|l| !l.letterhead.is_empty()) {
        None => Cow::Borrowed(doc),
        Some(l) => {
            let mut d = doc.clone();
            d.blocks.insert(0, Block::Para { text: l.letterhead.join("\n"), level: 0, style: Style::Centre });
            Cow::Owned(d)
        }
    }
}
