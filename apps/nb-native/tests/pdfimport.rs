//! Import > PDF, every page: a course PDF (from the author's course folder, read in place, never
//! changed) read by nb-core's Reader in the background and added page by page. Headless (no
//! window). Skipped when the PDF is not on this computer. The store is a fresh test folder.

use eframe::egui;
use nb_native::app::NotebookApp;

/// Both tests set the data folder (MATH_NOTEBOOK_DATA, one for the whole process): run side by
/// side, one could read the other's folder and wait for ever. They take turns.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn a_course_pdf_comes_in_page_by_page() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pdf) = nb_native::local_test_file("pdf_folder", "H8B(3.2) - Product and Quotient Rule (1).pdf") else {
        eprintln!("skipped: the course PDF is not here");
        return;
    };
    let pdf = pdf.as_path();
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-pdf-test-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let ctx = egui::Context::default();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    let frame = |app: &mut NotebookApp| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
    };
    frame(&mut app);
    app.import_pdf_path(pdf);
    assert!(app.status().starts_with("Converting H8B(3.2) - Product and Quotient Rule (1).pdf,"), "{}", app.status());
    let total = app.importing.as_ref().unwrap().total;
    let started = std::time::Instant::now();
    while app.importing.is_some() {
        assert!(started.elapsed().as_secs() < 300, "still reading after five minutes");
        std::thread::sleep(std::time::Duration::from_millis(300));
        frame(&mut app);
    }
    let html = app.nb.doc.to_html();
    assert!(app.status().contains("is converted."), "{}", app.status());
    assert!(html.starts_with("<h1>H8B(3.2) - Product and Quotient Rule (1)</h1>"), "{}", &html[..200.min(html.len())]);
    // every page, in order, each as nb-core read it
    for n in 1..=total {
        assert!(html.contains(&format!(r#"<h2 data-page="{n}">Page {n}</h2>"#)) || html.contains(&format!(r#"<h2 data-page="{n}" class="warned""#)), "page {n} missing");
    }
    let equations = app.nb.doc.equations().count();
    let problems = html.matches("<h3").count();
    println!("{total} pages, {equations} equations, {problems} headings for problems and parts, {} review notes; took {:.1} s", app.nb.doc.blocks.iter().filter(|b| b.attr("data-warning").is_some()).count(), started.elapsed().as_secs_f64());
    assert!(equations > 0, "the maths came in as equations");
    if std::env::var("SHOW").is_ok() {
        println!("{}", &html[..html.char_indices().nth(1800).map_or(html.len(), |c| c.0)]);
    }
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn graphs_and_pictures_from_a_course_pdf() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(pdf) = nb_native::local_test_file("pdf_folder", "Section 2.5 - Continuity.pdf") else {
        eprintln!("skipped: the course PDF is not here");
        return;
    };
    let pdf = pdf.as_path();
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-fig-test-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let ctx = egui::Context::default();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    let frame = |app: &mut NotebookApp| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
    };
    frame(&mut app);
    app.import_pdf_path(pdf);
    let started = std::time::Instant::now();
    while app.importing.is_some() {
        assert!(started.elapsed().as_secs() < 600, "still reading after ten minutes");
        std::thread::sleep(std::time::Duration::from_millis(300));
        frame(&mut app);
    }
    // the pictures still being described: their lines are filled in as they arrive
    let converted = app.status().to_string();
    println!("{converted}");
    while app.pictures_pending() {
        assert!(started.elapsed().as_secs() < 900, "pictures still waiting after fifteen minutes");
        std::thread::sleep(std::time::Duration::from_millis(300));
        frame(&mut app);
    }
    println!("{}", app.status());
    let html = app.nb.doc.to_html();
    assert!(!html.contains("data-figure="), "every waiting line was filled: {html}");
    if std::env::var("SHOW").is_ok() {
        for l in html.split("<p").filter(|l| l.contains("figure-line") || l.contains("graph-line")) {
            println!("<p{}", &l[..l.char_indices().nth(400).map_or(l.len(), |c| c.0)]);
        }
    }
    // the two graphs read exactly from the drawing: graph lines, short, with the page's picture
    let all_lines: Vec<&str> = html.split("<p class=\"graph-line\"").skip(1).map(|s| s.split("</p>").next().unwrap()).collect();
    let (shapes, lines): (Vec<&str>, Vec<&str>) = all_lines.iter().partition(|l| l.contains(">Graph, shape only: "));
    assert_eq!(lines.len(), 2, "{html}");
    for l in &lines {
        assert!(l.contains(r#"data-short="true""#) && l.contains("data-picture=\""), "{l}");
        assert!(l.contains("Graph: The graph shows x from"), "{l}");
        assert!(l.contains("The rest of the description is hidden; F4 shows it."), "{l}");
    }
    assert_eq!(app.nb.graphs.len(), 4);
    let pictures = app.nb.pictures.as_ref().and_then(|p| p.as_object()).map_or(0, |p| p.len());
    // the two pictures the picture reader described after their pages were in (nb-core's
    // fill_figure): their axes have no numbers, so their waiting lines became "shape only" graph
    // lines, with their pictures, explored with places in words
    assert_eq!(shapes.len(), 2, "{html}");
    // VERSION 7's models (0.9.1) read page 8's picture (the intermediate value theorem) as three
    // curves: its yellow axes are taken for two more curves; VERSION 6 said one. Known and left as
    // it is: VERSION 7 reads real pictures better on the whole (the author chose it, 2026-11-29).
    for l in &shapes {
        assert!(l.contains("data-picture=\"") && (l.contains(">Graph, shape only: The curve starts") || l.contains(">Graph, shape only: Curve 1 starts")), "{l}");
    }
    for (_, g) in app.nb.graphs.iter().filter(|(_, g)| g["units"] == "shape") {
        let rec: nb_native::graph::GraphRecord = serde_json::from_value(g.clone()).unwrap();
        let mut engine = nb_native::sound::Engine::new();
        let (_, words) = nb_native::graph_mode::GraphMode::open("s", &rec, 0.5, &mut engine).unwrap();
        assert!(words.contains("Shape only: no coordinates are given"), "{words}");
    }
    assert_eq!(pictures, 4, "the pictures of the two graphs and the two shapes are kept with the notebook");
    assert!(converted.contains("still being described; their places are marked.") || !converted.contains("picture"), "{converted}");
    // (pictures read before the last page is in leave nothing to wait for: no second message)
    if converted.contains("still being described") {
        assert_eq!(app.status(), "All pictures in Section 2.5 - Continuity.pdf are described.");
    } else {
        assert_eq!(app.status(), "Section 2.5 - Continuity.pdf is converted. No review notes.");
    }
    // the graph from page 2 can be explored: its curve by its points (a peak at 0, 2, crossing at -1 and 1)
    let exact = &app.nb.graphs.iter().find(|(_, g)| g.get("units").is_none()).unwrap().1;
    let rec: nb_native::graph::GraphRecord = serde_json::from_value(exact.clone()).unwrap();
    let mut engine = nb_native::sound::Engine::new();
    let (g, words) = nb_native::graph_mode::GraphMode::open("g", &rec, 0.5, &mut engine).unwrap();
    println!("{words}\n{}", exact["summary"]);
    // the three blue pieces are one function; the dashed red line at x = 5 is its asymptote, not a function
    assert_eq!(g.functions.len(), 1, "{words}");
    let marks = nb_native::graph::landmarks(&g.functions[0], rec.span.x[0], rec.span.x[1]);
    assert!(marks.iter().any(|m| m.kind == nb_native::graph::Kind::Asymptote && (m.x - 5.0).abs() < 1e-9), "{marks:?}");
    assert!(g.description().ends_with("1 vertical line is not traced, because a vertical line is not a function of x."), "{}", g.description());
    let y = g.functions[0].y(0.0);
    assert!((y - 2.0).abs() < 0.05, "the peak's height, read from the drawing: {y}");
    println!("{} pages, {} equations; took {:.1} s", app.importing.as_ref().map_or(9, |j| j.total), app.nb.doc.equations().count(), started.elapsed().as_secs_f64());
    let _ = std::fs::remove_dir_all(&data);
}
