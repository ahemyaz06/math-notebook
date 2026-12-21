//! The picture reader: graphs that are pictures (not drawings) read by three small networks and
//! rules: checker -> pixel finder -> axis numbers -> rules -> the same description as an exact
//! graph, with the numbers marked as estimates.
pub mod engine;

use crate::pilresize::{Filter, Img, resize};

/// common.letterbox: the picture kept in proportion inside a square of `size`, padded white.
/// Returns (square, scale, dx, dy).
pub fn letterbox(img: &Img, size: usize, filter: Filter) -> (Img, f64, usize, usize) {
    let s = size as f64 / img.w.max(img.h) as f64;
    let nw = ((img.w as f64 * s).round_ties_even() as usize).max(1);
    let nh = ((img.h as f64 * s).round_ties_even() as usize).max(1);
    let mut out = Img::new(size, size, img.channels, if img.channels == 3 { 255 } else { 0 });
    let (dx, dy) = ((size - nw) / 2, (size - nh) / 2);
    out.paste(&resize(img, nw, nh, filter), dx as i64, dy as i64);
    (out, s, dx, dy)
}

/// The network input for an RGB square: (value / 127.5 - 1), channels first.
pub fn to_input(img: &Img) -> Vec<f32> {
    let n = img.w * img.h;
    let mut x = vec![0f32; 3 * n];
    for i in 0..n {
        for c in 0..3 {
            x[c * n + i] = img.data[i * 3 + c] as f32 / 127.5f32 - 1.0;
        }
    }
    x
}

fn softmax_f32(z: &[f32]) -> Vec<f32> {
    let m = z.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let e: Vec<f32> = z.iter().map(|v| (v - m).exp()).collect();
    let s: f32 = e.iter().sum();
    e.iter().map(|v| v / s).collect()
}

/// PictureReader.kind: the checker's probability for each kind of picture (rounded to 3 places).
pub fn kind(models: &engine::Models, img: &Img) -> Result<Vec<(String, f64)>, String> {
    let (bx, ..) = letterbox(img, 224, Filter::Bilinear);
    let out = models.checker.run(&[1, 3, 224, 224], to_input(&bx))?;
    let p = softmax_f32(&out[0].1);
    Ok(models.checker_classes().into_iter().zip(p).map(|(c, v)| (c, format!("{:.3}", v as f64).parse().unwrap())).collect())
}

/// picture.flat: the picture in RGB as a person sees it, see-through parts on white (Pillow's
/// alpha_composite onto an opaque white page, with its integer arithmetic).
pub fn open_flat(path: &std::path::Path) -> Result<Img, String> {
    // the format is taken from the file's first bytes, not from its name (a PNG saved as .jpg opens)
    let reader = image::ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string())?;
    flat(reader.decode().map_err(|e| e.to_string())?)
}

/// open_flat for a picture's file bytes (PNG, JPEG, BMP, GIF...), as they come off the clipboard.
pub fn flat_from_bytes(bytes: &[u8]) -> Result<Img, String> {
    flat(image::load_from_memory(bytes).map_err(|_| "This is not a picture the notebook can open.".to_string())?)
}

fn flat(dynimg: image::DynamicImage) -> Result<Img, String> {
    if !dynimg.color().has_alpha() {
        return Ok(Img::from_rgb(&dynimg.to_rgb8()));
    }
    let rgba = dynimg.to_rgba8();
    let mut out = Img::new(rgba.width() as usize, rgba.height() as usize, 3, 255);
    const P: u32 = 7;
    let div255 = |a: u32| ((a >> 8) + a) >> 8;
    for (i, px) in rgba.pixels().enumerate() {
        let [r, g, b, a] = px.0.map(|v| v as u32);
        if a == 0 {
            continue; // the white page
        }
        let blend = 255 * (255 - a);
        let outa255 = a * 255 + blend;
        let coef1 = a * 255 * 255 * (1 << P) / outa255;
        let coef2 = 255 * (1 << P) - coef1;
        for (k, v) in [r, g, b].into_iter().enumerate() {
            let t = v * coef1 + 255 * coef2;
            out.data[i * 3 + k] = (div255(t + (0x80 << P)) >> P) as u8;
        }
    }
    Ok(out)
}

