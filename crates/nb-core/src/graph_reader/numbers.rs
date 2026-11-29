//! Axis numbers: text blobs in the pixel finder's map, cut out of the picture, read by the number
//! reader, and turned into values ('-3', '0.5', '3π/2', '1/4'). (graph_reader/numbers.py,
//! tickchars.py, imgops.connected_boxes)
use super::engine::Models;
use super::pixels::Seg;
use crate::pilresize::{Filter, Img, resize};

/// A number read on an axis: its box (x0, y0, x1, y1, inclusive), value and text.
#[derive(Clone, Debug)]
pub struct Label {
    pub bx: [i64; 4],
    pub value: f64,
    pub text: String,
}

type Mask = (usize, usize, Vec<bool>);

/// imgops.connected_boxes: (x, y, w, h) of 8-connected pieces, in the order of their first run.
fn connected_boxes(m: &Mask) -> Vec<(i64, i64, i64, i64)> {
    let (w, h, on) = m;
    let mut parent: Vec<usize> = vec![];
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut prev: Vec<(usize, usize, usize)> = vec![];
    let mut all: Vec<(usize, usize, usize, usize)> = vec![];
    for y in 0..*h {
        let row = &on[y * w..(y + 1) * w];
        let mut runs = vec![];
        let mut x = 0;
        while x < *w {
            if row[x] {
                let s = x;
                while x < *w && row[x] {
                    x += 1;
                }
                let e = x - 1;
                let label = parent.len();
                parent.push(label);
                for &(ps, pe, pl) in &prev {
                    if ps <= e + 1 && s <= pe + 1 {
                        let (a, b) = (find(&mut parent, label), find(&mut parent, pl));
                        if a != b {
                            parent[a.max(b)] = a.min(b);
                        }
                    }
                }
                runs.push((s, e, label));
                all.push((y, s, e, label));
            } else {
                x += 1;
            }
        }
        prev = runs;
    }
    let mut order: Vec<usize> = vec![];
    let mut boxes: std::collections::HashMap<usize, (usize, usize, usize, usize)> = Default::default();
    for &(y, s, e, label) in &all {
        let r = find(&mut parent, label);
        match boxes.get_mut(&r) {
            Some(b) => *b = (b.0.min(s), b.1.min(y), b.2.max(e), b.3.max(y)),
            None => {
                order.push(r);
                boxes.insert(r, (s, y, e, y));
            }
        }
    }
    order.iter().map(|r| {
        let (x0, y0, x1, y1) = boxes[r];
        (x0 as i64, y0 as i64, (x1 - x0 + 1) as i64, (y1 - y0 + 1) as i64)
    }).collect()
}

/// imgops.dilate(mask, kh, kw): a kh x kw rectangle, centred as numpy's max_filter centres it.
fn dilate(m: &Mask, kh: usize, kw: usize) -> Mask {
    let (w, h, on) = m;
    let (ph, pw) = (kh / 2, kw / 2);
    let mut rows = vec![false; w * h];
    for y in 0..*h {
        for x in 0..*w {
            rows[y * w + x] = (0..kh).any(|k| {
                let yy = y as i64 + k as i64 - ph as i64;
                yy >= 0 && yy < *h as i64 && on[yy as usize * w + x]
            });
        }
    }
    let mut out = vec![false; w * h];
    for y in 0..*h {
        for x in 0..*w {
            out[y * w + x] = (0..kw).any(|k| {
                let xx = x as i64 + k as i64 - pw as i64;
                xx >= 0 && xx < *w as i64 && rows[y * w + xx as usize]
            });
        }
    }
    (*w, *h, out)
}

