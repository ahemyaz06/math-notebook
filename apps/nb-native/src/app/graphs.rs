//! Graphs: making one, its line in the document (F4, Shift+F4, F2), its picture, and graph mode's
//! side of the window.
use super::*;

/// What a graph's line begins with: "Graph", or "Graph, estimated from the picture".
pub(super) fn graph_prefix(line: &str) -> String {
    crate::re(r"^[^:]{1,40}:").find(line).map(|m| m.as_str().trim_end_matches(':').to_string()).unwrap_or_else(|| "Graph".into())
}

impl NotebookApp {
    /// A graph of either kind, or a matrix, is open in place of the document.
    pub(super) fn inside_graph(&self) -> bool {
        self.graph.is_some() || self.diagram.is_some() || self.matrix.is_some()
    }

    pub(super) fn graph_line_at(&self, line: usize) -> Option<String> {
        self.nb.doc.blocks.get(line).and_then(|b| b.attr("data-graph-id")).map(String::from)
    }

    /// A graph of the equation at the caret, put in a new line below it.
    pub(super) fn insert_graph(&mut self, explore: bool) {
        let Some(i) = self.equation_at_caret() else {
            self.say("Put the cursor on an equation first (y = ...), then insert the graph.");
            return;
        };
        let AtomKind::Equation { latex, .. } = self.nb.doc.atoms[i].kind.clone() else { return };
        let line = self.nb.doc.line_of(self.nb.doc.atoms[i].start);
        if let Err(e) = self.put_graph(&[latex], line, explore) {
            self.say(e);
        }
    }

