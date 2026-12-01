//! The document's text laid out with exactly one glyph per character.
//!
//! egui lays text out with harfrust (a Rust port of HarfBuzz, the shaper browsers use). egui's
//! caret, its selection, and the lines the document gives screen readers all count on one glyph
//! per character: the tenth glyph is the tenth character. HarfBuzz can give a character more
//! than one glyph, and egui keeps them all:
//! - a combining mark (an accent, a variation selector) at the very start of a piece of text it
//!   shapes has nothing to sit on, so HarfBuzz draws a dotted circle (◌) as its base: one glyph
//!   more;
//! - a font may draw an accented letter as the letter and its accent (Cambria, the maths font,
//!   draws "é" as two glyphs).
//!
//! egui then counts one character too many, and every place after it is one character off.
//! Heard by the author (2026-11-30): in an imported PDF one line began with two variation
//! selectors (left over from the PDF's big curly brackets). After that line NVDA read "P", then
//! "roblem 15", for the line "Problem 15": every line given to NVDA began one character late,
//! and the caret could land one character off too.
//!
//! So the document is laid out and its glyphs counted. Only when the count is wrong are the
//! sections (stretches of one look) that are wrong drawn again with stand-ins, in up to three
//! tries: a mark that begins a piece as the dotted circle itself (what HarfBuzz draws there
//! anyway); then an accented letter as its plain letter ("e"); last, anything else outside plain
//! ASCII as "?". The text does not change, only what is drawn: NVDA reads the text, and an
//! equation's typed form is see-through under its typeset picture.
//!
//! Speed: the count is one pass over the rows (a few hundred in a long document) and one over the
//! characters, a small part of a frame. The rest happens only for a text that needs it, and egui
//! keeps every layout in its cache.

use eframe::egui::Galley;
use eframe::egui::text::{ByteIndex, LayoutJob, LayoutSection};
use std::sync::Arc;
use unicode_general_category::{GeneralCategory, get_general_category};

/// HarfBuzz's base for a mark that has nothing to sit on: ◌.
pub const DOTTED_CIRCLE: char = '\u{25CC}';

/// How many characters the galley's rows stand for: one per glyph, and one per line break.
pub fn glyph_chars(galley: &Galley) -> usize {
    galley.rows.iter().map(|r| r.char_count_including_newline().0).sum()
}

/// A combining mark (an accent, a variation selector): drawn on the character before it.
fn is_mark(c: char) -> bool {
    matches!(get_general_category(c), GeneralCategory::NonspacingMark | GeneralCategory::SpacingMark | GeneralCategory::EnclosingMark)
}

/// The plain letter of an accented one ("e" for "é"), when that is plain ASCII.
fn plain_letter(c: char) -> Option<char> {
    let mut first = None;
    unicode_normalization::char::decompose_canonical(c, |d| {
        first.get_or_insert(d);
    });
    first.filter(|d| *d != c && d.is_ascii())
}

/// What a character of a wrong section is drawn as, at each try (each keeps the ones before):
/// first a mark that begins a piece egui shapes becomes ◌; then an accented letter its plain
/// letter; last anything outside plain ASCII "?", which is one glyph in any font.
fn stand_in(c: char, begins_piece: bool, attempt: usize) -> Option<char> {
    match attempt {
        0 => (begins_piece && is_mark(c)).then_some(DOTTED_CIRCLE),
        1 => plain_letter(c),
        _ => (!c.is_ascii()).then_some('?'),
    }
}

/// Lays `job` out with `lay` (egui's own layout) so that each character has exactly one glyph.
/// Nearly always the first layout already does, and it is given back as it is.
pub fn lay_out(job: LayoutJob, lay: impl Fn(LayoutJob) -> Arc<Galley>) -> Arc<Galley> {
    let chars = job.text.chars().count();
    let mut galley = lay(job);
    for attempt in 0..3 {
        if glyph_chars(&galley) == chars {
            break;
        }
        let wrong = wrong_sections(&galley.job, &galley, &lay);
        let Some(again) = redrawn(&galley.job, &wrong, attempt) else { break };
        galley = lay(again);
    }
    galley
}

/// For each paragraph of `text` (the pieces between line breaks): whether the galley has a
/// different number of glyphs for it than it has characters.
fn wrong_paragraphs(text: &str, galley: &Galley) -> Vec<bool> {
    let mut glyphs = vec![0usize];
    for row in &galley.rows {
        *glyphs.last_mut().unwrap() += row.glyphs.len();
        if row.ends_with_newline {
            glyphs.push(0);
        }
    }
    text.split('\n').enumerate().map(|(i, p)| glyphs.get(i) != Some(&p.chars().count())).collect()
}

