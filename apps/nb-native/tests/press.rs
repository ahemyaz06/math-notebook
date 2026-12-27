//! Keys from a text file, and what the program says after each: to try many cases without building
//! again. It checks nothing itself. Without PRESS (the file) it does nothing. No window opens.
//!
//!   MATH_NOTEBOOK_TEST=1 PRESS=cases.txt cargo test -p nb-native --test press -- --nocapture
//!
//! One step on a line; `#` begins a remark. Every case starts in a new notebook:
//!   case <name>            html <p>...</p> (the document)      eq <LaTeX> (a line added at the end)
//!   type <text>            key Ctrl+Shift+E Down Enter         run InsertTable (a command by name)
//!   line <n>               (cursor to the start of line n, from 1)
//!   show                   (the lines, equations with their words)   focus (what has the focus)
//!   reload                 (saved and opened)                  source (the document as HTML)
use eframe::egui;
use egui::accesskit::{Node, NodeId};
use nb_native::app::NotebookApp;
use nb_native::doc::{AtomKind, Document};
use nb_native::menus::{Cmd, Entry, menus, parse_key};
use nb_native::notebook::Notebook;
use std::collections::HashMap;

struct Window {
    app: NotebookApp,
    ctx: egui::Context,
    focus: NodeId,
    nodes: HashMap<NodeId, Node>,
}

fn command(name: &str) -> Option<Cmd> {
    fn walk(entries: &[Entry], name: &str) -> Option<Cmd> {
        entries.iter().find_map(|e| match e {
            Entry::Item(_, _, c) if format!("{c:?}").eq_ignore_ascii_case(name) => Some(*c),
            Entry::Check(_, c) if format!("{c:?}").eq_ignore_ascii_case(name) => Some(*c),
            Entry::Sub(_, inner) => walk(inner, name),
            _ => None,
        })
    }
    menus().iter().find_map(|(_, entries)| walk(entries, name))
}

