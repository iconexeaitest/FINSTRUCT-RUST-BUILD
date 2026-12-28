//! The consolidation worksheet: each entity's ledger times its rate, what stands between entities, the entries, and the
//! group. The group's columns are formulas over the other sheets, and each is compared with the engine before it goes out.
use super::*;
use finstruct_engine::group::Outcome;
use finstruct_engine::{calc, group::Part};
use rust_xlsxwriter::utility::row_col_to_cell_absolute as cell;

/// One ledger of the group as the program has it: columns are the entities with books, between entities, entries, total.
pub struct GroupRow {
    pub name: String,
    pub code: String,
    pub head: String,
    pub cells: [Vec<Paise>; 2],
}
/// A line of a posted entry.
pub struct GroupEntry {
    pub no: String,
    pub title: String,
    pub name: String,
    pub code: String,
    pub amounts: [Paise; 2],
}

const MONEY: &str = "#,##0.00;(#,##0.00);\"-\"";
const RATES: [&str; 7] = ["Closing", "Average", "Closing last year", "Average last year", "Day it joined", "", "Source"];

pub fn worksheet(company: &str, year_end: i32, parts: &[Part], o: &Outcome, rows: &[GroupRow], entries: &[GroupEntry]) -> Result<Export, String> {
    let fail = |e: XlsxError| format!("The worksheet could not be written: {e}");
    let mut want = Vec::new();
    let raw = write(company, year_end, parts, o, rows, entries, &Results::new(), &mut want).map_err(fail)?;
    let calc = formualizer::workbook::recalculate_xlsx_bytes(&raw, Default::default()).map_err(|e| format!("The worksheet could not be recalculated: {e:?}"))?;
    let mut book: calamine::Xlsx<_> =
        calamine::open_workbook_from_rs(std::io::Cursor::new(calc.bytes)).map_err(|e| format!("The recalculated worksheet could not be read: {e}"))?;
    let mut results = Results::new();
    let mut differences = Vec::new();
    for (sheet, row, col, v) in &want {
        let got = book.worksheet_range(sheet).ok().and_then(|r| {
            r.get_value((*row, u32::from(*col))).and_then(|d| {
                if let Data::Float(f) = d {
                    Some(*f)
                } else if let Data::Int(i) = d {
                    Some(*i as f64)
                } else {
                    None
                }
            })
        });
        match got {
            Some(g) if (g * 100.0 - *v as f64).abs() < 0.51 => {
                results.insert((sheet.clone(), *row, *col), g.to_string());
            }
            _ => differences.push(format!("{sheet} row {}: Excel gives {got:?}, the engine {}", row + 1, *v as f64 / 100.0)),
        }
    }
    let bytes = write(company, year_end, parts, o, rows, entries, &results, &mut Vec::new()).map_err(fail)?;
    Ok(Export { bytes, compared: want.len(), differences })
}

type Want = Vec<(String, u32, u16, Paise)>;

fn sheet<'a>(wb: &'a mut Workbook, name: &str, title: &str, company: &str, head: &[String], widths: &[f64]) -> Result<&'a mut Worksheet, XlsxError> {
    let ws = wb.add_worksheet();
    ws.set_name(name)?;
    ws.write_with_format(0, 0, company, &base().set_bold().set_font_size(14))?;
    ws.write_with_format(1, 0, title, &base())?;
    let h = base().set_bold().set_text_wrap().set_border_bottom(FormatBorder::Medium);
    for (c, t) in head.iter().enumerate() {
        ws.write_with_format(3, c as u16, t, &h)?;
        ws.set_column_width(c as u16, widths.get(c).or(widths.last()).copied().unwrap_or(18.0))?;
    }
    ws.set_freeze_panes(4, 1)?;
    ws.set_repeat_rows(3, 3)?;
    ws.set_landscape().set_paper_size(9).set_print_fit_to_pages(1, 0);
    ws.set_footer("&L&\"Arial,Regular\"&10&A&R&\"Arial,Regular\"&10Page &P of &N");
    Ok(ws)
}

