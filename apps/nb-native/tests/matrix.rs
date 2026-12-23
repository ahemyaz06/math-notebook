//! Insert > Matrix: the grid in the window, with the keys as Windows sends them. No window opens.
//!
//! Run with MATH_NOTEBOOK_TEST=1 (silent).

use eframe::egui;
use egui::Key;
use egui::accesskit::{Node, NodeId, Role};
use nb_native::app::NotebookApp;
use nb_native::doc::{AtomKind, Document};
use nb_native::menus::Cmd;
use std::collections::HashMap;

struct Window {
    app: NotebookApp,
    ctx: egui::Context,
    focus: NodeId,
    nodes: HashMap<NodeId, Node>,
    drawn: Vec<egui::Shape>,
}

const NONE: egui::Modifiers = egui::Modifiers::NONE;
const CTRL: egui::Modifiers = egui::Modifiers { ctrl: true, command: true, ..NONE };

impl Window {
    fn new(name: &str, html: &str) -> Window {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let data = std::env::temp_dir().join(format!("nb-native-matrix-{}", std::process::id()));
        unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        nb_native::app::set_fonts(&ctx);
        let mut app = NotebookApp::new(None);
        app.use_drafts_folder(data.join(name));
        app.nb.doc = Document::from_html(html);
        let mut w = Window { app, ctx, focus: NodeId(0), nodes: HashMap::new(), drawn: vec![] };
        w.frames(vec![]);
        w
    }
    fn frames(&mut self, events: Vec<egui::Event>) {
        let mut events = Some(events);
        for _ in 0..2 {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0));
            let input = egui::RawInput { screen_rect: Some(screen), events: events.take().unwrap_or_default(), ..Default::default() };
            let mut out = self.ctx.run_ui(input, |ui| self.app.frame(ui));
            out.textures_delta.clear();
            self.drawn = std::mem::take(&mut out.shapes).into_iter().map(|s| s.shape).collect();
            let update = out.platform_output.accesskit_update.expect("AccessKit is on");
            self.focus = update.focus;
            self.nodes.extend(update.nodes);
        }
    }
    /// One key as Windows sends it, with the character it types. What is said.
    fn press(&mut self, key: Key, modifiers: egui::Modifiers) -> String {
        let mut events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
        let name = key.name();
        if !modifiers.ctrl && name.len() == 1 {
            events.push(egui::Event::Text(if modifiers.shift { name.into() } else { name.to_lowercase() }));
        } else if !modifiers.ctrl && key == Key::Space {
            events.push(egui::Event::Text(" ".into()));
        }
        self.frames(events);
        self.frames(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
        self.app.status().to_string()
    }
    fn key(&mut self, key: Key) -> String {
        self.press(key, NONE)
    }
    fn ctrl(&mut self, key: Key) -> String {
        self.press(key, CTRL)
    }
    /// 1 and 2 in the first row, 3 and 4 in the second.
    fn fill(&mut self) {
        use Key::*;
        for k in [Num1, ArrowRight, Num2, Enter, Num3, ArrowRight, Num4] {
            self.key(k);
        }
    }
    fn equations(&self) -> Vec<String> {
        self.app.nb.doc.atoms.iter().filter_map(|a| if let AtomKind::Equation { latex, .. } = &a.kind { Some(latex.clone()) } else { None }).collect()
    }
    fn open(&self) -> bool {
        self.app.matrix_mode().is_some()
    }
    fn words(&self) -> Vec<String> {
        self.drawn.iter().filter_map(|s| if let egui::Shape::Text(t) = s { Some(t.galley.text().to_string()) } else { None }).collect()
    }
}

