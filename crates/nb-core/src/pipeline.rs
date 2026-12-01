//! Reading one page (notebook_core.process_page and friends). Pages are saved as
//! documents/<id>/pages/<n>.json in 0.8.2.2's record format.
use crate::{inspect, pdf, plumb, pyjson, store, text_reader, vector_graph};
use pdfium_render::prelude::*;
use serde_json::{Map, Value, json};
use text_reader::reading_check;
use std::path::PathBuf;
use std::sync::Mutex;

/// Bumped whenever the Rust page pipeline changes in a way 0.8.2.2's reader_version does not
/// show (pages read before the figure finder was ported have no graphs), so those pages are
/// read again. Saved as "rust_pipeline" in each page record.
pub const RUST_PIPELINE: i64 = 10; // 2: graphs and pictures; 3: typeset check; 4: picture models of VERSION 7; 5: VERSION 6's models again; 6: graphs without numbers to explore; 7: a caution for crowded pictures; 8: VERSION 7 models (0.9.1); 9: first reading with graph-scene's points (kept, markers, function first); 10: multiple-choice items one to a line in label order, tall braces, stacked fractions, accents
static PAGE_LOCK: Mutex<()> = Mutex::new(());
const PAGE_PIXELS: i32 = 1024;
/// Curves this small, outside any figure, on a page without maths fonts: formulas drawn as
/// shapes (OpenStax), which the text reader cannot read.
const DRAWN_MATH_SHAPES: usize = 40;
/// Share of dark pixels below which a page with no text is blank.
const BLANK_INK: f64 = 0.0001;

/// A saved page that is still valid, or None (not read yet, or read by another reader version).
pub fn load_page(id: &str, number: usize) -> Option<Value> {
    let path = store::page_path(id, number).ok()?;
    let text = {
        let _g = PAGE_LOCK.lock().unwrap();
        std::fs::read_to_string(path).ok()?
    };
    let page: Value = serde_json::from_str(&text).ok()?;
    if page.get("blank").and_then(Value::as_bool) == Some(true) {
        return Some(page);
    }
    let current = page.get("method").and_then(Value::as_str) == Some("text")
        && page.get("reader_version").and_then(Value::as_i64) == Some(text_reader::VERSION)
        && page.get("rust_pipeline").and_then(Value::as_i64) == Some(RUST_PIPELINE);
    current.then_some(page)
}

pub fn save_page(id: &str, record: &Value) -> Result<(), String> {
    let n = record["page"].as_u64().ok_or("page number missing")? as usize;
    let target = store::page_path(id, n)?;
    let tmp = target.with_extension("tmp");
    let _g = PAGE_LOCK.lock().unwrap();
    std::fs::write(&tmp, pyjson::dumps_indent1(record)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).map_err(|e| e.to_string())
}

/// notebook_core.page_check: text taken from the PDF itself has no copying errors; the
/// reader's own notes say where it was unsure.
fn page_check(notes: &[(usize, String)]) -> Value {
    let flags: Vec<Value> = notes
        .iter()
        .map(|(line, note)| json!({"line": line, "math": true, "message": format!("The text reader was unsure here: {note}. Compare with the PDF.")}))
        .collect();
    json!({"checked": true, "agreement": null, "flags": flags, "math_checked": true, "by": "text reader"})
}

/// Read one page (1-based) and save it. Returns the page record (0.8.2.2's process_page).
pub fn process_page(id: &str, number: usize, stage: &dyn Fn(&str)) -> Result<Value, String> {
    if let Some(cached) = load_page(id, number) {
        return Ok(cached);
    }
    let record = read_page_record(id, number, stage)?;
    save_page(id, &record)?;
    Ok(record)
}

/// A graph or picture found on a page (notebook_core.find_figures).
struct Found {
    bbox: [f64; 4],
    picture: String,
    /// The page's sentences (kept as page text), for a graph read exactly.
    prose: Option<Vec<[f64; 4]>>,
    exact: Option<Value>,
    embedded: bool,
}

/// `_contains`: the centre of `inner` is inside `outer`.
fn contains(outer: &[f64; 4], inner: &[f64; 4]) -> bool {
    let (cx, cy) = ((inner[0] + inner[2]) / 2.0, (inner[1] + inner[3]) / 2.0);
    outer[0] <= cx && cx <= outer[2] && outer[1] <= cy && cy <= outer[3]
}