    /// Insert > Graph from equations: a box for one function on each line (the equations on
    /// this line are in it to start with), so one graph can hold several functions.
    pub(super) fn open_graph_box(&mut self) {
        let line = self.caret_line();
        let text = self.line_equations(line).iter().map(|l| latex_to_plain(l)).collect::<Vec<_>>().join("
");
        self.say("Graph from equations. Type one function on each line, for example y = x^2 and y = 2x + 3, then Control+Enter.");
        self.dialog = Some(Dialog::GraphBox { text, line, error: String::new(), first: true });
    }

    /// The box's lines as LaTeX: each line typed maths or LaTeX (a comment after # is left out).
    pub(super) fn graph_box_latex(text: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for (k, raw) in text.lines().enumerate() {
            let line = Self::code_of(raw);
            if line.trim().is_empty() {
                continue;
            }
            match Self::to_latex(line.trim()) {
                Ok(l) if !l.is_empty() => out.push(l),
                Ok(_) => {}
                Err(e) => return Err(format!("Line {}: {e}", k + 1)),
            }
        }
        if out.is_empty() {
            return Err("Type at least one function, for example y = x^2.".into());
        }
        Ok(out)
    }

    /// A graph of these functions in a new line under `line`; graph mode opens when `explore`.
    pub(super) fn put_graph(&mut self, latexes: &[String], line: usize, explore: bool) -> Result<(), String> {
        let rec = graph::make_graph(latexes, 0)?;
        let id = self.nb.new_graph_id();
        self.nb.set_graph(&id, &rec);
        self.begin_step();
        let line = self.nb.doc.end_of_table(line);
        let (_, le) = self.nb.doc.line_range(line);
        self.nb.doc.insert(le, "\n");
        let text = crate::doc::graph_line_text("Graph", &rec.summary);
        self.fill_graph_line(line + 1, &id, &text);
        if explore {
            self.explore(&id);
        } else {
            self.say(text);
        }
        Ok(())
    }

    /// The empty line a new graph goes in: this one when it is blank (not the first, or nothing
    /// could be typed above the graph), otherwise a new one after it, or after its table.
    pub(super) fn line_for_graph(&mut self, line: usize) -> usize {
        let line = self.nb.doc.end_of_table(line);
        if line > 0 && self.is_blank_line(line) && self.nb.doc.blocks[line].row.is_none() {
            let (ls, le) = self.nb.doc.line_range(line);
            self.nb.doc.delete(ls, le);
            return line;
        }
        let (_, le) = self.nb.doc.line_range(line);
        self.nb.doc.insert(le, "\n");
        line + 1
    }

    /// The empty line `line` becomes the line of the graph `id`, with the caret at its start.
    pub(super) fn fill_graph_line(&mut self, line: usize, id: &str, text: &str) {
        let mut block = Block::paragraph();
        block.attrs = vec![("class".into(), "graph-line".into()), ("data-graph-id".into(), id.into())];
        self.nb.doc.blocks[line] = block;
        let (start, _) = self.nb.doc.line_range(line);
        self.nb.doc.insert(start, text);
        self.nb.doc.atoms.push(crate::doc::Atom { start, len: text.chars().count(), kind: AtomKind::Locked });
        self.nb.doc.atoms.sort_by_key(|a| a.start);
        self.nb.doc.unmark_graphs();
        self.set_cursor = Some((start, start));
    }

    pub(super) fn explore(&mut self, id: &str) {
        if let Some(typed) = self.typed_diagram(id) {
            self.explore_diagram(id, &typed);
            return;
        }
        let Some(rec) = self.nb.graph(id) else {
            self.say("This graph is not in the notebook's file.");
            return;
        };
        let step = self.settings.get("step").and_then(|v| v.as_f64()).unwrap_or(0.5);
        match GraphMode::open(id, &rec, step, &mut self.engine) {
            Ok((mut g, words)) => {
                // the teacher's locks (a graph the student made in a locked copy gets the copy's)
                g.locks = self.nb.graph_locks(id);
                // (the slope sound setting must not give the slope the teacher locked)
                g.slope_sound = setting_bool(&self.settings, "slope_sound", false) && !g.locks.has(crate::locks::Lock::Slope);
                g.instant_steps = setting_bool(&self.settings, "instant_steps", false);
                self.engine.glide = setting_bool(&self.settings, "pitch_glide", true);
                g.read_only = self.nb.doc.read_only;
                g.play_ms = self.settings.get("play_speed_ms").and_then(|v| v.as_u64()).unwrap_or(400);
                self.graph = Some(g);
                self.say(words);
            }
            Err(e) => self.say(e),
        }
    }

    /// Q in graph mode: the question the graph belongs to, the nearest line with words above
    /// its graph line (Ctrl+G puts the graph under the equation, so it is the line above that).
    fn graph_question(&self) -> String {
        let Some(id) = self.graph.as_ref().map(|g| g.graph_id.clone()) else { return String::new() };
        let Some(at) = self.nb.doc.blocks.iter().position(|b| b.attr("data-graph-id") == Some(id.as_str())) else {
            return "This graph has no question above it.".into();
        };
        for l in (0..at).rev() {
            if self.graph_line_at(l).is_some() {
                continue;
            }
            let (s, e) = self.nb.doc.line_range(l);
            let words: String = self.nb.doc.text.chars().enumerate().skip(s).take(e - s)
                .filter(|(p, _)| !self.nb.doc.atoms.iter().any(|a| matches!(a.kind, AtomKind::Equation { .. }) && a.start <= *p && *p < a.end()))
                .map(|(_, c)| c)
                .collect();
            if words.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() >= 2) {
                return format!("Question: {}", self.line_spoken(l));
            }
        }
        "This graph has no question above it.".into()
    }

    /// A graph's words: its description, with the numbers of a graph read from a page rounded
    /// (the nearest half when that close, else one decimal) unless Settings asks for them as read.
    pub(super) fn graph_words(&self, g: &serde_json::Value) -> String {
        let words = g.get("summary").and_then(|v| v.as_str()).unwrap_or("no description.").to_string();
        let from_page = g.get("curves").is_some_and(|c| c.is_array())
            && g.get("read").is_none()
            && g.get("asEquation").is_none()
            && g.get("functions").and_then(|f| f.as_array()).is_none_or(|a| a.is_empty())
            && g.get("equations").and_then(|f| f.as_array()).is_none_or(|a| a.is_empty());
        let rounded = self.settings.get("graph_line_numbers").and_then(|v| v.as_str()) != Some("exact");
        if !(rounded && from_page) {
            return words;
        }
        crate::re(r"(−|-|minus )?(\d+\.\d+)")
            .replace_all(&words, |c: &regex::Captures| {
                let v: f64 = c[2].parse().unwrap_or(0.0);
                let half = (v * 2.0).round() / 2.0;
                let r = if (v - half).abs() <= 0.06 + 1e-9 { half } else { (v * 10.0).round() / 10.0 };
                let sign = if r == 0.0 { "" } else { c.get(1).map(|m| m.as_str()).unwrap_or("") };
                format!("{sign}{}", crate::graph::format_number(r))
            })
            .to_string()
    }

