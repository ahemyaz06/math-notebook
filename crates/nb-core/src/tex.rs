//! LaTeX to MathML with Temml (a JavaScript LaTeX-to-MathML library), run inside the program by
//! QuickJS (a small JavaScript engine). MathCAT then turns that MathML into words.
//! Test: compare/test_tex_mathml.py (same output as Temml in Node for every lecture-note formula).
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};

type Job = (String, bool, Sender<Result<String, String>>);
static WORKER: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();

const TEMML: &str = include_str!("../assets/temml.mjs");

/// First the LaTeX is tidied for Temml (\mbox and \hbox become \text, \nicefrac becomes
/// \tfrac), then Temml's renderToString runs. Backslashes are made with fromCharCode(92).
const GLUE: &str = r#"
globalThis.temml = temml$1;
const BS = String.fromCharCode(92);
const BOX = new RegExp(BS + BS + '[mh]box(?![A-Za-z])' + BS + 's*' + BS + '{', 'g');
const NICE = new RegExp(BS + BS + 'nicefrac(?![A-Za-z])', 'g');
globalThis.nbLatexToMathml = (latex, display) => temml.renderToString(
  latex.replace(BOX, BS + 'text{').replace(NICE, BS + 'tfrac'),
  { displayMode: display, annotate: true, throwOnError: true, xml: true });
"#;

fn worker() -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    std::thread::Builder::new().name("Temml".into()).spawn(move || {
        let setup = (|| -> Result<(rquickjs::Runtime, rquickjs::Context), String> {
            let rt = rquickjs::Runtime::new().map_err(|e| e.to_string())?;
            rt.set_max_stack_size(8 * 1024 * 1024);
            let ctx = rquickjs::Context::full(&rt).map_err(|e| e.to_string())?;
            let script = TEMML.replace("export { temml$1 as default };", "") + GLUE;
            ctx.with(|c| c.eval::<(), _>(script).map_err(|e| format!("Temml did not load: {e}")))?;
            Ok((rt, ctx))
        })();
        for (latex, display, reply) in rx {
            let answer = match &setup {
                Err(e) => Err(e.clone()),
                Ok((_, ctx)) => ctx.with(|c| {
                    let f: rquickjs::Function = c.globals().get("nbLatexToMathml").map_err(|e| e.to_string())?;
                    f.call::<_, String>((latex, display)).map_err(|_| {
                        let msg: Option<String> = c.catch().as_exception().and_then(|e| e.message());
                        msg.unwrap_or_else(|| "This LaTeX could not be read.".into())
                    })
                }),
            };
            let _ = reply.send(answer);
        }
    }).expect("Temml thread");
    tx
}

/// The MathML for one LaTeX formula (as the editor makes it), or Temml's reason it cannot.
pub fn latex_to_mathml(latex: &str, display: bool) -> Result<String, String> {
    let lost = || "The LaTeX reader stopped.".to_string();
    let tx = WORKER.get_or_init(|| Mutex::new(worker())).lock().map_err(|_| lost())?.clone();
    let (reply, answer) = channel();
    tx.send((latex.to_string(), display, reply)).map_err(|_| lost())?;
    answer.recv().map_err(|_| lost())?
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_the_editors_mathml() {
        let m = super::latex_to_mathml("x^2", false).unwrap();
        assert!(m.starts_with("<math") && m.contains("<msup>") && m.contains("<annotation encoding=\"application/x-tex\">x^2</annotation>"), "{m}");
        assert!(super::latex_to_mathml(r"\frac{1}{", false).is_err());
    }
}

/// MathML for speech: latex_to_mathml with function names ungrouped, so MathCAT says ln(x) as
/// "the natural log of x", and the signs of logic and sets as it says them right.
/// Exports (Word) keep latex_to_mathml's MathML unchanged.
pub fn latex_to_speech_mathml(latex: &str, display: bool) -> Result<String, String> {
    latex_to_mathml(latex, display).map(|m| signs_as_said(&ungroup_function_names(&m)))
}

/// The MathML for Word, where two bars that belong together are a bracket of its own.
pub fn latex_to_word_mathml(latex: &str, display: bool) -> Result<String, String> {
    latex_to_mathml(latex, display).map(|m| {
        let (maths, source) = m.split_at(m.find("<annotation").unwrap_or(m.len()));
        crate::bars::bars_and_pairs(&numbers_apart(maths)) + source
    })
}

