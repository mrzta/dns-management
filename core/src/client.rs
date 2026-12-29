use crate::history::History;
use crate::http::{Https, Offline, Request, Transport};
use crate::sample::SampleAccount;
use crate::snapshots::Snapshots;
use crate::{analysis, catalog, records, setups};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Auth,
    Permission,
    RateLimit,
    Network,
    Invalid,
    Conflict,
    NotFound,
    Api,
}

#[derive(Debug, Clone)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
}

type Result<T> = std::result::Result<T, Error>;

fn invalid(message: impl Into<String>) -> Error {
    Error::new(Kind::Invalid, message)
}

/// Optional features: id, title, API path under the zone, token permission that unlocks it.
const FEATURES: [(&str, &str, &str, &str); 14] = [
    ("dnssec", "DNSSEC", "dnssec", "DNS"),
    ("settings", "Zone settings", "settings", "Zone Settings"),
    ("certificates", "SSL certificates", "ssl/certificate_packs", "SSL and Certificates"),
    ("rulesets", "WAF and rules", "rulesets", "Zone WAF"),
    ("access_rules", "IP access rules", "firewall/access_rules/rules", "Firewall Services"),
    ("page_rules", "Page Rules", "pagerules", "Page Rules"),
    ("email_routing", "Email Routing", "email/routing", "Email Routing Rules"),
    ("worker_routes", "Worker routes", "workers/routes", "Workers Routes"),
    ("load_balancers", "Load balancers", "load_balancers", "Load Balancers"),
    ("health_checks", "Health checks", "healthchecks", "Health Checks"),
    ("waiting_rooms", "Waiting rooms", "waiting_rooms", "Waiting Rooms"),
    ("snippets", "Snippets", "snippets", "Snippets"),
    ("page_shield", "Page Shield", "page_shield", "Page Shield"),
    ("bot_management", "Bot protection", "bot_management", "Bot Management"),
];

/// Settings shown in the app. Cloudflare wants them read one by one.
const SETTINGS: [&str; 22] = [
    "ssl", "always_use_https", "automatic_https_rewrites", "min_tls_version", "tls_1_3", "opportunistic_encryption", "security_level", "browser_check",
    "email_obfuscation", "hotlink_protection", "development_mode", "cache_level", "browser_cache_ttl", "always_online", "brotli", "http2", "http3", "0rtt",
    "ipv6", "websockets", "rocket_loader", "ip_geolocation",
];

pub struct Client {
    transport: Arc<dyn Transport>,
    history: History,
    snapshots: Snapshots,
    offline: bool,
    global_key: bool,
    zone_names: Mutex<HashMap<String, String>>,
}

impl Client {
    pub fn connect(key: &str, email: Option<&str>, data_dir: &Path) -> Result<Self> {
        let key = key.trim();
        let email = email.map(str::trim).filter(|e| !e.is_empty());
        if key.is_empty() {
            return Err(invalid("Paste your Cloudflare key first."));
        }
        if !key.chars().all(|c| c.is_ascii_graphic()) || key.len() < 20 {
            return Err(invalid("That doesn't look like a Cloudflare key. Copy it again, without spaces or extra lines."));
        }
        let global_key = is_global_key(key);
        if global_key && email.is_none() {
            return Err(invalid("This is a Global API Key, so your Cloudflare login email is needed too."));
        }
        let transport = Https::new(key, email.filter(|_| global_key));
        Ok(Self::with(Arc::new(transport), global_key, data_dir))
    }

    pub fn sample(data_dir: &Path) -> Self {
        let client = Self::with(Arc::new(SampleAccount::new()), false, data_dir);
        // As if example.org was last looked at yesterday, and someone has changed it since.
        const CHANGED: &str = "00000000000000000000000000000002";
        if client.snapshots.latest(CHANGED).is_none() && let Ok(mut records) = client.get_all(&format!("zones/{CHANGED}/dns_records"), 500) {
            records.retain(|r| r["type"] != "AAAA");
            for record in records.iter_mut().filter(|r| r["name"] == "nas.example.org") {
                record["content"] = json!("192.168.1.4");
            }
            client.snapshots.seed(CHANGED, &records);
        }
        client
    }

    fn with(transport: Arc<dyn Transport>, global_key: bool, data_dir: &Path) -> Self {
        Self {
            transport,
            history: History::new(data_dir),
            snapshots: Snapshots::new(data_dir),
            offline: false,
            global_key,
            zone_names: Mutex::default(),
        }
    }

    /// Shows the last local copies, view only.
    pub fn offline(data_dir: &Path) -> Self {
        Self { offline: true, ..Self::with(Arc::new(Offline), false, data_dir) }
    }

