//! Drawing on a graph with the keyboard (Ctrl+D in graph mode).
//! Two keys do most of it: Enter puts a point where the cursor is (the points are joined as
//! they are put down), and M opens a menu of everything else that can be done at that place,
//! each with its own key named. The maths is in draw.rs; this is the keys and the words.

use super::{GKey, GraphMode, Out};
use crate::draw::{self, Done, Drawing, Named, Shape};
use crate::equation::{latex_to_plain, plain_to_latex};
use crate::graph::{self, Function, FunctionRecord, GraphRecord, Span, say};
use crate::sound::Engine;

/// The graph can grow to minus 100 .. 100.
const LIMIT: f64 = 100.0;

fn ex(v: f64) -> String {
    graph::format_number(if v.abs() < 1e-9 { 0.0 } else { v }).replace('-', "minus ")
}
fn pt(x: f64, y: f64) -> String {
    format!("{}, {}", ex(x), ex(y))
}
fn round6(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}
/// A line's slope in words: "slope 2, rising".
fn line_slope_words(m: f64) -> String {
    let r = (m * 1e4).round() / 1e4;
    if r == 0.0 { "flat, slope 0".into() } else { format!("slope {}, {}", ex(r), if r > 0.0 { "rising" } else { "falling" }) }
}
fn say1(s: impl Into<String>) -> Vec<Out> {
    vec![Out::Say(s.into())]
}

pub struct Grab {
    piece: usize,
    point: usize,
    before: GraphRecord,
    from: (f64, f64),
    role: &'static str,
}
pub struct Tune {
    i: usize,
    text: String,
    n: usize,
    before: GraphRecord,
}

/// What the question box is asking for.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum AskFor {
    #[default]
    Secant,
    Equation(Option<usize>),
    Size,
    /// The height c of a horizontal line y = c.
    HorizontalLine,
    /// An x to go to.
    GoTo,
}

#[derive(Default)]
pub struct Editor {
    pub on: bool,
    /// The drawn function that Enter draws on (f, g, ...), and its piece that Enter carries on.
    which: usize,
    active: Option<usize>,
    /// New points joined by smooth curves (R away from a point), else by straight lines.
    smooth: bool,
    grab: Option<Grab>,
    tune: Option<Tune>,
    edge: Option<GKey>,
    /// The graph as it was before each change, for undo, and when that was (the clock).
    history: Vec<GraphRecord>,
    pub(super) stamps: Vec<u32>,
    future: Vec<GraphRecord>,
    before: Vec<draw::Mark>,
}
impl Editor {
    fn reset(&mut self) {
        let on = self.on;
        *self = Editor::default();
        self.on = on;
    }
    pub fn busy(&self) -> bool {
        self.grab.is_some() || self.tune.is_some()
    }
}

fn is_arrow(k: GKey) -> bool {
    matches!(k, GKey::Left | GKey::Right | GKey::Up | GKey::Down)
}

/// What is different in graph `to` compared with graph `from`, in words, so that undo and redo
/// say what they did: "the point at 1, 2 is taken away".
fn change_words(from: &GraphRecord, to: &GraphRecord) -> String {
    let points = |g: &GraphRecord| -> Vec<(String, (f64, f64))> {
        graph::drawings_of(g).iter().flat_map(|d| d.pieces.iter().flat_map(move |p| p.points.iter().map(move |q| (format!("{}:{},{}", d.name, q.x, q.y), (q.x, q.y))))).collect()
    };
    let (a, b) = (points(from), points(to));
    let gone: Vec<(f64, f64)> = a.iter().filter(|(k, _)| !b.iter().any(|(j, _)| j == k)).map(|p| p.1).collect();
    let back: Vec<(f64, f64)> = b.iter().filter(|(k, _)| !a.iter().any(|(j, _)| j == k)).map(|p| p.1).collect();
    match (gone.len(), back.len()) {
        (1, 1) => return format!("the point at {} is at {} again", pt(gone[0].0, gone[0].1), pt(back[0].0, back[0].1)),
        (1, 0) => return format!("the point at {} is taken away", pt(gone[0].0, gone[0].1)),
        (0, 1) => return format!("the point at {} is back", pt(back[0].0, back[0].1)),
        (n, 0) if n > 0 => return format!("{n} points are taken away"),
        (0, n) if n > 0 => return format!("{n} points are back"),
        (n, _) if n > 0 => return "the drawing is as it was before".into(),
        _ => {}
    }
    let (ea, eb): (Vec<&String>, Vec<&String>) = (from.functions.iter().map(|f| &f.latex).collect(), to.functions.iter().map(|f| &f.latex).collect());
    if eb.len() < ea.len() {
        return "the equation is taken away".into();
    }
    if eb.len() > ea.len() {
        return "the equation is back".into();
    }
    if ea != eb {
        return "the equation is as it was before".into();
    }
    let derivatives = |g: &GraphRecord| -> u32 {
        graph::drawings_of(g).iter().map(|d| d.derivative.unwrap_or(0) as u32).sum::<u32>() + g.functions.iter().map(|f| f.derivative.unwrap_or(0) as u32).sum::<u32>()
    };
    if derivatives(to) < derivatives(from) {
        return "the derivative curve is taken away".into();
    }
    if derivatives(to) > derivatives(from) {
        return "the derivative curve is back".into();
    }
    if from.span != to.span {
        return format!(
            "the graph shows x from {} to {} and y from {} to {} again",
            ex(to.span.x[0]),
            ex(to.span.x[1]),
            ex(to.span.y[0]),
            ex(to.span.y[1])
        );
    }
    let as_eq = |g: &GraphRecord| g.rest.get("asEquation").and_then(|v| v.as_bool()).unwrap_or(false);
    if as_eq(from) != as_eq(to) {
        return format!("the document shows the {} again", if as_eq(to) { "equation" } else { "description" });
    }
    let (na, nb) = (graph::drawings_of(from).len(), graph::drawings_of(to).len());
    if na != nb {
        return if nb < na { "the new function is taken away".into() } else { "the function is back".into() };
    }
    "the change to the point".into()
}

/// Plain text or LaTeX, as LaTeX.
fn to_latex(text: &str) -> Result<String, String> {
    if text.contains('\\') { Ok(text.to_string()) } else { plain_to_latex(text).map_err(|e| e.0) }
}

