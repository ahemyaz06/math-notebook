//! F9, the line check: is this line of work still the same maths as the line above it?
//! Both lines are worked out at the same fixed numbers and compared; no AI and no algebra
//! system. Two expressions that agree at many different numbers are almost surely the same.
//! Anything unsure says so: a wrong "not the same" would be worse than no answer.

use crate::equation::{Node, parse_plain};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};

mod moving;
mod solving;
use moving::{has_itself, rates, under_signs, when_they_change};
use solving::{Claim, Interval};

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
    /// Written in terms of itself, straight away or through the others, as f(n) = f(n - 1) + 2 is.
    /// Working it out would never end.
    itself: bool,
    /// The letter that the slope is over, where the line says so: the x of dy/dx = 2x.
    over: Option<String>,
    /// The number of the line that gives it, from the top.
    at: usize,
    /// A function r(t) that may stand as r too.
    bare: bool,
}
impl Def {
    /// x = 3, put into all the lines.
    fn number(body: Node) -> Self {
        Def { param: None, body, itself: false, over: None, at: usize::MAX, bare: false }
    }
}
/// What the lines above give, by name: f, y, A or v_0, and f' and f'' where a line gives those.
type Defs = HashMap<String, Def>;
fn with_primes(letter: &str, order: u8) -> String {
    letter.to_string() + &"'".repeat(order as usize)
}

/// What the lines above give for a letter.
fn given<'a>(defs: &'a Defs, letter: &str) -> R<Option<&'a Def>> {
    match defs.get(letter) {
        Some(d) if d.itself => no(in_terms_of_itself(letter)),
        d => Ok(d),
    }
}
fn in_terms_of_itself(letter: &str) -> String {
    format!("{letter} is written in terms of itself, which the check cannot work out.")
}
/// f'' (order 2) as the lines above give it: f, or else f'' or f', and how many slopes of that are
/// still to take. `over`: the letter the slope is over, where that is known; dy/dx is not dy/du.
fn written<'a>(defs: &'a Defs, letter: &str, order: u8, over: Option<&str>) -> R<Option<(&'a Def, u8)>> {
    // (x = 6 at one moment says nothing about dx/dt)
    if let Some(d) = given(defs, letter)?
        && (order == 0 || d.at < usize::MAX)
    {
        // (a short piece of a curve comes with its slopes)
        let own = defs.get(&with_primes(letter, order)).filter(|_| d.bare && (over.is_none() || over == d.over.as_deref()));
        return Ok(Some(own.map_or((d, order), |own| (own, 0))));
    }
    for k in (1..=order).rev() {
        if let Some(d) = given(defs, &with_primes(letter, k))? {
            let its = d.over.as_deref().or(d.param.as_deref());
            return Ok(Some((d, order - k)).filter(|_| over.is_none() || its.is_none() || its == over));
        }
    }
    Ok(None)
}
/// What u stands for after u = 2x + 1. None for a function, which needs its brackets.
fn named<'a>(defs: &'a Defs, letter: &str) -> Option<&'a Def> {
    defs.get(letter).filter(|d| d.param.is_none() && !d.itself)
}

#[derive(Clone)]
struct Scope<'a> {
    vars: HashMap<String, f64>,
    defs: &'a Defs,
    pm: f64,
    main: String,
    /// While a slope is measured: the numbers in the middle, from where the area under an integral
    /// with no limits is counted.
    middle: Option<Box<HashMap<String, f64>>>,
}
impl<'a> Scope<'a> {
    fn new(vars: HashMap<String, f64>, defs: &'a Defs, main: &str) -> Self {
        Scope { vars, defs, pm: 1.0, main: main.to_string(), middle: None }
    }
    /// The same place with another number for one letter, and without what the old one gave: a new
    /// x gives u = 2x + 1 a new value too.
    fn with(&self, letter: &str, number: f64) -> Self {
        let mut there = self.clone();
        there.vars.retain(|name, _| name == letter || !named(self.defs, name).is_some_and(|d| uses(&d.body, letter, self.defs)));
        there.vars.insert(letter.to_string(), number);
        there
    }
}

#[derive(Default)]
struct Flags {
    used_pm: bool,
    measured: bool,
    /// A limit that does not exist: where it goes from the left and from the right.
    two_ways: Option<(f64, f64)>,
}

// An area takes thousands of values of the function inside it, and looking for the numbers where
// two sides meet takes thousands of areas: F9 could stop the program for minutes. So one check
// works out only so many values. (A count, not a time: a line gets the same answer everywhere.)
const MOST_VALUES: u32 = 2_000_000;
const MOST_VALUES_TO_SEARCH: u32 = 1_000_000;
const MOST_VALUES_OF_AN_AREA: u32 = 50_000;
thread_local! {
    /// How many values this check may still work out.
    static LEFT: Cell<u32> = const { Cell::new(MOST_VALUES) };
    /// Has an area or a long sum given up since this was last set to false? What it comes to is
    /// then unknown, which is not the same as having no value.
    static GAVE_UP: Cell<bool> = const { Cell::new(false) };
    /// How the work is read now, and the other ways to read it that came up on the way.
    static READING: Cell<Reading> = const { Cell::new(AS_WRITTEN) };
    static COULD_BE: Cell<Reading> = const { Cell::new(AS_WRITTEN) };
    /// The theta of x = 3 sin theta, and the y of a dy/dx after x = sin y.
    static ANGLE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The t of t = sqrt(2h/g) after h = 1/2 g t^2, which is a size from there on.
    static SOLVED_FOR: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}
/// A line is only called wrong when it is wrong in every way that somebody could mean it.
#[derive(Clone, Copy, PartialEq)]
struct Reading {
    /// The d/dx of d/dx (x^2) sin x takes only the first brackets, not all that follows.
    first_alone: bool,
    /// The radius in r = sqrt(A/pi) is positive, as all sizes are.
    positive: bool,
    /// An angle is what arcsin or arctan gives: sqrt(9 - 9 sin^2 theta) is 3 cos theta only where
    /// the cosine is not negative.
    small: bool,
}
const AS_WRITTEN: Reading = Reading { first_alone: false, positive: false, small: false };

/// Lengths, areas, masses and prices are sizes. x, y, t, angles and a change such as Delta x may
/// well be negative.
fn is_a_size(letter: &str) -> bool {
    let may_be_negative = letter.starts_with("Delta ") || ["f", "x", "y", "z", "t", "u", "theta", "phi", "alpha", "beta"].contains(&letter.split('_').next().unwrap());
    !may_be_negative || SOLVED_FOR.with_borrow(|s| s.contains(letter))
}
/// The letters that this line shows to be sizes, because a size is given by them further up: the t of
/// t = sqrt(2h/g) after h = 1/2 g t^2, the side x that 4 sqrt(A) or A = 36 has no more after
/// A = x^2, and the x of dS/dx = 0 or of an equation in x alone that comes after dS/dx. `at`: the
/// number of this line.
fn solved_for(line: &Line, at: usize, defs: &Defs) -> Vec<String> {
    let bare = Defs::new();
    let of_a_slope = line.derivative.as_ref().or(line.name.as_ref()).filter(|n| n.order > 0);
    let its_letters = if line.is_an_equation() { line_letters(line, defs) } else { BTreeSet::new() };
    let of_a_function = |h: &str, d: &Def| d.param.is_some() && ["g", "h", "F", "G", "H"].contains(&h);
    let mut out = Vec::new();
    for (h, d) in defs.iter().filter(|(h, d)| is_a_size(h) && !d.itself) {
        if of_a_slope.is_some_and(|n| n.letter == *h) && !of_a_function(h, d) {
            out.extend(d.param.clone().or_else(|| of_a_slope?.variable.clone()));
        }
        if let Some(of) = h.strip_suffix('\'').filter(|of| !of.ends_with('\''))
            && is_a_size(of)
            && !of_a_function(of, d)
            && its_letters.len() == 1
            && d.at < at
            && letters_of([&d.body], defs) == its_letters
        {
            out.extend(its_letters.iter().cloned());
        }
        if d.param.is_some() || !line.values.iter().any(|n| uses(n, h, &bare)) {
            continue;
        }
        let its = letters_of([&d.body], defs);
        let on_its_own = |t: &String| matches!(&line.values[..], [left, right] if letter_name(left).as_ref() == Some(t) && !uses(right, t, &bare));
        out.extend(its.into_iter().filter(|t| on_its_own(t) || !line.values.iter().any(|n| uses(n, t, &bare))));
    }
    out
}
/// Is the work read with positive sizes only? If not, it could be.
fn only_positive() -> bool {
    COULD_BE.set(Reading { positive: true, ..COULD_BE.get() });
    READING.get().positive
}
/// The number v for this letter to be tried with, or -v.
fn picked(letter: &str, v: f64) -> f64 {
    if v < 0.0 && is_a_size(letter) && only_positive() { -v } else { v }
}
/// Where the solutions for this letter are searched when it is a size.
fn positive_ones(letter: &str) -> Option<Range> {
    (is_a_size(letter) && !is_asked_for(letter) && only_positive()).then(|| Range { lo: 0.0, ..every_x() })
}
/// k^2 = 9 has two solutions: alone, these letters are no sizes. (The a of sqrt(a^2 - x^2) is one.)
fn is_asked_for(letter: &str) -> bool {
    ["a", "b", "c", "k", "m", "n", "p", "q"].contains(&letter)
}
/// Takes n values from what the check may still work out. False, and given up, when they are
/// more than that.
fn spend(n: u32) -> bool {
    let left = LEFT.get();
    LEFT.set(left.saturating_sub(n));
    if n > left {
        GAVE_UP.set(true);
    }
    n <= left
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
        Node::Sub { base, sub } => Some(format!("{}_{}", letter_name(base)?, subscript(sub)?)),
        _ => None,
    }
}
/// x_1, x_i, a_(12) and v_(avg) are names. a_(n - 1) is not: which one it is depends on n.
fn subscript(n: &Node) -> Option<String> {
    match unwrap(n) {
        Node::Num(v) => Some(v.clone()),
        Node::Mul { left, right, explicit: false } => Some(subscript(left)? + &subscript(right)?),
        Node::Paren { inner, .. } => subscript(inner),
        Node::List(v) => Some(v.iter().map(subscript).collect::<Option<Vec<_>>>()?.join(",")),
        other => letter_name(other),
    }
}
fn inside_of(n: &Node) -> &Node {
    unwrap(n)
}
/// [F]_a^b, which is F at b minus F at a.
struct Between<'a> {
    inner: &'a Node,
    from: &'a Node,
    to: &'a Node,
}
fn between(n: &Node) -> Option<Between<'_>> {
    let (base, from, to) = match n {
        Node::Pow { base, exp } => match &**base {
            Node::Sub { base, sub } => (base, sub, exp),
            _ => return None,
        },
        Node::Sub { base, sub } => match &**base {
            Node::Pow { base, exp } => (base, sub, exp),
            _ => return None,
        },
        _ => return None,
    };
    let Node::Paren { open: '[', inner, .. } = &**base else { return None };
    Some(Between { inner, from, to })
}
impl Between<'_> {
    /// The letter the two numbers are put in for: the only one, or else x or t.
    fn letter(&self) -> Option<String> {
        let all = letters_of([self.inner], &Defs::new());
        if all.len() == 1 {
            return all.into_iter().next();
        }
        ["x", "t"].iter().find(|l| all.contains(**l)).map(|l| l.to_string())
    }
}
fn a_term(n: &Node) -> String {
    format!("{} is a term of a sequence, which the check cannot work out.", crate::equation::latex_to_plain(&crate::equation::to_latex(n)))
}
/// A letter whose subscript has this one in it: a_k, when k is counted.
fn numbered_by<'a>(n: &'a Node, counter: &str) -> Option<&'a Node> {
    let here = matches!(n, Node::Sub { sub, .. } if uses(sub, counter, &Defs::new()));
    if here { Some(n) } else { n.parts().into_iter().find_map(|p| numbered_by(p, counter)) }
}

/// Is this letter (or f') in here, or in what the letters in here stand for? (dy/dx has y in it.)
fn uses(n: &Node, letter: &str, defs: &Defs) -> bool {
    let through = |name: &str| name == letter || defs.get(name).is_some_and(|d| !d.itself && uses(&d.body, letter, defs));
    if let Some((order, name)) = primed(n).and_then(|(k, of)| Some((k, letter_name(of)?))) {
        return (0..=order).any(|k| through(&with_primes(&name, k)));
    }
    if let Some(Slope { of: Some(of), var, order }) = slope(n) {
        return through(&var) || (0..=order).any(|k| through(&with_primes(&of, k)));
    }
    match is_dsym(n).or_else(|| letter_name(n)) {
        Some(name) => through(&name),
        None => n.parts().into_iter().any(|p| uses(p, letter, defs)),
    }
}

/// The places where brackets stand right after this letter: f(2) and f'(x) for f in 3f(2) + f'(x).
fn calls<'a>(n: &'a Node, letter: &str, out: &mut Vec<Call<'a>>) {
    out.extend(call(n).filter(|c| c.letter == letter));
    n.parts().into_iter().for_each(|p| calls(p, letter, out));
}
/// A letter with brackets after it: f(x), f'(x) or f(x)^2, and what a product has before it, as in
/// 2f(x) and -f(x). The lines above say whether the letter is a function.
struct Call<'a> {
    before: Option<&'a Node>,
    minus: bool,
    letter: String,
    primes: u8,
    inside: &'a Node,
    power: Option<&'a Node>,
}
fn call(n: &Node) -> Option<Call<'_>> {
    let Node::Mul { left, right, explicit: false } = n else { return None };
    let (brackets, power) = if let Node::Pow { base, exp } = &**right { (base, Some(&**exp)) } else { (right, None) };
    let Node::Paren { inner, .. } = &**brackets else { return None };
    // 2f(x) is read from the left: 2 times f, times x
    let (before, head) = if let Node::Mul { left, right, .. } = &**left { (Some(&**left), &**right) } else { (None, &**left) };
    let (minus, head) = if let Node::Neg(a) = head { (true, &**a) } else { (false, head) };
    let (primes, head) = primed(head).unwrap_or((0, head));
    // y'(3y^2 - 6x) is a product: the y' taken out. (y'(x) and y'(2) are y' at a place.)
    if primes > 0 && matches!(head, Node::Var(y) if y == "y") && letter_name(inside_of(inner)).is_none() && number(inner).is_none() && !matches!(**inner, Node::List(_)) {
        return None;
    }
    Some(Call { before, minus, letter: letter_name(head)?, primes, inside: inner, power })
}