    fn first_sentence(words: &str) -> Option<String> {
        let re = crate::re(r"^(.*?[.!?])\s+\S");
        let first = re.captures(words)?[1].to_string();
        (first.len() < words.trim().len()).then_some(first)
    }

    /// Write a graph line's words again (short or full, numbers as chosen).
    pub(super) fn write_graph_line(&mut self, line: usize) {
        let Some(id) = self.graph_line_at(line) else { return };
        let Some((_, g)) = self.nb.graphs.iter().find(|(k, _)| *k == id).map(|(k, v)| (k.clone(), v.clone())) else { return };
        let words = self.graph_words(&g);
        let current = self.nb.doc.line_text(line);
        let prefix = graph_prefix(&current);
        let short_attr = self.nb.doc.blocks[line].attr("data-short") == Some("true");
        let first = if short_attr { Self::first_sentence(&words) } else { None };
        if short_attr && first.is_none() {
            self.nb.doc.blocks[line].attrs.retain(|(k, _)| k != "data-short");
        }
        let text = match first {
            Some(f) => crate::doc::line_of_graph(&g, &prefix, &format!("{f} The rest of the description is hidden; F4 shows it.")),
            None => crate::doc::line_of_graph(&g, &prefix, &words),
        };
        if current != text {
            let (_, end) = self.nb.doc.line_range(line);
            let before = self.nb.doc.char_count();
            let (a, b) = self.set_cursor.unwrap_or(self.cursor);
            self.nb.doc.set_locked_line(line, &text);
            // the caret stays at the letter it is at, below a description that got longer or shorter
            let (start, now) = self.nb.doc.line_range(line);
            let moved = |p: usize| if p > end { p + self.nb.doc.char_count() - before } else if p > start { p.min(now) } else { p };
            let after = (moved(a), moved(b));
            if after != (a, b) {
                self.cursor = after;
                self.set_cursor = Some(after);
            }
        }
    }

    /// After opening: graph lines whose words depend on the settings are written again.
    pub(super) fn refresh_graph_lines(&mut self) {
        let rev = self.nb.doc.revision;
        for l in 0..self.nb.doc.blocks.len() {
            if self.graph_line_at(l).is_some() {
                let short = self.nb.doc.blocks[l].attr("data-short").is_some();
                let id = self.graph_line_at(l).unwrap();
                let mut from_page = false;
                let mut told = false;
                if let Some((_, g)) = self.nb.graphs.iter_mut().find(|(k, _)| *k == id) {
                    from_page = g.get("curves").is_some();
                    if let Some(words) = graph::retold(g, nb_core::vector_graph::describe) {
                        g["summary"] = words.into();
                        told = true;
                    }
                }
                if short || from_page || told {
                    self.write_graph_line(l);
                }
                // a notebook saved before graph lines said "Description:"
                let text = self.nb.doc.line_text(l);
                let prefix = graph_prefix(&text);
                if let Some(words) = text.strip_prefix(&format!("{prefix}: "))
                    && !words.starts_with(crate::doc::DESCRIBED)
                {
                    self.nb.doc.set_locked_line(l, &format!("{prefix}: {}{words}", crate::doc::DESCRIBED));
                }
            }
        }
        self.nb.doc.revision = rev; // only shown differently: not a change to the notebook
    }

