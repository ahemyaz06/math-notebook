//! A graph drawn in the document, above its description, and the frame graph mode draws in.
//!
//! How a curve is drawn: the function is worked out at 601 places across the window, left to
//! right, and neighbouring places are joined by short straight lines. 600 short lines look
//! smooth, because each is about a pixel wide. Where the function has no value (a hole, past an
//! end) or jumps (an asymptote, a piece that starts at another height) the line is broken, so
//! nothing is drawn that is not part of the curve. egui then hands the lines to the graphics
//! card as triangles.
//!
//! Speed: working out 601 heights takes well under a millisecond for a written function, and it
//! is done once for a graph, not at every frame (`NotebookApp::picture_of` keeps the result).

use crate::diagram::DiagramPicture;
use crate::graph::{self, Function, GraphRecord, Kind};
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Stroke};
use nb_diagram::Diagram;

/// The room kept for the picture above a graph's description, in points.
pub const HEIGHT: f32 = 240.0;
/// The picture's width, when the window is wide enough.
pub const WIDTH: f32 = 380.0;
/// The places worked out across the window, less one.
const PLACES: usize = 600;

/// What is above a graph's description: curves on their axes, or vertices and edges.
pub enum Drawing {
    Curves(Picture),
    Vertices(Diagram, DiagramPicture),
}

impl Drawing {
    /// From the graph's record in the notebook. None: this version cannot read it.
    pub fn of(rec: &serde_json::Value) -> Option<Drawing> {
        Some(match crate::diagram::typed(rec) {
            Some(typed) => Drawing::Vertices(Diagram::read(typed).ok()?, DiagramPicture::default()),
            None => Drawing::Curves(Picture::new(&serde_json::from_value(rec.clone()).ok()?)),
        })
    }

    /// The whole picture in `r`, as the strokes and words it is made of.
    pub fn inks(&self, r: Rect, dark: bool) -> Vec<Ink> {
        match self {
            Drawing::Curves(p) => p.inks(r, dark),
            Drawing::Vertices(d, p) => p.inks(d, r, dark, None),
        }
    }
}

/// One curve: its unbroken stretches of points.
pub type Curve = Vec<Vec<(f64, f64)>>;

pub struct Picture {
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub curves: Vec<Curve>,
    /// Dots of the graph: x, y, open.
    pub dots: Vec<(f64, f64, bool)>,
    /// Upright dashed lines (asymptotes the graph says it has).
    pub uprights: Vec<f64>,
    /// No numbers on the axes (a graph read from a picture that has none).
    pub shape_only: bool,
}

/// The points of `f` across x0..x1, broken where it has no value or jumps.
pub fn curve(f: &Function, x: [f64; 2], y: [f64; 2]) -> Curve {
    // a curve known by its points (read from a PDF or a picture): those points, to its very ends
    if let Some(s) = &f.sampled
        && f.order == 0
    {
        return s.runs.iter().filter(|r| r.len() > 1).cloned().collect();
    }
    let tall = (y[1] - y[0]).abs().max(1e-12);
    let mut out: Curve = vec![];
    let mut run: Vec<(f64, f64)> = vec![];
    for i in 0..=PLACES {
        let at = x[0] + (x[1] - x[0]) * i as f64 / PLACES as f64;
        let h = f.y(at);
        // far outside the window: not drawn (and a sign change through infinity is not joined)
        let shown = h.is_finite() && h > y[0] - tall && h < y[1] + tall;
        let joined = shown && run.last().is_none_or(|&(px, py)| !jumps(f, (px, py), (at, h), tall));
        if !joined && !run.is_empty() {
            out.push(std::mem::take(&mut run));
        }
        if shown {
            run.push((at, h));
        }
    }
    if !run.is_empty() {
        out.push(run);
    }
    out.retain(|r| r.len() > 1);
    out
}

/// Whether the curve jumps between two neighbouring places: the gap between them is halved 25
/// times, each time keeping the half with the larger change. A steep curve's change shrinks with
/// the gap; a jump's does not.
fn jumps(f: &Function, a: (f64, f64), b: (f64, f64), tall: f64) -> bool {
    let limit = 0.02 * tall;
    if (b.1 - a.1).abs() < limit {
        return false;
    }
    let (mut a, mut b) = (a, b);
    for _ in 0..25 {
        let m = (a.0 + b.0) / 2.0;
        let h = f.y(m);
        if !h.is_finite() {
            return true;
        }
        if (h - a.1).abs() > (b.1 - h).abs() { b = (m, h) } else { a = (m, h) }
        if (b.1 - a.1).abs() < limit {
            return false;
        }
    }
    true
}

