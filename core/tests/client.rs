use dnscore::{Client, Kind, protect::{open, open_line, seal}};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

const ZONE: &str = "00000000000000000000000000000001";

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn setup() -> (Client, Dir) {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("dnscore-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    (Client::sample(&dir), Dir(dir))
}

/// Everything in the history file, decrypted.
fn saved_history(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join("history.dat")).unwrap().lines().filter_map(open_line).collect::<Vec<_>>().join("\n")
}

fn records(client: &Client) -> Vec<Value> {
    client.zone(ZONE).unwrap()["records"].as_array().unwrap().clone()
}

fn find(client: &Client, name: &str, kind: &str) -> Value {
    records(client).into_iter().find(|r| r["name"] == name && r["type"] == kind).unwrap()
}

/// Everything except the server-assigned id and revision.
fn essence(client: &Client) -> Vec<String> {
    let mut all: Vec<_> = records(client).into_iter().map(|mut r| {
        for field in ["id", "modified_on"] {
            r.as_object_mut().unwrap().remove(field);
        }
        if !r["data"].is_null() {
            r.as_object_mut().unwrap().remove("content");
        }
        r.to_string()
    }).collect();
    all.sort();
    all
}

#[test]
fn loads_every_zone_and_record() {
    let (client, _dir) = setup();
    let zones = client.overview().unwrap()["zones"].as_array().unwrap().clone();
    assert_eq!(zones.iter().map(|z| z["name"].as_str().unwrap()).collect::<Vec<_>>(), ["example.com", "example.net", "example.org", "zürich.example"]);
    assert!(zones.iter().all(|z| z["can_edit"] == true));
    assert_eq!(records(&client).len(), 6);
}

#[test]
fn follows_pages() {
    let (client, _dir) = setup();
    for i in 0..510 {
        client.create_record(ZONE, &json!({"type": "A", "name": format!("h{i}"), "content": "192.0.2.1"})).unwrap();
    }
    assert_eq!(records(&client).len(), 516);
}

#[test]
fn create_fills_in_the_details() {
    let (client, _dir) = setup();
    client.create_record(ZONE, &json!({"type": "a", "name": " API ", "content": " 192.0.2.9 ", "proxied": true})).unwrap();
    let record = find(&client, "api.example.com", "A");
    assert_eq!((&record["content"], &record["ttl"], &record["proxied"]), (&json!("192.0.2.9"), &json!(1), &json!(true)));
}

#[test]
fn mistakes_are_caught_before_sending() {
    let (client, _dir) = setup();
    for (record, expected) in [
        (json!({"type": "A", "name": "x", "content": "not-an-ip"}), "IPv4"),
        (json!({"type": "AAAA", "name": "x", "content": "192.0.2.1"}), "IPv6"),
        (json!({"type": "CNAME", "name": "x", "content": "https://example.org/a"}), "host name"),
        (json!({"type": "CNAME", "name": "x", "content": "192.0.2.1"}), "not an IP"),
        (json!({"type": "CNAME", "name": "x", "content": "x.example.com"}), "itself"),
        (json!({"type": "MX", "name": "@", "content": "mail.example.com"}), "priority"),
        (json!({"type": "TXT", "name": "x", "content": "hi", "ttl": 5}), "TTL"),
        (json!({"type": "A", "name": "a b", "content": "192.0.2.1"}), "valid name"),
        (json!({"type": "A", "name": "x", "content": ""}), "value"),
    ] {
        let error = client.create_record(ZONE, &record).unwrap_err();
        assert_eq!(error.kind, Kind::Invalid, "{record}");
        assert!(error.message.contains(expected), "{record}: {}", error.message);
    }
    assert!(client.history().is_empty());
}

#[test]
fn every_kind_of_change_can_be_undone() {
    let (client, _dir) = setup();
    let original = essence(&client);
    let id = |v: Value| v["history_id"].as_str().unwrap().to_string();

    let created = id(client.create_record(ZONE, &json!({"type": "TXT", "name": "t", "content": "hello"})).unwrap());
    client.undo(&created).unwrap();
    assert_eq!(essence(&client), original);

    let www = find(&client, "www.example.com", "CNAME");
    let updated = id(client.update_record(ZONE, www["id"].as_str().unwrap(), &json!({"content": "example.org", "proxied": false, "ttl": 300}), www["modified_on"].as_str()).unwrap());
    assert_ne!(essence(&client), original);
    client.undo(&updated).unwrap();
    assert_eq!(essence(&client), original);

    // CAA is defined by structured data, MX by a priority.
    for (name, kind) in [("example.com", "CAA"), ("example.com", "MX"), ("ftp.example.com", "A")] {
        let record = find(&client, name, kind);
        let deleted = id(client.delete_record(ZONE, record["id"].as_str().unwrap(), None).unwrap());
        assert_ne!(essence(&client), original);
        client.undo(&deleted).unwrap();
        assert_eq!(essence(&client), original, "{kind}");
        assert!(client.undo(&deleted).is_err(), "undo twice");
    }
}

