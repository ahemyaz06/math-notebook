//! Reading a graph that a PDF draws with vector instructions (TikZ, pgfplots) straight from
//! those instructions. The tick labels are real text at exact places and the curves real
//! point lists, so the axes are calibrated and the curves turned into graph coordinates without
//! guessing; if the numbers do not make an even scale, nothing is read.
//! `parts` sorts out what each shape is and names what the reading leaves out.
//! Test: tests/lesson_graphs.rs, on lesson pages whose graphs are known.
use crate::plumb::{Color, Page, words};
use serde_json::{Map, Value, json};

mod parts;

pub const VERSION: i64 = 7;
type P = (f64, f64);

const COLORS: [(&str, [f64; 3]); 12] = [
    ("black", [0.0, 0.0, 0.0]), ("red", [1.0, 0.0, 0.0]), ("blue", [0.0, 0.0, 1.0]), ("green", [0.0, 0.5, 0.0]),
    ("bright green", [0.0, 1.0, 0.0]), ("orange", [1.0, 0.5, 0.0]), ("purple", [0.5, 0.0, 0.5]), ("magenta", [1.0, 0.0, 1.0]),
    ("cyan", [0.0, 1.0, 1.0]), ("brown", [0.6, 0.3, 0.1]), ("teal", [0.0, 0.5, 0.5]), ("violet", [0.5, 0.0, 1.0]),
];

fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Python's round(v, places).
fn round_to(v: f64, places: usize) -> f64 {
    format!("{v:.places$}").parse().unwrap_or(v)
}
fn clean(v: f64) -> f64 {
    let r = round_to(v, 2);
    if r == 0.0 { 0.0 } else { r }
}

/// _rgb: Err where Python's float() of a colour fails (a pattern's name).
fn rgb(c: &Color) -> Result<[f64; 3], String> {
    let v: Vec<f64> = match c {
        Color::Int(i) => vec![*i as f64],
        Color::Gray(g) => vec![*g],
        Color::Comps(v) => v.clone(),
        _ => return Err("a pattern is not a colour".into()),
    };
    Ok(match v.len() {
        1 => [v[0]; 3],
        4 => {
            let (c, m, y, k) = (v[0], v[1], v[2], v[3]);
            [(1.0 - c) * (1.0 - k), (1.0 - m) * (1.0 - k), (1.0 - y) * (1.0 - k)]
        }
        _ => [v[0], v[1], v[2]],
    })
}

fn color_name(c: &Color) -> Result<Option<&'static str>, String> {
    let rgb = rgb(c)?;
    let (hi, lo) = (rgb.iter().cloned().fold(f64::MIN, f64::max), rgb.iter().cloned().fold(f64::MAX, f64::min));
    if hi - lo < 0.08 {
        return Ok(Some(if hi < 0.2 { "black" } else { "gray" }));
    }
    let mut best = ("", f64::INFINITY);
    for (name, c) in COLORS {
        let d: f64 = rgb.iter().zip(c.iter()).map(|(a, b)| (a - b).powi(2)).fold(0.0, |s, x| s + x);
        if d < best.1 {
            best = (name, d);
        }
    }
    Ok(Some(best.0))
}

fn name_json(n: Option<&str>) -> Value {
    n.map_or(Value::Null, |s| json!(s))
}

/// NUMBER: an optional minus (−, –), digits, an optional decimal part.
fn is_number(t: &str) -> bool {
    let t = t.strip_prefix(['-', '−', '–']).unwrap_or(t);
    let (a, b) = match t.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (t, None),
    };
    !a.is_empty() && a.bytes().all(|c| c.is_ascii_digit()) && b.is_none_or(|b| !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit()))
}
fn number(t: &str) -> f64 {
    t.replace('−', "-").replace('–', "-").parse().unwrap_or(f64::NAN)
}

/// FUNCTION_LABEL: "f", "f(x)", "y = ...", "g = ...".
fn is_function_label(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    if c.is_empty() || !c[0].is_ascii_alphabetic() {
        return false;
    }
    if c.len() == 1 || (c.len() == 4 && c[1] == '(' && c[2].is_ascii_lowercase() && c[3] == ')') {
        return true;
    }
    let rest: String = c[1..].iter().collect();
    rest.trim_start_matches(|ch: char| ch.is_whitespace()).starts_with('=')
}

fn fit(pairs: &[P]) -> Option<(f64, f64, f64)> {
    let n = pairs.len() as f64;
    let mp = pairs.iter().fold(0.0, |s, p| s + p.0) / n;
    let mv = pairs.iter().fold(0.0, |s, p| s + p.1) / n;
    let var = pairs.iter().fold(0.0, |s, p| s + (p.0 - mp).powi(2));
    if var == 0.0 {
        return None;
    }
    let a = pairs.iter().fold(0.0, |s, p| s + (p.0 - mp) * (p.1 - mv)) / var;
    let b = mv - a * mp;
    let worst = pairs.iter().map(|p| (a * p.0 + b - p.1).abs()).fold(f64::MIN, f64::max);
    Some((a, b, worst))
}

/// Where the page's sentences are: runs of at least three words of letters on one line.
pub fn prose_boxes(page_words: &[words::Word]) -> Vec<[f64; 4]> {
    let mut ws: Vec<&words::Word> = page_words.iter().collect();
    ws.sort_by(|a, b| a.bottom.partial_cmp(&b.bottom).unwrap().then(a.x0.partial_cmp(&b.x0).unwrap()));
    let mut lines: Vec<Vec<&words::Word>> = vec![];
    for w in ws {
        match lines.last_mut() {
            Some(l) if (l.last().unwrap().bottom - w.bottom).abs() < 2.0 => l.push(w),
            _ => lines.push(vec![w]),
        }
    }
    let two_letters = |t: &str| t.as_bytes().windows(2).any(|p| p[0].is_ascii_alphabetic() && p[1].is_ascii_alphabetic());
    let mut boxes = vec![];
    for mut line in lines {
        line.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap());
        let mut runs: Vec<Vec<&words::Word>> = vec![vec![line[0]]];
        for w in &line[1..] {
            if w.x0 - runs.last().unwrap().last().unwrap().x1 > 1.5 * (w.bottom - w.top) {
                runs.push(vec![]);
            }
            runs.last_mut().unwrap().push(w);
        }
        for run in runs {
            if run.iter().filter(|w| two_letters(&w.text)).count() >= 3 {
                let f = |g: fn(&words::Word) -> f64, max: bool| run.iter().map(|w| g(w)).fold(if max { f64::MIN } else { f64::MAX }, if max { f64::max } else { f64::min });
                boxes.push([f(|w| w.x0, false) - 1.0, f(|w| w.top, false) - 1.0, f(|w| w.x1, true) + 1.0, f(|w| w.bottom, true) + 1.0]);
            }
        }
    }
    boxes
}

#[derive(Clone, Debug)]
struct W {
    text: String,
    x0: f64,
    x1: f64,
    top: f64,
    bottom: f64,
    color: Color,
}
impl W {
    fn of(w: &words::Word) -> W {
        W { text: w.text.clone(), x0: w.x0, x1: w.x1, top: w.top, bottom: w.bottom, color: w.non_stroking_color.clone().unwrap_or(Color::Int(0)) }
    }
    fn centre(&self) -> P {
        ((self.x0 + self.x1) / 2.0, (self.top + self.bottom) / 2.0)
    }
}

