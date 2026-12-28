//! The two answer keys. Amounts in hundredths of a crore, as printed.
use finstruct_engine::{build, checks, facts, notes::Cell, tb, Books, Ledger, Pack, Reclass, Unit};
use std::collections::BTreeMap;

fn books(file: &str, unit: Unit) -> Books {
    let path = format!("{}/../../tests/data/{file}", env!("CARGO_MANIFEST_DIR"));
    let t = tb::read(&std::fs::read(path).unwrap(), file).unwrap();
    let ledgers = t
        .rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| Ledger { id: i as i64 + 1, name: r.name, code: r.code.unwrap(), category: None, flow: None, cy: r.cy, py: r.py, moves: Default::default() })
        .collect();
    Books {
        company: "Test".into(),
        format: Default::default(),
        year_end: 2026,
        unit,
        ledgers,
        entries: vec![],
        reclass: vec![],
        facts: BTreeMap::new(),
        tolerance: 0,
        look: Default::default(),
        group: None,
        signer: Default::default(),
        moves_note: String::new(),
    }
}

const CRORE: f64 = 1_000_000_000.0;

fn move_to(description: &str, from: &str, to: &str, crore: f64) -> Reclass {
    Reclass {
        description: description.into(),
        from_line: from.into(),
        to_line: to.into(),
        amount: (crore * CRORE).round() as i64,
        reason: "Published cash flow, FY 2025-26".into(),
    }
}

fn indian_terrain() -> (Books, Pack) {
    let mut b = books("indian_terrain_fy26.csv", Unit::Crore);
    b.reclass = vec![
        move_to("Right-of-use assets taken on new leases", "cf.fin.lease", "cf.inv.ppe", 2.39),
        move_to("Right-of-use assets given up on lease changes", "cf.inv.ppe", "cf.fin.lease", 3.99),
        move_to("Lease liabilities given up beyond the assets", "cf.noncash", "cf.fin.lease", 1.51),
        move_to("Interest from employee loans and store recoveries", "cf.investing-income", "cf.inv.interest", 0.14),
        move_to("Unwinding of discount on security deposits", "cf.inv.interest", "cf.investing-income", 0.49),
        move_to("Loans to employees, shown under investing", "cf.inv.loans", "cf.wc.loans", 0.06),
        move_to("Fixed deposits, shown under operating", "cf.wc.other-financial-assets", "cf.inv.deposits", 2.92),
    ];
    // Last year's cash flow and opening equity, from the comparative columns of the same report.
    for (key, crore) in [
        ("cf.depreciation", 17.94),
        ("cf.credit-loss", 3.30),
        ("cf.finance-costs", 20.96),
        ("cf.investing-income", -3.10 - 0.32),
        ("cf.oci", 0.0),
        ("cf.noncash", -1.34 + 3.94),
        ("cf.wc.receivables", 37.41),
        ("cf.wc.other-financial-assets", 2.88),
        ("cf.wc.inventories", 26.71),
        ("cf.wc.other-assets", -3.93),
        ("cf.wc.loans", 0.0),
        ("cf.wc.payables", -74.23),
        ("cf.wc.other-financial-liabilities", 34.27),
        ("cf.wc.provisions", -3.31),
        ("cf.wc.other-liabilities", -0.86),
        ("cf.tax", -0.07),
        ("cf.inv.ppe", -3.24),
        ("cf.inv.investments", 9.12),
        ("cf.inv.loans", 0.01),
        ("cf.inv.deposits", 0.0),
        ("cf.inv.interest", 2.37),
        ("cf.fin.equity", 28.70),
        ("cf.fin.long", -1.22),
        ("cf.fin.short", -6.43),
        ("cf.fin.lease", -14.98),
        ("cf.fin.costs", -20.96),
        ("cf.fin.dividends", 0.0),
        ("cf.open", 0.24),
        ("soce.IA_EL001.open", 8.86),
        ("soce.IA_EL002.open", 95.92),
        ("soce.IA_EL004.open", 8.01),
        ("soce.IA_EL016.open", 0.0),
        ("soce.IA_EL006.open", 84.09),
    ] {
        b.facts.insert(format!("py:{key}"), ((crore * CRORE).round() as i64).to_string());
    }
    for (k, v) in [("eps.shares.cy", 49_908_139), ("eps.shares.py", 44_995_483)] {
        b.facts.insert(k.into(), v.to_string());
    }
    let p = build(&b);
    (b, p)
}

