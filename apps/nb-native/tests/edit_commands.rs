//! Copy, cut, paste and undo: by their keys, and in graph mode and the student preview, where the
//! document behind must stay as it is. Headless and silent.

use eframe::egui;
use egui::{Event, Key};
use nb_native::app::NotebookApp;
use nb_native::doc::Document;
use nb_native::menus::Cmd;
use nb_native::notebook::Notebook;

/// The tests' clipboard is one for the whole program: the tests that use it take turns.
static CLIPBOARD: std::sync::Mutex<()> = std::sync::Mutex::new(());
const ESCAPE_FIRST: &str = "That is for the document. Press Escape to go back to it first.";

fn data() -> std::path::PathBuf {
    let data = std::env::temp_dir().join(format!("nb-native-edit-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    data
}

fn start(html: &str) -> (NotebookApp, egui::Context) {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", data()) };
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(data().join("drafts"));
    app.nb.doc = Document::from_html(html);
    frame(&mut app, &ctx, vec![]);
    (app, ctx)
}

fn frame(app: &mut NotebookApp, ctx: &egui::Context, events: Vec<Event>) {
    for events in [events, vec![]] {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        ctx.run_ui(input, |ui| app.frame(ui)).textures_delta.clear();
    }
}

/// A key pressed and let go.
fn press(app: &mut NotebookApp, ctx: &egui::Context, key: Key, shift: bool, ctrl: bool) {
    let modifiers = egui::Modifiers { shift, ctrl, command: ctrl, ..Default::default() };
    let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
    frame(app, ctx, vec![event(true)]);
    frame(app, ctx, vec![event(false)]);
}

fn select_line(app: &mut NotebookApp, ctx: &egui::Context, line: usize) {
    let (start, _) = app.nb.doc.line_range(line);
    app.place_caret(start);
    frame(app, ctx, vec![]);
    press(app, ctx, Key::End, true, false);
}

/// Left to itself, the window's library keeps Ctrl+C, X and V (it sends "copy", "cut" and "paste"
/// of its own instead, and nothing at all when it cannot read what is on the clipboard).
#[test]
fn the_window_passes_the_clipboard_keys_on() {
    assert!(!nb_native::app::window_options().clipboard_shortcuts);
}

/// Copy, cut, paste: the key, with Shift, with Ctrl.
const CLIPBOARD_KEYS: [[(Key, bool, bool); 3]; 2] = [
    [(Key::C, false, true), (Key::X, false, true), (Key::V, false, true)],
    [(Key::Insert, false, true), (Key::Delete, true, false), (Key::Insert, true, false)],
];

#[test]
fn copy_cut_and_paste_by_their_keys() {
    let _turn = CLIPBOARD.lock();
    for [copy, cut, paste] in CLIPBOARD_KEYS {
        *nb_native::outside::COPIED.lock().unwrap() = None;
        let (mut app, ctx) = start(r#"<p>Area <span class="eq" contenteditable="false" data-latex="\pi r^{2}"></span></p><p>next</p>"#);
        let line = app.nb.doc.line_text(0);
        select_line(&mut app, &ctx, 0);
        press(&mut app, &ctx, copy.0, copy.1, copy.2);
        press(&mut app, &ctx, Key::End, false, false);
        press(&mut app, &ctx, paste.0, paste.1, paste.2);
        assert_eq!(app.nb.doc.line_text(0), format!("{line}{line}"));
        assert_eq!(app.nb.doc.to_html().matches("data-latex").count(), 2, "{}", app.nb.doc.to_html());
        select_line(&mut app, &ctx, 0);
        press(&mut app, &ctx, cut.0, cut.1, cut.2);
        assert_eq!(app.nb.doc.text, "\nnext");
        press(&mut app, &ctx, paste.0, paste.1, paste.2);
        assert_eq!(app.nb.doc.line_text(0), format!("{line}{line}"));
    }
}

/// In a box the same keys are its text field's.
#[test]
fn copy_cut_and_paste_in_a_box() {
    let _turn = CLIPBOARD.lock();
    for [_, cut, paste] in CLIPBOARD_KEYS {
        let (mut app, ctx) = start("<p>alpha</p><p>beta</p><p>gamma</p>");
        nb_native::clipboard::write("", "beta");
        press(&mut app, &ctx, Key::F, false, true);
        press(&mut app, &ctx, paste.0, paste.1, paste.2);
        press(&mut app, &ctx, Key::Enter, false, false);
        assert_eq!((app.selected_range().1, app.nb.doc.text.as_str()), (10, "alpha\nbeta\ngamma"), "{}", app.status());
        // cut out of the field, and something else typed: the document is as it was
        press(&mut app, &ctx, Key::F, false, true);
        press(&mut app, &ctx, Key::A, false, true);
        press(&mut app, &ctx, cut.0, cut.1, cut.2);
        frame(&mut app, &ctx, vec![Event::Text("gam".into())]);
        press(&mut app, &ctx, Key::Enter, false, false);
        assert_eq!((app.selected_range().1, app.nb.doc.text.as_str()), (14, "alpha\nbeta\ngamma"), "{}", app.status());
    }
}

#[test]
fn with_nothing_on_the_clipboard_the_selection_stays() {
    let _turn = CLIPBOARD.lock();
    let (mut app, ctx) = start("<p>alpha</p><p>beta</p>");
    for plain in [false, true] {
        *nb_native::outside::COPIED.lock().unwrap() = None;
        select_line(&mut app, &ctx, 0);
        press(&mut app, &ctx, Key::V, plain, true);
        assert_eq!(app.nb.doc.text, "alpha\nbeta");
        assert_eq!(app.status(), "Nothing to paste.");
    }
}

/// In graph mode the document is not on the screen: nothing changes it or moves in it.
#[test]
fn in_graph_mode_the_document_behind_stays_as_it_is() {
    let _turn = CLIPBOARD.lock();
    let equation = r#"<span class="eq" contenteditable="false" data-latex="y = x^{2} - 4" data-display="true"></span>"#;
    let (mut app, ctx) = start(&format!(r#"<p>Before</p><p class="eq-line" data-warning="look again">{equation}</p><h2>Aftre</h2>"#));
    app.nb.teacher = true;
    let (start, _) = app.nb.doc.line_range(1);
    app.place_caret(start);
    frame(&mut app, &ctx, vec![]);
    press(&mut app, &ctx, Key::G, false, true);
    assert!(app.graph_mode().is_some(), "{}", app.status());
    nb_native::clipboard::write("<p>pasted</p>", "pasted");
    let (before, caret) = (app.nb.doc.to_html(), app.selected_range());
    use Cmd::*;
    for cmd in [
        Undo, Redo, Cut, Copy, Paste, PastePlain, SelectAll, Find, FindNext, FindPrevious, Replace, NextHeading, PreviousHeading, HeadingList, NextNote,
        PreviousNote, ClearNote, Spelling, NextMisspelling, ExploreGraph, HideLine, HideWords, AnswerBox, StudentPreview,
    ] {
        app.run(cmd, &ctx);
        assert_eq!(app.status(), ESCAPE_FIRST, "{cmd:?}");
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.nb.doc.to_html(), before, "{cmd:?}");
        assert_eq!(app.selected_range(), caret, "{cmd:?}");
        assert!(app.graph_mode().is_some());
    }
    for (key, shift, ctrl) in CLIPBOARD_KEYS.into_iter().flatten() {
        press(&mut app, &ctx, key, shift, ctrl);
        assert_eq!(app.nb.doc.to_html(), before);
    }
    // while drawing, Undo in the Edit menu is the drawing's, as Ctrl+Z is
    press(&mut app, &ctx, Key::D, false, true);
    let empty = app.nb.graphs.clone();
    press(&mut app, &ctx, Key::Enter, false, false);
    assert_ne!(app.nb.graphs, empty, "{}", app.status());
    let drawn = app.nb.graphs.clone();
    app.run(Undo, &ctx);
    assert_eq!(app.nb.graphs, empty, "{}", app.status());
    app.run(Redo, &ctx);
    assert_eq!(app.nb.graphs, drawn, "{}", app.status());
}

/// Whatever is tried in the student preview, the teacher's own document and its undo steps are
/// afterwards as they were.
#[test]
fn nothing_tried_in_the_student_preview_reaches_the_document() {
    let _turn = CLIPBOARD.lock();
    let equation = r#"<span class="eq" contenteditable="false" data-latex="y = x^{2} - 4" data-display="true"></span>"#;
    let (mut app, ctx) = start(&format!(
        r#"<p>Question</p><p class="eq-line">{equation}</p><p data-warning="look again">Your answre:</p><p data-teacher="only">It is 4.</p>"#
    ));
    app.nb.teacher = true;
    let (start, _) = app.nb.doc.line_range(1);
    app.place_caret(start);
    frame(&mut app, &ctx, vec![]);
    press(&mut app, &ctx, Key::G, false, true);
    press(&mut app, &ctx, Key::Escape, false, false);
    app.place_caret(0);
    frame(&mut app, &ctx, vec![]);
    let first = app.nb.doc.to_html();
    app.run(Cmd::Heading2, &ctx); // (a step of the teacher's own)
    let own = app.nb.doc.to_html();
    assert_ne!(own, first);
    use Cmd::*;
    for cmd in [Cut, Paste, PastePlain, ClearNote, GraphWords, GraphWordsAll, Replace, Spelling, NextMisspelling, Interval, ConvertMath, GraphLineNumbers, ExploreGraph] {
        for line in 0..4 {
            nb_native::clipboard::write("<p>pasted</p>", "pasted");
            app.run(StudentPreview, &ctx);
            let preview = app.nb.doc.to_html();
            if line < app.nb.doc.blocks.len() {
                select_line(&mut app, &ctx, line);
            }
            app.run(cmd, &ctx);
            if matches!(cmd, Cut | Paste | PastePlain | ClearNote | Replace) {
                assert_eq!(app.status(), nb_native::doc::READ_ONLY, "{cmd:?} on line {line}");
                frame(&mut app, &ctx, vec![]);
                assert_eq!(app.nb.doc.to_html(), preview, "{cmd:?} on line {line}");
            }
            frame(&mut app, &ctx, vec![]);
            for _ in 0..3 {
                press(&mut app, &ctx, Key::Enter, false, false); // (whatever a box offers)
            }
            for _ in 0..2 {
                press(&mut app, &ctx, Key::Escape, false, false);
            }
            app.run(StudentPreview, &ctx);
            assert_eq!(app.nb.doc.to_html(), own, "{cmd:?} on line {line}");
            app.run(Undo, &ctx);
            assert_eq!(app.nb.doc.to_html(), first, "{cmd:?} on line {line}: what Undo gives");
            app.run(Redo, &ctx);
            assert_eq!(app.nb.doc.to_html(), own, "{cmd:?} on line {line}: the undo steps");
        }
    }
}

/// Another notebook opened (or a new one made) from the student preview: the preview is over.
#[test]
fn a_notebook_opened_from_the_preview_is_saved_as_itself() {
    let (mut app, ctx) = start("<p>First notebook</p><p>its answer</p>");
    let file = |name: &str, html: &str| {
        let path = data().join(name);
        let mut nb = Notebook::new();
        nb.doc = Document::from_html(html);
        std::fs::write(&path, nb.to_json()).unwrap();
        path
    };
    let (first, second) = (file("first.mathnb", "<p>First notebook</p><p>its answer</p>"), file("second.mathnb", "<p>Second notebook</p>"));
    app.open_path(first.clone());
    app.run(Cmd::TeacherMode, &ctx);
    app.run(Cmd::StudentPreview, &ctx);
    app.open_path(second.clone());
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("My ".into())]);
    app.run(Cmd::Save, &ctx);
    let saved = |p: &std::path::Path| Notebook::from_json(&std::fs::read_to_string(p).unwrap()).unwrap().doc.text;
    assert_eq!(saved(&second), "My Second notebook", "{}", app.status());
    assert_eq!(saved(&first), "First notebook\nits answer");
    app.run(Cmd::StudentPreview, &ctx);
    app.run(Cmd::New, &ctx);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![Event::Text("New".into())]);
    app.run(Cmd::StudentPreview, &ctx);
    assert_eq!(app.nb.doc.text, "New", "{}", app.status());
}

/// Starts reading a PDF into the notebook, and gives a check for whether all of it is read.
fn import(app: &mut NotebookApp) -> impl Fn() -> bool + use<> {
    let pdf = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/nb-core/tests/lesson_graphs/pdfs/limits.pdf");
    app.import_pdf_path(&pdf);
    assert!(app.importing.is_some(), "{}", app.status());
    let meta = nb_core::store::add_document(&std::fs::read(&pdf).unwrap(), "limits.pdf").unwrap();
    let (id, pages) = (meta["id"].as_str().unwrap().to_string(), meta["pages"].as_u64().unwrap() as usize);
    move || (1..=pages).all(|p| nb_core::pipeline::load_page(&id, p).is_some())
}

fn frames_until(app: &mut NotebookApp, ctx: &egui::Context, done: impl Fn(&NotebookApp) -> bool) {
    let started = std::time::Instant::now();
    while !done(app) {
        assert!(started.elapsed().as_secs() < 120, "{}", app.status());
        std::thread::sleep(std::time::Duration::from_millis(100));
        frame(app, ctx, vec![]);
    }
}

/// Pages of a PDF that are read while the student preview is on wait for its end: put into the
/// preview, they would be thrown away with it.
#[test]
fn pages_read_during_the_preview_are_in_the_document_afterwards() {
    let (mut app, ctx) = start("<p>Mine</p>");
    app.nb.teacher = true;
    let read = import(&mut app);
    app.run(Cmd::StudentPreview, &ctx);
    frames_until(&mut app, &ctx, |_| read());
    std::thread::sleep(std::time::Duration::from_millis(500));
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![]);
    }
    assert_eq!(app.nb.doc.text, "Mine", "the preview");
    assert!(app.nb.doc.read_only);
    for cmd in [Cmd::ImportPdf, Cmd::ImportTex, Cmd::ImportAny, Cmd::GraphFromClipboard, Cmd::SearchPdfs, Cmd::DrawGraph] {
        app.run(cmd, &ctx);
        assert_eq!(app.status(), nb_native::doc::READ_ONLY, "{cmd:?}");
    }
    app.run(Cmd::StudentPreview, &ctx);
    frames_until(&mut app, &ctx, |a| a.importing.is_none());
    assert!(app.nb.doc.text.starts_with("Mine\n") && app.nb.doc.blocks.len() > 5, "{}", app.nb.doc.text);
}

