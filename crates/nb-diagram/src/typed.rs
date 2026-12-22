//! What is typed, read into points and links: "A-B, B->C 5, D". (With brackets, as in
//! V = {a, b}, it is read in `sets`.)
//!
//! The text is cut at commas, semicolons and line ends, and each piece at its dashes and arrows:
//! what is left between those are the names. A piece that could mean two things is refused, with
//! the way to write each. Reading takes about as long as the text is long: a name is looked up in
//! a table (a hash map) instead of being compared with every name before it.

use crate::{Diagram, Link, Point, sets};
use std::cmp::Ordering;
use std::collections::HashMap;

pub const MOST_POINTS: usize = 300;
pub const MOST_LINKS: usize = 1000;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Join {
    Line,
    Right,
    Left,
    Both,
}

impl Join {
    fn sign(self) -> &'static str {
        match self {
            Join::Line => "-",
            Join::Right => "->",
            Join::Left => "<-",
            Join::Both => "<->",
        }
    }
    fn word(self) -> &'static str {
        if self == Join::Line { "dash" } else { "arrow" }
    }
}

/// The signs between two names; where one begins with another, the longer comes first.
const JOINS: [(&str, Join); 19] = [
    ("<-->", Join::Both),
    ("<->", Join::Both),
    ("<--", Join::Left),
    ("<-", Join::Left),
    ("-->", Join::Right),
    ("->", Join::Right),
    ("--", Join::Line),
    ("-", Join::Line),
    ("\u{2010}", Join::Line), // hyphen
    ("\u{2011}", Join::Line), // hyphen that does not break
    ("\u{2013}", Join::Line), // en dash
    ("\u{2014}", Join::Line), // em dash
    ("\u{2212}", Join::Line), // minus sign
    ("\u{2192}", Join::Right),
    ("\u{27F6}", Join::Right),
    ("\u{2190}", Join::Left),
    ("\u{27F5}", Join::Left),
    ("\u{2194}", Join::Both),
    ("\u{27F7}", Join::Both),
];

pub fn read(text: &str) -> Result<Diagram, String> {
    let mut r = Reading::default();
    if text.contains('=') && text.contains(['[', ']']) {
        return Err("A set is written with { and }, such as V = {a, b}.".into());
    }
    if text.contains(['{', '}', '(', ')']) {
        sets::read(text, &mut r)?;
        return r.finish();
    }
    for item in text.split([',', ';', '\n', '\r']) {
        let item = item.split_whitespace().collect::<Vec<_>>().join(" ");
        if !item.is_empty() {
            r.item(&item)?;
        }
    }
    r.finish()
}

/// What is wrong with a vertex's name, if anything is.
pub(crate) fn wrong_name(name: &str) -> Option<String> {
    if name.contains("..") || name.contains('\u{2026}') {
        return Some(format!("{name}: the notebook cannot fill in what the dots stand for. Write all of them."));
    }
    let c = name.chars().find(|c| "=<>{}()[]".contains(*c))?;
    let hint = match c {
        '=' => " For an edge write A-B.",
        '<' | '>' => " For an arrow write A->B.",
        _ => "",
    };
    Some(format!("{name}: a vertex's name cannot have {c} in it.{hint}"))
}

#[derive(Default)]
pub(crate) struct Reading {
    names: Vec<String>,
    places: HashMap<String, usize>,
    links: Vec<Link>,
}

impl Reading {
    pub(crate) fn count(&self) -> usize {
        self.names.len()
    }
    pub(crate) fn has(&self, name: &str) -> bool {
        self.places.contains_key(name)
    }
    /// The first name that came after the first `count`, and whether an edge has it.
    pub(crate) fn after(&self, count: usize) -> Option<(&str, bool)> {
        self.names.get(count).map(|n| (n.as_str(), self.links.iter().any(|l| l.from == count || l.to == count)))
    }
    pub(crate) fn link(&mut self, a: &str, b: &str, arrow: bool, label: &str) {
        let (from, to) = (self.point(a), self.point(b));
        self.links.push(Link { from, to, arrow, label: label.to_string() });
    }

    pub(crate) fn point(&mut self, name: &str) -> usize {
        if let Some(&i) = self.places.get(name) {
            return i;
        }
        self.names.push(name.to_string());
        self.places.insert(name.to_string(), self.names.len() - 1);
        self.names.len() - 1
    }

