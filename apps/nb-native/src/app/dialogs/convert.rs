//! Convert math (Ctrl+Shift+M).
use super::*;

impl NotebookApp {
    pub(super) fn convert_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let ctx = turn.ctx;
        let mut copy = false;
        let mut insert = false;
        let mut changed = false;
        if let Dialog::Convert { input, from, to, output, error, note, first, .. } = &mut *d {
            egui::Modal::new(egui::Id::unique("convert")).show(ctx, |ui| {
                ui.heading("Convert math");
                let l = ui.label("Math to convert");
                let r = ui.add(egui::TextEdit::multiline(input).desired_rows(3).desired_width(520.0)).labelled_by(l.id);
                if *first {
                    r.request_focus();
                    *first = false;
                }
                changed |= r.changed();
                ui.horizontal(|ui| {
                    ui.label("It is written in:");
                    for (k, name) in ["Find out automatically", "Plain text", "LaTeX", "MathML"].iter().enumerate() {
                        let label = if k == 0 && !note.is_empty() { format!("{name} {note}") } else { name.to_string() };
                        if ui.radio(*from == k, label).clicked() {
                            *from = k;
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Convert to:");
                    for (k, name) in ["LaTeX", "Plain text", "MathML"].iter().enumerate() {
                        if ui.radio(*to == k, *name).clicked() {
                            *to = k;
                            changed = true;
                        }
                    }
                });
                let l2 = ui.label("Result");
                let mut shown = output.clone();
                ui.add(egui::TextEdit::multiline(&mut shown).desired_rows(3).desired_width(520.0).interactive(true)).labelled_by(l2.id);
                if !error.is_empty() {
                    ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
                }
                ui.horizontal(|ui| {
                    if ui.button("Copy result").clicked() {
                        copy = true;
                    }
                    if ui.button("Insert as equation").clicked() {
                        insert = true;
                    }
                    if ui.button("Close").clicked() {
                        turn.keep = false;
                    }
                });
                if ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.ctrl) {
                    copy = true;
                }
            });
        }
        if changed {
            Self::run_convert(d);
            if let Dialog::Convert { error, output, .. } = &*d {
                let said = if error.is_empty() { output.clone() } else { error.clone() };
                if !said.is_empty() {
                    self.pending_announce = Some((Instant::now() + Duration::from_millis(600), said));
                }
            }
        }
        if let Dialog::Convert { output, latex, error, input, .. } = d {
            if copy {
                if output.is_empty() {
                    *error = "There is nothing to copy yet.".into();
                } else if crate::clipboard::write(&crate::html::escape_text(output), output) {
                    self.say("Copied the result.");
                } else {
                    *error = "Could not copy.".into();
                }
            }
            if insert {
                if latex.is_empty() {
                    *error = "There is no equation to insert yet.".into();
                } else {
                    let (l, typed) = (latex.clone(), input.trim().to_string());
                    turn.keep = false;
                    self.begin_step();
                    let (a, b) = self.selection();
                    // beside the equation it came from: after it, not over it
                    let here = self.equation_at_caret();
                    let at = match here {
                        Some(i) if a == b && matches!(&self.nb.doc.atoms[i].kind, AtomKind::Equation { latex, .. } if *latex == typed) => {
                            let e = self.nb.doc.atoms[i].end();
                            (e, e)
                        }
                        _ => (a, b),
                    };
                    let (_, end) = self.nb.doc.insert_equation(at.0, at.1, &l, false);
                    self.set_cursor = Some((end, end));
                    self.say(format!("Equation inserted: {}", latex_to_plain(&l)));
                }
            }
        }
    }
}
