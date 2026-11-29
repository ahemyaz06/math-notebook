//! How long a frame takes while the caret moves down an imported PDF (NVDA reads the line where
//! the caret is a moment after the key: a slow frame made it read the line before). Uses
//! MATH_NOTEBOOK_FRAME_PDF (a PDF path); skipped without it. Prints the times; fails if a frame
//! with a key takes longer than 50 ms in an optimized build (it took 230 to 400 ms with the
//! Exam 2 Review before equations' MathML and typed forms were remembered; now about 1 ms).
use eframe::egui;
use nb_native::app::NotebookApp;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[test]
fn moving_down_an_imported_pdf_is_quick() {
    let Some(pdf) = std::env::var_os("MATH_NOTEBOOK_FRAME_PDF").map(PathBuf::from) else {
        eprintln!("skipped: no MATH_NOTEBOOK_FRAME_PDF");
        return;
    };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    unsafe {
        std::env::set_var("MATH_NOTEBOOK_TEST", "1");
        std::env::set_var("MATH_NOTEBOOK_DATA", std::env::temp_dir().join(format!("nb-frame-time-{}", std::process::id())));
        let runtime = root.join("runtime");
        std::env::set_var("MATH_NOTEBOOK_PDFIUM", runtime.join("pdfium.dll"));
        std::env::set_var("MATH_NOTEBOOK_ONNXRUNTIME", runtime.join("onnxruntime.dll"));
        std::env::set_var("MATH_NOTEBOOK_GRAPH_MODELS", runtime.join("graph_reader"));
    }
    let ctx = egui::Context::default();
    if std::env::var("MATH_NOTEBOOK_FRAME_NO_ACCESSKIT").unwrap_or_default().is_empty() {
        ctx.enable_accesskit();
    }
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    // the author's settings (try-version-b/data/settings.json): every line checked on arrival,
    // the status line speaking
    for (k, v) in [("check_lines_as_typed", true), ("status_speaks", true), ("say_equations", true)] {
        app.set_setting_here(k, serde_json::Value::Bool(v));
    }
    let mut frame = |app: &mut NotebookApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))),
            events,
            ..Default::default()
        };
        let t = Instant::now();
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
        t.elapsed()
    };
    frame(&mut app, vec![]);
    app.import_pdf_path(&pdf);
    let start = Instant::now();
    while !app.status().contains("is converted") {
        assert!(start.elapsed() < Duration::from_secs(300), "the PDF was not converted: {}", app.status());
        frame(&mut app, vec![]);
        std::thread::sleep(Duration::from_millis(100));
    }
    let equations = app.nb.doc.atoms.iter().filter(|a| matches!(a.kind, nb_native::doc::AtomKind::Equation { .. })).count();
    eprintln!("{} lines, {equations} equations", app.nb.doc.blocks.len());
    assert!(equations > 20, "the PDF's equations are in the document");
    app.place_caret(0);
    for _ in 0..5 {
        frame(&mut app, vec![]);
    }
    let down = egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    let (mut times, mut after) = (vec![], vec![]);
    for _ in 0..60 {
        times.push(frame(&mut app, vec![down.clone()]).as_secs_f64() * 1000.0);
        // (the frame after: the line arrived on is checked there, with check as I type)
        after.push(frame(&mut app, vec![]).as_secs_f64() * 1000.0);
    }
    let line = app.nb.doc.line_of(app.caret_and_anchor().0);
    eprintln!("after 60 Down presses the caret is on line {line}");
    assert!(line >= 50, "Down moved the caret (line {line})");
    let idle: Vec<f64> = (0..10).map(|_| frame(&mut app, vec![]).as_secs_f64() * 1000.0).collect();
    eprintln!("frames with nothing pressed: {idle:.0?}");
    if !std::env::var("MATH_NOTEBOOK_FRAME_NO_ACCESSKIT").unwrap_or_default().is_empty() {
        eprintln!("(AccessKit off)");
    }
    eprintln!("the frames just after: worst {:.1} ms, all: {after:.0?}", after.iter().cloned().fold(0.0, f64::max));
    let worst = times.iter().chain(&after).cloned().fold(0.0, f64::max);
    let mean = times.iter().sum::<f64>() / times.len() as f64;
    eprintln!("frames with Down: mean {mean:.1} ms, worst {worst:.1} ms, all: {times:.0?}");
    if !cfg!(debug_assertions) {
        assert!(worst < 50.0, "a key took {worst:.1} ms");
    }
}
