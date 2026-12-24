//! Reads the words of a Word file: headings, paragraphs and list items in their order. Pictures, comments and deleted
//! text are left out, and a table is only named. Nothing in the file is ever run or opened.
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::reader::NsReader;
use std::collections::BTreeSet;
use std::io::{Cursor, Read};

const FILE: usize = 10 * 1024 * 1024;
/// What the parts that are read may hold after unpacking. A small file can unpack to very much.
const UNPACKED: u64 = 20 * 1024 * 1024;
const MOST: usize = 5000;
const DEEP: usize = 200;
const WORD: [&str; 2] = ["http://schemas.openxmlformats.org/wordprocessingml/2006/main", "http://purl.oclc.org/ooxml/wordprocessingml/main"];
const COMPAT: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// Set as a heading or title in Word, or bold throughout and short.
    pub head: bool,
    pub text: String,
}

#[derive(Default, Debug)]
pub struct Words {
    pub pieces: Vec<Piece>,
    /// Tables, by their first words. The program prints its own.
    pub tables: Vec<String>,
}

#[derive(Default)]
struct Para {
    text: String,
    style: String,
    outline: bool,
    /// Text outside bold runs, and text that is no link within the file.
    plain: bool,
    own: bool,
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.local_name().as_ref() == name).map(|a| a.value.to_string())
}

fn part(z: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str, left: &mut u64) -> Result<Option<String>, String> {
    let Ok(f) = z.by_name(name) else { return Ok(None) };
    let mut bytes = Vec::new();
    f.take(*left + 1).read_to_end(&mut bytes).map_err(|_| "The Word file is damaged. Save it again in Word")?;
    if bytes.len() as u64 > *left {
        return Err("The Word file is too large after unpacking. Take the pictures out and save it again".into());
    }
    *left -= bytes.len() as u64;
    String::from_utf8(bytes).map(Some).map_err(|_| "The Word file is written in a way the program cannot read. Save it again in Word".into())
}

/// The styles that are headings, by their name or their place in the outline.
fn headings(xml: &str) -> Result<BTreeSet<String>, String> {
    let (mut out, mut id) = (BTreeSet::new(), String::new());
    let mut r = NsReader::from_str(xml);
    loop {
        match r.read_event().map_err(broken)? {
            Event::DocType(_) => return Err(broken("")),
            Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                "style" => id = attr(&e, "styleId").unwrap_or_default(),
                "name" => {
                    let n = attr(&e, "val").unwrap_or_default().to_lowercase();
                    if n.starts_with("heading") || n == "title" || n == "subtitle" {
                        out.insert(id.clone());
                    }
                }
                "outlineLvl" if attr(&e, "val").is_some_and(|v| v != "9") => {
                    out.insert(id.clone());
                }
                _ => {}
            },
            Event::Eof => return Ok(out),
            _ => {}
        }
    }
}

fn broken(_: impl ToString) -> String {
    "The Word file is damaged. Save it again in Word".into()
}

