//! MARKER PLOTS: a curve drawn with a dot at every sample point.
//!
//! Many plotting programs can draw a curve as "compute 25 points, put a dot on each, join them
//! with straight lines". To the reader those dots looked like 25 special points:
//!   * every dot cut the traced line in two (the line under a dot is not seen), so one curve
//!     came out as five or more short pieces;
//!   * a dot lying close to the x-axis was taken as "the curve meets the axis here", so a parabola
//!     touching the axis once was given two or four zeros.
//!
//! The rule here: six or more solid dots that the SAME traced pieces run through, evenly spaced
//! from left to right, are sample markers of ONE curve. Then:
//!   * the curve is one line through the dots' centres (the centre of a marker is a point of the
//!     curve by construction), with the traced points between the dots kept where the dots are
//!     far enough apart for the line between them to be seen;
//!   * the pieces that made up that curve are replaced by this one line;
//!   * the dots stay dots (a plotted point is still worth saying), but they no longer mark axis
//!     crossings and no longer count as bumps on the line.
//!
//! Special points marked on a curve (its zeros, its peaks) are not evenly spaced, so they are left
//! alone. How fast: a few thousand distance checks per picture, far under a millisecond.

use crate::scene::{Scene, Track};

#[derive(Clone, Copy, Debug)]
pub struct MarkerOptions {
    /// A chain needs at least this many dots.
    pub min_dots: usize,
    /// A gap between neighbouring dots is "even" when it is within this share of the middle gap.
    pub even: f64,
    /// At least this share of the gaps must be even.
    pub even_share: f64,
}

