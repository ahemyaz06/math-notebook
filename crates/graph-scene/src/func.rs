//! Function shapes: is this line the graph of a function we know?
//!
//! Everything else in this crate works bottom-up: pixels, then pieces of line, then points. This
//! file adds the one thing we know about every graph and never used: the ink is the graph of a
//! FUNCTION. A person sees "a parabola" and knows it turns once, even where the axis hides it.
//!
//! What it does: given the points of one line, it tries a list of function shapes (straight line,
//! parabola, sine wave, root, 1/x ...) and for each finds the numbers that make the shape lie on
//! the points as closely as it can. That is called FITTING. A shape that lies on the points
//! within about a pixel is a strong claim about the line; one that does not is thrown away, and
//! nothing changes for that line.
//!
//! How the fitting works ("separable least squares"). Every shape here is written as
//!
//! ```text
//! y = b0 * f0(x) + b1 * f1(x) + ...
//! ```
//!
//! where the f's may hold one or two HARD numbers (how fast a wave swings, where 1/x blows up).
//! For fixed hard numbers the best b's come from one small set of linear equations: least
//! squares, the b's that make the sum of the squared misses smallest. So the search only has to
//! walk over the hard numbers: a grid of tries, then a finer search around the best try.
//!
//! How fast: one try costs (points x terms) steps. A line is thinned to at most 120 points and a
//! shape has 2 to 7 terms, so a try is about a thousand steps. A shape with no hard number needs
//! 1 try, with one hard number about 100, with two about 600. Simple shapes are tried first and
//! the search stops at the first that fits, so most lines cost well under a millisecond.
//!
//! Rust notes for a first reading:
//! - `enum` is a type that is exactly one of a fixed list of cases (here: which shape).
//! - `match` looks at which case it is and runs the code for that case; the compiler refuses the
//!   program if a case is forgotten.
//! - `f64::NAN` ("not a number") is what a formula gives where it has no value, like the square
//!   root of a negative number. Here it marks "the function is not defined at this x".

use std::f64::consts::PI;

/// The most terms any shape uses (a polynomial of degree 6 has 7).
const MAX_TERMS: usize = 7;

/// Which kind of function. The comments give the formula with t for x (see `Fit` for what t is)
/// and h, w, p for the hard numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// A polynomial of the given degree: a line (1), a parabola (2), a cubic (3) ...
    Poly(usize),
    /// b0 + b1 * e^(w t)
    Exp,
    /// b0 + b1 * ln(t - h)
    Log,
    /// b0 + b1 * sqrt(t - h)
    Sqrt,
    /// b0 + b1 * cube root of (t - h)
    Cbrt,
    /// b0 + b1 / (t - h)
    Recip,
    /// b0 + b1 / (t - h)^2
    RecipSq,
    /// b0 + b1 * sin(w t) + b2 * cos(w t): a wave of any height, speed and shift
    Sine,
    /// b0 + b1 * t + b2 / (t - h): a curve with one upright and one slanted asymptote
    RatLin,
    /// b0 + b1 * t + b2 * |t - h|: a V, or any two straight pieces meeting in a corner
    Abs,
    /// b0 + (b1 + b2 * t) * e^(w t)
    XExp,
    /// b0 + b1 / ((t - h)^2 + w^2): a bell with long tails, like 1/(1 + x^2)
    Lorentz,
    /// b0 + b1 * arctan(w (t - h)): an S between two level asymptotes
    Atan,
    /// b0 + b1 * tanh(w (t - h)): the logistic S
    Tanh,
    /// b0 + b1 * e^(-w (t - h)^2): the bell curve
    Gauss,
    /// b0 + b1 * tan(...), one branch between two upright asymptotes
    Tan,
    /// b0 + b1 * sqrt(r^2 - (t - h)^2): a half circle or half ellipse
    Arc,
    /// b0 + b1 * sqrt((t - h)^2 + w): one branch of a hyperbola
    Hyper,
    /// b0 + b1 * (t - h)^p for a power p that need not be a whole number
    Power,
    /// b0 + b1 * t + b2 * sin(w t) + b3 * cos(w t): a wave riding on a sloping line
    SineTrend,
    /// b0 + b1 / (t - h1) + b2 / (t - h2): a piece between two upright asymptotes
    TwoPole,
    /// b0 + e^(p t) * (b1 * sin(w t) + b2 * cos(w t)): a wave that dies down or grows
    DampedSine,
}

