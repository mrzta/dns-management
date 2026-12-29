//! Encrypted local copies of each zone. A new one is kept whenever something changed.
use crate::protect;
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
    fs::write(&temp, protect::seal(value.to_string().as_bytes()).ok_or_else(|| std::io::Error::other("Windows couldn't encrypt it."))?)?;
    fs::rename(temp, path)
}

fn read(path: &Path) -> Option<Value> {
    serde_json::from_slice(&protect::open(&fs::read(path).ok()?)?).ok()
}

impl Snapshots {
    pub fn new(data_dir: &Path) -> Self {
        let copies = Self { dir: data_dir.join("copies"), lock: Mutex::new(()) };
        copies.encrypt_old_files();
        copies
    }

    /// Versions up to 1.3 kept plain text. Each file is deleted only once its encrypted copy can be read back.
    fn encrypt_old_files(&self) {
        let list = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).collect::<Vec<_>>();
        let zones = list(&self.dir).into_iter().filter(|p| p.is_dir()).flat_map(|p| list(&p));
        for old in list(&self.dir).into_iter().chain(zones).filter(|p| p.extension().is_some_and(|e| e == "json")) {
            let Some(value) = fs::read(&old).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
            let new = old.with_extension("dat");
            if write(&new, &value).is_ok() && read(&new).as_ref() == Some(&value) {
                let _ = fs::remove_file(&old);
            }
        }
    }

    pub fn save_overview(&self, overview: &Value) {
        let _ = write(&self.dir.join("overview.dat"), overview);
    }

    pub fn overview(&self) -> Option<Value> {
        read(&self.dir.join("overview.dat"))
    }

    /// Oldest first.
    fn times(&self, zone_id: &str) -> Vec<u64> {
        let mut times: Vec<u64> = fs::read_dir(self.dir.join(zone_id)).into_iter().flatten().flatten()
            .filter_map(|f| f.file_name().to_str()?.strip_suffix(".dat")?.parse().ok()).collect();
        times.sort_unstable();
        times
    }

    fn path(&self, zone_id: &str, time: u64) -> PathBuf {
        self.dir.join(zone_id).join(format!("{time}.dat"))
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

    /// For the sample account: a copy from yesterday.
    pub fn seed(&self, zone_id: &str, records: &[Value]) {
        const DAY: u64 = 24 * 60 * 60 * 1000;
        let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64).saturating_sub(DAY);
        let _ = write(&self.path(zone_id, time), &json!({"time": time, "records": records, "dnssec": null}));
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

    pub fn latest(&self, zone_id: &str) -> Option<Value> {
        read(&self.path(zone_id, *self.times(zone_id).last()?))
    }
}
