//! Teacher locks (locks.rs): the teacher picks with the keyboard what students may not do on a
//! graph, and the student copy refuses it by every way there is to ask for it. Headless and
//! silent (MATH_NOTEBOOK_TEST=1): no window opens.

use eframe::egui;
use egui::accesskit::{Node, NodeId, Role, Toggled, TreeUpdate};
use nb_native::app::NotebookApp;
use nb_native::locks::Lock;
use nb_native::menus::Cmd;
use nb_native::notebook::Notebook;
use std::collections::HashMap;

fn frames(app: &mut NotebookApp, ctx: &egui::Context, n: usize, events: Vec<egui::Event>) -> (NodeId, HashMap<NodeId, Node>) {
    let mut nodes = HashMap::new();
    let mut focus = None;
    let mut events = Some(events);
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 1400.0))),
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

fn app_with(nb: Notebook, folder: &str) -> (NotebookApp, egui::Context) {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-teacher-locks-{folder}-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(data.join("drafts"));
    app.nb = nb;
    frames(&mut app, &ctx, 2, vec![]);
    (app, ctx)
}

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

/// The caret to the start of line `line`.
fn to_line(app: &mut NotebookApp, ctx: &egui::Context, line: usize) {
    let (s, _) = app.nb.doc.line_range(line);
    app.place_caret(s);
    frames(app, ctx, 2, vec![]);
}