impl Shape {
    /// How many hard numbers the shape has (0, 1 or 2).
    pub fn hard(self) -> usize {
        use Shape::*;
        match self {
            Poly(_) => 0,
            Exp | Log | Sqrt | Cbrt | Recip | RecipSq | Sine | RatLin | Abs | XExp | SineTrend => 1,
            Lorentz | Atan | Tanh | Gauss | Tan | Arc | Hyper | Power | TwoPole | DampedSine => 2,
        }
    }

    /// How many terms (the b's).
    pub fn terms(self) -> usize {
        use Shape::*;
        match self {
            Poly(d) => d + 1,
            Exp | Log | Sqrt | Cbrt | Recip | RecipSq | Lorentz | Atan | Tanh | Gauss | Tan | Arc | Hyper | Power => 2,
            Sine | RatLin | Abs | XExp | TwoPole | DampedSine => 3,
            SineTrend => 4,
        }
    }

    /// How many free numbers in all: the measure of how "simple" a shape is. With enough free
    /// numbers anything fits anything, so a simpler shape that fits is the stronger claim.
    pub fn freedom(self) -> usize {
        self.hard() + self.terms()
    }

    /// Shapes that only make sense on one side of a point (a root starts somewhere) are also
    /// tried mirrored left to right.
    fn mirrors(self) -> bool {
        matches!(self, Shape::Log | Shape::Sqrt | Shape::Power)
    }

    /// The values of the shape's terms at t, for hard numbers th. Returns false where the shape
    /// has no value at t.
    fn fill(self, th: [f64; 2], t: f64, out: &mut [f64; MAX_TERMS]) -> bool {
        use Shape::*;
        out[0] = 1.0;
        match self {
            Poly(d) => {
                // Chebyshev polynomials: the same family of curves as 1, t, t^2 ..., but written
                // so that the equations stay well-behaved for t between -1 and 1.
                if d >= 1 {
                    out[1] = t;
                }
                for j in 2..=d {
                    out[j] = 2.0 * t * out[j - 1] - out[j - 2];
                }
            }
            Exp => out[1] = (th[0] * t).exp(),
            Log => {
                if t - th[0] <= 0.0 {
                    return false;
                }
                out[1] = (t - th[0]).ln();
            }
            Sqrt => {
                if t - th[0] < -1e-9 {
                    return false;
                }
                out[1] = (t - th[0]).max(0.0).sqrt();
            }
            Cbrt => out[1] = (t - th[0]).cbrt(),
            Recip => {
                if (t - th[0]).abs() < 1e-9 {
                    return false;
                }
                out[1] = 1.0 / (t - th[0]);
            }
            RecipSq => {
                if (t - th[0]).abs() < 1e-9 {
                    return false;
                }
                out[1] = 1.0 / ((t - th[0]) * (t - th[0]));
            }
            Sine => {
                out[1] = (th[0] * t).sin();
                out[2] = (th[0] * t).cos();
            }
            RatLin => {
                if (t - th[0]).abs() < 1e-9 {
                    return false;
                }
                out[1] = t;
                out[2] = 1.0 / (t - th[0]);
            }
            Abs => {
                out[1] = t;
                out[2] = (t - th[0]).abs();
            }
            XExp => {
                let e = (th[0] * t).exp();
                out[1] = e;
                out[2] = t * e;
            }
            Lorentz => out[1] = 1.0 / ((t - th[0]) * (t - th[0]) + th[1] * th[1]),
            Atan => out[1] = (th[1] * (t - th[0])).atan(),
            Tanh => out[1] = (th[1] * (t - th[0])).tanh(),
            Gauss => out[1] = (-th[1] * (t - th[0]) * (t - th[0])).exp(),
            Tan => {
                // the two upright asymptotes sit at p1 (left of the line) and p2 (right of it)
                let (p1, p2) = (-1.0 - th[0], 1.0 + th[1]);
                if t <= p1 || t >= p2 {
                    return false;
                }
                out[1] = (PI / (p2 - p1) * (t - (p1 + p2) / 2.0)).tan();
            }
            Arc => {
                // the radius is given as "how much bigger than it must be to reach both ends"
                let r = (1.0 + th[0].abs()) * (1.0 + th[1]);
                let inside = r * r - (t - th[0]) * (t - th[0]);
                if inside < -1e-9 {
                    return false;
                }
                out[1] = inside.max(0.0).sqrt();
            }
            Hyper => out[1] = ((t - th[0]) * (t - th[0]) + th[1]).sqrt(),
            Power => {
                let u = t - th[0];
                if u < 0.0 || (u == 0.0 && th[1] < 0.0) {
                    return false;
                }
                out[1] = u.powf(th[1]);
            }
            SineTrend => {
                out[1] = t;
                out[2] = (th[0] * t).sin();
                out[3] = (th[0] * t).cos();
            }
            TwoPole => {
                let (p1, p2) = (-1.0 - th[0], 1.0 + th[1]);
                if t <= p1 || t >= p2 {
                    return false;
                }
                out[1] = 1.0 / (t - p1);
                out[2] = 1.0 / (t - p2);
            }
            DampedSine => {
                let e = (th[1] * t).exp();
                out[1] = e * (th[0] * t).sin();
                out[2] = e * (th[0] * t).cos();
            }
        }
        out[..self.terms()].iter().all(|v| v.is_finite())
    }

