//! Plain-text maths (what you type: x^2, sqrt(x+1), (a+b)/(c-d)) <-> LaTeX.
//! Both directions are fixed rules (a hand-written parser, no guessing), so a conversion never
//! changes the mathematics.

use crate::signs::{self, Kind};
use std::fmt;

pub const FUNCTIONS: &[&str] = &[
    "arcsin", "arccos", "arctan", "arcsec", "arccsc", "arccot", "asinh", "acosh", "atanh", "sign", "sinh",
    "cosh", "tanh", "sech", "csch", "coth", "sin", "cos", "tan", "sec", "csc", "cot", "ln", "log", "exp",
    "lim", "max", "min", "asin", "acos", "atan",
];
const DIFFERENTIALS: &[&str] = &["dx", "dy", "dz", "dt", "du", "dr", "ds", "dA", "dV"];
pub const GREEK: &[&str] = &[
    "alpha", "beta", "gamma", "delta", "Delta", "epsilon", "theta", "Theta", "lambda", "mu", "pi", "Pi",
    "rho", "sigma", "Sigma", "tau", "phi", "chi", "psi", "omega", "Omega",
];
/// Greek letters read only when they stand alone: "children" and "chip" are words.
pub const GREEK_ALONE: &[&str] = &["chi", "psi"];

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
        'φ' => "phi", 'χ' => "chi", 'ψ' => "psi", 'ω' => "omega", 'Ω' => "Omega",
        _ => return None,
    })
}

/// One piece of parsed maths. A `Var` is a letter, or Delta and a letter: "x", "Delta x".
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
    /// Two sides joined by a sign of discrete maths (`signs.rs`), given as its LaTeX: p \land q.
    /// Not a Rel: what works out equations takes every Rel for an equals sign or an inequality.
    Join { sign: String, left: Box<Node>, right: Box<Node> },
    /// A sign and what it stands before: \lnot p, \forall x.
    Before { sign: String, arg: Box<Node> },
}

impl Node {
    /// The pieces directly inside this one.
    pub(crate) fn parts(&self) -> Vec<&Node> {
        fn some<'a>(v: [&'a Option<Box<Node>>; 3]) -> Vec<&'a Node> {
            v.into_iter().flatten().map(|n| &**n).collect()
        }
        match self {
            Node::Num(_) | Node::Var(_) | Node::Sym(_) => vec![],
            Node::List(v) => v.iter().collect(),
            Node::Rel { left, right, .. } | Node::Bin { left, right, .. } | Node::Mul { left, right, .. } | Node::Join { left, right, .. } => vec![left, right],
            Node::Frac { num, den } => vec![num, den],
            Node::Pow { base, exp } => vec![base, exp],
            Node::Sub { base, sub } => vec![base, sub],
            Node::Neg(a) | Node::Prime(a) | Node::Fact(a) | Node::Abs(a) | Node::Paren { inner: a, .. } | Node::Before { arg: a, .. } => vec![a],
            Node::Sqrt { arg, index } => std::iter::once(&**arg).chain(some([index, &None, &None])).collect(),
            Node::Lim { under, arg } => std::iter::once(&**arg).chain(some([under, &None, &None])).collect(),
            Node::Fn { arg, power, base, .. } => std::iter::once(&**arg).chain(some([power, base, &None])).collect(),
            Node::Large { sub, sup, body, .. } => some([sub, sup, body]),
        }
    }
}

/// The first word of discrete maths in a line, as it is typed: what a graph or the line check
/// names when it cannot work the line out. Not "times", which multiplies numbers too.
pub fn first_sign(n: &Node) -> Option<String> {
    let own = match n {
        Node::Join { sign, .. } | Node::Before { sign, .. } => match sign.as_str() {
            "\\times" | "\\;" | "" => None,
            "\\mid" => Some("|"),
            PRINTED_OR => Some("or"),
            PRINTED_AND => Some("and"),
            other => Some(said(other)),
        },
        Node::Sym(l) if l.starts_with("\\pmod{") => Some("mod"),
        // 30^circ, 156^circ F
        Node::Sym(l) if l == "\\circ" => Some("degrees"),
        Node::Sym(l) if MATRICES.iter().any(|m| l.starts_with(&format!("\\begin{{{m}}}"))) => Some("matrix"),
        Node::Sym(l) => signs::by_latex(l).filter(|s| s.kind == Kind::Alone).map(|s| s.words[0]).or_else(|| {
            signs::BUILDERS.iter().find(|(_, latex)| l.strip_prefix(latex).is_some_and(|rest| rest.starts_with('{'))).map(|(word, _)| *word)
        }),
        Node::Fn { name, .. } => signs::by_word(name).filter(|s| s.kind == Kind::Name).map(|s| s.words[0]),
        _ => None,
    };
    own.map(str::to_string).or_else(|| n.parts().into_iter().find_map(first_sign))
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

/// The matrices typed text can write: [[1, 2], [3, 4]], the same in round brackets, and in bars.
const MATRICES: [&str; 3] = ["bmatrix", "pmatrix", "vmatrix"];

/// A matrix in square brackets with other signs around it: ([[1, 2]]) is one in round brackets.
fn matrix_in(inner: &Node, kind: &str) -> Option<Node> {
    let Node::Sym(l) = inner else { return None };
    let cells = l.strip_prefix("\\begin{bmatrix}")?.strip_suffix("\\end{bmatrix}")?;
    Some(Node::Sym(format!("\\begin{{{kind}}}{cells}\\end{{{kind}}}")))
}

fn is_relation(t: Option<&str>) -> bool {
    t.and_then(relation_latex).is_some()
}

/// lim x->2- f(x): a sign that stands directly behind the number, with a space or a bracket after it, is
/// the side the letter comes from. Written 2^- here, as in a book. (lim x->2 - x and lim x->2 -x are the
/// limit of -x. Without this the sign went to the function, or was lost.)
fn sides_of_limits(text: &str) -> std::borrow::Cow<'_, str> {
    let side = crate::re(r"(\blim[\s_({]*[A-Za-z]+\s*(?:->|→)\s*[-+]?(?:\d+(?:\.\d+)?|\.\d+)?(?:pi|π|[A-Za-z])?(?:/\d+)?)([-+])([\s)}]|$)");
    side.replace_all(text, "${1}^${2}${3}")
}