/// numpy.percentile (linear), with numpy's lerp.
fn percentile(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pos = q / 100.0 * (v.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(v.len() - 1);
    let t = pos - lo as f64;
    let (a, b) = (v[lo], v[hi]);
    let d = b - a;
    if t >= 0.5 { b - d * (1.0 - t) } else { a + d * t }
}

struct Ink {
    w: usize,
    h: usize,
    on: Vec<bool>,
}
impl Ink {
    fn at(&self, x: usize, y: usize) -> bool {
        self.on[y * self.w + x]
    }
    /// ink[y0:y1, x0:x1].any() with numpy's clipping of slices.
    fn any(&self, y0: i64, y1: i64, x0: i64, x1: i64) -> bool {
        let (y0, y1) = (y0.clamp(0, self.h as i64) as usize, y1.clamp(0, self.h as i64) as usize);
        let (x0, x1) = (x0.clamp(0, self.w as i64) as usize, x1.clamp(0, self.w as i64) as usize);
        (y0..y1).any(|y| (x0..x1).any(|x| self.at(x, y)))
    }
}

fn find_boxes(seg: &Seg, text: u8, ink: &Ink) -> Vec<[i64; 4]> {
    let (min_h, max_h, max_w) = (4i64, 70i64, 140i64);
    let m: Mask = (seg.w, seg.h, seg.cls.iter().map(|&c| c == text).collect());
    if !m.2.iter().any(|&b| b) {
        return vec![];
    }
    let mut heights: Vec<f64> = connected_boxes(&m).iter().map(|b| b.3).filter(|&h| min_h <= h && h <= max_h).map(|h| h as f64).collect();
    let char_h = if heights.is_empty() { 12.0 } else { percentile(&mut heights, 75.0) };
    let kw = 5.max(2 * (0.2 * char_h).round_ties_even() as usize + 1);
    let joined = dilate(&m, 3, kw);
    let mut boxes = vec![];
    for (x, y, w, h) in connected_boxes(&joined) {
        let (x0, y0, x1, y1) = (x + (kw / 2) as i64, y + 1, x + w - 1 - (kw / 2) as i64, y + h - 2);
        if !(min_h <= y1 - y0 + 1 && y1 - y0 + 1 <= max_h && 2 <= x1 - x0 + 1 && x1 - x0 + 1 <= max_w) {
            continue;
        }
        boxes.push([x0, y0, x1, y1]);
    }
    join_stacked(boxes, ink)
}

fn bar_between(ink: &Ink, a: &[i64; 4], b: &[i64; 4]) -> bool {
    let (x0, x1) = (a[0].max(b[0]), a[2].min(b[2]));
    if x1 < x0 || b[1] - a[3] < 2 {
        return false;
    }
    let mut best = f64::NEG_INFINITY;
    let mut any = false;
    for y in a[3] + 1..b[1] {
        if y < 0 || y >= ink.h as i64 {
            continue;
        }
        let xs: Vec<i64> = (x0..x1 + 1).filter(|&x| x >= 0 && x < ink.w as i64).collect();
        if xs.is_empty() {
            continue;
        }
        any = true;
        let mean = xs.iter().filter(|&&x| ink.at(x as usize, y as usize)).count() as f64 / xs.len() as f64;
        best = best.max(mean);
    }
    any && best >= 0.6
}

fn join_stacked(boxes: Vec<[i64; 4]>, ink: &Ink) -> Vec<[i64; 4]> {
    let mut boxes = boxes;
    let mut joined = true;
    while joined {
        joined = false;
        'outer: for i in 0..boxes.len() {
            for j in 0..boxes.len() {
                if i == j {
                    continue;
                }
                let (a, b) = (boxes[i], boxes[j]);
                if a[3] >= b[1] {
                    continue;
                }
                let (ha, hb) = ((a[3] - a[1] + 1) as f64, (b[3] - b[1] + 1) as f64);
                let gap = (b[1] - a[3]) as f64;
                let overlap = (a[2].min(b[2]) - a[0].max(b[0]) + 1) as f64;
                let narrow = ((a[2] - a[0] + 1).min(b[2] - b[0] + 1)) as f64;
                let close = gap <= 0.6 * ha.min(hb);
                let barred = gap <= 1.2 * ha.max(hb) && bar_between(ink, &a, &b);
                if overlap >= 0.6 * narrow && ha.max(hb) <= 2.5 * ha.min(hb) && (close || barred) {
                    boxes[i] = [a[0].min(b[0]), a[1], a[2].max(b[2]), b[3]];
                    boxes.remove(j);
                    joined = true;
                    break 'outer;
                }
            }
        }
    }
    boxes
}

/// _with_minus: the box widened to a minus sign just left of it, found in the picture itself.
fn with_minus(bx: [i64; 4], ink: &Ink) -> [i64; 4] {
    let [x0, y0, x1, y1] = bx;
    let h = y1 - y0 + 1;
    if h < 6 || x0 < 3 {
        return bx;
    }
    let (hh, _ww) = (ink.h as i64, ink.w as i64);
    let (mid0, mid1) = (y0 + (0.3 * h as f64) as i64, y0 + (0.8 * h as f64) as i64);
    let (top0, bot1) = ((y0 - 1).max(0), (y1 + 1).min(hh - 1));
    let column = |c: i64| (ink.any(mid0, mid1 + 1, c, c + 1), ink.any(top0, mid0, c, c + 1) || ink.any(mid1 + 1, bot1 + 1, c, c + 1));
    let mut c = x0 - 1;
    let mut gap = 0i64;
    while c >= 0 && !ink.any(top0, bot1 + 1, c, c + 1) && gap as f64 <= 0.8 * h as f64 {
        c -= 1;
        gap += 1;
    }
    if gap == 0 || gap as f64 > 0.8 * h as f64 || c < 0 {
        return bx;
    }
    let right = c;
    let mut rows: Vec<i64> = vec![];
    while c >= 0 {
        let (mid, outside) = column(c);
        if !mid {
            break;
        }
        if outside {
            return bx;
        }
        for y in mid0.max(0)..(mid1 + 1).min(hh) {
            if ink.at(c as usize, y as usize) {
                rows.push(y - mid0.max(0));
            }
        }
        c -= 1;
    }
    let width = right - c;
    if !(0.25 * h as f64 <= width as f64 && width as f64 <= 1.1 * h as f64) {
        return bx;
    }
    let (lo, hi) = (*rows.iter().min().unwrap(), *rows.iter().max().unwrap());
    if (hi - lo + 1) as f64 > 2f64.max(0.22 * h as f64) {
        return bx;
    }
    let clear = 2.max((0.15 * h as f64) as i64);
    if c - clear + 1 < 0 || ink.any(top0, bot1 + 1, c - clear + 1, c + 1) {
        return bx;
    }
    [c + 1, y0, x1, y1]
}

