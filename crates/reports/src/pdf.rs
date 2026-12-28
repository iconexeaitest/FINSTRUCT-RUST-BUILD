//! Writes a report as a PDF from the same blocks as the Word file. The type is Arimo, which has the widths of
//! Arial, may be given away with the program and holds the rupee sign.
use crate::doc::{Block, Doc, Style};
use crate::GAP;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::text::{Font, TextDirection};
use std::collections::{HashMap, HashSet};

const FILES: [&[u8]; 4] = [
    include_bytes!("../../../data/fonts/Arimo-Regular.ttf"),
    include_bytes!("../../../data/fonts/Arimo-Bold.ttf"),
    include_bytes!("../../../data/fonts/Arimo-Italic.ttf"),
    include_bytes!("../../../data/fonts/Arimo-BoldItalic.ttf"),
];
const BODY: f32 = 12.0;
const HEAD: f32 = 14.0;
const TOP: f32 = 72.0;
const PAD: f32 = 4.0;
const LEADING: f32 = 1.28;
/// A table up to this part of a page is never cut.
const SHORT: f32 = 0.34;

/// Margins at the sides and at the bottom, in points, the height of a line in a text and in a table, and the space above
/// and below a row.
#[derive(Clone, Copy)]
struct Sheet {
    side: f32,
    bottom: f32,
    line: f32,
    row: f32,
    pad: f32,
}
const PDF: Sheet = Sheet { side: 56.0, bottom: 60.0, line: LEADING, row: LEADING, pad: PAD };
/// The page of the Word file, so that its list of contents can name the pages.
const WORD: Sheet = Sheet { side: 72.0, bottom: 72.0, line: 1.265, row: 1.15, pad: 3.5 };

const BLACK: [u8; 3] = [0, 0, 0];
const GREY: [u8; 3] = [64, 64, 64];
const RULE: [u8; 3] = [128, 128, 128];

pub(crate) struct Faces(Vec<ttf_parser::Face<'static>>);

impl Faces {
    fn width(&self, face: usize, size: f32, text: &str) -> f32 {
        let f = &self.0[face];
        let em = f32::from(f.units_per_em());
        text.chars().map(|c| f.glyph_index(c).and_then(|g| f.glyph_hor_advance(g)).map_or(em * 0.5, f32::from)).sum::<f32>() * size / em
    }
}

/// A word with the space after it, in one face.
#[derive(Clone)]
struct Word {
    text: String,
    face: usize,
    marked: bool,
    wide: f32,
}

type Lines = Vec<Vec<Word>>;

enum Op {
    Text {
        x: f32,
        y: f32,
        size: f32,
        face: usize,
        colour: [u8; 3],
        text: String,
    },
    Fill {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        colour: [u8; 3],
    },
    /// The page on which a block begins, set to the right edge `x`.
    PageOf {
        x: f32,
        y: f32,
        block: usize,
    },
}

/// A table cut into lines, before it stands on a page.
struct Grid {
    size: f32,
    w: Vec<f32>,
    top: Vec<Lines>,
    rows: Vec<Vec<Lines>>,
}

struct Paper<'a> {
    faces: &'a Faces,
    sheet: Sheet,
    size: (f32, f32),
    pages: Vec<Vec<Op>>,
    y: f32,
    starts: HashMap<usize, usize>,
    /// Smaller letters for a statement that has to stand on one page with its signatures.
    scale: f32,
}

impl Faces {
    pub(crate) fn load() -> Result<Faces, String> {
        Ok(Faces(FILES.iter().map(|f| ttf_parser::Face::parse(f, 0).map_err(|e| e.to_string())).collect::<Result<_, _>>()?))
    }
}

