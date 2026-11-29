//! Plain-text maths (what you type: x^2, sqrt(x+1), (a+b)/(c-d)) <-> LaTeX.
//! A port of 0.8.2.2's web/equation.js. Both directions are rules, so a conversion never
//! changes the mathematics.

use std::fmt;

pub const FUNCTIONS: &[&str] = &[
    "arcsin", "arccos", "arctan", "arcsec", "arccsc", "arccot", "asinh", "acosh", "atanh", "sign", "sinh",
    "cosh", "tanh", "sech", "csch", "coth", "sin", "cos", "tan", "sec", "csc", "cot", "ln", "log", "exp",
    "lim", "max", "min", "asin", "acos", "atan",
];
const DIFFERENTIALS: &[&str] = &["dx", "dy", "dz", "dt", "du", "dr", "ds", "dA", "dV"];
pub const GREEK: &[&str] = &[
    "alpha", "beta", "gamma", "delta", "Delta", "epsilon", "theta", "Theta", "lambda", "mu", "pi", "Pi",
    "rho", "sigma", "Sigma", "tau", "phi", "omega", "Omega",
];

fn alias(name: &str) -> &str {
    match name {
        "asin" => "arcsin",
        "acos" => "arccos",
        "atan" => "arctan",
        other => other,
    }
}
fn relation_latex(op: &str) -> Option<&'static str> {
    Some(match op {
        "<=" => "\\le",
        ">=" => "\\ge",
        "!=" => "\\ne",
        "=" => "=",
        "<" => "<",
        ">" => ">",
        "->" => "\\to",
        "~=" => "\\approx",
        _ => return None,
    })
}
fn symbol_latex(word: &str) -> Option<&'static str> {
    Some(match word {
        "inf" | "infinity" => "\\infty",
        "pm" | "+-" => "\\pm",
        "dx" => "dx",
        "dy" => "dy",
        "dz" => "dz",
        "dt" => "dt",
        "du" => "du",
        "dr" => "dr",
        "ds" => "ds",
        "dA" => "dA",
        "dV" => "dV",
        _ => return None,
    })
}
const SYMBOL_WORDS: &[&str] = &["inf", "infinity", "pm", "+-", "dx", "dy", "dz", "dt", "du", "dr", "ds", "dA", "dV"];
fn large_latex(word: &str) -> Option<&'static str> {
    Some(match word {
        "int" | "integral" => "\\int",
        "iint" => "\\iint",
        "iiint" => "\\iiint",
        "oint" => "\\oint",
        "sum" => "\\sum",
        "prod" => "\\prod",
        _ => return None,
    })
}
const LARGE_WORDS: &[&str] = &["int", "integral", "iint", "iiint", "oint", "sum", "prod"];

fn pasted(ch: char) -> Option<&'static str> {
    Some(match ch {
        '∫' => "int", '∬' => "iint", '∭' => "iiint", '∮' => "oint", '∑' => "sum", '∏' => "prod", 'π' => "pi",
        '∞' => "inf", '√' => "sqrt", '∛' => "cbrt", '≤' => "<=", '≥' => ">=", '→' => "->", '≠' => "!=",
        '·' => "*", '×' => "*", '−' => "-", '÷' => "/", '²' => "^2", '³' => "^3", 'α' => "alpha", 'β' => "beta",
        'γ' => "gamma", 'δ' => "delta", 'Δ' => "Delta", 'ε' => "epsilon", 'θ' => "theta", 'Θ' => "Theta",
        'λ' => "lambda", 'μ' => "mu", 'Π' => "Pi", 'ρ' => "rho", 'σ' => "sigma", 'Σ' => "Sigma", 'τ' => "tau",
        'φ' => "phi", 'ω' => "omega", 'Ω' => "Omega",
        _ => return None,
    })
}

