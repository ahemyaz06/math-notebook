//! Import > LaTeX (.tex). Rules, not AI: the source already holds the exact maths; this reads its
//! structure: title, sections, paragraphs, inline and display maths, lists, tables, theorems,
//! the exam class's questions and parts, and the document's own \newcommand definitions.
//! TikZ drawings and pgfplots graphs become graphs to explore (textikz.rs).

use crate::html::{escape_attr, escape_text};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug, PartialEq, Serialize, Default)]
pub struct Run {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latex: Option<String>,
    #[serde(rename = "lineBreak", skip_serializing_if = "std::ops::Not::not")]
    pub line_break: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
}
impl Run {
    fn text(t: &str, st: Style) -> Run {
        Run { text: Some(t.into()), bold: st.bold, italic: st.italic, underline: st.underline, ..Default::default() }
    }
    fn latex(l: String) -> Run {
        Run { latex: Some(l), ..Default::default() }
    }
    fn br() -> Run {
        Run { line_break: true, ..Default::default() }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    pub runs: Vec<Run>,
    pub level: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Block {
    Heading { level: usize, runs: Vec<Run> },
    Paragraph { runs: Vec<Run> },
    Equation { latex: String },
    PageBreak,
    List { ordered: bool, items: Vec<Item>, #[serde(skip_serializing_if = "Option::is_none")] start: Option<usize> },
    Table { rows: Vec<Vec<Vec<Run>>>, header: bool },
    Note { text: String },
    /// A TikZ or pgfplots graph: the graph as a .mathnb keeps it.
    Graph { graph: serde_json::Value },
}

struct Ctx {
    notes: Vec<String>,
    unknown: BTreeSet<String>,
    heading_shift: usize,
    exam: bool,
    print_answers: bool,
    /// TikZ styles the file defines (\tikzset{holdot/.style={...}}).
    styles: HashMap<String, String>,
}

type R<T> = Result<T, String>;

fn is_space(c: char) -> bool {
    c.is_whitespace()
}

/// The {...} group that starts at src[i] (after spaces): its text and the index after it.
pub(crate) fn group_of(src: &str, mut i: usize, open: char, close: char) -> R<Option<(String, usize)>> {
    let b = src.as_bytes();
    while i < b.len() && is_space(src[i..].chars().next().unwrap()) {
        i += src[i..].chars().next().unwrap().len_utf8();
    }
    if !src[i..].starts_with(open) {
        return Ok(None);
    }
    let mut depth = 0;
    let mut j = i;
    while j < src.len() {
        let c = src[j..].chars().next().unwrap();
        if c == '\\' {
            j += 1;
            if j < src.len() {
                j += src[j..].chars().next().unwrap().len_utf8();
            }
            continue;
        }
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Ok(Some((src[i + 1..j].to_string(), j + 1)));
            }
        }
        j += c.len_utf8();
    }
    Err(format!("A {open} has no matching {close}."))
}
fn group(src: &str, i: usize) -> R<Option<(String, usize)>> {
    group_of(src, i, '{', '}')
}
fn optional(src: &str, i: usize) -> Option<(String, usize)> {
    group_of(src, i, '[', ']').ok().flatten()
}

pub(crate) fn environment_end(src: &str, i: usize, name: &str) -> R<(usize, usize)> {
    let re = crate::re(&format!(r"\\(begin|end)\{{{}\}}", regex::escape(name)));
    let mut depth = 1;
    for m in re.captures_iter(&src[i..]) {
        depth += if &m[1] == "begin" { 1 } else { -1 };
        if depth == 0 {
            let whole = m.get(0).unwrap();
            return Ok((i + whole.start(), i + whole.end()));
        }
    }
    Err(format!("\\begin{{{name}}} has no \\end{{{name}}}."))
}

struct Macro {
    args: usize,
    body: String,
}

fn collect_macros(src: &str, notes: &mut Vec<String>) -> HashMap<String, Macro> {
    let mut macros = HashMap::new();
    let re = crate::re(r"\\(?:re)?newcommand\*?\s*\{?\\([A-Za-z@]+|[^A-Za-z@\s{}\\])\}?|\\def\\([A-Za-z]+)|\\DeclareMathOperator\*?\s*\{\\([A-Za-z]+)\}");
    let mut from = 0;
    while let Some(m) = re.captures(&src[from..]) {
        let whole = m.get(0).unwrap();
        let mut i = from + whole.end();
        from += whole.end();
        let name = m.get(1).or(m.get(2)).or(m.get(3)).unwrap().as_str().to_string();
        let r: R<()> = (|| {
            if m.get(3).is_some() {
                let (text, end) = group(src, i)?.ok_or("no group")?;
                macros.insert(name.clone(), Macro { args: 0, body: format!("\\operatorname{{{text}}}") });
                from = end;
                return Ok(());
            }
            let mut args = 0;
            if m.get(1).is_some() {
                if let Some((o, e)) = optional(src, i) {
                    args = o.trim().parse().unwrap_or(0);
                    i = e;
                }
            } else {
                let params = crate::re(r"^(#\d)*").find(&src[i..]).unwrap().as_str().len();
                args = params / 2;
                i += params;
            }
            let (body, end) = group(src, i)?.ok_or("no group")?;
            macros.insert(name.clone(), Macro { args, body });
            from = end;
            Ok(())
        })();
        if r.is_err() {
            notes.push(format!("The definition of \\{name} could not be read."));
        }
    }
    macros
}

fn expand_macros(src: &str, macros: &HashMap<String, Macro>) -> R<String> {
    if macros.is_empty() {
        return Ok(src.to_string());
    }
    let mut names: Vec<&String> = macros.keys().collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let re = crate::re(&format!(r"\\({})", names.iter().map(|n| regex::escape(n)).collect::<Vec<_>>().join("|")));
    let max = src.len().max(2 * 1024 * 1024);
    let mut out = src.to_string();
    for _ in 0..10 {
        let mut changed = false;
        let mut result = String::new();
        let mut pos = 0;
        let mut at = 0;
        while let Some(m) = re.captures(&out[at..]) {
            let whole = m.get(0).unwrap();
            let start = at + whole.start();
            let end = at + whole.end();
            let name = &m[1];
            // a letter name ends where the letters do
            let letter_name = name.chars().last().unwrap().is_ascii_alphabetic();
            if letter_name && out[end..].chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                at = end;
                continue;
            }
            let mac = &macros[name];
            let mut i = end;
            let mut values = Vec::new();
            for _ in 0..mac.args {
                match group(&out, i) {
                    Ok(Some((g, e))) => {
                        values.push(g);
                        i = e;
                    }
                    _ => {
                        while out[i..].starts_with(' ') {
                            i += 1;
                        }
                        let c = out[i..].chars().next();
                        values.push(c.map(String::from).unwrap_or_default());
                        i += c.map(|c| c.len_utf8()).unwrap_or(1).min(out.len() - i);
                    }
                }
            }
            result.push_str(&out[pos..start]);
            let body = crate::re(r"#(\d)").replace_all(&mac.body, |c: &regex::Captures| {
                let k: usize = c[1].parse().unwrap_or(1);
                values.get(k.saturating_sub(1)).cloned().unwrap_or_default()
            });
            result.push_str(&body);
            if result.len() > max {
                return Err("The LaTeX commands expand to too much text.".into());
            }
            pos = i;
            at = i;
            changed = true;
        }
        if result.len() + out.len() - pos > max {
            return Err("The LaTeX commands expand to too much text.".into());
        }
        result.push_str(&out[pos..]);
        out = result;
        if !changed {
            break;
        }
    }
    Ok(out)
}