impl Picture {
    pub fn new(rec: &GraphRecord) -> Picture {
        let (fs, _) = graph::base_of(rec);
        let (x, y) = (rec.span.x, rec.span.y);
        let hidden = graph::hidden_kinds(&graph::hidden_keys(rec));
        let mut dots: Vec<(f64, f64, bool)> = vec![];
        let mut dot = |x: f64, y: f64, open: bool| {
            if y.is_finite() && !dots.iter().any(|d| (d.0 - x).abs() < 1e-6 && (d.1 - y).abs() < 1e-6) {
                dots.push((x, y, open));
            }
        };
        for p in &rec.points {
            if let (Some(x), Some(y)) = (p["coordinate"][0].as_f64(), p["coordinate"][1].as_f64()) {
                dot(x, y, p["kind"].as_str() == Some("open dot"));
            }
        }
        for d in graph::drawings_of(rec) {
            for q in d.pieces.iter().flat_map(|p| p.points.iter()).filter(|q| q.open) {
                dot(q.x, q.y, true);
            }
        }
        let mut uprights: Vec<f64> = vec![];
        for f in &fs {
            for l in graph::landmarks(f, x[0], x[1]).into_iter().filter(|l| !hidden.contains(&l.kind)) {
                match l.kind {
                    Kind::Hole => dot(l.x, l.y, true),
                    Kind::Asymptote if !uprights.iter().any(|u| (u - l.x).abs() < 1e-6) => uprights.push(l.x),
                    _ => {}
                }
            }
        }
        Picture {
            x,
            y,
            curves: fs.iter().map(|f| curve(f, x, y)).collect(),
            dots,
            uprights,
            shape_only: rec.rest.get("units").and_then(|u| u.as_str()) == Some("shape"),
        }
    }

    fn inks(&self, r: Rect, dark: bool) -> Vec<Ink> {
        let mut out = frame_inks(r, self.x, self.y, !self.shape_only, dark);
        let at = |x: f64, y: f64| place(r, self.x, self.y, x, y);
        let quiet = if dark { Color32::from_gray(170) } else { Color32::from_gray(110) };
        for &u in &self.uprights {
            out.push(Ink::Line { points: vec![at(u, self.y[0]), at(u, self.y[1])], width: 1.5, colour: quiet, dashed: true });
        }
        for (k, c) in self.curves.iter().enumerate() {
            for run in c {
                out.push(Ink::Line { points: run.iter().map(|&(x, y)| at(x, y)).collect(), width: 2.5, colour: colour(k, dark), dashed: false });
            }
        }
        for &(x, y, open) in &self.dots {
            let c = colour(0, dark);
            out.push(Ink::Dot { at: at(x, y), size: DOT, fill: if open { ground(dark) } else { c }, edge: c });
        }
        out
    }
}

/// One thing drawn. The window, the PDF file and the Word file's picture are all made from these,
/// so a graph looks the same in each. Everything is cut off at the picture's edge.
pub enum Ink {
    /// The background, with rounded corners in the window.
    Ground(Color32),
    Border(Color32),
    Line { points: Vec<Pos2>, width: f32, colour: Color32, dashed: bool },
    /// `size`: from its middle to its edge. With no fill it is a ring.
    Dot { at: Pos2, size: f32, fill: Color32, edge: Color32 },
    /// An area with straight sides, such as the head of an arrow.
    Area { corners: Vec<Pos2>, colour: Color32 },
    /// A number on an axis: centred under `at`, or (`left`) ending at `at`, beside it.
    Number { at: Pos2, text: String, left: bool, colour: Color32 },
    /// Words with their middle at `at`. `behind`: the ground under them, when they are on a line.
    Words { at: Pos2, text: String, size: f32, colour: Color32, behind: Option<Color32> },
}
/// The size of the numbers, and of a dot, in points.
pub const NUMBER: f32 = 12.0;
pub const DOT: f32 = 4.5;

/// Draws the strokes in the window.
pub fn show(p: &Painter, r: Rect, inks: Vec<Ink>) {
    let inside = p.with_clip_rect(p.clip_rect().intersect(r));
    for ink in inks {
        match ink {
            Ink::Ground(c) => drop(p.rect_filled(r, 4.0, c)),
            Ink::Border(c) => drop(p.rect_stroke(r, 4.0, Stroke::new(1.0, c), egui::StrokeKind::Inside)),
            Ink::Line { points, width, colour, dashed: false } => drop(inside.add(egui::Shape::line(points, Stroke::new(width, colour)))),
            Ink::Line { points, width, colour, .. } => inside.extend(egui::Shape::dashed_line(&points, Stroke::new(width, colour), 6.0, 5.0)),
            Ink::Dot { at, size, fill, edge } => drop(inside.circle(at, size, fill, Stroke::new(2.0, edge))),
            Ink::Area { corners, colour } => drop(inside.add(egui::Shape::convex_polygon(corners, colour, Stroke::NONE))),
            Ink::Number { at, text, left, colour } => {
                let align = if left { egui::Align2::RIGHT_CENTER } else { egui::Align2::CENTER_TOP };
                inside.text(at, align, text, FontId::proportional(NUMBER), colour);
            }
            Ink::Words { at, text, size, colour, behind } => {
                let words = inside.layout_no_wrap(text, FontId::proportional(size), colour);
                let place = Rect::from_center_size(at, words.size());
                if let Some(c) = behind {
                    inside.rect_filled(place.expand2(egui::vec2(1.0, -1.0)), 0.0, c);
                }
                inside.galley(place.min, words, colour);
            }
        }
    }
}

