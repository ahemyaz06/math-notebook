//! The first reading's points from graph-scene's reader.
//!
//! rules.rs finds the axes, the scale, the curves (their colour, ends, dashes and samples) and the
//! dots. graph-scene reads the same picture's points with the rules that have earned their place
//! on the bench since then:
//!   - `Options::kept()`: a curve's end counts as a zero only when it is about to reach the axis
//!     (an asymptote's tail is no zero), and a turn's height is taken from the unsmoothed points;
//!   - marker plots: six or more evenly stepped solid dots along a curve are its sample markers;
//!   - function first: each traced line gets the simplest of 22 function shapes that lies on it,
//!     and its zeros and turns are read from that function.
//! Here the curves stay rules.rs's and only their zeros, turning points and y-crossings are
//! replaced by graph-scene's. graph-scene's points are per traced line; each point is given to the
//! rules.rs curve it lies on (of the curves near it, the one its whole line follows best). A point
//! no curve is near is dropped: a point is never made up for a curve that is not there.
//!
//! How fast: tracing and markers take a few milliseconds; fitting functions 20 to 40 ms a picture
//! on one core (it tries a few hundred settings for each line). Off when MATH_NOTEBOOK_NEW_POINTS
//! is 0 (the old points of rules.rs stay).

use super::numbers::Label;
use super::pixels::{Mark, Seg};
use crate::pilresize::Img;
use graph_scene::read::{self as scene_read, Reading};
use graph_scene::scene::Scene;
use graph_scene::trace::{self, Pixels, TraceOptions};
use graph_scene::{build::build, funcread, markers, scale::ScaleOptions};
use serde_json::{Map, Value, json};

/// The scene of a picture: axes, scale and frame found from the networks' output by graph-scene's
/// own rules. None when it finds no scale (then neither this nor the second opinion has a reading).
pub fn scene_of(img: &Img, seg: &Seg, marks: &[Mark], labels: &[Label]) -> Result<Option<(Scene, Pixels)>, String> {
    let mut scene: Scene = serde_json::from_value(json!({
        "set": "app", "image": "", "expect": "read", "status": "unknown",
        "raw": {
            "marks": marks.iter().map(|m| json!({"kind": m.kind, "x": m.x, "y": m.y, "sure": m.score})).collect::<Vec<_>>(),
            "labels": labels.iter().map(|l| json!({"box": l.bx, "value": l.value})).collect::<Vec<_>>(),
        }
    }))
    .map_err(|e| e.to_string())?;
    let mut px = Pixels { w: seg.w, h: seg.h, seg: seg.cls.clone(), rgb: img.data.clone() };
    build(&mut scene, &mut px, &ScaleOptions::default());
    Ok((scene.status == "estimated").then_some((scene, px)))
}

/// graph-scene's points, line by line: trace, marker plots, function first, then read. None when
/// it traced more than 20 lines (a chart or a field of marks, not a graph).
pub fn reading(scene: &mut Scene, px: &Pixels) -> Option<Reading> {
    scene.tracks = trace::trace(scene, px, &TraceOptions::default())?;
    markers::chains(scene, &markers::MarkerOptions::default());
    if scene.tracks.len() > 20 {
        return None;
    }
    funcread::shape_tracks(scene, &funcread::FnOptions { merge_gap: 40.0, others: 2.0, ..Default::default() });
    scene_read::read_lines(scene, scene_read::Options::kept())
}

/// How far a point is from a line through `pts`, in pixels (x and y in graph units, `sx` and `sy`
/// graph units per pixel).
fn dist_to(p: [f64; 2], pts: &[[f64; 2]], sx: f64, sy: f64) -> f64 {
    let q = |a: [f64; 2]| [a[0] / sx, a[1] / sy];
    let p = q(p);
    let mut best = f64::INFINITY;
    for (i, a) in pts.iter().enumerate() {
        let a = q(*a);
        let b = pts.get(i + 1).map(|b| q(*b)).unwrap_or(a);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min((p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy));
    }
    best
}

fn samples(c: &Value) -> Vec<[f64; 2]> {
    c["samples"].as_array().map(|s| s.iter().filter_map(|p| Some([p[0].as_f64()?, p[1].as_f64()?])).collect()).unwrap_or_default()
}

/// What putting the points in did: points given to a curve, points dropped (no curve near).
#[derive(Debug, Default, PartialEq)]
pub struct Put {
    pub said: usize,
    pub dropped: usize,
}

