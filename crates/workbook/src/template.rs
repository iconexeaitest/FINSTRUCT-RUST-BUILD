//! The working trial balance as a sheet with formulas: in the exported workbook, and as the file a client fills in.
use super::*;
use finstruct_engine::master::Format as Kind;
use rust_xlsxwriter::{DataValidation, DataValidationErrorStyle};

/// The list behind the mapping, on its own sheet: full name, columns A to E, the head's code and the usual class.
pub(crate) fn master_sheet(kind: Kind, group: bool) -> Result<Worksheet, XlsxError> {
    let master = Master::of(kind);
    let mut ws = Worksheet::new();
    ws.set_name("SchIII_Master")?;
    let bold = base().set_bold().set_border_bottom(FormatBorder::Medium).set_text_wrap();
    for (c, (h, w)) in [
        ("Sub-Heading (MAPPING)", 64.0),
        ("REF CODE", 12.0),
        ("BS / PL", 9.0),
        ("Sch III GROUP", 24.0),
        ("SUB-GROUP", 32.0),
        ("HEADING", 42.0),
        ("Code", 12.0),
        ("Usual class", 16.0),
    ]
    .iter()
    .enumerate()
    {
        ws.write_with_format(0, c as u16, *h, &bold)?;
        ws.set_column_width(c as u16, *w)?;
    }
    for (i, m) in master.lines.iter().filter(|m| listed(m, group)).enumerate() {
        let [r, st, group, sub_group, heading, full, usual] = wtb::head_cells(master, m);
        for (c, t) in [full, r, st, group, sub_group, heading, m.code.clone(), usual].iter().enumerate() {
            ws.write_string_with_format(1 + i as u32, c as u16, t, &base().set_text_wrap().set_align(FormatAlign::Top))?;
        }
    }
    ws.set_freeze_panes(1, 0)?;
    ws.set_repeat_rows(0, 0)?.set_landscape().set_paper_size(9).set_print_fit_to_pages(1, 0).set_print_area(0, 0, count(kind, group) as u32, 7)?;
    ws.set_footer("&L&\"Arial,Regular\"&10&A&R&\"Arial,Regular\"&10Page &P of &N");
    Ok(ws)
}

/// A long name takes a second line; it is never cut.
fn wrapped(f: Format) -> Format {
    f.set_text_wrap().set_align(FormatAlign::Top)
}

/// A group has heads that no single company may use, such as goodwill on consolidation. Only its files list them.
fn listed(m: &finstruct_engine::master::MasterLine, group: bool) -> bool {
    m.mappable() || group && m.group_only
}
fn of_group(kind: Kind, codes: impl Iterator<Item = impl AsRef<str>>) -> bool {
    codes.into_iter().any(|c| Master::of(kind).get(c.as_ref()).is_some_and(|m| m.group_only))
}
fn count(kind: Kind, group: bool) -> usize {
    Master::of(kind).lines.iter().filter(|m| listed(m, group)).count()
}

/// Columns A to E and the hidden code follow from the mapping in F.
pub(crate) fn lookups(kind: Kind, group: bool, row: u32) -> Vec<(u16, String)> {
    let last = count(kind, group) + 1;
    let r = row + 1;
    [(0, "B"), (1, "C"), (2, "D"), (3, "E"), (4, "F"), (16, "G")]
        .iter()
        .map(|(c, from)| (*c, format!("=IF($F{r}=\"\",\"\",INDEX(SchIII_Master!${from}$2:${from}${last},MATCH($F{r},SchIII_Master!$A$2:$A${last},0)))")))
        .collect()
}

pub(crate) fn dropdowns(ws: &mut Worksheet, kind: Kind, group: bool, from: u32, to: u32) -> Result<(), XlsxError> {
    let list = DataValidation::new()
        .allow_list_formula(format!("=SchIII_Master!$A$2:$A${}", count(kind, group) + 1).as_str().into())
        .set_error_style(DataValidationErrorStyle::Stop)
        .set_error_message("Choose a sub-heading from the list")?;
    ws.add_data_validation(from, 5, to, 5, &list)?;
    let classes = DataValidation::new().allow_list_strings(&wtb::CLASSES)?.set_error_message("Choose a class from the list")?;
    ws.add_data_validation(from, 15, to, 15, &classes)?;
    Ok(())
}

