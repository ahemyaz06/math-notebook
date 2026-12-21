//! The list of headings.
use super::*;

impl NotebookApp {
    pub(super) fn headings_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Headings { selected, first } = d else { return };
        let ctx = turn.ctx;
        let hs = self.heading_lines();
        let mut chosen = None;
        egui::Modal::new(egui::Id::unique("headings")).show(ctx, |ui| {
            ui.heading("Headings");
            egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                for (k, (line, words)) in hs.iter().enumerate() {
                    let r = ui.selectable_label(k == *selected, words);
                    choice_item(ui, &r, false, k, hs.len());
                    if *first && k == *selected {
                        r.request_focus();
                        *first = false;
                    }
                    if r.has_focus() {
                        *selected = k;
                    }
                    if r.clicked() {
                        chosen = Some(*line);
                    }
                }
            });
            ui.label("Up and Down move, Enter goes to the heading, Escape closes.");
        });
        let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
        if up && *selected > 0 {
            *selected -= 1;
            *first = true;
        }
        if down && *selected + 1 < hs.len() {
            *selected += 1;
            *first = true;
        }
        if let Some(l) = chosen {
            turn.keep = false;
            self.focus_doc = true;
            self.go_to_line(l);
        }
    }
}
