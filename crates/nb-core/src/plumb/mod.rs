//! A PDF page's characters, lines, rectangles, curves and images exactly as the Python library
//! pdfplumber 0.11.9 (on pdfminer.six 20251230) gives them, because the page reader's rules were
//! made on pdfplumber's output: same text (including
//! "(cid:N)" for symbols a font gives no Unicode), same boxes, in pdfplumber's coordinates
//! (top and bottom measured down from the top of the page).
//! Test: compare/test_plumb.py, every page of the course PDFs against pdfplumber itself.
mod cmap;
pub mod fonts;
mod interp;
pub mod obj;
pub mod ps;
mod tables;
pub mod words;

use interp::{Interp, M, apply_rect};
pub use interp::{Color, Dash};
use lopdf::Object;
use obj::{Pdf, num_of};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Char {
    pub text: String,
    pub fontname: String,
    pub size: f64,
    pub adv: f64,
    pub upright: bool,
    pub matrix: M,
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub top: f64,
    pub bottom: f64,
    pub stroking_color: Color,
    pub non_stroking_color: Color,
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub top: f64,
    pub bottom: f64,
    pub linewidth: f64,
    pub stroke: bool,
    pub fill: bool,
    pub stroking_color: Color,
    pub non_stroking_color: Color,
    pub dash: Dash,
    /// The points in pdfplumber's coordinates (x, distance from the top).
    pub pts: Vec<(f64, f64)>,
    /// The same with its bends followed, empty when it has none: pdfplumber keeps only the ends of
    /// a bend, which makes a drawn circle four points.
    pub path: Vec<(f64, f64)>,
    /// The box (x0, top, x1, bottom) outside which the PDF hides it.
    pub clip: Option<[f64; 4]>,
}

#[derive(Clone, Debug)]
pub struct Image {
    pub name: String,
    pub x0: f64,
    pub x1: f64,
    pub top: f64,
    pub bottom: f64,
    pub srcsize: (f64, f64),
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub width: f64,
    pub height: f64,
    /// pdfplumber's page.bbox (its media box, measured from the top).
    pub bbox: [f64; 4],
    pub chars: Vec<Char>,
    pub lines: Vec<Shape>,
    pub rects: Vec<Shape>,
    pub curves: Vec<Shape>,
    pub images: Vec<Image>,
}

pub struct Document {
    pdf: Pdf,
    pages: Vec<lopdf::ObjectId>,
    fonts: HashMap<lopdf::ObjectId, std::rc::Rc<fonts::Font>>,
}