#[test]
fn edits_never_overwrite_someone_elses_change() {
    let (client, _dir) = setup();
    let opened = find(&client, "ftp.example.com", "A");
    let id = opened["id"].as_str().unwrap();
    let change = client.update_record(ZONE, id, &json!({"content": "192.0.2.50"}), None).unwrap();
    let seen = opened["modified_on"].as_str();
    assert_eq!(client.update_record(ZONE, id, &json!({"content": "192.0.2.60"}), seen).unwrap_err().kind, Kind::Conflict);
    assert_eq!(client.delete_record(ZONE, id, seen).unwrap_err().kind, Kind::Conflict);
    client.update_record(ZONE, id, &json!({"content": "192.0.2.70"}), None).unwrap();
    assert_eq!(client.undo(change["history_id"].as_str().unwrap()).unwrap_err().kind, Kind::Conflict);
}

#[test]
fn nothing_changes_when_history_cannot_be_saved() {
    let (_, dir) = setup();
    std::fs::remove_dir_all(&dir.0).unwrap(); // the sample account starts with a saved copy
    std::fs::write(&dir.0, "a file where the folder should be").unwrap();
    let client = Client::sample(&dir.0);
    let before = essence(&client);
    assert!(client.create_record(ZONE, &json!({"type": "A", "name": "x", "content": "192.0.2.1"})).is_err());
    assert_eq!(essence(&client), before);
    std::fs::remove_file(&dir.0).unwrap();
}

#[test]
fn failed_changes_are_logged_but_not_undoable() {
    let (client, _dir) = setup();
    client.create_record(ZONE, &json!({"type": "A", "name": "ftp", "content": "192.0.2.10"})).unwrap_err();
    let entry = &client.history()[0];
    assert_eq!(entry["state"], "failed");
    assert!(client.undo(entry["id"].as_str().unwrap()).is_err());
}