    /// The values to try for each hard number. `swing` is the fastest wave worth trying, which
    /// depends on how long the line is (a wave needs a few pixels per swing to be seen).
    fn grids(self, swing: f64) -> [Vec<f64>; 2] {
        use Shape::*;
        let both_sides = |v: Vec<f64>| -> Vec<f64> { v.iter().map(|d| -d).rev().chain(v.iter().copied()).collect() };
        let outside = |v: Vec<f64>| -> Vec<f64> { v.iter().map(|d| -1.0 - d).rev().chain(v.iter().map(|d| 1.0 + d)).collect() };
        let waves = |step: f64, top: f64| -> Vec<f64> {
            let n = ((top.min(swing) - 0.6) / step).max(1.0) as usize;
            (0..=n).map(|i| 0.6 + step * i as f64).collect()
        };
        match self {
            Poly(_) => [vec![], vec![]],
            Exp | XExp => [both_sides(log_space(0.2, 14.0, 36)), vec![]],
            Log => [log_space(1e-3, 30.0, 48).iter().map(|d| -1.0 - d).collect(), vec![]],
            Sqrt => [std::iter::once(0.0).chain(log_space(1e-3, 30.0, 48)).map(|d| -1.0 - d).collect(), vec![]],
            Cbrt => [lin_space(-3.0, 3.0, 97), vec![]],
            Recip | RecipSq | RatLin => [outside(log_space(5e-3, 30.0, 40)), vec![]],
            Sine | SineTrend => [waves(0.2, 200.0), vec![]],
            Abs => [lin_space(-0.97, 0.97, 98), vec![]],
            Lorentz => [lin_space(-2.0, 2.0, 33), log_space(0.03, 6.0, 20)],
            Atan | Tanh => [lin_space(-2.0, 2.0, 33), log_space(0.3, 60.0, 24)],
            Gauss => [lin_space(-2.0, 2.0, 33), log_space(0.1, 200.0, 24)],
            Tan | TwoPole => [log_space(5e-3, 20.0, 18), log_space(5e-3, 20.0, 18)],
            Arc => [lin_space(-1.5, 1.5, 31), std::iter::once(0.0).chain(log_space(1e-3, 6.0, 17)).collect()],
            Hyper => [lin_space(-1.5, 1.5, 31), log_space(1e-4, 10.0, 18)],
            Power => [
                std::iter::once(0.0).chain(log_space(1e-3, 30.0, 30)).map(|d| -1.0 - d).collect(),
                vec![-3.0, -2.5, -2.0, -1.5, -1.0, -0.5, 0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 0.75, 1.5, 2.0, 2.5, 3.0],
            ],
            DampedSine => [waves(0.3, 80.0), both_sides(log_space(0.15, 6.0, 10))],
        }
    }
}

/// n values from a to b, each the same FACTOR above the one before (fine steps near a).
fn log_space(a: f64, b: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| a * (b / a).powf(i as f64 / (n - 1) as f64)).collect()
}

/// n values from a to b, evenly spaced.
fn lin_space(a: f64, b: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| a + (b - a) * i as f64 / (n - 1) as f64).collect()
}