fn axis_labels(ws: &[W]) -> (Option<Vec<W>>, Option<Vec<W>>) {
    let nums: Vec<&W> = ws.iter().filter(|w| is_number(&w.text)).collect();
    // Numbers in one row or column: each less than 1.5 points from the next one, by `key` (a minus
    // makes a number a little taller, so "−3" and "3" are not at quite the same height). Not the
    // numbers of `other`: one of the x-axis may stand in the column of the y-axis.
    let group = |key: &dyn Fn(&W) -> f64, other: &[W]| {
        let mut all: Vec<&W> = nums.iter().copied().filter(|w| !other.iter().any(|o| o.centre() == w.centre())).collect();
        all.sort_by(|a, b| key(a).total_cmp(&key(b)));
        let mut g: Vec<Vec<W>> = vec![];
        for w in all {
            match g.last_mut() {
                Some(l) if key(w) - key(l.last().unwrap()) < 1.5 => l.push(w.clone()),
                _ => g.push(vec![w.clone()]),
            }
        }
        g
    };
    let mut best_x: Option<Vec<W>> = None;
    for mut row in group(&|w| w.centre().1, &[]) {
        row.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap());
        let v: Vec<f64> = row.iter().map(|w| number(&w.text)).collect();
        if row.len() >= 3 && v.windows(2).all(|p| p[1] > p[0]) && best_x.as_ref().is_none_or(|b| row.len() > b.len()) {
            best_x = Some(row);
        }
    }
    let mut best_y: Option<Vec<W>> = None;
    for mut col in group(&|w| w.x1, best_x.as_deref().unwrap_or(&[])) {
        col.sort_by(|a, b| a.top.partial_cmp(&b.top).unwrap());
        let v: Vec<f64> = col.iter().map(|w| number(&w.text)).collect();
        if col.len() >= 3 && v.windows(2).all(|p| p[1] < p[0]) && best_y.as_ref().is_none_or(|b| col.len() > b.len()) {
            best_y = Some(col);
        }
    }
    (best_x, best_y)
}

fn chain(pieces: &[Vec<P>], tol: f64) -> Vec<Vec<P>> {
    let mut pieces: Vec<Vec<P>> = pieces.iter().filter(|p| p.len() >= 2).cloned().collect();
    let mut joined = true;
    while joined {
        joined = false;
        'outer: for i in 0..pieces.len() {
            for j in 0..pieces.len() {
                if i == j {
                    continue;
                }
                let (a, b) = (&pieces[i], &pieces[j]);
                let merged = if dist(*a.last().unwrap(), b[0]) <= tol {
                    a.iter().chain(b[1..].iter()).copied().collect::<Vec<_>>()
                } else if dist(*a.last().unwrap(), *b.last().unwrap()) <= tol {
                    a.iter().chain(b.iter().rev().skip(1)).copied().collect()
                } else {
                    continue;
                };
                pieces[i] = merged;
                pieces.remove(j);
                joined = true;
                break 'outer;
            }
        }
    }
    pieces
}

fn clip(points: &[P], left: f64, top: f64, right: f64, bottom: f64) -> Vec<Vec<P>> {
    let (mut pieces, mut current): (Vec<Vec<P>>, Vec<P>) = (vec![], vec![]);
    for k in 0..points.len().saturating_sub(1) {
        let ((x1, y1), (x2, y2)) = (points[k], points[k + 1]);
        let (dx, dy) = (x2 - x1, y2 - y1);
        let (mut t0, mut t1, mut inside) = (0.0f64, 1.0f64, true);
        for (p, q) in [(-dx, x1 - left), (dx, right - x1), (-dy, y1 - top), (dy, bottom - y1)] {
            if p == 0.0 {
                if q < 0.0 {
                    inside = false;
                    break;
                }
                continue;
            }
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
        if !inside || t0 > t1 {
            if current.len() >= 2 {
                pieces.push(std::mem::take(&mut current));
            }
            current.clear();
            continue;
        }
        let a = (x1 + t0 * dx, y1 + t0 * dy);
        let b = (x1 + t1 * dx, y1 + t1 * dy);
        if current.is_empty() || dist(*current.last().unwrap(), a) > 1e-6 {
            if current.len() >= 2 {
                pieces.push(std::mem::take(&mut current));
            }
            current = vec![a];
        }
        current.push(b);
        if t1 < 1.0 {
            pieces.push(std::mem::take(&mut current));
        }
    }
    if current.len() >= 2 {
        pieces.push(current);
    }
    pieces
}

fn simplify(points: &[P], eps: f64) -> Vec<P> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let ((x1, y1), (x2, y2)) = (points[0], *points.last().unwrap());
    let length = (x2 - x1).hypot(y2 - y1);
    let (mut worst, mut index) = (0.0, 0);
    for (k, &(x, y)) in points[1..points.len() - 1].iter().enumerate() {
        // (a closed curve ends where it starts: how far each point is from there)
        let d = if length < 1e-9 { (x - x1).hypot(y - y1) } else { ((y2 - y1) * x - (x2 - x1) * y + x2 * y1 - y2 * x1).abs() / length };
        if d > worst {
            worst = d;
            index = k + 1;
        }
    }
    if worst <= eps {
        return vec![points[0], *points.last().unwrap()];
    }
    let mut a = simplify(&points[..=index], eps);
    a.pop();
    a.extend(simplify(&points[index..], eps));
    a
}

fn bounds(pts: &[P]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in pts {
        b[0] = b[0].min(p.0);
        b[1] = b[1].min(p.1);
        b[2] = b[2].max(p.0);
        b[3] = b[3].max(p.1);
    }
    b
}

fn round_shape(pts: &[P]) -> bool {
    let [x0, y0, x1, y1] = bounds(pts);
    let c = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let radii: Vec<f64> = pts.iter().map(|p| dist(*p, c)).collect();
    let hi = radii.iter().cloned().fold(f64::MIN, f64::max);
    let lo = radii.iter().cloned().fold(f64::MAX, f64::min);
    pts.len() >= 5 && hi > 0.0 && lo / hi > 0.6 && ((x1 - x0) - (y1 - y0)).abs() < 1.5
}

fn vertex(points: &[P], k: usize) -> [f64; 2] {
    let (lo, hi) = (k.saturating_sub(6), (k + 7).min(points.len()));
    let (x0, y0) = points[k];
    let near: Vec<P> = points[lo..hi].iter().map(|&(x, y)| (x - x0, y - y0)).collect();
    if near.len() < 5 {
        return [points[k].0, points[k].1];
    }
    let s: Vec<f64> = (0..5).map(|n| near.iter().fold(0.0, |acc, (t, _)| acc + t.powf(n as f64))).collect();
    let r: Vec<f64> = (0..3).map(|n| near.iter().fold(0.0, |acc, (t, y)| acc + y * t.powf(n as f64))).collect();
    let mut m = [[s[4], s[3], s[2], r[2]], [s[3], s[2], s[1], r[1]], [s[2], s[1], s[0], r[0]]];
    for c in 0..3 {
        let mut best = c;
        for i in c + 1..3 {
            if m[i][c].abs() > m[best][c].abs() {
                best = i;
            }
        }
        if m[best][c].abs() < 1e-14 {
            return [points[k].0, points[k].1];
        }
        m.swap(c, best);
        for i in 0..3 {
            if i != c {
                let f = m[i][c] / m[c][c];
                let row = m[c];
                for j in 0..4 {
                    m[i][j] -= f * row[j];
                }
            }
        }
    }
    let (a, b, c0) = (m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]);
    if a.abs() < 1e-12 {
        return [points[k].0, points[k].1];
    }
    let t = -b / (2.0 * a);
    if !(near[0].0 <= t && t <= near.last().unwrap().0) {
        return [points[k].0, points[k].1];
    }
    [x0 + t, y0 + c0 - b * b / (4.0 * a)]
}

struct Turn {
    kind: &'static str,
    at: [f64; 2],
}

/// Makes a closed curve begin where nothing is told: outside the window if it leaves it, else away
/// from both axes, so that each place where it crosses an axis is inside the list of points. A
/// polygon keeps its first corner.
fn begin_elsewhere(ch: &mut Vec<P>, window: [f64; 4], to_graph: &dyn Fn(P) -> P, x_step: f64, y_step: f64) {
    let [left, upper, right, lower] = window;
    let out = ch.iter().position(|p| p.0 < left || p.0 > right || p.1 < upper || p.1 > lower);
    let graph: Vec<P> = ch.iter().map(|p| to_graph(*p)).collect();
    if out.is_none() && simplify(&graph, 0.01 * x_step.max(y_step)).len() <= 12 {
        return;
    }
    let far = |p: &P| (p.0 / x_step).abs().min((p.1 / y_step).abs());
    let k = out.unwrap_or_else(|| (0..graph.len()).max_by(|a, b| far(&graph[*a]).total_cmp(&far(&graph[*b]))).unwrap());
    ch.pop();
    let k = k % ch.len();
    ch.rotate_left(k);
    ch.push(ch[0]);
}