#[test]
fn finds_problems_and_offers_working_fixes() {
    let (client, _dir) = setup();
    let issues = client.zone(ZONE).unwrap()["issues"].as_array().unwrap().clone();
    let titles: Vec<_> = issues.iter().map(|i| i["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["No DMARC record", "Your server's real address is visible"]);
    client.create_record(ZONE, &issues[0]["fix"]).unwrap();
    assert_eq!(client.zone(ZONE).unwrap()["issues"].as_array().unwrap().len(), 1);
}

#[test]
fn locked_features_name_the_permission_they_need() {
    let (client, _dir) = setup();
    let features = client.features(ZONE).unwrap();
    assert_eq!((&features[0]["id"], &features[0]["state"]), (&json!("dnssec"), &json!("available")));
    assert_eq!((&features[2]["state"], &features[2]["permission"]), (&json!("locked"), &json!("SSL and Certificates")));
}

#[test]
fn settings_dnssec_and_cache_work() {
    let (client, _dir) = setup();
    client.set_setting(ZONE, "always_use_https", &json!("on")).unwrap();
    let features = client.features(ZONE).unwrap();
    let value = |f: &Value| f[1]["data"].as_array().unwrap().iter().find(|s| s["id"] == "always_use_https").unwrap()["value"].clone();
    assert_eq!(value(&features), "on");
    assert_eq!(client.set_setting(ZONE, "../purge_cache", &json!("on")).unwrap_err().kind, Kind::Invalid);
    client.purge_cache(ZONE).unwrap();
    let dnssec = client.set_dnssec(ZONE, true).unwrap();
    assert_eq!(dnssec["result"]["status"], "active");
    client.undo(dnssec["history_id"].as_str().unwrap()).unwrap();
    assert_eq!(client.zone(ZONE).unwrap()["dnssec"]["status"], "disabled");
    let setting = client.history().into_iter().find(|e| e["action"] == "setting").unwrap();
    client.undo(setting["id"].as_str().unwrap()).unwrap();
    assert_eq!(value(&client.features(ZONE).unwrap()), "off");
}

#[test]
fn restores_a_zone_to_an_earlier_copy() {
    let (client, _dir) = setup();
    let original = essence(&client);
    records(&client); // loading again without changes must not add a copy
    let copies = client.snapshots(ZONE).unwrap();
    assert_eq!((copies.len(), &copies[0]["count"]), (1, &json!(6)));
    let copy = copies[0]["id"].as_str().unwrap();

    // Delete, change, add, and replace a CNAME with an A record of the same name.
    client.delete_record(ZONE, find(&client, "example.com", "MX")["id"].as_str().unwrap(), None).unwrap();
    client.update_record(ZONE, find(&client, "ftp.example.com", "A")["id"].as_str().unwrap(), &json!({"content": "192.0.2.99"}), None).unwrap();
    client.create_record(ZONE, &json!({"type": "TXT", "name": "extra", "content": "x"})).unwrap();
    client.delete_record(ZONE, find(&client, "www.example.com", "CNAME")["id"].as_str().unwrap(), None).unwrap();
    client.create_record(ZONE, &json!({"type": "A", "name": "www", "content": "192.0.2.1"})).unwrap();

    let diff = client.compare(ZONE, copy).unwrap();
    let count = |name: &str| diff[name].as_array().unwrap().len();
    assert_eq!((count("remove"), count("change"), count("add")), (2, 1, 2));
    client.restore(ZONE, copy, diff["fingerprint"].as_str().unwrap()).unwrap();
    assert_eq!(essence(&client), original);
    assert!(client.snapshots(ZONE).unwrap().len() >= 3, "the state before restoring is kept too");
}

#[test]
fn restore_applies_only_what_was_reviewed() {
    let (client, _dir) = setup();
    records(&client);
    let copy = client.snapshots(ZONE).unwrap()[0]["id"].as_str().unwrap().to_string();
    client.create_record(ZONE, &json!({"type": "TXT", "name": "one", "content": "x"})).unwrap();
    let reviewed = client.compare(ZONE, &copy).unwrap()["fingerprint"].as_str().unwrap().to_string();
    client.create_record(ZONE, &json!({"type": "TXT", "name": "two", "content": "x"})).unwrap();
    assert_eq!(client.restore(ZONE, &copy, &reviewed).unwrap_err().kind, Kind::Conflict);
    assert_eq!(records(&client).len(), 8);
    for bad in ["../overview", "", "1"] {
        assert_eq!(client.compare(ZONE, bad).unwrap_err().kind, Kind::NotFound);
    }
}

#[test]
fn local_copies_work_offline_and_view_only() {
    let (client, dir) = setup();
    assert!(Client::offline(&dir.0).overview().is_err());
    client.overview().unwrap();
    let online = records(&client);
    let offline = Client::offline(&dir.0);
    let overview = offline.overview().unwrap();
    assert!(overview["zones"].as_array().unwrap().iter().all(|z| z["can_edit"] == false));
    assert_eq!(records(&offline), online);
    assert_eq!(offline.create_record(ZONE, &json!({"type": "A", "name": "x", "content": "192.0.2.1"})).unwrap_err().kind, Kind::Network);
}

#[test]
fn bad_keys_and_ids_never_leave_the_machine() {
    let (client, dir) = setup();
    for key in ["", "short", "has space in the middle of it", "line\nbreak-in-the-middle-of-key"] {
        assert_eq!(Client::connect(key, None, &dir.0).err().unwrap().kind, Kind::Invalid);
    }
    assert!(Client::connect(&"a".repeat(37), None, &dir.0).err().unwrap().message.contains("email"));
    for id in ["", "../user", "0000000000000000000000000000000/"] {
        assert_eq!(client.zone(id).unwrap_err().kind, Kind::Invalid);
    }
}

#[test]
fn any_listed_operation_can_run_and_nothing_else() {
    let (client, dir) = setup();
    let none = Value::Null;
    let zone = json!({"zone_id": ZONE});
    let list = client.request("GET", "/zones/{zone_id}/dns_records", &zone, &json!({"per_page": 2, "name": ""}), &none).unwrap();
    assert_eq!(list["result"].as_array().unwrap().len(), 2);

    for (method, path, params) in [
        ("GET", "/zones/{zone_id}/made-up", &zone), ("get", "/zones/{zone_id}/dnssec", &zone), ("GET", "//evil.example/x", &none),
        ("GET", "/zones/{zone_id}/dnssec", &none), ("GET", "/zones/{zone_id}/dnssec", &json!({"zone_id": ".."})),
        ("GET", "/zones/{zone_id}/dnssec", &json!({"zone_id": format!("{ZONE}/dns_records?x=")})),
    ] {
        assert_eq!(client.request(method, path, params, &none, &none).unwrap_err().kind, Kind::Invalid, "{method} {path}");
    }
    // A slash in any other value stays inside that value, so it can't reach a different record.
    let sneaky = json!({"zone_id": ZONE, "dns_record_id": "x/../../dnssec"});
    assert_eq!(client.request("GET", "/zones/{zone_id}/dns_records/{dns_record_id}", &sneaky, &none, &none).unwrap_err().kind, Kind::NotFound);

    let locked = client.request("GET", "/zones/{zone_id}/pagerules", &zone, &none, &none).unwrap_err();
    assert!(locked.message.contains("Page Rules Read"), "{}", locked.message);

    client.request("PATCH", "/zones/{zone_id}/dnssec", &zone, &none, &json!({"status": "active", "token": "sup3r-s3cret"})).unwrap();
    let entry = &client.history()[0];
    assert_eq!((&entry["action"], &entry["state"], &entry["before"]["previous"]["status"]), (&json!("request"), &json!("done"), &json!("disabled")));
    assert!(client.undo(entry["id"].as_str().unwrap()).is_err());
    assert!(!saved_history(&dir.0).contains("sup3r-s3cret"));
}

#[test]
fn listed_dns_changes_keep_a_copy_to_restore_from() {
    let (client, _dir) = setup();
    client.request("POST", "/zones/{zone_id}/dns_records", &json!({"zone_id": ZONE}), &Value::Null, &json!({"type": "A", "name": "raw.example.com", "content": "192.0.2.1"})).unwrap();
    assert_eq!(client.snapshots(ZONE).unwrap()[0]["count"], 6);
}

const IDN_ZONE: &str = "00000000000000000000000000000004";

fn id_of(v: &Value) -> String {
    v["history_id"].as_str().unwrap().to_string()
}

#[test]
fn undo_goes_back_more_than_one_step() {
    let (client, _dir) = setup();
    let original = essence(&client);
    let record = find(&client, "ftp.example.com", "A");
    let edit = |content: &str| id_of(&client.update_record(ZONE, record["id"].as_str().unwrap(), &json!({"content": content}), None).unwrap());
    let (first, second) = (edit("192.0.2.50"), edit("192.0.2.51"));
    assert_eq!(client.undo(&first).unwrap_err().kind, Kind::Conflict, "newer change first");
    let deleted = id_of(&client.delete_record(ZONE, record["id"].as_str().unwrap(), None).unwrap());
    // The record comes back with a new id, and the older edits must still be undoable.
    for step in [deleted, second, first] {
        client.undo(&step).unwrap();
    }
    assert_eq!(essence(&client), original);
}

#[test]
fn international_domains_keep_their_names_and_get_no_false_alarms() {
    let (client, _dir) = setup();
    let zone = client.zone(IDN_ZONE).unwrap();
    assert!(zone["issues"].as_array().unwrap().is_empty(), "{}", zone["issues"]);
    let www = zone["records"].as_array().unwrap().iter().find(|r| r["type"] == "A").unwrap().clone();
    client.update_record(IDN_ZONE, www["id"].as_str().unwrap(), &json!({"ttl": 300}), None).unwrap();
    client.create_record(IDN_ZONE, &json!({"type": "A", "name": "shop.zürich.example", "content": "192.0.2.1"})).unwrap();
    let names: Vec<_> = client.zone(IDN_ZONE).unwrap()["records"].as_array().unwrap().iter().filter(|r| r["type"] == "A").map(|r| r["name"].clone()).collect();
    assert_eq!(names, ["shop.xn--zrich-kva.example", "www.xn--zrich-kva.example"]);
}

#[test]
fn editing_one_field_never_resets_another() {
    let (client, _dir) = setup();
    let www = || client.zone(IDN_ZONE).unwrap()["records"].as_array().unwrap().iter().find(|r| r["type"] == "A").unwrap().clone();
    let id = www()["id"].as_str().unwrap().to_string();
    let edit = id_of(&client.update_record(IDN_ZONE, &id, &json!({"comment": "hello"}), None).unwrap());
    assert_eq!((&www()["settings"]["ipv4_only"], &www()["comment"], &www()["proxied"]), (&json!(true), &json!("hello"), &json!(true)));
    client.undo(&edit).unwrap();
    assert_eq!((&www()["settings"]["ipv4_only"], &www()["comment"]), (&json!(true), &Value::Null));
    client.update_record(IDN_ZONE, &id, &json!({"settings": {}, "comment": "x"}), None).unwrap();
    client.update_record(IDN_ZONE, &id, &json!({"comment": ""}), None).unwrap();
    assert_eq!(www()["comment"], "");
    let copy = client.snapshots(IDN_ZONE).unwrap().last().unwrap()["id"].as_str().unwrap().to_string();
    let changes = client.compare(IDN_ZONE, &copy).unwrap()["change"][0]["changes"].clone();
    assert_eq!(changes[0]["label"], "Settings", "a lost setting is shown: {changes}");
    for bad in [json!({"type": "AAAA"}), json!({"content": null}), json!({})] {
        assert_eq!(client.update_record(IDN_ZONE, &id, &bad, None).unwrap_err().kind, Kind::Invalid);
    }
}

#[test]
fn restore_is_all_or_nothing_and_can_be_undone() {
    let (client, dir) = setup();
    let original = essence(&client);
    let copy = client.snapshots(ZONE).unwrap()[0]["id"].as_str().unwrap().to_string();
    client.delete_record(ZONE, find(&client, "ftp.example.com", "A")["id"].as_str().unwrap(), None).unwrap();
    client.create_record(ZONE, &json!({"type": "TXT", "name": "new", "content": "x"})).unwrap();
    let changed = essence(&client);

    // A copy that asks for something Cloudflare refuses must leave everything as it was.
    let file = dir.0.join("copies").join(ZONE).join("5.dat");
    let mut broken: Value = serde_json::from_slice(&open(&std::fs::read(file.with_file_name(format!("{copy}.dat"))).unwrap()).unwrap()).unwrap();
    broken["records"].as_array_mut().unwrap().push(json!({"id": "x", "type": "A", "name": "www.example.com", "content": "192.0.2.1"}));
    std::fs::write(&file, seal(broken.to_string().as_bytes()).unwrap()).unwrap();
    let diff = client.compare(ZONE, "5").unwrap();
    assert!(client.restore(ZONE, "5", diff["fingerprint"].as_str().unwrap()).is_err());
    assert_eq!(essence(&client), changed);

    let diff = client.compare(ZONE, &copy).unwrap();
    let restored = id_of(&client.restore(ZONE, &copy, diff["fingerprint"].as_str().unwrap()).unwrap());
    assert_eq!(essence(&client), original);
    client.undo(&restored).unwrap();
    assert_eq!(essence(&client), changed);
}

#[test]
fn records_managed_by_cloudflare_are_never_written() {
    let (client, dir) = setup();
    let now = records(&client);
    let locked = |mut r: Value| { r["meta"] = json!({"read_only": true}); r };
    let copy = |id: &str, records: Vec<Value>| std::fs::write(dir.0.join("copies").join(ZONE).join(format!("{id}.dat")), seal(json!({"time": 1, "records": records}).to_string().as_bytes()).unwrap()).unwrap();
    // Managed then, unlocked now: the same record, so nothing to do.
    copy("1", now.iter().cloned().map(locked).collect());
    let same = client.compare(ZONE, "1").unwrap();
    assert_eq!((&same["remove"], &same["add"], &same["skipped"]), (&json!([]), &json!([]), &json!([])));
    // Managed then, gone now: can't be written, but the person is told.
    let mut extra = now.clone();
    extra.push(locked(json!({"id": "gone", "type": "MX", "name": "example.com", "content": "route1.example.net", "priority": 1})));
    copy("2", extra);
    let gone = client.compare(ZONE, "2").unwrap();
    assert_eq!((gone["add"].as_array().unwrap().len(), gone["skipped"].as_array().unwrap().len()), (0, 1));
}

#[test]
fn undoing_an_old_setting_never_overwrites_a_newer_one() {
    let (client, _dir) = setup();
    let set = |v: &str| id_of(&client.set_setting(ZONE, "ssl", &json!(v)).unwrap());
    let old = set("strict");
    set("off");
    assert_eq!(client.undo(&old).unwrap_err().kind, Kind::Conflict);
    let off = id_of(&client.set_dnssec(ZONE, false).unwrap());
    client.set_dnssec(ZONE, true).unwrap();
    assert_eq!(client.undo(&off).unwrap_err().kind, Kind::Conflict);
    assert_eq!(client.zone(ZONE).unwrap()["dnssec"]["status"], "active");
}

#[test]
fn health_never_suggests_blocking_mail_on_a_domain_that_uses_it() {
    let (client, _dir) = setup();
    const NET: &str = "00000000000000000000000000000003";
    let policy = || client.zone(NET).unwrap()["issues"].as_array().unwrap().iter().find(|i| i["title"] == "No DMARC record").unwrap()["fix"]["content"].clone();
    assert_eq!(policy(), "v=DMARC1; p=reject");
    for record in [json!({"type": "TXT", "name": "@", "content": "v=spf1 include:_spf.google.com ~all"}), json!({"type": "MX", "name": "news", "content": "mail.example.com", "priority": 5})] {
        let id = id_of(&client.create_record(NET, &record).unwrap());
        assert_eq!(policy(), "v=DMARC1; p=none", "{record}");
        assert!(client.zone(NET).unwrap()["issues"].as_array().unwrap().iter().all(|i| i["fix"]["content"] != "v=spf1 -all"));
        client.undo(&id).unwrap();
    }
}

#[test]
fn a_damaged_history_file_loses_only_the_damaged_part() {
    let (client, dir) = setup();
    let create = |name: &str| id_of(&client.create_record(ZONE, &json!({"type": "A", "name": name, "content": "192.0.2.1"})).unwrap());
    let first = create("one");
    let file = dir.0.join("history.dat");
    let mut bytes = std::fs::read(&file).unwrap();
    bytes.extend(b"{\"id\":\"cut-short\",\"zone_id\":\"\xff");
    std::fs::write(&file, bytes).unwrap();
    let second = create("two");
    client.undo(&second).unwrap();
    client.undo(&first).unwrap();
    assert!(client.history().iter().all(|e| e["zone_id"].is_string() && e["time"].is_u64()));
}

#[test]
fn a_change_whose_reply_was_lost_can_still_be_undone() {
    let (client, dir) = setup();
    let original = essence(&client);
    let file = dir.0.join("history.dat");
    let forget_reply = || {
        let text = std::fs::read_to_string(&file).unwrap();
        let kept: Vec<_> = text.lines().filter(|l| open_line(l).is_some_and(|l| !l.contains("\"state\""))).collect();
        std::fs::write(&file, kept.join("\n")).unwrap();
    };
    let txt = id_of(&client.create_record(ZONE, &json!({"type": "TXT", "name": "t", "content": "hello"})).unwrap());
    forget_reply();
    client.undo(&txt).unwrap();
    let ftp = find(&client, "ftp.example.com", "A");
    let edit = id_of(&client.update_record(ZONE, ftp["id"].as_str().unwrap(), &json!({"content": "192.0.2.66"}), None).unwrap());
    forget_reply();
    client.undo(&edit).unwrap();
    assert_eq!(essence(&client), original);
}

/// The Store listing says nothing can be bought in the app.
#[test]
fn nothing_can_be_bought() {
    let catalog: Vec<Value> = serde_json::from_str(include_str!("../catalog.json")).unwrap();
    assert!(catalog.len() > 3000);
    for op in &catalog {
        let (method, path, title) = (op["method"].as_str().unwrap(), op["path"].as_str().unwrap().to_lowercase(), op["title"].as_str().unwrap());
        let words = ["billing", "payment", "invoice", "monetization", "pay-per-", "topup"];
        assert!(!words.iter().any(|w| path.contains(w)), "{method} {path}: {title}");
        if method != "GET" {
            let needs_billing = op["needs"].as_array().into_iter().flatten().any(|n| n == "Billing Write");
            let subscribes = path.split('/').any(|p| p == "subscription" || p == "subscriptions") && !path.contains("/event_subscriptions/");
            let registers = path.contains("/registrar") && !path.ends_with("-check");
            assert!(!needs_billing && !subscribes && !registers, "{method} {path}: {title}");
            assert!(op["body"].get("plan").is_none(), "{method} {path}: {title}");
        }
    }
    let (client, _dir) = setup();
    let zone = json!({"zone_id": ZONE});
    for body in [json!({"plan": {"id": "x"}}), json!({"Plan": {"id": "x"}}), json!({"paused": false, "RATE_PLAN": {}})] {
        let error = client.request("PATCH", "/zones/{zone_id}", &zone, &Value::Null, &body).unwrap_err();
        assert!(error.message.contains("Plans can only"), "{}", error.message);
    }
    assert_eq!(client.request("POST", "/zones/{zone_id}/subscription", &zone, &Value::Null, &json!({})).unwrap_err().kind, Kind::Invalid);
    assert!(client.history().is_empty());
}

#[test]
fn nothing_readable_is_left_on_disk_and_old_files_are_converted() {
    let (client, dir) = setup();
    client.overview().unwrap();
    records(&client);
    client.create_record(ZONE, &json!({"type": "TXT", "name": "t", "content": "very-recognisable"})).unwrap();
    let files = |dir: &std::path::Path| {
        fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
            for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if f.path().is_dir() { walk(&f.path(), out) } else { out.push(f.path()) }
            }
        }
        let mut out = Vec::new();
        walk(dir, &mut out);
        out
    };
    assert!(files(&dir.0).len() >= 3);
    for file in files(&dir.0) {
        let bytes = std::fs::read(&file).unwrap();
        for word in ["example.com", "192.0.2.10", "very-recognisable"] {
            assert!(!bytes.windows(word.len()).any(|w| w == word.as_bytes()), "{word} is readable in {}", file.display());
        }
    }

    // Files from version 1.3 and earlier are read, encrypted, and then removed.
    let (_, old) = setup();
    let copies = old.0.join("copies").join(ZONE);
    std::fs::create_dir_all(&copies).unwrap();
    std::fs::write(copies.join("1000.json"), json!({"time": 1000, "records": [], "dnssec": null}).to_string()).unwrap();
    std::fs::write(old.0.join("history.jsonl"), "{\"id\":\"1-1\",\"time\":1,\"zone_id\":\"z\",\"zone\":\"example.com\",\"action\":\"create\",\"before\":null}\n{\"id\":\"1-1\",\"state\":\"done\"}\n").unwrap();
    let client = Client::sample(&old.0);
    assert_eq!((client.history().len(), &client.history()[0]["state"], &client.snapshots(ZONE).unwrap()[0]["id"]), (1, &json!("done"), &json!("1000")));
    assert!(files(&old.0).iter().all(|f| f.extension().unwrap() == "dat"), "{:?}", files(&old.0));
}