/// Signs of discrete maths written so that MathCAT says them right. They look the same.
fn signs_as_said(mathml: &str) -> String {
    // (the LaTeX kept beside the MathML is left as it is)
    let (maths, source) = mathml.split_at(mathml.find("<annotation").unwrap_or(mathml.len()));
    // ⊂ with a stroke (U+0338) after it is said as a bare sign; ⊄ is "is not a subset of".
    // (A sign that has no struck form of its own keeps its stroke: without it, it would say
    // the opposite.)
    let mut m = String::with_capacity(maths.len());
    for c in maths.chars() {
        let struck = m.chars().next_back().filter(|_| c == '\u{338}').and_then(|sign| {
            let sign_alone = if sign == '|' { '∣' } else { sign };
            unicode_normalization::char::compose(sign_alone, c)
        });
        if struck.is_some() {
            m.pop();
        }
        m.push(struck.unwrap_or(c));
    }
    // ⊕ marked as text (U+FE0E) is a bare sign too. ⌀ is "diameter", ∅ "empty set".
    m = m.replace('\u{fe0e}', "").replace('⌀', "∅");
    m = whole_things(&crate::bars::bars_and_pairs(&numbers_apart(&m)));

    let all = pieces(&m);
    let text = |i: usize| all.get(i).map_or("", |p| leaf_text(p));
    let statement = |i: usize| ["<mrow>", "</mrow>"].contains(all.get(i).unwrap_or(&"")) || text(i).starts_with(|c: char| c.is_ascii_lowercase() || c == '¬');
    // (one bar alone is "divides" by itself, and has its spaces in braille)
    let bars = if all.iter().filter(|p| leaf_text(p) == "|").count() > 1 { divides(&all) } else { vec![] };
    // The words for a sign. The sign itself stays: a braille display is given the same MathML.
    let named = |piece: &str, words: &str| piece.replacen("<mo", &format!(r#"<mo intent="{words}""#), 1);
    // the group (mod 12) of a \equiv b \pmod{12}
    let modulo = |i: usize| all[i] == "<mrow>" && text(i + 1) == "(" && all.get(i + 2).is_some_and(|p| p.starts_with("<mpadded")) && text(i + 3) == "mod";
    let congruence = (0..all.len()).any(modulo);
    let mut apart = Vec::new();
    let mut out = String::with_capacity(m.len() + 60);
    for (i, piece) in all.iter().enumerate() {
        match text(i) {
            "|" if bars.contains(&i) => out.push_str("<mo>∣</mo>"),
            // ⊕ between statements is "xor"; between sets (capital letters) it is something else
            "⊕" if i > 0 && statement(i - 1) && statement(i + 1) => out.push_str(&named(piece, "xor")),
            // ⇒ is "rightwards double arrow"
            "⇒" => out.push_str(&named(piece, "implies")),
            // ≡ is "is identical to", but with (mod 12) after it, it is "is congruent to"
            "≡" if congruence => out.push_str(&named(piece, "is-congruent-to")),
            "≢" if congruence => out.push_str(&named(piece, "is-not-congruent-to")),
            _ => {
                // 5 (mod 12) was "5 times open paren mod 12"
                if modulo(i) {
                    out.push_str("<mo>\u{2063}</mo>");
                }
                out.push_str(piece);
            }
        }
        // ∃y (x < y) was "there exists, y times open paren": an invisible separator between
        // the letter and what is said of it
        if ["∀", "∃", "∄"].contains(&text(i)) {
            apart.push(end_of(&all, i + 1));
        }
        let next = all.get(i + 1).unwrap_or(&"</");
        if apart.contains(&i) && !next.starts_with("</") && !(next.starts_with("<mo") && !leaf_text(next).is_empty()) {
            out.push_str("<mo>\u{2063}</mo>");
        }
    }
    out + source
}

/// Some things mean one thing only as a whole, and MathCAT reads them piece by piece: f^{-1} is the
/// inverse of f, \exists! is "there exists exactly one", the bar of \Pr(A | B) is "given", [x] is
/// the class of x and keeps its brackets, and the power of a matrix was "TEMP NAME of".
fn whole_things(mathml: &str) -> String {
    let all = pieces(mathml);
    let text = |i: usize| all.get(i).map_or("", |p| leaf_text(p));
    let is = |i: usize, start: &str| all.get(i).is_some_and(|p| p.starts_with(start));
    let mut out = String::with_capacity(mathml.len() + 80);
    let mut i = 0;
    // where the group put around a matrix ends, and the brackets of the Pr that was read last
    let mut group_ends = Vec::new();
    let mut given = 0..0;
    while i < all.len() {
        let inverse = is(i, "<msup") && is(i + 1, "<mi") && ["f", "g", "h", "F", "G", "H"].contains(&text(i + 1)) && text(i + 3) == "−" && text(i + 4) == "1" && is(i + 5, "</mrow") && is(i + 6, "</msup");
        let matrix = is(i, "<msup") && is(i + 1, "<mrow") && is(i + 2, "<mo fence") && is(i + 3, "<mtable");
        let after_a_name = i > 0 && (is(i - 1, "<mi") || is(i - 1, "</mfrac") || text(i - 1) == "\u{2061}");
        let class = all[i] == "<mrow>" && text(i + 1) == "[" && (is(i + 2, "<mi") || is(i + 2, "<mn")) && text(i + 3) == "]" && is(i + 4, "</mrow") && !after_a_name;
        if text(i) == "Pr" && text(i + 1) == "\u{2061}" && is(i + 2, "<mrow") {
            given = i + 2..end_of(&all, i + 2);
        }
        if inverse {
            out += &all[i].replacen("<msup", r#"<msup intent="inverse:postfix($a)""#, 1);
            i += 1;
            out += &all[i].replacen("<mi", r#"<mi arg="a""#, 1);
        } else if matrix && !["T", "t", "⊤"].contains(&text(end_of(&all, i + 1) + 1)) {
            group_ends.push(end_of(&all, i + 1));
            // 2M^n: with the group, MathCAT no longer puts the "times" there itself
            if i > 0 && (is(i - 1, "<mi") || is(i - 1, "<mn") || is(i - 1, "</m") && !is(i - 1, "</mo")) {
                out += "<mo intent=\"times\">\u{2062}</mo>";
            }
            out += all[i];
            out += "<mrow><mo>\u{2063}</mo>";
        } else if class {
            out += r#"<mrow data-intent-property=":literal:">"#;
        } else if text(i) == "∃" && text(i + 1) == "!" {
            out += &format!(r#"<mrow intent="there-exists-exactly-one">{}{}</mrow><mo>&#x2063;</mo>"#, all[i], all[i + 1]);
            i += 1;
        } else if text(i) == "|" && given.contains(&i) {
            out += r#"<mo intent="given" lspace="0.22em" rspace="0.22em" stretchy="false">|</mo>"#;
        } else {
            out += all[i];
        }
        if group_ends.contains(&i) {
            out += "</mrow>";
        }
        i += 1;
    }
    out
}

/// Temml takes the comma of (1,2) into a number, as in 1,000: one number "1,2", and MathCAT said
/// "12". Here they are two numbers with a comma between them, as (1, 2) with a space always was.
/// A number whose digits stand in threes stays one, but not when it is all that a bracket holds:
/// [1,100] is an interval, and {100,200,300} a set. After a name, as in C(1,250), it is a number.
fn numbers_apart(mathml: &str) -> String {
    let all = pieces(mathml);
    // the nearest leaf on each side, over the tags of groups
    let shown = |i: &usize| !leaf_text(all[*i]).trim_matches(['\u{2061}', '\u{2062}']).is_empty();
    let before = |i: usize| (0..i).rev().find(shown);
    let after = |i: usize| (i + 1..all.len()).find(shown);
    let fence = |i: Option<usize>, form: &str| i.is_some_and(|i| all[i].contains(r#"fence="true""#) && all[i].contains(form));
    let fills_a_bracket = |i: usize| {
        let sign = before(i).filter(|&k| ["−", "-"].contains(&leaf_text(all[k])));
        let open = before(sign.unwrap_or(i));
        let named = || open.and_then(before).is_some_and(|k| all[k].starts_with("<mi"));
        fence(open, r#"form="prefix""#) && fence(after(i), r#"form="postfix""#) && !(leaf_text(all[open.unwrap()]) == "(" && named())
    };
    let mut out = String::with_capacity(mathml.len() + 80);
    for (i, piece) in all.iter().enumerate() {
        let text = leaf_text(piece);
        if !piece.starts_with("<mn") || !text.contains(',') || in_thousands(text) && (text.contains(",000") || !fills_a_bracket(i)) {
            out.push_str(piece);
            continue;
        }
        let list = text.split(',').map(|n| format!("<mn>{n}</mn>")).collect::<Vec<_>>().join(r#"<mo separator="true">,</mo>"#);
        // (in a row it is part of the row; x_{1,2} and <semantics> hold one thing in its place)
        out.push_str(&if row_around(&all, i) { list } else { format!("<mrow>{list}</mrow>") });
    }
    out
}
/// Is the element around this piece an <mrow>?
fn row_around(all: &[&str], i: usize) -> bool {
    let mut depth = 0;
    for p in all[..i].iter().rev() {
        if p.starts_with("</") {
            depth += 1;
        } else if !p.contains("</") && !p.ends_with("/>") {
            if depth == 0 {
                return p.starts_with("<mrow");
            }
            depth -= 1;
        }
    }
    false
}
/// 1,000 or 12,500,000.5: one to three digits, and then three after every comma.
fn in_thousands(number: &str) -> bool {
    let whole = number.split('.').next().unwrap_or("");
    let mut groups = whole.split(',');
    let first = groups.next().unwrap_or("");
    let digits = |g: &str| g.chars().all(|c| c.is_ascii_digit());
    (1..=3).contains(&first.len()) && digits(first) && !first.starts_with('0') && groups.all(|g| g.len() == 3 && digits(g)) && !number[whole.len()..].contains(',')
}

/// MathML cut into its leaves (<mi>x</mi>, <mo ...>|</mo>) and its other tags.
pub(crate) fn pieces(mathml: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = mathml;
    while !rest.is_empty() {
        let tag = rest.find('>').map_or(rest.len(), |i| i + 1);
        // a leaf holds text and then its closing tag; another tag is followed by a tag
        let leaf = !rest.starts_with("</") && !rest[..tag].ends_with("/>") && rest[tag..].find("</").is_some_and(|close| !rest[tag..tag + close].contains('<'));
        let end = if leaf { tag + rest[tag..].find('>').map_or(rest.len() - tag, |i| i + 1) } else { tag };
        out.push(&rest[..end]);
        rest = &rest[end..];
    }
    out
}
/// What a leaf shows: | for <mo ...>|</mo>. Empty for any other tag.
pub(crate) fn leaf_text(piece: &str) -> &str {
    piece.split_once('>').and_then(|(_, rest)| rest.split_once("</")).map_or("", |(text, _)| text)
}
/// Where the element that begins at a piece ends: x_1 is several pieces.
fn end_of(all: &[&str], start: usize) -> usize {
    let mut depth = 0;
    for (i, p) in all.iter().enumerate().skip(start) {
        if p.starts_with("</") {
            depth -= 1;
        } else if !p.contains("</") && !p.ends_with("/>") {
            depth += 1;
        }
        if depth <= 0 {
            return i;
        }
    }
    all.len()
}

/// Which bars of \mid are "divides". Two of them (a | b and b | c) were paired and said as an
/// absolute value, but the character ∣ is "divides" every time. In a set {x | ...} the first
/// stays a bar, "such that", and so does the only one in P(A | B), "given".
fn divides(all: &[&str]) -> Vec<usize> {
    const MID: &str = r#"<mo lspace="0.22em" rspace="0.22em" stretchy="false">|</mo>"#;
    // each bar, with the bracket it is directly in: its place (0 for none) and whether it is a {
    let mut bars: Vec<(usize, usize, bool)> = Vec::new();
    let mut open: Vec<(usize, bool)> = Vec::new();
    for (i, p) in all.iter().enumerate() {
        if p.starts_with(r#"<mo fence="true" form="prefix""#) {
            open.push((i + 1, leaf_text(p) == "{"));
        } else if p.starts_with(r#"<mo fence="true" form="postfix""#) {
            open.pop();
        } else if *p == MID {
            let (place, set) = open.last().copied().unwrap_or((0, false));
            bars.push((i, place, set));
        }
    }
    let beside = |place: usize| bars.iter().filter(move |b| b.1 == place);
    bars.iter()
        .filter(|(i, place, set)| {
            let first = beside(*place).next().is_some_and(|b| b.0 == *i);
            let kept = *place > 0 && first && (*set || beside(*place).count() == 1);
            !kept
        })
        .map(|b| b.0)
        .collect()
}

/// Temml writes a function's name and its invisible "apply function" sign as a group of their
/// own (<mrow><mi>ln</mi><mo>&#x2061;</mo></mrow>). MathCAT then says ln(x) as "the natural log
/// of, times x"; without the group it says "the natural log of x". An mrow draws nothing, so
/// only the words change. Not when the group is the first child of <semantics>, which must
/// stay one element. In x_max the group stands in a place for one thing: there it stays, and the
/// sign goes, as nothing is given to the function.
pub fn ungroup_function_names(mathml: &str) -> String {
    const APPLY: &str = "<mo>\u{2061}</mo>";
    /// They hold two or three things, each in its own place.
    const PLACES: [&str; 8] = ["msub", "msup", "msubsup", "munder", "mover", "munderover", "mfrac", "mroot"];
    let mut out = String::with_capacity(mathml.len());
    // the tags that are open, each with where it stands in `out`
    let mut open: Vec<(&str, usize)> = Vec::new();
    for piece in pieces(mathml) {
        if !piece.starts_with("</") {
            if !piece.contains("</") && !piece.ends_with("/>") {
                open.push((piece, out.len()));
            }
            out.push_str(piece);
            continue;
        }
        let (tag, at) = open.pop().unwrap_or_default();
        if tag == "<mrow>" && out.ends_with(APPLY) && !out[at + tag.len()..].contains("mrow") {
            let around = open.last().map_or("", |(tag, _)| tag.trim_start_matches('<').split([' ', '>']).next().unwrap_or(""));
            if PLACES.contains(&around) {
                out.truncate(out.len() - APPLY.len());
            } else if around != "semantics" {
                out.replace_range(at..at + tag.len(), "");
                continue;
            }
        }
        out.push_str(piece);
    }
    out
}

#[cfg(test)]
mod ungroup_tests {
    use super::*;

    #[test]
    fn function_names_are_not_grouped_apart() {
        // ln must be grouped with its bracket, or MathCAT says x = ln(x) as "the natural log of,
// times x"
        let m = latex_to_speech_mathml(r"x = \ln(x)", true).unwrap();
        assert!(m.contains("<mo>=</mo><mi>ln</mi><mo>\u{2061}</mo><mrow><mo"), "{m}");
        let m = latex_to_speech_mathml(r"3\sin(x) + \log_{2} x", false).unwrap();
        assert!(!m.contains("\u{2061}</mo></mrow>"), "{m}");
        let kept = "<semantics><mrow><mi>ln</mi><mo>\u{2061}</mo></mrow><annotation/></semantics>";
        assert_eq!(ungroup_function_names(kept), kept);
    }

    /// x_max: the name and its invisible sign stood where only one thing may stand. MathCAT refused the whole
    /// equation, and nothing at all was said.
    #[test]
    fn a_function_name_can_be_a_subscript() {
        const PLACES: [(&str, usize); 8] = [("msub", 2), ("msup", 2), ("msubsup", 3), ("munder", 2), ("mover", 2), ("munderover", 3), ("mfrac", 2), ("mroot", 2)];
        for latex in [r"x_{\max}", r"v_{\min} t", r"T_{\max}^2 - 1", r"x^{\ln}", r"\frac{\sin}{\cos}", r"\sqrt[\min]{x}", r"\log_{\max} x", r"{\sin}^2 x", r"\frac{1}{x_{\max} - \ln x}"] {
            let m = latex_to_speech_mathml(latex, false).unwrap();
            // each element that is open, and how many things it holds so far
            let mut open: Vec<(&str, usize)> = vec![("", 0)];
            for p in pieces(&m) {
                if p.starts_with("</") {
                    let (name, holds) = open.pop().unwrap();
                    assert!(PLACES.iter().all(|(n, places)| *n != name || *places == holds), "{latex}, {name} with {holds}: {m}");
                    continue;
                }
                open.last_mut().unwrap().1 += 1;
                if !p.contains("</") && !p.ends_with("/>") {
                    open.push((p[1..].split([' ', '>']).next().unwrap(), 0));
                }
            }
        }
    }
}

#[cfg(test)]
mod signs_tests {
    use super::*;

    /// The MathML for speech, without the LaTeX kept beside it.
    fn said(latex: &str) -> String {
        latex_to_speech_mathml(latex, false).unwrap().split("<annotation").next().unwrap().to_string()
    }

    #[test]
    fn a_struck_sign_is_one_character() {
        // two characters (⊂ and a stroke) are read by MathCAT as a bare sign, with no words
        for (latex, one) in [(r"A \not\subset B", '⊄'), (r"a \not\equiv b", '≢'), (r"x \not\in A", '∉'), (r"A \not\subseteq B", '⊈'), (r"a \not\mid b", '∤')] {
            let m = said(latex);
            assert!(m.contains(one) && !m.contains('\u{338}'), "{latex}: {m}");
        }
        assert!(!said(r"p \oplus q").contains('\u{fe0e}'));
        // there is no struck ∝: the stroke stays
        assert!(said(r"a \not\propto b").contains('\u{338}'));
    }

    /// A braille display is given the same MathML: only the words may be other ones, never the sign.
    #[test]
    fn a_sign_is_not_replaced_for_its_words() {
        for (latex, sign, words) in [(r"p \oplus q", ">⊕</mo>", r#"intent="xor""#), (r"p \Rightarrow q", ">⇒</mo>", r#"intent="implies""#)] {
            assert!(said(latex).contains(sign) && said(latex).contains(words), "{latex}: {}", said(latex));
        }
    }

    /// What is there only for the words does not change the braille. Only with NVDA on this computer and
    /// MATH_NOTEBOOK_TEST_MATHCAT=1.
    #[test]
    fn the_braille_is_the_same() {
        use libmathcat::interface::*;
        if std::env::var("MATH_NOTEBOOK_TEST_MATHCAT").as_deref() != Ok("1") {
            return;
        }
        assert!(crate::speech::load());
        let mut wrong = vec![];
        for code in ["Nemeth", "UEB"] {
            set_preference("BrailleCode".into(), code.into()).unwrap();
            let braille = |m: String| set_mathml(m).and_then(|_| get_braille(String::new())).unwrap_or_else(|_| "(not read)".into());
            for latex in [
                r"p \oplus q", r"p \Rightarrow q", r"a \mid b", r"\exists y (x < y)", r"G = (V, E)", r"(a, b) \in R", r"(a, b) = (c, d)",
                r"|A| = 2|B|", r"|x + 1| \, |V|", r"\left. x^2 \right|_0^1", r"x = \ln(x)", r"\lim_{x \to 0} \frac{\sin x}{x} = 1",
            ] {
                // (⊕ comes with U+FE0E, which only asks for the sign as text)
                let plain = braille(latex_to_mathml(latex, false).unwrap().replace('\u{fe0e}', ""));
                let said = braille(latex_to_speech_mathml(latex, false).unwrap());
                if plain != said {
                    wrong.push(format!("{code} {latex}\n  plain {plain}\n  said  {said}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        set_preference("BrailleCode".into(), "Nemeth".into()).unwrap();
        set_mathml(latex_to_speech_mathml(r"x_{\max} - y", false).unwrap()).unwrap();
        assert_eq!(get_braille(String::new()).unwrap(), "⠭⠰⠍⠁⠭⠐⠤⠽");
    }

    #[test]
    fn a_divides_b_is_not_half_of_an_absolute_value() {
        let bars = |latex: &str| said(latex).chars().filter(|c| "|∣".contains(*c)).collect::<String>();
        // one bar alone cannot be paired: it is "divides" as it is, and keeps its spaces in braille
        assert_eq!(bars(r"a \mid b"), "|");
        assert_eq!(bars(r"\sum_{d \mid n} d"), "|");
        assert_eq!(bars(r"|x| + a \mid b"), "||∣");
        assert_eq!(bars(r"a \mid b \land b \mid c"), "∣∣");
        // "such that" in a set and "given" in a probability are still a bar
        assert_eq!(bars(r"\{x \mid x > 0\}"), "|");
        assert_eq!(bars(r"\{x \in \mathbb{Z} \mid 2 \mid x\}"), "|∣");
        assert_eq!(bars(r"P(A \mid B) = P(A)"), "|");
        assert_eq!(bars(r"\{x \mid |x| < 2\}"), "|||");
        assert_eq!(bars(r"|x| + |y|"), "||||");
    }

    #[test]
    fn a_quantifier_does_not_multiply() {
        let apart = "<mi>y</mi><mo>\u{2063}</mo>";
        assert!(said(r"\exists y (x < y)").contains(apart), "{}", said(r"\exists y (x < y)"));
        assert!(said(r"\forall y \exists x P(x, y)").contains(apart));
        // y in A: nothing to keep apart
        assert!(!said(r"\exists y \in A").contains('\u{2063}'));
        assert!(!said(r"\exists y").contains('\u{2063}'));
    }

    #[test]
    fn a_number_is_not_multiplied_by_its_mod() {
        for latex in [r"17 \equiv 5 \pmod{12}", r"17 \not\equiv 4 \pmod{12}"] {
            let m = said(latex);
            assert!(m.contains("<mo>\u{2063}</mo><mrow><mo fence=\"true\" form=\"prefix\"") && m.contains("congruent-to"), "{latex}: {m}");
        }
        // without (mod n) the sign keeps its own name
        assert!(!said(r"p \equiv q").contains("intent"));
    }

    #[test]
    fn what_is_drawn_is_not_changed() {
        let m = latex_to_mathml(r"\exists y (a \mid y \land b \mid y) \Rightarrow \varnothing", false).unwrap();
        assert!(!m.contains('\u{2063}') && !m.contains('∣') && m.contains('⇒'), "{m}");
        // calculus is said from the same MathML as before
        for latex in [r"\lim_{x \to 0} \frac{\sin x}{x} = 1", r"\int_0^1 x^2 \, dx", r"x \ne 2", r"f'(x) = \frac{d}{dx}[x^2]", r"f(x) \text{ is increasing on } (0, 2)"] {
            assert_eq!(latex_to_speech_mathml(latex, false).unwrap(), ungroup_function_names(&latex_to_mathml(latex, false).unwrap()), "{latex}");
        }
    }

    /// MathCAT's own words. Only with NVDA on this computer and MATH_NOTEBOOK_TEST_MATHCAT=1.
    #[test]
    fn the_words_are_right() {
        if std::env::var("MATH_NOTEBOOK_TEST_MATHCAT").as_deref() != Ok("1") {
            return;
        }
        let cases = [
            (r"p \oplus q", "p xor q"),
            (r"p \oplus \lnot q", "p xor not q"),
            (r"A \oplus B", "cap a circled plus cap b"),
            (r"17 \equiv 5 \pmod{12}", "17 is congruent to 5 open paren mod 12 close paren"),
            (r"17 \not\equiv 4 \pmod{12}", "17 is not congruent to 4 open paren mod 12 close paren"),
            (r"a \equiv b \pmod{n} \implies a^2 \equiv b^2 \pmod{n}", "a is congruent to b open paren mod n close paren implies a squared is congruent to b squared open paren mod n close paren"),
            (r"A \not\subset B", "cap a is not a subset of cap b"),
            (r"a \not\mid b", "a does not divide b"),
            (r"a \mid b \land b \mid c \implies a \mid c", "a divides b and b divides c implies a divides c"),
            (r"\{x \mid x > 0\}", "the set of all x such that x is greater than 0"),
            (r"\exists y (x < y)", "there exists y open paren x is less than y close paren"),
            (r"\varnothing", "empty set"),
            (r"x = 2 \Rightarrow y = 4", "x is equal to 2 implies y is equal to 4"),
            (r"a \mid b", "a divides b"),
            (r"\sum_{d \mid n} d", "the sum over d divides n of d"),
            (r"x_{\max}", "x sub max end sub"),
            (r"T_{\max} - T_{\min}", "cap t sub max end sub minus cap t sub min end sub"),
        ];
        let mathml: Vec<String> = cases.iter().map(|(latex, _)| latex_to_speech_mathml(latex, false).unwrap()).collect();
        for ((latex, words), got) in cases.iter().zip(crate::speech::speak(&mathml).unwrap()) {
            let got = got.unwrap_or_default().replace([',', ';'], "");
            assert_eq!(got.split_whitespace().collect::<Vec<_>>().join(" "), *words, "{latex}");
        }
    }
}

#[cfg(test)]
mod number_tests {
    use super::*;

    /// The numbers and commas as MathCAT is given them, a space between two pieces.
    fn numbers(latex: &str) -> String {
        let m = latex_to_speech_mathml(latex, false).unwrap();
        pieces(m.split("<annotation").next().unwrap()).iter().map(|p| leaf_text(p)).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn a_comma_between_numbers_is_not_part_of_a_number() {
        let cases = [
            (r"(1,2)", "( 1 , 2 )"), // was "open paren 12 close paren"
            (r"(-1,1]", "( − 1 , 1 ]"),
            (r"[0,10]", "[ 0 , 10 ]"),
            (r"\{1,2,3\}", "{ 1 , 2 , 3 }"),
            (r"f(1,2)", "f ( 1 , 2 )"),
            (r"1.5,2.5", "1.5 , 2.5"),
            (r"1,2,\ldots,9", "1 , 2 , … , 9"),
            (r"x_{1,2}", "x 1 , 2"),
            // as many digits as in a thousand, but alone in a bracket: an interval, a pair, a set
            (r"[0,100]", "[ 0 , 100 ]"),
            (r"x \in (1,100)", "x ∈ ( 1 , 100 )"),
            (r"\{100,200,300\}", "{ 100 , 200 , 300 }"),
        ];
        let wrong: Vec<_> = cases.iter().filter(|(l, want)| numbers(l) != *want).map(|(l, want)| format!("{l}: wanted {want}, got {}", numbers(l))).collect();
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_thousand_is_one_number() {
        for (latex, want) in [
            (r"1,000", "1,000"),
            (r"x = 12,500,000", "x = 12,500,000"),
            (r"1,234.5", "1,234.5"),
            (r"C(1,250) = 3", "C ( 1,250 ) = 3"),
            (r"(1,000)", "( 1,000 )"),
            (r"(1,250 + x)", "( 1,250 + x )"),
        ] {
            assert_eq!(numbers(latex), want, "{latex}");
        }
    }

    /// x_{1,2} has its two numbers in the place for one thing: they need a group.
    #[test]
    fn a_place_for_one_thing_still_holds_one() {
        let m = latex_to_speech_mathml(r"x_{1,2}", false).unwrap();
        assert!(m.contains("<msub><mi>x</mi><mrow><mn>1</mn>") && m.contains("<mn>2</mn></mrow></msub>"), "{m}");
        let m = latex_to_speech_mathml(r"1,2", false).unwrap();
        assert!(m.contains("<semantics><mrow><mn>1</mn>"), "{m}");
        // Word is given the numbers apart too: NVDA reads them there
        assert!(latex_to_word_mathml(r"(1,2)", false).unwrap().contains("<mn>1</mn>"));
        // what is drawn stays as it was
        assert!(latex_to_mathml(r"(1,2)", false).unwrap().contains("<mn>1,2</mn>"));
    }
}

#[cfg(test)]
mod word_tests {
    use super::*;

    /// MathCAT's own words. Only with NVDA on this computer and MATH_NOTEBOOK_TEST_MATHCAT=1.
    #[test]
    fn inverse_classes_probability_and_powers_of_a_matrix() {
        if std::env::var("MATH_NOTEBOOK_TEST_MATHCAT").as_deref() != Ok("1") {
            return;
        }
        let cases = [
            // was "the negative 1 power of f of x"
            (r"f^{-1}(x)", "f inverse of x"),
            (r"g^{-1}(x) = 2x", "g inverse of x is equal to 2 x"),
            (r"f^{-1}(B)", "f inverse of cap b"),
            (r"f \circ f^{-1}", "f composed with f inverse"),
            (r"(f^{-1})'(x)", "open paren f inverse close paren prime times x"),
            (r"x^{-1}", "x to the negative 1 power"),
            (r"\sin^{-1}(x)", "inverse sine of x"),
            // the brackets of a class were lost: "x sub cap r"
            (r"[x]_{R}", "open bracket x close bracket sub cap r"),
            (r"[a] = [b]", "open bracket a close bracket is equal to open bracket b close bracket"),
            (r"[2] + [3] = [5]", "open bracket 2 close bracket plus open bracket 3 close bracket is equal to open bracket 5 close bracket"),
            // (after d over dx the brackets only group, as before)
            (r"\frac{d}{dx}[y] = 2x", "d over d x times y is equal to 2 x"),
            (r"E[X] = 3", "cap e of cap x is equal to 3"),
            (r"[0, 1]", "the interval from 0 to 1 including 0 and 1"),
            // was "cap a divides cap b"
            (r"\Pr(A \mid B)", "Pr of open paren cap a given cap b close paren"),
            (r"\Pr(A | B) = 0.5", "Pr of open paren cap a given cap b close paren is equal to 0.5"),
            (r"\gcd(a, b) \mid c", "gcd of open paren a comma b close paren divides c"),
            // was "there exists factorial x"
            (r"\exists! x \in A, P(x)", "there exists exactly one x is a member of cap a comma cap p of x"),
            // was "TEMP NAME of the 2 by 2 matrix"
            (r"\begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}^{2}", "the 2 by 2 matrix row 1 1 2 row 2 3 4 squared"),
            (r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}^{-1}", "the 2 by 2 matrix row 1 1 2 row 2 3 4 to the negative 1 power"),
            (r"2\begin{pmatrix} 1 & 0 \\ 0 & 1 \end{pmatrix}^n", "2 times the 2 by 2 identity matrix to the n-th power"),
            (r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}^T", "the 2 by 2 matrix row 1 1 2 row 2 3 4 transpose"),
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
