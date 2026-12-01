//! The scale: which number each place along an axis stands for.
//!
//! A faithful port of the Python reader (rules.py: assign_labels, fit_scale,
//! _robust_line, _multiples_of_step, _nice, _tick_spacing, _two_with_ticks, _numbers_and_origin,
//! _runs_right, _signs_mended, _axis_step, _span).
//!
//! The idea, in one paragraph: the number reader gives us numbers with boxes ("a 2 at this spot").
//! Step one sorts them into the ROW under the x-axis and the COLUMN beside the y-axis. Step two,
//! per axis, looks for a straight-line rule  value = a * place + b  that the numbers agree on
//! (2 at 100 px, 4 at 200 px, 6 at 300 px gives a = 0.02 per pixel). One misread number must not
//! spoil it, so we do not fit all numbers at once: we try the line through every PAIR of numbers
//! and keep the line that the most numbers lie on. That is the idea behind RANSAC, the standard
//! way to fit a model when some of the data is wrong.
//!
//! How fast: with n numbers on an axis there are n*(n-1)/2 pairs, and each pair's line is checked
//! against all n numbers, so the work grows like n cubed. n is about 5 to 15, so that is a few
//! thousand steps: microseconds.

use crate::axes::Axes;
use crate::scene::Label;
use crate::trace::round_even;

type Pt = [f64; 2];
/// One axis number: (place along the axis in pixels, value printed).
type Pair = (f64, f64);

/// value = a * place + b for one axis. `step` is known only when tick marks gave it.
#[derive(Debug, Clone)]
pub struct Line {
    pub a: f64,
    pub b: f64,
    pub step: Option<f64>,
    pub how: String,
}

/// The numbers of each axis: (which label, its place along the axes).
pub struct Rows {
    pub x: Vec<(usize, Pt)>,
    pub y: Vec<(usize, Pt)>,
}

/// Which rules are switched off (for measuring what each rule is worth).
#[derive(Debug, Clone, Default)]
pub struct ScaleOptions {
    pub skip: Vec<String>,
}

impl ScaleOptions {
    fn on(&self, name: &str) -> bool {
        !self.skip.iter().any(|s| s == name)
    }
}

/// Round a place to a hundredth of a pixel (only so that the same number found twice counts once).
/// A lesson from comparing with Python on 293 pictures: tick marks sit on eighths of a pixel, so
/// places like 59.875 are common, and 59.875 is exactly half-way between 59.87 and 59.88. Which
/// way it goes depends on the last bit of the float, and Python's and Rust's arithmetic differ in
/// that last bit. So 2 of 293 scales differ from Python's, by 0.002 percent. Neither is "right".
fn round2(v: f64) -> f64 {
    round_even(v * 100.0) / 100.0
}

/// The straight line through points by least squares: (slope, value at 0).
fn line_fit(p: &[f64], v: &[f64]) -> (f64, f64) {
    let n = p.len() as f64;
    let (mp, mv) = (p.iter().sum::<f64>() / n, v.iter().sum::<f64>() / n);
    let num: f64 = p.iter().zip(v).map(|(a, b)| (a - mp) * (b - mv)).sum();
    let den: f64 = p.iter().map(|a| (a - mp) * (a - mp)).sum();
    let a = num / den;
    (a, mv - a * mp)
}