#[test]
fn altered_copies_are_rejected() {
    let (client, dir) = setup();
    records(&client);
    let id = client.snapshots(ZONE).unwrap()[0]["id"].as_str().unwrap().to_string();
    let file = dir.0.join("copies").join(ZONE).join(format!("{id}.dat"));
    let mut bytes = std::fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    std::fs::write(&file, bytes).unwrap();
    assert_eq!(client.compare(ZONE, &id).unwrap_err().kind, Kind::NotFound);
}

/// Changes a record the way the Cloudflare website would, without this app's history.
fn change_elsewhere(client: &Client, change: impl FnOnce(&Client)) {
    client.without_history(change);
}

#[test]
fn changes_made_elsewhere_are_noticed_and_own_changes_are_not() {
    let (client, _dir) = setup();
    let outside = |client: &Client| client.zone(ZONE).unwrap()["outside"].as_array().unwrap().clone();
    assert!(outside(&client).is_empty(), "nothing to compare with the first time");
    // Everything this app does itself stays quiet, including several changes before looking again.
    let ftp = find(&client, "ftp.example.com", "A");
    let edit = client.update_record(ZONE, ftp["id"].as_str().unwrap(), &json!({"content": "192.0.2.50"}), None).unwrap();
    client.create_record(ZONE, &json!({"type": "A", "name": "mine", "content": "192.0.2.1"})).unwrap();
    client.undo(&id_of(&edit)).unwrap();
    client.delete_record(ZONE, find(&client, "mine.example.com", "A")["id"].as_str().unwrap(), None).unwrap();
    assert!(outside(&client).is_empty(), "{:?}", outside(&client));

    change_elsewhere(&client, |c| {
        c.create_record(ZONE, &json!({"type": "A", "name": "sneaky", "content": "203.0.113.66"})).unwrap();
        c.update_record(ZONE, find(c, "example.com", "MX")["id"].as_str().unwrap(), &json!({"content": "evil.example"}), None).unwrap();
        c.create_record(ZONE, &json!({"type": "TXT", "name": "_acme-challenge", "content": "routine"})).unwrap();
    });
    let found = outside(&client);
    assert_eq!((found.len(), &found[0]["before"]["count"]), (1, &json!(2)));
    assert_eq!(found[0]["before"]["change"][0]["changes"][0]["to"], "evil.example");
    assert_eq!(outside(&client).len(), 1, "looking again doesn't report it twice");
    client.mark_seen(ZONE);
    assert!(outside(&client).is_empty());
    assert!(client.history().iter().any(|e| e["action"] == "outside"), "it stays in the history");
}

