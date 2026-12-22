//! Save as PDF (and Print): a tagged PDF made here, with krilla. Headings are real headings and
//! the PDF's outline (bookmarks), paragraphs, lists and tables are tagged as such, and each
//! equation is a Formula whose alternative text is its spoken words (MathCAT, or its typed form),
//! so a screen reader reads it. The notebook itself goes inside as an attachment (nb-core), so
//! opening the PDF in the notebook gives back the editable notebook.

use crate::doc::{AtomKind, Document};
use crate::equation::latex_to_plain;
use crate::graphpic::{Drawing, Ink, NUMBER};
use crate::mathdraw::{MBox, Measure, Op};
use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use krilla::Document as Pdf;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point};
use krilla::metadata::Metadata;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineJoin, Stroke, StrokeDash};
use krilla::tagging::{ContentTag, ListNumbering, SpanTag, Tag, TagGroup, TagTree, TableHeaderScope};
use krilla::text::{Font, TextDirection};
use std::num::NonZeroU16;
use std::sync::Arc;

const PAGE_W: f32 = 612.0;
const PAGE_H: f32 = 792.0;
const MARGIN: f32 = 72.0;
const BODY: f32 = 11.5;
/// A graph's size in the file, in points (72 an inch): as in the window.
pub const PICTURE: Vec2 = vec2(crate::graphpic::WIDTH, crate::graphpic::HEIGHT - 6.0);

struct Face {
    font: Font,
    data: Arc<Vec<u8>>,
    index: u32,
}
impl Face {
    fn load(file: &str, index: u32) -> Option<Face> {
        let dir = std::env::var("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).unwrap_or_else(|_| r"C:\Windows\Fonts".into());
        let data = Arc::new(std::fs::read(dir.join(file)).ok()?);
        let font = Font::new(data.clone().into(), index)?;
        Some(Face { font, data, index })
    }
    /// Width of a text at a size, in points (advance widths, no kerning).
    fn width(&self, s: &str, size: f32) -> f32 {
        let Ok(f) = ttf_parser::Face::parse(&self.data, self.index) else { return s.chars().count() as f32 * size * 0.5 };
        let upem = f.units_per_em() as f32;
        s.chars().map(|c| f.glyph_index(c).and_then(|g| f.glyph_hor_advance(g)).unwrap_or((upem * 0.5) as u16) as f32).sum::<f32>() * size / upem
    }
}

struct Fonts {
    regular: Face,
    bold: Face,
    italic: Face,
    bold_italic: Face,
    maths: Face,
}
impl Fonts {
    fn load() -> Result<Fonts, String> {
        let need = |f: Option<Face>, name: &str| f.ok_or_else(|| format!("The font {name} is not on this computer."));
        Ok(Fonts {
            regular: need(Face::load("segoeui.ttf", 0), "Segoe UI")?,
            bold: need(Face::load("segoeuib.ttf", 0), "Segoe UI Bold")?,
            italic: need(Face::load("segoeuii.ttf", 0), "Segoe UI Italic")?,
            bold_italic: need(Face::load("segoeuiz.ttf", 0), "Segoe UI Bold Italic")?,
            // Cambria Math is the second font in cambria.ttc
            maths: need(Face::load("cambria.ttc", 1), "Cambria Math")?,
        })
    }
    fn face(&self, bold: bool, italic: bool) -> &Face {
        match (bold, italic) {
            (true, true) => &self.bold_italic,
            (true, false) => &self.bold,
            (false, true) => &self.italic,
            _ => &self.regular,
        }
    }
}

struct MathMeasure<'a>(&'a Face);
impl Measure for MathMeasure<'_> {
    fn text(&self, s: &str) -> (f32, f32, f32) {
        (self.0.width(s, 1.0), 0.72, 0.22)
    }
}

/// A piece of a line: words in one style, a space, or an equation.
#[derive(Clone)]
enum Piece {
    Word { text: String, bold: bool, italic: bool, underline: bool },
    Space,
    Math { latex: String, display: bool },
}

/// What a laid-out piece draws.
enum Placed {
    Text { x: f32, text: String, bold: bool, italic: bool, underline: bool, w: f32 },
    Math { x: f32, b: MBox, alt: String },
}

