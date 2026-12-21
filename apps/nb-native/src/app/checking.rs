//! Checking lines of working: F9, and check as I type.
use super::*;

impl NotebookApp {
    /// An empty answer line's words ("Your answer to problem 1", from a PDF or teacher mode):
    /// shown greyed in the line and said when the cursor comes to it. None once it has an answer.
    pub fn answer_placeholder(&self, line: usize) -> Option<String> {
        let b = self.nb.doc.blocks.get(line)?;
        let words = b.attr("data-placeholder").filter(|w| !w.trim().is_empty())?;
        (b.has_class("answer") && self.nb.doc.line_text(line).trim().is_empty() && self.line_equations(line).is_empty()).then(|| words.to_string())
    }

    pub(super) fn is_blank_line(&self, line: usize) -> bool {
        let b = &self.nb.doc.blocks[line];
        b.tag != "hr" && b.row.is_none() && b.attr("data-graph-id").is_none() && self.nb.doc.line_text(line).trim().is_empty() && self.line_equations(line).is_empty()
    }

    /// The typed maths of a line of text, without its comment (# or // to the end).
    pub(super) fn code_of(text: &str) -> String {
        let latex = crate::re(r"\\[A-Za-z]|[_^]\{").is_match(text);
        let re = if latex { crate::re(r"(^|[^\\])(#|//|%)") } else { crate::re(r"()(#|//)") };
        match re.captures(text) {
            Some(c) => text[..c.get(2).unwrap().start()].trim_end().to_string(),
            None => text.to_string(),
        }
    }

    /// F9: is this line the same maths as the line above it?
    pub(super) fn check_line_words(&self) -> String {
        match self.line_verdict(self.caret_line(), true) {
            Some(v) => v.message,
            None => "Move to a line with an equation first.".into(),
        }
    }

    /// The line check of one line against the lines above it; None when the line has no equation
    /// to check (or, away from the caret, more than one). `at_caret`: a line of several
    /// equations is checked at the one the caret is on, as F9 does.
    fn line_verdict(&self, line: usize, at_caret: bool) -> Option<crate::linecheck::Verdict> {
        use crate::linecheck::{Source, check_line};
        if line >= self.nb.doc.blocks.len() || self.graph_line_at(line).is_some() {
            return None;
        }
        let source = |latex: &str| Source { plain: latex_to_plain(latex), latex: Some(latex.to_string()) };
        let here = if at_caret { self.equation_at_caret() } else { None }.and_then(|i| match &self.nb.doc.atoms[i].kind {
            AtomKind::Equation { latex, .. } => Some(latex.clone()),
            _ => None,
        });
        let eqs = self.line_equations(line);
        let eq = here.or_else(|| if eqs.len() == 1 { eqs.first().cloned() } else { None });
        let typed = if eq.is_some() { String::new() } else { Self::code_of(&self.nb.doc.line_text(line)).trim().to_string() };
        if eq.is_none() && !typed.starts_with('=') {
            return None;
        }
        let mut above: Vec<Source> = Vec::new();
        let mut l = line;
        while l > 0 {
            l -= 1;
            if self.is_blank_line(l) {
                continue;
            }
            if self.graph_line_at(l).is_some() {
                break;
            }
            let all = self.line_equations(l);
            let carried = if all.is_empty() { Self::code_of(&self.nb.doc.line_text(l)).trim().to_string() } else { String::new() };
            if all.is_empty() && !carried.starts_with('=') {
                break;
            }
            above.insert(0, match all.last() {
                Some(latex) => source(latex),
                None => Source { plain: carried, latex: None },
            });
        }
        let previous = above.pop();
        // check as I type: a line with nothing above it to follow from is left alone
        if previous.is_none() && !at_caret {
            return None;
        }
        let current = match &eq {
            Some(latex) => source(latex),
            None => Source { plain: typed, latex: None },
        };
        Some(check_line(&current, previous.as_ref(), &above))
    }

