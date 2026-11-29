//! A graph drawn by hand (0.8.2.2's draw.js): points put down with the keyboard, joined by
//! straight lines or smooth curves. Every height is calculated from the points, and a change
//! that would stop the drawing being a function of x is refused with the reason.
//!
//! A piece is one unbroken part of the graph, its points in order of x. A smooth point has the
//! curve pass through it without a corner; an open dot is a height the curve comes to that is
//! not on the graph. Smooth parts are monotone cubic curves (Fritsch-Carlson): between two
//! points the curve only rises or only falls, so every peak and valley is at a point that was
//! put down. A corner, a smooth point and a corner give a true parabola.

use crate::graph::say;
use serde::{Deserialize, Serialize};

const EPS: f64 = 1e-9;
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < EPS
}
fn is_false(b: &bool) -> bool {
    !*b
}
/// Whole numbers saved as 2, not 2.0, as JSON.stringify writes them.
fn js_number<S: serde::Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.fract() == 0.0 && v.abs() < 9e15 { s.serialize_i64(*v as i64) } else { s.serialize_f64(*v) }
}

/// A number as JavaScript's String(Number(...)) writes it (for numbers already rounded).
pub fn js(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if v.fract() == 0.0 && v.abs() < 1e21 {
        return format!("{}", v as i64);
    }
    format!("{v}")
}
fn fixed(v: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    let r = (v * k).round() / k;
    if r == 0.0 { 0.0 } else { r }
}
fn precision(v: f64, digits: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let mag = v.abs().log10().floor() as i32;
    let k = 10f64.powi(digits - 1 - mag);
    (v * k).round() / k
}
fn num(v: f64) -> String {
    js(fixed(v, 4)).replace('-', "minus ")
}
fn at(p: &Point) -> String {
    format!("{}, {}", num(p.x), num(p.y))
}
/// Math.sign, with 0 for 0.
fn sign(v: f64) -> i8 {
    if v > 0.0 {
        1
    } else if v < 0.0 {
        -1
    } else {
        0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Point {
    #[serde(serialize_with = "js_number")]
    pub x: f64,
    #[serde(serialize_with = "js_number")]
    pub y: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub smooth: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub open: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Piece {
    pub points: Vec<Point>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Drawing {
    pub pieces: Vec<Piece>,
}
/// One drawn function of a graph, as the .mathnb keeps it: { name, pieces, derivative? }.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct Named {
    pub name: String,
    #[serde(default)]
    pub pieces: Vec<Piece>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derivative: Option<u8>,
}

fn lo(p: &Piece) -> f64 {
    p.points[0].x
}
fn hi(p: &Piece) -> f64 {
    p.points[p.points.len() - 1].x
}
fn sorted(d: &mut Drawing) {
    d.pieces.sort_by(|a, b| {
        let k = lo(a) - lo(b);
        if k != 0.0 { k.partial_cmp(&0.0).unwrap() } else { a.points.len().cmp(&b.points.len()) }
    });
}

/// The point at exactly (x, y), as (piece, point), or None.
pub fn point_at(d: &Drawing, x: f64, y: f64) -> Option<(usize, usize)> {
    for (i, p) in d.pieces.iter().enumerate() {
        if let Some(j) = p.points.iter().position(|q| same(q.x, x) && same(q.y, y)) {
            return Some((i, j));
        }
    }
    None
}

/// The piece whose stretch of x holds this x (ends included).
pub fn piece_at(d: &Drawing, x: f64, skip_single: bool) -> Option<usize> {
    d.pieces.iter().position(|p| (!skip_single || p.points.len() > 1) && x >= lo(p) - EPS && x <= hi(p) + EPS)
}

/// The first thing wrong with a drawing, in words, or None when it is a function of x.
pub fn problem(d: &Drawing) -> Option<String> {
    for piece in &d.pieces {
        for w in piece.points.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if same(a.x, b.x) {
                return Some(format!(
                    "two points at x = {}, one above the other. A function has only one height at each x, so the line between them would be vertical",
                    num(a.x)
                ));
            }
            if b.x < a.x {
                return Some("the points of a piece must go from left to right".into());
            }
        }
    }
    for i in 0..d.pieces.len() {
        for j in i + 1..d.pieces.len() {
            let (a, b) = (&d.pieces[i], &d.pieces[j]);
            if a.points.len() > 1 && b.points.len() > 1 && lo(a).max(lo(b)) < hi(a).min(hi(b)) - EPS {
                return Some(format!(
                    "two parts of the graph over the same x, from {} to {}. A function has only one height at each x",
                    num(lo(a).max(lo(b))),
                    num(hi(a).min(hi(b)))
                ));
            }
            for (dot, other) in [(a, b), (b, a)] {
                if dot.points.len() != 1 || other.points.len() < 2 {
                    continue;
                }
                let x = dot.points[0].x;
                if x <= lo(other) + EPS || x >= hi(other) - EPS {
                    continue;
                }
                let under = other.points.iter().find(|q| same(q.x, x));
                if !under.is_some_and(|u| u.open) {
                    return Some(format!("the graph already has a height at x = {}. A function has only one height at each x", num(x)));
                }
            }
        }
    }
    // At each x where pieces meet: one solid dot at most, and no more than two pieces.
    let mut ends: Vec<(f64, Vec<&Point>)> = Vec::new();
    for piece in &d.pieces {
        let list: Vec<&Point> = if piece.points.len() == 1 { vec![&piece.points[0]] } else { vec![&piece.points[0], piece.points.last().unwrap()] };
        for q in list {
            let key = fixed(q.x, 9);
            match ends.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(q),
                None => ends.push((key, vec![q])),
            }
        }
    }
    for (x, list) in &ends {
        if list.len() > 2 {
            return Some(format!("more than two parts of the graph meet at x = {}", num(*x)));
        }
        let solid: Vec<&&Point> = list.iter().filter(|q| !q.open).collect();
        if solid.len() > 1 && !same(solid[0].y, solid[1].y) {
            return Some(format!(
                "two solid dots at x = {}, at heights {} and {}. A function has only one value at each x: one of them must be an open dot",
                num(*x),
                num(solid[0].y),
                num(solid[1].y)
            ));
        }
        if list.len() == 2 && same(list[0].y, list[1].y) {
            return Some(format!("two pieces already meet at {}", at(list[0])));
        }
    }
    None
}

/// A change that was kept: the new drawing and what the words need.
#[derive(Clone, Debug, Default)]
pub struct Done {
    pub drawing: Drawing,
    /// The piece and point it is about (piece None: the piece is gone).
    pub piece: Option<usize>,
    pub point: usize,
    pub how: &'static str,
    pub smooth: bool,
    pub open: bool,
    pub swapped: Option<(f64, f64)>,
    pub from: (f64, f64),
    pub to: (f64, f64),
}
pub type Change = Result<Done, String>;

fn accept(drawing: Drawing, mut done: Done) -> Change {
    if let Some(wrong) = problem(&drawing) {
        return Err(wrong);
    }
    done.drawing = drawing;
    Ok(done)
}
fn found(d: &Drawing, q: &Point) -> (Option<usize>, usize) {
    match point_at(d, q.x, q.y) {
        Some((p, i)) => (Some(p), i),
        None => (None, 0),
    }
}

/// Enter: a point at (x, y). Inside a piece's stretch it bends that piece there; outside every
/// piece it carries the active piece on to this point; with nothing drawn it starts one.
pub fn add_point(source: &Drawing, active: Option<usize>, x: f64, y: f64, smooth: bool) -> Change {
    let mut d = source.clone();
    let q = Point { x, y, smooth, open: false };
    if let Some(inside) = piece_at(&d, x, true) {
        let piece = &mut d.pieces[inside];
        if let Some(there) = piece.points.iter().find(|p| same(p.x, x)) {
            return Err(format!(
                "there is already a point at x = {}, at height {}. A function has only one height at each x. Move left or right, or move that point instead",
                num(x),
                num(there.y)
            ));
        }
        piece.points.push(q.clone());
        piece.points.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
        let (piece, point) = found(&d, &q);
        return accept(d, Done { piece, point, how: "bend", ..Default::default() });
    }
    let Some(a) = active.filter(|&a| a < d.pieces.len()) else {
        d.pieces.push(Piece { points: vec![q.clone()] });
        sorted(&mut d);
        let (piece, point) = found(&d, &q);
        return accept(d, Done { piece, point, how: "start", ..Default::default() });
    };
    let (plo, phi) = (lo(&d.pieces[a]), hi(&d.pieces[a]));
    let right = x > phi;
    let between = d.pieces.iter().enumerate().find(|(i, p)| {
        *i != a && if right { lo(p) >= phi - EPS && lo(p) < x } else { hi(p) <= plo + EPS && hi(p) > x }
    });
    if let Some((_, b)) = between {
        return Err(format!(
            "another piece of the graph, from x = {} to {}, lies between. Connect the pieces from the menu, or start a new piece here",
            num(lo(b)),
            num(hi(b))
        ));
    }
    if right {
        d.pieces[a].points.push(q.clone());
    } else {
        d.pieces[a].points.insert(0, q.clone());
    }
    sorted(&mut d);
    let (piece, point) = found(&d, &q);
    accept(d, Done { piece, point, how: "extend", ..Default::default() })
}

/// A new piece that starts with one point at (x, y). Where another piece ends at this x with a
/// solid dot, the new point starts as an open dot (a jump has one value).
pub fn start_piece(source: &Drawing, x: f64, y: f64) -> Change {
    let mut d = source.clone();
    let mut q = Point { x, y, ..Default::default() };
    for p in &d.pieces {
        let ends: Vec<&Point> = if p.points.len() == 1 { vec![&p.points[0]] } else { vec![&p.points[0], p.points.last().unwrap()] };
        if ends.iter().any(|e| same(e.x, x) && !e.open) {
            q.open = true;
        }
    }
    d.pieces.push(Piece { points: vec![q.clone()] });
    sorted(&mut d);
    let (piece, point) = found(&d, &q);
    accept(d, Done { piece, point, how: "start", open: q.open, ..Default::default() })
}

/// A point moved to (x, y). It stays between its neighbours.
pub fn move_point(source: &Drawing, pi: usize, qi: usize, x: f64, y: f64) -> Change {
    let mut d = source.clone();
    let Some(pts) = d.pieces.get_mut(pi).map(|p| &mut p.points) else { return Err("there is no point here".into()) };
    if qi >= pts.len() {
        return Err("there is no point here".into());
    }
    if qi > 0 && x <= pts[qi - 1].x + EPS {
        return Err(format!("the point cannot pass the point before it, at x = {}", num(pts[qi - 1].x)));
    }
    if qi + 1 < pts.len() && x >= pts[qi + 1].x - EPS {
        return Err(format!("the point cannot pass the point after it, at x = {}", num(pts[qi + 1].x)));
    }
    pts[qi].x = x;
    pts[qi].y = y;
    let q = pts[qi].clone();
    sorted(&mut d);
    let (piece, point) = found(&d, &q);
    accept(d, Done { piece, point, ..Default::default() })
}

pub fn delete_point(source: &Drawing, pi: usize, qi: usize) -> Change {
    let mut d = source.clone();
    if d.pieces.get(pi).is_none_or(|p| qi >= p.points.len()) {
        return Err("there is no point here".into());
    }
    d.pieces[pi].points.remove(qi);
    let left = !d.pieces[pi].points.is_empty();
    if !left {
        d.pieces.remove(pi);
    }
    accept(d, Done { piece: left.then_some(pi), ..Default::default() })
}

/// Smooth curve or sharp corner at a point in the middle of a piece.
pub fn toggle_smooth(source: &Drawing, pi: usize, qi: usize) -> Change {
    let mut d = source.clone();
    let Some(pts) = d.pieces.get_mut(pi).map(|p| &mut p.points).filter(|p| qi < p.len()) else { return Err("there is no point here".into()) };
    if qi == 0 || qi == pts.len() - 1 {
        return Err("this is an end of the piece. Smooth or sharp is for a point with the curve on both sides".into());
    }
    pts[qi].smooth = !pts[qi].smooth;
    let smooth = pts[qi].smooth;
    accept(d, Done { piece: Some(pi), point: qi, smooth, ..Default::default() })
}

/// Open dot or solid dot. Making a dot solid where another piece has its solid dot at the same
/// x makes that one open, since the function has one value there.
pub fn toggle_open(source: &Drawing, pi: usize, qi: usize) -> Change {
    let mut d = source.clone();
    if d.pieces.get(pi).is_none_or(|p| qi >= p.points.len()) {
        return Err("there is no point here".into());
    }
    let mut swapped = None;
    let q = d.pieces[pi].points[qi].clone();
    if q.open {
        d.pieces[pi].points[qi].open = false;
        for (i, p) in d.pieces.iter_mut().enumerate() {
            for (j, other) in p.points.iter_mut().enumerate() {
                if (i, j) != (pi, qi) && same(other.x, q.x) && !other.open && !same(other.y, q.y) {
                    other.open = true;
                    swapped = Some((other.x, other.y));
                }
            }
        }
    } else {
        d.pieces[pi].points[qi].open = true;
    }
    let open = d.pieces[pi].points[qi].open;
    accept(d, Done { piece: Some(pi), point: qi, open, swapped, ..Default::default() })
}

/// Piece pi joined to the piece after it by a line (or curve) between their ends.
pub fn connect(source: &Drawing, pi: usize) -> Change {
    let mut d = source.clone();
    if pi + 1 >= d.pieces.len() {
        return Err("there is no piece after this one to connect to".into());
    }
    let end = d.pieces[pi].points.last().unwrap().clone();
    let start = d.pieces[pi + 1].points[0].clone();
    if same(end.x, start.x) && !same(end.y, start.y) {
        return Err(format!(
            "the two pieces meet at x = {} at different heights: that is a jump. A line joining them would be vertical, and a function cannot have one",
            num(end.x)
        ));
    }
    if start.x < end.x - EPS {
        return Err("the next piece starts before this one ends".into());
    }
    let mut a = d.pieces[pi].points.clone();
    let mut b = d.pieces[pi + 1].points.clone();
    a.last_mut().unwrap().open = false;
    b[0].open = false;
    if same(end.x, start.x) {
        b.remove(0);
    }
    a.extend(b);
    d.pieces.splice(pi..pi + 2, [Piece { points: a }]);
    accept(d, Done { piece: Some(pi), from: (end.x, end.y), to: (start.x, start.y), ..Default::default() })
}

// ---------- the function a drawing is ----------

fn clamp(slope: f64, secant: f64) -> f64 {
    if secant == 0.0 || slope * secant <= 0.0 {
        0.0
    } else if slope.abs() > 3.0 * secant.abs() {
        3.0 * secant
    } else {
        slope
    }
}

/// A part between neighbouring points: y = c0 + c1 t + c2 t^2 + c3 t^3, t = x - x0.
#[derive(Clone, Debug)]
pub struct Part {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub d0: f64,
    pub d1: f64,
    pub secant: f64,
    pub c: [f64; 4],
}
fn parts_of(pts: &[Point]) -> Vec<Part> {
    let n = pts.len();
    if n < 2 {
        return vec![];
    }
    let h: Vec<f64> = (0..n - 1).map(|i| pts[i + 1].x - pts[i].x).collect();
    let m: Vec<f64> = (0..n - 1).map(|i| (pts[i + 1].y - pts[i].y) / h[i]).collect();
    // The one slope at a smooth point: 0 at a peak or a valley, otherwise between the two sides'.
    let shared: Vec<Option<f64>> = (0..n)
        .map(|i| {
            if !pts[i].smooth || i == 0 || i == n - 1 {
                return None;
            }
            if m[i - 1] * m[i] <= 0.0 {
                return Some(0.0);
            }
            let w1 = 2.0 * h[i] + h[i - 1];
            let w2 = h[i] + 2.0 * h[i - 1];
            Some((w1 + w2) / (w1 / m[i - 1] + w2 / m[i]))
        })
        .collect();
    let tidy = |v: f64| if v.abs() < 1e-12 { 0.0 } else { v };
    m.iter()
        .enumerate()
        .map(|(i, &secant)| {
            let (d0, d1) = match (shared[i], shared[i + 1]) {
                (None, None) => (secant, secant),
                (None, Some(d1)) => (clamp(2.0 * secant - d1, secant), d1),
                (Some(d0), None) => (d0, clamp(2.0 * secant - d0, secant)),
                (Some(a), Some(b)) => (a, b),
            };
            let c2 = (3.0 * secant - 2.0 * d0 - d1) / h[i];
            let c3 = (d0 + d1 - 2.0 * secant) / (h[i] * h[i]);
            Part { x0: pts[i].x, x1: pts[i + 1].x, y0: pts[i].y, y1: pts[i + 1].y, d0, d1, secant, c: [pts[i].y, d0, tidy(c2), tidy(c3)] }
        })
        .collect()
}
fn value_on(c: &[f64; 4], x0: f64, x: f64) -> f64 {
    let t = x - x0;
    c[0] + t * (c[1] + t * (c[2] + t * c[3]))
}

/// A part's formula: y = A x^3 + B x^2 + C x + D.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub kind: &'static str,
    pub text: String,
    pub from: f64,
    pub to: f64,
    /// Its slope when it is a straight line.
    pub slope: Option<f64>,
}
fn formula_of(c: &[f64; 4], a: f64, x1: f64) -> Formula {
    let [c0, c1, c2, c3] = *c;
    let coef = [c3, c2 - 3.0 * c3 * a, c1 - 2.0 * c2 * a + 3.0 * c3 * a * a, c0 - c1 * a + c2 * a * a - c3 * a * a * a].map(|v| fixed(v, 4));
    let names = ["x^3", "x^2", "x", ""];
    let mut text = String::new();
    for (i, &v) in coef.iter().enumerate() {
        if v == 0.0 {
            continue;
        }
        let size = v.abs();
        let body = format!("{}{}", if size == 1.0 && !names[i].is_empty() { String::new() } else { js(size) }, names[i]);
        if text.is_empty() {
            text = format!("{}{body}", if v < 0.0 { "-" } else { "" });
        } else {
            text += &format!(" {} {body}", if v < 0.0 { '-' } else { '+' });
        }
    }
    let kind = if coef[0] != 0.0 {
        "a cubic curve"
    } else if coef[1] != 0.0 {
        "a parabola"
    } else if coef[2] != 0.0 {
        "a straight line"
    } else {
        "a flat line"
    };
    Formula {
        kind,
        text: format!("y = {}", if text.is_empty() { "0" } else { &text }),
        from: a,
        to: x1,
        slope: if coef[0] != 0.0 || coef[1] != 0.0 { None } else { Some(coef[2]) },
    }
}