/// Every shape, simplest first (fewest free numbers; among equals, the plainer one first).
pub fn all_shapes() -> Vec<Shape> {
    use Shape::*;
    let mut v = vec![
        Poly(1), Poly(2), Exp, Log, Sqrt, Cbrt, Recip, RecipSq, Poly(3), Sine, RatLin, Abs, XExp, Lorentz, Atan, Tanh, Gauss, Tan, Arc,
        Hyper, Power, Poly(4), SineTrend, TwoPole, DampedSine, Poly(5), Poly(6),
    ];
    v.sort_by_key(|s| s.freedom()); // a stable sort: the order above is kept among equals
    v
}

/// A shape fitted to a line: the shape, its numbers, and how closely it lies on the points.
///
/// The fit works on scaled numbers, so that every line looks alike to the search: t runs from -1
/// at the line's left end to +1 at its right end, and heights are measured from the line's
/// average height in units of its spread. `at` turns that back into pixels.
#[derive(Debug, Clone)]
pub struct Fit {
    pub shape: Shape,
    /// Tried left-to-right mirrored (see `Shape::mirrors`).
    pub mirror: bool,
    /// The hard numbers.
    pub th: [f64; 2],
    /// The b's.
    pub b: [f64; MAX_TERMS],
    /// t = (x - x_mid) / x_half
    pub x_mid: f64,
    pub x_half: f64,
    /// height = y_mid + y_spread * (b0 * f0(t) + ...)
    pub y_mid: f64,
    pub y_spread: f64,
    /// How far the points lie from the fitted curve, in pixels: the typical miss (root of the mean
    /// square), the miss that 95 of 100 points stay under, and the largest. Misses are measured
    /// across the curve, not straight up: beside a steep curve a point one pixel to the side is
    /// many pixels "above" it, and that is no sign of a bad fit.
    pub rms: f64,
    pub p95: f64,
    pub worst: f64,
}

impl Fit {
    /// The fitted function's height at x, or NAN where it has none.
    pub fn at(&self, x: f64) -> f64 {
        let mut t = (x - self.x_mid) / self.x_half;
        if self.mirror {
            t = -t;
        }
        let mut f = [0.0; MAX_TERMS];
        if !self.shape.fill(self.th, t, &mut f) {
            return f64::NAN;
        }
        let k = self.shape.terms();
        self.y_mid + self.y_spread * (0..k).map(|j| self.b[j] * f[j]).sum::<f64>()
    }

    /// How steeply the fitted function rises at x (pixels up per pixel across), measured over one
    /// pixel around x, or over half a pixel on the side where the function exists.
    pub fn slope(&self, x: f64) -> f64 {
        let (a, m, b) = (self.at(x - 0.5), self.at(x), self.at(x + 0.5));
        if a.is_finite() && b.is_finite() {
            b - a
        } else if b.is_finite() && m.is_finite() {
            2.0 * (b - m)
        } else if a.is_finite() && m.is_finite() {
            2.0 * (m - a)
        } else {
            f64::NAN
        }
    }

    /// Does the fit lie on its points closely enough to be believed?
    pub fn passes(&self, bar: &Bar) -> bool {
        self.rms <= bar.rms && self.p95 <= bar.p95 && self.worst <= bar.worst
    }
}

/// How close is close enough, in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Bar {
    pub rms: f64,
    pub p95: f64,
    pub worst: f64,
}

/// The points of one line as the search sees them: scaled t and height, and how much each point
/// counts.
struct Data {
    t: Vec<f64>,
    u: Vec<f64>,
    w: Vec<f64>,
}

