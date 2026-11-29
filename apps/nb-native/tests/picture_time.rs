//! Pictures of a PDF that run out of time (nb-core's picture time limit, made 1 ms here with
//! MATH_NOTEBOOK_PICTURE_LIMIT_MS): the message names the page and the picture, "Keep it as it
//! is" is not asked again, and "Try again" reads them with nb-core's longer limit and fills their
//! lines. Its own test file, so the tiny limit is in no other test's process. Headless; skipped
//! when the course PDF is not here.

use eframe::egui;
use nb_native::app::NotebookApp;

/// The course PDF (its folder is in local-paths.json; see nb_native::local_test_file).
fn pdf() -> Option<std::path::PathBuf> {
    nb_native::local_test_file("pdf_folder", "Section 2.5 - Continuity.pdf")
}

fn key(k: egui::Key) -> egui::Event {
    egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

struct Run {
    app: NotebookApp,
    ctx: egui::Context,
    data: std::path::PathBuf,
}

impl Run {
    fn new(name: &str) -> Run {
        let data = std::env::temp_dir().join(format!("nb-native-picture-time-{name}-{}", std::process::id()));
        unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
        let ctx = egui::Context::default();
        nb_native::app::set_fonts(&ctx);
        let mut app = NotebookApp::new(None);
        app.use_drafts_folder(data.join("recovery"));
        let mut run = Run { app, ctx, data };
        run.frame(vec![]);
        run
    }
    fn frame(&mut self, events: Vec<egui::Event>) {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))), events, ..Default::default() };
        let mut out = self.ctx.run_ui(input, |ui| self.app.frame(ui));
        out.textures_delta.clear();
    }
    /// Frames until `done`, or panics after `secs` seconds.
    fn until(&mut self, secs: u64, what: &str, done: impl Fn(&NotebookApp) -> bool) {
        let started = std::time::Instant::now();
        while !done(&self.app) {
            assert!(started.elapsed().as_secs() < secs, "{what}: not after {secs} s. Status: {}", self.app.status());
            std::thread::sleep(std::time::Duration::from_millis(200));
            self.frame(vec![]);
        }
    }
    fn import(&mut self) {
        self.app.import_pdf_path(&pdf().expect("checked at the start"));
        self.until(300, "the PDF read", |a| a.importing.is_none());
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

#[test]
fn pictures_not_read_in_time_are_asked_about_once() {
    if pdf().is_none() {
        eprintln!("skipped: the course PDF is not here");
        return;
    }
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    unsafe { std::env::set_var("MATH_NOTEBOOK_PICTURE_LIMIT_MS", "1") };

    // ---- Keep it as it is ----
    let mut run = Run::new("keep");
    run.import();
    run.until(120, "the message", |a| a.timed_out_asking().is_some());
    let items = run.app.timed_out_asking().unwrap();
    println!("asked about {items:?}: {}", run.app.status());
    assert!(!items.is_empty());
    let words = NotebookApp::timed_out_words("Section 2.5", &items);
    assert!(words.starts_with("In Section 2.5, ") && words.contains("could not be read in time") && words.contains(&format!("page {}, picture ", items[0].0)), "{words}");
    let html = run.app.nb.doc.to_html();
    assert!(html.contains("This picture could not be read in time."), "the line says so");
    // Escape keeps it as it is
    run.frame(vec![key(egui::Key::Escape)]);
    assert!(run.app.timed_out_asking().is_none());
    for _ in 0..12 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        run.frame(vec![]);
    }
    assert!(run.app.timed_out_asking().is_none(), "not asked again");
    assert!(run.app.nb.doc.to_html().contains("This picture could not be read in time."), "kept as it is");
    drop(run);

    // ---- Try again ----
    let mut run = Run::new("again");
    run.import();
    run.until(120, "the message", |a| a.timed_out_asking().is_some());
    let asked = run.app.timed_out_asking().unwrap().len();
    // the words have the focus; Tab goes to Try again, Enter presses it
    run.frame(vec![key(egui::Key::Tab)]);
    run.frame(vec![key(egui::Key::Enter)]);
    run.frame(vec![]);
    assert!(run.app.timed_out_asking().is_none(), "the message is closed");
    println!("{}", run.app.status());
    assert!(run.app.status().starts_with("Reading"), "{}", run.app.status());
    assert!(!run.app.nb.doc.to_html().contains("data-timed-out"), "the lines wait again");
    run.until(240, "the pictures read again", |a| !a.pictures_pending() && a.timed_out_asking().is_none());
    let html = run.app.nb.doc.to_html();
    assert!(!html.contains("could not be read in time") && !html.contains("data-figure="), "every picture read: {}", html.matches("could not be read in time").count());
    println!("{asked} pictures read on trying again");
}
