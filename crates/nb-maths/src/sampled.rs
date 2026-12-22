//! A curve known only by its points: a student copy whose formula is hidden (its `curves`, made
//! by teacher.rs), or a graph read from a PDF. Heights between
//! two points are on the straight line between them; a null in the samples is a break (a jump,
//! an asymptote, a gap). The points of interest are the ones the record names, with the words
//! the record gives for them.

use crate::graph::{Kind, Landmark, say};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Sampled {
    /// Unbroken runs of points, each in order of x.
    pub runs: Vec<Vec<(f64, f64)>>,
    pub marks: Vec<Landmark>,
    /// Where (x) an end of its curves is drawn with an arrow: the curve continues past what is
    /// drawn (the record's "continues": "start", "end" or both).
    pub arrows: Vec<f64>,
    /// Its dots: x, y, and whether it is solid.
    dots: Vec<(f64, f64, bool)>,
    /// How far it reaches across and up.
    size: (f64, f64),
    /// Its points were worked out from a formula (600 of them), not measured on a page or a picture.
    exact: bool,
    /// Where it runs off beside an asymptote: its x, the side the curve is on (-1 left, 1 right),
    /// and which way it goes there (1 up, -1 down).
    pub runs_off: Vec<(f64, f64, f64)>,
}

/// The x of each end of `curve` drawn with an arrow.
fn arrow_ends(curve: &Value) -> Vec<f64> {
    curve.get("continues").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter_map(|side| curve.get(side).and_then(pair)).map(|p| p.0).collect()
}

fn pair(v: &Value) -> Option<(f64, f64)> {
    Some((v.get(0)?.as_f64()?, v.get(1)?.as_f64()?))
}
fn numbers(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
}

impl Sampled {
    /// From one curve of a record, and the record's dots (holes, single points).
    pub fn new(curve: &Value, dots: &[Value]) -> Sampled {
        Sampled::points_of(curve, dots).with_dots(dots)
    }

