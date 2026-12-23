//! The window: Windows menus, the document as one edit field (read by NVDA line by line, as in
//! Word), equations said in MathCAT's words when the cursor comes to them, and graph mode.

use crate::outside::Ask;
use crate::doc::{AtomKind, Block, Document};
use crate::equation::{latex_to_plain, plain_to_latex};
use crate::graph;
use crate::graph_mode::{GKey, GraphMode, Out};
use crate::menus::{self, Cmd, Shortcut};
use crate::notebook::Notebook;
use crate::sound::Engine;
use crate::speech::Speech;
use eframe::egui::{self, Color32, FontFamily, FontId, Key, Stroke, text::CCursor, text::CCursorRange, text::LayoutJob, text::TextFormat};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

// The program's one window is one type, NotebookApp (below). What it does is in these files, by
// subject; each adds its functions to NotebookApp and sees its private fields.
mod checking;
mod clipboard;
mod commands;
mod diagrams;
mod matrices;
mod dialogs;
mod drawing;
mod equations;
mod files;
mod graphs;
mod guides;
mod importing;
mod keys;
mod moving;
mod screen_reader;
mod spelling;
mod tables;
mod updates;
use dialogs::Dialog;

pub const DOC_ID: &str = "document";
/// Menu clicks, put here by the menu bar's handler (main.rs) and taken by the next frame.
pub static MENU_EVENTS: std::sync::Mutex<Vec<muda::MenuId>> = std::sync::Mutex::new(Vec::new());
/// A held arrow key's repeat is faster than this, so lines passed by stay quiet.
const ANNOUNCE_PAUSE: Duration = Duration::from_millis(90);
/// Said in Settings when Tectonic is not found (the typeset check of PDF readings needs it).
pub const TECTONIC_MISSING: &str = "Tectonic was not found, so equations read from PDFs are not checked by typesetting them again. To add the check, put tectonic.exe in a folder tools\\tectonic beside Math Notebook. Tectonic downloads TeX files from the internet the first time it runs.";

#[derive(Clone)]
struct Snapshot {
    doc: Document,
    cursor: (usize, usize),
}

/// A spelling mistake in the document, in characters of the document's text.
#[derive(Clone, Debug)]
pub struct Mistake {
    pub start: usize,
    pub end: usize,
    pub word: String,
    pub action: String,
    pub suggestions: Vec<String>,
    pub line: usize,
}

/// A PDF being read: its document id in nb-core's store, the next page to add, how many.
pub struct ImportJob {
    pub id: String,
    pub next: usize,
    pub total: usize,
    pub name: String,
    polled: Option<Instant>,
}

/// A PDF whose pages are all in but some of whose pictures are still being described: their
/// waiting lines are filled in as the descriptions arrive.
struct PictureWait {
    id: String,
    name: String,
    /// How many polls in a row found the picture queue empty (twice: nothing more will come).
    idle: u8,
    polled: Instant,
}