#[test]
fn indian_terrain_matches_its_published_statements() {
    let (b, p) = indian_terrain();
    let mut wrong = Vec::new();
    let mut count = 0;
    let mut same = |name: &str, got: [Option<i64>; 2], want: [i64; 2]| {
        for y in 0..2 {
            count += 1;
            let g = got[y].map(|v| Unit::Crore.hundredths(v));
            // The published rounding described in tests/data/README.md.
            if g.is_none_or(|g| (g - want[y]).abs() > 1) {
                wrong.push(format!("{name} year {y}: {g:?} against {}", want[y]));
            }
        }
    };
    for (name, key, want) in [
        ("Total assets", "bs.assets", [43898, 44234]),
        ("Total equity", "bs.equity", [18392, 18282]),
        ("Total equity and liabilities", "bs.el", [43898, 44234]),
        ("Total income", "pl.income", [38181, 34536]),
        ("Profit before exceptional items", "pl.pbe", [329, -4101]),
        ("Profit before tax", "pl.pbt", [271, -4101]),
        ("Loss for the year", "pl.pat", [-491, -4266]),
        ("Other comprehensive income", "oci.total", [-29, -10]),
        ("Total comprehensive income", "oci.tci", [-520, -4276]),
        ("Operating cash flow", "cf.a", [1942, 1924]),
        ("Investing cash flow", "cf.b", [-697, 826]),
        ("Financing cash flow", "cf.c", [-2525, -1489]),
        ("Net change in cash", "cf.net", [-1280, 1261]),
        ("Opening cash", "cf.open", [1285, 24]),
        ("Closing cash", "cf.close", [5, 1285]),
        ("Opening share capital", "soce.IA_EL001.open", [914, 886]),
        ("Shares issued", "soce.IA_EL001.other", [99, 28]),
        ("Premium received", "soce.IA_EL002.other", [2401, 972]),
        ("Opening retained earnings", "soce.IA_EL006.open", [4133, 8409]),
        ("Closing retained earnings", "soce.IA_EL006.close", [3613, 4133]),
        ("Warrants", "soce.IA_EL016.other", [-1870, 1870]),
        ("Closing equity", "soce.total.close", [18392, 18282]),
    ] {
        same(name, p.values[key], want);
    }
    let find = |s: &finstruct_engine::Sheet, label: &str| s.lines.iter().find(|l| l.label == label).map(|l| [l.cy, l.py]).unwrap();
    let revenue = find(&p.pl, "Revenue from operations");
    let other = find(&p.pl, "Other income");
    let tax = find(&p.pl, "Tax expense");
    let finance = find(&p.pl, "Finance costs");
    let depreciation = find(&p.pl, "Depreciation and amortisation expense");
    same("Revenue from operations", revenue, [37767, 34060]);
    same("Other income", other, [414, 476]);
    same("Tax expense", tax, [762, 165]);
    let combine = |f: &dyn Fn(usize) -> i64| [Some(f(0)), Some(f(1))];
    same("Total liabilities", combine(&|y| p.values["bs.el"][y].unwrap() - p.values["bs.equity"][y].unwrap()), [25506, 25952]);
    same("EBITDA", combine(&|y| p.values["pl.pbe"][y].unwrap() + finance[y].unwrap() + depreciation[y].unwrap()), [3643, -211]);
    same("Expenses as published", combine(&|y| p.values["pl.expenses"][y].unwrap() - finance[y].unwrap() - depreciation[y].unwrap()), [34538, 34747]);
    assert_eq!(p.eps.basic, [Some(-98), Some(-948)], "earnings per share in paise");
    assert_eq!(p.eps.diluted, [Some(-98), Some(-948)]);
    assert!(wrong.is_empty(), "{} of {count} differ:\n{}", wrong.len(), wrong.join("\n"));
    println!("{} figures match", count + 4);
    // The unposted loyalty deduction and the rounding sit on the wrong side by design; everything else ties.
    for c in checks::run(&b, &p) {
        let rounding = ["cash_py", "equity_py"].contains(&c.id.as_str());
        assert!(c.ok || rounding, "{}: {}", c.label, c.result);
    }
}

