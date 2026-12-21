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
    pub(crate) runs: Vec<Vec<(f64, f64)>>,
    pub marks: Vec<Landmark>,
    /// Where (x) an end of its curves is drawn with an arrow: the curve continues past what is
    /// drawn (the record's "continues": "start", "end" or both).
    pub arrows: Vec<f64>,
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
        let mut s = Sampled { runs, marks: vec![], arrows: arrow_ends(curve) };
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
        for c in curves {
            let one = Sampled::new(c, &[]);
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
        Sampled { runs, marks, arrows }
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
        let (part, noise) = if all().count() >= 500 { (0.02, 1e-4) } else { (0.06, 5e-3) };
        let h = part * (hi - lo);
        if h <= 0.0 {
            return f64::NAN;
        }
        let corner = |a: f64, b: f64| self.marks.iter().any(|m| m.kind == Kind::Corner && a + 1e-9 < m.x && m.x < b - 1e-9);
        for c in [x, x + h, x - h] {
            let v = self.y(c - h) - 2.0 * self.y(c) + self.y(c + h);
            if v.is_finite() && !corner(c - h, c + h) {
                return if v.abs() < noise * (high - low) { 0.0 } else { v / (h * h) };
            }
        }
        f64::NAN
    }

    /// The height at x: on the line between the two points around it (NaN off the curve).
    pub fn y(&self, x: f64) -> f64 {
        for r in &self.runs {
            let (a, b) = (r[0].0, r[r.len() - 1].0);
            if x < a - 1e-9 || x > b + 1e-9 {
                continue;
            }
            if r.len() == 1 {
                return r[0].1;
            }
            let i = r.partition_point(|p| p.0 < x).clamp(1, r.len() - 1);
            let (p, q) = (r[i - 1], r[i]);
            if (q.0 - p.0).abs() < 1e-12 {
                return q.1;
            }
            let t = ((x - p.0) / (q.0 - p.0)).clamp(0.0, 1.0);
            return p.1 + t * (q.1 - p.1);
        }
        f64::NAN
    }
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