    /// For tests: runs changes as if they were made somewhere else.
    #[doc(hidden)]
    pub fn without_history(&self, work: impl FnOnce(&Client)) {
        let elsewhere = std::env::temp_dir().join(format!("dnscore-elsewhere-{}-{:p}", std::process::id(), self));
        let other = Client { transport: self.transport.clone(), history: History::new(&elsewhere), snapshots: Snapshots::new(&elsewhere), offline: false, global_key: false, zone_names: Mutex::default() };
        work(&other);
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    // ---- HTTP -----------------------------------------------------------

    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Result<String> {
        let mut attempt = 0;
        let response = loop {
            let response = self.transport.send(&Request { method, path, body }).map_err(|e| {
                Error::new(Kind::Network, format!("Couldn't reach Cloudflare. Check your internet connection. ({e})"))
            })?;
            attempt += 1;
            if response.status != 429 || attempt == 3 {
                break response;
            }
            std::thread::sleep(Duration::from_secs(response.retry_after.unwrap_or(2).clamp(1, 10)));
        };
        if (200..300).contains(&response.status) {
            return Ok(response.body);
        }
        let json: Value = serde_json::from_str(&response.body).unwrap_or_default();
        let details: Vec<String> = json["errors"].as_array().into_iter().flatten().map(|e| {
            let chain: Vec<_> = e["error_chain"].as_array().into_iter().flatten().filter_map(|c| c["message"].as_str()).collect();
            [vec![e["message"].as_str().unwrap_or("Unknown error")], chain].concat().join(": ")
        }).collect();
        let detail = details.join(" ");
        Err(match response.status {
            401 => Error::new(Kind::Auth, "Cloudflare didn't accept this key."),
            // Cloudflare also answers 403 when a plan lacks the feature, and then says so.
            403 if !detail.is_empty() && !json["errors"].as_array().into_iter().flatten().any(|e| matches!(e["code"].as_i64(), Some(403 | 9106 | 9109 | 10000 | 10001))) => {
                Error::new(Kind::Permission, format!("Cloudflare refused this: {detail}"))
            }
            403 => Error::new(Kind::Permission, "Your key doesn't have permission for this."),
            404 => Error::new(Kind::NotFound, format!("Cloudflare couldn't find that. {detail}")),
            429 => Error::new(Kind::RateLimit, "Cloudflare is asking us to slow down. Try again in a few minutes."),
            // Like a dropped connection: the key is fine, and a change may or may not have gone through.
            500.. => Error::new(Kind::Network, "Cloudflare is having problems right now. Try again shortly."),
            _ if detail.is_empty() => Error::new(Kind::Api, format!("Cloudflare returned an error (HTTP {}).", response.status)),
            _ => Error::new(Kind::Api, detail),
        })
    }

    fn json(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let text = self.send(method, path, body)?;
        serde_json::from_str(&text).map_err(|_| Error::new(Kind::Api, "Cloudflare sent a reply this app doesn't understand."))
    }

    fn get(&self, path: &str) -> Result<Value> {
        Ok(self.json("GET", path, None)?["result"].take())
    }

    fn get_all(&self, path: &str, per_page: u32) -> Result<Vec<Value>> {
        let mut out = Vec::new();
        for page in 1u64.. {
            let mut reply = self.json("GET", &format!("{path}?per_page={per_page}&page={page}"), None)?;
            if let Value::Array(items) = reply["result"].take() {
                out.extend(items);
            }
            if page >= reply["result_info"]["total_pages"].as_u64().unwrap_or(1) {
                break;
            }
        }
        Ok(out)
    }

    // ---- Reading ----------------------------------------------------------

    /// Checks the key and lists every zone it can see.
    pub fn overview(&self) -> Result<Value> {
        if self.offline {
            let mut saved = self.snapshots.overview().ok_or_else(|| Error::new(Kind::NotFound, format!("There's no offline copy on this {} yet.", crate::DEVICE)))?;
            for zone in saved["zones"].as_array_mut().into_iter().flatten() {
                zone["can_edit"] = json!(false);
            }
            saved["key"]["type"] = json!("offline");
            return Ok(saved);
        }
        let mut key = json!({"type": if self.global_key { "global" } else { "token" }});
        if !self.global_key {
            // Account-owned tokens can't use this endpoint, so the zone list below decides.
            if let Ok(token) = self.get("user/tokens/verify") {
                key["expires_on"] = token["expires_on"].clone();
            }
        }
        let mut zones = self.get_all("zones", 50).map_err(|e| match e.kind {
            Kind::Auth | Kind::Permission | Kind::Api => Error::new(Kind::Auth, "Cloudflare didn't accept this key. Check that you copied all of it and that it hasn't expired or been deleted."),
            _ => e,
        })?;
        zones.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        let mut names = self.zone_names.lock().unwrap_or_else(|e| e.into_inner());
        let zones: Vec<Value> = zones.iter().map(|z| {
            if let (Some(id), Some(name)) = (z["id"].as_str(), z["name"].as_str()) {
                names.insert(id.into(), name.into());
            }
            slim_zone(z)
        }).collect();
        let overview = json!({"key": key, "zones": zones});
        self.snapshots.save_overview(&overview);
        Ok(overview)
    }

    /// Everything the app shows for one zone.
    pub fn zone(&self, zone_id: &str) -> Result<Value> {
        let id = check_id(zone_id)?;
        if self.offline {
            let mut saved = self.snapshots.latest(id).ok_or_else(|| Error::new(Kind::NotFound, "There's no offline copy of this domain."))?;
            saved["zone"]["can_edit"] = json!(false);
            saved["issues"] = analysis::issues(&saved["zone"], saved["records"].as_array().map_or(&[], Vec::as_slice)).into();
            return Ok(saved);
        }
        let (zone, records, dnssec) = std::thread::scope(|s| {
            let zone = s.spawn(|| self.get(&format!("zones/{id}")));
            let dnssec = s.spawn(|| self.get(&format!("zones/{id}/dnssec")));
            let records = self.get_all(&format!("zones/{id}/dns_records"), 500);
            (join(zone), records, join(dnssec))
        });
        let zone = slim_zone(&zone?);
        let mut records = records?;
        records.sort_by_key(|r| {
            let name = r["name"].as_str().unwrap_or_default().to_string();
            (name != zone["dns_name"].as_str().unwrap_or_default(), name, r["type"].as_str().unwrap_or_default().to_string())
        });
        let dnssec = dnssec.unwrap_or(Value::Null);
        let issues = analysis::issues(&zone, &records);
        self.note_outside_changes(id, &zone, &records);
        let saved = self.snapshots.save(id, &zone, &records, &dnssec);
        Ok(json!({"zone": zone, "records": records, "dnssec": dnssec, "issues": issues, "local_copy": saved, "outside": self.outside_changes(id)}))
    }

    fn settings(&self, zone_id: &str) -> Result<Value> {
        let read = |name: &str| self.get(&format!("zones/{zone_id}/settings/{name}"));
        let first = read(SETTINGS[0])?; // stops here when the key lacks permission
        let mut all = vec![first];
        for group in SETTINGS[1..].chunks(7) {
            let found: Vec<_> = std::thread::scope(|s| {
                let jobs: Vec<_> = group.iter().map(|name| s.spawn(move || read(name))).collect();
                jobs.into_iter().map(join).collect()
            });
            // A setting that isn't available on this plan is simply left out.
            for setting in found {
                match setting {
                    Ok(setting) => all.push(setting),
                    Err(e) if matches!(e.kind, Kind::Network | Kind::RateLimit) => return Err(e),
                    Err(_) => {}
                }
            }
        }
        Ok(all.into())
    }

    /// Compares with the last local copy. Whatever this app didn't do itself goes into the history,
    /// so the person finds out even if they weren't looking.
    fn note_outside_changes(&self, zone_id: &str, zone: &Value, records: &[Value]) {
        let Some(last) = self.snapshots.latest(zone_id) else { return };
        let known = last["records"].as_array().cloned().unwrap_or_default();
        let mut found = records::plan(&known, records);
        // Certificate tools add and remove these all the time.
        let routine = |r: &Value| r["type"] == "TXT" && r["name"].as_str().is_some_and(|n| n.starts_with("_acme-challenge."));
        found.remove.retain(|r| !routine(r));
        found.add.retain(|r| !routine(r));
        found.change.retain(|(_, r)| !routine(r));
        if found.total() == 0 {
            return;
        }
        let since = last["time"].as_u64().unwrap_or_default();
        let ours: Vec<Value> = self.history.list().into_iter()
            .take_while(|e| e["time"].as_u64().unwrap_or_default() >= since)
            .filter(|e| e["zone_id"] == zone_id && e["state"] != "failed" && e["action"] != "outside").collect();
        if ours.iter().any(|e| e["action"] == "request") {
            return; // the advanced page can change any record, without saying which
        }
        let result = |e: &Value| if e["after"].is_null() { e["intended"].clone() } else { e["after"].clone() };
        let batches: Vec<_> = ours.iter().filter(|e| matches!(e["action"].as_str(), Some("batch" | "restore"))).map(|e| records::Plan::read(&e["before"])).collect();
        let made = |r: &Value| ours.iter().any(|e| records::same(&result(e), r)) || batches.iter().any(|b| b.add.iter().chain(b.change.iter().map(|(_, to)| to)).any(|x| records::same(x, r)));
        let removed = |r: &Value| ours.iter().any(|e| records::same(&e["before"], r)) || batches.iter().any(|b| b.remove.iter().chain(b.change.iter().map(|(from, _)| from)).any(|x| records::same(x, r)));
        found.add.retain(|r| !made(r));
        found.change.retain(|(_, to)| !made(to));
        found.remove.retain(|r| !removed(r));
        if found.total() == 0 {
            return;
        }
        let mut details = found.describe();
        details["since"] = json!(since);
        details["count"] = json!(found.total());
        if let Ok(entry) = self.history.begin(zone_id, zone["name"].as_str().unwrap_or_default(), "outside", &details, &Value::Null) {
            self.history.finish(&entry, json!({"state": "done"}));
        }
    }

    /// Changes made outside this app that the person hasn't confirmed seeing.
    fn outside_changes(&self, zone_id: &str) -> Vec<Value> {
        self.history.list().into_iter().filter(|e| e["action"] == "outside" && e["zone_id"] == zone_id && e["seen"].is_null()).collect()
    }

    pub fn mark_seen(&self, zone_id: &str) {
        for entry in self.outside_changes(zone_id) {
            self.history.finish(entry["id"].as_str().unwrap_or_default(), json!({"seen": true}));
        }
    }

    /// Finds out which optional features the key can read.
    pub fn features(&self, zone_id: &str) -> Result<Value> {
        let id = check_id(zone_id)?;
        let results: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = FEATURES.iter().map(|f| s.spawn(move || if f.0 == "settings" { self.settings(id) } else { self.get(&format!("zones/{id}/{}", f.2)) })).collect();
            jobs.into_iter().map(join).collect()
        });
        Ok(FEATURES.iter().zip(results).map(|(&(id, title, _, permission), result)| {
            let (state, data) = match result {
                Ok(data) => ("available", data),
                Err(e) if matches!(e.kind, Kind::Auth | Kind::Permission) => ("locked", Value::Null),
                Err(e) if matches!(e.kind, Kind::Network | Kind::RateLimit) => ("error", json!(e.message)),
                Err(_) => ("unavailable", Value::Null),
            };
            json!({"id": id, "title": title, "state": state, "permission": permission, "data": data})
        }).collect())
    }

    pub fn export(&self, zone_id: &str) -> Result<String> {
        self.send("GET", &format!("zones/{}/dns_records/export", check_id(zone_id)?), None)
    }

    /// Newest first. Edits also list what changed.
    pub fn history(&self) -> Vec<Value> {
        self.history.list().into_iter().map(|mut entry| {
            if entry["action"] == "update" {
                let after = if entry["after"].is_null() { &entry["intended"] } else { &entry["after"] };
                entry["changes"] = records::differences(&entry["before"], after).into();
            }
            entry
        }).collect()
    }

    pub fn snapshots(&self, zone_id: &str) -> Result<Vec<Value>> {
        Ok(self.snapshots.list(check_id(zone_id)?))
    }

    /// The zone as it is now, and proof that a copy of it is on this device.
    fn zone_with_copy(&self, zone_id: &str) -> Result<Value> {
        let zone = self.zone(zone_id)?;
        if zone["local_copy"] == true { Ok(zone) } else {
            Err(invalid(format!("Couldn't save a copy of these records on this {} first, so nothing was changed. Check your free space.", crate::DEVICE)))
        }
    }

    fn plan(&self, zone_id: &str, snapshot_id: &str) -> Result<(records::Plan, String)> {
        let saved = self.snapshots.load(check_id(zone_id)?, snapshot_id).ok_or_else(|| Error::new(Kind::NotFound, "That copy no longer exists."))?;
        let list = |v: &Value| v["records"].as_array().cloned().unwrap_or_default();
        let current = list(&self.zone_with_copy(zone_id)?);
        Ok((records::plan(&current, &list(&saved)), records::fingerprint(&current)))
    }

    /// Shows what going back to a local copy would change.
    pub fn compare(&self, zone_id: &str, snapshot_id: &str) -> Result<Value> {
        let (plan, fingerprint) = self.plan(zone_id, snapshot_id)?;
        let mut shown = plan.describe();
        shown["skipped"] = json!(plan.skipped);
        shown["fingerprint"] = json!(fingerprint);
        Ok(shown)
    }

    fn zone_name(&self, id: &str) -> Result<String> {
        if let Some(name) = self.zone_names.lock().unwrap_or_else(|e| e.into_inner()).get(id) {
            return Ok(name.clone());
        }
        let zone = self.get(&format!("zones/{id}"))?;
        let name = zone["name"].as_str().ok_or_else(|| Error::new(Kind::NotFound, "Zone not found."))?;
        self.zone_names.lock().unwrap_or_else(|e| e.into_inner()).insert(id.into(), name.into());
        Ok(name.into())
    }

    // ---- Changing -----------------------------------------------------------

    /// Records the change first, then makes it, then records how it went.
    /// `intended` is how things should look afterwards, in case the reply never arrives.
    #[allow(clippy::too_many_arguments)]
    fn change(&self, zone_id: &str, action: &str, before: &Value, intended: &Value, method: &str, path: &str, body: Option<&Value>) -> Result<Value> {
        let zone = self.zone_name(zone_id)?;
        let entry = self.history.begin(zone_id, &zone, action, before, intended).map_err(|e| Error::new(Kind::Api, e))?;
        match self.json(method, path, body) {
            Ok(mut reply) => {
                let after = reply["result"].take();
                self.history.finish(&entry, json!({"state": "done", "after": after}));
                Ok(json!({"history_id": entry, "result": after}))
            }
            Err(e) => {
                // After a network error the change may still have gone through.
                let state = if e.kind == Kind::Network { "unknown" } else { "failed" };
                self.history.finish(&entry, json!({"state": state, "error": e.message}));
                Err(e)
            }
        }
    }

    pub fn prepare_record(&self, zone_id: &str, record: &Value) -> Result<Value> {
        records::prepare(record, &self.zone_name(check_id(zone_id)?)?).map_err(invalid)
    }

    pub fn create_record(&self, zone_id: &str, record: &Value) -> Result<Value> {
        let record = self.prepare_record(zone_id, record)?;
        self.change(zone_id, "create", &Value::Null, &record, "POST", &format!("zones/{zone_id}/dns_records"), Some(&record))
    }

    /// `seen` is the record's modified_on when the person opened it.
    fn current(&self, zone_id: &str, record_id: &str, seen: Option<&str>) -> Result<Value> {
        let current = self.get(&format!("zones/{}/dns_records/{}", check_id(zone_id)?, check_id(record_id)?))?;
        match seen {
            Some(seen) if current["modified_on"] != seen => {
                Err(Error::new(Kind::Conflict, "This record was changed somewhere else since you opened it. Refresh and try again."))
            }
            _ => Ok(current),
        }
    }

    /// Works out how a record will look after an edit, and the exact fields to send.
    /// Only changed fields are sent, so nothing else about the record can be reset.
    pub fn prepare_update(&self, zone_id: &str, before: &Value, changes: &Value) -> Result<(Value, Value)> {
        let mut changes = changes.as_object().cloned().unwrap_or_default();
        changes.retain(|_, v| !v.is_null());
        let old = records::writable(before);
        if changes.get("type").and_then(Value::as_str).is_some_and(|t| !t.eq_ignore_ascii_case(old["type"].as_str().unwrap_or_default())) {
            return Err(invalid("A record's type can't be changed. Delete it and add a new one."));
        }
        if !old["data"].is_null() && !changes.contains_key("data") && changes.get("content").is_some_and(|c| *c != before["content"]) {
            return Err(invalid("This type of record is made of several fields. Change those (data), not the combined value."));
        }
        let mut merged = old.clone();
        if let Some(merged) = merged.as_object_mut() {
            merged.extend(changes);
        }
        let after = self.prepare_record(zone_id, &merged)?;
        let mut patch = json!({});
        for field in records::WRITABLE {
            let (new, was) = (after.get(field), old.get(field));
            if new != was {
                patch[field] = new.cloned().unwrap_or_else(|| match field {
                    "comment" => json!(""),
                    "tags" => json!([]),
                    "settings" => json!({}),
                    "proxied" | "private_routing" => json!(false),
                    _ => Value::Null,
                });
            }
        }
        if patch.as_object().is_none_or(|p| p.is_empty()) {
            return Err(invalid("Nothing was changed."));
        }
        let mut shown = after;
        shown["id"] = before["id"].clone();
        if shown["content"].is_null() && shown["data"] == before["data"] {
            shown["content"] = before["content"].clone();
        }
        Ok((shown, patch))
    }

    pub fn update_record(&self, zone_id: &str, record_id: &str, changes: &Value, seen: Option<&str>) -> Result<Value> {
        let before = self.current(zone_id, record_id, seen)?;
        let (after, patch) = self.prepare_update(zone_id, &before, changes)?;
        self.change(zone_id, "update", &before, &after, "PATCH", &format!("zones/{zone_id}/dns_records/{record_id}"), Some(&patch))
    }

    pub fn delete_record(&self, zone_id: &str, record_id: &str, seen: Option<&str>) -> Result<Value> {
        let before = self.current(zone_id, record_id, seen)?;
        self.change(zone_id, "delete", &before, &Value::Null, "DELETE", &format!("zones/{zone_id}/dns_records/{record_id}"), None)
    }

    /// Goes back to a local copy. `fingerprint` comes from `compare`, so only what the
    /// person reviewed is applied.
    pub fn restore(&self, zone_id: &str, snapshot_id: &str, fingerprint: &str) -> Result<Value> {
        let (plan, now) = self.plan(zone_id, snapshot_id)?;
        if now != fingerprint {
            return Err(Error::new(Kind::Conflict, "These records changed since you compared them. Compare again before restoring."));
        }
        self.apply(zone_id, "Went back to an earlier copy", &plan)
    }

    /// Works out a set of changes: `{"delete": [ids], "change": [{"id", "changes"}], "add": [records]}`.
    fn plan_batch(&self, zone_id: &str, request: &Value) -> Result<(records::Plan, Vec<Value>, String)> {
        let zone = self.zone_with_copy(check_id(zone_id)?)?;
        let current = zone["records"].as_array().cloned().unwrap_or_default();
        let find = |id: &Value| current.iter().find(|r| r["id"] == *id).cloned().ok_or_else(|| Error::new(Kind::Conflict, "One of these records is no longer there. Refresh and try again."));
        let list = |name: &str| request[name].as_array().cloned().unwrap_or_default();
        let (mut plan, mut skipped) = (records::Plan::default(), Vec::new());
        let mut skip = |record: &Value, reason: &str| skipped.push(json!({"record": record, "reason": reason}));
        for id in list("delete") {
            let record = find(&id)?;
            if records::managed(&record) { skip(&record, "managed by Cloudflare") } else { plan.remove.push(record) }
        }
        for item in list("change") {
            let before = find(&item["id"])?;
            if records::managed(&before) {
                skip(&before, "managed by Cloudflare");
                continue;
            }
            match self.prepare_update(zone_id, &before, &item["changes"]) {
                Ok((after, _)) => plan.change.push((before, after)),
                Err(e) if e.kind == Kind::Invalid => skip(&before, &e.message),
                Err(e) => return Err(e),
            }
        }
        for record in list("add") {
            let record = self.prepare_record(zone_id, &record)?;
            let stays = current.iter().filter(|r| !plan.remove.iter().any(|x| x["id"] == r["id"]));
            if stays.clone().any(|r| records::same(r, &record)) || plan.add.iter().any(|r| records::same(r, &record)) {
                skip(&record, "already there");
            } else if stays.clone().any(|r| records::clash(r, &record)) {
                skip(&record, "a CNAME can't share its name with an address or another CNAME");
            } else {
                plan.add.push(record);
            }
        }
        Ok((plan, skipped, records::fingerprint(&current)))
    }

    /// Shows what a set of changes would do, without doing it.
    pub fn preview_batch(&self, zone_id: &str, request: &Value) -> Result<Value> {
        let (plan, skipped, fingerprint) = self.plan_batch(zone_id, request)?;
        let mut shown = plan.describe();
        shown["skipped"] = json!(skipped);
        shown["fingerprint"] = json!(fingerprint);
        Ok(shown)
    }

    /// Makes a set of changes at once, but only if the records are still the ones that were reviewed.
    pub fn apply_batch(&self, zone_id: &str, title: &str, request: &Value, fingerprint: &str) -> Result<Value> {
        let (plan, _, now) = self.plan_batch(zone_id, request)?;
        if now != fingerprint {
            return Err(Error::new(Kind::Conflict, "These records changed since you reviewed this. Look at the changes again."));
        }
        self.apply(zone_id, title, &plan)
    }

    /// Records to add to another domain, with names moved over to it.
    pub fn copy_records(&self, zone_id: &str, ids: &Value, target_id: &str, rewrite: bool) -> Result<Value> {
        let zone = self.zone(check_id(zone_id)?)?;
        let (from, to) = (self.zone_name(zone_id)?, self.zone_name(check_id(target_id)?)?);
        let moved = |name: &str| match name.strip_suffix(from.as_str()) {
            Some("") => Some(to.clone()),
            Some(start) if start.ends_with('.') => Some(format!("{start}{to}")),
            _ => None,
        };
        let add: Vec<_> = zone["records"].as_array().into_iter().flatten()
            .filter(|r| ids.as_array().is_some_and(|ids| ids.contains(&r["id"])) && !records::managed(r))
            .map(|r| {
                let mut record = records::writable(r);
                if let Some(name) = moved(r["name"].as_str().unwrap_or_default()) {
                    record["name"] = json!(name);
                }
                // Values such as mail.old.example, when the person wants them moved too.
                if rewrite && matches!(r["type"].as_str(), Some("CNAME" | "MX" | "NS")) && let Some(content) = moved(record["content"].as_str().unwrap_or_default()) {
                    record["content"] = json!(content);
                }
                record
            }).collect();
        Ok(json!({"add": add}))
    }

    /// The changes a ready-made email setup needs, to review with `preview_batch`.
    pub fn email_setup(&self, zone_id: &str, provider: &str, values: &Value) -> Result<Value> {
        let zone = self.zone(check_id(zone_id)?)?;
        setups::email(provider, &self.zone_name(zone_id)?, zone["records"].as_array().map_or(&[], Vec::as_slice), values).map_err(invalid)
    }

    /// Sends the whole plan at once. Cloudflare applies all of it or none of it.
    fn apply(&self, zone_id: &str, title: &str, plan: &records::Plan) -> Result<Value> {
        if plan.total() == 0 {
            return Err(invalid("There's nothing to change."));
        }
        let deletes: Vec<_> = plan.remove.iter().map(|r| json!({"id": r["id"]})).collect();
        let puts: Vec<_> = plan.change.iter().map(|(from, to)| {
            let mut record = records::writable(to);
            record["id"] = from["id"].clone();
            record
        }).collect();
        let posts: Vec<_> = plan.add.iter().map(records::writable).collect();
        let mut before = plan.describe();
        before["title"] = json!(title);
        before["count"] = json!(plan.total());
        self.change(zone_id, "batch", &before, &Value::Null, "POST", &format!("zones/{zone_id}/dns_records/batch"),
            Some(&json!({"deletes": deletes, "puts": puts, "posts": posts})))
    }

    /// Turns a set of changes around, looking up the records as they are now.
    fn reverse(&self, zone_id: &str, done: &records::Plan) -> Result<records::Plan> {
        let mut plan = records::Plan { add: done.remove.clone(), ..Default::default() };
        for record in &done.add {
            plan.remove.push(self.live(zone_id, &without_id(record))?);
        }
        for (from, to) in &done.change {
            plan.change.push((self.live(zone_id, to)?, from.clone()));
        }
        Ok(plan)
    }

    /// Finds the record a change left behind, even if undo or restore gave it a new id.
    fn live(&self, zone_id: &str, wanted: &Value) -> Result<Value> {
        let all = self.get_all(&format!("zones/{zone_id}/dns_records"), 500)?;
        match all.iter().find(|r| !wanted["id"].is_null() && r["id"] == wanted["id"]) {
            Some(record) if records::same(record, wanted) => Ok(record.clone()),
            Some(_) => Err(Error::new(Kind::Conflict, "This record has changed since then. Undo the newer change first, or edit it yourself.")),
            None => all.iter().find(|r| records::same(r, wanted)).cloned()
                .ok_or_else(|| Error::new(Kind::NotFound, "That record is no longer there, so there's nothing to undo.")),
        }
    }

    pub fn undo(&self, history_id: &str) -> Result<Value> {
        let entry = self.history.list().into_iter().find(|e| e["id"] == history_id)
            .ok_or_else(|| Error::new(Kind::NotFound, "That change isn't in the history."))?;
        if entry["state"] == "failed" || entry["undone"] == true {
            return Err(invalid("That change can't be undone."));
        }
        // Without a reply we don't know if it worked, so look for the intended result.
        let done = entry["state"] == "done";
        let (before, after) = (&entry["before"], if done { &entry["after"] } else { &entry["intended"] });
        let zone_id = check_id(entry["zone_id"].as_str().unwrap_or_default())?;
        let base = format!("zones/{zone_id}/dns_records");
        let path = |r: &Value| format!("{base}/{}", r["id"].as_str().unwrap_or_default());
        let newer = || Error::new(Kind::Conflict, "This was changed again since then, so undoing it now would overwrite the newer change.");
        let result = match entry["action"].as_str() {
            Some("create") => {
                let live = self.live(zone_id, after)?;
                self.change(zone_id, "delete", &live, &Value::Null, "DELETE", &path(&live), None)
            }
            Some("update") => {
                let live = self.live(zone_id, after)?;
                // PUT, because it also clears anything the edit added.
                self.change(zone_id, "update", &live, before, "PUT", &path(&live), Some(&records::writable(before)))
            }
            Some("delete") => {
                if !done && self.get(&path(before)).is_ok() {
                    return Err(invalid("That delete didn't go through, so there's nothing to undo."));
                }
                let record = records::writable(before);
                self.change(zone_id, "create", &Value::Null, &record, "POST", &base, Some(&record))
            }
            Some("batch") => {
                let plan = self.reverse(zone_id, &records::Plan::read(before))?;
                self.apply(zone_id, &format!("Undid: {}", before["title"].as_str().unwrap_or("several changes")), &plan)
            }
            Some("restore") => Err(invalid("This was made by an older version. Use the Restore tab to go back instead.")),
            Some("dnssec") => {
                if dnssec_on(&self.get(&format!("zones/{zone_id}/dnssec"))?) != dnssec_on(after) {
                    return Err(newer());
                }
                self.set_dnssec(zone_id, dnssec_on(before))
            }
            Some("setting") => {
                let name = before["id"].as_str().unwrap_or_default();
                if self.get(&format!("zones/{zone_id}/settings/{}", check_setting(name)?))?["value"] != after["value"] {
                    return Err(newer());
                }
                self.set_setting(zone_id, name, &before["value"])
            }
            _ => Err(invalid("That change can't be undone.")),
        }?;
        self.history.finish(history_id, json!({"undone": true}));
        Ok(result)
    }

    pub fn set_dnssec(&self, zone_id: &str, on: bool) -> Result<Value> {
        let path = format!("zones/{}/dnssec", check_id(zone_id)?);
        let before = self.get(&path)?;
        let body = json!({"status": if on { "active" } else { "disabled" }});
        self.change(zone_id, "dnssec", &before, &body, "PATCH", &path, Some(&body))
    }

    pub fn set_setting(&self, zone_id: &str, name: &str, value: &Value) -> Result<Value> {
        let path = format!("zones/{}/settings/{}", check_id(zone_id)?, check_setting(name)?);
        let before = self.get(&path)?;
        let body = json!({"value": value});
        self.change(zone_id, "setting", &before, &body, "PATCH", &path, Some(&body))
    }

    /// Runs any operation from Cloudflare's API list. Nothing outside that list is possible.
    pub fn request(&self, method: &str, template: &str, params: &Value, query: &Value, body: &Value) -> Result<Value> {
        let op = catalog::find(method, template).ok_or_else(|| invalid("Cloudflare doesn't list that operation."))?;
        if op["upload"] == true {
            return Err(invalid("This needs a file, which the app can't send yet."));
        }
        // Cloudflare ignores the case of field names, so this does too.
        if body.as_object().is_some_and(|b| b.keys().any(|k| k.eq_ignore_ascii_case("plan") || k.eq_ignore_ascii_case("rate_plan"))) {
            return Err(invalid("Plans can only be changed on Cloudflare's website."));
        }
        let path = catalog::url(template, params, query).map_err(invalid)?;
        let explain = |e: Error| match (e.kind, op["needs"].as_array()) {
            (Kind::Auth | Kind::Permission, Some(needs)) if !needs.is_empty() && !e.message.starts_with("Cloudflare refused") => {
                let needs: Vec<_> = needs.iter().filter_map(Value::as_str).collect();
                Error::new(Kind::Permission, format!("Your key can't do this. On Cloudflare, add one of these permissions to it: {}.", needs.join(", ")))
            }
            _ => e,
        };
        let mut parts = path.split(['/', '?']);
        if matches!(parts.next(), Some("zones" | "accounts")) && template.split('/').nth(2).is_some_and(|p| p.starts_with('{')) {
            check_id(parts.next().unwrap_or_default())?;
        }
        // Some endpoints return a bare value or plain text instead of Cloudflare's usual wrapper.
        let read = |text: String| match serde_json::from_str::<Value>(&text) {
            Ok(reply) if reply.get("success").is_some() || reply.get("result").is_some() => reply,
            Ok(bare) => json!({"result": bare}),
            Err(_) => json!({"result": text}),
        };
        if method == "GET" {
            return self.send(method, &path, None).map(read).map_err(explain);
        }
        let zone_id = if template.starts_with("/zones/{") { path.split('/').nth(1).unwrap_or_default() } else { "" };
        // These can change or remove DNS records, so keep a copy to restore from.
        if !zone_id.is_empty() && (template.contains("/dns_records") || template.matches('/').count() == 2) {
            self.zone_with_copy(zone_id)?;
        }
        // Other features can hold secrets under any name, so their earlier values aren't saved.
        let previous = match catalog::find("GET", template) {
            Some(_) if catalog::is_plain(template) => self.send("GET", path.split('?').next().unwrap_or_default(), None).map(|t| catalog::redact(&read(t)["result"])).unwrap_or(Value::Null),
            _ => Value::Null,
        };
        let zone = if zone_id.is_empty() { String::new() } else { self.zone_name(zone_id)? };
        let before = json!({"title": op["title"], "method": method, "path": path, "previous": previous});
        let entry = self.history.begin(zone_id, &zone, "request", &before, &Value::Null).map_err(|e| Error::new(Kind::Api, e))?;
        match self.send(method, &path, if body.is_null() { None } else { Some(body) }) {
            Ok(text) => {
                // The reply may hold new secrets, so it is shown once but never saved.
                self.history.finish(&entry, json!({"state": "done"}));
                Ok(read(text))
            }
            Err(e) => {
                let e = explain(e);
                let state = if e.kind == Kind::Network { "unknown" } else { "failed" };
                self.history.finish(&entry, json!({"state": state, "error": e.message}));
                Err(e)
            }
        }
    }

    pub fn purge_cache(&self, zone_id: &str) -> Result<Value> {
        self.request("POST", "/zones/{zone_id}/purge_cache", &json!({"zone_id": zone_id}), &Value::Null, &json!({"purge_everything": true}))
    }
}

