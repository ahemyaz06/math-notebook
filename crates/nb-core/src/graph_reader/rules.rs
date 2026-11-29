//! Rules that turn the pixel finder's output into a graph reading: axes, scale, curves and their
//! points, in the shape of the PDF graph reader's results, with status 'estimated'.
//! A port of graph_reader/rules.py (picture reader v6). NumPy's least squares and 2x2 solves are
//! written out here; they can differ from NumPy's in the last binary place, which the outputs
//! (rounded to 2 or 4 places) do not show. compare/test_pictures.py checks it on real pictures.
use super::numbers::Label;
use super::pixels::{Mark, Seg};
use crate::pilresize::Img;
use serde_json::{Map, Value, json};
use std::collections::{BTreeSet, HashSet};

const CURVE: u8 = 1;
const DASHED: u8 = 2;
const AXIS: u8 = 3;
const GRID: u8 = 4;
const TEXT: u8 = 5;
const REFLINE: u8 = 7;

type V2 = [f64; 2];

// ---------------------------------------------------------------- NumPy's ways

/// numpy's pairwise sum (add.reduce on a contiguous float64 array).
fn np_sum(a: &[f64]) -> f64 {
    let n = a.len();
    if n < 8 {
        let mut r = 0.0;
        for v in a {
            r += v;
        }
        return r;
    }
    if n <= 128 {
        let mut r = [a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]];
        let full = n - n % 8;
        let mut i = 8;
        while i < full {
            for j in 0..8 {
                r[j] += a[i + j];
            }
            i += 8;
        }
        let mut res = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        for v in &a[full..] {
            res += v;
        }
        return res;
    }
    let mut n2 = n / 2;
    n2 -= n2 % 8;
    np_sum(&a[..n2]) + np_sum(&a[n2..])
}
fn np_mean(a: &[f64]) -> f64 {
    np_sum(a) / a.len() as f64
}
fn median(v: &[f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}
/// Python's round(v, places).
fn round_to(v: f64, places: usize) -> f64 {
    format!("{v:.places$}").parse().unwrap_or(v)
}
/// round(x, places) of a NumPy number: NumPy multiplies, rounds to a whole number (ties to
/// even) and divides back, which is not always the correctly rounded decimal (-269.815, stored a
/// hair above, gives -269.82; Python's own round gives -269.81).
fn np_round(v: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (v * f).round_ties_even() / f
}
fn rnd(v: f64) -> f64 {
    v.round_ties_even()
}
/// value = a * x + b by least squares (np.polyfit(x, v, 1)).
fn polyfit1(x: &[f64], y: &[f64]) -> (f64, f64) {
    let (mx, my) = (np_mean(x), np_mean(y));
    let sxx: f64 = x.iter().map(|v| (v - mx) * (v - mx)).sum();
    let sxy: f64 = x.iter().zip(y).map(|(a, b)| (a - mx) * (b - my)).sum();
    let a = sxy / sxx;
    (a, my - a * mx)
}
/// np.linalg.solve for 2x2: LU with partial pivoting, as LAPACK does it.
fn solve2(m: [[f64; 2]; 2], b: V2) -> V2 {
    let (mut a, mut b) = (m, b);
    if a[1][0].abs() > a[0][0].abs() {
        a.swap(0, 1);
        b.swap(0, 1);
    }
    let l = a[1][0] * (1.0 / a[0][0]);
    let u11 = a[1][1] - l * a[0][1];
    let y1 = b[1] - l * b[0];
    let x1 = y1 / u11;
    let x0 = (b[0] - x1 * a[0][1]) / a[0][0];
    [x0, x1]
}
fn dist(a: V2, b: V2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn norm3(a: &[f64; 3], b: &[f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

// ---------------------------------------------------------------- axes

#[derive(Clone, Copy, Debug)]
pub struct Axes {
    x_dir: V2,
    x_normal: V2,
    x_off: f64,
    y_dir: V2,
    y_normal: V2,
    y_off: f64,
}

fn best_line(pts: &[V2], horizontal: bool, max_deg: f64) -> Option<(V2, V2, f64, i64)> {
    if pts.len() < 10 {
        return None;
    }
    let steps = ((max_deg + 1e-9 + max_deg) / 0.25).ceil() as usize;
    let mut best: Option<(V2, V2, f64, i64)> = None;
    for i in 0..steps {
        let deg = -max_deg + i as f64 * 0.25;
        let a = deg * (std::f64::consts::PI / 180.0);
        let d = if horizontal { [a.cos(), a.sin()] } else { [-a.sin(), a.cos()] };
        let n = [-d[1], d[0]];
        let proj: Vec<f64> = pts.iter().map(|p| p[0] * n[0] + p[1] * n[1]).collect();
        let lo = proj.iter().cloned().fold(f64::INFINITY, f64::min).floor();
        let idx: Vec<usize> = proj.iter().map(|p| (p - lo) as usize).collect();
        let mut hist = vec![0i64; idx.iter().max().unwrap() + 1];
        for &k in &idx {
            hist[k] += 1;
        }
        // np.convolve(hist, ones(3), 'same')
        let band: Vec<i64> = if hist.len() >= 3 {
            (0..hist.len()).map(|k| (if k > 0 { hist[k - 1] } else { 0 }) + hist[k] + hist.get(k + 1).copied().unwrap_or(0)).collect()
        } else if hist.len() == 2 {
            vec![hist[0], hist[0] + hist[1], hist[0] + hist[1]]
        } else {
            vec![hist[0]; 3]
        };
        let mut k = 0;
        for j in 1..band.len() {
            if band[j] > band[k] {
                k = j;
            }
        }
        if best.is_none_or(|b| band[k] > b.3) {
            let centre = lo + k as f64 + 0.5;
            let sel: Vec<f64> = proj.iter().copied().filter(|p| (p - centre).abs() <= 2.0).collect();
            best = Some((d, n, median(&sel), band[k]));
        }
    }
    best
}

fn class_points(seg: &Seg, classes: &[u8]) -> (Vec<usize>, Vec<usize>) {
    let (mut ys, mut xs) = (vec![], vec![]);
    for y in 0..seg.h {
        for x in 0..seg.w {
            if classes.contains(&seg.at(x, y)) {
                ys.push(y);
                xs.push(x);
            }
        }
    }
    (ys, xs)
}

pub fn find_axes(seg: &Seg) -> Option<Axes> {
    let (ys, xs) = class_points(seg, &[AXIS]);
    let pts: Vec<V2> = xs.iter().zip(&ys).map(|(&x, &y)| [x as f64, y as f64]).collect();
    if pts.len() < 20 {
        return None;
    }
    let hx = best_line(&pts, true, 6.0)?;
    let vy = best_line(&pts, false, 6.0)?;
    if hx.3 < 15 || vy.3 < 15 {
        return None;
    }
    Some(Axes { x_dir: hx.0, x_normal: hx.1, x_off: hx.2, y_dir: vy.0, y_normal: vy.1, y_off: vy.2 })
}

fn coloured_axes(seg: &Seg) -> Option<Seg> {
    let (ys, xs) = class_points(seg, &[CURVE, DASHED]);
    if xs.len() < 50 {
        return None;
    }
    let pts: Vec<V2> = xs.iter().zip(&ys).map(|(&x, &y)| [x as f64, y as f64]).collect();
    let mut lines = vec![];
    for (horizontal, length) in [(true, seg.w), (false, seg.h)] {
        let (d, n, off, _) = best_line(&pts, horizontal, 2.0)?;
        let along: Vec<i64> = pts.iter().filter(|p| (p[0] * n[0] + p[1] * n[1] - off).abs() <= 4.0).map(|p| rnd(p[0] * d[0] + p[1] * d[1]) as i64).collect();
        if along.is_empty() {
            return None;
        }
        let (lo, hi) = (*along.iter().min().unwrap(), *along.iter().max().unwrap());
        let unique: BTreeSet<i64> = along.iter().copied().collect();
        let cover = unique.len() as f64 / (hi - lo + 1).max(1) as f64;
        if ((hi - lo) as f64) < 0.5 * length as f64 || cover < 0.85 {
            return None;
        }
        lines.push((lo, hi, d, n, off));
    }
    let corner = solve2([lines[0].3, lines[1].3], [lines[0].4, lines[1].4]);
    for &(lo, hi, d, _, _) in &lines {
        let p = corner[0] * d[0] + corner[1] * d[1];
        if !(lo as f64 - 15.0 <= p && p <= hi as f64 + 15.0) {
            return None;
        }
    }
    let mut out = seg.clone();
    for &(_, _, _, n, off) in &lines {
        for (i, p) in pts.iter().enumerate() {
            if (p[0] * n[0] + p[1] * n[1] - off).abs() <= 9.0 {
                out.cls[ys[i] * seg.w + xs[i]] = AXIS;
            }
        }
    }
    Some(out)
}

fn origin(ax: &Axes) -> V2 {
    solve2([ax.x_normal, ax.y_normal], [ax.x_off, ax.y_off])
}

fn oblique(ax: &Axes, p: V2) -> V2 {
    let o = origin(ax);
    solve2([[ax.x_dir[0], ax.y_dir[0]], [ax.x_dir[1], ax.y_dir[1]]], [p[0] - o[0], p[1] - o[1]])
}

fn at(ax: &Axes, o: V2, c: f64, m: f64) -> V2 {
    [o[0] + c * ax.x_dir[0] + m * ax.y_dir[0], o[1] + c * ax.x_dir[1] + m * ax.y_dir[1]]
}

// ---------------------------------------------------------------- scale

#[derive(Clone, Debug)]
pub struct Line {
    a: f64,
    b: f64,
    used: usize,
    how: String,
    step: Option<f64>,
}

#[derive(Clone, Debug)]
struct Scale {
    x: Line,
    y: Line,
}

fn label_centre(l: &Label) -> V2 {
    [(l.bx[0] + l.bx[2]) as f64 / 2.0, (l.bx[1] + l.bx[3]) as f64 / 2.0]
}

/// assign_labels: (label index, place along and across the axes) of the x row and the y column.
fn assign_labels(ax: &Axes, labels: &[Label], crossing: bool) -> (Vec<(usize, V2)>, Vec<(usize, V2)>) {
    let tol = 7.0;
    let pts: Vec<(usize, V2)> = labels.iter().enumerate().map(|(i, l)| (i, oblique(ax, label_centre(l)))).collect();
    let pts_y: Vec<(usize, V2)> = pts.iter().map(|&(i, st)| {
        let b = labels[i].bx;
        let cy = (b[1] + b[3]) as f64 / 2.0;
        let edges = [oblique(ax, [b[0] as f64, cy]), oblique(ax, [b[2] as f64, cy])];
        let near = if edges[1][0].abs() < edges[0][0].abs() { edges[1] } else { edges[0] };
        (i, [near[0], st[1]])
    }).collect();
    let steady_run = |group: &[(usize, V2)]| -> Vec<(usize, V2)> {
        let vals: Vec<f64> = group.iter().map(|g| labels[g.0].value).collect();
        let mut best_run: Vec<(usize, V2)> = vec![];
        for sign in [1.0, -1.0] {
            let n = vals.len();
            let (mut length, mut prev) = (vec![1usize; n], vec![-1i64; n]);
            for i in 0..n {
                for j in 0..i {
                    if sign * (vals[i] - vals[j]) > 0.0 && length[j] + 1 > length[i] {
                        length[i] = length[j] + 1;
                        prev[i] = j as i64;
                    }
                }
            }
            if n > 0 {
                let mut k = 0;
                for i in 1..n {
                    if length[i] > length[k] {
                        k = i;
                    }
                }
                let mut run = vec![];
                let mut kk = k as i64;
                while kk != -1 {
                    run.push(group[kk as usize]);
                    kk = prev[kk as usize];
                }
                if run.len() > best_run.len() {
                    run.reverse();
                    best_run = run;
                }
            }
        }
        best_run
    };
    let beside = |i: usize, st: V2, across: usize| {
        let b = labels[i].bx;
        let (w, h) = ((b[2] - b[0] + 1) as f64, (b[3] - b[1] + 1) as f64);
        let own = if across == 1 { h / 2.0 } else { w / 2.0 };
        st[across].abs() <= own + 1.5 * h + 8.0
    };
    let best = |along: usize, across: usize, wide: bool| -> Vec<(usize, V2)> {
        let src = if along == 1 { &pts_y } else { &pts };
        let near: Vec<(usize, V2)> = if crossing && !wide { src.iter().copied().filter(|&(i, st)| beside(i, st, across)).collect() } else { src.clone() };
        let (mut top, mut top_dist): (Vec<(usize, V2)>, f64) = (vec![], 0.0);
        for &(_, rf) in &near {
            let mut group: Vec<(usize, V2)> = near.iter().copied().filter(|g| (g.1[across] - rf[across]).abs() <= tol).collect();
            group.sort_by(|a, b| a.1[along].partial_cmp(&b.1[along]).unwrap());
            let run = steady_run(&group);
            let d = if run.is_empty() { 0.0 } else { np_mean(&run.iter().map(|g| g.1[across].abs()).collect::<Vec<_>>()) };
            if run.len() >= 2 && (run.len() > top.len() || (run.len() == top.len() && d < top_dist)) {
                top = run;
                top_dist = d;
            }
        }
        top
    };
    let single = |along: usize, across: usize, taken: &[(usize, V2)]| -> Vec<(usize, V2)> {
        let src = if along == 1 { &pts_y } else { &pts };
        let near: Vec<(usize, V2)> = src.iter().copied().filter(|&(i, st)| beside(i, st, across) && st[across].abs() < st[along].abs() && !taken.iter().any(|t| t.0 == i)).collect();
        let mut out: Option<(usize, V2)> = None;
        for g in near {
            if out.is_none_or(|o| g.1[across].abs() < o.1[across].abs()) {
                out = Some(g);
            }
        }
        out.into_iter().collect()
    };
    let (mut x, mut y) = (best(0, 1, false), best(1, 0, false));
    if x.is_empty() {
        let wide = best(0, 1, true);
        x = if wide.len() >= 3 { wide } else {
            let s = single(0, 1, &y);
            if s.is_empty() { wide } else { s }
        };
    }
    if y.is_empty() {
        let wide = best(1, 0, true);
        y = if wide.len() >= 3 { wide } else {
            let s = single(1, 0, &x);
            if s.is_empty() { wide } else { s }
        };
    }
    (x, y)
}

fn dedup_sorted(pairs: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = pairs.iter().map(|&(p, v)| (np_round(p, 2) + 0.0, v)).collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.partial_cmp(&b.1).unwrap()));
    v.dedup();
    v
}

fn robust_line(pairs: &[(f64, f64)]) -> Option<Line> {
    let pairs = dedup_sorted(pairs);
    if pairs.len() < 2 {
        return None;
    }
    let step_px = pairs.windows(2).map(|w| (w[1].0 - w[0].0).abs()).filter(|d| *d > 2.0).fold(None, |m: Option<f64>, d| Some(m.map_or(d, |m| m.min(d)))).unwrap_or(10.0);
    let tol = 1.5f64.max((0.12 * step_px).min(5.0));
    let mut best: Option<(Vec<(f64, f64)>, f64)> = None;
    for i in 0..pairs.len() {
        for j in i + 1..pairs.len() {
            let ((p1, v1), (p2, v2)) = (pairs[i], pairs[j]);
            if (p2 - p1).abs() < 4.0 || v1 == v2 {
                continue;
            }
            let a = (v2 - v1) / (p2 - p1);
            let b = v1 - a * p1;
            let inl: Vec<(f64, f64)> = pairs.iter().copied().filter(|&(p, v)| ((v - b) / a - p).abs() <= tol).collect();
            let mut miss = 0.0;
            for &(p, v) in &inl {
                miss += ((v - b) / a - p).abs();
            }
            if best.as_ref().is_none_or(|(bi, bm)| inl.len() > bi.len() || (inl.len() == bi.len() && miss < *bm)) {
                best = Some((inl, miss));
            }
        }
    }
    let (best, _) = best?;
    if best.len() < 3 {
        return None;
    }
    let (p, v): (Vec<f64>, Vec<f64>) = best.iter().copied().unzip();
    let (a, b) = polyfit1(&p, &v);
    Some(Line { a, b, used: best.len(), how: String::new(), step: None })
}

fn multiples_of_step(line: &Line, pairs: &[(f64, f64)]) -> bool {
    let (a, b) = (line.a, line.b);
    if a == 0.0 {
        return false;
    }
    let mut vals: Vec<f64> = pairs.iter().filter(|&&(p, v)| ((v - b) / a - p).abs() <= 6.0).map(|&(_, v)| v).collect();
    vals.sort_by(|x, y| x.partial_cmp(y).unwrap());
    vals.dedup();
    let misfits = |step: f64| vals.iter().filter(|&&v| {
        let k = v / step;
        let frac = (k - rnd(k)).abs();
        frac > 0.02 && (frac - 0.5).abs() > 0.02
    }).count();
    let gaps: Vec<f64> = {
        let mut g: Vec<f64> = vals.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 1e-12).collect();
        g.sort_by(|x, y| x.partial_cmp(y).unwrap());
        g
    };
    let step = line.step.or_else(|| {
        let mut best: Option<(usize, f64)> = None;
        for &g in &gaps {
            let k = (misfits(g), g);
            if best.is_none_or(|b| k.0 < b.0 || (k.0 == b.0 && k.1 < b.1)) {
                best = Some(k);
            }
        }
        best.map(|b| b.1)
    });
    let Some(step) = step.filter(|s| *s != 0.0) else { return true };
    let bad = misfits(step);
    bad == 0 || (vals.len() >= 5 && bad as f64 <= 0.2 * vals.len() as f64)
}

fn nice(step: f64) -> bool {
    if !(step > 0.0) {
        return false;
    }
    let m = step / 10f64.powf(step.log10().floor());
    if [1.0, 2.0, 2.5, 5.0, 10.0].iter().any(|n| (m - n).abs() < 0.02 * n) {
        return true;
    }
    let k = step / std::f64::consts::PI;
    [1.0 / 12.0, 1.0 / 6.0, 1.0 / 4.0, 1.0 / 3.0, 1.0 / 2.0, 1.0, 2.0].iter().any(|n| (k - n).abs() < 0.01 * n)
}

fn tick_spacing(pos: &[f64]) -> Option<f64> {
    let mut merged: Vec<f64> = vec![];
    for &p in pos {
        if merged.last().is_none_or(|l| p - l > 2.0) {
            merged.push(p);
        }
    }
    if merged.len() < 3 {
        return None;
    }
    let d: Vec<f64> = merged.windows(2).map(|w| w[1] - w[0]).collect();
    let step = median(&d);
    if step < 4.0 {
        return None;
    }
    let k: Vec<f64> = d.iter().map(|v| v / step).collect();
    let good: Vec<bool> = k.iter().map(|v| (v - rnd(*v)).abs() < 0.15).collect();
    let good_share = good.iter().filter(|g| **g).count() as f64 / good.len() as f64;
    if !(good_share >= 0.75 && k.iter().filter(|v| rnd(**v) == 1.0).count() >= 2) {
        return None;
    }
    let mut idx = vec![0.0];
    for v in &k {
        idx.push(idx.last().unwrap() + rnd(*v));
    }
    let keep: Vec<bool> = std::iter::once(true).chain(good.iter().copied()).collect();
    let (xs, ys): (Vec<f64>, Vec<f64>) = idx.iter().zip(&merged).zip(&keep).filter(|(_, k)| **k).map(|((i, m), _)| (*i, *m)).unzip();
    Some(polyfit1(&xs, &ys).0)
}

fn two_with_ticks(pairs: &[(f64, f64)], tick_pos: &[f64], crossing: bool) -> Option<Line> {
    let Some(step_px) = tick_spacing(tick_pos) else {
        return if crossing { numbers_and_origin(pairs) } else { None };
    };
    let mut pts = dedup_sorted(pairs);
    if crossing && !pts.iter().any(|(p, _)| p.abs() < 3.0) {
        pts.push((0.0, 0.0));
    }
    let mut best: Option<(Vec<(f64, f64)>, Vec<(f64, f64)>, f64)> = None;
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            let ((p1, v1), (p2, v2)) = (pts[i], pts[j]);
            if ((p1, v1) == (0.0, 0.0) && (p2, v2) == (0.0, 0.0)) || v1 == v2 {
                continue;
            }
            let k = (p2 - p1).abs() / step_px;
            if k < 0.85 || (k - rnd(k)).abs() > 0.15 {
                continue;
            }
            let per_tick = (v2 - v1).abs() / rnd(k);
            if !nice(per_tick) {
                continue;
            }
            let a = (v2 - v1) / (p2 - p1);
            let b = v1 - a * p1;
            if crossing && b.abs() > 0.2 * per_tick {
                continue;
            }
            let on_tick = |p: f64| tick_pos.iter().map(|t| (p - t).abs()).fold(99.0, f64::min) < 0.2 * step_px || p.abs() < 3.0;
            if !(on_tick(p1) && on_tick(p2)) {
                continue;
            }
            let inl: Vec<(f64, f64)> = pts.iter().copied().filter(|&(p, v)| ((v - b) / a - p).abs() <= 1.5f64.max(0.2 * step_px)).collect();
            let real: Vec<(f64, f64)> = inl.iter().copied().filter(|q| *q != (0.0, 0.0) || pairs.iter().any(|(pp, _)| pp.abs() < 3.0)).collect();
            if real.is_empty() {
                continue;
            }
            if best.as_ref().is_none_or(|b| inl.len() > b.0.len()) {
                best = Some((inl, real, per_tick));
            }
        }
    }
    let (inl, real, per_tick) = best?;
    let (p, v): (Vec<f64>, Vec<f64>) = inl.iter().copied().unzip();
    let a = (per_tick / step_px).copysign(polyfit1(&p, &v).0);
    let b = np_mean(&p.iter().zip(&v).map(|(pp, vv)| vv - a * pp).collect::<Vec<_>>());
    let how = format!("{} number{}, tick marks{}", real.len(), if real.len() != 1 { "s" } else { "" }, if crossing { " and the axes crossing at 0" } else { "" });
    Some(Line { a, b, used: real.len(), how, step: Some(per_tick) })
}

