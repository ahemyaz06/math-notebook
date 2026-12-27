//! Graphs: functions from an equation's LaTeX, their values, points of interest, and the
//! description a graph line carries. Numbers are checked against hand-worked maths in the tests.

use crate::equation::{Node, latex_to_plain, parse_plain};
use serde::{Deserialize, Serialize};

/// One function on a graph, ready to evaluate.
#[derive(Clone, Debug)]
pub struct Function {
    /// What the graph calls it: "y = x^2", "derivative of y = x^2".
    pub label: String,
    pub latex: String,
    body: Node,
    pub var: String,
    /// 0: the function, 1: its derivative, 2: its second derivative.
    pub order: u8,
    /// A straight line (tangent, normal, secant): y = m x + c.
    pub line: Option<(f64, f64)>,
    /// The difference of two functions (the first minus the second).
    pub pair: Option<Box<(Function, Function)>>,
    /// Where it applies (y = sin x on [0, 2pi]): (lo, hi, lo included, hi included).
    pub domain: Option<(f64, f64, bool, bool)>,
    /// Drawn by hand (or the exact derivative of a drawing): heights from draw.rs.
    pub shape: Option<std::sync::Arc<crate::draw::Shape>>,
    /// Known only by its points (a student copy with its formula hidden, a graph from a PDF).
    pub sampled: Option<std::sync::Arc<crate::sampled::Sampled>>,
    /// A function in pieces (\begin{cases}, or one formula on an interval): its rows.
    pub rows: Option<std::sync::Arc<Vec<Row>>>,
    /// The dots its pieces' ends make (solid where the end belongs to the piece, open if not).
    pub dots: Vec<EndDot>,
    /// Said after its name: "for 0 <= x <= 2 pi", "x^2 when x < 0".
    pub notes: Vec<String>,
}

/// Where a row of a function in pieces applies.
#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub lo: f64,
    pub lo_closed: bool,
    pub hi: f64,
    pub hi_closed: bool,
    pub not: Vec<f64>,
    pub otherwise: bool,
}

/// One row of a function in pieces: its formula, where it applies, and both in words.
#[derive(Clone, Debug)]
pub struct Row {
    pub f: Function,
    pub range: Range,
    pub expr: String,
    pub cond: String,
}

/// A dot at the end of a piece.
#[derive(Clone, Debug, PartialEq)]
pub struct EndDot {
    pub open: bool,
    pub x: f64,
    pub y: f64,
    pub label: String,
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs())
}
fn in_range(r: &Range, x: f64) -> bool {
    if r.otherwise {
        return true;
    }
    if r.not.iter().any(|&v| near(v, x)) {
        return false;
    }
    let above = r.lo == f64::NEG_INFINITY || if near(x, r.lo) { r.lo_closed } else { x > r.lo };
    let below = r.hi == f64::INFINITY || if near(x, r.hi) { r.hi_closed } else { x < r.hi };
    above && below
}
/// The row in use at x: the first whose condition holds, as when reading the cases top to bottom.
fn row_at(rows: &[Row], x: f64) -> Option<&Row> {
    rows.iter().find(|p| !p.range.otherwise && in_range(&p.range, x)).or_else(|| rows.iter().find(|p| p.range.otherwise))
}

fn comparisons(n: &Node, out: &mut Vec<(Node, String, Node)>) -> Result<(), String> {
    match n {
        Node::Rel { op, left, right } => {
            // a < b < c is read by the parser as (a < b) < c.
            if let Node::Rel { right: lr, .. } = &**left {
                comparisons(left, out)?;
                out.push(((**lr).clone(), op.clone(), (**right).clone()));
            } else {
                out.push(((**left).clone(), op.clone(), (**right).clone()));
            }
            Ok(())
        }
        _ => Err("Each condition compares x with a number, such as x < 2.".into()),
    }
}

/// A row's condition: x < 0, 0 <= x < 2, x = 1, x != 3, x in [0, 2pi), otherwise.
pub fn parse_condition(text: &str, variable: &str) -> Result<Range, String> {
    let words = crate::re(r"(?i)\b(if|for|when|where)\b").replace_all(text, " ");
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let words = crate::re(r"^\{(.*)\}$").replace(&words, "$1").trim().to_string();
    let words = crate::equation::interval_condition(&words).ok().flatten().unwrap_or(words);
    let otherwise = Range { lo: f64::NEG_INFINITY, lo_closed: false, hi: f64::INFINITY, hi_closed: false, not: vec![], otherwise: true };
    if words.is_empty() || crate::re(r"(?i)^(otherwise|else|elsewhere|all other x)$").is_match(&words) {
        return Ok(otherwise);
    }
    let mut r = Range { otherwise: false, ..otherwise };
    let mut all = Vec::new();
    for part in crate::re(r"(?i)\band\b|[,;]").split(&words).map(str::trim).filter(|p| !p.is_empty()) {
        let tree = parse_plain(part).map_err(|e| e.0)?;
        comparisons(&tree, &mut all)?;
    }
    for (left, raw, right) in all {
        let is_var = |n: &Node| matches!(n, Node::Var(v) if v == "x" || v == variable);
        let (other, op) = if is_var(&left) {
            (right, raw.clone())
        } else if is_var(&right) {
            let flip = match raw.as_str() {
                "<" => ">",
                ">" => "<",
                "<=" => ">=",
                ">=" => "<=",
                o => o,
            };
            (left, flip.to_string())
        } else {
            return Err(format!("The condition \"{words}\" does not compare {variable} with a number."));
        };
        let mut found = Vec::new();
        letters(&other, &mut found);
        let v = eval(&other, "x", 0.0);
        if !found.is_empty() || !v.is_finite() {
            return Err("A condition needs a number on one side of x.".into());
        }
        match op.as_str() {
            "<" | "<=" => {
                if v < r.hi || (v == r.hi && op == "<") {
                    r.hi = v;
                    r.hi_closed = op == "<=";
                }
            }
            ">" | ">=" => {
                if v > r.lo || (v == r.lo && op == ">") {
                    r.lo = v;
                    r.lo_closed = op == ">=";
                }
            }
            "=" => {
                r.lo = v;
                r.hi = v;
                r.lo_closed = true;
                r.hi_closed = true;
            }
            "!=" => r.not.push(v),
            _ => return Err(format!("\"{raw}\" cannot be used in a condition.")),
        }
    }
    if r.lo > r.hi || (r.lo == r.hi && !(r.lo_closed && r.hi_closed)) {
        return Err(format!("No x satisfies \"{words}\"."));
    }
    Ok(r)
}

/// The rows of a \begin{cases} ... \end{cases}: (the name before it, [(expression, condition)]).
fn case_rows(latex: &str) -> Option<(String, Vec<(String, String)>)> {
    let m = crate::re(r"\\begin\{cases\}([\s\S]*?)\\end\{cases\}").captures(latex)?;
    let before = latex[..m.get(0).unwrap().start()].trim();
    let before = crate::re(r"\\left\s*\\?\{?$").replace(before, "");
    let before = before.trim().trim_end_matches('=').trim().to_string();
    let text_re = crate::re(r"\\text\{([^}]*)\}");
    let space_re = crate::re(r"\\(quad|qquad|,|;)");
    let rows = m[1]
        .split("\\\\")
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(|row| {
            // the first & that is not \&
            let mut cut = None;
            let b = row.as_bytes();
            for i in 0..b.len() {
                if b[i] == b'&' && (i == 0 || b[i - 1] != b'\\') {
                    cut = Some(i);
                    break;
                }
            }
            let (expr, cond) = match cut {
                Some(i) => (&row[..i], &row[i + 1..]),
                None => (row, ""),
            };
            let cond = text_re.replace_all(cond, " $1 ");
            let cond = space_re.replace_all(&cond, " ");
            (expr.trim().to_string(), cond.trim().to_string())
        })
        .collect();
    Some((before, rows))
}

/// The function side of an equation: (its name, its body, the letter it varies).
fn function_side(tree: Node, plain: &str) -> Result<(Option<String>, Node, String), String> {
    if let Some(word) = crate::equation::first_sign(&tree) {
        return Err(format!("{plain} has \"{word}\" in it, which cannot be graphed."));
    }
    let (name, body) = match tree {
        Node::Rel { op, left, right } if op == "=" => {
            if is_name(&left) {
                (Some(*left), *right)
            } else if is_name(&right) {
                (Some(*right), *left)
            } else {
                return Err(format!("{plain} is not a function to graph: write it as y = ..."));
            }
        }
        Node::Rel { .. } | Node::List(_) => return Err(format!("{plain} is not a function to graph: write it as y = ...")),
        other => (None, other),
    };
    let mut found = Vec::new();
    letters(&body, &mut found);
    let var = if found.is_empty() || found.contains(&"x".to_string()) {
        "x".to_string()
    } else if found.len() == 1 {
        found[0].clone()
    } else {
        return Err(format!("{plain} has more than one letter that changes ({}).", found.join(", ")));
    };
    let name = name.map(|n| latex_to_plain(&crate::equation::to_latex(&n)));
    // x = ln(x) is an equation to solve, not a function: graphing ln(x) under the name x
    // would be wrong
    if name.as_deref().map(str::trim) == Some(var.as_str()) {
        if !found.contains(&var) {
            // x = 3: no x on the other side, so not "both sides": it is a vertical line
            return Err(format!("{plain} is a vertical line, not a function to graph: every point on it has {plain}."));
        }
        return Err(format!("{var} is on both sides of the =, so this is not a function to graph."));
    }
    Ok((name, body, var))
}

/// Finds what `eval` has no value for, whatever x is. Err: why it cannot be graphed, to be said after
/// "y = ... has". Otherwise `need` gets the letters that want a number: the m and b of mx + b.
fn unknown(n: &Node, var: &str, need: &mut Vec<String>) -> Result<(), String> {
    let cannot = |what: &str| Err(format!("{what} in it, which cannot be graphed."));
    let mut wants = |name: String| {
        if !need.contains(&name) {
            need.push(name);
        }
    };
    match n {
        Node::Var(v) if v == var || v == "e" => {}
        Node::Var(v) => wants(v.clone()),
        // x_0 is a name of its own
        Node::Sub { .. } => {
            wants(latex_to_plain(&crate::equation::to_latex(n)));
            return Ok(());
        }
        Node::Sym(s) => match s.as_str() {
            "\\pi" | "\\infty" => {}
            "\\pm" => return cannot("a plus or minus sign"),
            // (the - of a^-)
            "-" => return cannot("a lone minus sign"),
            "+" => return cannot("a lone plus sign"),
            greek if crate::equation::GREEK.contains(&greek.trim_start_matches('\\')) => wants(greek.trim_start_matches('\\').into()),
            other => return cannot(latex_to_plain(other).trim()),
        },
        Node::Frac { den, .. } => {
            let under = if let Node::Pow { base, .. } = &**den { base } else { den };
            if crate::equation::changes_with(under).is_some() {
                return cannot("a derivative");
            }
        }
        Node::Prime(_) => return cannot("a derivative"),
        Node::Mul { left, right, .. } => {
            // the g of 2g(x)
            let mut before = &**left;
            while let Node::Mul { right, .. } = before {
                before = right;
            }
            if let (Node::Var(f), Node::Paren { open: '(', inner, .. }) = (before, &**right)
                && "fghFGH".contains(f.as_str())
            {
                // (h(h + 1) is h times h + 1; the f of f(3) is no letter that changes)
                let mut inside = Vec::new();
                letters(inner, &mut inside);
                if f != var || !inside.contains(f) {
                    return Err(format!("the function {f} in it. Write its formula there to graph it."));
                }
            }
        }
        Node::Lim { .. } => return cannot("a limit"),
        Node::Large { latex, .. } => {
            return cannot(match latex.as_str() {
                "\\sum" => "a sum",
                "\\prod" => "a product",
                l if l.contains("int") => "an integral",
                l => l.trim_start_matches('\\'),
            });
        }
        // (arcsin has no value at 1.5, acosh none at 0.5)
        Node::Fn { name, .. } if function_value(name, 0.5).is_nan() && function_value(name, 1.5).is_nan() => return cannot(name),
        Node::Bin { op, .. } if op != "+" && op != "-" => return cannot("a plus or minus sign"),
        Node::List(_) => return cannot("a comma"),
        _ => {}
    }
    n.parts().into_iter().try_for_each(|part| unknown(part, var, need))
}

/// A point of interest.
#[derive(Clone, Debug, PartialEq)]
pub struct Landmark {
    pub kind: Kind,
    pub x: f64,
    pub y: f64,
    /// Its own words, when the kind's usual words are not enough (the end of a drawing).
    pub words: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Crosses,
    Touches,
    YAxis,
    Peak,
    Valley,
    Inflection,
    Asymptote,
    Hole,
    /// Of a drawing: a sharp corner, an end, a jump, a dot on its own.
    Corner,
    End,
    Jump,
    Dot,
}
impl Kind {
    pub fn words(self) -> &'static str {
        match self {
            Kind::Crosses => "crosses the x-axis",
            Kind::Touches => "touches the x-axis",
            Kind::YAxis => "crosses the y-axis",
            Kind::Peak => "peak",
            Kind::Valley => "valley",
            Kind::Inflection => "inflection point",
            Kind::Asymptote => "vertical asymptote",
            Kind::Hole => "hole",
            Kind::Corner => "sharp corner",
            Kind::End => "end",
            Kind::Jump => "jump",
            Kind::Dot => "dot",
        }
    }
}