fn text_symbol(name: &str) -> Option<&'static str> {
    Some(match name {
        "ldots" | "dots" => "…",
        "LaTeX" => "LaTeX",
        "TeX" => "TeX",
        "textbackslash" => "\\",
        "S" => "§",
        "copyright" => "©",
        "today" => "",
        "textendash" => "–",
        "textemdash" => "—",
        "quad" | "qquad" | " " | "," | ";" => " ",
        "!" => "",
        _ => return None,
    })
}
const IGNORED: &[&str] = &[
    "noindent", "centering", "raggedright", "raggedleft", "medskip", "bigskip", "smallskip", "hfill", "vfill", "maketitle",
    "tableofcontents", "normalsize", "small", "footnotesize", "large", "Large", "LARGE", "huge", "Huge", "bfseries", "itshape",
    "rmfamily", "sffamily", "ttfamily", "indent", "linebreak", "nolinebreak", "protect", "relax", "displaystyle", "item",
    "normalfont", "linewidth", "textwidth", "scshape", "upshape", "mdseries", "addpoints", "noaddpoints", "printanswers",
    "noprintanswers", "pointsinmargin", "nopointsinmargin", "bracketedpoints", "boxedpoints", "pointsdroppedatright",
    "unframedsolutions", "answerline", "gradetable", "pointtable", "bonusgradetable", "partialgradetable", "combinedgradetable",
];
const DROP_WITH_ARG: &[&str] = &[
    "label", "vspace", "hspace", "vspace*", "hspace*", "setlength", "pagestyle", "thispagestyle", "addtolength", "setcounter",
    "addcontentsline", "phantom", "index", "hypersetup", "usepackage", "documentclass", "geometry", "graphicspath", "vphantom",
    "hphantom", "fillwithlines", "fillwithdottedlines", "makeemptybox", "enlargethispage",
];

fn math_ok(latex: String, notes: &mut Vec<String>) -> String {
    if let Err(e) = nb_core::tex::latex_to_mathml(&latex, false) {
        let short: String = latex.chars().take(60).collect();
        notes.push(format!("This maths may not show correctly: {short} ({e})"));
    }
    latex
}

fn skip_length(rest: &str) -> usize {
    let re = crate::re(r"^\s*(?:-?(?:\d+\.?\d*|\.\d+)\s*(?:pt|in|cm|mm|em|ex|bp|pc|sp|dd|cc|mu|true\s*\w+)|\\[A-Za-z]+)(?:\s*(?:plus|minus)\s*-?(?:\d+\.?\d*|\.\d+)\s*(?:pt|in|cm|mm|em|ex|fil{1,3}))*");
    re.find(rest).map(|m| m.end()).unwrap_or(0)
}

