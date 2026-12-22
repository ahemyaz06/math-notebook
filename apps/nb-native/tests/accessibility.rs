//! What NVDA gets: the window's accessibility tree (AccessKit, which Windows serves as UI
//! Automation), checked by script with no window open. Equations must be maths objects named in
//! words, the document an edit field called "Document", the status line silent unless asked to speak.
//!
//! Run with MATH_NOTEBOOK_TEST=1 (silent). Add MATH_NOTEBOOK_TEST_MATHCAT=1 to have the names in
//! MathCAT's words (NVDA's rules); otherwise they are the typed form.

use eframe::egui;
use egui::accesskit::{Node, NodeId, Role, TreeUpdate};
use nb_native::app::NotebookApp;
use nb_native::notebook::Notebook;
use std::collections::HashMap;

fn frames(app: &mut NotebookApp, ctx: &egui::Context, n: usize, events: Vec<egui::Event>) -> HashMap<NodeId, Node> {
    let mut nodes = HashMap::new();
    let mut events = Some(events);
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))),
            events: events.take().unwrap_or_default(),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear(); // no screen to draw on
        let update: TreeUpdate = out.platform_output.accesskit_update.expect("AccessKit is on");
        for (id, node) in update.nodes {
            nodes.insert(id, node);
        }
    }
    nodes
}

fn setup(html: &str) -> (NotebookApp, egui::Context) {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    // drafts and settings go to a test folder, never the real data folder
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", std::env::temp_dir().join("nb-native-ui-tests")) };
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    let mut nb = Notebook::new();
    nb.doc = nb_native::doc::Document::from_html(html);
    app.nb = nb;
    (app, ctx)
}

const SAMPLE: &str = r#"<h1>q2</h1><p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = \frac{2x}{x^{2} + 1}" data-display="true"></span></p><p>and <span class="eq" contenteditable="false" data-latex="x = 0"></span> here</p>"#;

#[test]
fn equations_are_maths_objects_with_spoken_names() {
    let (mut app, ctx) = setup(SAMPLE);
    let mathcat = std::env::var("MATH_NOTEBOOK_TEST_MATHCAT").as_deref() == Ok("1");
    // a few frames: fonts, layout, and (with MathCAT) the words fetched in the background
    let mut nodes = frames(&mut app, &ctx, 3, vec![]);
    if mathcat {
        std::thread::sleep(std::time::Duration::from_secs(3));
        nodes.extend(frames(&mut app, &ctx, 2, vec![]));
    }
    let maths: Vec<&Node> = nodes.values().filter(|n| n.role() == Role::Math).collect();
    assert_eq!(maths.len(), 2, "one maths object per equation");
    let names: Vec<String> = maths.iter().map(|n| n.label().unwrap_or_default().to_string()).collect();
    eprintln!("equation names: {names:?}");
    if mathcat {
        assert!(names.iter().any(|n| n.contains("over") || n.contains("fraction")), "MathCAT's words: {names:?}");
    } else {
        assert!(names.contains(&"Equation: y = (2x)/(x^2 + 1)".to_string()), "{names:?}");
        assert!(names.contains(&"Equation: x = 0".to_string()), "{names:?}");
    }
    // the document is a multi-line edit field named Document, with the text NVDA reads
    let doc = nodes.values().find(|n| n.role() == Role::MultilineTextInput).expect("the document");
    assert_eq!(doc.label(), Some("Document"));
    // its lines are text runs: the heading's text is there
    let runs: Vec<&str> = nodes.values().filter(|n| n.role() == Role::TextRun).filter_map(|n| n.value()).collect();
    assert!(runs.iter().any(|r| r.starts_with("q2")), "{runs:?}");
    // the status line speaks (on by default: off, a new user would hear nothing of the
    // equations' words); turned off in Settings it is quiet, and F6 or NVDA+End reads it
    let status = nodes.values().find(|n| n.role() == Role::Status).expect("status line");
    assert_eq!(status.live(), Some(egui::accesskit::Live::Polite));
    app.set_setting_here("status_speaks", serde_json::json!(false));
    let nodes = frames(&mut app, &ctx, 2, vec![]);
    let status = nodes.values().find(|n| n.role() == Role::Status).expect("status line");
    assert_eq!(status.live(), Some(egui::accesskit::Live::Off));
}

#[test]
fn coming_to_an_equation_says_it() {
    let (mut app, ctx) = setup(SAMPLE);
    frames(&mut app, &ctx, 2, vec![]);
    // Down arrow: from the heading to the equation line
    let down = egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    frames(&mut app, &ctx, 1, vec![down]);
    std::thread::sleep(std::time::Duration::from_millis(150)); // the pause before it is said
    frames(&mut app, &ctx, 1, vec![]);
    assert!(app.status().contains("y = (2x)/(x^2 + 1)") || app.status().contains("over"), "said: {}", app.status());
}

#[test]
fn menu_keys_work_from_the_document() {
    let (mut app, ctx) = setup("<p>x^2 + 1</p>");
    frames(&mut app, &ctx, 2, vec![]);
    // Ctrl+Shift+E: the line becomes an equation
    let key = egui::Event::Key {
        key: egui::Key::E,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers { ctrl: true, shift: true, command: true, ..Default::default() },
    };
    frames(&mut app, &ctx, 2, vec![key.clone()]);
    assert_eq!(
        app.nb.doc.to_html(),
        r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="x^{2} + 1" data-display="true"></span></p>"#
    );
    assert_eq!(app.status(), "Equation.", "it says what the line is now, in short words");
    // Ctrl+Shift+E again: plain text again, and it says so
    frames(&mut app, &ctx, 2, vec![key.clone()]);
    assert_eq!(app.status(), "Plain text.");
    assert!(!app.nb.doc.to_html().contains("class=\"eq\""), "{}", app.nb.doc.to_html());
    frames(&mut app, &ctx, 2, vec![key]);
    assert_eq!(app.status(), "Equation.");
    // Ctrl+Z takes it back
    frames(&mut app, &ctx, 1, vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, ..Default::default() } }]);
    frames(&mut app, &ctx, 1, vec![egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, ..Default::default() } }]);
    let undo = egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, ..Default::default() } };
    frames(&mut app, &ctx, 1, vec![undo]);
    assert_eq!(app.nb.doc.to_html(), "<p>x^2 + 1</p>");
}

