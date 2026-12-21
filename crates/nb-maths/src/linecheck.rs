//! F9, the line check: is this line of work still the same maths as the line above it?
//! Both lines are worked out at the same fixed numbers and compared; no AI and no algebra
//! system. Two expressions that agree at many different numbers are almost surely the same.
//! Anything unsure says so: a wrong "not the same" would be worse than no answer.

use crate::equation::{Node, parse_plain};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone)]
pub struct Unsupported(pub String);
type R<T> = Result<T, Unsupported>;
fn no<T>(m: impl Into<String>) -> R<T> {
    Err(Unsupported(m.into()))
}

const DEFAULT_POINTS: [f64; 24] = [
    1.7, -1.3, 0.3, -0.7, 2.6, -2.4, 3.9, -3.1, 0.15, -0.05, 5.2, -4.6, 0.9, 1.1, 7.4, -6.8, 0.52, -0.48, 11.5, -13.5, 23.7, -31.3, 47.5, 104.5,
];
const DISTANCES: [f64; 20] = [1.7, 0.3, 0.7, 1.3, 2.6, 3.9, 0.15, 0.05, 5.2, 0.9, 1.1, 7.4, 0.52, 11.5, 23.7, 47.5, 104.5, 2.4, 3.1, 0.02];
const FRACTIONS: [f64; 21] = [0.31, 0.69, 0.5, 0.19, 0.81, 0.07, 0.93, 0.43, 0.57, 0.12, 0.88, 0.25, 0.75, 0.37, 0.63, 0.03, 0.97, 0.46, 0.54, 0.01, 0.99];
const OTHER_VALUES: [f64; 12] = [1.3, -0.6, 2.7, 0.4, -1.9, 3.2, 0.8, -2.2, 1.6, 0.7, -1.1, 2.3];

fn to_precision(v: f64, d: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let mag = v.abs().log10().floor() as i32;
    let k = 10f64.powi(d - 1 - mag);
    (v * k).round() / k
}
fn tidy(v: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    let r = to_precision(v, 10);
    if r.abs() < 1e-12 { 0.0 } else { r }
}

/// A number as it is said: six digits at most, "minus" as a word.
pub fn spoken_number(v: f64) -> String {
    if v == f64::INFINITY {
        return "infinity".into();
    }
    if v == f64::NEG_INFINITY {
        return "minus infinity".into();
    }
    if !v.is_finite() {
        return "no value".into();
    }
    let mut r = to_precision(v, 6);
    if r.abs() < 1e-9 {
        r = 0.0;
    }
    let text = if r.abs() >= 1e9 || (r != 0.0 && r.abs() < 1e-6) {
        let e = r.abs().log10().floor() as i32;
        let m = r / 10f64.powi(e);
        format!("{} times 10 to the {e}", crate::graph::format_number((m * 1000.0).round() / 1000.0))
    } else {
        crate::graph::format_number(r)
    };
    text.replace('-', "minus ")
}

#[derive(Clone, Debug, PartialEq)]
struct Range {
    lo: f64,
    hi: f64,
    lo_closed: bool,
    hi_closed: bool,
    not: Vec<f64>,
}
fn every_x() -> Range {
    Range { lo: f64::NEG_INFINITY, hi: f64::INFINITY, lo_closed: false, hi_closed: false, not: vec![] }
}
fn inside(r: &Range, x: f64) -> bool {
    (x > r.lo || (r.lo_closed && x == r.lo)) && (x < r.hi || (r.hi_closed && x == r.hi)) && !r.not.iter().any(|v| (v - x).abs() < 1e-12)
}

fn sample_points(range: &Range) -> Vec<f64> {
    let (lo, hi) = (range.lo, range.hi);
    let mut points: Vec<f64> = if lo == f64::NEG_INFINITY && hi == f64::INFINITY {
        DEFAULT_POINTS.to_vec()
    } else if hi == f64::INFINITY {
        let mut p = if range.lo_closed { vec![lo] } else { vec![] };
        p.extend(DISTANCES.iter().map(|d| lo + d));
        p
    } else if lo == f64::NEG_INFINITY {
        let mut p = if range.hi_closed { vec![hi] } else { vec![] };
        p.extend(DISTANCES.iter().map(|d| hi - d));
        p
    } else {
        let width = hi - lo;
        let digits = 1.max(2 - (if width == 0.0 { 1.0 } else { width }).log10().floor() as i32);
        let mut p: Vec<f64> = FRACTIONS
            .iter()
            .map(|f| {
                let exact = lo + f * width;
                let k = 10f64.powi(digits);
                let round = (exact * k).round() / k;
                if round > lo && round < hi { round } else { exact }
            })
            .collect();
        if range.lo_closed {
            p.insert(0, lo);
        }
        if range.hi_closed {
            p.push(hi);
        }
        if width == 0.0 {
            p = vec![lo];
        }
        p
    };
    points = points.into_iter().map(tidy).collect();
    let mut out: Vec<f64> = Vec::new();
    for p in points {
        if !out.contains(&p) && inside(range, p) {
            out.push(p);
        }
    }
    out
}

// ---------- the maths: an expression's value at a number ----------

#[derive(Clone)]
struct Def {
    param: Option<String>,
    body: Node,
}
type Defs = HashMap<String, Def>;

#[derive(Clone)]
struct Scope<'a> {
    vars: HashMap<String, f64>,
    defs: &'a Defs,
    pm: f64,
    main: String,
    depth: u32,
}

#[derive(Default)]
struct Flags {
    used_pm: bool,
    measured: bool,
}

fn unwrap(mut n: &Node) -> &Node {
    while let Node::Paren { inner, .. } = n {
        if matches!(&**inner, Node::List(_)) {
            break;
        }
        n = inner;
    }
    n
}

fn letter_name(n: &Node) -> Option<String> {
    match n {
        Node::Var(v) => Some(v.clone()),
        Node::Sym(s) if s.starts_with('\\') && s[1..].chars().all(|c| c.is_ascii_alphabetic()) && !["\\pi", "\\infty", "\\pm"].contains(&s.as_str()) => Some(s[1..].to_string()),
        Node::Sub { base, sub } => {
            let b = letter_name(base)?;
            let s = match unwrap(sub) {
                Node::Num(v) => v.clone(),
                other => letter_name(other).unwrap_or_else(|| "?".into()),
            };
            Some(format!("{b}_{s}"))
        }
        _ => None,
    }
}

fn is_dsym(n: &Node) -> Option<char> {
    match n {
        Node::Sym(s) if s.len() == 2 && s.starts_with('d') && s.chars().nth(1).unwrap().is_ascii_alphabetic() => s.chars().nth(1),
        _ => None,
    }
}
/// d/dx written as a fraction: the letter after the d.
fn slope_sign(n: &Node) -> Option<char> {
    match n {
        Node::Frac { num, den } if matches!(&**num, Node::Var(v) if v == "d") => is_dsym(den),
        _ => None,
    }
}
fn leftmost(mut n: &Node) -> &Node {
    while let Node::Mul { left, .. } = n {
        n = left;
    }
    n
}
fn without_leftmost(n: &Node) -> Node {
    match n {
        Node::Mul { left, right, explicit } => {
            if matches!(&**left, Node::Mul { .. }) {
                Node::Mul { left: Box::new(without_leftmost(left)), right: right.clone(), explicit: *explicit }
            } else {
                (**right).clone()
            }
        }
        other => other.clone(),
    }
}
/// f' and f'': the letter and how many primes.
fn primed(n: &Node) -> Option<(u8, &Node)> {
    let mut order = 0;
    let mut n = n;
    while let Node::Prime(a) = n {
        order += 1;
        n = a;
    }
    (order > 0).then_some((order, n))
}

pub(crate) fn is_minus_one(n: &Node) -> bool {
    matches!(unwrap(n), Node::Neg(a) if matches!(&**a, Node::Num(v) if v.parse::<f64>().ok() == Some(1.0)))
}

fn simple_function(name: &str, v: f64) -> Option<f64> {
    Some(match name {
        "sin" => v.sin(),
        "cos" => v.cos(),
        "tan" => v.tan(),
        "sec" => 1.0 / v.cos(),
        "csc" => 1.0 / v.sin(),
        "cot" => 1.0 / v.tan(),
        "arcsin" => v.asin(),
        "arccos" => v.acos(),
        "arctan" => v.atan(),
        "arcsec" => (1.0 / v).acos(),
        "arccsc" => (1.0 / v).asin(),
        "arccot" => {
            if v == 0.0 {
                std::f64::consts::FRAC_PI_2
            } else {
                (1.0 / v).atan()
            }
        }
        "sinh" => v.sinh(),
        "cosh" => v.cosh(),
        "tanh" => v.tanh(),
        "sech" => 1.0 / v.cosh(),
        "csch" => 1.0 / v.sinh(),
        "coth" => 1.0 / v.tanh(),
        "asinh" => v.asinh(),
        "acosh" => v.acosh(),
        "atanh" => v.atanh(),
        "ln" => v.ln(),
        "log" => v.log10(),
        "exp" => v.exp(),
        "sign" => {
            if v == 0.0 {
                0.0
            } else {
                v.signum()
            }
        }
        _ => return None,
    })
}
pub(crate) fn inverse_of(name: &str) -> Option<&'static str> {
    Some(match name {
        "sin" => "arcsin",
        "cos" => "arccos",
        "tan" => "arctan",
        "sec" => "arcsec",
        "csc" => "arccsc",
        "cot" => "arccot",
        "sinh" => "asinh",
        "cosh" => "acosh",
        "tanh" => "atanh",
        _ => return None,
    })
}

