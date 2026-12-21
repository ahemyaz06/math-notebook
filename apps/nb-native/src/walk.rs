//! A graph in words, from left to right: the curve is followed as the eye follows it, one part for
//! each stretch that goes one way. Example, y = x^2 - 4 from minus 5 to 5:
//!   starts at the left edge, goes down across the x-axis at x = minus 2 to a valley at 0, minus 4,
//!   on the y-axis; goes up across the x-axis at x = 2 to the right edge
//!
//! How: the points of interest (graph.rs landmarks) that end a stretch (a turn, a corner, a hole, an
//! asymptote, an end) cut the window into stretches. In a stretch the curve only goes up, only goes
//! down or stays level, so comparing its two ends tells which; the axis crossings inside it are said
//! on the way.
//!
//! Speed: 801 heights are worked out to find where the curve is not defined, about as long as
//! drawing it (a few hundredths of a millisecond). Finding the points of interest takes longer.

use crate::graph::{Function, Kind, Landmark, runs_off, say};

/// More stretches than this and the rest are told in one part (sin(20x) has 65).
const MANY: usize = 12;
const PLACES: usize = 800;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Up,
    Down,
    Level,
}

/// What is known about one place where a stretch may begin or end.
struct Stop<'a> {
    x: f64,
    marks: Vec<&'a Landmark>,
}
impl Stop<'_> {
    fn has(&self, k: Kind) -> bool {
        self.marks.iter().any(|m| m.kind == k)
    }
    /// The words of the dots and ends here, which are said as they are. A dot at an end is not said
    /// as well: "starts at 0, 1, not including that point" is its open dot.
    fn said(&self, left: Option<f64>) -> Vec<String> {
        let ends = self.has(Kind::End);
        let mut dots: Vec<&&Landmark> = self.marks.iter().filter(|m| matches!(m.kind, Kind::Hole | Kind::Dot | Kind::Jump) && m.words.is_some()).collect();
        let end_at = |m: &Landmark| ends && self.marks.iter().any(|e| e.kind == Kind::End && (e.y - m.y).abs() < 1e-6 * (1.0 + m.y.abs()));
        dots.retain(|m| !end_at(m));
        // at a jump, the side the curve comes from is said first
        if let Some(l) = left {
            dots.sort_by(|a, b| (a.y - l).abs().total_cmp(&(b.y - l).abs()));
        }
        let mut out: Vec<String> = self.marks.iter().filter(|m| m.kind == Kind::End).filter_map(|m| m.words.clone()).collect();
        out.extend(dots.iter().filter_map(|m| m.words.clone()));
        out
    }
}

