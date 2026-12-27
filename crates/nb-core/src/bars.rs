//! Bars and round brackets in an equation, written so that MathCAT does not have to guess.
//!
//! | is the same sign on both sides, so MathCAT guesses which bars belong together, and 2|x|^2 was "2 divides
//! x vertical line squared". Here each pair becomes a group with a left and a right bar. Around a set it is
//! "size of" (|A| was "determinant of"). And (a, b) beside = or ∈ was always "the interval from a to b", also
//! where only a pair or a point can be meant. What is drawn stays the same.
use crate::tex::{leaf_text, pieces};

/// One thing in a row, and what the signs beside it need to know about it.
#[derive(Clone, Default)]
struct Item {
    mathml: String,
    kind: Kind,
    shape: Shape,
    /// The letter it is, also with something small beside it: v, P_1.
    letter: Option<char>,
    /// It is written as a set: A, V_1, {1, 2}, ∅.
    set: bool,
    /// It is the size of one, also with a power.
    size: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
    /// x, 2, a fraction, (...)
    #[default]
    Thing,
    /// + − ∑, or the mark after the name of a function: something has to follow it.
    Sign,
    /// = < ∈ , ⟹ and words: never inside an absolute value.
    Relation,
    /// A plain bar, also with a power.
    Bar,
    Space,
}

#[derive(Clone, Default)]
enum Shape {
    #[default]
    Other,
    /// (...), and what is in it when that is two things with a comma: whether both are capital letters.
    Round(Option<bool>),
    /// |...|, and what is between the bars.
    Bars(String),
    /// \left. ... \right|, with a name for what is before the bar.
    BeforeBar(String),
    /// \left[ ... \right], with a name for what is in it.
    Square(String),
    /// The ] of [ ... ]_0^1 with its two limits named; its [ stands earlier in the row.
    Limits(String),
    /// A bar with a power: the tag before it, and all that follows it.
    Power(String, String),
}

const LEFT: &str = r#"<mo fence="true" form="prefix" stretchy="false">|</mo>"#;
const RIGHT: &str = r#"<mo fence="true" form="postfix" stretchy="false">|</mo>"#;

/// The MathML of an equation (up to its annotation) with its bars in pairs, and pairs that are no intervals.
pub(crate) fn bars_and_pairs(mathml: &str) -> String {
    let sets = mathml.contains(['∪', '∩', '∖']);
    // the elements that are open here, each with what it holds so far
    let mut open: Vec<(&str, Vec<Item>)> = vec![("", vec![])];
    for piece in pieces(mathml) {
        let closes = piece.starts_with("</");
        let item = if closes && open.len() > 1 {
            let (tag, items) = open.pop().unwrap_or_default();
            element(tag, items, piece, &open, sets)
        } else if closes || piece.ends_with("/>") || piece.contains("</") {
            leaf(piece)
        } else {
            open.push((piece, vec![]));
            continue;
        };
        if let Some((_, row)) = open.last_mut() {
            row.push(item);
        }
    }
    // (<math> and <semantics> are closed after the annotation)
    open.iter().map(|(tag, items)| format!("{tag}{}", text(items))).collect()
}

fn text(items: &[Item]) -> String {
    items.iter().map(|i| i.mathml.as_str()).collect()
}

fn leaf(piece: &str) -> Item {
    const RELATIONS: &str = "=≠<>≤≥≈≡≢∼≅∝∈∉∋⊂⊃⊆⊇⊄⊅⊈⊉∣∤∥⊥∀∃∄∧∨∴∵:;,|";
    let shown = leaf_text(piece);
    let mut chars = shown.chars();
    let one = chars.next().filter(|_| chars.next().is_none());
    let arrow = |c: char| ('\u{2190}'..='\u{21ff}').contains(&c) || ('\u{27f0}'..='\u{27ff}').contains(&c);
    let kind = if shown.is_empty() {
        Kind::Space
    } else if piece.starts_with("<mtext") {
        Kind::Relation
    } else if shown == "|" && (piece.starts_with("<mi") || piece.starts_with("<mo fence=") && !piece.contains("form=")) {
        Kind::Bar
    } else if !piece.starts_with("<mo") || piece.contains("form=\"postfix\"") || one.is_some_and(|c| "!′…⋯%°".contains(c)) {
        Kind::Thing
    } else if ["&lt;", "&gt;"].contains(&shown) || one.is_some_and(|c| !piece.contains("form=") && (RELATIONS.contains(c) || arrow(c))) {
        Kind::Relation
    } else {
        Kind::Sign
    };
    let set = one.is_some_and(|c| kind == Kind::Thing && c.is_uppercase() || "∅⋃⋂".contains(c));
    Item { mathml: piece.into(), kind, letter: one.filter(|c| kind == Kind::Thing && c.is_alphabetic()), set, ..Item::default() }
}

