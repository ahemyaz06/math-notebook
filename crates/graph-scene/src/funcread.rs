//! Function first: give each traced line the function it is the graph of, then let the reader
//! work on the function instead of on jagged pixels.
//!
//! Three steps, each one a switch so the bench can measure them one at a time:
//! 1. FIT. Every traced line long enough to judge gets the simplest shape that lies on it within
//!    the bar (func.rs). Points beside a dot or an arrowhead are left out of the fit: the mark
//!    bulges the line there.
//! 2. MERGE. Two pieces whose ends face each other across a small gap, and which ONE function
//!    fits together, are one curve. The piece in the gap (often a turning point or an axis
//!    crossing, hidden under a label or the axis line) is then read from the function.
//! 3. CLEAN. A fitted line's heights are replaced by the function's own, one point per column.
//!
//! A line no shape fits is left exactly as it was traced.
//!
//! How fast: fitting is the cost (see func.rs: well under a millisecond for a line a simple shape
//! fits, some tens of milliseconds for a line nothing fits, because then every shape is tried).
//! Merging tries only pairs whose ends already point at each other, so a handful per picture.

use std::collections::HashMap;

use crate::func::{Bar, Fit, Shape, all_shapes, simplest};
use crate::scene::{Scene, Track};

#[derive(Debug, Clone, Copy)]
pub struct FnOptions {
    /// How close a shape must lie to the line, in pixels.
    pub bar: Bar,
    /// Shapes with more free numbers than this are not tried.
    pub max_freedom: usize,
    /// A line needs this many points, and to be this many pixels wide, to be judged at all.
    pub min_points: usize,
    pub min_width: f64,
    /// Join two pieces one function fits when the gap between them is at most this many pixels.
    /// 0 = never join.
    pub merge_gap: f64,
    /// Replace a fitted line's heights by the function's.
    pub clean: bool,
    /// A line no shape fits: its points within this many pixels of ANOTHER line's function are
    /// taken as that other curve's ink (tracing hopped). 0 = off.
    pub others: f64,
    /// A line no shape fits: try again without this many points at each end. 0 = off.
    pub trim: usize,
}

impl Default for FnOptions {
    fn default() -> Self {
        FnOptions { bar: Bar { rms: 0.8, p95: 1.6, worst: 3.0 }, max_freedom: 7, min_points: 20, min_width: 20.0, merge_gap: 0.0, clean: true, others: 0.0, trim: 0 }
    }
}

/// What happened, for the bench's report.
#[derive(Debug, Clone, Default)]
pub struct FnStats {
    pub lines: usize,
    pub judged: usize,
    pub fitted: usize,
    pub merged: usize,
    pub absorbed: usize,
    pub repaired: usize,
    pub trimmed: usize,
    pub by_shape: HashMap<String, usize>,
}

impl FnStats {
    pub fn add(&mut self, o: &FnStats) {
        self.lines += o.lines;
        self.judged += o.judged;
        self.fitted += o.fitted;
        self.merged += o.merged;
        self.absorbed += o.absorbed;
        self.repaired += o.repaired;
        self.trimmed += o.trimmed;
        for (k, v) in &o.by_shape {
            *self.by_shape.entry(k.clone()).or_default() += v;
        }
    }
}

/// A line's points, left to right, without the ones beside a dot or an arrowhead (unless that
/// would leave too little of the line).
fn usable(pts: &[[f64; 2]], bumps: &[[f64; 2]], bump_r: f64) -> Vec<[f64; 2]> {
    let mut all: Vec<[f64; 2]> = pts.to_vec();
    all.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
    let kept: Vec<[f64; 2]> =
        all.iter().filter(|p| !bumps.iter().any(|b| (p[0] - b[0]).abs() <= bump_r && (p[1] - b[1]).abs() <= bump_r)).copied().collect();
    if kept.len() * 10 >= all.len() * 6 { kept } else { all }
}

fn width(pts: &[[f64; 2]]) -> f64 {
    if pts.is_empty() { 0.0 } else { pts[pts.len() - 1][0] - pts[0][0] }
}