/// The tag tree, built while laying out, filled with the drawn content afterwards.
enum K {
    P,
    H(u8, String),
    L(bool),
    LI,
    LBody,
    Table,
    TR,
    TH,
    TD,
}
enum T {
    G(K, Vec<T>),
    /// The drawn content number n.
    C(usize),
}

/// One drawing step on a page.
enum Draw {
    Text { x: f32, y: f32, text: String, bold: bool, italic: bool, size: f32, underline: bool, w: f32 },
    Math { x: f32, y: f32, b: MBox, alt: String },
    Line { a: (f32, f32), b: (f32, f32), width: f32 },
    Graph { r: Rect, inks: Vec<Ink> },
}

struct Writer<'a> {
    fonts: Fonts,
    words: &'a dyn Fn(&str, bool) -> String,
    /// (page, its drawing steps)
    contents: Vec<(usize, Vec<Draw>)>,
    page: usize,
    y: f32,
    outline: Vec<(u8, String, usize, f32)>,
}

fn pieces(doc: &Document, a: usize, b: usize) -> Vec<Piece> {
    let chars: Vec<char> = doc.text.chars().collect();
    let mut out = Vec::new();
    let mut p = a;
    while p < b {
        if let Some(at) = doc.atoms.iter().find(|x| x.start == p) {
            match &at.kind {
                AtomKind::Equation { latex, display, .. } => out.push(Piece::Math { latex: latex.clone(), display: *display }),
                AtomKind::Break => out.push(Piece::Space),
                AtomKind::PageBreak | AtomKind::Raw(_) => {}
                AtomKind::Locked => {
                    for w in chars[at.start..at.end().min(b)].iter().collect::<String>().split(' ') {
                        if !w.is_empty() {
                            out.push(Piece::Word { text: w.into(), bold: false, italic: false, underline: false });
                        }
                        out.push(Piece::Space);
                    }
                }
            }
            p = at.end().max(p + 1);
            continue;
        }
        let c = chars[p];
        if c == ' ' || c == '\u{a0}' || c == '\t' {
            out.push(Piece::Space);
            p += 1;
            continue;
        }
        let has = |tags: &[&str]| doc.marks.iter().any(|m| m.start <= p && p < m.end && tags.contains(&m.tag.as_str()));
        let (bold, italic, underline) = (has(&["strong", "b"]), has(&["em", "i"]), has(&["u"]));
        match out.last_mut() {
            Some(Piece::Word { text, bold: b0, italic: i0, underline: u0 }) if *b0 == bold && *i0 == italic && *u0 == underline => text.push(c),
            _ => out.push(Piece::Word { text: c.to_string(), bold, italic, underline }),
        }
        p += 1;
    }
    out
}

