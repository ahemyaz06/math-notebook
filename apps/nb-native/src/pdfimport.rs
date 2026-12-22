//! Import > PDF: each page nb-core read (its Markdown and LaTeX) as lines of the document:
//! "Page n" as a heading;
//! problems and examples as headings with an answer line after them; display equations on lines
//! of their own; tables; **bold** and $inline maths$; the reader's notes as review notes (F8).

use crate::html::{escape_attr, escape_text};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum PBlock {
    Figure { kind: String, lines: Vec<String>, start: usize, end: usize },
    Display { tex: String, start: usize, end: usize },
    Heading { text: String, start: usize },
    Table { rows: Vec<String>, start: usize, end: usize },
    Problem { number: String, start: usize },
    Example { label: String, start: usize },
    Paragraph { text: String, start: usize, end: usize },
}
impl PBlock {
    fn span(&self) -> (usize, usize) {
        match self {
            PBlock::Figure { start, end, .. } | PBlock::Display { start, end, .. } | PBlock::Table { start, end, .. } | PBlock::Paragraph { start, end, .. } => (*start, *end),
            PBlock::Heading { start, .. } | PBlock::Problem { start, .. } | PBlock::Example { start, .. } => (*start, *start),
        }
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The reader's Markdown as blocks.
pub fn parse_blocks(markdown: &str) -> Vec<PBlock> {
    let problem = crate::re(r"^(\d{1,3})\.\s+(.*)$");
    let example = crate::re(r"(?i)^\*{0,2}(Example\s+\d+[a-z]?(?:\s*\([a-z][^()*$]{2,60}\)\s*[:.])?)\s*[:.]?\*{0,2}\s*(.*)$");
    let example_start = crate::re(r"(?i)^\*{0,2}Example");
    let figure = crate::re(r#"(?i)^\s*\[FIGURE(?:\s+type="?([a-z_]+)"?)?([^\]]*)\]\s*(.*)$"#);
    let description = crate::re(r#"(?i)description="([^"]*)""#);
    let heading = crate::re(r"^(#{1,6})\s+(.*)$");
    let table = crate::re(r"^\|.*\|$");
    let rule = crate::re(r"^(---+|\*\*\*+)$");
    let lines: Vec<String> = markdown.replace('\r', "").split('\n').map(String::from).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        let t = line.trim();
        if t.is_empty() || t.starts_with("```") || rule.is_match(t) {
            i += 1;
            continue;
        }
        if let Some(m) = figure.captures(line) {
            let start = i;
            let mut body: Vec<String> = Vec::new();
            if let Some(d) = description.captures(m.get(2).map_or("", |x| x.as_str())) {
                body.push(d[1].to_string());
            }
            if let Some(rest) = m.get(3).filter(|r| !r.as_str().is_empty()) {
                body.push(rest.as_str().to_string());
            }
            i += 1;
            while i < lines.len() && !lines[i].trim().is_empty() {
                body.push(lines[i].clone());
                i += 1;
            }
            out.push(PBlock::Figure { kind: m.get(1).map_or("other", |k| k.as_str()).to_lowercase(), lines: body, start, end: i - 1 });
            continue;
        }
        if t.starts_with("$$") || t.starts_with("\\[") {
            let close = if t.starts_with("$$") { "$$" } else { "\\]" };
            let start = i;
            let mut tex = t[2..].to_string();
            if tex.trim().ends_with(close) && tex.trim().len() >= close.len() {
                let tt = tex.trim().to_string();
                tex = tt[..tt.len() - close.len()].to_string();
            } else {
                i += 1;
                while i < lines.len() && !lines[i].trim().ends_with(close) {
                    tex.push('\n');
                    tex.push_str(&lines[i]);
                    i += 1;
                }
                if i < lines.len() {
                    let l = lines[i].trim();
                    tex.push('\n');
                    tex.push_str(&l[..l.len() - close.len()]);
                }
            }
            out.push(PBlock::Display { tex: tex.trim().to_string(), start, end: i });
            i += 1;
            continue;
        }
        if let Some(m) = heading.captures(t) {
            out.push(PBlock::Heading { text: m[2].to_string(), start: i });
            i += 1;
            continue;
        }
        if table.is_match(t) {
            let start = i;
            let mut rows = Vec::new();
            while i < lines.len() && table.is_match(lines[i].trim()) {
                rows.push(lines[i].trim().to_string());
                i += 1;
            }
            out.push(PBlock::Table { rows, start, end: i - 1 });
            continue;
        }
        if indent(line) < 2
            && let Some(m) = problem.captures(t)
        {
            out.push(PBlock::Problem { number: m[1].to_string(), start: i });
            if !m[2].trim().is_empty() {
                out.push(PBlock::Paragraph { text: m[2].to_string(), start: i, end: i });
            }
            i += 1;
            continue;
        }
        if let Some(m) = example.captures(t)
            && example_start.is_match(t)
        {
            // ("Example 1 (Melting Snowball):" is a label as a whole)
            out.push(PBlock::Example { label: m[1].trim_end_matches([':', '.', ' ']).to_string(), start: i });
            if !m[2].trim().is_empty() {
                out.push(PBlock::Paragraph { text: crate::re(r"^\*+\s*").replace(&m[2], "").to_string(), start: i, end: i });
            }
            i += 1;
            continue;
        }
        // A paragraph runs until a blank line or another kind of block.
        let start = i;
        let mut text = vec![t.to_string()];
        i += 1;
        let ex_next = crate::re(r"(?i)^\*{0,2}Example\s+\d");
        let part = crate::re(r"(?i)^\([a-z]\)");
        while i < lines.len() {
            let next = lines[i].trim();
            if next.is_empty()
                || figure.is_match(next)
                || next.starts_with("$$")
                || next.starts_with("\\[")
                || crate::re(r"^#{1,6}\s").is_match(next)
                || table.is_match(next)
                || (indent(&lines[i]) < 2 && problem.is_match(next))
                || ex_next.is_match(next)
                || part.is_match(next)
            {
                break;
            }
            text.push(next.to_string());
            i += 1;
        }
        out.push(PBlock::Paragraph { text: text.join(" "), start, end: i - 1 });
    }
    out.into_iter().flat_map(|b| tidy(b, &example)).collect()
}

/// A block the page's layout ran together, taken apart:
/// - a bold "Example 4:" in the middle of a paragraph (the page leaves no gap above it) starts
///   the example, as at the start of a line;
/// - equations side by side, each with room after its = for an answer ("d/dx [c] =    d/dx [x^n]
///   ="), are one line each. Read as one they would say that the first equals the second.
fn tidy(block: PBlock, example: &regex::Regex) -> Vec<PBlock> {
    match block {
        PBlock::Paragraph { text, start, end } => {
            let Some(at) = crate::re(r"\S\s+(\*\*Example\s+\d)").captures(&text).map(|m| m.get(1).unwrap().start()) else {
                return vec![PBlock::Paragraph { text, start, end }];
            };
            let (before, rest) = text.split_at(at);
            let mut out = vec![PBlock::Paragraph { text: before.trim().to_string(), start, end }];
            if let Some(m) = example.captures(rest) {
                out.push(PBlock::Example { label: m[1].trim_end_matches([':', '.', ' ']).to_string(), start: end });
                let words = crate::re(r"^\*+\s*").replace(&m[2], "").to_string();
                if !words.trim().is_empty() {
                    out.extend(tidy(PBlock::Paragraph { text: words, start: end, end }, example));
                }
            }
            out
        }
        PBlock::Display { tex, start, end } => {
            let (mut parts, mut depth, mut last) = (Vec::new(), 0i32, 0usize);
            for m in crate::re(r"[{}]|=\s*\\q?quad\s").find_iter(&tex) {
                match m.as_str() {
                    "{" => depth += 1,
                    "}" => depth -= 1,
                    _ if depth == 0 && !tex[m.end()..].trim().is_empty() => {
                        parts.push(tex[last..m.start() + 1].trim().to_string());
                        last = m.end();
                    }
                    _ => {}
                }
            }
            parts.push(tex[last..].trim().to_string());
            parts.into_iter().map(|tex| PBlock::Display { tex, start, end }).collect()
        }
        other => vec![other],
    }
}

/// The cells of a table row: '| 1 | 3 |', '1 3 2', '1, 3, 2' or 'Row 2: 1, 3, 2' (None: not a row).
pub fn table_cells(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if crate::re(r"^\|.*\|$").is_match(t) {
        if crate::re(r"^\|[\s:|-]+\|$").is_match(t) {
            return None;
        }
        return Some(t.trim_start_matches('|').trim_end_matches('|').split('|').map(|c| c.trim().to_string()).collect());
    }
    let body = crate::re(r"(?i)^row\s*\d+\s*:\s*").replace(t, "").to_string();
    let cells: Vec<String> = crate::re(r"\s*[|,]\s*|\s+").split(&body).filter(|c| !c.is_empty()).map(String::from).collect();
    let cell = crate::re(r"^(?:[-−]?\d+(?:\.\d+)?|[A-Za-z]'*\([a-z]\)|[a-z]|\$[^$]+\$)$");
    let ok = cells.iter().filter(|c| cell.is_match(c)).count() as f64;
    (cells.len() >= 3 && ok >= 0.8 * cells.len() as f64).then_some(cells)
}

fn eq(latex: &str, display: bool) -> String {
    format!(
        r#"<span class="eq" contenteditable="false" data-latex="{}"{}></span>"#,
        escape_attr(latex),
        if display { r#" data-display="true""# } else { "" }
    )
}

/// Inline Markdown pieces: $maths$, \(maths\), **bold**. Text goes in as text only.
pub fn inline(text: &str) -> String {
    let pattern = crate::re(r"\$([^$]+)\$|\\\((.+?)\\\)|\*\*(.+?)\*\*");
    let mut out = String::new();
    let mut pos = 0;
    for m in pattern.captures_iter(text) {
        let whole = m.get(0).unwrap();
        out.push_str(&escape_text(&text[pos..whole.start()]));
        if let Some(b) = m.get(3) {
            out.push_str(&format!("<b>{}</b>", inline(b.as_str())));
        } else {
            out.push_str(&eq(m.get(1).or(m.get(2)).unwrap().as_str(), false));
        }
        pos = whole.end();
    }
    out.push_str(&escape_text(&text[pos..]));
    out
}

fn table_html(rows: &[String]) -> String {
    let mut out = String::from("<table>");
    for (n, cells) in rows.iter().filter_map(|r| table_cells(r)).enumerate() {
        out.push_str("<tr>");
        for c in cells {
            if n == 0 {
                out.push_str(&format!(r#"<th scope="col">{}</th>"#, inline(&c)));
            } else {
                out.push_str(&format!("<td>{}</td>", inline(&c)));
            }
        }
        out.push_str("</tr>");
    }
    out.push_str("</table>");
    out
}

/// A review note (F8 goes to it): the `data-warning` attribute on the line.
fn warning(notes: &[String]) -> String {
    format!(r#" data-warning="{}""#, escape_attr(&serde_json::to_string(notes).unwrap()))
}

/// Adds a class and attributes to the first tag of a piece of HTML, as the browser writes them
/// (classList.add puts a new class after the others; a new attribute goes last).
fn with_attrs(html: &str, class: Option<&str>, attrs: &str) -> String {
    let close = html.find('>').unwrap_or(html.len());
    let (mut tag, rest) = (html[..close].to_string(), &html[close..]);
    if let Some(c) = class {
        match tag.find(" class=\"") {
            Some(k) => {
                let v = k + 8;
                let q = v + tag[v..].find('"').unwrap_or(0);
                tag.insert_str(q, &format!(" {c}"));
            }
            None => tag.push_str(&format!(" class=\"{c}\"")),
        }
    }
    format!("{tag}{attrs}{rest}")
}

/// Where a page's graphs and pictures go: the notebook keeps each graph (and gives its id) and
/// each picture (and gives its name; None when it could not be read).
pub struct Sinks<'a> {
    pub doc_id: &'a str,
    pub graph: &'a mut dyn FnMut(Value) -> String,
    pub picture: &'a mut dyn FnMut(&str) -> Option<String>,
}

/// A graph line: short (its first sentence, F4 for the rest)
/// when asked, with the page's own picture under it when there is one.
fn graph_line(graph: Value, prefix: &str, short: bool, figure: Option<&Value>, sinks: &mut Sinks) -> String {
    let words = graph["summary"].as_str().unwrap_or("no description.").to_string();
    let id = (sinks.graph)(graph);
    let short = short && first_sentence(&words).is_some();
    let picture = picture_attr(figure, sinks);
    format!(
        r#"<p class="graph-line" data-graph-id="{}"{}{picture}>{}</p>"#,
        escape_attr(&id),
        if short { r#" data-short="true""# } else { "" },
        escape_text(&crate::doc::graph_line_text(prefix, &words))
    )
}

/// The first sentence, when there is more after it.
pub fn first_sentence(words: &str) -> Option<String> {
    let first = crate::re(r"^(.*?[.!?])\s+\S").captures(words)?[1].to_string();
    (first.len() < words.trim().len()).then_some(first)
}

/// data-picture="…" for a figure's PNG (its name: the document's first 12 letters and the file's;
/// for a pasted picture, the name the notebook gives it).
fn picture_attr(figure: Option<&Value>, sinks: &mut Sinks) -> String {
    let Some(file) = figure.and_then(|f| f["picture"].as_str()) else { return String::new() };
    // (a page's picture of a PDF in the store, or a pasted picture: doc_id "pasted")
    let ok = crate::re(r"^[\w-]+\.png$").is_match(file) && (sinks.doc_id == "pasted" || crate::re(r"^[a-f0-9]{64}$").is_match(sinks.doc_id));
    if !ok {
        return String::new();
    }
    match (sinks.picture)(file) {
        Some(name) => format!(r#" data-picture="{}""#, escape_attr(&name)),
        None => String::new(),
    }
}

fn figure_line(text: &str, figure: Option<&Value>, sinks: &mut Sinks) -> String {
    let picture = picture_attr(figure, sinks);
    format!(r#"<p class="figure-line"{picture}>{}</p>"#, escape_text(text))
}

/// The graph a figure's numbers describe, as the notebook keeps it.
fn graph_of(numbers: &Value, summary: &str) -> Value {
    let g = &numbers["graph"];
    let mut out = serde_json::json!({"summary": summary, "span": g["axis_span"], "curves": g["curves"], "points": g["points"]});
    // (what the reader left out is kept too: the description is written again when the graph changes)
    for k in ["marks", "left_out"] {
        if g[k].as_array().is_some_and(|m| !m.is_empty()) {
            out[k] = g[k].clone();
        }
    }
    out
}

/// The graph a picture without axis numbers shows (its numbers' shape_graph), as the notebook
/// keeps it: its curves in stand-in units (tenths of the drawn frame, 0 where the axes cross),
/// marked "units": "shape" so graph mode says places in words and never these numbers. Its
/// upright dashed guide lines are vertical lines (not traced, as a vertical line is not a
/// function of x). None when there is no curve to explore.
fn shape_graph_of(numbers: &Value, summary: &str) -> Option<Value> {
    let g = numbers.get("shape_graph").filter(|g| g.is_object())?;
    let mut curves: Vec<Value> = g["curves"]
        .as_array()?
        .iter()
        .filter(|c| c["samples"].as_array().is_some_and(|s| s.len() >= 2))
        .map(|c| {
            let mut c = c.clone();
            c["kind"] = serde_json::json!("curve");
            c["color"] = serde_json::json!("");
            c
        })
        .collect();
    if curves.is_empty() {
        return None;
    }
    for u in g["upright_dashed"].as_array().into_iter().flatten() {
        if let (Some(x), Some(y0), Some(y1)) = (u[0].as_f64(), u[1].as_f64(), u[2].as_f64()) {
            curves.push(serde_json::json!({"kind": "line", "dashed": true, "color": "", "corners": [[x, y0], [x, y1]]}));
        }
    }
    Some(serde_json::json!({"summary": summary, "span": g["axis_span"], "units": "shape", "curves": curves, "points": g["points"]}))
}

/// A figure: a table, a graph line (read exactly, or estimated from the
/// picture), a shape-only graph, or a picture line saying why it could not be read.
fn figure_blocks(lines: &[String], figure: Option<&Value>, sinks: &mut Sinks) -> Vec<String> {
    let mut out = Vec::new();
    let rows: Vec<String> = lines.iter().filter(|l| table_cells(l).is_some()).cloned().collect();
    if rows.len() >= 2 {
        out.push(table_html(&rows));
    }
    let numbers = figure.map(|f| &f["numbers"]).filter(|n| n.is_object());
    if let Some(n) = numbers {
        let status = n["status"].as_str().unwrap_or("");
        if (status == "exact" || status == "estimated") && n["graph"].is_object() {
            let estimated = status == "estimated";
            let summary = n["summary"].as_str().unwrap_or("");
            let summary = if estimated { crate::re(r"^Read from the picture[^.]*\.\s*").replace(summary, "").to_string() } else { summary.to_string() };
            out.push(graph_line(graph_of(n, &summary), if estimated { "Graph, estimated from the picture" } else { "Graph" }, true, figure, sinks));
            return out;
        }
        if n["shape_only"].as_bool() == Some(true)
            && let Some(sum) = n["summary"].as_str().filter(|x| !x.is_empty())
        {
            // with its curves (read since RUST_PIPELINE 6): a graph to explore, places in words
            match shape_graph_of(n, sum) {
                Some(g) => out.push(graph_line(g, "Graph, shape only", false, figure, sinks)),
                None => out.push(figure_line(&format!("Graph, shape only: {sum}"), figure, sinks)),
            }
            return out;
        }
        if let Some(m) = n["message"].as_str().filter(|x| !x.is_empty()) {
            let kind = if figure.and_then(|f| f["type"].as_str()) == Some("coordinate_graph") { "Graph" } else { "Picture" };
            out.push(figure_line(&format!("{kind}: {m}"), figure, sinks));
            return out;
        }
    }
    if out.is_empty() {
        let why = figure.and_then(|f| f["skipped"].as_str()).unwrap_or("it could not be read.");
        out.push(figure_line(&format!("Picture: {why}"), figure, sinks));
    }
    out
}

/// One page record (nb-core's process_page) as the document's HTML, with no notebook to keep
/// graphs or pictures (for tests of the text alone).
pub fn page_html(record: &Value) -> String {
    let mut n = 0;
    let mut graph = |_: Value| {
        n += 1;
        format!("g{n}")
    };
    let mut picture = |_: &str| None;
    page_html_with(record, &mut Sinks { doc_id: "", graph: &mut graph, picture: &mut picture })
}

/// One page record (nb-core's process_page) as the document's HTML.
pub fn page_html_with(record: &Value, sinks: &mut Sinks) -> String {
    let page = record["page"].as_u64().unwrap_or(0);
    let mut out = Vec::new();
    // Textbooks such as OpenStax draw formulas as shapes: the words were checked, the maths could not be.
    if record.pointer("/check/math_checked").and_then(Value::as_bool) == Some(false) {
        let note = vec!["The equations on this page are drawn as pictures in the PDF, so only the words were checked. Listen to the equations carefully.".to_string()];
        out.push(format!(r#"<h2 data-page="{page}" class="warned"{}>Page {page}</h2>"#, warning(&note)));
    } else {
        out.push(format!(r#"<h2 data-page="{page}">Page {page}</h2>"#));
    }
    let flags: Vec<(i64, String)> = record
        .pointer("/check/flags")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|f| (f["line"].as_i64().unwrap_or(-1), f["message"].as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default();
    let figures: Vec<Value> = record["figures"].as_array().cloned().unwrap_or_default();
    let figure_at = |line: usize| figures.iter().find(|f| f["line"].as_i64() == Some(line as i64));
    let mut pictures = 0;
    let mut answer_for: Option<String> = None;
    let close = |answer_for: &mut Option<String>, out: &mut Vec<String>| {
        if let Some(a) = answer_for.take() {
            out.push(format!(r#"<p class="answer" data-placeholder="{}"><br></p>"#, escape_attr(&format!("Your answer to {a}"))));
        }
    };
    for b in parse_blocks(record["markdown"].as_str().unwrap_or("")) {
        if matches!(b, PBlock::Problem { .. } | PBlock::Example { .. } | PBlock::Heading { .. }) {
            close(&mut answer_for, &mut out);
        }
        let made: Vec<String> = match &b {
            PBlock::Problem { number, .. } => {
                answer_for = Some(format!("problem {number}"));
                vec![format!("<h3>Problem {}</h3>", escape_text(number))]
            }
            PBlock::Example { label, .. } => {
                // (its number is enough: "Your answer to example 1")
                answer_for = Some(label.split(" (").next().unwrap_or(label).to_lowercase());
                vec![format!("<h3>{}</h3>", escape_text(label))]
            }
            PBlock::Heading { text, .. } => vec![format!("<h3>{}</h3>", inline(text))],
            PBlock::Display { tex, .. } => vec![format!(r#"<p class="eq-line">{}</p>"#, eq(tex, true))],
            PBlock::Table { rows, .. } => vec![table_html(rows)],
            PBlock::Figure { lines, start, .. } => {
                let figure = figure_at(*start);
                pictures += 1;
                if figure.is_some_and(|f| f["pending"].as_bool() == Some(true)) {
                    // waiting for the picture reader (not in this version yet): its place is kept
                    let f = figure.unwrap();
                    vec![format!(
                        r#"<p class="figure-line waiting" data-figure="{}">Picture {pictures} on page {page}: it is being read; this line will be replaced.</p>"#,
                        escape_attr(&format!("{}:{page}:{}", sinks.doc_id, f["line"].as_i64().unwrap_or(-1)))
                    )]
                } else {
                    let mut blocks = figure_blocks(lines, figure, sinks);
                    // a picture that ran out of time (nb-core's picture time limit): its line is
                    // marked, so that the app can offer to read it again
                    if let Some(f) = figure.filter(|f| f["timed_out"].as_bool() == Some(true)) {
                        let key = escape_attr(&format!("{}:{page}:{}", sinks.doc_id, f["line"].as_i64().unwrap_or(-1)));
                        if let Some(b) = blocks.iter_mut().rev().find(|b| b.starts_with("<p")) {
                            *b = b.replacen("<p", &format!(r#"<p data-timed-out="{key}""#), 1);
                        }
                    }
                    blocks
                }
            }
            PBlock::Paragraph { text, .. } => vec![format!("<p>{}</p>", inline(text))],
        };
        // Differences the checker found become review notes on the blocks they belong to.
        let (s, e) = b.span();
        let notes: Vec<String> = flags.iter().filter(|(l, _)| *l >= s as i64 && *l <= e as i64).map(|(_, m)| m.clone()).collect();
        let mut made = made;
        let warned_first = !notes.is_empty() && !made.is_empty();
        if warned_first {
            made[0] = with_attrs(&made[0], Some("warned"), &warning(&notes));
        }
        if answer_for.is_some() {
            for (k, m) in made.iter_mut().enumerate() {
                if !(k == 0 && warned_first) {
                    *m = with_attrs(m, None, r#" data-question="""#);
                }
            }
        }
        out.extend(made);
    }
    close(&mut answer_for, &mut out);
    // graphs on the page that the text does not mention
    for f in figures.iter().filter(|f| f["unmentioned"].as_bool() == Some(true) && f.pointer("/numbers/graph").is_some_and(|g| g.is_object())) {
        let n = &f["numbers"];
        let graph = graph_of(n, n["summary"].as_str().unwrap_or(""));
        out.push(graph_line(graph, "Graph the reader did not mention", true, Some(f), sinks));
    }
    out.concat()
}

/// A picture whose description arrived after its page was in the document: the lines that take
/// the waiting line's place.
pub fn figure_html(figure: &Value, sinks: &mut Sinks) -> String {
    figure_blocks(&[], Some(figure), sinks).concat()
}

/// A page that could not be read: its heading and a review note saying why.
pub fn failed_page_html(page: usize, error: &str) -> String {
    format!(
        r#"<h2 data-page="{page}">Page {page}</h2><p class="warned"{}>Page {page} could not be converted.</p>"#,
        warning(&[format!("Page {page} could not be read: {error}")])
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_example_with_a_name_and_one_in_the_middle_of_a_paragraph() {
        let html = page_html(&serde_json::json!({"page": 1, "markdown": "**Example 1 (Melting Snowball):** A snowball\n\n3. $x = 1$ **Example 4:** Use **both**.\n\n**Example 5** (a) Find it"})).replace(r#" data-question="""#, "");
        assert!(html.contains("<h3>Example 1 (Melting Snowball)</h3><p>A snowball</p>"), "{html}");
        assert!(html.contains("<h3>Example 4</h3><p>Use <b>both</b>.</p>"), "{html}");
        assert!(html.contains("<h3>Example 5</h3><p>(a) Find it</p>"), "{html}");
        assert!(!html.contains('*') && html.contains("\"Your answer to example 1\""), "{html}");
    }

    /// "d/dx [c] =    d/dx [x^n] =" is two blanks to fill in, not "the first equals the second".
    #[test]
    fn equations_side_by_side_with_room_for_an_answer_are_one_line_each() {
        let eqs = |tex: &str| -> Vec<String> {
            parse_blocks(&format!("$${tex}$$")).into_iter().map(|b| if let PBlock::Display { tex, .. } = b { tex } else { panic!() }).collect()
        };
        assert_eq!(eqs(r"\frac{d}{dx} [c] = \quad \frac{d}{dx} [x^{n}] = \quad \frac{d}{dx} [a^{x}] ="), [r"\frac{d}{dx} [c] =", r"\frac{d}{dx} [x^{n}] =", r"\frac{d}{dx} [a^{x}] ="]);
        assert_eq!(eqs(r"f(x) = x^{2}, \quad x = 1"), [r"f(x) = x^{2}, \quad x = 1"]);
        assert_eq!(eqs(r"y = \quad"), [r"y = \quad"]);
    }

    #[test]
    fn a_page_as_lines() {
        let record = serde_json::json!({"page": 2, "markdown": "## Limits\n\n1. Find $\\lim_{x\\to 2} x^2$.\n\nUse **this**:\n$$x^2 - 4$$\n\n| x | y |\n|---|---|\n| 1 | 2 |", "check": {"flags": [{"line": 2, "message": "unsure"}]}});
        let html = page_html(&record);
        assert_eq!(
            html,
            concat!(
                // (the problem's number and its words are one line of the page: the note marks both)
                r#"<h2 data-page="2">Page 2</h2><h3>Limits</h3><h3 class="warned" data-warning="[&quot;unsure&quot;]">Problem 1</h3>"#,
                r#"<p class="warned" data-warning="[&quot;unsure&quot;]">Find <span class="eq" contenteditable="false" data-latex="\lim_{x\to 2} x^2"></span>.</p>"#,
                r#"<p data-question="">Use <b>this</b>:</p>"#,
                r#"<p class="eq-line" data-question=""><span class="eq" contenteditable="false" data-latex="x^2 - 4" data-display="true"></span></p>"#,
                r#"<table data-question=""><tr><th scope="col">x</th><th scope="col">y</th></tr><tr><td>1</td><td>2</td></tr></table>"#,
                r#"<p class="answer" data-placeholder="Your answer to problem 1"><br></p>"#
            )
        );
    }
}
