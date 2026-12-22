//! Reading files in: PDFs page by page, their pictures as they are described, and LaTeX files.
use super::clipboard::{picture_entry, picture_entry_bytes};
use super::*;

impl NotebookApp {
    /// The pictures the open "not read in time" message asks about (for tests).
    pub fn timed_out_asking(&self) -> Option<Vec<(u64, i64, String)>> {
        match &self.dialog {
            Some(Dialog::TimedOut { items, .. }) => Some(items.clone()),
            _ => None,
        }
    }

    /// File > Import: a file chosen to bring in, by what it is. The Windows file box lets a name
    /// be typed whatever the list shows, so a notebook or any other file can arrive here: a
    /// notebook (.mathnb) is opened as File > Open opens it (read as LaTeX, its inner HTML would
    /// land in the document as text); a file that is neither PDF, LaTeX nor a notebook is
    /// refused with a reason.
    pub fn import_file(&mut self, path: &std::path::Path) {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if ext == "pdf" {
            return self.import_pdf_path(path);
        }
        // the first bytes say what it is when the name does not
        let head: String = std::fs::read(path).map(|b| String::from_utf8_lossy(&b[..b.len().min(4096)]).into_owned()).unwrap_or_default();
        let is_notebook = ext == "mathnb" || (head.trim_start().starts_with('{') && head.contains("\"math-notebook\""));
        if is_notebook {
            if self.confirm_discard() {
                self.open_path(path.to_path_buf());
            }
            return;
        }
        let looks_like_latex = ["tex", "latex", "ltx"].contains(&ext.as_str()) || ["\\documentclass", "\\begin{", "\\section", "$"].iter().any(|s| head.contains(s));
        if looks_like_latex {
            return self.import_tex(path);
        }
        self.say(format!("{name} cannot be imported: File > Import reads PDF and LaTeX files. A notebook opens with File > Open."));
    }

