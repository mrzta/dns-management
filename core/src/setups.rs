//! Ready-made email setups. They return a set of changes to review, and never touch anything themselves.
//! Values checked on 2026-12-29 against knowledge.workspace.google.com and learn.microsoft.com.
use crate::records::{dns_name, full_name};
use serde_json::{Value, json};

struct Provider {
    name: &'static str,
    spf: &'static str,
    /// How strict a brand new SPF record is, as the provider recommends.
    ending: &'static str,
}

const GOOGLE: Provider = Provider { name: "Google Workspace", spf: "include:_spf.google.com", ending: "~all" };
const MICROSOFT: Provider = Provider { name: "Microsoft 365", spf: "include:spf.protection.outlook.com", ending: "-all" };

/// TXT values are compared without the quotes Cloudflare adds.
fn text(record: &Value) -> String {
    record["content"].as_str().unwrap_or_default().replace("\" \"", "").replace('"', "").trim().to_string()
}

pub fn email(provider: &str, zone: &str, records: &[Value], values: &Value) -> Result<Value, String> {
    let zone = dns_name(zone);
    let value = |name: &str| values[name].as_str().unwrap_or_default().trim().trim_matches('"').to_string();
    let host = |name: &str| dns_name(&value(name));
    let at = |name: &str| records.iter().filter(|r| r["name"] == full_name(name, &zone).as_str()).collect::<Vec<_>>();
    let (mut delete, mut change, mut add, mut notes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());

    let (service, mail_server, priority) = match provider {
        "google" => (GOOGLE, "smtp.google.com".to_string(), 1),
        "microsoft" => {
            let server = host("mx");
            // Microsoft gives each domain its own address, and new domains can't be guessed.
            if !(server.ends_with(".mail.protection.outlook.com") || server.ends_with(".mx.microsoft")) {
                return Err("Paste the MX address from the Microsoft 365 admin center. It ends in mail.protection.outlook.com or mx.microsoft.".into());
            }
            (MICROSOFT, server, 0)
        }
        _ => return Err("Unknown email service.".into()),
    };

    // Mail goes to one service, so other mail servers for the domain itself are replaced.
    let mail: Vec<_> = at("@").into_iter().filter(|r| r["type"] == "MX").collect();
    // Google's older mail servers still work, so people who use them already have nothing to change.
    let older = |r: &&Value| provider == "google" && [".l.google.com", ".googlemail.com"].iter().any(|end| dns_name(&text(r)).ends_with(end));
    let others: Vec<_> = mail.iter().filter(|r| dns_name(&text(r)) != mail_server && !older(r)).collect();
    delete.extend(others.iter().map(|r| r["id"].clone()));
    if !others.is_empty() {
        let names: Vec<_> = others.iter().map(|r| text(r)).collect();
        notes.push(format!("New email will go to {} instead of {}. Create the mailboxes there first, or messages can bounce.", service.name, names.join(", ")));
    }
    if others.len() == mail.len() {
        add.push(json!({"type": "MX", "name": "@", "content": mail_server, "priority": priority}));
    }

    // A domain may have only one SPF record, so an existing one is extended.
    let spf: Vec<_> = at("@").into_iter().filter(|r| r["type"] == "TXT" && text(r).to_lowercase().starts_with("v=spf1")).collect();
    match spf[..] {
        [] => add.push(json!({"type": "TXT", "name": "@", "content": format!("v=spf1 {} {}", service.spf, service.ending)})),
        [record] => {
            let old = text(record);
            let mut words: Vec<&str> = old.split_whitespace().collect();
            if !words.iter().any(|w| w.eq_ignore_ascii_case(service.spf)) {
                let end = words.iter().position(|w| w.to_lowercase().trim_start_matches(['+', '-', '~', '?']) == "all" || w.to_lowercase().starts_with("redirect=")).unwrap_or(words.len());
                words.insert(end, service.spf);
                change.push(json!({"id": record["id"], "changes": {"content": words.join(" ")}}));
            }
            let lookups = words.iter().filter(|w| {
                let w = w.to_lowercase();
                let w = w.trim_start_matches(['+', '-', '~', '?']);
                ["include:", "exists:", "redirect=", "ptr"].iter().any(|p| w.starts_with(p)) || w == "a" || w == "mx" || w.starts_with("a:") || w.starts_with("mx:")
            }).count();
            if lookups > 5 {
                notes.push("Your SPF record lists many senders. Mail servers stop after 10 lookups, so remove services you no longer use.".into());
            }
        }
        _ => return Err("This domain has more than one SPF record, which mail servers reject. Merge them into one first.".into()),
    }

    if at("_dmarc").is_empty() {
        add.push(json!({"type": "TXT", "name": "_dmarc", "content": "v=DMARC1; p=none"}));
    }

    // Replaces only what can't stay next to the new record.
    let mut place = |record: Value| {
        let in_the_way: &[&str] = if record["type"] == "TXT" { &["TXT", "CNAME"] } else { &["A", "AAAA", "CNAME"] };
        let existing: Vec<_> = at(record["name"].as_str().unwrap_or_default()).into_iter().filter(|r| in_the_way.iter().any(|t| r["type"] == *t)).collect();
        let same = |r: &&&Value| r["type"] == record["type"] && if record["type"] == "TXT" { text(r) == record["content"] } else { dns_name(&text(r)) == record["content"] };
        if existing.iter().find(same).is_none() {
            delete.extend(existing.iter().map(|r| r["id"].clone()));
            add.push(record);
        }
    };
    if provider == "google" {
        let dkim = value("dkim");
        if dkim.is_empty() {
            notes.push("Afterwards, turn on DKIM in the Google Admin console and add the key it gives you. It keeps your mail out of spam.".into());
        } else if !dkim.starts_with("v=DKIM1") || !dkim.contains("p=") {
            return Err("That doesn't look like a DKIM key. Copy the whole value from the Google Admin console. It starts with v=DKIM1.".into());
        } else {
            place(json!({"type": "TXT", "name": "google._domainkey", "content": dkim}));
        }
    } else {
        place(json!({"type": "CNAME", "name": "autodiscover", "content": "autodiscover.outlook.com", "proxied": false}));
        let keys = [host("dkim1"), host("dkim2")];
        if keys.iter().all(String::is_empty) {
            notes.push("Afterwards, turn on DKIM in the Microsoft Defender portal and add the two addresses it gives you. It keeps your mail out of spam.".into());
        } else if !keys.iter().all(|k| k.ends_with(".onmicrosoft.com") || k.ends_with(".dkim.mail.microsoft")) {
            return Err("Paste both DKIM addresses from the Microsoft Defender portal. They end in onmicrosoft.com or dkim.mail.microsoft.".into());
        } else {
            for (i, key) in keys.iter().enumerate() {
                place(json!({"type": "CNAME", "name": format!("selector{}._domainkey", i + 1), "content": key, "proxied": false}));
            }
        }
    }

    let proof = value("verification");
    if !proof.is_empty() {
        let expected = if provider == "google" { "google-site-verification=" } else { "MS=" };
        if !proof.starts_with(expected) {
            return Err(format!("The verification code from {} starts with {expected}", service.name));
        }
        if !at("@").iter().any(|r| r["type"] == "TXT" && text(r) == proof) {
            add.push(json!({"type": "TXT", "name": "@", "content": proof}));
        }
    }
    Ok(json!({"title": format!("Set up {}", service.name), "request": {"delete": delete, "change": change, "add": add}, "notes": notes}))
}
