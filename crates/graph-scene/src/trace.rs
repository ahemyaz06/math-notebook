//! From pixels to curves: trace the curve pixels into tracks, join the pieces of one curve, and
//! drop the tracks that are not curves (labels, the axis itself, a frame's side, grid lines).
//!
//! A faithful port of the Python reader (rules.py: _tracks, _trim_hooks, _join,
//! _join_turns and the filters in read), so the two can be compared before anything is changed.
//!
//! The idea of tracing, in one paragraph: walk across the picture one column at a time. In each
//! column the curve pixels form a few short vertical pieces. Every track being followed guesses
//! where it should be in this column (its last place plus its slope); a piece near that guess, in
//! nearly the same colour, is added to the track. Pieces nobody claims start new tracks.
//!
//! How fast: one pass over the columns, a handful of tracks and pieces per column, so the work
//! grows with the number of curve pixels (a few thousand). The joining step compares every pair of
//! tracks, which grows with the square of the number of tracks, but there are rarely over twenty.

use std::collections::{BTreeMap, HashSet};

use crate::scene::{Scene, Track};

pub const CURVE: u8 = 1;
pub const DASHED: u8 = 2;
pub const AXIS: u8 = 3;
pub const GRID: u8 = 4;
pub const TEXT: u8 = 5;

/// A picture held as plain numbers: `seg` has one class per pixel, `rgb` three colour values.
pub struct Pixels {
    pub w: usize,
    pub h: usize,
    pub seg: Vec<u8>,
    pub rgb: Vec<u8>,
}

impl Pixels {
    fn class(&self, x: usize, y: usize) -> u8 {
        self.seg[y * self.w + x]
    }
    fn colour(&self, x: usize, y: usize) -> [f64; 3] {
        let i = (y * self.w + x) * 3;
        [self.rgb[i] as f64, self.rgb[i + 1] as f64, self.rgb[i + 2] as f64]
    }
}

type Pt = [f64; 2];
type Col = [f64; 3];

fn dist3(a: &Col, b: &Col) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Python's round(): a half goes to the even neighbour.
pub fn round_even(v: f64) -> f64 {
    let r = v.round();
    if (v - v.trunc()).abs() == 0.5 && r % 2.0 != 0.0 { r - v.signum() } else { r }
}

