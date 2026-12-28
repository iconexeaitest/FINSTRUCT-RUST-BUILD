//! The workings against the user's sample company: every schedule there was worked out by hand in its workbook.
use finstruct_engine::workings::{builtin, entry, offer, work, Data, Env, Spec, Step};
use finstruct_engine::*;
use std::collections::BTreeMap;

fn spec(id: &str) -> &'static Spec {
    builtin().iter().find(|s| s.id == id).unwrap()
}
fn data(asks: &[(&str, &str)], table: &str, rows: &[&[(&str, &str)]]) -> Data {
    let map = |x: &[(&str, &str)]| x.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<BTreeMap<_, _>>();
    Data { asks: map(asks), rows: [(table.to_string(), rows.iter().map(|r| map(r)).collect())].into(), ..Default::default() }
}
fn books(l: &[(&str, &str, i64)]) -> Books {
    Books {
        company: "Test".into(),
        format: Format::Div2,
        year_end: 2026,
        unit: Unit::Lakh,
        ledgers: l
            .iter()
            .enumerate()
            .map(|(i, (n, c, v))| Ledger { id: i as i64, name: n.to_string(), code: c.to_string(), category: None, flow: None, cy: v * 100, py: 0, moves: Default::default() })
            .collect(),
        entries: vec![],
        reclass: vec![],
        facts: Default::default(),
        tolerance: 0,
        look: Default::default(),
        group: None,
        signer: Default::default(),
        moves_note: String::new(),
    }
}
fn env(b: &Books) -> Env<'_> {
    Env { books: Some(b), year_end: b.year_end, format: b.format, ..Default::default() }
}
fn steps(id: &str, d: &Data, b: &Books, others: &[(&str, i64)]) -> Vec<Step> {
    let mut e = env(b);
    e.others = others.iter().map(|(k, v)| (k.to_string(), i128::from(*v) * calc::ONE)).collect();
    let w = work(spec(id), d, &e);
    assert!(w.problems.is_empty(), "{id}: {:?}", w.problems);
    entry(&w, b, d, &[]).unwrap()
}
fn step(s: &[Step], name: &str) -> i64 {
    s.iter().find(|x| x.name == name).unwrap_or_else(|| panic!("{name} not in {s:?}")).step / 100
}

#[test]
fn every_built_in_page_is_sound() {
    for s in builtin() {
        assert_eq!(s.check(), Vec::<String>::new(), "{}", s.id);
    }
}

#[test]
fn a_register_gives_the_charge_and_the_step_from_the_books() {
    let b = books(&[("Buildings", "IA_AS002", 16_000_000), ("Dep on buildings", "IA_AS008", -1_600_000), ("Depreciation", "IA_PL023", 0), ("Capital", "IA_EL001", -14_400_000)]);
    let row: &[(&str, &str)] =
        &[("name", "Buildings"), ("cost_ledger", "Buildings"), ("dep_ledger", "Dep on buildings"), ("open_cost", "1,60,00,000"), ("open_dep", "16,00,000"), ("own_rate", "2.5")];
    let d = data(&[("expense", "Depreciation")], "register", &[row]);
    let s = steps("fa", &d, &b, &[]);
    assert_eq!((step(&s, "Depreciation"), step(&s, "Dep on buildings")), (400_000, -400_000));
    // The same page on books that already carry the charge asks for nothing.
    let done =
        books(&[("Buildings", "IA_AS002", 16_000_000), ("Dep on buildings", "IA_AS008", -2_000_000), ("Depreciation", "IA_PL023", 400_000), ("Capital", "IA_EL001", -14_400_000)]);
    assert!(steps("fa", &d, &done, &[]).iter().all(|x| x.step == 0));
    // An opening balance that differs from the register is said, not hidden in another ledger.
    let off = books(&[("Buildings", "IA_AS002", 16_000_000), ("Dep on buildings", "IA_AS008", -1_500_000), ("Depreciation", "IA_PL023", 0), ("Capital", "IA_EL001", -14_500_000)]);
    let w = work(spec("fa"), &d, &env(&off));
    assert!(entry(&w, &off, &d, &[]).unwrap_err()[0].contains("1,00,000.00"));
}