#[test]
fn an_equation_in_a_sentence_goes_to_latex_and_back() {
    // Ctrl+L on an equation inside a sentence, then Ctrl+Shift+E: only that piece goes back,
    // not the whole sentence (whose colon would not read as maths)
    use nb_native::menus::Cmd;
    let eq = r#"<span class="eq" contenteditable="false" data-latex="\pi r^{2}"></span>"#;
    let start = format!("<p>Greek: {eq}, and more.</p><p>Version 2.5.1, pages 3-4.</p>");
    let (mut app, ctx) = setup(&start);
    frames(&mut app, &ctx, 2, vec![]);
    let right = egui::Event::Key { key: egui::Key::ArrowRight, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    for _ in 0.."Greek: ".len() {
        frames(&mut app, &ctx, 1, vec![right.clone()]);
    }
    app.run(Cmd::ToLatexText, &ctx);
    frames(&mut app, &ctx, 1, vec![]);
    assert_eq!(app.status(), "LaTeX.");
    assert_eq!(app.nb.doc.to_html(), r"<p>Greek: \pi r^{2}, and more.</p><p>Version 2.5.1, pages 3-4.</p>");
    app.run(Cmd::ToEquation, &ctx);
    frames(&mut app, &ctx, 1, vec![]);
    assert_eq!(app.status(), "Equation.");
    assert_eq!(app.nb.doc.to_html(), start, "the same equation, in the same place in the sentence");
    // again: the equation at the cursor becomes its typed form, and comes back
    app.run(Cmd::ToEquation, &ctx);
    frames(&mut app, &ctx, 1, vec![]);
    assert_eq!(app.status(), "Plain text.");
    assert_eq!(app.nb.doc.to_html(), "<p>Greek: pi r^2, and more.</p><p>Version 2.5.1, pages 3-4.</p>");
    app.run(Cmd::ToEquation, &ctx);
    frames(&mut app, &ctx, 1, vec![]);
    assert_eq!(app.status(), "Equation.");
    assert_eq!(app.nb.doc.to_html(), start);
    // a line of words that is not maths stays as it is, and says so first
    let down = egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    frames(&mut app, &ctx, 1, vec![down]);
    app.run(Cmd::ToEquation, &ctx);
    frames(&mut app, &ctx, 1, vec![]);
    // (its first word is found before its 2.5.1: a sentence is never maths)
    assert_eq!(app.status(), "Still plain text: \"Version\" is a word, not maths. To multiply letters, put spaces or * between them.");
    assert_eq!(app.nb.doc.to_html(), start);
}

#[test]
fn a_whole_line_of_latex_becomes_its_equation() {
    // Ctrl+L on a line of its own, then Ctrl+Shift+E: it was read as typed maths and refused
    // with "Unexpected \"
    use nb_native::menus::Cmd;
    // (here typed in, so nothing was remembered from Ctrl+L: the whole line is read)
    let (mut app, ctx) = setup(r"<p>\frac{1}{x^{2}} = \sqrt{x}</p><p>Two in a row: a^{2} + b^{2}</p>");
    frames(&mut app, &ctx, 2, vec![]);
    app.run(Cmd::ToEquation, &ctx);
    frames(&mut app, &ctx, 1, vec![]);
    assert_eq!(app.status(), "Equation.");
    let eq_line = r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="\frac{1}{x^{2}} = \sqrt{x}" data-display="true"></span></p>"#;
    assert_eq!(app.nb.doc.to_html(), format!(r"{eq_line}<p>Two in a row: a^{{2}} + b^{{2}}</p>"));
    // a sentence with LaTeX in it does not become one long equation
    let down = egui::Event::Key { key: egui::Key::ArrowDown, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    frames(&mut app, &ctx, 1, vec![down]);
    app.run(Cmd::ToEquation, &ctx);
    frames(&mut app, &ctx, 1, vec![]);
    assert_eq!(app.status(), r#"Still plain text: Unexpected ":"."#);
    assert_eq!(app.nb.doc.to_html(), format!(r"{eq_line}<p>Two in a row: a^{{2}} + b^{{2}}</p>"));
}

#[test]
fn graph_mode_from_an_equation() {
    let (mut app, ctx) = setup(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = x^{2} - 4" data-display="true"></span></p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    let ctrl_g = egui::Event::Key { key: egui::Key::G, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, ..Default::default() } };
    let nodes = frames(&mut app, &ctx, 2, vec![ctrl_g]);
    assert!(app.status().starts_with("Graph mode. y = x^2 - 4."), "{}", app.status());
    assert!(app.nb.doc.to_html().contains(r#"<p class="graph-line" data-graph-id=""#));
    assert!(nodes.values().any(|n| n.role() == Role::Application && n.label() == Some("Graph of y = x^2 - 4")));
    // period: to the next point of interest
    let k = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    frames(&mut app, &ctx, 1, vec![k(egui::Key::Period)]);
    assert_eq!(app.status(), "crosses the x-axis at x = 2");
    frames(&mut app, &ctx, 1, vec![k(egui::Key::Escape)]);
    assert_eq!(app.status(), "Back to the document.");
}

#[test]
fn unsaved_work_comes_back_after_a_crash() {
    let dir = std::env::temp_dir().join(format!("nb-native-crash-{}", std::process::id()));
    let (mut app, ctx) = setup("<p>start</p>");
    app.use_drafts_folder(dir.join("recovery"));
    frames(&mut app, &ctx, 3, vec![]);
    frames(&mut app, &ctx, 1, vec![egui::Event::Text(" more".into())]);
    std::thread::sleep(std::time::Duration::from_millis(1700)); // the pause before a draft
    frames(&mut app, &ctx, 1, vec![]);
    // the program "stops" here; a new one, as a different process would, finds the draft
    let file = std::fs::read_dir(dir.join("recovery")).unwrap().flatten().next().expect("a draft file").path();
    let draft: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert!(draft["content"].as_str().unwrap().contains("recovery-caret-"), "the caret is kept");
    // a new program cannot take a running program's draft; rename it as if that one had stopped
    let stopped = dir.join("recovery").join(format!("4294967-{}.json", &file.file_stem().unwrap().to_string_lossy()[file.file_stem().unwrap().to_string_lossy().find('-').unwrap() + 1..]));
    std::fs::rename(&file, &stopped).unwrap();
    let ctx2 = egui::Context::default();
    ctx2.enable_accesskit();
    let mut again = NotebookApp::new(None);
    again.use_drafts_folder(dir.join("recovery"));
    frames(&mut again, &ctx2, 3, vec![]);
    assert!(again.status().starts_with("Recover unsaved work."), "{}", again.status());
    frames(&mut again, &ctx2, 1, vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    frames(&mut again, &ctx2, 1, vec![]);
    assert_eq!(again.status(), "Recovered Untitled. Press Ctrl+S to save it as a notebook.");
    assert!(again.nb.doc.text.contains("more"), "{}", again.nb.doc.text);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tangent_line_written_into_the_document() {
    let (mut app, ctx) = setup(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = x^{2}" data-display="true"></span></p><p>after</p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    frames(&mut app, &ctx, 2, vec![key(egui::Key::G, ctrl)]);
    // K twice: x = 1 (y = 1, slope 2): the tangent is y = 2x - 1
    frames(&mut app, &ctx, 1, vec![key(egui::Key::K, Default::default()), key(egui::Key::K, Default::default())]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::T, Default::default())]);
    assert!(app.status().starts_with("Tangent line at x = 1, where y is 1: y = 2x minus 1."), "{}", app.status());
    frames(&mut app, &ctx, 1, vec![key(egui::Key::E, Default::default())]);
    assert!(app.status().starts_with("Written in the document under the graph: Tangent line to y = x^2 at x = 1: y = 2x - 1."), "{}", app.status());
    let html = app.nb.doc.to_html();
    let graph_at = html.find("graph-line").unwrap();
    let written = html.find(r#"<p>Tangent line to y = x^2 at x = 1: <span class="eq" contenteditable="false" data-latex="y = 2x - 1"></span></p>"#).expect(&html);
    assert!(written > graph_at && written < html.find("<p>after</p>").unwrap(), "under the graph, before the next line");
    // Ctrl+Enter: the graph menu, not a page break
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Enter, ctrl)]);
    assert!(app.status().starts_with("Graph menu, on y = x^2 at x 1, y 1"), "{}", app.status());
    assert!(!app.nb.doc.to_html().contains("page-break"));
}

#[test]
fn teacher_mode_and_the_student_preview() {
    let (mut app, ctx) = setup("<p>Question</p><p>Answer 42</p>");
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let ctrl_shift = egui::Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
    let down = key(egui::Key::ArrowDown, Default::default());
    frames(&mut app, &ctx, 1, vec![down]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F9, ctrl_shift)]);
    assert_eq!(app.status(), "Turn on Teacher mode first: Tools, Teacher, Teacher mode.");
    app.run(nb_native::menus::Cmd::TeacherMode, &ctx);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F9, ctrl_shift)]);
    assert_eq!(app.status(), "This line hidden from students: it is left out of the student copy.");
    app.run(nb_native::menus::Cmd::StudentPreview, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.nb.doc.to_html(), "<p>Question</p>", "students do not get the answer");
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("x".into())]);
    assert!(app.status().starts_with("Student preview: it cannot be edited."), "{}", app.status());
    app.run(nb_native::menus::Cmd::StudentPreview, &ctx);
    assert_eq!(app.nb.doc.to_html(), r#"<p>Question</p><p data-teacher="only">Answer 42</p>"#);
    assert!(app.nb.teacher && app.nb.to_json().contains("\"teacher\":true"));
}