fn value(n: &Node, s: &Scope, f: &mut Flags) -> R<f64> {
    Ok(match n {
        Node::Num(v) => v.parse().unwrap_or(f64::NAN),
        Node::Var(_) | Node::Sym(_) | Node::Sub { .. } => {
            if let Node::Sym(l) = n {
                match l.as_str() {
                    "\\pi" => return Ok(std::f64::consts::PI),
                    "\\infty" => return Ok(f64::INFINITY),
                    "\\underline{\\qquad}" => return no("A blank to fill in has no value."),
                    _ => {}
                }
            }
            let Some(name) = letter_name(n) else {
                let what = if let Node::Sym(l) = n { l.clone() } else { "This".into() };
                return no(format!("{what} has no value here."));
            };
            if let Some(v) = s.vars.get(&name) {
                return Ok(*v);
            }
            if name == "e" {
                return Ok(std::f64::consts::E);
            }
            match s.defs.get(&name) {
                Some(d) if d.param.is_none() => defined(d, s, f)?,
                Some(d) => return no(format!("{name} is a function here; write {name}({}).", d.param.clone().unwrap())),
                None => return no(format!("The letter {name} has no value.")),
            }
        }
        Node::Bin { op, left, right } => {
            let a = value(left, s, f)?;
            let b = value(right, s, f)?;
            match op.as_str() {
                "+-" => {
                    f.used_pm = true;
                    a + s.pm * b
                }
                "+" => a + b,
                _ => a - b,
            }
        }
        Node::Neg(a) => -value(a, s, f)?,
        Node::Mul { left, right, explicit } => {
            if matches!(&**left, Node::Sym(x) if x == "\\pm") {
                f.used_pm = true;
                return Ok(s.pm * value(right, s, f)?);
            }
            if let Some(v) = slope_sign(leftmost(n)) {
                return slope_at(&without_leftmost(n), &v.to_string(), s, 1, f);
            }
            if !explicit
                && let Node::Paren { inner, .. } = &**right
                && !matches!(&**inner, Node::List(_))
            {
                let mark = primed(left);
                let head = mark.map(|m| m.1).unwrap_or(left);
                if let Some(letter) = letter_name(head)
                    && let Some(d) = s.defs.get(&letter)
                    && let Some(p) = &d.param
                {
                    let at = value(inner, s, f)?;
                    let mut there = s.clone();
                    there.vars.insert(p.clone(), at);
                    return match mark {
                        Some((order, _)) => slope_of(&d.body, p, &there, order, f),
                        None => value(&d.body, &there, f),
                    };
                }
            }
            value(left, s, f)? * value(right, s, f)?
        }
        Node::Frac { num, den } => {
            if slope_sign(n).is_some() {
                return no("Write what d/dx applies to after it, in brackets.");
            }
            if let Node::Mul { .. } = unwrap(num)
                && slope_sign(leftmost(unwrap(num))).is_some()
            {
                return no("Put brackets around what d/dx applies to, as in d/dx (1/x).");
            }
            if let Some(var) = is_dsym(den) {
                let of = if let Some(c) = is_dsym(num) {
                    Some(c.to_string())
                } else if let Node::Mul { left, right, .. } = &**num
                    && matches!(&**left, Node::Var(d) if d == "d")
                {
                    letter_name(right)
                } else {
                    None
                };
                if let Some(of) = of {
                    match s.defs.get(&of) {
                        Some(d) => return slope_at(&d.body.clone(), &var.to_string(), s, 1, f),
                        None => return no(format!("{of} is not written as a function on a line above.")),
                    }
                }
            }
            let bottom = value(den, s, f)?;
            if bottom == 0.0 { f64::NAN } else { value(num, s, f)? / bottom }
        }
        Node::Pow { base, exp } => {
            if matches!(&**exp, Node::Sym(x) if x == "+" || x == "-") {
                return no("A one-sided sign (a^+) belongs under a limit.");
            }
            power(value(base, s, f)?, value(exp, s, f)?)
        }
        Node::Paren { inner, .. } => {
            if matches!(&**inner, Node::List(_)) {
                return no("A point or an interval is not a number.");
            }
            value(inner, s, f)?
        }
        Node::Abs(a) => value(a, s, f)?.abs(),
        Node::Sqrt { arg, index } => {
            let inner = value(arg, s, f)?;
            match index {
                None => {
                    if inner < 0.0 {
                        f64::NAN
                    } else {
                        inner.sqrt()
                    }
                }
                Some(i) => power(inner, 1.0 / value(i, s, f)?),
            }
        }
        Node::Fn { name, power: pw, arg, base } => {
            if name == "max" || name == "min" {
                let inner = if let Node::Paren { inner, .. } = &**arg { &**inner } else { &**arg };
                let items: Vec<&Node> = if let Node::List(v) = inner { v.iter().collect() } else { vec![inner] };
                if pw.is_some() {
                    return no(format!("A power on {name} is not checked."));
                }
                let mut all = Vec::new();
                for it in items {
                    all.push(value(it, s, f)?);
                }
                if all.iter().any(|v| v.is_nan()) {
                    return Ok(f64::NAN);
                }
                return Ok(if name == "max" { all.iter().cloned().fold(f64::NEG_INFINITY, f64::max) } else { all.iter().cloned().fold(f64::INFINITY, f64::min) });
            }
            let inverse = pw.as_ref().is_some_and(|p| is_minus_one(p)).then(|| inverse_of(name)).flatten();
            let fname = inverse.unwrap_or(name);
            if simple_function(fname, 0.5).is_none() {
                return no(format!("{name} is not checked yet."));
            }
            let at = value(arg, s, f)?;
            let mut out = if name == "log" && base.is_some() { at.ln() / value(base.as_ref().unwrap(), s, f)?.ln() } else { simple_function(fname, at).unwrap() };
            if (name == "ln" || name == "log") && !(at > 0.0) {
                out = f64::NAN;
            }
            match pw {
                Some(p) if inverse.is_none() => power(out, value(p, s, f)?),
                _ => out,
            }
        }
        Node::Fact(a) => {
            let k = value(a, s, f)?;
            if k.fract() != 0.0 || !(0.0..=170.0).contains(&k) {
                return Ok(f64::NAN);
            }
            (2..=k as u64).fold(1.0, |acc, i| acc * i as f64)
        }
        Node::Prime(_) => {
            let (order, of) = primed(n).unwrap();
            let letter = letter_name(of);
            if let Some(l) = &letter
                && let Some(d) = s.defs.get(l)
            {
                if d.param.is_none() {
                    let main = s.main.clone();
                    return slope_at(&d.body.clone(), &main, s, order, f);
                }
                return no(format!("Write {l}'({}) with its brackets.", d.param.clone().unwrap()));
            }
            if let Node::Paren { .. } = of {
                let main = s.main.clone();
                return slope_at(of, &main, s, order, f);
            }
            return no(format!("{}' is the derivative of a function that is not written on a line above.", letter.unwrap_or_else(|| "This".into())));
        }
        Node::Lim { under, arg } => {
            let Some(under) = under.as_deref().map(unwrap) else { return no("The limit needs what x goes to, as in lim_(x->2).") };
            let Node::Rel { op, left, right } = under else { return no("The limit needs what x goes to, as in lim_(x->2).") };
            if op != "->" {
                return no("The limit needs what x goes to, as in lim_(x->2).");
            }
            let var = letter_name(left).unwrap_or_else(|| "x".into());
            let (target, side) = one_sided(right);
            let a = value(&target, s, f)?;
            f.measured = true;
            let err = std::cell::RefCell::new(None);
            let g = |v: f64| {
                let mut sc = s.clone();
                sc.vars.insert(var.clone(), v);
                let mut ff = Flags::default();
                match value(arg, &sc, &mut ff) {
                    Ok(x) => x,
                    Err(e) => {
                        err.borrow_mut().get_or_insert(e);
                        f64::NAN
                    }
                }
            };
            let out = limit(g, a, side);
            if let Some(e) = err.into_inner() {
                return Err(e);
            }
            out
        }
        Node::Large { latex, sub, sup, body } => {
            if latex == "\\sum" || latex == "\\prod" {
                let word = if latex == "\\sum" { "sum" } else { "product" };
                let start = sub.as_deref().map(unwrap);
                let counter = match start {
                    Some(Node::Rel { op, left, .. }) if op == "=" => letter_name(left),
                    _ => None,
                };
                let (Some(counter), Some(sup), Some(body)) = (counter, sup, body) else {
                    return no(format!("The {word} needs where it starts and ends, as in sum_(n=1)^4 n^2."));
                };
                let Some(Node::Rel { right: from_n, .. }) = start else { unreachable!() };
                let from = value(from_n, s, f)?;
                let to = value(sup, s, f)?;
                if !to.is_finite() || !from.is_finite() {
                    return no(format!("A {word} that goes on to infinity is not checked."));
                }
                if from.fract() != 0.0 || to.fract() != 0.0 {
                    return Ok(f64::NAN);
                }
                if to - from > 20000.0 {
                    return no(format!("This {word} has too many terms to check."));
                }
                let mut out = if word == "sum" { 0.0 } else { 1.0 };
                let mut k = from;
                while k <= to {
                    let mut sc = s.clone();
                    sc.vars.insert(counter.clone(), k);
                    let t = value(body, &sc, f)?;
                    out = if word == "sum" { out + t } else { out * t };
                    k += 1.0;
                }
                return Ok(out);
            }
            if latex != "\\int" {
                return no("Only single integrals are checked.");
            }
            let (inner, var) = integrand(n)?;
            let (Some(a), Some(b)) = (sub, sup) else {
                return no("An integral with no limits is compared by its slope; write it alone on one side of the = sign.");
            };
            let a = value(a, s, f)?;
            let b = value(b, s, f)?;
            f.measured = true;
            let g = |v: f64| {
                let mut sc = s.clone();
                sc.vars.insert(var.clone(), v);
                value(&inner, &sc, &mut Flags::default()).unwrap_or(f64::NAN)
            };
            area(g, a, b)
        }
        Node::Rel { .. } => return no("Only one comparison at a time can be checked here."),
        Node::List(_) => return no("A list of things is not a number."),
    })
}