/// Replace the zeros, turning points and y-crossings of the reading `res` (rules.rs's) by
/// graph-scene's. `lines` holds, for every line read, its points and the line itself in graph
/// units. `near_px`: how far (pixels) a point may be from a curve and still be that curve's.
pub fn put(res: &mut Map<String, Value>, lines: &[(scene_read::LinePoints, Vec<[f64; 2]>)], near_px: f64) -> Put {
    let sc = |k: &str| res.get("scale").and_then(|s| s.get(k)).and_then(Value::as_f64).filter(|v| *v > 0.0).unwrap_or(1.0);
    let (sx, sy) = (sc("x_per_pixel"), sc("y_per_pixel"));
    let x_step = res.get("steps").and_then(|s| s.get("x")).and_then(Value::as_f64).unwrap_or(0.0);
    let Some(curves) = res.get_mut("curves").and_then(Value::as_array_mut) else { return Put::default() };
    let shapes: Vec<Vec<[f64; 2]>> = curves.iter().map(samples).collect();
    // how well a whole line follows each curve: the middle distance of 40 of its points
    let follows = |line: &[[f64; 2]], c: usize| -> f64 {
        if line.is_empty() || shapes[c].is_empty() {
            return f64::INFINITY;
        }
        let stride = (line.len() / 40).max(1);
        let mut d: Vec<f64> = line.iter().step_by(stride).map(|p| dist_to(*p, &shapes[c], sx, sy)).collect();
        d.sort_by(|a, b| a.partial_cmp(b).unwrap());
        d[d.len() / 2]
    };
    let mut zeros: Vec<Vec<f64>> = vec![vec![]; curves.len()];
    let mut turns: Vec<Vec<(&str, [f64; 2])>> = vec![vec![]; curves.len()];
    let mut ycross: Vec<Option<f64>> = vec![None; curves.len()];
    let mut out = Put::default();
    for (lp, line) in lines.iter().filter(|(l, _)| !l.guide) {
        let fit: Vec<f64> = (0..curves.len()).map(|c| follows(line, c)).collect();
        // the curve this point is on: of the curves within near_px, the one the line follows best;
        // a point carried on past the end of its line (a y-crossing worked out from where a steep
        // curve starts) is near no curve, and goes to the curve its own line lies along
        let best = (0..curves.len()).filter(|&c| fit[c] <= near_px).min_by(|&a, &b| fit[a].partial_cmp(&fit[b]).unwrap());
        let owner = |p: [f64; 2]| -> Option<usize> {
            (0..curves.len())
                .filter(|&c| !shapes[c].is_empty() && dist_to(p, &shapes[c], sx, sy) <= near_px)
                .min_by(|&a, &b| fit[a].partial_cmp(&fit[b]).unwrap())
                .or(best)
        };
        for &z in &lp.zeros {
            match owner([z, 0.0]) {
                Some(c) => {
                    if !zeros[c].iter().any(|q| (q - z).abs() <= 0.1 * x_step) {
                        zeros[c].push(z);
                    }
                    out.said += 1;
                }
                None => out.dropped += 1,
            }
        }
        for &(kind, at) in &lp.turns {
            match owner(at) {
                Some(c) => {
                    turns[c].push((kind, at));
                    out.said += 1;
                }
                None => out.dropped += 1,
            }
        }
        if let Some(y) = lp.y_crossing {
            match owner([0.0, y]) {
                Some(c) => {
                    ycross[c].get_or_insert(y);
                    out.said += 1;
                }
                None => out.dropped += 1,
            }
        }
    }
    for (i, c) in curves.iter_mut().enumerate() {
        let Some(c) = c.as_object_mut() else { continue };
        zeros[i].sort_by(|a, b| a.partial_cmp(b).unwrap());
        turns[i].sort_by(|a, b| a.1[0].partial_cmp(&b.1[0]).unwrap());
        c.insert("crosses_x_axis_at".into(), json!(zeros[i]));
        c.insert("turning_points".into(), json!(turns[i].iter().map(|(k, a)| json!({"kind": k, "at": a})).collect::<Vec<_>>()));
        match ycross[i] {
            Some(y) => {
                c.insert("crosses_y_axis_at".into(), json!(y));
            }
            None => {
                if c.remove("crosses_y_axis_at").is_some() {
                    // graph mode must not work out again a y-crossing this reading did not say
                    c.insert("y_axis_unsure".into(), json!(true));
                }
            }
        }
    }
    out
}

