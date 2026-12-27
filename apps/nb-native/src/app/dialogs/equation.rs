//! Insert equation and Edit equation.
use super::*;

impl NotebookApp {
    pub(super) fn equation_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Equation { text, editing, below, error, first } = d else { return };
        let ctx = turn.ctx;
        let title = if editing.is_some() { "Edit equation" } else { "Insert equation" };
        let mut done = false;
        egui::Modal::new(egui::Id::unique("equation")).show(ctx, |ui| {
            ui.heading(title);
            let l = ui.label("Equation, as plain text (x^2 + 1) or LaTeX:");
            let r = ui.add(egui::TextEdit::singleline(text).desired_width(500.0).font(FontId::proportional(18.0))).labelled_by(l.id);
            if *first {
                r.request_focus();
                *first = false;
            }
            match self.latex_of_box(text, *editing) {
                Ok(latex) if !latex.is_empty() => {
                    ui.label(format!("LaTeX: {latex}"));
                }
                Ok(_) => {}
                Err(e) => {
                    ui.label(format!("Not maths yet: {e}"));
                }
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
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                done = true;
            }
        });
        if done {
            let (t, e) = (text.clone(), *editing);
            match self.finish_equation(&t, e, *below) {
                Ok(()) => {
                    turn.keep = false;
                    self.focus_doc = true;
                }
                Err(msg) => {
                    *error = msg.clone();
                    // (Enter took the keyboard out of the field: what was typed next went nowhere)
                    *first = true;
                    self.say(msg);
                }
            }
        }
    }
}
