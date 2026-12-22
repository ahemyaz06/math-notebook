//! The page interpreter (pdfminer pdfinterp.PDFPageInterpreter with converter.PDFLayoutAnalyzer):
//! runs the page's drawing commands and collects characters, lines, rectangles, curves and images
//! in PDF coordinates, exactly as pdfminer does.
use super::fonts::Font;
use super::obj::{Pdf, num_of};
use super::ps::{Obj, Stack, Step, Tok, tokenize};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub type M = [f64; 6];
pub const IDENTITY: M = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub fn mult(m1: &M, m0: &M) -> M {
    let [a1, b1, c1, d1, e1, f1] = *m1;
    let [a0, b0, c0, d0, e0, f0] = *m0;
    [a0 * a1 + c0 * b1, b0 * a1 + d0 * b1, a0 * c1 + c0 * d1, b0 * c1 + d0 * d1, a0 * e1 + c0 * f1 + e0, b0 * e1 + d0 * f1 + f0]
}
pub fn apply_pt(m: &M, (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}
pub fn apply_rect(m: &M, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
    let (l1, b1) = apply_pt(m, (x0, y0));
    let (r1, b2) = apply_pt(m, (x1, y0));
    let (r2, t1) = apply_pt(m, (x1, y1));
    let (l2, t2) = apply_pt(m, (x0, y1));
    // Python's min/max over (left1, left2, right1, right2) and (bottom1, bottom2, top1, top2)
    let mn = |v: [f64; 4]| v.iter().copied().fold(f64::INFINITY, |a, b| if b < a { b } else { a });
    let mx = |v: [f64; 4]| v.iter().copied().fold(f64::NEG_INFINITY, |a, b| if b > a { b } else { a });
    (mn([l1, l2, r1, r2]), mn([b1, b2, t1, t2]), mx([l1, l2, r1, r2]), mx([b1, b2, t1, t2]))
}
fn translate(m: &M, (x, y): (f64, f64)) -> M {
    [m[0], m[1], m[2], m[3], x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]]
}

/// A colour as pdfminer keeps it: a grey level, components (RGB or CMYK), a pattern's name,
/// or an uncolored pattern's base colour with its name. `Int` is pdfminer's starting value, the
/// whole number 0, which pdfplumber passes on as an int.
#[derive(Clone, Debug, PartialEq)]
pub enum Color {
    Int(i64),
    Gray(f64),
    Comps(Vec<f64>),
    Pattern(String),
    Uncolored(Box<Color>, String),
}

impl Color {
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Color::Int(i) => json!(i),
            Color::Gray(g) => json!(g),
            Color::Comps(c) => json!(c),
            Color::Pattern(n) => json!(n),
            Color::Uncolored(b, n) => json!([b.to_json(), n]),
        }
    }
    /// pdfplumber's chars: a colour that is not a tuple becomes a one-item tuple.
    pub fn as_tuple_json(&self) -> serde_json::Value {
        match self {
            Color::Comps(_) | Color::Uncolored(..) => self.to_json(),
            other => serde_json::Value::Array(vec![other.to_json()]),
        }
    }
}

/// A line dash pattern (`d`): the dash array and its phase, as given.
pub type Dash = Option<(Vec<f64>, f64)>;

pub struct RawChar {
    pub scolor: Color,
    pub ncolor: Color,
    pub text: String,
    pub fontname: String,
    pub matrix: M,
    pub adv: f64,
    pub upright: bool,
    pub bbox: (f64, f64, f64, f64),
    pub size: f64,
}
pub struct RawShape {
    pub kind: &'static str, // "line", "rect", "curve"
    pub pts: Vec<(f64, f64)>,
    /// The path with its bends followed, when it has bends (`pts` has only their ends).
    pub path: Vec<(f64, f64)>,
    /// The box outside which the PDF hides it.
    pub clip: Option<(f64, f64, f64, f64)>,
    pub bbox: (f64, f64, f64, f64),
    pub linewidth: f64,
    pub stroke: bool,
    pub fill: bool,
    pub scolor: Color,
    pub ncolor: Color,
    pub dash: Dash,
}
pub struct RawImage {
    pub name: String,
    pub bbox: (f64, f64, f64, f64),
    pub srcsize: (f64, f64),
}

#[derive(Default)]
pub struct Out {
    pub chars: Vec<RawChar>,
    pub shapes: Vec<RawShape>,
    pub images: Vec<RawImage>,
}