#[test]
fn additions_and_sales_count_by_the_day() {
    let b =
        books(&[("Plant", "IA_AS003", 1_600_000), ("Dep", "IA_AS008", -500_000), ("Depreciation", "IA_PL023", 0), ("Gain", "IA_PL007", 0), ("Capital", "IA_EL001", -1_100_000)]);
    // 10,00,000 old, 2,00,000 of it sold on 30-09 for 1,00,000 (credited to the ledger), 8,00,000 added on 01-10.
    let row: &[(&str, &str)] = &[
        ("name", "Plant"),
        ("cost_ledger", "Plant"),
        ("dep_ledger", "Dep"),
        ("open_cost", "1000000"),
        ("open_dep", "500000"),
        ("add", "800000"),
        ("add_date", "01-10-2025"),
        ("sale", "200000"),
        ("sale_dep", "100000"),
        ("sale_date", "30-09-2025"),
        ("price", "200000"),
        ("residual", "0"),
        ("own_rate", "10"),
    ];
    let d = data(&[("expense", "Depreciation"), ("gain", "Gain")], "register", &[row]);
    let s = steps("fa", &d, &b, &[]);
    // 80,000 on what stayed, 8,00,000 x 10% x 182/365 = 39,890 and 2,00,000 x 10% x 183/365 = 10,027.
    assert_eq!(step(&s, "Depreciation"), 80_000 + 39_890 + 10_027);
    assert_eq!(step(&s, "Gain"), 200_000 - 110_027 - 200_000);
    assert_eq!(s.iter().map(|x| x.step).sum::<i64>(), 0);
}

#[test]
fn a_lease_of_three_years() {
    let b = books(&[("Rent", "IA_PL028", 3_993_000), ("Bank", "IA_AS047", -3_993_000)]);
    let asks = [
        ("rou", "ROU|IA_AS009"),
        ("rou_dep", "ROU dep|IA_AS010"),
        ("long", "LL|IA_EL022"),
        ("short", "LL current|IA_EL036"),
        ("interest", "Lease interest|IA_PL020"),
        ("dep", "ROU charge|IA_PL024"),
        ("rent", "Rent"),
    ];
    let row: &[(&str, &str)] = &[("name", "Factory"), ("start", "01-04-2025"), ("term", "36"), ("pay", "39,93,000"), ("often", "1"), ("rate", "10")];
    let d = data(&asks, "leases", &[row]);
    let s = steps("lease", &d, &b, &[]);
    for (n, v) in
        [("ROU", 9_930_000), ("ROU dep", -3_310_000), ("LL", -3_630_000), ("LL current", -3_300_000), ("Lease interest", 993_000), ("ROU charge", 3_310_000), ("Rent", -3_993_000)]
    {
        assert_eq!(step(&s, n), v, "{n}");
    }
    // The second year of the same lease.
    let mut e = env(&b);
    e.year_end = 2027;
    let w = work(spec("lease"), &d, &e);
    let of = |k: &str| w.tables[0].rows[0][k].val.paise() / 100;
    assert_eq!((of("open"), of("interest_y"), of("close"), of("later"), of("dep_y"), of("dep_all")), (6_930_000, 693_000, 3_630_000, 0, 3_310_000, 6_620_000));
}

#[test]
fn monthly_rent_in_advance_starts_in_the_middle_of_a_year() {
    let b = books(&[("Rent", "IA_PL028", 0)]);
    let row: &[(&str, &str)] = &[("name", "Office"), ("start", "01-10-2025"), ("term", "24"), ("pay", "10000"), ("often", "12"), ("when", "In advance"), ("rate", "12")];
    let w = work(spec("lease"), &data(&[], "leases", &[row]), &env(&b));
    let of = |k: &str| w.tables[0].rows[0][k].val.paise() / 100;
    // Annuity due, 1% a month: 24 payments are worth 2,14,558 and the 18 left 1,65,623.
    assert_eq!((of("first"), of("close"), of("paid"), of("open")), (214_558, 165_623, 60_000, 0));
    assert_eq!(of("interest_y"), 165_623 + 60_000 - 214_558);
    assert_eq!(of("dep_y"), 53_640, "six of 24 months: {}", of("dep_y"));
}