fn inline_runs(src: &str, style: Style, ctx: &mut Ctx) -> R<Vec<Run>> {
    let mut runs: Vec<Run> = Vec::new();
    fn push_text(runs: &mut Vec<Run>, t: &str, st: Style) {
        if t.is_empty() {
            return;
        }
        if let Some(last) = runs.last_mut()
            && let Some(text) = &mut last.text
            && !last.line_break
            && last.bold == st.bold
            && last.italic == st.italic
            && last.underline == st.underline
        {
            text.push_str(t);
            return;
        }
        runs.push(Run::text(t, st));
    }
    let cmd_re = crate::re(r"^\\([A-Za-z]+\*?|[\s\S])");
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        let ch = rest.chars().next().unwrap();
        if ch == '$' && !rest.starts_with("$$") {
            let Some(end) = src[i + 1..].find('$').map(|e| e + i + 1) else {
                push_text(&mut runs, rest, style);
                break;
            };
            let inner = src[i + 1..end].trim();
            let lone = match inner {
                "\\cdot" => Some("·"),
                "\\bullet" => Some("•"),
                "\\cdots" => Some("⋯"),
                _ => None,
            };
            if let Some(l) = lone {
                push_text(&mut runs, l, style);
            } else {
                runs.push(Run::latex(math_ok(inner.to_string(), &mut ctx.notes)));
            }
            i = end + 1;
            continue;
        }
        if rest.starts_with("\\(") {
            let Some(end) = src[i + 2..].find("\\)").map(|e| e + i + 2) else {
                push_text(&mut runs, rest, style);
                break;
            };
            runs.push(Run::latex(math_ok(src[i + 2..end].trim().to_string(), &mut ctx.notes)));
            i = end + 2;
            continue;
        }
        if ch == '\\' {
            let Some(m) = cmd_re.captures(rest) else { break };
            let name = m[1].to_string();
            i += m.get(0).unwrap().end();
            let n = name.as_str();
            if n.chars().all(char::is_whitespace) {
                push_text(&mut runs, " ", style);
                continue;
            }
            if n == "verb" || n == "verb*" {
                if let Some(mark) = src[i..].chars().next()
                    && let Some(end) = src[i + mark.len_utf8()..].find(mark).map(|e| e + i + mark.len_utf8())
                {
                    push_text(&mut runs, &src[i + mark.len_utf8()..end], style);
                    i = end + mark.len_utf8();
                }
                continue;
            }
            if n == "fillin" {
                if let Some((_, e)) = optional(src, i) {
                    i = e;
                }
                push_text(&mut runs, "____", style);
                continue;
            }
            if n == "\\" || n == "newline" {
                if src[i..].starts_with('*') {
                    i += 1;
                }
                if let Some((_, e)) = optional(src, i) {
                    i = e;
                }
                runs.push(Run::br());
                continue;
            }
            let st_of = match n {
                "textbf" => Some(Style { bold: true, ..style }),
                "textit" | "emph" | "textsl" => Some(Style { italic: true, ..style }),
                "underline" | "uline" => Some(Style { underline: true, ..style }),
                _ => None,
            };
            if let Some(st) = st_of {
                if let Some((g, e)) = group(src, i)? {
                    runs.extend(inline_runs(&g, st, ctx)?);
                    i = e;
                }
                continue;
            }
            if n == "rule" {
                if let Some((_, e)) = optional(src, i) {
                    i = e;
                }
                for _ in 0..2 {
                    if let Some((_, e)) = group(src, i)? {
                        i = e;
                    }
                }
                continue;
            }
            if n == "textcolor" || n == "colorbox" {
                if let Some((_, e)) = group(src, i)? {
                    i = e;
                }
            }
            if n == "color" {
                if let Some((_, e)) = group(src, i)? {
                    i = e;
                }
                continue;
            }
            if ["textsc", "textrm", "texttt", "textsf", "mbox", "text", "textnormal", "textup", "centerline", "textcolor", "colorbox"].contains(&n) {
                if let Some((g, e)) = group(src, i)? {
                    runs.extend(inline_runs(&g, style, ctx)?);
                    i = e;
                }
                continue;
            }
            if n == "href" {
                if let Some((_, e1)) = group(src, i)?
                    && let Some((label, e2)) = group(src, e1)?
                {
                    runs.extend(inline_runs(&label, style, ctx)?);
                    i = e2;
                }
                continue;
            }
            if n == "url" {
                if let Some((g, e)) = group(src, i)? {
                    push_text(&mut runs, &g, style);
                    i = e;
                }
                continue;
            }
            if n == "vskip" || n == "hskip" {
                i += skip_length(&src[i..]);
                push_text(&mut runs, " ", style);
                continue;
            }
            if n == "footnotemark" {
                if let Some((_, e)) = optional(src, i) {
                    i = e;
                }
                continue;
            }
            if n == "footnotetext" || n == "footnote" {
                if n == "footnotetext"
                    && let Some((_, e)) = optional(src, i)
                {
                    i = e;
                }
                if let Some((g, e)) = group(src, i)? {
                    push_text(&mut runs, " (footnote: ", style);
                    runs.extend(inline_runs(&g, style, ctx)?);
                    push_text(&mut runs, ")", style);
                    i = e;
                }
                continue;
            }
            if ["ref", "eqref", "cite", "pageref"].contains(&n) {
                if let Some((_, e)) = group(src, i)? {
                    i = e;
                }
                push_text(&mut runs, if n == "cite" { "[citation]" } else { "(reference)" }, style);
                continue;
            }
            if DROP_WITH_ARG.contains(&n) {
                if let Some((_, e)) = optional(src, i) {
                    i = e;
                }
                if let Some((_, e)) = group(src, i)? {
                    i = e;
                }
                continue;
            }
            if IGNORED.contains(&n) {
                if n.ends_with("table") || n == "answerline" {
                    while let Some((_, e)) = optional(src, i) {
                        i = e;
                    }
                }
                continue;
            }
            if let Some(t) = text_symbol(n) {
                push_text(&mut runs, t, style);
                if n.chars().all(|c| c.is_ascii_alphabetic()) && src[i..].starts_with(' ') {
                    i += 1;
                }
                continue;
            }
            if n.len() == 1 && "&%$#_{}~^".contains(n) {
                push_text(&mut runs, n, style);
                continue;
            }
            if ["'", "\"", "`", "^", "~"].contains(&n) {
                match group(src, i)? {
                    Some((g, e)) => {
                        push_text(&mut runs, &g, style);
                        i = e;
                    }
                    None => {
                        if let Some(c) = src[i..].chars().next() {
                            push_text(&mut runs, &c.to_string(), style);
                            i += c.len_utf8();
                        }
                    }
                }
                continue;
            }
            match group(src, i)? {
                Some((g, e)) => {
                    ctx.unknown.insert(name.clone());
                    runs.extend(inline_runs(&g, style, ctx)?);
                    i = e;
                }
                None => {
                    ctx.unknown.insert(name.clone());
                }
            }
            continue;
        }
        if ch == '~' {
            // a tie (~): a space that does not break
            push_text(&mut runs, "\u{a0}", style);
            i += 1;
            continue;
        }
        if ch == '{' || ch == '}' {
            i += 1;
            continue;
        }
        if rest.starts_with("---") {
            push_text(&mut runs, "—", style);
            i += 3;
            continue;
        }
        if rest.starts_with("--") {
            push_text(&mut runs, "–", style);
            i += 2;
            continue;
        }
        if rest.starts_with("``") {
            push_text(&mut runs, "“", style);
            i += 2;
            continue;
        }
        if rest.starts_with("''") {
            push_text(&mut runs, "”", style);
            i += 2;
            continue;
        }
        push_text(&mut runs, if ch.is_whitespace() { " " } else { &rest[..ch.len_utf8()] }, style);
        i += ch.len_utf8();
    }
    if let Some(t) = runs.first_mut().and_then(|r| r.text.as_mut()) {
        *t = t.trim_start().to_string();
    }
    if let Some(t) = runs.last_mut().and_then(|r| r.text.as_mut()) {
        *t = t.trim_end().to_string();
    }
    let n = runs.len();
    let mut trimmed: Vec<Run> = Vec::new();
    for k in 0..n {
        let mut r = runs[k].clone();
        if let Some(t) = &r.text
            && ((k > 0 && runs[k - 1].line_break) || (k + 1 < n && runs[k + 1].line_break))
        {
            r.text = Some(t.trim().to_string());
        }
        if r.text.as_deref() == Some("") && r.latex.is_none() && !r.line_break {
            continue;
        }
        trimmed.push(r);
    }
    let mut out: Vec<Run> = Vec::new();
    for r in trimmed {
        if r.line_break && out.last().is_none_or(|l| l.line_break) {
            continue;
        }
        out.push(r);
    }
    while out.last().is_some_and(|r| r.line_break) {
        out.pop();
    }
    Ok(out)
}

const DISPLAY_MATH: &[&str] = &[
    "equation", "equation*", "align", "align*", "gather", "gather*", "multline", "multline*", "displaymath", "eqnarray", "eqnarray*",
    "flalign", "flalign*", "alignat", "alignat*", "math",
];

fn section_level(name: &str) -> Option<usize> {
    Some(match name {
        "part" | "chapter" | "section" => 1,
        "subsection" => 2,
        "subsubsection" => 3,
        "paragraph" | "subparagraph" => 4,
        _ => return None,
    })
}

/// Split at top-level separators (\\ between rows, & between cells, \item between items).
pub(crate) fn split_top(src: &str, sep: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let (mut depth, mut env_depth, mut last) = (0i32, 0i32, 0usize);
    let sep_is_cmd = sep.chars().last().is_some_and(|c| c.is_ascii_alphabetic());
    let mut i = 0;
    while i < src.len() {
        if src[i..].starts_with("\\begin{") {
            env_depth += 1;
        } else if src[i..].starts_with("\\end{") {
            env_depth -= 1;
        }
        let c = src[i..].chars().next().unwrap();
        if c == '\\' && !src[i..].starts_with(sep) {
            i += 1;
            if i < src.len() {
                i += src[i..].chars().next().unwrap().len_utf8();
            }
            continue;
        }
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
        } else if depth == 0
            && env_depth == 0
            && src[i..].starts_with(sep)
            && !(sep_is_cmd && src[i + sep.len()..].chars().next().is_some_and(|c| c.is_ascii_alphabetic()))
        {
            parts.push(src[last..i].to_string());
            i += sep.len();
            last = i;
            continue;
        }
        i += c.len_utf8();
    }
    parts.push(src[last..].to_string());
    parts
}

fn display_rows(body: &str, ctx: &mut Ctx) -> Vec<Block> {
    let label = crate::re(r"\\(label|tag)\{[^}]*\}|\\nonumber|\\notag");
    // the space asked for after a row, \\[1mm], is not maths
    let gap = crate::re(r"^\s*\[\s*-?(?:\d+\.?\d*|\.\d+)\s*(?:pt|in|cm|mm|em|ex|bp|pc)\s*\]");
    split_top(body, "\\\\")
        .into_iter()
        .map(|row| gap.replace(&row, "").into_owned())
        .map(|row| split_top(&label.replace_all(&row, ""), "&").join(" ").trim().to_string())
        .filter(|r| !r.is_empty())
        .map(|latex| Block::Equation { latex: math_ok(latex, &mut ctx.notes) })
        .collect()
}