#[test]
fn f9_checks_a_line_and_f8_finds_review_notes() {
    let eq = |l: &str| format!(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="{l}" data-display="true"></span></p>"#);
    let html = format!("<p>Work</p>{}{}<p>= (x - 2)(x - 2)</p><p class=\"warned\" data-warning=\"[&quot;Page 2 could not be read.&quot;]\">Page 2 could not be converted.</p>", eq("x^{2} - 4"), eq("(x - 2)(x + 2)"));
    let (mut app, ctx) = setup(&html);
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let down = key(egui::Key::ArrowDown, Default::default());
    frames(&mut app, &ctx, 1, vec![down.clone(), down.clone()]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F9, Default::default())]);
    assert_eq!(app.status(), "Same as the line above.");
    frames(&mut app, &ctx, 1, vec![down]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F9, Default::default())]);
    assert_eq!(app.status(), "Not equal to the line above. At x = 1.7 the line above is minus 1.11 and this line is 0.09.");
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F8, Default::default())]);
    assert_eq!(app.status(), "Review note 1 of 1: Page 2 could not be read. The line reads: Page 2 could not be converted.");
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F8, Default::default())]);
    assert_eq!(app.status(), "No more review notes below.");
}

/// The usual way to write a substitution, typed line by line: the integral in u goes on from the
/// integral in x, not from the lines that say what u is.
#[test]
fn f9_follows_a_substitution() {
    let (mut app, ctx) = setup("<p><br></p>");
    frames(&mut app, &ctx, 2, vec![]);
    let press = |key, modifiers: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let ctrl_shift = egui::Modifiers { ctrl: true, command: true, shift: true, ..Default::default() };
    let mut heard = |line: &str| {
        frames(&mut app, &ctx, 1, vec![egui::Event::Text(line.into())]);
        frames(&mut app, &ctx, 1, vec![press(egui::Key::E, ctrl_shift)]);
        assert_eq!(app.status(), "Equation.", "{line}");
        frames(&mut app, &ctx, 1, vec![press(egui::Key::F9, Default::default())]);
        let said = app.status().to_string();
        frames(&mut app, &ctx, 1, vec![press(egui::Key::Enter, Default::default())]);
        said
    };
    heard("int 2x cos(x^2) dx");
    assert_eq!(heard("u = x^2"), "This line names u, so it is not compared with the line above.");
    heard("du = 2x dx");
    assert_eq!(heard("int cos u du"), "With u written above: same as the line before it.");
    assert_eq!(heard("sin u + C"), "Same as the line above.");
    assert_eq!(heard("sin(x^2) + C"), "Same as the line above.");
}

#[test]
fn importing_a_tex_file() {
    let (mut app, ctx) = setup("<p><br></p>");
    frames(&mut app, &ctx, 2, vec![]);
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/homework.tex");
    app.import_tex(&file);
    frames(&mut app, &ctx, 1, vec![]);
    assert!(app.status().starts_with("Imported homework.tex: "), "{}", app.status());
    assert_eq!(app.nb.name, "course Homework 5: Continuity");
    assert!(app.nb.doc.blocks.iter().any(|b| b.heading_level() == Some(1)));
    assert!(app.nb.doc.equations().count() > 5);
}