/// The first reading's points from graph-scene, put into rules.rs's reading `res`. Nothing changes
/// when `res` has no scale, when graph-scene has no reading, or when it is switched off.
pub fn apply(base: Option<&(Scene, Pixels)>, res: &mut Map<String, Value>) {
    if res.get("status").and_then(Value::as_str) != Some("estimated") || std::env::var("MATH_NOTEBOOK_NEW_POINTS").is_ok_and(|v| v == "0") {
        return;
    }
    let Some((scene, px)) = base else { return };
    let started = std::time::Instant::now();
    let mut scene = scene.clone();
    let Some(reading) = reading(&mut scene, px) else {
        res.insert("new_points".into(), json!({"no_reading": true, "ms": started.elapsed().as_millis() as u64}));
        return;
    };
    let Some(sc) = scene.scale.as_ref() else { return };
    let lines: Vec<(scene_read::LinePoints, Vec<[f64; 2]>)> = reading
        .lines
        .into_iter()
        .map(|l| {
            let g = scene.tracks[l.track].pts.iter().map(|p| [sc.xa * p[0] + sc.xb, sc.ya * p[1] + sc.yb]).collect();
            (l, g)
        })
        .collect();
    // a point may lie a little off its curve's samples: a zero worked out past a curve's end, a
    // y-crossing carried on to the axis, a turn read from the fitted function. Three touch
    // distances (as the readers measure "touching": 1.5% of the picture's longer side, at least 4).
    let touch = (0.015 * px.w.max(px.h) as f64).max(4.0);
    let put = put(res, &lines, 3.0 * touch);
    res.insert("new_points".into(), json!({"said": put.said, "dropped": put.dropped, "ms": started.elapsed().as_millis() as u64}));
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph_scene::read::LinePoints;

    fn two_curves() -> Map<String, Value> {
        json!({
            "status": "estimated",
            "steps": {"x": 1.0, "y": 1.0},
            "scale": {"x_per_pixel": 0.1, "y_per_pixel": 0.1},
            "curves": [
                {"samples": [[-3.0, -3.0], [3.0, 3.0]], "crosses_x_axis_at": [0.5], "turning_points": [], "crosses_y_axis_at": 0.5},
                {"samples": [[-3.0, 2.0], [3.0, 2.0]], "crosses_x_axis_at": [], "turning_points": [{"kind": "peak", "at": [1.0, 2.0]}]}
            ]
        })
        .as_object()
        .unwrap()
        .clone()
    }

    #[test]
    fn each_point_goes_to_the_curve_it_lies_on() {
        let mut res = two_curves();
        // line 1 follows y = x: a zero at 0 and a y-crossing at 0; line 2 follows y = 2 and has no
        // points; a third line says a zero at 2.9, about 20 pixels from both curves: dropped
        let diag = (LinePoints { track: 0, zeros: vec![0.0], turns: vec![], y_crossing: Some(0.0), guide: false }, vec![[-3.0, -3.0], [0.0, 0.0], [3.0, 3.0]]);
        let flat = (LinePoints { track: 1, ..Default::default() }, vec![[-3.0, 2.0], [3.0, 2.0]]);
        let stray = (LinePoints { track: 2, zeros: vec![2.9], ..Default::default() }, vec![[2.9, 0.0], [2.9, -1.0]]);
        let put = put(&mut res, &[diag, flat, stray], 12.0);
        assert_eq!(put, Put { said: 2, dropped: 1 });
        let c = &res["curves"];
        assert_eq!(c[0]["crosses_x_axis_at"], json!([0.0]));
        assert_eq!(c[0]["crosses_y_axis_at"], json!(0.0));
        assert_eq!(c[1]["turning_points"], json!([]), "the old peak is gone: the new reading did not say it");
        assert!(c[1].get("crosses_y_axis_at").is_none());
        assert!(c[1].get("y_axis_unsure").is_none(), "a curve that had no y-crossing is not marked");
        assert_eq!(c[1]["samples"].as_array().unwrap().len(), 2, "the curves themselves are untouched");
    }

    #[test]
    fn where_two_curves_meet_the_line_that_follows_one_gives_it_the_point() {
        // two curves crossing the x-axis at the same place: y = x and y = -x
        let mut res = json!({
            "status": "estimated", "steps": {"x": 1.0, "y": 1.0}, "scale": {"x_per_pixel": 0.1, "y_per_pixel": 0.1},
            "curves": [
                {"samples": [[-3.0, -3.0], [3.0, 3.0]], "crosses_y_axis_at": 0.0},
                {"samples": [[-3.0, 3.0], [3.0, -3.0]], "crosses_y_axis_at": 0.0}
            ]
        })
        .as_object()
        .unwrap()
        .clone();
        let down = (LinePoints { track: 0, zeros: vec![0.0], turns: vec![("valley", [0.0, 0.0])], ..Default::default() }, vec![[-3.0, 3.0], [3.0, -3.0]]);
        let put = put(&mut res, &[down], 12.0);
        assert_eq!(put, Put { said: 2, dropped: 0 });
        assert_eq!(res["curves"][1]["crosses_x_axis_at"], json!([0.0]));
        assert_eq!(res["curves"][1]["turning_points"][0]["kind"], "valley");
        assert_eq!(res["curves"][0]["crosses_x_axis_at"], json!([]));
        assert_eq!(res["curves"][0]["y_axis_unsure"], true, "its y-crossing was taken away, so graph mode is told");
    }

    #[test]
    fn guide_lines_say_nothing() {
        let mut res = two_curves();
        let guide = (LinePoints { track: 0, zeros: vec![0.0], guide: true, ..Default::default() }, vec![[-3.0, -3.0], [3.0, 3.0]]);
        assert_eq!(put(&mut res, &[guide], 12.0), Put { said: 0, dropped: 0 });
        assert_eq!(res["curves"][0]["crosses_x_axis_at"], json!([]));
    }
}
