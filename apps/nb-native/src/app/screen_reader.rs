//! The document given to screen readers through UI Automation (accessible-doc).
use super::*;

impl NotebookApp {
    /// The accessible document is there while the setting is on (and there is a window).
    #[cfg(windows)]
    pub(super) fn keep_uia_document(&mut self, ctx: &egui::Context) {
        // (MATH_NOTEBOOK_UIA_DOCUMENT=1 turns it on too, whatever the setting says; for tests)
        let by_env = std::env::var("MATH_NOTEBOOK_UIA_DOCUMENT").as_deref() == Ok("1");
        let wanted = (by_env || setting_bool(&self.settings, "uia_document", true)) && self.hwnd.is_some();
        if wanted && self.uia.is_none() {
            self.uia = crate::uiadoc::UiaDoc::create(self.hwnd.unwrap(), ctx.clone());
            self.uia_built = (u64::MAX, false, None);
        } else if !wanted && self.uia.is_some() {
            self.uia = None; // the child window goes; the focus goes back to the main window
        }
        if let Some(u) = &self.uia {
            // dialogs and an open graph are AccessKit's
            if self.dialog.is_some() || self.inside_graph() {
                u.want_focus(false);
            }
            let p = u.take_pending();
            if let Some(r) = p.select {
                self.set_cursor = Some((r.start, r.end));
            }
            if p.focus {
                self.focus_doc = true;
            }
        }
    }

    /// After the document was laid out: where its text is, its content, and the focus.
    #[cfg(windows)]
    /// Where Ctrl+Right (`dir` 1) or Ctrl+Left (-1) goes from `from`, by the accessible
    /// document's word rule: a run of letters and digits, or one other mark, or one equation,
    /// each with the spaces after it.
    pub(super) fn doc_word_step(&self, from: usize, dir: i32) -> usize {
        let objects = self
            .nb
            .doc
            .equations()
            .map(|(_, a)| accessible_doc::Object { range: a.start..a.end(), kind: accessible_doc::ObjectKind::Other { control_type: 0 }, name: String::new() })
            .collect();
        let content = accessible_doc::Content { text: self.nb.doc.text.clone(), objects, ..Default::default() };
        let text = accessible_doc::text::Text::new(&content, None);
        let from = from.min(text.len());
        if dir > 0 { text.next_boundary(from, accessible_doc::Unit::Word) } else { text.prev_boundary(from, accessible_doc::Unit::Word) }
    }

    pub(super) fn sync_uia_document(&mut self, galley: Arc<egui::Galley>, pos: egui::Pos2, area: egui::Rect, ppp: f32, focused: bool) {
        if self.uia.is_none() {
            return;
        }
        let rev = self.nb.doc.revision;
        let (built, missing, at) = self.uia_built;
        let retry = missing && at.is_none_or(|t| t.elapsed() > Duration::from_millis(500));
        let (a, b) = self.cursor;
        let selection = a.min(b)..a.max(b);
        let mut content = None;
        if rev != built || retry {
            let use_mathcat = self.settings.get("equation_speech").and_then(|v| v.as_str()) != Some("typed");
            let mut missing = false;
            let eqs: Vec<(usize, usize, String, bool)> = self
                .nb
                .doc
                .equations()
                .filter_map(|(_, x)| match &x.kind {
                    AtomKind::Equation { latex, display, .. } => Some((x.start, x.end(), latex.clone(), *display)),
                    _ => None,
                })
                .collect();
            let mut named = Vec::new();
            for (s0, e0, latex, display) in eqs {
                let words = if use_mathcat {
                    match self.speech.cached(&latex, display) {
                        Some(Some(w)) => Some(w),
                        Some(None) => None,
                        None => {
                            missing = true;
                            None
                        }
                    }
                } else {
                    None
                };
                named.push((s0, e0, latex.clone(), display, words.unwrap_or_else(|| latex_to_plain(&latex))));
            }
            let headings: Vec<accessible_doc::Heading> = self
                .nb
                .doc
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(i, bl)| {
                    let t = bl.tag.as_bytes();
                    (t.len() == 2 && t[0] == b'h' && t[1].is_ascii_digit()).then(|| crate::uiadoc::heading(i, t[1] - b'0'))
                })
                .collect();
            let u = self.uia.as_mut().unwrap();
            let objects = named.into_iter().map(|(s0, e0, latex, display, name)| crate::uiadoc::object(s0..e0, u.mathml(&latex, display), name)).collect();
            // the tables: each row's cells (split by tabs), rows of one table together. NVDA then
            // says "table with 3 rows and 2 columns" and "row 2, column 1" itself, as in Word.
            let mut tables: Vec<(u32, Vec<Vec<std::ops::Range<usize>>>)> = Vec::new();
            for (line, b) in self.nb.doc.blocks.iter().enumerate() {
                let Some(row) = &b.row else { continue };
                let cells = self.nb.doc.cell_bounds(line).into_iter().map(|(a, b)| a..b).collect();
                match tables.last_mut() {
                    Some((id, rows)) if *id == row.table_id => rows.push(cells),
                    _ => tables.push((row.table_id, vec![cells])),
                }
            }
            let tables = tables.into_iter().map(|(_, rows)| accessible_doc::Table { rows }).collect();
            content = Some(accessible_doc::Content { text: self.nb.doc.text.clone(), objects, headings, selection: selection.clone(), tables, ..Default::default() });
            self.uia_built = (rev, missing, Some(Instant::now()));
        }
        // a graph's description is one line for screen readers, however it wraps on the screen
        let graph_lines = (0..self.nb.doc.blocks.len())
            .filter(|&l| self.nb.doc.blocks[l].attr("data-graph-id").is_some())
            .map(|l| self.nb.doc.line_range(l))
            .map(|(s, e)| s..e)
            .collect();
        let u = self.uia.as_mut().unwrap();
        u.set_geometry(galley, pos, area, ppp, graph_lines);
        match content {
            Some(c) => {
                u.sync(c);
                // empty answer lines named for screen readers (accessible-doc's labels)
                let labels: Vec<(String, accessible_doc::Label)> = (0..self.nb.doc.blocks.len())
                    .filter_map(|line| {
                        let words = self.answer_placeholder(line)?;
                        let (s, _) = self.nb.doc.line_range(line);
                        Some((format!("answer-{line}"), accessible_doc::Label { range: s..s, name: words, description: String::new() }))
                    })
                    .collect();
                self.uia.as_mut().unwrap().sync_labels(labels);
            }
            None => u.sync_selection(selection),
        }
        let wanted = focused && self.dialog.is_none() && !self.inside_graph();
        self.uia.as_mut().unwrap().want_focus(wanted);
    }

    /// The accessible document is in use (then the status line does not also say equations).
    pub(super) fn uia_active(&self) -> bool {
        #[cfg(windows)]
        {
            self.uia.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}
