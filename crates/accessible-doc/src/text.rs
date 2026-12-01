//! Text units without Windows: where characters, words, lines, paragraphs and formatting runs
//! begin and end. Positions are indexes into the document's characters (Rust `char`s).
//!
//! Speed: the places where lines, paragraphs and formatting runs begin are worked out once, when
//! the text is made (one pass over the characters), and kept sorted. Each later question ("where
//! does the next line start?", "which paragraph is this?") is then a binary search: about 17
//! comparisons in a text of 100,000 characters, where a walk over the characters took up to
//! 100,000 steps. Words are still found by walking, but a word is short.
use crate::{Content, Span, Style, Unit};
use std::collections::BTreeMap;
use std::ops::Range;

/// One change to a text: at `start`, `removed` characters were replaced by `inserted` characters.
/// Typing a letter removes 0 and inserts 1; Backspace removes 1 and inserts 0.
///
/// It says where a place in the old text is in the new one, so that what was marked before the
/// change (a selection a screen reader remembers, a span, an object, a label) can follow it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edit {
    pub start: usize,
    pub removed: usize,
    pub inserted: usize,
}

impl Edit {
    /// The one change that turns `old` into `new`: what lies between the beginning they share
    /// and the end they share. None when they are the same.
    ///
    /// Speed: one walk from each end, so it grows with the length of the text; a text of
    /// 100,000 characters takes well under a millisecond.
    pub fn between(old: &[char], new: &[char]) -> Option<Edit> {
        if old == new {
            return None;
        }
        let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let most = old.len().min(new.len()) - prefix;
        let suffix = old.iter().rev().zip(new.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
        Some(Edit { start: prefix, removed: old.len() - prefix - suffix, inserted: new.len() - prefix - suffix })
    }

    /// Where the start of a range is after the change. (A start inside what was removed moves
    /// to just after what was put in its place.)
    pub fn start_after(&self, p: usize) -> usize {
        if p <= self.start {
            p
        } else if p >= self.start + self.removed {
            p - self.removed + self.inserted
        } else {
            self.start + self.inserted
        }
    }

    /// Where the end of a range is after the change. (An end inside what was removed, or right
    /// at its end, moves to where the removed text began: a range over exactly the removed text
    /// becomes empty.)
    pub fn end_after(&self, p: usize) -> usize {
        if p <= self.start {
            p
        } else if p > self.start + self.removed {
            p - self.removed + self.inserted
        } else {
            self.start
        }
    }

    /// Where a range is after the change. An empty range stays empty.
    pub fn range_after(&self, range: Range<usize>) -> Range<usize> {
        if range.start >= range.end {
            let p = self.end_after(range.start);
            return p..p;
        }
        let a = self.start_after(range.start);
        a..self.end_after(range.end).max(a)
    }
}

/// A style with nothing set, for text that no span covers.
static PLAIN: Style = Style {
    bold: false,
    italic: false,
    underline: false,
    strikethrough: false,
    superscript: false,
    subscript: false,
    font: None,
    size: None,
    color: None,
    background: None,
    language: None,
    spelling_error: false,
    grammar_error: false,
};

/// The text of the document as characters, plus what the units need to know about it.
pub struct Text {
    pub chars: Vec<char>,
    /// Character ranges of the embedded objects that are child elements, sorted by start. They
    /// never overlap: an object that overlaps an earlier one (or lies inside it) is left out, and
    /// so is an empty one. Its characters are still text.
    pub objects: Vec<(usize, usize)>,
    /// For each entry of `objects`, its index in `Content::objects`.
    pub object_index: Vec<usize>,
    /// Where each visual line starts (always includes 0). Without a layout: each paragraph.
    pub line_starts: Vec<usize>,
    /// Where each paragraph starts (always includes 0): after each line break.
    pub paragraph_starts: Vec<usize>,
    /// The formatting runs, by where each starts: every run has one style throughout, and two
    /// neighbours differ. Empty when the content has no spans.
    pub runs: Vec<(usize, Style)>,
    /// Lines and paragraphs together: every place a line can start.
    line_bounds: Vec<usize>,
    /// Every place a formatting run can start: paragraphs, objects' edges, style changes.
    format_bounds: Vec<usize>,
    /// The heading level of a paragraph (by its number, from 0).
    headings: BTreeMap<usize, u8>,
    /// The tables, by where they start; none overlaps another (one that would is left out).
    pub tables: Vec<TableSpans>,
}

/// A table as screen readers get it: its cells as (start, end) row by row, kept inside the text.
#[derive(Clone, Debug, PartialEq)]
pub struct TableSpans {
    pub rows: Vec<Vec<(usize, usize)>>,
    /// From the first cell's start to the last cell's end.
    pub span: (usize, usize),
    /// As many as the longest row has cells.
    pub columns: usize,
}

/// Whether an element over `(s, e)` is inside the range `(a, b)`, wholly or in part. An empty
/// element (an empty table cell) is inside when its place is, before the range's end.
pub fn overlaps((s, e): (usize, usize), (a, b): (usize, usize)) -> bool {
    if s == e { a <= s && s < b } else { s < b && e > a }
}

fn table_spans(tables: &[crate::Table], n: usize) -> Vec<TableSpans> {
    let mut out: Vec<TableSpans> = tables
        .iter()
        .filter_map(|t| {
            let rows: Vec<Vec<(usize, usize)>> = t.rows.iter().map(|r| r.iter().map(|c| (c.start.min(n), c.end.min(n).max(c.start.min(n)))).collect()).collect();
            let all = rows.iter().flatten();
            let start = all.clone().map(|c| c.0).min()?;
            let end = all.map(|c| c.1).max()?;
            let columns = rows.iter().map(|r| r.len()).max().unwrap_or(0);
            Some(TableSpans { rows, span: (start, end), columns })
        })
        .collect();
    out.sort_by_key(|t| t.span);
    let mut free_from = 0;
    out.retain(|t| {
        let keep = t.span.0 >= free_from;
        if keep {
            free_from = t.span.1.max(t.span.0 + 1);
        }
        keep
    });
    out
}

impl Text {
    pub fn new(content: &Content, line_starts: Option<Vec<usize>>) -> Text {
        let chars: Vec<char> = content.text.chars().collect();
        let n = chars.len();
        // the objects in the order of the text; of two that start together the longer is first
        let mut all: Vec<(usize, usize, usize)> = content.objects.iter().enumerate()
            .map(|(i, o)| (o.range.start.min(n), o.range.end.min(n), i)).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
        let (mut objects, mut object_index) = (Vec::new(), Vec::new());
        let mut free_from = 0;
        for (s, e, i) in all {
            if e > s && s >= free_from {
                objects.push((s, e));
                object_index.push(i);
                free_from = e;
            }
        }
        let paragraph_starts = paragraph_starts(&chars);
        // A layout whose lines do not all begin after a line break (every paragraph starts a
        // line) is out of step with the text: it counted characters another way, so its lines
        // are not used, and each paragraph is one line. (An app's drawing that counted one
        // glyph too many made every later line start one character late, and NVDA read "P",
        // then "roblem 15": the notebook, 2026-11-30.)
        let mut starts = match line_starts {
            Some(lines) if layout_fits(&lines, &paragraph_starts, n) => lines,
            _ => paragraph_starts.clone(),
        };
        starts.retain(|s| *s <= n);
        if starts.first() != Some(&0) {
            starts.insert(0, 0);
        }
        starts.sort();
        starts.dedup();
        let runs = build_runs(&content.spans, n);
        let mut line_bounds: Vec<usize> = starts.iter().chain(&paragraph_starts).copied().collect();
        line_bounds.sort();
        line_bounds.dedup();
        let mut format_bounds: Vec<usize> = paragraph_starts.iter().copied()
            .chain(objects.iter().flat_map(|(s, e)| [*s, *e]))
            .chain(runs.iter().map(|(s, _)| *s))
            .collect();
        format_bounds.sort();
        format_bounds.dedup();
        let headings = content.headings.iter().map(|h| (h.paragraph, h.level)).collect();
        let tables = table_spans(&content.tables, n);
        Text { chars, objects, object_index, line_starts: starts, paragraph_starts, runs, line_bounds, format_bounds, headings, tables }
    }

