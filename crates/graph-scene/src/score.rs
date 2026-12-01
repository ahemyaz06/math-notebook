//! Scoring a reading against the true answer, the same way the Python bench does.

use crate::scene::Points;

fn near(p: &[f64; 2], q: &[f64; 2], tol: [f64; 2]) -> bool {
    (p[0] - q[0]).abs() <= tol[0] && (p[1] - q[1]).abs() <= tol[1]
}

/// The same point said twice (by two curves, or two pieces of one) counts once.
pub fn merge(pts: &[[f64; 2]], tol: [f64; 2]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    for p in pts {
        if !out.iter().any(|q| near(p, q, tol)) {
            out.push(*p);
        }
    }
    out
}

/// (right, missed, extra): each true point takes the nearest unused said point within tolerance.
pub fn match_points(truth: &[[f64; 2]], found: &[[f64; 2]], tol: [f64; 2]) -> (usize, usize, usize) {
    let mut used = vec![false; found.len()];
    let mut right = 0;
    for t in truth {
        let mut best: Option<(f64, usize)> = None;
        for (j, f) in found.iter().enumerate() {
            if used[j] || !near(t, f, tol) {
                continue;
            }
            let d = (t[0] - f[0]).abs() / tol[0] + (t[1] - f[1]).abs() / tol[1];
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, j));
            }
        }
        if let Some((_, j)) = best {
            used[j] = true;
            right += 1;
        }
    }
    let used_n = used.iter().filter(|u| **u).count();
    (right, truth.len() - right, found.len() - used_n)
}

/// What one picture's reading amounts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    FullyRight,
    Nearly,
    MissedSome,
    Wrong,
    Refused,
}

/// Counts for one picture: the outcome, points found, true points, wrong extra points.
pub struct Judged {
    pub outcome: Outcome,
    pub found: usize,
    pub of: usize,
    pub extra: usize,
}

pub fn judge(truth: &Points, said: Option<&Points>, tol: [f64; 2], dots_unknown: bool) -> Judged {
    let Some(said) = said else {
        let of = truth.kinds().iter().map(|(_, v)| merge(v, tol).len()).sum();
        return Judged { outcome: Outcome::Refused, found: 0, of, extra: 0 };
    };
    let (mut found, mut of, mut extra, mut missed) = (0, 0, 0, 0);
    for ((name, t), (_, g)) in truth.kinds().iter().zip(said.kinds().iter()) {
        if *name == "dots" && dots_unknown {
            continue;
        }
        let (t, g) = (merge(t, tol), merge(g, tol));
        let (r, m, e) = match_points(&t, &g, tol);
        found += r;
        of += t.len();
        extra += e;
        missed += m;
    }
    let outcome = if extra == 0 && missed == 0 {
        Outcome::FullyRight
    } else if extra == 0 {
        if missed > 1 { Outcome::MissedSome } else { Outcome::Nearly }
    } else if extra + missed <= 1 {
        Outcome::Nearly
    } else {
        Outcome::Wrong
    };
    Judged { outcome, found, of, extra }
}
