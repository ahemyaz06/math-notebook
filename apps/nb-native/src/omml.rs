//! MathML -> Word equations (OMML, Office Math Markup Language, Word's own XML for maths).
//! Each piece of MathML maps to one piece of OMML, so Word, NVDA and MathCAT read it as maths.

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
    "sin", "cos", "tan", "sec", "csc", "cot", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "coth", "ln", "log", "exp",
    "lim", "max", "min", "sup", "inf", "det", "gcd", "deg", "dim", "ker", "arg", "Pr", "lg", "hom",
];
const LARGE_OPS: &[&str] = &["∫", "∬", "∭", "∮", "∑", "∏", "∐", "⋃", "⋂", "⨁", "⨂"];
const RELATION_CHARS: &[&str] = &["=", "<", ">", "≤", "≥", "≠", "≈", "≡", "→", "⇒", "⇔", ",", ";", "∈", "∼"];

/// Italic and bold maths letters (U+1D400...) back to plain letters.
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

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn val(tag: &str, v: &str) -> String {
    format!("<m:{tag} m:val=\"{}\"/>", esc(v))
}
fn e(x: &str) -> String {
    format!("<m:e>{x}</m:e>")
}

fn run(text: &str, style: Option<&str>) -> String {
    if text.is_empty() {
        return String::new();
    }
    let props = match style {
        Some("text") => "<m:rPr><m:nor/></m:rPr><w:rPr><w:rFonts w:ascii=\"Cambria Math\" w:hAnsi=\"Cambria Math\"/></w:rPr>".to_string(),
        Some("plain") => format!("<m:rPr>{}</m:rPr>", val("sty", "p")),
        Some("bold") => format!("<m:rPr>{}</m:rPr>", val("sty", "b")),
        Some("double") => format!("<m:rPr>{}{}</m:rPr>", val("scr", "double-struck"), val("sty", "p")),
        _ => String::new(),
    };
    format!("<m:r>{props}<m:t xml:space=\"preserve\">{}</m:t></m:r>", esc(text))
}

fn token(n: &Element) -> String {
    // (U+FE0E after a sign only asks for the sign as text, not as a picture)
    let mut text: String = text_of(n).chars().filter(|c| !INVISIBLE.contains(c) && *c != '\u{fe0e}').collect();
    if text.is_empty() {
        return String::new();
    }
    if n.tag == "mtext" || n.tag == "ms" {
        return run(&text.replace('\u{a0}', " "), Some("text"));
    }
    let plain = plain_letters(&text);
    if n.tag == "mi" {
        match n.attr("mathvariant") {
            Some("double-struck") => return run(&plain, Some("double")),
            Some("bold") => return run(&plain, Some("bold")),
            v => {
                if v == Some("normal") || plain.chars().count() > 1 {
                    return run(&plain, Some("plain"));
                }
                return run(&plain, None);
            }
        }
    }
    if n.tag == "mo" && text == "-" {
        text = "−".into();
    }
    if n.tag == "mo" && text == "mod" {
        return run(" mod ", Some("plain"));
    }
    run(&plain_letters(&text), None)
}

fn is_large_op(n: Option<&Element>) -> bool {
    n.is_some_and(|n| (n.tag == "mo" || n.tag == "mi") && LARGE_OPS.contains(&text_of(n).trim()))
}
fn is_relation(n: Option<&Element>) -> bool {
    n.is_some_and(|n| n.tag == "mo" && RELATION_CHARS.contains(&text_of(n).trim()))
}
fn is_space(n: Option<&Element>) -> bool {
    n.is_some_and(|n| n.tag == "mspace" || (n.tag == "mo" && text_of(n).chars().all(|c| INVISIBLE.contains(&c))))
}
fn is_integral_char(s: &str) -> bool {
    s.chars().any(|c| ('∫'..='∳').contains(&c))
}

