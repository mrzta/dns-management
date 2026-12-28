//! Looks over a zone and explains problems in plain words, with a fix where safe.
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::net::Ipv4Addr;

fn text(record: &Value) -> String {
    record["content"].as_str().unwrap_or_default().replace('"', "").trim().to_lowercase()
}

pub fn issues(zone: &Value, records: &[Value]) -> Vec<Value> {
    let root = &crate::records::dns_name(zone["name"].as_str().unwrap_or_default());
    let mut out = Vec::new();
    let mut add = |level: &str, title: &str, detail: String, fix: Value| {
        out.push(json!({"level": level, "title": title, "detail": detail, "fix": fix}));
    };
    let of = |kind: &str| records.iter().filter(|r| r["type"] == kind).collect::<Vec<_>>();
    let names = |set: &BTreeSet<&str>| set.iter().copied().collect::<Vec<_>>().join(", ");

    if zone["status"] != "active" && zone["type"] == "partial" {
        add("warning", "This domain isn't live on Cloudflare yet", "Finish the setup steps shown for it on the Cloudflare website.".into(), Value::Null);
    } else if zone["status"] != "active" {
        let servers: Vec<_> = zone["name_servers"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        add("warning", "This domain isn't live on Cloudflare yet",
            format!("Where you bought the domain, first turn off DNSSEC if it's on and wait a day, or the domain can stop working. Then set these nameservers there: {}", servers.join(", ")), Value::Null);
    }

    let receives = records.iter().any(|r| r["type"] == "MX" && text(r) != ".");
    let sends = records.iter().any(|r| r["type"] == "TXT" && text(r).starts_with("v=spf1") && text(r) != "v=spf1 -all");
    let signs = records.iter().any(|r| r["name"].as_str().is_some_and(|n| n.contains("._domainkey.")) );
    let mail = receives || signs || sends;
    let txt = of("TXT");
    let spf = txt.iter().filter(|r| r["name"] == root.as_str() && text(r).starts_with("v=spf1")).count();
    if spf > 1 {
        add("warning", "More than one SPF record",
            "Mail servers reject SPF when there are several. Merge them into one TXT record.".into(), Value::Null);
    } else if spf == 0 && mail {
        add("warning", "No SPF record",
            "This domain or a part of it uses email, but the domain doesn't say who may send it, so mail may land in spam. Your email provider's help page lists the exact value.".into(), Value::Null);
    } else if spf == 0 {
        add("info", "Anyone can send fake email as this domain",
            "It has no mail records. If you never send email from it, this fix tells other servers to reject email claiming to be from it.".into(),
            json!({"type": "TXT", "name": root, "content": "v=spf1 -all", "ttl": 1}));
    }

    let dmarc = format!("_dmarc.{root}");
    if !records.iter().any(|r| r["name"] == dmarc.as_str()) {
        let (detail, policy) = if mail {
            ("DMARC protects your domain from email impersonation, and large providers expect it. This fix starts in monitoring mode, which doesn't block any mail.", "v=DMARC1; p=none")
        } else {
            ("If you never send email from this domain, this fix tells other servers to reject email claiming to be from it.", "v=DMARC1; p=reject")
        };
        add(if mail { "warning" } else { "info" }, "No DMARC record", detail.into(),
            json!({"type": "TXT", "name": dmarc, "content": policy, "ttl": 1}));
    }

    let a = of("A");
    let hidden: BTreeSet<_> = a.iter().filter(|r| r["proxied"] == true).filter_map(|r| r["content"].as_str()).collect();
    let exposed: BTreeSet<_> = a.iter()
        .filter(|r| r["proxied"] != true && r["content"].as_str().is_some_and(|c| hidden.contains(c)))
        .filter_map(|r| r["name"].as_str()).collect();
    if !exposed.is_empty() {
        add("warning", "Your server's real address is visible",
            format!("Some records hide this server behind Cloudflare, but these reveal it: {}. The proxy only works for websites, so don't turn it on for mail, FTP or SSH names: they would stop working. Moving those to another server hides it.", names(&exposed)), Value::Null);
    }

    let private: BTreeSet<_> = a.iter()
        .filter(|r| r["content"].as_str().and_then(|c| c.parse::<Ipv4Addr>().ok()).is_some_and(|ip| ip.is_private() || ip.is_loopback() || ip.is_link_local()))
        .filter_map(|r| r["name"].as_str()).collect();
    if !private.is_empty() {
        add("info", "Private addresses in public DNS",
            format!("These only work inside your own network, but anyone can look them up: {}", names(&private)), Value::Null);
    }

    out
}
