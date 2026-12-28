//! Append-only log of every change, so any of them can be undone.
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct History {
    file: PathBuf,
    lock: Mutex<u64>,
}

impl History {
    pub fn new(dir: &Path) -> Self {
        Self { file: dir.join("history.jsonl"), lock: Mutex::new(0) }
    }

    fn append(&self, line: &Value) -> Result<(), String> {
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.file.parent() {
                fs::create_dir_all(dir)?;
            }
            let mut file = OpenOptions::new().create(true).append(true).open(&self.file)?;
            // One write, on a line of its own, even if an earlier write was cut short.
            file.write_all(format!("\n{line}\n").as_bytes())?;
            file.sync_data()
        };
        write().map_err(|e| format!("Couldn't save the undo history, so nothing was changed. {e}"))
    }

    /// Saved before the change is sent. If this fails, the change must not happen.
    pub fn begin(&self, zone_id: &str, zone: &str, action: &str, before: &Value, intended: &Value) -> Result<String, String> {
        let mut last = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        *last = now.max(*last + 1);
        let id = format!("{last}-{}", std::process::id());
        self.append(&json!({"id": id, "time": now, "zone_id": zone_id, "zone": zone, "action": action, "before": before, "intended": intended}))?;
        Ok(id)
    }

    /// Best effort: the change already happened, so a failure here can't undo it.
    pub fn finish(&self, id: &str, fields: Value) {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut line = fields;
        line["id"] = json!(id);
        let _ = self.append(&line);
    }

    /// Newest first. Later lines with the same id fill in the outcome.
    pub fn list(&self) -> Vec<Value> {
        let bytes = fs::read(&self.file).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let mut entries: Vec<Value> = Vec::new();
        for line in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
            match entries.iter_mut().find(|e| e["id"] == line["id"]) {
                Some(entry) => {
                    if let (Some(entry), Some(line)) = (entry.as_object_mut(), line.as_object()) {
                        entry.extend(line.clone());
                    }
                }
                None if line["zone_id"].is_string() && line["time"].is_u64() && line["action"].is_string() => entries.push(line),
                None => {} // the start of this change was damaged
            }
        }
        entries.reverse();
        entries
    }
}