#[test]
fn several_changes_happen_together_and_undo_together() {
    let (client, _dir) = setup();
    let original = essence(&client);
    let id = |name: &str, kind: &str| find(&client, name, kind)["id"].clone();
    let request = json!({
        "delete": [id("example.com", "CAA")],
        "change": [{"id": id("ftp.example.com", "A"), "changes": {"proxied": true, "ttl": 1}}, {"id": id("example.com", "MX"), "changes": {"proxied": true}}],
        "add": [{"type": "A", "name": "new", "content": "192.0.2.7"}, {"type": "A", "name": "ftp", "content": "192.0.2.10", "proxied": false}, {"type": "A", "name": "www", "content": "192.0.2.8"}],
    });
    let preview = client.preview_batch(ZONE, &request).unwrap();
    let count = |name: &str| preview[name].as_array().unwrap().len();
    assert_eq!((count("remove"), count("change"), count("add"), count("skipped")), (1, 1, 1, 3), "{}", preview["skipped"]);
    assert_eq!(essence(&client), original, "a preview changes nothing");

    let stale = preview["fingerprint"].as_str().unwrap().to_string();
    let other = client.create_record(ZONE, &json!({"type": "TXT", "name": "other", "content": "x"})).unwrap();
    assert_eq!(client.apply_batch(ZONE, "Test", &request, &stale).unwrap_err().kind, Kind::Conflict);
    client.undo(&id_of(&other)).unwrap();

    let preview = client.preview_batch(ZONE, &request).unwrap();
    let done = client.apply_batch(ZONE, "Test", &request, preview["fingerprint"].as_str().unwrap()).unwrap();
    assert_eq!(client.history()[0]["before"]["title"], "Test");
    // An unrelated change afterwards doesn't get in the way of undoing.
    let later = client.create_record(ZONE, &json!({"type": "TXT", "name": "later", "content": "x"})).unwrap();
    client.undo(&id_of(&done)).unwrap();
    client.undo(&id_of(&later)).unwrap();
    assert_eq!(essence(&client), original);
    assert!(client.zone(ZONE).unwrap()["outside"].as_array().unwrap().is_empty(), "own changes never raise an alert");
}

