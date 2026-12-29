//! Turns what a person typed into a record Cloudflare accepts, with plain errors.
use serde_json::{Map, Value, json};
use std::net::{Ipv4Addr, Ipv6Addr};

pub const WRITABLE: [&str; 11] =
    ["type", "name", "content", "data", "ttl", "proxied", "priority", "comment", "tags", "settings", "private_routing"];

/// Cloudflare gives zone names as people write them (bücher.example) but record names
/// as DNS stores them (xn--bcher-kva.example), so always compare the second form.
pub fn dns_name(name: &str) -> String {
    let name = name.trim().trim_end_matches('.').to_lowercase();
    idna::domain_to_ascii(&name).unwrap_or(name)
}

/// Accepts "@", "www", "www.example.com" and "www.example.com.".
pub fn full_name(name: &str, zone: &str) -> String {
    let (name, zone) = (dns_name(name), dns_name(zone));
    if name.is_empty() || name == "@" || name == zone {
        zone
    } else if name.ends_with(&format!(".{zone}")) {
        name
    } else {
        format!("{name}.{zone}")
    }
}

/// Keeps only the fields that can be written back, leaving out empty and default ones.
pub fn writable(record: &Value) -> Value {
    let mut out = Map::new();
    for field in WRITABLE {
        let value = &record[field];
        let empty = match value {
            Value::Null => true,
            Value::Array(a) => a.is_empty(),
            Value::Object(o) => o.is_empty(),
            Value::String(s) => field == "comment" && s.is_empty(),
            Value::Bool(b) => field == "private_routing" && !b,
            _ => false,
        };
        if !empty {
            out.insert(field.into(), value.clone());
        }
    }
    // SRV, CAA and similar are defined by `data`; `content` is derived from it.
    if out.contains_key("data") {
        out.remove("content");
    }
    if !can_proxy(record["type"].as_str().unwrap_or_default()) {
        out.remove("proxied");
    }
    Value::Object(out)
}

/// Cloudflare lets a CNAME share its name with anything but another CNAME or an address.
pub fn clash(a: &Value, b: &Value) -> bool {
    let kinds = [a, b].map(|r| r["type"].as_str().unwrap_or_default());
    a["name"] == b["name"] && kinds.contains(&"CNAME") && kinds.iter().all(|k| can_proxy(k))
}

/// Whether two records are the same apart from id and dates.
pub fn same(a: &Value, b: &Value) -> bool {
    let plain = |r: &Value| {
        let kind = r["type"].as_str().unwrap_or_default().to_string();
        let mut r = writable(r);
        // Cloudflare fills these in when they are left out.
        for (field, default) in [("ttl", json!(1)), ("proxied", json!(false))] {
            if r[field].is_null() && (field == "ttl" || can_proxy(&kind)) {
                r[field] = default;
            }
        }
        // Cloudflare may add or split the quotes around TXT values.
        if r["type"] == "TXT" && let Some(text) = r["content"].as_str() {
            r["content"] = json!(text.replace("\" \"", "").replace('"', ""));
        }
        r
    };
    plain(a) == plain(b)
}

/// Every difference a person should see, as label, from and to.
pub fn differences(from: &Value, to: &Value) -> Vec<Value> {
    const LABELS: [(&str, &str); 9] = [("name", "Name"), ("content", "Value"), ("priority", "Priority"), ("proxied", "Proxy"),
        ("ttl", "TTL"), ("comment", "Note"), ("tags", "Tags"), ("settings", "Settings"), ("private_routing", "Private routing")];
    let text = |field: &str, value: &Value| match value {
        Value::Null => if matches!(field, "proxied" | "private_routing") { "off".into() } else { "none".to_string() },
        Value::Bool(on) => if *on { "on".into() } else { "off".into() },
        Value::String(s) if s.is_empty() => "none".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => "none".into(),
        Value::Object(o) if o.is_empty() => "none".into(),
        Value::Number(n) if field == "ttl" => if n.as_u64() == Some(1) { "automatic".into() } else { format!("{n} seconds") },
        other => other.to_string(),
    };
    // Records made of several fields are compared by those, not by the text made from them.
    let structured = !from["data"].is_null() && !to["data"].is_null();
    LABELS.iter().filter_map(|(field, label)| {
        let field = &if structured && *field == "content" { "data" } else { field };
        let (a, b) = (text(field, &from[*field]), text(field, &to[*field]));
        (a != b).then(|| json!({"label": label, "from": a, "to": b}))
    }).collect()
}

pub fn can_proxy(kind: &str) -> bool {
    matches!(kind, "A" | "AAAA" | "CNAME")
}

