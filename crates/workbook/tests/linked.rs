//! The workbook must equal the engine after recalculation, here and in LibreOffice.
use calamine::{Data, Reader};
use finstruct_engine::{build, tb, Books, Entry, EntryLine, Format, Ledger, Unit};
use std::collections::BTreeMap;

fn books(file: &str, unit: Unit, facts: &[(&str, &str)]) -> Books {
    let path = format!("{}/../../tests/data/{file}", env!("CARGO_MANIFEST_DIR"));
    let t = tb::read(&std::fs::read(path).unwrap(), file).unwrap();
    let ledgers = t
        .rows
        .into_iter()
        .enumerate()
        .map(|(i, r)| Ledger { id: i as i64 + 1, name: r.name, code: r.code.unwrap(), category: None, flow: None, cy: r.cy, py: r.py, moves: Default::default() })
        .collect();
    let facts: BTreeMap<String, String> = facts.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    Books {
        company: "Test & Co <Limited>".into(),
        format: Default::default(),
        year_end: 2026,
        unit,
        ledgers,
        entries: vec![],
        reclass: vec![],
        facts,
        tolerance: 0,
        look: Default::default(),
        group: None,
        signer: Default::default(),
        moves_note: String::new(),
    }
}

fn meridian() -> Books {
    let mut b = books("meridian.csv", Unit::Lakh, &[("eps.shares.cy", "10000000"), ("eps.shares.py", "10000000"), ("note.contingent", "Nil")]);
    b.ledgers[0].name = "=1+1 Equity".into();
    // A person moved two ledgers to another cash flow class, one of them with an entry on it.
    let debtor = b.ledgers.iter().position(|l| l.code == "IA_AS042").unwrap();
    b.ledgers[debtor].flow = Some("cf.inv.loans".into());
    b.ledgers.iter_mut().find(|l| l.code == "IA_PL019").unwrap().flow = Some("cf.pbt".into());
    let debtor = b.ledgers[debtor].name.clone();
    b.entries.push(Entry {
        no: 1,
        narration: "Customer advances shown as a liability".into(),
        lines: vec![
            EntryLine { name: debtor, code: "IA_AS042".into(), cy: 200_000_000, py: 150_000_000 },
            EntryLine { name: "Advances".into(), code: "IA_EL046".into(), cy: -200_000_000, py: -150_000_000 },
        ],
    });
    // Interest accrued on a ledger whose Ind AS 118 category a person changed, and a cost on a new ledger.
    let income = b.ledgers.iter_mut().find(|l| l.code == "IA_PL004").unwrap();
    income.category = Some(finstruct_engine::Category::Operating);
    let income = income.name.clone();
    b.entries.push(Entry {
        no: 2,
        narration: "Year-end interest".into(),
        lines: vec![
            EntryLine { name: income, code: "IA_PL004".into(), cy: -5_000_000, py: 0 },
            EntryLine { name: "Interest accrued and due".into(), code: "IA_PL019".into(), cy: 5_000_000, py: 0 },
        ],
    });
    b
}

#[test]
fn every_statement_cell_equals_the_engine() {
    // One with every cell of every note table entered, so that each formula has a figure to be compared with.
    let mut full = books(
        "birlanu_fy26.csv",
        Unit::Lakh,
        &[
            ("list.holders", "A Holder|700|600\nB Holder|0|50"),
            ("list.promoters", "A Promoter|700|600\nSold|0|600\nNew|50|0"),
            ("list.dtl", "Depreciation|900|50|0"),
            ("dividend.cy", "500"),
        ],
    );
    for (n, f) in build(&full).notes.iter().flat_map(|n| &n.tables).flat_map(|t| t.figures()).enumerate() {
        if let Some(k) = f.4 {
            full.facts.insert(k.clone(), (n as i64 * 137_351 - 90_000).to_string());
        }
    }
    for b in [meridian(), books("indian_terrain_fy26.csv", Unit::Crore, &[]), full] {
        let p = build(&b);
        let x = finstruct_workbook::export_with(&b, &p, true, &[]).unwrap();
        assert!(x.differences.is_empty(), "{:#?}", x.differences);
        assert!(x.compared > 300, "{}", x.compared);
        println!("{} cells compared, {} KB", x.compared, x.bytes.len() / 1024);
    }
}

