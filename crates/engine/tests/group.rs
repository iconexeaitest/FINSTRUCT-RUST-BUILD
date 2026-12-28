//! Consolidation against the worked example of the build plan, in both divisions, then cases of one point each.
use finstruct_engine::group::*;
use finstruct_engine::{build, checks, Books, Entry, Format, Ledger, Pack, Unit};

const LAKH: i64 = 1_00_000 * 100;

/// Rows from `ledger, Division I head, Division II head, this year, last year`, in hundredths of a lakh.
fn rows(format: Format, l: &[(&str, &str, &str, i64, i64)]) -> Vec<Row> {
    let k = LAKH / 100;
    l.iter().map(|x| Row { name: x.0.into(), code: if format == Format::Div2 { x.2 } else { x.1 }.into(), cy: x.3 * k, py: x.4 * k }).collect()
}

const CAP: (&str, &str, &str) = ("Equity share capital", "CO_EL001", "IA_EL001");

fn parent(f: Format) -> Part {
    let rows = rows(
        f,
        &[
            (CAP.0, CAP.1, CAP.2, -100000, -100000),
            ("Retained earnings", "CO_EL007", "IA_EL006", -80000, -80000),
            ("Sales to S", "CO_PL001", "IA_PL001", -50000, 0),
            ("Sales", "CO_PL001", "IA_PL001", -100000, 0),
            ("Purchases", "CO_PL014", "IA_PL011", 111000, 0),
            ("Change in stock", "CO_PL020", "IA_PL013", -2000, 0),
            ("Current tax", "CO_PL058", "IA_PL042", 11000, 0),
            ("Stock-in-trade", "CO_AS031", "IA_AS038", 10000, 8000),
            ("Due from S", "CO_AS034", "IA_AS042", 12000, 0),
            ("Bank", "CO_AS036", "IA_AS047", 28000, 12000),
            ("Shares in S", "CO_AS016", "IA_AS021", 90000, 90000),
            ("Shares in F", "CO_AS016", "IA_AS021", 40000, 40000),
            ("Shares in A", "CO_AS017", "IA_AS021", 30000, 30000),
        ],
    );
    Part { id: 1, name: "P".into(), relation: Relation::Parent, country: "India".into(), rows, ..Part::default() }
}
fn child(id: i64, name: &str, rows: Vec<Row>) -> Part {
    let said = |t: &str| t.to_string();
    Part {
        id,
        name: name.into(),
        country: said("India"),
        control: said("Voting rights"),
        policy: said("none: the same policies"),
        acquired: said("31-03-2025"),
        invest: vec![format!("Shares in {name}")],
        share: said("80"),
        rows,
        ..Part::default()
    }
}
fn sub(f: Format) -> Part {
    let rows = rows(
        f,
        &[
            (CAP.0, CAP.1, CAP.2, -60000, -60000),
            ("Retained earnings", "CO_EL007", "IA_EL006", -40000, -40000),
            ("Sales", "CO_PL001", "IA_PL001", -120000, 0),
            ("Purchases from P", "CO_PL014", "IA_PL011", 50000, 0),
            ("Purchases", "CO_PL014", "IA_PL011", 48000, 0),
            ("Change in stock", "CO_PL020", "IA_PL013", -10000, 0),
            ("Depreciation", "CO_PL033", "IA_PL023", 5000, 0),
            ("Current tax", "CO_PL058", "IA_PL042", 7000, 0),
            ("Plant", "CO_AS004", "IA_AS003", 50000, 50000),
            ("Accumulated depreciation", "CO_AS046", "IA_AS008", -5000, 0),
            ("Stock-in-trade", "CO_AS031", "IA_AS038", 25000, 15000),
            ("Debtors", "CO_AS034", "IA_AS042", 20000, 0),
            ("Bank", "CO_AS036", "IA_AS047", 41500, 35000),
            ("Due to P", "CO_EL026", "IA_EL038", -11500, 0),
        ],
    );
    child(2, "S", rows)
}
fn abroad(f: Format) -> Part {
    let rows = rows(
        f,
        &[
            (CAP.0, CAP.1, CAP.2, -400, -400),
            ("Retained earnings", "CO_EL007", "IA_EL006", -100, -100),
            ("Sales", "CO_PL001", "IA_PL001", -800, 0),
            ("Office costs", "CO_PL049", "IA_PL031", 700, 0),
            ("Debtors", "CO_AS034", "IA_AS042", 250, 200),
            ("Bank", "CO_AS036", "IA_AS047", 350, 300),
        ],
    );
    let r = |t: &str| t.to_string();
    let rates = Rates { close: r("84"), close_last: r("80"), average: r("82"), date: r("80"), source: r("Central bank"), ..Rates::default() };
    Part { currency: "USD".into(), country: "Singapore".into(), share: "100".into(), rates, ..child(3, "F", rows) }
}
fn associate() -> Part {
    Part { relation: Relation::Associate, share: "30".into(), net: Some(800 * LAKH), profit: [Some(100 * LAKH), Some(0)], ..child(4, "A", vec![]) }
}
fn pairs() -> Vec<Pair> {
    let p = |id, kind: &str, a: &str, b: &str| Pair { id, kind: kind.into(), a: 1, a_ledger: a.into(), b: 2, b_ledger: b.into(), reason: "On its way".into(), ..Pair::default() };
    vec![p(1, "trade", "Sales to S", "Purchases from P"), p(2, "balance", "Due from S", "Due to P")]
}
fn gains(tax: &str) -> Vec<Gain> {
    vec![Gain { id: 1, title: "goods".into(), seller: 1, buyer: 2, ledger: "Stock-in-trade".into(), amount: [20 * LAKH, 0], before: 0, tax: tax.into(), open: false }]
}
/// The group year as the program makes it: one trial balance, the drafts posted, the difference on the head a person chose.
fn books(f: Format, o: &Outcome, year_end: i32) -> Books {
    let cheque = if f == Format::Div2 { "IA_AS049" } else { "CO_AS107" };
    let ledgers = o
        .sums
        .iter()
        .enumerate()
        .map(|(i, s)| Ledger {
            id: i as i64 + 1,
            name: s.name.clone(),
            code: if s.code.is_empty() { cheque.into() } else { s.code.clone() },
            category: None,
            flow: None,
            cy: s.cy,
            py: s.py,
            moves: Default::default(),
        })
        .collect();
    Books {
        company: "P".into(),
        format: f,
        year_end,
        unit: Unit::Lakh,
        ledgers,
        entries: o.entries.iter().enumerate().map(|(i, e)| Entry { no: i as i64 + 1, narration: e.narration.clone(), lines: e.lines.clone() }).collect(),
        reclass: o.flows.clone(),
        facts: [("layout".to_string(), "4.1".to_string())].into(),
        tolerance: 0,
        look: Default::default(),
        group: Some(Printed { parts: o.shown.clone(), left_out: vec![], segments: true }),
        signer: Default::default(),
        moves_note: String::new(),
    }
}
fn sound(o: &Outcome, b: &Books, p: &Pack) {
    assert!(o.needs.is_empty() && o.refused.is_empty(), "{:?} {:?}", o.needs, o.refused);
    for x in &o.proofs {
        assert!(x.ok, "{}: {}", x.label, x.says);
    }
    for c in checks::run(b, p).iter().filter(|c| !["unit", "cash_py", "equity_py"].contains(&c.id.as_str())) {
        assert!(c.ok, "{}: {}", c.label, c.result);
    }
    for n in &p.notes {
        for t in n.tables.iter().filter(|t| t.id.starts_with("group") && !t.id.starts_with("group-seg")) {
            // What only a person knows stays open; what the books give must tie.
            assert!(t.problem.is_none(), "{} {:?}", t.title, t.problem);
        }
    }
}
fn on(b: &Books, codes: &[&str]) -> [f64; 2] {
    let by = b.by_code();
    codes.iter().filter_map(|c| by.get(c)).fold([0.0; 2], |a, v| [a[0] + v[0] as f64 / LAKH as f64, a[1] + v[1] as f64 / LAKH as f64])
}

