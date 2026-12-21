//! Help > User guide, and the sound guide.
use super::*;

impl NotebookApp {
    /// The guide (README.md) or the changelog, at a heading (its id) or at the top.
    pub fn open_guide(&mut self, file: &str, hash: Option<&str>) {
        let lines = crate::guide::page(file);
        let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
        let at = hash.and_then(|h| lines.iter().position(|l| l.heading.as_ref().is_some_and(|(_, id)| id == h))).unwrap_or(0);
        let title = lines.iter().find(|l| l.heading.as_ref().is_some_and(|h| h.0 == 1)).map(|l| l.text.clone()).unwrap_or_else(|| "User guide".into());
        let here = lines.get(at).map(|l| Self::guide_line_words(l)).unwrap_or_default();
        self.say(format!(
            "{title}. H and Shift+H go from heading to heading, Enter on a line with a link follows it, Escape closes. {here}"
        ));
        self.dialog = Some(Dialog::Guide { file: file.into(), lines, text, jump: Some(at), first: true });
    }

    pub(super) fn guide_line_words(l: &crate::guide::Line) -> String {
        match &l.heading {
            Some((level, _)) => format!("Heading level {level}, {}", l.text),
            None if l.links.is_empty() => l.text.clone(),
            None => format!("{} (link: Enter follows it)", l.text),
        }
    }

    /// A link in the guide: a heading here, the changelog or the guide, or a web page.
    pub(super) fn follow_guide_link(&mut self, file: &str, href: &str) -> Option<usize> {
        if href.to_lowercase().starts_with("https://") {
            crate::outside::shell("open", href, true);
            self.say(format!("Opened {href} in your web browser."));
            return None;
        }
        let (target, hash) = match href.split_once('#') {
            Some((f, h)) => (f, Some(h)),
            None => (href, None),
        };
        let name = target.rsplit('/').next().unwrap_or("");
        if target.is_empty() {
            return hash.map(String::from).and_then(|h| match &self.dialog {
                Some(Dialog::Guide { lines, .. }) => lines.iter().position(|l| l.heading.as_ref().is_some_and(|(_, id)| *id == h)),
                _ => None,
            });
        }
        if ["README.md", "CHANGELOG.md"].contains(&name) {
            let _ = file;
            self.open_guide(name, hash);
        }
        None
    }

    pub(super) fn open_sound_guide(&mut self) {
        self.say("Sound guide. The lessons teach the sounds one at a time; then every sound of graph mode, each with a Play button; then Test yourself plays mystery sounds. Escape closes.");
        self.dialog = Some(Dialog::SoundGuide { lesson: 0, lesson_on: false, answer: None, heard: None, played: false, result: String::new(), quiz: None, quiz_result: String::new(), first: true });
    }

    /// Plays a sound guide script (on the guide's own window of minus 4 to 4 and minus 6 to 6).
    pub(super) fn play_script(&mut self, script: crate::soundguide::Script) {
        let saved = match self.guide_sound.take() {
            Some((_, _, _, saved)) => saved,
            None => (self.engine.x_range, self.engine.y_range),
        };
        self.engine.stop();
        let (x, y) = crate::soundguide::WINDOW;
        self.engine.set_window(x, y);
        self.guide_sound = Some((Instant::now(), script, 0, saved));
    }

    /// Each frame: the script's events whose time has come.
    pub(super) fn tick_guide_sound(&mut self, ctx: &egui::Context) {
        let Some((start, script, next, saved)) = self.guide_sound.as_mut() else { return };
        let ms = start.elapsed().as_millis() as u64;
        while *next < script.len() && script[*next].0 <= ms {
            crate::soundguide::play(&script[*next].1, &mut self.engine, 0.35);
            *next += 1;
        }
        if *next >= script.len() {
            let (x, y) = *saved;
            self.engine.x_range = x;
            self.engine.y_range = y;
            self.guide_sound = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(15));
        }
    }
}
