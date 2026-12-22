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

/// y = mx + b was put in the document as a graph that "is not defined anywhere".
#[test]
fn a_graph_with_letters_that_have_no_number_is_not_made() {
    let (mut app, ctx) = setup("letters");
    frames(&mut app, &ctx, 2, key(egui::Key::Escape, false, false));
    app.nb.doc = Document::from_html(r#"<p>Before</p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = mx + b" data-display="true"></span></p>"#);
    let (s, _) = app.nb.doc.line_range(1);
    app.place_caret(s);
    frames(&mut app, &ctx, 2, vec![]);
    let before = app.nb.doc.to_html();
    frames(&mut app, &ctx, 2, key(egui::Key::G, false, true));
    assert!(app.graph_mode().is_none());
    assert_eq!(app.nb.doc.to_html(), before);
    assert!(app.status().contains("y = mx + b has the letters m and b in it. Put numbers in their place to graph it."), "{}", app.status());
}

/// A notebook of 0.9.3 can hold such a graph: Enter on it opens graph mode, as before.
#[test]
fn an_old_graph_with_such_letters_still_opens() {
    let (mut app, ctx) = setup("old-letters");
    frames(&mut app, &ctx, 2, key(egui::Key::Escape, false, false));
    assert!(app.graph_mode().is_none());
    app.nb.graphs[0].1["functions"][0]["latex"] = "y = mx + b".into();
    let (s, _) = app.nb.doc.line_range(2);
    app.place_caret(s);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, key(egui::Key::Enter, false, false));
    assert!(app.graph_mode().is_some(), "{}", app.status());
    for k in [egui::Key::J, egui::Key::K, egui::Key::I, egui::Key::B, egui::Key::N, egui::Key::Tab] {
        frames(&mut app, &ctx, 2, key(k, false, false));
    }
    assert!(app.graph_mode().is_some());
}

/// The tests' clipboard is one for the whole program: the tests that use it take turns.
static CLIPBOARD: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lines(app: &NotebookApp) -> Vec<String> {
    (0..app.nb.doc.blocks.len()).map(|l| app.nb.doc.line_text(l)).collect()
}

/// The caret at the start of a line; with `select`, the line and its end selected (Shift+Down).
fn go_to(app: &mut NotebookApp, ctx: &egui::Context, line: usize, select: bool) {
    let (s, _) = app.nb.doc.line_range(line);
    app.place_caret(s);
    frames(app, ctx, 2, vec![]);
    if select {
        frames(app, ctx, 2, key(egui::Key::ArrowDown, true, false));
    }
}

/// Copied with its whole line, a graph is pasted as a graph, with a record of its own.
#[test]
fn a_copied_graph_is_pasted_as_a_graph() {
    let _turn = CLIPBOARD.lock();
    let (mut app, ctx, _, _) = with_text_after("copied");
    let graph = app.nb.doc.line_text(2);
    go_to(&mut app, &ctx, 2, true);
    app.copy_selection(false);
    go_to(&mut app, &ctx, 3, false);
    app.paste(false);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(lines(&app), ["Before", "y = x^2 - 4", &graph, &graph, "After"]);
    assert_eq!(app.nb.graphs.len(), 2);
    let id = |line: usize| app.nb.doc.blocks[line].attr("data-graph-id").map(String::from);
    let (first, second) = (id(2).unwrap(), id(3).unwrap());
    assert_ne!(first, second);
    assert_eq!(app.nb.graph(&first).map(|g| g.summary), app.nb.graph(&second).map(|g| g.summary));
    go_to(&mut app, &ctx, 3, false);
    frames(&mut app, &ctx, 2, key(egui::Key::Enter, false, false));
    assert_eq!(app.graph_mode().map(|g| g.graph_id.clone()), Some(second));
}

#[test]
fn a_cut_graph_is_moved() {
    let _turn = CLIPBOARD.lock();
    let (mut app, ctx, _, _) = with_text_after("cut");
    // (shortened with F4, it stays short)
    frames(&mut app, &ctx, 2, key(egui::Key::F4, false, false));
    let short = app.nb.doc.line_text(2);
    assert!(short.contains("The rest of the description is hidden"), "{short}");
    go_to(&mut app, &ctx, 2, true);
    app.copy_selection(true);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(lines(&app), ["Before", "y = x^2 - 4", "After"]);
    go_to(&mut app, &ctx, 0, false);
    app.paste(false);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(lines(&app), [&short, "Before", "y = x^2 - 4", "After"]);
    go_to(&mut app, &ctx, 0, false);
    frames(&mut app, &ctx, 2, key(egui::Key::F4, false, false));
    assert!(app.nb.doc.line_text(0).contains("a valley at 0, minus 4"), "{}", app.nb.doc.line_text(0));
    frames(&mut app, &ctx, 2, key(egui::Key::Enter, false, false));
    assert!(app.graph_mode().is_some(), "{}", app.status());
    // it is in the file
    let file = nb_native::notebook::Notebook::from_json(&app.nb.to_json()).unwrap();
    assert_eq!((file.graphs.len(), file.doc.line_text(0)), (1, app.nb.doc.line_text(0)));
}

/// Without its line's end selected, in the middle of a text: it still gets a line to itself.
#[test]
fn a_graph_pasted_in_a_text_gets_its_own_line() {
    let _turn = CLIPBOARD.lock();
    let (mut app, ctx, s, e) = with_text_after("middle");
    let graph = app.nb.doc.line_text(2);
    frames(&mut app, &ctx, 2, key(egui::Key::End, true, false));
    assert_eq!(app.selected_range(), (s, e));
    app.copy_selection(false);
    let (after, _) = app.nb.doc.line_range(3);
    app.place_caret(after + 2);
    frames(&mut app, &ctx, 2, vec![]);
    app.paste(false);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(lines(&app), ["Before", "y = x^2 - 4", &graph, "Af", &graph, "ter"]);
    assert!(app.nb.doc.blocks[4].attr("data-graph-id").is_some());
}

