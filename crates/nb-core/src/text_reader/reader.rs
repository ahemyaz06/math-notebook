//! A page of a LaTeX-made PDF read into Markdown + LaTeX by rules, from its characters' fonts,
//! sizes and places.
//!
//! The rules were first written in Python (pdf_text_reader.py). This keeps the Python's order of
//! work step by step, because the rules depend on it: an
//! atom's scripts are set and reset as formulas are built, `min` and `max` take the first of
//! equal candidates, sorting is stable, and `round` rounds ties to even. Atoms are shared and
//! changed in place, as Python objects are (`At`, a reference-counted cell).
//! Tested against the Python on every course page: compare/test_reader.py.
#![allow(clippy::too_many_arguments)]

use super::tables::*;
use crate::plumb::{Char, Page, Shape};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

const SCRIPT: f64 = 0.82;
const UNNAMED_GLYPH: &str = "unnamed glyph";

// ---------- Python's ways ----------

fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}
fn py_strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}
fn py_rstrip(s: &str) -> &str {
    s.trim_end_matches(py_isspace)
}
fn is_alpha_char(c: char) -> bool {
    c.is_alphabetic() && !c.is_numeric() && !('\u{300}'..='\u{36f}').contains(&c)
}
fn py_isalpha(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_alpha_char)
}
fn is_digit_char(c: char) -> bool {
    c.is_ascii_digit() || "⁰¹²³⁴⁵⁶⁷⁸⁹₀₁₂₃₄₅₆₇₈₉".contains(c)
}
fn py_isdigit(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_digit_char)
}
fn py_isalnum(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphabetic() || c.is_numeric())
}
/// Python's round(x, 1): the nearest, ties to even on the exact value.
fn round1(x: f64) -> f64 {
    format!("{x:.1}").parse().unwrap_or(x)
}
fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        panic!("no median for empty data");
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}
/// Python's min(items, key=...): the first of the smallest.
fn first_min<T: Clone>(items: &[T], key: impl Fn(&T) -> f64) -> Option<T> {
    let mut best: Option<(f64, &T)> = None;
    for it in items {
        let k = key(it);
        if best.as_ref().is_none_or(|(b, _)| k < *b) {
            best = Some((k, it));
        }
    }
    best.map(|(_, t)| t.clone())
}
fn first_min_index<T>(items: &[T], key: impl Fn(&T) -> f64) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for (i, it) in items.iter().enumerate() {
        let k = key(it);
        if best.is_none_or(|(b, _)| k < b) {
            best = Some((k, i));
        }
    }
    best.map(|(_, i)| i)
}
fn first_max<T: Clone>(items: &[T], key: impl Fn(&T) -> f64) -> Option<T> {
    let mut best: Option<(f64, &T)> = None;
    for it in items {
        let k = key(it);
        if best.as_ref().is_none_or(|(b, _)| k > *b) {
            best = Some((k, it));
        }
    }
    best.map(|(_, t)| t.clone())
}
fn fmin(it: impl IntoIterator<Item = f64>) -> f64 {
    let mut it = it.into_iter();
    let first = it.next().expect("min() arg is an empty sequence");
    it.fold(first, |a, b| if b < a { b } else { a })
}
fn fmax(it: impl IntoIterator<Item = f64>) -> f64 {
    let mut it = it.into_iter();
    let first = it.next().expect("max() arg is an empty sequence");
    it.fold(first, |a, b| if b > a { b } else { a })
}
fn sort_by_f(v: &mut [At], key: impl Fn(&At) -> f64) {
    v.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(std::cmp::Ordering::Equal));
}
fn sorted_by_f(v: &[At], key: impl Fn(&At) -> f64) -> Vec<At> {
    let mut v = v.to_vec();
    sort_by_f(&mut v, key);
    v
}
fn clen(s: &str) -> usize {
    s.chars().count()
}

