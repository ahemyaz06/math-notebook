//! Fonts as pdfminer reads them (pdffont.py): each character's text, advance width and the
//! font's descent. Text that a font gives no Unicode for becomes "(cid:N)", as in pdfplumber.
use super::cmap::{CodeMap, UnicodeMap};
use super::obj::{Pdf, num_of};
use super::ps::{Obj, Stack, Step, tokenize};
use super::tables;
use lopdf::Object;
use std::collections::HashMap;

/// Python's str.strip(chars): removes any of those characters from both ends.
fn py_strip<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_matches(|c| chars.contains(c))
}

fn valid_unicode(d: u32) -> bool {
    !(55295 < d && d < 57344)
}

/// encodingdb.name2unicode: an Adobe glyph name to its text, or None (pdfminer's KeyError).
pub fn name2unicode(name: &str) -> Option<String> {
    let name = name.split('.').next().unwrap_or("");
    let parts: Vec<&str> = name.split('_').collect();
    if parts.len() > 1 {
        let mut out = String::new();
        for p in parts {
            out.push_str(&name2unicode(p)?);
        }
        return Some(out);
    }
    if let Ok(i) = tables::GLYPHS.binary_search_by(|(k, _)| (*k).cmp(name)) {
        return Some(tables::GLYPHS[i].1.to_string());
    }
    let hex = |s: &str| !s.is_empty() && s.bytes().next().is_some_and(|b| b.is_ascii_hexdigit());
    if name.starts_with("uni") {
        let rest = py_strip(name, "uni");
        // HEXADECIMAL.match: hex digits at the start; then the whole length must be a multiple of 4.
        if hex(rest) && rest.len() % 4 == 0 {
            let mut out = String::new();
            for i in (0..rest.len()).step_by(4) {
                let d = u32::from_str_radix(&rest[i..i + 4], 16).ok()?;
                if !valid_unicode(d) {
                    return None;
                }
                out.push(char::from_u32(d)?);
            }
            return Some(out);
        }
    } else if name.starts_with('u') {
        let rest = py_strip(name, "u");
        if hex(rest) && (4..=6).contains(&rest.len()) {
            let d = u32::from_str_radix(rest, 16).ok()?;
            if !valid_unicode(d) {
                return None;
            }
            return char::from_u32(d).map(|c| c.to_string());
        }
    }
    None
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum WKey {
    Code(u32),
    Text(String),
}

pub struct Font {
    pub fontname: String,
    descent: f64,
    hscale: f64,
    vscale: f64,
    default_width: f64,
    widths: HashMap<WKey, Option<f64>>,
    /// Simple fonts: code -> text from the encoding (with Differences or the Type 1 header).
    cid2unicode: HashMap<u32, String>,
    unicode_map: Option<UnicodeMap>,
    identity_unicode: bool,
    cid: Option<CodeMap>,
    pub vertical: bool,
}

fn encoding_table(name: &str) -> &'static [Option<&'static str>; 256] {
    match name {
        "MacRomanEncoding" => &tables::MAC_ROMAN,
        "WinAnsiEncoding" => &tables::WIN_ANSI,
        "PDFDocEncoding" => &tables::PDF_DOC,
        _ => &tables::STANDARD,
    }
}

fn table_map(t: &[Option<&str>; 256]) -> HashMap<u32, String> {
    t.iter().enumerate().filter_map(|(i, v)| v.map(|s| (i as u32, s.to_string()))).collect()
}

/// The encoding read from a Type 1 font program's clear-text header ("dup 48 /prime put").
fn type1_header_encoding(data: &[u8]) -> HashMap<u32, String> {
    let mut out = HashMap::new();
    let mut st = Stack::default();
    for (_, tok) in tokenize(data) {
        if let Step::Keyword(k) = st.feed(tok) {
            if k == b"put" {
                let two = st.pop(2);
                if let [Obj::Int(code), Obj::Name(name)] = two.as_slice() {
                    if let Some(t) = name2unicode(&String::from_utf8_lossy(name)) {
                        out.insert(*code as u32, t);
                    }
                }
            }
            // Other keywords are not kept on the stack (Type1FontHeaderParser.do_keyword).
        }
    }
    out
}

impl Font {
    /// A font that could not be read: pdfminer's get_font(None, {}) (a Type 1 font with no data).
    pub fn empty() -> Font {
        Font {
            fontname: "unknown".into(), descent: 0.0, hscale: 0.001, vscale: 0.001, default_width: 0.0,
            widths: HashMap::new(), cid2unicode: table_map(&tables::STANDARD), unicode_map: None,
            identity_unicode: false, cid: None, vertical: false,
        }
    }