pub fn median(v: &mut Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

struct Live {
    /// the last column in which this track reached for a piece (it stays alive while it does)
    seen: f64,
    pts: Vec<Pt>,
    colour: Col,
    tall: HashSet<i64>,
}

/// A curve running into an upright line ends in a column whose piece is the whole tall line; its
/// middle pulls the curve's end up or down. Such an end is dropped while it turns back against the
/// way the curve was going.
fn trim_hooks(pts: Vec<Pt>, tall: &HashSet<i64>) -> Vec<Pt> {
    let mut pts = pts;
    for _ in 0..2 {
        pts.reverse();
        while pts.len() > 10 && tall.contains(&(pts[pts.len() - 1][0] as i64)) {
            let n = pts.len();
            let trend = pts[n - 2][1] - pts[n - 6][1];
            let step = pts[n - 1][1] - pts[n - 2][1];
            if step * trend < 0.0 || (trend.abs() < 1.0 && step.abs() > 3.0) {
                pts.pop();
            } else {
                break;
            }
        }
    }
    pts
}

/// Follow the curves column by column. Input: every curve pixel as (s, t, colour), s along the
/// x-axis and t along the y-axis, in pixels from the origin.
fn tracks(px: &[(f64, f64, Col)], topt: &TraceOptions) -> Vec<(Vec<Pt>, Col)> {
    let (max_gap, min_len, max_colour) = (14.0, 8.0, topt.max_colour);
    // the pixels of each column, sorted by height
    let mut by_col: BTreeMap<i64, Vec<(f64, Col)>> = BTreeMap::new();
    for (s, t, c) in px {
        by_col.entry(round_even(*s) as i64).or_default().push((*t, *c));
    }
    // each column's pixels split into pieces: (mean height, lowest, highest, colour of its most inked pixel)
    let mut cols: BTreeMap<i64, Vec<(f64, f64, f64, Col)>> = BTreeMap::new();
    for (c, v) in by_col.iter_mut() {
        v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let mut pieces = Vec::new();
        let mut start = 0;
        for i in 1..=v.len() {
            if i == v.len() || v[i].0 - v[i - 1].0 > 2.5 {
                let g = &v[start..i];
                let mean = g.iter().map(|p| p.0).sum::<f64>() / g.len() as f64;
                let mut best = 0;
                for (k, p) in g.iter().enumerate() {
                    let ink = |q: &Col| 765.0 - (q[0] + q[1] + q[2]);
                    if ink(&p.1) > ink(&g[best].1) {
                        best = k;
                    }
                }
                pieces.push((mean, g[0].0, g[g.len() - 1].0, g[best].1));
                start = i;
            }
        }
        cols.insert(*c, pieces);
    }
    let (mut live, mut done): (Vec<Live>, Vec<Live>) = (Vec::new(), Vec::new());
    for (&ci, pieces) in &cols {
        let c = ci as f64;
        let mut claims: Vec<(f64, usize, usize)> = Vec::new();
        for (n, tr) in live.iter().enumerate() {
            let last = tr.pts[tr.pts.len() - 1];
            if c - last[0].max(tr.seen) > max_gap {
                continue;
            }
            let back = topt.slope_back;
            let k3 = if tr.pts.len() >= back { tr.pts[tr.pts.len() - back] } else { tr.pts[0] };
            let slope = (last[1] - k3[1]) / (last[0] - k3[0]).max(1.0);
            let guess = last[1] + slope * (c - last[0]);
            for (k, (m, lo, hi, pc)) in pieces.iter().enumerate() {
                let near = (lo - 3.0 <= guess && guess <= hi + 3.0) || (m - guess).abs() <= 4.0 + 1.5 * slope.abs() * (c - last[0]);
                let dc = dist3(pc, &tr.colour);
                if near && dc <= max_colour {
                    claims.push(((m - guess).abs() + 0.05 * dc, n, k));
                }
            }
        }
        claims.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let (mut taken_t, mut taken_k): (HashSet<usize>, HashSet<usize>) = (HashSet::new(), HashSet::new());
        // pieces that two different tracks reach for
        let mut contested: HashSet<usize> = HashSet::new();
        if topt.contest {
            // only a real crossing: both tracks are well established and going different ways
            let heading = |n: usize| -> Option<f64> {
                let p = &live[n].pts;
                if p.len() < topt.contest_len {
                    return None;
                }
                let (a, b) = (p[p.len() - topt.contest_len], p[p.len() - 1]);
                Some((b[1] - a[1]) / (b[0] - a[0]).max(1.0))
            };
            for (i, a) in claims.iter().enumerate() {
                for b in &claims[i + 1..] {
                    if b.2 == a.2 && b.1 != a.1 {
                        if let (Some(sa), Some(sb)) = (heading(a.1), heading(b.1)) {
                            if (sa - sb).abs() >= topt.contest_turn {
                                contested.insert(a.2);
                            }
                        }
                    }
                }
            }
        }
        for (_, n, k) in claims {
            if contested.contains(&k) {
                // nobody records it, but both stay alive, and the piece does not start a new track
                live[n].seen = c;
                taken_k.insert(k);
                continue;
            }
            if taken_t.contains(&n) || taken_k.contains(&k) {
                continue;
            }
            taken_t.insert(n);
            taken_k.insert(k);
            let (mut m, lo, hi, pc) = pieces[k];
            let tr = &mut live[n];
            if topt.blob > 0.0 && hi - lo > topt.blob && tr.pts.len() >= 2 {
                let last = tr.pts[tr.pts.len() - 1];
                let back = topt.slope_back;
                let k3 = if tr.pts.len() >= back { tr.pts[tr.pts.len() - back] } else { tr.pts[0] };
                let guess = last[1] + (last[1] - k3[1]) / (last[0] - k3[0]).max(1.0) * (c - last[0]);
                if lo <= guess && guess <= hi {
                    m = guess; // inside a blob: keep going the way the track was going
                }
            }
            tr.pts.push([c, m]);
            if hi - lo > 6.0 {
                tr.tall.insert(ci);
            }
            for i in 0..3 {
                tr.colour[i] = 0.9 * tr.colour[i] + 0.1 * pc[i];
            }
        }
        let mut still = Vec::new();
        for tr in live.drain(..) {
            if c - tr.pts[tr.pts.len() - 1][0].max(tr.seen) > max_gap { done.push(tr) } else { still.push(tr) }
        }
        for (k, (m, _, _, pc)) in pieces.iter().enumerate() {
            if !taken_k.contains(&k) {
                still.push(Live { seen: c, pts: vec![[c, *m]], colour: *pc, tall: HashSet::new() });
            }
        }
        live = still;
    }
    done.extend(live);
    done.into_iter()
        .filter(|tr| tr.pts[tr.pts.len() - 1][0] - tr.pts[0][0] + 1.0 >= min_len)
        .map(|tr| (trim_hooks(tr.pts, &tr.tall), tr.colour))
        .collect()
}

/// The track without its end stretches lying under a dot.
fn outside(pts: &[Pt], dot: &Pt, r: f64) -> Vec<Pt> {
    let under = |p: &Pt| (p[0] - dot[0]).abs() <= r && (p[1] - dot[1]).abs() <= r;
    let (mut i, mut j) = (0, pts.len());
    while i < j && under(&pts[i]) {
        i += 1;
    }
    while j > i && under(&pts[j - 1]) {
        j -= 1;
    }
    if j - i >= 6 { pts[i..j].to_vec() } else { pts.to_vec() }
}

fn mix(a: &Col, na: usize, b: &Col, nb: usize) -> Col {
    let (na, nb) = (na as f64, nb as f64);
    [(na * a[0] + nb * b[0]) / (na + nb), (na * a[1] + nb * b[1]) / (na + nb), (na * a[2] + nb * b[2]) / (na + nb)]
}

/// Join a track to one that starts just after it ends, in the same colour, when they are one curve:
/// going on the same way, or both running into the same dot.
fn join(mut tracks: Vec<(Vec<Pt>, Col)>, dots: &[Pt], dot_r: f64, topt: &TraceOptions) -> Vec<(Vec<Pt>, Col)> {
    let (max_gap, max_colour) = (40.0, 80.0);
    let by_start = |t: &mut Vec<(Vec<Pt>, Col)>| t.sort_by(|a, b| a.0[0][0].partial_cmp(&b.0[0][0]).unwrap());
    by_start(&mut tracks);
    let aims = |pts: &[Pt], d: &Pt, back: bool| -> bool {
        let src: Vec<Pt> = if back { pts.iter().rev().copied().collect() } else { pts.to_vec() };
        let q = outside(&src, d, dot_r);
        let n = q.len();
        if n < 6 || (q[n - 1][0] - d[0]).hypot(q[n - 1][1] - d[1]) > 1.5 * dot_r {
            return false;
        }
        let ([c1, t1], [c2, t2]) = (q[n - 6], q[n - 1]);
        if (c2 - c1).abs() < 1.0 || (d[0] - c2) * (c2 - c1) < 0.0 {
            return false;
        }
        let guess = t2 + (t2 - t1) / (c2 - c1) * (d[0] - c2);
        (guess - d[1]).abs() <= (0.5 * dot_r).max(3.0)
    };
    loop {
        let mut best: Option<(f64, usize, usize, Option<Pt>)> = None;
        for i in 0..tracks.len() {
            let (a, ca) = &tracks[i];
            let end = a[a.len() - 1];
            let k = if a.len() >= 6 { a[a.len() - 6] } else { a[0] };
            let slope = (end[1] - k[1]) / (end[0] - k[0]).max(1.0);
            for j in 0..tracks.len() {
                if j == i {
                    continue;
                }
                let (b, cb) = &tracks[j];
                let gap = b[0][0] - end[0];
                let touching = gap.abs() <= 3.0 && (b[0][1] - end[1]).abs() <= 8.0;
                if dist3(ca, cb) > if touching { topt.touch_colour.max(max_colour) } else { max_colour } {
                    continue;
                }
                let via = dots.iter().find(|d| {
                    end[0] - 2.0 * dot_r < d[0]
                        && d[0] < b[0][0] + 2.0 * dot_r
                        && b[b.len() - 1][0] > d[0] + dot_r
                        && aims(a, d, false)
                        && aims(b, d, true)
                });
                if let Some(d) = via {
                    let score = 0.2 * gap.max(0.0);
                    if best.as_ref().is_none_or(|x| score < x.0) {
                        best = Some((score, i, j, Some(*d)));
                    }
                    continue;
                }
                if !(topt.join_min_gap < gap && gap <= max_gap) || b[b.len() - 1][0] <= end[0] + 2.0 {
                    continue;
                }
                let bb: Vec<Pt> = if gap <= 0.0 { b.iter().filter(|p| p[0] > end[0]).copied().collect() } else { b.clone() };
                if bb.is_empty() {
                    continue;
                }
                let k2 = if bb.len() >= 6 { bb[5] } else { bb[bb.len() - 1] };
                let slope_b = (k2[1] - bb[0][1]) / (k2[0] - bb[0][0]).max(1.0);
                let g = bb[0][0] - end[0];
                let miss = (end[1] + slope * g - bb[0][1]).abs();
                if miss > 3.0 + 0.25 * g * slope.abs().max(1.0) || (slope - slope_b).abs() > 0.5 + 0.5 * slope.abs() {
                    continue;
                }
                let score = miss + 0.2 * gap;
                if best.as_ref().is_none_or(|x| score < x.0) {
                    best = Some((score, i, j, None));
                }
            }
        }
        let Some((_, i, j, via)) = best else { break };
        let (mut a, ca) = tracks[i].clone();
        let (mut b, cb) = tracks[j].clone();
        if let Some(d) = via {
            // the curve runs through the dot's centre: the parts under the dot go
            let rev: Vec<Pt> = a.iter().rev().copied().collect();
            a = outside(&rev, &d, dot_r).into_iter().rev().collect();
            b = outside(&b, &d, dot_r);
            a.retain(|p| p[0] < d[0]);
            a.push(d);
        }
        let last_c = a[a.len() - 1][0];
        b.retain(|p| p[0] > last_c);
        let colour = mix(&ca, a.len(), &cb, b.len());
        a.extend(b);
        tracks[i] = (a, colour);
        tracks.remove(j);
        by_start(&mut tracks);
    }
    tracks
}

/// Join two pieces of one curve that broke at a peak or a valley (a curve whose top touches a box
/// frame merges with the frame there): one piece goes into the gap rising and the next leaves it
/// falling, at about the same height; the turn is put in the middle of the gap.
fn join_turns(mut tracks: Vec<(Vec<Pt>, Col)>, max_gap: f64, topt: &TraceOptions) -> Vec<(Vec<Pt>, Col)> {
    let max_colour = 80.0;
    tracks.sort_by(|a, b| a.0[0][0].partial_cmp(&b.0[0][0]).unwrap());
    let mut i = 0;
    while i < tracks.len() {
        let mut joined = false;
        for j in i + 1..tracks.len() {
            let (a, ca) = &tracks[i];
            let (b, cb) = &tracks[j];
            let gap = b[0][0] - a[a.len() - 1][0];
            if !(topt.turn_min_gap < gap && gap <= max_gap) || a.len() < 8 || b.len() < 8 {
                continue;
            }
            if dist3(ca, cb) > max_colour {
                continue;
            }
            let da = a[a.len() - 1][1] - a[a.len() - 8][1];
            let db = b[7][1] - b[0][1];
            // how steep the two branches are, in pixels of height per pixel across
            let steep = if topt.turn_steep { (da.abs() + db.abs()) / 14.0 } else { 0.0 };
            let level = (a[a.len() - 1][1] - b[0][1]).abs() <= 3.0 + 0.15 * gap.max(0.0) + steep * (gap.abs() + 1.0);
            let opposite = (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0);
            if level && da.abs() >= 2.0 && db.abs() >= 2.0 && opposite {
                let mid_c = (a[a.len() - 1][0] + b[0][0]) / 2.0;
                let mid_t = if da < 0.0 { a[a.len() - 1][1].min(b[0][1]) } else { a[a.len() - 1][1].max(b[0][1]) };
                let colour = mix(ca, a.len(), cb, b.len());
                let mut pts = a.clone();
                if gap > 2.0 {
                    pts.push([mid_c, mid_t]);
                }
                // (where the pieces overlap, the first one's points are kept)
                let last_c = pts[pts.len() - 1][0];
                pts.extend(b.iter().filter(|p| p[0] > last_c).copied());
                tracks[i] = (pts, colour);
                tracks.remove(j);
                joined = true;
                break;
            }
        }
        if !joined {
            i += 1;
        }
    }
    tracks
}

/// A mask grown by a k x k square around every set pixel (k odd).
fn grow(mask: &[bool], w: usize, h: usize, k: usize) -> Vec<bool> {
    let r = (k / 2) as isize;
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            if mask[y * w + x] {
                for yy in (y as isize - r).max(0)..=(y as isize + r).min(h as isize - 1) {
                    for xx in (x as isize - r).max(0)..=(x as isize + r).min(w as isize - 1) {
                        out[yy as usize * w + xx as usize] = true;
                    }
                }
            }
        }
    }
    out
}