fn box_args(name: &str) -> Option<usize> {
    Some(match name {
        "fbox" | "framebox" | "mbox" | "makebox" => 0,
        "parbox" | "colorbox" | "textcolor" => 1,
        "fcolorbox" => 2,
        _ => return None,
    })
}
fn box_content(src: &str, mut i: usize, before: usize) -> R<Option<(String, usize)>> {
    while let Some((_, e)) = optional(src, i) {
        i = e;
    }
    for _ in 0..before {
        match group(src, i)? {
            Some((_, e)) => i = e,
            None => return Ok(None),
        }
    }
    group(src, i)
}

fn read_blocks(src: &str, ctx: &mut Ctx, list_level: usize) -> R<Vec<Block>> {
    let mut blocks = Vec::new();
    let mut para = String::new();
    let flush = |para: &mut String, blocks: &mut Vec<Block>, ctx: &mut Ctx| {
        if !para.trim().is_empty() {
            let runs = match inline_runs(para, Style::default(), ctx) {
                Ok(r) => r,
                Err(e) => {
                    let words = crate::re(r"\\[A-Za-z]+\*?").replace_all(para, " ").replace(['{', '}'], "");
                    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
                    let short: String = words.chars().take(60).collect();
                    ctx.notes.push(format!("A paragraph could not be read fully ({e}); its words are kept as typed: {short}"));
                    if words.is_empty() { vec![] } else { vec![Run::text(&words, Style::default())] }
                }
            };
            if !runs.is_empty() {
                blocks.push(Block::Paragraph { runs });
            }
        }
        para.clear();
    };
    let blank = crate::re(r"^\n[ \t]*\n");
    let cmd_re = crate::re(r"^\\([A-Za-z]+)(\*?)");
    let centred_re = crate::re(r"^(\\textbf\s*\{\s*)?\\centerline\s*\{");
    let large_re = crate::re(r"\\(?:large|Large|LARGE|huge|Huge)([^A-Za-z]|$)");
    let box_block = crate::re(r"\\begin\{|\n[ \t]*\n|\$\$|\\\[|\\par([^A-Za-z]|$)");
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        if let Some(m) = blank.find(rest) {
            flush(&mut para, &mut blocks, ctx);
            i += m.end();
            continue;
        }
        if rest.starts_with("\\\\") {
            para.push_str("\\\\");
            i += 2;
            continue;
        }
        if rest.starts_with("$$") || rest.starts_with("\\[") {
            let close = if rest.starts_with("$$") { "$$" } else { "\\]" };
            match src[i + 2..].find(close) {
                None => {
                    ctx.notes.push(format!("Display maths opened with {} is never closed; what follows is read as text.", &rest[..2]));
                    i += 2;
                    continue;
                }
                Some(e) => {
                    let end = i + 2 + e;
                    flush(&mut para, &mut blocks, ctx);
                    let rows = display_rows(&src[i + 2..end], ctx);
                    blocks.extend(rows);
                    i = end + 2;
                    continue;
                }
            }
        }
        let step: R<Option<usize>> = (|| {
            let cmd = cmd_re.captures(rest);
            let cname = cmd.as_ref().map(|c| c[1].to_string()).unwrap_or_default();
            let clen = cmd.as_ref().map(|c| c.get(0).unwrap().end()).unwrap_or(0);
            if let Some(level) = section_level(&cname) {
                flush(&mut para, &mut blocks, ctx);
                let mut j = i + clen;
                if let Some((_, e)) = optional(src, j) {
                    j = e;
                }
                if let Some((g, e)) = group(src, j)? {
                    let runs = inline_runs(&g, Style::default(), ctx)?;
                    blocks.push(Block::Heading { level: level + ctx.heading_shift, runs });
                    return Ok(Some(e));
                }
            }
            if ["newpage", "clearpage", "pagebreak", "cleardoublepage"].contains(&cname.as_str()) {
                flush(&mut para, &mut blocks, ctx);
                blocks.push(Block::PageBreak);
                return Ok(Some(i + clen));
            }
            if let Some(c) = centred_re.captures(rest) {
                let gstart = i + c.get(0).unwrap().end() - 1;
                if let Some((g, e)) = group(src, gstart)?
                    && large_re.is_match(&g)
                {
                    let close = if c.get(1).is_some() { crate::re(r"^\s*\}").find(&src[e..]).map(|m| m.end()).unwrap_or(0) } else { 0 };
                    flush(&mut para, &mut blocks, ctx);
                    let runs: Vec<Run> = inline_runs(&g, Style::default(), ctx)?.into_iter().map(|r| Run { underline: false, ..r }).collect();
                    blocks.push(Block::Heading { level: 1 + ctx.heading_shift, runs });
                    return Ok(Some(e + close));
                }
            }
            if ["vskip", "vfill", "bigskip", "medskip", "smallskip"].contains(&cname.as_str()) {
                flush(&mut para, &mut blocks, ctx);
                let extra = if cname == "vskip" { skip_length(&src[i + clen..]) } else { 0 };
                return Ok(Some(i + clen + extra));
            }
            if cname == "par" && !src[i + 4..].chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
                flush(&mut para, &mut blocks, ctx);
                return Ok(Some(i + 4));
            }
            if cname == "includegraphics" {
                flush(&mut para, &mut blocks, ctx);
                let mut j = i + clen;
                if let Some((_, e)) = optional(src, j) {
                    j = e;
                }
                let g = group(src, j)?;
                blocks.push(Block::Note {
                    text: format!("Picture: {} (pictures are not part of the .tex file, so it is not shown).", g.as_ref().map(|x| x.0.as_str()).unwrap_or("a picture")),
                });
                return Ok(Some(g.map(|x| x.1).unwrap_or(j)));
            }
            if cname == "caption"
                && let Some((g, e)) = group(src, i + clen)?
            {
                flush(&mut para, &mut blocks, ctx);
                let mut runs = vec![Run { text: Some("Caption: ".into()), italic: true, ..Default::default() }];
                runs.extend(inline_runs(&g, Style { italic: true, ..Default::default() }, ctx)?);
                blocks.push(Block::Paragraph { runs });
                return Ok(Some(e));
            }
            if ["input", "include", "subfile"].contains(&cname.as_str())
                && let Some((g, e)) = group(src, i + clen)?
            {
                flush(&mut para, &mut blocks, ctx);
                blocks.push(Block::Note { text: format!("This file includes another file, {}, which was not read. Import that file on its own.", g.trim()) });
                return Ok(Some(e));
            }
            if let Some(before) = box_args(&cname)
                && let Some((inner, e)) = box_content(src, i + clen, before)?
                && box_block.is_match(&inner)
            {
                flush(&mut para, &mut blocks, ctx);
                let inner_blocks = read_blocks(&inner, ctx, list_level)?;
                blocks.extend(inner_blocks);
                return Ok(Some(e));
            }
            if cname == "begin" {
                let Some((g, gend)) = group(src, i + clen)? else { return Ok(Some(i + clen)) };
                let name = g.trim().to_string();
                let (end_at, after) = match environment_end(src, gend, &name) {
                    Ok(x) => x,
                    Err(e) => {
                        ctx.notes.push(format!("{e} What follows it is read as ordinary text."));
                        flush(&mut para, &mut blocks, ctx);
                        return Ok(Some(gend));
                    }
                };
                let body = &src[gend..end_at];
                flush(&mut para, &mut blocks, ctx);
                match environment(&name, body, ctx, list_level) {
                    Ok(b) => blocks.extend(b),
                    Err(e) => {
                        ctx.notes.push(format!("The {name} here could not be read ({e})."));
                        if !["tikzpicture", "tabular", "tabularx", "array", "longtable", "axis"].contains(&name.as_str())
                            && let Ok(b) = read_blocks(body, ctx, list_level)
                        {
                            blocks.extend(b);
                        }
                    }
                }
                return Ok(Some(after));
            }
            Ok(None)
        })();
        match step {
            Ok(Some(next)) => {
                i = next;
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                let short: String = rest.chars().take(40).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
                ctx.notes.push(format!("Something here could not be read ({e}): {short}"));
            }
        }
        let c = rest.chars().next().unwrap();
        para.push(c);
        i += c.len_utf8();
    }
    flush(&mut para, &mut blocks, ctx);
    Ok(blocks)
}

