//! PostScript tokens and objects as pdfminer's psparser.py reads them (PSBaseParser and
//! PSStackParser). Used for page content, ToUnicode CMaps and Type 1 font headers.

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Int(i64),
    Real(f64),
    Bool(bool),
    Name(Vec<u8>),
    Str(Vec<u8>),
    Kw(Vec<u8>),
}

/// An object on the stack (PSStackType): numbers, names, strings, arrays, dictionaries,
/// procedures, keywords, and inline images (for page content).
#[derive(Clone, Debug, PartialEq)]
pub enum Obj {
    Int(i64),
    Real(f64),
    Bool(bool),
    Name(Vec<u8>),
    Str(Vec<u8>),
    Array(Vec<Obj>),
    Dict(Vec<(Vec<u8>, Obj)>),
    Proc(Vec<Obj>),
    Kw(Vec<u8>),
    Inline(Vec<(Vec<u8>, Obj)>, Vec<u8>),
}

impl Obj {
    /// pdfminer's safe_float: a number as float, anything else None.
    pub fn num(&self) -> Option<f64> {
        match self {
            Obj::Int(i) => Some(*i as f64),
            Obj::Real(r) => Some(*r),
            _ => None,
        }
    }
    pub fn dict_get(&self, key: &[u8]) -> Option<&Obj> {
        match self {
            Obj::Dict(d) | Obj::Inline(d, _) => d.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

fn is_space(c: u8) -> bool {
    // Python's bytes \s: space, \t, \n, \r, \v (0x0b), \f
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}
fn end_literal(c: u8) -> bool {
    matches!(c, b'#' | b'/' | b'%' | b'[' | b']' | b'(' | b')' | b'<' | b'>' | b'{' | b'}') || is_space(c)
}

fn py_int(t: &[u8]) -> Option<i64> {
    // int(b"...") accepts an optional sign and digits (also leading zeros); "-", "+" fail.
    let s = std::str::from_utf8(t).ok()?;
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<i64>().ok()
}

fn py_float(t: &[u8]) -> Option<f64> {
    // float(b"...") on sign, digits and one dot: "1.", ".5", "-.5" are fine; "." and "-." fail.
    let s = std::str::from_utf8(t).ok()?;
    let body = s.strip_prefix(['+', '-']).unwrap_or(s);
    if !body.bytes().any(|b| b.is_ascii_digit()) || body.bytes().filter(|b| *b == b'.').count() > 1 {
        return None;
    }
    s.parse::<f64>().ok()
}

/// One stream's tokens, with each token's position. At the end the last token is finished as
/// pdfminer finishes it (by parsing a newline).
pub fn tokenize(s: &[u8]) -> Vec<(usize, Tok)> {
    let mut out = Vec::new();
    let n = s.len();
    let mut i = 0;
    while i < n {
        let c = s[i];
        if is_space(c) {
            i += 1;
            continue;
        }
        let pos = i;
        match c {
            b'%' => {
                while i < n && s[i] != b'\r' && s[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' => {
                i += 1;
                let mut name = Vec::new();
                loop {
                    while i < n && !end_literal(s[i]) {
                        name.push(s[i]);
                        i += 1;
                    }
                    if i < n && s[i] == b'#' {
                        i += 1;
                        let mut hex = Vec::new();
                        while i < n && hex.len() < 2 && s[i].is_ascii_hexdigit() {
                            hex.push(s[i]);
                            i += 1;
                        }
                        if !hex.is_empty() {
                            name.push(u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap());
                        }
                        continue;
                    }
                    break;
                }
                out.push((pos, Tok::Name(name)));
            }
            b'-' | b'+' | b'0'..=b'9' | b'.' => {
                let mut t = vec![c];
                i += 1;
                let mut float = c == b'.';
                if !float {
                    while i < n && s[i].is_ascii_digit() {
                        t.push(s[i]);
                        i += 1;
                    }
                    if i < n && s[i] == b'.' {
                        t.push(b'.');
                        i += 1;
                        float = true;
                    }
                }
                if float {
                    while i < n && s[i].is_ascii_digit() {
                        t.push(s[i]);
                        i += 1;
                    }
                    if let Some(f) = py_float(&t) {
                        out.push((pos, Tok::Real(f)));
                    }
                } else if let Some(v) = py_int(&t) {
                    out.push((pos, Tok::Int(v)));
                }
            }
            c if c.is_ascii_alphabetic() => {
                let mut t = vec![c];
                i += 1;
                while i < n && !end_literal(s[i]) {
                    t.push(s[i]);
                    i += 1;
                }
                out.push((pos, match t.as_slice() {
                    b"true" => Tok::Bool(true),
                    b"false" => Tok::Bool(false),
                    _ => Tok::Kw(t),
                }));
            }
            b'(' => {
                i += 1;
                let mut depth = 1;
                let mut t = Vec::new();
                while i < n {
                    let c = s[i];
                    if c == b'\\' {
                        i += 1;
                        let mut oct = 0u32;
                        let mut k = 0;
                        while i < n && k < 3 && (b'0'..=b'7').contains(&s[i]) {
                            oct = oct * 8 + (s[i] - b'0') as u32;
                            i += 1;
                            k += 1;
                        }
                        if k > 0 {
                            t.push((oct & 0xff) as u8);
                            continue;
                        }
                        if i < n {
                            match s[i] {
                                b'b' => t.push(8),
                                b't' => t.push(9),
                                b'n' => t.push(10),
                                b'f' => t.push(12),
                                b'r' => t.push(13),
                                b'(' => t.push(40),
                                b')' => t.push(41),
                                b'\\' => t.push(92),
                                b'\r' if i + 1 < n && s[i + 1] == b'\n' => i += 1,
                                _ => {}
                            }
                            i += 1;
                        }
                        continue;
                    }
                    if c == b'(' {
                        depth += 1;
                    } else if c == b')' {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    t.push(c);
                    i += 1;
                }
                out.push((pos, Tok::Str(t)));
            }
            b'<' => {
                i += 1;
                if i < n && s[i] == b'<' {
                    i += 1;
                    out.push((pos, Tok::Kw(b"<<".to_vec())));
                    continue;
                }
                let mut digits = Vec::new();
                while i < n && (is_space(s[i]) || s[i].is_ascii_hexdigit()) {
                    if !is_space(s[i]) {
                        digits.push(s[i]);
                    }
                    i += 1;
                }
                // HEX_PAIR: pairs of hex digits, and a lone last digit read as its own value.
                let val = |d: u8| (d as char).to_digit(16).unwrap() as u8;
                let bytes = digits.chunks(2).map(|p| if p.len() == 2 { val(p[0]) * 16 + val(p[1]) } else { val(p[0]) }).collect();
                out.push((pos, Tok::Str(bytes)));
                // The character that ended it (normally '>') is read again by the main parser.
            }
            b'>' => {
                i += 1;
                if i < n && s[i] == b'>' {
                    i += 1;
                    out.push((pos, Tok::Kw(b">>".to_vec())));
                }
            }
            0 => i += 1,
            _ => {
                out.push((pos, Tok::Kw(vec![c])));
                i += 1;
            }
        }
    }
    out
}

/// PSStackParser: builds arrays, dictionaries and procedures from tokens; every keyword goes to
/// the caller with the stack as it is.
#[derive(Default)]
pub struct Stack {
    context: Vec<(char, Vec<Obj>)>,
    curtype: Option<char>,
    pub cur: Vec<Obj>,
}

pub enum Step {
    Keyword(Vec<u8>),
    Nothing,
}

fn literal_name(o: &Obj) -> Vec<u8> {
    match o {
        Obj::Name(n) => n.clone(),
        Obj::Str(s) => s.clone(),
        other => format!("{other:?}").into_bytes(),
    }
}

impl Stack {
    pub fn pop(&mut self, n: usize) -> Vec<Obj> {
        let at = self.cur.len().saturating_sub(n);
        self.cur.split_off(at)
    }
    pub fn popall(&mut self) -> Vec<Obj> {
        std::mem::take(&mut self.cur)
    }
    fn start(&mut self, t: char) {
        let saved = std::mem::take(&mut self.cur);
        self.context.push((self.curtype.unwrap_or(' '), saved));
        self.curtype = Some(t);
    }
    pub fn end(&mut self, t: char) -> Option<Vec<Obj>> {
        if self.curtype != Some(t) {
            return None; // pdfminer: PSTypeError, ignored when not strict
        }
        let objs = std::mem::take(&mut self.cur);
        let (ty, saved) = self.context.pop()?;
        self.curtype = if ty == ' ' { None } else { Some(ty) };
        self.cur = saved;
        Some(objs)
    }
    /// How many arrays, dictionaries or procedures are open.
    pub fn depth(&self) -> usize {
        self.context.len()
    }
    pub fn start_inline(&mut self) {
        self.start('i');
    }

    /// One token in; a keyword comes back out for the caller to act on.
    pub fn feed(&mut self, tok: Tok) -> Step {
        match tok {
            Tok::Int(v) => self.cur.push(Obj::Int(v)),
            Tok::Real(v) => self.cur.push(Obj::Real(v)),
            Tok::Bool(v) => self.cur.push(Obj::Bool(v)),
            Tok::Name(v) => self.cur.push(Obj::Name(v)),
            Tok::Str(v) => self.cur.push(Obj::Str(v)),
            Tok::Kw(k) => match k.as_slice() {
                b"[" => self.start('a'),
                b"]" => {
                    if let Some(o) = self.end('a') {
                        self.cur.push(Obj::Array(o));
                    }
                }
                b"<<" => self.start('d'),
                b">>" => {
                    if let Some(o) = self.end('d') {
                        // An odd count is a syntax error in pdfminer: the dictionary is dropped.
                        if o.len() % 2 == 0 {
                            let d = o.chunks(2).filter(|p| !matches!(p[1], Obj::Kw(ref k) if k == b"null"))
                                .map(|p| (literal_name(&p[0]), p[1].clone())).collect();
                            self.cur.push(Obj::Dict(d));
                        }
                    }
                }
                b"{" => self.start('p'),
                b"}" => {
                    if let Some(o) = self.end('p') {
                        self.cur.push(Obj::Proc(o));
                    }
                }
                _ => return Step::Keyword(k),
            },
        }
        Step::Nothing
    }
}

pub fn name_of(o: &Obj) -> Vec<u8> {
    literal_name(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens_as_pdfminer_reads_them() {
        let t = tokenize(b"/F1 9.96 Tf [(a)-333(b\\051)]TJ T* <48656c6c6f> <4> -.5 1. 007 /a#20b q 0 0 1 rg");
        assert_eq!(t[0].1, Tok::Name(b"F1".to_vec()));
        assert_eq!(t[1].1, Tok::Real(9.96));
        assert!(t.iter().any(|x| x.1 == Tok::Str(b"b)".to_vec())));
        assert!(t.iter().any(|x| x.1 == Tok::Kw(b"T*".to_vec())));
        assert!(t.iter().any(|x| x.1 == Tok::Str(b"Hello".to_vec())));
        assert!(t.iter().any(|x| x.1 == Tok::Str(vec![4])));
        assert!(t.iter().any(|x| x.1 == Tok::Real(-0.5)));
        assert!(t.iter().any(|x| x.1 == Tok::Real(1.0)));
        assert!(t.iter().any(|x| x.1 == Tok::Int(7)));
        assert!(t.iter().any(|x| x.1 == Tok::Name(b"a b".to_vec())));
    }
}