/// The height (or its limit) at one x.
#[derive(Clone, Debug, PartialEq)]
pub struct Lim {
    pub defined: bool,
    pub hole: bool,
    pub y: f64,
}
const NONE: Lim = Lim { defined: false, hole: false, y: f64::NAN };

/// A point of interest of a drawn function (draw.js's landmark kinds).
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    /// "origin", "x-axis", "y-axis", "endpoint", "maximum", "minimum", "corner".
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub touches: bool,
    pub included: bool,
    pub start: bool,
    pub slope_left: f64,
    pub slope_right: f64,
}
fn mark(kind: &'static str, x: f64, y: f64) -> Mark {
    Mark { kind, x, y, touches: false, included: false, start: false, slope_left: 0.0, slope_right: 0.0 }
}
fn root(out: &mut Vec<Mark>, x: f64, touches: bool) {
    let o = same(x, 0.0);
    out.push(Mark { touches, ..mark(if o { "origin" } else { "x-axis" }, if o { 0.0 } else { x }, 0.0) });
}

/// A dot the picture shows and graph mode sounds.
#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub open: bool,
    pub x: f64,
    pub y: f64,
    pub jump: bool,
    pub hole: bool,
    pub single: bool,
    pub away: bool,
}
impl Dot {
    pub fn kind(&self) -> &'static str {
        if self.open { "open dot" } else { "solid dot" }
    }
}