/// The teacher's notebook: two graphs of y = x^2 - 4 (line 1 and line 3), made with Ctrl+G.
fn teacher() -> (NotebookApp, egui::Context) {
    let mut nb = Notebook::new();
    nb.name = "Quiz".into();
    nb.doc = nb_native::doc::Document::from_html(&format!("{}<p>Second</p>{}", eq_line("y = x^{2} - 4"), eq_line("y = x^{2} - 4")));
    let (mut app, ctx) = app_with(nb, "teacher");
    to_line(&mut app, &ctx, 0);
    frames(&mut app, &ctx, 2, tap(egui::Key::G, true, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    assert!(app.graph_mode().is_none());
    let last = app.nb.doc.blocks.len() - 1;
    to_line(&mut app, &ctx, last);
    frames(&mut app, &ctx, 2, tap(egui::Key::G, true, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    assert_eq!(app.nb.graphs.len(), 2, "{}", app.nb.doc.to_html());
    (app, ctx)
}

fn graph_lines(app: &NotebookApp) -> Vec<usize> {
    app.nb.doc.blocks.iter().enumerate().filter(|(_, b)| b.attr("data-graph-id").is_some()).map(|(i, _)| i).collect()
}

/// Tab until the focus is on the check box or button called `name`; returns its node.
fn tab_to(app: &mut NotebookApp, ctx: &egui::Context, name: &str) -> Node {
    for _ in 0..40 {
        let (focus, nodes) = frames(app, ctx, 2, tap(egui::Key::Tab, false, false));
        if let Some(n) = nodes.get(&focus)
            && n.label().as_deref() == Some(name)
        {
            return n.clone();
        }
    }
    panic!("Tab never reached {name}");
}

/// The teacher locks tangent lines, limits, secant lines, the slope and drawing on the first
/// graph with the keyboard only (Tab, Space, Enter), and saves; the second graph stays open.
fn teacher_locks_first_graph() -> (NotebookApp, egui::Context) {
    let (mut app, ctx) = teacher();
    app.run(Cmd::TeacherMode, &ctx);
    let first = graph_lines(&app)[0];
    to_line(&mut app, &ctx, first);
    // the line's own announcement comes after a short pause: heard before the box opens, as when a
    // person does this, and not on top of what the box says
    std::thread::sleep(std::time::Duration::from_millis(150));
    frames(&mut app, &ctx, 1, vec![]);
    app.run(Cmd::StudentGraph, &ctx);
    frames(&mut app, &ctx, 3, vec![]);
    for l in [Lock::Tangent, Lock::Limits, Lock::Secant, Lock::Slope, Lock::Change] {
        let n = tab_to(&mut app, &ctx, l.label());
        // what NVDA reads: "check box, not checked, Lock tangent and normal lines (T)"
        assert_eq!(n.role(), Role::CheckBox, "{}", l.label());
        assert_eq!(n.toggled(), Some(Toggled::False));
        let (focus, nodes) = frames(&mut app, &ctx, 2, tap(egui::Key::Space, false, false));
        assert_eq!(nodes[&focus].toggled(), Some(Toggled::True), "Space checks {}", l.label());
    }
    let save = tab_to(&mut app, &ctx, "Save");
    assert_eq!(save.role(), Role::Button);
    frames(&mut app, &ctx, 3, tap(egui::Key::Enter, false, false));
    assert!(app.status().contains("Locked: slope, limits, tangent lines, secant lines, drawing.") || app.status().contains("Locked: drawing, slope, limits, tangent lines, secant lines."), "{}", app.status());
    (app, ctx)
}

/// The student copy as a file, opened by the student's program.
fn student(app: &NotebookApp, folder: &str) -> (NotebookApp, egui::Context, std::path::PathBuf) {
    let copy = nb_native::teacher::student_copy(&app.nb);
    let dir = std::env::temp_dir().join(format!("nb-native-teacher-locks-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{folder}.mathnb"));
    std::fs::write(&path, copy.to_json()).unwrap();
    let (mut s, ctx) = app_with(Notebook::new(), folder);
    s.open_path(path.clone());
    assert_eq!(s.status(), "Opened Quiz (student copy).");
    (s, ctx, path)
}

fn explore(app: &mut NotebookApp, ctx: &egui::Context, which: usize) {
    let line = graph_lines(app)[which];
    to_line(app, ctx, line);
    frames(app, ctx, 2, tap(egui::Key::G, true, false));
    assert!(app.graph_mode().is_some(), "graph mode: {}", app.status());
}

fn line_count(app: &NotebookApp) -> usize {
    app.graph_mode().unwrap().functions.len()
}

#[test]
fn every_way_to_a_locked_action_is_refused() {
    let (teacher, _) = teacher_locks_first_graph();
    // the teacher's own file keeps the choice as it was made
    let file = teacher.nb.to_json();
    assert!(file.contains(r#""locks":["change","slope","limits","tangent","secant"]"#), "{file}");
    let (mut app, ctx, _) = student(&teacher, "every-way");
    explore(&mut app, &ctx, 0);
    let g = app.graph_mode().unwrap();
    assert!(g.locks.has(Lock::Tangent) && g.locks.has(Lock::Change) && !g.locks.has(Lock::Points));
    let before = line_count(&app);
    let tangent = Lock::Tangent.refusal();
    assert_eq!(tangent, "Your teacher locked tangent lines on this graph.");
    // the key
    frames(&mut app, &ctx, 2, tap(egui::Key::T, false, false));
    assert_eq!(app.status(), tangent);
    frames(&mut app, &ctx, 2, tap(egui::Key::T, false, true));
    assert_eq!(app.status(), tangent, "Shift+T, the normal line");
    // the menu bar's commands
    app.run(Cmd::GraphTangent, &ctx);
    assert_eq!(app.status(), tangent);
    app.run(Cmd::GraphNormal, &ctx);
    assert_eq!(app.status(), tangent);
    app.run(Cmd::GraphSecant, &ctx);
    assert_eq!(app.status(), Lock::Secant.refusal());
    assert!(app.graph_menu_words().is_none(), "no box for the secant's other x");
    app.run(Cmd::GraphLimits, &ctx);
    assert_eq!(app.status(), Lock::Limits.refusal());
    frames(&mut app, &ctx, 2, tap(egui::Key::L, false, false));
    assert_eq!(app.status(), Lock::Limits.refusal());
    app.run(Cmd::GraphSlope, &ctx);
    assert_eq!(app.status(), Lock::Slope.refusal());
    frames(&mut app, &ctx, 2, tap(egui::Key::S, false, false));
    assert_eq!(app.status(), Lock::Slope.refusal());
    app.run(Cmd::GraphSlopeSound, &ctx);
    assert_eq!(app.status(), Lock::Slope.refusal());
    assert!(!app.graph_mode().unwrap().slope_sound);
    // drawing: Ctrl+D in graph mode, and Math > Graph > Draw on the graph
    frames(&mut app, &ctx, 2, tap(egui::Key::D, true, false));
    assert_eq!(app.status(), Lock::Change.refusal());
    assert!(!app.graph_mode().unwrap().editing());
    app.run(Cmd::EditGraph, &ctx);
    assert_eq!(app.status(), Lock::Change.refusal());
    assert!(!app.graph_mode().unwrap().editing());
    // Ctrl+Enter: the menu, its part "Lines", the tangent item
    frames(&mut app, &ctx, 3, tap(egui::Key::Enter, true, false));
    let items = app.graph_menu_words().expect("the graph menu");
    assert!(items.iter().any(|w| w == "Draw on the graph (Ctrl+D), locked by your teacher"), "{items:?}");
    let lines = items.iter().position(|w| w.starts_with("Lines")).unwrap_or_else(|| panic!("{items:?}"));
    for _ in 0..lines {
        frames(&mut app, &ctx, 2, tap(egui::Key::ArrowDown, false, false));
    }
    let (focus, nodes) = frames(&mut app, &ctx, 3, tap(egui::Key::Enter, false, false));
    let part = app.graph_menu_words().expect("the part Lines");
    assert_eq!(part[0], "Add the tangent line here (T), locked by your teacher", "{part:?}");
    assert!(part.iter().any(|w| w == "Add a secant line through this point and another one, locked by your teacher"));
    assert!(part.iter().any(|w| w == "Add a horizontal line, y = a number you type"), "not locked: {part:?}");
    // a locked item is reached by the arrows but unavailable: NVDA says "unavailable", and
    // Enter or Space on it does nothing (the menu stays, nothing is said)
    assert_eq!(nodes[&focus].role(), Role::MenuItem);
    assert!(nodes[&focus].is_disabled(), "the tangent item is unavailable");
    let said = app.status().to_string();
    frames(&mut app, &ctx, 3, tap(egui::Key::Enter, false, false));
    frames(&mut app, &ctx, 3, tap(egui::Key::Space, false, false));
    assert_eq!(app.status(), said, "a locked item cannot be chosen");
    assert_eq!(app.graph_menu_words().as_deref(), Some(&part[..]), "still in the part Lines");
    // the horizontal line is not locked: it is available
    let horizontal = part.iter().position(|w| w.starts_with("Add a horizontal line")).unwrap();
    let mut focus = focus;
    let mut nodes = nodes;
    for _ in 0..horizontal {
        (focus, nodes) = frames(&mut app, &ctx, 2, tap(egui::Key::ArrowDown, false, false));
    }
    assert!(!nodes[&focus].is_disabled(), "{:?}", nodes[&focus].label());
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    assert!(app.graph_menu_words().is_none());
    // nothing was added by any of them; what is not locked still works
    assert_eq!(line_count(&app), before);
    frames(&mut app, &ctx, 2, tap(egui::Key::Period, false, false));
    assert_eq!(app.status(), "crosses the x-axis at x = 2");
    // the second graph has no locks: T works there
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    explore(&mut app, &ctx, 1);
    assert!(app.graph_mode().unwrap().locks.is_empty());
    // and its menu has nothing unavailable
    let (_, nodes) = frames(&mut app, &ctx, 3, tap(egui::Key::Enter, true, false));
    let words = app.graph_menu_words().expect("the second graph's menu");
    assert!(words.iter().all(|w| !w.contains("locked")), "{words:?}");
    assert!(nodes.values().filter(|n| n.role() == Role::MenuItem).all(|n| !n.is_disabled()));
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::T, false, false));
    assert!(app.status().starts_with("Tangent line at x = 0"), "{}", app.status());
}

#[test]
fn the_student_cannot_take_the_locks_off_in_the_program() {
    let (teacher, _) = teacher_locks_first_graph();
    let (mut app, ctx, _) = student(&teacher, "in-program");
    // teacher mode (it would give Graph for students, and a new copy without the locks)
    app.run(Cmd::TeacherMode, &ctx);
    assert_eq!(app.status(), nb_native::locks::NO_TEACHER_MODE);
    assert!(!app.nb.teacher);
    app.run(Cmd::StudentGraph, &ctx);
    assert!(app.status().starts_with("Turn on Teacher mode first"), "{}", app.status());
    // Settings: the slope sound on in Settings does not give the slope back
    app.set_setting_here("slope_sound", serde_json::json!(true));
    explore(&mut app, &ctx, 0);
    assert!(!app.graph_mode().unwrap().slope_sound);
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    // undo after changing the document: still locked
    let last = app.nb.doc.blocks.len() - 1;
    let (_, e) = app.nb.doc.line_range(last);
    app.place_caret(e);
    frames(&mut app, &ctx, 2, vec![egui::Event::Text("x".into())]);
    frames(&mut app, &ctx, 2, tap(egui::Key::Z, true, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::Z, true, false));
    explore(&mut app, &ctx, 0);
    frames(&mut app, &ctx, 2, tap(egui::Key::T, false, false));
    assert_eq!(app.status(), Lock::Tangent.refusal(), "after undo");
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    // the formula is shown, so the student graphs it again (Ctrl+G on the equation): the new
    // graph gets the copy's locks, but it is the student's own to draw on
    to_line(&mut app, &ctx, 0);
    let before = app.nb.graphs.len();
    frames(&mut app, &ctx, 2, tap(egui::Key::G, true, false));
    assert_eq!(app.nb.graphs.len(), before + 1, "{}", app.status());
    let g = app.graph_mode().unwrap();
    assert!(g.locks.has(Lock::Tangent) && g.locks.has(Lock::Limits) && !g.locks.has(Lock::Change), "{:?}", g.locks);
    frames(&mut app, &ctx, 2, tap(egui::Key::T, false, false));
    assert_eq!(app.status(), Lock::Tangent.refusal(), "a graph made again");
    frames(&mut app, &ctx, 2, tap(egui::Key::D, true, false));
    assert!(app.graph_mode().unwrap().editing(), "drawing on it is allowed: {}", app.status());
    frames(&mut app, &ctx, 2, tap(egui::Key::D, true, false));
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    // saved by the student and opened again: the same locks
    let again = Notebook::from_json(&app.nb.to_json()).unwrap();
    assert!(!again.tampered);
    let id = again.doc.blocks[graph_lines(&app)[0]].attr("data-graph-id").unwrap().to_string();
    assert!(again.graph_locks(&id).has(Lock::Tangent));
}

#[test]
fn editing_the_file_by_hand_does_not_unlock_it() {
    let (teacher, _) = teacher_locks_first_graph();
    let (app, _, path) = student(&teacher, "by-hand");
    let text = std::fs::read_to_string(&path).unwrap();
    // nothing in the file says "tangent" or "locks" to delete
    assert!(!text.contains("tangent") && !text.contains("\"locks\""), "{text}");
    let first_id = app.nb.doc.blocks[graph_lines(&app)[0]].attr("data-graph-id").unwrap().to_string();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();

    // 1. the signature changed (or the scrambled text edited): every lock on that graph
    let mut changed = v.clone();
    changed["graphs"][&first_id]["seal"] = serde_json::json!("0000");
    let nb = Notebook::from_json(&changed.to_string()).unwrap();
    assert!(nb.tampered);
    assert_eq!(nb.graph_locks(&first_id), nb_native::locks::Locks::all());
    // and the student hears why when opening it
    std::fs::write(&path, changed.to_string()).unwrap();
    let (mut s, _ctx) = app_with(Notebook::new(), "by-hand-open");
    s.open_path(path.clone());
    assert_eq!(s.status(), format!("Opened Quiz (student copy). {}", nb_native::locks::TAMPERED));

    // 2. the sealed graph replaced by a plain one without locks
    let mut plain = v.clone();
    plain["graphs"][&first_id] = serde_json::to_value(teacher.nb.graph(&teacher.nb.graphs[0].0).unwrap()).unwrap();
    let nb = Notebook::from_json(&plain.to_string()).unwrap();
    assert!(nb.tampered);
    assert_eq!(nb.graph_locks(&first_id), nb_native::locks::Locks::all());

    // 3. the copy's own block taken out: the graph keeps its locks, and teacher mode stays off
    v.as_object_mut().unwrap().remove("studentLocks");
    let nb = Notebook::from_json(&v.to_string()).unwrap();
    assert!(nb.graph_locks(&first_id).has(Lock::Tangent));
    assert!(nb.is_locked_copy());

    // 4. "studentCopy" set to false changes nothing either
    v["studentCopy"] = serde_json::json!(false);
    let nb = Notebook::from_json(&v.to_string()).unwrap();
    assert!(nb.graph_locks(&first_id).has(Lock::Tangent));
}

#[test]
fn the_teacher_preview_has_the_locks_and_every_graph_can_be_locked_at_once() {
    let (mut app, ctx) = teacher_locks_first_graph();
    app.run(Cmd::StudentPreview, &ctx);
    explore(&mut app, &ctx, 0);
    frames(&mut app, &ctx, 2, tap(egui::Key::L, false, false));
    assert_eq!(app.status(), Lock::Limits.refusal(), "the preview is what students get");
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    app.run(Cmd::StudentPreview, &ctx);
    // the teacher's own graphs are not locked
    explore(&mut app, &ctx, 0);
    assert!(app.graph_mode().unwrap().locks.is_empty());
    frames(&mut app, &ctx, 2, tap(egui::Key::Escape, false, false));
    // the second graph's dialog: lock points of interest on every graph
    let second = graph_lines(&app)[1];
    to_line(&mut app, &ctx, second);
    app.run(Cmd::StudentGraph, &ctx);
    frames(&mut app, &ctx, 3, vec![]);
    tab_to(&mut app, &ctx, Lock::Points.label());
    frames(&mut app, &ctx, 2, tap(egui::Key::Space, false, false));
    let every = tab_to(&mut app, &ctx, "Use these locks on every graph in this notebook");
    assert_eq!(every.role(), Role::CheckBox);
    frames(&mut app, &ctx, 2, tap(egui::Key::Space, false, false));
    tab_to(&mut app, &ctx, "Save");
    frames(&mut app, &ctx, 3, tap(egui::Key::Enter, false, false));
    assert!(app.status().ends_with("Locked on every graph: points of interest."), "{}", app.status());
    let (mut s, ctx2, _) = student(&app, "every-graph");
    for which in 0..2 {
        explore(&mut s, &ctx2, which);
        frames(&mut s, &ctx2, 2, tap(egui::Key::Period, false, false));
        assert_eq!(s.status(), Lock::Points.refusal(), "graph {which}");
        frames(&mut s, &ctx2, 2, tap(egui::Key::Escape, false, false));
    }
}