#[derive(Clone)]
struct TextState {
    font: Option<Rc<Font>>,
    fontsize: f64,
    charspace: f64,
    wordspace: f64,
    scaling: f64,
    leading: f64,
    rise: f64,
    matrix: M,
    linematrix: (f64, f64),
}
impl Default for TextState {
    fn default() -> Self {
        TextState { font: None, fontsize: 0.0, charspace: 0.0, wordspace: 0.0, scaling: 100.0, leading: 0.0, rise: 0.0, matrix: IDENTITY, linematrix: (0.0, 0.0) }
    }
}

#[derive(Clone)]
struct GState {
    linewidth: f64,
    ncs: Cs, // the fill colour space
    scs: Cs,
    scolor: Color,
    ncolor: Color,
    dash: Dash,
    /// The box around the clipping path: nothing is shown outside it.
    clip: Option<(f64, f64, f64, f64)>,
}

/// A colour space as pdfminer keeps it: whether it is the Pattern space, and its components.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cs {
    pattern: bool,
    n: usize,
}
const GRAY: Cs = Cs { pattern: false, n: 1 };

#[derive(Clone)]
enum Seg {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
    V(f64, f64, f64, f64),
    Y(f64, f64, f64, f64),
    H,
}
impl Seg {
    fn op(&self) -> char {
        match self { Seg::M(..) => 'm', Seg::L(..) => 'l', Seg::C(..) => 'c', Seg::V(..) => 'v', Seg::Y(..) => 'y', Seg::H => 'h' }
    }
    fn last(&self) -> Option<(f64, f64)> {
        match *self {
            Seg::M(x, y) | Seg::L(x, y) => Some((x, y)),
            Seg::C(_, _, _, _, x, y) | Seg::V(_, _, x, y) | Seg::Y(_, _, x, y) => Some((x, y)),
            Seg::H => None,
        }
    }
}

pub struct Interp<'a> {
    pdf: &'a Pdf,
    fonts: &'a mut HashMap<ObjectId, Rc<Font>>,
    pub out: Out,
    parents: HashSet<ObjectId>,
}

struct Frame {
    ctm: M,
    ts: TextState,
    gs: GState,
    gstack: Vec<(M, TextState, GState)>,
    path: Vec<Seg>,
    /// After W: the next painted path is the clip of what follows it.
    clips: bool,
    fontmap: HashMap<Vec<u8>, Rc<Font>>,
    xobjects: HashMap<Vec<u8>, Object>,
    csmap: HashMap<Vec<u8>, Cs>,
    resources: Option<Dictionary>,
    stack: Vec<Obj>,
}

fn predefined_cs(name: &[u8]) -> Option<Cs> {
    let n = match name {
        b"DeviceGray" | b"CalGray" | b"Separation" | b"Indexed" | b"Pattern" => 1,
        b"CalRGB" | b"Lab" | b"DeviceRGB" => 3,
        b"DeviceCMYK" => 4,
        _ => return None,
    };
    Some(Cs { pattern: name == b"Pattern", n })
}

impl<'a> Interp<'a> {
    pub fn new(pdf: &'a Pdf, fonts: &'a mut HashMap<ObjectId, Rc<Font>>) -> Self {
        Interp { pdf, fonts, out: Out::default(), parents: HashSet::new() }
    }

    fn init_resources(&mut self, resources: Option<&Dictionary>) -> (HashMap<Vec<u8>, Rc<Font>>, HashMap<Vec<u8>, Object>, HashMap<Vec<u8>, Cs>) {
        let mut fontmap = HashMap::new();
        let mut xobjects = HashMap::new();
        let mut csmap: HashMap<Vec<u8>, Cs> = [b"DeviceGray".as_slice(), b"CalRGB", b"CalGray", b"Lab", b"DeviceRGB", b"DeviceCMYK", b"Separation", b"Indexed", b"Pattern"]
            .iter().map(|n| (n.to_vec(), predefined_cs(n).unwrap())).collect();
        let Some(res) = resources else { return (fontmap, xobjects, csmap) };
        if let Some(fonts) = res.get(b"Font").ok().and_then(|f| self.pdf.dict(f)) {
            for (name, spec) in fonts.iter() {
                let font = match spec {
                    Object::Reference(id) => {
                        if let Some(f) = self.fonts.get(id) {
                            f.clone()
                        } else {
                            let f = Rc::new(self.pdf.dict(spec).map(|d| Font::load(self.pdf, d)).unwrap_or_else(Font::empty));
                            self.fonts.insert(*id, f.clone());
                            f
                        }
                    }
                    _ => Rc::new(self.pdf.dict(spec).map(|d| Font::load(self.pdf, d)).unwrap_or_else(Font::empty)),
                };
                fontmap.insert(name.clone(), font);
            }
        }
        if let Some(cs) = res.get(b"ColorSpace").ok().and_then(|f| self.pdf.dict(f)) {
            for (name, spec) in cs.iter() {
                let spec = self.pdf.resolve(spec);
                let n = match spec {
                    Object::Array(a) if !a.is_empty() => {
                        let kind = self.pdf.name(&a[0]).unwrap_or_default();
                        if kind == "ICCBased" && a.len() >= 2 {
                            self.pdf.dict(&a[1]).and_then(|d| d.get(b"N").ok()).and_then(|n| num_of(self.pdf.resolve(n))).map(|n| Cs { pattern: false, n: n as usize })
                        } else if kind == "DeviceN" && a.len() >= 2 {
                            self.pdf.array(&a[1]).map(|x| Cs { pattern: false, n: x.len() })
                        } else {
                            predefined_cs(kind.as_bytes())
                        }
                    }
                    Object::Name(n) => predefined_cs(n),
                    _ => None,
                };
                if let Some(n) = n {
                    csmap.insert(name.clone(), n);
                }
            }
        }
        if let Some(xo) = res.get(b"XObject").ok().and_then(|f| self.pdf.dict(f)) {
            for (name, o) in xo.iter() {
                xobjects.insert(name.clone(), o.clone());
            }
        }
        (fontmap, xobjects, csmap)
    }