fn title_case(name: &str) -> String {
    let n = name.replace('*', "");
    let mut c = n.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => n,
    }
}

fn environment(name: &str, body: &str, ctx: &mut Ctx, list_level: usize) -> R<Vec<Block>> {
    if DISPLAY_MATH.contains(&name) {
        let body = if name.starts_with("alignat") { crate::re(r"^\s*\{[^}]*\}").replace(body, "").to_string() } else { body.to_string() };
        return Ok(display_rows(&body, ctx));
    }
    match name {
        "itemize" | "description" => return list_blocks(body, false, ctx, list_level),
        "enumerate" => return list_blocks(body, true, ctx, list_level),
        "tabular" | "tabularx" | "array" | "longtable" => return Ok(vec![table_block(body, ctx)?]),
        "tikzpicture" => {
            let styles = std::mem::take(&mut ctx.styles);
            let mut t = crate::textikz::TikzCtx { notes: &mut ctx.notes, styles: &styles };
            let blocks = crate::textikz::tikz_blocks(body, &mut t);
            ctx.styles = styles;
            return Ok(blocks
                .into_iter()
                .map(|b| match b {
                    crate::textikz::TikzBlock::Graph(graph) => Block::Graph { graph },
                    crate::textikz::TikzBlock::Paragraph(text) => Block::Paragraph { runs: vec![Run::text(&text, Style::default())] },
                    crate::textikz::TikzBlock::Note(text) => Block::Note { text },
                })
                .collect());
        }
        "verbatim" | "lstlisting" | "minted" => {
            let t = crate::re(r"^\s*(\[[^\]]*\]|\{[^}]*\})?\n?").replace(body, "").to_string();
            let t = t.strip_suffix('\n').unwrap_or(&t).to_string();
            return Ok(vec![Block::Paragraph { runs: vec![Run::text(&t, Style::default())] }]);
        }
        "document" => return read_blocks(body, ctx, list_level),
        "questions" => return question_blocks(body, ctx, list_level),
        _ => {}
    }
    if let Some((item, label)) = exam_list(name) {
        return exam_blocks(body, item, label, ctx, list_level);
    }
    if ctx.exam && ["solution", "solutionorbox", "solutionorlines", "solutionordottedlines", "solutionorgrid"].contains(&name) && !ctx.print_answers {
        return Ok(vec![]);
    }
    let theorems = crate::re(r"(?i)^(theorem|lemma|corollary|proposition|definition|example|exercise|problem|solution|remark|note|proof|claim|question|answer)\*?$");
    if theorems.is_match(name) {
        let opt = optional(body, 0).filter(|_| body.trim_start().starts_with('['));
        let title = title_case(name);
        let inner_src = match &opt {
            Some((_, e)) => &body[*e..],
            None => body,
        };
        let mut inner = read_blocks(inner_src, ctx, list_level)?;
        let label = Run { text: Some(format!("{title}{}. ", opt.as_ref().map(|o| format!(" ({})", o.0)).unwrap_or_default())), bold: true, ..Default::default() };
        match inner.first_mut() {
            Some(Block::Paragraph { runs }) => runs.insert(0, label),
            _ => inner.insert(0, Block::Paragraph { runs: vec![label] }),
        }
        return Ok(inner);
    }
    let inner = if ["minipage", "tabular", "multicols"].iter().any(|p| name.starts_with(p)) {
        crate::re(r"^\s*(\[[^\]]*\])?(\{[^}]*\})?").replace(body, "").to_string()
    } else {
        body.to_string()
    };
    let mut out = if name == "abstract" { vec![Block::Heading { level: 2 + ctx.heading_shift, runs: vec![Run::text("Abstract", Style::default())] }] } else { vec![] };
    out.extend(read_blocks(&inner, ctx, list_level)?);
    Ok(out)
}

fn question_blocks(body: &str, ctx: &mut Ctx, list_level: usize) -> R<Vec<Block>> {
    let src = crate::re(r"\\(bonusquestion|bonustitledquestion)([^A-Za-z]|$)")
        .replace_all(body, |c: &regex::Captures| format!("{}{}", if &c[1] == "bonusquestion" { "\\question" } else { "\\titledquestion" }, &c[2]))
        .to_string();
    let src = crate::re(r"\\titledquestion\s*\{((?:[^{}]|\{[^{}]*\})*)\}").replace_all(&src, "\\question\x01$1\x02").to_string();
    let mut out = Vec::new();
    for (k, part) in split_top(&src, "\\question").into_iter().skip(1).enumerate() {
        let mut text = part.as_str();
        let title = crate::re(r"^\x01([^\x02]*)\x02").captures(text).map(|c| (c[1].to_string(), c.get(0).unwrap().end()));
        if let Some((_, e)) = &title {
            text = &text[*e..];
        }
        let points = crate::re(r"^\s*\[\s*(\d+(?:\.\d+)?)\s*\]").captures(text).map(|c| (c[1].to_string(), c.get(0).unwrap().end()));
        if let Some((_, e)) = &points {
            text = &text[*e..];
        }
        let words = format!(
            "Question {}{}{}",
            k + 1,
            title.as_ref().map(|t| format!(": {}", t.0.trim())).unwrap_or_default(),
            points.as_ref().map(|p| format!(" ({} {})", p.0, if p.0 == "1" { "point" } else { "points" })).unwrap_or_default()
        );
        out.push(Block::Heading { level: (1 + ctx.heading_shift).min(6), runs: vec![Run::text(&words, Style::default())] });
        out.extend(read_blocks(text, ctx, list_level)?);
    }
    Ok(out)
}

