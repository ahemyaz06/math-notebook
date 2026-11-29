//! Equations said the way NVDA says them in browse mode (math_speech.py): with MathCAT 0.7.2,
//! the version NVDA carries, reading NVDA's own rules folder and the maths settings in the
//! user's nvda.ini (language, speech style, verbosity). MathCAT is itself written in Rust, so it
//! is built into the notebook; only its rules come from NVDA.
//!
//! Without NVDA's rules, `speak` gives None and the notebook says equations in their typed form,
//! as 0.8.2.2 does. Tests get None too (MATH_NOTEBOOK_TEST=1) unless MATH_NOTEBOOK_TEST_MATHCAT=1.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};

type Job = (Vec<String>, Sender<Result<Vec<Option<String>>, String>>);

const CACHE_LIMIT: usize = 5000;

/// MathCAT keeps its rules and settings per thread, so every call runs on one worker thread.
static WORKER: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();

fn rules_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("MATH_NOTEBOOK_MATHCAT_RULES") {
        out.push(PathBuf::from(p));
    }
    for env in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(env) {
            out.push(PathBuf::from(pf).join("NVDA").join("include").join("nvda-mathcat").join("assets").join("Rules"));
        }
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        out.push(PathBuf::from(appdata).join("nvda").join("addons").join("MathCAT").join("globalPlugins").join("MathCAT").join("Rules"));
    }
    out
}

/// The [math] [[speech]] settings in the user's nvda.ini, as MathCAT preference names.
pub fn nvda_preferences() -> Vec<(String, String)> {
    let mut prefs: Vec<(String, String)> = [("Language", "en"), ("SpeechStyle", "SimpleSpeak"), ("Verbosity", "Medium"), ("Impairment", "Blindness")]
        .iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let set = |prefs: &mut Vec<(String, String)>, k: &str, v: &str| {
        if let Some(p) = prefs.iter_mut().find(|p| p.0 == k) {
            p.1 = v.to_string();
        }
    };
    let Some(appdata) = std::env::var_os("APPDATA") else { return prefs };
    let Ok(bytes) = std::fs::read(PathBuf::from(appdata).join("nvda").join("nvda.ini")) else { return prefs };
    let text = String::from_utf8_lossy(&bytes);
    let mut section: Vec<String> = Vec::new();
    let mut styles: HashMap<String, String> = HashMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') {
            let depth = line.len() - line.trim_start_matches('[').len();
            section.truncate(depth.saturating_sub(1));
            section.push(line.trim_matches(|c| c == '[' || c == ']').to_string());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if section.first().map(String::as_str) != Some("math") {
            continue;
        }
        let (key, value) = (key.trim(), value.trim());
        if section.len() == 2 && section[1] == "speech" {
            let name = match key { "language" => "Language", "verbosity" => "Verbosity", "impairment" => "Impairment", _ => "" };
            if !name.is_empty() && !value.is_empty() {
                set(&mut prefs, name, value);
            }
        } else if section.len() == 3 && section[1] == "speech" && key == "speechStyle" && !value.is_empty() {
            styles.insert(section[2].clone(), value.to_string());
        }
    }
    let language = prefs[0].1.split('-').next().unwrap_or("").to_string();
    if let Some(style) = styles.get(&language) {
        set(&mut prefs, "SpeechStyle", style);
    }
    if ["auto", "windows", ""].contains(&prefs[0].1.to_lowercase().as_str()) {
        set(&mut prefs, "Language", "en");
    }
    prefs
}