/// The graph as a .mathnb file keeps it.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct GraphRecord {
    #[serde(default)]
    pub summary: String,
    pub span: Span,
    #[serde(default)]
    pub functions: Vec<FunctionRecord>,
    #[serde(default)]
    pub points: Vec<serde_json::Value>,
    /// Anything else (drawings, curves from a PDF, student settings): kept as it was.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct Span {
    pub x: [f64; 2],
    pub y: [f64; 2],
}
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
pub struct FunctionRecord {
    pub latex: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub derivative: Option<u8>,
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

fn function_value(name: &str, v: f64) -> f64 {
    match name {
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
        "ln" => {
            if v > 0.0 {
                v.ln()
            } else {
                f64::NAN
            }
        }
        "log" => {
            if v > 0.0 {
                v.log10()
            } else {
                f64::NAN
            }
        }
        "exp" => v.exp(),
        "sign" => {
            if v == 0.0 {
                0.0
            } else {
                v.signum()
            }
        }
        _ => f64::NAN,
    }
}

/// x^y, with odd roots of negatives real: (-8)^(1/3) is -2, as on paper.
pub fn power(base: f64, exp: f64) -> f64 {
    if base < 0.0 && exp.fract() != 0.0 {
        // an exponent p/q with q odd
        for q in [3.0, 5.0, 7.0, 9.0, 11.0] {
            let p = exp * q;
            if (p - p.round()).abs() < 1e-9 {
                let r = (-base).powf(1.0 / q);
                let r = if (q as i64) % 2 == 1 { -r } else { return f64::NAN };
                return r.powf(p.round());
            }
        }
        return f64::NAN;
    }
    base.powf(exp)
}

fn factorial(v: f64) -> f64 {
    if v < 0.0 || v.fract() != 0.0 || v > 170.0 {
        return f64::NAN;
    }
    (1..=v as u64).fold(1.0, |a, k| a * k as f64)
}

/// The value of a parsed expression with `var` = x.
impl Function {
    /// The letter of its height: A in A = 1200 - 4y^2, x in x = y^2 - 4; "y" when it has a name such as f(x).
    pub fn up(&self) -> &str {
        let name = self.label.split('=').next().unwrap_or("").trim();
        if self.label.contains('=') && name.len() == 1 && name.chars().all(|c| c.is_ascii_alphabetic()) && name != self.across() { name } else { "y" }
    }
    /// The letter it is written in across (t in h(t) = ln(t + t^3)); "x" if that is not one
    /// plain letter.
    pub fn across(&self) -> &str {
        if self.var.chars().count() == 1 && self.var.chars().all(|c| c.is_ascii_alphabetic()) { &self.var } else { "x" }
    }
}

pub fn eval(n: &Node, var: &str, x: f64) -> f64 {
    let e = |m: &Node| eval(m, var, x);
    match n {
        Node::Num(v) => v.parse().unwrap_or(f64::NAN),
        Node::Var(name) => {
            if name == var {
                x
            } else if name == "e" {
                std::f64::consts::E
            } else {
                f64::NAN
            }
        }
        Node::Sym(s) => match s.as_str() {
            "\\pi" => std::f64::consts::PI,
            "\\infty" => f64::INFINITY,
            _ => f64::NAN,
        },
        Node::Bin { op, left, right } => match op.as_str() {
            "+" => e(left) + e(right),
            "-" => e(left) - e(right),
            _ => f64::NAN,
        },
        Node::Neg(a) => -e(a),
        Node::Mul { left, right, .. } => e(left) * e(right),
        Node::Frac { num, den } => {
            let d = e(den);
            if d == 0.0 { f64::NAN } else { e(num) / d }
        }
        Node::Pow { base, exp } => power(e(base), e(exp)),
        Node::Join { sign, left, right } if sign == "\\times" => e(left) * e(right),
        Node::Paren { inner, .. } => e(inner),
        Node::Abs(a) => e(a).abs(),
        Node::Sqrt { arg, index } => {
            let v = e(arg);
            match index {
                None => {
                    if v < 0.0 {
                        f64::NAN
                    } else {
                        v.sqrt()
                    }
                }
                Some(i) => {
                    let k = e(i);
                    if v < 0.0 && (k as i64) % 2 == 1 { -(-v).powf(1.0 / k) } else if v < 0.0 { f64::NAN } else { v.powf(1.0 / k) }
                }
            }
        }
        Node::Fn { name, power: p, arg, base } => {
            let v = e(arg);
            let mut y = if name == "log" && base.is_some() {
                let bv = e(base.as_ref().unwrap());
                if v > 0.0 && bv > 0.0 { v.ln() / bv.ln() } else { f64::NAN }
            } else if let Some(p) = p
                && crate::linecheck::is_minus_one(p)
                && let Some(inverse) = crate::linecheck::inverse_of(name)
            {
                // sin^-1 x is arcsin x, not 1 / sin x
                return function_value(inverse, v);
            } else {
                function_value(name, v)
            };
            if let Some(p) = p {
                y = power(y, e(p));
            }
            y
        }
        Node::Fact(a) => factorial(e(a)),
        Node::Prime(_) | Node::Sub { .. } | Node::List(_) | Node::Rel { .. } | Node::Lim { .. } | Node::Large { .. } | Node::Join { .. } | Node::Before { .. } => f64::NAN,
    }
}

fn letters(n: &Node, out: &mut Vec<String>) {
    match n {
        Node::Var(v) => {
            if v != "e" && !out.contains(v) {
                out.push(v.clone())
            }
        }
        Node::Num(_) | Node::Sym(_) => {}
        Node::List(v) => v.iter().for_each(|m| letters(m, out)),
        Node::Rel { left, right, .. } | Node::Bin { left, right, .. } | Node::Mul { left, right, .. } | Node::Join { left, right, .. } => {
            letters(left, out);
            letters(right, out);
        }
        Node::Before { arg, .. } => letters(arg, out),
        Node::Frac { num, den } => {
            letters(num, out);
            letters(den, out);
        }
        Node::Pow { base, exp } => {
            letters(base, out);
            letters(exp, out);
        }
        Node::Neg(a) | Node::Prime(a) | Node::Fact(a) | Node::Abs(a) => letters(a, out),
        Node::Paren { inner, .. } => letters(inner, out),
        Node::Sub { base, .. } => letters(base, out),
        Node::Sqrt { arg, index } => {
            letters(arg, out);
            if let Some(i) = index {
                letters(i, out)
            }
        }
        Node::Fn { arg, power, base, .. } => {
            letters(arg, out);
            if let Some(p) = power {
                letters(p, out)
            }
            if let Some(b) = base {
                letters(b, out)
            }
        }
        Node::Lim { arg, .. } => letters(arg, out),
        Node::Large { body, .. } => {
            if let Some(b) = body {
                letters(b, out)
            }
        }
    }
}

/// Is the left side the name of what is graphed: y, f(x), g(x), f'(x)?
fn is_name(n: &Node) -> bool {
    match n {
        Node::Var(_) => true,
        Node::Mul { left, right, explicit: false } => {
            matches!(&**left, Node::Var(_) | Node::Prime(_)) && matches!(&**right, Node::Paren { .. })
        }
        _ => false,
    }
}

impl Function {
    /// A function to graph, from an equation's LaTeX: y = ..., f(x) = ..., or an expression in x.
    /// y = mx + b is refused with a reason: with no numbers for m and b no point of it is known.
    pub fn from_latex(latex: &str) -> Result<Function, String> {
        let f = Function::from_saved(latex)?;
        let parts: Vec<(&Function, &str)> = match &f.rows {
            Some(rows) => rows.iter().map(|r| (&r.f, r.expr.as_str())).collect(),
            None => vec![(&f, f.label.as_str())],
        };
        for (part, name) in parts {
            let mut need = Vec::new();
            unknown(&part.body, &part.var, &mut need).map_err(|why| format!("{name} has {why}"))?;
            let Some((last, others)) = need.split_last() else { continue };
            let list = if others.is_empty() { last.clone() } else { format!("{} and {last}", others.join(", ")) };
            let what = match others.len() {
                // (x_0 is a name, not a letter)
                _ if list.contains('_') => list,
                0 => format!("the letter {list}"),
                _ => format!("the letters {list}"),
            };
            // y = sin theta has no other letter: theta is what changes
            let mut changing = Vec::new();
            letters(&part.body, &mut changing);
            let advice = match others.len() {
                0 if changing.is_empty() && f.rows.is_none() => "Write x in its place",
                0 => "Put a number in its place",
                _ => "Put numbers in their place",
            };
            return Err(format!("{name} has {what} in it. {advice} to graph it."));
        }
        Ok(f)
    }

    /// The same for a graph that a notebook holds already: it opens whatever is in it.
    pub fn from_saved(latex: &str) -> Result<Function, String> {
        // floor and ceiling are not worked out yet: graph mode would open and say "no point here"
        // at every step, so they are refused with a reason
        if latex.contains(r"\lfloor") || latex.contains(r"\lceil") {
            return Err("Floor and ceiling brackets cannot be graphed yet.".into());
        }
        let latex_t = crate::re(r"\s*[.,;]\s*$").replace(latex.trim(), "").to_string();
        if let Some((name, rows)) = case_rows(&latex_t) {
            return Function::piecewise(&name, &rows, latex);
        }
        let plain = latex_to_plain(latex);
        // "y = sin x, x in [0, 2pi]", "y = x^2 for 0 < x < 1": one row with its condition.
        if let Ok(Some(d)) = crate::equation::split_domain(&plain) {
            let tree = parse_plain(&d.main).map_err(|e| e.0)?;
            let (name, body, _) = function_side(tree, &d.main)?;
            let expr = latex_to_plain(&crate::equation::to_latex(&body));
            return Function::piecewise_plain(name.as_deref().unwrap_or(""), &[(expr, d.condition.clone())], latex);
        }
        let tree = parse_plain(&plain).map_err(|e| e.0)?;
        // "y = ln(csc x), 0 < x < pi/2": the comparisons after a comma.
        if let Node::List(items) = &tree
            && items.len() >= 2
            && items[1..].iter().all(|n| matches!(n, Node::Rel { op, .. } if op != "="))
        {
            let mut parts = plain.split(',');
            let first = parts.next().unwrap_or("").to_string();
            let conditions: Vec<&str> = parts.collect();
            let (name, body, _) = function_side(parse_plain(&first).map_err(|e| e.0)?, &first)?;
            let expr = latex_to_plain(&crate::equation::to_latex(&body));
            return Function::piecewise_plain(name.as_deref().unwrap_or(""), &[(expr, conditions.join(" and "))], latex);
        }
        let (name, body, var) = function_side(tree, &plain)?;
        let label = if name.is_some() { plain } else { format!("y = {plain}") };
        Ok(Function { label, latex: latex.to_string(), body, var, order: 0, line: None, pair: None, domain: None, shape: None, sampled: None, rows: None, dots: vec![], notes: vec![] })
    }

    /// A function in pieces from LaTeX rows: (expression, condition).
    fn piecewise(name: &str, rows: &[(String, String)], latex: &str) -> Result<Function, String> {
        let plain: Vec<(String, String)> = rows.iter().map(|(e, c)| (latex_to_plain(e), latex_to_plain(c))).collect();
        Function::piecewise_plain(&latex_to_plain(name), &plain, latex)
    }

    /// A function in pieces from plain-text rows.
    fn piecewise_plain(name: &str, rows: &[(String, String)], latex: &str) -> Result<Function, String> {
        if rows.is_empty() {
            return Err("The cases have no rows.".into());
        }
        let mut read = Vec::new();
        for (i, (expr, _)) in rows.iter().enumerate() {
            let tree = parse_plain(expr).map_err(|e| format!("Row {} ({expr}): {}", i + 1, e.0))?;
            let (_, body, var) = function_side(tree, expr).map_err(|e| format!("Row {} ({expr}): {e}", i + 1))?;
            read.push((body, var));
        }
        let name_var = crate::re(r"^\s*[A-Za-z]\s*\(\s*([A-Za-z])\s*\)\s*$").captures(name).map(|c| c[1].to_string());
        // The letter: the one in the name (h(t)), or the one the rows vary; every row the same.
        // (A row that is a number varies nothing.)
        let mut letters_used: Vec<String> = Vec::new();
        for (body, var) in &read {
            let mut l = Vec::new();
            letters(body, &mut l);
            if !l.is_empty() && !letters_used.contains(var) {
                letters_used.push(var.clone());
            }
        }
        if let Some(v) = &name_var
            && !letters_used.contains(v)
        {
            letters_used.insert(0, v.clone());
        }
        if letters_used.len() > 1 {
            return Err(format!("The rows vary different letters ({}); a function in pieces varies one.", letters_used.join(" and ")));
        }
        let variable = letters_used.first().cloned().unwrap_or_else(|| "x".into());
        let mut pieces = Vec::new();
        for (i, ((body, _), (expr, cond))) in read.into_iter().zip(rows).enumerate() {
            let range = parse_condition(cond, &variable).map_err(|e| format!("Row {}, condition \"{cond}\": {e}", i + 1))?;
            let said = crate::re(r"(?i)\b(if|for|when)\b").replace_all(cond, "").trim().to_string();
            let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
            let f = Function { label: expr.clone(), latex: String::new(), body, var: variable.clone(), order: 0, line: None, pair: None, domain: None, shape: None, sampled: None, rows: None, dots: vec![], notes: vec![] };
            pieces.push(Row { f, cond: if range.otherwise { "otherwise".into() } else { said }, range, expr: expr.clone() });
        }
        let single = pieces.len() == 1 && !pieces[0].range.otherwise;
        let named = crate::re(r"(?i)^([a-z]\([a-z]\)|[a-z])$").is_match(name);
        let label = if single {
            format!("{} = {}", if named { name.to_string() } else if variable == "y" { "f(y)".into() } else { "y".into() }, pieces[0].expr)
        } else {
            let n = if named {
                name.to_string()
            } else if !name.is_empty() {
                name.split('=').next_back().unwrap_or("").trim().to_string()
            } else {
                format!("f({variable})")
            };
            format!("{n}, piecewise")
        };
        let notes = if single { vec![format!("for {}", pieces[0].cond)] } else { pieces.iter().map(|p| format!("{} when {}", p.expr, p.cond)).collect() };
        let mut f = Function {
            label,
            latex: latex.to_string(),
            body: Node::Num("0".into()),
            var: variable,
            order: 0,
            line: None,
            pair: None,
            domain: None,
            shape: None,
            sampled: None,
            rows: Some(std::sync::Arc::new(pieces)),
            dots: vec![],
            notes,
        };
        f.dots = piecewise_dots(&f);
        Ok(f)
    }

    /// The straight line y = m x + c.
    pub fn straight(label: &str, m: f64, c: f64) -> Function {
        Function { label: label.into(), latex: String::new(), body: Node::Num("0".into()), var: "x".into(), order: 0, line: Some((m, c)), pair: None, domain: None, shape: None, sampled: None, rows: None, dots: vec![], notes: vec![] }
    }

    /// The difference first minus second, as a curve of its own.
    pub fn difference(first: &Function, second: &Function, label: &str) -> Function {
        Function {
            label: label.into(),
            latex: String::new(),
            body: Node::Num("0".into()),
            var: "x".into(),
            order: 0,
            line: None,
            pair: Some(Box::new((first.clone(), second.clone()))),
            domain: None,
            shape: None,
            sampled: None,
            rows: None,
            dots: vec![],
            notes: vec![],
        }
    }