const READER_DPI: f64 = 150.0;

/// Graphs and pictures on a page, top to bottom: the figure finder's boxes and the pictures
/// placed in the PDF. Graphs drawn with numbered axes are read exactly from the drawing. Each
/// gets its picture saved as pages/figure-<page>-<n>.png.
fn find_figures(source: &std::path::Path, index: usize, folder: &std::path::Path, page: &plumb::Page, initial_doctop: f64) -> Result<Vec<Found>, String> {
    use plumb::words;
    let candidates = inspect::inspect_page(source, index, page)?;
    let chars: Vec<words::WChar> = page.chars.iter().map(|c| words::WChar::of(c, initial_doctop)).collect();
    let page_words = words::extract_words(&chars, false);
    let (height, placed_raw) = pdf::placed_images(source, index)?;
    let big = |b: &[f64; 4]| b[2] - b[0] >= 40.0 && b[3] - b[1] >= 40.0;
    let as_box = |b: &[f64; 4]| [b[0] - 4.0, height - b[3] - 4.0, b[2] + 4.0, height - b[1] + 4.0];
    let mut pictures: Vec<[f64; 4]> = placed_raw.iter().filter(|(b, _)| big(b)).map(|(b, _)| as_box(b)).collect();
    let placed: Vec<([f64; 4], f64)> = placed_raw.iter().filter(|(b, _)| big(b)).map(|(b, px)| {
        let d = if *px != 0 { *px as f64 / (b[2] - b[0]) } else { READER_DPI / 72.0 };
        (as_box(b), 6f64.min(0.5f64.max(d)))
    }).collect();
    let mut boxes: Vec<([f64; 4], Option<Value>)> = vec![];
    for bbox in candidates {
        let exact = vector_graph::read_vector_graph(page, &chars, &page_words, bbox).ok().filter(|r| r["status"] == "exact");
        let inside: Vec<[f64; 4]> = pictures.iter().filter(|p| contains(&bbox, p)).copied().collect();
        if exact.is_none() && !inside.is_empty() {
            // A box around text and a picture: describe the picture, not the text.
            for p in inside {
                boxes.push((p, None));
                if let Some(i) = pictures.iter().position(|q| *q == p) {
                    pictures.remove(i);
                }
            }
            continue;
        }
        boxes.push((bbox, exact));
    }
    let rest: Vec<[f64; 4]> = pictures.iter().filter(|p| !boxes.iter().any(|(b, _)| contains(b, p))).copied().collect();
    boxes.extend(rest.into_iter().map(|p| (p, None)));
    boxes.sort_by(|a, b| a.0[1].partial_cmp(&b.0[1]).unwrap_or(std::cmp::Ordering::Equal));
    let mut prose: Option<Vec<[f64; 4]>> = None;
    let mut found = vec![];
    for (n, (bbox, exact)) in boxes.into_iter().enumerate() {
        let name = format!("figure-{}-{}.png", index + 1, n + 1);
        let density = placed.iter().filter(|(p, _)| contains(&bbox, p)).map(|(_, d)| *d).fold(None, |m: Option<f64>, d| Some(m.map_or(d, |m| m.max(d)))).unwrap_or(READER_DPI / 72.0);
        let side = (bbox[2] - bbox[0]).max(bbox[3] - bbox[1]);
        // A graph read exactly is drawn large for sighted helpers; a picture keeps its own pixels.
        let max_side = if exact.is_some() { 1400.0 } else { 1400f64.min(200f64.max(density * side)) };
        pdf::render_box(source, index, Some(bbox), max_side)?.save(folder.join(&name)).map_err(|e| e.to_string())?;
        if exact.is_some() && prose.is_none() {
            prose = Some(vector_graph::prose_boxes(&page_words));
        }
        let embedded = placed.iter().any(|(p, _)| contains(&bbox, p));
        found.push(Found { bbox, picture: name, prose: if exact.is_some() { prose.clone() } else { None }, exact, embedded });
    }
    Ok(found)
}

