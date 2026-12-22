//! Where a graph's picture puts everything, for those who see it.
//!
//! - The vertices are on an oval, the first at the top and the others clockwise. A straight line
//!   between two places of an oval meets it only in those two, so no edge runs through a third
//!   vertex and seems to end there.
//! - A name is outside the oval, where no edge comes.
//! - Edges between the same two vertices are bent apart; one from a vertex to itself is a ring
//!   outside the oval.
//! - A number or a name of an edge is on its line, where it covers no other one.
//!
//! Speed: 300 vertices and 1,000 edges take about 1 ms. The most work is finding room for the
//! numbers, as each is compared with all lines and with the numbers before it: 200 of them take
//! about 4 ms. With more than that no room is looked for, as they could not be read in any place.
//! The app keeps what comes out, and works it out again only when the graph or the size of its
//! picture changes.

use crate::Diagram;
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// How far from the left and from the top.
pub type Place = [f32; 2];

/// The size the picture has in the document. In a larger one the words are larger too.
const USUAL: [f32; 2] = [380.0, 234.0];
/// Letters of a name that are drawn; the words under the picture have the whole name.
const LETTERS: usize = 16;
/// More numbers than this cannot be read in any place.
const READABLE: usize = 200;

/// Words in the picture. `at` is the middle of them.
#[derive(Clone, Debug)]
pub struct Text {
    pub at: Place,
    pub words: String,
    pub size: f32,
}

impl Text {
    /// The width and height kept free for them. (About: how wide a letter is depends on the font.)
    pub fn room(&self) -> [f32; 2] {
        [self.words.chars().count() as f32 * self.size * 0.6 + 2.0, self.size * 1.25]
    }
    /// Left, top, right, bottom.
    fn sides(&self) -> [f32; 4] {
        let [w, h] = self.room();
        [self.at[0] - w / 2.0, self.at[1] - h / 2.0, self.at[0] + w / 2.0, self.at[1] + h / 2.0]
    }
    fn is_on(&self, other: &Text) -> bool {
        let ([l, t, r, b], [l2, t2, r2, b2]) = (self.sides(), other.sides());
        l < r2 && l2 < r && t < b2 && t2 < b
    }
}

pub struct Layout {
    /// The middle of each vertex's dot, and how large the dots are (from the middle to the edge).
    pub points: Vec<Place>,
    pub dot: f32,
    /// The line of each link, from the edge of one dot to the edge of the other.
    pub links: Vec<Vec<Place>>,
    pub width: f32,
    /// The head of each link that is an arrow: its tip, then the two corners behind it.
    pub heads: Vec<Option<[Place; 3]>>,
    /// The vertices' names; none at all when there is no room for every one.
    pub names: Vec<Text>,
    /// The numbers and names of the links that have one, in the links' order.
    pub labels: Vec<Text>,
}

fn away(a: Place, b: Place) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// From `a` towards `b`: a at 0, b at 1.
fn between(a: Place, b: Place, t: f32) -> Place {
    [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
}
fn step(a: Place, towards: Place, far: f32) -> Place {
    [a[0] + towards[0] * far, a[1] + towards[1] * far]
}
fn from_line(p: Place, a: Place, b: Place) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-9);
    away(p, between(a, b, t.clamp(0.0, 1.0)))
}

/// Does the straight line from a to b come into this box (left, top, right, bottom)?
fn comes_into([l, t, r, b]: [f32; 4], from: Place, to: Place) -> bool {
    // the part of the line that is between the left and the right side, and of that the part
    // between the top and the bottom
    let (mut start, mut end) = (0f32, 1f32);
    for (low, high, p, q) in [(l, r, from[0], to[0]), (t, b, from[1], to[1])] {
        if (q - p).abs() < 1e-9 {
            if p <= low || p >= high {
                return false;
            }
            continue;
        }
        let (one, two) = ((low - p) / (q - p), (high - p) / (q - p));
        (start, end) = (start.max(one.min(two)), end.min(one.max(two)));
    }
    start < end
}