#[test]
fn the_answer_key_holds_in_both_divisions() {
    for f in [Format::Div1, Format::Div2] {
        let two = f == Format::Div2;
        let pick = |a: &'static str, b: &'static str| if two { b } else { a };
        let o = consolidate(f, 2026, &[parent(f), sub(f), abroad(f), associate()], &pairs(), &gains("25"));
        let b = books(f, &o, 2026);
        let p = build(&b);
        sound(&o, &b, &p);
        for (what, codes, want) in [
            ("goodwill", vec![pick("CO_GA001", "IA_AS014")], [100, 100]),
            ("plant", vec!["CO_AS004", "CO_AS046", "IA_AS003", "IA_AS008"], [450, 500]),
            ("associate", vec![pick("CO_GA002", "IA_GA001")], [330, 300]),
            ("stock", vec!["CO_AS031", "IA_AS038"], [330, 230]),
            ("receivables", vec!["CO_AS034", "IA_AS042"], [410, 160]),
            ("deferred tax", vec!["CO_AS021", "IA_AS030"], [if two { 5 } else { 0 }, 0]),
            ("cash", vec!["CO_AS036", "CO_AS107", "IA_AS047", "IA_AS049"], [994, 710]),
            ("investments", vec!["CO_AS016", "CO_AS017", "IA_AS021"], [0, 0]),
            ("payables", vec!["CO_EL026", "IA_EL038"], [0, 0]),
            ("capital", vec!["CO_EL001", "IA_EL001"], [-1000, -1000]),
            ("others", vec![pick("CO_GE002", "IA_GE001")], [-240, -200]),
        ] {
            assert_eq!(on(&b, &codes), want.map(|v| v as f64), "{f:?} {what}");
        }
        let d = |a: i64, b: i64| if two { b } else { a };
        for (key, want) in [
            ("bs.assets", d(2614, 2619)),
            ("pl.income", 2856),
            ("pl.expenses", 2114),
            ("pl.pbt", 772),
            ("pl.pat", d(592, 597)),
            ("pl.carried", d(552, 557)),
            ("cf.a", 271),
            ("cf.wc.receivables", -241),
            ("cf.wc.inventories", -100),
            ("cf.tax", -180),
            ("cf.b", 0),
            ("cf.c", 0),
            ("cf.fx", 13),
            ("cf.close", 994),
        ] {
            assert_eq!(p.cy(key), want * LAKH, "{f:?} {key} {}", p.cy(key) as f64 / LAKH as f64);
        }
        assert_eq!(p.py("bs.assets"), Some(2000 * LAKH));
        if two {
            for (key, want) in [("oci.total", 22), ("tci.owners", 579), ("tci.nci", 40), ("oci.tci", 619)] {
                assert_eq!(p.cy(key), want * LAKH, "{key}");
            }
        } else {
            assert_eq!(on(&b, &["CO_GE001"]), [-22.0, 0.0]);
        }
        let net: Vec<i64> = o.shown.iter().map(|s| s.net[0] / LAKH).collect();
        let profit: Vec<i64> = o.shown.iter().map(|s| s.profit[0] / LAKH).collect();
        assert_eq!((net, profit), (vec![2100, 960, 504, 330], vec![300, 160, 82, 30]));
        // The owners' profit is measured on the owners' equity. Capital holds the share of others and no goodwill.
        let ratio = |k: &str| p.cy(&format!("t.ratios.{k}.0")) / LAKH;
        assert_eq!((ratio("own"), ratio("ebit"), ratio("employed")), (d(552, 557), 772, d(2514, 2519)));
        assert_eq!(ratio(if two { "owners" } else { "equity" }), d(2374, 2379), "{f:?}");
        if !two {
            // This parent booked no closing stock last year, so all of it came with those who joined that day.
            assert_eq!([p.cy("t.stock-joined.charged.1") / LAKH, p.cy("t.stock-joined.shown.1") / LAKH], [0, 230]);
        }
        let cell = |k: &str| p.cy(&format!("t.group-net.{k}")) / LAKH;
        assert_eq!((cell("nci.net"), cell("off.net"), cell("nci.profit"), cell("off.profit")), (240, d(-1520, -1515), 40, d(-20, -15)));
    }
}

