//! Writes down what a screen reader is given by every dialog box, key by key, so that two versions
//! of the program can be compared: run it twice on both with BOXES_OUT=<folder>, then compare the
//! folders with boxes_compare.py. It proves nothing by itself, so it is not one of the everyday tests:
//!
//!     BOXES_OUT=C:/tmp/new cargo test -p nb-native --test boxes -- --ignored --test-threads 1
//!
//! After every key the whole accessibility tree is written: each control's kind, name, value and
//! state, and which has the focus; also a number made from everything else in the tree (places on
//! the screen, links between controls), the status line, and the document. Each box gets a planned
//! list of keys, then keys at random (the same ones each time; ROUNDS=<n> for more). BOXES_PICTURE
//! and BOXES_PDF name a graph picture and a PDF with pictures: without them, the two boxes about
//! pictures not read in time and the search with results are left out. Headless and silent.

use eframe::egui;
use egui::accesskit::{Node, NodeId, Role};
use nb_native::app::NotebookApp;
use nb_native::doc::Document;
use nb_native::menus::Cmd;
use nb_native::notebook::Notebook;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;

struct Run {
    app: NotebookApp,
    ctx: egui::Context,
    text: String,
    step: usize,
}

fn out_folder() -> PathBuf {
    let out = PathBuf::from(std::env::var("BOXES_OUT").expect("BOXES_OUT names the folder to write in"));
    std::fs::create_dir_all(&out).unwrap();
    out
}