#[test]
fn meridian_matches_its_answer_key() {
    let b = books("meridian.csv", Unit::Lakh);
    let p = build(&b);
    let r = |rupees: i64| Some(rupees * 100);
    for (key, cy, py) in [
        ("bs.assets", 621_900_000, 573_450_000),
        ("bs.equity", 277_300_000, 229_350_000),
        ("pl.income", 603_400_000, 557_400_000),
        ("pl.pbt", 65_050_000, 50_100_000),
        ("pl.pat", 49_050_000, 38_400_000),
        ("oci.total", -1_100_000, -650_000),
        ("oci.tci", 47_950_000, 37_750_000),
        ("p118.op", 82_450_000, 69_500_000),
        ("p118.pbf", 83_950_000, 70_800_000),
        ("p118.pat", 49_050_000, 38_400_000),
    ] {
        assert_eq!(p.values[key], [r(cy), r(py)], "{key}");
    }
    // The Python app shows 840.50 and (245.50): it deducts the credit loss allowance from investing.
    assert_eq!([p.cy("cf.a"), p.cy("cf.b"), p.cy("cf.c"), p.cy("cf.net")], [83_550_000_00, -24_050_000_00, -36_700_000_00, 22_800_000_00]);
    assert!(checks::run(&b, &p).iter().all(|c| c.ok), "{:#?}", checks::run(&b, &p));
    let wrong: Vec<_> = b.wrong_side().iter().map(|l| l.name.clone()).collect();
    assert_eq!(wrong, ["Debtors with credit balances (advances received)"]);
}

#[test]
fn what_is_behind_a_line_adds_up_to_it() {
    let (mut b, _) = indian_terrain();
    b.entries.push(finstruct_engine::Entry {
        no: 1,
        narration: "Test".into(),
        lines: vec![
            finstruct_engine::EntryLine { name: "A".into(), code: "IA_AS042".into(), cy: 700, py: 300 },
            finstruct_engine::EntryLine { name: "B".into(), code: "IA_PL040".into(), cy: -700, py: -300 },
        ],
    });
    let p = build(&b);
    let mut lines = 0;
    for s in [&p.bs, &p.pl, &p.oci, &p.pl118].into_iter().chain(&p.notes) {
        for l in s.lines.iter().filter(|l| l.cy.is_some()) {
            let parts = finstruct_engine::behind(&b, &p, l);
            assert_eq!(parts.iter().map(|x| x.cy).sum::<i64>(), l.cy.unwrap(), "{} {}", l.key, l.label);
            assert_eq!(parts.iter().map(|x| x.py).sum::<i64>(), l.py.unwrap_or(0), "{} last year", l.key);
            lines += 1;
        }
    }
    assert!(lines > 100, "{lines}");
}

#[test]
fn a_ledger_moves_to_the_class_a_person_chose() {
    use finstruct_engine::cashflow::{choices, flow_of};
    let (b, p) = indian_terrain();
    let mut b2 = b.clone();
    let pick = |b: &Books, line: &str| b.ledgers.iter().position(|l| l.cy != l.py && flow_of(l).is_some_and(|f| f.line == line && f.fixed.is_none())).unwrap();
    // A balance to investing, and finance costs to operating.
    let (i, j) = (pick(&b, "cf.wc.other-financial-assets"), pick(&b, "cf.fin.costs"));
    b2.ledgers[i].flow = Some("cf.inv.deposits".into());
    let j = if b.ledgers[j].code.starts_with("IA_PL") { j } else { b.ledgers.iter().position(|l| l.code == "IA_PL019").unwrap() };
    b2.ledgers[j].flow = Some("cf.pbt".into());
    let q = build(&b2);
    let (x, y) = (&b.ledgers[i], &b.ledgers[j]);
    assert_eq!(q.cy("cf.inv.deposits") - p.cy("cf.inv.deposits"), x.py - x.cy);
    assert_eq!(q.cy("cf.b") - p.cy("cf.b"), x.py - x.cy);
    assert_eq!(q.cy("cf.c") - p.cy("cf.c"), y.cy);
    assert_eq!(q.cy("cf.close"), p.cy("cf.close"));
    let failed: Vec<_> = checks::run(&b2, &q).into_iter().filter(|c| !c.ok && c.id != "cash_py").map(|c| c.result).collect();
    // Last year is the published, rounded cash flow, so it is left out here.
    assert!(failed.is_empty(), "{failed:?}");
    // Depreciation and cash have no class to choose.
    for code in ["IA_PL023", "IA_PL042", finstruct_engine::Master::div2().lines.iter().find(|m| m.heading == "Cash and cash equivalents").unwrap().code.as_str()] {
        assert!(choices(finstruct_engine::Master::div2().get(code).unwrap()).is_empty(), "{code}");
    }
}