/// One piece of parsed maths.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Num(String),
    Var(String),
    Sym(String),
    List(Vec<Node>),
    Rel { op: String, left: Box<Node>, right: Box<Node> },
    Bin { op: String, left: Box<Node>, right: Box<Node> },
    Neg(Box<Node>),
    Mul { explicit: bool, left: Box<Node>, right: Box<Node> },
    Frac { num: Box<Node>, den: Box<Node> },
    Pow { base: Box<Node>, exp: Box<Node> },
    Sub { base: Box<Node>, sub: Box<Node> },
    Prime(Box<Node>),
    Fact(Box<Node>),
    Paren { open: char, close: char, inner: Box<Node> },
    Abs(Box<Node>),
    Sqrt { arg: Box<Node>, index: Option<Box<Node>> },
    Lim { under: Option<Box<Node>>, arg: Box<Node> },
    Large { latex: String, sub: Option<Box<Node>>, sup: Option<Box<Node>>, body: Option<Box<Node>> },
    Fn { name: String, power: Option<Box<Node>>, arg: Box<Node>, base: Option<Box<Node>> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct MathError(pub String);
impl fmt::Display for MathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for MathError {}
type R<T> = Result<T, MathError>;
fn err<T>(m: impl Into<String>) -> R<T> {
    Err(MathError(m.into()))
}
fn b(n: Node) -> Box<Node> {
    Box::new(n)
}

fn is_relation(t: Option<&str>) -> bool {
    t.and_then(relation_latex).is_some()
}

fn tokenize(text: &str) -> R<Vec<String>> {
    let mut source = String::new();
    for ch in text.chars() {
        match pasted(ch) {
            Some(w) if w.starts_with('^') => source.push_str(w),
            Some(w) => {
                source.push(' ');
                source.push_str(w);
                source.push(' ');
            }
            None => source.push(ch),
        }
    }
    let twice = crate::re(r"\d*\.\d+\.\d+");
    if let Some(m) = twice.find(&source) {
        return err(format!("{} has two decimal points.", m.as_str()));
    }
    let re = crate::re(r#"^\s*(_{3,}|\.{3}|\d+(?:\.\d+)?|\.\d+|<=|>=|!=|->|~=|\+-|[A-Za-z]+|[-+*/^_=<>(),\[\]{}|'!:;]|\S)"#,);
    let mut out = Vec::new();
    let mut rest = source.as_str();
    while let Some(c) = re.captures(rest) {
        out.push(c[1].to_string());
        rest = &rest[c.get(0).unwrap().end()..];
    }
    Ok(out)
}

fn split_word(word: &str) -> Vec<String> {
    let mut known: Vec<&str> = FUNCTIONS
        .iter()
        .chain(GREEK)
        .chain(SYMBOL_WORDS)
        .chain(LARGE_WORDS)
        .copied()
        .chain(["sqrt", "abs", "cbrt", "root", "text", "floor", "ceil", "cases"])
        .collect();
    known.sort_by_key(|k| std::cmp::Reverse(k.len()));
    let mut out = Vec::new();
    let mut rest = word;
    while !rest.is_empty() {
        if let Some(hit) = known.iter().find(|k| rest.starts_with(**k)) {
            out.push(hit.to_string());
            rest = &rest[hit.len()..];
        } else {
            let c = rest.chars().next().unwrap();
            out.push(c.to_string());
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

fn ends_with_differential(n: &Node) -> bool {
    matches!(n, Node::Mul { right, .. } if matches!(&**right, Node::Sym(l) if DIFFERENTIALS.contains(&l.as_str())))
}

struct Parser {
    tokens: Vec<String>,
    i: usize,
    abs_open: i32,
}

impl Parser {
    fn new(text: &str) -> R<Self> {
        let mut tokens = Vec::new();
        for t in tokenize(text)? {
            if t.len() >= 2 && t.chars().all(|c| c.is_ascii_alphabetic()) {
                tokens.extend(split_word(&t));
            } else {
                tokens.push(t);
            }
        }
        Ok(Parser { tokens, i: 0, abs_open: 0 })
    }
    fn peek_at(&self, k: usize) -> Option<&str> {
        self.tokens.get(self.i + k).map(|s| s.as_str())
    }
    fn peek(&self) -> Option<&str> {
        self.peek_at(0)
    }
    fn next(&mut self) -> Option<String> {
        let t = self.tokens.get(self.i).cloned();
        self.i += 1;
        t
    }
    fn eat(&mut self, t: &str) -> bool {
        if self.peek() == Some(t) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, t: &str) -> R<()> {
        if self.eat(t) {
            return Ok(());
        }
        match self.peek() {
            Some(p) => err(format!("Expected \"{t}\" before \"{p}\".")),
            None => err(format!("Expected \"{t}\" at the end.")),
        }
    }
    fn parse(&mut self) -> R<Node> {
        let mut parts = vec![self.relation()?];
        while self.eat(",") {
            parts.push(self.relation()?);
        }
        if self.i < self.tokens.len() {
            return err(format!("Unexpected \"{}\".", self.peek().unwrap()));
        }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Node::List(parts) })
    }
    fn relation(&mut self) -> R<Node> {
        let mut left = self.sum(false)?;
        while is_relation(self.peek()) {
            let op = self.next().unwrap();
            let right = self.sum(false)?;
            left = Node::Rel { op, left: b(left), right: b(right) };
        }
        Ok(left)
    }
    fn sum(&mut self, integral: bool) -> R<Node> {
        let mut term = self.term(integral)?;
        let mut left = term.clone();
        while matches!(self.peek(), Some("+") | Some("-") | Some("+-")) && !(integral && ends_with_differential(&term)) {
            let op = self.next().unwrap();
            term = self.term(integral)?;
            left = Node::Bin { op, left: b(left), right: b(term.clone()) };
        }
        Ok(left)
    }
    fn starts_factor(&self, t: Option<&str>) -> bool {
        match t {
            None => false,
            Some(t) => {
                let c = t.chars().next().unwrap_or(' ');
                c.is_ascii_alphanumeric() || c == '.' || t == "(" || t == "[" || (t == "|" && self.abs_open == 0)
            }
        }
    }
    fn term(&mut self, integral: bool) -> R<Node> {
        let mut left = self.unary()?;
        loop {
            if integral && ends_with_differential(&left) {
                return Ok(left);
            }
            if self.eat("*") {
                let r = self.unary()?;
                left = Node::Mul { explicit: true, left: b(left), right: b(r) };
            } else if self.eat("/") {
                let r = self.unary()?;
                left = Node::Frac { num: b(left), den: b(r) };
            } else if self.starts_factor(self.peek()) && !is_relation(self.peek()) {
                let r = self.unary()?;
                left = Node::Mul { explicit: false, left: b(left), right: b(r) };
            } else {
                return Ok(left);
            }
        }
    }
    fn unary(&mut self) -> R<Node> {
        if self.eat("-") {
            return Ok(Node::Neg(b(self.unary()?)));
        }
        if self.eat("+") {
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> R<Node> {
        let base = self.postfix()?;
        if self.eat("^") {
            let sign = self.peek().map(|s| s.to_string());
            if matches!(sign.as_deref(), Some("-") | Some("+")) && !self.starts_factor(self.peek_at(1)) {
                self.next();
                return Ok(Node::Pow { base: b(base), exp: b(Node::Sym(sign.unwrap())) });
            }
            let exp = self.unary()?;
            return Ok(Node::Pow { base: b(base), exp: b(exp) });
        }
        Ok(base)
    }
    fn postfix(&mut self) -> R<Node> {
        let mut node = self.primary()?;
        loop {
            if self.eat("'") {
                node = Node::Prime(b(node));
            } else if self.eat("!") {
                node = Node::Fact(b(node));
            } else if self.eat("_") {
                let s = self.primary()?;
                node = Node::Sub { base: b(node), sub: b(s) };
            } else {
                return Ok(node);
            }
        }
    }
    fn group(&mut self, open: char, close: char) -> R<Node> {
        let inner = self.relation_list()?;
        let other = match close {
            ')' => Some(']'),
            ']' => Some(')'),
            _ => None,
        };
        if let Some(o) = other
            && matches!(&inner, Node::List(items) if items.len() == 2)
            && self.eat(&o.to_string())
        {
            return Ok(Node::Paren { open, close: o, inner: b(inner) });
        }
        if let Some(p) = self.peek()
            && p != close.to_string()
            && [")", "]", "}"].contains(&p)
        {
            return err(format!(
                "The {open} is closed with {p}. Close it with {close}; an interval is written (a, b), [a, b], [a, b) or (a, b]."
            ));
        }
        self.expect(&close.to_string())?;
        Ok(Node::Paren { open, close, inner: b(inner) })
    }
    fn relation_list(&mut self) -> R<Node> {
        let mut parts = vec![self.relation()?];
        while self.eat(",") {
            parts.push(self.relation()?);
        }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Node::List(parts) })
    }
    fn group_inner(&mut self, close: &str) -> R<Node> {
        let inner = self.relation_list()?;
        self.expect(close)?;
        Ok(inner)
    }
    fn primary(&mut self) -> R<Node> {
        let Some(t) = self.next() else { return err("The equation ends too early.") };
        let first = t.chars().next().unwrap();
        if t == "..." {
            return Ok(Node::Sym("\\ldots".into()));
        }
        if t == "." {
            return err("A full stop is not part of a number here. Write 2.5 or 0.5, with digits after the point.");
        }
        if first.is_ascii_digit() || first == '.' {
            return Ok(Node::Num(t));
        }
        if t.len() >= 3 && t.chars().all(|c| c == '_') {
            return Ok(Node::Sym("\\underline{\\qquad}".into()));
        }
        match t.as_str() {
            "(" => return self.group('(', ')'),
            "[" => return self.group('[', ']'),
            "{" => return self.group('{', '}'),
            "|" => {
                self.abs_open += 1;
                let inner = self.sum(false)?;
                self.expect("|")?;
                self.abs_open -= 1;
                return Ok(Node::Abs(b(inner)));
            }
            "sqrt" | "abs" | "cbrt" => {
                let arg = if self.peek() == Some("(") {
                    self.next();
                    self.group_inner(")")?
                } else {
                    self.unary()?
                };
                return Ok(if t == "abs" {
                    Node::Abs(b(arg))
                } else {
                    Node::Sqrt { arg: b(arg), index: (t == "cbrt").then(|| b(Node::Num("3".into()))) }
                });
            }
            "root" => {
                self.expect("(")?;
                let index = self.relation()?;
                self.expect(",")?;
                let arg = self.relation()?;
                self.expect(")")?;
                return Ok(Node::Sqrt { arg: b(arg), index: Some(b(index)) });
            }
            // floor(x) and ceil(x): kept as their LaTeX, so nothing works them out as plain
            // brackets (a graph or a line check says it has no value instead of a wrong one)
            "floor" | "ceil" if self.peek() == Some("(") => {
                self.next();
                let inner = self.group_inner(")")?;
                return Ok(Node::Sym(format!("\\l{t} {} \\r{t}", to_latex(strip(&inner)))));
            }
            // cases(x^2, x < 0; sqrt(x), x >= 0): a value and its condition on each row
            "cases" if self.peek() == Some("(") => {
                self.next();
                let mut rows = Vec::new();
                loop {
                    let value = self.relation()?;
                    self.expect(",")?;
                    rows.push(format!("{} & {}", to_latex(&value), self.case_condition()?));
                    if !self.eat(";") {
                        break;
                    }
                }
                self.expect(")")?;
                return Ok(Node::Sym(format!("\\begin{{cases}} {} \\end{{cases}}", rows.join(" \\\\ "))));
            }
            "lim" => {
                let mut under = None;
                if self.eat("_") {
                    under = Some(self.primary()?);
                }
                let one_letter = |s: Option<&str>| s.is_some_and(|s| s.len() == 1 && s.chars().all(|c| c.is_ascii_alphabetic()));
                let bare = under.is_none() && one_letter(self.peek()) && self.peek_at(1) == Some("->");
                if bare || (matches!(under, Some(Node::Var(_))) && self.peek() == Some("->")) {
                    let letter = if bare { self.primary()? } else { under.take().unwrap() };
                    self.next();
                    let target = self.limit_target()?;
                    under = Some(Node::Rel { op: "->".into(), left: b(letter), right: b(target) });
                }
                let arg = self.term(false)?;
                return Ok(Node::Lim { under: under.map(b), arg: b(arg) });
            }
            _ => {}
        }
        if let Some(latex) = large_latex(&t) {
            let (mut sub, mut sup) = (None, None);
            for _ in 0..2 {
                if sub.is_none() && self.eat("_") {
                    sub = Some(self.signed()?);
                } else if sup.is_none() && self.eat("^") {
                    sup = Some(self.signed()?);
                }
            }
            let integral = latex != "\\sum" && latex != "\\prod";
            let starts = self.starts_factor(self.peek()) || self.peek() == Some("-") || self.peek().and_then(large_latex).is_some();
            let body = if !starts {
                None
            } else if integral {
                Some(self.sum(true)?)
            } else {
                Some(self.term(false)?)
            };
            return Ok(Node::Large { latex: latex.into(), sub: sub.map(b), sup: sup.map(b), body: body.map(b) });
        }
        if FUNCTIONS.contains(&t.as_str()) {
            let base = if t == "log" && self.eat("_") { Some(self.primary()?) } else { None };
            let mut power = None;
            if self.eat("^") {
                let negative = self.eat("-");
                if !negative {
                    self.eat("+");
                }
                let p = self.primary()?;
                power = Some(if negative { Node::Neg(b(p)) } else { p });
            }
            let fenced = self.peek() == Some("(");
            let mut arg = if fenced { self.primary()? } else { self.unary()? };
            while !fenced
                && self.starts_factor(self.peek())
                && !FUNCTIONS.contains(&self.peek().unwrap())
                && large_latex(self.peek().unwrap()).is_none()
                && !DIFFERENTIALS.contains(&self.peek().unwrap())
            {
                let r = self.unary()?;
                arg = Node::Mul { explicit: false, left: b(arg), right: b(r) };
            }
            return Ok(Node::Fn { name: alias(&t).into(), power: power.map(b), arg: b(arg), base: base.map(b) });
        }
        if GREEK.contains(&t.as_str()) {
            return Ok(Node::Sym(format!("\\{t}")));
        }
        if let Some(s) = symbol_latex(&t) {
            return Ok(Node::Sym(s.into()));
        }
        if t.len() == 1 && first.is_ascii_alphabetic() {
            return Ok(Node::Var(t));
        }
        err(format!("Unexpected \"{t}\"."))
    }
    fn limit_target(&mut self) -> R<Node> {
        let negative = self.eat("-");
        if !negative {
            self.eat("+");
        }
        let mut target = self.primary()?;
        if matches!(target, Node::Num(_)) && matches!(self.peek(), Some("pi") | Some("e")) && self.peek_at(1) != Some("^") {
            let r = self.primary()?;
            target = Node::Mul { explicit: false, left: b(target), right: b(r) };
        }
        if self.peek() == Some("^") && matches!(self.peek_at(1), Some("+") | Some("-")) {
            self.next();
            let s = self.next().unwrap();
            target = Node::Pow { base: b(target), exp: b(Node::Sym(s)) };
        }
        while matches!(self.peek(), Some("/") | Some("*")) {
            let op = self.next().unwrap();
            let right = self.primary()?;
            target = if op == "/" {
                Node::Frac { num: b(target), den: b(right) }
            } else {
                Node::Mul { explicit: true, left: b(target), right: b(right) }
            };
        }
        Ok(if negative { Node::Neg(b(target)) } else { target })
    }
    fn signed(&mut self) -> R<Node> {
        if self.eat("-") {
            return Ok(Node::Neg(b(self.primary()?)));
        }
        self.eat("+");
        self.primary()
    }
    /// The condition of a row of cases, as LaTeX: x < 0, "if x < 0" or the word "otherwise".
    /// (A word comes here as its letters: the words are split before parsing.)
    fn case_condition(&mut self) -> R<String> {
        let letter = |t: Option<&str>| t.is_some_and(|t| t.len() == 1 && t.chars().all(|c| c.is_ascii_alphabetic()));
        let mut k = 0;
        while letter(self.peek_at(k)) {
            k += 1;
        }
        if k >= 2 && matches!(self.peek_at(k), Some(";") | Some(")")) {
            let word: String = (0..k).filter_map(|_| self.next()).collect();
            return Ok(format!("\\text{{{word}}}"));
        }
        let lead = if self.peek() == Some("i") && self.peek_at(1) == Some("f") && !matches!(self.peek_at(2), None | Some(";") | Some(")") | Some(",")) {
            self.i += 2;
            "\\text{if } "
        } else {
            ""
        };
        Ok(format!("{lead}{}", to_latex(&self.relation()?)))
    }
}

fn strip(n: &Node) -> &Node {
    match n {
        Node::Paren { open: '(', close: ')', inner } | Node::Paren { open: '{', inner, .. } => inner,
        _ => n,
    }
}
fn ends_open(n: &Node) -> bool {
    match n {
        Node::Fn { arg, .. } => !matches!(&**arg, Node::Paren { .. }),
        Node::Mul { right, .. } => ends_open(right),
        Node::Neg(a) => ends_open(a),
        _ => false,
    }
}
fn starts_named(mut n: &Node) -> bool {
    loop {
        match n {
            Node::Mul { left, .. } => n = left,
            Node::Pow { base, .. } => n = base,
            _ => return matches!(n, Node::Fn { .. } | Node::Large { .. } | Node::Lim { .. }),
        }
    }
}

pub fn to_latex(n: &Node) -> String {
    match n {
        Node::Num(v) | Node::Var(v) | Node::Sym(v) => v.clone(),
        Node::List(items) => items.iter().map(to_latex).collect::<Vec<_>>().join(", "),
        Node::Rel { op, left, right } => format!("{} {} {}", to_latex(left), relation_latex(op).unwrap_or(op), to_latex(right)),
        Node::Bin { op, left, right } => {
            format!("{} {} {}", to_latex(left), if op == "+-" { "\\pm" } else { op }, to_latex(right))
        }
        Node::Neg(a) => format!("-{}", to_latex(a)),
        Node::Mul { explicit, left: l, right: r } => {
            let left = to_latex(l);
            let right = to_latex(r);
            if matches!(&**l, Node::Sym(s) if s == "\\pm") {
                return format!("\\pm {right}");
            }
            let ld = left.ends_with(|c: char| c.is_ascii_digit());
            let rd = right.starts_with(|c: char| c.is_ascii_digit());
            if matches!(&**r, Node::Num(_)) || (ld && rd) {
                return format!("{left} \\cdot {right}");
            }
            if right.starts_with(['-', '+']) {
                return format!("{left} \\cdot {right}");
            }
            if *explicit && ends_open(l) && !starts_named(r) {
                return format!("{left} \\cdot {right}");
            }
            if let Node::Sym(s) = &**r
                && symbol_latex(s) == Some(s.as_str())
                && right.starts_with('d')
            {
                return format!("{left}\\,{right}");
            }
            let left_command = crate::re(r"\\[A-Za-z]+$").is_match(&left);
            if left_command && right.starts_with(|c: char| c.is_ascii_alphabetic()) {
                format!("{left} {right}")
            } else {
                format!("{left}{right}")
            }
        }
        Node::Frac { num, den } => format!("\\frac{{{}}}{{{}}}", to_latex(strip(num)), to_latex(strip(den))),
        Node::Pow { base, exp } => {
            let base_s = if matches!(&**base, Node::Neg(_) | Node::Frac { .. }) {
                to_latex(&Node::Paren { open: '(', close: ')', inner: base.clone() })
            } else {
                to_latex(base)
            };
            format!("{base_s}^{{{}}}", to_latex(strip(exp)))
        }
        Node::Sub { base, sub } => format!("{}_{{{}}}", to_latex(base), to_latex(strip(sub))),
        Node::Prime(a) => format!("{}'", to_latex(a)),
        Node::Fact(a) => format!("{}!", to_latex(a)),
        Node::Paren { open, close, inner } => {
            let (o, c) = if *open == '{' { ("\\{".to_string(), "\\}".to_string()) } else { (open.to_string(), close.to_string()) };
            let inner = to_latex(inner);
            if inner.contains("\\frac") || inner.contains("\\sqrt") || inner.contains("\\lim") {
                format!("\\left{o} {inner} \\right{c}")
            } else {
                format!("{o}{inner}{c}")
            }
        }
        Node::Abs(a) => {
            let inner = to_latex(a);
            if inner.contains("\\frac") || inner.contains("\\sqrt") {
                format!("\\left| {inner} \\right|")
            } else {
                format!("|{inner}|")
            }
        }
        Node::Sqrt { arg, index } => match index {
            Some(i) => format!("\\sqrt[{}]{{{}}}", to_latex(i), to_latex(strip(arg))),
            None => format!("\\sqrt{{{}}}", to_latex(strip(arg))),
        },
        Node::Lim { under, arg } => {
            let u = under.as_ref().map(|u| format!("_{{{}}}", to_latex(strip(u)))).unwrap_or_default();
            format!("\\lim{u} {}", to_latex(arg))
        }
        Node::Large { latex, sub, sup, body } => {
            let mut s = latex.clone();
            if let Some(x) = sub {
                s += &format!("_{{{}}}", to_latex(strip(x)));
            }
            if let Some(x) = sup {
                s += &format!("^{{{}}}", to_latex(strip(x)));
            }
            if let Some(x) = body {
                s += " ";
                s += &to_latex(x);
            }
            s
        }
        Node::Fn { name, power, arg, base } => {
            const PLAIN: &[&str] = &[
                "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "sin", "cos", "tan", "sec", "csc", "cot", "ln",
                "log", "exp", "max", "min",
            ];
            let mut s = if PLAIN.contains(&name.as_str()) { format!("\\{name}") } else { format!("\\operatorname{{{name}}}") };
            if let Some(x) = base {
                s += &format!("_{{{}}}", to_latex(strip(x)));
            }
            if let Some(x) = power {
                s += &format!("^{{{}}}", to_latex(strip(x)));
            }
            if matches!(&**arg, Node::Paren { .. }) {
                s += &to_latex(arg);
            } else {
                s += " ";
                s += &to_latex(arg);
            }
            s
        }
    }
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The full stop that ends a sentence (x = 2.) is not maths; the three dots (1, 2, ...) are.
fn without_full_stop(text: &str) -> &str {
    if text.ends_with('.') && !text.ends_with("...") {
        let t = &text[..text.len() - 1];
        // 2. with no digits after it: a sentence's end.
        return t.trim_end();
    }
    text
}

/// Parsed form of plain-text maths (used by the graphs, which evaluate it).
pub fn parse_plain(text: &str) -> Result<Node, MathError> {
    Parser::new(without_full_stop(text.trim()))?.parse()
}

/// What you type -> LaTeX. `x^2 + 1` -> `x^{2} + 1`.
pub fn plain_to_latex(text: &str) -> Result<String, MathError> {
    let source = without_full_stop(text.trim());
    if source.is_empty() {
        return Ok(String::new());
    }
    // A line that starts with = carries on from the line above: = (x - 2)(x + 2).
    if let Some(rest) = source.strip_prefix('=')
        && !rest.starts_with('=')
    {
        let rest = plain_to_latex(rest)?;
        return Ok(if rest.is_empty() { "=".into() } else { format!("= {rest}") });
    }
    if let Some(l) = plain_with_domain(source)? {
        return Ok(l);
    }
    let tree = Parser::new(source)?.parse()?;
    Ok(collapse_spaces(&to_latex(&tree)))
}

// ---------- LaTeX -> plain text ----------

fn latex_word(name: &str) -> Option<&'static str> {
    Some(match name {
        "cdot" | "times" | "ast" => "*",
        "div" => "/",
        "pm" => "+-",
        "mp" => "-+",
        "le" | "leq" => "<=",
        "ge" | "geq" => ">=",
        "ne" | "neq" => "!=",
        "to" | "rightarrow" | "longrightarrow" => "->",
        "infty" => "inf",
        "approx" => "~=",
        "circ" => "o",
        "ldots" | "cdots" | "dots" => "...",
        "quad" | "qquad" | "," | ";" | ":" | " " => " ",
        "lt" => "<",
        "gt" => ">",
        "prime" => "'",
        "lbrace" | "{" => "{",
        "rbrace" | "}" => "}",
        "lbrack" => "[",
        "rbrack" => "]",
        "mid" | "|" | "lvert" | "rvert" | "vert" => "|",
        "!" => "",
        "%" => "%",
        _ => return None,
    })
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}
fn slice(v: &[char], a: usize, b: usize) -> String {
    v[a.min(v.len())..b.min(v.len())].iter().collect()
}

/// src[i] is '{'; returns the content and the index after the closing brace.
fn read_group(src: &[char], i: usize) -> R<(String, usize)> {
    let mut depth = 0;
    let mut j = i;
    while j < src.len() {
        match src[j] {
            '\\' => j += 1,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok((slice(src, i + 1, j), j + 1));
                }
            }
            _ => {}
        }
        j += 1;
    }
    err("A { has no matching }.")
}

fn read_arg(src: &[char], mut i: usize) -> R<(String, usize)> {
    while src.get(i) == Some(&' ') {
        i += 1;
    }
    match src.get(i) {
        Some('{') => read_group(src, i),
        Some('\\') => {
            let mut j = i + 1;
            if src.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                while src.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                    j += 1;
                }
            } else {
                j += 1;
            }
            Ok((slice(src, i, j), j))
        }
        Some(c) => Ok((c.to_string(), i + 1)),
        None => Ok((String::new(), i + 1)),
    }
}