    /// One piece between commas: a vertex, or an edge (or a chain of them) with its label.
    pub(crate) fn item(&mut self, item: &str) -> Result<(), String> {
        let (edge, mut label) = match item.split_once(':') {
            Some((e, l)) => (e.trim_end(), Some(l.trim().to_string())),
            None => (item, None),
        };
        let (mut names, joins) = cut(edge);
        if label.is_some() && joins.is_empty() {
            return Err(format!("{item}: a colon comes after an edge, such as A-B: 5."));
        }
        if label.as_deref() == Some("") {
            return Err(format!("{edge}: nothing comes after the colon. Write the edge's number or name there, or leave the colon out."));
        }
        if let Some(k) = names.iter().position(|n| n.is_empty()) {
            let place = if k == 0 {
                format!("before the {}", joins[0].0.word())
            } else if k == joins.len() {
                format!("after the {}", joins[k - 1].0.word())
            } else {
                format!("between two {}{}", joins[k].0.word(), if joins[k].0 == Join::Line { "es" } else { "s" })
            };
            return Err(format!("{item}: a vertex is missing {place}. An edge has two, such as A-B."));
        }
        // "A-B -3": the edge with minus 3, or the chain A, B, 3?
        if label.is_none()
            && let Some(&(_, Some(at))) = joins.iter().find(|j| j.1.is_some())
        {
            let (before, number) = (edge[..at].trim_end(), &names[names.len() - 1]);
            return Err(if joins.len() == 1 {
                format!("{item}: for an edge write {before}-{number}. For a negative number put a colon after the edge, such as A-B: -{number}.")
            } else {
                format!("{item}: put a colon before a negative number, such as {before}: -{number}.")
            });
        }
        let last = names.len() - 1;
        for i in 0..names.len() {
            let Some((name, number)) = number_after(&names[i]) else { continue };
            if i < last || joins.is_empty() {
                return Err(format!("{}: a number after a space belongs to an edge. Write the name as one word: {name}{number}.", names[i]));
            }
            if let Some(l) = &label {
                return Err(format!("{item}: put the number after the colon too, such as A-B: {l} {number}."));
            }
            label = Some(number.to_string());
            names[i] = name.to_string();
        }
        if let Some(wrong) = names.iter().find_map(|n| wrong_name(n)) {
            return Err(wrong);
        }
        let label = label.unwrap_or_default();
        if joins.len() > 1 && !label.is_empty() {
            let number = is_number(&label);
            let edge = |k: usize| format!("{}{}{}", names[k], joins[k].0.sign(), names[k + 1]);
            let each = if number { format!("{} {label}, {} {label}", edge(0), edge(1)) } else { format!("{}: e1, {}: e2", edge(0), edge(1)) };
            return Err(format!("{item}: this is {} edges with one {}. Write each edge with its own, such as {each}.", joins.len(), if number { "number" } else { "name" }));
        }
        let points: Vec<usize> = names.iter().map(|n| self.point(n)).collect();
        for (k, (join, _)) in joins.iter().enumerate() {
            let (a, b) = (points[k], points[k + 1]);
            let mut link = |from, to, arrow| self.links.push(Link { from, to, arrow, label: label.clone() });
            match join {
                Join::Line => link(a, b, false),
                Join::Right => link(a, b, true),
                Join::Left => link(b, a, true),
                Join::Both => {
                    link(a, b, true);
                    link(b, a, true);
                }
            }
        }
        Ok(())
    }

    /// The points in the order of their names, and the links by their ends.
    fn finish(self) -> Result<Diagram, String> {
        if self.names.is_empty() {
            return Err("Type at least one edge, such as A-B.".into());
        }
        for (n, most, what) in [(self.names.len(), MOST_POINTS, "vertices"), (self.links.len(), MOST_LINKS, "edges")] {
            if n > most {
                return Err(format!("This has {n} {what}. A graph here can have up to {most}."));
            }
        }
        let mut order: Vec<usize> = (0..self.names.len()).collect();
        order.sort_by(|&a, &b| by_name(&self.names[a], &self.names[b]));
        let mut place = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            place[old] = new;
        }
        let mut links = self.links;
        for l in &mut links {
            (l.from, l.to) = (place[l.from], place[l.to]);
            if !l.arrow && l.from > l.to {
                (l.from, l.to) = (l.to, l.from);
            }
        }
        links.sort_by_key(|l| (l.from, l.to));
        Ok(Diagram { points: order.iter().map(|&i| Point { name: self.names[i].clone() }).collect(), links })
    }
}

/// The names in a piece, and the signs between them. A sign comes with its place when it may be
/// the minus of a number instead: a space before it and a digit right after it.
pub(crate) fn cut(edge: &str) -> (Vec<String>, Vec<(Join, Option<usize>)>) {
    let (mut names, mut joins) = (vec![], vec![]);
    let (mut start, mut at) = (0, 0);
    while at < edge.len() {
        let rest = &edge[at..];
        if let Some((sign, join)) = JOINS.iter().find(|(s, _)| rest.starts_with(s)) {
            let after = &rest[sign.len()..];
            let minus = matches!(*sign, "-" | "\u{2212}") && edge[..at].ends_with(' ') && starts_a_number(after);
            names.push(edge[start..at].trim().to_string());
            joins.push((*join, minus.then_some(at)));
            at += sign.len();
            start = at;
        } else {
            at += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    names.push(edge[start..].trim().to_string());
    (names, joins)
}

fn starts_a_number(s: &str) -> bool {
    let s = s.strip_prefix('.').unwrap_or(s);
    s.starts_with(|c: char| c.is_ascii_digit())
}

/// A label that is a number, with or without a unit: "5", "-2.5", "12 km".
pub fn is_number(label: &str) -> bool {
    starts_a_number(label.strip_prefix(['-', '\u{2212}']).unwrap_or(label))
}

/// "B 5 km" is B and "5 km".
fn number_after(name: &str) -> Option<(&str, &str)> {
    name.match_indices(' ').map(|(i, _)| (&name[..i], &name[i + 1..])).find(|(_, rest)| starts_a_number(rest))
}

/// Names in the order a person expects them: 2 before 10, and A beside a.
pub fn by_name(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a, b);
    loop {
        let (Some(p), Some(q)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        let order = if p.is_ascii_digit() && q.is_ascii_digit() {
            let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let (m, n) = (digits(x), digits(y));
            let (one, two) = (x[..m].trim_start_matches('0'), y[..n].trim_start_matches('0'));
            (x, y) = (&x[m..], &y[n..]);
            one.len().cmp(&two.len()).then_with(|| one.cmp(two))
        } else {
            (x, y) = (&x[p.len_utf8()..], &y[q.len_utf8()..]);
            p.to_lowercase().cmp(q.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}
