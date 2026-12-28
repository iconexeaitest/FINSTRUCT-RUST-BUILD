//! Writes a report as a Word file. Headings 14 point and text 12 point in Arial, on A4.
use crate::doc::{Block, Doc, Style};
use crate::GAP;
use std::collections::HashMap;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
/// The width between the margins, in twentieths of a point: upright and across.
const WIDTH: u32 = 9026;
const ACROSS: u32 = 13958;

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

fn run(text: &str, bold: bool, italic: bool, marked: bool) -> String {
    let mut p = String::new();
    if bold {
        p.push_str("<w:b/>");
    }
    if italic {
        p.push_str("<w:i/>");
    }
    if marked {
        p.push_str(r#"<w:highlight w:val="yellow"/>"#);
    }
    let body: Vec<String> = text
        .split('\n')
        .map(|l| l.split('\t').map(|t| format!(r#"<w:t xml:space="preserve">{}</w:t>"#, esc(&t.replace("₹ ", "₹\u{a0}")))).collect::<Vec<_>>().join("<w:tab/>"))
        .collect();
    format!("<w:r><w:rPr>{p}</w:rPr>{}</w:r>", body.join("<w:br/>"))
}

/// Text with **bold** parts. What is not yet answered is marked in yellow.
fn runs(text: &str, bold: bool, italic: bool) -> String {
    let mut out = String::new();
    for (i, part) in text.split("**").enumerate() {
        let strong = bold || i % 2 == 1;
        let mut rest = part;
        while let Some(at) = rest.find(GAP) {
            let end = rest[at..].find(']').map_or(rest.len(), |e| at + e + 1);
            if at > 0 {
                out.push_str(&run(&rest[..at], strong, italic, false));
            }
            out.push_str(&run(&rest[at..end], strong, italic, true));
            rest = &rest[end..];
        }
        if !rest.is_empty() {
            out.push_str(&run(rest, strong, italic, false));
        }
    }
    out
}

fn para(props: &str, inner: &str) -> String {
    format!("<w:p><w:pPr>{props}</w:pPr>{inner}</w:p>")
}

/// A field with the value it shows until Word works it out again.
fn field(code: &str, shown: &str) -> String {
    format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> {code} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>{shown}</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#
    )
}

fn cell(width: u32, props: &str, inner: &str) -> String {
    format!(r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>{props}</w:tcPr>{inner}</w:tc>"#)
}

fn table(head: &[String], rows: &[Vec<String>], widths: &[u32], figures: &[usize], bold: &[usize], width: u32, (one_page, short): (Option<f32>, bool)) -> String {
    let (scale, keep_all) = (one_page.unwrap_or(1.0), one_page.is_some());
    let whole: u32 = widths.iter().sum::<u32>().max(1);
    let w: Vec<u32> = widths.iter().map(|x| x * width / whole).collect();
    let line = r#"w:val="single" w:sz="4" w:space="0" w:color="808080""#;
    let mut t = String::from(r#"<w:tbl><w:tblPr>"#);
    t.push_str(&format!(r#"<w:tblW w:w="{}" w:type="dxa"/><w:tblBorders>"#, w.iter().sum::<u32>()));
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        t.push_str(&format!("<w:{side} {line}/>"));
    }
    t.push_str(r#"</w:tblBorders><w:tblLayout w:type="fixed"/><w:tblCellMar><w:left w:w="85" w:type="dxa"/><w:right w:w="85" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>"#);
    w.iter().for_each(|x| t.push_str(&format!(r#"<w:gridCol w:w="{x}"/>"#)));
    t.push_str("</w:tblGrid>");
    // Many columns need smaller letters, and a figure is never broken over two lines.
    let usual = match head.len() {
        0..=5 => 22,
        6..=8 => 18,
        9..=11 => 16,
        _ => 13,
    };
    let em = |t: &str| t.chars().map(|c| if c.is_ascii_digit() || !c.is_ascii() { 0.556 } else { 0.333 }).sum::<f64>();
    let fits = |i: &usize| {
        let widest = rows.iter().filter_map(|r| r.get(*i)).filter(|t| !t.contains(' ')).map(|t| em(t)).fold(0.0, f64::max);
        (f64::from(w.get(*i).copied().unwrap_or(0).saturating_sub(180)) / 10.0 / widest.max(0.1)) as u32
    };
    // Nor is a word of a heading.
    let words = |(t, w): (&String, &u32)| {
        let widest = t.split(' ').map(|x| x.chars().count()).max().unwrap_or(0) as f64 * 0.58;
        (f64::from(w.saturating_sub(180)) / 10.0 / widest.max(0.1)) as u32
    };
    let size = figures.iter().map(fits).chain(head.iter().zip(&w).map(words)).min().unwrap_or(usual).clamp(10, usual);
    let size = ((size as f32 * scale) as u32).max(10);
    let small = if size == 22 { String::new() } else { letters(size) };
    let gap = (30.0 * scale.powi(3)) as u32;
    let tight = if keep_all { format!(r#"<w:spacing w:before="{gap}" w:after="{gap}"/>"#) } else { String::new() };
    let mut row = |cells: &[String], top: bool, strong: bool, keep: bool| {
        let keep = if keep { "<w:keepNext/>" } else { "" };
        // Only a row that would fill much of a page is cut.
        let long = cells.iter().any(|c| c.chars().count() > 700);
        t.push_str(match (top, long) {
            (true, _) => "<w:tr><w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>",
            (_, false) => "<w:tr><w:trPr><w:cantSplit/></w:trPr>",
            _ => "<w:tr>",
        });
        for (i, c) in cells.iter().enumerate() {
            let side = if figures.contains(&i) { "right" } else { "left" };
            let fill = if top { r#"<w:shd w:val="clear" w:color="auto" w:fill="E7E6E6"/>"# } else { "" };
            let p = para(&format!(r#"<w:pStyle w:val="Cell"/>{keep}{tight}<w:jc w:val="{side}"/>{small}"#), &sized(runs(c, top || strong, false), &small));
            t.push_str(&cell(w[i], fill, &p));
        }
        t.push_str("</w:tr>");
    };
    // The heading stays with the first rows, a short table on one page, and the last rows with the signatures. A heading
    // inside the table stays with the row below it, and the last row with the one before it.
    let n = rows.len();
    row(head, true, true, true);
    for (i, r) in rows.iter().enumerate() {
        row(r, false, bold.contains(&i), (keep_all && i + 3 >= n) || (i + 1 < n && (short || i < 2 || i + 2 == n || r[1..].iter().all(String::is_empty))));
    }
    t.push_str("</w:tbl>");
    t + &para(if keep_all { r#"<w:keepNext/><w:spacing w:after="0"/>"# } else { r#"<w:spacing w:after="60"/>"# }, "")
}

/// Letters of a size, in half points.
fn letters(size: u32) -> String {
    format!(r#"<w:rPr><w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr>"#)
}

/// The runs of a cell in a smaller size.
fn sized(runs: String, size: &str) -> String {
    if size.is_empty() {
        return runs;
    }
    runs.replace("</w:rPr>", &size.replace("<w:rPr>", ""))
}

fn sign(left: &[String], right: &[String], scale: f32) -> String {
    let small = letters((24.0 * scale) as u32);
    let side = |l: &[String]| -> String {
        let keep = format!(r#"<w:keepNext/><w:spacing w:after="0"/><w:jc w:val="left"/>{small}"#);
        l.iter().map(|t| para(&keep, &sized(runs(t, false, false), &small))).collect::<String>()
    };
    let (l, r) = (4200, WIDTH - 4200);
    let bottom = r#"<w:vAlign w:val="bottom"/>"#;
    let row = |a: &[String], b: &[String]| format!("<w:tr><w:trPr><w:cantSplit/></w:trPr>{}{}</w:tr>", cell(l, bottom, &side(a)), cell(r, "", &side(b)));
    // Two sides of the same length stand level, row by row.
    let rows = if left.len() == right.len() { left.chunks(1).zip(right.chunks(1)).map(|(a, b)| row(a, b)).collect() } else { row(left, right) };
    format!(
        r#"{}<w:tbl><w:tblPr><w:tblW w:w="{WIDTH}" w:type="dxa"/><w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid><w:gridCol w:w="{l}"/><w:gridCol w:w="{r}"/></w:tblGrid>{rows}</w:tbl>{}"#,
        para(r#"<w:keepNext/><w:spacing w:after="0"/>"#, ""),
        para(r#"<w:spacing w:after="0"/>"#, "")
    )
}

fn indent(level: u8, hanging: bool) -> String {
    let step = 620;
    let at = step * (level as u32 + hanging as u32);
    match (at, hanging) {
        (0, _) => String::new(),
        (_, true) => format!(r#"<w:tabs><w:tab w:val="left" w:pos="{at}"/></w:tabs><w:ind w:left="{at}" w:hanging="{step}"/>"#),
        _ => format!(r#"<w:ind w:left="{at}"/>"#),
    }
}

/// The contents list names each part, leads to it and gives its page. The number comes from our own count of the pages;
/// Word replaces it when the file is printed or the list is updated.
fn contents(doc: &Doc, starts: &HashMap<usize, usize>) -> String {
    let mut out = para(r#"<w:pStyle w:val="Heading1"/><w:jc w:val="center"/>"#, &runs("Contents", true, false));
    let edge = if doc.wide { ACROSS } else { WIDTH };
    for (i, b) in doc.blocks.iter().enumerate() {
        if let Block::Heading { level: 1, text } | Block::Title { text, listed: true } = b {
            let page = starts.get(&i).map(usize::to_string).unwrap_or_default();
            out.push_str(&para(
                &format!(r#"<w:tabs><w:tab w:val="right" w:leader="dot" w:pos="{edge}"/></w:tabs><w:spacing w:after="0" w:line="252" w:lineRule="auto"/><w:ind w:right="600"/><w:jc w:val="left"/>"#),
                &format!(
                    r#"<w:hyperlink w:anchor="part{i}" w:history="1">{}<w:r><w:tab/></w:r>{}</w:hyperlink>"#,
                    runs(text, false, false),
                    // Marked to be worked out again when the file is opened.
                    field(&format!("PAGEREF part{i} \\h"), &page).replacen(r#""begin""#, r#""begin" w:dirty="true""#, 1)
                ),
            ));
        }
    }
    out
}

fn body(doc: &Doc) -> Result<String, String> {
    let mut out = String::new();
    let pages = crate::pdf::pages(doc)?;
    let small = &pages.scale;
    for (i, b) in doc.blocks.iter().enumerate() {
        let scale = small.get(&i).copied().unwrap_or(1.0);
        let mark = |inner: String| format!(r#"<w:bookmarkStart w:id="{i}" w:name="part{i}"/>{inner}<w:bookmarkEnd w:id="{i}"/>"#);
        // A signature never stands on a page of its own.
        let next = doc.blocks.get(i + 1);
        let keep = if matches!(next, Some(Block::Sign { .. })) || crate::pdf::opens(b, next) { "<w:keepNext/>" } else { "" };
        out.push_str(&match b {
            Block::Title { text, listed } => {
                let style = if *listed { r#"<w:pStyle w:val="Heading1"/><w:jc w:val="center"/>"# } else { r#"<w:pStyle w:val="Title"/>"# };
                para(style, &mark(runs(text, true, false)))
            }
            Block::Heading { level, text } => para(&format!(r#"<w:pStyle w:val="Heading{level}"/>"#), &mark(runs(text, true, false))),
            Block::Para { text, level, style } => {
                let side = match style {
                    Style::Centre | Style::Under => r#"<w:jc w:val="center"/>"#,
                    // A line that ends early must not be spread over the width.
                    _ if text.contains('\n') => r#"<w:jc w:val="left"/>"#,
                    _ => "",
                };
                para(&format!("{keep}{}{side}", indent(*level, false)), &runs(text, matches!(style, Style::Bold | Style::Centre), matches!(style, Style::Italic | Style::Under)))
            }
            Block::Item { mark, text, level, style } => {
                let strong = *style == Style::Bold;
                para(
                    &format!("{}{}{}", keep, indent(*level, true), if text.contains('\n') { r#"<w:jc w:val="left"/>"# } else { "" }),
                    &format!("{}{}", run(&format!("{mark}\t"), strong, false, false), runs(text, strong, false)),
                )
            }
            Block::Table { head, rows, widths, figures, bold } => {
                table(head, rows, widths, figures, bold, if doc.wide { ACROSS } else { WIDTH }, (small.get(&i).copied(), pages.short.contains(&i)))
            }
            Block::Sign { left, right } => sign(left, right, scale),
            // The part after it begins on a new page by itself, or is sent to one here.
            Block::Contents if matches!(doc.blocks.get(i + 1), Some(Block::Break)) => contents(doc, &pages.starts),
            Block::Contents => contents(doc, &pages.starts) + &para("", r#"<w:r><w:br w:type="page"/></w:r>"#),
            Block::Break => para("", r#"<w:r><w:br w:type="page"/></w:r>"#),
        });
    }
    Ok(out)
}

fn styles(font: &str) -> String {
    let font = format!(r#"<w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}" w:eastAsia="{font}"/>"#);
    let head = |id: &str, name: &str, size: u32, level: Option<u32>, more: &str| {
        let outline = level.map(|l| format!(r#"<w:outlineLvl w:val="{l}"/>"#)).unwrap_or_default();
        format!(
            r#"<w:style w:type="paragraph" w:styleId="{id}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/>{more}{outline}</w:pPr><w:rPr><w:b/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/></w:rPr></w:style>"#
        )
    };
    let left = r#"<w:jc w:val="left"/>"#;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr>{font}<w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="en-IN"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:widowControl/><w:spacing w:after="120" w:line="264" w:lineRule="auto"/><w:jc w:val="both"/></w:pPr></w:style>{}{}{}<w:style w:type="paragraph" w:styleId="Cell"><w:name w:val="Table text"/><w:basedOn w:val="Normal"/><w:pPr><w:spacing w:before="30" w:after="30" w:line="240" w:lineRule="auto"/><w:jc w:val="left"/></w:pPr><w:rPr><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:style></w:styles>"#,
        head("Title", "Title", 28, None, r#"<w:jc w:val="center"/>"#),
        head("Heading1", "heading 1", 28, Some(0), left),
        head("Heading2", "heading 2", 24, Some(1), left),
    )
}

/// The Word file. `draft` is printed at the top of every page until the report is signed.
pub fn docx(doc: &Doc, title: &str, company: &str, draft: Option<&str>) -> Result<Vec<u8>, String> {
    let paper = crate::look::on_paper(doc);
    let doc = paper.as_ref();
    let font = doc.look.as_ref().map(|l| l.font.as_str()).filter(|f| crate::look::FONTS.contains(f)).unwrap_or("Arial");
    let small = |t: &str, colour: &str| format!(r#"<w:r><w:rPr><w:b/><w:color w:val="{colour}"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#, esc(t));
    let centre = r#"<w:jc w:val="center"/>"#;
    let mut top = para(centre, &small(company, "404040"));
    if let Some(d) = draft {
        top.push_str(&para(centre, &small(d, "C00000")));
    }
    let foot = para(centre, &format!("{}{}{}{}", run("Page ", false, false, false), field("PAGE", "1"), run(" of ", false, false, false), field("NUMPAGES", "1")));
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let files: [(&str, String); 8] = [
        (
            "[Content_Types].xml",
            format!(
                r#"{xml}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{kind}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{kind}.styles+xml"/><Override PartName="/word/header1.xml" ContentType="{kind}.header+xml"/><Override PartName="/word/footer1.xml" ContentType="{kind}.footer+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            format!(
                r#"{xml}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
            ),
        ),
        (
            "docProps/core.xml",
            format!(
                r#"{xml}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{}</dc:title></cp:coreProperties>"#,
                esc(&format!("{title}, {company}"))
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                r#"{xml}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{rel}/header" Target="header1.xml"/><Relationship Id="rId3" Type="{rel}/footer" Target="footer1.xml"/></Relationships>"#
            ),
        ),
        ("word/styles.xml", styles(font)),
        ("word/header1.xml", format!(r#"{xml}<w:hdr xmlns:w="{W}">{top}</w:hdr>"#)),
        ("word/footer1.xml", format!(r#"{xml}<w:ftr xmlns:w="{W}">{foot}</w:ftr>"#)),
        (
            "word/document.xml",
            format!(
                r#"{xml}<w:document xmlns:w="{W}" xmlns:r="{rel}"><w:body>{}<w:sectPr><w:headerReference w:type="default" r:id="rId2"/><w:footerReference w:type="default" r:id="rId3"/>{}<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="567" w:footer="567" w:gutter="0"/></w:sectPr></w:body></w:document>"#,
                body(doc)?,
                if doc.wide { r#"<w:pgSz w:w="16838" w:h="11906" w:orient="landscape"/>"# } else { r#"<w:pgSz w:w="11906" w:h="16838"/>"# }
            ),
        ),
    ];
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in files {
        z.start_file(name, SimpleFileOptions::default()).map_err(|e| e.to_string())?;
        z.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    z.finish().map(Cursor::into_inner).map_err(|e| e.to_string())
}