fn exam_list(name: &str) -> Option<(&'static str, fn(usize) -> String)> {
    fn letters(k: usize) -> String {
        format!("({})", (b'a' + k as u8) as char)
    }
    fn roman(k: usize) -> String {
        ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"].get(k).map(|r| format!("{r}.")).unwrap_or_else(|| format!("{}.", k + 1))
    }
    fn greek(k: usize) -> String {
        format!("{}.", char::from_u32(945 + k as u32).unwrap_or('?'))
    }
    fn capital(k: usize) -> String {
        format!("{}.", (b'A' + k as u8) as char)
    }
    Some(match name {
        "parts" => ("part", letters),
        "subparts" => ("subpart", roman),
        "subsubparts" => ("subsubpart", greek),
        "choices" | "oneparchoices" | "checkboxes" | "oneparcheckboxes" => ("choice", capital),
        _ => return None,
    })
}

fn exam_blocks(body: &str, item: &str, label: fn(usize) -> String, ctx: &mut Ctx, list_level: usize) -> R<Vec<Block>> {
    let src = crate::re(r"\\CorrectChoice([^A-Za-z]|$)").replace_all(body, "\\choice$1").to_string();
    let parts = split_top(&src, &format!("\\{item}"));
    let pts = crate::re(r"^\s*\[\s*(\d+(?:\.\d+)?)\s*\]");
    let items: Vec<String> = parts[1..]
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let points = pts.captures(p).map(|c| (c[1].to_string(), c.get(0).unwrap().end()));
            let rest = points.as_ref().map(|x| &p[x.1..]).unwrap_or(p);
            format!(
                "\\item[{}{}]{rest}",
                label(k),
                points.as_ref().map(|x| format!(" ({} {})", x.0, if x.0 == "1" { "point" } else { "points" })).unwrap_or_default()
            )
        })
        .collect();
    let mut out = if parts[0].trim().is_empty() { vec![] } else { read_blocks(&parts[0], ctx, list_level)? };
    out.extend(list_blocks(&items.join(""), false, ctx, list_level)?);
    Ok(out)
}

enum Seq {
    Item(Item, bool),
    Block(Block),
}

fn list_blocks(body: &str, ordered: bool, ctx: &mut Ctx, level: usize) -> R<Vec<Block>> {
    let mut seq: Vec<Seq> = Vec::new();
    for part in split_top(body, "\\item").into_iter().skip(1) {
        let mut text = part.as_str();
        let mut label = None;
        if text.trim_start().starts_with('[')
            && let Some((l, e)) = optional(text, 0)
        {
            label = Some(l);
            text = &text[e..];
        }
        let inner = read_blocks(text, ctx, level + 1)?;
        let runs = match &label {
            Some(l) => vec![Run { text: Some(format!("{l} ")), bold: !ordered, ..Default::default() }],
            None => vec![],
        };
        seq.push(Seq::Item(Item { runs, level }, false));
        let mut current: Option<usize> = Some(seq.len() - 1);
        let item_index = seq.len() - 1;
        for b in inner {
            match b {
                Block::List { items, .. } => {
                    for it in items {
                        seq.push(Seq::Item(it, false));
                    }
                    seq.push(Seq::Item(Item { runs: vec![], level: level + 1 }, true));
                    current = Some(seq.len() - 1);
                }
                other => {
                    let Some(ci) = current else {
                        seq.push(Seq::Block(other));
                        continue;
                    };
                    let Seq::Item(cur, _) = &mut seq[ci] else { unreachable!() };
                    match other {
                        Block::Paragraph { runs } => {
                            if !cur.runs.is_empty() && !(ci == item_index && label.is_some() && cur.runs.len() == 1) {
                                cur.runs.push(Run::br());
                            }
                            cur.runs.extend(runs);
                        }
                        Block::Equation { latex } => {
                            if !cur.runs.is_empty() {
                                cur.runs.push(Run::text(" ", Style::default()));
                            }
                            cur.runs.push(Run::latex(latex));
                        }
                        other => {
                            seq.push(Seq::Block(other));
                            current = None;
                        }
                    }
                }
            }
        }
    }
    let mut out: Vec<Block> = Vec::new();
    let mut count: Vec<usize> = Vec::new();
    let mut list_open: Option<usize> = None; // index in out
    for e in seq {
        match e {
            Seq::Block(b) => {
                out.push(b);
                list_open = None;
            }
            Seq::Item(it, more) => {
                if more && it.runs.is_empty() {
                    continue;
                }
                if count.len() <= it.level {
                    count.resize(it.level + 1, 0);
                }
                count[it.level] += 1;
                count.truncate(it.level + 1);
                let new_list = match list_open.and_then(|k| match &out[k] {
                    Block::List { items, .. } => Some(items[0].level),
                    _ => None,
                }) {
                    None => true,
                    Some(first_level) => it.level < first_level,
                };
                if new_list {
                    let c = count[it.level];
                    out.push(Block::List { ordered, items: vec![], start: (c > 1).then_some(c) });
                    list_open = Some(out.len() - 1);
                }
                if let Some(k) = list_open
                    && let Block::List { items, .. } = &mut out[k]
                {
                    items.push(it);
                }
            }
        }
    }
    if out.is_empty() {
        out.push(Block::List { ordered, items: vec![], start: None });
    }
    Ok(out)
}

fn table_block(body: &str, ctx: &mut Ctx) -> R<Block> {
    let spec = group(body, 0)?;
    let rows_src = split_top(if spec.is_some() && body.trim_start().starts_with('{') { &body[spec.as_ref().unwrap().1..] } else { body }, "\\\\");
    let rules = crate::re(r"\\(hline|toprule|midrule|bottomrule|cline\{[^}]*\})");
    let multi = crate::re(r"\\multicolumn\{[^}]*\}\{[^}]*\}");
    let mut rows = Vec::new();
    for r in &rows_src {
        let r = rules.replace_all(r, "").trim().to_string();
        if r.is_empty() {
            continue;
        }
        let mut cells = Vec::new();
        for cell in split_top(&r, "&") {
            cells.push(inline_runs(&multi.replace_all(&cell, ""), Style::default(), ctx)?);
        }
        rows.push(cells);
    }
    let first_two = format!("{}\\\\", rows_src.iter().take(2).cloned().collect::<Vec<_>>().join("\\\\"));
    let header = crate::re(r"^[^\\]*?(\\\\)\s*\\(hline|midrule)").is_match(&first_two)
        || rows_src.get(1).is_some_and(|r| crate::re(r"\\(hline|midrule)").is_match(r));
    Ok(Block::Table { rows, header })
}