/// The first place on this line that is `far` from where it begins, and the number of the place
/// after it. None: it never comes so far.
fn at_distance(line: &[Place], far: f32) -> Option<(Place, usize)> {
    let from = *line.first()?;
    let k = line.iter().position(|p| away(*p, from) > far)?;
    let (a, b) = (away(line[k.max(1) - 1], from), away(line[k], from));
    Some((between(line[k.max(1) - 1], line[k], ((far - a) / (b - a).max(1e-9)).clamp(0.0, 1.0)), k))
}
/// The line without what is nearer than `near` to where it begins.
fn cut(line: Vec<Place>, near: f32) -> Vec<Place> {
    match at_distance(&line, near) {
        Some((start, k)) => [&[start], &line[k..]].concat(),
        None => line,
    }
}
/// The place this part of the way along the line (0 to 1).
fn along(line: &[Place], part: f32) -> Place {
    let whole: f32 = line.windows(2).map(|w| away(w[0], w[1])).sum();
    let mut left = whole * part;
    for w in line.windows(2) {
        let long = away(w[0], w[1]);
        if left <= long {
            return between(w[0], w[1], left / long.max(1e-9));
        }
        left -= long;
    }
    line.last().copied().unwrap_or_default()
}

/// A name or a label as it is drawn: a long one is cut.
pub fn short(words: &str) -> String {
    if words.chars().count() <= LETTERS { words.into() } else { words.chars().take(LETTERS - 1).collect::<String>().trim_end().to_string() + "…" }
}

/// The oval with the vertices on it.
struct Oval {
    middle: Place,
    radii: [f32; 2],
    count: usize,
}
impl Oval {
    fn turn(&self, k: usize) -> [f32; 2] {
        // (two vertices are beside each other, which leaves more room for what is on their edge)
        let angle = if self.count == 2 { PI * (1 + k) as f32 } else { TAU * k as f32 / self.count as f32 - FRAC_PI_2 };
        [angle.cos(), angle.sin()]
    }
    fn place(&self, k: usize) -> Place {
        let [x, y] = self.turn(k);
        [self.middle[0] + x * self.radii[0], self.middle[1] + y * self.radii[1]]
    }
    /// Straight out of the oval at vertex k: a name set off this way is beyond every edge.
    fn out(&self, k: usize) -> [f32; 2] {
        let [x, y] = self.turn(k);
        let (x, y) = (x / self.radii[0], y / self.radii[1]);
        let long = x.hypot(y).max(1e-9);
        [x / long, y / long]
    }
}

