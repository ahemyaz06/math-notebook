//! Reading a page's own text by rules: a port of 0.8.2.2's pdf_text_reader.py (reader.rs), and
//! the small page rules around it from notebook_core.py and checker.py (page numbers, running
//! heads, maths fonts). The page pipeline that uses them is in pipeline.rs.
mod reader;
pub mod reading_check;
mod tables;

pub use reader::{Equation, Figure, Reading, read_page};
pub use tables::VERSION;

fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python's str.splitlines().
pub fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' && it.peek().is_some_and(|&(_, n)| n == '\n') {
                it.next();
                end += 1;
            }
            start = end;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

fn ascii_digits(s: &str) -> bool {
    (1..=4).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

/// `\s*(?:page\s*)?(\d{1,4})\s*` in full: the number, or None.
fn lone_number(line: &str) -> Option<&str> {
    let t = line.trim_matches(py_isspace);
    let t = match t.get(..4) {
        Some(p) if p.eq_ignore_ascii_case("page") => t[4..].trim_start_matches(py_isspace),
        _ => t,
    };
    ascii_digits(t).then_some(t)
}

/// checker._RUNNING: a page number or a running head ("3.5 • Derivatives ... 243",
/// "Access for free at openstax.org").
fn running(line: &str) -> bool {
    if lone_number(line).is_some() || line.to_lowercase().contains("access for free at ") {
        return true;
    }
    let bullet = |c: char| c == '•' || c == '·';
    // \s*\d{1,4}\s+[\d.]*\s*[•·].*
    let t = line.trim_start_matches(py_isspace);
    let d = t.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=4).contains(&d) {
        let rest = &t[d..];
        if rest.starts_with(py_isspace) {
            let rest = rest.trim_start_matches(py_isspace).trim_start_matches(|c: char| c.is_ascii_digit() || c == '.').trim_start_matches(py_isspace);
            if rest.starts_with(bullet) {
                return true;
            }
        }
    }
    // .*[•·].*\s\d{1,4}\s*
    let t = line.trim_end_matches(py_isspace);
    let d = t.bytes().rev().take_while(u8::is_ascii_digit).count();
    if (1..=4).contains(&d) {
        let head = &t[..t.len() - d];
        if let Some(ws) = head.chars().last().filter(|&c| py_isspace(c)) {
            if head[..head.len() - ws.len_utf8()].contains(bullet) {
                return true;
            }
        }
    }
    false
}

/// checker.strip_page_numbers: page numbers and running heads off the first and last lines.
pub fn strip_page_numbers(pdf_text: &str) -> String {
    let mut lines = py_splitlines(pdf_text.trim_matches(py_isspace));
    while lines.last().is_some_and(|l| running(l)) {
        lines.pop();
    }
    while lines.first().is_some_and(|l| running(l)) {
        lines.remove(0);
    }
    lines.join("\n")
}

/// notebook_core.drop_page_number: a bare number on the first or last line of a reading, only
/// when the PDF's own text has it alone on its first or last line.
pub fn drop_page_number(markdown: &str, pdf_text: &str) -> String {
    let pdf_lines: Vec<&str> = py_splitlines(pdf_text.trim_matches(py_isspace)).into_iter().filter(|l| !l.trim_matches(py_isspace).is_empty()).collect();
    let mut numbers: Vec<&str> = vec![];
    for l in pdf_lines.first().into_iter().chain(pdf_lines.last()) {
        if let Some(n) = lone_number(l) {
            numbers.push(n);
        }
    }
    let mut lines = py_splitlines(markdown.trim_matches(py_isspace));
    for end_is_last in [true, false] {
        let line = if end_is_last { lines.last() } else { lines.first() };
        if let Some(n) = line.and_then(|l| lone_number(l)) {
            if numbers.contains(&n) {
                if end_is_last { lines.pop(); } else { lines.remove(0); }
            }
        }
    }
    lines.join("\n").trim_matches(py_isspace).to_string()
}

/// checker.has_math_fonts.
pub fn has_math_fonts<'a>(fontnames: impl IntoIterator<Item = &'a str>) -> bool {
    const NAMES: [&str; 11] = ["cmmi", "cmsy", "cmex", "cmbsy", "msam", "msbm", "eufm", "rsfs", "stix", "math", "symbol"];
    fontnames.into_iter().any(|f| {
        let f = f.to_lowercase();
        NAMES.iter().any(|n| f.contains(n))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_numbers_and_running_heads() {
        assert!(running("243") && running(" Page 12 ") && running("3.5 • Derivatives of Trigonometric Functions 243"));
        assert!(running("310 3 • Exercises") && running("Access for free at openstax.org") && !running("12345") && !running("x = 2"));
        assert_eq!(strip_page_numbers("12\nHello\nworld\n13\n"), "Hello\nworld");
        assert_eq!(drop_page_number("Text\n\n4", "Text\n4"), "Text");
        assert_eq!(drop_page_number("Text\n\n5", "Text\n4"), "Text\n\n5");
        assert_eq!(py_splitlines("a\r\nb\rc\n"), vec!["a", "b", "c"]);
    }
}