    /// A curve known by its points.
    pub fn sampled(label: &str, s: crate::sampled::Sampled) -> Function {
        let mut f = Function::straight(label, 0.0, 0.0);
        f.line = None;
        f.sampled = Some(std::sync::Arc::new(s));
        f
    }

    /// A drawn function (or a drawing's derivative), named as graph mode says it.
    pub fn drawn(label: &str, shape: crate::draw::Shape) -> Function {
        Function {
            label: label.into(),
            latex: String::new(),
            body: Node::Num("0".into()),
            var: "x".into(),
            order: 0,
            line: None,
            pair: None,
            domain: None,
            shape: Some(std::sync::Arc::new(shape)),
            sampled: None,
            rows: None,
            dots: vec![],
            notes: vec![],
        }
    }

    pub fn derivative(&self, order: u8) -> Function {
        if let Some(s) = &self.shape {
            // exact: every part of a drawing is a polynomial
            let mut d = s.derivative();
            if order > 1 {
                d = d.derivative();
            }
            let mut f = Function::drawn("", d);
            f.order = order;
            f.label = match order {
                1 => format!("derivative of {}", self.label.trim_end_matches(", drawn")),
                _ => format!("second derivative of {}", self.label.trim_end_matches(", drawn")),
            };
            return f;
        }
        let mut f = self.clone();
        f.dots = vec![];
        f.notes = vec![];
        f.order = order;
        f.label = match order {
            1 => format!("derivative of {}", self.label),
            _ => format!("second derivative of {}", self.label),
        };
        f
    }

    fn base(&self, x: f64) -> f64 {
        if let Some(rows) = &self.rows {
            return row_at(rows, x).map_or(f64::NAN, |r| r.f.y(x));
        }
        eval(&self.body, &self.var, x)
    }

    /// The height at x (NaN where it is not defined).
    pub fn y(&self, x: f64) -> f64 {
        if let Some(s) = &self.sampled {
            return match self.order {
                0 => s.y(x),
                1 => match (s.side_slope(x, -1.0), s.side_slope(x, 1.0)) {
                    (Some(a), Some(b)) if s.y(x).is_finite() && !s.jumps(x) => (a + b) / 2.0,
                    _ => f64::NAN,
                },
                _ => s.second(x),
            };
        }
        if let Some(s) = &self.shape {
            let l = s.limit_at(x);
            return if l.defined { l.y } else { f64::NAN };
        }
        if let Some((lo, hi, lc, hc)) = self.domain
            && (x < lo || x > hi || (x == lo && !lc) || (x == hi && !hc))
        {
            return f64::NAN;
        }
        if let Some((m, c)) = self.line {
            return m * x + c;
        }
        if let Some(p) = &self.pair {
            return p.0.y(x) - p.1.y(x);
        }
        match self.order {
            0 => self.base(x),
            1 => self.slope_of_base(x),
            _ => {
                let h = 1e-4 * (1.0 + x.abs());
                let (a, m, b) = (self.base(x - h), self.base(x), self.base(x + h));
                let v = (a - 2.0 * m + b) / (h * h);
                if v.is_finite() { v } else { f64::NAN }
            }
        }
    }

    fn slope_of_base(&self, x: f64) -> f64 {
        let h = 1e-6 * (1.0 + x.abs());
        let (a, b) = (self.base(x - h), self.base(x + h));
        let v = (b - a) / (2.0 * h);
        if v.is_finite() { v } else { f64::NAN }
    }

    /// The slope of this function (whatever its order) at x.
    pub fn slope(&self, x: f64) -> f64 {
        let h = 1e-5 * (1.0 + x.abs());
        let (a, b) = (self.y(x - h), self.y(x + h));
        let v = (b - a) / (2.0 * h);
        if v.is_finite() { v } else { f64::NAN }
    }

    /// The slope on one side of a point of the curve: infinite where the curve is vertical there, None
    /// where it has no curve on that side or does not come to the point (a jump).
    pub fn side_slope(&self, x: f64, dir: f64) -> Option<f64> {
        let y = self.y(x);
        let near = self.side_limit(x, dir)?;
        if !y.is_finite() || (near - y).abs() > 1e-4 * (1.0 + y.abs()) {
            return None;
        }
        // (inside a piece: its own formula, also at its end)
        let f = match (&self.rows, self.order) {
            (Some(rows), 0) => &row_at(rows, x + dir * 1e-7 * (1.0 + x.abs()))?.f,
            _ => self,
        };
        let at = |h: f64| (f.y(x + dir * h * (1.0 + x.abs())) - near) / (dir * h * (1.0 + x.abs()));
        let (far, close) = (at(1e-5), at(1e-7));
        if !far.is_finite() {
            return None;
        }
        // x^(1/3): a hundred times closer, 21 times as steep; without an end
        if close.is_finite() && close.abs() > 50.0 && close.abs() > 2.0 * far.abs() {
            return Some(f64::INFINITY * close.signum());
        }
        Some(far)
    }

    /// Does the curve jump at x: it comes from both sides, and not to its value there?
    pub fn jumps(&self, x: f64) -> bool {
        let y = self.y(x);
        let off = |l: Option<f64>| l.is_some_and(|l| (l - y).abs() > 1e-4 * (1.0 + y.abs()));
        y.is_finite() && (off(self.side_limit(x, -1.0)) || off(self.side_limit(x, 1.0)))
    }

    /// The limit from one side (dir -1 from the left, +1 from the right): None when it runs off.
    pub fn side_limit(&self, x: f64, dir: f64) -> Option<f64> {
        if let (Some(s), 0) = (&self.sampled, self.order) {
            return s.side(x, dir).map(|y| s.told(y));
        }
        // A function in pieces: the piece on that side answers. (Very close to the end the next piece
        // counted already: up to 2 a curve at 1 and 3 from there on had "infinity" on the left.)
        if let (Some(rows), 0) = (&self.rows, self.order) {
            let eps = 1e-7 * (1.0 + x.abs());
            return if self.y(x + dir * 10.0 * eps).is_finite() { row_at(rows, x + dir * eps)?.f.side_limit(x, dir) } else { None };
        }
        let mut last = f64::NAN;
        let mut prev_gap = f64::INFINITY;
        let mut first_gap = f64::NAN;
        for k in 3..=9 {
            let h = 10f64.powi(-k);
            let v = self.y(x + dir * h);
            if !v.is_finite() {
                return None;
            }
            if last.is_finite() {
                let gap = (v - last).abs();
                if gap > prev_gap * 20.0 && gap > 1e-6 {
                    return None; // growing without end: an asymptote
                }
                if first_gap.is_nan() {
                    first_gap = gap;
                }
                prev_gap = gap;
            }
            last = v;
        }
        // Steps that do not get smaller (ln x at 0 falls 2.3 for every tenth closer) never settle.
        if prev_gap.is_finite() && first_gap.is_finite() && prev_gap > 0.5 * first_gap && prev_gap > 1e-6 {
            return None;
        }
        // cbrt(x) is still 0.001 at 1e-9: when each step is the same part of the one before, the rest of
        // the way is known (the sum of a geometric series).
        let (v6, v7, v8) = (self.y(x + dir * 1e-6), self.y(x + dir * 1e-7), self.y(x + dir * 1e-8));
        let (first, before, now) = (v7 - v6, v8 - v7, last - v8);
        let part = now / before;
        if now.abs() > 1e-6 * (1.0 + last.abs()) && (0.05..0.9).contains(&part) && (before / first - part).abs() < 0.1 {
            last += now * part / (1.0 - part);
        } else if now.abs() > 1e-3 * (1.0 + last.abs()) {
            return None; // still moving, and not in steps that shrink: sin(1/x) at 0 swings for ever
        }
        // h = 1e-9 leaves an error of about 1e-9 times the slope: round it away.
        if last.abs() > 1e7 {
            None
        } else if last.abs() < 1e-6 {
            Some(0.0)
        } else {
            Some(to_precision(last, 7))
        }
    }
}

pub fn tidy(v: f64) -> f64 {
    if v.abs() < 1e-9 { 0.0 } else { to_precision(v, 10) }
}
fn to_precision(v: f64, digits: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let mag = v.abs().log10().floor() as i32;
    let scale = 10f64.powi(digits - 1 - mag);
    (v * scale).round() / scale
}

/// The simplest nearby number (1 rather than 1.0000000003) when the curve agrees.
fn nice_x(x: f64, test: impl Fn(f64) -> bool) -> f64 {
    nice_x_within(x, 1e-8, test)
}
fn nice_x_within(x: f64, within: f64, test: impl Fn(f64) -> bool) -> f64 {
    for digits in 0..=3 {
        let s = 10f64.powi(digits);
        let r = (x * s).round() / s;
        if (r - x).abs() < within * (1.0 + x.abs()) && test(r) {
            return r;
        }
    }
    tidy(x)
}

/// A number as JavaScript writes Number(v.toPrecision(6)).
pub fn format_number(v: f64) -> String {
    if v.is_nan() {
        return "undefined".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "infinity".into() } else { "minus infinity".into() };
    }
    let r = to_precision(v, 6);
    if r == 0.0 {
        return "0".into();
    }
    let abs = r.abs();
    if !(1e-6..1e21).contains(&abs) {
        let s = format!("{r:e}");
        return s.replace("e", "e");
    }
    // six digits, as they are written: 20768.8 and not 20768.799999999999
    let r: f64 = format!("{v:.5e}").parse().unwrap_or(r);
    format!("{r}")
}

/// Two decimals, as descriptions are written; a small number that is not 0 keeps two digits.
pub fn written(v: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    // below a millionth is rounding noise in the sums (an inflection point of y = sin(20x) was
    // said at "minus 8.7 times 10 to the minus 9" instead of 0)
    if v.abs() < 1e-6 {
        return 0.0;
    }
    if v.abs() < 0.005 {
        return to_precision(v, 2);
    }
    v.signum() * (v.abs() * 100.0).round() / 100.0
}

/// A number in words for speech: "minus 2.5".
pub fn say(v: f64) -> String {
    if !v.is_finite() {
        return format_number(v);
    }
    let s = format_number(written(v));
    let s = if let Some((m, e)) = s.split_once('e') { format!("{m} times 10 to the {}", e.trim_start_matches('+')) } else { s };
    s.replace('-', "minus ")
}

/// Rounded the way graph mode says heights ('half' style: a half when near one, else a tenth).
pub fn say_half(v: f64) -> String {
    if !v.is_finite() {
        return "undefined".into();
    }
    let to = |k: f64| v.signum() * (v.abs() * k).round() / k;
    let r = if (v - to(2.0)).abs() <= 0.06 + 1e-9 { to(2.0) } else { to(10.0) };
    format_number(r).replace('-', "minus ")
}

fn nice(v: f64, up: bool) -> f64 {
    if v == 0.0 {
        return 0.0;
    }
    let step = 10f64.powf(v.abs().log10().floor()) / 2.0;
    let k = if up { (v / step).ceil() } else { (v / step).floor() };
    to_precision(k * step, 12)
}

const N: usize = 800;

/// Does the curve run off without end as it comes to x from the side `dir`? 1: up, -1: down, 0: no.
/// Near a height it comes to, each step nearer changes less; running off, it does not (ln x changes
/// by the same amount each time).
pub(crate) fn runs_off(f: &Function, x: f64, dir: f64) -> i8 {
    let h = 1.0 + x.abs();
    let (a, b, c) = (f.y(x + dir * 1e-3 * h), f.y(x + dir * 1e-5 * h), f.y(x + dir * 1e-7 * h));
    // Steady up to the last step and then far off: that is rounding ((1 - cos x) / x^2 beside 0 is
    // 0 / 0 to the computer), not the curve. A curve that runs off is already on its way at b.
    if a.is_finite() && b.is_finite() && (b - a).abs() < 0.1 * b.abs() && !((c - b).abs() <= 50.0 * (b - a).abs()) {
        return 0;
    }
    if c.is_infinite() {
        return if c > 0.0 { 1 } else { -1 };
    }
    if !c.is_finite() || !b.is_finite() || (c - b).abs() < 0.5 * (b - a).abs() || (c - b).abs() < 1e-3 {
        return 0;
    }
    if c > b { 1 } else { -1 }
}

