//! A graph's description is ordinary text to read, select and copy, on one line; the graph
//! is drawn above it; and the graph menu has real submenus. Headless and silent.

use eframe::egui;
use egui::accesskit::{Node, NodeId};
use nb_native::app::NotebookApp;
use nb_native::doc::Document;
use nb_native::menus::Cmd;
use std::collections::HashMap;

fn frames(app: &mut NotebookApp, ctx: &egui::Context, n: usize, events: Vec<egui::Event>) -> (NodeId, HashMap<NodeId, Node>, usize) {
    let mut nodes = HashMap::new();
    let (mut focus, mut shapes) = (None, 0);
    let mut events = Some(events);
    for _ in 0..n {
        let ev = events.take().unwrap_or_default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 1000.0))),
            events: ev,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
        shapes = out.shapes.len();
        let update = out.platform_output.accesskit_update.expect("AccessKit is on");
        focus = Some(update.focus);
        nodes.extend(update.nodes);
    }
    (focus.unwrap(), nodes, shapes)
}

fn key(k: egui::Key, shift: bool, ctrl: bool) -> Vec<egui::Event> {
    let modifiers = egui::Modifiers { shift, ctrl, command: ctrl, ..Default::default() };
    vec![egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers }]
}

/// "Before", the equation, its graph line (the last line of the document).
fn setup(name: &str) -> (NotebookApp, egui::Context) {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-graph-doc-{name}-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(data.join("drafts"));
    app.nb.doc = Document::from_html(r#"<p>Before</p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = x^{2} - 4" data-display="true"></span></p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    let (s, _) = app.nb.doc.line_range(1);
    app.place_caret(s);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, key(egui::Key::G, false, true));
    assert!(app.graph_mode().is_some(), "{}", app.status());
    (app, ctx)
}

fn selected(app: &NotebookApp) -> String {
    let (a, b) = app.selected_range();
    app.nb.doc.text.chars().skip(a).take(b - a).collect()
}

/// The graph's line, with "After" under it.
fn with_text_after(name: &str) -> (NotebookApp, egui::Context, usize, usize) {
    let (mut app, ctx) = setup(name);
    frames(&mut app, &ctx, 3, key(egui::Key::Escape, false, false));
    let (_, e) = app.nb.doc.line_range(2);
    app.nb.doc.insert(e, "\nAfter");
    let (s, e) = app.nb.doc.line_range(2);
    app.place_caret(s);
    frames(&mut app, &ctx, 2, vec![]);
    (app, ctx, s, e)
}

#[test]
fn the_graph_is_one_line_with_its_description() {
    let (mut app, ctx, s, e) = with_text_after("line");
    assert_eq!(
        app.nb.doc.line_text(2),
        "Graph: Description: y = x^2 - 4: starts at the left edge, goes down across the x-axis at x = minus 2 to a valley at 0, minus 4, on the y-axis; goes up across the x-axis at x = 2 to the right edge. Shown for x from minus 5 to 5 and y from minus 6.5 to 25. Press Enter to explore it by sound."
    );
    let at = |app: &NotebookApp| app.caret_and_anchor().0;
    // Down goes past it whole, Up comes back to its start, from its middle to the line before
    frames(&mut app, &ctx, 2, key(egui::Key::ArrowDown, false, false));
    assert_eq!(at(&app), e + 1);
    frames(&mut app, &ctx, 2, key(egui::Key::ArrowUp, false, false));
    assert_eq!(at(&app), s);
    app.place_caret(s + 150);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, key(egui::Key::ArrowUp, false, false));
    assert_eq!(app.nb.doc.line_of(at(&app)), 1);
    // and Down from the line before goes into it
    frames(&mut app, &ctx, 2, key(egui::Key::ArrowDown, false, false));
    assert_eq!(app.nb.doc.line_of(at(&app)), 2);
    // Home and End: its ends
    frames(&mut app, &ctx, 2, key(egui::Key::End, false, false));
    assert_eq!(at(&app), e);
    frames(&mut app, &ctx, 2, key(egui::Key::Home, false, false));
    assert_eq!(at(&app), s);
}