/// Heads and widths of the sixteen columns.
pub(crate) fn heads(ws: &mut Worksheet, row: u32, left: &Format, right: &Format) -> Result<(), XlsxError> {
    // The widths of the office's own Mapped_TB, wider where eleven crore with paise would not fit.
    let widths = [11, 7, 23, 19, 26, 40, 37, 19, 19, 19, 19, 17, 17, 20, 19, 15];
    for (c, h) in wtb::COLUMNS.iter().enumerate() {
        ws.write_with_format(row, c as u16, *h, if (7..15).contains(&c) { right } else { left })?;
        ws.set_column_width(c as u16, widths[c])?;
    }
    ws.set_row_height(row, 34)?;
    Ok(())
}

/// The empty template of a format, or one filled with the ledgers of a year.
pub fn template(kind: Kind, title: &str, year_end: i32, rows: &[WtbRow]) -> Result<Vec<u8>, String> {
    build(kind, title, year_end, rows).map_err(|e| format!("The template could not be written: {e}"))
}

fn build(kind: Kind, title: &str, year_end: i32, rows: &[WtbRow]) -> Result<Vec<u8>, XlsxError> {
    // Laid out as the office's own Mapped_TB: headings in row 1, ledgers from row 2. The totals are on the sheet Checks.
    const TOP: u32 = 1;
    let group = of_group(kind, rows.iter().map(|r| &r.code));
    let mut wb = crate::new_book();
    let mut ws = Worksheet::new();
    ws.set_name("Mapped_TB")?;
    let head = base().set_bold().set_text_wrap().set_background_color("1A237E").set_font_color("FFFFFF").set_align(FormatAlign::VerticalCenter);
    heads(&mut ws, TOP - 1, &head, &head.clone().set_align(FormatAlign::Right))?;
    let num = base().set_num_format("#,##0.00;(#,##0.00);\"-\"");
    let input = num.clone().set_background_color("FFFAE8");
    // A figure that is there is grouped the Indian way. What is typed later follows the settings of the computer.
    let grouped = |v: Paise| base().set_num_format(amount(v, Unit::Rupee, &Look::default())).set_align(FormatAlign::Top);
    let words = base().set_background_color("FFFAE8").set_align(FormatAlign::Top);
    let last = TOP + (rows.len() + 100).max(500) as u32 - 1;
    let master = Master::of(kind);
    for r in TOP..=last {
        let row = rows.get((r - TOP) as usize);
        let cells = row.and_then(|w| master.get(&w.code)).map(|m| wtb::head_cells(master, m));
        for (c, f) in lookups(kind, group, r).into_iter().filter(|x| x.0 < 6) {
            let shown = cells.as_ref().map_or("", |x| x[c as usize].as_str());
            ws.write_formula_with_format(r, c, Formula::new(f).set_result(shown), &if row.is_some() { wrapped(base()) } else { base() })?;
        }
        let x = r + 1;
        let fin = row.map_or(0, |w| w.fin);
        ws.write_formula_with_format(
            r,
            13,
            Formula::new(format!("=ROUND(N(K{x})+N(L{x})-N(M{x}),2)")).set_result((fin as f64 / 100.0).to_string()),
            &if row.is_some() { grouped(fin) } else { num.clone() },
        )?;
        let Some(w) = row else {
            for c in [5, 6, 15] {
                ws.write_blank(r, c, &words)?;
            }
            for c in [7, 8, 9, 10, 11, 12, 14] {
                ws.write_blank(r, c, &input)?;
            }
            continue;
        };
        ws.write_string_with_format(r, 5, &w.sub, &wrapped(words.clone()))?;
        ws.write_string_with_format(r, 6, &w.name, &wrapped(words.clone()))?;
        for (c, v) in [(7, w.open), (8, w.dr), (9, w.cr), (10, Some(w.book)), (11, Some(w.file_adj[0] + w.our_adj[0])), (12, Some(w.file_adj[1] + w.our_adj[1])), (14, Some(w.py))]
        {
            match v {
                Some(v) => ws.write_with_format(r, c, v as f64 / 100.0, &grouped(v).set_background_color("FFFAE8"))?,
                None => ws.write_blank(r, c, &input)?,
            };
        }
        ws.write_string_with_format(r, 15, &w.flow, &words.clone().set_align(FormatAlign::Left).set_indent(1))?;
    }
    dropdowns(&mut ws, kind, group, TOP, last)?;
    // A balance without a mapping stands out, as in the office's own tool.
    let red = rust_xlsxwriter::ConditionalFormatFormula::new()
        .set_rule(format!("=AND($F{0}=\"\",N($K{0})<>0)", TOP + 1).as_str())
        .set_format(Format::new().set_background_color("F8D7DA"));
    ws.add_conditional_format(TOP, 5, last, 6, &red)?;
    ws.set_freeze_panes(TOP, 6)?;
    ws.set_repeat_rows(0, 0)?;
    // An empty template prints one page to look at, a filled one its ledgers.
    let used = if rows.is_empty() { 40 } else { rows.len() as u32 };
    ws.set_landscape().set_paper_size(8).set_print_fit_to_pages(1, 0).set_print_area(0, 0, TOP + used - 1, 15)?;
    wb.push_worksheet(ws);
    wb.push_worksheet(checks(title, year_end, rows, TOP + 1, last + 1)?);
    wb.push_worksheet(master_sheet(kind, group)?);
    wb.save_to_buffer()
}