fn features(points: &[P], y_step: f64) -> (Vec<f64>, Vec<Turn>) {
    let mut zeros = vec![];
    for w in points.windows(2) {
        let ((xa, ya), (xb, yb)) = (w[0], w[1]);
        if ya == 0.0 {
            zeros.push(xa);
        } else if ya * yb < 0.0 {
            zeros.push(xa + (xb - xa) * ya / (ya - yb));
        }
    }
    let mut turns: Vec<(&'static str, [f64; 2], usize)> = vec![];
    let mut direction = 0;
    for k in 1..points.len() {
        let dy = points[k].1 - points[k - 1].1;
        if dy.abs() < 1e-9 {
            continue;
        }
        let new = if dy > 0.0 { 1 } else { -1 };
        if direction != 0 && new != direction {
            turns.push((if direction > 0 { "peak" } else { "valley" }, [points[k - 1].0, points[k - 1].1], k - 1));
        }
        direction = new;
    }
    let width = if points.len() > 1 { (points.last().unwrap().0 - points[0].0).abs() } else { 0.0 };
    let turns: Vec<Turn> = turns.into_iter()
        .filter(|(_, at, i)| 2 < *i && *i + 3 < points.len() && (at[0] - points[0].0).abs().min((at[0] - points.last().unwrap().0).abs()) > 0.03 * width)
        .map(|(kind, _, i)| Turn { kind, at: vertex(points, i) })
        .collect();
    let mut kept: Vec<Turn> = vec![];
    for t in turns {
        if let Some(l) = kept.last() {
            if (l.at[1] - t.at[1]).abs() < 0.01 * y_step {
                kept.pop();
                continue;
            }
        }
        kept.push(t);
    }
    let mut clean_zeros: Vec<f64> = vec![];
    for z in zeros {
        if clean_zeros.last().is_none_or(|l| (z - l).abs() > 0.02) {
            clean_zeros.push(z);
        }
    }
    (clean_zeros, kept)
}

fn line_zeros(corners: &[[f64; 2]]) -> Vec<f64> {
    let mut zeros = vec![];
    let last = corners.len() as i64 - 2;
    for (k, w) in corners.windows(2).enumerate() {
        let ([xa, ya], [xb, yb]) = (w[0], w[1]);
        if ya == 0.0 && yb == 0.0 {
            continue;
        }
        if ya == 0.0 {
            if k > 0 {
                zeros.push(xa);
            }
        } else if yb == 0.0 {
            if (k as i64) < last {
                zeros.push(xb);
            }
        } else if ya * yb < 0.0 {
            zeros.push(xa + (xb - xa) * ya / (ya - yb));
        }
    }
    zeros.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut out: Vec<f64> = vec![];
    for z in zeros {
        if out.last().is_none_or(|l| (z - l).abs() > 0.02) {
            out.push(z);
        }
    }
    out
}

fn height_at_zero(points: &[[f64; 2]]) -> Option<f64> {
    for w in points.windows(2) {
        let ([xa, ya], [xb, yb]) = (w[0], w[1]);
        if xa == xb {
            continue;
        }
        if xa.min(xb) <= 0.0 && 0.0 <= xa.max(xb) {
            return Some(ya + (yb - ya) * (0.0 - xa) / (xb - xa));
        }
    }
    None
}

/// One curve, with its keys in the order the Python original writes them (so the JSON compares
/// byte for byte), and its page points.
struct Curve {
    m: Map<String, Value>,
    pixels: Vec<P>,
}
impl Curve {
    fn color(&self) -> Option<String> {
        self.m["color"].as_str().map(str::to_string)
    }
    fn labelled(&self) -> bool {
        !self.m["label"].is_null()
    }
}

impl Curve {
    /// A dashed straight line or an upright one: an asymptote or a guide, which a name printed
    /// near it seldom names.
    fn guide(&self) -> bool {
        self.m["kind"] == "straight pieces" && (self.m["dashed"] == true || vertical_corners(&Value::Object(self.m.clone())))
    }
}

fn pt2(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0)]
}

/// Numbers printed so close together that they are one word, "−3−2−1", each on its own.
fn apart(w: W, chars: &[words::WChar]) -> Vec<W> {
    let minus = |t: &str| matches!(t, "-" | "−" | "–");
    let starts = w.text.char_indices().filter(|(_, c)| minus(&c.to_string())).map(|(i, _)| i).chain([w.text.len()]).collect::<Vec<_>>();
    if starts.len() < 3 || starts[0] != 0 || !starts.windows(2).all(|p| is_number(&w.text[p[0]..p[1]])) {
        return vec![w];
    }
    let mut on: Vec<&words::WChar> = chars.iter().filter(|c| { let (x, y) = ((c.x0 + c.x1) / 2.0, (c.top + c.bottom) / 2.0); w.x0 <= x && x <= w.x1 && (y - (w.top + w.bottom) / 2.0).abs() < 2.5 }).collect();
    on.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    if on.iter().map(|c| c.text.as_str()).collect::<String>() != w.text {
        return vec![w];
    }
    let mut out: Vec<W> = vec![];
    for c in on {
        if minus(&c.text) {
            out.push(W { text: String::new(), x0: c.x0, x1: c.x1, ..w.clone() });
        }
        let last = out.last_mut().unwrap();
        last.text.push_str(&c.text);
        last.x1 = c.x1;
    }
    out
}

/// The graphs in the boxes the figure finder found on a page, each with its box and its reading.
/// Two boxes can hold the two halves of one graph: it is read once.
pub fn read_boxes(page: &Page, chars: &[words::WChar], page_words: &[words::Word], boxes: &[[f64; 4]]) -> Vec<([f64; 4], Result<Value, String>)> {
    let all: Vec<_> = boxes.iter().flat_map(|b| read_box(page, chars, page_words, *b)).collect();
    let covers = |k: usize| all[k].1.as_ref().ok().filter(|r| r["status"] == "exact").map(|r| &r["covers"][0]);
    let mut keep = vec![true; all.len()];
    for k in 0..all.len() {
        keep[k] = match covers(k) {
            Some(c) => !(0..k).any(|o| keep[o] && covers(o) == Some(c)),
            None => true,
        };
    }
    all.into_iter().zip(keep).filter(|(_, k)| *k).map(|(r, _)| r).collect()
}

/// The graphs in one box: usually one, or each of several that stand close together. A graph's own
/// box when it was one of several, and its reading.
fn read_box(page: &Page, chars: &[words::WChar], page_words: &[words::Word], bbox: [f64; 4]) -> Vec<([f64; 4], Result<Value, String>)> {
    let read = |b| (b, read_vector_graph(page, chars, page_words, b));
    let boxes = parts::split(page, chars, page_words, bbox);
    if let [one] = boxes[..] {
        return vec![read(one)];
    }
    let each: Vec<_> = boxes.into_iter().map(read).collect();
    if each.iter().all(|(_, r)| r.as_ref().is_ok_and(|r| r["status"] == "exact")) {
        return each;
    }
    vec![(bbox, Ok(json!({"status": "no_vector_scale", "message": "Several graphs stand close together here, so none was read."})))]
}