/// _mostly_text: a drawing that is really text (a framed theorem, or a ruled table).
fn mostly_text(page: &plumb::Page, bbox: &[f64; 4]) -> bool {
    let within = |x0: f64, top: f64, x1: f64, bottom: f64| {
        bbox[0] - 2.0 <= (x0 + x1) / 2.0 && (x0 + x1) / 2.0 <= bbox[2] + 2.0 && bbox[1] - 2.0 <= (top + bottom) / 2.0 && (top + bottom) / 2.0 <= bbox[3] + 2.0
    };
    let inside = page.chars.iter().filter(|c| within(c.x0, c.top, c.x1, c.bottom)).count();
    if inside > 40 {
        return true;
    }
    let lines: Vec<&plumb::Shape> = page.lines.iter().chain(page.rects.iter()).filter(|o| within(o.x0, o.top, o.x1, o.bottom)).collect();
    let upright = lines.iter().filter(|o| o.x1 - o.x0 <= 1.5).count();
    let flat = lines.iter().filter(|o| o.bottom - o.top <= 1.5).count();
    let curves = page.curves.iter().any(|o| within(o.x0, o.top, o.x1, o.bottom));
    inside >= 4 && upright >= 2 && flat >= 2 && !curves
}

const FIGURE_TYPES: [&str; 5] = ["coordinate_graph", "table", "diagram", "number_line", "other"];

/// figure_blocks: (line, type) of each [FIGURE ...] line.
fn figure_blocks(markdown: &str) -> Vec<(usize, String)> {
    let mut out = vec![];
    for (n, line) in text_reader::py_splitlines(markdown).into_iter().enumerate() {
        let s = line.trim_start();
        let Some(head) = s.get(..7) else { continue };
        if !head.eq_ignore_ascii_case("[FIGURE") || !s[7..].contains(']') {
            continue;
        }
        let rest = &s[7..];
        let mut kind = None;
        let after_ws = rest.trim_start();
        if after_ws.len() < rest.len() && after_ws.get(..5).is_some_and(|t| t.eq_ignore_ascii_case("type=")) {
            let v = after_ws[5..].strip_prefix('"').unwrap_or(&after_ws[5..]);
            let word: String = v.chars().take_while(|c| c.is_ascii_alphabetic() || *c == '_').collect();
            if !word.is_empty() {
                kind = Some(word.to_lowercase());
            }
        }
        let kind = kind.unwrap_or_else(|| "other".into());
        out.push((n, if FIGURE_TYPES.contains(&kind.as_str()) { kind } else { "other".into() }));
    }
    out
}

fn figure_record(line: usize, kind: &str, f: &Found) -> Value {
    match &f.exact {
        Some(exact) => json!({"line": line, "type": "coordinate_graph", "picture": f.picture, "numbers": {
            "status": "exact", "message": exact["message"], "summary": exact["summary"], "graph": exact}}),
        None => json!({"line": line, "type": kind, "picture": f.picture, "pending": true}),
    }
}

fn marker(f: &Found) -> &'static str {
    if f.exact.is_some() { "[FIGURE type=coordinate_graph]" } else { "[FIGURE type=other]" }
}

