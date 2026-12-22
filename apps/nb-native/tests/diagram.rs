//! A graph of vertices and edges in the notebook: typed in its box, one line in the document,
//! walked through with the keys, changed, saved. No window opens.
//!
//! Run with MATH_NOTEBOOK_TEST=1 (silent).

use eframe::egui;
use egui::Key;
use egui::accesskit::{Node, NodeId, Role};
use nb_native::app::NotebookApp;
use nb_native::doc::Document;
use nb_native::menus::Cmd;
use nb_native::notebook::Notebook;
use std::collections::HashMap;

struct Window {
    app: NotebookApp,
    ctx: egui::Context,
    focus: NodeId,
    /// What had the focus in each frame of the last events: NVDA says whatever gets it.
    focuses: Vec<NodeId>,
    nodes: HashMap<NodeId, Node>,
    /// What was drawn in the last frame.
    drawn: Vec<egui::Shape>,
}

impl Window {
    fn new(name: &str, html: &str) -> Window {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let data = std::env::temp_dir().join(format!("nb-native-diagram-{}", std::process::id()));
        // (Windows gives a program the number of an earlier one: its settings may still be there)
        static CLEAN: std::sync::Once = std::sync::Once::new();
        CLEAN.call_once(|| drop(std::fs::remove_dir_all(&data)));
        unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        nb_native::app::set_fonts(&ctx);
        let mut app = NotebookApp::new(None);
        app.use_drafts_folder(data.join(name));
        app.nb.doc = Document::from_html(html);
        let mut w = Window { app, ctx, focus: NodeId(0), focuses: vec![], nodes: HashMap::new(), drawn: vec![] };
        w.frames(vec![]);
        w
    }

    /// The events, and a second frame for what they set going.
    fn frames(&mut self, events: Vec<egui::Event>) {
        let mut events = Some(events);
        self.focuses.clear();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))),
                events: events.take().unwrap_or_default(),
                ..Default::default()
            };
            let mut out = self.ctx.run_ui(input, |ui| self.app.frame(ui));
            out.textures_delta.clear(); // no screen to draw on
            self.drawn = std::mem::take(&mut out.shapes).into_iter().map(|s| s.shape).collect();
            let update = out.platform_output.accesskit_update.expect("AccessKit is on");
            self.focus = update.focus;
            self.focuses.push(update.focus);
            self.nodes.extend(update.nodes);
        }
    }

    /// One key press, with the letter it types, as Windows sends it.
    fn press(&mut self, key: Key, shift: bool, ctrl: bool) -> String {
        let modifiers = egui::Modifiers { shift, ctrl, command: ctrl, ..Default::default() };
        let mut events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
        if !ctrl && key.name().len() == 1 {
            events.push(egui::Event::Text(if shift { key.name().into() } else { key.name().to_lowercase() }));
        } else if !ctrl && key == Key::Space {
            events.push(egui::Event::Text(" ".into()));
        }
        self.frames(events);
        let said = self.app.status().to_string();
        let seen = std::mem::take(&mut self.focuses);
        // let go of: egui takes a second press without this for the key held down
        self.frames(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
        self.focuses.extend(seen);
        assert_eq!(self.app.status(), said, "letting go of {key:?} said something");
        said
    }
    fn key(&mut self, key: Key) -> String {
        self.press(key, false, false)
    }
    fn ctrl(&mut self, key: Key) -> String {
        self.press(key, false, true)
    }
    fn type_text(&mut self, text: &str) {
        self.frames(vec![egui::Event::Text(text.into())]);
    }

    /// Insert > Graph of vertices and edges, the edges typed, Control+Enter.
    fn insert(&mut self, edges: &str) -> String {
        let ctx = self.ctx.clone();
        self.app.run(Cmd::InsertDiagram, &ctx);
        self.frames(vec![]);
        self.type_text(edges);
        self.ctrl(Key::Enter)
    }
    /// The text in the box's edit field, when a box with one is open and has the focus.
    fn field(&self) -> Option<String> {
        let n = &self.nodes[&self.focus];
        matches!(n.role(), Role::TextInput | Role::MultilineTextInput).then(|| n.value().unwrap_or_default().to_string())
    }
    fn lines(&self) -> Vec<String> {
        (0..self.app.nb.doc.blocks.len()).map(|l| self.app.nb.doc.line_text(l)).collect()
    }
    fn caret_line(&self) -> usize {
        self.app.nb.doc.line_of(self.app.caret_and_anchor().0)
    }
    /// A key, and the notes it played: each one's pitch at its start and at its end, where it is
    /// (left -100, right 100), and after how many hundredths of a second.
    fn heard(&mut self, key: Key) -> Vec<(f64, f64, f64, f64)> {
        let before = self.app.notes_played().len();
        self.key(key);
        self.app.notes_played()[before..].iter().map(|n| (n.from.round(), n.to.round(), (n.pan * 100.0).round(), (n.at * 100.0).round())).collect()
    }
    /// Settings, from wherever you are: Tab to the check box, Space, Escape.
    fn check(&mut self, choice: &str) {
        self.ctrl(Key::Comma);
        for _ in 0..40 {
            if self.nodes[&self.focus].label() == Some(choice) {
                assert_eq!(self.key(Key::Space), "Saved.");
                self.key(Key::Escape);
                return;
            }
            self.key(Key::Tab);
        }
        panic!("no {choice} in Settings");
    }
    fn exploring(&self) -> bool {
        self.app.diagram_mode().is_some()
    }
    /// The middles of the filled dots drawn.
    fn dots(&self) -> Vec<egui::Pos2> {
        let filled = |s: &egui::Shape| if let egui::Shape::Circle(c) = s { (c.fill != egui::Color32::TRANSPARENT).then_some(c.center) } else { None };
        self.drawn.iter().filter_map(filled).collect()
    }
    /// The middle of the ring drawn.
    fn ring(&self) -> Option<egui::Pos2> {
        self.drawn.iter().find_map(|s| if let egui::Shape::Circle(c) = s { (c.fill == egui::Color32::TRANSPARENT).then_some(c.center) } else { None })
    }
    /// The words drawn on their own, such as a name in the picture.
    fn words(&self) -> Vec<String> {
        self.drawn.iter().filter_map(|s| if let egui::Shape::Text(t) = s { Some(t.galley.text().to_string()) } else { None }).collect()
    }
    /// Both ends of the thickest line drawn, and its width.
    fn thickest(&self) -> Option<([egui::Pos2; 2], f32)> {
        let lines = self.drawn.iter().filter_map(|s| if let egui::Shape::Path(p) = s { Some(([*p.points.first()?, *p.points.last()?], p.stroke.width)) } else { None });
        lines.max_by(|a, b| a.1.total_cmp(&b.1))
    }
}

