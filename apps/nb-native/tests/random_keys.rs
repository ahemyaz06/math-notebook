//! Keys pressed at random in a document with three graphs of functions and one of vertices and
//! edges, now and then with a matrix being written, as a person might hit anything. After
//! every key the document must still be whole: the caret inside the text, each graph on a line of
//! its own with its description untouched. At the end it is saved and read back.
//! Headless and silent; with MATH_NOTEBOOK_TEST=1 nothing can open on the screen (outside.rs).
//! More rounds: ROUNDS=200 (about 25 seconds each hundred in a release build). Round n alone: FIRST=n ROUNDS=1.

use eframe::egui;
use egui::Key::*;
use nb_native::app::NotebookApp;
use nb_native::doc::Document;
use nb_native::menus::Cmd;
use nb_native::notebook::Notebook;

/// A plain random number generator (xorshift): the same seed presses the same keys again.
struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 9) as usize) % n
    }
}

const GRAPHS: [&str; 9] = [
    r"y = x^{2} - 4",
    r"y = \sin(x)",
    r"y = \frac{1}{x}",
    r"y = |x - 1|",
    r"y = \ln(x)",
    r"y = \tan(x)",
    r"f(x) = \begin{cases} x^2 & x < 0 \\ x + 1 & x \ge 0 \end{cases}",
    "y = 0",
    r"y = e^{\frac{1}{x}}",
];
const KEYS: [egui::Key; 44] = [
    ArrowDown, ArrowUp, ArrowLeft, ArrowRight, ArrowRight, ArrowDown, Home, End, Enter, Enter, Escape, Escape, Space, Tab, Backspace, Delete, F4, M, N, P, L, I, C, X,
    V, Z, Y, A, G, D, T, S, H, W, Q, E, B, U, PageDown, PageUp, Num1, Num2, F9, F3,
];

fn frame(app: &mut NotebookApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0));
    let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
    ctx.run_ui(input, |ui| app.frame(ui)).textures_delta.clear();
}

fn press(key: egui::Key, shift: bool, ctrl: bool) -> Vec<egui::Event> {
    let modifiers = egui::Modifiers { shift, ctrl, command: ctrl, ..Default::default() };
    let mut events = vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
    if !ctrl && key.name().len() == 1 {
        events.push(egui::Event::Text(if shift { key.name().into() } else { key.name().to_lowercase() }));
    }
    events
}

/// The key let go of: without it egui takes the next press for the key held down.
fn let_go(key: egui::Key) -> Vec<egui::Event> {
    vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]
}

/// `words_pasted`: part of a description, or a graph pasted as plain text, is only words, so
/// such words may be on any line then.
fn check(app: &NotebookApp, words_pasted: bool) {
    let d = &app.nb.doc;
    let (a, b) = app.selected_range();
    assert!(a <= b && b <= d.text.chars().count(), "the caret is outside the text");
    assert_eq!(d.text.split('\n').count(), d.blocks.len(), "one block for each line");
    for l in 0..d.blocks.len() {
        let t = d.line_text(l);
        match d.blocks[l].attr("data-graph-id") {
            Some(id) => {
                let Some((_, g)) = app.nb.graphs.iter().find(|(k, _)| k == id) else { panic!("a line whose graph is gone") };
                let end = if g.get("diagram").is_some() { "Press Enter to explore it." } else { "by sound." };
                assert!(t.starts_with("Graph: Description: ") && t.ends_with(end), "graph line broken: {t}");
            }
            None => assert!(words_pasted || !t.contains("Description: "), "a description on a line that is no graph: {t}"),
        }
    }
}

#[test]
fn any_key_anywhere() {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let data = std::env::temp_dir().join(format!("nb-native-random-{}", std::process::id()));
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (first, rounds) = (number("FIRST", 1), number("ROUNDS", 6));
    for round in first..first + rounds {
        let mut random = Random(round.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        nb_native::app::set_fonts(&ctx);
        let mut app = NotebookApp::new(None);
        app.use_drafts_folder(data.join(round.to_string()));
        let part = |latex: &str| {
            let latex = latex.replace('&', "&amp;").replace('<', "&lt;");
            format!(r#"<h2>Question</h2><p>Some text.</p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="{latex}" data-display="true"></span></p><p>After.</p>"#)
        };
        app.nb.doc = Document::from_html(&(0..3).map(|_| part(GRAPHS[random.below(GRAPHS.len())])).collect::<String>());
        frame(&mut app, &ctx, vec![]);
        for line in [10, 6, 2] {
            let (start, _) = app.nb.doc.line_range(line);
            app.place_caret(start);
            frame(&mut app, &ctx, vec![]);
            for (key, ctrl) in [(G, true), (Escape, false)] {
                frame(&mut app, &ctx, press(key, false, ctrl));
                frame(&mut app, &ctx, let_go(key));
            }
        }
        // under the first graph, a graph of vertices and edges
        app.run(Cmd::InsertDiagram, &ctx);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![egui::Event::Text("A-B, B-C, C-A, C->D 5".into())]);
        frame(&mut app, &ctx, press(Enter, false, true));
        frame(&mut app, &ctx, let_go(Enter));
        assert_eq!(app.nb.graphs.len(), 4, "{}", app.status());
        let mut pressed: Vec<String> = vec![];
        let mut words_pasted = false;
        *nb_native::outside::COPIED.lock().unwrap() = None;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for _ in 0..500 {
                let key = KEYS[random.below(KEYS.len())];
                let (shift, ctrl) = (random.below(3) == 0, random.below(4) == 0);
                let ctrl = ctrl && !matches!(key, S | P | N | W | Q | F9 | F3 | F4);
                pressed.push(format!("{}{}{}", if ctrl { "Ctrl+" } else { "" }, if shift { "Shift+" } else { "" }, key.name()));
                if random.below(60) == 0 {
                    pressed.push("Matrix".into());
                    app.run(Cmd::InsertMatrix, &ctx);
                }
                frame(&mut app, &ctx, press(key, shift, ctrl));
                frame(&mut app, &ctx, let_go(key));
                words_pasted |= ctrl && key == V && nb_native::clipboard::read_text().is_some_and(|t| t.contains("Description: "));
                check(&app, words_pasted);
            }
            let html = app.nb.doc.to_html();
            assert_eq!(Document::from_html(&html).to_html(), html, "saved and read back");
            // (a graph whose line was deleted is not saved)
            let on_lines: std::collections::HashSet<&str> = app.nb.doc.blocks.iter().filter_map(|b| b.attr("data-graph-id")).collect();
            assert_eq!(Notebook::from_json(&app.nb.to_json()).unwrap().graphs.len(), on_lines.len());
        }));
        assert!(result.is_ok(), "round {round}, after {}", pressed[pressed.len().saturating_sub(25)..].join(" "));
    }
    let _ = std::fs::remove_dir_all(data);
}
