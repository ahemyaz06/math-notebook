//! Teacher locks: what a student may not do on a graph of a student copy, and the seal that
//! keeps the student copy's file from being unlocked by editing it by hand.
//!
//! - The teacher picks the locks for each graph (Tools, Teacher, Graph for students). They are
//!   kept in the teacher's own file as `"student": {"locks": [...]}` and go into the student copy
//!   as the graph's `"locks"` list.
//! - Graph mode asks `lock_for` before every key, menu choice and typed answer: one place, so the
//!   menu, the shortcut, Ctrl+Enter and the drawing keys all meet the same check.
//! - In the student copy's file, a graph with locks is sealed (`seal`): its record is scrambled
//!   and signed. Taking the locks out by hand breaks the signature, and a graph whose signature
//!   is wrong opens with every lock on. The key is in the program, which is open source, so this
//!   stops editing by hand, not a programmer who rebuilds the seal.

use crate::graph_mode::GKey;
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    /// Draw on the graph (Ctrl+D), with everything drawing does: points, equations, sizes.
    Change,
    /// Jump to points of interest (period, comma) and list them.
    Points,
    /// The slope here (S) and the slope sound (D).
    Slope,
    /// Limits from the left and the right (L).
    Limits,
    /// Derivative curves, where it rises and falls, concavity, the bend (B).
    Derivatives,
    /// Its asymptotes, said or drawn as lines.
    Asymptotes,
    /// Tangent and normal lines (T, Shift+T).
    Tangent,
    /// Secant lines.
    Secant,
    /// Horizontal lines and the difference curve (minus).
    Lines,
    /// Wider and narrower (W, Shift+W).
    Zoom,
}

pub const ALL: [Lock; 10] =
    [Lock::Change, Lock::Points, Lock::Slope, Lock::Limits, Lock::Derivatives, Lock::Asymptotes, Lock::Tangent, Lock::Secant, Lock::Lines, Lock::Zoom];

impl Lock {
    /// Its name in the file.
    pub fn key(self) -> &'static str {
        match self {
            Lock::Change => "change",
            Lock::Points => "points",
            Lock::Slope => "slope",
            Lock::Limits => "limits",
            Lock::Derivatives => "derivatives",
            Lock::Asymptotes => "asymptotes",
            Lock::Tangent => "tangent",
            Lock::Secant => "secant",
            Lock::Lines => "lines",
            Lock::Zoom => "zoom",
        }
    }

    pub fn from_key(s: &str) -> Option<Lock> {
        ALL.into_iter().find(|l| l.key() == s)
    }

    /// The teacher's check box: whole words, so NVDA's "check box, not checked" needs nothing
    /// around it to make sense.
    pub fn label(self) -> &'static str {
        match self {
            Lock::Change => "Lock drawing on this graph and changing it",
            Lock::Points => "Lock jumping to points of interest (period and comma)",
            Lock::Slope => "Lock the slope (S) and the slope sound",
            Lock::Limits => "Lock limits from the left and the right (L)",
            Lock::Derivatives => "Lock derivatives: derivative curves, rising and falling, concavity and bend",
            Lock::Asymptotes => "Lock asymptotes",
            Lock::Tangent => "Lock tangent and normal lines (T)",
            Lock::Secant => "Lock secant lines",
            Lock::Lines => "Lock horizontal lines and the difference curve",
            Lock::Zoom => "Lock making the graph wider or narrower (W)",
        }
    }

    /// What the student hears when they try it.
    pub fn refusal(self) -> &'static str {
        match self {
            Lock::Change => "Your teacher locked drawing on this graph.",
            Lock::Points => "Your teacher locked jumping to points of interest on this graph.",
            Lock::Slope => "Your teacher locked the slope on this graph.",
            Lock::Limits => "Your teacher locked limits on this graph.",
            Lock::Derivatives => "Your teacher locked derivatives on this graph.",
            Lock::Asymptotes => "Your teacher locked asymptotes on this graph.",
            Lock::Tangent => "Your teacher locked tangent lines on this graph.",
            Lock::Secant => "Your teacher locked secant lines on this graph.",
            Lock::Lines => "Your teacher locked adding lines on this graph.",
            Lock::Zoom => "Your teacher locked making this graph wider or narrower.",
        }
    }

    /// A short name, for the teacher's "For students: ..." sentence.
    pub fn short(self) -> &'static str {
        match self {
            Lock::Change => "drawing",
            Lock::Points => "points of interest",
            Lock::Slope => "slope",
            Lock::Limits => "limits",
            Lock::Derivatives => "derivatives",
            Lock::Asymptotes => "asymptotes",
            Lock::Tangent => "tangent lines",
            Lock::Secant => "secant lines",
            Lock::Lines => "horizontal lines",
            Lock::Zoom => "wider and narrower",
        }
    }

    fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// A set of locks, one bit each: asking "is this locked?" is one AND of two numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Locks(u16);