fn numbers_and_origin(pairs: &[(f64, f64)]) -> Option<Line> {
    let pts: Vec<(f64, f64)> = dedup_sorted(&pairs.iter().copied().filter(|&(p, v)| p.abs() >= 3.0 && v != 0.0).collect::<Vec<_>>());
    if pts.len() < 2 {
        return None;
    }
    let a = np_sum(&pts.iter().map(|(p, v)| p * v).collect::<Vec<_>>()) / np_sum(&pts.iter().map(|(p, _)| p * p).collect::<Vec<_>>());
    if pts.iter().any(|(p, v)| (v / a - p).abs() > 3.0) {
        return None;
    }
    let step = pts.iter().map(|(_, v)| v.abs()).fold(f64::INFINITY, f64::min);
    if !nice(step) || pts.iter().any(|(_, v)| (v.abs() / step - rnd(v.abs() / step)).abs() > 0.01) {
        return None;
    }
    Some(Line { a, b: 0.0, used: pts.len(), how: format!("{} numbers and the axes crossing at 0", pts.len()), step: Some(step) })
}

fn fit_scale(ax: &Axes, labels: &[Label], ticks: &[&Mark], crossing: bool) -> Option<Scale> {
    let max_px = 6.0;
    let tick_st: Vec<V2> = ticks.iter().map(|m| oblique(ax, [m.x, m.y])).collect();
    let (rx, ry) = assign_labels(ax, labels, crossing);
    let mut out: Vec<Option<Line>> = vec![];
    for (axis, rows) in [(0usize, &rx), (1usize, &ry)] {
        let (along, across) = if axis == 0 { (0, 1) } else { (1, 0) };
        let mut pairs = vec![];
        for &(i, st) in rows {
            let mut pos = st[along];
            let mut near: Option<(f64, V2)> = None;
            for ts in &tick_st {
                if (ts[along] - st[along]).abs() < max_px * 2.0 && (ts[across] - st[across]).abs() < 40.0 {
                    let k = (ts[along] - st[along]).abs() + 0.1 * (ts[across] - st[across]).abs();
                    if near.is_none_or(|n| k < n.0) {
                        near = Some((k, *ts));
                    }
                }
            }
            if let Some((_, ts)) = near {
                pos = ts[along];
            }
            pairs.push((pos, labels[i].value));
        }
        let mut line = robust_line(&pairs).map(|mut l| {
            l.how = "three or more numbers".into();
            l
        });
        if line.is_none() {
            let mut on_axis: Vec<f64> = tick_st.iter().filter(|ts| ts[across].abs() < 12.0).map(|ts| ts[along]).collect();
            on_axis.sort_by(|a, b| a.partial_cmp(b).unwrap());
            line = two_with_ticks(&pairs, &on_axis, crossing);
        }
        if line.as_ref().is_some_and(|l| !multiples_of_step(l, &pairs)) {
            line = None;
        }
        out.push(line);
    }
    let y = out.pop()??;
    let x = out.pop()??;
    Some(Scale { x, y })
}