/// A polynomial stretch of a drawn function (or of its derivative).
#[derive(Clone, Debug)]
pub struct Seg {
    pub x0: f64,
    pub x1: f64,
    pub c: [f64; 4],
}

/// What graph mode needs to trace, play and describe a drawing or its derivative: exact numbers.
#[derive(Clone, Debug)]
pub enum Shape {
    Drawn(Drawn),
    Derived(Derived),
}

#[derive(Clone, Debug)]
pub struct Drawn {
    pieces: Vec<(Vec<Point>, Vec<Part>)>,
}

#[derive(Clone, Debug)]
pub struct Knot {
    x: f64,
    l: Option<f64>,
    r: Option<f64>,
    meets: bool,
    defined: bool,
}
#[derive(Clone, Debug)]
pub struct Derived {
    segs: Vec<Seg>,
    knots: Vec<Knot>,
    runs: Vec<usize>,
}

impl Drawn {
    pub fn new(d: &Drawing) -> Drawn {
        Drawn { pieces: d.pieces.iter().filter(|p| !p.points.is_empty()).map(|p| (p.points.clone(), parts_of(&p.points))).collect() }
    }
    fn holding(&self, x: f64) -> Vec<usize> {
        (0..self.pieces.len()).filter(|&i| x >= self.pieces[i].0[0].x - EPS && x <= self.pieces[i].0.last().unwrap().x + EPS).collect()
    }
    pub fn limit_at(&self, x: f64) -> Lim {
        let here = self.holding(x);
        if here.is_empty() {
            return NONE;
        }
        let points: Vec<(usize, usize)> = here.iter().filter_map(|&i| self.pieces[i].0.iter().position(|q| same(q.x, x)).map(|j| (i, j))).collect();
        if let Some(&(i, j)) = points.iter().find(|&&(i, j)| !self.pieces[i].0[j].open) {
            return Lim { defined: true, hole: false, y: self.pieces[i].0[j].y };
        }
        if let Some(&(i, j)) = points.first() {
            let n = self.pieces[here[0]].0.len();
            let inner = here.len() == 1 && i == here[0] && j != 0 && j != n - 1;
            let meet = here.len() == 2 && points.len() == 2 && same(self.pieces[points[0].0].0[points[0].1].y, self.pieces[points[1].0].0[points[1].1].y);
            let y = self.pieces[i].0[j].y;
            return if inner || meet { Lim { defined: false, hole: true, y } } else { NONE };
        }
        match self.pieces[here[0]].1.iter().find(|s| x >= s.x0 && x <= s.x1) {
            Some(s) => Lim { defined: true, hole: false, y: value_on(&s.c, s.x0, x) },
            None => NONE,
        }
    }
    fn part_at(&self, x: f64) -> Option<&Part> {
        self.pieces.iter().find_map(|p| p.1.iter().find(|t| x >= t.x0 - EPS && x <= t.x1 + EPS))
    }
    pub fn landmarks(&self) -> Vec<Mark> {
        let mut out = Vec::new();
        for (pi, (pts, parts)) in self.pieces.iter().enumerate() {
            let n = pts.len();
            for (i, q) in pts.iter().enumerate() {
                let before = if i > 0 { parts.get(i - 1) } else { None };
                let after = parts.get(i);
                let end = i == 0 || i == n - 1;
                let shared = self.pieces.iter().enumerate().any(|(o, p)| o != pi && p.0.iter().any(|r| same(r.x, q.x)));
                if end && n > 1 && !shared {
                    out.push(Mark { included: !q.open, start: i == 0, ..mark("endpoint", q.x, q.y) });
                }
                if !end {
                    let (b, a) = (before.unwrap(), after.unwrap());
                    if !q.open && b.secant > 0.0 && a.secant < 0.0 {
                        out.push(mark("maximum", q.x, q.y));
                    }
                    if !q.open && b.secant < 0.0 && a.secant > 0.0 {
                        out.push(mark("minimum", q.x, q.y));
                    }
                    if (b.d1 - a.d0).abs() > 1e-9 {
                        out.push(Mark { slope_left: precision(b.d1, 6), slope_right: precision(a.d0, 6), ..mark("corner", q.x, q.y) });
                    }
                }
                let flat = [before, after].iter().any(|s| s.is_some_and(|s| s.y0 == 0.0 && s.y1 == 0.0));
                if q.y == 0.0 && !q.open && !flat {
                    let touches = !end && before.unwrap().secant * after.unwrap().secant < 0.0;
                    root(&mut out, q.x, touches);
                }
            }
            // Crossings between points: each part only rises or only falls, so one at most.
            for s in parts {
                if s.y0 * s.y1 >= 0.0 {
                    continue;
                }
                let (mut a, mut b) = (s.x0, s.x1);
                if s.c[2] == 0.0 && s.c[3] == 0.0 {
                    a = s.x0 - s.y0 / s.secant;
                    b = a;
                }
                let mut k = 0;
                while k < 80 && b - a > 1e-13 {
                    let mid = (a + b) / 2.0;
                    if sign(value_on(&s.c, s.x0, mid)) == sign(s.y0) {
                        a = mid;
                    } else {
                        b = mid;
                    }
                    k += 1;
                }
                root(&mut out, precision((a + b) / 2.0, 12), false);
            }
        }
        let zero = self.limit_at(0.0);
        if zero.defined && zero.y != 0.0 {
            out.push(mark("y-axis", 0.0, zero.y));
        }
        out.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
        out
    }
    pub fn dots(&self) -> Vec<Dot> {
        let all: Vec<(usize, usize)> = self.pieces.iter().enumerate().flat_map(|(i, p)| (0..p.0.len()).map(move |j| (i, j))).collect();
        let mut out = Vec::new();
        for (pi, (pts, _)) in self.pieces.iter().enumerate() {
            for (i, q) in pts.iter().enumerate() {
                let end = i == 0 || i == pts.len() - 1;
                let others: Vec<&Point> = all.iter().filter(|&&(a, b)| (a, b) != (pi, i) && same(self.pieces[a].0[b].x, q.x)).map(|&(a, b)| &self.pieces[a].0[b]).collect();
                if !q.open && pts.len() > 1 && others.is_empty() {
                    continue;
                }
                let jump = others.iter().any(|r| !same(r.y, q.y))
                    && end
                    && pts.len() > 1
                    && others.len() == 1
                    && self.holding(q.x).iter().filter(|&&o| self.pieces[o].0.len() > 1).count() == 2;
                out.push(Dot {
                    open: q.open,
                    x: q.x,
                    y: q.y,
                    jump,
                    hole: q.open && !end,
                    single: pts.len() == 1,
                    away: !q.open && pts.len() == 1 && others.iter().any(|r| r.open),
                });
            }
        }
        out
    }
    pub fn segs(&self) -> Vec<Seg> {
        self.pieces.iter().flat_map(|p| p.1.iter().map(|s| Seg { x0: s.x0, x1: s.x1, c: s.c })).collect()
    }
    /// A solid point inside a piece (not an end, not open): where the drawing has a slope.
    pub fn solid_at(&self, x: f64) -> bool {
        self.pieces.iter().any(|p| p.0.iter().enumerate().any(|(i, q)| same(q.x, x) && i > 0 && i < p.0.len() - 1 && !q.open))
    }
    pub fn formulas(&self) -> Vec<Formula> {
        let mut out: Vec<Formula> = Vec::new();
        for p in &self.pieces {
            let mut mine: Vec<Formula> = Vec::new();
            for s in &p.1 {
                let f = formula_of(&s.c, s.x0, s.x1);
                match mine.last_mut() {
                    Some(last) if last.text == f.text => last.to = f.to,
                    _ => mine.push(f),
                }
            }
            out.extend(mine);
        }
        out
    }
    /// The slopes on each side of a point: (left, right).
    pub fn slopes_at(&self, pi: usize, qi: usize) -> (Option<f64>, Option<f64>) {
        match self.pieces.get(pi) {
            Some(p) => (if qi > 0 { p.1.get(qi - 1).map(|s| s.d1) } else { None }, p.1.get(qi).map(|s| s.d0)),
            None => (None, None),
        }
    }
}