/// Which filters to leave out (for the bench): names as in the Python reader's GRAPH_READER_SKIP.
#[derive(Debug, Clone)]
pub struct TraceOptions {
    pub skip: Vec<String>,
    /// A track's direction is measured from this many points back (Python: 4, so over 3 columns).
    /// Longer = steadier through a crossing, slower to follow a sharp bend.
    pub slope_back: usize,
    /// Where two curves overlap, a column's piece is a tall blob holding both. Python puts the
    /// track at the blob's middle, which bends both curves toward each other. With this on, a track
    /// whose own guess lies inside a blob taller than `blob` pixels keeps to its guess.
    pub blob: f64,
    /// Two pieces of the same colour count as one curve only if their colours are this close.
    pub max_colour: f64,
    /// Where two curves of one colour cross, they share a blob of pixels for a few columns. With
    /// this on, a blob that two tracks both reach for is recorded by NEITHER: each track keeps the
    /// place and direction it had before the crossing and picks its own curve up on the far side.
    /// (Python gives the blob to the nearer track, which drags it off course: the tracks bounce off
    /// each other and each bounce reads as a corner.)
    pub contest: bool,
    /// Joining two pieces at a peak or valley: the second piece may start this many pixels BEFORE
    /// the first one ends (Python: it must start more than 2 after, so two branches of a sharp
    /// valley, which overlap by a column or two, were never joined).
    pub turn_min_gap: f64,
    /// ... and the two ends may differ in height by more when the curve is steep there.
    pub turn_steep: bool,
    /// Joining two pieces going the same way: how many pixels the second may start before the first
    /// ends (Python: 8). A thick line's flat top can be traced as two pieces overlapping by more.
    pub join_min_gap: f64,
    /// Two pieces whose ends touch (within 3 pixels across) and go on the same way are joined even
    /// if their colours differ by up to this much (a curve drawn in a colour that changes along it).
    /// 80 = no special case (Python).
    pub touch_colour: f64,
    /// ... and only when both tracks are at least this many points long,
    pub contest_len: usize,
    /// ... and their slopes differ by at least this much (pixels of height per pixel across).
    pub contest_turn: f64,
}

