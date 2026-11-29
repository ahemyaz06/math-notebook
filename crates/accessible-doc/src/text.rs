//! Text units without Windows: where characters, words, lines, paragraphs and formatting runs
//! begin and end. Positions are indexes into the document's characters (Rust `char`s).
use crate::{Content, Unit};

/// The text of the document as characters, plus what the units need to know about it.
pub struct Text {
    pub chars: Vec<char>,
    /// Character ranges of embedded objects, sorted by start.
    pub objects: Vec<(usize, usize)>,
    /// Where each visual line starts (always includes 0). Without a layout: each paragraph.
    pub line_starts: Vec<usize>,
}

impl Text {
    pub fn new(content: &Content, line_starts: Option<Vec<usize>>) -> Text {
        let chars: Vec<char> = content.text.chars().collect();
        let n = chars.len();
        let mut objects: Vec<(usize, usize)> = content.objects.iter().map(|o| (o.range.start.min(n), o.range.end.min(n))).collect();
        objects.sort();
        let mut starts = line_starts.unwrap_or_else(|| paragraph_starts(&chars));
        starts.retain(|s| *s <= n);
        if starts.first() != Some(&0) {
            starts.insert(0, 0);
        }
        starts.sort();
        starts.dedup();
        Text { chars, objects, line_starts: starts }
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// The object whose range contains character `i`.
    pub fn object_at(&self, i: usize) -> Option<usize> {
        self.objects.iter().position(|(s, e)| *s <= i && i < *e)
    }

    /// Whether `pos` is a boundary of `unit` (the start of one).
    pub fn is_boundary(&self, pos: usize, unit: Unit) -> bool {
        let n = self.len();
        if pos == 0 || pos >= n {
            return true;
        }
        match unit {
            Unit::Character => true,
            Unit::Document | Unit::Page => false,
            Unit::Paragraph => self.chars[pos - 1] == '\n',
            Unit::Line => self.line_starts.binary_search(&pos).is_ok() || self.chars[pos - 1] == '\n',
            Unit::Format => {
                // A run ends where an object starts or ends, and at each paragraph.
                self.chars[pos - 1] == '\n' || self.objects.iter().any(|(s, e)| *s == pos || *e == pos)
            }
            Unit::Word => {
                if self.chars[pos - 1] == '\n' || self.objects.iter().any(|(s, _)| *s == pos) {
                    return true;
                }
                // An object is one word, and like any word it keeps the spaces (or the line
                // break) after it: a line break of its own was a word NVDA said as "line feed".
                if self.objects.iter().any(|(_, e)| *e == pos) {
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
        }
    }

    /// The next boundary after `pos` (at most the end).
    pub fn next_boundary(&self, pos: usize, unit: Unit) -> usize {
        let n = self.len();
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

/// Whether an object (os..oe) is a child of the text range a..b: it lies inside the range, or
/// the range is not empty and starts where the object starts. With `on_first_character` off, a
/// range of one character only has the object if the object is that one character.
pub fn is_child_of_range((os, oe): (usize, usize), (a, b): (usize, usize), on_first_character: bool) -> bool {
    oe > os && ((os >= a && oe <= b) || (b > a && os == a && (on_first_character || b - a > 1)))
}

fn paragraph_starts(chars: &[char]) -> Vec<usize> {
    let mut out = vec![0];
    for (i, c) in chars.iter().enumerate() {
        if *c == '\n' && i + 1 <= chars.len() {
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
}