    /// Runs content streams (render_contents) with these resources and starting matrix.
    pub fn render(&mut self, resources: Option<&Dictionary>, streams: &[Object], ctm: M) {
        self.render_inside(resources, streams, ctm, None);
    }

    fn render_inside(&mut self, resources: Option<&Dictionary>, streams: &[Object], ctm: M, clip: Option<(f64, f64, f64, f64)>) {
        let (fontmap, xobjects, csmap) = self.init_resources(resources);
        let mut f = Frame {
            ctm, ts: TextState::default(), gs: GState { linewidth: 0.0, ncs: GRAY, scs: GRAY, scolor: Color::Int(0), ncolor: Color::Int(0), dash: None, clip }, gstack: Vec::new(), path: Vec::new(), clips: false,
            fontmap, xobjects, csmap, resources: resources.cloned(), stack: Vec::new(),
        };
        // Circular references (a form that draws itself) are refused.
        let mut ids = Vec::new();
        let mut datas = Vec::new();
        for s in streams {
            if let Object::Reference(id) = s {
                if self.parents.contains(id) {
                    continue;
                }
                ids.push(*id);
            } else {
                continue; // pdfminer skips streams without an object id
            }
            if let Some(d) = self.pdf.stream_data(s) {
                datas.push(d);
            }
        }
        for id in &ids {
            self.parents.insert(*id);
        }
        let mut st = Stack::default();
        let mut pending_inline: Option<Vec<(Vec<u8>, Obj)>> = None;
        for data in &datas {
            for (_, tok) in tokenize_with_inline(data) {
                if let Tok::Str(ref bytes) = tok {
                    if let Some(dict) = pending_inline.take() {
                        // the inline image's data (after ID): an image object for EI
                        f.stack.push(Obj::Inline(dict, bytes.clone()));
                        continue;
                    }
                }
                match st.feed(tok) {
                    Step::Nothing => {
                        // Objects outside any array or dictionary go straight to the operand stack.
                        if st_is_top(&st) {
                            f.stack.append(&mut st.popall());
                        }
                    }
                    Step::Keyword(k) => {
                        if !st_is_top(&st) {
                            st.cur.push(Obj::Kw(k)); // a keyword inside an array stays in it
                            continue;
                        }
                        match k.as_slice() {
                            b"BI" => st.start_inline(),
                            b"ID" => {
                                if let Some(objs) = st.end('i') {
                                    if objs.len() % 2 == 0 {
                                        pending_inline = Some(objs.chunks(2).map(|p| (super::ps::name_of(&p[0]), p[1].clone())).collect());
                                    }
                                }
                            }
                            _ => self.op(&mut f, &k),
                        }
                    }
                }
            }
        }
        for id in &ids {
            self.parents.remove(id);
        }
    }

    /// do_SCN / do_scn: as many operands as the colour space has components.
    fn set_color(f: &mut Frame, cs: Cs) -> Option<Color> {
        let comps = Self::pop(f, cs.n)?;
        if !cs.pattern {
            return parse_color(&comps);
        }
        let Some(Obj::Name(name)) = comps.last() else { return None };
        let name = String::from_utf8_lossy(name).to_string();
        if comps.len() == 1 {
            Some(Color::Pattern(name))
        } else {
            parse_color(&comps[..comps.len() - 1]).map(|b| Color::Uncolored(Box::new(b), name))
        }
    }