/// A whole element, as one thing in the row it stands in (the last of `around`).
fn element(tag: &str, items: Vec<Item>, end: &str, around: &[(&str, Vec<Item>)], sets: bool) -> Item {
    let name = tag.trim_start_matches('<').split([' ', '>']).next().unwrap_or("");
    let whole = |items: &[Item]| format!("{tag}{}{end}", text(items));
    if !["mrow", "mstyle", "mtd", "msqrt", "menclose", "mpadded", "mphantom"].contains(&name) {
        let mut it = Item { mathml: whole(&items), ..Item::default() };
        let (Some(base), Some(small)) = (items.first(), items.get(1)) else { return it };
        match (name, base.kind, &base.shape) {
            ("msup", Kind::Bar, _) => {
                it.kind = Kind::Bar;
                it.shape = Shape::Power(tag.into(), format!("{}{end}", text(&items[1..])));
            }
            ("msub" | "msubsup", _, Shape::BeforeBar(before)) => {
                let (names, at): (&str, String) = match &items[1..] {
                    [a, b] => ("$x,$a,$b", format!(r#"<mrow arg="a">{}</mrow><mrow arg="b">{}</mrow>"#, a.mathml, b.mathml)),
                    at => ("$x,$a", format!(r#"<mrow arg="a">{}</mrow>"#, text(at))),
                };
                it.mathml = format!(r#"<{name} intent="evaluate({names})">{before}{at}{end}"#);
            }
            // [x^3/3]_0^1 is the same as with a bar; its inside was not said at all. ([x]_R is a class.)
            ("msubsup", _, Shape::Square(inside)) if items.len() == 3 => {
                let [a, b] = [&items[1].mathml, &items[2].mathml];
                it.mathml = format!(r#"<msubsup intent="evaluate($x,$a,$b)">{inside}<mrow arg="a">{a}</mrow><mrow arg="b">{b}</mrow>{end}"#);
            }
            ("msubsup", _, _) if items.len() == 3 && base.mathml.starts_with("<mo") && leaf_text(&base.mathml) == "]" => {
                let [a, b] = [&items[1].mathml, &items[2].mathml];
                it.shape = Shape::Limits(format!(r#"{tag}{}<mrow arg="a">{a}</mrow><mrow arg="b">{b}</mrow>{end}"#, base.mathml));
            }
            ("msub" | "msup" | "msubsup" | "munder" | "munderover" | "mover", kind, _) => {
                // lim with its x → 0 below it is a sign too
                let word = leaf_text(&base.mathml).len() > 1 && base.letter.is_none() && base.mathml.starts_with("<mi");
                it.kind = if kind == Kind::Sign || word && name.starts_with("munder") { Kind::Sign } else { Kind::Thing };
                it.letter = base.letter;
                it.size = base.size;
                it.set = base.set && match name {
                    // R_n is the rest of a series and E_T the error of a rule: numbers
                    "msub" | "msubsup" => !(matches!(base.letter, Some('R' | 'E')) && small.letter.is_some()),
                    "mover" => ["‾", "¯", "ˉ"].contains(&leaf_text(&small.mathml)),
                    _ => true,
                };
            }
            _ => {}
        }
        return it;
    }
    let begins = |i: &Item| i.mathml.starts_with(r#"<mo fence="true" form="prefix""#);
    let mut items = between_limits(say_times(pair_bars(items, sets)));
    if !around.iter().any(|(_, row)| row.first().is_some_and(begins)) && !items.first().is_some_and(begins) {
        items = mark_pairs(items);
    }
    let mut it = match &items[..] {
        [one] if one.kind != Kind::Bar => one.clone(),
        _ => Item::default(),
    };
    it.mathml = whole(&items);
    if name == "menclose" {
        it.set = tag.contains(r#"notation="top""#) && is_set(&items.iter().collect::<Vec<_>>(), sets);
    }
    let [first, inside @ .., last] = &items[..] else { return it };
    if !begins(first) || !last.mathml.starts_with(r#"<mo fence="true" form="postfix""#) {
        return it;
    }
    let refs: Vec<&Item> = inside.iter().collect();
    match (leaf_text(&first.mathml), leaf_text(&last.mathml)) {
        ("|", "|") if is_set(&refs, sets) => it = in_bars([&first.mathml, &last.mathml], inside, sets),
        ("|", "|") => it.shape = Shape::Bars(text(inside)),
        ("", "|") => it.shape = Shape::BeforeBar(format!(r#"{tag}{}<mrow arg="x">{}</mrow>{}{end}"#, first.mathml, text(inside), last.mathml)),
        ("[", "]") => it.shape = Shape::Square(format!(r#"{tag}{}<mrow arg="x">{}</mrow>{}{end}"#, first.mathml, text(inside), last.mathml)),
        ("{", "}") => it.set = true,
        ("(", ")") => {
            let things: Vec<&[Item]> = inside.split(|i| leaf_text(&i.mathml) == ",").collect();
            let capital = |t: &[Item]| matches!(t, [one] if one.set && one.letter.is_some());
            it.shape = Shape::Round((things.len() == 2).then(|| things.iter().all(|t| capital(t))));
            it.set = is_set(&refs, sets);
        }
        _ => {}
    }
    it
}

/// Whether what stands here is written as a set: A, V_1, {1, 2}, ∅, A ∪ B, P(A), V(G), N(v).
fn is_set(items: &[&Item], sets: bool) -> bool {
    let is = |i: &Item, signs: &str| !leaf_text(&i.mathml).is_empty() && signs.contains(leaf_text(&i.mathml));
    // A − B is a set only where the equation has ∪ or ∩ too: |L − M| is a distance
    let joins = |i: &&Item| is(i, if sets { "×⊕△−" } else { "×⊕△" });
    match items {
        [one] => one.set && one.kind == Kind::Thing,
        [f, of] if matches!(of.shape, Shape::Round(_)) => f.kind == Kind::Thing && f.letter.is_some_and(|c| of.set || "N𝒫".contains(c)),
        [] => false,
        [first, ..] => {
            first.kind == Kind::Sign && first.set // ⋃ with its i = 1 to n
                || items.iter().any(|i| is(i, "∪∩∖"))
                || items.iter().any(joins) && items.split(joins).all(|part| is_set(part, sets))
        }
    }
}

/// What is between two bars, as a group with a left and a right bar.
fn in_bars([left, right]: [&str; 2], inside: &[Item], sets: bool) -> Item {
    let inner: Vec<&Item> = inside.iter().filter(|i| i.kind != Kind::Space).collect();
    if let [Item { shape: Shape::Bars(v), .. }] = inner[..] {
        return Item { mathml: format!("<mrow>{}{v}{}</mrow>", left.replace('|', "‖"), right.replace('|', "‖")), ..Item::default() }; // ||v||
    }
    let between = text(inside);
    let size = is_set(&inner, sets);
    let mathml = if size {
        format!(r#"<mrow intent="size-of:prefix($a)">{left}<mrow arg="a">{between}</mrow>{right}</mrow>"#)
    } else {
        format!("<mrow>{left}{between}{right}</mrow>")
    };
    Item { mathml, shape: Shape::Bars(between), size, ..Item::default() }
}

/// 2|E| and |V|(|V| − 1): beside words of ours MathCAT says "times" only sometimes. A sign of its own, which
/// is not drawn, says it once.
fn say_times(items: Vec<Item>) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::with_capacity(items.len());
    for item in items {
        // (3! is a sign after a number, no factor)
        let factor = item.kind == Kind::Thing && !item.mathml.starts_with("<mo");
        if factor && out.iter().rfind(|i| i.kind != Kind::Space).is_some_and(|i| i.kind == Kind::Thing && (i.size || item.size)) {
            out.push(Item { mathml: "<mo intent=\"times\">\u{2062}</mo>".into(), kind: Kind::Space, ..Item::default() });
        }
        out.push(item);
    }
    out
}

/// [ ... ]_0^1 written with plain brackets: from its [ on one group, "evaluated at".
fn between_limits(mut items: Vec<Item>) -> Vec<Item> {
    while let Some(end) = items.iter().position(|i| matches!(i.shape, Shape::Limits(_))) {
        let Shape::Limits(close) = std::mem::take(&mut items[end].shape) else { break };
        let bracket = |i: &Item, sign: &str| i.mathml.starts_with("<mo") && leaf_text(&i.mathml) == sign;
        // (a [ inside that has its own ] is not the one)
        let mut open = 0;
        let start = (0..end).rev().find(|&k| {
            open += bracket(&items[k], "]") as i32 - bracket(&items[k], "[") as i32;
            open < 0
        });
        let Some(start) = start.filter(|&k| k + 1 < end) else { continue };
        let mathml = format!(r#"<mrow intent="evaluate($x,$a,$b)">{}<mrow arg="x">{}</mrow>{close}</mrow>"#, items[start].mathml, text(&items[start + 1..end]));
        items.splice(start..=end, [Item { mathml, ..Item::default() }]);
    }
    items
}

#[derive(Clone, Copy, PartialEq)]
enum Bar {
    Closes,
    Opens,
    Alone,
}

/// The plain bars of a row in pairs. A bar that belongs to no other stays as it is.
fn pair_bars(items: Vec<Item>, sets: bool) -> Vec<Item> {
    let at: Vec<usize> = (0..items.len()).filter(|&i| items[i].kind == Kind::Bar).collect();
    // (no equation has a hundred; the work grows with the square of their number)
    if !(2..=100).contains(&at.len()) {
        return items;
    }
    let mut plan = plan(&items, &at).into_iter();
    let mut levels: Vec<Vec<Item>> = vec![vec![]];
    for item in items {
        let what = if item.kind == Kind::Bar { plan.next() } else { None };
        if what == Some(Bar::Opens) {
            levels.push(vec![]);
            continue;
        }
        let item = if what == Some(Bar::Closes) {
            let inside = levels.pop().unwrap_or_default();
            let group = in_bars([LEFT, RIGHT], &inside, sets);
            match item.shape {
                Shape::Power(tag, rest) => Item { mathml: format!("{tag}{}{rest}", group.mathml), size: group.size, ..Item::default() },
                _ => group,
            }
        } else {
            item
        };
        if let Some(row) = levels.last_mut() {
            row.push(item);
        }
    }
    levels.into_iter().flatten().collect()
}

/// What each bar of a row does, so that as few as possible stay alone. |x|y|z| can be read in two ways: a bar
/// closes where it can.
fn plan(items: &[Item], at: &[usize]) -> Vec<Bar> {
    const NEVER: usize = usize::MAX / 2;
    let n = at.len();
    // what stands before the first bar, between each two, and after the last, without spaces
    let gap = |k: usize| {
        let (from, to) = (if k == 0 { 0 } else { at[k - 1] + 1 }, if k == n { items.len() } else { at[k] });
        items[from..to].iter().map(|i| i.kind).filter(|k| *k != Kind::Space).collect::<Vec<_>>()
    };
    let gaps: Vec<Vec<Kind>> = (0..=n).map(gap).collect();
    // least[k][depth][opened]: how few of the bars from the k-th on stay alone, when so many are open here,
    // and the bar before was an opening one
    let mut least = vec![vec![[NEVER; 2]; n + 2]; n + 1];
    least[n][0] = [0, 0];
    let choices = |least: &[Vec<[usize; 2]>], k: usize, depth: usize, opened: usize| {
        let (before, after) = (&gaps[k], &gaps[k + 1]);
        let wall = after.contains(&Kind::Relation);
        let side_by_side = k > 0 && before.is_empty();
        let closes = depth > 0 && (depth == 1 || !wall) && if side_by_side { opened == 0 } else { before.last() == Some(&Kind::Thing) };
        let opens = !wall && !matches!(items[at[k]].shape, Shape::Power(..)) && (!after.is_empty() || k + 1 < n);
        [
            (if closes { least[k + 1][depth - 1][0] } else { NEVER }, Bar::Closes),
            (if opens { least[k + 1][depth + 1][1] } else { NEVER }, Bar::Opens),
            (if depth == 0 { least[k + 1][0][0] + 1 } else { NEVER }, Bar::Alone),
        ]
    };
    for k in (0..n).rev() {
        for depth in 0..=k {
            for opened in 0..2 {
                least[k][depth][opened] = choices(&least, k, depth, opened).iter().map(|c| c.0).min().unwrap_or(NEVER);
            }
        }
    }
    let (mut depth, mut opened) = (0, 0);
    (0..n)
        .map(|k| {
            // (the first of equal ones)
            let what = choices(&least, k, depth, opened).into_iter().min_by_key(|c| c.0).map_or(Bar::Alone, |c| c.1);
            (depth, opened) = match what {
                Bar::Closes => (depth - 1, 0),
                Bar::Opens => (depth + 1, 1),
                Bar::Alone => (depth, 0),
            };
            what
        })
        .collect()
}

/// An invisible mark in one group with each (a, b) that is a pair or a point: directly beside = or ∈ MathCAT
/// calls it an interval. Where it can be one, as in I = (0, 1), it stays one.
fn mark_pairs(mut items: Vec<Item>) -> Vec<Item> {
    let shown = |k: Option<usize>| k.map_or("", |k| leaf_text(&items[k].mathml));
    let before = |i: usize| (0..i).rev().find(|&k| items[k].kind != Kind::Space);
    let after = |i: usize| (i + 1..items.len()).find(|&k| items[k].kind != Kind::Space);
    let round = |k: usize| matches!(items[k].shape, Shape::Round(_));
    let joined = |k: usize| ["∪", "∩"].contains(&shown(before(k))) || ["∪", "∩"].contains(&shown(after(k)));
    let pair = |k: usize| matches!(items[k].shape, Shape::Round(Some(_))) && !joined(k);
    // f(a, b): what a function is given
    let given = |k: usize| before(k).is_some_and(|f| items[f].kind == Kind::Thing || shown(Some(f)) == "\u{2061}");
    let names_a_point = |k: usize| items[k].letter.is_some_and(|c| c.is_lowercase() || c == 'P' || c == 'Q');
    // the left side of = is a point or a vector: v, P_1, r(t), (x, y)
    let point = |k: usize| if round(k) { if given(k) { before(k).is_some_and(names_a_point) } else { pair(k) } } else { names_a_point(k) };
    let sure = |i: usize| {
        let (left, right) = (before(i), after(i));
        let value = right.and_then(after).is_some_and(|k| items[k].mathml.starts_with("<mn") || pair(k));
        let capitals = matches!(items[i].shape, Shape::Round(Some(true)));
        shown(right) == "∈" || shown(right) == "=" && value || shown(left) == "=" && (capitals || left.and_then(before).is_some_and(point))
    };
    let pairs: Vec<usize> = (0..items.len()).filter(|&i| pair(i) && !given(i) && sure(i)).collect();
    for i in pairs {
        items[i].mathml = format!("<mrow>{}<mo>\u{2063}</mo></mrow>", items[i].mathml);
    }
    items
}

#[cfg(test)]
mod tests {
    use crate::tex::{latex_to_speech_mathml, leaf_text, pieces};

    fn said(latex: &str) -> String {
        latex_to_speech_mathml(latex, false).unwrap().split("<annotation").next().unwrap().to_string()
    }
    /// The bars as MathCAT is given them: [x] for two that belong together, #[A] for the size of a set, * for a
    /// "times" that is said, ‖v‖ for a norm, | for a bar alone; ^ stands before what has a power.
    fn bars(latex: &str) -> String {
        let m = said(latex);
        let mut out = String::new();
        for p in pieces(&m) {
            match leaf_text(p) {
                _ if p.starts_with("<msup") => out.push('^'),
                _ if p.starts_with("<mrow intent=\"size-of:prefix($a)\"") => out.push('#'),
                _ if p == "<mo intent=\"times\">\u{2062}</mo>" => out.push('*'),
                "|" if p.contains("form=\"prefix\"") => out.push('['),
                "|" if p.contains("form=\"postfix\"") => out.push(']'),
                t => out.push_str(t.trim_matches('\u{2061}')),
            }
        }
        out.replace("&lt;", "<").replace("&gt;", ">").replace('\u{a0}', " ")
    }
    fn check(show: fn(&str) -> String, cases: &[(&str, &str)]) {
        let wrong: Vec<String> = cases.iter().filter(|(l, want)| show(l) != *want).map(|(l, want)| format!("{l}\n  wanted {want}\n  got    {}", show(l))).collect();
        assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    #[test]
    fn plain_bars_are_paired() {
        check(bars, &[
            (r"|x|", "[x]"),
            (r"2|x|^2", "2^[x]2"),
            (r"M|x - a|^{n+1}", "M^[x−a]n+1"),
            (r"\frac{1}{2}m|v|^2", "12m^[v]2"),
            (r"|x - 2||x + 2|", "[x−2][x+2]"),
            (r"x|x|", "x[x]"),
            (r"e^{-|x|}", "^e−[x]"),
            (r"\frac{|x|}{x}", "[x]x"),
            (r"\ln|\sec x + \tan x| + C", "ln[secx+tanx]+C"),
            (r"||x| - 2|", "[[x]−2]"),
            (r"|x + |x||", "[x+[x]]"),
            (r"|1 - 2|x||", "[1−2[x]]"),
            (r"|1 - 2|x - 1|| + |x|", "[1−2[x−1]]+[x]"),
            (r"||a| - |b|| \le |a - b|", "[[a]−[b]]≤[a−b]"),
            (r"|\sum |a_n||", "[∑[an]]"),
            (r"|\lim_{x \to 0} |x||", "[limx→0[x]]"),
            (r"|x_1 + \dots|", "[x1+…]"),
            (r"|x|, |y|", "[x],[y]"),
            (r"|f'(x)|", "[^f′(x)]"),
        ]);
    }

    #[test]
    fn two_bars_side_by_side_are_a_norm() {
        check(bars, &[(r"||v||", "‖v‖"), (r"2||v||^2", "2^‖v‖2"), (r"\frac{1}{||u + v||}", "1‖u+v‖"), (r"||u|| \, ||v||", "‖u‖‖v‖")]);
    }

    #[test]
    fn a_bar_that_belongs_to_no_other_is_left_alone() {
        check(bars, &[
            (r"a | b", "a|b"),
            (r"\{x | x > 0\}", "{x|x>0}"),
            (r"\{x | |x| < 2\}", "{x|[x]<2}"),
            (r"P(A|B)", "P(A|B)"),
            // = , and ⟹ are never inside an absolute value: these bars are "divides"
            (r"a|b \implies a|bc", "a|b⟹a|bc"),
            (r"a|b, b|c", "a|b,b|c"),
            (r"a|b \text{ and } b|c", "a|b and b|c"),
            (r"x^2|_0^1", "^x2|01"),
            (r"\ln|x| |_1^2", "ln[x]|12"),
            (r"|x| = 3 | y", "[x]=3|y"),
        ]);
        // a thousand of them are answered at once, and none is lost
        let many = "|x".repeat(1000);
        assert_eq!(bars(&many).chars().filter(|c| "|[]".contains(*c)).count(), 1000);
    }

    #[test]
    fn a_set_has_a_size() {
        check(bars, &[
            (r"|A| = 5", "#[A]=5"),
            (r"|A \cup B| = |A| + |B| - |A \cap B|", "#[A∪B]=#[A]+#[B]−#[A∩B]"),
            (r"\sum_{v \in V} \deg(v) = 2|E|", "∑v∈Vdeg(v)=2*#[E]"),
            (r"|A||B|", "#[A]*#[B]"),
            (r"|A \times B| = |A| \cdot |B|", "#[A×B]=#[A]⋅#[B]"),
            (r"|P(A)| = 2^{|A|}", "#[P(A)]=^2#[A]"),
            (r"3|A|^2", "3*^#[A]2"),
            (r"|V|(|V| - 1)", "#[V]*(#[V]−1)"),
            (r"(n - 1)|A| x", "(n−1)*#[A]*x"),
            (r"|A|! + |B| \text{ of them}", "#[A]!+#[B] of them"),
            (r"|\mathcal{P}(\mathcal{P}(A))|", "#[𝒫(𝒫(A))]"),
            (r"|V(G)|", "#[V(G)]"),
            (r"\deg(v) = |N(v)|", "deg(v)=#[N(v)]"),
            (r"|f(A)| \le |A|", "#[f(A)]≤#[A]"),
            (r"|\{1, 2, 3\}| = 3", "#[{1,2,3}]=3"),
            (r"|\emptyset| = 0", "#[∅]=0"),
            (r"|V_1| = |V_2|", "#[V1]=#[V2]"),
            (r"|A^c| + |A'| + |\overline{A}| + |\bar{A}|", "#[^Ac]+#[^A′]+#[A]+#[A‾]"),
            (r"|A \setminus B|", "#[A∖B]"),
            (r"|A \oplus B|", "#[A⊕B]"),
            (r"|(A \cup B)^c|", "#[^(A∪B)c]"),
            (r"|\bigcup_{i=1}^{n} A_i|", "#[⋃i=1nAi]"),
            (r"|\mathbb{N}|", "#[ℕ]"),
            (r"\left|A\right| = 2\left|B\right|", "#[A]=2*#[B]"),
            // A - B is a set where ∪ or ∩ stands beside it
            (r"|A - B| = |A| - |A \cap B|", "#[A−B]=#[A]−#[A∩B]"),
        ]);
    }

    #[test]
    fn a_number_has_an_absolute_value() {
        check(bars, &[
            (r"|A - B|", "[A−B]"),
            (r"|L - M| < \varepsilon", "[L−M]<ε"),
            (r"|f(x) - L|", "[f(x)−L]"),
            (r"|F(x)|", "[F(x)]"),
            // the rest of a series, the error of a rule
            (r"|R_n| \le |a_{n+1}|", "[Rn]≤[an+1]"),
            (r"|E_T|", "[ET]"),
            (r"|R_n(x)|", "[Rn(x)]"),
            (r"|\vec{F}|", "[F→]"),
            (r"|AB|", "[AB]"),
            (r"|\det(A)|", "[det(A)]"),
            (r"|\sin x|", "[sinx]"),
            (r"|-3|", "[−3]"),
        ]);
    }

    /// The brackets, with · where a mark keeps MathCAT from calling them an interval.
    fn marks(latex: &str) -> String {
        let m = said(latex);
        pieces(&m).iter().map(|p| leaf_text(p).replace('\u{2063}', "·").replace('\u{2061}', "")).collect()
    }

    #[test]
    fn a_pair_is_not_an_interval() {
        check(marks, &[
            (r"(a, b) \in R", "(a,b)·∈R"),
            (r"(a, b) \in R \land (b, c) \in R", "(a,b)·∈R∧(b,c)·∈R"),
            (r"G = (V, E)", "G=(V,E)·"),
            (r"G_1 = (V_1, E_1)", "G1=(V1,E1)·"),
            (r"(a, b) = (c, d)", "(a,b)·=(c,d)·"),
            (r"(a, b) = 1", "(a,b)·=1"),
            (r"P = (2, 3)", "P=(2,3)·"),
            (r"P_0 = (x_0, y_0)", "P0=(x0,y0)·"),
            (r"v = (3, 4)", "v=(3,4)·"),
            (r"\vec{v} = (3, 4)", "v→=(3,4)·"),
            (r"r(t) = (\cos t, \sin t)", "r(t)=(cost,sint)·"),
        ]);
    }

    #[test]
    fn an_interval_stays_one() {
        for latex in [
            r"x \in (a, b)",
            r"I = (0, 1)",
            r"D = (0, 2) \cup (3, 4)",
            r"D_f = (0, 5)",
            r"D(f) = (0, 5)",
            r"\text{domain} = (0, 5)",
            r"\mathbb{R} = (-\infty, \infty)",
            r"(0, 2) = (0, 1] \cup (1, 2)",
            r"(0, 2) = (0, 1) \cup [1, 2)",
            r"(a, b) = \{x \mid a < x < b\}",
            r"(a, b) \subseteq [c, d]",
            r"f(a, b) = 3",
            // inside { } nothing is called an interval, and a mark there would spoil "such that"
            r"\{(a, b) \in R \mid a < b\}",
        ] {
            assert!(!marks(latex).contains('·'), "{latex}: {}", marks(latex));
        }
    }

    /// A web page is drawn from this MathML too: apart from groups and what is only said, it is the same.
    /// (A power stands on the whole group, not on its right bar.)
    #[test]
    fn the_same_is_drawn() {
        let drawn = |m: &str| {
            let bare = m.split("<annotation").next().unwrap_or("").replace("<mrow>", "").replace("</mrow>", "").replace("<mo>\u{2063}</mo>", "");
            let bare = [r#" intent="evaluate($x,$a,$b)""#, r#" intent="evaluate($x,$a)""#, r#"<mrow intent="size-of:prefix($a)">"#, "<mo intent=\"times\">\u{2062}</mo>", r#"<mrow arg="a">"#, r#"<mrow arg="b">"#, r#"<mrow arg="x">"#]
                .iter().fold(bare, |m, said| m.replace(said, ""));
            ["prefix", "postfix"].iter().fold(bare, |m, side| m.replace(&format!(r#"<mo fence="true" form="{side}" stretchy="false">|</mo>"#), "<mi>|</mi>"))
        };
        for latex in [
            r"2|x| + ||x| - 2|",
            r"\left. \frac{x^3}{3} \right|_0^2 = \frac{8}{3}",
            r"\left.\frac{dy}{dx}\right|_{x=a} = f'(a)",
            r"\left|\bigcup_{i=1}^{n} A_i\right| \le \sum_{i=1}^{n} |A_i|",
            r"3|A| + 2\left|\frac{x}{2}\right|",
            r"G = (V, E), \quad (a, b) \in R",
        ] {
            assert_eq!(drawn(&said(latex)), drawn(&crate::tex::ungroup_function_names(&crate::tex::latex_to_mathml(latex, false).unwrap())), "{latex}");
        }
    }

    #[test]
    fn nothing_is_lost() {
        const PARTS: [&str; 22] = [
            "|", "|", "|", "|^2", "|_1", "x", "A", "2", "+", "-", "=", ",", r"\in ", r"\cup ", "(", ")", r"\left|", r"\right|", r"\left. x", r"\sum_{i=1}^{n} ", r"\frac{|A|}{|x|}", r"\{A, B\}",
        ];
        let mut seed: u64 = 7;
        let mut read = 0;
        for _ in 0..4000 {
            let mut latex = String::new();
            for _ in 0..12 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                latex += PARTS[(seed >> 33) as usize % PARTS.len()];
            }
            let (Ok(drawn), Ok(said)) = (crate::tex::latex_to_mathml(&latex, false), latex_to_speech_mathml(&latex, false)) else { continue };
            read += 1;
            let signs = |m: &str| pieces(m).iter().map(|p| leaf_text(p)).collect::<String>().replace(['\u{2062}', '\u{2063}'], "").replace('‖', "||");
            assert_eq!(signs(&said), signs(&drawn), "{latex}");
            let mut open = vec![];
            for p in pieces(&said).into_iter().filter(|p| !p.ends_with("/>")) {
                if let Some(name) = p.strip_prefix("</") {
                    assert_eq!(open.pop(), Some(name.trim_end_matches('>')), "{latex}: {said}");
                } else if !p.contains("</") {
                    open.push(p.trim_start_matches('<').split([' ', '>']).next().unwrap());
                }
            }
            assert!(open.is_empty(), "{latex}: {said}");
        }
        assert!(read > 800, "only {read} of them can be read at all");
    }

    /// A random expression with absolute values: its LaTeX with plain bars, and what `bars` must make of it.
    fn random(seed: &mut u64, depth: u32) -> (String, String) {
        let mut die = |n: u64| {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (*seed >> 33) % n
        };
        let one = |k: u64| [("x", "x"), ("2", "2"), (r"\frac{a}{b}", "ab"), (r"\sin x", "sinx"), ("(x + 1)", "(x+1)"), ("a_n", "an")][k as usize];
        if depth == 0 {
            let (l, s) = one(die(6));
            return (l.into(), s.into());
        }
        let (kind, k, power) = (die(6), die(6), die(3) == 0);
        let (l, s) = random(seed, depth - 1);
        match kind {
            0 | 1 if power => (format!("|{l}|^3"), format!("^[{s}]3")),
            0 | 1 => (format!("|{l}|"), format!("[{s}]")),
            2 => (format!(r"\ln|{l}|"), format!("ln[{s}]")),
            3 => (format!(r"\frac{{{l}}}{{x}}"), format!("{s}x")),
            4 => {
                let (l2, s2) = random(seed, depth - 1);
                (format!("{l} + {l2}"), format!("{s}+{s2}"))
            }
            _ => (format!("{} - {l}", one(k).0), format!("{}−{s}", one(k).1)),
        }
    }

    #[test]
    fn any_expression_with_absolute_values() {
        let mut seed = 22122026;
        for i in 0..3000 {
            let (latex, mut want) = random(&mut seed, 1 + i % 6);
            // two bars side by side on both ends are a norm, the innermost first
            let mut upto = want.len();
            while let Some(at) = want[..upto].rfind("[[") {
                if let Some(end) = closes(&want, at + 1).filter(|e| want[e + 1..].starts_with(']')) {
                    want = format!("{}‖{}‖{}", &want[..at], &want[at + 2..end], &want[end + 2..]);
                }
                upto = at + want[at..].chars().next().map_or(0, char::len_utf8);
            }
            assert_eq!(bars(&latex), want, "{latex}");
        }
    }
    /// Where the [ at a place is closed.
    fn closes(s: &str, at: usize) -> Option<usize> {
        let mut depth = 0;
        s[at..].char_indices().find_map(|(i, c)| {
            depth += match c { '[' => 1, ']' => -1, _ => 0 };
            (depth == 0).then_some(at + i)
        })
    }

    /// MathCAT's own words. Only with NVDA on this computer and MATH_NOTEBOOK_TEST_MATHCAT=1.
    #[test]
    fn the_words_are_right() {
        if std::env::var("MATH_NOTEBOOK_TEST_MATHCAT").as_deref() != Ok("1") {
            return;
        }
        let cases = [
            (r"|x|", "the absolute value of x"),
            (r"2|x|^2", "2 the absolute value of x squared"),
            (r"\ln|\sec x + \tan x| + C", "the l n of the absolute value of secant of x plus tangent of x plus cap c"),
            (r"||x| - 2|", "the absolute value of the absolute value of x minus 2"),
            (r"2||v||^2", "2 magnitude of v squared"),
            (r"|A \cup B| = |A| + |B| - |A \cap B|", "size of cap a union cap b is equal to size of cap a plus size of cap b minus size of cap a intersection cap b"),
            (r"|E| = 2|V|", "size of cap e is equal to 2 times size of cap v"),
            (r"|A||B|", "size of cap a times size of cap b"),
            (r"(n - 1)|A|^2", "open paren n minus 1 close paren times size of cap a squared"),
            (r"|V|(|V| - 1)", "size of cap v times open paren size of cap v minus 1 close paren"),
            (r"|A|! \, |B| x", "size of cap a factorial times size of cap b times x"),
            (r"|P(A)| = 2^{|A|}", "size of cap p of cap a is equal to 2 raised to the size of cap a power"),
            (r"|\{1, 2\}| = 2", "size of the set 1 comma 2 is equal to 2"),
            (r"|\emptyset| = 0", "size of empty set is equal to 0"),
            (r"G = (V, E)", "cap g is equal to open paren cap v comma cap e close paren"),
            (r"(a, b) \in R", "open paren a comma b close paren is a member of cap r"),
            (r"r(t) = (\cos t, \sin t)", "r of t is equal to open paren cosine of t comma sine of t close paren"),
            (r"x \in (a, b)", "x is a member of the interval from a to b not including a or b"),
            (r"\left. \frac{x^3}{3} \right|_0^2", "the fraction with numerator x cubed and denominator 3 evaluated at 2 minus the same expression evaluated at 0"),
            (r"\left. \ln|x| \right|_1^2", "the l n of the absolute value of x evaluated at 2 minus the same expression evaluated at 1"),
            (r"\left.\frac{dy}{dx}\right|_{x=a}", "d y over d x evaluated at x is equal to a"),
        ];
        let mathml: Vec<String> = cases.iter().map(|(latex, _)| latex_to_speech_mathml(latex, false).unwrap()).collect();
        let said = crate::speech::speak(&mathml).unwrap();
        let wrong: Vec<String> = cases.iter().zip(said).filter_map(|((latex, words), got)| {
            let got = got.unwrap_or_default().replace([',', ';'], "").split_whitespace().collect::<Vec<_>>().join(" ");
            (got != *words).then(|| format!("{latex}\n  wanted {words}\n  got    {got}"))
        }).collect();
        assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }
}
