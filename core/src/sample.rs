//! A pretend Cloudflare account, held in memory. Used by "Try with sample data" and the tests.
use crate::http::{Request, Response, Transport};
use serde_json::{Value, json};
use std::sync::Mutex;

struct State {
    zones: Vec<Value>,
    records: Vec<(String, Value)>,
    dnssec: Vec<String>,
    settings: Vec<Value>,
    next: u64,
}

pub struct SampleAccount(Mutex<State>);

fn zone_id(n: u64) -> String {
    format!("{n:032x}")
}

impl SampleAccount {
    pub fn new() -> Self {
        let zone = |n: u64, name: &str, status: &str| json!({
            "id": zone_id(n), "name": name, "status": status, "type": "full", "paused": false, "account": {"id": zone_id(9), "name": "Sample account"}, "plan": {"name": "Free Website"},
            "name_servers": ["ada.ns.example.net", "bob.ns.example.net"], "permissions": ["#dns_records:edit", "#dns_records:read", "#zone:read"],
        });
        let mut state = State {
            zones: vec![zone(1, "example.com", "active"), zone(2, "example.org", "active"), zone(3, "example.net", "pending"), zone(4, "zürich.example", "active")],
            records: vec![], dnssec: vec![zone_id(2)], next: 0x100,
            settings: [("always_use_https", "off"), ("automatic_https_rewrites", "on"), ("brotli", "on"), ("development_mode", "off"), ("min_tls_version", "1.2"), ("ssl", "full")]
                .map(|(id, value)| json!({"id": id, "value": value, "editable": true})).to_vec(),
        };
        for (zone, record) in [
            (1, json!({"type": "A", "name": "example.com", "content": "192.0.2.10", "proxied": true})),
            (1, json!({"type": "CNAME", "name": "www.example.com", "content": "example.com", "proxied": true})),
            (1, json!({"type": "A", "name": "ftp.example.com", "content": "192.0.2.10", "proxied": false})),
            (1, json!({"type": "MX", "name": "example.com", "content": "mail.example.com", "priority": 10})),
            (1, json!({"type": "TXT", "name": "example.com", "content": "\"v=spf1 mx -all\""})),
            (1, json!({"type": "CAA", "name": "example.com", "content": "0 issue \"letsencrypt.org\"", "data": {"flags": 0, "tag": "issue", "value": "letsencrypt.org"}})),
            (2, json!({"type": "A", "name": "example.org", "content": "192.0.2.20", "proxied": true})),
            (2, json!({"type": "AAAA", "name": "example.org", "content": "2001:db8::20", "proxied": true})),
            (2, json!({"type": "A", "name": "nas.example.org", "content": "192.168.1.5", "proxied": false})),
            (4, json!({"type": "MX", "name": "xn--zrich-kva.example", "content": "mail.example.com", "priority": 10})),
            (4, json!({"type": "TXT", "name": "xn--zrich-kva.example", "content": "\"v=spf1 mx -all\""})),
            (4, json!({"type": "TXT", "name": "_dmarc.xn--zrich-kva.example", "content": "\"v=DMARC1; p=reject\""})),
            (4, json!({"type": "A", "name": "www.xn--zrich-kva.example", "content": "192.0.2.40", "proxied": true, "settings": {"ipv4_only": true}})),
            (3, json!({"type": "A", "name": "example.net", "content": "192.0.2.30", "proxied": false})),
        ] {
            state.insert(&zone_id(zone), record);
        }
        Self(Mutex::new(state))
    }
}

impl State {
    fn insert(&mut self, zone: &str, mut record: Value) -> Value {
        self.next += 1;
        record["id"] = json!(zone_id(self.next));
        self.stamp(&mut record);
        self.records.push((zone.into(), record.clone()));
        record
    }

    fn stamp(&mut self, record: &mut Value) {
        self.next += 1;
        record["modified_on"] = json!(format!("rev-{}", self.next));
        if let Some(data) = record["data"].as_object() {
            let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
            record["content"] = json!(match record["type"].as_str() {
                Some("CAA") => format!("{} {} \"{}\"", data["flags"], text(&data["tag"]), text(&data["value"])),
                _ => data.values().map(text).collect::<Vec<_>>().join(" "),
            });
        }
        for (field, default) in [("ttl", json!(1)), ("proxied", json!(false)), ("comment", Value::Null), ("tags", json!([]))] {
            if record.get(field).is_none() {
                record[field] = default;
            }
        }
    }