/// The source without its % comments (a % inside \url, \href, \verb or verbatim stays).
fn without_comments(src: &str) -> String {
    let mut verbatim: Option<String> = None;
    let mut out = Vec::new();
    let mark = crate::re(r"^\\(url|href|verb\*?|begin\{(verbatim|lstlisting|minted)\})");
    for line in src.split('\n') {
        if let Some(v) = &verbatim {
            if line.contains(&format!("\\end{{{v}}}")) {
                verbatim = None;
            }
            out.push(line.to_string());
            continue;
        }
        let mut depth = 0;
        let mut cut = None;
        let mut i = 0;
        let bytes = line.as_bytes();
        while i < line.len() {
            let ch = bytes[i] as char;
            if ch == '\\' {
                if let Some(m) = mark.captures(&line[i..]) {
                    let whole = m.get(0).unwrap().end();
                    if m[1].starts_with("verb") {
                        let delim = line[i + whole..].chars().next();
                        let end = delim.and_then(|d| line[i + whole + d.len_utf8()..].find(d).map(|e| i + whole + d.len_utf8() + e));
                        i = end.map(|e| e + 1).unwrap_or(line.len());
                        continue;
                    }
                    if let Some(env) = m.get(2) {
                        if !line[i..].contains(&format!("\\end{{{}}}", env.as_str())) {
                            verbatim = Some(env.as_str().to_string());
                        }
                        break;
                    }
                    if line[i + whole..].starts_with('{') {
                        depth += 1;
                        i += whole + 1;
                        continue;
                    }
                }
                i += 1;
                if i < line.len() {
                    i += line[i..].chars().next().unwrap().len_utf8();
                }
                continue;
            }
            if depth > 0 && ch == '{' {
                depth += 1;
            } else if depth > 0 && ch == '}' {
                depth -= 1;
            } else if ch == '%' && depth == 0 {
                cut = Some(i);
                break;
            }
            i += line[i..].chars().next().unwrap().len_utf8();
        }
        out.push(match cut {
            Some(c) => line[..c].to_string(),
            None => line.to_string(),
        });
    }
    out.join("\n")
}

pub struct Imported {
    pub title: Option<String>,
    pub blocks: Vec<Block>,
    pub notes: Vec<String>,
}