impl Writer<'_> {
    fn new_page(&mut self) {
        self.page += 1;
        self.y = MARGIN;
    }
    fn need(&mut self, h: f32) {
        if self.y + h > PAGE_H - MARGIN && self.y > MARGIN + 1.0 {
            self.new_page();
        }
    }
    fn content(&mut self, draws: Vec<Draw>) -> T {
        self.contents.push((self.page, draws));
        T::C(self.contents.len() - 1)
    }

    /// Lines of a paragraph, broken to the width; each line: (placed pieces, ascent, descent).
    fn lines(&self, pieces: &[Piece], size: f32, width: f32, bold_all: bool) -> Vec<(Vec<Placed>, f32, f32)> {
        let mut lines = Vec::new();
        let mut cur: Vec<Placed> = Vec::new();
        let (mut x, mut asc, mut desc) = (0f32, size * 0.8, size * 0.25);
        let space = self.fonts.regular.width(" ", size);
        let mut pending_space = false;
        for p in pieces {
            let (item_w, item) = match p {
                Piece::Space => {
                    pending_space = !cur.is_empty();
                    continue;
                }
                Piece::Word { text, bold, italic, underline } => {
                    let w = self.fonts.face(*bold || bold_all, *italic).width(text, size);
                    (w, Placed::Text { x: 0.0, text: text.clone(), bold: *bold || bold_all, italic: *italic, underline: *underline, w })
                }
                Piece::Math { latex, display } => {
                    let msize = if *display { size * 1.1 } else { size };
                    let mathml = nb_core::tex::latex_to_mathml(latex, *display).unwrap_or_default();
                    let m = MathMeasure(&self.fonts.maths);
                    let b = crate::mathdraw::layout(&mathml, msize, &m).unwrap_or_else(|| {
                        crate::mathdraw::layout(&format!("<math><mtext>{}</mtext></math>", crate::html::escape_text(&latex_to_plain(latex))), msize, &m).unwrap_or_default()
                    });
                    (b.w, Placed::Math { x: 0.0, b, alt: (self.words)(latex, *display) })
                }
            };
            let gap = if pending_space { space } else { 0.0 };
            if x + gap + item_w > width && !cur.is_empty() {
                lines.push((std::mem::take(&mut cur), asc, desc));
                x = 0.0;
                asc = size * 0.8;
                desc = size * 0.25;
            } else {
                x += gap;
            }
            let placed = match item {
                Placed::Text { text, bold, italic, underline, w, .. } => Placed::Text { x, text, bold, italic, underline, w },
                Placed::Math { b, alt, .. } => {
                    asc = asc.max(b.asc + 1.0);
                    desc = desc.max(b.desc + 1.0);
                    Placed::Math { x, b, alt }
                }
            };
            cur.push(placed);
            x += item_w;
            pending_space = false;
        }
        if !cur.is_empty() || lines.is_empty() {
            lines.push((cur, asc, desc));
        }
        lines
    }

    /// A block of lines into the pages; returns its content (one per page it is on).
    #[allow(clippy::too_many_arguments)]
    fn flow(&mut self, pieces: &[Piece], size: f32, left: f32, width: f32, bold: bool, center: bool, gap_after: f32) -> Vec<T> {
        let lines = self.lines(pieces, size, width, bold);
        let mut out = Vec::new();
        let mut draws = Vec::new();
        for (placed, asc, desc) in lines {
            let h = asc + desc + size * 0.25;
            if self.y + h > PAGE_H - MARGIN && self.y > MARGIN + 1.0 {
                if !draws.is_empty() {
                    let c = self.content(std::mem::take(&mut draws));
                    out.push(c);
                }
                self.new_page();
            }
            let line_w = placed
                .iter()
                .map(|p| match p {
                    Placed::Text { x, w, .. } => x + w,
                    Placed::Math { x, b, .. } => x + b.w,
                })
                .fold(0.0, f32::max);
            let shift = if center { (width - line_w).max(0.0) / 2.0 } else { 0.0 };
            let base = self.y + asc;
            for p in placed {
                match p {
                    Placed::Text { x, text, bold, italic, underline, w } => draws.push(Draw::Text { x: left + shift + x, y: base, text, bold, italic, size, underline, w }),
                    Placed::Math { x, b, alt } => draws.push(Draw::Math { x: left + shift + x, y: base, b, alt }),
                }
            }
            self.y += h;
        }
        self.y += gap_after;
        if !draws.is_empty() {
            let c = self.content(draws);
            out.push(c);
        }
        out
    }
}

enum Drawn {
    Id(krilla::tagging::Identifier),
    Formula(Option<String>, krilla::tagging::Identifier),
}

fn build(t: T, drawn: &mut Vec<Vec<Drawn>>, into: &mut TagGroup) {
    match t {
        T::C(i) => {
            for o in std::mem::take(&mut drawn[i]) {
                match o {
                    Drawn::Id(id) => into.push(id),
                    Drawn::Formula(alt, id) => {
                        let mut f = TagGroup::new(Tag::Formula(alt));
                        f.push(id);
                        into.push(f);
                    }
                }
            }
        }
        T::G(k, kids) => {
            let mut g = match k {
                K::P => TagGroup::new(Tag::P),
                K::H(level, title) => TagGroup::new(Tag::Hn(NonZeroU16::new(level.max(1) as u16).unwrap(), Some(title))),
                K::L(ordered) => TagGroup::new(Tag::L(if ordered { ListNumbering::Decimal } else { ListNumbering::Disc })),
                K::LI => TagGroup::new(Tag::LI),
                K::LBody => TagGroup::new(Tag::LBody),
                K::Table => TagGroup::new(Tag::Table),
                K::TR => TagGroup::new(Tag::TR),
                K::TH => TagGroup::new(Tag::TH(TableHeaderScope::Column)),
                K::TD => TagGroup::new(Tag::TD),
            };
            for c in kids {
                build(c, drawn, &mut g);
            }
            into.push(g);
        }
    }
}

