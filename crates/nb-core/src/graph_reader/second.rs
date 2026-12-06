//! A second opinion on the points of a picture graph.
//!
//! The rules (rules.rs) trace curves column by column and read zeros, turning points and
//! y-crossings from them. A second reader, the per-curve network, is asked "which curve is this
//! point on?" for every blob of curve ink, and the same kinds of points are read from its curves.
//! The two readers are about equally good and make different mistakes. So a point is said only
//! when BOTH readers say it, within a quarter of an axis step. The second reader can take points
//! away; it never adds one, and it changes nothing else of the reading (the curves themselves,
//! their ends, the dots).
//!
//! It takes away more false points than true ones.
//!
//! It is on when the models folder holds curves_prepare.onnx and curves_ask.onnx, and off when
//! MATH_NOTEBOOK_SECOND_OPINION is 0. If the second reader cannot read the picture, or fails,
//! the first reading stands as it is.
//!
//! How fast: about half a second to prepare a picture (1.3 s for the largest) and 50 to 90 ms a
//! question, a handful of questions a picture; reading the answers takes milliseconds. On 15 real
//! pictures (unoptimised build, on battery) it took 1.3 s in the middle picture. It has 3 seconds
//! (SECOND_OPINION_LIMIT); a picture that needs longer keeps its first reading unchanged.

use super::engine::{self, Curves, Models, Prepared};
use super::{letterbox, to_input};
use crate::pilresize::{Filter, Img};
use graph_scene::scene::{Points, Scene};
use graph_scene::seed::{self, Answer, Asker, Placed, SeedOptions};
use graph_scene::{funcread, markers, read as scene_read, trace::Pixels};
use serde_json::{Map, Value, json};

/// How long the second opinion may take. A picture has 5 seconds in all once its PDF is read
/// (pipeline::PICTURE_TIME_LIMIT), and the first reading is already made when the second opinion
/// starts: a second opinion that would use up the rest must not cost the picture its reading.
/// When this time is spent the second opinion is given up and the first reading stands.
/// MATH_NOTEBOOK_SECOND_OPINION_MS sets another limit (tests).
pub const SECOND_OPINION_LIMIT: std::time::Duration = std::time::Duration::from_millis(3000);
pub const OUT_OF_TIME: &str = "the second opinion took too long";

fn limit() -> std::time::Duration {
    std::env::var("MATH_NOTEBOOK_SECOND_OPINION_MS").ok().and_then(|v| v.parse().ok()).map(std::time::Duration::from_millis).unwrap_or(SECOND_OPINION_LIMIT)
}

struct Network<'a> {
    curves: &'a Curves,
    prepared: &'a Prepared,
    asked: usize,
    end: std::time::Instant,
}

impl Asker for Network<'_> {
    fn ask(&mut self, x: f64, y: f64) -> Result<Answer, String> {
        if std::time::Instant::now() >= self.end {
            return Err(OUT_OF_TIME.into());
        }
        self.asked += 1;
        let (hh, wh, maps, cls) = self.curves.ask(self.prepared, x as f32, y as f32)?;
        Ok(Answer { hh, wh, maps, cls })
    }
}

/// The page's own colour: of each colour channel of the network's picture, the middle value (the
/// lower of the two middle ones, as torch.median gives it).
fn page_colour(x: &[f32], n: usize) -> [f32; 3] {
    let mut page = [0f32; 3];
    for c in 0..3 {
        let mut v = x[c * n..(c + 1) * n].to_vec();
        let mid = (n - 1) / 2;
        v.select_nth_unstable_by(mid, |a, b| a.partial_cmp(b).unwrap());
        page[c] = v[mid];
    }
    page
}