/// The key without pairs, gains or the other entities: the parent and one subsidiary.
fn pair_up(f: Format, s: Part) -> (Outcome, Books, Pack) {
    let mut p = parent(f);
    // Only the investment in S; the rest of the parent's money is in the bank.
    p.rows.retain(|r| !["Shares in F", "Shares in A"].contains(&r.name.as_str()));
    let bank = p.rows.iter_mut().find(|r| r.name == "Bank").unwrap();
    (bank.cy, bank.py) = (bank.cy + 700 * LAKH, bank.py + 700 * LAKH);
    let o = consolidate(f, 2026, &[p, s], &pairs(), &[]);
    let b = books(f, &o, 2026);
    let p = build(&b);
    (o, b, p)
}
fn change(p: &mut Part, name: &str, cy: i64, py: i64) {
    let r = p.rows.iter_mut().find(|r| r.name == name).unwrap();
    (r.cy, r.py) = (r.cy + cy * LAKH, r.py + py * LAKH);
}

#[test]
fn a_profit_of_the_subsidiary_is_shared_with_the_others() {
    for f in [Format::Div1, Format::Div2] {
        // S sells to P: the 20 still inside comes off the profit of S, so others bear a fifth of it.
        let (nci, y) = if f == Format::Div2 { ("IA_GE001", 5) } else { ("CO_GE002", 0) };
        let g = vec![Gain { seller: 2, buyer: 1, ..gains("25").remove(0) }];
        let o = consolidate(f, 2026, &[parent(f), sub(f), abroad(f), associate()], &pairs(), &g);
        let b = books(f, &o, 2026);
        sound(&o, &b, &build(&b));
        assert_eq!(on(&b, &[nci])[0], -(240.0 - 0.2 * (20 - y) as f64));
    }
}