#[allow(clippy::too_many_arguments)]
fn write(company: &str, year_end: i32, parts: &[Part], o: &Outcome, rows: &[GroupRow], entries: &[GroupEntry], done: &Results, want: &mut Want) -> Result<Vec<u8>, XlsxError> {
    let mut wb = crate::new_book();
    let (plain, money, strong) = (base(), base().set_num_format(MONEY), base().set_bold().set_num_format(MONEY).set_border_top(FormatBorder::Thin));
    let given = base().set_num_format(MONEY).set_font_color("#1F4E9E");
    let s = |l: &[&str]| l.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    let line = |name: &str, code: &str| rows.iter().position(|r| r.name == name && (r.code == code || code.is_empty()));
    let own: Vec<usize> = (0..parts.len()).filter(|i| !parts[*i].rows.is_empty()).collect();
    // A formula with the result that the recalculation gave.
    let mut formula = |ws: &mut Worksheet, name: &str, r: u32, c: u16, f: String, v: Paise, look: &Format| -> Result<(), XlsxError> {
        let kept = done.get(&(name.to_string(), r, c)).cloned().unwrap_or_default();
        ws.write_formula_with_format(r, c, Formula::new(f).set_result(kept), look)?;
        want.push((name.into(), r, c, v));
        Ok(())
    };

    let fy = [format!("31-03-{year_end}"), format!("31-03-{}", year_end - 1)];
    let mut head = s(&["Entity", "Currency"]);
    head.extend(RATES.iter().filter(|t| !t.is_empty()).map(|t| t.to_string()));
    let ws = sheet(&mut wb, "Rates", "Rupees for one unit of the currency. Typed figures are blue", company, &head, &[34.0, 12.0, 14.0, 14.0, 14.0, 14.0, 14.0, 50.0])?;
    let rate = base().set_num_format("0.0000##").set_font_color("#1F4E9E");
    for (i, p) in parts.iter().enumerate() {
        let r = 4 + i as u32;
        ws.write_with_format(r, 0, &p.name, &plain)?;
        ws.write_with_format(r, 1, if p.currency.is_empty() { "INR" } else { &p.currency }, &plain)?;
        let x = &p.rates;
        for (c, t) in [&x.close, &x.average, &x.close_last, &x.average_last, &x.date].into_iter().enumerate() {
            if let Ok(n) = calc::number(t) {
                ws.write_with_format(r, 2 + c as u16, n as f64 / calc::ONE as f64, &rate)?;
            }
        }
        ws.write_with_format(r, 7, &x.source, &plain)?;
    }

    let head = [
        s(&["Ledger of the entity", "Entity", "Column", "Line", "Rate"]),
        fy.iter().map(|d| format!("{d}, own currency")).collect(),
        fy.iter().map(|d| format!("{d}, ₹")).collect(),
    ]
    .concat();
    let ws = sheet(
        &mut wb,
        "Entities",
        "Each ledger of each entity, its rate, and the line of the group it goes to. Debits are positive",
        company,
        &head,
        &[44.0, 34.0, 10.0, 8.0, 12.0, 20.0],
    )?;
    let mut last = 4;
    for c in &o.cells {
        let Some(at) = own.iter().position(|i| *i == c.part) else { continue };
        let to = line(&c.into, &c.code);
        if to.is_none() && c.inr == [0, 0] {
            continue;
        }
        let r = last;
        last += 1;
        ws.write_with_format(r, 0, &c.name, &plain)?;
        ws.write_with_format(r, 1, &parts[c.part].name, &plain)?;
        ws.write_with_format(r, 2, at as f64 + 1.0, &plain)?;
        ws.write_with_format(r, 3, to.map_or(0.0, |x| x as f64 + 1.0), &plain)?;
        ws.write_with_format(r, 4, c.rate[0], &plain)?;
        let x = &parts[c.part].rates;
        for y in 0..2 {
            let (own_at, inr_at) = (5 + y as u16, 7 + y as u16);
            ws.write_with_format(r, own_at, c.own[y] as f64 / 100.0, &money)?;
            let (text, col) = match c.rate[y] {
                "close" => ([&x.close, &x.close_last][y], [2, 4][y]),
                "average" => ([&x.average, &x.average_last][y], [3, 5][y]),
                "date" => (&x.date, 6),
                _ => (&x.source, 0),
            };
            let by = if col == 0 { None } else { calc::number(text).ok().map(|n| n as f64 / calc::ONE as f64) };
            match by {
                Some(by) if ((c.own[y] as f64 * by).round() - c.inr[y] as f64).abs() < 0.5 => {
                    formula(ws, "Entities", r, inr_at, format!("=ROUND({}*Rates!{},2)", cell(r, own_at), cell(4 + c.part as u32, col)), c.inr[y], &money)?;
                }
                None if c.own[y] == c.inr[y] => formula(ws, "Entities", r, inr_at, format!("={}", cell(r, own_at)), c.inr[y], &money)?,
                // Reserves gathered over several years at several rates, and the exchange difference itself.
                _ => {
                    ws.write_with_format(r, inr_at, c.inr[y] as f64 / 100.0, &given)?;
                }
            }
        }
    }
    let cells_end = last.max(5) - 1;

    let head = [s(&["Ledger of the group", "Line"]), fy.to_vec()].concat();
    let ws = sheet(&mut wb, "Eliminations", "What two entities owe or bill each other, taken out. Debits are positive", company, &head, &[60.0, 8.0, 20.0, 20.0])?;
    let mut last = 4;
    for x in o.sums.iter().filter(|x| x.off != [0, 0]) {
        ws.write_with_format(last, 0, &x.name, &plain)?;
        ws.write_with_format(last, 1, line(&x.name, &x.code).map_or(0.0, |x| x as f64 + 1.0), &plain)?;
        for y in 0..2 {
            ws.write_with_format(last, 2 + y as u16, x.off[y] as f64 / 100.0, &given)?;
        }
        last += 1;
    }
    let off_end = last.max(5) - 1;

    let head = [s(&["Ledger", "Line", "Entry", "What it does"]), fy.to_vec()].concat();
    let ws = sheet(&mut wb, "Entries", "The posted entries of the consolidation. Debits are positive", company, &head, &[50.0, 8.0, 10.0, 70.0, 20.0, 20.0])?;
    let mut last = 4;
    for e in entries {
        ws.write_with_format(last, 0, &e.name, &plain)?;
        ws.write_with_format(last, 1, line(&e.name, &e.code).map_or(0.0, |x| x as f64 + 1.0), &plain)?;
        ws.write_with_format(last, 2, &e.no, &plain)?;
        ws.write_with_format(last, 3, &e.title, &base().set_text_wrap())?;
        for y in 0..2 {
            ws.write_with_format(last, 4 + y as u16, e.amounts[y] as f64 / 100.0, &given)?;
        }
        last += 1;
    }
    let entries_end = last.max(5) - 1;

    for y in 0..2 {
        let name = ["Consolidation", "Consolidation last year"][y];
        let mut head = s(&["Ledger of the group", "Line", "Head"]);
        head.extend(own.iter().map(|i| parts[*i].name.clone()));
        head.extend(s(&["Between entities", "Entries", "Group"]));
        let ws = sheet(&mut wb, name, &format!("Consolidation on {}, in rupees. Debits are positive, credits in brackets", fy[y]), company, &head, &[44.0, 8.0, 50.0, 20.0])?;
        let n = own.len() as u16;
        let from = |sheet: &str, r: [u32; 2], c: u16| format!("{sheet}!{}:{}", cell(r[0], c), cell(r[1], c));
        for (i, row) in rows.iter().enumerate() {
            let r = 4 + i as u32;
            ws.write_with_format(r, 0, &row.name, &plain)?;
            ws.write_with_format(r, 1, i as f64 + 1.0, &plain)?;
            ws.write_with_format(r, 2, &row.head, &plain)?;
            let key = cell(r, 1);
            for c in 0..n {
                let area = [4, cells_end];
                let f = format!("=SUMIFS({},{},{key},{},{})", from("Entities", area, 7 + y as u16), from("Entities", area, 3), from("Entities", area, 2), c + 1);
                formula(ws, name, r, 3 + c, f, row.cells[y][c as usize], &money)?;
            }
            for (c, sheet, end, at) in [(n, "Eliminations", off_end, 2), (n + 1, "Entries", entries_end, 4)] {
                let f = format!("=SUMIFS({},{},{key})", from(sheet, [4, end], at + y as u16), from(sheet, [4, end], 1));
                formula(ws, name, r, 3 + c, f, row.cells[y][c as usize], &money)?;
            }
            formula(ws, name, r, 5 + n, format!("=SUM({}:{})", cell(r, 3), cell(r, 4 + n)), row.cells[y][n as usize + 2], &base().set_bold().set_num_format(MONEY))?;
        }
        let r = 4 + rows.len() as u32;
        ws.write_with_format(r, 0, "Sum, which must be nil", &strong)?;
        for c in 0..n + 3 {
            formula(ws, name, r, 3 + c, format!("=SUM({}:{})", cell(4, 3 + c), cell(r - 1, 3 + c)), rows.iter().map(|x| x.cells[y][c as usize]).sum(), &strong)?;
        }
    }
    wb.save_to_buffer()
}