#[test]
fn records_can_be_copied_to_another_domain() {
    let (client, _dir) = setup();
    const NET: &str = "00000000000000000000000000000003";
    let ids: Vec<_> = records(&client).iter().filter(|r| r["type"] != "A").map(|r| r["id"].clone()).collect();
    let request = client.copy_records(ZONE, &json!(ids), NET, true).unwrap();
    let preview = client.preview_batch(NET, &request).unwrap();
    client.apply_batch(NET, "Copied", &request, preview["fingerprint"].as_str().unwrap()).unwrap();
    let copied = client.zone(NET).unwrap()["records"].as_array().unwrap().clone();
    let value = |kind: &str| copied.iter().find(|r| r["type"] == kind).map(|r| (r["name"].as_str().unwrap().to_string(), r["content"].as_str().unwrap().to_string())).unwrap();
    assert_eq!(value("CNAME"), ("www.example.net".into(), "example.net".into()));
    assert_eq!(value("MX"), ("example.net".into(), "mail.example.net".into()));
    assert_eq!(value("CAA").0, "example.net");
    assert_eq!(client.copy_records(ZONE, &json!(ids), NET, false).unwrap()["add"].as_array().unwrap().iter().find(|r| r["type"] == "MX").unwrap()["content"], "mail.example.com");
    assert_eq!(records(&client).len(), 6, "the original domain is unchanged");
}

