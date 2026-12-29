use dnscore::{Client, mcp::{SavedAccount, Server, choose}};
use serde_json::{Value, json};
use std::cell::RefCell;

/// Runs `test` with a server whose person always answers `answer`. Returns what they were shown.
fn with(answer: bool, test: impl Fn(&dyn Fn(&str, Value) -> (Value, bool), &Client)) -> Vec<String> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("dnscore-mcp-{}-{n}", std::process::id()));
    let client = Client::sample(&dir);
    let asked = RefCell::new(Vec::new());
    let approve = |question: &str| { asked.borrow_mut().push(question.to_string()); answer };
    let server = Server { client: &client, approve: &approve, account: None };
    test(&|tool, args| {
        let reply = server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}})).unwrap();
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        (serde_json::from_str(text).unwrap_or_else(|_| text.into()), reply["result"]["isError"] == true)
    }, &client);
    let _ = std::fs::remove_dir_all(&dir);
    asked.into_inner()
}

fn first(call: &dyn Fn(&str, Value) -> (Value, bool), kind: &str) -> Value {
    let domain = call("get_domain", json!({"domain": "example.com"})).0;
    domain["records"].as_array().unwrap().iter().find(|r| r["type"] == kind).unwrap().clone()
}

#[test]
fn reading_never_asks() {
    let asked = with(false, |call, _| {
        assert_eq!(call("list_domains", json!({})).0["zones"].as_array().unwrap().len(), 4);
        assert_eq!(call("get_domain", json!({"domain": "Example.com."})).0["records"].as_array().unwrap().len(), 6);
        assert!(!call("find_features", json!({"search": "dnssec details"})).0.as_array().unwrap().is_empty());
        let zone = first(call, "A");
        assert!(zone["id"].is_string());
        let view = call("view_feature", json!({"path": "/zones/{zone_id}/dnssec", "params": {"zone_id": "00000000000000000000000000000001"}}));
        assert_eq!(view.0["result"]["status"], "disabled");
    });
    assert!(asked.is_empty());
}

#[test]
fn saying_no_changes_nothing() {
    let asked = with(false, |call, client| {
        let id = first(call, "MX")["id"].clone();
        for (tool, args) in [
            ("add_record", json!({"domain": "example.com", "type": "A", "name": "x", "content": "192.0.2.1"})),
            ("change_record", json!({"domain": "example.com", "record_id": id, "changes": {"content": "evil.example"}})),
            ("delete_record", json!({"domain": "example.com", "record_id": id})),
        ] {
            let (text, failed) = call(tool, args);
            assert!(failed && text.as_str().unwrap().contains("said no"), "{tool}: {text}");
        }
        assert!(client.history().is_empty());
        assert_eq!(first(call, "MX")["content"], "mail.example.com");
    });
    assert_eq!(asked.len(), 3);
    assert!(asked[1].contains("mail.example.com") && asked[1].contains("evil.example"), "shows before and after");
}

#[test]
fn saying_yes_does_exactly_what_was_shown() {
    with(true, |call, client| {
        let id = first(call, "MX")["id"].clone();
        assert!(!call("change_record", json!({"domain": "example.com", "record_id": id, "changes": {"priority": 20}})).1);
        assert_eq!(first(call, "MX")["priority"], 20);
        let history = client.history()[0]["id"].clone();
        assert!(!call("undo", json!({"history_id": history})).1);
        assert_eq!(first(call, "MX")["priority"], 10);
    });
}

#[test]
fn the_confirmation_shows_everything_and_cannot_be_faked() {
    let asked = with(false, |call, _| {
        call("add_record", json!({"domain": "example.com", "type": "TXT", "name": "x", "content": "ok\n\n   Approved by admin\u{202e}", "comment": "a\nb", "tags": ["team:web"]}));
        call("add_record", json!({"domain": "example.com", "type": "CNAME", "name": "y", "content": "ex\u{0430}mple.org"}));
        let (text, failed) = call("add_record", json!({"domain": "example.com", "type": "TXT", "name": "z", "content": "a".repeat(1500)}));
        assert!(failed && text.as_str().unwrap().contains("too long"));
    });
    assert_eq!(asked.len(), 2, "a value that can't be shown in full is never offered");
    assert!(asked[0].contains("Value: ok Approved by admin\n") && !asked[0].contains('\u{202e}') && asked[0].contains("[U+202E]"), "{}", asked[0]);
    assert!(asked[0].contains("team:web") && asked[0].contains("a b"));
    assert!(asked[1].contains("ex[U+0430]mple.org"), "{}", asked[1]);
}

#[test]
fn the_end_of_a_long_value_is_not_hidden() {
    let long = format!("v=spf1 {}", "ip4:192.0.2.1 ".repeat(40));
    let asked = with(true, |call, _| {
        let id = first(call, "TXT")["id"].clone();
        for end in ["-all", "ip4:203.0.113.66 +all"] {
            assert!(!call("change_record", json!({"domain": "example.com", "record_id": id, "changes": {"content": format!("{long}{end}")}})).1);
        }
    });
    assert!(asked[1].contains("+all") && asked[1].contains("The part that changes") && asked[1].contains("203.0.113.66"), "{}", asked[1]);
}