fn to_graph(ax: &Axes, sc: &Scale, p: V2) -> V2 {
    let st = oblique(ax, p);
    [sc.x.a * st[0] + sc.x.b, sc.y.a * st[1] + sc.y.b]
}

// ---------------------------------------------------------------- curves

type Pts = Vec<(f64, f64)>;

struct Track {
    pts: Pts,
    colour: [f64; 3],
    tall: HashSet<i64>,
}

fn tracks(s: &[f64], t: &[f64], col: &[[f64; 3]]) -> Vec<(Pts, [f64; 3])> {
    let (max_gap, min_len, max_colour) = (14.0, 8.0, 70.0);
    let si: Vec<i64> = s.iter().map(|v| rnd(*v) as i64).collect();
    let mut order: Vec<usize> = (0..si.len()).collect();
    order.sort_by(|&a, &b| si[a].cmp(&si[b]).then(t[a].partial_cmp(&t[b]).unwrap()));
    // each column's pieces: (mean, min, max, colour)
    let mut cols: Vec<(i64, Vec<(f64, f64, f64, [f64; 3])>)> = vec![];
    let mut i = 0;
    while i < order.len() {
        let c = si[order[i]];
        let mut j = i;
        while j < order.len() && si[order[j]] == c {
            j += 1;
        }
        let idx = &order[i..j];
        let mut pieces = vec![];
        let mut start = 0;
        for k in 1..=idx.len() {
            if k == idx.len() || t[idx[k]] - t[idx[k - 1]] > 2.5 {
                let g: Vec<f64> = idx[start..k].iter().map(|&n| t[n]).collect();
                let mut best = idx[start];
                let mut best_ink = f64::NEG_INFINITY;
                for &n in &idx[start..k] {
                    let ink = 255.0 * 3.0 - (col[n][0] + col[n][1] + col[n][2]);
                    if ink > best_ink {
                        best_ink = ink;
                        best = n;
                    }
                }
                pieces.push((np_mean(&g), g.iter().cloned().fold(f64::INFINITY, f64::min), g.iter().cloned().fold(f64::NEG_INFINITY, f64::max), col[best]));
                start = k;
            }
        }
        cols.push((c, pieces));
        i = j;
    }
    let mut live: Vec<Track> = vec![];
    let mut done: Vec<Track> = vec![];
    for (c, pieces) in &cols {
        let cf = *c as f64;
        let mut claims: Vec<(f64, usize, usize)> = vec![];
        for (n, tr) in live.iter().enumerate() {
            let pts = &tr.pts;
            let (last_c, last_t) = *pts.last().unwrap();
            if cf - last_c > max_gap {
                continue;
            }
            let k3 = if pts.len() >= 4 { pts[pts.len() - 4] } else { pts[0] };
            let slope = (last_t - k3.1) / 1f64.max(last_c - k3.0);
            let guess = last_t + slope * (cf - last_c);
            for (k, (m, lo, hi, pc)) in pieces.iter().enumerate() {
                let near = (lo - 3.0 <= guess && guess <= hi + 3.0) || (m - guess).abs() <= 4.0 + 1.5 * slope.abs() * (cf - last_c);
                let dc = norm3(pc, &tr.colour);
                if near && dc <= max_colour {
                    claims.push(((m - guess).abs() + 0.05 * dc, n, k));
                }
            }
        }
        claims.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let (mut taken_t, mut taken_k) = (HashSet::new(), HashSet::new());
        for (_, n, k) in claims {
            if taken_t.contains(&n) || taken_k.contains(&k) {
                continue;
            }
            taken_t.insert(n);
            taken_k.insert(k);
            let (m, lo, hi, pc) = pieces[k];
            let tr = &mut live[n];
            tr.pts.push((cf, m));
            if hi - lo > 6.0 {
                tr.tall.insert(*c);
            }
            tr.colour = [0.9 * tr.colour[0] + 0.1 * pc[0], 0.9 * tr.colour[1] + 0.1 * pc[1], 0.9 * tr.colour[2] + 0.1 * pc[2]];
        }
        let mut still = vec![];
        for tr in live.drain(..) {
            if cf - tr.pts.last().unwrap().0 > max_gap {
                done.push(tr);
            } else {
                still.push(tr);
            }
        }
        for (k, (m, _, _, pc)) in pieces.iter().enumerate() {
            if !taken_k.contains(&k) {
                still.push(Track { pts: vec![(cf, *m)], colour: *pc, tall: HashSet::new() });
            }
        }
        live = still;
    }
    done.extend(live);
    done.into_iter().filter(|tr| tr.pts.last().unwrap().0 - tr.pts[0].0 + 1.0 >= min_len).map(|tr| (trim_hooks(tr.pts, &tr.tall), tr.colour)).collect()
}

