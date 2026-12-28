//! Read-only check against a real account. Run on purpose only:
//!   cargo test --test live -- --ignored --nocapture
//! Reads CLOUDFLARE_API_TOKEN and prints counts, never names or values.
use dnscore::Client;

#[test]
#[ignore = "needs a real Cloudflare token"]
fn reads_a_real_account() {
    let key = std::env::var("CLOUDFLARE_API_TOKEN").expect("set CLOUDFLARE_API_TOKEN");
    let dir = std::env::temp_dir().join(format!("dnscore-live-{}", std::process::id()));
    let client = Client::connect(&key, None, &dir).unwrap();
    let overview = client.overview().unwrap();
    let zones = overview["zones"].as_array().unwrap();
    println!("zones: {}", zones.len());
    for (i, zone) in zones.iter().enumerate() {
        let id = zone["id"].as_str().unwrap();
        let loaded = client.zone(id).unwrap();
        let export = client.export(id).unwrap();
        println!("zone {i}: records {}, editable {}, dnssec {}, issues {}, export {} bytes",
            loaded["records"].as_array().unwrap().len(), zone["can_edit"], loaded["dnssec"]["status"],
            loaded["issues"].as_array().unwrap().len(), export.len());
    }
    let features = client.features(zones[0]["id"].as_str().unwrap()).unwrap();
    for state in ["available", "locked", "unavailable", "error"] {
        println!("features {state}: {}", features.as_array().unwrap().iter().filter(|f| f["state"] == state).count());
    }
    let changed = dir.join("history.jsonl").exists();
    std::fs::remove_dir_all(&dir).unwrap(); // copies of real records
    assert!(!changed, "reading must not change anything");
}