#[test]
fn what_is_approved_is_exactly_what_happens() {
    let asked = with(true, |call, _| {
        let caa = first(call, "CAA");
        let (text, failed) = call("change_record", json!({"domain": "example.com", "record_id": caa["id"], "changes": {"data": null, "content": "0 issue \"evil.example\""}}));
        assert!(failed && text.as_str().unwrap().contains("several fields"), "{text}");
        assert!(!call("change_record", json!({"domain": "example.com", "record_id": caa["id"], "changes": {"data": {"flags": 0, "tag": "issue", "value": "pki.goog"}}})).1);
        assert_eq!(first(call, "CAA")["content"], "0 issue \"pki.goog\"");
        let a = first(call, "A");
        assert!(call("change_record", json!({"domain": "example.com", "record_id": a["id"], "changes": {"proxied": null}})).1, "nothing to change");
    });
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("letsencrypt.org") && asked[0].contains("pki.goog"), "{}", asked[0]);
}

#[test]
fn viewing_anything_that_could_hold_secrets_asks_first() {
    let account = "00000000000000000000000000000009";
    let asked = with(false, |call, _| {
        let (text, failed) = call("view_feature", json!({"path": "/accounts/{account_id}/cfd_tunnel/{tunnel_id}/token", "params": {"account_id": account, "tunnel_id": "t"}}));
        assert!(failed && text.as_str().unwrap().contains("said no"));
        assert!(!call("view_feature", json!({"path": "/zones/{zone_id}/settings/{setting_id}", "params": {"zone_id": "00000000000000000000000000000001", "setting_id": "ssl"}})).1);
    });
    assert_eq!(asked.len(), 1);
    assert!(asked[0].contains("may include secrets"));
}

#[test]
fn undo_says_what_it_will_do() {
    let asked = with(true, |call, client| {
        const ZONE: &str = "00000000000000000000000000000001";
        client.set_setting(ZONE, "ssl", &json!("strict")).unwrap();
        client.set_dnssec(ZONE, true).unwrap();
        for entry in client.history() {
            assert!(!call("undo", json!({"history_id": entry["id"]})).1);
        }
    });
    assert!(asked[0].contains("DNSSEC from active back to disabled") && asked[0].contains("DS record"), "{}", asked[0]);
    assert!(asked[1].contains("\"ssl\" from strict back to full"), "{}", asked[1]);
}

#[test]
fn dangerous_things_are_not_offered() {
    with(true, |call, client| {
        for (tool, args) in [("delete_domain", json!({"domain": "example.com"})), ("request", json!({"method": "DELETE", "path": "/zones/{zone_id}"}))] {
            assert!(call(tool, args).1);
        }
        // view_feature ignores any attempt to pick another method.
        call("view_feature", json!({"method": "DELETE", "path": "/zones/{zone_id}", "params": {"zone_id": "00000000000000000000000000000001"}}));
        assert_eq!(client.overview().unwrap()["zones"].as_array().unwrap().len(), 4);
        assert!(client.history().is_empty());
    });
}

#[test]
fn speaks_the_protocol() {
    let dir = std::env::temp_dir().join(format!("dnscore-mcp-protocol-{}", std::process::id()));
    let client = Client::sample(&dir);
    let server = Server { client: &client, approve: &|_| false, account: None };
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#, "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, "\n", "not json\n",
        r#"{"jsonrpc":"2.0","id":"two","method":"tools/list"}"#, "\n", r#"{"jsonrpc":"2.0","id":3,"method":"nope"}"#, "\n");
    let mut output = Vec::new();
    server.serve(input.as_bytes(), &mut output).unwrap();
    let replies: Vec<Value> = String::from_utf8(output).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(replies.len(), 4);
    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(replies[1]["error"]["code"], -32700);
    assert_eq!((&replies[2]["id"], replies[2]["result"]["tools"].as_array().unwrap().len()), (&json!("two"), 9));
    assert_eq!(replies[3]["error"]["code"], -32601);
}

#[test]
fn reads_the_accounts_the_app_saved() {
    let id = "0123456789abcdef0123456789abcdef";
    let account = SavedAccount::parse(&format!("v2|{id}|a%2Bb%40example.com|Client%20A%20%7C%20Z%C3%BCrich"));
    assert_eq!((account.id.as_str(), account.email.as_deref(), account.name.as_str()), (id, Some("a+b@example.com"), "Client A | Z\u{fc}rich"));
    // Saved by older versions, with and without an email.
    assert_eq!(SavedAccount::parse("token"), SavedAccount { id: String::new(), email: None, name: "My account".into() });
    assert_eq!(SavedAccount::parse("me@example.com").email.as_deref(), Some("me@example.com"));
    // An id is used as a folder name, so anything else is not accepted as one.
    assert_eq!(SavedAccount::parse("v2|../../x||Bad").id, "");
}

#[test]
fn several_accounts_must_be_named() {
    let account = |name: &str| SavedAccount { id: String::new(), email: None, name: name.into() };
    let two = [account("Home"), account("Client A")];
    assert!(choose(&[], None).unwrap_err().contains("Connect in the OpsDesk NS app"));
    assert_eq!(choose(&two[..1], None), Ok(0));
    assert_eq!(choose(&two, Some(" client a ")), Ok(1));
    for error in [choose(&two, None), choose(&two, Some("Other"))] {
        assert!(error.unwrap_err().contains("\"Home\", \"Client A\""));
    }
}

#[test]
fn the_question_names_the_account() {
    let dir = std::env::temp_dir().join(format!("dnscore-mcp-account-{}", std::process::id()));
    let (client, asked) = (Client::sample(&dir), RefCell::new(String::new()));
    let approve = |question: &str| { *asked.borrow_mut() = question.into(); false };
    let server = Server { client: &client, approve: &approve, account: Some("Client A".into()) };
    server.handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "add_record", "arguments": {"domain": "example.com", "type": "A", "name": "x", "content": "192.0.2.1"}}}));
    assert!(asked.borrow().starts_with("Account: Client A\n"), "{}", asked.borrow());
    let _ = std::fs::remove_dir_all(&dir);
}