fn closing(text: &[char], start: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, &c) in text.iter().enumerate().skip(start) {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn is_named(s: &str) -> bool {
    GREEK.contains(&s) || SYMBOL_WORDS.contains(&s) || s == "infinity"
}

fn is_number(s: &str) -> bool {
    crate::re(r"^\d+(\.\d+)?$").is_match(s)
}

/// One piece that a fraction bar or a power cannot split when read back.
fn is_atom(s: &str) -> bool {
    let c = chars(s);
    if c.is_empty() {
        return false;
    }
    if is_number(s) || (c.len() == 1 && c[0].is_ascii_alphabetic()) || is_named(s) {
        return true;
    }
    if c[0] == '(' {
        return closing(&c, 0) == Some(c.len() - 1);
    }
    let name_len = c.iter().take_while(|c| c.is_ascii_alphabetic()).count();
    if name_len > 0 && c.get(name_len) == Some(&'(') {
        let name = slice(&c, 0, name_len);
        if ["sqrt", "cbrt", "abs", "root"].contains(&name.as_str()) || FUNCTIONS.contains(&name.as_str()) {
            return closing(&c, name_len) == Some(c.len() - 1);
        }
    }
    for i in 1..c.len() {
        if (c[i] == '^' || c[i] == '_') && is_atom(&slice(&c, 0, i)) {
            let rest = slice(&c, i + 1, c.len());
            if rest == "+" || rest == "-" || is_atom(&rest) {
                return true;
            }
        }
    }
    false
}

fn wrap(text: &str) -> String {
    let s = text.trim();
    if s == "+" || s == "-" || is_atom(s) {
        s.to_string()
    } else {
        format!("({s})")
    }
}

fn after_function(out: &str) -> bool {
    let names: Vec<&str> = FUNCTIONS.iter().copied().filter(|f| !["lim", "max", "min"].contains(f)).collect();
    let re = crate::re(&format!(r"(?:^|[^A-Za-z])(?:{})(?:[\^_](?:\([^()]*\)|[^\s(]+))*\s*$", names.join("|")));
    re.is_match(out)
}
fn after_slope_sign(out: &str) -> bool {
    crate::re(r"(?:^|[^A-Za-z])d/d[A-Za-z]\s*$").is_match(out)
}
fn has_division(text: &str) -> bool {
    let re = crate::re(r"\([^()]*\)|\[[^\[\]]*\]|\|[^|]*\|");
    let mut s = text.trim().to_string();
    loop {
        let n = re.replace_all(&s, "u").to_string();
        if n == s {
            break;
        }
        s = n;
    }
    s.contains('/')
}

fn ends_alnum(s: &str) -> bool {
    s.ends_with(|c: char| c.is_ascii_alphanumeric())
}

/// LaTeX -> what you would type. `\frac{1}{x^{2}}` -> `1/x^2`.
pub fn latex_to_plain(latex: &str) -> String {
    // Remembered: the window asks for it for every equation at every frame, and each call
    // builds a dozen patterns, which made key presses slow in a PDF with many equations.
    use std::collections::HashMap;
    use std::sync::Mutex;
    static MADE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    if let Some(hit) = MADE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(latex)) {
        return hit.clone();
    }
    let plain = latex_to_plain_checked(latex).unwrap_or_else(|_| latex.to_string());
    let mut m = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.get_or_insert_with(HashMap::new);
    if m.len() > 5000 {
        m.clear();
    }
    m.insert(latex.to_string(), plain.clone());
    plain
}

