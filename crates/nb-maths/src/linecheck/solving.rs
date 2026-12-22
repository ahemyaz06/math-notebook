//! Answers and which of them count: "or" and "and" between them, the interval that x is in, and
//! equations such as sin x = 1/2, which have solutions without end.

use super::*;
use crate::equation::{PRINTED_AND, PRINTED_OR};
use std::f64::consts::PI;

/// What a line with < or > says: 1 < x <= 3, or two of them with "and" or "or" between.
#[derive(Clone, Debug)]
pub(super) enum Claim {
    Chain(Vec<Node>, Vec<String>),
    Both(Box<Claim>, Box<Claim>),
    Either(Box<Claim>, Box<Claim>),
}
impl Claim {
    pub(super) fn chains(&self) -> Vec<(&[Node], &[String])> {
        match self {
            Claim::Chain(parts, ops) => vec![(parts, ops)],
            Claim::Both(a, b) | Claim::Either(a, b) => [a.chains(), b.chains()].concat(),
        }
    }
    pub(super) fn parts(&self) -> impl Iterator<Item = &Node> {
        self.chains().into_iter().flat_map(|(parts, _)| parts)
    }
}

/// The two sides of a printed "or" or "and".
fn joined(n: &Node) -> Option<(&Node, &Node, bool)> {
    let Node::Join { sign, left, right } = unwrap(n) else { return None };
    (sign == PRINTED_OR || sign == PRINTED_AND).then_some((left, right, sign == PRINTED_AND))
}
/// x = 2 or x = -2 says the same as the list x = 2, x = -2.
pub(super) fn as_a_list(n: &Node) -> Option<Vec<Node>> {
    fn of(n: &Node) -> Option<Vec<Node>> {
        match joined(n) {
            Some((a, b, _)) => Some([of(a)?, of(b)?].concat()),
            None => matches!(unwrap(n), Node::Rel { op, left, .. } if op == "=" && !matches!(&**left, Node::Rel { .. })).then(|| vec![unwrap(n).clone()]),
        }
    }
    joined(n).and_then(|_| of(n))
}
/// x < -1 or x > 1, and x = 0 or x >= 3.
pub(super) fn joined_claims(n: &Node) -> Option<Claim> {
    fn of(n: &Node) -> Option<Claim> {
        if let Some((a, b, both)) = joined(n) {
            let (a, b) = (Box::new(of(a)?), Box::new(of(b)?));
            return Some(if both { Claim::Both(a, b) } else { Claim::Either(a, b) });
        }
        let (parts, ops) = chain(unwrap(n));
        (!ops.is_empty() && ops.iter().all(|o| o == "=" || INEQUALITIES.contains(&o.as_str()))).then_some(Claim::Chain(parts, ops))
    }
    joined(n).and_then(|_| of(n))
}

/// A letter and the numbers it may be.
pub(super) type Interval = (String, Range);

/// The interval that these lines give: 0 <= x <= 2pi on a line of its own, or "on [0, 2pi]" after a
/// function.
pub(super) fn interval(lines: &[R<Line>]) -> Option<Interval> {
    lines.iter().enumerate().rev().find_map(|(k, line)| {
        let line = line.as_ref().ok()?;
        // (x > 2 after 2x > 4 is the answer to that, and says nothing of the next exercise)
        let answers = k > 0 && matches!(&lines[k - 1], Ok(l) if l.claim.is_some());
        line.interval.clone().or_else(|| stretch(line.claim.as_ref().filter(|_| !answers)?))
    })
}
fn stretch(claim: &Claim) -> Option<Interval> {
    if matches!(claim, Claim::Either(..)) {
        return None;
    }
    let mut found = (String::new(), every_x());
    claim.chains().into_iter().try_for_each(|(parts, ops)| narrow(&mut found, parts, ops))?;
    Some(found)
}

