//! The two answer keys. Amounts in hundredths of a crore, as printed.
use finstruct_engine::{build, checks, tb, Books, Ledger, Pack, Reclass, Unit};
use std::collections::BTreeMap;

fn books(file: &str, unit: Unit) -> Books {
    let path = format!("{}/../../tests/data/{file}", env!("CARGO_MANIFEST_DIR"));
    let t = tb::read(&std::fs::read(path).unwrap(), file).unwrap();
    let ledgers =
        t.rows.into_iter().enumerate().map(|(i, r)| Ledger { id: i as i64 + 1, name: r.name, code: r.code.unwrap(), category: None, flow: None, cy: r.cy, py: r.py }).collect();
    Books { company: "Test".into(), year_end: 2026, unit, ledgers, entries: vec![], reclass: vec![], facts: BTreeMap::new() }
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