#[test]
fn spelling_with_the_windows_spell_checker() {
    if !nb_core::spelling::available() {
        eprintln!("the Windows spell checker is not here: skipped");
        return;
    }
    // "teh" is a mistake; "sin" and the equation are maths, never mistakes
    let (mut app, ctx) = setup(r#"<p>We take teh sin of <span class="eq" contenteditable="false" data-latex="x"></span> here.</p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F7, egui::Modifiers { alt: true, ..Default::default() })]);
    assert!(app.status().starts_with("Not in the dictionary: teh. Suggestions: the"), "{}", app.status());
    // F7: the box, Enter changes it to the first suggestion
    frames(&mut app, &ctx, 1, vec![key(egui::Key::Home, Default::default())]);
    frames(&mut app, &ctx, 2, vec![key(egui::Key::F7, Default::default())]);
    assert!(app.status().starts_with("Spelling. Not in the dictionary: teh. In: We take teh sin of"), "{}", app.status());
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Enter, Default::default())]);
    assert_eq!(app.status(), "The spelling check is complete.");
    assert!(app.nb.doc.text.starts_with("We take the sin of"), "{}", app.nb.doc.text);
}

#[test]
fn a_table_from_the_menu() {
    let (mut app, ctx) = setup("<p>Values</p>");
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let end = key(egui::Key::End, Default::default());
    frames(&mut app, &ctx, 1, vec![end]);
    app.run(nb_native::menus::Cmd::InsertTable, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    // 2 columns and 3 rows are the old app's first numbers: Enter inserts
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Enter, Default::default())]);
    assert_eq!(app.status(), "Table with 2 columns and 3 rows, the first row is the header. You are in the first cell. Tab moves to the next cell.");
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("x".into())]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::Tab, Default::default())]);
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("f(x)".into())]);
    assert!(app.nb.doc.to_html().contains(r#"<tr><th scope="col">x</th><th scope="col">f(x)</th></tr>"#), "{}", app.nb.doc.to_html());
    std::thread::sleep(std::time::Duration::from_millis(120));
    frames(&mut app, &ctx, 1, vec![key(egui::Key::Tab, Default::default())]);
    std::thread::sleep(std::time::Duration::from_millis(120));
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.status(), "row 2, column 1, blank");
    app.run(nb_native::menus::Cmd::TableAddColumn, &ctx);
    assert_eq!(app.status(), "Column added to the right; you are in column 2.");
    app.run(nb_native::menus::Cmd::TableDelete, &ctx);
    assert_eq!(app.nb.doc.to_html(), "<p>Values</p><p><br></p>");
}

#[test]
fn f4_hides_and_shows_a_graph_description() {
    let (mut app, ctx) = setup(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = x^{2} - 4" data-display="true"></span></p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    app.run(nb_native::menus::Cmd::InsertGraph, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    // the box starts with the line's equation: Ctrl+Enter makes its graph
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Enter, egui::Modifiers { ctrl: true, command: true, ..Default::default() })]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F4, Default::default())]);
    assert_eq!(app.status(), "Description hidden. F4 shows it again.");
    let html = app.nb.doc.to_html();
    assert!(html.contains(r#"data-short="true">Graph: Description: y = x^2 - 4: starts at the left edge, goes down across the x-axis at x = minus 2 to a valley at 0, minus 4, on the y-axis; goes up across the x-axis at x = 2 to the right edge. The rest of the description is hidden; F4 shows it. Press Enter to explore it by sound.</p>"#), "{html}");
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F4, Default::default())]);
    assert!(app.status().starts_with("Description shown. y = x^2 - 4: starts at the left edge"), "{}", app.status());
    assert!(!app.nb.doc.to_html().contains("data-short"));
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F4, egui::Modifiers { shift: true, ..Default::default() })]);
    assert_eq!(app.status(), "Descriptions hidden for 1 graph. Shift+F4 shows them again.");
}

#[test]
fn the_interval_box_and_the_convert_window() {
    let (mut app, ctx) = setup(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = \sin x" data-display="true"></span></p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let ctrl_shift = egui::Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
    frames(&mut app, &ctx, 2, vec![key(egui::Key::D, ctrl_shift)]);
    assert_eq!(app.status(), "Interval. For the equation y = sin x. Interval for x: none");
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("0 to 2pi".into())]);
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Enter, Default::default())]);
    assert_eq!(app.status(), "Equation: y = sin x, x in [0, 2 pi]. Ctrl+G graphs it on this interval.");
    assert!(app.nb.doc.to_html().contains(r#"data-latex="y = \sin x, \quad x \in [0, 2\pi]""#), "{}", app.nb.doc.to_html());
    // the convert window: plain text in, LaTeX out, inserted as an equation
    let end = key(egui::Key::End, egui::Modifiers { ctrl: true, command: true, ..Default::default() });
    frames(&mut app, &ctx, 1, vec![end]);
    frames(&mut app, &ctx, 1, vec![egui::Event::Text(" ".into())]);
    frames(&mut app, &ctx, 2, vec![key(egui::Key::M, ctrl_shift)]);
    assert!(app.status().starts_with("Convert math."), "{}", app.status());
    frames(&mut app, &ctx, 2, vec![egui::Event::Text("x^2/2".into())]);
    std::thread::sleep(std::time::Duration::from_millis(650));
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.status(), r"\frac{x^{2}}{2}", "the result is said");
    app.run(nb_native::menus::Cmd::ConvertMath, &ctx); // (a second window is not opened over the first)
    frames(&mut app, &ctx, 1, vec![]);
}