    pub fn load(pdf: &Pdf, spec: &lopdf::Dictionary) -> Font {
        let subtype = spec.get(b"Subtype").ok().and_then(|o| pdf.name(o)).unwrap_or_else(|| "Type1".into());
        match subtype.as_str() {
            "Type0" => {
                let Some(first) = spec.get(b"DescendantFonts").ok().and_then(|d| pdf.array(d)).and_then(|a| a.first())
                    .and_then(|f| pdf.dict(f)) else { return Font::empty() };
                let mut sub = first.clone();
                for k in [b"Encoding".as_slice(), b"ToUnicode"] {
                    if let Ok(v) = spec.get(k) {
                        sub.set(k, pdf.resolve(v).clone());
                    }
                }
                Font::load(pdf, &sub)
            }
            "CIDFontType0" | "CIDFontType2" => Font::cid_font(pdf, spec),
            "Type3" => Font::type3(pdf, spec),
            _ => Font::type1(pdf, spec, subtype == "TrueType"),
        }
    }

    fn base(pdf: &Pdf, descriptor: &HashMap<String, Object>, widths: HashMap<WKey, Option<f64>>, default_width: Option<f64>) -> Font {
        let get = |k: &str| descriptor.get(k).map(|o| pdf.resolve(o));
        let fontname = match get("FontName") {
            Some(o) => pdf.name(o).or_else(|| pdf.string_lossy(o)).unwrap_or_else(|| "unknown".into()),
            None => "unknown".into(),
        };
        let num = |k: &str| get(k).and_then(|o| num_of(o)).unwrap_or(0.0);
        let mut descent = num("Descent");
        if descent > 0.0 {
            descent = -descent; // some programs write it positive
        }
        let default_width = default_width.unwrap_or_else(|| num("MissingWidth"));
        Font {
            fontname, descent, hscale: 0.001, vscale: 0.001, default_width, widths,
            cid2unicode: HashMap::new(), unicode_map: None, identity_unicode: false, cid: None, vertical: false,
        }
    }

    fn descriptor_of(pdf: &Pdf, spec: &lopdf::Dictionary) -> HashMap<String, Object> {
        spec.get(b"FontDescriptor").ok().and_then(|d| pdf.dict(d))
            .map(|d| d.iter().map(|(k, v)| (String::from_utf8_lossy(k).into_owned(), v.clone())).collect())
            .unwrap_or_default()
    }

    fn simple_widths(pdf: &Pdf, spec: &lopdf::Dictionary) -> HashMap<WKey, Option<f64>> {
        let first = spec.get(b"FirstChar").ok().and_then(|o| num_of(pdf.resolve(o))).unwrap_or(0.0) as i64;
        match spec.get(b"Widths").ok().and_then(|w| pdf.array(w)) {
            Some(list) => list.iter().enumerate().map(|(i, w)| (WKey::Code((i as i64 + first) as u32), num_of(pdf.resolve(w)))).collect(),
            None => (0..256).map(|i| (WKey::Code((i + first) as u32), Some(0.0))).collect(),
        }
    }

    /// PDFSimpleFont: the encoding (a name, or Differences over a base) and ToUnicode.
    fn simple_encoding(&mut self, pdf: &Pdf, spec: &lopdf::Dictionary, truetype: bool) {
        let default = if truetype { "WinAnsiEncoding" } else { "StandardEncoding" };
        let enc = spec.get(b"Encoding").ok().map(|e| pdf.resolve(e));
        self.cid2unicode = match enc {
            Some(Object::Dictionary(d)) => {
                let base = d.get(b"BaseEncoding").ok().and_then(|b| pdf.name(b)).unwrap_or_else(|| default.into());
                let mut map = table_map(encoding_table(&base));
                if let Some(diff) = d.get(b"Differences").ok().and_then(|x| pdf.array(x)) {
                    let mut code = 0u32;
                    for x in diff {
                        match pdf.resolve(x) {
                            Object::Integer(i) => code = *i as u32,
                            Object::Name(n) => {
                                if let Some(t) = name2unicode(&String::from_utf8_lossy(n)) {
                                    map.insert(code, t);
                                }
                                code += 1;
                            }
                            _ => {}
                        }
                    }
                }
                map
            }
            Some(o) => table_map(encoding_table(&pdf.name(o).unwrap_or_else(|| default.into()))),
            None => table_map(encoding_table(default)),
        };
        if let Some(data) = spec.get(b"ToUnicode").ok().and_then(|t| pdf.stream_data(t)) {
            self.unicode_map = Some(UnicodeMap::parse(&data));
        }
    }