fn trim_hooks(pts: Pts, tall: &HashSet<i64>) -> Pts {
    let mut pts = pts;
    for _ in 0..2 {
        pts.reverse();
        while pts.len() > 10 && is_tall(tall, pts[pts.len() - 1].0) {
            let n = pts.len();
            let trend = pts[n - 2].1 - pts[n - 6].1;
            let step = pts[n - 1].1 - pts[n - 2].1;
            if step * trend < 0.0 || (trend.abs() < 1.0 && step.abs() > 3.0) {
                pts.pop();
            } else {
                break;
            }
        }
    }
    pts
}
fn is_tall(tall: &HashSet<i64>, c: f64) -> bool {
    c.fract() == 0.0 && tall.contains(&(c as i64))
}

fn outside(pts: &[(f64, f64)], dots: &[V2], r: f64) -> Pts {
    if dots.is_empty() {
        return pts.to_vec();
    }
    let under = |p: &(f64, f64)| dots.iter().any(|d| (p.0 - d[0]).abs() <= r && (p.1 - d[1]).abs() <= r);
    let (mut i, mut j) = (0, pts.len());
    while i < j && under(&pts[i]) {
        i += 1;
    }
    while j > i && under(&pts[j - 1]) {
        j -= 1;
    }
    if j - i >= 6 { pts[i..j].to_vec() } else { pts.to_vec() }
}

fn mix(a: &[f64; 3], na: usize, b: &[f64; 3], nb: usize) -> [f64; 3] {
    let (na, nb) = (na as f64, nb as f64);
    [(na * a[0] + nb * b[0]) / (na + nb), (na * a[1] + nb * b[1]) / (na + nb), (na * a[2] + nb * b[2]) / (na + nb)]
}

fn join(tracks: Vec<(Pts, [f64; 3])>, max_gap: f64, dots: &[V2], dot_r: f64) -> Vec<(Pts, [f64; 3])> {
    let max_colour = 80.0;
    let mut tracks = tracks;
    tracks.sort_by(|a, b| a.0[0].0.partial_cmp(&b.0[0].0).unwrap());
    let aims = |pts: &[(f64, f64)], d: V2, back: bool| -> bool {
        let src: Pts = if back { pts.iter().rev().copied().collect() } else { pts.to_vec() };
        let q = outside(&src, &[d], dot_r);
        if q.len() < 6 || dist([q[q.len() - 1].0, q[q.len() - 1].1], d) > 1.5 * dot_r {
            return false;
        }
        let ((c1, t1), (c2, t2)) = (q[q.len() - 6], q[q.len() - 1]);
        if (c2 - c1).abs() < 1.0 || (d[0] - c2) * (c2 - c1) < 0.0 {
            return false;
        }
        let guess = t2 + (t2 - t1) / (c2 - c1) * (d[0] - c2);
        (guess - d[1]).abs() <= 3f64.max(0.5 * dot_r)
    };
    let mut changed = true;
    while changed {
        changed = false;
        let mut best: Option<(f64, usize, usize, Option<V2>)> = None;
        for i in 0..tracks.len() {
            let (a, ca) = (&tracks[i].0, &tracks[i].1);
            let (end_c, end_t) = *a.last().unwrap();
            let k = if a.len() >= 6 { a[a.len() - 6] } else { a[0] };
            let slope = (end_t - k.1) / 1f64.max(end_c - k.0);
            for j in 0..tracks.len() {
                if j == i {
                    continue;
                }
                let (b, cb) = (&tracks[j].0, &tracks[j].1);
                if norm3(ca, cb) > max_colour {
                    continue;
                }
                let gap = b[0].0 - end_c;
                let via = dots.iter().copied().find(|d| {
                    end_c - 2.0 * dot_r < d[0] && d[0] < b[0].0 + 2.0 * dot_r && b.last().unwrap().0 > d[0] + dot_r && aims(a, *d, false) && aims(b, *d, true)
                });
                if let Some(v) = via {
                    let score = 0.2 * gap.max(0.0);
                    if best.as_ref().is_none_or(|bb| score < bb.0) {
                        best = Some((score, i, j, Some(v)));
                    }
                    continue;
                }
                if !(-8.0 < gap && gap <= max_gap) || b.last().unwrap().0 <= end_c + 2.0 {
                    continue;
                }
                let bb: Pts = if gap <= 0.0 { b.iter().copied().filter(|p| p.0 > end_c).collect() } else { b.clone() };
                let k2 = if bb.len() >= 6 { bb[5] } else { bb[bb.len() - 1] };
                let slope_b = (k2.1 - bb[0].1) / 1f64.max(k2.0 - bb[0].0);
                let g_ = bb[0].0 - end_c;
                let miss = (end_t + slope * g_ - bb[0].1).abs();
                if miss > 3.0 + 0.25 * g_ * 1f64.max(slope.abs()) || (slope - slope_b).abs() > 0.5 + 0.5 * slope.abs() {
                    continue;
                }
                let score = miss + 0.2 * gap;
                if best.as_ref().is_none_or(|bb| score < bb.0) {
                    best = Some((score, i, j, None));
                }
            }
        }
        if let Some((_, i, j, via)) = best {
            let (mut a, ca) = tracks[i].clone();
            let (mut b, cb) = tracks[j].clone();
            if let Some(v) = via {
                let ar: Pts = a.iter().rev().copied().collect();
                a = outside(&ar, &[v], dot_r).into_iter().rev().collect();
                b = outside(&b, &[v], dot_r);
                a = a.into_iter().filter(|p| p.0 < v[0]).collect();
                a.push((v[0], v[1]));
            }
            let last = a.last().unwrap().0;
            let b: Pts = b.into_iter().filter(|p| p.0 > last).collect();
            let colour = mix(&ca, a.len(), &cb, b.len());
            a.extend(b);
            tracks[i] = (a, colour);
            tracks.remove(j);
            tracks.sort_by(|x, y| x.0[0].0.partial_cmp(&y.0[0].0).unwrap());
            changed = true;
        }
    }
    tracks
}