/// The record of one page, read now (the page's pictures are saved, the record is not).
pub fn read_page_record(id: &str, number: usize, stage: &dyn Fn(&str)) -> Result<Value, String> {
    let folder = store::document_dir(id)?;
    let source = folder.join("source.pdf");
    if number == 0 {
        return Err("Not found.".into());
    }
    let index = number - 1;
    // The page's characters and shapes, parsed once for the steps below.
    let parsed = parsed_page(&source, index);
    // Graphs and pictures: without the figure finder the page's text is still read.
    let found = match &parsed {
        Ok((page, doctop)) => find_figures(&source, index, &folder.join("pages"), page, *doctop).unwrap_or_default(),
        Err(_) => vec![],
    };
    // Tick labels inside exactly read graphs are checked by the graph reader instead.
    let skip: Vec<[f64; 4]> = found.iter().filter_map(|f| f.exact.as_ref()).map(|e| {
        let t = &e["text_box"];
        [0, 1, 2, 3].map(|i| t[i].as_f64().unwrap_or(0.0))
    }).collect();
    let keep: Vec<[f64; 4]> = found.iter().filter(|f| f.exact.is_some()).flat_map(|f| f.prose.clone().unwrap_or_default()).take(400).collect();
    let pdf_text = pdf::native_text(&source, index, &skip, &keep)?;
    let page = parsed.map(|(p, _)| p);
    let math_fonts: Option<bool> = page.as_ref().ok().map(|p| text_reader::has_math_fonts(p.chars.iter().map(|c| c.fontname.as_str())));
    let no_text = text_reader::strip_page_numbers(&pdf_text).trim().is_empty();
    if found.is_empty() && no_text && is_blank(&page_image_fresh(id, number, true)?)? {
        return Ok(json!({
            "page": number, "markdown": "This page is blank.", "pdf_text": pdf_text, "figures": [],
            "check": {"checked": true, "agreement": null, "flags": [], "reason": "blank page"},
            "seconds": 0, "has_text_layer": !pdf_text.trim().is_empty(), "blank": true,
        }));
    }
    stage("reading");
    let page = page?;
    // text_reader_can_read
    let why = if no_text {
        Some("no text")
    } else if math_fonts == Some(true) {
        None
    } else {
        let shapes = page.curves.iter()
            .filter(|c| c.bottom - c.top < 14.0 && c.x1 - c.x0 < 40.0 && !found.iter().any(|f| contains(&f.bbox, &[c.x0, c.top, c.x1, c.bottom])))
            .count();
        (shapes >= DRAWN_MATH_SHAPES).then_some("drawn maths")
    };
    if let Some(why) = why {
        // unreadable_page: its graphs and pictures are still given.
        let mut text = if why == "no text" {
            "This page has no text in the PDF (it is a scan or a picture), so its text cannot be read.".to_string()
        } else {
            "This page's formulas are drawn as shapes in the PDF, so its text cannot be read.".to_string()
        };
        if !found.is_empty() {
            text.push_str(" Its pictures and graphs follow.");
        }
        let mut lines = vec![text];
        let mut figures = vec![];
        for f in &found {
            lines.push(String::new());
            lines.push(marker(f).to_string());
            let kind = if f.exact.is_some() { "coordinate_graph" } else { "other" };
            figures.push(figure_record(lines.len() - 1, kind, f));
        }
        return Ok(json!({
            "page": number, "markdown": lines.join("\n"), "pdf_text": pdf_text, "figures": figures,
            "method": "text", "unreadable": why, "reader_version": text_reader::VERSION,
            "reader_notes": [], "has_text_layer": why != "no text", "seconds": 0,
            "check": {"checked": true, "agreement": null, "flags": [], "math_checked": true},
            "rust_pipeline": RUST_PIPELINE,
        }));
    }
    // read_by_text
    let started = std::time::Instant::now();
    // A drawing in a box full of text (a framed theorem, a ruled table) is left to the text reader.
    let kept: Vec<&Found> = found.iter().filter(|f| f.exact.is_some() || f.embedded || !mostly_text(&page, &f.bbox)).collect();
    let marks: Vec<text_reader::Figure> = kept.iter().map(|f| match &f.exact {
        Some(e) => text_reader::Figure {
            bbox: f.bbox, marker: marker(f).into(), keep: f.prose.clone().unwrap_or_default(),
            top: Some(e["text_box"][1].as_f64().unwrap_or(f.bbox[1]) + 14.0),
        },
        None => text_reader::Figure { bbox: f.bbox, marker: marker(f).into(), keep: vec![], top: None },
    }).collect();
    let mut result = text_reader::read_page(&page, &marks)?;
    // The typeset check (reading_check): each equation typeset again with Tectonic and compared
    // with the page; a reading near it that matches exactly replaces it.
    let has_equations = !result.equations.is_empty();
    let check_requested = has_equations && reading_check_available();
    let mut checked: Option<Map<String, Value>> = None;
    if check_requested {
        let results = reading_check::check_page(&page, &result.equations);
        result.markdown = reading_check::fix_markdown(&result.markdown, &result.equations, &results);
        let mut counts = Map::new();
        for (verdict, _) in &results {
            let n = counts.get(verdict).and_then(Value::as_u64).unwrap_or(0);
            counts.insert(verdict.clone(), json!(n + 1));
        }
        checked = Some(counts);
    }
    let before: Vec<&str> = result.markdown.split('\n').collect();
    let markdown = text_reader::drop_page_number(&result.markdown, &pdf_text);
    let after: Vec<&str> = markdown.split('\n').collect();
    let shift = before.iter().position(|l| *l == after[0]).unwrap_or(0);
    let mut order = result.figure_lines.clone();
    order.sort_by_key(|(_, line)| *line);
    let figures: Vec<Value> = figure_blocks(&markdown).into_iter().zip(order.iter())
        .map(|((line, kind), (n, _))| figure_record(line, &kind, kept[*n])).collect();
    let notes: Vec<(usize, String)> = result
        .notes
        .iter()
        .filter(|(line, _)| *line >= shift && line - shift < after.len())
        .map(|(line, note)| (line - shift, note.clone()))
        .collect();
    let seconds = (started.elapsed().as_secs_f64() * 100.0).round() / 100.0;
    let check = page_check(&notes);
    let mut record = json!({
        "page": number, "markdown": markdown, "pdf_text": pdf_text, "figures": figures,
        "method": "text", "reader_version": text_reader::VERSION,
        "reader_notes": notes.iter().map(|(l, n)| json!([l, n])).collect::<Vec<_>>(),
        "has_text_layer": true, "math_fonts": math_fonts, "seconds": seconds,
        "has_equations": has_equations,
    });
    let map = record.as_object_mut().unwrap();
    if check_requested {
        // A failed check still leaves a page the editor can load.
        map.insert("typeset_check_version".into(), json!(TYPESET_CHECK_VERSION));
    }
    if let Some(counts) = checked.filter(|c| !c.is_empty()) {
        map.insert("typeset_check".into(), Value::Object(counts));
    }
    map.insert("check".into(), check);
    map.insert("rust_pipeline".into(), json!(RUST_PIPELINE));
    Ok(record)
}