    fn type1(pdf: &Pdf, spec: &lopdf::Dictionary, truetype: bool) -> Font {
        let basefont = spec.get(b"BaseFont").ok().and_then(|o| pdf.name(o)).unwrap_or_else(|| "unknown".into());
        let (descriptor, widths) = match tables::FONT_METRICS.iter().find(|m| m.name == basefont) {
            Some(m) => {
                let mut d = HashMap::new();
                d.insert("FontName".to_string(), Object::Name(m.name.as_bytes().to_vec()));
                d.insert("Descent".to_string(), Object::Real(0.0));
                let w = m.widths.iter().map(|(k, v)| (WKey::Text(k.to_string()), Some(*v))).collect();
                let mut f = Font::base(pdf, &d, w, None);
                f.descent = if m.descent > 0.0 { -m.descent } else { m.descent };
                (None, f)
            }
            None => (Some(Font::descriptor_of(pdf, spec)), Font::base(pdf, &Font::descriptor_of(pdf, spec), Font::simple_widths(pdf, spec), None)),
        };
        let mut font = widths;
        font.simple_encoding(pdf, spec, truetype);
        if let Some(descriptor) = descriptor {
            if spec.get(b"Encoding").is_err() {
                if let Some(ff) = descriptor.get("FontFile") {
                    // The font program's own encoding, from its clear-text part (Length1 bytes).
                    if let Some((data, dict)) = pdf.stream_with_dict(ff) {
                        let len1 = dict.get(b"Length1").ok().and_then(|o| num_of(pdf.resolve(o))).unwrap_or(0.0) as usize;
                        font.cid2unicode = type1_header_encoding(&data[..len1.min(data.len())]);
                    }
                }
            }
        }
        font
    }

    fn type3(pdf: &Pdf, spec: &lopdf::Dictionary) -> Font {
        let mut descriptor = Font::descriptor_of(pdf, spec);
        let bbox: Vec<f64> = spec.get(b"FontBBox").ok().and_then(|b| pdf.array(b))
            .map(|a| a.iter().filter_map(|x| num_of(pdf.resolve(x))).collect()).unwrap_or_default();
        if spec.get(b"FontDescriptor").is_err() {
            descriptor = HashMap::new();
        }
        let mut font = Font::base(pdf, &descriptor, Font::simple_widths(pdf, spec), None);
        font.simple_encoding(pdf, spec, false);
        let m: Vec<f64> = spec.get(b"FontMatrix").ok().and_then(|b| pdf.array(b))
            .map(|a| a.iter().filter_map(|x| num_of(pdf.resolve(x))).collect()).unwrap_or_default();
        // (_, descent, _, ascent) = the font's bbox; scales from its matrix.
        let font_bbox = if spec.get(b"FontDescriptor").is_err() { bbox } else {
            descriptor.get("FontBBox").and_then(|b| pdf.array(b)).map(|a| a.iter().filter_map(|x| num_of(pdf.resolve(x))).collect()).unwrap_or_default()
        };
        font.descent = if font_bbox.len() == 4 { font_bbox[1] } else { 0.0 };
        if m.len() == 6 {
            font.hscale = m[0] + m[2];
            font.vscale = m[1] + m[3];
        }
        font
    }