    fn pop(f: &mut Frame, n: usize) -> Option<Vec<Obj>> {
        let at = f.stack.len().saturating_sub(n);
        let args = f.stack.split_off(at);
        (args.len() == n).then_some(args)
    }

    fn op(&mut self, f: &mut Frame, k: &[u8]) {
        let nargs = match k {
            b"q" | b"Q" | b"h" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" | b"W" | b"W*" | b"BT"
            | b"ET" | b"BX" | b"EX" | b"EMC" | b"T*" | b"SCN" | b"scn" | b"SC" | b"sc" => 0,
            b"w" | b"J" | b"j" | b"M" | b"ri" | b"i" | b"gs" | b"CS" | b"cs" | b"G" | b"g" | b"sh" | b"MP" | b"BMC" | b"Tc"
            | b"Tw" | b"Tz" | b"TL" | b"Tr" | b"Ts" | b"TJ" | b"Tj" | b"'" | b"EI" | b"Do" => 1,
            b"d" | b"m" | b"l" | b"DP" | b"BDC" | b"Tf" | b"Td" | b"TD" => 2,
            b"RG" | b"rg" | b"\"" => 3,
            b"v" | b"y" | b"re" | b"K" | b"k" => 4,
            b"cm" | b"c" | b"Tm" => 6,
            _ => return, // not an operator pdfminer knows: its operands stay on the stack
        };
        let args = if nargs > 0 {
            match Self::pop(f, nargs) {
                Some(a) => a,
                None => return,
            }
        } else {
            Vec::new()
        };
        let n = |i: usize| args[i].num();
        match k {
            b"q" => f.gstack.push((f.ctm, f.ts.clone(), f.gs.clone())),
            b"Q" => {
                if let Some((ctm, ts, gs)) = f.gstack.pop() {
                    f.ctm = ctm;
                    f.ts = ts;
                    f.gs = gs;
                }
            }
            b"cm" => {
                if let Some(m) = six(&args) {
                    f.ctm = mult(&m, &f.ctm);
                }
            }
            b"w" => {
                if let Some(w) = n(0) {
                    let scale = (f.ctm[0] * f.ctm[0] + f.ctm[1] * f.ctm[1]).sqrt();
                    f.gs.linewidth = w * scale;
                }
            }
            b"m" => if let (Some(x), Some(y)) = (n(0), n(1)) { f.path.push(Seg::M(x, y)) },
            b"l" => if let (Some(x), Some(y)) = (n(0), n(1)) { f.path.push(Seg::L(x, y)) },
            b"c" => if let Some(v) = six(&args) { f.path.push(Seg::C(v[0], v[1], v[2], v[3], v[4], v[5])) },
            b"v" => if let (Some(a), Some(b), Some(c), Some(d)) = (n(0), n(1), n(2), n(3)) { f.path.push(Seg::V(a, b, c, d)) },
            b"y" => if let (Some(a), Some(b), Some(c), Some(d)) = (n(0), n(1), n(2), n(3)) { f.path.push(Seg::Y(a, b, c, d)) },
            b"h" => f.path.push(Seg::H),
            b"re" => {
                if let (Some(x), Some(y), Some(w), Some(h)) = (n(0), n(1), n(2), n(3)) {
                    f.path.extend([Seg::M(x, y), Seg::L(x + w, y), Seg::L(x + w, y + h), Seg::L(x, y + h), Seg::H]);
                }
            }
            b"S" => self.paint(f, true, false),
            b"s" => { f.path.push(Seg::H); self.paint(f, true, false) }
            b"f" | b"F" | b"f*" => self.paint(f, false, true),
            b"B" | b"B*" => self.paint(f, true, true),
            b"b" | b"b*" => { f.path.push(Seg::H); self.paint(f, true, true) }
            b"n" => { Self::clip(f); f.path.clear() }
            b"W" | b"W*" => f.clips = true,
            b"CS" => if let Obj::Name(nm) = &args[0] { if let Some(c) = f.csmap.get(nm) { f.gs.scs = *c } },
            b"cs" => if let Obj::Name(nm) = &args[0] { if let Some(c) = f.csmap.get(nm) { f.gs.ncs = *c } },
            b"G" => if let Some(g) = n(0) { f.gs.scolor = Color::Gray(g); f.gs.scs = f.csmap[b"DeviceGray".as_slice()] },
            b"g" => if let Some(g) = n(0) { f.gs.ncolor = Color::Gray(g); f.gs.ncs = f.csmap[b"DeviceGray".as_slice()] },
            b"RG" => if let Some(c) = components(&args) { f.gs.scolor = Color::Comps(c); f.gs.scs = f.csmap[b"DeviceRGB".as_slice()] },
            b"rg" => if let Some(c) = components(&args) { f.gs.ncolor = Color::Comps(c); f.gs.ncs = f.csmap[b"DeviceRGB".as_slice()] },
            b"K" => if let Some(c) = components(&args) { f.gs.scolor = Color::Comps(c); f.gs.scs = f.csmap[b"DeviceCMYK".as_slice()] },
            b"k" => if let Some(c) = components(&args) { f.gs.ncolor = Color::Comps(c); f.gs.ncs = f.csmap[b"DeviceCMYK".as_slice()] },
            b"SCN" | b"SC" => {
                let cs = f.gs.scs;
                if let Some(c) = Self::set_color(f, cs) { f.gs.scolor = c }
            }
            b"scn" | b"sc" => {
                let cs = f.gs.ncs;
                if let Some(c) = Self::set_color(f, cs) { f.gs.ncolor = c }
            }
            b"d" => {
                let dash = match &args[0] {
                    Obj::Array(a) => a.iter().filter_map(Obj::num).collect(),
                    o => o.num().into_iter().collect(),
                };
                f.gs.dash = Some((dash, args[1].num().unwrap_or(0.0)));
            }
            b"BT" => { f.ts.matrix = IDENTITY; f.ts.linematrix = (0.0, 0.0); }
            b"Tc" => if let Some(v) = n(0) { f.ts.charspace = v },
            b"Tw" => if let Some(v) = n(0) { f.ts.wordspace = v },
            b"Tz" => if let Some(v) = n(0) { f.ts.scaling = v },
            b"TL" => if let Some(v) = n(0) { f.ts.leading = -v },
            b"Ts" => if let Some(v) = n(0) { f.ts.rise = v },
            b"Tf" => {
                f.ts.font = Some(match &args[0] {
                    Obj::Name(nm) => f.fontmap.get(nm).cloned().unwrap_or_else(|| Rc::new(Font::empty())),
                    _ => Rc::new(Font::empty()),
                });
                if let Some(v) = n(1) { f.ts.fontsize = v }
            }
            b"Td" | b"TD" => {
                let (tx, ty) = (n(0), n(1));
                if let (Some(tx), Some(ty)) = (tx, ty) {
                    let [a, b, c, d, e, ff] = f.ts.matrix;
                    f.ts.matrix = [a, b, c, d, tx * a + ty * c + e, tx * b + ty * d + ff];
                }
                if k == b"TD" {
                    if let Some(ty) = ty { f.ts.leading = ty }
                }
                f.ts.linematrix = (0.0, 0.0);
            }
            b"Tm" => if let Some(m) = six(&args) { f.ts.matrix = m; f.ts.linematrix = (0.0, 0.0); },
            b"T*" => Self::next_line(f),
            b"TJ" => self.show(f, &args[0]),
            b"Tj" => self.show(f, &Obj::Array(vec![args[0].clone()])),
            b"'" => { Self::next_line(f); self.show(f, &Obj::Array(vec![args[0].clone()])) }
            b"\"" => {
                if let Some(v) = n(0) { f.ts.wordspace = v }
                if let Some(v) = n(1) { f.ts.charspace = v }
                self.show(f, &Obj::Array(vec![args[2].clone()]))
            }
            b"EI" => {
                if let Obj::Inline(d, _) = &args[0] {
                    let has = |k: &[u8]| d.iter().any(|(x, _)| x == k);
                    if has(b"W") && has(b"H") {
                        let get = |k: &[u8]| d.iter().rev().find(|(x, _)| x == k).and_then(|(_, v)| v.num()).unwrap_or(0.0);
                        self.image(f, "inline".into(), (get(b"W"), get(b"H")));
                    }
                }
            }
            b"Do" => self.do_xobject(f, &args[0]),
            _ => {}
        }
    }