impl Locks {
    pub fn all() -> Locks {
        ALL.into_iter().fold(Locks(0), |s, l| s.with(l))
    }
    pub fn has(self, l: Lock) -> bool {
        self.0 & l.bit() != 0
    }
    pub fn with(self, l: Lock) -> Locks {
        Locks(self.0 | l.bit())
    }
    pub fn without(self, l: Lock) -> Locks {
        Locks(self.0 & !l.bit())
    }
    pub fn union(self, o: Locks) -> Locks {
        Locks(self.0 | o.0)
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub fn list(self) -> Vec<Lock> {
        ALL.into_iter().filter(|l| self.has(*l)).collect()
    }
    /// From the file's list of names (a name this version does not know is left out).
    pub fn from_value(v: Option<&Value>) -> Locks {
        v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).filter_map(Lock::from_key).fold(Locks(0), |s, l| s.with(l))).unwrap_or_default()
    }
    pub fn to_value(self) -> Value {
        json!(self.list().into_iter().map(Lock::key).collect::<Vec<_>>())
    }
}

/// The lock a graph-mode key needs, if any. `drawing`: drawing is on (Ctrl+D), where many keys
/// mean something else (T plays with an equation's numbers, W asks for the size).
pub fn lock_for(k: GKey, drawing: bool) -> Option<Lock> {
    if drawing {
        return match k {
            GKey::Derive(_) | GKey::Quote => Some(Lock::Derivatives),
            GKey::S | GKey::D => Some(Lock::Slope),
            GKey::L => Some(Lock::Limits),
            // turning drawing off is always allowed; the rest is drawing itself
            _ => None,
        };
    }
    Some(match k {
        GKey::Draw => Lock::Change,
        GKey::Period | GKey::Comma | GKey::ListPoints => Lock::Points,
        GKey::S | GKey::D => Lock::Slope,
        GKey::L => Lock::Limits,
        GKey::Derive(_) | GKey::Rising | GKey::Concavity | GKey::B => Lock::Derivatives,
        GKey::Asymptotes | GKey::AddAsymptotes => Lock::Asymptotes,
        GKey::Tangent | GKey::Normal => Lock::Tangent,
        GKey::Secant => Lock::Secant,
        GKey::HorizontalLine | GKey::Minus => Lock::Lines,
        GKey::W | GKey::ShiftW => Lock::Zoom,
        _ => return None,
    })
}

/// Said when teacher mode is asked for in a locked student copy.
pub const NO_TEACHER_MODE: &str = "This is a student copy with locks from your teacher, so teacher mode cannot be turned on in it.";

/// Said when a locked student copy was changed outside the program.
pub const TAMPERED: &str = "This student copy was changed outside Math Notebook, so every tool your teacher can lock is locked on the changed graphs.";

/// Added to a locked item's words in the graph menu.
pub const LOCKED_SUFFIX: &str = ", locked by your teacher";

// ---------- the seal ----------

