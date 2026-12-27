//! Equations in the document: their words, writing and changing one, its interval (Ctrl+Shift+D), and
//! the conversion window (Ctrl+Shift+M).
use super::*;

impl NotebookApp {
    pub(super) fn equation_words(&self, latex: &str, display: bool) -> String {
        let typed = format!("Equation: {}", latex_to_plain(latex));
        let use_mathcat = self.settings.get("equation_speech").and_then(|v| v.as_str()) != Some("typed");
        if !use_mathcat {
            return typed;
        }
        match self.speech.cached(latex, display) {
            Some(Some(w)) => w,
            Some(None) => typed,
            None => {
                // not fetched yet: ask now, but never wait long
                let s = self.speech.clone();
                let (l, d) = (latex.to_string(), display);
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(s.speak_latex(&l, d));
                });
                rx.recv_timeout(Duration::from_millis(400)).ok().flatten().unwrap_or(typed)
            }
        }
    }

    /// The words of every equation are fetched ahead, a moment after each change.
    pub(super) fn prefetch_words(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        if self.prefetched_rev == self.nb.doc.revision {
            return;
        }
        if self.prefetching.load(Ordering::Acquire) {
            // the thread now working was given an older list: look again when it is done
            ctx.request_repaint_after(Duration::from_millis(300));
            return;
        }
        self.prefetched_rev = self.nb.doc.revision;
        let wanted: Vec<(String, bool)> = self
            .nb
            .doc
            .equations()
            .filter_map(|(_, a)| match &a.kind {
                AtomKind::Equation { latex, display, .. } => Some((latex.clone(), *display)),
                _ => None,
            })
            .filter(|(l, d)| self.speech.cached(l, *d).is_none())
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (s, busy) = (self.speech.clone(), self.prefetching.clone());
        busy.store(true, Ordering::Release);
        std::thread::spawn(move || {
            // (cleared however the thread ends, a panic in MathCAT included)
            struct Done(Arc<std::sync::atomic::AtomicBool>);
            impl Drop for Done {
                fn drop(&mut self) {
                    self.0.store(false, std::sync::atomic::Ordering::Release);
                }
            }
            let _done = Done(busy);
            for (l, d) in wanted {
                s.speak_latex(&l, d);
            }
        });
    }

    pub(super) fn equation_at_caret(&self) -> Option<usize> {
        let (a, b) = self.selection();
        if a != b {
            return self.nb.doc.atoms.iter().position(|x| matches!(x.kind, AtomKind::Equation { .. }) && x.start < b && a < x.end());
        }
        self.nb.doc.equation_near(self.caret())
    }

    /// The equations of a line, for Ctrl+E on the words beside them. None while something is selected.
    pub(super) fn equations_beside(&self, line: usize) -> Vec<usize> {
        let (a, b) = self.selection();
        let (start, end) = self.nb.doc.line_range(line);
        self.nb.doc.equations().filter(|(_, x)| a == b && start <= x.start && x.end() <= end).map(|(i, _)| i).collect()
    }

    pub(super) fn latex_at(&self, i: usize) -> &str {
        match &self.nb.doc.atoms[i].kind {
            AtomKind::Equation { latex, .. } => latex,
            _ => "",
        }
    }

    /// An equation as text to edit: its typed form, or its LaTeX (and true) when typing that form
    /// would not give the same equation again.
    fn editable(latex: &str) -> (String, bool) {
        if latex.trim().is_empty() {
            return (String::new(), false);
        }
        crate::equation::typed_form(latex).map_or_else(|| (latex.to_string(), true), |typed| (typed, false))
    }

    /// The equation box: on the equation being edited, or for a new one that starts as a copy.
    /// `below`: it goes on a line of its own under this one, which is made when the box is done
    /// (Escape leaves the document as it was).
    pub(super) fn open_equation_dialog(&mut self, editing: Option<usize>, copied: Option<String>, below: Option<usize>) {
        let latex = editing.map(|i| self.latex_at(i).to_string()).or(copied).unwrap_or_default();
        let (text, as_latex) = Self::editable(&latex);
        self.dialog = Some(Dialog::Equation { text, editing, below, error: String::new(), first: true });
        self.say(match (editing.is_some(), as_latex) {
            (true, true) => "Edit equation, as LaTeX: plain text would lose part of it. Press Enter when done.",
            (true, false) => "Edit equation. Type it as plain text or LaTeX, then press Enter.",
            (false, true) => "Insert equation, as LaTeX: plain text would lose part of it. Press Enter when done.",
            (false, false) => "Insert equation. Type it as plain text or LaTeX, then press Enter.",
        });
    }

    /// The LaTeX of what stands in the box. Text that was not changed is the equation as it was.
    pub(super) fn latex_of_box(&self, text: &str, editing: Option<usize>) -> Result<String, String> {
        match editing.map(|i| self.latex_at(i)) {
            Some(latex) if Self::editable(latex).0 == text => Ok(latex.to_string()),
            _ => Self::to_latex(&Self::code_of(text)),
        }
    }

    /// Is this run of letters maths: names, as in sinx, dxdy or 2pirh, with at most two loose
    /// letters between them? Section starts with sec, and Expand with exp, but "tion" and "and" are
    /// no maths.
    fn all_names(run: &str, names: &[&str]) -> bool {
        let starts = |s: &str| names.iter().filter(|n| n.len() >= 2 && s.starts_with(**n)).map(|n| n.len()).collect::<Vec<_>>();
        // (from a name on: true when what follows it is maths too)
        fn after(s: &str, loose: usize, starts: &dyn Fn(&str) -> Vec<usize>) -> bool {
            s.is_empty() || starts(s).iter().any(|n| after(&s[*n..], 0, starts)) || (loose < 2 && after(&s[1..], loose + 1, starts))
        }
        starts(run).iter().any(|n| after(&run[*n..], 0, &starts))
    }

    /// The first word in typed maths: a run of four or more letters that is not a maths name or
    /// names (sinx, sqrtx, thetax and dxdy are maths), or a short word that is never maths. LaTeX
    /// commands and the words inside \text{...} are not counted.
    fn word_in(text: &str) -> Option<String> {
        // (not "as", "at", "by" or "an": 2as, at, by and an are products)
        const WORDS: &[&str] = &[
            "is", "of", "so", "we", "the", "let", "are", "was", "has", "its", "but", "can", "get", "set", "use", "how", "why", "who", "you", "our", "see", "since", "into", "must", "much", "draw",
            "drop", "pick", "minus", "limit", "roots",
        ];
        const NAMES: &[&str] = &[
            "sqrt", "cbrt", "root", "floor", "ceil", "cases", "otherwise", "when", "then", "else", "infinity", "infty",
            "prod", "approx", "times", "cdot", "abs", "sum", "int", "inf",
        ];
        let text = crate::re(r"\\(?:text|textrm|textit|textbf|mathrm|mathit|mathbf|operatorname|mbox)\s*\{[^{}]*\}").replace_all(text, " ");
        let text = crate::signs::without_phrases(&text);
        // (and dtheta, as in dr/dtheta)
        let angles: Vec<String> = crate::equation::GREEK.iter().map(|g| format!("d{g}")).collect();
        let names = crate::equation::FUNCTIONS.iter().chain(crate::equation::GREEK).chain(NAMES).chain(&["dx", "dy", "dz", "dt", "du", "dr", "ds", "pi", "e"]).copied();
        let names: Vec<&str> = names.chain(angles.iter().map(String::as_str)).collect();
        let together: Vec<&str> = names.iter().copied().filter(|n| !crate::equation::GREEK_ALONE.contains(n)).collect();
        let known = |w: &str| crate::signs::is_word(w) || names.contains(&w.to_lowercase().as_str()) || Self::all_names(&w.to_lowercase(), &together);
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i].is_ascii_alphabetic() {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let run: String = chars[start..i].iter().collect();
                let command = start > 0 && chars[start - 1] == '\\';
                let lower = run.to_lowercase();
                // "If p then q" is a sentence: if x > 0 comes after what it belongs to
                let first = chars[..start].iter().all(|c| c.is_whitespace());
                let sentence = WORDS.contains(&lower.as_str()) || (first && ["if", "then", "when", "else", "otherwise"].contains(&lower.as_str()));
                if !command && (sentence || run.len() >= 4 && !known(&run)) {
                    return Some(run);
                }
            } else {
                i += 1;
            }
        }
        None
    }

    fn looks_latex(text: &str) -> bool {
        crate::re(r"\\|[_^]\{").is_match(text)
    }

    /// Plain text (x^2 + 1), LaTeX (x^{2} + 1) or both together to LaTeX.
    pub(super) fn to_latex(text: &str) -> Result<String, String> {
        // A \ B in typed maths is the difference of two sets; in LaTeX "\ " is only a space, and the
        // sign was lost
        if text.contains("\\ ") && !Self::looks_latex(&text.replace("\\ ", " ")) {
            return Self::to_latex(&text.replace("\\ ", " setminus "));
        }
        if Self::looks_latex(text) {
            // plain pieces in it are made LaTeX too, or sqrt would be the letters s q r t
            if let Some(whole) = crate::equation::mixed_to_latex(text) {
                return Ok(whole);
            }
            // a LaTeX mistake (a { with no }) is said, not kept as a broken equation
            crate::equation::latex_to_plain_checked(text).map_err(|e| e.0)?;
            return Ok(text.trim().to_string());
        }
        plain_to_latex(text).map_err(|e| e.0)
    }

    /// Ctrl+Shift+E's text to LaTeX. A whole line of LaTeX must also read back as maths, so a
    /// sentence with LaTeX in it ("Two in a row: a^{2} + b^{2}") does not become one equation.
    pub(super) fn line_to_latex(text: &str, whole_line: bool) -> Result<String, String> {
        // A sentence is not maths: read as maths, "Find the zeros" would become the letters
        // F i n d t h e z e r o s multiplied together. Faking an equation is the worst thing
        // the notebook can do, so a line with words stays text and says why.
        if let Some(w) = Self::word_in(&Self::code_of(text)) {
            return Err(format!("\"{w}\" is a word, not maths. To multiply letters, put spaces or * between them."));
        }
        let latex = Self::to_latex(text)?;
        if whole_line && Self::looks_latex(text) {
            plain_to_latex(&latex_to_plain(&latex)).map_err(|e| e.0)?;
        }
        Ok(latex)
    }

    /// An equation back to its typed form or its LaTeX, remembered for Ctrl+Shift+E.
    pub(super) fn unwrap_equation(&mut self, i: usize, as_latex: bool) {
        let latex = self.latex_at(i).to_string();
        self.begin_step();
        let (start, end) = self.nb.doc.equation_to_text(i, as_latex);
        self.set_cursor = Some((end, end));
        let text: String = self.nb.doc.text.chars().skip(start).take(end - start).collect();
        self.from_equation = Some((start, end, text, latex));
    }

    /// Ctrl+Shift+E on an equation: its typed form, or its LaTeX when that form would lose something.
    pub(super) fn equation_to_text(&mut self, i: usize) {
        let as_latex = Self::editable(self.latex_at(i)).1;
        self.unwrap_equation(i, as_latex);
        self.say(if as_latex { "LaTeX." } else { "Plain text." });
    }

    pub(super) fn finish_equation(&mut self, text: &str, editing: Option<usize>, below: Option<usize>) -> Result<(), String> {
        let latex = self.latex_of_box(text, editing)?;
        let changed = editing.is_none_or(|i| self.latex_at(i) != latex);
        self.finish_with(&latex, editing, below)?;
        // a comment (# or // to the end) stays words beside the equation, as it does on a line
        let comment = text[Self::code_of(text).len()..].trim();
        if let Some((end, _)) = self.set_cursor
            && !comment.is_empty()
            && changed
        {
            let written = self.nb.doc.insert(end, &format!(" {comment}"));
            self.set_cursor = Some((end + written, end + written));
        }
        Ok(())
    }

    fn finish_with(&mut self, latex: &str, editing: Option<usize>, below: Option<usize>) -> Result<(), String> {
        match below {
            Some(line) if !latex.is_empty() => {
                self.begin_step();
                let (_, le) = self.nb.doc.line_range(line);
                self.nb.doc.insert(le, "\n");
                if self.nb.doc.blocks[line].row.is_some() {
                    self.nb.doc.blocks[line + 1] = Block::paragraph();
                }
                self.cursor = (le + 1, le + 1);
                self.place_equation(latex, None, false);
                Ok(())
            }
            _ => self.put_equation(latex, editing),
        }
    }

    /// This LaTeX as an equation: in place of one, or of what is selected.
    pub(super) fn put_equation(&mut self, latex: &str, editing: Option<usize>) -> Result<(), String> {
        if latex.is_empty() {
            return Err("The equation is empty.".into());
        }
        let unchanged = editing.is_some_and(|i| self.latex_at(i) == latex);
        if !unchanged {
            self.begin_step();
        }
        self.place_equation(latex, editing, unchanged);
        Ok(())
    }

    fn place_equation(&mut self, latex: &str, editing: Option<usize>, unchanged: bool) {
        let (_, end) = match editing {
            Some(i) if unchanged => (0, self.nb.doc.atoms[i].end()),
            Some(i) => self.nb.doc.set_equation(i, latex),
            None => {
                let (a, b) = self.selection();
                let line = self.nb.doc.line_of(a);
                let (ls, le) = self.nb.doc.line_range(line);
                let whole_line = ls == le || (a == ls && b == le);
                let r = self.nb.doc.insert_equation(a, b, latex, whole_line);
                if whole_line {
                    self.nb.doc.blocks[line].add_class("eq-line");
                }
                r
            }
        };
        self.set_cursor = Some((end, end));
        let display = matches!(self.nb.doc.atoms.iter().find(|x| x.end() == end).map(|x| &x.kind), Some(AtomKind::Equation { display: true, .. }));
        let words = self.equation_words(latex, display);
        self.announced_eq = Some((self.nb.doc.equation_near(end).unwrap_or(0), latex.to_string()));
        // In the document mode NVDA reads the line itself when the equation window closes and
        // the document has the focus again: saying it here as well made it heard twice.
        if !(self.uia_active() && self.dialog.is_some()) {
            self.say(words);
        }
    }

    /// Equations on a line: (latex) in order.
    pub(super) fn line_equations(&self, line: usize) -> Vec<String> {
        let (s, e) = self.nb.doc.line_range(line);
        self.nb
            .doc
            .atoms
            .iter()
            .filter(|a| a.start >= s && a.end() <= e)
            .filter_map(|a| match &a.kind {
                AtomKind::Equation { latex, .. } => Some(latex.clone()),
                _ => None,
            })
            .collect()
    }

    /// The equation's maths without its interval, and the interval as it was typed.
    fn without_interval(plain: &str) -> (String, String) {
        if let Ok(Some(d)) = crate::equation::split_domain(plain) {
            let typed = match &d.interval {
                Some(iv) if d.kind == "interval" => format!("{}{}, {}{}", iv.open, iv.lo, iv.hi, iv.close),
                _ => d.inner.clone(),
            };
            return (d.main, typed);
        }
        let parts: Vec<&str> = plain.split(',').collect();
        let xre = crate::re(r"\bx\b");
        if parts.len() > 1 && parts[1..].iter().all(|p| (p.contains('<') || p.contains('>')) && xre.is_match(p)) {
            return (parts[0].trim().into(), parts[1..].join(", ").trim().into());
        }
        (plain.into(), String::new())
    }

    pub(super) fn open_interval(&mut self) {
        let Some(i) = self.equation_at_caret() else {
            self.say("Move next to an equation first, for example y = sin x.");
            return;
        };
        let latex = self.latex_at(i);
        if crate::equation::typing_loses(latex) {
            // the box writes the equation again from its typed form
            self.say("Plain text would lose part of this equation. Press Ctrl+E and write the interval at its end, as LaTeX.");
            return;
        }
        let (main, typed) = Self::without_interval(&latex_to_plain(latex));
        self.say(format!("Interval. For the equation {main}. Interval for x: {}", if typed.is_empty() { "none".to_string() } else { typed.clone() }));
        self.dialog = Some(Dialog::Interval { eq: i, main, text: typed, error: String::new(), first: true });
    }

    /// What was typed, as the words the equation gets: [0, 2pi], (0, pi], 0 < x <= pi, "0 to 2pi".
    fn interval_text(typed: &str) -> Result<String, String> {
        let t = crate::re(r"(?i)^(x\s*(in|∈)|on|for)\s+").replace(typed.trim(), "").trim().to_string();
        let t = match crate::re(r"(?i)^(.+?)\s+to\s+(.+)$").captures(&t) {
            Some(c) => format!("[{}, {}]", c[1].trim(), c[2].trim()),
            None => t,
        };
        if t.starts_with(['[', '(']) {
            return Ok(format!("x in {t}"));
        }
        if crate::re(r"\bx\b").is_match(&t) {
            return Ok(t);
        }
        Err("Write the interval with brackets, for example [0, 2pi] or (0, pi], or as 0 < x < pi.".into())
    }

    pub(super) fn commit_interval(&mut self, eq: usize, main: &str, typed: &str) -> Result<(), String> {
        let latex = if typed.trim().is_empty() {
            plain_to_latex(main).map_err(|e| e.0)?
        } else {
            let words = Self::interval_text(typed)?;
            let cond = crate::equation::interval_condition(&words).map_err(|e| e.0)?.unwrap_or_else(|| words.clone());
            if cond == "otherwise" {
                return Err("That interval is every x; leave the box empty instead.".into());
            }
            plain_to_latex(&format!("{main}, {words}")).map_err(|e| e.0)?
        };
        self.begin_step();
        let (_, end) = self.nb.doc.set_equation(eq, &latex);
        self.set_cursor = Some((end, end));
        self.say(if typed.trim().is_empty() {
            format!("Interval taken away. Equation: {}", latex_to_plain(&latex))
        } else {
            format!("Equation: {}. Ctrl+G graphs it on this interval.", latex_to_plain(&latex))
        });
        Ok(())
    }

    pub(super) fn open_convert(&mut self) {
        let (a, b) = self.selection();
        let (input, from) = match self.equation_at_caret().map(|i| &self.nb.doc.atoms[i].kind) {
            Some(AtomKind::Equation { latex, .. }) => (latex.clone(), 2),
            _ if a != b => (self.nb.doc.text.chars().skip(a).take(b - a).collect::<String>().trim().to_string(), 0),
            _ => (String::new(), 0),
        };
        let mut d = Dialog::Convert { input, from, to: 0, output: String::new(), latex: String::new(), error: String::new(), note: String::new(), first: true };
        Self::run_convert(&mut d);
        self.dialog = Some(d);
        self.say("Convert math. Write plain text, LaTeX or MathML; the result updates as you type. Control+Enter copies it.");
    }

    fn detect_format(text: &str) -> usize {
        let s = text.trim();
        if crate::re(r"(?i)^<(?:[\w-]+:)?math[\s>]").is_match(s) || s.starts_with("<?xml") {
            return 3;
        }
        if crate::re(r"\\[A-Za-z]+|\\[{}|,;:! %]|[_^]\{").is_match(s) {
            return 2;
        }
        1
    }

    /// from: 0 auto, 1 plain, 2 LaTeX, 3 MathML; to: 0 LaTeX, 1 plain, 2 MathML.
    pub(super) fn run_convert(d: &mut Dialog) {
        let Dialog::Convert { input, from, to, output, latex, error, note, .. } = d else { return };
        let source = if *from == 0 { Self::detect_format(input) } else { *from };
        let names = ["", "plain text", "LaTeX", "MathML"];
        *note = if *from == 0 && !input.trim().is_empty() { format!("(this looks like {})", names[source]) } else { String::new() };
        if input.trim().is_empty() {
            *output = String::new();
            *latex = String::new();
            *error = String::new();
            return;
        }
        let made: Result<String, String> = match source {
            1 => plain_to_latex(input).map_err(|e| e.0),
            2 => Ok(crate::equation::mixed_to_latex(input).unwrap_or_else(|| input.trim().to_string())),
            _ => crate::mathml::mathml_to_latex(input),
        };
        match made.and_then(|l| nb_core::tex::latex_to_mathml(&l, false).map(|m| (l, m))) {
            Ok((l, m)) => {
                *output = match *to {
                    0 => l.clone(),
                    1 => latex_to_plain(&l),
                    _ => m,
                };
                *latex = l;
                *error = String::new();
            }
            Err(e) => {
                *output = String::new();
                *latex = String::new();
                *error = format!("Cannot convert: {e}");
            }
        }
    }
}
