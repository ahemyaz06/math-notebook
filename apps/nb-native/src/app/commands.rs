//! What each menu command does.
use super::*;

impl NotebookApp {
    /// The first and the last selected line. Shift+Down selects a line and its end: the line after
    /// it, where the selection then stops, is not one of them (as in Word).
    fn selected_lines(&self) -> (usize, usize) {
        let (a, b) = self.selection();
        let (first, last) = (self.nb.doc.line_of(a), self.nb.doc.line_of(b));
        (first, if last > first && self.nb.doc.line_range(last).0 == b { last - 1 } else { last })
    }

    /// A heading or a list for every selected line; what the lines are now.
    fn change_lines(&mut self, none: &str, change: impl Fn(&mut Document, usize)) {
        let (first, last) = self.selected_lines();
        let before = self.nb.doc.blocks.clone();
        self.step(|doc| (first..=last).for_each(|l| change(doc, l)));
        let changed: Vec<usize> = (first..=last).filter(|&l| self.nb.doc.blocks[l] != before[l]).collect();
        let kind = self.nb.doc.blocks[changed.first().copied().unwrap_or(first)].kind_words();
        self.say(match changed.len() {
            0 | 1 if kind.is_empty() => none.to_string(),
            0 | 1 => kind,
            n if kind.is_empty() => format!("{n} lines: {}", none.to_lowercase()),
            n => format!("{n} lines: {kind}"),
        });
    }