fn defined(d: &Def, s: &Scope, f: &mut Flags) -> R<f64> {
    if s.depth > 8 {
        return no("The functions above are written in terms of each other.");
    }
    let mut sc = s.clone();
    sc.depth += 1;
    value(&d.body, &sc, f)
}

pub fn power(base: f64, e: f64) -> f64 {
    if !base.is_finite() || !e.is_finite() {
        return f64::NAN;
    }
    if base == 0.0 && e <= 0.0 {
        return f64::NAN;
    }
    if base < 0.0 && e.fract() != 0.0 {
        let mut q = 3.0;
        while q <= 99.0 {
            let p = (e * q).round();
            if (e * q - p).abs() <= 1e-9 * q {
                let size = base.abs().powf(e);
                return if (p.abs() as i64) % 2 == 1 { -size } else { size };
            }
            q += 2.0;
        }
        return f64::NAN;
    }
    base.powf(e)
}

/// The point a limit goes to, and its side: 2^+ is 2 from the right.
fn one_sided(n: &Node) -> (Node, i8) {
    if let Node::Pow { base, exp } = n
        && let Node::Sym(x) = &**exp
        && (x == "+" || x == "-")
    {
        return ((**base).clone(), if x == "+" { 1 } else { -1 });
    }
    match n {
        Node::Frac { num, den } => {
            let (t, side) = one_sided(den);
            if side != 0 {
                return (Node::Frac { num: num.clone(), den: Box::new(t) }, side);
            }
        }
        Node::Mul { left, right, explicit } => {
            let (t, side) = one_sided(right);
            if side != 0 {
                return (Node::Mul { left: left.clone(), right: Box::new(t), explicit: *explicit }, side);
            }
        }
        Node::Bin { op, left, right } => {
            let (t, side) = one_sided(right);
            if side != 0 {
                return (Node::Bin { op: op.clone(), left: left.clone(), right: Box::new(t) }, side);
            }
        }
        Node::Neg(a) => {
            let (t, side) = one_sided(a);
            if side != 0 {
                return (Node::Neg(Box::new(t)), side);
            }
        }
        _ => {}
    }
    (n.clone(), 0)
}

/// Where g is heading at a (side -1 left, 1 right, 0 both, which must agree).
fn limit(g: impl Fn(f64) -> f64, a: f64, side: i8) -> f64 {
    if a.is_infinite() {
        let dir = a.signum();
        let ys: Vec<f64> = [1e2, 1e3, 1e4, 1e6, 1e8].iter().map(|v| g(dir * v)).collect();
        let last = *ys.last().unwrap();
        if !last.is_finite() {
            return f64::NAN;
        }
        if (ys[4] - ys[3]).abs() < 1e-6 * (1.0 + last.abs()) {
            return tidy(last);
        }
        if ys.windows(2).all(|w| w[1].abs() > w[0].abs() * 5.0) {
            return last.signum() * f64::INFINITY;
        }
        return f64::NAN;
    }
    let one = |dir: f64| -> f64 {
        let ys: Vec<f64> = (3..=8).map(|k| g(a + dir * 10f64.powi(-k))).collect();
        if ys.iter().any(|y| !y.is_finite()) {
            return f64::NAN;
        }
        let n = ys.len();
        if ys[n - 1].abs() > 1e6 && ys.windows(2).all(|w| w[1].abs() > w[0].abs() * 3.0) {
            return ys[n - 1].signum() * f64::INFINITY;
        }
        if (ys[n - 1] - ys[n - 2]).abs() < 1e-5 * (1.0 + ys[n - 1].abs()) {
            let v = ys[n - 1];
            return if v.abs() < 1e-6 { 0.0 } else { to_precision(v, 7) };
        }
        f64::NAN
    };
    match side {
        1 => one(1.0),
        -1 => one(-1.0),
        _ => {
            let (l, r) = (one(-1.0), one(1.0));
            if l == r || (l - r).abs() <= 1e-5 * (1.0 + l.abs()) { l } else { f64::NAN }
        }
    }
}

/// The area under g from a to b (adaptive Simpson).
fn area(g: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    if !a.is_finite() || !b.is_finite() {
        return f64::NAN;
    }
    fn simpson(g: &dyn Fn(f64) -> f64, a: f64, b: f64, fa: f64, fm: f64, fb: f64, whole: f64, depth: u32) -> f64 {
        let m = (a + b) / 2.0;
        let (lm, rm) = ((a + m) / 2.0, (m + b) / 2.0);
        let (flm, frm) = (g(lm), g(rm));
        let left = (m - a) / 6.0 * (fa + 4.0 * flm + fm);
        let right = (b - m) / 6.0 * (fm + 4.0 * frm + fb);
        if depth == 0 || ((left + right - whole).abs() < 1e-11 * (1.0 + whole.abs())) {
            return left + right + (left + right - whole) / 15.0;
        }
        simpson(g, a, m, fa, flm, fm, left, depth - 1) + simpson(g, m, b, fm, frm, fb, right, depth - 1)
    }
    let (fa, fb, fm) = (g(a), g(b), g((a + b) / 2.0));
    if !(fa.is_finite() && fb.is_finite() && fm.is_finite()) {
        return f64::NAN;
    }
    let whole = (b - a) / 6.0 * (fa + 4.0 * fm + fb);
    tidy(simpson(&g, a, b, fa, fm, fb, whole, 18))
}

fn slope_of(body: &Node, var: &str, s: &Scope, order: u8, f: &mut Flags) -> R<f64> {
    if order > 2 {
        return no("Third and higher derivatives are not checked.");
    }
    f.measured = true;
    let x = *s.vars.get(var).unwrap_or(&f64::NAN);
    if !x.is_finite() {
        return Ok(f64::NAN);
    }
    let mut err = None;
    let mut g = |v: f64| {
        let mut sc = s.clone();
        sc.vars.insert(var.into(), v);
        match value(body, &sc, &mut Flags::default()) {
            Ok(y) => y,
            Err(e) => {
                err.get_or_insert(e);
                f64::NAN
            }
        }
    };
    let y = g(x);
    if !y.is_finite() {
        return Ok(f64::NAN);
    }
    let out = if order == 1 {
        // a five-point stencil, checked against a second step size; a corner has no slope
        let d = |h: f64, g: &mut dyn FnMut(f64) -> f64| (-g(x + 2.0 * h) + 8.0 * g(x + h) - 8.0 * g(x - h) + g(x - 2.0 * h)) / (12.0 * h);
        let h = 1e-3 * (1.0 + x.abs());
        let a = d(h, &mut g);
        let b = d(h / 4.0, &mut g);
        let left = (y - g(x - 1e-6 * (1.0 + x.abs()))) / (1e-6 * (1.0 + x.abs()));
        let right = (g(x + 1e-6 * (1.0 + x.abs())) - y) / (1e-6 * (1.0 + x.abs()));
        if (left - right).abs() > 1e-2 * (1.0 + left.abs()) {
            f64::NAN
        } else if (a - b).abs() <= 1e-6 * (1.0 + b.abs()) {
            b
        } else {
            f64::NAN
        }
    } else {
        let h = 1e-3 * (1.0 + x.abs());
        let d2 = |h: f64, g: &mut dyn FnMut(f64) -> f64| (-g(x + 2.0 * h) + 16.0 * g(x + h) - 30.0 * y + 16.0 * g(x - h) - g(x - 2.0 * h)) / (12.0 * h * h);
        let a = d2(h, &mut g);
        let b = d2(h / 2.0, &mut g);
        if (a - b).abs() <= 1e-4 * (1.0 + b.abs()) { b } else { f64::NAN }
    };
    if let Some(e) = err {
        return Err(e);
    }
    Ok(out)
}

fn slope_at(body: &Node, var: &str, s: &Scope, order: u8, f: &mut Flags) -> R<f64> {
    if !s.vars.contains_key(var) {
        return no(format!("The derivative is with respect to {var}, which is not in the line."));
    }
    slope_of(body, var, s, order, f)
}

fn without_dx(n: &Node) -> Option<(Node, String)> {
    if let Some(c) = is_dsym(n) {
        return Some((Node::Num("1".into()), c.to_string()));
    }
    if let Node::Mul { left, right, .. } = n
        && let Some(c) = is_dsym(right)
    {
        return Some(((**left).clone(), c.to_string()));
    }
    if let Node::Frac { num, den } = n {
        let top = match &**num {
            Node::Paren { open: '(', inner, .. } if !matches!(&**inner, Node::List(_)) => &**inner,
            other => other,
        };
        if let Some((b, v)) = without_dx(top) {
            return Some((Node::Frac { num: Box::new(b), den: den.clone() }, v));
        }
    }
    None
}
fn integrand(n: &Node) -> R<(Node, String)> {
    let Node::Large { body, .. } = n else { return no("The integral needs its dx at the end.") };
    let Some(body) = body else { return no("The integral needs its dx at the end.") };
    if let Some(found) = without_dx(body) {
        return Ok(found);
    }
    if let Node::Bin { op, left, right } = &**body
        && let Some((b, v)) = without_dx(right)
    {
        return Ok((Node::Bin { op: op.clone(), left: left.clone(), right: Box::new(b) }, v));
    }
    no("The integral needs its dx at the end.")
}
fn is_antiderivative(n: &Node) -> bool {
    matches!(unwrap(n), Node::Large { latex, sub: None, sup: None, .. } if latex == "\\int")
}