fn nary(op: &Element, sub: Option<String>, sup: Option<String>, rest: &str, display: bool) -> String {
    let ch = text_of(op).trim().to_string();
    let integral = is_integral_char(&ch);
    let lim_loc = if integral || (!display && op.attr("movablelimits") != Some("false")) { "subSup" } else { "undOvr" };
    let props = format!(
        "<m:naryPr>{}{}{}{}</m:naryPr>",
        val("chr", &ch),
        val("limLoc", if integral { "subSup" } else { lim_loc }),
        if sub.is_none() { val("subHide", "1") } else { String::new() },
        if sup.is_none() { val("supHide", "1") } else { String::new() }
    );
    format!("<m:nary>{props}<m:sub>{}</m:sub><m:sup>{}</m:sup>{}</m:nary>", sub.unwrap_or_default(), sup.unwrap_or_default(), e(rest))
}

struct Large<'a> {
    op: &'a Element,
    sub: Option<String>,
    sup: Option<String>,
}

fn large_operator(n: Option<&Element>) -> Option<Large<'_>> {
    let n = n?;
    if is_large_op(Some(n)) {
        return Some(Large { op: n, sub: None, sup: None });
    }
    if !["msub", "msup", "msubsup", "munder", "mover", "munderover"].contains(&n.tag.as_str()) {
        return None;
    }
    let k = content(n);
    if !is_large_op(k.first().copied()) {
        return None;
    }
    let t = n.tag.as_str();
    let lower = ["msub", "msubsup", "munder", "munderover"].contains(&t).then(|| node(k.get(1).copied(), false));
    let upper = if t == "msup" || t == "mover" {
        Some(node(k.get(1).copied(), false))
    } else if t == "msubsup" || t == "munderover" {
        Some(node(k.get(2).copied(), false))
    } else {
        None
    };
    Some(Large { op: k[0], sub: lower, sup: upper })
}

fn function_name(n: Option<&Element>) -> Option<String> {
    let n = n?;
    let word = |x: Option<&Element>| x.is_some_and(|x| x.tag == "mi" && FUNCTION_NAMES.contains(&plain_letters(&text_of(x)).as_str()));
    if word(Some(n)) {
        return Some(run(&plain_letters(&text_of(n)), Some("plain")));
    }
    let k = content(n);
    if n.tag == "msub" && word(k.first().copied()) && LIMIT_WORDS.contains(&plain_letters(&text_of(k[0])).as_str()) {
        return Some(format!(
            "<m:limLow>{}<m:lim>{}</m:lim></m:limLow>",
            e(&run(&plain_letters(&text_of(k[0])), Some("plain"))),
            node(k.get(1).copied(), false)
        ));
    }
    if ["msub", "msup", "msubsup", "munder"].contains(&n.tag.as_str()) && word(k.first().copied()) {
        return Some(node_inner(n, false));
    }
    None
}

fn head_of(n: &Element) -> Option<Vec<&Element>> {
    let c = content(n);
    (n.tag == "mrow" && c.len() > 1 && c[1..].iter().all(|x| is_space(Some(x)))).then_some(c)
}

fn is_fenced_group(n: Option<&Element>) -> bool {
    n.is_some_and(|n| n.tag == "mrow" && content(n).first().is_some_and(|f| f.tag == "mo" && f.attr("fence") == Some("true")))
}
fn is_sign(n: &Element) -> bool {
    n.tag == "mo" && ["+", "−", "±", "∓", "-"].contains(&text_of(n).trim())
}
fn ends_argument(n: &Element) -> bool {
    if is_relation(Some(n)) || is_sign(n) || large_operator(Some(n)).is_some() {
        return true;
    }
    let head = head_of(n).map(|h| h[0]).unwrap_or(n);
    function_name(Some(head)).is_some()
}