/// 0.8.2.2's TYPESET_CHECK_VERSION: corrections use the formula's exact position in the reading.
pub const TYPESET_CHECK_VERSION: i64 = 1;

/// reading_check_available: the "check readings" setting is on and Tectonic is found.
pub fn reading_check_available() -> bool {
    crate::settings::get("check_readings").as_bool().unwrap_or(false) && reading_check::find_tectonic().is_some()
}

thread_local! {
    /// The PDF last parsed on this thread (pages are read one after another, and parsing a
    /// whole 800-page book again for each page took most of the time). Fonts are kept across
    /// pages, as pdfminer's resource manager keeps them.
    static PARSED: std::cell::RefCell<Option<(PathBuf, std::time::SystemTime, u64, plumb::Document)>> = const { std::cell::RefCell::new(None) };
}

/// The parsed page and its place in the whole document (pdfplumber's initial_doctop).
fn parsed_page(source: &std::path::Path, index: usize) -> Result<(plumb::Page, f64), String> {
    let meta = std::fs::metadata(source).map_err(|e| e.to_string())?;
    let stamp = (meta.modified().map_err(|e| e.to_string())?, meta.len());
    PARSED.with(|cell| {
        let mut cell = cell.borrow_mut();
        let fresh = !matches!(&*cell, Some((p, t, n, _)) if p == source && (*t, *n) == stamp);
        if fresh {
            *cell = None;
            let bytes = std::fs::read(source).map_err(|e| e.to_string())?;
            *cell = Some((source.to_path_buf(), stamp.0, stamp.1, plumb::Document::load(&bytes)?));
        }
        let doc = &mut cell.as_mut().unwrap().3;
        let doctop = doc.initial_doctop(index)?;
        Ok((doc.page(index)?, doctop))
    })
}

/// is_blank_page's ink test: the share of pixels darker than 160 (Pillow's grey) is tiny.
fn is_blank(image: &std::path::Path) -> Result<bool, String> {
    let img = image::open(image).map_err(|e| e.to_string())?.into_rgb8();
    let total = (img.width() as u64 * img.height() as u64).max(1);
    let dark = img
        .pixels()
        .filter(|p| {
            let [r, g, b] = p.0;
            ((r as u32 * 19595 + g as u32 * 38470 + b as u32 * 7471 + 0x8000) >> 16) < 160
        })
        .count() as u64;
    Ok((dark as f64 / total as f64) < BLANK_INK)
}