pub fn tex_to_blocks(source: &str) -> R<Imported> {
    let mut notes = Vec::new();
    let no_comments = without_comments(&source.replace("\r\n", "\n").replace('\r', "\n"));
    let macros = collect_macros(&no_comments, &mut notes);
    let begin = no_comments.find("\\begin{document}");
    let end = no_comments.rfind("\\end{document}");
    let preamble = begin.map(|b| no_comments[..b].to_string()).unwrap_or_default();
    let mut body = match begin {
        Some(b) => no_comments[b + "\\begin{document}".len()..end.unwrap_or(no_comments.len()).max(b + "\\begin{document}".len())].to_string(),
        None => no_comments.clone(),
    };
    let mut ctx = Ctx {
        notes: vec![],
        unknown: BTreeSet::new(),
        heading_shift: 0,
        exam: crate::re(r"\\documentclass\s*(\[[^\]]*\])?\s*\{exam\}").is_match(&preamble),
        print_answers: crate::re(r"\\printanswers\b|\\documentclass\s*\[[^\]]*\banswers\b").is_match(&no_comments),
        styles: crate::textikz::tikz_styles(&format!("{preamble}{body}")),
    };
    ctx.notes = notes;
    body = crate::re(r"\\(?:re)?newcommand\*?\s*\{?\\(?:[A-Za-z@]+|[^A-Za-z@\s{}\\])\}?(\[\d\])?(\[[^\]]*\])?").replace_all(&body, "\\DROPDEF").to_string();
    body = crate::re(r"\\DeclareMathOperator\*?\s*\{\\[A-Za-z]+\}").replace_all(&body, "\\DROPDEF").to_string();
    body = crate::re(r"\\DROPDEF\s*\{(?:[^{}]|\{(?:[^{}]|\{[^{}]*\})*\})*\}").replace_all(&body, "").to_string();
    body = expand_macros(&body, &macros)?;
    let all = format!("{preamble}{body}");
    let title_of = |name: &str, notes: &mut Vec<String>| -> Option<String> {
        let re = crate::re(&format!(r"\\{name}\s*(\[[^\]]*\])?\s*\{{"));
        let m = re.find(&all)?;
        match group(&all, m.end() - 1) {
            Ok(g) => g.map(|x| x.0),
            Err(_) => {
                notes.push(format!("The \\{name} could not be read."));
                None
            }
        }
    };
    let mut title = title_of("title", &mut ctx.notes);
    let author = title_of("author", &mut ctx.notes);
    if title.is_none() {
        let top = crate::re(r"^\s*(?:\\noindent\s*)?(\\textbf\s*\{\s*)?\\centerline\s*\{");
        if let Some(c) = top.captures(&body) {
            let gstart = c.get(0).unwrap().end() - 1;
            if let Ok(Some((g, e))) = group(&body, gstart)
                && crate::re(r"\\(?:Large|LARGE|huge|Huge)([^A-Za-z]|$)").is_match(&g)
            {
                let close = if c.get(1).is_some() { crate::re(r"^\s*\}").find(&body[e..]).map(|m| m.end()).unwrap_or(0) } else { 0 };
                title = Some(g);
                body = body[e + close..].to_string();
            }
        }
    }
    body = crate::re(r"\\(title|author|date)\s*\{(?:[^{}]|\{[^{}]*\})*\}").replace_all(&body, "").to_string();
    ctx.heading_shift = if title.is_some() { 1 } else { 0 };
    let mut blocks = Vec::new();
    if let Some(t) = &title {
        let runs = inline_runs(&expand_macros(t, &macros)?, Style::default(), &mut ctx)?;
        blocks.push(Block::Heading { level: 1, runs });
    }
    if let Some(a) = &author {
        let runs = inline_runs(&expand_macros(&a.replace("\\and", ", "), &macros)?, Style::default(), &mut ctx)?;
        blocks.push(Block::Paragraph { runs });
    }
    match read_blocks(&body, &mut ctx, 0) {
        Ok(b) => blocks.extend(b),
        Err(e) => {
            ctx.notes.push(format!("Part of this file could not be read ({e})."));
            for chunk in crate::re(r"\n[ \t]*\n").split(&body) {
                match read_blocks(chunk, &mut ctx, 0) {
                    Ok(b) => blocks.extend(b),
                    Err(_) => blocks.push(Block::Paragraph { runs: vec![Run::text(&chunk.split_whitespace().collect::<Vec<_>>().join(" "), Style::default())] }),
                }
            }
        }
    }
    for b in &mut blocks {
        if let Block::Heading { level, .. } = b {
            *level = (*level).min(6);
        }
        // lines drawn inside an equation (\vcenter{\hbox{\rule{0.4pt}{3em}}}) say nothing
        if let Block::Equation { latex } = b
            && latex.contains("\\rule")
        {
            let bare = crate::re(r"\\rule\s*(?:\[[^\]]*\])?\s*\{[^{}]*\}\s*\{[^{}]*\}").replace_all(latex, "").into_owned();
            *latex = crate::re(r"\\vcenter\s*\{\s*(?:\\hbox\s*\{\s*\}\s*)?\}|\\hbox\s*\{\s*\}").replace_all(&bare, "").trim().to_string();
        }
    }
    // an equation of spaces only (room left on the page) is not an equation
    blocks.retain(|b| !matches!(b, Block::Equation { latex } if crate::re(r"^(?:\s|~|\\q?quad|\\[,;:! ])*$").is_match(latex)));
    if !ctx.unknown.is_empty() {
        ctx.notes.push(format!(
            "These commands are not known to the notebook, so only their text was kept: {}.",
            ctx.unknown.iter().map(|n| format!("\\{n}")).collect::<Vec<_>>().join(", ")
        ));
    }
    let title_words = match &title {
        Some(t) => {
            let runs = inline_runs(&expand_macros(t, &macros)?, Style::default(), &mut ctx)?;
            Some(runs.iter().map(|r| r.text.clone().unwrap_or_else(|| if r.line_break { " ".into() } else { String::new() })).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "))
        }
        None => None,
    };
    Ok(Imported { title: title_words, blocks, notes: ctx.notes })
}

// ---------- blocks as the document's HTML ----------

fn runs_html(runs: &[Run]) -> String {
    let mut out = String::new();
    for r in runs {
        if r.line_break {
            out.push_str("<br>");
            continue;
        }
        if let Some(l) = &r.latex {
            out.push_str(&format!(r#"<span class="eq" contenteditable="false" data-latex="{}"></span>"#, escape_attr(l)));
            continue;
        }
        let mut node = escape_text(r.text.as_deref().unwrap_or(""));
        for (on, tag) in [(r.underline, "u"), (r.italic, "i"), (r.bold, "b")] {
            if on {
                node = format!("<{tag}>{node}</{tag}>");
            }
        }
        out.push_str(&node);
    }
    out
}

pub fn blocks_html(blocks: &[Block]) -> String {
    let mut n = 0;
    blocks_html_with(blocks, &mut |_| {
        n += 1;
        format!("g{n}")
    })
}

/// "Example 1:" in bold at the start of a paragraph or list item, as lecture notes write it, as a
/// heading at level 3 (as examples are in a PDF's pages), so H and 3 go from example to example.
/// The rest of the paragraph follows it.
fn with_example_headings(blocks: &[Block]) -> Vec<Block> {
    let start = crate::re(r"(?i)^\s*(Example\s+\d+[a-z]?(?:\s*\([^()]{2,60}\))?)\s*[:.]?\s*$");
    // the heading's words and the runs after them, when these runs start with an example's label
    let split = |runs: &[Run]| -> Option<(Run, Vec<Run>)> {
        let first = runs.iter().position(|r| r.line_break || r.latex.is_some() || r.text.as_deref().is_some_and(|t| !t.trim().is_empty()))?;
        let label = start.captures(runs[first].text.as_deref().filter(|_| runs[first].bold)?)?[1].to_string();
        let mut rest = runs[first + 1..].to_vec();
        if let Some(t) = rest.first_mut().and_then(|r| r.text.as_mut()) {
            *t = t.trim_start_matches([':', ' ', '\u{a0}']).to_string();
        }
        rest.retain(|r| r.line_break || r.latex.is_some() || r.text.as_deref().is_some_and(|t| !t.is_empty()));
        Some((Run { text: Some(label), ..Default::default() }, rest))
    };
    let mut out = Vec::new();
    for b in blocks {
        match b {
            Block::Paragraph { runs } => match split(runs) {
                Some((label, rest)) => {
                    out.push(Block::Heading { level: 3, runs: vec![label] });
                    if !rest.is_empty() {
                        out.push(Block::Paragraph { runs: rest });
                    }
                }
                None => out.push(b.clone()),
            },
            // a list whose items are the examples: each is a heading and a paragraph; the items
            // between them (the parts of an example) stay lists
            Block::List { ordered, items, start: first } if items.iter().any(|it| split(&it.runs).is_some()) => {
                let mut part: Vec<Item> = Vec::new();
                let mut from = *first;
                for it in items {
                    let Some((label, rest)) = split(&it.runs) else {
                        part.push(it.clone());
                        continue;
                    };
                    if !part.is_empty() {
                        out.push(Block::List { ordered: *ordered, items: std::mem::take(&mut part), start: from });
                    }
                    from = None;
                    out.push(Block::Heading { level: 3, runs: vec![label] });
                    if !rest.is_empty() {
                        out.push(Block::Paragraph { runs: rest });
                    }
                }
                if !part.is_empty() {
                    out.push(Block::List { ordered: *ordered, items: part, start: from });
                }
            }
            _ => out.push(b.clone()),
        }
    }
    out
}

/// The blocks as HTML; each graph is handed to `add_graph`, which keeps it and gives its id.
pub fn blocks_html_with(blocks: &[Block], add_graph: &mut dyn FnMut(&serde_json::Value) -> String) -> String {
    let mut out = String::new();
    for b in &with_example_headings(blocks) {
        match b {
            Block::Graph { graph } => {
                let id = add_graph(graph);
                let words = graph.get("summary").and_then(|v| v.as_str()).unwrap_or("");
                out.push_str(&format!(
                    r#"<p class="graph-line" data-graph-id="{}">{}</p>"#,
                    escape_attr(&id),
                    escape_text(&crate::doc::graph_line_text("Graph", &words))
                ));
            }
            Block::Heading { level, runs } => {
                let l = (*level).min(4);
                out.push_str(&format!("<h{l}>{}</h{l}>", runs_html(runs)));
            }
            Block::Equation { latex } => out.push_str(&format!(
                r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="{}" data-display="true"></span></p>"#,
                escape_attr(latex)
            )),
            Block::PageBreak => out.push_str(r#"<hr class="page-break">"#),
            Block::Note { text } => out.push_str(&format!(r#"<p class="figure-line">{}</p>"#, escape_text(text))),
            Block::Table { rows, header } => {
                out.push_str("<table>");
                for (n, cells) in rows.iter().enumerate() {
                    out.push_str("<tr>");
                    for c in cells {
                        if n == 0 && *header {
                            out.push_str(&format!(r#"<th scope="col">{}</th>"#, runs_html(c)));
                        } else {
                            out.push_str(&format!("<td>{}</td>", runs_html(c)));
                        }
                    }
                    out.push_str("</tr>");
                }
                out.push_str("</table>");
            }
            Block::List { ordered, items, start } => {
                let tag = if *ordered { "ol" } else { "ul" };
                let base = items.first().map(|i| i.level).unwrap_or(0);
                let mut attrs = String::new();
                if let (Some(s), true) = (start, *ordered) {
                    attrs.push_str(&format!(r#" start="{s}""#));
                }
                if base > 0 {
                    attrs.push_str(&format!(r#" data-level="{base}""#));
                }
                out.push_str(&format!("<{tag}{attrs}>"));
                let mut depth = 0usize;
                let mut open_li = false;
                for it in items {
                    let level = it.level.saturating_sub(base);
                    while depth > level {
                        out.push_str(&format!("</li></{tag}>"));
                        depth -= 1;
                    }
                    while depth < level {
                        if !open_li {
                            out.push_str("<li>");
                        }
                        out.push_str(&format!("<{tag}>"));
                        depth += 1;
                        open_li = false;
                    }
                    if open_li {
                        out.push_str("</li>");
                    }
                    out.push_str(&format!("<li>{}", runs_html(&it.runs)));
                    open_li = true;
                }
                if open_li {
                    out.push_str("</li>");
                }
                while depth > 0 {
                    out.push_str(&format!("</{tag}></li>"));
                    depth -= 1;
                }
                out.push_str(&format!("</{tag}>"));
            }
            Block::Paragraph { runs } => out.push_str(&format!("<p>{}</p>", runs_html(runs))),
        }
    }
    out
}