/// The letter after the d of dx, dh or dtheta.
fn is_dsym(n: &Node) -> Option<String> {
    crate::equation::changes_with(n).map(|letter| letter.trim_start_matches('\\').to_string())
}
/// dy/dx or d^2y/dx^2: the function (d/dx has none), the letter it changes with and how many times.
struct Slope {
    of: Option<String>,
    var: String,
    order: u8,
}
fn slope(n: &Node) -> Option<Slope> {
    // d is 1 and d^2 is 2; dx is 1 and dx^2 is 2
    fn times(n: &Node) -> Option<(&Node, u8)> {
        let Node::Pow { base, exp } = n else { return Some((n, 1)) };
        let Node::Num(k) = &**exp else { return None };
        Some((base, k.parse().ok().filter(|k| *k > 0)?))
    }
    let d = |n: &Node| times(n).filter(|(d, _)| matches!(d, Node::Var(v) if v == "d")).map(|(_, k)| k);
    let Node::Frac { num, den } = n else { return None };
    let (dx, below) = times(den)?;
    let var = is_dsym(dx)?;
    let (of, order) = match &**num {
        Node::Mul { left, right, .. } => (Some(letter_name(right)?), d(left)?),
        num if is_dsym(num).is_some() => (is_dsym(num), 1),
        num => (None, d(num)?),
    };
    (order == below).then_some(Slope { of, var, order })
}
/// dy/dx^2 and d^2y/dx, where one of the two powers is missing.
fn half_a_second_slope(num: &Node, den: &Node) -> Option<String> {
    let square = |n: &Node| matches!(n, Node::Num(v) if v == "2");
    let second = |of: &str, var: &str| format!("Write d^2{of}/d{var}^2 for the second derivative.");
    match (num, den) {
        (_, Node::Pow { base, exp }) if square(exp) => {
            let (of, var) = (is_dsym(num)?, is_dsym(base)?);
            let rate = format!("d{of}/d{var}");
            Some(format!("{rate}^2 can be read in two ways. {}", second(&of, &var).replace("Write ", &format!("Write ({rate})^2 for the square of {rate}, or "))))
        }
        (Node::Mul { left, right, .. }, _) => {
            let Node::Pow { base, exp } = &**left else { return None };
            (matches!(&**base, Node::Var(d) if d == "d") && square(exp)).then(|| Some(second(&letter_name(right)?, &is_dsym(den)?)))?
        }
        _ => None,
    }
}
/// d/dx or d^2/dx^2, which waits for what comes after it.
fn slope_sign(n: &Node) -> Option<Slope> {
    slope(n).filter(|s| s.of.is_none())
}
/// The pieces of a product from left to right, each with whether a * stands before it.
fn pieces(mut n: &Node) -> Vec<(&Node, bool)> {
    let mut out = Vec::new();
    while let Node::Mul { left, right, explicit } = n {
        out.push((&**right, *explicit));
        n = left;
    }
    out.push((n, false));
    out.reverse();
    out
}
fn product(pieces: &[(&Node, bool)]) -> Node {
    let first = pieces[0].0.clone();
    pieces[1..].iter().fold(first, |left, &(right, explicit)| Node::Mul { left: Box::new(left), right: Box::new(right.clone()), explicit })
}
/// Is d/dx one of the pieces of this product?
fn has_slope_sign(mut n: &Node) -> bool {
    while let Node::Mul { left, right, .. } = n {
        if slope_sign(right).is_some() {
            return true;
        }
        n = left;
    }
    slope_sign(n).is_some() || minus_slope_sign(n).is_some()
}
/// x d/dx [x^2]: nothing that comes after it can belong to its d/dx.
fn ends_in_square_brackets(n: &Node) -> bool {
    matches!(n, Node::Mul { left, right, .. } if matches!(&**right, Node::Paren { open: '[', .. }) && slope_sign(pieces(left).last().unwrap().0).is_some())
}
/// The d/dx of -d/dx (x^2), where the minus belongs to the first piece of the product.
fn minus_slope_sign(n: &Node) -> Option<&Node> {
    if let Node::Neg(a) = n { Some(&**a).filter(|a| slope_sign(a).is_some()) } else { None }
}
/// A product with d/dx in it: x^2 d/dx [sin x] cos x. What stands before d/dx is multiplied by the
/// slope. d/dx takes what follows, up to the next d/dx; in square brackets it takes only those.
fn with_slopes(all: &[(&Node, bool)], s: &Scope, f: &mut Flags) -> R<f64> {
    if let Some(d) = minus_slope_sign(all[0].0) {
        let without = [&[(d, false)], &all[1..]].concat();
        return Ok(-with_slopes(&without, s, f)?);
    }
    let Some(at) = all.iter().position(|p| slope_sign(p.0).is_some()) else { return value(&product(all), s, f) };
    let Slope { var, order, .. } = slope_sign(all[at].0).unwrap();
    let after = &all[at + 1..];
    if after.is_empty() {
        return no("Write what d/dx applies to after it, in brackets.");
    }
    // (d/dx d/dx x^2 is the slope of a slope)
    let mut end = after.iter().position(|p| slope_sign(p.0).is_some()).filter(|k| *k > 0).unwrap_or(after.len());
    if let Node::Paren { open, .. } = after[0].0
        && after[1..end].iter().any(|p| uses(p.0, &var, s.defs))
    {
        // d/dx (x^2) sin x: of x^2 alone, or of all of it?
        if *open != '[' {
            COULD_BE.set(Reading { first_alone: true, ..COULD_BE.get() });
        }
        if *open == '[' || READING.get().first_alone {
            end = 1;
        }
    }
    let mut out = slope_at(&product(&after[..end]), &var, s, order, f)?;
    if at > 0 {
        out *= value(&product(&all[..at]), s, f)?;
    }
    if end < after.len() {
        out *= with_slopes(&after[end..], s, f)?;
    }
    Ok(out)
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

/// The value of 2f(3)^2, for a function d of the letter p, of which so many slopes are to be taken.
fn called(c: &Call, d: &Def, slopes: u8, p: &str, s: &Scope, f: &mut Flags) -> R<f64> {
    let there = s.with(p, value(c.inside, s, f)?);
    let mut out = if slopes > 0 { slope_of(&d.body, p, &there, slopes, f)? } else { value(&d.body, &there, f)? };
    if let Some(e) = c.power {
        out = power(out, value(e, s, f)?);
    }
    if c.minus {
        out = -out;
    }
    Ok(if let Some(b) = c.before { value(b, s, f)? * out } else { out })
}

fn value(n: &Node, s: &Scope, f: &mut Flags) -> R<f64> {
    if let Some(b) = between(n) {
        let (from, to) = (value(b.from, s, f)?, value(b.to, s, f)?);
        if !from.is_finite() || !to.is_finite() {
            return no("Brackets with a limit at infinity are not checked.");
        }
        let Some(letter) = b.letter() else {
            // (a number in the brackets is the same at both ends)
            return if letters_of([b.inner], &Defs::new()).is_empty() { Ok(0.0) } else { no("It is not clear which letter the limits after the brackets are for.") };
        };
        return Ok(value(b.inner, &s.with(&letter, to), f)? - value(b.inner, &s.with(&letter, from), f)?);
    }
    Ok(match n {
        Node::Num(v) => v.parse().unwrap_or(f64::NAN),
        Node::Var(v) if s.vars.contains_key(v) => s.vars[v],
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
                if let Node::Sub { .. } = n {
                    return no(a_term(n));
                }
                let what = if let Node::Sym(l) = n { l.clone() } else { "This".into() };
                return no(format!("{what} has no value here."));
            };
            if let Some(v) = s.vars.get(&name) {
                return Ok(*v);
            }
            if name == "e" {
                return Ok(std::f64::consts::E);
            }
            match given(s.defs, &name)? {
                Some(d) if d.param.is_none() || d.bare => value(&d.body, s, f)?,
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
        Node::Mul { left, right, .. } => {
            if matches!(&**left, Node::Sym(x) if x == "\\pm") {
                f.used_pm = true;
                return Ok(s.pm * value(right, s, f)?);
            }
            if has_slope_sign(n) {
                return with_slopes(&pieces(n), s, f);
            }
            if let Some(c) = call(n)
                && !matches!(c.inside, Node::List(_))
                && let Some((d, slopes)) = written(s.defs, &c.letter, c.primes, None)?
                && let Some(p) = &d.param
            {
                return called(&c, d, slopes, p, s, f);
            }
            value(left, s, f)? * value(right, s, f)?
        }
        Node::Frac { num, den } => {
            if slope_sign(n).is_some() {
                return no("Write what d/dx applies to after it, in brackets.");
            }
            if has_slope_sign(num) && !ends_in_square_brackets(num) {
                return no("Put brackets around what d/dx applies to, as in d/dx (1/x).");
            }
            if let Some(Slope { of: Some(of), var, order }) = slope(n) {
                return match written(s.defs, &of, order, Some(&var))? {
                    Some((d, 0)) => value(&d.body, s, f),
                    Some((d, slopes)) => slope_at(&d.body, &var, s, slopes, f),
                    None if gives_back(s.defs, &var, &of) => slope_at(&Node::Var(of), &var, s, order, f),
                    None if order == 1 => no(format!("No line above says what d{of}/d{var} is.")),
                    None => no(format!("No line above says what the {} of {of} is.", nth_derivative(order))),
                };
            }
            if let Some(problem) = half_a_second_slope(num, den) {
                return no(problem);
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
        Node::Join { sign, left, right } if sign == "\\times" => value(left, s, f)? * value(right, s, f)?,
        Node::Join { .. } | Node::Before { .. } => return no(has_sign(n)),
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
                && let Some((d, slopes)) = written(s.defs, l, order, None)?
            {
                if d.param.is_none() || d.bare {
                    return if slopes == 0 { value(&d.body, s, f) } else { slope_over(&d.body, l, s, slopes, f) };
                }
                return no(format!("Write {l}'({}) with its brackets.", d.param.clone().unwrap()));
            }
            if let Node::Paren { .. } = of {
                return slope_over(of, "y", s, order, f);
            }
            if let Some(l) = &letter
                && gives_back(s.defs, "x", l)
            {
                return slope_at(of, "x", s, order, f);
            }
            return no(format!("No line above says what {} is.", letter.map_or("this".into(), |l| l + &" prime".repeat(order as usize))));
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
                match value(arg, &s.with(&var, v), &mut Flags::default()) {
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
            match out {
                Ok(v) => v,
                Err(two_ways) => {
                    f.two_ways = Some(two_ways);
                    f64::NAN
                }
            }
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
                if let Some(term) = numbered_by(body, &counter) {
                    return no(a_term(term));
                }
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
                    if !spend(1) {
                        return Ok(f64::NAN);
                    }
                    let t = value(body, &s.with(&counter, k), f)?;
                    out = if word == "sum" { out + t } else { out * t };
                    k += 1.0;
                }
                return Ok(out);
            }
            if latex != "\\int" {
                return no("Only single integrals are checked.");
            }
            let (inner, var) = integrand(n)?;
            let (a, b) = match (sub, sup, &s.middle) {
                (Some(a), Some(b), _) => (value(a, s, f)?, value(b, s, f)?),
                // what an integral with no limits gains over a small step
                (None, None, Some(middle)) => {
                    let letter = Node::Var(var.clone());
                    let before = Scope { vars: (**middle).clone(), middle: None, ..s.clone() };
                    (value(&letter, &before, f)?, value(&letter, s, f)?)
                }
                _ => return no("An integral with no limits is compared by its slope; write it alone on one side of the = sign."),
            };
            f.measured = true;
            let there = s.with(&var, a);
            let g = |v: f64| {
                let mut there = there.clone();
                there.vars.insert(var.clone(), v);
                value(&inner, &there, &mut Flags::default()).unwrap_or(f64::NAN)
            };
            area(g, a, b)
        }
        Node::Rel { .. } => return no("Only one comparison at a time can be checked here."),
        Node::List(_) => return no("A list of things is not a number."),
    })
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

/// Where g is heading at a (side -1 left, 1 right, 0 both). An error when the two sides head for
/// different places.
fn limit(g: impl Fn(f64) -> f64, a: f64, side: i8) -> Result<f64, (f64, f64)> {
    if a.is_infinite() {
        let dir = a.signum();
        let ys: Vec<f64> = [1e2, 1e3, 1e4, 1e6, 1e8].iter().map(|v| g(dir * v)).collect();
        let last = *ys.last().unwrap();
        if !last.is_finite() {
            return Ok(f64::NAN);
        }
        if (ys[4] - ys[3]).abs() < 1e-6 * (1.0 + last.abs()) {
            return Ok(tidy(last));
        }
        if ys.windows(2).all(|w| w[1].abs() > w[0].abs() * 5.0) {
            return Ok(last.signum() * f64::INFINITY);
        }
        return Ok(f64::NAN);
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
        1 => Ok(one(1.0)),
        -1 => Ok(one(-1.0)),
        _ => {
            let (l, r) = (one(-1.0), one(1.0));
            if l == r || l.is_nan() || r.is_nan() {
                Ok(if l == r { l } else { f64::NAN })
            } else if l.is_finite() && r.is_finite() && (l - r).abs() <= 1e-3 * (1.0 + l.abs()) {
                Ok(if (l - r).abs() <= 1e-5 * (1.0 + l.abs()) { l } else { f64::NAN })
            } else {
                Err((l, r))
            }
        }
    }
}

/// The area under g from a to b (adaptive Simpson: each piece is halved until halving it changes
/// nothing). It gives up where g grows without end, as at pi/2 under tan x: numbers alone cannot
/// tell whether there is an area.
fn area(g: impl Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    if !a.is_finite() || !b.is_finite() {
        return f64::NAN;
    }
    struct Pieces<'a> {
        g: &'a dyn Fn(f64) -> f64,
        /// how many more values may be worked out
        left: u32,
        /// by how much the smallest pieces were still changing
        unsettled: f64,
    }
    impl Pieces<'_> {
        /// None: g has no value here, or there are too many pieces.
        fn value(&mut self, x: f64) -> Option<f64> {
            let y = (self.g)(x);
            if self.left == 0 || y.is_infinite() {
                GAVE_UP.set(true);
                return None;
            }
            self.left -= 1;
            (!y.is_nan()).then_some(y)
        }
        fn simpson(&mut self, a: f64, b: f64, fa: f64, fm: f64, fb: f64, whole: f64, depth: u32) -> Option<f64> {
            let m = (a + b) / 2.0;
            let flm = self.value((a + m) / 2.0)?;
            let frm = self.value((m + b) / 2.0)?;
            let left = (m - a) / 6.0 * (fa + 4.0 * flm + fm);
            let right = (b - m) / 6.0 * (fm + 4.0 * frm + fb);
            let change = left + right - whole;
            if depth == 0 || change.abs() < 1e-11 * (1.0 + whole.abs()) {
                self.unsettled += if depth == 0 { change.abs() } else { 0.0 };
                return Some(left + right + change / 15.0);
            }
            Some(self.simpson(a, m, fa, flm, fm, left, depth - 1)? + self.simpson(m, b, fm, frm, fb, right, depth - 1)?)
        }
        fn all(&mut self, a: f64, b: f64) -> Option<f64> {
            let (fa, fb, fm) = (self.value(a)?, self.value(b)?, self.value((a + b) / 2.0)?);
            self.simpson(a, b, fa, fm, fb, (b - a) / 6.0 * (fa + 4.0 * fm + fb), 18)
        }
    }
    let most = LEFT.get().min(MOST_VALUES_OF_AN_AREA);
    let mut pieces = Pieces { g: &g, left: most, unsettled: 0.0 };
    let total = pieces.all(a, b);
    spend(most - pieces.left);
    let Some(total) = total else { return f64::NAN };
    if pieces.unsettled > 1e-4 * (1.0 + total.abs()) {
        GAVE_UP.set(true);
        return f64::NAN;
    }
    tidy(total)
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
    let mut there = s.with(var, x);
    if has_antiderivative(body) {
        there.middle = Some(Box::new(there.vars.clone()));
    }
    let mut g = |v: f64| {
        *there.vars.get_mut(var).unwrap() = v;
        match value(body, &there, &mut Flags::default()) {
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
    // Four values around x give the slope for one step size h; it is right when a smaller step
    // gives the same. (A long step is wrong where the curve bends, a tiny one drowns in rounding.)
    let h = 1e-3 * (1.0 + x.abs());
    let mut settled = |d: &dyn Fn(f64, &mut dyn FnMut(f64) -> f64) -> f64, smaller: f64, close: f64| {
        let (mut h, mut before) = (h, d(h, &mut g));
        for _ in 0..8 {
            h /= smaller;
            let now = d(h, &mut g);
            if (before - now).abs() <= close * (1.0 + now.abs()) {
                return now;
            }
            before = now;
        }
        f64::NAN
    };
    let out = if order == 1 {
        let slope = settled(&|h, g| (-g(x + 2.0 * h) + 8.0 * g(x + h) - 8.0 * g(x - h) + g(x - 2.0 * h)) / (12.0 * h), 4.0, 1e-6);
        // By how much do the slopes just left and just right of x differ? In a bend less and less
        // the closer they are to x, at a corner always by the same: there is no slope there.
        let mut apart = |d: f64| ((g(x + d) - y) / d - (y - g(x - d)) / d).abs();
        let (wide, narrow) = (apart(h / 10.0), apart(h / 160.0));
        let rounding = 1e-12 * y.abs() / h;
        if narrow > 0.3 * wide && narrow > 1e-5 * (1.0 + slope.abs()) + rounding {
            f64::NAN
        } else if slope.abs() <= rounding {
            0.0
        } else {
            slope
        }
    } else {
        settled(&|h, g| (-g(x + 2.0 * h) + 16.0 * g(x + h) - 30.0 * y + 16.0 * g(x - h) - g(x - 2.0 * h)) / (12.0 * h * h), 2.0, 1e-4)
    };
    if let Some(e) = err {
        return Err(e);
    }
    Ok(out)
}

/// The letter that y' is over when nothing says which: x, else t, else the only one that is not a
/// usual name of a constant. None when more than one could be it.
fn changing(letters: &BTreeSet<String>) -> Option<&String> {
    let known = ["x", "t"].into_iter().find_map(|l| letters.get(l));
    known.or(only(letters.iter())).or(only(letters.iter().filter(|l| may_change(l))))
}
fn only<'a>(mut some: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    some.next().filter(|_| some.next().is_none())
}
fn may_change(letter: &str) -> bool {
    if letter.len() > 1 { ["theta", "phi"].contains(&letter) } else { !"abcdkmnpqABCDKMN".contains(letter) }
}
fn which_letter_changes(function: &str, letters: &BTreeSet<String>) -> String {
    let mut could: Vec<&String> = letters.iter().filter(|l| may_change(l)).collect();
    if could.is_empty() {
        could = letters.iter().collect();
    }
    let could: Vec<String> = could.iter().take(3).map(|l| format!("d{function}/d{l}")).collect();
    format!("{function}' does not say which letter changes. Write {} instead.", could.join(" or "))
}
/// The slope of y written y', which does not name the letter it is over.
fn slope_over(body: &Node, function: &str, s: &Scope, order: u8, f: &mut Flags) -> R<f64> {
    let mut inside = BTreeSet::new();
    letters(body, s.defs, &mut inside);
    match changing(&inside) {
        Some(letter) => slope_at(body, letter, s, order, f),
        None if inside.is_empty() => Ok(0.0),
        None => no(which_letter_changes(function, &inside)),
    }
}
/// Does a line above say x = sin y, so that dy/dx is 1/(dx/dy)?
fn gives_back(defs: &Defs, x: &str, y: &str) -> bool {
    x != y && !defs.contains_key(y) && named(defs, x).is_some_and(|d| d.at < usize::MAX && uses(&d.body, y, defs))
}
/// After x = cos t and y = sin t: the t that both change with. And y itself after x = sin y.
fn both_change_with(body: &Node, x: &str, defs: &Defs) -> R<Option<String>> {
    let Some(d) = named(defs, x).filter(|d| d.at < usize::MAX) else { return Ok(None) };
    // (y = u^3 after u = 2x + 1 is over u alone, and E = p^2/(2m) after p = m v is over p)
    let mut without = defs.clone();
    without.remove(x);
    let (its, others) = (letters_of([&d.body], defs), letters_of([body], &without));
    let t = its.get("theta").filter(|_| !its.contains("t")).or(changing(&its));
    if t.is_none() && !its.is_disjoint(&others) {
        return no(format!("{x} changes with {}, and no line says which of them stays as it is.", and(&its.iter().cloned().collect::<Vec<_>>())));
    }
    Ok(t.filter(|t| others.contains(*t)).cloned())
}
fn slope_at(body: &Node, var: &str, s: &Scope, order: u8, f: &mut Flags) -> R<f64> {
    if let Some(t) = both_change_with(body, var, s.defs)? {
        ANGLE.replace(Some(t.clone()));
        let x = Node::Var(var.to_string());
        let mut over_t = |n: &Node, order: u8| slope_of(n, &t, s, order, f);
        let (y1, x1) = (over_t(body, 1)?, over_t(&x, 1)?);
        if x1 == 0.0 {
            return Ok(f64::NAN);
        }
        return match order {
            1 => Ok(y1 / x1),
            2 => Ok((over_t(body, 2)? * x1 - y1 * over_t(&x, 2)?) / x1.powi(3)),
            _ => no("Third and higher derivatives are not checked."),
        };
    }
    if !s.vars.contains_key(var) {
        // (after x = 3: the slope there)
        let Some(d) = named(s.defs, var) else { return no(format!("The derivative is with respect to {var}, which is not in the line.")) };
        let there = s.with(var, value(&d.body, s, f)?);
        return slope_of(body, var, &there, order, f);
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
fn has_antiderivative(n: &Node) -> bool {
    is_antiderivative(n) || n.parts().into_iter().any(has_antiderivative)
}
/// The letters that the integrals with no limits in here are over: the u of 1/2 int e^u du.
fn antiderivative_letters(n: &Node, out: &mut BTreeSet<String>) -> R<()> {
    if is_antiderivative(n) {
        out.insert(integrand(unwrap(n))?.1);
        return Ok(());
    }
    n.parts().into_iter().try_for_each(|p| antiderivative_letters(p, out))
}

// ---------- letters ----------

fn letters(n: &Node, defs: &Defs, out: &mut BTreeSet<String>) {
    if let Some(slope) = slope(n) {
        // dy/dx has the letters of y in it too: the m of y = m x + b
        if let Some(Ok(Some((y, _)))) = slope.of.map(|y| written(defs, &y, slope.order, Some(&slope.var))) {
            letters(&y.body, defs, out);
        }
        // (and the t of x = cos t)
        if let Some(x) = named(defs, &slope.var) {
            letters(&x.body, defs, out);
        }
        out.insert(slope.var);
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
            let (order, of) = primed(n).unwrap();
            if let Some(l) = letter_name(of)
                && let Ok(Some((d, _))) = written(defs, &l, order, None)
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
                if (d.param.is_none() || d.bare) && !d.itself {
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
    if let Some(b) = between(n) {
        let mut inner = BTreeSet::new();
        letters(b.inner, defs, &mut inner);
        if let Some(l) = b.letter() {
            inner.remove(&l);
        }
        out.extend(inner);
        letters(b.from, defs, out);
        letters(b.to, defs, out);
        return;
    }
    if let Some(c) = call(n)
        && let Ok(Some((d, _))) = written(defs, &c.letter, c.primes, None)
        && let Some(p) = &d.param
    {
        let mut inner = BTreeSet::new();
        letters(&d.body, defs, &mut inner);
        inner.remove(p);
        out.extend(inner);
        [Some(c.inside), c.before, c.power].into_iter().flatten().for_each(|part| letters(part, defs, out));
        return;
    }
    match n {
        Node::Num(_) | Node::Var(_) | Node::Sym(_) => {}
        Node::List(v) => v.iter().for_each(|m| letters(m, defs, out)),
        Node::Rel { left, right, .. } | Node::Bin { left, right, .. } | Node::Mul { left, right, .. } | Node::Join { left, right, .. } => {
            letters(left, defs, out);
            letters(right, defs, out);
        }
        Node::Before { arg, .. } => letters(arg, defs, out),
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

fn letters_of<'a>(nodes: impl IntoIterator<Item = &'a Node>, defs: &Defs) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    nodes.into_iter().for_each(|n| letters(n, defs, &mut out));
    out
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

/// The value of something with no letters in it.
fn number(n: &Node) -> Option<f64> {
    value(n, &Scope::new(HashMap::new(), &Defs::new(), "x"), &mut Flags::default()).ok()
}

/// What 0 <= x <= 2 or "t > 0 and t < 3" says: the letter, and from where to where it goes.
fn interval_of(condition: &str) -> Option<Interval> {
    let mut found = (String::new(), every_x());
    let re = crate::re(r"(?i)\band\b|[,;]");
    for piece in re.split(condition).map(str::trim).filter(|p| !p.is_empty()) {
        let tree = parse_plain(piece).ok()?;
        if crate::equation::first_sign(&tree).is_some() {
            return None; // x < 0 or x > 2 is not one range
        }
        let (parts, ops) = chain(&tree);
        narrow(&mut found, &parts, &ops)?;
    }
    Some(found)
}
/// Keeps of the interval what 0 <= x <= 2 leaves of it. None when that is not one letter with
/// numbers beside it.
fn narrow((letter, range): &mut Interval, parts: &[Node], ops: &[String]) -> Option<()> {
    for (i, op) in ops.iter().enumerate() {
        let its = |n: &Node| letter_name(n).filter(|l| l != "e" && (letter.is_empty() || l == letter));
        let (its_letter, op, other) = if let Some(l) = its(&parts[i]) {
            (l, op.as_str(), &parts[i + 1])
        } else {
            let turned = match op.as_str() {
                "<" => ">",
                ">" => "<",
                "<=" => ">=",
                ">=" => "<=",
                o => o,
            };
            (its(&parts[i + 1])?, turned, &parts[i])
        };
        *letter = its_letter;
        let v = number(other).filter(|v| !v.is_nan())?;
        match op {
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
            "=" => *range = Range { lo: v, hi: v, lo_closed: true, hi_closed: true, not: vec![] },
            "!=" => range.not.push(v),
            _ => return None,
        }
    }
    (range.lo <= range.hi).then_some(())
}

#[derive(Clone, Debug)]
struct Name {
    letter: String,
    param: Option<String>,
    order: u8,
    variable: Option<String>,
}

fn name_of(part: &Node) -> Option<Name> {
    let n = unwrap(part);
    let make = |letter: String, param: Option<String>, order: u8, variable: Option<String>| Some(Name { letter, param, order, variable });
    match n {
        Node::Var(v) if v == "y" => return make("y".into(), None, 0, None),
        Node::Prime(_) => {
            let (order, of) = primed(n).unwrap();
            if let Node::Var(v) = of {
                return make(v.clone(), None, order, None);
            }
        }
        Node::Frac { .. } => {
            if let Some(Slope { of: Some(of), var, order }) = slope(n) {
                return make(of, None, order, Some(var));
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

/// u = 2x + 1 and A = x y name the letter before the sign, as y = 2x + 1 does. x = 3 does not: it is
/// an answer, or a number to put in, unless a line above says what x is. Nor does x = (y - 3)/2 after
/// y = 2x + 3, and a_n = 2n is a rule for many letters.
fn names_a_letter(parts: &[Node], defs: &Defs) -> Option<Name> {
    let letter = letter_name(&parts[0]).filter(|l| l != "e")?;
    let counted = matches!(&parts[0], Node::Sub { sub, .. } if letter_name(unwrap(sub)).is_some_and(|l| ["i", "j", "k", "m", "n"].contains(&l.as_str())));
    let known = named(defs, &letter).is_some_and(|d| d.at < usize::MAX);
    let names = !counted && (known || !letters_of(&parts[1..], &Defs::new()).is_empty()) && !parts[1..].iter().any(|p| uses(p, &letter, defs));
    names.then_some(Name { letter, param: None, order: 0, variable: None })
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
    /// Where it holds, when it says so: of x, and of any letter.
    range: Option<Range>,
    interval: Option<Interval>,
    name: Option<Name>,
    name_node: Option<Node>,
    /// The function this line names is written in terms of itself.
    itself: bool,
    derivative: Option<Name>,
    /// f(x) = 0, f'(x) = 6 or V = 8, after a line that gives f or V.
    sets: bool,
    /// It has a sign between two sides, so it says something by itself.
    whole: bool,
    kind: LineKind,
    values: Vec<Node>,
    equations: Vec<(Node, Node)>,
    claim: Option<Claim>,
}

impl Line {
    fn pieces(&self) -> Vec<&Node> {
        self.values.iter().chain(self.claim.iter().flat_map(Claim::parts)).chain(self.equations.iter().flat_map(|e| [&e.0, &e.1])).collect()
    }
    /// x^2 = 100, which names nothing.
    fn is_an_equation(&self) -> bool {
        self.kind == LineKind::Values && self.name.is_none() && self.derivative.is_none() && self.values.len() == 2
    }
    /// The two sides of its equation, or of each one in a list of answers.
    fn sides(&self) -> Vec<(&Node, &Node)> {
        match &self.values[..] {
            _ if self.kind == LineKind::Solutions => self.equations.iter().map(|(a, b)| (a, b)).collect(),
            [a, b, ..] => vec![(a, b)],
            _ => vec![],
        }
    }
    /// The condition that is written behind it: y = sin x, 0 <= x <= 2pi.
    fn with_condition(&mut self, condition: &str) {
        self.interval = interval_of(condition).filter(|(x, _)| !x.is_empty());
        self.range = self.interval.as_ref().filter(|(x, _)| x == "x").map(|(_, r)| r.clone());
    }
    /// What the thing this line names comes to: its last part, or the one before a number that it is
    /// set to, as in f'(x) = 2x - 4 = 0.
    fn body(&self) -> &Node {
        self.values.iter().rev().find(|n| !letters_of([*n], &Defs::new()).is_empty()).unwrap_or_else(|| self.values.last().unwrap())
    }
    /// Only its part number i and the next one, as an equation.
    fn equation(&self, i: usize) -> Line {
        Line { values: self.values[i..=i + 1].to_vec(), name: None, ..self.clone() }
    }
    /// The numbers that x = 3 or a = 0, b = 2 gives to letters. Empty for x = 2, x = -2.
    fn numbers(&self) -> Vec<(String, Node)> {
        let mut pairs: Vec<(&Node, &Node)> = self.equations.iter().map(|(a, b)| (a, b)).collect();
        match (&self.name, &self.values[..]) {
            (Some(n), [b]) if n.order == 0 && n.param.is_none() => pairs.push((self.name_node.as_ref().unwrap(), b)),
            (None, [a, b]) if !self.sets => pairs.push((a, b)),
            _ => {}
        }
        let mut out: Vec<(String, Node)> = Vec::new();
        for (a, b) in pairs {
            match letter_name(a).filter(|l| l != "e") {
                Some(l) if letters_of([b], &Defs::new()).is_empty() && !has_pm(b) && !out.iter().any(|(k, _)| *k == l) => out.push((l, b.clone())),
                _ => return vec![],
            }
        }
        out
    }
}

/// An equation of the document, as the check reads it.
pub struct Source {
    pub plain: String,
    pub latex: Option<String>,
}

/// Why a line with a sign of discrete maths in it is not checked.
fn has_sign(n: &Node) -> String {
    let word = crate::equation::first_sign(n).unwrap_or_default();
    format!("This line has \"{word}\" in it, which the check cannot work out.")
}

fn read_line(source: &Source, defs: &Defs) -> R<Line> {
    let mut text = source.plain.trim().to_string();
    let re = crate::re(r"\s*[.;]\s*$");
    text = re.replace(&text, "").to_string();
    let mut line = Line {
        continues: false,
        range: None,
        interval: None,
        name: None,
        name_node: None,
        itself: false,
        derivative: None,
        sets: false,
        whole: false,
        kind: LineKind::Values,
        values: vec![],
        equations: vec![],
        claim: None,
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
            line.with_condition(&d.condition);
            text = d.main;
        }
        _ => {
            if !text.contains('=')
                && let Ok(Some(d)) = crate::equation::split_domain(&format!("y = {text}"))
            {
                line.with_condition(&d.condition);
                text = d.main.trim_start_matches("y = ").to_string();
            }
        }
    }
    let mut ast = parse_plain(&text).map_err(|e| Unsupported(format!("The line could not be read as maths: {}", e.0)))?;
    if let Some(answers) = solving::as_a_list(&ast) {
        ast = Node::List(answers);
    } else if let Some(claim) = solving::joined_claims(&ast).filter(|c| c.parts().all(|p| crate::equation::first_sign(p).is_none())) {
        line.kind = LineKind::Inequality;
        line.claim = Some(claim);
        return Ok(line);
    }
    if crate::equation::first_sign(&ast).is_some() {
        return no(has_sign(&ast));
    }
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
            ops.iter().all(|o| INEQUALITIES.contains(&o.as_str())) && l.len() == 1
        };
        if !rest.is_empty() && rest.iter().all(is_ineq) && matches!(first, Node::Rel { .. }) && chain(&first).1.iter().all(|o| o == "=") {
            let cond: Vec<&str> = text.split(',').skip(1).collect();
            line.with_condition(&cond.join(" and "));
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
        line.claim = Some(Claim::Chain(parts, ops));
        return Ok(line);
    }
    line.values = parts.clone();
    line.whole = parts.len() >= 2;
    if !line.whole {
        return Ok(line);
    }
    let Some(n) = name_of(&parts[0]).or_else(|| names_a_letter(&parts, defs)) else { return Ok(line) };
    let rest = letters_of(&parts[1..], &Defs::new());
    let its_letter = |d: &Def| n.param.is_none() || d.param.is_some();
    if parts.len() == 2
        && rest.is_empty()
        && let Ok(Some((d, slopes))) = written(defs, &n.letter, n.order, n.variable.as_deref())
        && its_letter(d)
        && !letters_of([&d.body], &Defs::new()).is_empty()
        && (slopes == 0 || defs.contains_key(&with_primes(&n.letter, n.order)) || number(&parts[1]) == Some(0.0))
    {
        line.sets = true;
        line.derivative = Some(n).filter(|n| n.order > 0);
        return Ok(line);
    }
    let its_function = defs.get(&n.letter).filter(|d| its_letter(d) && d.at < usize::MAX);
    // f'(c) = (f(b) - f(a))/(b - a) asks for a c; f'(a) = 3a^2 says what f' is
    if its_function.is_some_and(|d| d.param != n.param) && n.param.as_ref().is_some_and(|p| !rest.contains(p)) {
        return Ok(line);
    }
    // (y' = 3x^2, when y came from an earlier y', is the next exercise)
    let known = its_function.is_some_and(|f| defs.get(&with_primes(&n.letter, n.order)).is_none_or(|d| d.at > f.at));
    if n.order > 0 && (known || gives_back(defs, n.variable.as_deref().unwrap_or("x"), &n.letter)) {
        line.derivative = Some(n);
        return Ok(line);
    }
    // f(x) = g(x), when both are known: where do they meet?
    if parts.len() == 2 && n.order == 0 && its_function.is_some_and(|d| !d.itself) && is_a_name(&parts[1], &n, defs) {
        return Ok(line);
    }
    let mut its_calls = Vec::new();
    parts[1..].iter().for_each(|p| calls(p, &n.letter, &mut its_calls));
    // f(n) = f(n - 1) + 2; but f(x) = f(-x) says something about an f that is known
    let given = defs.get(&n.letter).is_some_and(|d| !d.itself);
    let recurs = n.order == 0 && !given && n.param.as_ref().is_some_and(|x| its_calls.iter().any(|c| uses(c.inside, x, &Defs::new())));
    if !recurs && rest.contains(&n.letter) {
        return Ok(line);
    }
    let itself = |defs: &Defs| n.order == 0 && parts[1..].iter().any(|p| uses(p, &n.letter, defs));
    line.itself = itself(defs);
    if line.itself && n.param.is_none() && !itself(&Defs::new()) {
        // y = x - 3 after x = y + 3: the same line, written the other way round
        line.itself = false;
        return Ok(line);
    }
    line.name = Some(n);
    line.name_node = Some(parts[0].clone());
    line.values = parts[1..].to_vec();
    Ok(line)
}

/// Is this side g(x), or only a letter such as z, as a line above names it?
fn is_a_name(side: &Node, not: &Name, defs: &Defs) -> bool {
    let letter = call(side).filter(|c| c.before.is_none() && !c.minus && c.primes == 0 && c.power.is_none() && letter_name(c.inside) == not.param).map(|c| c.letter);
    letter.or_else(|| letter_name(side)).is_some_and(|l| l != not.letter && defs.get(&l).is_some_and(|d| !d.itself && d.at < usize::MAX))
}

/// Does this letter stand somewhere with no brackets after it, as in 3h, h^2, dh or h -> 0? Then it
/// is a number, and h(6) is 6h. (f' and df/dx have none either, but say that f is a function.)
fn stands_alone(n: &Node, letter: &str) -> bool {
    if let Some(c) = call(n).filter(|c| c.letter == letter) {
        return [c.before, Some(c.inside), c.power].into_iter().flatten().any(|p| stands_alone(p, letter));
    }
    if let Some(slope) = slope(n) {
        return slope.var == letter;
    }
    let is_it = |name: Option<String>| name.as_deref() == Some(letter);
    primed(n).is_none() && (is_it(letter_name(n)) || is_it(is_dsym(n)) || n.parts().into_iter().any(|p| stands_alone(p, letter)))
}

/// f, g and h are functions even when no line above says which. f(x) alone does no harm: it is one
/// unknown number, the same everywhere. But f(3) is not 3f, and f(a) and f(b) are not af and bf.
/// `working` is this line and the one above, where the letter may turn out to be a number.
fn unknown_function(pieces: &[&Node], working: &[&Node], defs: &Defs) -> Option<&'static str> {
    // (the f of f = 3x is only named there)
    let a_number = |f: &str| working.iter().any(|p| letter_name(p).as_deref() != Some(f) && stands_alone(p, f));
    // (f' alone may be given, and then f'(3) is known and f(3) is not)
    let known = |c: &Call| written(defs, &c.letter, c.primes, None).map_or(true, |d| d.is_some_and(|(d, _)| d.param.is_some()));
    let guessed = |f: &&str| {
        let mut its_calls = Vec::new();
        pieces.iter().for_each(|p| calls(p, f, &mut its_calls));
        its_calls.retain(|c| !known(c));
        its_calls.iter().any(|c| c.inside != its_calls[0].inside || letters_of([c.inside], &Defs::new()).is_empty() || defs.contains_key(&with_primes(&c.letter, 1)))
    };
    ["f", "g", "h", "F", "G", "H"].into_iter().find(|f| guessed(f) && !a_number(f))
}

/// The lines above as the check reads them, and what they give.
struct Working {
    lines: Vec<R<Line>>,
    defs: Defs,
    /// The same without the last line.
    before: Defs,
    /// Numbers were put in, as x = 3 gives them.
    has_numbers: bool,
    /// This letter is one number all through, and V = pi r^2 h an equation for r and h.
    constant: Option<String>,
}
fn working(above: &[&Source], numbers: &Defs, constant: Option<&str>) -> Working {
    let mut w = Working { lines: vec![], defs: numbers.clone(), before: numbers.clone(), has_numbers: !numbers.is_empty(), constant: constant.map(str::to_string) };
    for source in above {
        let mut line = read_line(source, &w.defs);
        if let Ok(line) = &mut line
            && line.name.as_ref().is_some_and(|n| n.order == 0 && n.param.is_none() && Some(n.letter.as_str()) == constant)
        {
            line.values.insert(0, line.name_node.take().unwrap());
            line.name = None;
        }
        if let (Ok(line), Some(Ok(last))) = (&mut line, w.lines.last())
            && let Some(n) = exchanged(last, line, &w.defs)
        {
            // from here on x = 2y + 1 holds, and y = 2x + 1 no longer
            w.defs.remove(&last.name.as_ref().unwrap().letter);
            line.name = Some(n);
            line.name_node = Some(line.values.remove(0));
        }
        w.before = w.defs.clone();
        if let Ok(line) = &line {
            remember(line, w.lines.len(), &mut w.defs);
        }
        w.lines.push(line);
    }
    w
}
fn remember(line: &Line, at: usize, defs: &mut Defs) {
    let Some(n) = line.name.as_ref().or(line.derivative.as_ref()).filter(|_| line.kind == LineKind::Values && !line.sets) else { return };
    let key = with_primes(&n.letter, n.order);
    // (dy/dx = dy/du * du/dx gives nothing that could be worked out)
    if n.order > 0 && uses(line.body(), &key, defs) {
        return;
    }
    if line.name.is_some() {
        // what f' was before does not belong to the new f; but r = 5 and dr/dt = 2 go together
        let is_old = |d: &Def| n.order == 0 || d.at < usize::MAX;
        (0..=2).map(|k| with_primes(&n.letter, k)).for_each(|key| {
            if defs.get(&key).is_some_and(is_old) {
                defs.remove(&key);
            }
        });
    }
    defs.insert(key, Def { param: n.param.clone(), body: line.body().clone(), itself: line.itself, over: n.variable.clone(), at, bare: false });
}

/// x = 2y + 1 after y = 2x + 1: the letters change places on the way to an inverse function. The
/// name that the line then gives, x.
fn exchanged(above: &Line, line: &Line, defs: &Defs) -> Option<Name> {
    let y = &above.name.as_ref().filter(|n| n.order == 0 && n.letter == "y")?.letter;
    let [left, right] = &line.values[..] else { return None };
    let x = letter_name(left).filter(|x| x == "x")?;
    let mut free = defs.clone();
    free.remove(y);
    let all = letters_of([above.body(), right], &free);
    if !letters_of([above.body()], &free).contains(&x) || !letters_of([right], &free).contains(y) || letters_of([right], &free).contains(&x) {
        return None;
    }
    let at = |n: &Node, t: f64| {
        let mut vars: HashMap<String, f64> = all.iter().enumerate().map(|(k, l)| (l.clone(), OTHER_VALUES[k % OTHER_VALUES.len()])).collect();
        vars.extend([(x.clone(), t), (y.clone(), t)]);
        value(n, &Scope::new(vars, &free, &x), &mut Flags::default()).unwrap_or(f64::NAN)
    };
    let both: Vec<(f64, f64)> = DEFAULT_POINTS.iter().map(|t| (at(above.body(), *t), at(right, *t))).filter(|(a, b)| a.is_finite() && b.is_finite()).collect();
    (both.len() >= 5 && both.iter().all(|(a, b)| same_side(*a, *b, false))).then(|| Name { letter: x, param: None, order: 0, variable: None })
}

// ---------- comparing ----------

fn scopes<'a>(variables: &BTreeSet<String>, range: Option<&Range>, defs: &'a Defs) -> Vec<Scope<'a>> {
    let names: Vec<String> = variables.iter().cloned().collect();
    // (after x = sin y the numbers are for y, and x is what y makes of it)
    let free: BTreeSet<String> = names.iter().filter(|n| named(defs, n).is_none()).cloned().collect();
    let main = changing(&free).or(free.first()).or(names.first()).cloned();
    let others: Vec<String> = names.iter().filter(|n| Some(*n) != main.as_ref()).cloned().collect();
    let every = every_x();
    let points = match &main {
        Some(_) if READING.get().small => vec![0.2, 0.3, 0.45, 0.6, 0.7, 0.9, 1.1, 1.2, 1.3, 1.4, 1.5],
        Some(m) => sample_points(if m == "x" { range.unwrap_or(&every) } else { &every }),
        None => vec![0.0],
    };
    // (sqrt(G) sqrt(M) sqrt(m) has few values unless some of the places have positive numbers only)
    let more = if others.len() > 1 { points.len().min(12) } else { 0 };
    let first = points.len();
    points
        .iter()
        .chain(&points[..more])
        .copied()
        .enumerate()
        .map(|(k, x)| {
            let mut vars = HashMap::new();
            if let Some(m) = &main {
                vars.insert(m.clone(), if others.is_empty() && is_asked_for(m) { x } else { picked(m, x) });
            }
            for (j, name) in others.iter().enumerate() {
                let its = if k < first { picked(name, OTHER_VALUES[(k * 5 + j * 7 + 3) % OTHER_VALUES.len()]) } else { OTHER_VALUES[(k * 7 + j * 5 + 1) % OTHER_VALUES.len()].abs() };
                vars.insert(name.clone(), its);
            }
            // y/sqrt(x y) is sqrt(y/x), but for x and y both negative, which nobody thinks of
            if vars.values().filter(|v| **v < 0.0).count() > 1 && only_positive() {
                vars.iter_mut().filter(|(name, _)| Some(*name) != main.as_ref()).for_each(|(_, v)| *v = v.abs());
            }
            // (dy/du has u in it: after u = 2x + 1 that is what x makes of it)
            vars.retain(|name, _| named(defs, name).is_none());
            let mut s = Scope::new(vars, defs, main.as_deref().unwrap_or("x"));
            for name in names.iter().filter(|n| named(defs, n).is_some()) {
                let v = value(&Node::Var(name.clone()), &s, &mut Flags::default()).unwrap_or(f64::NAN);
                s.vars.insert(name.clone(), v);
            }
            s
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

impl Compared {
    fn same() -> Self {
        Compared { result: "same", ..Default::default() }
    }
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
    /// Slopes, areas or limits in it had to be measured, with many values for each.
    measured: bool,
    variables: BTreeSet<String>,
    /// Two of its parts that make an equation to solve. The others are the same.
    equation: Option<Box<Compared>>,
    /// One of the two is a limit that does not exist.
    two_ways: Option<(f64, f64)>,
}

type Fx<'a> = Box<dyn Fn(&Scope, &mut Flags) -> R<f64> + 'a>;

fn compare(fa: &Fx, fb: &Fx, variables: &BTreeSet<String>, range: Option<&Range>, defs: &Defs) -> R<Compared> {
    let mut out = compare_at(fa, fb, &scopes(variables, range, defs), if variables.is_empty() { 1 } else { 5 })?;
    if out.result == "same" && variables.len() == 1 {
        let name = variables.iter().next().unwrap().clone();
        for k in -6..=6 {
            if out.only_a.is_some() && out.only_b.is_some() {
                break;
            }
            let k = k as f64;
            if name == "x"
                && let Some(r) = range
                && !inside(r, k)
            {
                continue;
            }
            let s = Scope::new(HashMap::from([(name.clone(), k)]), defs, &name);
            let mut f = Flags::default();
            GAVE_UP.set(false);
            let (Ok(a), Ok(b)) = (fa(&s, &mut f), fb(&s, &mut f)) else { continue };
            if GAVE_UP.get() {
                continue;
            }
            if has_value(a) && !has_value(b) {
                out.only_a.get_or_insert(vec![(name.clone(), k)]);
            }
            if has_value(b) && !has_value(a) {
                out.only_b.get_or_insert(vec![(name.clone(), k)]);
            }
        }
    }
    Ok(out)
}
/// Are the two equal at all of these places? `enough`: at how many of them both need a value.
fn compare_at(fa: &Fx, fb: &Fx, all: &[Scope], enough: usize) -> R<Compared> {
    let (mut both, mut close, mut only_a, mut only_b, mut loose) = (0, None, None, None, false);
    let mut unknown = false;
    // one of the two is a limit that heads for two places
    let mut no_limit = (0, None);
    for s in all {
        let mut f = Flags::default();
        GAVE_UP.set(false);
        let a = fa(s, &mut f)?;
        let b = fb(s, &mut f)?;
        if GAVE_UP.get() {
            unknown = true;
            continue;
        }
        loose = loose || f.measured;
        if f.used_pm {
            return no("A plus-or-minus sign gives two values; it is checked only in a list of solutions.");
        }
        if !has_value(a) && !has_value(b) {
            continue;
        }
        if has_value(a) != has_value(b) {
            if f.two_ways.is_some() {
                no_limit.0 += 1;
                no_limit.1.get_or_insert(Compared { result: "different", at: sorted_vars(s), a, b, two_ways: f.two_ways, ..Default::default() });
            }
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
            return Ok(Compared { result: "different", at: sorted_vars(s), a, b, measured: loose, ..Default::default() });
        }
        close.get_or_insert(sorted_vars(s));
    }
    if close.is_some() {
        return Ok(Compared { result: "unsure", why: "the two come out too close to tell apart".into(), ..Default::default() });
    }
    if both < enough.min(all.len()) {
        if both == 0
            && no_limit.0 >= enough
            && let Some(out) = no_limit.1
        {
            return Ok(out);
        }
        let why = if enough == 1 {
            "one side could not be worked out by numbers"
        } else if unknown {
            "an integral or a sum in it could not be worked out by numbers"
        } else if both > 0 {
            "there are too few numbers where both have a value"
        } else {
            "no number tried gives both of them a value"
        };
        return Ok(Compared { result: "unsure", why: why.into(), only_a, only_b, ..Default::default() });
    }
    Ok(Compared { result: "same", only_a, only_b, ..Default::default() })
}

/// The letter that both sides are to be compared over by their slopes, when an integral with no
/// limits is not alone on its side, or the two are over different letters: x for
/// int x e^(x^2) dx = 1/2 int e^u du after u = x^2.
fn slopes_over(a: &Node, b: &Node, defs: &Defs) -> R<Option<String>> {
    let mut over = BTreeSet::new();
    antiderivative_letters(a, &mut over)?;
    antiderivative_letters(b, &mut over)?;
    if over.is_empty() || (over.len() == 1 && [a, b].iter().all(|n| is_antiderivative(n) || !has_antiderivative(n))) {
        return Ok(None);
    }
    let from: BTreeSet<String> = over.iter().filter_map(|l| if let Some(d) = named(defs, l) { changing(&letters_of([&d.body], defs)).cloned() } else { Some(l.clone()) }).collect();
    let main = changing(&from).cloned();
    if from.len() == 1 && main.is_some() {
        return Ok(main);
    }
    let unsaid = over.iter().find(|l| named(defs, l).is_none() && Some(*l) != main.as_ref()).or(over.iter().next()).unwrap();
    no(format!("It has an integral over {unsaid}, and no line says what {unsaid} is."))
}

fn comparer<'a>(a: &'a Node, b: &'a Node, defs: &Defs) -> R<(Fx<'a>, Fx<'a>, BTreeSet<String>, bool)> {
    let mut variables = letters_of([a, b], defs);
    let (anti_a, anti_b) = (is_antiderivative(a), is_antiderivative(b));
    if let Some(over) = slopes_over(a, b, defs)? {
        variables.insert(over.clone());
        let side = |part: &'a Node, over: String| -> Fx<'a> { Box::new(move |s: &Scope, f: &mut Flags| slope_at(part, &over, s, 1, f)) };
        return Ok((side(a, over.clone()), side(b, over), variables, true));
    }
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

const STEPS: usize = 4000;
/// Where g is zero from lo to hi. None when that is a whole stretch, or more than `most` places.
fn roots(g: &dyn Fn(f64) -> R<f64>, lo: f64, hi: f64, steps: usize, most: usize) -> R<Option<Vec<f64>>> {
    let xs: Vec<f64> = (0..=steps).map(|i| lo + (hi - lo) * i as f64 / steps as f64).collect();
    roots_on(g, &xs, most, false)
}

/// Where g is zero farther out than `from`, up to a million (or down to minus a million): the steps
/// get longer and longer, 2000 of them are half a percent of the way each. Nothing where that cannot
/// be worked out.
fn far_roots(g: &dyn Fn(f64) -> R<f64>, from: f64, up: bool, steps: usize) -> Vec<f64> {
    let far = |k: usize| 50.0 * (2e4f64.powf(k as f64 / steps as f64) - 1.0);
    let xs: Vec<f64> = if up { (0..=steps).map(|k| from + far(k)).collect() } else { (0..=steps).rev().map(|k| from - far(k)).collect() };
    roots_on(g, &xs, usize::MAX, true).ok().flatten().unwrap_or_default()
}

/// The zeros of g among and between the numbers xs, which go up.
fn roots_on(g: &dyn Fn(f64) -> R<f64>, xs: &[f64], most: usize, far: bool) -> R<Option<Vec<f64>>> {
    let last = xs.len() - 1;
    // where a value is unknown there could be a zero, so nothing can be said of all of them
    GAVE_UP.set(false);
    let g = |x: f64| {
        let y = g(x)?;
        if GAVE_UP.get() { no("An integral or a sum in it takes too long to work out.") } else { Ok(y) }
    };
    let mut vs = Vec::with_capacity(xs.len());
    for &x in xs {
        vs.push(g(x)?);
    }
    // x e^(-x^2) is not zero at 40, only too small to be told from it: where such zeros begin the
    // values are already all but zero
    let small: Vec<bool> = vs.iter().map(|v| *v != 0.0 && v.abs() < 1e-200).collect();
    let mut i = 0;
    while i <= last {
        let end = (i..=last).find(|&k| vs[k] != 0.0 && !small[k]).unwrap_or(last + 1);
        if small[i..end].contains(&true) {
            vs[i..end].fill(f64::NAN);
        }
        i = end + 1;
    }
    let mut sizes: Vec<f64> = vs.iter().filter(|v| v.is_finite()).map(|v| v.abs()).collect();
    if sizes.is_empty() {
        return Ok(Some(vec![]));
    }
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let scale = 1.0 + sizes[sizes.len() / 2];
    // how small g is at a zero: beside its usual size, or far out beside its size close by
    let size = |i: usize| if far { vs[i - 1].abs().max(vs[i].abs()) } else { scale };
    if vs.iter().filter(|v| **v == 0.0).count() > 40 {
        return Ok(None);
    }
    let mut found = Vec::new();
    for i in 0..=last {
        // (one place may have been found twice)
        if found.len() / 2 > most {
            return Ok(None);
        }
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
            if r.is_finite() && g(r)?.abs() <= 1e-7 * size(i) {
                found.push(r);
            }
        } else if i < last
            && vs[i + 1].is_finite()
            && vs[i].abs() < vs[i - 1].abs()
            && vs[i].abs() <= vs[i + 1].abs()
            // (where the curve touches zero one of the two is far higher; a measured slope that
            // is 2 everywhere only trembles)
            && vs[i - 1].abs().max(vs[i + 1].abs()) > 1.01 * vs[i].abs()
        {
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
            if g(r)?.abs() <= 1e-9 * size(i) {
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
    Ok((out.len() <= most).then_some(out))
}

fn zero_function(line: &Line) -> impl Fn(&Scope, &mut Flags) -> R<f64> + '_ {
    move |s: &Scope, flags: &mut Flags| {
        let mut out = 1.0;
        for (l, r) in line.sides() {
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

/// Does it go up and down for ever, as sin x does? Then it has zeros without end.
fn has_waves(n: &Node, main: &str, defs: &Defs) -> bool {
    let here = matches!(n, Node::Fn { name, arg, .. } if ["sin", "cos", "tan", "sec", "csc", "cot"].contains(&name.as_str()) && uses(arg, main, defs));
    let named = letter_name(n).and_then(|l| defs.get(&l)).is_some_and(|d| !d.itself && has_waves(&d.body, main, defs));
    here || named || n.parts().into_iter().any(|p| has_waves(p, main, defs))
}
/// Can it be without a value somewhere, as 1/x, ln x and sqrt(x) are?
fn may_have_no_value(n: &Node, defs: &Defs) -> bool {
    let here = match n {
        Node::Frac { den, .. } => !matches!(unwrap(den), Node::Num(_)),
        Node::Pow { exp, .. } => !matches!(&**exp, Node::Num(v) if v.parse::<u32>().is_ok()),
        Node::Sqrt { .. } | Node::Fact(_) | Node::Lim { .. } | Node::Large { .. } => true,
        Node::Fn { name, .. } => !["sin", "cos", "arctan", "sinh", "cosh", "tanh", "exp"].contains(&name.as_str()),
        _ => false,
    };
    let named = letter_name(n).and_then(|l| defs.get(&l)).is_some_and(|d| !d.itself && may_have_no_value(&d.body, defs));
    here || named || n.parts().into_iter().any(|p| may_have_no_value(p, defs))
}

/// Where g is zero, near by and, if `far`, farther out.
fn all_roots(g: &dyn Fn(f64) -> R<f64>, range: Option<&Range>, far: bool) -> R<Option<Vec<f64>>> {
    let (lo, hi, _) = search_range(range);
    let Some(mut out) = roots(g, lo, hi, STEPS, usize::MAX)? else { return Ok(None) };
    if far {
        out.extend(farther_out(g, range, STEPS / 2));
        out.sort_by(f64::total_cmp);
    }
    Ok(Some(out))
}
/// Where g is zero beyond the stretch that is searched first, on the sides where no end is given.
fn farther_out(g: &dyn Fn(f64) -> R<f64>, range: Option<&Range>, steps: usize) -> Vec<f64> {
    let (lo, hi, _) = search_range(range);
    let every = every_x();
    let range = range.unwrap_or(&every);
    let mut out = Vec::new();
    if !range.lo.is_finite() {
        out.extend(far_roots(g, lo, false, steps).into_iter().filter(|r| *r < lo));
    }
    if !range.hi.is_finite() {
        out.extend(far_roots(g, hi, true, steps).into_iter().filter(|r| *r > hi));
    }
    out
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
        LineKind::Inequality => line.claim.iter().flat_map(Claim::parts).collect(),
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

/// `earlier`: the lines further up. A solution that does not make one of them true may be left out,
/// and so may one that is not in the interval that they give.
fn compare_solutions(above: &Line, current: &Line, earlier: &[&Line], range: Option<&Range>, given: Option<&Interval>, defs: &Defs) -> R<Verdict> {
    let mut variables = line_letters(above, defs);
    variables.extend(line_letters(current, defs));
    variables.retain(|l| named(defs, l).is_none());
    if variables.is_empty() {
        return no("Neither line has a letter to solve for.");
    }
    let ga = zero_function(above);
    let gc = zero_function(current);
    const DONE_TO_BOTH: &str = "Same as the line above: the same was done to both sides.";
    let nodes = [above.pieces(), current.pieces()].concat();
    let mut done_to_both = false;
    // dV/dt = 3s^2 ds/dt, where s and ds/dt are known: nothing in it is still to be found, so the two
    // right sides are numbers to compare. (60 and 61 are "the same times something" as well.)
    if let ([left, there], [same_left, here]) = (&above.values[..], &current.values[..])
        && left == same_left
        && above.kind == LineKind::Values
        && current.kind == LineKind::Values
    {
        let all = scopes(&variables, range, defs);
        let fixed = |n: &Node| {
            let mut found = all.iter().map(|s| value(n, s, &mut Flags::default()).ok().filter(|v| v.is_finite()));
            let first = found.next()??;
            found.all(|v| v.is_some_and(|v| (v - first).abs() < 1e-9 * (1.0 + first.abs()))).then_some(first)
        };
        if let (Some(_), Some(there), Some(here)) = (fixed(left), fixed(there), fixed(here)) {
            return if same_side(there, here, true) {
                v("same", "Same as the line above.")
            } else {
                v("different", format!("Not the same as the line above, which gives {} where this line gives {}.", spoken_number(there), spoken_number(here)))
            };
        }
    }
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
        done_to_both = !broken && steady >= 5;
        if done_to_both && !nodes.iter().any(|n| may_have_no_value(n, defs)) {
            return v("same", DONE_TO_BOTH);
        }
    }
    let whole = solving::whole_letters(above, current, earlier, defs);
    let names: Vec<String> = variables.iter().filter(|l| !whole.contains(l)).cloned().collect();
    let inverse = solving::by_an_inverse(current, above, defs);
    let first = |l: &str| names.iter().find(|n| *n == l);
    let Some(main) = inverse.as_ref().map(|(l, _)| l).or(first("x")).or(first("t")).or(names.first()).cloned() else {
        return no("Neither line has a letter to solve for.");
    };
    let given = given.filter(|(letter, _)| *letter == main).map(|(_, r)| r);
    let others: Vec<String> = names.iter().filter(|n| **n != main).cloned().collect();
    let positive = positive_ones(&main);
    let range = if main == "x" { range } else { positive.as_ref() };
    let (lo, hi, ends_known) = search_range(range);
    let far = !nodes.iter().any(|n| has_waves(n, &main, defs));
    let has_whole = |line: &Line| whole.iter().any(|n| line_letters(line, defs).contains(n));
    // sin x = 1/2 and x = n pi have solutions without end
    let goes_on = |line: &Line| has_whole(line) || line.pieces().iter().any(|n| has_waves(n, &main, defs));
    let mut span = if ends_known { String::new() } else { format!(" between {} and {}", spoken_number(lo), spoken_number(hi)) };
    let mut shown: Option<String> = None;
    let mut and_then: Option<String> = None;
    let mut of_many: Option<Verdict> = None;
    // (v^2 = k (A^2 - x^2) has no solution x where v is large: three rounds with one are enough)
    let (mut rounds, most) = if others.is_empty() { (1, 1) } else { (3, OTHER_VALUES.len()) };
    for round in 0..most {
        if round >= rounds {
            break;
        }
        let mut fixed = HashMap::new();
        for (j, name) in others.iter().enumerate() {
            fixed.insert(name.clone(), picked(name, OTHER_VALUES[(round * 5 + j * 7 + 3) % OTHER_VALUES.len()]));
        }
        let measured = Cell::new(false);
        let at = |g: &dyn Fn(&Scope, &mut Flags) -> R<f64>, x: f64| -> R<f64> {
            let mut vars = fixed.clone();
            vars.insert(main.clone(), x);
            let s = Scope::new(vars, defs, &main);
            let mut f = Flags::default();
            let out = g(&s, &mut f);
            measured.set(measured.get() || f.measured);
            out
        };
        let all = |g: &dyn Fn(&Scope, &mut Flags) -> R<f64>| {
            let found = all_roots(&|x| at(g, x), range, far)?;
            Ok(found.map(|mut all| {
                all.retain(|r| positive.is_none() || *r > 1e-9);
                all
            }))
        };
        let every = |line: &Line, g: &dyn Fn(&Scope, &mut Flags) -> R<f64>| match solving::for_whole(line, &whole, &main, &fixed, defs) {
            _ if !has_whole(line) => all(g),
            Some(all) => Ok(Some(all)),
            None => no(format!("The solutions for every whole number {} cannot be worked out.", and(&whole))),
        };
        let found = every(above, &ga).and_then(|ra| Ok((ra, every(current, &gc)?)));
        let (mut ra, rc) = match found {
            Ok((Some(ra), Some(rc))) => (ra, rc),
            _ if done_to_both => break,
            Ok(_) => return v("unsure", format!("Could not compare the solutions: one of the lines is true for a whole stretch of {main}.")),
            Err(e) => return Err(e),
        };
        let small = if measured.get() { 1e-6 } else { 1e-9 };
        let near = |list: &[f64], r: f64| list.iter().any(|v| (v - r).abs() <= small + 1e-6 * r.abs());
        let none = |g: &dyn Fn(&Scope, &mut Flags) -> R<f64>, x: f64| {
            GAVE_UP.set(false);
            at(g, x).is_ok_and(|v| !has_value(v)) && !GAVE_UP.get()
        };
        // with the same done to both sides, only where one line has no value can the other have a
        // solution of its own: ln(x^2) = 4 has two, 2 ln x = 4 one
        let mut added: Vec<f64> = rc.iter().cloned().filter(|r| if done_to_both { none(&ga, *r) } else { !near(&ra, *r) }).collect();
        let mut lost: Vec<f64> = ra.iter().cloned().filter(|r| if done_to_both { none(&gc, *r) } else { !near(&rc, *r) }).collect();
        if done_to_both && added.is_empty() && lost.is_empty() {
            continue;
        }
        // sqrt(x + 2) = x, squared, has x = -1 too; it is right to leave that out again
        let true_there = |line: &Line, x: f64| {
            let [a, b] = &line.values[..] else { return None };
            let mut vars = fixed.clone();
            vars.insert(main.clone(), x);
            let s = Scope::new(vars, defs, &main);
            let side = |n: &Node| value(n, &s, &mut Flags::default()).ok();
            Some(same_side(side(a)?, side(b)?, true))
        };
        let shuts_out = |x: f64| earlier.iter().any(|l| true_there(l, x) == Some(false) && rc.iter().all(|r| true_there(l, *r) == Some(true)));
        let without_end = !done_to_both && goes_on(above) && ra.iter().any(|r| r.abs() > 25.0);
        if without_end {
            // (sin(200x) = 0 has more than can be found)
            added.retain(|r| true_there(above, *r) != Some(true) || ra.iter().any(|a| (a - r).abs() < 0.001));
        }
        if others.is_empty() && added.is_empty() && !rc.is_empty() && !lost.is_empty() {
            let outside = !without_end && lost.iter().all(|r| solving::is_out(given, *r));
            if outside || lost.iter().all(|r| shuts_out(*r)) {
                and_then = Some(solving::left_out(&main, &lost, given.filter(|_| outside)));
                ra.retain(|r| near(&rc, *r));
                lost.clear();
            }
        }
        let with_others = if others.is_empty() {
            String::new()
        } else {
            format!("With {}: ", others.iter().map(|n| format!("{n} = {}", spoken_number(fixed[n]))).collect::<Vec<_>>().join(", "))
        };
        if without_end && !rc.is_empty() && (goes_on(current) || !added.is_empty() || !lost.is_empty()) {
            let many = solving::Many {
                name: &main,
                all: &ra,
                here: &rc,
                added: &added,
                lost: &lost,
                goes_on: goes_on(current),
                whole: whole.first().filter(|_| has_whole(current)),
                inverse: inverse.as_ref().map(|(_, function)| function.as_str()),
                interval: given.filter(|r| r.lo.is_finite() && r.hi.is_finite()),
                with_others: &with_others,
            };
            let found = many.verdict();
            if found.verdict == "different" {
                return Ok(found);
            }
            if of_many.as_ref().is_none_or(|before| before.verdict == "same") {
                of_many = Some(found);
            }
            continue;
        }
        if !added.is_empty() || !lost.is_empty() {
            let (not_above, not_here) = if done_to_both {
                ("where the line above has no value", "where this line has no value")
            } else {
                ("which the line above does not", solving::missing(&lost))
            };
            let this = (!added.is_empty()).then(|| format!("this line has {}, {not_above}", listed(&main, &added)));
            let that = (!lost.is_empty()).then(|| format!("the line above has {}, {not_here}", listed(&main, &lost)));
            return Ok(solving::not_the_same(&with_others, this, that));
        }
        if ra.is_empty() {
            if rounds < most {
                rounds += 1;
                continue;
            }
            if shown.is_some() {
                break;
            }
            return v(
                "unsure",
                format!("Could not compare the solutions: neither line has a solution{}.", if span.is_empty() { " in its interval".to_string() } else { span.clone() }),
            );
        }
        if ra.iter().any(|r| *r < lo || *r > hi) {
            span.clear();
        }
        shown.get_or_insert(format!("{with_others}{}", listed(&main, &ra)));
    }
    if done_to_both {
        return v("same", DONE_TO_BOTH);
    }
    if let Some(found) = of_many {
        return Ok(found);
    }
    v(
        "same",
        format!(
            "Same solutions as the line above{span}{}: {}.{}",
            if others.is_empty() { "" } else { " at the values tried" },
            shown.unwrap(),
            and_then.unwrap_or_default()
        ),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Truth {
    True,
    False,
    NoValue,
}
/// Is this true at x? `ends`: for each of its signs, where its two sides meet. There rounding would
/// decide which side is less, so they count as equal. None: that is not known.
fn holds(claim: &Claim, ends: &mut std::slice::Iter<Vec<f64>>, x: f64, value_at: &dyn Fn(&Node, f64) -> R<Option<f64>>) -> R<Option<Truth>> {
    use Truth::*;
    match claim {
        Claim::Chain(parts, ops) => {
            let its_ends: Vec<&Vec<f64>> = ends.by_ref().take(ops.len()).collect();
            chain_holds(parts, ops, &its_ends, x, value_at)
        }
        Claim::Both(a, b) => Ok(match (holds(a, ends, x, value_at)?, holds(b, ends, x, value_at)?) {
            (Some(False), _) | (_, Some(False)) => Some(False),
            (None, _) | (_, None) => None,
            (Some(True), Some(True)) => Some(True),
            _ => Some(NoValue),
        }),
        Claim::Either(a, b) => Ok(match (holds(a, ends, x, value_at)?, holds(b, ends, x, value_at)?) {
            (Some(True), _) | (_, Some(True)) => Some(True),
            (None, _) | (_, None) => None,
            (Some(False), Some(False)) => Some(False),
            _ => Some(NoValue),
        }),
    }
}
fn chain_holds(parts: &[Node], ops: &[String], ends: &[&Vec<f64>], x: f64, value_at: &dyn Fn(&Node, f64) -> R<Option<f64>>) -> R<Option<Truth>> {
    for (i, op) in ops.iter().enumerate() {
        let sides = |x: f64| Ok((value_at(&parts[i], x)?, value_at(&parts[i + 1], x)?));
        let (Some(a), Some(b)) = sides(x)? else { return Ok(None) };
        if a.is_nan() || b.is_nan() {
            return Ok(Some(Truth::NoValue));
        }
        let meet = ends[i].iter().any(|r| (r - x).abs() <= 1e-7 * (1.0 + r.abs()));
        let ok = match op.as_str() {
            "<" => a < b && !meet,
            ">" => a > b && !meet,
            "<=" => a <= b || meet,
            ">=" => a >= b || meet,
            "=" => a == b || meet,
            _ => a != b && !meet,
        };
        // 1/(3x - 1) jumps at 1/3, where rounding gives it some enormous value
        if !meet && (a - b).abs() > 1e6 {
            let near = 1e-6 * (1.0 + x.abs());
            if let ((Some(a), Some(b)), (Some(c), Some(d))) = (sides(x - near)?, sides(x + near)?)
                && (a - b) * (c - d) < 0.0
            {
                return Ok(Some(Truth::NoValue));
            }
        }
        if !ok {
            return Ok(Some(Truth::False));
        }
    }
    Ok(Some(Truth::True))
}

fn compare_inequalities(above: &Line, current: &Line, range: Option<&Range>, given: Option<&Interval>, defs: &Defs) -> R<Verdict> {
    let mut variables = line_letters(above, defs);
    variables.extend(line_letters(current, defs));
    if variables.len() != 1 {
        return no("Inequalities are checked only with one letter.");
    }
    let main = variables.iter().next().unwrap().clone();
    let positive = positive_ones(&main);
    let given = given.filter(|(letter, _)| *letter == main).map(|(_, r)| r);
    let range = if main == "x" { range } else { positive.as_ref() }.or(given);
    // (None: worked out only in part, or too large a number)
    let value_at = |n: &Node, x: f64| {
        let s = Scope::new(HashMap::from([(main.clone(), x)]), defs, &main);
        GAVE_UP.set(false);
        let v = value(n, &s, &mut Flags::default())?;
        Ok((!GAVE_UP.get() && !v.is_infinite()).then_some(v))
    };
    let far = ![above.pieces(), current.pieces()].concat().iter().any(|n| has_waves(n, &main, defs));
    let ends_of = |claim: &Claim| -> R<Vec<Vec<f64>>> {
        let pairs = claim.chains().into_iter().flat_map(|(parts, _)| parts.windows(2));
        pairs
            .map(|pair| {
                let g = |x: f64| Ok(value_at(&pair[0], x)?.unwrap_or(f64::NAN) - value_at(&pair[1], x)?.unwrap_or(f64::NAN));
                Ok(all_roots(&g, range, far)?.unwrap_or_default())
            })
            .collect()
    };
    let (Some(claim_above), Some(claim_here)) = (&above.claim, &current.claim) else { return no("One of the lines is no inequality.") };
    let (ends_above, ends_here) = (ends_of(claim_above)?, ends_of(claim_here)?);
    let every = every_x();
    // a number that makes only one of the lines true, or only this one
    let differs = |range: &Range, only_this: bool| -> R<Option<String>> {
        let (lo, hi, _) = search_range(Some(range));
        let mut points: Vec<f64> = (0..=800).map(|i| lo + (hi - lo) * (i as f64 + 0.37) / 801.0).collect();
        // every end, a number between each two of them, and one beyond the last on either side
        let mut ends: Vec<f64> = ends_above.iter().chain(&ends_here).flatten().copied().collect();
        ends.sort_by(f64::total_cmp);
        points.extend(ends.windows(2).map(|w| (w[0] + w[1]) / 2.0));
        points.extend([ends.first().map(|e| e.min(lo) * 1.5), ends.last().map(|e| e.max(hi) * 1.5)].into_iter().flatten());
        points.extend(ends);
        let mut k = (lo * 2.0).ceil();
        while k <= hi * 2.0 && k - lo * 2.0 <= 400.0 {
            points.push(k / 2.0);
            k += 1.0;
        }
        points.retain(|x| inside(range, *x));
        let short = |x: f64| if x.fract() == 0.0 { 0 } else if (x * 2.0).fract() == 0.0 { 1 } else { 2 };
        points.sort_by(|a, b| short(*a).cmp(&short(*b)).then(a.abs().total_cmp(&b.abs())));
        for x in points {
            let (Some(a), Some(c)) = (holds(claim_above, &mut ends_above.iter(), x, &value_at)?, holds(claim_here, &mut ends_here.iter(), x, &value_at)?) else { continue };
            if (a == Truth::True) == (c == Truth::True) || (only_this && a == Truth::True) {
                continue;
            }
            let (holds_in, not_in, other) = if a == Truth::True { ("the line above", "this line", c) } else { ("this line", "the line above", a) };
            let no_value = other == Truth::NoValue;
            let but = if no_value { format!(", but {not_in} has no value there") } else { format!(" but not {not_in}") };
            return Ok(Some(format!("Not the same as the line above: {main} = {} makes {holds_in} true{but}.", spoken_number(x))));
        }
        Ok(None)
    };
    let Some(found) = differs(range.unwrap_or(&every), false)? else {
        return v("same", "Same as the line above: the same numbers make both lines true.");
    };
    let goes_on = range.is_none() && above.pieces().iter().any(|n| has_waves(n, &main, defs)) && !current.pieces().iter().any(|n| has_waves(n, &main, defs));
    if goes_on && differs(&every, true)?.is_none() {
        let same = |turn: &Range| Ok(ends_above.iter().flatten().any(|e| inside(turn, *e)) && differs(turn, false)?.is_none());
        if let Some(there) = solving::in_one_turn(same)? {
            return v("same", format!("Same as the line above {there}. There is more outside that."));
        }
    }
    v("different", found)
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

//// x^2 - 4x = 0 and x^2 + y^2 = 25 have no letter on both sides. Nobody writes that as a rule for
/// every number, as (x + 1)^2 = x^2 + 2x + 1 is: it is an equation to solve, or it says how letters
/// hang together. But d/dx (x^2) = 2 and 8^(2/3) = 5 claim something.
fn for_some_numbers(a: &Node, b: &Node, defs: &Defs) -> bool {
    let (la, lb) = (letters_of([a], defs), letters_of([b], defs));
    !(la.is_empty() && lb.is_empty()) && la.is_disjoint(&lb) && ![a, b].iter().any(|n| has_slope_sign(unwrap(n)))
}

/// x^2 = x + 2, when y = x^2 and y = x + 2 stand above: where do the two meet?
fn two_curves(a: &Node, b: &Node, range: Option<&Range>, w: &Working) -> bool {
    let same = |a: &Node, b: &Node| comparer(a, b, &w.defs).and_then(|(fa, fb, letters, _)| compare(&fa, &fb, &letters, range, &w.defs)).is_ok_and(|out| out.result == "same");
    let curves: Vec<&Node> = w.lines.iter().flatten().filter(|l| l.kind == LineKind::Values && l.name.as_ref().is_some_and(|n| n.order == 0)).map(Line::body).collect();
    let is = |side: &Node| curves.iter().position(|curve| same(side, curve));
    is(a).is_some_and(|a| is(b).is_some_and(|b| a != b))
}

/// Is dy/dx, y' or f'(x) in here, which only follows from the y or f above? Then x dy/dx = -1 claims
/// something about that y, as f'(x) = 5 does. After y' = 2x it asks for an x.
fn has_unwritten_slope(n: &Node, defs: &Defs) -> bool {
    let unwritten = |letter: &str, order: u8| defs.get(letter).is_some_and(|d| !d.itself && d.at < usize::MAX) && !defs.contains_key(&with_primes(letter, order));
    if let Some(c) = call(n) {
        let general = defs.get(&c.letter).is_some_and(|d| d.param == letter_name(c.inside));
        return (c.primes > 0 && general && unwritten(&c.letter, c.primes)) || [c.before, Some(c.inside), c.power].into_iter().flatten().any(|p| has_unwritten_slope(p, defs));
    }
    if let Some(s) = slope(n) {
        return s.of.is_some_and(|of| unwritten(&of, s.order));
    }
    match primed(n) {
        Some((order, of)) => letter_name(of).is_some_and(|l| unwritten(&l, order)),
        None => n.parts().into_iter().any(|p| has_unwritten_slope(p, defs)),
    }
}

/// Are the parts of a line the same as each other? The first two that are not are told, but not two
/// that make an equation to solve.
fn inside_line(line: &Line, range: Option<&Range>, defs: &Defs, w: &Working) -> R<Compared> {
    if line.kind != LineKind::Values || line.values.len() < 2 {
        return Ok(Compared::same());
    }
    if line.values.iter().any(has_pm) {
        return if line.values.len() == 2 { Ok(Compared { result: "different", ..Default::default() }) } else { no("A plus-or-minus sign is checked only in a line such as x = +-2.") };
    }
    let mut equation = None;
    for i in 0..line.values.len() - 1 {
        let (a, b) = (&line.values[i], &line.values[i + 1]);
        let (fa, fb, variables, slopes) = comparer(a, b, defs)?;
        let out = compare(&fa, &fb, &variables, range, defs)?;
        if out.result == "same" {
            continue;
        }
        let about_a_slope = |n: &Node, other: &Node| letters_of([other], defs).is_empty() && number(other) != Some(0.0) && has_unwritten_slope(n, defs);
        let claim = slopes || (i == 0 && line.derivative.is_some() && !line.sets) || about_a_slope(a, b) || about_a_slope(b, a);
        let to_solve = out.result == "different" && equation.is_none() && !claim && (for_some_numbers(a, b, defs) || two_curves(a, b, range, w));
        let out = Compared { i, slopes, variables, ..out };
        if !to_solve {
            return Ok(out);
        }
        equation = Some(Box::new(out));
    }
    Ok(Compared { equation, ..Compared::same() })
}

/// What a line asks to be solved: all of x^2 = 4, the last two parts of f'(x) = 2x - 4 = 0.
fn asked(line: &Line, own: &Compared) -> Option<Line> {
    match &own.equation {
        _ if line.kind == LineKind::Solutions => Some(line.clone()),
        Some(e) => Some(line.equation(e.i)),
        None => (own.result == "different" && line.values.len() == 2 && line.name.is_none()).then(|| line.clone()),
    }
}

/// Where the two sides of an equation with one letter are equal.
enum Meeting {
    Nowhere,
    At(String),
    /// These are only the near ones: sin x goes on for ever.
    Near(String),
    /// for a whole stretch, or at more places than anyone wants to hear
    Often,
    Unknown,
}
fn meeting(pair: &Line, own: &Compared, range: Option<&Range>, defs: &Defs) -> Meeting {
    if own.slopes {
        return Meeting::Unknown;
    }
    let z = zero_function(pair);
    // x^2 + 1 and x^2 + 2, or 3 and 0: one is as much more than the other for every x
    let apart: Vec<f64> = scopes(&own.variables, range, defs).iter().filter_map(|s| z(s, &mut Flags::default()).ok()).filter(|v| v.is_finite()).collect();
    if apart.len() >= 5 && apart.iter().all(|v| (v - apart[0]).abs() < 1e-6 * apart[0].abs()) {
        return Meeting::Nowhere;
    }
    if own.variables.len() != 1 {
        return Meeting::Unknown;
    }
    let main = own.variables.iter().next().unwrap();
    let range = range.filter(|_| main == "x");
    let (lo, hi, _) = search_range(range);
    LEFT.set(LEFT.get().min(MOST_VALUES_TO_SEARCH));
    let g = |x: f64| z(&Scope::new(HashMap::from([(main.clone(), x)]), defs, main), &mut Flags::default());
    let steps = if own.measured { STEPS / 4 } else { STEPS };
    let mut places = match roots(&g, lo, hi, steps, 8) {
        Ok(Some(places)) => places,
        Ok(None) => return Meeting::Often,
        Err(_) => return Meeting::Unknown,
    };
    let waves = pair.pieces().iter().any(|n| has_waves(n, main, defs));
    if !waves {
        places.extend(farther_out(&g, range, steps / 4));
        places.sort_by(f64::total_cmp);
    }
    match places.len() {
        0 => Meeting::Nowhere,
        1..=8 if waves => Meeting::Near(listed(main, &places)),
        1..=8 => Meeting::At(listed(main, &places)),
        _ => Meeting::Often,
    }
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
    // (it was read as D times N times E)
    let bare = current.plain.replace("\\text", "").replace(['=', ' ', '{', '}', '"'], "");
    if bare == "DNE" {
        return Verdict { verdict: "alone", message: "DNE says that it does not exist. The check does not compare that with the line above.".into() };
    }
    let read = |reading: Reading| {
        LEFT.set(MOST_VALUES);
        READING.set(reading);
        COULD_BE.set(AS_WRITTEN);
        ANGLE.set(None);
        SOLVED_FOR.set(BTreeSet::new());
        let out = check(current, previous, context);
        READING.set(AS_WRITTEN);
        match out {
            Ok(v) => v,
            Err(Unsupported(m)) => Verdict { verdict: "unsure", message: format!("Could not check this line. {m}") },
        }
    };
    let verdict = read(AS_WRITTEN);
    if verdict.verdict != "different" {
        return verdict;
    }
    let (could_be, angle) = (COULD_BE.get(), ANGLE.take());
    let is_right = |reading: Reading| read(reading).verdict == "same";
    if could_be.first_alone && is_right(Reading { first_alone: true, ..AS_WRITTEN }) {
        return Verdict { verdict: "unsure", message: READ_IN_TWO_WAYS.into() };
    }
    let where_not = verdict.message.find(". ").map_or("", |at| &verdict.message[at + 1..]);
    if could_be.positive && is_right(Reading { positive: true, ..AS_WRITTEN }) {
        return Verdict { verdict: "same", message: format!("Right for positive numbers, not for all.{where_not}") };
    }
    if let Some(angle) = angle
        && is_right(Reading { positive: true, small: true, ..AS_WRITTEN })
    {
        return Verdict { verdict: "same", message: right_for_some(&angle) + where_not };
    }
    verdict
}
fn right_for_some(letter: &str) -> String {
    format!("Right for some {letter}, not for every {letter}.")
}
const READ_IN_TWO_WAYS: &str = "Could not check this line: what follows d/dx can be read in two ways. With d/dx on the first brackets alone the line is right; with d/dx on everything after it, it is not. Square brackets say the first, as in d/dx [x^2] sin x.";

fn has_pm(n: &Node) -> bool {
    format!("{n:?}").contains("\\\\pm") || format!("{n:?}").contains("\"+-\"")
}

/// A letter that a line above gives by two others, as V = pi r^2 h does. It may as well be one number,
/// and h change with r.
struct Constant {
    letter: String,
    /// Something says so: V stands in this line and h does not, or a line above is h = V/(pi r^2),
    /// or this one has dh/dr in it.
    likely: bool,
    /// V stands in this line, and in what the line is the derivative of.
    surely: bool,
    /// The line is a derivative of h, after h = V/(pi r^2).
    gives_it: bool,
    /// The line is a derivative over V: no constant then, but a letter of its own.
    over_it: bool,
}
fn constants(line: &Line, w: &Working) -> Vec<Constant> {
    let its_name = line.name.as_ref().or(line.derivative.as_ref());
    let its_body = its_name.and_then(|n| named(&w.defs, &n.letter)).map(|d| &d.body);
    let here: Vec<&Node> = line.name_node.iter().chain(line.pieces()).collect();
    let (mut written, mut signs) = (Vec::new(), Vec::new());
    here.iter().for_each(|n| {
        rates(n, &mut written);
        under_signs(n, &mut signs);
    });
    let over = its_name.and_then(|n| n.variable.as_ref().or(n.param.as_ref())).or(signs.first().map(|s| &s.1));
    let has = |n: &Node, letter: &str| uses(n, letter, &Defs::new());
    let mut out = Vec::new();
    for (letter, d) in &w.defs {
        // (not y, nor the A of d/dx (A), nor a V with its dV/dt)
        let is_it = |l: &String| l == letter;
        let changes = letter == "y" || its_name.is_some_and(|n| is_it(&n.letter)) || written.iter().any(|r| is_it(&r.0)) || signs.iter().any(|s| letter_name(unwrap(&s.0)).as_ref().is_some_and(is_it));
        if changes || letter.ends_with('\'') || d.param.is_some() || d.itself || d.at == usize::MAX {
            continue;
        }
        let its = letters_of([&d.body], &w.defs);
        let others: Vec<&String> = its.iter().filter(|l| Some(*l) != over).collect();
        // (u = k x + 1 is something inside another function, and k stays as it is)
        let is_inside = ["u", "v", "w", "z"].contains(&letter.as_str()) || others.iter().filter(|l| may_change(l)).count() < if over.is_some() { 1 } else { 2 };
        let one_is_missing = others.iter().any(|l| !here.iter().any(|n| has_itself(n, l)));
        let stands = !is_inside && here.iter().any(|n| has(n, letter)) && one_is_missing;
        // (V^2 has no r beside the V: with V constant nothing would change)
        let in_body = !is_inside && its_body.is_some_and(|n| has(n, letter) && over.is_none_or(|r| has_itself(n, r)));
        let turned: Vec<String> = w.lines.iter().flatten().filter(|l| l.name.is_none() && l.values.len() == 2 && has(&l.values[1], letter)).filter_map(|l| letter_name(&l.values[0])).filter(|h| its.contains(h)).collect();
        let a_rate = written.iter().any(|(h, r)| its.contains(h) && r.as_ref().is_some_and(|r| its.contains(r)));
        let likely = its.len() > 1 && (stands || a_rate || !turned.is_empty());
        if likely || in_body {
            let gives_it = its_name.is_some_and(|n| n.order > 0 && turned.contains(&n.letter));
            out.push(Constant { letter: letter.clone(), likely, surely: stands && in_body, gives_it, over_it: over.is_some_and(is_it) });
        }
    }
    out.sort_by(|a, b| a.letter.cmp(&b.letter));
    out.truncate(3);
    out
}
/// "With r = 25: this follows from the line above."
fn with_that(given: &str, message: &str) -> String {
    if let Some(more) = message.strip_prefix("With ") {
        return format!("With {given}, and {more}");
    }
    let mut message = message.trim_start_matches("Right: ").to_string();
    if let Some(c) = message.get_mut(0..1) {
        c.make_ascii_lowercase();
    }
    format!("With {given}: {message}")
}
/// The theta of x = 3 sin theta.
fn substituted(defs: &Defs) -> Option<String> {
    fn angle(n: &Node) -> Option<String> {
        match n {
            Node::Fn { name, arg, .. } if ["sin", "cos", "tan", "sec", "csc", "cot"].contains(&name.as_str()) => letter_name(unwrap(arg)),
            _ => n.parts().into_iter().find_map(angle),
        }
    }
    let found = ["x", "u", "t"].iter().find_map(|x| angle(&named(defs, x)?.body));
    found.filter(|l| l != "x" && !defs.contains_key(l))
}

/// First as it stands. When it is not right so, once more with a letter constant that a line above
/// gives, and with the numbers put in that lines such as x = 3 above it give: after V = s^3 and
/// s = 2, V = 8 is right.
fn check(current: &Source, previous: Option<&Source>, context: &[Source]) -> R<Verdict> {
    let above: Vec<&Source> = context.iter().chain(previous).collect();
    let w = working(&above, &Defs::new(), None);
    ANGLE.set(substituted(&w.defs));
    let line = read_line(current, &w.defs);
    let solved = w.lines.iter().chain([&line]).enumerate().filter_map(|(k, l)| Some(solved_for(l.as_ref().ok()?, k, &w.defs))).flatten().collect();
    SOLVED_FOR.set(solved);
    let mut first = step(current, &w, previous.is_some());
    let is_same = |out: &R<Verdict>| matches!(out, Ok(v) if v.verdict == "same");
    let Ok(line) = line else { return first };
    let a_slope = line.derivative.as_ref().or(line.name.as_ref()).is_some_and(|n| n.order > 0);
    for c in constants(&line, &w) {
        let (right, wrong) = (is_same(&first), matches!(&first, Ok(v) if v.verdict == "different"));
        if right && !(a_slope && (c.surely || c.gives_it)) {
            continue;
        }
        let Ok(other) = step(current, &working(&above, &Defs::new(), Some(&c.letter)), previous.is_some()) else { continue };
        let better = match other.verdict {
            "same" => c.likely,
            "alone" => c.likely && wrong,
            "different" if right && !c.gives_it => return v("unsure", format!("Could not check this line: with {} constant it is not right.", c.letter)),
            "different" => a_slope && (wrong || c.likely),
            _ => false,
        };
        if better && (!right || other.verdict == "different") {
            first = v(other.verdict, if c.over_it { other.message } else { with_that(&format!("{} constant", c.letter), &other.message) });
        }
    }
    if is_same(&first) {
        return first;
    }
    let anew: Vec<String> = line.numbers().into_iter().map(|(letter, _)| letter).collect();
    let (mut numbers, mut given, mut others, mut next, mut now) = (Defs::new(), Vec::new(), Vec::new(), false, false);
    for (source, line) in above.iter().zip(&w.lines) {
        let its: Vec<(String, Node)> = line.as_ref().map(Line::numbers).unwrap_or_default().into_iter().filter(|(l, _)| !anew.contains(l)).collect();
        next = !its.is_empty();
        // dy/dt = 3 after x = 3 and y = 4 is about the same moment
        let a_rate = line.as_ref().is_ok_and(|l| l.name.as_ref().or(l.derivative.as_ref()).is_some_and(|n| n.order > 0) && l.values.last().and_then(number).is_some());
        now = next || (now && a_rate);
        if its.is_empty() {
            others.push(*source);
        }
        for (letter, number) in its {
            given.retain(|l| *l != letter);
            given.push(letter.clone());
            numbers.insert(letter, Def::number(number));
        }
    }
    if given.is_empty() {
        return first;
    }
    let Ok(second) = step(current, &working(&others, &numbers, None), previous.is_some() && !others.is_empty()) else { return first };
    let wins = match (&first, second.verdict) {
        (_, "same") => true,
        // both not right: what does the line itself speak of, r = 5 or every r?
        (Ok(first), "different") if first.verdict == "different" => {
            first.message != second.message && letters_of(line.values.last(), &Defs::new()).iter().all(|l| !given.contains(l))
        }
        // x = 3 further up may be over and done with
        (_, "different") => now,
        _ => false,
    };
    if !wins {
        return first;
    }
    let said: Vec<String> = given.iter().filter_map(|l| Some(format!("{l} = {}", spoken_number(number(&numbers[l].body)?)))).collect();
    let mut message = with_that(&and(&said), &second.message);
    if next {
        message = message.replace("the line above", "the line before it");
    }
    v(second.verdict, message)
}

/// The check of one line. `next`: the last line of the working is the line above it.
fn step(current: &Source, w: &Working, next: bool) -> R<Verdict> {
    let first = step_from_the_last(current, w, next);
    let past_them = if next { step_past_letters(current, w, &first) } else { None };
    past_them.unwrap_or(first)
}
fn step_from_the_last(current: &Source, w: &Working, next: bool) -> R<Verdict> {
    let still = step_by_itself(current, w, next);
    let line = read_line(current, &w.defs)?;
    when_they_change(&line, w, next, &still).transpose().unwrap_or(still)
}

/// The lines at the end of the working that only say what a letter is, as u = x^2, du = 2x dx and
/// v = sin x do.
#[derive(Default)]
struct OnlyLetters {
    letters: BTreeSet<String>,
    lines: usize,
    /// One of them gives a number, as x = 2 does.
    has_numbers: bool,
}
fn only_letters(w: &Working) -> OnlyLetters {
    let bare = Defs::new();
    let (mut out, mut slopes) = (OnlyLetters::default(), BTreeSet::new());
    for line in w.lines.iter().rev().map_while(|l| l.as_ref().ok()) {
        let name = line.name.as_ref().or(line.derivative.as_ref()).filter(|n| n.param.is_none() && !line.continues);
        if !line.numbers().is_empty() {
            out.has_numbers = true;
        } else if let Some(letters) = differentials(line) {
            slopes.extend(letters);
        } else if line.is_an_equation() && letter_name(&line.values[0]).is_some() {
            // (x = u - 1 after u = x + 1 is the same turned round)
        } else if let Some(n) = name.filter(|n| n.order > 0) {
            slopes.insert(n.letter.clone());
        } else if let Some(n) = name
            && !line.values.iter().any(|v| has_integral(v) || out.letters.iter().any(|l| uses(v, l, &bare)))
        {
            out.letters.insert(n.letter.clone());
        } else {
            // dV/dh = 3pi h^2/4 after V = pi r^2 h and r = h/2 is a step of the work itself
            if line.name.as_ref().is_some_and(|n| slopes.contains(&n.letter)) {
                return OnlyLetters::default();
            }
            break;
        }
        out.lines += 1;
    }
    out
}
/// The u and the x of du = 2x dx.
fn differentials(line: &Line) -> Option<[String; 2]> {
    let surely = |n: &Node| without_dx(if let Node::Neg(a) = n { a } else { n }).map(|(_, x)| x);
    // (dv alone could be d times v)
    let letter = |n: &Node| match n {
        Node::Mul { left, right, explicit: false } if letter_name(left).is_some_and(|d| d == "d") => letter_name(right),
        _ => surely(n),
    };
    let [left, right] = &line.values[..] else { return None };
    let (u, x) = (letter(left)?, letter(right)?);
    (u != x && (surely(left).is_some() || surely(right).is_some())).then_some([u, x])
}
fn has_integral(n: &Node) -> bool {
    matches!(n, Node::Large { latex, .. } if latex == "\\int") || n.parts().into_iter().any(has_integral)
}

/// After int 2x cos(x^2) dx and u = x^2, the line int cos u du goes on from the integral, not from
/// what u is. None when `first`, against the line above, is the better answer.
fn step_past_letters(current: &Source, w: &Working, first: &R<Verdict>) -> Option<R<Verdict>> {
    let line = read_line(current, &w.defs).ok()?;
    let is = |out: &R<Verdict>, verdict: &str| matches!(out, Ok(v) if v.verdict == verdict);
    let goes_on = line.kind == LineKind::Values && (line.continues || !line.whole);
    let is_an_equation = line.is_an_equation() && !line.sets && line.numbers().is_empty();
    if is(first, "same") || !(goes_on || is_an_equation) {
        return None;
    }
    let OnlyLetters { letters, lines, has_numbers } = only_letters(w);
    let has = |n: &Node, letter: &String| uses(n, letter, &Defs::new());
    let used: Vec<String> = letters.iter().filter(|l| line.values.iter().any(|n| has(n, l))).cloned().collect();
    let before = &w.lines[..w.lines.len() - lines];
    let Some(last) = before.last() else {
        let of_no_line = !line.whole && !line.continues && !used.is_empty() && is(first, "different");
        let are = if used.len() == 1 { "is" } else { "are" };
        return of_no_line.then(|| v("alone", format!("This line uses {}, which {are} only given above, so there is nothing to compare it with.", and(&used))));
    };
    if letters.is_empty() {
        return None;
    }
    let last: Vec<&Node> = last.iter().flat_map(|l| &l.values).collect();
    // the u of x = u^2 - 1 is a square root, and not negative
    let new = letters.iter().filter(|l| last.iter().any(|n| has(n, l))).filter_map(|l| named(&w.defs, l)).flat_map(|d| letters_of([&d.body], &Defs::new()));
    SOLVED_FOR.with_borrow_mut(|sizes| sizes.extend(new));
    let before = Working { lines: before.to_vec(), defs: w.defs.clone(), before: w.defs.clone(), has_numbers: w.has_numbers, constant: w.constant.clone() };
    let second = step_from_the_last(current, &before, true);
    // (the numbers are put in later: until then only what is right without them counts)
    let about_them = !used.is_empty() || last.iter().any(|n| has_integral(n) || letters.iter().any(|l| has(n, l)));
    if !is(&second, "same") && (!goes_on || !about_them || has_numbers) {
        return None;
    }
    let them = if letters.len() == 1 { "it" } else { "them" };
    let given = format!("{} written above", and(&letters.into_iter().collect::<Vec<_>>()));
    Some(second.map(|out| Verdict { message: with_that(&given, &out.message).replace("the line above", &format!("the line before {them}")), ..out }))
}
/// The same with all letters that no line gives taken for constants.
fn step_by_itself(current: &Source, w: &Working, next: bool) -> R<Verdict> {
    let (defs, defs_above) = (&w.defs, &w.before);
    let mut line = read_line(current, defs)?;
    if line.itself {
        return no(in_terms_of_itself(&line.name.unwrap().letter));
    }
    let (mut above, mut above_problem) = (None, None);
    match w.lines.last().filter(|_| next) {
        Some(Ok(l)) if l.itself => above_problem = Some(in_terms_of_itself(&l.name.as_ref().unwrap().letter)),
        Some(Ok(l)) => above = Some(l),
        Some(Err(Unsupported(m))) => above_problem = Some(m.clone()),
        None => {}
    }
    let here = line.pieces();
    let both: Vec<&Node> = here.iter().copied().chain(above.iter().flat_map(|a| a.pieces())).collect();
    if let Some(f) = unknown_function(&here, &both, defs).or_else(|| unknown_function(&both, &both, defs)) {
        let problem = format!("{f} is a function that no line above gives.");
        let mut its_calls = Vec::new();
        here.iter().for_each(|p| calls(p, f, &mut its_calls));
        if !its_calls.is_empty() {
            return no(problem);
        }
        (above, above_problem) = (None, Some(problem));
    }
    let own_range = line.range.clone().or_else(|| above.and_then(|a| a.range.clone()));
    // x > 0, given two lines further up
    let in_an_interval = |l: &Line| l.interval.clone();
    let given = in_an_interval(&line).or_else(|| above.and_then(in_an_interval)).or_else(|| solving::interval(&w.lines));

    if line.kind == LineKind::Inequality {
        let given = solving::interval(&w.lines[..w.lines.len().saturating_sub(1)]);
        return match above {
            Some(a) if a.kind == LineKind::Inequality => compare_inequalities(a, &line, own_range.as_ref(), given.as_ref(), defs),
            Some(_) => v("alone", "This line is an inequality and the line above is not, so they are not compared."),
            None => v("alone", "There is no line above this one to compare with."),
        };
    }
    let range = own_range.clone().or_else(|| given.as_ref().filter(|(x, _)| x == "x").map(|(_, r)| r.clone()));
    let range = range.as_ref();
    if let Some(a) = above
        && let Some(x) = exchanged(a, &line, defs)
    {
        return v("alone", format!("This is the line above with {} and y exchanged, the way to its inverse function.", x.letter));
    }

    let mut own = inside_line(&line, range, defs, w)?;
    let above_asks = match above {
        Some(a) => match inside_line(a, a.range.as_ref().or(range), defs_above, w) {
            Ok(own) => asked(a, &own),
            Err(problem) if a.values.len() == 2 && a.name.is_none() => return Err(problem),
            Err(_) => None,
        },
        None => None,
    };
    // y = 50 - x after 100 = 2x + 2y is that equation written for y
    if let Some(a) = &above_asks
        && line.name.as_ref().is_some_and(|n| n.order == 0 && n.param.is_none() && line_letters(a, defs_above).contains(&n.letter))
    {
        line.values.insert(0, line.name_node.take().unwrap());
        line.name = None;
        own = inside_line(&line, range, defs, w)?;
    }
    let numbers = line.numbers();
    if numbers.len() >= 2 {
        return put_in(&numbers, w, next);
    }
    if line.kind == LineKind::Solutions && numbers.is_empty() && line.equations.iter().any(|(l, _)| letter_name(l) != letter_name(&line.equations[0].0)) {
        return no("A list with answers for different letters is checked only when each letter has one number, as in x = 2, y = 3.");
    }
    // dV/dt = 100 pi after dV/dt = 4 pi (5)^2 (2)
    if let Some(a) = above.filter(|a| a.sets && line.sets)
        && let ([it, there], [here, is_here]) = (&a.values[..], &line.values[..])
        && it == here
        && let (Some(there), Some(is_here)) = (number(there), number(is_here))
    {
        return if same_side(there, is_here, true) {
            v("same", "Same as the line above.")
        } else {
            v("different", format!("Not the same as the line above, which gives {} where this line gives {}.", spoken_number(there), spoken_number(is_here)))
        };
    }
    if let Some(a) = &above_asks
        && let Some(here) = asked(&line, &own).filter(|_| !line.continues && line.values.len() <= 2 && (line.derivative.is_none() || line.sets))
        && !(line.sets && above.is_some_and(|a| !a.numbers().is_empty()))
        && !line_letters(a, defs).is_disjoint(&line_letters(&here, defs))
    {
        let further_up: Vec<&Line> = w.lines[..w.lines.len() - 1].iter().flatten().collect();
        let out = compare_solutions(a, &here, &further_up, own_range.as_ref(), given.as_ref(), defs);
        // f(x) = 0 after f'(x) = 0 asks something new, and x = 3 after x^2 + y^2 = 25 is a number to put in
        let other = line.sets || (!numbers.is_empty() && line_letters(a, defs).len() > 1);
        if !other || matches!(&out, Ok(v) if v.verdict == "same") {
            return out;
        }
    }
    if !numbers.is_empty() {
        return v("alone", format!("This line gives {} a value{}.", numbers[0].0, if above.is_some() { ", so it is not compared with the line above" } else { "" }));
    }
    if line.values.iter().any(has_pm) {
        return v("alone", "A plus-or-minus line gives two answers. It is compared only with an equation to solve on the line above.");
    }
    if own.result == "unsure" {
        return v("unsure", format!("Could not check this line: {}.", own.why));
    }
    if own.result == "different" {
        return not_equal(&line, &own, range, w);
    }

    let count = line.values.len();
    let mut own_words = match count {
        _ if line.kind != LineKind::Values || count < 2 => String::new(),
        2 => "The two sides of this line are equal".to_string(),
        n => format!("The {n} parts of this line are equal"),
    };
    let mut to_solve = String::new();
    if let Some(e) = &own.equation {
        let met = meeting(&line.equation(e.i), e, range, defs);
        if count == 2 && matches!(met, Meeting::Nowhere) {
            return not_equal(&line, e, range, w);
        }
        let letters: Vec<String> = e.variables.iter().cloned().collect();
        let main = &letters[0];
        let sides = if count == 2 { "two sides" } else { "parts" };
        let near = || {
            let (lo, hi, _) = search_range(range.filter(|_| main == "x"));
            format!("between {} and {}", spoken_number(lo), spoken_number(hi))
        };
        let alone = match &met {
            Meeting::At(places) => format!("An equation to solve: its {sides} are equal only at {places}."),
            Meeting::Near(places) => format!("An equation to solve: {} its {sides} are equal only at {places}.", near()),
            _ if letters.len() == 1 => format!("An equation to solve: its {sides} are equal for some {main}, not for every {main}."),
            _ => format!("An equation with {} in it: its {sides} are equal for some numbers, not for all.", and(&letters)),
        };
        if (line.derivative.is_none() || line.sets) && line.name.is_none() {
            if let Some(p) = above_problem {
                return v("unsure", format!("{alone} The line above could not be read, so it is not compared. {p}"));
            }
            // 2x + 4 = 0 after f'(x) = 2x - 4
            let zero = Node::Num("0".into());
            if let Some(a) = above.filter(|a| a.kind == LineKind::Values && above_asks.is_none())
                && !line.sets
                && line.values.iter().any(|n| number(n) == Some(0.0))
                && let from = a.values.last().unwrap()
                && letters_of([from], defs) == e.variables
                && let set_to_0 = (Line { values: vec![from.clone(), zero], name: None, ..a.clone() })
                && let Meeting::At(places) = meeting(&set_to_0, e, range, defs)
                && !matches!(&met, Meeting::At(here) if *here == places)
            {
                return v("alone", format!("{alone} The line above is 0 at {places}."));
            }
            return v("alone", alone);
        }
        let which = if e.i + 2 == count { "Its last part makes" } else { "It has in it" };
        to_solve = match met {
            Meeting::At(places) => format!(" {which} an equation to solve, true only at {places}."),
            Meeting::Near(places) => format!(" {which} an equation to solve, true {} only at {places}.", near()),
            Meeting::Nowhere => format!(" {which} an equation to solve, and no {main} was found that makes it true."),
            _ => format!(" {which} an equation to solve."),
        };
        own_words.clear();
    }
    if let Some(d) = &line.derivative {
        return v("same", format!("Right: this is the {} of {} written above.{to_solve}", nth_derivative(d.order), d.letter));
    }
    let tail = if own_words.is_empty() { to_solve } else { format!(" {own_words} too.") };
    if let Some(verdict) = against_the_same_name(&line, above, w, range, &tail)? {
        return Ok(verdict);
    }
    let Some(above) = above else {
        if let Some(p) = above_problem {
            return v("unsure", format!("{}The line above could not be read, so it is not compared. {p}", if own_words.is_empty() { String::new() } else { format!("{own_words}. ") }));
        }
        return if own_words.is_empty() {
            v("alone", format!("There is no equation above this line to compare with.{tail}"))
        } else {
            v("same", format!("{own_words}. There is no line above to compare with."))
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
    let verdict = if own_words.is_empty() { "alone" } else { "same" };
    let first_words = if own_words.is_empty() { String::new() } else { format!("{own_words}. ") };
    if (above_asks.is_some() && !line.continues) || above.kind != LineKind::Values {
        return v(
            verdict,
            match &line.name {
                Some(n) => format!("{first_words}This line {}, so it is not compared with the line above.{}", names(&line, n, defs), if own_words.is_empty() { &tail } else { "" }),
                None => format!(
                    "{first_words}The line above is {} and this line is not, so they are not compared.",
                    if above.kind == LineKind::Inequality { "an inequality" } else { "an equation to solve" }
                ),
            },
        );
    }
    against_the_line_above(&line, above, w, range, &own_words, &tail)
}

/// a, b and c
fn and(words: &[String]) -> String {
    match words {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => words.join(""),
    }
}
fn nth_derivative(order: u8) -> &'static str {
    if order == 2 { "second derivative" } else { "derivative" }
}
/// "names A" for A = x y, "gives m a value" for m = f'(3).
fn names(line: &Line, n: &Name, defs: &Defs) -> String {
    let name = if n.order > 0 { format!("the {} of {}", nth_derivative(n.order), n.letter) } else { n.letter.clone() };
    if letters_of([line.body()], defs).is_empty() { format!("gives {name} a value") } else { format!("names {name}") }
}
/// "At x = 1.7", or "Here" when there are no letters.
fn at_words(vars: &[(String, f64)]) -> String {
    let w = where_words(vars);
    if w.is_empty() { "Here".to_string() } else { w }
}

/// Two parts of the line that should be equal are not.
fn not_equal(line: &Line, own: &Compared, range: Option<&Range>, w: &Working) -> R<Verdict> {
    if READING.get() != AS_WRITTEN {
        return v("different", ""); // (nobody will hear the words of another reading)
    }
    let count = line.values.len();
    let (a, b) = (spoken_number(own.a), spoken_number(own.b));
    if let Some((left, right)) = own.two_ways {
        let which = part_name(if has_value(own.a) { own.i + 1 } else { own.i }, count);
        let mut at = where_words(&own.at).to_lowercase();
        if !at.is_empty() {
            at.push_str(", ");
        }
        return v("different", format!("The {which} of this line has no value: {at}from the left the limit is {}, from the right it is {}.", spoken_number(left), spoken_number(right)));
    }
    if let Some(d) = &line.derivative
        && own.i == 0
    {
        let word = nth_derivative(d.order);
        // V = s^3, dV/dt = 3s^2 ds/dt, s = 2: V is a number now and its derivative 0. The formula says more.
        let scope = Scope::new(HashMap::new(), &w.defs, "x");
        let formula = w.lines.iter().rev().skip(1).flatten().filter(|l| l.values.len() > 1 && l.values[0] == line.values[0]);
        let given = formula.filter_map(|l| value(l.values.last()?, &scope, &mut Flags::default()).ok()).find(|g| g.is_finite());
        if let Some(given) = given.filter(|g| !same_side(*g, own.b, true)) {
            return v("different", format!("Not what the line above for the {word} of {} gives: {} there, and {b} here.", d.letter, spoken_number(given)));
        }
        return v("different", format!("Not the {word} of {} written above. {} the {word} is {a} and this line gives {b}.", d.letter, at_words(&own.at)));
    }
    let (first, second) = (part_name(own.i, count), part_name(own.i + 1, count));
    if own.variables.is_empty() && w.has_numbers {
        return v("different", format!("The {first} of this line is {a} and the {second} is {b}."));
    }
    let mut also = String::new();
    let mut what = format!("The {first} and the {second} of this line are not equal for every number");
    if own.slopes {
        what = "The slope of the answer is not what is inside the integral".to_string();
    } else if own.variables.is_empty() {
        what = format!("The {first} and the {second} of this line are not equal");
    } else if count == 2 {
        let main = own.variables.iter().next().unwrap();
        match meeting(line, own, range, &w.defs) {
            Meeting::Nowhere if own.variables.len() > 1 => also = " They are never equal.".to_string(),
            Meeting::Nowhere => {
                let (lo, hi, _) = search_range(range);
                also = format!(" They are never equal between {} and {}.", spoken_number(lo), spoken_number(hi));
            }
            Meeting::At(places) | Meeting::Near(places) => what = format!("The two sides of this line are equal only at {places}, not for every {main}"),
            Meeting::Often => what = format!("The two sides of this line are equal for some {main}, not for every {main}"),
            Meeting::Unknown => {}
        }
    }
    let at = where_words(&own.at);
    let anti = [own.i, own.i + 1].map(|i| is_antiderivative(&line.values[i]));
    let numbers = if own.slopes && anti != [false, false] {
        let (answer, inside) = if anti[0] { (b, a) } else { (a, b) };
        format!("{at} the slope of the answer is {answer} and the inside of the integral is {inside}.")
    } else if own.slopes {
        what = format!("The {first} and the {second} of this line do not have the same slope");
        format!("{at} the slope of the {first} is {a} and the slope of the {second} is {b}.")
    } else if at.is_empty() {
        format!("The {first} is {a} and the {second} is {b}.")
    } else {
        format!("{at} the {first} is {a} and the {second} is {b}.")
    };
    v("different", format!("{what}. {numbers}{also}"))
}

/// a = 2, b = 1 after a + b = 3 and 2a + b = 5: with these numbers in them the lines above are true.
fn put_in(numbers: &[(String, Node)], w: &Working, next: bool) -> R<Verdict> {
    let mut defs = w.defs.clone();
    defs.extend(numbers.iter().map(|(letter, number)| (letter.clone(), Def::number(number.clone()))));
    let said: Vec<String> = numbers.iter().filter_map(|(l, n)| Some(format!("{l} = {}", spoken_number(number(n)?)))).collect();
    let said = and(&said);
    let mut made_true = 0;
    for (up, line) in w.lines.iter().rev().enumerate().filter(|_| next) {
        let Some(line) = line.as_ref().ok().filter(|l| l.kind == LineKind::Values && l.name.is_none() && l.values.len() == 2) else { break };
        let about_them = numbers.iter().any(|(l, _)| line.values.iter().any(|n| uses(n, l, &w.defs)));
        if !about_them || !letters_of(&line.values, &defs).is_empty() {
            break;
        }
        let s = Scope::new(HashMap::new(), &defs, "x");
        let (a, b) = (value(&line.values[0], &s, &mut Flags::default())?, value(&line.values[1], &s, &mut Flags::default())?);
        if !same_side(a, b, true) {
            let which = if up == 0 { "the line above" } else { "a line further up" };
            return v("different", format!("With {said} the left side of {which} is {} and the right side is {}.", spoken_number(a), spoken_number(b)));
        }
        made_true += 1;
    }
    match made_true {
        0 => {
            let letters: Vec<String> = numbers.iter().map(|(l, _)| l.clone()).collect();
            v("alone", format!("This line gives values to {}{}.", and(&letters), if next { ", so it is not compared with the line above" } else { "" }))
        }
        1 => v("same", format!("{said} make the line above true.")),
        n => v("same", format!("{said} make the {n} lines above true.")),
    }
}

/// f(x) = ... when a line above has given f, f' or f'' already.
fn against_the_same_name(line: &Line, above: Option<&Line>, w: &Working, range: Option<&Range>, tail: &str) -> R<Option<Verdict>> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let Some(n) = line.name.as_ref().filter(|_| !line.continues) else { return Ok(None) };
    let its_letter = |order: u8, d: &Def| n.param.is_none() || d.param.is_none() || d.param == n.param || order == n.order;
    let known = |order: u8| given(&w.defs, &with_primes(&n.letter, order)).ok().flatten().filter(|d| its_letter(order, d) && d.at < usize::MAX);
    // the same thing, what this is the slope of the other way round, or its slope
    let Some(order) = [n.order].into_iter().chain(n.order + 1..=2).chain((0..n.order).rev()).find(|k| known(*k).is_some()) else { return Ok(None) };
    let above_name = above.and_then(|a| a.name.as_ref().or(a.derivative.as_ref())).filter(|a| a.letter == n.letter);
    let above_order = above_name.map(|a| a.order);
    let an_expression = above.is_some_and(|a| !a.whole);
    if above_name.is_some_and(|a| a.order <= n.order && (a.param == n.param || a.order < n.order)) || (order < n.order && an_expression) {
        return Ok(None); // compared with the line above
    }
    let d = known(order).unwrap();
    let to = &line.values[0];
    // f(a) after f(x) = x^3 is a^3
    let what = if order == n.order { line.name_node.as_ref().unwrap() } else { &d.body };
    let mut variables = letters_of([what, to], &w.defs);
    let slopes = order.abs_diff(n.order);
    let over = n.variable.clone().or(d.over.clone()).or(n.param.clone()).or(d.param.clone()).or_else(|| changing(&variables).cloned());
    if slopes > 0 {
        let Some(over) = &over else { return no(which_letter_changes(&n.letter, &variables)) };
        variables.insert(over.clone());
    }
    let over = over.unwrap_or_default();
    let side = |body: &Node, slopes: u8| -> Fx<'static> {
        let (body, over) = (body.clone(), over.clone());
        Box::new(move |s: &Scope, f: &mut Flags| if slopes > 0 { slope_at(&body, &over, s, slopes, f) } else { value(&body, s, f) })
    };
    let there = side(what, if order < n.order { slopes } else { 0 });
    let here = side(to, if order > n.order { slopes } else { 0 });
    let out = compare(&there, &here, &variables, range, &w.defs)?;
    let name = with_primes(&n.letter, order).replace('\'', " prime");
    let near = above_order == Some(order);
    let other = if near { "the line above".to_string() } else { format!("{name} further up") };
    let word = nth_derivative(slopes);
    if out.result == "unsure" {
        return v("unsure", format!("Could not compare with {other}: {}.{tail}", out.why)).map(Some);
    }
    let (at, there, here) = (at_words(&out.at), spoken_number(out.a), spoken_number(out.b));
    if out.result == "same" {
        let message = match order.cmp(&n.order) {
            Equal => format!("Same as {other}.{}{tail}", lost_and_gained(&out, &other, "this line")),
            Greater => format!("Right: its {word} is {other}.{tail}"),
            Less => format!("Right: this is the {word} of {other}.{tail}"),
        };
        return v("same", message).map(Some);
    }
    let message = match order.cmp(&n.order) {
        // A = x y, then y = 50 - x, then A = x(50 - x): there y was put in. But y = x^3 after y = x^2
        // and y' = 2x may be the next exercise
        Equal if !near && !letters_put_in(&d.body, d.at, &w.defs) => {
            return v("alone", format!("This line names {name} again, and it is not the same as {other}. {at} it is {there} there and {here} here.")).map(Some);
        }
        Equal => format!("Not the same as {other}. {at} it is {there} there and {here} here."),
        Greater => format!("Its {word} is not {other}. {at} its {word} is {here} and {} is {there}.", if near { "the line above" } else { &name }),
        Less => format!("Not the {word} of {other}. {at} the {word} is {there} and this line gives {here}."),
    };
    v("different", message).map(Some)
}
/// Does it have a letter in it that a line after line number `at` says something about?
fn letters_put_in(n: &Node, at: usize, defs: &Defs) -> bool {
    let later = letter_name(n).and_then(|l| defs.get(&l)).is_some_and(|d| !d.itself && (d.at > at || letters_put_in(&d.body, at, defs)));
    later || n.parts().into_iter().any(|p| letters_put_in(p, at, defs))
}

/// The last thing: is the first part of the line the same as the last part of the line above?
fn against_the_line_above(line: &Line, above: &Line, w: &Working, range: Option<&Range>, own_words: &str, tail: &str) -> R<Verdict> {
    let (defs, defs_above) = (&w.defs, &w.before);
    let (from, to) = (above.values.last().unwrap(), &line.values[0]);
    let above_name = above.name.as_ref().or(above.derivative.as_ref());
    let name = line.name.as_ref().filter(|_| !line.continues);
    let order = name.map_or(0, |n| n.order.saturating_sub(above_name.map_or(0, |a| a.order)));
    let verdict = if own_words.is_empty() { "alone" } else { "same" };
    if order == 0
        && let (Some(n), Some(a)) = (name, &above.name)
        && a.order == 0
        && a.letter != n.letter
    {
        let own_words = if own_words.is_empty() { String::new() } else { format!("{own_words}. ") };
        return v(verdict, format!("{own_words}This line {} and the line above names {}, so they are not compared.", names(line, n, defs), a.letter));
    }
    let slopes_of_above = |over: String, order: u8| -> Fx {
        Box::new(move |s: &Scope, f: &mut Flags| {
            f.measured = true;
            slope_of(from, &over, &Scope { defs: defs_above, ..s.clone() }, order, f)
        })
    };
    let here: Fx = Box::new(|s: &Scope, f: &mut Flags| value(to, s, f));
    let (out, variables);
    let mut of_slopes = false;
    if order > 0 {
        let n = name.unwrap();
        let mut letters = letters_of([from], defs_above);
        letters.extend(letters_of([to], defs));
        let over = n.variable.clone().or(n.param.clone()).or(above_name.and_then(|a| a.param.clone())).or_else(|| changing(&letters).cloned());
        let Some(over) = over else {
            return no(if letters.is_empty() { "The line above has no letter to take the derivative with.".into() } else { which_letter_changes(&n.letter, &letters) });
        };
        letters.insert(over.clone());
        out = compare(&slopes_of_above(over, order), &here, &letters, range, defs)?;
        variables = letters;
    } else {
        let (fa, fb, letters, slopes) = comparer(from, to, defs)?;
        of_slopes = slopes;
        let fa: Fx = if slopes { fa } else { Box::new(move |s: &Scope, f: &mut Flags| value(from, &Scope { defs: defs_above, ..s.clone() }, f)) };
        out = compare(&fa, &fb, &letters, range, defs)?;
        variables = letters;
    }
    if out.result == "unsure" {
        return v("unsure", format!("Could not compare with the line above: {}.{tail}", out.why));
    }
    let (at, there, is_here) = (at_words(&out.at), spoken_number(out.a), spoken_number(out.b));
    if order > 0 {
        let word = nth_derivative(order);
        return if out.result == "same" {
            v("same", format!("Right: this is the {word} of the line above.{tail}"))
        } else {
            v("different", format!("Not the {word} of the line above. {at} the {word} is {there} and this line gives {is_here}."))
        };
    }
    if out.result == "same" {
        let note = lost_and_gained(&out, "the line above", "this line");
        return v("same", format!("{}{note}{tail}", if line.continues { "Equal to the line above." } else { "Same as the line above." }));
    }
    if let Some(n) = name
        && above_name.is_none_or(|a| a.letter != n.letter)
        && (above.whole || !(n.letter == "y" || n.param.is_some()))
    {
        return v(verdict, format!("This line {}, so it is not compared with the line above.{tail}", names(line, n, defs)));
    }
    if !own_words.is_empty() {
        if let Some(over) = changing(&variables).cloned()
            && let Ok(slopes) = compare(&slopes_of_above(over, 1), &here, &variables, range, defs)
            && slopes.result == "same"
        {
            return v("same", format!("Right: this is the derivative of the line above.{tail}"));
        }
        // f(3) = 9 says something about the f above: it is not the next step of f(x) = x^2
        let mut used: Vec<&str> = defs.keys().map(|l| l.trim_end_matches('\'')).filter(|l| line.values.iter().any(|n| uses(n, l, &Defs::new()))).collect();
        used.sort_unstable();
        used.dedup();
        if !used.is_empty() {
            return v("same", format!("Right: with {} written above, {}.", used.join(" and "), own_words.replacen("The", "the", 1)));
        }
        if above.whole && !line.continues {
            return v("same", format!("{own_words}. It is not the next step of the line above, which says something else."));
        }
    }
    // u in the middle of a chain of = lines, when nobody has written what u is
    let mut over = BTreeSet::new();
    for l in w.lines.iter().rev().map_while(|l| l.as_ref().ok()) {
        l.values.iter().try_for_each(|n| antiderivative_letters(n, &mut over))?;
        if !l.continues {
            break;
        }
    }
    let (letters_there, letters_here) = (letters_of([from], defs_above), letters_of([to], defs));
    if over.len() > 1
        && let Some(u) = letters_there.symmetric_difference(&letters_here).find(|l| over.contains(*l) && named(defs, l).is_none())
    {
        return no(format!("It goes from one letter to another, and no line says what {u} is."));
    }
    // (x + 3)^2 + C and x^2 + 6x + C, under an integral: the 9 is a part of C
    if line.continues
        && over.len() == 1
        && letters_there.contains("C")
        && letters_here.contains("C")
        && let Some(x) = over.iter().next()
        && compare(&slopes_of_above(x.clone(), 1), &(Box::new(|s: &Scope, f: &mut Flags| slope_at(to, x, s, 1, f)) as Fx), &variables, range, defs).is_ok_and(|c| c.result == "same")
    {
        return v("same", format!("Equal to the line above, but for a number, which is a part of C.{tail}"));
    }
    if of_slopes {
        let at = at_words(&out.at.iter().filter(|(l, _)| l != "C").cloned().collect::<Vec<_>>());
        return v("different", format!("{}. {at} the slope of the line above is {there} and the slope of this line is {is_here}.", if line.continues { "Not equal to the line above" } else { "Not the same as the line above" }));
    }
    v(
        "different",
        format!(
            "{}. {at} the line above is {there} and this line is {is_here}.{}",
            if line.continues { "Not equal to the line above" } else { "Not the same as the line above" },
            if own_words.is_empty() { String::new() } else { format!(" {own_words} with each other.") }
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zeros(g: impl Fn(f64) -> f64) -> (Vec<f64>, u32) {
        let asked = Cell::new(0);
        let found = roots(
            &|x| {
                asked.set(asked.get() + 1);
                Ok(g(x))
            },
            -50.0,
            50.0,
            STEPS,
            usize::MAX,
        );
        (found.ok().flatten().unwrap(), asked.get())
    }

    /// The two sides differ by 2 everywhere, and a measured slope trembles a little: every tremble
    /// was searched as a place where they might meet, 140 values each.
    #[test]
    fn a_flat_line_is_not_searched_at_every_tremble() {
        let (found, asked) = zeros(|x| -2.0 + 1e-9 * (x * 12345.678).sin());
        assert!(found.is_empty(), "{found:?}");
        assert!(asked < 10_000, "{asked} values");
    }

    #[test]
    fn a_search_for_a_few_zeros_ends_when_there_are_more() {
        let asked = Cell::new(0);
        let g = |x: f64| {
            asked.set(asked.get() + 1);
            Ok((x * x).sin())
        };
        assert!(roots(&g, -50.0, 50.0, STEPS, 8).ok().unwrap().is_none());
        assert!(asked.get() < 7_000, "{} values", asked.get());
    }

    #[test]
    fn zeros_that_only_touch_are_found() {
        let r = 2.0123;
        let touching: &[(&str, &dyn Fn(f64) -> f64)] = &[
            ("a square", &|x| (x - r) * (x - r)),
            ("a flatter one", &|x| (x - r).powi(4)),
            ("a corner", &|x| (x - r).abs()),
            ("a steep one", &|x| 1e6 * (x - r) * (x - r)),
            ("a crossing", &|x| x - r),
        ];
        for (name, g) in touching {
            let (found, _) = zeros(g);
            assert!(found.len() == 1 && (found[0] - r).abs() < 1e-2, "{name}: {found:?}");
        }
    }
}
