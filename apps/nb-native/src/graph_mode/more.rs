//! The graph menu in parts, and the commands those parts hold: where a function is concave up
//! and down, where it rises and falls, its asymptotes (said, and the horizontal and slant ones
//! as lines to trace), a horizontal line y = c, going to an x, and every point of interest said
//! in one go.
//!
//! How the intervals are found: the second derivative (for concavity) or the slope (for rising
//! and falling) is worked out at 1,200 places across the graph's window, and each place gets a
//! sign: above 0, below 0, or 0. Where two neighbouring places have opposite signs, the change
//! lies between them, and halving that gap 50 times pins it down to far below what is said
//! (two decimals). Where the function has no value (a vertical asymptote, a hole, the end of a
//! curve), the interval stops there. That is about 1,300 evaluations of the function: well
//! under a millisecond for a written equation, so the words come at once.

use super::{GKey, GraphMode, LineEntry, Out, line_words};
use crate::graph::{self, Function, Kind, say};

/// The places across the window where the sign is worked out.
const PLACES: usize = 1200;

/// Asked for the asymptotes of a student copy's graph that keeps them back.
const ASYMPTOTES_HIDDEN: &str = "Your teacher left the asymptotes for you to find.";
/// Where it rises and falls changes at the peaks and valleys, so it would give them away.
const RISING_HIDDEN: &str = "Your teacher left the peaks and valleys for you to find, so where it rises and falls is not told.";
/// told() keeps the inflection points back whenever anything is hidden, and the concavity
/// changes exactly there.
const CONCAVITY_HIDDEN: &str = "Your teacher left some points for you to find, so where it is concave up and down is not told.";

/// What a stretch of the window is: the sign of g there (1, -1, 0), or no value (NONE).
const NONE: i8 = 2;

/// Runs of one sign of `g` from x0 to x1: (from, to, sign) with sign 1, -1, 0 or NONE. `breaks`
/// are places the function has no value (vertical asymptotes, holes) that the places worked out
/// may have stepped over: every run is cut there. A place with no value is a run (x, x, NONE).
fn runs(g: &dyn Fn(f64) -> f64, x0: f64, x1: f64, breaks: &[f64]) -> Vec<(f64, f64, i8)> {
    let xs: Vec<f64> = (0..=PLACES).map(|i| x0 + (x1 - x0) * i as f64 / PLACES as f64).collect();
    let vals: Vec<f64> = xs.iter().map(|&x| g(x)).collect();
    // "0" is measured against a typical size of g (its middle size), not its largest: near a
    // vertical asymptote the largest is enormous and would make everything else look like 0
    let mut sizes: Vec<f64> = vals.iter().filter(|v| v.is_finite()).map(|v| v.abs()).collect();
    sizes.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let typical = sizes.get(sizes.len() / 2).copied().unwrap_or(0.0);
    let tol = 1e-6 * (1.0 + typical);
    let sign = |v: f64| -> i8 {
        if !v.is_finite() {
            NONE
        } else if v.abs() <= tol {
            0
        } else if v > 0.0 {
            1
        } else {
            -1
        }
    };
    // the x between a (sign s) and b where the sign stops being s, by halving
    let edge = |mut a: f64, mut b: f64, s: i8| {
        for _ in 0..50 {
            let m = (a + b) / 2.0;
            if sign(g(m)) == s {
                a = m;
            } else {
                b = m;
            }
        }
        (a + b) / 2.0
    };
    let mut raw: Vec<(f64, f64, i8)> = vec![];
    let mut from = xs[0];
    let mut s = sign(vals[0]);
    for i in 1..xs.len() {
        let t = sign(vals[i]);
        if t != s {
            let to = edge(xs[i - 1], xs[i], s);
            raw.push((from, to, s));
            from = to;
            s = t;
        }
    }
    raw.push((from, x1, s));
    let width = (x1 - x0).abs();
    let r4 = |v: f64| {
        let r = (v * 1e4).round() / 1e4;
        if r == 0.0 { 0.0 } else { r }
    };
    // Right beside a vertical asymptote the derivative cannot be worked out for a tiny stretch:
    // anything within a thousandth of the window of a break counts as at the break.
    let near = 1e-3 * width;
    // a stretch with no value narrower than that is one place (a break)
    let mut breaks: Vec<f64> = breaks.iter().copied().filter(|b| *b > x0 && *b < x1).collect();
    raw.retain(|r| {
        if r.2 == NONE && r.1 - r.0 < near {
            let mid = (r.0 + r.1) / 2.0;
            if !breaks.iter().any(|b| (b - mid).abs() < near) {
                breaks.push(mid);
            }
            false
        } else {
            true
        }
    });
    // A run of 0 narrower than a hundredth of the window is where the sign passes through 0 (an
    // inflection point, a turning point), not a level stretch: its two neighbours meet in its middle.
    let mut kept: Vec<(f64, f64, i8)> = vec![];
    let mut snap: Option<f64> = None;
    for mut r in raw {
        if r.2 == 0 && r.1 - r.0 < 0.01 * width {
            let mid = (r.0 + r.1) / 2.0;
            if let Some(last) = kept.last_mut() {
                last.1 = mid;
            }
            snap = Some(mid);
            continue;
        }
        if let Some(m) = snap.take() {
            r.0 = m;
        }
        match kept.last_mut() {
            Some(last) if last.2 == r.2 => last.1 = r.1,
            _ => kept.push(r),
        }
    }
    // cut at every break, and say the break itself
    breaks.sort_by(|a, b| a.partial_cmp(b).unwrap());
    breaks.dedup_by(|a, b| (*a - *b).abs() < near);
    let mut out: Vec<(f64, f64, i8)> = vec![];
    for (a, b, s) in kept {
        let mut start = a;
        if s != NONE {
            for &bx in breaks.iter().filter(|bx| **bx > a - near && **bx < b + near) {
                if bx - start > near {
                    out.push((r4(start), r4(bx), s));
                }
                if !out.last().is_some_and(|l| l.2 == NONE && (l.0 - r4(bx)).abs() < 1e-9) {
                    out.push((r4(bx), r4(bx), NONE));
                }
                start = bx;
            }
        }
        if b - start > near {
            out.push((r4(start), r4(b), s));
        }
    }
    out
}

