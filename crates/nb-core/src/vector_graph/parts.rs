//! What each shape of a graph's drawing is. Every shape must be something the reading uses (a
//! curve, a dot, the tip of an arrow) or something it may pass over (an axis, the grid, a tick, a
//! white background). Whatever is neither is left out of the reading, and is told in `left_out`, so
//! a graph that is only partly read never sounds complete.
use super::{P, W, bounds, color_name, dist, fmt, rgb, round_shape};
use crate::plumb::{Page, Shape, words::{WChar, Word}};

type Name = Option<&'static str>;
type Ends = (P, P);

/// From page points to the graph's numbers.
#[derive(Clone, Copy)]
pub struct Scale {
    pub ax: f64,
    pub bx: f64,
    pub ay: f64,
    pub by: f64,
}
impl Scale {
    pub fn graph(&self, p: P) -> P {
        (self.ax * p.0 + self.bx, self.ay * p.1 + self.by)
    }
}

/// A straight level or upright line of two points.
#[derive(Clone, Debug)]
struct Rule {
    level: bool,
    /// Its place across, and where it begins and ends along.
    at: f64,
    from: f64,
    to: f64,
    color: Name,
    dashed: bool,
    width: f64,
    ends: Ends,
}
impl Rule {
    fn plain(&self) -> bool {
        matches!(self.color, Some("black" | "gray"))
    }
    fn length(&self) -> f64 {
        self.to - self.from
    }
    fn bbox(&self) -> [f64; 4] {
        if self.level { [self.from, self.at, self.to, self.at] } else { [self.at, self.from, self.at, self.to] }
    }
}

#[derive(Default)]
pub struct Parts<'a> {
    /// The curves: colour, dashed, points.
    pub strokes: Vec<(Name, bool, Vec<P>)>,
    pub arrows: Vec<(Name, Vec<P>)>,
    pub dots: Vec<(&'a Shape, Vec<P>)>,
    /// Points of the axes and the grid: the part of the page the graph covers.
    pub frame: Vec<P>,
    pub grid: Vec<P>,
    pub left_out: Vec<String>,
    /// Boxes with words in them (a list of the curves' names).
    pub word_boxes: Vec<[f64; 4]>,
}