const TWO_LINES: &str = "<p>Before</p><p>After</p>";
const TRIANGLE: &str = "Graph: Description: 3 vertices and 3 edges. Vertices: A, B, C. Edges: A to B, A to C, B to C. Press Enter to explore it.";

#[test]
fn typed_as_a_book_writes_it() {
    let mut w = Window::new("sets", TWO_LINES);
    let typed = "V = {a, b, c}\nE = {{a, b}, (b, c)}";
    assert_eq!(w.insert(typed), "3 vertices, 1 edge and 1 arrow. Press Enter to explore it.");
    assert_eq!(w.lines()[1], "Graph: Description: 3 vertices, 1 edge and 1 arrow. Vertices: a, b, c. Edge: a to b. Arrow: b to c. Press Enter to explore it.");
    // Ctrl+E has it as it was typed
    w.key(Key::Enter);
    w.ctrl(Key::E);
    assert_eq!(w.field().as_deref(), Some(typed));
    w.key(Key::Escape);
    // a slip is said, and the box stays with what was typed
    let ctx = w.ctx.clone();
    w.key(Key::Escape);
    w.app.run(Cmd::InsertDiagram, &ctx);
    w.frames(vec![]);
    w.type_text("V = {a, b}, E = {{a, c}}");
    assert_eq!(w.ctrl(Key::Enter), "c is on an edge, but it is not in the set of vertices. Add it there, or change the edge.");
    assert_eq!(w.field().as_deref(), Some("V = {a, b}, E = {{a, c}}"));
    assert!(w.nodes.values().any(|n| n.value().unwrap_or_default().contains("V = {a, b}, E = {{a, b}}")), "the box shows this way too");
}

#[test]
fn typed_in_its_box_it_is_one_line() {
    let mut w = Window::new("box", TWO_LINES);
    let ctx = w.ctx.clone();
    w.app.run(Cmd::InsertDiagram, &ctx);
    w.frames(vec![]);
    assert_eq!(w.app.status(), "Graph of vertices and edges. Type which vertices are joined, for example A-B, B-C, C-A, then Control+Enter.");
    assert_eq!(w.field().as_deref(), Some(""));
    w.type_text("A-B, B-C, C-A");
    assert_eq!(w.ctrl(Key::Enter), "3 vertices and 3 edges. Press Enter to explore it.");
    assert_eq!(w.lines(), ["Before", TRIANGLE, "After"]);
    assert_eq!(w.caret_line(), 1);
    // what the file keeps
    assert_eq!(w.app.nb.graphs.len(), 1);
    let summary = "3 vertices and 3 edges. Vertices: A, B, C. Edges: A to B, A to C, B to C.";
    assert_eq!(w.app.nb.graphs[0].1, serde_json::json!({"summary": summary, "diagram": {"typed": "A-B, B-C, C-A"}}));
}

#[test]
fn a_slip_is_said_and_the_box_stays() {
    let mut w = Window::new("slip", TWO_LINES);
    assert_eq!(w.insert("A-B -3"), "A-B -3: put a colon before a negative number, such as A-B: -3.");
    assert_eq!(w.lines(), ["Before", "After"]);
    // still in the box, with what was typed: a colon put in the right place, and it is made
    assert_eq!(w.field().as_deref(), Some("A-B -3"));
    for k in [Key::ArrowLeft, Key::ArrowLeft, Key::ArrowLeft] {
        w.key(k);
    }
    w.type_text(":");
    assert_eq!(w.ctrl(Key::Enter), "2 vertices and 1 edge. Press Enter to explore it.");
    assert!(w.lines()[1].contains("Edge: A to B = -3."), "{:?}", w.lines());
    // what is read as typed but may be a slip is said once it is made
    let mut w = Window::new("notes", TWO_LINES);
    assert_eq!(w.insert("AB, BC"), "2 vertices and no edges. For an edge, put a dash between its two vertices, such as A-B. Press Enter to explore it.");
    // Escape leaves the box and changes nothing
    let mut w = Window::new("escape", TWO_LINES);
    let ctx = w.ctx.clone();
    w.app.run(Cmd::InsertDiagram, &ctx);
    w.frames(vec![]);
    w.type_text("A-B");
    w.key(Key::Escape);
    assert_eq!(w.lines(), ["Before", "After"]);
    assert_eq!((w.field().as_deref(), w.app.nb.graphs.len()), (Some("Before\nAfter"), 0));
}

