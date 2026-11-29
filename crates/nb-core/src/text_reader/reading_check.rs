//! Checking what the PDF reader read, by typesetting it again with Tectonic: a port of 0.8.2.2's
//! reading_check.py. Each equation found on a page is typeset (as a display and in a sentence,
//! its brackets at the page's sizes) and compared with the page: the same characters, in the same
//! order, raised or lowered by the same amount, every fraction bar and root over the same
//! characters. One that differs is tried again as the readings near it (an exponent read as a
//! subscript, a root or fraction reaching one character more or less, a root's index); one is
//! kept only if it matches the page exactly. Nothing is guessed.
//! Test: compare/test_typeset_check.py, against reading_check.py on the course pages.
use super::reader::{Equation, glyph_marks};
use super::tables::{FUNCTIONS, SYMBOLS};
use crate::plumb::{Document, Page};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TYPESET_TIMEOUT: Duration = Duration::from_secs(45);
const TIMED_OUT: &str = "Tectonic timed out";

/// (name, x0, x1, baseline, size, tall): a character as the reader names it; tall is how tall a
/// big-symbol glyph is drawn, in ems (which size of bracket), else 0.
type G = (String, f64, f64, f64, f64, f64);
/// (x0, x1, y): a fraction bar or a root's rule.
type R = (f64, f64, f64);
type Marks = (Vec<G>, Vec<R>);

fn round_to(v: f64, places: usize) -> f64 {
    format!("{v:.places$}").parse().unwrap_or(v)
}
fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}
fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

// ---------- Tectonic ----------

/// Tectonic: TECTONIC, else tools/tectonic/tectonic.exe beside the program (or its folder's
/// parent, as 0.8.2.2 looks beside the notebook folder), else on the PATH. None: no check.
pub fn find_tectonic() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = vec![];
    if let Some(p) = std::env::var_os("TECTONIC") {
        c.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            c.push(dir.join("tools").join("tectonic").join("tectonic.exe"));
            c.push(dir.join("tectonic.exe"));
            if let Some(up) = dir.parent() {
                c.push(up.join("tools").join("tectonic").join("tectonic.exe"));
            }
        }
    }
    // While developing: graphing/tools/tectonic, beside rust-notebook.
    #[cfg(debug_assertions)] // the developer's copy; never in a release build
    c.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tools/tectonic/tectonic.exe"));
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            c.push(d.join("tectonic.exe"));
        }
    }
    c.into_iter().find(|p| p.is_file())
}

fn cache_dir() -> PathBuf {
    std::env::temp_dir().join("math-notebook-retypeset-untrusted")
}

