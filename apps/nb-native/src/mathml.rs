//! MathML -> LaTeX, for MathML pasted from web pages and Word.
//! When the MathML carries its own TeX (an annotation, as Temml, MathJax and Wikipedia write),
//! that is used as it is.

use crate::html::{self, Element, HNode};

fn content(n: &Element) -> Vec<&Element> {
    let mut out = Vec::new();
    for c in &n.children {
        let HNode::Element(c) = c else { continue };
        match c.tag.as_str() {
            "semantics" => {
                if let Some(HNode::Element(first)) = c.children.iter().find(|x| matches!(x, HNode::Element(_))) {
                    if first.tag == "mrow" && first.attr("style").is_none() {
                        out.extend(content(first));
                    } else {
                        out.push(first);
                    }
                }
            }
            "annotation" | "annotation-xml" | "none" | "mprescripts" => {}
            _ => out.push(c),
        }
    }
    out
}
fn text_of(n: &Element) -> String {
    n.text_content()
}

const INVISIBLE: [char; 5] = ['\u{2061}', '\u{2062}', '\u{2063}', '\u{2064}', '\u{200b}'];
const LIMIT_WORDS: &[&str] = &["lim", "max", "min", "sup", "inf", "limsup", "liminf", "det", "gcd", "Pr"];
const FUNCTION_NAMES: &[&str] = &[
    "sin", "cos", "tan", "sec", "csc", "cot", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "coth", "ln", "log", "exp", "lim",
    "max", "min", "sup", "inf", "det", "gcd", "deg", "dim", "ker", "arg", "Pr", "lg", "hom",
];

fn large_op(s: &str) -> Option<&'static str> {
    Some(match s {
        "∫" => "\\int",
        "∬" => "\\iint",
        "∭" => "\\iiint",
        "∮" => "\\oint",
        "∑" => "\\sum",
        "∏" => "\\prod",
        "∐" => "\\coprod",
        "⋃" => "\\bigcup",
        "⋂" => "\\bigcap",
        "⨁" => "\\bigoplus",
        "⨂" => "\\bigotimes",
        _ => return None,
    })
}

