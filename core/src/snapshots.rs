//! Local copies of each zone. A new one is kept whenever something changed.
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const KEEP_PER_ZONE: usize = 200;

pub struct Snapshots {
    dir: PathBuf,
    lock: Mutex<()>,
}

/// Writes to a temporary file first, so a crash can't leave a half-written copy.
fn write(path: &Path, value: &Value) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, value.to_string())?;
    fs::rename(temp, path)
}

fn read(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

impl Snapshots {
    pub fn new(data_dir: &Path) -> Self {
        Self { dir: data_dir.join("copies"), lock: Mutex::new(()) }
    }

    pub fn save_overview(&self, overview: &Value) {
        let _ = write(&self.dir.join("overview.json"), overview);
    }

    pub fn overview(&self) -> Option<Value> {
        read(&self.dir.join("overview.json"))
    }

    /// Oldest first.
    fn times(&self, zone_id: &str) -> Vec<u64> {
        let mut times: Vec<u64> = fs::read_dir(self.dir.join(zone_id)).into_iter().flatten().flatten()
            .filter_map(|f| f.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).collect();
        times.sort_unstable();
        times
    }

    fn path(&self, zone_id: &str, time: u64) -> PathBuf {
        self.dir.join(zone_id).join(format!("{time}.json"))
    }

    pub fn save(&self, zone_id: &str, zone: &Value, records: &[Value], dnssec: &Value) -> bool {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let times = self.times(zone_id);
        let last = times.last().and_then(|t| read(&self.path(zone_id, *t)));
        if last.is_some_and(|l| l["records"].as_array().is_some_and(|r| r == records) && l["dnssec"]["status"] == dnssec["status"]) {
            return true;
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let time = now.max(times.last().map_or(0, |t| t + 1));
        let state = json!({"time": time, "zone": zone, "records": records, "dnssec": dnssec});
        if write(&self.path(zone_id, time), &state).is_err() {
            return false;
        }
        for old in times.iter().take((times.len() + 1).saturating_sub(KEEP_PER_ZONE)) {
            let _ = fs::remove_file(self.path(zone_id, *old));
        }
        true
    }

    /// Newest first.
    pub fn list(&self, zone_id: &str) -> Vec<Value> {
        self.times(zone_id).into_iter().rev().filter_map(|t| {
            let state = read(&self.path(zone_id, t))?;
            Some(json!({"id": t.to_string(), "time": t, "count": state["records"].as_array()?.len()}))
        }).collect()
    }

    pub fn load(&self, zone_id: &str, id: &str) -> Option<Value> {
        read(&self.path(zone_id, id.parse().ok()?))
    }

    pub fn latest_id(&self, zone_id: &str) -> Option<String> {
        self.times(zone_id).last().map(u64::to_string)
    }

    pub fn latest(&self, zone_id: &str) -> Option<Value> {
        read(&self.path(zone_id, *self.times(zone_id).last()?))
    }
}
