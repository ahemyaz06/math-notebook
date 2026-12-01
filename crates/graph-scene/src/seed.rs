//! THE PER-CURVE NETWORK AS A SECOND READER.
//!
//! The rules trace curves column by column. A second, learned reader answers a different
//! question: "here is one point on a curve; give me the rest of THAT curve". Asked about a point
//! on every blob of curve ink, it gives the picture's curves a second time, made in a different
//! way. The two readers are about equally good and make different mistakes, so a point both of
//! them say is far more likely true (bench: pictures with a wrong point 33 -> 15 of 408).
//!
//! This file is the part around the network, in plain Rust, with no network library:
//!   * `Asker`          whoever can answer a question (the app: two ONNX files; a test: anything);
//!   * `read_picture`   the asking loop: the largest unexplained blob of curve ink is asked about
//!                      first, and an answer crosses off the ink it explains;
//!   * `path_of`        an answer read as ONE path through the asked point (best-path search);
//!   * `to_tracks`      the answers as lines the point reader takes, through the same three
//!                      sieves the traced lines pass (too narrow, too short, lying on text).
//! It follows the Python code it was written from step by step.
//!
//! How fast: one question costs the network about 50 to 90 ms on the CPU; reading its answer is a
//! best-path search of rows x 49 steps per column, a few milliseconds. A picture needs a handful
//! of questions.

use crate::scene::{Scene, Track};

/// The network answers on a grid of half the picture's size.
pub const STRIDE: f64 = 2.0;

/// The network's answer to one question.
pub struct Answer {
    /// Rows and columns of the half-size grid.
    pub hh: usize,
    pub wh: usize,
    /// One score per spot, row by row: `maps[row * wh + col]`.
    pub maps: Vec<f32>,
    /// Scores for "not a curve", curve, dashed curve, helper line.
    pub cls: [f32; 4],
}

/// Whoever can answer "which curve is this point on?".
pub trait Asker {
    /// (x, y): the point as shares (0 to 1) of the network picture's width and height.
    fn ask(&mut self, x: f64, y: f64) -> Result<Answer, String>;
}

/// How the picture sits in the network's square picture: a pixel (x, y) of the picture is at
/// ((x + 0.5) * s + dx, (y + 0.5) * s + dy) in a square of `size` pixels.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub size: f64,
    pub s: f64,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct SeedOptions {
    /// At most this many questions a picture.
    pub max_asks: usize,
    /// An answer counts when "not a curve" gets at most 1 - sure.
    pub sure: f64,
    /// The best-path search: what moving one row between neighbouring columns costs, how many
    /// rows a path may move in one step, and how strongly it is held to the asked point.
    pub jump: f64,
    pub reach: usize,
    pub pin: f64,
}

impl Default for SeedOptions {
    fn default() -> Self {
        SeedOptions { max_asks: 24, sure: 0.5, jump: 0.3, reach: 24, pin: 2.0 }
    }
}

/// numpy's and Python's rounding: a half goes to the even neighbour.
fn round_even(v: f64) -> f64 {
    v.round_ties_even()
}

/// numpy.interp: the height at `x` of the line through (xs, ys), xs rising; flat beyond its ends.
fn interp(x: f64, xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len();
    if x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    let i = xs.partition_point(|v| *v <= x); // the first point right of x
    let (a, b) = (i - 1, i);
    if xs[b] == xs[a] {
        return ys[a];
    }
    ys[a] + (ys[b] - ys[a]) * (x - xs[a]) / (xs[b] - xs[a])
}

