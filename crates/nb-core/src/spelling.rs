//! Spelling from the Windows spell checker (spelling.py): the same one that draws the red
//! underlines, so they agree. Reached through its COM interface; all calls run on one thread
//! that owns it. Positions count UTF-16 units, as JavaScript does.
//!
//! Under MATH_NOTEBOOK_TEST=1, `add` does not touch the person's real Windows dictionary: the
//! word is only remembered for this run (0.8.2.2's tests did add to the real dictionary).
use serde_json::{Value, json};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub struct Mistake {
    /// Where the word starts, in UTF-16 units (JavaScript string positions).
    pub start: usize,
    /// Its length in UTF-16 units.
    pub length: usize,
    pub word: String,
    /// "suggest", "replace" or "delete" (the spell checker's corrective action).
    pub action: &'static str,
    pub suggestions: Vec<String>,
}

impl Mistake {
    pub fn to_json(&self) -> Value {
        json!({"start": self.start, "length": self.length, "word": self.word, "action": self.action, "suggestions": self.suggestions})
    }
}

type Job = Box<dyn FnOnce(&mut Checker) -> Value + Send>;
static WORKER: OnceLock<Mutex<Sender<(Job, Sender<Result<Value, String>>)>>> = OnceLock::new();

#[cfg(windows)]
mod com {
    use std::ffi::c_void;
    pub type P = *mut c_void;
    #[repr(C)]
    pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);
    #[link(name = "ole32")]
    unsafe extern "system" {
        pub fn CoInitializeEx(r: P, flags: u32) -> i32;
        pub fn CoCreateInstance(clsid: *const Guid, outer: P, ctx: u32, iid: *const Guid, out: *mut P) -> i32;
        pub fn CoTaskMemFree(p: P);
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetUserDefaultLocaleName(buf: *mut u16, len: i32) -> i32;
    }
    // {7AB36653-1796-484B-BDFA-E74F1DB7C1DC} and {8E018A9D-2415-4677-BF08-794EA61F94BB}
    pub const CLSID_FACTORY: Guid = Guid(0x7AB36653, 0x1796, 0x484B, [0xBD, 0xFA, 0xE7, 0x4F, 0x1D, 0xB7, 0xC1, 0xDC]);
    pub const IID_FACTORY: Guid = Guid(0x8E018A9D, 0x2415, 0x4677, [0xBF, 0x08, 0x79, 0x4E, 0xA6, 0x1F, 0x94, 0xBB]);

    /// Method `index` of a COM object's table (0-2 are IUnknown's).
    pub unsafe fn method(obj: P, index: usize) -> *const c_void {
        unsafe { *(*(obj as *const *const *const c_void)).add(index) }
    }
    pub unsafe fn release(obj: P) {
        if !obj.is_null() {
            let f: extern "system" fn(P) -> u32 = unsafe { std::mem::transmute(method(obj, 2)) };
            f(obj);
        }
    }
    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    /// A string the spell checker allocated, freed after reading.
    pub unsafe fn take_string(p: *mut u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0;
        while unsafe { *p.add(n) } != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) });
        unsafe { CoTaskMemFree(p as P) };
        s
    }
}

pub struct Checker {
    #[cfg(windows)]
    checker: com::P,
    pub language: String,
    test_words: Vec<String>,
}

fn testing() -> bool {
    std::env::var("MATH_NOTEBOOK_TEST").as_deref() == Ok("1")
}

#[cfg(windows)]
impl Checker {
    fn new(language: &str) -> Result<Checker, String> {
        use com::*;
        unsafe {
            CoInitializeEx(std::ptr::null_mut(), 0); // COINIT_MULTITHREADED, as spelling.py
            let mut factory: P = std::ptr::null_mut();
            let hr = CoCreateInstance(&CLSID_FACTORY, std::ptr::null_mut(), 1, &IID_FACTORY, &mut factory);
            if hr != 0 || factory.is_null() {
                return Err("The Windows spell checker could not be started.".into());
            }
            let is_supported: extern "system" fn(P, *const u16, *mut i32) -> i32 = std::mem::transmute(method(factory, 4));
            let create: extern "system" fn(P, *const u16, *mut P) -> i32 = std::mem::transmute(method(factory, 5));
            let mut chosen = None;
            for tag in [language, "en-US"] {
                let mut ok = 0i32;
                if !tag.is_empty() && is_supported(factory, wide(tag).as_ptr(), &mut ok) == 0 && ok != 0 {
                    chosen = Some(tag.to_string());
                    break;
                }
            }
            let Some(lang) = chosen else {
                return Err("Windows has no spell checker for this language.".into());
            };
            let mut checker: P = std::ptr::null_mut();
            create(factory, wide(&lang).as_ptr(), &mut checker);
            if checker.is_null() {
                return Err("The Windows spell checker could not be started.".into());
            }
            Ok(Checker { checker, language: lang, test_words: Vec::new() })
        }
    }

    pub fn suggest(&mut self, word: &str) -> Vec<String> {
        use com::*;
        let mut out = Vec::new();
        unsafe {
            let suggest: extern "system" fn(P, *const u16, *mut P) -> i32 = std::mem::transmute(method(self.checker, 5));
            let mut found: P = std::ptr::null_mut();
            suggest(self.checker, wide(word).as_ptr(), &mut found);
            if found.is_null() {
                return out;
            }
            let next: extern "system" fn(P, u32, *mut *mut u16, *mut u32) -> i32 = std::mem::transmute(method(found, 3));
            while out.len() < 8 {
                let mut item: *mut u16 = std::ptr::null_mut();
                let mut fetched = 0u32;
                next(found, 1, &mut item, &mut fetched);
                if fetched == 0 {
                    break;
                }
                out.push(take_string(item));
            }
            release(found);
        }
        out
    }