fn grow(b: [f64; 4], by: f64) -> [f64; 4] {
    [b[0] - by, b[1] - by, b[2] + by, b[3] + by]
}
fn meet(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}
fn within(b: [f64; 4], p: P) -> bool {
    b[0] <= p.0 && p.0 <= b[2] && b[1] <= p.1 && p.1 <= b[3]
}
fn join_boxes(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
fn middle(b: [f64; 4]) -> P {
    ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
}
fn dashed(o: &Shape) -> bool {
    o.dash.as_ref().is_some_and(|(a, _)| !a.is_empty())
}

/// The boxes around the groups of lines that touch each other (black and gray ones, or all when
/// there are none): each graph's axes and grid are one group.
fn groups(rules: &[Rule]) -> Vec<[f64; 4]> {
    let plain = rules.iter().any(Rule::plain);
    let mut groups: Vec<Vec<[f64; 4]>> = vec![];
    for b in rules.iter().filter(|r| !plain || r.plain()).map(Rule::bbox) {
        let (mut mine, mut rest) = (vec![b], vec![]);
        for g in groups {
            if g.iter().any(|o| meet(grow(*o, 1.0), b)) { mine.extend(g) } else { rest.push(g) }
        }
        rest.push(mine);
        groups = rest;
    }
    groups.into_iter().map(|g| g.into_iter().reduce(join_boxes).unwrap()).collect()
}

/// A box that holds several graphs, each with its own numbers, as one box for each: read as one,
/// the numbers of one graph would measure the curves of another. A box that holds a part of a
/// graph grows to the whole of it.
pub fn split(page: &Page, chars: &[WChar], page_words: &[Word], bx: [f64; 4]) -> Vec<[f64; 4]> {
    let Ok(rules) = rules_in(page, bx) else { return vec![bx] };
    let words: Vec<W> = page_words.iter().flat_map(|w| super::apart(W::of(w), chars)).collect();
    // (the group's box, and the places of its numbers)
    let mut graphs: Vec<([f64; 4], Vec<P>)> = vec![];
    let mut whole = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for g in groups(&rules) {
        let near: Vec<W> = words.iter().filter(|w| within(grow(g, 22.0), w.centre())).cloned().collect();
        if let (Some(x), Some(y)) = super::axis_labels(&near) {
            let mut numbers: Vec<P> = x.iter().chain(&y).map(W::centre).collect();
            whole = x.iter().chain(&y).map(|w| [w.x0, w.top, w.x1, w.bottom]).fold(join_boxes(whole, g), join_boxes);
            let mut g = g;
            // lines inside a graph, or beside the same numbers, are of the same graph
            let (same, rest): (Vec<_>, Vec<_>) = graphs.into_iter().partition(|(o, n)| meet(*o, g) || n.iter().any(|p| numbers.contains(p)));
            graphs = rest;
            for (o, n) in same {
                g = join_boxes(g, o);
                numbers.extend(n);
            }
            graphs.push((g, numbers));
        }
    }
    if graphs.is_empty() {
        return vec![bx];
    }
    if let [(g, _)] = &graphs[..] {
        // (a box that only touches the graph beside it is not of that graph)
        let share = |a: f64, b: f64, c: f64, d: f64| (b.min(d) - a.max(c)).max(0.0) / (b - a).max(1.0);
        let inside = share(g[0], g[2], bx[0], bx[2]) * share(g[1], g[3], bx[1], bx[3]);
        return vec![if inside > 0.2 { join_boxes(bx, grow(whole, 2.0)) } else { bx }];
    }
    let graphs: Vec<[f64; 4]> = graphs.into_iter().map(|(g, _)| g).collect();
    graphs.iter().map(|g| {
        let mut b = grow(*g, 30.0);
        for o in graphs.iter().filter(|o| *o != g) {
            // between two graphs, half the way belongs to each
            if g[3] < o[1] { b[3] = b[3].min((g[3] + o[1]) / 2.0) }
            if o[3] < g[1] { b[1] = b[1].max((g[1] + o[3]) / 2.0) }
            if g[2] < o[0] { b[2] = b[2].min((g[2] + o[0]) / 2.0) }
            if o[2] < g[0] { b[0] = b[0].max((g[0] + o[2]) / 2.0) }
        }
        b
    }).collect()
}

/// The straight level and upright lines that are inside `bx`, not the short ones.
fn rules_in(page: &Page, bx: [f64; 4]) -> Result<Vec<Rule>, String> {
    let mut rules = vec![];
    for o in page.curves.iter().chain(page.lines.iter()).chain(page.rects.iter()) {
        let b = bounds(&o.pts);
        if o.pts.len() >= 2 && meet(b, bx) && o.stroke {
            rules.extend(as_rules(o, b)?);
        }
    }
    Ok(rules)
}

/// The rule a shape is, or the four edges of a black or gray rectangle.
fn as_rules(o: &Shape, b: [f64; 4]) -> Result<Vec<Rule>, String> {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let color = color_name(&o.stroking_color)?;
    let rule = |level: bool, at: f64, from: f64, to: f64| Rule {
        level, at, from, to, color, dashed: dashed(o), width: o.linewidth, ends: if level { ((from, at), (to, at)) } else { ((at, from), (at, to)) },
    };
    if w.max(h) < 9.0 {
        return Ok(vec![]);
    }
    let c = middle(b);
    if o.pts.len() == 2 && (w < 0.5 || h < 0.5) {
        return Ok(vec![if h < 0.5 { rule(true, c.1, b[0], b[2]) } else { rule(false, c.0, b[1], b[3]) }]);
    }
    if o.pts.len() == 4 && w.min(h) >= 1.5 && matches!(color, Some("black" | "gray")) && o.pts.iter().all(|p| (p.0 - b[0]).abs().min((p.0 - b[2]).abs()) < 0.1 && (p.1 - b[1]).abs().min((p.1 - b[3]).abs()) < 0.1) {
        return Ok(vec![rule(true, b[1], b[0], b[2]), rule(true, b[3], b[0], b[2]), rule(false, b[0], b[1], b[3]), rule(false, b[2], b[1], b[3])]);
    }
    Ok(vec![])
}

/// The part of the page this graph covers: its numbers stand beside its axes and grid. Another
/// graph above or beside it on the page is a group of its own.
fn own_region(rules: &[Rule], x_labels: &[W], y_labels: &[W]) -> Option<[f64; 4]> {
    let near = |b: &[f64; 4], l: &[W]| l.iter().filter(|w| within(grow(*b, 22.0), w.centre())).count();
    let boxes = groups(rules);
    let best = *boxes.iter().max_by_key(|b| near(b, x_labels) + near(b, y_labels)).filter(|b| near(b, x_labels) + near(b, y_labels) > 0)?;
    let mut own = best;
    // axes that do not touch: the numbers of the other one stand beside another group
    for labels in [x_labels, y_labels] {
        if near(&best, labels) < 3
            && let Some(b) = boxes.iter().max_by_key(|b| near(b, labels)).filter(|b| near(b, labels) >= 3)
        {
            own = join_boxes(own, *b);
        }
    }
    Some(own)
}

/// Which rules are the grid: lines of one look, as long as each other and nearly as long as the
/// graph, at least three of them, either evenly spaced or one at every number of the axis. A
/// coloured grid must have lines both ways, as three level lines in a colour may be three
/// functions. Fewer than three (a sine between −1 and 1 has two) are the grid only when each
/// number has its line and lines of the same look go the other way.
///
/// `numbers`: where the numbers of the axes stand, along x and along y.
fn grid_rules(rules: &[Rule], own: [f64; 4], zero: P, numbers: [&[f64]; 2]) -> Vec<bool> {
    struct Lines {
        level: bool,
        look: (Name, bool, i64),
        rules: Vec<usize>,
        many: bool,
        at_numbers: bool,
    }
    let look = |r: &Rule| (r.color, r.dashed, (r.width * 20.0).round() as i64);
    let mut families: Vec<Lines> = vec![];
    for level in [true, false] {
        let (whole, axis) = if level { (own[2] - own[0], zero.1) } else { (own[3] - own[1], zero.0) };
        let mut done = vec![false; rules.len()];
        for i in 0..rules.len() {
            let a = &rules[i];
            if done[i] || a.level != level || a.length() < 0.7 * whole {
                continue;
            }
            let same: Vec<usize> = (0..rules.len())
                .filter(|&k| {
                    let r = &rules[k];
                    r.level == level && look(r) == look(a) && (r.from - a.from).abs() < 1.0 && (r.to - a.to).abs() < 1.0
                })
                .collect();
            same.iter().for_each(|&k| done[k] = true);
            let mut places: Vec<f64> = same.iter().map(|&k| rules[k].at).filter(|p| (p - axis).abs() > 1.0).collect();
            places.sort_by(f64::total_cmp);
            places.dedup_by(|p, q| (*p - *q).abs() < 1.0);
            let step = places.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
            let even = places.windows(2).all(|w| { let n = (w[1] - w[0]) / step; (n - n.round()).abs() < 0.08 });
            let near = |a: &[f64], v: f64| a.iter().any(|q| (q - v).abs() < 2.5);
            let along = numbers[level as usize];
            let at_numbers = !places.is_empty() && places.iter().all(|p| near(along, *p)) && along.iter().all(|n| (n - axis).abs() < 2.5 || near(&places, *n));
            families.push(Lines { level, look: look(a), rules: same, many: places.len() >= 3 && (even || at_numbers), at_numbers });
        }
    }
    let mut family = vec![false; rules.len()];
    for f in &families {
        let across = families.iter().any(|o| o.level != f.level && o.look == f.look && o.many);
        let plain = matches!(f.look.0, Some("black" | "gray"));
        if (f.many && (plain || across)) || (f.at_numbers && across) {
            f.rules.iter().for_each(|&k| family[k] = true);
        }
    }
    family
}

/// Which rules are the axes or the edges of the graph: they stand at zero or at an edge and go
/// the whole way, in one piece or in several. Where neither has a line, the axis is the longest one
/// with the numbers beside it (`numbers`: the places of the labels of the x-axis and the y-axis).
fn axis_rules(rules: &[Rule], family: &[bool], own: [f64; 4], zero: P, numbers: [&[W]; 2]) -> Vec<bool> {
    let mut axis = vec![false; rules.len()];
    // the edges: the grid's, or without a grid those of the axes
    let gridded: Vec<[f64; 4]> = rules.iter().zip(family).filter(|(_, f)| **f).map(|(r, _)| r.bbox()).collect();
    let win = gridded.into_iter().reduce(join_boxes).unwrap_or(own);
    for level in [true, false] {
        let (a, b) = if level { (win[0], win[2]) } else { (win[1], win[3]) };
        let places = if level { [zero.1, win[1], win[3]] } else { [zero.0, win[0], win[2]] };
        for place in places {
            let here: Vec<usize> = (0..rules.len()).filter(|&k| !family[k] && !rules[k].dashed && rules[k].level == level && (rules[k].at - place).abs() < 1.0).collect();
            let covers = |ks: &[usize]| {
                let mut parts: Vec<(f64, f64)> = ks.iter().map(|&k| (rules[k].from.max(a), rules[k].to.min(b))).filter(|(f, t)| t > f).collect();
                parts.sort_by(|p, q| p.0.total_cmp(&q.0));
                let (mut total, mut reached) = (0.0, f64::NEG_INFINITY);
                for (f, t) in parts {
                    total += (t - f.max(reached)).max(0.0);
                    reached = f64::max(reached, t);
                }
                total / (b - a).max(1e-9)
            };
            let plain: Vec<usize> = here.iter().copied().filter(|&k| rules[k].plain()).collect();
            let whole: Vec<usize> = plain.iter().copied().filter(|&k| covers(&[k]) >= 0.85).collect();
            if let Some(thin) = whole.iter().map(|&k| rules[k].width).reduce(f64::min) {
                // a shorter line on the axis is seen only when it is thicker or longer dark
                for &k in &plain {
                    axis[k] = whole.contains(&k) || rules[k].width <= thin + 0.25;
                }
            } else if covers(&plain) >= 0.85 {
                plain.iter().for_each(|&k| axis[k] = true);
            } else {
                // a coloured axis, where no other is drawn
                for &k in here.iter().filter(|k| !plain.contains(k)) {
                    axis[k] = covers(&[k]) >= 0.85;
                }
            }
        }
        if !(0..rules.len()).any(|k| axis[k] && rules[k].level == level) {
            let labels = numbers[!level as usize];
            let beside = |r: &Rule| labels.iter().filter(|w| {
                let (cx, cy) = w.centre();
                if level { (w.top - r.at).abs().min((r.at - w.bottom).abs()) < 12.0 && r.from - 4.0 <= cx && cx <= r.to + 4.0 } else { (w.x0 - r.at).abs().min((r.at - w.x1).abs()) < 12.0 && r.from - 4.0 <= cy && cy <= r.to + 4.0 }
            }).count();
            let best = (0..rules.len()).filter(|&k| rules[k].plain() && !rules[k].dashed && rules[k].level == level && beside(&rules[k]) + 1 >= labels.len()).max_by(|&i, &j| rules[i].length().total_cmp(&rules[j].length()));
            if let Some(k) = best {
                axis[k] = true;
            }
        }
    }
    axis
}

/// The marks at the numbers of an axis when they are long: at least three short lines of one
/// length, with their middles on it.
fn long_ticks(rules: &[Rule], axis: &[bool]) -> Vec<bool> {
    let mut tick = vec![false; rules.len()];
    for a in (0..rules.len()).filter(|&k| axis[k]).map(|k| &rules[k]) {
        let across: Vec<usize> = (0..rules.len()).filter(|&k| !axis[k] && rules[k].level != a.level && rules[k].length() < 20.0 && ((rules[k].from + rules[k].to) / 2.0 - a.at).abs() < 1.5).collect();
        for &k in &across {
            let alike = across.iter().filter(|&&o| (rules[o].length() - rules[k].length()).abs() < 0.5 && rules[o].width == rules[k].width).count();
            tick[k] |= alike >= 3;
        }
    }
    tick
}

/// Whether a run of words has parts of another size, or a root: more than its letters in a row.
fn formula(page: &Page, run: &[&Word]) -> bool {
    let (mut least, mut most) = (f64::INFINITY, 0.0f64);
    for c in page.chars.iter().filter(|c| c.upright && !c.text.trim().is_empty() && !matches!(c.text.as_str(), "′" | "'")) {
        let p = ((c.x0 + c.x1) / 2.0, (c.top + c.bottom) / 2.0);
        if run.iter().any(|w| within([w.x0, w.top, w.x1, w.bottom], p)) {
            if matches!(c.text.as_str(), "√" | "∫" | "∑") {
                return true;
            }
            (least, most) = (least.min(c.size), most.max(c.size));
        }
    }
    most > 1.15 * least
}

fn place(p: P) -> String {
    format!("({}, {})", fmt(p.0), fmt(p.1))
}

/// "from x = 0 to 4 and y = 0 to 5", the part of a box that is on the graph.
fn region_words(b: [f64; 4], win: [f64; 4], s: Scale) -> String {
    let (p, q) = (s.graph((b[0].max(win[0]), b[3].min(win[3]))), s.graph((b[2].min(win[2]), b[1].max(win[1]))));
    let c = |v: f64| fmt(super::clean(v));
    format!("from x = {} to {} and y = {} to {}", c(p.0), c(q.0), c(p.1), c(q.1))
}

/// Sorts out the shapes of the page that are inside `bx`.
pub fn sort_out<'a>(page: &'a Page, page_words: &[Word], bx: [f64; 4], x_labels: &[W], y_labels: &[W], words: &[W], s: Scale) -> Result<Parts<'a>, String> {
    let mut out = Parts::default();
    let zero = (-s.bx / s.ax, -s.by / s.ay);
    // a shape reaches as far as it is shown: a curve may go on below its window, hidden there
    let sized = |o: &'a Shape, pts: Vec<P>| {
        let b = bounds(&pts);
        let b = o.clip.map_or(b, |c| [b[0].max(c[0] - 1.0), b[1].max(c[1] - 1.0), b[2].min(c[2] + 1.0), b[3].min(c[3] + 1.0)]);
        (o, pts, b)
    };
    let shown = |b: &[f64; 4]| b[0] <= b[2] && b[1] <= b[3] && meet(*b, bx);
    // (the box around a hidden curve can touch the window where the curve itself does not)
    let seen = |o: &Shape, pts: &[P], b: &[f64; 4]| match o.clip {
        Some(c) if (b[2] - b[0]).max(b[3] - b[1]) < 9.0 => pts.windows(2).any(|w| {
            let n = dist(w[0], w[1]).ceil().max(1.0) as usize;
            (0..=n).map(|i| i as f64 / n as f64).any(|t| within(grow(c, 0.5), (w[0].0 + t * (w[1].0 - w[0].0), w[0].1 + t * (w[1].1 - w[0].1))))
        }),
        _ => true,
    };
    let shapes: Vec<(&Shape, Vec<P>, [f64; 4])> = page.curves.iter().chain(page.lines.iter()).filter(|o| o.pts.len() >= 2)
        .map(|o| sized(o, if o.path.is_empty() { o.pts.clone() } else { o.path.clone() })).filter(|(o, pts, b)| shown(b) && seen(o, pts, b)).collect();
    let rects: Vec<(&Shape, Vec<P>, [f64; 4])> = page.rects.iter().map(|o| sized(o, o.pts.clone())).filter(|(_, _, b)| shown(b)).collect();
    let small = |b: &[f64; 4]| (b[2] - b[0]).max(b[3] - b[1]) < 9.0;
    let thin = |b: &[f64; 4]| (b[2] - b[0]).min(b[3] - b[1]) < 1.5;

    // the straight level and upright lines, with the shape each comes from (and the edges of
    // rectangles: axes can be drawn as a box)
    let mut rules: Vec<Rule> = vec![];
    let mut rule_of = vec![None; shapes.len()];
    for (k, (o, pts, b)) in shapes.iter().enumerate() {
        if o.stroke && pts.len() == 2 {
            let r = as_rules(o, *b)?;
            if !r.is_empty() {
                rule_of[k] = Some(rules.len());
                rules.extend(r);
            }
        }
    }
    for (o, _, b) in rects.iter().filter(|(o, _, _)| o.stroke) {
        rules.extend(as_rules(o, *b)?);
    }
    let own = own_region(&rules, x_labels, y_labels);
    let mine = |b: &[f64; 4]| own.is_none_or(|o| meet(*b, grow(o, 2.0)));
    let region = own.unwrap_or(bx);
    let along = [x_labels.iter().map(|w| w.centre().0).collect::<Vec<_>>(), y_labels.iter().map(|w| w.centre().1).collect::<Vec<_>>()];
    let family = grid_rules(&rules, region, zero, [&along[0], &along[1]]);
    let axis = axis_rules(&rules, &family, region, zero, [x_labels, y_labels]);
    let ticks = long_ticks(&rules, &axis);
    let known: Vec<usize> = (0..rules.len()).filter(|&k| mine(&rules[k].bbox()) && (family[k] || axis[k])).collect();
    // the graph's window: the grid's, or without one the axes'
    let gridded = |level: bool| known.iter().any(|&k| family[k] && rules[k].level == level);
    let win = known.iter().filter(|&&k| !(gridded(true) && gridded(false)) || family[k]).map(|&k| rules[k].bbox()).reduce(join_boxes).unwrap_or(region);

    // Boxes: a list of the curves' names, filled rectangles, square marks.
    let mut bits: Vec<([f64; 4], &str)> = vec![];
    let mut areas: Vec<(&str, [f64; 4])> = vec![];
    let coloured = |o: &Shape| -> Result<bool, String> { Ok(o.fill && rgb(&o.non_stroking_color)?.iter().cloned().fold(f64::MAX, f64::min) < 0.97) };
    let like = |b: &[f64; 4], w: [f64; 4]| (0..4).all(|k| (b[k] - w[k]).abs() < 3.0);
    let around = |b: &[f64; 4]| b[0] <= win[0] + 3.0 && b[1] <= win[1] + 3.0 && b[2] >= win[2] - 3.0 && b[3] >= win[3] - 3.0;
    for (o, _, b) in &rects {
        if !mine(b) || thin(b) {
            continue;
        }
        let filled = coloured(o)?;
        if small(b) {
            if (filled || o.stroke) && within(grow(win, 1.0), middle(*b)) {
                bits.push((*b, "square"));
            }
        } else if around(b) || (!filled && !o.stroke) {
            // the edge of the graph, or a background
            if o.stroke && like(b, win) {
                out.frame.extend([(b[0], b[1]), (b[2], b[3])]);
            }
        } else if !filled && words.iter().any(|w| within(*b, w.centre()) && w.text.chars().any(char::is_alphabetic)) {
            out.word_boxes.push(*b);
        } else {
            areas.push((if filled { "filled rectangle" } else { "rectangle" }, *b));
        }
    }
    let boxed = |b: &[f64; 4]| out.word_boxes.iter().any(|w| { let w = grow(*w, 1.0); w[0] <= b[0] && w[1] <= b[1] && b[2] <= w[2] && b[3] <= w[3] });

    // Lines and curves.
    let mut tips: Vec<P> = rules.iter().flat_map(|r| [r.ends.0, r.ends.1]).collect();
    let mut drawn: Vec<(Name, bool, usize)> = vec![];
    let mut loose: Vec<(Vec<P>, [f64; 4], bool, bool)> = vec![];
    for (k, (o, pts, b)) in shapes.iter().enumerate() {
        if !mine(b) || boxed(b) {
            continue;
        }
        let name = color_name(&o.stroking_color)?;
        let filled = coloured(o)?;
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if small(b) && round_shape(pts) {
            out.dots.push((o, pts.clone()));
            continue;
        }
        if small(b) {
            let c = if o.fill && !matches!(color_name(&o.non_stroking_color)?, None | Some("gray")) { color_name(&o.non_stroking_color)? } else { name };
            let straight = pts.len() == 2 && (w < 0.5 || h < 0.5);
            // a tick stands across an axis or an edge of the graph
            let tick = straight && known.iter().filter(|&&k| axis[k]).map(|&k| &rules[k]).filter(|r| r.level == (h > w)).any(|r| {
                let (lo, hi) = if r.level { (b[1], b[3]) } else { (b[0], b[2]) };
                lo - 3.0 <= r.at && r.at <= hi + 3.0
            });
            if o.fill || pts.len() >= 3 {
                out.arrows.push((c, pts.clone()));
            }
            // the bar of a root or of a fraction in a printed label
            let bar = straight && w > h && page_words.iter().any(|t| t.x0 - 2.0 <= b[0] && b[2] <= t.x1 + 2.0 && t.top - 3.0 <= b[1] && b[3] <= t.bottom + 3.0);
            if (o.stroke || filled) && !bar {
                loose.push((pts.clone(), *b, o.fill, tick));
            }
            continue;
        }
        if filled && !(w < 1.5 || h < 1.5) && !around(b) {
            areas.push(("shaded area", *b));
        }
        if !o.stroke {
            continue;
        }
        tips.extend([pts[0], *pts.last().unwrap()]);
        if let Some(n) = rule_of[k] {
            if family[n] || axis[n] {
                out.frame.extend(pts.iter().copied());
                if family[n] {
                    out.grid.extend(pts.iter().copied());
                }
                continue;
            }
            if ticks[n] {
                continue;
            }
        }
        // (a level or upright gray line that is no grid line is an asymptote or a part of the graph;
        // a gray curve is only named)
        if name == Some("gray") && rule_of[k].is_none() {
            let kind = if pts.len() == 2 { "line" } else { "curve" };
            let c = |p: P| { let g = s.graph(p); place((super::clean(g.0), super::clean(g.1))) };
            out.left_out.push(format!("a {}gray {kind} from {} to {}", if dashed(o) { "dashed " } else { "" }, c(pts[0]), c(*pts.last().unwrap())));
            continue;
        }
        drawn.push((name, dashed(o), k));
        out.strokes.push((name, dashed(o), pts.clone()));
    }
    if out.frame.is_empty() {
        // no axis goes the whole way: every black or gray line belongs to the graph
        out.frame = rules.iter().filter(|r| r.plain() && mine(&r.bbox())).flat_map(|r| [r.ends.0, r.ends.1]).collect();
    }

    // A curve that is shown outside the axes and the grid is read as far as their edge.
    let frame = grow(if out.frame.is_empty() { bx } else { bounds(&out.frame) }, 1.0);
    for (name, dash, k) in drawn {
        let (o, pts, _) = &shapes[k];
        let mut outside = [0.0; 4];
        for w in pts.windows(2) {
            let l = dist(w[0], w[1]);
            let n = (l / 2.0).ceil().max(1.0) as usize;
            for i in 0..n {
                let t = (i as f64 + 0.5) / n as f64;
                let p = (w[0].0 + t * (w[1].0 - w[0].0), w[0].1 + t * (w[1].1 - w[0].1));
                if o.clip.is_none_or(|c| within(c, p)) {
                    let side = [p.0 < frame[0], p.0 > frame[2], p.1 < frame[1], p.1 > frame[3]];
                    (0..4).filter(|&s| side[s]).for_each(|s| outside[s] += l / n as f64);
                }
            }
        }
        let sides: Vec<&str> = ["left", "right", "top", "bottom"].into_iter().zip(outside).filter(|(_, l)| *l > 6.0).map(|(s, _)| s).collect();
        if !sides.is_empty() {
            let kind = if pts.len() == 2 { "line" } else { "curve" };
            out.left_out.push(format!("the part of the {}{} {kind} beyond the {} of the graph", if dash { "dashed " } else { "" }, name.unwrap_or(""), sides.join(" and ")));
        }
    }

    // Small shapes that are not dots, ticks or the tips of arrows: marks, told once for each place.
    for (pts, b, fill, tick) in &loose {
        let tip = pts.len() >= 3 && pts.iter().any(|q| tips.iter().any(|t| dist(*q, *t) < 5.0));
        let on_dot = out.dots.iter().any(|(_, d)| { let d = bounds(d); within(grow(d, 1.5), middle(*b)) });
        if tip || on_dot || !within(grow(win, 1.0), middle(*b)) {
            continue;
        }
        bits.push((*b, if *tick { "tick" } else if pts.len() == 2 { "stroke" } else if *fill { "filled" } else { "small shape" }));
    }
    let mut marks: Vec<([f64; 4], Vec<&str>)> = vec![];
    for (b, what) in bits {
        match marks.iter_mut().find(|(m, _)| dist(middle(*m), middle(b)) < 3.0) {
            Some(m) => { m.0 = join_boxes(m.0, b); m.1.push(what) }
            None => marks.push((b, vec![what])),
        }
    }
    // (a plus on an axis is a tick and another line)
    marks.retain(|(_, what)| what.iter().any(|w| *w != "tick"));
    marks.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    for (b, what) in &marks {
        let strokes = what.iter().filter(|w| matches!(**w, "stroke" | "tick")).count();
        let kind = if what.contains(&"square") { "square mark" } else if strokes >= 2 { "cross" } else if strokes == 1 { "short line" } else { "small mark" };
        let g = s.graph(middle(*b));
        out.left_out.push(format!("a {kind} at {}", place((super::clean(g.0), super::clean(g.1)))));
    }
    areas.retain(|(_, b)| b[2].min(win[2]) - b[0].max(win[0]) > 1.0 && b[3].min(win[3]) - b[1].max(win[1]) > 1.0);
    for (what, b) in &areas {
        out.left_out.push(format!("a {what} {}", region_words(*b, win, s)));
    }
    Ok(out)
}