/// BirlaNu Limited, standalone, FY 2025-26, in lakh: a dividend last year, and one tax ledger pair for two items of
/// other comprehensive income. The published figures are from its statement of changes in equity and note 21.
#[test]
fn birlanu_equity_matches_its_published_statements() {
    let lakh = |v: f64| (v * 10_000_000.0).round() as i64;
    let mut b = books("birlanu_fy26.csv", Unit::Lakh);
    let open = |p: &Pack, c: &str, r: &str, y: usize| p.values[&format!("soce.{c}.{r}")][y];
    let p = build(&b);
    assert_eq!(open(&p, "IA_EL006", "open", 1), None, "last year's opening balance is never guessed");
    let asked: Vec<String> = facts::asks(&b, &p).into_iter().filter(|a| a.open()).map(|a| a.key).collect();
    for k in ["py:soce.IA_EL006.open", "ocitax.IA_OC002.cy", "ocitax.IA_OC002.py"] {
        assert!(asked.iter().any(|a| a == k), "{k} is asked for");
    }
    for (k, v) in [
        ("py:soce.IA_EL001.open", 756.81),
        ("py:soce.IA_EL002.open", 1_649.96),
        ("py:soce.IA_EL003.open", 44_100.0),
        ("py:soce.IA_EL005.open", 35.0),
        ("py:soce.IA_EL006.open", 72_163.68),
        ("py:soce.IA_EL007.open", 345.92),
        ("py:soce.IA_EL008.open", 24.88),
        ("ocitax.IA_OC002.cy", 0.24),
        ("ocitax.IA_OC002.py", 1.02),
        ("dividend.cy", 2_262.27),
        ("dividend.py", 1_696.70),
    ] {
        b.facts.insert(k.into(), lakh(v).to_string());
    }
    let p = build(&b);
    for (what, got, want) in [
        ("Total equity, opening last year", open(&p, "total", "open", 1), 119_076.25),
        ("Retained earnings, this year", open(&p, "IA_EL006", "close", 0), 72_050.67),
        ("Retained earnings, last year", open(&p, "IA_EL006", "close", 1), 75_747.06),
        ("Equity instruments through OCI, this year", open(&p, "IA_EL008", "close", 0), 32.46),
        ("Equity instruments through OCI, last year", open(&p, "IA_EL008", "close", 1), 31.02),
        ("Dividend, last year", open(&p, "IA_EL006", "dividend", 1), -1_696.70),
        ("Total dividends, this year", open(&p, "total", "dividend", 0), -2_262.27),
        ("Total dividends, last year", open(&p, "total", "dividend", 1), -1_696.70),
        ("Total equity, closing this year", open(&p, "total", "close", 0), 119_300.67),
        ("Other movements in retained earnings, last year", open(&p, "IA_EL006", "other", 1), 0.0),
        ("Non-current tax assets", p.values[&p.bs.lines.iter().find(|l| l.label.starts_with("Non-current tax assets")).unwrap().key][0], 1_564.60),
    ] {
        assert_eq!(got, Some(lakh(want)), "{what}");
    }
    for c in checks::run(&b, &p) {
        assert!(c.ok, "{} {}", c.label, c.result);
    }
    // A row that is left out, or that carries the caption of another, does not pass.
    let mut short = p.clone();
    short.soce.lines.retain(|l| l.key != "soce.total.dividend");
    let failed: Vec<_> = checks::run(&b, &short).into_iter().filter(|c| !c.ok).map(|c| c.id).collect();
    assert_eq!(failed, ["equity", "equity_py"]);
    // Lines a person may need are offered even when nothing is on them yet.
    for k in ["cf.noncash", "cf.inv.acquisitions"] {
        assert!(p.cfs.get(k).is_some(), "{k}");
    }
}