impl Document {
    pub fn load(bytes: &[u8]) -> Result<Document, String> {
        let pdf = Pdf::load(bytes)?;
        let pages = pdf.doc.get_pages().into_values().collect();
        Ok(Document { pdf, pages, fonts: HashMap::new() })
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    fn rect_of(&self, o: Option<&Object>) -> Option<(f64, f64, f64, f64)> {
        let a = self.pdf.array(o?)?;
        let v: Vec<f64> = a.iter().filter_map(|x| num_of(self.pdf.resolve(x))).collect();
        (v.len() == 4).then(|| (v[0], v[1], v[2], v[3]))
    }

    /// pdfplumber's page.height for page `index`, without reading the page's contents.
    pub fn page_height(&self, index: usize) -> Result<f64, String> {
        let id = *self.pages.get(index).ok_or("No such page.")?;
        let page = self.pdf.doc.get_dictionary(id).map_err(|e| e.to_string())?;
        let (x0, y0, x1, y1) = self.rect_of(self.pdf.inherited(page, b"MediaBox")).unwrap_or((0.0, 0.0, 612.0, 792.0));
        let rotate = self.pdf.inherited(page, b"Rotate").and_then(num_of).map(|r| r as i64).unwrap_or(0).rem_euclid(360);
        let (nx0, nx1) = (x0.min(x1), x0.max(x1));
        let (ny0, ny1) = (y0.min(y1), y0.max(y1));
        let raw = if rotate == 90 || rotate == 270 { (ny0, nx0, ny1, nx1) } else { (nx0, ny0, nx1, ny1) };
        let mb_height = raw.3 - raw.1;
        Ok((mb_height - raw.1) - (mb_height - raw.3))
    }

    /// pdfplumber's initial_doctop for page `index` of a PDF opened whole: the heights of the
    /// pages before it, added in order.
    pub fn initial_doctop(&self, index: usize) -> Result<f64, String> {
        let mut doctop = 0.0;
        for i in 0..index {
            doctop += self.page_height(i)?;
        }
        Ok(doctop)
    }

    /// Page `index` (0-based), as pdfplumber's page.chars, .lines, .rects, .curves, .images.
    pub fn page(&mut self, index: usize) -> Result<Page, String> {
        let id = *self.pages.get(index).ok_or("No such page.")?;
        let page = self.pdf.doc.get_dictionary(id).map_err(|e| e.to_string())?.clone();
        let mediabox = self.rect_of(self.pdf.inherited(&page, b"MediaBox")).unwrap_or((0.0, 0.0, 612.0, 792.0));
        let rotate = self.pdf.inherited(&page, b"Rotate").and_then(num_of).map(|r| r as i64).unwrap_or(0).rem_euclid(360);
        let resources = self.pdf.inherited(&page, b"Resources").and_then(|r| match r {
            Object::Dictionary(d) => Some(d.clone()),
            _ => None,
        });
        // The page's content streams.
        let contents: Vec<Object> = match page.get(b"Contents").ok() {
            Some(Object::Reference(r)) => match self.pdf.doc.get_object(*r) {
                Ok(Object::Array(a)) => a.clone(),
                _ => vec![Object::Reference(*r)],
            },
            Some(Object::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        // pdfminer's starting matrix for the page's rotation.
        let (x0, y0, x1, y1) = mediabox;
        let ctm: M = match rotate {
            90 => [0.0, -1.0, 1.0, 0.0, -y0, x1],
            180 => [-1.0, 0.0, 0.0, -1.0, x1, y1],
            270 => [0.0, 1.0, -1.0, 0.0, y1, -x0],
            _ => [1.0, 0.0, 0.0, 1.0, -x0, -y0],
        };
        let out = {
            let mut it = Interp::new(&self.pdf, &mut self.fonts);
            it.render(resources.as_ref(), &contents, ctm);
            it.out
        };
        // pdfplumber's page box: normalised, turned for 90 and 270, measured from the top.
        let (nx0, nx1) = (x0.min(x1), x0.max(x1));
        let (ny0, ny1) = (y0.min(y1), y0.max(y1));
        let raw = if rotate == 90 || rotate == 270 { (ny0, nx0, ny1, nx1) } else { (nx0, ny0, nx1, ny1) };
        let mb_height = raw.3 - raw.1;
        let mb = (raw.0, mb_height - raw.3, raw.2, mb_height - raw.1);
        let (width, height) = (mb.2 - mb.0, mb.3 - mb.1);
        let _ = apply_rect;
        let (mb_x0, mb_top) = (mb.0, mb.1);
        let top_of = |y1: f64| (height - y1) + mb_top;
        let xs = |x: f64| if mb_x0 != 0.0 { x + mb_x0 } else { x };
        let coord = |(x, y): (f64, f64)| (mb.0 + x, mb.1 + height - y);
        let mut p = Page { width, height, bbox: [mb.0, mb.1, mb.2, mb.3], ..Default::default() };
        for c in out.chars {
            let (cx0, cy0, cx1, cy1) = c.bbox;
            p.chars.push(Char {
                text: c.text, fontname: c.fontname, size: c.size, adv: c.adv, upright: c.upright, matrix: c.matrix,
                x0: xs(cx0), x1: xs(cx1), y0: cy0, y1: cy1, top: top_of(cy1), bottom: top_of(cy0),
                stroking_color: c.scolor, non_stroking_color: c.ncolor,
            });
        }
        for s in out.shapes {
            let (sx0, sy0, sx1, sy1) = s.bbox;
            let shape = Shape {
                x0: xs(sx0), x1: xs(sx1), y0: sy0, y1: sy1, top: top_of(sy1), bottom: top_of(sy0),
                linewidth: s.linewidth, stroke: s.stroke, fill: s.fill, pts: s.pts.into_iter().map(coord).collect(), path: s.path.into_iter().map(coord).collect(),
                clip: s.clip.map(|(x0, y0, x1, y1)| { let (a, b) = (coord((x0, y1)), coord((x1, y0))); [a.0, a.1, b.0, b.1] }),
                stroking_color: s.scolor, non_stroking_color: s.ncolor, dash: s.dash,
            };
            match s.kind {
                "line" => p.lines.push(shape),
                "rect" => p.rects.push(shape),
                _ => p.curves.push(shape),
            }
        }
        for im in out.images {
            let (ix0, iy0, ix1, iy1) = im.bbox;
            p.images.push(Image { name: im.name, x0: xs(ix0), x1: xs(ix1), top: top_of(iy1), bottom: top_of(iy0), srcsize: im.srcsize });
        }
        Ok(p)
    }
}

impl Page {
    /// The page as JSON with pdfplumber's attribute names (for the comparison test).
    pub fn to_json(&self) -> Value {
        let shape = |s: &Shape| json!({"x0": s.x0, "x1": s.x1, "top": s.top, "bottom": s.bottom, "y0": s.y0, "y1": s.y1,
            "linewidth": s.linewidth, "stroke": s.stroke, "fill": s.fill, "pts": s.pts.iter().map(|p| [p.0, p.1]).collect::<Vec<_>>(),
            "stroking_color": s.stroking_color.to_json(), "non_stroking_color": s.non_stroking_color.to_json(),
            "dash": s.dash.as_ref().map(|(a, ph)| json!([a, ph]))});
        json!({
            "width": self.width, "height": self.height,
            "chars": self.chars.iter().map(|c| json!({"text": c.text, "fontname": c.fontname, "size": c.size, "adv": c.adv,
                "upright": c.upright, "matrix": c.matrix, "x0": c.x0, "x1": c.x1, "y0": c.y0, "y1": c.y1, "top": c.top, "bottom": c.bottom,
                "stroking_color": c.stroking_color.as_tuple_json(), "non_stroking_color": c.non_stroking_color.as_tuple_json()})).collect::<Vec<_>>(),
            "lines": self.lines.iter().map(shape).collect::<Vec<_>>(),
            "rects": self.rects.iter().map(shape).collect::<Vec<_>>(),
            "curves": self.curves.iter().map(shape).collect::<Vec<_>>(),
            "images": self.images.iter().map(|i| json!({"name": i.name, "x0": i.x0, "x1": i.x1, "top": i.top, "bottom": i.bottom, "srcsize": [i.srcsize.0, i.srcsize.1]})).collect::<Vec<_>>(),
        })
    }
}