    /// Import > LaTeX: the .tex file's text, maths and structure (teximport.rs does the reading).
    pub fn import_tex(&mut self, path: &std::path::Path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = match std::fs::read(path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                self.say(format!("Could not read {name}: {e}"));
                return;
            }
        };
        let result = match crate::teximport::tex_to_blocks(&text) {
            Ok(r) => r,
            Err(e) => {
                self.say(format!("Could not read {name}: {e}"));
                return;
            }
        };
        let nb = &mut self.nb;
        let mut html = crate::teximport::blocks_html_with(&result.blocks, &mut |g| {
            let id = nb.new_graph_id();
            nb.graphs.push((id.clone(), g.clone()));
            id
        });
        if !result.notes.is_empty() {
            // What could not be read is said at the end, as review notes (F8 goes to them).
            html.push_str(&format!(
                r#"<p class="warned" data-warning="{}">{}</p>"#,
                crate::html::escape_attr(&serde_json::to_string(&result.notes).unwrap()),
                crate::html::escape_text(&format!("Notes from importing {name}: {}.", result.notes.len()))
            ));
        }
        let added = Document::from_html(&html);
        let equations = added.equations().count();
        self.begin_step();
        let empty = self.nb.doc.text.trim().is_empty() && self.nb.doc.atoms.is_empty();
        let start;
        if empty {
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = added;
            self.nb.doc.revision = rev;
            self.nb.name = result.title.clone().unwrap_or_else(|| crate::re(r"(?i)\.(tex|latex|ltx)$").replace(&name, "").to_string());
            start = 0;
        } else {
            let mut combined = self.nb.doc.to_html();
            start = self.nb.doc.char_count() + 1;
            combined.push_str(&html);
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = Document::from_html(&combined);
            self.nb.doc.revision = rev;
        }
        self.set_cursor = Some((start, start));
        self.last_line = self.nb.doc.line_of(start);
        // graphs from a page say their numbers as the settings ask
        let rev = self.nb.doc.revision;
        self.refresh_graph_lines();
        self.nb.doc.revision = rev;
        let n = result.notes.len();
        self.say(format!(
            "Imported {name}: {equations} {}.{}",
            if equations == 1 { "equation" } else { "equations" },
            if n > 0 { format!(" {n} {} on what could not be read; F8 goes to them.", if n == 1 { "note" } else { "notes" }) } else { String::new() }
        ));
    }

    /// Search all PDFs: bring the page of a result into the document, at the end, with its
    /// graphs and pictures, and put the caret on its first line.
    pub(super) fn bring_page_in(&mut self, id: &str, page: usize, name: &str) {
        let Some(record) = nb_core::pipeline::load_page(id, page) else {
            self.say(format!("Page {page} of {name} could not be found."));
            return;
        };
        self.begin_step();
        let html = self.with_sinks(id, |s| crate::pdfimport::page_html_with(&record, s));
        let start = self.nb.doc.char_count() + 1;
        let first = self.nb.doc.blocks.len();
        let mut all = self.nb.doc.to_html();
        all.push_str(&html);
        let rev = self.nb.doc.revision + 1;
        self.nb.doc = Document::from_html(&all);
        self.nb.doc.revision = rev;
        self.refresh_graph_lines();
        let start = start.min(self.nb.doc.char_count());
        self.set_cursor = Some((start, start));
        self.last_line = first.min(self.nb.doc.blocks.len() - 1);
        if self.waiting_figures(id) > 0 && !self.picture_waits.iter().any(|w| w.id == id) {
            self.picture_waits.push(PictureWait { id: id.to_string(), name: name.to_string(), idle: 0, polled: Instant::now() });
        }
        self.say(format!("Page {page} of {name} is at the end of the document; the cursor is on it."));
    }

    /// One result of Search all PDFs, as it is read: the PDF, the page, the words found.
    pub(super) fn search_result_words(r: &serde_json::Value) -> String {
        format!("{}, page {}: {}", r["name"].as_str().unwrap_or("").trim_end_matches(".pdf"), r["page"], r["text"].as_str().unwrap_or("").trim())
    }

    pub(super) fn import_pdf(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).ask_open() else { return };
        self.import_pdf_path(&p);
    }

    /// Import > PDF: nb-core stores the PDF and reads its pages in the background; each page is
    /// added at the end of the document as soon as it is read (in page order), while you work on.
    /// A PDF this notebook exported holds the notebook itself: that is opened instead.
    pub fn import_pdf_path(&mut self, p: &std::path::Path) {
        if self.importing.is_some() {
            self.say("A PDF is already being converted. Wait for it to finish.");
            return;
        }
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                self.say(format!("Could not open the PDF: {e}"));
                return;
            }
        };
        let file = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if let Ok(Some(inside)) = nb_core::attachments::read(&bytes) {
            if self.is_empty_document() {
                match Notebook::from_json(&inside) {
                    Ok(nb) => {
                        let rev = self.nb.doc.revision + 1;
                        self.nb = nb;
                        self.nb.doc.revision = rev;
                        self.set_cursor = Some((0, 0));
                        self.say(format!("{file} was made by this notebook: its notebook is opened, exactly as written."));
                    }
                    Err(e) => self.say(format!("Could not open the notebook inside {file}: {e}")),
                }
            } else {
                self.say(format!("{file} was made by this notebook and holds it. Open it in a new, empty notebook to get it exactly as written."));
            }
            return;
        }
        let meta = match nb_core::store::add_document(&bytes, &p.to_string_lossy()) {
            Ok(m) => m,
            Err(e) => {
                self.say(format!("Could not open the PDF: {e}"));
                return;
            }
        };
        let id = meta["id"].as_str().unwrap_or("").to_string();
        let total = meta["pages"].as_u64().unwrap_or(0) as usize;
        let name = meta["name"].as_str().unwrap_or("document.pdf").to_string();
        let reader = self.reader.get_or_insert_with(nb_core::reader::Reader::new);
        if let Err(e) = reader.request(&id) {
            self.say(format!("Could not read {name}: {e}"));
            return;
        }
        self.begin_step();
        if self.is_empty_document() {
            let title = crate::re(r"(?i)\.pdf$").replace(&name, "").to_string();
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = Document::from_html(&format!("<h1>{}</h1>", crate::html::escape_text(&title)));
            self.nb.doc.revision = rev;
            self.nb.name = title;
        }
        self.say(format!(
            "Converting {name}, {total} {}. Pages are added at the end as they finish; you can keep working.",
            if total == 1 { "page" } else { "pages" }
        ));
        self.importing = Some(ImportJob { id, next: 1, total, name, polled: None });
    }

    /// Runs `make` with sinks that keep a PDF page's graphs and pictures in the notebook.
    fn with_sinks(&mut self, doc_id: &str, make: impl FnOnce(&mut crate::pdfimport::Sinks) -> String) -> String {
        self.with_sinks_and(doc_id, None, make)
    }

    /// The same; `own`: the bytes of the one picture to keep (the clipboard's), instead of a
    /// page's picture file.
    pub(super) fn with_sinks_and(&mut self, doc_id: &str, own: Option<&[u8]>, make: impl FnOnce(&mut crate::pdfimport::Sinks) -> String) -> String {
        let nb = &mut self.nb;
        let mut new_graphs: Vec<(String, serde_json::Value)> = Vec::new();
        let mut new_pictures: Vec<(String, serde_json::Value)> = Vec::new();
        let taken: Vec<String> = nb.graphs.iter().map(|g| g.0.clone()).collect();
        let html = {
            let mut graph = |g: serde_json::Value| {
                let mut id = nb.new_graph_id();
                while taken.contains(&id) || new_graphs.iter().any(|x| x.0 == id) {
                    id = nb.new_graph_id();
                }
                new_graphs.push((id.clone(), g));
                id
            };
            let own_name = own.map(|_| {
                let taken: Vec<String> = nb.pictures.as_ref().and_then(|p| p.as_object()).map(|o| o.keys().cloned().collect()).unwrap_or_default();
                (1..).map(|k| format!("pasted-{k}")).find(|n| !taken.contains(n)).unwrap()
            });
            let mut picture = |file: &str| {
                if let (Some(bytes), Some(name)) = (own, own_name.as_ref()) {
                    new_pictures.push((name.clone(), picture_entry_bytes(bytes)?));
                    return Some(name.clone());
                }
                let name = format!("{}-{}", &doc_id[..12.min(doc_id.len())], file.trim_end_matches(".png"));
                let path = nb_core::store::document_dir(doc_id).ok()?.join("pages").join(file);
                let p = picture_entry(&path)?;
                new_pictures.push((name.clone(), p));
                Some(name)
            };
            make(&mut crate::pdfimport::Sinks { doc_id, graph: &mut graph, picture: &mut picture })
        };
        self.nb.graphs.extend(new_graphs);
        if !new_pictures.is_empty() {
            let all = self.nb.pictures.get_or_insert_with(|| serde_json::json!({}));
            if !all.is_object() {
                *all = serde_json::json!({});
            }
            for (k, v) in new_pictures {
                all[k] = v;
            }
        }
        html
    }

    /// Each frame while a PDF is read: the pages that are ready, added in order.
    pub(super) fn poll_import(&mut self, ctx: &egui::Context) {
        // (what is put into the student preview is thrown away with it: the pages wait)
        if self.preview.is_some() {
            return;
        }
        self.poll_pictures(ctx);
        let Some(job) = self.importing.as_mut() else { return };
        ctx.request_repaint_after(Duration::from_millis(500));
        if job.polled.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
            return;
        }
        job.polled = Some(Instant::now());
        let (doc_id, mut next, total, name) = (job.id.clone(), job.next, job.total, job.name.clone());
        let Some(reader) = self.reader.as_ref() else { return };
        let snap = reader.snapshot(&doc_id);
        let done: Vec<usize> = snap["done"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect()).unwrap_or_default();
        let errors = snap["errors"].as_object().cloned().unwrap_or_default();
        let mut html = String::new();
        let mut added = Vec::new();
        while next <= total {
            if done.contains(&next)
                && let Some(record) = nb_core::pipeline::load_page(&doc_id, next)
            {
                html.push_str(&self.with_sinks(&doc_id, |s| crate::pdfimport::page_html_with(&record, s)));
            } else if let Some(e) = errors.get(&next.to_string()) {
                html.push_str(&crate::pdfimport::failed_page_html(next, e.as_str().unwrap_or("unknown")));
            } else {
                break;
            }
            added.push(next);
            next += 1;
        }
        if let Some(job) = self.importing.as_mut() {
            job.next = next;
        }
        let document_error = errors.get("document").map(|e| e.as_str().unwrap_or("").to_string());
        if !html.is_empty() {
            // added at the end; the caret stays where it is
            let keep = self.cursor;
            let mut all = self.nb.doc.to_html();
            all.push_str(&html);
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = Document::from_html(&all);
            self.nb.doc.revision = rev;
            self.set_cursor = Some(keep);
            // graph lines read from a page: short or rounded as the settings say
            self.refresh_graph_lines();
            if added.contains(&1) {
                self.say("Page 1 is in the document. Press F8 to go to the first review note.");
            }
        }
        if let Some(e) = document_error {
            self.say(format!("{name} could not be read: {e}"));
            self.importing = None;
            return;
        }
        // pictures of earlier pages whose descriptions came meanwhile
        self.fill_waiting_figures(&doc_id);
        if next > total {
            let notes = self.nb.doc.blocks.iter().filter(|b| b.attr("data-warning").is_some()).count();
            let waiting = self.waiting_figures(&doc_id);
            self.say(format!(
                "{name} is converted. {}{}",
                if notes > 0 { format!("{notes} review {}; F8 goes to the next one.", if notes == 1 { "note" } else { "notes" }) } else { "No review notes.".into() },
                if waiting > 0 {
                    format!(" {waiting} {} still being described; their places are marked.", if waiting == 1 { "picture is" } else { "pictures are" })
                } else {
                    String::new()
                }
            ));
            // another PDF can be imported while the pictures are described
            self.importing = None;
            if waiting > 0 {
                self.picture_waits.push(PictureWait { id: doc_id, name, idle: 0, polled: Instant::now() });
            }
        }
    }

    /// The lines of this PDF still waiting for a picture's description.
    pub fn waiting_figures(&self, doc_id: &str) -> usize {
        let prefix = format!("{doc_id}:");
        self.nb.doc.blocks.iter().filter(|b| b.attr("data-figure").is_some_and(|f| f.starts_with(&prefix))).count()
    }

    /// Whether some PDF's pictures are still being described (its pages all in).
    pub fn pictures_pending(&self) -> bool {
        !self.picture_waits.is_empty()
    }

    /// While a PDF's pictures are being described (its pages all in): every second and a half, the
    /// waiting lines whose descriptions have arrived are filled in.
    fn poll_pictures(&mut self, ctx: &egui::Context) {
        if self.picture_waits.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(1500));
        let mut k = 0;
        while k < self.picture_waits.len() {
            if self.picture_waits[k].polled.elapsed() < Duration::from_millis(1500) {
                k += 1;
                continue;
            }
            self.picture_waits[k].polled = Instant::now();
            let (id, name) = (self.picture_waits[k].id.clone(), self.picture_waits[k].name.clone());
            // (the document was replaced, or the waiting lines were deleted: nothing to fill)
            if self.waiting_figures(&id) == 0 {
                self.picture_waits.remove(k);
                continue;
            }
            let queue = self.reader.as_ref().map_or(0, |r| r.snapshot(&id)["figures_waiting"].as_u64().unwrap_or(0));
            let filled = self.fill_waiting_figures(&id);
            let waiting = self.waiting_figures(&id);
            // pictures that ran out of time: one message, "Try again" or "Keep it as it is"
            let timed = self.timed_out_new(&id);
            if !timed.is_empty() {
                if self.dialog.is_some() {
                    // (asked once the open window is closed)
                    k += 1;
                    continue;
                }
                for (page, line, _) in &timed {
                    self.timed_out_seen.insert((id.clone(), *page, *line));
                }
                self.dialog = Some(Dialog::TimedOut { id: id.clone(), name: name.clone(), items: timed, first: true });
            }
            if filled > 0 {
                self.say(if waiting > 0 {
                    format!("{filled} more {} described in {name}.", if filled == 1 { "picture" } else { "pictures" })
                } else {
                    format!("All pictures in {name} are described.")
                });
            }
            // the picture queue empty twice in a row: nothing more will arrive
            let w = &mut self.picture_waits[k];
            w.idle = if queue > 0 { 0 } else { w.idle + 1 };
            if waiting == 0 {
                self.picture_waits.remove(k);
                continue;
            }
            if w.idle >= 2 {
                self.say(format!("{waiting} {} in {name} could not be described.", if waiting == 1 { "picture" } else { "pictures" }));
                self.picture_waits.remove(k);
                continue;
            }
            k += 1;
        }
    }

    /// The message about pictures that ran out of time, for any PDF with such a line in the
    /// document (also when none of its pictures is still waiting). Once for each picture.
    pub(super) fn ask_timed_out(&mut self) {
        if self.dialog.is_some() || self.reader.is_none() || self.preview.is_some() {
            return;
        }
        // (twice a second is soon enough; it asks the reader about every PDF in the document)
        if self.timed_out_asked.is_some_and(|t| t.elapsed() < Duration::from_millis(500)) {
            return;
        }
        self.timed_out_asked = Some(Instant::now());
        let mut ids: Vec<String> = self.nb.doc.blocks.iter().filter_map(|b| b.attr("data-timed-out")).filter_map(|k| k.rsplitn(3, ':').nth(2).map(str::to_string)).collect();
        ids.dedup();
        for id in ids {
            let timed = self.timed_out_new(&id);
            if timed.is_empty() {
                continue;
            }
            for (page, line, _) in &timed {
                self.timed_out_seen.insert((id.clone(), *page, *line));
            }
            let name = nb_core::store::load_meta(&id).ok().and_then(|m| m["name"].as_str().map(str::to_string)).unwrap_or_else(|| "the PDF".into());
            let name = name.trim_end_matches(".pdf").to_string();
            self.dialog = Some(Dialog::TimedOut { id, name, items: timed, first: true });
            return;
        }
    }

    /// This PDF's pictures that ran out of time and have not been asked about yet, once their
    /// lines are in the document: (page, line, picture file name).
    fn timed_out_new(&self, id: &str) -> Vec<(u64, i64, String)> {
        let Some(reader) = self.reader.as_ref() else { return vec![] };
        let list = reader.snapshot(id)["pictures_timed_out"].as_array().cloned().unwrap_or_default();
        list.iter()
            .filter_map(|t| Some((t["page"].as_u64()?, t["line"].as_i64()?, t["picture"].as_str().unwrap_or("").to_string())))
            .filter(|(page, line, _)| !self.timed_out_seen.contains(&(id.to_string(), *page, *line)))
            .filter(|(page, line, _)| self.nb.doc.blocks.iter().any(|b| b.attr("data-timed-out") == Some(format!("{id}:{page}:{line}").as_str())))
            .collect()
    }

    /// The message's words: "In H8B, page 3, picture 2 could not be read in time."
    pub fn timed_out_words(name: &str, items: &[(u64, i64, String)]) -> String {
        let one = |(page, _, picture): &(u64, i64, String)| {
            // "figure-<page>-<k>.png": k is the picture's number on its page
            let k = picture.trim_end_matches(".png").rsplit('-').next().and_then(|k| k.parse::<u64>().ok());
            match k {
                Some(k) => format!("page {page}, picture {k}"),
                None => format!("a picture on page {page}"),
            }
        };
        let places: Vec<String> = items.iter().map(one).collect();
        if places.len() == 1 {
            format!("In {name}, {} could not be read in time. Try again, with more time, or keep it as it is?", places[0])
        } else {
            format!("In {name}, {} pictures could not be read in time: {}. Try again, with more time, or keep them as they are?", places.len(), places.join("; "))
        }
    }

    /// Try again: each picture waits for the picture reader again, with nb-core's longer limit,
    /// and its line becomes a waiting line again, filled in when the picture is read.
    pub(super) fn retry_timed_out(&mut self, id: &str, name: &str, items: &[(u64, i64, String)]) {
        let mut again = 0;
        for (page, line, _) in items {
            let ok = self.reader.as_ref().is_some_and(|r| r.retry_picture(id, *page as usize, *line, None).unwrap_or(false));
            if !ok {
                continue;
            }
            let key = format!("{id}:{page}:{line}");
            let mut html = self.nb.doc.to_html();
            let tag = format!(r#" data-timed-out="{key}""#);
            if let Some(pos) = html.find(&tag) {
                let open = html[..pos].rfind("<p").unwrap_or(pos);
                let close = pos + html[pos..].find("</p>").map_or(0, |e| e + 4);
                html.replace_range(open..close, &format!(r#"<p class="figure-line waiting" data-figure="{key}">A picture on page {page}: it is being read again; this line will be replaced.</p>"#));
                let rev = self.nb.doc.revision + 1;
                let keep = self.cursor;
                self.nb.doc = Document::from_html(&html);
                self.nb.doc.revision = rev;
                let n = self.nb.doc.text.chars().count();
                self.set_cursor = Some((keep.0.min(n), keep.1.min(n)));
            }
            // (asked again if it runs out of time again)
            self.timed_out_seen.remove(&(id.to_string(), *page, *line));
            again += 1;
        }
        if again > 0 && !self.picture_waits.iter().any(|w| w.id == id) {
            self.picture_waits.push(PictureWait { id: id.to_string(), name: name.to_string(), idle: 0, polled: Instant::now() });
        }
        self.say(if again == 1 { "Reading the picture again.".to_string() } else { format!("Reading {again} pictures again.") });
    }

    /// Each waiting picture of this PDF whose description has arrived takes its waiting line's
    /// place. If you typed into the waiting line, your words are
    /// kept and the description goes right after them. Returns how many were filled.
    fn fill_waiting_figures(&mut self, doc_id: &str) -> usize {
        let prefix = format!("{doc_id}:");
        let mut records: std::collections::HashMap<u64, Option<serde_json::Value>> = std::collections::HashMap::new();
        let mut filled = 0;
        let mut line = 0;
        while line < self.nb.doc.blocks.len() {
            let block = &self.nb.doc.blocks[line];
            let Some(key) = block.attr("data-figure").filter(|f| f.starts_with(&prefix)).map(str::to_string) else {
                line += 1;
                continue;
            };
            if block.tag != "p" || !block.lists.is_empty() {
                line += 1;
                continue;
            }
            let mut parts = key.rsplitn(3, ':');
            let (Some(Ok(fig_line)), Some(Ok(page))) = (parts.next().map(str::parse::<i64>), parts.next().map(str::parse::<u64>)) else {
                line += 1;
                continue;
            };
            let record = records.entry(page).or_insert_with(|| nb_core::pipeline::load_page(doc_id, page as usize));
            let figure = record
                .as_ref()
                .and_then(|r| r["figures"].as_array())
                .and_then(|a| a.iter().find(|f| f["line"].as_i64() == Some(fig_line)))
                .filter(|f| f["pending"].as_bool() != Some(true))
                .cloned();
            let Some(figure) = figure else {
                line += 1;
                continue;
            };
            let html = self.with_sinks(doc_id, |s| crate::pdfimport::figure_html(&figure, s));
            // a picture that ran out of time: its line is marked, so that Try again can find it
            let html = if figure["timed_out"].as_bool() == Some(true) && !html.contains("data-timed-out") { html.replacen("<p", &format!(r#"<p data-timed-out="{key}""#), 1) } else { html };
            // the waiting line's own words (today's, or an older document's) are replaced
            let text = self.nb.doc.line_text(line);
            let replace = text.contains("this line will be replaced") || text.contains("its description is on the way");
            // mark the line, find it in the HTML, and put the description in its place (or after it)
            let starts = self.nb.doc.line_starts();
            let (at, end) = (starts[line], starts.get(line + 1).map_or(self.nb.doc.text.chars().count(), |e| e - 1));
            let before = self.nb.doc.text.chars().count();
            let mark = format!("fill-{filled}-{line}");
            let b = &mut self.nb.doc.blocks[line];
            b.attrs.retain(|(k, _)| k != "data-figure");
            b.remove_class("waiting");
            b.attrs.push(("data-fill".into(), mark.clone()));
            let mut all = self.nb.doc.to_html();
            let tag = format!(r#" data-fill="{mark}""#);
            let Some(pos) = all.find(&tag) else {
                line += 1;
                continue;
            };
            let open = all[..pos].rfind("<p").unwrap_or(pos);
            let close = pos + all[pos..].find("</p>").map_or(0, |e| e + 4);
            if replace {
                all.replace_range(open..close, &html);
            } else {
                all.insert_str(close, &html);
                all.replace_range(pos..pos + tag.len(), "");
            }
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = Document::from_html(&all);
            self.nb.doc.revision = rev;
            // the caret stays on the same words: moved by what changed before it
            let grown = self.nb.doc.text.chars().count() as isize - before as isize;
            let shift = |c: usize| {
                if c > end || (!replace && c == end) {
                    (c as isize + grown).max(0) as usize
                } else if replace && c >= at {
                    at
                } else {
                    c
                }
            };
            let keep = self.set_cursor.unwrap_or(self.cursor);
            self.set_cursor = Some((shift(keep.0), shift(keep.1)));
            filled += 1;
            line += 1;
        }
        if filled > 0 {
            self.refresh_graph_lines();
        }
        filled
    }
}
