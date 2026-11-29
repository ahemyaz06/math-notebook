//! The author's three new features (2026-11-27), headless (no window): a graph from a pasted
//! picture, and Search all PDFs with "bring this page in". (Check as I type is in
//! accessibility.rs.) The clipboard itself is never touched: the picture's bytes are given
//! straight to what Ctrl+V and Ctrl+Alt+V call. Skipped when the pictures or PDFs are not here.

use eframe::egui;
use nb_native::app::NotebookApp;

fn frame(app: &mut NotebookApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| app.frame(ui));
    out.textures_delta.clear();
}

fn key(k: egui::Key) -> egui::Event {
    egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

#[test]
fn a_pasted_picture_of_a_graph_becomes_a_graph_line() {
    let Some(pic) = nb_native::local_test_file("graph_picture", "") else {
        eprintln!("skipped: the test picture is not here");
        return;
    };
    let pic = pic.as_path();
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", std::env::temp_dir().join(format!("nb-native-features-{}", std::process::id()))) };
    let ctx = egui::Context::default();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(std::env::temp_dir().join(format!("nb-native-features-drafts-{}", std::process::id())));
    app.nb.doc = nb_native::doc::Document::from_html("<p>My notes</p>");
    frame(&mut app, &ctx, vec![]);
    let bytes = std::fs::read(pic).unwrap();
    let numbers = nb_core::pipeline::read_picture_bytes(&bytes).unwrap();
    println!("read: {}", numbers["status"]);
    app.graph_from_picture(&bytes);
    let html = app.nb.doc.to_html();
    println!("{html}\n{}", app.status());
    // under the first line, with the picture kept in the notebook
    assert!(html.starts_with("<p>My notes</p><p class=\""), "{html}");
    assert!(html.contains(r#"data-picture="pasted-1""#), "{html}");
    assert!(app.nb.pictures.as_ref().and_then(|p| p.get("pasted-1")).is_some_and(|p| p["src"].as_str().unwrap().starts_with("data:image/png;base64,")));
    if numbers["status"] == "estimated" {
        // a graph read from the picture: a graph line, and graph mode open on it
        assert!(html.contains(r#"<p class="graph-line""#) && html.contains("Graph, estimated from the picture"), "{html}");
        assert_eq!(app.nb.graphs.len(), 1);
        assert!(app.status().contains("Graph mode") || app.status().to_lowercase().contains("graph"), "{}", app.status());
    }
    // a second paste keeps its own picture
    app.graph_from_picture(&bytes);
    assert!(app.nb.doc.to_html().contains(r#"data-picture="pasted-2""#));
    // a picture with numbers on its axes: a graph line, and graph mode opens on it at once
    let mut pics: Vec<_> = std::fs::read_dir(pic.parent().unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "png")).collect();
    pics.sort();
    let estimated = pics.iter().take(25).map(|p| std::fs::read(p).unwrap()).find(|b| nb_core::pipeline::read_picture_bytes(b).is_ok_and(|n| n["status"] == "estimated"));
    let Some(bytes) = estimated else {
        eprintln!("no picture read with numbers among the first 25");
        return;
    };
    app.nb.doc = nb_native::doc::Document::from_html("<p><br></p>");
    let graphs = app.nb.graphs.len();
    app.graph_from_picture(&bytes);
    let html = app.nb.doc.to_html();
    println!("{}
{}", &html[..html.char_indices().nth(400).map_or(html.len(), |c| c.0)], app.status());
    // (the empty line itself becomes the graph line)
    assert!(html.starts_with(r#"<p class="graph-line""#) && html.contains("Graph, estimated from the picture"), "{html}");
    assert!(html.contains(r#"data-picture="pasted-3""#), "{html}");
    assert_eq!(app.nb.graphs.len(), graphs + 1);
    assert!(app.status().contains("Graph mode"), "graph mode opened: {}", app.status());
}

#[test]
fn search_all_pdfs_and_bring_a_page_in() {
    let Some(pdf) = nb_native::local_test_file("pdf_folder", "H8B(3.2) - Product and Quotient Rule (1).pdf") else {
        eprintln!("skipped: the course PDF is not here");
        return;
    };
    let pdf = pdf.as_path();
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-search-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let ctx = egui::Context::default();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(data.join("recovery"));
    frame(&mut app, &ctx, vec![]);
    app.import_pdf_path(pdf);
    let started = std::time::Instant::now();
    while app.importing.is_some() {
        assert!(started.elapsed().as_secs() < 300, "still reading after five minutes");
        std::thread::sleep(std::time::Duration::from_millis(300));
        frame(&mut app, &ctx, vec![]);
    }
    // a fresh document, then Tools > Search all PDFs
    app.nb.doc = nb_native::doc::Document::from_html("<p>Start</p>");
    app.run(nb_native::menus::Cmd::SearchPdfs, &ctx);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![egui::Event::Text("QUOTIENT rule".into())]);
    frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
    frame(&mut app, &ctx, vec![]);
    println!("{}", app.status());
    let found: usize = app.status().split(' ').next().unwrap().parse().unwrap_or(if app.status().starts_with("1 place") { 1 } else { 0 });
    assert!(found >= 1, "{}", app.status());
    let hits = nb_core::search::search("quotient rule", 200);
    assert_eq!(hits.len(), found, "the same as nb-core's search");
    // the first result has the focus: Enter brings its page in, at the end
    frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
    frame(&mut app, &ctx, vec![]);
    let page = hits[0]["page"].as_u64().unwrap();
    println!("{}", app.status());
    assert!(app.status().starts_with(&format!("Page {page} of H8B(3.2)")), "{}", app.status());
    let html = app.nb.doc.to_html();
    assert!(html.starts_with("<p>Start</p>") && html.contains(&format!(r#"data-page="{page}""#)), "{}", &html[..300.min(html.len())]);
    assert!(app.nb.doc.text.to_lowercase().contains("quotient rule"));
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn a_pasted_picture_is_read_in_the_background_with_a_time_limit() {
    let Some(pic) = nb_native::local_test_file("graph_picture", "") else {
        eprintln!("skipped: the test picture is not here");
        return;
    };
    let pic = pic.as_path();
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-paste-limit-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let ctx = egui::Context::default();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(data.join("recovery"));
    app.nb.doc = nb_native::doc::Document::from_html("<p>My notes</p>");
    frame(&mut app, &ctx, vec![]);
    let bytes = std::fs::read(pic).unwrap();
    let wait = |app: &mut NotebookApp, done: &dyn Fn(&NotebookApp) -> bool| {
        let started = std::time::Instant::now();
        while !done(app) {
            assert!(started.elapsed().as_secs() < 120, "not after two minutes: {}", app.status());
            std::thread::sleep(std::time::Duration::from_millis(100));
            frame(app, &ctx, vec![]);
        }
    };
    // a normal paste: read on its own thread, the window goes on, then it is put in
    app.paste_picture(bytes.clone(), nb_core::pipeline::PASTED_PICTURE_LIMIT);
    assert!(app.picture_pasting() && app.status() == "Reading the picture.");
    wait(&mut app, &|a| !a.picture_pasting());
    assert!(app.nb.doc.to_html().contains(r#"data-picture="pasted-1""#), "{}", app.nb.doc.to_html());
    // out of time (a limit no picture can meet): asked, Try again reads it with more time
    app.paste_picture(bytes.clone(), std::time::Duration::from_millis(1));
    wait(&mut app, &|a| a.paste_timed_out_asking());
    assert!(!app.nb.doc.to_html().contains("pasted-2"), "nothing put in while asking");
    frame(&mut app, &ctx, vec![key(egui::Key::Tab)]);
    frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
    frame(&mut app, &ctx, vec![]);
    assert!(!app.paste_timed_out_asking() && app.picture_pasting(), "read again: {}", app.status());
    wait(&mut app, &|a| !a.picture_pasting());
    let html = app.nb.doc.to_html();
    assert!(html.contains(r#"data-picture="pasted-2""#) && !html.contains("could not be read in time"), "{html}");
    // out of time again, kept as it is (Escape): put in, saying so, with the picture kept
    app.paste_picture(bytes, std::time::Duration::from_millis(1));
    wait(&mut app, &|a| a.paste_timed_out_asking());
    frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    frame(&mut app, &ctx, vec![]);
    let html = app.nb.doc.to_html();
    assert!(!app.paste_timed_out_asking() && html.contains("This picture could not be read in time.") && html.contains(r#"data-picture="pasted-3""#), "{html}");
    let _ = std::fs::remove_dir_all(&data);
}
