//! The document as the native editor holds it.
//!
//! The whole document is one text (lines joined by '\n'), so it can be one edit control that
//! NVDA reads line by line, as in Word. Around the text:
//! - `blocks`: one per line, what kind of line it is (paragraph, heading, list item, table row).
//! - `marks`: bold, italic, underline and other inline elements, as character ranges.
//! - `atoms`: pieces that are edited as a whole: equations (shown as their typed form),
//!   page breaks, graph descriptions, line breaks.
//!
//! It is read from, and written back to, the HTML kept inside a .mathnb file.

use crate::equation::latex_to_plain;
use crate::html::{self, Element, HNode, escape_text, open_tag};

pub type Attrs = Vec<(String, String)>;

#[derive(Clone, Debug, PartialEq)]
pub struct ListLevel {
    pub id: u32,
    pub ordered: bool,
    pub attrs: Attrs,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub table_id: u32,
    pub table_attrs: Attrs,
    /// "thead", "tbody", "tfoot", or "" when the rows sit straight in the table.
    pub section: String,
    /// Tag ("td"/"th") and attributes of each cell; cells in the text are split by '\t'.
    pub cells: Vec<(String, Attrs)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// p, h1..h6, div, li, tr, hr, or "" for loose text with no element around it.
    pub tag: String,
    pub attrs: Attrs,
    pub lists: Vec<ListLevel>,
    pub row: Option<Row>,
}

