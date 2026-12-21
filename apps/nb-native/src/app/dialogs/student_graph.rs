//! Graph for students: what is hidden, and what is locked.
use super::*;

impl NotebookApp {
    pub(super) fn student_graph_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::StudentGraph { id, has_formula, hide_formula, hide, locks, every, first } = d else { return };
        let ctx = turn.ctx;
        let mut save = false;
        egui::Modal::new(egui::Id::unique("student-graph")).show(ctx, |ui| {
            ui.heading("Graph for students");
            ui.label(if *has_formula { "Students always get the graph itself: its shape and sound." } else { "This graph was read from a PDF, so it has no formula to hide." });
            let r = ui.add_enabled(*has_formula, egui::Checkbox::new(hide_formula, "Hide the formula: students get the curve's points and find the function"));
            if *first {
                r.request_focus();
                *first = false;
            }
            ui.label("Also hide these, for students to find:");
            for (key, words) in crate::graph::HIDEABLE {
                let mut on = hide.iter().any(|h| h == key);
                let mut label = words.to_string();
                if let Some(c) = label.get_mut(0..1) {
                    c.make_ascii_uppercase();
                }
                if ui.checkbox(&mut on, label).changed() {
                    hide.retain(|h| h != key);
                    if on {
                        hide.push(key.to_string());
                    }
                }
            }
            // What students may not do on this graph. Each box says "Lock ..." in full,
            // since Tab goes from box to box and NVDA does not read the line above them.
            ui.label("What students may not do on this graph:");
            for l in crate::locks::ALL {
                let mut on = locks.has(l);
                if ui.checkbox(&mut on, l.label()).changed() {
                    *locks = if on { locks.with(l) } else { locks.without(l) };
                }
            }
            ui.checkbox(every, "Use these locks on every graph in this notebook");
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    turn.keep = false;
                }
            });
        });
        if save {
            turn.keep = false;
            self.begin_step();
            let order: Vec<String> = crate::graph::HIDEABLE.iter().map(|(k, _)| k.to_string()).filter(|k| hide.contains(k)).collect();
            let names: Vec<String> = crate::graph::HIDEABLE.iter().filter(|(k, _)| hide.iter().any(|h| h == k)).map(|(_, w)| w.to_string()).collect();
            let mut parts: Vec<String> = if *hide_formula { vec!["the formula".into()] } else { vec![] };
            parts.extend(names);
            let note = if parts.is_empty() { String::new() } else { format!("{} hidden.", parts.join(", ")) };
            if let Some((_, g)) = self.nb.graphs.iter_mut().find(|(k, _)| k == id) {
                g["student"] = serde_json::json!({"hideFormula": *hide_formula, "hide": order});
            }
            let lock_value = locks.to_value();
            for (k, g) in self.nb.graphs.iter_mut() {
                if (k == id || *every) && g.is_object() {
                    if !g.get("student").is_some_and(|s| s.is_object()) {
                        g["student"] = serde_json::json!({});
                    }
                    g["student"]["locks"] = lock_value.clone();
                }
            }
            let locked_words: Vec<&str> = locks.list().into_iter().map(|l| l.short()).collect();
            if let Some(b) = self.nb.doc.blocks.iter_mut().find(|b| b.attr("data-graph-id") == Some(id.as_str())) {
                b.attrs.retain(|(k, _)| k != "data-student-note");
                if !note.is_empty() {
                    b.attrs.push(("data-student-note".into(), note.clone()));
                }
            }
            self.nb.doc.revision += 1;
            let mut said = if note.is_empty() { "Students get the whole graph.".to_string() } else { format!("For students: {note}") };
            if !locked_words.is_empty() {
                said.push_str(&format!(" Locked{}: {}.", if *every { " on every graph" } else { "" }, locked_words.join(", ")));
            } else if *every {
                said.push_str(" No locks on any graph.");
            }
            self.say(said);
        }
    }
}
