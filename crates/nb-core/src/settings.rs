//! Settings: the same names, defaults, checks and file as 0.8.2.2's settings.py.
//! Saved as settings.json in the data folder. Only the Settings dialog changes it.
use serde_json::{Map, Value, json};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

enum Allowed {
    Choices(Vec<Value>),
    Range(f64, f64),
}

fn workers_default() -> i64 {
    std::env::var("MATH_NOTEBOOK_WORKERS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(2)
}

fn spec() -> Vec<(&'static str, Value, Allowed)> {
    use Allowed::*;
    let b = || Choices(vec![json!(true), json!(false)]);
    let s = |list: &[&str]| Choices(list.iter().map(|x| json!(x)).collect());
    vec![
        ("read_picture_graphs", json!(true), b()),
        (
            "pages_at_once",
            json!(workers_default()),
            Choices(vec![json!(1), json!(2)]),
        ),
        ("check_readings", json!(true), b()),
        (
            "sound_profile",
            json!("gentle"),
            s(&[
                "gentle",
                "warm-acoustic",
                "soft-synth",
                "crisp-piano",
                "high-contrast",
                "progress",
                "piano",
                "guitar",
                "harp",
                "marimba",
                "kalimba",
                "vibraphone",
                "flute",
                "cello",
                "beep",
                "soft-square",
                "chirp",
                "chiptune",
                "retro-triangle",
                "bubble",
                "arcade",
            ]),
        ),
        ("sound_design", json!("fitted"), s(&["fitted", "original"])),
        ("pitch_glide", json!(true), b()),
        ("slope_sound", json!(false), b()),
        ("step_into_equations", json!(true), b()),
        ("check_updates", json!(false), b()),
        ("say_equations", json!(true), b()),
        ("equation_speech", json!("maths"), s(&["maths", "typed"])),
        (
            "bass_mode",
            json!("x-and-y"),
            s(&["x-and-y", "x-only", "y-only", "off"]),
        ),
        ("stereo_width", json!("original"), s(&["original", "wider"])),
        (
            "step",
            json!(0.5),
            Choices(vec![json!(0.1), json!(0.25), json!(0.5), json!(1)]),
        ),
        (
            "play_speed_ms",
            json!(400),
            Choices(vec![json!(800), json!(400), json!(250), json!(150)]),
        ),
        ("cues", json!(true), b()),
        ("volume", json!(0.25), Range(0.05, 0.5)),
        ("bass_volume", json!(0.35), Range(0.1, 0.9)),
        ("free_move_tones", json!(true), b()),
        ("dot_sounds", json!("new"), s(&["new", "original"])),
        (
            "graph_numbers",
            json!("half"),
            s(&["half", "tenth", "exact"]),
        ),
        (
            "graph_line_numbers",
            json!("rounded"),
            s(&["rounded", "exact"]),
        ),
        // Rust only (not in 0.8.2.2): Version B's document as an accessible-doc document,
        // where NVDA reads equations inside the text. On since 2026-11-29: the author ear-tested
        // it, and with it off a new user heard equations only as typed characters.
        ("uia_document", json!(true), b()),
        // Rust only: Version B's status line speaks its messages. On since 2026-11-29: with it
        // off, the words for equations, headings, table cells and the sound lessons reached
        // nobody on a fresh computer (the author's own copy had it on). Off: F6 or NVDA+End.
        ("status_speaks", json!(true), b()),
        // Rust only: each line checked as it is typed (F9's check), a soft ding and a tinted
        // line when it does not follow from the line above. Off until the author has heard it.
        ("check_lines_as_typed", json!(false), b()),
        // Rust only: a step made with a key sounds its height at once (no slide from the last
        // height, a quick start); playing (Space) still slides. Off until the author has heard it.
        ("instant_steps", json!(false), b()),
    ]
}

/// Python's `value in allowed` with its number rules: 1 == 1.0, but True is not 1 here
/// because Python then also checks the type against the default's.
fn python_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        _ => "other",
    }
}

