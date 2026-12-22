//! F9 for letters that change: the y of d/dx (x y), the r of dA/dt after A = pi r^2, the g of
//! f(x) = g(x)^2. No line says what they are, so each gets a short piece of a curve instead, with a
//! number, a rate and a second slope that fit the equations above. A line that is right for all of
//! these is right; one that lost its dy/dx is not.
use super::*;

/// Something that changes with the letter a derivative is over, though no line above says how: the y
/// of d/dx (x y), the r of dA/dt after A = pi r^2, the g of f(x) = g(x)^2.
#[derive(Clone, Debug)]
struct Change {
    name: String,
    over: String,
    /// It stands with brackets after it, as g(x) does.
    function: bool,
    /// Not sure: it may as well be a constant, as the y of d/dx (x y) with nothing above it.
    sure: bool,
}
impl Change {
    fn rate(&self) -> String {
        if self.function { format!("{} prime", self.name) } else { format!("d{}/d{}", self.name, self.over) }
    }
}
/// "y changes with x", "r and h change with t"
fn they_change(things: &[&Change]) -> String {
    let mut said: Vec<String> = Vec::new();
    let mut over: Vec<&str> = things.iter().map(|c| c.over.as_str()).collect();
    over.dedup();
    for v in over {
        let names: Vec<String> = things.iter().filter(|c| c.over == v).map(|c| c.name.clone()).collect();
        said.push(format!("{} {} with {v}", and(&names), if names.len() == 1 { "changes" } else { "change" }));
    }
    and(&said)
}

/// The derivatives that are written out in here: (y, x) for dy/dx, (g, x) for g'(x), y alone for y'.
pub(super) fn rates(n: &Node, out: &mut Vec<(String, Option<String>)>) {
    if let Some(s) = slope(n) {
        out.extend(s.of.map(|of| (of, Some(s.var))));
    } else if let Some(c) = call(n) {
        if c.primes > 0 {
            out.push((c.letter, letter_name(c.inside)));
        }
        [c.before, Some(c.inside), c.power].into_iter().flatten().for_each(|p| rates(p, out));
    } else if let Some((_, of)) = primed(n) {
        match letter_name(of) {
            Some(letter) => out.push((letter, None)),
            None => rates(of, out),
        }
    } else {
        n.parts().into_iter().for_each(|p| rates(p, out));
    }
}
/// What each d/dx in here stands before, and the x.
pub(super) fn under_signs(n: &Node, out: &mut Vec<(Node, String)>) {
    if has_slope_sign(n) {
        let mut all = pieces(n);
        all[0].0 = minus_slope_sign(all[0].0).unwrap_or(all[0].0);
        if let Some(at) = all.iter().position(|p| slope_sign(p.0).is_some())
            && at + 1 < all.len()
        {
            let after = product(&all[at + 1..]);
            under_signs(&after, out);
            out.push((after, slope_sign(all[at].0).unwrap().var));
        }
        return;
    }
    n.parts().into_iter().for_each(|p| under_signs(p, out));
}
/// How many times something in here is differentiated: 2 for y'', for d/dx (x dy/dx) and for dv/dt
/// after v = ds/dt.
fn height(n: &Node, defs: &Defs) -> u8 {
    let highest = |parts: Vec<&Node>| parts.into_iter().map(|p| height(p, defs)).max().unwrap_or(0);
    let of_letter = |l: &str| defs.get(l).filter(|d| !d.itself).map_or(0, |d| height(&d.body, defs));
    if let Some(Slope { of: Some(of), order, .. }) = slope(n) {
        order + of_letter(&of)
    } else if let Some((order, of)) = primed(n) {
        order + height(of, defs)
    } else if let Some(c) = call(n) {
        highest([c.before, Some(c.inside), c.power].into_iter().flatten().collect()).max(c.primes + of_letter(&c.letter))
    } else if has_slope_sign(n) {
        let mut all = pieces(n);
        all[0].0 = minus_slope_sign(all[0].0).unwrap_or(all[0].0);
        let at = all.iter().position(|p| slope_sign(p.0).is_some()).unwrap();
        let after = if at + 1 < all.len() { height(&product(&all[at + 1..]), defs) } else { 0 };
        highest(all[..at].iter().map(|p| p.0).collect()).max(slope_sign(all[at].0).unwrap().order + after)
    } else if let Some(letter) = letter_name(n) {
        of_letter(&letter)
    } else {
        highest(n.parts())
    }
}
/// Does the letter itself stand in here, and not only its derivative?
pub(super) fn has_itself(n: &Node, letter: &str) -> bool {
    slope(n).is_none() && primed(n).is_none() && (letter_name(n).as_deref() == Some(letter) || n.parts().into_iter().any(|p| has_itself(p, letter)))
}
fn every_call<'a>(n: &'a Node, out: &mut Vec<Call<'a>>) {
    out.extend(call(n));
    n.parts().into_iter().for_each(|p| every_call(p, out));
}
/// These, and what the letters and functions in them stand for.
fn opened<'a>(nodes: &[&'a Node], defs: &'a Defs) -> Vec<&'a Node> {
    let mut out = nodes.to_vec();
    let mut seen = BTreeSet::new();
    let mut i = 0;
    while i < out.len() {
        let n = out[i];
        out.extend(defs.iter().filter(|(name, d)| !d.itself && uses(n, name, &Defs::new()) && seen.insert(name.as_str())).map(|(_, d)| &d.body));
        i += 1;
    }
    out
}

