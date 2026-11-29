//! What the 0.9.0 review found by hand (2026-11-29), each checked here so it cannot come back:
//! all 136 tests passed while these were wrong. Headless and silent (MATH_NOTEBOOK_TEST=1).

use eframe::egui;
use egui::accesskit::{Node, NodeId, Role, TreeUpdate};
use nb_native::app::NotebookApp;
use nb_native::menus::Cmd;
use nb_native::notebook::Notebook;
use std::collections::HashMap;

fn frames(app: &mut NotebookApp, ctx: &egui::Context, n: usize, events: Vec<egui::Event>) -> (NodeId, HashMap<NodeId, Node>) {
    let mut nodes = HashMap::new();
    let mut focus = None;
    let mut events = Some(events);
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))),
            events: events.take().unwrap_or_default(),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear();
        let update: TreeUpdate = out.platform_output.accesskit_update.expect("AccessKit is on");
        focus = Some(update.focus);
        for (id, node) in update.nodes {
            nodes.insert(id, node);
        }
    }
    (focus.unwrap(), nodes)
}

/// A test data folder of its own (settings as on a new computer unless a test sets them).
fn setup(html: &str, folder: &str) -> (NotebookApp, egui::Context) {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-review-fixes-{folder}-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(data.join("drafts"));
    let mut nb = Notebook::new();
    nb.doc = nb_native::doc::Document::from_html(html);
    app.nb = nb;
    frames(&mut app, &ctx, 2, vec![]);
    (app, ctx)
}

/// A key pressed and let go (egui takes a second press without a release as a held key).
fn tap(key: egui::Key, ctrl: bool, shift: bool) -> Vec<egui::Event> {
    let m = egui::Modifiers { ctrl, shift, command: ctrl, ..Default::default() };
    vec![
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m },
        egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: m },
    ]
}

