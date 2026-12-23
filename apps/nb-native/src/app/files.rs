//! Opening, saving, unsaved-work drafts, exporting and printing.
use super::graphs::graph_prefix;
use super::*;

impl NotebookApp {
    /// Keep drafts in this folder instead of the data folder's (tests).
    pub fn use_drafts_folder(&mut self, folder: PathBuf) {
        self.drafts = crate::drafts::Drafts::in_folder(folder);
    }

    /// Open a file given on the command line.
    pub fn open_path(&mut self, path: PathBuf) {
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Notebook::from_json(&t)) {
            Ok(nb) => {
                self.nb = nb;
                self.path = Some(path);
                self.after_load();
                self.clear_draft();
                if self.nb.tampered {
                    self.say(format!("Opened {}. {}", self.nb.name, crate::locks::TAMPERED));
                } else {
                    self.say(format!("Opened {}.", self.nb.name));
                }
            }
            Err(e) => self.say(format!("Could not open it: {e}")),
        }
    }

    pub(super) fn clear_draft(&mut self) {
        self.draft_waiting = None;
        self.draft_failed = false;
        self.draft_rev = self.nb.doc.revision;
        if self.drafts.clear().is_err() {
            self.say("Could not remove the previous recovery draft.");
        }
    }

    /// A draft is written 1.5 seconds after the last change, and at least every 30 seconds
    /// while changes go on, so a long typing burst is never left unsaved for long.
    pub(super) fn keep_draft(&mut self, ctx: &egui::Context) {
        if self.nb.doc.revision != self.draft_rev {
            self.draft_rev = self.nb.doc.revision;
            self.draft_change = Instant::now();
            self.draft_waiting.get_or_insert_with(Instant::now);
        }
        let Some(since) = self.draft_waiting else { return };
        if !self.dirty() {
            self.draft_waiting = None;
            return;
        }
        let pause = if self.draft_failed { Duration::from_secs(5) } else { Duration::from_millis(1500) };
        if self.draft_change.elapsed() >= pause || since.elapsed() >= Duration::from_secs(30) {
            self.draft_waiting = None;
            match self.drafts.write(self.preview.as_ref().unwrap_or(&self.nb), self.caret()) {
                Ok(()) => self.draft_failed = false,
                Err(_) => {
                    if !self.draft_failed {
                        self.say("Could not save a recovery draft. Save this notebook manually.");
                    }
                    self.draft_failed = true;
                    self.draft_waiting = Some(Instant::now());
                    self.draft_change = Instant::now();
                }
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    pub(super) fn show_recovery(&mut self, at_start: bool) {
        if self.dirty() {
            if !at_start {
                self.say("Save or close this notebook before recovering another draft.");
            }
            return;
        }
        match self.drafts.list() {
            Ok((list, unreadable)) if list.is_empty() => {
                if unreadable > 0 {
                    self.say("A recovery draft could not be read. It was kept in the recovery folder.");
                } else if !at_start {
                    self.say("No unsaved notebooks to recover.");
                }
            }
            Ok((list, unreadable)) => {
                let error = if unreadable > 0 { "Some drafts could not be read and were kept in the recovery folder.".to_string() } else { String::new() };
                self.dialog = Some(Dialog::Recovery { drafts: list, selected: 0, first: true, error });
                self.say("Recover unsaved work. Choose a draft. Recovered work opens as an unsaved notebook. Save it to a file with Ctrl+S.");
            }
            Err(_) => self.say("Could not read the recovery folder."),
        }
    }

    pub(super) fn recover(&mut self, id: &str) -> Result<(), String> {
        let (nb, caret) = self.drafts.take(id)?;
        self.nb = nb;
        self.path = None;
        self.after_load();
        self.saved_rev = u64::MAX; // recovered work is unsaved
        self.set_cursor = Some((caret, caret));
        self.announced_eq = self.nb.doc.equation_near(caret).and_then(|i| match &self.nb.doc.atoms[i].kind {
            AtomKind::Equation { latex, .. } => Some((i, latex.clone())),
            _ => None,
        });
        self.last_line = self.nb.doc.line_of(caret);
        self.draft_rev = self.nb.doc.revision;
        self.say(format!("Recovered {}. Press Ctrl+S to save it as a notebook.", self.nb.name));
        Ok(())
    }

    pub(super) fn after_load(&mut self) {
        self.refresh_graph_lines();
        self.saved_rev = self.nb.doc.revision;
        // (a notebook just opened is not checked as if it had been typed)
        self.live_rev = self.nb.doc.revision;
        self.live_lines.clear();
        self.undo.clear();
        self.redo.clear();
        self.burst_open = false;
        // (Save writes the notebook that is previewed: it would go into this one's file)
        self.preview = None;
        // what was still being read was for the notebook before
        self.importing = None;
        self.pasting = None;
        self.set_cursor = Some((0, 0));
        self.last_line = 0;
        self.announced_eq = None;
        self.graph = None;
        self.diagram = None;
        self.matrix = None;
        self.focus_doc = true;
        self.sync_checks();
    }

    pub(super) fn confirm_discard(&mut self) -> bool {
        if !self.dirty() {
            return true;
        }
        let answer = crate::outside::answer(rfd::MessageDialog::new()
            .set_title("Math Notebook")
            .set_description(format!("Save the changes to {}?", self.nb.name))
            .set_buttons(rfd::MessageButtons::YesNoCancel));
        match answer {
            rfd::MessageDialogResult::Yes => self.save(false),
            rfd::MessageDialogResult::No => {
                self.clear_draft();
                true
            }
            _ => false,
        }
    }

    pub(super) fn save(&mut self, ask: bool) -> bool {
        let path = match (&self.path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let Some(p) = rfd::FileDialog::new()
                    .add_filter("Math Notebook", &["mathnb"])
                    .set_file_name(format!("{}.mathnb", self.nb.name))
                    .ask_save()
                else {
                    return false;
                };
                p
            }
        };
        if let Some(stem) = path.file_stem() {
            self.nb.name = stem.to_string_lossy().into_owned();
        }
        let text = self.preview.as_ref().unwrap_or(&self.nb).to_json();
        match nb_core::recovery::write_atomic(&path, &text) {
            Ok(()) => {
                self.path = Some(path);
                self.saved_rev = self.nb.doc.revision;
                self.clear_draft();
                self.say(format!("Saved {}.", self.nb.name));
                true
            }
            Err(e) => {
                self.say(format!("Could not save: {e}"));
                false
            }
        }
    }

    /// Tools, Teacher, Preview student copy: exactly what students get, not editable; again: back.
    pub(super) fn toggle_preview(&mut self) {
        match self.preview.take() {
            None => {
                let mut copy = crate::teacher::student_copy(&self.nb);
                copy.doc.read_only = true;
                copy.doc.revision = self.nb.doc.revision; // previewing changes nothing
                let teacher = std::mem::replace(&mut self.nb, copy);
                self.preview = Some(teacher);
                // its undo steps wait with it: what is tried in the preview is none of them
                self.steps_aside = (std::mem::take(&mut self.undo), std::mem::take(&mut self.redo));
                self.set_cursor = Some((0, 0));
                self.say("Student preview: this is exactly what students get. It cannot be edited; Tools, Teacher, Preview student copy again returns to your document.");
            }
            Some(teacher) => {
                self.nb = teacher;
                (self.undo, self.redo) = std::mem::take(&mut self.steps_aside);
                self.set_cursor = Some((0, 0));
                self.say("Back to your document, with everything in it.");
            }
        }
        self.last_line = 0;
        self.announced_eq = None;
        self.sync_checks();
    }

    /// The document for a Word or PDF file: a graph description shortened with F4 is whole there.
    pub(super) fn doc_to_export(&self, nb: &Notebook) -> Document {
        let mut doc = nb.doc.clone();
        for line in 0..doc.blocks.len() {
            let b = &doc.blocks[line];
            if b.attr("data-short") != Some("true") {
                continue;
            }
            let Some((_, g)) = b.attr("data-graph-id").and_then(|id| nb.graphs.iter().find(|(k, _)| k == id)) else { continue };
            let text = crate::doc::line_of_graph(g, &graph_prefix(&doc.line_text(line)), &self.graph_words(g));
            doc.set_locked_line(line, &text);
        }
        doc
    }

    pub(super) fn export_docx(&mut self, student: bool) {
        let copy = student.then(|| crate::teacher::student_copy(self.preview.as_ref().unwrap_or(&self.nb)));
        let nb = copy.as_ref().unwrap_or(&self.nb);
        let Some(p) = rfd::FileDialog::new().add_filter("Word document", &["docx"]).set_file_name(format!("{}.docx", nb.name)).ask_save() else {
            return;
        };
        let (bytes, problems) = crate::docx::make_docx(&self.doc_to_export(nb), &nb.graphs, &nb.name);
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match std::fs::write(&p, bytes) {
            Ok(()) if problems.is_empty() && student => self.say(format!("Saved the student copy as {name}.")),
            Ok(()) if problems.is_empty() => self.say(format!("Saved {name} as a Word document. Every equation is a Word equation.")),
            Ok(()) => self.say(format!(
                "Saved {name} as a Word document, but {} could not be made into Word equations and are written as LaTeX text: {}",
                if problems.len() == 1 { "1 equation".to_string() } else { format!("{} equations", problems.len()) },
                problems.join("; ")
            )),
            Err(e) => self.say(format!("Could not save: {e}")),
        }
    }

    /// The PDF of the notebook (or of its student copy): tagged, with headings as bookmarks, each
    /// equation's words as its alternative text, and the notebook attached inside.
    pub fn pdf_bytes(&self, student: bool) -> Result<(Vec<u8>, String), String> {
        // (in the student preview, the PDF and the print are what is on the screen, as Word and
        // the web page are: never the teacher's document with its answers)
        let nb = if student { crate::teacher::student_copy(self.preview.as_ref().unwrap_or(&self.nb)) } else { self.nb.clone() };
        let words = |latex: &str, display: bool| self.equation_words(latex, display).trim_start_matches("Equation: ").to_string();
        // Only the student copy goes inside a student's PDF: the answers are never in it.
        let bytes = crate::pdfexport::make_pdf(&self.doc_to_export(&nb), &nb.graphs, &nb.name, &words, Some(&nb.to_json()))?;
        Ok((bytes, nb.name.clone()))
    }

    pub(super) fn export_pdf(&mut self, student: bool) {
        let name = if student { format!("{} (student copy)", self.nb.name) } else { self.nb.name.clone() };
        let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{name}.pdf")).ask_save() else { return };
        match self.pdf_bytes(student).and_then(|(b, _)| std::fs::write(&p, b).map_err(|e| e.to_string())) {
            Ok(()) => self.say(format!(
                "Saved {} as a PDF. Headings are its bookmarks and every equation is read in words; the notebook is inside it, so opening it in Math Notebook gives back the notebook.",
                p.file_name().unwrap_or_default().to_string_lossy()
            )),
            Err(e) => self.say(format!("Could not save the PDF: {e}")),
        }
    }

    /// Print: the same PDF, handed to Windows' print command for PDF files.
    pub(super) fn print(&mut self) {
        let (bytes, name) = match self.pdf_bytes(false) {
            Ok(x) => x,
            Err(e) => {
                self.say(format!("Could not print: {e}"));
                return;
            }
        };
        let file = std::env::temp_dir().join(format!("{}.pdf", name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], " ")));
        if let Err(e) = std::fs::write(&file, bytes) {
            self.say(format!("Could not print: {e}"));
            return;
        }
        let file = file.to_string_lossy();
        if crate::outside::shell("print", &file, false) {
            self.say("Sent to the printer through Windows' PDF program.");
        } else {
            // no program prints PDFs by itself here: open it to print from there
            crate::outside::shell("open", &file, true);
            self.say("Opened the PDF in your PDF program: print it from there with Control+P.");
        }
    }

    pub(super) fn export_html(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("Web page", &["html"]).set_file_name(format!("{}.html", self.nb.name)).ask_save() else {
            return;
        };
        let page = crate::export::web_page(&self.nb);
        match std::fs::write(&p, page) {
            Ok(()) => self.say(format!("Saved the web page {}.", p.file_name().unwrap_or_default().to_string_lossy())),
            Err(e) => self.say(format!("Could not save: {e}")),
        }
    }
}
