//! Scene in, points out: zeros, turning points and y-crossings of every curve.
//!
//! Step 1 of this crate is a faithful port of the Python reader's point reading
//! (rules.py, the loop over curve tracks), so that the two give the same answers
//! on every scene. Only then are single decisions replaced, each behind an option, each measured.
//!
//! How fast is this? A track has a few hundred points and every pass below walks it once, so the
//! work grows in step with the number of curve points: a few thousand simple operations per
//! picture, well under a millisecond.

use crate::scene::{Points, Scene};

/// How to decide what happens where a curve stops near an axis (where the reader went wrong most).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EndRule {
    /// Exactly what the Python reader does.
    Python,
    /// Never add a zero or y-crossing at a curve's end (to measure how much the rule matters).
    Never,
    /// Python's rule, plus: an end that is not yet ON the axis line must be heading for it and,
    /// carried straight on, reach it within `reach` times the touch distance. A tail that flattens
    /// out beside the axis (an asymptote) would need a long way to get there, so it is no zero.
    Reach(f64),
}

/// Every decision that can be tried another way sits here, so the bench can switch one thing at a
/// time. The defaults are the Python reader's values.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub end_rule: EndRule,
    /// A curve end counts as meeting the y-axis when it stops within this many touch distances of it.
    pub y_gap: f64,
    /// ... or, when set, within this many pixels (a fixed distance, whatever the picture's size).
    pub y_gap_px: Option<f64>,
    /// How many neighbouring points are averaged before looking for turns (odd number).
    pub smooth: usize,
    /// A turn needs a rise and a fall of at least this many pixels.
    pub prom: f64,
    /// A turn narrower than this many pixels across (from where it has risen `prom` to where it has
    /// fallen `prom` again) is a spike, not a turning point. 0 = no such test.
    pub min_width: f64,
    /// Where a turn is comes from the smoothed track, but how HIGH it is can be read off the points
    /// as traced: averaging 7 neighbours shaves the top off a sharp peak. 0 = smoothed height (Python);
    /// N = the highest (lowest, for a valley) traced point within N points of the turn.
    pub raw_height: usize,
    /// A turn within this many pixels of ANOTHER curve is dropped: where two curves cross, the
    /// tracing can hop from one to the other and the hop looks like a corner. 0 = no such test.
    pub crossing: f64,
    /// Read turns and crossings from a SMOOTH CURVE FITTED to the track instead of from the track's
    /// own jagged points. The number is the fit's reach to each side, in percent of the
    /// picture's longer side. 0 = off (the 7-point average above).
    pub fit: f64,
    /// A curve that ENDS a little short of the origin while heading straight at it (a square root
    /// drawn from 0: its first pixels are hidden under the axis lines) goes through the origin.
    /// The number is how far the end may be, in touch distances. 0 = off.
    pub origin_aim: f64,
    /// (set by `read` from `fit` and the picture's size: the reach in pixels)
    pub fit_px: f64,
    /// How many times the fit is redone with outlying points given less say (0 = a plain fit).
    pub fit_robust: usize,
    /// FUNCTION FIRST (funcread.rs). A line whose heights are a fitted function's is smooth, so it
    /// can be read by the same rule the answers were made with: a turn counts when the curve rises
    /// and falls by `fn_prom` pixels around it, with no averaging first, and it may sit as close as
    /// `fn_edge` pixels to the line's end. (For a traced line the averaging and a wide margin at
    /// the ends are needed against jagged pixels and hooks.) fn_prom 0 = clean lines are read like
    /// traced ones.
    pub fn_prom: f64,
    pub fn_edge: f64,
    /// For a line that carries a function: a turn close to the line's end is kept when the curve
    /// has come back from it by at least this many pixels before the line ends (0 = off; then
    /// every turn within 3% of the line's width from an end is dropped as "the end of the curve").
    pub fn_end: f64,
    /// Set by `read` for one line at a time: the value of `fn_end` when that line carries a function.
    pub end_back: f64,
    /// (set by `for_clean`: this line is clean)
    pub clean: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { end_rule: EndRule::Python, y_gap: 1.0, y_gap_px: None, smooth: 7, prom: 4.0, min_width: 0.0, raw_height: 0, crossing: 0.0, fit: 0.0, fit_px: 0.0, fit_robust: 2, origin_aim: 0.0, fn_prom: 0.0, fn_edge: 2.0, fn_end: 0.0, end_back: 0.0, clean: false }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Turn {
    Peak,
    Valley,
}