#[test]
fn a_gain_on_a_machine_comes_back_through_depreciation() {
    let f = Format::Div1;
    let g = vec![Gain { ledger: "Plant".into(), amount: [30 * LAKH, 40 * LAKH], before: 40 * LAKH, ..gains("").remove(0) }];
    let o = consolidate(f, 2026, &[parent(f), sub(f), abroad(f), associate()], &pairs(), &g);
    let e = o.entries.iter().find(|e| e.key == "gain:1").unwrap();
    let v = |n: &str| e.lines.iter().find(|l| l.name == n).map(|l| (l.cy / LAKH, l.py / LAKH));
    assert_eq!((v("Depreciation on profit within the group"), v("Retained earnings"), v("Plant")), (Some((-10, 0)), Some((40, 40)), Some((-30, -40))));
}

#[test]
fn an_investment_below_net_assets_gives_a_capital_reserve() {
    for (f, code) in [(Format::Div1, "CO_EL003"), (Format::Div2, "IA_EL004")] {
        let (s, mut p) = (sub(f), parent(f));
        change(&mut p, "Shares in S", -200, -200);
        change(&mut p, "Bank", 200, 200);
        let o = consolidate(f, 2026, &[p, s, abroad(f), associate()], &pairs(), &[]);
        let b = books(f, &o, 2026);
        sound(&o, &b, &build(&b));
        assert_eq!(on(&b, &[code]), [-100.0, -100.0]);
    }
}

#[test]
fn losses_beyond_the_interest_of_others() {
    // S loses 1,300 more than its capital: others would be at 200 - 260 = -60.
    for f in [Format::Div1, Format::Div2] {
        let mut s = sub(f);
        change(&mut s, "Purchases", 1500, 0);
        change(&mut s, "Bank", -1500, 0);
        let (o, b, p) = pair_up(f, s);
        sound(&o, &b, &p);
        let two = f == Format::Div2;
        assert_eq!(on(&b, &[if two { "IA_GE001" } else { "CO_GE002" }])[0], if two { 60.0 } else { 0.0 });
        assert_eq!(p.cy("pl.carried"), (300 - 1300 + if two { 260 } else { 200 }) * LAKH);
    }
}