impl Block {
    pub fn paragraph() -> Self {
        Block { tag: "p".into(), attrs: vec![], lists: vec![], row: None }
    }
    pub fn heading_level(&self) -> Option<u8> {
        let t = self.tag.as_bytes();
        (t.len() == 2 && t[0] == b'h' && (b'1'..=b'6').contains(&t[1])).then(|| t[1] - b'0')
    }
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    pub fn has_class(&self, class: &str) -> bool {
        self.attr("class").is_some_and(|c| c.split_whitespace().any(|x| x == class))
    }
    pub fn remove_class(&mut self, class: &str) {
        if let Some(i) = self.attrs.iter().position(|(k, _)| k == "class") {
            let rest: Vec<&str> = self.attrs[i].1.split_whitespace().filter(|c| *c != class).collect();
            if rest.is_empty() {
                self.attrs.remove(i);
            } else {
                self.attrs[i].1 = rest.join(" ");
            }
        }
    }
    pub fn add_class(&mut self, class: &str) {
        if self.has_class(class) {
            return;
        }
        match self.attrs.iter_mut().find(|(k, _)| k == "class") {
            Some((_, v)) => {
                v.push(' ');
                v.push_str(class);
            }
            None => self.attrs.insert(0, ("class".into(), class.into())),
        }
    }
    /// What NVDA is told about the kind of line (said when the caret comes to a new kind).
    pub fn kind_words(&self) -> String {
        if let Some(l) = self.heading_level() {
            return format!("heading level {l}");
        }
        if let Some(level) = self.lists.last() {
            let what = if level.ordered { "numbered list item" } else { "bullet" };
            return if self.lists.len() > 1 { format!("{what}, level {}", self.lists.len()) } else { what.into() };
        }
        if self.row.is_some() {
            return "table row".into();
        }
        if self.tag == "hr" {
            return "page break".into();
        }
        String::new()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub start: usize,
    pub end: usize,
    pub tag: String,
    pub attrs: Attrs,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AtomKind {
    /// An equation; `attrs` are the span's own attributes in their saved order.
    Equation { latex: String, display: bool, attrs: Attrs },
    /// A <br> inside a line.
    Break,
    /// <hr class="page-break">.
    PageBreak,
    /// Text that is kept as it is and not typed into (a graph's description).
    Locked,
    /// An element kept as raw HTML (a picture).
    Raw(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Atom {
    pub start: usize,
    pub len: usize,
    pub kind: AtomKind,
}
impl Atom {
    pub fn end(&self) -> usize {
        self.start + self.len
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Document {
    pub text: String,
    pub blocks: Vec<Block>,
    pub marks: Vec<Mark>,
    pub atoms: Vec<Atom>,
    /// Set by an edit that had to move the caret (it deleted a whole equation).
    pub cursor_fix: Option<usize>,
    /// Set when typing was refused (inside an equation): what to say.
    pub refused: Option<String>,
    /// Bold, italic or underline turned off here, at its end: what is typed next has it no more.
    off: Vec<(usize, String)>,
    /// Counts every change, so the window knows when to save a draft or an undo step.
    pub revision: u64,
    /// The student preview: the text cannot be changed.
    pub read_only: bool,
}

const PAGE_BREAK: &str = "A page break has a line to itself. Delete on its line takes it out.";

/// Words that students do not see.
pub fn hides(m: &Mark) -> bool {
    m.tag == "span" && m.attrs.iter().any(|(k, _)| k == "data-teacher")
}
pub fn hidden_mark(start: usize, end: usize) -> Mark {
    Mark { start, end, tag: "span".into(), attrs: vec![("data-teacher".into(), "only".into())] }
}
/// A line whose words are not in the student copy: hidden, or an answer box.
fn secret(b: &Block) -> bool {
    b.attr("data-teacher").is_some() || b.has_class("answer")
}

/// A graph's line: "Graph: Description: ...". `prefix` is "Graph", or "Graph, shape only" and such.
pub fn graph_line_text(prefix: &str, words: &str) -> String {
    format!("{prefix}: {DESCRIBED}{words} {OPEN_GRAPH}")
}
pub const DESCRIBED: &str = "Description: ";
/// The end of a graph's line in the document.
pub const OPEN_GRAPH: &str = "Press Enter to explore it by sound.";

/// Said when typing or deleting inside a graph's description.
pub const DESCRIPTION: &str = "This is the graph's description. Press Enter to change the graph. To remove it, select the whole description and press Delete.";
pub const READ_ONLY: &str = "Student preview: it cannot be edited. Tools, Teacher, Preview student copy returns to your document.";

pub fn equation_text(latex: &str) -> String {
    let plain = latex_to_plain(latex);
    if plain.trim().is_empty() { "(empty equation)".into() } else { plain }
}

pub fn equation_attrs(latex: &str, display: bool) -> Attrs {
    let mut a: Attrs = vec![
        ("class".into(), "eq".into()),
        ("contenteditable".into(), "false".into()),
        ("data-latex".into(), latex.into()),
    ];
    if display {
        a.push(("data-display".into(), "true".into()));
    }
    a
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

const BLOCK_TAGS: &[&str] = &["p", "h1", "h2", "h3", "h4", "h5", "h6", "div", "pre", "blockquote", "ul", "ol", "table", "hr", "li"];

struct Reader {
    doc: Document,
    next_id: u32,
    bare_open: bool,
}

impl Reader {
    fn start_block(&mut self, block: Block) {
        if !self.doc.blocks.is_empty() {
            self.doc.text.push('\n');
        }
        self.doc.blocks.push(block);
    }
    fn pos(&self) -> usize {
        char_len(&self.doc.text)
    }
    fn push_text(&mut self, t: &str) {
        for c in t.chars() {
            self.doc.text.push(match c {
                '\n' | '\r' | '\t' => ' ',
                c => c,
            });
        }
    }
    fn push_atom(&mut self, text: &str, kind: AtomKind) {
        let start = self.pos();
        self.doc.text.push_str(text);
        self.doc.atoms.push(Atom { start, len: char_len(text), kind });
    }

    /// Inline content of one line.
    fn inline(&mut self, nodes: &[HNode]) {
        for n in nodes {
            match n {
                HNode::Text(t) => self.push_text(t),
                HNode::Element(e) => self.inline_element(e),
            }
        }
    }
    fn inline_element(&mut self, e: &Element) {
        match e.tag.as_str() {
            "span" if e.has_class("eq") && e.attr("data-latex").is_some() => {
                let latex = e.attr("data-latex").unwrap().to_string();
                let display = e.attr("data-display") == Some("true");
                self.push_atom(&equation_text(&latex), AtomKind::Equation { latex, display, attrs: e.attrs.clone() });
            }
            "math" => {
                // MathML in the file (an equation pasted from a web page): an equation here too.
                match crate::mathml::mathml_to_latex(&crate::mathml::outer_html(e)) {
                    Ok(latex) if !latex.is_empty() => {
                        let display = e.attr("display") == Some("block");
                        self.push_atom(&equation_text(&latex), AtomKind::Equation { attrs: equation_attrs(&latex, display), latex, display });
                    }
                    _ => {
                        let t = e.text_content();
                        self.push_text(&t);
                    }
                }
            }
            "br" => self.push_atom(" ", AtomKind::Break),
            "img" | "input" => {
                let alt = e.attr("alt").filter(|a| !a.is_empty()).unwrap_or("picture").to_string();
                self.push_atom(&format!("[{alt}]"), AtomKind::Raw(open_tag(&e.tag, &e.attrs)));
            }
            _ => {
                let start = self.pos();
                let idx = self.doc.marks.len();
                self.doc.marks.push(Mark { start, end: start, tag: e.tag.clone(), attrs: e.attrs.clone() });
                if e.has_class("graph-line") || e.attr("data-graph-id").is_some() {
                    let t = e.text_content();
                    self.push_atom(&t, AtomKind::Locked);
                } else {
                    self.inline(&e.children);
                }
                self.doc.marks[idx].end = self.pos();
            }
        }
    }

    fn is_block(n: &HNode) -> bool {
        matches!(n, HNode::Element(e) if BLOCK_TAGS.contains(&e.tag.as_str()))
    }

    fn blocks(&mut self, nodes: &[HNode], lists: &[ListLevel]) {
        for n in nodes {
            match n {
                HNode::Text(t) if t.trim().is_empty() && !self.bare_open => {}
                n if !Self::is_block(n) => {
                    if !self.bare_open {
                        let tag = if lists.is_empty() { "" } else { "li" };
                        self.start_block(Block { tag: tag.into(), attrs: vec![], lists: lists.to_vec(), row: None });
                        self.bare_open = true;
                    }
                    self.inline(std::slice::from_ref(n));
                }
                HNode::Element(e) => {
                    self.bare_open = false;
                    self.block_element(e, lists);
                    self.bare_open = false;
                }
                _ => {}
            }
        }
    }

    fn block_element(&mut self, e: &Element, lists: &[ListLevel]) {
        match e.tag.as_str() {
            "ul" | "ol" => {
                self.next_id += 1;
                let mut l = lists.to_vec();
                l.push(ListLevel { id: self.next_id, ordered: e.tag == "ol", attrs: e.attrs.clone() });
                for c in &e.children {
                    match c {
                        HNode::Element(li) if li.tag == "li" => self.list_item(li, &l),
                        HNode::Text(t) if t.trim().is_empty() => {}
                        other => self.blocks(std::slice::from_ref(other), &l),
                    }
                    self.bare_open = false;
                }
            }
            "li" => self.list_item(e, lists),
            "table" => self.table(e),
            "hr" => {
                self.start_block(Block { tag: "hr".into(), attrs: e.attrs.clone(), lists: lists.to_vec(), row: None });
                self.push_atom("Page break", AtomKind::PageBreak);
            }
            _ => {
                // A div (or blockquote) holding other blocks is only a wrapper.
                if e.children.iter().any(Self::is_block) && !e.tag.starts_with('h') && e.tag != "p" {
                    self.blocks(&e.children, lists);
                    return;
                }
                let tag = if lists.is_empty() { e.tag.clone() } else { "li".into() };
                self.start_block(Block { tag, attrs: e.attrs.clone(), lists: lists.to_vec(), row: None });
                self.block_content(e);
            }
        }
    }

    fn block_content(&mut self, e: &Element) {
        // An empty line is saved as <p><br></p>: no break atom for it.
        if e.children.len() == 1 && matches!(&e.children[0], HNode::Element(b) if b.tag == "br") {
            return;
        }
        if e.has_class("graph-line") || e.attr("data-graph-id").is_some() {
            let t = e.text_content();
            self.push_atom(&t, AtomKind::Locked);
            return;
        }
        let children = &e.children;
        // inline children up to a nested block; nested blocks become their own lines
        let mut run: Vec<HNode> = Vec::new();
        let mut first = true;
        for c in children {
            if Self::is_block(c) {
                if !run.is_empty() || first {
                    self.inline(&run);
                    run.clear();
                }
                first = false;
                if let HNode::Element(inner) = c {
                    self.block_element(inner, &self.doc.blocks.last().unwrap().lists.clone());
                }
            } else {
                run.push(c.clone());
            }
        }
        if !run.is_empty() {
            if !first {
                let b = self.doc.blocks.last().unwrap().clone();
                self.start_block(Block { tag: if b.lists.is_empty() { "p".into() } else { "li".into() }, attrs: vec![], lists: b.lists, row: None });
            }
            self.inline(&run);
        }
    }

    fn list_item(&mut self, li: &Element, lists: &[ListLevel]) {
        self.start_block(Block { tag: "li".into(), attrs: li.attrs.clone(), lists: lists.to_vec(), row: None });
        let mut started_inline = false;
        let mut used_first = false;
        for c in &li.children {
            match c {
                HNode::Element(e) if e.tag == "ul" || e.tag == "ol" => {
                    self.block_element(e, lists);
                    used_first = true;
                    started_inline = false;
                }
                HNode::Element(e) if e.tag == "p" || e.tag == "div" => {
                    if used_first {
                        self.start_block(Block { tag: "li".into(), attrs: vec![], lists: lists.to_vec(), row: None });
                    }
                    if !(e.children.len() == 1 && matches!(&e.children[0], HNode::Element(b) if b.tag == "br")) {
                        self.inline(&e.children);
                    }
                    used_first = true;
                }
                other => {
                    if used_first && !started_inline {
                        if matches!(other, HNode::Text(t) if t.trim().is_empty()) {
                            continue;
                        }
                        self.start_block(Block { tag: "li".into(), attrs: vec![], lists: lists.to_vec(), row: None });
                    }
                    if !(li.children.len() == 1 && matches!(other, HNode::Element(b) if b.tag == "br")) {
                        self.inline(std::slice::from_ref(other));
                    }
                    started_inline = true;
                    used_first = true;
                }
            }
        }
    }

    fn table(&mut self, t: &Element) {
        self.next_id += 1;
        let table_id = self.next_id;
        let mut rows: Vec<(String, &Element)> = Vec::new();
        for c in &t.children {
            if let HNode::Element(e) = c {
                match e.tag.as_str() {
                    "tr" => rows.push((String::new(), e)),
                    "thead" | "tbody" | "tfoot" => {
                        for r in &e.children {
                            if let HNode::Element(tr) = r
                                && tr.tag == "tr"
                            {
                                rows.push((e.tag.clone(), tr));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for (section, tr) in rows {
            let cells: Vec<&Element> = tr
                .children
                .iter()
                .filter_map(|c| match c {
                    HNode::Element(e) if e.tag == "td" || e.tag == "th" => Some(e),
                    _ => None,
                })
                .collect();
            let row = Row {
                table_id,
                table_attrs: t.attrs.clone(),
                section,
                cells: cells.iter().map(|c| (c.tag.clone(), c.attrs.clone())).collect(),
            };
            self.start_block(Block { tag: "tr".into(), attrs: tr.attrs.clone(), lists: vec![], row: Some(row) });
            for (k, cell) in cells.iter().enumerate() {
                if k > 0 {
                    self.doc.text.push('\t');
                }
                if !(cell.children.len() == 1 && matches!(&cell.children[0], HNode::Element(b) if b.tag == "br")) {
                    self.inline(&cell.children);
                }
            }
        }
    }
}

impl Document {
    pub fn new() -> Self {
        Document { text: String::new(), blocks: vec![Block::paragraph()], ..Default::default() }
    }

    pub fn from_html(src: &str) -> Self {
        let nodes = html::parse(src);
        let mut r = Reader { doc: Document::default(), next_id: 0, bare_open: false };
        r.blocks(&nodes, &[]);
        if r.doc.blocks.is_empty() {
            r.doc.blocks.push(Block::paragraph());
        }
        r.doc.atoms.sort_by_key(|a| a.start);
        r.doc
    }

    pub fn char_count(&self) -> usize {
        char_len(&self.text)
    }

    fn byte(&self, ch: usize) -> usize {
        self.text.char_indices().nth(ch).map(|(b, _)| b).unwrap_or(self.text.len())
    }

    /// Start (char) of each line.
    pub fn line_starts(&self) -> Vec<usize> {
        let mut v = vec![0];
        for (i, c) in self.text.chars().enumerate() {
            if c == '\n' {
                v.push(i + 1);
            }
        }
        v
    }
    pub fn line_of(&self, pos: usize) -> usize {
        self.text.chars().take(pos).filter(|&c| c == '\n').count()
    }
    /// (start, end) of a line in characters, its '\n' left out; past the last line, the last
    /// line. One pass that stops at the line (it listed every line's start first, before).
    pub fn line_range(&self, line: usize) -> (usize, usize) {
        let (mut here, mut start, mut i) = (0usize, 0usize, 0usize);
        for c in self.text.chars() {
            if c == '\n' {
                if here == line {
                    return (start, i);
                }
                here += 1;
                start = i + 1;
            }
            i += 1;
        }
        (start, i)
    }
    pub fn line_text(&self, line: usize) -> String {
        let (s, e) = self.line_range(line);
        self.text.chars().skip(s).take(e - s).collect()
    }

    pub fn atom_at(&self, pos: usize) -> Option<&Atom> {
        self.atoms.iter().find(|a| a.start <= pos && pos < a.end())
    }
    /// The equation at or just before the caret (as Word's "beside").
    pub fn equation_near(&self, pos: usize) -> Option<usize> {
        self.atoms.iter().position(|a| matches!(a.kind, AtomKind::Equation { .. }) && a.start <= pos && pos <= a.end())
    }
    pub fn equations(&self) -> impl Iterator<Item = (usize, &Atom)> {
        self.atoms.iter().enumerate().filter(|(_, a)| matches!(a.kind, AtomKind::Equation { .. }))
    }

    // ---------- editing ----------

    /// Insert text at a char position. Returns how many chars went in (0 when refused).
    /// Is this line a graph's description and nothing else?
    fn graph_fills_line(&self, line: usize) -> bool {
        let (s, e) = self.line_range(line);
        s < e && self.atoms.iter().any(|a| a.kind == AtomKind::Locked && a.start == s && a.end() == e)
    }

    /// Is this line a graph's description or a page break? The file has no place for other words there.
    fn to_itself(&self, line: usize) -> bool {
        let (s, e) = self.line_range(line);
        self.graph_fills_line(line) || s < e && self.atoms.iter().any(|a| a.kind == AtomKind::PageBreak && a.start == s && a.end() == e)
    }

    /// Words in place of a..b, with their bold and the like, and hidden from students where they were.
    /// Returns where they end.
    pub fn replace(&mut self, a: usize, b: usize, s: &str) -> usize {
        for m in &mut self.marks {
            if hides(m) && m.start < b && a < m.end {
                (m.start, m.end) = (m.start.min(a), m.end.max(b)); // (a part of it was hidden: all of it)
            }
        }
        let n = self.put(b, s);
        if n > 0 || s.is_empty() {
            self.delete(a, b);
        }
        a + n
    }

    /// Bold and the like stop at a graph's line: the program writes its words, and a saved file does
    /// not keep formatting there.
    pub fn unmark_graphs(&mut self) {
        let graphs: Vec<(usize, usize)> = self.atoms.iter().filter(|a| a.kind == AtomKind::Locked).map(|a| (a.start, a.end())).collect();
        for (s, e) in graphs {
            // (bold turned on with nothing typed yet is an empty mark)
            let empty = |m: &Mark| m.start == m.end && s <= m.start && m.start <= e;
            if !self.marks.iter().any(|m| m.start < e && s < m.end || empty(m)) {
                continue;
            }
            self.marks.retain(|m| !empty(m));
            let mut keep = Vec::new();
            for m in self.marks.drain(..) {
                if m.start >= e || m.end <= s {
                    keep.push(m);
                    continue;
                }
                if m.start < s {
                    keep.push(Mark { end: s, ..m.clone() });
                }
                if e < m.end {
                    keep.push(Mark { start: e, ..m });
                }
            }
            self.marks = keep;
        }
    }

    /// Where something put at `at` goes: beside a graph's description, on a new line of its own.
    fn beside_graph(&mut self, at: usize) -> usize {
        let line = self.line_of(at);
        let (s, e) = self.line_range(line);
        if !self.to_itself(line) {
            return at;
        }
        let at = if at == s { s } else { e }; // (never inside the description)
        self.put(at, "\n");
        if at == s { s } else { e + 1 }
    }

    /// Text at `at`. Returns how far the caret moves. A graph has its line to itself: text typed at
    /// its start goes on a new line above it, at its end on a new line below.
    pub fn insert(&mut self, at: usize, s: &str) -> usize {
        let line = self.line_of(at);
        if !s.is_empty() && !self.read_only && self.to_itself(line) {
            let (gs, ge) = self.line_range(line);
            if at == gs && !s.ends_with('\n') {
                return self.put(at, &format!("{s}\n")) - 1;
            } else if at == ge && !s.starts_with('\n') {
                return self.put(at, &format!("\n{s}"));
            }
        }
        self.put(at, s)
    }

    fn put(&mut self, at: usize, s: &str) -> usize {
        if s.is_empty() {
            return 0;
        }
        if self.read_only {
            self.refused = Some(READ_ONLY.into());
            return 0;
        }
        if self.atoms.iter().any(|a| a.start < at && at < a.end()) {
            let inside = |kind: AtomKind| self.atoms.iter().any(|a| a.start < at && at < a.end() && a.kind == kind);
            self.refused = Some(if inside(AtomKind::Locked) { DESCRIPTION } else if inside(AtomKind::PageBreak) { PAGE_BREAK } else { "Inside an equation. Press Control+E to edit it." }.into());
            return 0;
        }
        let in_row = self.blocks[self.line_of(at)].row.is_some();
        let s: String = s.chars().filter(|&c| c != '\r').map(|c| if c == '\t' && !in_row { ' ' } else { c }).collect();
        let n = char_len(&s);
        let line = self.line_of(at);
        let (ls, le) = self.line_range(line);
        let b = self.byte(at);
        self.text.insert_str(b, &s);
        for a in &mut self.atoms {
            if a.start >= at {
                a.start += n;
            }
        }
        for m in &mut self.marks {
            if at < m.start || (at == m.start && m.end > m.start) {
                m.start += n;
                m.end += n;
            } else if at <= m.end && !(at == m.end && self.off.iter().any(|(p, tag)| *p == at && *tag == m.tag)) {
                m.end += n;
            }
        }
        self.off.clear();
        let newlines = s.chars().filter(|&c| c == '\n').count();
        if newlines > 0 {
            let base = self.blocks[line].clone();
            let at_end = at == le;
            let at_start = at == ls;
            let mut fresh = base.clone();
            fresh.remove_class("eq-line");
            fresh.remove_class("graph-line");
            // a new line is not the graph, picture, review note or empty answer it came from
            // (Enter on a PDF's graph line made empty lines that still carried its picture)
            fresh.attrs.retain(|(k, _)| !matches!(k.as_str(), "data-graph-id" | "data-picture" | "data-short" | "data-figure" | "data-timed-out" | "data-warning" | "data-live-check" | "data-placeholder"));
            if base.tag == "hr" {
                fresh = Block::paragraph();
            }
            if (at_end && base.heading_level().is_some()) || fresh.tag.is_empty() {
                fresh.tag = "p".into();
            }
            if at_start && !at_end {
                // The text moves down with its own kind; the new empty line above is plain.
                let mut above = fresh.clone();
                if above.heading_level().is_some() {
                    above.tag = "p".into();
                }
                self.blocks[line] = above;
                for k in 0..newlines {
                    self.blocks.insert(line + 1 + k, if k + 1 == newlines { base.clone() } else { fresh.clone() });
                }
            } else {
                for k in 0..newlines {
                    self.blocks.insert(line + 1 + k, fresh.clone());
                }
            }
        }
        self.unmark_graphs();
        self.revision += 1;
        n
    }

    /// What Delete, Backspace, cutting and typing over a selection take out. A table keeps its
    /// shape: in a row the words of the cells go and the cells stay, whole rows can go, and a row
    /// is not joined to another line.
    pub fn erase(&mut self, a: usize, b: usize) {
        const CELLS: &str = "The cells of a table stay apart. Format, Table deletes a column.";
        const ROWS: &str = "The rows of a table stay apart. Format, Table deletes a row.";
        let b = b.min(self.char_count());
        if a >= b || self.read_only {
            return self.delete(a, b);
        }
        let (la, lb) = (self.line_of(a), self.line_of(b));
        let row = |d: &Self, l: usize| d.blocks.get(l).is_some_and(|x| x.row.is_some());
        if !row(self, la) && !row(self, lb) {
            return self.delete(a, b);
        }
        if la == lb {
            if self.text.chars().skip(a).take(b - a).all(|c| c == '\t') {
                self.refused = Some(CELLS.into());
            }
            for (s, e) in self.cell_bounds(la).into_iter().rev() {
                self.delete(s.max(a), e.min(b));
            }
            return;
        }
        let ((sa, ea), (sb, eb)) = (self.line_range(la), self.line_range(lb));
        if a == sa && b == eb && row(self, lb) {
            // whole rows: the lines too when the table goes on, or an empty line would cut it
            let id = |d: &Self, l: usize| d.blocks.get(l).and_then(|x| x.row.as_ref()).map(|r| r.table_id);
            let table = id(self, lb);
            if id(self, lb + 1) == table {
                self.delete(a, b + 1);
            } else if la > 0 && id(self, la - 1) == table {
                self.delete(a - 1, b);
                self.cursor_fix = Some(a - 1);
            } else {
                self.delete(a, b);
                self.blocks[la] = Block::paragraph();
            }
        } else if a == sa && (b == sb || b == eb) {
            self.delete(a, b); // whole lines
        } else if a == ea && b == sb && sb == eb && !row(self, lb) {
            let kept = self.blocks[la].clone(); // the empty line after a table
            self.delete(a, b);
            self.blocks[la] = kept;
        } else {
            self.refused = Some(ROWS.into());
        }
    }

    /// Delete chars a..b. A partly covered equation goes as a whole.
    pub fn delete(&mut self, a: usize, b: usize) {
        if a >= b {
            return;
        }
        if self.read_only {
            self.refused = Some(READ_ONLY.into());
            return;
        }
        // Part of a graph's description: not taken out (the program writes it, and the whole
        // would go with it). The whole of it may go.
        let whole = b.min(self.char_count());
        if self.atoms.iter().any(|x| x.kind == AtomKind::Locked && x.start < whole && a < x.end() && (x.start < a || whole < x.end())) {
            self.refused = Some(DESCRIPTION.into());
            return;
        }
        // Text is not joined to a graph's line: the line break between them stays.
        let (mut a, mut whole) = (a, whole);
        let (la, lb) = (self.line_of(a), self.line_of(whole));
        if la != lb {
            let ((sa, ea), (sb, eb)) = (self.line_range(la), self.line_range(lb));
            if self.to_itself(lb) && whole == sb && sa < a {
                whole -= 1;
            } else if self.to_itself(la) && a == ea && whole < eb {
                a += 1;
                self.cursor_fix = Some(a);
            }
            if a >= whole {
                self.cursor_fix = None;
                let graph = [la, lb].iter().any(|&l| self.graph_fills_line(l));
                self.refused = Some(if graph { "A graph has a line to itself." } else { PAGE_BREAK }.into());
                return;
            }
        }
        let graph_goes = self.atoms.iter().any(|x| x.kind == AtomKind::Locked && a <= x.start && x.end() <= whole);
        let (mut a2, mut b2) = (a, whole);
        for at in &self.atoms {
            if at.start < a2 && a2 < at.end() {
                a2 = at.start;
            }
            if at.start < b2 && b2 < at.end() {
                b2 = at.end();
            }
        }
        if a2 != a {
            self.cursor_fix = Some(a2);
        }
        let (a, b) = (a2, b2);
        let n = b - a;
        let line_a = self.line_of(a);
        // the end of a hidden line (or of an answer box) that joins a visible one is still hidden
        let line_b = self.line_of(b);
        let hidden_end = if line_b > line_a && secret(&self.blocks[line_b]) { self.line_range(line_b).1 - b } else { 0 };
        let removed: String = self.text.chars().skip(a).take(n).collect();
        let newlines = removed.chars().filter(|&c| c == '\n').count();
        let (ba, bb) = (self.byte(a), self.byte(b));
        self.text.replace_range(ba..bb, "");
        self.atoms.retain(|x| !(x.start >= a && x.end() <= b));
        for x in &mut self.atoms {
            if x.start >= b {
                x.start -= n;
            }
        }
        let map = |p: usize| if p <= a { p } else if p >= b { p - n } else { a };
        let only_spaces = |from: usize, to: usize| to <= from || removed.chars().skip(from - a).take(to - from).all(|c| c == ' ');
        self.marks.retain_mut(|m| {
            let was_empty = m.start == m.end;
            // hidden words that go, alone: what is typed in their place is hidden too
            if hides(m) && a <= m.start && m.end <= b {
                let alone = only_spaces(a, m.start) && only_spaces(m.end, b);
                (m.start, m.end) = (a, a);
                return alone;
            }
            m.start = map(m.start);
            m.end = map(m.end);
            was_empty || m.start < m.end
        });
        if newlines > 0 {
            let line_start = self.line_starts()[line_a];
            let removed_blocks: Vec<Block> = self.blocks.drain(line_a + 1..=line_a + newlines).collect();
            if a == line_start {
                // The line above was emptied away: the joined line keeps the lower line's kind.
                self.blocks[line_a] = removed_blocks.last().unwrap().clone();
            }
            if hidden_end > 0 && !secret(&self.blocks[line_a]) {
                self.marks.push(hidden_mark(a, a + hidden_end));
            }
            // Rows of one table stay rows; a row joined to text keeps its cells.
        }
        if self.blocks.is_empty() {
            self.blocks.push(Block::paragraph());
        }
        // so is the line of a page break that is gone
        if self.blocks[line_a].tag == "hr" {
            let (s, e) = self.line_range(line_a);
            if s == e {
                self.blocks[line_a] = Block::paragraph();
            }
        }
        // a graph line whose description is gone is an ordinary empty line
        if graph_goes && self.blocks[line_a].attr("data-graph-id").is_some() {
            let (s, e) = self.line_range(line_a);
            if s == e {
                self.blocks[line_a] = Block::paragraph();
            }
        }
        self.revision += 1;
    }

    /// Replace a char range with a new equation (or insert it at `a` when a == b).
    pub fn insert_equation(&mut self, a: usize, b: usize, latex: &str, display: bool) -> (usize, usize) {
        if self.read_only {
            self.refused = Some(READ_ONLY.into());
            return (a, a); // (nothing changed)
        }
        // Bold words, or words hidden from students, are that as an equation too. Where only a
        // part was hidden, the equation is hidden whole, or the answer would be in it.
        let hidden = |m: &Mark| m.attrs.iter().any(|(k, _)| k == "data-teacher");
        let over = |m: &Mark| a < b && m.start < m.end && if hidden(m) { m.start < b && a < m.end } else { m.start <= a && b <= m.end };
        let kept: Vec<Mark> = self.marks.iter().filter(|m| over(m)).cloned().collect();
        self.marks.retain(|m| !over(m));
        let before = self.char_count();
        self.erase(a, b);
        let gone = before - self.char_count();
        let at = self.cursor_fix.take().unwrap_or(a);
        let at = self.beside_graph(at);
        let text = equation_text(latex);
        let n = char_len(&text);
        let bi = self.byte(at);
        self.text.insert_str(bi, &text);
        for x in &mut self.atoms {
            if x.start >= at {
                x.start += n;
            }
        }
        for m in &mut self.marks {
            if at < m.start {
                m.start += n;
                m.end += n;
            } else if at < m.end {
                m.end += n;
            }
        }
        self.marks.extend(kept.into_iter().map(|m| Mark { start: m.start.min(at), end: (m.end.max(b) - gone + n).max(at + n), ..m }));
        let pos = self.atoms.iter().position(|x| x.start > at).unwrap_or(self.atoms.len());
        self.atoms.insert(pos, Atom { start: at, len: n, kind: AtomKind::Equation { latex: latex.into(), display, attrs: equation_attrs(latex, display) } });
        self.revision += 1;
        (at, at + n)
    }

    /// Change an equation's LaTeX in place.
    pub fn set_equation(&mut self, index: usize, latex: &str) -> (usize, usize) {
        if self.read_only {
            self.refused = Some(READ_ONLY.into());
            return self.atoms.get(index).map_or((0, 0), |x| (x.start, x.end())); // (nothing changed)
        }
        let atom = self.atoms[index].clone();
        let (start, end) = (atom.start, atom.end());
        let AtomKind::Equation { display, mut attrs, .. } = atom.kind else { return (start, end) };
        if let Some(v) = attrs.iter_mut().find(|(k, _)| k == "data-latex") {
            v.1 = latex.into();
        }
        let text = equation_text(latex);
        let n = char_len(&text);
        let (ba, bb) = (self.byte(start), self.byte(end));
        self.text.replace_range(ba..bb, &text);
        let delta = n as isize - (end - start) as isize;
        for (k, x) in self.atoms.iter_mut().enumerate() {
            if k != index && x.start >= end {
                x.start = (x.start as isize + delta) as usize;
            }
        }
        for m in &mut self.marks {
            if m.start >= end {
                m.start = (m.start as isize + delta) as usize;
            }
            if m.end >= end {
                m.end = (m.end as isize + delta) as usize;
            }
        }
        self.atoms[index] = Atom { start: start, len: n, kind: AtomKind::Equation { latex: latex.into(), display, attrs } };
        self.revision += 1;
        (start, start + n)
    }

    /// Equations back to the typed form or to LaTeX text (Ctrl+T / Ctrl+L).
    pub fn equation_to_text(&mut self, index: usize, as_latex: bool) -> (usize, usize) {
        if self.read_only {
            self.refused = Some(READ_ONLY.into());
            return self.atoms.get(index).map_or((0, 0), |x| (x.start, x.end())); // (nothing changed)
        }
        let atom = self.atoms.remove(index);
        let AtomKind::Equation { latex, .. } = &atom.kind else { return (atom.start, atom.end()) };
        let text = if as_latex { latex.clone() } else { latex_to_plain(latex) };
        let n = char_len(&text);
        let (ba, bb) = (self.byte(atom.start), self.byte(atom.end()));
        self.text.replace_range(ba..bb, &text);
        let delta = n as isize - atom.len as isize;
        for x in self.atoms.iter_mut() {
            if x.start >= atom.end() {
                x.start = (x.start as isize + delta) as usize;
            }
        }
        for m in &mut self.marks {
            if m.start >= atom.end() {
                m.start = (m.start as isize + delta) as usize;
            }
            if m.end >= atom.end() {
                m.end = (m.end as isize + delta) as usize;
            }
        }
        self.revision += 1;
        (atom.start, atom.start + n)
    }

    /// Bold, italic, underline: toggled over a range (a zero-length range types in that style).
    pub fn toggle_mark(&mut self, a: usize, b: usize, tag: &str) {
        if self.styled(a, b, tag) {
            if a == b {
                // turned on here and not typed in yet
                self.marks.retain(|m| !(m.tag == tag && m.start == a && m.end == a));
                self.off.push((a, tag.into()));
                // the pending style ends here: split the mark at the caret
                if let Some(i) = self.marks.iter().position(|m| m.tag == tag && m.start <= a && a <= m.end) {
                    let m = self.marks[i].clone();
                    self.marks[i].end = a;
                    if a < m.end {
                        self.marks.push(Mark { start: a, end: m.end, ..m });
                    }
                }
            } else {
                let mut keep = Vec::new();
                for m in self.marks.drain(..) {
                    if m.tag == tag && m.start < b && a < m.end {
                        if m.start < a {
                            keep.push(Mark { end: a, ..m.clone() });
                        }
                        if b < m.end {
                            keep.push(Mark { start: b, ..m.clone() });
                        }
                    } else {
                        keep.push(m);
                    }
                }
                self.marks = keep;
            }
        } else if a == b && self.marks.iter().any(|m| m.tag == tag && m.start < a && a <= m.end) {
            self.off.retain(|(p, t)| !(*p == a && t == tag)); // turned off here, and on again
        } else {
            self.marks.push(Mark { start: a, end: b, tag: tag.into(), attrs: vec![] });
            self.unmark_graphs();
        }
        self.revision += 1;
    }

    /// Is all of a..b bold (italic, underlined)? With a == b: would what is typed there be?
    pub fn styled(&self, a: usize, b: usize, tag: &str) -> bool {
        if a < b {
            return self.marks.iter().any(|m| m.tag == tag && m.start <= a && b <= m.end);
        }
        let off = self.off.iter().any(|(p, t)| *p == a && t == tag);
        self.marks.iter().any(|m| m.tag == tag && (m.start == a && m.end == a || m.start < a && a <= m.end && !off))
    }

    /// Set the kind of a line (Ctrl+Alt+1: heading 1, Ctrl+Alt+0: normal text).
    pub fn set_line_tag(&mut self, line: usize, tag: &str) {
        let b = &mut self.blocks[line];
        if b.row.is_some() || b.tag == "hr" {
            return;
        }
        b.tag = if !b.lists.is_empty() && tag == "p" { "li".into() } else { tag.into() };
        if tag.starts_with('h') {
            b.lists.clear();
        }
        self.revision += 1;
    }

    /// Bulleted or numbered list on or off for a line.
    pub fn toggle_list(&mut self, line: usize, ordered: bool) {
        // (a row would leave its table, and a page break would be gone from the file)
        if self.blocks[line].row.is_some() || self.blocks[line].tag == "hr" {
            return;
        }
        let same = self.blocks[line].lists.last().is_some_and(|l| l.ordered == ordered);
        if same {
            let b = &mut self.blocks[line];
            b.lists.clear();
            b.tag = "p".into();
        } else {
            // join the list just above when it is the same kind
            let above = if line > 0 { self.blocks[line - 1].lists.first().cloned() } else { None };
            let level = match above {
                Some(l) if l.ordered == ordered => l,
                _ => ListLevel { id: 10_000 + self.revision as u32, ordered, attrs: vec![] },
            };
            let b = &mut self.blocks[line];
            b.lists = vec![level];
            b.tag = "li".into();
        }
        self.revision += 1;
    }

    /// Replace a whole line's text with words that are not typed into (a graph's description).
    pub fn set_locked_line(&mut self, line: usize, text: &str) {
        let (s, e) = self.line_range(line);
        let was_read_only = self.read_only;
        self.read_only = false;
        self.atoms.retain(|x| !(x.start >= s && x.end() <= e));
        self.marks.retain(|m| !(m.start >= s && m.end <= e));
        let b = self.byte(s);
        let be = self.byte(e);
        self.text.replace_range(b..be, text);
        let n = text.chars().count();
        let delta = n as isize - (e - s) as isize;
        for x in &mut self.atoms {
            if x.start >= e {
                x.start = (x.start as isize + delta) as usize;
            }
        }
        for m in &mut self.marks {
            if m.start >= e {
                m.start = (m.start as isize + delta) as usize;
            }
            if m.end >= e {
                m.end = (m.end as isize + delta) as usize;
            }
        }
        self.atoms.push(Atom { start: s, len: n, kind: AtomKind::Locked });
        self.atoms.sort_by_key(|x| x.start);
        self.unmark_graphs();
        self.read_only = was_read_only;
        self.revision += 1;
    }

    // ---------- pasting and copying with structure ----------

    /// Put another document's content in at `at` (a paste): its lines, equations and formatting.
    /// One line goes into the current line; more lines split it. Returns the position after it.
    pub fn splice(&mut self, at: usize, other: &Document) -> usize {
        if self.read_only {
            self.refused = Some(READ_ONLY.into());
            return at;
        }
        let mut at = at;
        if let Some(a) = self.atoms.iter().find(|a| a.start < at && at < a.end()) {
            at = a.end();
        }
        let n = other.char_count();
        if n == 0 {
            return at;
        }
        at = self.beside_graph(at);
        // a pasted graph has its line to itself as well
        let (s, e) = self.line_range(self.line_of(at));
        if at < e && other.to_itself(other.blocks.len() - 1) {
            self.put(at, "\n");
        }
        if at > s && other.to_itself(0) {
            at += self.put(at, "\n");
        }
        let line = self.line_of(at);
        let (ls, le) = self.line_range(line);
        // What is hidden stays hidden: lines that go into a visible one, the end of a hidden line that
        // comes after visible ones, and what is pasted over hidden words.
        let k = other.blocks.len() - 1;
        let whole_line = k == 0 && ls == le && self.blocks[line].row.is_none();
        let mut hidden = Vec::new();
        if secret(&other.blocks[0]) && !secret(&self.blocks[line]) && !whole_line && (k == 0 || at > ls) {
            hidden.push(hidden_mark(at, at + other.line_range(0).1));
        }
        if k > 0 && le > at && secret(&self.blocks[line]) && !secret(&other.blocks[k]) {
            hidden.push(hidden_mark(at + n, le + n));
        }
        if self.marks.iter().any(|m| hides(m) && m.end == at) {
            hidden.push(hidden_mark(at, at + n));
        }
        hidden.retain(|m| m.start < m.end);
        let b = self.byte(at);
        self.text.insert_str(b, &other.text);
        for x in &mut self.atoms {
            if x.start >= at {
                x.start += n;
            }
        }
        // (bold switched on, but nothing typed in it yet: not for what is pasted)
        self.marks.retain(|m| m.start < m.end);
        for m in &mut self.marks {
            if at <= m.start {
                m.start += n;
                m.end += n;
            } else if at < m.end {
                m.end += n;
            }
        }
        for x in &other.atoms {
            self.atoms.push(Atom { start: x.start + at, ..x.clone() });
        }
        for m in &other.marks {
            self.marks.push(Mark { start: m.start + at, end: m.end + at, ..m.clone() });
        }
        self.marks.extend(hidden);
        self.atoms.sort_by_key(|x| x.start);
        // its lists and tables keep their own numbers, apart from ours
        let shift = self.blocks.iter().flat_map(|b| b.lists.iter().map(|l| l.id).chain(b.row.iter().map(|r| r.table_id))).max().unwrap_or(0) + 1;
        let fix = |mut b: Block| {
            for l in &mut b.lists {
                l.id += shift;
            }
            if let Some(r) = &mut b.row {
                r.table_id += shift;
            }
            b
        };
        if k > 0 {
            let here = self.blocks[line].clone();
            for j in 1..=k {
                self.blocks.insert(line + j, fix(other.blocks[j].clone()));
            }
            if at == ls {
                self.blocks[line] = fix(other.blocks[0].clone());
            } else {
                self.blocks[line] = here;
            }
        } else if other.to_itself(0) || whole_line && secret(&other.blocks[0]) {
            self.blocks[line] = other.blocks[0].clone(); // (which graph it is)
        }
        self.revision += 1;
        at + n
    }

    /// The whole document in one line, as a table's cell needs it: a space where a line or a cell
    /// ended. Its equations stay equations; a graph is its words.
    pub fn make_one_line(&mut self) {
        for line in 0..self.blocks.len() {
            let (s, e) = self.line_range(line);
            if secret(&self.blocks[line]) && s < e {
                self.marks.push(hidden_mark(s, e));
            }
        }
        self.text = self.text.replace(['\n', '\t'], " ");
        self.atoms.retain(|a| !matches!(a.kind, AtomKind::Locked | AtomKind::PageBreak));
        let end = self.atoms.iter().map(|a| a.end()).max().unwrap_or(0).max(char_len(self.text.trim_end()));
        self.text = self.text.chars().take(end).collect();
        self.marks.retain_mut(|m| {
            m.end = m.end.min(end);
            m.start < m.end
        });
        self.blocks = vec![Block::paragraph()];
    }

    /// Chars a..b as a document of their own (what Copy puts on the clipboard as HTML).
    pub fn slice(&self, a: usize, b: usize) -> Document {
        let mut d = self.clone();
        d.read_only = false;
        let n = d.char_count();
        // Part of an equation or of a graph's description is copied as the characters selected:
        // it stops being an equation (or a description) here. Kept as one, `delete` would take
        // all of it, and the copy would be empty where the text was.
        let parts: Vec<(usize, bool)> = d
            .atoms
            .iter()
            .filter(|x| x.start < b && a < x.end() && (x.start < a || b < x.end()))
            .map(|x| (x.start, matches!(x.kind, AtomKind::Locked)))
            .collect();
        for &(start, locked) in &parts {
            d.atoms.retain(|x| x.start != start);
            if locked {
                let line = d.line_of(start);
                d.blocks[line] = Block::paragraph();
            }
        }
        if b < n {
            d.delete(b, n);
        }
        if a > 0 {
            d.delete(0, a.min(d.char_count()));
        }
        d.cursor_fix = None;
        d
    }

    // ---------- tables (a row is one line, its cells split by tabs) ----------

    /// Each cell of a row line: (start, end) in characters.
    pub fn cell_bounds(&self, line: usize) -> Vec<(usize, usize)> {
        let (s, e) = self.line_range(line);
        let chars: Vec<char> = self.text.chars().skip(s).take(e - s).collect();
        let mut out = Vec::new();
        let mut start = s;
        for (k, c) in chars.iter().enumerate() {
            if *c == '\t' {
                out.push((start, s + k));
                start = s + k + 1;
            }
        }
        out.push((start, e));
        out
    }

    /// The table cell at a position: (line, column).
    pub fn cell_at(&self, pos: usize) -> Option<(usize, usize)> {
        let line = self.line_of(pos);
        self.blocks.get(line)?.row.as_ref()?;
        let col = self.cell_bounds(line).iter().position(|&(a, b)| a <= pos && pos <= b).unwrap_or(0);
        Some((line, col))
    }

    /// The lines of the table that line belongs to.
    pub fn table_lines(&self, line: usize) -> Vec<usize> {
        let Some(id) = self.blocks.get(line).and_then(|b| b.row.as_ref()).map(|r| r.table_id) else { return vec![] };
        (0..self.blocks.len()).filter(|&l| self.blocks[l].row.as_ref().is_some_and(|r| r.table_id == id)).collect()
    }

    /// The line that a new line goes after: this one, or in a table its last row (a line between
    /// two rows would cut the table in two).
    pub fn end_of_table(&self, line: usize) -> usize {
        self.table_lines(line).last().copied().unwrap_or(line)
    }

    fn new_table_id(&self) -> u32 {
        self.blocks.iter().filter_map(|b| b.row.as_ref().map(|r| r.table_id)).max().unwrap_or(0) + 1_000_000
    }

    /// Insert a table after a line (and an empty line after it). Returns the first cell's position.
    pub fn insert_table(&mut self, after: usize, rows: usize, cols: usize, header: bool) -> usize {
        let id = self.new_table_id();
        let (_, le) = self.line_range(after);
        // the lines first, then (once they are rows) the tabs between their cells
        self.insert(le, &"\n".repeat(rows + 1));
        for r in 0..rows {
            let th = header && r == 0;
            let cell = if th { ("th".to_string(), vec![("scope".to_string(), "col".to_string())]) } else { ("td".to_string(), vec![]) };
            self.blocks[after + 1 + r] = Block {
                tag: "tr".into(),
                attrs: vec![],
                lists: vec![],
                row: Some(Row { table_id: id, table_attrs: vec![], section: String::new(), cells: vec![cell; cols] }),
            };
        }
        self.blocks[after + 1 + rows] = Block::paragraph();
        for r in (0..rows).rev() {
            let (s, _) = self.line_range(after + 1 + r);
            self.insert(s, &"\t".repeat(cols.saturating_sub(1)));
        }
        le + 1
    }

    /// A row of empty cells below line. Returns the new line.
    pub fn add_row_below(&mut self, line: usize) -> usize {
        let row = self.blocks[line].row.clone().unwrap();
        let cols = self.cell_bounds(line).len();
        let (_, le) = self.line_range(line);
        self.insert(le, &format!("\n{}", "\t".repeat(cols - 1)));
        self.blocks[line + 1] = Block {
            tag: "tr".into(),
            attrs: vec![],
            lists: vec![],
            row: Some(Row { cells: vec![("td".into(), vec![]); cols], section: row.section.clone(), ..row }),
        };
        line + 1
    }

    /// An empty column to the right of column col, in every row of the table.
    pub fn add_column(&mut self, line: usize, col: usize) {
        for l in self.table_lines(line).into_iter().rev() {
            let bounds = self.cell_bounds(l);
            let at = bounds[col.min(bounds.len() - 1)].1;
            self.insert(at, "\t");
            let row = self.blocks[l].row.as_mut().unwrap();
            let tag = row.cells.get(col).map(|c| c.0.clone()).unwrap_or_else(|| "td".into());
            let attrs = if tag == "th" { vec![("scope".to_string(), "col".to_string())] } else { vec![] };
            let k = (col + 1).min(row.cells.len());
            row.cells.insert(k, (tag, attrs));
        }
    }

    /// Delete a row; returns the line the cursor goes to.
    pub fn delete_row(&mut self, line: usize) -> usize {
        let (s, e) = self.line_range(line);
        self.atoms.retain(|x| !(x.start >= s && x.end() <= e));
        if line + 1 < self.blocks.len() {
            self.delete(s, e + 1);
            line
        } else if line == 0 {
            self.delete(s, e); // nothing else in the document: an empty line stays
            self.blocks[0] = Block::paragraph();
            0
        } else {
            let above = self.blocks[line - 1].clone();
            self.delete(s - 1, e);
            self.blocks[line - 1] = above;
            line - 1
        }
    }

    pub fn delete_column(&mut self, line: usize, col: usize) {
        for l in self.table_lines(line).into_iter().rev() {
            let bounds = self.cell_bounds(l);
            if col >= bounds.len() {
                continue;
            }
            let (a, b) = bounds[col];
            // the cell and one tab beside it
            let (a, b) = if col + 1 < bounds.len() { (a, b + 1) } else { (a - 1, b) };
            self.atoms.retain(|x| !(x.start >= a && x.end() <= b));
            self.delete(a, b);
            let row = self.blocks[l].row.as_mut().unwrap();
            if col < row.cells.len() {
                row.cells.remove(col);
            }
        }
    }

    /// Delete the whole table; returns the line after it (where the cursor goes).
    pub fn delete_table(&mut self, line: usize) -> usize {
        let lines = self.table_lines(line);
        let first = lines[0];
        for l in lines.into_iter().rev() {
            self.delete_row(l);
        }
        first.min(self.blocks.len() - 1)
    }

    // ---------- writing HTML ----------

    fn inline_html(&self, start: usize, end: usize, chars: &[char]) -> String {
        let mut out = String::new();
        let mut open: Vec<usize> = Vec::new();
        let marks: Vec<(usize, &Mark)> = self.marks.iter().enumerate().collect();
        let desired_at = |p: usize| -> Vec<usize> {
            let mut v: Vec<usize> = marks
                .iter()
                .filter(|(_, m)| m.start < m.end && m.start.max(start) <= p && p < m.end.min(end))
                .map(|(i, _)| *i)
                .collect();
            v.sort_by_key(|&i| (self.marks[i].start.max(start), std::cmp::Reverse(self.marks[i].end.min(end)), i));
            v
        };
        let empties_at = |p: usize, out: &mut String| {
            for m in &self.marks {
                if m.start == m.end && m.start == p && !hides(m) {
                    out.push_str(&open_tag(&m.tag, &m.attrs));
                    out.push_str(&format!("</{}>", m.tag));
                }
            }
        };
        let mut p = start;
        while p < end {
            let want = desired_at(p);
            let common = open.iter().zip(&want).take_while(|(a, b)| a == b).count();
            while open.len() > common {
                let i = open.pop().unwrap();
                out.push_str(&format!("</{}>", self.marks[i].tag));
            }
            if start != p || p == start {
                empties_at(p, &mut out);
            }
            for &i in &want[common..] {
                out.push_str(&open_tag(&self.marks[i].tag, &self.marks[i].attrs));
                open.push(i);
            }
            if let Some(atom) = self.atoms.iter().find(|a| a.start == p) {
                match &atom.kind {
                    AtomKind::Equation { attrs, .. } => {
                        out.push_str(&open_tag("span", attrs));
                        out.push_str("</span>");
                    }
                    AtomKind::Break => out.push_str("<br>"),
                    AtomKind::PageBreak => {}
                    AtomKind::Locked => {
                        let t: String = chars[p..atom.end().min(chars.len())].iter().collect();
                        out.push_str(&escape_text(&t));
                    }
                    AtomKind::Raw(h) => out.push_str(h),
                }
                p = atom.end().max(p + 1);
                continue;
            }
            let c = chars[p];
            out.push_str(&escape_text(c.encode_utf8(&mut [0; 4])));
            p += 1;
        }
        while let Some(i) = open.pop() {
            out.push_str(&format!("</{}>", self.marks[i].tag));
        }
        if end > start {
            empties_at(end, &mut out);
        } else {
            empties_at(start, &mut out);
        }
        out
    }

    pub fn to_html(&self) -> String {
        let chars: Vec<char> = self.text.chars().collect();
        let starts = self.line_starts();
        let mut out = String::new();
        let mut lists: Vec<(u32, String)> = Vec::new();
        let mut table: Option<(u32, String)> = None; // id, open section
        for (line, block) in self.blocks.iter().enumerate() {
            let s = starts[line];
            let e = starts.get(line + 1).map(|x| x - 1).unwrap_or(chars.len());
            // tables
            let this_table = block.row.as_ref().map(|r| r.table_id);
            if let Some((id, section)) = &table
                && this_table != Some(*id)
            {
                if !section.is_empty() {
                    out.push_str(&format!("</{section}>"));
                }
                out.push_str("</table>");
                table = None;
            }
            // lists
            let common = lists.iter().zip(&block.lists).take_while(|(a, b)| a.0 == b.id).count();
            while lists.len() > common {
                let (_, tag) = lists.pop().unwrap();
                out.push_str(&format!("</li></{tag}>"));
            }
            if !block.lists.is_empty() && lists.len() == block.lists.len() {
                out.push_str("</li>");
                out.push_str(&open_tag("li", &block.attrs));
            } else {
                while lists.len() < block.lists.len() {
                    let level = &block.lists[lists.len()];
                    let tag = if level.ordered { "ol" } else { "ul" };
                    out.push_str(&open_tag(tag, &level.attrs));
                    lists.push((level.id, tag.into()));
                    let attrs = if lists.len() == block.lists.len() { block.attrs.clone() } else { vec![] };
                    out.push_str(&open_tag("li", &attrs));
                }
            }
            let empty = s == e;
            if let Some(row) = &block.row {
                if table.is_none() {
                    out.push_str(&open_tag("table", &row.table_attrs));
                    table = Some((row.table_id, String::new()));
                }
                let (_, section) = table.as_mut().unwrap();
                if *section != row.section {
                    if !section.is_empty() {
                        out.push_str(&format!("</{section}>"));
                    }
                    if !row.section.is_empty() {
                        out.push_str(&format!("<{}>", row.section));
                    }
                    *section = row.section.clone();
                }
                out.push_str(&open_tag("tr", &block.attrs));
                let mut cs = s;
                let mut k = 0;
                loop {
                    let ce = (cs..e).find(|&i| chars[i] == '\t').unwrap_or(e);
                    let (tag, attrs) = row.cells.get(k).cloned().unwrap_or(("td".into(), vec![]));
                    out.push_str(&open_tag(&tag, &attrs));
                    if ce == cs {
                        out.push_str("<br>");
                    } else {
                        out.push_str(&self.inline_html(cs, ce, &chars));
                    }
                    out.push_str(&format!("</{tag}>"));
                    k += 1;
                    if ce >= e {
                        break;
                    }
                    cs = ce + 1;
                }
                out.push_str("</tr>");
                continue;
            }
            let inner = if empty { String::new() } else { self.inline_html(s, e, &chars) };
            match block.tag.as_str() {
                "hr" => out.push_str(&open_tag("hr", &block.attrs)),
                "" => out.push_str(&inner),
                "li" => out.push_str(if inner.is_empty() { "<br>" } else { &inner }),
                tag => {
                    out.push_str(&open_tag(tag, &block.attrs));
                    out.push_str(if inner.is_empty() { "<br>" } else { &inner });
                    out.push_str(&format!("</{tag}>"));
                }
            }
        }
        if let Some((_, section)) = table {
            if !section.is_empty() {
                out.push_str(&format!("</{section}>"));
            }
            out.push_str("</table>");
        }
        while let Some((_, tag)) = lists.pop() {
            out.push_str(&format!("</li></{tag}>"));
        }
        out
    }

    /// The words of the whole document, for the word count and spelling.
    pub fn word_count(&self) -> usize {
        let mut chars: Vec<char> = self.text.chars().collect();
        for a in &self.atoms {
            if matches!(a.kind, AtomKind::Equation { .. }) {
                for c in chars.iter_mut().skip(a.start).take(a.len) {
                    *c = ' ';
                }
            }
        }
        let s: String = chars.into_iter().collect();
        s.split_whitespace().count() + self.equations().count()
    }
}

// ---------- the edit control's text ----------

impl eframe::egui::TextBuffer for Document {
    fn is_mutable(&self) -> bool {
        true
    }
    fn as_str(&self) -> &str {
        &self.text
    }
    fn insert_text(&mut self, text: &str, char_index: eframe::egui::text::CharIndex) -> usize {
        self.insert(char_index.0, text)
    }
    fn delete_char_range(&mut self, char_range: std::ops::Range<eframe::egui::text::CharIndex>) {
        self.erase(char_range.start.0, char_range.end.0)
    }
    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Document>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(h: &str) {
        let d = Document::from_html(h);
        assert_eq!(d.to_html(), h, "\nblocks: {:#?}", d.blocks);
    }

    #[test]
    fn round_trips_paragraphs_headings_equations() {
        round(r#"<p>workshop 31</p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="f(x) = 2x^{4} - x^{3} - 1" data-display="true"></span></p><p class="eq-line">f''(x) = 6x(4x - 1= 0&nbsp;</p><p><br></p><h1>q2</h1>"#);
    }

    #[test]
    fn round_trips_marks_and_inline_equations() {
        round(r#"<p>a <strong>bold <em>both</em></strong> and <u>under</u> with <span class="eq" contenteditable="false" data-latex="x^{2}"></span> inline.</p>"#);
        round(r#"<p><span class="comment" data-teacher="true">note</span> text &amp; &lt;more&gt;</p>"#);
    }

    #[test]
    fn round_trips_lists_tables_page_breaks() {
        round("<ul><li>one</li><li>two<ul><li>inner</li></ul></li><li>three</li></ul><ol start=\"3\"><li>a</li></ol>");
        round("<table><tbody><tr><th scope=\"col\">x</th><th scope=\"col\">y</th></tr><tr><td>1</td><td><br></td></tr></tbody></table><p>after</p>");
        round(r#"<p>before</p><hr class="page-break"><p>after</p>"#);
        round(r#"<p class="graph-line" data-graph-id="g1">Graph: y = x^2: a parabola. Press Enter to explore it by sound.</p>"#);
    }

    #[test]
    fn the_real_notebook_round_trips() {
        // A real notebook on this computer, read in place (never copied or changed). Skipped
        // when it is not named in local-paths.json, or not there.
        let Some(path) = crate::local_test_file("notebook", "") else { return };
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let h = v["html"].as_str().unwrap();
        let d = Document::from_html(h);
        assert_eq!(d.to_html(), h);
        assert!(d.equations().count() >= 8);
        assert!(d.blocks.iter().any(|b| b.heading_level() == Some(1)));
    }

    #[test]
    fn equations_are_one_piece_when_editing() {
        let mut d = Document::from_html(r#"<p>a <span class="eq" contenteditable="false" data-latex="x^{2}"></span> b</p>"#);
        assert_eq!(d.text, "a x^2 b");
        assert_eq!(d.insert(3, "z"), 0, "typing inside an equation is refused");
        assert!(d.refused.is_some());
        d.delete(4, 5); // Backspace on the equation's last character
        assert_eq!(d.text, "a  b");
        assert_eq!(d.cursor_fix, Some(2));
        assert!(d.atoms.is_empty());
        assert_eq!(d.to_html(), "<p>a  b</p>");
    }

    /// Words on the line of a page break were lost in the saved file, and nothing said so.
    #[test]
    fn a_page_break_has_its_line_to_itself() {
        const HTML: &str = r#"<p>a</p><hr class="page-break"><p>b</p>"#;
        let new = || Document::from_html(HTML);
        let (s, e) = new().line_range(1);
        let mut d = new();
        d.insert(s, "over");
        d.insert(e + 5, "under");
        assert_eq!(d.to_html(), r#"<p>a</p><p>over</p><hr class="page-break"><p>under</p><p>b</p>"#);
        for (a, b) in [(e, e + 1), (s - 1, s)] {
            let mut d = new();
            d.erase(a, b); // Backspace after it, Delete before it
            assert_eq!(d.to_html(), HTML);
            assert_eq!(d.refused.take().unwrap(), "A page break has a line to itself. Delete on its line takes it out.");
        }
        let mut d = new();
        d.insert_equation(e, e, "x", false);
        assert_eq!(Document::from_html(&d.to_html()).equations().count(), 1);
        let mut d = new();
        d.splice(s, &Document::from_html("<p>pasted</p>"));
        assert!(Document::from_html(&d.to_html()).text.contains("pasted"));
        // Delete at its start, or its words typed over
        let mut d = new();
        d.erase(s, s + 1);
        assert_eq!(d.to_html().replace("<br>", ""), "<p>a</p><p></p><p>b</p>");
        d.insert(s, "words");
        assert_eq!(d.to_html(), "<p>a</p><p>words</p><p>b</p>");
        // an empty line beside it can go
        let mut d = Document::from_html(r#"<p><br></p><hr class="page-break"><p>b</p>"#);
        let s = d.line_range(1).0;
        d.erase(s - 1, s);
        assert_eq!(d.to_html(), r#"<hr class="page-break"><p>b</p>"#);
    }

    #[test]
    fn a_table_alone_in_the_document_can_go() {
        for html in ["<table><tbody><tr><td>1</td><td>2</td></tr><tr><td>3</td><td>4</td></tr></tbody></table>", "<p><br></p><table><tbody><tr><td>1</td></tr></tbody></table>"] {
            let mut d = Document::from_html(html);
            d.delete_table(d.blocks.len() - 1);
            assert!(d.blocks.iter().all(|b| b.row.is_none()), "{}", d.to_html());
        }
    }

    #[test]
    fn enter_and_backspace_split_and_join_lines() {
        let mut d = Document::from_html("<h1>Title</h1><p>body</p>");
        d.insert(5, "\n");
        assert_eq!(d.blocks.len(), 3);
        assert_eq!(d.blocks[1].tag, "p", "a new line after a heading is normal text");
        d.insert(6, "x");
        assert_eq!(d.to_html(), "<h1>Title</h1><p>x</p><p>body</p>");
        d.delete(5, 7); // join "x" back and remove it
        assert_eq!(d.to_html(), "<h1>Title</h1><p>body</p>");
        // Backspace at the start of "body" joins it to the heading
        d.delete(5, 6);
        assert_eq!(d.to_html(), "<h1>Titlebody</h1>");
    }

    #[test]
    fn bold_on_then_typing_is_bold() {
        let mut d = Document::from_html("<p>ab</p>");
        d.toggle_mark(1, 1, "strong");
        d.insert(1, "X");
        assert_eq!(d.to_html(), "<p>a<strong>X</strong>b</p>");
        d.toggle_mark(0, 3, "em");
        assert_eq!(d.to_html(), "<p><em>a<strong>X</strong>b</em></p>");
    }

    #[test]
    fn new_equation_and_back_to_text() {
        let mut d = Document::from_html("<p>x^2 + 1</p>");
        let (a, b) = d.insert_equation(0, 7, "x^{2} + 1", true);
        assert_eq!((a, b), (0, 7));
        assert_eq!(d.to_html(), r#"<p><span class="eq" contenteditable="false" data-latex="x^{2} + 1" data-display="true"></span></p>"#);
        d.equation_to_text(0, true);
        assert_eq!(d.to_html(), "<p>x^{2} + 1</p>");
    }

    #[test]
    fn tables_made_and_changed_from_the_menu() {
        let mut d = Document::from_html("<p>a</p>");
        let first = d.insert_table(0, 2, 2, true);
        assert_eq!(first, 2);
        assert_eq!(d.to_html(), r#"<p>a</p><table><tr><th scope="col"><br></th><th scope="col"><br></th></tr><tr><td><br></td><td><br></td></tr></table><p><br></p>"#);
        d.insert(2, "x");
        let l = d.add_row_below(1);
        assert_eq!(l, 2);
        d.add_column(1, 0);
        assert_eq!(d.to_html(), r#"<p>a</p><table><tr><th scope="col">x</th><th scope="col"><br></th><th scope="col"><br></th></tr><tr><td><br></td><td><br></td><td><br></td></tr><tr><td><br></td><td><br></td><td><br></td></tr></table><p><br></p>"#);
        d.delete_column(1, 0);
        d.delete_row(3);
        assert_eq!(d.to_html(), r#"<p>a</p><table><tr><th scope="col"><br></th><th scope="col"><br></th></tr><tr><td><br></td><td><br></td></tr></table><p><br></p>"#);
        d.delete_table(1);
        assert_eq!(d.to_html(), "<p>a</p><p><br></p>");
    }

    #[test]
    fn pasting_lines_and_equations_into_a_line() {
        // one line of text with an equation, pasted in the middle of a line
        let mut d = Document::from_html("<p>ab</p>");
        let part = Document::from_html(r#"<p>x <span class="eq" contenteditable="false" data-latex="y^{2}"></span></p>"#);
        let end = d.splice(1, &part);
        assert_eq!(end, 1 + part.char_count());
        assert_eq!(d.to_html(), r#"<p>ax <span class="eq" contenteditable="false" data-latex="y^{2}"></span>b</p>"#);
        // a heading and a list pasted at the start of a line
        let mut d = Document::from_html("<p>end</p>");
        d.splice(0, &Document::from_html("<h2>Title</h2><ul><li>one</li></ul><p></p>"));
        assert_eq!(d.to_html(), "<h2>Title</h2><ul><li>one</li></ul><p>end</p>");
        // copy: a part of the document as a document of its own
        let d = Document::from_html("<h1>Head</h1><p>one <b>two</b> three</p>");
        assert_eq!(d.slice(9, 16).to_html(), "<p><b>two</b> thr</p>");
    }

    /// Bold switched on with nothing typed yet waits at the caret: what is pasted there does not
    /// get an empty bold in it.
    #[test]
    fn bold_that_waits_is_gone_after_pasting() {
        let mut d = Document::from_html("<p>ab</p>");
        d.toggle_mark(1, 1, "strong");
        d.splice(1, &Document::from_html("<p>x</p>"));
        assert_eq!(d.to_html(), "<p>axb</p>");
    }
}

#[cfg(test)]
mod line_range_tests {
    use super::Document;

    #[test]
    fn line_range_is_the_same_as_from_the_line_starts() {
        for text in ["", "a", "\n", "ab\n", "ab\ncd", "\n\nx\n\n", "é\nàb\n\nz"] {
            let d = Document { text: text.to_string(), ..Default::default() };
            let starts = d.line_starts();
            let n = d.char_count();
            for line in 0..starts.len() + 2 {
                // (the old way: every start listed, then the one asked for)
                let s = starts[line.min(starts.len() - 1)];
                let e = starts.get(line + 1).map(|x| x - 1).unwrap_or(n);
                assert_eq!(d.line_range(line), (s, e), "{text:?}, line {line}");
            }
        }
    }
}
