//! PDFium (Google's PDF library, the one in Chrome), loaded once from pdfium.dll.
//! PDFium is one library for the whole program and is not thread-safe, so there is exactly one
//! instance, and it can only be used through `with_pdfium`, which holds the lock (PDF_LOCK).
use pdfium_render::prelude::*;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

struct Shared(Pdfium);
// Safety: every use of the instance goes through `with_pdfium`, which holds PDF_LOCK.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

static PDFIUM: OnceLock<Result<Shared, String>> = OnceLock::new();
static PDF_LOCK: Mutex<()> = Mutex::new(());

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("MATH_NOTEBOOK_PDFIUM") {
        out.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("pdfium.dll"));
            out.push(dir.join("runtime").join("pdfium.dll"));
        }
    }
    // While developing: the workspace's runtime folder.
    #[cfg(debug_assertions)] // the developer's copy; never in a release build
    out.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../runtime/pdfium.dll"));
    out
}

fn load() -> Result<Shared, String> {
    for path in candidates() {
        if path.is_file() {
            if let Ok(b) = Pdfium::bind_to_library(&path) {
                return Ok(Shared(Pdfium::new(b)));
            }
        }
    }
    Err("The PDF reader (pdfium.dll) is missing.".to_string())
}

/// Run `f` with the program's PDFium, holding the PDF lock the whole time.
pub fn with_pdfium<R>(f: impl FnOnce(&Pdfium) -> Result<R, String>) -> Result<R, String> {
    let _guard = PDF_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let shared = PDFIUM.get_or_init(load).as_ref().map_err(|e| e.clone())?;
    f(&shared.0)
}

/// Number of pages, or a message saying why the PDF cannot be opened.
pub fn page_count(bytes: &[u8]) -> Result<usize, String> {
    with_pdfium(|p| {
        let doc = p.load_pdf_from_byte_slice(bytes, None).map_err(|_| {
            "This PDF could not be opened. It may be damaged or password-protected.".to_string()
        })?;
        Ok(doc.pages().len() as usize)
    })
}

