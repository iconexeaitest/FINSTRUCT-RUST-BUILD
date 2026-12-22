//! The workbook must equal the engine after recalculation, here and in LibreOffice.
use calamine::{Data, Reader};
use finstruct_engine::{build, tb, Books, Entry, EntryLine, Format, Ledger, Unit};
use std::collections::BTreeMap;

fn books(file: &str, unit: Unit, facts: &[(&str, &str)]) -> Books {
    let path = format!("{}/../../tests/data/{file}", env!("CARGO_MANIFEST_DIR"));
    let t = tb::read(&std::fs::read(path).unwrap(), file).unwrap();
    let ledgers =
        t.rows.into_iter().enumerate().map(|(i, r)| Ledger { id: i as i64 + 1, name: r.name, code: r.code.unwrap(), category: None, flow: None, cy: r.cy, py: r.py }).collect();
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
        let x = finstruct_workbook::export(&b, &p, true).unwrap();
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
            let x = finstruct_workbook::export(&b, &p, true).unwrap();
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
    let x = finstruct_workbook::export(&b, &build(&b), true).unwrap();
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
    for sheet in ["BS", "PL", "SOCE", "CFS", "Notes", "PL_118", "Checks"] {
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