/// The typical miss of a fit on some of its points (across the curve, as in func.rs).
fn rms_on(fit: &Fit, pts: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0;
    for p in pts {
        let (v, s) = (fit.at(p[0]), fit.slope(p[0]));
        if !v.is_finite() {
            return f64::INFINITY;
        }
        let s = if s.is_finite() { s } else { 0.0 };
        sum += (p[1] - v).powi(2) / (1.0 + s * s);
    }
    (sum / pts.len().max(1) as f64).sqrt()
}

/// Where a line would be at column x if it simply went on: from its function when it has one,
/// else straight on from its last (or first) few points.
fn carried_on(track: &Track, pts: &[[f64; 2]], x: f64, from_right_end: bool) -> f64 {
    if let Some(fit) = &track.fit {
        let v = fit.at(x);
        if v.is_finite() {
            return v;
        }
    }
    let n = pts.len();
    let seg = if from_right_end { &pts[n.saturating_sub(8)..] } else { &pts[..n.min(8)] };
    let (a, b) = (seg[0], seg[seg.len() - 1]);
    let slope = if b[0] != a[0] { (b[1] - a[1]) / (b[0] - a[0]) } else { 0.0 };
    let end = if from_right_end { b } else { a };
    end[1] + slope * (x - end[0])
}