impl Derived {
    /// The derivative of a drawing (or of its derivative): exact, since every part is a
    /// polynomial. At a sharp corner the two sides have different slopes, so the derivative
    /// jumps: two open dots. It has no value at the ends of a piece either.
    pub fn of(f: &Shape) -> Derived {
        let mut segs: Vec<Seg> = f.segs().iter().map(|s| Seg { x0: s.x0, x1: s.x1, c: [s.c[1], 2.0 * s.c[2], 3.0 * s.c[3], 0.0] }).collect();
        segs.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap());
        let mut xs: Vec<f64> = Vec::new();
        for s in &segs {
            for x in [s.x0, s.x1] {
                if !xs.contains(&x) {
                    xs.push(x);
                }
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let knots: Vec<Knot> = xs
            .iter()
            .map(|&x| {
                let left = segs.iter().find(|s| same(s.x1, x));
                let right = segs.iter().find(|s| same(s.x0, x));
                let l = left.map(|s| Self::value(s, s.x1));
                let r = right.map(|s| Self::value(s, s.x0));
                let meets = matches!((l, r), (Some(a), Some(b)) if (a - b).abs() < 1e-9);
                Knot { x, l, r, meets, defined: meets && f.solid_at(x) }
            })
            .collect();
        let mut runs: Vec<usize> = Vec::new();
        for (i, s) in segs.iter().enumerate() {
            let k = knots.iter().find(|o| same(o.x, s.x0)).unwrap();
            runs.push(if i > 0 && k.meets { runs[i - 1] } else { runs.last().map_or(0, |r| r + 1) });
        }
        Derived { segs, knots, runs }
    }
    fn value(s: &Seg, x: f64) -> f64 {
        let v = value_on(&s.c, s.x0, x);
        if v.abs() < 1e-12 { 0.0 } else { precision(v, 12) }
    }
    fn inside(&self, x: f64) -> Option<&Seg> {
        self.segs.iter().find(|s| x > s.x0 + EPS && x < s.x1 - EPS)
    }
    pub fn limit_at(&self, x: f64) -> Lim {
        if let Some(s) = self.inside(x) {
            return Lim { defined: true, hole: false, y: Self::value(s, x) };
        }
        let Some(k) = self.knots.iter().find(|o| same(o.x, x)) else { return NONE };
        if k.defined {
            return Lim { defined: true, hole: false, y: k.r.unwrap() };
        }
        if k.meets { Lim { defined: false, hole: true, y: k.r.unwrap() } } else { NONE }
    }
    pub fn landmarks(&self) -> Vec<Mark> {
        let mut out = Vec::new();
        let tidy = |x: f64| precision(x, 12);
        for s in &self.segs {
            const N: usize = 48;
            let xs: Vec<f64> = (0..N - 1).map(|i| s.x0 + ((s.x1 - s.x0) * (i + 1) as f64) / N as f64).collect();
            let ys: Vec<f64> = xs.iter().map(|&x| value_on(&s.c, s.x0, x)).collect();
            if ys.iter().all(|v| v.abs() < 1e-12) {
                continue; // lying on the x-axis: no single crossing
            }
            for i in 0..ys.len() {
                let a = ys[i];
                let b = ys.get(i + 1).copied();
                let p = if i > 0 { Some(ys[i - 1]) } else { None };
                if a.abs() < 1e-12 && p.unwrap_or(1.0).abs() > 1e-12 {
                    root(&mut out, tidy(xs[i]), sign(p.unwrap_or(0.0)) == sign(b.unwrap_or(0.0)));
                }
                if let Some(b) = b
                    && a.abs() >= 1e-12
                    && b.abs() >= 1e-12
                    && sign(a) != sign(b)
                {
                    let (mut lo2, mut hi2) = (xs[i], xs[i + 1]);
                    for _ in 0..80 {
                        let mid = (lo2 + hi2) / 2.0;
                        if sign(value_on(&s.c, s.x0, mid)) == sign(a) {
                            lo2 = mid;
                        } else {
                            hi2 = mid;
                        }
                    }
                    root(&mut out, tidy((lo2 + hi2) / 2.0), false);
                }
                // A turn inside the part (the derivative of a cubic part is a parabola).
                if let (Some(p), Some(b)) = (p, b)
                    && ((a > p && a > b) || (a < p && a < b))
                {
                    let peak = a > p;
                    let (mut lo2, mut hi2) = (xs[i - 1], xs[i + 1]);
                    for _ in 0..60 {
                        let u = lo2 + (hi2 - lo2) / 3.0;
                        let v = hi2 - (hi2 - lo2) / 3.0;
                        if (value_on(&s.c, s.x0, u) > value_on(&s.c, s.x0, v)) == peak {
                            hi2 = v;
                        } else {
                            lo2 = u;
                        }
                    }
                    let x = fixed((lo2 + hi2) / 2.0, 7);
                    out.push(mark(if peak { "maximum" } else { "minimum" }, x, Self::value(s, x)));
                }
            }
        }
        for (i, k) in self.knots.iter().enumerate() {
            let first = i == 0 || k.l.is_none();
            let last = k.r.is_none();
            if first || last {
                let y = if first { k.r.or(k.l) } else { k.l };
                out.push(Mark { included: false, start: first, ..mark("endpoint", k.x, y.unwrap_or(f64::NAN)) });
                continue;
            }
            if !k.defined {
                continue; // a jump or a hole: said by its dots
            }
            let left = self.segs.iter().find(|s| same(s.x1, k.x)).unwrap();
            let right = self.segs.iter().find(|s| same(s.x0, k.x)).unwrap();
            let r = k.r.unwrap();
            let d = (right.x1 - right.x0) / 100.0;
            let e = (left.x1 - left.x0) / 100.0;
            let before = value_on(&left.c, left.x0, k.x - e) - r;
            let after = value_on(&right.c, right.x0, k.x + d) - r;
            if before < -1e-12 && after < -1e-12 {
                out.push(mark("maximum", k.x, r));
            }
            if before > 1e-12 && after > 1e-12 {
                out.push(mark("minimum", k.x, r));
            }
            let slope_left = left.c[1] + 2.0 * left.c[2] * (left.x1 - left.x0);
            let slope_right = right.c[1];
            if (slope_left - slope_right).abs() > 1e-9 {
                out.push(Mark { slope_left: precision(slope_left, 6), slope_right: precision(slope_right, 6), ..mark("corner", k.x, r) });
            }
            if r == 0.0 && (before.abs() > 1e-12 || after.abs() > 1e-12) {
                root(&mut out, k.x, before * after > 0.0);
            }
        }
        let zero = self.limit_at(0.0);
        if zero.defined && zero.y != 0.0 {
            out.push(mark("y-axis", 0.0, zero.y));
        }
        out.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
        out
    }
    /// Open dots: both sides of every jump, every hole, and the two ends.
    pub fn dots(&self) -> Vec<Dot> {
        let mut out = Vec::new();
        let dot = |x: f64, y: f64, jump: bool, hole: bool| Dot { open: true, x, y, jump, hole, single: false, away: false };
        for k in &self.knots {
            if k.defined {
                continue;
            }
            if k.meets {
                out.push(dot(k.x, k.r.unwrap(), false, true));
            } else if let (Some(l), Some(r)) = (k.l, k.r) {
                out.push(dot(k.x, l, true, false));
                out.push(dot(k.x, r, true, false));
            } else {
                out.push(dot(k.x, k.l.or(k.r).unwrap(), false, false));
            }
        }
        out
    }
    pub fn formulas(&self) -> Vec<Formula> {
        let mut out: Vec<Formula> = Vec::new();
        for (i, s) in self.segs.iter().enumerate() {
            let g = formula_of(&s.c, s.x0, s.x1);
            match out.last_mut() {
                Some(last) if i > 0 && self.runs[i] == self.runs[i - 1] && last.text == g.text => last.to = g.to,
                _ => out.push(g),
            }
        }
        out
    }
}

impl Shape {
    pub fn drawn(d: &Drawing) -> Shape {
        Shape::Drawn(Drawn::new(d))
    }
    pub fn derivative(&self) -> Shape {
        Shape::Derived(Derived::of(self))
    }
    pub fn limit_at(&self, x: f64) -> Lim {
        match self {
            Shape::Drawn(d) => d.limit_at(x),
            Shape::Derived(d) => d.limit_at(x),
        }
    }
    pub fn landmarks(&self) -> Vec<Mark> {
        match self {
            Shape::Drawn(d) => d.landmarks(),
            Shape::Derived(d) => d.landmarks(),
        }
    }
    pub fn dots(&self) -> Vec<Dot> {
        match self {
            Shape::Drawn(d) => d.dots(),
            Shape::Derived(d) => d.dots(),
        }
    }
    pub fn formulas(&self) -> Vec<Formula> {
        match self {
            Shape::Drawn(d) => d.formulas(),
            Shape::Derived(d) => d.formulas(),
        }
    }
    pub fn segs(&self) -> Vec<Seg> {
        match self {
            Shape::Drawn(d) => d.segs(),
            Shape::Derived(d) => d.segs.clone(),
        }
    }
    pub fn solid_at(&self, x: f64) -> bool {
        match self {
            Shape::Drawn(d) => d.solid_at(x),
            Shape::Derived(d) => d.limit_at(x).defined,
        }
    }
    pub fn formula_at(&self, x: f64) -> Option<Formula> {
        match self {
            Shape::Drawn(d) => d.part_at(x).map(|s| formula_of(&s.c, s.x0, s.x1)),
            Shape::Derived(d) => d.segs.iter().find(|t| x >= t.x0 - EPS && x <= t.x1 + EPS).map(|s| formula_of(&s.c, s.x0, s.x1)),
        }
    }
    /// Where it starts and ends.
    pub fn bounds(&self) -> (f64, f64) {
        match self {
            Shape::Drawn(d) => {
                let xs = d.pieces.iter().flat_map(|p| p.0.iter().map(|q| q.x));
                let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
                for x in xs {
                    a = a.min(x);
                    b = b.max(x);
                }
                if a.is_finite() { (a, b) } else { (0.0, 0.0) }
            }
            Shape::Derived(d) => match (d.segs.first(), d.segs.last()) {
                (Some(f), Some(l)) => (f.x0, l.x1),
                _ => (0.0, 0.0),
            },
        }
    }
    /// The unbroken stretch that holds x (-1: none), so the picture lifts its pen at a jump.
    pub fn piece(&self, x: f64) -> i64 {
        match self {
            Shape::Drawn(d) => d.pieces.iter().position(|p| p.0.len() > 1 && x >= p.0[0].x - EPS && x <= p.0.last().unwrap().x + EPS).map_or(-1, |i| i as i64),
            Shape::Derived(d) => d.segs.iter().position(|s| x >= s.x0 - EPS && x <= s.x1 + EPS).map_or(-1, |i| d.runs[i] as i64),
        }
    }
}

/// A drawing in words, for "describe" and for the graph's line in the document
/// (graph-edit.js describeDrawn).
pub fn describe_drawn(f: &Shape) -> Vec<String> {
    let marks = f.landmarks();
    let dots = f.dots();
    let list = |kind: &str| marks.iter().filter(|l| l.kind == kind).collect::<Vec<_>>();
    let mut parts = Vec::new();
    let zeros: Vec<&Mark> = marks.iter().filter(|l| l.kind == "x-axis" || l.kind == "origin").collect();
    let crossing: Vec<String> = zeros.iter().filter(|l| !l.touches).map(|l| say(l.x)).collect();
    let touching: Vec<String> = zeros.iter().filter(|l| l.touches).map(|l| say(l.x)).collect();
    if !crossing.is_empty() {
        parts.push(format!("crosses the x-axis at x = {}", crossing.join(", ")));
    }
    if !touching.is_empty() {
        parts.push(format!("touches the x-axis at x = {}", touching.join(", ")));
    }
    if let Some(y) = list("y-axis").first().or(list("origin").first()) {
        parts.push(format!("crosses the y-axis at y = {}", say(y.y)));
    }
    for l in list("maximum") {
        parts.push(format!("peak at {}, {}", say(l.x), say(l.y)));
    }
    for l in list("minimum") {
        parts.push(format!("valley at {}, {}", say(l.x), say(l.y)));
    }
    let mut jumps: Vec<f64> = Vec::new();
    for d in dots.iter().filter(|d| d.jump) {
        if !jumps.contains(&d.x) {
            jumps.push(d.x);
        }
    }
    for x in jumps {
        parts.push(format!("jump at x = {}", say(x)));
    }
    for d in dots.iter().filter(|o| o.hole) {
        parts.push(format!("hole at {}, {}", say(d.x), say(d.y)));
    }
    for l in list("corner") {
        parts.push(format!("sharp corner at {}, {}", say(l.x), say(l.y)));
    }
    for l in list("endpoint") {
        parts.push(format!("{} at {}, {}{}", if l.start { "starts" } else { "ends" }, say(l.x), say(l.y), if l.included { "" } else { ", not including that point" }));
    }
    for d in dots.iter().filter(|o| !o.jump && o.single) {
        parts.push(format!("{} at {}, {}", d.kind(), say(d.x), say(d.y)));
    }
    parts
}

/// The next free letter for a drawn function: f, g, h, then p, q, r ...
pub fn next_name(taken: &[String]) -> String {
    "fghpqrsuvw".chars().map(|c| c.to_string()).find(|n| !taken.contains(n)).unwrap_or_else(|| format!("f{}", taken.len() + 1))
}

/// Every number written in a plain-text function, in order: (value, start, end) in bytes. A
/// negative number put in by changing one is written (-2), and read back as minus 2.
pub fn numbers_in(text: &str) -> Vec<(f64, usize, usize)> {
    let re = crate::re(r"\(-(\d+(?:\.\d+)?)\)|\d+(?:\.\d+)?");
    re.captures_iter(text)
        .map(|c| {
            let m = c.get(0).unwrap();
            let v = match c.get(1) {
                Some(n) => -n.as_str().parse::<f64>().unwrap(),
                None => m.as_str().parse().unwrap(),
            };
            (v, m.start(), m.end())
        })
        .collect()
}

/// The same text with its n-th number changed to value.
pub fn set_number(text: &str, n: usize, value: f64) -> String {
    let Some(&(_, start, end)) = numbers_in(text).get(n) else { return text.to_string() };
    let v = fixed(value, 6);
    let written = if v < 0.0 { format!("({})", js(v)) } else { js(v) };
    format!("{}{written}{}", &text[..start], &text[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parabola_from_corner_smooth_corner() {
        // corner (-2, 4), smooth (0, 0), corner (2, 4): y = x^2 exactly, worked by hand
        let mut d = Drawing::default();
        for (x, y, s) in [(-2.0, 4.0, false), (0.0, 0.0, true), (2.0, 4.0, false)] {
            let active = if d.pieces.is_empty() { None } else { Some(0) };
            d = add_point(&d, active, x, y, s).unwrap().drawing;
        }
        let f = Shape::drawn(&d);
        assert_eq!(f.limit_at(1.0).y, 1.0);
        assert_eq!(f.limit_at(-1.5).y, 2.25);
        assert_eq!(f.formulas().len(), 1, "the two halves are one parabola");
        assert_eq!(f.formulas()[0].text, "y = x^2");
        // its derivative is y = 2x, with no value at the ends
        let d1 = f.derivative();
        assert_eq!(d1.limit_at(1.0).y, 2.0);
        assert!(!d1.limit_at(2.0).defined);
    }
}