impl Line {
    /// An equation between letters, as x^2 + y^2 = 25 or 2x + 2y dy/dx = 0 is: not a name, and not
    /// x = 3. When a line above gives V, then V = 32 is one, and dV/dt = 2.
    fn ties_letters(&self, defs: &Defs) -> bool {
        let of_a_name = self.sets || self.derivative.is_some();
        let a_number = self.values.last().and_then(number).is_some() && (self.derivative.is_some() || letters_of(&self.values, defs).len() > 1);
        self.kind == LineKind::Values && self.name.is_none() && self.values.len() == 2 && (!of_a_name || a_number) && self.numbers().is_empty()
    }
    fn height(&self, defs: &Defs) -> u8 {
        self.values.iter().map(|n| height(n, defs)).max().unwrap_or(0)
    }
    /// F = m v^2/r is always true once a line gives m as F r/v^2.
    fn says_nothing(&self, defs: &Defs) -> bool {
        let letters = letters_of(&self.values, defs);
        let at = |k: usize| {
            let vars = letters.iter().enumerate().map(|(j, l)| (l.clone(), OTHER_VALUES[(k * 5 + j * 7 + 3) % OTHER_VALUES.len()].abs())).collect();
            let s = Scope::new(vars, defs, "");
            let side = |n: &Node| value(n, &s, &mut Flags::default()).ok();
            Some(same_side(side(self.values.first()?)?, side(self.values.last()?)?, true))
        };
        let tried: Vec<bool> = (0..4).filter_map(at).collect();
        tried.len() > 1 && tried.into_iter().all(|same| same)
    }
}

/// What changes in a line, and what ties the rates together.
struct Moving<'a> {
    over: String,
    things: Vec<Change>,
    /// The nearest equation further up. When this line has to follow from it, each place that is
    /// tried must make it true.
    link: Option<&'a Line>,
    /// The nearest one without derivatives in it.
    curve: Option<&'a Line>,
    /// 1 when the line speaks of rates, 2 when it speaks of second derivatives too.
    height: u8,
    defs: &'a Defs,
    /// The other letters, which stay as they are.
    letters: BTreeSet<String>,
}

/// A place to try the line at: a number for each letter, and for what changes a short piece of a
/// curve through its number.
struct Place {
    vars: HashMap<String, f64>,
    defs: Defs,
}
/// Must the place lie on the curve that a line above gives? For x^2 + y^2 = 25 and x = 3 any y
/// does, 4 and -4; and the nearest to 0 is what y = sqrt(25 - x^2) would give, or y = arcsin x.
#[derive(Clone, Copy, PartialEq)]
enum OnCurve {
    No,
    Any,
    Nearest,
}

