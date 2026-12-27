//! One question of graph mode, such as the x to go to.
use super::*;

impl NotebookApp {
    pub(super) fn ask_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Ask { title, prompt, text, first, error } = d else { return };
        let ctx = turn.ctx;
        let mut done = false;
        egui::Modal::new(egui::Id::unique("graph-ask")).show(ctx, |ui| {
            ui.heading(title.as_str());
            let l = ui.label(prompt.as_str());
            let r = ui.add(egui::TextEdit::singleline(text).desired_width(200.0)).labelled_by(l.id);
            if *first {
                r.request_focus();
                *first = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                done = true;
            }
            if !error.is_empty() {
                ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
            }
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    done = true;
                }
                if ui.button("Cancel").clicked() {
                    turn.keep = false;
                }
            });
        });
        if done && let Some(g) = self.graph.as_mut() {
            match g.answer(text, &mut self.engine) {
                Ok(out) => {
                    turn.keep = false;
                    self.dialog = None;
                    self.graph_outs(out);
                    if self.dialog.is_some() {
                        turn.settled = true;
                        return;
                    }
                }
                Err(e) => {
                    *error = e.clone();
                    *first = true; // (Enter took the keyboard out of the field)
                    self.say(e);
                }
            }
        }
    }
}