/// The key of the seal. It is in the program (and the program is open source), so it keeps out
/// editing by hand, not someone who reads this code and rebuilds the seal.
const SEAL_KEY: &[u8] = b"Math Notebook student copy seal 1: what the teacher locked stays locked.";

fn sha(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

/// HMAC-SHA-256 (RFC 2104): a signature only someone with the key can make.
fn hmac(msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    k[..32].copy_from_slice(&sha(&[SEAL_KEY]));
    let ipad: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    let opad: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    let inner = sha(&[&ipad, msg]);
    sha(&[&opad, &inner])
}

/// Scrambles (and, done again, unscrambles) the bytes: each is XORed with a stream made from the
/// key and the graph's id, 32 bytes per SHA-256.
fn scramble(id: &str, data: &mut [u8]) {
    for (n, chunk) in data.chunks_mut(32).enumerate() {
        let pad = sha(&[SEAL_KEY, id.as_bytes(), &(n as u64).to_le_bytes()]);
        for (b, p) in chunk.iter_mut().zip(pad) {
            *b ^= p;
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// What the file keeps for `v` under the name `id`: {"sealed": scrambled record, "seal": signature}.
pub fn seal(id: &str, v: &Value) -> Value {
    let text = serde_json::to_string(v).unwrap();
    let sig = hmac(&[id.as_bytes(), b"\n", text.as_bytes()].concat());
    let mut bytes = text.into_bytes();
    scramble(id, &mut bytes);
    json!({"sealed": base64::engine::general_purpose::STANDARD.encode(bytes), "seal": hex(&sig)})
}

pub enum Opened {
    /// Not sealed: as it is.
    Plain,
    /// Sealed, and the signature is right.
    Good(Value),
    /// Sealed, but changed outside the program: it can be read, so it opens with every lock on.
    Changed(Value),
    /// Sealed and cannot be read back at all.
    Broken,
}

pub fn unseal(id: &str, v: &Value) -> Opened {
    let Some(b64) = v.get("sealed").and_then(Value::as_str) else { return Opened::Plain };
    let Ok(mut bytes) = base64::engine::general_purpose::STANDARD.decode(b64) else { return Opened::Broken };
    scramble(id, &mut bytes);
    let Ok(text) = String::from_utf8(bytes) else { return Opened::Broken };
    let Ok(record) = serde_json::from_str::<Value>(&text) else { return Opened::Broken };
    let sig = hex(&hmac(&[id.as_bytes(), b"\n", text.as_bytes()].concat()));
    if v.get("seal").and_then(Value::as_str) == Some(sig.as_str()) { Opened::Good(record) } else { Opened::Changed(record) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_record_opens_only_unchanged() {
        let rec = json!({"summary": "y = x^2", "locks": ["tangent"]});
        let s = seal("g1", &rec);
        let text = s.to_string();
        assert!(!text.contains("tangent") && !text.contains("locks"), "the locks cannot be read or edited in the file: {text}");
        assert!(matches!(unseal("g1", &s), Opened::Good(r) if r == rec));
        // the signature edited: readable, but changed
        let mut bad = s.clone();
        bad["seal"] = json!("00");
        assert!(matches!(unseal("g1", &bad), Opened::Changed(r) if r == rec));
        // moved to another graph's name: changed too
        assert!(matches!(unseal("g2", &s), Opened::Changed(_) | Opened::Broken));
        // the scrambled text edited
        let mut b = s.clone();
        b["sealed"] = json!("AAAA");
        assert!(matches!(unseal("g1", &b), Opened::Broken | Opened::Changed(_)));
        assert!(matches!(unseal("g1", &rec), Opened::Plain));
    }

    #[test]
    fn lock_names_go_to_the_file_and_back() {
        let l = Locks::default().with(Lock::Tangent).with(Lock::Limits);
        assert_eq!(l.to_value(), json!(["limits", "tangent"]));
        assert_eq!(Locks::from_value(Some(&json!(["tangent", "limits", "unknown"]))), l);
        assert!(Locks::all().list().len() == ALL.len());
    }
}

#[cfg(test)]
mod graph_mode_tests {
    use super::*;
    use crate::graph::{self, GraphRecord};
    use crate::graph_mode::{GraphMode, Out};

    fn said(o: &[Out]) -> String {
        o.iter().filter_map(|x| if let Out::Say(s) = x { Some(s.clone()) } else { None }).collect::<Vec<_>>().join(" | ")
    }

    #[test]
    fn each_lock_refuses_every_key_it_names_and_nothing_else() {
        let rec: GraphRecord = graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap();
        let mut engine = crate::sound::Engine::new();
        let keys = [
            (GKey::Draw, Lock::Change),
            (GKey::Period, Lock::Points),
            (GKey::Comma, Lock::Points),
            (GKey::ListPoints, Lock::Points),
            (GKey::S, Lock::Slope),
            (GKey::D, Lock::Slope),
            (GKey::L, Lock::Limits),
            (GKey::Derive(1), Lock::Derivatives),
            (GKey::Rising, Lock::Derivatives),
            (GKey::Concavity, Lock::Derivatives),
            (GKey::B, Lock::Derivatives),
            (GKey::Asymptotes, Lock::Asymptotes),
            (GKey::AddAsymptotes, Lock::Asymptotes),
            (GKey::Tangent, Lock::Tangent),
            (GKey::Normal, Lock::Tangent),
            (GKey::Secant, Lock::Secant),
            (GKey::HorizontalLine, Lock::Lines),
            (GKey::Minus, Lock::Lines),
            (GKey::W, Lock::Zoom),
            (GKey::ShiftW, Lock::Zoom),
        ];
        for lock in ALL {
            let (mut g, _) = GraphMode::open("g1", &rec, 0.5, &mut engine).unwrap();
            g.locks = Locks::default().with(lock);
            for (k, needs) in keys {
                let out = g.key(k, &mut engine);
                if needs == lock {
                    assert_eq!(said(&out), lock.refusal(), "{k:?} under {lock:?}");
                } else {
                    assert_ne!(said(&out), lock.refusal(), "{k:?} is not {lock:?}'s");
                }
                if g.editing() {
                    g.key(GKey::Draw, &mut engine); // (drawing off again, for the next key)
                }
            }
            // what is never locked: reading the point, describing, playing, leaving
            for k in [GKey::V, GKey::I, GKey::J, GKey::K, GKey::Help] {
                assert!(g.locked(k).is_none(), "{k:?}");
            }
        }
    }

    #[test]
    fn a_typed_answer_is_checked_again() {
        // the box for the secant's other x was opened, then the graph is locked: the answer is refused
        let rec: GraphRecord = graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap();
        let mut engine = crate::sound::Engine::new();
        let (mut g, _) = GraphMode::open("g1", &rec, 0.5, &mut engine).unwrap();
        g.key(GKey::Secant, &mut engine);
        g.locks = Locks::default().with(Lock::Secant);
        assert_eq!(g.answer("1", &mut engine).err().as_deref(), Some(Lock::Secant.refusal()));
        let n = g.functions.len();
        g.locks = Locks::default();
        assert!(g.answer("1", &mut engine).is_ok());
        assert_eq!(g.functions.len(), n + 1, "unlocked, the secant line is added");
    }

    #[test]
    fn locks_come_from_the_graph_record() {
        let mut v = serde_json::to_value(graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap()).unwrap();
        v["locks"] = json!(["tangent"]);
        let rec: GraphRecord = serde_json::from_value(v).unwrap();
        let mut engine = crate::sound::Engine::new();
        let (mut g, _) = GraphMode::open("g1", &rec, 0.5, &mut engine).unwrap();
        assert_eq!(said(&g.key(GKey::Tangent, &mut engine)), "Your teacher locked tangent lines on this graph.");
    }
}