pub fn read(name: &str, bytes: &[u8]) -> Result<Words, String> {
    if !name.to_lowercase().ends_with(".docx") {
        return Err("Choose a Word file that ends in .docx. Save an older file as .docx in Word first".into());
    }
    if bytes.len() > FILE {
        return Err("The Word file is larger than 10 MB. Take the pictures out and save it again".into());
    }
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "This is not a Word file, or it has a password. Take the password off in Word first")?;
    let mut left = UNPACKED;
    let styles = part(&mut z, "word/styles.xml", &mut left)?.map_or(Ok(BTreeSet::new()), |x| headings(&x))?;
    let body = part(&mut z, "word/document.xml", &mut left)?.ok_or("This is not a Word file")?;
    let mut out = Words::default();
    let mut r = NsReader::from_str(&body);
    // Every open element, by a letter for what matters. Paragraphs can stand inside one another in a text box.
    let (mut open, mut paras): (Vec<&'static str>, Vec<Para>) = (Vec::new(), Vec::new());
    let (mut skip, mut table, mut words) = (0_usize, 0_usize, String::new());
    let (mut bold, mut hidden, mut link) = (false, false, false);
    loop {
        let ev = r.read_event().map_err(broken)?;
        let empty = matches!(ev, Event::Empty(_));
        match ev {
            // Entities of its own are how a small file grows without end.
            Event::DocType(_) => return Err(broken("")),
            Event::Start(e) | Event::Empty(e) => {
                let (ns, local) = r.resolver().resolve_element(e.name());
                let ns = match ns {
                    ResolveResult::Bound(Namespace(n)) => n,
                    _ => "",
                };
                let word = WORD.contains(&ns);
                let run = open.last() == Some(&"r");
                let kind: &'static str = match local.as_ref() {
                    "p" if word => "p",
                    "r" if word => "r",
                    "t" if word && run => "t",
                    "tbl" if word => "tbl",
                    "rPr" if word && run => "rPr",
                    "pPr" if word => "pPr",
                    "hyperlink" if word && attr(&e, "anchor").is_some() => "link",
                    "del" | "moveFrom" if word && !open.contains(&"rPr") && !open.contains(&"pPr") => "skip",
                    "Fallback" if ns == COMPAT => "skip",
                    _ => "",
                };
                let on = |e: &BytesStart| attr(e, "val").is_none_or(|v| !["0", "false", "off", "none"].contains(&v.as_str()));
                if word && skip == 0 {
                    match local.as_ref() {
                        "pStyle" => paras.last_mut().into_iter().for_each(|p| p.style = attr(&e, "val").unwrap_or_default()),
                        "outlineLvl" => paras.last_mut().into_iter().for_each(|p| p.outline = attr(&e, "val").is_some_and(|v| v != "9")),
                        "b" if open.last() == Some(&"rPr") => bold = on(&e),
                        "vanish" if open.last() == Some(&"rPr") => hidden = on(&e),
                        "tab" if run => push(&mut paras, table, &mut words, "\t"),
                        "br" | "cr" if run && attr(&e, "type").is_none_or(|t| t == "textWrapping") => push(&mut paras, table, &mut words, "\n"),
                        "noBreakHyphen" if run => push(&mut paras, table, &mut words, "-"),
                        _ => {}
                    }
                }
                if !empty {
                    match kind {
                        "p" => paras.push(Para::default()),
                        "r" => (bold, hidden) = (false, false),
                        "link" => link = true,
                        "skip" => skip += 1,
                        "tbl" => {
                            if table == 0 {
                                words.clear();
                            }
                            table += 1;
                        }
                        _ => {}
                    }
                    open.push(kind);
                    if open.len() > DEEP {
                        return Err(broken(""));
                    }
                }
            }
            Event::End(_) => match open.pop().unwrap_or("") {
                "skip" => skip -= 1,
                "link" => link = false,
                "tbl" => {
                    table -= 1;
                    let first: String = words.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
                    if table == 0 && !first.is_empty() {
                        out.tables.push(first);
                    }
                }
                "p" => {
                    let p = paras.pop().unwrap_or_default();
                    if table > 0 {
                        words.push(' ');
                        continue;
                    }
                    let text = tidy(&p.text);
                    // A line made only of links into the file is a line of its list of contents.
                    if text.is_empty() || !p.own || p.style.to_lowercase().starts_with("toc") {
                        continue;
                    }
                    let set = styles.contains(&p.style) || p.outline;
                    out.pieces.push(Piece { head: (set && text.chars().count() < 200) || (!p.plain && text.chars().count() < 120), text });
                    if out.pieces.len() > MOST {
                        return Err("The Word file has more than 5,000 paragraphs. Bring in only the report".into());
                    }
                }
                _ => {}
            },
            Event::Text(t) if skip == 0 && open.last() == Some(&"t") && !hidden => take(&mut paras, table, &mut words, &t.xml10_content(), bold, link),
            Event::CData(t) if skip == 0 && open.last() == Some(&"t") && !hidden => take(&mut paras, table, &mut words, &t.xml10_content(), bold, link),
            Event::GeneralRef(e) if skip == 0 && open.last() == Some(&"t") && !hidden => {
                let c = match e.resolve_char_ref().map_err(broken)? {
                    Some(c) => c.to_string(),
                    None => match e.xml10_content().as_ref() {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        _ => return Err(broken("")),
                    }
                    .into(),
                };
                take(&mut paras, table, &mut words, &c, bold, link);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !open.is_empty() {
        return Err(broken(""));
    }
    if out.pieces.is_empty() {
        return Err("The Word file holds no text. A scan or a picture cannot be read".into());
    }
    Ok(out)
}

fn push(paras: &mut [Para], table: usize, words: &mut String, t: &str) {
    if table > 0 {
        words.push(' ');
    } else if let Some(p) = paras.last_mut() {
        p.text.push_str(t);
    }
}

fn take(paras: &mut [Para], table: usize, words: &mut String, t: &str, bold: bool, link: bool) {
    if table > 0 {
        words.push_str(t);
    } else if let Some(p) = paras.last_mut() {
        p.text.push_str(t);
        let says = !t.trim().is_empty();
        p.plain |= says && !bold;
        p.own |= says && !link;
    }
}

/// One space between words, and none of the invisible letters that Word leaves behind. Line breaks and tabs stay.
pub fn tidy(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for c in t.chars() {
        let c = match c {
            '\n' | '\t' => c,
            c if c.is_whitespace() => ' ',
            '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{ad}' | '\u{e000}'..='\u{f8ff}' => continue,
            c if c.is_control() => continue,
            c => c,
        };
        if c == ' ' && out.ends_with([' ', '\n', '\t']) {
            continue;
        }
        if c != ' ' && matches!(c, '\n' | '\t') {
            while out.ends_with(' ') {
                out.pop();
            }
        }
        out.push(c);
    }
    out.trim().to_string()
}
