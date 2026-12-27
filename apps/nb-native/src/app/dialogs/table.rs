//! Insert table.
use super::*;

impl NotebookApp {
    pub(super) fn table_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Table { cols, rows, header, error, first } = d else { return };
        let ctx = turn.ctx;
        let mut insert = false;
        egui::Modal::new(egui::Id::unique("table")).show(ctx, |ui| {
            ui.heading("Insert table");
            let l = ui.label("Number of columns");
            let r = ui.add(egui::TextEdit::singleline(cols).desired_width(80.0)).labelled_by(l.id);
            if *first {
                r.request_focus();
                *first = false;
            }
            let l2 = ui.label("Number of rows");
            let r2 = ui.add(egui::TextEdit::singleline(rows).desired_width(80.0)).labelled_by(l2.id);
            ui.checkbox(header, "First row is a header row");
            if !error.is_empty() {
                ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
            }
            if (r.lost_focus() || r2.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter)) {
                insert = true;
            }
            ui.horizontal(|ui| {
                if ui.button("Insert").clicked() {
                    insert = true;
                }
                if ui.button("Cancel").clicked() {
                    turn.keep = false;
                }
            });
            ui.label("In a table, Tab and Shift+Tab move between cells; Tab in the last cell adds a row. Insert, Table adds and deletes rows and columns.");
        });
        if insert {
            let c = cols.trim().parse::<usize>().ok().filter(|c| (1..=20).contains(c));
            let r = rows.trim().parse::<usize>().ok().filter(|r| (1..=200).contains(r));
            match (c, r) {
                (None, _) => *error = "Columns must be a whole number from 1 to 20.".into(),
                (_, None) => *error = "Rows must be a whole number from 1 to 200.".into(),
                (Some(c), Some(r)) => {
                    turn.keep = false;
                    self.begin_step();
                    let line = self.caret_line();
                    let at = self.nb.doc.insert_table(self.nb.doc.end_of_table(line), r, c, *header);
                    self.set_cursor = Some((at, at));
                    self.say(format!(
                        "Table with {c} {} and {r} {}{}. You are in the first cell. Tab moves to the next cell.",
                        if c == 1 { "column" } else { "columns" },
                        if r == 1 { "row" } else { "rows" },
                        if *header { ", the first row is the header" } else { "" }
                    ));
                }
            }
            if !error.is_empty() {
                let e = error.clone();
                *first = true; // (Enter took the keyboard out of the field)
                self.say(e);
            }
        }
    }
}
