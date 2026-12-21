//! Recover unsaved work.
use super::*;

impl NotebookApp {
    pub(super) fn recovery_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Recovery { drafts, selected, first, error } = d else { return };
        let ctx = turn.ctx;
        let mut action: Option<&str> = None;
        egui::Modal::new(egui::Id::unique("recovery")).show(ctx, |ui| {
            ui.heading("Recover unsaved work");
            ui.label("Choose a draft. Recovered work opens as an unsaved notebook. Save it to a file with Ctrl+S.");
            ui.label("Recovery drafts:");
            for (k, (_, words)) in drafts.iter().enumerate() {
                let r = ui.selectable_label(k == *selected, words);
                choice_item(ui, &r, false, k, drafts.len());
                if *first && k == *selected {
                    r.request_focus();
                    *first = false;
                }
                if r.has_focus() {
                    *selected = k;
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        action = Some("recover");
                    }
                }
                if r.clicked() {
                    *selected = k;
                }
            }
            if !error.is_empty() {
                ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
            }
            ui.horizontal(|ui| {
                if ui.button("Recover selected draft").clicked() {
                    action = Some("recover");
                }
                if ui.button("Keep for later").clicked() {
                    action = Some("later");
                }
                if ui.button("Discard selected draft").clicked() {
                    action = Some("discard");
                }
            });
        });
        let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
        if up && *selected > 0 {
            *selected -= 1;
            *first = true;
        }
        if down && *selected + 1 < drafts.len() {
            *selected += 1;
            *first = true;
        }
        match action {
            Some("later") => turn.keep = false,
            Some("recover") => {
                let id = drafts[*selected].0.clone();
                match self.recover(&id) {
                    Ok(()) => turn.keep = false,
                    Err(_) => *error = "Could not use this recovery draft. Try opening the recovery list again.".into(),
                }
            }
            Some("discard") => {
                let (id, words) = drafts[*selected].clone();
                let sure = crate::outside::answer(rfd::MessageDialog::new()
                    .set_title("Math Notebook")
                    .set_description(format!("Discard the recovery draft for {words}?"))
                    .set_buttons(rfd::MessageButtons::YesNo));
                if sure == rfd::MessageDialogResult::Yes {
                    match self.drafts.discard(&id) {
                        Ok(()) => {
                            drafts.remove(*selected);
                            if drafts.is_empty() {
                                turn.keep = false;
                                self.say("Recovery draft discarded.");
                            } else {
                                *selected = 0;
                                *first = true;
                                *error = "Recovery draft discarded.".into();
                            }
                        }
                        Err(_) => *error = "Could not use this recovery draft. Try opening the recovery list again.".into(),
                    }
                }
            }
            _ => {}
        }
    }
}