/// Text with **bold** parts and marked gaps, cut into lines of a width.
fn wrap(faces: &Faces, text: &str, size: f32, width: f32, bold: bool, italic: bool) -> Lines {
    // An amount is not parted from its rupee sign.
    let text = &text.replace("₹ ", "₹\u{a0}");
    let mut lines: Lines = vec![vec![]];
    let mut used = 0.0;
    let mut put = |text: &str, face: usize, marked: bool| {
        for (n, part) in text.split('\n').enumerate() {
            if n > 0 {
                lines.push(vec![]);
                used = 0.0;
            }
            for w in part.replace('\t', "    ").split_inclusive(' ') {
                let mut rest = w.to_string();
                while !rest.is_empty() {
                    let bare = faces.width(face, size, rest.trim_end());
                    if used + bare > width && used > 0.0 {
                        lines.push(vec![]);
                        used = 0.0;
                    }
                    // A word longer than the line, such as an address, is cut where it reaches the edge.
                    let mut cut = rest.len();
                    if bare > width {
                        let mut n = 0.0;
                        for (i, c) in rest.char_indices() {
                            n += faces.width(face, size, c.encode_utf8(&mut [0; 4]));
                            if n > width && i > 0 {
                                cut = i;
                                break;
                            }
                        }
                    }
                    let left = rest.split_off(cut);
                    let wide = faces.width(face, size, &rest);
                    used += wide;
                    if let Some(l) = lines.last_mut() {
                        l.push(Word { text: std::mem::replace(&mut rest, left), face, marked, wide });
                    }
                }
            }
        }
    };
    for (i, part) in text.split("**").enumerate() {
        let face = usize::from(bold || i % 2 == 1) + 2 * usize::from(italic);
        let mut rest = part;
        while let Some(at) = rest.find(GAP) {
            let end = rest[at..].find(']').map_or(rest.len(), |e| at + e + 1);
            put(&rest[..at], face, false);
            put(&rest[at..end], face, true);
            rest = &rest[end..];
        }
        put(rest, face, false);
    }
    lines
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Centre,
    Right,
}