/// Page 1 of a PDF in memory as a PNG, `width` pixels wide.
pub fn first_page_png(bytes: &[u8], width: i32) -> Result<Vec<u8>, String> {
    let image = with_pdfium(|p| {
        let doc = p.load_pdf_from_byte_slice(bytes, None).map_err(|e| e.to_string())?;
        let page = doc.pages().get(0).map_err(|e| e.to_string())?;
        let drawn = page.render_with_config(&PdfRenderConfig::new().set_target_width(width)).map_err(|e| e.to_string())?;
        Ok(drawn.as_image().into_rgb8())
    })?;
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// The PDF's own text of a page (0-based): PDFium's text in character order, with the
/// characters whose centre is inside one of
/// `skip_boxes` (x0, top, x1, bottom, in points from the top left) left out, unless inside one
/// of `keep_boxes`.
pub fn native_text(path: &std::path::Path, index: usize, skip_boxes: &[[f64; 4]], keep_boxes: &[[f64; 4]]) -> Result<String, String> {
    with_pdfium(|p| {
        let b = p.bindings();
        let doc = b.FPDF_LoadDocument(&path.to_string_lossy(), None);
        if doc.is_null() {
            return Err("This PDF could not be opened. It may be damaged or password-protected.".into());
        }
        let page = b.FPDF_LoadPage(doc, index as i32);
        if page.is_null() {
            b.FPDF_CloseDocument(doc);
            return Err("Not found.".into());
        }
        let text = b.FPDFText_LoadPage(page);
        // pypdfium2's get_text_range: leading and trailing characters PDFium leaves out of its
        // text are skipped first (pdfium bug 2079), then FPDFText_GetText.
        let range = |index: i32, count: i32| -> String {
            let (mut c0, mut c1) = (index, index + count - 1);
            let (mut l, mut r) = (0, 0);
            let (t0, t1) = loop {
                if c0 > c1 {
                    return String::new();
                }
                let t0 = b.FPDFText_GetTextIndexFromCharIndex(text, c0);
                if t0 == -1 {
                    c0 += 1;
                    l += 1;
                    continue;
                }
                let t1 = b.FPDFText_GetTextIndexFromCharIndex(text, c1);
                if t1 == -1 {
                    c1 -= 1;
                    r += 1;
                    continue;
                }
                break (t0, t1);
            };
            let mut buf = vec![0u16; (t1 + 2 - t0).max(1) as usize];
            let n = b.FPDFText_GetText(text, index + l, count - l - r, buf.as_mut_ptr());
            let n = (n.max(1) - 1) as usize;
            char::decode_utf16(buf[..n.min(buf.len())].iter().copied()).filter_map(Result::ok).collect()
        };
        let count = b.FPDFText_CountChars(text);
        let out = if skip_boxes.is_empty() {
            range(0, count)
        } else {
            let height = b.FPDF_GetPageHeightF(page) as f64;
            let within = |bx: &[f64; 4], x: f64, y: f64| bx[0] <= x && x <= bx[2] && bx[1] <= y && y <= bx[3];
            let mut kept = String::new();
            for i in 0..count {
                let (mut left, mut right, mut bottom, mut top) = (0.0, 0.0, 0.0, 0.0);
                b.FPDFText_GetCharBox(text, i, &mut left, &mut right, &mut bottom, &mut top);
                let (cx, cy) = ((left + right) / 2.0, height - (bottom + top) / 2.0);
                if right > left && skip_boxes.iter().any(|bx| within(bx, cx, cy)) && !keep_boxes.iter().any(|bx| within(bx, cx, cy)) {
                    continue;
                }
                kept.push_str(&range(i, 1));
            }
            kept
        };
        b.FPDFText_ClosePage(text);
        b.FPDF_ClosePage(page);
        b.FPDF_CloseDocument(doc);
        Ok(out)
    })
}

/// A page drawn as pypdfium2's `page.render(scale=..., crop=...).to_pil().convert('RGB')` draws
/// it, so the pictures match the Python reader's pixel for pixel: PDFium's 3-byte BGR bitmap,
/// filled white, annotations drawn, no other flags (forms are not drawn: PDFium's form support
/// is never started). `crop` is (left, bottom, right, top)
/// in points cut off; each is rounded up after scaling, as pypdfium2 does.
pub fn render_scaled(path: &std::path::Path, index: usize, scale: f64, crop: [f64; 4]) -> Result<image::RgbImage, String> {
    with_pdfium(|p| {
        let b = p.bindings();
        let doc = b.FPDF_LoadDocument(&path.to_string_lossy(), None);
        if doc.is_null() {
            return Err("This PDF could not be opened. It may be damaged or password-protected.".into());
        }
        let page = b.FPDF_LoadPage(doc, index as i32);
        if page.is_null() {
            b.FPDF_CloseDocument(doc);
            return Err("Not found.".into());
        }
        let (pw, ph) = (b.FPDF_GetPageWidthF(page) as f64, b.FPDF_GetPageHeightF(page) as f64);
        let (src_w, src_h) = ((pw * scale).ceil() as i32, (ph * scale).ceil() as i32);
        let c: Vec<i32> = crop.iter().map(|v| (v * scale).ceil() as i32).collect();
        let (w, h) = (src_w - c[0] - c[2], src_h - c[1] - c[3]);
        let result = if w < 1 || h < 1 {
            Err("Crop exceeds page dimensions".to_string())
        } else {
            let stride = w * 3;
            let mut buf = vec![0u8; (stride * h) as usize];
            let bitmap = b.FPDFBitmap_CreateEx(w, h, 2 /* FPDFBitmap_BGR */, buf.as_mut_ptr() as *mut std::ffi::c_void, stride);
            b.FPDFBitmap_FillRect(bitmap, 0, 0, w, h, 0xFFFF_FFFF);
            b.FPDF_RenderPageBitmap(bitmap, page, -c[0], -c[3], src_w, src_h, 0, 0x01 /* FPDF_ANNOT */);
            b.FPDFBitmap_Destroy(bitmap);
            let mut img = image::RgbImage::new(w as u32, h as u32);
            for (i, px) in img.pixels_mut().enumerate() {
                let k = i * 3;
                *px = image::Rgb([buf[k + 2], buf[k + 1], buf[k]]);
            }
            Ok(img)
        };
        b.FPDF_ClosePage(page);
        b.FPDF_CloseDocument(doc);
        result
    })
}

/// The page's size in points as pypdfium2's get_size gives it (PDFium's float sizes).
pub fn page_size(path: &std::path::Path, index: usize) -> Result<(f64, f64), String> {
    with_pdfium(|p| {
        let b = p.bindings();
        let doc = b.FPDF_LoadDocument(&path.to_string_lossy(), None);
        if doc.is_null() {
            return Err("This PDF could not be opened. It may be damaged or password-protected.".into());
        }
        let page = b.FPDF_LoadPage(doc, index as i32);
        let out = if page.is_null() { Err("Not found.".to_string()) } else { Ok((b.FPDF_GetPageWidthF(page) as f64, b.FPDF_GetPageHeightF(page) as f64)) };
        if !page.is_null() {
            b.FPDF_ClosePage(page);
        }
        b.FPDF_CloseDocument(doc);
        out
    })
}

/// pdf_inspector's PdfInspector.render: the page, or the box (x0, top, x1, bottom in points), with
/// its longer side `max_side` pixels (at most 6 pixels a point).
pub fn render_box(path: &std::path::Path, index: usize, bbox: Option<[f64; 4]>, max_side: f64) -> Result<image::RgbImage, String> {
    let (w, h) = page_size(path, index)?;
    let b = bbox.unwrap_or([0.0, 0.0, w, h]);
    let crop = [b[0], h - b[3], w - b[2], b[1]];
    let scale = (max_side / (b[2] - b[0]).max(b[3] - b[1])).min(6.0);
    render_scaled(path, index, scale, crop)
}

/// Pictures placed on page `index`, as pypdfium2's get_objects(filter=[IMAGE], max_depth=3)
/// finds them: (left, bottom, right, top) as PDFium gives them (32-bit floats), and the width
/// in pixels (0 if PDFium cannot say). Also the page's height. Err where PDFium fails to locate
/// one (the caller then finds no figures on the page).
pub fn placed_images(path: &std::path::Path, index: usize) -> Result<(f64, Vec<([f64; 4], u32)>), String> {
    with_pdfium(|p| {
        let b = p.bindings();
        let doc = b.FPDF_LoadDocument(&path.to_string_lossy(), None);
        if doc.is_null() {
            return Err("This PDF could not be opened.".into());
        }
        let page = b.FPDF_LoadPage(doc, index as i32);
        if page.is_null() {
            b.FPDF_CloseDocument(doc);
            return Err("Not found.".into());
        }
        let height = b.FPDF_GetPageHeightF(page) as f64;
        let mut out = vec![];
        let mut failed = false;
        let n = b.FPDFPage_CountObjects(page);
        let mut todo: std::collections::VecDeque<_> = (0..n).map(|i| (b.FPDFPage_GetObject(page, i), 0usize)).collect();
        // Depth first, in order: a form's objects come right after it.
        while let Some((obj, level)) = todo.pop_front() {
            let kind = b.FPDFPageObj_GetType(obj);
            if kind == 3 {
                let (mut l, mut bo, mut r, mut t) = (0f32, 0f32, 0f32, 0f32);
                if b.FPDFPageObj_GetBounds(obj, &mut l, &mut bo, &mut r, &mut t) == 0 {
                    failed = true;
                    break;
                }
                let (mut w, mut h) = (0u32, 0u32);
                let px = if b.FPDFImageObj_GetImagePixelSize(obj, &mut w, &mut h) != 0 { w } else { 0 };
                out.push(([l as f64, bo as f64, r as f64, t as f64], px));
            }
            if kind == 5 && level < 2 {
                let k = b.FPDFFormObj_CountObjects(obj);
                for i in (0..k.max(0)).rev() {
                    todo.push_front((b.FPDFFormObj_GetObject(obj, i as _), level + 1));
                }
            }
        }
        b.FPDF_ClosePage(page);
        b.FPDF_CloseDocument(doc);
        if failed { Err("Failed to locate pageobject.".into()) } else { Ok((height, out)) }
    })
}
