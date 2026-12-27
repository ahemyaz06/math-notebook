//! Drawing the window: the toolbar, the document with its equations and graphs, the status line.
use super::*;

impl NotebookApp {
    /// F2: the numbers in descriptions of graphs read from a PDF, rounded or as read (a setting).
    pub(super) fn toggle_line_numbers(&mut self) {
        let exact = self.settings.get("graph_line_numbers").and_then(|v| v.as_str()) == Some("exact");
        let next = if exact { "rounded" } else { "exact" };
        match nb_core::settings::save(&serde_json::json!({ "graph_line_numbers": next })) {
            Ok(all) => {
                self.settings = all;
                self.refresh_graph_lines();
                self.say(if next == "exact" {
                    "Numbers in graph descriptions: as read from the page, two decimals."
                } else {
                    "Numbers in graph descriptions: rounded to the nearest half or tenth."
                });
            }
            Err(e) => self.say(e),
        }
    }

    fn fonts_ready(ctx: &egui::Context) -> bool {
        ctx.fonts(|f| f.families().iter().any(|fam| *fam == FontFamily::Name("bold".into())))
    }

    /// The document's look: headings larger, bold/italic/underline, equations in maths colour.
    fn layout_job(doc: &Document, wrap: f32, dark: bool, typeset: bool) -> LayoutJob {
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap;
        let text = &doc.text;
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let starts = doc.line_starts();
        let bold_family = FontFamily::Name("bold".into());
        let has_bold = true;
        let base = if dark { Color32::from_gray(230) } else { Color32::from_gray(20) };
        let eq_color = if dark { Color32::from_rgb(140, 190, 255) } else { Color32::from_rgb(0, 70, 160) };
        let quiet = if dark { Color32::from_gray(160) } else { Color32::from_gray(90) };
        let n = chars.len();
        // Runs of one style: cut where a line, an equation or a mark starts or ends. The cut
        // points are found once and sorted, so this is about (characters + equations) work per
        // frame; checking every equation and mark for every character would be characters
        // times equations, which made long documents slow to draw.
        let mut cuts: Vec<usize> = starts.iter().copied().chain(doc.atoms.iter().flat_map(|a| [a.start, a.end()])).chain(doc.marks.iter().flat_map(|m| [m.start, m.end])).filter(|&c| c < n).collect();
        cuts.push(0);
        cuts.push(n);
        cuts.sort_unstable();
        cuts.dedup();
        let mut atoms_by_start: Vec<&crate::doc::Atom> = doc.atoms.iter().collect();
        atoms_by_start.sort_by_key(|a| a.start);
        let mut line = 0usize;
        // Graph descriptions: "Graph:" is bold, and the space after it is as tall as the graph's
        // picture, so the whole first line is, with its words at the bottom: room for the picture.
        for a in doc.atoms.iter().filter(|a| a.kind == AtomKind::Locked && a.end() <= n && doc.blocks[doc.line_of(a.start)].attr("data-graph-id").is_some()) {
            let words = &chars[a.start..a.end()];
            if let Some(sp) = words.iter().position(|c| c.1 == ' ') {
                cuts.extend([a.start + sp, a.start + sp + 1]);
            }
            if let Some(colon) = words.iter().position(|c| c.1 == ':') {
                cuts.push(a.start + colon + 1);
            }
            cuts.push(a.end() - crate::doc::OPEN_GRAPH.len().min(words.len()));
        }
        cuts.sort_unstable();
        cuts.dedup();
        for w in cuts.windows(2) {
            let (i, j) = (w[0], w[1]);
            while line + 1 < starts.len() && starts[line + 1] <= i {
                line += 1;
            }
            let block = &doc.blocks[line.min(doc.blocks.len() - 1)];
            // (atoms do not overlap: the one starting last at or before i, if it reaches i)
            let k = atoms_by_start.partition_point(|a| a.start <= i);
            let atom = k.checked_sub(1).map(|k| atoms_by_start[k]).filter(|a| i < a.end());
            let marks: Vec<&str> = doc.marks.iter().filter(|m| m.start <= i && i < m.end).map(|m| m.tag.as_str()).collect();
            let size = match block.heading_level() {
                Some(1) => 28.0,
                Some(2) => 23.0,
                Some(3) => 20.0,
                Some(_) => 18.0,
                None => 17.0,
            };
            let bold = has_bold && (block.heading_level().is_some() || marks.iter().any(|m| *m == "strong" || *m == "b"));
            let mut fmt = TextFormat {
                font_id: FontId::new(size, if bold { bold_family.clone() } else { FontFamily::Proportional }),
                color: base,
                // a little air above and below a heading
                line_height: block.heading_level().map(|_| size * 1.7),
                ..Default::default()
            };
            // a line the check as I type found not to follow: slightly tinted
            if block.attr("data-live-check").is_some() {
                fmt.background = if dark { Color32::from_rgba_unmultiplied(230, 170, 60, 40) } else { Color32::from_rgba_unmultiplied(255, 190, 60, 60) };
            }
            if marks.iter().any(|m| *m == "em" || *m == "i") {
                fmt.italics = true;
            }
            if marks.iter().any(|m| *m == "u") {
                fmt.underline = Stroke::new(1.0, base);
            }
            match atom.map(|a| &a.kind) {
                Some(AtomKind::Equation { display, .. }) => {
                    // The typed form stays in the text (NVDA reads it, the caret moves through it);
                    // on screen it is covered by the typeset drawing, so it is see-through. A
                    // display equation gets a taller line, so fractions fit.
                    fmt.color = if typeset { Color32::TRANSPARENT } else { eq_color };
                    fmt.font_id = FontId::new(if *display { size * 1.45 } else { size * 1.15 }, FontFamily::Name("maths".into()));
                }
                Some(AtomKind::Locked) if block.attr("data-graph-id").is_some() => {
                    let a = atom.unwrap();
                    let before = &chars[a.start..i];
                    fmt.valign = egui::Align::BOTTOM;
                    if !before.iter().any(|c| c.1 == ':') {
                        fmt.font_id = FontId::new(size, bold_family.clone());
                    } else if text[chars[i].0..].starts_with(crate::doc::OPEN_GRAPH) {
                        fmt.color = quiet;
                    }
                    if chars[i].1 == ' ' && j == i + 1 && !before.iter().any(|c| c.1 == ' ') {
                        fmt.line_height = Some(crate::graphpic::HEIGHT + size * 1.6);
                    }
                }
                Some(AtomKind::Locked) | Some(AtomKind::PageBreak) => {
                    fmt.color = quiet;
                    fmt.italics = true;
                }
                _ => {}
            }
            let leading = if i == starts[line] && !block.lists.is_empty() { 28.0 * block.lists.len() as f32 } else { 0.0 };
            let (bs, be) = (chars[i].0, if j < n { chars[j].0 } else { text.len() });
            // the line's own '\n' goes with it
            job.sections.push(egui::text::LayoutSection { leading_space: leading, byte_range: egui::text::ByteIndex(bs)..egui::text::ByteIndex(be), format: fmt });
        }
        job.text = text.clone();
        if job.sections.is_empty() {
            job.sections.push(egui::text::LayoutSection {
                leading_space: 0.0,
                byte_range: egui::text::ByteIndex(0)..egui::text::ByteIndex(0),
                format: TextFormat { font_id: FontId::new(17.0, FontFamily::Proportional), color: base, ..Default::default() },
            });
        }
        job
    }