fn lookup<'a>(table: &'a [(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}
fn lookup_code(table: &[(u32, &'static str)], key: i64) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k as i64 == key).map(|(_, v)| *v)
}
fn is_function(name: &str) -> bool {
    FUNCTIONS.contains(&name)
}
fn math_font(font: &str) -> bool {
    let f = font.to_lowercase();
    ["cmmi", "cmsy", "cmex", "cmbsy", "msam", "msbm", "eufm", "eusm", "rsfs", "lmmath", "math", "symbol"].iter().any(|p| f.contains(p))
}
fn bold_font(font: &str) -> bool {
    let f = font.to_lowercase();
    if f.contains("cmbx") || f.contains("bold") {
        return true;
    }
    let b = f.as_bytes();
    (0..b.len().saturating_sub(3)).any(|i| &b[i..i + 3] == b"cmb" && b[i + 3].is_ascii_digit())
}

// ---------- atoms ----------

#[derive(Clone, Debug)]
pub struct AtomData {
    pub tex: String,
    pub text: String,
    pub x0: f64,
    pub x1: f64,
    pub top: f64,
    pub bottom: f64,
    pub base: f64,
    pub size: f64,
    /// 'm' maths, 'L' a text letter, 'n' neutral (digits, punctuation, = + ( )).
    pub cls: char,
    pub ch: String,
    pub bold: bool,
    /// Big delimiters and built pieces: placed by their box, not their baseline.
    pub floating: bool,
    pub sub: Vec<At>,
    pub sup: Vec<At>,
}

impl AtomData {
    fn new(tex: String, text: String, x0: f64, x1: f64, top: f64, bottom: f64, base: f64, size: f64, cls: char) -> AtomData {
        AtomData { tex, text, x0, x1, top, bottom, base, size, cls, ch: String::new(), bold: false, floating: false, sub: vec![], sup: vec![] }
    }
}

/// One atom, shared and changed in place like a Python object.
#[derive(Clone)]
pub struct At(Rc<RefCell<AtomData>>);

impl std::fmt::Debug for At {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let d = self.0.borrow();
        write!(f, "At({:?} {:.2},{:.2})", d.tex, d.x0, d.base)
    }
}

impl At {
    fn new(d: AtomData) -> At {
        At(Rc::new(RefCell::new(d)))
    }
    fn is(&self, o: &At) -> bool {
        Rc::ptr_eq(&self.0, &o.0)
    }
    fn id(&self) -> usize {
        Rc::as_ptr(&self.0) as *const () as usize
    }
    fn x0(&self) -> f64 { self.0.borrow().x0 }
    fn x1(&self) -> f64 { self.0.borrow().x1 }
    fn top(&self) -> f64 { self.0.borrow().top }
    fn bottom(&self) -> f64 { self.0.borrow().bottom }
    fn base(&self) -> f64 { self.0.borrow().base }
    fn size(&self) -> f64 { self.0.borrow().size }
    fn cls(&self) -> char { self.0.borrow().cls }
    fn floating(&self) -> bool { self.0.borrow().floating }
    fn bold(&self) -> bool { self.0.borrow().bold }
    fn tex(&self) -> String { self.0.borrow().tex.clone() }
    fn text(&self) -> String { self.0.borrow().text.clone() }
    fn ch(&self) -> String { self.0.borrow().ch.clone() }
    fn has_ch(&self) -> bool { !self.0.borrow().ch.is_empty() }
    fn ch_is(&self, s: &str) -> bool { self.0.borrow().ch == s }
    /// Python's `a.ch in s` (a substring test: the empty ch is in every string).
    fn ch_in(&self, s: &str) -> bool { s.contains(self.0.borrow().ch.as_str()) }
    fn sub(&self) -> Vec<At> { self.0.borrow().sub.clone() }
    fn sup(&self) -> Vec<At> { self.0.borrow().sup.clone() }
    fn has_sub(&self) -> bool { !self.0.borrow().sub.is_empty() }
    fn has_sup(&self) -> bool { !self.0.borrow().sup.is_empty() }
    fn scripted(&self) -> bool { self.has_sub() || self.has_sup() }
    fn cx(&self) -> f64 { let d = self.0.borrow(); (d.x0 + d.x1) / 2.0 }
    fn cy(&self) -> f64 { let d = self.0.borrow(); (d.top + d.bottom) / 2.0 }
    fn right(&self) -> f64 {
        let d = self.0.borrow();
        let mut r = d.x1;
        for a in d.sub.iter().chain(d.sup.iter()) {
            let x = a.x1();
            if x > r {
                r = x;
            }
        }
        r
    }
    fn set(&self, f: impl FnOnce(&mut AtomData)) {
        f(&mut self.0.borrow_mut());
    }
}

fn has(list: &[At], a: &At) -> bool {
    list.iter().any(|b| b.is(a))
}
fn without(list: &[At], gone: &[At]) -> Vec<At> {
    let ids: HashSet<usize> = gone.iter().map(At::id).collect();
    list.iter().filter(|a| !ids.contains(&a.id())).cloned().collect()
}
fn texts(atoms: &[At]) -> String {
    atoms.iter().map(At::text).collect()
}

pub fn join_tex(parts: &[String]) -> String {
    let mut out = String::new();
    for p in parts {
        if p.is_empty() {
            continue;
        }
        if !out.is_empty() && ends_with_command(&out) && p.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
            out.push(' ');
        }
        out.push_str(p);
    }
    out
}
/// `re.search(r'\\[A-Za-z]+$', s)`
fn ends_with_command(s: &str) -> bool {
    let letters = s.chars().rev().take_while(|c| c.is_ascii_alphabetic()).count();
    letters > 0 && s.chars().rev().nth(letters) == Some('\\')
}

// ---------- characters ----------

fn cmex_depth(code: Option<i64>, ch: &str, width: f64) -> f64 {
    let Some(code) = code else {
        for (pieces, depth) in [("⎛⎞⎡⎤⎣⎦⎝⎠", 1.8), ("⎜⎟⎢⎥", 0.6), ("⎧⎩⎫⎭⎨⎬", 0.9), ("⎪", 0.3)] {
            if pieces.contains(ch) {
                return depth;
            }
        }
        if let Some((_, sizes)) = CMEX_WIDTHS.iter().find(|(k, _)| *k == ch) {
            if width != 0.0 {
                return first_min(sizes, |s| (s.0 - width).abs()).unwrap().1;
            }
        }
        return 1.2;
    };
    if [12, 13, 62, 63, 117, 118].contains(&code) || code >= 119 {
        return 0.6;
    }
    if code == 72 || code == 82 {
        return 1.11;
    }
    if code == 73 || code == 90 {
        return 2.22;
    }
    if (72..=97).contains(&code) {
        let text = (code < 80 && code % 2 == 0) || (80..=87).contains(&code) || code == 96;
        return if text { 1.0 } else { 1.4 };
    }
    if (98..=103).contains(&code) {
        return 0.3;
    }
    for (last, depth) in [(15, 1.2), (17, 1.8), (31, 2.4), (47, 3.0), (55, 1.8), (61, 0.9), (67, 1.8), (71, 1.2), (111, 1.8), (112, 1.2), (113, 1.8), (114, 2.4), (115, 3.0)] {
        if code <= last {
            return depth;
        }
    }
    1.8
}

fn glyph(c: &Char, text: &str, notes: &mut Vec<String>) -> At {
    let font = c.fontname.rsplit('+').next().unwrap_or("");
    let upper = font.to_uppercase();
    // Some fonts name a tall brace "{" followed by a variation selector (U+FE00..FE0F) that says
    // which size it is. The mark is invisible and means nothing to the reader: left out, the
    // brace is read as any tall brace is.
    let mut t: String = text.chars().filter(|ch| !('\u{fe00}'..='\u{fe0f}').contains(ch)).collect();
    if t.is_empty() {
        t = text.to_string();
    }
    let mut code = None;
    if t.starts_with("(cid:") {
        let inner: String = t.chars().skip(5).take(clen(&t).saturating_sub(6)).collect();
        let n: i64 = inner.trim().parse().unwrap_or(-1);
        code = Some(n);
        let found = if upper.contains("CMEX") {
            lookup_code(CMEX_CODES, n)
        } else if upper.contains("SY") {
            lookup_code(CMSY_CODES, n)
        } else if math_font(font) {
            None
        } else {
            lookup_code(T1_LIGATURES, n)
        };
        match found {
            Some(v) => t = v.to_string(),
            None => {
                notes.push(format!("an unknown symbol (code {n} in font {font})"));
                if font == "unknown" {
                    let a = glyph(c, "?", &mut vec![]);
                    a.set(|d| d.ch = UNNAMED_GLYPH.into());
                    return a;
                }
                t = "?".into();
            }
        }
    } else if upper.contains("CMEX") && clen(&t) == 1 && t.is_ascii() && lookup_code(CMEX_CODES, t.as_bytes()[0] as i64).is_some() && (
        !r"()[]{}|/\<>".contains(t.as_str()) || "<>".contains(t.as_str())
            || ("()".contains(t.as_str()) && ((c.x1 - c.x0) / c.size - 0.805).abs() < 0.007))
    {
        let n = t.as_bytes()[0] as i64;
        code = Some(n);
        t = lookup_code(CMEX_CODES, n).unwrap().to_string();
    }
    if let Some(p) = lookup(PRIVATE, &t) {
        t = p.to_string();
    }
    let is_math = math_font(font);
    let big = upper.contains("CMEX") || BRACE_PIECES.contains(&t.as_str()) || lookup(PIECES, &t).is_some();
    let cls = if t == "•" && !is_math {
        'n'
    } else if t == "-" && !is_math {
        'L'
    } else if lookup(GREEK, &t).is_some() || (lookup(SYMBOLS, &t).is_some() && !t.is_ascii()) || is_math {
        'm'
    } else if py_isalpha(&t) || lookup(LIGATURES, &t).is_some() {
        'L'
    } else {
        'n'
    };
    let mut tex = lookup(SYMBOLS, &t).or_else(|| lookup(PIECES, &t)).unwrap_or(&t).to_string();
    if is_math && upper.contains("MSBM") && py_isalpha(&t) {
        tex = format!("\\mathbb{{{t}}}");
    } else if cls == 'm' && bold_font(font) && py_isalnum(&t) {
        tex = format!("\\mathbf{{{t}}}");
    }
    let base = c.top + (c.y1 - c.matrix[5]);
    let (mut top, mut bottom) = (c.top, c.bottom);
    if upper.contains("CMEX") {
        top = base;
        bottom = base + cmex_depth(code, &t, (c.x1 - c.x0) / c.size) * c.size;
    }
    let text = lookup(LIGATURES, &t).unwrap_or(&t).to_string();
    let mut d = AtomData::new(tex, text, c.x0, c.x1, top, bottom, base, c.size, cls);
    d.ch = t;
    d.bold = bold_font(font);
    d.floating = big;
    At::new(d)
}

fn drawn_bullets(rows: &[Vec<At>], body: f64, notes_raw: &mut Vec<(f64, String)>) {
    for row in rows {
        let Some(first) = first_min(row, At::x0) else { continue };
        let rest: Vec<At> = row.iter().filter(|a| !a.is(&first)).cloned().collect();
        let w = first.x1() - first.x0();
        if !first.ch_is(UNNAMED_GLYPH) || rest.is_empty() || !(0.25 * body <= w && w <= 0.75 * body) {
            continue;
        }
        let nxt = first_min(&rest, At::x0).unwrap();
        if nxt.x0() - first.x1() < 0.2 * body || rest.iter().any(|o| o.ch_is(UNNAMED_GLYPH)) {
            continue;
        }
        first.set(|d| {
            d.tex = "•".into();
            d.text = "•".into();
            d.ch = "•".into();
            d.cls = 'n';
        });
        let b0 = first.base();
        notes_raw.retain(|(b, n)| !((b - b0).abs() < 0.01 && n.starts_with("an unknown symbol")));
    }
}

fn inside(b: &[f64; 4], x: f64, y: f64) -> bool {
    b[0] <= x && x <= b[2] && b[1] <= y && y <= b[3]
}

// ---------- rows ----------

fn base_size(atoms: &[At]) -> f64 {
    let sizes: Vec<f64> = atoms.iter().filter(|a| !a.floating() || !a.has_ch() || a.ch_in("∑∏∫")).map(At::size).collect();
    if !sizes.is_empty() {
        fmax(sizes)
    } else if atoms.is_empty() {
        10.0
    } else {
        fmax(atoms.iter().map(At::size))
    }
}

fn mode_size(atoms: &[At]) -> f64 {
    let mut sizes: Vec<(f64, usize)> = vec![];
    for a in atoms.iter().filter(|a| !a.floating()) {
        let s = round1(a.size());
        match sizes.iter_mut().find(|(k, _)| *k == s) {
            Some(e) => e.1 += 1,
            None => sizes.push((s, 1)),
        }
    }
    if sizes.is_empty() {
        return if atoms.is_empty() { 10.0 } else { fmax(atoms.iter().map(At::size)) };
    }
    let (mut mode, mut count) = sizes[0];
    for &(s, n) in &sizes {
        if n > count {
            mode = s;
            count = n;
        }
    }
    if mode < 9.0 {
        let normal: Vec<(usize, f64)> = sizes.iter().filter(|(s, n)| (9.0..=13.0).contains(s) && *n as f64 >= 0.5 * count as f64).map(|&(s, n)| (n, s)).collect();
        if !normal.is_empty() {
            let mut best = normal[0];
            for &x in &normal[1..] {
                if x.0 > best.0 || (x.0 == best.0 && x.1 > best.1) {
                    best = x;
                }
            }
            return best.1;
        }
    }
    mode
}

struct Row {
    base: f64,
    atoms: Vec<At>,
    own: bool,
}

/// Groups atoms into rows that share a baseline. `body` 0 means "measure it".
pub fn cluster(atoms: &[At], body: f64) -> Vec<Vec<At>> {
    if atoms.is_empty() {
        return vec![];
    }
    let body = if body != 0.0 { body } else { base_size(atoms) };
    let large: Vec<At> = atoms.iter().filter(|b| !b.floating() && b.size() > body * 1.1).cloned().collect();
    let mut raised: HashSet<usize> = HashSet::new();
    for a in atoms {
        if a.size() >= SCRIPT * body && !a.floating() && a.cls() != 'L' && large.iter().any(|b| {
            let (bs, bb) = (b.size(), b.base());
            let dx = a.x0() - b.x1();
            a.size() < SCRIPT * bs && -1.0 <= dx && dx <= 0.45 * bs && 0.15 * bs < (a.base() - bb).abs()
                && bb - 0.75 * bs <= a.base() && a.base() <= bb + 0.35 * bs
        }) {
            raised.insert(a.id());
        }
    }
    let mut grow: Vec<At> = atoms.iter().filter(|a| raised.contains(&a.id())).cloned().collect();
    while let Some(s) = grow.pop() {
        for a in atoms {
            let dx = a.x0() - s.x1();
            if !raised.contains(&a.id()) && a.cls() != 'L' && !a.floating() && (a.size() - s.size()).abs() < 0.1
                && (a.base() - s.base()).abs() < 0.1 * s.size() && -1.0 <= dx && dx <= 0.3 * s.size()
            {
                raised.insert(a.id());
                grow.push(a.clone());
            }
        }
    }
    let tall = |a: &At| a.floating() && !a.has_ch() && a.bottom() - a.top() > 1.8 * body;
    let script = |a: &At| (a.size() < SCRIPT * body && !tall(a)) || (a.has_ch() && a.ch_in("′″‴")) || raised.contains(&a.id());
    let anchors = sorted_by_f(&atoms.iter().filter(|a| !a.floating() && !script(a)).cloned().collect::<Vec<_>>(), At::base);
    let mut rows: Vec<Row> = vec![];
    for a in anchors {
        if let Some(last) = rows.last_mut() {
            if (a.base() - last.base).abs() <= 0.3 * body {
                last.atoms.push(a);
                continue;
            }
        }
        rows.push(Row { base: a.base(), atoms: vec![a], own: false });
    }
    let mut floats: Vec<At> = atoms.iter().filter(|a| a.floating() && !script(a)).cloned().collect();
    let mut left_over: Vec<At> = vec![];
    let beside = |r: &Row, f: &At| r.atoms.iter().any(|a| a.x0() - 2.0 * body <= f.x1() && f.x0() <= a.x1() + 2.0 * body);
    floats.sort_by_key(|f| f.has_ch());
    for f in floats {
        if f.has_ch() {
            let near: Vec<usize> = (0..rows.len()).filter(|&i| f.top() - 0.2 * body <= rows[i].base && rows[i].base <= f.bottom() + 0.2 * body).collect();
            let close: Vec<usize> = near.iter().copied().filter(|&i| beside(&rows[i], &f)).collect();
            let near = if close.is_empty() { near } else { close };
            if !near.is_empty() {
                let cy = f.cy();
                let k = first_min_index(&near, |&i| (rows[i].base - 0.25 * body - cy).abs()).unwrap();
                rows[near[k]].atoms.push(f);
                continue;
            }
        }
        let mut near: Vec<usize> = (0..rows.len()).filter(|&i| f.top() - 0.15 * body <= rows[i].base && rows[i].base <= f.bottom() + 0.15 * body).collect();
        if near.is_empty() {
            near = (0..rows.len()).filter(|&i| (rows[i].base - f.cy()).abs() <= 1.2 * body).collect();
        }
        if !f.has_ch() {
            let close: Vec<usize> = near.iter().copied().filter(|&i| beside(&rows[i], &f)).collect();
            near = if !close.is_empty() { close } else { near.iter().copied().filter(|&i| (rows[i].base - f.base()).abs() <= 0.35 * body).collect() };
        }
        if !near.is_empty() {
            let fb = f.base();
            let k = first_min_index(&near, |&i| (rows[i].base - fb).abs()).unwrap();
            rows[near[k]].atoms.push(f);
        } else if !f.has_ch() {
            match rows.iter_mut().find(|r| r.own && (f.base() - r.base).abs() <= 0.4 * f.size()) {
                Some(own) => own.atoms.push(f),
                None => rows.push(Row { base: f.base(), atoms: vec![f], own: true }),
            }
        } else {
            left_over.push(f);
        }
    }
    let smalls = sorted_by_f(&atoms.iter().filter(|a| script(a)).cloned().collect::<Vec<_>>(), At::x0);
    for s in smalls {
        let (sb, scx) = (s.base(), s.cx());
        let limits: Vec<usize> = (0..rows.len()).filter(|&i| {
            let d = sb - rows[i].base;
            -2.0 * body <= d && d <= 2.0 * body && rows[i].atoms.iter().any(|a| {
                a.floating() && a.has_ch() && a.ch_in("∑∏∫") && a.x0() - 0.3 * body <= scx
                    && scx <= a.x1() + (if a.ch_is("∫") { 0.5 } else { 0.3 }) * body
            })
        }).collect();
        if !limits.is_empty() {
            let k = first_min_index(&limits, |&i| (sb - rows[i].base).abs()).unwrap();
            rows[limits[k]].atoms.push(s);
            continue;
        }
        let candidates: Vec<usize> = (0..rows.len()).filter(|&i| { let d = sb - rows[i].base; -1.0 * body <= d && d <= 1.05 * body }).collect();
        let higher: Vec<usize> = (0..rows.len()).filter(|&i| { let d = sb - rows[i].base; -1.6 * body <= d && d < -1.0 * body }).collect();
        let touches = |r: &Row| {
            for a in &r.atoms {
                if s.x0() - 0.45 * body <= a.x1() && a.x1() <= s.x0() + 0.8 && a.top() - 0.6 * body <= sb && sb <= a.bottom() + 0.9 * body {
                    return true;
                }
                if a.x0() - 0.8 * body <= scx && scx <= a.x1() + 0.8 * body && r.base + 0.3 * body < sb && sb < r.base + 1.05 * body {
                    return true;
                }
            }
            false
        };
        let mut touching: Vec<usize> = candidates.iter().copied().filter(|&i| touches(&rows[i])).collect();
        if touching.is_empty() {
            touching = higher.iter().copied().filter(|&i| touches(&rows[i])).collect();
        }
        let pool = if !touching.is_empty() { touching } else { candidates.iter().copied().filter(|&i| (sb - rows[i].base).abs() <= 0.6 * body).collect() };
        if !pool.is_empty() {
            let k = first_min_index(&pool, |&i| (sb - rows[i].base).abs()).unwrap();
            rows[pool[k]].atoms.push(s);
        } else {
            left_over.push(s);
        }
    }
    for a in sorted_by_f(&left_over, At::base) {
        match rows.iter_mut().find(|r| r.own && (a.base() - r.base).abs() <= 0.4 * a.size()) {
            Some(r) => r.atoms.push(a),
            None => rows.push(Row { base: a.base(), atoms: vec![a], own: true }),
        }
    }
    rows.sort_by(|a, b| a.base.partial_cmp(&b.base).unwrap_or(std::cmp::Ordering::Equal));
    rows.into_iter().map(|r| sorted_by_f(&r.atoms, At::x0)).collect()
}

/// A row as base items with their subscripts and superscripts attached.
pub fn attach_scripts(row: &[At]) -> Vec<At> {
    if row.is_empty() {
        return vec![];
    }
    for a in row {
        a.set(|d| {
            d.sub = vec![];
            d.sup = vec![];
        });
    }
    let rf = base_size(row);
    let mut bigs: Vec<At> = row.iter().filter(|a| a.size() >= SCRIPT * rf).cloned().collect();
    let mut raised: HashSet<usize> = HashSet::new();
    let closers: Vec<At> = row.iter().filter(|b| b.floating() && b.ch_in(")]}|")).cloned().collect();
    for d in closers {
        let mut end = d.x1();
        let cands = sorted_by_f(&bigs.iter().filter(|b| !b.floating() && b.x0() >= d.x1() - 0.5).cloned().collect::<Vec<_>>(), At::x0);
        for a in cands {
            if a.x0() - end > 0.3 * rf || a.bottom() > d.cy() {
                break;
            }
            d.set(|x| x.sup.push(a.clone()));
            raised.insert(a.id());
            end = a.x1();
        }
    }
    bigs.retain(|a| !raised.contains(&a.id()));
    let mut anchored: Vec<At> = bigs.iter().filter(|a| !a.floating()).cloned().collect();
    if anchored.is_empty() {
        anchored = bigs.iter().filter(|a| !a.has_ch()).cloned().collect();
    }
    if anchored.is_empty() {
        anchored = bigs.clone();
    }
    let line = median(anchored.iter().map(At::base).collect());
    let mut smalls: Vec<At> = row.iter().filter(|a| !has(&bigs, a) && !raised.contains(&a.id())).cloned().collect();
    let across: Vec<At> = smalls.iter().filter(|a| a.floating() && !a.has_ch() && a.top() < line - 0.5 * rf && a.bottom() > line + 0.1 * rf).cloned().collect();
    bigs.extend(across.iter().cloned());
    smalls = without(&smalls, &across);
    let under: Vec<At> = smalls.iter().filter(|s| s.base() > line + 0.45 * rf).cloned().collect();
    let over: Vec<At> = smalls.iter().filter(|s| s.base() < line - 0.8 * rf).cloned().collect();
    for (group_atoms, role_sub) in [(under, true), (over, false)] {
        for group in x_groups(&group_atoms, 0.6 * rf) {
            let lo = fmin(group.iter().map(At::x0));
            let hi = fmax(group.iter().map(At::x1));
            let hosts: Vec<At> = bigs.iter().filter(|b| {
                b.x1() > lo - 1.0 && b.x0() < hi + 1.0 && (!b.ch_in(")]}|") || (b.x0() - 1.0 <= (lo + hi) / 2.0 && (lo + hi) / 2.0 <= b.x1() + 1.0))
            }).cloned().collect();
            if !hosts.is_empty() {
                let host = first_max(&hosts, At::x0).unwrap();
                host.set(|d| if role_sub { d.sub.extend(group.iter().cloned()) } else { d.sup.extend(group.iter().cloned()) });
                for a in &group {
                    if let Some(p) = smalls.iter().position(|s| s.is(a)) {
                        smalls.remove(p);
                    }
                }
            }
        }
    }
    let mut host: Option<At> = None;
    for a in sorted_by_f(row, At::x0) {
        if has(&bigs, &a) {
            host = Some(a);
            continue;
        }
        if !has(&smalls, &a) {
            continue;
        }
        if a.tex().starts_with("\\frac") && a.floating() && a.base() > line - 0.3 * rf {
            host = Some(a);
            continue;
        }
        let Some(target) = host.clone() else { continue };
        if (a.base() - line).abs() < 0.08 * rf && target.cls() == 'L' {
            continue;
        }
        let up = a.base() < line;
        target.set(|d| if up { d.sup.push(a.clone()) } else { d.sub.push(a.clone()) });
    }
    let mut attached: HashSet<usize> = raised;
    for b in &bigs {
        for s in b.sub().iter().chain(b.sup().iter()) {
            attached.insert(s.id());
        }
    }
    sorted_by_f(row, At::x0).into_iter().filter(|a| has(&bigs, a) || !attached.contains(&a.id())).collect()
}

fn x_groups(atoms: &[At], gap: f64) -> Vec<Vec<At>> {
    let mut groups: Vec<Vec<At>> = vec![];
    for a in sorted_by_f(atoms, At::x0) {
        if let Some(g) = groups.last_mut() {
            if a.x0() - fmax(g.iter().map(At::x1)) <= gap {
                g.push(a);
                continue;
            }
        }
        groups.push(vec![a]);
    }
    groups
}

// ---------- items, words and the maths/text decision ----------

fn script_tex(atoms: &[At], sup: bool) -> String {
    if sup && !atoms.is_empty() && atoms.iter().all(|a| a.ch_is("′")) {
        return "'".repeat(atoms.len());
    }
    let ordered = sorted_by_f(atoms, At::x0);
    for k in 1..ordered.len() {
        let (left, a) = (&ordered[k - 1], &ordered[k]);
        if sup && (a.size() - left.size()).abs() < 0.1 && (a.x0() - left.x1()).abs() < 0.8 && a.base() < left.base() - 0.3 * a.size() {
            let inner = script_tex(&ordered[k..], true);
            let mut d = left.0.borrow().clone();
            d.tex = d.tex.clone() + &inner;
            d.ch = String::new();
            d.sub = vec![];
            d.sup = vec![];
            d.x1 = fmax(ordered[k - 1..].iter().map(At::x1));
            let mut rest: Vec<At> = ordered[..k - 1].to_vec();
            rest.push(At::new(d));
            return script_tex(&rest, sup);
        }
    }
    let inner = math_latex(atoms);
    format!("{}{{{inner}}}", if sup { "^" } else { "_" })
}

fn item_tex(a: &At, upright_word: Option<&str>) -> String {
    let tex = upright_word.map(str::to_string).unwrap_or_else(|| a.tex());
    let (subs, sups) = (a.sub(), a.sup());
    let sub = if subs.is_empty() { String::new() } else { script_tex(&subs, false) };
    let sup = if sups.is_empty() { String::new() } else { script_tex(&sups, true) };
    if sup.starts_with('\'') { tex + &sup + &sub } else { tex + &sub + &sup }
}

fn words_of(items: &[At], body: f64) -> Vec<Vec<At>> {
    let mut words: Vec<Vec<At>> = vec![];
    for a in items {
        if let Some(w) = words.last_mut() {
            let gap = a.x0() - w.last().unwrap().right();
            if gap <= 0.15 * a.size().max(body * 0.7) && !a.floating() {
                w.push(a.clone());
                continue;
            }
            if a.floating() && gap <= 0.05 * body {
                w.push(a.clone());
                continue;
            }
        }
        words.push(vec![a.clone()]);
    }
    words
}

fn pieces_of(word: &[At]) -> Vec<(char, Vec<At>)> {
    let mut pieces: Vec<(char, Vec<At>)> = vec![];
    for a in word {
        let kind = if a.cls() == 'L' { 'L' } else { 'x' };
        match pieces.last_mut() {
            Some(p) if p.0 == kind => p.1.push(a.clone()),
            _ => pieces.push((kind, vec![a.clone()])),
        }
    }
    pieces
}

/// `LABEL`: "1.", "(a)", "(12)", "a)"; and a choice's label (`is_choice_label`).
fn is_label(s: &str) -> bool {
    is_plain_label(s) || is_choice_label(s)
}

/// `LABEL` as the Python had it: "1.", "(a)", "(12)", "a)".
fn is_plain_label(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    let digits = |r: &[char]| r.iter().all(|x| x.is_ascii_digit());
    let lower = |r: &[char]| r.iter().all(|x| x.is_ascii_lowercase());
    (2..=4).contains(&n) && c[n - 1] == '.' && digits(&c[..n - 1])
        || (3..=6).contains(&n) && c[0] == '(' && c[n - 1] == ')' && lower(&c[1..n - 1])
        || (3..=4).contains(&n) && c[0] == '(' && c[n - 1] == ')' && digits(&c[1..n - 1])
        || n == 2 && c[0].is_ascii_lowercase() && c[1] == ')'
}

const ROMAN: [&str; 12] = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii"];

/// A multiple choice's label: "i." to "xii.", "A." or "(A)". ("(i)" is a `LABEL` already.)
fn is_choice_label(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    s.strip_suffix('.').is_some_and(|r| ROMAN.contains(&r))
        || n == 2 && c[0].is_ascii_uppercase() && c[1] == '.'
        || n == 3 && c[0] == '(' && c[1].is_ascii_uppercase() && c[2] == ')'
}

/// The kinds a label can be read as, each with its place in its kind's order: '1' numbers, 'a'
/// small letters, 'i' roman numerals, 'A' capital letters. "(i)" is both the letter i and one.
fn label_ranks(s: &str) -> Vec<(char, usize)> {
    let inner = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')).or_else(|| s.strip_suffix('.')).or_else(|| s.strip_suffix(')')).unwrap_or("");
    let mut out = vec![];
    if !inner.is_empty() && inner.len() <= 3 && inner.chars().all(|c| c.is_ascii_digit()) {
        out.push(('1', inner.parse().unwrap_or(0)));
    }
    if let Some(k) = ROMAN.iter().position(|r| *r == inner) {
        out.push(('i', k + 1));
    }
    let c: Vec<char> = inner.chars().collect();
    if c.len() == 1 && c[0].is_ascii_lowercase() && !s.ends_with('.') {
        out.push(('a', c[0] as usize - 'a' as usize + 1));
    }
    if c.len() == 1 && c[0].is_ascii_uppercase() {
        out.push(('A', c[0] as usize - 'A' as usize + 1));
    }
    out
}
/// `PROBLEM_LABEL`: "1.", "(a)".
fn is_problem_label(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    (2..=4).contains(&n) && c[n - 1] == '.' && c[..n - 1].iter().all(|x| x.is_ascii_digit())
        || (3..=6).contains(&n) && c[0] == '(' && c[n - 1] == ')' && c[1..n - 1].iter().all(|x| x.is_ascii_lowercase())
}