/// The runs in words, left to right, with words for each sign.
fn run_words(rs: &[(f64, f64, i8)], up: &str, down: &str, level: &str) -> String {
    rs.iter()
        .map(|&(a, b, s)| match s {
            NONE if a == b => format!("not defined at x = {}", say(a)),
            NONE => format!("no curve from x = {} to {}", say(a), say(b)),
            1 => format!("{up} from x = {} to {}", say(a), say(b)),
            -1 => format!("{down} from x = {} to {}", say(a), say(b)),
            _ => format!("{level} from x = {} to {}", say(a), say(b)),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

impl GraphMode {
    /// The name of each submenu.
    pub(super) fn part_name(part: u8) -> &'static str {
        match part {
            1 => "Points of interest",
            2 => "This function",
            3 => "Derivatives",
            4 => "Lines",
            _ => "More",
        }
    }

    /// The graph's own key of the selected function and how many derivative curves it has, when
    /// it can have them (a written or drawn function, not a line or a picture's curve).
    fn derivable(&self) -> Option<(String, u8)> {
        let key = self.selected_key();
        let base_key = key.strip_prefix("d1:").or_else(|| key.strip_prefix("d2:")).unwrap_or(&key).to_string();
        let (kind, n) = base_key.split_once(':')?;
        let i: usize = n.parse().ok()?;
        let has = match kind {
            "drawn" => self.drawings().get(i)?.derivative.unwrap_or(0),
            "eq" => self.record.functions.get(i)?.derivative.unwrap_or(0),
            _ => return None,
        };
        let p = self.base_keys.iter().position(|k| *k == base_key)?;
        Some((self.base[p].label.trim_end_matches(", drawn").to_string(), has))
    }

    pub(super) fn part_items(&self, part: u8) -> Vec<(String, GKey)> {
        let mut v: Vec<(String, GKey)> = vec![];
        let f = self.f();
        let on_function = f.line.is_none() && self.base_index().is_some();
        match part {
            1 => {
                v.push(("Next point of interest (period)".into(), GKey::Period));
                v.push(("Previous point of interest (comma)".into(), GKey::Comma));
                v.push(("Say every point of interest of this function".into(), GKey::ListPoints));
                v.push(("Go to an x you type".into(), GKey::GoTo));
                v.push(("Read this point (V)".into(), GKey::V));
                v.push(("Go to the start of the curve (Home)".into(), GKey::Home));
                v.push(("Go to the end of the curve (End)".into(), GKey::End));
                if !self.tracing {
                    v.push(("Back onto the function (C)".into(), GKey::C));
                }
            }
            2 => {
                v.push(("Slope here (S)".into(), GKey::S));
                v.push(("Limits from the left and the right (L)".into(), GKey::L));
                v.push(("How the curve bends here, and its inflection points (B)".into(), GKey::B));
                v.push(("Its asymptotes: vertical, horizontal and slant".into(), GKey::Asymptotes));
                v.push(("Describe the graph (I)".into(), GKey::I));
                if self.functions.len() > 1 {
                    v.push(("Next function (Tab)".into(), GKey::Tab));
                }
            }
            3 => {
                if let Some((who, has)) = self.derivable() {
                    if has < 1 {
                        v.push((format!("Add the derivative of {who} as a curve"), GKey::Derive(1)));
                    }
                    if has < 2 {
                        v.push((format!("Add the second derivative of {who} as a curve{}", if has == 0 { " (the first comes too)" } else { "" }), GKey::Derive(2)));
                    }
                    if has > 0 {
                        v.push((format!("Take away the derivative curves of {who}"), GKey::Derive(0)));
                    }
                }
                v.push(("Where it rises and where it falls (from the first derivative)".into(), GKey::Rising));
                v.push(("Where it is concave up and concave down, and its inflection points (from the second derivative)".into(), GKey::Concavity));
                v.push(("Slope here (S)".into(), GKey::S));
                v.push(("How the curve bends here (B)".into(), GKey::B));
            }
            4 => {
                if on_function {
                    v.push(("Add the tangent line here (T)".into(), GKey::Tangent));
                    v.push(("Add the normal line here, at a right angle to the tangent (Shift+T)".into(), GKey::Normal));
                    v.push(("Add a secant line through this point and another one".into(), GKey::Secant));
                    v.push(("Add its horizontal and slant asymptotes as lines".into(), GKey::AddAsymptotes));
                }
                v.push(("Add a horizontal line, y = a number you type".into(), GKey::HorizontalLine));
                if !self.lines.is_empty() {
                    v.push((
                        if f.line.is_some() { "Write this line in the document as an equation (E)" } else { "Write the newest line in the document as an equation (E)" }.into(),
                        GKey::WriteLine,
                    ));
                    v.push((if self.lines.len() == 1 { "Remove the line".to_string() } else { format!("Remove the {} lines", self.lines.len()) }, GKey::RemoveLines));
                }
            }
            _ => {
                v.push(("Hear the lowest and the highest note (N)".into(), GKey::N));
                v.push((
                    if self.slope_sound { "Turn the slope sound off (D)".into() } else { "Turn the slope sound on: a second note for the slope after each step (D)".into() },
                    GKey::D,
                ));
                v.push((format!("Change the step, now {} (F)", Self::exact(self.step)), GKey::F));
                v.push(("Twice as wide (W)".into(), GKey::W));
                v.push(("Half as wide (Shift+W)".into(), GKey::ShiftW));
                if self.diff.is_some() {
                    v.push(("Take the difference curve away (minus)".into(), GKey::Minus));
                } else if self.base.len() > 1 {
                    v.push(("Difference between this function and another, as a curve (minus)".into(), GKey::Minus));
                }
            }
        }
        v
    }

    /// The second derivative of f at x (as B, the bend, works it out).
    fn second_at(f: &Function, d2: &Function, x: f64) -> f64 {
        if f.order == 0 {
            d2.y(x)
        } else {
            let h = 1e-3 * (1.0 + x.abs());
            (f.y(x - h) - 2.0 * f.y(x) + f.y(x + h)) / (h * h)
        }
    }

    /// Where this function has no value though the curve goes on: its vertical asymptotes and holes.
    fn breaks(&self) -> Vec<f64> {
        self.marks[self.index].iter().filter(|l| matches!(l.kind, Kind::Asymptote | Kind::Hole)).map(|l| l.x).collect()
    }

    fn window_words(&self) -> String {
        format!("Shown from x = {} to {}", say(self.span.x[0]), say(self.span.x[1]))
    }

    pub(super) fn concavity_words(&self) -> String {
        let f = self.f().clone();
        let name = Self::short_name(&f);
        if f.line.is_some() {
            return format!("{name} is a straight line: it does not bend, so it is neither concave up nor concave down.");
        }
        if !self.hide.is_empty() {
            return CONCAVITY_HIDDEN.into();
        }
        let d2 = f.derivative(2);
        let (x0, x1) = (self.span.x[0], self.span.x[1]);
        let rs = runs(&|x| if f.y(x).is_finite() { Self::second_at(&f, &d2, x) } else { f64::NAN }, x0, x1, &self.breaks());
        if rs.iter().all(|r| r.2 == NONE) {
            return format!("{name} has no curve from x = {} to {}.", say(x0), say(x1));
        }
        let mut words = format!("{}. {name}: {}.", self.window_words(), run_words(&rs, "concave up", "concave down", "straight, not bending,"));
        let inflections: Vec<String> = self.marks[self.index].iter().filter(|l| l.kind == Kind::Inflection).map(|l| format!("{}, {}", say(l.x), say(l.y))).collect();
        words += &if inflections.is_empty() {
            " No inflection points.".to_string()
        } else {
            format!(" Inflection point{} at {}.", if inflections.len() > 1 { "s" } else { "" }, inflections.join("; "))
        };
        words
    }

    pub(super) fn rising_words(&self) -> String {
        let f = self.f().clone();
        let name = Self::short_name(&f);
        if let Some((m, _)) = f.line {
            return if m.abs() < 1e-12 {
                format!("{name} is a level line: it neither rises nor falls.")
            } else {
                format!("{name} is a straight line: it {} everywhere, slope {}.", if m > 0.0 { "rises" } else { "falls" }, say(m))
            };
        }
        if self.hide.iter().any(|h| h == "extrema") {
            return RISING_HIDDEN.into();
        }
        let (x0, x1) = (self.span.x[0], self.span.x[1]);
        let rs = runs(&|x| if f.y(x).is_finite() { f.slope(x) } else { f64::NAN }, x0, x1, &self.breaks());
        if rs.iter().all(|r| r.2 == NONE) {
            return format!("{name} has no curve from x = {} to {}.", say(x0), say(x1));
        }
        format!("{}. {name}: {}.", self.window_words(), run_words(&rs, "rising", "falling", "level"))
    }

    /// (horizontal: (side, y), slant: (side, m, c)) with side -1 left, 1 right, 0 both.
    fn asymptotes(&self, f: &Function) -> (Vec<(i8, f64)>, Vec<(i8, f64, f64)>) {
        let (x0, x1) = (self.span.x[0], self.span.x[1]);
        let flat = graph::horizontal_asymptotes(f, x0, x1);
        let mut slant: Vec<(i8, f64, f64)> = vec![];
        for dir in [-1.0f64, 1.0] {
            if flat.iter().any(|(s, _)| *s == 0 || *s as f64 == dir) {
                continue;
            }
            let at = |v: f64| f.y(dir * v);
            let (a, b, c) = (at(1e4), at(1e5), at(1e6));
            if !(a.is_finite() && b.is_finite() && c.is_finite()) {
                continue;
            }
            let m1 = (b - a) / (dir * 9e4);
            let m2 = (c - b) / (dir * 9e5);
            if m2.abs() < 1e-6 || (m1 - m2).abs() > 1e-4 * (1.0 + m2.abs()) {
                continue;
            }
            let (k1, k2) = (b - m2 * dir * 1e5, c - m2 * dir * 1e6);
            if (k1 - k2).abs() > 1e-3 * (1.0 + k2.abs()) {
                continue;
            }
            // The curve has to stay beside the line, also between those three places: ln x and x + sin x
            // come near none.
            let beside = |v: f64| (at(v) - (m2 * dir * v + k2)).abs() <= 1e-3 * (1.0 + k2.abs() + m2.abs());
            if ![1.0e5 + 1.3711, 1.0e5 + 2.9, 3.0e5 + 0.77, 1.0e6 + 4.4].into_iter().all(beside) {
                continue;
            }
            let round = |v: f64| {
                let r = (v * 1e4).round() / 1e4;
                if r == 0.0 { 0.0 } else { r }
            };
            slant.push((dir as i8, round(m2), round(k2)));
        }
        // (measured far out, so the two sides are a little apart: 3.0001 and 2.9999)
        if let [(_, m, c), (_, m2, c2)] = slant[..]
            && (m - m2).abs() <= 1e-3
            && (c - c2).abs() <= 1e-3 * (1.0 + c.abs())
        {
            let middle = |a: f64, b: f64| ((a + b) / 2.0 * 1e3).round() / 1e3 + 0.0;
            slant = vec![(0, middle(m, m2), middle(c, c2))];
        }
        (flat, slant)
    }

    fn side_words(side: i8) -> &'static str {
        match side {
            0 => "on both sides",
            -1 => "as x goes to minus infinity",
            _ => "as x goes to infinity",
        }
    }

    pub(super) fn asymptote_words(&self) -> String {
        if self.hide.iter().any(|h| h == "asymptotes") {
            return ASYMPTOTES_HIDDEN.into();
        }
        let f = self.f().clone();
        let name = Self::short_name(&f);
        if f.line.is_some() {
            return format!("{name} is a straight line: it has no asymptotes.");
        }
        let vertical: Vec<String> = self.marks[self.index].iter().filter(|l| l.kind == Kind::Asymptote).map(|l| format!("x = {}", say(l.x))).collect();
        let (flat, slant) = self.asymptotes(&f);
        let mut parts: Vec<String> = vec![];
        if !vertical.is_empty() {
            parts.push(format!("vertical: {}", vertical.join(" and ")));
        }
        for (side, y) in &flat {
            parts.push(format!("horizontal: y = {}, {}", say(*y), Self::side_words(*side)));
        }
        for (side, m, c) in &slant {
            parts.push(format!("slant: {}, {}", line_words(*m, *c), Self::side_words(*side)));
        }
        if parts.is_empty() {
            return format!("{name} has no asymptotes: no vertical ones from x = {} to {}, and no horizontal or slant ones far out.", say(self.span.x[0]), say(self.span.x[1]));
        }
        let mut w = format!("Asymptotes of {name}: {}.", parts.join("; "));
        if !vertical.is_empty() {
            w += &format!(" Vertical ones are looked for from x = {} to {}; period and comma stop at them.", say(self.span.x[0]), say(self.span.x[1]));
        }
        if !flat.is_empty() || !slant.is_empty() {
            w += " The Lines part of the menu adds them as lines to trace.";
        }
        w
    }

    pub(super) fn add_asymptotes(&mut self) -> String {
        if self.hide.iter().any(|h| h == "asymptotes") {
            return ASYMPTOTES_HIDDEN.into();
        }
        self.playing = None;
        let Some(of) = self.base_index().filter(|_| self.f().line.is_none()) else {
            return "Asymptote lines are added to the graph's own functions. Tab to one first.".into();
        };
        let f = self.f().clone();
        let name = Self::short_name(&f);
        let (flat, slant) = self.asymptotes(&f);
        let vertical: Vec<String> = self.marks[self.index].iter().filter(|l| l.kind == Kind::Asymptote).map(|l| format!("x = {}", say(l.x))).collect();
        let mut added: Vec<String> = vec![];
        let mut had: Vec<String> = vec![];
        let wanted: Vec<(&'static str, f64, f64, i8)> =
            flat.iter().map(|(s, y)| ("horizontal asymptote", 0.0, *y, *s)).chain(slant.iter().map(|(s, m, c)| ("slant asymptote", *m, *c, *s))).collect();
        for (kind, m, c, side) in wanted {
            let words = format!("{}, {}", line_words(m, c), Self::side_words(side));
            if self.lines.iter().any(|l| l.of == of && l.kind == kind && (l.a - m).abs() < 1e-9 && (l.b - c).abs() < 1e-9) {
                had.push(words);
                continue;
            }
            let seq = self.tick_clock();
            self.line_count += 1;
            self.lines.push(LineEntry { id: self.line_count, kind, of, a: m, b: c, seq });
            added.push(format!("the {kind} {words}"));
        }
        let keep = self.keys[self.index].clone();
        self.rebuild(&keep);
        let tail = if vertical.is_empty() {
            String::new()
        } else {
            format!(
                " Vertical asymptote{} {}: a vertical line is not a function of x, so it is not added as a line; period and comma stop at {}.",
                if vertical.len() > 1 { "s" } else { "" },
                vertical.join(" and "),
                if vertical.len() > 1 { "them" } else { "it" }
            )
        };
        if added.is_empty() && had.is_empty() {
            return format!("{name} has no horizontal or slant asymptote to add.{tail}");
        }
        if added.is_empty() {
            return format!("Already on the graph: {}. Tab goes to it.{tail}", had.join("; "));
        }
        format!("Added {}. Tab goes to {}.{tail}", added.join(", and "), if added.len() > 1 { "them" } else { "it" })
    }

    pub(super) fn ask_horizontal(&mut self) -> Out {
        self.playing = None;
        self.asking = super::AskFor::HorizontalLine;
        let y = if self.functions.is_empty() { 0.0 } else { self.f().y(self.here()) };
        Out::Ask {
            title: "Horizontal line".into(),
            prompt: "The line y = c, level across the graph. c".into(),
            default: if y.is_finite() { graph::format_number(graph::written(y)) } else { "0".into() },
        }
    }

    /// A number as typed: "3", "-1.5", "minus 2", "y = 4", "x=2".
    fn typed_number(text: &str) -> Result<f64, String> {
        let t = text.trim().replace('−', "-");
        let t = t.split_once('=').map(|(_, r)| r.trim().to_string()).unwrap_or(t);
        let t = t.strip_prefix("minus").map(|r| format!("-{}", r.trim())).unwrap_or(t);
        t.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| "Write a number, such as 3 or -1.5.".to_string())
    }

    /// Where the function meets the height c, from x0 to x1.
    fn meets(f: &Function, c: f64, x0: f64, x1: f64) -> Vec<f64> {
        let g = |x: f64| f.y(x) - c;
        let n = 2000;
        let mut out: Vec<f64> = vec![];
        let mut prev: Option<(f64, f64)> = None;
        for i in 0..=n {
            let x = x0 + (x1 - x0) * i as f64 / n as f64;
            let v = g(x);
            if !v.is_finite() {
                prev = None;
                continue;
            }
            if v == 0.0 {
                out.push(x);
            } else if let Some((px, pv)) = prev
                && pv != 0.0
                && pv.signum() != v.signum()
            {
                let (mut a, mut b) = (px, x);
                for _ in 0..60 {
                    let m = (a + b) / 2.0;
                    let gm = g(m);
                    if !gm.is_finite() {
                        break;
                    }
                    if gm.signum() == pv.signum() { a = m } else { b = m }
                }
                let r = (a + b) / 2.0;
                // a jump across c (a vertical asymptote) is no meeting
                if g(r).abs() < 1e-6 * (1.0 + c.abs()) {
                    out.push(r);
                }
            }
            prev = Some((x, v));
        }
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        out
    }

    pub fn add_horizontal(&mut self, text: &str) -> Result<String, String> {
        let c = Self::typed_number(text)?;
        if self.lines.iter().any(|l| l.kind == "horizontal line" && (l.b - c).abs() < 1e-9) {
            return Ok(format!("Already on the graph: the horizontal line y = {}. Tab goes to it.", say(c)));
        }
        let of = self.base_index().unwrap_or(0);
        let seq = self.tick_clock();
        self.line_count += 1;
        self.lines.push(LineEntry { id: self.line_count, kind: "horizontal line", of, a: 0.0, b: c, seq });
        let keep = self.keys[self.index].clone();
        self.rebuild(&keep);
        let mut w = format!("Horizontal line y = {} added. Tab goes to it.", say(c));
        if let Some(i) = self.base_index() {
            let f = self.base[i].clone();
            let xs = Self::meets(&f, c, self.span.x[0], self.span.x[1]);
            let name = Self::short_name(&f);
            w += &match xs.len() {
                0 => format!(" It does not meet {name} from x = {} to {}.", say(self.span.x[0]), say(self.span.x[1])),
                _ => format!(" It meets {name} at x = {}.", xs.iter().map(|x| say(*x)).collect::<Vec<_>>().join(" and x = ")),
            };
        }
        Ok(w)
    }

    pub(super) fn ask_go_to(&mut self) -> Out {
        self.playing = None;
        self.asking = super::AskFor::GoTo;
        Out::Ask {
            title: "Go to an x".into(),
            prompt: format!("Shown from x = {} to {}. x", say(self.span.x[0]), say(self.span.x[1])),
            default: graph::format_number(self.here()),
        }
    }

    pub fn go_to(&mut self, text: &str, engine: &mut crate::sound::Engine) -> Result<String, String> {
        let x = Self::typed_number(text)?;
        let (x0, x1) = (self.span.x[0], self.span.x[1]);
        if x < x0 - 1e-9 || x > x1 + 1e-9 {
            return Err(format!("x = {} is outside the graph, which is shown from x = {} to {}. W makes it wider.", say(x), say(x0), say(x1)));
        }
        self.playing = None;
        self.tracing = true;
        Ok(self.trace_to(x, engine, true).unwrap_or_else(|| self.where_words()))
    }

    pub(super) fn list_points(&self) -> String {
        let name = Self::short_name(self.f());
        let marks: Vec<_> = self.told().collect();
        if marks.is_empty() && !self.hide.is_empty() {
            return format!("{name}: no points of interest to list. Your teacher left some for you to find.");
        }
        if marks.is_empty() {
            return format!("{name} has no points of interest from x = {} to {}.", say(self.span.x[0]), say(self.span.x[1]));
        }
        let words: Vec<String> = marks.iter().map(|l| self.words_for(l)).collect();
        format!("{} point{} of interest on {name}: {}.", words.len(), if words.len() > 1 { "s" } else { "" }, words.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::{CONCAVITY_HIDDEN, RISING_HIDDEN};

    fn open(latex: &[&str], e: &mut Engine) -> GraphMode {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let rec = graph::make_graph(&latex.iter().map(|s| s.to_string()).collect::<Vec<_>>(), 0).unwrap();
        GraphMode::open("g", &rec, 0.5, e).unwrap().0
    }
    fn said(o: Vec<Out>) -> String {
        o.into_iter().filter_map(|x| if let Out::Say(s) = x { Some(s) } else { None }).collect::<Vec<_>>().join(" | ")
    }

    /// Worked by hand: f = x^3 - 3x, f' = 3(x^2 - 1) is 0 at -1 and 1; f'' = 6x is 0 at 0.
    #[test]
    fn rising_falling_and_concavity_of_a_cubic() {
        let mut e = Engine::new();
        let g = open(&["y = x^{3} - 3x"], &mut e);
        assert_eq!(g.rising_words(), "Shown from x = minus 5 to 5. y = x^3 - 3x: rising from x = minus 5 to minus 1; falling from x = minus 1 to 1; rising from x = 1 to 5.");
        assert_eq!(
            g.concavity_words(),
            "Shown from x = minus 5 to 5. y = x^3 - 3x: concave down from x = minus 5 to 0; concave up from x = 0 to 5. Inflection point at 0, 0."
        );
    }

    /// A student copy: the rise/fall intervals end at the peak (-1) and valley (1), so hidden
    /// peaks silence them; hiding anything keeps the inflection point (0, 0) back too.
    #[test]
    fn hidden_peaks_are_not_given_away_by_rising_or_concavity() {
        let mut e = Engine::new();
        let mut g = open(&["y = x^{3} - 3x"], &mut e);
        g.hide = vec!["extrema".into()];
        assert_eq!(g.rising_words(), RISING_HIDDEN);
        assert_eq!(g.concavity_words(), CONCAVITY_HIDDEN);
        g.hide = vec!["zeros".into()];
        assert!(g.rising_words().contains("falling from x = minus 1 to 1"), "zeros hidden only: peaks may be told");
        assert_eq!(g.concavity_words(), CONCAVITY_HIDDEN);
    }

    /// sin x from -5 to 5: f'' = -sin x, so concave down where sin x > 0: from -5 to -pi
    /// (sin(-5) = 0.96) and from 0 to pi; concave up from -pi to 0 and from pi to 5.
    #[test]
    fn concavity_of_sine_changes_at_multiples_of_pi() {
        let mut e = Engine::new();
        let g = open(&[r"y = \sin x"], &mut e);
        assert_eq!(
            g.concavity_words(),
            "Shown from x = minus 5 to 5. y = sin x: concave down from x = minus 5 to minus 3.14; concave up from x = minus 3.14 to 0; concave down from x = 0 to 3.14; concave up from x = 3.14 to 5. Inflection points at minus 3.14, 0; 0, 0; 3.14, 0."
        );
    }

    /// 1/(x - 2) + 1: f' = -1/(x-2)^2 < 0 on both sides of 2, f'' = 2/(x-2)^3 changes sign at 2,
    /// where there is no value; y -> 1 both ways.
    #[test]
    fn a_vertical_asymptote_breaks_the_intervals_and_the_horizontal_one_becomes_a_line() {
        let mut e = Engine::new();
        let mut g = open(&[r"y = \frac{1}{x-2} + 1"], &mut e);
        assert_eq!(g.rising_words(), "Shown from x = minus 5 to 5. y = 1/(x-2) + 1: falling from x = minus 5 to 2; not defined at x = 2; falling from x = 2 to 5.");
        assert_eq!(
            g.concavity_words(),
            "Shown from x = minus 5 to 5. y = 1/(x-2) + 1: concave down from x = minus 5 to 2; not defined at x = 2; concave up from x = 2 to 5. No inflection points."
        );
        assert!(g.asymptote_words().starts_with("Asymptotes of y = 1/(x-2) + 1: vertical: x = 2; horizontal: y = 1, on both sides."), "{}", g.asymptote_words());
        assert!(g.add_asymptotes().starts_with("Added the horizontal asymptote y = 1, on both sides. Tab goes to it. Vertical asymptote x = 2: a vertical line is not a function of x"));
        assert_eq!(g.functions.len(), 2);
        assert_eq!(g.functions[1].y(-3.0), 1.0, "the line is y = 1");
        assert!(g.add_asymptotes().starts_with("Already on the graph: y = 1, on both sides."));
        // Tab goes to it, E writes it, Backspace takes it back
        g.key(GKey::Tab, &mut e);
        let out = g.key(GKey::WriteLine, &mut e);
        assert!(matches!(&out[0], Out::Write { words, latex } if words == "Horizontal asymptote of y = 1/(x-2) + 1: " && latex == "y = 1"));
        assert!(said(g.key(GKey::Back, &mut e)).starts_with("Taken away: the horizontal asymptote."));
        assert_eq!(g.functions.len(), 1);
    }

    /// (x^2 + 1)/x = x + 1/x: vertical asymptote x = 0, slant asymptote y = x both ways.
    #[test]
    fn a_slant_asymptote() {
        let mut e = Engine::new();
        let mut g = open(&[r"y = \frac{x^{2}+1}{x}"], &mut e);
        assert!(g.asymptote_words().starts_with("Asymptotes of y = (x^2+1)/x: vertical: x = 0; slant: y = x, on both sides."), "{}", g.asymptote_words());
        assert!(g.add_asymptotes().starts_with("Added the slant asymptote y = x, on both sides."));
        assert_eq!(g.functions[1].y(7.0), 7.0);
        // e^x has one only to the left, and x^2 none
        let g = open(&["y = e^{x}"], &mut e);
        assert_eq!(g.asymptote_words(), "Asymptotes of y = e^x: horizontal: y = 0, as x goes to minus infinity. The Lines part of the menu adds them as lines to trace.");
        let g = open(&["y = x^{2}"], &mut e);
        assert!(g.asymptote_words().starts_with("y = x^2 has no asymptotes"));
    }

    /// (x^2 - 1)/(x - 1) is x + 1 with a hole at x = 1.
    #[test]
    fn a_hole_is_not_defined() {
        let mut e = Engine::new();
        let g = open(&[r"y = \frac{x^{2}-1}{x-1}"], &mut e);
        assert_eq!(g.rising_words(), "Shown from x = minus 5 to 5. y = (x^2-1)/(x-1): rising from x = minus 5 to 1; not defined at x = 1; rising from x = 1 to 5.");
    }

    /// y = 3 meets x^2 - 1 where x^2 = 4; (x^2+1)/x = 3 where x^2 - 3x + 1 = 0, x = (3 ± √5)/2.
    #[test]
    fn a_horizontal_line_and_where_it_meets_the_curve() {
        let mut e = Engine::new();
        let mut g = open(&["y = x^{2} - 1"], &mut e);
        assert!(matches!(g.key(GKey::HorizontalLine, &mut e).first(), Some(Out::Ask { title, .. }) if title == "Horizontal line"));
        assert_eq!(g.answer("y = 3", &mut e).map(said).unwrap(), "Horizontal line y = 3 added. Tab goes to it. It meets y = x^2 - 1 at x = minus 2 and x = 2.");
        assert_eq!(g.add_horizontal("3").unwrap(), "Already on the graph: the horizontal line y = 3. Tab goes to it.");
        assert_eq!(g.add_horizontal("three").unwrap_err(), "Write a number, such as 3 or -1.5.");
        let mut g = open(&[r"y = \frac{x^{2}+1}{x}"], &mut e);
        assert!(g.add_horizontal("3").unwrap().ends_with("It meets y = (x^2+1)/x at x = 0.38 and x = 2.62."));
        // a jump across the height at a vertical asymptote is no meeting
        let mut g = open(&[r"y = \frac{1}{x}"], &mut e);
        assert!(g.add_horizontal("0").unwrap().ends_with("It does not meet y = 1/x from x = minus 5 to 5."));
    }

    #[test]
    fn go_to_an_x_and_every_point_of_interest() {
        let mut e = Engine::new();
        let mut g = open(&["y = x^{2} - 1"], &mut e);
        assert!(matches!(g.key(GKey::GoTo, &mut e).first(), Some(Out::Ask { title, .. }) if title == "Go to an x"));
        assert_eq!(g.answer("1.5", &mut e).map(said).unwrap(), "x 1.5, y 1.25"); // 2.25 - 1
        assert!((g.x - 1.5).abs() < 1e-12);
        assert_eq!(g.go_to("20", &mut e).unwrap_err(), "x = 20 is outside the graph, which is shown from x = minus 5 to 5. W makes it wider.");
        assert_eq!(
            g.list_points(),
            "4 points of interest on y = x^2 - 1: crosses the x-axis at x = minus 1; valley at 0, minus 1; crosses the y-axis at y = minus 1; crosses the x-axis at x = 1."
        );
    }

    /// The derivative curves come from the graph menu without drawing: y = x^3 gets 3x^2 and 6x.
    #[test]
    fn derivative_curves_from_graph_mode() {
        let mut e = Engine::new();
        let mut g = open(&["y = x^{3}"], &mut e);
        let out = g.key(GKey::Derive(2), &mut e);
        assert!(out.iter().any(|o| matches!(o, Out::Changed)), "the graph in the document is changed");
        assert!(said(out).starts_with("Added the second derivative of y = x^3"));
        assert_eq!(g.functions.len(), 3);
        assert!((g.functions[1].y(2.0) - 12.0).abs() < 1e-3, "f'(2) = 3 times 4");
        assert!((g.functions[2].y(2.0) - 12.0).abs() < 1e-2, "f''(2) = 6 times 2");
        assert_eq!(g.record.functions[0].derivative, Some(2));
        // the Derivatives part now offers to take them away
        let items = g.part_items(3);
        assert!(items.iter().any(|(l, k)| *k == GKey::Derive(0) && l.starts_with("Take away the derivative curves")), "{items:?}");
        let out = g.key(GKey::Derive(0), &mut e);
        assert!(said(out).contains("taken away"));
        assert_eq!(g.functions.len(), 1);
        // not in the student preview
        g.read_only = true;
        assert!(said(g.key(GKey::Derive(1), &mut e)).contains("student preview"));
    }

    /// The menu is short, with five submenus.
    #[test]
    fn the_menu_in_parts() {
        let mut e = Engine::new();
        let mut g = open(&["y = x^{2}"], &mut e);
        let Some(Out::Menu { items, .. }) = g.key(GKey::Menu, &mut e).into_iter().next() else { panic!("no menu") };
        assert!(items.len() <= 12, "{items:?}");
        for part in 1..=5 {
            assert!(items.iter().any(|(_, k)| *k == GKey::Sub(part)), "part {part} is in the menu");
            let Some(Out::Menu { title, items: sub }) = g.key(GKey::Sub(part), &mut e).into_iter().next() else { panic!("part {part} opens") };
            assert_eq!(title, GraphMode::part_name(part));
            assert!(GKey::Sub(part).opens_menu() && sub.iter().all(|(_, k)| !k.opens_menu()), "part {part} holds commands only");
        }
        let lines = g.part_items(4);
        for k in [GKey::Tangent, GKey::Normal, GKey::Secant, GKey::AddAsymptotes, GKey::HorizontalLine] {
            assert!(lines.iter().any(|(_, x)| *x == k), "{k:?} in Lines");
        }
        let d = g.part_items(3);
        for k in [GKey::Derive(1), GKey::Derive(2), GKey::Rising, GKey::Concavity] {
            assert!(d.iter().any(|(_, x)| *x == k), "{k:?} in Derivatives");
        }
        // every item of every part does something (says words, asks, or opens a menu)
        for part in 1..=5 {
            for (label, k) in g.part_items(part) {
                if matches!(k, GKey::Menu | GKey::Derive(_) | GKey::Escape | GKey::Space) {
                    continue;
                }
                let mut h = open(&["y = x^{2}"], &mut e);
                let out = h.key(k, &mut e);
                assert!(!out.is_empty(), "{label} does nothing");
            }
        }
    }
}