/// typeset: the PDF of a whole .tex document (cached by its text, in the same cache as 0.8.2.2),
/// or the error.
fn typeset(tex: &str, timeout: Duration) -> Result<PathBuf, String> {
    let key: String = hex::encode(Sha256::digest(tex.as_bytes()))[..20].to_string();
    let cache = cache_dir();
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let pdf = cache.join(format!("{key}.pdf"));
    if pdf.exists() {
        return Ok(pdf);
    }
    let tectonic = find_tectonic().ok_or("Tectonic is not installed")?;
    // Two pages can ask for the same output: only a completed PDF goes into the shared cache.
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let folder = cache.join(format!("tmp-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let result = (|| {
        let src = folder.join(format!("{key}.tex"));
        std::fs::write(&src, tex).map_err(|e| e.to_string())?;
        let mut cmd = std::process::Command::new(&tectonic);
        cmd.args(["--untrusted", "--chatter", "minimal", "--outdir"]).arg(&folder).arg(&src).current_dir(&folder)
            .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // no console window
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let start = Instant::now();
        loop {
            if child.try_wait().map_err(|e| e.to_string())?.is_some() {
                break;
            }
            if start.elapsed() >= timeout {
                let _ = child.kill();
                let _ = child.wait();
                return Err(TIMED_OUT.to_string());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let output = src.with_extension("pdf");
        if !out.status.success() || !output.exists() {
            let text = if out.stderr.is_empty() { out.stdout } else { out.stderr };
            let text = String::from_utf8_lossy(&text).trim().to_string();
            let chars: Vec<char> = text.chars().collect();
            return Err(chars[chars.len().saturating_sub(600)..].iter().collect());
        }
        if std::fs::rename(&output, &pdf).is_err() && !pdf.exists() {
            return Err("the typeset page could not be kept".into());
        }
        Ok(pdf.clone())
    })();
    let _ = std::fs::remove_dir_all(&folder);
    result
}

// ---------- what a part of a page shows ----------

/// marks: the characters and rules of a page (or of a box on it), in the order their LaTeX is
/// written; only fraction bars and roots' rules.
fn marks(page: &Page, bx: Option<[f64; 4]>) -> Marks {
    let margin = 1.5;
    let mut rules: Vec<R> = vec![];
    for r in page.rects.iter().chain(page.lines.iter()) {
        let (w, h) = (r.x1 - r.x0, r.bottom - r.top);
        let y = (r.top + r.bottom) / 2.0;
        let inside = bx.is_none_or(|b| b[0] - margin <= (r.x0 + r.x1) / 2.0 && (r.x0 + r.x1) / 2.0 <= b[2] + margin && b[1] - margin <= y && y <= b[3] + margin);
        if h <= 1.5 && w >= 2.0 && inside {
            rules.push((r.x0, r.x1, y));
        }
    }
    let mut glyphs: Vec<G> = vec![];
    for c in &page.chars {
        let blank = c.text.trim_matches(py_isspace).is_empty();
        let cmex = c.fontname.to_uppercase().contains("CMEX");
        if !c.upright || (blank && !(c.text == " " && cmex)) {
            continue;
        }
        let (tex, x0, x1, base, size, top, bottom) = glyph_marks(c);
        if let Some(b) = bx {
            let cx = (x0 + x1) / 2.0;
            if !(b[0] - 0.3 <= cx && cx <= b[2] + 0.3) {
                continue;
            }
            let mid = (top + bottom) / 2.0;
            let middle = b[1] - margin <= mid && mid <= b[3] + margin;
            if !middle && !(tex == "\\surd" && top < b[3] && bottom > b[1] - margin && rules.iter().any(|r| (r.0 - x1).abs() < 3.0)) {
                continue;
            }
        }
        let tall = if cmex { round_to((bottom - top) / size, 2) } else { 0.0 };
        glyphs.push((tex, x0, x1, base, size, tall));
    }
    if !glyphs.is_empty() {
        let left = glyphs.iter().map(|g| g.1).fold(f64::INFINITY, f64::min);
        let right = glyphs.iter().map(|g| g.2).fold(f64::NEG_INFINITY, f64::max);
        rules.retain(|r| !(r.0 < left - 1.5 && r.1 > right + 1.5));
    }
    let mut rr: Vec<R> = rules.iter().map(|r| (round_to(r.0, 1), round_to(r.1, 1), round_to(r.2, 1))).collect();
    rr.sort_by(|a, b| a.partial_cmp(b).unwrap());
    rr.dedup();
    // Duplicates (a character drawn twice for boldness) count once.
    let mut uniq: Vec<G> = vec![];
    for g in glyphs {
        if !uniq.contains(&g) {
            uniq.push(g);
        }
    }
    uniq.sort_by(|a, b| (round_to(a.1, 1), a.3).partial_cmp(&(round_to(b.1, 1), b.3)).unwrap());
    let glyphs = one_symbol(uniq);
    let rules: Vec<R> = rr.into_iter().filter(|r| {
        let over: Vec<&G> = glyphs.iter().filter(|g| r.0 - 0.8 <= (g.1 + g.2) / 2.0 && (g.1 + g.2) / 2.0 <= r.1 + 0.8).collect();
        let root = glyphs.iter().any(|g| g.0 == "\\surd" && (g.2 - r.0).abs() < 3.0);
        root || (over.iter().any(|g| 0.0 < r.2 - g.3 && r.2 - g.3 < 2.2 * g.4) && over.iter().any(|g| 0.0 < g.3 - r.2 && g.3 - r.2 < 2.6 * g.4))
    }).collect();
    (reading_order(&glyphs, &rules), rules)
}

const BRACKET_NAMES: [(&str, &str); 8] = [("(", "l"), ("[", "l"), ("\\{", "l"), (")", "r"), ("]", "r"), ("\\}", "r"), ("|", ""), ("\\|", "")];
fn bracket_side(name: &str) -> Option<&'static str> {
    BRACKET_NAMES.iter().find(|(k, _)| *k == name).map(|(_, v)| *v)
}

/// _one_symbol: what is drawn in pieces as one symbol (a tall brace, a stacked bracket, a
/// slashed = as \ne or \not=).
fn one_symbol(glyphs: Vec<G>) -> Vec<G> {
    let mut out: Vec<G> = vec![];
    for g in glyphs {
        let name = if "⎧⎨⎩⎪".contains(g.0.as_str()) { "\\{".to_string() } else if "⎫⎬⎭".contains(g.0.as_str()) { "\\}".to_string() } else { g.0.clone() };
        if let Some(last) = out.last_mut() {
            if name == last.0 && bracket_side(&name).is_some() && g.5 != 0.0 && last.5 != 0.0 && (g.1 - last.1).abs() < 1.0 {
                *last = (name, last.1, last.2.max(g.2), last.3.min(g.3), last.4, last.5 + g.5);
                continue;
            }
        }
        out.push((name, g.1, g.2, g.3, g.4, g.5));
    }
    const SLASH: &str = "\u{338}";
    let slashes: Vec<G> = out.iter().filter(|g| g.0 == SLASH).cloned().collect();
    for s in slashes {
        let mut best: Option<usize> = None;
        for (i, g) in out.iter().enumerate() {
            if g.0 != SLASH && (g.3 - s.3).abs() < 2.0 && s.1 - 2.0 <= g.1 && g.1 <= s.1 + 6.0 && best.is_none_or(|b| (g.1 - s.1).abs() < (out[b].1 - s.1).abs()) {
                best = Some(i);
            }
        }
        if let Some(i) = best {
            let p = out[i].clone();
            let at = out.iter().position(|g| *g == p).unwrap();
            out[at] = (format!("\\not{}", p.0), p.1, p.2, p.3, p.4, p.5);
        }
    }
    out.into_iter().filter(|g| g.0 != SLASH).collect()
}

fn cx(g: &G) -> f64 {
    (g.1 + g.2) / 2.0
}

/// _reading_order: left to right, a fraction's top before its bottom, a piecewise function's rows
/// top to bottom.
fn reading_order(glyphs: &[G], rules: &[R]) -> Vec<G> {
    fn covered(gs: &[G], r: &R) -> Vec<G> {
        gs.iter().filter(|g| r.0 - 0.8 <= cx(g) && cx(g) <= r.1 + 0.8 && (g.3 - r.2).abs() < 2.6 * g.4).cloned().collect()
    }
    fn order(gs: &[G], rs: &[R]) -> Vec<G> {
        let brace = gs.iter().find(|g| g.0 == "\\{" && g.5 >= 1.5 && !gs.iter().any(|h| h.0 == "\\}" && h.1 > g.1)).cloned();
        if let Some(brace) = brace {
            let (top, bottom) = (brace.3, brace.3 + brace.5 * brace.4);
            let rows_part: Vec<G> = gs.iter().filter(|g| g.1 > brace.1 && top - 0.5 * brace.4 <= g.3 && g.3 <= bottom + 0.5 * brace.4).cloned().collect();
            if !rows_part.is_empty() {
                let line_of = |g: &G| match rs.iter().find(|r| r.0 - 0.8 <= cx(g) && cx(g) <= r.1 + 0.8 && (g.3 - r.2).abs() < 1.6 * g.4) {
                    Some(bar) => bar.2,
                    None => g.3 - 0.25 * g.4,
                };
                let mut keyed = rows_part.clone();
                keyed.sort_by(|a, b| line_of(a).total_cmp(&line_of(b)));
                let mut rows: Vec<Vec<G>> = vec![];
                let mut last: Option<f64> = None;
                for g in keyed {
                    if last.is_none_or(|l| line_of(&g) - l > 1.2 * g.4) {
                        rows.push(vec![]);
                    }
                    last = Some(line_of(&g));
                    rows.last_mut().unwrap().push(g);
                }
                let left: Vec<G> = gs.iter().filter(|g| !rows_part.contains(g) && **g != brace && g.1 < brace.1).cloned().collect();
                let right: Vec<G> = gs.iter().filter(|g| !rows_part.contains(g) && **g != brace && !left.contains(g)).cloned().collect();
                let mut out = order(&left, rs);
                out.push(brace.clone());
                for row in &rows {
                    out.extend(order(row, rs));
                }
                out.extend(order(&right, rs));
                return out;
            }
        }
        let mut sorted_rules: Vec<(usize, R)> = rs.iter().copied().enumerate().collect();
        sorted_rules.sort_by(|a, b| (a.1.0 - a.1.1).total_cmp(&(b.1.0 - b.1.1)));
        for (ri, r) in sorted_rules {
            let inside = covered(gs, &r);
            let top: Vec<G> = inside.iter().filter(|g| g.3 < r.2).cloned().collect();
            let bottom: Vec<G> = inside.iter().filter(|g| g.3 >= r.2).cloned().collect();
            if top.is_empty() || bottom.is_empty() {
                continue;
            }
            let rest: Vec<R> = rs.iter().enumerate().filter(|(i, _)| *i != ri).map(|(_, o)| *o).collect();
            let left: Vec<G> = gs.iter().filter(|g| !inside.contains(g) && cx(g) < r.0).cloned().collect();
            let right: Vec<G> = gs.iter().filter(|g| !inside.contains(g) && !left.contains(g)).cloned().collect();
            let mut out = order(&left, &rest);
            out.extend(order(&top, &rest));
            out.extend(order(&bottom, &rest));
            out.extend(order(&right, &rest));
            return out;
        }
        let mut out = gs.to_vec();
        out.sort_by(|a, b| (round_to(a.1, 1), a.3).partial_cmp(&(round_to(b.1, 1), b.3)).unwrap());
        out
    }
    order(glyphs, rules)
}

// ---------- difflib.SequenceMatcher (autojunk off), as Python's ----------

fn opcodes(a: &[&str], b: &[&str]) -> Vec<(&'static str, usize, usize, usize, usize)> {
    let mut b2j: std::collections::HashMap<&str, Vec<usize>> = Default::default();
    for (j, x) in b.iter().enumerate() {
        b2j.entry(x).or_default().push(j);
    }
    let longest = |alo: usize, ahi: usize, blo: usize, bhi: usize| -> (usize, usize, usize) {
        let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
        let mut j2len: std::collections::HashMap<usize, usize> = Default::default();
        for i in alo..ahi {
            let mut newj2len: std::collections::HashMap<usize, usize> = Default::default();
            if let Some(js) = b2j.get(a[i]) {
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = j.checked_sub(1).and_then(|p| j2len.get(&p)).copied().unwrap_or(0) + 1;
                    newj2len.insert(j, k);
                    if k > bestsize {
                        besti = i + 1 - k;
                        bestj = j + 1 - k;
                        bestsize = k;
                    }
                }
            }
            j2len = newj2len;
        }
        while besti > alo && bestj > blo && a[besti - 1] == b[bestj - 1] {
            besti -= 1;
            bestj -= 1;
            bestsize += 1;
        }
        while besti + bestsize < ahi && bestj + bestsize < bhi && a[besti + bestsize] == b[bestj + bestsize] {
            bestsize += 1;
        }
        (besti, bestj, bestsize)
    };
    let (la, lb) = (a.len(), b.len());
    let mut queue = vec![(0, la, 0, lb)];
    let mut blocks = vec![];
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = longest(alo, ahi, blo, bhi);
        if k > 0 {
            blocks.push((i, j, k));
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    blocks.sort();
    let mut merged: Vec<(usize, usize, usize)> = vec![];
    let (mut i1, mut j1, mut k1) = (0, 0, 0);
    for (i2, j2, k2) in blocks {
        if i1 + k1 == i2 && j1 + k1 == j2 {
            k1 += k2;
        } else {
            if k1 > 0 {
                merged.push((i1, j1, k1));
            }
            (i1, j1, k1) = (i2, j2, k2);
        }
    }
    if k1 > 0 {
        merged.push((i1, j1, k1));
    }
    merged.push((la, lb, 0));
    let (mut i, mut j) = (0, 0);
    let mut out = vec![];
    for (ai, bj, size) in merged {
        let tag = if i < ai && j < bj { "replace" } else if i < ai { "delete" } else if j < bj { "insert" } else { "" };
        if !tag.is_empty() {
            out.push((tag, i, ai, j, bj));
        }
        i = ai + size;
        j = bj + size;
        if size > 0 {
            out.push(("equal", ai, i, bj, j));
        }
    }
    out
}

/// differences: how many ways a part of the page and the typeset reading differ (0: the same).
fn differences(page: &Marks, read: &Marks) -> usize {
    let ((ga, ra), (gb, rb)) = (page, read);
    if ga.is_empty() {
        return 0;
    }
    let an: Vec<&str> = ga.iter().map(|g| g.0.as_str()).collect();
    let bn: Vec<&str> = gb.iter().map(|g| g.0.as_str()).collect();
    let mut pairs: Vec<(usize, usize)> = vec![];
    let mut why = 0usize;
    for (op, i1, i2, j1, j2) in opcodes(&an, &bn) {
        if op == "equal" {
            pairs.extend((i1..i2).zip(j1..j2));
        } else {
            why += 1;
        }
    }
    if pairs.is_empty() {
        return why.max(1);
    }
    let scale = median(pairs.iter().map(|&(i, j)| ga[i].4 / gb[j].4).collect());
    let shifts: Vec<f64> = pairs.iter().map(|&(i, j)| ga[i].3 - scale * gb[j].3).collect();
    for (n, &(i, j)) in pairs.iter().enumerate() {
        let (a, b) = (&ga[i], &gb[j]);
        let shift = median(shifts[n.saturating_sub(4)..(n + 5).min(shifts.len())].to_vec());
        if (shifts[n] - shift).abs() > 0.6f64.max(0.06 * a.4) || (a.4 - scale * b.4).abs() > 0.7 {
            why += 1;
        }
    }
    let to_b: std::collections::HashMap<usize, usize> = pairs.iter().copied().collect();
    let covered = |glyphs: &[G], r: &R| -> std::collections::BTreeSet<usize> {
        glyphs.iter().enumerate().filter(|(_, g)| r.0 - 0.8 <= cx(g) && cx(g) <= r.1 + 0.8 && (g.3 - r.2).abs() < 1.8 * g.4).map(|(k, _)| k).collect()
    };
    let b_sets: Vec<std::collections::BTreeSet<usize>> = rb.iter().map(|r| covered(gb, r)).collect();
    for r in ra {
        let want: std::collections::BTreeSet<usize> = covered(ga, r).into_iter().filter_map(|k| to_b.get(&k).copied()).collect();
        if !want.is_empty() && !b_sets.contains(&want) {
            why += 1;
        }
    }
    if ra.len() != rb.len() {
        why += 1;
    }
    why
}

// ---------- brackets at the page's sizes ----------

/// _bracket_tokens: (start, end, bracket) of each bracket in tex (in characters), leaving out the
/// [ ] of \sqrt[3].
fn bracket_tokens(tex: &[char]) -> Vec<(usize, usize, String)> {
    let mut out = vec![];
    let (mut k, mut index_depth) = (0usize, 0usize);
    let starts = |k: usize, s: &str| s.chars().enumerate().all(|(i, c)| tex.get(k + i) == Some(&c));
    while k < tex.len() {
        if starts(k, "\\sqrt[") {
            k += 6;
            index_depth += 1;
            continue;
        }
        if tex[k] == ']' && index_depth > 0 {
            index_depth -= 1;
            k += 1;
            continue;
        }
        if k + 1 < tex.len() && tex[k] == '\\' && ['{', '}', '|'].contains(&tex[k + 1]) {
            out.push((k, k + 2, format!("\\{}", tex[k + 1])));
            k += 2;
            continue;
        }
        if tex[k] == '\\' {
            // \\[A-Za-z]+|\\.
            let letters = tex[k + 1..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
            k += if letters > 0 { 1 + letters } else if k + 1 < tex.len() && tex[k + 1] != '\n' { 2 } else { 1 };
            continue;
        }
        if "()[]|".contains(tex[k]) {
            out.push((k, k + 1, tex[k].to_string()));
        }
        k += 1;
    }
    out
}

/// dress: tex with its brackets at the sizes the page has them, when the page's brackets and
/// the reading's are the same in number and kind.
fn dress(tex: &str, page_glyphs: &[G]) -> String {
    let mut page: Vec<(String, f64, f64)> = vec![];
    for g in page_glyphs {
        if bracket_side(&g.0).is_some() {
            if let Some(last) = page.last_mut() {
                if last.0 == g.0 && (last.1 - g.1).abs() < 1.0 && g.5 != 0.0 {
                    last.2 += g.5;
                    continue;
                }
            }
            page.push((g.0.clone(), g.1, g.5));
        }
    }
    let chars: Vec<char> = tex.chars().collect();
    let toks = bracket_tokens(&chars);
    if tex.contains("\\begin{cases}") {
        page.retain(|p| p.0 != "\\{");
    }
    if toks.len() != page.len() || toks.iter().zip(&page).any(|(t, p)| t.2 != p.0) {
        return tex.to_string();
    }
    let mut out = String::new();
    let mut last = 0;
    for ((start, end, br), (_, _, tall)) in toks.iter().zip(&page) {
        let before: String = chars[last..*start].iter().collect();
        out.push_str(&before);
        let head: String = chars[..*start].iter().collect();
        let trimmed = head.trim_end_matches(py_isspace);
        let after_lr = trimmed.ends_with("\\left") || trimmed.ends_with("\\right");
        if *tall != 0.0 && !after_lr {
            let size = if *tall < 1.5 { "\\big" } else if *tall < 2.1 { "\\Big" } else if *tall < 2.7 { "\\bigg" } else { "\\Bigg" };
            out.push_str(&format!("{size}{}{br}", bracket_side(br).unwrap()));
        } else {
            out.push_str(br);
        }
        last = *end;
    }
    out.extend(chars[last..].iter());
    out
}

// ---------- typesetting the readings of a page ----------

fn document(items: &[String], size: f64) -> String {
    let options = [(10.0, "10pt"), (10.95, "11pt"), (12.0, "12pt")];
    let mut option = options[0];
    for o in &options[1..] {
        if (o.0 - size).abs() < (option.0 - size).abs() {
            option = *o;
        }
    }
    let mut pages = vec![];
    for latex in items {
        pages.push(format!("\\[ {latex} \\]"));
        pages.push(format!("${latex}$"));
    }
    let body = pages.iter().map(|p| format!("\\noindent\n{p}")).collect::<Vec<_>>().join("\n\\newpage\n");
    format!("\\documentclass[{}]{{article}}\n\\usepackage{{amsmath,amssymb}}\n\\usepackage[paperwidth=150cm,paperheight=40cm,margin=2cm]{{geometry}}\n\\pagestyle{{empty}}\n\\begin{{document}}\n{body}\n\\end{{document}}\n", option.1)
}

fn math_commands() -> HashSet<String> {
    let mut s: HashSet<String> = FUNCTIONS.iter().map(|f| f.to_string()).collect();
    for (_, v) in SYMBOLS {
        if let Some(rest) = v.strip_prefix('\\') {
            s.insert(rest.to_string());
        }
    }
    for w in "frac dfrac tfrac sqrt text mathrm mathbf mathit mathbb mathcal operatorname left right middle overline underline hat bar vec dot ddot tilde widehat widetilde limits nolimits stackrel overset underset displaystyle textstyle scriptstyle quad qquad big Big bigg Bigg bigl bigr Bigl Bigr biggl biggr Biggl Biggr textbackslash textasciicircum textasciitilde".split_whitespace() {
        s.insert(w.to_string());
    }
    for c in "{}|%#&$_ ,;!: \\".chars() {
        s.insert(c.to_string());
    }
    s
}
const MATH_ENVIRONMENTS: [&str; 9] = ["cases", "matrix", "pmatrix", "bmatrix", "vmatrix", "Vmatrix", "smallmatrix", "aligned", "array"];

/// _math_only: only the mathematical commands the reader writes (TeX source is a program; the
/// --untrusted flag is a second guard).
fn math_only(tex: &str) -> bool {
    if tex.contains("^^") || tex.chars().any(|c| (c as u32) < 32 && !"\n\r\t".contains(c)) {
        return false;
    }
    let cmds = math_commands();
    let c: Vec<char> = tex.chars().collect();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '\\' {
            let letters = c[i + 1..].iter().take_while(|x| x.is_ascii_alphabetic()).count();
            let (command, len) = if letters > 0 {
                (c[i + 1..i + 1 + letters].iter().collect::<String>(), 1 + letters)
            } else if i + 1 < c.len() && c[i + 1] != '\n' && c[i + 1] != '\r' {
                (c[i + 1].to_string(), 2)
            } else {
                return false; // a lone backslash
            };
            if command == "begin" || command == "end" {
                let rest: String = c[i + len..].iter().collect();
                let r = rest.trim_start_matches(py_isspace);
                let Some(r) = r.strip_prefix('{') else { return false };
                let name: String = r.chars().take_while(|x| x.is_ascii_alphabetic()).collect();
                if name.is_empty() || !r[name.len()..].starts_with('}') || !MATH_ENVIRONMENTS.contains(&name.as_str()) {
                    return false;
                }
            } else if !cmds.contains(&command) {
                return false;
            }
            i += len;
        } else if "$%#".contains(ch) {
            return false;
        } else {
            i += 1;
        }
    }
    true
}

/// _typeset_all: for each reading, the marks of its two typeset pages, or None.
fn typeset_all(items: &[String], size: f64, deadline: Instant) -> Vec<Option<[Marks; 2]>> {
    if items.is_empty() {
        return vec![];
    }
    let eligible: Vec<usize> = (0..items.len()).filter(|&i| math_only(&items[i])).collect();
    if eligible.len() != items.len() {
        let mut out = vec![None; items.len()];
        let sub: Vec<String> = eligible.iter().map(|&i| items[i].clone()).collect();
        for (i, r) in eligible.into_iter().zip(typeset_all(&sub, size, deadline)) {
            out[i] = r;
        }
        return out;
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return vec![None; items.len()];
    }
    let result = typeset(&document(items, size), remaining);
    if let Err(e) = &result {
        if e == TIMED_OUT {
            return vec![None; items.len()];
        }
    }
    if let Ok(pdf) = result {
        if let Ok(mut doc) = std::fs::read(&pdf).map_err(|e| e.to_string()).and_then(|b| Document::load(&b)) {
            if doc.page_count() == 2 * items.len() {
                let mut out = vec![];
                for k in 0..items.len() {
                    match (doc.page(2 * k), doc.page(2 * k + 1)) {
                        (Ok(a), Ok(b)) => out.push(Some([marks(&a, None), marks(&b, None)])),
                        _ => out.push(None),
                    }
                }
                return out;
            }
        }
    }
    // One that does not typeset spoils the rest: each alone.
    if items.len() > 1 {
        items.iter().map(|l| typeset_all(std::slice::from_ref(l), size, deadline).into_iter().next().flatten()).collect()
    } else {
        vec![None]
    }
}

/// check_page: (verdict, reading) for each equation: "same", "fixed" (a reading near it matches
/// and is given instead), "differs", or "not typeset".
pub fn check_page(page: &Page, equations: &[Equation]) -> Vec<(String, String)> {
    if equations.is_empty() || find_tectonic().is_none() {
        return vec![];
    }
    let deadline = Instant::now() + TYPESET_TIMEOUT;
    let size = median(equations.iter().map(|e| e.size).collect());
    let on_page: Vec<Marks> = equations.iter().map(|e| marks(page, Some(e.bbox))).collect();
    let mut tries: Vec<(usize, String)> = vec![];
    for (k, e) in equations.iter().enumerate() {
        if math_only(&e.latex) {
            tries.push((k, e.latex.clone()));
            for d in drawings(&e.latex) {
                tries.push((k, d));
            }
        }
    }
    let typed = typeset_all(&tries.iter().map(|(k, d)| dress(d, &on_page[*k].0)).collect::<Vec<_>>(), size, deadline);
    let mut results: Vec<Option<(String, String)>> = vec![None; equations.len()];
    let mut typed_first: std::collections::HashMap<usize, Option<[Marks; 2]>> = Default::default();
    for ((k, _), both) in tries.iter().zip(&typed) {
        typed_first.entry(*k).or_insert_with(|| both.clone());
        if let Some(both) = both {
            if both.iter().any(|t| differences(&on_page[*k], t) == 0) {
                results[*k] = Some(("same".into(), equations[*k].latex.clone()));
            }
        }
    }
    for k in 0..equations.len() {
        if results[k].is_none() {
            let any = tries.iter().zip(&typed).any(|((j, _), both)| *j == k && both.is_some());
            results[k] = Some((if any { "differs" } else { "not typeset" }.into(), equations[k].latex.clone()));
        }
    }
    let mut current: Vec<(usize, String, Option<usize>)> = (0..equations.len())
        .filter(|&k| results[k].as_ref().unwrap().0 != "same" && math_only(&equations[k].latex))
        .map(|k| (k, equations[k].latex.clone(), None)).collect();
    for _ in 0..3 {
        if current.is_empty() || Instant::now() >= deadline {
            break;
        }
        let mut tries: Vec<(usize, String, String)> = vec![];
        for (k, tex, _) in &current {
            for alt in alternatives(tex, 60) {
                tries.push((*k, alt.clone(), alt.clone()));
                if let Some(d) = drawings(&alt).into_iter().next() {
                    tries.push((*k, alt.clone(), d));
                }
            }
        }
        let typed = typeset_all(&tries.iter().map(|(k, _, d)| dress(d, &on_page[*k].0)).collect::<Vec<_>>(), size, deadline);
        let mut best: Vec<(usize, String, usize)> = vec![];
        for ((k, alt, _), both) in tries.iter().zip(&typed) {
            let Some(both) = both else { continue };
            if results[*k].as_ref().unwrap().0 == "fixed" {
                continue;
            }
            let score = both.iter().map(|t| differences(&on_page[*k], t)).min().unwrap();
            if score == 0 {
                results[*k] = Some(("fixed".into(), alt.clone()));
            } else {
                match best.iter_mut().find(|b| b.0 == *k) {
                    Some(b) if score < b.2 => *b = (*k, alt.clone(), score),
                    Some(_) => {}
                    None => best.push((*k, alt.clone(), score)),
                }
            }
        }
        let mut next = vec![];
        for (k, alt, score) in best {
            if results[k].as_ref().unwrap().0 == "fixed" {
                continue;
            }
            let before = match current.iter().find(|c| c.0 == k).and_then(|c| c.2) {
                Some(b) => b,
                None => typed_first.get(&k).cloned().flatten().map(|both| both.iter().map(|t| differences(&on_page[k], t)).min().unwrap()).unwrap_or(1_000_000),
            };
            if score < before {
                next.push((k, alt, Some(score)));
            }
        }
        current = next;
    }
    results.into_iter().map(|r| r.unwrap()).collect()
}

/// drawings: the same maths drawn the other ways a source may draw it.
fn drawings(tex: &str) -> Vec<String> {
    let mut out = vec![];
    if let Some(at) = tex.find("\\frac") {
        let first = at + "\\frac".len();
        out.push(tex.replace("\\frac", "\\dfrac"));
        out.push(tex.replace("\\frac", "\\tfrac"));
        out.push(format!("{}{}", &tex[..first], tex[first..].replace("\\frac", "\\dfrac")));
    }
    let paired = left_right(tex);
    if paired != tex {
        out.push(paired.clone());
        if paired.contains("\\frac") {
            out.push(paired.replace("\\frac", "\\dfrac"));
        }
    }
    out
}

fn left_right(tex: &str) -> String {
    let chars: Vec<char> = tex.chars().collect();
    let toks = bracket_tokens(&chars);
    let mut stack: Vec<(usize, usize, String)> = vec![];
    let mut pairs = vec![];
    for t in toks {
        match bracket_side(&t.2) {
            Some("l") => stack.push(t),
            Some("r") => {
                if let Some(o) = stack.pop() {
                    pairs.push((o, t));
                }
            }
            _ => {}
        }
    }
    if !stack.is_empty() || pairs.is_empty() {
        return tex.to_string();
    }
    let mut at: Vec<(usize, &str)> = pairs.iter().map(|(o, _)| (o.0, "\\left")).chain(pairs.iter().map(|(_, c)| (c.0, "\\right"))).collect();
    at.sort_by(|a, b| b.cmp(a));
    let mut out = chars;
    for (pos, word) in at {
        for (i, ch) in word.chars().enumerate() {
            out.insert(pos + i, ch);
        }
    }
    out.into_iter().collect()
}

// ---------- readings near a reading ----------

fn groups(tex: &[char]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut stack = vec![];
    for (k, &ch) in tex.iter().enumerate() {
        let escaped = k > 0 && tex[k - 1] == '\\';
        if ch == '{' && !escaped {
            stack.push(k);
        } else if ch == '}' && !escaped {
            if let Some(s) = stack.pop() {
                out.push((s, k));
            }
        }
    }
    out.sort();
    out
}

/// TOKEN at position i: \\[A-Za-z]+ | \\. | [A-Za-z0-9] | [^\s{}]; its length.
fn token_at(c: &[char], i: usize) -> Option<usize> {
    let ch = *c.get(i)?;
    if ch == '\\' {
        let letters = c[i + 1..].iter().take_while(|x| x.is_ascii_alphabetic()).count();
        if letters > 0 {
            return Some(1 + letters);
        }
        if i + 1 < c.len() && c[i + 1] != '\n' {
            return Some(2);
        }
        return Some(1); // [^\s{}] takes the backslash alone
    }
    if ch.is_ascii_alphanumeric() || !(py_isspace(ch) || ch == '{' || ch == '}') {
        return Some(1);
    }
    None
}
fn s(c: &[char]) -> String {
    c.iter().collect()
}
fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// alternatives: readings one step from tex.
fn alternatives(tex: &str, limit: usize) -> Vec<String> {
    let c: Vec<char> = tex.chars().collect();
    let mut alts: Vec<String> = vec![];
    let mut add = |t: String| {
        if t != tex && !alts.contains(&t) {
            alts.push(t);
        }
    };
    // ^ and _ swapped, one at a time.
    for k in 0..c.len() {
        if (c[k] == '^' || c[k] == '_') && (k == 0 || c[k - 1] != '\\') {
            add(format!("{}{}{}", s(&c[..k]), if c[k] == '^' { '_' } else { '^' }, s(&c[k + 1..])));
        }
    }
    let gs = groups(&c);
    // \sqrt{x}^{3} and \sqrt{x}3: the index read after the root.
    let pat: Vec<char> = "\\sqrt{".chars().collect();
    let mut k = 0;
    while k + pat.len() <= c.len() {
        if c[k..k + pat.len()] == pat[..] {
            let open = k + pat.len() - 1;
            if let Some(&(_, end)) = gs.iter().find(|g| g.0 == open) {
                let rest = &c[end + 1..];
                let mut idx: Option<(String, usize)> = None;
                if rest.len() >= 2 && rest[0] == '^' && rest[1] == '{' {
                    let n = rest[2..].iter().take_while(|x| **x != '{' && **x != '}').count();
                    if n > 0 && rest.get(2 + n) == Some(&'}') {
                        idx = Some((s(&rest[2..2 + n]), 3 + n));
                    }
                }
                if idx.is_none() && rest.len() >= 2 && rest[0] == '^' && is_word(rest[1]) {
                    idx = Some((rest[1].to_string(), 2));
                }
                if idx.is_none() {
                    let ws = rest.iter().take_while(|x| py_isspace(**x)).count();
                    if rest.get(ws).is_some_and(|x| is_word(*x)) {
                        idx = Some((rest[ws].to_string(), ws + 1));
                    }
                }
                if let Some((index, used)) = idx {
                    add(format!("{}\\sqrt[{index}]{{{}}}{}", s(&c[..k]), s(&c[k + pat.len()..end]), s(&rest[used..])));
                }
            }
            k += pat.len();
        } else {
            k += 1;
        }
    }
    // A group one token longer or shorter.
    for &(start, end) in &gs {
        let inside = &c[start + 1..end];
        let after = &c[end + 1..];
        let gap = after.iter().take_while(|x| py_isspace(**x)).count();
        if let Some(len) = token_at(after, gap) {
            let nxt = s(&after[gap..gap + len]);
            if !(nxt.starts_with("\\frac") || nxt.starts_with("\\end") || nxt.starts_with('&')) && nxt != "=" && nxt != "\\\\" {
                add(format!("{}{}{nxt}}}{}", s(&c[..end]), s(&after[..gap]), s(&after[gap + len..])));
            }
        }
        let mut toks = vec![];
        let mut i = 0;
        while i < inside.len() {
            match token_at(inside, i) {
                Some(len) => {
                    toks.push(i);
                    i += len;
                }
                None => i += 1,
            }
        }
        if toks.len() > 1 {
            let last = *toks.last().unwrap();
            let head = s(&inside[..last]);
            let head = head.trim_end_matches(py_isspace);
            if !(head.ends_with("\\frac") || head.ends_with('^') || head.ends_with('_')) {
                add(format!("{}{head}}}{}{}", s(&c[..start + 1]), s(&inside[last..]), s(&c[end + 1..])));
            }
        }
    }
    // A mark set over a relation (\stackrel{?}{=}) read as its exponent.
    let rels = ["=", "\\ne", "<", ">", "\\le", "\\ge", "\\to"];
    let mut k = 0;
    while k < c.len() {
        let mut matched = None;
        for r in rels {
            let rc: Vec<char> = r.chars().collect();
            if k + rc.len() <= c.len() && c[k..k + rc.len()] == rc[..] {
                let mut j = k + rc.len();
                while j < c.len() && py_isspace(c[j]) {
                    j += 1;
                }
                if j + 1 < c.len() && c[j] == '^' && c[j + 1] == '{' {
                    let n = c[j + 2..].iter().take_while(|x| **x != '{' && **x != '}').count();
                    if n > 0 && c.get(j + 2 + n) == Some(&'}') {
                        matched = Some((r.to_string(), s(&c[j + 2..j + 2 + n]), j + 3 + n));
                        break;
                    }
                }
            }
        }
        match matched {
            Some((rel, over, end)) => {
                add(format!("{}\\stackrel{{{over}}}{{{rel}}}{}", s(&c[..k]), s(&c[end..])));
                k = end;
            }
            None => k += 1,
        }
    }
    // A script that is no script: x^{2} as x 2.
    let mut k = 0;
    while k < c.len() {
        if (c[k] == '^' || c[k] == '_') && (k == 0 || c[k - 1] != '\\') && c.get(k + 1) == Some(&'{') {
            let n = c[k + 2..].iter().take_while(|x| **x != '{' && **x != '}').count();
            if c.get(k + 2 + n) == Some(&'}') {
                add(format!("{} {}{}", s(&c[..k]), s(&c[k + 2..k + 2 + n]), s(&c[k + 3 + n..])));
                k += 3 + n;
                continue;
            }
        }
        k += 1;
    }
    alts.truncate(limit);
    alts
}

/// fix_markdown: corrections put into the exact pieces of Markdown emitted for their boxes.
pub fn fix_markdown(markdown: &str, equations: &[Equation], results: &[(String, String)]) -> String {
    let c: Vec<char> = markdown.chars().collect();
    let mut out = String::new();
    let mut previous_end = 0;
    for (e, (verdict, latex)) in equations.iter().zip(results) {
        if verdict != "fixed" {
            continue;
        }
        let (start, end) = e.span;
        if previous_end <= start && start < end && end <= c.len() && s(&c[start..end]) == e.latex {
            out.push_str(&s(&c[previous_end..start]));
            out.push_str(latex);
            previous_end = end;
        }
    }
    out.push_str(&s(&c[previous_end..]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_matcher_like_difflib() {
        // difflib.SequenceMatcher(None, 'abxcd', 'abcd').get_opcodes()
        let a: Vec<&str> = "a b x c d".split(' ').collect();
        let b: Vec<&str> = "a b c d".split(' ').collect();
        assert_eq!(opcodes(&a, &b), vec![("equal", 0, 2, 0, 2), ("delete", 2, 3, 2, 2), ("equal", 3, 5, 2, 4)]);
    }

    #[test]
    fn only_maths_is_typeset() {
        assert!(math_only(r"\frac{1}{x^{2}} + \sin x"));
        assert!(math_only(r"\begin{cases} 1 & x \\ 2 \end{cases}"));
        assert!(!math_only(r"\input{secret}"));
        assert!(!math_only("x $ y"));
        assert!(!math_only(r"\begin{verbatim}"));
    }

    #[test]
    fn readings_one_step_away() {
        let alts = alternatives(r"x^{2}", 60);
        assert!(alts.contains(&r"x_{2}".to_string()) && alts.contains(&"x 2".to_string()), "{alts:?}");
        assert!(alternatives(r"\sqrt{x}^{3}", 60).contains(&r"\sqrt[3]{x}".to_string()));
        assert_eq!(left_right("(a+b)"), r"\left(a+b\right)");
    }
}
