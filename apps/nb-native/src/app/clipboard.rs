//! Copy, cut and paste, and pictures that are pasted.
use super::*;

/// A picture as a notebook keeps it: a PNG of at most 900 pixels on its longest side, stored as a
/// `data:` address (the bytes in base64 inside the text), with its width and height.
pub(super) fn picture_entry(path: &std::path::Path) -> Option<serde_json::Value> {
    picture_entry_bytes(&std::fs::read(path).ok()?)
}

/// The same, from a picture file's bytes (PNG, JPEG, BMP).
pub(super) fn picture_entry_bytes(bytes: &[u8]) -> Option<serde_json::Value> {
    use base64::Engine as _;
    let img = image::load_from_memory(bytes).ok()?;
    let scale = (900.0 / img.width().max(img.height()) as f64).min(1.0);
    let (w, h) = (((img.width() as f64 * scale).round() as u32).max(1), ((img.height() as f64 * scale).round() as u32).max(1));
    let img = if scale < 1.0 { img.resize_exact(w, h, image::imageops::FilterType::Triangle) } else { img };
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    let src = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
    Some(serde_json::json!({"src": src, "width": w, "height": h}))
}

impl NotebookApp {
    /// Whether the "pasted picture not read in time" message is open (for tests).
    pub fn paste_timed_out_asking(&self) -> bool {
        matches!(self.dialog, Some(Dialog::PasteTimedOut { .. }))
    }

    /// Copy (and Cut): the selection as HTML, so its equations and formatting go along, and as
    /// plain text for other programs.
    pub fn copy_selection(&mut self, cut: bool) {
        let (a, b) = self.selection();
        if a == b {
            return;
        }
        let part = self.nb.doc.slice(a, b);
        let text: String = self.nb.doc.text.chars().skip(a).take(b - a).collect();
        let html = part.to_html();
        if !crate::clipboard::write(&html, &text) {
            self.say("Could not use the clipboard.");
            return;
        }
        // its graphs, as they are now
        let ids: Vec<&str> = part.blocks.iter().filter_map(|b| b.attr("data-graph-id")).collect();
        self.copied = (html, self.nb.graphs.iter().filter(|(id, _)| ids.contains(&id.as_str())).cloned().collect());
        if cut {
            self.begin_step();
            self.nb.doc.erase(a, b);
            let at = self.nb.doc.cursor_fix.take().unwrap_or(a);
            self.set_cursor = Some((at, at));
        }
    }

    /// Paste: HTML from web pages, Word or the notebook itself keeps its structure and its maths
    /// (MathML becomes an equation); plain text is typed in. plain: Paste as plain text.
    pub fn paste(&mut self, plain: bool) {
        let mut text = crate::clipboard::read_text().unwrap_or_default();
        // a picture with no text (a graph copied from a web page or a screenshot): read as a graph
        if !plain
            && text.trim().is_empty()
            && let Some(bytes) = crate::clipboard::read_image()
        {
            self.paste_picture(bytes, nb_core::pipeline::PASTED_PICTURE_LIMIT);
            return;
        }
        let html = if plain { None } else { crate::clipboard::read_html() };
        let part = html.as_ref().map(|h| Document::from_html(&crate::mathml::clean_paste(h))).filter(|p| !p.text.is_empty());
        if part.is_none() && text.is_empty() {
            self.say("Nothing to paste.");
            return;
        }
        let (a, b) = self.selection();
        // (inside a graph's description, or over part of one: not possible)
        if self.nb.doc.atoms.iter().any(|x| x.kind == AtomKind::Locked && if a == b { x.start < a && a < x.end() } else { x.start < b && a < x.end() && (x.start < a || b < x.end()) }) {
            self.say(self.nb.doc.description_words(a));
            return;
        }
        self.begin_step();
        if a != b {
            self.nb.doc.erase(a, b);
        }
        let at = self.nb.doc.cursor_fix.take().unwrap_or(a);
        let in_a_cell = self.nb.doc.blocks[self.nb.doc.line_of(at)].row.is_some();
        let end = match part {
            Some(mut part) => {
                if in_a_cell {
                    part.make_one_line();
                }
                self.own_pasted_graphs(&mut part, html.is_some_and(|h| h == self.copied.0));
                // a single block of loose text goes into the line as it is
                if part.blocks.len() == 1 && part.blocks[0].tag.is_empty() {
                    part.blocks[0] = self.nb.doc.blocks[self.nb.doc.line_of(at)].clone();
                }
                self.nb.doc.splice(at, &part)
            }
            None => {
                if in_a_cell {
                    text = text.replace("\r\n", "\n").replace(['\n', '\t'], " ").trim_end().to_string();
                }
                at + self.nb.doc.insert(at, &text)
            }
        };
        if let Some(msg) = self.nb.doc.refused.take() {
            self.say(msg);
        }
        self.set_cursor = Some((end, end));
    }