/// Python's repr of a JSON value, for the same refusal messages as 0.8.2.2.
fn py_repr(v: &Value) -> String {
    match v {
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Null => "None".into(),
        // Python picks " when the text has ' but no ", else '.
        Value::String(s) if s.contains('\'') && !s.contains('"') => {
            format!("\"{}\"", s.replace('\\', "\\\\"))
        }
        Value::String(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
        Value::Number(n) if n.is_f64() => {
            let f = n.as_f64().unwrap();
            if f.fract() == 0.0 && f.abs() < 1e16 {
                format!("{f:.1}")
            } else {
                format!("{f}")
            }
        }
        other => other.to_string(),
    }
}

fn fmt_num(f: f64) -> String {
    if f.fract() == 0.0 {
        format!("{f:.1}")
    } else {
        format!("{f}")
    }
}

pub fn defaults() -> Map<String, Value> {
    spec()
        .into_iter()
        .map(|(n, d, _)| (n.to_string(), d))
        .collect()
}

fn path() -> std::path::PathBuf {
    crate::paths::data_dir().join("settings.json")
}

/// Check every given value; unknown names and wrong values are refused with a reason.
pub fn validate(values: &Value) -> Result<Map<String, Value>, String> {
    let Value::Object(values) = values else {
        return Err("Settings must be a set of names and values.".into());
    };
    let spec = spec();
    let mut clean = Map::new();
    for (name, value) in values {
        let Some((_, default, allowed)) = spec.iter().find(|(n, _, _)| n == name) else {
            return Err(format!("Unknown setting: {name}."));
        };
        match allowed {
            Allowed::Range(lo, hi) => {
                let ok = matches!(value, Value::Number(_))
                    && value.as_f64().is_some_and(|f| *lo <= f && f <= *hi);
                if !ok {
                    return Err(format!(
                        "{name} must be a number from {} to {}.",
                        fmt_num(*lo),
                        fmt_num(*hi)
                    ));
                }
            }
            Allowed::Choices(list) => {
                // Python: `True in [1, 2]` is true, so bools pass the membership test for 0/1
                // and are then refused by the type check below.
                let member = list.iter().any(|c| match (value, c) {
                    (Value::Bool(b), Value::Number(n)) => {
                        n.as_f64() == Some(if *b { 1.0 } else { 0.0 })
                    }
                    _ => python_eq(value, c),
                });
                let same_type = kind(value) == kind(default)
                    || (kind(default) == "float" && kind(value) == "int");
                if !member || !same_type {
                    return Err(format!("{name} cannot be {}.", py_repr(value)));
                }
            }
        }
        clean.insert(name.clone(), value.clone());
    }
    Ok(clean)
}

fn load_unlocked() -> Map<String, Value> {
    let mut values = defaults();
    if let Ok(text) = std::fs::read_to_string(path()) {
        if let Ok(Value::Object(saved)) = serde_json::from_str::<Value>(&text) {
            for (name, value) in saved {
                let one = Value::Object(Map::from_iter([(name, value)]));
                if let Ok(clean) = validate(&one) {
                    values.extend(clean); // one bad value does not lose the others
                }
            }
        }
    }
    values
}

/// All settings: saved values over the defaults. A damaged file gives the defaults.
pub fn load() -> Map<String, Value> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_unlocked()
}

/// Save some settings (the rest keep their values). Returns all settings.
pub fn save(changes: &Value) -> Result<Map<String, Value>, String> {
    let clean = validate(changes)?;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut values = load_unlocked();
    values.extend(clean);
    let p = path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("tmp");
    let text = crate::pyjson::dumps_indent1(&Value::Object(values.clone()));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(values)
}

pub fn reset() -> Map<String, Value> {
    {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::remove_file(path());
    }
    load()
}

pub fn get(name: &str) -> Value {
    load().remove(name).unwrap_or(Value::Null)
}

/// What GET /api/settings answers.
pub fn payload() -> Value {
    json!({"values": load(), "defaults": defaults()})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_like_python() {
        assert!(validate(&json!({"volume": 0.3})).is_ok());
        assert_eq!(
            validate(&json!({"volume": 0.9})).unwrap_err(),
            "volume must be a number from 0.05 to 0.5."
        );
        assert_eq!(
            validate(&json!({"volume": true})).unwrap_err(),
            "volume must be a number from 0.05 to 0.5."
        );
        assert_eq!(
            validate(&json!({"nope": 1})).unwrap_err(),
            "Unknown setting: nope."
        );
        assert!(validate(&json!({"step": 1})).is_ok()); // int for a float setting
        assert!(validate(&json!({"step": 0.25})).is_ok());
        assert_eq!(
            validate(&json!({"step": 0.3})).unwrap_err(),
            "step cannot be 0.3."
        );
        assert_eq!(
            validate(&json!({"pages_at_once": true})).unwrap_err(),
            "pages_at_once cannot be True."
        );
        assert_eq!(
            validate(&json!({"cues": 1})).unwrap_err(),
            "cues cannot be 1."
        );
        assert_eq!(
            validate(&json!({"sound_design": "x"})).unwrap_err(),
            "sound_design cannot be 'x'."
        );
        assert_eq!(
            validate(&json!([1])).unwrap_err(),
            "Settings must be a set of names and values."
        );
    }
}