    fn cid_font(pdf: &Pdf, spec: &lopdf::Dictionary) -> Font {
        let info = spec.get(b"CIDSystemInfo").ok().and_then(|d| pdf.dict(d));
        let field = |k: &[u8]| info.and_then(|i| i.get(k).ok()).and_then(|o| pdf.string_lossy(pdf.resolve(o))).unwrap_or_else(|| "unknown".into());
        let (registry, ordering) = (field(b"Registry"), field(b"Ordering"));
        let cidcoding = format!("{}-{}", registry.trim(), ordering.trim());
        // The CMap: Encoding's name, or CMapName inside an Encoding dictionary or stream.
        let enc = spec.get(b"Encoding").ok().map(|e| pdf.resolve(e));
        let cmap_name = match enc {
            Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
            Some(Object::Dictionary(d)) => d.get(b"CMapName").ok().and_then(|o| pdf.name(o)).unwrap_or_else(|| "unknown".into()),
            Some(Object::Stream(s)) => s.dict.get(b"CMapName").ok().and_then(|o| pdf.name(o)).unwrap_or_else(|| "unknown".into()),
            _ => "unknown".into(),
        };
        let (codes, vertical) = CodeMap::named(&cmap_name);
        let descriptor = Font::descriptor_of(pdf, spec);
        let mut widths = HashMap::new();
        if let Some(w) = spec.get(b"W").ok().and_then(|w| pdf.array(w)) {
            let mut r: Vec<f64> = Vec::new();
            let mut r_int: Vec<bool> = Vec::new();
            for v in w {
                match pdf.resolve(v) {
                    Object::Array(list) => {
                        if let Some(first) = r.last() {
                            for (i, x) in list.iter().enumerate() {
                                widths.insert(WKey::Code((*first as i64 + i as i64) as u32), num_of(pdf.resolve(x)));
                            }
                            r.clear();
                            r_int.clear();
                        }
                    }
                    o => {
                        if let Some(n) = num_of(o) {
                            r.push(n);
                            r_int.push(matches!(o, Object::Integer(_)));
                            if r.len() == 3 {
                                if r_int[0] && r_int[1] {
                                    for c in (r[0] as i64)..=(r[1] as i64) {
                                        widths.insert(WKey::Code(c as u32), Some(r[2]));
                                    }
                                }
                                r.clear();
                                r_int.clear();
                            }
                        }
                    }
                }
            }
        }
        let dw = spec.get(b"DW").ok().and_then(|o| num_of(pdf.resolve(o))).unwrap_or(1000.0);
        let mut font = Font::base(pdf, &descriptor, widths, Some(dw));
        font.cid = Some(codes);
        font.vertical = vertical;
        match spec.get(b"ToUnicode").ok().map(|t| pdf.resolve(t)) {
            Some(Object::Stream(_)) => {
                if let Some(data) = spec.get(b"ToUnicode").ok().and_then(|t| pdf.stream_data(t)) {
                    font.unicode_map = Some(UnicodeMap::parse(&data));
                }
            }
            Some(o) => {
                let name = pdf.name(o).unwrap_or_default();
                if ordering.contains("Identity") || name.contains("Identity") || cmap_name.contains("Identity") {
                    font.identity_unicode = true;
                }
            }
            None => {
                // Adobe-Identity fonts would read the TrueType program's own cmap (not done here):
                // their characters then stay "(cid:N)".
                let _ = cidcoding;
            }
        }
        font
    }

    pub fn is_multibyte(&self) -> bool {
        self.cid.is_some()
    }

    pub fn decode(&self, s: &[u8]) -> Vec<u32> {
        match &self.cid {
            Some(c) => c.decode(s),
            None => s.iter().map(|b| *b as u32).collect(),
        }
    }

    pub fn to_unichr(&self, cid: u32) -> Option<String> {
        if self.identity_unicode {
            return char::from_u32(cid).map(|c| c.to_string());
        }
        if let Some(m) = &self.unicode_map {
            if let Some(t) = m.map.get(&cid) {
                return Some(t.clone());
            }
        }
        if self.cid.is_some() {
            return None;
        }
        self.cid2unicode.get(&cid).cloned()
    }

    pub fn char_width(&self, cid: u32) -> f64 {
        if let Some(Some(w)) = self.widths.get(&WKey::Code(cid)) {
            return w * self.hscale;
        }
        if let Some(t) = self.to_unichr(cid) {
            if let Some(Some(w)) = self.widths.get(&WKey::Text(t)) {
                return w * self.hscale;
            }
        }
        self.default_width * self.hscale
    }

    /// Descent below the baseline in text space units (negative).
    pub fn get_descent(&self) -> f64 {
        self.descent * self.vscale
    }
}

#[cfg(test)]
mod tests {
    use super::name2unicode;
    #[test]
    fn glyph_names_as_pdfminer_reads_them() {
        // "prime" is not in pdfminer's glyph list (checked against pdfminer.glyphlist).
        assert_eq!(name2unicode("prime"), None);
        assert_eq!(name2unicode("alpha").as_deref(), Some("\u{3b1}"));
        assert_eq!(name2unicode("f_i").as_deref(), Some("fi"));
        assert_eq!(name2unicode("uni0041").as_deref(), Some("A"));
        assert_eq!(name2unicode("u1D465").as_deref(), Some("\u{1d465}"));
        assert_eq!(name2unicode("A.sc").as_deref(), Some("A"));
        assert_eq!(name2unicode(".notdef"), None);
        assert_eq!(name2unicode("xyzzy"), None);
    }
}