/// The n of x = n pi stands for every whole number. That is so after an equation with sine that does
/// not have the n in it.
pub(super) fn whole_letters(above: &Line, current: &Line, earlier: &[&Line], defs: &Defs) -> Vec<String> {
    let waves = |l: &Line| line_letters(l, defs).iter().any(|x| l.pieces().iter().any(|p| has_waves(p, x, defs)));
    let here = [line_letters(above, defs), line_letters(current, defs)];
    let is_whole = |n: &str| {
        named(defs, n).is_none()
            && here.iter().any(|l| l.contains(n))
            && ![above, current].iter().any(|l| l.pieces().iter().any(|p| has_waves(p, n, defs)))
            && earlier.iter().copied().chain([above]).any(|l| waves(l) && !line_letters(l, defs).contains(n))
    };
    ["n", "k", "m", "j", "N"].into_iter().filter(|n| is_whole(n)).map(str::to_string).collect()
}
/// The solutions of x = pi/3 + 2pi n from -50 to 50, n being every whole number. None when they do
/// not stand evenly apart, or the line is no straight line in x.
pub(super) fn for_whole(line: &Line, whole: &[String], main: &str, fixed: &HashMap<String, f64>, defs: &Defs) -> Option<Vec<f64>> {
    let mut out = Vec::new();
    for (left, right) in line.sides() {
        let its: Vec<&String> = whole.iter().filter(|n| uses(left, n, defs) || uses(right, n, defs)).collect();
        if its.len() > 1 {
            return None;
        }
        for pm in [1.0, -1.0] {
            let used_pm = Cell::new(false);
            let at = |x: f64, n: f64| {
                let mut vars = fixed.clone();
                vars.insert(main.to_string(), x);
                vars.extend(its.iter().map(|l| (l.to_string(), n)));
                let mut s = Scope::new(vars, defs, main);
                s.pm = pm;
                let mut f = Flags::default();
                let v = value(left, &s, &mut f).ok()? - value(right, &s, &mut f).ok()?;
                used_pm.set(used_pm.get() || f.used_pm);
                v.is_finite().then_some(v)
            };
            let zero = |n: f64| {
                let (a, b, c) = (at(0.0, n)?, at(1.0, n)?, at(3.0, n)?);
                let slope = b - a;
                (slope.abs() > 1e-9 && (c - a - 3.0 * slope).abs() < 1e-9 * (1.0 + c.abs())).then(|| -a / slope)
            };
            let first = zero(0.0)?;
            if its.is_empty() {
                out.push(first);
            } else {
                let step = zero(1.0)? - first;
                if step.abs() < 0.01 || (zero(5.0)? - first - 5.0 * step).abs() > 1e-6 {
                    return None;
                }
                let (from, to) = ((-50.0 - first) / step, (50.0 - first) / step);
                out.extend((from.min(to).ceil() as i64..=from.max(to).floor() as i64).map(|k| first + k as f64 * step));
            }
            if !used_pm.get() {
                break;
            }
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    Some(out)
}

/// theta = arctan(3/4), after an equation with tan theta: the letter, and the function that gives
/// one of its solutions.
pub(super) fn by_an_inverse(current: &Line, above: &Line, defs: &Defs) -> Option<(String, String)> {
    fn inverse(n: &Node) -> Option<String> {
        match n {
            Node::Fn { name, .. } if ["arcsin", "arccos", "arctan", "arcsec", "arccsc", "arccot"].contains(&name.as_str()) => Some(name.clone()),
            _ => n.parts().into_iter().find_map(inverse),
        }
    }
    let sides = current.sides();
    let letter = letter_name(sides.first()?.0)?;
    let solved = sides.iter().all(|(l, r)| letter_name(l).as_ref() == Some(&letter) && !uses(r, &letter, defs));
    let its_waves = above.pieces().iter().any(|p| has_waves(p, &letter, defs));
    let by = sides.iter().find_map(|(_, r)| inverse(r));
    by.filter(|_| solved && its_waves).map(|by| (letter, by))
}

const TINY: f64 = 1e-6;
const TURN: (f64, f64) = (0.0, 2.0 * PI);

/// sin x > 1/2 is true again in every turn, and pi/6 < x < 5pi/6 answers it for one: the words for
/// the first turn in which the two are the same.
pub(super) fn in_one_turn(same: impl Fn(&Range) -> R<bool>) -> R<Option<String>> {
    for (lo, hi) in [TURN, (-PI, PI)] {
        if same(&Range { lo, hi, ..every_x() })? {
            return Ok(Some(from_to(lo, hi)));
        }
    }
    Ok(None)
}

/// The solutions of two lines, when the line above has some without end.
pub(super) struct Many<'a> {
    pub name: &'a str,
    /// Those of the line above from -50 to 50, and those of this line.
    pub all: &'a [f64],
    pub here: &'a [f64],
    pub added: &'a [f64],
    pub lost: &'a [f64],
    /// This line has some without end too, or it has an n that stands for every whole number.
    pub goes_on: bool,
    pub whole: Option<&'a String>,
    /// The function that gives the solution: arctan.
    pub inverse: Option<&'a str>,
    pub interval: Option<&'a Range>,
    /// "With a = 0.4: ", or nothing.
    pub with_others: &'a str,
}
/// A line writes some of the solutions.
enum Chosen {
    /// They are all of those from here to there, but perhaps not the ends, which are these.
    All(f64, f64, Vec<f64>),
    /// These lie between them, so they are missing whatever the interval is.
    Missing(Vec<f64>),
    /// Whether these are the ones that count is not known.
    Some,
}
impl Many<'_> {
    pub(super) fn verdict(&self) -> Verdict {
        let (from, to) = self.interval.map_or(TURN, |r| (r.lo, r.hi));
        let there = from_to(from, to);
        // those of the interval or of one turn, and the words for it; or the two nearest ones
        let of_this_turn = |list: &[f64]| -> (String, Vec<f64>) {
            let mut close: Vec<f64> = list.iter().copied().filter(|r| *r > from - TINY && *r < to + TINY).collect();
            if !close.is_empty() {
                return (format!("{there} "), close);
            }
            let far = |r: &f64| self.here.iter().map(|h| (h - r).abs()).fold(f64::INFINITY, f64::min);
            close = list.to_vec();
            close.sort_by(|a, b| far(a).total_cmp(&far(b)));
            close.truncate(2);
            close.sort_by(f64::total_cmp);
            (String::new(), close)
        };
        let not_here = |list: &[f64]| {
            let (when, which) = of_this_turn(list);
            (!list.is_empty()).then(|| format!("{when}the line above has {}, {}", listed(self.name, &which), missing(&which)))
        };
        let at_the_values = if self.with_others.is_empty() { "" } else { " at the values tried" };
        let verdict = |verdict: &'static str, message: String| Verdict { verdict, message };
        if self.goes_on {
            if !self.added.is_empty() || !self.lost.is_empty() {
                let (when, which) = of_this_turn(self.added);
                let this = (!self.added.is_empty()).then(|| format!("{when}this line has {}, which the line above does not", listed(self.name, &which)));
                return not_the_same(self.with_others, this, not_here(self.lost));
            }
            return match self.whole {
                Some(n) => verdict("same", format!("Same solutions as the line above{at_the_values}, when {n} is any whole number.")),
                None => {
                    let (when, which) = of_this_turn(self.all);
                    let they_are = capital(&format!("{}{when}they are {}", self.with_others, listed(self.name, &which)));
                    verdict("same", format!("Same solutions as the line above between minus 50 and 50{at_the_values}. {they_are}."))
                }
            };
        }
        let lost: Vec<f64> = self.lost.iter().copied().filter(|r| !is_out(self.interval, *r)).collect();
        if !self.added.is_empty() {
            let this = format!("this line has {}, which the line above does not", listed(self.name, self.added));
            return not_the_same(self.with_others, Some(this), not_here(&lost));
        }
        let here = listed(self.name, self.here);
        if self.interval.is_some() {
            return if lost.is_empty() {
                verdict("same", format!("Same solutions as the line above {there}{at_the_values}: {}{here}.", self.with_others))
            } else {
                not_the_same(self.with_others, None, not_here(&lost))
            };
        }
        match self.chosen() {
            Chosen::Missing(between) => {
                let that = format!("the line above has {}, {}", listed(self.name, &between), missing(&between));
                not_the_same(self.with_others, None, Some(that))
            }
            Chosen::All(lo, hi, ends) if self.with_others.is_empty() => {
                let ends = match ends.len() {
                    0 => String::new(),
                    1 => format!(" {}, at the end, is one too.", listed(self.name, &ends)),
                    _ => format!(" {}, at the ends, are solutions too.", listed(self.name, &ends)),
                };
                verdict("same", format!("Same solutions as the line above {}: {here}.{ends} There are more outside that.", from_to(lo, hi)))
            }
            _ => {
                let (when, which) = of_this_turn(&lost);
                let too = format!("{when}the line above has {} too", listed(self.name, &which));
                match self.inverse {
                    Some(f) => verdict("same", format!("Right: {f} gives one of the solutions. {}it gives {here}, and {too}.", if self.with_others.is_empty() { "Here " } else { self.with_others })),
                    None => {
                        let (are, ones) = if self.here.len() == 1 { ("is a solution", "one") } else { ("are solutions", "ones") };
                        verdict("unsure", format!("{}{here} {are}, but not the only {ones}: {too}. If {} has an interval, write it on a line above.", self.with_others, self.name))
                    }
                }
            }
        }
    }
    fn chosen(&self) -> Chosen {
        let has = |r: f64| self.here.iter().any(|h| (h - r).abs() < TINY);
        let (first, last) = self.here.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), r| (a.min(*r), b.max(*r)));
        let not_here = |lo: f64, hi: f64| -> Vec<f64> { self.all.iter().copied().filter(|r| *r > lo && *r < hi && !has(*r)).collect() };
        let between = not_here(first, last);
        if !between.is_empty() {
            return Chosen::Missing(between);
        }
        for (lo, hi) in [TURN, (-PI, PI)] {
            if first < lo - TINY || last > hi + TINY || !not_here(lo + TINY, hi - TINY).is_empty() {
                continue;
            }
            let ends = not_here(lo - TINY, hi + TINY);
            // one turn from -pi to pi has one of its ends in it; from 0 to 2 pi both may be left out
            if ends.len() < 2 || lo == 0.0 {
                return Chosen::All(lo, hi, ends);
            }
        }
        Chosen::Some
    }
}
pub(super) fn missing(values: &[f64]) -> &'static str {
    if values.len() == 1 { "which is missing here" } else { "which are missing here" }
}
pub(super) fn not_the_same(with_others: &str, this: Option<String>, that: Option<String>) -> Verdict {
    let parts: Vec<String> = [this, that].into_iter().flatten().collect();
    let message = format!("Not the same solutions as the line above. {with_others}{}.", capital(&parts.join("; and ")));
    Verdict { verdict: "different", message }
}
fn capital(text: &str) -> String {
    // (not the x of "x = 2 is ...")
    let mut text = text.to_string();
    if !text.get(1..2).is_some_and(|c| c == " ")
        && let Some(first) = text.get_mut(0..1)
    {
        first.make_ascii_uppercase();
    }
    text
}

