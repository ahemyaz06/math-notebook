//! The ceiling test for function shapes: can the shape library express the curves real graphs draw?
//!
//! For the pictures whose answer came from a formula, the scene holds each named curve as exact
//! points (`truth_paths`). Here every such curve is cut into the pieces a reader would see (the
//! parts inside the drawn frame, split at jumps), and the library is asked to fit each piece to a
//! fraction of a pixel. No traced line is used: this measures only "is the shape in the library?".
//! If most real curves are not, reading points from fitted functions cannot help, however good
//! the tracing is.

use std::collections::HashMap;

use crate::func::{Bar, Fit, Shape, all_shapes, fit_shape};
use crate::scene::Scene;

/// One named curve, in pixels along the axes, cut into pieces inside the frame.
pub fn pieces(scene: &Scene, path: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let (Some(sc), Some(origin), Some(x_dir), Some(y_dir), Some(frame)) = (&scene.scale, scene.origin, scene.x_dir, scene.y_dir, scene.frame) else {
        return vec![];
    };
    let height = (frame[3] - frame[1]).abs().max(1.0);
    // graph units -> pixels along the axes -> is it inside the drawn frame?
    let px: Vec<([f64; 2], bool)> = path
        .iter()
        .map(|p| {
            let (c, m) = ((p[0] - sc.xb) / sc.xa, (p[1] - sc.yb) / sc.ya);
            let (x, y) = (origin[0] + c * x_dir[0] + m * y_dir[0], origin[1] + c * x_dir[1] + m * y_dir[1]);
            ([c, m], x >= frame[0] - 1.0 && x <= frame[2] + 1.0 && y >= frame[1] - 1.0 && y <= frame[3] + 1.0)
        })
        .collect();
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut now: Vec<[f64; 2]> = Vec::new();
    for i in 0..px.len() {
        let (p, inside) = px[i];
        // a jump: one step far taller than the steps on either side of it (a piecewise function)
        let jump = i > 0 && {
            let d = (p[1] - px[i - 1].0[1]).abs();
            let before = if i > 1 { (px[i - 1].0[1] - px[i - 2].0[1]).abs() } else { 0.0 };
            let after = if i + 1 < px.len() { (px[i + 1].0[1] - p[1]).abs() } else { 0.0 };
            d > 0.05 * height && d > 6.0 * before.max(after).max(1.0)
        };
        if (!inside || jump) && !now.is_empty() {
            out.push(std::mem::take(&mut now));
        }
        if inside {
            now.push(p);
        }
    }
    if !now.is_empty() {
        out.push(now);
    }
    // a path may be sampled right to left; the fit wants x rising, and a piece long enough to judge
    for piece in &mut out {
        if piece[0][0] > piece[piece.len() - 1][0] {
            piece.reverse();
        }
    }
    out.retain(|p| p.len() >= 12 && p[p.len() - 1][0] - p[0][0] >= 20.0);
    out
}

/// The simplest shape that passes, and otherwise the closest shape that did not.
pub fn simplest_or_closest(pts: &[[f64; 2]], shapes: &[Shape], bar: &Bar) -> (Option<Fit>, Option<Fit>) {
    let mut closest: Option<Fit> = None;
    for &shape in shapes {
        if let Some(fit) = fit_shape(shape, pts) {
            if fit.passes(bar) {
                return (Some(fit), None);
            }
            if closest.as_ref().is_none_or(|c| fit.rms < c.rms) {
                closest = Some(fit);
            }
        }
    }
    (None, closest)
}

/// Run the test over the scenes and print the result.
pub fn run(scenes: &[Scene], only: &Option<Vec<String>>, bar: Bar, show: usize) {
    let shapes = all_shapes();
    let mut by_shape: HashMap<String, usize> = HashMap::new();
    let mut by_freedom: [usize; 9] = [0; 9];
    let (mut n_pieces, mut n_fit, mut pics, mut pics_all_fit, mut pics_ok, mut pics_ok_all_fit) = (0, 0, 0, 0, 0, 0);
    let mut per_set: HashMap<String, [usize; 2]> = HashMap::new();
    let mut misses: Vec<(f64, String)> = Vec::new();
    for scene in scenes {
        if only.as_ref().is_some_and(|sets| !sets.contains(&scene.set)) {
            continue;
        }
        if scene.status != "estimated" || scene.truth_paths.is_empty() {
            continue;
        }
        let mut all_fit = true;
        let mut any = false;
        for (k, path) in scene.truth_paths.iter().enumerate() {
            for (j, piece) in pieces(scene, path).iter().enumerate() {
                any = true;
                n_pieces += 1;
                let entry = per_set.entry(scene.set.clone()).or_default();
                entry[1] += 1;
                match simplest_or_closest(piece, &shapes, &bar) {
                    (Some(fit), _) => {
                        n_fit += 1;
                        entry[0] += 1;
                        *by_shape.entry(format!("{:?}", fit.shape)).or_default() += 1;
                        by_freedom[fit.shape.freedom().min(8)] += 1;
                    }
                    (None, closest) => {
                        all_fit = false;
                        let (rms, name) = closest.map(|c| (c.rms, format!("{:?}", c.shape))).unwrap_or((f64::INFINITY, "nothing".into()));
                        let width = piece[piece.len() - 1][0] - piece[0][0];
                        misses.push((rms, format!("{}/{} curve {k} piece {j} ({width:.0} px wide): closest {name}, typical miss {rms:.2} px", scene.set, scene.image)));
                    }
                }
            }
        }
        if any {
            pics += 1;
            pics_all_fit += all_fit as usize;
            if scene.answer_ok == Some(true) {
                pics_ok += 1;
                pics_ok_all_fit += all_fit as usize;
            }
        }
    }
    let pct = |a: usize, b: usize| if b == 0 { 0.0 } else { 100.0 * a as f64 / b as f64 };
    println!("CEILING: can the shape library express the true curves? (bar: typical miss {} px, 95% under {} px, worst {} px)", bar.rms, bar.p95, bar.worst);
    println!("   pieces of true curves: {n_pieces}; a shape fits {n_fit} ({:.0}%)", pct(n_fit, n_pieces));
    println!("   pictures: {pics}; every piece fits in {pics_all_fit} ({:.0}%)", pct(pics_all_fit, pics));
    println!("   pictures with a complete answer: {pics_ok}; every piece fits in {pics_ok_all_fit} ({:.0}%)", pct(pics_ok_all_fit, pics_ok));
    let mut sets: Vec<_> = per_set.iter().collect();
    sets.sort();
    for (set, n) in sets {
        println!("      {set:14} {} of {} pieces ({:.0}%)", n[0], n[1], pct(n[0], n[1]));
    }
    println!("   by how many free numbers the fitting shape has:");
    for (f, n) in by_freedom.iter().enumerate() {
        if *n > 0 {
            println!("      {f} free numbers: {n} pieces");
        }
    }
    let mut rows: Vec<_> = by_shape.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1));
    println!("   by shape: {}", rows.iter().map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(", "));
    misses.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    println!("   pieces no shape fits: {}. Typical miss of the closest shape: under 1 px {}, 1 to 3 px {}, over 3 px {}",
        misses.len(),
        misses.iter().filter(|m| m.0 < 1.0).count(),
        misses.iter().filter(|m| m.0 >= 1.0 && m.0 < 3.0).count(),
        misses.iter().filter(|m| m.0 >= 3.0).count());
    // examples spread over the whole list, from near misses to far ones
    let step = (misses.len() / show.max(1)).max(1);
    for m in misses.iter().step_by(step).take(show) {
        println!("      {}", m.1);
    }
}