impl Default for TraceOptions {
    fn default() -> Self {
        TraceOptions { skip: Vec::new(), slope_back: 4, blob: 0.0, max_colour: 70.0, contest: false, turn_min_gap: 2.0, turn_steep: false, join_min_gap: -8.0, touch_colour: 80.0, contest_len: 12, contest_turn: 0.3 }
    }
}

/// Pixels to curve tracks: trace, join, filter. Returns the tracks the point reading works from.
pub fn trace(scene: &Scene, px: &Pixels, topt: &TraceOptions) -> Option<Vec<Track>> {
    let origin = scene.origin?;
    let (xd, yd) = (scene.x_dir?, scene.y_dir?);
    let frame = scene.frame?;
    let band = scene.axis_band?;
    let char_h = scene.char_h?;
    let on = |name: &str| !topt.skip.iter().any(|s| s == name);
    let (w, h) = (px.w, px.h);
    let det = xd[0] * yd[1] - yd[0] * xd[1];
    // a pixel's place measured along the two axes from the origin: (s, t)
    let oblique = |x: f64, y: f64| -> Pt {
        let (dx, dy) = (x - origin[0], y - origin[1]);
        [(dx * yd[1] - yd[0] * dy) / det, (xd[0] * dy - xd[1] * dx) / det]
    };
    let pixel = |p: &Pt| -> Pt { [origin[0] + p[0] * xd[0] + p[1] * yd[0], origin[1] + p[0] * xd[1] + p[1] * yd[1]] };

    // every curve pixel, column by column of the picture (the order numpy gives them in)
    let mut curve_px: Vec<(f64, f64, Col)> = Vec::new();
    let mut col_of: Vec<i64> = Vec::new();
    let mut is_dashed: Vec<bool> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let c = px.class(x, y);
            if c == CURVE || c == DASHED {
                let st = oblique(x as f64, y as f64);
                curve_px.push((st[0], st[1], px.colour(x, y)));
                col_of.push(round_even(st[0]) as i64);
                is_dashed.push(c == DASHED);
            }
        }
    }
    if curve_px.is_empty() {
        return Some(Vec::new());
    }
    let big = w.max(h) as f64;
    let dots: Vec<Pt> = scene.marks.iter().filter(|m| m.kind == "filled_dot").map(|m| m.st).collect();
    let dot_r = (0.02 * big).max(8.0);
    let mut found = join(tracks(&curve_px, topt), &dots, dot_r, topt);
    if on("join_turns") {
        found = join_turns(found, (0.08 * big).max(40.0), topt);
    }

    // the page's own colour: the middle value of every background pixel
    let mut chan: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for y in 0..h {
        for x in 0..w {
            if px.class(x, y) == 0 {
                let c = px.colour(x, y);
                for i in 0..3 {
                    chan[i].push(c[i]);
                }
            }
        }
    }
    let page: Col = if chan[0].is_empty() { [255.0; 3] } else { [median(&mut chan[0]), median(&mut chan[1]), median(&mut chan[2])] };
    let off_page = |c: &Col| (0..3).map(|i| (c[i] - page[i]).abs()).fold(0.0, f64::max) > 40.0;
    if on("page_colour") {
        found.retain(|(_, c)| off_page(c));
    }
    let min_span = (0.05 * (frame[2] - frame[0])).max(12.0);
    if on("min_span") {
        found.retain(|(tr, _)| tr[tr.len() - 1][0] - tr[0][0] >= min_span);
    }
    let length = |tr: &Vec<Pt>| (tr[0][0] - tr[tr.len() - 1][0]).hypot(tr[0][1] - tr[tr.len() - 1][1]);
    if on("min_length") {
        found.retain(|(tr, _)| length(tr) >= 3.0 * char_h);
    }
    if on("on_axis") {
        found.retain(|(tr, _)| {
            let inside = tr.iter().filter(|p| band[0] - 1.5 <= p[1] && p[1] <= band[1] + 1.5).count();
            (inside as f64) / (tr.len() as f64) < 0.8
        });
    }
    // text: a track lying mostly ON text, or a short one lying mostly beside text, is part of a label
    let text: Vec<bool> = px.seg.iter().map(|c| *c == TEXT).collect();
    let on_text = grow(&text, w, h, 5);
    let k_text = 2 * (round_even(char_h / 2.0) as usize) + 1;
    let near_text = grow(&text, w, h, k_text);
    let share = |tr: &Vec<Pt>, mask: &Vec<bool>| -> f64 {
        let hits = tr
            .iter()
            .filter(|p| {
                let q = pixel(p);
                let (xi, yi) = (round_even(q[0]), round_even(q[1]));
                xi >= 0.0 && yi >= 0.0 && (xi as usize) < w && (yi as usize) < h && mask[yi as usize * w + xi as usize]
            })
            .count();
        hits as f64 / tr.len().max(1) as f64
    };
    if on("label") {
        found.retain(|(tr, _)| share(tr, &on_text) < 0.5 && (length(tr) >= 8.0 * char_h || share(tr, &near_text) < 0.5));
    }
    // everything drawn: where it starts and ends, and each drawn pixel's place along the axes
    let mut drawn: Vec<(Pt, Col, bool)> = Vec::new();
    let (mut dx0, mut dy0, mut dx1, mut dy1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            let c = px.class(x, y);
            if c == AXIS || c == GRID || c == CURVE || c == DASHED {
                drawn.push((oblique(x as f64, y as f64), px.colour(x, y), c == AXIS || c == GRID));
                dx0 = dx0.min(x);
                dy0 = dy0.min(y);
                dx1 = dx1.max(x);
                dy1 = dy1.max(y);
            }
        }
    }
    if !drawn.is_empty() && !found.is_empty() {
        if on("frame_side") {
            found.retain(|(tr, _)| {
                let ys: Vec<f64> = tr.iter().map(|p| pixel(p)[1]).collect();
                let (lo, hi) = (ys.iter().cloned().fold(f64::MAX, f64::min), ys.iter().cloned().fold(f64::MIN, f64::max));
                let level = hi - lo <= 2.0;
                let wide = tr[tr.len() - 1][0] - tr[0][0] >= 0.5 * (dx1 - dx0) as f64;
                !(level && wide && (lo <= dy0 as f64 + 3.0 || hi >= dy1 as f64 - 3.0))
            });
        }
        if on("drawn_line") {
            found.retain(|(tr, tcol)| {
                let mut ms: Vec<f64> = tr.iter().map(|p| p[1]).collect();
                let (lo, hi) = (ms.iter().cloned().fold(f64::MAX, f64::min), ms.iter().cloned().fold(f64::MIN, f64::max));
                if hi - lo > 3.0 {
                    return true;
                }
                let m0 = median(&mut ms);
                let (c_lo, c_hi) = (tr[0][0], tr[tr.len() - 1][0]);
                let mut cols: HashSet<i64> = HashSet::new();
                let mut ink: [Vec<f64>; 3] = [Vec::new(), Vec::new(), Vec::new()];
                for (st, col, is_line) in &drawn {
                    if (st[1] - m0).abs() <= 1.5 && (st[0] < c_lo - 2.0 || st[0] > c_hi + 2.0) {
                        cols.insert(round_even(st[0]) as i64);
                        if *is_line && off_page(col) {
                            for i in 0..3 {
                                ink[i].push(col[i]);
                            }
                        }
                    }
                }
                if (cols.len() as f64) < 0.25 * (frame[2] - frame[0]) {
                    return true;
                }
                if ink[0].is_empty() {
                    return true;
                }
                let med = [median(&mut ink[0]), median(&mut ink[1]), median(&mut ink[2])];
                let same = (0..3).map(|i| (med[i] - tcol[i]).abs()).fold(0.0, f64::max) <= 40.0;
                !same
            });
        }
    }
    if std::env::var("GS_JOINTS").is_ok() {
        // for study: every pair of pieces whose ends are close, and why they are two pieces
        for (i, (a, ca)) in found.iter().enumerate() {
            for (j, (b, cb)) in found.iter().enumerate() {
                if i == j {
                    continue;
                }
                let (e, s) = (a[a.len() - 1], b[0]);
                let (gap, dm) = (s[0] - e[0], s[1] - e[1]);
                if gap.abs() <= 40.0 && dm.abs() <= 40.0 && a.len() >= 8 && b.len() >= 8 {
                    let da = e[1] - a[a.len() - 8][1];
                    let db = b[7][1] - s[1];
                    eprintln!(
                        "   joint {}: piece {i} (len {}) -> piece {j} (len {}): gap {gap:.0} px across, {dm:.0} px up/down, last-8 rise {da:.0} then first-8 rise {db:.0}, colours {:.0} apart, end at t={:.0}",
                        scene.image, a.len(), b.len(), dist3(ca, cb), e[1]
                    );
                }
            }
        }
    }
    // how much of each track is drawn dashed: of all curve pixels in the track's columns
    let out = found
        .into_iter()
        .map(|(pts, _)| {
            let cols: HashSet<i64> = pts.iter().filter(|p| p[0].fract() == 0.0).map(|p| p[0] as i64).collect();
            let (mut n, mut d) = (0usize, 0usize);
            for (c, dash) in col_of.iter().zip(is_dashed.iter()) {
                if cols.contains(c) {
                    n += 1;
                    d += *dash as usize;
                }
            }
            Track { pts, dashed_share: if n > 0 { d as f64 / n as f64 } else { 0.0 }, ..Track::default() }
        })
        .collect();
    Some(out)
}