    fn next_line(f: &mut Frame) {
        let [a, b, c, d, e, ff] = f.ts.matrix;
        f.ts.matrix = [a, b, c, d, f.ts.leading * c + e, f.ts.leading * d + ff];
        f.ts.linematrix = (0.0, 0.0);
    }

    /// An image at the unit square of the current matrix (begin_figure with (0, 0, 1, 1)).
    fn image(&mut self, f: &Frame, name: String, srcsize: (f64, f64)) {
        let pts = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|p| apply_pt(&f.ctm, p));
        let bbox = bound(&pts);
        self.out.images.push(RawImage { name, bbox, srcsize });
    }

    fn do_xobject(&mut self, f: &mut Frame, name: &Obj) {
        let Obj::Name(nm) = name else { return };
        let Some(obj) = f.xobjects.get(nm).cloned() else { return };
        let Some(dict) = self.pdf.dict(&obj).cloned() else { return };
        let subtype = dict.get(b"Subtype").ok().and_then(|s| self.pdf.name(s)).unwrap_or_default();
        if subtype == "Form" && dict.get(b"BBox").is_ok() {
            let matrix = dict.get(b"Matrix").ok().and_then(|m| self.pdf.array(m))
                .and_then(|a| { let v: Vec<f64> = a.iter().filter_map(|x| num_of(self.pdf.resolve(x))).collect(); (v.len() == 6).then(|| [v[0], v[1], v[2], v[3], v[4], v[5]]) })
                .unwrap_or(IDENTITY);
            let res = match dict.get(b"Resources").ok().and_then(|r| self.pdf.dict(r)) {
                Some(r) => Some(r.clone()),
                None => f.resources.clone(),
            };
            let ctm = mult(&matrix, &f.ctm);
            // (a form shows nothing outside its box)
            let clip = dict.get(b"BBox").ok().and_then(|b| self.pdf.array(b)).map(|a| a.iter().filter_map(|x| num_of(self.pdf.resolve(x))).collect::<Vec<f64>>()).filter(|v| v.len() == 4)
                .map(|v| bound(&[(v[0], v[1]), (v[2], v[1]), (v[2], v[3]), (v[0], v[3])].map(|p| apply_pt(&ctm, p))));
            let clip = both(f.gs.clip, clip);
            self.render_inside(res.as_ref(), &[obj], ctm, clip);
        } else if subtype == "Image" && dict.get(b"Width").is_ok() && dict.get(b"Height").is_ok() {
            let num = |k: &[u8]| dict.get(k).ok().and_then(|o| num_of(self.pdf.resolve(o))).unwrap_or(0.0);
            self.image(f, String::from_utf8_lossy(nm).into_owned(), (num(b"Width"), num(b"Height")));
        }
    }

    /// render_string (horizontal), one LTChar for each character id.
    fn show(&mut self, f: &mut Frame, seq: &Obj) {
        let Some(font) = f.ts.font.clone() else { return };
        let Obj::Array(items) = seq else { return };
        let matrix = mult(&f.ts.matrix, &f.ctm);
        let fontsize = f.ts.fontsize;
        let scaling = f.ts.scaling * 0.01;
        let charspace = f.ts.charspace * scaling;
        let wordspace = if font.is_multibyte() { 0.0 } else { f.ts.wordspace * scaling };
        let rise = f.ts.rise;
        let dxscale = 0.001 * fontsize * scaling;
        let (mut x, y) = f.ts.linematrix;
        let mut needcharspace = false;
        for obj in items {
            match obj {
                Obj::Int(_) | Obj::Real(_) => {
                    x -= obj.num().unwrap() * dxscale;
                    needcharspace = true;
                }
                Obj::Str(bytes) => {
                    for cid in font.decode(bytes) {
                        if needcharspace {
                            x += charspace;
                        }
                        let m = translate(&matrix, (x, y));
                        x += self.render_char(&m, &font, fontsize, scaling, rise, cid, (&f.gs.scolor, &f.gs.ncolor));
                        if cid == 32 && wordspace != 0.0 {
                            x += wordspace;
                        }
                        needcharspace = true;
                    }
                }
                _ => {}
            }
        }
        f.ts.linematrix = (x, y);
    }

    fn render_char(&mut self, m: &M, font: &Font, fontsize: f64, scaling: f64, rise: f64, cid: u32, colors: (&Color, &Color)) -> f64 {
        let text = font.to_unichr(cid).unwrap_or_else(|| format!("(cid:{cid})"));
        let textwidth = font.char_width(cid);
        let adv = textwidth * fontsize * scaling;
        let descent = font.get_descent() * fontsize;
        let bbox = (0.0, descent + rise, adv, descent + rise + fontsize);
        let [a, b, c, d, _, _] = *m;
        let upright = a * d * scaling > 0.0 && b * c <= 0.0;
        let (mut x0, mut y0, mut x1, mut y1) = apply_rect(m, bbox);
        if x1 < x0 { std::mem::swap(&mut x0, &mut x1) }
        if y1 < y0 { std::mem::swap(&mut y0, &mut y1) }
        self.out.chars.push(RawChar { scolor: colors.0.clone(), ncolor: colors.1.clone(), text, fontname: font.fontname.clone(), matrix: *m, adv, upright, bbox: (x0, y0, x1, y1), size: y1 - y0 });
        adv
    }

    /// paint_path: lines, rectangles and curves, sorted as pdfminer sorts them.
    fn paint(&mut self, f: &mut Frame, stroke: bool, fill: bool) {
        // (the path is drawn inside the old clip; its own clip begins after it)
        let path = std::mem::take(&mut f.path);
        self.paint_path(f, &path, stroke, fill);
        f.path = path;
        Self::clip(f);
        f.path.clear();
    }

    /// After W: what follows is shown only inside the path (its box: a graph's window is a box).
    fn clip(f: &mut Frame) {
        if std::mem::take(&mut f.clips) {
            let pts: Vec<(f64, f64)> = f.path.iter().filter_map(Seg::last).map(|p| apply_pt(&f.ctm, p)).collect();
            if !pts.is_empty() {
                f.gs.clip = both(f.gs.clip, Some(bound(&pts)));
            }
        }
    }

    fn paint_path(&mut self, f: &Frame, path: &[Seg], stroke: bool, fill: bool) {
        let shape: String = path.iter().map(Seg::op).collect();
        if !shape.starts_with('m') {
            return;
        }
        if shape.matches('m').count() > 1 {
            // each subpath on its own: re.finditer("m[^m]+")
            let mut start = None;
            for (i, s) in path.iter().enumerate() {
                if s.op() == 'm' {
                    if let Some(st) = start {
                        if i - st > 1 {
                            self.paint_path(f, &path[st..i], stroke, fill);
                        }
                    }
                    start = Some(i);
                }
            }
            if let Some(st) = start {
                if path.len() - st > 1 {
                    self.paint_path(f, &path[st..], stroke, fill);
                }
            }
            return;
        }
        let first = path[0].last().unwrap();
        let raw: Vec<(f64, f64)> = path.iter().map(|s| s.last().unwrap_or(first)).collect();
        let mut pts: Vec<(f64, f64)> = raw.iter().map(|p| apply_pt(&f.ctm, *p)).collect();
        let mut shape = shape;
        if shape.len() > 3 && shape.ends_with("lh") && pts[pts.len() - 2] == pts[0] {
            shape = format!("{}h", &shape[..shape.len() - 2]);
            pts.pop();
        }
        let lw = f.gs.linewidth;
        let (sc, nc, dash) = (f.gs.scolor.clone(), f.gs.ncolor.clone(), f.gs.dash.clone());
        let bends = follow_bends(path).into_iter().map(|p| apply_pt(&f.ctm, p)).collect::<Vec<_>>();
        let shape_of = |kind: &'static str, pts: Vec<(f64, f64)>| RawShape { kind, bbox: bound(&pts), pts, path: bends.clone(), clip: f.gs.clip, linewidth: lw, stroke, fill, scolor: sc.clone(), ncolor: nc.clone(), dash: dash.clone() };
        let curve = |pts: Vec<(f64, f64)>| shape_of("curve", pts);
        if shape == "mlh" || shape == "ml" {
            let p = vec![pts[0], pts[1]];
            self.out.shapes.push(shape_of("line", p));
        } else if shape == "mlllh" || shape == "mllll" {
            let [(x0, y0), (x1, y1), (x2, y2), (x3, y3), _] = [pts[0], pts[1], pts[2], pts[3], pts[4]];
            let closed = pts[0] == pts[4];
            let square = (x0 == x1 && y1 == y2 && x2 == x3 && y3 == y0) || (y0 == y1 && x1 == x2 && y2 == y3 && x3 == x0);
            if closed && square {
                // LTRect((*pts[0], *pts[2])): its corners
                let (ax, ay, bx, by) = (pts[0].0, pts[0].1, pts[2].0, pts[2].1);
                let p = vec![(ax, ay), (bx, ay), (bx, by), (ax, by)];
                self.out.shapes.push(shape_of("rect", p));
            } else {
                self.out.shapes.push(curve(pts));
            }
        } else {
            self.out.shapes.push(curve(pts));
        }
    }
}