/// The words of the graph: what of the page's text it covers, and the words the reading does not
/// use. A run of words is the graph's own when it stands (partly) on it, or names a curve. Other
/// text near the graph, such as the question above it, stays the page's text.
///
/// `tight`: the axes, the grid and their numbers. `used`: the places of the names the reading uses.
/// Words are given as they are printed, but a formula with raised or lowered parts only by its
/// place: without them it would be another formula.
pub fn own_words(page: &Page, page_words: &[Word], prose: &[[f64; 4]], tight: [f64; 4], boxes: &[[f64; 4]], used: &[P], s: Scale) -> (Vec<String>, Vec<[f64; 4]>) {
    let bbox = |w: &Word| [w.x0, w.top, w.x1, w.bottom];
    let centre = |w: &Word| middle(bbox(w));
    let mut ws: Vec<&Word> = page_words.iter().filter(|w| meet(bbox(w), grow(tight, 80.0))).collect();
    ws.sort_by(|a, b| a.bottom.total_cmp(&b.bottom).then(a.x0.total_cmp(&b.x0)));
    let mut runs: Vec<Vec<&Word>> = vec![];
    for w in ws {
        // the run this word goes on with: on the same line, and close
        let joins = |r: &Vec<&Word>| r.iter().any(|o| {
            let tall = (o.bottom - o.top).max(w.bottom - w.top);
            (centre(o).1 - centre(w).1).abs() < 0.6 * tall && (w.x0 - o.x1).max(o.x0 - w.x1) < 0.6 * tall
        });
        match runs.iter_mut().rev().find(|r| joins(r)) {
            Some(r) => r.push(w),
            None => runs.push(vec![w]),
        }
    }
    // (box, words, whether it is a formula)
    let mut found: Vec<([f64; 4], String, bool)> = vec![];
    let (mut listed, mut covers) = (vec![], vec![tight]);
    for mut run in runs {
        run.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        if run.iter().any(|w| prose.iter().any(|b| within(*b, centre(w)))) {
            continue;
        }
        let text = run.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        let on = run.iter().any(|w| within(tight, centre(w)));
        let names = run.iter().any(|w| used.iter().any(|u| within(grow(bbox(w), 1.0), *u)));
        // (the numbers of the axes say nothing new; "(2, 5)" beside a dot does)
        let words = text.chars().any(|c| !(c.is_ascii_digit() || c.is_whitespace() || "-−–.,/".contains(c)));
        // a number or a letter just outside: a number of an axis, or its name
        let beside = (!words || text.chars().count() == 1) && run.iter().any(|w| within(grow(tight, 16.0), centre(w)));
        if !on && !names && !beside {
            continue;
        }
        covers.extend(run.iter().map(|w| grow(bbox(w), 0.5)));
        if names || !words || text == "x" || text == "y" {
            continue;
        }
        match boxes.iter().position(|b| within(*b, centre(run[0]))) {
            Some(k) => listed.push((k, text)),
            None => found.push((run.iter().map(|w| bbox(w)).reduce(join_boxes).unwrap(), text, formula(page, &run))),
        }
    }
    // a root or a fraction parts its label: "(2," the root and "4)" are one formula
    let mut pieces: Vec<([f64; 4], String, bool)> = vec![];
    for (b, text, f) in found {
        let beside = |a: &([f64; 4], String, bool)| (a.2 || f) && meet([a.0[0] - 7.0, a.0[1] - 4.0, a.0[2] + 7.0, a.0[3] + 4.0], b);
        let (near, mut rest): (Vec<_>, Vec<_>) = pieces.into_iter().partition(beside);
        rest.push(near.into_iter().fold((b, text, f), |x, y| (join_boxes(x.0, y.0), x.1 + " " + &y.1, true)));
        pieces = rest;
    }
    let mut out: Vec<String> = pieces.into_iter().map(|(b, text, f)| {
        if f {
            let g = s.graph(middle(b));
            return format!("a formula at {}", place((super::clean(g.0), super::clean(g.1))));
        }
        let kind = if text.chars().count() == 1 { "letter" } else if text.contains(' ') { "words" } else { "word" };
        format!("the {kind} \u{201c}{text}\u{201d}")
    }).collect();
    for k in 0..boxes.len() {
        let names: Vec<String> = listed.iter().filter(|(b, _)| *b == k).map(|(_, t): &(usize, String)| t.clone()).collect();
        if !names.is_empty() {
            out.push(format!("a box with the words \u{201c}{}\u{201d}", names.join(", ")));
        }
    }
    (out, covers)
}