/// A waiting picture read by the picture reader and written into its page.
/// 0.8.2.2's fill_figure: the page is already in the document with the picture's place marked;
/// the picture is read now and the result written into the page record (the editor fills it in).
pub fn fill_figure(id: &str, number: usize, line: i64) -> Result<(), String> {
    fill_figure_within(id, number, line, &|| None).map(|_| ())
}

/// How long a picture may take once its whole PDF has been read (the author's rule: while pages
/// are still being read a picture may take as long as it needs; after that 3 to 5 seconds, and
/// the user can try again with longer).
pub const PICTURE_TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
/// PICTURE_TIME_LIMIT, or MATH_NOTEBOOK_PICTURE_LIMIT_MS when set (tests make it tiny to see a
/// picture run out of time).
pub fn picture_time_limit() -> std::time::Duration {
    std::env::var("MATH_NOTEBOOK_PICTURE_LIMIT_MS").ok().and_then(|v| v.parse().ok())
        .map(std::time::Duration::from_millis).unwrap_or(PICTURE_TIME_LIMIT)
}
/// The longer time "Try again" gives a picture that ran out of time.
pub const PICTURE_RETRY_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);
/// What a figure that ran out of time says, as its "numbers" message.
pub const TIMED_OUT_MESSAGE: &str = "This picture could not be read in time.";

/// fill_figure with a time limit: `deadline` is asked about every tenth of a second while the
/// picture is read, and says when its time ends (None: no end yet). If the time ends first, the
/// picture reader is told to stop, and the figure is saved as not read in time: "pending" false,
/// "timed_out" true, and its "numbers" status "timed_out". Returns true if it ran out of time.
pub fn fill_figure_within(id: &str, number: usize, line: i64, deadline: &dyn Fn() -> Option<std::time::Instant>) -> Result<bool, String> {
    let path = store::page_path(id, number)?;
    let read_record = || -> Result<Value, String> {
        let _g = PAGE_LOCK.lock().unwrap();
        serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    };
    let record = read_record()?;
    let waiting = |f: &&Value| f.get("line").and_then(Value::as_i64) == Some(line) && f.get("pending").and_then(Value::as_bool) == Some(true);
    let Some(figure) = record["figures"].as_array().and_then(|fs| fs.iter().find(waiting)).cloned() else {
        return Ok(false);
    };
    let picture = store::document_dir(id)?.join("pages").join(figure["picture"].as_str().unwrap_or(""));
    let result = if crate::settings::get("read_picture_graphs").as_bool() != Some(false) {
        let numbers = match read_graph_numbers_within(&picture, deadline) {
            Ok(n) => n,
            Err(e) if e == crate::graph_reader::engine::STOPPED => {
                save_timed_out(id, number, line)?;
                return Ok(true);
            }
            Err(e) => json!({"status": "error", "message": format!("The picture reader failed: {e}")}),
        };
        let mut r = json!({"numbers": numbers, "picture_reader": crate::graph_reader::describe::READER_VERSION});
        let status = numbers["status"].as_str().unwrap_or("");
        if ["estimated", "no_axes", "no_scale"].contains(&status) {
            r["type"] = json!("coordinate_graph");
        } else if let Some(kind) = numbers.get("kind").and_then(Value::as_str) {
            let t = match kind {
                "number_line" => Some("number_line"),
                "several_graphs" => Some("coordinate_graph"),
                "too_many_lines" | "other_chart" | "not_graph" => Some("other"),
                _ => None,
            };
            if let Some(t) = t {
                r["type"] = json!(t);
            }
        }
        r
    } else {
        json!({"skipped": "Reading graphs in pictures is turned off in Tools > Settings, PDFs.", "picture_reader": "off"})
    };
    // read again: the page may have been saved meanwhile
    let mut record = read_record()?;
    if let Some(fs) = record["figures"].as_array_mut() {
        for f in fs.iter_mut() {
            if f.get("line").and_then(Value::as_i64) == Some(line) && f.get("pending").and_then(Value::as_bool) == Some(true) {
                for (k, v) in result.as_object().unwrap() {
                    f[k.as_str()] = v.clone();
                }
                f["pending"] = json!(false);
                if let Some(m) = f.as_object_mut() {
                    m.remove("timed_out");
                }
            }
        }
    }
    save_page(id, &record).map(|_| false)
}