impl Run {
    fn new(name: &str, html: &str) -> Run {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let data = std::env::temp_dir().join(format!("nb-native-boxes-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        nb_native::app::set_fonts(&ctx);
        let mut app = NotebookApp::new(None);
        app.use_drafts_folder(data.join("recovery"));
        let mut nb = Notebook::new();
        nb.doc = Document::from_html(html);
        app.nb = nb;
        // (an equation's words come after a pause: they would depend on the computer's speed)
        app.set_setting_here("say_equations", serde_json::json!(false));
        let mut run = Run { app, ctx, text: String::new(), step: 0 };
        for _ in 0..3 {
            run.frame(vec![]);
        }
        run
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> (NodeId, NodeId, HashMap<NodeId, Node>) {
        // Ctrl and Shift are pressed before the key and let go after it, as on a keyboard
        let held = events.iter().find_map(|e| if let egui::Event::Key { modifiers, .. } = e { Some(*modifiers) } else { None }).unwrap_or_default();
        let mut events = events;
        if held != egui::Modifiers::NONE {
            events.insert(0, egui::Event::ModifiersChanged(held));
            events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        }
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let mut out = self.ctx.run_ui(input, |ui| self.app.frame(ui));
        out.textures_delta.clear();
        let update = out.platform_output.accesskit_update.expect("AccessKit is on");
        let root = update.tree.as_ref().map(|t| t.root).unwrap_or(update.nodes[0].0);
        (root, update.focus, update.nodes.into_iter().collect())
    }

    /// Sends the events, draws two more frames, and writes down what is there. Returns whether the
    /// tree has a dialog with `heading` in the words on it (the box is open).
    fn step(&mut self, what: &str, events: Vec<egui::Event>, heading: &str) -> bool {
        self.frame(events);
        self.frame(vec![]);
        let (root, focus, nodes) = self.frame(vec![]);
        self.step += 1;
        let _ = writeln!(self.text, "== {} {what}", self.step);
        let mut all = std::collections::hash_map::DefaultHasher::new();
        let mut open = false;
        let mut todo = vec![(root, 0usize, false)];
        while let Some((id, depth, inside)) = todo.pop() {
            let Some(n) = nodes.get(&id) else { continue };
            format!("{id:?}{n:?}").hash(&mut all);
            let inside = inside || n.role() == Role::Dialog;
            for c in n.children().iter().rev() {
                todo.push((*c, depth + 1, inside));
            }
            let (label, value) = (n.label().unwrap_or_default(), n.value().unwrap_or_default());
            open |= inside && (label.contains(heading) || value.contains(heading));
            if matches!(n.role(), Role::GenericContainer | Role::TextRun) && id != focus && label.is_empty() {
                continue;
            }
            let mut line = format!("{}{:?}", "  ".repeat(depth.min(8)), n.role());
            for (k, v) in [("", label), ("value ", value), ("description ", n.description().unwrap_or_default())] {
                if !v.is_empty() {
                    let _ = write!(line, " {k}{v:?}");
                }
            }
            if let Some(t) = n.toggled() {
                let _ = write!(line, " {t:?}");
            }
            if let (Some(p), Some(s)) = (n.position_in_set(), n.size_of_set()) {
                let _ = write!(line, " {p} of {s}");
            }
            if n.is_disabled() {
                line.push_str(" unavailable");
            }
            if n.is_read_only() {
                line.push_str(" read-only");
            }
            if let Some(p) = n.has_popup() {
                let _ = write!(line, " popup {p:?}");
            }
            if id == focus {
                line.push_str("  <<< FOCUS");
            }
            let _ = writeln!(self.text, "{line}");
        }
        let _ = writeln!(self.text, "status: {}", self.app.status());
        // (a graph's id is made from the time, so it is written as graph-1, graph-2...)
        let mut document = format!("{} caret {:?} graphs {}", self.app.nb.doc.to_html(), self.app.caret_and_anchor(), serde_json::to_string(&self.app.nb.graphs).unwrap_or_default());
        for (k, id) in self.app.nb.graphs.iter().map(|(id, _)| id.clone()).enumerate() {
            document = document.replace(&id, &format!("graph-{}", k + 1));
        }
        let _ = writeln!(self.text, "document: {document}");
        let _ = writeln!(self.text, "everything: {:016x}", all.finish());
        open
    }

    fn save(&self, name: &str) {
        std::fs::write(out_folder().join(format!("{name}.txt")), &self.text).unwrap();
    }
}

fn key(k: egui::Key, modifiers: egui::Modifiers) -> Vec<egui::Event> {
    [true, false].map(|pressed| egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers }).to_vec()
}

/// One word of a plan: a key ("tab", "s+tab", "c+enter", "down", "x") or typed text ("t:x^2_+_1").
fn events(word: &str) -> Vec<egui::Event> {
    if let Some(t) = word.strip_prefix("t:") {
        return vec![egui::Event::Text(t.replace('_', " "))];
    }
    let (mut m, mut name) = (egui::Modifiers::NONE, word);
    while let Some((a, b)) = name.split_once('+') {
        match a {
            "s" => m.shift = true,
            _ => (m.ctrl, m.command) = (true, true),
        }
        name = b;
    }
    use egui::Key::*;
    let k = match name {
        "tab" => Tab, "enter" => Enter, "esc" => Escape, "space" => Space, "up" => ArrowUp, "down" => ArrowDown, "left" => ArrowLeft,
        "right" => ArrowRight, "home" => Home, "end" => End, "back" => Backspace, "del" => Delete, "pgdn" => PageDown, "pgup" => PageUp,
        other => egui::Key::from_name(&other.to_uppercase()).unwrap_or_else(|| panic!("no key {other}")),
    };
    let mut e = key(k, m);
    if name.len() == 1 && !m.ctrl {
        e.insert(1, egui::Event::Text(if m.shift { name.to_uppercase() } else { name.into() }));
    }
    e
}

const EQ: &str = r#"<p>Start</p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="y = x^{2} - 4" data-display="true"></span></p><p>End</p>"#;
const HEADINGS: &str = "<h1>Section 3.1</h1><p>one</p><h2>Example 1</h2><p>two</p><h2>Example 2</h2><p>three</p><h1>Section 3.2</h1><p>four</p>";
const WRONG: &str = "<p>We take teh sine of the the angle.</p><p>Teh answer is teh secnd one, not a realy big nubmer.</p>";

type Open = fn(&mut Run);
/// Each box: a name, the document, how to open it, a name that is on it, and the planned keys. The
/// plan is in parts; the box is opened afresh for each.
fn boxes() -> Vec<(&'static str, &'static str, Open, &'static str, Vec<&'static str>)> {
    fn cmd(r: &mut Run, c: Cmd) {
        let ctx = r.ctx.clone();
        r.app.run(c, &ctx);
    }
    /// The caret on the equation's line (the second), and frames so that the window knows it.
    fn on_equation(r: &mut Run) {
        r.app.place_caret(7);
        r.frame(vec![]);
        r.frame(vec![]);
    }
    fn graph(r: &mut Run) {
        on_equation(r);
        cmd(r, Cmd::ExploreGraph);
        for _ in 0..3 {
            r.frame(vec![]);
        }
    }
    /// Teacher mode on, and the caret on the graph's own line.
    fn student_graph(r: &mut Run) {
        graph(r);
        cmd(r, Cmd::GraphClose);
        cmd(r, Cmd::TeacherMode);
        if r.app.status().contains("off") {
            cmd(r, Cmd::TeacherMode); // it was on already
        }
        let at = r.app.nb.doc.text.find("\nGraph").map(|b| r.app.nb.doc.text[..b].chars().count() + 1).unwrap_or(0);
        r.app.place_caret(at);
        r.frame(vec![]);
        r.frame(vec![]);
        cmd(r, Cmd::StudentGraph);
    }
    vec![
        ("equation", "<p>Hello</p>", |r| cmd(r, Cmd::InsertEquation), "Insert equation",
         vec!["t:x^2_+_1 tab s+tab tab enter", "t:x^( enter t:2) enter", "t:\\frac{1}{2} tab tab space", "t:y=2 esc", "enter tab enter"]),
        ("equation-edit", EQ, |r| { on_equation(r); cmd(r, Cmd::EditEquation) }, "Edit equation", vec!["end t:+1 enter", "tab tab enter", "home t:( enter esc"]),
        ("find", HEADINGS, |r| cmd(r, Cmd::Find), "Find", vec!["t:Example enter", "t:three tab tab enter", "t:nothing enter", "tab tab tab enter", "t:o tab space esc"]),
        ("replace", HEADINGS, |r| cmd(r, Cmd::Replace), "Replace", vec!["t:Example tab t:Problem tab tab tab enter", "t:zzz tab tab tab tab enter", "t:one tab t:1 s+tab enter", "tab tab tab tab tab enter", "esc"]),
        ("search", "<p>Start</p>", |r| cmd(r, Cmd::SearchPdfs), "Search all PDFs", vec!["t:rule enter down up enter", "tab enter", "tab tab enter", "enter esc"]),
        ("headings", HEADINGS, |r| cmd(r, Cmd::HeadingList), "Headings", vec!["down down up enter", "up down down down down enter", "down space", "tab s+tab esc", "end home enter"]),
        ("keys", "<p>Start</p>", |r| cmd(r, Cmd::Keys), "Keyboard shortcuts", vec!["down down down up tab", "up tab enter", "end down enter esc"]),
        ("settings", "<p>Start</p>", |r| cmd(r, Cmd::Settings), "Settings",
         vec!["space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space",
              "s+tab enter", "tab tab space esc"]),
        ("about", "<p>Start</p>", |r| cmd(r, Cmd::About), "OK", vec!["enter", "tab tab space", "esc"]),
        ("graph-menu", EQ, |r| { graph(r); cmd(r, Cmd::GraphMenu) }, " arrow ",
         vec!["down down up end home enter", "right left down right down down left down right enter", "down down enter", "down down down enter", "down down down down enter esc esc", "end enter", "up up enter",
              "s", "t enter", "l enter", "p enter down enter", "right right left left left", "tab s+tab esc", "c+enter esc"]),
        ("ask", EQ, |r| { graph(r); cmd(r, Cmd::GraphSecant) }, "OK", vec!["t:abc enter t:2 enter", "back back t:1.5 tab enter", "tab tab enter", "t:3 esc", "enter"]),
        ("student-graph", EQ, student_graph, "Graph for students",
         vec!["space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space tab space",
              "tab space s+tab s+tab s+tab enter", "s+tab enter", "s+tab s+tab enter", "space esc"]),
        ("spelling", WRONG, |r| { r.app.place_caret(0); r.frame(vec![]); cmd(r, Cmd::Spelling) }, "Spelling",
         vec!["down up enter enter", "tab tab tab enter", "down down enter esc", "tab tab tab tab enter tab tab tab tab tab enter", "tab tab tab tab tab tab enter", "s+tab enter", "tab back back t:x enter enter enter enter enter"]),
        ("table", "<p>Start</p>", |r| cmd(r, Cmd::InsertTable), "Insert table", vec!["enter tab tab", "back t:0 enter back t:3 tab back t:999 enter back back back t:2 tab space tab enter", "tab tab tab tab enter", "t:x enter esc"]),
        ("interval", EQ, |r| { on_equation(r); cmd(r, Cmd::Interval) }, "Interval", vec!["t:[0,_2pi] enter", "t:nonsense enter esc", "t:0_<_x_<=_pi tab enter", "tab tab enter"]),
        ("graph-box", "<p>Start</p>", |r| cmd(r, Cmd::InsertGraph), "Graph from equations", vec!["t:y_=_x^2 c+enter", "t:y_=_x^2 enter t:y_=_2x+3 tab enter", "t:hello_there c+enter esc", "c+enter tab tab enter"]),
        ("convert", EQ, |r| { on_equation(r); cmd(r, Cmd::ConvertMath) }, "Convert math",
         vec!["t:+1 tab space tab space tab space tab space tab space tab space tab space tab tab space tab space", "t:x^( c+enter esc", "tab tab tab tab tab tab tab tab tab tab enter", "tab tab tab tab tab tab tab tab tab tab tab enter"]),
        ("guide", "<p>Start</p>", |r| cmd(r, Cmd::UserGuide), "Close", vec!["h h h s+h down down enter", "s+h down enter h", "end enter pgdn enter down enter down enter down enter down enter", "t:abc back esc"]),
    ]
}

struct Random(u64);
impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 9) as usize) % n
    }
}
const KEYS: [&str; 34] = [
    "tab", "tab", "tab", "tab", "tab", "s+tab", "s+tab", "up", "down", "down", "left", "right", "right", "home", "end", "enter", "enter", "enter", "space", "space", "space", "esc", "back", "del", "s", "t", "h", "x",
    "1", "2", "c+enter", "t:x^2", "t:teh", "pgdn",
];