pub struct NotebookApp {
    /// nb-core's background reader (made the first time a PDF is imported).
    reader: Option<nb_core::reader::Reader>,
    /// The PDF whose pages are being added.
    pub importing: Option<ImportJob>,
    /// PDFs whose pictures are still being described.
    picture_waits: Vec<PictureWait>,
    /// What was copied last in this window, as HTML, and the graphs in it.
    copied: (String, Vec<(String, serde_json::Value)>),
    /// A pasted picture being read in the background: its bytes, and where the reading comes.
    pasting: Option<(Vec<u8>, std::sync::mpsc::Receiver<Result<serde_json::Value, String>>)>,
    /// Pictures that ran out of time and were already asked about (PDF id, page, line), so the
    /// message is not raised again on every poll. "Try again" takes a picture out again.
    timed_out_seen: std::collections::HashSet<(String, u64, i64)>,
    /// The main window (for the accessible document's child window), when there is one.
    pub hwnd: Option<isize>,
    /// The document as a UI Automation text document (Settings: "Equations inside the document").
    #[cfg(windows)]
    uia: Option<crate::uiadoc::UiaDoc>,
    /// When its content was last built: the document's revision, and whether words were missing.
    uia_built: (u64, bool, Option<Instant>),
    /// A sound guide's script being played: when it started, its events, the next one, and the
    /// graph's window to put back afterwards.
    guide_sound: Option<(Instant, crate::soundguide::Script, usize, (Option<[f64; 2]>, Option<[f64; 2]>))>,
    pub nb: Notebook,
    pub path: Option<PathBuf>,
    saved_rev: u64,
    speech: Speech,
    engine: Engine,
    status: String,
    status_flip: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    burst_open: bool,
    last_edit: Instant,
    /// Lines typed on since the last pause: checked quietly when typing stops (check as I type).
    live_lines: Vec<usize>,
    /// The document's revision last seen by check as I type, and when it last changed.
    live_rev: u64,
    live_edit: Instant,
    /// The line the caret has just come to: a line that does not follow dings again on each visit.
    live_arrived: Option<usize>,
    /// Whether Tectonic is there (looked for once, when Settings first needs it).
    tectonic_found: Option<bool>,
    /// (caret, other end of the selection), in characters
    cursor: (usize, usize),
    set_cursor: Option<(usize, usize)>,
    dialog: Option<Dialog>,
    graph: Option<GraphMode>,
    /// The graph of vertices and edges that is open instead (never both).
    diagram: Option<diagrams::DiagramMode>,
    /// The matrix that is being written instead (never two of the three).
    matrix: Option<matrices::MatrixMode>,
    menubar: Option<menus::MenuBar>,
    shortcuts: Vec<(Shortcut, Cmd)>,
    last_line: usize,
    announced_eq: Option<(usize, String)>,
    /// The text an equation was just turned into (Ctrl+T, Ctrl+L, Ctrl+Shift+E): start, end and
    /// the text itself, so Ctrl+Shift+E turns that piece back, not the whole sentence around it.
    from_equation: Option<(usize, usize, String, String)>,
    pending_announce: Option<(Instant, String)>,
    /// A check for a newer version on its way (Help > Check for updates, or at start): whether
    /// the user asked for it (then every outcome is said, else only a newer version), and where
    /// its outcome arrives.
    update_check: Option<(bool, std::sync::mpsc::Receiver<crate::update::Outcome>)>,
    prefetched_rev: u64,
    timed_out_asked: Option<Instant>,
    /// A thread is fetching equations' words now (one at a time: a thread per change piled up
    /// while a PDF's pages came in, all asking MathCAT for the same equations).
    prefetching: Arc<std::sync::atomic::AtomicBool>,
    settings: serde_json::Map<String, serde_json::Value>,
    last_find: String,
    title: String,
    pub focus_doc: bool,
    /// F6: the keyboard focus goes to the status line (read there with the arrows and NVDA's
    /// own keys); F6 or Escape comes back to the document.
    focus_status: bool,
    /// The status line had the focus last frame (egui itself lets go of the focus on Escape).
    status_had_focus: bool,
    /// The toolbar: which of its controls has (or is to get) the focus, and whether one had it.
    tb_index: usize,
    tb_request: bool,
    tb_had_focus: bool,
    /// The word count, kept for the document's revision (counting every frame would be slow).
    words_cache: (u64, usize),
    frames: u64,
    last_cell: Option<(usize, usize)>,
    spell_ignored: std::collections::HashSet<String>,
    spell_origin: usize,
    spell_cursor: usize,
    spell_wrapped: bool,
    /// While previewing the student copy: the teacher's own notebook, kept aside, and its undo
    /// and redo steps.
    preview: Option<Notebook>,
    steps_aside: (Vec<Snapshot>, Vec<Snapshot>),
    written_under: std::collections::HashMap<String, usize>,
    typeset: std::collections::HashMap<(String, bool), Option<crate::mathdraw::MBox>>,
    /// The same drawings made smaller to fit their place, by size in thousandths (made once,
    /// not at every frame: making them again at each key press made the caret late for NVDA).
    typeset_scaled: std::collections::HashMap<(String, bool, u32), Option<crate::mathdraw::MBox>>,
    /// The document as laid out last, for where its lines are on the screen.
    doc_galley: Option<Arc<egui::Galley>>,
    /// Each graph's picture, with the record it was made from.
    pictures: std::collections::HashMap<String, (serde_json::Value, std::rc::Rc<crate::graphpic::Drawing>)>,
    drafts: crate::drafts::Drafts,
    draft_rev: u64,
    draft_change: Instant,
    draft_waiting: Option<Instant>,
    draft_failed: bool,
}

fn setting_bool(s: &serde_json::Map<String, serde_json::Value>, k: &str, d: bool) -> bool {
    s.get(k).and_then(|v| v.as_bool()).unwrap_or(d)
}