    /// The points as they are and what the record says of them.
    fn points_of(curve: &Value, dots: &[Value]) -> Sampled {
        let mut runs: Vec<Vec<(f64, f64)>> = vec![vec![]];
        let points = curve.get("samples").or_else(|| curve.get("corners")).and_then(Value::as_array).cloned().unwrap_or_default();
        for p in &points {
            match pair(p) {
                Some(xy) => runs.last_mut().unwrap().push(xy),
                None => {
                    if !runs.last().unwrap().is_empty() {
                        runs.push(vec![]);
                    }
                }
            }
        }
        runs.retain(|r| !r.is_empty());
        for r in &mut runs {
            r.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        }
        let mut s = Sampled { runs, marks: vec![], arrows: arrow_ends(curve), dots: vec![], size: (0.0, 0.0), exact: points.len() >= 500, runs_off: vec![] };
        let mut out = Vec::new();
        for t in curve.get("turning_points").and_then(Value::as_array).into_iter().flatten() {
            let Some((x, y)) = t.get("at").and_then(pair) else { continue };
            let peak = t.get("kind").and_then(Value::as_str) == Some("peak");
            out.push(Landmark { kind: if peak { Kind::Peak } else { Kind::Valley }, x, y, words: Some(format!("{} at {}, {}", if peak { "peak" } else { "valley" }, say(x), say(y))) });
        }
        let mut roots: Vec<(f64, bool)> = numbers(curve.get("crosses_x_axis_at")).into_iter().map(|x| (x, false)).collect();
        roots.extend(numbers(curve.get("touches_x_axis_at")).into_iter().map(|x| (x, true)));
        for &(x, touches) in &roots {
            out.push(Landmark {
                kind: if touches { Kind::Touches } else { Kind::Crosses },
                x,
                y: 0.0,
                words: Some(format!("{} the x-axis at {}", if touches { "touches" } else { "crosses" }, say(x))),
            });
        }
        let y_axis = curve.get("crosses_y_axis_at").and_then(Value::as_f64);
        if let Some(y) = y_axis
            && !roots.iter().any(|r| r.0 == 0.0)
        {
            out.push(Landmark { kind: Kind::YAxis, x: 0.0, y, words: Some(format!("crosses the y-axis at {}", say(y))) });
        }
        for sh in curve.get("shapes").and_then(Value::as_array).into_iter().flatten() {
            let Some((x, y)) = sh.get("at").and_then(pair) else { continue };
            let corner = sh.get("kind").and_then(Value::as_str) == Some("corner");
            let words = sh.get("label").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("{} at {}, {}", if corner { "corner" } else { "end" }, say(x), say(y)));
            out.push(Landmark { kind: if corner { Kind::Corner } else { Kind::End }, x, y, words: Some(words) });
        }
        // Where it crosses the y-axis, when the record does not say. Not for a curve read from a
        // picture whose two readers disagreed there ("y_axis_unsure", nb-core's second opinion):
        // its y-crossing was taken away and must not come back here as a point of interest.
        let unsure = curve.get("y_axis_unsure").and_then(Value::as_bool) == Some(true);
        if !unsure && !out.iter().any(|l| l.kind == Kind::YAxis || (l.x == 0.0 && matches!(l.kind, Kind::Crosses | Kind::Touches))) {
            let y = s.y(0.0);
            if y.is_finite() {
                let y = (y * 100.0).round() / 100.0 + 0.0;
                out.push(if y == 0.0 {
                    Landmark { kind: Kind::Crosses, x: 0.0, y: 0.0, words: Some("crosses the x-axis at 0".into()) }
                } else {
                    Landmark { kind: Kind::YAxis, x: 0.0, y, words: Some(format!("crosses the y-axis at {}", say(y))) }
                });
            }
        }
        for a in numbers(curve.get("asymptotes")) {
            out.push(Landmark { kind: Kind::Asymptote, x: a, y: f64::NAN, words: Some(format!("vertical asymptote at x = {}", say(a))) });
        }
        for d in dots {
            let Some((x, y)) = d.get("coordinate").and_then(pair) else { continue };
            let kind = d.get("kind").and_then(Value::as_str).unwrap_or("solid dot");
            let words = d.get("label").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("{kind} at {}, {}", say(x), say(y)));
            out.push(Landmark { kind: if kind == "open dot" { Kind::Hole } else { Kind::Dot }, x, y, words: Some(words) });
        }
        out.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
        s.marks = out;
        s
    }

    /// The curves of one function (pieces of one colour drawn side by side along x), its dots,
    /// and the dashed vertical lines it runs off beside (its asymptotes).
    pub fn group(curves: &[&Value], dots: &[Value], asymptotes: &[f64]) -> Sampled {
        let mut runs = Vec::new();
        let mut marks = Vec::new();
        let mut arrows = Vec::new();
        let mut exact = !curves.is_empty();
        for c in curves {
            let one = Sampled::points_of(c, &[]);
            exact &= one.exact;
            runs.extend(one.runs);
            marks.extend(one.marks);
            arrows.extend(one.arrows);
        }
        // a y-axis crossing is said once
        let mut seen_y = false;
        marks.retain(|m: &Landmark| {
            if m.kind == Kind::YAxis {
                if seen_y {
                    return false;
                }
                seen_y = true;
            }
            true
        });
        for &a in asymptotes {
            if !marks.iter().any(|m| m.kind == Kind::Asymptote && (m.x - a).abs() < 1e-9) {
                marks.push(Landmark { kind: Kind::Asymptote, x: a, y: f64::NAN, words: Some(format!("vertical asymptote at x = {}", say(a))) });
            }
        }
        for d in dots {
            let Some((x, y)) = d.get("coordinate").and_then(pair) else { continue };
            let kind = d.get("kind").and_then(Value::as_str).unwrap_or("solid dot");
            let words = d.get("label").and_then(Value::as_str).map(String::from).unwrap_or_else(|| format!("{kind} at {}, {}", say(x), say(y)));
            marks.push(Landmark { kind: if kind == "open dot" { Kind::Hole } else { Kind::Dot }, x, y, words: Some(words) });
        }
        marks.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
        Sampled { runs, marks, arrows, dots: vec![], size: (0.0, 0.0), exact, runs_off: vec![] }.with_dots(dots)
    }

    /// Where each unbroken run of its points begins and ends (x).
    pub fn ends(&self) -> Vec<f64> {
        self.runs.iter().flat_map(|r| [r[0].0, r[r.len() - 1].0]).collect()
    }

    /// The second derivative at x, from the points: how far the middle of three heights is from
    /// the line through the other two. The three are a little apart (so the rounding of the
    /// points does not count as a bend), and moved to one side where the curve ends or has a
    /// sharp corner between them. 0 where the bend is too small to tell from that rounding.
    pub fn second(&self, x: f64) -> f64 {
        if !self.y(x).is_finite() {
            return f64::NAN;
        }
        let all = || self.runs.iter().flatten();
        let (lo, hi) = all().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let (low, high) = all().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.1), b.max(p.1)));
        // a formula's curve has 600 points, worked out; one read from a page or a picture has
        // fewer, measured, and less exact
        let (part, noise) = if self.exact { (0.02, 1e-4) } else { (0.06, 5e-3) };
        let h = part * (hi - lo);
        if h <= 0.0 {
            return f64::NAN;
        }
        let corner = |a: f64, b: f64| self.marks.iter().any(|m| m.kind == Kind::Corner && a + 1e-9 < m.x && m.x < b - 1e-9);
        for c in [x, x + h, x - h] {
            let y = |x: f64| self.side(x, 1.0).or_else(|| self.side(x, -1.0)).unwrap_or(f64::NAN);
            let v = y(c - h) - 2.0 * y(c) + y(c + h);
            // (three heights of one piece: over a jump they would tell a bend that is not there)
            let one_piece = self.runs.iter().any(|r| r[0].0 <= c - h + 1e-9 && c + h <= r[r.len() - 1].0 + 1e-9);
            if v.is_finite() && one_piece && !corner(c - h, c + h) {
                return if v.abs() < noise * (high - low) { 0.0 } else { v / (h * h) };
            }
        }
        f64::NAN
    }

    /// The height at x: a solid dot's where there is one, else on the line between the two points
    /// around it. NaN off the curve and at an open dot.
    pub fn y(&self, x: f64) -> f64 {
        if let Some(v) = self.dot_at(x) {
            return v;
        }
        self.runs.iter().find(|r| x >= r[0].0 - 1e-9 && x <= r[r.len() - 1].0 + 1e-9).map_or(f64::NAN, |r| along(r, x))
    }

    /// What the dots at x say the height is: at a jump that of the solid one, at an open dot alone
    /// NaN. None without a dot on the curve there.
    fn dot_at(&self, x: f64) -> Option<f64> {
        let here: Vec<&(f64, f64, bool)> = self.dots.iter().filter(|d| (d.0 - x).abs() <= 1e-6 * (1.0 + x.abs())).collect();
        if here.is_empty() {
            return None;
        }
        let sides = [self.side(x, -1.0), self.side(x, 1.0)];
        let (on, off): (Vec<&(f64, f64, bool)>, Vec<&(f64, f64, bool)>) = here.into_iter().partition(|d| sides.iter().flatten().any(|y| self.same(*y, d.1)));
        if let Some(d) = on.iter().find(|d| d.2) {
            return Some(d.1);
        }
        // (a solid dot over or under a hole is the value there)
        (!on.is_empty()).then(|| off.iter().find(|d| d.2).map_or(f64::NAN, |d| d.1))
    }

    /// The run of points that comes to x from one side (dir -1 from the left, 1 from the right).
    /// The ends are measured, so one that stops just before x comes to it too.
    fn run_beside(&self, x: f64, dir: f64) -> Option<&Vec<(f64, f64)>> {
        let t = x + dir * 1e-3 * self.size.0;
        self.runs.iter().find(|r| r.len() > 1 && r[0].0 <= t && t <= r[r.len() - 1].0)
    }

    /// The height the curve comes to at x from one side; None where there is no curve on that side.
    pub fn side(&self, x: f64, dir: f64) -> Option<f64> {
        self.run_beside(x, dir).map(|r| along(r, x.clamp(r[0].0, r[r.len() - 1].0)))
    }

    /// The nearest end of a piece on one side of x: its place, and the height a little before it.
    pub fn end_beside(&self, x: f64, dir: f64) -> Option<((f64, f64), f64)> {
        let end = |r: &Vec<(f64, f64)>| {
            let (e, inside) = if dir < 0.0 { (r[r.len() - 1], -0.02) } else { (r[0], 0.02) };
            (e, along(r, e.0 + inside * self.size.0))
        };
        self.runs.iter().filter(|r| r.len() > 1).map(end).filter(|(e, _)| (e.0 - x) * dir >= -1e-3 * self.size.0).min_by(|a, b| (a.0.0 - x).abs().total_cmp(&(b.0.0 - x).abs()))
    }

    /// The slope on one side of x.
    pub fn side_slope(&self, x: f64, dir: f64) -> Option<f64> {
        let r = self.run_beside(x, dir)?;
        let (x, h) = (x.clamp(r[0].0, r[r.len() - 1].0), 1e-5 * (1.0 + x.abs()));
        Some((along(r, x + dir * h) - along(r, x)) / (dir * h))
    }

    /// Are two heights the same, as far as the drawing can tell?
    pub fn same(&self, a: f64, b: f64) -> bool {
        (a - b).abs() <= 0.015 * self.size.1
    }

    /// Does the curve come to two different heights at x?
    pub fn jumps(&self, x: f64) -> bool {
        matches!((self.side(x, -1.0), self.side(x, 1.0)), (Some(a), Some(b)) if !self.same(a, b))
    }

    /// Is a sharp corner drawn at x?
    pub fn corner(&self, x: f64) -> bool {
        self.marks.iter().any(|m| m.kind == Kind::Corner && (m.x - x).abs() <= 1e-3 * self.size.0)
    }

    /// Is p on the curve, give or take `by` (across, up)?
    pub fn holds(&self, p: (f64, f64), by: (f64, f64)) -> bool {
        let at = |q: (f64, f64)| ((q.0 - p.0) / by.0, (q.1 - p.1) / by.1);
        self.runs.iter().any(|r| {
            r.windows(2).any(|w| {
                let (a, b) = (at(w[0]), at(w[1]));
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let d = dx * dx + dy * dy;
                let t = if d == 0.0 { 0.0 } else { (-(a.0 * dx + a.1 * dy) / d).clamp(0.0, 1.0) };
                (a.0 + t * dx).hypot(a.1 + t * dy) <= 1.0
            }) || (r.len() == 1 && at(r[0]).0.hypot(at(r[0]).1) <= 1.0)
        })
    }

    /// A height with the digits that a measured one has: 1.998 on a graph 8 high is 2.
    pub fn told(&self, y: f64) -> f64 {
        if self.exact || !y.is_finite() || self.size.1 <= 0.0 {
            return y;
        }
        let k = 10f64.powi((2 - (self.size.1 / 2.0).log10().floor() as i32).max(0));
        (y * k).round() / k + 0.0
    }

    /// The dots, its size, and what follows from them: a piece that ends at a dot ends exactly
    /// there, and the height on the y-axis is that of the solid dot.
    fn with_dots(mut self, dots: &[Value]) -> Sampled {
        self.dots = dots.iter().filter_map(|d| {
            let (x, y) = d.get("coordinate").and_then(pair)?;
            Some((x, y, d.get("kind").and_then(Value::as_str) != Some("open dot")))
        }).collect();
        let range = |of: &dyn Fn(&(f64, f64)) -> f64| {
            let (lo, hi) = self.runs.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(of(p)), b.max(of(p))));
            if hi > lo { hi - lo } else { 0.0 }
        };
        let (w, h) = (range(&|p| p.0), range(&|p| p.1));
        self.size = (w, if h > 0.0 { h } else { w });
        let (w, h) = self.size;
        for r in self.runs.iter_mut().filter(|r| r.len() > 1) {
            let near = |p: (f64, f64)| self.dots.iter().map(|d| (((d.0 - p.0) / (0.01 * w)).hypot((d.1 - p.1) / (0.015 * h)), (d.0, d.1))).filter(|d| d.0 <= 1.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|d| d.1);
            if let Some(d) = near(r[0]) {
                r.retain(|p| p.0 > d.0);
                r.insert(0, d);
            }
            if let Some(d) = near(r[r.len() - 1]) {
                r.retain(|p| p.0 < d.0);
                r.push(d);
            }
        }
        // a measured end has two digits too many: 0.4999 is 0.5
        if !self.exact && w > 0.0 {
            let k = 10f64.powi((2 - (w / 2.0).log10().floor() as i32).max(0));
            for r in self.runs.iter_mut().filter(|r| r.len() > 1) {
                let last = r.len() - 1;
                let (a, b) = ((r[0].0 * k).round() / k + 0.0, (r[last].0 * k).round() / k + 0.0);
                if a < r[1].0 {
                    r[0].0 = a;
                }
                if b > r[last - 1].0 {
                    r[last].0 = b;
                }
            }
        }
        if let Some(i) = self.marks.iter().position(|m| m.kind == Kind::YAxis) {
            let y = self.y(0.0);
            if !y.is_finite() {
                self.marks.remove(i);
            } else if !self.same(y, self.marks[i].y) {
                let y = self.told(y);
                self.marks[i].y = y;
                self.marks[i].words = Some(format!("crosses the y-axis at {}", say(y)));
                if y == 0.0 {
                    self.marks.remove(i);
                }
            }
        }
        self
    }
}

