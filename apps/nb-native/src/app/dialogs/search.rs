//! Tools > Search all PDFs.
use super::*;

impl NotebookApp {
    pub(super) fn search_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Search { query, results, selected, searched, first, to_list } = d else { return };
        let ctx = turn.ctx;
        let mut run = false;
        let mut chosen: Option<usize> = None;
        let mut in_list = false;
        egui::Modal::new(egui::Id::unique("search-pdfs")).show(ctx, |ui| {
            ui.heading("Search all PDFs");
            let l = ui.label("Words to find (every page read so far, any case):");
            let r = ui.add(egui::TextEdit::singleline(query).desired_width(480.0)).labelled_by(l.id);
            if *first {
                r.request_focus();
                *first = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                run = true;
            }
            if *searched {
                ui.label(match results.len() {
                    0 => "Nothing found.".to_string(),
                    1 => "1 place found. Enter brings its page into the document.".to_string(),
                    n => format!("{n} places found. Up and Down move; Enter brings that page into the document."),
                });
            }
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                for (k, res) in results.iter().enumerate() {
                    let r = ui.selectable_label(k == *selected, Self::search_result_words(res));
                    choice_item(ui, &r, false, k, results.len());
                    if *to_list && k == *selected {
                        r.request_focus();
                        *to_list = false;
                    }
                    if r.has_focus() {
                        *selected = k;
                        in_list = true;
                    }
                    if r.clicked() {
                        chosen = Some(k);
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Search").clicked() {
                    run = true;
                }
                if ui.button("Close").clicked() {
                    turn.keep = false;
                }
            });
        });
        let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
        if in_list && !results.is_empty() && *searched {
            if up && *selected > 0 {
                *selected -= 1;
                *to_list = true;
            }
            if down && *selected + 1 < results.len() {
                *selected += 1;
                *to_list = true;
            }
        }
        if run {
            *results = nb_core::search::search(query, 200);
            *searched = true;
            *selected = 0;
            *to_list = !results.is_empty();
            let n = results.len();
            self.say(match n {
                0 => format!("Nothing found for {query}."),
                1 => "1 place found.".to_string(),
                n => format!("{n} places found."),
            });
        }
        if let Some(k) = chosen {
            let r = results[k].clone();
            self.focus_doc = true;
            let (id, page, name) = (r["id"].as_str().unwrap_or("").to_string(), r["page"].as_u64().unwrap_or(1) as usize, r["name"].as_str().unwrap_or("").to_string());
            self.dialog = None;
            self.bring_page_in(&id, page, &name);
            turn.settled = true;
            return;
        }
    }
}