impl NotebookApp {
    pub fn new(menubar: Option<menus::MenuBar>) -> Self {
        let settings = nb_core::settings::load();
        let mut engine = Engine::new();
        engine.step_seconds = settings.get("play_speed_ms").and_then(|v| v.as_f64()).unwrap_or(400.0) / 1000.0;
        NotebookApp {
            focus_status: false,
            status_had_focus: false,
            tb_index: 0,
            tb_request: false,
            tb_had_focus: false,
            words_cache: (u64::MAX, 0),
            reader: None,
            importing: None,
            picture_waits: Vec::new(),
            copied: Default::default(),
            pasting: None,
            timed_out_seen: Default::default(),
            hwnd: None,
            #[cfg(windows)]
            uia: None,
            uia_built: (u64::MAX, false, None),
            guide_sound: None,
            nb: Notebook::new(),
            path: None,
            saved_rev: 0,
            speech: Speech::start(),
            engine,
            status: String::new(),
            status_flip: false,
            undo: vec![],
            redo: vec![],
            burst_open: false,
            last_edit: Instant::now(),
            live_lines: Vec::new(),
            live_rev: 0,
            live_edit: Instant::now(),
            live_arrived: None,
            tectonic_found: None,
            cursor: (0, 0),
            set_cursor: Some((0, 0)),
            dialog: None,
            graph: None,
            diagram: None,
            matrix: None,
            menubar,
            shortcuts: menus::shortcuts(),
            last_line: 0,
            announced_eq: None,
            from_equation: None,
            pending_announce: None,
            update_check: None,
            prefetched_rev: u64::MAX,
            timed_out_asked: None,
            prefetching: Default::default(),
            settings,
            last_find: String::new(),
            title: String::new(),
            focus_doc: true,
            frames: 0,
            last_cell: None,
            spell_ignored: Default::default(),
            spell_origin: 0,
            spell_cursor: 0,
            spell_wrapped: false,
            preview: None,
            steps_aside: Default::default(),
            written_under: Default::default(),
            typeset: Default::default(),
            typeset_scaled: Default::default(),
            doc_galley: None,
            pictures: Default::default(),
            drafts: crate::drafts::Drafts::new(),
            draft_rev: 0,
            draft_change: Instant::now(),
            draft_waiting: None,
            draft_failed: false,
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_flip = !self.status_flip;
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    /// (For tests.) The caret, as (where it is, the other end of the selection).
    pub fn caret_and_anchor(&self) -> (usize, usize) {
        self.cursor
    }

    /// (For tests.) Puts the caret at `pos`, from the next frame.
    pub fn place_caret(&mut self, pos: usize) {
        self.set_cursor = Some((pos, pos));
    }

    fn dirty(&self) -> bool {
        self.nb.doc.revision != self.saved_rev
    }

    fn sync_checks(&self) {
        if let Some(mb) = &self.menubar {
            for (cmd, item) in &mb.checks {
                match cmd {
                    Cmd::TeacherMode => item.set_checked(self.preview.as_ref().unwrap_or(&self.nb).teacher),
                    Cmd::StudentPreview => item.set_checked(self.preview.is_some()),
                    _ => {}
                }
            }
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { doc: self.nb.doc.clone(), cursor: self.cursor }
    }

    /// A command's change is one undo step of its own.
    fn begin_step(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > 500 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.burst_open = false;
    }

    /// The same for a command that may find nothing to change: then there is no step to undo.
    fn step<T>(&mut self, change: impl FnOnce(&mut Document) -> T) -> T {
        let before = self.snapshot();
        let out = change(&mut self.nb.doc);
        let (was, is) = (&before.doc, &mut self.nb.doc);
        if was.text == is.text && was.blocks == is.blocks && was.marks == is.marks && was.atoms == is.atoms {
            is.revision = was.revision;
        } else {
            let changed = std::mem::replace(&mut self.nb.doc, before.doc);
            self.begin_step();
            self.nb.doc = changed;
        }
        out
    }

    fn restore(&mut self, s: Snapshot) {
        let rev = self.nb.doc.revision + 1;
        self.nb.doc = s.doc;
        self.nb.doc.revision = rev;
        // at once, not when the document is drawn next: a window may be open in front of it
        let n = self.nb.doc.char_count();
        self.cursor = (s.cursor.0.min(n), s.cursor.1.min(n));
        self.set_cursor = Some(self.cursor);
        self.burst_open = false;
    }

    fn caret(&self) -> usize {
        self.cursor.0
    }

    /// For tests: the selection, in characters.
    pub fn selected_range(&self) -> (usize, usize) {
        self.selection()
    }

    fn selection(&self) -> (usize, usize) {
        let (a, b) = self.cursor;
        (a.min(b), a.max(b))
    }

    fn caret_line(&self) -> usize {
        self.nb.doc.line_of(self.caret())
    }

    /// Changes a setting in this window only, without saving it (for tests).
    pub fn set_setting_here(&mut self, key: &str, value: serde_json::Value) {
        self.settings.insert(key.to_string(), value);
    }

    fn is_empty_document(&self) -> bool {
        self.nb.doc.text.trim().is_empty() && self.nb.doc.atoms.is_empty()
    }

    /// For tests: the words of the open message box or newer-version box.
    pub fn dialog_words(&self) -> Option<String> {
        match &self.dialog {
            Some(Dialog::Message { text, .. }) => Some(text.clone()),
            Some(Dialog::Update { version, .. }) => Some(Self::update_words(version)),
            _ => None,
        }
    }

    /// One frame, without the window around it (the tests run this headless).
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        // The first frames lay things out unseen (egui measures first); draw a few more at once
        // so NVDA finds the document straight away, not after the first key press.
        self.frames += 1;
        if self.frames < 6 {
            ctx.request_repaint();
        }
        // For checking the drawing by script: MATH_NOTEBOOK_SCREENSHOT=file.png saves one frame
        // as a picture and closes (it works even when the screen is off).
        if let Ok(out) = std::env::var("MATH_NOTEBOOK_SCREENSHOT") {
            ctx.request_repaint();
            // MATH_NOTEBOOK_SCREENSHOT_GRAPH=1: the picture shows graph mode on the first
            // equation, as Ctrl+G there would open it
            if std::env::var_os("MATH_NOTEBOOK_SCREENSHOT_GRAPH").is_some() {
                if self.frames == 3
                    && let Some(at) = self.nb.doc.equations().map(|(_, a)| a.start).next()
                {
                    self.cursor = (at, at);
                    self.set_cursor = Some((at, at));
                }
                if self.frames == 6 {
                    self.run(Cmd::ExploreGraph, &ctx);
                }
            }
            if self.frames == 30 {
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.size;
                    let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                    let _ = image::save_buffer(&out, &bytes, w as u32, h as u32, image::ExtendedColorType::Rgba8);
                    std::process::exit(0);
                });
            }
        }
        // At start, a check for a newer version, only when the user turned it on (Tools >
        // Settings > Writing; off at first). Never in tests, unless a test gives its own answer.
        if self.frames == 1
            && setting_bool(&self.settings, "check_updates", false)
            && (std::env::var("MATH_NOTEBOOK_TEST").is_err() || std::env::var_os("MATH_NOTEBOOK_UPDATE_FILE").is_some())
        {
            self.start_update_check(false, &ctx);
        }
        self.poll_update(&ctx);
        self.poll_import(&ctx);
        self.poll_paste(&ctx);
        self.ask_timed_out();
        self.tick_live_check(&ctx);
        #[cfg(windows)]
        self.keep_uia_document(&ctx);
        #[cfg(windows)]
        if std::env::var_os("MATH_NOTEBOOK_UIA_LOG").is_some() {
            let evs: Vec<String> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t) => Some(format!("text {t:?}")),
                        egui::Event::Key { key, pressed: true, modifiers, .. } => Some(format!("key {key:?} {modifiers:?}")),
                        egui::Event::WindowFocused(f) => Some(format!("window focused {f}")),
                        _ => None,
                    })
                    .collect()
            });
            for e in evs {
                crate::uiadoc::log(|| format!("egui: {e}"));
            }
        }
        // menu clicks
        let mut cmds = Vec::new();
        let clicked: Vec<muda::MenuId> = std::mem::take(&mut *MENU_EVENTS.lock().unwrap());
        for id in clicked {
            if let Some(mb) = &self.menubar
                && let Some((_, c)) = mb.ids.iter().find(|(m, _)| *m == id)
            {
                cmds.push(*c);
            }
        }
        if self.dialog.is_some() {
            keys::clipboard_keys_in_a_box(&ctx);
        }
        if self.dialog.is_none() {
            if self.graph.is_some() {
                // Ctrl and Alt keys are still the menus' (Ctrl+S saves from graph mode too)
                let keys = self.take_graph_keys(&ctx);
                cmds.extend(self.take_shortcuts(&ctx));
                for (k, repeat) in keys {
                    if let Some(g) = self.graph.as_mut() {
                        g.repeat = repeat;
                    }
                    self.graph_key(k);
                }
            } else if self.diagram.is_some() {
                self.take_diagram_keys(&ctx);
                cmds.extend(self.take_shortcuts(&ctx));
            } else if self.matrix.is_some() {
                self.take_matrix_keys(&ctx);
                cmds.extend(self.take_shortcuts(&ctx));
            } else {
                cmds.extend(self.take_shortcuts(&ctx));
                cmds.extend(self.take_line_keys(&ctx));
                if self.nb.doc.cell_at(self.caret()).is_some() {
                    let mut tabs = Vec::new();
                    ctx.input_mut(|i| {
                        i.events.retain(|e| match e {
                            egui::Event::Key { key: Key::Tab, pressed, modifiers, .. } if !modifiers.ctrl && !modifiers.alt => {
                                if *pressed {
                                    tabs.push(if modifiers.shift { -1 } else { 1 });
                                }
                                false
                            }
                            _ => true,
                        })
                    });
                    for d in tabs {
                        self.move_cell(d);
                    }
                }
            }
        }
        for c in cmds {
            self.run(c, &ctx);
        }
        let mut said = None;
        if let Some(g) = self.graph.as_mut() {
            said = g.tick(&mut self.engine);
            if g.is_playing() {
                ctx.request_repaint_after(Duration::from_millis(20));
            }
        }
        if let Some(s) = said {
            self.say(s);
        }
        self.tick_guide_sound(&ctx);
        self.prefetch_words(&ctx);
        if self.frames == 2 && self.dialog.is_none() {
            self.show_recovery(true);
        }
        if self.dialog.is_none() && !self.inside_graph() {
            let (back, on) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::SHIFT, Key::F6), i.consume_key(egui::Modifiers::NONE, Key::F6)));
            if back || on {
                let here = if self.tb_had_focus { 1 } else if self.status_had_focus { 2 } else { 0 };
                match (here + if back { 2 } else { 1 }) % 3 {
                    0 => self.focus_doc = true,
                    1 => self.tb_request = true,
                    _ => self.focus_status = true,
                }
            } else if (self.tb_had_focus || self.status_had_focus) && ctx.input(|i| i.key_pressed(Key::Escape)) {
                // Escape: back to the document (egui itself has let go of the focus)
                self.focus_doc = true;
            }
        }
        let mut tb_cmds = Vec::new();
        if !self.inside_graph() {
            egui::Panel::top("toolbar").show(ui, |ui| tb_cmds = self.toolbar(ui));
        }
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        for c in tb_cmds {
            self.run(c, &ctx);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if self.graph.is_some() {
                self.graph_view(ui);
            } else if self.diagram.is_some() {
                self.diagram_view(ui);
            } else if self.matrix.is_some() {
                self.matrix_view(ui);
            } else {
                self.document(ui);
            }
        });
        self.dialogs(&ctx);
        self.keep_draft(&ctx);
        if self.live_arrived.is_some() {
            ctx.request_repaint();
        }
        if let Some((at, words)) = self.pending_announce.take() {
            if Instant::now() >= at {
                self.say(words);
            } else {
                self.pending_announce = Some((at, words));
                ctx.request_repaint_after(ANNOUNCE_PAUSE);
            }
        }
        if self.burst_open {
            ctx.request_repaint_after(Duration::from_millis(1000));
        }
        let title = format!("{}{} - Math Notebook", self.nb.name, if self.dirty() { " *" } else { "" });
        if title != self.title {
            self.title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }
    }
}