#[test]
fn a_business_bought_in_the_year() {
    // S joins on 30-09-2025. Until then it sold 500 for 400 of purchases and 20 of depreciation, all through the bank.
    for f in [Format::Div1, Format::Div2] {
        let mut s = sub(f);
        s.acquired = "30-09-2025".into();
        let mut at = sub(f).rows;
        at.iter_mut().for_each(|r| r.cy = r.py);
        for (n, v) in [("Sales", -500), ("Purchases", 400), ("Depreciation", 20), ("Accumulated depreciation", -20), ("Bank", 100)] {
            at.iter_mut().find(|r| r.name == n).unwrap().cy += v * LAKH;
        }
        s.at = at;
        let mut p = parent(f);
        p.rows.retain(|r| !["Shares in F", "Shares in A"].contains(&r.name.as_str()));
        for (n, cy, py) in [("Bank", 700, 1600), ("Shares in S", 0, -900)] {
            change(&mut p, n, cy, py);
        }
        let o = consolidate(f, 2026, &[p, s], &pairs(), &[]);
        let b = books(f, &o, 2026);
        let k = build(&b);
        sound(&o, &b, &k);
        let two = f == Format::Div2;
        // Net assets then: 1,000 + 80. Others 216, goodwill 900 + 216 - 1,080 = 36. Profit since: 200 - 80 = 120.
        assert_eq!(on(&b, &[if two { "IA_AS014" } else { "CO_GA001" }]), [36.0, 0.0]);
        assert_eq!(on(&b, &[if two { "IA_GE001" } else { "CO_GE002" }]), [-240.0, 0.0]);
        assert_eq!((k.cy("pl.pat"), k.cy("pl.carried")), (420 * LAKH, 396 * LAKH));
        // Paid 900, and 450 of cash came with the business.
        assert_eq!((k.cy("cf.inv.acquisitions"), k.cy("cf.inv.ppe"), k.cy("cf.fin.nci")), (-450 * LAKH, 0, 0), "{f:?}");
        assert_eq!(k.py("bs.assets"), Some(1800 * LAKH));
    }
}

/// The books of the next year: closing balances brought forward, results in the surplus, one sale and a dividend.
fn next(p: &Part, sale: i64, paid: i64) -> Part {
    let surplus = p.rows.iter().position(|r| r.name == "Retained earnings").unwrap();
    let mut rows: Vec<Row> = p.rows.iter().map(|r| Row { py: r.cy, cy: if r.code.contains("_PL") { 0 } else { r.cy }, ..r.clone() }).collect();
    let result: i64 = p.rows.iter().filter(|r| r.code.contains("_PL")).map(|r| r.cy).sum();
    rows[surplus].cy += result;
    rows.iter_mut().find(|r| r.name == "Sales").unwrap().cy = -sale;
    rows.iter_mut().find(|r| r.name == "Bank").unwrap().cy += sale - paid;
    if paid != 0 {
        rows.push(Row { name: "Dividend paid".into(), code: rows[surplus].code.clone(), cy: paid, py: 0 });
    }
    Part { rows, ..p.clone() }
}