fn moving<'a>(line: &Line, here: &[&Node], w: &'a Working, given: &Defs) -> Option<Moving<'a>> {
    let (mut written_here, mut signs) = (Vec::new(), Vec::new());
    here.iter().for_each(|n| {
        rates(n, &mut written_here);
        under_signs(n, &mut signs);
    });
    let mut mine = letters_of(here.iter().copied(), given);
    mine.extend(written_here.iter().map(|r| r.0.clone()));
    let height = here.iter().map(|n| height(n, given)).max().unwrap_or(0);
    if height > 2 {
        return None;
    }
    // V = 8 at one moment says nothing about dV/dt; V = 32 for every x does about dV/dx
    let named = line.derivative.as_ref().or(line.name.as_ref());
    let by_time = named.and_then(|n| n.variable.as_ref()).into_iter().chain(signs.iter().map(|s| &s.1)).chain(written_here.iter().filter_map(|r| r.1.as_ref())).any(|v| v == "t");
    let ties = |l: &&Line| {
        l.height(given) <= height.max(1)
            && l.ties_letters(given)
            && !(by_time && l.sets && l.derivative.is_none())
            && !letters_of(&l.values, given).is_disjoint(&mine)
            && !(w.constant.is_some() && l.height(given) == 0 && l.says_nothing(given))
    };
    let mut ties = w.lines.iter().rev().flatten().filter(ties);
    let link = ties.next();
    let curve = link.into_iter().chain(ties).find(|l| l.height(given) == 0);
    if height == 0 && !link.is_some_and(|l| l.height(given) > 0) {
        return None;
    }
    let mut written_above = Vec::new();
    w.lines.iter().flatten().flat_map(|l| l.name_node.iter().chain(&l.values)).for_each(|n| rates(n, &mut written_above));

    // the letter that all of it is over
    let function = named.and_then(|n| given.get(&n.letter));
    let its_letter = |letter: &str| given.get(letter).and_then(|d| d.param.clone().or(d.over.clone()));
    let over = named
        .and_then(|n| n.variable.clone().or(n.param.clone()))
        .or_else(|| signs.first().map(|s| s.1.clone()))
        .or_else(|| written_here.iter().find_map(|r| r.1.clone().or_else(|| its_letter(&r.0))))
        .or_else(|| function.and_then(|d| changing(&letters_of([&d.body], given)).cloned()))
        .or_else(|| link.and_then(|l| l.values.iter().find_map(|n| {
            let (mut written, mut signs) = (Vec::new(), Vec::new());
            rates(n, &mut written);
            under_signs(n, &mut signs);
            signs.first().map(|s| s.1.clone()).or_else(|| written.iter().find_map(|r| r.1.clone()))
        })))
        // (y = u v and then y': of u, or of v?)
        .or_else(|| function.is_none().then(|| "x".into()))?;
    if given.contains_key(&over) {
        return None; // (x = sin u, and u' would hang on x again)
    }

    let mut nodes = here.to_vec();
    nodes.extend(link.iter().flat_map(|l| &l.values));
    let nodes = opened(&nodes, given);
    let all_rates: Vec<&(String, Option<String>)> = written_here.iter().chain(&written_above).collect();
    let unknown = |l: &str| l != over && l != "e" && !given.contains_key(l) && w.constant.as_deref() != Some(l);
    let mut things: Vec<Change> = Vec::new();
    let add = |things: &mut Vec<Change>, name: &str, function: bool, sure: bool| {
        if unknown(name) && !things.iter().any(|t| t.name == name) {
            things.push(Change { name: name.to_string(), over: over.clone(), function, sure });
        }
    };
    let mut its_calls = Vec::new();
    nodes.iter().for_each(|n| every_call(n, &mut its_calls));
    for c in &its_calls {
        let of_this = letter_name(c.inside).as_ref() == Some(&over);
        let has_a_rate = all_rates.iter().any(|r| r.0 == c.letter);
        let alone = nodes.iter().any(|n| stands_alone(n, &c.letter));
        if c.primes > 0 || (of_this && has_a_rate) || (!alone && (of_this || ["f", "g", "h", "F", "G", "H"].contains(&c.letter.as_str()))) {
            add(&mut things, &c.letter, true, true);
        }
    }
    for (letter, of) in &all_rates {
        if of.as_ref().is_none_or(|v| *v == over) {
            add(&mut things, letter, false, true);
        }
    }
    // dy/dx = dy/du * du/dx: y changes with u, and u with x
    for _ in 0..3 {
        for (letter, of) in &all_rates {
            if let Some(v) = of.as_ref().filter(|v| **v != over && *v != letter)
                && things.iter().any(|t| t.name == *v && t.over != *letter)
                && unknown(letter)
            {
                add(&mut things, letter, false, true);
                things.iter_mut().filter(|t| t.name == *letter && !t.function).for_each(|t| t.over = v.clone());
            }
        }
    }
    let tied = link.map(|l| letters_of(&l.values, given)).unwrap_or_default();
    let in_link = |l: &str| tied.contains(l) && (tied.contains(&over) || over == "t");
    let of_the_link = link.and_then(|l| given.get(&l.derivative.as_ref()?.letter));
    let of_a_letter = [function, of_the_link].into_iter().flatten().filter(|d| d.param.is_none()).map(|d| &d.body);
    let expressions: Vec<&Node> = signs.iter().map(|s| &s.0).chain(of_a_letter).collect();
    for expression in &expressions {
        let free = letters_of([*expression], given);
        if over == "x" && free.contains("y") {
            add(&mut things, "y", false, in_link("y"));
        }
        // nobody asks for dA/dt where nothing changes with t
        if !free.contains(&over) {
            free.iter().filter(|l| may_change(l)).for_each(|l| add(&mut things, l, false, over == "t" || in_link(l)));
        }
    }
    if tied.contains(&over) {
        // h after x^2 h = 32, and after x^2 h = V the h that the line is about; but only one of them,
        // and not where the line says itself what changes, as dV/dP does after P V = n R T
        let in_the_link = |l: &str| link.is_some_and(|k| k.values.iter().any(|n| uses(n, l, &Defs::new())));
        let mut along: Vec<&String> = tied.iter().filter(|l| unknown(l)).collect();
        // (with F = m v^2/r constant, dp/dv = -F r/v^2 has no m in it: that one was put in)
        let missing: Vec<&String> = along.iter().copied().filter(|l| !here.iter().any(|n| has_itself(n, l))).collect();
        if w.constant.is_some() && missing.len() == 1 {
            along = missing;
        }
        if along.len() > 1 {
            along.retain(|l| may_change(l));
        }
        if along.len() > 1 {
            let spoken = letters_of(expressions.iter().copied(), given);
            along.retain(|l| spoken.contains(*l));
        }
        if let ([one], false) = (&along[..], named.is_some_and(|n| in_the_link(&n.letter)) || things.iter().any(|t| in_the_link(&t.name))) {
            add(&mut things, one, false, true);
        }
    } else {
        tied.iter().filter(|l| may_change(l)).for_each(|l| add(&mut things, l, false, over == "t"));
    }
    if things.is_empty() || things.len() > 5 {
        return None;
    }
    // u before the y that changes with it
    things.sort_by(|a, b| (a.over != over).cmp(&(b.over != over)).then(a.name.cmp(&b.name)));
    let mut m = Moving { over, things, link, curve, height: height.max(1), defs: &w.defs, letters: BTreeSet::new() };
    let any = m.with_jets(HashMap::new(), &vec![[1.0; 3]; m.things.len()])?;
    let mut nodes = here.to_vec();
    nodes.extend(link.iter().chain(&curve).flat_map(|l| &l.values));
    m.letters = letters_of(nodes, &any.defs);
    m.letters.retain(|l| *l != m.over && !m.things.iter().any(|t| t.name == *l));
    Some(m)
}

