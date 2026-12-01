//! From the networks' output to a scene: find the axes, fit the scale, measure the frame.
//!
//! This is the glue between axes.rs and scale.rs and the rest of the reader. After `build`, a
//! scene holds everything trace.rs and read.rs need, and nothing in it came from Python.
//!
//! The three outcomes (written into `scene.status`):
//! - "no_axes":   no axis lines were found, so there is nothing to measure against;
//! - "no_scale":  axes, but the numbers do not agree on a scale: saying "could not read" is safe,
//!                a guessed scale is not;
//! - "estimated": axes and a scale: the curves can be read.

use crate::axes::{axes_cross, axis_band, char_height, coloured_axes, find_axes, frame};
use crate::scale::{ScaleOptions, assign_labels, axis_step, fit_scale, span};
use crate::scene::{Mark, Scale, Scene, Span, Steps};
use crate::trace::{Pixels, TEXT, round_even};

pub fn build(scene: &mut Scene, px: &mut Pixels, opt: &ScaleOptions) {
    let Some(raw) = scene.raw.clone() else { return };
    scene.built = true;
    scene.tracks.clear();
    scene.marks.clear();
    scene.scale = None;
    let mut ax = find_axes(px);
    if ax.is_none() {
        // axes drawn in colour were marked as curves: try those
        if let Some(seg) = coloured_axes(px) {
            px.seg = seg;
            ax = find_axes(px);
        }
    }
    let Some(ax) = ax else {
        scene.status = "no_axes".into();
        return;
    };
    let cross = axes_cross(&ax, px);
    let ticks: Vec<[f64; 2]> = raw.marks.iter().filter(|m| m.kind == "tick").map(|m| [m.x, m.y]).collect();
    let Some((x, y)) = fit_scale(&ax, &raw.labels, &ticks, cross, opt) else {
        scene.status = "no_scale".into();
        return;
    };
    // each axis's step: from the tick marks when they gave the scale, else the smallest gap
    // between that axis's printed numbers
    let rows = assign_labels(&ax, &raw.labels, cross);
    let values = |row: &Vec<(usize, [f64; 2])>| -> Vec<f64> { row.iter().map(|(i, _)| raw.labels[*i].value).collect() };
    let (x_values, y_values) = (values(&rows.x), values(&rows.y));
    let steps = Steps { x: x.step.unwrap_or_else(|| axis_step(&x_values)), y: y.step.unwrap_or_else(|| axis_step(&y_values)) };
    // the drawn frame in graph units: its four corners through the scale
    let f = frame(px);
    let corners: Vec<[f64; 2]> = [[f[0], f[1]], [f[0], f[3]], [f[2], f[1]], [f[2], f[3]]]
        .iter()
        .map(|p| {
            let st = ax.oblique(*p);
            [x.a * st[0] + x.b, y.a * st[1] + y.b]
        })
        .collect();
    let least = |k: usize| corners.iter().map(|c| c[k]).fold(f64::MAX, f64::min);
    let most = |k: usize| corners.iter().map(|c| c[k]).fold(f64::MIN, f64::max);
    scene.axis_span = Some(Span { x: span(least(0), most(0), &x_values, steps.x), y: span(least(1), most(1), &y_values, steps.y) });
    scene.size = Some([px.w as f64, px.h as f64]);
    scene.origin = Some(ax.origin());
    scene.x_dir = Some(ax.x_dir);
    scene.y_dir = Some(ax.y_dir);
    scene.scale = Some(Scale { xa: x.a, xb: x.b, ya: y.a, yb: y.b });
    scene.steps = Some(steps);
    scene.frame = Some(f);
    scene.axis_band = Some(axis_band(&ax, px));
    scene.char_h = Some(char_height(&raw.labels, px));
    scene.cross = Some(cross);
    scene.marks = raw
        .marks
        .iter()
        .map(|m| {
            let (xi, yi) = (round_even(m.x), round_even(m.y));
            let inside = xi >= 0.0 && yi >= 0.0 && (xi as usize) < px.w && (yi as usize) < px.h;
            Mark {
                kind: m.kind.clone(),
                x: m.x,
                y: m.y,
                sure: m.sure,
                st: ax.oblique([m.x, m.y]),
                on_text: inside && px.seg[yi as usize * px.w + xi as usize] == TEXT,
                marker: false,
            }
        })
        .collect();
    scene.status = "estimated".into();
}