/// The controls of the trial balance, worked out as it is filled in.
fn checks(title: &str, year_end: i32, rows: &[WtbRow], from: u32, to: u32) -> Result<Worksheet, XlsxError> {
    let mut ws = Worksheet::new();
    ws.set_name("Checks")?;
    let (bold, num) = (base().set_bold(), base().set_num_format("#,##0.00;(#,##0.00);\"-\""));
    ws.write_with_format(0, 0, title, &base().set_font_size(14).set_bold())?;
    ws.write_with_format(1, 0, format!("Trial balance for the year ended 31 March {year_end}, in rupees. Debit positive, credit negative"), &base())?;
    for (c, h) in ["Control", "Amount", "Must be"].iter().enumerate() {
        ws.write_with_format(3, c as u16, *h, &bold.clone().set_border_bottom(FormatBorder::Medium))?;
    }
    let t = wtb::totals(rows);
    let sum = |c: &str| format!("SUM(Mapped_TB!{c}{from}:{c}{to})");
    let away = rows.iter().filter(|r| !wtb::leads(r)).count() as i64 * 100;
    let col = |c: &str| format!("Mapped_TB!{c}{from}:{c}{to}");
    let unmapped = rows.iter().filter(|r| r.code.is_empty() && r.book != 0).count() as i64 * 100;
    let list = [
        ("Opening Balance, total", format!("=ROUND({},2)", sum("H")), t[0], "Nil"),
        ("Debit Transactions less Credit Transactions", format!("=ROUND({}-{},2)", sum("I"), sum("J")), t[1] - t[2], "Nil"),
        ("Closing Bal (Book), total", format!("=ROUND({},2)", sum("K")), t[3], "Nil"),
        ("Adj Debit less Adj Credit", format!("=ROUND({}-{},2)", sum("L"), sum("M")), t[4] - t[5], "Nil"),
        ("FINAL CLOSING (CY), total", format!("=ROUND({},2)", sum("N")), t[6], "Nil"),
        ("Prev Year Figure, total", format!("=ROUND({},2)", sum("O")), t[7], "Nil"),
        (
            "Ledgers where opening + debit \u{2212} credit is not the closing in the books",
            format!("=SUMPRODUCT((({h}<>\"\")+({i}<>\"\")+({j}<>\"\")>0)*(ABS({h}+{i}-{j}-{k})>0.004))", h = col("H"), i = col("I"), j = col("J"), k = col("K")),
            away,
            "Nil",
        ),
        ("Ledgers with a balance and no mapping", format!("=SUMPRODUCT(({}=\"\")*({}<>0))", col("F"), col("K")), unmapped, "Nil"),
    ];
    for (i, (what, f, v, must)) in list.iter().enumerate() {
        let r = 4 + i as u32;
        ws.write_with_format(r, 0, *what, &base())?;
        ws.write_formula_with_format(r, 1, Formula::new(f).set_result((*v as f64 / 100.0).to_string()), &if i < 6 { num.clone() } else { base().set_num_format("0;-0;\"-\"") })?;
        ws.write_with_format(r, 2, *must, &base())?;
    }
    if let Some(t) = wtb::lacks_text(rows) {
        ws.write_with_format(13, 0, format!("{t}. Fill them in on Mapped_TB, columns H, I and J, and bring the file back on C2"), &base())?;
    }
    ws.set_column_width(0, 70)?;
    ws.set_column_width(1, 20)?;
    ws.set_column_width(2, 10)?;
    ws.set_paper_size(9).set_print_fit_to_pages(1, 0).set_print_area(0, 0, 13, 2)?;
    Ok(ws)
}