/// read_vector_graph(page, bbox). `page_words` is page.extract_words() of the whole page;
/// `chars` the page's characters with their place in the document (for crop and dedupe).
/// Err where the Python raises (the caller counts that as "not read").
pub fn read_vector_graph(page: &Page, chars: &[words::WChar], page_words: &[words::Word], bbox: [f64; 4]) -> Result<Value, String> {
    let [x0, top, x1, bottom] = bbox;
    let bx = [x0.max(0.0), top.max(0.0), x1.min(page.width), bottom.min(page.height)];
    let cropped = words::crop(chars, bx, page.bbox)?;
    let ws: Vec<words::Word> = words::extract_words(&words::dedupe(&cropped), true);
    let prose = prose_boxes(page_words);
    let ws: Vec<W> = ws.iter().flat_map(|w| apart(W::of(w), &cropped))
        .filter(|w| !prose.iter().any(|b| { let (cx, cy) = w.centre(); b[0] <= cx && cx <= b[2] && b[1] <= cy && cy <= b[3] }))
        .collect();
    // a number the box cuts through has lost its middle: it would measure wrongly
    let uncut: Vec<W> = ws.iter().filter(|w| w.x0 > bx[0] + 0.1 && w.x1 < bx[2] - 0.1 && w.top > bx[1] + 0.1 && w.bottom < bx[3] - 0.1).cloned().collect();
    let (Some(x_labels), Some(y_labels)) = axis_labels(&uncut) else {
        return Ok(json!({"status": "no_vector_scale", "message": "No numbered axes were found in the drawing."}));
    };

    // where the straight level and upright lines are: the numbers stand beside them
    let (mut vertical, mut horizontal) = (vec![], vec![]);
    for o in page.curves.iter().chain(page.lines.iter()).filter(|o| o.pts.len() == 2) {
        let [sx0, sy0, sx1, sy1] = bounds(&o.pts);
        if sx1 < bx[0] || sx0 > bx[2] || sy1 < bx[1] || sy0 > bx[3] {
            continue;
        }
        if sx1 - sx0 < 0.3 {
            vertical.push(o.pts[0].0);
        } else if sy1 - sy0 < 0.3 {
            horizontal.push(o.pts[0].1);
        }
    }
    let snap = |position: f64, lines: &[f64], reach: f64| {
        let mut near: Option<f64> = None;
        for &v in lines {
            if near.is_none_or(|n| (v - position).abs() < (n - position).abs()) {
                near = Some(v);
            }
        }
        match near {
            Some(n) if (n - position).abs() <= reach => n,
            _ => position,
        }
    };
    let scale = |labels: &[W], positions: &[f64], lines: &[f64], step: f64| {
        let values: Vec<f64> = labels.iter().map(|w| number(&w.text)).collect();
        let gap = positions.windows(2).map(|p| (p[1] - p[0]).abs()).fold(f64::INFINITY, f64::min);
        let wide = fit(&positions.iter().zip(&values).map(|(p, v)| (snap(*p, lines, 0.4 * gap), *v)).collect::<Vec<_>>());
        if let Some(w) = wide {
            if w.2 <= 0.02 * step {
                return Some(w);
            }
        }
        fit(&positions.iter().zip(&values).map(|(p, v)| (snap(*p, lines, 1.5), *v)).collect::<Vec<_>>())
    };
    let x_step = (number(&x_labels[1].text) - number(&x_labels[0].text)).abs();
    let y_step = (number(&y_labels[1].text) - number(&y_labels[0].text)).abs();
    let fx = scale(&x_labels, &x_labels.iter().map(|w| (w.x0 + w.x1) / 2.0).collect::<Vec<_>>(), &vertical, x_step);
    let fy = scale(&y_labels, &y_labels.iter().map(|w| (w.top + w.bottom) / 2.0).collect::<Vec<_>>(), &horizontal, y_step);
    let (Some(fx), Some(fy)) = (fx, fy) else {
        return Ok(json!({"status": "no_vector_scale", "message": "The axis numbers do not form a scale."}));
    };
    // (the first step can be the long one, over a 0 that is not printed)
    let least = |l: &[W]| l.windows(2).map(|p| (number(&p[1].text) - number(&p[0].text)).abs()).fold(f64::INFINITY, f64::min);
    if fx.2 > 0.05 * least(&x_labels) || fy.2 > 0.05 * least(&y_labels) {
        return Ok(json!({"status": "no_vector_scale", "message": "The axis numbers are not evenly spaced, so no coordinates were read."}));
    }
    let (ax, bxx, ay, by) = (fx.0, fx.1, fy.0, fy.1);
    let scale = parts::Scale { ax, bx: bxx, ay, by };
    let parts::Parts { strokes, arrows, dots, frame, grid, mut left_out, word_boxes } = parts::sort_out(page, page_words, bx, &x_labels, &y_labels, &ws, scale)?;
    let to_graph = |p: P| (ax * p.0 + bxx, ay * p.1 + by);
    let [left, upper, right, lower] = if frame.is_empty() { bx } else { bounds(&frame) };
    let (left, upper, right, lower) = (left - 0.05, upper - 0.05, right + 0.05, lower + 0.05);

    let under_dot = |apts: &[P]| {
        dots.iter().any(|(_, dpts)| {
            let [dx0, dy0, dx1, dy1] = bounds(dpts);
            let (centre, reach) = (((dx0 + dx1) / 2.0, (dy0 + dy1) / 2.0), (dx1 - dx0).max(dy1 - dy0) / 2.0 + 1.5);
            apts.iter().all(|q| dist(*q, centre) <= reach)
        })
    };
    let arrows: Vec<(Option<&str>, Vec<P>)> = arrows.into_iter().filter(|(_, a)| !under_dot(a)).collect();

    let mut curves: Vec<Curve> = vec![];
    // Pieces of one look are joined where they meet, but an upright line that meets a curve stays a
    // line of its own: with it the curve would have two heights at one x.
    let upright = |pts: &[P]| pts.len() == 2 && (pts[0].0 - pts[1].0).abs() < 0.5;
    let mut groups: Vec<((Option<&str>, bool, bool), Vec<Vec<P>>)> = vec![];
    for (c, d, pts) in &strokes {
        let apart = matches!(c, Some("black" | "gray")) && upright(pts) && strokes.iter().any(|(oc, od, o)| {
            (oc, od) == (c, d) && o.len() > 2 && [o[0], *o.last().unwrap()].iter().any(|e| dist(*e, pts[0]) <= 0.6 || dist(*e, pts[1]) <= 0.6)
        });
        match groups.iter_mut().find(|(k, _)| *k == (*c, *d, apart)) {
            Some(g) => g.1.push(pts.clone()),
            None => groups.push(((*c, *d, apart), vec![pts.clone()])),
        }
    }
    for ((name, is_dashed, _), pieces) in &groups {
        for mut ch in chain(pieces, 0.6) {
            if ch.len() > 3 && dist(ch[0], *ch.last().unwrap()) < 0.6 {
                begin_elsewhere(&mut ch, [left, upper, right, lower], &to_graph, x_step, y_step);
            }
            let mut ends = [("start", false), ("end", false)];
            for e in ends.iter_mut() {
                let side = e.0;
                let (end, before) = if side == "start" {
                    (ch[0], ch[2.min(ch.len() - 1)])
                } else {
                    (*ch.last().unwrap(), ch[ch.len() - 3.min(ch.len())])
                };
                let order: Vec<P> = if side == "start" { ch.clone() } else { ch.iter().rev().copied().collect() };
                let back = order[1..].iter().copied().find(|q| dist(*q, end) >= 4.0).unwrap_or(before);
                let l = dist(end, back);
                let length = if l == 0.0 { 1.0 } else { l };
                let way = ((end.0 - back.0) / length, (end.1 - back.1) / length);
                for (color, apts) in &arrows {
                    if color == name && apts.iter().map(|q| dist(end, *q)).fold(f64::INFINITY, f64::min) < 5.0 {
                        let ahead = |q: &P| (q.0 - end.0) * way.0 + (q.1 - end.1) * way.1;
                        let mut tip = apts[0];
                        for q in apts {
                            if ahead(q) > ahead(&tip) {
                                tip = *q;
                            }
                        }
                        if ahead(&tip) > 0.2 {
                            if side == "start" { ch.insert(0, tip) } else { ch.push(tip) }
                        }
                        e.1 = true;
                        break;
                    }
                }
            }
            for piece in clip(&ch, left, upper, right, lower) {
                let [px0, py0, px1, py1] = bounds(&piece);
                if (px1 - px0).max(py1 - py0) < 6.0 {
                    continue;
                }
                let graph_pts: Vec<P> = piece.iter().map(|p| to_graph(*p)).collect();
                let corners = simplify(&graph_pts, 0.01 * x_step.max(y_step));
                let mut m = Map::new();
                m.insert("color".into(), name_json(*name));
                m.insert("dashed".into(), json!(is_dashed));
                m.insert("label".into(), Value::Null);
                m.insert("continues".into(), json!(ends.iter().filter(|e| e.1).map(|e| e.0).collect::<Vec<_>>()));
                m.insert("start".into(), json!([clean(graph_pts[0].0), clean(graph_pts[0].1)]));
                let lp = *graph_pts.last().unwrap();
                m.insert("end".into(), json!([clean(lp.0), clean(lp.1)]));
                let mut y_axis: Option<f64> = None;
                let mut crosses = false;
                if corners.len() <= 5 || (corners.len() <= 12 && (corners.len() as f64) < 0.15 * piece.len() as f64) {
                    m.insert("kind".into(), json!("straight pieces"));
                    let cs: Vec<[f64; 2]> = corners.iter().map(|&(x, y)| [clean(x), clean(y)]).collect();
                    m.insert("corners".into(), json!(cs));
                    if !corners.iter().all(|&(x, _)| (x - corners[0].0).abs() < 0.02) {
                        m.insert("crosses_x_axis_at".into(), json!(line_zeros(&cs).into_iter().map(clean).collect::<Vec<_>>()));
                        crosses = true;
                        y_axis = height_at_zero(&cs);
                    }
                } else {
                    m.insert("kind".into(), json!("curve"));
                    let (zeros, turns) = features(&graph_pts, y_step);
                    let mut turning: Vec<(&str, [f64; 2])> = turns.iter().map(|t| (t.kind, [clean(t.at[0]), clean(t.at[1])])).collect();
                    let touches: Vec<f64> = turning.iter().filter(|t| t.1[1].abs() <= 0.02 * y_step).map(|t| t.1[0]).collect();
                    for t in turning.iter_mut() {
                        if touches.contains(&t.1[0]) {
                            t.1[1] = 0.0;
                        }
                    }
                    m.insert("crosses_x_axis_at".into(), json!(zeros.iter().filter(|z| !touches.iter().any(|t| (*z - t).abs() < 0.1 * x_step)).map(|z| clean(*z)).collect::<Vec<_>>()));
                    crosses = true;
                    if !touches.is_empty() {
                        m.insert("touches_x_axis_at".into(), json!(touches));
                    }
                    m.insert("turning_points".into(), json!(turning.iter().map(|t| json!({"kind": t.0, "at": t.1})).collect::<Vec<_>>()));
                    let step = (graph_pts.len() / 200).max(1);
                    let r4 = |v: f64| round_to(v, 4) + 0.0;
                    let mut samples: Vec<[f64; 2]> = graph_pts.iter().step_by(step).map(|&(x, y)| [r4(x), r4(y)]).collect();
                    let last = [r4(lp.0), r4(lp.1)];
                    if *samples.last().unwrap() != last {
                        samples.push(last);
                    }
                    m.insert("samples".into(), json!(samples));
                    y_axis = height_at_zero(&graph_pts.iter().map(|&(x, y)| [x, y]).collect::<Vec<_>>());
                }
                if crosses {
                    if let Some(y) = y_axis {
                        m.insert("crosses_y_axis_at".into(), json!(clean(y)));
                    }
                }
                curves.push(Curve { m, pixels: piece });
            }
        }
    }

    // Labels such as f(x) go to the curve of the same colour, else to the nearest curve.
    let framed = |w: &W| {
        let (cx, cy) = w.centre();
        left <= cx && cx <= right && upper <= cy && cy <= lower
    };
    let is_eq_name = |t: &str| {
        let c: Vec<char> = t.chars().collect();
        c.len() == 5 && c[0] == '=' && c[1].is_ascii_alphabetic() && c[2] == '(' && c[3].is_ascii_lowercase() && c[4] == ')'
    };
    let ws: Vec<W> = ws.into_iter().map(|mut w| {
        if is_eq_name(&w.text) {
            w.text = w.text.chars().skip(1).collect();
        }
        w
    }).collect();
    let in_box = |w: &W| { let c = w.centre(); word_boxes.iter().any(|b| b[0] <= c.0 && c.0 <= b[2] && b[1] <= c.1 && c.1 <= b[3]) };
    let mut used: Vec<P> = vec![];
    let mut names: Vec<W> = ws.iter().filter(|w| is_function_label(&w.text) && w.text != "x" && w.text != "y" && !in_box(w)).cloned().collect();
    let mut letters: Vec<W> = names.iter().filter(|w| w.text.chars().count() == 1 && framed(w)).cloned().collect();
    if letters.len() >= 3 {
        names.retain(|w| w.text.chars().count() > 1);
    } else {
        letters.clear();
    }
    let mut coloured_first: Vec<(bool, W)> = vec![];
    for w in &names {
        coloured_first.push((color_name(&w.color)? == Some("black"), w.clone()));
    }
    coloured_first.sort_by_key(|(b, _)| *b);
    for (_, w) in &coloured_first {
        let centre = w.centre();
        let colour = color_name(&w.color)?;
        let mut pool: Vec<usize> = (0..curves.len()).filter(|&i| !curves[i].labelled() && (curves[i].color().as_deref() == colour || colour == Some("black"))).collect();
        if pool.iter().any(|&i| !curves[i].guide()) {
            pool.retain(|&i| !curves[i].guide());
        }
        if pool.is_empty() {
            continue;
        }
        let near_d = |i: usize| curves[i].pixels.iter().map(|p| dist(centre, *p)).fold(f64::INFINITY, f64::min);
        let mut nearest = pool[0];
        for &i in &pool[1..] {
            if near_d(i) < near_d(nearest) {
                nearest = i;
            }
        }
        if (colour != Some("black") && curves[nearest].color().as_deref() == colour) || near_d(nearest) < 25.0 {
            curves[nearest].m.insert("label".into(), json!(w.text));
            used.push(centre);
        }
    }
    let mut inside: Vec<&W> = names.iter().filter(|w| framed(w)).collect();
    if inside.len() != 1 && names.len() == 1 {
        inside = names.iter().collect();
    }
    let main: Vec<usize> = (0..curves.len()).filter(|&i| curves.len() == 1 || !curves[i].guide()).collect();
    if main.len() == 1 && !curves[main[0]].labelled() && inside.len() == 1 {
        curves[main[0]].m.insert("label".into(), json!(inside[0].text));
        used.push(inside[0].centre());
    }

    let mut points: Vec<Value> = vec![];
    for (o, pts) in &dots {
        let [dx0, dy0, dx1, dy1] = bounds(pts);
        let (cx, cy) = ((dx0 + dx1) / 2.0, (dy0 + dy1) / 2.0);
        // (a dot at a corner stands just outside: an axis ends a little early, under its arrow)
        if !(left - 4.5 <= cx && cx <= right + 4.5 && upper - 4.5 <= cy && cy <= lower + 4.5) {
            continue;
        }
        let fill = rgb(&o.non_stroking_color)?;
        let filled = o.fill && fill.iter().cloned().fold(f64::MAX, f64::min) < 0.95;
        let (gx, gy) = to_graph((cx, cy));
        points.push(json!({"coordinate": [clean(gx), clean(gy)], "kind": if filled { "solid dot" } else { "open dot" },
                           "color": name_json(color_name(&o.stroking_color)?)}));
    }
    points.sort_by(|a, b| {
        let (pa, pb) = (pt2(&a["coordinate"]), pt2(&b["coordinate"]));
        pa[0].partial_cmp(&pb[0]).unwrap().then(pa[1].partial_cmp(&pb[1]).unwrap())
    });

    // Letters name the place they are printed beside.
    let to_page = |g: [f64; 2]| ((g[0] - bxx) / ax, (g[1] - by) / ay);
    let mut places: Vec<(P, [f64; 2])> = points.iter().map(|p| { let g = pt2(&p["coordinate"]); (to_page(g), g) }).collect();
    for c in &curves {
        let mut gs: Vec<[f64; 2]> = vec![];
        if let Some(t) = c.m.get("turning_points").and_then(Value::as_array) {
            gs.extend(t.iter().map(|t| pt2(&t["at"])));
        }
        if let Some(cs) = c.m.get("corners").and_then(Value::as_array) {
            if cs.len() > 2 {
                gs.extend(cs[1..cs.len() - 1].iter().map(pt2));
            }
        }
        gs.push(pt2(&c.m["start"]));
        gs.push(pt2(&c.m["end"]));
        for g in gs {
            if places.iter().all(|(pp, _)| dist(to_page(g), *pp) > 5.0) {
                places.push((to_page(g), g));
            }
        }
    }
    let centres: Vec<P> = letters.iter().map(W::centre).collect();
    let mut marks: Vec<(f64, String, Value)> = vec![];
    let mark = |marks: &mut Vec<(f64, String, Value)>, n: usize, page_pt: P, g: [f64; 2]| {
        let c = [clean(g[0]), clean(g[1])];
        marks.push((c[0], letters[n].text.clone(), json!({"name": letters[n].text, "coordinate": c,
            "side": if centres[n].1 > page_pt.1 { "below" } else { "above" }})));
    };
    let mut pairs: Vec<(f64, usize, usize)> = vec![];
    for n in 0..letters.len() {
        for (k, (pp, _)) in places.iter().enumerate() {
            pairs.push((dist(centres[n], *pp), n, k));
        }
    }
    pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let (mut named, mut taken) = (std::collections::HashSet::new(), std::collections::HashSet::new());
    for (d, n, k) in pairs {
        if d > 20.0 || named.contains(&n) || taken.contains(&k) {
            continue;
        }
        named.insert(n);
        taken.insert(k);
        used.push(centres[n]);
        mark(&mut marks, n, places[k].0, places[k].1);
    }
    for n in 0..letters.len() {
        if named.contains(&n) {
            continue;
        }
        let mut nearest: Option<P> = None;
        for c in &curves {
            for q in &c.pixels {
                if nearest.is_none_or(|b| dist(centres[n], *q) < dist(centres[n], b)) {
                    nearest = Some(*q);
                }
            }
        }
        if let Some(q) = nearest {
            if dist(centres[n], q) <= 20.0 {
                let g = to_graph(q);
                used.push(centres[n]);
                mark(&mut marks, n, q, [g.0, g.1]);
            }
        }
    }
    marks.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));

    let xv: Vec<f64> = x_labels.iter().map(|w| number(&w.text)).collect();
    let yv: Vec<f64> = y_labels.iter().map(|w| number(&w.text)).collect();
    let span_frame = if grid.len() >= 8 { bounds(&grid) } else { [left + 0.05, upper + 0.05, right - 0.05, lower - 0.05] };
    let mut curve_values: Vec<Value> = curves.into_iter().map(|c| Value::Object(c.m)).collect();
    // told from left to right
    curve_values.sort_by(|a, b| {
        let left = |c: &Value| pt2(&c["start"])[0].min(pt2(&c["end"])[0]);
        left(a).total_cmp(&left(b))
    });
    let span = axis_span(&to_graph, span_frame, &xv, &yv, x_step, y_step, &curve_values);
    let labels: Vec<&W> = x_labels.iter().chain(y_labels.iter()).collect();
    let blank = curve_values.is_empty() && points.is_empty() && left_out.is_empty();
    let tight = [
        labels.iter().map(|w| w.x0).fold(left, f64::min) - 1.5,
        labels.iter().map(|w| w.top).fold(upper, f64::min) - 1.5,
        labels.iter().map(|w| w.x1).fold(right, f64::max) + 1.5,
        labels.iter().map(|w| w.bottom).fold(lower, f64::max) + 1.5,
    ];
    let (words, covers) = parts::own_words(page, page_words, &prose, tight, &word_boxes, &used, scale);
    left_out.extend(words);
    let covers: Vec<[f64; 4]> = covers.into_iter().map(|b| b.map(|v| round_to(v, 2))).collect();
    let mut result = json!({
        "status": "exact",
        "message": "Read from the drawing instructions inside the PDF, not from the picture: values are exact to about 0.01.",
        "axis_labels": {"x": xv, "y": yv},
        "axis_span": span,
        "curves": curve_values,
        "points": points,
        "marks": marks.into_iter().map(|m| m.2).collect::<Vec<_>>(),
        "left_out": left_out,
        "reader_version": VERSION,
        "blank_grid": blank,
        "covers": covers,
    });
    let summary = describe(&result);
    result["summary"] = json!(summary);
    Ok(result)
}

