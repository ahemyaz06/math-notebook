//! The pixel finder: a class for every pixel (background, curve, dashed curve, axis, grid, text,
//! shade, reference line, dot) and marks (dots, arrow tips, ends, ticks, the origin), in the
//! picture's own pixels. One network, run once (no vote between several).
use super::engine::Models;
use super::{letterbox, to_input};
use crate::pilresize::{Filter, Img, resize};

/// A mark the network found: its type, where (picture pixels), and how sure (0..1).
#[derive(Clone, Debug)]
pub struct Mark {
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub score: f64,
}

/// The class map: one byte a pixel (an index into meta.json's seg_classes).
#[derive(Clone, Debug)]
pub struct Seg {
    pub w: usize,
    pub h: usize,
    pub cls: Vec<u8>,
}
impl Seg {
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.cls[y * self.w + x]
    }
}

/// picture.pixel_size: the picture's own size rounded up to 32, between the trained size and 1024.
pub fn pixel_size(w: usize, h: usize, trained: usize) -> usize {
    let side = w.max(h);
    1024.min(trained.max(side.div_ceil(32) * 32))
}

/// imgops.max_filter over the last two axes of one channel, padded with `lo`.
fn max_filter(a: &[f32], h: usize, w: usize, kh: usize, kw: usize, lo: f32) -> Vec<f32> {
    let (ph, pw) = (kh / 2, kw / 2);
    let mut rows = vec![lo; h * w];
    for y in 0..h {
        for x in 0..w {
            let mut m = lo;
            for k in 0..kh {
                let yy = y as i64 + k as i64 - ph as i64;
                let v = if yy < 0 || yy >= h as i64 { lo } else { a[yy as usize * w + x] };
                m = m.max(v);
            }
            rows[y * w + x] = m;
        }
    }
    let mut out = vec![lo; h * w];
    for y in 0..h {
        for x in 0..w {
            let mut m = lo;
            for k in 0..kw {
                let xx = x as i64 + k as i64 - pw as i64;
                let v = if xx < 0 || xx >= w as i64 { lo } else { rows[y * w + xx as usize] };
                m = m.max(v);
            }
            out[y * w + x] = m;
        }
    }
    out
}

/// pixels.predict(threshold=.4, radius=3): (class map, marks), in the picture's pixels.
pub fn predict(models: &Models, size: usize, img: &Img) -> Result<(Seg, Vec<Mark>), String> {
    let (bx, s, dx, dy) = letterbox(img, size, Filter::Bilinear);
    let out = models.pixels.run(&[1, 3, size, size], to_input(&bx))?;
    let (seg_shape, seg) = (&out[0].0, &out[0].1);
    let (heat_shape, heat_raw) = (&out[1].0, &out[1].1);
    let (nc, sh, sw) = (seg_shape[1], seg_shape[2], seg_shape[3]);
    let n = sh * sw;
    // seg[0].argmax(0): the first class with the largest score
    let mut cls = vec![0u8; n];
    for i in 0..n {
        let mut best = 0;
        for c in 1..nc {
            if seg[c * n + i] > seg[best * n + i] {
                best = c;
            }
        }
        cls[i] = best as u8;
    }
    let nh = heat_shape[1];
    let heat: Vec<f32> = heat_raw.iter().map(|&z| 1f32 / (1f32 + (-z).exp())).collect();
    let lo = heat.iter().cloned().fold(f32::INFINITY, f32::min);
    let types = models.heat_types();
    let mut marks = vec![];
    for c in 0..nh {
        let ch = &heat[c * n..(c + 1) * n];
        let pooled = max_filter(ch, sh, sw, 7, 7, lo);
        for y in 0..sh {
            for x in 0..sw {
                let v = ch[y * sw + x];
                if v == pooled[y * sw + x] && v > 0.4f32 && marks.len() < 400 {
                    marks.push(Mark { kind: types.get(c).cloned().unwrap_or_default(), x: (x as f64 - dx as f64) / s, y: (y as f64 - dy as f64) / s, score: v as f64 });
                }
            }
        }
    }
    let nw = ((img.w as f64 * s).round_ties_even() as usize).max(1);
    let nhh = ((img.h as f64 * s).round_ties_even() as usize).max(1);
    let crop = Img { w: sw, h: sh, channels: 1, data: cls }.crop(dx, dy, dx + nw, dy + nhh);
    let full = resize(&crop, img.w, img.h, Filter::Nearest);
    Ok((Seg { w: img.w, h: img.h, cls: full.data }, marks))
}
