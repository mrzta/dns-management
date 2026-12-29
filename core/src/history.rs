//! Encrypted, append-only log of every change, so any of them can be undone.
use crate::protect;
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct History {
    file: PathBuf,
    lock: Mutex<u64>,
    /// What was read last, and how long the file was then.
    cache: Mutex<(u64, Vec<Value>)>,
}

impl History {
    pub fn new(dir: &Path) -> Self {
        let history = Self { file: dir.join("history.dat"), lock: Mutex::new(0), cache: Mutex::default() };
        history.encrypt_old_file(&dir.join("history.jsonl"));
        history
    }

    /// Versions up to 1.3 kept plain text. It is deleted only once the encrypted copy can be read back.
    fn encrypt_old_file(&self, old: &Path) {
        let Ok(bytes) = fs::read(old) else { return };
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        if lines.iter().all(|line| self.append(line).is_ok()) && lines.iter().all(|line| line["time"].is_null() || self.list().iter().any(|e| e["id"] == line["id"])) {
            let _ = fs::remove_file(old);
        }
    }

    fn append(&self, line: &Value) -> Result<(), String> {
        let write = || -> std::io::Result<()> {
            if let Some(dir) = self.file.parent() {
                fs::create_dir_all(dir)?;
            }
            let sealed = protect::seal_line(&line.to_string()).ok_or_else(|| std::io::Error::other("Windows couldn't encrypt it."))?;
            let mut file = OpenOptions::new().create(true).append(true).open(&self.file)?;
            // One write, on a line of its own, even if an earlier write was cut short.
            file.write_all(format!("\n{sealed}\n").as_bytes())?;
            file.sync_data()
        };
        write().map_err(|e| format!("Couldn't save the undo history, so nothing was changed. {e}"))
    }

    /// Saved before the change is sent. If this fails, the change must not happen.
    pub fn begin(&self, zone_id: &str, zone: &str, action: &str, before: &Value, intended: &Value) -> Result<String, String> {
        let mut last = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        *last = now.max(*last + 1);
        // The app and the MCP server can write at the same time, so ids include the process.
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
        let length = fs::metadata(&self.file).map_or(0, |m| m.len());
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.0 != length || length == 0 {
            *cache = (length, self.read());
        }
        cache.1.clone()
    }

    fn read(&self) -> Vec<Value> {
        let bytes = fs::read(&self.file).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let mut entries: Vec<Value> = Vec::new();
        let mut index = std::collections::HashMap::new();
        for line in text.lines().filter(|l| !l.is_empty()).filter_map(|l| serde_json::from_str::<Value>(&protect::open_line(l)?).ok()) {
            let Some(id) = line["id"].as_str().map(str::to_string) else { continue };
            match index.get(&id) {
                Some(&at) => {
                    let entry: &mut Value = &mut entries[at];
                    if let (Some(entry), Some(line)) = (entry.as_object_mut(), line.as_object()) {
                        entry.extend(line.clone());
                    }
                }
                None if line["zone_id"].is_string() && line["time"].is_u64() && line["action"].is_string() => {
                    index.insert(id, entries.len());
                    entries.push(line);
                }
                None => {} // the start of this change was damaged
            }
        }
        entries.reverse();
        entries
    }
}