    /// F4 on a graph line: its description in full, or only its first sentence. Shift+F4: every graph.
    pub(super) fn toggle_graph_words(&mut self, all: bool) {
        let here = self.caret_line();
        let lines: Vec<usize> = if all {
            (0..self.nb.doc.blocks.len()).filter(|&l| self.graph_line_at(l).is_some()).collect()
        } else if self.graph_line_at(here).is_some() {
            vec![here]
        } else {
            vec![]
        };
        if lines.is_empty() {
            self.say(if all { "There is no graph in this document." } else { "Move to a graph line first. F4 there shows or hides its description; Shift+F4 does that for every graph." });
            return;
        }
        let able: Vec<usize> = lines
            .into_iter()
            .filter(|&l| {
                let id = self.graph_line_at(l).unwrap();
                self.nb.graphs.iter().find(|(k, _)| *k == id).is_some_and(|(_, g)| Self::first_sentence(g.get("summary").and_then(|v| v.as_str()).unwrap_or("")).is_some())
            })
            .collect();
        if able.is_empty() {
            self.say(if all { "No graph here has more than one sentence of description." } else { "This description is one sentence; there is nothing to hide." });
            return;
        }
        let hide = if all { able.iter().all(|&l| self.nb.doc.blocks[l].attr("data-short") != Some("true")) } else { self.nb.doc.blocks[able[0]].attr("data-short") != Some("true") };
        self.begin_step();
        for &l in &able {
            let b = &mut self.nb.doc.blocks[l];
            b.attrs.retain(|(k, _)| k != "data-short");
            if hide {
                b.attrs.push(("data-short".into(), "true".into()));
            }
            self.write_graph_line(l);
        }
        if self.graph_line_at(here).is_some() {
            let (s, _) = self.nb.doc.line_range(here);
            self.set_cursor = Some((s, s));
        }
        let count = format!("{} {}", able.len(), if able.len() == 1 { "graph" } else { "graphs" });
        let words = if all {
            if hide { format!("Descriptions hidden for {count}. Shift+F4 shows them again.") } else { format!("Descriptions shown for {count}.") }
        } else if hide {
            "Description hidden. F4 shows it again.".to_string()
        } else {
            let id = self.graph_line_at(able[0]).unwrap();
            let g = self.nb.graphs.iter().find(|(k, _)| *k == id).map(|(_, g)| g.clone()).unwrap_or_default();
            format!("Description shown. {}", self.graph_words(&g))
        };
        self.say(words);
    }

    /// For tests: graph mode, when it is open.
    pub fn graph_mode(&self) -> Option<&GraphMode> {
        self.graph.as_ref()
    }

    /// For tests: the graph menu's items (Ctrl+Enter), when it is open.
    pub fn graph_menu_words(&self) -> Option<Vec<String>> {
        match &self.dialog {
            Some(Dialog::GraphMenu { items, .. }) => Some(items.iter().map(|(w, _)| w.clone()).collect()),
            _ => None,
        }
    }

    pub(super) fn graph_key(&mut self, k: GKey) {
        if self.diagram.is_some() {
            self.diagram_command(k); // (chosen in its menu)
            return;
        }
        if k == GKey::Question {
            let words = self.graph_question();
            self.say(words);
            return;
        }
        let Some(g) = self.graph.as_mut() else { return };
        let out = g.key(k, &mut self.engine);
        self.graph_outs(out);
    }

    /// What graph mode asked for: words said, the document changed, a menu or a question.
    pub(super) fn graph_outs(&mut self, out: Vec<Out>) {
        for o in out {
            match o {
                Out::Say(s) => self.say(s),
                Out::Close => {
                    self.graph = None;
                    self.focus_doc = true;
                    // Shown, not said: NVDA reads the document's line whole on its own, and saying
                    // this too would cut the graph line's words in two.
                    self.status = "Back to the document.".into();
                }
                Out::Write { words, latex } => self.write_under_graph(&words, &latex),
                Out::Menu { title, items } => {
                    self.say(title.clone());
                    self.dialog = Some(Dialog::GraphMenu { title, items, selected: 0, first: true, parents: vec![] });
                }
                Out::Ask { title, prompt, default } => {
                    self.say(format!("{title}. {prompt}"));
                    self.dialog = Some(Dialog::Ask { title, prompt, text: default, first: true, error: String::new() });
                }
                Out::Changed => self.graph_changed(),
            }
        }
    }