/// The notebook's document as tagged PDF bytes (with the notebook attached when `attach` is Some).
/// `graphs`: the notebook's graphs, drawn above their descriptions.
pub fn make_pdf(doc: &Document, graphs: &[(String, serde_json::Value)], title: &str, words: &dyn Fn(&str, bool) -> String, attach: Option<&str>) -> Result<Vec<u8>, String> {
    let fonts = Fonts::load()?;
    let mut w = Writer { fonts, words, contents: Vec::new(), page: 0, y: MARGIN, outline: Vec::new() };
    let width = PAGE_W - 2.0 * MARGIN;
    let starts = doc.line_starts();
    let n = doc.char_count();
    let range = |l: usize| (starts[l], starts.get(l + 1).map(|x| x - 1).unwrap_or(n));
    let mut tree: Vec<T> = Vec::new();
    let mut counters: std::collections::HashMap<u32, usize> = Default::default();
    let mut line = 0;
    while line < doc.blocks.len() {
        let b = &doc.blocks[line];
        let (s, e) = range(line);
        if b.tag == "hr" {
            w.new_page();
            line += 1;
            continue;
        }
        if b.row.is_some() {
            // a table: rows of cells side by side, with ruled borders
            let lines = doc.table_lines(line);
            let cols = lines.iter().map(|&l| doc.cell_bounds(l).len()).max().unwrap_or(1);
            let cw = width / cols as f32;
            let mut rows = Vec::new();
            for &l in &lines {
                let header = doc.blocks[l].row.as_ref().unwrap().cells.first().is_some_and(|c| c.0 == "th");
                w.need(BODY * 2.0);
                let top = w.y;
                let mut bottom = top;
                let mut cells = Vec::new();
                for (k, (a, z)) in doc.cell_bounds(l).into_iter().enumerate() {
                    w.y = top + 3.0;
                    let c = w.flow(&pieces(doc, a, z), BODY, MARGIN + k as f32 * cw + 4.0, cw - 8.0, header, false, 3.0);
                    bottom = bottom.max(w.y);
                    cells.push(T::G(if header { K::TH } else { K::TD }, c));
                }
                w.y = bottom;
                let mut rules = Vec::new();
                for k in 0..=cols {
                    let x = MARGIN + k as f32 * cw;
                    rules.push(Draw::Line { a: (x, top), b: (x, bottom), width: 0.5 });
                }
                rules.push(Draw::Line { a: (MARGIN, top), b: (MARGIN + width, top), width: 0.5 });
                rules.push(Draw::Line { a: (MARGIN, bottom), b: (MARGIN + width, bottom), width: 0.5 });
                cells.push(w.content(rules));
                rows.push(T::G(K::TR, cells));
            }
            w.y += 8.0;
            tree.push(T::G(K::Table, rows));
            line = lines.last().copied().unwrap_or(line) + 1;
            continue;
        }
        if let Some(level) = b.heading_level() {
            let size = [20.0, 16.0, 14.0, 12.5, 12.0, 12.0][(level as usize - 1).min(5)];
            let text: String = doc.text.chars().skip(s).take(e - s).collect();
            w.need(size * 2.5);
            w.y += size * 0.6;
            w.outline.push((level, text.trim().to_string(), w.page, w.y));
            let c = w.flow(&pieces(doc, s, e), size, MARGIN, width, true, false, size * 0.4);
            tree.push(T::G(K::H(level, text.trim().to_string()), c));
            line += 1;
            continue;
        }
        if let Some(first) = b.lists.first() {
            // the items of one list, each with its number or bullet
            let id = first.id;
            let ordered = first.ordered;
            let mut items = Vec::new();
            while line < doc.blocks.len() && doc.blocks[line].lists.first().is_some_and(|l| l.id == id) {
                let blk = &doc.blocks[line];
                let level = blk.lists.last().unwrap();
                let (s, e) = range(line);
                let depth = blk.lists.len();
                let k = counters.entry(level.id).or_insert(0);
                *k += 1;
                let label = if level.ordered {
                    let start: usize = level.attrs.iter().find(|(a, _)| a == "start").and_then(|(_, v)| v.parse().ok()).unwrap_or(1);
                    format!("{}.", start + *k - 1)
                } else {
                    "•".to_string()
                };
                let left = MARGIN + 22.0 * depth as f32;
                w.need(BODY * 1.6);
                let lw = w.fonts.regular.width(&label, BODY);
                let y0 = w.y + BODY * 0.8;
                let label_draw = w.content(vec![Draw::Text { x: left - 6.0 - lw, y: y0, text: label, bold: false, italic: false, size: BODY, underline: false, w: lw }]);
                let body = w.flow(&pieces(doc, s, e), BODY, left, width - 22.0 * depth as f32, false, false, 2.0);
                items.push(T::G(K::LI, vec![T::G(K::P, vec![label_draw]), T::G(K::LBody, body)]));
                line += 1;
            }
            w.y += BODY * 0.4;
            tree.push(T::G(K::L(ordered), items));
            continue;
        }
        if s == e {
            w.y += BODY * 0.9; // an empty line
            line += 1;
            continue;
        }
        if let Some(id) = b.attr("data-graph-id") {
            let text: String = doc.text.chars().skip(s).take(e - s).collect();
            let g = crate::graphpic::exported(id, &text, graphs);
            if let Some(pic) = &g.picture {
                // (on one page with the first lines of its description)
                w.need(PICTURE.y + BODY * 5.0);
                let r = Rect::from_min_size(pos2(MARGIN, w.y), PICTURE);
                w.content(vec![Draw::Graph { r, inks: pic.inks(r, false) }]);
                w.y += PICTURE.y + 4.0;
            }
            let mut words = Vec::new();
            for (part, bold) in [(&g.name, true), (&g.words, false)] {
                for word in part.split_whitespace() {
                    words.push(Piece::Word { text: word.into(), bold, italic: false, underline: false });
                    words.push(Piece::Space);
                }
            }
            let c = w.flow(&words, BODY, MARGIN, width, false, false, BODY * 0.8);
            tree.push(T::G(K::P, c));
            line += 1;
            continue;
        }
        let only_eq = {
            let eqs: Vec<_> = doc.atoms.iter().filter(|a| a.start >= s && a.end() <= e && matches!(a.kind, AtomKind::Equation { .. })).collect();
            let text: String = doc.text.chars().skip(s).take(e - s).collect();
            eqs.len() == 1 && text.trim().chars().count() == eqs[0].len
        };
        w.need(BODY * 1.5);
        let c = w.flow(&pieces(doc, s, e), BODY, MARGIN, width, false, only_eq, BODY * 0.55);
        tree.push(T::G(K::P, c));
        line += 1;
    }

    // ---- drawing (page by page), then the tags around what was drawn ----
    let mut drawn: Vec<Vec<Drawn>> = (0..w.contents.len()).map(|_| Vec::new()).collect();
    let mut pdf = Pdf::new();
    for page_no in 0..=w.page {
        let mut page = pdf.start_page_with(PageSettings::from_wh(PAGE_W, PAGE_H).unwrap());
        let mut surface = page.surface();
        for (ci, (pg, draws)) in w.contents.iter().enumerate() {
            if *pg != page_no {
                continue;
            }
            for d in draws {
                match d {
                    Draw::Text { x, y, text, bold, italic, size, underline, w: tw } => {
                        let id = surface.start_tagged(ContentTag::Span(SpanTag::empty()));
                        surface.set_fill(Some(Fill::default()));
                        surface.draw_text(Point::from_xy(*x, *y), w.fonts.face(*bold, *italic).font.clone(), *size, text, false, TextDirection::Auto);
                        if *underline {
                            line_path(&mut surface, (*x, *y + 1.5), (*x + tw, *y + 1.5), 0.6);
                        }
                        surface.end_tagged();
                        drawn[ci].push(Drawn::Id(id));
                    }
                    Draw::Math { x, y, b, alt } => {
                        let id = surface.start_tagged(ContentTag::Other);
                        draw_math(&mut surface, b, *x, *y, &w.fonts.maths);
                        surface.end_tagged();
                        drawn[ci].push(Drawn::Formula(Some(alt.clone()), id));
                    }
                    Draw::Graph { r, inks } => {
                        // (decoration: its description is the text under it)
                        let artifact = krilla::tagging::Artifact::new(krilla::tagging::ArtifactType::Other, None);
                        surface.start_tagged(ContentTag::Artifact(artifact));
                        draw_graph(&mut surface, *r, inks, &w.fonts.regular);
                        surface.end_tagged();
                    }
                    Draw::Line { a, b, width } => {
                        let artifact = krilla::tagging::Artifact::new(krilla::tagging::ArtifactType::Other, None);
                        surface.start_tagged(ContentTag::Artifact(artifact));
                        line_path(&mut surface, *a, *b, *width);
                        surface.end_tagged();
                    }
                }
            }
        }
        surface.finish();
        page.finish();
    }
    let mut root = TagGroup::new(Tag::Part);
    for t in tree {
        build(t, &mut drawn, &mut root);
    }
    let mut tags = TagTree::new();
    tags.push(root);
    // the outline: headings as bookmarks, nested by level
    let mut outline = Outline::new();
    let mut stack: Vec<(u8, OutlineNode)> = Vec::new();
    for (level, text, page, y) in w.outline {
        while stack.last().is_some_and(|(l, _)| *l >= level) {
            let (_, done) = stack.pop().unwrap();
            match stack.last_mut() {
                Some((_, parent)) => parent.push_child(done),
                None => outline.push_child(done),
            }
        }
        stack.push((level, OutlineNode::new(text, XyzDestination::new(page, Point::from_xy(MARGIN, y)))));
    }
    while let Some((_, done)) = stack.pop() {
        match stack.last_mut() {
            Some((_, parent)) => parent.push_child(done),
            None => outline.push_child(done),
        }
    }
    pdf.set_outline(outline);
    pdf.set_tag_tree(tags);
    pdf.set_metadata(Metadata::new().title(title.to_string()).language("en".into()));
    let bytes = pdf.finish().map_err(|e| format!("The PDF could not be made: {e:?}"))?;
    match attach {
        Some(nb) => nb_core::attachments::attach(&bytes, nb),
        None => Ok(bytes),
    }
}