/// Points of interest from x0 to x1.
pub fn landmarks(f: &Function, x0: f64, x1: f64) -> Vec<Landmark> {
    if let Some(s) = &f.shape {
        return drawn_landmarks(s, x0, x1);
    }
    if let Some(s) = &f.sampled {
        return s.marks.iter().filter(|l| l.x >= x0 - 1e-9 && l.x <= x1 + 1e-9).cloned().collect();
    }
    if f.rows.is_some() && f.order == 0 {
        return piecewise_landmarks(f, x0, x1);
    }
    let xs: Vec<f64> = (0..=N).map(|i| x0 + (x1 - x0) * i as f64 / N as f64).collect();
    let mut ys: Vec<f64> = xs.iter().map(|&x| f.y(x)).collect();
    // A sample on an asymptote: x - 1.1 is not quite 0 there, and 1/(x - 1.1) some huge number. It is no
    // point of the curve (it was a sharp corner, a peak and a zero).
    for i in 0..=N {
        let beside = [i.wrapping_sub(1), i + 1].iter().filter_map(|&k| ys.get(k)).filter(|y| y.is_finite()).fold(0f64, |a, y| a.max(y.abs()));
        if ys[i].is_finite() && ys[i].abs() > 1e5 * (1.0 + beside) && (runs_off(f, xs[i], -1.0) != 0 || runs_off(f, xs[i], 1.0) != 0) {
            ys[i] = f64::NAN;
        }
    }
    let ys = ys;
    let mut out = Vec::new();
    if !ys.iter().any(|y| y.is_finite()) {
        return out;
    }
    let finite: Vec<f64> = ys.iter().copied().filter(|y| y.is_finite()).collect();
    let scale = finite.iter().fold(0f64, |a, y| a.max(y.abs())).max(1e-12);
    // The size of the curve near sample i. "Almost zero" is measured against this: beside e^(4x)
    // at the far end of the window everything else would count as almost zero.
    let local = |i: usize| ys[i.saturating_sub(40)..=(i + 40).min(N)].iter().filter(|y| y.is_finite()).fold(0f64, |a, y| a.max(y.abs()));
    // Rounding noise is not a shape: cos^2 + sin^2 is flat.
    let flat = finite.iter().fold(f64::INFINITY, |a: f64, &y| a.min(y)) > finite.iter().fold(f64::NEG_INFINITY, |a: f64, &y| a.max(y)) - 1e-9 * scale;
    let step = (x1 - x0) / N as f64;
    // Continuous between two samples: no big jump at the midpoint.
    let joined = |a: usize| -> bool {
        let (ya, yb) = (ys[a], ys[a + 1]);
        let ym = f.y((xs[a] + xs[a + 1]) / 2.0);
        if !(ya.is_finite() && yb.is_finite() && ym.is_finite()) {
            return false;
        }
        let lo = ya.min(yb) - (ya - yb).abs() - 1e-9 * scale;
        let hi = ya.max(yb) + (ya - yb).abs() + 1e-9 * scale;
        if ym >= lo && ym <= hi {
            return true;
        }
        // A tight turn between the two (sin(20x)): the middle is off the line through them, but
        // each half is at least twice as near to its own line. Beside a jump it is not.
        let (q1, q3) = (f.y(xs[a] + step / 4.0), f.y(xs[a] + step * 0.75));
        let bow = |l: f64, m: f64, r: f64| (m - (l + r) / 2.0).abs();
        let whole = bow(ya, ym, yb);
        bow(ya, q1, ym) < 0.5 * whole && bow(ym, q3, yb) < 0.5 * whole
    };

    // Beside an asymptote the curve can grow past the largest number a computer holds: e^(1/x) does
    // for every x from 0 to 0.0014. The asymptote is then at the far end of those places. If they
    // go on past the window (e^x from x = 709 on) there is no asymptote.
    let far_end = |c: f64| -> Option<f64> {
        let h = 1.0 + c.abs();
        for dir in [-1.0, 1.0] {
            if !(f.y(c + dir * 1e-7 * h).is_infinite() && f.y(c + dir * 1e-5 * h).is_infinite()) {
                continue;
            }
            let mut t = 1e-5 * h;
            while f.y(c + dir * t).is_infinite() {
                t *= 1.3;
                if c + dir * t < x0 - step || c + dir * t > x1 + step {
                    return None;
                }
            }
            let (mut a, mut b) = (t / 1.3, t);
            for _ in 0..80 {
                let m = (a + b) / 2.0;
                if f.y(c + dir * m).is_infinite() { a = m } else { b = m }
            }
            return Some(nice_x(c + dir * b, |_| true));
        }
        Some(c)
    };
    let mark = |c: f64, out: &mut Vec<Landmark>| {
        // Both sides of 1 / (x^2 - 2x + 1) run off the same way, and the search above can stop beside
        // the place: the asymptote is where the curve is highest (or lowest).
        let off = |c: f64| [-1.0, 1.0].iter().any(|&d| runs_off(f, c, d) != 0);
        let c = if off(c) {
            c
        } else {
            let high = |x: f64| { let y = f.y(x).abs(); if y.is_nan() { f64::NEG_INFINITY } else { -y } };
            let top = golden(high, c - step, c + step);
            let top = nice_x_within(top, 1e-6, |r| !f.y(r).is_finite() || f.y(r).abs() > 1e6);
            if off(top) { top } else { c }
        };
        if let Some(c) = far_end(c)
            && !out.iter().any(|l| l.kind == Kind::Asymptote && (l.x - c).abs() < step)
        {
            out.push(Landmark { kind: Kind::Asymptote, x: c, y: f64::NAN, words: None });
        }
    };

    // vertical asymptotes: the curve runs off between two samples
    for i in 0..N {
        let (ya, yb) = (ys[i], ys[i + 1]);
        let undefined_between = !ya.is_finite() || !yb.is_finite();
        if joined(i) && !undefined_between {
            continue;
        }
        // bisect to the break
        let (mut a, mut b) = (xs[i], xs[i + 1]);
        for _ in 0..60 {
            let m = (a + b) / 2.0;
            let (fa, fm) = (f.y(a), f.y(m));
            if fa.is_finite() && fm.is_finite() && ((fm - fa).abs() < (f.y(b) - fm).abs() || !f.y(b).is_finite()) {
                a = m;
            } else {
                b = m;
            }
        }
        let c = nice_x((a + b) / 2.0, |r| !f.y(r).is_finite() || f.y(r).abs() > 1e6);
        let left = f.y(c - 1e-7);
        let right = f.y(c + 1e-7);
        let big = |v: f64| v.is_finite() && v.abs() > 1e5;
        if big(left) || big(right) {
            mark(c, &mut out);
        }
    }
    // A sign change between two samples that is not a zero: the curve runs off to infinity
    // between them (1/(x - 1) with no sample at 1 can look joined: -800, then 320, then 133).
    for i in 0..N {
        let (ya, yb) = (ys[i], ys[i + 1]);
        if !(ya.is_finite() && yb.is_finite()) || ya == 0.0 || yb == 0.0 || ya.signum() == yb.signum() {
            continue;
        }
        let (mut a, mut b) = (xs[i], xs[i + 1]);
        for _ in 0..80 {
            let m = (a + b) / 2.0;
            let fm = f.y(m);
            if fm.is_finite() && fm.signum() == ya.signum() {
                a = m;
            } else {
                b = m;
            }
        }
        let size = ya.abs().max(yb.abs()).max(1.0);
        let (fa, fb) = (f.y(a), f.y(b));
        let blows = |v: f64| !v.is_finite() || v.abs() > 1e4 * size;
        if blows(fa) && blows(fb) {
            let c = nice_x((a + b) / 2.0, |r| !f.y(r).is_finite() || f.y(r).abs() > 1e6);
            mark(c, &mut out);
        }
    }
    // Both sides run off the same way between two samples: 1/(3x - 1)^2 looks like a high peak there. Going
    // up to the highest place shows it has none.
    for i in 1..N {
        let (a, m, b) = (ys[i - 1].abs(), ys[i].abs(), ys[i + 1].abs());
        if !(a.is_finite() && b.is_finite() && m >= a && m >= b && m > a.min(b)) || m <= 1.0 {
            continue;
        }
        let high = |x: f64| { let y = f.y(x).abs(); if y.is_nan() { f64::NEG_INFINITY } else { -y } };
        let top = golden(high, xs[i - 1], xs[i + 1]);
        if !f.y(top).is_finite() || f.y(top).abs() > 1e9 * m {
            mark(nice_x_within(top, 1e-6, |r| !f.y(r).is_finite() || f.y(r).abs() > 1e6 * m), &mut out);
        }
    }
    let mut breaks: Vec<(f64, f64)> = Vec::new(); // where the curve stops, and the side it is on
    // Where the curve stops being defined it may run off too slowly for the tests above: ln x is
    // only minus 16 at 0.0000001.
    for i in 0..N {
        let defined = |y: f64| y.is_finite();
        if defined(ys[i]) == defined(ys[i + 1]) {
            continue;
        }
        let (mut a, mut b) = (xs[i], xs[i + 1]);
        for _ in 0..80 {
            let m = (a + b) / 2.0;
            if defined(f.y(m)) == defined(ys[i]) { a = m } else { b = m }
        }
        let dir = if defined(ys[i]) { -1.0 } else { 1.0 };
        let c = nice_x((a + b) / 2.0, |r| !f.y(r).is_finite() && f.y(r + dir * 1e-7 * (1.0 + r.abs())).is_finite());
        breaks.push((c, dir));
        if runs_off(f, c, dir) != 0 {
            mark(c, &mut out);
        }
    }
    let near_asymptote = |x: f64, out: &Vec<Landmark>| out.iter().any(|l| l.kind == Kind::Asymptote && (l.x - x).abs() < 2.0 * step);
    let asymptote_in = |a: f64, b: f64, out: &Vec<Landmark>| out.iter().any(|l| l.kind == Kind::Asymptote && l.x >= a - 1e-12 && l.x <= b + 1e-12);

    // holes: undefined at a single point with the same limit on both sides
    let mut tries: Vec<f64> = Vec::new();
    let mut k = (x0 * 2.0).ceil();
    while k / 2.0 <= x1 {
        tries.push(k / 2.0);
        k += 1.0;
    }
    // (and at thirds, quarters, fifths, sixths and tenths, where the window is no larger than a graph of
    // homework has)
    if x1 - x0 <= 100.0 {
        for part in [3.0, 4.0, 5.0, 6.0, 10.0] {
            let more = ((x0 * part).ceil() as i64..=(x1 * part).floor() as i64).map(|k| k as f64 / part);
            tries.extend(more.filter(|x| !f.y(*x).is_finite()));
        }
        tries.sort_by(f64::total_cmp);
        tries.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    }
    for &x in &tries {
        if f.y(x).is_finite() || near_asymptote(x, &out) {
            continue;
        }
        if let (Some(l), Some(r)) = (f.side_limit(x, -1.0), f.side_limit(x, 1.0))
            && (l - r).abs() < 1e-5 * (1.0 + l.abs())
        {
            out.push(Landmark { kind: Kind::Hole, x, y: tidy(l), words: None });
            continue;
        }
        // (1 - cos x) / x^2: very near 0 rounding spoils it (0 / 0), so the limit is taken from
        // farther away, where both sides must come together
        let at = |h: f64| (f.y(x - h), f.y(x + h));
        let ((a, b), (c, d)) = (at(1e-2), at(1e-3));
        let (far, close) = ((a + b) / 2.0, (c + d) / 2.0);
        let size = 1.0 + close.abs();
        if (c - d).abs() <= 0.2 * (a - b).abs() + 1e-6 * size && (far - close).abs() < 1e-2 * size && (c - d).abs() < 0.1 * size {
            out.push(Landmark { kind: Kind::Hole, x, y: tidy(to_precision(close, 5)), words: None });
        }
    }

    if !flat {
        // zeros
        let mut zeros: Vec<(f64, bool)> = Vec::new();
        for i in 0..N {
            let (ya, yb) = (ys[i], ys[i + 1]);
            if !(ya.is_finite() && yb.is_finite()) || !joined(i) || asymptote_in(xs[i], xs[i + 1], &out) {
                continue;
            }
            if ya == 0.0 {
                // (a stretch that lies on the axis is no row of crossings)
                if yb == 0.0 && (i == 0 || ys[i - 1] == 0.0 || ys[i + 2..].first() == Some(&0.0)) || i > 1 && ys[i - 1] == 0.0 && ys[i - 2] == 0.0 {
                    continue;
                }
                let before = if i > 0 { ys[i - 1] } else { f.y(xs[i] - step) };
                let mut touches = before.is_finite() && before.signum() == yb.signum() && yb != 0.0;
                // (in a wide window the curve can cross here and come back before the next sample)
                let (l, r) = (f.y(xs[i] - step / 50.0), f.y(xs[i] + step / 50.0));
                if l * r < 0.0 && l.abs().min(r.abs()) > 1e-9 * local(i) {
                    touches = false;
                }
                zeros.push((xs[i], touches));
            } else if ya.signum() != yb.signum() && yb != 0.0 {
                let (mut a, mut b) = (xs[i], xs[i + 1]);
                for _ in 0..80 {
                    let m = (a + b) / 2.0;
                    if f.y(m).signum() == f.y(a).signum() {
                        a = m;
                    } else {
                        b = m;
                    }
                }
                zeros.push(((a + b) / 2.0, false));
            }
        }
        if let Some(&yl) = ys.last()
            && yl == 0.0
            && ys[N - 1] != 0.0
        {
            let before = ys[N - 1];
            zeros.push((xs[N], before.is_finite() && before.signum() == f.y(xs[N] + step).signum()));
        }
        // touching zeros: |y| dips to (almost) nothing without changing sign
        for i in 1..N {
            let (a, m, b) = (ys[i - 1], ys[i], ys[i + 1]);
            if !(a.is_finite() && m.is_finite() && b.is_finite()) || m == 0.0 {
                continue;
            }
            if m.abs() <= a.abs() && m.abs() <= b.abs() && a.signum() == m.signum() && b.signum() == m.signum() {
                let x = golden(|x| f.y(x).abs(), xs[i - 1], xs[i + 1]);
                // ((x - 3)^4 is so flat that rounding hides where its lowest point is: 3 is as good)
                let x = nice_x_within(x, 0.2 * step, |r| f.y(r).abs() <= f.y(x).abs() + 1e-12 * local(i).max(1.0));
                if f.y(x).abs() < 1e-7 * local(i) {
                    zeros.push((x, true));
                }
            }
        }
        // between a break and the first sample beside it: -ln(2x - 1) - 3 is 0 at 0.525, close to
        // its asymptote at 0.5
        for l in out.iter().filter(|l| l.kind == Kind::Asymptote) {
            breaks.extend([(l.x, -1.0), (l.x, 1.0)]);
        }
        // where the curve ends on the axis, as sqrt(4 - x^2) does at 2 (not x ln x at 0: no point there)
        for &(c, _) in &breaks {
            if f.y(c).abs() < 1e-9 && !zeros.iter().any(|z| (z.0 - c).abs() < step) {
                zeros.push((c, false));
            }
        }
        for (c, dir) in breaks {
            let mut a = c + dir * 1e-9 * (1.0 + c.abs());
            let Some(i) = (if dir > 0.0 { (0..=N).find(|&i| xs[i] > a) } else { (0..=N).rfind(|&i| xs[i] < a) }) else { continue };
            let mut b = xs[i];
            let (ya, yb) = (f.y(a), ys[i]);
            if ya.is_nan() || !yb.is_finite() || ya == 0.0 || yb == 0.0 || ya.signum() == yb.signum() {
                continue;
            }
            for _ in 0..80 {
                let m = (a + b) / 2.0;
                if f.y(m).signum() == ya.signum() { a = m } else { b = m }
            }
            if f.y(a).abs() < 1e-3 * (1.0 + yb.abs()) && !zeros.iter().any(|z| (z.0 - a).abs() < 1e-3 * step) {
                zeros.push(((a + b) / 2.0, false));
            }
        }
        for (x, touches) in zeros {
            let x = nice_x(x, |r| f.y(r).abs() < 1e-9 * scale.max(1.0));
            if out.iter().any(|l: &Landmark| matches!(l.kind, Kind::Crosses | Kind::Touches) && (l.x - x).abs() < step / 2.0) {
                continue;
            }
            out.push(Landmark { kind: if touches { Kind::Touches } else { Kind::Crosses }, x, y: 0.0, words: None });
        }
        // peaks and valleys: where the curve turns
        for i in 1..N {
            let (a, m, b) = (ys[i - 1], ys[i], ys[i + 1]);
            if !(a.is_finite() && m.is_finite() && b.is_finite()) || !joined(i - 1) || !joined(i) || asymptote_in(xs[i - 1], xs[i + 1], &out) {
                continue;
            }
            let peak = m >= a && m > b || m > a && m >= b;
            let valley = m <= a && m < b || m < a && m <= b;
            // Equal samples side by side: the two sides of one turn, or a level stretch. x^20 - 1
            // has a valley in the middle of one; |x - 1| + |x + 1| does not, it has corners where
            // the level stretch ends (next to a corner each step changes the height as much as the
            // step before; next to a flat valley, much more).
            if m == a {
                continue;
            }
            if m == b {
                let Some(j) = (i + 1..=N).find(|&j| ys[j] != m) else { continue };
                if !ys[j].is_finite() || (ys[j] > m) != (a > m) {
                    continue;
                }
                if j - i > 2 {
                    let steps = |k: usize| ys.get(k + 1).map_or(f64::NAN, |y| y - ys[k]).abs();
                    let x = nice_x_within((xs[i] + xs[j - 1]) / 2.0, 1.01 * step, |r| f.y(r) == m);
                    if steps(j + 1) > 1.5 * steps(j) && !near_asymptote(x, &out) {
                        out.push(Landmark { kind: if a < m { Kind::Peak } else { Kind::Valley }, x, y: tidy(m), words: None });
                    }
                    continue;
                }
            }
            if !(peak || valley) || (m - a).abs().max((m - b).abs()) < 1e-12 * local(i) {
                continue;
            }
            let x = if peak { golden(|x| -f.y(x), xs[i - 1], xs[i + 1]) } else { golden(|x| f.y(x), xs[i - 1], xs[i + 1]) };
            let y0 = f.y(x);
            let x = nice_x_within(x, 0.2 * step, |r| (f.y(r) - y0).abs() <= 1e-12 * local(i).max(1.0));
            let x = nice_x_within(x, 1e-5, |r| (f.y(r) - y0).abs() < 1e-9 * (1.0 + y0.abs()));
            if near_asymptote(x, &out) {
                continue;
            }
            let y = tidy(f.y(x));
            let kind = if peak { Kind::Peak } else { Kind::Valley };
            if !out.iter().any(|l| l.kind == kind && (l.x - x).abs() < step) {
                out.push(Landmark { kind, x, y, words: None });
            }
        }
        // A turn above the axis with both samples beside it below: it crosses twice between them.
        let turns: Vec<(f64, f64)> = out.iter().filter(|l| matches!(l.kind, Kind::Peak | Kind::Valley) && l.y != 0.0).map(|l| (l.x, l.y)).collect();
        for (x, y) in turns {
            let i = ((x - x0) / step).floor();
            for s in [x0 + i * step, x0 + (i + 1.0) * step] {
                let ys = f.y(s);
                if !ys.is_finite() || ys * y >= 0.0 || asymptote_in(s.min(x), s.max(x), &out) {
                    continue;
                }
                let (mut a, mut b) = (x, s);
                for _ in 0..80 {
                    let m = (a + b) / 2.0;
                    if f.y(m) * y > 0.0 { a = m } else { b = m }
                }
                let z = nice_x((a + b) / 2.0, |r| f.y(r).abs() < 1e-9);
                if f.y(z).abs() < 1e-6 * (1.0 + ys.abs()) && !out.iter().any(|l| matches!(l.kind, Kind::Crosses | Kind::Touches) && (l.x - z).abs() < 1e-3 * step) {
                    out.push(Landmark { kind: Kind::Crosses, x: z, y: 0.0, words: None });
                }
            }
        }
        // Where the curve touches the axis it turns, also when it is too flat there to see the turn
        // in the samples ((x - 1)^10). The turn and the touch are one place.
        let touched: Vec<f64> = out.iter().filter(|l| l.kind == Kind::Touches).map(|l| l.x).collect();
        for x in touched.into_iter().filter(|x| x - x0 > step && x1 - x > step) {
            if let Some(l) = out.iter_mut().find(|l| matches!(l.kind, Kind::Peak | Kind::Valley) && (l.x - x).abs() < 1.5 * step) {
                (l.x, l.y) = (x, 0.0);
                continue;
            }
            let (l, r) = (f.y(x - 2.0 * step), f.y(x + 2.0 * step));
            if l > 0.0 && r > 0.0 {
                out.push(Landmark { kind: Kind::Valley, x, y: 0.0, words: None });
            } else if l < 0.0 && r < 0.0 {
                out.push(Landmark { kind: Kind::Peak, x, y: 0.0, words: None });
            }
        }
        // sharp corners: the slope jumps (|x| at 0). A tight smooth bend changes its slope over
        // a stretch, so the jump must stay as the step gets smaller.
        for i in 1..N {
            let (a, m, b) = (ys[i - 1], ys[i], ys[i + 1]);
            if !(a.is_finite() && m.is_finite() && b.is_finite()) || !joined(i - 1) || !joined(i) || asymptote_in(xs[i - 1], xs[i + 1], &out) {
                continue;
            }
            let (sl, sr) = ((m - a) / step, (b - m) / step);
            if (sr - sl).abs() <= 0.2 * (1.0 + sl.abs().max(sr.abs())) {
                continue;
            }
            let jump = |x: f64, h: f64| {
                let (l, c, r) = (f.y(x - h), f.y(x), f.y(x + h));
                ((r - c) / h) - ((c - l) / h)
            };
            // the x where the slope jumps: where the slope is halfway between the two sides
            let half = (sl + sr) / 2.0;
            let up = sr > sl;
            let (mut lo, mut hi) = (xs[i - 1], xs[i + 1]);
            for _ in 0..80 {
                let x = (lo + hi) / 2.0;
                let h = 1e-9 * (1.0 + x.abs());
                let d = (f.y(x + h) - f.y(x - h)) / (2.0 * h);
                if (d < half) == up {
                    lo = x;
                } else {
                    hi = x;
                }
            }
            let x = nice_x_within((lo + hi) / 2.0, 1e-6, |r| {
                let h = 1e-6 * (1.0 + r.abs());
                jump(r, h).abs() > 1e-3
            });
            let (j6, j5) = (jump(x, 1e-6 * (1.0 + x.abs())), jump(x, 1e-5 * (1.0 + x.abs())));
            if !(j6.abs() > 1e-3 * (1.0 + sl.abs().max(sr.abs())) && j6.abs() > 0.5 * j5.abs()) || !f.y(x).is_finite() || near_asymptote(x, &out) {
                continue;
            }
            if !out.iter().any(|l| l.kind == Kind::Corner && (l.x - x).abs() < step) {
                out.push(Landmark { kind: Kind::Corner, x, y: tidy(f.y(x)), words: None });
            }
        }
        // inflection points: the bend changes sign. A straight piece's bend is rounding noise,
        // so only samples whose bend is clearly not zero count.
        let bend: Vec<f64> = xs.iter().map(|&x| second(f, x)).collect();
        let tiny = 1e-6 * scale / ((x1 - x0) * (x1 - x0)).max(1e-12);
        let clear: Vec<usize> = (0..=N).filter(|&i| bend[i].is_finite() && bend[i].abs() >= tiny).collect();
        for w in clear.windows(2) {
            let (i, j) = (w[0], w[1]);
            if j - i > 3 || bend[i].signum() == bend[j].signum() || !(i..j).all(|k| joined(k)) || asymptote_in(xs[i], xs[j], &out) {
                continue;
            }
            let (mut a, mut b) = (xs[i], xs[j]);
            for _ in 0..60 {
                let m = (a + b) / 2.0;
                if second(f, m).signum() == bend[i].signum() {
                    a = m;
                } else {
                    b = m;
                }
            }
            let x = nice_x_within((a + b) / 2.0, 1e-6, |r| second(f, r).abs() < 1e-4 * (1.0 + tiny));
            // (the bend measured across a corner is that of the corner)
            if near_asymptote(x, &out) || out.iter().any(|l| l.kind == Kind::Corner && (l.x - x).abs() < 2.5 * step) {
                continue;
            }
            out.push(Landmark { kind: Kind::Inflection, x, y: tidy(f.y(x)), words: None });
        }
    }
    // Two asymptotes close together in a wide window, with only a few samples between them: what is
    // between them is looked at on its own.
    let mut walls: Vec<f64> = out.iter().filter(|l| l.kind == Kind::Asymptote).map(|l| l.x).collect();
    walls.sort_by(f64::total_cmp);
    for w in walls.windows(2) {
        let gap = w[1] - w[0];
        if gap > 10.0 * step || gap < 1e-4 * step || !f.y((w[0] + w[1]) / 2.0).is_finite() {
            continue;
        }
        for l in landmarks(f, w[0] + 1e-3 * gap, w[1] - 1e-3 * gap) {
            let found = |o: &Landmark| o.kind == l.kind && (o.x - l.x).abs() < 1e-2 * gap;
            if matches!(l.kind, Kind::Crosses | Kind::Touches | Kind::Peak | Kind::Valley | Kind::Corner) && !out.iter().any(found) {
                out.push(l);
            }
        }
    }
    // the y-axis
    if x0 <= 0.0 && 0.0 <= x1 {
        let y = f.y(0.0);
        if y.is_finite() {
            out.push(Landmark { kind: Kind::YAxis, x: 0.0, y: tidy(y), words: None });
        }
    }
    out.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    out
}