/// tickchars.prepare_array: grey, 32 high, padded white to `width` (squeezed if longer).
fn prepare_array(g: &Img, width: usize) -> Img {
    const H: usize = 32;
    let w = ((g.w as f64 * H as f64 / g.h.max(1) as f64).round_ties_even() as usize).max(1);
    let r = resize(g, width.min(w), H, Filter::Bilinear);
    let mut out = Img::new(width, H, 1, 255);
    out.paste(&r, 0, 0);
    out
}

/// tickchars.frames_used: the output steps that cover ink, plus one.
fn frames_used(a: &Img) -> usize {
    const W: usize = 128;
    let edge = (0..a.w).rev().find(|&x| (0..a.h).any(|y| a.data[y * a.w + x] != 255)).map(|x| x + 1).unwrap_or(4);
    (W / 4).min(edge.div_ceil(4) + 1)
}

/// Pillow's crop of a grey picture, black outside it.
fn crop_pad(g: &Img, x0: i64, y0: i64, x1: i64, y1: i64) -> Img {
    let (w, h) = ((x1 - x0).max(0) as usize, (y1 - y0).max(0) as usize);
    let mut out = Img::new(w, h, 1, 0);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x0 + x as i64, y0 + y as i64);
            if sx >= 0 && sy >= 0 && (sx as usize) < g.w && (sy as usize) < g.h {
                out.data[y * w + x] = g.data[sy as usize * g.w + sx as usize];
            }
        }
    }
    out
}