    /// The toolbar: the paragraph style; Bold, Italic, Underline (pressed or not, at
    /// the caret); Bullets, Numbering; Equation, Graph, Draw, Check line. Each runs its menu
    /// command. Left and Right move between them, Home and End to the ends; in the style box Up
    /// and Down choose a style; F6 goes on, Escape back to the document. Returns what was chosen.
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) -> Vec<Cmd> {
        use egui::accesskit::{Role, Toggled};
        let (a, b) = self.selection();
        let marks = [("strong", "Bold", "Ctrl+B", Cmd::Bold), ("em", "Italic", "Ctrl+I", Cmd::Italic), ("u", "Underline", "Ctrl+U", Cmd::Underline)];
        let pressed: Vec<bool> = marks.iter().map(|m| self.nb.doc.styled(a, b, m.0)).collect();
        let styles = ["Normal text", "Heading 1", "Heading 2", "Heading 3"];
        let style_cmds = [Cmd::NormalText, Cmd::Heading1, Cmd::Heading2, Cmd::Heading3];
        let style = match self.nb.doc.blocks.get(self.caret_line()).and_then(|bl| bl.heading_level()) {
            Some(l @ 1..=3) => l as usize,
            _ => 0,
        };
        let plain: [(&str, &str, Cmd); 6] = [
            ("Bullets", "Ctrl+Shift+L", Cmd::BulletList),
            ("Numbering", "Ctrl+Shift+7", Cmd::NumberedList),
            ("Equation", "Alt+=", Cmd::InsertEquation),
            ("Graph", "", Cmd::InsertGraph),
            ("Draw", "Ctrl+Shift+G", Cmd::DrawGraph),
            ("Check line", "F9", Cmd::CheckLine),
        ];
        let mut out = Vec::new();
        let mut items: Vec<egui::Response> = Vec::new();
        ui.horizontal(|ui| {
            let r = ui.add(egui::Button::new(format!("Style: {}", styles[style])));
            ui.ctx().accesskit_node_builder(r.id, |n| {
                n.set_role(Role::ComboBox);
                n.set_label("Paragraph style".to_string());
                n.set_value(styles[style].to_string());
                n.set_keyboard_shortcut("Ctrl+Alt+1, 2, 3; Ctrl+Alt+0".to_string());
            });
            items.push(r);
            for (k, (_, name, keys, _)) in marks.iter().enumerate() {
                let text = match k {
                    0 => egui::RichText::new(*name).strong(),
                    1 => egui::RichText::new(*name).italics(),
                    _ => egui::RichText::new(*name).underline(),
                };
                let r = ui.add(egui::Button::new(text).selected(pressed[k]));
                ui.ctx().accesskit_node_builder(r.id, |n| {
                    n.set_role(Role::Button);
                    n.set_label(name.to_string());
                    n.set_toggled(if pressed[k] { Toggled::True } else { Toggled::False });
                    n.set_keyboard_shortcut(keys.to_string());
                });
                items.push(r);
            }
            for (i, (name, keys, _)) in plain.iter().enumerate() {
                if i == 2 {
                    ui.separator();
                }
                let r = ui.button(*name);
                if !keys.is_empty() {
                    ui.ctx().accesskit_node_builder(r.id, |n| n.set_keyboard_shortcut(keys.to_string()));
                }
                items.push(r);
            }
        });
        let n = items.len();
        // which control has the focus; F6 (tb_request) gives it to the one that had it last
        let focused = items.iter().position(|r| ui.ctx().memory(|m| m.has_focus(r.id)));
        if self.tb_request {
            items[self.tb_index.min(n - 1)].request_focus();
            self.tb_request = false;
        }
        if let Some(i) = focused {
            self.tb_index = i;
            // Home and End; Up and Down choose a style in the style box (egui moves left and right)
            let (home, end, up, down) = ui.ctx().input_mut(|inp| {
                (
                    inp.consume_key(egui::Modifiers::NONE, Key::Home),
                    inp.consume_key(egui::Modifiers::NONE, Key::End),
                    i == 0 && inp.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                    i == 0 && inp.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                )
            });
            if home || end {
                self.tb_index = if home { 0 } else { n - 1 };
                items[self.tb_index].request_focus();
            }
            if up || down {
                let next = if down { (style + 1).min(3) } else { style.saturating_sub(1) };
                if next != style {
                    out.push(style_cmds[next]);
                }
            }
            // the style box keeps Up and Down for itself (they would move the focus otherwise)
            if i == 0 {
                ui.ctx().memory_mut(|m| m.set_focus_lock_filter(items[0].id, egui::EventFilter { vertical_arrows: true, ..Default::default() }));
            }
        }
        self.tb_had_focus = focused.is_some();
        for (i, r) in items.iter().enumerate() {
            if r.clicked() {
                // formatting acts on the document's selection: the document gets the focus back first
                let c = match i {
                    0 => style_cmds[(style + 1) % 4],
                    1..=3 => marks[i - 1].3,
                    _ => plain[i - 4].2,
                };
                if i <= 5 {
                    self.focus_doc = true;
                }
                out.push(c);
            }
        }
        out
    }

    /// Whether the status line says its messages out loud. On unless turned off in Settings (off,
    /// a new user would hear nothing of equations, headings, table cells or the sound lessons).
    /// Off, it is read with F6 or NVDA+End. Graph mode always speaks: its words are how it says
    /// where you are.
    fn status_speaks(&self) -> bool {
        self.graph.is_some()
            || setting_bool(&self.settings, "status_speaks", true)
            || std::env::var("MATH_NOTEBOOK_STATUS_SPEAKS").as_deref() == Ok("1")
    }

    pub(super) fn status_bar(&mut self, ui: &mut egui::Ui) {
        // The last message, then where you are: the line and the word count. It speaks only when
        // asked to (status_speaks); F6 goes to it. NVDA+End finds it by its place (below), and the
        // NVDA add-on, when it is installed, by its id "nb-status".
        if self.words_cache.0 != self.nb.doc.revision {
            self.words_cache = (self.nb.doc.revision, self.nb.doc.word_count());
        }
        let where_ = if self.graph.is_some() {
            String::new()
        } else {
            let words = self.words_cache.1;
            format!("Line {} of {}. {words} {}.", self.caret_line() + 1, self.nb.doc.blocks.len(), if words == 1 { "word" } else { "words" })
        };
        let shown = if self.status.is_empty() { where_.clone() } else if where_.is_empty() { self.status.clone() } else { format!("{}   {where_}", self.status) };
        let speaks = self.status_speaks();
        // (spoken: only the message; a zero-width space makes the same message count as new, so
        // NVDA says it again)
        let text = if speaks {
            if self.status_flip { format!("{}\u{200B}", self.status) } else { self.status.clone() }
        } else {
            shown.clone()
        };
        let r = ui.add(egui::Label::new(egui::RichText::new(&shown).size(15.0)).wrap().sense(egui::Sense::focusable_noninteractive()));
        if self.focus_status {
            r.request_focus();
            self.focus_status = false;
        }
        self.status_had_focus = ui.ctx().memory(|m| m.has_focus(r.id));
        // NVDA+End without an add-on: NVDA takes the element at the window's bottom-left corner
        // and looks up from it for a status bar (NVDA's api.getStatusBar). So the window's root
        // element has the window's inside as its box (egui gives it none, and then Windows uses
        // the outer frame, whose corner is off the window), and the status line's element covers
        // the whole bottom strip, margins included, down to that corner.
        let window = ui.ctx().content_rect();
        let strip = egui::Rect::from_min_max(egui::pos2(window.left(), ui.max_rect().top().min(r.rect.top())), window.right_bottom());
        let bounds = |b: egui::Rect| egui::accesskit::Rect { x0: b.min.x as f64, y0: b.min.y as f64, x1: b.max.x as f64, y1: b.max.y as f64 };
        ui.ctx().accesskit_node_builder(egui::accesskit_root_id(), |n| n.set_bounds(bounds(window)));
        ui.ctx().accesskit_node_builder(r.id, |n| {
            n.set_bounds(bounds(strip));
            n.set_role(egui::accesskit::Role::Status);
            n.set_live(if speaks { egui::accesskit::Live::Polite } else { egui::accesskit::Live::Off });
            n.set_author_id("nb-status".to_string());
            n.set_label(text.clone());
            n.set_value(text);
        });
    }

    pub(super) fn document(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::unique(DOC_ID);
        if let Some((a, b)) = self.set_cursor.take() {
            let mut st = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let n = self.nb.doc.char_count();
            st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(b.min(n)), CCursor::new(a.min(n)))));
            st.store(ui.ctx(), id);
            self.cursor = (a.min(n), b.min(n));
        }
        let dark = ui.visuals().dark_mode;
        let typeset = setting_bool(&self.settings, "typeset_equations", true) && Self::fonts_ready(ui.ctx());
        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
            // SAFETY: the type is checked first (egui's own way of downcasting a TextBuffer).
            let doc = if egui::TextBuffer::type_id(buf) == std::any::TypeId::of::<Document>() {
                Some(unsafe { &*(buf as *const dyn egui::TextBuffer as *const Document) })
            } else {
                None
            };
            let job = match doc {
                Some(d) if Self::fonts_ready(ui.ctx()) => Self::layout_job(d, wrap, dark, typeset),
                _ => LayoutJob::simple(buf.as_str().to_string(), FontId::proportional(17.0), Color32::GRAY, wrap),
            };
            // one glyph per character, or the caret and the lines NVDA reads drift (glyphs.rs)
            crate::glyphs::lay_out(job, |job| ui.fonts_mut(|f| f.layout_job(job)))
        };
        let rev_before = self.nb.doc.revision;
        let snap = if self.burst_open { None } else { Some(self.snapshot()) };
        // Ctrl+Right and Ctrl+Left step over an equation as one word, as Word does: stepping
        // through its typed letters would make NVDA say the whole equation at each step.
        let (word_step, word_shift) = ui.input(|i| {
            let ctrl = i.modifiers.command && !i.modifiers.alt;
            let dir = if ctrl && i.key_pressed(Key::ArrowRight) { 1 } else if ctrl && i.key_pressed(Key::ArrowLeft) { -1 } else { 0 };
            (dir, i.modifiers.shift)
        });
        let before_word_step = self.cursor;
        // On the line that holds a graph's picture egui's caret would be as tall as the picture:
        // it is drawn by paint_graphs instead, as tall as the words.
        let tall = self.doc_galley.as_ref().and_then(|g| Self::tall_caret(g, self.caret())).is_some();
        let caret_stroke = ui.visuals().text_cursor.stroke;
        let area = ui.max_rect();
        let out = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if tall {
                    ui.visuals_mut().text_cursor.stroke.color = Color32::TRANSPARENT;
                }
                egui::TextEdit::multiline(&mut self.nb.doc)
                    .id(id)
                    // (Tab, the arrows and Escape are the document's: Escape would take the focus away)
                    .event_filter(egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
                    .desired_width(f32::INFINITY)
                    .desired_rows(20)
                    .frame(egui::Frame::NONE)
                    .layouter(&mut layouter)
                    .show(ui)
            })
            .inner;
        let resp = out.response.response.clone();
        if self.focus_doc && self.dialog.is_none() && self.graph.is_none() {
            resp.request_focus();
            self.focus_doc = false;
        }
        // typing: one undo step per burst
        if self.nb.doc.revision != rev_before {
            if let Some(s) = snap {
                self.undo.push(s);
                self.redo.clear();
            }
            self.burst_open = true;
            self.last_edit = Instant::now();
        } else if self.burst_open
            && (self.last_edit.elapsed() > Duration::from_millis(900) || out.cursor_range.is_some_and(|r| (r.primary.index.0, r.secondary.index.0) != self.cursor))
        {
            // (or the cursor moved, or words were selected: what is typed next is a step of its own)
            self.burst_open = false;
        }
        if let Some(fix) = self.nb.doc.cursor_fix.take() {
            self.set_cursor = Some((fix, fix));
        } else if self.nb.doc.refused.is_some() && self.nb.doc.revision == rev_before {
            self.set_cursor = Some(before_word_step); // nothing was changed: the cursor stays
        }
        if let Some(msg) = self.nb.doc.refused.take() {
            self.say(msg);
        }
        if let Some(r) = out.cursor_range {
            self.cursor = (r.primary.index.0, r.secondary.index.0);
            if word_step != 0 && self.uia.is_some() {
                // The accessible document: NVDA reads the word at the caret by the document's own
                // word rule (accessible-doc's text units), so Ctrl+Right goes to the start of the
                // next such word and Ctrl+Left to the start of this one or the one before. egui's
                // own steps stop at word ends and on both sides of punctuation, and NVDA would then
                // say "space", a comma twice, or the line break.
                let to = self.doc_word_step(before_word_step.0, word_step);
                let other = if word_shift { before_word_step.1 } else { to };
                self.set_cursor = Some((to, other));
                self.cursor = (to, other);
            } else if word_step != 0 {
                let p = self.cursor.0;
                if let Some(a) = self.nb.doc.atoms.iter().find(|a| matches!(a.kind, AtomKind::Equation { .. }) && a.start < p && p < a.end()) {
                    let to = if word_step > 0 { a.end() } else { a.start };
                    let other = if word_shift { self.cursor.1 } else { to };
                    self.set_cursor = Some((to, other));
                    self.cursor = (to, other);
                }
            }
        }
        if self.nb.doc.revision != rev_before {
            // the line typed on is checked when typing stops, or on leaving it (check as I type)
            let l = self.caret_line();
            if !self.live_lines.contains(&l) {
                self.live_lines.push(l);
            }
            self.live_rev = self.nb.doc.revision;
            self.live_edit = Instant::now();
        }
        #[cfg(windows)]
        {
            let ppp = ui.ctx().pixels_per_point();
            // egui's own focus, not resp.has_focus(): that one is false whenever the main window
            // has not the Windows focus, which is the case while the document's child window has it
            let focused = ui.ctx().memory(|m| m.has_focus(resp.id));
            self.sync_uia_document(out.galley.clone(), out.galley_pos, area, ppp, focused);
        }
        // The document's name for NVDA, and each equation as a maths object with MathCAT's words.
        let ctx = ui.ctx().clone();
        ctx.accesskit_node_builder(resp.id, |n| {
            n.set_label("Document");
        });
        let galley = out.galley.clone();
        let origin = out.galley_pos;
        self.doc_galley = Some(galley.clone());
        self.paint_graphs(ui, &galley, origin, caret_stroke);
        let eqs: Vec<(usize, String, bool, usize, usize)> = self
            .nb
            .doc
            .equations()
            .map(|(i, a)| match &a.kind {
                AtomKind::Equation { latex, display, .. } => (i, latex.clone(), *display, a.start, a.end()),
                _ => unreachable!(),
            })
            .collect();
        {
            for (i, latex, display, s, e) in eqs {
                let words = match self.speech.cached(&latex, display) {
                    Some(Some(w)) => w,
                    _ => format!("Equation: {}", latex_to_plain(&latex)),
                };
                let a = galley.pos_from_cursor(CCursor::new(s));
                let b = galley.pos_from_cursor(CCursor::new(e));
                let rect = a.union(b).translate(origin.to_vec2());
                // A child area of the document (no space taken) that is the equation's node.
                let child = ui.new_child(egui::UiBuilder::new().id_salt(("equation", i)).accessibility_parent(resp.id).max_rect(rect));
                ctx.accesskit_node_builder(child.scope_id(), |n| {
                    n.set_role(egui::accesskit::Role::Math);
                    n.set_label(words);
                    n.set_description(format!("LaTeX: {latex}"));
                    n.set_bounds(egui::accesskit::Rect { x0: rect.min.x as f64, y0: rect.min.y as f64, x1: rect.max.x as f64, y1: rect.max.y as f64 });
                });
            }
        }

        if typeset {
            self.paint_equations(ui, &galley, origin);
        }
        // an empty answer line shows its words greyed (a placeholder, like a web form's)
        for line in 0..self.nb.doc.blocks.len() {
            if let Some(words) = self.answer_placeholder(line) {
                let (s, _) = self.nb.doc.line_range(line);
                let at = galley.pos_from_cursor(CCursor::new(s)).translate(origin.to_vec2());
                ui.painter().text(at.left_top() + egui::vec2(2.0, 0.0), egui::Align2::LEFT_TOP, words, FontId::new(17.0, FontFamily::Proportional), ui.visuals().weak_text_color());
            }
        }

        // list bullets and numbers, drawn in the space before the line (for sighted helpers)
        let painter = ui.painter();
        // a line the check as I type found not to follow: a thin mark in the margin
        let flag = if ui.visuals().dark_mode { Color32::from_rgb(230, 170, 60) } else { Color32::from_rgb(200, 120, 0) };
        for line in (0..self.nb.doc.blocks.len()).filter(|&l| self.nb.doc.blocks[l].attr("data-live-check").is_some()) {
            let (s, e) = self.nb.doc.line_range(line);
            let a = galley.pos_from_cursor(CCursor::new(s)).translate(origin.to_vec2());
            let b = galley.pos_from_cursor(CCursor::new(e)).translate(origin.to_vec2());
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(a.min.x - 7.0, a.min.y + 1.0), egui::pos2(a.min.x - 4.0, b.max.y - 1.0)), 1.0, flag);
        }
        let mut number = std::collections::HashMap::<u32, usize>::new();
        for (line, b) in self.nb.doc.blocks.iter().enumerate() {
            let Some(level) = b.lists.last() else { continue };
            let (s, _) = self.nb.doc.line_range(line);
            let r = galley.pos_from_cursor(CCursor::new(s)).translate(origin.to_vec2());
            let mark = if level.ordered {
                let k = number.entry(level.id).or_insert(0);
                *k += 1;
                format!("{k}.")
            } else {
                "•".into()
            };
            painter.text(egui::pos2(r.min.x - 18.0, r.center().y), egui::Align2::CENTER_CENTER, mark, FontId::proportional(16.0), ui.visuals().text_color());
        }

        self.after_caret_move(resp.has_focus());
    }

    /// The caret's box on a line made tall by a graph's picture: only as tall as the words.
    fn tall_caret(galley: &egui::Galley, caret: usize) -> Option<egui::Rect> {
        let r = galley.pos_from_cursor(CCursor::new(caret));
        (r.height() > crate::graphpic::HEIGHT).then(|| egui::Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 22.0), r.max))
    }

    /// Each graph drawn above its description, with a thin frame round both; answer lines as boxes.
    fn paint_graphs(&mut self, ui: &egui::Ui, galley: &egui::Galley, origin: egui::Pos2, caret: Stroke) {
        let clip = ui.clip_rect();
        let dark = ui.visuals().dark_mode;
        let edge = Stroke::new(1.0, if dark { Color32::from_gray(90) } else { Color32::from_gray(185) });
        let right = origin.x + galley.size().x.max(ui.max_rect().width() - 24.0);
        for line in 0..self.nb.doc.blocks.len() {
            let graph = self.graph_line_at(line);
            let answer = self.nb.doc.blocks[line].has_class("answer");
            if graph.is_none() && !answer {
                continue;
            }
            let (s, e) = self.nb.doc.line_range(line);
            let a = galley.pos_from_cursor(CCursor::new(s)).translate(origin.to_vec2());
            let b = galley.pos_from_cursor(CCursor::new(e)).translate(origin.to_vec2());
            if b.max.y < clip.min.y || a.min.y > clip.max.y {
                continue;
            }
            let whole = egui::Rect::from_min_max(egui::pos2(origin.x - 6.0, a.min.y), egui::pos2(right, b.max.y + 2.0));
            ui.painter().rect_stroke(whole, 4.0, edge, egui::StrokeKind::Inside);
            if a.height() > crate::graphpic::HEIGHT
                && let Some(pic) = graph.and_then(|id| self.picture_of(&id))
            {
                let width = crate::graphpic::WIDTH.min(whole.width() - 12.0);
                let r = egui::Rect::from_min_size(egui::pos2(origin.x, a.min.y + 6.0), egui::vec2(width, crate::graphpic::HEIGHT - 6.0));
                pic.paint(ui.painter(), r, dark);
            }
        }
        if let Some(r) = Self::tall_caret(galley, self.caret()) {
            let r = r.translate(origin.to_vec2());
            ui.painter().line_segment([r.left_top(), r.left_bottom()], caret);
        }
    }

    /// Each equation drawn typeset over its (see-through) typed form.
    fn paint_equations(&mut self, ui: &egui::Ui, galley: &egui::Galley, origin: egui::Pos2) {
        let painter = ui.painter();
        let bg = ui.visuals().panel_fill;
        let sel_bg = ui.visuals().selection.bg_fill;
        let fg = if ui.visuals().dark_mode { Color32::from_rgb(170, 205, 255) } else { Color32::from_rgb(0, 50, 130) };
        let (sa, sb) = self.selection();
        let clip = ui.clip_rect();
        if self.typeset_scaled.len() > 4000 {
            self.typeset_scaled.clear(); // (sizes made for widths the window no longer has)
        }
        for a in self.nb.doc.atoms.iter() {
            let AtomKind::Equation { latex, display, .. } = &a.kind else { continue };
            let r0 = galley.pos_from_cursor(CCursor::new(a.start)).translate(origin.to_vec2());
            let r1 = galley.pos_from_cursor(CCursor::new(a.end())).translate(origin.to_vec2());
            if r1.max.y < clip.min.y || r0.min.y > clip.max.y {
                continue;
            }
            let one_row = (r0.min.y - r1.min.y).abs() < 1.0;
            let rect = if one_row {
                egui::Rect::from_min_max(egui::pos2(r0.min.x, r0.min.y), egui::pos2(r1.max.x.max(r0.min.x + 4.0), r0.max.y))
            } else {
                egui::Rect::from_min_max(r0.min, egui::pos2(origin.x + galley.size().x, r0.max.y))
            };
            let selected = sa < sb && a.start < sb && sa < a.end();
            painter.rect_filled(rect.shrink2(egui::vec2(1.0, 0.0)), 0.0, if selected { sel_bg } else { bg });
            let line_h = rect.height();
            let base = if *display { 17.0 * 1.15 } else { 17.0 };
            let key = (latex.clone(), *display);
            let b = self.typeset.entry(key).or_insert_with(|| {
                nb_core::tex::latex_to_mathml(latex, *display)
                    .ok()
                    .and_then(|m| crate::mathdraw::layout(&m, base, &crate::mathdraw::EguiMeasure(ui.ctx())))
            });
            let scaled_cache = &mut self.typeset_scaled;
            match b {
                Some(b) => {
                    // smaller when it would not fit the space of the typed form
                    // (never below 30%: a typed form measured as no width, where a long equation wraps
                    // onto the next row, made the scale 0, and a font of size 0 stops egui)
                    let k = (rect.width() / b.w.max(1.0)).min(line_h / (b.asc + b.desc).max(1.0)).clamp(0.3, 1.0);
                    let k = (k * 1000.0).round() / 1000.0;
                    let scaled = if k < 0.999 {
                        scaled_cache
                            .entry((latex.clone(), *display, (k * 1000.0) as u32))
                            .or_insert_with(|| {
                                nb_core::tex::latex_to_mathml(latex, *display)
                                    .ok()
                                    .and_then(|m| crate::mathdraw::layout(&m, base * k, &crate::mathdraw::EguiMeasure(ui.ctx())))
                            })
                            .as_ref()
                    } else {
                        None
                    };
                    let shown = scaled.unwrap_or(b);
                    let h = shown.asc + shown.desc;
                    let baseline = rect.center().y + (shown.asc - h / 2.0);
                    crate::mathdraw::paint(painter, shown, egui::pos2(rect.min.x + 1.0, baseline), fg);
                }
                None => {
                    painter.text(rect.left_center(), egui::Align2::LEFT_CENTER, latex_to_plain(latex), FontId::new(base, FontFamily::Name("maths".into())), fg);
                }
            }
        }
        // the caret, drawn again on top (an equation's drawing must not hide it)
        if self.caret() == self.selection().1 || sa == sb {
            let c = galley.pos_from_cursor(CCursor::new(self.caret())).translate(origin.to_vec2());
            if self.nb.doc.atoms.iter().any(|a| matches!(a.kind, AtomKind::Equation { .. }) && a.start <= self.caret() && self.caret() <= a.end()) {
                painter.line_segment([c.left_top(), c.left_bottom()], Stroke::new(2.0, ui.visuals().text_cursor.stroke.color));
            }
        }
    }

    /// Said when the cursor comes to a new kind of line (heading, list) or to an equation.
    fn after_caret_move(&mut self, focused: bool) {
        if !focused {
            return;
        }
        let line = self.caret_line();
        let mut words = Vec::new();
        if line != self.last_line {
            self.live_arrived = Some(line);
            let k = self.nb.doc.blocks.get(line).map(|b| b.kind_words()).unwrap_or_default();
            let before = self.nb.doc.blocks.get(self.last_line).map(|b| b.kind_words()).unwrap_or_default();
            // (headings and tables are said by NVDA itself from the accessible document)
            let said_by_document = self.uia_active() && (k.starts_with("heading") || k == "table row");
            if !k.is_empty() && k != before && !said_by_document {
                words.push(k);
            }
            if !self.uia_active()
                && let Some(p) = self.answer_placeholder(line)
            {
                words.push(format!("{p}, blank"));
            }
            self.last_line = line;
        }
        // In a table: which cell, as NVDA says it in Word ("row 2, column 1"), and its text.
        // (With the accessible document NVDA says the row and column itself.)
        let cell = self.nb.doc.cell_at(self.caret());
        if cell != self.last_cell {
            if let Some((l, c)) = cell.filter(|_| !self.uia_active()) {
                let row = self.nb.doc.table_lines(l).iter().position(|&x| x == l).unwrap_or(0) + 1;
                let (a, b) = self.nb.doc.cell_bounds(l)[c];
                let t: String = self.nb.doc.text.chars().skip(a).take(b - a).collect();
                words.retain(|w| w != "table row");
                words.push(format!("row {row}, column {}{}", c + 1, if t.trim().is_empty() { ", blank".to_string() } else { format!(": {}", t.trim()) }));
            }
            self.last_cell = cell;
        }
        if setting_bool(&self.settings, "say_equations", true) && !self.uia_active() {
            match self.nb.doc.equation_near(self.caret()) {
                Some(i) => {
                    if let AtomKind::Equation { latex, display, .. } = self.nb.doc.atoms[i].kind.clone() {
                        let key = (i, latex.clone());
                        if self.announced_eq.as_ref() != Some(&key) {
                            self.announced_eq = Some(key);
                            words.push(self.equation_words(&latex, display));
                        }
                    }
                }
                None => self.announced_eq = None,
            }
        }
        if !words.is_empty() {
            self.pending_announce = Some((Instant::now() + ANNOUNCE_PAUSE, words.join(". ")));
        }
    }
}