/// Python's round(v, 2); and the notebook's rounding to a tenth of a grid step.
fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0 + 0.0
}

fn round_to(v: f64, step: f64) -> f64 {
    let q = step / 10.0;
    (((v / q).round() * q) * 1e6).round() / 1e6 + 0.0
}

impl Options {
    /// The settings that have earned their place so far. Everything else stays at the Python reader's value.
    pub fn kept() -> Self {
        Options { end_rule: EndRule::Reach(1.0), raw_height: 2, ..Options::default() }
    }

    /// The same settings for a line whose heights are a fitted function's (see `fn_prom`).
    pub fn for_clean(self) -> Self {
        if self.fn_prom > 0.0 { Options { clean: true, prom: self.fn_prom, smooth: 1, raw_height: 0, ..self } } else { self }
    }
}

/// A smooth curve through a jagged track: at every point, the best-fitting PARABOLA through its
/// neighbours within `reach` pixels (nearer neighbours count more), and the fitted value there.
///
/// Why a parabola and not an average: an average of neighbours always lies below a peak's top and
/// shaves it off; a parabola can bend, so it keeps the peak where it is. Why "robust": a dot, a
/// label or a crossing line pushes a few points off the curve. After a first fit, each point's
/// distance from the fit is measured, points far off are given less say, and the fit is redone.
/// (The method is known as LOWESS: locally weighted regression.)
///
/// How fast: each of n points fits its neighbours, about 2 * reach of them, so n * 2 * reach
/// steps: a track of 600 points with a reach of 20 is about 24,000 small steps, times the redos.
fn smooth_fit(c: &[f64], v: &[f64], reach: f64, redo: usize) -> Vec<f64> {
    let n = c.len();
    let mut say = vec![1.0; n]; // how much each point counts (lowered for outliers)
    let mut fit = v.to_vec();
    for round in 0..=redo {
        let (mut a, mut b) = (0usize, 0usize);
        for i in 0..n {
            while c[i] - c[a] > reach {
                a += 1;
            }
            while b + 1 < n && c[b + 1] - c[i] <= reach {
                b += 1;
            }
            // weighted least squares for v = p0 + p1*d + p2*d*d, d = distance along from point i
            let mut s = [0.0f64; 5]; // sums of w * d^k
            let mut r = [0.0f64; 3]; // sums of w * v * d^k
            for j in a..=b {
                let d = (c[j] - c[i]) / reach;
                let near = (1.0 - d.abs().powi(3)).max(0.0).powi(3); // "tricube": 1 at the point, 0 at the reach
                let w = near * say[j];
                let (d2, wv) = (d * d, w * v[j]);
                s[0] += w;
                s[1] += w * d;
                s[2] += w * d2;
                s[3] += w * d2 * d;
                s[4] += w * d2 * d2;
                r[0] += wv;
                r[1] += wv * d;
                r[2] += wv * d2;
            }
            // solve the 3 by 3 system for p0 (the fitted value at d = 0) by Cramer's rule
            let det = s[0] * (s[2] * s[4] - s[3] * s[3]) - s[1] * (s[1] * s[4] - s[3] * s[2]) + s[2] * (s[1] * s[3] - s[2] * s[2]);
            let det0 = r[0] * (s[2] * s[4] - s[3] * s[3]) - s[1] * (r[1] * s[4] - s[3] * r[2]) + s[2] * (r[1] * s[3] - s[2] * r[2]);
            fit[i] = if det.abs() > 1e-9 * s[0].powi(3).max(1e-30) { det0 / det } else if s[0] > 0.0 { r[0] / s[0] } else { v[i] };
        }
        if round == redo {
            break;
        }
        // outliers: distances from the fit, measured against their own middle value
        let mut res: Vec<f64> = (0..n).map(|i| (v[i] - fit[i]).abs()).collect();
        let mut sorted = res.clone();
        sorted.sort_by(|x, y| x.partial_cmp(y).unwrap());
        let scale = (6.0 * sorted[n / 2]).max(1.0); // at least a pixel: pixel steps are not outliers
        for i in 0..n {
            let u = (res[i] / scale).min(1.0);
            say[i] = (1.0 - u * u).powi(2);
        }
        res.clear();
    }
    fit
}