fn eq(latex: &str) -> String {
    format!(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="{}" data-display="true"></span></p>"#, latex.replace('&', "&amp;"))
}

const ONE_TO_FOUR: &str = r"\begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}";

#[test]
fn a_new_matrix_from_its_key_to_the_document() {
    let mut w = Window::new("new", "<p></p>");
    let said = w.press(Key::M, egui::Modifiers { alt: true, ..CTRL });
    assert_eq!(said, "New matrix, 5 rows and 5 columns. Row 1, column 1: empty. F1 lists the keys.");
    let node = &w.nodes[&w.focus];
    assert_eq!((node.role(), node.label()), (Role::Application, Some("Matrix")));
    assert_eq!(w.key(Key::Num2), "2");
    assert_eq!(w.key(Key::Num4), "24");
    assert_eq!(w.key(Key::ArrowRight), "Column 2: empty");
    w.key(Key::ArrowLeft);
    w.fill();
    assert!(["1", "2", "3", "4"].iter().all(|n| w.words().iter().any(|x| x == n)), "drawn: {:?}", w.words());
    assert_eq!(w.key(Key::J), "Row 2: 3, 4");
    assert_eq!(w.press(Key::J, egui::Modifiers::SHIFT), "Main diagonal: row 1, column 1: 1; row 2, column 2: 4");
    assert_eq!(w.key(Key::K), "Main diagonal: 1 times 4 is 4");
    assert_eq!(w.ctrl(Key::J), "Column 2: 2, 4");
    assert_eq!(w.key(Key::K), "Column 2: 2 times 4 is 8");
    // Tab goes round: rows, columns, the cells
    assert_eq!(w.key(Key::Tab), "Rows: 5. Up and Down change it.");
    assert_eq!(w.key(Key::ArrowDown), "4 rows");
    assert_eq!(w.key(Key::ArrowUp), "5 rows");
    assert_eq!(w.key(Key::Tab), "Columns: 5. Up and Down change it.");
    assert_eq!(w.key(Key::Tab), "Row 2, column 2: 4");
    assert_eq!(w.press(Key::Tab, egui::Modifiers::SHIFT), "Columns: 5. Up and Down change it.");
    assert_eq!(w.nodes[&w.focus].label(), Some("Matrix"), "Tab stays in the matrix");
    // the rows were chosen, so the empty third one is asked about
    assert_eq!(w.ctrl(Key::Enter), "Row 3, column 1 is empty. Type a number there, 0 if there is none.");
    assert!(w.open());
    for k in [Key::Tab, Key::ArrowDown, Key::ArrowDown, Key::ArrowDown] {
        w.key(k);
    }
    w.ctrl(Key::Enter);
    assert!(!w.open());
    assert_eq!(w.equations(), [ONE_TO_FOUR]);
    assert!(w.app.status().starts_with("2 by 2 matrix."), "{}", w.app.status());
    // one step to undo
    w.ctrl(Key::Z);
    assert!(w.equations().is_empty());
}

#[test]
fn escape_does_not_lose_numbers_at_one_press() {
    let mut w = Window::new("escape", "<p>Before.</p>");
    let ctx = w.ctx.clone();
    w.app.run(Cmd::InsertMatrix, &ctx);
    w.frames(vec![]);
    // nothing typed: out at once
    assert_eq!(w.key(Key::Escape), "Back to the document.");
    assert!(!w.open());
    w.app.run(Cmd::InsertMatrix, &ctx);
    w.frames(vec![]);
    w.fill();
    assert_eq!(w.key(Key::Escape), "This matrix is not in the document. Control+Enter puts it there, Escape again leaves it out.");
    assert_eq!(w.key(Key::ArrowUp), "Row 1: 2");
    w.key(Key::Escape);
    assert!(w.open(), "another key came between");
    w.key(Key::Escape);
    assert!(!w.open());
    assert!(w.equations().is_empty());
    assert_eq!(w.app.nb.doc.text, "Before.");
}

#[test]
fn control_e_opens_it_again_and_once_more_as_text() {
    let mut w = Window::new("again", &eq(&format!("A = {ONE_TO_FOUR}")));
    let line = w.app.nb.doc.atoms[0].start;
    w.app.place_caret(line);
    w.frames(vec![]);
    assert_eq!(w.ctrl(Key::E), "Matrix, 2 rows and 2 columns. Row 1, column 1: 1. F1 lists the keys.");
    w.key(Key::ArrowDown);
    w.key(Key::Num7);
    w.ctrl(Key::Enter);
    assert_eq!(w.equations(), [r"A = \begin{bmatrix} 1 & 2 \\ 7 & 4 \end{bmatrix}"]);
    // unchanged: the very same
    w.app.place_caret(line);
    w.ctrl(Key::E);
    w.ctrl(Key::Enter);
    assert_eq!(w.equations(), [r"A = \begin{bmatrix} 1 & 2 \\ 7 & 4 \end{bmatrix}"]);
    // Control+E inside: the box, with all of it as text, and what was changed in it
    w.app.place_caret(line);
    w.ctrl(Key::E);
    w.key(Key::Num5);
    w.ctrl(Key::E);
    assert!(!w.open());
    let node = &w.nodes[&w.focus];
    assert_eq!((node.role(), node.value()), (Role::TextInput, Some("A = [[5, 2], [7, 4]]")));
    // an equation without a matrix, or one the grid cannot hold, opens in the box as before
    for latex in ["x^{2}", r"\begin{bmatrix} 1 \end{bmatrix}\begin{bmatrix} 2 \end{bmatrix}"] {
        let mut w = Window::new("box", &eq(latex));
        let at = w.app.nb.doc.atoms[0].start;
        w.app.place_caret(at);
        w.ctrl(Key::E);
        assert!(!w.open() && w.nodes[&w.focus].role() == Role::TextInput, "{latex}");
    }
}

#[test]
fn letters_and_the_menus_keys() {
    let mut w = Window::new("letters", "<p></p>");
    let ctx = w.ctx.clone();
    w.app.run(Cmd::InsertMatrix, &ctx);
    w.frames(vec![]);
    assert_eq!(w.key(Key::A), "a");
    w.key(Key::ArrowRight);
    assert_eq!(w.key(Key::F2), "All letters are typed now, also j and k. Empty");
    assert_eq!(w.key(Key::K), "k");
    assert_eq!(w.key(Key::Space), "k");
    assert_eq!(w.key(Key::J), "k j");
    assert!(w.key(Key::F1).starts_with("Type a number"));
    // what is for the document is refused, and the grid stays
    assert_eq!(w.ctrl(Key::B), "That is for the document. Press Escape to go back to it first.");
    assert!(w.open());
    // pasting does not reach the document behind it
    w.frames(vec![egui::Event::Paste("9".into())]);
    assert_eq!(w.app.nb.doc.text, "");
}

#[test]
fn not_in_the_student_preview() {
    let mut w = Window::new("locked", "<p>Text.</p>");
    w.app.nb.doc.read_only = true;
    let ctx = w.ctx.clone();
    w.app.run(Cmd::InsertMatrix, &ctx);
    w.frames(vec![]);
    assert!(!w.open());
    assert_eq!(w.app.status(), nb_native::doc::READ_ONLY);
}