/// The second reader's points for this picture and how many questions it took, or None when it
/// has no reading (it found no axes or no scale, or more than 20 lines).
pub fn second_reading(curves: &Curves, img: &Img, size: usize, base: Option<&(Scene, Pixels)>) -> Result<Option<(Points, usize)>, String> {
    // 1. the scene: axes, scale and frame from the networks' output, by the same rules in graph-scene
    //    (first::scene_of, built once for both readings)
    let Some((scene, px)) = base else { return Ok(None) };
    let mut scene = scene.clone();
    // 2. the network: once for the picture, then one question for each blob of curve ink
    let (square, s, dx, dy) = letterbox(img, size, Filter::Bilinear);
    let x = to_input(&square);
    let page = page_colour(&x, size * size);
    let end = std::time::Instant::now() + limit();
    let prepared = curves.prepare(size, x, page)?;
    let placed = Placed { size: size as f64, s, dx: dx as f64, dy: dy as f64 };
    let mut net = Network { curves, prepared: &prepared, asked: 0, end };
    let answers = seed::read_picture(&mut net, &px.seg, px.w, px.h, &placed, &SeedOptions::default())?;
    // 3. its curves, read by the same rules as the first reading: marker plots, function first
    scene.tracks = seed::to_tracks(&scene, &px.seg, px.w, px.h, &answers, &placed);
    markers::chains(&mut scene, &markers::MarkerOptions::default());
    funcread::shape_tracks(&mut scene, &funcread::FnOptions { merge_gap: 40.0, others: 2.0, ..Default::default() });
    engine::check_stop()?;
    Ok(scene_read::read(&scene, scene_read::Options::kept()).map(|p| (p, net.asked)))
}

/// Keep, in the reading `res`, only the zeros, turning points and y-crossings the second reader
/// says too (within a quarter of an axis step). Returns (kept, taken away).
pub fn keep_agreed(res: &mut Map<String, Value>, other: &Points) -> (usize, usize) {
    let step = |k: &str| res.get("steps").and_then(|s| s.get(k)).and_then(Value::as_f64).unwrap_or(0.0);
    let (tx, ty) = (0.25 * step("x"), 0.25 * step("y"));
    let near = |x: f64, y: f64, q: &[f64; 2]| (x - q[0]).abs() <= tx && (y - q[1]).abs() <= ty;
    let (mut kept, mut gone) = (0usize, 0usize);
    let Some(curves) = res.get_mut("curves").and_then(Value::as_array_mut) else { return (0, 0) };
    for c in curves.iter_mut() {
        let Some(c) = c.as_object_mut() else { continue };
        if let Some(zs) = c.get_mut("crosses_x_axis_at").and_then(Value::as_array_mut) {
            let before = zs.len();
            zs.retain(|z| z.as_f64().is_some_and(|z| other.zeros.iter().any(|q| near(z, 0.0, q))));
            kept += zs.len();
            gone += before - zs.len();
        }
        if let Some(ts) = c.get_mut("turning_points").and_then(Value::as_array_mut) {
            let before = ts.len();
            ts.retain(|t| match (t["at"][0].as_f64(), t["at"][1].as_f64()) {
                (Some(x), Some(y)) => other.turning_points.iter().any(|q| near(x, y, q)),
                _ => true,
            });
            kept += ts.len();
            gone += before - ts.len();
        }
        if let Some(y) = c.get("crosses_y_axis_at").and_then(Value::as_f64) {
            if other.y_crossings.iter().any(|q| near(0.0, y, q)) {
                kept += 1;
            } else {
                c.remove("crosses_y_axis_at");
                // Graph mode works a y-axis crossing out from the curve's own points when the
                // record names none (nb-native's sampled.rs). This mark tells it not to: a point
                // taken away must not come back as a point of interest.
                c.insert("y_axis_unsure".into(), json!(true));
                gone += 1;
            }
        }
    }
    (kept, gone)
}