// ---------- letters ----------

fn letters(n: &Node, defs: &Defs, out: &mut BTreeSet<String>) {
    if let Some(c) = slope_sign(n) {
        out.insert(c.to_string());
        return;
    }
    if let Node::Frac { den, .. } = n
        && let Some(c) = is_dsym(den)
    {
        out.insert(c.to_string());
        return;
    }
    if is_dsym(n).is_some() {
        return;
    }
    match n {
        Node::Lim { under, arg } => {
            let mut inner = BTreeSet::new();
            letters(arg, defs, &mut inner);
            let under = under.as_deref().map(unwrap);
            let bound = match under {
                Some(Node::Rel { left, .. }) => letter_name(left),
                _ => None,
            };
            for name in inner {
                if Some(&name) != bound.as_ref() {
                    out.insert(name);
                }
            }
            if let Some(Node::Rel { right, .. }) = under {
                letters(right, defs, out);
            }
            return;
        }
        Node::Large { latex, sub: Some(a), sup: Some(b), body: Some(body) } if latex == "\\int" => {
            let bound = integrand(n).ok().map(|x| x.1);
            let mut inner = BTreeSet::new();
            letters(body, defs, &mut inner);
            for name in inner {
                if Some(&name) != bound.as_ref() {
                    out.insert(name);
                }
            }
            letters(a, defs, out);
            letters(b, defs, out);
            return;
        }
        Node::Large { latex, sub, sup, body } if latex == "\\sum" || latex == "\\prod" => {
            let start = sub.as_deref().map(unwrap);
            let counter = match start {
                Some(Node::Rel { left, .. }) => letter_name(left),
                _ => None,
            };
            if let Some(b) = body {
                let mut inner = BTreeSet::new();
                letters(b, defs, &mut inner);
                for name in inner {
                    if Some(&name) != counter.as_ref() {
                        out.insert(name);
                    }
                }
            }
            if let Some(Node::Rel { right, .. }) = start {
                letters(right, defs, out);
            }
            if let Some(s) = sup {
                letters(s, defs, out);
            }
            return;
        }
        Node::Prime(_) => {
            let (_, of) = primed(n).unwrap();
            if let Some(l) = letter_name(of)
                && let Some(d) = defs.get(&l)
            {
                letters(&d.body, defs, out);
                return;
            }
        }
        _ => {}
    }
    if matches!(n, Node::Var(_) | Node::Sym(_) | Node::Sub { .. })
        && let Some(name) = letter_name(n)
    {
        match defs.get(&name) {
            Some(d) => {
                if d.param.is_none() {
                    letters(&d.body, defs, out);
                }
            }
            None => {
                if name != "e" {
                    out.insert(name);
                }
            }
        }
        return;
    }
    if let Node::Mul { left, right, explicit: false } = n
        && let Node::Paren { .. } = &**right
    {
        let mark = primed(left);
        let head = mark.map(|m| m.1).unwrap_or(left);
        if let Some(l) = letter_name(head)
            && let Some(d) = defs.get(&l)
            && let Some(p) = &d.param
        {
            let mut inner = BTreeSet::new();
            letters(&d.body, defs, &mut inner);
            for name in inner {
                if &name != p {
                    out.insert(name);
                }
            }
            letters(right, defs, out);
            return;
        }
    }
    match n {
        Node::Num(_) | Node::Var(_) | Node::Sym(_) => {}
        Node::List(v) => v.iter().for_each(|m| letters(m, defs, out)),
        Node::Rel { left, right, .. } | Node::Bin { left, right, .. } | Node::Mul { left, right, .. } => {
            letters(left, defs, out);
            letters(right, defs, out);
        }
        Node::Frac { num, den } => {
            letters(num, defs, out);
            letters(den, defs, out);
        }
        Node::Pow { base, exp } => {
            letters(base, defs, out);
            letters(exp, defs, out);
        }
        Node::Neg(a) | Node::Prime(a) | Node::Fact(a) | Node::Abs(a) => letters(a, defs, out),
        Node::Paren { inner, .. } => letters(inner, defs, out),
        Node::Sub { base, sub } => {
            letters(base, defs, out);
            letters(sub, defs, out);
        }
        Node::Sqrt { arg, index } => {
            letters(arg, defs, out);
            if let Some(i) = index {
                letters(i, defs, out);
            }
        }
        Node::Fn { arg, power, base, .. } => {
            letters(arg, defs, out);
            if let Some(p) = power {
                letters(p, defs, out);
            }
            if let Some(b) = base {
                letters(b, defs, out);
            }
        }
        Node::Lim { arg, .. } => letters(arg, defs, out),
        Node::Large { sub, sup, body, .. } => {
            for x in [sub, sup, body].into_iter().flatten() {
                letters(x, defs, out);
            }
        }
    }
}

// ---------- reading a line ----------

const INEQUALITIES: [&str; 5] = ["<", ">", "<=", ">=", "!="];

fn chain(ast: &Node) -> (Vec<Node>, Vec<String>) {
    let mut parts = Vec::new();
    let mut ops = Vec::new();
    let mut n = ast;
    while let Node::Rel { op, left, right } = n {
        parts.insert(0, (**right).clone());
        ops.insert(0, op.clone());
        n = left;
    }
    parts.insert(0, n.clone());
    (parts, ops)
}

fn range_of(condition: &str) -> Option<Range> {
    let mut range = every_x();
    let re = crate::re(r"(?i)\band\b|[,;]");
    for piece in re.split(condition).map(str::trim).filter(|p| !p.is_empty()) {
        let (parts, ops) = chain(&parse_plain(piece).ok()?);
        for i in 0..ops.len() {
            let (mut op, other) = if letter_name(&parts[i]).as_deref() == Some("x") {
                (ops[i].clone(), &parts[i + 1])
            } else if letter_name(&parts[i + 1]).as_deref() == Some("x") {
                let flip = match ops[i].as_str() {
                    "<" => ">",
                    ">" => "<",
                    "<=" => ">=",
                    ">=" => "<=",
                    o => o,
                };
                (flip.to_string(), &parts[i])
            } else {
                return None;
            };
            let defs = Defs::new();
            let s = Scope { vars: HashMap::new(), defs: &defs, pm: 1.0, main: "x".into(), depth: 0 };
            let v = value(other, &s, &mut Flags::default()).ok()?;
            if v.is_nan() {
                return None;
            }
            match op.as_str() {
                "<" | "<=" => {
                    if v < range.hi {
                        range.hi = v;
                        range.hi_closed = op == "<=" && v.is_finite();
                    }
                }
                ">" | ">=" => {
                    if v > range.lo {
                        range.lo = v;
                        range.lo_closed = op == ">=" && v.is_finite();
                    }
                }
                "=" => {
                    range.lo = v;
                    range.hi = v;
                    range.lo_closed = true;
                    range.hi_closed = true;
                }
                "!=" => range.not.push(v),
                _ => return None,
            }
            op.clear();
        }
    }
    (range.lo <= range.hi).then_some(range)
}

#[derive(Clone, Debug)]
struct Name {
    letter: String,
    param: Option<String>,
    order: u8,
    variable: Option<String>,
    fresh: bool,
}