#[test]
fn a_graph_to_draw_on() {
    let (mut app, ctx) = setup("<p>Sketch:</p><p><br></p>");
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let none = egui::Modifiers::default();
    let down = key(egui::Key::ArrowDown, none);
    frames(&mut app, &ctx, 1, vec![down]);
    // Ctrl+Shift+G: the blank line becomes an empty graph, open and ready to draw on
    let ctrl_shift = egui::Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
    frames(&mut app, &ctx, 2, vec![key(egui::Key::G, ctrl_shift)]);
    assert!(app.status().starts_with("Editing on. Arrow keys move, Enter puts a point"), "{}", app.status());
    assert!(app.nb.doc.to_html().contains("Graph: Description: Empty graph, ready to draw on."), "{}", app.nb.doc.to_html());
    // a point at (1, 2): right, up, up (step 0.5 is the setting's default)
    let right = key(egui::Key::ArrowRight, none);
    let up = key(egui::Key::ArrowUp, none);
    frames(&mut app, &ctx, 1, vec![right.clone(), right, up.clone(), up.clone(), up.clone(), up]);
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Enter, none)]);
    assert_eq!(app.status(), "Point at 1, 2. Move and press Enter again: a line will join the two points.");
    // M: the drawing menu, with the point's own commands first
    frames(&mut app, &ctx, 2, vec![key(egui::Key::M, none)]);
    assert_eq!(app.status(), "Point at 1, 2, a single dot");
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Escape, none)]);
    // Escape leaves graph mode: the graph line says what is drawn, and the notebook keeps the point
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Escape, none)]);
    let html = app.nb.doc.to_html();
    assert!(html.contains("Graph: Description: f(x), drawn: solid dot at 1, 2. Shown for x from minus 5 to 5 and y from minus 5 to 5. Press Enter to explore it by sound."), "{html}");
    let saved = serde_json::to_string(&app.nb.graphs[0].1["drawings"]).unwrap();
    assert_eq!(saved, r#"[{"name":"f","pieces":[{"points":[{"x":1,"y":2}]}]}]"#);
}

#[test]
fn the_user_guide_and_the_sound_guide() {
    let (mut app, ctx) = setup("<p>x</p>");
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let none = egui::Modifiers::default();
    app.run(nb_native::menus::Cmd::UserGuide, &ctx);
    frames(&mut app, &ctx, 3, vec![]);
    assert!(app.status().starts_with("Math Notebook user guide. H and Shift+H go from heading to heading"), "{}", app.status());
    // H: the next heading, said with its level
    frames(&mut app, &ctx, 2, vec![key(egui::Key::H, none)]);
    assert_eq!(app.status(), "Heading level 2, Contents");
    // the first line of Contents is a link: Enter goes to that part
    frames(&mut app, &ctx, 2, vec![key(egui::Key::ArrowDown, none)]);
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Enter, none)]);
    assert_eq!(app.status(), "Heading level 2, Start here: your first ten minutes");
    // Shift+H back to Contents; typing changes nothing
    frames(&mut app, &ctx, 2, vec![key(egui::Key::H, egui::Modifiers { shift: true, ..Default::default() }), egui::Event::Text("zz".into())]);
    assert_eq!(app.status(), "Heading level 2, Contents");
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Escape, none)]);
    // the sound guide: the first lesson
    app.run(nb_native::menus::Cmd::SoundGuide, &ctx);
    frames(&mut app, &ctx, 3, vec![]);
    assert!(app.status().starts_with("Sound guide."), "{}", app.status());
    frames(&mut app, &ctx, 3, vec![key(egui::Key::Enter, none)]);
    assert!(app.status().starts_with("Lesson 1 of 11: Higher and lower."), "{}", app.status());
    frames(&mut app, &ctx, 2, vec![key(egui::Key::Escape, none)]);
}

/// The node that has the focus after a frame with these events, and all nodes.
#[test]
fn settings_come_in_four_named_groups() {
    // Reading, Writing, PDFs and Graph sound, each a group a screen
    // reader names as Tab goes into it; the first choice has the focus
    let (mut app, ctx) = setup("<p>x</p>");
    frames(&mut app, &ctx, 2, vec![]);
    let open = egui::Event::Key { key: egui::Key::Comma, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, ..Default::default() } };
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![open]);
    let groups: Vec<&str> = nodes.values().filter(|n| n.role() == Role::Group).filter_map(|n| n.label()).collect();
    for name in ["Reading", "Writing", "PDFs", "Graph sound"] {
        assert!(groups.contains(&name), "{name} not among {groups:?}");
    }
    assert_eq!(nodes[&focus].label(), Some("Say equations when the cursor reaches them"));
    for choice in ["Read graphs in pictures", "Check each equation by typesetting it again", "Check each line as I type", "Slope sound"] {
        assert!(nodes.values().any(|n| n.role() == Role::CheckBox && n.label() == Some(choice)), "{choice} is missing");
    }
}

#[test]
fn nvda_finds_the_status_line_at_the_bottom_left_corner_without_an_add_on() {
    // NVDA+End with no add-on (NVDA's api.getStatusBar): the element at the window's bottom-left
    // corner, or one of its parents, must be a status bar. So the window's root element has the
    // window's inside as its box, and the status line is the only element at that corner.
    let (mut app, ctx) = setup("<p>x</p>");
    let nodes = frames(&mut app, &ctx, 3, vec![]);
    let root = nodes[&egui::accesskit_root_id().accesskit_id()].bounds().expect("the window's root element has a box");
    assert_eq!((root.x0, root.y0, root.x1, root.y1), (0.0, 0.0, 1000.0, 760.0), "the window's inside, in points");
    let corner = (root.x0 + 0.5, root.y1 - 0.5);
    let here: Vec<&Node> = nodes
        .iter()
        .filter(|(id, _)| **id != egui::accesskit_root_id().accesskit_id())
        .map(|(_, n)| n)
        .filter(|n| n.bounds().is_some_and(|b| b.x0 <= corner.0 && corner.0 < b.x1 && b.y0 <= corner.1 && corner.1 < b.y1))
        .collect();
    assert_eq!(here.len(), 1, "one element at the corner: {:?}", here.iter().map(|n| n.role()).collect::<Vec<_>>());
    assert_eq!(here[0].role(), Role::Status, "and it is the status line");
}