pub fn latex_to_plain_checked(latex: &str) -> R<String> {
    // Sizes and styles change nothing in the maths.
    let mut src = crate::re(r"\\(?:left|right)\s*\.").replace_all(latex, |c: &regex::Captures| {
        c[0].to_string() + "\u{1}"
    }).to_string();
    // undo the marker where a digit followed (\right.5 is not a size)
    src = crate::re(r"\\(?:left|right)\s*\.\u{1}(\d)").replace_all(&src, "${0}").to_string();
    src = crate::re(r"\\(?:left|right)\s*\.\u{1}").replace_all(&src, "").to_string();
    src = src.replace('\u{1}', "");
    src = crate::re(r"\\(?:left|right|[bB]igg?[lrm]?|displaystyle|textstyle|scriptstyle|scriptscriptstyle|(?:no)?limits)([^A-Za-z]|$)")
        .replace_all(&src, "$1")
        .to_string();
    src = crate::re(r"\^\s*\{\s*((?:\\prime\s*)+)\}")
        .replace_all(&src, |c: &regex::Captures| "'".repeat(c[1].matches("\\prime").count()))
        .to_string();
    src = crate::re(r"\^\s*\\prime([^A-Za-z]|$)").replace_all(&src, "'$1").to_string();
    src = crate::re(r"(\d)\\,(\d{3})(\D|$)").replace_all(&src, "$1$2$3").to_string();
    // ~ is a space (but not \~)
    let mut tmp = String::new();
    let mut prev = ' ';
    for c in src.chars() {
        tmp.push(if c == '~' && prev != '\\' { ' ' } else { c });
        prev = c;
    }
    let src = chars(&tmp);
    let mut out = String::new();
    let mut i = 0usize;
    let mut in_cases = 0;
    let apart = |out: &mut String, i: usize| {
        if out.ends_with(|c: char| c.is_ascii_digit()) {
            let rest = slice(&src, i, src.len());
            let r = rest.trim_start();
            let r = r.strip_prefix('{').map(|x| x.trim_start()).unwrap_or(r);
            if r.starts_with(|c: char| c.is_ascii_digit()) {
                out.push(' ');
            }
        }
    };
    while i < src.len() {
        let ch = src[i];
        if ch == '\\' {
            let mut j = i + 1;
            if src.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                while src.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
                    j += 1;
                }
            } else {
                j += 1;
            }
            let name = slice(&src, i + 1, j);
            i = j;
            let n = name.as_str();
            if ["frac", "dfrac", "tfrac", "cfrac", "nicefrac"].contains(&n) {
                let (num, a) = read_arg(&src, i)?;
                let (den, bb) = read_arg(&src, a)?;
                let top = latex_to_plain_checked(&num)?;
                let bottom = latex_to_plain_checked(&den)?;
                let fraction = format!("{}/{}", wrap(&top), wrap(&bottom));
                let whole = if is_digits(&top) && is_digits(&bottom) {
                    crate::re(r"(?:^|[^\d.A-Za-z)^_])(\d+)$").captures(&out).map(|c| c[1].to_string())
                } else {
                    None
                };
                let rest = slice(&src, bb, src.len());
                let beside = out.trim_end().ends_with('/')
                    || crate::re(r"^\s*(?:/|\^|!|'|\\div([^A-Za-z]|$))").is_match(&rest)
                    || after_function(&out)
                    || after_slope_sign(&out);
                if let Some(w) = whole {
                    out.truncate(out.len() - w.len());
                    out += &format!("({w} + {fraction})");
                } else {
                    if out.ends_with(|c: char| c.is_ascii_digit()) && fraction.starts_with(|c: char| c.is_ascii_digit()) {
                        out.push(' ');
                    }
                    if beside {
                        out += &format!("({fraction})");
                    } else {
                        out += &fraction;
                    }
                    if top == "d" && bottom.len() == 2 && bottom.starts_with('d') && bottom.chars().nth(1).unwrap().is_ascii_alphabetic() {
                        out.push(' ');
                    }
                }
                i = bb;
                apart(&mut out, i);
            } else if n == "binom" {
                let (top, a) = read_arg(&src, i)?;
                let (bottom, bb) = read_arg(&src, a)?;
                out += &format!("binom({}, {})", latex_to_plain_checked(&top)?, latex_to_plain_checked(&bottom)?);
                i = bb;
            } else if n == "sqrt" {
                let mut index = None;
                if src.get(i) == Some(&'[') {
                    let close = (i..src.len()).find(|&k| src[k] == ']').unwrap_or(src.len());
                    index = Some(slice(&src, i + 1, close));
                    i = close + 1;
                }
                let (arg, a) = read_arg(&src, i)?;
                if ends_alnum(&out) {
                    out.push(' ');
                }
                let inner = latex_to_plain_checked(&arg)?;
                out += &match index {
                    Some(ix) if ix.trim() == "3" => format!("cbrt({inner})"),
                    Some(ix) => format!("root({}, {inner})", latex_to_plain_checked(&ix)?),
                    None => format!("sqrt({inner})"),
                };
                i = a;
            } else if ["text", "mbox", "hbox", "textrm", "textnormal", "textit"].contains(&n) {
                let (arg, a) = read_arg(&src, i)?;
                out += &format!(" {} ", latex_to_plain_checked(&arg.replace('$', ""))?);
                i = a;
            } else if ["mathrm", "operatorname", "mathbf", "mathit", "textbf"].contains(&n) {
                let (arg, a) = read_arg(&src, i)?;
                out += &latex_to_plain_checked(&arg)?;
                i = a;
            } else if ["textcolor", "colorbox", "color"].contains(&n) {
                i = read_arg(&src, i)?.1;
            } else if ["hspace", "vspace", "phantom", "hphantom", "vphantom"].contains(&n) {
                if src.get(i) == Some(&'*') {
                    i += 1;
                }
                out.push(' ');
                i = read_arg(&src, i)?.1;
            } else if ["underline", "boxed", "fbox", "overbrace", "underbrace"].contains(&n) {
                if n == "underline" && src.get(i) == Some(&'{') {
                    let (arg, a) = read_arg(&src, i)?;
                    if latex_to_plain_checked(&arg)?.trim().is_empty() {
                        out += " ______ ";
                        i = a;
                    }
                }
            } else if n == "begin" || n == "end" {
                let (env, a) = read_arg(&src, i)?;
                i = a;
                if n == "begin" && (env.contains("array") || env.contains("tabular")) && src.get(i) == Some(&'{') {
                    i = read_group(&src, i)?.1;
                }
                if n == "begin" && env == "cases" {
                    out += "cases( ";
                    in_cases += 1;
                }
                if n == "end" && env == "cases" {
                    out += " )";
                    in_cases -= 1;
                }
            } else if n == "\\" {
                if in_cases > 0 {
                    out.truncate(out.trim_end().len());
                }
                out += "; ";
            } else if let Some(w) = match n {
                // floor(x) and ceil(x), as they are typed (they came out as the words "lfloor x
                // rfloor", which could not be read back, 2026-11-28)
                "lfloor" => Some("floor("),
                "lceil" => Some("ceil("),
                "rfloor" | "rceil" => Some(")"),
                _ => None,
            } {
                if w != ")" && ends_alnum(&out) {
                    out.push(' ');
                }
                out += w;
            } else if let Some(w) = latex_word(n) {
                if ["cdot", "times", "le", "leq", "ge", "geq", "ne", "neq", "to", "approx", "pm"].contains(&n) {
                    out += &format!(" {w} ");
                } else {
                    out += w;
                }
            } else {
                let word = !n.is_empty() && n.chars().all(|c| c.is_ascii_alphabetic());
                if word && ends_alnum(&out) {
                    out.push(' ');
                }
                out += n;
                let rest = slice(&src, i, src.len());
                if word && crate::re(r"^\s*(\{\s*)?([A-Za-z0-9]|\\[A-Za-z])").is_match(&rest) {
                    out.push(' ');
                }
            }
        } else if ch == '^' || ch == '_' {
            let (arg, a) = read_arg(&src, i + 1)?;
            let inner = latex_to_plain_checked(&arg)?;
            let paren_whole = inner.starts_with('(') && inner.ends_with(')');
            out.push(ch);
            if (inner.contains('^') || inner.contains('_')) && !paren_whole {
                out += &format!("({inner})");
            } else {
                out += &wrap(&inner);
            }
            i = a;
            apart(&mut out, i);
        } else if ch == '{' {
            let (group, end) = read_group(&src, i)?;
            let value = latex_to_plain_checked(&group)?;
            let rest = slice(&src, end, src.len());
            if rest.trim_start().starts_with(['_', '^']) || (after_function(&out) && has_division(&value)) {
                out += &wrap(&value);
            } else {
                out += &value;
            }
            i = end;
            apart(&mut out, i);
        } else if ch == '}' {
            i += 1;
        } else if ch == '&' {
            // in cases, the value and its condition: cases(x^2, x < 0; sqrt(x), x >= 0)
            if in_cases > 0 {
                out.truncate(out.trim_end().len());
                out += ", ";
            } else {
                out.push(' ');
            }
            i += 1;
        } else if ch == '+' && slice(&src, i + 1, src.len()).trim_start().starts_with('-') {
            out += "+ ";
            i += 1;
        } else {
            out.push(ch);
            i += 1;
        }
    }
    let s = collapse_spaces(&out);
    Ok(s.replace("( ", "(").replace(" )", ")"))
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