fn name_of(part: &Node) -> Option<Name> {
    let n = unwrap(part);
    let make = |letter: String, param: Option<String>, order: u8, variable: Option<String>| Some(Name { letter, param, order, variable, fresh: false });
    match n {
        Node::Var(v) if v == "y" => return make("y".into(), None, 0, None),
        Node::Prime(_) => {
            let (order, of) = primed(n).unwrap();
            if let Node::Var(v) = of {
                return make(v.clone(), None, order, None);
            }
        }
        Node::Frac { num, den } if is_dsym(den).is_some() => {
            let var = is_dsym(den).unwrap().to_string();
            if let Some(c) = is_dsym(num) {
                return make(c.to_string(), None, 1, Some(var));
            }
            if let Node::Mul { left, right, .. } = &**num
                && matches!(&**left, Node::Var(d) if d == "d")
                && let Node::Var(r) = &**right
            {
                return make(r.clone(), None, 1, Some(var));
            }
        }
        Node::Mul { left, right, explicit: false } => {
            if let Node::Paren { open: '(', inner, .. } = &**right {
                let inner = unwrap(inner);
                let mark = primed(left);
                let head = mark.map(|m| m.1).unwrap_or(left);
                if let (Node::Var(h), Node::Var(i)) = (head, inner)
                    && h != i
                    && h != "e"
                {
                    return make(h.clone(), Some(i.clone()), mark.map(|m| m.0).unwrap_or(0), None);
                }
            }
        }
        _ => {}
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
enum LineKind {
    Values,
    Solutions,
    Inequality,
}

#[derive(Clone, Debug)]
struct Line {
    continues: bool,
    range: Option<Range>,
    name: Option<Name>,
    name_node: Option<Node>,
    derivative: Option<Name>,
    kind: LineKind,
    values: Vec<Node>,
    equations: Vec<(Node, Node)>,
    parts: Vec<Node>,
    ops: Vec<String>,
}

/// An equation of the document, as the check reads it.
pub struct Source {
    pub plain: String,
    pub latex: Option<String>,
}

fn read_line(source: &Source, defs: &Defs) -> R<Line> {
    let mut text = source.plain.trim().to_string();
    let re = crate::re(r"\s*[.;]\s*$");
    text = re.replace(&text, "").to_string();
    let mut line = Line {
        continues: false,
        range: None,
        name: None,
        name_node: None,
        derivative: None,
        kind: LineKind::Values,
        values: vec![],
        equations: vec![],
        parts: vec![],
        ops: vec![],
    };
    if let Some(rest) = text.strip_prefix('=') {
        line.continues = true;
        text = rest.trim_start().to_string();
    }
    if text.is_empty() {
        return no("The line is empty.");
    }
    if let Some(l) = &source.latex {
        if l.contains("\\begin{cases}") {
            return no("Functions written in pieces are not checked here.");
        }
        let unread = crate::equation::unread_commands(l);
        if let Some(c) = unread.first() {
            return no(format!("This line has \\{c} in it, which the check cannot work out."));
        }
    }
    // where the line applies: y = sin x on [0, 2pi], ... for 0 < x < 1
    match crate::equation::split_domain(&text) {
        Ok(Some(d)) => {
            line.range = if d.condition == "otherwise" { None } else { range_of(&d.condition) };
            text = d.main;
        }
        _ => {
            if !text.contains('=')
                && let Ok(Some(d)) = crate::equation::split_domain(&format!("y = {text}"))
            {
                line.range = if d.condition == "otherwise" { None } else { range_of(&d.condition) };
                text = d.main.trim_start_matches("y = ").to_string();
            }
        }
    }
    let ast = parse_plain(&text).map_err(|e| Unsupported(format!("The line could not be read as maths: {}", e.0)))?;
    let mut ast = ast;
    if let Node::List(items) = &ast {
        let first = items[0].clone();
        let rest: Vec<Node> = items[1..].to_vec();
        let is_ineq = |n: &Node| {
            if !matches!(n, Node::Rel { .. }) {
                return false;
            }
            let (_, ops) = chain(n);
            let mut l = BTreeSet::new();
            letters(n, &Defs::new(), &mut l);
            ops.iter().all(|o| INEQUALITIES.contains(&o.as_str())) && l.contains("x") && l.len() == 1
        };
        if !rest.is_empty() && rest.iter().all(is_ineq) && matches!(first, Node::Rel { .. }) && chain(&first).1.iter().all(|o| o == "=") {
            let cond: Vec<&str> = text.split(',').skip(1).collect();
            line.range = range_of(&cond.join(" and "));
            ast = first;
        } else {
            let head = match &first {
                Node::Rel { op, left, .. } if op == "=" && !matches!(&**left, Node::Rel { .. }) => Some((**left).clone()),
                _ => None,
            };
            line.kind = LineKind::Solutions;
            for item in items {
                match item {
                    Node::Rel { op, left, right } if op == "=" && !matches!(&**left, Node::Rel { .. }) => line.equations.push(((**left).clone(), (**right).clone())),
                    other if !matches!(other, Node::Rel { .. }) && head.is_some() => line.equations.push((head.clone().unwrap(), other.clone())),
                    _ => return no("In a list of answers, write each one as x = a number."),
                }
            }
            return Ok(line);
        }
    }
    let (parts, ops) = chain(&ast);
    if ops.iter().any(|o| o == "->" || o == "~=") {
        return no(if ops.iter().any(|o| o == "~=") { "An \"about equal\" sign cannot be checked exactly." } else { "An arrow outside a limit is not checked." });
    }
    if ops.iter().any(|o| INEQUALITIES.contains(&o.as_str())) {
        if ops.iter().any(|o| o == "=") {
            return no("A line mixing = with an inequality is not checked.");
        }
        line.kind = LineKind::Inequality;
        line.parts = parts;
        line.ops = ops;
        return Ok(line);
    }
    line.values = parts.clone();
    if parts.len() >= 2 {
        let name = name_of(&parts[0]);
        let mut rest = BTreeSet::new();
        for p in &parts[1..] {
            letters(p, &Defs::new(), &mut rest);
        }
        let known = name.as_ref().is_some_and(|n| defs.get(&n.letter).is_some_and(|d| n.param.is_none() || d.param == n.param));
        if let Some(n) = name {
            if n.order > 0 && known {
                line.derivative = Some(n);
            } else if !rest.contains(&n.letter) {
                line.name = Some(Name { fresh: true, ..n });
                line.name_node = Some(parts[0].clone());
                line.values = parts[1..].to_vec();
            }
        }
    }
    Ok(line)
}

fn definitions(context: &[Source]) -> Defs {
    let mut defs = Defs::new();
    for source in context {
        if let Ok(line) = read_line(source, &defs)
            && line.kind == LineKind::Values
            && let Some(n) = &line.name
            && n.order == 0
        {
            defs.insert(n.letter.clone(), Def { param: n.param.clone(), body: line.values.last().unwrap().clone() });
        }
    }
    defs
}

// ---------- comparing ----------

fn scopes<'a>(variables: &BTreeSet<String>, range: Option<&Range>, defs: &'a Defs) -> Vec<Scope<'a>> {
    let names: Vec<String> = variables.iter().cloned().collect();
    let main = if names.contains(&"x".to_string()) {
        Some("x".to_string())
    } else if names.contains(&"t".to_string()) {
        Some("t".to_string())
    } else {
        names.first().cloned()
    };
    let others: Vec<String> = names.iter().filter(|n| Some(*n) != main.as_ref()).cloned().collect();
    let every = every_x();
    let points = match &main {
        Some(m) => sample_points(if m == "x" { range.unwrap_or(&every) } else { &every }),
        None => vec![0.0],
    };
    points
        .into_iter()
        .enumerate()
        .map(|(k, x)| {
            let mut vars = HashMap::new();
            if let Some(m) = &main {
                vars.insert(m.clone(), x);
            }
            for (j, name) in others.iter().enumerate() {
                vars.insert(name.clone(), OTHER_VALUES[(k * 5 + j * 7 + 3) % OTHER_VALUES.len()]);
            }
            Scope { vars, defs, pm: 1.0, main: main.clone().unwrap_or_else(|| "x".into()), depth: 0 }
        })
        .collect()
}

fn same_side(a: f64, b: f64, loose: bool) -> bool {
    if a == b {
        return true;
    }
    if !a.is_finite() || !b.is_finite() {
        return false;
    }
    (a - b).abs() <= if loose { 1e-5 } else { 1e-8 } * (1.0 + a.abs() + b.abs())
}
fn clearly_apart(a: f64, b: f64, loose: bool) -> bool {
    if !a.is_finite() || !b.is_finite() {
        return a != b;
    }
    (a - b).abs() > if loose { 1e-3 } else { 1e-6 } * (1.0 + a.abs() + b.abs())
}
fn has_value(v: f64) -> bool {
    !v.is_nan()
}

fn where_words(vars: &[(String, f64)]) -> String {
    if vars.is_empty() {
        return String::new();
    }
    format!("At {}", vars.iter().map(|(n, v)| format!("{n} = {}", spoken_number(*v))).collect::<Vec<_>>().join(", "))
}
fn sorted_vars(s: &Scope) -> Vec<(String, f64)> {
    let mut v: Vec<(String, f64)> = s.vars.iter().map(|(k, v)| (k.clone(), *v)).collect();
    // the main letter first, then the others in alphabetical order (as JS builds the object)
    v.sort_by(|a, b| (a.0 != s.main).cmp(&(b.0 != s.main)).then(a.0.cmp(&b.0)));
    v
}

#[derive(Debug, Default)]
struct Compared {
    result: &'static str,
    at: Vec<(String, f64)>,
    a: f64,
    b: f64,
    only_a: Option<Vec<(String, f64)>>,
    only_b: Option<Vec<(String, f64)>>,
    why: String,
    i: usize,
    slopes: bool,
    variables: BTreeSet<String>,
}

type Fx<'a> = Box<dyn Fn(&Scope, &mut Flags) -> R<f64> + 'a>;

fn compare(fa: &Fx, fb: &Fx, variables: &BTreeSet<String>, range: Option<&Range>, defs: &Defs) -> R<Compared> {
    let all = scopes(variables, range, defs);
    let (mut both, mut close, mut only_a, mut only_b, mut loose) = (0, None, None, None, false);
    for s in &all {
        let mut f = Flags::default();
        let a = fa(s, &mut f)?;
        let b = fb(s, &mut f)?;
        loose = loose || f.measured;
        if f.used_pm {
            return no("A plus-or-minus sign gives two values; it is checked only in a list of solutions.");
        }
        if !has_value(a) && !has_value(b) {
            continue;
        }
        if has_value(a) != has_value(b) {
            if has_value(a) {
                only_a.get_or_insert(sorted_vars(s));
            } else {
                only_b.get_or_insert(sorted_vars(s));
            }
            continue;
        }
        both += 1;
        if same_side(a, b, loose) {
            continue;
        }
        if clearly_apart(a, b, loose) {
            return Ok(Compared { result: "different", at: sorted_vars(s), a, b, ..Default::default() });
        }
        close.get_or_insert(sorted_vars(s));
    }
    if close.is_some() {
        return Ok(Compared { result: "unsure", why: "the two come out too close to tell apart".into(), ..Default::default() });
    }
    let enough = if variables.is_empty() { 1 } else { 5.min(all.len()) };
    if both < enough {
        let why = if variables.is_empty() {
            "one side could not be worked out by numbers"
        } else if both > 0 {
            "there are too few numbers where both have a value"
        } else {
            "no number tried gives both of them a value"
        };
        return Ok(Compared { result: "unsure", why: why.into(), only_a, only_b, ..Default::default() });
    }
    if variables.len() == 1 {
        let name = variables.iter().next().unwrap().clone();
        for k in -6..=6 {
            if only_a.is_some() && only_b.is_some() {
                break;
            }
            let k = k as f64;
            if name == "x"
                && let Some(r) = range
                && !inside(r, k)
            {
                continue;
            }
            let s = Scope { vars: HashMap::from([(name.clone(), k)]), defs, pm: 1.0, main: name.clone(), depth: 0 };
            let mut f = Flags::default();
            let (Ok(a), Ok(b)) = (fa(&s, &mut f), fb(&s, &mut f)) else { continue };
            if has_value(a) && !has_value(b) {
                only_a.get_or_insert(vec![(name.clone(), k)]);
            }
            if has_value(b) && !has_value(a) {
                only_b.get_or_insert(vec![(name.clone(), k)]);
            }
        }
    }
    Ok(Compared { result: "same", only_a, only_b, ..Default::default() })
}