/// A saved page record as it is on disk (whatever its version).
pub fn load_saved_page(id: &str, number: usize) -> Result<Value, String> {
    let path = store::page_path(id, number)?;
    let _g = PAGE_LOCK.lock().unwrap();
    serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// A waiting figure saved as not read in time (its place and picture are kept).
fn save_timed_out(id: &str, number: usize, line: i64) -> Result<(), String> {
    let mut record = load_saved_page(id, number)?;
    if let Some(fs) = record["figures"].as_array_mut() {
        for f in fs.iter_mut() {
            if f.get("line").and_then(Value::as_i64) == Some(line) && f.get("pending").and_then(Value::as_bool) == Some(true) {
                f["pending"] = json!(false);
                f["timed_out"] = json!(true);
                f["numbers"] = json!({"status": "timed_out", "message": TIMED_OUT_MESSAGE});
            }
        }
    }
    save_page(id, &record)
}

/// "Try again" on a figure that ran out of time: it is marked as waiting again (true if there
/// was one); the caller then reads it with a longer limit (Reader::retry_picture does both).
pub fn mark_waiting_again(id: &str, number: usize, line: i64) -> Result<bool, String> {
    let mut record = load_saved_page(id, number)?;
    let mut found = false;
    if let Some(fs) = record["figures"].as_array_mut() {
        for f in fs.iter_mut() {
            if f.get("line").and_then(Value::as_i64) == Some(line) && f.get("timed_out").and_then(Value::as_bool) == Some(true) {
                f["pending"] = json!(true);
                if let Some(m) = f.as_object_mut() {
                    m.remove("timed_out");
                    m.remove("numbers");
                }
                found = true;
            }
        }
    }
    if found {
        save_page(id, &record)?;
    }
    Ok(found)
}

/// The figures of a saved page that ran out of time: (line, picture file name).
pub fn timed_out_figures(record: &Value) -> Vec<(i64, String)> {
    record.get("figures").and_then(Value::as_array).into_iter().flatten()
        .filter(|f| f.get("timed_out").and_then(Value::as_bool) == Some(true))
        .map(|f| (f.get("line").and_then(Value::as_i64).unwrap_or(-1), f.get("picture").and_then(Value::as_str).unwrap_or("").to_string()))
        .collect()
}

/// The picture reader's models, loaded once; pictures are read one at a time.
/// (Shared, so a picture stopped for its time does not hold up the next one.)
static PICTURES: Mutex<Option<Result<std::sync::Arc<crate::graph_reader::engine::Models>, String>>> = Mutex::new(None);

/// read_graph_numbers: a picture read by the picture reader, as the notebook stores it.
pub fn read_graph_numbers(picture: &std::path::Path) -> Result<Value, String> {
    read_graph_image(&crate::graph_reader::open_flat(picture)?)
}

/// A graph from any picture (a screenshot pasted from the clipboard, a file): the picture
/// reader's result as a figure's "numbers" (status, message, summary, graph), the same record
/// fill_figure writes for a picture in a PDF. Reading a picture of a graph takes about a quarter
/// of a second; the models are loaded the first time (about half a second).
pub fn read_picture_bytes(bytes: &[u8]) -> Result<Value, String> {
    read_graph_image(&crate::graph_reader::flat_from_bytes(bytes)?)
}

fn picture_models() -> Result<std::sync::Arc<crate::graph_reader::engine::Models>, String> {
    use crate::graph_reader as gr;
    let mut models = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    if models.is_none() {
        let dir = gr::engine::models_dir().ok_or("The picture reader's models are missing.")?;
        *models = Some(gr::engine::Models::load(&dir).map(std::sync::Arc::new));
    }
    models.as_ref().unwrap().clone()
}

fn read_graph_image(img: &crate::pilresize::Img) -> Result<Value, String> {
    use crate::graph_reader as gr;
    let m = picture_models()?;
    let reading = gr::read(&m, img)?;
    Ok(gr::describe::for_notebook(&reading))
}

/// read_graph_numbers with a time limit (see fill_figure_within): Err(STOPPED) if the time
/// ended first. The picture is read on a thread of its own, which is told to stop and left to
/// finish by itself; nothing waits for it.
pub fn read_graph_numbers_within(picture: &std::path::Path, deadline: &dyn Fn() -> Option<std::time::Instant>) -> Result<Value, String> {
    let path = picture.to_path_buf();
    run_within(move || read_graph_numbers(&path), deadline)
}

/// How long a pasted picture may take (the window waits for it).
pub const PASTED_PICTURE_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// read_picture_bytes with a time limit (PASTED_PICTURE_LIMIT for a pasted picture). A picture
/// that runs out of time gives {"status": "timed_out", "message": TIMED_OUT_MESSAGE}, so the
/// caller is never held longer than `limit`.
pub fn read_picture_bytes_within(bytes: &[u8], limit: std::time::Duration) -> Result<Value, String> {
    let (bytes, end) = (bytes.to_vec(), std::time::Instant::now() + limit);
    match run_within(move || read_picture_bytes(&bytes), &|| Some(end)) {
        Err(e) if e == crate::graph_reader::engine::STOPPED => Ok(json!({"status": "timed_out", "message": TIMED_OUT_MESSAGE})),
        other => other,
    }
}

/// `job` (a picture being read) on a thread of its own, until it ends or `deadline` passes.
fn run_within(job: impl FnOnce() -> Result<Value, String> + Send + 'static, deadline: &dyn Fn() -> Option<std::time::Instant>) -> Result<Value, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    if deadline().is_some_and(|d| std::time::Instant::now() >= d) {
        return Err(crate::graph_reader::engine::STOPPED.into());
    }
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel();
    let flag = stop.clone();
    std::thread::Builder::new().name("picture".into()).spawn(move || {
        crate::graph_reader::engine::stop_when(flag);
        let _ = tx.send(job());
    }).map_err(|e| e.to_string())?;
    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(result) => return result,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err("The picture reader stopped.".into()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if deadline().is_some_and(|d| std::time::Instant::now() >= d) {
                    stop.store(true, Ordering::Relaxed);
                    return Err(crate::graph_reader::engine::STOPPED.into());
                }
            }
        }
    }
}

