//! The full set of files in one go, the About page and the support file.
mod office;
use office::{call, Office};
use serde_json::{json, Value};

async fn post(o: &Office, path: &str, body: Value) -> (u16, Value) {
    let r = call(&o.app, "POST", path, &o.maker, Some(body), &[]).await;
    (r.0, r.1)
}

#[tokio::test]
async fn the_full_set_goes_into_the_client_s_folder() {
    let o = Office::new("full-set").await;
    let open = o.act(&o.maker, "sample", json!({})).await.unwrap()["year"].as_i64().unwrap();
    let all = json!({"forms": ["xlsx", "docx", "pdf"], "set": "both"});
    let r = post(&o, &format!("/api/full_set/{open}"), all.clone()).await;
    assert_eq!((r.0, r.1["error"].as_str()), (400, Some("Confirm the mapping first")));

    let o = Office::new("full-set-2").await;
    let y = o.mapped().await;
    assert_eq!(post(&o, &format!("/api/full_set/{y}"), json!({"forms": []})).await.0, 400);
    let (code, v) = post(&o, &format!("/api/full_set/{y}"), all.clone()).await;
    assert_eq!(code, 200, "{v}");
    let saved: Vec<&str> = v["saved"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
    let folder = std::path::Path::new(v["folder"].as_str().unwrap());
    for s in &saved {
        assert!(folder.join(s).metadata().unwrap().len() > 1000, "{s}");
    }
    for part in ["_FS_FY2025-26_V1.xlsx", "_FS_FY2025-26_V1.docx", "_FS_FY2025-26_V1.pdf", "_TB_", "_Ratios_", "_AuditReport_", "_BoardReport_", "_AGMNotice_"] {
        assert!(saved.iter().any(|s| s.contains(part)), "{part} is missing in {saved:?}");
    }
    assert!(saved.iter().any(|s| s.starts_with("Financial statements")) && saved.iter().any(|s| s.starts_with("Reports")));
    // What this year does not have is named with its reason.
    assert!(v["left"].as_array().unwrap().iter().any(|l| l[0] == "Workings" && l[1] == "There are no workings in this year"), "{}", v["left"]);
    let trail = o.get(&format!("/api/audit/{y}")).await.1.to_string();
    assert_eq!(trail.matches("in the full set").count(), saved.len());

    // The same set again gives the same files, not second copies.
    let again = post(&o, &format!("/api/full_set/{y}"), all).await.1;
    assert_eq!(again["saved"], v["saved"]);
}

/// Every part of the lock file stands in the list that goes with the program.
#[test]
fn the_licence_list_follows_the_lock_file() {
    let lock = std::fs::read_to_string(format!("{}/../../Cargo.lock", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let mut want: Vec<String> = lock
        .split("[[package]]")
        .filter(|p| p.contains("\nsource = "))
        .map(|p| {
            let of = |k: &str| p.lines().find_map(|l| l.strip_prefix(&format!("{k} = \""))).unwrap().trim_end_matches('"').to_string();
            format!("{} {}", of("name"), of("version"))
        })
        .collect();
    let mut have: Vec<String> = finstruct::about::parts().map(|l| l.split(" | ").next().unwrap().to_string()).collect();
    want.sort();
    have.sort();
    assert_eq!(have, want, "run python3 installer/licences.py");
    assert!(finstruct::about::parts().all(|l| l.split(" | ").count() == 3 && !l.contains("|  |")));
}

#[tokio::test]
async fn a_support_file_holds_no_client_data() {
    let o = Office::new("support").await;
    let y = o.mapped().await;
    let ledger = o.year(y).await["ledgers"][0]["name"].as_str().unwrap().to_string();
    let body = json!({"agent": "Mozilla/5.0 (Windows NT 10.0)", "size": "1440 x 900, 100%", "errors": [
        {"at": "10:15", "screen": "C2", "text": "Choose the framework"},
        {"at": "10:16", "screen": "M1", "text": format!("\"{ledger}\" of Meridian Home Appliances Limited (sample) is out by ₹ 73,70,000.00. Ask Asha")},
        {"at": "10:17", "screen": "O1", "text": "The file could not be saved to C:\\Users\\kalyani\\Clients\\Zenith Traders\\TB.xlsx. Close it if it is open"},
    ]});
    let (code, v) = post(&o, "/api/support", body).await;
    let t = v["text"].as_str().unwrap();
    assert_eq!(code, 200);
    for kept in ["Version: 4.1.0", "C2  Choose the framework", "The file could not be saved", "Close it if it is open"] {
        assert!(t.contains(kept), "{kept} is missing in {t}");
    }
    for gone in [ledger.as_str(), "Meridian", "73", "Asha", "kalyani", "Kalyani", "Zenith", "Traders"] {
        assert!(!t.contains(gone), "{gone} stands in {t}");
    }
    assert_eq!(post(&o, "/api/support_file", json!({"text": t})).await.0, 200);
    // Nothing of it for somebody who has not signed in.
    assert_eq!(call(&o.app, "GET", "/api/about", "", None, &[]).await.0, 401);
    let about = o.get("/api/about").await.1;
    assert_eq!(about["version"], "4.1.0");
    assert!(about["parts"].as_u64().unwrap() > 400);
}
