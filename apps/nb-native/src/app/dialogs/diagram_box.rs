//! Graph of vertices and edges: a new one, or one being changed.
use super::*;

impl NotebookApp {
    pub(super) fn diagram_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::DiagramBox { text, line, changing, error, first } = d else { return };
        let ctx = turn.ctx;
        // (taken before the field sees it, which would put a new line in the text)
        let mut ok = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Enter));
        egui::Modal::new(egui::Id::unique("diagram-box")).show(ctx, |ui| {
            ui.heading(if changing.is_some() { "Change the graph" } else { "Graph of vertices and edges" });
            let l = ui.label("Edges, such as A-B, B-C, C-A");
            let r = ui.add(egui::TextEdit::multiline(text).desired_rows(4).desired_width(460.0)).labelled_by(l.id);
            if *first {
                r.request_focus();
                // the caret after what is there, to go on typing
                let mut state = egui::text_edit::TextEditState::load(ctx, r.id).unwrap_or_default();
                state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(text.chars().count()))));
                state.store(ctx, r.id);
                *first = false;
            }
            if !error.is_empty() {
                ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
            }
            ui.horizontal(|ui| {
                ok |= ui.button(if changing.is_some() { "Change the graph" } else { "Make the graph" }).clicked();
                if ui.button("Cancel").clicked() {
                    turn.keep = false;
                }
            });
            ui.label("A-B is an edge, A->B an arrow, A-B 5 an edge with the number 5, and D alone a vertex with no edges. A comma or a new line goes between them. The way a book writes it works too: V = {a, b}, E = {{a, b}}, with (a, b) for an arrow. Control+Enter makes the graph.");
        });
        if ok {
            match self.put_diagram(text, *line, changing.as_deref()) {
                Ok(()) => turn.keep = false,
                Err(msg) => {
                    *error = msg.clone();
                    self.say(msg);
                }
            }
        }
    }
}