/// The height at x on one run of points.
fn along(r: &[(f64, f64)], x: f64) -> f64 {
    if r.len() == 1 {
        return r[0].1;
    }
    let i = r.partition_point(|p| p.0 < x).clamp(1, r.len() - 1);
    let (p, q) = (r[i - 1], r[i]);
    if (q.0 - p.0).abs() < 1e-12 {
        return q.1;
    }
    let t = ((x - p.0) / (q.0 - p.0)).clamp(0.0, 1.0);
    p.1 + t * (q.1 - p.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_from_its_points() {
        // y = x^2 at -2, -1, 0, 1, 2; a break; then (3, 1), (4, 1)
        let c = serde_json::json!({
            "kind": "curve", "label": "the function",
            "samples": [[-2, 4], [-1, 1], [0, 0], [1, 1], [2, 4], null, [3, 1], [4, 1]],
            "turning_points": [{"kind": "valley", "at": [0, 0]}], "crosses_x_axis_at": [], "touches_x_axis_at": [0],
            "crosses_y_axis_at": null, "asymptotes": [], "shapes": []
        });
        let s = Sampled::new(&c, &[]);
        assert_eq!(s.y(0.5), 0.5, "halfway between (0, 0) and (1, 1)");
        assert_eq!(s.y(-1.5), 2.5);
        assert!(s.y(2.5).is_nan(), "the break");
        assert_eq!(s.y(3.5), 1.0);
        let words: Vec<String> = s.marks.iter().map(|m| m.words.clone().unwrap()).collect();
        assert_eq!(words, ["valley at 0, 0", "touches the x-axis at 0"], "turning points first, as graph-mode.js lists them");
    }

    /// The floor function from x = -1 to 2: three level pieces, each with a solid dot at its start
    /// and an open one at its end. At each step the value is the solid dot's, the sides are the
    /// two levels, and there is no slope and no bend.
    #[test]
    fn the_steps_of_the_floor_function() {
        let piece = |n: f64| serde_json::json!({"kind": "straight pieces", "corners": [[n, n], [n + 0.9999, n]], "crosses_y_axis_at": if n == -1.0 { Some(-1.0) } else { None }});
        let dot = |x: f64, y: f64, kind: &str| serde_json::json!({"coordinate": [x, y], "kind": kind});
        let pieces: Vec<Value> = [-1.0, 0.0, 1.0].map(piece).into();
        let dots: Vec<Value> = [-1.0, 0.0, 1.0].into_iter().flat_map(|n| [dot(n, n, "solid dot"), dot(n + 1.0, n, "open dot")]).collect();
        let s = Sampled::group(&pieces.iter().collect::<Vec<_>>(), &dots, &[]);
        for n in [0.0, 1.0] {
            assert_eq!((s.y(n), s.side(n, -1.0), s.side(n, 1.0)), (n, Some(n - 1.0), Some(n)), "at {n}");
            assert!(s.jumps(n));
            assert_eq!(s.second(n), 0.0, "level on both sides of {n}: no bend");
        }
        assert_eq!((s.y(0.5), s.side_slope(0.5, 1.0), s.jumps(0.5)), (0.0, Some(0.0), false));
        assert!(s.y(2.0).is_nan() && s.side(2.0, -1.0) == Some(1.0) && s.side(2.0, 1.0).is_none(), "it ends at an open dot");
        assert!(!s.marks.iter().any(|m| m.kind == Kind::YAxis), "floor(0) is 0, not -1: {:?}", s.marks);
    }

    /// x + 1 with a hole at 1, and a solid dot over it at (1, 4): the value is 4, the limit 2.
    #[test]
    fn a_value_apart_from_the_curve() {
        let c = serde_json::json!({"kind": "straight pieces", "corners": [[-3, -2], [3, 4]]});
        let hole = serde_json::json!({"coordinate": [1, 2], "kind": "open dot"});
        let over = serde_json::json!({"coordinate": [1, 4], "kind": "solid dot"});
        let s = Sampled::new(&c, &[hole.clone()]);
        assert!(s.y(1.0).is_nan() && s.side(1.0, -1.0) == Some(2.0) && !s.jumps(1.0));
        assert_eq!(Sampled::new(&c, &[hole, over.clone()]).y(1.0), 4.0);
        assert_eq!(Sampled::new(&c, &[over]).y(1.0), 2.0, "a dot of its own, with no hole under it, is not the value");
    }

    /// |x - 1| is straight on both sides of its corner (second derivative 0); x^2 - 4 has 2.
    #[test]
    fn the_bend_of_a_curve_known_by_its_points() {
        let of = |f: &dyn Fn(f64) -> f64, shapes: serde_json::Value| {
            let points: Vec<_> = (0..=600).map(|i| -5.0 + i as f64 / 60.0).map(|x| serde_json::json!([x, (f(x) * 1e6).round() / 1e6])).collect();
            Sampled::new(&serde_json::json!({"kind": "curve", "samples": points, "shapes": shapes}), &[])
        };
        let v = of(&|x| (x - 1.0).abs(), serde_json::json!([{"kind": "corner", "at": [1.0, 0.0]}]));
        for x in [-5.0, 0.0, 0.9, 1.0, 1.1, 5.0] {
            assert_eq!(v.second(x), 0.0, "at {x}");
        }
        let p = of(&|x| x * x - 4.0, serde_json::json!([]));
        for x in [-5.0, -2.0, 0.0, 0.3, 5.0] {
            assert!((p.second(x) - 2.0).abs() < 0.02, "at {x}: {}", p.second(x));
        }
    }

    #[test]
    fn a_y_crossing_the_picture_reader_took_away_is_not_worked_out_again() {
        // a line through (-1, 1), (0, 2), (1, 3): the record names no y-crossing
        let mut c = serde_json::json!({"kind": "curve", "samples": [[-1, 1], [0, 2], [1, 3]], "turning_points": [], "crosses_x_axis_at": []});
        let words = |c: &Value| -> Vec<String> { Sampled::new(c, &[]).marks.iter().map(|m| m.words.clone().unwrap()).collect() };
        assert_eq!(words(&c), ["crosses the y-axis at 2"], "worked out from the points when the record does not say");
        c["y_axis_unsure"] = serde_json::json!(true);
        assert!(words(&c).is_empty(), "the two readers disagreed there: it is not a point of interest");
        assert_eq!(Sampled::new(&c, &[]).y(0.0), 2.0, "the curve itself is still there to step along");
    }
}