/// One answer read as ONE path through the asked point (x0, y0 on the half-size grid).
///
/// Every column on its own would take its most likely row; with two curves in view the columns
/// then hop from one curve to the other. A curve does not hop. So of all paths through the
/// columns that pass the asked point, the one with the highest total of (log chance of its row)
/// minus `jump` for every row it moves between neighbouring columns is taken. This is the
/// classic best-path search (Viterbi): for every row of a column, remember the best total that
/// can end there and the row of the column before it came from; at the far end pick the best and
/// walk back. Returns, per column, the row (finer than whole rows) and whether the curve is in
/// that column at all (that part each column decides for itself).
pub fn path_of(a: &Answer, x0: f64, y0: f64, o: &SeedOptions) -> (Vec<f64>, Vec<bool>) {
    let (h, w) = (a.hh, a.wh);
    let mut logp = vec![0f64; h * w];
    let mut present = vec![false; w];
    for c in 0..w {
        let mut top = f64::NEG_INFINITY;
        for r in 0..h {
            top = top.max(a.maps[r * w + c] as f64);
        }
        let mut sum = 0.0;
        for r in 0..h {
            sum += (a.maps[r * w + c] as f64 - top).exp();
        }
        let all = top + sum.ln(); // the column's whole weight; above 0 means "more likely here than not"
        present[c] = all >= 0.0;
        for r in 0..h {
            logp[r * w + c] = a.maps[r * w + c] as f64 - all;
        }
    }
    let c0 = (x0.max(0.0) as usize).min(w - 1);
    let (mut first, mut last) = (c0, c0);
    for c in 0..w {
        if present[c] {
            first = first.min(c);
            last = last.max(c);
        }
    }
    let start: Vec<f64> = (0..h).map(|r| logp[r * w + c0] - o.pin * (r as f64 - y0).abs()).collect();
    let reach = o.reach as i64;
    // the best rows for `cols` (in walking order, away from the asked column), and the row at c0
    let walk = |cols: &[usize]| -> (Vec<usize>, usize) {
        let mut score = start.clone();
        let mut back: Vec<Vec<u8>> = Vec::with_capacity(cols.len());
        let mut best = vec![0f64; h];
        for &c in cols {
            let mut arg = vec![0u8; h];
            for r in 0..h {
                let (mut bv, mut bk) = (f64::NEG_INFINITY, 0i64);
                for k in 0..=2 * reach {
                    let from = r as i64 + k - reach;
                    let v = if from < 0 || from >= h as i64 { -1e9 } else { score[from as usize] } - o.jump * (k - reach).abs() as f64;
                    if v > bv {
                        bv = v;
                        bk = k;
                    }
                }
                best[r] = bv;
                arg[r] = bk as u8;
            }
            for r in 0..h {
                score[r] = best[r] + logp[r * w + c];
            }
            back.push(arg);
        }
        let mut r = 0usize;
        for i in 1..h {
            if score[i] > score[r] {
                r = i;
            }
        }
        let mut out = vec![0usize; cols.len()];
        for (i, arg) in back.iter().enumerate().rev() {
            out[i] = r;
            r = (r as i64 + arg[r] as i64 - reach).clamp(0, h as i64 - 1) as usize;
        }
        (out, r)
    };
    let right_cols: Vec<usize> = (c0 + 1..=last).collect();
    let left_cols: Vec<usize> = (first..c0).rev().collect();
    let (right, r_a) = walk(&right_cols);
    let (left, r_b) = walk(&left_cols);
    let mut path = vec![0f64; w];
    path[c0] = (r_a + r_b) as f64 / 2.0;
    for (i, &c) in right_cols.iter().enumerate() {
        path[c] = right[i] as f64;
    }
    for (i, &c) in left_cols.iter().enumerate() {
        path[c] = left[i] as f64;
    }
    let mut there = vec![false; w];
    there[first..=last].copy_from_slice(&present[first..=last]);
    // finer than whole rows: the weighted middle of the chances around the path's row
    let mut y = vec![0f64; w];
    for c in 0..w {
        let centre = round_even(path[c]);
        let (mut mass, mut sum) = (0.0, 0.0);
        for r in 0..h {
            if (r as f64 - centre).abs() <= 2.0 {
                let p = logp[r * w + c].exp();
                mass += p;
                sum += p * r as f64;
            }
        }
        y[c] = if mass > 1e-4 { sum / mass.max(1e-6) } else { path[c] };
    }
    (y, there)
}

