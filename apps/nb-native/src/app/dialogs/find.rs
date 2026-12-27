//! Find and Replace.
use super::*;

impl NotebookApp {
    pub(super) fn find_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Find { query, replace, first } = d else { return };
        let ctx = turn.ctx;
        let mut go: Option<bool> = None;
        let mut all = false;
        egui::Modal::new(egui::Id::unique("find")).show(ctx, |ui| {
            ui.heading(if replace.is_some() { "Replace" } else { "Find" });
            let l = ui.label("Find what:");
            let r = ui.add(egui::TextEdit::singleline(query).desired_width(400.0)).labelled_by(l.id);
            if *first {
                r.request_focus();
                *first = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                go = Some(true);
            }
            if let Some(rep) = replace {
                let l2 = ui.label("Replace with:");
                let r = ui.add(egui::TextEdit::singleline(rep).desired_width(400.0)).labelled_by(l2.id);
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    go = Some(true);
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Find next").clicked() {
                    go = Some(true);
                }
                if ui.button("Find previous").clicked() {
                    go = Some(false);
                }
                if replace.is_some() && ui.button("Replace all").clicked() {
                    all = true;
                }
                if ui.button("Close").clicked() {
                    turn.keep = false;
                }
            });
        });
        if let Some(fwd) = go {
            let q = query.clone();
            self.find(&q, fwd);
            turn.keep = false;
            self.focus_doc = true;
        }
        if all {
            let (q, w) = (query.clone(), replace.clone().unwrap_or_default());
            self.replace_all(&q, &w);
            turn.keep = false;
            self.focus_doc = true;
        }
    }
}