#[test]
#[ignore = "writes a transcript to compare two versions with"]
fn every_box_planned() {
    for (name, html, open, heading, plans) in boxes() {
        let mut r = Run::new(name, html);
        for plan in plans {
            // each part starts from the same document, with no box open
            for _ in 0..4 {
                r.step("esc", events("esc"), heading);
            }
            r.app.nb.doc = Document::from_html(html);
            r.app.nb.graphs.clear();
            r.app.place_caret(0);
            r.frame(vec![]);
            open(&mut r);
            assert!(r.step(&format!("OPEN {name}"), vec![], heading), "{name} did not open: {}", r.text.rsplit("== ").next().unwrap());
            for w in plan.split_whitespace() {
                r.step(w, events(w), heading);
            }
        }
        r.save(&format!("planned-{name}"));
    }
}

#[test]
#[ignore = "writes a transcript to compare two versions with"]
fn every_box_at_random() {
    let rounds: u64 = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(4);
    let mut opened = 0;
    for (name, html, open, heading, _) in boxes() {
        for round in 0..rounds {
            let mut r = Run::new(name, html);
            let mut random = Random(0x9E37_79B9_7F4A_7C15 ^ (round * 7919 + name.len() as u64 * 104_729 + 1));
            let mut is_open = false;
            for _ in 0..60 {
                if !is_open {
                    for _ in 0..3 {
                        r.frame(events("esc"));
                    }
                    open(&mut r);
                    is_open = r.step(&format!("OPEN {name}"), vec![], heading);
                    opened += is_open as usize;
                }
                let w = KEYS[random.below(KEYS.len())];
                is_open = r.step(w, events(w), heading);
            }
            r.save(&format!("random-{name}-{round}"));
        }
    }
    println!("opened {opened} times");
}

