//! Spelling (F7, Alt+F7), with nb-core's Windows spell checker.
use super::*;

/// Words of maths that are not spelling mistakes.
const MATH_WORDS: &[&str] = &[
    "sin", "cos", "tan", "sec", "csc", "cot", "arcsin", "arccos", "arctan", "arcsec", "arccsc", "arccot", "sinh", "cosh", "tanh", "asin",
    "acos", "atan", "ln", "log", "exp", "lim", "sqrt", "cbrt", "dx", "dy", "dt", "du", "dz", "inf", "pgfplots", "latex", "mathml", "cdot",
    "frac", "infty", "quad",
];

impl NotebookApp {
    /// Every mistake in the document (equations, graph lines and page breaks are not checked).
    fn check_spelling(&self) -> Result<Vec<Mistake>, String> {
        let doc = &self.nb.doc;
        let chars: Vec<char> = doc.text.chars().collect();
        let mut lines = Vec::new();
        for l in 0..doc.blocks.len() {
            let (s, e) = doc.line_range(l);
            let mut t: Vec<char> = chars[s..e].to_vec();
            if doc.blocks[l].attr("data-graph-id").is_some() || doc.blocks[l].tag == "hr" {
                t = vec![' '; t.len()];
            }
            for a in &doc.atoms {
                if a.start >= s && a.end() <= e && !matches!(a.kind, AtomKind::Break) {
                    for c in t.iter_mut().skip(a.start - s).take(a.len) {
                        *c = ' ';
                    }
                }
            }
            lines.push((s, t));
        }
        let texts: Vec<String> = lines.iter().map(|(_, t)| t.iter().collect()).collect();
        let results = nb_core::spelling::check(&texts)?;
        let mut out = Vec::new();
        for (k, found) in results.into_iter().enumerate() {
            let (s, t) = &lines[k];
            // positions count UTF-16 units: back to characters
            let mut units = Vec::with_capacity(t.len() + 1);
            let mut u = 0;
            for c in t {
                units.push(u);
                u += c.len_utf16();
            }
            units.push(u);
            let to_char = |x: usize| units.iter().position(|&v| v >= x).unwrap_or(t.len());
            for m in found {
                let word = m.word.clone();
                if m.action != "delete"
                    && (word.chars().count() < 2 || word.chars().any(|c| c.is_ascii_digit()) || MATH_WORDS.contains(&word.to_lowercase().as_str()) || self.spell_ignored.contains(&word))
                {
                    continue;
                }
                out.push(Mistake {
                    start: s + to_char(m.start),
                    end: s + to_char(m.start + m.length),
                    word,
                    action: m.action.to_string(),
                    suggestions: m.suggestions.clone(),
                    line: k,
                });
            }
        }
        Ok(out)
    }

    /// The first mistake at or after the cursor; after the end, once more from the top to where it began.
    fn next_mistake(&mut self, errors: &[Mistake]) -> Option<Mistake> {
        let found = errors.iter().find(|e| e.start >= self.spell_cursor && (!self.spell_wrapped || e.start < self.spell_origin)).cloned();
        if found.is_some() || self.spell_wrapped {
            return found;
        }
        self.spell_wrapped = true;
        self.spell_cursor = 0;
        errors.iter().find(|e| e.start < self.spell_origin).cloned()
    }

    pub(super) fn describe_mistake(m: &Mistake) -> String {
        if m.action == "delete" { format!("Repeated word: {}.", m.word) } else { format!("Not in the dictionary: {}.", m.word) }
    }

    pub(super) fn context_of(&self, m: &Mistake) -> String {
        let text: Vec<char> = self.nb.doc.line_text(m.line).chars().collect();
        let (ls, _) = self.nb.doc.line_range(m.line);
        let start = m.start - ls;
        let from = text[..start.saturating_sub(50).min(text.len())].iter().rposition(|c| *c == ' ').unwrap_or(0);
        let to = text.iter().skip((start + m.word.chars().count() + 50).min(text.len())).position(|c| *c == ' ').map(|p| p + (start + m.word.chars().count() + 50).min(text.len()));
        let piece: String = text[from..to.unwrap_or(text.len())].iter().collect();
        format!("{}{}{}", if from > 0 { "…" } else { "" }, piece.trim(), if to.is_some() { "…" } else { "" })
    }

