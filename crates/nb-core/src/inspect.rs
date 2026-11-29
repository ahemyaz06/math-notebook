//! Where graphs and pictures are on a page: a port of Recognition Lab's pdf_inspector.py
//! `inspect_page` as 0.8.2.2 uses it (no layout model). Evidence from the PDF itself (its
//! pictures and drawn shapes) and from the page's picture (crossing horizontal and vertical
//! lines, as axes are) is joined into candidate boxes, padded to take in nearby labels.
//! Test: compare/test_inspect.py, against pdf_inspector on every course page.
use crate::imageops::{self, Mask};
use crate::plumb::{Color, Page, words};

type B = [f64; 4];

fn intersects(a: &B, b: &B, gap: f64) -> bool {
    a[0] <= b[2] + gap && b[0] <= a[2] + gap && a[1] <= b[3] + gap && b[1] <= a[3] + gap
}
fn union(a: &B, b: &B) -> B {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
fn area(b: &B) -> f64 {
    (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0)
}
/// The share of `other` that `bx` covers.
fn coverage(bx: &B, other: &B) -> f64 {
    let o = [bx[0].max(other[0]), bx[1].max(other[1]), bx[2].min(other[2]), bx[3].min(other[3])];
    area(&o) / area(other).max(1.0)
}

fn merge_boxes(boxes: &[B], gap: f64) -> Vec<B> {
    let mut result: Vec<B> = vec![];
    for b in boxes {
        let mut merged = *b;
        loop {
            match result.iter().position(|o| intersects(&merged, o, gap)) {
                Some(i) => {
                    let o = result.remove(i);
                    merged = union(&merged, &o);
                }
                None => break,
            }
        }
        result.push(merged);
    }
    result
}

fn fuse_geometry(native: &[B], raster: &[B]) -> Vec<B> {
    let mut boxes: Vec<B> = raster.to_vec();
    for b in native {
        let contained: Vec<&B> = raster.iter().filter(|r| coverage(b, r) >= 0.65).collect();
        if contained.len() > 1 {
            continue;
        }
        if !contained.is_empty() && area(b) > 2.5 * area(contained[0]) {
            continue;
        }
        boxes.push(*b);
    }
    merge_boxes(&boxes, 3.0)
}

fn panel_padding(i: usize, padded: B, boxes: &[B]) -> B {
    let bx = boxes[i];
    let mut c = padded;
    for (j, o) in boxes.iter().enumerate() {
        if j == i {
            continue;
        }
        let oy = bx[3].min(o[3]) - bx[1].max(o[1]);
        let ox = bx[2].min(o[2]) - bx[0].max(o[0]);
        if oy > 0.5 * (bx[3] - bx[1]).min(o[3] - o[1]) {
            if o[2] <= bx[0] {
                c[0] = c[0].max((o[2] + bx[0]) / 2.0);
            } else if bx[2] <= o[0] {
                c[2] = c[2].min((bx[2] + o[0]) / 2.0);
            }
        }
        if ox > 0.5 * (bx[2] - bx[0]).min(o[2] - o[0]) {
            if o[3] <= bx[1] {
                c[1] = c[1].max((o[3] + bx[1]) / 2.0);
            } else if bx[3] <= o[1] {
                c[3] = c[3].min((bx[3] + o[1]) / 2.0);
            }
        }
    }
    c
}

/// Python's round() to a whole number: ties to even.
fn round_even(x: f64) -> i64 {
    x.round_ties_even() as i64
}
fn round_places(x: f64, places: usize) -> f64 {
    format!("{x:.places$}").parse().unwrap_or(x)
}

fn max_row_count(m: &Mask, rows: std::ops::Range<usize>) -> usize {
    rows.map(|y| (0..m.w).filter(|&x| m.get(x, y)).count()).max().unwrap_or(0)
}
fn max_col_count(m: &Mask, cols: std::ops::Range<usize>) -> usize {
    cols.map(|x| (0..m.h).filter(|&y| m.get(x, y)).count()).max().unwrap_or(0)
}

fn word_box(w: &words::Word) -> B {
    [w.x0, w.top, w.x1, w.bottom]
}

/// A dense box of the page's own sentences with no axes inside: a framed passage, not a graph.
fn prose_only_box(bx: &B, words: &[words::Word], image: &image::RgbImage, width: f64, height: f64) -> bool {
    let inside: Vec<&words::Word> = words.iter().filter(|w| coverage(bx, &word_box(w)) >= 0.8).collect();
    let prose: Vec<&&words::Word> = inside.iter().filter(|w| w.text.chars().filter(|c| c.is_alphabetic()).count() >= 5).collect();
    if prose.len() < 2 || prose.iter().map(|w| w.text.chars().count()).sum::<usize>() < 28 || inside.len() < 10 {
        return false;
    }
    let mut lines: Vec<i64> = inside.iter().map(|w| round_even(w.top / 10.0)).collect();
    lines.sort();
    lines.dedup();
    if lines.len() < 3 {
        return false;
    }
    let (iw, ih) = (image.width() as f64, image.height() as f64);
    let x0 = ((bx[0] * iw / width) as i64).max(0);
    let y0 = ((bx[1] * ih / height) as i64).max(0);
    let x1 = ((bx[2] * iw / width).ceil() as i64).min(iw as i64);
    let y1 = ((bx[3] * ih / height).ceil() as i64).min(ih as i64);
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let crop = image::imageops::crop_imm(image, x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32).to_image();
    let (w, h) = (crop.width() as usize, crop.height() as usize);
    if w.min(h) < 8 {
        return false;
    }
    let ink = imageops::ink(&imageops::rgb_to_gray(&crop), w, h, 175);
    let horizontal = imageops::open_line(&ink, 18.max(w / 5), true);
    let vertical = imageops::open_line(&ink, 18.max(h / 5), false);
    let (bxw, byh) = (3.max(round_even(w as f64 * 0.15) as usize), 3.max(round_even(h as f64 * 0.15) as usize));
    let tail = |n: usize, k: usize| n.saturating_sub(k)..n;
    if !(max_row_count(&horizontal, 0..byh.min(h)) as f64 > w as f64 * 0.55
        && max_row_count(&horizontal, tail(h, byh)) as f64 > w as f64 * 0.55
        && max_col_count(&vertical, 0..bxw.min(w)) as f64 > h as f64 * 0.55
        && max_col_count(&vertical, tail(w, bxw)) as f64 > h as f64 * 0.55)
    {
        return false;
    }
    let crossing = imageops::dilate_square(&horizontal, 3).and(&imageops::dilate_square(&vertical, 3));
    let (mx, my) = (3.max(round_even(w as f64 * 0.08) as usize), 3.max(round_even(h as f64 * 0.08) as usize));
    for y in my..h.saturating_sub(my) {
        for x in mx..w.saturating_sub(mx) {
            if crossing.get(x, y) {
                return false;
            }
        }
    }
    true
}

/// Keys (x0 and top to two places, text) of characters drawn with no visible ink.
fn invisible_chars(page: &Page, preview: &image::RgbImage, width: f64, height: f64) -> std::collections::HashSet<(String, String, String)> {
    let mut hidden = std::collections::HashSet::new();
    if page.chars.is_empty() || width <= 0.0 || height <= 0.0 {
        return hidden;
    }
    let gray = imageops::pil_gray(preview);
    let (gw, gh) = (preview.width() as i64, preview.height() as i64);
    let (sx, sy) = (gw as f64 / width, gh as f64 / height);
    for c in page.chars.iter().take(60000) {
        if c.text.trim().is_empty() {
            continue;
        }
        let x0 = ((c.x0 * sx) as i64).max(0);
        let x1 = ((c.x1 * sx).ceil() as i64).min(gw);
        let y0 = ((c.top * sy) as i64).max(0);
        let y1 = ((c.bottom * sy).ceil() as i64).min(gh);
        if x1 - x0 < 2 || y1 - y0 < 2 {
            continue;
        }
        let (mut lo, mut hi) = (255u8, 0u8);
        for y in y0..y1 {
            for x in x0..x1 {
                let g = gray[(y * gw + x) as usize];
                lo = lo.min(g);
                hi = hi.max(g);
            }
        }
        if (hi as i32) - (lo as i32) < 24 {
            hidden.insert(char_key(c.x0, c.top, &c.text));
        }
    }
    hidden
}

fn char_key(x0: f64, top: f64, text: &str) -> (String, String, String) {
    let k = |v: f64| format!("{}", round_places(v, 2) + 0.0);
    (k(x0), k(top), text.to_string())
}

/// Horizontal and vertical lines that meet (axes, grids, scanned ones too), in page pixels.
pub fn raster_regions(image: &image::RgbImage) -> Vec<[usize; 4]> {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let ink = imageops::ink(&imageops::rgb_to_gray(image), w, h, 175);
    let horizontal = imageops::open_line(&ink, 22.max(w / 28), true);
    let vertical = imageops::open_line(&ink, 22.max(h / 35), false);
    let joined = imageops::dilate_square(&horizontal.or(&vertical), 5);
    let mut boxes = vec![];
    for c in imageops::components(&joined) {
        let (bw, bh) = (c.width, c.height);
        if (bw as f64) < w as f64 * 0.07 || (bh as f64) < h as f64 * 0.045 || bw < 45 || bh < 45 {
            continue;
        }
        let count = |m: &Mask| c.runs.iter().map(|&(y, s, e)| (s..e).filter(|&x| m.get(x, y)).count()).sum::<usize>();
        if (count(&horizontal) as f64) < bw as f64 * 0.6 || (count(&vertical) as f64) < bh as f64 * 0.6 {
            continue;
        }
        boxes.push([c.left, c.top, c.left + bw, c.top + bh]);
    }
    boxes
}

/// A fill colour that is (nearly) white: a page or figure background.
fn whitish(c: &Color) -> bool {
    match c {
        Color::Int(i) => *i as f64 >= 0.94,
        Color::Gray(g) => *g >= 0.94,
        Color::Comps(v) => !v.is_empty() && v.iter().all(|x| *x >= 0.94),
        _ => false,
    }
}

/// The PDF's own drawn shapes (joined) and pictures, as candidate boxes.
fn native_regions(page: &Page) -> Vec<B> {
    let (width, height) = (page.width, page.height);
    let mut shapes: Vec<B> = vec![];
    for o in page.lines.iter().chain(page.curves.iter()).chain(page.rects.iter()) {
        if !o.stroke && whitish(&o.non_stroking_color) {
            continue;
        }
        let b = [o.x0, o.top, o.x1, o.bottom];
        let (bw, bh) = (b[2] - b[0], b[3] - b[1]);
        if bw > width * 0.9 || bh > height * 0.9 || bw.max(bh) < 8.0 {
            continue;
        }
        shapes.push(b);
    }
    if shapes.len() > 2500 {
        shapes.clear();
    }
    let mut boxes: Vec<B> = merge_boxes(&shapes, 4.0).into_iter().filter(|b| b[2] - b[0] >= 40.0 && b[3] - b[1] >= 35.0).collect();
    for im in &page.images {
        let b = [im.x0, im.top, im.x1, im.bottom];
        let (bw, bh) = (b[2] - b[0], b[3] - b[1]);
        if bw >= 40.0 && bh >= 35.0 && !(bw > width * 0.85 && bh > height * 0.85) {
            boxes.push(b);
        }
    }
    boxes
}

const MAX_CANDIDATES_PER_PAGE: usize = 12;

/// The candidate boxes (x0, top, x1, bottom in points, to three places) on page `index` of the
/// PDF at `path`, whose parsed `page` is given. Only real candidates: pdf_inspector's
/// whole-page fallback, which 0.8.2.2 skips, is never returned.
pub fn inspect_page(path: &std::path::Path, index: usize, page: &Page) -> Result<Vec<B>, String> {
    let (mut width, mut height) = (page.width, page.height);
    if !(width.is_finite() && height.is_finite() && 0.0 < width && width <= 14400.0 && 0.0 < height && height <= 14400.0) {
        return Err("Page dimensions exceed this prototype's limits.".into());
    }
    let preview = crate::pdf::render_box(path, index, None, 1800.0)?;
    let (shown_w, shown_h) = crate::pdf::page_size(path, index)?;
    let same_geometry = (shown_w - width).abs() <= 0.5 && (shown_h - height).abs() <= 0.5;
    let hidden = if same_geometry { invisible_chars(page, &preview, width, height) } else { Default::default() };
    let visible: Vec<words::WChar> = page.chars.iter().filter(|c| hidden.is_empty() || !hidden.contains(&char_key(c.x0, c.top, &c.text))).map(|c| words::WChar::of(c, 0.0)).collect();
    let mut words = words::extract_words(&visible, false);
    words.truncate(15000);
    let mut boxes = native_regions(page);
    if !same_geometry {
        boxes.clear();
        width = shown_w;
        height = shown_h;
        words.clear();
    }
    let (pw, ph) = (preview.width() as f64, preview.height() as f64);
    let raster: Vec<B> = raster_regions(&preview).iter().map(|b| [b[0] as f64 * width / pw, b[1] as f64 * height / ph, b[2] as f64 * width / pw, b[3] as f64 * height / ph]).collect();
    let boxes = fuse_geometry(&boxes, &raster);
    let boxes: Vec<B> = boxes.into_iter().filter(|b| !prose_only_box(b, &words, &preview, width, height)).collect();
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| {
        let (ka, kb) = ((round_even(boxes[a][1] / 24.0), boxes[a][0]), (round_even(boxes[b][1] / 24.0), boxes[b][0]));
        ka.0.cmp(&kb.0).then(ka.1.partial_cmp(&kb.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut out = vec![];
    for i in order {
        let bx = boxes[i];
        let pad = 14f64.max(24f64.min((bx[2] - bx[0]).max(bx[3] - bx[1]) * 0.09));
        let mut padded = [(bx[0] - pad).max(0.0), (bx[1] - pad).max(0.0), (bx[2] + pad).min(width), (bx[3] + pad).min(height)];
        for w in &words {
            let wb = word_box(w);
            if intersects(&bx, &wb, pad) && w.text.chars().count() <= 28 {
                padded = union(&padded, &[(wb[0] - 2.0).max(0.0), (wb[1] - 2.0).max(0.0), (wb[2] + 2.0).min(width), (wb[3] + 2.0).min(height)]);
            }
        }
        let padded = panel_padding(i, padded, &boxes);
        if padded[2] <= padded[0] || padded[3] <= padded[1] {
            continue;
        }
        out.push(padded.map(|v| round_places(v, 3)));
    }
    out.truncate(MAX_CANDIDATES_PER_PAGE);
    Ok(out)
}