#[test]
fn the_second_year_starts_where_the_first_ended() {
    for f in [Format::Div1, Format::Div2] {
        let two = f == Format::Div2;
        let first = consolidate(f, 2026, &[parent(f), sub(f), abroad(f), associate()], &pairs(), &gains("25"));
        let was = books(f, &first, 2026);
        // S pays 100, of which P takes 80 as income; A earns 50 and pays P 6; F earns 2 lakh dollars.
        let mut p = next(&parent(f), 100 * LAKH, 0);
        let income = if two { "IA_PL005" } else { "CO_PL006" };
        p.rows.push(Row { name: "Dividend from S".into(), code: income.into(), cy: -80 * LAKH, py: 0 });
        p.rows.push(Row { name: "Dividend from A".into(), code: income.into(), cy: -6 * LAKH, py: 0 });
        change(&mut p, "Bank", 86, 0);
        let s = next(&sub(f), 300 * LAKH, 100 * LAKH);
        let mut a = next(&abroad(f), 2 * LAKH, 0);
        // The first year worked out what was bought; the second is told.
        let bought = |id: i64| first.bought.iter().find(|b| b.0 == id).unwrap().1.clone();
        let s = Part { equity: bought(2), ..s };
        a.equity = bought(3);
        a.rates = Rates { close: "90".into(), close_last: "84".into(), average: "87".into(), average_last: "82".into(), ..a.rates };
        let other = Part { profit: [Some(50 * LAKH), Some(100 * LAKH)], received: [6 * LAKH, 0], received_in: "Dividend from A".into(), ..associate() };
        let mut two_sides = pairs();
        two_sides.push(Pair { id: 3, kind: "dividend".into(), a: 1, a_ledger: "Dividend from S".into(), b: 2, b_ledger: "Dividend paid".into(), ..Pair::default() });
        let g = vec![Gain { amount: [0, 20 * LAKH], ..gains("25").remove(0) }];
        let o = consolidate(f, 2027, &[p, s, a, other], &two_sides, &g);
        let b = books(f, &o, 2027);
        let k = build(&b);
        sound(&o, &b, &k);
        // Last year's column is last year's group, statement by statement.
        let before = build(&was);
        for l in before.bs.lines.iter().chain(&before.pl.lines).chain(&before.oci.lines).filter(|l| l.cy.is_some() && l.cy != Some(0)) {
            assert_eq!(k.py(&l.key), l.cy, "{f:?} {}", l.key);
        }
        // Others: 240 + 60 - 20. Associate: 330 + 15 - 6.
        assert_eq!(on(&b, &[if two { "IA_GE001" } else { "CO_GE002" }])[0], -280.0);
        assert_eq!(on(&b, &[if two { "IA_GA001" } else { "CO_GA002" }])[0], 339.0);
        // P 100, S 300, F 174, A 15, and the 20 sold on at last, less tax.
        assert_eq!(k.cy("pl.pat"), (609 - if two { 5 } else { 0 }) * LAKH);
        assert_eq!((k.cy("cf.fin.nci"), k.cy("cf.inv.interest"), k.cy("cf.fin.dividends")), (-20 * LAKH, 6 * LAKH, 0));
        // 294 at 84 is 3.5; it becomes 5.5 at 90, with 2 earned at 87.
        assert_eq!(k.cy("cf.fx"), (495 - 294 - 174) * LAKH);
    }
}

#[test]
fn what_is_missing_is_listed_and_what_cannot_be_done_is_refused() {
    let f = Format::Div2;
    let bare = Part { id: 9, name: "X".into(), rows: sub(f).rows, currency: "EUR".into(), ..Part::default() };
    let o = consolidate(f, 2026, &[parent(f), bare], &[], &[]);
    let asked: Vec<&str> = o.needs.iter().map(|n| n.field).collect();
    for x in ["share", "control", "country", "acquired", "close", "source", "policy", "invest"] {
        assert!(asked.contains(&x), "{x}: {asked:?}");
    }
    let s = Part { share_last: "60".into(), year_end: "30-09-2025".into(), ..sub(f) };
    assert_eq!(consolidate(f, 2026, &[parent(f), s], &[], &[]).refused.len(), 2);
    let s = Part { year_end: "31-12-2025".into(), ..sub(f) };
    let o = consolidate(f, 2026, &[parent(f), s], &[], &[]);
    assert!(o.refused.is_empty() && o.needs.iter().any(|n| n.field == "events"));
}