impl Layout {
    /// `size`: the picture's width and height.
    pub fn new(d: &Diagram, size: [f32; 2]) -> Layout {
        let n = d.points.len();
        let large = (size[0] / USUAL[0]).min(size[1] / USUAL[1]).clamp(1.0, 1.5);
        // about how far a vertex is from the next one
        let apart = TAU * 0.3 * (size[0] + size[1]) / 2.0 / n.max(1) as f32;
        let dot = (4.5 * large).min(apart * 0.25).max(0.8);

        // the rings at each vertex, one round the other
        let mut rings: Vec<Vec<(usize, f32)>> = vec![vec![]; n];
        for (k, l) in d.links.iter().enumerate().filter(|(_, l)| l.from == l.to) {
            let first = if l.label.is_empty() { 8.0 } else { 14.0 };
            let radius = rings[l.from].last().map_or(first * large, |(_, r)| r + 4.0 * large);
            rings[l.from].push((k, radius));
        }
        for r in rings.iter_mut().flatten() {
            r.1 = r.1.min((size[1] * 0.12).max(1.0)).min(apart.max(1.0));
        }
        let count = d.links.iter().filter(|l| !l.label.is_empty()).count();
        let small = large * if count <= 15 { 12.0 } else if count <= 30 { 10.0 } else if count <= 60 { 8.0 } else { 6.0 };
        // (what is written on the side of a ring may reach further out than the ring)
        let beyond = |k: usize, out: [f32; 2]| {
            let ends = rings[k].iter().map(|(l, r)| {
                let label = Text { at: [0.0; 2], words: short(&d.links[*l].label), size: small };
                let [w, h] = if label.words.is_empty() { [0.0; 2] } else { label.room() };
                (2.0 * r).max(r + (out[0] * w).abs() / 2.0 + (out[1] * h).abs() / 2.0)
            });
            ends.fold(dot, f32::max) + 3.0 * large
        };

        // the largest letters with which no name is on another one
        let mut found = None;
        for letters in [12.0, 11.0, 10.0, 9.0, 8.0, 7.0, 6.0] {
            let (oval, names) = around(d, size, &beyond, letters * large);
            if (1..n).all(|k| names[..k].iter().all(|other| !names[k].is_on(other))) {
                found = Some((oval, names));
                break;
            }
        }
        let (oval, names) = found.unwrap_or_else(|| (around(d, size, &beyond, 0.0).0, vec![]));
        let points: Vec<Place> = (0..n).map(|k| if n == 1 { oval.middle } else { oval.place(k) }).collect();

        // the lines from middle to middle
        let mut lines: Vec<Vec<Place>> = d.links.iter().map(|l| vec![points[l.from], points[l.to]]).collect();
        for (at, ring) in rings.iter().enumerate() {
            let out = oval.out(at);
            for &(k, r) in ring {
                let centre = step(points[at], out, r);
                let from = (-out[1]).atan2(-out[0]);
                lines[k] = (0..=32).map(|i| from + TAU * i as f32 / 32.0).map(|a| step(centre, [a.cos(), a.sin()], r)).collect();
            }
        }
        let mut same: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (k, l) in d.links.iter().enumerate().filter(|(_, l)| l.from != l.to) {
            same.entry((l.from.min(l.to), l.from.max(l.to))).or_default().push(k);
        }
        for (&(a, b), links) in same.iter().filter(|(_, links)| links.len() > 1) {
            let (p, q) = (points[a], points[b]);
            // (bent no further than half the way to another vertex)
            let free = (0..n).filter(|k| *k != a && *k != b).map(|k| from_line(points[k], p, q)).fold(f32::INFINITY, f32::min);
            let most = (free * 0.5).min(away(p, q) * 0.3).min(size[1] * 0.3);
            let wanted = if links.iter().all(|k| d.links[*k].label.is_empty()) { 16.0 } else { 20.0 };
            let gap = (wanted * large).min(2.0 * most / (links.len() - 1) as f32);
            let across = [(p[1] - q[1]) / away(p, q).max(1e-9), (q[0] - p[0]) / away(p, q).max(1e-9)];
            for (i, &k) in links.iter().enumerate() {
                let bend = (i as f32 - (links.len() - 1) as f32 / 2.0) * gap;
                if bend != 0.0 {
                    lines[k] = bent(points[d.links[k].from], points[d.links[k].to], step(between(p, q, 0.5), across, 2.0 * bend));
                }
            }
        }

        // from dot to dot, with a head where it is an arrow
        let mut heads = vec![None; lines.len()];
        for (k, l) in d.links.iter().enumerate() {
            let line = cut(std::mem::take(&mut lines[k]), dot);
            let mut back: Vec<Place> = line.into_iter().rev().chain([points[l.from]]).collect();
            back.pop();
            back.insert(0, points[l.to]);
            let mut stop = dot;
            if l.arrow {
                let long = rings[l.from].iter().find(|(r, _)| *r == k).map_or(away(points[l.from], points[l.to]) * 0.3, |(_, r)| r * 0.7).min(9.0 * large);
                if let (Some((tip, _)), Some((base, _))) = (at_distance(&back, dot + 1.0), at_distance(&back, dot + 1.0 + long)) {
                    let far = away(tip, base).max(1e-9);
                    let side = [(tip[1] - base[1]) / far, (base[0] - tip[0]) / far];
                    heads[k] = Some([tip, step(base, side, long * 0.42), step(base, side, -long * 0.42)]);
                    stop = dot + 1.0 + long * 0.8;
                }
            }
            lines[k] = cut(back, stop).into_iter().rev().collect();
        }

        let labels = labels(d, &lines, &names, &points, dot, size, small);
        let width = if lines.len() <= 60 { 1.5 * large } else if lines.len() <= 300 { 1.0 } else { 0.6 };
        Layout { points, dot, links: lines, width, heads, names, labels }
    }
}