    pub(super) fn start_spelling(&mut self) {
        // A word the cursor is in is checked too.
        let chars: Vec<char> = self.nb.doc.text.chars().collect();
        let mut o = self.caret().min(chars.len());
        while o > 0 && (chars[o - 1].is_alphabetic() || chars[o - 1] == '\'' || chars[o - 1] == '’') {
            o -= 1;
        }
        self.spell_origin = o;
        self.spell_cursor = o;
        self.spell_wrapped = false;
        self.show_next_mistake(true);
    }

    fn show_next_mistake(&mut self, first: bool) {
        let errors = match self.check_spelling() {
            Ok(e) => e,
            Err(e) => {
                self.say(format!("Spelling cannot be checked: {e}"));
                self.dialog = None;
                return;
            }
        };
        let Some(m) = self.next_mistake(&errors) else {
            self.dialog = None;
            self.focus_doc = true;
            self.set_cursor = Some((self.spell_origin, self.spell_origin));
            self.say(if first && errors.is_empty() { "No spelling mistakes found." } else { "The spelling check is complete." });
            return;
        };
        let options: Vec<String> = if m.action == "delete" { vec![String::new()] } else { m.suggestions.clone() };
        let to = options.first().cloned().unwrap_or_else(|| m.word.clone());
        let words = format!(
            "Spelling. {} In: {}. {}",
            Self::describe_mistake(&m),
            self.context_of(&m),
            if m.action == "delete" {
                format!("Suggestion: delete the second \"{}\".", m.word)
            } else if let Some(s) = m.suggestions.first() {
                format!("Suggestion: {s}.")
            } else {
                "No suggestions.".to_string()
            }
        );
        self.dialog = Some(Dialog::Spelling { m, to, selected: 0, first: true });
        self.say(words);
    }

    /// Change, change all, ignore, ignore all, add: then the next mistake.
    pub(super) fn spell_action(&mut self, m: &Mistake, kind: &str, to: &str) {
        match kind {
            "change" | "changeAll" => {
                let word = if m.action == "delete" { String::new() } else { to.trim().to_string() };
                if m.action != "delete" && word.is_empty() {
                    self.say("Write the word to change to first.");
                    return;
                }
                self.begin_step();
                let replace = |doc: &mut Document, m: &Mistake, word: &str| -> usize {
                    let mut a = m.start;
                    if m.action == "delete" {
                        let chars: Vec<char> = doc.text.chars().collect();
                        while a > 0 && chars[a - 1].is_whitespace() && chars[a - 1] != '\n' {
                            a -= 1;
                        }
                    }
                    doc.delete(a, m.end);
                    a + doc.insert(a, word)
                };
                if kind == "changeAll" {
                    self.spell_cursor = m.start;
                    let all: Vec<Mistake> = self.check_spelling().unwrap_or_default().into_iter().filter(|e| e.word == m.word && e.action == m.action).collect();
                    for e in all.iter().rev() {
                        replace(&mut self.nb.doc, e, &word);
                    }
                    self.say(if all.len() == 1 { "Changed one place.".to_string() } else { format!("Changed {} places.", all.len()) });
                } else {
                    self.spell_cursor = replace(&mut self.nb.doc, m, &word);
                }
            }
            "ignore" => self.spell_cursor = m.end,
            "ignoreAll" => {
                self.spell_ignored.insert(m.word.clone());
            }
            "add" => {
                if let Err(e) = nb_core::spelling::add(&m.word) {
                    self.say(format!("Could not add the word: {e}"));
                    return;
                }
                self.spell_ignored.insert(m.word.clone());
            }
            _ => {}
        }
        self.show_next_mistake(false);
    }

    /// Alt+F7: the next misspelled word after the cursor is selected and said, without the box.
    pub(super) fn next_misspelling(&mut self) {
        let (a, b) = self.selection();
        self.spell_origin = if a == b { self.caret() } else { b };
        self.spell_cursor = self.spell_origin;
        self.spell_wrapped = false;
        let errors = match self.check_spelling() {
            Ok(e) => e,
            Err(e) => {
                self.say(format!("Spelling cannot be checked: {e}"));
                return;
            }
        };
        let Some(m) = self.next_mistake(&errors) else {
            self.say(if errors.is_empty() { "No spelling mistakes found." } else { "No other spelling mistakes." });
            return;
        };
        self.set_cursor = Some((m.end, m.start));
        self.last_line = m.line;
        let tips = if m.action == "delete" {
            String::new()
        } else if m.suggestions.is_empty() {
            " No suggestions.".to_string()
        } else {
            format!(" Suggestions: {}.", m.suggestions.iter().take(3).cloned().collect::<Vec<_>>().join(", "))
        };
        self.say(format!("{}{tips} F7 opens Spelling.", Self::describe_mistake(&m)));
    }
}