fn focus_after(app: &mut NotebookApp, ctx: &egui::Context, events: Vec<egui::Event>) -> (NodeId, HashMap<NodeId, Node>) {
    let mut nodes = HashMap::new();
    let mut focus = None;
    let mut events = Some(events);
    for _ in 0..3 {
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

#[test]
fn f6_goes_to_the_toolbar_the_status_line_and_back() {
    let (mut app, ctx) = setup("<p>x</p>");
    frames(&mut app, &ctx, 3, vec![]);
    app.say("Saved notes.mathnb.");
    let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::default() };
    // F6: the toolbar, at its first control (the paragraph style)
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![key(egui::Key::F6)]);
    assert_eq!(nodes[&focus].role(), Role::ComboBox, "F6: the toolbar's style box");
    assert_eq!(nodes[&focus].label(), Some("Paragraph style"));
    assert_eq!(nodes[&focus].value(), Some("Normal text"));
    // Right: Bold, a button that says whether it is pressed
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![key(egui::Key::ArrowRight)]);
    assert_eq!(nodes[&focus].label(), Some("Bold"));
    assert_eq!(nodes[&focus].toggled(), Some(egui::accesskit::Toggled::False));
    // End: the last button, Check line; Home: back to the style box
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![key(egui::Key::End)]);
    assert_eq!(nodes[&focus].label(), Some("Check line"));
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![key(egui::Key::Home)]);
    assert_eq!(nodes[&focus].label(), Some("Paragraph style"));
    // Down in the style box: the line becomes Heading 1
    focus_after(&mut app, &ctx, vec![key(egui::Key::ArrowDown)]);
    assert!(app.nb.doc.to_html().starts_with("<h1>x</h1>"), "{}", app.nb.doc.to_html());
    // F6: the status line, which shows the last message and where you are (here with its
    // speaking turned off in Settings)
    app.set_setting_here("status_speaks", serde_json::json!(false));
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![key(egui::Key::F6)]);
    let node = &nodes[&focus];
    assert_eq!(node.role(), Role::Status, "F6 again: the status line");
    assert_eq!(node.author_id(), Some("nb-status"), "the id NVDA+End (the add-on) finds it by");
    let label = node.label().unwrap_or_default();
    assert!(label.contains("Line 1 of 1. 1 word."), "{label}");
    assert_eq!(node.live(), Some(egui::accesskit::Live::Off), "it does not speak when turned off");
    // F6: back in the document; Shift+F6 goes the other way, to the status line
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![key(egui::Key::F6)]);
    assert_eq!(nodes[&focus].label(), Some("Document"), "F6 a third time: the document");
    let shift_f6 = egui::Event::Key { key: egui::Key::F6, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { shift: true, ..Default::default() } };
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![shift_f6]);
    assert_eq!(nodes[&focus].role(), Role::Status, "Shift+F6: the status line");
    // Escape: back to the document
    let (focus, nodes) = focus_after(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    assert_eq!(nodes[&focus].label(), Some("Document"));
}

#[test]
fn lines_checked_quietly_as_you_type() {
    let eq = |l: &str| format!(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="{l}" data-display="true"></span></p>"#);
    let (mut app, ctx) = setup(&format!("{}<p><br></p>", eq("x^{2} - 4")));
    // (typing makes an unsaved-work draft: its own folder, so other tests find none)
    let drafts = std::env::temp_dir().join(format!("nb-native-live-check-{}", std::process::id()));
    app.use_drafts_folder(drafts.join("recovery"));
    app.set_setting_here("check_lines_as_typed", true.into());
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key, m: egui::Modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: m };
    let pause = |app: &mut NotebookApp| {
        std::thread::sleep(std::time::Duration::from_millis(1600));
        frames(app, &ctx, 1, vec![]);
    };
    // (the equation the caret starts on is said after a moment, as always)
    pause(&mut app);
    // the empty line under the equation: a line that does not follow from it
    frames(&mut app, &ctx, 1, vec![key(egui::Key::ArrowDown, Default::default())]);
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("= (x - 2)(x - 3)".into())]);
    frames(&mut app, &ctx, 1, vec![]);
    let said = app.status().to_string();
    assert!(app.nb.doc.blocks[1].attr("data-live-check").is_none(), "nothing while typing");
    pause(&mut app);
    let b = &app.nb.doc.blocks[1];
    assert!(b.attr("data-live-check").is_some(), "marked after the pause: {:?}", b.attrs);
    assert!(b.attr("data-warning").unwrap().contains("Not equal to the line above"), "{:?}", b.attrs);
    assert_eq!(app.dings(), 1, "one soft ding");
    assert_eq!(app.status(), said, "nothing said");
    // another pause with no typing: no second ding
    pause(&mut app);
    assert_eq!(app.dings(), 1);
    // F8 goes to it and reads why
    frames(&mut app, &ctx, 1, vec![key(egui::Key::ArrowUp, Default::default())]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::F8, Default::default())]);
    assert!(app.status().starts_with("Review note 1 of 1: Not equal to the line above."), "{}", app.status());
    // put right: the mark goes, with no ding
    frames(&mut app, &ctx, 1, vec![key(egui::Key::End, Default::default())]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::Backspace, Default::default()), key(egui::Key::Backspace, Default::default())]);
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("2)".into())]);
    assert_eq!(app.nb.doc.line_text(1), "= (x - 2)(x - 2)");
    pause(&mut app);
    // (x - 2)(x - 2) is not x^2 - 4 either: still marked (its note brought up to date), no new ding
    assert!(app.nb.doc.blocks[1].attr("data-live-check").is_some());
    assert_eq!(app.dings(), 1);
    let bs = key(egui::Key::Backspace, Default::default());
    frames(&mut app, &ctx, 1, vec![bs.clone(), bs.clone(), bs.clone(), bs]);
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("+ 2)".into())]);
    assert_eq!(app.nb.doc.line_text(1), "= (x - 2)(x + 2)");
    pause(&mut app);
    let b = &app.nb.doc.blocks[1];
    assert!(b.attr("data-live-check").is_none() && b.attr("data-warning").is_none() && !b.has_class("warned"), "{:?}", b.attrs);
    assert_eq!(app.dings(), 1);
    // off (the default): nothing is checked
    app.set_setting_here("check_lines_as_typed", false.into());
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("0".into())]);
    pause(&mut app);
    assert!(app.nb.doc.blocks[1].attr("data-live-check").is_none());
    assert_eq!(app.dings(), 1);
    let _ = std::fs::remove_dir_all(&drafts);
}