/// Which number of a thing: what it is and how fast it changes. (2 is how fast that changes.)
const VALUE: usize = 0;
const RATE: usize = 1;
/// How many places are tried: those of DEFAULT_POINTS that are not far out, where a small slope
/// would be lost beside a large area.
const PLACES: usize = 18;
/// The numbers that some things would have to be for the line to be right.
enum Needed {
    /// the same everywhere
    Always(Vec<f64>),
    /// others at other places, or not only these
    Differs,
    Never,
}
/// The numbers that make all the rows true: 2a + 3b = 8 is the row 2, 3, 8. An empty list when
/// more than one set of numbers does, None when none does.
fn solve_rows(mut rows: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = rows[0].len() - 1;
    let size = rows.iter().flatten().fold(1e-3f64, |m, v| m.max(v.abs()));
    let mut done = 0;
    for column in 0..n {
        let Some(best) = (done..rows.len()).max_by(|a, b| rows[*a][column].abs().total_cmp(&rows[*b][column].abs())).filter(|r| rows[*r][column].abs() > 1e-6 * size) else { continue };
        rows.swap(done, best);
        for r in (0..rows.len()).filter(|r| *r != done) {
            let q = rows[r][column] / rows[done][column];
            for c in 0..=n {
                rows[r][c] -= q * rows[done][c];
            }
        }
        done += 1;
    }
    if rows[done..].iter().any(|row| row[n].abs() > 1e-5 * size) {
        return None;
    }
    Some(if done == n { (0..n).map(|c| rows[c][n] / rows[c][c]).collect() } else { vec![] })
}