fn comparer<'a>(a: &'a Node, b: &'a Node, defs: &Defs) -> R<(Fx<'a>, Fx<'a>, BTreeSet<String>, bool)> {
    let mut variables = BTreeSet::new();
    letters(a, defs, &mut variables);
    letters(b, defs, &mut variables);
    let (anti_a, anti_b) = (is_antiderivative(a), is_antiderivative(b));
    if anti_a || anti_b {
        let ia = if anti_a { Some(integrand(unwrap(a))?) } else { None };
        let ib = if anti_b { Some(integrand(unwrap(b))?) } else { None };
        let variable = ia.as_ref().or(ib.as_ref()).unwrap().1.clone();
        variables.insert(variable.clone());
        let side = move |inner: Option<(Node, String)>, part: &'a Node, variable: String| -> Fx<'a> {
            match inner {
                Some((body, _)) => Box::new(move |s: &Scope, f: &mut Flags| value(&body, s, f)),
                None => Box::new(move |s: &Scope, f: &mut Flags| slope_at(part, &variable, s, 1, f)),
            }
        };
        return Ok((side(ia, a, variable.clone()), side(ib, b, variable), variables, true));
    }
    Ok((Box::new(move |s: &Scope, f: &mut Flags| value(a, s, f)), Box::new(move |s: &Scope, f: &mut Flags| value(b, s, f)), variables, false))
}

fn roots(g: &dyn Fn(f64) -> R<f64>, lo: f64, hi: f64) -> R<Option<Vec<f64>>> {
    const N: usize = 4000;
    let xs: Vec<f64> = (0..=N).map(|i| lo + (hi - lo) * i as f64 / N as f64).collect();
    let mut vs = Vec::with_capacity(N + 1);
    for &x in &xs {
        vs.push(g(x)?);
    }
    let mut sizes: Vec<f64> = vs.iter().filter(|v| v.is_finite()).map(|v| v.abs()).collect();
    if sizes.is_empty() {
        return Ok(Some(vec![]));
    }
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let scale = 1.0 + sizes[sizes.len() / 2];
    if vs.iter().filter(|v| **v == 0.0).count() > 40 {
        return Ok(None);
    }
    let mut found = Vec::new();
    for i in 0..=N {
        if !vs[i].is_finite() {
            continue;
        }
        if vs[i] == 0.0 {
            found.push(xs[i]);
            continue;
        }
        if i == 0 || !vs[i - 1].is_finite() {
            continue;
        }
        if vs[i - 1] * vs[i] < 0.0 {
            let (mut a, mut b, mut fa) = (xs[i - 1], xs[i], vs[i - 1]);
            for _ in 0..80 {
                let m = (a + b) / 2.0;
                let fm = g(m)?;
                if !fm.is_finite() {
                    a = f64::NAN;
                    break;
                }
                if fm == 0.0 {
                    a = m;
                    b = m;
                    break;
                }
                if fa * fm < 0.0 {
                    b = m;
                } else {
                    a = m;
                    fa = fm;
                }
            }
            let r = (a + b) / 2.0;
            if r.is_finite() && g(r)?.abs() <= 1e-7 * scale {
                found.push(r);
            }
        } else if i < N && vs[i + 1].is_finite() && vs[i].abs() < vs[i - 1].abs() && vs[i].abs() <= vs[i + 1].abs() {
            let (mut a, mut b) = (xs[i - 1], xs[i + 1]);
            let phi = (5f64.sqrt() - 1.0) / 2.0;
            for _ in 0..70 {
                let c = b - phi * (b - a);
                let d = a + phi * (b - a);
                if g(c)?.abs() < g(d)?.abs() {
                    b = d;
                } else {
                    a = c;
                }
            }
            let r = (a + b) / 2.0;
            if g(r)?.abs() <= 1e-9 * scale {
                found.push(r);
            }
        }
    }
    let mut near: Vec<f64> = found
        .into_iter()
        .map(|v| {
            let n = (v * 1e6).round() / 1e6;
            if (v - n).abs() < 1e-8 { n } else { v }
        })
        .collect();
    near.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut out: Vec<f64> = Vec::new();
    for r in near {
        if out.last().is_none_or(|l| (r - l).abs() > 1e-6 * (1.0 + r.abs())) {
            out.push(if r == 0.0 { 0.0 } else { r });
        }
    }
    Ok(Some(out))
}

fn zero_function(line: &Line) -> impl Fn(&Scope, &mut Flags) -> R<f64> + '_ {
    move |s: &Scope, flags: &mut Flags| {
        let pairs: Vec<(&Node, &Node)> = if line.kind == LineKind::Solutions {
            line.equations.iter().map(|(a, b)| (a, b)).collect()
        } else {
            vec![(&line.values[0], &line.values[1])]
        };
        let mut out = 1.0;
        for (l, r) in pairs {
            let mut probe = Flags::default();
            let mut sc = s.clone();
            sc.pm = 1.0;
            let mut term = value(l, &sc, &mut probe)? - value(r, &sc, &mut probe)?;
            if probe.used_pm {
                sc.pm = -1.0;
                term *= value(l, &sc, &mut Flags::default())? - value(r, &sc, &mut Flags::default())?;
            }
            if probe.measured {
                flags.measured = true;
            }
            out *= term;
        }
        Ok(out)
    }
}

fn search_range(range: Option<&Range>) -> (f64, f64, bool) {
    let r = range.cloned().unwrap_or_else(every_x);
    if r.lo.is_finite() && r.hi.is_finite() {
        (r.lo, r.hi, true)
    } else if r.lo.is_finite() {
        (r.lo, r.lo + 100.0, false)
    } else if r.hi.is_finite() {
        (r.hi - 100.0, r.hi, false)
    } else {
        (-50.0, 50.0, false)
    }
}

fn listed(name: &str, values: &[f64]) -> String {
    let shown: Vec<String> = values.iter().take(4).map(|v| format!("{name} = {}", spoken_number(*v))).collect();
    let joined = if shown.len() == 2 { shown.join(" and ") } else { shown.join(", ") };
    if values.len() > 4 { format!("{joined}, and {} more", values.len() - 4) } else { joined }
}

fn line_letters(line: &Line, defs: &Defs) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let nodes: Vec<&Node> = match line.kind {
        LineKind::Solutions => line.equations.iter().flat_map(|(a, b)| [a, b]).collect(),
        LineKind::Inequality => line.parts.iter().collect(),
        LineKind::Values => line.values.iter().collect(),
    };
    for n in nodes {
        letters(n, defs, &mut out);
    }
    out
}

pub struct Verdict {
    pub verdict: &'static str,
    pub message: String,
}
fn v(verdict: &'static str, message: impl Into<String>) -> R<Verdict> {
    Ok(Verdict { verdict, message: message.into() })
}

fn compare_solutions(above: &Line, current: &Line, range: Option<&Range>, defs: &Defs) -> R<Verdict> {
    let mut variables = line_letters(above, defs);
    variables.extend(line_letters(current, defs));
    if variables.is_empty() {
        return no("Neither line has a letter to solve for.");
    }
    let ga = zero_function(above);
    let gc = zero_function(current);
    if above.kind == LineKind::Values && current.kind == LineKind::Values {
        let (mut ratio, mut steady, mut broken) = (None::<f64>, 0, false);
        for s in scopes(&variables, range, defs) {
            let a = ga(&s, &mut Flags::default())?;
            let c = gc(&s, &mut Flags::default())?;
            if !a.is_finite() || !c.is_finite() || a.abs() < 1e-9 {
                continue;
            }
            let q = c / a;
            let r = *ratio.get_or_insert(q);
            if q == 0.0 || (q - r).abs() > 1e-8 * (1.0 + r.abs()) {
                broken = true;
                break;
            }
            steady += 1;
        }
        if !broken && steady >= 5 {
            return v("same", "Same as the line above: the same was done to both sides.");
        }
    }
    let names: Vec<String> = variables.iter().cloned().collect();
    let main = if names.contains(&"x".into()) { "x".to_string() } else if names.contains(&"t".into()) { "t".to_string() } else { names[0].clone() };
    let others: Vec<String> = names.iter().filter(|n| **n != main).cloned().collect();
    let (lo, hi, given) = search_range(if main == "x" { range } else { None });
    let span = if given { String::new() } else { format!(" between {} and {}", spoken_number(lo), spoken_number(hi)) };
    let mut shown: Option<String> = None;
    let rounds = if others.is_empty() { 1 } else { 3 };
    for round in 0..rounds {
        let mut fixed = HashMap::new();
        for (j, name) in others.iter().enumerate() {
            fixed.insert(name.clone(), OTHER_VALUES[(round * 5 + j * 7 + 3) % OTHER_VALUES.len()]);
        }
        let at = |g: &dyn Fn(&Scope, &mut Flags) -> R<f64>, x: f64| -> R<f64> {
            let mut vars = fixed.clone();
            vars.insert(main.clone(), x);
            let s = Scope { vars, defs, pm: 1.0, main: main.clone(), depth: 0 };
            g(&s, &mut Flags::default())
        };
        let ra = roots(&|x| at(&ga, x), lo, hi)?;
        let rc = roots(&|x| at(&gc, x), lo, hi)?;
        let (Some(ra), Some(rc)) = (ra, rc) else {
            return v("unsure", format!("Could not compare the solutions: one of the lines is true for a whole stretch of {main}."));
        };
        let near = |list: &[f64], r: f64| list.iter().any(|v| (v - r).abs() <= 1e-6 * (1.0 + r.abs()));
        let added: Vec<f64> = rc.iter().cloned().filter(|r| !near(&ra, *r)).collect();
        let lost: Vec<f64> = ra.iter().cloned().filter(|r| !near(&rc, *r)).collect();
        let with_others = if others.is_empty() {
            String::new()
        } else {
            format!("With {}: ", others.iter().map(|n| format!("{n} = {}", spoken_number(fixed[n]))).collect::<Vec<_>>().join(", "))
        };
        if !added.is_empty() || !lost.is_empty() {
            let mut parts = Vec::new();
            if !added.is_empty() {
                parts.push(format!("this line has {}, which the line above does not", listed(&main, &added)));
            }
            if !lost.is_empty() {
                parts.push(format!("the line above has {}, which is missing here", listed(&main, &lost)));
            }
            let text = parts.join("; and ");
            let mut t = text.clone();
            if let Some(c) = t.get_mut(0..1) {
                c.make_ascii_uppercase();
            }
            return v("different", format!("Not the same solutions as the line above. {with_others}{t}."));
        }
        if ra.is_empty() {
            return v(
                "unsure",
                format!(
                    "Could not compare the solutions: {}neither line has a solution{}.",
                    with_others.to_lowercase(),
                    if span.is_empty() { " in its interval".to_string() } else { span.clone() }
                ),
            );
        }
        shown.get_or_insert(format!("{with_others}{}", listed(&main, &ra)));
    }
    v(
        "same",
        format!(
            "Same solutions as the line above{span}{}: {}.",
            if others.is_empty() { "" } else { " at the values tried" },
            shown.unwrap()
        ),
    )
}