/// Zeros, touches and turning points of one track, measured in pixels.
/// pts: (c, m). v = v_sign * m grows with graph y; v0 is where y = 0.
/// - a crossing counts only when the curve goes from more than `band` pixels on one side of the
///   axis to more than `band` on the other;
/// - a turn counts only when the curve rises and falls by at least `prom` pixels around it.
fn px_features(pts: &[[f64; 2]], v_sign: f64, v0: f64, opt: &Options) -> (Vec<f64>, Vec<f64>, Vec<(Turn, f64, f64)>) {
    let (band, prom) = (2.0, opt.prom);
    let half = (opt.smooth / 2) as isize;
    let n = pts.len();
    let c: Vec<f64> = pts.iter().map(|p| p[0]).collect();
    let raw: Vec<f64> = pts.iter().map(|p| v_sign * p[1]).collect();
    let traced = raw.clone();
    // smoothing: the mean of 7 neighbours, the ends repeated (pixel steps are jagged)
    let v: Vec<f64> = if n >= 5 {
        (0..n)
            .map(|i| {
                let mut sum = 0.0;
                for k in -half..=half {
                    let j = (i as isize + k).clamp(0, n as isize - 1) as usize;
                    sum += raw[j];
                }
                sum / (2 * half + 1) as f64
            })
            .collect()
    } else {
        raw
    };
    let v = if opt.fit_px > 0.0 && n >= 8 { smooth_fit(&c, &traced, opt.fit_px, opt.fit_robust) } else { v };
    let mut zeros = Vec::new();
    let (mut state, mut last_i) = (0i32, 0usize);
    for i in 0..n {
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
    let mut turns: Vec<(Turn, usize)> = Vec::new();
    let (mut lo_i, mut hi_i, mut direction) = (0usize, 0usize, 0i32);
    for i in 1..n {
        if v[i] > v[hi_i] {
            hi_i = i;
        }
        if v[i] < v[lo_i] {
            lo_i = i;
        }
        if direction >= 0 && v[hi_i] - v[i] >= prom && hi_i > 0 {
            if direction == 1 || v[hi_i] - v[0] >= prom {
                turns.push((Turn::Peak, hi_i));
            }
            direction = -1;
            lo_i = i;
        } else if direction <= 0 && v[i] - v[lo_i] >= prom && lo_i > 0 {
            if direction == -1 || v[0] - v[lo_i] >= prom {
                turns.push((Turn::Valley, lo_i));
            }
            direction = 1;
            hi_i = i;
        }
    }
    let (mut out_turns, mut touches) = (Vec::new(), Vec::new());
    let width = if n > 0 { c[n - 1] - c[0] } else { 0.0 };
    for (kind, i) in turns {
        let margin = if opt.clean { opt.fn_edge } else { (0.03 * width).max(4.0) };
        if (c[i] - c[0]).min(c[n - 1] - c[i]) < margin {
            // Close to the end of the drawn curve. Usually that is where the curve simply stops.
            // But a line that carries a function is smooth right up to its end, so there it can
            // be told: has the curve come back from the turn by a few pixels before it ends
            // (a real peak just inside the picture's edge), or not (the curve stops at its top)?
            let end = if c[i] - c[0] < c[n - 1] - c[i] { 0 } else { n - 1 };
            if !(opt.end_back > 0.0 && (v[end] - v[i]).abs() >= opt.end_back) {
                continue;
            }
        }
        let ext = v[i];
        if opt.min_width > 0.0 {
            // how wide is the bump? walk out on each side until the curve has moved `prom` away
            let (mut a, mut b) = (i, i);
            while a > 0 && (v[a] - ext).abs() < prom {
                a -= 1;
            }
            while b < n - 1 && (v[b] - ext).abs() < prom {
                b += 1;
            }
            let reached_both = (v[a] - ext).abs() >= prom && (v[b] - ext).abs() >= prom;
            if reached_both && c[b] - c[a] < opt.min_width {
                continue; // a spike: a label, a dot or a crossing line nudged the track
            }
        }
        let (mut j0, mut j1) = (i, i);
        while j0 > 0 && (v[j0 - 1] - ext).abs() <= 0.6 {
            j0 -= 1;
        }
        while j1 < n - 1 && (v[j1 + 1] - ext).abs() <= 0.6 {
            j1 += 1;
        }
        let cc = (c[j0] + c[j1]) / 2.0;
        if (ext - v0).abs() <= band {
            touches.push(cc);
        }
        let mut height = ext;
        if opt.raw_height > 0 {
            let (a, b) = (i.saturating_sub(opt.raw_height), (i + opt.raw_height).min(n - 1));
            let near = &traced[a..=b];
            height = match kind {
                Turn::Peak => near.iter().cloned().fold(f64::MIN, f64::max),
                Turn::Valley => near.iter().cloned().fold(f64::MAX, f64::min),
            };
        }
        out_turns.push((kind, cc, height));
    }
    zeros.retain(|z| !touches.iter().any(|t| (z - t).abs() < 3.0));
    (zeros, touches, out_turns)
}

/// The points one traced line gave, before the notebook's rounding to a tenth of a grid step
/// (values rounded to two decimals, as the app's own reader gives them).
#[derive(Debug, Clone, Default)]
pub struct LinePoints {
    /// Which of `scene.tracks` this is.
    pub track: usize,
    /// Where it crosses or touches the x-axis, smallest first.
    pub zeros: Vec<f64>,
    /// "peak" or "valley", and where.
    pub turns: Vec<(&'static str, [f64; 2])>,
    pub y_crossing: Option<f64>,
    /// A level dashed piece: a guide line or an asymptote. Its points are not said.
    pub guide: bool,
}

/// A scene's reading line by line, and its dots.
#[derive(Debug, Clone, Default)]
pub struct Reading {
    pub lines: Vec<LinePoints>,
    pub dots: Vec<[f64; 2]>,
}

/// The points of a scene as Math Notebook would say them, or None when nothing was read.
pub fn read(scene: &Scene, opt: Options) -> Option<Points> {
    let reading = read_lines(scene, opt)?;
    let steps = scene.steps.as_ref()?;
    let mut out = Points::default();
    for line in reading.lines.iter().filter(|l| !l.guide) {
        for z in &line.zeros {
            out.zeros.push([r2(round_to(*z, steps.x)), 0.0]);
        }
        for (_, t) in &line.turns {
            out.turning_points.push([r2(round_to(t[0], steps.x)), r2(round_to(t[1], steps.y))]);
        }
        if let Some(y) = line.y_crossing {
            out.y_crossings.push([0.0, r2(round_to(y, steps.y))]);
        }
    }
    out.dots = reading.dots;
    Some(out)
}

/// The same reading, line by line (Math Notebook gives each point to its own curve).
pub fn read_lines(scene: &Scene, opt: Options) -> Option<Reading> {
    if scene.status != "estimated" {
        return None;
    }
    let scale = scene.scale.as_ref()?;
    let steps = scene.steps.as_ref()?;
    let size = scene.size?;
    let origin = scene.origin?;
    let (x_dir, y_dir) = (scene.x_dir?, scene.y_dir?);
    let frame = scene.frame?;
    let cross = scene.cross.unwrap_or(false);
    let (xa, xb, ya, yb) = (scale.xa, scale.xb, scale.ya, scale.yb);
    let v_sign = if ya > 0.0 { 1.0 } else { -1.0 };
    let v0 = v_sign * (0.0 - yb) / ya;
    let s_zero = (0.0 - xb) / xa;
    let big = size[0].max(size[1]);
    let touch_px = (0.015 * big).max(4.0);
    let bump_r = (0.02 * big).max(8.0);
    let sy = ya.abs();
    let pixel = |p: &[f64; 2]| -> [f64; 2] {
        [origin[0] + p[0] * x_dir[0] + p[1] * y_dir[0], origin[1] + p[0] * x_dir[1] + p[1] * y_dir[1]]
    };
    let bumps: Vec<[f64; 2]> = scene
        .marks
        .iter()
        .filter(|m| matches!(m.kind.as_str(), "filled_dot" | "open_dot" | "arrow_tip") && !m.marker)
        .map(|m| m.st)
        .collect();
    let span_y = scene.axis_span.as_ref().map(|s| s.y[1] - s.y[0]).unwrap_or(0.0);

    // Sequence plots, slope fields and charts that got past the checker come out as dozens of short
    // "curves"; real graphs stayed at 16 or fewer.
    if scene.tracks.len() > 20 {
        return None;
    }
    let mut opt = opt;
    opt.fit_px = opt.fit / 100.0 * big;
    let mut out = Reading::default();
    // for the dots: every track's two ends in the picture, and each curve's start, end and samples
    let mut track_ends: Vec<[f64; 2]> = Vec::new();
    let mut shapes: Vec<([f64; 2], [f64; 2], Vec<[f64; 2]>)> = Vec::new();
    for (ti, track) in scene.tracks.iter().enumerate() {
        let tr = &track.pts;
        if tr.is_empty() {
            continue;
        }
        let n = tr.len();
        // a dot or an arrowhead drawn on the line bulges it: left out when looking for turns
        let tr_f: Vec<[f64; 2]> = tr
            .iter()
            .filter(|p| !bumps.iter().any(|b| (p[0] - b[0]).abs() <= bump_r && (p[1] - b[1]).abs() <= bump_r))
            .copied()
            .collect();
        // a line that carries a function is smooth: read with the settings for clean lines
        let mut topt = if track.clean { opt.for_clean() } else { opt };
        if track.clean && track.fit.is_some() {
            topt.end_back = opt.fn_end;
        }
        let (_, _, tv) = px_features(if tr_f.len() >= 8 && !track.clean { &tr_f } else { tr }, v_sign, v0, &topt);
        let (mut zc, mut tc, _) = px_features(tr, v_sign, v0, &topt);
        let known = |c: f64, zc: &Vec<f64>, tc: &Vec<f64>| zc.iter().chain(tc.iter()).any(|z| (c - z).abs() <= 4.0);
        let head = &tr[..n.min(12)];
        let tail = &tr[n.saturating_sub(12)..];

        // --- the END of a curve on the x-axis ---
        let arrives = |seg: &[[f64; 2]]| {
            let vs: Vec<f64> = seg.iter().map(|p| v_sign * p[1]).collect();
            vs.iter().cloned().fold(f64::MIN, f64::max) - vs.iter().cloned().fold(f64::MAX, f64::min) >= 3.0
        };
        let cut = |end: &[f64; 2]| {
            let p = pixel(end);
            cross && (p[0] <= frame[0] + 6.0 || p[0] >= frame[2] - 6.0)
        };
        if opt.end_rule != EndRule::Never {
            for (end, seg, first) in [(&tr[0], head, true), (&tr[n - 1], tail, false)] {
                if !((v_sign * end[1] - v0).abs() <= touch_px && arrives(seg) && !cut(end) && !known(end[0], &zc, &tc)) {
                    continue;
                }
                if let EndRule::Reach(reach) = opt.end_rule {
                    // d: how far the end is from the axis; slope: how fast the curve was closing in on
                    // it, in pixels of height per pixel across, over its last points
                    let d = v_sign * end[1] - v0;
                    let far = if first { seg[seg.len() - 1] } else { seg[0] }; // the other end of the last stretch
                    let run = (end[0] - far[0]).abs().max(1.0);
                    let slope = (v_sign * end[1] - v_sign * far[1]) / run; // change of height coming INTO the end
                    let on_line = d.abs() <= 2.0;
                    let heading = (d > 0.0 && slope < 0.0) || (d < 0.0 && slope > 0.0);
                    let travel = if heading && slope.abs() > 1e-6 { d.abs() / slope.abs() } else { f64::MAX };
                    if !on_line && travel > reach * touch_px {
                        continue;
                    }
                }
                zc.push(end[0]);
            }
        }
        // --- through the origin ---
        let near0 = tr.iter().map(|p| (p[0] - s_zero).hypot(v_sign * p[1] - v0)).fold(99.0, f64::min);
        let flat_share = tr.iter().filter(|p| (v_sign * p[1] - v0).abs() <= 3.0).count() as f64 / n as f64;
        let reach = touch_px.max(6.0);
        let mut through_origin = near0 <= reach && flat_share < 0.5;
        if !through_origin && n >= 8 {
            let first6: Vec<[f64; 2]> = tr[..6].to_vec();
            let last6: Vec<[f64; 2]> = tr[n - 6..].iter().rev().copied().collect();
            for seg in [first6, last6] {
                let ([c1, m1], [c2, m2]) = (seg[0], seg[seg.len() - 1]);
                if c2 == c1 || (c1 - s_zero).abs() > reach {
                    continue;
                }
                let m_at0 = m1 + (m2 - m1) / (c2 - c1) * (s_zero - c1);
                if (v_sign * m_at0 - v0).abs() <= touch_px && flat_share < 0.5 {
                    through_origin = true;
                }
            }
        }
        if !through_origin && opt.origin_aim > 0.0 && n >= 8 {
            for (end, far) in [(tr[0], tr[5.min(n - 1)]), (tr[n - 1], tr[n.saturating_sub(6)])] {
                // from the end to the origin, and the way the curve was going as it reached its end
                let to = [s_zero - end[0], v_sign * v0 - end[1]];
                let going = [end[0] - far[0], end[1] - far[1]];
                let (d, g) = (to[0].hypot(to[1]), going[0].hypot(going[1]));
                if d <= opt.origin_aim * touch_px && d > 0.0 && g > 0.0 {
                    let cos = (to[0] * going[0] + to[1] * going[1]) / (d * g);
                    if cos >= 0.9 {
                        through_origin = true;
                    }
                }
            }
        }
        if through_origin && !known(s_zero, &zc, &tc) {
            zc.push(s_zero);
        }
        // a valley or peak within 4 pixels of y = 0 touches the axis
        for (_, cc, vv) in &tv {
            if (vv - v0).abs() <= 4.0 && !known(*cc, &zc, &tc) {
                tc.push(*cc);
            }
        }
        let mut zeros: Vec<f64> = zc.iter().chain(tc.iter()).map(|z| xa * z + xb).collect();
        zeros.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut turns: Vec<(&'static str, [f64; 2])> = Vec::new();
        for (kind, cc, vv) in &tv {
            if opt.crossing > 0.0 {
                let m_turn = v_sign * vv;
                let other_near = scene.tracks.iter().filter(|o| !std::ptr::eq(*o, track)).any(|o| {
                    o.pts.iter().any(|q| (q[0] - cc).hypot(q[1] - m_turn) <= opt.crossing)
                });
                if other_near {
                    continue;
                }
            }
            let mut at = [xa * cc + xb, ya * (v_sign * vv) + yb];
            if tc.iter().any(|z| (at[0] - (xa * z + xb)).abs() < 1e-9) {
                at[1] = 0.0;
            }
            turns.push((if *kind == Turn::Peak { "peak" } else { "valley" }, [r2(at[0]), r2(at[1])]));
        }
        let mut crosses_x: Vec<f64> = zeros.iter().map(|z| r2(*z)).collect();

        // --- the y-crossing ---
        let mut g: Vec<[f64; 2]> = tr.iter().map(|p| [xa * p[0] + xb, ya * p[1] + yb]).collect();
        let mut pix: Vec<[f64; 2]> = tr.iter().map(pixel).collect();
        track_ends.push(pix[0]);
        track_ends.push(pix[n - 1]);
        if g[0][0] > g[n - 1][0] {
            g.reverse();
            pix.reverse();
        }
        shapes.push((
            [r2(g[0][0]), r2(g[0][1])],
            [r2(g[n - 1][0]), r2(g[n - 1][1])],
            g.iter().step_by((n / 200).max(1)).map(|p| [(p[0] * 1e4).round() / 1e4, (p[1] * 1e4).round() / 1e4]).collect(),
        ));
        let mut y0: Option<f64> = None;
        for w in g.windows(2) {
            let ([xa_, ya_], [xb_, yb_]) = (w[0], w[1]);
            if xa_ != xb_ && xa_.min(xb_) <= 0.0 && 0.0 <= xa_.max(xb_) {
                y0 = Some(ya_ + (yb_ - ya_) * (0.0 - xa_) / (xb_ - xa_));
                break;
            }
        }
        if y0.is_none() && through_origin {
            y0 = Some(0.0);
        }
        if y0.is_none() && opt.end_rule != EndRule::Never {
            // starts or ends on the y-axis, unless it runs along it (1/x, ln x)
            let upright = |seg: &[[f64; 2]], first: bool| -> bool {
                let q: Vec<[f64; 2]> = if first { seg.iter().rev().copied().collect() } else { seg.to_vec() };
                let l = q.len();
                if (q[l - 1][1] - q[0][1]).abs() < 3.0 * (q[l - 1][0] - q[0][0]).abs().max(1.0) {
                    return false;
                }
                let p = pixel(&q[l - 1]);
                if p[1] <= frame[1] + touch_px || p[1] >= frame[3] - touch_px || l < 12 {
                    return true;
                }
                let far = (q[5][1] - q[0][1]).abs() / (q[5][0] - q[0][0]).abs().max(1.0);
                let near = (q[l - 1][1] - q[6][1]).abs() / (q[l - 1][0] - q[6][0]).abs().max(1.0);
                near >= 1.25 * far
            };
            for (end, seg, first) in [(&tr[0], head, true), (&tr[n - 1], tail, false)] {
                let gap = opt.y_gap_px.unwrap_or(opt.y_gap * touch_px);
                if (end[0] - s_zero).abs() <= gap && !upright(seg, first) {
                    let q: Vec<[f64; 2]> = if first { seg.iter().rev().copied().collect() } else { seg.to_vec() };
                    let l = q.len();
                    let slope = if q[l - 1][0] != q[0][0] { (q[l - 1][1] - q[0][1]) / (q[l - 1][0] - q[0][0]) } else { 0.0 };
                    y0 = Some(ya * (end[1] + slope * (s_zero - end[0])) + yb);
                    break;
                }
            }
        }
        let mut crosses_y = y0.map(r2);
        // a dot drawn on the curve where it meets an axis marks that crossing
        for m in &scene.marks {
            if (m.kind != "filled_dot" && m.kind != "open_dot") || m.marker {
                continue;
            }
            let d = pix.iter().map(|p| (p[0] - m.x).hypot(p[1] - m.y)).fold(f64::MAX, f64::min);
            if d > 6.0 {
                continue;
            }
            let (gx, gy) = (xa * m.st[0] + xb, ya * m.st[1] + yb);
            if (v_sign * m.st[1] - v0).abs() <= 3.0 && !crosses_x.iter().any(|z| (gx - z).abs() <= 0.1 * steps.x) {
                crosses_x.push(r2(gx));
                crosses_x.sort_by(|a, b| a.partial_cmp(b).unwrap());
            }
            if (m.st[0] - s_zero).abs() <= 3.0 {
                crosses_y = Some(r2(gy));
            }
        }

        // --- as Math Notebook says it ---
        // a level dashed piece is a guide line or an asymptote, not a curve with crossings
        let ms: Vec<f64> = tr.iter().map(|p| p[1]).collect();
        let m_range = ms.iter().cloned().fold(f64::MIN, f64::max) - ms.iter().cloned().fold(f64::MAX, f64::min);
        let mut cols: Vec<i64> = tr.iter().map(|p| p[0].round() as i64).collect();
        cols.sort();
        cols.dedup();
        let coverage = cols.len() as f64 / ((cols[cols.len() - 1] - cols[0] + 1) as f64).max(1.0);
        let dashed = track.dashed_share > 0.5 || (m_range <= 3.0 && coverage < 0.8);
        let start = [round_to(r2(g[0][0]), steps.x), round_to(r2(g[0][1]), steps.y)];
        let end = [round_to(r2(g[n - 1][0]), steps.x), round_to(r2(g[n - 1][1]), steps.y)];
        let _ = (start, end, sy);
        let mut guide = false;
        if dashed && turns.is_empty() {
            let stride = (n / 200).max(1);
            let mut ys: Vec<f64> = g.iter().step_by(stride).map(|p| (p[1] * 1e4).round() / 1e4).collect();
            ys.push(start[1]);
            ys.push(end[1]);
            let range = ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min);
            guide = range <= 0.02 * span_y;
        }
        out.lines.push(LinePoints { track: ti, zeros: crosses_x, turns, y_crossing: crosses_y, guide });
    }
    if !scene.built {
        // a scene whose axes Python found: its dots are passed through from Python's reading
        if let Some(py) = &scene.python {
            out.dots = py.dots.clone();
        }
        return Some(out);
    }
    // --- the dots ---
    // An arrowhead at a curve's end was often taken for a solid dot. The pixel finder is unsure of
    // those, so a solid dot it is under 70% sure of AT a curve's outer end is dropped. (Outer: a big
    // dot drawn on a line splits it, and the two pieces' ends meet at the dot; those are not outer.)
    let outer: Vec<[f64; 2]> = track_ends
        .iter()
        .enumerate()
        .filter(|(i, e)| !track_ends.iter().enumerate().any(|(j, f)| j != *i && (e[0] - f[0]).hypot(e[1] - f[1]) <= 2.5 * bump_r))
        .map(|(_, e)| *e)
        .collect();
    let sx = xa.abs();
    for m in &scene.marks {
        let solid = m.kind == "filled_dot";
        if !(solid || m.kind == "open_dot") || m.on_text {
            continue;
        }
        if solid && m.sure < 0.7 && outer.iter().any(|e| (m.x - e[0]).hypot(m.y - e[1]) <= bump_r) {
            continue;
        }
        let (x, y) = (r2(xa * m.st[0] + xb), r2(ya * m.st[1] + yb));
        // An open dot is a hole or an open end of a curve, so it lies near one (distances in
        // pixels): an "open dot" far from every curve was part of a letter.
        let dist = |p: &[f64; 2]| ((x - p[0]) / sx).hypot((y - p[1]) / sy);
        if !solid && !shapes.iter().any(|(a, b, mid)| dist(a) <= 20.0 || dist(b) <= 20.0 || mid.iter().any(|p| dist(p) <= 10.0)) {
            continue;
        }
        out.dots.push([x, y]);
    }
    Some(out)
}