impl Window {
    fn new(n: usize) -> Window {
        let data = std::env::temp_dir().join(format!("nb-press-{}", std::process::id()));
        // SAFETY: the same values for the whole program
        unsafe {
            std::env::set_var("MATH_NOTEBOOK_TEST", "1");
            std::env::set_var("MATH_NOTEBOOK_DATA", &data);
        }
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        nb_native::app::set_fonts(&ctx);
        let mut app = NotebookApp::new(None);
        app.use_drafts_folder(data.join(n.to_string()));
        let mut w = Window { app, ctx, focus: NodeId(0), nodes: HashMap::new() };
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
            if let Some(update) = out.platform_output.accesskit_update {
                self.focus = update.focus;
                self.nodes.extend(update.nodes);
            }
        }
    }
    /// The words of a line, an equation as MathCAT says it.
    fn line(&self, l: usize) -> String {
        let d = &self.app.nb.doc;
        let (start, end) = d.line_range(l);
        let mut out = String::new();
        let mut at = start;
        let chars: Vec<char> = d.text.chars().collect();
        for (_, a) in d.equations().filter(|(_, a)| start <= a.start && a.end() <= end) {
            out.extend(&chars[at..a.start]);
            if let AtomKind::Equation { latex, .. } = &a.kind {
                let words = nb_native::speech::latex_to_mathml(latex, true).and_then(|m| nb_core::speech::speak(&[m])).map(|mut w| w.pop().flatten());
                out += &format!("<<{latex} | {}>>", words.ok().flatten().unwrap_or("NO WORDS".into()));
            }
            at = a.end();
        }
        out.extend(&chars[at..end]);
        out
    }
    fn show(&self) {
        let (caret, anchor) = self.app.caret_and_anchor();
        println!("    caret {caret}, anchor {anchor}, on line {}", self.app.nb.doc.line_of(caret) + 1);
        for l in 0..self.app.nb.doc.blocks.len() {
            println!("    {}: [{}] {}", l + 1, self.app.nb.doc.blocks[l].kind_words(), self.line(l));
        }
    }
    fn focus(&self) -> String {
        self.nodes.get(&self.focus).map_or("nothing".into(), |n| format!("{:?} {:?} {:?}", n.role(), n.label().unwrap_or(""), n.value().unwrap_or("")))
    }
    fn step(&mut self, word: &str, rest: &str) -> Result<(), String> {
        match word {
            "html" => self.app.nb.doc = Document::from_html(rest),
            "eq" => {
                let latex = rest.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
                let html = self.app.nb.doc.to_html();
                let before = if self.app.nb.doc.text.is_empty() && self.app.nb.doc.atoms.is_empty() { String::new() } else { html };
                self.app.nb.doc = Document::from_html(&format!(r#"{before}<p class="eq-line"><span class="eq" contenteditable="false" data-latex="{latex}" data-display="true"></span></p>"#));
            }
            "type" => {
                for c in rest.chars() {
                    self.frames(vec![egui::Event::Text(c.to_string())]);
                }
            }
            "key" => {
                for name in rest.split_whitespace() {
                    let k = parse_key(name).ok_or(format!("no key {name}"))?;
                    let modifiers = egui::Modifiers { ctrl: k.ctrl, command: k.ctrl, shift: k.shift, alt: k.alt, ..Default::default() };
                    let mut events = vec![egui::Event::Key { key: k.key, physical_key: None, pressed: true, repeat: false, modifiers }];
                    let letter = k.key.symbol_or_name();
                    if !k.ctrl && !k.alt && letter.chars().count() == 1 && !letter.starts_with(['⏴', '⏵', '⏶', '⏷']) {
                        events.push(egui::Event::Text(if k.shift { letter.into() } else { letter.to_lowercase() }));
                    } else if !k.ctrl && !k.alt && k.key == egui::Key::Space {
                        events.push(egui::Event::Text(" ".into()));
                    }
                    self.app.say("");
                    self.frames(events);
                    self.frames(vec![egui::Event::Key { key: k.key, physical_key: None, pressed: false, repeat: false, modifiers }]);
                    println!("  {name} -> {:?}", self.app.status());
                }
                return Ok(());
            }
            "run" => {
                let ctx = self.ctx.clone();
                self.app.say("");
                self.app.run(command(rest).ok_or(format!("no command {rest}"))?, &ctx);
            }
            "line" => {
                let l: usize = rest.parse().map_err(|_| "which line?")?;
                let at = self.app.nb.doc.line_range(l.saturating_sub(1)).0;
                self.app.place_caret(at);
            }
            "show" => {
                self.show();
                return Ok(());
            }
            "focus" => {
                println!("  focus: {}", self.focus());
                if let Some(words) = self.app.dialog_words() {
                    println!("  box: {words}");
                }
                return Ok(());
            }
            "reload" => self.app.nb = Notebook::from_json(&self.app.nb.to_json())?,
            "source" => {
                println!("  {}", self.app.nb.doc.to_html());
                return Ok(());
            }
            _ => return Err(format!("no step {word}")),
        }
        self.frames(vec![]);
        println!("  {word} {rest} -> {:?}", self.app.status());
        Ok(())
    }
}

#[test]
fn press() {
    let Ok(file) = std::env::var("PRESS") else { return };
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut window: Option<Window> = None;
    let (mut cases, mut lost) = (0, false);
    for line in text.lines().map(str::trim_start).filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let (word, rest) = line.split_once(' ').unwrap_or((line.trim(), ""));
        if word == "case" {
            cases += 1;
            println!("\n== {rest}");
            (window, lost) = (Some(Window::new(cases)), false);
            continue;
        }
        let Some(w) = window.as_mut().filter(|_| !lost) else { continue };
        // a panic is a finding: the case ends there and the next one goes on
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.step(word, rest))) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => println!("  !! {e}: {line}"),
            Err(_) => {
                println!("  PANIC at: {line}");
                lost = true;
            }
        }
    }
    println!("\n{cases} cases");
}
