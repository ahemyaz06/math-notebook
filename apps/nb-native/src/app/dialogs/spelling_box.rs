//! The spelling box (F7).
use super::*;

impl NotebookApp {
    pub(super) fn spelling_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Spelling { m, to, selected, first } = d else { return };
        let ctx = turn.ctx;
        let mut action: Option<&str> = None;
        let options: Vec<(String, String)> = if m.action == "delete" {
            vec![(format!("Delete the second \"{}\"", m.word), String::new())]
        } else {
            m.suggestions.iter().map(|w| (w.clone(), w.clone())).collect()
        };
        let context = self.context_of(m);
        egui::Modal::new(egui::Id::unique("spelling")).show(ctx, |ui| {
            ui.heading("Spelling");
            ui.label(Self::describe_mistake(m));
            ui.label(format!("In: {context}"));
            ui.label("Suggestions:");
            if options.is_empty() {
                ui.label("No suggestions");
            }
            for (k, (label, value)) in options.iter().enumerate() {
                let r = ui.selectable_label(k == *selected, label);
                choice_item(ui, &r, false, k, options.len());
                if *first && k == *selected {
                    r.request_focus();
                    *first = false;
                }
                if r.has_focus() || r.clicked() {
                    *selected = k;
                    *to = value.clone();
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        action = Some("change");
                    }
                }
            }
            if m.action != "delete" {
                let l = ui.label("Change to:");
                let r = ui.add(egui::TextEdit::singleline(to).desired_width(260.0)).labelled_by(l.id);
                if *first {
                    r.request_focus();
                    *first = false;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    action = Some("change");
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(if m.action == "delete" { "Delete" } else { "Change" }).clicked() {
                    action = Some("change");
                }
                if ui.add_enabled(m.action != "delete", egui::Button::new("Change all")).clicked() {
                    action = Some("changeAll");
                }
                if ui.button("Ignore").clicked() {
                    action = Some("ignore");
                }
                if ui.button("Ignore all").clicked() {
                    action = Some("ignoreAll");
                }
                if ui.add_enabled(m.action != "delete", egui::Button::new("Add to dictionary")).clicked() {
                    action = Some("add");
                }
                if ui.button("Close").clicked() {
                    action = Some("close");
                }
            });
        });
        let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
        if up && *selected > 0 {
            *selected -= 1;
            *first = true;
        }
        if down && *selected + 1 < options.len() {
            *selected += 1;
            *first = true;
        }
        if turn.escape || action == Some("close") {
            // Leaving: back in the document with the word selected.
            self.set_cursor = Some((m.end, m.start));
            turn.keep = false;
        } else if let Some(kind) = action {
            let (mm, tt) = (m.clone(), to.clone());
            self.dialog = None;
            self.spell_action(&mm, kind, &tt);
            if self.dialog.is_some() {
                turn.settled = true;
                return;
            }
            turn.keep = false;
        }
    }
}