#[test]
fn shift_selects_the_line_or_single_characters() {
    let (mut app, ctx, s, _) = with_text_after("select");
    for _ in 0..5 {
        frames(&mut app, &ctx, 2, key(egui::Key::ArrowRight, true, false));
    }
    assert_eq!(selected(&app), "Graph");
    app.place_caret(s);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, key(egui::Key::ArrowDown, true, false));
    assert_eq!(selected(&app), format!("{}\n", app.nb.doc.line_text(2)));
    frames(&mut app, &ctx, 2, key(egui::Key::ArrowUp, true, false));
    assert_eq!(selected(&app), "");
    frames(&mut app, &ctx, 2, key(egui::Key::End, true, false));
    assert_eq!(selected(&app), app.nb.doc.line_text(2));
}

/// F4 and Enter work wherever the caret is in the line; an older notebook's line gets the same words.
#[test]
fn f4_and_enter_work_on_the_line() {
    let (mut app, ctx, s, _) = with_text_after("f4");
    app.place_caret(s + 60);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, key(egui::Key::F4, false, false));
    let short = app.nb.doc.line_text(2);
    assert!(short.starts_with("Graph: Description: y = x^2 - 4: starts at the left edge") && short.contains("F4 shows it.") && !short.contains("Shown for x"), "{short}");
    frames(&mut app, &ctx, 2, key(egui::Key::F4, false, false));
    assert!(app.nb.doc.line_text(2).contains("Shown for x"));
    app.place_caret(s + 60);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, key(egui::Key::Enter, false, false));
    assert!(app.graph_mode().is_some(), "{}", app.status());
    // saved before the line said "Description:"
    // and before it was told from left to right
    let old = app.nb.to_json().replace("Graph: Description: ", "Graph: ").replace(
        "starts at the left edge, goes down across the x-axis at x = minus 2 to a valley at 0, minus 4, on the y-axis; goes up across the x-axis at x = 2 to the right edge",
        "crosses the x-axis at x = minus 2, 2; crosses the y-axis at y = minus 4; valley at 0, minus 4",
    );
    assert!(!old.contains("left edge"));
    assert!(!old.contains("Description:"));
    let file = std::env::temp_dir().join(format!("nb-native-old-line-{}.mathnb", std::process::id()));
    std::fs::write(&file, old).unwrap();
    let mut app = NotebookApp::new(None);
    app.import_file(&file);
    assert!(app.nb.doc.line_text(2).starts_with("Graph: Description: y = x^2 - 4: starts at the left edge"), "{}", app.nb.doc.line_text(2));
}