#[test]
fn an_equation_put_in_another_way_is_checked_on_leaving_its_line() {
    // "y = 3x" made into an equation under "2 = 3y" must ding (it does not follow)
    let eq = |l: &str| format!(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="{l}" data-display="true"></span></p>"#);
    let (mut app, ctx) = setup(&format!("{}<p><br></p><p>after</p>", eq("2 = 3y")));
    let drafts = std::env::temp_dir().join(format!("nb-native-live-leave-{}", std::process::id()));
    app.use_drafts_folder(drafts.join("recovery"));
    app.set_setting_here("check_lines_as_typed", true.into());
    frames(&mut app, &ctx, 2, vec![]);
    let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    frames(&mut app, &ctx, 1, vec![key(egui::Key::ArrowDown)]);
    // typed as words, then made an equation (as Ctrl+Shift+E does): not typed into the editor
    for c in "y = 3x".chars() {
        frames(&mut app, &ctx, 1, vec![egui::Event::Text(c.to_string())]);
    }
    assert_eq!(app.dings(), 0, "words are not checked");
    app.run(nb_native::menus::Cmd::ToEquation, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    assert!(app.nb.doc.to_html().contains(r#"data-latex="y = 3x""#), "{}", app.nb.doc.to_html());
    assert_eq!(app.dings(), 0, "nothing at once while still on the line");
    // leaving the line checks it at once, with no pause
    frames(&mut app, &ctx, 2, vec![key(egui::Key::ArrowDown)]);
    assert_eq!(app.dings(), 1, "one ding on leaving the line");
    assert!(app.nb.doc.blocks[1].attr("data-live-check").is_some());
    // coming back to it: the ding again, each visit, so the mistake is not missed
    frames(&mut app, &ctx, 3, vec![key(egui::Key::ArrowUp)]);
    assert_eq!(app.dings(), 2, "the ding again on coming back");
    frames(&mut app, &ctx, 3, vec![key(egui::Key::ArrowUp)]);
    assert_eq!(app.dings(), 2, "the line above follows: no ding");
    frames(&mut app, &ctx, 3, vec![key(egui::Key::ArrowDown)]);
    assert_eq!(app.dings(), 3);
    let _ = std::fs::remove_dir_all(&drafts);
}

#[test]
fn an_empty_answer_line_says_and_shows_its_words() {
    // a PDF's "Your answer to problem 1" line: NVDA heard an empty line there before
    let (mut app, ctx) = setup(r#"<p>Problem 1. Solve it.</p><p class="answer" data-placeholder="Your answer to problem 1"><br></p><p>After</p>"#);
    let drafts = std::env::temp_dir().join(format!("nb-native-answer-{}", std::process::id()));
    app.use_drafts_folder(drafts.join("recovery"));
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.answer_placeholder(1).as_deref(), Some("Your answer to problem 1"));
    assert_eq!(app.answer_placeholder(0), None, "an ordinary line has none");
    let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    frames(&mut app, &ctx, 1, vec![key(egui::Key::ArrowDown)]);
    std::thread::sleep(std::time::Duration::from_millis(150));
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(app.status(), "Your answer to problem 1, blank", "said on coming to it");
    // with an answer typed in, it is an ordinary line
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("x = 2".into())]);
    assert_eq!(app.answer_placeholder(1), None);
    assert!(app.nb.doc.to_html().contains(r#"<p class="answer" data-placeholder="Your answer to problem 1">x = 2</p>"#), "{}", app.nb.doc.to_html());
    let _ = std::fs::remove_dir_all(&drafts);
}

/// A PDF's big curly brackets can come out as two variation selectors at the start of an
/// equation. egui draws one glyph too many for them, and every row after it would begin one
/// character late: the lines given to NVDA ("P", then "roblem 15" for "Problem 15"), and the
/// caret. glyphs.rs keeps one glyph per character; this checks the rows stay in step.
#[test]
fn a_line_that_begins_with_marks_keeps_the_lines_after_it_in_step() {
    let latex = "{\u{fe03} \\quad }\u{fe03}\\text{ iv. }x \\in \\{0, \\pi\\}";
    let (mut app, ctx) = setup(&format!(
        r#"<p>i. x in pi/2</p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="{latex}" data-display="true"></span></p><p class="answer" data-placeholder="Your answer to problem 14"><br></p><h3>Problem 15</h3><p>A rectangle has its base on the x-axis.</p>"#
    ));
    let nodes = frames(&mut app, &ctx, 2, vec![]);
    let doc = &app.nb.doc;
    assert!(doc.line_text(1).starts_with("\u{fe03}\u{fe03}"), "the equation's typed form begins with the two marks: {:?}", doc.line_text(1));
    // the rows the window lays the text out in (one text run each), counted as egui counts them
    let document = nodes.values().find(|n| n.role() == Role::MultilineTextInput).expect("the document");
    let rows: Vec<String> = document.children().iter().filter_map(|c| nodes.get(c)).filter(|n| n.role() == Role::TextRun).map(|n| n.value().unwrap_or_default().to_string()).collect();
    let mut starts = vec![];
    let mut at = 0;
    for r in &rows {
        starts.push(at);
        at += r.chars().count();
    }
    assert_eq!(at, doc.char_count(), "one glyph per character: {rows:?}");
    let (problem, next) = (doc.line_range(3).0, doc.line_range(4).0);
    assert_eq!(doc.line_text(3), "Problem 15");
    assert!(starts.contains(&problem), "a row starts at \"Problem 15\" ({problem}): {starts:?}");
    // Down from the empty answer line goes to the P, and Down again to the next line (not to
    // just after the P on the same line).
    app.place_caret(doc.line_range(2).0);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, vec![key_event(egui::Key::ArrowDown)]);
    assert_eq!(app.caret_and_anchor(), (problem, problem));
    frames(&mut app, &ctx, 2, vec![key_event(egui::Key::ArrowDown)]);
    assert_eq!(app.caret_and_anchor(), (next, next), "on to the line after \"Problem 15\"");
}

#[test]
fn ctrl_arrows_step_over_an_equation_as_one_word() {
    // Ctrl+Right steps over "1/x" as one word, as in Word; going through it a letter group at a
    // time would make NVDA say the whole equation at each step.
    let (mut app, ctx) = setup(r#"<p>A sentence with <span class="eq" contenteditable="false" data-latex="rac{1}{x}"></span> inside it.</p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    let eq = app.nb.doc.atoms.iter().find(|a| matches!(a.kind, nb_native::doc::AtomKind::Equation { .. })).map(|a| (a.start, a.end())).unwrap();
    assert!(eq.1 - eq.0 > 1, "the equation has more than one character: {eq:?}");
    let ctrl = |key, shift| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, shift, ..Default::default() } };
    app.place_caret(0);
    frames(&mut app, &ctx, 2, vec![]);
    let mut seen = vec![];
    for _ in 0..8 {
        frames(&mut app, &ctx, 2, vec![ctrl(egui::Key::ArrowRight, false)]);
        seen.push(app.caret_and_anchor().0);
    }
    assert!(seen.iter().all(|p| !(eq.0 < *p && *p < eq.1)), "never inside the equation: {seen:?}, equation {eq:?}");
    assert!(seen.contains(&eq.1) || seen.iter().any(|p| *p > eq.1), "it gets past the equation: {seen:?}");
    let mut back = vec![];
    for _ in 0..8 {
        frames(&mut app, &ctx, 2, vec![ctrl(egui::Key::ArrowLeft, false)]);
        back.push(app.caret_and_anchor().0);
    }
    assert!(back.iter().all(|p| !(eq.0 < *p && *p < eq.1)), "never inside going back: {back:?}, equation {eq:?}");
    assert!(back.contains(&eq.0), "it stops at the equation's start: {back:?}");
    // Shift keeps the other end: from the start, Ctrl+Shift+Right selects the whole equation
    app.place_caret(eq.0);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, vec![ctrl(egui::Key::ArrowRight, true)]);
    assert_eq!(app.caret_and_anchor(), (eq.1, eq.0));
}


#[test]
fn the_student_preview_cannot_be_changed_by_commands() {
    // It says it cannot be edited; Ctrl+B, Alt+=, Ctrl+T and heading styles changed it before.
    use nb_native::menus::Cmd;
    let (mut app, ctx) = setup(r#"<p>Find <span class="eq" contenteditable="false" data-latex="x^{2}"></span> now.</p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    app.run(Cmd::StudentPreview, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    let before = app.nb.doc.to_html();
    for cmd in [Cmd::Bold, Cmd::Heading1, Cmd::ToPlainText, Cmd::BulletList, Cmd::PageBreak] {
        app.place_caret(6);
        frames(&mut app, &ctx, 1, vec![]);
        app.run(cmd, &ctx);
        assert_eq!(app.nb.doc.to_html(), before, "{cmd:?} changed the preview");
        assert_eq!(app.status(), nb_native::doc::READ_ONLY, "{cmd:?}");
    }
    // back to the teacher's own document, which is editable again
    app.run(Cmd::StudentPreview, &ctx);
    assert!(!app.nb.doc.read_only);
}

fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}

/// A document with an equation line, graphed (Ctrl+G) and back (Escape): (app, ctx, graph line).
fn with_a_graph_line() -> (NotebookApp, egui::Context, usize) {
    let (mut app, ctx) = setup(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = x^{2} - 4" data-display="true"></span></p>"#);
    frames(&mut app, &ctx, 2, vec![]);
    let ctrl_g = egui::Event::Key { key: egui::Key::G, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, command: true, ..Default::default() } };
    frames(&mut app, &ctx, 2, vec![ctrl_g]);
    frames(&mut app, &ctx, 2, vec![key_event(egui::Key::Escape)]);
    let line = app.nb.doc.blocks.iter().position(|b| b.has_class("graph-line")).expect("a graph line");
    (app, ctx, line)
}

#[test]
fn enter_on_a_graph_line_opens_graph_mode() {
    // Enter on a graph line opens graph mode; it must not split the line into empty lines.
    let (mut app, ctx, line) = with_a_graph_line();
    let lines = app.nb.doc.blocks.len();
    for at in [app.nb.doc.line_range(line).0, app.nb.doc.line_range(line).1] {
        app.place_caret(at);
        frames(&mut app, &ctx, 2, vec![]);
        frames(&mut app, &ctx, 2, vec![key_event(egui::Key::Enter)]);
        assert!(app.status().starts_with("Graph mode."), "Enter at {at}: {}", app.status());
        assert_eq!(app.nb.doc.blocks.len(), lines, "no line was added");
        frames(&mut app, &ctx, 2, vec![key_event(egui::Key::Escape)]);
    }
}

#[test]
fn down_on_a_last_graph_line_makes_a_line_after_it() {
    let (mut app, ctx, line) = with_a_graph_line();
    assert_eq!(line + 1, app.nb.doc.blocks.len(), "the graph is the last line");
    app.place_caret(app.nb.doc.line_range(line).0);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, vec![key_event(egui::Key::ArrowDown)]);
    assert_eq!(app.status(), "New line after the graph.");
    assert_eq!(app.nb.doc.blocks.len(), line + 2);
    let new = &app.nb.doc.blocks[line + 1];
    assert!(!new.has_class("graph-line") && new.attr("data-graph-id").is_none(), "a plain line");
    assert_eq!(app.nb.doc.line_of(app.caret_and_anchor().0), line + 1, "the caret is on it");
    assert!(app.nb.doc.blocks[line].has_class("graph-line"), "the graph stays");
}

