//! Help > Check for updates and the check at start, with GitHub's answer given from a file
//! (MATH_NOTEBOOK_UPDATE_FILE), so no test goes online. Headless and silent.

use eframe::egui;
use nb_native::app::NotebookApp;
use nb_native::menus::Cmd;
use std::sync::Mutex;

// the environment is the whole program's: one test at a time
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn frame(app: &mut NotebookApp, ctx: &egui::Context) {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| app.frame(ui));
    out.textures_delta.clear();
}

/// A program with a data folder of its own and GitHub's answer from `answer` (None: no answer).
fn setup(name: &str, answer: Option<&str>, check_at_start: bool) -> (NotebookApp, egui::Context) {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let dir = std::env::temp_dir().join(format!("nb-native-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", dir.join("data")) };
    let file = dir.join("releases.json");
    if let Some(a) = answer {
        std::fs::write(&file, a).unwrap();
    }
    unsafe { std::env::set_var("MATH_NOTEBOOK_UPDATE_FILE", &file) };
    if check_at_start {
        nb_core::settings::save(&serde_json::json!({"check_updates": true})).unwrap();
    }
    let ctx = egui::Context::default();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(dir.join("drafts"));
    (app, ctx)
}

/// Frames until the check's outcome has arrived (5 seconds at most).
fn settle(app: &mut NotebookApp, ctx: &egui::Context) {
    let start = std::time::Instant::now();
    for _ in 0..3 {
        frame(app, ctx);
    }
    while app.update_checking() {
        assert!(start.elapsed().as_secs() < 5, "the check did not finish");
        std::thread::sleep(std::time::Duration::from_millis(20));
        frame(app, ctx);
    }
    frame(app, ctx);
}

const ANSWER: &str = r#"[
  {"tag_name": "v0.10.0", "draft": true, "html_url": "https://github.com/ahemyaz06/math-notebook/releases/tag/v0.10.0"},
  {"tag_name": "v0.9.99", "draft": false, "prerelease": true, "html_url": "https://github.com/ahemyaz06/math-notebook/releases/tag/v0.9.99"},
  {"tag_name": "v0.9.1", "draft": false, "html_url": "https://github.com/ahemyaz06/math-notebook/releases/tag/v0.9.1"},
  {"tag_name": "v0.8.2.2", "draft": false, "html_url": "https://github.com/ahemyaz06/math-notebook/releases/tag/v0.8.2.2"}
]"#;

#[test]
fn a_newer_version_is_told_with_its_download_page() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (mut app, ctx) = setup("newer", Some(ANSWER), false);
    frame(&mut app, &ctx);
    app.run(Cmd::CheckUpdates, &ctx);
    assert_eq!(app.status(), "Checking for a newer version.");
    settle(&mut app, &ctx);
    // the draft (0.10.0) is left out; the pre-release 0.9.99 counts
    let words = app.dialog_words().expect("a box says it");
    assert!(words.starts_with(&format!("Math Notebook 0.9.99 is available. You have {}.", env!("CARGO_PKG_VERSION"))), "{words}");
    assert!(words.contains("extract it into a new folder"), "{words}");
}

#[test]
fn the_newest_version_says_so_when_asked() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let only_older = r#"[{"tag_name": "v0.9.1", "draft": false, "html_url": "https://github.com/x/y"}, {"tag_name": "v0.9.0", "draft": false}]"#;
    let (mut app, ctx) = setup("newest", Some(only_older), false);
    frame(&mut app, &ctx);
    app.run(Cmd::CheckUpdates, &ctx);
    settle(&mut app, &ctx);
    assert_eq!(app.dialog_words().as_deref(), Some(format!("You have the newest version, {}.", env!("CARGO_PKG_VERSION")).as_str()));
}

#[test]
fn no_answer_says_why_when_asked() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let (mut app, ctx) = setup("failed", None, false);
    frame(&mut app, &ctx);
    app.run(Cmd::CheckUpdates, &ctx);
    settle(&mut app, &ctx);
    let words = app.dialog_words().expect("a box says why");
    assert!(words.starts_with("Could not check for a newer version."), "{words}");
}

#[test]
fn at_start_only_when_turned_on_and_only_a_newer_version_is_told() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // off (as at first): no check at all
    let (mut app, ctx) = setup("start-off", Some(ANSWER), false);
    settle(&mut app, &ctx);
    assert_eq!(app.dialog_words(), None);
    // on, and a newer version is out: told
    let (mut app, ctx) = setup("start-newer", Some(ANSWER), true);
    settle(&mut app, &ctx);
    assert!(app.dialog_words().is_some_and(|w| w.starts_with("Math Notebook 0.9.99 is available.")), "{:?}", app.dialog_words());
    // on, but nothing newer, or no answer: nothing is said at start
    let (mut app, ctx) = setup("start-newest", Some(r#"[{"tag_name": "v0.9.1", "draft": false}]"#), true);
    settle(&mut app, &ctx);
    assert_eq!(app.dialog_words(), None);
    let (mut app, ctx) = setup("start-failed", None, true);
    settle(&mut app, &ctx);
    assert_eq!(app.dialog_words(), None);
}

/// Asks the real GitHub (goes online): run it by name with --ignored.
#[test]
#[ignore]
fn asks_github_for_real() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { std::env::remove_var("MATH_NOTEBOOK_UPDATE_FILE") };
    let started = std::time::Instant::now();
    let outcome = nb_native::update::check("0.0.1");
    println!("{outcome:?} in {} ms", started.elapsed().as_millis());
    match outcome {
        nb_native::update::Outcome::Newer(r) => assert!(!nb_native::update::is_newer("0.9.0", &r.version) && r.page.starts_with("https://github.com/"), "{r:?}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(nb_native::update::check("999.0"), nb_native::update::Outcome::Newest);
}