/// A graph, as lines and text (sharp at any size, not a picture made of dots).
fn draw_graph(surface: &mut krilla::surface::Surface, r: Rect, inks: &[Ink], face: &Face) {
    let paint = |c: &Color32| krilla::paint::Paint::from(krilla::color::rgb::Color::new(c.r(), c.g(), c.b()));
    let line = |c: &Color32, width: f32, dash: Option<StrokeDash>| Some(Stroke { paint: paint(c), width, dash, line_join: LineJoin::Round, ..Default::default() });
    let polygon = |points: &[Pos2], close: bool| {
        let mut pb = PathBuilder::new();
        for (k, p) in points.iter().enumerate() {
            if k == 0 { pb.move_to(p.x, p.y) } else { pb.line_to(p.x, p.y) }
        }
        if close {
            pb.close();
        }
        pb.finish()
    };
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let Some(edge) = polygon(&corners, true) else { return };
    surface.push_clip_path(&edge, &FillRule::NonZero);
    for ink in inks {
        let (fill, stroke, path) = match ink {
            Ink::Ground(c) => (Some(Fill { paint: paint(c), ..Default::default() }), None, polygon(&corners, true)),
            // (twice as wide, as the half outside the picture is cut off)
            Ink::Border(c) => (None, line(c, 2.0, None), polygon(&corners, true)),
            Ink::Line { points, width, colour, dashed } => {
                let dash = dashed.then(|| StrokeDash { array: vec![6.0, 5.0], offset: 0.0 });
                (None, line(colour, *width, dash), polygon(points, false))
            }
            Ink::Dot { at, size, fill, edge } => {
                // (a circle: a polygon of 32 corners is round at this size)
                let round: Vec<Pos2> = (0..32).map(|k| *at + *size * Vec2::angled(k as f32 * std::f32::consts::TAU / 32.0)).collect();
                (Some(Fill { paint: paint(fill), ..Default::default() }), line(edge, 2.0, None), polygon(&round, true))
            }
            Ink::Area { corners, colour } => (Some(Fill { paint: paint(colour), ..Default::default() }), None, polygon(corners, true)),
            Ink::Words { at, text, size, colour, behind } => {
                let w = face.width(text, *size);
                surface.set_stroke(None);
                if let Some(c) = behind {
                    let r = Rect::from_center_size(*at, vec2(w + 2.0, size * 1.1));
                    surface.set_fill(Some(Fill { paint: paint(c), ..Default::default() }));
                    if let Some(path) = polygon(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], true) {
                        surface.draw_path(&path);
                    }
                }
                surface.set_fill(Some(Fill { paint: paint(colour), ..Default::default() }));
                surface.draw_text(Point::from_xy(at.x - w / 2.0, at.y + size * 0.35), face.font.clone(), *size, text, false, TextDirection::Auto);
                continue;
            }
            Ink::Number { at, text, left, colour } => {
                let w = face.width(text, NUMBER);
                let (x, y) = if *left { (at.x - w, at.y + NUMBER * 0.35) } else { (at.x - w / 2.0, at.y + NUMBER * 1.05) };
                surface.set_stroke(None);
                surface.set_fill(Some(Fill { paint: paint(colour), ..Default::default() }));
                surface.draw_text(Point::from_xy(x, y), face.font.clone(), NUMBER, text, false, TextDirection::Auto);
                continue;
            }
        };
        surface.set_fill(fill);
        surface.set_stroke(stroke);
        if let Some(path) = path {
            surface.draw_path(&path);
        }
    }
    surface.set_stroke(None);
    surface.set_fill(None);
    surface.pop();
}