impl Paper<'_> {
    /// Space above and below the text of a row. It gives way before the letters do.
    fn pad(&self) -> f32 {
        self.sheet.pad * self.scale.powi(3)
    }
    fn wide(&self) -> f32 {
        self.size.0 - 2.0 * self.sheet.side
    }
    fn left(&self) -> f32 {
        self.size.1 - self.sheet.bottom - self.y
    }
    /// The height that a page offers.
    fn page(&self) -> f32 {
        self.size.1 - TOP - self.sheet.bottom
    }
    fn turn(&mut self) {
        self.pages.push(vec![]);
        self.y = TOP;
    }
    /// Starts a page when the next part would not fit on this one.
    fn room(&mut self, height: f32) {
        if self.left() < height && self.y > TOP {
            self.turn();
        }
    }
    fn op(&mut self, op: Op) {
        if let Some(p) = self.pages.last_mut() {
            p.push(op);
        }
    }
    fn line(&mut self, words: &[Word], x: f32, y: f32, width: f32, size: f32, side: Side) {
        let end = words.len();
        let full: f32 = words.iter().enumerate().map(|(i, w)| if i + 1 == end { self.faces.width(w.face, size, w.text.trim_end()) } else { w.wide }).sum();
        let mut at = x + match side {
            Side::Left => 0.0,
            Side::Centre => (width - full) / 2.0,
            Side::Right => width - full,
        };
        // Words of one face are drawn together, so that the text can be searched and copied.
        let mut i = 0;
        while i < end {
            let (face, marked) = (words[i].face, words[i].marked);
            let run: Vec<&Word> = words[i..].iter().take_while(|w| (w.face, w.marked) == (face, marked)).collect();
            let wide: f32 = run.iter().map(|w| w.wide).sum();
            if marked {
                self.op(Op::Fill { x: at, y: y - size, w: wide, h: size * 1.25, colour: [255, 240, 0] });
            }
            self.op(Op::Text { x: at, y, size, face, colour: BLACK, text: run.iter().map(|w| w.text.as_str()).collect() });
            at += wide;
            i += run.len();
        }
    }
    fn para(&mut self, lines: &Lines, x: f32, width: f32, size: f32, side: Side, after: f32) {
        for (i, l) in lines.iter().enumerate() {
            // No single line of a paragraph stands alone, at the foot of a page or at the top of the next.
            let pair = i + 2 == lines.len() || (i == 0 && lines.len() > 1);
            let all = if i == 0 && lines.len() == 3 { 3.0 } else { f32::from(1 + u8::from(pair)) };
            self.room(all * size * self.sheet.line);
            self.y += size * self.sheet.line;
            self.line(l, x, self.y - size * 0.28, width, size, side);
        }
        self.y += after;
    }

    fn grid(&self, head: &[String], rows: &[Vec<String>], widths: &[u32], figures: &[usize], bold: &[usize]) -> Grid {
        let mut size: f32 = match head.len() {
            0..=5 => 11.0,
            6..=8 => 9.0,
            9..=11 => 8.0,
            _ => 6.4,
        };
        let whole = widths.iter().sum::<u32>().max(1) as f32;
        let w: Vec<f32> = widths.iter().map(|x| *x as f32 * self.wide() / whole).collect();
        let faces = self.faces;
        // A figure is never broken over two lines. The whole table gets smaller letters instead.
        let tight = rows.iter().flat_map(|r| figures.iter().filter_map(|i| Some((r.get(*i)?, w.get(*i)?)))).filter(|(t, _)| !t.contains(' '));
        // Nor is a word of a heading.
        let words = head.iter().zip(&w).flat_map(|(t, w)| t.split(' ').map(move |t| (t, w)));
        let need = tight.map(|(t, w)| (t.as_str(), w)).chain(words).map(|(t, w)| faces.width(1, size, t) / (w - 2.0 * PAD - 0.5)).fold(1.0, f32::max);
        size = (size * self.scale / need).max(5.0);
        let cells = |r: &[String], strong: bool| -> Vec<Lines> { r.iter().zip(&w).map(|(t, w)| wrap(faces, t, size, w - 2.0 * PAD, strong, false)).collect() };
        let (top, rows) = (cells(head, true), rows.iter().enumerate().map(|(i, r)| cells(r, bold.contains(&i))).collect());
        Grid { size, top, rows, w }
    }
    fn tall(&self, cells: &[Lines], size: f32) -> f32 {
        cells.iter().map(Vec::len).max().unwrap_or(1).max(1) as f32 * size * self.sheet.row + self.pad()
    }
    /// The height a table has to find below its heading: all of it when it is short, else the head and three rows.
    fn start_of(&self, g: &Grid) -> f32 {
        let all: f32 = self.tall(&g.top, g.size) + g.rows.iter().map(|r| self.tall(r, g.size)).sum::<f32>();
        if all <= self.page() * SHORT {
            return all;
        }
        (self.tall(&g.top, g.size) + g.rows.iter().take(3).map(|r| self.tall(r, g.size)).sum::<f32>()).min(self.page() * SHORT)
    }

    fn table(&mut self, g: &Grid, figures: &[usize], below: f32) {
        let (size, w, n) = (g.size, &g.w, g.rows.len());
        let tall = |p: &Self, c: &[Lines]| p.tall(c, size);
        // A table of two or three lines before the signatures goes with them.
        self.room(self.start_of(g) + if n <= 3 { below } else { 0.0 });
        self.row(&g.top, w, size, figures, true);
        for (i, r) in g.rows.iter().enumerate() {
            // The last rows go with the signatures, which never stand on a page alone.
            let last = below > 0.0 && i + 3 == n.max(3) && self.left() < below + 3.0 * tall(self, r);
            // A heading inside the table stays with the row below it, and a total with the row above it.
            let heading = r.len() > 1 && r[1..].iter().all(|c| c.iter().all(|l| l.iter().all(|w| w.text.trim().is_empty())));
            let pair = if heading || i + 2 == n { g.rows.get(i + 1).map_or(0.0, |r| tall(self, r)) } else { 0.0 };
            if last || self.left() < (tall(self, r) + pair).min(self.page() - tall(self, &g.top)) {
                self.turn();
                self.row(&g.top, w, size, figures, true);
            }
            let mut c = r.clone();
            // A row longer than a page goes on over the next ones.
            while tall(self, &c) > self.left() {
                let fit = (((self.left() - self.pad()) / (size * self.sheet.row)) as usize).max(1);
                let rest: Vec<Lines> = c.iter_mut().map(|l| if l.len() > fit { l.split_off(fit) } else { vec![] }).collect();
                self.row(&c, w, size, figures, false);
                self.turn();
                self.row(&g.top, w, size, figures, true);
                c = rest;
            }
            self.row(&c, w, size, figures, false);
        }
        self.y += 10.0;
    }
    fn row(&mut self, cells: &[Lines], w: &[f32], size: f32, figures: &[usize], top: bool) {
        let height = self.tall(cells, size);
        let (y, side_at) = (self.y, self.sheet.side);
        let full: f32 = w.iter().sum();
        if top {
            self.op(Op::Fill { x: side_at, y, w: full, h: height, colour: [231, 230, 230] });
        }
        let mut x = side_at;
        for (i, c) in cells.iter().enumerate() {
            for (n, l) in c.iter().enumerate() {
                let side = if figures.contains(&i) { Side::Right } else { Side::Left };
                self.line(l, x + PAD, y + self.pad() / 2.0 + (n + 1) as f32 * size * self.sheet.row - size * 0.28, w[i] - 2.0 * PAD, size, side);
            }
            x += w[i];
        }
        let mut x = side_at;
        for wide in w.iter().chain([&0.0]) {
            self.op(Op::Fill { x, y, w: 0.5, h: height, colour: RULE });
            x += wide;
        }
        for at in [y, y + height] {
            self.op(Op::Fill { x: side_at, y: at, w: full + 0.5, h: 0.5, colour: RULE });
        }
        self.y += height;
    }
}