fn symbol(ch: char) -> Option<&'static str> {
    Some(match ch {
        'α' => "\\alpha", 'β' => "\\beta", 'γ' => "\\gamma", 'δ' => "\\delta", 'ε' => "\\varepsilon", 'ϵ' => "\\epsilon",
        'ζ' => "\\zeta", 'η' => "\\eta", 'θ' => "\\theta", 'ϑ' => "\\vartheta", 'ι' => "\\iota", 'κ' => "\\kappa",
        'λ' => "\\lambda", 'μ' => "\\mu", 'ν' => "\\nu", 'ξ' => "\\xi", 'π' => "\\pi", 'ρ' => "\\rho", 'σ' => "\\sigma",
        'ς' => "\\varsigma", 'τ' => "\\tau", 'υ' => "\\upsilon", 'φ' => "\\varphi", 'ϕ' => "\\phi", 'χ' => "\\chi",
        'ψ' => "\\psi", 'ω' => "\\omega", 'Γ' => "\\Gamma", 'Δ' => "\\Delta", 'Θ' => "\\Theta", 'Λ' => "\\Lambda",
        'Ξ' => "\\Xi", 'Π' => "\\Pi", 'Σ' => "\\Sigma", 'Υ' => "\\Upsilon", 'Φ' => "\\Phi", 'Ψ' => "\\Psi", 'Ω' => "\\Omega",
        '−' => "-", '±' => "\\pm", '∓' => "\\mp", '×' => "\\times", '÷' => "\\div", '⋅' => "\\cdot", '·' => "\\cdot",
        '≤' => "\\le", '≥' => "\\ge", '≠' => "\\ne", '≈' => "\\approx", '≡' => "\\equiv", '∼' => "\\sim", '≅' => "\\cong",
        '∝' => "\\propto", '≪' => "\\ll", '≫' => "\\gg", '→' => "\\to", '←' => "\\leftarrow", '↔' => "\\leftrightarrow",
        '⇒' => "\\Rightarrow", '⇐' => "\\Leftarrow", '⇔' => "\\Leftrightarrow", '⟹' => "\\implies", '⟺' => "\\iff",
        '↦' => "\\mapsto", 'ⅆ' => "d", 'ⅇ' => "e", 'ⅈ' => "i", '∞' => "\\infty", '∂' => "\\partial", '∇' => "\\nabla",
        '′' => "'", '″' => "''", '‴' => "'''", '∈' => "\\in", '∉' => "\\notin", '∋' => "\\ni", '⊂' => "\\subset",
        '⊃' => "\\supset", '⊆' => "\\subseteq", '⊇' => "\\supseteq", '∪' => "\\cup", '∩' => "\\cap", '∅' => "\\emptyset",
        '∀' => "\\forall", '∃' => "\\exists", '¬' => "\\neg", '∧' => "\\wedge", '∨' => "\\vee", '∘' => "\\circ",
        '°' => "^{\\circ}", '…' => "\\ldots", '⋯' => "\\cdots", '⋮' => "\\vdots", '⋱' => "\\ddots", '∣' => "\\mid",
        '∥' => "\\parallel", '⊥' => "\\perp", '∠' => "\\angle", '△' => "\\triangle", '∴' => "\\therefore",
        '∵' => "\\because", 'ℝ' => "\\mathbb{R}", 'ℕ' => "\\mathbb{N}", 'ℤ' => "\\mathbb{Z}", 'ℚ' => "\\mathbb{Q}",
        'ℂ' => "\\mathbb{C}", 'ℓ' => "\\ell", 'ℏ' => "\\hbar", '⟨' | '〈' => "\\langle", '⟩' | '〉' => "\\rangle",
        '⌊' => "\\lfloor", '⌋' => "\\rfloor", '⌈' => "\\lceil", '⌉' => "\\rceil", '‖' => "\\|", '\u{a0}' => "~",
        '{' => "\\{", '}' => "\\}", '%' => "\\%", '#' => "\\#", '&' => "\\&", '$' => "\\$", '\\' => "\\backslash",
        '∫' => "\\int", '∬' => "\\iint", '∭' => "\\iiint", '∮' => "\\oint", '∑' => "\\sum", '∏' => "\\prod",
        '∐' => "\\coprod", '⋃' => "\\bigcup", '⋂' => "\\bigcap", '⨁' => "\\bigoplus", '⨂' => "\\bigotimes",
        _ => return None,
    })
}

fn accent(c: &str) -> Option<&'static str> {
    Some(match c {
        "ˆ" | "^" | "\u{302}" => "\\hat",
        "˜" | "~" | "\u{303}" => "\\tilde",
        "¯" | "\u{304}" => "\\bar",
        "‾" | "\u{305}" | "―" => "\\overline",
        "→" | "\u{20d7}" => "\\vec",
        "˙" | "\u{307}" => "\\dot",
        "¨" | "\u{308}" => "\\ddot",
        "ˇ" | "\u{30c}" => "\\check",
        "˘" | "\u{306}" => "\\breve",
        "´" | "\u{301}" => "\\acute",
        "`" | "\u{300}" => "\\grave",
        "⏞" => "\\overbrace",
        "⏟" => "\\underbrace",
        "_" | "\u{332}" => "\\underline",
        _ => return None,
    })
}

fn plain_letters(text: &str) -> String {
    text.chars()
        .map(|ch| {
            let c = ch as u32;
            if (0x1d400..=0x1d6a3).contains(&c) {
                let k = (c - 0x1d400) % 52;
                return char::from_u32(if k < 26 { 65 + k } else { 97 + k - 26 }).unwrap();
            }
            if c == 0x210e {
                return 'h';
            }
            ch
        })
        .collect()
}

fn is_command(s: &str) -> bool {
    s.starts_with('\\') && s.len() > 1 && s[1..].chars().all(|c| c.is_ascii_alphabetic())
}