    /// A graph drawn on (or its equations or size changed): the notebook keeps it, and its line
    /// in the document says the new words.
    fn graph_changed(&mut self) {
        let Some(g) = self.graph.as_ref() else { return };
        let (id, rec) = (g.graph_id.clone(), g.record.clone());
        self.nb.set_graph(&id, &rec);
        if let Some(line) = self.nb.doc.blocks.iter().position(|b| b.attr("data-graph-id") == Some(id.as_str())) {
            self.write_graph_line(line);
        }
        self.nb.doc.revision += 1;
    }

    /// Insert > Graph to draw on (Ctrl+Shift+G): an empty graph, minus 5 to 5 both ways, on a
    /// line of its own here. It opens ready to draw on.
    pub(super) fn draw_graph(&mut self) {
        if self.nb.doc.read_only {
            self.say(crate::doc::READ_ONLY);
            return;
        }
        let rec: graph::GraphRecord = serde_json::from_value(serde_json::json!({
            "summary": "Empty graph, ready to draw on. Shown for x from minus 5 to 5 and y from minus 5 to 5.",
            "span": {"x": [-5, 5], "y": [-5, 5]}, "drawings": [], "functions": [], "points": []
        }))
        .unwrap();
        let id = self.nb.new_graph_id();
        self.nb.set_graph(&id, &rec);
        self.begin_step();
        let line = self.caret_line();
        let text = crate::doc::graph_line_text("Graph", &rec.summary);
        let target = self.line_for_graph(line);
        self.fill_graph_line(target, &id, &text);
        self.explore(&id);
        self.graph_key(GKey::Draw);
    }

    /// Math > Graph > Draw on the graph: Ctrl+D in graph mode; on a graph line it opens it first.
    pub(super) fn edit_graph(&mut self) {
        if let Some(id) = self.diagram_at(self.caret_line()).filter(|_| self.graph.is_none()) {
            self.change_diagram(&id);
            return;
        }
        if self.graph.is_none() {
            let Some(id) = self.graph_line_at(self.caret_line()) else {
                self.say("Move to a graph line first, or press Ctrl+Shift+G for a new graph to draw on.");
                return;
            };
            self.explore(&id);
            if self.graph.is_none() {
                return;
            }
        }
        if !self.graph.as_ref().unwrap().editing() {
            self.graph_key(GKey::Draw);
        }
    }

    /// E in graph mode: the line's words and its equation, on a new line under the graph line
    /// (under the last one written there, so they stay in order).
    pub fn write_under_graph(&mut self, words: &str, latex: &str) {
        let Some(g) = self.graph.as_ref() else { return };
        let id = g.graph_id.clone();
        let Some(graph_line) = self.nb.doc.blocks.iter().position(|b| b.attr("data-graph-id") == Some(id.as_str())) else {
            self.say("Could not write it in the document: the graph line is gone.");
            return;
        };
        self.begin_step();
        let written = *self.written_under.get(&id).unwrap_or(&0);
        let after = (graph_line + written).min(self.nb.doc.blocks.len() - 1);
        let (_, le) = self.nb.doc.line_range(after);
        self.nb.doc.insert(le, "\n");
        self.nb.doc.blocks[after + 1] = Block::paragraph();
        let start = le + 1;
        let n = self.nb.doc.insert(start, words);
        self.nb.doc.insert_equation(start + n, start + n, latex, false);
        self.written_under.insert(id, written + 1);
    }

    /// A graph's picture: made when first seen, and again when the graph has changed.
    pub(super) fn picture_of(&mut self, id: &str) -> Option<std::rc::Rc<crate::graphpic::Drawing>> {
        let rec = &self.nb.graphs.iter().find(|(k, _)| k == id)?.1;
        if let Some((from, pic)) = self.pictures.get(id)
            && from == rec
        {
            return Some(pic.clone());
        }
        let pic = std::rc::Rc::new(crate::graphpic::Drawing::of(rec)?);
        self.pictures.insert(id.to_string(), (rec.clone(), pic.clone()));
        Some(pic)
    }