/// Solve the least-squares problem for fixed hard numbers: the b's, and the weighted sum of
/// squared misses they leave. None where the shape has no value at some point, or the equations
/// cannot be solved.
///
/// The equations ("normal equations"): with F the table of term values (one row per point), the
/// best b solves (F'F) b = F'u. F'F is a small k-by-k table, so this is cheap: building it costs
/// points x k x k steps, solving it k^3.
fn solve(shape: Shape, mirror: bool, th: [f64; 2], d: &Data) -> Option<([f64; MAX_TERMS], f64)> {
    let k = shape.terms();
    let mut ata = [[0.0f64; MAX_TERMS]; MAX_TERMS];
    let mut atu = [0.0f64; MAX_TERMS];
    let mut uu = 0.0;
    let mut f = [0.0; MAX_TERMS];
    for i in 0..d.t.len() {
        let t = if mirror { -d.t[i] } else { d.t[i] };
        if !shape.fill(th, t, &mut f) {
            return None;
        }
        let w = d.w[i];
        for a in 0..k {
            atu[a] += w * f[a] * d.u[i];
            for b in a..k {
                ata[a][b] += w * f[a] * f[b];
            }
        }
        uu += w * d.u[i] * d.u[i];
    }
    // Scale every term to size 1 first: terms like 1/(t - h) can be thousands of times bigger than
    // the others, and equations with such mixed sizes lose their digits.
    let mut size = [1.0f64; MAX_TERMS];
    for a in 0..k {
        size[a] = ata[a][a].sqrt();
        if !(size[a] > 1e-150) || !size[a].is_finite() {
            return None;
        }
    }
    let mut m = [[0.0f64; MAX_TERMS + 1]; MAX_TERMS];
    for a in 0..k {
        for b in 0..k {
            let v = if a <= b { ata[a][b] } else { ata[b][a] };
            m[a][b] = v / (size[a] * size[b]);
        }
        m[a][a] += 1e-11; // a hair of "ridge": keeps nearly identical terms from blowing up
        m[a][k] = atu[a] / size[a];
    }
    // Gaussian elimination with the largest entry as pivot.
    for col in 0..k {
        let mut best = col;
        for row in col + 1..k {
            if m[row][col].abs() > m[best][col].abs() {
                best = row;
            }
        }
        if m[best][col].abs() < 1e-13 {
            return None;
        }
        m.swap(col, best);
        for row in 0..k {
            if row != col {
                let factor = m[row][col] / m[col][col];
                if factor != 0.0 {
                    for c in col..=k {
                        m[row][c] -= factor * m[col][c];
                    }
                }
            }
        }
    }
    let mut b = [0.0; MAX_TERMS];
    let mut explained = 0.0;
    for a in 0..k {
        let scaled = m[a][k] / m[a][a];
        b[a] = scaled / size[a];
        explained += b[a] * atu[a];
    }
    if !b[..k].iter().all(|v| v.is_finite()) {
        return None;
    }
    Some((b, (uu - explained).max(0.0)))
}

/// The smallest miss for hard numbers th, or infinity where the shape cannot be fitted there.
fn miss(shape: Shape, mirror: bool, th: [f64; 2], d: &Data) -> f64 {
    solve(shape, mirror, th, d).map(|(_, r)| r).unwrap_or(f64::INFINITY)
}

/// Golden-section search: the lowest point of a one-number function between lo and hi, by
/// shrinking the stretch by the same factor each step (about 0.62). 24 steps shrink it a
/// hundred-thousand-fold.
fn golden(mut lo: f64, mut hi: f64, f: &dyn Fn(f64) -> f64) -> (f64, f64) {
    let g = 0.618_033_988_749_895;
    let (mut a, mut b) = (hi - g * (hi - lo), lo + g * (hi - lo));
    let (mut fa, mut fb) = (f(a), f(b));
    for _ in 0..24 {
        if fa <= fb {
            hi = b;
            b = a;
            fb = fa;
            a = hi - g * (hi - lo);
            fa = f(a);
        } else {
            lo = a;
            a = b;
            fa = fb;
            b = lo + g * (hi - lo);
            fb = f(b);
        }
    }
    if fa <= fb { (a, fa) } else { (b, fb) }
}