fn row(nodes: &[&Element], display: bool) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < nodes.len() {
        let n = nodes[i];
        let head = head_of(n);
        let first = head.as_ref().map(|h| h[0]).unwrap_or(n);
        if let Some(fname) = function_name(Some(first)) {
            let mut j = i + 1;
            let mut applied = head.as_ref().is_some_and(|h| h[1..].iter().any(|x| text_of(x).contains('\u{2061}')));
            while j < nodes.len() && is_space(Some(nodes[j])) {
                if text_of(nodes[j]).contains('\u{2061}') {
                    applied = true;
                }
                j += 1;
            }
            if applied && j < nodes.len() && !is_relation(Some(nodes[j])) {
                let mut body = vec![nodes[j]];
                let word: String = plain_letters(&text_of(first)).chars().filter(|c| c.is_ascii_alphabetic()).collect();
                let limit = LIMIT_WORDS.contains(&word.as_str());
                if !(is_fenced_group(Some(nodes[j])) && !limit) {
                    let mut k = j + 1;
                    while k < nodes.len() && !ends_argument(nodes[k]) {
                        if nodes[k].tag == "mspace" && !limit {
                            break;
                        }
                        body.push(nodes[k]);
                        k += 1;
                    }
                }
                out += &format!("<m:func><m:fName>{fname}</m:fName>{}</m:func>", e(&row(&body, display)));
                i = j + body.len();
                continue;
            }
        }
        if let Some(op) = large_operator(Some(n)) {
            let mut j = i + 1;
            let mut body: Vec<&Element> = Vec::new();
            let integral = is_integral_char(&text_of(op.op));
            let mut differentials = if integral { 1 } else { 0 };
            while j < nodes.len() && !is_relation(Some(nodes[j])) {
                let t = text_of(nodes[j]);
                if !body.is_empty() && ["+", "−", "-"].contains(&t.trim()) && nodes[j].tag == "mo" && !integral {
                    break;
                }
                if integral
                    && let Some(inner) = large_operator(Some(nodes[j]))
                    && is_integral_char(&text_of(inner.op))
                {
                    differentials += 1;
                }
                let marker: Vec<&Element> = if nodes[j].tag == "mrow" { content(nodes[j]).into_iter().filter(|x| !is_space(Some(x))).collect() } else { vec![nodes[j]] };
                let variable = nodes.get(j + 1).copied();
                body.push(nodes[j]);
                j += 1;
                if integral
                    && marker.len() == 1
                    && marker[0].tag == "mi"
                    && text_of(marker[0]) == "d"
                    && variable.is_some_and(|v| v.tag == "mi" && text_of(v).chars().count() == 1 && text_of(v).chars().all(char::is_alphabetic))
                    && nodes.get(j + 1).is_none_or(|x| is_space(Some(x)) || x.tag == "mo")
                {
                    body.push(variable.unwrap());
                    j += 1;
                    differentials -= 1;
                    if differentials == 0 {
                        break;
                    }
                }
            }
            out += &nary(op.op, op.sub, op.sup, &row(&body, display), display);
            i = j;
            continue;
        }
        out += &node_inner(n, display);
        i += 1;
    }
    out
}

fn node(n: Option<&Element>, display: bool) -> String {
    n.map(|n| node_inner(n, display)).unwrap_or_default()
}

