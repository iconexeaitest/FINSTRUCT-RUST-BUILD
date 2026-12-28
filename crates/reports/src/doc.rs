//! A report as a list of blocks. The screen and the Word file are both made from it, so they always say the same.
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Block {
    /// A title in the middle of the page. An annexure starts with one that also goes into the contents.
    Title {
        text: String,
        listed: bool,
    },
    Heading {
        level: u8,
        text: String,
    },
    Para {
        text: String,
        #[serde(default)]
        level: u8,
        #[serde(default)]
        style: Style,
    },
    /// "(a)" with its text beside it.
    Item {
        mark: String,
        text: String,
        level: u8,
        #[serde(default)]
        style: Style,
    },
    Table {
        head: Vec<String>,
        rows: Vec<Vec<String>>,
        /// Share of the width for each column.
        widths: Vec<u32>,
        /// Columns set to the right.
        figures: Vec<usize>,
        bold: Vec<usize>,
    },
    Sign {
        left: Vec<String>,
        right: Vec<String>,
    },
    Contents,
    Break,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Plain,
    Bold,
    Italic,
    /// In the middle of the page, bold.
    Centre,
    /// In the middle of the page, italic.
    Under,
}

/// A paragraph that a person worded in their own way.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Own {
    pub block: usize,
    pub standard: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Doc {
    pub blocks: Vec<Block>,
    pub own: Vec<Own>,
    /// Paragraphs in the words of the chosen format. One without a standard text is only in that format.
    #[serde(default)]
    pub formed: Vec<Own>,
    /// Printed across the page, for tables with many columns.
    #[serde(default)]
    pub wide: bool,
    /// A statement that would need letters below nine points for one page goes over to a second one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full_size: bool,
    /// Letters, letterhead and order that a person set. A signed report keeps its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<crate::look::Look>,
}

/// The key a paragraph's own wording is kept under. It follows the standard text, so when a figure or an answer changes
/// that text, the old wording no longer applies and the standard text comes back.
pub fn own_key(kind: &str, standard: &str) -> String {
    let h = standard.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("own.{kind}.{h:016x}")
}

impl Doc {
    pub fn title(&mut self, text: impl Into<String>) {
        self.blocks.push(Block::Title { text: text.into(), listed: false });
    }
    /// The title of an annexure, on a page of its own.
    pub fn annexure(&mut self, text: impl Into<String>) {
        self.blocks.push(Block::Break);
        self.blocks.push(Block::Title { text: text.into(), listed: true });
    }
    pub fn heading(&mut self, text: impl Into<String>) {
        self.blocks.push(Block::Heading { level: 1, text: text.into() });
    }
    pub fn sub(&mut self, text: impl Into<String>) {
        self.blocks.push(Block::Heading { level: 2, text: text.into() });
    }
    pub fn para(&mut self, text: impl Into<String>) {
        self.styled(text, Style::Plain);
    }
    pub fn styled(&mut self, text: impl Into<String>, style: Style) {
        let text = text.into();
        if !text.is_empty() {
            self.blocks.push(Block::Para { text, level: 0, style });
        }
    }
    pub fn inner(&mut self, text: impl Into<String>, level: u8) {
        self.blocks.push(Block::Para { text: text.into(), level, style: Style::Plain });
    }
    pub fn item(&mut self, mark: impl Into<String>, text: impl Into<String>, level: u8) {
        self.blocks.push(Block::Item { mark: mark.into(), text: text.into(), level, style: Style::Plain });
    }
    pub fn bold_item(&mut self, mark: impl Into<String>, text: impl Into<String>) {
        self.blocks.push(Block::Item { mark: mark.into(), text: text.into(), level: 0, style: Style::Bold });
    }
    /// A statement with its signatures, first and last block: a listed title, then only text and tables up to the
    /// place to sign. It belongs on one page.
    pub fn signed_pages(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (i, _) in self.blocks.iter().enumerate().filter(|(_, b)| matches!(b, Block::Title { listed: true, .. })) {
            let inside = self.blocks[i + 1..].iter().take_while(|b| matches!(b, Block::Para { .. } | Block::Table { .. })).count();
            let table = self.blocks[i..=i + inside].iter().any(|b| matches!(b, Block::Table { .. }));
            if table && matches!(self.blocks.get(i + inside + 1), Some(Block::Sign { .. })) {
                out.push((i, i + inside + 1));
            }
        }
        out
    }
    pub fn sign(&mut self, left: Vec<String>, right: Vec<String>) {
        self.blocks.push(Block::Sign { left, right });
    }
    /// A person's words: each line a paragraph, and lines with " | " a table whose first row is the heading.
    pub fn words(&mut self, text: &str, level: u8) {
        let mut rows: Vec<Vec<String>> = Vec::new();
        for l in crate::lines(text).into_iter().map(Some).chain([None]) {
            if let Some(l) = l.as_ref().filter(|l| l.contains(" | ")) {
                rows.push(l.split(" | ").map(|c| c.trim().to_string()).collect());
                continue;
            }
            if !rows.is_empty() {
                self.table_of(std::mem::take(&mut rows));
            }
            if let Some(l) = l {
                self.inner(l, level);
            }
        }
    }
    fn table_of(&mut self, mut rows: Vec<Vec<String>>) {
        let n = rows.iter().map(Vec::len).max().unwrap_or(1);
        rows.iter_mut().for_each(|r| r.resize(n, String::new()));
        let head = rows.remove(0);
        let number = |c: &String| c.is_empty() || c.eq_ignore_ascii_case("nil") || c.chars().all(|x| x.is_ascii_digit() || ",.()-% ".contains(x));
        let figures = (0..n).filter(|i| !rows.is_empty() && rows.iter().all(|r| number(&r[*i])) && rows.iter().any(|r| !r[*i].is_empty())).collect();
        self.blocks.push(Block::Table { widths: vec![1; n], head, rows, figures, bold: vec![] });
    }

    /// Every word of the report, for a check.
    pub fn text(&self) -> String {
        let mut out: Vec<&str> = Vec::new();
        for b in &self.blocks {
            match b {
                Block::Title { text, .. } | Block::Heading { text, .. } | Block::Para { text, .. } => out.push(text),
                Block::Item { mark, text, .. } => out.extend([mark.as_str(), text]),
                Block::Table { head, rows, .. } => out.extend(head.iter().chain(rows.iter().flatten()).map(String::as_str)),
                Block::Sign { left, right } => out.extend(left.iter().chain(right).map(String::as_str)),
                Block::Contents | Block::Break => {}
            }
        }
        out.join("\n")
    }
}