/// The lowest point of a two-number function near `start` (the "downhill simplex" method of
/// Nelder and Mead). It keeps a triangle of three tries. Each step throws away the worst corner
/// and replaces it with a better one found by mirroring it through the other two, stretching
/// further when that pays and shrinking the triangle when nothing does. It needs no slopes, only
/// the function's values: about two tries a step, 150 steps.
fn downhill(start: [f64; 2], step: [f64; 2], f: &dyn Fn([f64; 2]) -> f64) -> [f64; 2] {
    let mut p = [start, [start[0] + step[0], start[1]], [start[0], start[1] + step[1]]];
    let mut v = [f(p[0]), f(p[1]), f(p[2])];
    for _ in 0..150 {
        // order the corners: best first
        let mut order = [0, 1, 2];
        order.sort_by(|a, b| v[*a].partial_cmp(&v[*b]).unwrap());
        p = [p[order[0]], p[order[1]], p[order[2]]];
        v = [v[order[0]], v[order[1]], v[order[2]]];
        if (p[2][0] - p[0][0]).abs() + (p[1][0] - p[0][0]).abs() < 1e-10 && (p[2][1] - p[0][1]).abs() + (p[1][1] - p[0][1]).abs() < 1e-10 {
            break;
        }
        let mid = [(p[0][0] + p[1][0]) / 2.0, (p[0][1] + p[1][1]) / 2.0];
        let toward = |k: f64| [mid[0] + k * (p[2][0] - mid[0]), mid[1] + k * (p[2][1] - mid[1])];
        let mirrored = toward(-1.0);
        let vm = f(mirrored);
        if vm < v[0] {
            let stretched = toward(-2.0);
            let vs = f(stretched);
            if vs < vm {
                p[2] = stretched;
                v[2] = vs;
            } else {
                p[2] = mirrored;
                v[2] = vm;
            }
        } else if vm < v[1] {
            p[2] = mirrored;
            v[2] = vm;
        } else {
            let pulled = if vm < v[2] { toward(-0.5) } else { toward(0.5) };
            let vp = f(pulled);
            if vp < v[2].min(vm) {
                p[2] = pulled;
                v[2] = vp;
            } else {
                // nothing helped: shrink the triangle toward its best corner
                for k in 1..3 {
                    p[k] = [(p[0][0] + p[k][0]) / 2.0, (p[0][1] + p[k][1]) / 2.0];
                    v[k] = f(p[k]);
                }
            }
        }
    }
    let best = (0..3).min_by(|a, b| v[*a].partial_cmp(&v[*b]).unwrap()).unwrap();
    if v[best].is_finite() { p[best] } else { start }
}

/// The best hard numbers for one shape: the grid, then a finer search around the best try.
fn search(shape: Shape, mirror: bool, d: &Data, swing: f64) -> Option<[f64; 2]> {
    let [g0, g1] = shape.grids(swing);
    match shape.hard() {
        0 => Some([0.0, 0.0]),
        1 => {
            let (mut best, mut at) = (f64::INFINITY, 0usize);
            for (i, &v) in g0.iter().enumerate() {
                let r = miss(shape, mirror, [v, 0.0], d);
                if r < best {
                    best = r;
                    at = i;
                }
            }
            if !best.is_finite() {
                return None;
            }
            let (lo, hi) = (g0[at.saturating_sub(1)], g0[(at + 1).min(g0.len() - 1)]);
            let (v, r) = golden(lo, hi, &|v| miss(shape, mirror, [v, 0.0], d));
            Some(if r < best { [v, 0.0] } else { [g0[at], 0.0] })
        }
        _ => {
            let (mut best, mut at) = (f64::INFINITY, (0usize, 0usize));
            for (i, &v0) in g0.iter().enumerate() {
                for (j, &v1) in g1.iter().enumerate() {
                    let r = miss(shape, mirror, [v0, v1], d);
                    if r < best {
                        best = r;
                        at = (i, j);
                    }
                }
            }
            if !best.is_finite() {
                return None;
            }
            // finer search around the best try, both numbers at once, inside the grid's own range
            let (lo, hi) = ([g0[0].min(g0[g0.len() - 1]), g1[0].min(g1[g1.len() - 1])], [g0[0].max(g0[g0.len() - 1]), g1[0].max(g1[g1.len() - 1])]);
            let f = |th: [f64; 2]| {
                if th[0] < lo[0] || th[0] > hi[0] || th[1] < lo[1] || th[1] > hi[1] { f64::INFINITY } else { miss(shape, mirror, th, d) }
            };
            let start = [g0[at.0], g1[at.1]];
            let step = [
                (g0[(at.0 + 1).min(g0.len() - 1)] - g0[at.0.saturating_sub(1)]) / 2.0,
                (g1[(at.1 + 1).min(g1.len() - 1)] - g1[at.1.saturating_sub(1)]) / 2.0,
            ];
            Some(downhill(start, step, &f))
        }
    }
}