    fn handle(&mut self, method: &str, path: &str, query: &str, body: Option<&Value>) -> (u16, Value) {
        let parts: Vec<&str> = path.split('/').collect();
        let number = |name: &str, default: usize| query.split('&').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')?.parse().ok()).unwrap_or(default);
        let paged = |items: Vec<Value>| {
            let (size, page) = (number("per_page", 100), number("page", 1));
            let pages = items.len().div_ceil(size);
            let result: Vec<_> = items.into_iter().skip((page - 1) * size).take(size).collect();
            (200, json!({"success": true, "result": result, "result_info": {"page": page, "total_pages": pages}}))
        };
        let ok = |result: Value| (200, json!({"success": true, "result": result}));
        let error = |status: u16, message: &str| (status, json!({"success": false, "errors": [{"code": status, "message": message}]}));
        let position = |state: &State, zone: &str, id: &str| state.records.iter().position(|(z, r)| z == zone && r["id"] == id);
        match (method, parts.as_slice()) {
            ("GET", ["user", "tokens", "verify"]) => ok(json!({"status": "active"})),
            ("GET", ["zones"]) => paged(self.zones.clone()),
            ("GET", ["zones", id]) => match self.zones.iter().find(|z| z["id"] == *id) {
                Some(zone) => ok(zone.clone()),
                None => error(404, "Zone not found"),
            },
            ("GET", ["zones", id, "dns_records"]) => paged(self.records.iter().filter(|(z, _)| z == id).map(|(_, r)| r.clone()).collect()),
            ("POST", ["zones", id, "dns_records"]) => {
                let record = body.cloned().unwrap_or_default();
                if self.records.iter().any(|(z, r)| z == id && ["type", "name", "content"].iter().all(|f| r[f] == record[f])) {
                    return error(400, "An identical record already exists.");
                }
                if self.records.iter().any(|(z, r)| z == id && r["name"] == record["name"] && (r["type"] == "CNAME" || record["type"] == "CNAME")) {
                    return error(400, "A CNAME record can't share its name with another record.");
                }
                ok(self.insert(id, record))
            }
            ("GET", ["zones", id, "dns_records", record]) => match position(self, id, record) {
                Some(i) => ok(self.records[i].1.clone()),
                None => error(404, "Record does not exist."),
            },
            ("PUT", ["zones", id, "dns_records", record]) => match position(self, id, record) {
                Some(i) => {
                    let mut new = body.cloned().unwrap_or_default();
                    new["id"] = json!(record);
                    self.stamp(&mut new);
                    self.records[i].1 = new.clone();
                    ok(new)
                }
                None => error(404, "Record does not exist."),
            },
            ("PATCH", ["zones", id, "dns_records", record]) => match position(self, id, record) {
                Some(i) => {
                    let mut new = self.records[i].1.clone();
                    if let (Some(new), Some(changes)) = (new.as_object_mut(), body.and_then(Value::as_object)) {
                        new.extend(changes.clone());
                    }
                    self.stamp(&mut new);
                    self.records[i].1 = new.clone();
                    ok(new)
                }
                None => error(404, "Record does not exist."),
            },
            // All or nothing, in Cloudflare's order.
            ("POST", ["zones", id, "dns_records", "batch"]) => {
                let saved = self.records.clone();
                for (list, method) in [("deletes", "DELETE"), ("puts", "PUT"), ("posts", "POST")] {
                    for item in body.and_then(|b| b[list].as_array()).into_iter().flatten() {
                        let path = match item["id"].as_str() {
                            Some(record) => format!("zones/{id}/dns_records/{record}"),
                            None => format!("zones/{id}/dns_records"),
                        };
                        let (status, reply) = self.handle(method, &path, "", Some(item));
                        if status != 200 {
                            self.records = saved;
                            return (status, reply);
                        }
                    }
                }
                ok(json!({}))
            }
            ("DELETE", ["zones", id, "dns_records", record]) => match position(self, id, record) {
                Some(i) => {
                    self.records.remove(i);
                    ok(json!({"id": record}))
                }
                None => error(404, "Record does not exist."),
            },
            ("GET", ["zones", id, "dnssec"]) => {
                let on = self.dnssec.iter().any(|z| z == id);
                ok(json!({"status": if on { "active" } else { "disabled" }, "ds": if on { json!("example.org. 3600 IN DS 2371 13 2 0000") } else { Value::Null }}))
            }
            ("PATCH", ["zones", id, "dnssec"]) => {
                self.dnssec.retain(|z| z != id);
                if body.is_some_and(|b| b["status"] == "active") {
                    self.dnssec.push(id.to_string());
                }
                self.handle("GET", path, "", None)
            }
            ("GET", ["zones", _, "settings", name]) => match self.settings.iter().find(|s| s["id"] == *name) {
                Some(setting) => ok(setting.clone()),
                None => error(404, "Unknown setting"),
            },
            ("PATCH", ["zones", _, "settings", name]) => match self.settings.iter_mut().find(|s| s["id"] == *name) {
                Some(setting) => {
                    setting["value"] = body.map(|b| b["value"].clone()).unwrap_or_default();
                    ok(setting.clone())
                }
                None => error(404, "Unknown setting"),
            },
            ("POST", ["zones", id, "purge_cache"]) => ok(json!({"id": id})),
            _ => error(403, "Authentication error"),
        }
    }
}

impl Transport for SampleAccount {
    fn send(&self, request: &Request) -> Result<Response, String> {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let (path, query) = request.path.split_once('?').unwrap_or((request.path, ""));
        let (status, body) = match path.strip_suffix("/dns_records/export") {
            Some(zone) => {
                let id = zone.trim_start_matches("zones/");
                let lines: Vec<_> = state.records.iter().filter(|(z, _)| z == id).map(|(_, r)| format!(
                    "{}.\t{}\tIN\t{}\t{}", r["name"].as_str().unwrap_or(""), r["ttl"], r["type"].as_str().unwrap_or(""), r["content"].as_str().unwrap_or(""))).collect();
                (200, lines.join("\n"))
            }
            None => {
                let (status, json) = state.handle(request.method, path, query, request.body);
                (status, json.to_string())
            }
        };
        Ok(Response { status, retry_after: None, body })
    }
}