impl<'a> Paper<'a> {
    fn new(faces: &'a Faces, sheet: Sheet, wide: bool, scale: f32) -> Paper<'a> {
        Paper { faces, sheet, size: if wide { (841.9, 595.3) } else { (595.3, 841.9) }, pages: vec![vec![]], y: TOP, starts: HashMap::new(), scale }
    }
}

/// How much smaller each block has to be set, so that a statement stands on one page with its signatures. One that
/// is too long even so keeps its size and goes over to a second page. Word uses the same answer.
pub(crate) fn scales(doc: &Doc, faces: &Faces) -> HashMap<usize, f32> {
    let mut out = HashMap::new();
    for (a, z) in doc.signed_pages() {
        let fits = |s: &f32| {
            let mut p = Paper::new(faces, PDF, doc.wide, *s);
            (a..=z).for_each(|i| lay(doc, i, &mut p));
            p.pages.len() == 1
        };
        if let Some(s) = (0..=if doc.full_size { 7 } else { 8 }).map(|n| 1.0 - n as f32 * 0.04).find(fits) {
            out.extend((a..=z).map(|i| (i, s)));
        }
    }
    out
}

/// All blocks on their pages.
fn laid<'a>(doc: &Doc, faces: &'a Faces, sheet: Sheet, scale: &HashMap<usize, f32>) -> Paper<'a> {
    let mut p = Paper::new(faces, sheet, doc.wide, 1.0);
    for i in 0..doc.blocks.len() {
        p.scale = scale.get(&i).copied().unwrap_or(1.0);
        lay(doc, i, &mut p);
    }
    p
}

