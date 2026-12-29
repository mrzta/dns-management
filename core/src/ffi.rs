//! Interface for the apps: JSON in, JSON out. Windows uses the C functions below, Android the ones in android.rs.
use crate::client::{Client, Error, Kind};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

#[derive(Default)]
struct Sessions {
    next: u64,
    open: HashMap<u64, Arc<Client>>,
}

static SESSIONS: LazyLock<Mutex<Sessions>> = LazyLock::new(Mutex::default);

fn sessions() -> MutexGuard<'static, Sessions> {
    SESSIONS.lock().unwrap_or_else(|e| e.into_inner())
}

fn dispatch(session: u64, input: &Value) -> Result<Value, Error> {
    let text = |name: &str| input[name].as_str().unwrap_or_default();
    let op = text("op");
    if op == "open" {
        let dir = Path::new(text("data_dir"));
        if !dir.is_absolute() {
            return Err(Error::new(Kind::Invalid, "data_dir must be an absolute path."));
        }
        let client = match text("mode") {
            "sample" => Client::sample(dir),
            "offline" => Client::offline(dir),
            _ => Client::connect(text("key"), input["email"].as_str(), dir)?,
        };
        let overview = client.overview()?;
        let mut sessions = sessions();
        sessions.next += 1;
        let id = sessions.next;
        sessions.open.insert(id, Arc::new(client));
        return Ok(json!({"session": id, "overview": overview}));
    }
    #[cfg(target_os = "android")]
    if op == "unlock" {
        return if crate::protect::unlock(text("secret")) { Ok(Value::Null) } else { Err(Error::new(Kind::Invalid, "That isn't a key for local data.")) };
    }
    if op == "catalog" {
        return serde_json::from_str(crate::catalog::JSON).map_err(|_| Error::new(Kind::Api, "The feature list is damaged. Reinstall the app."));
    }
    if op == "copy_owners" {
        // Which Cloudflare accounts a folder's copies belong to.
        return Ok(crate::snapshots::Snapshots::new(Path::new(text("data_dir"))).overview().map_or(Value::Null, |o| {
            o["zones"].as_array().into_iter().flatten().map(|z| z["account"]["id"].clone()).collect()
        }));
    }
    if op == "close" {
        sessions().open.remove(&session);
        return Ok(Value::Null);
    }
    let client = sessions().open.get(&session).cloned().ok_or_else(|| Error::new(Kind::Invalid, "Not connected."))?;
    let (zone, record, seen) = (text("zone_id"), text("record_id"), input["seen"].as_str());
    match op {
        "overview" => client.overview(),
        "zone" => client.zone(zone),
        "features" => client.features(zone),
        "export" => client.export(zone).map(Value::from),
        "history" => Ok(client.history().into()),
        "create_record" => client.create_record(zone, &input["record"]),
        "update_record" => client.update_record(zone, record, &input["record"], seen),
        "delete_record" => client.delete_record(zone, record, seen),
        "undo" => client.undo(text("history_id")),
        "snapshots" => client.snapshots(zone).map(Value::from),
        "compare" => client.compare(zone, text("snapshot_id")),
        "restore" => client.restore(zone, text("snapshot_id"), text("fingerprint")),
        "preview_batch" => client.preview_batch(zone, &input["request"]),
        "apply_batch" => client.apply_batch(zone, text("title"), &input["request"], text("fingerprint")),
        "copy_records" => client.copy_records(zone, &input["ids"], text("target_id"), input["rewrite"] == true),
        "email_setup" => client.email_setup(zone, text("provider"), &input["values"]),
        "mark_seen" => { client.mark_seen(zone); Ok(Value::Null) }
        "set_dnssec" => client.set_dnssec(zone, input["on"] == true),
        "set_setting" => client.set_setting(zone, text("name"), &input["value"]),
        "purge_cache" => client.purge_cache(zone),
        "request" => client.request(text("method"), text("path"), &input["params"], &input["query"], &input["body"]),
        _ => Err(Error::new(Kind::Invalid, "Unknown operation.")),
    }
}

/// Never panics, whatever the input.
pub fn call(session: u64, input: &[u8]) -> String {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let input = serde_json::from_slice(input).map_err(|_| Error::new(Kind::Invalid, "Invalid request."))?;
        dispatch(session, &input)
    }))
    .unwrap_or_else(|_| Err(Error::new(Kind::Api, "Something went wrong in the app.")));
    match result {
        Ok(result) => json!({"ok": true, "result": result}),
        Err(e) => json!({"ok": false, "kind": format!("{:?}", e.kind), "message": e.message}),
    }.to_string()
}

/// # Safety
/// `input` must be a NUL-terminated string. Release the result with `core_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn core_call(session: u64, input: *const c_char) -> *mut c_char {
    // SAFETY: checked for null, and the caller promises it is NUL-terminated.
    let input = if input.is_null() { &[] } else { unsafe { CStr::from_ptr(input) }.to_bytes() };
    // JSON escapes NUL characters, so this can't fail.
    CString::new(call(session, input)).unwrap_or_default().into_raw()
}

/// # Safety
/// `text` must come from `core_call` and be freed only once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn core_free(text: *mut c_char) {
    if !text.is_null() {
        // SAFETY: the caller promises this pointer came from `into_raw` above.
        drop(unsafe { CString::from_raw(text) });
    }
}