fn chars_to_latex(text: &str) -> String {
    let mut out = String::new();
    for ch in plain_letters(text).chars() {
        if INVISIBLE.contains(&ch) {
            continue;
        }
        match symbol(ch) {
            Some(s) if is_command(s) => {
                out.push_str(s);
                out.push(' ');
            }
            Some(s) => out.push_str(s),
            None => out.push(ch),
        }
    }
    out
}

fn group(s: &str) -> String {
    let t = s.trim();
    if t.chars().count() == 1 || is_command(t) { t.to_string() } else { format!("{{{t}}}") }
}
fn braced(s: &str) -> String {
    format!("{{{}}}", s.trim())
}
fn no_bar(n: &Element) -> bool {
    crate::re(r"^0+(\.0*)?(px|em|pt)?$").is_match(n.attr("linethickness").unwrap_or("1"))
}

fn token(n: &Element) -> String {
    let text = text_of(n);
    let plain = plain_letters(&text);
    let one_letter = plain.chars().count() == 1 && plain.chars().all(|c| c.is_ascii_alphabetic());
    if n.tag == "mtext" || n.tag == "ms" {
        if text.chars().all(|c| c.is_whitespace() || c == '\u{a0}') {
            return if text.is_empty() { String::new() } else { "\\ ".into() };
        }
        let esc: String = text
            .chars()
            .map(|c| match c {
                '\\' => "\\textbackslash ".to_string(),
                '{' => "\\{".to_string(),
                '}' => "\\}".to_string(),
                c => c.to_string(),
            })
            .collect();
        return format!("\\text{{{esc}}}");
    }
    if n.tag == "mi" && plain.chars().count() > 1 && plain.chars().all(|c| c.is_ascii_alphabetic()) {
        return if FUNCTION_NAMES.contains(&plain.as_str()) { format!("\\{plain} ") } else { format!("\\operatorname{{{plain}}}") };
    }
    if n.tag == "mi" && one_letter {
        match n.attr("mathvariant") {
            Some("normal") => return format!("\\mathrm{{{plain}}}"),
            Some("double-struck") => return format!("\\mathbb{{{plain}}}"),
            Some("bold") => return format!("\\mathbf{{{plain}}}"),
            _ => {}
        }
    }
    if n.tag == "mo" && plain.trim() == "mod" {
        return "\\bmod ".into();
    }
    if n.tag == "mo" && FUNCTION_NAMES.contains(&plain.trim()) {
        return format!("\\{} ", plain.trim());
    }
    if n.tag == "mo" && text == "|" && n.attr("fence") != Some("true") {
        return "\\mid ".into();
    }
    chars_to_latex(&text)
}

fn fence(ch: &str) -> String {
    match ch {
        "" => ".".into(),
        "{" => "\\{".into(),
        "}" => "\\}".into(),
        c => {
            let mut it = c.chars();
            match (it.next(), it.next()) {
                (Some(x), None) => match symbol(x) {
                    Some(s) if s.starts_with('\\') => s.into(),
                    _ => c.into(),
                },
                _ => c.into(),
            }
        }
    }
}

fn row(nodes: &[&Element]) -> String {
    let mut out = String::new();
    let cmd_end = crate::re(r"\\[A-Za-z]+$");
    for n in nodes {
        let piece = node(n);
        if cmd_end.is_match(&out) && piece.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            out.push(' ');
        }
        out.push_str(&piece);
        if piece == "," && n.tag == "mo" {
            out.push(' ');
        }
    }
    out
}

fn table(t: &Element, env: &str) -> String {
    let rows: Vec<String> = content(t)
        .into_iter()
        .filter(|r| r.tag == "mtr" || r.tag == "mlabeledtr")
        .map(|r| content(r).into_iter().filter(|c| c.tag == "mtd").map(|c| row(&content(c)).trim().to_string()).collect::<Vec<_>>().join(" & "))
        .collect();
    format!("\\begin{{{env}}} {} \\end{{{env}}}", rows.join(" \\\\ "))
}

