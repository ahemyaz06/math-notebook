//! Help > Check for updates.
use super::*;

impl NotebookApp {
    /// Help > Check for updates (`asked`), or the check at start: asks GitHub on a thread of its
    /// own (crate::update), so the window never waits for the network.
    pub(super) fn start_update_check(&mut self, asked: bool, ctx: &egui::Context) {
        if self.update_check.is_some() {
            if asked {
                self.say("Already checking for a newer version.");
            }
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::update::check(env!("CARGO_PKG_VERSION")));
            ctx.request_repaint(); // the window looks for the outcome at its next frame
        });
        self.update_check = Some((asked, rx));
        if asked {
            self.say("Checking for a newer version.");
        }
    }

    /// The outcome of a check for a newer version, once it has arrived. A newer version is
    /// always told; that there is none, or that GitHub could not be asked, only when the user
    /// asked (a check at start stays quiet then, so starting the program is never noisy).
    pub(super) fn poll_update(&mut self, ctx: &egui::Context) {
        let Some((asked, rx)) = &self.update_check else { return };
        let asked = *asked;
        let outcome = match rx.try_recv() {
            Ok(o) => o,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(250));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => crate::update::Outcome::Failed("The check stopped.".into()),
        };
        self.update_check = None;
        let message = |text: String| Dialog::Message { title: "Check for updates".into(), text, first: true };
        match outcome {
            crate::update::Outcome::Newer(r) if self.dialog.is_none() || asked => {
                self.dialog = Some(Dialog::Update { version: r.version, page: r.page, first: true });
            }
            crate::update::Outcome::Newer(_) => {} // a dialog is open at start: not now
            crate::update::Outcome::Newest if asked => {
                self.dialog = Some(message(format!("You have the newest version, {}.", env!("CARGO_PKG_VERSION"))));
            }
            crate::update::Outcome::Failed(why) if asked => {
                self.dialog = Some(message(format!("Could not check for a newer version. {why}")));
            }
            _ => {}
        }
    }

    /// What the newer-version box says.
    pub(super) fn update_words(version: &str) -> String {
        format!(
            "Math Notebook {version} is available. You have {}. Open its download page in your browser? To update, download the zip, extract it into a new folder, and copy your data folder into it if you made one.",
            env!("CARGO_PKG_VERSION")
        )
    }

    /// Opens a web page in the user's browser.
    pub(super) fn open_web_page(url: &str) {
        crate::outside::shell("open", url, true);
    }

    /// For tests: a check for a newer version is on its way.
    pub fn update_checking(&self) -> bool {
        self.update_check.is_some()
    }
}