/// Global API Keys need an email as well; scoped tokens don't.
pub fn is_global_key(key: &str) -> bool {
    key.starts_with("cfk_") || (key.len() == 37 && key.chars().all(|c| c.is_ascii_hexdigit()))
}

/// A record that was only just added has no id in the plan, so match it by what it says.
fn without_id(record: &Value) -> Value {
    let mut record = record.clone();
    record["id"] = Value::Null;
    record
}

fn dnssec_on(dnssec: &Value) -> bool {
    matches!(dnssec["status"].as_str(), Some("active" | "pending"))
}

fn check_setting(name: &str) -> Result<&str> {
    if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { Ok(name) } else { Err(invalid("Unknown setting.")) }
}

/// IDs go into URLs, so only accept exactly what Cloudflare issues.
fn check_id(id: &str) -> Result<&str> {
    if id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit()) { Ok(id) } else { Err(invalid("Invalid ID.")) }
}

fn join<T>(job: std::thread::ScopedJoinHandle<Result<T>>) -> Result<T> {
    job.join().unwrap_or_else(|_| Err(Error::new(Kind::Api, "Something went wrong in the app.")))
}

fn slim_zone(z: &Value) -> Value {
    let permissions = z["permissions"].as_array().cloned().unwrap_or_default();
    json!({
        "id": z["id"], "name": z["name"], "dns_name": records::dns_name(z["name"].as_str().unwrap_or_default()), "type": z["type"], "status": z["status"], "paused": z["paused"],
        "plan": z["plan"]["name"], "name_servers": z["name_servers"],
        "account": {"id": z["account"]["id"], "name": z["account"]["name"]},
        // When Cloudflare doesn't report permissions, let the API decide.
        "can_edit": permissions.is_empty() || permissions.iter().any(|p| p == "#dns_records:edit"),
    })
}
