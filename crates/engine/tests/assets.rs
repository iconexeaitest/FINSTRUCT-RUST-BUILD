//! The asset register of the office's own workbook, against its own depreciation schedules for FY 2024-25.
use finstruct_engine::{assets, workings};
use std::collections::BTreeMap;

fn worked(year: i32) -> (assets::Register, workings::Worked, workings::Worked) {
    let bytes = std::fs::read(format!("{}/../../tests/files/users/asset register.xlsx", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let r = assets::read(&bytes, "asset register.xlsx", year).unwrap();
    let env = workings::Env { year_end: year, ..Default::default() };
    let run = |id: &str, table: &str, rows: &Vec<BTreeMap<String, String>>| {
        let spec = workings::builtin().iter().find(|s| s.id == id).unwrap();
        workings::work(spec, &workings::Data { rows: BTreeMap::from([(table.into(), rows.clone())]), ..Default::default() }, &env)
    };
    let (fa, it) = (run("fa", "register", &r.assets), run("itdep", "blocks", &r.blocks));
    (r, fa, it)
}

#[test]
fn the_register_gives_the_schedules_of_the_workbook() {
    let (r, fa, it) = worked(2025);
    assert_eq!((r.assets.len(), r.blocks.len()), (5, 3), "{:?}", r.notes);
    let of = |k: &str| fa.tables[0].rows.iter().map(|r| r[k].text.clone()).collect::<Vec<_>>();
    // The workbook: 1,86,666.67; 2,18,333.33; 2,76,250; 41,000; 89,880.14.
    assert_eq!(of("charge"), ["1,86,667.00", "2,18,333.00", "2,76,250.00", "41,000.00", "89,880.00"]);
    assert_eq!(of("close_cost")[4], "0.00");
    // A loss of 2,03,869.86 on the van.
    assert_eq!(fa.figures["loss"].text, "2,03,870.00");
    // The workbook: 5,23,457 + 1,84,500 + 93,720.
    assert_eq!(it.figures["charge"].text, "8,01,677.00");
    assert_eq!(it.figures["wdv"].text, "58,97,190.00");
}

#[test]
fn an_asset_used_for_exactly_180_days_gets_the_full_rate() {
    let sheet = |used: &str| format!("Asset name,Cost,Date put to use,Block,IT rate,Useful life\nLathe,100000,{used},Plant,0.15,15\n");
    let block = |used: &str| assets::read(sheet(used).as_bytes(), "a.csv", 2025).unwrap().blocks.remove(0);
    assert_eq!(block("03-10-2024")["add_full"], "1,00,000.00");
    assert_eq!(block("04-10-2024")["add_half"], "1,00,000.00");
    assert_eq!(block("04-10-2024")["rate"], "15");
}

#[test]
fn an_asset_past_its_life_has_no_charge_and_an_empty_block_gives_a_gain_or_loss() {
    let csv = "Asset name,Cost,Date put to use,Block,IT rate,Useful life,Residual value,Opening depreciation,Opening WDV,Sale date,Sale value\n\
               Old press,100000,01-04-2005,Plant,0.15,15,5000,95000,0,,\n\
               Boat,200000,01-04-2020,Ships,0.4,20,10000,40000,50000,01-07-2024,80000\n";
    let r = assets::read(csv.as_bytes(), "a.csv", 2025).unwrap();
    let env = workings::Env { year_end: 2025, ..Default::default() };
    let run = |id: &str, t: &str, rows| {
        let s = workings::builtin().iter().find(|s| s.id == id).unwrap();
        workings::work(s, &workings::Data { rows: BTreeMap::from([(t.to_string(), rows)]), ..Default::default() }, &env)
    };
    assert_eq!(run("fa", "register", r.assets).tables[0].rows[0]["charge"].text, "0.00");
    let it = run("itdep", "blocks", r.blocks);
    assert_eq!((it.figures["gain"].text.as_str(), it.figures["charge"].text.as_str()), ("30,000.00", "0.00"));
    assert!(assets::read(b"a,b\n1,2\n", "a.csv", 2025).unwrap_err().contains("No asset register"));
}