/// The notes keep the layout that listed companies publish, and nothing in them is worked backwards.
#[test]
fn note_tables_tie_to_the_books_or_say_what_is_missing() {
    let mut b = books("birlanu_fy26.csv", Unit::Lakh);
    let find = |p: &Pack, id: &str| p.notes.iter().flat_map(|n| &n.tables).find(|t| t.id == id).cloned().unwrap_or_else(|| panic!("{id}"));
    let p = build(&b);
    let titles: Vec<&str> = p.notes.iter().map(|n| n.title.as_str()).collect();
    let mut once = titles.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), titles.len(), "one note for each heading: {titles:?}");
    let t = find(&p, "payables0");
    assert_eq!(t.cols, ["Unbilled", "Not due", "Less than 1 year", "1 to 2 years", "2 to 3 years", "More than 3 years", "Total"]);
    let t = find(&p, "materials");
    assert!(t.open() && t.needed == 3, "purchases are asked for, never worked backwards: {}", t.needed);
    // Every cell of the ageing entered, first wrongly and then so that it ties.
    let t = find(&p, "receivables0");
    let cells: Vec<String> = t.figures().filter_map(|f| f.4.cloned()).collect();
    for k in &cells {
        b.facts.insert(k.clone(), "0".into());
    }
    let t = find(&build(&b), "receivables0");
    assert!(t.needed == 0 && t.problem.as_ref().is_some_and(|p| p.contains("does not come to the balance")), "{:?}", t.problem);
    for part in ["good", "risk", "impaired"] {
        let codes: &[&str] = match part {
            "good" => &["IA_AS074", "IA_AS025", "IA_AS041", "IA_AS042", "IA_AS057"],
            "risk" => &["IA_AS075", "IA_AS043"],
            _ => &["IA_AS076", "IA_AS044"],
        };
        let sum: i64 = b.ledgers.iter().filter(|l| codes.contains(&l.code.as_str())).map(|l| l.cy).sum();
        b.facts.insert(format!("t.receivables0.{part}0.1"), sum.to_string());
    }
    let t = find(&build(&b), "receivables0");
    assert!(!t.open() && t.rounding.is_none(), "{:?}", t.problem);
    // One unit of the last printed digit (0.01 lakh) is rounding: shown, and accepted. A paisa more is not.
    let exact: i64 = b.facts["t.receivables0.good0.1"].parse().unwrap();
    for (extra, open) in [(100_000, false), (-100_000, false), (100_001, true)] {
        b.facts.insert("t.receivables0.good0.1".into(), (exact + extra).to_string());
        let t = find(&build(&b), "receivables0");
        assert_eq!((t.open(), t.rounding.is_some()), (open, !open), "{:?} {:?}", t.problem, t.rounding);
    }
    b.facts.insert("t.receivables0.good0.1".into(), exact.to_string());
    // Rows some companies need: stock of an acquired business, a tax reconciliation that also covers other items,
    // dues to small enterprises outside trade payables, and the amount spent on CSR. Published figures, in lakh.
    let mut set = |rows: &[(&str, f64)]| {
        for (k, v) in rows {
            b.facts.insert(format!("t.{k}"), ((v * 10_000_000.0).round() as i64).to_string());
        }
    };
    let kinds: Vec<String> = find(&p, "inventories").figures().filter_map(|f| f.4.cloned()).filter(|k| k.contains(".open-")).collect();
    assert_eq!(kinds.len(), 3, "{kinds:?}");
    set(&[
        ("inventories.open-IA_AS037.1", 17_895.16),
        ("inventories.open-IA_AS036.1", 586.49),
        ("inventories.open-IA_AS038.1", 417.09),
        ("inventories.acquired.1", 1_260.54),
        ("inventories.trial.1", 4.89),
        ("tax.rate.0", -318.17),
        ("tax.disallowed.0", 1_919.09),
        ("tax.exempt.0", -525.17),
        // The report counts the (1,153.84) of earlier years here; the table has a row of its own for it.
        ("tax.other.0", -944.59 + 1_153.84),
        ("tax.oci.0", -9.39),
        ("msmed.outside.0", 391.26),
        ("csr.spent.0", 210.92),
    ]);
    b.facts.insert("t.shares.open.n1".into(), "7540899".into());
    b.facts.insert("t.shares.issue.n1".into(), "0".into());
    b.facts.insert("t.shares.issue.n0".into(), "0".into());
    b.facts.insert("list.promoters".into(), "First|3059212|51376\nSecond|0|308763\nThird|500|0".into());
    let p = build(&b);
    let t = find(&p, "inventories");
    assert_eq!(p.values[&t.ties[1].key][0], Some(0), "last year's inventories tie");
    assert_eq!(p.values["t.msmed.principal.0"][0], Some(66_103_700_000), "principal of 6,610.37");
    assert_eq!(p.values[&find(&p, "tax").ties[0].key][0], Some(0), "the tax reconciliation ties");
    // Change in the number of shares over the number at the start of the year, not the change in the holding.
    let change: Vec<String> = find(&p, "promoters").rows.iter().map(|r| if let Some(Cell::Calc { text, .. }) = r.cells.last() { text.clone() } else { String::new() }).collect();
    assert_eq!(change, ["5,854.55%", "-100.00%", "n/a"]);
    // A table that does not apply is left out with a reason.
    b.facts.insert("skip:payables1".into(), "First year of the disclosure".into());
    assert!(!find(&build(&b), "payables1").open());
}

