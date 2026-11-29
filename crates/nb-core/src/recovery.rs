//! Unsaved work kept as drafts (desktop/recovery.cjs): one draft file per running copy of the
//! notebook, `<pid>-<uuid>.json` in the recovery folder. A draft whose program is still running
//! is never offered to another copy. Files are written beside the target, flushed and then
//! renamed over it, so a failed write leaves the old draft readable.
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Recovery {
    folder: PathBuf,
    id: String,
    lock: Mutex<()>,
}

/// A random version-4 UUID from the system's random source.
pub fn uuid() -> String {
    let mut b = [0u8; 16];
    fill_random(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex::encode(b);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

#[cfg(windows)]
fn fill_random(buf: &mut [u8]) {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(alg: *mut core::ffi::c_void, buf: *mut u8, len: u32, flags: u32) -> i32;
    }
    // BCRYPT_USE_SYSTEM_PREFERRED_RNG = 2
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32, 2) };
    assert!(status == 0, "the system random source failed");
}

#[cfg(not(windows))]
fn fill_random(buf: &mut [u8]) {
    use std::io::Read;
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(buf)).expect("no random source");
}

fn is_hex_uuid(s: &str) -> bool {
    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase() || c == '-')
}

/// `<pid>-<uuid>` → pid.
fn draft_pid(key: &str) -> Option<u32> {
    let (pid, rest) = key.split_once('-')?;
    (!pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()) && is_hex_uuid(rest)).then(|| pid.parse().ok())?
}

#[cfg(windows)]
pub fn process_running(pid: u32) -> bool {
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
        fn GetExitCodeProcess(h: *mut core::ffi::c_void, code: *mut u32) -> i32;
        fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
        fn GetLastError() -> u32;
    }
    // PROCESS_QUERY_LIMITED_INFORMATION
    let h = unsafe { OpenProcess(0x1000, 0, pid) };
    if h.is_null() {
        // ERROR_INVALID_PARAMETER means there is no such process; anything else (access
        // denied) means it exists, as Node's process.kill(pid, 0) reports.
        return unsafe { GetLastError() } != 87;
    }
    let mut code = 0u32;
    let ok = unsafe { GetExitCodeProcess(h, &mut code) };
    unsafe { CloseHandle(h) };
    ok == 0 || code == 259 // STILL_ACTIVE
}

#[cfg(not(windows))]
pub fn process_running(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

fn retry<T>(mut op: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    // Windows can briefly refuse a replacement while another program is reading the file.
    let mut wait = 10;
    loop {
        match op() {
            Ok(v) => return Ok(v),
            Err(e) if wait <= 320 && matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ResourceBusy) => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                wait *= 2;
            }
            Err(e) => return Err(e),
        }
    }
}