/// Graphs as PNG pictures, for Word: each is drawn as in a PDF, on a page of its own size, and
/// PDFium (which opens PDFs here) turns that page into dots, three for each point (216 an inch).
pub struct GraphPng(Face);
impl GraphPng {
    pub fn new() -> Option<GraphPng> {
        Face::load("segoeui.ttf", 0).map(GraphPng)
    }
    pub fn make(&self, pic: &Drawing) -> Result<Vec<u8>, String> {
        let mut pdf = Pdf::new();
        let r = Rect::from_min_size(pos2(0.0, 0.0), PICTURE);
        let mut page = pdf.start_page_with(PageSettings::from_wh(PICTURE.x, PICTURE.y).ok_or("no page")?);
        let mut surface = page.surface();
        draw_graph(&mut surface, r, &pic.inks(r, false), &self.0);
        surface.finish();
        page.finish();
        let bytes = pdf.finish().map_err(|e| format!("{e:?}"))?;
        nb_core::pdf::first_page_png(&bytes, PICTURE.x as i32 * 3)
    }
}

fn line_path(surface: &mut krilla::surface::Surface, a: (f32, f32), b: (f32, f32), width: f32) {
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.line_to(b.0, b.1);
    if let Some(path) = pb.finish() {
        surface.set_fill(None);
        surface.set_stroke(Some(Stroke { width, ..Default::default() }));
        surface.draw_path(&path);
        surface.set_stroke(None);
    }
}

