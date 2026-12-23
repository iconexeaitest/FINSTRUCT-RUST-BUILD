//! Both connectors against stand-ins. A live TallyPrime and a live Zoho Books are still to be tried.
mod standin;
use finstruct_connect::{tally::Tally, two_years, zoho, zoho::Bases};
use finstruct_engine::tb::TbFile;

fn same_as_file(got: &TbFile) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/data/meridian.csv");
    let file = finstruct_engine::tb::read(&std::fs::read(path).unwrap(), "a.csv").unwrap();
    assert_eq!(got.rows.len(), file.rows.len());
    for (a, b) in got.rows.iter().zip(&file.rows) {
        assert_eq!((&a.name, a.cy, a.py), (&b.name, b.cy, b.py));
    }
}

#[test]
fn tally_gives_the_same_trial_balance_as_the_file() {
    let t = Tally::new("127.0.0.1", standin::tally(0)).unwrap();
    let c = t.companies().unwrap();
    assert_eq!((c[0].name.as_str(), c[0].books_from.as_deref()), ("Meridian Home Appliances Limited", Some("2024-04-01")));
    let got = two_years(t.trial_balance(&c[0].name, 2026).unwrap(), Some(t.trial_balance(&c[0].name, 2025).unwrap()), "Tally", 0).unwrap();
    same_as_file(&got);
    assert!(got.rows.iter().all(|r| r.open.unwrap() + r.dr.unwrap() - r.cr.unwrap() == r.cy));
    assert!(got.rows.iter().any(|r| r.group.as_deref() == Some("MSME suppliers > Sundry Creditors > Current Liabilities")));
    assert!(t.trial_balance("Another company", 2026).unwrap_err().contains("Could not find Company"));
}

#[test]
fn zoho_gives_the_same_trial_balance_and_its_own_statements() {
    let b = Bases::stand_in(&format!("http://127.0.0.1:{}", standin::zoho(0))).unwrap();
    let (id, secret, code) = standin::CLIENT;
    assert!(zoho::first_sign_in(&b, id, secret, "old").unwrap_err().contains("expired"));
    assert!(zoho::first_sign_in(&b, "x", secret, code).unwrap_err().contains("client ID"));
    let refresh = zoho::first_sign_in(&b, id, secret, code).unwrap();
    assert!(zoho::Zoho::sign_in(&b, id, secret, "wrong").is_err());
    let z = zoho::Zoho::sign_in(&b, id, secret, &refresh).unwrap();
    let org = z.organisations().unwrap().remove(0).id;
    same_as_file(&two_years(z.trial_balance(&org, 2026).unwrap(), Some(z.trial_balance(&org, 2025).unwrap()), "Zoho Books", 0).unwrap());
    let bs = z.statement(&org, "balancesheet", 2026).unwrap();
    assert_eq!(bs[0].amount, bs.iter().find(|r| r.label == "Liabilities & Equities").unwrap().amount);
    assert!(z.statement(&org, "profitandloss", 2026).unwrap().iter().any(|r| r.label == "Net Profit/Loss"));
    assert!(z.statement(&org, "not-there", 2026).unwrap_err().contains("Invalid URL"));
    assert!(z.statement(&org, "../users", 2026).is_err());
}

#[test]
fn a_program_that_is_not_tally_is_named_as_such() {
    let t = Tally::new("127.0.0.1", standin::zoho(0)).unwrap();
    assert!(t.companies().is_err());
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    assert!(Tally::new("127.0.0.1", closed).unwrap().companies().unwrap_err().contains("did not answer"));
}