type Pieces = Vec<(usize, Vec<At>)>;

/// Which parts of a row are maths ('M') and which text ('T').
fn segments(items: &[At], body: f64, math_context: bool) -> Vec<(char, Pieces)> {
    struct Marked {
        w: usize,
        atoms: Vec<At>,
        kind: char,
    }
    let mut marked: Vec<Marked> = vec![];
    let words = words_of(items, body);
    for (w, word) in words.iter().enumerate() {
        let text = texts(word);
        if w == 0 && !math_context && is_plain_label(&text) && !word.iter().any(|a| a.scripted() || a.floating()) {
            marked.push(Marked { w, atoms: word.clone(), kind: 'T' });
            continue;
        }
        let parts = pieces_of(word);
        for (k, (kind, atoms)) in parts.iter().enumerate() {
            let kind = if *kind == 'L' {
                let name = texts(atoms);
                let after: &[At] = if k + 1 < parts.len() { &parts[k + 1].1 } else if w + 1 < words.len() { &words[w + 1] } else { &[] };
                let neighbours = !after.is_empty() && (after[0].cls() == 'm' || after[0].ch_in("([{") || py_isdigit(&after[0].ch()));
                let last = atoms.last().unwrap();
                if is_function(&name) && (neighbours || last.scripted()) {
                    'F'
                } else if atoms.iter().any(At::scripted) {
                    'M'
                } else {
                    'T'
                }
            } else if atoms.iter().any(|a| a.cls() == 'm' || a.scripted() || a.floating()) {
                'M'
            } else if parts.iter().any(|p| p.0 == 'L' && !is_function(&texts(&p.1))) {
                'T'
            } else {
                'N'
            };
            marked.push(Marked { w, atoms: atoms.clone(), kind });
        }
    }
    for m in marked.iter_mut() {
        if m.kind == 'F' {
            m.kind = 'M';
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for i in 0..marked.len() {
            if marked[i].kind != 'N' {
                continue;
            }
            let text = texts(&marked[i].atoms);
            let sides: Vec<i64> = if text.chars().all(|c| "([{".contains(c)) {
                vec![i as i64 + 1]
            } else if text.chars().all(|c| ")]}.,;:".contains(c)) {
                vec![i as i64 - 1]
            } else {
                vec![i as i64 - 1, i as i64 + 1]
            };
            if sides.iter().any(|&j| 0 <= j && (j as usize) < marked.len() && marked[j as usize].kind == 'M') {
                marked[i].kind = 'M';
                changed = true;
            }
        }
    }
    for m in marked.iter_mut() {
        if m.kind == 'N' {
            m.kind = if math_context { 'M' } else { 'T' };
        }
    }
    let mut i = 0;
    while i < marked.len() && !math_context {
        if marked[i].kind == 'M' && (i + 1 == marked.len() || marked[i + 1].kind == 'T') {
            let tail = marked[i].atoms.clone();
            if let Some(last) = tail.last() {
                if last.has_ch() && last.ch_in(".,;:") && !last.has_sub() && !last.has_sup() {
                    if tail.len() == 1 {
                        if i > 0 && marked[i - 1].kind == 'M' {
                            marked[i].kind = 'T';
                        }
                    } else {
                        let w = marked[i].w;
                        marked.insert(i + 1, Marked { w, atoms: vec![last.clone()], kind: 'T' });
                        marked[i].atoms = tail[..tail.len() - 1].to_vec();
                    }
                }
            }
        }
        i += 1;
    }
    let mut runs: Vec<(char, Pieces)> = vec![];
    for m in marked {
        match runs.last_mut() {
            Some(r) if r.0 == m.kind => r.1.push((m.w, m.atoms)),
            _ => runs.push((m.kind, vec![(m.w, m.atoms)])),
        }
    }
    runs
}

/// `re.sub(r'\\cdot(?: *\\cdot){2}(?![a-z])', r'\\cdots', s)`
fn cdots(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let word: Vec<char> = "\\cdot".chars().collect();
    let at = |i: usize| i + 5 <= c.len() && c[i..i + 5] == word[..];
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if at(i) {
            let mut j = i + 5;
            let mut ok = true;
            for _ in 0..2 {
                while j < c.len() && c[j] == ' ' {
                    j += 1;
                }
                if at(j) {
                    j += 5;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && !(j < c.len() && c[j].is_ascii_lowercase()) {
                out.push_str("\\cdots");
                i = j;
                continue;
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

/// `re.sub(r'\^\{([^{}]+)\}\s*/\s*_\{([^{}]+)\}', r'\\tfrac{\1}{\2}', s)`
fn slanted(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let group = |mut j: usize| -> Option<(usize, usize)> {
        let start = j;
        while j < c.len() && c[j] != '{' && c[j] != '}' {
            j += 1;
        }
        (j > start && j < c.len() && c[j] == '}').then_some((start, j))
    };
    let mut out = String::new();
    let mut i = 0;
    'outer: while i < c.len() {
        if c[i] == '^' && i + 1 < c.len() && c[i + 1] == '{' {
            if let Some((a0, a1)) = group(i + 2) {
                let mut j = a1 + 1;
                while j < c.len() && py_isspace(c[j]) {
                    j += 1;
                }
                if j < c.len() && c[j] == '/' {
                    j += 1;
                    while j < c.len() && py_isspace(c[j]) {
                        j += 1;
                    }
                    if j + 1 < c.len() && c[j] == '_' && c[j + 1] == '{' {
                        if let Some((b0, b1)) = group(j + 2) {
                            let a: String = c[a0..a1].iter().collect();
                            let b: String = c[b0..b1].iter().collect();
                            out.push_str(&format!("\\tfrac{{{a}}}{{{b}}}"));
                            i = b1 + 1;
                            continue 'outer;
                        }
                    }
                }
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::new();
    let mut prev_space = false;
    for ch in s.chars() {
        if ch == ' ' {
            if !prev_space {
                out.push(' ');
            }
            prev_space = true;
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

fn math_run_tex(pieces: &Pieces) -> String {
    let mut parts: Vec<String> = vec![];
    let mut last: Option<(usize, f64)> = None;
    for (w, atoms) in pieces {
        if let Some((lw, lr)) = last {
            if *w != lw {
                let wide = atoms[0].x0() - lr > 1.5 * atoms[0].size().max(7.0);
                parts.push(if wide { " \\quad ".into() } else { " ".into() });
            }
        }
        last = Some((*w, fmax(atoms.iter().map(At::right))));
        if atoms.iter().all(|a| a.cls() == 'L') {
            let name = texts(atoms);
            let lastatom = atoms.last().unwrap();
            if is_function(&name) {
                parts.push(item_tex(lastatom, Some(&format!("\\{name}"))));
            } else {
                let mut p = if atoms.len() > 1 { format!("\\mathrm{{{name}}}") } else { atoms[0].text() };
                if lastatom.scripted() {
                    p = item_tex(lastatom, Some(&p));
                }
                parts.push(p);
            }
            continue;
        }
        for a in atoms {
            parts.push(item_tex(a, None));
        }
    }
    let tex = cdots(&collapse_spaces(&join_tex(&parts)));
    py_strip(&slanted(&tex)).to_string()
}

fn text_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '%' => out.push_str("\\%"),
            '&' => out.push_str("\\&"),
            '#' => out.push_str("\\#"),
            '_' => out.push_str("\\_"),
            '$' => out.push_str("\\$"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\\' => out.push_str("\\textbackslash{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '~' => out.push_str("\\textasciitilde{}"),
            _ => out.push(c),
        }
    }
    out
}

fn text_run(pieces: &Pieces, latex: bool) -> String {
    let mut words: Vec<(String, bool)> = vec![];
    let mut last_word: Option<usize> = None;
    for (w, atoms) in pieces {
        let chunk = texts(atoms);
        let bold = atoms.iter().filter(|a| !py_strip(&a.text()).is_empty()).all(At::bold);
        if last_word == Some(*w) && !words.is_empty() {
            let l = words.last_mut().unwrap();
            l.0.push_str(&chunk);
            l.1 = l.1 && bold;
        } else {
            words.push((chunk, bold));
        }
        last_word = Some(*w);
    }
    let mut out: Vec<String> = vec![];
    let mut in_bold = false;
    for (mut chunk, bold) in words {
        if latex {
            out.push(text_escape(&chunk));
            continue;
        }
        if bold && !in_bold {
            chunk = format!("**{chunk}");
            in_bold = true;
        } else if !bold && in_bold {
            out.last_mut().unwrap().push_str("**");
            in_bold = false;
        }
        out.push(chunk);
    }
    if in_bold && !out.is_empty() {
        out.last_mut().unwrap().push_str("**");
    }
    out.join(" ")
}

/// LaTeX for a group of atoms inside maths (a numerator, a script, a root...).
pub fn math_latex(atoms: &[At]) -> String {
    let rows = cluster(atoms, 0.0);
    let mut texts_out: Vec<String> = vec![];
    for row in rows {
        let items = attach_scripts(&row);
        let body = base_size(&row);
        let mut out: Vec<String> = vec![];
        for (kind, pieces) in segments(&items, body, true) {
            if kind == 'M' {
                out.push(math_run_tex(&pieces));
            } else {
                out.push(format!("\\text{{ {} }}", text_run(&pieces, true)));
            }
        }
        texts_out.push(join_tex(&out));
    }
    texts_out.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}

// ---------- built pieces: roots, fractions, piecewise braces ----------

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rule {
    x0: f64,
    x1: f64,
    y: f64,
    w: f64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Vertical {
    x: f64,
    top: f64,
    bottom: f64,
}

fn shape_box(o: &Shape) -> [f64; 4] {
    [o.x0, o.top, o.x1, o.bottom]
}

fn rules_of(page: &Page, figure_boxes: &[[f64; 4]]) -> (Vec<Rule>, Vec<Vertical>) {
    let (mut flat, mut upright) = (vec![], vec![]);
    for r in page.rects.iter().chain(page.lines.iter()) {
        let (w, h) = (r.x1 - r.x0, r.bottom - r.top);
        if figure_boxes.iter().any(|b| inside(b, (r.x0 + r.x1) / 2.0, (r.top + r.bottom) / 2.0)) {
            continue;
        }
        if h <= 1.5 && w >= 2.0 {
            flat.push(Rule { x0: r.x0, x1: r.x1, y: (r.top + r.bottom) / 2.0, w });
        } else if w <= 1.5 && h >= 5.0 {
            upright.push(Vertical { x: (r.x0 + r.x1) / 2.0, top: r.top, bottom: r.bottom });
        }
    }
    (flat, upright)
}

fn grow(alive: &[At], seeds: &[At], allowed: impl Fn(&At) -> bool, one_line: bool) -> Vec<At> {
    let mut chosen: Vec<At> = seeds.to_vec();
    let mut changed = true;
    while changed {
        changed = false;
        let top = fmin(chosen.iter().map(At::top));
        let bottom = fmax(chosen.iter().map(At::bottom));
        for a in alive {
            if has(&chosen, a) || !allowed(a) {
                continue;
            }
            let mut lines: Vec<f64> = chosen.iter().filter(|s| !s.floating()).map(At::base).collect();
            if lines.is_empty() {
                lines = seeds.iter().map(At::base).collect();
            }
            if a.cls() == 'L' && lines.iter().all(|b| (a.base() - b).abs() > 1.5) {
                continue;
            }
            if one_line && !a.floating() {
                let level: Vec<&At> = chosen.iter().filter(|s| !s.floating()).collect();
                if !level.is_empty() && a.size() <= 1.15 * fmax(level.iter().map(|s| s.size()))
                    && !level.iter().any(|s| (a.base() - s.base()).abs() <= 0.35 * s.size() || (a.size() < SCRIPT * s.size() && (a.cy() - s.cy()).abs() <= s.size()))
                {
                    continue;
                }
            }
            if one_line && a.floating() && !a.has_ch() {
                let level: Vec<&At> = chosen.iter().filter(|s| !s.floating()).collect();
                if !level.is_empty() && !(a.top() < fmax(level.iter().map(|s| s.bottom())) && a.bottom() > fmin(level.iter().map(|s| s.top()))) {
                    continue;
                }
            }
            if a.top() < bottom && a.bottom() > top {
                chosen.push(a.clone());
                changed = true;
            }
        }
    }
    chosen
}

fn build_pieces(atoms: Vec<At>, rules: &[Rule], verticals: &[Vertical], body: f64, notes: &mut Vec<String>) -> (Vec<At>, Vec<Rule>, Vec<Rule>) {
    let mut alive = atoms;
    let mut tableish: Vec<Rule> = vec![];
    let mut used_rules: Vec<Rule> = vec![];
    let mut order: Vec<usize> = (0..rules.len()).collect();
    order.sort_by(|&a, &b| rules[a].w.partial_cmp(&rules[b].w).unwrap_or(std::cmp::Ordering::Equal));
    for ri in order {
        let r = rules[ri];
        if verticals.iter().any(|v| [r.x0, r.x1].iter().any(|x| (v.x - x).abs() < 1.5 && v.top - 1.5 <= r.y && r.y <= v.bottom + 1.5)) {
            tableish.push(r);
            continue;
        }
        let within = |a: &At| r.x0 - 1.5 <= a.cx() && a.cx() <= r.x1 + 1.5 && a.x1() <= r.x1 + 2.0;
        let bars: Vec<Rule> = (0..rules.len()).filter(|&o| o != ri && !used_rules.contains(&rules[o]) && !tableish.contains(&rules[o])).map(|o| rules[o]).collect();
        let crossed = |a: &At| {
            let cy = a.cy();
            bars.iter().any(|o| o.x0 - 1.0 <= a.cx() && a.cx() <= o.x1 + 1.0 && r.y.min(cy) < o.y && o.y < r.y.max(cy))
        };
        let root = alive.iter().find(|g| {
            g.ch_is("√") && (r.x0 - g.x1()).abs() < 3.0 && g.top() - 3.0 <= r.y && r.y <= (if g.floating() { g.top() + 3.0 } else { g.bottom() })
        }).cloned();
        if let Some(root) = root {
            let seeds: Vec<At> = alive.iter().filter(|a| !a.is(&root) && within(a) && r.y - 2.5 <= a.top() && a.top() <= r.y + 0.55 * body).cloned().collect();
            if seeds.is_empty() {
                continue;
            }
            let seeds: Vec<At> = seeds.into_iter().filter(|a| !crossed(a)).collect();
            if seeds.is_empty() {
                continue;
            }
            let ins = grow(&alive, &seeds, |a| !a.is(&root) && within(a) && a.top() >= r.y - 2.5 && !crossed(a), true);
            let foot = fmax(ins.iter().map(At::bottom));
            let drawn = if root.floating() { foot } else { (r.y + (root.bottom() - root.top())).max(foot) };
            let lowest = if root.floating() { (r.y + drawn) / 2.0 } else { (root.bottom() + 1.0).max((r.y + drawn) / 2.0) };
            let index: Vec<At> = alive.iter().filter(|a| {
                a.size() < root.size() * SCRIPT && root.x0() + 0.5 <= a.cx() && a.cx() <= root.cx() + 1.0 && a.x1() <= root.x1() && a.cy() <= lowest && a.top() >= r.y - 3.0
            }).cloned().collect();
            let tex = if !index.is_empty() {
                let i = math_latex(&index);
                let c = math_latex(&ins);
                format!("\\sqrt[{i}]{{{c}}}")
            } else {
                format!("\\sqrt{{{}}}", math_latex(&ins))
            };
            let mut used: Vec<At> = ins.clone();
            used.extend(index.iter().cloned());
            used.push(root.clone());
            let anchors: Vec<At> = { let a: Vec<At> = ins.iter().filter(|a| !a.floating()).cloned().collect(); if a.is_empty() { ins.clone() } else { a } };
            let ii: Vec<At> = ins.iter().chain(index.iter()).cloned().collect();
            let mut low: Vec<At> = ii.clone();
            if !root.floating() {
                low.push(root.clone());
            }
            let mut d = AtomData::new(tex.clone(), tex, fmin(used.iter().map(At::x0)), r.x1.max(fmax(used.iter().map(At::x1))),
                r.y.min(fmin(ii.iter().map(At::top))), fmax(low.iter().map(At::bottom)), median(anchors.iter().map(At::base).collect()),
                fmax(ins.iter().map(At::size)), 'm');
            d.floating = true;
            let new = At::new(d);
            alive = without(&alive, &used);
            alive.push(new);
            used_rules.push(r);
            continue;
        }
        let below: Vec<At> = alive.iter().filter(|a| within(a) && r.y - 0.2 * body <= a.top() && a.top() <= r.y + 0.55 * body).cloned().collect();
        let mut above: Vec<At> = alive.iter().filter(|a| within(a) && r.y - 0.55 * body <= a.bottom() && a.bottom() <= r.y + 0.2 * body).cloned().collect();
        if above.is_empty() && !below.is_empty() {
            above = alive.iter().filter(|a| within(a) && r.y - 0.75 * body <= a.bottom() && a.bottom() <= r.y + 0.2 * body).cloned().collect();
        }
        let above: Vec<At> = above.into_iter().filter(|a| !has(&below, a) || a.cy() < r.y).collect();
        let below: Vec<At> = below.into_iter().filter(|a| !has(&above, a)).collect();
        if above.is_empty() || below.is_empty() {
            continue;
        }
        let level: Vec<&At> = above.iter().filter(|a| !a.floating()).collect();
        if !level.is_empty() && level.iter().all(|a| a.size() >= 0.9 * body) && r.y - median(level.iter().map(|a| a.base()).collect()) < 0.25 * body {
            continue;
        }
        let above: Vec<At> = above.into_iter().filter(|a| !crossed(a)).collect();
        let below: Vec<At> = below.into_iter().filter(|a| !crossed(a)).collect();
        // A piece already built (a fraction) that lies wholly above the numerator's line, or
        // wholly below the denominator's, is on another line: two answers "15/25" and "11/10"
        // printed one over the other must not become one fraction inside the other.
        let line_top = { let l: Vec<f64> = above.iter().filter(|a| !a.floating()).map(At::top).collect(); (!l.is_empty()).then(|| fmin(l)) };
        let line_bottom = { let l: Vec<f64> = below.iter().filter(|a| !a.floating()).map(At::bottom).collect(); (!l.is_empty()).then(|| fmax(l)) };
        let other_line = |a: &At| a.floating() && (line_top.is_some_and(|t| a.bottom() <= t + 0.15 * body) && a.cy() < r.y || line_bottom.is_some_and(|b| a.top() >= b - 0.15 * body) && a.cy() > r.y);
        let above: Vec<At> = above.into_iter().filter(|a| !other_line(a)).collect();
        let below: Vec<At> = below.into_iter().filter(|a| !other_line(a)).collect();
        if above.is_empty() || below.is_empty() {
            continue;
        }
        let num = grow(&alive, &above, |a| within(a) && a.cy() < r.y && !crossed(a) && !other_line(a), true);
        let den = grow(&alive, &below, |a| within(a) && a.cy() > r.y && !crossed(a) && !other_line(a), true);
        let span = [&num, &den].iter().map(|g| fmax(g.iter().map(At::x1)) - fmin(g.iter().map(At::x0))).fold(f64::NEG_INFINITY, f64::max);
        let num_ids: HashSet<usize> = num.iter().map(At::id).collect();
        if span < 0.55 * r.w || den.iter().any(|a| num_ids.contains(&a.id())) {
            continue;
        }
        let size = fmax(num.iter().chain(den.iter()).map(At::size));
        let n = math_latex(&num);
        let dd = math_latex(&den);
        let mut d = AtomData::new(format!("\\frac{{{n}}}{{{dd}}}"), String::new(), r.x0, r.x1, fmin(num.iter().map(At::top)), fmax(den.iter().map(At::bottom)), r.y + 0.25 * size, size, 'm');
        d.floating = true;
        let mut gone = num.clone();
        gone.extend(den.iter().cloned());
        alive = without(&alive, &gone);
        alive.push(At::new(d));
        used_rules.push(r);
    }
    let alive = build_braces(alive, body, notes);
    let spare = rules.iter().filter(|r| !used_rules.contains(r) && !tableish.contains(r)).copied().collect();
    (alive, tableish, spare)
}

fn cases(rows: &[Vec<At>], body: f64) -> String {
    let mut lines: Vec<String> = vec![];
    for row in rows {
        let row = sorted_by_f(row, At::x0);
        let mut cut: Option<(usize, f64)> = None;
        for i in 1..row.len() {
            let gap = row[i].x0() - fmax(row[..i].iter().map(At::right));
            if gap >= 0.9 * body && cut.is_none_or(|c| gap > c.1) {
                cut = Some((i, gap));
            }
        }
        let cells: Vec<Vec<At>> = match cut {
            Some((i, _)) => vec![row[..i].to_vec(), row[i..].to_vec()],
            None => vec![row.clone()],
        };
        lines.push(cells.iter().map(|c| math_latex(c)).collect::<Vec<_>>().join(" & "));
    }
    format!("\\begin{{cases}} {} \\end{{cases}}", lines.join(" \\\\ "))
}

fn single_braces(mut alive: Vec<At>, body: f64) -> Vec<At> {
    let gs: Vec<At> = alive.iter().filter(|a| a.ch_is("{") && a.floating()).cloned().collect();
    for g in gs {
        if alive.iter().any(|a| a.ch_is("}") && a.floating() && (a.top() - g.top()).abs() < 2.0) {
            continue;
        }
        let content: Vec<At> = alive.iter().filter(|a| {
            !a.is(&g) && g.x1() - 1.0 <= a.x0() && a.x0() <= g.x1() + 250.0 && g.top() - 0.3 * body <= a.cy() && a.cy() <= g.bottom() + 0.3 * body
        }).cloned().collect();
        let rows = cluster(&content, body);
        if rows.len() < 2 || rows.iter().any(|r| fmin(r.iter().map(At::x0)) > g.x1() + 3.0 * body) {
            continue;
        }
        let mut used = content.clone();
        used.push(g.clone());
        let top = fmin(used.iter().map(At::top));
        let bottom = fmax(used.iter().map(At::bottom));
        let tex = cases(&rows, body);
        let mut d = AtomData::new(tex, String::new(), g.x0(), fmax(used.iter().map(At::x1)), top, bottom, (top + bottom) / 2.0 + 0.25 * body, body, 'm');
        d.floating = true;
        alive = without(&alive, &used);
        alive.push(At::new(d));
    }
    alive
}

fn build_braces(alive: Vec<At>, body: f64, notes: &mut Vec<String>) -> Vec<At> {
    let mut alive = single_braces(alive, body);
    let pieces = sorted_by_f(&alive.iter().filter(|a| BRACE_PIECES.contains(&a.ch().as_str())).cloned().collect::<Vec<_>>(), At::top);
    let mut braces: Vec<Vec<At>> = vec![];
    for p in pieces {
        if let Some(last) = braces.last_mut() {
            let l = last.last().unwrap();
            if !l.ch_is("⎩") && !p.ch_is("⎧") && (p.x0() - l.x0()).abs() < 1.5 && p.base() - l.base() < 2.5 * p.size() {
                last.push(p);
                continue;
            }
        }
        braces.push(vec![p]);
    }
    for brace in braces {
        let top = fmin(brace.iter().map(At::top));
        let bottom = fmax(brace.iter().map(At::bottom));
        let x1 = fmax(brace.iter().map(At::x1));
        let content: Vec<At> = alive.iter().filter(|a| !has(&brace, a) && a.x0() >= x1 - 1.0 && top - 2.0 <= a.cy() && a.cy() <= bottom + 2.0).cloned().collect();
        let rows = cluster(&content, body);
        if rows.len() < 2 {
            notes.push("a large brace whose rows could not be told apart".into());
            alive = without(&alive, &brace);
            continue;
        }
        let tex = cases(&rows, body);
        let mut used = content.clone();
        used.extend(brace.iter().cloned());
        let center = match brace.iter().find(|p| p.ch_is("⎨")) {
            Some(m) => m.cy(),
            None => (top + bottom) / 2.0,
        };
        let mut d = AtomData::new(tex, String::new(), fmin(brace.iter().map(At::x0)), fmax(used.iter().map(At::x1)), top, bottom, center + 0.25 * body, body, 'm');
        d.floating = true;
        alive = without(&alive, &used);
        alive.push(At::new(d));
    }
    alive
}

fn blanks(rules: &[Rule], atoms: &[At], body: f64) -> Vec<At> {
    let mut out = vec![];
    for r in rules {
        if !(10.0 <= r.w && r.w <= 250.0) {
            continue;
        }
        let base = r.y - 1.0;
        if atoms.iter().any(|a| r.x0 - 1.0 <= a.cx() && a.cx() <= r.x1 + 1.0 && 0.0 <= r.y - a.base() && r.y - a.base() <= 0.4 * body) {
            continue;
        }
        if atoms.iter().any(|a| (a.base() - base).abs() < 0.35 * body && (a.cx() - (r.x0 + r.x1) / 2.0).abs() < 150.0) {
            let mut d = AtomData::new("\\underline{\\qquad}".into(), "_____".into(), r.x0, r.x1, base - 0.7 * body, base + 0.25 * body, base, body, 'n');
            d.ch = "_".into();
            out.push(At::new(d));
        }
    }
    out
}

fn not_signs(atoms: Vec<At>) -> Vec<At> {
    const SLASH: &str = "\u{338}";
    let slashes: Vec<At> = atoms.iter().filter(|a| a.ch_is(SLASH)).cloned().collect();
    for s in slashes {
        let cands: Vec<At> = atoms.iter().filter(|a| {
            !a.is(&s) && !a.ch_is(SLASH) && (a.base() - s.base()).abs() < 2.0 && s.x0() - 1.5 <= a.x0() && a.x0() <= s.x0() + 6.0
        }).cloned().collect();
        if let Some(p) = first_min(&cands, |a| (a.x0() - s.x0()).abs()) {
            let (sx0, sx1) = (s.x0(), s.x1());
            p.set(|d| {
                d.tex = match d.tex.as_str() {
                    "=" => "\\ne".into(),
                    "\\in" => "\\notin".into(),
                    "<" => "\\nless".into(),
                    ">" => "\\ngtr".into(),
                    t => format!("\\not{t}"),
                };
                d.cls = 'm';
                d.x0 = d.x0.min(sx0);
                d.x1 = d.x1.max(sx1);
            });
        }
    }
    atoms.into_iter().filter(|a| !a.ch_is(SLASH)).collect()
}

fn join_pieces(atoms: Vec<At>) -> Vec<At> {
    let mut pieces: Vec<At> = atoms.iter().filter(|a| a.floating() && (a.ch_in("|‖") || lookup(PIECES, &a.ch()).is_some()) && a.has_ch()).cloned().collect();
    pieces.sort_by(|a, b| {
        let ka = (a.x0().round_ties_even(), a.top());
        let kb = (b.x0().round_ties_even(), b.top());
        ka.partial_cmp(&kb).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut gone: HashSet<usize> = HashSet::new();
    for k in 0..pieces.len() {
        let a = &pieces[k];
        if gone.contains(&a.id()) {
            continue;
        }
        for b in &pieces[k + 1..] {
            if gone.contains(&b.id()) || b.tex() != a.tex() || (b.x0() - a.x0()).abs() > 1.0 || b.top() > a.bottom() + 1.0 {
                continue;
            }
            let (bt, bb) = (b.top(), b.bottom());
            a.set(|d| {
                d.top = d.top.min(bt);
                d.bottom = d.bottom.max(bb);
            });
            gone.insert(b.id());
        }
    }
    atoms.into_iter().filter(|a| !gone.contains(&a.id())).collect()
}

// ---------- tables ----------

fn sorted_unique(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    v
}

fn tables(alive: Vec<At>, tableish: &[Rule], verticals: &[Vertical], body: f64) -> (Vec<At>, Vec<(f64, Vec<String>)>) {
    let joined = |x: f64, y0: f64, y1: f64| {
        let mut reach = y0;
        let mut vs: Vec<&Vertical> = verticals.iter().filter(|v| (v.x - x).abs() < 1.5).collect();
        vs.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap());
        for v in vs {
            if v.top <= reach + 2.0 {
                reach = reach.max(v.bottom);
            }
        }
        reach >= y1 - 2.0
    };
    struct Region {
        x0: f64,
        x1: f64,
        top: f64,
        bottom: f64,
    }
    let xs = |reg: &Region| sorted_unique(verticals.iter().filter(|v| reg.x0 - 2.0 <= v.x && v.x <= reg.x1 + 2.0).map(|v| round1(v.x)).collect());
    let mut regions: Vec<Region> = vec![];
    let mut sorted_rules = tableish.to_vec();
    sorted_rules.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap());
    for r in sorted_rules {
        let mut placed = false;
        for reg in regions.iter_mut() {
            if (reg.x0 - r.x0).abs() < 3.0 && (reg.x1 - r.x1).abs() < 3.0
                && (r.y - reg.bottom < 3.0 * body || xs(reg).iter().filter(|&&x| joined(x, reg.bottom, r.y)).count() >= 3)
            {
                reg.bottom = r.y;
                placed = true;
                break;
            }
        }
        if !placed {
            regions.push(Region { x0: r.x0, x1: r.x1, top: r.y, bottom: r.y });
        }
    }
    let mut alive = alive;
    let mut out = vec![];
    for reg in &regions {
        let cols = sorted_unique(verticals.iter().filter(|v| reg.x0 - 2.0 <= v.x && v.x <= reg.x1 + 2.0 && v.top < reg.bottom && v.bottom > reg.top).map(|v| round1(v.x)).collect());
        if cols.len() < 3 {
            continue;
        }
        let ins: Vec<At> = alive.iter().filter(|a| reg.x0 <= a.cx() && a.cx() <= reg.x1 && reg.top <= a.cy() && a.cy() <= reg.bottom).cloned().collect();
        if ins.is_empty() {
            continue;
        }
        let mut lines: Vec<String> = vec![];
        for row in cluster(&ins, body) {
            let cells: Vec<Vec<At>> = cols.windows(2).map(|w| row.iter().filter(|a| w[0] <= a.cx() && a.cx() < w[1]).cloned().collect()).collect();
            let texts: Vec<String> = cells.iter().map(|c| if c.is_empty() { String::new() } else { row_markdown(&attach_scripts(c), body, None) }).collect();
            lines.push(format!("| {} |", texts.join(" | ")));
        }
        if !lines.is_empty() {
            let width = lines[0].matches('|').count() - 1;
            lines.insert(1, format!("|{}", "---|".repeat(width)));
            out.push((reg.top, lines));
        }
        alive = without(&alive, &ins);
    }
    (alive, out)
}

// ---------- the page ----------

/// A formula the reader read, and where: for the typeset check.
#[derive(Clone, Debug)]
pub struct Equation {
    pub latex: String,
    pub display: bool,
    pub size: f64,
    pub bbox: [f64; 4],
    /// Characters (not bytes) of the Markdown.
    pub span: (usize, usize),
}

fn extent(atoms: &[At]) -> [f64; 4] {
    let mut every: Vec<At> = vec![];
    fn walk(a: &At, every: &mut Vec<At>) {
        every.push(a.clone());
        for s in a.sub().iter().chain(a.sup().iter()) {
            walk(s, every);
        }
    }
    for a in atoms {
        walk(a, &mut every);
    }
    [fmin(every.iter().map(At::x0)), fmin(every.iter().map(At::top)), fmax(every.iter().map(At::x1)), fmax(every.iter().map(At::bottom))]
}

fn char_slice(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}

/// A row as Markdown. `found` gets each formula's box and span in the row.
fn row_markdown(items: &[At], body: f64, found: Option<&mut Vec<Equation>>) -> String {
    let lead = first_min(items, At::x0);
    if let Some(lead) = &lead {
        if lead.ch_is("•") && lead.cls() == 'n' && items.len() > 1 {
            let mut mine = vec![];
            let rest: Vec<At> = items.iter().filter(|a| !a.is(lead)).cloned().collect();
            let rest = row_markdown(&rest, body, Some(&mut mine));
            for e in mine.iter_mut() {
                e.span = (e.span.0 + 2, e.span.1 + 2);
            }
            if let Some(f) = found {
                f.extend(mine);
            }
            return format!("• {rest}");
        }
    }
    let want = found.is_some();
    let mut out = String::new();
    let mut out_len = 0usize;
    let mut last_word: Option<usize> = None;
    let mut equations: Vec<Equation> = vec![];
    for (kind, pieces) in segments(items, body, false) {
        let mut piece = if kind == 'T' { text_run(&pieces, false) } else { math_run_tex(&pieces) };
        if piece.is_empty() {
            continue;
        }
        if !out.is_empty() && Some(pieces[0].0) != last_word {
            out.push(' ');
            out_len += 1;
        }
        if kind == 'M' {
            let mut tail = String::new();
            loop {
                let last = piece.chars().last();
                if !matches!(last, Some(')') | Some(']')) {
                    break;
                }
                let closes = piece.chars().filter(|&c| c == ')' || c == ']').count();
                let opens = piece.chars().filter(|&c| c == '(' || c == '[').count();
                if closes <= opens {
                    break;
                }
                let n = clen(&piece);
                let head: String = piece.chars().take(n - 1).collect();
                tail = format!("{}{tail}", last.unwrap());
                piece = py_rstrip(&head).to_string();
            }
            if !piece.is_empty() && want {
                let start = out_len + 1;
                let mut atoms: Vec<At> = pieces.iter().flat_map(|(_, run)| run.iter().cloned()).collect();
                if !tail.is_empty() {
                    let k = clen(&tail);
                    atoms.truncate(atoms.len().saturating_sub(k));
                }
                equations.push(Equation { latex: String::new(), display: false, size: body, bbox: extent(&atoms), span: (start, start + clen(&piece)) });
            }
            piece = if piece.is_empty() { tail } else { format!("${piece}${tail}") };
        }
        out_len += clen(&piece);
        out.push_str(&piece);
        last_word = Some(pieces.last().unwrap().0);
    }
    let markdown = out.replace(" ,", ",").replace(" .", ".");
    if !equations.is_empty() {
        let oc: Vec<char> = out.chars().collect();
        let removed: Vec<usize> = (0..oc.len()).filter(|&i| oc[i] == ' ' && i + 1 < oc.len() && (oc[i + 1] == ',' || oc[i + 1] == '.')).collect();
        let bisect = |x: usize| removed.iter().filter(|&&r| r < x).count();
        for e in equations.iter_mut() {
            let (s, t) = e.span;
            let (s, t) = (s - bisect(s), t - bisect(t));
            e.span = (s, t);
            e.latex = char_slice(&markdown, s, t);
        }
        if let Some(f) = found {
            f.extend(equations);
        }
    }
    markdown
}

fn split_side_by_side(items: &[At], body: f64) -> Vec<Vec<At>> {
    let words = words_of(items, body);
    let mut starts = vec![0];
    for i in 1..words.len() {
        let gap = words[i][0].x0() - words[i - 1].last().unwrap().right();
        if gap > 2.2 * body && (is_problem_label(&texts(&words[i])) || is_choice_label(&texts(&words[i]))) {
            starts.push(i);
        }
    }
    starts.push(words.len());
    starts.windows(2).map(|w| words[w[0]..w[1]].iter().flatten().cloned().collect()).collect()
}

fn drawing_regions(page: &Page, boxes: &[[f64; 4]]) -> Vec<[f64; 4]> {
    let outside = |o: &Shape| !boxes.iter().any(|b| inside(b, (o.x0 + o.x1) / 2.0, (o.top + o.bottom) / 2.0));
    let parts: Vec<[f64; 4]> = page.curves.iter().chain(page.lines.iter()).chain(page.rects.iter()).filter(|o| outside(o)).map(shape_box).collect();
    let mut seeds: Vec<[f64; 4]> = page.curves.iter().filter(|o| outside(o) && (o.x1 - o.x0).max(o.bottom - o.top) >= 15.0).map(shape_box).collect();
    seeds.extend(page.lines.iter().filter(|o| outside(o) && o.x1 - o.x0 >= 3.0 && o.bottom - o.top >= 3.0 && (o.x1 - o.x0).hypot(o.bottom - o.top) >= 15.0).map(shape_box));
    let union = |r: [f64; 4], b: [f64; 4]| [r[0].min(b[0]), r[1].min(b[1]), r[2].max(b[2]), r[3].max(b[3])];
    let mut regions: Vec<[f64; 4]> = vec![];
    for s in seeds {
        let mut r = s;
        for b in &parts {
            let h = b[3] - b[1];
            if b[2] - b[0] <= 1.5 && h >= 60.0 && b[3].min(r[3]) - b[1].max(r[1]) >= 0.5 * (r[3] - r[1])
                && (r[0] - b[2] <= (r[2] - r[0]) / 2.0 && b[0] - r[2] <= (r[2] - r[0]) / 2.0)
            {
                r = union(r, *b);
            }
        }
        let mut changed = true;
        while changed {
            changed = false;
            for b in &parts {
                if b[0] <= r[2] + 2.0 && b[2] >= r[0] - 2.0 && b[1] <= r[3] + 2.0 && b[3] >= r[1] - 2.0
                    && !(r[0] <= b[0] && b[2] <= r[2] && r[1] <= b[1] && b[3] <= r[3])
                {
                    r = union(r, *b);
                    changed = true;
                }
            }
        }
        match regions.iter_mut().find(|o| r[0] <= o[2] && r[2] >= o[0] && r[1] <= o[3] && r[3] >= o[1]) {
            Some(o) => *o = union(r, *o),
            None => regions.push(r),
        }
    }
    let part_of_a_figure = |r: &[f64; 4]| {
        boxes.iter().any(|b| {
            let w = r[2].min(b[2]) - r[0].max(b[0]);
            let h = r[3].min(b[3]) - r[1].max(b[1]);
            w > 0.0 && h > 0.0 && w * h >= 0.25 * ((r[2] - r[0]) * (r[3] - r[1])).min((b[2] - b[0]) * (b[3] - b[1]))
        })
    };
    regions.into_iter().filter(|r| r[2] - r[0] >= 30.0 && r[3] - r[1] >= 30.0 && !part_of_a_figure(r)).collect()
}

struct Drawing {
    bbox: [f64; 4],
    text: String,
}

fn drawing_labels(mut atoms: Vec<At>, regions: &[[f64; 4]], body: f64) -> (Vec<At>, Vec<Drawing>) {
    let mut drawings = vec![];
    for r in regions {
        let pad = [r[0] - 1.5 * body, r[1] - 1.2 * body, r[2] + 1.5 * body, r[3] + 1.2 * body];
        let ins: Vec<At> = atoms.iter().filter(|a| pad[0] <= a.cx() && a.cx() <= pad[2] && pad[1] <= a.cy() && a.cy() <= pad[3]).cloned().collect();
        let rest = without(&atoms, &ins);
        let mut keep: HashSet<usize> = HashSet::new();
        for a in &ins {
            if rest.iter().any(|b| (b.base() - a.base()).abs() < 0.3 * body && (b.x0() - a.right()).max(a.x0() - b.right()) < 0.8 * body) {
                for c in &ins {
                    if (c.base() - a.base()).abs() < 0.3 * body {
                        keep.insert(c.id());
                    }
                }
            }
        }
        let labels: Vec<At> = ins.iter().filter(|a| !keep.contains(&a.id())).cloned().collect();
        let blank = |a: &At| a.ch_is("_") && a.text() == "_____";
        atoms.retain(|a| !(has(&labels, a) && blank(a)));
        let labels: Vec<At> = labels.into_iter().filter(|a| !blank(a)).collect();
        if labels.iter().filter(|a| a.cls() == 'L').count() > 120 {
            continue;
        }
        let said: Vec<String> = if labels.is_empty() { vec![] } else { cluster(&labels, body).iter().map(|row| py_strip(&row_markdown(&attach_scripts(row), body, None)).to_string()).collect() };
        let note = if said.is_empty() {
            DRAWING_NOTE.to_string()
        } else {
            format!("{DRAWING_NOTE} Labels in it, as printed: {}.", said.iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join("; "))
        };
        drawings.push(Drawing { bbox: pad, text: format!("*{note}*") });
        atoms = without(&atoms, &labels);
    }
    (atoms, drawings)
}

/// A graph or picture on the page: its box and the line to put in its place.
#[derive(Clone, Debug)]
pub struct Figure {
    pub bbox: [f64; 4],
    pub marker: String,
    /// Boxes of the page's own sentences inside bbox, which stay text.
    pub keep: Vec<[f64; 4]>,
    /// Where the figure itself starts, if below the top of bbox.
    pub top: Option<f64>,
    /// What the figure itself covers inside bbox, when that is known: other text there stays text.
    pub covers: Option<Vec<[f64; 4]>>,
}

#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub markdown: String,
    /// (figure number, line), in the order the figures were placed.
    pub figure_lines: Vec<(usize, usize)>,
    pub notes: Vec<(usize, String)>,
    pub chars: usize,
    pub equations: Vec<Equation>,
}

/// `re.search(r'(?<!\$)\$[^$]*(?:[-+=<>]|\\(?:cdot|times|le|ge|ne|pm|to|approx|in))\s*\$$', s)`
fn inline_break(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    if c.last() != Some(&'$') {
        return false;
    }
    let end = c.len() - 1;
    let Some(p) = c[..end].iter().rposition(|&x| x == '$') else { return false };
    if p > 0 && c[p - 1] == '$' {
        return false;
    }
    let content: String = c[p + 1..end].iter().collect();
    let content = content.trim_end_matches(py_isspace);
    content.ends_with(['-', '+', '=', '<', '>'])
        || ["cdot", "times", "le", "ge", "ne", "pm", "to", "approx", "in"].iter().any(|w| content.ends_with(&format!("\\{w}")))
}

enum Entry {
    Row(Vec<At>),
    Table(Vec<String>),
    Figure(usize),
    Drawing(String),
}

/// Items set side by side ("i. 10      iii. 1" over "ii. 17      iv. -15") are read across the
/// page row by row, so their labels come out as i, iii, ii, iv; and a taller item (a fraction)
/// sits a little higher on its row than the item beside it, so even (c) before (a). Here a run of
/// items whose labels are all of one kind (roman numerals, letters, ...) that stands in two or
/// more columns is put back in its labels' order. A wrapped line indented under an item goes
/// with it. A run already in order, in one column, or with a label twice is left as it is.
fn in_label_order(entries: &mut Vec<(f64, Entry)>, body: f64) {
    let info: Vec<Option<(Vec<(char, usize)>, f64)>> = entries
        .iter()
        .map(|(_, e)| match e {
            Entry::Row(part) => {
                let first = texts(&words_of(part, body)[0]);
                let x0 = fmin(part.iter().map(At::x0));
                Some((if is_label(&first) { label_ranks(&first) } else { vec![] }, x0))
            }
            _ => None,
        })
        .collect();
    let labelled = |i: usize| info[i].as_ref().is_some_and(|(r, _)| !r.is_empty());
    // groups: (first entry, entry after the last) of an item and its indented wrapped lines
    let mut i = 0;
    while i < entries.len() {
        if !labelled(i) {
            i += 1;
            continue;
        }
        let mut groups: Vec<(usize, usize)> = vec![];
        let mut kinds: Vec<char> = info[i].as_ref().unwrap().0.iter().map(|r| r.0).collect();
        let mut j = i;
        while j < entries.len() && labelled(j) {
            let here: Vec<char> = info[j].as_ref().unwrap().0.iter().map(|r| r.0).collect();
            let both: Vec<char> = kinds.iter().copied().filter(|k| here.contains(k)).collect();
            if both.is_empty() {
                break;
            }
            kinds = both;
            let x0 = info[j].as_ref().unwrap().1;
            let mut end = j + 1;
            while end < entries.len() && !labelled(end) && info[end].as_ref().is_some_and(|(_, x)| *x > x0 + 0.5 * body) {
                end += 1;
            }
            groups.push((j, end));
            j = end;
        }
        let next = j.max(i + 1);
        // roman numerals before letters: "(i) (ii) (iii)" are numbered, not lettered
        let kind = ['i', '1', 'A', 'a'].into_iter().find(|k| kinds.contains(k));
        if let (Some(kind), true) = (kind, groups.len() >= 2) {
            let rank = |g: &(usize, usize)| info[g.0].as_ref().unwrap().0.iter().find(|r| r.0 == kind).map(|r| r.1).unwrap_or(0);
            let ranks: Vec<usize> = groups.iter().map(rank).collect();
            let mut sorted = ranks.clone();
            sorted.sort();
            sorted.dedup();
            let xs: Vec<f64> = groups.iter().map(|g| info[g.0].as_ref().unwrap().1).collect();
            let columns = fmax(xs.iter().copied()) - fmin(xs.iter().copied()) > 3.0 * body;
            if columns && sorted.len() == ranks.len() && sorted != ranks {
                let (start, stop) = (groups[0].0, groups.last().unwrap().1);
                let mut order = groups.clone();
                order.sort_by_key(rank);
                let mut taken: Vec<Option<(f64, Entry)>> = entries.drain(start..stop).map(Some).collect();
                let mut back = vec![];
                for (a, b) in order {
                    for k in a..b {
                        back.push(taken[k - start].take().unwrap());
                    }
                }
                entries.splice(start..start, back);
            }
        }
        i = next;
    }
}

/// A letter and the accent printed over it as one letter: "o" with "ˆ" above is "ô".
fn accented(letter: &str, accent: &str) -> Option<&'static str> {
    const TABLE: &[(&str, &str, &str)] = &[
        ("a", "ˆ", "â"), ("e", "ˆ", "ê"), ("i", "ˆ", "î"), ("ı", "ˆ", "î"), ("o", "ˆ", "ô"), ("u", "ˆ", "û"),
        ("a", "´", "á"), ("e", "´", "é"), ("i", "´", "í"), ("ı", "´", "í"), ("o", "´", "ó"), ("u", "´", "ú"),
        ("a", "`", "à"), ("e", "`", "è"), ("i", "`", "ì"), ("ı", "`", "ì"), ("o", "`", "ò"), ("u", "`", "ù"),
        ("a", "¨", "ä"), ("e", "¨", "ë"), ("i", "¨", "ï"), ("ı", "¨", "ï"), ("o", "¨", "ö"), ("u", "¨", "ü"),
        ("a", "˜", "ã"), ("n", "˜", "ñ"), ("o", "˜", "õ"), ("c", "¸", "ç"),
        ("E", "´", "É"), ("E", "`", "È"), ("O", "¨", "Ö"), ("U", "¨", "Ü"), ("A", "¨", "Ä"),
    ];
    TABLE.iter().find(|(l, a, _)| *l == letter && *a == accent).map(|(_, _, c)| *c)
}

/// An accent printed as its own character over (or, ¸, under) a letter joins that letter. A
/// letter inside a word (text letters touching it on both sides, as in "L'H\^opital" typed with a
/// maths o) becomes the accented text letter; a maths letter on its own gets the accent as maths
/// (`\hat{i}`), so it is spoken "i hat".
fn join_accents(atoms: Vec<At>) -> Vec<At> {
    let mut gone: Vec<At> = vec![];
    for acc in &atoms {
        if acc.cls() == 'm' || !acc.ch_in("ˆ´`¨˜¸ˇ") || clen(&acc.ch()) != 1 {
            continue;
        }
        let cx = acc.cx();
        let letter = atoms.iter().find(|l| {
            matches!(l.cls(), 'L' | 'm') && clen(&l.ch()) == 1 && l.ch().chars().all(|c| c.is_alphabetic()) && !l.is(acc) && !has(&gone, l)
                && l.x0() - 0.5 <= cx && cx <= l.x1() + 0.5 && (acc.cy() - l.cy()).abs() <= l.size()
        });
        let Some(l) = letter else { continue };
        let touching = |left: bool| {
            atoms.iter().any(|o| o.cls() == 'L' && !o.is(l) && (o.base() - l.base()).abs() < 1.5 && if left { (o.x1() - l.x0()).abs() < 1.0 } else { (o.x0() - l.x1()).abs() < 1.0 })
        };
        let in_word = l.cls() == 'L' || (touching(true) && touching(false));
        if in_word {
            let Some(c) = accented(&l.ch(), &acc.ch()) else { continue };
            l.set(|d| {
                d.ch = c.into();
                d.text = c.into();
                d.tex = c.into();
                d.cls = 'L';
            });
        } else {
            let cmd = match acc.ch().as_str() {
                "ˆ" => "hat",
                "´" => "acute",
                "`" => "grave",
                "¨" => "ddot",
                "˜" => "tilde",
                "ˇ" => "check",
                _ => continue,
            };
            let tex = format!("\\{cmd}{{{}}}", l.tex());
            l.set(|d| d.tex = tex);
        }
        gone.push(acc.clone());
    }
    without(&atoms, &gone)
}

/// Reads a page. Panics where the Python raised; `read_page` turns that into an error.
fn read_page_inner(page: &Page, figures: &[Figure]) -> Reading {
    let mut notes_raw: Vec<(f64, String)> = vec![];
    let mut equations: Vec<(usize, Equation)> = vec![];
    let boxes: Vec<[f64; 4]> = figures.iter().map(|f| f.bbox).collect();
    let mut atoms: Vec<At> = vec![];
    let mut seen: HashSet<(String, u64, u64)> = HashSet::new();
    for c in &page.chars {
        if !c.upright || (py_strip(&c.text).is_empty() && !(c.text == " " && c.fontname.to_uppercase().contains("CMEX"))) {
            continue;
        }
        // (Python's tuple key: -0.0 and 0.0 are the same number.)
        let key = (c.text.clone(), (round1(c.x0) + 0.0).to_bits(), (round1(c.top) + 0.0).to_bits());
        if !seen.insert(key) {
            continue;
        }
        let mut local = vec![];
        let a = glyph(c, &c.text, &mut local);
        let (cx, cy) = (a.cx(), a.cy());
        let of = |f: &Figure| match &f.covers {
            Some(c) => c.iter().any(|b| inside(b, cx, cy)),
            None => inside(&f.bbox, cx, cy),
        };
        if figures.iter().any(|f| of(f) && !f.keep.iter().any(|k| inside(k, cx, cy))) {
            continue;
        }
        for n in local {
            notes_raw.push((a.base(), n));
        }
        atoms.push(a);
    }
    if atoms.is_empty() && figures.is_empty() {
        return Reading::default();
    }
    let body = if atoms.is_empty() { 10.0 } else { mode_size(&atoms) };
    let atoms = join_pieces(not_signs(join_accents(atoms)));
    let (rules, verticals) = rules_of(page, &boxes);
    let mut brace_notes = vec![];
    let (mut atoms, tableish, spare) = build_pieces(atoms, &rules, &verticals, body, &mut brace_notes);
    let extra = blanks(&spare, &atoms, body);
    atoms.extend(extra);
    let (atoms, drawings) = drawing_labels(atoms, &drawing_regions(page, &boxes), body);
    let tableish: Vec<Rule> = tableish.into_iter().filter(|r| !drawings.iter().any(|d| inside(&d.bbox, (r.x0 + r.x1) / 2.0, r.y))).collect();
    let (atoms, tables) = tables(atoms, &tableish, &verticals, body);
    let rows = cluster(&atoms, body);
    drawn_bullets(&rows, body, &mut notes_raw);

    let left = if rows.is_empty() { 0.0 } else { fmin(rows.iter().map(|r| fmin(r.iter().map(At::x0)))) };
    let mut entries: Vec<(f64, Entry)> = vec![];
    for row in &rows {
        let items = attach_scripts(row);
        for part in split_side_by_side(&items, body) {
            if part.is_empty() {
                continue;
            }
            let grounded: Vec<f64> = part.iter().filter(|a| !a.floating()).map(At::base).collect();
            let base = if grounded.is_empty() { part[0].base() } else { median(grounded) };
            entries.push((base, Entry::Row(part)));
        }
    }
    for (top, lines) in tables {
        entries.push((top, Entry::Table(lines)));
    }
    for (n, f) in figures.iter().enumerate() {
        entries.push((f.top.unwrap_or(f.bbox[1]), Entry::Figure(n)));
    }
    for d in drawings {
        entries.push((d.bbox[1], Entry::Drawing(d.text)));
    }
    entries.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    in_label_order(&mut entries, body);

    struct Prev {
        kind: &'static str,
        y: f64,
        left: f64,
        ends: bool,
    }
    let mut lines: Vec<String> = vec![];
    let mut figure_lines: Vec<(usize, usize)> = vec![];
    let mut notes: Vec<(usize, String)> = vec![];
    let mut prev: Option<Prev> = None;
    let mut waiting: Vec<usize> = vec![];
    let mut last_choice: Option<(char, usize)> = None;
    fn blank(lines: &mut Vec<String>) {
        if lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(String::new());
        }
    }
    let place_figures = |lines: &mut Vec<String>, figure_lines: &mut Vec<(usize, usize)>, waiting: &mut Vec<usize>, prev: &mut Option<Prev>| {
        for &n in waiting.iter() {
            blank(lines);
            match figure_lines.iter_mut().find(|(k, _)| *k == n) {
                Some(e) => e.1 = lines.len(),
                None => figure_lines.push((n, lines.len())),
            }
            lines.push(figures[n].marker.clone());
            blank(lines);
            *prev = None;
        }
        waiting.clear();
    };
    for (y, entry) in entries {
        let part = match entry {
            Entry::Figure(n) => {
                waiting.push(n);
                continue;
            }
            Entry::Drawing(text) => {
                place_figures(&mut lines, &mut figure_lines, &mut waiting, &mut prev);
                blank(&mut lines);
                lines.push(text);
                blank(&mut lines);
                prev = None;
                continue;
            }
            Entry::Table(t) => {
                place_figures(&mut lines, &mut figure_lines, &mut waiting, &mut prev);
                blank(&mut lines);
                lines.extend(t);
                blank(&mut lines);
                prev = None;
                continue;
            }
            Entry::Row(part) => part,
        };
        let size = fmax(part.iter().map(At::size));
        let segs = segments(&part, body, false);
        let all_math = segs.iter().all(|(k, _)| *k == 'M');
        let mut inline: Vec<Equation> = vec![];
        let text = row_markdown(&part, body, Some(&mut inline));
        if py_strip(&text).is_empty() {
            continue;
        }
        let x0 = fmin(part.iter().map(At::x0));
        let first = texts(&words_of(&part, body)[0]);
        let line_notes: Vec<String> = notes_raw.iter().filter(|(b, _)| (b - y).abs() < 2.0 * body).map(|(_, n)| n.clone()).collect();
        let x1 = fmax(part.iter().map(At::right));
        let width = page.width;
        let centred = width != 0.0 && ((x0 + x1) / 2.0 - width / 2.0).abs() < body && x1 - x0 > width / 3.0;
        let after_sentence = prev.as_ref().is_none_or(|p| p.kind != "text" || p.ends);
        let lead = first_min(&part, At::x0).unwrap();
        let item = lead.ch_is("•") && lead.cls() == 'n' && part.len() > 1;
        let out: String;
        let kind_now: &'static str;
        let heading_words = || {
            let words: Vec<&At> = part.iter().filter(|a| a.cls() == 'L').collect();
            words.len() >= 3 && words.iter().all(|a| a.size() >= 1.3 * body)
        };
        if !item && ((all_math && (x0 > left + 15.0 || (centred && after_sentence))) || (segs.first().is_some_and(|s| s.0 == 'M') && x0 > left + 3.0 * body)) {
            let tex = row_markdown_math(&part, body);
            inline = vec![Equation { latex: tex.clone(), display: true, size: body, bbox: extent(&part), span: (2, 2 + clen(&tex)) }];
            out = format!("$${tex}$$");
            kind_now = "display";
        } else if size >= 1.3 * body && (!segs.iter().any(|(k, _)| *k == 'M') || heading_words()) {
            out = format!("{}{}", if size >= 1.6 * body { "# " } else { "## " }, text.replace("**", ""));
            kind_now = "heading";
            inline = vec![];
        } else {
            out = text;
            kind_now = "text";
        }
        let gap = prev.as_ref().map_or(0.0, |p| y - p.y);
        // A choice's label ("ii.", "B.") starts its own line only in sequence: the first of a list
        // or the one after the last. A sentence wrapped before "x." or "v." stays one sentence.
        let choice = (!is_plain_label(&first) && is_choice_label(&first))
            .then(|| label_ranks(&first).into_iter().find(|(k, r)| matches!(k, 'i' | 'A') && (*r == 1 || last_choice == Some((*k, r - 1)))))
            .flatten();
        let new_paragraph = kind_now != "text" || prev.as_ref().is_none_or(|p| p.kind != "text") || is_plain_label(&first) || choice.is_some() || first.starts_with('•')
            || gap > 3.0 * body || prev.as_ref().is_some_and(|p| (gap > 1.65 * body && p.ends) || (x0 > p.left + 0.9 * body && p.ends));
        if new_paragraph {
            last_choice = choice;
        }
        let line_number;
        let offset;
        if new_paragraph {
            place_figures(&mut lines, &mut figure_lines, &mut waiting, &mut prev);
            blank(&mut lines);
            line_number = lines.len();
            offset = 0;
            lines.push(out.clone());
            if kind_now != "text" {
                blank(&mut lines);
            }
        } else {
            line_number = lines.len() - 1;
            let last = lines.last().unwrap().clone();
            let lc: Vec<char> = last.chars().collect();
            let hyphen = lc.len() >= 2 && lc[lc.len() - 1] == '-' && lc[lc.len() - 2].is_ascii_lowercase();
            if hyphen && out.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
                offset = lc.len() - 1;
                let head: String = lc[..lc.len() - 1].iter().collect();
                *lines.last_mut().unwrap() = head + &out;
            } else if inline_break(&last) && out.starts_with('$') && !out.starts_with("$$") {
                let head: String = lc[..lc.len() - 1].iter().collect();
                let prefix = format!("{} ", py_rstrip(&head));
                offset = clen(&prefix) - 1;
                *lines.last_mut().unwrap() = prefix + &out[1..];
            } else {
                offset = lc.len() + 1;
                lines.last_mut().unwrap().push(' ');
                lines.last_mut().unwrap().push_str(&out);
            }
        }
        for mut e in inline {
            e.span = (offset + e.span.0, offset + e.span.1);
            equations.push((line_number, e));
        }
        if !line_notes.is_empty() {
            let mut u: Vec<String> = line_notes.into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            u.sort();
            notes.push((lines.len() - 1, u.join("; ")));
        }
        let left_now = if new_paragraph { x0 } else { prev.as_ref().unwrap().left };
        prev = Some(Prev { kind: kind_now, y, left: left_now, ends: out.trim_end_matches('*').ends_with(['.', ':', '?', '!']) });
    }
    place_figures(&mut lines, &mut figure_lines, &mut waiting, &mut prev);
    for n in brace_notes {
        notes.push((lines.len().saturating_sub(1), n));
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let mut starts = vec![0usize];
    for line in &lines {
        starts.push(starts.last().unwrap() + clen(line) + 1);
    }
    let equations = equations.into_iter().map(|(n, mut e)| {
        e.span = (starts[n] + e.span.0, starts[n] + e.span.1);
        e
    }).collect();
    Reading { markdown: lines.join("\n"), figure_lines, notes, chars: page.chars.len(), equations }
}

fn row_markdown_math(items: &[At], body: f64) -> String {
    let mut out = vec![];
    for (kind, pieces) in segments(items, body, true) {
        out.push(if kind == 'M' { math_run_tex(&pieces) } else { format!("\\text{{ {} }}", text_run(&pieces, true)) });
    }
    py_strip(&join_tex(&out)).to_string()
}

/// Reads a page of a LaTeX-made PDF into Markdown + LaTeX, or the error that stopped it.
pub fn read_page(page: &Page, figures: &[Figure]) -> Result<Reading, String> {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| read_page_inner(page, figures)));
    result.map_err(|e| {
        let why = e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown".into());
        format!("The page could not be read: {why}")
    })
}

impl Reading {
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::json;
        let mut fl = serde_json::Map::new();
        for (n, line) in &self.figure_lines {
            fl.insert(n.to_string(), json!(line));
        }
        json!({
            "markdown": self.markdown,
            "figure_lines": fl,
            "notes": self.notes.iter().map(|(l, n)| json!([l, n])).collect::<Vec<_>>(),
            "chars": self.chars,
            "equations": self.equations.iter().map(|e| json!({
                "latex": e.latex, "display": e.display, "size": e.size, "box": e.bbox, "span": [e.span.0, e.span.1]
            })).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_like_python() {
        let got: Vec<f64> = [0.25, 0.35, 0.75, 2.5, 10.25, 9.95, 7.05].iter().map(|&x| round1(x)).collect();
        assert_eq!(got, vec![0.2, 0.3, 0.8, 2.5, 10.2, 9.9, 7.0]);
    }

    #[test]
    fn text_rules_like_the_regular_expressions() {
        assert!(is_label("1.") && is_label("(a)") && is_label("(12)") && is_label("b)") && !is_label("1234.") && !is_label("(AB)"));
        // a multiple choice's labels
        assert!(is_label("iii.") && is_label("xii.") && is_label("A.") && is_label("(C)") && !is_label("xiii.") && !is_label("ab.") && !is_label("i.e."));
        assert_eq!(label_ranks("iv."), vec![('i', 4)]);
        assert_eq!(label_ranks("(c)"), vec![('a', 3)]);
        assert_eq!(label_ranks("(ii)"), vec![('i', 2)]);
        assert_eq!(label_ranks("(i)"), vec![('i', 1), ('a', 9)]);
        assert_eq!(label_ranks("12."), vec![('1', 12)]);
        assert_eq!(accented("o", "ˆ"), Some("ô"));
        assert_eq!(accented("e", "´"), Some("é"));
        assert_eq!(accented("x", "ˆ"), None);
        assert!(is_problem_label("12.") && !is_problem_label("(1)"));
        assert_eq!(cdots("a\\cdot \\cdot\\cdot b"), "a\\cdots b");
        assert_eq!(cdots("\\cdot\\cdot\\cdots"), "\\cdot\\cdot\\cdots");
        assert_eq!(slanted("x^{\\pi} / _{2}"), "x\\tfrac{\\pi}{2}");
        assert!(inline_break("so $x + 1 =$") && inline_break("a $b \\le $") && !inline_break("$$x =$$") && !inline_break("$\\min$"));
        assert_eq!(join_tex(&["\\pi".into(), "x".into(), "\\cdot".into(), "2".into()]), "\\pi x\\cdot 2");
        assert!(bold_font("CMBX10") && bold_font("CMB10") && !bold_font("CMBSY10") && bold_font("Times-Bold"));
    }
}

/// One character as the reader names it (pdf_text_reader._glyph), for the typeset check:
/// (tex, x0, x1, baseline, size, top, bottom).
pub(crate) fn glyph_marks(c: &Char) -> (String, f64, f64, f64, f64, f64, f64) {
    let a = glyph(c, &c.text, &mut vec![]);
    let d = a.0.borrow();
    (d.tex.clone(), d.x0, d.x1, d.base, d.size, d.top, d.bottom)
}
