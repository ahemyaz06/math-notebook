//! Eight lesson PDFs with known graphs (crates/nb-core/tests/lesson_graphs) imported as a person
//! would: the questions stay whole, a graph that is only partly read says so in the line that is
//! read out, and graph mode works on each graph. Headless and silent. The PDFs are our own, so
//! this runs on every computer.
use eframe::egui;
use egui::Key;
use nb_native::app::NotebookApp;
use nb_native::notebook::Notebook;

fn frame(app: &mut NotebookApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0));
    ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| app.frame(ui)).textures_delta.clear();
}
fn press(app: &mut NotebookApp, ctx: &egui::Context, key: Key, shift: bool) {
    let modifiers = egui::Modifiers { shift, ..Default::default() };
    let mut events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
    if key.name().len() == 1 {
        events.push(egui::Event::Text(if shift { key.name().into() } else { key.name().to_lowercase() }));
    }
    frame(app, ctx, events);
}

/// Graphs without a function of x: the empty grid.
const CLOSED: usize = 1;

#[test]
fn lessons_come_in_with_their_questions_and_graphs() {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-lessons-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let ctx = egui::Context::default();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    frame(&mut app, &ctx, vec![]);
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/nb-core/tests/lesson_graphs/pdfs");
    for name in ["limits", "asymptotes", "derivatives", "areas", "implicit", "styles", "by-hand", "grids"] {
        app.import_pdf_path(&folder.join(format!("{name}.pdf")));
        let started = std::time::Instant::now();
        while app.importing.is_some() {
            assert!(started.elapsed().as_secs() < 240, "{name}: still reading after four minutes");
            std::thread::sleep(std::time::Duration::from_millis(100));
            frame(&mut app, &ctx, vec![]);
        }
        assert!(app.status().contains("is converted."), "{name}: {}", app.status());
    }
    let html = app.nb.doc.to_html();

    // the graph under a question took the lower half of the question with it
    let limits: Vec<String> = app.nb.doc.equations().filter_map(|(_, a)| match &a.kind { nb_native::doc::AtomKind::Equation { latex, .. } => Some(latex.clone()), _ => None }).map(|l| l.replace(' ', "")).filter(|l| l.contains("\\lim")).collect();
    assert!(limits.iter().any(|l| l.contains("1^{-}")) && limits.iter().any(|l| l.contains("1^{+}")), "{limits:#?}");

    let lines: Vec<usize> = (0..app.nb.doc.blocks.len()).filter(|&l| app.nb.doc.blocks[l].attr("data-graph-id").is_some()).collect();
    assert_eq!(lines.len(), 48, "{html}");
    let mut partly = 0;
    for &l in &lines {
        let id = app.nb.doc.blocks[l].attr("data-graph-id").unwrap().to_string();
        let g = app.nb.graphs.iter().find(|(k, _)| *k == id).unwrap().1.clone();
        let missing = g.get("left_out").and_then(|v| v.as_array()).map_or(0, Vec::len);
        let text = app.nb.doc.line_text(l);
        // only the first sentence is shown, and it says it
        assert_eq!(text.contains("not read"), missing > 0, "{text}");
        assert!(!text.contains("Not read:"), "{text}");
        partly += (missing > 0) as usize;
    }
    assert_eq!(partly, 8);

    // F4 gives the rest; every graph with a function opens, and its keys answer
    let mut closed = vec![];
    let mut names: Vec<Vec<String>> = vec![];
    for &l in &lines {
        let start = app.nb.doc.line_starts()[l];
        app.place_caret(start);
        frame(&mut app, &ctx, vec![]);
        let shown = app.nb.doc.line_text(l);
        press(&mut app, &ctx, Key::F4, false);
        let whole = app.nb.doc.line_text(l);
        assert!(whole.len() > shown.len(), "{shown}");
        assert_eq!(whole.contains("Not read:"), shown.contains("not read"), "{whole}");
        press(&mut app, &ctx, Key::F4, false);
        assert_eq!(app.nb.doc.line_text(l), shown);
        app.place_caret(app.nb.doc.line_starts()[l]);
        press(&mut app, &ctx, Key::Enter, false);
        if app.graph_mode().is_none() {
            // dots alone, an empty grid, a circle: no function to step along, and it says so
            assert!(app.status().contains("no function this version can explore"), "{shown}: {}", app.status());
            closed.push(whole);
            names.push(vec![]);
            continue;
        }
        names.push(app.graph_mode().unwrap().functions.iter().map(|f| f.label.clone()).collect());
        for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft, Key::Period, Key::Comma, Key::L, Key::I, Key::N, Key::End, Key::ArrowRight, Key::Home, Key::ArrowDown, Key::S] {
            press(&mut app, &ctx, key, false);
        }
        press(&mut app, &ctx, Key::Escape, false);
        assert!(app.graph_mode().is_none());
        assert_eq!(app.nb.doc.line_text(l), shown);
    }

    // black and gray lines are there to step along: the steps of the floor function are one
    // function, an asymptote is called by its height
    assert_eq!(names[1], ["the function"]);
    assert_eq!(names[5], ["function 1", "dashed line y = 2"]);
    assert_eq!(names[6], ["function 1", "dashed line y = 1"]);
    assert_eq!(names[7], ["function 1", "line y = 2", "line y = minus 2"]);
    assert_eq!(closed.len(), CLOSED, "{closed:#?}");

    // saved and opened again, nothing of it is lost, and the words are not written differently
    let again = Notebook::from_json(&app.nb.to_json()).unwrap();
    for (id, g) in &app.nb.graphs {
        let h = &again.graphs.iter().find(|(k, _)| k == id).unwrap().1;
        assert_eq!(g, h);
        assert_eq!(nb_maths::graph::retold(h, nb_core::vector_graph::describe), None, "{}", g["summary"]);
    }
    let _ = std::fs::remove_dir_all(&data);
}