fn tokenize(text: &str) -> R<Vec<String>> {
    let text = &*sides_of_limits(text);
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
    if GREEK_ALONE.contains(&word) {
        return vec![word.into()];
    }
    let mut known: Vec<&str> = FUNCTIONS
        .iter()
        .chain(GREEK)
        .chain(SYMBOL_WORDS)
        .chain(LARGE_WORDS)
        .copied()
        .filter(|w| !GREEK_ALONE.contains(w))
        .chain(["sqrt", "abs", "cbrt", "root", "text", "floor", "ceil", "cases"])
        .collect();
    known.sort_by_key(|k| std::cmp::Reverse(k.len()));
    let mut out = Vec::new();
    let mut rest = word;
    while !rest.is_empty() {
        // dtheta is d theta, not dt and four letters more
        if rest.strip_prefix('d').is_some_and(|r| GREEK.iter().any(|g| r.starts_with(g) && (r == *g || !GREEK_ALONE.contains(g)))) {
            out.push("d".into());
            rest = &rest[1..];
        } else if let Some(hit) = known.iter().find(|k| rest.starts_with(**k)) {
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
    matches!(n, Node::Mul { right, .. } if changes_with(right).is_some())
}

/// The letter after the d of dx, dh or d theta, as LaTeX writes it.
pub(crate) fn changes_with(n: &Node) -> Option<&str> {
    let Node::Sym(s) = n else { return None };
    let letter = s.strip_prefix('d')?;
    let greek = letter.strip_prefix('\\').is_some_and(|l| GREEK.contains(&l));
    (greek || (letter.len() == 1 && is_letters(letter))).then_some(letter)
}

fn is_letters(t: &str) -> bool {
    t.chars().all(|c| c.is_ascii_alphabetic())
}

/// × between two sets (A × B, ℝ × ℝ, (A ∪ B) × C) is their product, which must stay a ×.
/// Between numbers and small letters it is an ordinary multiplication.
fn joins_sets(before: &str, after: &str) -> bool {
    let (before, after) = (before.trim_end_matches([' ', ')']), after.trim_start_matches([' ', '(']));
    let word_before = before.rsplit(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("");
    let word_after = after.split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("");
    let set = |w: &str| (w.len() == 1 && w.chars().all(|c| c.is_ascii_uppercase())) || signs::by_word(w).is_some_and(|s| s.kind == Kind::Alone);
    let sign = |c: Option<char>| c.and_then(signs::by_char).is_some_and(|s| s.kind == Kind::Alone);
    // or there are sets further off: (A union B) times C, A times (B times C)
    let sets = |text: &str| {
        let word = |w: &str| w == "times" || signs::by_word(w).is_some_and(|s| matches!(s.kind, Kind::Set | Kind::Alone));
        text.chars().any(|c| signs::by_char(c).is_some_and(|s| matches!(s.kind, Kind::Set | Kind::Alone))) || text.split(|c: char| !c.is_ascii_alphabetic()).any(word)
    };
    ((set(word_before) || before.ends_with('}') || sign(before.chars().next_back())) && (set(word_after) || after.starts_with('{') || sign(after.chars().next())))
        || sets(before)
        || sets(after)
}

/// Is the word "in" at `k` the sign ∈? After a number it is inches (V = 20 in^3) unless a set
/// clearly follows; with nothing to stand between, it is the letters i and n, as before.
fn is_member_sign(raw: &[String], k: usize) -> bool {
    let (Some(before), Some(after)) = (k.checked_sub(1).map(|j| raw[j].as_str()), raw.get(k + 1).map(|t| t.as_str())) else { return false };
    if !(before.ends_with(|c: char| c.is_ascii_alphanumeric()) || [")", "]", "}", "'"].contains(&before) || before.chars().next().and_then(signs::by_char).is_some_and(|s| s.kind == Kind::Alone)) {
        return false;
    }
    let set_word = signs::by_word(after).is_some_and(|s| s.kind == Kind::Alone) || after.chars().next().and_then(signs::by_char).is_some_and(|s| s.kind == Kind::Alone);
    if before.ends_with(|c: char| c.is_ascii_digit()) {
        // 3 in (0, 5) is an interval; (3 in) is a length
        let interval = after == "(" && {
            let mut depth = 0;
            raw[k + 1..].iter().take_while(|t| { depth += (*t == "(") as i32 - (*t == ")") as i32; depth > 0 }).any(|t| t == ",")
        };
        return after.starts_with(|c: char| c.is_ascii_uppercase()) || after == "{" || after == "[" || set_word || interval;
    }
    set_word || after.starts_with(|c: char| c.is_ascii_alphabetic()) || ["{", "[", "("].contains(&after)
}

/// A line's pieces with each word or sign of discrete maths as its LaTeX (\land for "and"), and
/// whether it has any. A mistake is given only when it has: any other line is not judged here.
fn sign_tokens(text: &str) -> R<(Vec<String>, bool)> {
    let mut source = String::new();
    for (at, c) in text.char_indices() {
        if c == '×' && joins_sets(&text[..at], &text[at + c.len_utf8()..]) {
            source.push_str(" times ");
        } else {
            source.push(c);
        }
    }
    let raw = tokenize(&source)?;
    let (mut out, mut found, mut word): (Vec<String>, bool, Option<String>) = (Vec::new(), false, None);
    let mut k = 0;
    while k < raw.len() {
        let t = raw[k].as_str();
        let next = raw.get(k + 1).map(|t| t.as_str());
        let before = k.checked_sub(1).map(|j| raw[j].as_str());
        let pair = next.map(|n| format!("{t}{}{n}", if is_letters(t) && is_letters(n) { " " } else { "" })).unwrap_or_default();
        // => is typed for "implies" by some and by slip for >= by others: it is asked, not guessed
        if pair == "=>" {
            return err("\"=>\" is not read here. For \"greater than or equal to\" type >=, and for the arrow of logic type implies.");
        }
        // V_in and x_(or) are names: letters, as before (90^circ and 2^integers are not)
        let alone = t == "circ" || signs::by_word(t).is_some_and(|s| s.kind == Kind::Alone);
        let bracketed = before == Some("(") && k >= 2 && raw[k - 2] == "_" && next == Some(")");
        let name = !alone && (matches!(before, Some("_") | Some("^")) || bracketed);
        if let Some(sign) = signs::by_word(&pair).filter(|_| !name) {
            out.push(sign.latex.into());
            found = true;
            k += 2;
            continue;
        }
        let latex = if name {
            None
        } else if let Some((_, latex)) = signs::BUILDERS.iter().find(|(w, _)| *w == t) {
            // (bar is also a unit of pressure: 2 bar)
            (t != "bar" || next == Some("(")).then_some(*latex)
        } else {
            signs::by_word(t).or_else(|| t.chars().next().and_then(signs::by_char)).filter(|s| match s.kind {
                Kind::Name => next == Some("("),
                _ => t != "in" || is_member_sign(&raw, k),
            }).map(|s| s.latex)
        };
        if let Some(latex) = latex {
            out.push(latex.into());
            found = true;
        } else if t.len() >= 2 && is_letters(t) {
            let pieces = split_word(t);
            // a run of letters that starts with no name of maths is a word of a sentence
            if t.len() >= 4 && pieces[0].len() == 1 {
                word.get_or_insert(t.to_string());
            }
            out.extend(pieces);
        } else {
            out.push(t.to_string());
        }
        k += 1;
    }
    if let Some(w) = word
        && found
        && !raw.iter().any(|t| t == "cases")
    {
        return err(format!("\"{w}\" is a word, not maths. To multiply letters, put spaces or * between them."));
    }
    Ok((out, found))
}

struct Parser {
    tokens: Vec<String>,
    i: usize,
    abs_open: i32,
    /// Reads the signs of discrete maths too. Off, everything below is calculus's own reading.
    signs: bool,
    /// In {x | x > 0}, before its bar: the next | ends that part, it does not open an |x|.
    bar_ends: bool,
    /// Has no logic but "or" and "and": then x = 2 or x = 3 is written with the word (`logic`).
    printed: bool,
    /// The product just read is "n choose k", in those words.
    chose: bool,
    /// How many brackets are open, and how many pieces have been read. Both have a limit: a line
    /// is read a second way when the first fails, and in brackets inside brackets that doubles.
    depth: u32,
    steps: u32,
    /// How many brackets were open at the integral sign whose dx has not come yet.
    integral_at: u32,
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
        Ok(Parser::of(tokens, false))
    }
    fn of(tokens: Vec<String>, signs: bool) -> Self {
        let logic = |t: &String| matches!(signs::by_latex(t).map(|s| s.kind), Some(Kind::Logic(_) | Kind::Before | Kind::Quantifier)) && t != "\\lor" && t != "\\land";
        let printed = signs && !tokens.iter().any(logic);
        Parser { tokens, i: 0, abs_open: 0, signs, bar_ends: false, printed, chose: false, depth: 0, steps: 0, integral_at: u32::MAX }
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
        let mut parts = vec![self.item()?];
        while self.eat(",") {
            parts.push(self.item()?);
        }
        if self.i < self.tokens.len() {
            return err(format!("Unexpected \"{}\".", said(self.peek().unwrap())));
        }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Node::List(parts) })
    }
    /// What the next piece does, when it is a sign of discrete maths.
    fn kind(&self) -> Option<Kind> {
        self.peek().filter(|t| self.signs && t.starts_with('\\')).and_then(signs::by_latex).map(|s| s.kind)
    }
    /// Tries a reading; when it fails, goes back to where it began.
    fn attempt(&mut self, read: impl FnOnce(&mut Self) -> R<Node>) -> Option<Node> {
        let before = (self.i, self.abs_open, self.bar_ends, self.chose);
        let node = read(self).ok();
        if node.is_none() {
            (self.i, self.abs_open, self.bar_ends, self.chose) = before;
        }
        node
    }
    /// What stands between two commas: a comparison or, in discrete maths, a statement.
    fn item(&mut self) -> R<Node> {
        if self.signs { self.logic(0) } else { self.relation() }
    }
    /// Statements joined by words, the loosest first: iff, implies, or, xor, and.
    fn logic(&mut self, level: u8) -> R<Node> {
        if level > signs::AND {
            return self.statement();
        }
        let mut left = self.logic(level + 1)?;
        loop {
            let arrow = level == signs::ARROW && self.peek() == Some("->");
            if !arrow && self.kind() != Some(Kind::Logic(level)) {
                return Ok(left);
            }
            let sign = self.next().unwrap();
            // p -> q -> r is p -> (q -> r); the others go from left to right
            let right = self.logic(if level == signs::ARROW { level } else { level + 1 })?;
            if arrow {
                left = Node::Rel { op: sign, left: b(left), right: b(right) };
                continue;
            }
            // between comparisons (x = 2 or x = 3) books print the word, not the sign of logic
            let sign = match sign.as_str() {
                "\\lor" if self.printed && compares(&left) && compares(&right) => PRINTED_OR.into(),
                "\\land" if self.printed && compares(&left) && compares(&right) => PRINTED_AND.into(),
                _ => sign,
            };
            left = Node::Join { sign, left: b(left), right: b(right) };
        }
    }
    /// One statement: a comparison, or one with "not", "forall x" or "exists x" before it.
    fn statement(&mut self) -> R<Node> {
        match self.kind() {
            Some(Kind::Before) => {
                let sign = self.next().unwrap();
                let arg = if sign == "\\therefore" { self.logic(0)? } else { self.statement()? };
                return Ok(Node::Before { sign, arg: b(arg) });
            }
            Some(Kind::Quantifier) => return self.quantified(),
            _ => {}
        }
        let left = self.relation()?;
        // f : A -> B
        if self.peek() == Some(":")
            && matches!(left, Node::Var(_) | Node::Sym(_) | Node::Sub { .. })
            && let Some(sets) = self.attempt(|p| {
                p.next();
                let from = p.sum(false)?;
                p.expect("->")?;
                Ok(Node::Rel { op: "->".into(), left: b(from), right: b(p.sum(false)?) })
            })
        {
            return Ok(Node::Join { sign: ":".into(), left: b(left), right: b(sets) });
        }
        // x + 0 = x for all x > 0: said after it (\; keeps the two apart on paper)
        if self.kind() == Some(Kind::Quantifier) {
            let right = self.quantified()?;
            return Ok(Node::Join { sign: "\\;".into(), left: b(left), right: b(right) });
        }
        Ok(left)
    }
    /// forall x ..., exists x in A ...: the letter, what it is taken from, and what is said of it.
    fn quantified(&mut self) -> R<Node> {
        let sign = self.next().unwrap();
        let letter = self.postfix()?;
        let mut arg = self.relation_from(letter)?;
        let more = self.starts_factor(self.peek()) || self.peek() == Some("|") && !self.bar_ends;
        if self.eat(":") {
            arg = Node::Join { sign: ":".into(), left: b(arg), right: b(self.logic(0)?) };
        } else if more || matches!(self.kind(), Some(Kind::Before) | Some(Kind::Quantifier)) {
            arg = Node::Join { sign: String::new(), left: b(arg), right: b(self.statement()?) };
        }
        Ok(Node::Before { sign, arg: b(arg) })
    }
    fn relation(&mut self) -> R<Node> {
        let left = self.sum(false)?;
        self.relation_from(left)
    }
    /// The rest of a comparison whose left side is read already.
    fn relation_from(&mut self, mut left: Node) -> R<Node> {
        loop {
            // (among statements the arrow joins them, looser than any comparison: see `logic`)
            if is_relation(self.peek()) && !(self.signs && self.peek() == Some("->")) {
                let op = self.next().unwrap();
                let right = self.sum(false)?;
                left = Node::Rel { op, left: b(left), right: b(right) };
                continue;
            }
            // a | b: the bar opened no |x| (`term` tried), so it is "divides"
            let bar = self.signs && self.peek() == Some("|") && self.abs_open == 0 && !self.bar_ends;
            if !bar && self.kind() != Some(Kind::Relation) {
                return Ok(left);
            }
            let sign = self.next().unwrap();
            let right = self.sum(false)?;
            left = Node::Join { sign: if bar { "\\mid".into() } else { sign }, left: b(left), right: b(right) };
        }
    }
    fn sum(&mut self, integral: bool) -> R<Node> {
        let mut term = self.term(integral)?;
        let mut left = term.clone();
        let (mut chose, mut only_chose, mut terms) = (self.chose, self.chose, 1);
        loop {
            let set = self.kind() == Some(Kind::Set);
            if !set && !(matches!(self.peek(), Some("+") | Some("-") | Some("+-")) && !(integral && ends_with_differential(&term))) {
                break;
            }
            let op = self.next().unwrap();
            term = self.term(integral)?;
            left = if set { Node::Join { sign: op, left: b(left), right: b(term.clone()) } } else { Node::Bin { op, left: b(left), right: b(term.clone()) } };
            chose |= self.chose;
            only_chose &= self.chose;
            terms += 1;
        }
        // n + 1 choose k: of n + 1 things, or n and then 1 choose k? Said aloud they are alike.
        if chose && !only_chose {
            return err(BRACKET_CHOOSE);
        }
        self.chose = chose && terms == 1;
        Ok(left)
    }
    fn starts_factor(&self, t: Option<&str>) -> bool {
        match t {
            None => false,
            Some(t) => {
                let c = t.chars().next().unwrap_or(' ');
                c.is_ascii_alphanumeric() || c == '.' || t == "(" || t == "[" || (t == "|" && self.abs_open == 0 && !self.bar_ends) || (self.signs && starts_with_sign(t))
            }
        }
    }
    fn term(&mut self, integral: bool) -> R<Node> {
        let left = self.product(integral);
        // (set again: brackets inside the product may have held a choose of their own)
        self.chose = matches!(&left, Ok((_, true)));
        left.map(|(node, _)| node)
    }
    /// A product, and whether it is "n choose k" typed in words.
    fn product(&mut self, integral: bool) -> R<(Node, bool)> {
        let dh = if integral { self.last_differential() } else { None };
        let mut left = if let Some(dh) = dh { dh } else { self.unary()? };
        loop {
            if integral && ends_with_differential(&left) {
                return Ok((left, false));
            }
            if integral && let Some(dh) = self.last_differential() {
                return Ok((Node::Mul { explicit: false, left: b(left), right: b(dh) }, false));
            }
            if self.signs {
                if self.eat("\\choose") {
                    return self.choose(left).map(|n| (n, true));
                }
                if self.kind() == Some(Kind::Product) {
                    let sign = self.next().unwrap();
                    let r = self.unary()?;
                    left = Node::Join { sign, left: b(left), right: b(r) };
                    continue;
                }
                // a |b| is a product; in a | b no second bar closes it, so it is left to `relation`
                if self.peek() == Some("|") && self.starts_factor(self.peek()) {
                    let Some(r) = self.attempt(|p| p.unary()) else { return Ok((left, false)) };
                    left = Node::Mul { explicit: false, left: b(left), right: b(r) };
                    continue;
                }
            }
            if self.eat("*") {
                let r = self.unary()?;
                left = Node::Mul { explicit: true, left: b(left), right: b(r) };
            } else if self.eat("/") {
                let mut r = self.unary()?;
                if self.peek() == Some("(") && is_called(&r, self.in_brackets()) || matches!(self.peek(), Some("(" | "[")) && same_function(&left, &r) {
                    r = Node::Mul { explicit: false, left: b(r), right: b(self.unary()?) };
                }
                left = Node::Frac { num: b(left), den: b(r) };
            } else if self.starts_factor(self.peek()) && !is_relation(self.peek()) {
                let r = self.unary()?;
                left = Node::Mul { explicit: false, left: b(left), right: b(r) };
            } else {
                return Ok((left, false));
            }
        }
    }
    /// n choose k, after the word. Each side must be one piece (n, 2n, (n + 1)): then nobody has
    /// to guess how much of the line it takes.
    fn choose(&mut self, top: Node) -> R<Node> {
        let mut bottom = self.unary()?;
        if matches!(bottom, Node::Num(_)) && self.peek().is_some_and(|t| t.len() == 1 && is_letters(t)) {
            bottom = Node::Mul { explicit: false, left: b(bottom), right: b(self.unary()?) };
        }
        let one_piece = |n: &Node| match n {
            Node::Num(_) | Node::Var(_) | Node::Sym(_) | Node::Sub { .. } | Node::Paren { .. } | Node::Pow { .. } => true,
            Node::Mul { explicit: false, left, right } => matches!((&**left, &**right), (Node::Num(_), Node::Var(_) | Node::Sym(_))),
            _ => false,
        };
        let more = self.starts_factor(self.peek()) || matches!(self.peek(), Some("*") | Some("/") | Some("\\choose")) || self.kind() == Some(Kind::Product);
        if more || !one_piece(&top) || !one_piece(&bottom) {
            return err(BRACKET_CHOOSE);
        }
        Ok(binom(&top, &bottom))
    }
    /// The dx, dh or d theta that starts k tokens on, and where it ends.
    fn differential(&self, k: usize) -> Option<(Node, usize)> {
        let t = self.peek_at(k)?;
        if DIFFERENTIALS.contains(&t) {
            return Some((Node::Sym(t.into()), k + 1));
        }
        let letter = self.peek_at(k + 1).filter(|_| t == "d")?;
        let greek = GREEK.contains(&letter);
        (greek || (letter.len() == 1 && is_letters(letter))).then(|| (Node::Sym(format!("d{}{letter}", if greek { "\\" } else { "" })), k + 2))
    }
    /// The dh that ends an integral (dx and the others of `DIFFERENTIALS` are one word, and need no
    /// care). Not the d h of int d h dx, which the integral goes on after.
    fn at_last_differential(&self) -> bool {
        // (int u dv/dx dx: a derivative begins with a dv too)
        if self.derivative().is_some() {
            return false;
        }
        let end = self.differential(0).filter(|_| self.peek() == Some("d")).map(|(_, end)| self.peek_at(end));
        end.is_some_and(|next| !self.starts_factor(next) && !matches!(next, Some("^" | "_" | "!" | "'")))
    }
    fn last_differential(&mut self) -> Option<Node> {
        let (dh, end) = self.differential(0).filter(|_| self.at_last_differential())?;
        self.i += end;
        Some(dh)
    }
    /// Is this piece straight under an integral sign, in no brackets of its own?
    fn in_integral(&self) -> bool {
        self.depth == self.integral_at.saturating_add(1)
    }
    /// The power in d^2 y or dx^2: a number or one letter.
    fn order(&self, k: usize) -> Option<(Node, usize)> {
        let t = self.peek_at(k + 1).filter(|_| self.peek_at(k) == Some("^"))?;
        let number = t.chars().all(|c| c.is_ascii_digit());
        (number || (t.len() == 1 && is_letters(t))).then(|| (if number { Node::Num(t.into()) } else { Node::Var(t.into()) }, k + 2))
    }
    /// One part of a derivative, k tokens on, with or without brackets.
    fn part_of_derivative(&self, k: usize, above: bool) -> Option<(Node, usize)> {
        if self.peek_at(k) != Some("(") {
            return self.bare_part(k, above);
        }
        let (part, end) = self.bare_part(k + 1, above)?;
        (self.peek_at(end) == Some(")")).then_some((part, end + 1))
    }
    /// Above the line d, dy or d^2 y; below it dx or dx^2.
    fn bare_part(&self, k: usize, above: bool) -> Option<(Node, usize)> {
        let to = |base: Node, exp: Node| Node::Pow { base: b(base), exp: b(exp) };
        if !above {
            let (dx, end) = self.differential(k)?;
            return Some(match self.order(end) {
                Some((n, end)) => (to(dx, n), end),
                None => (dx, end),
            });
        }
        if let Some(dy) = self.differential(k) {
            return Some(dy);
        }
        if self.peek_at(k) != Some("d") {
            return None;
        }
        let d = Node::Var("d".into());
        let Some((n, end)) = self.order(k + 1) else { return Some((d, k + 1)) };
        // the y of d^2 y is read like the one of dy
        let of = self.peek_at(end).filter(|t| GREEK.contains(t) || (t.len() == 1 && is_letters(t)));
        Some(match of {
            Some(y) => {
                let y = if GREEK.contains(&y) { Node::Sym(format!("\\{y}")) } else { Node::Var(y.into()) };
                (Node::Mul { explicit: false, left: b(to(d, n)), right: b(y) }, end + 1)
            }
            None => (to(d, n), end),
        })
    }
    /// dy/dx, d/dx, dh/dt or d^2 y/dx^2, when one starts here, and where it ends. It is one piece,
    /// however the rest of a product is read: 2x dy/dx is 2x times dy/dx, not 2x dy over dx.
    fn derivative(&self) -> Option<(Node, usize)> {
        let (num, end) = self.part_of_derivative(0, true)?;
        let (den, end) = self.part_of_derivative(end + 1, false).filter(|_| self.peek_at(end) == Some("/"))?;
        let more = matches!(self.peek_at(end), Some("^" | "_" | "!" | "'"));
        (!more).then(|| (Node::Frac { num: b(num), den: b(den) }, end))
    }
    fn unary(&mut self) -> R<Node> {
        if let Some((slope, tokens)) = self.derivative() {
            self.i += tokens;
            return Ok(slope);
        }
        // r = not p
        if self.signs && self.eat("\\lnot") {
            return Ok(Node::Before { sign: "\\lnot".into(), arg: b(self.unary()?) });
        }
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
            // 90^circ: degrees
            if self.signs && self.eat("\\circ") {
                return Ok(Node::Pow { base: b(base), exp: b(Node::Sym("\\circ".into())) });
            }
            let mut exp = self.unary()?;
            // e^f(x) is e to the f(x)
            let its = if let Node::Neg(a) = &exp { a } else { &exp };
            if self.peek() == Some("(") && has_letter(its, &|l| ["f", "g", "h"].contains(&l)) && is_called(its, self.in_brackets()) {
                exp = Node::Mul { explicit: false, left: b(exp), right: b(self.unary()?) };
            }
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
                let s = if let Some(name) = self.max_or_min() { name } else { self.primary()? };
                node = Node::Sub { base: b(node), sub: b(s) };
            } else {
                return Ok(node);
            }
        }
    }
    /// The max of x_max or x_(max): a name there, not the largest of what follows.
    fn max_or_min(&mut self) -> Option<Node> {
        let bracket = self.peek() == Some("(") && self.peek_at(2) == Some(")");
        let name = self.peek_at(bracket as usize).filter(|t| ["max", "min"].contains(t))?.to_string();
        self.i += if bracket { 3 } else { 1 };
        Some(Node::Sym(format!("\\{name}")))
    }
    /// The tokens between the bracket that comes next and the one that closes it.
    fn in_brackets(&self) -> &[String] {
        let after = &self.tokens[self.i + 1..];
        let mut open = 1;
        let end = after.iter().position(|t| {
            open += (t == "(") as i32 - (t == ")") as i32;
            open == 0
        });
        &after[..end.unwrap_or(after.len())]
    }
    /// A function without brackets has taken this much: does what comes next stand beside it?
    /// sin x (x + 1) is sin x times the brackets, and so it is with a number, a root, |x| or e^x
    /// there. But sin 2(x + 1) and sin b(x - c) are the sine of 2 or b times the brackets, sin f(x)
    /// is of f(x), and sin 2x y of all three.
    fn is_beside(&self, taken: &Node) -> bool {
        let next = self.peek().unwrap_or("");
        let is_a_letter = next.starts_with(|c: char| c.is_ascii_alphabetic()) && !["sqrt", "cbrt", "root", "abs"].contains(&next);
        if is_a_letter && !(next == "e" && self.peek_at(1) == Some("^")) {
            return false;
        }
        let mut last = taken;
        while let Node::Mul { right: a, .. } | Node::Neg(a) = last {
            last = a;
        }
        let inside: &[String] = if next == "(" { self.in_brackets() } else { &[] };
        if next == "(" && is_called(last, inside) {
            return false;
        }
        has_letter(taken, &|l| CHANGING.contains(&l) || inside.iter().any(|t| t == l))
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
        if open == '('
            && let Some(matrix) = matrix_in(&inner, "pmatrix")
        {
            return Ok(matrix);
        }
        Ok(Node::Paren { open, close, inner: b(inner) })
    }
    /// After a [, are the next brackets the rows of a matrix: [1, 2], [3, 4]] and nothing between
    /// them? One number alone, [[x]], is x in two brackets. Only looked at, not read: reading it
    /// both ways would double the work with every bracket inside another.
    fn at_rows(&self) -> bool {
        let (mut i, mut rows, mut comma) = (self.i, 0, false);
        while self.tokens.get(i).is_some_and(|t| t == "[") {
            let mut open = 0;
            let end = (i..self.tokens.len()).find(|k| {
                let t = self.tokens[*k].as_str();
                open += ["(", "[", "{"].contains(&t) as i32 - [")", "]", "}"].contains(&t) as i32;
                comma |= t == "," && open == 1;
                open == 0
            });
            let Some(end) = end else { return false };
            rows += 1;
            match self.tokens.get(end + 1).map(|t| t.as_str()) {
                Some("]") => return self.tokens[end] == "]" && (rows > 1 || comma),
                Some(",") => i = end + 2,
                _ => return false,
            }
        }
        false
    }
    /// A matrix after its first [: a row in brackets, a comma, and the next row.
    fn matrix(&mut self) -> R<Node> {
        let mut rows: Vec<Vec<String>> = Vec::new();
        loop {
            self.expect("[")?;
            let cells = match self.group_inner("]")? {
                Node::List(cells) => cells,
                one => vec![one],
            };
            if !cells.iter().all(|c| bars_stand(c, true)) {
                return err(LONE_BAR);
            }
            rows.push(cells.iter().map(to_latex).collect());
            if !self.eat(",") {
                break;
            }
        }
        self.expect("]")?;
        let columns = rows[0].len();
        if let Some(k) = rows.iter().position(|r| r.len() != columns) {
            let s = if columns == 1 { "" } else { "s" };
            return err(format!("Row 1 of the matrix has {columns} column{s} and row {} has {}. Every row needs as many.", k + 1, rows[k].len()));
        }
        let rows: Vec<String> = rows.iter().map(|r| r.join(" & ")).collect();
        Ok(Node::Sym(format!("\\begin{{bmatrix}} {} \\end{{bmatrix}}", rows.join(" \\\\ "))))
    }
    /// Everything up to the closing bracket, with its commas.
    fn relation_list(&mut self) -> R<Node> {
        if !self.signs {
            return self.items();
        }
        // inside brackets the bars of |x| and {x | x > 0} start afresh
        let outside = (std::mem::take(&mut self.abs_open), std::mem::take(&mut self.bar_ends));
        let inner = self.items();
        (self.abs_open, self.bar_ends) = outside;
        inner
    }
    fn items(&mut self) -> R<Node> {
        let mut parts = vec![self.item()?];
        while self.eat(",") {
            parts.push(self.item()?);
        }
        Ok(if parts.len() == 1 { parts.pop().unwrap() } else { Node::List(parts) })
    }
    fn group_inner(&mut self, close: &str) -> R<Node> {
        let inner = self.relation_list()?;
        self.expect(close)?;
        Ok(inner)
    }
    /// A set, after its {: {}, {1, 2, 3}, {x | x > 0} or {x : x > 0}.
    fn set(&mut self) -> R<Node> {
        let set = |inner: Node| Node::Paren { open: '{', close: '}', inner: b(inner) };
        if self.eat("}") {
            return Ok(set(Node::List(vec![])));
        }
        let built = self.attempt(|p| {
            let outside = (std::mem::take(&mut p.abs_open), std::mem::replace(&mut p.bar_ends, true));
            let left = p.items()?;
            let sign = if p.eat("|") { "\\mid" } else { p.expect(":")?; ":" };
            p.bar_ends = false;
            let right = p.items()?;
            p.expect("}")?;
            (p.abs_open, p.bar_ends) = outside;
            Ok(set(Node::Join { sign: sign.into(), left: b(left), right: b(right) }))
        });
        match built {
            Some(set) => Ok(set),
            None => self.group('{', '}'),
        }
    }
    /// A sign where a letter, a number or a bracket could stand.
    fn sign(&mut self, latex: &str) -> R<Node> {
        match latex {
            "\\binom" => {
                self.expect("(")?;
                let top = self.sum(false)?;
                self.expect(",")?;
                let bottom = self.sum(false)?;
                self.expect(")")?;
                Ok(binom(&top, &bottom))
            }
            "\\overline" | "\\bar" => {
                let name = &latex[1..];
                if !self.eat("(") {
                    return err(format!("Write {name} with brackets: {name}(A)."));
                }
                let inner = self.group_inner(")")?;
                Ok(Node::Sym(format!("{latex}{{{}}}", to_latex(&inner))))
            }
            _ => match signs::by_latex(latex) {
                Some(s) if s.kind == Kind::Alone => Ok(Node::Sym(latex.into())),
                Some(s) if s.kind == Kind::Name => Ok(Node::Fn { name: s.words[0].into(), power: None, arg: b(self.primary()?), base: None }),
                _ => err(format!("\"{}\" needs something before it.", said(latex))),
            },
        }
    }
    fn primary(&mut self) -> R<Node> {
        // (without a limit, a few hundred brackets inside one another would end the program)
        self.steps += self.signs as u32;
        if self.steps > 20_000 || self.depth == if self.signs { 25 } else { 100 } {
            return err("This line has too many brackets inside one another to be read.");
        }
        self.depth += 1;
        let node = self.one();
        self.depth -= 1;
        node
    }
    /// One letter, number, sign or bracket with what is in it.
    fn one(&mut self) -> R<Node> {
        let Some(t) = self.next() else { return err("The equation ends too early.") };
        if self.signs {
            if t.len() > 1 && t.starts_with('\\') {
                return self.sign(&t);
            }
            if t == "{" {
                return self.set();
            }
            // a equiv b (mod n)
            if t == "(" && self.eat("\\bmod") {
                let n = self.sum(false)?;
                self.expect(")")?;
                return Ok(Node::Sym(format!("\\pmod{{{}}}", to_latex(&n))));
            }
            // (n choose k): the sign has brackets of its own
            if t == "(" {
                let group = self.group('(', ')')?;
                return Ok(match group {
                    Node::Paren { inner, .. } if self.chose && matches!(&*inner, Node::Sym(s) if s.starts_with("\\binom")) => *inner,
                    group => group,
                });
            }
        }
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
            "[" if self.at_rows() => return self.matrix(),
            "(" => return self.group('(', ')'),
            "[" => return self.group('[', ']'),
            "{" => return self.group('{', '}'),
            "|" => {
                self.abs_open += 1;
                let inner = self.sum(false)?;
                self.expect("|")?;
                self.abs_open -= 1;
                return Ok(matrix_in(&inner, "vmatrix").unwrap_or_else(|| Node::Abs(b(inner))));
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
                    if !bars_stand(&value, false) {
                        return err(LONE_BAR);
                    }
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
                    if under.as_ref().and_then(first_sign).is_some_and(|s| s != "degrees") {
                        return err("Under lim, write what the letter goes to, as in lim_(x -> 2).");
                    }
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
                let outside = std::mem::replace(&mut self.integral_at, self.depth);
                let body = self.sum(true);
                self.integral_at = outside;
                Some(body?)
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
                && !self.is_beside(&arg)
                && !FUNCTIONS.contains(&self.peek().unwrap())
                && large_latex(self.peek().unwrap()).is_none()
                && !DIFFERENTIALS.contains(&self.peek().unwrap())
                && self.derivative().is_none()
                && !(self.in_integral() && self.at_last_differential())
            {
                let r = self.unary()?;
                arg = Node::Mul { explicit: false, left: b(arg), right: b(r) };
            }
            return Ok(Node::Fn { name: alias(&t).into(), power: power.map(b), arg: b(arg), base: base.map(b) });
        }
        if GREEK.contains(&t.as_str()) {
            // Delta x is one letter, the change in x, so that Delta y/Delta x has all of it below
            let of = self.peek().filter(|x| t == "Delta" && !["e", "pi", "Delta"].contains(x) && (GREEK.contains(x) || x.len() == 1 && is_letters(x)));
            if let Some(name) = of.map(|x| format!("Delta {x}")) {
                self.next();
                return Ok(Node::Var(name));
            }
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
        // (pi/2^-: the side of all of it)
        if self.peek() == Some("^") && matches!(self.peek_at(1), Some("+") | Some("-")) {
            self.next();
            let s = self.next().unwrap();
            target = Node::Pow { base: b(target), exp: b(Node::Sym(s)) };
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
        let condition = self.item()?;
        if !bars_stand(&condition, true) {
            return err(LONE_BAR);
        }
        Ok(format!("{lead}{}", to_latex(&condition)))
    }
}

pub(crate) const PRINTED_OR: &str = "\\text{ or }";
pub(crate) const PRINTED_AND: &str = "\\text{ and }";
/// A comparison, or several joined by a printed "or" or "and".
fn compares(n: &Node) -> bool {
    match n {
        Node::Rel { op, .. } => op != "->",
        Node::Join { sign, .. } => sign == PRINTED_OR || sign == PRINTED_AND,
        Node::Paren { inner, .. } => compares(inner),
        _ => false,
    }
}

const BRACKET_CHOOSE: &str = "Put brackets around each side of choose, as in (n + 1) choose k, and around the whole of it: (n choose k) + 1.";

fn binom(top: &Node, bottom: &Node) -> Node {
    Node::Sym(format!("\\binom{{{}}}{{{}}}", to_latex(strip(top)), to_latex(strip(bottom))))
}
/// A piece as it was typed: the word for a sign's LaTeX.
fn said(token: &str) -> &str {
    match signs::by_latex(token) {
        Some(s) => s.words[0],
        None => signs::BUILDERS.iter().find(|(_, latex)| *latex == token).map_or(token, |(word, _)| word),
    }
}
/// A sign that can begin a factor: 2 integers, 3 binom(n, k).
fn starts_with_sign(token: &str) -> bool {
    ["\\binom", "\\overline", "\\bar"].contains(&token) || signs::by_latex(token).is_some_and(|s| matches!(s.kind, Kind::Alone | Kind::Name))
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

/// Would the last letters of one piece and the first of the next be read as one name: the x after
/// \pi, the u after m (mu), the x after m a (max)? Not 20 in or 30 deg: what those are is told
/// from what is beside them when they are read.
fn joins_to_a_name(left: &str, right: &str) -> bool {
    let letter = |c: char| c.is_ascii_alphabetic();
    let (before, after) = (left.trim_end_matches(letter), right.trim_start_matches(letter));
    let (last, first) = (&left[before.len()..], &right[..right.len() - after.len()]);
    if last.is_empty() || first.is_empty() {
        return false;
    }
    let word = format!("{last}{first}");
    before.ends_with('\\') || (word != "in" && signs::by_word(&word).is_some_and(|s| s.kind != Kind::Name)) || split_word(&word).iter().any(|piece| piece.len() > 1)
}

pub fn to_latex(n: &Node) -> String {
    match n {
        Node::Var(v) if v.starts_with("Delta ") => {
            let x = &v["Delta ".len()..];
            format!("\\Delta{}{x}", if GREEK.contains(&x) { "\\" } else { " " })
        }
        Node::Num(v) | Node::Var(v) | Node::Sym(v) => v.clone(),
        Node::List(items) => items.iter().map(to_latex).collect::<Vec<_>>().join(", "),
        Node::Rel { op, left, right } => format!("{} {} {}", to_latex(left), relation_latex(op).unwrap_or(op), to_latex(right)),
        Node::Join { sign, left, right } => format!("{} {sign} {}", to_latex(left), to_latex(right)),
        Node::Before { sign, arg } => format!("{sign} {}", to_latex(arg)),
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
            if changes_with(r).is_some() {
                return format!("{left}\\,{right}");
            }
            format!("{left}{}{right}", if joins_to_a_name(&left, &right) { " " } else { "" })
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
                "log", "exp", "max", "min", "gcd", "deg", "det", "Pr",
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
    read(without_full_stop(text.trim()))
}

/// A line with a word or sign of discrete maths in it is read with them. Any other line is read
/// as calculus, exactly as if they did not exist; only one that cannot be read so is tried with
/// what needs no word: {x | x > 0}, {}, a | b and f : A -> B.
fn read(text: &str) -> R<Node> {
    let mut calculus = Parser::new(text)?;
    let (tokens, found) = sign_tokens(text)?;
    let mut signs = Parser::of(tokens, true);
    if found {
        let node = signs.parse()?;
        return if bars_stand(&node, true) { Ok(node) } else { err(LONE_BAR) };
    }
    let node = calculus.parse();
    if node.is_err() {
        let other = signs.parse();
        // when neither can read it, calculus says what is wrong, unless it is a set that fails
        if other.as_ref().map_or(text.contains('{') && signs.i > calculus.i, |n| bars_stand(n, true)) {
            return other;
        }
    }
    node
}

const LONE_BAR: &str = "A | here has no partner. An absolute value is written |x|; \"divides\" is a statement of its own, such as 3 | 12.";

/// Does every single | stand where it can mean something: "divides" (3 | 12, alone or joined to
/// other statements), "such that" (in a set) or "given" (P(A | B))? Anywhere else, as in
/// y = 2|x - 3, it is the bar of an |x| whose other bar was forgotten.
fn bars_stand(n: &Node, statement: bool) -> bool {
    match n {
        Node::Join { sign, left, right } if sign == "\\mid" => statement && !has_calculus(left, true) && !has_calculus(right, false) && bars_stand(left, false) && bars_stand(right, false),
        Node::Join { sign, left, right } if matches!(sign.as_str(), "" | "\\;" | ":") || sign == PRINTED_OR || sign == PRINTED_AND || matches!(signs::by_latex(sign).map(|s| s.kind), Some(Kind::Logic(_))) => {
            bars_stand(left, statement) && bars_stand(right, statement)
        }
        Node::Before { arg, .. } => bars_stand(arg, statement),
        Node::List(parts) => parts.iter().all(|p| bars_stand(p, statement)),
        Node::Paren { open: '(', inner, .. } => bars_stand(inner, statement),
        // the first bar of {x | 2 | x} is the set's own
        Node::Paren { open: '{', inner, .. } => match &**inner {
            Node::Join { sign, left, right } if sign == "\\mid" => bars_stand(left, false) && bars_stand(right, true),
            inner => bars_stand(inner, true),
        },
        // (Pr is a name of its own)
        Node::Fn { name, arg, .. } if name == "Pr" && let Node::Paren { open: '(', inner, .. } = &**arg && let Node::Join { sign, left: event, right: given } = &**inner && sign == "\\mid" => {
            is_event(event) && is_event(given) && bars_stand(event, false) && bars_stand(given, false)
        }
        // P(A | B), P(X = 2 | Y = 3): what is said of events, which have capital letters
        Node::Mul { left, right, .. } if let Node::Paren { open: '(', inner, .. } = &**right && let Node::Join { sign, left: event, right: given } = &**inner && sign == "\\mid" => {
            is_event(leftmost(left)) && is_event(event) && is_event(given) && bars_stand(event, false) && bars_stand(given, false)
        }
        // the sum over every d that divides n
        Node::Large { latex, sub, sup, body } if latex == "\\sum" || latex == "\\prod" => {
            sub.as_ref().is_none_or(|s| bars_stand(s, true)) && [sup, body].into_iter().flatten().all(|p| bars_stand(p, false))
        }
        n => n.parts().into_iter().all(|p| bars_stand(p, false)),
    }
}
/// Written with a capital letter: A, \overline{A}, X = 2.
fn is_event(n: &Node) -> bool {
    to_latex(n).trim_start_matches(['\\', '(', '{']).trim_start_matches("overline{").starts_with(|c: char| c.is_ascii_uppercase())
}
/// The first piece of a product: P of P(A | B).
fn leftmost(mut n: &Node) -> &Node {
    while let Node::Mul { left, .. } = n {
        n = left;
    }
    n
}
/// Something no whole number is written with: a limit, an integral, sin, ln, dx, infinity. On the
/// left of a bar also an equals sign or an |x|: in y = 2|x and |x| + 3|x a bar was forgotten.
fn has_calculus(n: &Node, before_bar: bool) -> bool {
    let own = match n {
        Node::Lim { .. } | Node::Sqrt { .. } => true,
        Node::Sym(s) => s == "\\infty" || DIFFERENTIALS.contains(&s.as_str()),
        Node::Large { latex, .. } => before_bar || latex != "\\sum" && latex != "\\prod",
        Node::Fn { name, .. } => signs::by_word(name).is_none(),
        Node::Rel { .. } | Node::Abs(_) => before_bar,
        _ => false,
    };
    own || n.parts().into_iter().any(|p| has_calculus(p, before_bar))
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
    let tree = read(source)?;
    Ok(collapse_spaces(&to_latex(&tree)))
}

// ---------- LaTeX -> plain text ----------

fn latex_word(name: &str) -> Option<&'static str> {
    Some(match name {
        "cdot" | "ast" => "*",
        "div" => "/",
        "pm" => "+-",
        "mp" => "-+",
        "le" | "leq" => "<=",
        "ge" | "geq" => ">=",
        "ne" | "neq" => "!=",
        "to" | "rightarrow" | "longrightarrow" => "->",
        "infty" => "inf",
        "approx" => "~=",
        "ldots" | "cdots" | "dots" => "...",
        "quad" | "qquad" | "," | ";" | ":" | " " => " ",
        "lt" => "<",
        "gt" => ">",
        "prime" => "'",
        "lbrace" | "{" => "{",
        "rbrace" | "}" => "}",
        "lbrack" => "[",
        "rbrack" => "]",
        "|" | "lvert" | "rvert" | "vert" => "|",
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
    GREEK.contains(&s) || SYMBOL_WORDS.contains(&s) || s == "infinity" || s == "circ" || signs::by_word(s).is_some_and(|s| s.kind == Kind::Alone)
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
        let n = name.as_str();
        if ["sqrt", "cbrt", "abs", "root", "binom", "overline", "bar"].contains(&n) || FUNCTIONS.contains(&n) || signs::by_word(n).is_some_and(|s| s.kind == Kind::Name) {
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

/// Letters that are not constants as a rule: once sin has one of them, it has all that it takes.
const CHANGING: &[&str] = &["x", "y", "z", "t", "u", "v", "w", "r", "s", "theta", "phi", "alpha", "beta", "gamma"];

fn has_letter(n: &Node, test: &dyn Fn(&str) -> bool) -> bool {
    match n {
        Node::Var(l) | Node::Sym(l) => test(l.trim_start_matches('\\')),
        _ => n.parts().into_iter().any(|p| has_letter(p, test)),
    }
}

/// The letter of f, f', f_1 or f^2, without the \ of a Greek one.
fn name_of(letter: &Node) -> Option<&str> {
    let mut head = letter;
    while let Node::Prime(a) | Node::Sub { base: a, .. } | Node::Pow { base: a, .. } = head {
        head = a;
    }
    let (Node::Var(name) | Node::Sym(name)) = head else { return None };
    Some(name.trim_start_matches('\\'))
}

/// E(X)/E(Y): a capital or Greek letter that has brackets above the line is a function, and has
/// its brackets below it too. (With a small letter, a(b + c)/a, it can as well be a number.)
fn same_function(above: &Node, letter: &Node) -> bool {
    let Node::Mul { explicit: false, left, right } = above else { return false };
    let mut before = &**left;
    while let Node::Mul { right, .. } | Node::Neg(right) = before {
        before = right;
    }
    let brackets = if let Node::Pow { base, .. } = &**right { base } else { right };
    let capital = |n: &str| n.len() == 1 && n.starts_with(|c: char| c.is_ascii_uppercase()) || GREEK.contains(&n) && n != "pi";
    matches!(&**brackets, Node::Paren { open: '(' | '[', .. }) && !matches!(letter, Node::Pow { .. }) && name_of(letter).is_some_and(|n| capital(n) && name_of(before) == Some(n))
}

/// After a division sign, are the brackets that follow this letter part of it? f(x)/g(x) is f of x
/// over g of x; but 1/x(x + 1) is 1/x times x + 1, as 1/2x is half of x, and in the difference
/// quotient 1/h(f(x + h) - f(x)) h is a number.
fn is_called(letter: &Node, inside: &[String]) -> bool {
    let Some(name) = name_of(letter) else { return false };
    if ["f", "g"].contains(&name) {
        return true;
    }
    let one = if let [one] = inside { one.as_str() } else { "" };
    if matches!(letter, Node::Pow { .. }) || !(name.len() == 1 || GREEK.contains(&name)) || ["e", "pi", one].contains(&name) {
        return false;
    }
    let usual = ["h", "F", "G", "H", "P", "Q"].contains(&name);
    let x = ["x", "y", "z", "t", "n", "k", "r", "s", "u", "v", "w", "theta"].contains(&one);
    let single = !one.is_empty() && (is_letters(one) || is_digits(one));
    x || usual && (single || inside.iter().any(|t| signs::by_latex(t).is_some()))
}

fn wrap(text: &str) -> String {
    let s = text.trim();
    if s == "+" || s == "-" || is_atom(s) {
        s.to_string()
    } else {
        format!("({s})")
    }
}

/// What stands in the round brackets that this LaTeX starts with.
fn read_brackets(latex: &str) -> Option<String> {
    let rest = latex.trim_start();
    let inner = rest.strip_prefix("\\left").map_or(rest, str::trim_start).strip_prefix('(')?;
    let mut open = 1;
    let end = inner.char_indices().find(|(_, c)| {
        open += (*c == '(') as i32 - (*c == ')') as i32;
        open == 0
    })?;
    Some(inner[..end.0].trim_end_matches("\\right").to_string())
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

/// The sign of discrete maths whose LaTeX starts with the command `name` (read up to `i`), and
/// where it ends: \mathbb{Z}, \not\subset and \operatorname{lcm} take the next piece as well.
fn sign_at(src: &[char], name: &str, i: usize) -> R<Option<(&'static signs::Sign, usize)>> {
    let (latex, end) = match name {
        "mathbb" | "operatorname" => {
            let (arg, a) = read_arg(src, i)?;
            (format!("\\{name}{{{}}}", arg.trim()), a)
        }
        "not" => {
            let (arg, a) = read_arg(src, i)?;
            (format!("\\not{}", arg.trim()), a)
        }
        // \exists! is one sign: there is exactly one
        "exists" if src.get(i) == Some(&'!') => ("\\exists!".into(), i + 1),
        _ => (format!("\\{name}"), i),
    };
    Ok(signs::by_latex(&latex).map(|s| (s, end)))
}

/// The cells of a matrix in LaTeX, row by row, from after its \begin{...}, and where its \end{...}
/// ends. None when a cell is empty or the rows are not equally long: that cannot be typed.
fn matrix_cells(src: &[char], from: usize) -> Option<(Vec<Vec<String>>, usize)> {
    let mut rows = vec![vec![String::new()]];
    let (mut braces, mut inside) = (0, 0);
    let mut i = from;
    while i < src.len() {
        let is = |word: &str| src[i..].iter().take(word.len()).copied().eq(word.chars());
        let mut taken = 1;
        if is("\\end") {
            if inside == 0 {
                let end = read_arg(src, i + 4).ok()?.1;
                if rows.len() > 1 && rows.last()?.iter().all(|c| c.trim().is_empty()) {
                    rows.pop(); // (a \\ after the last row)
                }
                let even = rows.iter().all(|r| r.len() == rows[0].len() && r.iter().all(|c| !c.trim().is_empty()));
                return even.then_some((rows, end));
            }
            inside -= 1;
        } else if is("\\begin") {
            inside += 1;
        } else if braces == 0 && inside == 0 && is("\\\\") {
            rows.push(vec![String::new()]);
            i += 2;
            continue;
        } else if braces == 0 && inside == 0 && src[i] == '&' {
            rows.last_mut()?.push(String::new());
            i += 1;
            continue;
        } else if src[i] == '\\' {
            taken = 2; // (\{ and \& are signs)
        }
        braces += (src[i] == '{') as i32 - (src[i] == '}') as i32;
        rows.last_mut()?.last_mut()?.extend(&src[i..(i + taken).min(src.len())]);
        i += taken;
    }
    None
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
            if let Some((sign, end)) = sign_at(&src, n, i)? {
                i = end;
                let word = sign.words[0];
                match sign.kind {
                    Kind::Alone | Kind::Name => {
                        if out.ends_with(|c: char| c.is_ascii_alphanumeric() || c == ')') {
                            out.push(' ');
                        }
                        out += word;
                        if src.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '(' && sign.kind == Kind::Alone) {
                            out.push(' ');
                        }
                    }
                    _ if word == "divides" => out += " | ",
                    _ if word == "times" => {
                        let after = latex_to_plain_checked(&slice(&src, i, src.len())).unwrap_or_default();
                        out += if joins_sets(&out, &after) { " times " } else { " * " };
                    }
                    _ => out += &format!(" {word} "),
                }
            } else if ["pmod", "overline", "bar"].contains(&n) {
                let (arg, a) = read_arg(&src, i)?;
                let inner = latex_to_plain_checked(&arg)?;
                out += &if n == "pmod" { format!(" (mod {inner})") } else { format!("{}{n}({inner})", if ends_alnum(&out) { " " } else { "" }) };
                i = a;
            } else if n == "not" && slice(&src, i, src.len()).trim_start().starts_with('=') {
                i = read_arg(&src, i)?.1;
                out += " != ";
            } else if let Some(w) = match n {
                "colon" => Some(" : "),
                "nexists" => Some(" not exists "),
                "choose" => Some(" choose "),
                _ => None,
            } {
                out += w;
            } else if ["frac", "dfrac", "tfrac", "cfrac", "nicefrac"].contains(&n) {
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
                let same = || same_function(&parse_plain(&top).ok()?, &parse_plain(&bottom).ok()?).then_some(());
                let called = || {
                    let brackets = read_brackets(&rest)?;
                    let inside = Parser::new(&latex_to_plain_checked(&brackets).ok()?).ok()?.tokens;
                    Some(is_called(&parse_plain(&bottom).ok()?, &inside))
                };
                let beside = out.trim_end().ends_with('/')
                    || called() == Some(true)
                    || rest.trim_start().trim_start_matches("\\left").starts_with(['(', '[']) && same().is_some()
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
            } else if ["binom", "dbinom", "tbinom"].contains(&n) {
                let (top, a) = read_arg(&src, i)?;
                let (bottom, bb) = read_arg(&src, a)?;
                if ends_alnum(&out) {
                    out.push(' ');
                }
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
                if n == "begin"
                    && (MATRICES.contains(&env.as_str()) || env == "matrix")
                    && let Some((rows, end)) = matrix_cells(&src, a)
                {
                    let row = |r: &Vec<String>| Ok(format!("[{}]", r.iter().map(|c| latex_to_plain_checked(c)).collect::<R<Vec<_>>>()?.join(", ")));
                    let typed = format!("[{}]", rows.iter().map(row).collect::<R<Vec<_>>>()?.join(", "));
                    out += &match env.as_str() {
                        "pmatrix" => format!("({typed})"),
                        "vmatrix" => format!("|{typed}|"),
                        _ => typed,
                    };
                    i = end;
                    continue;
                }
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
                // floor(x) and ceil(x), as they are typed (written as the words "lfloor x
                // rfloor" they could not be read back)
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
                if ["cdot", "le", "leq", "ge", "geq", "ne", "neq", "to", "approx", "pm"].contains(&n) {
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
            if signs::by_latex(group.trim()).is_some() {
                // {\in}: braces around a sign only change the space beside it
                out += &format!(" {value} ");
            } else if rest.trim_start().starts_with(['_', '^']) || (after_function(&out) && has_division(&value)) {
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

/// The typed form of an equation, or None when typing it would not give the same equation again
/// (\hat{x} reads as "hat x", which types h, a, t and x): then its LaTeX must be shown instead.
pub fn typed_form(latex: &str) -> Option<String> {
    let typed = latex_to_plain_checked(latex).ok()?;
    let again = plain_to_latex(&typed).ok()?;
    let same = bare(&latex_to_plain_checked(&again).ok()?) == bare(&typed);
    (same && !typing_loses(latex)).then_some(typed)
}
/// Does typed text leave something of this equation out: a hat, bold letters, words set upright?
pub fn typing_loses(latex: &str) -> bool {
    let read = |c: &String| ["lfloor", "rfloor", "lceil", "rceil"].contains(&c.as_str());
    let again = plain_to_latex(&latex_to_plain(latex)).unwrap_or_default();
    !unread_commands(latex).iter().all(read) || set_apart(latex) != set_apart(&again)
}
/// Typed text without what makes no difference to the maths: spaces, the * of a * b (which comes
/// back as ab), the full stop of a sentence, and the brackets of (-a)/b (which is -a/b).
fn bare(typed: &str) -> String {
    let mut s = typed.replace([' ', '*'], "");
    s.truncate(s.trim_end_matches(['.', ',', ';']).len());
    let c = chars(&s);
    let mut out = String::new();
    let mut dropped = Vec::new();
    for (i, ch) in c.iter().enumerate() {
        if *ch == '(' && c.get(i + 1) == Some(&'-') && (i == 0 || "([{,=<>;|".contains(c[i - 1])) {
            let mut open = 0;
            let end = (i..c.len()).find(|k| {
                open += (c[*k] == '(') as i32 - (c[*k] == ')') as i32;
                open == 0
            });
            if let Some(end) = end.filter(|k| c.get(k + 1) == Some(&'/')) {
                dropped.extend([i, end]);
            }
        }
        if !dropped.contains(&i) {
            out.push(*ch);
        }
    }
    out
}

/// Words set upright, bold letters, boxes and environments, in order. Typed text writes few of
/// them, so one that is not there afterwards was lost.
fn set_apart(latex: &str) -> Vec<String> {
    let src = chars(latex);
    let mut out = Vec::new();
    for m in crate::re(r"\\([A-Za-z]+)").captures_iter(latex) {
        let style = match &m[1] {
            "text" | "mbox" | "hbox" | "textrm" | "textnormal" | "mathrm" | "operatorname" => "",
            s @ ("textit" | "textbf" | "mathbf" | "underline" | "boxed" | "fbox" | "overbrace" | "underbrace" | "begin") => s,
            _ => continue,
        };
        let at = latex[..m.get(0).unwrap().end()].chars().count();
        let arg = collapse_spaces(&read_arg(&src, at).map(|(a, _)| a).unwrap_or_default());
        // names of functions are always upright, and the d of dx loses nothing in italics
        let known = arg.is_empty() || FUNCTIONS.contains(&arg.as_str()) || ["d", "e", "i"].contains(&arg.as_str()) || signs::by_word(&arg).is_some_and(|s| s.kind == Kind::Name);
        if (style.is_empty() && known) || (style == "begin" && arg == "cases") {
            continue;
        }
        let blank = style == "underline" && latex_to_plain(&arg).trim().is_empty();
        out.push(if blank { "blank".into() } else { format!("{style} {arg}") });
    }
    out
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

    /// The sign was lost (x->0+) or went to the function (x->2- |x - 2|).
    #[test]
    fn a_limit_keeps_its_side() {
        for (plain, latex) in [
            ("lim x->2- |x-2|/(x-2)", "\\lim_{x \\to 2^{-}} \\frac{|x - 2|}{x - 2}"),
            ("lim x->0+ 1/x", "\\lim_{x \\to 0^{+}} \\frac{1}{x}"),
            ("lim_(x->0+) 1/x", "\\lim_{x \\to 0^{+}} \\frac{1}{x}"),
            ("lim_(x -> -1-) 1/x", "\\lim_{x \\to -1^{-}} \\frac{1}{x}"),
            ("lim x->a+ f(x)", "\\lim_{x \\to a^{+}} f(x)"),
            ("lim x->0^+ 1/x", "\\lim_{x \\to 0^{+}} \\frac{1}{x}"),
            // the limit of -x, as before
            ("lim x->2 -x", "\\lim_{x \\to 2} -x"),
            ("lim x->2 - x", "\\lim_{x \\to 2} -x"),
            ("lim h->0 (x+h)", "\\lim_{h \\to 0} (x + h)"),
        ] {
            assert_eq!(plain_to_latex(plain).as_deref(), Ok(latex), "typing {plain}");
        }
        let half = plain_to_latex("lim x->pi/2- tan x").unwrap();
        assert!(half.contains("\\pi") && half.contains("^{-}} \\tan"), "{half}");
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
        // the typed forms themselves, as a screen reader user hears them letter by letter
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
/// name, but never worked out as numbers.
pub fn unread_commands(latex: &str) -> Vec<String> {
    const OTHER: &[&str] = &[
        "frac", "dfrac", "tfrac", "cfrac", "nicefrac", "sqrt", "text", "mbox", "hbox", "textrm", "textnormal", "textit", "mathrm",
        "operatorname", "mathbf", "mathit", "textbf", "textcolor", "colorbox", "color", "hspace", "vspace", "phantom", "hphantom",
        "vphantom", "underline", "boxed", "fbox", "overbrace", "underbrace", "begin", "end", "left", "right", "displaystyle",
        "textstyle", "scriptstyle", "scriptscriptstyle", "limits", "nolimits", "in", "cdot", "times", "div", "pm", "mp", "le", "leq",
        "ge", "geq", "ne", "neq", "to", "rightarrow", "longrightarrow", "infty", "approx", "circ", "ldots", "cdots", "dots", "quad",
        "qquad", "lt", "gt", "ast", "prime", "lbrace", "rbrace", "lbrack", "rbrack", "mid", "lvert", "rvert", "vert", "int",
        "integral", "iint", "iiint", "oint", "sum", "prod", "binom", "dbinom", "tbinom", "choose", "pmod", "overline", "bar", "colon", "nexists",
    ];
    let mut out: Vec<String> = Vec::new();
    // \mathbb{Z} and \not\subset are one sign each, though \mathbb and \not alone say nothing
    let latex = crate::re(r"\\mathbb\s*(?:\{\s*[A-Za-z]\s*\}|[A-Za-z])|\\not\s*(?:\\[A-Za-z]+|=)").replace_all(latex, |c: &regex::Captures| {
        let sign: String = c[0].split_whitespace().collect();
        let sign = crate::re(r"^\\mathbb([A-Za-z])$").replace(&sign, "\\mathbb{$1}").to_string();
        if sign == "\\not=" || signs::by_latex(&sign).is_some() { " ".into() } else { c[0].to_string() }
    });
    for m in crate::re(r"\\([A-Za-z]+)").captures_iter(&latex) {
        let c = m[1].to_string();
        let known = OTHER.contains(&c.as_str())
            || signs::by_latex(&m[0]).is_some()
            || FUNCTIONS.contains(&c.as_str())
            || GREEK.contains(&c.as_str())
            || ["big", "Big", "bigg", "Bigg"].iter().any(|b| c == *b || [format!("{b}l"), format!("{b}r"), format!("{b}m")].contains(&c));
        if !known && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

// ---------- where a function applies: an interval after it ----------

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
        Node::Rel { left, right, .. } | Node::Bin { left, right, .. } | Node::Mul { left, right, .. } | Node::Join { left, right, .. } => {
            walk_letters(left, found);
            walk_letters(right, found);
        }
        Node::Before { arg, .. } => walk_letters(arg, found),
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

/// Does the text stop at a sign that needs something after it: "S =", "A = B union"? Then what
/// follows belongs to the sign; it is not where a function applies.
fn wants_more(text: &str) -> bool {
    let text = text.trim_end_matches([' ', ',']);
    let word = text.rsplit(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("");
    // V_in and x_or are names. ("in" itself is inches here: y = 20 in, [0, 5].)
    if word == "in" || text[..text.len() - word.len()].ends_with(['_', '^']) {
        return false;
    }
    let sign = signs::by_word(word).or_else(|| text.chars().next_back().and_then(signs::by_char));
    sign.is_some_and(|s| !matches!(s.kind, Kind::Alone | Kind::Name))
}

/// The function and where it applies, from plain text; None when the text has no interval.
pub fn split_domain(text: &str) -> Result<Option<Domain>, MathError> {
    // ("for all x > 0" says something of every x; it is not "for x > 0")
    let source = crate::re(r"\bfor all\b").replace_all(text, "forall").replace('∈', " in ");
    let source = source.trim();
    let empty = |main: String, condition: String, kind: &'static str| Domain { main, condition, kind, interval: None, letter: "x".into(), word: String::new(), inner: String::new() };
    // {0 < x < 1} after the function
    if let Some(c) = crate::re(r"^(.*\S)\s*,?\s*\{([^{}]*)\}$").captures(source)
        && c[1].contains('=')
        && crate::re(r"\b[A-Za-z]\b").is_match(&c[2])
        && crate::re(r"[<>≤≥≠]|!=|\bin\b").is_match(&c[2])
        // S = {x | x > 0} is a set
        && !wants_more(&c[1])
        && !c[2].contains(['|', ':', '∣'])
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
            // A = [0, 2] is a set (but y = x^2 = on [0, 2] a slip)
            let set = m[1].ends_with('=') && m.get(2).is_none() && m.get(3).is_none() && g4.is_none();
            if m[1].contains('=') && !set && !wants_more(&m[1]) && (m.get(3).is_some() || g4.is_some() || (m.get(2).is_some() && (found.open == '[' || found.close == ']'))) {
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
                    if !bars_stand(&parse_plain(v)?, false) {
                        return err(LONE_BAR);
                    }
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
    // (On its own, x in {1, 2, 3} says that x is one of them, and so does exists x in {1, 2, 3}.)
    let set_after = |c: &regex::Captures| {
        let before = &source[..c.get(0).unwrap().start()];
        let own = !before.contains('=') && c[0].to_lowercase().trim_start().trim_start_matches('x').trim_start().starts_with("in");
        !own && !sign_tokens(before).is_ok_and(|(_, signs)| signs)
    };
    if let Some(c) = crate::re(r"(?i)(?:\bx\s*(?:in|on)|\bon)\s*\{([^{}]*,[^{}]*)\}\s*$").captures(source)
        && set_after(&c)
    {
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
        // expected values from running the reference program's equation.js on the same text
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

// ---------- LaTeX with plain pieces in it ----------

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
        || crate::re(r"[A-Za-z]{2,}").find_iter(&bare).any(|run| words.iter().any(|w| run.as_str().contains(w)))
        || sign_tokens(&bare).is_ok_and(|(_, signs)| signs);
    if !plain {
        return None;
    }
    if crate::re(r"\\(?:begin|end|text|mbox|hbox|textrm|textnormal|textit|textbf)([^A-Za-z]|$)").is_match(source) || !unread_commands(source).is_empty() {
        return None;
    }
    let p = latex_to_plain_checked(source).ok()?;
    if p.is_empty() { None } else { plain_to_latex(&p).ok() }
}