#[test]
fn random_groups_balance_and_tie_to_cash() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |most: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % most) as i64
    };
    for case in 0..300 {
        let f = if case % 2 == 0 { Format::Div1 } else { Format::Div2 };
        let mut parts = vec![parent(f), sub(f), abroad(f), associate()];
        for p in parts.iter_mut().take(3).skip(1) {
            let last = p.rows.len() - 1;
            for i in 1..last {
                let (a, b) = (next(9_999_999_999), if p.rows[i].code.contains("_PL") { 0 } else { next(9_999_999_999) });
                let to = p.rows.iter().position(|r| r.name == "Bank").unwrap();
                if i != to {
                    p.rows[i].cy += a;
                    p.rows[to].cy -= a;
                    p.rows[i].py += b;
                    p.rows[to].py -= b;
                }
            }
            p.share = format!("{}.{}", 51 + next(48), next(100));
        }
        let mut money = || format!("{}.{:04}", 1 + next(150), next(10_000));
        let r = &mut parts[2].rates;
        (r.close, r.average, r.close_last) = (money(), money(), money());
        r.date = r.close_last.clone();
        let o = consolidate(f, 2026, &parts, &pairs(), &gains("25.168"));
        let b = books(f, &o, 2026);
        assert_eq!(b.difference(), [0, 0]);
        sound(&o, &b, &build(&b));
    }
}

#[test]
fn segments_lead_to_the_figures_of_the_group() {
    for f in [Format::Div1, Format::Div2] {
        let o = consolidate(f, 2026, &[parent(f), sub(f), abroad(f), associate()], &pairs(), &gains("25"));
        let mut b = books(f, &o, 2026);
        let row = |name: &str, v: [i64; 5]| format!("{name}|{}", v.map(|x| (x * LAKH).to_string()).join("|"));
        let seg = |last: i64| [row("Goods", [2200, 500, 700, 1900, 0]), row("Services", [last, 0, 82, 504, 0])].join("\n");
        let table = |b: &Books| build(b).notes.iter().flat_map(|n| n.tables.clone()).find(|t| t.id == "group-seg").unwrap();
        b.facts.insert("list.group-seg".into(), seg(656));
        assert!(table(&b).problem.is_none(), "{:?}", table(&b).problem);
        let p = build(&b);
        for (col, key) in [(0, "pl.income"), (2, "pl.pbt"), (3, "bs.assets")] {
            assert_eq!(p.cy(&format!("t.group-seg.all.{col}")), p.cy(key), "{key}");
            let of = |r: &str| p.cy(&format!("t.group-seg.{r}.{col}"));
            assert_eq!(of("0") + of("1") + of("rest"), p.cy(key), "{key}");
        }
        // Revenue that is not the group's is refused; the rest is shown as not allocated.
        b.facts.insert("list.group-seg".into(), seg(600));
        assert!(table(&b).problem.is_some());
    }
    // A small and medium-sized company need not give them under AS 17.
    let o = consolidate(Format::Div1, 2026, &[parent(Format::Div1), sub(Format::Div1), abroad(Format::Div1), associate()], &pairs(), &gains(""));
    let mut b = books(Format::Div1, &o, 2026);
    b.group.as_mut().unwrap().segments = false;
    assert!(build(&b).notes.iter().flat_map(|n| &n.tables).all(|t| !t.id.starts_with("group-seg")));
}

/// AS 21, paragraph 13: goodwill rests on the equity in the books on the day of the investment.
#[test]
fn division_one_measures_goodwill_on_the_equity_in_the_books() {
    for (f, adds) in [(Format::Div1, 0), (Format::Div2, 80)] {
        let mut s = sub(f);
        s.fair = vec![("Land".into(), if f == Format::Div2 { "IA_AS001" } else { "CO_AS001" }.into(), 100 * LAKH)];
        let (o, b, _) = pair_up(f, s);
        assert!(o.refused.is_empty(), "{:?}", o.refused);
        let head = if f == Format::Div2 { "IA_AS014" } else { "CO_GA001" };
        let plain = pair_up(f, sub(f));
        assert_eq!(on(&plain.1, &[head])[0] - on(&b, &[head])[0], f64::from(adds), "{f:?}");
    }
}