#[test]
fn enter_on_an_empty_list_item_ends_the_list() {
    let (mut app, ctx) = setup("<ul><li>one</li></ul>");
    frames(&mut app, &ctx, 2, vec![]);
    let end = app.nb.doc.line_range(0).1;
    app.place_caret(end);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 2, vec![key_event(egui::Key::Enter)]);
    assert_eq!(app.nb.doc.blocks.len(), 2);
    assert!(!app.nb.doc.blocks[1].lists.is_empty(), "Enter after an item: a new item");
    frames(&mut app, &ctx, 2, vec![key_event(egui::Key::Enter)]);
    assert_eq!(app.status(), "List ended.");
    assert_eq!(app.nb.doc.blocks.len(), 2, "no more lines");
    assert!(app.nb.doc.blocks[1].lists.is_empty() && app.nb.doc.blocks[1].tag == "p", "the empty item is a plain line");
    assert!(!app.nb.doc.blocks[0].lists.is_empty(), "the item above stays");
}

#[test]
fn a_new_line_does_not_copy_a_pictures_marks() {
    let mut doc = nb_native::doc::Document::from_html(r#"<p data-picture="p-1" data-short="true" data-warning="[]" data-question="">Graph words</p>"#);
    let end = doc.line_range(0).1;
    doc.insert(end, "
");
    let new = &doc.blocks[1];
    for k in ["data-picture", "data-short", "data-warning"] {
        assert!(new.attr(k).is_none(), "{k} copied to the new line");
    }
    assert_eq!(new.attr("data-question"), Some(""), "the question area stays");
    assert_eq!(doc.blocks[0].attr("data-picture"), Some("p-1"), "the line itself keeps its marks");
}
