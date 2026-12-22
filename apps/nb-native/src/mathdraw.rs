//! Equations drawn typeset, for sighted helpers: a small MathML layout (fractions, powers and
//! subscripts, roots, limits and sums, brackets that grow, tables), painted with egui in the
//! Cambria Math font. NVDA never sees this drawing: it reads the equation's words.
//!
//! Layout works in "em" (1.0 = the font size); a box has a width, a height above the baseline
//! (ascent) and a depth below it (descent).

use crate::html::{self, Element, HNode};
use eframe::egui::{self, Color32, FontFamily, FontId, Pos2, Stroke, Vec2};

#[derive(Clone, Debug)]
pub enum Op {
    Text { x: f32, y: f32, size: f32, text: String },
    Line { a: (f32, f32), b: (f32, f32), width: f32 },
}

/// A laid-out piece: ops are relative to its own origin (left end of the baseline).
#[derive(Clone, Debug, Default)]
pub struct MBox {
    pub w: f32,
    pub asc: f32,
    pub desc: f32,
    pub ops: Vec<Op>,
}

impl MBox {
    fn shifted(mut self, dx: f32, dy: f32) -> Vec<Op> {
        for op in &mut self.ops {
            match op {
                Op::Text { x, y, .. } => {
                    *x += dx;
                    *y += dy;
                }
                Op::Line { a, b, .. } => {
                    a.0 += dx;
                    a.1 += dy;
                    b.0 += dx;
                    b.1 += dy;
                }
            }
        }
        self.ops
    }
}

/// Measures text in the maths font: (width, ascent, descent) in em for size 1.
pub trait Measure {
    fn text(&self, s: &str) -> (f32, f32, f32);
}

pub struct EguiMeasure<'a>(pub &'a egui::Context);
impl Measure for EguiMeasure<'_> {
    fn text(&self, s: &str) -> (f32, f32, f32) {
        let size = 40.0;
        let g = self.0.fonts_mut(|f| f.layout_no_wrap(s.to_string(), FontId::new(size, FontFamily::Name("maths".into())), Color32::WHITE));
        let w = g.size().x / size;
        // the font's own line: about 0.75 above the baseline and 0.25 below
        (w, 0.72, 0.22)
    }
}

/// a-z, A-Z as maths italic letters (as a printed equation shows a single letter).
fn italic(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'h' => 'ℎ',
            'a'..='z' => char::from_u32(0x1D44E + (c as u32 - 'a' as u32)).unwrap_or(c),
            'A'..='Z' => char::from_u32(0x1D434 + (c as u32 - 'A' as u32)).unwrap_or(c),
            c => c,
        })
        .collect()
}

fn elements(e: &Element) -> Vec<&Element> {
    let mut out = Vec::new();
    for c in &e.children {
        if let HNode::Element(c) = c {
            match c.tag.as_str() {
                "semantics" => {
                    if let Some(HNode::Element(f)) = c.children.iter().find(|x| matches!(x, HNode::Element(_))) {
                        out.push(f);
                    }
                }
                "annotation" | "annotation-xml" | "none" | "mprescripts" => {}
                _ => out.push(c),
            }
        }
    }
    out
}

const RELATIONS: &[&str] = &[
    "=", "<", ">", "≤", "≥", "≠", "≈", "≡", "→", "⇒", "⇔", "∈", "∼", "↦", "↔", "∉", "⊂", "⊆", "⊈", "⊃", "⊇", "∤", "≅",
];
const BINARY: &[&str] = &["+", "−", "-", "±", "∓", "×", "⋅", "·", "÷", "∘", "∧", "∨", "⊕", "∪", "∩", "∖"];
const LARGE: &[&str] = &["∫", "∬", "∭", "∮", "∑", "∏"];

struct Layout<'a> {
    m: &'a dyn Measure,
}