#[test]
fn every_format_outside_ind_as_equals_the_engine() {
    for (format, id) in [(Format::Llp, "llp"), (Format::Prop, "prop"), (Format::Part, "part"), (Format::Aop, "aop"), (Format::Npo, "npo"), (Format::Div1, "div1")] {
        for omit in [false, true] {
            let mut b = books(&format!("formats/{id}_two_years.csv"), Unit::Rupee, &[]);
            b.format = format;
            if omit {
                b.facts.insert("cf.omit".into(), "Exempt as a small entity".into());
            }
            // Every cell of every table has a figure, so each formula is compared.
            for (n, f) in build(&b).notes.iter().flat_map(|n| &n.tables).flat_map(|t| t.figures()).enumerate() {
                if let Some(k) = f.4 {
                    b.facts.insert(k.clone(), (n as i64 * 137_351 - 90_000).to_string());
                }
            }
            let p = build(&b);
            assert_eq!(p.cfs.lines.is_empty(), omit);
            let x = finstruct_workbook::export_with(&b, &p, true, &[]).unwrap();
            assert!(x.differences.is_empty(), "{id}: {:#?}", x.differences);
            assert!(x.compared > 150, "{id}: {}", x.compared);
            let mut w: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(&x.bytes)).unwrap();
            assert!(!w.sheet_names().iter().any(|s| s.starts_with("PL_118") || s == "SOCE"), "{id}");
            let checks = w.worksheet_range("Checks").unwrap();
            assert!(checks.rows().skip(4).filter(|r| !matches!(r[0], Data::Empty)).all(|r| r[3] == Data::String("OK".into())), "{id}: {checks:?}");
            println!("{id}: {} cells compared", x.compared);
        }
    }
}