/// picture.MAX_SIDE: very large pictures are made smaller first (never enlarged).
pub const MAX_SIDE: f64 = 800.0;

/// picture.fit: the long side at most MAX_SIDE, made smaller with Lanczos.
pub fn fit(img: &Img) -> Img {
    let k = MAX_SIDE / img.w.max(img.h) as f64;
    if k >= 1.0 || (k - 1.0).abs() < 1e-6 {
        return img.clone();
    }
    let w = ((img.w as f64 * k).round_ties_even() as usize).max(1);
    let h = ((img.h as f64 * k).round_ties_even() as usize).max(1);
    resize(img, w, h, Filter::Lanczos)
}

pub mod describe;
pub mod first;
pub mod numbers;
pub mod pixels;
pub mod rules;
pub mod second;

/// What a kind of picture is called in a sentence (picture.KIND_WORDS).
fn kind_words(kind: &str) -> &'static str {
    match kind {
        "several_graphs" => "several graphs side by side",
        "number_line" => "a number line",
        "other_chart" => "a chart or diagram that is not a graph of a function (a bar chart, a direction field)",
        "not_graph" => "a picture that is not a graph",
        _ => "something other than a graph",
    }
}

/// PictureReader.read: the checker, the pixel finder, the axis numbers and the rules.
pub fn read(models: &engine::Models, picture: &Img) -> Result<serde_json::Value, String> {
    use serde_json::{Map, Value, json};
    let img = fit(picture);
    let kinds = kind(models, &img)?;
    let mut best = &kinds[0];
    for k in &kinds[1..] {
        if k.1 > best.1 {
            best = k;
        }
    }
    let scores: Map<String, Value> = kinds.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    if best.0 != "graph" && best.0 != "blank_grid" {
        return Ok(json!({"status": "not_a_graph", "kind": best.0, "kind_scores": scores,
            "message": if best.0 == "not_graph" { "This picture does not look like a graph, so it was not read.".to_string() } else { format!("This picture looks like {}, so it was not read as a graph.", kind_words(&best.0)) }}));
    }
    let size = pixels::pixel_size(img.w, img.h, models.pixel_size());
    let (seg, marks) = pixels::predict(models, size, &img)?;
    engine::check_stop()?;
    let labels = numbers::axis_labels(models, &img, &seg)?;
    engine::check_stop()?;
    let mut res = rules::read(&seg, &marks, &labels, &img);
    engine::check_stop()?;
    // graph-scene's scene of the picture, built once: the first reading's points and the second
    // opinion both read from it
    let base = if res.get("status").and_then(Value::as_str) == Some("estimated") { first::scene_of(&img, &seg, &marks, &labels)? } else { None };
    first::apply(base.as_ref(), &mut res);
    engine::check_stop()?;
    second::apply(models, &img, size, base.as_ref(), &mut res)?;
    if describe::close_pair(&Value::Object(res.clone())) {
        // crowded: its numbers are said, with a caution first (describe::CAUTION)
        res.insert("crowded".into(), json!(true));
    }
    res.insert("kind_scores".into(), Value::Object(scores));
    res.insert("axis_numbers_read".into(), json!(labels.iter().map(|l| json!({"text": l.text, "value": format!("{:.4}", l.value).parse::<f64>().unwrap() + 0.0})).collect::<Vec<_>>()));
    Ok(Value::Object(res))
}

/// A picture given as RGBA pixels (the Windows clipboard's) as PNG file bytes.
pub fn rgba_to_png(w: usize, h: usize, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba.to_vec()).ok_or("The picture on the clipboard could not be read.")?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}