/// For each section of `job`: whether egui gives it the wrong number of glyphs. egui shapes
/// each section on its own, so a section of a wrong paragraph is laid out alone to find out.
fn wrong_sections(job: &LayoutJob, galley: &Galley, lay: &impl Fn(LayoutJob) -> Arc<Galley>) -> Vec<bool> {
    let paragraphs = wrong_paragraphs(&job.text, galley);
    // where each paragraph starts, in bytes
    let starts: Vec<usize> = std::iter::once(0).chain(job.text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    let paragraph_of = |byte: usize| starts.partition_point(|s| *s <= byte).saturating_sub(1);
    job.sections
        .iter()
        .map(|s| {
            let (a, b) = (s.byte_range.start.0, s.byte_range.end.0.min(job.text.len()));
            if a >= b || !(paragraph_of(a)..=paragraph_of(b - 1)).any(|p| paragraphs.get(p) == Some(&true)) {
                return false;
            }
            let text = &job.text[a..b];
            let alone = LayoutJob {
                text: text.to_string(),
                sections: vec![LayoutSection { leading_space: 0.0, byte_range: ByteIndex(0)..ByteIndex(text.len()), format: s.format.clone() }],
                ..Default::default()
            };
            glyph_chars(&lay(alone)) != text.chars().count()
        })
        .collect()
}

/// `job` with stand-ins drawn (see `stand_in`) in the wrong sections. A stand-in can take another
/// number of bytes than the character it stands for, so the sections (byte ranges of the text)
/// move with the text. None when sections overlap (egui's own jobs never do).
fn redrawn(job: &LayoutJob, wrong: &[bool], attempt: usize) -> Option<LayoutJob> {
    let mut order: Vec<usize> = (0..job.sections.len()).collect();
    order.sort_by_key(|&i| job.sections[i].byte_range.start.0);
    let mut text = String::with_capacity(job.text.len() + 8);
    let mut ranges = vec![(0usize, 0usize); job.sections.len()];
    let mut copied = 0usize; // bytes of the old text dealt with so far
    for &i in &order {
        let (a, b) = (job.sections[i].byte_range.start.0, job.sections[i].byte_range.end.0.min(job.text.len()));
        if a < copied || a > b {
            return None;
        }
        text.push_str(&job.text[copied..a]);
        let start = text.len();
        // egui shapes each section on its own, and each line of it
        let mut begins = true;
        for c in job.text[a..b].chars() {
            let drawn = if wrong.get(i) == Some(&true) { stand_in(c, begins, attempt).unwrap_or(c) } else { c };
            text.push(drawn);
            begins = c == '\n';
        }
        ranges[i] = (start, text.len());
        copied = b;
    }
    text.push_str(&job.text[copied..]);
    let mut out = job.clone();
    for (s, (a, b)) in out.sections.iter_mut().zip(ranges) {
        s.byte_range = ByteIndex(a)..ByteIndex(b);
    }
    out.text = text;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Color32, FontFamily, FontId, text::TextFormat};

    /// Runs `f` inside a frame of a window that is never shown, with the notebook's own fonts
    /// (Segoe UI for text and Cambria for maths, as the document is drawn).
    fn with_fonts(f: impl FnOnce(&egui::Ui)) {
        let ctx = egui::Context::default();
        crate::app::set_fonts(&ctx);
        let mut f = Some(f);
        for _ in 0..4 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                // (the fonts set are in use from the next frame)
                let ready = ui.ctx().fonts(|fs| fs.families().iter().any(|fam| *fam == FontFamily::Name("maths".into())));
                if ready && let Some(f) = f.take() {
                    f(ui);
                }
            });
            out.textures_delta.clear(); // (nothing is drawn)
        }
        assert!(f.is_none(), "the fonts never became ready");
    }

    const MATHS: &str = "maths";
    const TEXT: &str = "";

    /// One section from each cut to the next, each in the maths font (as equations are drawn) or
    /// the text font (`TEXT`), one family per section in turn.
    fn job(text: &str, cuts: &[usize], families: &[&str]) -> LayoutJob {
        let mut job = LayoutJob { text: text.to_string(), ..Default::default() };
        let mut edges: Vec<usize> = cuts.to_vec();
        edges.insert(0, 0);
        edges.push(text.len());
        for (k, w) in edges.windows(2).enumerate() {
            let family = if families[k % families.len()] == MATHS { FontFamily::Name(MATHS.into()) } else { FontFamily::Proportional };
            job.sections.push(LayoutSection {
                leading_space: 0.0,
                byte_range: ByteIndex(w[0])..ByteIndex(w[1]),
                format: TextFormat { font_id: FontId::new(19.0, family), color: Color32::BLACK, ..Default::default() },
            });
        }
        job
    }

    /// Where each row starts, counted the way egui and the document count: one per glyph.
    fn row_starts(g: &Galley) -> Vec<usize> {
        let mut at = 0;
        g.rows
            .iter()
            .map(|r| {
                let s = at;
                at += r.char_count_including_newline().0;
                s
            })
            .collect()
    }

    /// Where each line of `text` starts (no line is wide enough to wrap here).
    fn line_starts(text: &str) -> Vec<usize> {
        let mut out = vec![0];
        out.extend(text.chars().enumerate().filter(|(_, c)| *c == '\n').map(|(i, _)| i + 1));
        out
    }

    #[test]
    fn a_line_that_begins_with_marks_keeps_one_glyph_per_character() {
        // the Exam Three Review's line in problem 1(c): two variation selectors, then the words
        // (an equation, so in the maths font); and a line of text that begins with an accent
        let text = "i. x in pi/2\n\u{fe03}\u{fe03} iv. x in {0, pi}\nProblem 15\n\u{301}accent first";
        let chars = text.chars().count();
        for family in [MATHS, TEXT] {
            with_fonts(|ui| {
                let lay = |j: LayoutJob| ui.fonts_mut(|f| f.layout_job(j));
                // what egui does by itself: a glyph too many on each line that begins with marks
                let plain = lay(job(text, &[], &[family]));
                assert!(glyph_chars(&plain) > chars, "{family:?}: egui counted {} for {chars} characters: it no longer adds a glyph here", glyph_chars(&plain));
                let fixed = lay_out(job(text, &[], &[family]), lay);
                assert_eq!(glyph_chars(&fixed), chars, "{family:?}");
                assert_eq!(row_starts(&fixed), line_starts(text), "{family:?}: every line starts where the text says");
                // drawn: the circle where the marks began, everything else as it was
                assert_eq!(fixed.job.text, "i. x in pi/2\n\u{25cc}\u{fe03} iv. x in {0, pi}\nProblem 15\n\u{25cc}accent first", "{family:?}");
            });
        }
    }

    #[test]
    fn a_mark_that_starts_a_section_is_drawn_on_a_circle_and_the_sections_follow() {
        // a section that starts with a combining acute: egui shapes each section on its own, so
        // the accent has nothing to sit on there
        let text = "ab x\u{301}yz\nnext";
        let cut = "ab x".len();
        let chars = text.chars().count();
        with_fonts(|ui| {
            let lay = |j: LayoutJob| ui.fonts_mut(|f| f.layout_job(j));
            assert!(glyph_chars(&lay(job(text, &[cut], &[TEXT]))) > chars, "egui adds a glyph for the accent");
            let fixed = lay_out(job(text, &[cut], &[TEXT]), lay);
            assert_eq!(glyph_chars(&fixed), chars);
            assert_eq!(row_starts(&fixed), line_starts(text));
            // the circle takes 3 bytes where the accent took 2: the sections moved with it
            let j = &fixed.job;
            let section = |k: usize| &j.text[j.sections[k].byte_range.start.0..j.sections[k].byte_range.end.0];
            assert_eq!((section(0), section(1)), ("ab x", "\u{25cc}yz\nnext"));
        });
    }

    #[test]
    fn an_accented_letter_in_the_maths_font_is_drawn_as_its_plain_letter() {
        // Cambria draws "é" as two glyphs (the letter and its accent): in an equation's typed
        // form (see-through under the typeset picture) it is drawn "e"; text around it, in the
        // text font, keeps its accents
        let text = "caf\u{e9} na\u{ef}ve, then x = caf\u{e9} na\u{ef}ve\nnext line";
        let cut = "caf\u{e9} na\u{ef}ve, then ".len();
        let chars = text.chars().count();
        with_fonts(|ui| {
            let lay = |j: LayoutJob| ui.fonts_mut(|f| f.layout_job(j));
            let plain = lay(job(text, &[cut], &[TEXT, MATHS]));
            assert!(glyph_chars(&plain) > chars, "Cambria draws an accented letter as two glyphs");
            let fixed = lay_out(job(text, &[cut], &[TEXT, MATHS]), lay);
            assert_eq!(glyph_chars(&fixed), chars);
            assert_eq!(row_starts(&fixed), line_starts(text));
            assert_eq!(fixed.job.text, "caf\u{e9} na\u{ef}ve, then x = cafe naive\nnext line");
        });
    }

    #[test]
    fn ordinary_text_and_maths_are_left_as_they_are() {
        // maths signs, Greek, accented letters in the text font: one glyph each, nothing redrawn
        let text = "f(x) = x^2 \u{2212} 4, \u{3c0} \u{2264} \u{221e}, \u{2209} \u{2260}\ncaf\u{e9} na\u{ef}ve e\u{301}t\u{e9}\n";
        let cut = text.find('\n').unwrap() + 1;
        with_fonts(|ui| {
            let lay = |j: LayoutJob| ui.fonts_mut(|f| f.layout_job(j));
            let g = lay_out(job(text, &[cut], &[MATHS, TEXT]), lay);
            assert_eq!(glyph_chars(&g), text.chars().count());
            assert_eq!(g.job.text, text, "nothing was drawn in place of anything");
        });
    }
}