/// From a to b, drawn towards `pull` on the way (a quadratic curve: half as far as it is pulled).
fn bent(a: Place, b: Place, pull: Place) -> Vec<Place> {
    (0..=24).map(|i| i as f32 / 24.0).map(|t| between(between(a, pull, t), between(pull, b, t), t)).collect()
}

/// The largest oval that leaves room for the names around it, in letters of this size. `beyond`:
/// how far from a vertex its name begins, this way out.
fn around(d: &Diagram, size: [f32; 2], beyond: &dyn Fn(usize, [f32; 2]) -> f32, letters: f32) -> (Oval, Vec<Text>) {
    let n = d.points.len();
    let middle = [size[0] / 2.0, size[1] / 2.0];
    let mut oval = Oval { middle, radii: [(middle[0] - 6.0).max(1.0), (middle[1] - 6.0).max(1.0)], count: n };
    let mut names = vec![];
    for _ in 0..20 {
        names = (0..n)
            .map(|k| {
                let mut name = Text { at: if n == 1 { middle } else { oval.place(k) }, words: short(&d.points[k].name), size: letters };
                let (out, [w, h]) = (oval.out(k), name.room());
                name.at = step(name.at, out, beyond(k, out) + (out[0] * w).abs() / 2.0 + (out[1] * h).abs() / 2.0);
                name
            })
            .collect::<Vec<_>>();
        // what is outside the picture makes the oval smaller
        let mut over = [0f32; 2];
        for (k, name) in names.iter().enumerate() {
            let [l, t, r, b] = name.sides();
            let turn = oval.turn(k);
            over[0] = over[0].max((4.0 - l).max(r - size[0] + 4.0) / turn[0].abs().max(0.3));
            over[1] = over[1].max((4.0 - t).max(b - size[1] + 4.0) / turn[1].abs().max(0.3));
        }
        if over[0] <= 0.0 && over[1] <= 0.0 {
            break;
        }
        for i in 0..2 {
            oval.radii[i] = (oval.radii[i] - over[i]).max(1.0);
        }
    }
    (oval, names)
}

/// A place on its line for each link's number or name: the middle, or the nearest place to it
/// where it covers no name, vertex or other number, and as few other lines as can be.
fn labels(d: &Diagram, lines: &[Vec<Place>], names: &[Text], points: &[Place], dot: f32, size: [f32; 2], letters: f32) -> Vec<Text> {
    let count = d.links.iter().filter(|l| !l.label.is_empty()).count();
    let mut out: Vec<Text> = vec![];
    for (k, l) in d.links.iter().enumerate().filter(|(_, l)| !l.label.is_empty()) {
        let put = |part: f32| Text { at: along(&lines[k], part), words: short(&l.label), size: letters };
        let cost = |t: &Text| {
            let sides @ [l, top, r, b] = t.sides();
            let hides = |p: &&Place| p[0] > l - dot && p[0] < r + dot && p[1] > top - dot && p[1] < b + dot;
            let covers = out.iter().chain(names).filter(|o| t.is_on(o)).count() + points.iter().filter(hides).count();
            let outside = l < 0.0 || top < 0.0 || r > size[0] || b > size[1];
            // (a line under the middle of a number is worse than one under its end: it could be
            // that line's number)
            let others = lines.iter().enumerate().filter(|(j, _)| *j != k).flat_map(|(_, line)| line.windows(2));
            let crossed: usize = others.filter(|w| comes_into(sides, w[0], w[1])).map(|w| if from_line(t.at, w[0], w[1]) < letters * 0.6 { 10 } else { 1 }).sum();
            1000 * (covers + usize::from(outside)) + crossed
        };
        let mut best = put(0.5);
        if count <= READABLE {
            let mut least = cost(&best);
            for part in [0.44, 0.56, 0.38, 0.62, 0.32, 0.68, 0.26, 0.74, 0.2, 0.8] {
                if least == 0 {
                    break;
                }
                let other = put(part);
                let its = cost(&other);
                if its < least {
                    (best, least) = (other, its);
                }
            }
        }
        let [w, h] = best.room();
        for (i, half) in [w / 2.0, h / 2.0].into_iter().enumerate() {
            best.at[i] = best.at[i].min(size[i] - half).max(half);
        }
        out.push(best);
    }
    out
}
