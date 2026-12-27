//! Graph from equations.
use super::*;

impl NotebookApp {
    pub(super) fn graph_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::GraphBox { text, line, error, first } = d else { return };
        let ctx = turn.ctx;
        let mut ok = false;
        egui::Modal::new(egui::Id::unique("graph-box")).show(ctx, |ui| {
            ui.heading("Graph from equations");
            let l = ui.label("Functions, one on each line");
            let r = ui.add(egui::TextEdit::multiline(text).desired_rows(4).desired_width(460.0)).labelled_by(l.id);
            if *first {
                r.request_focus();
                *first = false;
            }
            if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.ctrl))) {
                ok = true;
                // (Ctrl+Enter also put a new line in the box; it is not a function)
            }
            if !error.is_empty() {
                ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
            }
            ui.horizontal(|ui| {
                if ui.button("Make the graph").clicked() {
                    ok = true;
                }
                if ui.button("Cancel").clicked() {
                    turn.keep = false;
                }
            });
            ui.label("Type each function as plain text or LaTeX, for example y = x^2 on one line and y = 2x + 3 on the next. Enter starts a new line; Control+Enter makes the graph. Tab goes to the two functions in graph mode.");
        });
        if ok {
            let at = *line;
            match Self::graph_box_latex(text).and_then(|l| self.put_graph(&l, at, false)) {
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