/// Fit, merge and clean the lines of one scene (see the top of this file).
pub fn shape_tracks(scene: &mut Scene, o: &FnOptions) -> FnStats {
    let mut stats = FnStats::default();
    if scene.status != "estimated" {
        return stats;
    }
    let big = scene.size.map(|s| s[0].max(s[1])).unwrap_or(600.0);
    let bump_r = (0.02 * big).max(8.0);
    let bumps: Vec<[f64; 2]> =
        scene.marks.iter().filter(|m| matches!(m.kind.as_str(), "filled_dot" | "open_dot" | "arrow_tip")).map(|m| m.st).collect();
    let shapes: Vec<Shape> = all_shapes().into_iter().filter(|s| s.freedom() <= o.max_freedom).collect();

    // GS_FN=1 prints what happened to every line (for looking at one picture: --only NAME)
    let talk = std::env::var("GS_FN").is_ok();
    // 1. fit every line long enough to judge
    let mut pts: Vec<Vec<[f64; 2]>> = scene.tracks.iter().map(|t| usable(&t.pts, &bumps, bump_r)).collect();
    for (k, (track, p)) in scene.tracks.iter_mut().zip(&pts).enumerate() {
        stats.lines += 1;
        if p.len() < o.min_points || width(p) < o.min_width {
            if talk && !p.is_empty() {
                println!("  line {k}: x {:.0}..{:.0}, {} points: too short to judge", p[0][0], p[p.len() - 1][0], p.len());
            }
            continue;
        }
        stats.judged += 1;
        track.fit = simplest(p, &shapes, &o.bar);
        if talk {
            let (lo, hi) = p.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[1]), a.1.max(q[1])));
            match &track.fit {
                Some(f) => println!(
                    "  line {k}: x {:.0}..{:.0}, height {lo:.0}..{hi:.0}, {} points: {:?} (typical miss {:.2}, worst {:.2})",
                    p[0][0], p[p.len() - 1][0], p.len(), f.shape, f.rms, f.worst
                ),
                None => {
                    let (_, closest) = crate::ceiling::simplest_or_closest(p, &shapes, &o.bar);
                    let c = closest.map(|c| format!("{:?} typical miss {:.2}, 95% {:.2}, worst {:.2}", c.shape, c.rms, c.p95, c.worst)).unwrap_or_default();
                    println!("  line {k}: x {:.0}..{:.0}, height {lo:.0}..{hi:.0}, {} points: NO shape (closest: {c})", p[0][0], p[p.len() - 1][0], p.len());
                }
            }
        }
    }

    // 1b. A line no shape fits may be TWO curves' ink: where curves cross or run close, tracing
    // hops from one to the other. Points of such a line that lie on ANOTHER line's function are
    // that other curve's ink. Nearly all of them explained: the line is a piece of the other
    // curve. Part of them: leave those out and fit what is left.
    if o.others > 0.0 {
        for _round in 0..3 {
            let mut changed = false;
            let mut a = 0;
            while a < scene.tracks.len() {
                if scene.tracks[a].fit.is_some() || pts[a].len() < 6 {
                    a += 1;
                    continue;
                }
                // for each point: which other fitted line's function passes through it, if any
                let reach = 30.0;
                let mut by: Vec<Option<usize>> = vec![None; pts[a].len()];
                let mut votes: HashMap<usize, usize> = HashMap::new();
                for (i, p) in pts[a].iter().enumerate() {
                    for (b, other) in scene.tracks.iter().enumerate() {
                        let (true, Some(fit)) = (b != a, &other.fit) else { continue };
                        if p[0] < pts[b][0][0] - reach || p[0] > pts[b][pts[b].len() - 1][0] + reach {
                            continue;
                        }
                        let (v, s) = (fit.at(p[0]), fit.slope(p[0]));
                        if v.is_finite() && (p[1] - v).abs() / (1.0 + if s.is_finite() { s * s } else { 0.0 }).sqrt() <= o.others {
                            by[i] = Some(b);
                            *votes.entry(b).or_default() += 1;
                            break;
                        }
                    }
                }
                let explained = by.iter().filter(|b| b.is_some()).count();
                let share = explained as f64 / pts[a].len() as f64;
                if share >= 0.85 {
                    // a piece of the line that explains most of it: its points go there
                    // the line with the most votes; two with the same number: the first line. (A
                    // HashMap hands its entries out in a different order on every run, so without
                    // this second rule the bench gave 74 or 76 wrong extra points for one command.)
                    let b = *votes.iter().max_by_key(|(b, n)| (**n, std::cmp::Reverse(**b))).unwrap().0;
                    if talk {
                        println!("  line {a}: {:.0}% of it lies on line {b}'s function: taken into line {b}", 100.0 * share);
                    }
                    let (moved_raw, moved) = (scene.tracks[a].pts.clone(), pts[a].clone());
                    scene.tracks[b].pts.extend(moved_raw);
                    scene.tracks[b].pts.sort_by(|x, y| x[0].partial_cmp(&y[0]).unwrap());
                    pts[b].extend(moved);
                    pts[b].sort_by(|x, y| x[0].partial_cmp(&y[0]).unwrap());
                    scene.tracks.remove(a);
                    pts.remove(a);
                    stats.absorbed += 1;
                    changed = true;
                    continue; // the same index now holds the next line
                }
                if share >= 0.05 {
                    let rest: Vec<[f64; 2]> = pts[a].iter().zip(&by).filter(|(_, b)| b.is_none()).map(|(p, _)| *p).collect();
                    if rest.len() >= o.min_points && width(&rest) >= o.min_width {
                        if let Some(fit) = simplest(&rest, &shapes, &o.bar) {
                            if talk {
                                println!("  line {a}: {:.0}% of it is other lines' ink; the rest is {:?} (typical miss {:.2})", 100.0 * share, fit.shape, fit.rms);
                            }
                            scene.tracks[a].fit = Some(fit);
                            pts[a] = rest;
                            stats.repaired += 1;
                            changed = true;
                        }
                    }
                }
                a += 1;
            }
            if !changed {
                break;
            }
        }
    }
    // 1c. A hook at a line's very end (an arrowhead, the blob where it runs into another line) can
    // be all that keeps a shape from fitting: try again without the first and last few points.
    if o.trim > 0 {
        for (track, p) in scene.tracks.iter_mut().zip(pts.iter_mut()) {
            if track.fit.is_some() || p.len() < o.min_points + 2 * o.trim {
                continue;
            }
            let inner = p[o.trim..p.len() - o.trim].to_vec();
            if width(&inner) < o.min_width {
                continue;
            }
            if let Some(fit) = simplest(&inner, &shapes, &o.bar) {
                if talk {
                    println!("  a line fits {:?} once {} points at each end are left out", fit.shape, o.trim);
                }
                track.fit = Some(fit);
                *p = inner;
                stats.trimmed += 1;
            }
        }
    }

    // 2. merge pieces that one function fits
    if o.merge_gap > 0.0 {
        for _ in 0..20 {
            // every pair (left piece, right piece) whose ends face each other across a small gap
            let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
            for i in 0..pts.len() {
                for j in 0..pts.len() {
                    if i == j || pts[i].len() < 4 || pts[j].len() < 4 {
                        continue;
                    }
                    // at least one of the two must be long enough to carry a claim
                    if pts[i].len().max(pts[j].len()) < o.min_points {
                        continue;
                    }
                    let (end_i, start_j) = (pts[i][pts[i].len() - 1], pts[j][0]);
                    let gap = start_j[0] - end_i[0];
                    if gap < -6.0 || gap > o.merge_gap || pts[j][pts[j].len() - 1][0] <= end_i[0] || pts[i][0][0] >= start_j[0] {
                        continue;
                    }
                    // does either piece, carried on, arrive where the other one starts?
                    let slack = 2.0 + 0.25 * gap.max(0.0);
                    let off_i = (carried_on(&scene.tracks[i], &pts[i], start_j[0], true) - start_j[1]).abs();
                    let off_j = (carried_on(&scene.tracks[j], &pts[j], end_i[0], false) - end_i[1]).abs();
                    if talk {
                        println!("  pair {i} -> {j}: gap {gap:.0}, carried on they miss each other by {off_i:.1} and {off_j:.1} (allowed {slack:.1})");
                    }
                    if off_i.min(off_j) <= slack {
                        pairs.push((gap, i, j));
                    }
                }
            }
            pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let mut done = false;
            for (_, i, j) in pairs {
                let mut both = pts[i].clone();
                both.extend_from_slice(&pts[j]);
                both.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
                let Some(fit) = simplest(&both, &shapes, &o.bar) else {
                    if talk {
                        let (_, closest) = crate::ceiling::simplest_or_closest(&both, &shapes, &o.bar);
                        let c = closest.map(|c| format!("{:?} typical miss {:.2}, 95% {:.2}, worst {:.2}", c.shape, c.rms, c.p95, c.worst)).unwrap_or_default();
                        println!("  pair {i} + {j}: no ONE shape fits both (closest: {c})");
                    }
                    continue;
                };
                // the shorter piece must lie on the function too, not just be outvoted by the longer
                if rms_on(&fit, &pts[i]).max(rms_on(&fit, &pts[j])) > 1.5 * o.bar.rms {
                    if talk {
                        println!("  pair {i} + {j}: {:?} fits both together, but not each piece by itself", fit.shape);
                    }
                    continue;
                }
                if talk {
                    println!("  pair {i} + {j}: JOINED as {:?} (typical miss {:.2})", fit.shape, fit.rms);
                }
                let (ni, nj) = (scene.tracks[i].pts.len() as f64, scene.tracks[j].pts.len() as f64);
                let dashed = (scene.tracks[i].dashed_share * ni + scene.tracks[j].dashed_share * nj) / (ni + nj).max(1.0);
                let mut raw = scene.tracks[i].pts.clone();
                raw.extend_from_slice(&scene.tracks[j].pts);
                raw.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
                scene.tracks[i] = Track { pts: raw, dashed_share: dashed, fit: Some(fit), clean: false };
                pts[i] = both;
                scene.tracks.remove(j);
                pts.remove(j);
                stats.merged += 1;
                done = true;
                break;
            }
            if !done {
                break;
            }
        }
    }

    // 3. clean: the function's own height in every column from the line's first to its last
    for (track, p) in scene.tracks.iter_mut().zip(&pts) {
        let Some(fit) = &track.fit else { continue };
        stats.fitted += 1;
        *stats.by_shape.entry(format!("{:?}", fit.shape)).or_default() += 1;
        if !o.clean {
            continue;
        }
        // the line's true first and last columns (points beside a dot were only left out of the FIT)
        let (mut lo, mut hi) = (p[0][0], p[p.len() - 1][0]);
        for q in &track.pts {
            lo = lo.min(q[0]);
            hi = hi.max(q[0]);
        }
        let mut out: Vec<[f64; 2]> = Vec::new();
        let mut x = lo.ceil();
        while x <= hi.floor() {
            let v = fit.at(x);
            if v.is_finite() {
                out.push([x, v]);
            }
            x += 1.0;
        }
        if out.len() >= 4 {
            track.pts = out;
            track.clean = true;
        }
    }
    stats
}