fn st_is_top(st: &Stack) -> bool {
    st.depth() == 0
}

/// The part two boxes share; None is everywhere.
fn both(a: Option<(f64, f64, f64, f64)>, b: Option<(f64, f64, f64, f64)>) -> Option<(f64, f64, f64, f64)> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3))),
        (a, b) => a.or(b),
    }
}

/// A path's points with 16 steps along each bend (a Bezier curve: two ends and two points that
/// pull it), or nothing when no part of it bends by more than a twentieth of a point: a curve
/// plotted through many points keeps those.
fn follow_bends(path: &[Seg]) -> Vec<(f64, f64)> {
    let (mut out, mut at, mut first, mut bent): (Vec<(f64, f64)>, _, _, _) = (vec![], (0.0, 0.0), (0.0, 0.0), false);
    for s in path {
        let (c1, c2, end) = match *s {
            Seg::M(x, y) => {
                (at, first) = ((x, y), (x, y));
                out.push(at);
                continue;
            }
            Seg::L(x, y) => {
                at = (x, y);
                out.push(at);
                continue;
            }
            Seg::H => {
                if at != first {
                    out.push(first);
                }
                at = first;
                continue;
            }
            Seg::C(a, b, c, d, x, y) => ((a, b), (c, d), (x, y)),
            Seg::V(c, d, x, y) => (at, (c, d), (x, y)),
            Seg::Y(a, b, x, y) => ((a, b), (x, y), (x, y)),
        };
        let mix = |t: f64| {
            let (u, v) = (1.0 - t, t);
            let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * v, 3.0 * u * v * v, v * v * v);
            (k0 * at.0 + k1 * c1.0 + k2 * c2.0 + k3 * end.0, k0 * at.1 + k1 * c1.1 + k2 * c2.1 + k3 * end.1)
        };
        // how far the bend leaves the straight way between its ends
        let off = |p: (f64, f64)| {
            let (dx, dy) = (end.0 - at.0, end.1 - at.1);
            let l = dx.hypot(dy);
            if l < 1e-9 { (p.0 - at.0).hypot(p.1 - at.1) } else { ((p.0 - at.0) * dy - (p.1 - at.1) * dx).abs() / l }
        };
        if [0.25, 0.5, 0.75].iter().any(|t| off(mix(*t)) > 0.05) {
            bent = true;
            out.extend((1..16).map(|k| mix(k as f64 / 16.0)));
        }
        out.push(end);
        at = end;
    }
    if bent { out } else { vec![] }
}