fn holds(line: &Line, s: &Scope) -> R<Option<bool>> {
    for i in 0..line.ops.len() {
        let a = value(&line.parts[i], s, &mut Flags::default())?;
        let b = value(&line.parts[i + 1], s, &mut Flags::default())?;
        if !a.is_finite() || !b.is_finite() {
            return Ok(None);
        }
        let ok = match line.ops[i].as_str() {
            "<" => a < b,
            ">" => a > b,
            "<=" => a <= b,
            ">=" => a >= b,
            _ => a != b,
        };
        if !ok {
            return Ok(Some(false));
        }
    }
    Ok(Some(true))
}

fn compare_inequalities(above: &Line, current: &Line, range: Option<&Range>, defs: &Defs) -> R<Verdict> {
    let mut variables = line_letters(above, defs);
    variables.extend(line_letters(current, defs));
    if variables.len() != 1 {
        return no("Inequalities are checked only with one letter.");
    }
    let main = variables.iter().next().unwrap().clone();
    let (lo, hi, _) = search_range(if main == "x" { range } else { None });
    let at = |x: f64| Scope { vars: HashMap::from([(main.clone(), x)]), defs, pm: 1.0, main: main.clone(), depth: 0 };
    let mut points: Vec<f64> = (0..=800).map(|i| lo + (hi - lo) * (i as f64 + 0.37) / 801.0).collect();
    for line in [above, current] {
        for i in 0..line.ops.len() {
            let g = |x: f64| -> R<f64> { Ok(value(&line.parts[i], &at(x), &mut Flags::default())? - value(&line.parts[i + 1], &at(x), &mut Flags::default())?) };
            points.extend(roots(&g, lo, hi)?.unwrap_or_default());
        }
    }
    let mut k = (lo * 2.0).ceil();
    while k <= hi * 2.0 && k - lo * 2.0 <= 400.0 {
        points.push(k / 2.0);
        k += 1.0;
    }
    let short = |x: f64| if x.fract() == 0.0 { 0 } else if (x * 2.0).fract() == 0.0 { 1 } else { 2 };
    points.sort_by(|a, b| short(*a).cmp(&short(*b)).then(a.abs().partial_cmp(&b.abs()).unwrap()));
    for x in points {
        let (a, c) = (holds(above, &at(x))?, holds(current, &at(x))?);
        let (Some(a), Some(c)) = (a, c) else { continue };
        if a == c {
            continue;
        }
        return v(
            "different",
            format!(
                "Not the same as the line above: {main} = {} makes {}.",
                spoken_number(x),
                if a { "the line above true but not this line" } else { "this line true but not the line above" }
            ),
        );
    }
    v("same", "Same as the line above: the same numbers make both lines true.")
}

const ORDINAL: [&str; 6] = ["first", "second", "third", "fourth", "fifth", "sixth"];
fn part_name(i: usize, count: usize) -> String {
    if count == 2 {
        return if i == 0 { "left side".into() } else { "right side".into() };
    }
    match ORDINAL.get(i) {
        Some(o) => format!("{o} part"),
        None => format!("number {} part", i + 1),
    }
}

fn inside_line(line: &Line, range: Option<&Range>, defs: &Defs) -> R<Compared> {
    for i in 0..line.values.len().saturating_sub(1) {
        let (fa, fb, variables, slopes) = comparer(&line.values[i], &line.values[i + 1], defs)?;
        let mut out = compare(&fa, &fb, &variables, range, defs)?;
        if out.result != "same" {
            out.i = i;
            out.slopes = slopes;
            out.variables = variables;
            return Ok(out);
        }
    }
    Ok(Compared { result: "same", ..Default::default() })
}

fn lost_and_gained(out: &Compared, above: &str, here: &str) -> String {
    let mut notes: Vec<String> = Vec::new();
    let at = |vars: &Vec<(String, f64)>, first: bool| {
        let w = where_words(vars);
        if first { w.replacen("At", "at", 1) } else { w }
    };
    if let Some(a) = &out.only_a {
        notes.push(format!("{} {above} has a value and {here} has none.", at(a, notes.is_empty())));
    }
    if let Some(b) = &out.only_b {
        notes.push(format!("{} {here} has a value and {above} has none.", at(b, notes.is_empty())));
    }
    if notes.is_empty() { String::new() } else { format!(" One difference: {}", notes.join(" ")) }
}

/// The line check. current and previous are equations of the document (previous may be None);
/// context: the equation lines further up, top first, for the functions they name.
pub fn check_line(current: &Source, previous: Option<&Source>, context: &[Source]) -> Verdict {
    match check(current, previous, context) {
        Ok(v) => v,
        Err(Unsupported(m)) => Verdict { verdict: "unsure", message: format!("Could not check this line. {m}") },
    }
}

fn has_pm(n: &Node) -> bool {
    format!("{n:?}").contains("\\\\pm") || format!("{n:?}").contains("\"+-\"")
}