#[test]
fn libreoffice_agrees() {
    let Some(office) = ["/usr/bin/soffice", "/usr/bin/libreoffice"].iter().find(|p| std::path::Path::new(p).exists()) else {
        eprintln!("LibreOffice is not installed: second check skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("finstruct-lo-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("out")).unwrap();
    let b = meridian();
    let x = finstruct_workbook::export_with(&b, &build(&b), true, &[]).unwrap();
    std::fs::write(dir.join("book.xlsx"), &x.bytes).unwrap();
    // CSV would keep stored results, so ask for a hard recalculation through a fresh xlsx.
    let ok = std::process::Command::new(office)
        .args([&format!("-env:UserInstallation=file://{}/profile", dir.display()), "--headless", "--convert-to", "xlsx:Calc MS Excel 2007 XML", "--outdir"])
        .arg(dir.join("out"))
        .arg(dir.join("book.xlsx"))
        .status()
        .unwrap();
    assert!(ok.success());
    let open = |p: std::path::PathBuf| -> calamine::Xlsx<_> { calamine::open_workbook(p).unwrap() };
    let (mut a, mut c) = (open(dir.join("book.xlsx")), open(dir.join("out/book.xlsx")));
    let mut compared = 0;
    for sheet in ["BS", "PL", "SOCE", "CFS", "Notes", "BS_Rupees", "PL_Rupees", "Notes_Rupees", "PL_118", "Checks", "Trial_Balance"] {
        let (ra, rc) = (a.worksheet_range(sheet).unwrap(), c.worksheet_range(sheet).unwrap());
        for (r, col, v) in ra.used_cells() {
            if let Data::Float(f) = v {
                let at = (r as u32 + ra.start().unwrap().0, col as u32 + ra.start().unwrap().1);
                let other = match rc.get_value(at) {
                    Some(Data::Float(o)) => *o,
                    Some(Data::Int(o)) => *o as f64,
                    None | Some(Data::Empty) => 0.0,
                    o => panic!("{sheet} {at:?}: {o:?}"),
                };
                assert!((f - other).abs() < 1e-6, "{sheet} {at:?}: {f} against {other}");
                compared += 1;
            }
        }
    }
    println!("LibreOffice agrees on {compared} figures");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The user's own sample trial balances, as they came. The larger one was saved without the results of its formulas.
#[test]
fn the_users_files_are_read_unedited() {
    for (name, sheet) in [("TB.xlsx", "Sheet1"), ("Deccan_Precision_IndAS_TB_and_FS_FY25-26.xlsx", "04_Trial_Balance")] {
        let path = format!("{}/../../tests/files/users/{name}", env!("CARGO_MANIFEST_DIR"));
        let bytes = finstruct_workbook::values(std::fs::read(path).unwrap());
        let seen = tb::look(&bytes, name).unwrap();
        assert!(seen.sure && seen.layout.sheet == sheet, "{name}: {:?}", seen.layout);
        let t = tb::read_as(&bytes, name, &seen.layout, 0).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(t.rows.len(), 91, "{name}: {:?}", t.left_out);
        assert_eq!(t.rows.iter().map(|r| r.cy).sum::<i64>(), 0);
        assert_eq!(t.rows.iter().map(|r| r.adj_dr).sum::<i64>(), 7_06_13_000_00, "{name}");
        assert_eq!(t.rows.iter().map(|r| r.cy.max(0)).sum::<i64>(), 22_72_27_500_00, "{name}");
        assert!(t.rows.iter().all(|r| !r.hint.class.is_empty() && !r.hint.key.is_empty()));
        let mut before = seen.layout.clone();
        before.before_adjustments = true;
        let t = tb::read_as(&bytes, name, &before, 0).unwrap();
        assert_eq!(t.rows.iter().map(|r| r.cy.max(0)).sum::<i64>(), 20_61_30_000_00, "{name}");
    }
}

#[test]
fn the_template_comes_back_unchanged_in_every_format() {
    for (format, id) in
        [(Format::Div2, "meridian"), (Format::Div1, "div1"), (Format::Llp, "llp"), (Format::Prop, "prop"), (Format::Part, "part"), (Format::Aop, "aop"), (Format::Npo, "npo")]
    {
        let mut b = if id == "meridian" { meridian() } else { books(&format!("formats/{id}_two_years.csv"), Unit::Rupee, &[]) };
        b.format = format;
        for (i, l) in b.ledgers.iter_mut().enumerate() {
            let (dr, cr) = (12_345 * i as i64, 700 * i as i64);
            l.moves = finstruct_engine::Moves { open: Some(l.cy - 500 - dr + cr), dr: Some(dr), cr: Some(cr), adj_dr: 1_000, adj_cr: 500 };
        }
        let rows = finstruct_engine::wtb::rows(&b);
        let file = finstruct_workbook::template(format, "Test", 2026, &rows).unwrap();
        // Once with the results stored in the file, once worked out afresh.
        for bytes in [file.clone(), formualizer::workbook::recalculate_xlsx_bytes(&file, Default::default()).unwrap().bytes] {
            let seen = tb::look(&bytes, "t.xlsx").unwrap();
            assert_eq!((seen.sure, seen.layout.sheet.as_str(), seen.layout.cols.len()), (true, "Mapped_TB", 13), "{id}: {:?}", seen.layout);
            let t = tb::read_as(&bytes, "t.xlsx", &seen.layout, 0).unwrap_or_else(|e| panic!("{id}: {e:?}"));
            assert_eq!(t.rows.len(), rows.len(), "{id}");
            let master = finstruct_engine::Master::of(format);
            for (r, w) in t.rows.iter().zip(&rows) {
                assert_eq!((&r.name, r.cy, r.py, r.open, r.dr, r.cr), (&w.name, w.fin, w.py, w.open, w.dr, w.cr), "{id}");
                assert_eq!((r.adj_dr, r.adj_cr), (w.file_adj[0] + w.our_adj[0], w.file_adj[1] + w.our_adj[1]));
                assert_eq!(master.by_name(&r.hint.sub).map(|m| &m.code), Some(&w.code), "{id} {}", r.name);
                assert_eq!(r.code.as_deref().and_then(|c| master.by_ref(c)).map(|m| &m.code), Some(&w.code), "{id} {}", r.name);
                assert_eq!(r.flow.as_deref(), Some(w.flow.as_str()));
            }
        }
    }
}

#[test]
fn a_working_in_the_workbook_equals_the_engine() {
    use finstruct_engine::workings::{builtin, entry, work, Data, Env};
    let b = meridian();
    let env = Env { books: Some(&b), year_end: 2026, format: b.format, ..Default::default() };
    let map = |x: &[(&str, &str)]| x.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<BTreeMap<_, _>>();
    let cases: Vec<(&str, Vec<(&str, &str)>, &str, Vec<Vec<(&str, &str)>>)> = vec![
        (
            "fa",
            vec![("expense", "D|IA_PL023"), ("gain", "G|IA_PL007")],
            "register",
            vec![
                vec![
                    ("name", "Plant"),
                    ("cost_ledger", "P|IA_AS003"),
                    ("dep_ledger", "PD|IA_AS008"),
                    ("open_cost", "1000000"),
                    ("open_dep", "=500000 + 0"),
                    ("life", "15"),
                    ("method", "WDV"),
                    ("add", "800000"),
                    ("add_date", "01-10-2025"),
                ],
                vec![
                    ("name", "Old"),
                    ("cost_ledger", "O|IA_AS003"),
                    ("dep_ledger", "OD|IA_AS008"),
                    ("open_cost", "500000"),
                    ("open_dep", "100000"),
                    ("life", "10"),
                    ("sale", "200000"),
                    ("sale_dep", "50000"),
                    ("sale_date", "30-09-2025"),
                    ("price", "90000"),
                ],
            ],
        ),
        (
            "lease",
            vec![],
            "leases",
            vec![
                vec![("name", "Factory"), ("start", "01-04-2024"), ("term", "36"), ("pay", "39,93,000"), ("often", "1"), ("rate", "10")],
                vec![("name", "Office"), ("start", "01-10-2025"), ("term", "24"), ("pay", "10000"), ("often", "12"), ("when", "In advance"), ("rate", "12")],
            ],
        ),
        ("itdep", vec![], "blocks", vec![vec![("name", "Plant"), ("rate", "15"), ("open", "1000000"), ("add_half", "333333")]]),
        (
            "msme",
            vec![("bank_rate", "5.5"), ("expense", "E|IA_PL021"), ("payable", "Y|IA_EL044")],
            "bills",
            vec![vec![("name", "S"), ("amount", "100000"), ("due", "30-09-2025"), ("paid", "15-12-2025")]],
        ),
    ];
    let typed: Vec<(Data, &finstruct_engine::workings::Spec)> = cases
        .iter()
        .map(|(id, asks, t, rows)| {
            (Data { asks: map(asks), rows: [(t.to_string(), rows.iter().map(|r| map(r)).collect())].into(), ..Default::default() }, builtin().iter().find(|s| s.id == *id).unwrap())
        })
        .collect();
    let worked: Vec<_> = typed.iter().map(|(d, s)| work(s, d, &env)).collect();
    let papers: Vec<finstruct_workbook::Paper> = typed
        .iter()
        .zip(&worked)
        .map(|((d, s), w)| finstruct_workbook::Paper {
            spec: s,
            title: s.name.clone(),
            typed: d,
            worked: w,
            env: &env,
            steps: entry(w, &b, d, &[]).unwrap_or_default(),
            state: "Draft".into(),
        })
        .collect();
    let p = build(&b);
    let plain = finstruct_workbook::export_with(&b, &p, true, &[]).unwrap().compared;
    let x = finstruct_workbook::export_with(&b, &p, true, &papers).unwrap();
    assert!(x.differences.is_empty(), "{:#?}", x.differences);
    assert!(x.compared > plain + 60, "{} {plain}", x.compared);
    if let Ok(dir) = std::env::var("KEEP") {
        std::fs::write(format!("{dir}/workings.xlsx"), &x.bytes).unwrap();
    }
}

#[test]
fn a_loss_for_each_share_equals_the_engine() {
    let mut b = books("formats/div1_two_years.csv", Unit::Lakh, &[("layout", "4.1"), ("eps.shares.cy", "1000000"), ("eps.shares.py", "1000000")]);
    b.format = Format::Div1;
    let profit = build(&b).cy("pl.pat");
    let master = finstruct_engine::Master::of(b.format);
    let of = |statement: &str, debit: bool| b.ledgers.iter().find(|l| master.get(&l.code).is_some_and(|m| m.statement == *statement && m.is_debit() == debit)).unwrap();
    let line = |l: &Ledger, v: i64| EntryLine { name: l.name.clone(), code: l.code.clone(), cy: v, py: 0 };
    let lines = vec![line(of("PL", true), profit + 500_000_000), line(of("BS", false), -profit - 500_000_000)];
    b.entries.push(Entry { no: 1, narration: "A cost that turns the profit into a loss".into(), lines });
    let p = build(&b);
    assert!(p.cy("pl.pat") < 0 && p.eps.basic[0].unwrap() < 0);
    let x = finstruct_workbook::export_with(&b, &p, true, &[]).unwrap();
    assert!(x.differences.is_empty(), "{:#?}", x.differences);
}