/// Pages go into the notebook they were asked for, not into the one opened next.
#[test]
fn pages_do_not_go_into_another_notebook() {
    let (mut app, ctx) = start("<p>Mine</p>");
    let read = import(&mut app);
    app.nb.doc = Document::from_html("<p>Mine</p>");
    app.nb.doc.revision = 0;
    app.run(Cmd::New, &ctx);
    frames_until(&mut app, &ctx, |_| read());
    std::thread::sleep(std::time::Duration::from_millis(500));
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![]);
    }
    assert_eq!(app.nb.doc.text, "", "{}", app.status());
}

/// Left to itself, the window's library takes the focus away on Escape, and what is typed after it
/// goes nowhere.
#[test]
fn escape_in_the_document_leaves_you_there() {
    let (mut app, ctx) = start("<p>one</p><p>two</p>");
    press(&mut app, &ctx, Key::End, false, true);
    press(&mut app, &ctx, Key::Escape, false, false);
    frame(&mut app, &ctx, vec![Event::Text("z".into())]);
    press(&mut app, &ctx, Key::Escape, false, false);
    press(&mut app, &ctx, Key::ArrowUp, false, false);
    press(&mut app, &ctx, Key::Home, false, false);
    frame(&mut app, &ctx, vec![Event::Text("a".into())]);
    assert_eq!(app.nb.doc.text, "aone\ntwoz");
}