impl Moving<'_> {
    fn with_jets(&self, mut vars: HashMap<String, f64>, jets: &[[f64; 3]]) -> Option<Place> {
        let mut defs = self.defs.clone();
        for (t, [value, rate, second]) in self.things.iter().zip(jets) {
            let middle = match self.things.iter().position(|u| u.name == t.over) {
                Some(u) => jets[u][VALUE],
                None => *vars.entry(t.over.clone()).or_insert(1.0),
            };
            let number = |v: f64| Box::new(Node::Num(v.to_string()));
            let along = || Box::new(Node::Bin { op: "-".into(), left: Box::new(Node::Var(t.over.clone())), right: number(middle) });
            let times = |a, b| Box::new(Node::Mul { left: a, right: b, explicit: true });
            let plus = |a, b| Box::new(Node::Bin { op: "+".into(), left: a, right: b });
            let body = plus(plus(number(*value), times(number(*rate), along())), times(number(second / 2.0), times(along(), along())));
            let slope = plus(number(*rate), times(number(*second), along()));
            for (order, body) in [body, slope, number(*second)].into_iter().enumerate() {
                let key = with_primes(&t.name, order as u8);
                defs.remove(&key);
                // (y' beside a u that changes with x is dy/dx, not dy/du)
                if order == 0 || t.over == self.over {
                    let param = t.function.then(|| t.over.clone());
                    defs.insert(key, Def { param, body: *body, itself: false, over: Some(t.over.clone()), at: 0, bare: true });
                }
            }
        }
        Some(Place { vars, defs })
    }
    fn scope<'b>(&self, place: &'b Place) -> Scope<'b> {
        Scope::new(place.vars.clone(), &place.defs, &self.over)
    }
    fn worked_out(&self, n: &Node, place: &Place) -> Option<f64> {
        value(n, &self.scope(place), &mut Flags::default()).ok().filter(|v| v.is_finite())
    }
    /// Its value there, or its slope.
    fn sloped(&self, n: &Node, place: &Place, slopes: u8) -> Option<f64> {
        if slopes == 0 {
            return self.worked_out(n, place);
        }
        slope_at(n, &self.over, &self.scope(place), slopes, &mut Flags::default()).ok().filter(|v| v.is_finite())
    }
    /// By how much the equation of this line is off, or the slopes of its two sides.
    fn off(&self, line: &Line, place: &Place, slopes: u8) -> Option<f64> {
        Some(self.sloped(&line.values[0], place, slopes)? - self.sloped(&line.values[1], place, slopes)?)
    }
    /// The number r with g(r) = 0, where g is a line.
    fn solve(g: impl Fn(f64) -> Option<f64>) -> Option<f64> {
        let (at0, at1) = (g(0.0)?, g(1.0)?);
        if (at1 - at0).abs() < 1e-7 * (1.0 + at0.abs()) {
            return None;
        }
        let r = -at0 / (at1 - at0);
        (g(r)?.abs() < 1e-5 * (1.0 + at0.abs() + at1.abs())).then_some(r)
    }
    fn is_given(&self, thing: usize, which: usize) -> bool {
        // (y' = -x/y gives y'' too)
        (which.min(RATE)..=which).any(|k| self.defs.contains_key(&with_primes(&self.things[thing].name, k as u8)))
    }

    /// Place number k. `with`: another number for something; `linked`: the equation above holds
    /// there; `on_curve`: also the one without derivatives does.
    fn place(&self, k: usize, with: &[(usize, usize, f64)], linked: bool, on_curve: OnCurve) -> Option<Place> {
        let pick = |a: usize, b: usize| OTHER_VALUES[(k * a + b) % OTHER_VALUES.len()];
        // (after x = 3 only there)
        let here = self.defs.get(&self.over).map_or(Some(picked(&self.over, DEFAULT_POINTS[k])), |d| number(&d.body))?;
        let mut vars = HashMap::from([(self.over.clone(), here)]);
        for (j, letter) in self.letters.iter().enumerate() {
            vars.insert(letter.clone(), picked(letter, pick(5, j * 7 + 3)));
        }
        // (with no more than that a line could be right by accident: value, rate and second slope
        // of each thing come from three different rows of numbers)
        let mut jets: Vec<[f64; 3]> = (0..self.things.len()).map(|j| [pick(5, j * 7 + 1).abs(), pick(7, j * 5 + 2), pick(11, j * 3 + 5)]).collect();
        let changed = |j: usize, which: usize| with.iter().find(|w| w.0 == j && w.1 == which).map(|w| w.2);
        for (j, t) in self.things.iter().enumerate() {
            if let Some(d) = self.defs.get(&t.name) {
                jets[j][VALUE] = number(&d.body)?;
            }
            jets[j][VALUE] = changed(j, VALUE).unwrap_or(jets[j][VALUE]);
        }
        if on_curve != OnCurve::No {
            let curve = self.curve?;
            let j = self.on_the_curve().find(|j| changed(*j, VALUE).is_none())?;
            // (a number in the place itself goes before the piece of a curve)
            let place = self.with_jets(vars.clone(), &jets)?;
            let there = std::cell::RefCell::new(self.scope(&place));
            let g = |v: f64| {
                there.borrow_mut().vars.insert(self.things[j].name.clone(), v);
                let side = |n: &Node| value(n, &there.borrow(), &mut Flags::default()).unwrap_or(f64::NAN);
                Ok(side(&curve.values[0]) - side(&curve.values[1]))
            };
            let from = |to: f64| if positive_ones(&self.things[j].name).is_some() { 1e-6 } else { -to };
            let near = |to: f64| roots(&g, from(to), to, 300, 50).ok().flatten().filter(|r| !r.is_empty());
            let places = near(15.0).or_else(|| near(60.0))?;
            let nearest = |a: &&f64, b: &&f64| (a.abs() - 1e-6 * a.signum()).total_cmp(&(b.abs() - 1e-6 * b.signum()));
            // (y = 0 for every x is not what an equation such as x y^2 = 3y is written for)
            jets[j][VALUE] = if on_curve == OnCurve::Any { places[k % places.len()] } else { *places.iter().filter(|y| y.abs() > 1e-9).min_by(nearest)? };
        }
        for which in RATE..=self.height as usize {
            for (j, t) in self.things.iter().enumerate() {
                for order in RATE..=which {
                    if let Some(d) = self.defs.get(&with_primes(&t.name, order as u8)) {
                        jets[j][which] = self.sloped(&d.body, &self.with_jets(vars.clone(), &jets)?, (which - order) as u8)?;
                    }
                }
                jets[j][which] = changed(j, which).unwrap_or(jets[j][which]);
            }
            // the equation itself says it, or its slopes do
            let Some(link) = [self.link, self.curve.filter(|_| on_curve != OnCurve::No)].into_iter().flatten().find(|l| linked && l.height(self.defs) as usize <= which) else { continue };
            let slopes = which as u8 - link.height(self.defs);
            let free = (0..self.things.len()).filter(|j| !self.is_given(*j, which) && changed(*j, which).is_none());
            let solved = free.rev().find_map(|j| {
                let r = Self::solve(|r| {
                    let mut jets = jets.clone();
                    jets[j][which] = r;
                    self.off(link, &self.with_jets(vars.clone(), &jets)?, slopes)
                })?;
                Some((j, r))
            });
            match solved {
                Some((j, r)) => jets[j][which] = r,
                None if self.off(link, &self.with_jets(vars.clone(), &jets)?, slopes)?.abs() < if which == RATE { 1e-6 } else { 1e-4 } => {}
                None => return None,
            }
        }
        self.with_jets(vars, &jets)
    }
    fn places(&self, with: &[(usize, usize, f64)], linked: bool, on_curve: OnCurve) -> Vec<Place> {
        (0..PLACES).filter_map(|k| self.place(k, with, linked, on_curve)).collect()
    }
    /// The letters that the curve could give a number for.
    fn on_the_curve(&self) -> impl Iterator<Item = usize> + '_ {
        let in_it = |name: &str| self.curve.is_some_and(|c| c.values.iter().any(|n| uses(n, name, self.defs)));
        (0..self.things.len()).filter(move |j| !self.things[*j].function && !self.is_given(*j, VALUE) && in_it(&self.things[*j].name))
    }
    /// The first two of these that are not equal at all the places.
    fn compared(&self, parts: &[&Node], places: &[Place]) -> R<Compared> {
        for (i, pair) in parts.windows(2).enumerate() {
            let Some(first) = places.first() else { return Ok(Compared { result: "unsure", ..Default::default() }) };
            let (fa, fb, _, _) = comparer(pair[0], pair[1], &first.defs)?;
            // (a rate that the equation above gives was measured)
            let fa: Fx = Box::new(move |s: &Scope, f: &mut Flags| {
                f.measured = true;
                fa(s, f)
            });
            let scopes: Vec<Scope> = places.iter().map(|p| self.scope(p)).collect();
            let out = compare_at(&fa, &fb, &scopes, 5)?;
            if out.result != "same" {
                return Ok(Compared { i, ..out });
            }
        }
        Ok(Compared::same())
    }

    fn apart(&self, pair: &[&Node], place: Option<Place>) -> Option<f64> {
        let place = place?;
        Some(self.worked_out(pair[0], &place)? - self.worked_out(pair[1], &place)?)
    }
    /// Does another number for this change by how much the two are apart?
    fn matters(&self, pair: &[&Node], thing: usize, which: usize, linked: bool) -> bool {
        !self.is_given(thing, which)
            && (0..6).any(|k| {
                let at = |v: f64| self.apart(pair, self.place(k, &[(thing, which, v)], linked, OnCurve::No));
                matches!((at(0.7), at(1.9)), (Some(a), Some(b)) if (a - b).abs() > 1e-5 * (1.0 + a.abs()))
            })
    }
    /// Is one rate multiplied by another, as in dA/dt = db/dt dh/dt? No derivative has that, whatever
    /// numbers are put in.
    fn multiplies_rates(&self, pair: &[&Node], linked: bool) -> bool {
        let free: Vec<usize> = (0..self.things.len()).filter(|j| !self.is_given(*j, RATE)).collect();
        let together = |i: usize, j: usize, k: usize| {
            let at = |a: f64, b: f64| self.apart(pair, self.place(k, &[(i, RATE, a), (j, RATE, b)], linked, OnCurve::No));
            matches!((at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0)), (Some(none), Some(a), Some(b), Some(both)) if (both - a - b + none).abs() > 1e-5 * (1.0 + both.abs()))
        };
        self.height as usize == RATE && free.iter().any(|i| free.iter().any(|j| i < j && (0..3).any(|k| together(*i, *j, k))))
    }
    /// How fast would these things have to change for the line to be right, whatever they are?
    fn needed_rates(&self, pair: &[&Node], these: &[usize], linked: bool) -> Needed {
        let n = these.len();
        // at one place x: an equation for the rates from each of some numbers for the things themselves
        let row = |k: usize, m: usize| {
            let values = (0..self.things.len()).filter(|j| !self.is_given(*j, VALUE)).map(|j| (j, VALUE, OTHER_VALUES[(k + m * (2 * j + 1) + j) % OTHER_VALUES.len()].abs()));
            let values: Vec<(usize, usize, f64)> = values.collect();
            let at = |one: Option<usize>| {
                let rates = these.iter().enumerate().map(|(i, j)| (*j, RATE, if one == Some(i) { 1.0 } else { 0.0 }));
                self.apart(pair, self.place(k, &values.iter().copied().chain(rates).collect::<Vec<_>>(), linked, OnCurve::No))
            };
            let none = at(None)?;
            (0..n).map(|i| Some(at(Some(i))? - none)).chain([Some(-none)]).collect::<Option<Vec<f64>>>()
        };
        let places: Vec<Vec<Vec<f64>>> = (0..PLACES).filter_map(|k| (0..n + 2).map(|m| row(k, m)).collect()).collect();
        let Some(found) = places.into_iter().map(solve_rows).collect::<Option<Vec<_>>>() else { return Needed::Never };
        let near = |a: &[f64], b: &[f64]| a.len() == n && b.len() == n && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4 * (1.0 + b.abs()));
        // (y'' = 2u'^2 + 2u u'' is no straight line in u')
        let right = |rates: &[f64]| {
            let with: Vec<(usize, usize, f64)> = these.iter().zip(rates).map(|(j, r)| (*j, RATE, *r)).collect();
            (0..PLACES).filter_map(|k| self.apart(pair, self.place(k, &with, linked, OnCurve::No))).all(|d| d.abs() < 1e-3)
        };
        match found.first() {
            Some(first) if found.len() >= 5 && found.iter().all(|other| near(other, first)) && right(first) => {
                Needed::Always(first.iter().map(|r| if r.abs() < 1e-4 { 0.0 } else { to_precision(*r, 5) }).collect())
            }
            _ => Needed::Differs,
        }
    }
    fn needed_value(&self, pair: &[&Node], thing: usize, linked: bool) -> Needed {
        let at = |k: usize, v: f64| self.apart(pair, self.place(k, &[(thing, VALUE, v)], linked, OnCurve::No));
        let g = |k: usize| roots(&|v| Ok(at(k, v).unwrap_or(f64::NAN)), -50.0, 50.0, 200, 10).ok().flatten();
        let right = |v: f64| {
            let apart: Vec<f64> = (0..PLACES).filter_map(|k| at(k, v)).collect();
            apart.len() >= 5 && apart.iter().all(|d| d.abs() < 1e-4)
        };
        let mut all = (0..3).find_map(|k| g(k).filter(|r| !r.is_empty())).unwrap_or_default();
        all.sort_by(|a, b| b.total_cmp(a));
        all.into_iter().find(|v| right(*v)).map_or(Needed::Never, |v| Needed::Always(vec![to_precision(v, 6)]))
    }
}

