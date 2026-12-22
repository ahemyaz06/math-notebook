//! Settings.
use super::*;

impl NotebookApp {
    pub(super) fn settings_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Settings { first } = d else { return };
        let ctx = turn.ctx;
        let mut changes = serde_json::Map::new();
        egui::Modal::new(egui::Id::unique("settings")).show(ctx, |ui| {
            ui.heading("Settings");
            // Four groups, each a group for screen readers too: NVDA says "Reading,
            // grouping" as Tab goes into it, as in a Windows dialog.
            let group = |ui: &mut egui::Ui, name: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                ui.add_space(6.0);
                ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::Group).accessibility_label(name), |ui| {
                    ui.label(egui::RichText::new(name).strong());
                    add(ui);
                });
            };
            let settings = &self.settings;
            let on = |name: &str, default: bool| setting_bool(settings, name, default);
            let mut focus_first = *first;
            group(ui, "Reading", &mut |ui| {
                let mut v = on("say_equations", true);
                let r = ui.checkbox(&mut v, "Say equations when the cursor reaches them");
                if focus_first {
                    r.request_focus();
                    focus_first = false;
                }
                if r.changed() {
                    changes.insert("say_equations".into(), v.into());
                }
                let mut v = settings.get("equation_speech").and_then(|v| v.as_str()) != Some("typed");
                if ui.checkbox(&mut v, "Equations in MathCAT's words (off: as typed)").changed() {
                    changes.insert("equation_speech".into(), if v { "maths" } else { "typed" }.into());
                }
                let mut v = on("uia_document", true);
                if ui.checkbox(&mut v, "NVDA reads equations inside the document, as in Word").changed() {
                    changes.insert("uia_document".into(), v.into());
                }
                let mut v = on("status_speaks", true);
                if ui.checkbox(&mut v, "The status line speaks its messages").changed() {
                    changes.insert("status_speaks".into(), v.into());
                }
            });
            group(ui, "Writing", &mut |ui| {
                let mut v = on("check_lines_as_typed", false);
                if ui.checkbox(&mut v, "Check each line as I type").changed() {
                    changes.insert("check_lines_as_typed".into(), v.into());
                }
                // (off unless chosen: it is the only time the program goes online)
                let mut v = on("check_updates", false);
                if ui.checkbox(&mut v, "Check for a newer version when Math Notebook starts").changed() {
                    changes.insert("check_updates".into(), v.into());
                }
            });
            let tectonic_missing = on("check_readings", true) && !*self.tectonic_found.get_or_insert_with(|| nb_core::text_reader::reading_check::find_tectonic().is_some());
            group(ui, "PDFs", &mut |ui| {
                let mut v = on("read_picture_graphs", true);
                if ui.checkbox(&mut v, "Read graphs in pictures").changed() {
                    changes.insert("read_picture_graphs".into(), v.into());
                }
                let mut v = on("check_readings", true);
                if ui.checkbox(&mut v, "Check each equation by typesetting it again").changed() {
                    changes.insert("check_readings".into(), v.into());
                }
                // the typeset check needs Tectonic, which is not part of Math Notebook
                if tectonic_missing {
                    ui.add(egui::Label::new(TECTONIC_MISSING).sense(egui::Sense::focusable_noninteractive()));
                }
            });
            group(ui, "Graph sound", &mut |ui| {
                let step = settings.get("step").and_then(|v| v.as_f64()).unwrap_or(0.5);
                ui.horizontal(|ui| {
                    ui.label("Step:");
                    for s in [0.1, 0.25, 0.5, 1.0] {
                        if ui.radio(step == s, graph::format_number(s)).clicked() {
                            changes.insert("step".into(), s.into());
                        }
                    }
                });
                let speed = settings.get("play_speed_ms").and_then(|v| v.as_u64()).unwrap_or(400);
                ui.horizontal(|ui| {
                    ui.label("Play speed:");
                    for (ms, name) in [(800, "slow"), (400, "normal"), (250, "fast"), (150, "fastest")] {
                        if ui.radio(speed == ms, name).clicked() {
                            changes.insert("play_speed_ms".into(), ms.into());
                        }
                    }
                });
                let mut v = on("slope_sound", false);
                if ui.checkbox(&mut v, "Slope sound").changed() {
                    changes.insert("slope_sound".into(), v.into());
                }
                let mut v = on("instant_steps", false);
                if ui.checkbox(&mut v, "Steps sound at once, with no slide").changed() {
                    changes.insert("instant_steps".into(), v.into());
                }
                let mut v = on("vertex_notes", false);
                if ui.checkbox(&mut v, "Notes in graphs of vertices and edges").changed() {
                    changes.insert("vertex_notes".into(), v.into());
                }
            });
            *first = focus_first;
            ui.add_space(6.0);
            if ui.button("Close").clicked() {
                turn.keep = false;
            }
        });
        if !changes.is_empty() {
            match nb_core::settings::save(&serde_json::Value::Object(changes)) {
                Ok(all) => {
                    self.settings = all;
                    self.engine.step_seconds = self.settings.get("play_speed_ms").and_then(|v| v.as_f64()).unwrap_or(400.0) / 1000.0;
                    self.say("Saved.");
                }
                Err(e) => self.say(e),
            }
        }
    }
}