pub fn validate(record: &Value) -> Result<(), String> {
    let kind = record["type"].as_str().unwrap_or_default();
    let name = record["name"].as_str().unwrap_or_default();
    let content = record["content"].as_str().unwrap_or_default().trim();
    if kind.is_empty() {
        return Err("Choose a record type.".into());
    }
    if name.len() > 253 || name.split('.').any(|l| l.is_empty() || l.len() > 63) || name.contains(char::is_whitespace) {
        return Err(format!("\"{name}\" is not a valid name."));
    }
    if content.is_empty() && record["data"].is_null() {
        return Err("Enter a value for this record.".into());
    }
    match kind {
        "A" if content.parse::<Ipv4Addr>().is_err() => {
            return Err(format!("\"{content}\" is not an IPv4 address, such as 192.0.2.1."));
        }
        "AAAA" if content.parse::<Ipv6Addr>().is_err() => {
            return Err(format!("\"{content}\" is not an IPv6 address, such as 2001:db8::1."));
        }
        "CNAME" | "MX" | "NS" => {
            if content.contains("://") || content.contains('/') || content.contains(char::is_whitespace) {
                return Err("Enter only a host name, such as host.example.com, without https:// or a path.".into());
            }
            if content.parse::<Ipv4Addr>().is_ok() || content.parse::<Ipv6Addr>().is_ok() {
                return Err(format!("{kind} records point to a host name, not an IP address."));
            }
            if kind == "CNAME" && dns_name(content) == name {
                return Err("A CNAME can't point to itself.".into());
            }
        }
        _ => {}
    }
    if kind == "MX" && !record["priority"].is_u64() {
        return Err("MX records need a priority, such as 10.".into());
    }
    if record["priority"].as_u64().is_some_and(|p| p > 65535) {
        return Err("Priority must be between 0 and 65535.".into());
    }
    match &record["ttl"] {
        Value::Null => {}
        ttl if ttl.as_u64().is_some_and(|t| t == 1 || (30..=86400).contains(&t)) => {}
        _ => return Err("TTL must be Auto, or between 30 and 86400 seconds.".into()),
    }
    if record["proxied"] == true && !can_proxy(kind) {
        return Err(format!("{kind} records can't be proxied."));
    }
    Ok(())
}

/// Normalises a new record: full name, trimmed value, automatic TTL.
pub fn prepare(input: &Value, zone: &str) -> Result<Value, String> {
    let mut record = writable(input);
    let kind = input["type"].as_str().unwrap_or_default().trim().to_uppercase();
    record["type"] = json!(kind);
    record["name"] = json!(full_name(input["name"].as_str().unwrap_or("@"), zone));
    if let Some(content) = record["content"].as_str().map(|c| c.trim().to_string()) {
        record["content"] = json!(content);
    }
    if record["ttl"].is_null() {
        record["ttl"] = json!(1);
    }
    if can_proxy(&kind) && !input["proxied"].is_null() {
        record["proxied"] = input["proxied"].clone();
    }
    // Indexing above can insert nulls; Cloudflare rejects those.
    if let Some(map) = record.as_object_mut() {
        map.retain(|_, v| !v.is_null());
    }
    validate(&record)?;
    Ok(record)
}

/// What it takes to turn the current records into an earlier set.
#[derive(Debug, Default)]
pub struct Plan {
    pub remove: Vec<Value>,
    pub change: Vec<(Value, Value)>,
    pub add: Vec<Value>,
    /// Differences in records Cloudflare manages itself, which can't be written.
    pub skipped: Vec<Value>,
}

impl Plan {
    pub fn total(&self) -> usize {
        self.remove.len() + self.change.len() + self.add.len()
    }

    /// For showing to a person, with every difference spelled out.
    pub fn describe(&self) -> Value {
        let change: Vec<_> = self.change.iter().map(|(from, to)| json!({"from": from, "to": to, "changes": differences(from, to)})).collect();
        json!({"remove": self.remove, "change": change, "add": self.add})
    }

    pub fn read(value: &Value) -> Self {
        let list = |name: &str| value[name].as_array().cloned().unwrap_or_default();
        Self { remove: list("remove"), change: list("change").into_iter().map(|c| (c["from"].clone(), c["to"].clone())).collect(), add: list("add"), skipped: Vec::new() }
    }
}

pub fn managed(record: &Value) -> bool {
    record["meta"]["read_only"] == true || record["locked"] == true
}

pub fn plan(current: &[Value], target: &[Value]) -> Plan {
    let mut left: Vec<&Value> = current.iter().collect();
    // Undo and restore create new ids, so equal records match whatever their id.
    let missing: Vec<&Value> = target.iter().filter(|want| match left.iter().position(|r| same(r, want)) {
        Some(i) => { left.swap_remove(i); false }
        None => true,
    }).collect();
    let mut plan = Plan::default();
    for want in missing {
        let twin = left.iter().position(|r| r["id"] == want["id"] && r["type"] == want["type"]).map(|i| left.swap_remove(i));
        match twin {
            _ if managed(want) || twin.is_some_and(managed) => plan.skipped.push(want.clone()),
            Some(now) => plan.change.push((now.clone(), want.clone())),
            None => plan.add.push(want.clone()),
        }
    }
    let (kept, remove): (Vec<_>, Vec<_>) = left.into_iter().cloned().partition(managed);
    plan.skipped.extend(kept);
    plan.remove = remove;
    plan
}

/// Changes whenever any record does.
pub fn fingerprint(records: &[Value]) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut parts: Vec<_> = records.iter().map(|r| format!("{} {}", r["id"], r["modified_on"])).collect();
    parts.sort();
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}
