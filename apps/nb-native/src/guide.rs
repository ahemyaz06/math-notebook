//! Help > User guide: the user guide (README.md) and the changelog, read as lines with real
//! headings and links (0.8.2.2's guide.js). Only the little Markdown these files use is
//! understood: headings, paragraphs, lists (also inside lists), code blocks, `code`, **bold**
//! and [links](...). The developers' parts (between <!-- dev --> and <!-- /dev -->) are left out.

use regex::Regex;
use std::collections::HashMap;

/// Version B's own guide (from 0.8.2.2's, without what 0.9 does not have, such as braille).
pub const README: &str = include_str!("../guide/README.md");
/// The changelog: 0.9 on top, 0.8.2.2's history below.
pub const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// The parts for developers and other comments, taken out.
pub fn strip_comments(markdown: &str) -> String {
    let s = markdown.replace('\r', "");
    let s = crate::re(r"<!-- dev -->[\s\S]*?<!-- /dev -->\n?").replace_all(&s, "").to_string();
    crate::re(r"<!--[\s\S]*?-->").replace_all(&s, "").to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(Vec<Inline>),
    Link { href: String, c: Vec<Inline> },
}

/// The text inside a line.
pub fn parse_inline(text: &str) -> Vec<Inline> {
    let code = crate::re(r"^`([^`]+)`");
    let link = crate::re(r"^\[([^\]]+)\]\(([^)\s]+)\)");
    let strong = crate::re(r"^\*\*(\S[\s\S]*?)\*\*");
    let mut out: Vec<Inline> = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if let Some(m) = code.captures(rest) {
            out.push(Inline::Code(m[1].to_string()));
            i += m.get(0).unwrap().end();
            continue;
        }
        if let Some(m) = link.captures(rest) {
            out.push(Inline::Link { href: m[2].to_string(), c: parse_inline(&m[1]) });
            i += m.get(0).unwrap().end();
            continue;
        }
        if let Some(m) = strong.captures(rest) {
            out.push(Inline::Strong(parse_inline(&m[1])));
            i += m.get(0).unwrap().end();
            continue;
        }
        let c = rest.chars().next().unwrap();
        match out.last_mut() {
            Some(Inline::Text(t)) => t.push(c),
            _ => out.push(Inline::Text(c.to_string())),
        }
        i += c.len_utf8();
    }
    out
}