/// What Word needs to know of the pages: the size of each statement, the tables that stand whole, and the page on which
/// each part begins. Word counts the pages again when the file is printed or the list is updated.
pub(crate) struct Pages {
    pub scale: HashMap<usize, f32>,
    pub short: HashSet<usize>,
    pub starts: HashMap<usize, usize>,
}
pub(crate) fn pages(doc: &Doc) -> Result<Pages, String> {
    let faces = Faces::load()?;
    let scale = scales(doc, &faces);
    let p = laid(doc, &faces, WORD, &scale);
    let short = |b: &Block| {
        matches!(b, Block::Table { head, rows, widths, figures, bold } if {
            let g = p.grid(head, rows, widths, figures, bold);
            p.start_of(&g) >= p.tall(&g.top, g.size) + g.rows.iter().map(|r| p.tall(r, g.size)).sum::<f32>()
        })
    };
    let short = doc.blocks.iter().enumerate().filter(|(_, b)| short(b)).map(|(i, _)| i).collect();
    Ok(Pages { scale, short, starts: p.starts })
}

/// Text that opens what follows: the title of a table, or words that end in a colon.
pub(crate) fn opens(b: &Block, next: Option<&Block>) -> bool {
    match b {
        // The title of a policy is a line in bold.
        Block::Para { text, .. } if text.len() > 4 && text.starts_with("**") && text.ends_with("**") && text.matches("**").count() == 2 => next.is_some(),
        Block::Para { text, style, .. } => match next {
            Some(Block::Table { .. }) => *style != Style::Plain || text.trim_end().ends_with(':'),
            Some(Block::Item { .. } | Block::Para { .. } | Block::Heading { .. }) => text.trim_end().ends_with(':') || *style == Style::Bold,
            _ => false,
        },
        Block::Item { text, style, .. } => *style == Style::Bold || text.trim_end().ends_with(':'),
        _ => false,
    }
}

/// The least height that has to stand together from a block on, so that no heading is left alone at the foot of a page.
fn lead(doc: &Doc, i: usize, p: &Paper) -> f32 {
    let (faces, full, line) = (p.faces, p.wide(), BODY * p.scale * p.sheet.line);
    let Some(b) = doc.blocks.get(i) else { return 0.0 };
    let next = doc.blocks.get(i + 1);
    let text = |t: &str, level: u8, strong: bool, more: f32| wrap(faces, t, BODY * p.scale, full - f32::from(level) * 31.0 - more, strong, false).len() as f32;
    // Three lines are kept whole, of a longer text two.
    let some = |n: f32| if n > 3.0 { 2.0 * line } else { n * line };
    let height = match b {
        Block::Heading { level, text: t } => {
            let size = if *level == 1 { HEAD } else { BODY };
            wrap(faces, t, size, full, true, false).len() as f32 * size * p.sheet.line + 13.0 + lead(doc, i + 1, p)
        }
        Block::Para { text: t, level, style } => match next {
            Some(Block::Sign { .. }) => text(t, *level, false, 0.0) * line + 7.0 + lead(doc, i + 1, p),
            _ if opens(b, next) => text(t, *level, *style == Style::Bold, 0.0) * line + 7.0 + lead(doc, i + 1, p),
            _ => some(text(t, *level, false, 0.0)),
        },
        Block::Item { text: t, level, style, .. } => {
            let n = text(t, *level, *style == Style::Bold, 31.0);
            if opens(b, next) {
                n * line + 6.0 + lead(doc, i + 1, p)
            } else {
                some(n)
            }
        }
        Block::Table { head, rows, widths, figures, bold } => p.start_of(&p.grid(head, rows, widths, figures, bold)),
        Block::Sign { left, right } => 26.0 + left.len().max(right.len()) as f32 * line,
        Block::Title { .. } | Block::Contents | Block::Break => 0.0,
    };
    height.min(p.page())
}