#[test]
fn current_and_deferred_tax_of_the_sample_company() {
    let rows: &[(&str, &str, i64)] = &[
        ("PPE", "IA_AS003", 31_200_000),
        ("ROU", "IA_AS009", 6_620_000),
        ("Lease", "IA_EL022", -6_930_000),
        ("Funds", "IA_AS040", 5_400_000),
        ("NRV", "IA_AS037", -300_000),
        ("ECL", "IA_AS045", -1_100_000),
        ("Loan", "IA_EL017", -19_700_000),
        ("Gratuity", "IA_EL027", -3_300_000),
        ("Leave", "IA_EL027", -800_000),
        ("Warranty", "IA_EL028", -900_000),
        ("Land", "IA_AS001", 24_000_000),
        ("Shares", "IA_AS022", 6_800_000),
        ("DTL", "IA_EL029", -1_600_000),
        ("DT expense", "IA_PL043", 0),
        ("OCI tax", "IA_OC005", 0),
        ("OCI tax 2", "IA_OC005", 0),
        ("Tax", "IA_PL042", 0),
        ("Provision", "IA_EL050", 0),
    ];
    let b = books(rows);
    let d = data(
        &[("rate", "25"), ("expense", "Tax"), ("provision", "Provision")],
        "rows",
        &[
            &[("name", "Options"), ("amount", "10,00,000")],
            &[("name", "Depreciation and impairment"), ("amount", "=fa.charge + 1200000")],
            &[("name", "Lease charges"), ("amount", "43,03,000")],
            &[("name", "Provisions"), ("amount", "23,80,000")],
            &[("name", "Grant"), ("side", "Less"), ("amount", "3,00,000")],
            &[("name", "Tax depreciation"), ("side", "Less"), ("amount", "38,00,000")],
            &[("name", "Rent paid and others"), ("side", "Less"), ("amount", "47,93,000")],
        ],
    );
    let s = steps("tax", &d, &b, &[("books.pbt", 8_560_000), ("fa.charge", 3_600_000)]);
    assert_eq!((step(&s, "Tax"), step(&s, "Provision")), (3_037_500, -3_037_500));

    let row = |name: &'static str, base: &'static str, open: &'static str, oci: &'static str, ledger: &'static str| {
        vec![("name", name), ("items", name), ("base", base), ("open_dt", open), ("oci", oci), ("oci_ledger", ledger)]
    };
    let list = [
        row("PPE", "2,19,00,000", "25,75,000", "", ""),
        row("ROU", "0", "0", "", ""),
        row("Lease", "0", "0", "", ""),
        row("Funds", "50,00,000", "0", "", ""),
        row("NRV", "0", "0", "", ""),
        row("ECL", "0", "-1,00,000", "", ""),
        row("Loan", "-2,00,00,000", "0", "", ""),
        row("Gratuity", "0", "-6,00,000", "-55,000", "OCI tax 2"),
        row("Leave", "0", "-1,50,000", "", ""),
        row("Warranty", "0", "-1,25,000", "", ""),
        row("Land", "2,00,00,000", "0", "10,00,000", "OCI tax"),
        row("Shares", "60,00,000", "0", "2,00,000", "OCI tax"),
    ];
    let list: Vec<&[(&str, &str)]> = list.iter().map(|r| r.as_slice()).collect();
    let d = data(&[("rate", "25"), ("liability", "DTL"), ("expense", "DT expense")], "rows", &list);
    let s = steps("dtax", &d, &b, &[]);
    for (n, v) in [("DTL", -422_500), ("OCI tax", 1_200_000), ("OCI tax 2", -55_000), ("DT expense", -722_500)] {
        assert_eq!(step(&s, n), v, "{n}");
    }
    assert_eq!(s.iter().find(|x| x.name == "DTL").unwrap().after, -202_250_000);
}