    /// The mistakes in one piece of text.
    pub fn check(&mut self, text: &str) -> Vec<Mistake> {
        use com::*;
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut out = Vec::new();
        unsafe {
            let check: extern "system" fn(P, *const u16, *mut P) -> i32 = std::mem::transmute(method(self.checker, 4));
            let mut errors: P = std::ptr::null_mut();
            check(self.checker, wide(text).as_ptr(), &mut errors);
            if errors.is_null() {
                return out;
            }
            let next: extern "system" fn(P, *mut P) -> i32 = std::mem::transmute(method(errors, 3));
            for _ in 0..2000 {
                let mut error: P = std::ptr::null_mut();
                if next(errors, &mut error) != 0 {
                    break; // S_FALSE: no more
                }
                let get_u32 = |i: usize| -> u32 {
                    let f: extern "system" fn(P, *mut u32) -> i32 = std::mem::transmute(method(error, i));
                    let mut v = 0u32;
                    f(error, &mut v);
                    v
                };
                let (start, length, action) = (get_u32(3) as usize, get_u32(4) as usize, get_u32(5));
                let get_replacement: extern "system" fn(P, *mut *mut u16) -> i32 = std::mem::transmute(method(error, 6));
                let mut replacement: *mut u16 = std::ptr::null_mut();
                get_replacement(error, &mut replacement);
                let swap = take_string(replacement);
                release(error);
                let end = (start + length).min(units.len());
                let word = String::from_utf16_lossy(&units[start.min(end)..end]);
                let kind = match action { 1 => "suggest", 2 => "replace", 3 => "delete", _ => continue };
                let suggestions = match kind {
                    "suggest" => self.suggest(&word),
                    "replace" => vec![swap],
                    _ => Vec::new(),
                };
                out.push(Mistake { start, length, word, action: kind, suggestions });
            }
            release(errors);
        }
        // A word added during a test run is not a mistake for the rest of that run.
        out.retain(|m| !self.test_words.contains(&m.word));
        out
    }

    pub fn add(&mut self, word: &str) {
        if testing() {
            self.test_words.push(word.to_string());
            return;
        }
        use com::*;
        unsafe {
            let add: extern "system" fn(P, *const u16) -> i32 = std::mem::transmute(method(self.checker, 6));
            add(self.checker, wide(word).as_ptr());
        }
    }
}

#[cfg(not(windows))]
impl Checker {
    fn new(_: &str) -> Result<Checker, String> {
        Err("Spelling uses the Windows spell checker, which is only on Windows.".into())
    }
    pub fn suggest(&mut self, _: &str) -> Vec<String> { Vec::new() }
    pub fn check(&mut self, _: &str) -> Vec<Mistake> { Vec::new() }
    pub fn add(&mut self, _: &str) {}
}

fn user_language() -> String {
    #[cfg(windows)]
    {
        let mut buf = [0u16; 85];
        let n = unsafe { com::GetUserDefaultLocaleName(buf.as_mut_ptr(), 85) };
        if n > 1 {
            return String::from_utf16_lossy(&buf[..(n - 1) as usize]);
        }
    }
    "en-US".into()
}

fn worker() -> Sender<(Job, Sender<Result<Value, String>>)> {
    let (tx, rx) = channel::<(Job, Sender<Result<Value, String>>)>();
    std::thread::Builder::new().name("spelling".into()).spawn(move || {
        let mut state = Checker::new(&user_language());
        for (job, reply) in rx {
            let answer = match &mut state {
                Ok(c) => Ok(job(c)),
                Err(e) => Err(e.clone()),
            };
            let _ = reply.send(answer);
        }
    }).expect("spelling thread");
    tx
}

fn run(job: Job) -> Result<Value, String> {
    let tx = WORKER.get_or_init(|| Mutex::new(worker())).lock().map_err(|_| "The spell checker stopped.".to_string())?.clone();
    let (reply, answer) = channel();
    tx.send((job, reply)).map_err(|_| "The spell checker stopped.".to_string())?;
    answer.recv_timeout(std::time::Duration::from_secs(30)).map_err(|_| "The spell checker did not answer.".to_string())?
}

pub fn available() -> bool {
    language().is_ok()
}

pub fn language() -> Result<String, String> {
    run(Box::new(|c| json!(c.language))).map(|v| v.as_str().unwrap_or("").to_string())
}

/// Mistakes for each text in the list, in the same order (blank texts are not checked).
pub fn check(texts: &[String]) -> Result<Vec<Vec<Mistake>>, String> {
    let texts = texts.to_vec();
    let v = run(Box::new(move |c| {
        let all: Vec<Value> = texts.iter()
            .map(|t| Value::Array(if t.trim().is_empty() { Vec::new() } else { c.check(t).iter().map(Mistake::to_json).collect() }))
            .collect();
        Value::Array(all)
    }))?;
    Ok(v.as_array().unwrap().iter().map(|list| list.as_array().unwrap().iter().map(|m| Mistake {
        start: m["start"].as_u64().unwrap_or(0) as usize,
        length: m["length"].as_u64().unwrap_or(0) as usize,
        word: m["word"].as_str().unwrap_or("").to_string(),
        action: match m["action"].as_str() { Some("replace") => "replace", Some("delete") => "delete", _ => "suggest" },
        suggestions: m["suggestions"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect(),
    }).collect()).collect())
}

pub fn suggest(word: &str) -> Vec<String> {
    let w = word.to_string();
    run(Box::new(move |c| json!(c.suggest(&w))))
        .map(|v| v.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

/// Adds the word to the Windows dictionary (the one the red underlines use too).
pub fn add(word: &str) -> Result<(), String> {
    let w = word.to_string();
    run(Box::new(move |c| { c.add(&w); Value::Null })).map(|_| ())
}