impl Layout<'_> {
    fn text(&self, s: &str, size: f32) -> MBox {
        if s.is_empty() {
            return MBox::default();
        }
        let (w, a, d) = self.m.text(s);
        MBox { w: w * size, asc: a * size, desc: d * size, ops: vec![Op::Text { x: 0.0, y: 0.0, size, text: s.into() }] }
    }

    fn row(&self, items: Vec<MBox>) -> MBox {
        let mut out = MBox::default();
        for b in items {
            let x = out.w;
            out.w += b.w;
            out.asc = out.asc.max(b.asc);
            out.desc = out.desc.max(b.desc);
            out.ops.extend(b.shifted(x, 0.0));
        }
        out
    }

    fn padded(&self, b: MBox, left: f32, right: f32) -> MBox {
        let w = b.w + left + right;
        let (asc, desc) = (b.asc, b.desc);
        MBox { w, asc, desc, ops: b.shifted(left, 0.0) }
    }

    /// A line over a piece (the complement of a set) or under it (a line to write an answer on).
    fn barred(&self, mut b: MBox, over: bool, size: f32) -> MBox {
        let (gap, width) = (0.08 * size, 0.05 * size);
        let y = if over { -(b.asc + gap) } else { b.desc + gap };
        b.ops.push(Op::Line { a: (0.0, y), b: (b.w, y), width });
        let side = if over { &mut b.asc } else { &mut b.desc };
        *side += gap + width;
        b
    }

    fn token(&self, e: &Element, size: f32) -> MBox {
        // (without what is not drawn: "f applied to", and "show this as text, not as a picture")
        let t: String = e.text_content().chars().filter(|c| !matches!(c, '\u{2061}'..='\u{2064}' | '\u{200b}' | '\u{fe00}'..='\u{fe0f}')).collect();
        match e.tag.as_str() {
            "mi" => {
                let one = t.chars().count() == 1 && e.attr("mathvariant") != Some("normal");
                self.text(&if one { italic(&t) } else { t }, size)
            }
            "mo" => {
                let s = t.trim();
                if LARGE.contains(&s) {
                    return self.text(s, size * 1.6);
                }
                let b = self.text(if s == "-" { "−" } else { s }, size);
                let room = |side: &str| e.attr(side).and_then(|w| w.trim_end_matches("em").parse::<f32>().ok()).unwrap_or(0.0) * size;
                if e.attr("lspace").is_some() || e.has_class("tml-prime") {
                    return self.padded(b, room("lspace"), room("rspace"));
                }
                // (a struck sign can be the sign and a stroke: "not a subset of")
                if RELATIONS.contains(&s.trim_end_matches('\u{338}')) {
                    self.padded(b, 0.28 * size, 0.28 * size)
                } else if BINARY.contains(&s) {
                    self.padded(b, 0.22 * size, 0.22 * size)
                } else if s == "," {
                    self.padded(b, 0.0, 0.17 * size)
                } else {
                    b
                }
            }
            _ => self.text(&t.replace('\u{a0}', " "), size),
        }
    }

    /// A bracket drawn as tall as `h` (ascent + descent around the maths axis).
    fn bracket(&self, ch: &str, asc: f32, desc: f32, size: f32) -> MBox {
        let h = asc + desc;
        if h <= 1.05 * size {
            return self.text(ch, size);
        }
        // a taller bracket: the same glyph at a larger size, its middle on the content's middle
        let k = h / (0.94 * size);
        let b = self.text(ch, size * k);
        let mid_content = (asc - desc) / 2.0;
        let mid_glyph = (b.asc - b.desc) / 2.0;
        let dy = mid_glyph - mid_content;
        let w = b.w;
        MBox { w, asc, desc, ops: b.shifted(0.0, dy) }
    }

    fn node(&self, e: &Element, size: f32) -> MBox {
        let kids = elements(e);
        match e.tag.as_str() {
            "mi" | "mn" | "mo" | "mtext" | "ms" => self.token(e, size),
            "mspace" => {
                let w = e.attr("width").and_then(|w| w.trim_end_matches("em").parse::<f32>().ok()).unwrap_or(0.0);
                MBox { w: w * size, ..Default::default() }
            }
            "mphantom" => {
                let b = self.row(kids.iter().map(|k| self.node(k, size)).collect());
                MBox { w: b.w, asc: b.asc, desc: b.desc, ops: vec![] }
            }
            "mfrac" => {
                let s = size * if size > 0.9 { 0.9 } else { 0.8 };
                let num = self.node(kids.first().copied().unwrap_or(e), s);
                let den = kids.get(1).map(|k| self.node(k, s)).unwrap_or_default();
                let w = num.w.max(den.w) + 0.2 * size;
                let axis = 0.27 * size;
                let gap = 0.12 * size;
                let no_bar = e.attr("linethickness").is_some_and(|t| t.starts_with('0'));
                let mut ops = Vec::new();
                let (nw, na, nd) = (num.w, num.asc, num.desc);
                let (dw, da) = (den.w, den.asc);
                let dd = den.desc;
                ops.extend(num.shifted((w - nw) / 2.0, -(axis + gap + nd)));
                ops.extend(den.shifted((w - dw) / 2.0, -(axis - gap - da)));
                if !no_bar {
                    ops.push(Op::Line { a: (0.05 * size, -axis), b: (w - 0.05 * size, -axis), width: 0.05 * size });
                }
                MBox { w: w + 0.1 * size, asc: axis + gap + nd + na, desc: (gap + da + dd - axis).max(0.0), ops }
            }
            "msup" | "msub" | "msubsup" => {
                let base = self.node(kids.first().copied().unwrap_or(e), size);
                let s = size * 0.7;
                let large = kids.first().is_some_and(|k| k.tag == "mo" && LARGE.contains(&k.text_content().trim()));
                let (mut sup, mut sub) = (None, None);
                match e.tag.as_str() {
                    "msup" => sup = kids.get(1).map(|k| self.node(k, s)),
                    "msub" => sub = kids.get(1).map(|k| self.node(k, s)),
                    _ => {
                        sub = kids.get(1).map(|k| self.node(k, s));
                        sup = kids.get(2).map(|k| self.node(k, s));
                    }
                }
                let primes = e.tag == "msup" && kids.get(1).is_some_and(|k| k.text_content().chars().all(|c| "′″‴'".contains(c)));
                // a slanted letter leans right: its power sits a little in (italic correction)
                let x = base.w + if large { 0.05 * size } else { -0.06 * size };
                let (ba, bd) = (base.asc, base.desc);
                let mut out = MBox { w: base.w, asc: base.asc, desc: base.desc, ops: base.shifted(0.0, 0.0) };
                let mut right = x;
                if let Some(p) = sup {
                    let rise = if primes { 0.18 * size } else { (ba - 0.38 * size).max(0.3 * size) };
                    out.asc = out.asc.max(rise + p.asc);
                    right = right.max(x + p.w);
                    out.ops.extend(p.shifted(x, -rise));
                }
                if let Some(b) = sub {
                    let drop = (bd + 0.05 * size).max(0.2 * size) + if large { 0.25 * size } else { 0.0 };
                    out.desc = out.desc.max(drop + b.desc);
                    let sx = if large { x - 0.2 * size } else { x };
                    right = right.max(sx + b.w);
                    out.ops.extend(b.shifted(sx, drop));
                }
                out.w = right + 0.04 * size;
                out
            }
            "menclose" if matches!(e.attr("notation"), Some("top" | "bottom")) => {
                let inside = self.row(kids.iter().map(|k| self.node(k, size)).collect());
                self.barred(inside, e.attr("notation") == Some("top"), size)
            }
            "mover" if kids.len() == 2 && matches!(kids[1].text_content().trim(), "‾" | "¯") => self.barred(self.node(kids[0], size), true, size),
            "munder" | "mover" | "munderover" => {
                let base = self.node(kids.first().copied().unwrap_or(e), size);
                let s = size * 0.7;
                let (under, over) = match e.tag.as_str() {
                    "munder" => (kids.get(1).map(|k| self.node(k, s)), None),
                    "mover" => (None, kids.get(1).map(|k| self.node(k, s))),
                    _ => (kids.get(1).map(|k| self.node(k, s)), kids.get(2).map(|k| self.node(k, s))),
                };
                let w = [Some(base.w), under.as_ref().map(|u| u.w), over.as_ref().map(|o| o.w)].into_iter().flatten().fold(0f32, f32::max);
                let (ba, bd, bw) = (base.asc, base.desc, base.w);
                let mut out = MBox { w, asc: ba, desc: bd, ops: base.shifted((w - bw) / 2.0, 0.0) };
                if let Some(u) = under {
                    let dy = bd + 0.08 * size + u.asc;
                    out.desc = dy + u.desc;
                    let uw = u.w;
                    out.ops.extend(u.shifted((w - uw) / 2.0, dy));
                }
                if let Some(o) = over {
                    let dy = ba + 0.06 * size + o.desc;
                    out.asc = dy + o.asc;
                    let ow = o.w;
                    out.ops.extend(o.shifted((w - ow) / 2.0, -dy));
                }
                out
            }
            "msqrt" | "mroot" => {
                let inner = if e.tag == "msqrt" { self.row(kids.iter().map(|k| self.node(k, size)).collect()) } else { kids.first().map(|k| self.node(k, size)).unwrap_or_default() };
                let pad = 0.1 * size;
                let (ia, id, iw) = (inner.asc + pad, inner.desc, inner.w);
                let lead = 0.55 * size;
                let mut ops = Vec::new();
                let lw = 0.05 * size;
                // the radical sign: a short rise, a long fall to the bottom, then up to the top bar
                ops.push(Op::Line { a: (0.0, -0.25 * size), b: (0.15 * size, -0.35 * size), width: lw });
                ops.push(Op::Line { a: (0.15 * size, -0.35 * size), b: (0.3 * size, id), width: lw * 1.6 });
                ops.push(Op::Line { a: (0.3 * size, id), b: (lead, -ia), width: lw });
                ops.push(Op::Line { a: (lead, -ia), b: (lead + iw + pad, -ia), width: lw });
                ops.extend(inner.shifted(lead + pad / 2.0, 0.0));
                let mut out = MBox { w: lead + iw + pad * 1.5, asc: ia + lw, desc: id, ops };
                if e.tag == "mroot"
                    && let Some(ix) = kids.get(1)
                {
                    let i = self.node(ix, size * 0.55);
                    let iw2 = i.w;
                    out.ops.extend(i.shifted((0.3 * size - iw2).max(0.0), -0.45 * size));
                }
                out
            }
            "mtable" => {
                let rows: Vec<Vec<MBox>> = kids
                    .iter()
                    .filter(|r| r.tag == "mtr" || r.tag == "mlabeledtr")
                    .map(|r| elements(r).into_iter().filter(|c| c.tag == "mtd").map(|c| self.row(elements(c).iter().map(|k| self.node(k, size)).collect())).collect())
                    .collect();
                let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
                let widths: Vec<f32> = (0..cols).map(|k| rows.iter().filter_map(|r| r.get(k)).map(|b| b.w).fold(0.0, f32::max)).collect();
                let mut y = 0.0f32;
                let mut ops = Vec::new();
                let mut heights = Vec::new();
                for r in rows {
                    let asc = r.iter().map(|b| b.asc).fold(0.6 * size, f32::max);
                    let desc = r.iter().map(|b| b.desc).fold(0.2 * size, f32::max);
                    y += asc;
                    let mut x = 0.0;
                    for (k, b) in r.into_iter().enumerate() {
                        ops.extend(b.shifted(x, y));
                        x += widths[k] + 0.8 * size;
                    }
                    y += desc + 0.15 * size;
                    heights.push(asc + desc);
                }
                let total = y;
                let w: f32 = widths.iter().sum::<f32>() + 0.8 * size * (cols.saturating_sub(1)) as f32;
                // centred on the maths axis
                let axis = 0.27 * size;
                let top = total / 2.0 + axis;
                let b = MBox { w, asc: 0.0, desc: 0.0, ops };
                MBox { w, asc: top, desc: total - top, ops: b.shifted(0.0, -top) }
            }
            _ => {
                // a row; brackets with fence="true" and stretchy grow with what they hold
                let mut boxes: Vec<(MBox, Option<String>)> = Vec::new();
                for k in &kids {
                    let fence = k.tag == "mo" && k.attr("fence") == Some("true") && k.attr("stretchy") != Some("false");
                    if fence {
                        boxes.push((MBox::default(), Some(k.text_content().trim().to_string())));
                    } else {
                        boxes.push((self.node(k, size), None));
                    }
                }
                let asc = boxes.iter().filter(|b| b.1.is_none()).map(|b| b.0.asc).fold(0.7 * size, f32::max);
                let desc = boxes.iter().filter(|b| b.1.is_none()).map(|b| b.0.desc).fold(0.2 * size, f32::max);
                let items = boxes.into_iter().map(|(b, f)| match f {
                    Some(ch) => self.bracket(&ch, asc, desc, size),
                    None => b,
                });
                self.row(items.collect())
            }
        }
    }
}