fn from_to(lo: f64, hi: f64) -> String {
    format!("from {} to {}", spoken_end(lo), spoken_end(hi))
}
/// 2 pi, minus pi over 2, or a number.
fn spoken_end(v: f64) -> String {
    let halves = v / (PI / 2.0);
    let k = halves.round();
    if v == 0.0 || (halves - k).abs() > 1e-9 || k.abs() > 8.0 {
        return spoken_number(v);
    }
    let (minus, k) = (if v < 0.0 { "minus " } else { "" }, k.abs() as u32);
    let (times, over) = if k % 2 == 0 { (k / 2, "") } else { (k, " over 2") };
    format!("{minus}{}pi{over}", if times == 1 { String::new() } else { format!("{times} ") })
}
/// Does the interval leave this out? (The ends of [0, 2pi] are found only nearly.)
pub(super) fn is_out(given: Option<&Range>, x: f64) -> bool {
    given.is_some_and(|r| !inside(r, x) && !(r.lo_closed && (x - r.lo).abs() < TINY) && !(r.hi_closed && (x - r.hi).abs() < TINY))
}
/// "x = minus 1 is left out, and it is not between 0 and 2."
pub(super) fn left_out(name: &str, values: &[f64], given: Option<&Range>) -> String {
    let one = values.len() == 1;
    let why = match given {
        Some(r) if r.lo.is_finite() && r.hi.is_finite() => format!("{} not between {} and {}", if one { "it is" } else { "they are" }, spoken_end(r.lo), spoken_end(r.hi)),
        _ => format!("{} not make a line further up true", if one { "it does" } else { "they do" }),
    };
    format!(" {} {} left out, and {why}.", listed(name, values), if one { "is" } else { "are" })
}