fn median_of(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

/// Sorted, without repeats, places rounded to a hundredth of a pixel.
fn tidy(pairs: &[Pair]) -> Vec<Pair> {
    let mut out: Vec<Pair> = pairs.iter().map(|(p, v)| (round2(*p), *v)).collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out.dedup();
    out
}

// ---------------------------------------------------------------- which numbers belong to which axis

/// The longest run of numbers (in order along the axis) that only rises or only falls: a stray
/// word in the row (the axis letter x read as "1") must not spoil the row. This is the "longest
/// increasing subsequence" problem; the simple way compares every number with every earlier one.
fn steady_run(group: &[(usize, Pt)], labels: &[Label]) -> Vec<(usize, Pt)> {
    let vals: Vec<f64> = group.iter().map(|g| labels[g.0].value).collect();
    let n = vals.len();
    let mut best_run: Vec<(usize, Pt)> = Vec::new();
    for sign in [1.0, -1.0] {
        let mut length = vec![1usize; n];
        let mut prev: Vec<Option<usize>> = vec![None; n];
        for i in 0..n {
            for j in 0..i {
                if sign * (vals[i] - vals[j]) > 0.0 && length[j] + 1 > length[i] {
                    length[i] = length[j] + 1;
                    prev[i] = Some(j);
                }
            }
        }
        if n > 0 {
            let mut k = 0;
            for i in 0..n {
                if length[i] > length[k] {
                    k = i;
                }
            }
            let mut run = Vec::new();
            let mut at = Some(k);
            while let Some(i) = at {
                run.push(group[i]);
                at = prev[i];
            }
            if run.len() > best_run.len() {
                run.reverse();
                best_run = run;
            }
        }
    }
    best_run
}

/// Split the axis numbers into the x row and the y column, wherever the axes are drawn (crossing
/// axes or a box). The largest row and column whose numbers rise steadily win.
pub fn assign_labels(ax: &Axes, labels: &[Label], crossing: bool) -> Rows {
    let tol = 7.0;
    // each number's centre, measured along the axes
    let pts: Vec<(usize, Pt)> = labels
        .iter()
        .enumerate()
        .map(|(i, l)| (i, ax.oblique([(l.r#box[0] + l.r#box[2]) / 2.0, (l.r#box[1] + l.r#box[3]) / 2.0])))
        .collect();
    // the y column lines up by the edge nearest the axis line: "-5" is wider than "5"
    let pts_y: Vec<(usize, Pt)> = pts
        .iter()
        .map(|(i, st)| {
            let b = labels[*i].r#box;
            let cy = (b[1] + b[3]) / 2.0;
            let (left, right) = (ax.oblique([b[0], cy]), ax.oblique([b[2], cy]));
            let near = if right[0].abs() < left[0].abs() { right } else { left };
            (*i, [near[0], st[1]])
        })
        .collect();
    // axis numbers sit right beside their axis line: within a tick, a gap and the number's own size
    let beside = |i: usize, st: &Pt, across: usize| -> bool {
        let b = labels[i].r#box;
        let (w, h) = (b[2] - b[0] + 1.0, b[3] - b[1] + 1.0);
        let own = if across == 1 { h / 2.0 } else { w / 2.0 };
        st[across].abs() <= own + 1.5 * h + 8.0
    };
    let best = |along: usize, across: usize, wide: bool| -> Vec<(usize, Pt)> {
        let src = if along == 1 { &pts_y } else { &pts };
        let near: Vec<(usize, Pt)> =
            if crossing && !wide { src.iter().filter(|(i, st)| beside(*i, st, across)).copied().collect() } else { src.clone() };
        let (mut top, mut top_dist): (Vec<(usize, Pt)>, f64) = (Vec::new(), 0.0);
        for (_, reference) in &near {
            let mut group: Vec<(usize, Pt)> =
                near.iter().filter(|(_, st)| (st[across] - reference[across]).abs() <= tol).copied().collect();
            group.sort_by(|a, b| a.1[along].partial_cmp(&b.1[along]).unwrap());
            let run = steady_run(&group, labels);
            let dist = if run.is_empty() { 0.0 } else { run.iter().map(|g| g.1[across].abs()).sum::<f64>() / run.len() as f64 };
            // the longest row wins; between rows as long, the one closer to the axis line
            if run.len() >= 2 && (run.len() > top.len() || run.len() == top.len() && dist < top_dist) {
                (top, top_dist) = (run, dist);
            }
        }
        top
    };
    // one printed number beside its axis line (books often print just one per axis)
    let single = |along: usize, across: usize, taken: &[(usize, Pt)]| -> Vec<(usize, Pt)> {
        let src = if along == 1 { &pts_y } else { &pts };
        let mut pick: Option<(usize, Pt)> = None;
        for (i, st) in src {
            if beside(*i, st, across)
                && st[across].abs() < st[along].abs()
                && !taken.iter().any(|t| t.0 == *i)
                && pick.is_none_or(|p| st[across].abs() < p.1[across].abs())
            {
                pick = Some((*i, *st));
            }
        }
        pick.into_iter().collect()
    };
    // Order: a row beside the axis; else one number beside it; a far row only when it has three
    // or more numbers, or when nothing sits beside the axis.
    let (mut x, mut y) = (best(0, 1, false), best(1, 0, false));
    if x.is_empty() {
        let wide = best(0, 1, true);
        x = if wide.len() >= 3 {
            wide
        } else {
            let one = single(0, 1, &y);
            if one.is_empty() { wide } else { one }
        };
    }
    if y.is_empty() {
        let wide = best(1, 0, true);
        y = if wide.len() >= 3 {
            wide
        } else {
            let one = single(1, 0, &x);
            if one.is_empty() { wide } else { one }
        };
    }
    Rows { x, y }
}

// ---------------------------------------------------------------- the line the numbers agree on

/// value = a * place + b through the most numbers. Needs three that agree: two numbers cannot
/// check each other (one misread digit gives a wrong scale that looks right).
fn robust_line(pairs: &[Pair]) -> Option<Line> {
    let pairs = tidy(pairs);
    if pairs.len() < 2 {
        return None;
    }
    let step_px = pairs.windows(2).map(|w| (w[1].0 - w[0].0).abs()).filter(|d| *d > 2.0).fold(f64::MAX, f64::min);
    let step_px = if step_px == f64::MAX { 10.0 } else { step_px };
    // how far a number may sit from the line and still count as on it
    let tol = (0.12 * step_px).min(5.0).max(1.5);
    let mut best: Option<(Vec<Pair>, f64)> = None;
    for i in 0..pairs.len() {
        for j in i + 1..pairs.len() {
            let ((p1, v1), (p2, v2)) = (pairs[i], pairs[j]);
            if (p2 - p1).abs() < 4.0 || v1 == v2 {
                continue;
            }
            let a = (v2 - v1) / (p2 - p1);
            let b = v1 - a * p1;
            let inl: Vec<Pair> = pairs.iter().copied().filter(|(p, v)| ((v - b) / a - p).abs() <= tol).collect();
            let miss: f64 = inl.iter().map(|(p, v)| ((v - b) / a - p).abs()).sum();
            // most numbers wins; between lines through as many, the one that fits them closest
            let better = match &best {
                None => true,
                Some((top, top_miss)) => inl.len() > top.len() || inl.len() == top.len() && miss < *top_miss,
            };
            if better {
                best = Some((inl, miss));
            }
        }
    }
    let (inl, _) = best?;
    if inl.len() < 3 {
        return None;
    }
    let (p, v): (Vec<f64>, Vec<f64>) = inl.iter().copied().unzip();
    let (a, b) = line_fit(&p, &v);
    Some(Line { a, b, step: None, how: "three or more numbers".into() })
}

/// Axis numbers are whole multiples of their step (0, 2, 4; pi/2, pi), or half-way between
/// (0.5, 1.5). "2·10⁵, 4·10⁵" read as 2.105, 4.105 is evenly spaced but not, and its scale was
/// 100,000 times wrong: such a row is refused.
fn multiples_of_step(line: &Line, pairs: &[Pair]) -> bool {
    let (a, b) = (line.a, line.b);
    if a == 0.0 {
        return false;
    }
    let mut vals: Vec<f64> = pairs.iter().filter(|(p, v)| ((v - b) / a - p).abs() <= 6.0).map(|(_, v)| *v).collect();
    vals.sort_by(|x, y| x.partial_cmp(y).unwrap());
    vals.dedup();
    let misfits = |step: f64| -> usize {
        vals.iter()
            .filter(|v| {
                let k = **v / step;
                let frac = (k - round_even(k)).abs();
                frac > 0.02 && (frac - 0.5).abs() > 0.02
            })
            .count()
    };
    // the step most numbers agree with (each gap tried, the smaller on a tie)
    let mut gaps: Vec<f64> = vals.windows(2).map(|w| w[1] - w[0]).filter(|g| *g > 1e-12).collect();
    gaps.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let mut step = line.step;
    if step.is_none() {
        let mut top: Option<(usize, f64)> = None;
        for g in &gaps {
            let m = misfits(*g);
            if top.is_none_or(|t| m < t.0) {
                top = Some((m, *g));
            }
        }
        step = top.map(|t| t.1);
    }
    let Some(step) = step else { return true };
    if step == 0.0 {
        return true;
    }
    let bad = misfits(step);
    bad == 0 || vals.len() >= 5 && bad as f64 <= 0.2 * vals.len() as f64
}

/// 1, 2, 2.5 or 5 times a power of ten, or a simple part of pi.
fn nice(step: f64) -> bool {
    if !(step > 0.0) {
        return false;
    }
    let m = step / 10f64.powf(step.log10().floor());
    if [1.0, 2.0, 2.5, 5.0, 10.0].iter().any(|n| (m - n).abs() < 0.02 * n) {
        return true;
    }
    let k = step / std::f64::consts::PI;
    [1.0 / 12.0, 1.0 / 6.0, 0.25, 1.0 / 3.0, 0.5, 1.0, 2.0].iter().any(|n| (k - n).abs() < 0.01 * n)
}

/// Spacing of evenly spaced tick marks along an axis, or None when they are not even.
fn tick_spacing(pos: &[f64]) -> Option<f64> {
    let mut merged: Vec<f64> = Vec::new();
    for p in pos {
        if merged.last().is_none_or(|l| p - l > 2.0) {
            merged.push(*p);
        }
    }
    if merged.len() < 3 {
        return None;
    }
    let d: Vec<f64> = merged.windows(2).map(|w| w[1] - w[0]).collect();
    let step = median_of(&d);
    if step < 4.0 {
        return None;
    }
    // gaps of one step, or two or more when a tick hides under a number, the origin or a curve
    let k: Vec<f64> = d.iter().map(|g| g / step).collect();
    let good: Vec<bool> = k.iter().map(|v| (v - round_even(*v)).abs() < 0.15).collect();
    let share = good.iter().filter(|g| **g).count() as f64 / good.len() as f64;
    if !(share >= 0.75 && k.iter().filter(|v| round_even(**v) == 1.0).count() >= 2) {
        return None;
    }
    // refine over every tick: positions against their tick numbers, a straight line
    let (mut idx, mut place) = (vec![0.0], vec![merged[0]]);
    let mut count = 0.0;
    for (i, v) in k.iter().enumerate() {
        count += round_even(*v);
        if good[i] {
            idx.push(count);
            place.push(merged[i + 1]);
        }
    }
    Some(line_fit(&idx, &place).0)
}

/// A scale from one or two numbers, only when the drawing backs it up:
/// - tick marks along the axis are evenly spaced, and each number sits on one;
/// - the numbers are a whole number of tick spaces apart, and one tick space is a nice step;
/// - when the axes cross, the crossing is 0.
/// One misread digit almost never passes all three.
fn two_with_ticks(pairs: &[Pair], tick_pos: &[f64], crossing: bool, opt: &ScaleOptions) -> Option<Line> {
    let Some(step_px) = tick_spacing(tick_pos) else {
        return if crossing && opt.on("numbers_origin") { numbers_and_origin(pairs) } else { None };
    };
    let mut pts = tidy(pairs);
    if crossing && !pts.iter().any(|(p, _)| p.abs() < 3.0) {
        pts.push((0.0, 0.0));
    }
    let zero = (0.0, 0.0);
    let mut best: Option<(Vec<Pair>, Vec<Pair>, f64)> = None;
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            let ((p1, v1), (p2, v2)) = (pts[i], pts[j]);
            if (pts[i] == zero && pts[j] == zero) || v1 == v2 {
                continue;
            }
            let k = (p2 - p1).abs() / step_px;
            if k < 0.85 || (k - round_even(k)).abs() > 0.15 {
                continue;
            }
            let per_tick = (v2 - v1).abs() / round_even(k);
            if !nice(per_tick) {
                continue;
            }
            let a = (v2 - v1) / (p2 - p1);
            let b = v1 - a * p1;
            if crossing && b.abs() > 0.2 * per_tick {
                continue; // the crossing must be 0
            }
            let on_tick = |p: f64| tick_pos.iter().map(|t| (p - t).abs()).fold(99.0, f64::min) < 0.2 * step_px || p.abs() < 3.0;
            if !(on_tick(p1) && on_tick(p2)) {
                continue;
            }
            let reach = (0.2 * step_px).max(1.5);
            let inl: Vec<Pair> = pts.iter().copied().filter(|(p, v)| ((v - b) / a - p).abs() <= reach).collect();
            let printed_zero = pairs.iter().any(|(p, _)| p.abs() < 3.0);
            let real: Vec<Pair> = inl.iter().copied().filter(|q| *q != zero || printed_zero).collect();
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
    // the slope from the tick spacing, measured over every tick; the offset from the numbers
    let a = (per_tick / step_px).copysign(line_fit(&p, &v).0);
    let b = p.iter().zip(&v).map(|(p, v)| v - a * p).sum::<f64>() / p.len() as f64;
    let how = format!(
        "{} number{}, tick marks{}",
        real.len(),
        if real.len() != 1 { "s" } else { "" },
        if crossing { " and the axes crossing at 0" } else { "" }
    );
    Some(Line { a, b, step: Some(per_tick), how })
}

/// Crossing axes with too few ticks to measure: two or more numbers plus the crossing as 0 are
/// three points; accepted only if all lie on one line through 0 within 3 pixels and every number
/// is a whole multiple of a nice step.
fn numbers_and_origin(pairs: &[Pair]) -> Option<Line> {
    let mut pts: Vec<Pair> = pairs.iter().map(|(p, v)| (round2(*p), *v)).filter(|(p, v)| p.abs() >= 3.0 && *v != 0.0).collect();
    pts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    pts.dedup();
    if pts.len() < 2 {
        return None;
    }
    let a = pts.iter().map(|(p, v)| p * v).sum::<f64>() / pts.iter().map(|(p, _)| p * p).sum::<f64>();
    if pts.iter().any(|(p, v)| (v / a - p).abs() > 3.0) {
        return None;
    }
    let step = pts.iter().map(|(_, v)| v.abs()).fold(f64::MAX, f64::min);
    if !nice(step) || pts.iter().any(|(_, v)| (v.abs() / step - round_even(v.abs() / step)).abs() > 0.01) {
        return None;
    }
    Some(Line { a, b: 0.0, step: Some(step), how: format!("{} numbers and the axes crossing at 0", pts.len()) })
}

// ---------------------------------------------------------------- one axis, then both

/// True when this axis's values grow the usual way: x to the right, y upward.
fn runs_right(ax: &Axes, x_axis: bool, line: &Line) -> bool {
    let o = ax.origin();
    let moved = if x_axis { ax.oblique([o[0] + 10.0, o[1]])[0] } else { ax.oblique([o[0], o[1] - 10.0])[1] };
    line.a * moved > 0.0
}

/// The scale of both axes: (x line, y line), or None when either axis has none.
pub fn fit_scale(ax: &Axes, labels: &[Label], ticks: &[Pt], crossing: bool, opt: &ScaleOptions) -> Option<(Line, Line)> {
    let tick_st: Vec<Pt> = ticks.iter().map(|t| ax.oblique(*t)).collect();
    let rows = assign_labels(ax, labels, crossing);
    let mut out: Vec<Option<Line>> = Vec::new();
    for (x_axis, row) in [(true, &rows.x), (false, &rows.y)] {
        let (along, across) = if x_axis { (0, 1) } else { (1, 0) };
        // each number is placed at the tick it belongs to (or at its own centre when there is none)
        let pairs: Vec<Pair> = row
            .iter()
            .map(|(i, st)| {
                let mut pos = st[along];
                let mut best = f64::MAX;
                for ts in &tick_st {
                    if (ts[along] - st[along]).abs() < 12.0 && (ts[across] - st[across]).abs() < 40.0 {
                        let d = (ts[along] - st[along]).abs() + 0.1 * (ts[across] - st[across]).abs();
                        if d < best {
                            (best, pos) = (d, ts[along]);
                        }
                    }
                }
                (pos, labels[*i].value)
            })
            .collect();
        let mut on_axis: Vec<f64> = tick_st.iter().filter(|ts| ts[across].abs() < 12.0).map(|ts| ts[along]).collect();
        on_axis.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let fit = |prs: &[Pair]| -> Option<Line> {
            let mut line = robust_line(prs);
            if line.is_none() && opt.on("two_ticks") {
                line = two_with_ticks(prs, &on_axis, crossing, opt);
            }
            line.filter(|l| !opt.on("multiples") || multiples_of_step(l, prs))
        };
        let mut line = fit(&pairs);
        // An axis whose numbers grow the WRONG way (x leftward, y downward). If most of its numbers
        // were read with a minus sign, the signs are marks beside the numbers (a tick dash before
        // each one): fit again with every sign turned. Without minus signs the axis really is drawn
        // reversed, and it stays as read.
        if let Some(l) = &line {
            if opt.on("mend") && !runs_right(ax, x_axis, l) {
                let on: Vec<f64> = pairs.iter().filter(|(p, v)| l.a.abs() > 0.0 && ((v - l.b) / l.a - p).abs() <= 6.0).map(|(_, v)| *v).collect();
                let minus = on.iter().filter(|v| **v < 0.0).count() as f64;
                if minus >= 0.6 * on.len().max(1) as f64 {
                    let turned: Vec<Pair> = pairs.iter().map(|(p, v)| (*p, -*v)).collect();
                    line = fit(&turned).filter(|t| runs_right(ax, x_axis, t)).map(|mut t| {
                        t.how += ", minus signs dropped (marks beside the numbers)";
                        t
                    });
                }
            }
        }
        out.push(line);
    }
    let y = out.pop()??;
    let x = out.pop()??;
    Some((x, y))
}

/// The grid step of one axis: the smallest gap between its printed numbers.
pub fn axis_step(values: &[f64]) -> f64 {
    let mut vals = values.to_vec();
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    vals.dedup();
    let step = vals.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 1e-9).fold(f64::MAX, f64::min);
    if step == f64::MAX { 1.0 } else { step }
}

/// From-to of the drawn frame along one axis, in graph units: the frame's corners, pulled to the
/// outermost printed number when that is within a third of a step, rounded to a tenth of a step.
pub fn span(lo: f64, hi: f64, values: &[f64], step: f64) -> [f64; 2] {
    let (mut lo, mut hi) = (lo, hi);
    if !values.is_empty() {
        let (least, most) = (values.iter().cloned().fold(f64::MAX, f64::min), values.iter().cloned().fold(f64::MIN, f64::max));
        if 0.0 < least - lo && least - lo <= 0.3 * step {
            lo = least;
        }
        if 0.0 < hi - most && hi - most <= 0.3 * step {
            hi = most;
        }
    }
    let q = |v: f64| (round_even(v / (step / 10.0)) * (step / 10.0) * 1e6).round() / 1e6 + 0.0;
    [q(lo), q(hi)]
}