/// The boxes that need something to have happened first: a newer version found, drafts left by a
/// program that stopped, a picture that was not read in time, a PDF to search. The sound guide is
/// here too: its questions are chosen by the clock, so what it can say is collected over many
/// rounds and written in alphabetical order.
#[test]
#[ignore = "writes a transcript to compare two versions with"]
fn rare_boxes() {
    let cmd = |r: &mut Run, c: Cmd| {
        let ctx = r.ctx.clone();
        r.app.run(c, &ctx);
    };
    let plan = |r: &mut Run, keys: &str, heading: &str| {
        for w in keys.split_whitespace() {
            r.step(w, events(w), heading);
        }
    };
    let wait = |r: &mut Run, what: &str, done: &dyn Fn(&NotebookApp) -> bool| {
        let start = std::time::Instant::now();
        while !done(&r.app) {
            assert!(start.elapsed().as_secs() < 120, "{what}: {}", r.app.status());
            std::thread::sleep(std::time::Duration::from_millis(50));
            r.frame(vec![]);
        }
    };

    // a newer version
    let answer = std::env::temp_dir().join(format!("nb-native-boxes-{}-releases.json", std::process::id()));
    std::fs::write(&answer, r#"[{"tag_name": "v0.9.99", "draft": false, "html_url": "https://github.com/ahemyaz06/math-notebook/releases/tag/v0.9.99"}]"#).unwrap();
    unsafe { std::env::set_var("MATH_NOTEBOOK_UPDATE_FILE", &answer) };
    let mut r = Run::new("update", "<p>Start</p>");
    for keys in ["tab tab s+tab enter", "tab tab enter", "esc", "tab space", "enter tab x enter"] {
        plan(&mut r, "esc esc", "newer version");
        cmd(&mut r, Cmd::CheckUpdates);
        wait(&mut r, "the update check", &|a| !a.update_checking());
        assert!(r.step("OPEN update", vec![], "newer version"));
        plan(&mut r, keys, "newer version");
    }
    r.save("rare-update");

    // drafts of a program that stopped
    for (k, keys) in ["down up enter", "down tab enter", "tab tab tab enter", "down tab tab tab tab enter tab enter", "esc", "down down space tab space"].iter().enumerate() {
        let mut r = Run::new(&format!("recovery-{k}"), "<p></p>");
        let folder = PathBuf::from(std::env::var("MATH_NOTEBOOK_DATA").unwrap()).join("recovery");
        for (n, name) in ["Homework 3", "Limits", "Quiz"].iter().enumerate() {
            let mut nb = Notebook::new();
            nb.name = name.to_string();
            nb.doc = Document::from_html(&format!("<p>Work {n}</p>"));
            let from = std::env::temp_dir().join(format!("nb-native-boxes-{}-draft-{k}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&from);
            nb_native::drafts::Drafts::in_folder(from.clone()).write(&nb, 3).unwrap();
            let file = std::fs::read_dir(&from).unwrap().flatten().next().unwrap().path();
            let mut v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
            v["updated"] = serde_json::json!(1_796_000_000_000.0 + n as f64 * 3_600_000.0);
            let stem = file.file_stem().unwrap().to_string_lossy().to_string();
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("4294967-{}.json", &stem[stem.find('-').unwrap() + 1..])), v.to_string()).unwrap();
            let _ = std::fs::remove_dir_all(&from);
        }
        cmd(&mut r, Cmd::Recover);
        assert!(r.step("OPEN recovery", vec![], "Recover unsaved work"), "{}", r.text);
        plan(&mut r, keys, "Recover unsaved work");
        r.save(&format!("rare-recovery-{k}"));
    }

    // a pasted picture that is not read in time, and a PDF's pictures (the course files, when here)
    if let Some(picture) = std::env::var_os("BOXES_PICTURE").map(PathBuf::from) {
        let bytes = std::fs::read(picture).unwrap();
        for (k, keys) in ["tab s+tab tab tab enter", "tab tab space", "esc", "tab enter"].iter().enumerate() {
            let mut r = Run::new(&format!("paste-{k}"), "<p>My notes</p>");
            r.app.paste_picture(bytes.clone(), std::time::Duration::from_millis(1));
            wait(&mut r, "the paste", &|a| a.paste_timed_out_asking());
            assert!(r.step("OPEN paste-timed-out", vec![], "not read in time"));
            plan(&mut r, keys, "not read in time");
            r.save(&format!("rare-paste-{k}"));
            wait(&mut r, "the paste read again", &|a| !a.picture_pasting());
        }
    }
    if let Some(pdf) = std::env::var_os("BOXES_PDF").map(PathBuf::from) {
        unsafe { std::env::set_var("MATH_NOTEBOOK_PICTURE_LIMIT_MS", "1") };
        let mut r = Run::new("pdf", "<p>Start</p>");
        r.app.import_pdf_path(&pdf);
        wait(&mut r, "the PDF", &|a| a.importing.is_none());
        wait(&mut r, "the pictures", &|a| a.timed_out_asking().is_some());
        assert!(r.step("OPEN timed-out", vec![], "not read in time"));
        plan(&mut r, "tab tab s+tab tab enter", "not read in time");
        for keys in ["t:the enter down down up enter", "t:continuous tab enter down enter", "t:zzzz enter esc"] {
            r.app.nb.doc = Document::from_html("<p>Start</p>");
            r.app.place_caret(0);
            cmd(&mut r, Cmd::SearchPdfs);
            assert!(r.step("OPEN search", vec![], "Search all PDFs"));
            plan(&mut r, keys, "Search all PDFs");
        }
        r.save("rare-pdf");
    }

    // the sound guide
    let mut said = std::collections::BTreeSet::new();
    for round in 0..40 {
        let mut r = Run::new("sound", "<p>Start</p>");
        cmd(&mut r, Cmd::SoundGuide);
        assert!(r.step("OPEN sound-guide", vec![], "Sound guide"));
        let more = ["enter tab enter", "enter tab tab enter enter", "enter s+tab tab tab tab enter tab enter", "tab tab tab tab enter tab enter", "tab enter tab tab enter esc"][round % 5];
        plan(&mut r, &format!("enter enter {more}"), "Sound guide");
        for part in r.text.split("== ").skip(1) {
            let part = &part[part.find(' ').unwrap_or(0)..];
            // (without the number: what the clock chose changes it)
            said.insert(part.lines().filter(|l| !l.starts_with("everything:")).collect::<Vec<_>>().join("\n"));
        }
    }
    std::fs::write(out_folder().join("rare-sound-guide.txt"), said.into_iter().collect::<Vec<_>>().join("\n----\n")).unwrap();
}
