//! ToUnicode tables (pdfminer cmapdb.py: CMapParser into a FileUnicodeMap), and the
//! character-code tables of CID fonts that pdfminer knows without data files.
use super::ps::{Obj, Stack, Step, tokenize};
use std::collections::HashMap;

/// UTF-16BE to text, skipping what cannot be decoded (Python's decode("UTF-16BE", "ignore")).
pub fn utf16be_ignore(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    char::decode_utf16(units).filter_map(Result::ok).collect()
}

fn nunpack(s: &[u8]) -> u64 {
    s.iter().fold(0u64, |a, b| (a << 8) | *b as u64)
}

/// The value for `x` with its last (up to) 4 bytes counting up by i (struct.pack(">L")[-vlen:]).
fn bump(code: &[u8], i: u64) -> Vec<u8> {
    let split = code.len().saturating_sub(4);
    let (prefix, var) = code.split_at(split);
    let v = nunpack(var).wrapping_add(i) as u32;
    let packed = v.to_be_bytes();
    let mut out = prefix.to_vec();
    out.extend_from_slice(&packed[4 - var.len()..]);
    out
}

#[derive(Default, Clone)]
pub struct UnicodeMap {
    pub map: HashMap<u32, String>,
}

impl UnicodeMap {
    fn add(&mut self, cid: u32, code: &Obj) {
        let text = match code {
            Obj::Name(n) => match super::fonts::name2unicode(&String::from_utf8_lossy(n)) {
                Some(t) => t,
                None => return, // pdfminer raises KeyError here; the parser stops (handled by caller)
            },
            Obj::Str(b) => utf16be_ignore(b),
            Obj::Int(i) => match char::from_u32(*i as u32) {
                Some(c) => c.to_string(),
                None => return,
            },
            _ => return,
        };
        // A0 (no-break space) does not replace a space already there.
        if text == "\u{a0}" && self.map.get(&cid).map(String::as_str) == Some(" ") {
            return;
        }
        self.map.insert(cid, text);
    }

    /// Parse a ToUnicode stream as pdfminer's CMapParser does.
    pub fn parse(data: &[u8]) -> UnicodeMap {
        let mut m = UnicodeMap::default();
        let mut st = Stack::default();
        let mut in_cmap = false;
        for (_, tok) in tokenize(data) {
            let Step::Keyword(k) = st.feed(tok) else { continue };
            match k.as_slice() {
                b"begincmap" => {
                    in_cmap = true;
                    st.popall();
                    continue;
                }
                b"endcmap" => {
                    in_cmap = false;
                    continue;
                }
                _ => {}
            }
            if !in_cmap {
                continue;
            }
            match k.as_slice() {
                b"def" => {
                    st.pop(2);
                }
                b"usecmap" => {
                    st.pop(1); // a named CMap: pdfminer's data files are not needed for ToUnicode
                }
                b"begincodespacerange" | b"endcodespacerange" | b"begincidrange" | b"begincidchar" | b"beginbfrange"
                | b"beginbfchar" | b"beginnotdefrange" | b"endnotdefrange" => {
                    st.popall();
                }
                b"endcidrange" => {
                    let objs = st.popall();
                    for c in objs.chunks(3).filter(|c| c.len() == 3) {
                        let (Obj::Str(s), Obj::Str(e), Obj::Int(cid)) = (&c[0], &c[1], &c[2]) else { continue };
                        if s.len() != e.len() {
                            continue;
                        }
                        let sp = &s[..s.len().saturating_sub(4)];
                        let ep = &e[..e.len().saturating_sub(4)];
                        if sp != ep {
                            continue;
                        }
                        let (start, end) = (nunpack(&s[sp.len()..]), nunpack(&e[ep.len()..]));
                        for i in 0..=(end.saturating_sub(start)) {
                            if end < start {
                                break;
                            }
                            m.add((*cid as u64 + i) as u32, &Obj::Str(bump(s, i)));
                        }
                    }
                }
                b"endcidchar" => {
                    let objs = st.popall();
                    for c in objs.chunks(2).filter(|c| c.len() == 2) {
                        if let (Obj::Int(cid), Obj::Str(_)) = (&c[0], &c[1]) {
                            m.add(*cid as u32, &c[1]);
                        }
                    }
                }
                b"endbfrange" => {
                    let objs = st.popall();
                    for c in objs.chunks(3).filter(|c| c.len() == 3) {
                        let (Obj::Str(s), Obj::Str(e)) = (&c[0], &c[1]) else { continue };
                        if s.len() != e.len() {
                            continue;
                        }
                        let (start, end) = (nunpack(s), nunpack(e));
                        match &c[2] {
                            Obj::Array(list) => {
                                for (cid, v) in (start..=end).zip(list.iter()) {
                                    m.add(cid as u32, v);
                                }
                            }
                            Obj::Str(code) => {
                                if end >= start {
                                    for i in 0..=(end - start) {
                                        m.add((start + i) as u32, &Obj::Str(bump(code, i)));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                b"endbfchar" => {
                    let objs = st.popall();
                    for c in objs.chunks(2).filter(|c| c.len() == 2) {
                        if let (Obj::Str(cid), Obj::Str(_)) = (&c[0], &c[1]) {
                            m.add(nunpack(cid) as u32, &c[1]);
                        }
                    }
                }
                _ => st.cur.push(Obj::Kw(k)),
            }
        }
        m
    }
}

/// How a CID font's string bytes become character ids.
#[derive(Clone, Copy, PartialEq)]
pub enum CodeMap {
    TwoBytes,
    OneByte,
    /// A named CMap pdfminer would load from its data files (not carried here): no characters.
    Empty,
}

impl CodeMap {
    pub fn named(name: &str) -> (CodeMap, bool) {
        match name {
            "Identity-H" | "DLIdent-H" => (CodeMap::TwoBytes, false),
            "Identity-V" | "DLIdent-V" => (CodeMap::TwoBytes, true),
            "OneByteIdentityH" => (CodeMap::OneByte, false),
            "OneByteIdentityV" => (CodeMap::OneByte, true),
            _ => (CodeMap::Empty, false),
        }
    }
    pub fn decode(&self, b: &[u8]) -> Vec<u32> {
        match self {
            CodeMap::TwoBytes => b.chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]]) as u32).collect(),
            CodeMap::OneByte => b.iter().map(|x| *x as u32).collect(),
            CodeMap::Empty => Vec::new(),
        }
    }
}