fn node_inner(n: &Element, display: bool) -> String {
    let kids = content(n);
    match n.tag.as_str() {
        "math" | "mrow" | "mstyle" | "mpadded" | "semantics" | "merror" => {
            if n.attr("style").is_some_and(|s| s.contains("border")) {
                return format!("<m:borderBox>{}</m:borderBox>", e(&row(&kids, display)));
            }
            if kids.len() >= 2 {
                let (f, l) = (kids[0], kids[kids.len() - 1]);
                // (plain round brackets stay signs of the text; a pair of bars is always a bracket)
                let bracket = |x: &Element| x.attr("stretchy") != Some("false") || ["|", "‖"].contains(&text_of(x).trim());
                if f.tag == "mo" && l.tag == "mo" && f.attr("fence") == Some("true") && l.attr("fence") == Some("true") && bracket(f) && bracket(l) {
                    let props = format!("<m:dPr>{}{}</m:dPr>", val("begChr", &text_of(f)), val("endChr", &text_of(l)));
                    return format!("<m:d>{props}{}</m:d>", e(&row(&kids[1..kids.len() - 1], display)));
                }
            }
            row(&kids, display)
        }
        "mi" | "mn" | "mo" | "mtext" | "ms" => token(n),
        "mspace" => {
            let w: f64 = n.attr("width").unwrap_or("0").trim_end_matches(|c: char| c.is_alphabetic()).parse().unwrap_or(0.0);
            if w >= 0.27 { run(" ", Some("text")) } else { String::new() }
        }
        "mphantom" => String::new(),
        "mfrac" => {
            let lt = n.attr("linethickness").unwrap_or("1");
            let no_bar = crate::re(r"^0+(\.0*)?(px|em|pt)?$").is_match(lt);
            format!(
                "<m:f>{}<m:num>{}</m:num><m:den>{}</m:den></m:f>",
                if no_bar { format!("<m:fPr>{}</m:fPr>", val("type", "noBar")) } else { String::new() },
                node(kids.first().copied(), false),
                node(kids.get(1).copied(), false)
            )
        }
        "msqrt" => format!("<m:rad><m:radPr>{}</m:radPr><m:deg/>{}</m:rad>", val("degHide", "1"), e(&row(&kids, false))),
        "mroot" => format!("<m:rad><m:deg>{}</m:deg>{}</m:rad>", node(kids.get(1).copied(), false), e(&node(kids.first().copied(), false))),
        "msup" | "msub" | "msubsup" => {
            if let Some(op) = large_operator(Some(n)) {
                return nary(op.op, op.sub, op.sup, "", display);
            }
            let base = node(kids.first().copied(), false);
            if n.tag == "msup" {
                let p = kids.get(1).map(|k| text_of(k).trim().to_string()).unwrap_or_default();
                if !p.is_empty() && p.chars().all(|c| "′″‴'".contains(c)) {
                    return base + &run(&p.replace('\'', "′"), None);
                }
                return format!("<m:sSup>{}<m:sup>{}</m:sup></m:sSup>", e(&base), node(kids.get(1).copied(), false));
            }
            if n.tag == "msub" {
                return format!("<m:sSub>{}<m:sub>{}</m:sub></m:sSub>", e(&base), node(kids.get(1).copied(), false));
            }
            format!(
                "<m:sSubSup>{}<m:sub>{}</m:sub><m:sup>{}</m:sup></m:sSubSup>",
                e(&base),
                node(kids.get(1).copied(), false),
                node(kids.get(2).copied(), false)
            )
        }
        "munder" | "mover" | "munderover" => {
            if let Some(op) = large_operator(Some(n)) {
                return nary(op.op, op.sub, op.sup, "", display);
            }
            let base = node(kids.first().copied(), false);
            let mark = kids.get(1).map(|k| text_of(k).trim().to_string()).unwrap_or_default();
            if n.tag == "mover" && ["‾", "¯", "\u{305}", "―"].contains(&mark.as_str()) {
                if mark == "¯" || (kids.first().is_some_and(|k| text_of(k).chars().count() == 1) && n.attr("accent") != Some("false")) {
                    return format!("<m:acc><m:accPr>{}</m:accPr>{}</m:acc>", val("chr", "\u{305}"), e(&base));
                }
                return format!("<m:bar><m:barPr>{}</m:barPr>{}</m:bar>", val("pos", "top"), e(&base));
            }
            if n.tag == "munder" && ["_", "\u{332}", "‾"].contains(&mark.as_str()) {
                return format!("<m:bar><m:barPr>{}</m:barPr>{}</m:bar>", val("pos", "bot"), e(&base));
            }
            if mark == "⏞" || mark == "⏟" {
                let top = mark == "⏞";
                return format!(
                    "<m:groupChr><m:groupChrPr>{}{}{}</m:groupChrPr>{}</m:groupChr>",
                    val("chr", &mark),
                    val("pos", if top { "top" } else { "bot" }),
                    val("vertJc", if top { "bot" } else { "top" }),
                    e(&base)
                );
            }
            let accent = |m: &str| -> Option<&'static str> {
                Some(match m {
                    "ˆ" | "^" => "\u{302}",
                    "˜" | "~" => "\u{303}",
                    "→" | "\u{20d7}" => "\u{20d7}",
                    "˙" => "\u{307}",
                    "¨" => "\u{308}",
                    "ˇ" => "\u{30c}",
                    "˘" => "\u{306}",
                    "´" => "\u{301}",
                    "`" => "\u{300}",
                    _ => return None,
                })
            };
            let single = mark.chars().count() == 1 && mark.chars().all(|c| ('\u{300}'..='\u{36f}').contains(&c) || ('\u{20d0}'..='\u{20ff}').contains(&c));
            let combining = if single { Some(mark.clone()) } else { accent(&mark).map(String::from) };
            if n.tag == "mover"
                && let Some(c) = combining
            {
                return format!("<m:acc><m:accPr>{}</m:accPr>{}</m:acc>", val("chr", &c), e(&base));
            }
            let lim = node(kids.get(1).copied(), false);
            match n.tag.as_str() {
                "munder" => format!("<m:limLow>{}<m:lim>{lim}</m:lim></m:limLow>", e(&base)),
                "mover" => format!("<m:limUpp>{}<m:lim>{lim}</m:lim></m:limUpp>", e(&base)),
                _ => format!(
                    "<m:limUpp>{}<m:lim>{}</m:lim></m:limUpp>",
                    e(&format!("<m:limLow>{}<m:lim>{lim}</m:lim></m:limLow>", e(&base))),
                    node(kids.get(2).copied(), false)
                ),
            }
        }
        "mtable" => {
            let rows: Vec<Vec<&Element>> = kids
                .iter()
                .filter(|r| r.tag == "mtr" || r.tag == "mlabeledtr")
                .map(|r| content(r).into_iter().filter(|c| c.tag == "mtd").collect())
                .collect();
            let columns = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
            let left = rows.iter().any(|r| r.iter().any(|c| c.attr("class").unwrap_or("").contains("tml-left") || c.attr("columnalign") == Some("left")));
            let props = format!(
                "<m:mPr><m:mcs><m:mc><m:mcPr>{}{}</m:mcPr></m:mc></m:mcs></m:mPr>",
                val("count", &columns.to_string()),
                val("mcJc", if left { "left" } else { "center" })
            );
            let body: String = rows
                .iter()
                .map(|r| format!("<m:mr>{}</m:mr>", (0..columns).map(|k| e(&r.get(k).map(|c| row(&content(c), false)).unwrap_or_default())).collect::<String>()))
                .collect();
            format!("<m:m>{props}{body}</m:m>")
        }
        "menclose" => {
            let notation = n.attr("notation").unwrap_or("longdiv");
            let inner = e(&row(&kids, false));
            if notation == "top" {
                return format!("<m:bar><m:barPr>{}</m:barPr>{inner}</m:bar>", val("pos", "top"));
            }
            if notation == "bottom" {
                return format!("<m:bar><m:barPr>{}</m:barPr>{inner}</m:bar>", val("pos", "bot"));
            }
            if notation.contains("box") || notation.contains("circle") {
                return format!("<m:borderBox>{inner}</m:borderBox>");
            }
            row(&kids, false)
        }
        _ => row(&kids, display),
    }
}