fn check(current: &Source, previous: Option<&Source>, context: &[Source]) -> R<Verdict> {
    let all: Vec<&Source> = context.iter().chain(previous).collect();
    let defs = definitions_ref(&all);
    let defs_above = definitions(context);
    let mut line = read_line(current, &defs)?;
    let (mut above, mut above_problem) = (None, None);
    if let Some(p) = previous {
        match read_line(p, &defs_above) {
            Ok(l) => above = Some(l),
            Err(Unsupported(m)) => above_problem = Some(m),
        }
    }
    let range = line.range.clone().or_else(|| above.as_ref().and_then(|a| a.range.clone()));
    let range = range.as_ref();

    if line.kind == LineKind::Inequality {
        if let Some(a) = &above
            && a.kind == LineKind::Inequality
        {
            return compare_inequalities(a, &line, range, &defs);
        }
        return v(
            "alone",
            if above.is_some() { "This line is an inequality and the line above is not, so they are not compared." } else { "There is no line above this one to compare with." },
        );
    }
    let mut own = Compared { result: "same", ..Default::default() };
    let two_signs = line.kind == LineKind::Values && line.values.iter().any(has_pm);
    if two_signs && line.values.len() != 2 {
        return no("A plus-or-minus sign is checked only in a line such as x = +-2.");
    }
    if two_signs {
        own.result = "different";
    } else if line.kind == LineKind::Values && line.values.len() >= 2 {
        own = inside_line(&line, range, &defs)?;
    }
    let above_own = match &above {
        Some(a) if a.kind == LineKind::Values && a.values.len() == 2 && a.name.is_none() => inside_line(a, a.range.as_ref().or(range), &defs_above)?,
        _ => Compared { result: "same", ..Default::default() },
    };
    let above_is_equation = above.as_ref().is_some_and(|a| a.kind == LineKind::Solutions) || above_own.result == "different";
    if above_is_equation
        && line.kind == LineKind::Values
        && line.name.as_ref().is_some_and(|n| n.fresh && n.order == 0 && n.param.is_none())
        && line_letters(above.as_ref().unwrap(), &defs_above).contains(&line.name.as_ref().unwrap().letter)
    {
        let mut vals = vec![line.name_node.clone().unwrap()];
        vals.extend(line.values.clone());
        line.values = vals;
        line.name = None;
        if !two_signs {
            own = inside_line(&line, range, &defs)?;
        }
    }
    let is_equation = line.kind == LineKind::Solutions
        || (!line.continues && own.result == "different" && line.values.len() == 2 && line.name.is_none() && line.derivative.is_none());
    if is_equation && above_is_equation {
        return compare_solutions(above.as_ref().unwrap(), &line, range, &defs);
    }
    if two_signs {
        return v("alone", "A plus-or-minus line gives two answers. It is compared only with an equation to solve on the line above.");
    }
    if own.result == "unsure" {
        return v("unsure", format!("Could not check this line: {}.", own.why));
    }
    if own.result == "different" {
        let count = line.values.len();
        let (first, second) = (part_name(own.i, count), part_name(own.i + 1, count));
        let mut also = String::new();
        if count == 2 && own.variables.len() == 1 && !own.slopes {
            let (lo, hi, _) = search_range(range);
            let main = own.variables.iter().next().unwrap().clone();
            let z = zero_function(&line);
            let meet = roots(
                &|x| {
                    let s = Scope { vars: HashMap::from([(main.clone(), x)]), defs: &defs, pm: 1.0, main: main.clone(), depth: 0 };
                    z(&s, &mut Flags::default())
                },
                lo,
                hi,
            )
            .ok()
            .flatten();
            if let Some(m) = &meet {
                also = if m.is_empty() {
                    format!(" They are never equal between {} and {}.", spoken_number(lo), spoken_number(hi))
                } else {
                    format!(" They are equal only at {}.", listed(&main, m))
                };
            }
        }
        if let Some(d) = &line.derivative
            && own.i == 0
        {
            let word = if d.order == 2 { "second derivative" } else { "derivative" };
            return v(
                "different",
                format!(
                    "Not the {word} of {} written above. {} the {word} is {} and this line gives {}.",
                    d.letter,
                    where_words(&own.at),
                    spoken_number(own.a),
                    spoken_number(own.b)
                ),
            );
        }
        let letters_here = own.variables.len();
        let only_at = also.contains("only at");
        let what = if own.slopes {
            "The slope of the answer is not what is inside the integral".to_string()
        } else if letters_here == 0 {
            format!("The {first} and the {second} of this line are not equal")
        } else if only_at {
            let at = also.split("only at ").nth(1).unwrap_or("").trim_end_matches('.').to_string();
            format!("The two sides of this line are equal only at {at}, not for every {}", own.variables.iter().next().unwrap())
        } else {
            format!("The {first} and the {second} of this line are not equal for every number")
        };
        if only_at {
            also.clear();
        }
        let w = where_words(&own.at);
        let numbers = if own.slopes {
            let anti = is_antiderivative(&line.values[own.i]);
            format!(
                "{w} the slope of the answer is {} and the inside of the integral is {}.",
                spoken_number(if anti { own.b } else { own.a }),
                spoken_number(if anti { own.a } else { own.b })
            )
        } else if w.is_empty() {
            format!("The {first} is {} and the {second} is {}.", spoken_number(own.a), spoken_number(own.b))
        } else {
            format!("{w} the {first} is {} and the {second} is {}.", spoken_number(own.a), spoken_number(own.b))
        };
        return v("different", format!("{what}. {numbers}{also}"));
    }
    let own_words = if line.kind == LineKind::Values && line.values.len() >= 2 {
        if line.values.len() == 2 { "The two sides of this line are equal".to_string() } else { format!("The {} parts of this line are equal", line.values.len()) }
    } else {
        String::new()
    };
    let own_note = if own.only_a.is_some() || own.only_b.is_some() { lost_and_gained(&own, "the left side", "the right side") } else { String::new() };
    if let Some(d) = &line.derivative {
        let word = if d.order == 2 { "second derivative" } else { "derivative" };
        return v("same", format!("Right: this is the {word} of {} written above.{own_note}", d.letter));
    }
    let Some(above) = above else {
        if let Some(p) = above_problem {
            return v("unsure", format!("{}The line above could not be read, so it is not compared. {p}", if own_words.is_empty() { String::new() } else { format!("{own_words}. ") }));
        }
        return if own_words.is_empty() {
            v("alone", "There is no equation above this line to compare with.")
        } else {
            v("same", format!("{own_words}.{own_note} There is no line above to compare with."))
        };
    };
    if line.kind == LineKind::Solutions {
        return v("alone", "This line is a list of answers and the line above is not an equation to solve, so they are not compared.");
    }
    if line.continues && above.kind != LineKind::Values {
        return v(
            "alone",
            format!(
                "This line starts with =, but the line above is {}, so there is nothing for it to be equal to.",
                if above.kind == LineKind::Inequality { "an inequality" } else { "a list of answers" }
            ),
        );
    }
    if (above_is_equation && !line.continues) || above.kind != LineKind::Values {
        return v(
            if own_words.is_empty() { "alone" } else { "same" },
            format!(
                "{}The line above is {} and this line is not, so they are not compared.",
                if own_words.is_empty() { String::new() } else { format!("{own_words}.{own_note} ") },
                if above.kind == LineKind::Inequality { "an inequality" } else { "an equation to solve" }
            ),
        );
    }
    let from = above.values.last().unwrap().clone();
    let to = line.values[0].clone();
    let above_order = above.name.as_ref().map(|n| n.order).or(above.derivative.as_ref().map(|d| d.order)).unwrap_or(0);
    let order = match &line.name {
        Some(n) if n.fresh => n.order.saturating_sub(above_order),
        _ => 0,
    };
    if order == 0
        && !line.continues
        && let (Some(ln), Some(an)) = (&line.name, &above.name)
        && ln.fresh
        && an.fresh
        && an.order == 0
        && ln.letter != an.letter
    {
        return v(
            if own_words.is_empty() { "alone" } else { "same" },
            format!(
                "{}This line names {} and the line above names {}, so they are not compared.",
                if own_words.is_empty() { String::new() } else { format!("{own_words}. ") },
                ln.letter,
                an.letter
            ),
        );
    }
    let tail = if !own_words.is_empty() && line.values.len() >= 2 { format!(" {own_words} too.{own_note}") } else { String::new() };
    let out;
    let measured_slope;
    let mut variables = BTreeSet::new();
    if order > 0 {
        letters(&from, &defs_above, &mut variables);
        letters(&to, &defs, &mut variables);
        let names: Vec<String> = variables.iter().cloned().collect();
        let ln = line.name.as_ref().unwrap();
        let variable = ln
            .variable
            .clone()
            .or(ln.param.clone())
            .or(above.name.as_ref().and_then(|n| n.param.clone()))
            .or_else(|| if names.contains(&"x".into()) { Some("x".into()) } else if names.contains(&"t".into()) { Some("t".into()) } else { names.first().cloned() });
        let Some(variable) = variable else { return no("The line above has no letter to take the derivative with.") };
        variables.insert(variable.clone());
        let da = &defs_above;
        let fa: Fx = Box::new(|s: &Scope, f: &mut Flags| {
            f.measured = true;
            let mut sc = s.clone();
            sc.defs = da;
            slope_of(&from, &variable, &sc, order, f)
        });
        let fb: Fx = Box::new(|s: &Scope, f: &mut Flags| value(&to, s, f));
        out = compare(&fa, &fb, &variables, range, &defs)?;
        measured_slope = true;
    } else {
        let (fa0, fb, vars, slopes) = comparer(&from, &to, &defs)?;
        variables = vars;
        let da = &defs_above;
        let from_ref = &from;
        let fa: Fx = if slopes {
            fa0
        } else {
            Box::new(move |s: &Scope, f: &mut Flags| {
                let mut sc = s.clone();
                sc.defs = da;
                value(from_ref, &sc, f)
            })
        };
        out = compare(&fa, &fb, &variables, range, &defs)?;
        measured_slope = false;
    }
    if out.result == "unsure" {
        return v("unsure", format!("Could not compare with the line above: {}.{tail}", out.why));
    }
    if measured_slope {
        let word = if order == 2 { "second derivative" } else { "derivative" };
        if out.result == "same" {
            return v("same", format!("Right: this is the {word} of the line above.{tail}"));
        }
        return v(
            "different",
            format!(
                "Not the {word} of the line above. {} the {word} is {} and this line gives {}.",
                where_words(&out.at),
                spoken_number(out.a),
                spoken_number(out.b)
            ),
        );
    }
    if out.result == "same" {
        return v(
            "same",
            format!(
                "{}{}{tail}",
                if line.continues { "Equal to the line above." } else { "Same as the line above." },
                lost_and_gained(&out, "the line above", "this line")
            ),
        );
    }
    if !own_words.is_empty() {
        let names: Vec<String> = variables.iter().cloned().collect();
        let variable = if names.contains(&"x".into()) { Some("x".to_string()) } else if names.contains(&"t".into()) { Some("t".to_string()) } else { names.first().cloned() };
        if let Some(variable) = variable {
            let da = &defs_above;
            let fa: Fx = Box::new(|s: &Scope, f: &mut Flags| {
                f.measured = true;
                let mut sc = s.clone();
                sc.defs = da;
                slope_of(&from, &variable, &sc, 1, f)
            });
            let fb: Fx = Box::new(|s: &Scope, f: &mut Flags| value(&to, s, f));
            if let Ok(sl) = compare(&fa, &fb, &variables, range, &defs)
                && sl.result == "same"
            {
                return v("same", format!("Right: this is the derivative of the line above.{tail}"));
            }
        }
    }
    let w = where_words(&out.at);
    v(
        "different",
        format!(
            "{}. {} the line above is {} and this line is {}.{}",
            if line.continues { "Not equal to the line above" } else { "Not the same as the line above" },
            if w.is_empty() { "Here".to_string() } else { w },
            spoken_number(out.a),
            spoken_number(out.b),
            if own_words.is_empty() { String::new() } else { format!(" {own_words} with each other.") }
        ),
    )
}

fn definitions_ref(context: &[&Source]) -> Defs {
    let mut defs = Defs::new();
    for source in context {
        if let Ok(line) = read_line(source, &defs)
            && line.kind == LineKind::Values
            && let Some(n) = &line.name
            && n.order == 0
        {
            defs.insert(n.letter.clone(), Def { param: n.param.clone(), body: line.values.last().unwrap().clone() });
        }
    }
    defs
}