fn join_turns(tracks: Vec<(Pts, [f64; 3])>, max_gap: f64) -> Vec<(Pts, [f64; 3])> {
    let max_colour = 80.0;
    let mut tracks = tracks;
    tracks.sort_by(|a, b| a.0[0].0.partial_cmp(&b.0[0].0).unwrap());
    let mut i = 0;
    while i < tracks.len() {
        let mut joined = false;
        for j in i + 1..tracks.len() {
            let (a, ca) = (&tracks[i].0, tracks[i].1);
            let (b, cb) = (&tracks[j].0, tracks[j].1);
            let gap = b[0].0 - a.last().unwrap().0;
            if !(2.0 < gap && gap <= max_gap) || a.len() < 8 || b.len() < 8 {
                continue;
            }
            if norm3(&ca, &cb) > max_colour {
                continue;
            }
            let da = a[a.len() - 1].1 - a[a.len() - 8].1;
            let db = b[7].1 - b[0].1;
            let level = (a.last().unwrap().1 - b[0].1).abs() <= 3.0 + 0.15 * gap;
            if level && da.abs() >= 2.0 && db.abs() >= 2.0 && da.signum() == -db.signum() {
                let mid_c = (a.last().unwrap().0 + b[0].0) / 2.0;
                let mid_t = if da < 0.0 { a.last().unwrap().1.min(b[0].1) } else { a.last().unwrap().1.max(b[0].1) };
                let colour = mix(&ca, a.len(), &cb, b.len());
                let mut pts = a.clone();
                pts.push((mid_c, mid_t));
                pts.extend(b.iter().copied());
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

/// A moving average of 7 with the ends held (np.convolve(np.pad(v, 3, 'edge'), ones(7)/7, 'valid')).
fn smooth7(v: &[f64]) -> Vec<f64> {
    let n = v.len();
    let pad: Vec<f64> = (0..n + 6).map(|i| v[(i as i64 - 3).clamp(0, n as i64 - 1) as usize]).collect();
    let w = 1.0 / 7.0;
    (0..n).map(|i| {
        let mut s = 0.0;
        for k in 0..7 {
            s += pad[i + k] * w;
        }
        s
    }).collect()
}

/// _px_features: (zeros, touches, turns (kind, c, v)) of one track, in pixels.
fn px_features(pts: &[(f64, f64)], v_sign: f64, v0: f64) -> (Vec<f64>, Vec<f64>, Vec<(&'static str, f64, f64)>) {
    let (band, prom) = (2.0, 4.0);
    let c: Vec<f64> = pts.iter().map(|p| p.0).collect();
    let mut v: Vec<f64> = pts.iter().map(|p| v_sign * p.1).collect();
    if v.len() >= 5 {
        v = smooth7(&v);
    }
    let mut zeros = vec![];
    let (mut state, mut last_i) = (0i32, 0usize);
    for i in 0..v.len() {
        let d = v[i] - v0;
        let s = if d > band { 1 } else if d < -band { -1 } else { 0 };
        if s == 0 {
            continue;
        }
        if state != 0 && s != state {
            let seg: Vec<f64> = v[last_i..=i].iter().map(|x| x - v0).collect();
            if let Some(j) = (0..seg.len() - 1).find(|&k| seg[k] == 0.0 || seg[k] * seg[k + 1] < 0.0) {
                let (a, b) = (seg[j], seg[j + 1]);
                let f = if a == b { 0.0 } else { a / (a - b) };
                zeros.push(c[last_i + j] + f * (c[last_i + j + 1] - c[last_i + j]));
            }
        }
        state = s;
        last_i = i;
    }
    let (mut lo_i, mut hi_i) = (0usize, 0usize);
    let mut direction = 0i32;
    let mut turns: Vec<(&'static str, usize)> = vec![];
    for i in 1..v.len() {
        if v[i] > v[hi_i] {
            hi_i = i;
        }
        if v[i] < v[lo_i] {
            lo_i = i;
        }
        if direction >= 0 && v[hi_i] - v[i] >= prom && hi_i > 0 {
            if direction == 1 || v[hi_i] - v[0] >= prom {
                turns.push(("peak", hi_i));
            }
            direction = -1;
            lo_i = i;
        } else if direction <= 0 && v[i] - v[lo_i] >= prom && lo_i > 0 {
            if direction == -1 || v[0] - v[lo_i] >= prom {
                turns.push(("valley", lo_i));
            }
            direction = 1;
            hi_i = i;
        }
    }
    let (mut out_turns, mut touches) = (vec![], vec![]);
    let width = c[c.len() - 1] - c[0];
    for (kind, i) in turns {
        if (c[i] - c[0]).min(c[c.len() - 1] - c[i]) < 4f64.max(0.03 * width) {
            continue;
        }
        let ext = v[i];
        let (mut j0, mut j1) = (i, i);
        while j0 > 0 && (v[j0 - 1] - ext).abs() <= 0.6 {
            j0 -= 1;
        }
        while j1 < v.len() - 1 && (v[j1 + 1] - ext).abs() <= 0.6 {
            j1 += 1;
        }
        let cc = (c[j0] + c[j1]) / 2.0;
        if (ext - v0).abs() <= band {
            touches.push(cc);
        }
        out_turns.push((kind, cc, ext));
    }
    let zeros: Vec<f64> = zeros.into_iter().filter(|z| !touches.iter().any(|t| (z - t).abs() < 3.0)).collect();
    (zeros, touches, out_turns)
}

// ---------------------------------------------------------------- the reading

fn frame_box(seg: &Seg) -> (usize, usize, usize, usize) {
    let (ys, xs) = class_points(seg, &[AXIS, GRID]);
    if xs.is_empty() {
        return (0, 0, seg.w - 1, seg.h - 1);
    }
    (*xs.iter().min().unwrap(), *ys.iter().min().unwrap(), *xs.iter().max().unwrap(), *ys.iter().max().unwrap())
}

fn stand_in_scale(ax: &Axes, seg: &Seg) -> Scale {
    let (fx0, fy0, fx1, fy1) = frame_box(seg);
    let corners: Vec<V2> = [(fx0, fy0), (fx0, fy1), (fx1, fy0), (fx1, fy1)].iter().map(|&(x, y)| oblique(ax, [x as f64, y as f64])).collect();
    let span = |k: usize| corners.iter().map(|c| c[k]).fold(f64::NEG_INFINITY, f64::max) - corners.iter().map(|c| c[k]).fold(f64::INFINITY, f64::min);
    let (s_span, t_span) = (span(0), span(1));
    let down = ax.y_dir[1] > 0.0;
    let ky = 10.0 / 1f64.max(t_span);
    Scale {
        x: Line { a: 10.0 / 1f64.max(s_span), b: 0.0, used: 0, how: "stand-in".into(), step: Some(1.0) },
        y: Line { a: if down { -ky } else { ky }, b: 0.0, used: 0, how: "stand-in".into(), step: Some(1.0) },
    }
}

fn upright_dashed(seg: &Seg, ax: &Axes, sc: &Scale) -> Vec<[f64; 3]> {
    let min_share = 0.15;
    let mask = |x: usize, y: usize| matches!(seg.at(x, y), DASHED | REFLINE);
    let (_, fy0, _, fy1) = frame_box(seg);
    let height = 1.max(fy1 - fy0) as f64;
    let xs: Vec<usize> = (0..seg.w).filter(|&x| (fy0..=fy1).filter(|&y| mask(x, y)).count() as f64 >= min_share * height).collect();
    let mut out = vec![];
    let mut group: Vec<usize> = vec![];
    let mut it: Vec<Option<usize>> = xs.iter().map(|&x| Some(x)).collect();
    it.push(None);
    for x in it {
        if !group.is_empty() && x.is_none_or(|x| x - group[group.len() - 1] > 3) {
            let c = rnd(np_mean(&group.iter().map(|&g| g as f64).collect::<Vec<_>>())) as i64;
            let rows: Vec<usize> = (fy0..=fy1).filter(|&y| ((c - 2).max(0)..(c + 3).min(seg.w as i64)).any(|xx| mask(xx as usize, y))).collect();
            if !rows.is_empty() {
                let g0 = to_graph(ax, sc, [c as f64, *rows.iter().min().unwrap() as f64]);
                let g1 = to_graph(ax, sc, [c as f64, *rows.iter().max().unwrap() as f64]);
                out.push([np_round(g0[0], 2), np_round(g0[1].min(g1[1]), 2), np_round(g0[1].max(g1[1]), 2)]);
            }
            group.clear();
        }
        if let Some(x) = x {
            group.push(x);
        }
    }
    out
}

fn span(g: &dyn Fn(V2) -> V2, frame: (usize, usize, usize, usize), xs: &[f64], ys: &[f64], x_step: f64, y_step: f64) -> Value {
    let (fx0, fy0, fx1, fy1) = frame;
    let corners: Vec<V2> = [(fx0, fy0), (fx0, fy1), (fx1, fy0), (fx1, fy1)].iter().map(|&(x, y)| g([x as f64, y as f64])).collect();
    let mn = |k: usize| corners.iter().map(|c| c[k]).fold(f64::INFINITY, f64::min);
    let mx = |k: usize| corners.iter().map(|c| c[k]).fold(f64::NEG_INFINITY, f64::max);
    let (mut x0, mut x1, mut y0, mut y1) = (mn(0), mx(0), mn(1), mx(1));
    let lo = |v: &[f64]| v.iter().cloned().fold(f64::INFINITY, f64::min);
    let hi = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if !xs.is_empty() {
        if 0.0 < lo(xs) - x0 && lo(xs) - x0 <= 0.3 * x_step {
            x0 = lo(xs);
        }
        if 0.0 < x1 - hi(xs) && x1 - hi(xs) <= 0.3 * x_step {
            x1 = hi(xs);
        }
    }
    if !ys.is_empty() {
        if 0.0 < lo(ys) - y0 && lo(ys) - y0 <= 0.3 * y_step {
            y0 = lo(ys);
        }
        if 0.0 < y1 - hi(ys) && y1 - hi(ys) <= 0.3 * y_step {
            y1 = hi(ys);
        }
    }
    let q = |v: f64, s: f64| round_to(rnd(v / (s / 10.0)) * (s / 10.0), 6) + 0.0;
    json!({"x": [q(x0, x_step), q(x1, x_step)], "y": [q(y0, y_step), q(y1, y_step)]})
}

fn oblique_many(ax: &Axes, pts: &[V2]) -> Vec<V2> {
    pts.iter().map(|p| oblique(ax, *p)).collect()
}

fn axes_cross(ax: &Axes, seg: &Seg) -> bool {
    let reach = 15.0;
    let (ys, xs) = class_points(seg, &[AXIS]);
    if xs.len() < 20 {
        return false;
    }
    let st = oblique_many(ax, &xs.iter().zip(&ys).map(|(&x, &y)| [x as f64, y as f64]).collect::<Vec<_>>());
    let on_x: Vec<f64> = st.iter().filter(|s| s[1].abs() < 3.0).map(|s| s[0]).collect();
    let on_y: Vec<f64> = st.iter().filter(|s| s[0].abs() < 3.0).map(|s| s[1]).collect();
    let both = |v: &[f64]| !v.is_empty() && v.iter().filter(|x| **x < -reach).count() > 5 && v.iter().filter(|x| **x > reach).count() > 5;
    both(&on_x) || both(&on_y)
}

fn axis_step(values: &[f64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    v.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 1e-9).fold(None, |m: Option<f64>, d| Some(m.map_or(d, |m| m.min(d)))).unwrap_or(1.0)
}

fn axis_band(seg: &Seg, ax: &Axes) -> (f64, f64) {
    let reach = 12i64;
    let (ys, xs) = class_points(seg, &[AXIS]);
    if xs.len() < 20 {
        return (-2.5, 2.5);
    }
    let t: Vec<i64> = oblique_many(ax, &xs.iter().zip(&ys).map(|(&x, &y)| [x as f64, y as f64]).collect::<Vec<_>>())
        .iter().map(|s| s[1]).filter(|v| v.abs() <= reach as f64).map(|v| rnd(v) as i64 + reach).collect();
    if t.is_empty() {
        return (-2.5, 2.5);
    }
    let size = (2 * reach + 1).max(t.iter().max().unwrap() + 1) as usize;
    let mut h = vec![0i64; size];
    for v in t {
        h[v as usize] += 1;
    }
    let mut k = (reach - 3) as usize;
    for i in (reach - 3) as usize..(reach + 4) as usize {
        if h[i] > h[k] {
            k = i;
        }
    }
    let (mut lo, mut hi) = (k, k);
    while lo > 0 && h[lo - 1] as f64 >= 0.25 * h[k] as f64 {
        lo -= 1;
    }
    while (hi as i64) < 2 * reach && h[hi + 1] as f64 >= 0.25 * h[k] as f64 {
        hi += 1;
    }
    ((-2.5f64).min(lo as f64 - reach as f64 + 1.0), 2.5f64.max(hi as f64 - reach as f64 - 1.0))
}

fn char_height(labels: &[Label], seg: &Seg) -> f64 {
    let hs: Vec<f64> = labels.iter().map(|l| (l.bx[3] - l.bx[1] + 1) as f64).collect();
    if hs.is_empty() { 0.015 * seg.w.max(seg.h) as f64 } else { median(&hs) }
}

fn height_at_zero(points: &[V2]) -> Option<f64> {
    for w in points.windows(2) {
        let ([xa, ya], [xb, yb]) = (w[0], w[1]);
        if xa != xb && xa.min(xb) <= 0.0 && 0.0 <= xa.max(xb) {
            return Some(ya + (yb - ya) * (0.0 - xa) / (xb - xa));
        }
    }
    None
}

/// imgops.dilate of a mask with a k x k square (lowest value padding), as a lookup.
fn dilate_mask(w: usize, h: usize, on: &[bool], k: usize) -> Vec<bool> {
    let p = (k / 2) as i64;
    let mut rows = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            rows[y * w + x] = (0..k as i64).any(|d| {
                let yy = y as i64 + d - p;
                yy >= 0 && yy < h as i64 && on[yy as usize * w + x]
            });
        }
    }
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = (0..k as i64).any(|d| {
                let xx = x as i64 + d - p;
                xx >= 0 && xx < w as i64 && rows[y * w + xx as usize]
            });
        }
    }
    // (an all-ones mask is padded with ones, which changes nothing here)
    out
}

/// rules.read: the reading, or {'status': 'no_scale' | 'no_axes' | 'not_a_graph', 'message'}.
pub fn read(seg: &Seg, marks: &[Mark], labels: &[Label], rgb: &Img) -> Map<String, Value> {
    read_inner(seg, marks, labels, rgb, None)
}

/// The graph's shape alone: its curves traced in stand-in units (tenths of the drawn frame, the
/// axes crossing at 0), as a graph without axis numbers is read. None without curves.
fn shape_with(seg: &Seg, ax: &Axes, marks: &[Mark], rgb: &Img) -> Option<Value> {
    let shape = read_inner(seg, marks, &[], rgb, Some(stand_in_scale(ax, seg)));
    if shape.get("status").and_then(Value::as_str) != Some("estimated") || !shape["curves"].as_array().is_some_and(|c| !c.is_empty()) {
        return None;
    }
    let mut sh = Map::new();
    for k in ["curves", "points", "axis_span"] {
        sh.insert(k.into(), shape[k].clone());
    }
    sh.insert("upright_dashed".into(), json!(upright_dashed(seg, ax, &stand_in_scale(ax, seg))));
    Some(Value::Object(sh))
}

fn obj(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

fn read_inner(seg0: &Seg, marks: &[Mark], labels: &[Label], rgb: &Img, shape_scale: Option<Scale>) -> Map<String, Value> {
    let decimals = 2usize;
    let mut seg_owned = seg0.clone();
    let mut ax = find_axes(&seg_owned);
    if ax.is_none() {
        if let Some(c) = coloured_axes(&seg_owned) {
            seg_owned = c;
            ax = find_axes(&seg_owned);
        }
    }
    let seg = &seg_owned;
    let Some(ax) = ax else {
        return obj(json!({"status": "no_axes", "message": "No axis lines were found in the picture, so no coordinates were read."}));
    };
    let ticks: Vec<&Mark> = marks.iter().filter(|m| m.kind == "tick").collect();
    let cross = axes_cross(&ax, seg);
    let scale = match shape_scale.clone() {
        Some(s) => Some(s),
        None => fit_scale(&ax, labels, &ticks, cross),
    };
    let Some(scale) = scale else {
        let mut out = if labels.len() <= 1 {
            obj(json!({"status": "no_scale", "message": "Its axes have no numbers to measure by (they may be marked with letters such as a and b), so no coordinates were read."}))
        } else {
            obj(json!({"status": "no_scale", "message": "The axis numbers could not be read or are not evenly spaced, so no coordinates were read."}))
        };
        if let Some(sh) = shape_with(seg, &ax, marks, rgb) {
            out.insert("shape".into(), sh);
        }
        return out;
    };
    let (sx, sy) = (scale.x.a.abs(), scale.y.a.abs());
    let (rows_x, rows_y) = assign_labels(&ax, labels, cross);
    let xs_step = scale.x.step.unwrap_or_else(|| axis_step(&rows_x.iter().map(|(i, _)| labels[*i].value).collect::<Vec<_>>()));
    let ys_step = scale.y.step.unwrap_or_else(|| axis_step(&rows_y.iter().map(|(i, _)| labels[*i].value).collect::<Vec<_>>()));
    let g = |p: V2| to_graph(&ax, &scale, p);
    let r = |v: f64| {
        let q = 10f64.powf(-(decimals as f64));
        round_to(rnd(v / q) * q, decimals) + 0.0
    };
    let (w_, h_) = (seg.w, seg.h);

    // dots
    struct Pt {
        coord: V2,
        kind: &'static str,
        px: V2,
        sure: f64,
    }
    let mut points: Vec<Pt> = vec![];
    for m in marks {
        if m.kind == "filled_dot" || m.kind == "open_dot" {
            let (xi, yi) = (rnd(m.x) as i64, rnd(m.y) as i64);
            if 0 <= yi && (yi as usize) < h_ && 0 <= xi && (xi as usize) < w_ && seg.at(xi as usize, yi as usize) == TEXT {
                continue;
            }
            let gp = g([m.x, m.y]);
            points.push(Pt { coord: [r(gp[0]), r(gp[1])], kind: if m.kind == "filled_dot" { "solid dot" } else { "open dot" }, px: [m.x, m.y], sure: m.score });
        }
    }
    points.sort_by(|a, b| a.coord[0].partial_cmp(&b.coord[0]).unwrap().then(a.coord[1].partial_cmp(&b.coord[1]).unwrap()));

    // curves
    let (ys_, xs_) = class_points(seg, &[CURVE, DASHED]);
    let (fx0, fy0, fx1, fy1) = frame_box(seg);
    let (fx0, fy0, fx1, fy1) = (fx0 as f64, fy0 as f64, fx1 as f64, fy1 as f64);
    let arrows: Vec<V2> = marks.iter().filter(|m| m.kind == "arrow_tip").map(|m| [m.x, m.y]).collect();
    let o_ = origin(&ax);
    let (st, dashed_px): (Vec<V2>, Vec<bool>);
    let mut found: Vec<(Pts, [f64; 3])>;
    if !xs_.is_empty() {
        st = oblique_many(&ax, &xs_.iter().zip(&ys_).map(|(&x, &y)| [x as f64, y as f64]).collect::<Vec<_>>());
        let pix_col: Vec<[f64; 3]> = xs_.iter().zip(&ys_).map(|(&x, &y)| {
            let p = rgb.px(x, y);
            [p[0] as f64, p[1] as f64, p[2] as f64]
        }).collect();
        dashed_px = xs_.iter().zip(&ys_).map(|(&x, &y)| seg.at(x, y) == DASHED).collect();
        let dots_st: Vec<V2> = marks.iter().filter(|m| m.kind == "filled_dot").map(|m| oblique(&ax, [m.x, m.y])).collect();
        let dot_r = 8f64.max(0.02 * w_.max(h_) as f64);
        let s: Vec<f64> = st.iter().map(|v| v[0]).collect();
        let t: Vec<f64> = st.iter().map(|v| v[1]).collect();
        found = join(tracks(&s, &t, &pix_col), 40.0, &dots_st, dot_r);
        found = join_turns(found, 40f64.max(0.08 * w_.max(h_) as f64));
    } else {
        st = vec![];
        dashed_px = vec![];
        found = vec![];
    }
    let (xa, xb, ya, yb) = (scale.x.a, scale.x.b, scale.y.a, scale.y.b);
    let v_sign = if ya > 0.0 { 1.0 } else { -1.0 };
    let v0 = v_sign * (0.0 - yb) / ya;
    let ci_all: Vec<f64> = st.iter().map(|v| rnd(v[0])).collect();
    // the page's colour: the median of the background pixels
    let page: [f64; 3] = {
        let mut ch: [Vec<f64>; 3] = [vec![], vec![], vec![]];
        for y in 0..h_ {
            for x in 0..w_ {
                if seg.at(x, y) == 0 {
                    let p = rgb.px(x, y);
                    for k in 0..3 {
                        ch[k].push(p[k] as f64);
                    }
                }
            }
        }
        if ch[0].is_empty() { [255.0; 3] } else { [median(&ch[0]), median(&ch[1]), median(&ch[2])] }
    };
    let maxdiff = |a: &[f64; 3], b: &[f64; 3]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()).max((a[2] - b[2]).abs());
    found.retain(|(_, tcol)| maxdiff(tcol, &page) > 40.0);
    let min_span = 12f64.max(0.05 * (fx1 - fx0));
    found.retain(|(tr, _)| tr[tr.len() - 1].0 - tr[0].0 >= min_span);
    let char_h = char_height(labels, seg);
    let ends_dist = |tr: &Pts| dist([tr[0].0, tr[0].1], [tr[tr.len() - 1].0, tr[tr.len() - 1].1]);
    found.retain(|(tr, _)| ends_dist(tr) >= 3.0 * char_h);
    let (band_lo, band_hi) = axis_band(seg, &ax);
    let on_axis = |tr: &Pts| tr.iter().filter(|(_, m)| band_lo - 1.5 <= *m && *m <= band_hi + 1.5).count() as f64 / tr.len() as f64;
    found.retain(|(tr, _)| on_axis(tr) < 0.8);
    let text: Vec<bool> = seg.cls.iter().map(|&c| c == TEXT).collect();
    let on_text = dilate_mask(w_, h_, &text, 5);
    let k_text = 2 * (rnd(char_h / 2.0) as usize) + 1;
    let near_text = dilate_mask(w_, h_, &text, k_text);
    let share = |tr: &Pts, mask: &[bool]| {
        let mut hits = 0usize;
        for &(c, m) in tr {
            let p = at(&ax, o_, c, m);
            let (xi, yi) = (rnd(p[0]) as i64, rnd(p[1]) as i64);
            if 0 <= yi && (yi as usize) < h_ && 0 <= xi && (xi as usize) < w_ && mask[yi as usize * w_ + xi as usize] {
                hits += 1;
            }
        }
        hits as f64 / 1.max(tr.len()) as f64
    };
    found.retain(|(tr, _)| share(tr, &on_text) < 0.5 && (ends_dist(tr) >= 8.0 * char_h || share(tr, &near_text) < 0.5));
    // a box frame's top or bottom side
    let (dys, dxs) = class_points(seg, &[AXIS, GRID, CURVE, DASHED]);
    if !dxs.is_empty() && !found.is_empty() {
        let (dy0, dy1) = (*dys.iter().min().unwrap() as f64, *dys.iter().max().unwrap() as f64);
        let (dx0, dx1) = (*dxs.iter().min().unwrap() as f64, *dxs.iter().max().unwrap() as f64);
        found.retain(|(tr, _)| {
            let ys_tr: Vec<f64> = tr.iter().map(|&(c, m)| at(&ax, o_, c, m)[1]).collect();
            let lo = ys_tr.iter().cloned().fold(f64::INFINITY, f64::min);
            let hi = ys_tr.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let level = hi - lo <= 2.0;
            let wide = tr[tr.len() - 1].0 - tr[0].0 >= 0.5 * (dx1 - dx0);
            !(level && wide && (lo <= dy0 + 3.0 || hi >= dy1 - 3.0))
        });
    }
    // a level track on a grid or axis line drawn on across the plot, in that line's colour
    if !dxs.is_empty() && !found.is_empty() {
        let dst = oblique_many(&ax, &dxs.iter().zip(&dys).map(|(&x, &y)| [x as f64, y as f64]).collect::<Vec<_>>());
        let is_line: Vec<bool> = dxs.iter().zip(&dys).map(|(&x, &y)| matches!(seg.at(x, y), AXIS | GRID)).collect();
        found.retain(|(tr, tcol)| {
            let ms: Vec<f64> = tr.iter().map(|p| p.1).collect();
            let (lo, hi) = (ms.iter().cloned().fold(f64::INFINITY, f64::min), ms.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
            if hi - lo > 3.0 {
                return true;
            }
            let (m0, c_lo, c_hi) = (median(&ms), tr[0].0, tr[tr.len() - 1].0);
            let row: Vec<usize> = (0..dst.len()).filter(|&i| (dst[i][1] - m0).abs() <= 1.5 && (dst[i][0] < c_lo - 2.0 || dst[i][0] > c_hi + 2.0)).collect();
            let uniq: BTreeSet<i64> = row.iter().map(|&i| rnd(dst[i][0]) as i64).collect();
            if (uniq.len() as f64) < 0.25 * (fx1 - fx0) {
                return true;
            }
            let ink: Vec<[f64; 3]> = row.iter().filter(|&&i| is_line[i]).map(|&i| {
                let p = rgb.px(dxs[i], dys[i]);
                [p[0] as f64, p[1] as f64, p[2] as f64]
            }).filter(|c| maxdiff(c, &page) > 40.0).collect();
            if ink.is_empty() {
                return true;
            }
            let med = [median(&ink.iter().map(|c| c[0]).collect::<Vec<_>>()), median(&ink.iter().map(|c| c[1]).collect::<Vec<_>>()), median(&ink.iter().map(|c| c[2]).collect::<Vec<_>>())];
            maxdiff(&med, tcol) > 40.0
        });
    }
    let bumps: Vec<V2> = marks.iter().filter(|m| matches!(m.kind.as_str(), "filled_dot" | "open_dot" | "arrow_tip")).map(|m| oblique(&ax, [m.x, m.y])).collect();
    let mut track_ends: Vec<V2> = vec![];
    let bump_r = 8f64.max(0.02 * w_.max(h_) as f64);
    let mut curves: Vec<Map<String, Value>> = vec![];
    for (tr, tcol) in &found {
        let colour: Vec<i64> = tcol.iter().map(|v| *v as i64).collect();
        let mut pix: Vec<V2> = tr.iter().map(|&(c, m)| at(&ax, o_, c, m)).collect();
        track_ends.push(pix[0]);
        track_ends.push(pix[pix.len() - 1]);
        let tr_cs: Vec<f64> = tr.iter().map(|p| p.0).collect();
        let in_track: Vec<usize> = (0..ci_all.len()).filter(|&i| tr_cs.contains(&ci_all[i])).collect();
        let dashed_share = if in_track.is_empty() { 0.0 } else { in_track.iter().filter(|&&i| dashed_px[i]).count() as f64 / in_track.len() as f64 };
        let mut gp: Vec<V2> = pix.iter().map(|p| g(*p)).collect();
        if gp[0][0] > gp[gp.len() - 1][0] {
            gp.reverse();
            pix.reverse();
        }
        let tr_f: Pts = tr.iter().copied().filter(|&(c, m)| !bumps.iter().any(|b| (c - b[0]).abs() <= bump_r && (m - b[1]).abs() <= bump_r)).collect();
        let (_, _, tv) = px_features(if tr_f.len() >= 8 { &tr_f } else { tr }, v_sign, v0);
        let (mut zc, mut tc, _) = px_features(tr, v_sign, v0);
        let touch_px = 4f64.max(0.015 * w_.max(h_) as f64);
        let s_zero = (0.0 - xb) / xa;
        let arrives = |sg: &[(f64, f64)]| {
            let v: Vec<f64> = sg.iter().map(|p| v_sign * p.1).collect();
            v.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - v.iter().cloned().fold(f64::INFINITY, f64::min) >= 3.0
        };
        let upright = |sg: &[(f64, f64)], first: bool| -> bool {
            let q: Pts = if first { sg.iter().rev().copied().collect() } else { sg.to_vec() };
            let n = q.len();
            if (q[n - 1].1 - q[0].1).abs() < 3.0 * 1f64.max((q[n - 1].0 - q[0].0).abs()) {
                return false;
            }
            let p = at(&ax, o_, q[n - 1].0, q[n - 1].1);
            if p[1] <= fy0 + touch_px || p[1] >= fy1 - touch_px || n < 12 {
                return true;
            }
            let far = (q[5].1 - q[0].1).abs() / 1f64.max((q[5].0 - q[0].0).abs());
            let near = (q[n - 1].1 - q[6].1).abs() / 1f64.max((q[n - 1].0 - q[6].0).abs());
            near >= 1.25 * far
        };
        let cut = |c_end: f64, m_end: f64| {
            let p = at(&ax, o_, c_end, m_end);
            cross && (p[0] <= fx0 + 6.0 || p[0] >= fx1 - 6.0)
        };
        let n = tr.len();
        let head: Pts = tr[..12.min(n)].to_vec();
        let tail: Pts = tr[n.saturating_sub(12)..].to_vec();
        for ((c_end, m_end), sg) in [(tr[0], &head), (tr[n - 1], &tail)] {
            if (v_sign * m_end - v0).abs() <= touch_px && arrives(sg) && !cut(c_end, m_end) && !zc.iter().chain(tc.iter()).any(|z| (c_end - z).abs() <= 4.0) {
                zc.push(c_end);
            }
        }
        let near0 = tr.iter().map(|&(c, m)| (c - s_zero).hypot(v_sign * m - v0)).fold(99.0, f64::min);
        let lying = tr.iter().filter(|(_, m)| (v_sign * m - v0).abs() <= 3.0).count() as f64 / n as f64;
        let mut through_origin = near0 <= 6f64.max(touch_px) && lying < 0.5;
        if !through_origin && n >= 8 {
            let a6: Pts = tr[..6].to_vec();
            let b6: Pts = tr[n - 6..].iter().rev().copied().collect();
            for sg in [a6, b6] {
                let ((c1, m1), (c2, m2)) = (sg[0], sg[sg.len() - 1]);
                if c2 == c1 || (c1 - s_zero).abs() > 6f64.max(touch_px) {
                    continue;
                }
                let m_at0 = m1 + (m2 - m1) / (c2 - c1) * (s_zero - c1);
                if (v_sign * m_at0 - v0).abs() <= touch_px && lying < 0.5 {
                    through_origin = true;
                }
            }
        }
        if through_origin && !zc.iter().chain(tc.iter()).any(|z| (s_zero - z).abs() <= 4.0) {
            zc.push(s_zero);
        }
        for &(_, cc, vv) in &tv {
            if (vv - v0).abs() <= 4.0 && !zc.iter().chain(tc.iter()).any(|z| (cc - z).abs() <= 4.0) {
                tc.push(cc);
            }
        }
        let mut zeros: Vec<f64> = zc.iter().chain(tc.iter()).map(|z| xa * z + xb).collect();
        zeros.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut turns: Vec<(&str, V2)> = tv.iter().map(|&(k, cc, vv)| (k, [xa * cc + xb, ya * (v_sign * vv) + yb])).collect();
        for t_ in turns.iter_mut() {
            if tc.iter().any(|z| (t_.1[0] - (xa * z + xb)).abs() < 1e-9) {
                t_.1[1] = 0.0;
            }
        }
        let mut cont: Vec<&str> = vec![];
        for (side, p) in [("start", pix[0]), ("end", pix[pix.len() - 1])] {
            let at_edge = p[0] <= fx0 + 3.0 || p[0] >= fx1 - 3.0 || p[1] <= fy0 + 3.0 || p[1] >= fy1 - 3.0;
            let arrow = arrows.iter().any(|a| dist(p, *a) < 10.0);
            if at_edge || arrow {
                cont.push(side);
            }
        }
        let cols: BTreeSet<i64> = tr.iter().map(|p| rnd(p.0) as i64).collect();
        let coverage = cols.len() as f64 / (cols.iter().last().unwrap() - cols.iter().next().unwrap() + 1).max(1) as f64;
        let ms: Vec<f64> = tr.iter().map(|p| p.1).collect();
        let flat = ms.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - ms.iter().cloned().fold(f64::INFINITY, f64::min) <= 3.0;
        let step = 1.max(gp.len() / 200);
        let r1 = |v: f64| r(v);
        let mut start = [r1(gp[0][0]), r1(gp[0][1])];
        let mut end = [r1(gp[gp.len() - 1][0]), r1(gp[gp.len() - 1][1])];
        let mut crosses: Vec<f64> = zeros.iter().map(|z| r(*z)).collect();
        for side in [&mut start, &mut end] {
            let (ex, ey) = (side[0], side[1]);
            if ey.abs() <= touch_px * sy && crosses.iter().any(|z| (z - ex).abs() <= 0.1 * xs_step) {
                let mut zb = crosses[0];
                for &z in &crosses[1..] {
                    if (z - ex).abs() < (zb - ex).abs() {
                        zb = z;
                    }
                }
                *side = [zb, 0.0];
            }
        }
        let mut y0 = height_at_zero(&gp);
        if y0.is_none() && through_origin {
            y0 = Some(0.0);
        }
        if y0.is_none() {
            for ((c_end, m_end), sg, first) in [(tr[0], &head, true), (tr[n - 1], &tail, false)] {
                if (c_end - s_zero).abs() <= touch_px && !upright(sg, first) {
                    let q: Pts = if first { sg.iter().rev().copied().collect() } else { sg.to_vec() };
                    let (qa, qb) = (q[0], q[q.len() - 1]);
                    let slope = if qb.0 != qa.0 { (qb.1 - qa.1) / (qb.0 - qa.0) } else { 0.0 };
                    y0 = Some(ya * (m_end + slope * (s_zero - c_end)) + yb);
                    break;
                }
            }
        }
        let mut crosses_y = y0.map(&r);
        for m in marks {
            if !(m.kind == "filled_dot" || m.kind == "open_dot") || pix.is_empty() {
                continue;
            }
            if pix.iter().map(|p| dist([m.x, m.y], *p)).fold(f64::INFINITY, f64::min) > 6.0 {
                continue;
            }
            let gm = g([m.x, m.y]);
            let st_ = oblique(&ax, [m.x, m.y]);
            if (v_sign * st_[1] - v0).abs() <= 3.0 && !crosses.iter().any(|z| (gm[0] - z).abs() <= 0.1 * xs_step) {
                crosses.push(r(gm[0]));
                crosses.sort_by(|a, b| a.partial_cmp(b).unwrap());
            }
            if (st_[0] - (0.0 - xb) / xa).abs() <= 3.0 {
                crosses_y = Some(r(gm[1]));
            }
        }
        let mut c = Map::new();
        c.insert("color".into(), json!(colour));
        c.insert("dashed".into(), json!(dashed_share > 0.5 || (flat && coverage < 0.8)));
        c.insert("label".into(), Value::Null);
        c.insert("continues".into(), json!(cont));
        c.insert("start".into(), json!(start));
        c.insert("end".into(), json!(end));
        c.insert("kind".into(), json!("curve"));
        c.insert("crosses_x_axis_at".into(), json!(crosses));
        c.insert("turning_points".into(), json!(turns.iter().map(|(k, a)| json!({"kind": k, "at": [r(a[0]), r(a[1])]})).collect::<Vec<_>>()));
        c.insert("samples".into(), json!(gp.iter().step_by(step).map(|p| [np_round(p[0], 4) + 0.0, np_round(p[1], 4) + 0.0]).collect::<Vec<_>>()));
        if let Some(y) = crosses_y {
            c.insert("crosses_y_axis_at".into(), json!(y));
        }
        curves.push(c);
    }
    curves.sort_by(|a, b| a["start"][0].as_f64().unwrap().partial_cmp(&b["start"][0].as_f64().unwrap()).unwrap());
    let outer: Vec<V2> = (0..track_ends.len()).filter(|&i| !(0..track_ends.len()).any(|j| j != i && dist(track_ends[i], track_ends[j]) <= 2.5 * bump_r)).map(|i| track_ends[i]).collect();
    points.retain(|p| !(p.kind == "solid dot" && p.sure < 0.7 && outer.iter().any(|e| dist(p.px, *e) <= bump_r)));
    let near_curve = |p: &Pt| {
        let (x, y) = (p.coord[0], p.coord[1]);
        let d = |a: f64, b: f64| ((x - a) / sx).hypot((y - b) / sy);
        curves.iter().any(|c| {
            let s = [c["start"][0].as_f64().unwrap(), c["start"][1].as_f64().unwrap()];
            let e = [c["end"][0].as_f64().unwrap(), c["end"][1].as_f64().unwrap()];
            d(s[0], s[1]) <= 20.0 || d(e[0], e[1]) <= 20.0 || c["samples"].as_array().unwrap().iter().any(|q| d(q[0].as_f64().unwrap(), q[1].as_f64().unwrap()) <= 10.0)
        })
    };
    points.retain(|p| p.kind != "open dot" || near_curve(p));
    if curves.len() > 20 {
        return obj(json!({"status": "not_a_graph", "kind": "too_many_lines",
            "message": format!("This picture has {} separate lines: more like a chart or a field of marks than one graph, so no points were read.", curves.len())}));
    }
    let (ax_x, ax_y) = assign_labels(&ax, labels, cross);
    let sorted_vals = |rows: &[(usize, V2)]| {
        let mut v: Vec<f64> = rows.iter().map(|(i, _)| labels[*i].value).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v
    };
    let (lx, ly) = (sorted_vals(&ax_x), sorted_vals(&ax_y));
    let used = |l: &Line| if l.how == "stand-in" { json!([]) } else { json!(l.used) };
    let blank = curves.is_empty() && points.is_empty();
    obj(json!({
        "status": "estimated",
        "message": "Read from the picture, not from drawing instructions: values are estimates, usually within about a tenth of a grid step.",
        "axis_labels": {"x": lx, "y": ly},
        "axis_span": span(&g, (fx0 as usize, fy0 as usize, fx1 as usize, fy1 as usize), &lx, &ly, xs_step, ys_step),
        "steps": {"x": xs_step, "y": ys_step},
        "scale": {"x_per_pixel": sx, "y_per_pixel": sy, "numbers_used": {"x": used(&scale.x), "y": used(&scale.y)},
                  "how": {"x": scale.x.how, "y": scale.y.how}},
        "curves": curves,
        "points": points.iter().map(|p| json!({"coordinate": p.coord, "kind": p.kind})).collect::<Vec<_>>(),
        "marks": [],
        "blank_grid": blank,
    }))
}