/// Curves are told apart by colour (and, in words, by their names in the description).
pub fn colour(k: usize, dark: bool) -> Color32 {
    let (light, night) = [((20, 90, 200), (110, 170, 255)), ((200, 70, 20), (255, 150, 90)), ((20, 130, 70), (100, 210, 140)), ((130, 50, 170), (205, 145, 245))][k % 4];
    let (r, g, b) = if dark { night } else { light };
    Color32::from_rgb(r, g, b)
}

pub fn ground(dark: bool) -> Color32 {
    if dark { Color32::from_gray(22) } else { Color32::WHITE }
}
/// The axes and their numbers, the edges of a graph and its frame.
pub fn quiet(dark: bool) -> Color32 {
    if dark { Color32::from_gray(190) } else { Color32::from_gray(70) }
}

/// Where a point of the graph is on the screen. (The screen's y grows downward, the graph's up.)
pub fn place(r: Rect, x: [f64; 2], y: [f64; 2], px: f64, py: f64) -> Pos2 {
    let v = (r.max.y - ((py - y[0]) / (y[1] - y[0])) as f32 * r.height()).clamp(r.min.y - 4000.0, r.max.y + 4000.0);
    egui::pos2(r.min.x + ((px - x[0]) / (x[1] - x[0])) as f32 * r.width(), v)
}

/// 1, 2 or 5 times a power of ten, so that about `want` grid lines fit across `width`.
fn nice_step(width: f64, want: f64) -> f64 {
    let raw = (width / want).abs().max(1e-12);
    let ten = 10f64.powf(raw.log10().floor());
    let m = raw / ten;
    ten * if m < 1.5 { 1.0 } else if m < 3.5 { 2.0 } else if m < 7.5 { 5.0 } else { 10.0 }
}

/// The background, the grid, the two axes and their numbers, drawn in the window.
pub fn frame(p: &Painter, r: Rect, x: [f64; 2], y: [f64; 2], numbers: bool, dark: bool) {
    show(p, r, frame_inks(r, x, y, numbers, dark));
}

fn frame_inks(r: Rect, x: [f64; 2], y: [f64; 2], numbers: bool, dark: bool) -> Vec<Ink> {
    let faint = if dark { Color32::from_gray(50) } else { Color32::from_gray(225) };
    let axis = quiet(dark);
    let at = |a: f64, b: f64| place(r, x, y, a, b);
    let line = |a: Pos2, b: Pos2, width: f32, colour: Color32| Ink::Line { points: vec![a, b], width, colour, dashed: false };
    let mut out = vec![Ink::Ground(ground(dark))];
    let (sx, sy) = (nice_step(x[1] - x[0], r.width() as f64 / 45.0), nice_step(y[1] - y[0], r.height() as f64 / 35.0));
    let ticks = |a: f64, b: f64, s: f64| ((a / s).ceil() as i64..=(b / s).floor() as i64).take(60).map(move |k| k as f64 * s);
    out.extend(ticks(x[0], x[1], sx).map(|v| line(at(v, y[0]), at(v, y[1]), 1.0, faint)));
    out.extend(ticks(y[0], y[1], sy).map(|v| line(at(x[0], v), at(x[1], v), 1.0, faint)));
    // the axes, when they are in the window; the numbers are beside them, or at the edge
    if (x[0]..=x[1]).contains(&0.0) {
        out.push(line(at(0.0, y[0]), at(0.0, y[1]), 1.5, axis));
    }
    if (y[0]..=y[1]).contains(&0.0) {
        out.push(line(at(x[0], 0.0), at(x[1], 0.0), 1.5, axis));
    }
    if numbers {
        let near = |v: f64| v.abs() < 1e-9;
        let label = |v: f64| graph::format_number((v * 1e6).round() / 1e6);
        let base = at(0.0, 0.0).y.clamp(r.min.y, r.max.y - 16.0);
        for v in ticks(x[0], x[1], sx).filter(|v| !near(*v)) {
            let c = at(v, 0.0).x;
            if c > r.min.x + 8.0 && c < r.max.x - 8.0 {
                out.push(Ink::Number { at: egui::pos2(c, base + 1.0), text: label(v), left: false, colour: axis });
            }
        }
        let side = at(0.0, 0.0).x.clamp(r.min.x + 28.0, r.max.x);
        for v in ticks(y[0], y[1], sy).filter(|v| !near(*v)) {
            let c = at(0.0, v).y;
            if c > r.min.y + 8.0 && c < r.max.y - 8.0 {
                out.push(Ink::Number { at: egui::pos2(side - 4.0, c), text: label(v), left: true, colour: axis });
            }
        }
    }
    out.push(Ink::Border(axis));
    out
}