fn join(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// The parts of the description. `marks`: the points of interest in x0..x1, in order.
pub fn walk(f: &Function, x0: f64, x1: f64, marks: &[Landmark]) -> Vec<String> {
    let width = x1 - x0;
    let same = |a: f64, b: f64| (a - b).abs() < 1e-5 * width;
    let is_stop = |k: Kind| matches!(k, Kind::Peak | Kind::Valley | Kind::Asymptote | Kind::Hole | Kind::Corner | Kind::End | Kind::Jump | Kind::Dot);
    let mut at: Vec<f64> = vec![x0, x1];
    at.extend(marks.iter().filter(|m| is_stop(m.kind)).map(|m| m.x));
    // where the curve begins or stops being defined, or jumps, with no point of interest there
    let xs: Vec<f64> = (0..=PLACES).map(|i| x0 + width * i as f64 / PLACES as f64).collect();
    let ys: Vec<f64> = xs.iter().map(|&x| f.y(x)).collect();
    let finite = || ys.iter().copied().filter(|y| y.is_finite());
    let scale = finite().fold(0f64, |a, y| a.max(y.abs())).max(1e-12);
    // Waves closer together than the places looked at (sin(1000x)): between two places the curve is
    // often somewhere else. Their peaks cannot be counted, so they are not.
    let (low, high) = finite().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), y| (l.min(y), h.max(y)));
    let astray = (0..PLACES).step_by(8).filter(|&i| {
        // (not exactly half-way: sin(1000x) is nearly the same again there)
        let m = f.y(xs[i] + 0.382 * (xs[i + 1] - xs[i]));
        (m - (0.618 * ys[i] + 0.382 * ys[i + 1])).abs() > 0.2 * (high - low)
    });
    if high - low > 1e-9 * scale && astray.count() > PLACES / 8 / 4 {
        return vec![format!("goes up and down between y = {} and {}, in waves too close together to count; a narrower window shows them one by one", say(low), say(high))];
    }
    let known: Vec<f64> = at.clone();
    for i in 0..PLACES {
        let (mut a, mut b) = (xs[i], xs[i + 1]);
        // (a height too large for the computer, as e^(1/x) beside 0, is still part of the curve)
        let (fa, fb) = (!ys[i].is_nan(), !ys[i + 1].is_nan());
        if known.iter().any(|&k| k > a - 1e-9 && k < b + 1e-9 && k != x0 && k != x1) {
            continue;
        }
        if fa != fb {
            for _ in 0..60 {
                let m = (a + b) / 2.0;
                if f.y(m).is_nan() != fa { a = m } else { b = m }
            }
            // (2 rather than 1.9999999999; but 2/3 as it is, as 0.666667 is past the end)
            let edge = (a * 1e6).round() / 1e6;
            at.push(if (edge - a).abs() < 1e-10 { edge } else if fa { a } else { b });
        } else if ys[i].is_finite() && (ys[i + 1] - ys[i]).abs() > 0.05 * scale.min(1e3) {
            // a jump stays as big however near its two sides are looked at; a steep curve's does not
            let whole = (ys[i + 1] - ys[i]).abs();
            for _ in 0..45 {
                let m = (a + b) / 2.0;
                let (ya, ym, yb) = (f.y(a), f.y(m), f.y(b));
                if !ym.is_finite() || (ym - ya).abs() > (yb - ym).abs() { b = m } else { a = m }
            }
            if (f.y(b) - f.y(a)).abs() > 0.5 * whole {
                at.push((a * 1e6).round() / 1e6);
            }
        }
    }
    at.sort_by(f64::total_cmp);
    at.dedup_by(|b, a| same(*a, *b));
    let stops: Vec<Stop> = at.iter().map(|&x| Stop { x, marks: marks.iter().filter(|m| same(m.x, x)).collect() }).collect();

    // The curve beside a place: does it run off there, and to which height does it come?
    // (at the edge of the window e^x may only be too large to compute: not an asymptote there)
    let off = |x: f64, dir: f64| {
        let edge = x == x0 || x == x1;
        if edge && !marks.iter().any(|m| m.kind == Kind::Asymptote && same(m.x, x)) { 0 } else { runs_off(f, x, dir) }
    };
    // (the height, and whether the place itself is on the curve: the curve comes nearer to it, also
    // where it is as steep as sqrt(x) at 0)
    let height = |x: f64, dir: f64| -> (f64, bool) {
        let here = f.y(x);
        let beside = |d: f64| f.y(x + dir * d * (1.0 + x.abs()));
        let (far, side) = (beside(1e-6), beside(1e-7));
        let on = here.is_finite() && (!side.is_finite() || (here - side).abs() < 1e-6 * (1.0 + here.abs()) || (here - side).abs() < 0.9 * (here - far).abs());
        if on { (here, true) } else { (side, false) }
    };
    let tidy = |y: f64| if y.abs() < 1e-5 * scale.min(1.0) { 0.0 } else { y };
    let left_out = |on: bool| if on { "" } else { ", not including that point" };
    let axes = |s: &Stop, y: f64| match (y == 0.0, s.x == 0.0) {
        (true, true) => ", the origin",
        (true, false) => ", on the x-axis",
        (false, true) => ", on the y-axis",
        _ => "",
    };
    // at the edge of the window the curve may be on an axis as well (from 0 to 6: the y-axis)
    let at_edge = |s: &Stop| {
        let y = if s.has(Kind::Crosses) || s.has(Kind::Touches) { 0.0 } else { f.y(s.x) };
        let along = [-1e-3, 1e-3].iter().any(|d| f.y(s.x + d * width) == 0.0); // y = 0: said on its own
        if !along && (s.has(Kind::YAxis) || y == 0.0) { format!(" at {}, {}{}", say(s.x), say(y), axes(s, y)) } else { String::new() }
    };
    let drawn = |i: usize| i + 1 < stops.len() && !f.y((stops[i].x + stops[i + 1].x) / 2.0).is_nan();

    let mut out: Vec<String> = Vec::new();
    let mut stretches: Vec<usize> = Vec::new(); // where in `out` each stretch is
    let mut now: Option<(String, Way)> = None; // the stretch being told, without its end
    for (i, s) in stops.iter().enumerate() {
        let goes_on = drawn(i);
        let came = now.is_some();
        let said = s.said(now.is_some().then(|| height(s.x, -1.0).0));
        let mut before: Option<Way> = None; // the way it came, when it goes on without a break
        let mut named = false; // the asymptote here is said already
        let mut turn_too = None;

        // 1. the end of the stretch that comes here
        if let Some((mut words, way)) = now.take() {
            let (l, on) = height(s.x, -1.0);
            let joins = goes_on && said.is_empty() && s.has(Kind::Hole) || goes_on && (l - height(s.x, 1.0).0).abs() < 1e-3 * (1.0 + l.abs());
            let turn = s.marks.iter().find(|m| matches!(m.kind, Kind::Peak | Kind::Valley));
            let point = s.marks.iter().find(|m| matches!(m.kind, Kind::Corner | Kind::Hole));
            if joins {
                before = Some(way);
            }
            if s.has(Kind::Asymptote) && s.x < x1 || off(s.x, -1.0) != 0 && s.x < x1 {
                before = None;
                named = true;
                words += &if off(s.x, -1.0) != 0 {
                    // "comes up from the bottom across the x-axis at x = 0 and on up without end"
                    let on = match (words.contains(" from the "), way) {
                        (true, Way::Up) => " and on up",
                        (true, Way::Down) => " and on down",
                        _ if words.contains(" across ") => ",",
                        _ => "",
                    };
                    format!("{on} without end, beside the vertical asymptote at x = {}", say(s.x))
                } else {
                    format!(" to {}, {}, at the vertical asymptote at x = {}", say(s.x), say(tidy(l)), say(s.x))
                };
            } else if goes_on && !said.is_empty() {
                words += &format!(" to x = {}", say(s.x));
            } else if s.has(Kind::End) {
                // ("the curve ends at 2, 4" follows)
            } else if let Some(t) = turn {
                let sharp = if s.has(Kind::Corner) { "sharp " } else { "" };
                let axis = if s.has(Kind::Touches) && !s.has(Kind::YAxis) { ", touching the x-axis" } else { axes(s, t.y) };
                words += &format!(" to a {sharp}{} at {}, {}{axis}", t.kind.words(), say(t.x), say(t.y));
            } else if let Some(m) = point {
                words += &format!(" to a {} at {}, {}{}", m.kind.words(), say(m.x), say(m.y), axes(s, m.y));
            } else if s.x == x1 {
                words += &format!(" to the right edge{}", at_edge(s));
            } else if goes_on && off(s.x, 1.0) == 0 {
                words += &format!(" to x = {}, where it jumps from {} to {}", say(s.x), say(tidy(l)), say(tidy(f.y(s.x + 1e-6 * (1.0 + s.x.abs())))));
                before = Some(way);
            } else {
                before = None;
                words += &format!(" to {}, {}{}, where it ends{}", say(s.x), say(tidy(l)), axes(s, tidy(l)), left_out(on));
            }
            stretches.push(out.len());
            out.push(words);
            if !said.is_empty() {
                turn_too = turn.map(|t| format!("{} at {}, {}", t.kind.words(), say(t.x), say(t.y)));
            }
        }

        // 2. dots, and the ends that have words of their own
        // (dots alone do not say that the curve starts or ends there)
        let told = !said.is_empty() && (came || s.has(Kind::End));
        out.extend(said);
        out.extend(turn_too);

        // 3. the beginning of the stretch that goes on from here
        if !goes_on {
            // sqrt(x^2 - 4x) from 0 to 6 has the point 0, 0 at the edge, then nothing up to 4
            if !came && (s.x == x0 || s.x == x1) && f.y(s.x).is_finite() && s.marks.iter().all(|m| m.words.is_none()) {
                let y = tidy(f.y(s.x));
                out.push(format!("only a point at the {} edge, {}, {}{}", if s.x == x0 { "left" } else { "right" }, say(s.x), say(y), axes(s, y)));
            }
            continue;
        }
        let b = &stops[i + 1];
        let room = b.x - s.x;
        // (farther from a hole, where rounding spoils the heights beside it)
        let aside = |s: &Stop| room * if s.has(Kind::Hole) { 1e-2 } else { 1e-4 };
        let (ya, yb) = (f.y(s.x + aside(s)), f.y(b.x - aside(b)));
        // (a derivative worked out in small steps is not exactly level where it should be)
        let rough = if f.order == 2 { 1e-5 } else { 1e-8 };
        let way = if ya.is_finite() && yb.is_finite() && (yb - ya).abs() <= 1e-6 * ya.abs().max(yb.abs()) + rough { Way::Level } else if yb > ya { Way::Up } else { Way::Down };
        // (beside a turn the curve goes up or down, however little)
        let turns = |s: &Stop, k: Kind| s.has(k) && s.marks.iter().all(|m| m.words.is_none());
        let way = if way != Way::Level {
            way
        } else if turns(b, Kind::Peak) || turns(s, Kind::Valley) {
            Way::Up
        } else if turns(b, Kind::Valley) || turns(s, Kind::Peak) {
            Way::Down
        } else {
            way
        };
        let from = off(s.x, 1.0);
        let lead = if before.is_some() || told && from == 0 {
            String::new()
        } else if from != 0 {
            let from = if from > 0 { "comes down from the top" } else { "comes up from the bottom" };
            if named { format!("on its other side {from}") } else { format!("{from} beside the vertical asymptote at x = {}", say(s.x)) }
        } else if s.x == x0 && !f.y(x0).is_nan() {
            format!("starts at the left edge{}, ", at_edge(s))
        } else {
            let (y, on) = height(s.x, 1.0);
            // (1 / ln x comes to 0 at 0 so slowly that no height can be told)
            let settled = on || (y - f.y(s.x + 1e-6 * (1.0 + s.x.abs()))).abs() < 3e-3 * (1.0 + y.abs());
            if !settled { format!("starts {}beside x = {}, ", if stretches.is_empty() { "" } else { "again " }, say(s.x)) } else { format!("starts {}at {}, {}{}{}, ", if stretches.is_empty() { "" } else { "again " }, say(s.x), say(tidy(y)), axes(s, tidy(y)), left_out(on)) }
        };
        let goes = if before == Some(way) { "goes on" } else { "goes" };
        let mut words = match way {
            _ if from != 0 && before.is_none() => lead,
            Way::Level if tidy(f.y((s.x + b.x) / 2.0)) == 0.0 => format!("{lead}runs level along the x-axis"),
            Way::Level => format!("{lead}runs level at y = {}", say(tidy(f.y((s.x + b.x) / 2.0)))),
            Way::Up => format!("{lead}{goes} up"),
            Way::Down => format!("{lead}{goes} down"),
        };
        // the axes it crosses on the way
        let inside: Vec<&Landmark> = marks.iter().filter(|m| m.x > s.x && m.x < b.x && !same(m.x, s.x) && !same(m.x, b.x)).collect();
        let origin = inside.iter().any(|m| m.kind == Kind::YAxis && m.y == 0.0);
        let mut across: Vec<String> = Vec::new();
        for m in &inside {
            match m.kind {
                Kind::Crosses | Kind::Touches | Kind::YAxis if way == Way::Level && m.y == 0.0 => {}
                Kind::Crosses if origin && m.x == 0.0 => {}
                Kind::Crosses => across.push(format!("the x-axis at x = {}", say(m.x))),
                Kind::Touches => across.push(format!("the x-axis, only touching it, at x = {}", say(m.x))),
                Kind::YAxis if origin => across.push("both axes at the origin".into()),
                Kind::YAxis if way == Way::Level => across.push("the y-axis".into()),
                Kind::YAxis => across.push(format!("the y-axis at y = {}", say(m.y))),
                _ => {}
            }
        }
        if !across.is_empty() {
            words += if from != 0 && before.is_none() && !named { ", then" } else { "" };
            words += &format!(" across {}", join(&across));
        }
        now = Some((words, way));
    }

    if stretches.len() > MANY {
        let turns: Vec<&Landmark> = marks.iter().filter(|m| matches!(m.kind, Kind::Peak | Kind::Valley)).collect();
        let count = |k: Kind, one: &str, many: &str| match marks.iter().filter(|m| m.kind == k).count() {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {many}")),
        };
        let all: Vec<String> =
            [count(Kind::Peak, "peak", "peaks"), count(Kind::Valley, "valley", "valleys"), count(Kind::Asymptote, "vertical asymptote", "vertical asymptotes"), count(Kind::Corner, "sharp corner", "sharp corners")]
                .into_iter()
                .flatten()
                .collect();
        out.truncate(stretches[4]);
        // Waves that get closer together without end (sin(1/x) beside 0): looked at ten times as
        // closely, there are more of them.
        let fine: Vec<f64> = (0..=PLACES * 10).map(|i| f.y(x0 + width * i as f64 / (PLACES * 10) as f64)).collect();
        let seen = fine.windows(3).filter(|w| w[1] > w[0] && w[1] > w[2] || w[1] < w[0] && w[1] < w[2]).count();
        let more = if seen > turns.len() + 2 * marks.iter().filter(|m| m.kind == Kind::Asymptote).count() + 2 { "more than " } else { "" };
        let low = turns.iter().map(|m| m.y).fold(f64::INFINITY, f64::min);
        let high = turns.iter().map(|m| m.y).fold(f64::NEG_INFINITY, f64::max);
        let between = if low < high { format!(", with its turns from y = {} to {}", say(low), say(high)) } else { String::new() };
        out.push(format!("and so on to the right edge{}{between}", if all.is_empty() { String::new() } else { format!(", {more}{} in all", join(&all)) }));
    }
    out
}