/// Fills in the results of formulas that a workbook was saved without. Other files come back as they are.
pub fn values(bytes: Vec<u8>) -> Vec<u8> {
    let empty = || -> Option<bool> {
        let mut book: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(&bytes)).ok()?;
        let mut missing = false;
        for name in book.sheet_names().to_vec() {
            let (Ok(f), Ok(v)) = (book.worksheet_formula(&name), book.worksheet_range(&name)) else { continue };
            let (r0, c0) = f.start().unwrap_or((0, 0));
            missing |= f.used_cells().any(|(r, c, t)| !t.is_empty() && matches!(v.get_value((r as u32 + r0, c as u32 + c0)), None | Some(Data::Empty)));
        }
        Some(missing)
    };
    if empty() != Some(true) {
        return bytes;
    }
    formualizer::workbook::recalculate_xlsx_bytes(&bytes, Default::default()).map(|c| c.bytes).unwrap_or(bytes)
}

impl Writer<'_> {
    /// The sixteen columns, then hidden ones: the head's code, and the adjustments and last year of the client's file.
    pub(crate) fn trial_balance(&self, wb: &mut Workbook) -> Result<(), XlsxError> {
        let kind = self.books.format;
        let group = self.books.group.is_some();
        let num = |v: Paise, input: bool| {
            let f = base().set_num_format(amount(v, Unit::Rupee, &Look::default())).set_align(FormatAlign::Top);
            if input {
                f.set_background_color("FFFAE8")
            } else {
                f
            }
        };
        let mut ws = Worksheet::new();
        ws.set_name("Trial_Balance")?;
        self.header(&mut ws, "Mapped trial balance, in rupees (debit positive, credit in brackets)", false)?;
        if let Some(t) = Some(self.books.moves_note.as_str()).filter(|t| !t.is_empty()).or(wtb::lacks_text(&self.tb)) {
            ws.write_with_format(2, 0, t, &self.st.sub)?;
        }
        heads(&mut ws, 3, &self.st.head, &self.st.head_num)?;
        let end = TB_TOP + (self.tb.len() + SPARE) as u32;
        for r in TB_TOP..end {
            let x = r + 1;
            for (c, f) in lookups(kind, group, r) {
                ws.write_formula_with_format(r, c, self.formula(&ws, r, c, &f), &wrapped(base()))?;
            }
            let row = self.tb.get((r - TB_TOP) as usize);
            let ours = |sign: &str| format!("SUMIFS(EN_CY,EN_ROW,{x},EN_CY,\"{sign}0\")");
            let (dr, cr, fin, py) = row.map_or((0, 0, 0, 0), |w| (w.file_adj[0] + w.our_adj[0], w.file_adj[1] + w.our_adj[1], w.fin, w.py));
            for (c, f, v) in [
                (11u16, format!("=N(R{x})+{}", ours(">")), dr),
                (12, format!("=N(S{x})-{}", ours("<")), cr),
                (13, format!("=ROUND(N(K{x})+L{x}-M{x},2)"), fin),
                (14, format!("=N(T{x})+SUMIFS(EN_PY,EN_ROW,{x})"), py),
            ] {
                ws.write_formula_with_format(r, c, self.formula(&ws, r, c, &f), &num(v, false))?;
            }
            let Some(w) = row else {
                for c in [5, 6, 7, 8, 9, 10, 15] {
                    ws.write_blank(r, c, &self.st.input)?;
                }
                continue;
            };
            ws.write_string_with_format(r, 5, &w.sub, &wrapped(self.st.input.clone()))?;
            // Names come from client files. Written as text, so a name that starts with "=" stays a name.
            ws.write_string_with_format(r, 6, &w.name, &wrapped(base()))?;
            for (c, v) in [(7u16, w.open), (8, w.dr), (9, w.cr), (10, Some(w.book))] {
                // Closing follows from opening and transactions, as long as they lead to it.
                if c == 10 && wtb::leads(w) && w.dr.or(w.cr).or(w.open).is_some() {
                    ws.write_formula_with_format(r, c, self.formula(&ws, r, c, &format!("=ROUND(N(H{x})+N(I{x})-N(J{x}),2)")), &num(w.book, false))?;
                    continue;
                }
                match v {
                    Some(v) => ws.write_with_format(r, c, v as f64 / 100.0, &num(v, true))?,
                    None => ws.write_blank(r, c, &self.st.input)?,
                };
            }
            ws.write_string_with_format(r, 15, &w.flow, &self.st.input.clone().set_align(FormatAlign::Top).set_align(FormatAlign::Left).set_indent(1))?;
            for (c, v) in [(17u16, w.file_adj[0]), (18, w.file_adj[1]), (19, w.file_py)] {
                ws.write_with_format(r, c, v as f64 / 100.0, &num(v, false))?;
            }
        }
        dropdowns(&mut ws, kind, group, TB_TOP, end - 1)?;
        for (c, h) in [(16u16, "Code"), (17, "Adj Debit in the file"), (18, "Adj Credit in the file"), (19, "Prev Year in the file")] {
            ws.write_with_format(3, c, h, &self.st.head_num)?;
            ws.set_column_width(c, 18)?;
            ws.set_column_hidden(c)?;
        }
        ws.write_with_format(end, 6, "Total. Final closing must be nil", &self.st.bold)?;
        for (i, c) in (7u16..15).enumerate() {
            let n = col_name(c);
            let v = wtb::totals(&self.tb)[i];
            ws.write_formula_with_format(
                end,
                c,
                self.formula(&ws, end, c, &format!("=ROUND(SUM({n}{}:{n}{end}),2)", TB_TOP + 1)),
                &num(v, false).set_bold().set_border_top(FormatBorder::Thin),
            )?;
        }
        ws.set_freeze_panes(4, 6)?;
        ws.set_repeat_rows(0, 3)?;
        // Sixteen columns with paise need the larger paper, as in the template.
        ws.set_landscape().set_paper_size(8).set_print_area(0, 0, end, 15)?;
        wb.push_worksheet(ws);
        for (n, c) in [("TB_CODE", "Q"), ("TB_CY", "N"), ("TB_PY", "O")] {
            wb.define_name(n, &format!("=Trial_Balance!${c}${}:${c}${end}", TB_TOP + 1))?;
        }
        wb.push_worksheet(master_sheet(kind, group)?);
        Ok(())
    }
}