    pub fn run(&mut self, cmd: Cmd, ctx: &egui::Context) {
        let line = self.caret_line();
        let changes_document = matches!(
            cmd,
            Cmd::Bold | Cmd::Italic | Cmd::Underline | Cmd::Heading1 | Cmd::Heading2 | Cmd::Heading3 | Cmd::NormalText
                | Cmd::BulletList | Cmd::NumberedList | Cmd::InsertTable | Cmd::TableAddRow | Cmd::TableAddColumn
                | Cmd::TableDeleteRow | Cmd::TableDeleteColumn | Cmd::TableDelete | Cmd::PageBreak | Cmd::EditEquation
                | Cmd::ToEquation | Cmd::ToPlainText | Cmd::ToLatexText | Cmd::ConvertMath | Cmd::CopyEquationDown
                | Cmd::InsertEquation | Cmd::InsertGraph | Cmd::InsertDiagram | Cmd::InsertMatrix | Cmd::Cut | Cmd::Paste | Cmd::PastePlain | Cmd::Replace | Cmd::ClearNote
        );
        // Inside a graph of vertices and edges or a matrix, what is about the whole notebook or the program
        // still works; the rest is for the document, which is not on the screen then.
        if self.diagram.is_some() || self.matrix.is_some() {
            match cmd {
                Cmd::EditEquation if self.matrix.is_some() => return self.matrix_as_text(),
                Cmd::EditEquation | Cmd::EditGraph if self.diagram.is_some() => return self.diagram_command(GKey::Draw),
                Cmd::ExploreGraph if self.diagram.is_some() => return self.diagram_command(GKey::V),
                Cmd::New | Cmd::Open | Cmd::Save | Cmd::SaveAs | Cmd::ExportDocx | Cmd::ExportPdf | Cmd::ExportHtml | Cmd::Recover | Cmd::Print
                | Cmd::Exit | Cmd::Keys | Cmd::UserGuide | Cmd::SoundGuide | Cmd::Settings | Cmd::CheckUpdates | Cmd::About => {}
                _ => {
                    self.say("That is for the document. Press Escape to go back to it first.");
                    return;
                }
            }
        }
        let brings_in = matches!(cmd, Cmd::ImportPdf | Cmd::ImportTex | Cmd::ImportAny | Cmd::GraphFromClipboard | Cmd::SearchPdfs);
        // In graph mode the document is not on the screen: what changes it or moves in it would
        // do so unheard (Ctrl+I would turn italic on there), so it is refused. While drawing,
        // Undo and Redo are the drawing's, from the menu as by Ctrl+Z and Ctrl+Y.
        if let Some(g) = &self.graph {
            if g.editing() && matches!(cmd, Cmd::Undo | Cmd::Redo) {
                self.graph_key(if cmd == Cmd::Undo { GKey::Undo } else { GKey::Redo });
                return;
            }
            let in_document = matches!(
                cmd,
                Cmd::Undo | Cmd::Redo | Cmd::Copy | Cmd::SelectAll | Cmd::Find | Cmd::FindNext | Cmd::FindPrevious
                    | Cmd::NextHeading | Cmd::PreviousHeading | Cmd::HeadingList | Cmd::NextNote | Cmd::PreviousNote
                    | Cmd::Spelling | Cmd::NextMisspelling | Cmd::CheckLine | Cmd::ExploreGraph
                    | Cmd::HideLine | Cmd::HideWords | Cmd::AnswerBox | Cmd::StudentPreview | Cmd::StudentGraph
                    | Cmd::DrawGraph | Cmd::GraphWords | Cmd::GraphWordsAll | Cmd::Interval
            );
            if changes_document || in_document || brings_in {
                self.say("That is for the document. Press Escape to go back to it first.");
                return;
            }
        }
        // The student preview cannot be edited (it says so): its commands that would change it
        // are refused here, as typing is (formatting, equations and tables changed it before).
        if self.nb.doc.read_only && (changes_document || brings_in) {
            self.say(crate::doc::READ_ONLY);
            return;
        }
        // Undo and redo hold the teacher's document: in the preview they put it back in place of
        // the student copy, hidden answers and all, editable, and typing there would be lost on
        // leaving the preview. So they are refused while previewing.
        if self.preview.is_some() && matches!(cmd, Cmd::Undo | Cmd::Redo) {
            self.say(crate::doc::READ_ONLY);
            return;
        }
        match cmd {
            Cmd::New => {
                if self.confirm_discard() {
                    self.nb = Notebook::new();
                    self.path = None;
                    self.after_load();
                    self.clear_draft();
                    self.say("New notebook.");
                }
            }
            Cmd::Open => {
                if !self.confirm_discard() {
                    return;
                }
                if let Some(p) = rfd::FileDialog::new().add_filter("Math Notebook", &["mathnb"]).ask_open() {
                    self.open_path(p);
                }
            }
            Cmd::Save => {
                self.save(false);
            }
            Cmd::SaveAs => {
                self.save(true);
            }
            Cmd::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Undo => match self.undo.pop() {
                Some(s) => {
                    self.redo.push(self.snapshot());
                    self.restore(s);
                    self.say("Undo.");
                }
                None => self.say("Nothing to undo."),
            },
            Cmd::Redo => match self.redo.pop() {
                Some(s) => {
                    self.undo.push(self.snapshot());
                    self.restore(s);
                    self.say("Redo.");
                }
                None => self.say("Nothing to redo."),
            },
            Cmd::Cut => self.copy_selection(true),
            Cmd::Copy => self.copy_selection(false),
            Cmd::Paste => self.paste(false),
            Cmd::GraphFromClipboard => match crate::clipboard::read_image() {
                Some(bytes) => self.paste_picture(bytes, nb_core::pipeline::PASTED_PICTURE_LIMIT),
                None => self.say("There is no picture on the clipboard. Copy a picture of a graph first."),
            },
            Cmd::SearchPdfs => {
                self.dialog = Some(Dialog::Search { query: String::new(), results: vec![], selected: 0, searched: false, first: true, to_list: false });
                self.say("Search all PDFs. Type words, then Enter.");
            }
            Cmd::PastePlain => self.paste(true),
            Cmd::SelectAll => {
                let n = self.nb.doc.char_count();
                self.set_cursor = Some((n, 0));
            }
            Cmd::Find => self.dialog = Some(Dialog::Find { query: self.last_find.clone(), replace: None, first: true }),
            Cmd::Replace => self.dialog = Some(Dialog::Find { query: self.last_find.clone(), replace: Some(String::new()), first: true }),
            Cmd::FindNext => {
                let q = self.last_find.clone();
                self.find(&q, true)
            }
            Cmd::FindPrevious => {
                let q = self.last_find.clone();
                self.find(&q, false)
            }
            Cmd::NextHeading | Cmd::PreviousHeading => {
                let hs = self.heading_lines();
                let next = if cmd == Cmd::NextHeading { hs.iter().find(|(l, _)| *l > line) } else { hs.iter().rev().find(|(l, _)| *l < line) };
                match next {
                    Some((l, _)) => self.go_to_line(*l),
                    None => self.say(if cmd == Cmd::NextHeading { "No heading below." } else { "No heading above." }),
                }
            }
            Cmd::HeadingList => {
                if self.heading_lines().is_empty() {
                    self.say("This notebook has no headings.");
                } else {
                    self.dialog = Some(Dialog::Headings { selected: 0, first: true });
                }
            }
            Cmd::InsertEquation => self.open_equation_dialog(None, None, None),
            Cmd::EditEquation => match (self.diagram_at(line), self.equation_at_caret()) {
                (Some(id), _) => self.change_diagram(&id),
                (None, Some(i)) => {
                    if !self.edit_matrix(i) {
                        self.open_equation_dialog(Some(i), None, None);
                    }
                }
                (None, None) => self.say("No equation here. Press Alt+equals to insert one."),
            },
            Cmd::ToEquation => {
                // Ctrl+Shift+E goes both ways, and says only what the line is now, in short words:
                // "Equation." or "Plain text.", so pressing it again and again it is always clear
                // which way it went. NVDA reads the line itself.
                //
                // Which piece it works on, first match wins:
                // 1. the cursor is on an equation: that equation becomes plain text;
                // 2. the cursor is in the text an equation was just turned into (Ctrl+T, Ctrl+L or
                //    this key): that piece becomes an equation again, LaTeX or plain;
                // 3. else the selection, or the whole line (in a table, the cell).
                // Rule 2 matters inside a sentence: read as a whole line, the sentence's own words
                // and colon would not parse as maths, and the equation could not come back.
                let (a, b) = self.selection();
                if a == b
                    && let Some(i) = self.nb.doc.equation_near(a)
                {
                    self.equation_to_text(i);
                    return;
                }
                let remembered = self.from_equation.clone().filter(|(s, e, t, _)| {
                    a == b && *s <= a && a <= *e && self.nb.doc.text.chars().skip(*s).take(e - s).collect::<String>() == *t
                });
                if let Some((s, e, _, latex)) = remembered {
                    // nothing was changed in it, so it is the very same equation again
                    self.cursor = (e, s);
                    if self.put_equation(&latex, None).is_ok() {
                        self.from_equation = None;
                        self.say("Equation.");
                    }
                    return;
                }
                if self.nb.doc.line_of(a) != self.nb.doc.line_of(b) {
                    self.say("Select inside one line.");
                    return;
                }
                let whole_line = a == b;
                let (a, b) = match self.nb.doc.cell_at(a) {
                    Some((row, col)) => {
                        let cell = self.nb.doc.cell_bounds(row)[col];
                        if b > cell.1 {
                            self.say("Select inside one cell of the table.");
                            return;
                        }
                        if whole_line { cell } else { (a, b) }
                    }
                    None if whole_line => self.nb.doc.line_range(line),
                    None => (a, b),
                };
                let text: String = self.nb.doc.text.chars().skip(a).take(b - a).collect();
                if text.trim().is_empty() {
                    self.say("Nothing to convert on this line.");
                    return;
                }
                // a comment (# or // to the end) stays words beside the equation, as the guide
                // says; only the part before it is read as maths
                let code = Self::code_of(&text);
                let (b, text) = if !code.trim().is_empty() && code.chars().count() < text.chars().count() { (a + code.chars().count(), code) } else { (b, text) };
                let only_equation = self.nb.doc.atoms.iter().position(|x| {
                    matches!(x.kind, AtomKind::Equation { .. }) && text.trim() == self.nb.doc.text.chars().skip(x.start).take(x.end() - x.start).collect::<String>().trim() && a <= x.start && x.end() <= b
                });
                if let Some(i) = only_equation {
                    self.equation_to_text(i);
                    return;
                }
                match Self::line_to_latex(&text, whole_line) {
                    Ok(latex) => {
                        self.cursor = (b, a);
                        if self.put_equation(&latex, None).is_ok() {
                            self.from_equation = None;
                            self.say("Equation.");
                        }
                    }
                    Err(e) => self.say(format!("Still plain text: {e}")),
                }
            }
            Cmd::ToPlainText | Cmd::ToLatexText => match self.equation_at_caret() {
                Some(i) => {
                    // rows and columns that cannot be typed would run together into one line
                    let latex = self.latex_at(i);
                    let table = cmd == Cmd::ToPlainText && latex.contains("\\begin{") && crate::equation::typed_form(latex).is_none();
                    self.unwrap_equation(i, table || cmd == Cmd::ToLatexText);
                    self.say(match cmd {
                        _ if table => "LaTeX, because plain text cannot hold this table.",
                        Cmd::ToLatexText => "LaTeX.",
                        _ => "Plain text.",
                    });
                }
                None => self.say("No equation here."),
            },
            Cmd::CopyEquationDown => {
                let above = (0..=line).rev().find_map(|l| {
                    let (s, e) = self.nb.doc.line_range(l);
                    self.nb.doc.atoms.iter().rev().find(|a| a.start >= s && a.end() <= e && matches!(a.kind, AtomKind::Equation { .. })).cloned()
                });
                let Some(a) = above else {
                    self.say("No equation above to copy.");
                    return;
                };
                let AtomKind::Equation { latex, .. } = a.kind else { return };
                // onto this line when it is empty, as the guide says
                let below = if self.is_blank_line(line) {
                    let (ls, _) = self.nb.doc.line_range(line);
                    self.cursor = (ls, ls);
                    None
                } else {
                    Some(self.nb.doc.end_of_table(line))
                };
                self.open_equation_dialog(None, Some(latex), below);
            }
            Cmd::ReadLine => {
                let out = self.line_spoken(line);
                self.say(if out.is_empty() { "Blank line.".to_string() } else { out });
            }
            Cmd::Bold | Cmd::Italic | Cmd::Underline => {
                let tag = match cmd {
                    Cmd::Bold => "strong",
                    Cmd::Italic => "em",
                    _ => "u",
                };
                let (a, b) = self.selection();
                let was = self.nb.doc.styled(a, b, tag);
                self.begin_step();
                self.nb.doc.toggle_mark(a, b, tag);
                let name = match cmd {
                    Cmd::Bold => "Bold",
                    Cmd::Italic => "Italic",
                    _ => "Underline",
                };
                self.say(format!("{name} {}", if was { "off" } else { "on" }));
            }
            Cmd::Heading1 | Cmd::Heading2 | Cmd::Heading3 | Cmd::NormalText => {
                let tag = match cmd {
                    Cmd::Heading1 => "h1",
                    Cmd::Heading2 => "h2",
                    Cmd::Heading3 => "h3",
                    _ => "p",
                };
                self.change_lines("Normal text", |doc, l| doc.set_line_tag(l, tag));
            }
            Cmd::BulletList | Cmd::NumberedList => {
                // (some of the lines in such a list already: the others join it)
                let ordered = cmd == Cmd::NumberedList;
                let in_list = |b: &Block| b.lists.last().is_some_and(|l| l.ordered == ordered);
                let (first, last) = self.selected_lines();
                let could_be = |b: &&Block| b.row.is_none() && b.tag != "hr";
                let all = self.nb.doc.blocks[first..=last].iter().filter(could_be).all(in_list);
                self.change_lines("Not a list item.", |doc, l| {
                    if in_list(&doc.blocks[l]) == all {
                        doc.toggle_list(l, ordered);
                    }
                });
            }
            Cmd::PageBreak => {
                self.begin_step();
                let line = self.nb.doc.end_of_table(line);
                let (_, le) = self.nb.doc.line_range(line);
                self.nb.doc.insert(le, "\n");
                let start = le + 1;
                self.nb.doc.blocks[line + 1] = Block { tag: "hr".into(), attrs: vec![("class".into(), "page-break".into())], lists: vec![], row: None };
                let text = "Page break";
                let bi = self.nb.doc.text.char_indices().nth(start).map(|(b, _)| b).unwrap_or(self.nb.doc.text.len());
                self.nb.doc.text.insert_str(bi, text);
                for a in &mut self.nb.doc.atoms {
                    if a.start >= start {
                        a.start += text.len();
                    }
                }
                for m in &mut self.nb.doc.marks {
                    if m.start >= start {
                        m.start += text.len();
                        m.end += text.len();
                    }
                }
                self.nb.doc.atoms.push(crate::doc::Atom { start, len: text.len(), kind: AtomKind::PageBreak });
                self.nb.doc.atoms.sort_by_key(|a| a.start);
                self.nb.doc.revision += 1;
                self.nb.doc.insert(start + text.len(), "\n");
                self.nb.doc.blocks[line + 2] = Block::paragraph();
                self.set_cursor = Some((start + text.len() + 1, start + text.len() + 1));
                self.say("Page break.");
            }
            Cmd::InsertGraph => self.open_graph_box(),
            Cmd::InsertDiagram => self.open_diagram_box(),
            Cmd::InsertMatrix => self.new_matrix(),
            Cmd::ExploreGraph => match self.graph_line_at(line) {
                Some(id) => self.explore(&id),
                None if self.equation_at_caret().is_some() => self.insert_graph(true),
                None => self.say("No graph here. Put the cursor on a graph line or an equation, then press Control+G."),
            },
            Cmd::GraphDescribe | Cmd::GraphPlay | Cmd::GraphNextPoint | Cmd::GraphPreviousPoint | Cmd::GraphNextFunction
            | Cmd::GraphReadPoint | Cmd::GraphSlope | Cmd::GraphLimits | Cmd::GraphBend | Cmd::GraphSlopeSound
            | Cmd::GraphScale | Cmd::GraphStep | Cmd::GraphClose => {
                let key = match cmd {
                    Cmd::GraphDescribe => GKey::I,
                    Cmd::GraphPlay => GKey::Space,
                    Cmd::GraphNextPoint => GKey::Period,
                    Cmd::GraphPreviousPoint => GKey::Comma,
                    Cmd::GraphNextFunction => GKey::Tab,
                    Cmd::GraphReadPoint => GKey::V,
                    Cmd::GraphSlope => GKey::S,
                    Cmd::GraphLimits => GKey::L,
                    Cmd::GraphBend => GKey::B,
                    Cmd::GraphSlopeSound => GKey::D,
                    Cmd::GraphScale => GKey::N,
                    Cmd::GraphStep => GKey::F,
                    _ => GKey::Escape,
                };
                if self.graph.is_some() {
                    self.graph_key(key);
                } else {
                    self.say("Not in graph mode. Put the cursor on a graph line and press Control+G.");
                }
            }
            Cmd::WordCount => {
                let n = self.nb.doc.word_count();
                self.say(if n == 1 { "1 word.".to_string() } else { format!("{n} words.") });
            }
            Cmd::TeacherMode => {
                if self.preview.is_some() {
                    self.say(crate::doc::READ_ONLY);
                    return;
                }
                // A student copy with locks stays one: teacher mode would let its graphs be set
                // again (Graph for students) and a new copy saved without the locks.
                if !self.nb.teacher && self.nb.is_locked_copy() {
                    self.say(crate::locks::NO_TEACHER_MODE);
                    return;
                }
                self.nb.teacher = !self.nb.teacher;
                self.nb.doc.revision += 1;
                self.sync_checks();
                self.say(if self.nb.teacher { "Teacher mode on. Its commands are in Tools, Teacher." } else { "Teacher mode off." });
            }
            Cmd::HideLine | Cmd::HideWords | Cmd::AnswerBox | Cmd::StudentGraph if self.preview.is_some() => self.say(crate::doc::READ_ONLY),
            Cmd::HideLine | Cmd::HideWords | Cmd::StudentGraph if !self.nb.teacher => {
                self.say("Turn on Teacher mode first: Tools, Teacher, Teacher mode.");
            }
            Cmd::HideLine => {
                let (la, lb) = self.selected_lines();
                self.begin_step();
                let words = crate::teacher::hide_lines(&mut self.nb.doc, la, lb);
                self.say(words);
            }
            Cmd::HideWords => {
                let (a, b) = self.selection();
                let words = self.step(|doc| crate::teacher::hide_words(doc, a, b));
                self.say(words);
            }
            Cmd::AnswerBox => {
                self.begin_step();
                let line = crate::teacher::answer_box(&mut self.nb.doc, line);
                let (s, _) = self.nb.doc.line_range(line);
                self.set_cursor = Some((s, s));
                self.last_line = line;
                self.say(if self.nb.teacher { "Answer box. Write the answer here: students get the box empty." } else { "Answer box." });
            }
            // (what can be hidden is a formula, zeros, peaks...)
            Cmd::StudentGraph if self.diagram_at(line).is_some() => {
                self.say("Students get a graph of vertices and edges as it is. It has nothing to hide.");
            }
            Cmd::StudentGraph => match self.graph_line_at(line).and_then(|id| self.nb.graphs.iter().find(|(k, _)| *k == id).map(|(k, v)| (k.clone(), v.clone()))) {
                Some((id, g)) => {
                    let has_formula = g.get("functions").and_then(|f| f.as_array()).is_some_and(|a| !a.is_empty());
                    let hide_formula = has_formula && g.pointer("/student/hideFormula").and_then(|v| v.as_bool()).unwrap_or(false);
                    let hide: Vec<String> = g.pointer("/student/hide").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                    let locks = crate::locks::Locks::from_value(g.pointer("/student/locks"));
                    self.dialog = Some(Dialog::StudentGraph { id, has_formula, hide_formula, hide, locks, every: false, first: true });
                    self.say("Graph for students. Students always get the graph itself: its shape and sound.");
                }
                None => self.say("Move to a graph line first (Insert > Graph, or Ctrl+G on an equation)."),
            },
            Cmd::StudentPreview => self.toggle_preview(),
            Cmd::SaveStudentCopy => {
                let copy = crate::teacher::student_copy(self.preview.as_ref().unwrap_or(&self.nb));
                if let Some(p) = rfd::FileDialog::new().add_filter("Math Notebook", &["mathnb"]).set_file_name(format!("{}.mathnb", copy.name)).ask_save() {
                    match nb_core::recovery::write_atomic(&p, &copy.to_json()) {
                        Ok(()) => self.say(format!(
                            "Saved the student copy as {}. Your own file, with the answers, is unchanged.",
                            p.file_name().unwrap_or_default().to_string_lossy()
                        )),
                        Err(e) => self.say(format!("Could not save: {e}")),
                    }
                }
            }
            Cmd::Keys => self.dialog = Some(Dialog::Keys { selected: 0, first: true }),
            Cmd::Settings => self.dialog = Some(Dialog::Settings { first: true }),
            Cmd::About => {
                self.dialog = Some(Dialog::Message {
                    title: "About Math Notebook".into(),
                    text: format!(
                        "Math Notebook {} (beta). Equations are said with MathCAT {}.",
                        // 0.9.0 is shown as 0.9
                        { let v = env!("CARGO_PKG_VERSION"); v.strip_suffix(".0").unwrap_or(v) },
                        if self.speech.available.lock().unwrap().unwrap_or(false) { "from NVDA" } else { "(not found on this computer)" }
                    ),
                    first: true,
                })
            }
            Cmd::ImportPdf => self.import_pdf(),
            Cmd::ImportAny => {
                let Some(p) = rfd::FileDialog::new().add_filter("PDF or LaTeX", &["pdf", "tex", "latex", "ltx"]).ask_open() else { return };
                self.import_file(&p);
            }
            Cmd::ImportTex => {
                if let Some(p) = rfd::FileDialog::new().add_filter("LaTeX", &["tex", "latex", "ltx"]).ask_open() {
                    self.import_file(&p);
                }
            }
            Cmd::ExportHtml => self.export_html(),
            Cmd::ExportDocx => self.export_docx(false),
            Cmd::ExportStudentDocx => self.export_docx(true),
            Cmd::ExportPdf => self.export_pdf(false),
            Cmd::Recover => self.show_recovery(false),
            Cmd::Print => self.print(),
            Cmd::NextNote | Cmd::PreviousNote => self.move_to_note(if cmd == Cmd::NextNote { 1 } else { -1 }),
            Cmd::ClearNote => {
                let b = &mut self.nb.doc.blocks[line];
                if b.attr("data-warning").is_none() {
                    self.say("This line has no review note.");
                } else {
                    self.begin_step();
                    let b = &mut self.nb.doc.blocks[line];
                    b.attrs.retain(|(k, _)| k != "data-warning" && k != "data-live-check");
                    b.remove_class("warned");
                    self.nb.doc.revision += 1;
                    self.say("Review note removed.");
                }
            }
            Cmd::DrawGraph => self.draw_graph(),
            Cmd::EditGraph => self.edit_graph(),
            Cmd::InsertTable => {
                self.dialog = Some(Dialog::Table { cols: "2".into(), rows: "3".into(), header: true, error: String::new(), first: true });
                self.say("Insert table.");
            }
            Cmd::TableAddRow | Cmd::TableAddColumn | Cmd::TableDeleteRow | Cmd::TableDeleteColumn | Cmd::TableDelete => self.table_command(cmd),
            Cmd::ConvertMath => self.open_convert(),
            Cmd::CheckLine => {
                let words = self.check_line_words();
                self.say(words);
            }
            Cmd::Interval => self.open_interval(),
            Cmd::GraphWords | Cmd::GraphWordsAll => self.toggle_graph_words(cmd == Cmd::GraphWordsAll),
            Cmd::GraphLineNumbers => self.toggle_line_numbers(),
            Cmd::GraphMenu | Cmd::GraphDifference | Cmd::GraphTangent | Cmd::GraphNormal | Cmd::GraphSecant | Cmd::GraphWriteLine => {
                let key = match cmd {
                    Cmd::GraphMenu => GKey::Menu,
                    Cmd::GraphDifference => GKey::Minus,
                    Cmd::GraphTangent => GKey::Tangent,
                    Cmd::GraphNormal => GKey::Normal,
                    Cmd::GraphSecant => GKey::Secant,
                    _ => GKey::WriteLine,
                };
                if self.graph.is_some() {
                    self.graph_key(key);
                } else {
                    self.say("Not in graph mode. Put the cursor on a graph line and press Control+G.");
                }
            }
            Cmd::Spelling => self.start_spelling(),
            Cmd::NextMisspelling => self.next_misspelling(),
            Cmd::ExportStudentPdf => self.export_pdf(true),
            Cmd::UserGuide => self.open_guide("README.md", None),
            Cmd::SoundGuide => self.open_sound_guide(),
            Cmd::CheckUpdates => self.start_update_check(true, ctx),
        }
    }
}