    /// Pasted graph lines: what was copied in this window (`here`) becomes a graph of its own, as
    /// it was when it was copied, so that changing one does not change the other. The clipboard
    /// has only the words of a graph, so one copied in another window is only its words.
    fn own_pasted_graphs(&mut self, part: &mut Document, here: bool) {
        for line in 0..part.blocks.len() {
            let Some(id) = part.blocks[line].attr("data-graph-id").map(String::from) else { continue };
            match self.copied.1.iter().find(|(k, _)| here && *k == id).map(|(_, g)| g.clone()) {
                Some(g) => {
                    // (its picture is among the pictures of the notebook it was copied from)
                    if !self.nb.graphs.iter().any(|(k, _)| *k == id) {
                        part.blocks[line].attrs.retain(|(k, _)| k != "data-picture");
                    }
                    let new = self.nb.new_graph_id();
                    for (k, v) in &mut part.blocks[line].attrs {
                        if k == "data-graph-id" {
                            *v = new.clone();
                        }
                    }
                    self.nb.graphs.push((new, g));
                }
                None => {
                    let (s, e) = part.line_range(line);
                    part.atoms.retain(|x| !(x.kind == AtomKind::Locked && s <= x.start && x.end() <= e));
                    part.blocks[line] = Block::paragraph();
                }
            }
        }
    }

    /// A picture of a graph, read here and now within the pasted-picture limit (nb-core's
    /// PASTED_PICTURE_LIMIT, 10 seconds). It goes in under the caret's line as a graph line with
    /// its picture, and graph mode opens on it; a picture that cannot be read as a graph becomes
    /// a line saying why. This call blocks, so the menu commands use `paste_picture` instead,
    /// which reads on a background thread and never makes the window wait.
    pub fn graph_from_picture(&mut self, bytes: &[u8]) {
        match nb_core::pipeline::read_picture_bytes_within(bytes, nb_core::pipeline::PASTED_PICTURE_LIMIT) {
            Ok(numbers) => self.picture_read(bytes.to_vec(), numbers),
            Err(e) => self.say(format!("Could not read the picture: {e}")),
        }
    }

    /// Ctrl+V of a picture, Insert > Graph from picture: the picture reader reads it on a thread of
    /// its own, at most `limit`; `poll_paste` puts it in when it is read. The window goes on.
    pub fn paste_picture(&mut self, bytes: Vec<u8>, limit: Duration) {
        if self.pasting.is_some() {
            self.say("A picture is already being read. Wait a moment.");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let copy = bytes.clone();
        std::thread::spawn(move || {
            let _ = tx.send(nb_core::pipeline::read_picture_bytes_within(&copy, limit));
        });
        self.pasting = Some((bytes, rx));
        self.say("Reading the picture.");
    }

    /// Whether a pasted picture is still being read.
    pub fn picture_pasting(&self) -> bool {
        self.pasting.is_some()
    }

    /// The pasted picture, once it is read (or ran out of time: then it is asked about).
    pub(super) fn poll_paste(&mut self, ctx: &egui::Context) {
        // (it waits for the end of the student preview, as an import's pages do)
        if self.preview.is_some() {
            return;
        }
        let Some((_, rx)) = &self.pasting else { return };
        match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.pasting = None;
                self.say("Could not read the picture.");
            }
            Ok(result) => {
                let (bytes, _) = self.pasting.take().unwrap();
                match result {
                    Ok(numbers) => self.picture_read(bytes, numbers),
                    Err(e) => self.say(format!("Could not read the picture: {e}")),
                }
            }
        }
    }

    /// A pasted picture's reading: out of time, it is asked about ("Try again" or "Keep it as it
    /// is"); otherwise it goes in.
    fn picture_read(&mut self, bytes: Vec<u8>, numbers: serde_json::Value) {
        if numbers["status"].as_str() == Some("timed_out") && self.dialog.is_none() {
            self.dialog = Some(Dialog::PasteTimedOut { bytes, numbers, first: true });
            return;
        }
        self.insert_picture(&bytes, numbers);
    }

    /// A read picture put in under the caret's line (or into it, when it is empty).
    pub(super) fn insert_picture(&mut self, bytes: &[u8], numbers: serde_json::Value) {
        let graphish = matches!(numbers["status"].as_str(), Some("estimated" | "no_axes" | "no_scale"));
        let figure = serde_json::json!({"type": if graphish { "coordinate_graph" } else { "other" }, "numbers": numbers, "picture": "pasted.png"});
        let html = self.with_sinks_and("pasted", Some(bytes), |s| crate::pdfimport::figure_html(&figure, s));
        let part = Document::from_html(&html);
        if part.char_count() == 0 {
            self.say("Could not read the picture.");
            return;
        }
        self.begin_step();
        // its own lines, right after the caret's line (or in it, when that line is empty)
        let line = self.caret_line();
        let first = if self.nb.doc.line_text(line).trim().is_empty() && self.nb.doc.blocks[line].tag == "p" {
            line
        } else {
            let line = self.nb.doc.end_of_table(line);
            let (_, le) = self.nb.doc.line_range(line);
            self.nb.doc.insert(le, "\n");
            line + 1
        };
        self.nb.doc.blocks[first] = Block::paragraph();
        let (start, _) = self.nb.doc.line_range(first);
        self.nb.doc.splice(start, &part);
        for (k, b) in part.blocks.iter().enumerate() {
            if let Some(slot) = self.nb.doc.blocks.get_mut(first + k) {
                *slot = b.clone();
            }
        }
        self.nb.doc.revision += 1;
        self.refresh_graph_lines();
        self.set_cursor = Some((start, start));
        self.last_line = first;
        match self.graph_line_at(first) {
            Some(id) => self.explore(&id),
            None => {
                let words = self.nb.doc.line_text(first);
                self.say(words);
            }
        }
    }
}
