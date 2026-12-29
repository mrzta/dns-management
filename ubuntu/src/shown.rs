//! How records, changes and times are put into words. The same words as in the Windows and Android apps.
use crate::session::Zone;
use gtk::glib;
use serde_json::Value;

pub fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

/// A DNS record as shown in lists.
#[derive(Clone)]
pub struct Row {
    pub json: Value,
    pub id: String,
    pub kind: String,
    pub full_name: String,
    pub name: String,
    pub value: String,
    pub ttl: String,
    pub proxy: &'static str,
    pub note: String,
}

impl Row {
    pub fn new(json: &Value, zone: &Zone) -> Self {
        let kind = text(json, "type").to_string();
        let full_name = text(json, "name").to_string();
        let priority = if kind == "MX" { json["priority"].as_u64().map(|p| format!("{p} ")) } else { None };
        Self {
            id: text(json, "id").into(), name: short_name(&full_name, &zone.dns_name), value: priority.unwrap_or_default() + text(json, "content"),
            ttl: ttl_text(json["ttl"].as_u64().unwrap_or(1)), proxy: if json["proxied"] == true { "Proxied" } else { "DNS only" }, note: text(json, "comment").into(),
            json: json.clone(), kind, full_name,
        }
    }

    /// One line that says which record this is.
    pub fn line(&self) -> String {
        let short: String = self.value.chars().take(80).collect();
        format!("{} {}  {short}{}", self.kind, self.name, if short.len() < self.value.len() { "..." } else { "" })
    }

    pub fn about(&self) -> String {
        format!("{} {}", self.kind, self.full_name)
    }

    pub fn has(&self, words: &str) -> bool {
        let words = words.trim().to_lowercase();
        [&self.full_name, &self.value, &self.note].iter().any(|t| t.to_lowercase().contains(&words))
    }
}

pub fn can_proxy(kind: &str) -> bool {
    matches!(kind, "A" | "AAAA" | "CNAME")
}

pub fn short_name(name: &str, zone: &str) -> String {
    if name == zone { "@".into() } else { name.strip_suffix(zone).and_then(|n| n.strip_suffix('.')).unwrap_or(name).into() }
}

pub fn ttl_text(seconds: u64) -> String {
    match seconds {
        1 => "Auto".into(),
        s if s >= 60 && s % 86400 == 0 => format!("{} day", s / 86400),
        s if s >= 60 && s % 3600 == 0 => format!("{} hr", s / 3600),
        s if s >= 60 && s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} sec"),
    }
}

/// One line for each difference the core found.
pub fn change_lines(changes: &Value) -> String {
    changes.as_array().into_iter().flatten().map(|c| format!("{}: {}  →  {}", text(c, "label"), text(c, "from"), text(c, "to"))).collect::<Vec<_>>().join("\n")
}

/// Every change in a set, one after the other.
pub fn diff_lines(diff: &Value, zone: &Zone, [add, change, remove]: [&str; 3]) -> Vec<String> {
    let list = |name: &str| diff[name].as_array().cloned().unwrap_or_default();
    let line = |r: &Value| Row::new(r, zone).line();
    list("remove").iter().map(|r| format!("{remove}  {}", line(r)))
        .chain(list("change").iter().map(|c| format!("{change}  {}\n{}", line(&c["from"]), change_lines(&c["changes"]))))
        .chain(list("add").iter().map(|r| format!("{add}  {}", line(r)))).collect()
}

pub fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub fn words(id: &str) -> String {
    let mut letters = id.chars();
    letters.next().map(|c| c.to_uppercase().collect::<String>() + &letters.as_str().replace('_', " ")).unwrap_or_default()
}

/// Turns any Cloudflare reply into readable lines.
pub fn describe(data: &Value) -> String {
    match data {
        Value::Null => "Not set".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => "Nothing set up yet".into(),
        Value::Object(o) if o.is_empty() => "Nothing set up yet".into(),
        Value::Array(items) => items.iter().map(|i| {
            if i.is_object() { ["name", "description", "pattern", "id"].iter().find_map(|n| i[n].as_str()).unwrap_or("Item").to_string() } else { describe(i) }
        }).collect::<Vec<_>>().join("\n"),
        Value::Object(fields) => fields.iter().filter(|(_, v)| v.is_string() || v.is_number() || v.is_boolean()).map(|(k, v)| format!("{}: {}", words(k), describe(v))).collect::<Vec<_>>().join("\n"),
        other => other.to_string(),
    }
}

fn time(milliseconds: &Value, format: &str) -> String {
    let seconds = (milliseconds.as_u64().unwrap_or(0) / 1000) as i64;
    glib::DateTime::from_unix_local(seconds).and_then(|t| t.format(format)).map(Into::into).unwrap_or_default()
}

pub fn short_time(milliseconds: &Value) -> String {
    time(milliseconds, "%-d %b %Y, %H:%M")
}

pub fn long_time(milliseconds: &Value) -> String {
    time(milliseconds, "%A, %-d %B %Y, %H:%M")
}

/// One line that says what happened.
pub fn plain_title(entry: &Value) -> String {
    let (zone, before) = (text(entry, "zone"), &entry["before"]);
    let record = if entry["action"] != "create" { before } else if entry["after"].is_null() { &entry["intended"] } else { &entry["after"] };
    let what = format!("{} {}", text(record, "type"), text(record, "name"));
    match text(entry, "action") {
        "create" => format!("Added {what}"),
        "delete" => format!("Deleted {what}"),
        "update" => format!("Changed {what}"),
        "batch" => format!("{} on {zone}", text(before, "title")),
        "restore" => format!("Restored {zone}"),
        "dnssec" => format!("Changed DNSSEC for {zone}"),
        "setting" => format!("Changed setting {} for {zone}", text(before, "id").replace('_', " ")),
        "outside" => format!("{} changed outside this app on {zone}", before["count"]),
        _ if zone.is_empty() => text(before, "title").into(),
        _ => format!("{} for {zone}", text(before, "title")),
    }
}

/// The same with how it went, for lists.
pub fn history_title(entry: &Value) -> String {
    plain_title(entry) + if entry["state"] == "failed" { " (didn't work)" } else if entry["undone"] == true { " (undone)" } else { "" }
}

/// Global API Keys need an email as well.
pub fn needs_email(key: &str) -> bool {
    dnscore::client::is_global_key(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_and_times_read_well() {
        assert_eq!(short_name("www.example.com", "example.com"), "www");
        assert_eq!(short_name("example.com", "example.com"), "@");
        assert_eq!(short_name("notexample.com", "example.com"), "notexample.com");
        assert_eq!([1, 45, 300, 3600, 7200, 86400, 90].map(ttl_text), ["Auto", "45 sec", "5 min", "1 hr", "2 hr", "1 day", "90 sec"]);
        assert_eq!(words("always_use_https"), "Always use https");
        assert_eq!(count(1, "record"), "1 record");
        assert_eq!(describe(&json!([{"name": "a"}, {"id": "b"}, 3])), "a\nb\n3");
        assert_eq!(history_title(&json!({"action": "delete", "zone": "example.com", "before": {"type": "A", "name": "x.example.com"}, "undone": true})), "Deleted A x.example.com (undone)");
    }
}