/// Loads the picture reader's models now (in the background at start), so the first pasted
/// picture does not wait for them.
pub fn warm_picture_reader() {
    let _ = read_graph_image(&crate::pilresize::Img::new(8, 8, 3, 255));
}

/// The picture of a page (long side 1024 pixels), drawn the first time it is asked for.
pub fn page_image(id: &str, number: usize) -> Result<PathBuf, String> {
    page_image_fresh(id, number, false)
}

/// The picture of a page; `fresh` draws it again even if it is there.
pub fn page_image_fresh(id: &str, number: usize, fresh: bool) -> Result<PathBuf, String> {
    let dir = store::document_dir(id)?;
    let image = dir.join("pages").join(format!("{number}.png"));
    if image.exists() && !fresh {
        return Ok(image);
    }
    pdf::with_pdfium(|p| {
        let doc = p
            .load_pdf_from_file(&dir.join("source.pdf"), None)
            .map_err(|_| "Not found.".to_string())?;
        if number == 0 || number > doc.pages().len() as usize {
            return Err("Not found.".into());
        }
        let page = doc
            .pages()
            .get((number - 1) as u16)
            .map_err(|e| e.to_string())?;
        let (w, h) = (page.width().value, page.height().value);
        // As pypdfium2 does: one scale for both sides, each size rounded up.
        let scale = PAGE_PIXELS as f32 / w.max(h);
        let config = PdfRenderConfig::new()
            .set_fixed_size((w * scale).ceil() as i32, (h * scale).ceil() as i32);
        let bitmap = page
            .render_with_config(&config)
            .map_err(|e| e.to_string())?;
        bitmap
            .as_image()
            .into_rgb8()
            .save(&image)
            .map_err(|e| e.to_string())?;
        Ok(image)
    })
}