fn axis_span(to_graph: &dyn Fn(P) -> P, frame: [f64; 4], xv: &[f64], yv: &[f64], x_step: f64, y_step: f64, curves: &[Value]) -> Value {
    let [left, upper, right, lower] = frame;
    let xs = [to_graph((left, 0.0)).0, to_graph((right, 0.0)).0];
    let ys = [to_graph((0.0, lower)).1, to_graph((0.0, upper)).1];
    let lo = |v: &[f64]| v.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let (lo_x, hi_x, lo_y, hi_y) = (lo(xv), hi(xv), lo(yv), hi(yv));
    let mut x0 = if 0.0 < lo_x - xs[0] && lo_x - xs[0] <= 0.3 * x_step { lo_x } else { xs[0] };
    let mut x1 = if 0.0 < xs[1] - hi_x && xs[1] - hi_x <= 0.3 * x_step { hi_x } else { xs[1] };
    let mut y0 = if 0.0 < lo_y - ys[0] && lo_y - ys[0] <= 0.3 * y_step { lo_y } else { ys[0] };
    let mut y1 = if 0.0 < ys[1] - hi_y && ys[1] - hi_y <= 0.3 * y_step { hi_y } else { ys[1] };
    for c in curves {
        let mut pts: Vec<[f64; 2]> = c.get("samples").or_else(|| c.get("corners")).and_then(Value::as_array).map(|a| a.iter().map(pt2).collect()).unwrap_or_default();
        pts.push(pt2(&c["start"]));
        pts.push(pt2(&c["end"]));
        if let Some(t) = c.get("turning_points").and_then(Value::as_array) {
            pts.extend(t.iter().map(|t| pt2(&t["at"])));
        }
        x0 = pts.iter().map(|q| q[0]).fold(x0, f64::min);
        x1 = pts.iter().map(|q| q[0]).fold(x1, f64::max);
        y0 = pts.iter().map(|q| q[1]).fold(y0, f64::min);
        y1 = pts.iter().map(|q| q[1]).fold(y1, f64::max);
    }
    json!({"x": [clean(x0), clean(x1)], "y": [clean(y0), clean(y1)]})
}