/// One equation as Word's <m:oMath>; display equations go on their own line in <m:oMathPara>.
pub fn mathml_to_omml(source: &str, display: bool) -> Result<String, String> {
    fn find(nodes: &[HNode]) -> Option<&Element> {
        for n in nodes {
            if let HNode::Element(e) = n {
                if e.tag == "math" {
                    return Some(e);
                }
                if let Some(f) = find(&e.children) {
                    return Some(f);
                }
            }
        }
        None
    }
    let tree = strip_space(html::parse(source.trim()));
    let math = find(&tree).ok_or("This is not MathML: there is no <math> element.")?;
    let is_display = display || math.attr("display") == Some("block");
    let body = format!("<m:oMath>{}</m:oMath>", node_inner(math, is_display));
    Ok(if is_display { format!("<m:oMathPara><m:oMathParaPr>{}</m:oMathParaPr>{body}</m:oMathPara>", val("jc", "center")) } else { body })
}

/// Spacing between tags means nothing in MathML.
fn strip_space(nodes: Vec<HNode>) -> Vec<HNode> {
    nodes
        .into_iter()
        .filter_map(|n| match n {
            HNode::Text(t) if t.trim().is_empty() => None,
            HNode::Element(mut e) => {
                e.children = strip_space(e.children);
                Some(HNode::Element(e))
            }
            other => Some(other),
        })
        .collect()
}

pub fn latex_to_omml(latex: &str, display: bool) -> Result<String, String> {
    mathml_to_omml(&nb_core::tex::latex_to_word_mathml(latex, display)?, display)
}
