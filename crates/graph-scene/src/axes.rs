//! Finding the two axis lines in the class map (which pixels the network marked "axis").
//!
//! A faithful port of the Python reader (rules.py: _best_line, find_axes,
//! coloured_axes, axes_cross, _axis_band, _char_height, _frame).
//!
//! The idea, in one paragraph: an axis is the straight line that passes through the most axis
//! pixels. We do not know its exact tilt (a photo or a scan may be turned a little), so we TRY
//! tilts: every quarter of a degree from -6 to +6. For one tilt, each pixel is given one number:
//! how far it lies from a line of that tilt through the corner of the picture. Pixels on the same
//! line get the same number. Count how many pixels share each number (a histogram); the fullest
//! bar is the best line of that tilt. The tilt with the fullest bar of all wins. This is a small
//! "Hough transform", the classic way to find lines.
//!
//! How fast: 49 tilts times the number of axis pixels (a few thousand), each one multiply-and-add,
//! done once for the x-axis and once for the y-axis: about a million simple steps, under a
//! millisecond.

use crate::scene::Label;
use crate::trace::{AXIS, CURVE, DASHED, GRID, Pixels, median, round_even};

type Pt = [f64; 2];

/// The two axis lines. A line is held as a direction along it (`dir`), a direction square to it
/// (`normal`), and how far along the normal it lies from the picture's corner (`off`).
#[derive(Debug, Clone, Copy)]
pub struct Axes {
    pub x_dir: Pt,
    pub x_normal: Pt,
    pub x_off: f64,
    pub y_dir: Pt,
    pub y_normal: Pt,
    pub y_off: f64,
}

impl Axes {
    /// The pixel where the two lines meet. Two lines, two unknowns (x and y): solved by hand with
    /// the rule for a 2 by 2 system (Cramer's rule).
    pub fn origin(&self) -> Pt {
        solve2([self.x_normal, self.y_normal], [self.x_off, self.y_off])
    }

    /// A pixel's place measured ALONG the two axes from the origin: (s, t), with
    /// pixel = origin + s * x_dir + t * y_dir. Every later rule works in (s, t), so a slightly
    /// turned picture is read the same as a straight one.
    pub fn oblique(&self, p: Pt) -> Pt {
        let o = self.origin();
        let (dx, dy) = (p[0] - o[0], p[1] - o[1]);
        let det = self.x_dir[0] * self.y_dir[1] - self.y_dir[0] * self.x_dir[1];
        [(dx * self.y_dir[1] - self.y_dir[0] * dy) / det, (self.x_dir[0] * dy - self.x_dir[1] * dx) / det]
    }
}

/// Solve  rows[0] . p = b[0],  rows[1] . p = b[1]  for the point p.
fn solve2(rows: [Pt; 2], b: [f64; 2]) -> Pt {
    let det = rows[0][0] * rows[1][1] - rows[0][1] * rows[1][0];
    [(b[0] * rows[1][1] - rows[0][1] * b[1]) / det, (rows[0][0] * b[1] - b[0] * rows[1][0]) / det]
}

/// Every pixel of the wanted classes as (x, y), row by row.
fn pixels_of(px: &Pixels, want: impl Fn(u8) -> bool) -> Vec<Pt> {
    let mut out = Vec::new();
    for y in 0..px.h {
        for x in 0..px.w {
            if want(px.seg[y * px.w + x]) {
                out.push([x as f64, y as f64]);
            }
        }
    }
    out
}

/// The straight line through the most points, nearly level (`horizontal`) or nearly upright:
/// (direction, normal, offset along the normal, how many points support it).
fn best_line(pts: &[Pt], horizontal: bool, max_deg: f64) -> Option<(Pt, Pt, f64, usize)> {
    if pts.len() < 10 {
        return None;
    }
    let mut best: Option<(Pt, Pt, f64, usize)> = None;
    let tilts = ((2.0 * max_deg + 1e-9) / 0.25).ceil() as usize;
    let mut proj = vec![0.0; pts.len()];
    for i in 0..tilts {
        let a = (-max_deg + 0.25 * i as f64).to_radians();
        let d = if horizontal { [a.cos(), a.sin()] } else { [-a.sin(), a.cos()] };
        let n = [-d[1], d[0]];
        let mut lowest = f64::MAX;
        for (k, p) in pts.iter().enumerate() {
            proj[k] = p[0] * n[0] + p[1] * n[1];
            lowest = lowest.min(proj[k]);
        }
        let lo = lowest.floor();
        // the histogram: how many points at each whole-pixel distance
        let mut hist: Vec<usize> = Vec::new();
        for v in &proj {
            let bin = (v - lo) as usize;
            if bin >= hist.len() {
                hist.resize(bin + 1, 0);
            }
            hist[bin] += 1;
        }
        // an axis line is a few pixels thick: count each bar with its two neighbours
        let (mut k_best, mut top) = (0, 0);
        for k in 0..hist.len() {
            let band = hist[k] + if k > 0 { hist[k - 1] } else { 0 } + if k + 1 < hist.len() { hist[k + 1] } else { 0 };
            if band > top {
                (k_best, top) = (k, band);
            }
        }
        if best.is_none_or(|b| top > b.3) {
            let centre = lo + k_best as f64 + 0.5;
            let mut sel: Vec<f64> = proj.iter().copied().filter(|v| (v - centre).abs() <= 2.0).collect();
            best = Some((d, n, median(&mut sel), top));
        }
    }
    best
}

