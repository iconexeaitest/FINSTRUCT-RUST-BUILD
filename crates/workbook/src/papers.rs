//! One sheet for each working, with the same formulas as the screen, so that a reviewer can follow every figure.
use super::*;
use finstruct_engine::calc::{self, Expr, Val, ONE};
use finstruct_engine::workings::{self, Data as Typed, Env, Field, Kind, Shown, Spec, Step, Worked};
use std::collections::BTreeMap;

/// A working as it stands, with the entry that follows from it.
pub struct Paper<'a> {
    pub spec: &'a Spec,
    pub title: String,
    pub typed: &'a Typed,
    pub worked: &'a Worked,
    pub env: &'a Env<'a>,
    pub steps: Vec<Step>,
    pub state: String,
}

fn plain(v: &Val) -> String {
    match v {
        Val::Text(t) => format!("\"{}\"", t.replace('"', "\"\"")),
        Val::Num(n) => format!("{}{}.{:09}", if *n < 0 { "-" } else { "" }, n.abs() / ONE, n.abs() % ONE).trim_end_matches('0').trim_end_matches('.').to_string(),
    }
}
fn number(v: &Val) -> f64 {
    plain(v).parse().unwrap_or(0.0)
}

type Places = BTreeMap<String, String>;

impl Writer<'_> {
    pub(crate) fn paper(&mut self, i: usize) -> Result<Worksheet, XlsxError> {
        let p = &self.papers[i];
        let mut found: Vec<(u32, u16, f64)> = Vec::new();
        let mut ws = Worksheet::new();
        let same = self.papers[..i].iter().filter(|x| x.spec.id == p.spec.id).count();
        let name: String = format!("W_{}{}", p.spec.id, if same > 0 { format!("_{}", same + 1) } else { String::new() }).chars().take(31).collect();
        ws.set_name(&name)?;
        self.header(&mut ws, &format!("Working: {}", p.title), false)?;
        ws.write_with_format(2, 0, format!("{}. Amounts in rupees. {}", if p.spec.standard.is_empty() { "Working note" } else { &p.spec.standard }, p.state), &self.st.sub)?;
        ws.set_landscape();
        ws.set_column_width(0, 46)?;
        let widest = p.spec.tables.iter().map(|t| t.cols.len()).max().unwrap_or(0).max(6) as u16;
        for c in 1..=widest {
            ws.set_column_width(c, 19)?;
        }
        let used = |f: &&Field| f.formats.is_empty() || f.formats.contains(&p.env.format);
        // Where everything will stand is settled first, because a formula may point down the sheet.
        let mut at: Places = BTreeMap::new();
        let mut row = 4u32;
        for f in p.spec.asks.iter().filter(used) {
            at.insert(f.key.clone(), format!("$B${}", row + 1));
            row += 1;
        }
        row += 1;
        let mut tops = Vec::new();
        for (t, out) in p.spec.tables.iter().zip(&p.worked.tables) {
            tops.push(row);
            let (first, last) = (row + 3, row + 2 + out.rows.len().max(1) as u32);
            for (c, f) in t.cols.iter().filter(used).enumerate() {
                at.insert(format!("{}.{}", t.key, f.key), format!("${0}${first}:${0}${last}", col_name(c as u16)));
            }
            row = last + 3;
        }
        let figures = row;
        for (n, f) in p.spec.figures.iter().enumerate() {
            at.insert(f.key.clone(), format!("$B${}", figures + 1 + n as u32));
        }
        let style = |kind: Kind, v: &Val, formula: bool| {
            let f = base();
            let f = if formula { f } else { f.set_background_color("FFFAE8") };
            match kind {
                Kind::Money => f.set_num_format(amount(v.paise(), Unit::Rupee, &Look::default())),
                Kind::Percent => f.set_num_format("0.00##%"),
                Kind::Date => f.set_num_format("dd-mm-yyyy;;").set_align(FormatAlign::Right),
                Kind::Number => f.set_num_format("#,##0.####"),
                _ => f.set_text_wrap().set_align(FormatAlign::Top),
            }
        };
        let mut put =
            |ws: &mut Worksheet, r: u32, c: u16, f: &Field, typed: Option<&String>, s: &Shown, line: Option<(&BTreeMap<String, Shown>, &Places)>| -> Result<(), XlsxError> {
                let formula = if !f.formula.is_empty() { Some(f.formula.as_str()) } else { typed.and_then(|t| t.trim().strip_prefix('=')) };
                let st = style(f.kind, &s.val, formula.is_some());
                if let Some(e) = formula.and_then(|t| calc::parse(t).ok()) {
                    let find = |n: &str| line.and_then(|l| l.1.get(n)).or_else(|| at.get(n)).cloned();
                    let value = |e: &Expr| plain(&workings::value_at(e, p.worked, p.env, line.map(|l| l.0)));
                    let text = calc::excel(&e, &find, &value);
                    let text = if f.kind == Kind::Money { format!("=ROUND({text},2)") } else { format!("={text}") };
                    ws.write_formula_with_format(r, c, self.formula(ws, r, c, &text), &st)?;
                    if matches!(s.val, Val::Num(_)) {
                        found.push((r, c, number(&s.val)));
                    }
                    return Ok(());
                }
                match &s.val {
                    Val::Text(t) => {
                        let t: Vec<&str> = t.split(';').map(|t| workings::ledger_name(t).0).collect();
                        ws.write_string_with_format(r, c, t.join("; "), &st)?
                    }
                    v => ws.write_with_format(r, c, number(v), &st)?,
                };
                Ok(())
            };
        for (n, f) in p.spec.asks.iter().filter(used).enumerate() {
            let r = 4 + n as u32;
            ws.write_with_format(r, 0, &f.label, &self.st.text)?;
            if let Some(s) = p.worked.asks.get(&f.key) {
                put(&mut ws, r, 1, f, p.typed.asks.get(&f.key), s, None)?;
            }
        }
        for ((t, out), top) in p.spec.tables.iter().zip(&p.worked.tables).zip(tops) {
            ws.write_with_format(top, 0, &t.title, &self.st.group)?;
            let cols: Vec<&Field> = t.cols.iter().filter(used).collect();
            for (c, f) in cols.iter().enumerate() {
                let right = matches!(f.kind, Kind::Money | Kind::Percent | Kind::Number | Kind::Date);
                ws.write_with_format(top + 1, c as u16, &f.label, if right { &self.st.head_num } else { &self.st.head })?;
            }
            ws.set_row_height(top + 1, 48)?;
            let typed = p.typed.rows.get(&t.key).into_iter().flatten().filter(|r| r.values().any(|v| !v.trim().is_empty()));
            for (n, (typed, row)) in typed.zip(&out.rows).enumerate() {
                let r = top + 2 + n as u32;
                let here: Places = cols.iter().enumerate().map(|(c, f)| (f.key.clone(), format!("{}{}", col_name(c as u16), r + 1))).collect();
                for (c, f) in cols.iter().enumerate() {
                    put(&mut ws, r, c as u16, f, typed.get(&f.key), &row[&f.key], Some((row, &here)))?;
                }
            }
            let end = top + 2 + out.rows.len().max(1) as u32;
            for (c, f) in cols.iter().enumerate().filter(|(_, f)| f.kind == Kind::Money) {
                let n = col_name(c as u16);
                let sum: Paise = out.rows.iter().map(|r| r[&f.key].val.paise()).sum();
                ws.write_formula_with_format(
                    end,
                    c as u16,
                    self.formula(&ws, end, c as u16, &format!("=SUM({n}{}:{n}{end})", top + 3)),
                    &self.figure(RowKind::Total, 0).set_num_format(amount(sum, Unit::Rupee, &Look::default())),
                )?;
            }
        }
        for (n, f) in p.spec.figures.iter().enumerate() {
            let r = figures + n as u32;
            ws.write_with_format(r, 0, &f.label, &self.st.bold)?;
            put(&mut ws, r, 1, f, None, &p.worked.figures[&f.key], None)?;
        }
        let mut r = figures + p.spec.figures.len() as u32 + 1;
        if !p.steps.is_empty() {
            for (c, h) in ["Entry: ledger", "In the books", "Debit", "Credit", "After the entry"].iter().enumerate() {
                ws.write_with_format(r, c as u16, *h, if c == 0 { &self.st.head } else { &self.st.head_num })?;
            }
            for s in &p.steps {
                r += 1;
                ws.write_string_with_format(r, 0, &s.name, &self.st.text)?;
                for (c, v) in [(1u16, s.now), (2, s.step.max(0)), (3, -s.step.min(0)), (4, s.after)] {
                    ws.write_with_format(r, c, v as f64 / 100.0, &base().set_num_format(amount(v, Unit::Rupee, &Look::default())))?;
                }
            }
            r += 2;
        }
        for t in p.worked.problems.iter().chain(std::iter::once(&p.typed.remark)).chain(std::iter::once(&p.spec.source)).filter(|t| !t.is_empty()) {
            ws.merge_range(r, 0, r, 5, t, &self.st.wrap)?;
            ws.set_row_height(r, (t.chars().count() / 130 + 1) as f64 * 15.0)?;
            r += 1;
        }
        ws.set_print_area(0, 0, r, widest.max(5))?;
        self.expected.extend(found.into_iter().map(|(r, c, v)| (name.clone(), r, c, v)));
        Ok(ws)
    }
}