/// The largest 8-connected blob of `on`: its pixels (x, y) row by row, and its width. Of blobs
/// of the same size the one met first, row by row, wins.
fn largest_blob(on: &[bool], w: usize, h: usize) -> Option<(Vec<(usize, usize)>, usize)> {
    let mut seen = vec![false; w * h];
    let mut best: Option<Vec<usize>> = None;
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..w * h {
        if !on[start] || seen[start] {
            continue;
        }
        let mut blob = vec![start];
        seen[start] = true;
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let j = ny as usize * w + nx as usize;
                    if on[j] && !seen[j] {
                        seen[j] = true;
                        blob.push(j);
                        stack.push(j);
                    }
                }
            }
        }
        if best.as_ref().is_none_or(|b| blob.len() > b.len()) {
            best = Some(blob);
        }
    }
    let mut blob = best?;
    blob.sort_unstable();
    let (lo, hi) = blob.iter().fold((usize::MAX, 0usize), |(lo, hi), &i| (lo.min(i % w), hi.max(i % w)));
    Some((blob.into_iter().map(|i| (i % w, i / w)).collect(), hi - lo + 1))
}

fn clear_square(on: &mut [bool], w: usize, h: usize, x: usize, y: usize, r: usize) {
    for yy in y.saturating_sub(r)..(y + r + 1).min(h) {
        for xx in x.saturating_sub(r)..(x + r + 1).min(w) {
            on[yy * w + xx] = false;
        }
    }
}

/// The asking loop: every curve of the picture as (class, points in the picture's pixels from
/// left to right). `seg` is the class map the rules used (1 curve, 2 dashed curve).
///   1. take the largest connected blob of curve ink nobody has explained yet and ask about a
///      point in its middle;
///   2. an answer explains the ink along it; "not a curve", or an answer that does not pass
///      through its own point, crosses off a small blob whole and of a large one the spot around
///      the point (a large blob can be a real curve touching something else);
///   3. of an answer only the columns not already on an earlier answer are kept;
///   4. again, until no blob of 8 pixels is left or `max_asks` questions are spent.
pub fn read_picture(asker: &mut dyn Asker, seg: &[u8], w: usize, h: usize, pl: &Placed, o: &SeedOptions) -> Result<Vec<(u8, Vec<[f64; 2]>)>, String> {
    let mut left: Vec<bool> = seg.iter().map(|c| *c == 1 || *c == 2).collect();
    let reach = (0.006 * w.max(h) as f64).max(4.0);
    let mut curves: Vec<(u8, Vec<[f64; 2]>)> = Vec::new();
    let mut known: Vec<(Vec<f64>, Vec<f64>)> = Vec::new(); // every accepted answer in full
    for _ in 0..o.max_asks {
        let Some((blob, wide)) = largest_blob(&left, w, h) else { break };
        let area = blob.len();
        if area < 8 {
            break;
        }
        // a point in the middle of the blob (the middle one by place across), at the centre of its little upright run
        let mut order: Vec<usize> = (0..area).collect();
        order.sort_by_key(|&i| blob[i].0);
        let (x0, y_first) = blob[order[area / 2]];
        let (mut a, mut b) = (y_first, y_first);
        while a > 0 && left[(a - 1) * w + x0] {
            a -= 1;
        }
        while b < h - 1 && left[(b + 1) * w + x0] {
            b += 1;
        }
        let y0 = (a + b) as f64 / 2.0;
        let (ax, ay) = ((x0 as f64 + 0.5) * pl.s + pl.dx, (y0 + 0.5) * pl.s + pl.dy);
        let ans = asker.ask(ax / pl.size, ay / pl.size)?;
        let top = ans.cls.iter().cloned().fold(f32::NEG_INFINITY, f32::max) as f64;
        let total: f64 = ans.cls.iter().map(|v| (*v as f64 - top).exp()).sum();
        let p_none = (ans.cls[0] as f64 - top).exp() / total;
        let mut class = 0u8;
        for k in 1..4 {
            if ans.cls[k] > ans.cls[class as usize] {
                class = k as u8;
            }
        }
        let (yy, there) = path_of(&ans, ax / STRIDE, ay / STRIDE, o);
        let pts: Vec<[f64; 2]> =
            (0..ans.wh).filter(|u| there[*u]).map(|u| [((u as f64 + 0.5) * STRIDE - pl.dx) / pl.s, ((yy[u] + 0.5) * STRIDE - pl.dy) / pl.s]).collect();
        let (px, py): (Vec<f64>, Vec<f64>) = pts.iter().map(|p| (p[0], p[1])).unzip();
        let mut ok = class != 0 && p_none <= 1.0 - o.sure && pts.len() >= 4;
        if ok {
            let x0f = x0 as f64;
            ok = px[0] - 2.0 * reach <= x0f && x0f <= px[px.len() - 1] + 2.0 * reach && (interp(x0f, &px, &py) - y0).abs() <= 2.0 * reach;
        }
        if !ok {
            if area < 300 || wide < 40 {
                for &(x, y) in &blob {
                    left[y * w + x] = false;
                }
            } else {
                clear_square(&mut left, w, h, x0, y0 as usize, 20);
            }
            continue;
        }
        // cross off the ink along the answer: between neighbouring columns of the answer, every row
        // from the lower to the higher of the two (a steep stretch covers many rows in one column)
        let before = left.iter().filter(|v| **v).count();
        let step = STRIDE / pl.s;
        for q in pts.windows(2) {
            let ([xa, ya], [xb, yb]) = (q[0], q[1]);
            if xb - xa > 2.5 * step {
                continue;
            }
            let c0 = xa.floor().max(0.0) as usize;
            let c1 = (xb.ceil() as usize).min(w - 1);
            let (r0, r1) = (ya.min(yb) - reach, ya.max(yb) + reach);
            let (ra, rb) = (r0.ceil().max(0.0) as usize, (r1.floor().max(-1.0) as i64).min(h as i64 - 1));
            let mut r = ra as i64;
            while r <= rb {
                for c in c0..=c1 {
                    left[r as usize * w + c] = false;
                }
                r += 1;
            }
        }
        if before - left.iter().filter(|v| **v).count() < 4 {
            clear_square(&mut left, w, h, x0, y0 as usize, 20); // it explained nothing new: do not ask here again
        }
        // what of this answer is NEW: the columns that do not already lie on an earlier answer
        let mut new = vec![true; px.len()];
        for (ox, oy) in &known {
            for i in 0..px.len() {
                if px[i] >= ox[0] && px[i] <= ox[ox.len() - 1] && (interp(px[i], ox, oy) - py[i]).abs() <= 2.5 {
                    new[i] = false;
                }
            }
        }
        let fresh = new.iter().filter(|v| **v).count();
        if fresh as f64 >= (0.3 * px.len() as f64).max(8.0) {
            curves.push((class, pts.iter().zip(&new).filter(|(_, n)| **n).map(|(p, _)| *p).collect()));
        }
        known.push((px, py));
    }
    Ok(curves)
}