/// Lay out a MathML string at a font size in points.
pub fn layout(mathml: &str, size: f32, m: &dyn Measure) -> Option<MBox> {
    fn find(n: &[HNode]) -> Option<&Element> {
        n.iter().find_map(|x| match x {
            HNode::Element(e) if e.tag == "math" => Some(e),
            HNode::Element(e) => find(&e.children),
            _ => None,
        })
    }
    let tree = html::parse(mathml);
    let math = find(&tree)?;
    let l = Layout { m };
    Some(l.node(math, size))
}

/// Paint a laid-out equation with its baseline's left end at `origin`.
pub fn paint(p: &egui::Painter, b: &MBox, origin: Pos2, color: Color32) {
    for op in &b.ops {
        match op {
            Op::Text { x, y, size, text } => {
                if !(*size >= 1.0) {
                    continue; // too small to draw (and a size of 0 would stop egui)
                }
                // egui places text by its top; the baseline is about 0.8 of a line down
                let top = origin + Vec2::new(*x, *y - size * 0.80);
                p.text(top, egui::Align2::LEFT_TOP, text, FontId::new(*size, FontFamily::Name("maths".into())), color);
            }
            Op::Line { a, b: e, width } => {
                p.line_segment([origin + Vec2::new(a.0, a.1), origin + Vec2::new(e.0, e.1)], Stroke::new(width.max(1.0), color));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character 0.5 em wide: enough to check the shapes.
    struct Fixed;
    impl Measure for Fixed {
        fn text(&self, s: &str) -> (f32, f32, f32) {
            (0.5 * s.chars().count() as f32, 0.72, 0.22)
        }
    }

    fn mathml(latex: &str) -> String {
        nb_core::tex::latex_to_mathml(latex, true).unwrap()
    }

    #[test]
    fn a_fraction_stacks_and_is_taller_than_a_line() {
        let f = layout(&mathml("\\frac{1}{x^{2}}"), 20.0, &Fixed).unwrap();
        let line = layout(&mathml("x"), 20.0, &Fixed).unwrap();
        assert!(f.asc > line.asc && f.desc > line.desc, "{f:?}");
        // a bar across, the 1 above it and the x below
        let bar = f.ops.iter().find_map(|o| if let Op::Line { a, .. } = o { Some(a.1) } else { None }).unwrap();
        let one = f.ops.iter().find_map(|o| if let Op::Text { y, text, .. } = o { (text == "1").then_some(*y) } else { None }).unwrap();
        let x = f.ops.iter().find_map(|o| if let Op::Text { y, text, .. } = o { (text == "𝑥").then_some(*y) } else { None }).unwrap();
        assert!(one < bar && bar < x, "1 at {one}, bar at {bar}, x at {x}");
    }

    #[test]
    fn a_power_is_raised_and_smaller() {
        let b = layout(&mathml("x^{2}"), 20.0, &Fixed).unwrap();
        let two = b.ops.iter().find_map(|o| if let Op::Text { y, size, text, .. } = o { (text == "2").then_some((*y, *size)) } else { None }).unwrap();
        assert!(two.0 < 0.0 && two.1 < 20.0, "{two:?}");
    }

    /// The level lines of an equation: from, to, and how high (below the baseline is negative).
    fn level_lines(latex: &str) -> (Vec<(f32, f32, f32)>, f32) {
        let b = layout(&mathml(latex), 1.0, &Fixed).unwrap();
        (b.ops.iter().filter_map(|o| if let Op::Line { a, b, .. } = o { (a.1 == b.1).then_some((a.0, b.0, -a.1)) } else { None }).collect(), b.w)
    }

    /// Without its bar the complement of A union B is printed as A union B.
    #[test]
    fn a_bar_covers_all_that_it_belongs_to() {
        for latex in ["\\overline{A \\cup B}", "\\overline{A}", "\\bar{A}", "\\underline{x + 1}", "\\underline{\\qquad}"] {
            let (lines, w) = level_lines(latex);
            assert_eq!(lines.len(), 1, "{latex}: {lines:?}");
            let (from, to, height) = lines[0];
            assert!(from <= 0.05 && to >= w - 0.05 && w > 0.4, "{latex}: {lines:?} of {w}");
            // just above the letters, or just below the baseline
            if latex.contains("under") { assert!((-0.5..0.0).contains(&height), "{latex}: {height}") } else { assert!((0.7..0.95).contains(&height), "{latex}: {height}") }
        }
        // a bar over a bar is above it
        let (lines, _) = level_lines("\\overline{\\overline{A} \\cup B}");
        assert!(lines.len() == 2 && (lines[0].2 - lines[1].2).abs() > 0.05, "{lines:?}");
        assert_eq!(level_lines("x^{2} + 1").0, []);
    }

    /// 17 mod 5 was printed as 17mod5.
    #[test]
    fn signs_stand_apart_from_what_they_join() {
        // how much of the width is not taken up by characters
        let room = |latex: &str| {
            let b = layout(&mathml(latex), 1.0, &Fixed).unwrap();
            b.w - b.ops.iter().map(|o| if let Op::Text { text, .. } = o { Fixed.text(text).0 } else { 0.0 }).sum::<f32>()
        };
        for sign in nb_maths::signs::SIGNS {
            use nb_maths::signs::Kind;
            if matches!(sign.kind, Kind::Logic(_) | Kind::Relation | Kind::Set | Kind::Product) {
                let room = room(&format!("a {} b", sign.latex));
                assert!((0.4..0.6).contains(&room), "{}: {room}", sign.latex);
            }
        }
        // what stands around a factorial or a prime is not pushed away
        assert_eq!(room("n!"), 0.0);
        assert!(layout(&mathml("p \\oplus q"), 1.0, &Fixed).unwrap().ops.iter().all(|o| !matches!(o, Op::Text { text, .. } if text.contains('\u{fe0e}'))));
    }

    #[test]
    fn every_equation_of_the_old_tests_lays_out() {
        for l in ["f''(x) = \\frac{2}{(x - 1)^{3}}", "\\lim_{x \\to \\infty} \\frac{1}{x^{2}}", "\\int_{0}^{1} x^{2}\\,dx", "\\sqrt[3]{x}", "\\left| \\frac{x}{2} \\right|", "\\begin{cases} x & x > 0 \\\\ -x & x \\le 0 \\end{cases}"] {
            let b = layout(&mathml(l), 20.0, &Fixed).unwrap_or_else(|| panic!("{l}"));
            assert!(b.w > 0.0 && !b.ops.is_empty(), "{l}");
        }
    }
}