fn draw_math(surface: &mut krilla::surface::Surface, b: &MBox, x: f32, y: f32, face: &Face) {
    for op in &b.ops {
        match op {
            Op::Text { x: ox, y: oy, size, text } => {
                surface.set_fill(Some(Fill::default()));
                surface.draw_text(Point::from_xy(x + ox, y + oy), face.font.clone(), *size, text, false, TextDirection::Auto);
            }
            Op::Line { a, b: e, width } => line_path(surface, (x + a.0, y + a.1), (x + e.0, y + e.1), width.max(0.4)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tagged_pdf_with_its_notebook_inside() {
        let doc = Document::from_html(
            r#"<h1>Limits</h1><p>We know <b>this</b>: <span class="eq" contenteditable="false" data-latex="x^{2}"></span></p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="\frac{1}{x}" data-display="true"></span></p><ul><li>one</li><li>two</li></ul><table><tr><th scope="col">x</th><th scope="col">y</th></tr><tr><td>1</td><td>2</td></tr></table><h2>More</h2>"#,
        );
        let words = |latex: &str, _: bool| format!("Equation: {}", latex_to_plain(latex));
        let nb = r#"{"format":"math-notebook","version":1,"name":"T","html":"<p>x</p>"}"#;
        let pdf = make_pdf(&doc, &[], "Limits", &words, Some(nb)).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/StructTreeRoot"), "tagged");
        assert!(text.contains("/Outlines"), "headings as bookmarks");
        // the notebook comes back out of the PDF
        assert_eq!(nb_core::attachments::read(&pdf).unwrap().as_deref(), Some(nb));
    }
}