/// The MathCAT add-on's own speech settings (its `%APPDATA%\MathCAT\prefs.yaml`, "Speech"), when
/// that add-on is installed: it speaks with these and not with nvda.ini's [math] settings, so the
/// app's words for an equation match what NVDA says in the document. (The author heard ClearSpeak
/// from NVDA, "the fraction with numerator", while the app said SimpleSpeak's "fraction ... over",
/// 2026-11-28.) Its ClearSpeak options come as MathCAT's "ClearSpeak_<name>" preferences.
pub fn mathcat_addon_preferences() -> Vec<(String, String)> {
    let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) else { return vec![] };
    if !appdata.join("nvda").join("addons").join("MathCAT").is_dir() {
        return vec![];
    }
    let Ok(text) = std::fs::read_to_string(appdata.join("MathCAT").join("prefs.yaml")) else { return vec![] };
    let mut out = Vec::new();
    let mut in_speech = false;
    let mut group = String::new();
    for raw in text.lines() {
        let indent = raw.len() - raw.trim_start().len();
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if indent == 0 {
            in_speech = line == "Speech:";
            continue;
        }
        if !in_speech {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim().trim_matches(|c| c == '\'' || c == '"');
        if indent == 2 {
            group = if value.is_empty() { key.to_string() } else { String::new() };
            if ["SpeechStyle", "Verbosity", "Language", "Impairment", "SubjectArea", "Chemistry"].contains(&key) && !value.is_empty() {
                out.push((key.to_string(), value.to_string()));
            }
        } else if indent == 4 && group == "ClearSpeak" && !value.is_empty() {
            out.push((format!("ClearSpeak_{key}"), value.to_string()));
        }
    }
    out
}

fn load() -> bool {
    if std::env::var("MATH_NOTEBOOK_TEST").as_deref() == Ok("1") && std::env::var("MATH_NOTEBOOK_TEST_MATHCAT").as_deref() != Ok("1") {
        return false;
    }
    use libmathcat::interface::*;
    for rules in rules_candidates() {
        if !rules.is_dir() || set_rules_dir(rules.to_string_lossy().into_owned()).is_err() {
            continue;
        }
        let _ = set_preference("TTS".into(), "None".into()); // words only, no speech-engine markup
        // nvda.ini's [math] settings, then the MathCAT add-on's own, which win when it is there
        for (name, value) in nvda_preferences().into_iter().chain(mathcat_addon_preferences()) {
            let _ = set_preference(name, value); // a value this MathCAT does not know keeps its default
        }
        if set_mathml("<math><mi>x</mi></math>".into()).is_ok() && get_spoken_text().is_ok() {
            return true;
        }
    }
    false
}

fn worker() -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    std::thread::Builder::new().name("MathCAT".into()).spawn(move || {
        let ready = load();
        let mut cache: HashMap<String, Option<String>> = HashMap::new();
        for (items, reply) in rx {
            if !ready {
                let _ = reply.send(Err(NOT_HERE.to_string()));
                continue;
            }
            let out = items.into_iter().map(|m| {
                if let Some(w) = cache.get(&m) {
                    return w.clone();
                }
                let words = libmathcat::interface::set_mathml(m.clone()).ok()
                    .and_then(|_| libmathcat::interface::get_spoken_text().ok())
                    .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|t| !t.is_empty());
                if cache.len() >= CACHE_LIMIT {
                    cache.clear();
                }
                cache.insert(m, words.clone());
                words
            }).collect();
            let _ = reply.send(Ok(out));
        }
    }).expect("MathCAT thread");
    tx
}

const NOT_HERE: &str = "MathCAT (from NVDA) is not on this computer.";

/// Words for each MathML string (None where MathCAT could not say it). Err when MathCAT's rules
/// are not on this computer (the notebook then says equations in their typed form).
pub fn speak(mathml: &[String]) -> Result<Vec<Option<String>>, String> {
    let lost = || "The MathCAT thread stopped.".to_string();
    let tx = WORKER.get_or_init(|| Mutex::new(worker())).lock().map_err(|_| lost())?.clone();
    let (reply, answer) = channel();
    tx.send((mathml.to_vec(), reply)).map_err(|_| lost())?;
    answer.recv().map_err(|_| lost())?
}

pub fn available() -> bool {
    speak(&[]).is_ok()
}