impl eframe::App for NotebookApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.confirm_discard() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.frame(ui);
    }
}

/// The main window. Its library would keep Ctrl+C, X and V to itself, and say nothing at all when
/// it cannot read what is on the clipboard: it passes them on as plain keys instead (app/keys.rs).
pub fn window_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Math Notebook").with_inner_size([1000.0, 760.0]),
        clipboard_shortcuts: false,
        ..Default::default()
    }
}

/// Fonts: Segoe UI (and its bold) for text, Cambria Math for equations, when Windows has them.
pub fn set_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let dir = std::env::var("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|_| PathBuf::from(r"C:\Windows\Fonts"));
    let mut load = |name: &str, file: &str| -> bool {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                defs.font_data.insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
                true
            }
            Err(_) => false,
        }
    };
    let regular = load("segoe", "segoeui.ttf");
    let bold = load("segoe-bold", "segoeuib.ttf");
    let maths = load("cambria", "cambria.ttc");
    let fallback: Vec<String> = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if regular {
        defs.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".into());
    }
    let mut bold_list = if bold { vec!["segoe-bold".to_string()] } else { vec![] };
    bold_list.extend(fallback.clone());
    defs.families.insert(FontFamily::Name("bold".into()), bold_list);
    let mut maths_list = if maths { vec!["cambria".to_string()] } else { vec![] };
    if regular {
        maths_list.push("segoe".into());
    }
    maths_list.extend(fallback);
    defs.families.insert(FontFamily::Name("maths".into()), maths_list);
    ctx.set_fonts(defs);
}