/// get_bound: the smallest box around the points.
fn bound(pts: &[(f64, f64)]) -> (f64, f64, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (x, y) in pts {
        x0 = x0.min(*x);
        y0 = y0.min(*y);
        x1 = x1.max(*x);
        y1 = y1.max(*y);
    }
    (x0, y0, x1, y1)
}

fn six(args: &[Obj]) -> Option<M> {
    let v: Vec<f64> = args.iter().filter_map(Obj::num).collect();
    (v.len() == 6).then(|| [v[0], v[1], v[2], v[3], v[4], v[5]])
}

/// The tokens of a content stream, with each inline image's data (between ID and EI) as one
/// string token right after ID, as pdfminer's get_inline_data takes it.
fn tokenize_with_inline(data: &[u8]) -> Vec<(usize, Tok)> {
    let mut out = Vec::new();
    let mut start = 0;
    loop {
        let toks = tokenize(&data[start..]);
        let mut cut = None;
        for (pos, t) in toks {
            let abs = start + pos;
            let is_id = matches!(&t, Tok::Kw(k) if k == b"ID");
            out.push((abs, t));
            if is_id {
                cut = Some(abs);
                break;
            }
        }
        let Some(id_at) = cut else { break };
        // From after "ID " to "EI" followed by a space; the data loses "EI" and the byte before it.
        let begin = (id_at + 3).min(data.len());
        let mut j = begin;
        let mut end = data.len();
        while j + 1 < data.len() {
            if data[j] == b'E' && data[j + 1] == b'I' && data.get(j + 2).is_none_or(|c| c.is_ascii_whitespace()) {
                end = j + 2;
                break;
            }
            j += 1;
        }
        let mut body = data[begin..end.saturating_sub(3).max(begin)].to_vec();
        if body.ends_with(b"\r\n") {
            body.truncate(body.len() - 2);
        } else if body.ends_with(b"\r") || body.ends_with(b"\n") {
            body.pop();
        }
        out.push((begin, Tok::Str(body)));
        out.push((end.saturating_sub(2), Tok::Kw(b"EI".to_vec())));
        start = (end + 1).min(data.len());
        if start >= data.len() {
            break;
        }
    }
    out
}

/// pdfminer's _parse_color_components: 1 (grey), 3 (RGB) or 4 (CMYK) numbers.
fn parse_color(comps: &[Obj]) -> Option<Color> {
    match comps.len() {
        1 => comps[0].num().map(Color::Gray),
        3 | 4 => components(comps).map(Color::Comps),
        _ => None,
    }
}

fn components(args: &[Obj]) -> Option<Vec<f64>> {
    args.iter().map(Obj::num).collect()
}