#[test]
fn part_of_a_description_or_an_equation_is_copied_as_its_text() {
    let mut d = Document::from_html(r#"<p>a <span class="eq" contenteditable="false" data-latex="x^{2} - 4"></span> b</p><p class="graph-line" data-graph-id="g1">Graph: y = x: valley at 0, 1. Press Enter.</p>"#);
    let at = |w: &str| d.text[..d.text.find(w).unwrap()].chars().count();
    let (v, p) = (at("valley"), at(" Press"));
    assert_eq!(d.slice(v, p).to_html(), "<p>valley at 0, 1.</p>");
    // from inside the equation ("x^2 - 4", without its x) into the text after it
    assert_eq!(d.slice(3, at(" b") + 2).to_html(), "<p>^2 - 4 b</p>");
    // the whole equation is still an equation
    assert!(d.slice(2, at(" b")).to_html().contains("data-latex"));
    // Backspace inside the description: refused, and nothing is lost
    let before = d.to_html();
    d.delete(v, v + 1);
    assert_eq!(d.to_html(), before);
    assert_eq!(d.refused.take().as_deref(), Some(nb_native::doc::DESCRIPTION));
    d.insert(v, "x");
    assert_eq!(d.refused.take().as_deref(), Some(nb_native::doc::DESCRIPTION));
    // the whole description: the graph goes, an empty line stays
    let (s, e) = d.line_range(1);
    d.delete(s, e);
    assert!(d.to_html().ends_with("<p><br></p>"), "{}", d.to_html());
}

#[test]
fn the_graph_is_drawn_in_the_document() {
    let (mut app, ctx) = setup("drawn");
    frames(&mut app, &ctx, 3, key(egui::Key::Escape, false, false));
    let (_, _, with) = frames(&mut app, &ctx, 2, vec![]);
    let (s, e) = app.nb.doc.line_range(2);
    app.nb.doc.delete(s, e);
    let (_, _, without) = frames(&mut app, &ctx, 3, vec![]);
    assert!(with > without + 20, "{with} shapes with the graph, {without} without");
}

#[test]
fn the_graph_menu_has_submenus() {
    let (mut app, ctx) = setup("menu");
    app.run(Cmd::GraphMenu, &ctx);
    let name = |app: &mut NotebookApp, k: Option<egui::Key>| -> String {
        let (f, nodes, _) = frames(app, &ctx, 3, k.map(|k| key(k, false, false)).unwrap_or_default());
        nodes[&f].label().unwrap_or_default().to_string()
    };
    use egui::Key::*;
    assert_eq!(name(&mut app, None), "Play the curve from here (Space)");
    let main = app.graph_menu_words().unwrap();
    // Right on a command does nothing
    assert_eq!(name(&mut app, Some(ArrowRight)), "Play the curve from here (Space)");
    for _ in 0..2 {
        name(&mut app, Some(ArrowDown));
    }
    assert_eq!(name(&mut app, Some(ArrowDown)), "Points of interest, submenu");
    // Right opens it, Left goes back to the same place
    assert_eq!(name(&mut app, Some(ArrowRight)), "Next point of interest (period)");
    assert!(!app.graph_menu_words().unwrap().iter().any(|w| w.starts_with("Back to the main")));
    assert_eq!(name(&mut app, Some(ArrowLeft)), "Points of interest, submenu");
    assert_eq!(app.graph_menu_words().unwrap(), main);
    // Space and Enter open it too, Escape goes back one menu, then closes
    for k in [Space, Enter] {
        assert_eq!(name(&mut app, Some(k)), "Next point of interest (period)", "{k:?}");
        assert_eq!(name(&mut app, Some(Escape)), "Points of interest, submenu");
    }
    // Up from the first item goes to the last
    name(&mut app, Some(Home));
    assert_eq!(name(&mut app, Some(ArrowUp)), "Back to the document (Escape)");
    name(&mut app, Some(Escape));
    assert!(app.graph_menu_words().is_none() && app.graph_mode().is_some(), "only the menu closed");
    // a command in a submenu is done, and every menu closes
    app.run(Cmd::GraphMenu, &ctx);
    for k in [Home, ArrowDown, ArrowDown, ArrowDown, ArrowDown, ArrowRight, Enter] {
        name(&mut app, Some(k));
    }
    assert!(app.graph_menu_words().is_none());
    assert!(app.status().to_lowercase().contains("slope"), "{}", app.status());
}

/// Typing with the caret at either end of a graph's line, where arrowing lands, never joins the
/// description: the text goes on a line of its own.
#[test]
fn a_graph_keeps_its_line_to_itself() {
    let (app, _, s, e) = with_text_after("own-line");
    let whole = app.nb.doc.line_text(2);
    let lines = |d: &Document| (0..d.blocks.len()).map(|l| d.line_text(l)).collect::<Vec<_>>();

    let mut d = app.nb.doc.clone();
    assert_eq!(d.insert(s, "x"), 1);
    assert_eq!(lines(&d)[2..], ["x".to_string(), whole.clone(), "After".into()]);
    assert!(d.blocks[2].attr("data-graph-id").is_none() && d.blocks[3].attr("data-graph-id").is_some());

    let mut d = app.nb.doc.clone();
    assert_eq!(d.insert(e, "x"), 2);
    assert_eq!(lines(&d)[2..], [whole.clone(), "x".to_string(), "After".into()]);

    // Delete at its end and Backspace at the start of the line below: not joined
    let mut d = app.nb.doc.clone();
    d.delete(e, e + 1);
    assert_eq!(lines(&d)[2..], [whole.clone(), "After".into()]);
    assert_eq!(d.refused.as_deref(), Some("A graph has a line to itself."));

    // an equation never lands inside the description
    let mut d = app.nb.doc.clone();
    d.insert_equation(s + 5, s + 5, "x", false);
    assert_eq!(lines(&d)[2], whole);

    // bold over everything leaves the description as it is
    let mut d = app.nb.doc.clone();
    let n = d.text.chars().count();
    d.toggle_mark(0, n, "strong");
    assert!(d.marks.iter().all(|m| m.end <= s || m.start >= e), "{:?}", d.marks);
}

/// Shift+F4 makes the descriptions above the caret shorter: the caret stays at its letter.
#[test]
fn the_caret_stays_when_descriptions_are_hidden() {
    let (mut app, ctx, _, e) = with_text_after("caret");
    app.place_caret(e + 4); // "Aft|er"
    frames(&mut app, &ctx, 2, vec![]);
    for _ in 0..2 {
        frames(&mut app, &ctx, 3, key(egui::Key::F4, true, false));
        let (s, _) = app.nb.doc.line_range(3);
        assert_eq!(app.selected_range(), (s + 3, s + 3), "{}", app.status());
    }
}
