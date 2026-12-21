//! The Windows clipboard with HTML ("HTML Format", as Word, Edge and Chrome put it there), so
//! equations, headings, lists and tables survive copy and paste between programs.

/// The HTML fragment on the clipboard, if there is one.
pub fn read_html() -> Option<String> {
    if crate::outside::testing() {
        return crate::outside::COPIED.lock().unwrap().as_ref().map(|c| c.0.clone()).filter(|h| !h.is_empty());
    }
    #[cfg(windows)]
    {
        win::read_html()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// The plain text on the clipboard.
pub fn read_text() -> Option<String> {
    if crate::outside::testing() {
        return crate::outside::COPIED.lock().unwrap().as_ref().map(|c| c.1.clone());
    }
    #[cfg(windows)]
    {
        win::read_text()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// The picture on the clipboard as file bytes the picture reader can open: PNG when a program
/// put one there ("PNG"), otherwise Windows' bitmap (CF_DIB) as a BMP file.
pub fn read_image() -> Option<Vec<u8>> {
    if crate::outside::testing() {
        return None;
    }
    #[cfg(windows)]
    {
        win::read_image()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// A Windows bitmap (CF_DIB: a BITMAPINFOHEADER, maybe colour masks or a palette, then the
/// pixels) with the 14-byte BMP file header in front, so it reads as a .bmp file.
pub fn dib_to_bmp(dib: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |i: usize| dib.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let u16_at = |i: usize| dib.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let header = u32_at(0)? as usize;
    if header < 12 || header > dib.len() {
        return None;
    }
    let (bits, compression, used) = if header >= 40 { (u16_at(14)? as usize, u32_at(16)?, u32_at(32)? as usize) } else { (u16_at(10)? as usize, 0, 0) };
    // colour masks after a plain 40-byte header (BI_BITFIELDS 3, BI_ALPHABITFIELDS 6)
    let masks = if header == 40 && compression == 3 {
        12
    } else if header == 40 && compression == 6 {
        16
    } else {
        0
    };
    let entry = if header >= 40 { 4 } else { 3 };
    let palette = if bits <= 8 { (if used > 0 { used } else { 1 << bits }) * entry } else { used * entry };
    let offset = 14 + header + masks + palette;
    let mut out = Vec::with_capacity(14 + dib.len());
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((14 + dib.len()) as u32).to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(offset as u32).to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

/// Put both HTML and its plain text on the clipboard.
pub fn write(html: &str, text: &str) -> bool {
    if crate::outside::testing() {
        *crate::outside::COPIED.lock().unwrap() = Some((html.into(), text.into()));
        return true;
    }
    #[cfg(windows)]
    {
        win::write(html, text)
    }
    #[cfg(not(windows))]
    {
        let _ = (html, text);
        false
    }
}

/// The CF_HTML wrapper around a fragment (offsets count UTF-8 bytes).
pub fn cf_html(fragment: &str) -> String {
    let head = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let pre = "<html><body>\r\n<!--StartFragment-->";
    let post = "<!--EndFragment-->\r\n</body></html>";
    let start_html = head.len();
    let start_frag = start_html + pre.len();
    let end_frag = start_frag + fragment.len();
    let end_html = end_frag + post.len();
    format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_frag:010}\r\nEndFragment:{end_frag:010}\r\n{pre}{fragment}{post}"
    )
}

/// The fragment inside CF_HTML.
pub fn fragment_of(cf: &str) -> Option<String> {
    let num = |key: &str| -> Option<usize> {
        let i = cf.find(key)? + key.len();
        cf[i..].split(['\r', '\n']).next()?.trim().parse().ok()
    };
    if let (Some(a), Some(b)) = (num("StartFragment:"), num("EndFragment:"))
        && a <= b
        && b <= cf.len()
        && cf.is_char_boundary(a)
        && cf.is_char_boundary(b)
    {
        return Some(cf[a..b].to_string());
    }
    let a = cf.find("<!--StartFragment-->")? + "<!--StartFragment-->".len();
    let b = cf.find("<!--EndFragment-->")?;
    (a <= b).then(|| cf[a..b].to_string())
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;

    fn html_format() -> u32 {
        let name: Vec<u16> = "HTML Format".encode_utf16().chain([0]).collect();
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }

    fn open() -> bool {
        for _ in 0..10 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }

    fn get(format: u32) -> Option<Vec<u8>> {
        unsafe {
            if IsClipboardFormatAvailable(format) == 0 {
                return None;
            }
            let h = GetClipboardData(format);
            if h.is_null() {
                return None;
            }
            let p = GlobalLock(h as _) as *const u8;
            if p.is_null() {
                return None;
            }
            let size = GlobalSize(h as _);
            let bytes = std::slice::from_raw_parts(p, size).to_vec();
            GlobalUnlock(h as _);
            Some(bytes)
        }
    }

    pub fn read_html() -> Option<String> {
        if !open() {
            return None;
        }
        let bytes = get(html_format());
        unsafe { CloseClipboard() };
        let bytes = bytes?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        super::fragment_of(&String::from_utf8_lossy(&bytes[..end]))
    }

    pub fn read_image() -> Option<Vec<u8>> {
        const CF_DIB: u32 = 8;
        if !open() {
            return None;
        }
        let name: Vec<u16> = "PNG".encode_utf16().chain([0]).collect();
        let png = get(unsafe { RegisterClipboardFormatW(name.as_ptr()) });
        let dib = if png.is_none() { get(CF_DIB) } else { None };
        unsafe { CloseClipboard() };
        png.or_else(|| super::dib_to_bmp(&dib?))
    }

    pub fn read_text() -> Option<String> {
        if !open() {
            return None;
        }
        let bytes = get(CF_UNICODETEXT);
        unsafe { CloseClipboard() };
        let bytes = bytes?;
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
        Some(String::from_utf16_lossy(&units).replace("\r\n", "\n"))
    }

    fn put(format: u32, bytes: &[u8]) -> bool {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if h.is_null() {
                return false;
            }
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            GlobalUnlock(h);
            !SetClipboardData(format, h as _).is_null()
        }
    }

    pub fn write(html: &str, text: &str) -> bool {
        if !open() {
            return false;
        }
        unsafe { EmptyClipboard() };
        let mut cf = super::cf_html(html).into_bytes();
        cf.push(0);
        let mut utf16: Vec<u8> = text.replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(|u| u.to_le_bytes()).collect();
        utf16.shrink_to_fit();
        let ok = put(html_format(), &cf) & put(CF_UNICODETEXT, &utf16);
        unsafe { CloseClipboard() };
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_windows_bitmap_reads_as_a_bmp_file() {
        // a 3 by 2 picture as BMP, its file header taken off (what CF_DIB holds), then put back
        let img = image::RgbImage::from_fn(3, 2, |x, y| image::Rgb([x as u8 * 80, y as u8 * 200, 7]));
        let mut bmp = Vec::new();
        image::DynamicImage::ImageRgb8(img.clone()).write_to(&mut std::io::Cursor::new(&mut bmp), image::ImageFormat::Bmp).unwrap();
        let back = dib_to_bmp(&bmp[14..]).unwrap();
        assert_eq!(&back[..14], &bmp[..14], "the same file header");
        assert_eq!(image::load_from_memory(&back).unwrap().to_rgb8(), img);
    }

    #[test]
    fn cf_html_offsets_point_at_the_fragment() {
        let f = "<p>x <b>ü</b></p>";
        let cf = cf_html(f);
        assert_eq!(fragment_of(&cf).unwrap(), f);
    }
}