    /// The table that holds all of `a..b` (its place in `tables`).
    pub fn table_holding(&self, a: usize, b: usize) -> Option<usize> {
        let t = self.tables.partition_point(|t| t.span.0 <= a).checked_sub(1)?;
        (b <= self.tables[t].span.1).then_some(t)
    }

    /// The cell that holds all of `a..b`: table, row and column. A place where one cell ends
    /// and the next begins (no separator between them) belongs to the first.
    pub fn cell_holding(&self, a: usize, b: usize) -> Option<(usize, usize, usize)> {
        let t = self.table_holding(a, b)?;
        self.tables[t].rows.iter().enumerate().find_map(|(r, row)| row.iter().position(|(s, e)| *s <= a && b <= *e).map(|c| (t, r, c)))
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// The object whose range contains character `i` (its place in `objects`).
    pub fn object_at(&self, i: usize) -> Option<usize> {
        let k = self.objects.partition_point(|(s, _)| *s <= i).checked_sub(1)?;
        (i < self.objects[k].1).then_some(k)
    }

    fn object_starts_at(&self, pos: usize) -> bool {
        self.objects.binary_search_by(|(s, _)| s.cmp(&pos)).is_ok()
    }

    fn object_ends_at(&self, pos: usize) -> bool {
        // (they do not overlap, so their ends are in order too)
        self.objects.binary_search_by(|(_, e)| e.cmp(&pos)).is_ok()
    }

    /// The number of the paragraph that character `i` is in (from 0).
    pub fn paragraph_of(&self, i: usize) -> usize {
        self.paragraph_starts.partition_point(|s| *s <= i.min(self.len())).saturating_sub(1)
    }

    /// The heading level of paragraph `p`, when it is a heading.
    pub fn heading_level(&self, p: usize) -> Option<u8> {
        self.headings.get(&p).copied()
    }

    /// The style of character `i` (of the last character, at the very end).
    pub fn style_at(&self, i: usize) -> &Style {
        match self.runs.partition_point(|(s, _)| *s <= i).checked_sub(1) {
            Some(k) => &self.runs[k].1,
            None => &PLAIN,
        }
    }

    /// The sorted list of the places where `unit` can start, for the units that have one.
    fn bounds(&self, unit: Unit) -> Option<&[usize]> {
        match unit {
            Unit::Paragraph => Some(&self.paragraph_starts),
            Unit::Line => Some(&self.line_bounds),
            Unit::Format => Some(&self.format_bounds),
            _ => None,
        }
    }

    /// Whether `pos` is a boundary of `unit` (the start of one).
    pub fn is_boundary(&self, pos: usize, unit: Unit) -> bool {
        let n = self.len();
        if pos == 0 || pos >= n {
            return true;
        }
        if let Some(list) = self.bounds(unit) {
            return list.binary_search(&pos).is_ok();
        }
        match unit {
            Unit::Character => true,
            Unit::Word => {
                if self.chars[pos - 1] == '\n' || self.object_starts_at(pos) {
                    return true;
                }
                // An object is one word, and like any word it keeps the spaces (or the line
                // break) after it: a line break of its own was a word NVDA said as "line feed".
                if self.object_ends_at(pos) {
                    return !self.chars[pos].is_whitespace();
                }
                if self.object_at(pos).is_some() {
                    return false; // inside an object, which is one word
                }
                // A word is a run of letters and digits, or one other mark, with the spaces after it.
                let (a, b) = (self.chars[pos - 1], self.chars[pos]);
                if b.is_whitespace() {
                    return false;
                }
                if a.is_whitespace() {
                    return true;
                }
                !(a.is_alphanumeric() && b.is_alphanumeric())
            }
            _ => false, // the document and the page: only the two ends
        }
    }

    /// The next boundary after `pos` (at most the end).
    pub fn next_boundary(&self, pos: usize, unit: Unit) -> usize {
        let n = self.len();
        if let Some(list) = self.bounds(unit) {
            return list.get(list.partition_point(|s| *s <= pos)).copied().unwrap_or(n).min(n);
        }
        let mut p = pos + 1;
        while p < n && !self.is_boundary(p, unit) {
            p += 1;
        }
        p.min(n)
    }

    /// The boundary before `pos` (at least 0).
    pub fn prev_boundary(&self, pos: usize, unit: Unit) -> usize {
        if pos == 0 {
            return 0;
        }
        if let Some(list) = self.bounds(unit) {
            return list.partition_point(|s| *s < pos).checked_sub(1).map(|k| list[k]).unwrap_or(0);
        }
        let mut p = pos - 1;
        while p > 0 && !self.is_boundary(p, unit) {
            p -= 1;
        }
        p
    }

    /// The unit that contains `pos`: [start, end). At the very end, the last unit.
    pub fn enclosing(&self, pos: usize, unit: Unit) -> (usize, usize) {
        let n = self.len();
        if matches!(unit, Unit::Document | Unit::Page) || n == 0 {
            return (0, n);
        }
        let pos = pos.min(n);
        // An empty last line (the text ends with a line break and the caret is after it): the
        // unit there is empty. A screen reader then says "blank". (It was given the line above,
        // so after Enter at the end, and on the last line, NVDA read the line above again: the
        // author, 2026-11-29.)
        if pos == n && self.chars[n - 1] == '\n' {
            return (n, n);
        }
        let start = if pos == n { self.prev_boundary(n, unit) } else if self.is_boundary(pos, unit) { pos } else { self.prev_boundary(pos, unit) };
        (start, self.next_boundary(start, unit))
    }

    /// Moves `pos` by `count` units (negative: back). Returns the new place and how many units it moved.
    pub fn move_by(&self, pos: usize, unit: Unit, count: i32) -> (usize, i32) {
        let n = self.len();
        let mut p = pos.min(n);
        let mut moved = 0;
        if count > 0 {
            while moved < count && p < n {
                p = self.next_boundary(p, unit);
                moved += 1;
            }
        } else {
            while moved > count && p > 0 {
                p = self.prev_boundary(p, unit);
                moved -= 1;
            }
        }
        (p, moved)
    }

    pub fn slice(&self, start: usize, end: usize) -> String {
        let n = self.len();
        self.chars[start.min(n)..end.min(n).max(start.min(n))].iter().collect()
    }
}

/// The formatting runs of a text of `n` characters: the spans cut at every place one of them
/// starts or ends, each piece with the styles of all the spans over it laid on top of each other
/// in the order they were given, and equal neighbours joined. No spans: no runs.
///
/// Speed: the spans are sorted once, then the text is walked from left to right keeping a small
/// list of the spans that are open at that place. The work grows with the number of spans (times
/// how many overlap at one place), not with the length of the text.
fn build_runs(spans: &[Span], n: usize) -> Vec<(usize, Style)> {
    if spans.is_empty() {
        return Vec::new();
    }
    let mut by_start: Vec<(usize, usize, usize)> = spans.iter().enumerate()
        .map(|(i, s)| (s.range.start.min(n), s.range.end.min(n), i))
        .filter(|(a, b, _)| b > a).collect();
    by_start.sort();
    let mut cuts: Vec<usize> = by_start.iter().flat_map(|(a, b, _)| [*a, *b]).chain([0, n]).collect();
    cuts.sort();
    cuts.dedup();
    let mut runs: Vec<(usize, Style)> = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new(); // (the span's number, where it ends)
    let mut next = 0;
    for &cut in &cuts {
        open.retain(|(_, end)| *end > cut);
        while next < by_start.len() && by_start[next].0 == cut {
            open.push((by_start[next].2, by_start[next].1));
            next += 1;
        }
        if cut >= n && n > 0 {
            break;
        }
        open.sort();
        let mut style = Style::default();
        for (i, _) in &open {
            style.lay_over(&spans[*i].style);
        }
        if runs.last().map(|(_, last)| *last != style).unwrap_or(true) {
            runs.push((cut, style));
        }
    }
    runs
}

/// Whether an object (os..oe) is a child of the text range a..b: it lies inside the range, or
/// the range is not empty and starts where the object starts. With `on_first_character` off, a
/// range of one character only has the object if the object is that one character.
///
/// An object that starts inside the range and runs on past its end is a child too: an equation
/// that wraps onto the next line belongs to the line it starts on, and is said there. (It was a
/// child of neither line, so a screen reader read its typed form on both.) The line it ends on
/// does not have it, so it is said once.
pub fn is_child_of_range((os, oe): (usize, usize), (a, b): (usize, usize), on_first_character: bool) -> bool {
    oe > os && ((os >= a && oe <= b) || (b > a && os == a && (on_first_character || b - a > 1)) || (a < os && os < b && b < oe))
}

/// Whether a layout's line starts begin a line at every paragraph inside the text (of `n`
/// characters). Speed: a binary search for each paragraph, in lines sorted once.
fn layout_fits(lines: &[usize], paragraphs: &[usize], n: usize) -> bool {
    let mut sorted = lines.to_vec();
    sorted.sort_unstable();
    paragraphs.iter().filter(|p| **p > 0 && **p < n).all(|p| sorted.binary_search(p).is_ok())
}

fn paragraph_starts(chars: &[char]) -> Vec<usize> {
    let mut out = vec![0];
    for (i, c) in chars.iter().enumerate() {
        if *c == '\n' {
            out.push(i + 1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Object, ObjectKind};

    fn doc() -> Text {
        // "Find f(x) = x^2.\nThe answer is here."  with the equation "f(x) = x^2" as an object
        let text = "Find f(x) = x^2.\nThe answer is here.";
        let content = Content {
            text: text.into(),
            objects: vec![Object { range: 5..15, kind: ObjectKind::Math { mathml: "<math/>".into() }, name: "f of x equals x squared".into() }],
            ..Default::default()
        };
        Text::new(&content, None)
    }

    #[test]
    fn which_ranges_have_an_object() {
        use super::is_child_of_range as child;
        let eq = (5, 10); // an equation of five characters at 5
        // a line or word around it, or starting at it: always
        for first in [true, false] {
            assert!(child(eq, (0, 20), first) && child(eq, (5, 10), first) && child(eq, (5, 7), first), "{first}");
            assert!(!child(eq, (6, 7), first) && !child(eq, (0, 5), first) && !child(eq, (5, 5), first) && !child(eq, (11, 12), first));
        }
        // its first character alone: only when asked for (NVDA then says the whole equation)
        assert!(child(eq, (5, 6), true));
        assert!(!child(eq, (5, 6), false));
        // an equation of one character is inside its one-character range either way
        assert!(child((5, 6), (5, 6), false));
        // an equation that wraps: the line it starts on has it, the line it ends on does not
        for first in [true, false] {
            assert!(child(eq, (0, 7), first) && child(eq, (4, 9), first), "{first}");
            assert!(!child(eq, (7, 12), first) && !child(eq, (9, 30), first) && !child(eq, (6, 9), first), "{first}");
        }
    }

    #[test]
    fn words_lines_and_objects() {
        let t = doc();
        assert_eq!(t.enclosing(0, Unit::Word), (0, 5)); // "Find " with its space
        assert_eq!(t.enclosing(7, Unit::Word), (5, 15)); // the equation is one word
        assert_eq!(t.slice(15, t.next_boundary(15, Unit::Word)), ".\n"); // a word keeps the space (here the line break) after it
        assert_eq!(t.enclosing(3, Unit::Line), (0, 17)); // the line with its line break
        assert_eq!(t.slice(17, t.enclosing(20, Unit::Line).1), "The answer is here.");
        assert_eq!(t.enclosing(8, Unit::Format), (5, 15));
        assert_eq!(t.enclosing(2, Unit::Format), (0, 5));
        assert_eq!(t.enclosing(9, Unit::Character), (9, 10));
        assert_eq!(t.object_at(9), Some(0));
        assert_eq!(t.object_at(15), None);
        assert_eq!(t.move_by(0, Unit::Word, 2), (15, 2));
        assert_eq!(t.move_by(t.len(), Unit::Line, -1), (17, -1));
        assert_eq!(t.move_by(17, Unit::Line, -5), (0, -1));
        assert_eq!(t.enclosing(t.len(), Unit::Line), (17, t.len()));
        assert_eq!(t.enclosing(0, Unit::Document), (0, t.len()));
    }

    #[test]
    fn an_object_keeps_the_spaces_after_it_as_any_word_does() {
        let object = |range| Object { range, kind: ObjectKind::Math { mathml: "<math/>".into() }, name: "x".into() };
        // "Start x end." with x an equation: Start | x | end | .
        let t = Text::new(&Content { text: "Start x end.".into(), objects: vec![object(6..7)], ..Default::default() }, None);
        let mut starts = vec![0];
        while *starts.last().unwrap() < t.len() {
            starts.push(t.next_boundary(*starts.last().unwrap(), Unit::Word));
        }
        assert_eq!(starts, vec![0, 6, 8, 11, 12]);
        // an equation alone on its line: the next word is the next line's first, not the line break
        let t = Text::new(&Content { text: "y = 1/x\nNext".into(), objects: vec![object(0..7)], ..Default::default() }, None);
        assert_eq!(t.next_boundary(0, Unit::Word), 8);
        assert_eq!(t.enclosing(7, Unit::Word), (0, 8));
        // two equations side by side are two words
        let t = Text::new(&Content { text: "ab".into(), objects: vec![object(0..1), object(1..2)], ..Default::default() }, None);
        assert_eq!(t.next_boundary(0, Unit::Word), 1);
    }

    #[test]
    fn a_layout_can_wrap_lines() {
        let content = Content { text: "one two three four".into(), ..Default::default() };
        let t = Text::new(&content, Some(vec![0, 8]));
        assert_eq!(t.enclosing(2, Unit::Line), (0, 8));
        assert_eq!(t.enclosing(9, Unit::Line), (8, 18));
        assert_eq!(t.enclosing(9, Unit::Paragraph), (0, 18));
    }

    #[test]
    fn a_layout_out_of_step_with_the_text_is_not_used() {
        // "Page 6\nProblem 15\nA rectangle": a layout that counted one character too many
        // before this text starts each line one late
        let text = "Page 6\nProblem 15\nA rectangle";
        let content = Content { text: text.into(), ..Default::default() };
        let t = Text::new(&content, Some(vec![0, 8, 19]));
        assert_eq!(t.line_starts, vec![0, 7, 18], "the paragraphs are the lines");
        assert_eq!(t.slice(7, t.enclosing(7, Unit::Line).1), "Problem 15\n", "not \"P\"");
        assert_eq!(t.enclosing(9, Unit::Line), (7, 18), "not \"roblem 15\"");
        // a layout in step, with a wrapped line, is still used
        let t = Text::new(&content, Some(vec![0, 7, 18, 20]));
        assert_eq!(t.line_starts, vec![0, 7, 18, 20]);
        assert_eq!(t.enclosing(21, Unit::Line), (20, 29));
    }

    #[test]
    fn an_empty_last_line_is_empty() {
        let t = Text::new(&Content { text: "f(x) = y\n".into(), ..Default::default() }, None);
        for unit in [Unit::Line, Unit::Paragraph, Unit::Word, Unit::Character, Unit::Format] {
            assert_eq!(t.enclosing(9, unit), (9, 9), "{unit:?}");
        }
        assert_eq!(t.enclosing(8, Unit::Line), (0, 9)); // the line above, with its line break
        assert_eq!(t.enclosing(9, Unit::Document), (0, 9));
        // moving down from the first line arrives on the empty one; moving up from it, back
        assert_eq!(t.move_by(0, Unit::Line, 1), (9, 1));
        assert_eq!(t.move_by(9, Unit::Line, -1), (0, -1));
        // a text that does not end with a line break: the last line is the caret's line at the end
        let t = Text::new(&Content { text: "one\ntwo".into(), ..Default::default() }, None);
        assert_eq!(t.enclosing(7, Unit::Line), (4, 7));
        // an empty line in the middle is its line break, as before
        let t = Text::new(&Content { text: "one\n\ntwo".into(), ..Default::default() }, None);
        assert_eq!(t.enclosing(4, Unit::Line), (4, 5));
    }

    #[test]
    fn a_change_moves_what_was_marked() {
        let chars = |s: &str| s.chars().collect::<Vec<char>>();
        // typing, deleting, replacing: the one change between two texts
        assert_eq!(Edit::between(&chars("f(x) = "), &chars("f(x) = y")), Some(Edit { start: 7, removed: 0, inserted: 1 }));
        assert_eq!(Edit::between(&chars("one 222 three"), &chars("one three")), Some(Edit { start: 4, removed: 4, inserted: 0 }));
        // (where letters repeat, the shared beginning is taken as far as it goes: "one t|wo t|hree")
        assert_eq!(Edit::between(&chars("one two three"), &chars("one three")), Some(Edit { start: 5, removed: 4, inserted: 0 }));
        assert_eq!(Edit::between(&chars("one two three"), &chars("one 2 three")), Some(Edit { start: 4, removed: 3, inserted: 1 }));
        assert_eq!(Edit::between(&chars("same"), &chars("same")), None);
        assert_eq!(Edit::between(&chars("aa"), &chars("a")), Some(Edit { start: 1, removed: 1, inserted: 0 }));
        // "one two three": "two " (4..8) is deleted
        let cut = Edit { start: 4, removed: 4, inserted: 0 };
        assert_eq!(cut.range_after(4..8), 4..4); // a selection over the deleted text is empty now
        assert_eq!(cut.range_after(0..3), 0..3); // before it: as it was
        assert_eq!(cut.range_after(8..13), 4..9); // after it: moved back
        assert_eq!(cut.range_after(2..10), 2..6); // around it: shorter
        assert_eq!(cut.range_after(6..10), 4..6); // starting inside it: what is left
        assert_eq!(cut.range_after(6..6), 4..4); // a caret inside it: where it was cut
        // "two" (4..7) is replaced by "2"
        let swap = Edit { start: 4, removed: 3, inserted: 1 };
        assert_eq!(swap.range_after(4..7), 4..4); // the old selection is empty, before the new text
        assert_eq!(swap.range_after(7..13), 5..11); // what followed starts after the new text
        assert_eq!(swap.range_after(0..13), 0..11);
        // typing at 3: a range that ends there does not grow, one that starts later moves on
        let typed = Edit { start: 3, removed: 0, inserted: 1 };
        assert_eq!(typed.range_after(0..3), 0..3);
        assert_eq!(typed.range_after(3..6), 3..7);
        assert_eq!(typed.range_after(4..6), 5..7);
    }

    #[test]
    fn objects_that_overlap_are_left_out() {
        let object = |range| Object { range, kind: ObjectKind::Link { url: "u".into() }, name: "x".into() };
        // given out of order, one inside another, one overlapping, one empty
        let content = Content { text: "0123456789abcdef".into(), objects: vec![object(10..12), object(2..8), object(3..5), object(7..9), object(13..13)], ..Default::default() };
        let t = Text::new(&content, None);
        assert_eq!(t.objects, vec![(2, 8), (10, 12)]);
        assert_eq!(t.object_index, vec![1, 0]);
        assert_eq!(t.object_at(4), Some(0));
        assert_eq!(t.object_at(8), None);
        assert_eq!(t.object_at(11), Some(1));
    }

    #[test]
    fn spans_become_runs() {
        use crate::{Span, Style};
        let bold = Style { bold: true, ..Default::default() };
        let italic = Style { italic: true, ..Default::default() };
        let french = Style { language: Some("fr-FR".into()), ..Default::default() };
        // "one two three four": "two three" bold, "three" italic as well, "four" French
        let content = Content {
            text: "one two three four".into(),
            spans: vec![Span { range: 4..13, style: bold.clone() }, Span { range: 8..13, style: italic }, Span { range: 14..18, style: french }],
            ..Default::default()
        };
        let t = Text::new(&content, None);
        let starts: Vec<usize> = t.runs.iter().map(|(s, _)| *s).collect();
        assert_eq!(starts, vec![0, 4, 8, 13, 14]);
        assert!(!t.style_at(0).bold && t.style_at(4).bold && !t.style_at(4).italic);
        assert!(t.style_at(8).bold && t.style_at(8).italic && t.style_at(12).italic);
        assert_eq!(*t.style_at(13), Style::default());
        assert_eq!(t.style_at(17).language.as_deref(), Some("fr-FR"));
        assert_eq!(t.style_at(18).language.as_deref(), Some("fr-FR")); // the very end: the last character's
        // a formatting run ends where the style changes
        assert_eq!(t.enclosing(5, Unit::Format), (4, 8));
        assert_eq!(t.enclosing(9, Unit::Format), (8, 13));
        assert_eq!(t.enclosing(13, Unit::Format), (13, 14));
        assert_eq!(t.move_by(0, Unit::Format, 3), (13, 3));
        assert_eq!(t.move_by(18, Unit::Format, -2), (13, -2));
        // two spans that meet with the same style are one run; a later span wins a value
        let size = |s| Style { size: Some(s), ..Default::default() };
        let content = Content {
            text: "abcdef".into(),
            spans: vec![Span { range: 0..3, style: bold.clone() }, Span { range: 3..6, style: bold }, Span { range: 0..6, style: size(12.0) }, Span { range: 2..4, style: size(18.0) }],
            ..Default::default()
        };
        let t = Text::new(&content, None);
        assert_eq!(t.runs.iter().map(|(s, st)| (*s, st.size)).collect::<Vec<_>>(), vec![(0, Some(12.0)), (2, Some(18.0)), (4, Some(12.0))]);
        // no spans: no runs, and nothing is claimed
        assert!(Text::new(&Content { text: "abc".into(), ..Default::default() }, None).runs.is_empty());
    }

    #[test]
    fn paragraphs_and_headings_are_looked_up() {
        use crate::Heading;
        let content = Content { text: "Title\n\nBody text\nLast".into(), headings: vec![Heading { paragraph: 0, level: 2 }], ..Default::default() };
        let t = Text::new(&content, None);
        assert_eq!(t.paragraph_starts, vec![0, 6, 7, 17]);
        assert_eq!([t.paragraph_of(0), t.paragraph_of(5), t.paragraph_of(6), t.paragraph_of(7), t.paragraph_of(16), t.paragraph_of(17), t.paragraph_of(99)], [0, 0, 1, 2, 2, 3, 3]);
        assert_eq!(t.heading_level(0), Some(2));
        assert_eq!(t.heading_level(2), None);
        assert_eq!(t.enclosing(8, Unit::Paragraph), (7, 17));
        assert_eq!(t.enclosing(6, Unit::Paragraph), (6, 7)); // the empty paragraph: its line break
        assert_eq!(t.move_by(0, Unit::Paragraph, 2), (7, 2));
        assert_eq!(t.move_by(21, Unit::Paragraph, -1), (17, -1));
        assert_eq!(t.prev_boundary(17, Unit::Line), 7);
    }

    #[test]
    fn tables_and_their_cells() {
        // a table of two rows, cells split by tabs, the last cell empty
        let text = "Values\nx\tf(x)\n0\t\nend";
        let cell = |s: usize, e: usize| s..e;
        let table = crate::Table { rows: vec![vec![cell(7, 8), cell(9, 13)], vec![cell(14, 15), cell(16, 16)]] };
        // a second table overlapping the first is left out
        let bad = crate::Table { rows: vec![vec![cell(12, 20)]] };
        let t = Text::new(&Content { text: text.into(), tables: vec![table, bad], ..Default::default() }, None);
        assert_eq!(t.tables.len(), 1);
        assert_eq!(t.tables[0].span, (7, 16));
        assert_eq!(t.tables[0].columns, 2);
        // inside one cell: that cell; across cells: the table; outside: neither
        assert_eq!(t.cell_holding(9, 13), Some((0, 0, 1)));
        assert_eq!(t.cell_holding(10, 10), Some((0, 0, 1)));
        assert_eq!(t.cell_holding(16, 16), Some((0, 1, 1))); // the empty cell
        assert_eq!(t.cell_holding(7, 13), None);
        assert_eq!(t.table_holding(7, 13), Some(0));
        assert_eq!(t.table_holding(13, 14), Some(0)); // the line break between the rows
        assert_eq!(t.table_holding(0, 6), None);
        assert_eq!(t.table_holding(14, 17), None); // past the table's end
        // which elements a range has inside it
        assert!(overlaps((9, 13), (7, 14)) && !overlaps((9, 13), (13, 14)));
        assert!(overlaps((16, 16), (14, 17)) && !overlaps((16, 16), (14, 16)));
    }
}