fn node(n: &Element) -> String {
    let kids = content(n);
    match n.tag.as_str() {
        "math" | "mrow" | "mstyle" | "mpadded" | "semantics" | "merror" => {
            if n.attr("style").is_some_and(|s| s.contains("border")) {
                return format!("\\boxed{}", braced(&row(&kids)));
            }
            if n.tag == "mstyle" && n.attr("displaystyle") == Some("true") {
                return format!("\\displaystyle {}", row(&kids));
            }
            if kids.len() == 3 && kids[0].tag == "mo" && text_of(kids[0]) == "(" && text_of(kids[2]) == ")" && kids[1].tag == "mfrac" && no_bar(kids[1]) {
                let inner = content(kids[1]);
                return format!("\\binom{}{}", braced(&node(inner[0])), braced(&inner.get(1).map(|x| node(x)).unwrap_or_default()));
            }
            if kids.len() >= 2 {
                let (f, l) = (kids[0], kids[kids.len() - 1]);
                if f.tag == "mo" && l.tag == "mo" && f.attr("stretchy") == Some("true") && l.attr("stretchy") == Some("true") && f.attr("fence") == Some("true") && l.attr("fence") == Some("true") {
                    let inner = &kids[1..kids.len() - 1];
                    if inner.len() == 1 && inner[0].tag == "mtable" {
                        let env = match text_of(f).as_str() {
                            "(" => Some("pmatrix"),
                            "[" => Some("bmatrix"),
                            "|" => Some("vmatrix"),
                            "{" => Some(if text_of(l).is_empty() { "cases" } else { "Bmatrix" }),
                            "‖" => Some("Vmatrix"),
                            _ => None,
                        };
                        if let Some(env) = env
                            && (env != "cases" || text_of(l).is_empty())
                        {
                            return table(inner[0], env);
                        }
                    }
                    return format!("\\left{} {} \\right{}", fence(&text_of(f)), row(inner), fence(&text_of(l)));
                }
            }
            row(&kids)
        }
        "mi" | "mn" | "mo" | "mtext" | "ms" => token(n),
        "mspace" => {
            let w: f64 = n.attr("width").unwrap_or("0").trim_end_matches(|c: char| c.is_alphabetic()).parse().unwrap_or(0.0);
            if !(w > 0.0) {
                String::new()
            } else if w >= 0.9 {
                "\\quad ".into()
            } else if w >= 0.27 {
                "\\ ".into()
            } else {
                "\\,".into()
            }
        }
        "mfrac" => {
            let a = kids.first().map(|k| node(k)).unwrap_or_default();
            let b = kids.get(1).map(|k| node(k)).unwrap_or_default();
            if no_bar(n) { format!("\\genfrac{{}}{{}}{{0pt}}{{}}{}{}", braced(&a), braced(&b)) } else { format!("\\frac{}{}", braced(&a), braced(&b)) }
        }
        "msqrt" => format!("\\sqrt{}", braced(&row(&kids))),
        "mroot" => {
            let base = kids.first().map(|k| node(k)).unwrap_or_default();
            let index = kids.get(1).map(|k| node(k)).unwrap_or_default();
            format!("\\sqrt[{}]{}", index.trim(), braced(&base))
        }
        "msup" | "msub" | "msubsup" => {
            let Some(b0) = kids.first() else { return String::new() };
            let base = node(b0);
            let b = if text_of(b0).chars().count() > 1 && b0.tag != "mi" && large_op(&text_of(b0)).is_none() { format!("{{{}}}", base.trim()) } else { base.trim().to_string() };
            let sub = if n.tag == "msup" { None } else { kids.get(1).map(|k| node(k)) };
            let sup = if n.tag == "msub" { None } else { kids.get(if n.tag == "msup" { 1 } else { 2 }).map(|k| node(k)) };
            let sub_s = sub.as_ref().map(|s| format!("_{}", group(s))).unwrap_or_default();
            if let Some(s) = &sup
                && !s.trim().is_empty()
                && s.trim().chars().all(|c| c == '\'')
            {
                return format!("{b}{sub_s}{}", s.trim());
            }
            format!("{b}{sub_s}{}", sup.as_ref().map(|s| format!("^{}", group(s))).unwrap_or_default())
        }
        "munder" | "mover" | "munderover" => {
            let Some(b0) = kids.first() else { return String::new() };
            let base = node(b0).trim().to_string();
            let under = if n.tag == "mover" { None } else { kids.get(1).map(|k| node(k)) };
            let over = if n.tag == "munder" { None } else { kids.get(if n.tag == "mover" { 1 } else { 2 }).map(|k| node(k)) };
            let word = plain_letters(&text_of(b0));
            if large_op(&text_of(b0)).is_some() || LIMIT_WORDS.contains(&word.as_str()) {
                return format!(
                    "{base}{}{}",
                    under.as_ref().map(|u| format!("_{}", group(u))).unwrap_or_default(),
                    over.as_ref().map(|o| format!("^{}", group(o))).unwrap_or_default()
                );
            }
            let mark = kids.get(1).map(|k| text_of(k).trim().to_string()).unwrap_or_default();
            if n.tag == "mover" && (mark == "‾" || mark == "¯") && kids[1].attr("stretchy") == Some("false") {
                return format!("\\bar{}", braced(&base));
            }
            if n.tag == "mover"
                && let Some(a) = accent(&mark)
            {
                return format!("{a}{}", braced(&base));
            }
            if n.tag == "munder" && (mark == "_" || mark == "\u{332}" || mark == "‾") {
                return format!("\\underline{}", braced(&base));
            }
            if n.tag == "munder" && mark == "⏟" {
                return format!("\\underbrace{}", braced(&base));
            }
            match n.tag.as_str() {
                "munder" => format!("\\underset{}{}", braced(&under.unwrap_or_default()), braced(&base)),
                "mover" => format!("\\overset{}{}", braced(&over.unwrap_or_default()), braced(&base)),
                _ => format!("\\overset{}{{\\underset{}{}}}", braced(&over.unwrap_or_default()), braced(&under.unwrap_or_default()), braced(&base)),
            }
        }
        "mtable" => table(n, "matrix"),
        "menclose" => {
            let notation = n.attr("notation").unwrap_or("");
            let inner = row(&kids);
            if notation == "top" {
                format!("\\overline{}", braced(&inner))
            } else if notation == "bottom" {
                format!("\\underline{}", braced(&inner))
            } else if notation.contains("strike") {
                format!("\\cancel{}", braced(&inner))
            } else if notation.contains("box") {
                format!("\\boxed{}", braced(&inner))
            } else {
                inner
            }
        }
        "mphantom" => String::new(),
        "mfenced" => {
            let open = n.attr("open").unwrap_or("(");
            let close = n.attr("close").unwrap_or(")");
            let seps: Vec<char> = n.attr("separators").unwrap_or(",").chars().filter(|c| !c.is_whitespace()).collect();
            let parts: Vec<String> = kids.iter().map(|k| node(k)).collect();
            let joined: String = parts
                .iter()
                .enumerate()
                .map(|(i, p)| if i + 1 < parts.len() { format!("{p}{}", seps.get(i.min(seps.len().saturating_sub(1))).map(|c| c.to_string()).unwrap_or_default()) } else { p.clone() })
                .collect();
            format!("\\left{} {joined} \\right{}", fence(open), fence(close))
        }
        _ => row(&kids),
    }
}