/// The x-axis and the y-axis from the axis pixels, or None when there are too few.
pub fn find_axes(px: &Pixels) -> Option<Axes> {
    let pts = pixels_of(px, |c| c == AXIS);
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

/// When no axis was found: axes drawn in COLOUR (thick orange lines, as in a lecture picture) are
/// marked as curves by the pixel finder, which learned dark axes. A long, straight, almost unbroken
/// level line and an upright one that meet are taken as the axes: the class map with them marked
/// as axis, or None.
pub fn coloured_axes(px: &Pixels) -> Option<Vec<u8>> {
    let pts = pixels_of(px, |c| c == CURVE || c == DASHED);
    if pts.len() < 50 {
        return None;
    }
    let mut lines: Vec<(f64, f64, Pt, Pt, f64)> = Vec::new();
    for (horizontal, length) in [(true, px.w), (false, px.h)] {
        let (d, n, off, _) = best_line(&pts, horizontal, 2.0)?;
        let along: Vec<i64> = pts
            .iter()
            .filter(|p| (p[0] * n[0] + p[1] * n[1] - off).abs() <= 4.0)
            .map(|p| round_even(p[0] * d[0] + p[1] * d[1]) as i64)
            .collect();
        let (lo, hi) = (*along.iter().min()?, *along.iter().max()?);
        let mut places = along.clone();
        places.sort();
        places.dedup();
        let cover = places.len() as f64 / ((hi - lo + 1).max(1)) as f64;
        if ((hi - lo) as f64) < 0.5 * length as f64 || cover < 0.85 {
            return None;
        }
        lines.push((lo as f64, hi as f64, d, n, off));
    }
    // the two lines meet (an L or a cross): the corner lies within both lines' spans
    let corner = solve2([lines[0].3, lines[1].3], [lines[0].4, lines[1].4]);
    for (lo, hi, d, _, _) in &lines {
        let at = corner[0] * d[0] + corner[1] * d[1];
        if !(lo - 15.0 <= at && at <= hi + 15.0) {
            return None;
        }
    }
    let mut out = px.seg.clone();
    for (_, _, _, n, off) in &lines {
        for p in &pts {
            if (p[0] * n[0] + p[1] * n[1] - off).abs() <= 9.0 {
                out[p[1] as usize * px.w + p[0] as usize] = AXIS;
            }
        }
    }
    Some(out)
}

/// True when the axes cross inside the picture (so the crossing is the point (0, 0)), false for a
/// box frame, where the corner is not 0. An axis line must run on both sides of the crossing.
pub fn axes_cross(ax: &Axes, px: &Pixels) -> bool {
    let pts = pixels_of(px, |c| c == AXIS);
    if pts.len() < 20 {
        return false;
    }
    let st: Vec<Pt> = pts.iter().map(|p| ax.oblique(*p)).collect();
    let both = |v: Vec<f64>| v.iter().filter(|x| **x < -15.0).count() > 5 && v.iter().filter(|x| **x > 15.0).count() > 5;
    let on_x: Vec<f64> = st.iter().filter(|p| p[1].abs() < 3.0).map(|p| p[0]).collect();
    let on_y: Vec<f64> = st.iter().filter(|p| p[0].abs() < 3.0).map(|p| p[1]).collect();
    both(on_x) || both(on_y)
}

/// (from, to): how thick the x-axis line is drawn, across its own direction, in pixels. From the
/// axis pixels within 12 pixels of the line: the run of offsets holding at least a quarter as many
/// pixels as the fullest one. At least -2.5 to 2.5.
pub fn axis_band(ax: &Axes, px: &Pixels) -> [f64; 2] {
    let reach = 12usize;
    let pts = pixels_of(px, |c| c == AXIS);
    if pts.len() < 20 {
        return [-2.5, 2.5];
    }
    let mut h = vec![0usize; 2 * reach + 1];
    let mut any = false;
    for p in &pts {
        let t = ax.oblique(*p)[1];
        if t.abs() <= reach as f64 {
            h[(round_even(t) as i64 + reach as i64) as usize] += 1;
            any = true;
        }
    }
    if !any {
        return [-2.5, 2.5];
    }
    let mut k = reach - 3;
    for i in reach - 3..=reach + 3 {
        if h[i] > h[k] {
            k = i;
        }
    }
    let (mut lo, mut hi) = (k, k);
    let enough = |n: usize| n as f64 >= 0.25 * h[k] as f64;
    while lo > 0 && enough(h[lo - 1]) {
        lo -= 1;
    }
    while hi < 2 * reach && enough(h[hi + 1]) {
        hi += 1;
    }
    [(lo as f64 - reach as f64 + 1.0).min(-2.5), (hi as f64 - reach as f64 - 1.0).max(2.5)]
}

/// The height of the picture's print: the middle height of the axis numbers' boxes (or 1.5% of the
/// picture when there are none).
pub fn char_height(labels: &[Label], px: &Pixels) -> f64 {
    let mut hs: Vec<f64> = labels.iter().map(|l| l.r#box[3] - l.r#box[1] + 1.0).collect();
    if hs.is_empty() { 0.015 * px.w.max(px.h) as f64 } else { median(&mut hs) }
}

/// [left, top, right, bottom] of everything marked axis or grid (the whole picture when nothing is).
pub fn frame(px: &Pixels) -> [f64; 4] {
    let pts = pixels_of(px, |c| c == AXIS || c == GRID);
    if pts.is_empty() {
        return [0.0, 0.0, px.w as f64 - 1.0, px.h as f64 - 1.0];
    }
    let mut f = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in &pts {
        f = [f[0].min(p[0]), f[1].min(p[1]), f[2].max(p[0]), f[3].max(p[1])];
    }
    f
}