fn eq_line(latex: &str) -> String {
    format!(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="{latex}" data-display="true"></span></p>"#)
}

#[test]
fn a_new_computer_hears_the_status_line() {
    // uia_document and status_speaks were off by default: the words for an equation reached
    // the status line, which did not speak, so a new user heard only typed characters
    let (mut app, ctx) = setup(&format!("<p>Intro</p>{}", eq_line("y = x^{2} - 4")), "fresh");
    frames(&mut app, &ctx, 2, tap(egui::Key::ArrowDown, false, false));
    std::thread::sleep(std::time::Duration::from_millis(150));
    let (_, nodes) = frames(&mut app, &ctx, 3, vec![]);
    let status = nodes.values().find(|n| n.role() == Role::Status).expect("a status line");
    assert_eq!(status.live(), Some(egui::accesskit::Live::Polite));
    let settings = nb_core::settings::load();
    assert_eq!(settings.get("uia_document"), Some(&serde_json::json!(true)));
    assert_eq!(settings.get("status_speaks"), Some(&serde_json::json!(true)));
}

#[test]
fn undo_in_the_student_preview_is_refused() {
    let (mut app, ctx) = setup("<p>Question</p><p>Answer 42</p>", "preview");
    app.run(Cmd::TeacherMode, &ctx);
    frames(&mut app, &ctx, 1, tap(egui::Key::ArrowDown, false, false));
    app.run(Cmd::HideLine, &ctx);
    app.run(Cmd::StudentPreview, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.nb.doc.to_html(), "<p>Question</p>");
    frames(&mut app, &ctx, 2, tap(egui::Key::Z, true, false));
    assert_eq!(app.nb.doc.to_html(), "<p>Question</p>", "the hidden answer came back");
    assert!(app.nb.doc.read_only);
    assert_eq!(app.status(), nb_native::doc::READ_ONLY);
    app.run(Cmd::Redo, &ctx);
    assert_eq!(app.nb.doc.to_html(), "<p>Question</p>");
    app.run(Cmd::StudentPreview, &ctx);
    assert_eq!(app.nb.doc.to_html(), r#"<p>Question</p><p data-teacher="only">Answer 42</p>"#);
    // and undo works again in the teacher's document
    app.run(Cmd::Undo, &ctx);
    assert_eq!(app.nb.doc.to_html(), "<p>Question</p><p>Answer 42</p>");
}

#[test]
fn heights_of_formulas_are_said_to_two_decimals() {
    // worked by hand: x^2 at 0.5 is 0.25, x^3 at 0.75 is 0.421875, x at 0.25 is 0.25
    for (latex, steps, want) in [("y = x^{2}", 2, "x 0.5, y 0.25"), ("y = x^{3}", 3, "x 0.75, y 0.42"), ("y = x", 1, "x 0.25, y 0.25")] {
        let (mut app, ctx) = setup(&eq_line(latex), "heights");
        app.set_setting_here("step", serde_json::json!(0.25));
        frames(&mut app, &ctx, 2, tap(egui::Key::G, true, false));
        for _ in 0..steps {
            frames(&mut app, &ctx, 2, tap(egui::Key::K, false, false));
        }
        frames(&mut app, &ctx, 2, tap(egui::Key::V, false, false));
        assert_eq!(app.status(), want, "{latex}");
    }
}

#[test]
fn a_sentence_stays_plain_text() {
    for line in ["Find the zeros of the function.", "Problem 1", "Answer 42"] {
        let (mut app, ctx) = setup(&format!("<p>{line}</p>"), "words");
        app.run(Cmd::ToEquation, &ctx);
        assert!(app.status().starts_with("Still plain text: \""), "{line}: {}", app.status());
        assert_eq!(app.nb.doc.to_html(), format!("<p>{line}</p>"), "{line}");
    }
    // maths with names in it still becomes an equation
    for line in ["y = sinx + sqrt(x)", "f(x) = theta^2 - ln(x)", "y = 2x + 3", r"\frac{1}{2}x^2 + \text{when } x > 0"] {
        let (mut app, ctx) = setup(&format!("<p>{line}</p>"), "words");
        app.run(Cmd::ToEquation, &ctx);
        assert_eq!(app.status(), "Equation.", "{line}: {}", app.status());
    }
}

#[test]
fn shift_enter_on_an_empty_line_uses_that_line() {
    let (mut app, ctx) = setup(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="x^{2} - 4"></span></p><p><br></p>"#, "copydown");
    frames(&mut app, &ctx, 1, tap(egui::Key::ArrowDown, false, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::Enter, false, true));
    frames(&mut app, &ctx, 3, tap(egui::Key::Enter, false, false));
    assert_eq!(app.nb.doc.blocks.len(), 2, "{}", app.nb.doc.to_html());
    assert_eq!(app.nb.doc.atoms.iter().filter(|a| matches!(a.kind, nb_native::doc::AtomKind::Equation { .. })).count(), 2);
}

#[test]
fn ctrl_shift_z_redoes() {
    let (mut app, ctx) = setup("<p>start</p>", "redo");
    app.run(Cmd::Bold, &ctx);
    app.run(Cmd::Undo, &ctx);
    let undone = app.nb.doc.to_html();
    frames(&mut app, &ctx, 2, tap(egui::Key::Z, true, true));
    assert_eq!(app.status(), "Redo.");
    assert_ne!(app.nb.doc.to_html(), undone);
}

#[test]
fn q_reads_the_question_above_the_graph() {
    let (mut app, ctx) = setup(&format!("<p>Graph the parabola.</p>{}", eq_line("y = x^{2} - 4")), "question");
    frames(&mut app, &ctx, 1, tap(egui::Key::ArrowDown, false, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::G, true, false));
    assert!(app.status().starts_with("Graph mode."), "{}", app.status());
    frames(&mut app, &ctx, 2, tap(egui::Key::Q, false, false));
    assert_eq!(app.status(), "Question: Graph the parabola.");
}

#[test]
fn graph_from_equations_takes_two_functions() {
    let (mut app, ctx) = setup(&eq_line("y = x^{2}"), "graphbox");
    app.run(Cmd::InsertGraph, &ctx);
    frames(&mut app, &ctx, 3, vec![]);
    assert!(app.status().starts_with("Graph from equations."), "{}", app.status());
    let mut events = tap(egui::Key::End, true, false);
    events.extend(tap(egui::Key::Enter, false, false));
    events.push(egui::Event::Text("y = 2x + 3".into()));
    frames(&mut app, &ctx, 2, events);
    frames(&mut app, &ctx, 3, tap(egui::Key::Enter, true, false));
    let html = app.nb.doc.to_html();
    assert!(html.contains(r#"<p class="graph-line""#), "{html}\n{}", app.status());
    let (_, g) = app.nb.graphs.iter().next().expect("a graph");
    assert_eq!(g["functions"].as_array().map(|f| f.len()), Some(2), "{g}");
    // worked by hand: x^2 = 2x + 3 at x = 3 and x = -1
    println!("{}", app.status());
    // a line that is not maths says which line
    app.run(Cmd::InsertGraph, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, vec![egui::Event::Text("y = (".into())]);
    frames(&mut app, &ctx, 3, tap(egui::Key::Enter, true, false));
    assert!(app.status().starts_with("Line 1:"), "{}", app.status());
}

#[test]
fn the_lessons_keep_the_focus_on_a_button() {
    let (mut app, ctx) = setup("<p>x</p>", "lessons");
    app.run(Cmd::SoundGuide, &ctx);
    frames(&mut app, &ctx, 3, vec![]);
    let (focus, nodes) = frames(&mut app, &ctx, 3, tap(egui::Key::Enter, false, false));
    assert!(app.status().starts_with("Lesson 1 of 11"), "{}", app.status());
    assert_eq!(nodes[&focus].label(), Some("Play"), "the focus after Start the lessons");
}

#[test]
fn a_comment_stays_words_beside_the_equation() {
    let (mut app, ctx) = setup("<p>y = x^2 # the parabola</p>", "comment");
    app.run(Cmd::ToEquation, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.status(), "Equation.");
    let html = app.nb.doc.to_html();
    assert!(html.contains(r#"data-latex="y = x^{2}""#) && html.ends_with("# the parabola</p>"), "{html}");
}

#[test]
fn a_student_copy_with_its_formula_hidden_says_exact_heights() {
    // the student's curve is known by its points, made from the formula: x^2 at 0.5 is 0.25
    let (mut app, ctx) = setup(&eq_line("y = x^{2}"), "student-heights");
    app.set_setting_here("step", serde_json::json!(0.25));
    frames(&mut app, &ctx, 2, tap(egui::Key::G, true, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    app.nb.graphs[0].1["student"] = serde_json::json!({"hideFormula": true, "hide": []});
    app.run(Cmd::TeacherMode, &ctx);
    app.run(Cmd::StudentPreview, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    assert!(!app.nb.doc.to_html().contains("data-latex=\"y = x^{2}\""), "the formula is hidden");
    frames(&mut app, &ctx, 2, tap(egui::Key::ArrowDown, false, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::Enter, false, false));
    assert!(app.status().starts_with("Graph mode."), "{}", app.status());
    frames(&mut app, &ctx, 2, tap(egui::Key::Home, false, false));
    // from x = -5 (or wherever it starts) to 0.5 by steps of 0.25
    let start: f64 = app.status().split(',').next().unwrap().trim_start_matches("x ").replace("minus ", "-").parse().expect("x at Home");
    let steps = ((0.5 - start) / 0.25).round() as usize;
    for _ in 0..steps {
        frames(&mut app, &ctx, 1, tap(egui::Key::K, false, false));
    }
    frames(&mut app, &ctx, 2, tap(egui::Key::V, false, false));
    assert_eq!(app.status(), "x 0.5, y 0.25");
}
