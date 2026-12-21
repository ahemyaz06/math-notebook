//! The boxes that say something and have a button or two: a newer version, pictures that were not
//! read in time, and plain messages.
use super::*;

impl NotebookApp {
    pub(super) fn update_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Update { version, page, first } = d else { return };
        let ctx = turn.ctx;
        let words = Self::update_words(version);
        egui::Modal::new(egui::Id::unique("update")).show(ctx, |ui| {
            ui.heading("A newer version");
            // the words take the focus first, so NVDA reads them; Tab goes to the buttons
            let said = ui.add(egui::Label::new(words.as_str()).sense(egui::Sense::focusable_noninteractive()));
            let open = ui.button("Open the download page");
            let later = ui.button("Not now");
            if *first {
                said.request_focus();
                *first = false;
                self.say(words.clone());
            }
            if open.clicked() {
                turn.open_page = Some(page.clone());
                turn.keep = false;
            }
            if later.clicked() {
                turn.keep = false;
            }
        });
    }

    pub(super) fn paste_timed_out_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::PasteTimedOut { bytes, numbers, first } = d else { return };
        let ctx = turn.ctx;
        let words = "The pasted picture could not be read in time. Try again, with more time, or keep it as it is?";
        egui::Modal::new(egui::Id::unique("paste-timed-out")).show(ctx, |ui| {
            ui.heading("The picture was not read in time");
            let said = ui.add(egui::Label::new(words).sense(egui::Sense::focusable_noninteractive()));
            let again = ui.button("Try again");
            let as_is = ui.button("Keep it as it is");
            if *first {
                said.request_focus();
                *first = false;
                self.say(words);
            }
            if again.clicked() {
                turn.paste_again = Some(bytes.clone());
                turn.keep = false;
            }
            if as_is.clicked() {
                turn.paste_as_is = Some((bytes.clone(), numbers.clone()));
                turn.keep = false;
            }
        });
        // Escape: kept as it is, as for a PDF's picture
        if turn.escape && turn.keep {
            turn.paste_as_is = Some((bytes.clone(), numbers.clone()));
        }
    }

    pub(super) fn timed_out_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::TimedOut { id, name, items, first } = d else { return };
        let ctx = turn.ctx;
        let words = Self::timed_out_words(name, items);
        egui::Modal::new(egui::Id::unique("timed-out")).show(ctx, |ui| {
            ui.heading(if items.len() == 1 { "A picture was not read in time" } else { "Pictures were not read in time" });
            // the words take the focus first, so that NVDA reads which page and picture;
            // Tab goes on to the two buttons
            let said = ui.add(egui::Label::new(words.as_str()).sense(egui::Sense::focusable_noninteractive()));
            let again = ui.button("Try again");
            let as_is = ui.button(if items.len() == 1 { "Keep it as it is" } else { "Keep them as they are" });
            if *first {
                said.request_focus();
                *first = false;
                self.say(words.clone());
            }
            if again.clicked() {
                turn.retry = Some((id.clone(), name.clone(), items.clone()));
                turn.keep = false;
            }
            if as_is.clicked() {
                turn.keep = false;
            }
        });
    }

    pub(super) fn message_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::Message { title, text, first } = d else { return };
        let ctx = turn.ctx;
        egui::Modal::new(egui::Id::unique("message")).show(ctx, |ui| {
            ui.heading(title.as_str());
            ui.label(text.as_str());
            let r = ui.button("OK");
            if *first {
                r.request_focus();
                *first = false;
                let t = text.clone();
                self.say(t);
            }
            if r.clicked() {
                turn.keep = false;
            }
        });
    }
}