#[test]
fn the_other_schedules_of_the_sample_company() {
    let b = books(&[
        ("Gratuity", "IA_EL027", -2_400_000),
        ("Gratuity cost", "IA_PL016", 0),
        ("ECL", "IA_AS045", -400_000),
        ("ECL cost", "IA_PL036", 0),
        ("Grant", "IA_EL030", -1_500_000),
        ("Income", "IA_PL009", 0),
    ]);
    let d = data(
        &[],
        "rows",
        &[&[
            ("name", "Gratuity"),
            ("long", "Gratuity"),
            ("short", "Gratuity current|IA_EL048"),
            ("expense", "Gratuity cost"),
            ("oci", "Remeasurement|IA_OC001"),
            ("open", "24,00,000"),
            ("service", "5,00,000"),
            ("interest", "1,80,000"),
            ("actuarial", "2,20,000"),
            ("soon", "3,00,000"),
        ]],
    );
    let s = steps("benefits", &d, &b, &[]);
    for (n, v) in [("Gratuity", -600_000), ("Gratuity current", -300_000), ("Remeasurement", 220_000), ("Gratuity cost", 680_000)] {
        assert_eq!(step(&s, n), v, "{n}");
    }
    let d = data(&[("allowance", "ECL"), ("expense", "ECL cost")], "ages", &[&[("name", "All"), ("gross", "2,20,00,000"), ("rate", "5")]]);
    assert_eq!(step(&steps("ecl", &d, &b, &[]), "ECL cost"), 700_000);
    let d = data(&[("long", "Grant"), ("short", "Grant current|IA_EL047"), ("income", "Income")], "rows", &[&[("name", "Capital subsidy"), ("open", "15,00,000"), ("years", "5")]]);
    let s = steps("grants", &d, &b, &[]);
    assert_eq!((step(&s, "Grant"), step(&s, "Grant current"), step(&s, "Income")), (600_000, -300_000, -300_000));
}

#[test]
fn partners_and_late_payments() {
    let b = Books { format: Format::Part, ..books(&[]) };
    let mut e = env(&b);
    e.others = [("books.pbt".to_string(), 500_000 * calc::ONE)].into();
    let d = data(&[], "rows", &[&[("name", "A"), ("pay", "9,00,000"), ("capital", "10,00,000"), ("interest", "1,50,000"), ("rate", "15")]]);
    let w = work(spec("partners"), &d, &e);
    let of = |k: &str| w.figures[k].val.paise() / 100;
    // 5,00,000 + 9,00,000 + 1,50,000 - 1,20,000 = 14,30,000; 5,40,000 + 60% of 8,30,000 = 10,38,000.
    assert_eq!((of("book_profit"), of("limit"), of("allowed"), of("back")), (1_430_000, 1_038_000, 900_000, 30_000));
    e.others.insert("books.pbt".into(), -2_000_000 * calc::ONE);
    let w = work(spec("partners"), &d, &e);
    assert_eq!(w.figures["limit"].val.paise(), 30_000_000);
    let d = data(
        &[("bank_rate", "6"), ("expense", "x|IA_PL021"), ("payable", "y|IA_EL044")],
        "bills",
        &[&[("name", "S"), ("amount", "1,00,000"), ("due", "30-09-2025"), ("paid", "30-11-2025")]],
    );
    let w = work(spec("msme"), &d, &env(&b));
    // Two whole months at 1.5 per cent a month, compounded, and the odd part of a day.
    assert!((3_022..3_080).contains(&(w.figures["interest"].val.paise() / 100)), "{:?}", w.figures);
}

#[test]
fn the_other_workings_feed_the_tax_working() {
    let b = books(&[]);
    let d = data(&[], "blocks", &[&[("name", "Plant"), ("rate", "15"), ("open", "10,00,000"), ("add_full", "2,00,000"), ("add_half", "1,00,000"), ("sale", "50,000")]]);
    let w = work(spec("itdep"), &d, &env(&b));
    assert_eq!(w.figures["charge"].text, "1,80,000.00");
    let mut o = BTreeMap::new();
    offer(spec("itdep"), &w, &mut o);
    assert_eq!(o["itdep.charge"], 180_000 * calc::ONE);
    let next = workings::carry(spec("itdep"), &d, &w);
    assert_eq!(next.rows["blocks"][0]["open"], "1070000.00");
    assert_eq!(next.rows["blocks"][0].get("sale"), None);
}