/// Write and flush a sibling first, then rename it over the file.
pub fn write_atomic(file: &Path, content: &str) -> std::io::Result<()> {
    let dir = file.parent().unwrap_or(Path::new("."));
    let temp = dir.join(format!(".mathnb-{}-{}.tmp", std::process::id(), uuid()));
    let result = (|| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
        drop(f);
        retry(|| std::fs::rename(&temp, file))
    })();
    let _ = std::fs::remove_file(&temp);
    result
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Recovery {
    pub fn new(folder: PathBuf) -> Self {
        Recovery { folder, id: format!("{}-{}", std::process::id(), uuid()), lock: Mutex::new(()) }
    }

    fn file(&self, key: &str) -> PathBuf {
        self.folder.join(format!("{key}.json"))
    }

    fn available(&self, key: &str) -> bool {
        match draft_pid(key) {
            Some(pid) => key == self.id || !process_running(pid),
            None => false,
        }
    }

    fn read(&self, key: &str) -> Result<Value, String> {
        let unreadable = || "This recovery draft could not be read.".to_string();
        let file = self.file(key);
        let meta = std::fs::symlink_metadata(&file).map_err(|e| e.to_string())?;
        if !meta.is_file() {
            return Err("This recovery draft is not a regular file.".into());
        }
        let draft: Value = serde_json::from_str(&std::fs::read_to_string(&file).map_err(|e| e.to_string())?).map_err(|_| unreadable())?;
        let notebook: Value = serde_json::from_str(draft["content"].as_str().ok_or_else(unreadable)?).map_err(|_| unreadable())?;
        let graphs_ok = match notebook.get("graphs") {
            None | Some(Value::Null) | Some(Value::Object(_)) => true,
            _ => false,
        };
        let caret_ok = match draft.get("caret") {
            None | Some(Value::Null) => true,
            Some(Value::String(c)) => c.strip_prefix("recovery-caret-").is_some_and(is_hex_uuid),
            _ => false,
        };
        if notebook["format"] != "math-notebook" || !notebook["html"].is_string() || !graphs_ok
            || !draft["name"].is_string() || !draft["updated"].as_f64().is_some_and(f64::is_finite) || !caret_ok {
            return Err(unreadable());
        }
        Ok(draft)
    }

    pub fn write(&self, name: &Value, content: &Value, caret: &Value) -> Result<(), String> {
        let _g = self.lock.lock().unwrap();
        std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
        let mut draft = serde_json::Map::new();
        draft.insert("name".into(), name.clone());
        draft.insert("content".into(), content.clone());
        if !caret.is_null() {
            draft.insert("caret".into(), caret.clone()); // JSON.stringify leaves out undefined
        }
        draft.insert("updated".into(), json!(now_ms()));
        write_atomic(&self.file(&self.id), &Value::Object(draft).to_string()).map_err(|e| e.to_string())
    }

    pub fn clear(&self) -> Result<(), String> {
        let _g = self.lock.lock().unwrap();
        match retry(|| std::fs::remove_file(self.file(&self.id))) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    pub fn list(&self) -> Result<Value, String> {
        let _g = self.lock.lock().unwrap();
        let entries = match std::fs::read_dir(&self.folder) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({"drafts": [], "unreadable": 0})),
            Err(e) => return Err(e.to_string()),
        };
        let mut drafts = Vec::new();
        let mut unreadable = 0;
        for entry in entries.flatten() {
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            // Temporary files of a program that stopped mid-write are removed.
            if let Some(rest) = name.strip_prefix(".mathnb-").and_then(|r| r.strip_suffix(".tmp")) {
                if draft_pid(rest).is_some_and(|pid| !process_running(pid)) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
            let Some(key) = name.strip_suffix(".json") else { continue };
            if !self.available(key) {
                continue;
            }
            match self.read(key) {
                Ok(d) => drafts.push(json!({"id": key, "name": d["name"], "updated": d["updated"]})),
                Err(_) if !entry.path().exists() => {}
                Err(_) => unreadable += 1,
            }
        }
        drafts.sort_by(|a, b| b["updated"].as_f64().partial_cmp(&a["updated"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
        Ok(json!({"drafts": drafts, "unreadable": unreadable}))
    }

    pub fn take(&self, key: &str) -> Result<Value, String> {
        let _g = self.lock.lock().unwrap();
        if !self.available(key) {
            return Err("This draft is in use or is no longer available.".into());
        }
        let draft = self.read(key)?;
        if key != self.id {
            if self.file(&self.id).exists() {
                return Err("Save or discard your current draft before recovering another one.".into());
            }
            // Claim the draft in one step; if the program stops before opening it, it is offered again.
            retry(|| std::fs::rename(self.file(key), self.file(&self.id))).map_err(|e| e.to_string())?;
        }
        let mut out = json!({"content": draft["content"]});
        if let Some(c) = draft.get("caret") {
            out["caret"] = c.clone();
        }
        Ok(out)
    }

    pub fn discard(&self, key: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap();
        if !self.available(key) {
            return Err("This draft is in use or is no longer available.".into());
        }
        match retry(|| std::fs::remove_file(self.file(key))) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafts_round_trip_and_stay_with_their_owner() {
        let dir = std::env::temp_dir().join(format!("nb-recovery-{}", uuid()));
        let r = Recovery::new(dir.clone());
        let nb = json!({"format": "math-notebook", "version": 1, "html": "<p>x</p>"}).to_string();
        r.write(&json!("Draft"), &json!(nb), &Value::Null).unwrap();
        let list = r.list().unwrap();
        assert_eq!(list["drafts"].as_array().unwrap().len(), 1);
        let id = list["drafts"][0]["id"].as_str().unwrap().to_string();
        assert_eq!(r.take(&id).unwrap()["content"], json!(nb));
        // A draft of a program that is still running (this test's own pid, other uuid) is not offered.
        let other = format!("{}-{}", std::process::id(), uuid());
        std::fs::write(dir.join(format!("{other}.json")), json!({"name": "x", "content": nb, "updated": 1}).to_string()).unwrap();
        assert_eq!(r.list().unwrap()["drafts"].as_array().unwrap().len(), 1);
        assert!(r.take(&other).is_err());
        // A stopped program's draft (pid 4294967 never exists) is offered; a damaged one is counted.
        let gone = format!("4294967-{}", uuid());
        std::fs::write(dir.join(format!("{gone}.json")), "{not json").unwrap();
        assert_eq!(r.list().unwrap()["unreadable"], 1);
        r.clear().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