fn second(f: &Function, x: f64) -> f64 {
    let h = 1e-3 * (1.0 + x.abs());
    let (a, m, b) = (f.y(x - h), f.y(x), f.y(x + h));
    (a - 2.0 * m + b) / (h * h)
}

/// The x in [a, b] where g is smallest (golden-section search).
fn golden(g: impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let r = (5f64.sqrt() - 1.0) / 2.0;
    let mut c = b - r * (b - a);
    let mut d = a + r * (b - a);
    for _ in 0..100 {
        if g(c) < g(d) {
            b = d;
        } else {
            a = c;
        }
        c = b - r * (b - a);
        d = a + r * (b - a);
    }
    (a + b) / 2.0
}

/// Horizontal asymptotes: (direction -1/0/+1, height).
pub fn horizontal_asymptotes(f: &Function, x0: f64, x1: f64) -> Vec<(i8, f64)> {
    let mut out = Vec::new();
    for dir in [-1.0, 1.0] {
        let mut ys = Vec::new();
        for v in [20.0, 50.0, 100.0, 300.0, 700.0, 1e3, 1e4, 1e6, 1e8, 1e10, 1e12] {
            let y = f.y(dir * v);
            // (beside a whole number too: sin(pi x) is 0 at each of them, and x^x has no other places)
            let beside = f.y(dir * (v + 0.3711));
            if !y.is_finite() || !beside.is_finite() || v >= 1e4 && (beside - y).abs() > 1e-4 * (1.0 + y.abs()) {
                break;
            }
            ys.push(y);
        }
        if ys.len() < 5 {
            continue;
        }
        let mut l = *ys.last().unwrap();
        // Still on its way there: 1 / sqrt(x) is 0.00001 and then 0.000001. Where steps that shrink
        // like that end up (Aitken's rule).
        let (p, q) = (ys[ys.len() - 2] - ys[ys.len() - 3], l - ys[ys.len() - 2]);
        if q != 0.0 && q.abs() < 0.5 * p.abs() && (q * q / (q - p)).abs() < 1e-4 {
            l -= q * q / (q - p);
        }
        let off: Vec<f64> = ys.iter().map(|y| (y - l).abs()).collect();
        let n = ys.len();
        if !(off[n - 2] < 1e-4 * (1.0 + l.abs()) && off[n - 3] <= off[n - 4] + 1e-12 && off[n - 2] <= off[n - 3] + 1e-12) {
            continue;
        }
        let inside: Vec<f64> = [0.0, 0.1, 0.3, 0.5, 0.7, 0.9, 1.0].iter().map(|t| f.y(x0 + (x1 - x0) * t)).filter(|v| v.is_finite()).collect();
        if !inside.is_empty() && inside.iter().all(|v| (v - l).abs() <= 1e-9 * (1.0 + l.abs())) {
            continue;
        }
        out.push((dir as i8, if l.abs() < 2e-6 { 0.0 } else { to_precision(l, 6) }));
    }
    if out.len() == 2 && out[0].1 == out[1].1 {
        return vec![(0, out[0].1)];
    }
    out
}

/// Where a row starts or ends at a number, its end is a dot: solid if that x belongs to the row,
/// open if not. Where the next row carries on at the same height, there is no dot.
fn piecewise_dots(f: &Function) -> Vec<EndDot> {
    let Some(rows) = &f.rows else { return vec![] };
    let limit = |r: Option<&Row>, b: f64| -> Option<f64> {
        let r = r?;
        let v = r.f.y(b);
        if v.is_finite() {
            return Some(if v.abs() < 1e-12 { 0.0 } else { v });
        }
        match (r.f.side_limit(b, -1.0), r.f.side_limit(b, 1.0)) {
            (Some(a), Some(c)) if (a - c).abs() < 1e-4 * (1.0 + a.abs()) => Some(a),
            _ => None,
        }
    };
    let mut ends: Vec<f64> = Vec::new();
    for p in rows.iter().filter(|p| !p.range.otherwise) {
        for v in [p.range.lo, p.range.hi].into_iter().chain(p.range.not.iter().copied()) {
            if v.is_finite() && !ends.contains(&v) {
                ends.push(v);
            }
        }
    }
    ends.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut dots: Vec<EndDot> = Vec::new();
    for &b in &ends {
        let eps = 1e-7 * (1.0 + b.abs());
        let at = row_at(rows, b).and_then(|r| {
            let v = r.f.y(b);
            v.is_finite().then_some(if v.abs() < 1e-12 { 0.0 } else { v })
        });
        let heights: Vec<f64> = [row_at(rows, b - eps), row_at(rows, b + eps)].into_iter().filter_map(|r| limit(r, b)).collect();
        let continuous = at.is_some_and(|a| heights.iter().all(|y| (y - a).abs() < 1e-4 * (1.0 + y.abs())));
        if continuous && heights.len() == 2 {
            continue; // a smooth join, no dot
        }
        if let Some(a) = at {
            dots.push(EndDot { open: false, x: b, y: a, label: format!("solid dot at {}, {}", say(b), say(a)) });
        }
        let mut seen: Vec<f64> = Vec::new();
        for h in heights {
            let y = precision8(h);
            if seen.contains(&y) {
                continue;
            }
            seen.push(y);
            if at.is_some_and(|a| (y - a).abs() < 1e-4 * (1.0 + y.abs())) {
                continue;
            }
            dots.push(EndDot { open: true, x: b, y, label: format!("open dot at {}, {}", say(b), say(y)) });
        }
    }
    // Name what happens at each x: a jump when the two sides go to different heights; a hole
    // when both sides go to the same height but the value there is missing or elsewhere.
    let xs: Vec<f64> = {
        let mut v: Vec<f64> = Vec::new();
        for d in &dots {
            if !v.contains(&d.x) {
                v.push(d.x);
            }
        }
        v
    };
    for b in xs {
        let eps = 1e-7 * (1.0 + b.abs());
        let sides: Vec<f64> = [row_at(rows, b - eps), row_at(rows, b + eps)].into_iter().filter_map(|r| limit(r, b)).collect();
        let jump = sides.len() == 2 && (sides[0] - sides[1]).abs() >= 1e-4 * (1.0 + sides[0].abs());
        for d in dots.iter_mut().filter(|d| d.x == b) {
            if jump {
                d.label = format!("jump at x = {}: {}", say(b), d.label);
            } else if sides.len() == 2 && d.open {
                d.label = format!("hole at {}, {}: both sides go to {}", say(b), say(d.y), say(d.y));
            } else if sides.len() == 2 {
                d.label = format!("the value at x = {} is {}, away from the curve", say(b), say(d.y));
            }
        }
    }
    dots
}
fn precision8(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let mag = v.abs().log10().floor() as i32;
    let k = 10f64.powi(7 - mag);
    (v * k).round() / k
}

