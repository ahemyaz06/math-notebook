//! Pillow's Image.resize for 8-bit pictures (RGB or grey), exactly: the convolution resampler
//! of libImaging/Resample.c (BILINEAR, LANCZOS) with its 22-bit fixed-point weights, and
//! NEAREST through Geometry.c's scale transform. The picture reader resizes every picture before
//! its networks see it, so this must give Pillow's bytes. Test: compare/test_pilresize.py.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Filter {
    Nearest,
    Bilinear,
    Lanczos,
}

/// An 8-bit picture: `channels` bytes a pixel (1 grey, 3 RGB), row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub channels: usize,
    pub data: Vec<u8>,
}

impl Img {
    pub fn new(w: usize, h: usize, channels: usize, fill: u8) -> Img {
        Img { w, h, channels, data: vec![fill; w * h * channels] }
    }
    pub fn from_rgb(img: &image::RgbImage) -> Img {
        Img { w: img.width() as usize, h: img.height() as usize, channels: 3, data: img.as_raw().clone() }
    }
    pub fn px(&self, x: usize, y: usize) -> &[u8] {
        let i = (y * self.w + x) * self.channels;
        &self.data[i..i + self.channels]
    }
    /// Pillow's convert('L') from RGB.
    pub fn to_gray(&self) -> Img {
        if self.channels == 1 {
            return self.clone();
        }
        let data = self.data.chunks(3).map(|p| ((p[0] as u32 * 19595 + p[1] as u32 * 38470 + p[2] as u32 * 7471 + 0x8000) >> 16) as u8).collect();
        Img { w: self.w, h: self.h, channels: 1, data }
    }
    /// Pillow's paste of `src` at (x, y) (clipped to this picture).
    pub fn paste(&mut self, src: &Img, x: i64, y: i64) {
        for sy in 0..src.h {
            let ty = y + sy as i64;
            if ty < 0 || ty >= self.h as i64 {
                continue;
            }
            for sx in 0..src.w {
                let tx = x + sx as i64;
                if tx < 0 || tx >= self.w as i64 {
                    continue;
                }
                let (si, ti) = ((sy * src.w + sx) * self.channels, (ty as usize * self.w + tx as usize) * self.channels);
                self.data[ti..ti + self.channels].copy_from_slice(&src.data[si..si + self.channels]);
            }
        }
    }
    /// Pillow's crop((x0, y0, x1, y1)) inside the picture.
    pub fn crop(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Img {
        let mut out = Img::new(x1 - x0, y1 - y0, self.channels, 0);
        for y in y0..y1 {
            let s = (y * self.w + x0) * self.channels;
            let t = (y - y0) * out.w * self.channels;
            out.data[t..t + out.w * self.channels].copy_from_slice(&self.data[s..s + out.w * self.channels]);
        }
        out
    }
}

const PRECISION_BITS: i32 = 32 - 8 - 2;

fn bilinear(x: f64) -> f64 {
    let x = if x < 0.0 { -x } else { x };
    if x < 1.0 { 1.0 - x } else { 0.0 }
}
fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        return 1.0;
    }
    let x = x * std::f64::consts::PI;
    x.sin() / x
}
fn lanczos(x: f64) -> f64 {
    if (-3.0..3.0).contains(&x) { sinc(x) * sinc(x / 3.0) } else { 0.0 }
}

/// precompute_coeffs + normalize_coeffs_8bpc: for each output pixel, (first input pixel, count)
/// and the fixed-point weights (ksize a row).
fn coeffs(in_size: usize, in0: f64, in1: f64, out_size: usize, filter: Filter) -> (usize, Vec<(usize, usize)>, Vec<i32>) {
    let (support0, f): (f64, fn(f64) -> f64) = match filter {
        Filter::Bilinear => (1.0, bilinear),
        Filter::Lanczos => (3.0, lanczos),
        Filter::Nearest => unreachable!(),
    };
    let scale = (in1 - in0) / out_size as f64;
    let filterscale = if scale < 1.0 { 1.0 } else { scale };
    let support = support0 * filterscale;
    let ksize = (support.ceil() as usize) * 2 + 1;
    let mut bounds = Vec::with_capacity(out_size);
    let mut kk = vec![0i32; out_size * ksize];
    let mut pre = vec![0f64; ksize];
    for xx in 0..out_size {
        let center = in0 + (xx as f64 + 0.5) * scale;
        let ss = 1.0 / filterscale;
        let mut xmin = (center - support + 0.5) as i64;
        if xmin < 0 {
            xmin = 0;
        }
        let mut xmax = (center + support + 0.5) as i64;
        if xmax > in_size as i64 {
            xmax = in_size as i64;
        }
        xmax -= xmin;
        let mut ww = 0.0;
        for x in 0..xmax as usize {
            let w = f((x as f64 + xmin as f64 - center + 0.5) * ss);
            pre[x] = w;
            ww += w;
        }
        for x in 0..xmax as usize {
            if ww != 0.0 {
                pre[x] /= ww;
            }
        }
        for x in 0..ksize {
            let v = if x < xmax as usize { pre[x] } else { 0.0 };
            kk[xx * ksize + x] = if v < 0.0 { (-0.5 + v * (1i64 << PRECISION_BITS) as f64) as i32 } else { (0.5 + v * (1i64 << PRECISION_BITS) as f64) as i32 };
        }
        bounds.push((xmin as usize, xmax.max(0) as usize));
    }
    (ksize, bounds, kk)
}