    pub(super) fn graph_view(&mut self, ui: &mut egui::Ui) {
        let Some(g) = self.graph.as_ref() else { return };
        ui.heading(format!("Graph mode: {}", g.fn_label()));
        ui.label("J and K step, Space plays, period and comma jump, I describes, Escape goes back. F1 lists all the keys.");
        // the description under the picture, one fact a line, as in the document
        let mut words: Vec<char> = g.record.summary.chars().collect();
        for i in crate::graphpic::fact_breaks(&words.clone()) {
            words[i] = '\n';
        }
        let words: String = words.into_iter().collect();
        let room = (words.lines().count().min(8) as f32 * 20.0 + 16.0).min(ui.available_height() * 0.4);
        let size = egui::vec2(ui.available_width().min(900.0), (ui.available_height() - 20.0 - room).max(200.0));
        let (resp, painter) = ui.allocate_painter(size, egui::Sense::click());
        let r = resp.rect;
        let [x0, x1] = g.span.x;
        let [y0, y1] = g.span.y;
        let px = |x: f64| r.min.x + ((x - x0) / (x1 - x0)) as f32 * r.width();
        let py = |y: f64| r.max.y - ((y - y0) / (y1 - y0)) as f32 * r.height();
        let dark = ui.visuals().dark_mode;
        crate::graphpic::frame(&painter, r, g.span.x, g.span.y, !g.is_shape(), dark);
        for (k, f) in g.functions.iter().enumerate() {
            // the function explored is thick; each keeps the colour it has in the document
            let stroke = Stroke::new(if k == g.index { 3.5 } else { 1.5 }, crate::graphpic::colour(k, dark));
            for run in crate::graphpic::curve(f, g.span.x, g.span.y) {
                painter.add(egui::Shape::line(run.iter().map(|&(x, y)| crate::graphpic::place(r, g.span.x, g.span.y, x, y)).collect(), stroke));
            }
        }
        // The points drawn by hand: round for a smooth point, square for a corner or an end,
        // hollow for an open dot; while drawing, lines through the cursor to both axes.
        for (x, y, smooth, open, mine) in g.drawn_points() {
            let c = egui::pos2(px(x), py(y));
            let color = if mine { Color32::from_rgb(30, 110, 220) } else { Color32::GRAY };
            let fill = if open { ui.visuals().extreme_bg_color } else { color };
            if smooth {
                painter.circle(c, 5.0, fill, Stroke::new(2.0, color));
            } else {
                painter.rect(egui::Rect::from_center_size(c, egui::vec2(9.0, 9.0)), 0.0, fill, Stroke::new(2.0, color), egui::StrokeKind::Middle);
            }
        }
        if g.editing() && !g.tracing {
            let guide = Stroke::new(1.0, Color32::from_rgb(220, 120, 0));
            painter.line_segment([egui::pos2(px(g.free.0), r.min.y), egui::pos2(px(g.free.0), r.max.y)], guide);
            painter.line_segment([egui::pos2(r.min.x, py(g.free.1)), egui::pos2(r.max.x, py(g.free.1))], guide);
        }
        let (cx, cy) = if g.tracing && !g.functions.is_empty() { (g.x, g.functions[g.index].y(g.x)) } else { g.free };
        if cy.is_finite() {
            painter.circle_stroke(egui::pos2(px(cx), py(cy)), 7.0, Stroke::new(3.0, Color32::from_rgb(220, 120, 0)));
        }
        // The graph takes the keys; NVDA hears its name when it gets the focus.
        if !resp.has_focus() && self.dialog.is_none() {
            resp.request_focus();
        }
        let label = format!("Graph of {}", g.fn_label());
        egui::ScrollArea::vertical().id_salt("graph-words").show(ui, |ui| ui.label(words));
        ui.ctx().accesskit_node_builder(resp.id, |n| {
            n.set_role(egui::accesskit::Role::Application);
            n.set_label(label);
        });
    }
}