    /// Check as I type (Settings, off unless chosen): whether it is on.
    fn check_as_i_type(&self) -> bool {
        setting_bool(&self.settings, "check_lines_as_typed", false) || std::env::var("MATH_NOTEBOOK_CHECK_AS_I_TYPE").as_deref() == Ok("1")
    }

    /// How many times the line check's ding has been played.
    pub fn dings(&self) -> usize {
        self.engine.dings
    }

    /// Check as I type, VS Code's way: once typing has stopped for a moment, the lines typed on
    /// are checked as F9 checks them, quietly. A line that does not follow from the line above
    /// gets a review note (F8 goes to it and reads why), a slight tint, and one soft ding.
    /// Nothing is said, so NVDA is never interrupted. A line that follows again loses its mark.
    pub(super) fn tick_live_check(&mut self, ctx: &egui::Context) {
        // any change counts, not only typing: an equation put in with Alt+=, changed with Ctrl+E,
        // or made from typed text (Ctrl+Shift+E) is checked too
        if self.nb.doc.revision != self.live_rev {
            self.live_rev = self.nb.doc.revision;
            self.live_edit = Instant::now();
            let l = self.caret_line();
            if !self.live_lines.contains(&l) {
                self.live_lines.push(l);
            }
        }
        let arrived = self.live_arrived.take();
        if self.live_lines.is_empty() && arrived.is_none() {
            return;
        }
        if !self.check_as_i_type() || self.graph.is_some() || self.preview.is_some() {
            self.live_lines.clear();
            return;
        }
        // coming to a line that does not follow from the line above: the ding again, each time,
        // so a mistake is not missed
        let mut ding = false;
        if let Some(l) = arrived.filter(|l| !self.live_lines.contains(l)) {
            self.live_check_line(l);
            ding |= self.nb.doc.blocks.get(l).is_some_and(|b| b.attr("data-live-check").is_some());
        }
        // a line is checked on leaving it, or after a pause in typing on it
        let here = self.caret_line();
        let paused = self.live_edit.elapsed() >= Duration::from_millis(1500);
        let (mut lines, waiting): (Vec<usize>, Vec<usize>) = std::mem::take(&mut self.live_lines).into_iter().partition(|&l| paused || l != here);
        self.live_lines = waiting;
        if !self.live_lines.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if lines.is_empty() {
            if ding {
                self.engine.ding();
            }
            return;
        }
        // a marked line just below one typed on is checked again: what it follows from changed
        for l in lines.clone() {
            if self.nb.doc.blocks.get(l + 1).is_some_and(|b| b.attr("data-live-check").is_some()) && !lines.contains(&(l + 1)) {
                lines.push(l + 1);
            }
        }
        for l in lines {
            ding |= self.live_check_line(l);
        }
        if ding {
            self.engine.ding();
        }
    }

    /// One line of check as I type. Returns whether it was newly found not to follow (a line
    /// already marked is not dinged again while it stays wrong).
    fn live_check_line(&mut self, l: usize) -> bool {
        let Some(block) = self.nb.doc.blocks.get(l) else { return false };
        let live = block.attr("data-live-check").is_some();
        // a review note of another kind (from a PDF, say) is left alone
        if block.attr("data-warning").is_some() && !live {
            return false;
        }
        let verdict = self.line_verdict(l, false);
        let block = &mut self.nb.doc.blocks[l];
        match verdict {
            Some(v) if v.verdict == "different" => {
                // (still marked: its note is brought up to date, with no second ding)
                let note = serde_json::to_string(&[v.message]).unwrap_or_default();
                block.attrs.retain(|(k, _)| k != "data-warning" && k != "data-live-check");
                block.add_class("warned");
                block.attrs.push(("data-warning".into(), note));
                block.attrs.push(("data-live-check".into(), String::new()));
                !live
            }
            _ => {
                if live {
                    block.attrs.retain(|(k, _)| k != "data-warning" && k != "data-live-check");
                    block.remove_class("warned");
                }
                false
            }
        }
    }
}