/// What a line says, without its formatting.
pub fn plain_text(nodes: &[Inline]) -> String {
    nodes
        .iter()
        .map(|n| match n {
            Inline::Text(v) | Inline::Code(v) => v.clone(),
            Inline::Strong(c) | Inline::Link { c, .. } => plain_text(c),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub enum GBlock {
    Heading { level: usize, text: String },
    Para { text: String },
    Code { text: String },
    List { ordered: bool, start: usize, items: Vec<(String, Vec<GBlock>)> },
}

struct Reader {
    lines: Vec<String>,
    i: usize,
    heading: Regex,
    item: Regex,
    fence: Regex,
}
fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}
impl Reader {
    fn code(&mut self) -> GBlock {
        let fence_indent = indent_of(&self.lines[self.i]);
        self.i += 1;
        let mut body = Vec::new();
        while self.i < self.lines.len() && !self.fence.is_match(&self.lines[self.i]) {
            let l = &self.lines[self.i];
            body.push(l[fence_indent.min(indent_of(l))..].to_string());
            self.i += 1;
        }
        self.i += 1; // the closing fence
        GBlock::Code { text: body.join("\n") }
    }
    fn list(&mut self, indent: usize) -> GBlock {
        let first = self.item.captures(&self.lines[self.i]).unwrap();
        let ordered = first[2].chars().any(|c| c.is_ascii_digit());
        let start = if ordered { first[2].trim_end_matches(['.', ')']).parse().unwrap_or(1) } else { 1 };
        let mut items: Vec<(String, Vec<GBlock>)> = Vec::new();
        while self.i < self.lines.len() {
            let line = self.lines[self.i].clone();
            if line.trim().is_empty() {
                // A blank line ends the list unless the next line carries it on.
                let mut j = self.i + 1;
                while j < self.lines.len() && self.lines[j].trim().is_empty() {
                    j += 1;
                }
                let next_line = self.lines.get(j).cloned().unwrap_or_default();
                let next = self.item.captures(&next_line);
                let inside = j < self.lines.len() && indent_of(&next_line) > indent && next.is_none();
                let carries = next.as_ref().is_some_and(|n| n[1].len() >= indent && n[2].chars().any(|c| c.is_ascii_digit()) == ordered);
                if carries || inside {
                    self.i = j;
                    continue;
                }
                break;
            }
            let m = self.item.captures(&line);
            if let Some(m) = &m
                && m[1].len() == indent
            {
                if m[2].chars().any(|c| c.is_ascii_digit()) != ordered {
                    break;
                }
                items.push((m[3].to_string(), vec![]));
                self.i += 1;
            } else if let Some(m) = m.as_ref().filter(|m| m[1].len() > indent && !items.is_empty()) {
                let inner = self.list(m[1].len());
                items.last_mut().unwrap().1.push(inner);
            } else if m.is_some() || self.heading.is_match(&line) {
                break;
            } else if self.fence.is_match(&line) && !items.is_empty() {
                let c = self.code();
                items.last_mut().unwrap().1.push(c);
            } else if let Some(item) = items.last_mut() {
                // A line that carries on the item (indented, or straight after it).
                if item.1.is_empty() {
                    item.0 = format!("{} {}", item.0, line.trim());
                } else {
                    item.1.push(GBlock::Para { text: line.trim().to_string() });
                }
                self.i += 1;
            } else {
                break;
            }
        }
        GBlock::List { ordered, start, items }
    }
}

/// The page as blocks.
pub fn parse_guide(markdown: &str) -> Vec<GBlock> {
    let mut r = Reader {
        lines: strip_comments(markdown).split('\n').map(String::from).collect(),
        i: 0,
        heading: crate::re(r"^(#{1,6})\s+(.*?)\s*#*\s*$").clone(),
        item: crate::re(r"^(\s*)([-*]|\d+[.)])\s+(.*)$").clone(),
        fence: crate::re(r"^\s*```").clone(),
    };
    let mut blocks = Vec::new();
    while r.i < r.lines.len() {
        let line = r.lines[r.i].clone();
        if line.trim().is_empty() {
            r.i += 1;
            continue;
        }
        if r.fence.is_match(&line) {
            blocks.push(r.code());
            continue;
        }
        if let Some(m) = r.heading.captures(&line) {
            blocks.push(GBlock::Heading { level: m[1].len(), text: m[2].to_string() });
            r.i += 1;
            continue;
        }
        if let Some(m) = r.item.captures(&line) {
            let indent = m[1].len();
            blocks.push(r.list(indent));
            continue;
        }
        let mut text = Vec::new();
        while r.i < r.lines.len() {
            let l = &r.lines[r.i];
            if l.trim().is_empty() || r.heading.is_match(l) || r.item.is_match(l) || r.fence.is_match(l) {
                break;
            }
            text.push(l.trim().to_string());
            r.i += 1;
        }
        blocks.push(GBlock::Para { text: text.join(" ") });
    }
    blocks
}

/// The id GitHub gives a heading, so the same links work in both places.
#[derive(Default)]
pub struct Slugger {
    seen: HashMap<String, usize>,
}
impl Slugger {
    pub fn slug(&mut self, text: &str) -> String {
        let base = crate::re(r"[^\p{L}\p{N}\s_-]").replace_all(text.to_lowercase().trim(), "").to_string();
        let base = crate::re(r"\s").replace_all(&base, "-").to_string();
        let n = *self.seen.get(&base).unwrap_or(&0);
        self.seen.insert(base.clone(), n + 1);
        if n > 0 { format!("{base}-{n}") } else { base }
    }
}

/// One line of the page as shown: its words, a heading's level and id, and the links in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub heading: Option<(usize, String)>,
    pub links: Vec<String>,
}

/// A link this window can follow: a web address, a heading, or the guide and the changelog.
fn usable(href: &str) -> bool {
    href.to_lowercase().starts_with("https://") || crate::re(r"^(#|README\.md|CHANGELOG\.md|\.\.?/)").is_match(href)
}
fn links_of(nodes: &[Inline], out: &mut Vec<String>) {
    for n in nodes {
        match n {
            Inline::Link { href, c } => {
                if usable(href) {
                    out.push(href.clone());
                }
                links_of(c, out);
            }
            Inline::Strong(c) => links_of(c, out),
            _ => {}
        }
    }
}
fn text_line(text: &str, prefix: &str) -> Line {
    let nodes = parse_inline(text);
    let mut links = Vec::new();
    links_of(&nodes, &mut links);
    Line { text: format!("{prefix}{}", plain_text(&nodes)), heading: None, links }
}

fn push_block(b: &GBlock, depth: usize, out: &mut Vec<Line>, slug: &mut Slugger) {
    let pad = "  ".repeat(depth);
    match b {
        GBlock::Heading { level, text } => {
            let nodes = parse_inline(text);
            let words = plain_text(&nodes);
            let mut links = Vec::new();
            links_of(&nodes, &mut links);
            out.push(Line { text: words.clone(), heading: Some((*level, slug.slug(&words))), links });
        }
        GBlock::Para { text } => out.push(text_line(text, &pad)),
        GBlock::Code { text } => {
            for l in text.split('\n') {
                out.push(Line { text: format!("{pad}    {l}"), heading: None, links: vec![] });
            }
        }
        GBlock::List { ordered, start, items } => {
            for (k, (text, blocks)) in items.iter().enumerate() {
                let mark = if *ordered { format!("{}. ", start + k) } else { "• ".to_string() };
                out.push(text_line(text, &format!("{pad}{mark}")));
                for inner in blocks {
                    push_block(inner, depth + 1, out, slug);
                }
            }
        }
    }
}

/// The page for a file ("README.md" or "CHANGELOG.md"), as lines.
pub fn page(name: &str) -> Vec<Line> {
    let text = if name == "CHANGELOG.md" { CHANGELOG } else { README };
    let mut slug = Slugger::default();
    let mut out: Vec<Line> = Vec::new();
    if name != "README.md" {
        out.push(text_line("[Back to the user guide](README.md)", ""));
        out.push(Line { text: String::new(), heading: None, links: vec![] });
    }
    for b in parse_guide(text) {
        push_block(&b, 0, &mut out, &mut slug);
        out.push(Line { text: String::new(), heading: None, links: vec![] });
    }
    // Contents, after the opening paragraphs: a line for each part.
    let parts: Vec<(String, String)> = out.iter().filter_map(|l| l.heading.as_ref().filter(|h| h.0 == 2).map(|h| (l.text.clone(), h.1.clone()))).collect();
    if parts.len() > 3
        && let Some(at) = out.iter().position(|l| l.heading.as_ref().is_some_and(|h| h.0 == 2))
    {
        let mut contents = vec![Line { text: "Contents".into(), heading: Some((2, "guide-contents".into())), links: vec![] }];
        for (t, id) in parts {
            contents.push(Line { text: format!("• {t}"), heading: None, links: vec![format!("#{id}")] });
        }
        contents.push(Line { text: String::new(), heading: None, links: vec![] });
        out.splice(at..at, contents);
    }
    while out.last().is_some_and(|l| l.text.is_empty()) {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_text_and_ids() {
        let n = parse_inline("Press **Ctrl+G** to see [the keys](#keys) or `F1`.");
        assert_eq!(plain_text(&n), "Press Ctrl+G to see the keys or F1.");
        let mut s = Slugger::default();
        assert_eq!(s.slug("Graphs: explore by sound"), "graphs-explore-by-sound");
        assert_eq!(s.slug("Graphs: explore by sound"), "graphs-explore-by-sound-1");
    }
}
