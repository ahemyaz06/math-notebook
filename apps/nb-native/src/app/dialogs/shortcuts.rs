//! Help > Keyboard shortcuts.
use super::*;

impl NotebookApp {
    pub(super) fn shortcuts_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Keys { selected, first } = d else { return };
        let ctx = turn.ctx;
        let rows: Vec<(String, String)> = menus::listed().into_iter().filter(|(_, k)| !k.is_empty()).collect();
        egui::Modal::new(egui::Id::unique("keys")).show(ctx, |ui| {
            ui.heading("Keyboard shortcuts");
            egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                for (k, (name, key)) in rows.iter().enumerate() {
                    let r = ui.selectable_label(k == *selected, format!("{name}: {key}"));
                    choice_item(ui, &r, false, k, rows.len());
                    if *first && k == *selected {
                        r.request_focus();
                        r.scroll_to_me(None);
                        *first = false;
                    }
                }
            });
            ui.label("Up and Down read the keys one by one; Escape closes. In graph mode, H lists its keys.");
            if ui.button("Close").clicked() {
                turn.keep = false;
            }
        });
        let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
        if up && *selected > 0 {
            *selected -= 1;
            *first = true;
        }
        if down && *selected + 1 < rows.len() {
            *selected += 1;
            *first = true;
        }
    }
}
