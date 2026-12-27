//! Moving about the document: headings, find and replace, the reader's notes.
use super::*;

impl NotebookApp {
    pub(super) fn heading_lines(&self) -> Vec<(usize, String)> {
        self.nb
            .doc
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.heading_level().map(|l| (i, format!("{}, level {l}", self.nb.doc.line_text(i)))))
            .collect()
    }

    pub(super) fn go_to_line(&mut self, line: usize) {
        let (s, _) = self.nb.doc.line_range(line);
        self.set_cursor = Some((s, s));
        let words = self.nb.doc.line_text(line);
        let kind = self.nb.doc.blocks[line].kind_words();
        self.last_line = line;
        self.say(if kind.is_empty() { words } else { format!("{kind}, {words}") });
    }

    pub(super) fn find(&mut self, query: &str, forward: bool) {
        if query.is_empty() {
            self.say("Nothing to find. Press Control+F to type what to find.");
            return;
        }
        self.last_find = query.to_string();
        let chars: Vec<char> = self.nb.doc.text.to_lowercase().chars().collect();
        let q: Vec<char> = query.to_lowercase().chars().collect();
        let (a, b) = self.selection();
        let hits: Vec<usize> = (0..=chars.len().saturating_sub(q.len())).filter(|&i| chars[i..].starts_with(&q)).collect();
        let hit = if forward {
            hits.iter().find(|&&i| i >= b).or(hits.first())
        } else {
            hits.iter().rev().find(|&&i| i < a).or(hits.last())
        };
        match hit {
            Some(&i) => {
                self.set_cursor = Some((i + q.len(), i));
                let line = self.nb.doc.line_of(i);
                self.last_line = line;
                self.say(self.nb.doc.line_text(line));
            }
            None => self.say(format!("{query} was not found.")),
        }
    }

    pub(super) fn replace_all(&mut self, query: &str, with: &str) {
        if query.is_empty() {
            return;
        }
        self.begin_step();
        let mut count = 0;
        // (small and capital letters are the same, as in Find; a capital at the start stays one)
        let small = |c: char| c.to_lowercase().next().unwrap_or(c);
        let q: Vec<char> = query.chars().map(small).collect();
        let first_is_small = query.chars().next().is_some_and(char::is_lowercase);
        let capital: String = with.chars().take(1).flat_map(char::to_uppercase).chain(with.chars().skip(1)).collect();
        let mut i = 0;
        while i + q.len() <= self.nb.doc.char_count() {
            let here: Vec<char> = self.nb.doc.text.chars().skip(i).take(q.len()).collect();
            // (never a part of an equation)
            let free = !self.nb.doc.atoms.iter().any(|x| x.start < i + q.len() && i < x.end());
            if free && here.iter().map(|&c| small(c)).eq(q.iter().copied()) {
                i = self.nb.doc.replace(i, i + q.len(), if first_is_small && here[0].is_uppercase() { &capital } else { with });
                count += 1;
            } else {
                i += 1;
            }
        }
        self.say(format!("Replaced {count}."));
    }

    /// A line as words, with its equations in their spoken words (Ctrl+Shift+R, and Q in graph mode).
    pub(super) fn line_spoken(&self, line: usize) -> String {
        let (s, e) = self.nb.doc.line_range(line);
        let mut out = String::new();
        let chars: Vec<char> = self.nb.doc.text.chars().collect();
        let mut p = s;
        while p < e {
            if let Some(a) = self.nb.doc.atoms.iter().find(|a| a.start == p) {
                if let AtomKind::Equation { latex, display, .. } = &a.kind {
                    out.push_str(&format!(" {} ", self.equation_words(latex, *display)));
                } else {
                    out.extend(&chars[a.start..a.end().min(chars.len())]);
                }
                p = a.end().max(p + 1);
            } else {
                out.push(chars[p]);
                p += 1;
            }
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// F8 and Shift+F8: the next or previous line with a review note.
    pub(super) fn move_to_note(&mut self, dir: i32) {
        let all: Vec<usize> = (0..self.nb.doc.blocks.len()).filter(|&l| self.nb.doc.blocks[l].attr("data-warning").is_some()).collect();
        if all.is_empty() {
            self.say("There are no review notes.");
            return;
        }
        let here = self.caret_line();
        let target = if dir > 0 { all.iter().position(|&l| l > here) } else { all.iter().rposition(|&l| l < here) };
        let Some(k) = target else {
            self.say(if dir > 0 { "No more review notes below." } else { "No review notes above." });
            return;
        };
        let l = all[k];
        let (s, _) = self.nb.doc.line_range(l);
        self.set_cursor = Some((s, s));
        self.last_line = l;
        let notes: Vec<String> = serde_json::from_str(self.nb.doc.blocks[l].attr("data-warning").unwrap_or("[]")).unwrap_or_default();
        let mut spoken = String::new();
        let (ls, le) = self.nb.doc.line_range(l);
        let chars: Vec<char> = self.nb.doc.text.chars().collect();
        let mut p = ls;
        while p < le {
            if let Some(a) = self.nb.doc.atoms.iter().find(|a| a.start == p) {
                if let AtomKind::Equation { latex, .. } = &a.kind {
                    spoken.push_str(&format!(" {} ", latex_to_plain(latex)));
                } else {
                    spoken.extend(&chars[a.start..a.end().min(chars.len())]);
                }
                p = a.end().max(p + 1);
            } else {
                spoken.push(chars[p]);
                p += 1;
            }
        }
        let spoken = spoken.split_whitespace().collect::<Vec<_>>().join(" ");
        self.say(format!("Review note {} of {}: {} The line reads: {spoken}", k + 1, all.len(), notes.join(" ")));
    }
}
