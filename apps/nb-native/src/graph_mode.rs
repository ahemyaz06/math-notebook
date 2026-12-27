//! Graph mode: explore a graph by sound. The main keys:
//! J/K (and Right/Left with Shift) step along the selected function, arrows move a free point,
//! Space plays, period and comma jump between points of interest, Tab changes function,
//! V reads the point, I describes, S slope, L limits, B bend, D slope sound, N scale,
//! F step size, W wider, Home/End, Escape back to the document.

use crate::graph::{self, Function, GraphRecord, Kind, Landmark, describe_hiding, landmarks, say, say_half};
pub mod edit;
mod more;
pub use edit::AskFor;
use crate::sound::Engine;
use std::time::Instant;

const STEPS: [f64; 4] = [0.1, 0.25, 0.5, 1.0];

impl GKey {
    /// In a menu: opens another menu (a submenu) instead of doing something.
    pub fn opens_menu(self) -> bool {
        matches!(self, GKey::Sub(_) | GKey::EquationMenu(_) | GKey::EditMenu | GKey::Menu)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GKey {
    J,
    K,
    Left,
    Right,
    Up,
    Down,
    Space,
    Tab,
    ShiftTab,
    Period,
    Comma,
    V,
    I,
    S,
    L,
    B,
    D,
    N,
    F,
    ShiftF,
    W,
    ShiftW,
    C,
    Home,
    End,
    Help,
    /// Q: the question the graph belongs to (the app answers it: it needs the document).
    Question,
    Escape,
    /// T: the tangent line here; Shift+T: the normal line.
    Tangent,
    Normal,
    /// Ask for the other x of a secant line.
    Secant,
    /// Backspace or Delete: take back the last line or difference.
    Back,
    /// E: write the line into the document.
    WriteLine,
    /// Minus: the difference from the function before, as a curve.
    Minus,
    /// Ctrl+Enter or M: the menu of everything.
    Menu,
    RemoveLines,
    // ---- the graph menu's own commands (more.rs) ----
    /// A part of the graph menu: 1 points, 2 this function, 3 derivatives, 4 lines, 5 more.
    Sub(u8),
    /// Where the function is concave up and concave down, and its inflection points.
    Concavity,
    /// Where the function rises and falls.
    Rising,
    /// The function's asymptotes, said.
    Asymptotes,
    /// Its horizontal and slant asymptotes as lines on the graph.
    AddAsymptotes,
    /// Ask for c, then a horizontal line y = c.
    HorizontalLine,
    /// Ask for an x, then go there on the function.
    GoTo,
    /// Every point of interest of this function, said in one go.
    ListPoints,
    // ---- drawing (Ctrl+D): graph_mode/edit.rs ----
    /// Ctrl+D: drawing on or off.
    Draw,
    Undo,
    Redo,
    /// Enter: reads the point; while drawing, puts a point (on a point: its menu).
    Enter,
    /// Delete: as Backspace; while drawing, deletes the point the cursor is on.
    Delete,
    /// M: the graph menu; while drawing, the drawing menu.
    M,
    R,
    O,
    G,
    Quote,
    // what only the drawing menu chooses
    EditMenu,
    Put,
    NewPiece,
    PenSmooth,
    DeletePoint,
    Connect(usize),
    Formula,
    NewFunction,
    Derive(u8),
    AddEquation,
    EquationMenu(usize),
    Tune(usize),
    ChangeEquation(usize),
    RemoveEquation(usize),
    SwapWords,
    Size,
    Erase,
    StopEditing,
}

pub enum Out {
    Say(String),
    Close,
    /// Write words and an equation under the graph line in the document.
    Write { words: String, latex: String },
    /// Show the graph menu: (what it does, its key's words, the key).
    Menu { title: String, items: Vec<(String, GKey)> },
    /// Ask for a number or a formula (the other x of a secant line, an equation, the size).
    Ask { title: String, prompt: String, default: String },
    /// The graph was changed (drawn on): the document keeps `record` and its words.
    Changed,
}

#[derive(Clone, Debug)]
struct LineEntry {
    id: u32,
    kind: &'static str,
    of: usize,
    a: f64,
    b: f64,
    seq: u32,
}

/// A number as it is written in a document: a whole number, a fraction with a denominator up to
/// 100 when it is one, or else four decimals. (latex, plain, rounded, whole)
pub fn written_number(v: f64) -> (String, String, bool, bool) {
    let sign = if v < 0.0 { "-" } else { "" };
    let a = v.abs();
    let close = |p: f64, q: f64| (a - p / q).abs() <= 1e-9 * a.max(1.0);
    if close(a.round(), 1.0) {
        let n = format!("{sign}{}", a.round());
        return (n.clone(), n, false, true);
    }
    for q in 2..=100 {
        let pq = (a * q as f64).round();
        if close(pq, q as f64) {
            return (format!("{sign}\\frac{{{pq}}}{{{q}}}"), format!("{sign}{pq}/{q}"), false, false);
        }
    }
    let d = graph::format_number((a * 1e4).round() / 1e4);
    (format!("{sign}{d}"), format!("{sign}{d}"), true, false)
}

/// The line y = m x + c as an equation to write in a document: (latex, plain).
pub fn line_equation(m: f64, c: f64) -> (String, String) {
    let (ml, mp, _, mw) = written_number(m);
    let (cl, cp, _, cw) = written_number(c);
    let m_zero = mw && mp.parse::<f64>().ok() == Some(0.0);
    let c_zero = cw && cp.parse::<f64>().ok() == Some(0.0);
    if m_zero {
        return (format!("y = {cl}"), format!("y = {cp}"));
    }
    let neg = mp.starts_with('-');
    let body = |s: &str| if neg { s[1..].to_string() } else { s.to_string() };
    let one = mw && mp.trim_start_matches('-') == "1";
    let mut latex = format!("{}{}x", if neg { "-" } else { "" }, if one { String::new() } else { body(&ml) });
    let mut plain = format!(
        "{}{}x",
        if neg { "-" } else { "" },
        if one { String::new() } else if mp.contains('/') { format!("({})", body(&mp)) } else { body(&mp) }
    );
    if !c_zero {
        let cn = cp.starts_with('-');
        latex += &format!(" {} {}", if cn { "-" } else { "+" }, if cn { &cl[1..] } else { &cl[..] });
        plain += &format!(" {} {}", if cn { "-" } else { "+" }, if cn { &cp[1..] } else { &cp[..] });
    }
    (format!("y = {latex}"), format!("y = {plain}"))
}

/// The line y = m x + c in words: "y = 2x minus 1", "y = minus x plus 3", "y = 4".
pub fn line_words(m: f64, c: f64) -> String {
    let round = |v: f64| {
        let r = if v.abs() >= 0.1 { (v * 100.0).round() / 100.0 } else { graph::written(v) };
        if r == 0.0 { 0.0 } else { r }
    };
    let ex = |v: f64| graph::format_number(v).replace('-', "minus ");
    let (mm, cc) = (round(m), round(c));
    if mm == 0.0 {
        return format!("y = {}", ex(cc));
    }
    let mx = if mm == 1.0 {
        "x".to_string()
    } else if mm == -1.0 {
        "minus x".to_string()
    } else {
        format!("{}x", ex(mm))
    };
    if cc == 0.0 {
        format!("y = {mx}")
    } else {
        format!("y = {mx} {} {}", if cc < 0.0 { "minus" } else { "plus" }, ex(cc.abs()))
    }
}

/// A slope in words: "slope 2, rising", "flat, slope 0".
pub fn slope_words(m: f64) -> String {
    if !m.is_finite() {
        return format!("vertical, going straight {}", if m > 0.0 { "up" } else { "down" });
    }
    if m.abs() > 1e6 {
        return format!("nearly vertical, {} very steeply", if m > 0.0 { "rising" } else { "falling" });
    }
    let r = if m.abs() >= 0.1 {
        (m * 100.0).round() / 100.0
    } else if m.abs() < 1e-9 {
        0.0
    } else {
        let mag = m.abs().log10().floor() as i32;
        let k = 10f64.powi(1 - mag);
        (m * k).round() / k
    };
    if r == 0.0 {
        return "flat, slope 0".into();
    }
    let how = if r.abs() < 0.5 {
        " gently"
    } else if r.abs() > 1000.0 {
        " very steeply"
    } else if r.abs() > 3.0 {
        " steeply"
    } else {
        ""
    };
    format!("slope {}, {}{how}", graph::format_number(r).replace('-', "minus "), if r > 0.0 { "rising" } else { "falling" })
}

/// A line's words or LaTeX in the letters of its graph: "y = minus 8x plus 1204" becomes "A = minus 8y plus
/// 1204". Letters inside words stay.
fn in_letters(line: &str, across: &str, up: &str) -> String {
    let c: Vec<char> = line.chars().collect();
    let alone = |i: usize| !(i > 0 && c[i - 1].is_alphabetic()) && !c.get(i + 1).is_some_and(|n| n.is_alphabetic());
    (0..c.len())
        .map(|i| match c[i] {
            'x' if alone(i) => across.to_string(),
            'y' if alone(i) => up.to_string(),
            other => other.to_string(),
        })
        .collect()
}

pub struct GraphMode {
    pub graph_id: String,
    /// The graph as the notebook keeps it; drawing changes it.
    pub record: GraphRecord,
    /// What each of `base` is: "drawn:0", "d1:drawn:0", "eq:0", "d1:eq:0".
    base_keys: Vec<String>,
    pub edit: edit::Editor,
    asking: AskFor,
    /// The key now pressed is held down (an arrow at the edge only says so).
    pub repeat: bool,
    /// The student preview: the graph cannot be drawn on.
    pub read_only: bool,
    /// What the teacher locked on this graph of a student copy (locks.rs): checked before every
    /// key, menu choice and typed answer.
    pub locks: crate::locks::Locks,
    /// The graph's own functions; `functions` is these, then the lines, then the difference.
    base: Vec<Function>,
    keys: Vec<String>,
    lines: Vec<LineEntry>,
    diff: Option<(usize, usize, u32)>,
    clock: u32,
    line_count: u32,
    pub functions: Vec<Function>,
    pub index: usize,
    pub span: graph::Span,
    pub x: f64,
    pub step: f64,
    pub tracing: bool,
    pub free: (f64, f64),
    pub slope_sound: bool,
    prev_y: Option<f64>,
    marks: Vec<Vec<Landmark>>,
    /// What the teacher kept back for the student to find (graph::HIDEABLE's keys): never said,
    /// sounded or jumped to. `marks` still has those points, because the menu's intervals are
    /// cut at asymptotes and holes; everything that tells of a point asks `told` first.
    hide: Vec<String>,
    playing: Option<Instant>,
    pub play_ms: u64,
    /// The steps a play (Space) put ahead in the sound engine, at their exact times: their x,
    /// one every play_ms from when it started. The window only follows them for the words.
    play_plan: Vec<f64>,
    /// Steps made with keys sound their height at once (the setting "instant_steps").
    pub instant_steps: bool,
    /// A graph read from a picture whose axes have no numbers ("units": "shape"): its span as
    /// JSON. Its numbers are stand-ins (tenths of the drawn frame), so every place is said in
    /// words ("on the left, just above the x-axis") and nothing that needs real numbers is offered.
    shape: Option<serde_json::Value>,
}

/// What graph mode says for what a graph without numbers cannot do.
const SHAPE_ONLY: &str = "This graph is explored by its shape only, without coordinates, so this needs numbers it does not have. Its shape can be explored by sound: J and K step, Space plays, period and comma jump.";

impl GraphMode {
    pub fn open(graph_id: &str, record: &GraphRecord, step: f64, engine: &mut Engine) -> Result<(GraphMode, String), String> {
        let (functions, base_keys) = graph::base_of(record);
        let drawable = record.rest.contains_key("drawings") || record.rest.contains_key("drawing");
        if functions.is_empty() && !drawable {
            return Err("This graph has no function this version can explore yet.".into());
        }
        let span = record.span.clone();
        let functions_empty = functions.is_empty();
        engine.set_window(span.x, span.y);
        let marks = functions.iter().map(|f| landmarks(f, span.x[0], span.x[1])).collect();
        let mut gm = GraphMode {
            graph_id: graph_id.into(),
            record: record.clone(),
            base_keys,
            edit: Default::default(),
            asking: AskFor::Secant,
            repeat: false,
            read_only: false,
            locks: crate::locks::Locks::from_value(record.rest.get("locks")),
            keys: (0..functions.len()).map(|i| format!("f{i}")).collect(),
            base: functions.clone(),
            lines: vec![],
            diff: None,
            clock: 0,
            line_count: 0,
            functions,
            index: 0,
            x: span.x[0].max(0.0f64.min(span.x[1])),
            span,
            step: if STEPS.contains(&step) { step } else { 0.5 },
            tracing: !functions_empty,
            free: (0.0, 0.0),
            slope_sound: false,
            prev_y: None,
            marks,
            hide: graph::hidden_keys(record),
            playing: None,
            play_ms: 400,
            play_plan: vec![],
            instant_steps: false,
            shape: (record.rest.get("units").and_then(|u| u.as_str()) == Some("shape")).then(|| serde_json::json!({"x": record.span.x, "y": record.span.y})),
        };
        gm.x = gm.on_grid(gm.x);
        let words = if gm.functions.is_empty() {
            "Graph mode. Nothing is drawn on this graph yet. Ctrl+D draws on it: arrow keys move, Enter puts a point. Escape goes back.".to_string()
        } else if gm.shape.is_some() {
            format!(
                "Graph mode. {}. Shape only: no coordinates are given, so places are said in words. {}. J and K step, Space plays, period and comma jump, I describes, Escape goes back.",
                gm.fn_label(),
                gm.where_words()
            )
        } else {
            format!(
                "Graph mode. {}. {}. J and K step, Space plays, period and comma jump, I describes, Escape goes back.",
                gm.fn_label(),
                gm.where_words()
            )
        };
        Ok((gm, words))
    }

    fn f(&self) -> &Function {
        &self.functions[self.index]
    }

    /// The points of interest of the function explored that may be told: all of them, less those
    /// a teacher kept back.
    fn told(&self) -> impl Iterator<Item = &Landmark> {
        let hidden = graph::hidden_kinds(&self.hide);
        // (where the bending changes may be the question too, when anything is kept back)
        let bends = self.hide.is_empty();
        // (a graph with nothing drawn on it has no function and no points)
        self.marks.get(self.index).into_iter().flatten().filter(move |l| !hidden.contains(&l.kind) && (bends || l.kind != Kind::Inflection))
    }

    /// Which voice a function has: the first its own, each further one another.
    pub fn voice(&self) -> usize {
        self.index
    }

    fn tick_clock(&mut self) -> u32 {
        self.clock += 1;
        self.clock
    }

    fn short_name(f: &Function) -> String {
        let n = f.label.split(['=', ',']).next().unwrap_or("").trim().to_string();
        if n.chars().count() > 1 { n } else { f.label.clone() }
    }

    /// A line that keeps its own slope and height (in `a` and `b`): an asymptote or y = c.
    fn fixed_line(kind: &str) -> bool {
        kind.contains("asymptote") || kind == "horizontal line"
    }

    fn line_at(e: &LineEntry) -> String {
        if Self::fixed_line(e.kind) {
            String::new()
        } else if e.kind == "secant" {
            format!("through x = {} and x = {}", Self::exact(e.a), Self::exact(e.b))
        } else {
            format!("at x = {}", Self::exact(e.a))
        }
    }

    /// The line of an entry: (m, c, label), from its function as it is now.
    fn line_spec(&self, e: &LineEntry) -> Option<(f64, f64, String)> {
        if e.kind == "horizontal line" {
            return Some((0.0, e.b, format!("horizontal line, y = {}", say(e.b))));
        }
        let f = self.base.get(e.of)?;
        if Self::fixed_line(e.kind) {
            return Some((e.a, e.b, format!("{} of {}, {}", e.kind, Self::short_name(f), in_letters(&line_words(e.a, e.b), f.across(), f.up()))));
        }
        let ya = f.y(e.a);
        if !ya.is_finite() {
            return None;
        }
        let m = match e.kind {
            "tangent" => f.slope(e.a),
            "normal" => {
                let t = f.slope(e.a);
                if t == 0.0 || t.is_nan() { f64::NAN } else if t.is_finite() { -1.0 / t } else { 0.0 }
            }
            _ => (f.y(e.b) - ya) / (e.b - e.a),
        };
        if !m.is_finite() {
            return None;
        }
        let tidy = |v: f64| {
            let r = (v * 1e6).round() / 1e6;
            if (v - r).abs() < 1e-8 * (1.0 + v.abs()) { r } else { v }
        };
        let m = tidy(m);
        let c = tidy(ya - m * e.a);
        let label = format!("{} line to {} {}, {}", e.kind, Self::short_name(f), Self::line_at(e).replace("x = ", &format!("{} = ", f.across())), in_letters(&line_words(m, c), f.across(), f.up()));
        Some((m, c, label))
    }

    /// The function list again (after a line or the difference came or went), staying on `keep`.
    fn rebuild(&mut self, keep: &str) {
        let mut fs = self.base.clone();
        let mut keys: Vec<String> = (0..self.base.len()).map(|i| format!("f{i}")).collect();
        for e in &self.lines {
            if let Some((m, c, label)) = self.line_spec(e) {
                let mut line = Function::straight(&label, m, c);
                line.var = self.base[e.of].var.clone();
                fs.push(line);
                keys.push(format!("line:{}", e.id));
            }
        }
        if let Some((a, b, _)) = self.diff {
            let (fa, fb) = (&self.base[a], &self.base[b]);
            let label = format!("difference: {} minus {}", Self::short_name(fa), Self::short_name(fb));
            fs.push(Function::difference(fa, fb, &label));
            keys.push("difference".into());
        }
        self.index = keys.iter().position(|k| k == keep).unwrap_or(0);
        self.functions = fs;
        self.playing = None; // what was playing is not this curve any more (undo while it plays)
        self.keys = keys;
        self.marks = self.functions.iter().map(|f| landmarks(f, self.span.x[0], self.span.x[1])).collect();
        self.prev_y = None;
    }

    fn base_index(&self) -> Option<usize> {
        self.keys[self.index].strip_prefix('f').and_then(|n| n.parse().ok())
    }

    fn add_line(&mut self, kind: &'static str, a: f64, b: f64) -> Option<(f64, f64, f64, f64)> {
        let of = self.base_index()?;
        let seq = self.tick_clock();
        self.line_count += 1;
        let e = LineEntry { id: self.line_count, kind, of, a, b, seq };
        let (m, c, _) = self.line_spec(&e)?;
        self.lines.push(e);
        let keep = self.keys[self.index].clone();
        self.rebuild(&keep);
        let f = &self.base[of];
        Some((m, c, f.y(a), f.y(b)))
    }

    fn existing_line(&self, kind: &str, a: f64, b: f64) -> Option<String> {
        let of = self.base_index()?;
        let same = |p: f64, q: f64| (p - q).abs() < 1e-9;
        let had = self.lines.iter().find(|l| {
            l.of == of && l.kind == kind && if kind != "secant" { same(l.a, a) } else { (same(l.a, a) && same(l.b, b)) || (same(l.a, b) && same(l.b, a)) }
        })?;
        let label = self.line_spec(had).map(|s| s.2).unwrap_or_else(|| format!("that {kind} line"));
        Some(format!("Already on the graph: {label}. Tab goes to it."))
    }

    fn here(&self) -> f64 {
        if self.tracing { self.x } else { self.free.0 }
    }

    fn add_tangent(&mut self, normal: bool) -> String {
        self.playing = None;
        let what = if normal { "normal" } else { "tangent" };
        if self.f().line.is_some() {
            return if normal {
                "This is a straight line already. Go to a function with Tab first.".into()
            } else {
                "This is a straight line already: its tangent is the line itself.".into()
            };
        }
        if self.base_index().is_none() {
            return format!("Lines are drawn to the graph's own functions. Tab to one first, then add the {what} line.");
        }
        let a = self.here();
        let f = self.f().clone();
        if !f.y(a).is_finite() {
            return format!("No point on {} at {} = {}, so no {what} line.", Self::short_name(&f), f.across(), Self::exact(a));
        }
        if f.jumps(a) {
            return format!("The curve jumps here, so there is no {what} line.");
        }
        let (l, r) = (f.side_slope(a, -1.0), f.side_slope(a, 1.0));
        if l.is_some() != r.is_some() {
            return format!("The curve {} here, so there is no single {what} line.", if l.is_some() { "ends" } else { "begins" });
        }
        let (l, r) = (l.unwrap_or(f64::NAN), r.unwrap_or(f64::NAN));
        // (the same way on both sides: vertical)
        if l.is_infinite() && l == r {
            let line = format!("The tangent here is vertical: the line {} = {}.", f.across(), Self::exact(a));
            return if normal {
                format!("{line} The normal line is flat: {} = {}.", f.up(), say(f.y(a)))
            } else {
                format!("{line} A vertical line is not a function of {}, so it cannot be added.", f.across())
            };
        }
        if l.is_infinite() || r.is_infinite() || l.is_finite() && r.is_finite() && (l - r).abs() > 1e-2 * (1.0 + l.abs()) {
            return if normal {
                "There is no single tangent line here (a corner, a cusp or an end of the curve), so there is no normal line either.".into()
            } else {
                format!("A corner: {} from the left, {} from the right. There is no single tangent line here.", slope_words(l), slope_words(r))
            };
        }
        let slope = f.slope(a);
        if !slope.is_finite() || slope.abs() > 1e8 {
            return format!(
                "The tangent here is vertical: the line {0} = {1}. A vertical line is not a function of {0}, so it cannot be added.",
                f.across(),
                Self::exact(a)
            );
        }
        if normal && slope.abs() < 1e-9 {
            return format!(
                "The tangent here is flat, so the normal line is vertical: the line {0} = {1}. A vertical line is not a function of {0}, so it cannot be added.",
                f.across(),
                Self::exact(a)
            );
        }
        if let Some(had) = self.existing_line(what, a, a) {
            return had;
        }
        match self.add_line(what, a, a) {
            Some((m, c, ya, _)) if !normal => format!(
                "Tangent line at {} = {}, where {} is {}: {}. It touches the curve here with the same slope. Tab goes to it.",
                f.across(),
                Self::exact(a),
                f.up(),
                say(ya),
                in_letters(&line_words(m, c), f.across(), f.up())
            ),
            Some((m, c, ya, _)) => format!(
                "Normal line at {} = {}, where {} is {}: {}. It crosses the curve here at a right angle to the tangent, so its slope is minus 1 over {}. Tab goes to it.",
                f.across(),
                Self::exact(a),
                f.up(),
                say(ya),
                in_letters(&line_words(m, c), f.across(), f.up()),
                graph::format_number(((slope * 1e4).round() / 1e4) + 0.0).replace('-', "minus ")
            ),
            None => "The line could not be added here.".into(),
        }
    }

    /// The secant line through the cursor's point and another x. Err: what is wrong with that x.
    pub fn add_secant(&mut self, text: &str) -> Result<String, String> {
        let a = self.here();
        let t = text.trim().replace('−', "-");
        let t = t.strip_prefix("minus").map(|r| format!("-{}", r.trim())).unwrap_or(t);
        let b: f64 = t.parse().map_err(|_| "Write a number, such as 3 or -1.5.".to_string())?;
        if (b - a).abs() < 1e-9 {
            return Err(format!("The other x must be different from {}: a secant line goes through two points.", Self::exact(a)));
        }
        let f = self.f().clone();
        if !f.y(b).is_finite() {
            return Err(format!("{} has no point at {} = {}.", Self::short_name(&f), f.across(), Self::exact(b)));
        }
        if let Some(had) = self.existing_line("secant", a, b) {
            return Ok(had);
        }
        let (m, c, ya, yb) = self.add_line("secant", a, b).ok_or("The line could not be added here.")?;
        Ok(format!(
            "Secant line through {}, {} and {}, {}: {}. Its slope, {}, is the average rate of change between them. Tab goes to it.",
            Self::exact(a),
            say(ya),
            Self::exact(b),
            say(yb),
            in_letters(&line_words(m, c), f.across(), f.up()),
            graph::format_number((m * 1e4).round() / 1e4 + 0.0).replace('-', "minus ")
        ))
    }

    fn ask_secant(&mut self) -> Out {
        self.playing = None;
        self.asking = AskFor::Secant;
        if self.f().line.is_some() || self.base_index().is_none() {
            return Out::Say("This is a straight line already. Go to a function with Tab first.".into());
        }
        let a = self.here();
        if !self.f().y(a).is_finite() {
            return Out::Say(format!("No point on {} at x = {}, so no secant line from here.", Self::short_name(self.f()), Self::exact(a)));
        }
        let other = if a + 1.0 <= self.span.x[1] { a + 1.0 } else { a - 1.0 };
        Out::Ask {
            title: "Secant line".into(),
            prompt: format!("The line goes through the curve at x = {} and at another x. The other x", Self::exact(a)),
            default: graph::format_number(other),
        }
    }

    fn write_line(&mut self) -> Vec<Out> {
        self.playing = None;
        if self.lines.is_empty() {
            return vec![Out::Say("There is no line to write. T adds a tangent line; the Lines part of the menu has the others.".into())];
        }
        let on = self.keys[self.index].strip_prefix("line:").and_then(|n| n.parse::<u32>().ok());
        let of = self.base_index();
        let pick = on
            .and_then(|id| self.lines.iter().find(|l| l.id == id))
            .or_else(|| self.lines.iter().filter(|l| Some(l.of) == of).max_by_key(|l| l.seq))
            .or_else(|| self.lines.iter().max_by_key(|l| l.seq))
            .cloned()
            .unwrap();
        let Some((m, c, _)) = self.line_spec(&pick) else { return vec![Out::Say("That line is not on the graph any more.".into())] };
        let (latex, plain) = line_equation(m, c);
        let name = self.base.get(pick.of).map(Self::short_name).unwrap_or_default();
        let (across, up) = self.base.get(pick.of).map_or(("x", "y"), |f| (f.across(), f.up()));
        let (latex, plain) = (in_letters(&latex, across, up), in_letters(&plain, across, up));
        let kind = format!("{}{}", pick.kind[..1].to_uppercase(), &pick.kind[1..]);
        let words = if pick.kind == "horizontal line" {
            "Horizontal line: ".to_string()
        } else if Self::fixed_line(pick.kind) {
            format!("{kind} of {name}: ")
        } else {
            format!("{kind} line to {name} {}: ", Self::line_at(&pick).replace("x = ", &format!("{across} = ")))
        };
        vec![
            Out::Write { words: words.clone(), latex },
            Out::Say(format!("Written in the document under the graph: {words}{plain}.")),
        ]
    }

    fn take_back(&mut self, engine: &mut Engine) -> Vec<Out> {
        self.playing = None;
        if self.edit.busy() {
            return vec![Out::Say("Finish moving the point or changing the numbers first: Enter or Escape.".into())];
        }
        let line = self.lines.iter().max_by_key(|l| l.seq).cloned();
        let diff = self.diff.map(|d| d.2).unwrap_or(0);
        let edit = if self.edit.on { self.edit.stamps.last().copied().unwrap_or(0) } else { 0 };
        let last = line.as_ref().map(|l| l.seq).unwrap_or(0).max(diff).max(edit);
        if last == 0 {
            return vec![Out::Say(if self.edit.on {
                "Nothing to take back.".into()
            } else {
                "Nothing to take back. Backspace takes back the last line or curve you added here.".into()
            })];
        }
        if last == edit {
            return self.undo(true, engine);
        }
        if last == diff {
            return vec![Out::Say(self.toggle_difference())];
        }
        let e = line.unwrap();
        let back = if self.keys[self.index] == format!("line:{}", e.id) { format!("f{}", e.of) } else { self.keys[self.index].clone() };
        self.lines.retain(|l| l.id != e.id);
        self.rebuild(&back);
        let what = if Self::fixed_line(e.kind) { e.kind.to_string() } else { format!("{} line {}", e.kind, Self::line_at(&e)) };
        vec![Out::Say(format!("Taken away: the {}. {}. {}", what.trim_end(), self.f().label, self.where_words()))]
    }

    fn remove_lines(&mut self) -> String {
        let back = self.base_index().map(|i| format!("f{i}")).unwrap_or_else(|| "f0".into());
        let mut kinds: Vec<&str> = ["tangent", "secant", "normal", "horizontal asymptote", "slant asymptote", "horizontal"]
            .into_iter()
            .filter(|k| self.lines.iter().any(|l| l.kind == *k || (*k == "horizontal" && l.kind == "horizontal line")))
            .collect();
        let words = match kinds.len() {
            0 => String::new(),
            1 => kinds[0].to_string(),
            _ => {
                let last = kinds.pop().unwrap();
                format!("{} and {last}", kinds.join(", "))
            }
        };
        self.lines.clear();
        self.rebuild(&back);
        let mut w = words.clone();
        if let Some(c) = w.get_mut(0..1) {
            c.make_ascii_uppercase();
        }
        format!("{w} lines removed. {}. {}", self.f().label, self.where_words())
    }

    fn toggle_difference(&mut self) -> String {
        self.playing = None;
        if let Some((a, _, _)) = self.diff {
            self.diff = None;
            let keep = if self.keys[self.index] == "difference" { format!("f{a}") } else { self.keys[self.index].clone() };
            self.rebuild(&keep);
            return format!("Difference removed. {}. {}", self.f().label, self.where_words());
        }
        let Some(first) = self.base_index() else {
            return "The difference needs two functions on the graph, written or drawn here.".into();
        };
        if self.base.len() < 2 {
            return "The difference needs two functions on the graph, written or drawn here.".into();
        }
        let second = (first + 1) % self.base.len();
        let seq = self.tick_clock();
        self.diff = Some((first, second, seq));
        self.rebuild("difference");
        self.tracing = true;
        format!(
            "{}: above zero where {} is higher, zero where they cross. Minus takes it away. {}",
            self.f().label,
            Self::short_name(&self.base[first]),
            self.where_words()
        )
    }

    /// What was typed in the question box: the other x of a secant line, an equation, the size.
    pub fn answer(&mut self, text: &str, engine: &mut Engine) -> Result<Vec<Out>, String> {
        // the box was asked for by a key that was checked; checked again for what it adds
        let needs = match self.asking {
            AskFor::Secant => Some(crate::locks::Lock::Secant),
            AskFor::HorizontalLine => Some(crate::locks::Lock::Lines),
            AskFor::Equation(_) | AskFor::Size => Some(crate::locks::Lock::Change),
            AskFor::GoTo => None,
        };
        if let Some(l) = needs.filter(|l| self.locks.has(*l)) {
            return Err(l.refusal().into());
        }
        match self.asking {
            AskFor::Secant => self.add_secant(text).map(|w| vec![Out::Say(w)]),
            AskFor::Equation(i) => self.answer_equation(i, text, engine),
            AskFor::Size => self.answer_size(text, engine),
            AskFor::HorizontalLine => self.add_horizontal(text).map(|w| vec![Out::Say(w)]),
            AskFor::GoTo => self.go_to(text, engine).map(|w| vec![Out::Say(w)]),
        }
    }

    /// Everything graph mode can do here, each with its key (Ctrl+Enter or M).
    pub fn menu_items(&self) -> Vec<(String, GKey)> {
        let mut v: Vec<(String, GKey)> = Vec::new();
        if self.functions.is_empty() {
            if self.edit.on {
                v.push(("The drawing menu (M)".into(), GKey::EditMenu));
            }
            v.push((if self.edit.on { "Stop drawing (Ctrl+D)" } else { "Draw on the graph (Ctrl+D)" }.into(), GKey::Draw));
            v.push(("All the keys (H)".into(), GKey::Help));
            v.push(("Back to the document (Escape)".into(), GKey::Escape));
            return v;
        }
        if self.shape.is_some() {
            v.push(("Play the curve from here (Space)".into(), GKey::Space));
            v.push(("Next point of interest (period)".into(), GKey::Period));
            v.push(("Previous point of interest (comma)".into(), GKey::Comma));
            v.push(("Read where this is (V)".into(), GKey::V));
            v.push(("Which way the curve goes here (S)".into(), GKey::S));
            v.push(("How the curve bends here (B)".into(), GKey::B));
            v.push(("Describe the graph (I)".into(), GKey::I));
            if self.functions.len() > 1 {
                v.push(("Next curve (Tab)".into(), GKey::Tab));
            }
            v.push(("Hear the lowest and the highest note (N)".into(), GKey::N));
            v.push((
                if self.slope_sound { "Turn the slope sound off (D)".into() } else { "Turn the slope sound on: a second note for the slope after each step (D)".into() },
                GKey::D,
            ));
            v.push((format!("Change the step, now {} (F)", self.shape_step_words()), GKey::F));
            v.push(("Go to the start of the curve (Home)".into(), GKey::Home));
            v.push(("Go to the end of the curve (End)".into(), GKey::End));
            if !self.tracing {
                v.push(("Back onto the curve (C)".into(), GKey::C));
            }
            v.push(("All the keys (H)".into(), GKey::Help));
            v.push(("Back to the document (Escape)".into(), GKey::Escape));
            return v;
        }
        // A short menu, with a submenu for points, this function, derivatives, lines and the
        // rest (more.rs).
        v.push(("Play the curve from here (Space)".into(), GKey::Space));
        v.push(("Read this point (V)".into(), GKey::V));
        v.push(("Describe the graph (I)".into(), GKey::I));
        if !self.lines.is_empty() || self.diff.is_some() || (self.edit.on && !self.edit.stamps.is_empty()) {
            v.push(("Take back the last thing you did (Backspace)".into(), GKey::Back));
        }
        for part in 1..=5u8 {
            v.push((Self::part_name(part).into(), GKey::Sub(part)));
        }
        if self.functions.len() > 1 {
            v.push(("Next function (Tab)".into(), GKey::Tab));
        }
        if self.edit.on {
            v.push(("The drawing menu (M)".into(), GKey::EditMenu));
        }
        v.push((if self.edit.on { "Stop drawing (Ctrl+D)" } else { "Draw on the graph (Ctrl+D)" }.into(), GKey::Draw));
        v.push(("All the keys (H)".into(), GKey::Help));
        v.push(("Back to the document (Escape)".into(), GKey::Escape));
        v
    }
    pub fn fn_label(&self) -> String {
        if self.functions.is_empty() {
            return "empty graph, ready to draw on".into();
        }
        if self.functions.len() > 1 && self.f().label == format!("function {}", self.index + 1) {
            // (a curve read from a picture is called by its number: said once)
            format!("function {} of {}", self.index + 1, self.functions.len())
        } else if self.functions.len() > 1 {
            format!("{}, function {} of {}", self.f().label, self.index + 1, self.functions.len())
        } else {
            self.f().label.clone()
        }
    }
    fn boundary(&self) -> f64 {
        self.span.x[0].abs().max(self.span.x[1].abs())
    }
    fn on_grid(&self, x: f64) -> f64 {
        let v = (x / self.step).round() * self.step;
        (v * 1e6).round() / 1e6
    }
    fn exact(v: f64) -> String {
        graph::format_number((v * 1e6).round() / 1e6).replace('-', "minus ")
    }

    /// A height on the curve being traced. A curve known only by its points (measured from a
    /// page or a picture) is rounded to a half or a tenth; a formula, a drawing or a line is
    /// said to two decimals (y = x^2 at 0.5 is "0.25", not "0.3": a wrong number is a wrong
    /// homework answer).
    /// A student copy whose formula is hidden is known by its points too, but they come from the
    /// formula (its record lists what is "hidden"), so it is said as exactly as the teacher's.
    fn height(&self, y: f64) -> String {
        if self.measured() { say_half(y) } else { graph::say(y) }
    }

    /// The curve being traced was measured from a page or a picture (not a formula's points).
    fn measured(&self) -> bool {
        self.f().sampled.is_some() && self.record.rest.get("hidden").is_none()
    }

    /// A graph without numbers (read from a picture whose axes have none).
    pub fn is_shape(&self) -> bool {
        self.shape.is_some()
    }

    /// How near the picture's edge, or a drawn arrow, an end of a curve counts as there: as
    /// nb-core's descriptions count it (vector_graph.rs off_the_edge), 1.2% of the width.
    fn edge_slack(&self) -> f64 {
        0.012 * (self.record.span.x[1] - self.record.span.x[0]).abs()
    }

    /// At the left or right edge of the picture (its own frame, also after W widened the view).
    fn at_picture_edge(&self, x: f64) -> bool {
        let [lo, hi] = self.record.span.x;
        (x - lo).abs() <= self.edge_slack() || (x - hi).abs() <= self.edge_slack()
    }

    fn arrow_words(&self, arrow: f64) -> String {
        if self.at_picture_edge(arrow) { "An arrow shows the curve continues beyond the edge of the graph." } else { "An arrow shows the curve continues beyond what is drawn." }.into()
    }

    /// What lies past an end of a curve measured from a picture, at x: an arrow drawn there (the
    /// curve continues past what is drawn), or the edge of the picture with no dot (the picture
    /// stops there, not the curve). None for an end like any other, "The curve ends here".
    /// Where an arrow says the curve goes on, "the curve ends here" would be wrong, so it says
    /// the curve continues.
    fn beyond_words(&self, x: f64) -> Option<String> {
        let s = self.f().sampled.as_ref()?;
        let near = |v: f64| (v - x).abs() <= self.edge_slack();
        if let Some(a) = s.arrows.iter().copied().find(|a| near(*a)) {
            return Some(self.arrow_words(a));
        }
        let ends_here = s.ends().into_iter().any(near);
        let dot = s.marks.iter().any(|m| matches!(m.kind, Kind::Dot | Kind::Hole) && near(m.x));
        if !ends_here || dot {
            return None;
        }
        if self.at_picture_edge(x) {
            return Some("The curve reaches the edge of the graph.".into());
        }
        let [low, high] = self.record.span.y;
        let slack = 0.012 * (high - low).abs();
        let at = |edge: f64| s.runs.iter().flat_map(|r| [r[0], r[r.len() - 1]]).any(|p| near(p.0) && (p.1 - edge).abs() <= slack);
        let side = if at(high) { "top" } else if at(low) { "bottom" } else { return None };
        Some(format!("The curve leaves the graph at the {side}."))
    }

    /// A place of a shape graph in words (describe.rs shape_place): "on the left, just above the x-axis".
    fn place(&self, x: f64, y: f64) -> String {
        nb_core::graph_reader::describe::shape_place(x, y, self.shape.as_ref().unwrap_or(&serde_json::Value::Null))
    }
    /// Only how far across: "on the left", "left of the y-axis".
    fn across_words(&self, x: f64) -> String {
        self.place(x, 0.0).split(", ").next().unwrap_or("").to_string()
    }
    /// The letter of the height here; a line has the one of its graph.
    fn up(&self) -> &str {
        let of = self.keys[self.index].strip_prefix("line:").and_then(|id| self.lines.iter().find(|l| l.id.to_string() == id)).map(|l| l.of);
        of.and_then(|i| self.base.get(i)).unwrap_or(self.f()).up()
    }
    /// A point on the curve: "x 2, y 1.5", or for a shape graph where it is.
    fn at_words(&self, x: f64, y: f64) -> String {
        if self.shape.is_some() { self.place(x, y) } else { format!("{} {}, {} {}", self.f().across(), Self::exact(x), self.up(), self.height(y)) }
    }
    /// A point of interest of a shape graph: what it is and where, never its stand-in numbers.
    fn shape_landmark(&self, l: &Landmark) -> String {
        match l.kind {
            Kind::Crosses => format!("crosses the x-axis, {}", self.across_words(l.x)),
            Kind::Touches => format!("touches the x-axis, {}", self.across_words(l.x)),
            Kind::YAxis => format!("crosses the y-axis {}", if l.y > 0.3 { "above the x-axis" } else if l.y < -0.3 { "below the x-axis" } else { "at the x-axis" }),
            Kind::Asymptote => format!("vertical asymptote, {}", self.across_words(l.x)),
            k => format!("{}, {}", k.words(), self.place(l.x, l.y)),
        }
    }
    /// Which way a shape graph goes, in words (its slope is in stand-in units, a tenth of the
    /// frame each way, so only its sign and rough steepness mean anything).
    fn shape_slope(m: f64) -> String {
        let steep = |m: f64| if m < 0.6 { "gently" } else if m < 2.5 { "" } else { "steeply" };
        if !m.is_finite() {
            "no single direction".into()
        } else if m.abs() < 0.15 {
            "level".into()
        } else {
            let way = if m > 0.0 { "rising" } else { "falling" };
            let s = steep(m.abs());
            if s.is_empty() { way.into() } else { format!("{way} {s}") }
        }
    }
    /// The step as a part of the picture's width (a shape graph's step is in tenths of it).
    fn shape_step_words(&self) -> String {
        match self.step {
            s if s <= 0.1 => "a hundredth of the picture's width",
            s if s <= 0.25 => "a fortieth of the picture's width",
            s if s <= 0.5 => "a twentieth of the picture's width",
            _ => "a tenth of the picture's width",
        }
        .into()
    }

    pub fn where_words(&self) -> String {
        if self.shape.is_some() {
            return self.shape_where();
        }
        if !self.tracing {
            let on: Vec<String> = self
                .functions
                .iter()
                .filter(|f| {
                    let y = f.y(self.free.0);
                    y.is_finite() && (y - self.free.1).abs() <= self.step / 2.0 + 1e-9
                })
                .map(|f| f.label.clone())
                .collect();
            let tail = if on.is_empty() { String::new() } else { format!(", on {}", on.join(" and ")) };
            // (a drawing with nothing in it yet has no curve, and no letters of one)
            let (across, up) = if self.functions.is_empty() { ("x", "y") } else { (self.f().across(), self.up()) };
            return format!("{across} {}, {up} {}{tail}", Self::exact(self.free.0), Self::exact(self.free.1));
        }
        let y = self.f().y(self.x);
        if y.is_finite() {
            return format!("{} {}, {} {}", self.f().across(), Self::exact(self.x), self.up(), self.height(y));
        }
        if let (Some(l), Some(r)) = (self.f().side_limit(self.x, -1.0), self.f().side_limit(self.x, 1.0))
            && (l - r).abs() < 1e-5 * (1.0 + l.abs())
        {
            return format!("{} {}: a hole; the curve approaches {} {}", self.f().across(), Self::exact(self.x), self.up(), self.height(l));
        }
        // the end of a piece at an open dot
        if self.f().sampled.is_some()
            && let (Some(y), None) | (None, Some(y)) = (self.f().side_limit(self.x, -1.0), self.f().side_limit(self.x, 1.0))
            && self.beyond_words(self.x).is_none()
        {
            return format!("{} {}: no point here; the curve comes to {} {}", self.f().across(), Self::exact(self.x), self.up(), self.height(y));
        }
        // just past an arrow or at the picture's edge (Home and End go to the edge)
        if let Some(words) = self.beyond_words(self.x) {
            return format!("{} {}: no point drawn here. {words}", self.f().across(), Self::exact(self.x));
        }
        format!("{} {}: no point on {} here", self.f().across(), Self::exact(self.x), self.f().label)
    }

    /// where_words for a shape graph: the same cases, places in words.
    fn shape_where(&self) -> String {
        if !self.tracing {
            let on: Vec<String> = self
                .functions
                .iter()
                .filter(|f| {
                    let y = f.y(self.free.0);
                    y.is_finite() && (y - self.free.1).abs() <= self.step / 2.0 + 1e-9
                })
                .map(|f| f.label.clone())
                .collect();
            let tail = if on.is_empty() { String::new() } else { format!(", on {}", on.join(" and ")) };
            return format!("{}{tail}", self.place(self.free.0, self.free.1));
        }
        let y = self.f().y(self.x);
        if y.is_finite() {
            return self.place(self.x, y);
        }
        if let (Some(l), Some(r)) = (self.f().side_limit(self.x, -1.0), self.f().side_limit(self.x, 1.0))
            && (l - r).abs() < 1e-5 * (1.0 + l.abs())
        {
            return format!("a hole, {}", self.place(self.x, l));
        }
        if let Some(words) = self.beyond_words(self.x) {
            return format!("{}: no point drawn here. {words}", self.across_words(self.x));
        }
        format!("{}: no point on {} here", self.across_words(self.x), self.f().label)
    }

    fn path(&self, from: f64, to: f64) -> Vec<f64> {
        (0..=8).map(|k| self.f().y(from + (to - from) * k as f64 / 8.0)).collect()
    }

    /// One step along the function. Says where it is, and any point of interest landed on.
    /// A step that would go off the end of the curve (y = sqrt(x) going left past 0) stops at its
    /// end point and says so, instead of stepping on through "no point" after "no point". A curve
    /// that runs off to infinity there (y = ln(x) near 0) is not an end: the step goes on as
    /// usual. Nor is a single missing point (a hole, or an asymptote on the grid). The rule: if
    /// the graph has an end point, stop there; if it stretches on, keep going.
    fn curve_end(&mut self, to: f64, engine: &mut Engine) -> Option<String> {
        let (lo, hi) = (self.span.x[0], self.span.x[1]);
        let from = self.x;
        let to = to.clamp(lo, hi);
        let dir = (to - from).signum();
        let f = self.f();
        let y_from = f.y(from);
        if dir == 0.0 || !y_from.is_finite() || f.y(to).is_finite() {
            return None;
        }
        // it comes to an open dot, exactly at the step
        if f.sampled.is_some() && f.side_limit(to, -dir).is_some() {
            return None;
        }
        // the curve goes on just past the step: only a point is missing
        for past in [to + dir * 1e-6, to + dir * self.step * 0.5] {
            if past >= lo && past <= hi && f.y(past).is_finite() {
                return None;
            }
        }
        // where it stops, between the last point and the step
        let (mut a, mut b) = (from, to);
        for _ in 0..60 {
            let m = (a + b) / 2.0;
            if f.y(m).is_finite() { a = m } else { b = m }
        }
        let rounded = (a * 1e6).round() / 1e6;
        let mut end = if f.y(rounded).is_finite() { rounded } else { a };
        // a curve measured from a picture: its end to two decimals, as its description says it
        // ("minus 4.99", not "minus 4.9949")
        let two = (end * 100.0).round() / 100.0;
        if self.measured() {
            if f.y(two).is_finite() {
                end = two;
            } else if two != from && f.side_limit(two, -dir).is_some() {
                // an open dot between the steps
                return self.trace_to(two, engine, true);
            }
        }
        let (y_end, y_before) = (f.y(end), f.y(end - dir * 1e-3));
        // running off to infinity there, not ending
        if !y_end.is_finite() || !y_before.is_finite() || (y_end - y_before).abs() > 0.05 * (1.0 + y_before.abs()) {
            return None;
        }
        let side = if dir < 0.0 { "left" } else { "right" };
        // an arrow there, or the picture's edge: the curve goes on, or may, past what is drawn
        let beyond = self.beyond_words(end);
        // another piece further on (after an asymptote): it says so, and the next step goes there
        let next = self.f().sampled.as_ref().and_then(|s| s.end_beside(end + dir * 1e-3 * (hi - lo), dir)).map(|e| e.0).filter(|e| (lo..=hi).contains(&e.0));
        if (end - from).abs() < 1e-6 {
            if let Some((x, y)) = next {
                let (a, b) = (end.min(x), end.max(x));
                let passed: Vec<Landmark> = self.told().filter(|l| l.x > a + 1e-9 && l.x < b - 1e-9 || l.x == x).cloned().collect();
                for l in &passed {
                    engine.landmark(l.kind, l.x, self.boundary());
                }
                let passed: String = passed.iter().map(|l| format!("{}. ", self.words_for(l))).collect();
                self.x = x;
                self.prev_y = Some(y);
                engine.voice = self.voice();
                engine.step(x, y, self.boundary(), None);
                return Some(format!("{passed}The curve goes on at {}.", self.where_words()));
            }
            engine.landmark(Kind::End, end, self.boundary());
            return Some(match beyond {
                Some(words) => format!("Nothing more is drawn to the {side}. {words}"),
                None => format!("The curve ends here: nothing more to the {side}."),
            });
        }
        self.x = end;
        self.prev_y = Some(y_end);
        engine.voice = self.voice();
        engine.step(end, y_end, self.boundary(), None);
        engine.landmark(Kind::End, end, self.boundary());
        let more = match next {
            Some(_) => format!(" It goes on further to the {side}."),
            None => String::new(),
        };
        Some(format!("{}. {}{more}", self.at_words(end, y_end), beyond.unwrap_or_else(|| "The curve ends here.".into())))
    }

    fn trace_to(&mut self, x: f64, engine: &mut Engine, speak: bool) -> Option<String> {
        let (lo, hi) = (self.span.x[0], self.span.x[1]);
        let to = x.clamp(lo, hi);
        let from = self.x;
        let near = (to - from).abs() <= self.step * 2.0 + 1e-9;
        let path = if self.prev_y.is_some() && near { Some(self.path(from, to)) } else { None };
        self.x = to;
        let y = self.f().y(to);
        // points of interest passed over or landed on
        let (a, b) = if from <= to { (from, to) } else { (to, from) };
        let tol = self.step * 1e-6 + 1e-9;
        let landed: Vec<Landmark> = self.told().filter(|l| (l.x - to).abs() <= self.step / 2.0 - tol && l.kind != Kind::YAxis || (l.kind == Kind::YAxis && to.abs() < tol)).cloned().collect();
        if near {
            for l in self.told().filter(|l| l.x > a + tol && l.x < b - tol) {
                engine.landmark(l.kind, l.x, self.boundary());
            }
        }
        engine.voice = self.voice();
        // a step made with a key (speak), not a play: at once, if chosen; its rhythm is kept for
        // the slope note
        let by_key = speak && engine.delay == 0.0;
        if by_key {
            engine.key_step();
        }
        engine.instant = by_key && self.instant_steps;
        engine.step(to, y, self.boundary(), path.as_deref());
        engine.instant = false;
        if self.slope_sound {
            engine.slope_note(to, self.f().slope(to), self.boundary());
        }
        if y.is_finite() {
            self.prev_y = Some(y);
        }
        if !speak {
            return None;
        }
        let names: Vec<String> = landed.iter().map(|l| self.words_for(l)).collect();
        // More than two near one step (y = sin(20x): six or more each step) would be a long list
        // at every step: a count instead, and period and comma go to each one. Counted by place:
        // y = 2|x|^2 has a valley, touches one axis and crosses the other, all at 0, 0, and no
        // key goes from one of these to the next.
        let mut places: Vec<f64> = landed.iter().map(|l| l.x).collect();
        places.sort_by(f64::total_cmp);
        places.dedup_by(|a, b| (*a - *b).abs() <= 1e-9);
        let names = if places.len() > 2 { vec![format!("{} points of interest near here; period and comma go to each", places.len())] } else { names };
        Some(if names.is_empty() { self.where_words() } else { format!("{}. {}", self.where_words(), names.join("; ")) })
    }

    fn move_free(&mut self, dx: f64, dy: f64, engine: &mut Engine) -> String {
        self.playing = None;
        if self.tracing {
            let y = self.f().y(self.x);
            self.free = (self.x, if y.is_finite() { self.on_grid(y) } else { 0.0 });
            self.tracing = false;
        }
        let x = (self.free.0 + dx * self.step).clamp(self.span.x[0], self.span.x[1]);
        let y = (self.free.1 + dy * self.step).clamp(self.span.y[0], self.span.y[1]);
        self.free = ((x * 1e6).round() / 1e6, (y * 1e6).round() / 1e6);
        let on = self.functions.iter().find(|f| {
            let fy = f.y(self.free.0);
            fy.is_finite() && (fy - self.free.1).abs() <= self.step / 2.0 + 1e-9
        });
        if let Some(f) = on {
            engine.voice = 0;
            engine.step(self.free.0, f.y(self.free.0), self.boundary(), None);
        }
        format!("{}{}", self.where_words(), self.hint())
    }

    fn jump(&mut self, dir: i32, engine: &mut Engine) -> String {
        let here = if self.tracing { self.x } else { self.free.0 };
        let next = if dir > 0 {
            self.told().filter(|l| l.x > here + 1e-9 && l.x <= self.span.x[1]).min_by(|a, b| a.x.partial_cmp(&b.x).unwrap())
        } else {
            self.told().filter(|l| l.x < here - 1e-9 && l.x >= self.span.x[0]).max_by(|a, b| a.x.partial_cmp(&b.x).unwrap())
        };
        let Some(l) = next.cloned() else {
            let side = if dir > 0 { "right" } else { "left" };
            // a curve from a picture with an arrow that way: it goes on past what is drawn
            let slack = self.edge_slack();
            let arrow = self.f().sampled.as_ref().and_then(|s| s.arrows.iter().copied().find(|a| if dir > 0 { *a >= here - slack } else { *a <= here + slack }));
            return match arrow {
                Some(a) => format!("No more points of interest to the {side}. {}", self.arrow_words(a)),
                None => format!("No more points of interest to the {side}."),
            };
        };
        self.tracing = true;
        self.playing = None;
        self.x = l.x;
        let y = self.f().y(l.x);
        engine.landmark(l.kind, l.x, self.boundary());
        engine.voice = self.voice();
        engine.step(l.x, y, self.boundary(), None);
        if y.is_finite() {
            self.prev_y = Some(y);
        }
        // Everything at that x at once: a valley on the y-axis is both.
        let mut here: Vec<&Landmark> = self.told().filter(|m| (m.x - l.x).abs() < 1e-9).collect();
        here.sort_by_key(|m| match m.kind {
            Kind::Peak | Kind::Valley => 0,
            Kind::Crosses | Kind::Touches => 1,
            Kind::YAxis => 3,
            _ => 2,
        });
        here.iter().map(|m| self.words_for(m)).collect::<Vec<_>>().join("; ")
    }

    /// A point of interest in words, with the function's own letter for where it crosses the
    /// x-axis: h(t) crosses "at t = 2", as its readout says "t 2" (it said "at x = 2").
    fn words_for(&self, l: &Landmark) -> String {
        if self.shape.is_some() {
            return self.shape_landmark(l);
        }
        let words = landmark_words(l);
        let across = self.f().across();
        if across != "x" && l.words.is_none() && matches!(l.kind, Kind::Crosses | Kind::Touches) {
            return words.replacen("x-axis at x =", &format!("x-axis at {across} ="), 1);
        }
        words
    }

    /// "At y = 1" for a function of y.
    fn in_its_letter(&self, words: String) -> String {
        let a = self.f().across();
        if a == "x" { words } else { words.replacen("At x = ", &format!("At {a} = "), 1).replacen(" from x = ", &format!(" from {a} = "), 1) }
    }

    fn slope_words(&self) -> String {
        self.in_its_letter(self.slope_words_x())
    }
    fn slope_words_x(&self) -> String {
        let x = if self.tracing { self.x } else { self.free.0 };
        let f = self.f();
        if self.shape.is_some() {
            if !f.y(x).is_finite() {
                return "No slope: there is no point here.".into();
            }
            let h = 0.05;
            let (left, right) = ((f.y(x) - f.y(x - h)) / h, (f.y(x + h) - f.y(x)) / h);
            let (l, r) = (Self::shape_slope(left), Self::shape_slope(right));
            if left.is_finite() && right.is_finite() && l != r && (left - right).abs() > 0.5 {
                return format!("Here the curve turns: {l} from the left, {r} to the right.");
            }
            let m = f.slope(x);
            if !m.is_finite() {
                return "Here the curve's direction cannot be told.".into();
            }
            return format!("Here the curve is {}.", Self::shape_slope(m));
        }
        if !f.y(x).is_finite() {
            return format!("At x = {}: no slope, there is no point here.", Self::exact(x));
        }
        if let (Some(s), 0) = (&f.sampled, f.order) {
            // known by its points: the slope of the piece on each side
            let at = format!("At x = {}", Self::exact(x));
            let off = |y: Option<f64>| y.is_some_and(|y| !s.same(y, f.y(x)));
            return match (s.side_slope(x, -1.0), s.side_slope(x, 1.0)) {
                (Some(_), Some(_)) if s.jumps(x) => format!("{at}: no slope, the curve jumps here."),
                (l, r) if (l.is_some() || r.is_some()) && (l.is_none() || off(s.side(x, -1.0))) && (r.is_none() || off(s.side(x, 1.0))) => {
                    format!("{at}: no slope, the point here is apart from the curve.")
                }
                (Some(l), Some(r)) if s.corner(x) || (l - r).abs() > 0.25 * (1.0 + l.abs()) => {
                    format!("{at}: no single slope, a corner. From the left, {}; from the right, {}.", slope_words(l), slope_words(r))
                }
                (Some(l), Some(r)) => format!("{at}: {}.", slope_words((l + r) / 2.0)),
                (Some(m), None) => format!("{at} the curve ends. Coming from the left: {}.", slope_words(m)),
                (None, Some(m)) => format!("{at} the curve begins. Going to the right: {}.", slope_words(m)),
                (None, None) => format!("{at}: no slope, a single point."),
            };
        }
        let at = format!("At x = {}", Self::exact(x));
        if f.jumps(x) {
            return format!("{at}: no slope, the curve jumps here.");
        }
        match (f.side_slope(x, -1.0), f.side_slope(x, 1.0)) {
            (Some(l), Some(r)) if l != r && (l.is_infinite() || r.is_infinite() || (l - r).abs() > 1e-2 * (1.0 + l.abs())) => {
                return format!("{at}: no single slope, a corner. From the left, {}; from the right, {}.", slope_words(l), slope_words(r));
            }
            (Some(l), Some(_)) if l.is_infinite() => return format!("{at}: {}.", slope_words(l)),
            (Some(m), None) => return format!("{at} the curve ends. Coming from the left: {}.", slope_words(m)),
            (None, Some(m)) => return format!("{at} the curve begins. Going to the right: {}.", slope_words(m)),
            _ => {}
        }
        format!("At x = {}: {}.", Self::exact(x), slope_words(f.slope(x)))
    }

    fn limit_words(&self) -> String {
        self.in_its_letter(self.limit_words_x())
    }
    fn limit_words_x(&self) -> String {
        if self.shape.is_some() {
            return SHAPE_ONLY.into();
        }
        let x = if self.tracing { self.x } else { self.free.0 };
        let f = self.f();
        let words = |l: Option<f64>, dir: f64| match l {
            Some(v) => say(v),
            None => {
                // read from its points, beside an asymptote: the way it leaves the graph
                if let Some(s) = &f.sampled
                    && f.order == 0
                {
                    let way = s.runs_off.iter().find(|r| (r.0 - x).abs() < 1e-9 && r.1 == dir).map(|r| r.2);
                    return way.map_or("no curve", |w| if w > 0.0 { "goes up to infinity" } else { "goes down to minus infinity" }).into();
                }
                // On the way in: always higher is up to infinity (e^(1/x) is soon too large for the
                // computer, which is no missing curve), up and down without end is sin(1/x).
                let on_the_way: Vec<f64> = (2..=9).map(|k| f.y(x + dir * 10f64.powi(-k))).collect();
                if on_the_way.iter().skip(4).any(|v| v.is_nan()) {
                    "no curve".into()
                } else if on_the_way[2..].windows(2).all(|w| w[1] >= w[0]) {
                    "goes up to infinity".into()
                } else if on_the_way[2..].windows(2).all(|w| w[1] <= w[0]) {
                    "goes down to minus infinity".into()
                } else {
                    "it does not settle on a number".into()
                }
            }
        };
        let (l, r) = (f.side_limit(x, -1.0), f.side_limit(x, 1.0));
        let here = f.sampled.as_ref().filter(|_| f.order == 0).map_or(f.y(x), |s| s.told(f.y(x)));
        let value = if here.is_finite() { format!("the value is {}", say(here)) } else { "there is no point here".into() };
        let verdict = match (l, r) {
            (Some(a), Some(b)) if (a - b).abs() <= 1e-4 * (1.0 + a.abs()) || f.sampled.as_ref().is_some_and(|s| f.order == 0 && s.same(a, b)) => format!("The limit is {}.", say(a)),
            (Some(_), Some(_)) => "No limit: the two sides do not meet.".into(),
            _ => "No limit here.".into(),
        };
        format!(
            "At x = {}: from the left {}, from the right {}; {value}. {verdict}",
            Self::exact(x),
            words(l, -1.0),
            words(r, 1.0)
        )
    }

    fn bend_words(&self) -> String {
        self.in_its_letter(self.bend_words_x())
    }
    fn bend_words_x(&self) -> String {
        let x = if self.tracing { self.x } else { self.free.0 };
        let f = self.f();
        if !f.y(x).is_finite() {
            if self.shape.is_some() {
                return format!("No point on {} here.", f.label);
            }
            return format!("No point on {} at x = {}.", f.label, Self::exact(x));
        }
        if f.line.is_some() {
            return "A straight line does not bend: its second derivative is 0 everywhere.".into();
        }
        if self.shape.is_some() {
            // the bend of the drawn points, over a tenth of the frame each side (finer steps
            // only hear the pixels' corners)
            let h = 0.5;
            let v = f.y(x - h) - 2.0 * f.y(x) + f.y(x + h);
            let here = if !v.is_finite() {
                "Here the bend cannot be told: the curve stops close by.".to_string()
            } else if v.abs() < 0.05 {
                "Here the curve hardly bends.".to_string()
            } else if v > 0.0 {
                "Here the curve bends upward (concave up).".to_string()
            } else {
                "Here the curve bends downward (concave down).".to_string()
            };
            return here;
        }
        // measured across a corner or a jump, the bend is a huge number that means nothing
        if f.sampled.is_none() {
            let (l, r) = (f.side_slope(x, -1.0), f.side_slope(x, 1.0));
            let why = match (l, r) {
                _ if f.jumps(x) => "jumps here",
                (Some(l), Some(r)) if l.is_infinite() && l == r => "is vertical here",
                (Some(l), Some(r)) if l != r && (l.is_infinite() || r.is_infinite() || (l - r).abs() > 1e-2 * (1.0 + l.abs())) => "has a corner here",
                _ => "",
            };
            if !why.is_empty() {
                return format!("At x = {} there is no second derivative: the curve {why}.", Self::exact(x));
            }
        }
        let d2 = f.derivative(2);
        let base = Function::from_latex(&f.latex).ok();
        let v = match (f.order, base) {
            (0, _) => d2.y(x),
            _ => {
                let h = 1e-3 * (1.0 + x.abs());
                (f.y(x - h) - 2.0 * f.y(x) + f.y(x + h)) / (h * h)
            }
        };
        let here = if !v.is_finite() {
            format!("At x = {} the second derivative has no value.", Self::exact(x))
        } else if v.abs() < 1e-6 {
            format!("At x = {} the curve does not bend: the second derivative is 0.", Self::exact(x))
        } else if v > 0.0 {
            format!("At x = {} the curve bends upward (concave up): the second derivative is {}.", Self::exact(x), say(v))
        } else {
            format!("At x = {} the curve bends downward (concave down): the second derivative is {}.", Self::exact(x), say(v))
        };
        let inflections: Vec<String> = self.marks[self.index].iter().filter(|l| l.kind == Kind::Inflection).map(|l| format!("{}, {}", say(l.x), say(l.y))).collect();
        if inflections.is_empty() {
            format!("{here} No inflection points from x = {} to {}.", say(self.span.x[0]), say(self.span.x[1]))
        } else {
            format!("{here} Inflection points at {}.", inflections.join("; "))
        }
    }

    pub fn description(&self) -> String {
        if self.base.is_empty() {
            return format!(
                "Empty graph, ready to draw on. Shown for x from {} to {} and y from {} to {}.",
                say(self.span.x[0]),
                say(self.span.x[1]),
                say(self.span.y[0]),
                say(self.span.y[1])
            );
        }
        // A graph known by its points (a student copy, a page's graph) keeps the words it came
        // with (read: as they were before it was drawn on).
        let read = if self.base.iter().any(|f| f.sampled.is_some()) {
            self.record.rest.get("read").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| self.record.summary.clone())
        } else {
            String::new()
        };
        let parts: Vec<String> = self
            .base
            .iter()
            .filter(|f| f.sampled.is_none())
            .map(|f| {
                let w = describe_hiding(f, self.span.x[0], self.span.x[1], &self.hide);
                if w.is_empty() { f.label.clone() } else { format!("{}: {}", f.label, w.join("; ")) }
            })
            .collect();
        let verticals = self.record.rest.get("curves").and_then(|c| c.as_array()).map_or(0, |a| a.iter().filter(|c| graph::is_vertical(c)).count());
        let words_for_count = ["", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
        let vertical_words = match verticals {
            0 => String::new(),
            // a shape graph says no number at all
            n if self.shape.is_some() && n < words_for_count.len() => format!(
                " {} upright {} not traced, because a vertical line is not a function of x.",
                words_for_count[n],
                if n == 1 { "line is" } else { "lines are" }
            ),
            _ if self.shape.is_some() => " Some upright lines are not traced, because a vertical line is not a function of x.".to_string(),
            1 => " 1 vertical line is not traced, because a vertical line is not a function of x.".to_string(),
            n => format!(" {n} vertical lines are not traced, because a vertical line is not a function of x."),
        };
        if parts.is_empty() {
            return if read.trim().is_empty() { "No description.".into() } else { format!("{read}{vertical_words}") };
        }
        format!(
            "{}{}. Shown for x from {} to {} and y from {} to {}.",
            if read.is_empty() { String::new() } else { format!("{read} ") },
            parts.join(". "),
            say(self.span.x[0]),
            say(self.span.x[1]),
            say(self.span.y[0]),
            say(self.span.y[1])
        )
    }

    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// Called every frame while playing: the next step when its time has come.
    pub fn tick(&mut self, engine: &mut Engine) -> Option<String> {
        let Some(started) = self.playing else {
            // stopped some other way than a key (a line added from its window, say): what it had
            // scheduled is taken back too
            if !self.play_plan.is_empty() {
                engine.cancel_play();
                self.play_plan.clear();
            }
            return None;
        };
        // where the play is now: the step whose time has come (its sound is already scheduled)
        let k = (started.elapsed().as_secs_f64() * 1000.0 / self.play_ms.max(1) as f64) as usize;
        if let Some(&x) = self.play_plan.get(k.min(self.play_plan.len().saturating_sub(1))) {
            self.x = x;
            let y = self.f().y(x);
            if y.is_finite() {
                self.prev_y = Some(y);
            }
        }
        if k < self.play_plan.len() {
            return None;
        }
        self.playing = None;
        self.play_plan.clear();
        Some(format!("Stopped. {}", self.where_words()))
    }

    /// Playing (Space): every step from here to the right edge goes to the sound engine now,
    /// each at its own time, one every play_ms (the bass line under each). The rhythm is the
    /// sound engine's, sample by sample. It does not wait for the window's next frame: frames come
    /// at uneven times (more so on battery), which would make each step late by a varying amount.
    fn schedule_play(&mut self, engine: &mut Engine) {
        let (from, prev) = (self.x, self.prev_y);
        self.play_plan.clear();
        engine.begin_schedule();
        engine.bass = true;
        let mut k = 0usize;
        loop {
            let next = (self.on_grid(self.x) + self.step).min(self.span.x[1]);
            engine.delay = k as f64 * self.play_ms as f64 / 1000.0;
            self.trace_to(next, engine, false);
            self.play_plan.push(next);
            k += 1;
            if next >= self.span.x[1] - 1e-9 || k > 100_000 {
                break;
            }
        }
        engine.delay = 0.0;
        engine.bass = false;
        engine.end_schedule();
        self.x = from;
        self.prev_y = prev;
    }

    pub fn key(&mut self, k: GKey, engine: &mut Engine) -> Vec<Out> {
        // The teacher's locks, first of all: every way to an action (its key, the menus, the
        // app's own menu bar and shortcuts) comes in here as a GKey.
        if let Some(lock) = self.locked(k) {
            return vec![Out::Say(lock.refusal().into())];
        }
        let was_playing = self.playing.is_some();
        let mut out = self.key_here(k, engine);
        if was_playing && self.playing.is_none() {
            // stopped by this key: the steps still ahead are taken back, the key's own sound stays
            engine.cancel_play();
            self.play_plan.clear();
        }
        // a locked item stays in the menu, saying so (choosing it says what is locked)
        if !self.locks.is_empty() {
            for o in out.iter_mut() {
                if let Out::Menu { items, .. } = o {
                    for (words, key) in items.iter_mut() {
                        if self.locked(*key).is_some() {
                            words.push_str(crate::locks::LOCKED_SUFFIX);
                        }
                    }
                }
            }
        }
        out
    }

    /// The lock that stops key `k` here, if the teacher set it.
    pub fn locked(&self, k: GKey) -> Option<crate::locks::Lock> {
        if self.locks.is_empty() {
            return None;
        }
        // (as key_here reads them: Delete is Backspace, M the menu)
        crate::locks::lock_for(k, self.edit.on).filter(|l| self.locks.has(*l))
    }

    fn key_here(&mut self, k: GKey, engine: &mut Engine) -> Vec<Out> {
        let say1 = |s: String| vec![Out::Say(s)];
        // a graph without numbers: nothing that works out numbers, and no drawing on it
        if self.shape.is_some()
            && matches!(
                k,
                GKey::Draw | GKey::Tangent | GKey::Normal | GKey::Secant | GKey::WriteLine | GKey::Minus | GKey::W | GKey::ShiftW | GKey::L
                    | GKey::Concavity | GKey::Rising | GKey::Asymptotes | GKey::AddAsymptotes | GKey::HorizontalLine | GKey::GoTo | GKey::Derive(_) | GKey::Sub(_)
            )
        {
            return say1(SHAPE_ONLY.into());
        }
        if let Some(out) = self.edit_key(k, engine) {
            return out;
        }
        // keys of their own while drawing, the same as the old keys otherwise
        let k = match k {
            GKey::Enter => GKey::V,
            GKey::Delete => GKey::Back,
            GKey::M | GKey::EditMenu => GKey::Menu,
            other => other,
        };
        if self.functions.is_empty() {
            match k {
                GKey::Escape | GKey::Left | GKey::Right | GKey::Up | GKey::Down | GKey::V | GKey::I | GKey::Menu | GKey::Help | GKey::F | GKey::ShiftF | GKey::Back => {}
                GKey::Undo | GKey::Redo | GKey::R | GKey::O | GKey::G | GKey::Quote => return vec![],
                _ => return say1("Nothing is drawn on this graph yet. Ctrl+D draws on it.".into()),
            }
        }
        match k {
            GKey::Undo | GKey::Redo | GKey::R | GKey::O | GKey::G | GKey::Quote => vec![],
            GKey::Enter | GKey::Delete | GKey::M | GKey::Draw | GKey::EditMenu | GKey::Put | GKey::NewPiece | GKey::PenSmooth | GKey::DeletePoint => vec![],
            GKey::Derive(n) => {
                if self.read_only {
                    return say1("This is the student preview: the graph cannot be changed here.".into());
                }
                self.playing = None;
                self.derive(Some(n), engine)
            }
            GKey::Connect(_) | GKey::Formula | GKey::NewFunction | GKey::AddEquation | GKey::EquationMenu(_) | GKey::Tune(_) => vec![],
            GKey::ChangeEquation(_) | GKey::RemoveEquation(_) | GKey::SwapWords | GKey::Size | GKey::Erase | GKey::StopEditing => vec![],
            GKey::Escape => {
                engine.stop();
                vec![Out::Close] // (the window shows "Back to the document." without saying it)
            }
            GKey::K | GKey::J => {
                self.playing = None;
                // (after the arrows: on from where you are, as S, L and period do)
                if !self.tracing {
                    self.x = self.free.0;
                    self.prev_y = None;
                }
                self.tracing = true;
                let d = if k == GKey::K { self.step } else { -self.step };
                // (from a point between the steps, such as a curve's end, to the next step along)
                let g = self.on_grid(self.x);
                let x = if (g - self.x) * d > 1e-9 { g } else { g + d };
                if let Some(words) = self.curve_end(x, engine) {
                    return say1(words);
                }
                self.trace_to(x, engine, true).map(say1).unwrap_or_default()
            }
            GKey::Right =>say1(self.move_free(1.0, 0.0, engine)),
            GKey::Left => say1(self.move_free(-1.0, 0.0, engine)),
            GKey::Up => say1(self.move_free(0.0, 1.0, engine)),
            GKey::Down => say1(self.move_free(0.0, -1.0, engine)),
            GKey::C => {
                self.playing = None;
                let x = if self.tracing { self.x } else { self.free.0 };
                self.tracing = true;
                let x = self.on_grid(x.clamp(self.span.x[0], self.span.x[1]));
                self.trace_to(x, engine, true).map(say1).unwrap_or_default()
            }
            GKey::Space => {
                if self.playing.is_some() {
                    self.playing = None;
                    engine.stop();
                    return say1(format!("Stopped. {}", self.where_words()));
                }
                self.tracing = true;
                if self.x >= self.span.x[1] - 1e-9 {
                    self.x = self.on_grid(self.span.x[0]);
                }
                self.schedule_play(engine);
                self.playing = Some(Instant::now());
                say1("Playing.".into())
            }
            GKey::Tab | GKey::ShiftTab => {
                if self.functions.len() < 2 {
                    return say1(format!("Only one function: {}.", self.f().label));
                }
                let n = self.functions.len();
                self.index = if k == GKey::Tab { (self.index + 1) % n } else { (self.index + n - 1) % n };
                self.prev_y = None;
                self.tracing = true;
                self.follow();
                say1(format!("{}. {}", self.fn_label(), self.where_words()))
            }
            GKey::Period => say1(self.jump(1, engine)),
            GKey::Comma => say1(self.jump(-1, engine)),
            GKey::V => say1(self.where_words()),
            GKey::I => say1(self.description()),
            GKey::S => {
                self.playing = None;
                say1(self.slope_words())
            }
            GKey::L => {
                self.playing = None;
                say1(self.limit_words())
            }
            GKey::B => say1(self.bend_words()),
            GKey::D => {
                self.slope_sound = !self.slope_sound;
                say1(if self.slope_sound { "Slope sound on.".into() } else { "Slope sound off.".into() })
            }
            GKey::N => {
                let [y0, y1] = self.span.y;
                engine.notes(&[y0, (y0 + y1) / 2.0, y1], 0.6, 0.0, self.boundary());
                if self.shape.is_some() {
                    return say1("Lowest note at the bottom of the picture, middle, highest note at the top.".into());
                }
                say1(format!("Lowest note y {}, middle, highest note y {}.", say(y0), say(y1)))
            }
            GKey::F | GKey::ShiftF => {
                let i = STEPS.iter().position(|&s| s == self.step).unwrap_or(2);
                let n = STEPS.len();
                self.step = STEPS[if k == GKey::F { (i + 1) % n } else { (i + n - 1) % n }];
                if self.shape.is_some() {
                    return say1(format!("Step: {}.", self.shape_step_words()));
                }
                say1(format!("Step {}.", graph::format_number(self.step)))
            }
            GKey::W | GKey::ShiftW => {
                let factor = if k == GKey::W { 2.0 } else { 0.5 };
                let mid = (self.span.x[0] + self.span.x[1]) / 2.0;
                let half = (self.span.x[1] - self.span.x[0]) / 2.0 * factor;
                if !(1e-3..=1e6).contains(&(half * 2.0)) {
                    return say1("It cannot be made any wider or narrower.".into());
                }
                self.span.x = [mid - half, mid + half];
                self.span.y = graph::fit_y_range(&self.functions, self.span.x[0], self.span.x[1]);
                engine.set_window(self.span.x, self.span.y);
                self.marks = self.functions.iter().map(|f| landmarks(f, self.span.x[0], self.span.x[1])).collect();
                self.x = self.x.clamp(self.span.x[0], self.span.x[1]);
                say1(format!(
                    "Shown for x from {} to {} and y from {} to {}.",
                    say(self.span.x[0]),
                    say(self.span.x[1]),
                    say(self.span.y[0]),
                    say(self.span.y[1])
                ))
            }
            GKey::Home | GKey::End => {
                self.playing = None;
                self.tracing = true;
                let x = if k == GKey::Home { self.span.x[0] } else { self.span.x[1] };
                self.trace_to(x, engine, true).map(say1).unwrap_or_default()
            }
            GKey::Tangent => say1(self.add_tangent(false)),
            GKey::Normal => say1(self.add_tangent(true)),
            GKey::Secant => vec![self.ask_secant()],
            GKey::Back => self.take_back(engine),
            GKey::WriteLine => self.write_line(),
            GKey::Minus => say1(self.toggle_difference()),
            GKey::RemoveLines => say1(self.remove_lines()),
            GKey::Sub(part) => {
                self.playing = None;
                vec![Out::Menu { title: Self::part_name(part).to_string(), items: self.part_items(part) }]
            }
            GKey::Concavity => say1(self.concavity_words()),
            GKey::Rising => say1(self.rising_words()),
            GKey::Asymptotes => say1(self.asymptote_words()),
            GKey::AddAsymptotes => say1(self.add_asymptotes()),
            GKey::HorizontalLine => vec![self.ask_horizontal()],
            GKey::GoTo => vec![self.ask_go_to()],
            GKey::ListPoints => say1(self.list_points()),
            GKey::Menu => {
                self.playing = None;
                let title = if self.functions.is_empty() {
                    format!("Graph menu, at {}", self.where_words())
                } else {
                    format!("Graph menu, on {} at {}", Self::short_name(self.f()), self.where_words())
                };
                vec![Out::Menu { title, items: self.menu_items() }]
            }
            GKey::Help if self.edit.on => say1(
                "Drawing: arrow keys move, Enter puts a point (on a point: what can be done with it), M the menu of everything, N a new piece, R smooth curve or sharp corner, O open or solid dot, G moves the point, Delete deletes it, period and comma go to the next and previous point, apostrophe adds the derivative, E an equation, T plays with its numbers, W the size, Backspace or Control+Z takes back, Control+Y puts back, Control+D stops drawing. J, K, Space, I, S and L work as always."
                    .into(),
            ),
            GKey::Help if self.shape.is_some() => say1(
                "This graph gives no coordinates: places are said in words. J and K step, arrows move freely, Space plays, period and comma jump to points of interest, Tab next curve, V reads the place, I describes, S which way it goes, B how it bends, D slope sound, N lowest and highest note, F step size, Control+Enter or M the menu of everything, Escape goes back."
                    .into(),
            ),
            GKey::Question => vec![],
            GKey::Help => say1(
                "J and K step, arrows move freely, Space plays, period and comma jump to points of interest, Tab next function, V reads the point, I describes, S slope, L limits, B bend, T tangent line, Shift+T normal line, E writes the line in the document, Backspace takes it back, minus the difference, D slope sound, N lowest and highest note, F step size, W wider, Q the question above the graph, Control+Enter or M the menu of everything (its parts: points, this function, derivatives with concave up and down, lines and asymptotes, more), Control+D draws on the graph, Escape goes back."
                    .into(),
            ),
        }
    }
}

pub fn landmark_words(l: &Landmark) -> String {
    if let Some(w) = &l.words {
        return w.clone();
    }
    match l.kind {
        Kind::Crosses => format!("crosses the x-axis at x = {}", say(l.x)),
        Kind::Touches => format!("touches the x-axis at x = {}", say(l.x)),
        Kind::YAxis => format!("crosses the y-axis at y = {}", say(l.y)),
        Kind::Peak => format!("peak at {}, {}", say(l.x), say(l.y)),
        Kind::Valley => format!("valley at {}, {}", say(l.x), say(l.y)),
        Kind::Inflection => format!("inflection point at {}, {}", say(l.x), say(l.y)),
        Kind::Asymptote => format!("vertical asymptote at x = {}", say(l.x)),
        Kind::Hole => format!("hole at {}, {}", say(l.x), say(l.y)),
        Kind::Corner => format!("sharp corner at {}, {}", say(l.x), say(l.y)),
        Kind::End | Kind::Jump | Kind::Dot => format!("{} at {}, {}", l.kind.words(), say(l.x), say(l.y)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(o: Vec<Out>) -> String {
        o.into_iter()
            .filter_map(|x| match x {
                Out::Say(s) => Some(s),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// Three things at one place are one place: period cannot go to each, so they are named.
    #[test]
    fn three_things_at_one_place_are_named() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec = graph::make_graph(&["y = 2|x|^{2}".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.key(GKey::K, &mut e);
        assert_eq!(said(g.key(GKey::J, &mut e)), "x 0, y 0. touches the x-axis at x = 0; valley at 0, 0; crosses the y-axis at y = 0");
        // many places near one step are still counted
        let rec = graph::make_graph(&["y = sin(20x)".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        let words = said(g.key(GKey::K, &mut e));
        assert!(words.contains("points of interest near here; period and comma go to each"), "{words}");
    }

    fn at(latex: &str, x: f64) -> (GraphMode, Engine) {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec = graph::make_graph(&[latex.into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        (g.tracing, g.x) = (true, x);
        (g, e)
    }

    /// 1 up to 2 and 3 from there on: "from the left goes up to infinity", and a slope of 66666.
    #[test]
    fn at_a_jump_each_side_is_its_own_piece() {
        let (mut g, mut e) = at(r"f(x) = \begin{cases} 1 & x < 2 \\ 3 & x \ge 2 \end{cases}", 2.0);
        assert_eq!(said(g.key(GKey::L, &mut e)), "At x = 2: from the left 1, from the right 3; the value is 3. No limit: the two sides do not meet.");
        assert_eq!(said(g.key(GKey::S, &mut e)), "At x = 2: no slope, the curve jumps here.");
        assert!(said(g.key(GKey::Tangent, &mut e)).starts_with("The curve jumps here"));
        assert!(said(g.key(GKey::B, &mut e)).starts_with("At x = 2 there is no second derivative"));
        // pieces that meet: |x| written in two
        let (mut g, mut e) = at(r"f(x) = \begin{cases} -x & x < 0 \\ x & x \ge 0 \end{cases}", 0.0);
        assert!(said(g.key(GKey::L, &mut e)).ends_with("The limit is 0."));
        assert!(said(g.key(GKey::S, &mut e)).starts_with("At x = 0: no single slope, a corner. From the left, slope minus 1, falling; from the right, slope 1, rising"));
    }

    /// The limit of cbrt(x) at 0 was "from the left minus 0.001, from the right 0.001. No limit".
    #[test]
    fn a_vertical_tangent_is_vertical() {
        let (mut g, mut e) = at(r"y = \sqrt[3]{x}", 0.0);
        assert_eq!(said(g.key(GKey::L, &mut e)), "At x = 0: from the left 0, from the right 0; the value is 0. The limit is 0.");
        assert_eq!(said(g.key(GKey::S, &mut e)), "At x = 0: vertical, going straight up.");
        assert!(said(g.key(GKey::Tangent, &mut e)).starts_with("The tangent here is vertical: the line x = 0."));
        // sqrt(x) begins at 0 and rises: it was "going straight down"
        let (mut g, mut e) = at(r"y = \sqrt{x}", 0.0);
        assert_eq!(said(g.key(GKey::S, &mut e)), "At x = 0 the curve begins. Going to the right: vertical, going straight up.");
        // steep is not vertical: the slope of 500x is 500; of x^3 at 1, 3
        let (mut g, mut e) = at("y = x^{3}", 1.0);
        assert_eq!(said(g.key(GKey::S, &mut e)), "At x = 1: slope 3, rising.");
        assert!(said(g.key(GKey::Tangent, &mut e)).contains("y = 3x minus 2"));
        let (mut g, mut e) = at("y = 500x^{2}", 1.0);
        assert_eq!(said(g.key(GKey::S, &mut e)), "At x = 1: slope 1000, rising steeply.");
    }

    #[test]
    fn where_a_side_goes_is_said() {
        for (latex, x, left, right) in [
            ("y = e^{1/x}", 0.0, "0", "goes up to infinity"),
            (r"y = \sin(1/x)", 0.0, "it does not settle on a number", "it does not settle on a number"),
            (r"y = \ln(x)", 0.0, "no curve", "goes down to minus infinity"),
            (r"y = \frac{1}{x}", 0.0, "goes down to minus infinity", "goes up to infinity"),
            (r"y = \frac{1}{(x-1)^2}", 1.0, "goes up to infinity", "goes up to infinity"),
            (r"y = \tan(x)", std::f64::consts::FRAC_PI_2, "goes up to infinity", "goes down to minus infinity"),
        ] {
            let (mut g, mut e) = at(latex, x);
            let words = said(g.key(GKey::L, &mut e));
            assert!(words.contains(&format!("from the left {left}, from the right {right};")), "{latex}: {words}");
        }
    }

    #[test]
    fn a_corner_has_no_second_derivative() {
        let (mut g, mut e) = at("y = |x|", 0.0);
        assert!(said(g.key(GKey::B, &mut e)).starts_with("At x = 0 there is no second derivative: the curve has a corner here."));
        assert!(said(g.key(GKey::S, &mut e)).contains("a corner"));
        let (mut g, mut e) = at("y = x^{2}", 0.0);
        assert!(said(g.key(GKey::B, &mut e)).contains("the second derivative is 2."));
    }

    /// A = 1200 - 4y^2 at y = 1: A is 1196 and the slope -8, so the line is A = -8y + 1204.
    #[test]
    fn lines_have_the_letters_of_their_graph() {
        let (mut g, mut e) = at("A = 1200 - 4y^{2}", 1.0);
        assert_eq!(said(g.key(GKey::V, &mut e)), "y 1, A 1196", "{:?}", g.f().label);
        let words = said(g.key(GKey::Tangent, &mut e));
        assert!(words.starts_with("Tangent line at y = 1, where A is 1196: A = minus 8y plus 1204."), "{words}");
        assert!(said(g.key(GKey::S, &mut e)).starts_with("At y = 1: slope minus 8"));
        assert!(said(g.key(GKey::L, &mut e)).starts_with("At y = 1: "));
        let out = g.key(GKey::WriteLine, &mut e);
        let Some(Out::Write { latex, words }) = out.iter().find(|o| matches!(o, Out::Write { .. })) else { panic!("nothing written") };
        assert_eq!(latex, "A = -8y + 1204");
        assert!(words.contains("at y = 1"), "{words}");
        // and an ordinary graph as before
        let (mut g, mut e) = at("y = x^{2}", 1.0);
        assert!(said(g.key(GKey::Tangent, &mut e)).starts_with("Tangent line at x = 1, where y is 1: y = 2x minus 1."));
    }

    /// After the arrows, K goes on from where you are and not from where you left the curve.
    #[test]
    fn k_goes_on_from_the_free_place() {
        let (mut g, mut e) = at("y = x^{2}", 0.0);
        for _ in 0..4 {
            g.key(GKey::Right, &mut e);
        }
        assert!(said(g.key(GKey::K, &mut e)).starts_with("x 2.5, y 6.25"));
    }

    /// ln x, cos x and x + sin x come near no line; x + 1/x comes near y = x.
    #[test]
    fn slant_asymptotes_are_not_invented() {
        for latex in [r"y = \ln(x)", r"y = \cos(x)", r"y = x + \sin(x)", r"y = 2x + \cos(x)"] {
            let (g, _) = at(latex, 1.0);
            assert!(!g.asymptote_words().contains("slant:"), "{latex}: {}", g.asymptote_words());
        }
        let (g, _) = at(r"y = x + \frac{1}{x}", 1.0);
        assert!(g.asymptote_words().contains("slant: y = x, on both sides"), "{}", g.asymptote_words());
        let (g, _) = at(r"y = \frac{2x^2 + 3x + 100}{x}", 1.0);
        assert!(g.asymptote_words().contains("slant: y = 2x plus 3, on both sides"), "{}", g.asymptote_words());
    }

    #[test]
    fn exploring_a_parabola_by_keys() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec = graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap();
        let (mut g, words) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        assert!(words.contains("x 0, y minus 4"), "{words}");
        // K steps right by 0.5: y = 0.25 - 4 = -3.75, a formula said to two decimals (it was
        // "minus 3.8", the rounding for curves measured from a page)
        assert_eq!(said(g.key(GKey::K, &mut e)), "x 0.5, y minus 3.75");
        // period: the next point of interest to the right is the zero at 2
        assert_eq!(said(g.key(GKey::Period, &mut e)), "crosses the x-axis at x = 2");
        assert_eq!(said(g.key(GKey::S, &mut e)), "At x = 2: slope 4, rising steeply."); // 2x at 2
        assert!(said(g.key(GKey::L, &mut e)).ends_with("The limit is 0."));
        assert_eq!(said(g.key(GKey::Comma, &mut e)), "valley at 0, minus 4; crosses the y-axis at y = minus 4");
        assert!(said(g.key(GKey::B, &mut e)).starts_with("At x = 0 the curve bends upward (concave up): the second derivative is 2."));
        assert!(!e.log.is_empty(), "notes were written down (and not played)");
        assert!(matches!(g.key(GKey::Escape, &mut e).last(), Some(Out::Close)));
    }

    /// A picture whose axes have no numbers (a figure's numbers with shape_graph, as nb-core's
    /// for_notebook gives them) becomes a graph line; exploring it says places in words and no
    /// number at all, whatever key is pressed.
    #[test]
    fn a_graph_without_numbers_says_places_in_words() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        // y = 0.3x^2 - 3 in stand-in units: a valley under the x-axis, crossing it twice
        let samples: Vec<[f64; 2]> = (0..=100).map(|i| -5.0 + i as f64 * 0.1).map(|x| [x, 0.3 * x * x - 3.0]).collect();
        let numbers = serde_json::json!({"status": "no_scale", "message": "Its axes have no numbers to measure by.",
            "summary": "The curve starts on the left, near the top.", "shape_only": true,
            "shape_graph": {"units": "tenths of the frame, not numbers", "axis_span": {"x": [-5.0, 5.0], "y": [-5.0, 5.0]},
                "curves": [{"dashed": false, "continues": [], "start": [-5.0, 4.5], "end": [5.0, 4.5], "samples": samples,
                            "turning_points": [{"kind": "valley", "at": [0.0, -3.0]}], "crosses_x_axis_at": [-3.16, 3.16]}],
                "points": [], "upright_dashed": [[2.0, 0.0, 3.0]]}});
        let figure = serde_json::json!({"type": "coordinate_graph", "numbers": numbers});
        let mut kept = None;
        let mut graph = |g: serde_json::Value| {
            kept = Some(g);
            "g1".to_string()
        };
        let mut picture = |_: &str| None;
        let html = crate::pdfimport::figure_html(&figure, &mut crate::pdfimport::Sinks { doc_id: "pasted", graph: &mut graph, picture: &mut picture });
        assert!(html.contains(r#"class="graph-line""#) && html.contains("Graph, shape only: Description: The curve starts"), "{html}");
        let rec: GraphRecord = serde_json::from_value(kept.unwrap()).unwrap();
        let (mut g, words) = GraphMode::open("g1", &rec, 0.5, &mut e).unwrap();
        assert!(words.contains("Shape only") && words.contains("at the y-axis, below the x-axis"), "{words}");
        let mut all = vec![words];
        let push = |o: Vec<Out>, all: &mut Vec<String>| {
            for x in o {
                match x {
                    Out::Say(s) => all.push(s),
                    Out::Menu { title, items } => {
                        all.push(title);
                        all.extend(items.into_iter().map(|i| i.0));
                    }
                    Out::Ask { .. } | Out::Write { .. } => all.push("1 (asked or wrote)".into()),
                    _ => {}
                }
            }
        };
        assert_eq!(said(g.key(GKey::K, &mut e)), "in the middle, below the x-axis"); // (only within 0.3 of it is "at the y-axis")
        assert_eq!(said(g.key(GKey::Period, &mut e)), "crosses the x-axis, on the right");
        assert_eq!(said(g.key(GKey::S, &mut e)), "Here the curve is rising.");
        assert_eq!(said(g.key(GKey::Comma, &mut e)), "valley, at the y-axis, below the x-axis; crosses the y-axis below the x-axis");
        assert_eq!(said(g.key(GKey::B, &mut e)), "Here the curve bends upward (concave up).");
        for k in [
            GKey::K, GKey::J, GKey::Period, GKey::Period, GKey::Period, GKey::Comma, GKey::S, GKey::B, GKey::V, GKey::I, GKey::L, GKey::Tangent,
            GKey::Normal, GKey::Secant, GKey::WriteLine, GKey::Minus, GKey::W, GKey::Draw, GKey::Right, GKey::Up, GKey::V, GKey::C, GKey::F, GKey::N,
            GKey::Menu, GKey::Help, GKey::Home, GKey::End, GKey::Tab,
        ] {
            let o = g.key(k, &mut e);
            push(o, &mut all);
        }
        for w in &all {
            assert!(!w.chars().any(|c| c.is_ascii_digit()), "a number was said: {w}");
        }
        assert!(all.iter().any(|w| w == SHAPE_ONLY), "the tangent says why it cannot be drawn");
    }

    /// The same on real pictures: MATH_NOTEBOOK_SHAPE_FILE is nbcore's `pictures` output (JSON).
    /// Every graph without numbers in it is explored with every key, and nothing but names
    /// ("function 2") and counts may be numbers. (cargo test ... -- --ignored)
    #[test]
    #[ignore]
    fn real_graphs_without_numbers_say_no_numbers() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let Ok(path) = std::env::var("MATH_NOTEBOOK_SHAPE_FILE") else { return };
        let all: Vec<serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let names = crate::re(r"(function|curve|Curve) \d+( of \d+)?|\d+ points of interest|\d+ (times|solid dots|open dots|level|upright)");
        let mut seen = 0;
        for r in &all {
            let n = &r["notebook"];
            if n.get("shape_graph").is_none() {
                continue;
            }
            let figure = serde_json::json!({"type": "coordinate_graph", "numbers": n});
            let mut kept = None;
            let mut graph = |g: serde_json::Value| {
                kept = Some(g);
                "g".to_string()
            };
            let mut picture = |_: &str| None;
            crate::pdfimport::figure_html(&figure, &mut crate::pdfimport::Sinks { doc_id: "pasted", graph: &mut graph, picture: &mut picture });
            let Some(g) = kept else { continue };
            let rec: GraphRecord = serde_json::from_value(g).unwrap();
            let mut e = Engine::new();
            let Ok((mut gm, words)) = GraphMode::open("g", &rec, 0.5, &mut e) else { continue };
            seen += 1;
            let mut said_all = vec![words];
            for _ in 0..gm.functions.len().max(1) {
                for k in [GKey::Home, GKey::K, GKey::K, GKey::Period, GKey::Period, GKey::Comma, GKey::S, GKey::B, GKey::V, GKey::Up, GKey::Right, GKey::C, GKey::End, GKey::I, GKey::Tab] {
                    for o in gm.key(k, &mut e) {
                        match o {
                            Out::Say(s) => said_all.push(s),
                            Out::Menu { title, .. } => said_all.push(title),
                            _ => {}
                        }
                    }
                }
            }
            if std::env::var("MATH_NOTEBOOK_SHAPE_SHOW").is_ok_and(|v| v.parse() == Ok(seen)) {
                eprintln!("{}", said_all.join("
"));
            }
            for w in said_all {
                let rest = names.replace_all(&w, "");
                assert!(!rest.chars().any(|c| c.is_ascii_digit()), "a number was said: {w}");
            }
        }
        assert!(seen > 0, "no graph without numbers in the file");
        eprintln!("{seen} graphs without numbers explored");
    }

    #[test]
    fn a_hole_is_said() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec = graph::make_graph(&["y = \\frac{x^{2} - 4}{x - 2}".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = 1.5;
        assert_eq!(said(g.key(GKey::K, &mut e)), "x 2: a hole; the curve approaches y 4. hole at 2, 4");
    }

    #[test]
    fn stepping_stops_at_the_end_of_a_curve_but_not_at_infinity() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        // sqrt(x) starts at (0, 0): J stops there, and again says there is nothing more
        let rec = graph::make_graph(&["y = \\sqrt{x}".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = 0.5;
        assert!(said(g.key(GKey::J, &mut e)).starts_with("x 0, y 0"));
        assert_eq!(said(g.key(GKey::J, &mut e)), "The curve ends here: nothing more to the left.");
        assert_eq!(g.x, 0.0);
        assert_eq!(said(g.key(GKey::K, &mut e)), "x 0.5, y 0.71"); // sqrt(0.5) = 0.7071
        // an end between the steps: sqrt(x - 0.3) ends at 0.3
        let rec = graph::make_graph(&["y = \\sqrt{x - 0.3}".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = 0.5;
        assert_eq!(said(g.key(GKey::J, &mut e)), "x 0.3, y 0. The curve ends here.");
        assert_eq!(said(g.key(GKey::K, &mut e)), "x 0.5, y 0.45. crosses the x-axis at x = 0.3"); // sqrt(0.2) = 0.447, two decimals
        // ln(x) runs down to minus infinity at 0: that is not an end, stepping goes on
        let rec = graph::make_graph(&["y = \\ln(x)".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = 0.5;
        assert!(said(g.key(GKey::J, &mut e)).contains("no point"));
        assert_eq!(g.x, 0.0);
        // 1/x: one missing point on the grid, not an end
        let rec = graph::make_graph(&["y = \\frac{1}{x}".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = -0.5;
        g.key(GKey::K, &mut e);
        assert_eq!(g.x, 0.0);
        assert_eq!(said(g.key(GKey::K, &mut e)), "x 0.5, y 2");
    }

    /// Straight samples from (x0, y0) to (x1, y1), as a reading lists a curve's points.
    fn samples(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[f64; 2]> {
        (0..=40).map(|i| i as f64 / 40.0).map(|t| [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t]).collect()
    }

    /// A graph read from a PDF's own drawing: f in three blue pieces from x = -4.99 to 4.98, on a
    /// frame from -5 to 5, with an arrow at each outer end (the left piece's start, the right
    /// piece's end). At those ends it must say the curve continues, not that it ends.
    #[test]
    fn a_curve_with_arrows_says_it_continues_beyond_the_edge() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec: GraphRecord = serde_json::from_value(serde_json::json!({
            "summary": "The graph shows x from −5 to 5 and y from −4 to 4.",
            "span": {"x": [-5.0, 5.0], "y": [-4.0, 4.0]},
            "curves": [
                {"color": "blue", "dashed": false, "label": null, "continues": [], "kind": "curve",
                 "start": [-3.0, -3.63], "end": [3.0, 0.57], "samples": samples(-3.0, -3.63, 3.0, 0.57)},
                {"color": "blue", "dashed": false, "label": null, "continues": ["start"], "kind": "curve",
                 "start": [-4.99, -1.62], "end": [-3.0, -3.6], "samples": samples(-4.9949, -1.615, -3.0001, -3.5998)},
                {"color": "blue", "dashed": false, "label": "f(x)", "continues": ["end"], "kind": "straight pieces",
                 "start": [3.0, 1.0], "end": [4.98, 0.74], "corners": [[3.0, 1.0], [3.39, 0.9], [3.83, 0.83], [4.36, 0.78], [4.98, 0.74]]}
            ],
            "points": [{"coordinate": [-3.0, -3.6], "kind": "solid dot", "color": "blue"}, {"coordinate": [3.0, 0.55], "kind": "open dot", "color": "blue"},
                       {"coordinate": [3.0, 1.0], "kind": "solid dot", "color": "blue"}]
        }))
        .unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        assert_eq!(g.functions.len(), 1, "the three pieces are one function, f(x)");
        let goes_on = "An arrow shows the curve continues beyond the edge of the graph.";
        // stepping left onto the last point drawn, then once more
        g.x = -4.5;
        assert_eq!(said(g.key(GKey::J, &mut e)), format!("x minus 4.99, y minus 1.6. {goes_on}")); // (the line's height at -4.99: -1.62)
        assert_eq!(said(g.key(GKey::J, &mut e)), format!("Nothing more is drawn to the left. {goes_on}"));
        assert_eq!(g.x, -4.99);
        assert_eq!(said(g.key(GKey::Comma, &mut e)), format!("No more points of interest to the left. {goes_on}"));
        // Home and End go to the frame's edge, where nothing is drawn
        assert_eq!(said(g.key(GKey::End, &mut e)), format!("x 5: no point drawn here. {goes_on}"));
        assert_eq!(said(g.key(GKey::J, &mut e)), "x 4.5, y 0.8"); // (the straight piece from 4.36, 0.78 to 4.98, 0.74)
        assert_eq!(said(g.key(GKey::Period, &mut e)), format!("No more points of interest to the right. {goes_on}"));
        assert_eq!(said(g.key(GKey::K, &mut e)), format!("x 4.98, y 0.7. {goes_on}"));
        assert_eq!(said(g.key(GKey::Home, &mut e)), format!("x minus 5: no point drawn here. {goes_on}"));
    }

    /// A curve from a picture that stops at the frame with no arrow is cut off by the picture,
    /// not ended; one that stops inside the frame with no arrow ends there.
    #[test]
    fn a_curve_cut_off_by_the_frame_reaches_its_edge() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec: GraphRecord = serde_json::from_value(serde_json::json!({
            "summary": "", "span": {"x": [-5.0, 5.0], "y": [-4.0, 4.0]}, "points": [],
            "curves": [{"color": "black", "dashed": false, "label": null, "continues": [], "kind": "curve",
                        "start": [-4.99, 2.0], "end": [1.8, 1.0], "samples": samples(-4.99, 2.0, 1.8, 1.0)}]
        }))
        .unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = -4.5;
        assert_eq!(said(g.key(GKey::J, &mut e)), "x minus 4.99, y 2. The curve reaches the edge of the graph.");
        assert_eq!(said(g.key(GKey::J, &mut e)), "Nothing more is drawn to the left. The curve reaches the edge of the graph.");
        assert_eq!(said(g.key(GKey::Comma, &mut e)), "No more points of interest to the left.", "no arrow: nothing said of one");
        // an end between the steps, inside the frame
        g.x = 1.5;
        assert_eq!(said(g.key(GKey::K, &mut e)), "x 1.8, y 1. The curve ends here.");
        assert_eq!(said(g.key(GKey::K, &mut e)), "The curve ends here: nothing more to the right.");
    }

    /// 2 + 3/(x - 1) as a page draws it: two pieces that leave the graph at the bottom and at the
    /// top, a dashed upright line at 1 and a dashed level line at 2.
    #[test]
    fn an_asymptote_drawn_on_a_page_is_stepped_over_and_told() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let branch = |a: f64, b: f64| -> Vec<[f64; 2]> { (0..=100).map(|i| a + (b - a) * i as f64 / 100.0).map(|x| [x, 2.0 + 3.0 / (x - 1.0)]).collect() };
        let rec: GraphRecord = serde_json::from_value(serde_json::json!({
            "summary": "", "span": {"x": [-4.0, 6.0], "y": [-4.0, 6.0]}, "points": [],
            "curves": [{"color": "blue", "dashed": false, "label": null, "continues": [], "kind": "curve", "samples": branch(-4.0, 0.4999)},
                       {"color": "black", "dashed": true, "label": null, "continues": [], "kind": "straight pieces", "corners": [[-4.0, 2.0], [6.0, 2.0]]},
                       {"color": "black", "dashed": true, "label": null, "continues": [], "kind": "straight pieces", "corners": [[1.0, -4.0], [1.0, 6.0]]},
                       {"color": "blue", "dashed": false, "label": null, "continues": [], "kind": "curve", "samples": branch(1.75, 6.0)}]
        }))
        .unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        assert_eq!(g.functions.iter().map(|f| f.label.as_str()).collect::<Vec<_>>(), ["function 1", "dashed line y = 2"]);
        g.x = 0.0;
        assert_eq!(said(g.key(GKey::K, &mut e)), "x 0.5, y minus 4");
        assert_eq!(said(g.key(GKey::K, &mut e)), "vertical asymptote at x = 1. The curve goes on at x 1.75, y 6.");
        assert_eq!(said(g.key(GKey::J, &mut e)), "vertical asymptote at x = 1. The curve goes on at x 0.5, y minus 4.");
        assert_eq!(said(g.key(GKey::Period, &mut e)), "vertical asymptote at x = 1");
        assert_eq!(said(g.key(GKey::L, &mut e)), "At x = 1: from the left goes down to minus infinity, from the right goes up to infinity; there is no point here. No limit here.");
    }

    #[test]
    fn a_function_of_t_is_stepped_in_t() {
        // h(t) = ln(t + t^3), defined for t > 0 only.
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec = graph::make_graph(&[r"h(t) = \ln (t + t^{3})".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = 0.0;
        assert!(said(g.key(GKey::K, &mut e)).starts_with("t 0.5, y minus 0.47.")); // ln(0.625) = -0.47
        g.x = -0.5;
        assert!(said(g.key(GKey::K, &mut e)).starts_with("t 0: no point on h(t)"));
    }

    #[test]
    fn space_schedules_the_whole_play_and_a_key_stops_it() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec = graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = 3.5;
        e.log.clear();
        assert_eq!(said(g.key(GKey::Space, &mut e)), "Playing.");
        // 4, 4.5 and 5 go to the sound engine at once, 0.4 s apart, with the bass line
        assert_eq!(g.play_plan, vec![4.0, 4.5, 5.0]);
        let steps: Vec<(f64, bool)> = e.log.iter().filter(|h| h.bass).map(|h| (h.at, h.bass)).collect();
        assert_eq!(steps.iter().map(|s| s.0).collect::<Vec<_>>(), vec![0.0, 0.4, 0.8]);
        assert_eq!(g.x, 3.5, "the readout follows the time, not the scheduling");
        // the window follows: at 0.5 s the second step
        g.playing = Some(Instant::now() - std::time::Duration::from_millis(500));
        assert_eq!(g.tick(&mut e), None);
        assert_eq!(g.x, 4.5);
        // a key stops it: the rest is taken back
        g.key(GKey::K, &mut e);
        assert!(g.playing.is_none() && g.play_plan.is_empty());
        // played to the end: "Stopped." with where it is
        g.x = 4.5;
        g.key(GKey::Space, &mut e);
        g.playing = Some(Instant::now() - std::time::Duration::from_millis(1000));
        assert!(g.tick(&mut e).unwrap().starts_with("Stopped. x 5, y 21"));
    }

    #[test]
    fn tangent_normal_and_secant_lines_worked_by_hand() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec = graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        g.x = 1.0;
        // at x = 1: y = -3, slope 2x = 2, so the tangent is y = 2x - 5
        assert_eq!(
            said(g.key(GKey::Tangent, &mut e)),
            "Tangent line at x = 1, where y is minus 3: y = 2x minus 5. It touches the curve here with the same slope. Tab goes to it."
        );
        assert!(said(g.key(GKey::Tangent, &mut e)).starts_with("Already on the graph: tangent line to y = x^2 - 4 at x = 1"));
        // the normal: slope -1/2 through (1, -3): y = -0.5x - 2.5
        assert_eq!(
            said(g.key(GKey::Normal, &mut e)),
            "Normal line at x = 1, where y is minus 3: y = minus 0.5x minus 2.5. It crosses the curve here at a right angle to the tangent, so its slope is minus 1 over 2. Tab goes to it."
        );
        // the secant from 1 to 3: (1, -3) and (3, 5), slope 4: y = 4x - 7
        assert!(matches!(g.key(GKey::Secant, &mut e).first(), Some(Out::Ask { default, .. }) if default == "2"));
        assert_eq!(g.add_secant("1").unwrap_err(), "The other x must be different from 1: a secant line goes through two points.");
        assert_eq!(
            g.add_secant("3").unwrap(),
            "Secant line through 1, minus 3 and 3, 5: y = 4x minus 7. Its slope, 4, is the average rate of change between them. Tab goes to it."
        );
        assert_eq!(g.functions.len(), 4, "the curve and three lines");
        // E writes the newest line made from this function: the secant
        let out = g.key(GKey::WriteLine, &mut e);
        assert!(matches!(&out[0], Out::Write { words, latex } if words == "Secant line to y = x^2 - 4 through x = 1 and x = 3: " && latex == "y = 4x - 7"));
        // Backspace takes the newest line back
        assert!(said(g.key(GKey::Back, &mut e)).starts_with("Taken away: the secant line through x = 1 and x = 3."));
        assert_eq!(g.functions.len(), 3);
        assert!(said(g.key(GKey::RemoveLines, &mut e)).starts_with("Tangent and normal lines removed."));
        // the menu offers what can be done here
        assert!(matches!(g.key(GKey::Sub(4), &mut e).first(), Some(Out::Menu { items, .. }) if items.iter().any(|(l, k)| l.starts_with("Add the tangent") && *k == GKey::Tangent)));
    }

    #[test]
    fn difference_of_two_functions() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        let rec = graph::make_graph(&["y = x^{2}".into(), "y = 2x".into()], 0).unwrap();
        let (mut g, _) = GraphMode::open("g", &rec, 0.5, &mut e).unwrap();
        let w = said(g.key(GKey::Minus, &mut e));
        assert!(w.starts_with("difference: y = x^2 minus y = 2x: above zero where y = x^2 is higher"), "{w}");
        // x^2 - 2x is 0 at 0 and 2, and -1 at its valley (1, -1)
        assert_eq!(said(g.key(GKey::Period, &mut e)), "valley at 1, minus 1");
        assert_eq!(said(g.key(GKey::Period, &mut e)), "crosses the x-axis at x = 2");
        // each function has its own sound: the difference is the third
        assert_eq!(e.log.last().unwrap().voice, 2);
        assert!(said(g.key(GKey::Minus, &mut e)).starts_with("Difference removed."));
    }

    #[test]
    fn lines_written_as_in_a_document() {
        assert_eq!(line_equation(2.0, -5.0), ("y = 2x - 5".to_string(), "y = 2x - 5".to_string()));
        assert_eq!(line_equation(-1.0, 3.0).1, "y = -x + 3");
        assert_eq!(line_equation(1.0 / 9.0, 0.0), (r"y = \frac{1}{9}x".to_string(), "y = (1/9)x".to_string()));
        assert_eq!(line_equation(0.0, 4.0).1, "y = 4");
        assert_eq!(slope_words(0.25), "slope 0.25, rising gently");
        assert_eq!(slope_words(-1.0), "slope minus 1, falling");
        assert_eq!(slope_words(0.0), "flat, slope 0");
    }
}