fn fmt(v: f64) -> String {
    let s = format!("{:.2}", v.abs());
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}{s}", if v < 0.0 { "−" } else { "" })
}
fn pt(p: [f64; 2]) -> String {
    format!("({}, {})", fmt(p[0]), fmt(p[1]))
}
fn join(items: Vec<String>) -> String {
    if items.len() == 1 {
        items[0].clone()
    } else {
        format!("{} and {}", items[..items.len() - 1].join(", "), items[items.len() - 1])
    }
}
fn a_an(words: &str) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let first = words.chars().next().map(|c| c.to_lowercase().to_string()).unwrap_or_default();
    format!("{}{words}", if !words.is_empty() && "aeiou".contains(first.as_str()) { "An " } else { "A " })
}

fn f64s(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
}

fn continues(c: &Value) -> String {
    let cont: Vec<&str> = c["continues"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    if cont.is_empty() {
        return String::new();
    }
    if cont.len() == 2 {
        return " Arrows show it continues past both ends.".into();
    }
    let rightward = c["start"][0].as_f64().unwrap() <= c["end"][0].as_f64().unwrap();
    let at_start = cont == ["start"];
    format!(" An arrow shows it continues past its {} end.", if at_start == rightward { "left" } else { "right" })
}

fn vertical_corners(c: &Value) -> bool {
    let cs: Vec<[f64; 2]> = c["corners"].as_array().unwrap().iter().map(pt2).collect();
    cs.iter().all(|p| (p[0] - cs[0][0]).abs() < 0.02)
}

fn off_the_edge(c: &Value, span: &Value, dot_at: [bool; 2]) -> String {
    if c["dashed"].as_bool().unwrap() || (c["kind"] == "straight pieces" && vertical_corners(c)) {
        return String::new();
    }
    let (sx, sy) = (f64s(&span["x"]), f64s(&span["y"]));
    let (tol_x, tol_y) = (0.012 * (sx[1] - sx[0]), 0.012 * (sy[1] - sy[0]));
    let cont: Vec<&str> = c["continues"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    let mut sides = vec![];
    for (i, side) in ["start", "end"].into_iter().enumerate() {
        let p = pt2(&c[side]);
        let on_frame = (p[0] - sx[0]).abs().min((p[0] - sx[1]).abs()) <= tol_x || (p[1] - sy[0]).abs().min((p[1] - sy[1]).abs()) <= tol_y;
        if on_frame && !cont.contains(&side) && !dot_at[i] {
            sides.push(side);
        }
    }
    if sides.is_empty() {
        return String::new();
    }
    if sides.len() == 2 {
        return " It reaches the edge of the graph at both ends.".into();
    }
    let rightward = c["start"][0].as_f64().unwrap() <= c["end"][0].as_f64().unwrap();
    format!(" It reaches the edge of the graph at its {} end.", if (sides == ["start"]) == rightward { "left" } else { "right" })
}

fn axis_words(c: &Value, near: &str) -> Vec<String> {
    let mut parts = vec![];
    let zeros = f64s(c.get("crosses_x_axis_at").unwrap_or(&Value::Null));
    if !zeros.is_empty() {
        parts.push(format!("It crosses the x-axis {near}x = {}.", join(zeros.iter().map(|z| fmt(*z)).collect())));
    }
    let touches = f64s(c.get("touches_x_axis_at").unwrap_or(&Value::Null));
    if !touches.is_empty() {
        parts.push(format!("It touches the x-axis {near}x = {}.", join(touches.iter().map(|z| fmt(*z)).collect())));
    }
    // (a curve that is not a function may cross the y-axis more than once)
    let heights = heights_at_zero(c);
    if heights.len() > 1 {
        parts.push(format!("It crosses the y-axis {near}y = {}.", join(heights.iter().map(|y| fmt(*y)).collect())));
    } else if let Some(y) = c.get("crosses_y_axis_at").and_then(Value::as_f64) {
        if !zeros.iter().chain(touches.iter()).any(|z| z.abs() < 0.005) {
            parts.push(format!("It crosses the y-axis {near}y = {}.", fmt(y)));
        }
    }
    parts
}

/// Every height at which a curve crosses the y-axis, from its points.
fn heights_at_zero(c: &Value) -> Vec<f64> {
    let line: Vec<[f64; 2]> = c.get("samples").or_else(|| c.get("corners")).and_then(Value::as_array).map(|a| a.iter().map(pt2).collect()).unwrap_or_default();
    let mut out: Vec<f64> = line.windows(2).filter(|w| w[0][0] * w[1][0] < 0.0 || (w[0][0] == 0.0 && w[1][0] != 0.0)).map(|w| clean(w[0][1] - w[0][0] * (w[1][1] - w[0][1]) / (w[1][0] - w[0][0]))).collect();
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 0.02);
    out
}

/// "2 parts of it were not read", or nothing when the whole drawing was.
fn partly(result: &Value) -> String {
    match result["left_out"].as_array().map_or(0, Vec::len) {
        0 => String::new(),
        1 => ", but 1 part of it was not read".into(),
        n => format!(", but {n} parts of it were not read"),
    }
}

/// A curve told from its left end to its right end, as the eye follows it: "comes in from the
/// bottom edge at (−1.87, −5), goes up across the x-axis near x = −1 to a peak near (0, 2); goes
/// down to the solid dot at (2, −2)". None for a curve that is not a function of x (a circle): it
/// has no left to right. `told`: the dots said on the way (they are not said again).
fn left_to_right(c: &Value, span: &Value, points: &[&Value], told: &mut [bool]) -> Option<String> {
    let (sx, sy) = (f64s(&span["x"]), f64s(&span["y"]));
    let (wide, tall) = (sx[1] - sx[0], sy[1] - sy[0]);
    let straight = c["kind"] == "straight pieces";
    let near = if straight { "at" } else { "near" };
    let mut line: Vec<[f64; 2]> = c.get("samples").or_else(|| c.get("corners"))?.as_array()?.iter().map(pt2).collect();
    let (mut first, mut last) = ("start", "end");
    if pt2(&c["start"])[0] > pt2(&c["end"])[0] {
        line.reverse();
        (first, last) = (last, first);
    }
    let (p0, p1) = (pt2(&c[first]), pt2(&c[last]));
    if line.len() < 2 || p1[0] - p0[0] < 0.02 * wide || line.windows(2).any(|w| w[1][0] < w[0][0] - 0.005 * wide) {
        return None;
    }
    let height = |x: f64| line.windows(2).find(|w| w[0][0] <= x && x <= w[1][0] && w[1][0] > w[0][0]).map(|w| w[0][1] + (w[1][1] - w[0][1]) * (x - w[0][0]) / (w[1][0] - w[0][0]));
    let dot_words = |k: usize| format!("{} at {}", points[k]["kind"].as_str().unwrap_or("dot"), pt(pt2(&points[k]["coordinate"])));
    // a dot drawn at an end of the curve
    let dot_at = |p: [f64; 2]| {
        points.iter().position(|q| {
            let q = pt2(&q["coordinate"]);
            (q[0] - p[0]).abs() < 0.012 * wide && (q[1] - p[1]).abs() < 0.015 * tall
        })
    };
    let arrow = |side: &str| c["continues"].as_array().is_some_and(|a| a.iter().any(|v| v == side));
    let edge = |p: [f64; 2]| {
        let close = |a: f64, b: f64, w: f64| (a - b).abs() <= 0.012 * w;
        if close(p[0], sx[0], wide) {
            Some("left")
        } else if close(p[0], sx[1], wide) {
            Some("right")
        } else if close(p[1], sy[0], tall) {
            Some("bottom")
        } else if close(p[1], sy[1], tall) {
            Some("top")
        } else {
            None
        }
    };
    let (d0, d1) = (dot_at(p0), dot_at(p1));
    let begin = match (d0, edge(p0)) {
        (Some(k), _) => format!("starts at the {}", dot_words(k)),
        _ if arrow(first) => format!("starts with an arrow at {}", pt(p0)),
        (None, Some(e)) => format!("comes in from the {e} edge at {}", pt(p0)),
        _ => format!("starts at {}", pt(p0)),
    };
    // where it turns, or bends sharply: each ends a stretch
    let mut stops: Vec<([f64; 2], String)> = Vec::new();
    for t in c.get("turning_points").and_then(Value::as_array).into_iter().flatten() {
        let p = pt2(&t["at"]);
        let axis = if p[1] == 0.0 { ", touching the x-axis" } else if p[0].abs() < 0.005 { ", on the y-axis" } else { "" };
        stops.push((p, format!("a {} near {}{axis}", t["kind"].as_str().unwrap_or("turn"), pt(p))));
    }
    if let Some(cs) = c.get("corners").and_then(Value::as_array).filter(|cs| cs.len() > 2) {
        let cs: Vec<[f64; 2]> = cs.iter().map(pt2).collect();
        for w in cs.windows(3) {
            let (l, r) = if first == "start" { (w[0][1], w[2][1]) } else { (w[2][1], w[0][1]) };
            let kind = if w[1][1] > l && w[1][1] > r { "sharp peak" } else if w[1][1] < l && w[1][1] < r { "sharp valley" } else { "corner" };
            let axis = if w[1][0].abs() < 0.005 && w[1][1].abs() > 0.005 { ", on the y-axis" } else { "" };
            stops.push((w[1], format!("a {kind} at {}{axis}", pt(w[1]))));
        }
    }
    stops.retain(|(p, _)| p[0] > p0[0] && p[0] < p1[0]);
    stops.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    // what it goes across on the way
    let mut across: Vec<(f64, String)> = Vec::new();
    let mut dots_on = vec![];
    for (k, q) in points.iter().enumerate() {
        let q = pt2(&q["coordinate"]);
        if Some(k) != d0 && Some(k) != d1 && q[0] > p0[0] && q[0] < p1[0] && height(q[0]).is_some_and(|h| (h - q[1]).abs() < 0.015 * tall) {
            dots_on.push(q);
            told[k] = true;
            let word = points[k]["kind"].as_str().unwrap_or("dot");
            across.push((q[0], format!("{} {word} at {}", if word.starts_with('o') { "an" } else { "a" }, pt(q))));
        }
    }
    let dotted = |x: f64, y: f64| dots_on.iter().any(|d| (d[0] - x).abs() < 0.012 * wide && (d[1] - y).abs() < 0.015 * tall);
    let zeros = f64s(c.get("crosses_x_axis_at").unwrap_or(&Value::Null));
    for &z in zeros.iter().filter(|z| !dotted(**z, 0.0) && ![p0, p1].iter().any(|e| (e[0] - **z).abs() < 0.012 * wide && e[1].abs() < 0.015 * tall)) {
        across.push((z, if z.abs() < 0.005 { "both axes at the origin".into() } else { format!("the x-axis {near} x = {}", fmt(z)) }));
    }
    for z in f64s(c.get("touches_x_axis_at").unwrap_or(&Value::Null)).into_iter().filter(|z| !stops.iter().any(|(p, _)| p[0] == *z)) {
        across.push((z, format!("the x-axis, only touching it, {near} x = {}", fmt(z))));
    }
    if let Some(y) = c.get("crosses_y_axis_at").and_then(Value::as_f64)
        && !zeros.iter().any(|z| z.abs() < 0.005)
        && !stops.iter().any(|(p, _)| p[0].abs() < 0.005)
        && !dotted(0.0, y)
        && p0[0] < 0.0
        && p1[0] > 0.0
    {
        across.push((0.0, format!("the y-axis {near} y = {}", fmt(y))));
    }
    across.sort_by(|a, b| a.0.total_cmp(&b.0));
    for k in [d0, d1].into_iter().flatten() {
        told[k] = true;
    }
    let end = match (d1, edge(p1)) {
        (Some(k), _) => format!("the {}", dot_words(k)),
        _ if arrow(last) => format!("an arrow at {}", pt(p1)),
        (None, Some(e)) => format!("the {e} edge at {}", pt(p1)),
        _ => format!("{}, where it ends", pt(p1)),
    };
    stops.push((p1, end));
    let mut parts = vec![];
    let mut from = p0;
    let mut before = "";
    for (p, to) in stops {
        let rise = p[1] - from[1];
        let way = if rise.abs() < 0.004 * tall { "level" } else if rise > 0.0 { "up" } else { "down" };
        let goes = match way {
            "level" => format!("runs level at y = {}", fmt(p[1])),
            _ => format!("goes {}{way}{}", if way == before { "on " } else { "" }, if straight && parts.is_empty() { " in a straight line" } else { "" }),
        };
        let on: Vec<String> = across.iter().filter(|a| a.0 > from[0] - 1e-9 && a.0 < p[0] - 1e-9).map(|a| a.1.clone()).collect();
        across.retain(|a| a.0 >= p[0] - 1e-9);
        parts.push(format!("{goes}{} to {to}", if on.is_empty() { String::new() } else { format!(" {} {}", if on.iter().any(|w| w.contains(" dot at ")) { "through" } else { "across" }, join(on)) }));
        (from, before) = (p, way);
    }
    Some(format!("{begin}, {}", parts.join("; ")))
}

/// The graph in words: its window (and whether something was left out: the document shows this
/// sentence alone), each curve from left to right, then the dots on their own, then what was left
/// out.
pub fn describe(result: &Value) -> String {
    let span = &result["axis_span"];
    let (sx, sy) = (f64s(&span["x"]), f64s(&span["y"]));
    let mut sentences = vec![format!("The graph shows x from {} to {} and y from {} to {}{}.", fmt(sx[0]), fmt(sx[1]), fmt(sy[0]), fmt(sy[1]), partly(result))];
    if result["blank_grid"].as_bool().unwrap() {
        sentences.push("No curves or points are drawn: this is a blank grid, probably space for your answer.".into());
    }
    let points: Vec<&Value> = result["points"].as_array().unwrap().iter().collect();
    let mut told = vec![false; points.len()];
    for c in result["curves"].as_array().unwrap() {
        let color = c["color"].as_str().unwrap_or("");
        let style = format!("{}{color}", if c["dashed"].as_bool().unwrap() { "dashed " } else { "" });
        let straight = c["kind"] == "straight pieces";
        let kind = if straight { "line" } else { "curve" };
        let name = match c["label"].as_str() {
            Some(l) => format!("{l} ({style})"),
            None => a_an(&[style.as_str(), kind].iter().filter(|w| !w.is_empty()).cloned().collect::<Vec<_>>().join(" ")),
        };
        if let Some(words) = left_to_right(c, span, &points, &mut told) {
            sentences.push(format!("{name} {words}."));
            continue;
        }
        let dot_at = ["start", "end"].map(|side| {
            let s = pt2(&c[side]);
            points.iter().any(|p| { let q = pt2(&p["coordinate"]); (q[0] - s[0]).abs() < 0.03 && (q[1] - s[1]).abs() < 0.03 })
        });
        let mut more = continues(c) + &off_the_edge(c, span, dot_at);
        if straight && !vertical_corners(c) {
            more = axis_words(c, "at ").iter().map(|s| format!(" {s}")).collect::<String>() + &more;
        }
        let corners: Vec<[f64; 2]> = c.get("corners").and_then(Value::as_array).map(|a| a.iter().map(pt2).collect()).unwrap_or_default();
        if straight && vertical_corners(c) {
            let ys = || corners.iter().map(|p| p[1]);
            sentences.push(format!("{name} is a vertical line at x = {}, from y = {} to {}.{more}", fmt(corners[0][0]), fmt(ys().fold(f64::INFINITY, f64::min)), fmt(ys().fold(f64::NEG_INFINITY, f64::max))));
        } else if straight {
            sentences.push(format!("{name} is made of straight pieces joining {}.{more}", join(corners.iter().map(|p| pt(*p)).collect())));
        } else {
            let (start, end) = (pt2(&c["start"]), pt2(&c["end"]));
            let closed = start == end;
            let mut parts = vec![if closed {
                let line: Vec<[f64; 2]> = c["samples"].as_array().map(|a| a.iter().map(pt2).collect()).unwrap_or_default();
                let reach = |k: usize| (fmt(clean(line.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min))), fmt(clean(line.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max))));
                let ((l, r), (b, t)) = (reach(0), reach(1));
                format!("{name} goes around and closes: it reaches from x = {l} to {r} and from y = {b} to {t}.")
            } else {
                format!("{name} runs from {} to {}.", pt(start), pt(end))
            }];
            let turns = c["turning_points"].as_array().unwrap();
            if !turns.is_empty() && !closed {
                parts.push(format!("It turns at {}.", join(turns.iter().map(|t| format!("a {} near {}", t["kind"].as_str().unwrap(), pt(pt2(&t["at"])))).collect())));
            }
            parts.extend(axis_words(c, "near "));
            sentences.push(parts.join(" ") + &more);
        }
    }
    for (p, _) in points.iter().zip(&told).filter(|(_, told)| !**told) {
        let colour = match p["color"].as_str() {
            Some(c) if c != "black" => format!("{c} "),
            _ => String::new(),
        };
        sentences.push(format!("{} is at {}.", a_an(&format!("{colour}{}", p["kind"].as_str().unwrap())), pt(pt2(&p["coordinate"]))));
    }
    let marks = result["marks"].as_array().unwrap();
    if !marks.is_empty() {
        sentences.push(format!("Letters name these points: {}.", join(marks.iter().map(|m| format!("{} at {}", m["name"].as_str().unwrap(), pt(pt2(&m["coordinate"])))).collect())));
    }
    if let Some(left) = result["left_out"].as_array().filter(|l| !l.is_empty()) {
        let mut items: Vec<String> = left.iter().filter_map(Value::as_str).take(MOST_LEFT_OUT).map(str::to_string).collect();
        if left.len() > MOST_LEFT_OUT {
            items.push(format!("{} more", left.len() - MOST_LEFT_OUT));
        }
        sentences.push(format!("Not read: {}.", items.join("; ")));
    }
    sentences.join(" ")
}

/// How many of the parts that were left out are named.
const MOST_LEFT_OUT: usize = 12;