#[test]
fn enter_goes_in_and_the_keys_walk() {
    let mut w = Window::new("walk", TWO_LINES);
    w.insert("A-B, B-C, C-A");
    assert!(!w.exploring());
    assert_eq!(w.key(Key::Enter), "3 vertices and 3 edges. A, 2 edges: B, C. F1 lists the keys.");
    assert!(w.exploring());
    let steps = [
        (Key::ArrowRight, "to B"),
        (Key::Enter, "B, 2 edges: A, C"),
        (Key::C, "C, 2 edges: A, B"),
        (Key::Backspace, "Back to B, 2 edges: A, C"),
        (Key::ArrowLeft, "to C"),
        (Key::Space, "B, 2 edges: A, C. Chosen: to C"),
        (Key::Home, "A, 2 edges: B, C"),
        (Key::End, "C, 2 edges: A, B"),
        (Key::ArrowUp, "B, 2 edges: A, C"),
        (Key::ArrowDown, "C, 2 edges: A, B"),
        // letters that are commands on a function's graph are names here
        (Key::I, "No vertex begins with i"),
        (Key::Q, "No vertex begins with q"),
        (Key::M, "No vertex begins with m"),
        (Key::Num1, "No vertex begins with 1"),
        (Key::A, "A, 2 edges: B, C"),
    ];
    let graph = w.focus;
    for (k, want) in steps {
        assert_eq!(w.key(k), want, "{k:?}");
        assert!(w.focuses.iter().all(|f| *f == graph), "{k:?} took the focus out of the graph");
    }
    assert!(w.key(Key::F1).starts_with("Down and Up"), "{}", w.app.status());
    assert_eq!(w.key(Key::Space), "A, 2 edges: B, C");
    w.key(Key::ArrowRight);
    // held a little too long: it walks once, and what it said is not cut off by "Choose an edge first"
    let enter = |pressed| egui::Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    for _ in 0..3 {
        w.frames(vec![enter(true)]);
        assert_eq!(w.app.status(), "B, 2 edges: A, C");
    }
    w.frames(vec![enter(false)]);
    // the graph has the focus, and its name
    let n = &w.nodes[&w.focus];
    assert_eq!((n.role(), n.label()), (Role::Application, Some("Graph of vertices and edges")));
    // back in the document, on the graph's line, with nothing typed into it
    assert_eq!(w.key(Key::Escape), "Back to the document.");
    assert!(!w.exploring());
    assert_eq!((w.caret_line(), w.lines()), (1, vec!["Before".to_string(), TRIANGLE.into(), "After".into()]));
}