/// A drawing's points of interest and its dots, with the words said for them.
fn drawn_landmarks(s: &crate::draw::Shape, x0: f64, x1: f64) -> Vec<Landmark> {
    let mut out = Vec::new();
    for m in s.landmarks() {
        let (kind, words) = match m.kind {
            "x-axis" | "origin" => (if m.touches { Kind::Touches } else { Kind::Crosses }, None),
            "y-axis" => (Kind::YAxis, None),
            "maximum" => (Kind::Peak, None),
            "minimum" => (Kind::Valley, None),
            "corner" => (Kind::Corner, Some(format!("sharp corner at {}, {}", say(m.x), say(m.y)))),
            _ => (
                Kind::End,
                Some(format!("{} at {}, {}{}", if m.start { "starts" } else { "ends" }, say(m.x), say(m.y), if m.included { "" } else { ", not including that point" })),
            ),
        };
        out.push(Landmark { kind, x: m.x, y: m.y, words });
        if m.kind == "origin" {
            out.push(Landmark { kind: Kind::YAxis, x: 0.0, y: 0.0, words: None });
        }
    }
    for d in s.dots() {
        let (kind, words) = if d.jump {
            (Kind::Jump, format!("jump at x = {}: {} at {}, {}", say(d.x), d.kind(), say(d.x), say(d.y)))
        } else if d.hole {
            (Kind::Hole, format!("hole at {}, {}", say(d.x), say(d.y)))
        } else if d.away {
            (Kind::Dot, format!("the value at x = {} is {}, away from the curve", say(d.x), say(d.y)))
        } else {
            (Kind::Dot, format!("{} at {}, {}", d.kind(), say(d.x), say(d.y)))
        };
        out.push(Landmark { kind, x: d.x, y: d.y, words: Some(words) });
    }
    out.retain(|l| l.x >= x0 - 1e-9 && l.x <= x1 + 1e-9);
    out.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    out
}

/// The words for one function, as graph lines and I (describe) say them.
pub fn describe(f: &Function, x0: f64, x1: f64) -> Vec<String> {
    describe_hiding(f, x0, x1, &[])
}

/// What a teacher can keep back from students: (key, words, kinds).
pub const HIDEABLE: [(&str, &str); 6] = [
    ("zeros", "where it crosses the x-axis (zeros)"),
    ("yIntercept", "where it crosses the y-axis"),
    ("extrema", "peaks and valleys"),
    ("holes", "holes, jumps and dots"),
    ("asymptotes", "asymptotes"),
    ("corners", "sharp corners, cusps and where the curve ends"),
];
/// The kinds of points each choice keeps back.
pub fn hidden_kinds(hide: &[String]) -> Vec<Kind> {
    let mut out = Vec::new();
    for h in hide {
        match h.as_str() {
            "zeros" => out.extend([Kind::Crosses, Kind::Touches]),
            "yIntercept" => out.push(Kind::YAxis),
            "extrema" => out.extend([Kind::Peak, Kind::Valley]),
            "holes" => out.extend([Kind::Hole, Kind::Jump, Kind::Dot]),
            "asymptotes" => out.push(Kind::Asymptote),
            "corners" => out.extend([Kind::Corner, Kind::End]),
            _ => {}
        }
    }
    out
}

/// What a student copy's graph keeps back, as HIDEABLE's keys, from its "hidden" list (the file
/// names the points themselves: "x-axis", "maximum"...).
pub fn hidden_keys(record: &GraphRecord) -> Vec<String> {
    let Some(list) = record.rest.get("hidden").and_then(|h| h.as_array()) else { return vec![] };
    [("x-axis", "zeros"), ("y-axis", "yIntercept"), ("maximum", "extrema"), ("open-point", "holes"), ("asymptote", "asymptotes"), ("corner", "corners")]
        .into_iter()
        .filter(|(name, _)| list.iter().any(|h| h.as_str() == Some(name)))
        .map(|(_, key)| key.to_string())
        .collect()
}

/// The description with some kinds of points left out (a student copy): from left to right
/// (walk.rs). "beyond" in `hide` keeps back only what is outside the window.
pub fn describe_hiding(f: &Function, x0: f64, x1: f64, hide: &[String]) -> Vec<String> {
    if let Some(s) = &f.sampled {
        return s.marks.iter().filter_map(|l| l.words.clone()).collect();
    }
    let hidden = hidden_kinds(hide);
    let marks: Vec<Landmark> = landmarks(f, x0, x1).into_iter().filter(|l| !hidden.contains(&l.kind)).collect();
    if f.shape.is_some() {
        return crate::walk::walk(f, x0, x1, &marks);
    }
    if !(0..=400).any(|i| f.y(x0 + (x1 - x0) * i as f64 / 400.0).is_finite()) {
        return vec![format!("is not defined anywhere from x = {} to {}", say(x0), say(x1))];
    }
    if hidden.is_empty() && marks.iter().all(|m| m.kind == Kind::YAxis) {
        // sqrt(-x^2): defined at one place only; sqrt(x^2 - 4) from minus 2 to 2 at two
        let places: Vec<f64> = (0..=400).map(|i| x0 + (x1 - x0) * i as f64 / 400.0).filter(|&x| f.y(x).is_finite()).collect();
        if let [x] = places[..] {
            return vec![format!("is only the point {}, {}", say(x), say(tidy(f.y(x))))];
        }
        if let [x, z] = places[..] {
            return vec![format!("is only the points {}, {} and {}, {}", say(x), say(tidy(f.y(x))), say(z), say(tidy(f.y(z))))];
        }
    }
    let mut parts = if hidden.is_empty() { crate::walk::walk(f, x0, x1, &marks) } else { crate::walk::in_order(&marks) };
    for (dir, y) in if hide.iter().any(|h| h == "asymptotes" || h == "beyond") { vec![] } else { horizontal_asymptotes(f, x0, x1) } {
        let side = match dir {
            0 => " on both sides",
            -1 => " as x goes to minus infinity",
            _ => " as x goes to infinity",
        };
        let words = format!("horizontal asymptote y = {}{side}", say(y));
        // (the one far to the left comes first)
        if dir == -1 { parts.insert(0, words) } else { parts.push(words) }
    }
    parts
}

/// The points of interest of a function in pieces: each piece's own, found only where that
/// piece is the one in use (never across a jump); then what happens where pieces meet or stop:
/// a peak or valley, a zero, a sharp corner, where the curve starts or ends; then its dots.
fn piecewise_landmarks(f: &Function, x0: f64, x1: f64) -> Vec<Landmark> {
    let rows = f.rows.as_ref().unwrap();
    let mut cuts: Vec<f64> = Vec::new();
    for p in rows.iter().filter(|p| !p.range.otherwise) {
        for v in [p.range.lo, p.range.hi].into_iter().chain(p.range.not.iter().copied()) {
            if v.is_finite() && v > x0 - 1e-9 && v < x1 + 1e-9 && !cuts.iter().any(|c| near(*c, v)) {
                cuts.push(v);
            }
        }
    }
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut bounds = vec![x0];
    bounds.extend(cuts.iter().copied().filter(|&c| c > x0 + 1e-9 && c < x1 - 1e-9));
    bounds.push(x1);
    let mut out = Vec::new();
    for w in bounds.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b - a < 1e-9 {
            continue;
        }
        let Some(row) = row_at(rows, (a + b) / 2.0) else { continue };
        let pad = (b - a) * 1e-6;
        let edge = (b - a) * 1e-3;
        for l in landmarks(&row.f, a + pad, b - pad) {
            let inside = (a == x0 || l.x > a + edge) && (b == x1 || l.x < b - edge);
            if l.kind != Kind::YAxis && inside {
                out.push(l);
            }
        }
    }
    let has_dot = |b: f64| f.dots.iter().any(|d| near(d.x, b));
    for &b in &cuts {
        let h = 1e-4 * (1.0 + b.abs());
        let eps = 1e-7 * (1.0 + b.abs());
        let v = f.y(b);
        let (l, r) = (f.y(b - h), f.y(b + h));
        let left_row = row_at(rows, b - eps).is_some();
        let right_row = row_at(rows, b + eps).is_some();
        // Ends are looked for from minus B to B, B the larger end of the window: an end there
        // is only where the search stops, not where the curve stops, so it is not said.
        let edge = b.abs() >= x0.abs().max(x1.abs()) - 1e-9;
        if v.is_finite() {
            if l.is_finite() && r.is_finite() && v > l && v > r {
                out.push(Landmark { kind: Kind::Peak, x: b, y: v, words: None });
            }
            if l.is_finite() && r.is_finite() && v < l && v < r {
                out.push(Landmark { kind: Kind::Valley, x: b, y: v, words: None });
            }
            if v == 0.0 {
                let touches = l.is_finite() && r.is_finite() && l != 0.0 && l.signum() == r.signum();
                out.push(Landmark { kind: if touches { Kind::Touches } else { Kind::Crosses }, x: b, y: 0.0, words: None });
            }
            if !has_dot(b) && l.is_finite() && r.is_finite() {
                let (sl, sr) = ((v - l) / h, (r - v) / h);
                if (sl - sr).abs() > 1e-3 * (1.0 + sl.abs()) {
                    out.push(Landmark { kind: Kind::Corner, x: b, y: v, words: Some(format!("sharp corner at {}, {}", say(b), say(v))) });
                }
            }
        }
        // Where the curve starts or ends (an open end: the point is not on it).
        let tidy0 = |y: f64| if y.abs() < 1e-9 { 0.0 } else { y };
        let end = |dir: f64| -> Option<(f64, bool)> {
            if v.is_finite() {
                return Some((tidy0(v), true));
            }
            row_at(rows, b + dir * eps).and_then(|r| r.f.side_limit(b, dir)).map(|y| (tidy0(y), false))
        };
        // The curve runs off beside the end (ln x at 0): a vertical asymptote, not an end.
        if !v.is_finite() {
            for dir in [-1.0, 1.0] {
                let Some(row) = row_at(rows, b + dir * eps) else { continue };
                let (near_v, far_v) = (row.f.y(b + dir * 1e-9 * (1.0 + b.abs())), row.f.y(b + dir * 1e-3 * (1.0 + b.abs())));
                if row.f.side_limit(b, dir).is_none() && near_v.is_finite() && far_v.is_finite() && near_v.abs() > far_v.abs() + 1.0 {
                    if !out.iter().any(|l: &Landmark| l.kind == Kind::Asymptote && near(l.x, b)) {
                        out.push(Landmark { kind: Kind::Asymptote, x: b, y: f64::NAN, words: None });
                    }
                }
            }
        }
        if edge {
            continue;
        }
        if !left_row && right_row && let Some((y, inc)) = end(1.0) {
            let w = format!("the curve starts at {}, {}{}", say(b), say(y), if inc { "" } else { ", not including that point" });
            out.push(Landmark { kind: Kind::End, x: b, y, words: Some(w) });
        }
        if left_row && !right_row && let Some((y, inc)) = end(-1.0) {
            let w = format!("the curve ends at {}, {}{}", say(b), say(y), if inc { "" } else { ", not including that point" });
            out.push(Landmark { kind: Kind::End, x: b, y, words: Some(w) });
        }
    }
    if x0 <= 0.0 && x1 >= 0.0 {
        let y = f.y(0.0);
        if y.is_finite() {
            out.push(Landmark { kind: Kind::YAxis, x: 0.0, y: if y.abs() < 1e-12 { 0.0 } else { y }, words: None });
        }
    }
    for d in f.dots.iter().filter(|d| d.x >= x0 - 1e-9 && d.x <= x1 + 1e-9) {
        out.push(Landmark { kind: if d.open { Kind::Hole } else { Kind::Dot }, x: d.x, y: d.y, words: Some(d.label.clone()) });
    }
    out.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    out
}

/// The window's heights: fitted to the curves (tails near asymptotes left out, or one tall
/// spike would squash the rest of the graph flat).
pub fn fit_y_range(functions: &[Function], x0: f64, x1: f64) -> [f64; 2] {
    let mut ys = Vec::new();
    for f in functions {
        for i in 0..=400 {
            let y = f.y(x0 + (x1 - x0) * i as f64 / 400.0);
            if y.is_finite() {
                ys.push(y);
            }
        }
    }
    if ys.is_empty() {
        return [-5.0, 5.0];
    }
    ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pick = |q: f64| ys[((q * (ys.len() - 1) as f64).round() as usize).min(ys.len() - 1)];
    let (mut lo, mut hi) = (pick(0.03).min(0.0), pick(0.97).max(0.0));
    let mut keys = vec![0.0];
    for f in functions {
        for l in landmarks(f, x0, x1) {
            if l.y.is_finite() && l.kind != Kind::Inflection {
                keys.push(l.y);
            }
        }
    }
    let kmin = keys.iter().cloned().fold(f64::INFINITY, f64::min);
    let kmax = keys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let span = kmax - kmin;
    if keys.len() > 2 && span > 1e-9 && hi - lo > 25.0 * span.max(1.0) {
        let room = span.max(1.0) * 1.5;
        let (zlo, zhi) = (lo.max(kmin - room), hi.min(kmax + room));
        if ys.iter().filter(|&&y| y >= zlo && y <= zhi).count() as f64 >= 0.4 * ys.len() as f64 {
            lo = zlo;
            hi = zhi;
        }
    }
    if hi - lo < 1e-9 {
        lo -= 1.0;
        hi += 1.0;
    }
    let pad = (hi - lo) * 0.1;
    [nice(lo - pad, false), nice(hi + pad, true)]
}