/// read_boxes: the text read in each box.
fn read_boxes(models: &Models, gray: &Img, boxes: &[[i64; 4]]) -> Result<Vec<([i64; 4], String)>, String> {
    if boxes.is_empty() {
        return Ok(vec![]);
    }
    let width = models.number_width();
    let pad = 2;
    let arrs: Vec<Img> = boxes.iter().map(|b| prepare_array(&crop_pad(gray, (b[0] - pad).max(0), (b[1] - pad).max(0), b[2] + pad + 1, b[3] + pad + 1), width)).collect();
    let mut x = Vec::with_capacity(arrs.len() * 32 * width);
    for a in &arrs {
        x.extend(a.data.iter().map(|&v| (v as f32 / 255.0f32 - 0.5f32) / 0.5f32));
    }
    let out = models.numbers.run(&[arrs.len(), 1, 32, width], x)?;
    let (shape, data) = (&out[0].0, &out[0].1);
    let (classes, steps) = (shape[1], shape[2]);
    let alphabet = models.number_alphabet();
    let limited = width == 128;
    let mut res = vec![];
    for (i, b) in boxes.iter().enumerate() {
        let pred: Vec<usize> = (0..steps).map(|t| {
            let mut best = 0;
            for c in 1..classes {
                if data[(i * classes + c) * steps + t] > data[(i * classes + best) * steps + t] {
                    best = c;
                }
            }
            best
        }).collect();
        let used = if limited { &pred[..frames_used(&arrs[i]).min(pred.len())] } else { &pred[..] };
        let mut text = String::new();
        let mut prev = 0;
        for &id in used {
            if id != prev && id != 0 {
                text.push(alphabet[id - 1]);
            }
            prev = id;
        }
        res.push((*b, text));
    }
    Ok(res)
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// value: '-3' -> -3, '0.5', '.5', '1,500' -> 1500, '90°' -> 90, '3π/2', 'π', '-π/4', '1/4'; else None.
pub fn value(text: &str) -> Option<f64> {
    let mut t = text.trim().to_string();
    if t.contains('#') || t.is_empty() {
        return None;
    }
    // -?\d{1,3}(,\d{3})+(\.\d+)?
    {
        let body = t.strip_prefix('-').unwrap_or(&t);
        let (int, frac) = match body.split_once('.') {
            Some((a, b)) => (a, Some(b)),
            None => (body, None),
        };
        let groups: Vec<&str> = int.split(',').collect();
        if groups.len() >= 2 && (1..=3).contains(&groups[0].len()) && all_digits(groups[0])
            && groups[1..].iter().all(|g| g.len() == 3 && all_digits(g)) && frac.is_none_or(all_digits)
        {
            t = t.replace(',', "");
        }
    }
    if t.ends_with('°') && t.matches('°').count() == 1 {
        t.pop();
    }
    // (-?)(\d*)π(?:/(\d+))?
    if let Some((head, tail)) = t.split_once('π') {
        let (neg, k) = match head.strip_prefix('-') { Some(r) => (true, r), None => (false, head) };
        let kd = k.is_empty() || all_digits(k);
        let den = if tail.is_empty() { Some(None) } else { tail.strip_prefix('/').filter(|d| all_digits(d)).map(Some) };
        if kd {
            if let Some(den) = den {
                let k: i64 = if k.is_empty() { 1 } else { k.parse().ok()? };
                let d: i64 = match den { Some(d) => d.parse().ok()?, None => 1 };
                if d == 0 || k == 0 {
                    return None;
                }
                return Some((if neg { -1.0 } else { 1.0 }) * k as f64 * std::f64::consts::PI / d as f64);
            }
        }
    }
    // (-?\d+)/(\d+)
    if let Some((a, b)) = t.split_once('/') {
        let ad = a.strip_prefix('-').unwrap_or(a);
        if all_digits(ad) && all_digits(b) {
            let (n, d): (i64, i64) = (a.parse().ok()?, b.parse().ok()?);
            if d != 0 {
                return Some(n as f64 / d as f64);
            }
        }
    }
    // -?\d+(\.\d+)?|-?\.\d+
    let body = t.strip_prefix('-').unwrap_or(&t);
    let ok = match body.split_once('.') {
        Some((a, b)) => all_digits(b) && (a.is_empty() || all_digits(a)),
        None => all_digits(body),
    };
    if ok { t.parse().ok() } else { None }
}

/// _word_over_number: a box read as a fraction may be a word above a number.
fn word_over_number(models: &Models, gray: &Img, seg: &Seg, text_cls: u8, bx: [i64; 4], text: String) -> Result<([i64; 4], String), String> {
    let [x0, y0, x1, y1] = bx;
    let rows: Vec<bool> = (y0..=y1).map(|y| (x0..=x1).any(|x| x >= 0 && y >= 0 && (x as usize) < seg.w && (y as usize) < seg.h && seg.at(x as usize, y as usize) == text_cls)).collect();
    let empty: Vec<usize> = (2..rows.len().saturating_sub(2)).filter(|&i| !rows[i]).collect();
    if empty.is_empty() {
        return Ok((bx, text));
    }
    let cut = y0 + empty[empty.len() / 2] as i64;
    let parts = [[x0, y0, x1, cut - 1], [x0, cut + 1, x1, y1]];
    let read = read_boxes(models, gray, &parts)?;
    if read.iter().any(|(_, t)| t.is_empty()) {
        return Ok((bx, text));
    }
    let (top, (low_box, low)) = (&read[0].1, &read[1]);
    if top.contains('#') && !low.contains('#') {
        return Ok((*low_box, low.clone()));
    }
    Ok((bx, text))
}

/// axis_labels: every text blob that reads as a number.
pub fn axis_labels(models: &Models, img: &Img, seg: &Seg) -> Result<Vec<Label>, String> {
    let classes: Vec<String> = models.meta["seg_classes"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let text_cls = classes.iter().position(|c| c == "text").unwrap_or(5) as u8;
    let gray = img.to_gray();
    let ink = Ink { w: gray.w, h: gray.h, on: gray.data.iter().map(|&v| v < 160).collect() };
    let mut out = vec![];
    for (bx, text) in read_boxes(models, &gray, &find_boxes(seg, text_cls, &ink))? {
        let (mut bx, mut text) = (bx, text);
        if text.contains('/') {
            (bx, text) = word_over_number(models, &gray, seg, text_cls, bx, text)?;
        }
        let first = text.chars().next();
        if first.is_some_and(|c| c.is_ascii_digit() || c == '.' || c == 'π') {
            let wider = with_minus(bx, &ink);
            if wider != bx {
                bx = wider;
                text = format!("-{text}");
            }
        }
        if let Some(v) = value(&text) {
            out.push(Label { bx, value: v, text });
        }
    }
    Ok(out)
}
