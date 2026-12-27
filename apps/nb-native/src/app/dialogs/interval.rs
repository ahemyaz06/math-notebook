//! The interval of an equation (Ctrl+Shift+D).
use super::*;

impl NotebookApp {
    pub(super) fn interval_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Interval { eq, main, text, error, first } = d else { return };
        let ctx = turn.ctx;
        let mut ok = false;
        egui::Modal::new(egui::Id::unique("interval")).show(ctx, |ui| {
            ui.heading("Interval");
            ui.label(format!("For the equation {main}."));
            let l = ui.label("Interval for x");
            let r = ui.add(egui::TextEdit::singleline(text).desired_width(260.0)).labelled_by(l.id);
            if *first {
                r.request_focus();
                *first = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                ok = true;
            }
            if !error.is_empty() {
                ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
            }
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    ok = true;
                }
                if ui.button("Cancel").clicked() {
                    turn.keep = false;
                }
            });
            ui.label("Write where the equation applies, for example [0, 2pi], (0, pi], [0, inf), 0 to 2pi, or 0 < x <= pi. A square bracket includes that end and a round one leaves it out. Leave it empty to take the interval away.");
        });
        if ok {
            let (e, m, t) = (*eq, main.clone(), text.clone());
            match self.commit_interval(e, &m, &t) {
                Ok(()) => turn.keep = false,
                Err(msg) => {
                    *error = msg.clone();
                    *first = true; // (Enter took the keyboard out of the field)
                    self.say(msg);
                }
            }
        }
    }
}
