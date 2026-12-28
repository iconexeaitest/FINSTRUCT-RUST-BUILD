//! A plain workbook for lists: headings, words and amounts as numbers. The linked statements have their own writer.
use super::*;

pub struct List {
    pub name: String,
    pub title: String,
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Columns that hold amounts, and rows that are printed strong.
    pub figures: Vec<usize>,
    pub bold: Vec<usize>,
    /// Share of the width for each column.
    pub widths: Vec<u32>,
}

/// An amount as the screens print it, back as a number. Words, and a part to be filled, stay words.
fn number(t: &str) -> Option<f64> {
    let t = t.trim();
    if t == "–" {
        return Some(0.0);
    }
    finstruct_engine::money::parse_amount(t).ok().filter(|_| t.chars().any(|c| c.is_ascii_digit())).map(|v| v as f64 / 100.0)
}

pub fn lists(company: &str, lists: &[List]) -> Result<Vec<u8>, String> {
    let write = || -> Result<Vec<u8>, XlsxError> {
        let mut wb = crate::new_book();
        let mut used: Vec<String> = Vec::new();
        for l in lists {
            let mut name: String = l.name.chars().map(|c| if "[]:*?/\\'".contains(c) { ' ' } else { c }).take(27).collect::<String>().trim().to_string();
            if used.contains(&name.to_lowercase()) {
                name = format!("{name} {}", used.len() + 1);
            }
            used.push(name.to_lowercase());
            let ws = wb.add_worksheet();
            ws.set_name(&name)?;
            ws.write_with_format(0, 0, company, &base().set_bold().set_font_size(14))?;
            ws.write_with_format(1, 0, &l.title, &base())?;
            let head = base().set_bold().set_text_wrap().set_border_bottom(FormatBorder::Medium);
            let whole = l.widths.iter().sum::<u32>().max(1);
            for (c, h) in l.head.iter().enumerate() {
                let f = if l.figures.contains(&c) { head.clone().set_align(FormatAlign::Right) } else { head.clone() };
                ws.write_with_format(3, c as u16, h, &f)?;
                let share = l.widths.get(c).copied().unwrap_or(1) * 150 / whole;
                ws.set_column_width(c as u16, if l.figures.contains(&c) { 18 } else { share.clamp(10, 70) })?;
            }
            for (r, row) in l.rows.iter().enumerate() {
                let strong = l.bold.contains(&r);
                for (c, t) in row.iter().enumerate() {
                    let at = (4 + r as u32, c as u16);
                    let f = if strong { base().set_bold() } else { base() };
                    match number(t).filter(|_| l.figures.contains(&c) && !t.ends_with('%')) {
                        Some(v) => ws.write_with_format(at.0, at.1, v, &f.set_num_format("#,##0.00;(#,##0.00);\"-\""))?,
                        None if t.is_empty() => continue,
                        None => ws.write_string_with_format(at.0, at.1, t.replace("**", ""), &f.set_text_wrap())?,
                    };
                }
            }
            ws.set_freeze_panes(4, 1)?;
            ws.set_repeat_rows(3, 3)?;
            ws.set_landscape().set_paper_size(9).set_print_fit_to_pages(1, 0);
            ws.set_print_area(0, 0, 4 + l.rows.len() as u32, l.head.len().max(1) as u16 - 1)?;
            ws.set_footer("&L&\"Arial,Regular\"&10&A&R&\"Arial,Regular\"&10Page &P of &N");
        }
        wb.save_to_buffer()
    };
    write().map_err(|e| format!("The workbook could not be written: {e}"))
}