/// The functions a graph record holds (with derivatives when asked for).
pub fn functions_of(record: &GraphRecord) -> Vec<Function> {
    base_of(record).0
}

/// The functions a graph record holds, each with its key: drawn functions first ("drawn:0", its
/// derivatives "d1:drawn:0"), then equations ("eq:0", "d1:eq:0").
pub fn base_of(record: &GraphRecord) -> (Vec<Function>, Vec<String>) {
    let mut out = Vec::new();
    let mut keys = Vec::new();
    // Curves known by their points come first (read from a page), then those made from
    // equations. Vertical lines are not functions of x (a dashed one may be an asymptote);
    // curves of one colour (and one name) side by side along x are the pieces of one function.
    let all: Vec<serde_json::Value> = record.rest.get("curves").and_then(|c| c.as_array()).cloned().unwrap_or_default();
    let all: Vec<serde_json::Value> = all.into_iter().filter(|c| c.get("samples").or_else(|| c.get("corners")).is_some()).collect();
    let (verticals, curves): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) = all.iter().partition(|c| is_vertical(c));
    // (a dashed line from a point down to the axis is no asymptote: that one goes most of the way)
    let tall = record.span.y[1] - record.span.y[0];
    let dashed: Vec<f64> = verticals.iter().filter(|c| c["dashed"].as_bool() == Some(true))
        .filter(|c| (c["corners"][0][1].as_f64().unwrap_or(0.0) - c["corners"][1][1].as_f64().unwrap_or(0.0)).abs() >= 0.6 * tall)
        .filter_map(|c| c["corners"][0][0].as_f64()).collect();
    let dots: Vec<serde_json::Value> = record.points.iter().filter(|p| p.get("function").is_none_or(|v| v.is_null())).cloned().collect();
    let slack = 0.02 * (record.span.x[1] - record.span.x[0]);
    let points_of = |c: &serde_json::Value| -> Vec<(f64, f64)> {
        c.get("corners").or_else(|| c.get("samples")).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?))).collect()
    };
    // (curves, x ranges, colour, dashed, label)
    type Group<'a> = (Vec<&'a serde_json::Value>, Vec<(f64, f64)>, String, bool, Option<String>);
    let mut groups: Vec<Group> = Vec::new();
    for c in &curves {
        let pts = points_of(c);
        if pts.is_empty() {
            continue;
        }
        let range = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let colour = c["color"].as_str().unwrap_or("").to_string();
        let dashed_c = c["dashed"].as_bool().unwrap_or(false);
        let label = c["label"].as_str().filter(|l| !l.is_empty()).map(String::from);
        let found = groups.iter_mut().find(|g| {
            g.2 == colour
                && g.3 == dashed_c
                && !colour.is_empty()
                && (label.is_none() || g.4.is_none() || label == g.4)
                && g.1.iter().all(|r| range.0 >= r.1 - slack || range.1 <= r.0 + slack)
        });
        match found {
            Some(g) => {
                g.0.push(c);
                g.1.push(range);
                if g.4.is_none() {
                    g.4 = label;
                }
            }
            None => groups.push((vec![c], vec![range], colour, dashed_c, label)),
        }
    }
    // A level line that is dashed or goes the whole way is more often an asymptote than the function
    // of the graph: it is called by its height and comes after the others.
    let wide = record.span.x[1] - record.span.x[0];
    let level = |g: &Group| -> Option<String> {
        let y = points_of(g.0.first()?).first()?.1;
        let flat = g.4.is_none() && g.0.iter().all(|c| points_of(c).iter().all(|p| p.1 == y));
        let whole = g.1.iter().map(|r| r.1 - r.0).sum::<f64>() >= 0.95 * wide;
        (flat && (g.3 || whole)).then(|| format!("{} y = {}", if g.3 { "dashed line" } else { "line" }, say(y)))
    };
    let lines: Vec<Option<String>> = groups.iter().map(level).collect();
    let lines = if lines.iter().all(Option::is_some) { vec![None; groups.len()] } else { lines };
    let n = groups.len();
    let bare: Vec<crate::sampled::Sampled> = groups.iter().map(|g| crate::sampled::Sampled::group(&g.0, &[], &[])).collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| lines[i].is_some());
    let reach = |ranges: &[(f64, f64)], x: f64| ranges.iter().any(|r| x >= r.0 - slack && x <= r.1 + slack);
    for (place, &i) in order.iter().enumerate() {
        let (members, ranges, _, _, label) = &groups[i];
        let label = label.clone().or_else(|| lines[i].clone()).unwrap_or_else(|| if n > 1 { format!("function {}", place + 1) } else { "the function".into() });
        // its dots: those on it. A dot on no curve goes to those that reach it along x (a value
        // apart from the curve), or to all; not to an asymptote
        let own: Vec<serde_json::Value> = dots
            .iter()
            .filter(|d| {
                let x = d["coordinate"][0].as_f64().unwrap_or(f64::NAN);
                let y = d["coordinate"][1].as_f64().unwrap_or(f64::NAN);
                let on = |k: usize| bare[k].holds((x, y), (slack, 0.02 * tall));
                on(i) || (!(0..n).any(on) && lines[i].is_none() && (reach(ranges, x) || !groups.iter().any(|g| reach(&g.1, x))))
            })
            .cloned()
            .collect();
        // a dashed vertical line it runs off beside: a piece ends close to it, or leaves the graph
        // at the top or the bottom on its way there
        let off = |a: f64, dir: f64| -> Option<(f64, f64, f64)> {
            let ((x, y), before) = bare[i].end_beside(a, dir)?;
            let edge = (y - record.span.y[0]).abs().min((y - record.span.y[1]).abs()) <= 0.04 * tall;
            (edge && (x - a).abs() <= 0.25 * wide && y != before).then(|| (a, dir, (y - before).signum()))
        };
        let between = |a: f64| !bare[i].y(a).is_finite() || bare[i].jumps(a);
        let runs_off: Vec<(f64, f64, f64)> = dashed.iter().filter(|a| between(**a)).flat_map(|&a| [off(a, -1.0), off(a, 1.0)]).flatten().collect();
        let asym: Vec<f64> = dashed.iter().copied().filter(|&a| runs_off.iter().any(|r| r.0 == a) || ranges.iter().any(|r| (r.0 - a).abs() <= slack || (r.1 - a).abs() <= slack)).collect();
        let mut s = crate::sampled::Sampled::group(members, &own, &asym);
        s.runs_off = runs_off;
        out.push(Function::sampled(&label, s));
        keys.push(format!("curve:{i}"));
    }
    for (i, d) in drawings_of(record).iter().enumerate() {
        if d.pieces.is_empty() {
            continue;
        }
        let f = Function::drawn(&format!("{}(x), drawn", d.name), crate::draw::Shape::drawn(&crate::draw::Drawing { pieces: d.pieces.clone() }));
        out.push(f.clone());
        keys.push(format!("drawn:{i}"));
        for k in 1..=d.derivative.unwrap_or(0).min(2) {
            out.push(f.derivative(k));
            keys.push(format!("d{k}:drawn:{i}"));
        }
    }
    for (i, fr) in record.functions.iter().enumerate() {
        if let Ok(f) = Function::from_saved(&fr.latex) {
            out.push(f.clone());
            keys.push(format!("eq:{i}"));
            for k in 1..=fr.derivative.unwrap_or(0).min(2) {
                out.push(f.derivative(k));
                keys.push(format!("d{k}:eq:{i}"));
            }
        }
    }
    (out, keys)
}

/// A straight line drawn up and down (two corners at one x): not a function of x.
pub fn is_vertical(c: &serde_json::Value) -> bool {
    c["kind"].as_str() != Some("curve")
        && c["corners"].as_array().is_some_and(|k| k.len() == 2 && k[0][0].as_f64().is_some() && k[0][0].as_f64() == k[1][0].as_f64())
}

/// A line that a page draws to show an asymptote: a dashed straight line, or a level one that goes
/// the whole way across the graph.
pub fn is_guide_line(c: &serde_json::Value, span: &Span) -> bool {
    let points: Vec<(f64, f64)> = c.get("corners").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?))).collect();
    let ([a, b], false) = (&points[..], c["kind"].as_str() == Some("curve")) else { return false };
    c["dashed"].as_bool() == Some(true) || (a.1 == b.1 && (b.0 - a.0).abs() >= 0.95 * (span.x[1] - span.x[0]))
}

/// A graph's drawn functions: { name, pieces, derivative? }. (The first version kept one, as
/// graph.drawing.)
pub fn drawings_of(record: &GraphRecord) -> Vec<crate::draw::Named> {
    if let Some(v) = record.rest.get("drawings") {
        return serde_json::from_value(v.clone()).unwrap_or_default();
    }
    match record.rest.get("drawing").and_then(|d| d.get("pieces")) {
        Some(p) => vec![crate::draw::Named { name: "f".into(), pieces: serde_json::from_value(p.clone()).unwrap_or_default(), derivative: None }],
        None => vec![],
    }
}

/// A new graph of equations, with its description (the text the graph line shows).
pub fn make_graph(latex: &[String], derivatives: u8) -> Result<GraphRecord, String> {
    make_graph_in(latex, derivatives, None, None)
}

