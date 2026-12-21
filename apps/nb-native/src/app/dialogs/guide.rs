//! Help > User guide, and the changelog: a page read line by line.
use super::*;

impl NotebookApp {
    pub(super) fn guide_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Guide { file, lines, text, jump, first } = d else { return };
        let ctx = turn.ctx;
        let id = egui::Id::unique("guide-text");
        let caret = egui::text_edit::TextEditState::load(ctx, id).and_then(|st| st.cursor.char_range()).map(|r| r.primary.index.0).unwrap_or(0);
        let starts: Vec<usize> = lines.iter().scan(0usize, |at, l| {
            let s = *at;
            *at += l.text.chars().count() + 1;
            Some(s)
        }).collect();
        let line_here = starts.iter().rposition(|&s| s <= caret).unwrap_or(0);
        // H and Shift+H: the next and previous heading; Enter: the line's link; typing does nothing.
        let mut keys: Vec<(Key, bool)> = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key { key: k @ (Key::H | Key::Enter), pressed, modifiers, .. } if !modifiers.ctrl && !modifiers.alt => {
                    if *pressed {
                        keys.push((*k, modifiers.shift));
                    }
                    false
                }
                egui::Event::Key { key: Key::Backspace | Key::Delete | Key::Tab, modifiers, .. } if !modifiers.ctrl => false,
                egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut => false,
                _ => true,
            })
        });
        let mut follow: Option<String> = None;
        for (k, shift) in keys {
            if k == Key::H {
                let found = if shift {
                    (0..line_here).rev().find(|&n| lines[n].heading.is_some())
                } else {
                    (line_here + 1..lines.len()).find(|&n| lines[n].heading.is_some())
                };
                match found {
                    Some(n) => {
                        *jump = Some(n);
                        let w = Self::guide_line_words(&lines[n]);
                        self.say(w);
                    }
                    None => self.say(if shift { "No heading above." } else { "No more headings." }),
                }
            } else if let Some(href) = lines.get(line_here).and_then(|l| l.links.first()) {
                follow = Some(href.clone());
            } else {
                self.say("No link on this line.");
            }
        }
        if let Some(n) = jump.take() {
            let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
            let at = starts.get(n).copied().unwrap_or(0);
            st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
            st.store(ctx, id);
        }
        let title = lines.iter().find(|l| l.heading.as_ref().is_some_and(|h| h.0 == 1)).map(|l| l.text.clone()).unwrap_or_else(|| "User guide".into());
        egui::Modal::new(egui::Id::unique("guide")).show(ctx, |ui| {
            ui.heading(title.as_str());
            ui.label("H and Shift+H go from heading to heading; Enter on a line with a link follows it; Escape closes.");
            let mut shown = text.clone();
            egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                let r = ui.add(egui::TextEdit::multiline(&mut shown).id(id).desired_width(760.0).desired_rows(24));
                if *first {
                    r.request_focus();
                    *first = false;
                }
                ui.ctx().accesskit_node_builder(r.id, |n| {
                    n.set_label(title.clone());
                    n.set_read_only();
                });
            });
            if ui.button("Close").clicked() {
                turn.keep = false;
            }
        });
        if let Some(href) = follow {
            let file = file.clone();
            let d_now = std::mem::replace(d, Dialog::Keys { selected: 0, first: false });
            self.dialog = Some(d_now);
            let target = self.follow_guide_link(&file, &href);
            match (target, self.dialog.take()) {
                (Some(n), Some(Dialog::Guide { file, lines, text, first, .. })) => {
                    let w = Self::guide_line_words(&lines[n]);
                    self.say(w);
                    *d = Dialog::Guide { file, lines, text, jump: Some(n), first };
                }
                (_, Some(other)) => *d = other,
                (_, None) => turn.keep = false,
            }
        }
    }
}