/// What a reader asked for, with the keys as Windows sends them: from the edge between A and B
/// straight to its cell in the matrix, and back to A, where the next neighbour is one key away.
#[test]
fn from_an_edge_to_its_cell_in_the_matrix_and_back() {
    let mut w = Window::new("matrix", TWO_LINES);
    w.insert("A-B, B-C, C-D, D-A, A-C");
    assert_eq!(w.key(Key::Enter), "4 vertices and 5 edges. A, 3 edges: B, C, D. F1 lists the keys.");
    let graph = w.focus;
    let steps = [
        (Key::ArrowRight, "to B"),
        (Key::Tab, "Matrix. Row A, column B: 1"),
        (Key::Tab, "Graph. A, 3 edges: B, C, D. Chosen: to B"),
        (Key::ArrowRight, "to C"),
        (Key::Tab, "Matrix. Row A, column C: 1"),
        // every key that means something here, then back to where you left the graph
        (Key::ArrowRight, "Column D: 1"),
        (Key::ArrowDown, "Row B: 0"),
        (Key::ArrowLeft, "Column C: 1"),
        (Key::ArrowUp, "Row A: 1"),
        (Key::Home, "Column A: 0"),
        (Key::End, "Column D: 1"),
        (Key::D, "Row D: 0"),
        (Key::Space, "Row D, column D: 0"),
        (Key::Enter, "No edge from D to itself"),
        (Key::Tab, "Graph. A, 3 edges: B, C, D. Chosen: to C"),
        (Key::ArrowRight, "to D"),
        (Key::Tab, "Matrix. Row A, column D: 1"),
        (Key::Backspace, "Graph. A, 3 edges: B, C, D. Chosen: to D"),
        (Key::Enter, "D, 2 edges: A, C"),
        (Key::Tab, "Matrix. Row D, column A: 1"),
        (Key::C, "Row C: 1"),
        (Key::Enter, "Graph. C, 3 edges: A, B, D. Chosen: to A"),
    ];
    for (i, (k, want)) in steps.into_iter().enumerate() {
        assert_eq!(w.key(k), want, "step {}, {k:?}", i + 1);
        assert!(w.focuses.iter().all(|f| *f == graph), "{k:?} took the focus out of the graph");
    }
    // Shift+Tab does the same, and Tab held down goes there only once
    assert_eq!(w.press(Key::Tab, true, false), "Matrix. Row C, column A: 1");
    let tab = |pressed| egui::Event::Key { key: Key::Tab, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    for _ in 0..3 {
        w.frames(vec![tab(true)]);
        assert_eq!(w.app.status(), "Graph. C, 3 edges: A, B, D. Chosen: to A");
    }
    w.frames(vec![tab(false)]);
    assert!(w.focuses.iter().all(|f| *f == graph));

    // F1 says what the matrix is and its keys, and the menu goes there and back
    assert!(w.key(Key::F1).contains("Tab goes to the matrix"), "{}", w.app.status());
    w.key(Key::Tab);
    let help = w.key(Key::F1);
    assert!(help.starts_with("The adjacency matrix has a row and a column for each vertex.") && help.contains("Tab goes back"), "{help}");
    w.ctrl(Key::Enter);
    assert_eq!(w.app.status(), "Graph menu, in the matrix");
    assert_eq!(w.app.graph_menu_words().unwrap()[2], "Back to the graph (Tab)");
    w.key(Key::ArrowDown);
    w.key(Key::ArrowDown);
    assert_eq!(w.key(Key::Enter), "Graph. C, 3 edges: A, B, D. Chosen: to A");
    w.ctrl(Key::Enter);
    assert_eq!(w.app.status(), "Graph menu, at C");
    w.key(Key::ArrowDown);
    w.key(Key::ArrowDown);
    assert_eq!(w.key(Key::Enter), "Matrix. Row C, column A: 1");

    // the graph changed from inside the matrix: at the same vertex, in the graph
    w.ctrl(Key::E);
    assert_eq!(w.ctrl(Key::Enter), "Nothing was changed. Row C, column A: 1");
    w.ctrl(Key::E);
    w.ctrl(Key::End);
    w.type_text(", C-E");
    assert_eq!(w.ctrl(Key::Enter), "5 vertices and 6 edges. C, 4 edges: A, B, D, E");
    w.key(Key::Tab);
    assert_eq!(w.key(Key::Escape), "Back to the document.");
    assert!(!w.exploring() && w.lines()[2] == "After", "{:?}", w.lines());
}

#[test]
fn control_e_changes_it_and_undo_brings_it_back() {
    let mut w = Window::new("change", TWO_LINES);
    w.insert("A-B, B-C, C-A");
    w.ctrl(Key::E);
    assert_eq!(w.app.status(), "Change the graph. Control+Enter when it is done, Escape to leave it as it was.");
    assert_eq!(w.field().as_deref(), Some("A-B, B-C, C-A"));
    w.ctrl(Key::End);
    w.type_text(", C-D");
    assert_eq!(w.ctrl(Key::Enter), "4 vertices and 4 edges. Press Enter to explore it.");
    assert!(w.lines()[1].starts_with("Graph: Description: 4 vertices and 4 edges. Vertices: A, B, C, D."), "{:?}", w.lines());
    assert_eq!(w.key(Key::Enter), "4 vertices and 4 edges. A, 2 edges: B, C. F1 lists the keys.");
    w.key(Key::Escape);
    // undo and redo bring back the line and the graph behind it
    assert_eq!(w.ctrl(Key::Z), "Undo.");
    assert_eq!(w.lines()[1], TRIANGLE);
    assert_eq!(w.key(Key::Enter), "3 vertices and 3 edges. A, 2 edges: B, C. F1 lists the keys.");
    w.key(Key::Escape);
    assert_eq!(w.ctrl(Key::Y), "Redo.");
    assert_eq!(w.key(Key::Enter), "4 vertices and 4 edges. A, 2 edges: B, C. F1 lists the keys.");
    // from inside: you stay at the vertex you were at
    w.key(Key::C);
    w.ctrl(Key::E);
    assert_eq!(w.field().as_deref(), Some("A-B, B-C, C-A, C-D"));
    w.ctrl(Key::End);
    w.type_text(", D-E");
    assert_eq!(w.ctrl(Key::Enter), "5 vertices and 5 edges. C, 3 edges: A, B, D");
    assert!(w.exploring() && w.lines()[1].contains("Edges: A to B, A to C, B to C, C to D, D to E."), "{:?}", w.lines());
    // Escape in the box: nothing is changed, and you are still inside
    w.ctrl(Key::E);
    w.type_text("X-Y, ");
    w.key(Key::Escape);
    assert!(w.exploring() && w.lines()[1].contains("5 vertices"), "{:?}", w.lines());
    assert_eq!(w.key(Key::Space), "C, 3 edges: A, B, D");
    // the same text again is no change, and no step to undo
    w.ctrl(Key::E);
    assert_eq!(w.ctrl(Key::Enter), "Nothing was changed. C, 3 edges: A, B, D");
    w.key(Key::Escape);
    w.ctrl(Key::Z);
    assert!(w.lines()[1].contains("4 vertices"), "{:?}", w.lines());
}

#[test]
fn the_menu_and_the_documents_own_commands() {
    let mut w = Window::new("menu", TWO_LINES);
    w.insert("A-B, B-C, C-A");
    w.key(Key::Enter);
    w.ctrl(Key::Enter);
    let menu = ["Where you are (Space)", "Describe the graph", "The matrix (Tab)", "Change the graph (Ctrl+E)", "All the keys (F1)", "Back to the document (Escape)"];
    assert_eq!(w.app.graph_menu_words().unwrap(), menu);
    w.key(Key::ArrowDown);
    assert_eq!(w.key(Key::Enter), "3 vertices and 3 edges. Vertices: A, B, C. Edges: A to B, A to C, B to C.");
    assert!(w.app.graph_menu_words().is_none() && w.exploring());
    // bold, undo, paste, the line check: they would act on the document behind the graph
    let before = w.app.nb.doc.to_html();
    let document = [(Key::B, "Ctrl+B"), (Key::Z, "Ctrl+Z"), (Key::T, "Ctrl+T"), (Key::C, "Ctrl+C"), (Key::X, "Ctrl+X"), (Key::V, "Ctrl+V")];
    for (k, name) in document {
        assert_eq!(w.ctrl(k), "That is for the document. Press Escape to go back to it first.", "{name}");
    }
    assert_eq!(w.key(Key::F9), "That is for the document. Press Escape to go back to it first.");
    assert_eq!(w.app.nb.doc.to_html(), before);
}

#[test]
fn saved_and_opened_again() {
    let mut w = Window::new("saved", TWO_LINES);
    w.insert("A->B 5, B->C 2.5, D");
    let text = w.app.nb.to_json();
    let mut again = Window::new("opened", "<p></p>");
    again.app.nb = Notebook::from_json(&text).unwrap();
    again.frames(vec![]);
    assert_eq!(again.lines(), w.lines());
    let (start, _) = again.app.nb.doc.line_range(1);
    again.app.place_caret(start);
    again.frames(vec![]);
    assert_eq!(again.key(Key::Enter), "4 vertices and 2 arrows. A, 1 arrow: to B. F1 lists the keys.");
    assert_eq!(again.key(Key::ArrowRight), "arrow to B, 5");
    assert_eq!(again.app.nb.to_json(), text);
}

#[test]
fn copied_and_pasted_it_is_a_graph_of_its_own() {
    let mut w = Window::new("copied", TWO_LINES);
    w.insert("A-B, B-C, C-A");
    w.key(Key::Home);
    w.press(Key::ArrowDown, true, false);
    w.app.copy_selection(false);
    w.key(Key::ArrowDown);
    w.key(Key::Home);
    w.app.paste(false);
    w.frames(vec![]);
    assert_eq!(w.lines(), ["Before", TRIANGLE, TRIANGLE, "After"]);
    assert_eq!(w.app.nb.graphs.len(), 2);
    assert!(w.app.nb.graphs[0].0 != w.app.nb.graphs[1].0 && w.app.nb.graphs[0].1 == w.app.nb.graphs[1].1);
    // the pasted one is changed, and the first stays as it is
    let (start, _) = w.app.nb.doc.line_range(2);
    w.app.place_caret(start);
    w.frames(vec![]);
    w.ctrl(Key::E);
    w.ctrl(Key::End);
    w.type_text(", D");
    w.ctrl(Key::Enter);
    assert_eq!(w.lines()[1], TRIANGLE);
    assert!(w.lines()[2].starts_with("Graph: Description: 4 vertices and 3 edges."), "{:?}", w.lines());
    // cut and pasted, it is moved
    let mut w = Window::new("cut", TWO_LINES);
    w.insert("A-B, B-C, C-A");
    w.key(Key::Home);
    w.press(Key::ArrowDown, true, false);
    w.app.copy_selection(true);
    w.frames(vec![]);
    assert_eq!(w.lines(), ["Before", "After"]);
    w.ctrl(Key::Home);
    w.app.paste(false);
    w.frames(vec![]);
    assert_eq!(w.lines(), [TRIANGLE, "Before", "After"]);
    w.ctrl(Key::Home);
    assert_eq!(w.key(Key::Enter), "3 vertices and 3 edges. A, 2 edges: B, C. F1 lists the keys.");
}

#[test]
fn f4_shortens_its_line() {
    let mut w = Window::new("short", TWO_LINES);
    w.insert("A-B, B-C, C-A");
    assert_eq!(w.key(Key::F4), "Description hidden. F4 shows it again.");
    assert_eq!(w.lines()[1], "Graph: Description: 3 vertices and 3 edges. The rest of the description is hidden; F4 shows it. Press Enter to explore it.");
    assert!(w.key(Key::F4).starts_with("Description shown. 3 vertices and 3 edges. Vertices: A, B, C."), "{}", w.app.status());
    assert_eq!(w.lines()[1], TRIANGLE);
}

#[test]
fn in_a_student_copy() {
    let mut w = Window::new("student", TWO_LINES);
    let ctx = w.ctx.clone();
    w.insert("A-B, B-C, C-A");
    w.app.run(Cmd::TeacherMode, &ctx);
    // a formula, zeros and peaks are what a graph for students can hide: this has none
    w.app.run(Cmd::StudentGraph, &ctx);
    w.frames(vec![]);
    assert_eq!(w.app.status(), "Students get a graph of vertices and edges as it is. It has nothing to hide.");
    assert!(w.field().is_some(), "still in the document");
    // the preview: walked through, not changed
    w.app.run(Cmd::StudentPreview, &ctx);
    w.frames(vec![]);
    assert_eq!(w.lines()[1], TRIANGLE);
    w.key(Key::ArrowDown);
    w.key(Key::Home);
    assert_eq!(w.key(Key::Enter), "3 vertices and 3 edges. A, 2 edges: B, C. F1 lists the keys.");
    assert_eq!(w.key(Key::C), "C, 2 edges: A, B");
    assert_eq!(w.ctrl(Key::E), nb_native::doc::READ_ONLY);
    w.key(Key::Escape);
    w.app.run(Cmd::StudentPreview, &ctx);
    w.frames(vec![]);
    // the copy's file
    let copy = nb_native::teacher::student_copy(&w.app.nb);
    let copy = Notebook::from_json(&copy.to_json()).unwrap();
    assert_eq!((copy.doc.line_text(1), copy.graphs[0].1["diagram"]["typed"].as_str()), (TRIANGLE.to_string(), Some("A-B, B-C, C-A")));
    // "Use these locks on every graph", with changing one of them: this graph is one too
    w.app.nb.graphs[0].1["student"] = serde_json::json!({"locks": ["change", "slope"]});
    let copy = nb_native::teacher::student_copy(&w.app.nb);
    let mut w = Window::new("student-locked", TWO_LINES);
    w.app.nb = Notebook::from_json(&copy.to_json()).unwrap();
    w.frames(vec![]);
    w.key(Key::ArrowDown);
    w.key(Key::Home);
    assert_eq!(w.ctrl(Key::E), "Your teacher locked changing this graph.");
    w.key(Key::Enter);
    assert_eq!(w.key(Key::B), "B, 2 edges: A, C");
    assert_eq!(w.ctrl(Key::E), "Your teacher locked changing this graph.");
    w.key(Key::Escape);
    // a graph the student makes in the copy is theirs to change
    w.ctrl(Key::End);
    w.insert("X-Y");
    w.ctrl(Key::E);
    assert_eq!(w.field().as_deref(), Some("X-Y"));
}

/// What a newer version could write, and a graph of a function, are not mistaken for each other.
#[test]
fn a_graph_this_version_cannot_read() {
    let mut w = Window::new("newer", TWO_LINES);
    w.insert("A-B");
    w.app.nb.graphs[0].1["diagram"]["typed"] = "A=>B".into();
    assert_eq!(w.key(Key::Enter), "This graph cannot be read here. A=>B: a vertex's name cannot have = in it. For an edge write A-B.");
    assert!(!w.exploring() && w.app.graph_mode().is_none());
}

#[test]
fn where_its_line_goes() {
    let graph = "Graph: Description: 2 vertices and 1 edge. Vertices: A, B. Edge: A to B. Press Enter to explore it.";
    let after = |name: &str, html: &str, line: usize| {
        let mut w = Window::new(name, html);
        let (start, _) = w.app.nb.doc.line_range(line);
        w.app.place_caret(start);
        w.frames(vec![]);
        w.insert("A-B");
        assert!(w.lines()[w.caret_line()].starts_with("Graph: "), "{name}: the caret is not on the graph");
        let html = w.app.nb.doc.to_html();
        assert_eq!(Document::from_html(&html).to_html(), html, "{name}: saved and read back");
        w.lines()
    };
    // a blank line becomes the graph's, but not the first: nothing could be typed above it then
    assert_eq!(after("blank", "<p>Before</p><p></p><p>After</p>", 1), ["Before", graph, "After"]);
    assert_eq!(after("empty", "<p></p>", 0), ["", graph]);
    // in a table: after the table, which stays one table
    let table = "<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table><p>After</p>";
    assert_eq!(after("table", table, 0), ["a\tb", "c\td", graph, "After"]);
    // on another graph's line: under it
    let mut w = Window::new("two", TWO_LINES);
    w.insert("A-B");
    w.insert("A-B, B-C, C-A");
    assert_eq!(w.lines(), ["Before", graph, TRIANGLE, "After"]);
}

#[test]
fn its_line_in_the_document() {
    let mut w = Window::new("line", TWO_LINES);
    w.insert("A-B, B-C, C-A");
    // typing in the middle of the description
    let (start, _) = w.app.nb.doc.line_range(1);
    w.app.place_caret(start + 12);
    w.frames(vec![]);
    w.type_text("x");
    let refused = "This is the graph's description. Press Enter to explore the graph, or Control+E to change it. To remove it, select the whole description and press Delete.";
    assert_eq!((w.app.status(), w.lines()[1].as_str()), (refused, TRIANGLE));
    // F4: only its first sentence, also after it was changed
    assert_eq!(w.key(Key::F4), "Description hidden. F4 shows it again.");
    assert_eq!(w.lines()[1], "Graph: Description: 3 vertices and 3 edges. The rest of the description is hidden; F4 shows it. Press Enter to explore it.");
    w.ctrl(Key::E);
    w.type_text(", D");
    w.ctrl(Key::Enter);
    assert_eq!(w.lines()[1], "Graph: Description: 4 vertices and 3 edges. The rest of the description is hidden; F4 shows it. Press Enter to explore it.");
    assert!(w.key(Key::F4).starts_with("Description shown. 4 vertices and 3 edges. Vertices: A, B, C, D."), "{}", w.app.status());
    assert!(w.lines()[1].ends_with("B to C. Press Enter to explore it."), "{:?}", w.lines());
}

/// For those who see it: the picture above the words, and inside the graph the vertex you are at
/// and the edge you chose.
#[test]
fn its_picture_shows_where_you_are() {
    let mut w = Window::new("picture", TWO_LINES);
    assert!(w.dots().is_empty());
    w.insert("A-B, B-C, C-A 5");
    w.frames(vec![]);
    assert_eq!(w.dots().len(), 3, "a dot for each vertex");
    for name in ["A", "B", "C", "5"] {
        assert_eq!(w.words().iter().filter(|t| *t == name).count(), 1, "{name} is written once: {:?}", w.words());
    }
    assert_eq!(w.ring(), None);

    w.key(Key::Enter);
    let dots = w.dots();
    assert_eq!(dots.len(), 3);
    assert_eq!(w.ring(), Some(dots[0]), "at A");
    assert!(w.thickest().unwrap().1 < 3.0, "no edge is chosen yet");
    w.key(Key::ArrowDown);
    assert_eq!(w.ring(), Some(dots[1]), "at B");
    // the first edge here goes to A
    assert_eq!(w.key(Key::ArrowRight), "to A");
    let ([a, b], width) = w.thickest().unwrap();
    assert!(width > 3.0);
    let near = |p: egui::Pos2, q: egui::Pos2| p.distance(q) < 12.0;
    assert!((near(a, dots[0]) && near(b, dots[1])) || (near(a, dots[1]) && near(b, dots[0])), "from B to A: {a:?} {b:?} {dots:?}");
    w.key(Key::Enter);
    assert_eq!(w.ring(), Some(dots[0]), "walked to A");
}

/// For those who see it: the matrix in place of the picture, with a box round the cell you are in.
#[test]
fn the_matrix_shows_where_you_are() {
    let mut w = Window::new("matrix-picture", TWO_LINES);
    w.insert("A-B, A-C, B-C, C-D");
    w.key(Key::Enter);
    w.key(Key::ArrowRight);
    assert_eq!(w.words().iter().filter(|t| ["0", "1"].contains(&t.as_str())).count(), 0, "the picture has no numbers");
    w.key(Key::Tab);
    assert_eq!((w.dots().len(), w.ring()), (0, None), "no picture now");
    // the names above and beside, then the numbers row by row, as they are drawn
    let placed = |w: &Window| -> Vec<(String, egui::Pos2)> {
        let text = |s: &egui::Shape| if let egui::Shape::Text(t) = s { Some((t.galley.text().to_string(), t.visual_bounding_rect().center())) } else { None };
        w.drawn.iter().filter_map(text).filter(|(t, _)| t.chars().count() == 1).collect()
    };
    let drawn = placed(&w);
    let rows: Vec<String> = drawn.chunk_by(|a, b| (a.1.y - b.1.y).abs() < 6.0).map(|row| row.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(rows, ["A B C D", "A 0 1 1 0", "B 1 0 1 0", "C 1 1 0 1", "D 0 0 1 0"]);
    // each number is under its column's name
    for row in 1..5 {
        for column in 0..4 {
            let (name, number) = (drawn[column].1, drawn[4 + (row - 1) * 5 + 1 + column].1);
            assert!((name.x - number.x).abs() < 3.0, "row {row}, column {column}: {name:?} {number:?}");
        }
    }
    // the box round the cell: the thickest line drawn
    let boxed = |w: &Window| {
        let lines = w.drawn.iter().filter_map(|s| if let egui::Shape::Path(p) = s { Some((egui::Rect::from_points(&p.points), p.stroke.width)) } else { None });
        lines.max_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
    };
    let inside = |w: &Window| -> Vec<usize> { placed(w).iter().enumerate().filter(|(_, (_, at))| boxed(w).contains(*at)).map(|(i, _)| i).collect() };
    assert_eq!(inside(&w), [4 + 2], "row A, column B");
    w.key(Key::ArrowDown);
    w.key(Key::End);
    assert_eq!(inside(&w), [4 + 5 + 4], "row B, column D");
    w.key(Key::Tab);
    assert_eq!(w.dots().len(), 4, "the picture again");

    // of a large one, the part round the cell you are in; long names are cut
    let mut w = Window::new("matrix-large", TWO_LINES);
    let edges: Vec<String> = (1..200).map(|k| format!("TownWithALongName{k}-TownWithALongName{}", k + 1)).collect();
    w.insert(&edges.join(", "));
    w.key(Key::Enter);
    w.key(Key::Tab);
    for (key, said) in [(Key::End, "Column TownWithALongName200: 0"), (Key::ArrowDown, "Row TownWithALongName2: 0")] {
        assert_eq!(w.key(key), said);
        let cells = w.words().iter().filter(|t| ["0", "1"].contains(&t.as_str())).count();
        assert!((20..2000).contains(&cells), "{cells} numbers");
        assert!(w.words().iter().any(|t| t.starts_with("Town") && t.ends_with('…')), "{:?}", w.words());
        let room = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0));
        assert!(room.contains_rect(boxed(&w)), "{key:?}: {:?}", boxed(&w));
    }
}