/// The same, shown for x and y as given (None: x from minus 5 to 5, y fitted to the curves).
pub fn make_graph_in(latex: &[String], derivatives: u8, x: Option<[f64; 2]>, y: Option<[f64; 2]>) -> Result<GraphRecord, String> {
    let mut fs = Vec::new();
    let mut records = Vec::new();
    for l in latex {
        let f = Function::from_latex(l)?;
        records.push(FunctionRecord { latex: l.clone(), derivative: (derivatives > 0).then_some(derivatives), rest: Default::default() });
        fs.push(f.clone());
        for k in 1..=derivatives.min(2) {
            fs.push(f.derivative(k));
        }
    }
    let x = x.unwrap_or([-5.0, 5.0]);
    let y = y.unwrap_or_else(|| fit_y_range(&fs, x[0], x[1]));
    // which function's end each dot is
    let points: Vec<serde_json::Value> = latex
        .iter()
        .enumerate()
        .filter_map(|(i, l)| Function::from_latex(l).ok().map(|f| (i, f)))
        .flat_map(|(i, f)| {
            f.dots
                .iter()
                .map(|d| serde_json::json!({"kind": if d.open { "open dot" } else { "solid dot" }, "coordinate": [d.x, d.y], "label": d.label, "function": i}))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut record = GraphRecord { summary: String::new(), span: Span { x, y }, functions: records, points, rest: Default::default() };
    record.summary = summary(&fs, &record.span);
    Ok(record)
}

/// The description written again, for a graph saved by an older version: descriptions grouped by
/// kind (all crossings, then all peaks) became ones told from left to right. None when there is
/// nothing to change, or when the words are not only the program's own description: a student copy
/// that keeps something back, a graph shown as its equation, one with notes from a .tex file, or one
/// read from a picture. `curves_in_words` describes a graph read from a PDF (nb-core's PDF reader does,
/// so that both use the same words).
pub fn retold(g: &serde_json::Value, curves_in_words: impl Fn(&serde_json::Value) -> String) -> Option<String> {
    let has = |k: &str| g.get(k).is_some_and(|v| !v.is_null() && *v != serde_json::json!(false) && *v != serde_json::json!([]));
    if ["hidden", "asEquation", "read", "units"].iter().any(|k| has(k)) {
        return None;
    }
    let old = g["summary"].as_str()?;
    let new = if has("curves") {
        // read exactly from a PDF
        if has("functions") || !old.starts_with("The graph shows x from") {
            return None;
        }
        let list = |k: &str| g.get(k).filter(|v| v.is_array()).cloned().unwrap_or_else(|| serde_json::json!([]));
        let mut curves = list("curves");
        let left = |c: &serde_json::Value| c["start"][0].as_f64().unwrap_or(0.0).min(c["end"][0].as_f64().unwrap_or(0.0));
        if !curves.as_array()?.iter().all(|c| c["start"].is_array() && c["end"].is_array() && c["continues"].is_array() && c["dashed"].is_boolean()) {
            return None;
        }
        curves.as_array_mut()?.sort_by(|a, b| left(a).total_cmp(&left(b)));
        curves_in_words(&serde_json::json!({"axis_span": g["span"], "curves": curves, "points": list("points"), "marks": list("marks"), "left_out": list("left_out"), "blank_grid": false}))
    } else {
        let rec: GraphRecord = serde_json::from_value(g.clone()).ok()?;
        let (fs, _) = base_of(&rec);
        let first = fs.first()?;
        let end = summary(&[], &rec.span);
        if !old.starts_with(&first.label) || !old.ends_with(end.trim_start_matches(". ")) || fs.iter().map(|f| f.dots.len()).sum::<usize>() > rec.points.len() {
            return None;
        }
        summary(&fs, &rec.span)
    };
    (new != old).then_some(new)
}

pub fn summary(fs: &[Function], span: &Span) -> String {
    let pieces: Vec<String> = fs
        .iter()
        .map(|f| {
            let words = describe(f, span.x[0], span.x[1]);
            let name = if f.notes.is_empty() { f.label.clone() } else { format!("{} ({})", f.label, f.notes.join("; ")) };
            if words.is_empty() { name } else { format!("{name}: {}", words.join("; ")) }
        })
        .collect();
    format!(
        "{}. Shown for x from {} to {} and y from {} to {}.",
        pieces.join(". "),
        say(span.x[0]),
        say(span.x[1]),
        say(span.y[0]),
        say(span.y[1])
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(l: &str) -> Function {
        Function::from_latex(l).unwrap()
    }
    #[test]
    fn a_letter_on_both_sides_is_not_a_function() {
        // x = ln(x) must not be graphed as y = ln(x)
        for l in ["x = \\ln(x)", "x = x^{2} - 2", "y = 2y + 1", "t = \\sin(t)"] {
            let e = Function::from_latex(l).err().unwrap_or_else(|| panic!("{l} was graphed"));
            assert!(e.contains("is on both sides of the ="), "{l}: {e}");
        }
        // other letters still graph: A = 1200 - 4y^2 goes across in y, and so does x = 1/y
        assert_eq!(f("A = 1200 - 4y^{2}").var, "y");
        assert_eq!(f("x = \\frac{1}{y}").var, "y");
        assert_eq!(f("y = \\ln(x)").var, "x");
    }

    /// y = mx + b made a graph that "is not defined anywhere from x = minus 5 to 5", which is false:
    /// it has no value only because m and b have none.
    #[test]
    fn a_graph_says_what_it_has_no_value_for() {
        let cannot = |what: &str| format!(" has {what} in it, which cannot be graphed.");
        let cases = [
            ("y = m x + b", "y = mx + b has the letters m and b in it. Put numbers in their place to graph it.".to_string()),
            ("m x + b", "y = mx + b has the letters m and b in it. Put numbers in their place to graph it.".into()),
            ("y = a x^2", "y = ax^2 has the letter a in it. Put a number in its place to graph it.".into()),
            ("f(x) = a x^2 + b x + c", "f(x) = ax^2 + bx + c has the letters a, b and c in it. Put numbers in their place to graph it.".into()),
            ("y = x^n", "y = x^n has the letter n in it. Put a number in its place to graph it.".into()),
            ("y = x_0 + 2x", "y = x_0 + 2x has x_0 in it. Put a number in its place to graph it.".into()),
            ("y = x + theta", "y = x + theta has the letter theta in it. Put a number in its place to graph it.".into()),
            ("y = sin theta", "y = sin theta has the letter theta in it. Write x in its place to graph it.".into()),
            ("y = f(x)", "y = f(x) has the function f in it. Write its formula there to graph it.".into()),
            ("y = 2g(x + 1)", "y = 2g(x + 1) has the function g in it. Write its formula there to graph it.".into()),
            // (it was the straight line "f times 3")
            ("y = f(3)", "y = f(3) has the function f in it. Write its formula there to graph it.".into()),
            ("y = f'(x)", format!("y = f'(x){}", cannot("a derivative"))),
            ("y = d/dx (x^2)", format!("y = d/dx (x^2){}", cannot("a derivative"))),
            ("y = x d/dx [x^2]", format!("y = xd/dx [x^2]{}", cannot("a derivative"))),
            ("dy/dx", format!("y = dy/dx{}", cannot("a derivative"))),
            ("dT/dt", format!("y = (dT)/dt{}", cannot("a derivative"))),
            ("y = d^2/dx^2 (x^3)", format!("y = d^2/dx^2(x^3){}", cannot("a derivative"))),
            ("y = int_0^x t^2 dt", format!("y = int_0^x t^2 dt{}", cannot("an integral"))),
            ("y = 2x dx", format!("y = 2x dx{}", cannot("dx"))),
            ("y = sum_(k=0)^3 x^k", format!("y = sum_(k = 0)^3 x^k{}", cannot("a sum"))),
            ("y = lim_(h->0) (x + h)", format!("y = lim_(h -> 0) (x + h){}", cannot("a limit"))),
            ("y = max(x, 1)", format!("y = max(x, 1){}", cannot("max"))),
            ("y = +-sqrt(x)", format!("y = +- sqrt(x){}", cannot("a plus or minus sign"))),
            ("y = 26^-", format!("y = 26^-{}", cannot("a lone minus sign"))),
            // in a row of a function in pieces, and on an interval
            ("f(x) = cases(x^2, x < 0; 2theta, x >= 0)", "2 theta has the letter theta in it. Put a number in its place to graph it.".into()),
            ("f(x) = cases(x^2, x < 0; a x, x >= 0)", "ax has the letter a in it. Put a number in its place to graph it.".into()),
            ("y = a x, x in [0, 2]", "ax has the letter a in it. Put a number in its place to graph it.".into()),
        ];
        let mut wrong = Vec::new();
        for (typed, right) in cases {
            let got = crate::equation::plain_to_latex(typed).map_err(|e| e.0).and_then(|l| make_graph(&[l], 0)).map(|g| g.summary);
            if got.as_ref().err() != Some(&right) {
                wrong.push(format!("{typed}\n   should be refused: {right}\n   but is {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
        // these really have no value anywhere, or have values: they are graphed as before
        for typed in [
            "y = ln(-5)", "y = sqrt(-1 - x^2)", "y = 1/0", "y = k", "A = 1200 - 4y^2", "y = x!", "y = pi x", "y = e^x", "y = log_2 x", "y = sin^2 x", "y = sin^(-1) x", "y = cbrt(x)", "y = root(4, x)",
            "y = |x|", "h(t) = ln(t + t^3)", "y = 3", "y = arcsec x", "y = acosh x", "y = atanh x", "y = sign(x)", "y = exp(x)", "y = inf", "y = 2 * x", "y = t(t + 1)", "y = x, x in [0, 2]", "f(x) = cases(x^2, x < 0; 3x, x >= 0)",
        ] {
            let latex = crate::equation::plain_to_latex(typed).unwrap();
            assert!(make_graph(&[latex], 0).is_ok(), "{typed} is not graphed: {:?}", Function::from_latex(&crate::equation::plain_to_latex(typed).unwrap()).err());
        }
    }

    /// A notebook made with 0.9.3 can hold such a graph. It opens as it did.
    #[test]
    fn a_graph_in_an_old_notebook_still_opens() {
        let mut rec = make_graph(&["y = x^{2}".into(), "y = 3x".into()], 0).unwrap();
        rec.functions[0].latex = "y = mx + b".into();
        let (functions, keys) = base_of(&rec);
        assert_eq!(keys, ["eq:0", "eq:1"]);
        assert_eq!(functions[0].label, "y = mx + b");
        assert!(functions[0].y(1.0).is_nan());
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn values_worked_by_hand() {
        assert!(close(f("y = x^{2} - 4").y(3.0), 5.0)); // 9 - 4
        assert!(close(f("f(x) = \\frac{1}{x}").y(4.0), 0.25));
        assert!(f("y = \\frac{1}{x}").y(0.0).is_nan());
        assert!(close(f("y = \\sqrt{x + 1}").y(3.0), 2.0));
        assert!(close(f("y = x\\ln(x^{2} + 1)").y(1.0), 2f64.ln())); // 1 * ln 2 = 0.693147
        assert!(close(f("y = \\sin(\\pi x)").y(0.5), 1.0));
        assert!(close(f("y = e^{x}").y(1.0), std::f64::consts::E));
        assert!(close(f("y = x^{\\frac{1}{3}}").y(-8.0), -2.0)); // odd root of a negative
        assert!(close(f("y = |x - 3|").y(1.0), 2.0));
        assert!(close(f("y = 2x^{3} - 3x").slope(1.0), 3.0)); // 6x^2 - 3 at 1
        assert!(close(f("y = x^{3}").derivative(2).y(2.0), 12.0)); // 6x at 2, to 1e-6? second differences
    }

    #[test]
    fn points_of_interest_worked_by_hand() {
        // x^2 - 4: zeros at -2 and 2, valley (0, -4), y-axis at -4
        let m = landmarks(&f("y = x^{2} - 4"), -5.0, 5.0);
        let z: Vec<f64> = m.iter().filter(|l| l.kind == Kind::Crosses).map(|l| l.x).collect();
        assert_eq!(z, vec![-2.0, 2.0]);
        assert!(m.iter().any(|l| l.kind == Kind::Valley && l.x == 0.0 && l.y == -4.0));
        // (x - 1)^2 touches at 1
        let m = landmarks(&f("y = (x - 1)^{2}"), -5.0, 5.0);
        assert!(m.iter().any(|l| l.kind == Kind::Touches && l.x == 1.0), "{m:?}");
        // x^3 - 3x: peak (-1, 2), valley (1, -2), inflection at 0
        let m = landmarks(&f("y = x^{3} - 3x"), -5.0, 5.0);
        assert!(m.iter().any(|l| l.kind == Kind::Peak && l.x == -1.0 && l.y == 2.0), "{m:?}");
        assert!(m.iter().any(|l| l.kind == Kind::Valley && l.x == 1.0 && l.y == -2.0));
        assert!(m.iter().any(|l| l.kind == Kind::Inflection && l.x == 0.0));
        // 1/(x - 1): vertical asymptote at 1, horizontal y = 0
        let g = f("y = \\frac{1}{x - 1}");
        assert!(landmarks(&g, -5.0, 5.0).iter().any(|l| l.kind == Kind::Asymptote && l.x == 1.0));
        assert_eq!(horizontal_asymptotes(&g, -5.0, 5.0), vec![(0, 0.0)]);
        // (x^2 - 4)/(x - 2): a hole at (2, 4)
        let m = landmarks(&f("y = \\frac{x^{2} - 4}{x - 2}"), -5.0, 5.0);
        assert!(m.iter().any(|l| l.kind == Kind::Hole && l.x == 2.0 && l.y == 4.0), "{m:?}");
        assert!(!m.iter().any(|l| l.kind == Kind::Asymptote));
    }

    #[test]
    fn a_graph_made_of_an_equation() {
        let g = make_graph(&["y = \\ln(x^{2} + 1)".into()], 0).unwrap();
        assert_eq!(g.span.y, [-0.35, 4.0]);
        assert_eq!(
            g.summary,
            "y = ln(x^2 + 1): starts at the left edge, goes down to a valley at 0, 0, the origin; goes up to the right edge. Shown for x from minus 5 to 5 and y from minus 0.35 to 4."
        );
        let p = make_graph(&["y = x^{2} - 4".into()], 0).unwrap();
        assert!(p.summary.starts_with("y = x^2 - 4: starts at the left edge, goes down across the x-axis at x = minus 2 to a valley at 0, minus 4, on the y-axis;"), "{}", p.summary);
    }

    #[test]
    fn numbers_said_as_before() {
        assert_eq!(say(-5.0), "minus 5");
        assert_eq!(say(0.333333), "0.33");
        assert_eq!(say(0.004), "0.004");
        assert_eq!(say_half(2.47), "2.5");
        assert_eq!(say_half(2.31), "2.3");
    }

    #[test]
    fn saved_graph_reads_back() {
        let j = r#"{"summary":"s","span":{"x":[-5,5],"y":[-0.35,4]},"functions":[{"latex":"y = \\ln(x^{2} + 1)"}],"points":[],"drawing":{"a":1}}"#;
        let g: GraphRecord = serde_json::from_str(j).unwrap();
        assert!(g.rest.contains_key("drawing"));
        assert_eq!(functions_of(&g).len(), 1);
    }

    #[test]
    fn a_function_on_its_interval() {
        // y = sin x on [0, 2pi): no points outside, its values inside
        let f = Function::from_latex("y = \\sin x, \\quad x \\in [0, 2\\pi)").unwrap();
        assert!(f.y(-0.1).is_nan() && f.y(7.0).is_nan());
        assert!(close(f.y(std::f64::consts::FRAC_PI_2), 1.0));
        assert!(f.y(0.0) == 0.0, "[ includes 0");
        assert!(f.y(2.0 * std::f64::consts::PI).is_nan(), ") leaves 2pi out");
    }
}

#[cfg(test)]
mod found_by_testers {
    use super::*;

    fn marks(latex: &str) -> Vec<(Kind, f64)> {
        let f = Function::from_latex(latex).unwrap();
        landmarks(&f, -5.0, 5.0).into_iter().filter(|l| l.kind != Kind::YAxis).map(|l| (l.kind, (l.x * 1e6).round() / 1e6)).collect()
    }

    /// 1/(x - a) had a "sharp corner" at a for most a with one decimal, when a sample fell on it.
    #[test]
    fn an_asymptote_on_a_sample_is_an_asymptote() {
        for tenths in 1..50 {
            for a in [tenths as f64 / 10.0, -tenths as f64 / 10.0] {
                let sign = if a < 0.0 { "+" } else { "-" };
                assert_eq!(marks(&format!("y = \\frac{{1}}{{x {sign} {}}}", a.abs())), [(Kind::Asymptote, a)], "1/(x - {a})");
                assert_eq!(marks(&format!("y = \\frac{{1}}{{(x {sign} {})^2}}", a.abs())), [(Kind::Asymptote, a)], "1/(x - {a})^2");
            }
        }
    }

    /// Both sides of 1/(3x - 1)^2 go up, and no sample is at 1/3: it was not seen at all.
    #[test]
    fn an_asymptote_between_samples_is_found() {
        assert_eq!(marks(r"y = \frac{1}{(3x-1)^2}"), [(Kind::Asymptote, 0.333333)]);
        assert_eq!(marks(r"y = \frac{1}{(7x-2)^2}"), [(Kind::Asymptote, 0.285714)]);
        // high and narrow, and still a peak: 1/(x^2 + 0.0001) is 10000 at 0
        assert!(marks(r"y = \frac{1}{x^2 + 0.0001}").contains(&(Kind::Peak, 0.0)));
    }

    #[test]
    fn holes_at_thirds_and_tenths() {
        assert!(marks(r"y = \frac{x(3x-1)}{3x-1}").contains(&(Kind::Hole, 0.333333)));
        assert!(marks(r"y = \frac{x^2-0.09}{x-0.3}").contains(&(Kind::Hole, 0.3)));
    }

    /// x + |x| is 0 for every x up to 0: no crossings there, one corner where it leaves the axis.
    #[test]
    fn a_stretch_on_the_axis_is_no_row_of_crossings() {
        assert_eq!(marks("y = x + |x|"), [(Kind::Corner, 0.0)]);
    }

    /// The half circle meets the axis at both ends; the right one was missing.
    #[test]
    fn a_curve_that_ends_on_the_axis_meets_it_there() {
        let on_axis = |latex: &str| marks(latex).into_iter().filter(|m| matches!(m.0, Kind::Crosses | Kind::Touches)).map(|m| m.1).collect::<Vec<_>>();
        assert_eq!(on_axis(r"y = \sqrt{4 - x^2}"), [-2.0, 2.0]);
        assert_eq!(on_axis(r"y = \sqrt{3 - x}"), [3.0]);
        assert_eq!(on_axis(r"y = \sqrt{x - 1}"), [1.0]);
        assert_eq!(on_axis(r"y = x\ln(x)"), [1.0], "0 is not on the curve");
    }

    #[test]
    fn beside_a_corner_there_is_no_inflection() {
        assert!(!marks("y = |x^2 - 4|").iter().any(|m| m.0 == Kind::Inflection), "{:?}", marks("y = |x^2 - 4|"));
        assert!(marks("y = x^3").contains(&(Kind::Inflection, 0.0)));
    }
}
