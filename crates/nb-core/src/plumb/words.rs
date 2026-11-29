//! pdfplumber 0.11.9's words, cropping and duplicate characters (utils/text.py WordExtractor
//! with its default settings, utils/geometry.py crop_to_bbox, utils/text.py dedupe_chars).
//! Test: compare/test_words.py, against pdfplumber itself on every course page.
use super::{Char, Color};

/// A character with the place pdfplumber measures in the whole document ("doctop": its top
/// plus the heights of all pages before it).
#[derive(Clone, Debug)]
pub struct WChar {
    pub text: String,
    pub x0: f64,
    pub x1: f64,
    pub top: f64,
    pub bottom: f64,
    pub doctop: f64,
    pub upright: bool,
    pub size: f64,
    pub fontname: String,
    pub non_stroking_color: Color,
}

impl WChar {
    pub fn of(c: &Char, initial_doctop: f64) -> WChar {
        WChar {
            text: c.text.clone(), x0: c.x0, x1: c.x1, top: c.top, bottom: c.bottom, doctop: initial_doctop + c.top,
            upright: c.upright, size: c.size, fontname: c.fontname.clone(), non_stroking_color: c.non_stroking_color.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub x0: f64,
    pub x1: f64,
    pub top: f64,
    pub bottom: f64,
    pub doctop: f64,
    pub upright: bool,
    pub direction: &'static str,
    /// The first character's fill colour, when asked for (extra_attrs=['non_stroking_color']).
    pub non_stroking_color: Option<Color>,
}

fn py_isspace(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
}

fn ligature(t: &str) -> &str {
    match t {
        "ﬀ" => "ff",
        "ﬃ" => "ffi",
        "ﬄ" => "ffl",
        "ﬁ" => "fi",
        "ﬂ" => "fl",
        "ﬆ" | "ﬅ" => "st",
        other => other,
    }
}

fn cmp(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

/// pdfplumber's cluster_objects (not keeping order): values grouped when each is within
/// `tolerance` of the one before, then the objects in cluster order (stable).
pub fn cluster_by<T: Clone>(xs: &[T], key: impl Fn(&T) -> f64, tolerance: f64) -> Vec<Vec<T>> {
    let mut values: Vec<f64> = xs.iter().map(&key).collect();
    values.sort_by(|a, b| cmp(*a, *b));
    values.dedup();
    let mut cluster_of: Vec<(f64, usize)> = vec![];
    let mut idx = 0;
    for (i, &v) in values.iter().enumerate() {
        if i > 0 && !(tolerance != 0.0 && v <= values[i - 1] + tolerance) {
            idx += 1;
        }
        cluster_of.push((v, idx));
    }
    let find = |v: f64| cluster_of[cluster_of.binary_search_by(|(k, _)| cmp(*k, v)).unwrap()].1;
    let mut tagged: Vec<(usize, T)> = xs.iter().map(|x| (find(key(x)), x.clone())).collect();
    tagged.sort_by_key(|(c, _)| *c);
    let mut out: Vec<Vec<T>> = vec![];
    let mut last = None;
    for (c, x) in tagged {
        if last == Some(c) {
            out.last_mut().unwrap().push(x);
        } else {
            out.push(vec![x]);
            last = Some(c);
        }
    }
    out
}

fn begins_new_word(prev: &WChar, curr: &WChar, direction: &str) -> bool {
    let (x, y) = (3.0, 3.0);
    let (ay, cy, ax, bx, cx) = if direction == "ltr" {
        (prev.top, curr.top, prev.x0, prev.x1, curr.x0)
    } else {
        (prev.x0, curr.x0, prev.top, prev.bottom, curr.top)
    };
    cx < ax || cx > bx + x || (cy - ay).abs() > y
}

fn merge(chars: &[WChar], direction: &'static str, with_color: bool) -> Word {
    let x0 = chars.iter().map(|c| c.x0).fold(f64::INFINITY, f64::min);
    let top = chars.iter().map(|c| c.top).fold(f64::INFINITY, f64::min);
    let x1 = chars.iter().map(|c| c.x1).fold(f64::NEG_INFINITY, f64::max);
    let bottom = chars.iter().map(|c| c.bottom).fold(f64::NEG_INFINITY, f64::max);
    let adj = chars[0].doctop - chars[0].top;
    Word {
        text: chars.iter().map(|c| ligature(&c.text)).collect(),
        x0, x1, top, bottom, doctop: top + adj, upright: chars[0].upright, direction,
        non_stroking_color: with_color.then(|| chars[0].non_stroking_color.clone()),
    }
}

/// page.extract_words(), or with `with_color` extract_words(extra_attrs=['non_stroking_color']).
pub fn extract_words(chars: &[WChar], with_color: bool) -> Vec<Word> {
    let mut words = vec![];
    // itertools.groupby over (upright, colour): runs of equal keys, in order.
    let mut groups: Vec<Vec<WChar>> = vec![];
    for c in chars {
        let same = groups.last().is_some_and(|g| {
            let l = g.last().unwrap();
            l.upright == c.upright && (!with_color || color_eq(&l.non_stroking_color, &c.non_stroking_color))
        });
        if same {
            groups.last_mut().unwrap().push(c.clone());
        } else {
            groups.push(vec![c.clone()]);
        }
    }
    for group in groups {
        let upright = group[0].upright;
        let (line_key, dir): (fn(&WChar) -> f64, &'static str) = if upright { (|c| c.top, "ltr") } else { (|c| c.x0, "ttb") };
        for mut line in cluster_by(&group, line_key, 3.0) {
            if dir == "ltr" {
                line.sort_by(|a, b| cmp(a.x0, b.x0));
            } else {
                line.sort_by(|a, b| cmp(a.top, b.top).then(cmp(a.bottom, b.bottom)));
            }
            let mut current: Vec<WChar> = vec![];
            for c in line {
                if py_isspace(&c.text) {
                    if !current.is_empty() {
                        words.push(merge(&current, dir, with_color));
                    }
                    current.clear();
                } else if c.text.is_empty() {
                    // `"" in ""` (split_at_punctuation is ""): a word of its own.
                    if !current.is_empty() {
                        words.push(merge(&current, dir, with_color));
                    }
                    words.push(merge(std::slice::from_ref(&c), dir, with_color));
                    current.clear();
                } else if !current.is_empty() && begins_new_word(current.last().unwrap(), &c, dir) {
                    words.push(merge(&current, dir, with_color));
                    current = vec![c];
                } else {
                    current.push(c);
                }
            }
            if !current.is_empty() {
                words.push(merge(&current, dir, with_color));
            }
        }
    }
    words
}

/// get_bbox_overlap
fn overlap(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let (l, r) = (a[0].max(b[0]), a[2].min(b[2]));
    let (t, bo) = (a[1].max(b[1]), a[3].min(b[3]));
    let (w, h) = (r - l, bo - t);
    (h >= 0.0 && w >= 0.0 && h + w > 0.0).then_some([l, t, r, bo])
}

fn area(b: [f64; 4]) -> Result<f64, String> {
    if b[0] > b[2] || b[1] > b[3] {
        return Err(format!("{b:?} has a negative width or height."));
    }
    Ok((b[2] - b[0]) * (b[3] - b[1]))
}

/// page.crop(bbox) for characters: those touching the box, clipped to it. Refuses a box
/// that is not fully on the page, as pdfplumber does (strict).
pub fn crop(chars: &[WChar], bbox: [f64; 4], page_bbox: [f64; 4]) -> Result<Vec<WChar>, String> {
    let a = area(bbox)?;
    if a == 0.0 {
        return Err(format!("Bounding box {bbox:?} has an area of zero."));
    }
    let o = overlap(bbox, page_bbox).ok_or_else(|| format!("Bounding box {bbox:?} is entirely outside the page."))?;
    if area(o)? < a {
        return Err(format!("Bounding box {bbox:?} is not fully within the page."));
    }
    Ok(chars.iter().filter_map(|c| {
        let o = overlap([c.x0, c.top, c.x1, c.bottom], bbox)?;
        let mut n = c.clone();
        let diff = o[1] - c.top;
        n.x0 = o[0];
        n.top = o[1];
        n.x1 = o[2];
        n.bottom = o[3];
        n.doctop = c.doctop + diff;
        Some(n)
    }).collect())
}

/// dedupe_chars(tolerance=1, extra_attrs=("fontname", "size")): of characters with the same
/// text, font and size within a point of each other, the first by place; in the original order.
pub fn dedupe(chars: &[WChar]) -> Vec<WChar> {
    let mut order: Vec<usize> = (0..chars.len()).collect();
    let key = |c: &WChar| (c.upright, c.text.clone(), c.fontname.clone(), c.size);
    order.sort_by(|&a, &b| {
        let (ka, kb) = (key(&chars[a]), key(&chars[b]));
        ka.0.cmp(&kb.0).then(ka.1.cmp(&kb.1)).then(ka.2.cmp(&kb.2)).then(cmp(ka.3, kb.3))
    });
    let mut keep: Vec<usize> = vec![];
    let mut i = 0;
    while i < order.len() {
        let k = key(&chars[order[i]]);
        let mut j = i;
        while j < order.len() && key(&chars[order[j]]) == k {
            j += 1;
        }
        let group: Vec<usize> = order[i..j].to_vec();
        for yc in cluster_by(&group, |&n| chars[n].doctop, 1.0) {
            for xc in cluster_by(&yc, |&n| chars[n].x0, 1.0) {
                let best = xc.iter().copied().min_by(|&a, &b| cmp(chars[a].doctop, chars[b].doctop).then(cmp(chars[a].x0, chars[b].x0))).unwrap();
                // sorted(...)[0]: the first of equal keys (min_by keeps the first).
                keep.push(best);
            }
        }
        i = j;
    }
    // sorted(deduped, key=chars.index): the first equal character's place.
    let index_of = |n: usize| chars.iter().position(|c| same_char(c, &chars[n])).unwrap();
    keep.sort_by_key(|&n| index_of(n));
    keep.into_iter().map(|n| chars[n].clone()).collect()
}

fn same_char(a: &WChar, b: &WChar) -> bool {
    a.text == b.text && a.x0 == b.x0 && a.x1 == b.x1 && a.top == b.top && a.bottom == b.bottom && a.doctop == b.doctop
        && a.upright == b.upright && a.size == b.size && a.fontname == b.fontname && color_eq(&a.non_stroking_color, &b.non_stroking_color)
}

impl Word {
    pub fn to_json(&self) -> serde_json::Value {
        let mut v = serde_json::json!({"text": self.text, "x0": self.x0, "x1": self.x1, "top": self.top, "doctop": self.doctop,
            "bottom": self.bottom, "upright": self.upright, "direction": self.direction});
        if let Some(c) = &self.non_stroking_color {
            v["non_stroking_color"] = c.as_tuple_json();
        }
        v
    }
}

/// Python's == on pdfplumber's colour tuples: 0 and 0.0 are equal.
pub fn color_eq(a: &Color, b: &Color) -> bool {
    fn norm(c: &Color) -> serde_json::Value {
        match c.as_tuple_json() {
            serde_json::Value::Array(v) => serde_json::Value::Array(v.into_iter().map(num).collect()),
            v => num(v),
        }
    }
    fn num(v: serde_json::Value) -> serde_json::Value {
        match v.as_f64() {
            Some(f) if v.is_number() => serde_json::json!(f),
            _ => v,
        }
    }
    norm(a) == norm(b)
}