/// The largest graph there may be, in the document and inside it: a frame is drawn in a moment.
#[test]
fn the_largest_graph_does_not_make_the_window_slow() {
    let mut w = Window::new("large", TWO_LINES);
    let edges: Vec<String> = (0..1000).map(|k| format!("{}-{}", k % 300 + 1, (k * 7 + 1 + k / 300) % 300 + 1)).collect();
    w.insert(&edges.join(", "));
    w.frames(vec![]);
    assert_eq!(w.dots().len(), 300);
    let time = |w: &mut Window| {
        let start = std::time::Instant::now();
        for _ in 0..5 {
            w.frames(vec![]);
        }
        start.elapsed().as_secs_f64() * 100.0 // ms for each of the 10 frames
    };
    let above = time(&mut w);
    w.key(Key::Enter);
    let inside = time(&mut w);
    assert_eq!(w.dots().len(), 300);
    w.key(Key::Tab);
    let matrix = time(&mut w);
    eprintln!("a frame with 300 vertices and 1,000 edges: {above:.1} ms in the document, {inside:.1} ms inside, {matrix:.1} ms in the matrix");
    assert!(above < 100.0 && inside < 100.0 && matrix < 100.0);
}

/// A setting, off until it is chosen. Each vertex has a note of its own, and an edge is heard the
/// way it goes.
#[test]
fn a_note_for_each_vertex() {
    let mut w = Window::new("notes", TWO_LINES);
    w.insert("A->B, B-C");
    for key in [Key::Enter, Key::ArrowDown, Key::ArrowRight, Key::Enter] {
        assert_eq!(w.heard(key), [], "{key:?}");
    }
    w.check("Notes in graphs of vertices and edges");
    assert!(w.exploring());

    let (a, b, c) = (w.heard(Key::Home), w.heard(Key::ArrowDown), w.heard(Key::End));
    let ([(a, a2, -80.0, 0.0)], [(b, b2, 0.0, 0.0)], [(c, c2, 80.0, 0.0)]) = (&a[..], &b[..], &c[..]) else { panic!("{a:?} {b:?} {c:?}") };
    assert!((a, b, c) == (a2, b2, c2) && a < b && b < c, "each vertex its own note, with no slide: {a} {b} {c}");
    let (a, b, c) = (*a, *b, *c);
    assert_eq!(w.heard(Key::Space), [(c, c, 80.0, 0.0)], "where you are");

    // walking along an edge slides from one note to the other, going there by name does not
    assert_eq!(w.heard(Key::Enter), [(c, b, 0.0, 0.0)]);
    assert_eq!(w.heard(Key::C), [(c, c, 80.0, 0.0)]);
    assert_eq!(w.heard(Key::Backspace), [(b, b, 0.0, 0.0)]);
    // choosing one plays both its ends: from here, or as the arrow points
    assert_eq!(w.heard(Key::ArrowRight), [(b, b, 0.0, 0.0), (c, c, 80.0, 18.0)], "to C");
    assert_eq!(w.heard(Key::ArrowRight), [(a, a, -80.0, 0.0), (b, b, 0.0, 18.0)], "arrow from A");
    // the matrix is silent; back in the graph is being told where you are, and a cell's edge is chosen
    for key in [Key::Tab, Key::ArrowDown, Key::End, Key::Space, Key::A, Key::Enter] {
        assert_eq!(w.heard(key), [], "{key:?}: {}", w.app.status());
    }
    assert_eq!(w.app.status(), "No edge from A to C");
    assert_eq!(w.heard(Key::Tab), [(b, b, 0.0, 0.0)]);
    w.heard(Key::Tab);
    assert_eq!(w.heard(Key::Enter), [(a, a, -80.0, 0.0), (b, b, 0.0, 18.0)], "the arrow from A, from its cell");
    assert_eq!(w.heard(Key::Backspace), [(b, b, 0.0, 0.0)]);
    // nothing where nothing was done
    for key in [Key::Enter, Key::X, Key::F1] {
        assert_eq!(w.heard(key), [], "{key:?}: {}", w.app.status());
    }
    // going in is being told where you are
    w.key(Key::Escape);
    assert_eq!(w.heard(Key::Enter), [(a, a, -80.0, 0.0)]);
    // the setting for steps without a slide holds here too
    w.check("Steps sound at once, with no slide");
    assert_eq!(w.heard(Key::Enter), [(b, b, 0.0, 0.0)]);

    // one vertex, and as many as there may be
    let mut w = Window::new("notes-one", TWO_LINES);
    w.insert("D");
    let one = w.heard(Key::Enter);
    assert!(matches!(one[..], [(f, g, 0.0, 0.0)] if f == g && f > 300.0 && f < 600.0), "{one:?}");
    let mut w = Window::new("notes-many", TWO_LINES);
    w.insert(&(1..=300).map(|k| k.to_string()).collect::<Vec<_>>().join(", "));
    let (low, high) = (w.heard(Key::Enter)[0].0, w.heard(Key::End)[0].0);
    assert!(150.0 < low && low < 250.0 && 900.0 < high && high < 1200.0, "{low} {high}");
}