/// The scaling of a line's points: (x_mid, x_half, y_mid, y_spread).
fn scaling(pts: &[[f64; 2]]) -> (f64, f64, f64, f64) {
    let (mut lo, mut hi, mut sum) = (f64::MAX, f64::MIN, 0.0);
    for p in pts {
        lo = lo.min(p[0]);
        hi = hi.max(p[0]);
        sum += p[1];
    }
    let mean = sum / pts.len() as f64;
    let var = pts.iter().map(|p| (p[1] - mean) * (p[1] - mean)).sum::<f64>() / pts.len() as f64;
    ((lo + hi) / 2.0, ((hi - lo) / 2.0).max(0.5), mean, var.sqrt().max(1.0))
}

/// Fit ONE shape to a line's points (x, height), in pixels. None when it cannot be fitted at all.
///
/// The search runs on a thinned copy of the line (at most 120 points); the final numbers and the
/// misses are then worked out on every point. The final step is done twice: after the first
/// solve, points on steep stretches are given less say (their up-and-down miss overstates how far
/// they are from the curve), and the b's are solved again.
pub fn fit_shape(shape: Shape, pts: &[[f64; 2]]) -> Option<Fit> {
    if pts.len() < shape.freedom() + 2 {
        return None;
    }
    let (x_mid, x_half, y_mid, y_spread) = scaling(pts);
    let scaled = |p: &[f64; 2]| ((p[0] - x_mid) / x_half, (p[1] - y_mid) / y_spread);
    let stride = pts.len().div_ceil(120);
    let mut thin = Data { t: vec![], u: vec![], w: vec![] };
    // keep both ends: where a root or a logarithm starts matters most at the very end
    for (i, p) in pts.iter().enumerate() {
        if i % stride == 0 || i == pts.len() - 1 {
            let (t, u) = scaled(p);
            thin.t.push(t);
            thin.u.push(u);
            thin.w.push(1.0);
        }
    }
    let mut full = Data { t: vec![], u: vec![], w: vec![1.0; pts.len()] };
    for p in pts {
        let (t, u) = scaled(p);
        full.t.push(t);
        full.u.push(u);
    }
    // the fastest wave worth trying: one that still has about 6 pixels per full swing
    let swing = PI * (2.0 * x_half) / 6.0;
    let mut best: Option<Fit> = None;
    for mirror in [false, true] {
        if mirror && !shape.mirrors() {
            break;
        }
        let Some(th) = search(shape, mirror, &thin, swing) else { continue };
        let Some((b, _)) = solve(shape, mirror, th, &full) else { continue };
        let mut fit = Fit { shape, mirror, th, b, x_mid, x_half, y_mid, y_spread, rms: 0.0, p95: 0.0, worst: 0.0 };
        // second solve: steep points count less
        let mut weighted = Data { t: full.t.clone(), u: full.u.clone(), w: vec![1.0; pts.len()] };
        for (i, p) in pts.iter().enumerate() {
            let s = fit.slope(p[0]);
            weighted.w[i] = if s.is_finite() { 1.0 / (1.0 + s * s) } else { 0.0 };
        }
        if let Some((b2, _)) = solve(shape, mirror, th, &weighted) {
            fit.b = b2;
        }
        measure(&mut fit, pts);
        if fit.rms.is_finite() && best.as_ref().is_none_or(|o| fit.rms < o.rms) {
            best = Some(fit);
        }
    }
    best
}

/// Fill in a fit's misses: the distance of every point from the fitted curve, across the curve.
fn measure(fit: &mut Fit, pts: &[[f64; 2]]) {
    let mut d: Vec<f64> = Vec::with_capacity(pts.len());
    for p in pts {
        let (v, s) = (fit.at(p[0]), fit.slope(p[0]));
        if !v.is_finite() {
            fit.rms = f64::INFINITY;
            return;
        }
        let s = if s.is_finite() { s } else { 0.0 };
        d.push((p[1] - v).abs() / (1.0 + s * s).sqrt());
    }
    fit.rms = (d.iter().map(|x| x * x).sum::<f64>() / d.len() as f64).sqrt();
    d.sort_by(|a, b| a.partial_cmp(b).unwrap());
    fit.worst = d[d.len() - 1];
    fit.p95 = d[((d.len() as f64 * 0.95) as usize).min(d.len() - 1)];
}