#[test]
fn email_setups_replace_what_they_must_and_keep_the_rest() {
    let (client, _dir) = setup();
    let original = essence(&client);
    let run = |provider: &str, values: Value| {
        let setup = client.email_setup(ZONE, provider, &values)?;
        let preview = client.preview_batch(ZONE, &setup["request"])?;
        client.apply_batch(ZONE, setup["title"].as_str().unwrap(), &setup["request"], preview["fingerprint"].as_str().unwrap()).map(|done| (setup, done))
    };
    let texts = |client: &Client, name: &str| records(client).iter().filter(|r| r["name"] == name && r["type"] == "TXT").map(|r| r["content"].as_str().unwrap().replace('"', "")).collect::<Vec<_>>();
    let mail = |client: &Client| records(client).iter().filter(|r| r["type"] == "MX").map(|r| (r["content"].as_str().unwrap().to_string(), r["priority"].as_u64().unwrap())).collect::<Vec<_>>();

    // Google: one mail server, and the existing SPF record is extended instead of doubled.
    let (setup, google) = run("google", json!({"dkim": "\"v=DKIM1; k=rsa; p=abc\"", "verification": "google-site-verification=xyz"})).unwrap();
    assert!(setup["notes"][0].as_str().unwrap().contains("instead of mail.example.com"));
    assert_eq!(mail(&client), [("smtp.google.com".into(), 1)]);
    let mut root = texts(&client, "example.com");
    root.sort();
    assert_eq!(root, ["google-site-verification=xyz", "v=spf1 mx include:_spf.google.com -all"]);
    assert_eq!(texts(&client, "_dmarc.example.com"), ["v=DMARC1; p=none"]);
    assert_eq!(texts(&client, "google._domainkey.example.com"), ["v=DKIM1; k=rsa; p=abc"]);
    let again = client.email_setup(ZONE, "google", &json!({"dkim": "v=DKIM1; k=rsa; p=abc"})).unwrap();
    assert_eq!(client.preview_batch(ZONE, &again["request"]).unwrap()["add"], json!([]), "running it twice changes nothing");
    client.undo(&id_of(&google)).unwrap();
    assert_eq!(essence(&client), original);

    // Microsoft: its own address per domain, and mail names are never proxied.
    let values = json!({"mx": "example-com.o-v1.mx.microsoft.", "dkim1": "selector1-example-com._domainkey.contoso.a-v1.dkim.mail.microsoft", "dkim2": "selector2-example-com._domainkey.contoso.a-v1.dkim.mail.microsoft"});
    run("microsoft", values).unwrap();
    assert_eq!(mail(&client), [("example-com.o-v1.mx.microsoft".into(), 0)]);
    for name in ["autodiscover.example.com", "selector1._domainkey.example.com", "selector2._domainkey.example.com"] {
        assert_eq!(find(&client, name, "CNAME")["proxied"], false, "{name}");
    }

    for (provider, values, expected) in [
        ("microsoft", json!({}), "admin center"), ("microsoft", json!({"mx": "evil.example"}), "admin center"),
        ("microsoft", json!({"mx": "x.mail.protection.outlook.com", "dkim1": "x.onmicrosoft.com"}), "both DKIM"),
        ("google", json!({"dkim": "hello"}), "DKIM key"), ("google", json!({"verification": "MS=1"}), "starts with"), ("other", json!({}), "Unknown"),
    ] {
        let error = client.email_setup(ZONE, provider, &values).unwrap_err();
        assert!(error.kind == Kind::Invalid && error.message.contains(expected), "{provider} {values}: {}", error.message);
    }
    client.create_record(ZONE, &json!({"type": "TXT", "name": "@", "content": "v=spf1 -all"})).unwrap();
    assert!(client.email_setup(ZONE, "google", &json!({})).unwrap_err().message.contains("more than one SPF"));
}