/// What a Word or PDF file gets for a graph's line: its picture (when its record can be read)
/// and, under it, the same words as in the notebook ("Graph: Description: ...") without the ones
/// about the notebook's keys. The picture is marked as decoration, so a screen reader reads that
/// one line and nothing twice.
pub struct Exported {
    pub picture: Option<Drawing>,
    /// "Graph:", written bold.
    pub name: String,
    pub words: String,
}

pub fn exported(id: &str, text: &str, graphs: &[(String, serde_json::Value)]) -> Exported {
    let text = text.trim();
    let text = text.strip_suffix(crate::doc::open_words(text)).unwrap_or(text).trim_end();
    let (name, words) = text.split_once(": ").unwrap_or(("Graph", text));
    let picture = graphs.iter().find(|(k, _)| k == id).and_then(|(_, rec)| Drawing::of(rec));
    Exported { picture, name: format!("{name}:"), words: words.to_string() }
}

/// Where graph mode starts a new line in the description under its picture: the places (character
/// numbers) of the spaces shown as line ends. A line ends after each sentence, after each ";"
/// between facts, and after the function's name (the first ":" of a sentence). Never inside
/// brackets: a piecewise function's "(x when x <= 1; 2 - x otherwise)" stays whole.
pub fn fact_breaks(text: &[char]) -> Vec<usize> {
    let mut out = vec![];
    let (mut depth, mut named) = (0usize, false);
    for i in 0..text.len() {
        match text[i] {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if text[i] != ' ' || i == 0 || i + 1 == text.len() || depth > 0 {
            continue;
        }
        match text[i - 1] {
            ':' if !named => {
                named = true;
                out.push(i);
            }
            ';' => {
                named = true; // (a later ":" belongs to a fact)
                out.push(i);
            }
            '.' | '!' | '?' => {
                named = false;
                out.push(i);
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        let mut c: Vec<char> = s.chars().collect();
        for i in fact_breaks(&c.clone()) {
            c[i] = '\n';
        }
        c.into_iter().collect::<String>().split('\n').map(String::from).collect()
    }

    #[test]
    fn a_description_is_one_fact_a_line() {
        assert_eq!(
            lines("y = x^2 - 4: crosses the x-axis at x = minus 2, 2; valley at 0, minus 4. Shown for x from minus 5 to 5."),
            ["y = x^2 - 4:", "crosses the x-axis at x = minus 2, 2;", "valley at 0, minus 4.", "Shown for x from minus 5 to 5."]
        );
        assert_eq!(
            lines("y, piecewise (x when x <= 1; 2 - x when otherwise): peak at 1.5, 1. Function 2: ends at 3, 0."),
            ["y, piecewise (x when x <= 1; 2 - x when otherwise):", "peak at 1.5, 1.", "Function 2:", "ends at 3, 0."]
        );
    }

    fn picture(l: &str) -> Picture {
        Picture::new(&graph::make_graph(&[l.into()], 0).unwrap())
    }

    #[test]
    fn a_curve_is_broken_only_where_the_function_is() {
        assert_eq!(picture("y = x^{3} - 3x").curves[0].len(), 1);
        // 1/x: two branches, and its asymptote drawn at 0
        let p = picture("y = \\frac{1}{x}");
        assert_eq!((p.curves[0].len(), p.uprights.clone()), (2, vec![0.0]));
        // tan x from -5 to 5: asymptotes at -3pi/2, -pi/2, pi/2, 3pi/2, so five branches
        assert_eq!(picture("y = \\tan x").curves[0].len(), 5);
        // steep is not broken
        assert_eq!(picture("y = \\sin(20x)").curves[0].len(), 1);
        // (x^2 - 4)/(x - 2) has a hole at (2, 4)
        assert!(picture("y = \\frac{x^{2} - 4}{x - 2}").dots.iter().any(|d| (d.0 - 2.0).abs() < 1e-6 && (d.1 - 4.0).abs() < 1e-3 && d.2));
        // sqrt(x + 2) starts at -2
        let p = picture("y = \\sqrt{x + 2}");
        assert!((p.curves[0][0][0].0 + 2.0).abs() < 0.02);
    }

    #[test]
    fn grid_steps_are_round() {
        assert_eq!([nice_step(10.0, 8.0), nice_step(31.0, 7.0), nice_step(0.9, 8.0)], [1.0, 5.0, 0.1]);
    }
}
