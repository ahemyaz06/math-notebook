//! The PDF file's objects (through lopdf): references followed, numbers as Python reads them.
use lopdf::{Dictionary, Document, Object};

pub struct Pdf {
    pub doc: Document,
}

/// A number as float. lopdf keeps reals as 32-bit floats; written back as their shortest
/// decimal and read as 64-bit, they are the number the file says ("277.8" stays 277.8), which
/// is what Python reads.
pub fn num_of(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => format!("{r}").parse::<f64>().ok(),
        _ => None,
    }
}

impl Pdf {
    pub fn load(bytes: &[u8]) -> Result<Pdf, String> {
        Document::load_mem(bytes).map(|doc| Pdf { doc }).map_err(|e| format!("This PDF could not be opened: {e}"))
    }

    /// Follows references (resolve1).
    pub fn resolve<'a>(&'a self, o: &'a Object) -> &'a Object {
        let mut cur = o;
        for _ in 0..32 {
            match cur {
                Object::Reference(id) => match self.doc.get_object(*id) {
                    Ok(next) => cur = next,
                    Err(_) => return &Object::Null,
                },
                _ => return cur,
            }
        }
        cur
    }

    pub fn dict<'a>(&'a self, o: &'a Object) -> Option<&'a Dictionary> {
        match self.resolve(o) {
            Object::Dictionary(d) => Some(d),
            Object::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }

    pub fn array<'a>(&'a self, o: &'a Object) -> Option<&'a Vec<Object>> {
        match self.resolve(o) {
            Object::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn name(&self, o: &Object) -> Option<String> {
        match self.resolve(o) {
            Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
            _ => None,
        }
    }

    pub fn string_lossy(&self, o: &Object) -> Option<String> {
        match self.resolve(o) {
            Object::String(s, _) => Some(s.iter().map(|b| *b as char).collect()), // latin-1, as pdfminer decodes
            _ => None,
        }
    }

    /// A stream's decoded bytes.
    pub fn stream_data(&self, o: &Object) -> Option<Vec<u8>> {
        self.stream_with_dict(o).map(|(d, _)| d)
    }

    pub fn stream_with_dict(&self, o: &Object) -> Option<(Vec<u8>, Dictionary)> {
        match self.resolve(o) {
            Object::Stream(s) => {
                let data = if s.dict.get(b"Filter").is_ok() { s.decompressed_content().ok()? } else { s.content.clone() };
                Some((data, s.dict.clone()))
            }
            _ => None,
        }
    }

    /// Page attributes are inherited from the page tree (Resources, MediaBox, CropBox, Rotate).
    pub fn inherited<'a>(&'a self, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
        let mut cur = page;
        for _ in 0..64 {
            if let Ok(v) = cur.get(key) {
                return Some(self.resolve(v));
            }
            match cur.get(b"Parent").ok().and_then(|p| self.dict(p)) {
                Some(parent) => cur = parent,
                None => return None,
            }
        }
        None
    }
}