fn lay(doc: &Doc, i: usize, p: &mut Paper) {
    let faces = p.faces;
    let side_at = p.sheet.side;
    let full = p.wide();
    let body = BODY * p.scale;
    if let Some(b) = doc.blocks.get(i) {
        match b {
            Block::Title { text, .. } => {
                let l = wrap(faces, text, HEAD, full, true, false);
                p.room(HEAD * p.sheet.line * l.len() as f32 + 60.0);
                p.starts.insert(i, p.pages.len());
                p.y += 6.0;
                p.para(&l, side_at, full, HEAD, Side::Centre, 8.0);
            }
            Block::Heading { level, text } => {
                let size = if *level == 1 { HEAD } else { BODY };
                let l = wrap(faces, text, size, full, true, false);
                p.room(lead(doc, i, p));
                p.starts.insert(i, p.pages.len());
                if p.y > TOP {
                    p.y += 8.0;
                }
                p.para(&l, side_at, full, size, Side::Left, 5.0);
            }
            Block::Para { text, level, style } => {
                let x = f32::from(*level) * 31.0;
                let (bold, italic) = (matches!(style, Style::Bold | Style::Centre), matches!(style, Style::Italic | Style::Under));
                let l = wrap(faces, text, body, full - x, bold, italic);
                let side = if matches!(style, Style::Centre | Style::Under) { Side::Centre } else { Side::Left };
                // A signature never stands on a page of its own.
                p.room(lead(doc, i, p));
                p.para(&l, side_at + x, full - x, body, side, 7.0);
            }
            Block::Item { mark, text, level, style } => {
                let x = side_at + f32::from(*level) * 31.0;
                let bold = *style == Style::Bold;
                let l = wrap(faces, text, BODY, full - (x - side_at) - 31.0, bold, false);
                p.room(lead(doc, i, p));
                let m = wrap(faces, mark, BODY, 60.0, bold, false);
                p.line(&m[0], x, p.y + BODY * p.sheet.line - BODY * 0.28, 60.0, BODY, Side::Left);
                p.para(&l, x + 31.0, full - (x - side_at) - 31.0, BODY, Side::Left, 6.0);
            }
            Block::Table { head, rows, widths, figures, bold } => {
                // A line or two may stand between the table and the place to sign.
                let mut said = 0.0;
                let mut at = i + 1;
                while let Some(Block::Para { text, .. }) = doc.blocks.get(at).filter(|_| doc.full_size && at < i + 4) {
                    said += wrap(faces, text, body, full, false, false).len() as f32 * body * p.sheet.line + 7.0;
                    at += 1;
                }
                let below = match doc.blocks.get(at) {
                    Some(Block::Sign { left, right }) => said + 36.0 + left.len().max(right.len()) as f32 * body * p.sheet.line,
                    _ => 0.0,
                };
                p.table(&p.grid(head, rows, widths, figures, bold), figures, below);
            }
            Block::Sign { left, right } => {
                p.y += 12.0;
                let half = full / 2.0 - 10.0;
                let side = |t: &[String]| -> Lines { t.iter().flat_map(|t| wrap(faces, t, body, half, false, false)).collect() };
                let (l, r) = (side(left), side(right));
                let tall = l.len().max(r.len()) as f32 * body * p.sheet.line;
                p.room(tall);
                let y = p.y;
                if left.len() == right.len() {
                    // Both sides row by row, so that each line stands level with its neighbour.
                    for (a, b) in left.iter().zip(right) {
                        let top = p.y;
                        p.para(&side(std::slice::from_ref(a)), side_at, half, body, Side::Left, 0.0);
                        let low = std::mem::replace(&mut p.y, top);
                        p.para(&side(std::slice::from_ref(b)), side_at + full / 2.0 + 10.0, half, body, Side::Left, 0.0);
                        p.y = p.y.max(low);
                    }
                    p.y += 14.0;
                    return;
                }
                // The place and the date stand level with the last line of the signature.
                p.y = y + (r.len().saturating_sub(l.len())) as f32 * body * p.sheet.line;
                p.para(&l, side_at, half, body, Side::Left, 0.0);
                p.y = y;
                p.para(&r, side_at + full / 2.0 + 10.0, half, body, Side::Left, 0.0);
                p.y = y + tall + 14.0;
            }
            Block::Contents => {
                p.para(&wrap(faces, "Contents", HEAD, full, true, false), side_at, full, HEAD, Side::Centre, 8.0);
                for (n, b) in doc.blocks.iter().enumerate() {
                    if let Block::Heading { level: 1, text } | Block::Title { text, listed: true } = b {
                        p.para(&wrap(faces, text, BODY, full - 40.0, false, false), side_at, full - 40.0, BODY, Side::Left, 2.0);
                        let y = p.y - 2.0 - BODY * 0.28;
                        p.op(Op::PageOf { x: side_at + full, y, block: n });
                    }
                }
                p.turn();
            }
            Block::Break => {
                if p.y > TOP {
                    p.turn();
                }
            }
        }
    }
}