/// Words a screen reader can say for a short equation label, e.g. in a graph list.
pub fn speakable(plain: &str) -> String {
    let s = plain
        .replace("^2", " squared")
        .replace("^3", " cubed")
        .replace('^', " to the ")
        .replace('*', " times ")
        .replace('/', " over ")
        .replace("sqrt", "square root of ");
    collapse_spaces(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_to_latex_matches_the_old_app() {
        // Cases from reference test_equation.mjs, worked by hand.
        let cases = [
            ("x^2 + 1", "x^{2} + 1"),
            ("sqrt(x+1)", "\\sqrt{x + 1}"),
            ("(a+b)/(c-d)", "\\frac{a + b}{c - d}"),
            ("2x", "2x"),
            ("3*x", "3x"),
            ("x*2", "x \\cdot 2"),
            ("sin x", "\\sin x"),
            ("sin(x)", "\\sin(x)"),
            ("f'(x) = 8x^3 - 3x^2", "f'(x) = 8x^{3} - 3x^{2}"),
            ("x <= 4", "x \\le 4"),
            ("int_0^1 x^2 dx", "\\int_{0}^{1} x^{2}\\,dx"),
            ("lim x -> inf 1/x^2", "\\lim_{x \\to \\infty} \\frac{1}{x^{2}}"),
            ("2pi x", "2\\pi x"),
            ("= (x - 2)(x + 2)", "= (x - 2)(x + 2)"),
            ("x = 2.", "x = 2"),
            ("ln(x^2 + 1)", "\\ln(x^{2} + 1)"),
            ("e^(x^2)", "e^{x^{2}}"),
            ("|x|", "|x|"),
            ("cbrt(x)", "\\sqrt[3]{x}"),
        ];
        for (plain, latex) in cases {
            assert_eq!(plain_to_latex(plain).unwrap(), latex, "typing {plain}");
        }
    }

    #[test]
    fn latex_to_plain_reads_back() {
        let cases = [
            ("f(x) = 2x^{4} - x^{3} - 1", "f(x) = 2x^4 - x^3 - 1"),
            ("\\frac{1}{x^{2}}", "1/x^2"),
            ("\\frac{2x}{x^{2} + 1}", "(2x)/(x^2 + 1)"),
            ("y = x\\ln(x^{2} + 1)", "y = x ln(x^2 + 1)"),
            ("\\sqrt{x + 1}", "sqrt(x + 1)"),
            ("x \\le 4", "x <= 4"),
            ("2\\frac{1}{2}", "(2 + 1/2)"),
            ("\\int_{0}^{1} x^{2}\\,dx", "int_0^1 x^2 dx"),
            ("f''(x) = \\frac{2}{(x - 1)^{3}}", "f''(x) = 2/((x - 1)^3)"),
            ("e^{x^{2}}", "e^(x^2)"),
            (
                "f''(x) = (2x - 2)(x - 1)^{2} - x^{2} - 2x \\cdot 2x - \\frac{1}{x} - 1^{4}",
                "f''(x) = (2x - 2)(x - 1)^2 - x^2 - 2x * 2x - 1/x - 1^4",
            ),
            ("y = \\frac{1}{x^{2} + 1} \\cdot 2x", "y = 1/(x^2 + 1) * 2x"),
            ("\\lim_{x \\to \\infty} \\frac{1}{x^{2}}", "lim_(x -> inf) 1/x^2"),
            ("\\sin^{2}(x)", "sin^2(x)"),
            ("\\frac{d}{dx} x^{2}", "d/dx x^2"),
        ];
        // Expected values were produced by running reference/notebook/web/equation.js itself.
        for (latex, plain) in cases {
            assert_eq!(latex_to_plain(latex), plain, "reading {latex}");
        }
    }

    #[test]
    fn round_trip_plain_latex_plain() {
        for plain in ["x^2 + 1", "sqrt(x + 1)", "1/x^2", "sin(x) + cos(x)", "y = 3x - 2", "f(x) = (x + 1)/(x - 1)"] {
            let latex = plain_to_latex(plain).unwrap();
            assert_eq!(latex_to_plain(&latex), plain, "via {latex}");
        }
    }

    #[test]
    fn equation_to_plain_text_and_back_keeps_it() {
        let cases = [
            "x",
            "a^{2} + b^{2} = c^{2}",
            "\\sin^{2}(\\theta) + \\cos^{2}(\\theta) = 1",
            "f'(x) = \\lim_{h \\to 0} \\frac{f(x + h) - f(x)}{h}",
            "x \\ne 0",
            "\\pi r^{2}",
            "e^{i \\pi} + 1 = 0",
            "\\infty",
            "\\frac{1}{1 + \\frac{1}{1 + \\frac{1}{x}}}",
            "\\int_{0}^{\\pi} \\sin(x) \\, dx = 2",
            "\\sum_{n = 1}^{\\infty} \\frac{1}{n^{2}} = \\frac{\\pi^{2}}{6}",
            "\\left| \\frac{x - 3}{x + 3} \\right| < \\sqrt[3]{x}",
            "f(x) = \\begin{cases} x^{2} & x < 0 \\\\ \\sqrt{x} & x \\ge 0 \\end{cases}",
            "y = x^{10} - 9x^{9} + 8x^{8} - 7x^{7} + 6x^{6} - 5x^{5} + 4x^{4} - 3x^{3} + 2x^{2} - x + 1",
            "g(x) = \\frac{x^{2} - 4}{x - 2}",
            "x^{3}",
            "y = 2x",
            "\\frac{dy}{dx} = 2",
            "y = \\frac{1}{x}",
            "y = \\sqrt{x}",
            "y = \\tan(x)",
            "y = \\frac{\\sin(x)}{x}",
            "y = |x|",
            "y = \\ln(x)",
            "y = 1000x^{3}",
            "y = \\sin(20x)",
            "y = \\frac{1}{x^{2} - 1}",
            "h(t) = t^{2} - 4",
            "y = e^{-x^{2}}",
            "x^{2} + y^{2} = 4",
            "x = \\ln(x)",
            "y = \\lfloor x \\rfloor",
            "\\log_{2}(x)",
            "\\sqrt[4]{x + 1}",
            "\\frac{d}{dx} x^{2}",
            "\\lim_{x \\to 0^{+}} \\frac{1}{x}",
            "x \\le 4",
            "x \\pm 2",
            "2 \\cdot 3",
            "y = \\lceil x \\rceil + 1",
            "f(x) = \\begin{cases} 1 & \\text{if } x < 0 \\\\ 0 & \\text{otherwise} \\end{cases}",
            "g(x) = \\begin{cases} x + 1 & 0 \\le x < 1 \\\\ 2 & x \\ge 1 \\end{cases}",
        ];
        let mut bad = Vec::new();
        for latex in cases {
            let plain = latex_to_plain(latex);
            match plain_to_latex(&plain) {
                Ok(back) if latex_to_plain(&back) == plain => {}
                Ok(back) => bad.push(format!("{latex}\n   plain: {plain}\n   back:  {back}\n   reads: {}", latex_to_plain(&back))),
                Err(e) => bad.push(format!("{latex}\n   plain: {plain}\n   error: {}", e.0)),
            }
        }
        assert!(bad.is_empty(), "{} of {} did not come back:\n{}", bad.len(), cases.len(), bad.join("\n"));
        // the typed forms themselves, as the author will hear them letter by letter
        assert_eq!(latex_to_plain("y = \\lfloor x \\rfloor"), "y = floor(x)");
        assert_eq!(latex_to_plain(cases[12]), "f(x) = cases(x^2, x < 0; sqrt(x), x >= 0)");
        assert_eq!(plain_to_latex("y = floor(x)").unwrap(), "y = \\lfloor x \\rfloor");
    }

    #[test]
    fn errors_are_plain_words() {
        assert!(plain_to_latex("1.5.2").unwrap_err().0.contains("two decimal points"));
        assert!(plain_to_latex("(x + 1").unwrap_err().0.contains("Expected"));
    }
}

/// LaTeX commands the reader has no meaning for (\hat, \vec, \varepsilon ...): read aloud by
/// name, but never worked out as numbers (equation.js unreadCommands).
pub fn unread_commands(latex: &str) -> Vec<String> {
    const OTHER: &[&str] = &[
        "frac", "dfrac", "tfrac", "cfrac", "nicefrac", "sqrt", "text", "mbox", "hbox", "textrm", "textnormal", "textit", "mathrm",
        "operatorname", "mathbf", "mathit", "textbf", "textcolor", "colorbox", "color", "hspace", "vspace", "phantom", "hphantom",
        "vphantom", "underline", "boxed", "fbox", "overbrace", "underbrace", "begin", "end", "left", "right", "displaystyle",
        "textstyle", "scriptstyle", "scriptscriptstyle", "limits", "nolimits", "in", "cdot", "times", "div", "pm", "mp", "le", "leq",
        "ge", "geq", "ne", "neq", "to", "rightarrow", "longrightarrow", "infty", "approx", "circ", "ldots", "cdots", "dots", "quad",
        "qquad", "lt", "gt", "ast", "prime", "lbrace", "rbrace", "lbrack", "rbrack", "mid", "lvert", "rvert", "vert", "int",
        "integral", "iint", "iiint", "oint", "sum", "prod",
    ];
    let mut out: Vec<String> = Vec::new();
    for m in crate::re(r"\\([A-Za-z]+)").captures_iter(latex) {
        let c = m[1].to_string();
        let known = OTHER.contains(&c.as_str())
            || FUNCTIONS.contains(&c.as_str())
            || GREEK.contains(&c.as_str())
            || ["big", "Big", "bigg", "Bigg"].iter().any(|b| c == *b || [format!("{b}l"), format!("{b}r"), format!("{b}m")].contains(&c));
        if !known && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

// ---------- where a function applies: an interval after it (equation.js splitDomain) ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Interval {
    pub before: String,
    pub open: char,
    pub close: char,
    pub lo: String,
    pub hi: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Domain {
    pub main: String,
    /// comparisons of x ("0 <= x < 2pi"), or "otherwise"
    pub condition: String,
    /// "interval", "braces" or "words"
    pub kind: &'static str,
    pub interval: Option<Interval>,
    pub letter: String,
    pub word: String,
    pub inner: String,
}

fn is_inf(v: &str) -> bool {
    crate::re(r"(?i)^[+]?(inf|infinity|∞)$").is_match(v)
}
fn is_minus_inf(v: &str) -> bool {
    crate::re(r"(?i)^-\s*(inf|infinity|∞)$").is_match(v)
}

/// The interval at the very end of the text: [0, 2pi), [(-pi)/2, pi/2].
pub fn trailing_interval(text: &str) -> Option<Interval> {
    let t: Vec<char> = text.trim_end().chars().collect();
    let last = *t.last()?;
    if last != ']' && last != ')' {
        return None;
    }
    let (mut depth, mut comma, mut commas) = (0i32, 0usize, 0);
    for i in (0..t.len()).rev() {
        let ch = t[i];
        if ch == ')' || ch == ']' {
            depth += 1;
        } else if ch == '(' || ch == '[' {
            depth -= 1;
            if depth == 0 {
                if commas != 1 {
                    return None;
                }
                let s = |a: usize, b: usize| t[a..b].iter().collect::<String>();
                return Some(Interval { before: s(0, i), open: ch, close: last, lo: s(i + 1, comma).trim().into(), hi: s(comma + 1, t.len() - 1).trim().into() });
            }
        } else if ch == ',' && depth == 1 {
            commas += 1;
            comma = i;
        }
    }
    None
}

fn interval_words(iv: &Interval) -> Result<String, MathError> {
    if is_inf(&iv.lo) || is_minus_inf(&iv.hi) {
        return err(format!("The interval {}{}, {}{} is written backwards: the smaller end comes first.", iv.open, iv.lo, iv.hi, iv.close));
    }
    let lo_op = if iv.open == '[' { "<=" } else { "<" };
    let hi_op = if iv.close == ']' { "<=" } else { "<" };
    let mut parts = Vec::new();
    if !is_minus_inf(&iv.lo) {
        parts.push(format!("{} {lo_op} x", iv.lo));
    }
    if !is_inf(&iv.hi) {
        parts.push(format!("x {hi_op} {}", iv.hi));
    }
    Ok(match parts.len() {
        2 => format!("{} {lo_op} x {hi_op} {}", iv.lo, iv.hi),
        1 => parts.pop().unwrap(),
        _ => "otherwise".into(),
    })
}

/// "x in [a, b)" (or just "[a, b)") as the comparisons a <= x < b; None when it is not one.
pub fn interval_condition(text: &str) -> Result<Option<String>, MathError> {
    let words = text.replace('∈', " in ");
    let Some(found) = trailing_interval(words.trim()) else { return Ok(None) };
    if found.lo.is_empty() || found.hi.is_empty() || !crate::re(r"(?i)^\s*((x\s*)?in\s*)?$").is_match(&found.before) {
        return Ok(None);
    }
    interval_words(&found).map(Some)
}

fn walk_letters(n: &Node, found: &mut Vec<String>) {
    match n {
        Node::Var(v) if v != "e" => {
            if !found.contains(v) {
                found.push(v.clone())
            }
        }
        Node::Var(_) | Node::Num(_) | Node::Sym(_) => {}
        Node::List(v) => v.iter().for_each(|m| walk_letters(m, found)),
        Node::Rel { left, right, .. } | Node::Bin { left, right, .. } | Node::Mul { left, right, .. } => {
            walk_letters(left, found);
            walk_letters(right, found);
        }
        Node::Frac { num, den } => {
            walk_letters(num, found);
            walk_letters(den, found);
        }
        Node::Pow { base, exp } => {
            walk_letters(base, found);
            walk_letters(exp, found);
        }
        Node::Neg(a) | Node::Prime(a) | Node::Fact(a) | Node::Abs(a) => walk_letters(a, found),
        Node::Paren { inner, .. } => walk_letters(inner, found),
        Node::Sub { base, sub } => {
            walk_letters(base, found);
            walk_letters(sub, found);
        }
        Node::Sqrt { arg, index } => {
            walk_letters(arg, found);
            if let Some(i) = index {
                walk_letters(i, found)
            }
        }
        Node::Fn { arg, power, base, .. } => {
            walk_letters(arg, found);
            for x in [power, base].into_iter().flatten() {
                walk_letters(x, found);
            }
        }
        Node::Lim { under, arg } => {
            walk_letters(arg, found);
            if let Some(u) = under {
                walk_letters(u, found)
            }
        }
        Node::Large { sub, sup, body, .. } => {
            for x in [sub, sup, body].into_iter().flatten() {
                walk_letters(x, found);
            }
        }
    }
}

/// The letter a function varies: t in h(t) = 2t, y in A = 1200 - 4y^2; x when none or several.
fn letter_of(main: &str) -> String {
    let Ok(tree) = Parser::new(main).and_then(|mut p| p.parse()) else { return "x".into() };
    let is_name = |s: &Node| matches!(s, Node::Var(_)) || matches!(s, Node::Mul { left, right, .. } if matches!(&**left, Node::Var(_)) && matches!(&**right, Node::Paren { .. }));
    let mut found = Vec::new();
    match &tree {
        Node::Rel { left, right, .. } => {
            for s in [left, right] {
                if let Node::Mul { left: l, right: r, .. } = &**s
                    && matches!(&**l, Node::Var(_))
                    && let Node::Paren { inner, .. } = &**r
                    && let Node::Var(v) = &**inner
                {
                    return v.clone();
                }
            }
            let side = if !is_name(left) { left } else { right };
            walk_letters(side, &mut found);
        }
        other => walk_letters(other, &mut found),
    }
    if found.len() == 1 { found.pop().unwrap() } else { "x".into() }
}

/// The function and where it applies, from plain text; None when the text has no interval.
pub fn split_domain(text: &str) -> Result<Option<Domain>, MathError> {
    let source = text.replace('∈', " in ");
    let source = source.trim();
    let empty = |main: String, condition: String, kind: &'static str| Domain { main, condition, kind, interval: None, letter: "x".into(), word: String::new(), inner: String::new() };
    // {0 < x < 1} after the function
    if let Some(c) = crate::re(r"^(.*\S)\s*,?\s*\{([^{}]*)\}$").captures(source)
        && c[1].contains('=')
        && crate::re(r"\b[A-Za-z]\b").is_match(&c[2])
        && crate::re(r"[<>≤≥≠]|!=|\bin\b").is_match(&c[2])
    {
        let inner = c[2].trim().to_string();
        let main = c[1].trim().trim_end_matches(',').to_string();
        if interval_condition(&inner)?.is_some()
            && let Some(iv) = trailing_interval(&inner)
        {
            let condition = interval_words(&iv)?;
            return Ok(Some(Domain { letter: letter_of(&main), main, condition, kind: "interval", interval: Some(iv), word: String::new(), inner: String::new() }));
        }
        let mut d = empty(main, inner.clone(), "braces");
        d.inner = inner;
        return Ok(Some(d));
    }
    if let Some(found) = trailing_interval(source)
        && !found.lo.is_empty()
        && !found.hi.is_empty()
    {
        let re = crate::re(r"(?i)^(.*?\S)\s*(,)?\s*(?:\b(on|for|when|where|if)\b\s*)?(\b(?:x\s*|[A-Za-z]\s+)in\b\s*|\b[A-Za-z]\s*on\b\s*)?$");
        // "x on" only after a comma or for/when/where/if (after a space it is the x of sin x):
        // when the first reading takes it otherwise, read again without that choice.
        let plain_re = crate::re(r"(?i)^(.*?\S)\s*(,)?\s*(?:\b(on|for|when|where|if)\b\s*)?(\b(?:x\s*|[A-Za-z]\s+)in\b\s*)?$");
        let m = match re.captures(&found.before) {
            Some(m) if m.get(4).is_some_and(|g| g.as_str().trim_end().to_lowercase().ends_with("on")) && m.get(2).is_none() && m.get(3).is_none() => {
                plain_re.captures(&found.before)
            }
            other => other,
        };
        if let Some(m) = m {
            let g4 = m.get(4).map(|x| x.as_str().to_string());
            if m[1].contains('=') && (m.get(3).is_some() || g4.is_some() || (m.get(2).is_some() && (found.open == '[' || found.close == ']'))) {
                let main = m[1].trim_end_matches(',').trim().to_string();
                let letter = g4.as_ref().map(|g| g.trim().chars().next().unwrap().to_string()).unwrap_or_else(|| letter_of(&main));
                let condition = interval_words(&found)?;
                return Ok(Some(Domain { main, condition, kind: "interval", interval: Some(found), letter, word: String::new(), inner: String::new() }));
            }
        }
    }
    if let Some(w) = crate::re(r"(?i)^(.*?\S)\s*,?\s*\b(for|when|where|if)\b\s+(.*\b[A-Za-z]\b.*)$").captures(source)
        && w[1].contains('=')
        // not an "if" inside brackets: cases(1, if x < 0; 0, otherwise)
        && closed_brackets(&w[1])
        && crate::re(r"[<>]|<=|>=|!=|≤|≥|≠").is_match(&w[3])
    {
        let mut d = empty(w[1].trim().into(), w[3].trim().into(), "words");
        d.word = w[2].to_lowercase();
        d.inner = w[3].trim().into();
        return Ok(Some(d));
    }
    Ok(None)
}

/// Every bracket opened is closed again: "f(x) = (x + 1)" yes, "f(x) = cases(1" no.
fn closed_brackets(s: &str) -> bool {
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    depth == 0
}

pub fn domain_latex(d: &Domain) -> Result<String, MathError> {
    match d.kind {
        "interval" => {
            let iv = d.interval.as_ref().unwrap();
            let end = |v: &str| -> Result<String, MathError> {
                Ok(if is_inf(v) {
                    "\\infty".into()
                } else if is_minus_inf(v) {
                    "-\\infty".into()
                } else {
                    plain_to_latex(v)?
                })
            };
            Ok(format!("{} \\in {}{}, {}{}", d.letter, iv.open, end(&iv.lo)?, end(&iv.hi)?, iv.close))
        }
        "words" => Ok(format!("\\text{{{} }} {}", d.word, plain_to_latex(&d.inner)?)),
        _ => plain_to_latex(&d.inner),
    }
}

/// plain_to_latex for text with its interval (the part after the full-stop check).
fn plain_with_domain(source: &str) -> Result<Option<String>, MathError> {
    if let Some(domain) = split_domain(source)? {
        return Ok(Some(format!("{}, \\quad {}", plain_to_latex(&domain.main)?, domain_latex(&domain)?)));
    }
    // An interval on its own: x in [0, 2pi).
    let lower = source.to_lowercase();
    if (lower.starts_with("x in") || lower.starts_with("x∈") || lower.starts_with("x ∈"))
        && interval_condition(source)?.is_some()
        && let Some(iv) = trailing_interval(&source.replace('∈', " in "))
    {
        let d = Domain { main: String::new(), condition: String::new(), kind: "interval", interval: Some(iv), letter: "x".into(), word: String::new(), inner: String::new() };
        return domain_latex(&d).map(Some);
    }
    // x in {-2pi, 2pi}: braces are a set, those two numbers only, not an interval.
    if let Some(c) = crate::re(r"(?i)(?:\bx\s*(?:in|on)|\bon)\s*\{([^{}]*,[^{}]*)\}\s*$").captures(source) {
        let inner = c[1].trim();
        return err(format!("Curly braces make a set: {{{inner}}} is only those numbers. For an interval write [{inner}] (ends included) or ({inner}) (ends left out)."));
    }
    Ok(None)
}

#[cfg(test)]
mod domain_tests {
    use super::*;
    #[test]
    fn intervals_typed_after_an_equation() {
        // expected values from running 0.8.2.2's equation.js on the same text
        let cases = [
            ("y = sin x, [0, 2pi]", "y = \\sin x, \\quad x \\in [0, 2\\pi]"),
            ("y = sin x on [0, 2pi)", "y = \\sin x, \\quad x \\in [0, 2\\pi)"),
            ("y = x^2 for 0 < x < 1", "y = x^{2}, \\quad \\text{for } 0 < x < 1"),
            ("h(t) = 2t, t in [0, 4]", "h(t) = 2t, \\quad t \\in [0, 4]"),
            ("x in [0, inf)", "x \\in [0, \\infty)"),
        ];
        for (plain, latex) in cases {
            assert_eq!(plain_to_latex(plain).unwrap(), latex, "{plain}");
        }
        assert!(plain_to_latex("y = x, x in {0, 1}").unwrap_err().0.starts_with("Curly braces make a set"));
        assert_eq!(split_domain("y = sin x, [0, 2pi]").unwrap().unwrap().condition, "0 <= x <= 2pi");
    }
}

// ---------- LaTeX with plain pieces in it (equation.js hasPlainPieces, mixedToLatex) ----------

/// LaTeX with plain text in it (\frac{1}{2}x^2 + sqrt(x)): written again as LaTeX. None when the
/// text is LaTeX through and through, or holds something plain text cannot write.
pub fn mixed_to_latex(text: &str) -> Option<String> {
    let source = text.trim();
    let bare = crate::re(r"\\[A-Za-z]+|\\.").replace_all(source, " ").to_string();
    let bare = crate::re(r"_\s*\{[A-Za-z]+\}").replace_all(&bare, " ").to_string();
    let mut words: Vec<&str> = FUNCTIONS.iter().chain(GREEK).chain(LARGE_WORDS).copied().chain(["sqrt", "abs", "cbrt", "root", "inf", "infinity", "pm"]).collect();
    words.sort_by_key(|w| std::cmp::Reverse(w.len()));
    let plain = crate::re(r"<=|>=|!=|->|~=|\+-|\*|[²³π∞≤≥≠→√∛]").is_match(&bare)
        || regex::Regex::new(r"\\lim(?:\s*\\limits)?\s*_\s*\{").map(|r| source.contains("\\lim") && !r.is_match(source)).unwrap_or(false)
        || crate::re(r"[A-Za-z]{2,}").find_iter(&bare).any(|run| words.iter().any(|w| run.as_str().contains(w)));
    if !plain {
        return None;
    }
    if crate::re(r"\\(?:begin|end|text|mbox|hbox|textrm|textnormal|textit|textbf)([^A-Za-z]|$)").is_match(source) || !unread_commands(source).is_empty() {
        return None;
    }
    let p = latex_to_plain_checked(source).ok()?;
    if p.is_empty() { None } else { plain_to_latex(&p).ok() }
}