/// The simplest shape that lies on the points within the bar, or None. `shapes` must be in order
/// of simplicity (see `all_shapes`).
pub fn simplest(pts: &[[f64; 2]], shapes: &[Shape], bar: &Bar) -> Option<Fit> {
    for &shape in shapes {
        if let Some(fit) = fit_shape(shape, pts) {
            if fit.passes(bar) {
                return Some(fit);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 200 points of a function over x = 100 .. 500 (pixels), heights in pixels too.
    fn sample(f: impl Fn(f64) -> f64) -> Vec<[f64; 2]> {
        (0..200).map(|i| 100.0 + 2.0 * i as f64).map(|x| [x, f(x)]).filter(|p| p[1].is_finite()).collect()
    }

    const TIGHT: Bar = Bar { rms: 0.05, p95: 0.1, worst: 0.2 };

    fn names(pts: &[[f64; 2]]) -> Shape {
        simplest(pts, &all_shapes(), &TIGHT).map(|f| f.shape).expect("no shape fits")
    }

    #[test]
    fn plain_shapes_are_named() {
        assert_eq!(names(&sample(|x| 0.3 * x - 40.0)), Shape::Poly(1));
        assert_eq!(names(&sample(|x| 0.002 * (x - 300.0) * (x - 300.0) - 50.0)), Shape::Poly(2));
        assert_eq!(names(&sample(|x| 80.0 * ((x - 100.0) / 40.0).sin() + 5.0)), Shape::Sine);
        assert_eq!(names(&sample(|x| 20.0 * (x - 100.0).sqrt())), Shape::Sqrt);
        assert_eq!(names(&sample(|x| 60.0 * ((x - 60.0) / 50.0).ln())), Shape::Log);
        assert_eq!(names(&sample(|x| 3.0 * ((x - 100.0) / 90.0).exp())), Shape::Exp);
        assert_eq!(names(&sample(|x| 4000.0 / (x - 60.0) + 10.0)), Shape::Recip);
        assert_eq!(names(&sample(|x| -(0.4 * (x - 320.0)).abs() + 90.0)), Shape::Abs);
    }

    #[test]
    fn harder_shapes_fit_closely() {
        // not necessarily under their own name (another simple shape may fit as well), but closely
        for f in [
            &(|x: f64| 100.0 * ((x - 300.0) / 30.0).atan()) as &dyn Fn(f64) -> f64,
            &|x: f64| 120.0 * (-((x - 300.0) / 60.0).powi(2)).exp(),
            &|x: f64| 30.0 * ((x - 300.0) / 140.0).tan(),
            &|x: f64| (200.0f64.powi(2) - (x - 300.0).powi(2)).max(0.0).sqrt(),
            &|x: f64| 90.0 * (-(x - 100.0) / 200.0).exp() * ((x - 100.0) / 25.0).sin(),
            &|x: f64| 0.2 * x + 40.0 * ((x - 100.0) / 30.0).sin(),
            &|x: f64| 3000.0 / (x - 80.0) + 3000.0 / (x - 520.0),
        ]
        .iter()
        .enumerate()
        {
            let pts = sample(f.1);
            let fit = simplest(&pts, &all_shapes(), &TIGHT);
            if fit.is_none() {
                // say how close each shape came, to see what went wrong
                for s in all_shapes() {
                    if let Some(x) = fit_shape(s, &pts) {
                        println!("   function {}: {:?} rms {:.3} worst {:.3} th {:?}", f.0, s, x.rms, x.worst, x.th);
                    }
                }
            }
            assert!(fit.is_some(), "nothing fits function number {}", f.0);
        }
    }

    #[test]
    fn noise_does_not_get_a_shape() {
        // a jagged line that is no function we know: heights jump by a simple scrambling rule
        let pts: Vec<[f64; 2]> = (0..200).map(|i| [100.0 + 2.0 * i as f64, ((i * 7919) % 97) as f64]).collect();
        assert!(simplest(&pts, &all_shapes(), &Bar { rms: 1.0, p95: 2.0, worst: 3.0 }).is_none());
    }

    #[test]
    fn the_fit_knows_where_a_root_starts() {
        let fit = fit_shape(Shape::Sqrt, &sample(|x| 20.0 * (x - 100.0).sqrt())).unwrap();
        assert!(fit.at(99.0).is_nan());
        assert!((fit.at(100.0) - 0.0).abs() < 0.5);
        assert!((fit.at(200.0) - 200.0).abs() < 0.5);
    }
}