fn find_math(nodes: &[HNode]) -> Option<&Element> {
    for n in nodes {
        if let HNode::Element(e) = n {
            if e.tag == "math" || e.tag.ends_with(":math") {
                return Some(e);
            }
            if let Some(f) = find_math(&e.children) {
                return Some(f);
            }
        }
    }
    None
}

fn strip_prefixes(nodes: Vec<HNode>) -> Vec<HNode> {
    nodes
        .into_iter()
        .filter_map(|n| match n {
            HNode::Text(t) if t.trim().is_empty() => None,
            HNode::Element(mut e) => {
                if let Some(i) = e.tag.find(':') {
                    e.tag = e.tag[i + 1..].to_string();
                }
                e.children = strip_prefixes(e.children);
                Some(HNode::Element(e))
            }
            other => Some(other),
        })
        .collect()
}

/// A <math> element (as HTML text) to LaTeX.
pub fn mathml_to_latex(source: &str) -> Result<String, String> {
    let tree = strip_prefixes(html::parse(source.trim()));
    let math = find_math(&tree).ok_or("This is not MathML: there is no <math> element.")?;
    // its own TeX, when it carries it
    let elems: Vec<&Element> = math.children.iter().filter_map(|c| if let HNode::Element(e) = c { Some(e) } else { None }).collect();
    if elems.len() == 1 && elems[0].tag == "semantics" {
        for enc in ["application/x-tex", "TeX", "LaTeX"] {
            if let Some(a) = elems[0].children.iter().find_map(|c| match c {
                HNode::Element(e) if e.tag == "annotation" && e.attr("encoding") == Some(enc) => Some(e.text_content()),
                _ => None,
            }) {
                return Ok(a.trim().to_string());
            }
        }
    }
    let raw = node(math);
    let parts = crate::re(r"(\\text\{[^{}]*\})");
    let mut out = String::new();
    let mut last = 0;
    let tidy = |s: &str| {
        let s = crate::re(r"\s+").replace_all(s, " ").to_string();
        crate::re(r" ([_^}])").replace_all(&s, "$1").to_string()
    };
    for m in parts.find_iter(&raw) {
        out.push_str(&tidy(&raw[last..m.start()]));
        out.push_str(m.as_str());
        last = m.end();
    }
    out.push_str(&tidy(&raw[last..]));
    Ok(out.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mathml_from_web_pages() {
        // Wikipedia and Temml carry their TeX: it is used as it is
        assert_eq!(
            mathml_to_latex(r#"<math><semantics><mrow><msup><mi>x</mi><mn>2</mn></msup></mrow><annotation encoding="application/x-tex">x^{2}</annotation></semantics></math>"#).unwrap(),
            "x^{2}"
        );
        // without it, read from the MathML itself
        assert_eq!(mathml_to_latex("<math><mfrac><mn>1</mn><msup><mi>x</mi><mn>2</mn></msup></mfrac></math>").unwrap(), "\\frac{1}{x^2}");
        assert_eq!(mathml_to_latex("<math><mi>sin</mi><mo>&#x2061;</mo><mi>θ</mi></math>").unwrap(), "\\sin \\theta");
        // MathJax writes these names as operators: they are words, not letters times letters
        assert_eq!(mathml_to_latex("<math><mn>17</mn><mo>mod</mo><mn>5</mn></math>").unwrap(), "17\\bmod 5");
        assert_eq!(mathml_to_latex("<math><mo>gcd</mo><mo>(</mo><mi>a</mi><mo>,</mo><mi>b</mi><mo>)</mo></math>").unwrap(), "\\gcd (a, b)");
        assert_eq!(mathml_to_latex("<mml:math><mml:msqrt><mml:mi>x</mml:mi></mml:msqrt></mml:math>").unwrap(), "\\sqrt{x}");
        // (expected values from running the reference program's mathml.js on the same MathML)
        assert_eq!(
            mathml_to_latex("<math><mrow><mo stretchy='true' fence='true'>(</mo><mi>a</mi><mo>+</mo><mi>b</mi><mo stretchy='true' fence='true'>)</mo></mrow><mo>=</mo><munderover><mo>∑</mo><mrow><mi>k</mi><mo>=</mo><mn>0</mn></mrow><mi>n</mi></munderover><msub><mi>c</mi><mi>k</mi></msub></math>").unwrap(),
            "\\left( a+b \\right)=\\sum_{k=0}^nc_k"
        );
    }
}

// ---------- pasting HTML: only the elements and attributes the notebook knows are kept ----------

const ALLOWED_TAGS: &[&str] = &["h1", "h2", "h3", "h4", "p", "div", "span", "strong", "em", "b", "i", "u", "br", "hr", "table", "tbody", "thead", "tr", "th", "td", "ul", "ol", "li"];
/// (data-teacher: hidden from students. Without it a line that was moved showed its answer.)
const PASTE_ATTRS: &[&str] = &["scope", "start", "data-teacher"];
/// On a graph's line: which graph it is, and how its line is shown.
const GRAPH_ATTRS: &[&str] = &["data-graph-id", "data-short", "data-picture", "data-student-note"];

pub fn outer_html(e: &Element) -> String {
    let mut s = crate::html::open_tag(&e.tag, &e.attrs);
    for c in &e.children {
        match c {
            HNode::Text(t) => s.push_str(&crate::html::escape_text(t)),
            HNode::Element(x) => s.push_str(&outer_html(x)),
        }
    }
    s.push_str(&format!("</{}>", e.tag));
    s
}

fn clean_nodes(nodes: &[HNode], out: &mut String) {
    for n in nodes {
        match n {
            HNode::Text(t) => out.push_str(&crate::html::escape_text(t)),
            HNode::Element(e) => {
                let tag = e.tag.rsplit(':').next().unwrap_or(&e.tag);
                if e.has_class("eq") && e.attr("data-latex").is_some() {
                    let latex = e.attr("data-latex").unwrap();
                    let display = e.attr("data-display") == Some("true");
                    out.push_str(&crate::html::open_tag("span", &crate::doc::equation_attrs(latex, display)));
                    out.push_str("</span>");
                    continue;
                }
                if tag == "math" {
                    match mathml_to_latex(&outer_html(e)) {
                        Ok(latex) if !latex.is_empty() => {
                            let display = e.attr("display") == Some("block");
                            out.push_str(&crate::html::open_tag("span", &crate::doc::equation_attrs(&latex, display)));
                            out.push_str("</span>");
                        }
                        _ => out.push_str(&crate::html::escape_text(&e.text_content())),
                    }
                    continue;
                }
                if ["script", "style", "template", "title", "meta", "link"].contains(&tag) {
                    continue;
                }
                if tag == "hr" && !e.has_class("page-break") {
                    continue;
                }
                if !ALLOWED_TAGS.contains(&tag) {
                    clean_nodes(&e.children, out);
                    continue;
                }
                if tag == "hr" {
                    out.push_str(r#"<hr class="page-break">"#);
                    continue;
                }
                let mut attrs: Vec<(String, String)> = e.attrs.iter().filter(|(k, _)| PASTE_ATTRS.contains(&k.as_str())).cloned().collect();
                if tag == "p" && e.attr("data-graph-id").is_some() {
                    attrs.push(("class".into(), "graph-line".into()));
                    attrs.extend(e.attrs.iter().filter(|(k, _)| GRAPH_ATTRS.contains(&k.as_str())).cloned());
                }
                if tag == "p" && e.has_class("answer") {
                    attrs.push(("class".into(), "answer".into()));
                    attrs.extend(e.attrs.iter().filter(|(k, _)| k == "data-placeholder").cloned());
                }
                out.push_str(&crate::html::open_tag(tag, &attrs));
                if tag == "br" {
                    continue;
                }
                clean_nodes(&e.children, out);
                out.push_str(&format!("</{tag}>"));
            }
        }
    }
}

/// HTML from the clipboard, cleaned: only the structure is kept, never styles, classes or
/// scripts; MathML becomes an equation, and the notebook's own equations stay equations. A line
/// of a graph keeps the graph's id; whether this notebook has that graph, the caller finds out.
pub fn clean_paste(html: &str) -> String {
    let mut out = String::new();
    clean_nodes(&html::parse(html), &mut out);
    out
}

#[cfg(test)]
mod paste_tests {
    use super::*;
    #[test]
    fn pasted_html_is_cleaned() {
        let h = r#"<p style="color:red" class="x">Area <b onclick="evil()">is</b> <math display="block"><semantics><mfrac><mn>1</mn><mn>2</mn></mfrac><annotation encoding="application/x-tex">\frac{1}{2}</annotation></semantics></math></p><script>alert(1)</script><hr>"#;
        assert_eq!(
            clean_paste(h),
            r#"<p>Area <b>is</b> <span class="eq" contenteditable="false" data-latex="\frac{1}{2}" data-display="true"></span></p>"#
        );
    }
}