/// The ratios, leases and gratuity of a published report (BirlaNu, 2025-26, in lakh), from the books and the facts it prints.
#[test]
fn ratios_leases_and_gratuity_agree_with_a_published_report() {
    use finstruct_engine::notes::Cell;
    let mut b = books("birlanu_fy26.csv", Unit::Lakh);
    let mut set = |rows: &[(&str, f64)]| {
        for (k, v) in rows {
            b.facts.insert(k.to_string(), ((v * 10_000_000.0).round() as i64).to_string());
        }
    };
    set(&[
        ("t.ratios.bought.0", 1_47_590.50),
        ("t.leasemove.open.1", 514.49),
        ("t.leasemove.acquired.1", 673.66),
        ("t.leasemove.new.0", 502.30),
        ("t.leasemove.new.1", 1_467.91),
        ("t.leasemove.ended.0", 357.76),
        ("t.leasemove.ended.1", 38.97),
        ("t.leasemove.paid.0", 689.01),
        ("t.leasemove.paid.1", 759.46),
        ("t.gratuity.open.1", 2_683.67),
        ("t.gratuity.acquired.1", 104.47),
        ("t.gratuity.acquired.0", 88.24),
        ("t.gratuity.service.0", 372.46),
        ("t.gratuity.service.1", 335.08),
        ("t.gratuity.past.0", 384.16),
        ("t.gratuity.interest.0", 213.19),
        ("t.gratuity.interest.1", 194.72),
        ("t.gratuity.rates.0", -89.91),
        ("t.gratuity.rates.1", 107.75),
        ("t.gratuity.events.0", 126.35),
        ("t.gratuity.events.1", 8.27),
        ("t.gratuity.paid.0", 479.93),
        ("t.gratuity.paid.1", 317.05),
        ("t.gratuity.fund.1", 2_268.53),
        ("t.gratuity.income.0", 162.65),
        ("t.gratuity.income.1", 162.08),
        ("t.gratuity.added.0", 0.34),
        ("t.gratuity.added.1", 0.37),
        ("t.gratuity.used.0", 3.65),
        ("t.gratuity.used.1", 0.01),
        ("t.gratuity.return.0", -2.57),
        ("t.gratuity.return.1", 9.94),
        ("t.rates.floating.0", 45_714.67),
    ]);
    let p = build(&b);
    let find = |id: &str| p.notes.iter().flat_map(|n| &n.tables).find(|t| t.id == id).unwrap_or_else(|| panic!("{id}"));
    let row: Vec<(String, Vec<String>)> = find("ratios")
        .rows
        .iter()
        .map(|r| (r.label.clone(), r.cells.iter().filter_map(|c| if let Cell::Calc { text, .. } = c { Some(text.clone()) } else { None }).collect()))
        .filter(|r: &(String, Vec<String>)| !r.1.is_empty())
        .collect();
    for r in &row {
        println!("{:<36} {:?}", r.0, r.1);
    }
    let now: Vec<&str> = row.iter().map(|r| r.1[0].as_str()).collect();
    assert_eq!(now, ["0.98", "0.38", "0.42", "1.71%", "6.01", "12.39", "5.54", "-181.82", "0.85%", "3.52%", "–"]);
    let lakh = |k: &str| p.values[k][0].map(|v| v as f64 / 10_000_000.0);
    for (k, want) in [
        ("t.leasemove.close.0", 1_673.83),
        ("t.gratuity.close.0", 3_731.47),
        ("t.gratuity.held.0", 2_597.68),
        ("t.gratuity.net.0", 1_133.79),
        ("t.gratuity.net.1", 676.00),
        ("t.gratuity.cost.0", 807.16),
        ("t.gratuity.oci.0", 39.01),
        ("t.gratuity.oci.1", 106.08),
        ("t.rates.up.0", -457.15),
        // 39,834.25 in the report, which counts contract assets of 15.75 as a financial asset.
        ("t.fair0.a-total.all", 39_818.50),
        ("t.fair0.d-total.all", 90_334.41),
    ] {
        println!("{k} {:?} {want}", lakh(k));
        assert!(lakh(k).is_some_and(|v| (v - want).abs() < 0.006), "{k}: {:?} against {want}", lakh(k));
    }
    for y in 0..2 {
        assert_eq!(p.values[&find("leasemove").ties[y].key][0], Some(0), "the lease movement ties, year {y}");
    }
}