/// What is pasted is the graph as it was copied: also when it was changed since, and also in
/// another notebook opened in the same window.
#[test]
fn a_graph_is_pasted_as_it_was_copied() {
    let _turn = CLIPBOARD.lock();
    let (mut app, ctx, _, _) = with_text_after("changed-since");
    let (graph, record) = (app.nb.doc.line_text(2), app.nb.graphs[0].1.clone());
    // (a picture from a PDF, under the graph)
    app.nb.doc.blocks[2].attrs.push(("data-picture".into(), "fig-1".into()));
    go_to(&mut app, &ctx, 2, true);
    app.copy_selection(false);
    app.nb.graphs[0].1["summary"] = "y = x^3: another graph.".into();
    go_to(&mut app, &ctx, 3, false);
    app.paste(false);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.nb.doc.line_text(3), graph);
    assert_eq!(app.nb.graphs[1].1, record);
    assert_eq!(app.nb.doc.blocks[3].attr("data-picture"), Some("fig-1"));
    // another notebook, which does not have that picture
    app.nb = nb_native::notebook::Notebook::new();
    app.nb.doc = Document::from_html("<p>Another</p>");
    frames(&mut app, &ctx, 2, vec![]);
    go_to(&mut app, &ctx, 0, false);
    app.paste(false);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(lines(&app), [&graph, "Another"]);
    assert_eq!((app.nb.graphs.len(), app.nb.doc.blocks[0].attr("data-picture")), (1, None));
    go_to(&mut app, &ctx, 0, false);
    frames(&mut app, &ctx, 2, key(egui::Key::Enter, false, false));
    assert!(app.graph_mode().is_some(), "{}", app.status());
}

/// Where a graph cannot be, or when it was copied in another window, its words are pasted as
/// words, and no line says it is a graph.
#[test]
fn only_its_words_where_there_is_no_graph() {
    let _turn = CLIPBOARD.lock();
    // another window
    let (mut other, ctx2) = setup("other");
    frames(&mut other, &ctx2, 3, key(egui::Key::Escape, false, false));
    let (mut app, ctx, _, _) = with_text_after("words");
    let graph = app.nb.doc.line_text(2);
    go_to(&mut app, &ctx, 2, true);
    app.copy_selection(false);
    go_to(&mut other, &ctx2, 0, false);
    other.paste(false);
    frames(&mut other, &ctx2, 2, vec![]);
    assert_eq!((other.nb.doc.line_text(0), other.nb.doc.blocks[0].attr("data-graph-id"), other.nb.graphs.len()), (graph.clone(), None, 1));
    // in a table's cell: the row stays a row
    app.nb.doc = Document::from_html("<table><tr><td>one</td><td>two</td></tr></table>");
    app.place_caret(0);
    frames(&mut app, &ctx, 2, vec![]);
    app.paste(false);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.nb.doc.to_html(), format!("<table><tr><td>{graph}one</td><td>two</td></tr></table>"));
    assert_eq!(app.nb.graphs.len(), 1);
}

/// A cell is one line, so what is pasted into it becomes one line; the table keeps its shape.
#[test]
fn pasted_into_a_cell_it_is_one_line() {
    let _turn = CLIPBOARD.lock();
    let (mut app, ctx) = setup("cell");
    frames(&mut app, &ctx, 3, key(egui::Key::Escape, false, false));
    let x2 = r#"<span class="eq" contenteditable="false" data-latex="x^{2}"></span>"#;
    let cases = [
        // a whole line, copied with Shift+Down
        ("<p>line</p><p><br></p>".to_string(), "line\n", "oline".to_string()),
        ("<p>first</p><p>second</p>".into(), "first\nsecond", "ofirst second".into()),
        ("<ul><li>p</li><li>q <b>r</b></li></ul>".into(), "p\nq r", "op q <b>r</b>".into()),
        (format!("<p>so</p><p>{x2}</p>"), "so\nx^2", format!("oso {x2}")),
        // another table's cells
        ("<table><tr><td>x</td><td>y</td></tr><tr><td>z</td><td>w</td></tr></table>".into(), "x\ty\nz\tw", "ox y z w".into()),
        // plain text (no HTML on the clipboard)
        (String::new(), "a\r\nb\r\n", "oa b".into()),
        (String::new(), "a\tb", "oa b".into()),
    ];
    for (html, text, cell) in cases {
        app.nb.doc = Document::from_html("<table><tr><th>A</th><th>B</th></tr><tr><td>one</td><td>two</td></tr></table>");
        let inside = app.nb.doc.text.find("ne").unwrap();
        app.place_caret(inside);
        frames(&mut app, &ctx, 2, vec![]);
        nb_native::clipboard::write(&html, text);
        app.paste(false);
        frames(&mut app, &ctx, 2, vec![]);
        assert_eq!(app.nb.doc.to_html(), format!("<table><tr><th>A</th><th>B</th></tr><tr><td>{cell}ne</td><td>two</td></tr></table>"), "{html:?} {text:?}");
        // the caret after it
        assert_eq!(app.nb.doc.text.chars().skip(app.caret_and_anchor().0).take(2).collect::<String>(), "ne", "{html:?} {text:?}");
    }
}