/// The second opinion applied to a finished reading. Nothing happens when the reading is not a
/// graph with a scale, when the per-curve network's files are missing, or when it is switched
/// off. A second reader that fails leaves the first reading as it is; only "the picture's time
/// ran out" is passed on.
pub fn apply(models: &Models, img: &Img, size: usize, base: Option<&(Scene, Pixels)>, res: &mut Map<String, Value>) -> Result<(), String> {
    let Some(curves) = models.curves.as_ref() else { return Ok(()) };
    if res.get("status").and_then(Value::as_str) != Some("estimated") || std::env::var("MATH_NOTEBOOK_SECOND_OPINION").is_ok_and(|v| v == "0") {
        return Ok(());
    }
    let started = std::time::Instant::now();
    match second_reading(curves, img, size, base) {
        Ok(Some((points, asked))) => {
            let (kept, gone) = keep_agreed(res, &points);
            res.insert("second_opinion".into(), json!({"asked": asked, "kept": kept, "taken_away": gone, "ms": started.elapsed().as_millis() as u64}));
        }
        Ok(None) => {
            res.insert("second_opinion".into(), json!({"asked": 0, "no_reading": true, "ms": started.elapsed().as_millis() as u64}));
        }
        Err(e) if e == engine::STOPPED => return Err(e),
        Err(e) => {
            res.insert("second_opinion".into(), json!({"failed": e, "ms": started.elapsed().as_millis() as u64}));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading() -> Map<String, Value> {
        json!({
            "status": "estimated",
            "steps": {"x": 1.0, "y": 2.0},
            "curves": [{
                "crosses_x_axis_at": [-2.0, 0.4, 3.0],
                "turning_points": [{"kind": "peak", "at": [1.0, 4.0]}, {"kind": "valley", "at": [2.5, -1.0]}],
                "crosses_y_axis_at": 3.0,
                "samples": [[-2.0, 0.0], [3.0, 0.0]]
            }]
        })
        .as_object()
        .unwrap()
        .clone()
    }

    #[test]
    fn only_points_both_readers_say_are_kept() {
        let mut res = reading();
        // the second reader: the zeros at -2.1 and 3.2 (within a quarter step), no zero near 0.4,
        // the peak, no valley, and a y-crossing a little off (within a quarter of the y step)
        let other = Points {
            zeros: vec![[-2.1, 0.0], [3.2, 0.0]],
            turning_points: vec![[1.1, 4.3]],
            y_crossings: vec![[0.0, 3.4]],
            dots: vec![],
        };
        let (kept, gone) = keep_agreed(&mut res, &other);
        assert_eq!((kept, gone), (4, 2));
        let c = &res["curves"][0];
        assert_eq!(c["crosses_x_axis_at"], json!([-2.0, 3.0]));
        assert_eq!(c["turning_points"].as_array().unwrap().len(), 1);
        assert_eq!(c["turning_points"][0]["kind"], "peak");
        assert_eq!(c["crosses_y_axis_at"], 3.0);
        assert!(c.get("y_axis_unsure").is_none(), "a y-crossing both readers say is not marked unsure");
        assert_eq!(c["samples"].as_array().unwrap().len(), 2, "the curve itself is untouched");
    }

    #[test]
    fn a_second_reader_that_sees_nothing_takes_every_point_away_but_adds_none() {
        let mut res = reading();
        let (kept, gone) = keep_agreed(&mut res, &Points::default());
        assert_eq!((kept, gone), (0, 6));
        assert!(res["curves"][0].get("crosses_y_axis_at").is_none());
        assert_eq!(res["curves"][0]["y_axis_unsure"], true, "graph mode is told not to work the y-crossing out itself");
    }

    #[test]
    fn the_page_colour_is_the_middle_value_of_each_channel() {
        // four pixels: channel 0 = 1 3 2 4 (lower middle 2), channel 1 all 5, channel 2 = 9 7 8 6 (lower middle 7)
        let x = [1.0, 3.0, 2.0, 4.0, 5.0, 5.0, 5.0, 5.0, 9.0, 7.0, 8.0, 6.0];
        assert_eq!(page_colour(&x, 4), [2.0, 5.0, 7.0]);
    }
}