/// The PDF. `draft` is printed at the top of every page until the paper is signed.
pub fn pdf(doc: &Doc, title: &str, company: &str, draft: Option<&str>) -> Result<Vec<u8>, String> {
    let paper = crate::look::on_paper(doc);
    let doc = paper.as_ref();
    let faces = Faces::load()?;
    let fonts: Vec<Font> = FILES.iter().map(|f| Font::new((*f).into(), 0).ok_or("A font could not be read")).collect::<Result<_, _>>()?;
    let scale = scales(doc, &faces);
    let p = laid(doc, &faces, PDF, &scale);
    let count = p.pages.len();
    let mut out = krilla::Document::new();
    out.set_metadata(Metadata::new().title(format!("{title}, {company}")).creator("FinStruct".into()));
    let centre =
        |text: &str, y: f32, size: f32, face: usize, colour: [u8; 3]| Op::Text { x: (p.size.0 - faces.width(face, size, text)) / 2.0, y, size, face, colour, text: text.into() };
    for (n, ops) in p.pages.iter().enumerate() {
        let mut page = out.start_page_with(PageSettings::from_wh(p.size.0, p.size.1).ok_or("The page has no size")?);
        let mut s = page.surface();
        let mut frame = vec![centre(company, 34.0, 9.0, 1, GREY), centre(&format!("Page {} of {count}", n + 1), p.size.1 - 28.0, 9.0, 0, GREY)];
        if let Some(d) = draft {
            frame.push(centre(d, 47.0, 9.0, 1, [192, 0, 0]));
        }
        for op in ops.iter().chain(&frame) {
            let fill = |c: [u8; 3]| Some(Fill { paint: rgb::Color::new(c[0], c[1], c[2]).into(), ..Default::default() });
            match op {
                Op::Fill { x, y, w, h, colour } => {
                    let mut b = PathBuilder::new();
                    if let Some(r) = Rect::from_xywh(*x, *y, *w, *h) {
                        b.push_rect(r);
                    }
                    if let Some(path) = b.finish() {
                        s.set_fill(fill(*colour));
                        s.draw_path(&path);
                    }
                }
                Op::Text { x, y, size, face, colour, text } => {
                    s.set_fill(fill(*colour));
                    s.draw_text(Point::from_xy(*x, *y), fonts[*face].clone(), *size, text, false, TextDirection::LeftToRight);
                }
                Op::PageOf { x, y, block } => {
                    let text = p.starts.get(block).map(usize::to_string).unwrap_or_default();
                    s.set_fill(fill(BLACK));
                    s.draw_text(Point::from_xy(x - faces.width(0, BODY, &text), *y), fonts[0].clone(), BODY, &text, false, TextDirection::LeftToRight);
                }
            }
        }
        s.finish();
        page.finish();
    }
    out.finish().map_err(|e| format!("The PDF could not be written: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_statement_stands_on_one_page_with_its_signatures() {
        let faces = Faces::load().unwrap();
        // Pages the statement takes, and whether the last one has rows of the table beside the signatures.
        let laid = |rows: usize| {
            let mut d = Doc::default();
            d.annexure("Balance sheet");
            let line = |i: usize| vec![format!("Line {i}"), "1".into(), "1,00,000.00".into(), "1,00,000.00".into()];
            let head = ["Particulars", "Note", "This year", "Last year"].map(String::from).to_vec();
            d.blocks.push(Block::Table { head, rows: (0..rows).map(line).collect(), widths: vec![52, 8, 20, 20], figures: vec![2, 3], bold: vec![] });
            d.sign(vec!["As per our report".into(); 10], vec!["Director".into(); 10]);
            let scale = scales(&d, &faces);
            let p = super::laid(&d, &faces, PDF, &scale);
            let has = |t: &str| p.pages.last().unwrap().iter().any(|o| matches!(o, Op::Text { text, .. } if text.starts_with(t)));
            (p.pages.len(), has("Line") && has("Director"), scale.get(&1).copied())
        };
        assert_eq!(laid(10), (1, true, Some(1.0)));
        let (pages, together, scale) = laid(38);
        assert!(pages == 1 && together && scale.unwrap() < 1.0, "{scale:?}");
        assert_eq!(laid(90), (3, true, None));
        // No length leaves the signatures alone on a page.
        assert!((55..75).all(|n| laid(n).1));
    }

    /// The pages of a paper as the words that begin on them.
    fn read(d: &Doc) -> Vec<String> {
        let faces = Faces::load().unwrap();
        let p = super::laid(d, &faces, PDF, &scales(d, &faces));
        p.pages.iter().map(|p| p.iter().filter_map(|o| if let Op::Text { text, .. } = o { Some(text.as_str()) } else { None }).collect::<Vec<_>>().join("\n")).collect()
    }
    fn small(n: usize) -> Block {
        let line = |i: usize| vec![format!("Row {i}"), "1.00".into()];
        Block::Table { head: vec!["Particulars".into(), "Amount".into()], rows: (1..=n).map(line).collect(), widths: vec![70, 30], figures: vec![1], bold: vec![] }
    }

    #[test]
    fn a_heading_a_short_table_and_a_total_are_never_left_alone() {
        for lines in 30..60 {
            let mut d = Doc::default();
            (0..lines).for_each(|_| d.para("A line."));
            d.heading("Opinion");
            d.sub("Second heading");
            d.styled("Table title", Style::Bold);
            d.blocks.push(small(6));
            let pages = read(&d);
            let of = |t: &str| pages.iter().position(|p| p.contains(t));
            assert_eq!(of("Opinion"), of("Row 1"), "{lines}");
            assert_eq!(of("Row 1"), of("Row 6"), "{lines}");

            // A long table is cut, but its last row takes the one before it along, and the head is printed again.
            let mut d = Doc::default();
            (0..lines).for_each(|_| d.para("A line."));
            d.blocks.push(small(45));
            let pages = read(&d);
            let of = |t: &str| pages.iter().position(|p| p.contains(t)).unwrap();
            assert_eq!(of("Row 44"), of("Row 45"), "{lines}");
            assert!(pages.iter().filter(|p| p.contains("Row ")).all(|p| p.contains("Particulars")), "{lines}");
        }
    }

    #[test]
    fn a_paragraph_leaves_no_line_alone() {
        for lines in 25..40 {
            let mut d = Doc::default();
            (0..lines).for_each(|_| d.para("A line."));
            d.para((1..=6).map(|i| format!("Part {i}")).collect::<Vec<_>>().join("\n"));
            let pages = read(&d);
            let of = |t: &str| pages.iter().position(|p| p.contains(t)).unwrap();
            assert!(of("Part 1") == of("Part 2") && of("Part 5") == of("Part 6"), "{lines}");
        }
    }
}