/// Last year's cash flow is typed from the signed statements. A figure that last year's column of the
/// trial balance contradicts is pointed out, and one that the column cannot give is left alone.
#[test]
fn last_years_cash_flow_is_compared_with_the_trial_balance() {
    let mut b = books("meridian.csv", Unit::Lakh);
    b.facts.insert("py:cf.credit-loss".into(), "50000000".into());
    b.facts.insert("py:cf.finance-costs".into(), "2070000000".into());
    let asks = facts::asks(&b, &build(&b));
    let ask = |k: &str| asks.iter().find(|a| a.key == k).unwrap();
    assert!(ask("py:cf.credit-loss").differs && ask("py:cf.credit-loss").why.contains("3,00,000.00"), "{}", ask("py:cf.credit-loss").why);
    assert!(!ask("py:cf.finance-costs").differs, "{}", ask("py:cf.finance-costs").why);
    assert_eq!(ask("py:cf.tax").why, "From last year's signed statements");
    // The difference stays open until a person gives the reason.
    assert!(ask("why.py:cf.credit-loss").open() && !asks.iter().any(|a| a.key == "why.py:cf.finance-costs"));
    b.facts.insert("why.py:cf.credit-loss".into(), "Shown under other expenses last year".into());
    assert!(!facts::asks(&b, &build(&b)).iter().any(|a| a.key == "why.py:cf.credit-loss" && a.open()));
}

/// One matter in a statement and in a note, with two amounts, stays open until it is corrected or explained.
#[test]
fn a_statement_and_a_note_that_differ_ask_for_a_reason() {
    let mut b = books("meridian.csv", Unit::Lakh);
    let open = |b: &Books| -> Vec<String> { facts::asks(b, &build(b)).into_iter().filter(|a| a.key.starts_with("why.") && a.open()).map(|a| a.key).collect() };
    assert_eq!(open(&b), Vec::<String>::new());
    b.facts.insert("py:cf.finance-costs".into(), "2070000000".into());
    b.facts.insert("py:cf.fin.costs".into(), "0".into());
    let spent = build(&b).cfs.get("cf.credit-loss").unwrap().cy.unwrap();
    b.facts.insert("t.losses.charge.0".into(), (spent + 1).to_string());
    assert_eq!(open(&b), ["why.finance-last", "why.losses-now"]);
    b.facts.insert("t.losses.charge.0".into(), spent.to_string());
    b.facts.insert("why.finance-last".into(), "Paid in the next year".into());
    assert_eq!(open(&b), Vec::<String>::new());
}