/// The line once more, now with what changes in it changing. None: nothing does, or that says no
/// more than `still`, where it was all taken for constant.
pub(super) fn when_they_change(line: &Line, w: &Working, next: bool, still: &R<Verdict>) -> R<Option<Verdict>> {
    let is_same = matches!(still, Ok(v) if v.verdict == "same");
    // a = d^2s/dt^2 is a new name, or says something about the a = dv/dt further up
    let named = line.name.as_ref().filter(|n| n.order == 0);
    let again = named.is_some_and(|n| w.defs.get(&n.letter).is_some_and(|d| !d.itself && d.at < usize::MAX && d.param == n.param));
    if line.kind != LineKind::Values || line.itself || (named.is_some() && !again) {
        return Ok(None);
    }
    // dA/dt = 0 is a question, or a mistake after A = pi r^2
    let asks = line.sets && !(is_same && line.derivative.as_ref().is_some_and(|n| !w.defs.contains_key(&with_primes(&n.letter, n.order))));
    let above = w.lines.last().filter(|_| next).and_then(|l| l.as_ref().ok());
    let goes_on = line.continues || (!line.whole && line.name.is_none());
    let before = above.filter(|a| goes_on && a.kind == LineKind::Values).and_then(|a| a.values.last());
    let parts: Vec<&Node> = before.into_iter().chain(&line.name_node).chain(&line.values).collect();
    if parts.len() < 2 {
        return Ok(None);
    }
    let given: Defs = w.defs.iter().filter(|(_, d)| d.at < usize::MAX).map(|(l, d)| (l.clone(), d.clone())).collect();
    let Some(m) = moving(line, &parts, w, &given) else { return Ok(None) };

    // what the line claims: that this is the derivative of something, or that one thing follows from another
    let mut written = Vec::new();
    line.name_node.iter().chain(&line.values).for_each(|n| rates(n, &mut written));
    let signs = parts.iter().filter(|n| differentiates(n)).count();
    let of_known = line.derivative.is_some() || again || written.iter().any(|r| given.contains_key(&r.0));
    let claims = signs > 0 || of_known || before.is_some();
    // (from P'(t) = k P(t) to P(t) = P(0) e^(k t) is no step of algebra)
    if !claims && (m.link.is_none() || (written.is_empty() && !is_same)) {
        return Ok(None);
    }
    let is_the_link = |l: &Line| m.link.is_some_and(|link| std::ptr::eq(l, link));
    let link_name = if above.is_some_and(is_the_link) { "the line above" } else { "a line further up" };

    let seen: Vec<&Change> = m.things.iter().filter(|t| parts.iter().any(|n| uses(n, &t.name, &given))).collect();
    let (functions, letters): (Vec<&Change>, Vec<&Change>) = seen.iter().partition(|t| t.function);
    let whatever = match (&functions[..], &letters[..]) {
        (_, [_, ..]) => format!(", when {}", they_change(&letters)),
        ([one], []) => format!(", whatever function {} is", one.name),
        ([], []) => String::new(),
        (many, []) => format!(", whatever functions {} are", and(&many.iter().map(|t| t.name.clone()).collect::<Vec<_>>())),
    };
    let sides = if parts.len() == 2 { "The two sides of this line are" } else { "The parts of this line are" };
    let derivative = line.derivative.as_ref().map(|d| format!("the {} of {} written above", nth_derivative(d.order), d.letter));

    // (what cannot be worked out here was no better before)
    let at_places = |linked: bool, on_curve: OnCurve| m.compared(&parts, &m.places(&[], linked, on_curve));
    let Ok(mut out) = at_places(false, OnCurve::No) else { return Ok(None) };
    let mut linked = false;
    if out.result == "same" {
        if is_same {
            return Ok(None);
        }
        return v(
            "same",
            match (&derivative, before) {
                (Some(d), _) => format!("Right: this is {d}{whatever}."),
                (None, Some(_)) => format!("{}{whatever}.", if line.continues { "Equal to the line above" } else { "Same as the line above" }),
                _ => format!("{sides} equal{whatever}."),
            },
        )
        .map(Some);
    }
    if m.link.is_some() {
        let Ok(mut with_link) = at_places(true, OnCurve::No) else { return Ok(None) };
        if with_link.result != "same"
            && let Some(j) = m.on_the_curve().next()
        {
            for on_curve in [OnCurve::Any, OnCurve::Nearest] {
                let Ok(there) = at_places(true, on_curve) else { return Ok(None) };
                if there.result == "same" && on_curve == OnCurve::Nearest {
                    return v("same", right_for_some(&m.things[j].name)).map(Some);
                }
                if there.result == "same" {
                    with_link = there;
                    break;
                }
            }
        }
        if with_link.result == "same" {
            return v("same", format!("Right: this follows from {link_name}{whatever}.")).map(Some);
        }
        if !claims {
            (linked, out) = (true, with_link);
        }
    }
    if out.result != "different" || again || (asks && still.is_ok()) {
        return Ok(None);
    }
    // dy/dt = 3 is something given or a question, unless the lines above leave only one number for it
    if let (Some(n), Some(name)) = (&line.name_node, &line.name)
        && letters_of(&line.values, &Defs::new()).is_empty()
    {
        let there: Vec<f64> = m.places(&[], true, OnCurve::No).iter().filter_map(|p| m.worked_out(n, p)).collect();
        if m.link.is_none() || there.len() < 5 || there.iter().any(|r| !same_side(*r, there[0], true)) {
            return Ok(None);
        }
        let its = m.things.iter().find(|t| t.name == name.letter && name.order == 1).map_or(format!("the {} of {}", nth_derivative(name.order), name.letter), Change::rate);
        return v("different", format!("Not what follows from {link_name}: there {its} is {}.", spoken_number(to_precision(there[0], 6)))).map(Some);
    }

    // It is not right. Was something left out, or put in without saying so?
    let pair = &parts[out.i..=out.i + 1];
    let claim: Vec<&Node> = if linked || before.is_some() {
        line.values.iter().collect()
    } else if derivative.is_some() || signs == 0 {
        parts[1..].to_vec()
    } else {
        parts.iter().copied().filter(|n| !differentiates(n)).collect()
    };
    let has_rate = |t: &Change| {
        let mut written = Vec::new();
        claim.iter().for_each(|n| rates(n, &mut written));
        written.iter().any(|r| r.0 == t.name)
    };
    let new = m.things.iter().find(|t| t.function && !linked && claim.iter().any(|n| uses(n, &t.name, &given)) && !opened(&parts[..1], &given).iter().any(|n| uses(n, &t.name, &Defs::new())) && signs == 0);
    if let Some(t) = new {
        return no(format!("{} is a function that no line above gives.", t.name));
    }
    let what = match (&derivative, before) {
        _ if linked => format!("Not what follows from {link_name}"),
        (Some(d), _) => format!("Not {d}"),
        (None, Some(_)) => (if line.continues { "Not equal to the line above" } else { "Not the same as the line above" }).to_string(),
        _ => format!("{sides} not equal"),
    };
    // after x + y = 10 the y of dA/dx = 10 + 2x was put in from there, not as a number
    let over_in = |nodes: &[&Node]| nodes.iter().any(|n| has_itself(n, &m.over));
    let from_the_curve = |t: &Change| {
        let on_it = m.curve.is_some_and(|c| c.values.iter().any(|n| uses(n, &m.over, &given)) && c.values.iter().any(|n| uses(n, &t.name, &given)));
        on_it && over_in(&claim) && !has_rate(t) && !claim.iter().any(|n| has_itself(n, &t.name))
    };
    if !is_same && !m.things.is_empty() && m.things.iter().all(from_the_curve) {
        return v("different", format!("{what}{whatever}.")).map(Some);
    }
    let missing: Vec<usize> = (0..m.things.len()).filter(|j| !has_rate(&m.things[*j]) && m.matters(pair, *j, RATE, linked)).collect();
    // (g(x) is not in h'(x) = f'(x) g'(x) any more, but nobody puts a number in for it and leaves g'(x))
    let at_a_number = derivative.is_none() && signs == 0 && of_known;
    let can_be_put_in = |j: usize| !m.things[j].function || at_a_number || missing.contains(&j);
    let mut gone: Vec<usize> =
        (0..m.things.len()).filter(|j| can_be_put_in(*j) && !claim.iter().any(|n| has_itself(n, &m.things[*j].name)) && m.matters(pair, *j, VALUE, linked)).collect();
    // on the curve x^2 + y^2 = 25 a number for y goes with one for x
    let on_a_curve = linked && m.link.is_some_and(|l| over_in(&l.values.iter().collect::<Vec<_>>()));
    if on_a_curve && over_in(&claim) {
        gone.clear();
    }
    let left_out = |js: &[usize]| {
        let these: Vec<&Change> = js.iter().map(|j| &m.things[*j]).collect();
        let (functions, letters): (Vec<&Change>, Vec<&Change>) = these.iter().partition(|t| t.function);
        let change = if letters.is_empty() { String::new() } else { format!("{}, and ", they_change(&letters)) };
        let rates: Vec<String> = letters.iter().chain(&functions).map(|t| t.rate()).collect();
        v("different", format!("{what}: {change}{} {} missing.", and(&rates), if rates.len() == 1 { "is" } else { "are" })).map(Some)
    };
    let only_if_still = |js: &[usize]| {
        let names: Vec<String> = js.iter().map(|j| m.things[*j].name.clone()).collect();
        no(format!("It is right only if {} {} not change with {}.", and(&names), if names.len() == 1 { "does" } else { "do" }, m.things[js[0]].over))
    };
    // (the r of a tank may stay as it is while the h changes; r(t) says that it changes)
    let meant = |js: &[usize]| js.iter().any(|j| !m.things[*j].sure) || (js.iter().all(|j| !m.things[*j].function) && m.things.iter().any(has_rate));
    if is_same {
        // with all of it standing still the line is right
        let js: Vec<usize> = if missing.is_empty() { (0..m.things.len()).filter(|j| !has_rate(&m.things[*j])).collect() } else { missing };
        return if js.is_empty() || meant(&js) { only_if_still(&if js.is_empty() { vec![0] } else { js }) } else { left_out(&js) };
    }
    let put_in = |missing: &[usize], gone: &[usize]| {
        let names: Vec<String> = gone.iter().map(|j| m.things[*j].name.clone()).chain(missing.iter().map(|j| m.things[*j].rate())).collect();
        no(format!("If a number was put in for {}, write it on a line above.", and(&names)))
    };
    if asks {
        return if missing.is_empty() { Ok(None) } else { put_in(&missing, &[]) };
    }
    // (2x + 2y y' = 0 has an x and 2 + 2y'^2 + 2y y'' = 0 has none, with no number put in)
    let one_step_on = !gone.is_empty() || m.link.is_some_and(|l| l.height(&given) == m.height);
    let over_gone = on_a_curve && !over_in(&claim) && !m.defs.contains_key(&m.over) && one_step_on;
    if over_gone {
        let names: Vec<String> = [m.over.clone()].into_iter().chain(gone.iter().map(|j| m.things[*j].name.clone())).collect();
        return no(format!("If a number was put in for {}, write it on a line above.", and(&names)));
    }
    let right_if = |names: Vec<String>, numbers: &[f64]| {
        let said: Vec<String> = names.iter().zip(numbers).map(|(n, v)| format!("{n} is {}", spoken_number(*v))).collect();
        no(format!("It is right if {}, which no line above says.", and(&said)))
    };
    let wrong = || v("different", format!("{what}{whatever}.")).map(Some);
    if !missing.is_empty() {
        return match m.needed_rates(pair, &missing, linked) {
            Needed::Always(r) if r.iter().all(|r| *r == 1.0) => left_out(&missing),
            Needed::Always(r) if r.iter().all(|r| *r == 0.0) && meant(&missing) => only_if_still(&missing),
            Needed::Always(r) if r.iter().all(|r| *r == 0.0 || *r == 1.0) && !meant(&missing) => left_out(&missing),
            Needed::Always(r) => right_if(missing.iter().map(|j| m.things[*j].rate()).collect(), &r),
            Needed::Differs => put_in(&missing, &[]),
            Needed::Never if gone.is_empty() => wrong(),
            Needed::Never => put_in(&missing, &gone),
        };
    }
    match &gone[..] {
        [] => wrong(),
        [j] => match m.needed_value(pair, *j, linked) {
            Needed::Always(r) => right_if(vec![m.things[*j].name.clone()], &r),
            _ => wrong(),
        },
        _ if m.multiplies_rates(pair, linked) => wrong(),
        many => put_in(&[], many),
    }
}
fn differentiates(n: &Node) -> bool {
    let mut signs = Vec::new();
    under_signs(n, &mut signs);
    !signs.is_empty()
}