impl GraphMode {
    pub fn editing(&self) -> bool {
        self.edit.on
    }
    /// The points put down, for the picture: (x, y, smooth, open, on the function being drawn on).
    pub fn drawn_points(&self) -> Vec<(f64, f64, bool, bool, bool)> {
        self.drawings()
            .iter()
            .enumerate()
            .flat_map(|(n, d)| {
                let mine = n == self.edit.which;
                d.pieces.iter().flat_map(move |p| p.points.iter().map(move |q| (q.x, q.y, q.smooth, q.open, mine)))
            })
            .collect()
    }
    pub(super) fn drawings(&self) -> Vec<Named> {
        graph::drawings_of(&self.record)
    }
    fn drawing(&self) -> Drawing {
        Drawing { pieces: self.drawings().get(self.edit.which).map(|d| d.pieces.clone()).unwrap_or_default() }
    }
    fn shape(&self) -> Shape {
        Shape::drawn(&self.drawing())
    }
    /// Letters already used by a drawn function or by an equation written as g(x) = ...
    fn taken(&self) -> Vec<String> {
        let mut t: Vec<String> = self.drawings().iter().map(|d| d.name.clone()).collect();
        let re = crate::re(r"^([a-zA-Z])\(x\)");
        for f in &self.base {
            if !f.latex.is_empty()
                && let Some(c) = re.captures(&f.label)
            {
                t.push(c[1].to_string());
            }
        }
        t
    }
    fn name(&self) -> String {
        self.drawings().get(self.edit.which).map(|d| d.name.clone()).unwrap_or_else(|| draw::next_name(&self.taken()))
    }
    /// "g(x): " before what is said, once there is more than one drawn function.
    fn tag(&self) -> String {
        if self.drawings().len() > 1 { format!("{}(x): ", self.name()) } else { String::new() }
    }
    fn with_drawings(&self, list: Vec<Named>) -> GraphRecord {
        let mut r = self.record.clone();
        r.rest.remove("drawing");
        r.rest.insert("drawings".into(), serde_json::to_value(list).unwrap());
        r
    }
    /// The graph with the function being drawn on changed to these pieces.
    fn with_drawing(&mut self, d: Drawing) -> GraphRecord {
        let mut list = self.drawings();
        if let Some(n) = list.get_mut(self.edit.which) {
            n.pieces = d.pieces;
        } else {
            list.push(Named { name: draw::next_name(&self.taken()), pieces: d.pieces, derivative: None });
            self.edit.which = list.len() - 1;
        }
        self.with_drawings(list)
    }
    /// The graph's own key ("drawn:0", "eq:1", "d1:eq:1") of the selected function.
    pub(super) fn selected_key(&self) -> String {
        self.keys
            .get(self.index)
            .and_then(|k| k.strip_prefix('f'))
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|i| self.base_keys.get(i).cloned())
            .unwrap_or_default()
    }
    /// Tab went to another function: when it is a drawn one, Enter now draws on that one.
    pub(super) fn follow(&mut self) {
        if !self.edit.on {
            return;
        }
        if let Some(i) = self.selected_key().strip_prefix("drawn:").and_then(|n| n.parse::<usize>().ok())
            && i != self.edit.which
        {
            self.edit.which = i;
            let x = if self.tracing { self.x } else { self.free.0 };
            self.edit.active = self.nearest_piece(x);
        }
    }

    fn nearest_piece(&self, x: f64) -> Option<usize> {
        let mut best = None;
        let mut far = f64::INFINITY;
        for (i, p) in self.drawing().pieces.iter().enumerate() {
            let (a, b) = (p.points[0].x, p.points.last().unwrap().x);
            let d = if x < a { a - x } else if x > b { x - b } else { 0.0 };
            if d < far {
                far = d;
                best = Some(i);
            }
        }
        best
    }

    /// The cursor, as a free point (after stepping along a curve it is where the step ended).
    fn cursor(&mut self) -> (f64, f64) {
        if self.tracing {
            let y = if self.functions.is_empty() { f64::NAN } else { self.f().y(self.x) };
            self.free = (round6(self.x), if y.is_finite() { round6(y) } else { 0.0 });
            self.tracing = false;
        }
        self.free
    }
    fn on_point(&mut self) -> Option<(usize, usize)> {
        let (x, y) = self.cursor();
        draw::point_at(&self.drawing(), x, y)
    }

    // ---------- changing the graph ----------

    /// The functions, window and points of interest again from the record.
    pub(super) fn reload(&mut self, select: Option<&str>, engine: &mut Engine) {
        let (base, keys) = graph::base_of(&self.record);
        self.span = self.record.span.clone();
        engine.set_window(self.span.x, self.span.y);
        // A tangent, normal or secant line belongs to its function by the function's key, not its
        // place: drawing f(x) puts it first, and the line must stay with y = x^2 - 4 (it was
        // moved to f(x), where it had no point, and was lost).
        let old_keys = std::mem::take(&mut self.base_keys);
        self.lines.retain_mut(|l| match old_keys.get(l.of).and_then(|k| keys.iter().position(|n| n == k)) {
            Some(p) => {
                l.of = p;
                true
            }
            None => false,
        });
        let moved = |i: usize| old_keys.get(i).and_then(|k| keys.iter().position(|n| n == k));
        self.diff = self.diff.and_then(|(a, b, s)| Some((moved(a)?, moved(b)?, s)));
        self.base = base;
        self.base_keys = keys;
        let keep = select
            .and_then(|k| self.base_keys.iter().position(|b| b == k))
            .map(|p| format!("f{p}"))
            .unwrap_or_else(|| self.keys.get(self.index).cloned().unwrap_or_else(|| "f0".into()));
        self.rebuild(&keep);
        if self.functions.is_empty() {
            self.tracing = false;
        }
    }
    /// Show a graph without keeping it as a step (while a point is being moved).
    fn apply(&mut self, rec: GraphRecord, select: Option<&str>, engine: &mut Engine) {
        self.record = rec;
        self.reload(select, engine);
    }
    /// The graph's own words, and the document told.
    fn settle(&mut self) -> Out {
        // A graph read from a page keeps the words it came with, next to what is drawn on it.
        if !self.record.rest.contains_key("read") && self.base.iter().any(|f| f.sampled.is_some()) {
            self.record.rest.insert("read".into(), serde_json::Value::String(self.record.summary.clone()));
        }
        let as_eq = self.record.rest.get("asEquation").and_then(|v| v.as_bool()).unwrap_or(false);
        self.record.summary = if as_eq { self.equation_words() } else { self.description() };
        Out::Changed
    }
    fn remember(&mut self, rec: GraphRecord) {
        self.edit.history.push(rec);
        let t = self.tick_clock();
        self.edit.stamps.push(t);
        if self.edit.history.len() > 100 {
            self.edit.history.remove(0);
            self.edit.stamps.remove(0);
        }
        self.edit.future.clear();
    }
    fn commit(&mut self, rec: GraphRecord, select: Option<&str>, engine: &mut Engine) -> Out {
        self.remember(self.record.clone());
        self.apply(rec, select, engine);
        self.settle()
    }
    /// A change from draw.rs: kept, or refused with its reason.
    fn change(&mut self, r: draw::Change, engine: &mut Engine) -> Result<(Done, Out), Vec<Out>> {
        match r {
            Err(reason) => Err(say1(format!("Not possible: {reason}."))),
            Ok(done) => {
                self.edit.before = self.shape().landmarks();
                let rec = self.with_drawing(done.drawing.clone());
                let key = format!("drawn:{}", self.edit.which);
                let o = self.commit(rec, Some(&key), engine);
                Ok((done, o))
            }
        }
    }

    /// The graph as its equations, for its line in the document: each drawn part's formula with
    /// where it applies, and each equation as written.
    fn equation_words(&self) -> String {
        let parts: Vec<String> = self
            .base
            .iter()
            .map(|f| match &f.shape {
                Some(s) => {
                    let fs: Vec<String> = s.formulas().iter().map(|p| format!("{} from x = {} to {}", p.text, graph::format_number(p.from), graph::format_number(p.to))).collect();
                    format!("{}: {}", f.label, if fs.is_empty() { "single points only".to_string() } else { fs.join("; ") })
                }
                None => f.label.clone(),
            })
            .collect();
        if parts.is_empty() {
            return self.description();
        }
        let s = &self.span;
        format!("{}. Shown for x from {} to {} and y from {} to {}.", parts.join(". "), say(s.x[0]), say(s.x[1]), say(s.y[0]), say(s.y[1]))
    }
    /// The menu: the document's line shows the equation, or the description again.
    fn swap_words(&mut self, engine: &mut Engine) -> Vec<Out> {
        let was = self.record.rest.get("asEquation").and_then(|v| v.as_bool()).unwrap_or(false);
        let mut rec = self.record.clone();
        rec.rest.insert("asEquation".into(), serde_json::Value::Bool(!was));
        let o = self.commit(rec, None, engine);
        let words = format!("The document now shows the {}: {}", if was { "description" } else { "equation" }, self.record.summary);
        vec![o, Out::Say(words)]
    }

    /// Peaks and valleys that this change made: " Peak at 1, 2."
    fn news(&self) -> String {
        let turn = |l: &draw::Mark| l.kind == "maximum" || l.kind == "minimum";
        let had = |l: &draw::Mark| self.edit.before.iter().any(|b| b.kind == l.kind && b.x == l.x && b.y == l.y);
        self.shape()
            .landmarks()
            .iter()
            .filter(|l| turn(l) && !had(l))
            .map(|l| format!(" {} at {}.", if l.kind == "maximum" { "Peak" } else { "Valley" }, pt(l.x, l.y)))
            .collect()
    }
    /// How two neighbouring points are joined: " Line from 0, 1: slope 2, rising."
    fn join_words(&self, from: (f64, f64), to: (f64, f64), both: bool) -> String {
        let Some(f) = self.shape().formula_at((from.0 + to.0) / 2.0) else { return String::new() };
        let ends = format!("from {}{}", pt(from.0, from.1), if both { format!(" to {}", pt(to.0, to.1)) } else { String::new() });
        match f.slope {
            Some(m) => format!(" Line {ends}: {}.", line_slope_words(m)),
            None => format!(" Smooth curve {ends}."),
        }
    }
    /// What a point is: "Point at 1, 2, sharp corner, a peak."
    fn point_words(&self, (piece, point): (usize, usize), lead: &str) -> String {
        let d = self.drawing();
        let pts = &d.pieces[piece].points;
        let q = &pts[point];
        let mut words = Vec::new();
        if !lead.is_empty() {
            words.push(format!("{lead}{}", pt(q.x, q.y)));
        }
        if q.open {
            words.push("open dot".to_string());
        }
        if pts.len() == 1 {
            words.push("a single dot".into());
        } else if point == 0 {
            words.push("start of a piece".into());
        } else if point == pts.len() - 1 {
            words.push("end of a piece".into());
        } else {
            let shape = self.shape();
            let (l, r) = match &shape {
                Shape::Drawn(dr) => dr.slopes_at(piece, point),
                _ => (None, None),
            };
            let corner = (l.unwrap_or(0.0) - r.unwrap_or(0.0)).abs() > 1e-9;
            words.push(if corner { "sharp corner" } else if q.smooth { "smooth" } else { "on a straight line" }.into());
            if let Some(t) = shape.landmarks().iter().find(|l| l.x == q.x && (l.kind == "maximum" || l.kind == "minimum")) {
                words.push(if t.kind == "maximum" { "a peak" } else { "a valley" }.into());
            }
        }
        words.join(", ")
    }
    /// Said after the position while moving freely: the cursor is on a point of the drawing.
    pub(super) fn hint(&self) -> String {
        if !self.edit.on {
            return String::new();
        }
        match draw::point_at(&self.drawing(), self.free.0, self.free.1) {
            Some(on) => format!(". Your point: {}", self.point_words(on, "")),
            None => String::new(),
        }
    }

    fn put(&mut self, engine: &mut Engine) -> Vec<Out> {
        let (x, y) = self.cursor();
        let r = draw::add_point(&self.drawing(), self.edit.active, x, y, self.edit.smooth);
        let (done, o) = match self.change(r, engine) {
            Ok(v) => v,
            Err(e) => return e,
        };
        self.edit.active = done.piece;
        let p = done.piece.unwrap_or(0);
        let pts = &done.drawing.pieces[p].points;
        let q = &pts[done.point];
        engine.step(x, y, self.boundary(), None);
        let mut words = format!("{}Point at {}.", self.tag(), pt(q.x, q.y));
        match done.how {
            "start" => words += &format!(" Move and press Enter again: a {} will join the two points.", if self.edit.smooth { "smooth curve" } else { "line" }),
            "extend" => {
                let o = if done.point > 0 { &pts[done.point - 1] } else { &pts[done.point + 1] };
                words += &self.join_words((o.x, o.y), (q.x, q.y), false);
            }
            _ => {
                let (a, b) = (&pts[done.point - 1], &pts[done.point + 1]);
                words += &format!(" It bends the graph between {} and {}.", pt(a.x, a.y), pt(b.x, b.y));
            }
        }
        words += &self.news();
        vec![o, Out::Say(words)]
    }

    fn new_piece(&mut self, engine: &mut Engine) -> Vec<Out> {
        let (x, y) = self.cursor();
        let r = draw::start_piece(&self.drawing(), x, y);
        let (done, o) = match self.change(r, engine) {
            Ok(v) => v,
            Err(e) => return e,
        };
        self.edit.active = done.piece;
        engine.step(x, y, self.boundary(), None);
        let words = format!(
            "{}New piece started at {}{}. Move and press Enter for its next point.",
            self.tag(),
            pt(x, y),
            if done.open { ", as an open dot, because the other piece has its solid dot at this x" } else { "" }
        );
        vec![o, Out::Say(words)]
    }

    fn remove(&mut self, engine: &mut Engine) -> Vec<Out> {
        let Some(on) = self.on_point() else { return say1("No point here to delete. Period and comma go to the next and previous point.") };
        let q = self.drawing().pieces[on.0].points[on.1].clone();
        let r = draw::delete_point(&self.drawing(), on.0, on.1);
        let (done, o) = match self.change(r, engine) {
            Ok(v) => v,
            Err(e) => return e,
        };
        self.edit.active = done.piece.or_else(|| self.nearest_piece(q.x));
        vec![o, Out::Say(format!("Point at {} deleted.{}", pt(q.x, q.y), self.news()))]
    }

    fn smooth(&mut self, engine: &mut Engine) -> Vec<Out> {
        let Some(on) = self.on_point() else {
            self.edit.smooth = !self.edit.smooth;
            return say1(if self.edit.smooth { "New points will be joined by smooth curves." } else { "New points will be joined by straight lines." });
        };
        let r = draw::toggle_smooth(&self.drawing(), on.0, on.1);
        let (done, o) = match self.change(r, engine) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let (x, y) = self.cursor();
        vec![o, Out::Say(format!("{} {}.{}", if done.smooth { "Smooth curve through" } else { "Sharp corner at" }, pt(x, y), self.news()))]
    }

    fn open_dot(&mut self, engine: &mut Engine) -> Vec<Out> {
        let Some(on) = self.on_point() else { return say1("Move onto a point first. Period and comma go to the next and previous point.") };
        let r = draw::toggle_open(&self.drawing(), on.0, on.1);
        let (done, o) = match self.change(r, engine) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let (x, y) = self.cursor();
        engine.step(x, y, self.boundary(), None);
        let words = if done.open {
            format!("Open dot at {}: the curve comes to this height, but the point is not on the graph.", pt(x, y))
        } else {
            format!(
                "Solid dot at {}.{}",
                pt(x, y),
                done.swapped.map(|(a, b)| format!(" The dot at {} is now open, because a function has one value at each x.", pt(a, b))).unwrap_or_default()
            )
        };
        vec![o, Out::Say(words)]
    }

    /// The two pieces to join from here: the piece ending at this point and the next, the piece
    /// starting here and the one before, or the pieces on each side of the cursor.
    fn gap_here(&mut self) -> Option<usize> {
        let on = self.on_point();
        let x = self.cursor().0;
        let pieces = self.drawing().pieces;
        if let Some((p, q)) = on {
            if q == pieces[p].points.len() - 1 && p + 1 < pieces.len() {
                return Some(p);
            }
            if q == 0 && p > 0 {
                return Some(p - 1);
            }
        }
        (0..pieces.len().saturating_sub(1)).find(|&i| x >= pieces[i].points.last().unwrap().x - 1e-9 && x <= pieces[i + 1].points[0].x + 1e-9)
    }

    fn join(&mut self, i: Option<usize>, engine: &mut Engine) -> Vec<Out> {
        let i = match i {
            Some(i) => i,
            None => match self.gap_here() {
                Some(i) => i,
                None => usize::MAX,
            },
        };
        let r = draw::connect(&self.drawing(), i);
        let (done, o) = match self.change(r, engine) {
            Ok(v) => v,
            Err(e) => return e,
        };
        self.edit.active = done.piece;
        vec![o, Out::Say(format!("Connected.{}{}", self.join_words(done.from, done.to, true), self.news()))]
    }

    fn formula(&mut self) -> Vec<Out> {
        let x = self.cursor().0;
        say1(match self.shape().formula_at(x) {
            Some(f) => format!(
                "From x = {} to {} this is {}: {}.{}",
                ex(f.from),
                ex(f.to),
                f.kind,
                f.text,
                if f.slope.is_none() { " The numbers are rounded to four decimals." } else { "" }
            ),
            None => "No drawn line or curve at this x.".into(),
        })
    }

    /// The drawn function being drawn on, taken off the graph (its derivatives go with it).
    fn erase(&mut self, engine: &mut Engine) -> Vec<Out> {
        let name = self.name();
        let mut list = self.drawings();
        if self.edit.which < list.len() {
            list.remove(self.edit.which);
        }
        let rec = self.with_drawings(list);
        let o = self.commit(rec, None, engine);
        self.edit.which = self.edit.which.saturating_sub(1);
        let x = self.cursor().0;
        self.edit.active = self.nearest_piece(x);
        vec![o, Out::Say(format!("{name}(x) is erased. Ctrl+Z brings it back."))]
    }

    /// Another function to draw on the same graph: g(x) next to f(x).
    fn new_function(&mut self, engine: &mut Engine) -> Vec<Out> {
        let mut list = self.drawings();
        let at = match list.iter().position(|d| d.pieces.is_empty()) {
            Some(a) => a,
            None => {
                list.push(Named { name: draw::next_name(&self.taken()), pieces: vec![], derivative: None });
                list.len() - 1
            }
        };
        let name = list[at].name.clone();
        let rec = self.with_drawings(list);
        let o = self.commit(rec, None, engine);
        self.edit.which = at;
        self.edit.active = None;
        vec![o, Out::Say(format!("New function {name}(x). Enter puts its first point. Later, Tab goes between the functions."))]
    }

    /// The derivative of the selected function as a curve of its own: none, f', f' and f'', none.
    pub(super) fn derive(&mut self, order: Option<u8>, engine: &mut Engine) -> Vec<Out> {
        let key = self.selected_key();
        let base_key = key.strip_prefix("d1:").or_else(|| key.strip_prefix("d2:")).unwrap_or(&key).to_string();
        let (kind, n) = base_key.split_once(':').unwrap_or(("", ""));
        let Ok(i) = n.parse::<usize>() else { return say1("Go to a drawn function or an equation first: Tab goes between the functions.") };
        if kind != "drawn" && kind != "eq" {
            return say1("Go to a drawn function or an equation first: Tab goes between the functions.");
        }
        let name = self.base_keys.iter().position(|k| *k == base_key).map(|p| self.base[p].label.trim_end_matches(", drawn").to_string()).unwrap_or_default();
        let (rec, next) = if kind == "drawn" {
            let mut list = self.drawings();
            let next = order.unwrap_or((list[i].derivative.unwrap_or(0) + 1) % 3);
            list[i].derivative = (next > 0).then_some(next);
            (self.with_drawings(list), next)
        } else {
            let mut rec = self.record.clone();
            let next = order.unwrap_or((rec.functions[i].derivative.unwrap_or(0) + 1) % 3);
            rec.functions[i].derivative = (next > 0).then_some(next);
            (rec, next)
        };
        let select = if next > 0 { format!("d{next}:{base_key}") } else { base_key.clone() };
        let o = self.commit(rec, Some(&select), engine);
        if next == 0 {
            return vec![o, Out::Say(format!("The derivatives of {name} are taken away."))];
        }
        let first = self.f().shape.as_ref().and_then(|s| draw::describe_drawn(s).into_iter().next()).map(|w| format!(" It {w}.")).unwrap_or_default();
        vec![
            o,
            Out::Say(format!(
                "Added the {}derivative of {name}, and it is selected: Space plays it, Tab goes on to the next function.{first}",
                if next == 2 { "second " } else { "" }
            )),
        ]
    }

    pub(super) fn undo(&mut self, back: bool, engine: &mut Engine) -> Vec<Out> {
        let item = if back { self.edit.history.pop() } else { self.edit.future.pop() };
        let Some(item) = item else { return say1(if back { "Nothing to undo." } else { "Nothing to redo." }) };
        let was = self.record.clone();
        if back {
            self.edit.future.push(was.clone());
            self.edit.stamps.pop();
        } else {
            self.edit.history.push(was.clone());
            let t = self.tick_clock();
            self.edit.stamps.push(t);
        }
        self.apply(item, None, engine);
        let what = change_words(&was, &self.record);
        let n_drawings = self.drawings().len();
        self.edit.which = self.edit.which.min(n_drawings.saturating_sub(1));
        let x = self.cursor().0;
        self.edit.active = self.nearest_piece(x);
        let n: usize = self.drawings().iter().map(|d| d.pieces.iter().map(|p| p.points.len()).sum::<usize>()).sum();
        vec![
            Out::Changed,
            Out::Say(format!("{}: {what}. {n} {} drawn.", if back { "Undone" } else { "Redone" }, if n == 1 { "point" } else { "points" })),
        ]
    }

    /// Period and comma while editing: the next and previous point that was put down.
    fn next_point(&mut self, dir: i32, engine: &mut Engine) -> Option<Vec<Out>> {
        let d = self.drawing();
        let mut all: Vec<(f64, f64, usize, usize)> =
            d.pieces.iter().enumerate().flat_map(|(i, p)| p.points.iter().enumerate().map(move |(j, q)| (q.x, q.y, i, j))).collect();
        if all.is_empty() {
            return None;
        }
        all.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.partial_cmp(&b.1).unwrap()));
        let (x, y) = self.cursor();
        let after = |o: &&(f64, f64, usize, usize)| o.0 > x + 1e-9 || ((o.0 - x).abs() <= 1e-9 && o.1 > y + 1e-9);
        let before = |o: &&(f64, f64, usize, usize)| o.0 < x - 1e-9 || ((o.0 - x).abs() <= 1e-9 && o.1 < y - 1e-9);
        let next = if dir > 0 { all.iter().find(after) } else { all.iter().filter(before).last() };
        let Some(&(nx, ny, pi, qi)) = next else {
            return Some(say1(if dir > 0 { "No more points to the right." } else { "No more points to the left." }));
        };
        self.free = (nx, ny);
        self.edit.active = Some(pi);
        engine.step(nx, ny, self.boundary(), None);
        Some(say1(format!("{}.", self.point_words((pi, qi), "Point at "))))
    }

    // ---------- moving a point (G) ----------

    fn turn_at(&self, x: f64) -> &'static str {
        match self.shape().landmarks().iter().find(|l| l.x == x && (l.kind == "maximum" || l.kind == "minimum")) {
            Some(t) if t.kind == "maximum" => "peak",
            Some(_) => "valley",
            None => "",
        }
    }
    fn start_grab(&mut self) -> Vec<Out> {
        let Some(on) = self.on_point() else { return say1("Move onto a point first. Period and comma go to the next and previous point.") };
        let role = self.turn_at(self.free.0);
        self.edit.grab = Some(Grab { piece: on.0, point: on.1, before: self.record.clone(), from: self.free, role });
        say1(format!("Moving the point at {}. Arrow keys move it, Enter puts it down, Escape puts it back.", pt(self.free.0, self.free.1)))
    }
    fn move_grab(&mut self, dx: f64, dy: f64, engine: &mut Engine) -> Vec<Out> {
        let [x0, x1] = self.span.x;
        let [y0, y1] = self.span.y;
        let x = round6((self.free.0 + dx * self.step).clamp(x0, x1));
        let y = round6((self.free.1 + dy * self.step).clamp(y0, y1));
        if x == self.free.0 && y == self.free.1 {
            return say1("Edge of the graph.");
        }
        let (gp, gq) = {
            let g = self.edit.grab.as_ref().unwrap();
            (g.piece, g.point)
        };
        let done = match draw::move_point(&self.drawing(), gp, gq, x, y) {
            Ok(d) => d,
            Err(reason) => return say1(format!("Not possible: {reason}.")),
        };
        let rec = self.with_drawing(done.drawing.clone());
        let key = format!("drawn:{}", self.edit.which);
        self.apply(rec, Some(&key), engine);
        self.free = (x, y);
        engine.step(x, y, self.boundary(), None);
        let role = self.turn_at(x);
        let g = self.edit.grab.as_mut().unwrap();
        g.piece = done.piece.unwrap_or(gp);
        g.point = done.point;
        let was = g.role;
        g.role = role;
        let change = if role != was {
            if role.is_empty() { format!(" No longer a {was}.") } else { format!(" Now a {role}.") }
        } else {
            String::new()
        };
        say1(format!("{}.{change}", pt(x, y)))
    }
    fn drop_grab(&mut self, keep: bool, engine: &mut Engine) -> Vec<Out> {
        let Some(grab) = self.edit.grab.take() else { return vec![] };
        let key = format!("drawn:{}", self.edit.which);
        if !keep {
            self.apply(grab.before, Some(&key), engine);
            self.free = grab.from;
            return say1(format!("Put back at {}.", pt(grab.from.0, grab.from.1)));
        }
        let mut out = Vec::new();
        if self.record != grab.before {
            self.remember(grab.before.clone());
            out.push(self.settle());
        }
        self.edit.active = Some(grab.piece);
        engine.step(self.free.0, self.free.1, self.boundary(), None);
        out.push(Out::Say(format!("{}.", self.point_words((grab.piece, grab.point), "Point at "))));
        out
    }

    // ---------- equations: add, change, remove, play with the numbers ----------

    /// The graph with these functions (dots that belonged to a function go: they are its ends).
    fn with_functions(&self, list: Vec<FunctionRecord>) -> GraphRecord {
        let mut r = self.record.clone();
        r.functions = list;
        r.points.retain(|p| p.get("function").is_none_or(|v| v.is_null()));
        r
    }
    fn label_of(&self, i: usize) -> String {
        let key = format!("eq:{i}");
        self.base_keys
            .iter()
            .position(|k| *k == key)
            .map(|p| self.base[p].label.clone())
            .unwrap_or_else(|| latex_to_plain(&self.record.functions[i].latex))
    }
    fn ask_equation(&mut self, i: Option<usize>) -> Vec<Out> {
        self.asking = super::AskFor::Equation(i);
        let old = i.map(|i| latex_to_plain(&self.record.functions[i].latex)).unwrap_or_default();
        vec![Out::Ask {
            title: if i.is_none() { "Add an equation" } else { "Change the equation" }.into(),
            prompt: "A function, such as y = x^2 - 3, sin(2x), or A = 1200 - 4y^2 (y across)".into(),
            default: old,
        }]
    }
    pub(super) fn answer_equation(&mut self, i: Option<usize>, text: &str, engine: &mut Engine) -> Result<Vec<Out>, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Write a function of x.".into());
        }
        let latex = to_latex(text)?;
        let f = Function::from_latex(&latex)?;
        let mut list = self.record.functions.clone();
        let at = match i {
            None => {
                list.push(FunctionRecord { latex: latex.clone(), derivative: None, rest: Default::default() });
                list.len() - 1
            }
            Some(i) => {
                list[i].latex = latex.clone();
                i
            }
        };
        let rec = self.with_functions(list);
        let o = self.commit(rec, Some(&format!("eq:{at}")), engine);
        Ok(vec![o, Out::Say(format!("{} {}. Space plays it, T plays with its numbers.", if i.is_none() { "Added" } else { "Changed to" }, f.label))])
    }
    fn remove_equation(&mut self, i: usize, engine: &mut Engine) -> Vec<Out> {
        let label = self.label_of(i);
        let mut list = self.record.functions.clone();
        list.remove(i);
        let rec = self.with_functions(list);
        let o = self.commit(rec, None, engine);
        vec![o, Out::Say(format!("Removed {label}."))]
    }

    /// T: the equation's numbers become dials. Left and Right choose one, Up and Down turn it.
    fn start_tune(&mut self, i: Option<usize>, engine: &mut Engine) -> Vec<Out> {
        if self.record.functions.is_empty() {
            return say1("There is no equation in this graph yet. E adds one.");
        }
        let i = i.or_else(|| self.selected_key().strip_prefix("eq:").and_then(|n| n.parse().ok())).unwrap_or(0);
        let text = latex_to_plain(&self.record.functions[i].latex);
        let numbers = draw::numbers_in(&text);
        if numbers.is_empty() {
            return say1(format!("{} has no numbers to change. Change the equation from the menu to write some in, such as 1x^2 + 0.", self.label_of(i)));
        }
        self.cursor();
        self.edit.tune = Some(Tune { i, text, n: 0, before: self.record.clone() });
        self.reload(Some(&format!("eq:{i}")), engine);
        let c = numbers.len();
        say1(format!(
            "Playing with the numbers of {}. It has {c} {}. {}Up and Down change it by the step, Space plays the curve, Escape when done. {}",
            self.label_of(i),
            if c == 1 { "number" } else { "numbers" },
            if c > 1 { "Left and Right choose a number, " } else { "" },
            self.number_words()
        ))
    }
    fn number_words(&self) -> String {
        let t = self.edit.tune.as_ref().unwrap();
        let numbers = draw::numbers_in(&t.text);
        let (v, start, end) = numbers[t.n];
        // The term it is in (2x^2 for the 2 in front and for the power), when that is more than the number.
        let from = t.text[..start].rfind(' ').map(|p| p + 1).unwrap_or(0);
        let to = t.text[end..].find(' ').map(|p| p + end).unwrap_or(t.text.len());
        let term = &t.text[from..to];
        format!(
            "Number {} of {}: {}{}.",
            t.n + 1,
            numbers.len(),
            ex(v),
            if term != &t.text[start..end] { format!(", in {term}") } else { String::new() }
        )
    }
    fn turn(&mut self, dir: f64, engine: &mut Engine) -> Vec<Out> {
        let (i, text, n) = {
            let t = self.edit.tune.as_ref().unwrap();
            (t.i, t.text.clone(), t.n)
        };
        let value = round6(draw::numbers_in(&text)[n].0 + dir * self.step);
        let new_text = draw::set_number(&text, n, value);
        let f = match plain_to_latex(&new_text).map_err(|e| e.0).and_then(|l| Function::from_latex(&l).map(|f| (l, f))) {
            Ok(v) => v,
            Err(e) => return say1(format!("Not possible: {e}")),
        };
        let mut list = self.record.functions.clone();
        list[i].latex = f.0;
        self.edit.tune.as_mut().unwrap().text = new_text;
        let rec = self.with_functions(list);
        self.apply(rec, Some(&format!("eq:{i}")), engine);
        // The curve's height where the cursor is, as its tone: it is heard moving up and down.
        let y = self.f().y(self.free.0);
        if y.is_finite() {
            engine.step(self.free.0, y, self.boundary(), None);
        }
        say1(format!("{}. {}", ex(value), f.1.label))
    }
    fn end_tune(&mut self, announce: bool) -> Vec<Out> {
        let Some(t) = self.edit.tune.take() else { return vec![] };
        let mut out = Vec::new();
        if self.record != t.before {
            self.remember(t.before.clone());
            out.push(self.settle());
        }
        if announce {
            out.push(Out::Say(format!("Done. {}.", self.label_of(t.i))));
        }
        out
    }

    // ---------- the size of the graph ----------

    fn resize(&mut self, span: Span, words: String, engine: &mut Engine) -> Vec<Out> {
        let mut rec = self.record.clone();
        rec.span = span.clone();
        let o = self.commit(rec, None, engine);
        self.free = (self.free.0.clamp(span.x[0], span.x[1]), self.free.1.clamp(span.y[0], span.y[1]));
        let outside = self
            .drawings()
            .iter()
            .flat_map(|d| d.pieces.iter().flat_map(|p| p.points.iter()))
            .filter(|q| q.x < span.x[0] || q.x > span.x[1] || q.y < span.y[0] || q.y > span.y[1])
            .count();
        let tail = if outside > 0 { format!(" {outside} {} now outside it.", if outside == 1 { "point is" } else { "points are" }) } else { String::new() };
        vec![o, Out::Say(format!("{words}{tail}"))]
    }
    fn ask_size(&mut self) -> Vec<Out> {
        self.asking = super::AskFor::Size;
        let s = &self.span;
        vec![Out::Ask {
            title: "Size of the graph".into(),
            prompt: "x from, x to, y from, y to".into(),
            default: format!("{}, {}, {}, {}", draw::js(s.x[0]), draw::js(s.x[1]), draw::js(s.y[0]), draw::js(s.y[1])),
        }]
    }
    pub(super) fn answer_size(&mut self, text: &str, engine: &mut Engine) -> Result<Vec<Out>, String> {
        let t = text.replace('−', "-");
        let n: Vec<f64> = crate::re(r"[\s,;]+|\bto\b").split(&t).filter(|s| !s.is_empty()).map(|s| s.parse::<f64>().unwrap_or(f64::NAN)).collect();
        if n.len() != 4 || !n.iter().all(|v| v.is_finite()) {
            return Err("Write four numbers: x from, x to, y from, y to. For example -10, 10, -5, 5.".into());
        }
        if n[0] >= n[1] || n[2] >= n[3] {
            return Err("Each \"from\" must be less than its \"to\".".into());
        }
        if n.iter().any(|v| v.abs() > LIMIT) {
            return Err(format!("The graph can go from minus {LIMIT} to {LIMIT}."));
        }
        let words = format!("The graph now shows x from {} to {} and y from {} to {}.", ex(n[0]), ex(n[1]), ex(n[2]), ex(n[3]));
        Ok(self.resize(Span { x: [n[0], n[1]], y: [n[2], n[3]] }, words, engine))
    }

    /// An arrow key at the edge: the first press says so, the second makes the graph bigger.
    fn at_edge(&mut self, k: GKey, engine: &mut Engine) -> Option<Vec<Out>> {
        if self.tracing {
            return None; // stepping along a curve: the first arrow key leaves it, as always
        }
        let (dx, dy, name) = match k {
            GKey::Right => (1.0, 0.0, "Right"),
            GKey::Left => (-1.0, 0.0, "Left"),
            GKey::Up => (0.0, 1.0, "Up"),
            _ => (0.0, -1.0, "Down"),
        };
        let (x, y) = self.free;
        let (tx, ty) = (x + dx * self.step, y + dy * self.step);
        let [x0, x1] = self.span.x;
        let [y0, y1] = self.span.y;
        if tx >= x0 - 1e-9 && tx <= x1 + 1e-9 && ty >= y0 - 1e-9 && ty <= y1 + 1e-9 {
            return None;
        }
        let across = dx != 0.0;
        let axis = if across { "x" } else { "y" };
        let sign = if across { dx } else { dy };
        let range = if across { self.span.x } else { self.span.y };
        let limit = if sign > 0.0 { range[1] } else { range[0] };
        if self.repeat || self.edit.edge != Some(k) {
            self.edit.edge = Some(k);
            return Some(say1(format!("Edge of the graph, {axis} = {}. Press {name} again to make the graph bigger.", ex(limit))));
        }
        if limit.abs() >= LIMIT {
            return Some(say1(format!("The graph cannot go past {}.", ex(limit))));
        }
        let grown = limit + sign * self.step.max(1.0);
        let mut span = self.span.clone();
        let r = if across { &mut span.x } else { &mut span.y };
        r[if sign > 0.0 { 1 } else { 0 }] = grown;
        let mut rec = self.record.clone();
        rec.span = span.clone();
        let o = self.commit(rec, None, engine);
        self.free = (round6(tx.clamp(span.x[0], span.x[1])), round6(ty.clamp(span.y[0], span.y[1])));
        let words = if across {
            format!("The graph now goes to x = {}. {}", ex(grown), self.where_words())
        } else {
            format!("The graph now goes {} to y = {}. {}", if sign > 0.0 { "up" } else { "down" }, ex(grown), self.where_words())
        };
        Some(vec![o, Out::Say(words)])
    }

    // ---------- keys ----------

    /// Ctrl+D, or Math > Graph > Draw on the graph.
    pub(super) fn toggle_edit(&mut self, on: bool, engine: &mut Engine) -> Vec<Out> {
        if on == self.edit.on {
            return vec![];
        }
        if on && self.read_only {
            return say1("This is the student preview. Graphs cannot be changed here.");
        }
        let mut out: Vec<Out> = Vec::new();
        if self.edit.grab.is_some() {
            out.extend(self.drop_grab(false, engine).into_iter().filter(|o| !matches!(o, Out::Say(_))));
        }
        if self.edit.tune.is_some() {
            out.extend(self.end_tune(false));
        }
        self.edit.on = on;
        self.edit.reset();
        if on {
            self.playing = None;
            self.cursor();
            self.edit.which = self.selected_key().strip_prefix("drawn:").and_then(|n| n.parse().ok()).unwrap_or(0);
            if !self.drawing().pieces.is_empty() {
                self.edit.active = self.nearest_piece(self.free.0);
            }
            out.push(Out::Say(format!("Editing on. Arrow keys move, Enter puts a point, M opens the menu of everything else. {}.", self.where_words())));
        } else {
            out.push(Out::Say("Editing off.".into()));
        }
        out
    }

    /// Some(...) when the key was used here; None leaves it to graph mode (J, K, Space, I ...).
    pub(super) fn edit_key(&mut self, k: GKey, engine: &mut Engine) -> Option<Vec<Out>> {
        if k == GKey::Draw {
            return Some(self.toggle_edit(!self.edit.on, engine));
        }
        if !self.edit.on {
            return None;
        }
        if k == GKey::Undo || k == GKey::Redo {
            let mut out = self.drop_grab(false, engine).into_iter().filter(|o| !matches!(o, Out::Say(_))).collect::<Vec<_>>();
            out.extend(self.end_tune(false));
            out.extend(self.undo(k == GKey::Undo, engine));
            return Some(out);
        }
        if !is_arrow(k) {
            self.edit.edge = None;
        }
        if self.edit.grab.is_some() {
            return Some(match k {
                GKey::Right => self.move_grab(1.0, 0.0, engine),
                GKey::Left => self.move_grab(-1.0, 0.0, engine),
                GKey::Up => self.move_grab(0.0, 1.0, engine),
                GKey::Down => self.move_grab(0.0, -1.0, engine),
                GKey::Enter => self.drop_grab(true, engine),
                GKey::Escape => self.drop_grab(false, engine),
                GKey::Help => return None,
                _ => say1("A point is being moved. Arrow keys move it, Enter puts it down, Escape puts it back."),
            });
        }
        if let Some(t) = &self.edit.tune {
            let count = draw::numbers_in(&t.text).len();
            return match k {
                GKey::Up => Some(self.turn(1.0, engine)),
                GKey::Down => Some(self.turn(-1.0, engine)),
                GKey::Left | GKey::Right => {
                    let t = self.edit.tune.as_mut().unwrap();
                    t.n = (t.n + if k == GKey::Right { 1 } else { count - 1 }) % count;
                    Some(say1(self.number_words()))
                }
                GKey::Escape | GKey::Enter | GKey::Tangent => Some(self.end_tune(true)),
                GKey::Tab | GKey::ShiftTab | GKey::M | GKey::WriteLine | GKey::N | GKey::G => Some(say1("Playing with numbers. Escape when done.")),
                _ => None, // Space, J, K, I, S, L, Help work as always
            };
        }
        Some(match k {
            GKey::Left | GKey::Right | GKey::Up | GKey::Down => return self.at_edge(k, engine),
            GKey::Enter => {
                if self.on_point().is_some() {
                    self.edit_menu()
                } else {
                    self.put(engine)
                }
            }
            GKey::M | GKey::EditMenu => self.edit_menu(),
            // Backspace takes back the last thing done, whatever it was. Delete deletes the point
            // the cursor is on; away from a point it takes back the last thing too.
            GKey::Back => self.take_back(engine),
            GKey::Delete => {
                if self.on_point().is_some() {
                    self.remove(engine)
                } else {
                    self.take_back(engine)
                }
            }
            GKey::N | GKey::NewPiece => self.new_piece(engine),
            GKey::R | GKey::PenSmooth => self.smooth(engine),
            GKey::O => self.open_dot(engine),
            GKey::G => self.start_grab(),
            GKey::WriteLine | GKey::AddEquation => self.ask_equation(None),
            GKey::Tangent => self.start_tune(None, engine),
            GKey::W | GKey::Size => self.ask_size(),
            GKey::Quote => self.derive(None, engine),
            GKey::Period | GKey::Comma => return self.next_point(if k == GKey::Period { 1 } else { -1 }, engine),
            GKey::Put => self.put(engine),
            GKey::DeletePoint => self.remove(engine),
            GKey::Connect(i) => self.join(Some(i), engine),
            GKey::Formula => self.formula(),
            GKey::NewFunction => self.new_function(engine),
            GKey::Derive(n) => self.derive(Some(n), engine),
            GKey::EquationMenu(i) => {
                let title = self.label_of(i);
                vec![Out::Menu {
                    title,
                    items: vec![
                        ("Play with its numbers (T)".into(), GKey::Tune(i)),
                        ("Change the equation".into(), GKey::ChangeEquation(i)),
                        ("Remove it from the graph".into(), GKey::RemoveEquation(i)),
                    ],
                }]
            }
            GKey::Tune(i) => self.start_tune(Some(i), engine),
            GKey::ChangeEquation(i) => self.ask_equation(Some(i)),
            GKey::RemoveEquation(i) => self.remove_equation(i, engine),
            GKey::SwapWords => self.swap_words(engine),
            GKey::Erase => self.erase(engine),
            GKey::StopEditing => self.toggle_edit(false, engine),
            _ => return None,
        })
    }

    // ---------- the menu (M, or Enter on a point) ----------

    fn edit_items(&mut self) -> Vec<(String, GKey)> {
        let on = self.on_point();
        let pieces = self.drawing().pieces;
        let mut list: Vec<(String, GKey)> = Vec::new();
        let mut add = |label: String, key: &str, k: GKey| list.push((if key.is_empty() { label } else { format!("{label} ({key})") }, k));
        if let Some((p, q)) = on {
            let pts = &pieces[p].points;
            let middle = q > 0 && q < pts.len() - 1;
            add("Move this point".into(), "G", GKey::G);
            if middle {
                add(if pts[q].smooth { "Make a sharp corner here" } else { "Make the curve smooth here" }.into(), "R", GKey::R);
            }
            add(if pts[q].open { "Make this a solid dot" } else { "Make this an open dot" }.into(), "O", GKey::O);
            add("Delete this point".into(), "Delete", GKey::DeletePoint);
        } else {
            add("Put a point here".into(), "Enter", GKey::Put);
            if !pieces.is_empty() {
                add("Start a new piece here, not joined to the rest".into(), "N", GKey::NewPiece);
            }
            add(
                if self.edit.smooth { "Join new points with straight lines from now on" } else { "Join new points with smooth curves from now on" }.into(),
                "R",
                GKey::PenSmooth,
            );
        }
        let gap = self.gap_here();
        let x = self.cursor().0;
        let shape = self.shape();
        let taken = self.taken();
        let mut list2: Vec<(String, GKey)> = Vec::new();
        let mut add2 = |label: String, key: &str, k: GKey| list2.push((if key.is_empty() { label } else { format!("{label} ({key})") }, k));
        if let Some(g) = gap {
            let (a, b) = (pieces[g].points.last().unwrap(), &pieces[g + 1].points[0]);
            add2(format!("Connect the piece that ends at {} to the piece that starts at {}", pt(a.x, a.y), pt(b.x, b.y)), "", GKey::Connect(g));
        }
        if shape.formula_at(x).is_some() {
            add2("Say the formula of the line or curve here".into(), "", GKey::Formula);
        }
        if !pieces.is_empty() {
            add2(format!("Start a new function to draw, {}(x), on the same graph", draw::next_name(&taken)), "", GKey::NewFunction);
        }
        let key = self.selected_key();
        let base_key = key.strip_prefix("d1:").or_else(|| key.strip_prefix("d2:")).unwrap_or(&key).to_string();
        if let Some(p) = self.base_keys.iter().position(|k| *k == base_key)
            && (base_key.starts_with("drawn:") || base_key.starts_with("eq:"))
        {
            let who = self.base[p].label.trim_end_matches(", drawn").to_string();
            let i: usize = base_key.split(':').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
            let has = if base_key.starts_with("drawn:") {
                self.drawings().get(i).and_then(|d| d.derivative).unwrap_or(0)
            } else {
                self.record.functions.get(i).and_then(|f| f.derivative).unwrap_or(0)
            };
            if has < 1 {
                add2(format!("Add the derivative of {who} as a curve"), "'", GKey::Derive(1));
            }
            if has == 1 {
                add2(format!("Add the second derivative of {who}"), "'", GKey::Derive(2));
            }
            if has > 0 {
                add2(format!("Take away the {} of {who}", if has == 2 { "derivatives" } else { "derivative" }), "", GKey::Derive(0));
            }
        }
        add2("Add an equation".into(), "E", GKey::AddEquation);
        for i in 0..self.record.functions.len() {
            add2(format!("{}: play with its numbers, change it or remove it", self.label_of(i)), "", GKey::EquationMenu(i));
        }
        if !self.base.is_empty() {
            let as_eq = self.record.rest.get("asEquation").and_then(|v| v.as_bool()).unwrap_or(false);
            add2(
                if as_eq { "Show the description in the document instead of the equation" } else { "Show the equation in the document instead of the description" }.into(),
                "",
                GKey::SwapWords,
            );
        }
        add2("Change the size of the graph".into(), "W", GKey::Size);
        if !self.edit.history.is_empty() || !self.lines.is_empty() || self.diff.is_some() {
            add2("Take back the last thing you did".into(), "Backspace", GKey::Back);
        }
        if self.drawings().get(self.edit.which).is_some() {
            add2(format!("Erase the drawn function {}(x)", self.name()), "", GKey::Erase);
        }
        add2("Menu for listening, slopes, and tangent and secant lines".into(), "Ctrl+Enter", GKey::Menu);
        add2("All the keys".into(), "F1", GKey::Help);
        add2("Stop editing".into(), "Ctrl+D", GKey::StopEditing);
        list.extend(list2);
        list
    }

    fn edit_menu(&mut self) -> Vec<Out> {
        let on = self.on_point();
        let title = match on {
            Some(p) => self.point_words(p, "Point at "),
            None => format!("Graph menu, at {}", pt(self.free.0, self.free.1)),
        };
        let items = self.edit_items();
        vec![Out::Menu { title, items }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(o: &[Out]) -> String {
        o.iter().filter_map(|o| if let Out::Say(s) = o { Some(s.clone()) } else { None }).collect::<Vec<_>>().join(" | ")
    }

    #[test]
    fn a_tangent_line_stays_when_drawing_starts() {
        // A tangent to y = x^2 - 4 at x = -3, then drawing f(x): the tangent must stay (drawing
        // puts f(x) first in the list, which must not push the tangent out).
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut engine = Engine::new();
        let rec = crate::graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g1", &rec, 1.0, &mut engine).unwrap();
        g.x = -3.0;
        assert!(said(&g.key(GKey::Tangent, &mut engine)).starts_with("Tangent line at x = minus 3, where y is 5: y = minus 6x minus 13."));
        assert_eq!(g.functions.len(), 2);
        g.key(GKey::Draw, &mut engine);
        for _ in 0..2 {
            g.key(GKey::Right, &mut engine);
        }
        let o = g.key(GKey::Enter, &mut engine);
        assert!(said(&o).starts_with("Point at"), "{}", said(&o));
        // f(x), y = x^2 - 4 and its tangent line, still y = -6x - 13
        assert_eq!(g.functions.len(), 3, "{:?}", g.functions.iter().map(|f| f.label.clone()).collect::<Vec<_>>());
        let line = g.functions.iter().find(|f| f.label.starts_with("tangent line")).expect("the tangent line is still there");
        assert!(line.label.contains("y = x^2 - 4") && line.label.contains("x = minus 3"), "{}", line.label);
        assert!((line.y(0.0) + 13.0).abs() < 1e-9 && (line.y(1.0) + 19.0).abs() < 1e-9);
    }

    #[test]
    fn drawing_a_v_shape_by_keys() {
        let mut engine = Engine::new();
        let rec: GraphRecord = serde_json::from_value(serde_json::json!({
            "summary": "Empty graph, ready to draw on. Shown for x from minus 5 to 5 and y from minus 5 to 5.",
            "span": {"x": [-5, 5], "y": [-5, 5]}, "drawings": [], "functions": [], "points": []
        }))
        .unwrap();
        let (mut g, _) = GraphMode::open("g1", &rec, 1.0, &mut engine).unwrap();
        let o = g.key(GKey::Draw, &mut engine);
        assert!(said(&o).starts_with("Editing on."), "{}", said(&o));
        // (-2, 2), then (0, 0), then (2, 2): a V, with its corner at the origin
        for _ in 0..2 {
            g.key(GKey::Left, &mut engine);
            g.key(GKey::Up, &mut engine);
        }
        let o = g.key(GKey::Enter, &mut engine);
        assert_eq!(said(&o), "Point at minus 2, 2. Move and press Enter again: a line will join the two points.");
        assert!(matches!(o[0], Out::Changed));
        for _ in 0..2 {
            g.key(GKey::Right, &mut engine);
            g.key(GKey::Down, &mut engine);
        }
        let o = g.key(GKey::Enter, &mut engine);
        assert_eq!(said(&o), "Point at 0, 0. Line from minus 2, 2: slope minus 1, falling.");
        for _ in 0..2 {
            g.key(GKey::Right, &mut engine);
            g.key(GKey::Up, &mut engine);
        }
        let o = g.key(GKey::Enter, &mut engine);
        assert_eq!(said(&o), "Point at 2, 2. Line from 0, 0: slope 1, rising. Valley at 0, 0.");
        // the document's words for the graph, and what I says
        assert_eq!(
            g.record.summary,
            "f(x), drawn: touches the x-axis at x = 0; crosses the y-axis at y = 0; valley at 0, 0; sharp corner at 0, 0; starts at minus 2, 2; ends at 2, 2. Shown for x from minus 5 to 5 and y from minus 5 to 5."
        );
        // the drawing is saved in the .mathnb format: its pieces and their points
        assert_eq!(
            serde_json::to_string(&g.record.rest["drawings"]).unwrap(),
            r#"[{"name":"f","pieces":[{"points":[{"x":-2,"y":2},{"x":0,"y":0},{"x":2,"y":2}]}]}]"#
        );
        // comma to the corner: what it is; a point at the same x is refused with the reason
        let o = g.key(GKey::Comma, &mut engine);
        assert_eq!(said(&o), "Point at 0, 0, sharp corner, a valley.");
        // Ctrl+Z takes the last point back, Ctrl+Y puts it back
        let o = g.key(GKey::Undo, &mut engine);
        assert_eq!(said(&o), "Undone: the point at 2, 2 is taken away. 2 points drawn.");
        let o = g.key(GKey::Redo, &mut engine);
        assert_eq!(said(&o), "Redone: the point at 2, 2 is back. 3 points drawn.");
        // its derivative: minus 1, then 1, with a jump at the corner
        let o = g.key(GKey::Quote, &mut engine);
        assert!(said(&o).starts_with("Added the derivative of f(x), and it is selected"), "{}", said(&o));
        assert_eq!(g.f().y(-1.0), -1.0);
        assert_eq!(g.f().y(1.0), 1.0);
        assert!(g.f().y(0.0).is_nan(), "no slope at the corner");
        // G moves a point: the start, from (-2, 2) up to (-2, 3)
        let o = g.key(GKey::Tab, &mut engine);
        assert!(said(&o).starts_with("f(x), drawn, function 1 of 2."), "{}", said(&o));
        let o = g.key(GKey::Comma, &mut engine);
        assert_eq!(said(&o), "Point at minus 2, 2, start of a piece.");
        let o = g.key(GKey::G, &mut engine);
        assert_eq!(said(&o), "Moving the point at minus 2, 2. Arrow keys move it, Enter puts it down, Escape puts it back.");
        let o = g.key(GKey::Up, &mut engine);
        assert_eq!(said(&o), "minus 2, 3.");
        let o = g.key(GKey::Enter, &mut engine);
        assert_eq!(said(&o), "Point at minus 2, 3, start of a piece.");
        assert_eq!(g.base[0].y(-1.0), 1.5, "the line from (-2, 3) to (0, 0) is y = -1.5x");
    }
}