impl Default for MarkerOptions {
    fn default() -> Self {
        MarkerOptions { min_dots: 6, even: 0.25, even_share: 0.8 }
    }
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

/// The height of a line through `pts` (sorted by place across) at place `s`; None outside it.
fn height_at(pts: &[[f64; 2]], s: f64) -> Option<f64> {
    if pts.is_empty() || s < pts[0][0] || s > pts[pts.len() - 1][0] {
        return None;
    }
    let i = pts.partition_point(|p| p[0] < s);
    if i == 0 {
        return Some(pts[0][1]);
    }
    let (a, b) = (pts[i - 1], pts[i]);
    if b[0] == a[0] {
        return Some(b[1]);
    }
    Some(a[1] + (b[1] - a[1]) * (s - a[0]) / (b[0] - a[0]))
}

/// Find marker chains and turn each into one line. Returns how many chains were found.
pub fn chains(scene: &mut Scene, o: &MarkerOptions) -> usize {
    let big = scene.size.map(|s| s[0].max(s[1])).unwrap_or(600.0);
    let touch = (0.02 * big).max(8.0);
    let mut dots: Vec<usize> =
        (0..scene.marks.len()).filter(|&i| scene.marks[i].kind == "filled_dot" && !scene.marks[i].on_text).collect();
    if dots.len() < o.min_dots || scene.tracks.is_empty() {
        return 0;
    }
    dots.sort_by(|&a, &b| scene.marks[a].st[0].partial_cmp(&scene.marks[b].st[0]).unwrap());
    let mut free: Vec<bool> = vec![true; dots.len()]; // not yet tried as part of a chain
    let mut found = 0;
    let mut new_tracks: Vec<Track> = Vec::new();
    let mut gone: Vec<bool> = vec![false; scene.tracks.len()];
    loop {
        // 1. the dots still free, from left to right, and the usual step from one to the next
        //    (the middle one of the gaps; two dots above each other have no gap to speak of)
        let idx: Vec<usize> = (0..dots.len()).filter(|&k| free[k]).collect();
        if idx.len() < o.min_dots {
            break;
        }
        let all: Vec<[f64; 2]> = idx.iter().map(|&k| scene.marks[dots[k]].st).collect();
        let mut gaps: Vec<f64> = all.windows(2).map(|w| w[1][0] - w[0][0]).filter(|g| *g >= 3.0).collect();
        if gaps.len() + 1 < o.min_dots {
            break;
        }
        let step = median(&mut gaps);
        // 2. the longest run of dots that follow each other at that step along one smooth path.
        //    A dot of something else may sit among them (the sample dot of a legend, a dot of a
        //    second curve): it is passed over and stays an ordinary dot.
        // The next dot after `at`, given the run so far: the one closest to where the run points
        // to, one step on (or two steps on: a dot in between was not seen).
        let next_of = |run: &[usize]| -> Option<usize> {
            let at = run[run.len() - 1];
            let mut next: Option<(f64, usize)> = None;
            for j in at + 1..all.len() {
                let ahead = all[j][0] - all[at][0];
                if ahead > 2.0 * step * (1.0 + o.even) {
                    break;
                }
                let (one, two) = ((ahead - step).abs(), (ahead - 2.0 * step).abs());
                if one.min(two) > o.even * step {
                    continue;
                }
                let (aim, slack) = if run.len() >= 2 {
                    let (p, q) = (all[run[run.len() - 2]], all[at]);
                    let rise = (q[1] - p[1]) / (q[0] - p[0]);
                    // One step's worth of bend is allowed (a curve sampled this densely does not
                    // bend more from one dot to the next); a dot further off belongs to another
                    // curve, which the run would otherwise jump to where its own next dot is hidden.
                    (q[1] + rise * ahead, step + 0.25 * (rise * ahead).abs())
                } else {
                    (all[at][1], f64::MAX)
                };
                let miss = (all[j][1] - aim).abs();
                if miss > slack {
                    continue;
                }
                let score = miss + one.min(two) + if two < one { 0.5 * step } else { 0.0 };
                if next.is_none_or(|n| score < n.0) {
                    next = Some((score, j));
                }
            }
            next.map(|n| n.1)
        };
        // how much a run bends from dot to dot, on average: a run that took its first dot from
        // another curve has a kink there, and loses against the run without it
        let bends = |run: &[usize]| -> f64 {
            let n = run.len();
            if n < 3 {
                return 0.0;
            }
            (1..n - 1)
                .map(|i| {
                    let (p, q, r) = (all[run[i - 1]], all[run[i]], all[run[i + 1]]);
                    ((r[1] - q[1]) / (r[0] - q[0]) - (q[1] - p[1]) / (q[0] - p[0])).abs()
                })
                .sum::<f64>()
                / (n - 2) as f64
        };
        let mut best: Vec<usize> = Vec::new();
        let mut best_bends = f64::MAX;
        for start in 0..all.len() {
            if all.len() - start < best.len() {
                break;
            }
            // every dot one or two steps on may be the second dot of a run from here
            for second in start + 1..all.len() {
                let ahead = all[second][0] - all[start][0];
                if ahead > 2.0 * step * (1.0 + o.even) {
                    break;
                }
                if (ahead - step).abs().min((ahead - 2.0 * step).abs()) > o.even * step {
                    continue;
                }
                let mut run = vec![start, second];
                while let Some(j) = next_of(&run) {
                    run.push(j);
                }
                let b = bends(&run);
                if run.len() > best.len() || (run.len() == best.len() && b < best_bends) {
                    best_bends = b;
                    best = run;
                }
            }
        }
        if best.len() < o.min_dots {
            break;
        }
        let chain: Vec<usize> = best.iter().map(|&i| idx[i]).collect();
        for &k in &chain {
            free[k] = false; // whatever comes of this chain, its dots are not tried again
        }
        let centres: Vec<[f64; 2]> = best.iter().map(|&i| all[i]).collect();
        let gaps: Vec<f64> = centres.windows(2).map(|w| w[1][0] - w[0][0]).collect();
        let even = gaps.iter().filter(|g| (**g - step).abs() <= o.even * step).count();
        if (even as f64) < o.even_share * gaps.len() as f64 {
            continue;
        }
        // 3. the pieces of this curve: they touch a dot of the chain and stay close to the line
        //    through the dots' centres (how close: more for dots far apart, where a bent curve
        //    leaves the straight line between two dots)
        let near = (0.25 * step).max(4.0);
        let mut mine: Vec<usize> = Vec::new();
        for (t, track) in scene.tracks.iter().enumerate() {
            let touches = |c: &[f64; 2]| track.pts.iter().any(|p| (p[0] - c[0]).abs() <= touch && (p[1] - c[1]).abs() <= touch);
            if gone[t] || !centres.iter().any(touches) {
                continue;
            }
            let inside: Vec<&[f64; 2]> =
                track.pts.iter().filter(|p| p[0] >= centres[0][0] && p[0] <= centres[centres.len() - 1][0]).collect();
            let close = inside.iter().filter(|p| height_at(&centres, p[0]).is_some_and(|h| (h - p[1]).abs() <= near)).count();
            if std::env::var("GS_MARKERS").is_ok() {
                eprintln!("   markers {}: piece {t} ({} points, {} inside the chain, {} close to it)", scene.image, track.pts.len(), inside.len(), close);
            }
            // a piece wholly beyond the chain's two ends is another line that only touches its last dot
            if inside.len() >= 4 && close as f64 >= 0.7 * inside.len() as f64 {
                mine.push(t);
            }
        }
        if std::env::var("GS_MARKERS").is_ok() {
            eprintln!("   markers {}: a chain of {} dots, step {step:.1}, pieces {:?}", scene.image, centres.len(), mine);
        }
        if mine.is_empty() {
            continue;
        }
        // 4. one line: the centres, and the traced points that are clear of every dot of the chain
        let clear = (0.45 * step).min(touch);
        let mut pts: Vec<[f64; 2]> = centres.clone();
        for &t in &mine {
            for p in &scene.tracks[t].pts {
                // inside the chain a traced point must stay near the line through the centres (a
                // piece may wander off into a legend); beyond its two ends the piece is kept as traced
                let stray = height_at(&centres, p[0]).is_some_and(|h| (h - p[1]).abs() > near);
                if !stray && centres.iter().all(|c| (p[0] - c[0]).hypot(p[1] - c[1]) > clear) {
                    pts.push(*p);
                }
            }
        }
        pts.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
        // one height per place across (the middle one where pieces overlap)
        let mut line: Vec<[f64; 2]> = Vec::new();
        let mut i = 0;
        while i < pts.len() {
            let mut j = i;
            while j < pts.len() && pts[j][0] - pts[i][0] < 0.5 {
                j += 1;
            }
            let mut hs: Vec<f64> = pts[i..j].iter().map(|p| p[1]).collect();
            // a centre decides its own place: the traced points beside it ride up the dot's edge
            let centre = pts[i..j].iter().find(|p| centres.iter().any(|c| c == *p));
            line.push([pts[i][0], centre.map(|c| c[1]).unwrap_or_else(|| median(&mut hs))]);
            i = j;
        }
        // every whole place across from the first point to the last, joined by straight lines
        let (lo, hi) = (line[0][0].ceil(), line[line.len() - 1][0].floor());
        let mut dense: Vec<[f64; 2]> = Vec::new();
        let mut s = lo;
        while s <= hi {
            if let Some(h) = height_at(&line, s) {
                dense.push([s, h]);
            }
            s += 1.0;
        }
        if dense.len() < 8 {
            continue;
        }
        let dashed = mine.iter().map(|&t| scene.tracks[t].dashed_share).fold(0.0, f64::max);
        for &t in &mine {
            gone[t] = true;
        }
        new_tracks.push(Track { pts: dense, dashed_share: dashed, ..Track::default() });
        for &k in &chain {
            scene.marks[dots[k]].marker = true;
        }
        found += 1;
    }
    if found > 0 {
        let mut kept: Vec<Track> = Vec::new();
        for (t, track) in std::mem::take(&mut scene.tracks).into_iter().enumerate() {
            if !gone[t] {
                kept.push(track);
            }
        }
        kept.extend(new_tracks);
        kept.sort_by(|a, b| a.pts[0][0].partial_cmp(&b.pts[0][0]).unwrap());
        scene.tracks = kept;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Mark;

    fn scene_with(tracks: Vec<Vec<[f64; 2]>>, dots: Vec<[f64; 2]>) -> Scene {
        let mut scene: Scene = serde_json::from_str(r#"{"set":"t","image":"t.png","expect":"read","status":"estimated"}"#).unwrap();
        scene.size = Some([400.0, 300.0]);
        scene.tracks = tracks.into_iter().map(|pts| Track { pts, ..Track::default() }).collect();
        scene.marks = dots
            .into_iter()
            .map(|st| Mark { kind: "filled_dot".into(), x: st[0], y: st[1], sure: 0.9, st, on_text: false, marker: false })
            .collect();
        scene
    }

    /// A parabola with a dot every 20 pixels, traced as short pieces between the dots.
    #[test]
    fn a_chain_of_markers_becomes_one_line() {
        let f = |s: f64| 0.005 * (s - 100.0) * (s - 100.0);
        let dots: Vec<[f64; 2]> = (0..11).map(|k| [20.0 * k as f64, f(20.0 * k as f64)]).collect();
        let mut tracks = Vec::new();
        for k in 0..10 {
            // the piece between two dots: only the columns clear of the dots were traced
            tracks.push((4..17).map(|i| [20.0 * k as f64 + i as f64, f(20.0 * k as f64 + i as f64)]).collect());
        }
        let mut scene = scene_with(tracks, dots);
        assert_eq!(chains(&mut scene, &MarkerOptions::default()), 1);
        assert_eq!(scene.tracks.len(), 1);
        let line = &scene.tracks[0].pts;
        assert_eq!(line[0][0], 0.0);
        assert_eq!(line[line.len() - 1][0], 200.0);
        // it passes through the lowest dot exactly, and nowhere strays from the parabola
        assert!(line.iter().all(|p| (p[1] - f(p[0])).abs() < 0.6));
        assert!(scene.marks.iter().all(|m| m.marker));
    }

    /// Three dots on a curve's zeros and peaks are special points, not markers.
    #[test]
    fn a_few_uneven_dots_are_left_alone() {
        let pts: Vec<[f64; 2]> = (0..200).map(|i| [i as f64, (i as f64 / 30.0).sin() * 50.0]).collect();
        let dots = vec![[0.0, 0.0], [47.0, 50.0], [94.0, 0.0], [141.0, -50.0], [150.0, -48.0], [188.0, 0.0], [199.0, 17.0]];
        let mut scene = scene_with(vec![pts], dots);
        assert_eq!(chains(&mut scene, &MarkerOptions::default()), 0);
        assert_eq!(scene.tracks.len(), 1);
        assert!(scene.marks.iter().all(|m| !m.marker));
    }
}