fn clip8(v: i32) -> u8 {
    if v >= (1 << PRECISION_BITS << 8) {
        255
    } else if v <= 0 {
        0
    } else {
        (v >> PRECISION_BITS) as u8
    }
}

/// Image.resize((w, h), filter) of the whole picture.
pub fn resize(img: &Img, w: usize, h: usize, filter: Filter) -> Img {
    if w == img.w && h == img.h {
        return img.clone(); // Pillow returns a copy for the same size
    }
    if filter == Filter::Nearest {
        return nearest(img, w, h);
    }
    let c = img.channels;
    let need_h = w != img.w;
    let need_v = h != img.h;
    let (kh, bh, kkh) = coeffs(img.w, 0.0, img.w as f64, w, filter);
    let (kv, mut bv, kkv) = coeffs(img.h, 0.0, img.h as f64, h, filter);
    // Pillow 13: when the height shrinks more than twice as much as the width, the vertical
    // pass runs first (each pass rounds to bytes, so the order changes the result).
    let horizontal_first = !((img.h as i64 - h as i64) > 0 && (img.h as i64 - h as i64) > (img.w as i64 - w as i64) * 2);
    if !horizontal_first {
        let mut cur = img.clone();
        if need_v {
            let mut out = Img::new(img.w, h, c, 0);
            for yy in 0..h {
                let (ymin, n) = bv[yy];
                for xx in 0..img.w {
                    for ch in 0..c {
                        let mut ss: i32 = 1 << (PRECISION_BITS - 1);
                        for y in 0..n {
                            ss = ss.wrapping_add(img.data[((ymin + y) * img.w + xx) * c + ch] as i32 * kkv[yy * kv + y]);
                        }
                        out.data[(yy * img.w + xx) * c + ch] = clip8(ss);
                    }
                }
            }
            cur = out;
        }
        if need_h {
            let mut out = Img::new(w, h, c, 0);
            for yy in 0..h {
                for xx in 0..w {
                    let (xmin, n) = bh[xx];
                    for ch in 0..c {
                        let mut ss: i32 = 1 << (PRECISION_BITS - 1);
                        for x in 0..n {
                            ss = ss.wrapping_add(cur.data[(yy * cur.w + xmin + x) * c + ch] as i32 * kkh[xx * kh + x]);
                        }
                        out.data[(yy * w + xx) * c + ch] = clip8(ss);
                    }
                }
            }
            cur = out;
        }
        return cur;
    }
    let first = bv[0].0;
    let last = bv[h - 1].0 + bv[h - 1].1;
    let mut cur = img.clone();
    if need_h {
        for b in bv.iter_mut() {
            b.0 -= first;
        }
        let mut tmp = Img::new(w, last - first, c, 0);
        for yy in 0..tmp.h {
            let y = yy + first;
            for xx in 0..w {
                let (xmin, n) = bh[xx];
                for ch in 0..c {
                    let mut ss: i32 = 1 << (PRECISION_BITS - 1);
                    for x in 0..n {
                        ss = ss.wrapping_add(img.data[(y * img.w + xmin + x) * c + ch] as i32 * kkh[xx * kh + x]);
                    }
                    tmp.data[(yy * w + xx) * c + ch] = clip8(ss);
                }
            }
        }
        cur = tmp;
    }
    if need_v {
        let mut out = Img::new(w, h, c, 0);
        for yy in 0..h {
            let (ymin, n) = bv[yy];
            for xx in 0..w {
                for ch in 0..c {
                    let mut ss: i32 = 1 << (PRECISION_BITS - 1);
                    for y in 0..n {
                        ss = ss.wrapping_add(cur.data[((ymin + y) * w + xx) * c + ch] as i32 * kkv[yy * kv + y]);
                    }
                    out.data[(yy * w + xx) * c + ch] = clip8(ss);
                }
            }
        }
        cur = out;
    }
    cur
}

/// NEAREST: Geometry.c's ImagingScaleAffine, source coordinates stepped by repeated addition.
fn nearest(img: &Img, w: usize, h: usize) -> Img {
    let c = img.channels;
    let (ax, ay) = (img.w as f64 / w as f64, img.h as f64 / h as f64);
    let coord = |v: f64| if v < 0.0 { -1 } else { v as i64 };
    let mut xin = Vec::with_capacity(w);
    let mut xo = ax * 0.5;
    for _ in 0..w {
        xin.push(coord(xo));
        xo += ax;
    }
    let mut out = Img::new(w, h, c, 0);
    let mut yo = ay * 0.5;
    for y in 0..h {
        let yi = coord(yo);
        yo += ay;
        if yi < 0 || yi >= img.h as i64 {
            continue;
        }
        for (x, &xi) in xin.iter().enumerate() {
            if xi < 0 || xi >= img.w as i64 {
                continue;
            }
            let s = (yi as usize * img.w + xi as usize) * c;
            out.data[(y * w + x) * c..(y * w + x) * c + c].copy_from_slice(&img.data[s..s + c]);
        }
    }
    out
}