#[test]
fn the_sample_account_shows_an_outside_change() {
    let (client, _dir) = setup();
    let zone = client.zone("00000000000000000000000000000002").unwrap();
    assert_eq!(zone["outside"][0]["before"]["count"], 2);
    assert!(client.zone(ZONE).unwrap()["outside"].as_array().unwrap().is_empty());
}

#[test]
fn email_setup_works_next_to_a_root_cname_and_keeps_googles_older_servers() {
    const NET: &str = "00000000000000000000000000000003";
    let (client, _dir) = setup();
    let all = |client: &Client| client.zone(NET).unwrap()["records"].as_array().unwrap().clone();
    for record in all(&client) {
        client.delete_record(NET, record["id"].as_str().unwrap(), None).unwrap();
    }
    client.create_record(NET, &json!({"type": "CNAME", "name": "@", "content": "site.pages.dev", "proxied": true})).unwrap();
    let kinds = |preview: &Value| preview["add"].as_array().unwrap().iter().map(|r| r["type"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let setup = client.email_setup(NET, "google", &json!({})).unwrap();
    let preview = client.preview_batch(NET, &setup["request"]).unwrap();
    assert_eq!((kinds(&preview), &preview["skipped"]), (vec!["MX".into(), "TXT".into(), "TXT".into()], &json!([])));
    client.apply_batch(NET, "Set up", &setup["request"], preview["fingerprint"].as_str().unwrap()).unwrap();
    let clash = client.preview_batch(NET, &json!({"add": [{"type": "A", "name": "@", "content": "192.0.2.1"}]})).unwrap();
    assert_eq!(clash["skipped"].as_array().unwrap().len(), 1);

    let mx = all(&client).into_iter().find(|r| r["type"] == "MX").unwrap();
    client.update_record(NET, mx["id"].as_str().unwrap(), &json!({"content": "aspmx.l.google.com"}), None).unwrap();
    let again = client.email_setup(NET, "google", &json!({})).unwrap();
    assert_eq!(again["request"], json!({"delete": [], "change": [], "add": []}));
    assert!(!again["notes"].to_string().contains("instead of"));
}