/// The points of interest in order, for a student copy that keeps some back: which way the curve
/// goes is not told, as that would give away where a hidden turn is. Axis crossings side by side
/// are said together.
pub fn in_order(marks: &[Landmark]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<Kind> = None;
    for m in marks.iter().filter(|m| m.kind != Kind::Inflection) {
        let words = match (&m.words, m.kind) {
            (Some(w), _) => w.clone(),
            (None, k @ (Kind::Crosses | Kind::Touches)) if last == Some(k) => {
                let before = out.last_mut().unwrap();
                *before += &format!(", {}", say(m.x));
                continue;
            }
            (None, Kind::Crosses | Kind::Touches | Kind::Asymptote) => format!("{} at x = {}", m.kind.words(), say(m.x)),
            (None, Kind::YAxis) => format!("crosses the y-axis at y = {}", say(m.y)),
            (None, k) => format!("{} at {}, {}", k.words(), say(m.x), say(m.y)),
        };
        last = m.words.is_none().then_some(m.kind);
        if !out.contains(&words) {
            out.push(words);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::graph::{describe, describe_hiding, make_graph, base_of};

    fn words(latex: &str) -> String {
        let rec = make_graph(&[latex.into()], 0).unwrap();
        describe(&base_of(&rec).0[0], -5.0, 5.0).join("; ")
    }

    /// Each worked out by hand: where it turns, crosses, starts and runs off.
    #[test]
    fn the_curve_is_told_from_left_to_right() {
        for (latex, want) in [
            ("y = x^{2} - 4", "starts at the left edge, goes down across the x-axis at x = minus 2 to a valley at 0, minus 4, on the y-axis; goes up across the x-axis at x = 2 to the right edge"),
            // turns where 3x^2 - 3 = 0; crosses at 0 and at the square roots of 3
            ("y = x^{3} - 3x", "starts at the left edge, goes up across the x-axis at x = minus 1.73 to a peak at minus 1, 2; goes down across both axes at the origin to a valley at 1, minus 2; goes up across the x-axis at x = 1.73 to the right edge"),
            ("y = \\frac{1}{x}", "starts at the left edge, goes down without end, beside the vertical asymptote at x = 0; on its other side comes down from the top to the right edge; horizontal asymptote y = 0 on both sides"),
            ("y = \\ln(x)", "comes up from the bottom beside the vertical asymptote at x = 0, then across the x-axis at x = 1 to the right edge"),
            ("y = \\sqrt{x + 2}", "starts at minus 2, 0, on the x-axis, goes up across the y-axis at y = 1.41 to the right edge"),
            ("y = \\sqrt{x^{2} - 4}", "starts at the left edge, goes down to minus 2, 0, on the x-axis, where it ends; starts again at 2, 0, on the x-axis, goes up to the right edge"),
            ("y = |x - 1|", "starts at the left edge, goes down across the y-axis at y = 1 to a sharp valley at 1, 0, touching the x-axis; goes up to the right edge"),
            ("y = \\frac{x^{2} - 4}{x - 2}", "starts at the left edge, goes up across the x-axis at x = minus 2 and the y-axis at y = 2 to a hole at 2, 4; goes on up to the right edge"),
            ("y = 3", "starts at the left edge, runs level at y = 3 across the y-axis to the right edge"),
            // the slope is ln x + 1: 0 at x = 1/e = 0.37, where the height is -1/e
            ("y = x\\ln(x)", "starts at 0, 0, the origin, not including that point, goes down to a valley at 0.37, minus 0.37; goes up across the x-axis at x = 1 to the right edge"),
            ("y = e^{\\frac{1}{x}}", "starts at the left edge, goes down to 0, 0, at the vertical asymptote at x = 0; on its other side comes down from the top to the right edge; horizontal asymptote y = 1 on both sides"),
            (
                "f(x) = \\begin{cases} x^{2} & x < 0 \\\\ x + 1 & x \\ge 0 \\end{cases}",
                "starts at the left edge, goes down to x = 0; jump at x = 0: open dot at 0, 0; jump at x = 0: solid dot at 0, 1; goes up to the right edge",
            ),
            // found by trying thousands of random functions
            ("y = \\tan^{-1}(x)", "horizontal asymptote y = minus 1.57 as x goes to minus infinity; starts at the left edge, goes up across both axes at the origin to the right edge; horizontal asymptote y = 1.57 as x goes to infinity"),
            ("y = \\ln(-3x + 2)", "starts at the left edge, goes down across the y-axis at y = 0.69 and the x-axis at x = 0.33, without end, beside the vertical asymptote at x = 0.67"),
            ("y = e^{4x - 5} - 5", "horizontal asymptote y = minus 5 as x goes to minus infinity; starts at the left edge, goes up across the y-axis at y = minus 4.99 and the x-axis at x = 1.65 to the right edge"),
            ("y = (x - 1)^{10}", "starts at the left edge, goes down across the y-axis at y = 1 to a valley at 1, 0, touching the x-axis; goes up to the right edge"),
            ("y = x^{20} - 1", "starts at the left edge, goes down across the x-axis at x = minus 1 to a valley at 0, minus 1, on the y-axis; goes up across the x-axis at x = 1 to the right edge"),
            ("y = |x - 1| + |x + 1|", "starts at the left edge, goes down to a sharp corner at minus 1, 2; runs level at y = 2 across the y-axis to a sharp corner at 1, 2; goes up to the right edge"),
            ("y = \\frac{-4}{x^{2} - 2x + 1}", "starts at the left edge, goes down across the y-axis at y = minus 4, without end, beside the vertical asymptote at x = 1; on its other side comes up from the bottom to the right edge; horizontal asymptote y = 0 on both sides"),
            ("y = 0", "starts at the left edge, runs level along the x-axis to the right edge"),
            ("y = \\sqrt{-x^{2}}", "is only the point 0, 0"),
            ("y = \\begin{cases} x^{2} & 0 < x < 2 \\end{cases}", "the curve starts at 0, 0, not including that point; goes up; the curve ends at 2, 4, not including that point"),
        ] {
            assert_eq!(words(latex), want, "{latex}");
        }
    }

    /// 20x turns through 100 radians each side of 0: 200 / (2 pi) = 31.8 waves, 32 peaks.
    #[test]
    fn a_curve_with_many_waves_is_told_shortly() {
        let w = words("y = \\sin(20x)");
        assert!(w.ends_with("and so on to the right edge, 32 peaks and 32 valleys in all, with its turns from y = minus 1 to 1"), "{w}");
        assert!(w.len() < 600, "{}", w.len());
    }

    /// sin(1000x) has 1592 waves here and is looked at in 801 places.
    #[test]
    fn waves_too_close_to_count_are_not_counted() {
        assert!(words("y = \\sin(1000x)").starts_with("goes up and down between y = minus 1 and 1, in waves too close together"));
        assert!(words("y = \\sin(\\frac{1}{x})").contains("more than "));
    }

    /// What lies on the edge of the window is said: the y-axis for a graph from 0 on.
    #[test]
    fn the_edges_and_places_close_together() {
        let words = |latex: &str, a: f64, b: f64| describe(&base_of(&make_graph(&[latex.into()], 0).unwrap()).0[0], a, b).join("; ");
        assert_eq!(words("y = x^{2} + 5", 0.0, 6.0), "starts at the left edge at 0, 5, on the y-axis, goes up to the right edge");
        assert_eq!(words("y = x^{2} - 4", -2.0, 2.0), "starts at the left edge at minus 2, 0, on the x-axis, goes down to a valley at 0, minus 4, on the y-axis; goes up to the right edge at 2, 0, on the x-axis");
        assert_eq!(words("y = e^{x}", 0.0, 1000.0), "horizontal asymptote y = 0 as x goes to minus infinity; starts at the left edge at 0, 1, on the y-axis, goes up to the right edge");
        // the samples are 0.25 apart: both crossings are between two of them, or hidden by one
        assert_eq!(words("y = -4|-3x - 1| + 1", -100.0, 100.0), "starts at the left edge, goes up across the x-axis at x = minus 0.42 to a sharp peak at minus 0.33, 1; goes down across the x-axis at x = minus 0.25 and the y-axis at y = minus 3 to the right edge");
        let w = words("y = \\frac{1}{x^{2} - 1}", -100.0, 100.0);
        assert!(w.contains("comes up from the bottom to a peak at 0, minus 1, on the y-axis; goes down without end"), "{w}");
    }

    /// With the peaks and valleys kept back, the way the curve goes is not told either.
    #[test]
    fn what_is_hidden_is_not_given_away() {
        let rec = make_graph(&["y = x^{2} - 4".into()], 0).unwrap();
        let w = describe_hiding(&base_of(&rec).0[0], -5.0, 5.0, &["extrema".into()]).join("; ");
        assert_eq!(w, "crosses the x-axis at x = minus 2; crosses the y-axis at y = minus 4; crosses the x-axis at x = 2");
    }
}
