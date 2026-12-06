//! JSON written exactly as Python's json.dumps writes it, so files and answers from the Rust
//! core can be compared byte for byte with the Python original's (compare/).
use serde_json::Value;
use std::fmt::Write;

/// `json.dumps(v, ensure_ascii=False)`: one line, ", " and ": " separators.
pub fn dumps(v: &Value) -> String {
    let mut out = String::new();
    write(&mut out, v, None, 0, false);
    out
}

/// `json.dumps(v, indent=1)` (ensure_ascii=True, as settings.py and meta.json use).
pub fn dumps_indent1(v: &Value) -> String {
    let mut out = String::new();
    write(&mut out, v, Some(1), 0, true);
    out
}

/// `json.dumps(v, ensure_ascii=True)` on one line (page records).
pub fn dumps_ascii(v: &Value) -> String {
    let mut out = String::new();
    write(&mut out, v, None, 0, true);
    out
}

/// Python's float repr: shortest round-trip digits, "1.0" for whole numbers,
/// exponent form outside 1e-4 .. 1e16.
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "NaN".into();
    }
    if f.is_infinite() {
        return if f > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    let a = f.abs();
    if a != 0.0 && (a < 1e-4 || a >= 1e16) {
        // Rust's {:e} gives the shortest digits too: 1e-5 -> "1e-5"; Python says "1e-05".
        let s = format!("{f:e}");
        let (mant, exp) = s.split_once('e').unwrap();
        let exp: i32 = exp.parse().unwrap();
        let sign = if exp < 0 { '-' } else { '+' };
        return format!("{mant}e{sign}{:02}", exp.abs());
    }
    let s = format!("{f}");
    if s.contains('.') { s } else { format!("{s}.0") }
}

fn string(out: &mut String, s: &str, ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c if ascii && !c.is_ascii() => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    let _ = write!(out, "\\u{unit:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn newline(out: &mut String, indent: Option<usize>, level: usize) {
    if let Some(n) = indent {
        out.push('\n');
        for _ in 0..n * level {
            out.push(' ');
        }
    }
}

fn write(out: &mut String, v: &Value, indent: Option<usize>, level: usize, ascii: bool) {
    let item_sep = if indent.is_some() { "," } else { ", " };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                let _ = write!(out, "{i}");
            } else if let Some(u) = n.as_u64() {
                let _ = write!(out, "{u}");
            } else {
                out.push_str(&float_repr(n.as_f64().unwrap()));
            }
        }
        Value::String(s) => string(out, s, ascii),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(item_sep);
                }
                newline(out, indent, level + 1);
                write(out, x, indent, level + 1, ascii);
            }
            newline(out, indent, level);
            out.push(']');
        }
        Value::Object(m) => {
            if m.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push_str(item_sep);
                }
                newline(out, indent, level + 1);
                string(out, k, ascii);
                out.push_str(": ");
                write(out, x, indent, level + 1, ascii);
            }
            newline(out, indent, level);
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matches_python() {
        assert_eq!(
            dumps(&json!({"a": [1, 2.5, "é"], "b": {}})),
            r#"{"a": [1, 2.5, "é"], "b": {}}"#
        );
        assert_eq!(
            dumps_ascii(&json!("\u{e9}\u{1d465}")),
            r#""\u00e9\ud835\udc65""#
        );
        assert_eq!(
            dumps_indent1(&json!({"a": [1, 2]})),
            "{\n \"a\": [\n  1,\n  2\n ]\n}"
        );
        assert_eq!(float_repr(1.0), "1.0");
        assert_eq!(float_repr(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(float_repr(1e-5), "1e-05");
        assert_eq!(float_repr(1.5e20), "1.5e+20");
    }
}