/// A mask grown by a square of k x k pixels (k odd): on where any pixel within k/2 is on.
fn grow(on: &[bool], w: usize, h: usize, k: usize) -> Vec<bool> {
    let r = k / 2;
    let mut rows = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            rows[y * w + x] = (x.saturating_sub(r)..(x + r + 1).min(w)).any(|xx| on[y * w + xx]);
        }
    }
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = (y.saturating_sub(r)..(y + r + 1).min(h)).any(|yy| rows[yy * w + x]);
        }
    }
    out
}

/// The answers of `read_picture` as lines the point reader takes (places along the scene's axes).
///
/// An answer is cut where columns are missing, or where the height jumps AND no curve ink joins
/// the two points (a steep stretch of one curve also jumps from column to column; the ink between
/// says it is one curve). Each piece then passes the sieves the traced lines pass before any
/// point is read from them (trace.rs: min_span, min_length, label): narrower than 5% of the plot
/// (12 px at least), shorter than three letter heights, or lying on text, it is a label, an
/// arrowhead or a speck. Helper lines (tangents, secants) are left out: they are not the function.
pub fn to_tracks(scene: &Scene, seg: &[u8], w: usize, h: usize, answers: &[(u8, Vec<[f64; 2]>)], pl: &Placed) -> Vec<Track> {
    let (Some(o), Some(xd), Some(yd)) = (scene.origin, scene.x_dir, scene.y_dir) else { return Vec::new() };
    let det = xd[0] * yd[1] - yd[0] * xd[1];
    let along = |p: &[f64; 2]| -> [f64; 2] {
        let (dx, dy) = (p[0] - o[0], p[1] - o[1]);
        [(dx * yd[1] - yd[0] * dy) / det, (xd[0] * dy - xd[1] * dx) / det]
    };
    let curve: Vec<bool> = seg.iter().map(|c| *c == 1 || *c == 2).collect();
    let ink = grow(&curve, w, h, 5);
    let text: Vec<bool> = seg.iter().map(|c| *c == 5).collect();
    let on_text = grow(&text, w, h, 5);
    let char_h = scene.char_h.unwrap_or(10.0);
    let near_text = grow(&text, w, h, 2 * (round_even(char_h / 2.0) as usize) + 1);
    let frame = scene.frame.unwrap_or([0.0, 0.0, w as f64, h as f64]);
    let min_span = (0.05 * (frame[2] - frame[0])).max(12.0);
    let (max_gap, max_jump) = (2.5 * STRIDE / pl.s, (0.06 * w.max(h) as f64).max(20.0));
    let at = |mask: &[bool], p: &[f64; 2]| -> bool {
        let x = (round_even(p[0]).max(0.0) as usize).min(w - 1);
        let y = (round_even(p[1]).max(0.0) as usize).min(h - 1);
        mask[y * w + x]
    };
    let mut tracks = Vec::new();
    for (class, pts) in answers {
        if *class == 3 || pts.is_empty() {
            continue;
        }
        // cut into pieces
        let mut pieces: Vec<Vec<[f64; 2]>> = vec![vec![pts[0]]];
        for q in pts.windows(2) {
            let (a, b) = (q[0], q[1]);
            let mut cut = b[0] - a[0] > max_gap;
            if !cut && (b[1] - a[1]).abs() > max_jump {
                let n = (b[1] - a[1]).abs() as usize + 1;
                let on = (0..n)
                    .filter(|i| {
                        let t = if n > 1 { *i as f64 / (n - 1) as f64 } else { 0.0 };
                        at(&ink, &[a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
                    })
                    .count();
                cut = (on as f64) < 0.7 * n as f64;
            }
            if cut {
                pieces.push(Vec::new());
            }
            pieces.last_mut().unwrap().push(b);
        }
        for piece in pieces {
            if piece.len() < 4 || piece[piece.len() - 1][0] - piece[0][0] < 8.0 {
                continue;
            }
            let mut cm: Vec<[f64; 2]> = piece.iter().map(along).collect();
            cm.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap());
            let (first, last) = (cm[0][0].ceil(), cm[cm.len() - 1][0].floor());
            if last - first + 1.0 < 4.0 {
                continue;
            }
            let (cs, ms): (Vec<f64>, Vec<f64>) = cm.iter().map(|p| (p[0], p[1])).unzip();
            let n = (last - first) as usize + 1;
            let line: Vec<[f64; 2]> = (0..n).map(|i| [first + i as f64, interp(first + i as f64, &cs, &ms)]).collect();
            let length = (line[n - 1][0] - line[0][0]).hypot(line[n - 1][1] - line[0][1]);
            if line[n - 1][0] - line[0][0] < min_span || length < 3.0 * char_h {
                continue;
            }
            let share = |mask: &[bool]| piece.iter().filter(|p| at(mask, p)).count() as f64 / piece.len() as f64;
            if share(&on_text) >= 0.5 || (length < 8.0 * char_h && share(&near_text) >= 0.5) {
                continue;
            }
            tracks.push(Track { pts: line, dashed_share: if *class == 2 { 1.0 } else { 0.0 }, ..Track::default() });
        }
    }
    tracks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An "answerer" that knows one picture: two straight curves, each answered with a sharp
    /// ridge along its own line, and "not a curve" anywhere else.
    struct TwoLines {
        size: usize,
        asked: usize,
    }

    impl TwoLines {
        fn row_of(&self, which: usize, col: usize) -> f64 {
            // on the half-size grid: line 0 rises gently, line 1 is level
            if which == 0 { 20.0 + 0.25 * col as f64 } else { 80.0 }
        }
    }

    impl Asker for TwoLines {
        fn ask(&mut self, x: f64, y: f64) -> Result<Answer, String> {
            self.asked += 1;
            let n = self.size / 2;
            let (col, row) = (x * n as f64, y * n as f64);
            let which = (0..2).find(|k| (self.row_of(*k, col as usize) - row).abs() < 3.0);
            let mut maps = vec![-12f32; n * n];
            if let Some(k) = which {
                for c in 10..n - 10 {
                    let r = self.row_of(k, c);
                    for rr in 0..n {
                        let d = rr as f64 - r;
                        maps[rr * n + c] = (6.0 - 2.0 * d * d) as f32;
                    }
                }
            }
            Ok(Answer { hh: n, wh: n, maps, cls: if which.is_some() { [-4.0, 5.0, -3.0, -3.0] } else { [5.0, -4.0, -4.0, -4.0] } })
        }
    }

    fn picture(size: usize, lines: &TwoLines) -> Vec<u8> {
        // the class map: both lines drawn as curve ink (class 1), 2 pixels thick, and a short speck
        let mut seg = vec![0u8; size * size];
        for x in 20..size - 20 {
            for k in 0..2 {
                let y = (lines.row_of(k, x / 2) * 2.0 + 1.0) as usize;
                seg[y * size + x] = 1;
                seg[(y + 1) * size + x] = 1;
            }
        }
        for x in 300..312 {
            seg[380 * size + x] = 1; // a speck nowhere near a curve
        }
        seg
    }

    #[test]
    fn each_curve_is_asked_about_once_and_comes_back_whole() {
        let size = 400;
        let mut lines = TwoLines { size, asked: 0 };
        let seg = picture(size, &lines);
        let pl = Placed { size: size as f64, s: 1.0, dx: 0.0, dy: 0.0 };
        let got = read_picture(&mut lines, &seg, size, size, &pl, &SeedOptions::default()).unwrap();
        assert_eq!(got.len(), 2, "two curves, and the speck is no curve");
        assert_eq!(lines.asked, 3, "one question per curve and one for the speck");
        for (class, pts) in &got {
            assert_eq!(*class, 1);
            assert!(pts.len() > 170, "the whole line, not a part: {} columns", pts.len());
            assert!(pts[0][0] < 24.0 && pts[pts.len() - 1][0] > 376.0);
        }
        // the level line is at row 80 of the half-size grid: y = 161 in the picture
        let level = got.iter().find(|(_, p)| (p[0][1] - 161.0).abs() < 2.0).expect("the level line");
        assert!(level.1.iter().all(|p| (p[1] - 161.0).abs() < 1.0));
    }

    #[test]
    fn a_path_stays_on_its_curve_where_columns_would_hop() {
        // Two ridges; in the right half the far one is a LITTLE stronger (6.2 against 6.0), so
        // every column there, asked on its own, would take the far ridge. Over those 30 columns
        // the far ridge is worth 30 x 0.2 = 6 more, and hopping 25 rows costs 25 x 0.3 = 7.5:
        // the path stays. (A far ridge much stronger for long enough does win, as it should.)
        let n = 60;
        let mut maps = vec![-12f32; n * n];
        for c in 0..n {
            for r in 0..n {
                let near = 6.0 - 2.0 * (r as f64 - 20.0).powi(2);
                let far = if c >= 30 { 6.2 } else { 5.0 } - 2.0 * (r as f64 - 45.0).powi(2);
                maps[r * n + c] = near.max(far) as f32;
            }
        }
        let a = Answer { hh: n, wh: n, maps, cls: [0.0; 4] };
        let (y, there) = path_of(&a, 5.0, 20.0, &SeedOptions::default());
        assert!(there.iter().all(|t| *t));
        assert!(y.iter().all(|v| (v - 20.0).abs() < 0.5), "the path asked at row 20 stays at row 20");
    }
}
