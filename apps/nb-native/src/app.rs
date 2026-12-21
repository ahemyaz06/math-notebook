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

enum Dialog {
    Equation { text: String, editing: Option<usize>, error: String, first: bool },
    /// A pasted picture that ran out of time: read it again, longer, or put it in as it is.
    PasteTimedOut { bytes: Vec<u8>, numbers: serde_json::Value, first: bool },
    /// Pictures of a PDF that ran out of time (nb-core's picture time limit): (page, line, picture).
    TimedOut { id: String, name: String, items: Vec<(u64, i64, String)>, first: bool },
    Find { query: String, replace: Option<String>, first: bool },
    Headings { selected: usize, first: bool },
    Keys { selected: usize, first: bool },
    Settings { first: bool },
    Message { title: String, text: String, first: bool },
    Recovery { drafts: Vec<(String, String)>, selected: usize, first: bool, error: String },
    /// `parents`: the menus this one was opened from (title, items, the item it is), outermost first.
    GraphMenu { title: String, items: Vec<(String, GKey)>, selected: usize, first: bool, parents: Vec<MenuLevel> },
    StudentGraph { id: String, has_formula: bool, hide_formula: bool, hide: Vec<String>, locks: crate::locks::Locks, every: bool, first: bool },
    Spelling { m: Mistake, to: String, selected: usize, first: bool },
    Table { cols: String, rows: String, header: bool, error: String, first: bool },
    Interval { eq: usize, main: String, text: String, error: String, first: bool },
    /// Insert > Graph from equations: the functions typed, one on each line, and the line the
    /// graph goes under.
    GraphBox { text: String, line: usize, error: String, first: bool },
    /// Help > Check for updates found a newer version: its number and its page on GitHub.
    Update { version: String, page: String, first: bool },
    Convert { input: String, from: usize, to: usize, output: String, latex: String, error: String, note: String, first: bool },
    Ask { title: String, prompt: String, text: String, first: bool, error: String },
    /// Tools > Search all PDFs: the words, what was found ({id, name, page, line, text}), the
    /// result with the focus, and whether a search has been made.
    Search { query: String, results: Vec<serde_json::Value>, selected: usize, searched: bool, first: bool, to_list: bool },
    /// Help > User guide: the guide or the changelog as lines; jump: put the caret on this line.
    Guide { file: String, lines: Vec<crate::guide::Line>, text: String, jump: Option<usize>, first: bool },
    /// Help > Sound guide: the lessons (where they are, the right answer), the sounds, the quiz.
    SoundGuide { lesson: usize, lesson_on: bool, answer: Option<&'static str>, heard: Option<&'static str>, played: bool, result: String, quiz: Option<&'static str>, quiz_result: String, first: bool },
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

/// Words of maths that are not spelling mistakes.
const MATH_WORDS: &[&str] = &[
    "sin", "cos", "tan", "sec", "csc", "cot", "arcsin", "arccos", "arctan", "arcsec", "arccsc", "arccot", "sinh", "cosh", "tanh", "asin",
    "acos", "atan", "ln", "log", "exp", "lim", "sqrt", "cbrt", "dx", "dy", "dt", "du", "dz", "inf", "pgfplots", "latex", "mathml", "cdot",
    "frac", "infty", "quad",
];

/// A picture as a notebook keeps it: a PNG of at most 900 pixels on its longest side, stored as a
/// `data:` address (the bytes in base64 inside the text), with its width and height.
fn picture_entry(path: &std::path::Path) -> Option<serde_json::Value> {
    picture_entry_bytes(&std::fs::read(path).ok()?)
}

/// The same, from a picture file's bytes (PNG, JPEG, BMP).
fn picture_entry_bytes(bytes: &[u8]) -> Option<serde_json::Value> {
    use base64::Engine as _;
    let img = image::load_from_memory(bytes).ok()?;
    let scale = (900.0 / img.width().max(img.height()) as f64).min(1.0);
    let (w, h) = (((img.width() as f64 * scale).round() as u32).max(1), ((img.height() as f64 * scale).round() as u32).max(1));
    let img = if scale < 1.0 { img.resize_exact(w, h, image::imageops::FilterType::Triangle) } else { img };
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    let src = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
    Some(serde_json::json!({"src": src, "width": w, "height": h}))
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
    menubar: Option<menus::MenuBar>,
    shortcuts: Vec<(Shortcut, Cmd)>,
    last_line: usize,
    announced_eq: Option<(usize, String)>,
    /// The text an equation was just turned into (Ctrl+T, Ctrl+L, Ctrl+Shift+E): start, end and
    /// the text itself, so Ctrl+Shift+E turns that piece back, not the whole sentence around it.
    from_equation: Option<(usize, usize, String)>,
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
    /// While previewing the student copy: the teacher's own notebook, kept aside.
    preview: Option<Notebook>,
    written_under: std::collections::HashMap<String, usize>,
    typeset: std::collections::HashMap<(String, bool), Option<crate::mathdraw::MBox>>,
    /// The same drawings made smaller to fit their place, by size in thousandths (made once,
    /// not at every frame: making them again at each key press made the caret late for NVDA).
    typeset_scaled: std::collections::HashMap<(String, bool, u32), Option<crate::mathdraw::MBox>>,
    /// The document as laid out last, for where its lines are on the screen.
    doc_galley: Option<Arc<egui::Galley>>,
    /// Each graph's picture, with the record it was made from.
    pictures: std::collections::HashMap<String, (serde_json::Value, std::rc::Rc<crate::graphpic::Picture>)>,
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

    /// Keep drafts in this folder instead of the data folder's (tests).
    pub fn use_drafts_folder(&mut self, folder: PathBuf) {
        self.drafts = crate::drafts::Drafts::in_folder(folder);
    }

    /// Open a file given on the command line.
    pub fn open_path(&mut self, path: PathBuf) {
        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Notebook::from_json(&t)) {
            Ok(nb) => {
                self.nb = nb;
                self.path = Some(path);
                self.after_load();
                self.clear_draft();
                if self.nb.tampered {
                    self.say(format!("Opened {}. {}", self.nb.name, crate::locks::TAMPERED));
                } else {
                    self.say(format!("Opened {}.", self.nb.name));
                }
            }
            Err(e) => self.say(format!("Could not open it: {e}")),
        }
    }

    fn clear_draft(&mut self) {
        self.draft_waiting = None;
        self.draft_failed = false;
        self.draft_rev = self.nb.doc.revision;
        if self.drafts.clear().is_err() {
            self.say("Could not remove the previous recovery draft.");
        }
    }

    /// A draft is written 1.5 seconds after the last change, and at least every 30 seconds
    /// while changes go on, so a long typing burst is never left unsaved for long.
    fn keep_draft(&mut self, ctx: &egui::Context) {
        if self.nb.doc.revision != self.draft_rev {
            self.draft_rev = self.nb.doc.revision;
            self.draft_change = Instant::now();
            self.draft_waiting.get_or_insert_with(Instant::now);
        }
        let Some(since) = self.draft_waiting else { return };
        if !self.dirty() {
            self.draft_waiting = None;
            return;
        }
        let pause = if self.draft_failed { Duration::from_secs(5) } else { Duration::from_millis(1500) };
        if self.draft_change.elapsed() >= pause || since.elapsed() >= Duration::from_secs(30) {
            self.draft_waiting = None;
            match self.drafts.write(self.preview.as_ref().unwrap_or(&self.nb), self.caret()) {
                Ok(()) => self.draft_failed = false,
                Err(_) => {
                    if !self.draft_failed {
                        self.say("Could not save a recovery draft. Save this notebook manually.");
                    }
                    self.draft_failed = true;
                    self.draft_waiting = Some(Instant::now());
                    self.draft_change = Instant::now();
                }
            }
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn show_recovery(&mut self, at_start: bool) {
        if self.dirty() {
            if !at_start {
                self.say("Save or close this notebook before recovering another draft.");
            }
            return;
        }
        match self.drafts.list() {
            Ok((list, unreadable)) if list.is_empty() => {
                if unreadable > 0 {
                    self.say("A recovery draft could not be read. It was kept in the recovery folder.");
                } else if !at_start {
                    self.say("No unsaved notebooks to recover.");
                }
            }
            Ok((list, unreadable)) => {
                let error = if unreadable > 0 { "Some drafts could not be read and were kept in the recovery folder.".to_string() } else { String::new() };
                self.dialog = Some(Dialog::Recovery { drafts: list, selected: 0, first: true, error });
                self.say("Recover unsaved work. Choose a draft. Recovered work opens as an unsaved notebook. Save it to a file with Ctrl+S.");
            }
            Err(_) => self.say("Could not read the recovery folder."),
        }
    }

    fn recover(&mut self, id: &str) -> Result<(), String> {
        let (nb, caret) = self.drafts.take(id)?;
        self.nb = nb;
        self.path = None;
        self.after_load();
        self.saved_rev = u64::MAX; // recovered work is unsaved
        self.set_cursor = Some((caret, caret));
        self.announced_eq = self.nb.doc.equation_near(caret).and_then(|i| match &self.nb.doc.atoms[i].kind {
            AtomKind::Equation { latex, .. } => Some((i, latex.clone())),
            _ => None,
        });
        self.last_line = self.nb.doc.line_of(caret);
        self.draft_rev = self.nb.doc.revision;
        self.say(format!("Recovered {}. Press Ctrl+S to save it as a notebook.", self.nb.name));
        Ok(())
    }

    fn after_load(&mut self) {
        self.refresh_graph_lines();
        self.saved_rev = self.nb.doc.revision;
        // (a notebook just opened is not checked as if it had been typed)
        self.live_rev = self.nb.doc.revision;
        self.live_lines.clear();
        self.undo.clear();
        self.redo.clear();
        self.burst_open = false;
        self.set_cursor = Some((0, 0));
        self.last_line = 0;
        self.announced_eq = None;
        self.graph = None;
        self.focus_doc = true;
        self.sync_checks();
    }

    /// Whether the "pasted picture not read in time" message is open (for tests).
    pub fn paste_timed_out_asking(&self) -> bool {
        matches!(self.dialog, Some(Dialog::PasteTimedOut { .. }))
    }

    /// The pictures the open "not read in time" message asks about (for tests).
    pub fn timed_out_asking(&self) -> Option<Vec<(u64, i64, String)>> {
        match &self.dialog {
            Some(Dialog::TimedOut { items, .. }) => Some(items.clone()),
            _ => None,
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
                if *cmd == Cmd::TeacherMode {
                    item.set_checked(self.nb.teacher);
                }
            }
        }
    }

    // ---------- undo ----------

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

    // ---------- files ----------

    fn confirm_discard(&mut self) -> bool {
        if !self.dirty() {
            return true;
        }
        let answer = crate::outside::answer(rfd::MessageDialog::new()
            .set_title("Math Notebook")
            .set_description(format!("Save the changes to {}?", self.nb.name))
            .set_buttons(rfd::MessageButtons::YesNoCancel));
        match answer {
            rfd::MessageDialogResult::Yes => self.save(false),
            rfd::MessageDialogResult::No => {
                self.clear_draft();
                true
            }
            _ => false,
        }
    }

    fn save(&mut self, ask: bool) -> bool {
        let path = match (&self.path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let Some(p) = rfd::FileDialog::new()
                    .add_filter("Math Notebook", &["mathnb"])
                    .set_file_name(format!("{}.mathnb", self.nb.name))
                    .ask_save()
                else {
                    return false;
                };
                p
            }
        };
        if let Some(stem) = path.file_stem() {
            self.nb.name = stem.to_string_lossy().into_owned();
        }
        let text = self.preview.as_ref().unwrap_or(&self.nb).to_json();
        match nb_core::recovery::write_atomic(&path, &text) {
            Ok(()) => {
                self.path = Some(path);
                self.saved_rev = self.nb.doc.revision;
                self.clear_draft();
                self.say(format!("Saved {}.", self.nb.name));
                true
            }
            Err(e) => {
                self.say(format!("Could not save: {e}"));
                false
            }
        }
    }

    // ---------- the document ----------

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

    fn equation_words(&self, latex: &str, display: bool) -> String {
        let typed = format!("Equation: {}", latex_to_plain(latex));
        let use_mathcat = self.settings.get("equation_speech").and_then(|v| v.as_str()) != Some("typed");
        if !use_mathcat {
            return typed;
        }
        match self.speech.cached(latex, display) {
            Some(Some(w)) => w,
            Some(None) => typed,
            None => {
                // not fetched yet: ask now, but never wait long
                let s = self.speech.clone();
                let (l, d) = (latex.to_string(), display);
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(s.speak_latex(&l, d));
                });
                rx.recv_timeout(Duration::from_millis(400)).ok().flatten().unwrap_or(typed)
            }
        }
    }

    /// The words of every equation are fetched ahead, a moment after each change.
    fn prefetch_words(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        if self.prefetched_rev == self.nb.doc.revision {
            return;
        }
        if self.prefetching.load(Ordering::Acquire) {
            // the thread now working was given an older list: look again when it is done
            ctx.request_repaint_after(Duration::from_millis(300));
            return;
        }
        self.prefetched_rev = self.nb.doc.revision;
        let wanted: Vec<(String, bool)> = self
            .nb
            .doc
            .equations()
            .filter_map(|(_, a)| match &a.kind {
                AtomKind::Equation { latex, display, .. } => Some((latex.clone(), *display)),
                _ => None,
            })
            .filter(|(l, d)| self.speech.cached(l, *d).is_none())
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (s, busy) = (self.speech.clone(), self.prefetching.clone());
        busy.store(true, Ordering::Release);
        std::thread::spawn(move || {
            // (cleared however the thread ends, a panic in MathCAT included)
            struct Done(Arc<std::sync::atomic::AtomicBool>);
            impl Drop for Done {
                fn drop(&mut self) {
                    self.0.store(false, std::sync::atomic::Ordering::Release);
                }
            }
            let _done = Done(busy);
            for (l, d) in wanted {
                s.speak_latex(&l, d);
            }
        });
    }

    fn equation_at_caret(&self) -> Option<usize> {
        let (a, b) = self.selection();
        if a != b {
            return self.nb.doc.atoms.iter().position(|x| matches!(x.kind, AtomKind::Equation { .. }) && x.start < b && a < x.end());
        }
        self.nb.doc.equation_near(self.caret())
    }

    fn open_equation_dialog(&mut self, editing: Option<usize>, prefill: Option<String>) {
        let text = match (editing, prefill) {
            (_, Some(p)) => p,
            (Some(i), None) => match &self.nb.doc.atoms[i].kind {
                AtomKind::Equation { latex, .. } => latex_to_plain(latex),
                _ => String::new(),
            },
            _ => String::new(),
        };
        self.dialog = Some(Dialog::Equation { text, editing, error: String::new(), first: true });
        self.say(if editing.is_some() {
            "Edit equation. Type it as plain text or LaTeX, then press Enter."
        } else {
            "Insert equation. Type it as plain text or LaTeX, then press Enter."
        });
    }

    /// The first word in typed maths: a run of four or more letters that is not a maths name
    /// and does not start with one (sinx, sqrtx, thetax and dxdy are maths). LaTeX commands
    /// and the words inside 	ext{...} are not counted.
    fn word_in(text: &str) -> Option<String> {
        const NAMES: &[&str] = &[
            "sqrt", "cbrt", "root", "floor", "ceil", "cases", "otherwise", "when", "then", "else", "infinity", "infty",
            "prod", "approx", "times", "cdot", "abs", "sum", "int",
        ];
        let text = crate::re(r"\\(?:text|textrm|textit|textbf|mathrm|mathit|mathbf|operatorname|mbox)\s*\{[^{}]*\}").replace_all(text, " ");
        let known = |w: &str| {
            let l = w.to_lowercase();
            let names = crate::equation::FUNCTIONS.iter().chain(crate::equation::GREEK).chain(NAMES).chain(["dx", "dy", "dz", "dt", "du", "dr", "ds", "pi", "e"].iter());
            names.clone().any(|n| l == n.to_lowercase()) || names.filter(|n| n.len() >= 2).any(|n| l.starts_with(&n.to_lowercase()))
        };
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i].is_ascii_alphabetic() {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let run: String = chars[start..i].iter().collect();
                let command = start > 0 && chars[start - 1] == '\\';
                if !command && run.len() >= 4 && !known(&run) {
                    return Some(run);
                }
            } else {
                i += 1;
            }
        }
        None
    }

    fn looks_latex(text: &str) -> bool {
        crate::re(r"\\|[_^]\{").is_match(text)
    }

    /// Plain text (x^2 + 1) or LaTeX (x^{2} + 1) to LaTeX.
    fn to_latex(text: &str) -> Result<String, String> {
        if Self::looks_latex(text) {
            // a LaTeX mistake (a { with no }) is said, not kept as a broken equation
            crate::equation::latex_to_plain_checked(text).map_err(|e| e.0)?;
            return Ok(text.trim().to_string());
        }
        plain_to_latex(text).map_err(|e| e.0)
    }

    /// Ctrl+Shift+E's text to LaTeX. A whole line of LaTeX must also read back as maths, so a
    /// sentence with LaTeX in it ("Two in a row: a^{2} + b^{2}") does not become one equation.
    fn line_to_latex(text: &str, whole_line: bool) -> Result<String, String> {
        // A sentence is not maths: read as maths, "Find the zeros" would become the letters
        // F i n d t h e z e r o s multiplied together. Faking an equation is the worst thing
        // the notebook can do, so a line with words stays text and says why.
        if let Some(w) = Self::word_in(&Self::code_of(text)) {
            return Err(format!("\"{w}\" is a word, not maths. To multiply letters, put spaces or * between them."));
        }
        let latex = Self::to_latex(text)?;
        if whole_line && Self::looks_latex(text) {
            plain_to_latex(&latex_to_plain(&latex)).map_err(|e| e.0)?;
        }
        Ok(latex)
    }

    /// An equation back to its typed form or its LaTeX, remembered for Ctrl+Shift+E.
    fn unwrap_equation(&mut self, i: usize, as_latex: bool) {
        self.begin_step();
        let (start, end) = self.nb.doc.equation_to_text(i, as_latex);
        self.set_cursor = Some((end, end));
        let text: String = self.nb.doc.text.chars().skip(start).take(end - start).collect();
        self.from_equation = Some((start, end, text));
    }

    fn finish_equation(&mut self, text: &str, editing: Option<usize>) -> Result<(), String> {
        let latex = Self::to_latex(text)?;
        if latex.is_empty() {
            return Err("The equation is empty.".into());
        }
        self.begin_step();
        let (_, end) = match editing {
            Some(i) => self.nb.doc.set_equation(i, &latex),
            None => {
                let (a, b) = self.selection();
                let line = self.nb.doc.line_of(a);
                let (ls, le) = self.nb.doc.line_range(line);
                let whole_line = ls == le || (a == ls && b == le);
                let r = self.nb.doc.insert_equation(a, b, &latex, whole_line);
                if whole_line {
                    self.nb.doc.blocks[line].add_class("eq-line");
                }
                r
            }
        };
        self.set_cursor = Some((end, end));
        let display = matches!(self.nb.doc.atoms.iter().find(|x| x.end() == end).map(|x| &x.kind), Some(AtomKind::Equation { display: true, .. }));
        let words = self.equation_words(&latex, display);
        self.announced_eq = Some((self.nb.doc.equation_near(end).unwrap_or(0), latex.clone()));
        // In the document mode NVDA reads the line itself when the equation window closes and
        // the document has the focus again: saying it here as well made it heard twice.
        if !(self.uia_active() && self.dialog.is_some()) {
            self.say(words);
        }
        Ok(())
    }

    fn graph_line_at(&self, line: usize) -> Option<String> {
        self.nb.doc.blocks.get(line).and_then(|b| b.attr("data-graph-id")).map(String::from)
    }

    /// A graph of the equation at the caret, put in a new line below it.
    fn insert_graph(&mut self, explore: bool) {
        let Some(i) = self.equation_at_caret() else {
            self.say("Put the cursor on an equation first (y = ...), then insert the graph.");
            return;
        };
        let AtomKind::Equation { latex, .. } = self.nb.doc.atoms[i].kind.clone() else { return };
        let line = self.nb.doc.line_of(self.nb.doc.atoms[i].start);
        if let Err(e) = self.put_graph(&[latex], line, explore) {
            self.say(e);
        }
    }

    /// Insert > Graph from equations: a box for one function on each line (the equations on
    /// this line are in it to start with), so one graph can hold several functions.
    fn open_graph_box(&mut self) {
        let line = self.caret_line();
        let text = self.line_equations(line).iter().map(|l| latex_to_plain(l)).collect::<Vec<_>>().join("
");
        self.say("Graph from equations. Type one function on each line, for example y = x^2 and y = 2x + 3, then Control+Enter.");
        self.dialog = Some(Dialog::GraphBox { text, line, error: String::new(), first: true });
    }

    /// The box's lines as LaTeX: each line typed maths or LaTeX (a comment after # is left out).
    fn graph_box_latex(text: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for (k, raw) in text.lines().enumerate() {
            let line = Self::code_of(raw);
            if line.trim().is_empty() {
                continue;
            }
            match Self::to_latex(line.trim()) {
                Ok(l) if !l.is_empty() => out.push(l),
                Ok(_) => {}
                Err(e) => return Err(format!("Line {}: {e}", k + 1)),
            }
        }
        if out.is_empty() {
            return Err("Type at least one function, for example y = x^2.".into());
        }
        Ok(out)
    }

    /// A graph of these functions in a new line under `line`; graph mode opens when `explore`.
    fn put_graph(&mut self, latexes: &[String], line: usize, explore: bool) -> Result<(), String> {
        let rec = graph::make_graph(latexes, 0)?;
        let id = self.nb.new_graph_id();
        self.nb.set_graph(&id, &rec);
        self.begin_step();
        let (_, le) = self.nb.doc.line_range(line);
        self.nb.doc.insert(le, "\n");
        let new_line = line + 1;
        let text = crate::doc::graph_line_text("Graph", &rec.summary);
        let mut block = Block::paragraph();
        block.attrs = vec![("class".into(), "graph-line".into()), ("data-graph-id".into(), id.clone())];
        self.nb.doc.blocks[new_line] = block;
        let start = le + 1;
        self.nb.doc.insert(start, &text);
        let n = text.chars().count();
        self.nb.doc.atoms.push(crate::doc::Atom { start, len: n, kind: AtomKind::Locked });
        self.nb.doc.atoms.sort_by_key(|a| a.start);
        self.nb.doc.unmark_graphs();
        self.set_cursor = Some((start, start));
        if explore {
            self.explore(&id);
        } else {
            self.say(text);
        }
        Ok(())
    }

    fn explore(&mut self, id: &str) {
        let Some(rec) = self.nb.graph(id) else {
            self.say("This graph is not in the notebook's file.");
            return;
        };
        let step = self.settings.get("step").and_then(|v| v.as_f64()).unwrap_or(0.5);
        match GraphMode::open(id, &rec, step, &mut self.engine) {
            Ok((mut g, words)) => {
                // the teacher's locks (a graph the student made in a locked copy gets the copy's)
                g.locks = self.nb.graph_locks(id);
                // (the slope sound setting must not give the slope the teacher locked)
                g.slope_sound = setting_bool(&self.settings, "slope_sound", false) && !g.locks.has(crate::locks::Lock::Slope);
                g.instant_steps = setting_bool(&self.settings, "instant_steps", false);
                self.engine.glide = setting_bool(&self.settings, "pitch_glide", true);
                g.read_only = self.nb.doc.read_only;
                g.play_ms = self.settings.get("play_speed_ms").and_then(|v| v.as_u64()).unwrap_or(400);
                self.graph = Some(g);
                self.say(words);
            }
            Err(e) => self.say(e),
        }
    }

    fn heading_lines(&self) -> Vec<(usize, String)> {
        self.nb
            .doc
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| b.heading_level().map(|l| (i, format!("{}, level {l}", self.nb.doc.line_text(i)))))
            .collect()
    }

    fn go_to_line(&mut self, line: usize) {
        let (s, _) = self.nb.doc.line_range(line);
        self.set_cursor = Some((s, s));
        let words = self.nb.doc.line_text(line);
        let kind = self.nb.doc.blocks[line].kind_words();
        self.last_line = line;
        self.say(if kind.is_empty() { words } else { format!("{kind}, {words}") });
    }

    fn find(&mut self, query: &str, forward: bool) {
        if query.is_empty() {
            self.say("Nothing to find. Press Control+F to type what to find.");
            return;
        }
        self.last_find = query.to_string();
        let chars: Vec<char> = self.nb.doc.text.to_lowercase().chars().collect();
        let q: Vec<char> = query.to_lowercase().chars().collect();
        let (a, b) = self.selection();
        let hits: Vec<usize> = (0..=chars.len().saturating_sub(q.len())).filter(|&i| chars[i..].starts_with(&q)).collect();
        let hit = if forward {
            hits.iter().find(|&&i| i >= b).or(hits.first())
        } else {
            hits.iter().rev().find(|&&i| i < a).or(hits.last())
        };
        match hit {
            Some(&i) => {
                self.set_cursor = Some((i + q.len(), i));
                let line = self.nb.doc.line_of(i);
                self.last_line = line;
                self.say(self.nb.doc.line_text(line));
            }
            None => self.say(format!("{query} was not found.")),
        }
    }

    fn replace_all(&mut self, query: &str, with: &str) {
        if query.is_empty() {
            return;
        }
        self.begin_step();
        let mut count = 0;
        let q: Vec<char> = query.chars().collect();
        let mut i = 0;
        while i + q.len() <= self.nb.doc.char_count() {
            let here: Vec<char> = self.nb.doc.text.chars().skip(i).take(q.len()).collect();
            if here == q && self.nb.doc.atom_at(i).is_none() {
                self.nb.doc.delete(i, i + q.len());
                let n = self.nb.doc.insert(i, with);
                i += n.max(1);
                count += 1;
            } else {
                i += 1;
            }
        }
        self.say(format!("Replaced {count}."));
    }

    fn not_yet(&mut self, what: &str) {
        self.say(format!("{what} is not in this version yet."));
    }

    pub fn run(&mut self, cmd: Cmd, ctx: &egui::Context) {
        let line = self.caret_line();
        // In graph mode, the commands that change the document's text or formatting would act on
        // the hidden document under the graph (Ctrl+I would turn italic on there), so they are
        // refused.
        let changes_document = matches!(
            cmd,
            Cmd::Bold | Cmd::Italic | Cmd::Underline | Cmd::Heading1 | Cmd::Heading2 | Cmd::Heading3 | Cmd::NormalText
                | Cmd::BulletList | Cmd::NumberedList | Cmd::InsertTable | Cmd::TableAddRow | Cmd::TableAddColumn
                | Cmd::TableDeleteRow | Cmd::TableDeleteColumn | Cmd::TableDelete | Cmd::PageBreak | Cmd::EditEquation
                | Cmd::ToEquation | Cmd::ToPlainText | Cmd::ToLatexText | Cmd::ConvertMath | Cmd::CopyEquationDown
                | Cmd::InsertEquation | Cmd::InsertGraph
        );
        if self.graph.is_some() && (changes_document || cmd == Cmd::CheckLine) {
            self.say("That is for the document. Press Escape to go back to it first.");
            return;
        }
        // The student preview cannot be edited (it says so): its commands that would change it
        // are refused here, as typing is (formatting, equations and tables changed it before).
        if self.nb.doc.read_only && changes_document {
            self.say(crate::doc::READ_ONLY);
            return;
        }
        // Undo and redo hold the teacher's document: in the preview they put it back in place of
        // the student copy, hidden answers and all, editable, and typing there would be lost on
        // leaving the preview. So they are refused while previewing.
        if self.preview.is_some() && matches!(cmd, Cmd::Undo | Cmd::Redo) {
            self.say(crate::doc::READ_ONLY);
            return;
        }
        match cmd {
            Cmd::New => {
                if self.confirm_discard() {
                    self.nb = Notebook::new();
                    self.path = None;
                    self.after_load();
                    self.clear_draft();
                    self.say("New notebook.");
                }
            }
            Cmd::Open => {
                if !self.confirm_discard() {
                    return;
                }
                if let Some(p) = rfd::FileDialog::new().add_filter("Math Notebook", &["mathnb"]).ask_open() {
                    self.open_path(p);
                }
            }
            Cmd::Save => {
                self.save(false);
            }
            Cmd::SaveAs => {
                self.save(true);
            }
            Cmd::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Undo => match self.undo.pop() {
                Some(s) => {
                    self.redo.push(self.snapshot());
                    self.restore(s);
                    self.say("Undo.");
                }
                None => self.say("Nothing to undo."),
            },
            Cmd::Redo => match self.redo.pop() {
                Some(s) => {
                    self.undo.push(self.snapshot());
                    self.restore(s);
                    self.say("Redo.");
                }
                None => self.say("Nothing to redo."),
            },
            Cmd::Cut => self.copy_selection(true),
            Cmd::Copy => self.copy_selection(false),
            Cmd::Paste => self.paste(false),
            Cmd::GraphFromClipboard => match crate::clipboard::read_image() {
                Some(bytes) => self.paste_picture(bytes, nb_core::pipeline::PASTED_PICTURE_LIMIT),
                None => self.say("There is no picture on the clipboard. Copy a picture of a graph first."),
            },
            Cmd::SearchPdfs => {
                self.dialog = Some(Dialog::Search { query: String::new(), results: vec![], selected: 0, searched: false, first: true, to_list: false });
                self.say("Search all PDFs. Type words, then Enter.");
            }
            Cmd::PastePlain => self.paste(true),
            Cmd::SelectAll => {
                let n = self.nb.doc.char_count();
                self.set_cursor = Some((n, 0));
            }
            Cmd::Find => self.dialog = Some(Dialog::Find { query: self.last_find.clone(), replace: None, first: true }),
            Cmd::Replace => self.dialog = Some(Dialog::Find { query: self.last_find.clone(), replace: Some(String::new()), first: true }),
            Cmd::FindNext => {
                let q = self.last_find.clone();
                self.find(&q, true)
            }
            Cmd::FindPrevious => {
                let q = self.last_find.clone();
                self.find(&q, false)
            }
            Cmd::NextHeading | Cmd::PreviousHeading => {
                let hs = self.heading_lines();
                let next = if cmd == Cmd::NextHeading { hs.iter().find(|(l, _)| *l > line) } else { hs.iter().rev().find(|(l, _)| *l < line) };
                match next {
                    Some((l, _)) => self.go_to_line(*l),
                    None => self.say(if cmd == Cmd::NextHeading { "No heading below." } else { "No heading above." }),
                }
            }
            Cmd::HeadingList => {
                if self.heading_lines().is_empty() {
                    self.say("This notebook has no headings.");
                } else {
                    self.dialog = Some(Dialog::Headings { selected: 0, first: true });
                }
            }
            Cmd::InsertEquation => self.open_equation_dialog(None, None),
            Cmd::EditEquation => match self.equation_at_caret() {
                Some(i) => self.open_equation_dialog(Some(i), None),
                None => self.say("No equation here. Press Alt+equals to insert one."),
            },
            Cmd::ToEquation => {
                // Ctrl+Shift+E goes both ways, and says only what the line is now, in short words:
                // "Equation." or "Plain text.", so pressing it again and again it is always clear
                // which way it went. NVDA reads the line itself.
                //
                // Which piece it works on, first match wins:
                // 1. the cursor is on an equation: that equation becomes plain text;
                // 2. the cursor is in the text an equation was just turned into (Ctrl+T, Ctrl+L or
                //    this key): that piece becomes an equation again, LaTeX or plain;
                // 3. else the selection, or the whole line.
                // Rule 2 matters inside a sentence: read as a whole line, the sentence's own words
                // and colon would not parse as maths, and the equation could not come back.
                let (a, b) = self.selection();
                if a == b
                    && let Some(i) = self.nb.doc.equation_near(a)
                {
                    self.unwrap_equation(i, false);
                    self.say("Plain text.");
                    return;
                }
                let remembered = self.from_equation.clone().filter(|(s, e, t)| {
                    a == b && *s <= a && a <= *e && self.nb.doc.text.chars().skip(*s).take(e - s).collect::<String>() == *t
                });
                let whole_line = a == b && remembered.is_none();
                let (a, b) = match (&remembered, a == b) {
                    (Some((s, e, _)), _) => (*s, *e),
                    (None, true) => self.nb.doc.line_range(line),
                    (None, false) => (a, b),
                };
                let text: String = self.nb.doc.text.chars().skip(a).take(b - a).collect();
                if text.trim().is_empty() {
                    self.say("Nothing to convert on this line.");
                    return;
                }
                // a comment (# or // to the end) stays words beside the equation, as the guide
                // says; only the part before it is read as maths
                let code = Self::code_of(&text);
                let (b, text) = if !code.trim().is_empty() && code.chars().count() < text.chars().count() { (a + code.chars().count(), code) } else { (b, text) };
                let only_equation = self.nb.doc.atoms.iter().position(|x| {
                    matches!(x.kind, AtomKind::Equation { .. }) && text.trim() == self.nb.doc.text.chars().skip(x.start).take(x.end() - x.start).collect::<String>().trim() && a <= x.start && x.end() <= b
                });
                if let Some(i) = only_equation {
                    self.unwrap_equation(i, false);
                    self.say("Plain text.");
                    return;
                }
                match Self::line_to_latex(&text, whole_line) {
                    Ok(latex) => {
                        self.cursor = (b, a);
                        if self.finish_equation(&latex, None).is_ok() {
                            self.from_equation = None;
                            self.say("Equation.");
                        }
                    }
                    Err(e) => self.say(format!("Still plain text: {e}")),
                }
            }
            Cmd::ToPlainText | Cmd::ToLatexText => match self.equation_at_caret() {
                Some(i) => {
                    self.unwrap_equation(i, cmd == Cmd::ToLatexText);
                    self.say(if cmd == Cmd::ToLatexText { "LaTeX." } else { "Plain text." });
                }
                None => self.say("No equation here."),
            },
            Cmd::CopyEquationDown => {
                let above = (0..=line).rev().find_map(|l| {
                    let (s, e) = self.nb.doc.line_range(l);
                    self.nb.doc.atoms.iter().rev().find(|a| a.start >= s && a.end() <= e && matches!(a.kind, AtomKind::Equation { .. })).cloned()
                });
                let Some(a) = above else {
                    self.say("No equation above to copy.");
                    return;
                };
                let AtomKind::Equation { latex, .. } = a.kind else { return };
                self.begin_step();
                let (ls, le) = self.nb.doc.line_range(line);
                if self.is_blank_line(line) {
                    // onto this line when it is empty, as the guide says (it made another line)
                    self.cursor = (ls, ls);
                } else {
                    self.nb.doc.insert(le, "\n");
                    self.cursor = (le + 1, le + 1);
                }
                self.open_equation_dialog(None, Some(latex_to_plain(&latex)));
            }
            Cmd::ReadLine => {
                let out = self.line_spoken(line);
                self.say(if out.is_empty() { "Blank line.".to_string() } else { out });
            }
            Cmd::Bold | Cmd::Italic | Cmd::Underline => {
                let tag = match cmd {
                    Cmd::Bold => "strong",
                    Cmd::Italic => "em",
                    _ => "u",
                };
                let (a, b) = self.selection();
                let was = self.nb.doc.has_mark(if a == b { a } else { a + 1 }, tag);
                self.begin_step();
                self.nb.doc.toggle_mark(a, b, tag);
                let name = match cmd {
                    Cmd::Bold => "Bold",
                    Cmd::Italic => "Italic",
                    _ => "Underline",
                };
                self.say(format!("{name} {}", if was { "off" } else { "on" }));
            }
            Cmd::Heading1 | Cmd::Heading2 | Cmd::Heading3 | Cmd::NormalText => {
                let tag = match cmd {
                    Cmd::Heading1 => "h1",
                    Cmd::Heading2 => "h2",
                    Cmd::Heading3 => "h3",
                    _ => "p",
                };
                self.begin_step();
                self.nb.doc.set_line_tag(line, tag);
                let k = self.nb.doc.blocks[line].kind_words();
                self.say(if k.is_empty() { "Normal text".to_string() } else { k });
            }
            Cmd::BulletList | Cmd::NumberedList => {
                self.begin_step();
                self.nb.doc.toggle_list(line, cmd == Cmd::NumberedList);
                let k = self.nb.doc.blocks[line].kind_words();
                self.say(if k.is_empty() { "Not a list item.".to_string() } else { k });
            }
            Cmd::PageBreak => {
                self.begin_step();
                let (_, le) = self.nb.doc.line_range(line);
                self.nb.doc.insert(le, "\n");
                let start = le + 1;
                self.nb.doc.blocks[line + 1] = Block { tag: "hr".into(), attrs: vec![("class".into(), "page-break".into())], lists: vec![], row: None };
                let text = "Page break";
                let bi = self.nb.doc.text.char_indices().nth(start).map(|(b, _)| b).unwrap_or(self.nb.doc.text.len());
                self.nb.doc.text.insert_str(bi, text);
                for a in &mut self.nb.doc.atoms {
                    if a.start >= start {
                        a.start += text.len();
                    }
                }
                for m in &mut self.nb.doc.marks {
                    if m.start >= start {
                        m.start += text.len();
                        m.end += text.len();
                    }
                }
                self.nb.doc.atoms.push(crate::doc::Atom { start, len: text.len(), kind: AtomKind::PageBreak });
                self.nb.doc.atoms.sort_by_key(|a| a.start);
                self.nb.doc.revision += 1;
                self.nb.doc.insert(start + text.len(), "\n");
                self.nb.doc.blocks[line + 2] = Block::paragraph();
                self.set_cursor = Some((start + text.len() + 1, start + text.len() + 1));
                self.say("Page break.");
            }
            Cmd::InsertGraph => self.open_graph_box(),
            Cmd::ExploreGraph => match self.graph_line_at(line) {
                Some(id) => self.explore(&id),
                None if self.equation_at_caret().is_some() => self.insert_graph(true),
                None => self.say("No graph here. Put the cursor on a graph line or an equation, then press Control+G."),
            },
            Cmd::GraphDescribe | Cmd::GraphPlay | Cmd::GraphNextPoint | Cmd::GraphPreviousPoint | Cmd::GraphNextFunction
            | Cmd::GraphReadPoint | Cmd::GraphSlope | Cmd::GraphLimits | Cmd::GraphBend | Cmd::GraphSlopeSound
            | Cmd::GraphScale | Cmd::GraphStep | Cmd::GraphClose => {
                let key = match cmd {
                    Cmd::GraphDescribe => GKey::I,
                    Cmd::GraphPlay => GKey::Space,
                    Cmd::GraphNextPoint => GKey::Period,
                    Cmd::GraphPreviousPoint => GKey::Comma,
                    Cmd::GraphNextFunction => GKey::Tab,
                    Cmd::GraphReadPoint => GKey::V,
                    Cmd::GraphSlope => GKey::S,
                    Cmd::GraphLimits => GKey::L,
                    Cmd::GraphBend => GKey::B,
                    Cmd::GraphSlopeSound => GKey::D,
                    Cmd::GraphScale => GKey::N,
                    Cmd::GraphStep => GKey::F,
                    _ => GKey::Escape,
                };
                if self.graph.is_some() {
                    self.graph_key(key);
                } else {
                    self.say("Not in graph mode. Put the cursor on a graph line and press Control+G.");
                }
            }
            Cmd::WordCount => {
                let n = self.nb.doc.word_count();
                self.say(format!("{n} words."));
            }
            Cmd::TeacherMode => {
                if self.preview.is_some() {
                    self.say(crate::doc::READ_ONLY);
                    return;
                }
                // A student copy with locks stays one: teacher mode would let its graphs be set
                // again (Graph for students) and a new copy saved without the locks.
                if !self.nb.teacher && self.nb.is_locked_copy() {
                    self.say(crate::locks::NO_TEACHER_MODE);
                    return;
                }
                self.nb.teacher = !self.nb.teacher;
                self.nb.doc.revision += 1;
                self.sync_checks();
                self.say(if self.nb.teacher { "Teacher mode on. Its commands are in Tools, Teacher." } else { "Teacher mode off." });
            }
            Cmd::HideLine | Cmd::HideWords | Cmd::AnswerBox | Cmd::StudentGraph if self.preview.is_some() => self.say(crate::doc::READ_ONLY),
            Cmd::HideLine | Cmd::HideWords | Cmd::StudentGraph if !self.nb.teacher => {
                self.say("Turn on Teacher mode first: Tools, Teacher, Teacher mode.");
            }
            Cmd::HideLine => {
                let (a, b) = self.selection();
                let (la, lb) = (self.nb.doc.line_of(a), self.nb.doc.line_of(b));
                self.begin_step();
                let words = crate::teacher::hide_lines(&mut self.nb.doc, la, lb);
                self.say(words);
            }
            Cmd::HideWords => {
                let (a, b) = self.selection();
                self.begin_step();
                let words = crate::teacher::hide_words(&mut self.nb.doc, a, b);
                self.say(words);
            }
            Cmd::AnswerBox => {
                self.begin_step();
                let line = crate::teacher::answer_box(&mut self.nb.doc, line);
                let (s, _) = self.nb.doc.line_range(line);
                self.set_cursor = Some((s, s));
                self.last_line = line;
                self.say(if self.nb.teacher { "Answer box. Write the answer here: students get the box empty." } else { "Answer box." });
            }
            Cmd::StudentGraph => match self.graph_line_at(line).and_then(|id| self.nb.graphs.iter().find(|(k, _)| *k == id).map(|(k, v)| (k.clone(), v.clone()))) {
                Some((id, g)) => {
                    let has_formula = g.get("functions").and_then(|f| f.as_array()).is_some_and(|a| !a.is_empty());
                    let hide_formula = has_formula && g.pointer("/student/hideFormula").and_then(|v| v.as_bool()).unwrap_or(false);
                    let hide: Vec<String> = g.pointer("/student/hide").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                    let locks = crate::locks::Locks::from_value(g.pointer("/student/locks"));
                    self.dialog = Some(Dialog::StudentGraph { id, has_formula, hide_formula, hide, locks, every: false, first: true });
                    self.say("Graph for students. Students always get the graph itself: its shape and sound.");
                }
                None => self.say("Move to a graph line first (Insert > Graph, or Ctrl+G on an equation)."),
            },
            Cmd::StudentPreview => self.toggle_preview(),
            Cmd::SaveStudentCopy => {
                let copy = crate::teacher::student_copy(self.preview.as_ref().unwrap_or(&self.nb));
                if let Some(p) = rfd::FileDialog::new().add_filter("Math Notebook", &["mathnb"]).set_file_name(format!("{}.mathnb", copy.name)).ask_save() {
                    match nb_core::recovery::write_atomic(&p, &copy.to_json()) {
                        Ok(()) => self.say(format!(
                            "Saved the student copy as {}. Your own file, with the answers, is unchanged.",
                            p.file_name().unwrap_or_default().to_string_lossy()
                        )),
                        Err(e) => self.say(format!("Could not save: {e}")),
                    }
                }
            }
            Cmd::ExportStudentDocx => {
                let copy = crate::teacher::student_copy(self.preview.as_ref().unwrap_or(&self.nb));
                if let Some(p) = rfd::FileDialog::new().add_filter("Word document", &["docx"]).set_file_name(format!("{}.docx", copy.name)).ask_save() {
                    let (bytes, _) = crate::docx::make_docx(&self.doc_to_export(&copy), &copy.graphs, &copy.name);
                    match std::fs::write(&p, bytes) {
                        Ok(()) => self.say(format!("Saved the student copy as {}.", p.file_name().unwrap_or_default().to_string_lossy())),
                        Err(e) => self.say(format!("Could not save: {e}")),
                    }
                }
            }
            Cmd::Keys => self.dialog = Some(Dialog::Keys { selected: 0, first: true }),
            Cmd::Settings => self.dialog = Some(Dialog::Settings { first: true }),
            Cmd::About => {
                self.dialog = Some(Dialog::Message {
                    title: "About Math Notebook".into(),
                    text: format!(
                        "Math Notebook {} (beta). Equations are said with MathCAT {}.",
                        // 0.9.0 is shown as 0.9
                        { let v = env!("CARGO_PKG_VERSION"); v.strip_suffix(".0").unwrap_or(v) },
                        if self.speech.available.lock().unwrap().unwrap_or(false) { "from NVDA" } else { "(not found on this computer)" }
                    ),
                    first: true,
                })
            }
            Cmd::ImportPdf => self.import_pdf(),
            Cmd::ImportAny => {
                let Some(p) = rfd::FileDialog::new().add_filter("PDF or LaTeX", &["pdf", "tex", "latex", "ltx"]).ask_open() else { return };
                self.import_file(&p);
            }
            Cmd::ImportTex => {
                if let Some(p) = rfd::FileDialog::new().add_filter("LaTeX", &["tex", "latex", "ltx"]).ask_open() {
                    self.import_file(&p);
                }
            }
            Cmd::ExportHtml => self.export_html(),
            Cmd::ExportDocx => self.export_docx(),
            Cmd::ExportPdf => self.export_pdf(false),
            Cmd::Recover => self.show_recovery(false),
            Cmd::Print => self.print(),
            Cmd::NextNote | Cmd::PreviousNote => self.move_to_note(if cmd == Cmd::NextNote { 1 } else { -1 }),
            Cmd::ClearNote => {
                let b = &mut self.nb.doc.blocks[line];
                if b.attr("data-warning").is_none() {
                    self.say("This line has no review note.");
                } else {
                    self.begin_step();
                    let b = &mut self.nb.doc.blocks[line];
                    b.attrs.retain(|(k, _)| k != "data-warning" && k != "data-live-check");
                    b.remove_class("warned");
                    self.nb.doc.revision += 1;
                    self.say("Review note removed.");
                }
            }
            Cmd::DrawGraph => self.draw_graph(),
            Cmd::EditGraph => self.edit_graph(),
            Cmd::InsertTable => {
                self.dialog = Some(Dialog::Table { cols: "2".into(), rows: "3".into(), header: true, error: String::new(), first: true });
                self.say("Insert table.");
            }
            Cmd::TableAddRow | Cmd::TableAddColumn | Cmd::TableDeleteRow | Cmd::TableDeleteColumn | Cmd::TableDelete => self.table_command(cmd),
            Cmd::ConvertMath => self.open_convert(),
            Cmd::CheckLine => {
                let words = self.check_line_words();
                self.say(words);
            }
            Cmd::Interval => self.open_interval(),
            Cmd::CopyGraphLatex => self.not_yet("Copying a graph as LaTeX"),
            Cmd::GraphWords | Cmd::GraphWordsAll => self.toggle_graph_words(cmd == Cmd::GraphWordsAll),
            Cmd::GraphLineNumbers => self.toggle_line_numbers(),
            Cmd::GraphMenu | Cmd::GraphDifference | Cmd::GraphTangent | Cmd::GraphNormal | Cmd::GraphSecant | Cmd::GraphWriteLine => {
                let key = match cmd {
                    Cmd::GraphMenu => GKey::Menu,
                    Cmd::GraphDifference => GKey::Minus,
                    Cmd::GraphTangent => GKey::Tangent,
                    Cmd::GraphNormal => GKey::Normal,
                    Cmd::GraphSecant => GKey::Secant,
                    _ => GKey::WriteLine,
                };
                if self.graph.is_some() {
                    self.graph_key(key);
                } else {
                    self.say("Not in graph mode. Put the cursor on a graph line and press Control+G.");
                }
            }
            Cmd::Spelling => self.start_spelling(),
            Cmd::NextMisspelling => self.next_misspelling(),
            Cmd::ExportStudentPdf => self.export_pdf(true),
            Cmd::UserGuide => self.open_guide("README.md", None),
            Cmd::SoundGuide => self.open_sound_guide(),
            Cmd::CheckUpdates => self.start_update_check(true, ctx),
        }
    }

    /// A line as words, with its equations in their spoken words (Ctrl+Shift+R, and Q in graph mode).
    fn line_spoken(&self, line: usize) -> String {
        let (s, e) = self.nb.doc.line_range(line);
        let mut out = String::new();
        let chars: Vec<char> = self.nb.doc.text.chars().collect();
        let mut p = s;
        while p < e {
            if let Some(a) = self.nb.doc.atoms.iter().find(|a| a.start == p) {
                if let AtomKind::Equation { latex, display, .. } = &a.kind {
                    out.push_str(&format!(" {} ", self.equation_words(latex, *display)));
                } else {
                    out.extend(&chars[a.start..a.end().min(chars.len())]);
                }
                p = a.end().max(p + 1);
            } else {
                out.push(chars[p]);
                p += 1;
            }
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Q in graph mode: the question the graph belongs to, the nearest line with words above
    /// its graph line (Ctrl+G puts the graph under the equation, so it is the line above that).
    fn graph_question(&self) -> String {
        let Some(id) = self.graph.as_ref().map(|g| g.graph_id.clone()) else { return String::new() };
        let Some(at) = self.nb.doc.blocks.iter().position(|b| b.attr("data-graph-id") == Some(id.as_str())) else {
            return "This graph has no question above it.".into();
        };
        for l in (0..at).rev() {
            if self.graph_line_at(l).is_some() {
                continue;
            }
            let (s, e) = self.nb.doc.line_range(l);
            let words: String = self.nb.doc.text.chars().enumerate().skip(s).take(e - s)
                .filter(|(p, _)| !self.nb.doc.atoms.iter().any(|a| matches!(a.kind, AtomKind::Equation { .. }) && a.start <= *p && *p < a.end()))
                .map(|(_, c)| c)
                .collect();
            if words.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() >= 2) {
                return format!("Question: {}", self.line_spoken(l));
            }
        }
        "This graph has no question above it.".into()
    }

    /// Tools, Teacher, Preview student copy: exactly what students get, not editable; again: back.
    fn toggle_preview(&mut self) {
        match self.preview.take() {
            None => {
                let mut copy = crate::teacher::student_copy(&self.nb);
                copy.doc.read_only = true;
                copy.doc.revision = self.nb.doc.revision; // previewing changes nothing
                let teacher = std::mem::replace(&mut self.nb, copy);
                self.preview = Some(teacher);
                self.set_cursor = Some((0, 0));
                self.say("Student preview: this is exactly what students get. It cannot be edited; Tools, Teacher, Preview student copy again returns to your document.");
            }
            Some(teacher) => {
                self.nb = teacher;
                self.set_cursor = Some((0, 0));
                self.say("Back to your document, with everything in it.");
            }
        }
        self.last_line = 0;
        self.announced_eq = None;
        if let Some(mb) = &self.menubar {
            for (cmd, item) in &mb.checks {
                if *cmd == Cmd::StudentPreview {
                    item.set_checked(self.preview.is_some());
                }
            }
        }
    }

    /// Equations on a line: (latex) in order.
    fn line_equations(&self, line: usize) -> Vec<String> {
        let (s, e) = self.nb.doc.line_range(line);
        self.nb
            .doc
            .atoms
            .iter()
            .filter(|a| a.start >= s && a.end() <= e)
            .filter_map(|a| match &a.kind {
                AtomKind::Equation { latex, .. } => Some(latex.clone()),
                _ => None,
            })
            .collect()
    }

    /// An empty answer line's words ("Your answer to problem 1", from a PDF or teacher mode):
    /// shown greyed in the line and said when the cursor comes to it. None once it has an answer.
    pub fn answer_placeholder(&self, line: usize) -> Option<String> {
        let b = self.nb.doc.blocks.get(line)?;
        let words = b.attr("data-placeholder").filter(|w| !w.trim().is_empty())?;
        (b.has_class("answer") && self.nb.doc.line_text(line).trim().is_empty() && self.line_equations(line).is_empty()).then(|| words.to_string())
    }

    fn is_blank_line(&self, line: usize) -> bool {
        let b = &self.nb.doc.blocks[line];
        b.tag != "hr" && b.row.is_none() && b.attr("data-graph-id").is_none() && self.nb.doc.line_text(line).trim().is_empty() && self.line_equations(line).is_empty()
    }

    /// The typed maths of a line of text, without its comment (# or // to the end).
    fn code_of(text: &str) -> String {
        let latex = crate::re(r"\\[A-Za-z]|[_^]\{").is_match(text);
        let re = if latex { crate::re(r"(^|[^\\])(#|//|%)") } else { crate::re(r"()(#|//)") };
        match re.captures(text) {
            Some(c) => text[..c.get(2).unwrap().start()].trim_end().to_string(),
            None => text.to_string(),
        }
    }

    /// F9: is this line the same maths as the line above it?
    fn check_line_words(&self) -> String {
        match self.line_verdict(self.caret_line(), true) {
            Some(v) => v.message,
            None => "Move to a line with an equation first.".into(),
        }
    }

    /// The line check of one line against the lines above it; None when the line has no equation
    /// to check (or, away from the caret, more than one). `at_caret`: a line of several
    /// equations is checked at the one the caret is on, as F9 does.
    fn line_verdict(&self, line: usize, at_caret: bool) -> Option<crate::linecheck::Verdict> {
        use crate::linecheck::{Source, check_line};
        if line >= self.nb.doc.blocks.len() || self.graph_line_at(line).is_some() {
            return None;
        }
        let source = |latex: &str| Source { plain: latex_to_plain(latex), latex: Some(latex.to_string()) };
        let here = if at_caret { self.equation_at_caret() } else { None }.and_then(|i| match &self.nb.doc.atoms[i].kind {
            AtomKind::Equation { latex, .. } => Some(latex.clone()),
            _ => None,
        });
        let eqs = self.line_equations(line);
        let eq = here.or_else(|| if eqs.len() == 1 { eqs.first().cloned() } else { None });
        let typed = if eq.is_some() { String::new() } else { Self::code_of(&self.nb.doc.line_text(line)).trim().to_string() };
        if eq.is_none() && !typed.starts_with('=') {
            return None;
        }
        let mut above: Vec<Source> = Vec::new();
        let mut l = line;
        while l > 0 {
            l -= 1;
            if self.is_blank_line(l) {
                continue;
            }
            if self.graph_line_at(l).is_some() {
                break;
            }
            let all = self.line_equations(l);
            let carried = if all.is_empty() { Self::code_of(&self.nb.doc.line_text(l)).trim().to_string() } else { String::new() };
            if all.is_empty() && !carried.starts_with('=') {
                break;
            }
            above.insert(0, match all.last() {
                Some(latex) => source(latex),
                None => Source { plain: carried, latex: None },
            });
        }
        let previous = above.pop();
        // check as I type: a line with nothing above it to follow from is left alone
        if previous.is_none() && !at_caret {
            return None;
        }
        let current = match &eq {
            Some(latex) => source(latex),
            None => Source { plain: typed, latex: None },
        };
        Some(check_line(&current, previous.as_ref(), &above))
    }

    /// Check as I type (Settings, off unless chosen): whether it is on.
    fn check_as_i_type(&self) -> bool {
        setting_bool(&self.settings, "check_lines_as_typed", false) || std::env::var("MATH_NOTEBOOK_CHECK_AS_I_TYPE").as_deref() == Ok("1")
    }

    /// Changes a setting in this window only, without saving it (for tests).
    pub fn set_setting_here(&mut self, key: &str, value: serde_json::Value) {
        self.settings.insert(key.to_string(), value);
    }

    /// How many times the line check's ding has been played.
    pub fn dings(&self) -> usize {
        self.engine.dings
    }

    /// Check as I type, VS Code's way: once typing has stopped for a moment, the lines typed on
    /// are checked as F9 checks them, quietly. A line that does not follow from the line above
    /// gets a review note (F8 goes to it and reads why), a slight tint, and one soft ding.
    /// Nothing is said, so NVDA is never interrupted. A line that follows again loses its mark.
    fn tick_live_check(&mut self, ctx: &egui::Context) {
        // any change counts, not only typing: an equation put in with Alt+=, changed with Ctrl+E,
        // or made from typed text (Ctrl+Shift+E) is checked too
        if self.nb.doc.revision != self.live_rev {
            self.live_rev = self.nb.doc.revision;
            self.live_edit = Instant::now();
            let l = self.caret_line();
            if !self.live_lines.contains(&l) {
                self.live_lines.push(l);
            }
        }
        let arrived = self.live_arrived.take();
        if self.live_lines.is_empty() && arrived.is_none() {
            return;
        }
        if !self.check_as_i_type() || self.graph.is_some() || self.preview.is_some() {
            self.live_lines.clear();
            return;
        }
        // coming to a line that does not follow from the line above: the ding again, each time,
        // so a mistake is not missed
        let mut ding = false;
        if let Some(l) = arrived.filter(|l| !self.live_lines.contains(l)) {
            self.live_check_line(l);
            ding |= self.nb.doc.blocks.get(l).is_some_and(|b| b.attr("data-live-check").is_some());
        }
        // a line is checked on leaving it, or after a pause in typing on it
        let here = self.caret_line();
        let paused = self.live_edit.elapsed() >= Duration::from_millis(1500);
        let (mut lines, waiting): (Vec<usize>, Vec<usize>) = std::mem::take(&mut self.live_lines).into_iter().partition(|&l| paused || l != here);
        self.live_lines = waiting;
        if !self.live_lines.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if lines.is_empty() {
            if ding {
                self.engine.ding();
            }
            return;
        }
        // a marked line just below one typed on is checked again: what it follows from changed
        for l in lines.clone() {
            if self.nb.doc.blocks.get(l + 1).is_some_and(|b| b.attr("data-live-check").is_some()) && !lines.contains(&(l + 1)) {
                lines.push(l + 1);
            }
        }
        for l in lines {
            ding |= self.live_check_line(l);
        }
        if ding {
            self.engine.ding();
        }
    }

    /// One line of check as I type. Returns whether it was newly found not to follow (a line
    /// already marked is not dinged again while it stays wrong).
    fn live_check_line(&mut self, l: usize) -> bool {
        let Some(block) = self.nb.doc.blocks.get(l) else { return false };
        let live = block.attr("data-live-check").is_some();
        // a review note of another kind (from a PDF, say) is left alone
        if block.attr("data-warning").is_some() && !live {
            return false;
        }
        let verdict = self.line_verdict(l, false);
        let block = &mut self.nb.doc.blocks[l];
        match verdict {
            Some(v) if v.verdict == "different" => {
                // (still marked: its note is brought up to date, with no second ding)
                let note = serde_json::to_string(&[v.message]).unwrap_or_default();
                block.attrs.retain(|(k, _)| k != "data-warning" && k != "data-live-check");
                block.add_class("warned");
                block.attrs.push(("data-warning".into(), note));
                block.attrs.push(("data-live-check".into(), String::new()));
                !live
            }
            _ => {
                if live {
                    block.attrs.retain(|(k, _)| k != "data-warning" && k != "data-live-check");
                    block.remove_class("warned");
                }
                false
            }
        }
    }

    /// F8 and Shift+F8: the next or previous line with a review note.
    fn move_to_note(&mut self, dir: i32) {
        let all: Vec<usize> = (0..self.nb.doc.blocks.len()).filter(|&l| self.nb.doc.blocks[l].attr("data-warning").is_some()).collect();
        if all.is_empty() {
            self.say("There are no review notes.");
            return;
        }
        let here = self.caret_line();
        let target = if dir > 0 { all.iter().position(|&l| l > here) } else { all.iter().rposition(|&l| l < here) };
        let Some(k) = target else {
            self.say(if dir > 0 { "No more review notes below." } else { "No review notes above." });
            return;
        };
        let l = all[k];
        let (s, _) = self.nb.doc.line_range(l);
        self.set_cursor = Some((s, s));
        self.last_line = l;
        let notes: Vec<String> = serde_json::from_str(self.nb.doc.blocks[l].attr("data-warning").unwrap_or("[]")).unwrap_or_default();
        let mut spoken = String::new();
        let (ls, le) = self.nb.doc.line_range(l);
        let chars: Vec<char> = self.nb.doc.text.chars().collect();
        let mut p = ls;
        while p < le {
            if let Some(a) = self.nb.doc.atoms.iter().find(|a| a.start == p) {
                if let AtomKind::Equation { latex, .. } = &a.kind {
                    spoken.push_str(&format!(" {} ", latex_to_plain(latex)));
                } else {
                    spoken.extend(&chars[a.start..a.end().min(chars.len())]);
                }
                p = a.end().max(p + 1);
            } else {
                spoken.push(chars[p]);
                p += 1;
            }
        }
        let spoken = spoken.split_whitespace().collect::<Vec<_>>().join(" ");
        self.say(format!("Review note {} of {}: {} The line reads: {spoken}", k + 1, all.len(), notes.join(" ")));
    }

    /// File > Import: a file chosen to bring in, by what it is. The Windows file box lets a name
    /// be typed whatever the list shows, so a notebook or any other file can arrive here: a
    /// notebook (.mathnb) is opened as File > Open opens it (read as LaTeX, its inner HTML would
    /// land in the document as text); a file that is neither PDF, LaTeX nor a notebook is
    /// refused with a reason.
    pub fn import_file(&mut self, path: &std::path::Path) {
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if ext == "pdf" {
            return self.import_pdf_path(path);
        }
        // the first bytes say what it is when the name does not
        let head: String = std::fs::read(path).map(|b| String::from_utf8_lossy(&b[..b.len().min(4096)]).into_owned()).unwrap_or_default();
        let is_notebook = ext == "mathnb" || (head.trim_start().starts_with('{') && head.contains("\"math-notebook\""));
        if is_notebook {
            if self.confirm_discard() {
                self.open_path(path.to_path_buf());
            }
            return;
        }
        let looks_like_latex = ["tex", "latex", "ltx"].contains(&ext.as_str()) || ["\\documentclass", "\\begin{", "\\section", "$"].iter().any(|s| head.contains(s));
        if looks_like_latex {
            return self.import_tex(path);
        }
        self.say(format!("{name} cannot be imported: File > Import reads PDF and LaTeX files. A notebook opens with File > Open."));
    }

    /// Import > LaTeX: the .tex file's text, maths and structure (teximport.rs does the reading).
    pub fn import_tex(&mut self, path: &std::path::Path) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let text = match std::fs::read(path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                self.say(format!("Could not read {name}: {e}"));
                return;
            }
        };
        let result = match crate::teximport::tex_to_blocks(&text) {
            Ok(r) => r,
            Err(e) => {
                self.say(format!("Could not read {name}: {e}"));
                return;
            }
        };
        let nb = &mut self.nb;
        let mut html = crate::teximport::blocks_html_with(&result.blocks, &mut |g| {
            let id = nb.new_graph_id();
            nb.graphs.push((id.clone(), g.clone()));
            id
        });
        if !result.notes.is_empty() {
            // What could not be read is said at the end, as review notes (F8 goes to them).
            html.push_str(&format!(
                r#"<p class="warned" data-warning="{}">{}</p>"#,
                crate::html::escape_attr(&serde_json::to_string(&result.notes).unwrap()),
                crate::html::escape_text(&format!("Notes from importing {name}: {}.", result.notes.len()))
            ));
        }
        let added = Document::from_html(&html);
        let equations = added.equations().count();
        self.begin_step();
        let empty = self.nb.doc.text.trim().is_empty() && self.nb.doc.atoms.is_empty();
        let start;
        if empty {
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = added;
            self.nb.doc.revision = rev;
            self.nb.name = result.title.clone().unwrap_or_else(|| crate::re(r"(?i)\.(tex|latex|ltx)$").replace(&name, "").to_string());
            start = 0;
        } else {
            let mut combined = self.nb.doc.to_html();
            start = self.nb.doc.char_count() + 1;
            combined.push_str(&html);
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = Document::from_html(&combined);
            self.nb.doc.revision = rev;
        }
        self.set_cursor = Some((start, start));
        self.last_line = self.nb.doc.line_of(start);
        // graphs from a page say their numbers as the settings ask
        let rev = self.nb.doc.revision;
        self.refresh_graph_lines();
        self.nb.doc.revision = rev;
        let n = result.notes.len();
        self.say(format!(
            "Imported {name}: {equations} {}.{}",
            if equations == 1 { "equation" } else { "equations" },
            if n > 0 { format!(" {n} {} on what could not be read; F8 goes to them.", if n == 1 { "note" } else { "notes" }) } else { String::new() }
        ));
    }

    // ---------- graph lines: their descriptions (F4, Shift+F4, F2) ----------

    /// A graph's words: its description, with the numbers of a graph read from a page rounded
    /// (the nearest half when that close, else one decimal) unless Settings asks for them as read.
    fn graph_words(&self, g: &serde_json::Value) -> String {
        let words = g.get("summary").and_then(|v| v.as_str()).unwrap_or("no description.").to_string();
        let from_page = g.get("curves").is_some_and(|c| c.is_array())
            && g.get("read").is_none()
            && g.get("asEquation").is_none()
            && g.get("functions").and_then(|f| f.as_array()).is_none_or(|a| a.is_empty())
            && g.get("equations").and_then(|f| f.as_array()).is_none_or(|a| a.is_empty());
        let rounded = self.settings.get("graph_line_numbers").and_then(|v| v.as_str()) != Some("exact");
        if !(rounded && from_page) {
            return words;
        }
        crate::re(r"(−|-|minus )?(\d+\.\d+)")
            .replace_all(&words, |c: &regex::Captures| {
                let v: f64 = c[2].parse().unwrap_or(0.0);
                let half = (v * 2.0).round() / 2.0;
                let r = if (v - half).abs() <= 0.06 + 1e-9 { half } else { (v * 10.0).round() / 10.0 };
                let sign = if r == 0.0 { "" } else { c.get(1).map(|m| m.as_str()).unwrap_or("") };
                format!("{sign}{}", crate::graph::format_number(r))
            })
            .to_string()
    }

    fn first_sentence(words: &str) -> Option<String> {
        let re = crate::re(r"^(.*?[.!?])\s+\S");
        let first = re.captures(words)?[1].to_string();
        (first.len() < words.trim().len()).then_some(first)
    }

    /// Write a graph line's words again (short or full, numbers as chosen).
    fn write_graph_line(&mut self, line: usize) {
        let Some(id) = self.graph_line_at(line) else { return };
        let Some((_, g)) = self.nb.graphs.iter().find(|(k, _)| *k == id).map(|(k, v)| (k.clone(), v.clone())) else { return };
        let words = self.graph_words(&g);
        let current = self.nb.doc.line_text(line);
        let prefix = graph_prefix(&current);
        let short_attr = self.nb.doc.blocks[line].attr("data-short") == Some("true");
        let first = if short_attr { Self::first_sentence(&words) } else { None };
        if short_attr && first.is_none() {
            self.nb.doc.blocks[line].attrs.retain(|(k, _)| k != "data-short");
        }
        let text = match first {
            Some(f) => crate::doc::graph_line_text(&prefix, &format!("{f} The rest of the description is hidden; F4 shows it.")),
            None => crate::doc::graph_line_text(&prefix, &words),
        };
        if current != text {
            let (_, end) = self.nb.doc.line_range(line);
            let before = self.nb.doc.char_count();
            let (a, b) = self.set_cursor.unwrap_or(self.cursor);
            self.nb.doc.set_locked_line(line, &text);
            // the caret stays at the letter it is at, below a description that got longer or shorter
            let (start, now) = self.nb.doc.line_range(line);
            let moved = |p: usize| if p > end { p + self.nb.doc.char_count() - before } else if p > start { p.min(now) } else { p };
            let after = (moved(a), moved(b));
            if after != (a, b) {
                self.cursor = after;
                self.set_cursor = Some(after);
            }
        }
    }

    /// After opening: graph lines whose words depend on the settings are written again.
    fn refresh_graph_lines(&mut self) {
        let rev = self.nb.doc.revision;
        for l in 0..self.nb.doc.blocks.len() {
            if self.graph_line_at(l).is_some() {
                let short = self.nb.doc.blocks[l].attr("data-short").is_some();
                let id = self.graph_line_at(l).unwrap();
                let mut from_page = false;
                let mut told = false;
                if let Some((_, g)) = self.nb.graphs.iter_mut().find(|(k, _)| *k == id) {
                    from_page = g.get("curves").is_some();
                    if let Some(words) = graph::retold(g) {
                        g["summary"] = words.into();
                        told = true;
                    }
                }
                if short || from_page || told {
                    self.write_graph_line(l);
                }
                // a notebook saved before graph lines said "Description:"
                let text = self.nb.doc.line_text(l);
                let prefix = graph_prefix(&text);
                if let Some(words) = text.strip_prefix(&format!("{prefix}: "))
                    && !words.starts_with(crate::doc::DESCRIBED)
                {
                    self.nb.doc.set_locked_line(l, &format!("{prefix}: {}{words}", crate::doc::DESCRIBED));
                }
            }
        }
        self.nb.doc.revision = rev; // only shown differently: not a change to the notebook
    }

    /// F4 on a graph line: its description in full, or only its first sentence. Shift+F4: every graph.
    fn toggle_graph_words(&mut self, all: bool) {
        let here = self.caret_line();
        let lines: Vec<usize> = if all {
            (0..self.nb.doc.blocks.len()).filter(|&l| self.graph_line_at(l).is_some()).collect()
        } else if self.graph_line_at(here).is_some() {
            vec![here]
        } else {
            vec![]
        };
        if lines.is_empty() {
            self.say(if all { "There is no graph in this document." } else { "Move to a graph line first. F4 there shows or hides its description; Shift+F4 does that for every graph." });
            return;
        }
        let able: Vec<usize> = lines
            .into_iter()
            .filter(|&l| {
                let id = self.graph_line_at(l).unwrap();
                self.nb.graphs.iter().find(|(k, _)| *k == id).is_some_and(|(_, g)| Self::first_sentence(g.get("summary").and_then(|v| v.as_str()).unwrap_or("")).is_some())
            })
            .collect();
        if able.is_empty() {
            self.say(if all { "No graph here has more than one sentence of description." } else { "This description is one sentence; there is nothing to hide." });
            return;
        }
        let hide = if all { able.iter().all(|&l| self.nb.doc.blocks[l].attr("data-short") != Some("true")) } else { self.nb.doc.blocks[able[0]].attr("data-short") != Some("true") };
        self.begin_step();
        for &l in &able {
            let b = &mut self.nb.doc.blocks[l];
            b.attrs.retain(|(k, _)| k != "data-short");
            if hide {
                b.attrs.push(("data-short".into(), "true".into()));
            }
            self.write_graph_line(l);
        }
        if self.graph_line_at(here).is_some() {
            let (s, _) = self.nb.doc.line_range(here);
            self.set_cursor = Some((s, s));
        }
        let count = format!("{} {}", able.len(), if able.len() == 1 { "graph" } else { "graphs" });
        let words = if all {
            if hide { format!("Descriptions hidden for {count}. Shift+F4 shows them again.") } else { format!("Descriptions shown for {count}.") }
        } else if hide {
            "Description hidden. F4 shows it again.".to_string()
        } else {
            let id = self.graph_line_at(able[0]).unwrap();
            let g = self.nb.graphs.iter().find(|(k, _)| *k == id).map(|(_, g)| g.clone()).unwrap_or_default();
            format!("Description shown. {}", self.graph_words(&g))
        };
        self.say(words);
    }

    /// F2: the numbers in descriptions of graphs read from a PDF, rounded or as read (a setting).
    fn toggle_line_numbers(&mut self) {
        let exact = self.settings.get("graph_line_numbers").and_then(|v| v.as_str()) == Some("exact");
        let next = if exact { "rounded" } else { "exact" };
        match nb_core::settings::save(&serde_json::json!({ "graph_line_numbers": next })) {
            Ok(all) => {
                self.settings = all;
                self.refresh_graph_lines();
                self.say(if next == "exact" {
                    "Numbers in graph descriptions: as read from the page, two decimals."
                } else {
                    "Numbers in graph descriptions: rounded to the nearest half or tenth."
                });
            }
            Err(e) => self.say(e),
        }
    }

    // ---------- the interval box (Ctrl+Shift+D) and the conversion window (Ctrl+Shift+M) ----------

    /// The equation's maths without its interval, and the interval as it was typed.
    fn without_interval(plain: &str) -> (String, String) {
        if let Ok(Some(d)) = crate::equation::split_domain(plain) {
            let typed = match &d.interval {
                Some(iv) if d.kind == "interval" => format!("{}{}, {}{}", iv.open, iv.lo, iv.hi, iv.close),
                _ => d.inner.clone(),
            };
            return (d.main, typed);
        }
        let parts: Vec<&str> = plain.split(',').collect();
        let xre = crate::re(r"\bx\b");
        if parts.len() > 1 && parts[1..].iter().all(|p| (p.contains('<') || p.contains('>')) && xre.is_match(p)) {
            return (parts[0].trim().into(), parts[1..].join(", ").trim().into());
        }
        (plain.into(), String::new())
    }

    fn open_interval(&mut self) {
        let Some(i) = self.equation_at_caret() else {
            self.say("Move next to an equation first, for example y = sin x.");
            return;
        };
        let AtomKind::Equation { latex, .. } = &self.nb.doc.atoms[i].kind else { return };
        let (main, typed) = Self::without_interval(&latex_to_plain(latex));
        self.say(format!("Interval. For the equation {main}. Interval for x: {}", if typed.is_empty() { "none".to_string() } else { typed.clone() }));
        self.dialog = Some(Dialog::Interval { eq: i, main, text: typed, error: String::new(), first: true });
    }

    /// What was typed, as the words the equation gets: [0, 2pi], (0, pi], 0 < x <= pi, "0 to 2pi".
    fn interval_text(typed: &str) -> Result<String, String> {
        let t = crate::re(r"(?i)^(x\s*(in|∈)|on|for)\s+").replace(typed.trim(), "").trim().to_string();
        let t = match crate::re(r"(?i)^(.+?)\s+to\s+(.+)$").captures(&t) {
            Some(c) => format!("[{}, {}]", c[1].trim(), c[2].trim()),
            None => t,
        };
        if t.starts_with(['[', '(']) {
            return Ok(format!("x in {t}"));
        }
        if crate::re(r"\bx\b").is_match(&t) {
            return Ok(t);
        }
        Err("Write the interval with brackets, for example [0, 2pi] or (0, pi], or as 0 < x < pi.".into())
    }

    fn commit_interval(&mut self, eq: usize, main: &str, typed: &str) -> Result<(), String> {
        let latex = if typed.trim().is_empty() {
            plain_to_latex(main).map_err(|e| e.0)?
        } else {
            let words = Self::interval_text(typed)?;
            let cond = crate::equation::interval_condition(&words).map_err(|e| e.0)?.unwrap_or_else(|| words.clone());
            if cond == "otherwise" {
                return Err("That interval is every x; leave the box empty instead.".into());
            }
            plain_to_latex(&format!("{main}, {words}")).map_err(|e| e.0)?
        };
        self.begin_step();
        let (_, end) = self.nb.doc.set_equation(eq, &latex);
        self.set_cursor = Some((end, end));
        self.say(if typed.trim().is_empty() {
            format!("Interval taken away. Equation: {}", latex_to_plain(&latex))
        } else {
            format!("Equation: {}. Ctrl+G graphs it on this interval.", latex_to_plain(&latex))
        });
        Ok(())
    }

    fn open_convert(&mut self) {
        let (a, b) = self.selection();
        let (input, from) = match self.equation_at_caret().map(|i| &self.nb.doc.atoms[i].kind) {
            Some(AtomKind::Equation { latex, .. }) => (latex.clone(), 2),
            _ if a != b => (self.nb.doc.text.chars().skip(a).take(b - a).collect::<String>().trim().to_string(), 0),
            _ => (String::new(), 0),
        };
        let mut d = Dialog::Convert { input, from, to: 0, output: String::new(), latex: String::new(), error: String::new(), note: String::new(), first: true };
        Self::run_convert(&mut d);
        self.dialog = Some(d);
        self.say("Convert math. Write plain text, LaTeX or MathML; the result updates as you type. Control+Enter copies it.");
    }

    fn detect_format(text: &str) -> usize {
        let s = text.trim();
        if crate::re(r"(?i)^<(?:[\w-]+:)?math[\s>]").is_match(s) || s.starts_with("<?xml") {
            return 3;
        }
        if crate::re(r"\\[A-Za-z]+|\\[{}|,;:! %]|[_^]\{").is_match(s) {
            return 2;
        }
        1
    }

    /// from: 0 auto, 1 plain, 2 LaTeX, 3 MathML; to: 0 LaTeX, 1 plain, 2 MathML.
    fn run_convert(d: &mut Dialog) {
        let Dialog::Convert { input, from, to, output, latex, error, note, .. } = d else { return };
        let source = if *from == 0 { Self::detect_format(input) } else { *from };
        let names = ["", "plain text", "LaTeX", "MathML"];
        *note = if *from == 0 && !input.trim().is_empty() { format!("(this looks like {})", names[source]) } else { String::new() };
        if input.trim().is_empty() {
            *output = String::new();
            *latex = String::new();
            *error = String::new();
            return;
        }
        let made: Result<String, String> = match source {
            1 => plain_to_latex(input).map_err(|e| e.0),
            2 => Ok(crate::equation::mixed_to_latex(input).unwrap_or_else(|| input.trim().to_string())),
            _ => crate::mathml::mathml_to_latex(input),
        };
        match made.and_then(|l| nb_core::tex::latex_to_mathml(&l, false).map(|m| (l, m))) {
            Ok((l, m)) => {
                *output = match *to {
                    0 => l.clone(),
                    1 => latex_to_plain(&l),
                    _ => m,
                };
                *latex = l;
                *error = String::new();
            }
            Err(e) => {
                *output = String::new();
                *latex = String::new();
                *error = format!("Cannot convert: {e}");
            }
        }
    }

    // ---------- the clipboard ----------

    /// Copy (and Cut): the selection as HTML, so its equations and formatting go along, and as
    /// plain text for other programs.
    pub fn copy_selection(&mut self, cut: bool) {
        let (a, b) = self.selection();
        if a == b {
            return;
        }
        let part = self.nb.doc.slice(a, b);
        let text: String = self.nb.doc.text.chars().skip(a).take(b - a).collect();
        if !crate::clipboard::write(&part.to_html(), &text) {
            self.say("Could not use the clipboard.");
            return;
        }
        if cut {
            self.begin_step();
            self.nb.doc.delete(a, b);
            let at = self.nb.doc.cursor_fix.take().unwrap_or(a);
            self.set_cursor = Some((at, at));
        }
    }

    /// Paste: HTML from web pages, Word or the notebook itself keeps its structure and its maths
    /// (MathML becomes an equation); plain text is typed in. plain: Paste as plain text.
    pub fn paste(&mut self, plain: bool) {
        // a picture with no text (a graph copied from a web page or a screenshot): read as a graph
        if !plain
            && crate::clipboard::read_text().is_none_or(|t| t.trim().is_empty())
            && let Some(bytes) = crate::clipboard::read_image()
        {
            self.paste_picture(bytes, nb_core::pipeline::PASTED_PICTURE_LIMIT);
            return;
        }
        let html = if plain { None } else { crate::clipboard::read_html() };
        let (a, b) = self.selection();
        // (inside a graph's description, or over part of one: not possible)
        if self.nb.doc.atoms.iter().any(|x| x.kind == AtomKind::Locked && if a == b { x.start < a && a < x.end() } else { x.start < b && a < x.end() && (x.start < a || b < x.end()) }) {
            self.say(crate::doc::DESCRIPTION);
            return;
        }
        self.begin_step();
        if a != b {
            self.nb.doc.delete(a, b);
        }
        let at = self.nb.doc.cursor_fix.take().unwrap_or(a);
        let end = match html {
            Some(h) => {
                let cleaned = crate::mathml::clean_paste(&h);
                let mut part = Document::from_html(&cleaned);
                self.own_pasted_graphs(&mut part);
                // a single block of loose text goes into the line as it is
                if part.blocks.len() == 1 && part.blocks[0].tag.is_empty() {
                    part.blocks[0] = self.nb.doc.blocks[self.nb.doc.line_of(at)].clone();
                }
                self.nb.doc.splice(at, &part)
            }
            None => {
                let text = crate::clipboard::read_text().unwrap_or_default();
                at + self.nb.doc.insert(at, &text)
            }
        };
        if let Some(msg) = self.nb.doc.refused.take() {
            self.say(msg);
        }
        self.set_cursor = Some((end, end));
    }

    /// Pasted graph lines: a graph of this notebook becomes a graph of its own (a copy, so that
    /// changing one does not change the other); one this notebook does not have is only its words.
    fn own_pasted_graphs(&mut self, part: &mut Document) {
        for line in 0..part.blocks.len() {
            let Some(id) = part.blocks[line].attr("data-graph-id").map(String::from) else { continue };
            match self.nb.graphs.iter().find(|(k, _)| *k == id).map(|(_, g)| g.clone()) {
                Some(g) => {
                    let new = self.nb.new_graph_id();
                    for (k, v) in &mut part.blocks[line].attrs {
                        if k == "data-graph-id" {
                            *v = new.clone();
                        }
                    }
                    self.nb.graphs.push((new, g));
                }
                None => {
                    let (s, e) = part.line_range(line);
                    part.atoms.retain(|x| !(x.kind == AtomKind::Locked && s <= x.start && x.end() <= e));
                    part.blocks[line] = Block::paragraph();
                }
            }
        }
    }

    /// A picture of a graph, read here and now within the pasted-picture limit (nb-core's
    /// PASTED_PICTURE_LIMIT, 10 seconds). It goes in under the caret's line as a graph line with
    /// its picture, and graph mode opens on it; a picture that cannot be read as a graph becomes
    /// a line saying why. This call blocks, so the menu commands use `paste_picture` instead,
    /// which reads on a background thread and never makes the window wait.
    pub fn graph_from_picture(&mut self, bytes: &[u8]) {
        match nb_core::pipeline::read_picture_bytes_within(bytes, nb_core::pipeline::PASTED_PICTURE_LIMIT) {
            Ok(numbers) => self.picture_read(bytes.to_vec(), numbers),
            Err(e) => self.say(format!("Could not read the picture: {e}")),
        }
    }

    /// Ctrl+V of a picture, Edit > Graph from picture: the picture reader reads it on a thread of
    /// its own, at most `limit`; `poll_paste` puts it in when it is read. The window goes on.
    pub fn paste_picture(&mut self, bytes: Vec<u8>, limit: Duration) {
        if self.pasting.is_some() {
            self.say("A picture is already being read. Wait a moment.");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let copy = bytes.clone();
        std::thread::spawn(move || {
            let _ = tx.send(nb_core::pipeline::read_picture_bytes_within(&copy, limit));
        });
        self.pasting = Some((bytes, rx));
        self.say("Reading the picture.");
    }

    /// Whether a pasted picture is still being read.
    pub fn picture_pasting(&self) -> bool {
        self.pasting.is_some()
    }

    /// The pasted picture, once it is read (or ran out of time: then it is asked about).
    fn poll_paste(&mut self, ctx: &egui::Context) {
        let Some((_, rx)) = &self.pasting else { return };
        match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.pasting = None;
                self.say("Could not read the picture.");
            }
            Ok(result) => {
                let (bytes, _) = self.pasting.take().unwrap();
                match result {
                    Ok(numbers) => self.picture_read(bytes, numbers),
                    Err(e) => self.say(format!("Could not read the picture: {e}")),
                }
            }
        }
    }

    /// A pasted picture's reading: out of time, it is asked about ("Try again" or "Keep it as it
    /// is"); otherwise it goes in.
    fn picture_read(&mut self, bytes: Vec<u8>, numbers: serde_json::Value) {
        if numbers["status"].as_str() == Some("timed_out") && self.dialog.is_none() {
            self.dialog = Some(Dialog::PasteTimedOut { bytes, numbers, first: true });
            return;
        }
        self.insert_picture(&bytes, numbers);
    }

    /// A read picture put in under the caret's line (or into it, when it is empty).
    fn insert_picture(&mut self, bytes: &[u8], numbers: serde_json::Value) {
        let graphish = matches!(numbers["status"].as_str(), Some("estimated" | "no_axes" | "no_scale"));
        let figure = serde_json::json!({"type": if graphish { "coordinate_graph" } else { "other" }, "numbers": numbers, "picture": "pasted.png"});
        let html = self.with_sinks_and("pasted", Some(bytes), |s| crate::pdfimport::figure_html(&figure, s));
        let part = Document::from_html(&html);
        if part.char_count() == 0 {
            self.say("Could not read the picture.");
            return;
        }
        self.begin_step();
        // its own lines, right after the caret's line (or in it, when that line is empty)
        let line = self.caret_line();
        let first = if self.nb.doc.line_text(line).trim().is_empty() && self.nb.doc.blocks[line].tag == "p" {
            line
        } else {
            let (_, le) = self.nb.doc.line_range(line);
            self.nb.doc.insert(le, "\n");
            line + 1
        };
        self.nb.doc.blocks[first] = Block::paragraph();
        let (start, _) = self.nb.doc.line_range(first);
        self.nb.doc.splice(start, &part);
        for (k, b) in part.blocks.iter().enumerate() {
            if let Some(slot) = self.nb.doc.blocks.get_mut(first + k) {
                *slot = b.clone();
            }
        }
        self.nb.doc.revision += 1;
        self.refresh_graph_lines();
        self.set_cursor = Some((start, start));
        self.last_line = first;
        match self.graph_line_at(first) {
            Some(id) => self.explore(&id),
            None => {
                let words = self.nb.doc.line_text(first);
                self.say(words);
            }
        }
    }

    /// Search all PDFs: bring the page of a result into the document, at the end, with its
    /// graphs and pictures, and put the caret on its first line.
    fn bring_page_in(&mut self, id: &str, page: usize, name: &str) {
        let Some(record) = nb_core::pipeline::load_page(id, page) else {
            self.say(format!("Page {page} of {name} could not be found."));
            return;
        };
        self.begin_step();
        let html = self.with_sinks(id, |s| crate::pdfimport::page_html_with(&record, s));
        let start = self.nb.doc.char_count() + 1;
        let first = self.nb.doc.blocks.len();
        let mut all = self.nb.doc.to_html();
        all.push_str(&html);
        let rev = self.nb.doc.revision + 1;
        self.nb.doc = Document::from_html(&all);
        self.nb.doc.revision = rev;
        self.refresh_graph_lines();
        let start = start.min(self.nb.doc.char_count());
        self.set_cursor = Some((start, start));
        self.last_line = first.min(self.nb.doc.blocks.len() - 1);
        if self.waiting_figures(id) > 0 && !self.picture_waits.iter().any(|w| w.id == id) {
            self.picture_waits.push(PictureWait { id: id.to_string(), name: name.to_string(), idle: 0, polled: Instant::now() });
        }
        self.say(format!("Page {page} of {name} is at the end of the document; the cursor is on it."));
    }

    /// One result of Search all PDFs, as it is read: the PDF, the page, the words found.
    fn search_result_words(r: &serde_json::Value) -> String {
        format!("{}, page {}: {}", r["name"].as_str().unwrap_or("").trim_end_matches(".pdf"), r["page"], r["text"].as_str().unwrap_or("").trim())
    }

    // ---------- tables ----------

    fn select_cell(&mut self, line: usize, col: usize) {
        let b = self.nb.doc.cell_bounds(line);
        let (a, e) = b[col.min(b.len() - 1)];
        // the cell's text is selected, as in Word, so typing replaces it
        self.set_cursor = Some((e, a));
        self.last_line = line;
    }

    fn table_command(&mut self, cmd: Cmd) {
        let Some((line, col)) = self.nb.doc.cell_at(self.caret()) else {
            self.say("Move into a table first.");
            return;
        };
        self.begin_step();
        let doc = &mut self.nb.doc;
        match cmd {
            Cmd::TableAddRow => {
                let l = doc.add_row_below(line);
                let n = doc.table_lines(l).iter().position(|&x| x == l).unwrap_or(0) + 1;
                let (s, _) = doc.cell_bounds(l)[col.min(doc.cell_bounds(l).len() - 1)];
                self.set_cursor = Some((s, s));
                self.say(format!("Row added below; you are in row {n}."));
            }
            Cmd::TableAddColumn => {
                doc.add_column(line, col);
                let (s, _) = doc.cell_bounds(line)[col + 1];
                self.set_cursor = Some((s, s));
                self.say(format!("Column added to the right; you are in column {}.", col + 2));
            }
            Cmd::TableDeleteRow if doc.table_lines(line).len() > 1 => {
                let to = doc.delete_row(line);
                let left = doc.table_lines(to.min(doc.blocks.len() - 1)).len();
                let to = if doc.blocks[to].row.is_some() { to } else { to.saturating_sub(1) };
                let b = doc.cell_bounds(to);
                let (s, _) = b[col.min(b.len() - 1)];
                self.set_cursor = Some((s, s));
                self.say(format!("Row deleted. {left} {} left.", if left == 1 { "row" } else { "rows" }));
            }
            Cmd::TableDeleteColumn if doc.cell_bounds(line).len() > 1 => {
                doc.delete_column(line, col);
                let b = doc.cell_bounds(line);
                let (s, _) = b[col.min(b.len() - 1)];
                self.set_cursor = Some((s, s));
                let n = b.len();
                self.say(format!("Column deleted. {n} {} left.", if n == 1 { "column" } else { "columns" }));
            }
            _ => {
                let to = doc.delete_table(line);
                let (s, _) = doc.line_range(to);
                self.set_cursor = Some((s, s));
                self.say("Table deleted.");
            }
        }
    }

    /// Tab and Shift+Tab in a table: the next or previous cell; Tab in the last cell adds a row.
    fn move_cell(&mut self, dir: i32) -> bool {
        let Some((line, col)) = self.nb.doc.cell_at(self.caret()) else { return false };
        let lines = self.nb.doc.table_lines(line);
        let cells: Vec<(usize, usize)> = lines.iter().flat_map(|&l| (0..self.nb.doc.cell_bounds(l).len()).map(move |c| (l, c))).collect();
        let here = cells.iter().position(|&x| x == (line, col)).unwrap_or(0) as i32 + dir;
        if here >= cells.len() as i32 {
            self.begin_step();
            let l = self.nb.doc.add_row_below(*lines.last().unwrap());
            let (s, _) = self.nb.doc.cell_bounds(l)[0];
            self.set_cursor = Some((s, s));
            self.say(format!("Row {} added.", lines.len() + 1));
            return true;
        }
        if here < 0 {
            self.say("First cell of the table.");
            return true;
        }
        let (l, c) = cells[here as usize];
        self.select_cell(l, c);
        true
    }

    // ---------- spelling (F7, Alt+F7), with nb-core's Windows spell checker ----------

    /// Every mistake in the document (equations, graph lines and page breaks are not checked).
    fn check_spelling(&self) -> Result<Vec<Mistake>, String> {
        let doc = &self.nb.doc;
        let chars: Vec<char> = doc.text.chars().collect();
        let mut lines = Vec::new();
        for l in 0..doc.blocks.len() {
            let (s, e) = doc.line_range(l);
            let mut t: Vec<char> = chars[s..e].to_vec();
            if doc.blocks[l].attr("data-graph-id").is_some() || doc.blocks[l].tag == "hr" {
                t = vec![' '; t.len()];
            }
            for a in &doc.atoms {
                if a.start >= s && a.end() <= e && !matches!(a.kind, AtomKind::Break) {
                    for c in t.iter_mut().skip(a.start - s).take(a.len) {
                        *c = ' ';
                    }
                }
            }
            lines.push((s, t));
        }
        let texts: Vec<String> = lines.iter().map(|(_, t)| t.iter().collect()).collect();
        let results = nb_core::spelling::check(&texts)?;
        let mut out = Vec::new();
        for (k, found) in results.into_iter().enumerate() {
            let (s, t) = &lines[k];
            // positions count UTF-16 units: back to characters
            let mut units = Vec::with_capacity(t.len() + 1);
            let mut u = 0;
            for c in t {
                units.push(u);
                u += c.len_utf16();
            }
            units.push(u);
            let to_char = |x: usize| units.iter().position(|&v| v >= x).unwrap_or(t.len());
            for m in found {
                let word = m.word.clone();
                if m.action != "delete"
                    && (word.chars().count() < 2 || word.chars().any(|c| c.is_ascii_digit()) || MATH_WORDS.contains(&word.to_lowercase().as_str()) || self.spell_ignored.contains(&word))
                {
                    continue;
                }
                out.push(Mistake {
                    start: s + to_char(m.start),
                    end: s + to_char(m.start + m.length),
                    word,
                    action: m.action.to_string(),
                    suggestions: m.suggestions.clone(),
                    line: k,
                });
            }
        }
        Ok(out)
    }

    /// The first mistake at or after the cursor; after the end, once more from the top to where it began.
    fn next_mistake(&mut self, errors: &[Mistake]) -> Option<Mistake> {
        let found = errors.iter().find(|e| e.start >= self.spell_cursor && (!self.spell_wrapped || e.start < self.spell_origin)).cloned();
        if found.is_some() || self.spell_wrapped {
            return found;
        }
        self.spell_wrapped = true;
        self.spell_cursor = 0;
        errors.iter().find(|e| e.start < self.spell_origin).cloned()
    }

    fn describe_mistake(m: &Mistake) -> String {
        if m.action == "delete" { format!("Repeated word: {}.", m.word) } else { format!("Not in the dictionary: {}.", m.word) }
    }

    fn context_of(&self, m: &Mistake) -> String {
        let text: Vec<char> = self.nb.doc.line_text(m.line).chars().collect();
        let (ls, _) = self.nb.doc.line_range(m.line);
        let start = m.start - ls;
        let from = text[..start.saturating_sub(50).min(text.len())].iter().rposition(|c| *c == ' ').unwrap_or(0);
        let to = text.iter().skip((start + m.word.chars().count() + 50).min(text.len())).position(|c| *c == ' ').map(|p| p + (start + m.word.chars().count() + 50).min(text.len()));
        let piece: String = text[from..to.unwrap_or(text.len())].iter().collect();
        format!("{}{}{}", if from > 0 { "…" } else { "" }, piece.trim(), if to.is_some() { "…" } else { "" })
    }

    fn start_spelling(&mut self) {
        // A word the cursor is in is checked too.
        let chars: Vec<char> = self.nb.doc.text.chars().collect();
        let mut o = self.caret().min(chars.len());
        while o > 0 && (chars[o - 1].is_alphabetic() || chars[o - 1] == '\'' || chars[o - 1] == '’') {
            o -= 1;
        }
        self.spell_origin = o;
        self.spell_cursor = o;
        self.spell_wrapped = false;
        self.show_next_mistake(true);
    }

    fn show_next_mistake(&mut self, first: bool) {
        let errors = match self.check_spelling() {
            Ok(e) => e,
            Err(e) => {
                self.say(format!("Spelling cannot be checked: {e}"));
                self.dialog = None;
                return;
            }
        };
        let Some(m) = self.next_mistake(&errors) else {
            self.dialog = None;
            self.focus_doc = true;
            self.set_cursor = Some((self.spell_origin, self.spell_origin));
            self.say(if first && errors.is_empty() { "No spelling mistakes found." } else { "The spelling check is complete." });
            return;
        };
        let options: Vec<String> = if m.action == "delete" { vec![String::new()] } else { m.suggestions.clone() };
        let to = options.first().cloned().unwrap_or_else(|| m.word.clone());
        let words = format!(
            "Spelling. {} In: {}. {}",
            Self::describe_mistake(&m),
            self.context_of(&m),
            if m.action == "delete" {
                format!("Suggestion: delete the second \"{}\".", m.word)
            } else if let Some(s) = m.suggestions.first() {
                format!("Suggestion: {s}.")
            } else {
                "No suggestions.".to_string()
            }
        );
        self.dialog = Some(Dialog::Spelling { m, to, selected: 0, first: true });
        self.say(words);
    }

    /// Change, change all, ignore, ignore all, add: then the next mistake.
    fn spell_action(&mut self, m: &Mistake, kind: &str, to: &str) {
        match kind {
            "change" | "changeAll" => {
                let word = if m.action == "delete" { String::new() } else { to.trim().to_string() };
                if m.action != "delete" && word.is_empty() {
                    self.say("Write the word to change to first.");
                    return;
                }
                self.begin_step();
                let replace = |doc: &mut Document, m: &Mistake, word: &str| -> usize {
                    let mut a = m.start;
                    if m.action == "delete" {
                        let chars: Vec<char> = doc.text.chars().collect();
                        while a > 0 && chars[a - 1].is_whitespace() && chars[a - 1] != '\n' {
                            a -= 1;
                        }
                    }
                    doc.delete(a, m.end);
                    a + doc.insert(a, word)
                };
                if kind == "changeAll" {
                    self.spell_cursor = m.start;
                    let all: Vec<Mistake> = self.check_spelling().unwrap_or_default().into_iter().filter(|e| e.word == m.word && e.action == m.action).collect();
                    for e in all.iter().rev() {
                        replace(&mut self.nb.doc, e, &word);
                    }
                    self.say(if all.len() == 1 { "Changed one place.".to_string() } else { format!("Changed {} places.", all.len()) });
                } else {
                    self.spell_cursor = replace(&mut self.nb.doc, m, &word);
                }
            }
            "ignore" => self.spell_cursor = m.end,
            "ignoreAll" => {
                self.spell_ignored.insert(m.word.clone());
            }
            "add" => {
                if let Err(e) = nb_core::spelling::add(&m.word) {
                    self.say(format!("Could not add the word: {e}"));
                    return;
                }
                self.spell_ignored.insert(m.word.clone());
            }
            _ => {}
        }
        self.show_next_mistake(false);
    }

    /// Alt+F7: the next misspelled word after the cursor is selected and said, without the box.
    fn next_misspelling(&mut self) {
        let (a, b) = self.selection();
        self.spell_origin = if a == b { self.caret() } else { b };
        self.spell_cursor = self.spell_origin;
        self.spell_wrapped = false;
        let errors = match self.check_spelling() {
            Ok(e) => e,
            Err(e) => {
                self.say(format!("Spelling cannot be checked: {e}"));
                return;
            }
        };
        let Some(m) = self.next_mistake(&errors) else {
            self.say(if errors.is_empty() { "No spelling mistakes found." } else { "No other spelling mistakes." });
            return;
        };
        self.set_cursor = Some((m.end, m.start));
        self.last_line = m.line;
        let tips = if m.action == "delete" {
            String::new()
        } else if m.suggestions.is_empty() {
            " No suggestions.".to_string()
        } else {
            format!(" Suggestions: {}.", m.suggestions.iter().take(3).cloned().collect::<Vec<_>>().join(", "))
        };
        self.say(format!("{}{tips} F7 opens Spelling.", Self::describe_mistake(&m)));
    }

    fn import_pdf(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).ask_open() else { return };
        self.import_pdf_path(&p);
    }

    /// Import > PDF: nb-core stores the PDF and reads its pages in the background; each page is
    /// added at the end of the document as soon as it is read (in page order), while you work on.
    /// A PDF this notebook exported holds the notebook itself: that is opened instead.
    pub fn import_pdf_path(&mut self, p: &std::path::Path) {
        if self.importing.is_some() {
            self.say("A PDF is already being converted. Wait for it to finish.");
            return;
        }
        let bytes = match std::fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                self.say(format!("Could not open the PDF: {e}"));
                return;
            }
        };
        let file = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if let Ok(Some(inside)) = nb_core::attachments::read(&bytes) {
            if self.is_empty_document() {
                match Notebook::from_json(&inside) {
                    Ok(nb) => {
                        let rev = self.nb.doc.revision + 1;
                        self.nb = nb;
                        self.nb.doc.revision = rev;
                        self.set_cursor = Some((0, 0));
                        self.say(format!("{file} was made by this notebook: its notebook is opened, exactly as written."));
                    }
                    Err(e) => self.say(format!("Could not open the notebook inside {file}: {e}")),
                }
            } else {
                self.say(format!("{file} was made by this notebook and holds it. Open it in a new, empty notebook to get it exactly as written."));
            }
            return;
        }
        let meta = match nb_core::store::add_document(&bytes, &p.to_string_lossy()) {
            Ok(m) => m,
            Err(e) => {
                self.say(format!("Could not open the PDF: {e}"));
                return;
            }
        };
        let id = meta["id"].as_str().unwrap_or("").to_string();
        let total = meta["pages"].as_u64().unwrap_or(0) as usize;
        let name = meta["name"].as_str().unwrap_or("document.pdf").to_string();
        let reader = self.reader.get_or_insert_with(nb_core::reader::Reader::new);
        if let Err(e) = reader.request(&id) {
            self.say(format!("Could not read {name}: {e}"));
            return;
        }
        self.begin_step();
        if self.is_empty_document() {
            let title = crate::re(r"(?i)\.pdf$").replace(&name, "").to_string();
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = Document::from_html(&format!("<h1>{}</h1>", crate::html::escape_text(&title)));
            self.nb.doc.revision = rev;
            self.nb.name = title;
        }
        self.say(format!(
            "Converting {name}, {total} {}. Pages are added at the end as they finish; you can keep working.",
            if total == 1 { "page" } else { "pages" }
        ));
        self.importing = Some(ImportJob { id, next: 1, total, name, polled: None });
    }

    fn is_empty_document(&self) -> bool {
        self.nb.doc.text.trim().is_empty() && self.nb.doc.atoms.is_empty()
    }

    /// Runs `make` with sinks that keep a PDF page's graphs and pictures in the notebook.
    fn with_sinks(&mut self, doc_id: &str, make: impl FnOnce(&mut crate::pdfimport::Sinks) -> String) -> String {
        self.with_sinks_and(doc_id, None, make)
    }

    /// The same; `own`: the bytes of the one picture to keep (the clipboard's), instead of a
    /// page's picture file.
    fn with_sinks_and(&mut self, doc_id: &str, own: Option<&[u8]>, make: impl FnOnce(&mut crate::pdfimport::Sinks) -> String) -> String {
        let nb = &mut self.nb;
        let mut new_graphs: Vec<(String, serde_json::Value)> = Vec::new();
        let mut new_pictures: Vec<(String, serde_json::Value)> = Vec::new();
        let taken: Vec<String> = nb.graphs.iter().map(|g| g.0.clone()).collect();
        let html = {
            let mut graph = |g: serde_json::Value| {
                let mut id = nb.new_graph_id();
                while taken.contains(&id) || new_graphs.iter().any(|x| x.0 == id) {
                    id = nb.new_graph_id();
                }
                new_graphs.push((id.clone(), g));
                id
            };
            let own_name = own.map(|_| {
                let taken: Vec<String> = nb.pictures.as_ref().and_then(|p| p.as_object()).map(|o| o.keys().cloned().collect()).unwrap_or_default();
                (1..).map(|k| format!("pasted-{k}")).find(|n| !taken.contains(n)).unwrap()
            });
            let mut picture = |file: &str| {
                if let (Some(bytes), Some(name)) = (own, own_name.as_ref()) {
                    new_pictures.push((name.clone(), picture_entry_bytes(bytes)?));
                    return Some(name.clone());
                }
                let name = format!("{}-{}", &doc_id[..12.min(doc_id.len())], file.trim_end_matches(".png"));
                let path = nb_core::store::document_dir(doc_id).ok()?.join("pages").join(file);
                let p = picture_entry(&path)?;
                new_pictures.push((name.clone(), p));
                Some(name)
            };
            make(&mut crate::pdfimport::Sinks { doc_id, graph: &mut graph, picture: &mut picture })
        };
        self.nb.graphs.extend(new_graphs);
        if !new_pictures.is_empty() {
            let all = self.nb.pictures.get_or_insert_with(|| serde_json::json!({}));
            if !all.is_object() {
                *all = serde_json::json!({});
            }
            for (k, v) in new_pictures {
                all[k] = v;
            }
        }
        html
    }

    /// Each frame while a PDF is read: the pages that are ready, added in order.
    fn poll_import(&mut self, ctx: &egui::Context) {
        self.poll_pictures(ctx);
        let Some(job) = self.importing.as_mut() else { return };
        ctx.request_repaint_after(Duration::from_millis(500));
        if job.polled.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
            return;
        }
        job.polled = Some(Instant::now());
        let (doc_id, mut next, total, name) = (job.id.clone(), job.next, job.total, job.name.clone());
        let Some(reader) = self.reader.as_ref() else { return };
        let snap = reader.snapshot(&doc_id);
        let done: Vec<usize> = snap["done"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect()).unwrap_or_default();
        let errors = snap["errors"].as_object().cloned().unwrap_or_default();
        let mut html = String::new();
        let mut added = Vec::new();
        while next <= total {
            if done.contains(&next)
                && let Some(record) = nb_core::pipeline::load_page(&doc_id, next)
            {
                html.push_str(&self.with_sinks(&doc_id, |s| crate::pdfimport::page_html_with(&record, s)));
            } else if let Some(e) = errors.get(&next.to_string()) {
                html.push_str(&crate::pdfimport::failed_page_html(next, e.as_str().unwrap_or("unknown")));
            } else {
                break;
            }
            added.push(next);
            next += 1;
        }
        if let Some(job) = self.importing.as_mut() {
            job.next = next;
        }
        let document_error = errors.get("document").map(|e| e.as_str().unwrap_or("").to_string());
        if !html.is_empty() {
            // added at the end; the caret stays where it is
            let keep = self.cursor;
            let mut all = self.nb.doc.to_html();
            all.push_str(&html);
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = Document::from_html(&all);
            self.nb.doc.revision = rev;
            self.set_cursor = Some(keep);
            // graph lines read from a page: short or rounded as the settings say
            self.refresh_graph_lines();
            if added.contains(&1) {
                self.say("Page 1 is in the document. Press F8 to go to the first review note.");
            }
        }
        if let Some(e) = document_error {
            self.say(format!("{name} could not be read: {e}"));
            self.importing = None;
            return;
        }
        // pictures of earlier pages whose descriptions came meanwhile
        self.fill_waiting_figures(&doc_id);
        if next > total {
            let notes = self.nb.doc.blocks.iter().filter(|b| b.attr("data-warning").is_some()).count();
            let waiting = self.waiting_figures(&doc_id);
            self.say(format!(
                "{name} is converted. {}{}",
                if notes > 0 { format!("{notes} review {}; F8 goes to the next one.", if notes == 1 { "note" } else { "notes" }) } else { "No review notes.".into() },
                if waiting > 0 {
                    format!(" {waiting} {} still being described; their places are marked.", if waiting == 1 { "picture is" } else { "pictures are" })
                } else {
                    String::new()
                }
            ));
            // another PDF can be imported while the pictures are described
            self.importing = None;
            if waiting > 0 {
                self.picture_waits.push(PictureWait { id: doc_id, name, idle: 0, polled: Instant::now() });
            }
        }
    }

    /// The lines of this PDF still waiting for a picture's description.
    pub fn waiting_figures(&self, doc_id: &str) -> usize {
        let prefix = format!("{doc_id}:");
        self.nb.doc.blocks.iter().filter(|b| b.attr("data-figure").is_some_and(|f| f.starts_with(&prefix))).count()
    }

    /// Whether some PDF's pictures are still being described (its pages all in).
    pub fn pictures_pending(&self) -> bool {
        !self.picture_waits.is_empty()
    }

    /// While a PDF's pictures are being described (its pages all in): every second and a half, the
    /// waiting lines whose descriptions have arrived are filled in.
    fn poll_pictures(&mut self, ctx: &egui::Context) {
        if self.picture_waits.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(1500));
        let mut k = 0;
        while k < self.picture_waits.len() {
            if self.picture_waits[k].polled.elapsed() < Duration::from_millis(1500) {
                k += 1;
                continue;
            }
            self.picture_waits[k].polled = Instant::now();
            let (id, name) = (self.picture_waits[k].id.clone(), self.picture_waits[k].name.clone());
            // (the document was replaced, or the waiting lines were deleted: nothing to fill)
            if self.waiting_figures(&id) == 0 {
                self.picture_waits.remove(k);
                continue;
            }
            let queue = self.reader.as_ref().map_or(0, |r| r.snapshot(&id)["figures_waiting"].as_u64().unwrap_or(0));
            let filled = self.fill_waiting_figures(&id);
            let waiting = self.waiting_figures(&id);
            // pictures that ran out of time: one message, "Try again" or "Keep it as it is"
            let timed = self.timed_out_new(&id);
            if !timed.is_empty() {
                if self.dialog.is_some() {
                    // (asked once the open window is closed)
                    k += 1;
                    continue;
                }
                for (page, line, _) in &timed {
                    self.timed_out_seen.insert((id.clone(), *page, *line));
                }
                self.dialog = Some(Dialog::TimedOut { id: id.clone(), name: name.clone(), items: timed, first: true });
            }
            if filled > 0 {
                self.say(if waiting > 0 {
                    format!("{filled} more {} described in {name}.", if filled == 1 { "picture" } else { "pictures" })
                } else {
                    format!("All pictures in {name} are described.")
                });
            }
            // the picture queue empty twice in a row: nothing more will arrive
            let w = &mut self.picture_waits[k];
            w.idle = if queue > 0 { 0 } else { w.idle + 1 };
            if waiting == 0 {
                self.picture_waits.remove(k);
                continue;
            }
            if w.idle >= 2 {
                self.say(format!("{waiting} {} in {name} could not be described.", if waiting == 1 { "picture" } else { "pictures" }));
                self.picture_waits.remove(k);
                continue;
            }
            k += 1;
        }
    }

    /// Help > Check for updates (`asked`), or the check at start: asks GitHub on a thread of its
    /// own (crate::update), so the window never waits for the network.
    fn start_update_check(&mut self, asked: bool, ctx: &egui::Context) {
        if self.update_check.is_some() {
            if asked {
                self.say("Already checking for a newer version.");
            }
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::update::check(env!("CARGO_PKG_VERSION")));
            ctx.request_repaint(); // the window looks for the outcome at its next frame
        });
        self.update_check = Some((asked, rx));
        if asked {
            self.say("Checking for a newer version.");
        }
    }

    /// The outcome of a check for a newer version, once it has arrived. A newer version is
    /// always told; that there is none, or that GitHub could not be asked, only when the user
    /// asked (a check at start stays quiet then, so starting the program is never noisy).
    fn poll_update(&mut self, ctx: &egui::Context) {
        let Some((asked, rx)) = &self.update_check else { return };
        let asked = *asked;
        let outcome = match rx.try_recv() {
            Ok(o) => o,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(250));
                return;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => crate::update::Outcome::Failed("The check stopped.".into()),
        };
        self.update_check = None;
        let message = |text: String| Dialog::Message { title: "Check for updates".into(), text, first: true };
        match outcome {
            crate::update::Outcome::Newer(r) if self.dialog.is_none() || asked => {
                self.dialog = Some(Dialog::Update { version: r.version, page: r.page, first: true });
            }
            crate::update::Outcome::Newer(_) => {} // a dialog is open at start: not now
            crate::update::Outcome::Newest if asked => {
                self.dialog = Some(message(format!("You have the newest version, {}.", env!("CARGO_PKG_VERSION"))));
            }
            crate::update::Outcome::Failed(why) if asked => {
                self.dialog = Some(message(format!("Could not check for a newer version. {why}")));
            }
            _ => {}
        }
    }

    /// What the newer-version box says.
    fn update_words(version: &str) -> String {
        format!(
            "Math Notebook {version} is available. You have {}. Open its download page in your browser? To update, download the zip, extract it into a new folder, and copy your data folder into it if you made one.",
            env!("CARGO_PKG_VERSION")
        )
    }

    /// Opens a web page in the user's browser.
    fn open_web_page(url: &str) {
        crate::outside::shell("open", url, true);
    }

    /// For tests: the words of the open message box or newer-version box.
    pub fn dialog_words(&self) -> Option<String> {
        match &self.dialog {
            Some(Dialog::Message { text, .. }) => Some(text.clone()),
            Some(Dialog::Update { version, .. }) => Some(Self::update_words(version)),
            _ => None,
        }
    }

    /// For tests: graph mode, when it is open.
    pub fn graph_mode(&self) -> Option<&GraphMode> {
        self.graph.as_ref()
    }

    /// For tests: the graph menu's items (Ctrl+Enter), when it is open.
    pub fn graph_menu_words(&self) -> Option<Vec<String>> {
        match &self.dialog {
            Some(Dialog::GraphMenu { items, .. }) => Some(items.iter().map(|(w, _)| w.clone()).collect()),
            _ => None,
        }
    }

    /// For tests: a check for a newer version is on its way.
    pub fn update_checking(&self) -> bool {
        self.update_check.is_some()
    }

    /// The message about pictures that ran out of time, for any PDF with such a line in the
    /// document (also when none of its pictures is still waiting). Once for each picture.
    fn ask_timed_out(&mut self) {
        if self.dialog.is_some() || self.reader.is_none() {
            return;
        }
        // (twice a second is soon enough; it asks the reader about every PDF in the document)
        if self.timed_out_asked.is_some_and(|t| t.elapsed() < Duration::from_millis(500)) {
            return;
        }
        self.timed_out_asked = Some(Instant::now());
        let mut ids: Vec<String> = self.nb.doc.blocks.iter().filter_map(|b| b.attr("data-timed-out")).filter_map(|k| k.rsplitn(3, ':').nth(2).map(str::to_string)).collect();
        ids.dedup();
        for id in ids {
            let timed = self.timed_out_new(&id);
            if timed.is_empty() {
                continue;
            }
            for (page, line, _) in &timed {
                self.timed_out_seen.insert((id.clone(), *page, *line));
            }
            let name = nb_core::store::load_meta(&id).ok().and_then(|m| m["name"].as_str().map(str::to_string)).unwrap_or_else(|| "the PDF".into());
            let name = name.trim_end_matches(".pdf").to_string();
            self.dialog = Some(Dialog::TimedOut { id, name, items: timed, first: true });
            return;
        }
    }

    /// This PDF's pictures that ran out of time and have not been asked about yet, once their
    /// lines are in the document: (page, line, picture file name).
    fn timed_out_new(&self, id: &str) -> Vec<(u64, i64, String)> {
        let Some(reader) = self.reader.as_ref() else { return vec![] };
        let list = reader.snapshot(id)["pictures_timed_out"].as_array().cloned().unwrap_or_default();
        list.iter()
            .filter_map(|t| Some((t["page"].as_u64()?, t["line"].as_i64()?, t["picture"].as_str().unwrap_or("").to_string())))
            .filter(|(page, line, _)| !self.timed_out_seen.contains(&(id.to_string(), *page, *line)))
            .filter(|(page, line, _)| self.nb.doc.blocks.iter().any(|b| b.attr("data-timed-out") == Some(format!("{id}:{page}:{line}").as_str())))
            .collect()
    }

    /// The message's words: "In H8B, page 3, picture 2 could not be read in time."
    pub fn timed_out_words(name: &str, items: &[(u64, i64, String)]) -> String {
        let one = |(page, _, picture): &(u64, i64, String)| {
            // "figure-<page>-<k>.png": k is the picture's number on its page
            let k = picture.trim_end_matches(".png").rsplit('-').next().and_then(|k| k.parse::<u64>().ok());
            match k {
                Some(k) => format!("page {page}, picture {k}"),
                None => format!("a picture on page {page}"),
            }
        };
        let places: Vec<String> = items.iter().map(one).collect();
        if places.len() == 1 {
            format!("In {name}, {} could not be read in time. Try again, with more time, or keep it as it is?", places[0])
        } else {
            format!("In {name}, {} pictures could not be read in time: {}. Try again, with more time, or keep them as they are?", places.len(), places.join("; "))
        }
    }

    /// Try again: each picture waits for the picture reader again, with nb-core's longer limit,
    /// and its line becomes a waiting line again, filled in when the picture is read.
    fn retry_timed_out(&mut self, id: &str, name: &str, items: &[(u64, i64, String)]) {
        let mut again = 0;
        for (page, line, _) in items {
            let ok = self.reader.as_ref().is_some_and(|r| r.retry_picture(id, *page as usize, *line, None).unwrap_or(false));
            if !ok {
                continue;
            }
            let key = format!("{id}:{page}:{line}");
            let mut html = self.nb.doc.to_html();
            let tag = format!(r#" data-timed-out="{key}""#);
            if let Some(pos) = html.find(&tag) {
                let open = html[..pos].rfind("<p").unwrap_or(pos);
                let close = pos + html[pos..].find("</p>").map_or(0, |e| e + 4);
                html.replace_range(open..close, &format!(r#"<p class="figure-line waiting" data-figure="{key}">A picture on page {page}: it is being read again; this line will be replaced.</p>"#));
                let rev = self.nb.doc.revision + 1;
                let keep = self.cursor;
                self.nb.doc = Document::from_html(&html);
                self.nb.doc.revision = rev;
                let n = self.nb.doc.text.chars().count();
                self.set_cursor = Some((keep.0.min(n), keep.1.min(n)));
            }
            // (asked again if it runs out of time again)
            self.timed_out_seen.remove(&(id.to_string(), *page, *line));
            again += 1;
        }
        if again > 0 && !self.picture_waits.iter().any(|w| w.id == id) {
            self.picture_waits.push(PictureWait { id: id.to_string(), name: name.to_string(), idle: 0, polled: Instant::now() });
        }
        self.say(if again == 1 { "Reading the picture again.".to_string() } else { format!("Reading {again} pictures again.") });
    }

    /// Each waiting picture of this PDF whose description has arrived takes its waiting line's
    /// place. If you typed into the waiting line, your words are
    /// kept and the description goes right after them. Returns how many were filled.
    fn fill_waiting_figures(&mut self, doc_id: &str) -> usize {
        let prefix = format!("{doc_id}:");
        let mut records: std::collections::HashMap<u64, Option<serde_json::Value>> = std::collections::HashMap::new();
        let mut filled = 0;
        let mut line = 0;
        while line < self.nb.doc.blocks.len() {
            let block = &self.nb.doc.blocks[line];
            let Some(key) = block.attr("data-figure").filter(|f| f.starts_with(&prefix)).map(str::to_string) else {
                line += 1;
                continue;
            };
            if block.tag != "p" || !block.lists.is_empty() {
                line += 1;
                continue;
            }
            let mut parts = key.rsplitn(3, ':');
            let (Some(Ok(fig_line)), Some(Ok(page))) = (parts.next().map(str::parse::<i64>), parts.next().map(str::parse::<u64>)) else {
                line += 1;
                continue;
            };
            let record = records.entry(page).or_insert_with(|| nb_core::pipeline::load_page(doc_id, page as usize));
            let figure = record
                .as_ref()
                .and_then(|r| r["figures"].as_array())
                .and_then(|a| a.iter().find(|f| f["line"].as_i64() == Some(fig_line)))
                .filter(|f| f["pending"].as_bool() != Some(true))
                .cloned();
            let Some(figure) = figure else {
                line += 1;
                continue;
            };
            let html = self.with_sinks(doc_id, |s| crate::pdfimport::figure_html(&figure, s));
            // a picture that ran out of time: its line is marked, so that Try again can find it
            let html = if figure["timed_out"].as_bool() == Some(true) && !html.contains("data-timed-out") { html.replacen("<p", &format!(r#"<p data-timed-out="{key}""#), 1) } else { html };
            // the waiting line's own words (today's, or an older document's) are replaced
            let text = self.nb.doc.line_text(line);
            let replace = text.contains("this line will be replaced") || text.contains("its description is on the way");
            // mark the line, find it in the HTML, and put the description in its place (or after it)
            let starts = self.nb.doc.line_starts();
            let (at, end) = (starts[line], starts.get(line + 1).map_or(self.nb.doc.text.chars().count(), |e| e - 1));
            let before = self.nb.doc.text.chars().count();
            let mark = format!("fill-{filled}-{line}");
            let b = &mut self.nb.doc.blocks[line];
            b.attrs.retain(|(k, _)| k != "data-figure");
            b.remove_class("waiting");
            b.attrs.push(("data-fill".into(), mark.clone()));
            let mut all = self.nb.doc.to_html();
            let tag = format!(r#" data-fill="{mark}""#);
            let Some(pos) = all.find(&tag) else {
                line += 1;
                continue;
            };
            let open = all[..pos].rfind("<p").unwrap_or(pos);
            let close = pos + all[pos..].find("</p>").map_or(0, |e| e + 4);
            if replace {
                all.replace_range(open..close, &html);
            } else {
                all.insert_str(close, &html);
                all.replace_range(pos..pos + tag.len(), "");
            }
            let rev = self.nb.doc.revision + 1;
            self.nb.doc = Document::from_html(&all);
            self.nb.doc.revision = rev;
            // the caret stays on the same words: moved by what changed before it
            let grown = self.nb.doc.text.chars().count() as isize - before as isize;
            let shift = |c: usize| {
                if c > end || (!replace && c == end) {
                    (c as isize + grown).max(0) as usize
                } else if replace && c >= at {
                    at
                } else {
                    c
                }
            };
            let keep = self.set_cursor.unwrap_or(self.cursor);
            self.set_cursor = Some((shift(keep.0), shift(keep.1)));
            filled += 1;
            line += 1;
        }
        if filled > 0 {
            self.refresh_graph_lines();
        }
        filled
    }

    /// The document for a Word or PDF file: a graph description shortened with F4 is whole there.
    fn doc_to_export(&self, nb: &Notebook) -> Document {
        let mut doc = nb.doc.clone();
        for line in 0..doc.blocks.len() {
            let b = &doc.blocks[line];
            if b.attr("data-short") != Some("true") {
                continue;
            }
            let Some((_, g)) = b.attr("data-graph-id").and_then(|id| nb.graphs.iter().find(|(k, _)| k == id)) else { continue };
            let text = crate::doc::graph_line_text(&graph_prefix(&doc.line_text(line)), &self.graph_words(g));
            doc.set_locked_line(line, &text);
        }
        doc
    }

    fn export_docx(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("Word document", &["docx"]).set_file_name(format!("{}.docx", self.nb.name)).ask_save() else {
            return;
        };
        let (bytes, problems) = crate::docx::make_docx(&self.doc_to_export(&self.nb), &self.nb.graphs, &self.nb.name);
        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match std::fs::write(&p, bytes) {
            Ok(()) if problems.is_empty() => self.say(format!("Saved {name} as a Word document. Every equation is a Word equation.")),
            Ok(()) => self.say(format!(
                "Saved {name} as a Word document, but {} could not be made into Word equations and are written as LaTeX text: {}",
                if problems.len() == 1 { "1 equation".to_string() } else { format!("{} equations", problems.len()) },
                problems.join("; ")
            )),
            Err(e) => self.say(format!("Could not save: {e}")),
        }
    }

    /// The PDF of the notebook (or of its student copy): tagged, with headings as bookmarks, each
    /// equation's words as its alternative text, and the notebook attached inside.
    pub fn pdf_bytes(&self, student: bool) -> Result<(Vec<u8>, String), String> {
        // (in the student preview, the PDF and the print are what is on the screen, as Word and
        // the web page are: never the teacher's document with its answers)
        let nb = if student { crate::teacher::student_copy(self.preview.as_ref().unwrap_or(&self.nb)) } else { self.nb.clone() };
        let words = |latex: &str, display: bool| self.equation_words(latex, display).trim_start_matches("Equation: ").to_string();
        // Only the student copy goes inside a student's PDF: the answers are never in it.
        let bytes = crate::pdfexport::make_pdf(&self.doc_to_export(&nb), &nb.graphs, &nb.name, &words, Some(&nb.to_json()))?;
        Ok((bytes, nb.name.clone()))
    }

    fn export_pdf(&mut self, student: bool) {
        let name = if student { format!("{} (student copy)", self.nb.name) } else { self.nb.name.clone() };
        let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{name}.pdf")).ask_save() else { return };
        match self.pdf_bytes(student).and_then(|(b, _)| std::fs::write(&p, b).map_err(|e| e.to_string())) {
            Ok(()) => self.say(format!(
                "Saved {} as a PDF. Headings are its bookmarks and every equation is read in words; the notebook is inside it, so opening it in Math Notebook gives back the notebook.",
                p.file_name().unwrap_or_default().to_string_lossy()
            )),
            Err(e) => self.say(format!("Could not save the PDF: {e}")),
        }
    }

    /// Print: the same PDF, handed to Windows' print command for PDF files.
    fn print(&mut self) {
        let (bytes, name) = match self.pdf_bytes(false) {
            Ok(x) => x,
            Err(e) => {
                self.say(format!("Could not print: {e}"));
                return;
            }
        };
        let file = std::env::temp_dir().join(format!("{}.pdf", name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], " ")));
        if let Err(e) = std::fs::write(&file, bytes) {
            self.say(format!("Could not print: {e}"));
            return;
        }
        let file = file.to_string_lossy();
        if crate::outside::shell("print", &file, false) {
            self.say("Sent to the printer through Windows' PDF program.");
        } else {
            // no program prints PDFs by itself here: open it to print from there
            crate::outside::shell("open", &file, true);
            self.say("Opened the PDF in your PDF program: print it from there with Control+P.");
        }
    }

    fn export_html(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("Web page", &["html"]).set_file_name(format!("{}.html", self.nb.name)).ask_save() else {
            return;
        };
        let page = crate::export::web_page(&self.nb);
        match std::fs::write(&p, page) {
            Ok(()) => self.say(format!("Saved the web page {}.", p.file_name().unwrap_or_default().to_string_lossy())),
            Err(e) => self.say(format!("Could not save: {e}")),
        }
    }

    fn graph_key(&mut self, k: GKey) {
        if k == GKey::Question {
            let words = self.graph_question();
            self.say(words);
            return;
        }
        let Some(g) = self.graph.as_mut() else { return };
        let out = g.key(k, &mut self.engine);
        self.graph_outs(out);
    }

    // ---------- the document for UI Automation (accessible-doc) ----------

    /// The accessible document is there while the setting is on (and there is a window).
    #[cfg(windows)]
    fn keep_uia_document(&mut self, ctx: &egui::Context) {
        // (MATH_NOTEBOOK_UIA_DOCUMENT=1 turns it on too, whatever the setting says; for tests)
        let by_env = std::env::var("MATH_NOTEBOOK_UIA_DOCUMENT").as_deref() == Ok("1");
        let wanted = (by_env || setting_bool(&self.settings, "uia_document", true)) && self.hwnd.is_some();
        if wanted && self.uia.is_none() {
            self.uia = crate::uiadoc::UiaDoc::create(self.hwnd.unwrap(), ctx.clone());
            self.uia_built = (u64::MAX, false, None);
        } else if !wanted && self.uia.is_some() {
            self.uia = None; // the child window goes; the focus goes back to the main window
        }
        if let Some(u) = &self.uia {
            // dialogs and graph mode are AccessKit's
            if self.dialog.is_some() || self.graph.is_some() {
                u.want_focus(false);
            }
            let p = u.take_pending();
            if let Some(r) = p.select {
                self.set_cursor = Some((r.start, r.end));
            }
            if p.focus {
                self.focus_doc = true;
            }
        }
    }

    /// After the document was laid out: where its text is, its content, and the focus.
    #[cfg(windows)]
    /// Where Ctrl+Right (`dir` 1) or Ctrl+Left (-1) goes from `from`, by the accessible
    /// document's word rule: a run of letters and digits, or one other mark, or one equation,
    /// each with the spaces after it.
    fn doc_word_step(&self, from: usize, dir: i32) -> usize {
        let objects = self
            .nb
            .doc
            .equations()
            .map(|(_, a)| accessible_doc::Object { range: a.start..a.end(), kind: accessible_doc::ObjectKind::Other { control_type: 0 }, name: String::new() })
            .collect();
        let content = accessible_doc::Content { text: self.nb.doc.text.clone(), objects, ..Default::default() };
        let text = accessible_doc::text::Text::new(&content, None);
        let from = from.min(text.len());
        if dir > 0 { text.next_boundary(from, accessible_doc::Unit::Word) } else { text.prev_boundary(from, accessible_doc::Unit::Word) }
    }

    fn sync_uia_document(&mut self, galley: Arc<egui::Galley>, pos: egui::Pos2, area: egui::Rect, ppp: f32, focused: bool) {
        if self.uia.is_none() {
            return;
        }
        let rev = self.nb.doc.revision;
        let (built, missing, at) = self.uia_built;
        let retry = missing && at.is_none_or(|t| t.elapsed() > Duration::from_millis(500));
        let (a, b) = self.cursor;
        let selection = a.min(b)..a.max(b);
        let mut content = None;
        if rev != built || retry {
            let use_mathcat = self.settings.get("equation_speech").and_then(|v| v.as_str()) != Some("typed");
            let mut missing = false;
            let eqs: Vec<(usize, usize, String, bool)> = self
                .nb
                .doc
                .equations()
                .filter_map(|(_, x)| match &x.kind {
                    AtomKind::Equation { latex, display, .. } => Some((x.start, x.end(), latex.clone(), *display)),
                    _ => None,
                })
                .collect();
            let mut named = Vec::new();
            for (s0, e0, latex, display) in eqs {
                let words = if use_mathcat {
                    match self.speech.cached(&latex, display) {
                        Some(Some(w)) => Some(w),
                        Some(None) => None,
                        None => {
                            missing = true;
                            None
                        }
                    }
                } else {
                    None
                };
                named.push((s0, e0, latex.clone(), display, words.unwrap_or_else(|| latex_to_plain(&latex))));
            }
            let headings: Vec<accessible_doc::Heading> = self
                .nb
                .doc
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(i, bl)| {
                    let t = bl.tag.as_bytes();
                    (t.len() == 2 && t[0] == b'h' && t[1].is_ascii_digit()).then(|| crate::uiadoc::heading(i, t[1] - b'0'))
                })
                .collect();
            let u = self.uia.as_mut().unwrap();
            let objects = named.into_iter().map(|(s0, e0, latex, display, name)| crate::uiadoc::object(s0..e0, u.mathml(&latex, display), name)).collect();
            // the tables: each row's cells (split by tabs), rows of one table together. NVDA then
            // says "table with 3 rows and 2 columns" and "row 2, column 1" itself, as in Word.
            let mut tables: Vec<(u32, Vec<Vec<std::ops::Range<usize>>>)> = Vec::new();
            for (line, b) in self.nb.doc.blocks.iter().enumerate() {
                let Some(row) = &b.row else { continue };
                let cells = self.nb.doc.cell_bounds(line).into_iter().map(|(a, b)| a..b).collect();
                match tables.last_mut() {
                    Some((id, rows)) if *id == row.table_id => rows.push(cells),
                    _ => tables.push((row.table_id, vec![cells])),
                }
            }
            let tables = tables.into_iter().map(|(_, rows)| accessible_doc::Table { rows }).collect();
            content = Some(accessible_doc::Content { text: self.nb.doc.text.clone(), objects, headings, selection: selection.clone(), tables, ..Default::default() });
            self.uia_built = (rev, missing, Some(Instant::now()));
        }
        // a graph's description is one line for screen readers, however it wraps on the screen
        let graph_lines = (0..self.nb.doc.blocks.len())
            .filter(|&l| self.nb.doc.blocks[l].attr("data-graph-id").is_some())
            .map(|l| self.nb.doc.line_range(l))
            .map(|(s, e)| s..e)
            .collect();
        let u = self.uia.as_mut().unwrap();
        u.set_geometry(galley, pos, area, ppp, graph_lines);
        match content {
            Some(c) => {
                u.sync(c);
                // empty answer lines named for screen readers (accessible-doc's labels)
                let labels: Vec<(String, accessible_doc::Label)> = (0..self.nb.doc.blocks.len())
                    .filter_map(|line| {
                        let words = self.answer_placeholder(line)?;
                        let (s, _) = self.nb.doc.line_range(line);
                        Some((format!("answer-{line}"), accessible_doc::Label { range: s..s, name: words, description: String::new() }))
                    })
                    .collect();
                self.uia.as_mut().unwrap().sync_labels(labels);
            }
            None => u.sync_selection(selection),
        }
        let u = self.uia.as_mut().unwrap();
        u.want_focus(focused && self.dialog.is_none() && self.graph.is_none());
    }

    /// The accessible document is in use (then the status line does not also say equations).
    fn uia_active(&self) -> bool {
        #[cfg(windows)]
        {
            self.uia.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    // ---------- Help > User guide, and the sound guide ----------

    /// The guide (README.md) or the changelog, at a heading (its id) or at the top.
    pub fn open_guide(&mut self, file: &str, hash: Option<&str>) {
        let lines = crate::guide::page(file);
        let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
        let at = hash.and_then(|h| lines.iter().position(|l| l.heading.as_ref().is_some_and(|(_, id)| id == h))).unwrap_or(0);
        let title = lines.iter().find(|l| l.heading.as_ref().is_some_and(|h| h.0 == 1)).map(|l| l.text.clone()).unwrap_or_else(|| "User guide".into());
        let here = lines.get(at).map(|l| Self::guide_line_words(l)).unwrap_or_default();
        self.say(format!(
            "{title}. H and Shift+H go from heading to heading, Enter on a line with a link follows it, Escape closes. {here}"
        ));
        self.dialog = Some(Dialog::Guide { file: file.into(), lines, text, jump: Some(at), first: true });
    }

    fn guide_line_words(l: &crate::guide::Line) -> String {
        match &l.heading {
            Some((level, _)) => format!("Heading level {level}, {}", l.text),
            None if l.links.is_empty() => l.text.clone(),
            None => format!("{} (link: Enter follows it)", l.text),
        }
    }

    /// A link in the guide: a heading here, the changelog or the guide, or a web page.
    fn follow_guide_link(&mut self, file: &str, href: &str) -> Option<usize> {
        if href.to_lowercase().starts_with("https://") {
            crate::outside::shell("open", href, true);
            self.say(format!("Opened {href} in your web browser."));
            return None;
        }
        let (target, hash) = match href.split_once('#') {
            Some((f, h)) => (f, Some(h)),
            None => (href, None),
        };
        let name = target.rsplit('/').next().unwrap_or("");
        if target.is_empty() {
            return hash.map(String::from).and_then(|h| match &self.dialog {
                Some(Dialog::Guide { lines, .. }) => lines.iter().position(|l| l.heading.as_ref().is_some_and(|(_, id)| *id == h)),
                _ => None,
            });
        }
        if ["README.md", "CHANGELOG.md"].contains(&name) {
            let _ = file;
            self.open_guide(name, hash);
        }
        None
    }

    fn open_sound_guide(&mut self) {
        self.say("Sound guide. The lessons teach the sounds one at a time; then every sound of graph mode, each with a Play button; then Test yourself plays mystery sounds. Escape closes.");
        self.dialog = Some(Dialog::SoundGuide { lesson: 0, lesson_on: false, answer: None, heard: None, played: false, result: String::new(), quiz: None, quiz_result: String::new(), first: true });
    }

    /// Plays a sound guide script (on the guide's own window of minus 4 to 4 and minus 6 to 6).
    fn play_script(&mut self, script: crate::soundguide::Script) {
        let saved = match self.guide_sound.take() {
            Some((_, _, _, saved)) => saved,
            None => (self.engine.x_range, self.engine.y_range),
        };
        self.engine.stop();
        let (x, y) = crate::soundguide::WINDOW;
        self.engine.set_window(x, y);
        self.guide_sound = Some((Instant::now(), script, 0, saved));
    }

    /// Each frame: the script's events whose time has come.
    fn tick_guide_sound(&mut self, ctx: &egui::Context) {
        let Some((start, script, next, saved)) = self.guide_sound.as_mut() else { return };
        let ms = start.elapsed().as_millis() as u64;
        while *next < script.len() && script[*next].0 <= ms {
            crate::soundguide::play(&script[*next].1, &mut self.engine, 0.35);
            *next += 1;
        }
        if *next >= script.len() {
            let (x, y) = *saved;
            self.engine.x_range = x;
            self.engine.y_range = y;
            self.guide_sound = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(15));
        }
    }

    /// What graph mode asked for: words said, the document changed, a menu or a question.
    fn graph_outs(&mut self, out: Vec<Out>) {
        for o in out {
            match o {
                Out::Say(s) => self.say(s),
                Out::Close => {
                    self.graph = None;
                    self.focus_doc = true;
                    // Shown, not said: NVDA reads the document's line whole on its own, and saying
                    // this too would cut the graph line's words in two.
                    self.status = "Back to the document.".into();
                }
                Out::Write { words, latex } => self.write_under_graph(&words, &latex),
                Out::Menu { title, items } => {
                    self.say(title.clone());
                    self.dialog = Some(Dialog::GraphMenu { title, items, selected: 0, first: true, parents: vec![] });
                }
                Out::Ask { title, prompt, default } => {
                    self.say(format!("{title}. {prompt}"));
                    self.dialog = Some(Dialog::Ask { title, prompt, text: default, first: true, error: String::new() });
                }
                Out::Changed => self.graph_changed(),
            }
        }
    }

    /// A graph drawn on (or its equations or size changed): the notebook keeps it, and its line
    /// in the document says the new words.
    fn graph_changed(&mut self) {
        let Some(g) = self.graph.as_ref() else { return };
        let (id, rec) = (g.graph_id.clone(), g.record.clone());
        self.nb.set_graph(&id, &rec);
        if let Some(line) = self.nb.doc.blocks.iter().position(|b| b.attr("data-graph-id") == Some(id.as_str())) {
            self.write_graph_line(line);
        }
        self.nb.doc.revision += 1;
    }

    /// Insert > Graph to draw on (Ctrl+Shift+G): an empty graph, minus 5 to 5 both ways, on a
    /// line of its own here. It opens ready to draw on.
    fn draw_graph(&mut self) {
        if self.nb.doc.read_only {
            self.say(crate::doc::READ_ONLY);
            return;
        }
        let rec: graph::GraphRecord = serde_json::from_value(serde_json::json!({
            "summary": "Empty graph, ready to draw on. Shown for x from minus 5 to 5 and y from minus 5 to 5.",
            "span": {"x": [-5, 5], "y": [-5, 5]}, "drawings": [], "functions": [], "points": []
        }))
        .unwrap();
        let id = self.nb.new_graph_id();
        self.nb.set_graph(&id, &rec);
        self.begin_step();
        let line = self.caret_line();
        let text = crate::doc::graph_line_text("Graph", &rec.summary);
        // A blank line (not the first) becomes the graph line; otherwise it goes after this one.
        let target = if line > 0 && self.is_blank_line(line) {
            let (ls, le) = self.nb.doc.line_range(line);
            self.nb.doc.delete(ls, le);
            line
        } else {
            let (_, le) = self.nb.doc.line_range(line);
            self.nb.doc.insert(le, "\n");
            line + 1
        };
        let mut block = Block::paragraph();
        block.attrs = vec![("class".into(), "graph-line".into()), ("data-graph-id".into(), id.clone())];
        self.nb.doc.blocks[target] = block;
        let (start, _) = self.nb.doc.line_range(target);
        self.nb.doc.insert(start, &text);
        let n = text.chars().count();
        self.nb.doc.atoms.push(crate::doc::Atom { start, len: n, kind: AtomKind::Locked });
        self.nb.doc.atoms.sort_by_key(|a| a.start);
        self.nb.doc.unmark_graphs();
        self.set_cursor = Some((start, start));
        self.explore(&id);
        self.graph_key(GKey::Draw);
    }

    /// Math > Graph > Draw on the graph: Ctrl+D in graph mode; on a graph line it opens it first.
    fn edit_graph(&mut self) {
        if self.graph.is_none() {
            let Some(id) = self.graph_line_at(self.caret_line()) else {
                self.say("Move to a graph line first, or press Ctrl+Shift+G for a new graph to draw on.");
                return;
            };
            self.explore(&id);
            if self.graph.is_none() {
                return;
            }
        }
        if !self.graph.as_ref().unwrap().editing() {
            self.graph_key(GKey::Draw);
        }
    }

    /// E in graph mode: the line's words and its equation, on a new line under the graph line
    /// (under the last one written there, so they stay in order).
    pub fn write_under_graph(&mut self, words: &str, latex: &str) {
        let Some(g) = self.graph.as_ref() else { return };
        let id = g.graph_id.clone();
        let Some(graph_line) = self.nb.doc.blocks.iter().position(|b| b.attr("data-graph-id") == Some(id.as_str())) else {
            self.say("Could not write it in the document: the graph line is gone.");
            return;
        };
        self.begin_step();
        let written = *self.written_under.get(&id).unwrap_or(&0);
        let after = (graph_line + written).min(self.nb.doc.blocks.len() - 1);
        let (_, le) = self.nb.doc.line_range(after);
        self.nb.doc.insert(le, "\n");
        self.nb.doc.blocks[after + 1] = Block::paragraph();
        let start = le + 1;
        let n = self.nb.doc.insert(start, words);
        self.nb.doc.insert_equation(start + n, start + n, latex, false);
        self.written_under.insert(id, written + 1);
    }

    // ---------- keys ----------

    /// Keys of the menus are taken out of the input before the edit field sees them.
    fn take_shortcuts(&mut self, ctx: &egui::Context) -> Vec<Cmd> {
        let shortcuts = &self.shortcuts;
        let mut found = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                    for (s, cmd) in shortcuts {
                        if s.key == *key && s.ctrl == modifiers.ctrl && s.shift == modifiers.shift && s.alt == modifiers.alt {
                            // Select all stays the edit field's own.
                            if matches!(cmd, Cmd::SelectAll) {
                                return true;
                            }
                            found.push(*cmd);
                            return false;
                        }
                    }
                    // Ctrl+Shift+Z: redo, as well as Ctrl+Y (as in Word; the guide names both)
                    if *key == Key::Z && modifiers.ctrl && modifiers.shift && !modifiers.alt {
                        found.push(Cmd::Redo);
                        return false;
                    }
                    // Shift+Enter: copy the equation above down (as F11)
                    if *key == Key::Enter && modifiers.shift && !modifiers.ctrl && !modifiers.alt {
                        found.push(Cmd::CopyEquationDown);
                        return false;
                    }
                }
                true
            });
            i.events.retain(|e| !matches!(e, egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)));
            // Alt+= also arrives as the text "="; Ctrl+Alt+digit as a digit
            if found.iter().any(|c| matches!(c, Cmd::InsertEquation | Cmd::Heading1 | Cmd::Heading2 | Cmd::Heading3 | Cmd::NormalText | Cmd::NumberedList)) {
                i.events.retain(|e| !matches!(e, egui::Event::Text(_)));
            }
        });
        found
    }

    /// Enter and Down where the line asks for more than a new line:
    /// - Enter on a graph line opens graph mode (the line says "Press Enter to explore it by
    ///   sound"; a graph line is never split by Enter);
    /// - Down on a graph line that is the last line makes a new line after it (as after a table
    ///   in Word), so the caret is never stuck at a graph;
    /// - Enter on an empty list item ends the list there, as in Word.
    /// Everywhere else Enter is a new line, also beside an equation (Ctrl+E edits one).
    fn take_line_keys(&mut self, ctx: &egui::Context) -> Vec<Cmd> {
        self.take_graph_line_keys(ctx);
        let (a, b) = self.selection();
        if a != b {
            return vec![];
        }
        let line = self.caret_line();
        let on_graph = self.graph_line_at(line).is_some();
        let last = line + 1 == self.nb.doc.blocks.len();
        let empty_item = self.nb.doc.blocks.get(line).and_then(|bl| bl.lists.last().map(|l| l.ordered))
            .filter(|_| self.nb.doc.line_text(line).trim().is_empty() && self.line_equations(line).is_empty());
        // (with Shift these keys select: egui's consume_key would take them too)
        let shift = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, modifiers, .. } if modifiers.shift)));
        let take = |key: Key| !shift && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        if on_graph && take(Key::Enter) {
            return vec![Cmd::ExploreGraph];
        }
        if on_graph && last && !self.nb.doc.read_only && take(Key::ArrowDown) {
            self.begin_step();
            let (_, end) = self.nb.doc.line_range(line);
            if self.nb.doc.insert(end, "
") == 1 {
                self.set_cursor = Some((end + 1, end + 1));
                self.say("New line after the graph.");
            }
            return vec![];
        }
        if let Some(ordered) = empty_item
            && !self.nb.doc.read_only
            && take(Key::Enter)
        {
            self.begin_step();
            self.nb.doc.toggle_list(line, ordered);
            self.say("List ended.");
        }
        vec![]
    }

    /// A graph's line is one line to the arrow keys, as it is to NVDA, however many lines it takes
    /// on the screen: Up and Down go past it whole, Home and End to its two ends. With Shift they
    /// select. (Down on a graph that ends the document makes a line after it: take_line_keys.)
    fn take_graph_line_keys(&mut self, ctx: &egui::Context) {
        let Some(galley) = self.doc_galley.clone() else { return };
        let (caret, anchor) = self.cursor;
        let doc = &self.nb.doc;
        let line = self.caret_line();
        let last = line + 1 >= doc.blocks.len();
        let (start, end) = doc.line_range(line);
        let on_graph = self.graph_line_at(line).is_some();
        let under_graph = line > 0 && self.graph_line_at(line - 1).is_some();
        if !on_graph && !under_graph {
            return;
        }
        let row = |at: usize| galley.layout_from_cursor(CCursor::new(at)).row;
        let first_row = row(caret) == row(start);
        let target = |key: Key, shift: bool| match key {
            Key::ArrowDown if on_graph && !last => Some(end + 1),
            Key::ArrowDown if on_graph && shift => Some(end),
            Key::ArrowUp if line > 0 && (on_graph || first_row) => {
                let (s, e) = doc.line_range(line - 1);
                // into a graph: its start; into ordinary text: the start of its last line there
                let on_last = if under_graph { s } else { (s..=e).find(|&k| row(k) == row(e)).unwrap_or(s) };
                Some(on_last)
            }
            Key::ArrowUp if on_graph => Some(start),
            Key::Home if on_graph => Some(start),
            Key::End if on_graph => Some(end),
            _ => None,
        };
        let mut found = None;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } if found.is_none() && !modifiers.ctrl && !modifiers.alt && !modifiers.command => {
                    found = target(*key, modifiers.shift).map(|to| (to, if modifiers.shift { anchor } else { to }));
                    found.is_none()
                }
                _ => true,
            });
        });
        if found.is_some() {
            self.set_cursor = found;
        }
    }

    fn take_graph_keys(&mut self, ctx: &egui::Context) -> Vec<(GKey, bool)> {
        let mut keys = Vec::new();
        let editing = self.graph.as_ref().is_some_and(|g| g.editing());
        ctx.input_mut(|i| {
            for e in &i.events {
                if let egui::Event::Key { key, pressed: true, modifiers, repeat, .. } = e {
                    if *key == Key::Enter && modifiers.ctrl && !modifiers.alt {
                        keys.push((GKey::Menu, false));
                        continue;
                    }
                    // Ctrl+D draws; while drawing, Ctrl+Z and Ctrl+Y undo and redo the drawing
                    if modifiers.ctrl && !modifiers.alt {
                        match key {
                            Key::D if !repeat && !modifiers.shift => keys.push((GKey::Draw, false)),
                            Key::Z if editing => keys.push((if modifiers.shift { GKey::Redo } else { GKey::Undo }, *repeat)),
                            Key::Y if editing => keys.push((GKey::Redo, *repeat)),
                            _ => {}
                        }
                    }
                    if modifiers.ctrl || modifiers.alt {
                        continue;
                    }
                    let s = modifiers.shift;
                    let k = match key {
                        Key::J => Some(GKey::J),
                        Key::K => Some(GKey::K),
                        Key::ArrowLeft => Some(GKey::Left),
                        Key::ArrowRight => Some(GKey::Right),
                        Key::ArrowUp => Some(GKey::Up),
                        Key::ArrowDown => Some(GKey::Down),
                        Key::Space if !repeat => Some(GKey::Space),
                        Key::Tab => Some(if s { GKey::ShiftTab } else { GKey::Tab }),
                        Key::Period => Some(GKey::Period),
                        Key::Comma => Some(GKey::Comma),
                        Key::V => Some(GKey::V),
                        Key::Enter if !repeat => Some(GKey::Enter),
                        Key::I => Some(GKey::I),
                        Key::S => Some(GKey::S),
                        Key::L => Some(GKey::L),
                        Key::B => Some(GKey::B),
                        Key::D if !repeat => Some(GKey::D),
                        Key::N => Some(GKey::N),
                        Key::F => Some(if s { GKey::ShiftF } else { GKey::F }),
                        Key::W => Some(if s { GKey::ShiftW } else { GKey::W }),
                        Key::C => Some(GKey::C),
                        Key::Q => Some(GKey::Question),
                        Key::Home => Some(GKey::Home),
                        Key::End => Some(GKey::End),
                        Key::H | Key::Questionmark | Key::F1 => Some(GKey::Help),
                        Key::Escape => Some(GKey::Escape),
                        Key::T if !repeat => Some(if s { GKey::Normal } else { GKey::Tangent }),
                        Key::E if !repeat => Some(GKey::WriteLine),
                        Key::Backspace if !repeat => Some(GKey::Back),
                        Key::Delete if !repeat => Some(GKey::Delete),
                        Key::Minus if !repeat => Some(GKey::Minus),
                        Key::M => Some(GKey::M),
                        Key::R if !repeat => Some(GKey::R),
                        Key::O if !repeat => Some(GKey::O),
                        Key::G if !repeat => Some(GKey::G),
                        Key::Quote if !repeat => Some(GKey::Quote),
                        _ => None,
                    };
                    if let Some(k) = k {
                        keys.push((k, *repeat));
                    }
                }
            }
            i.events.retain(|e| match e {
                egui::Event::Key { key: Key::Enter, modifiers, .. } if modifiers.ctrl => false,
                egui::Event::Key { key: Key::D, modifiers, .. } if modifiers.ctrl && !modifiers.alt && !modifiers.shift => false,
                egui::Event::Key { key: Key::Z | Key::Y, modifiers, .. } if editing && modifiers.ctrl && !modifiers.alt => false,
                egui::Event::Key { modifiers, .. } => modifiers.ctrl || modifiers.alt,
                egui::Event::Text(_) => false,
                _ => true,
            });
        });
        keys
    }

    // ---------- drawing ----------

    fn fonts_ready(ctx: &egui::Context) -> bool {
        ctx.fonts(|f| f.families().iter().any(|fam| *fam == FontFamily::Name("bold".into())))
    }

    /// The document's look: headings larger, bold/italic/underline, equations in maths colour.
    fn layout_job(doc: &Document, wrap: f32, dark: bool, typeset: bool) -> LayoutJob {
        let mut job = LayoutJob::default();
        job.wrap.max_width = wrap;
        let text = &doc.text;
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        let starts = doc.line_starts();
        let bold_family = FontFamily::Name("bold".into());
        let has_bold = true;
        let base = if dark { Color32::from_gray(230) } else { Color32::from_gray(20) };
        let eq_color = if dark { Color32::from_rgb(140, 190, 255) } else { Color32::from_rgb(0, 70, 160) };
        let quiet = if dark { Color32::from_gray(160) } else { Color32::from_gray(90) };
        let n = chars.len();
        // Runs of one style: cut where a line, an equation or a mark starts or ends. The cut
        // points are found once and sorted, so this is about (characters + equations) work per
        // frame; checking every equation and mark for every character would be characters
        // times equations, which made long documents slow to draw.
        let mut cuts: Vec<usize> = starts.iter().copied().chain(doc.atoms.iter().flat_map(|a| [a.start, a.end()])).chain(doc.marks.iter().flat_map(|m| [m.start, m.end])).filter(|&c| c < n).collect();
        cuts.push(0);
        cuts.push(n);
        cuts.sort_unstable();
        cuts.dedup();
        let mut atoms_by_start: Vec<&crate::doc::Atom> = doc.atoms.iter().collect();
        atoms_by_start.sort_by_key(|a| a.start);
        let mut line = 0usize;
        // Graph descriptions: "Graph:" is bold, and the space after it is as tall as the graph's
        // picture, so the whole first line is, with its words at the bottom: room for the picture.
        for a in doc.atoms.iter().filter(|a| a.kind == AtomKind::Locked && a.end() <= n && doc.blocks[doc.line_of(a.start)].attr("data-graph-id").is_some()) {
            let words = &chars[a.start..a.end()];
            if let Some(sp) = words.iter().position(|c| c.1 == ' ') {
                cuts.extend([a.start + sp, a.start + sp + 1]);
            }
            if let Some(colon) = words.iter().position(|c| c.1 == ':') {
                cuts.push(a.start + colon + 1);
            }
            cuts.push(a.end() - crate::doc::OPEN_GRAPH.len().min(words.len()));
        }
        cuts.sort_unstable();
        cuts.dedup();
        for w in cuts.windows(2) {
            let (i, j) = (w[0], w[1]);
            while line + 1 < starts.len() && starts[line + 1] <= i {
                line += 1;
            }
            let block = &doc.blocks[line.min(doc.blocks.len() - 1)];
            // (atoms do not overlap: the one starting last at or before i, if it reaches i)
            let k = atoms_by_start.partition_point(|a| a.start <= i);
            let atom = k.checked_sub(1).map(|k| atoms_by_start[k]).filter(|a| i < a.end());
            let marks: Vec<&str> = doc.marks.iter().filter(|m| m.start <= i && i < m.end).map(|m| m.tag.as_str()).collect();
            let size = match block.heading_level() {
                Some(1) => 28.0,
                Some(2) => 23.0,
                Some(3) => 20.0,
                Some(_) => 18.0,
                None => 17.0,
            };
            let bold = has_bold && (block.heading_level().is_some() || marks.iter().any(|m| *m == "strong" || *m == "b"));
            let mut fmt = TextFormat {
                font_id: FontId::new(size, if bold { bold_family.clone() } else { FontFamily::Proportional }),
                color: base,
                // a little air above and below a heading
                line_height: block.heading_level().map(|_| size * 1.7),
                ..Default::default()
            };
            // a line the check as I type found not to follow: slightly tinted
            if block.attr("data-live-check").is_some() {
                fmt.background = if dark { Color32::from_rgba_unmultiplied(230, 170, 60, 40) } else { Color32::from_rgba_unmultiplied(255, 190, 60, 60) };
            }
            if marks.iter().any(|m| *m == "em" || *m == "i") {
                fmt.italics = true;
            }
            if marks.iter().any(|m| *m == "u") {
                fmt.underline = Stroke::new(1.0, base);
            }
            match atom.map(|a| &a.kind) {
                Some(AtomKind::Equation { display, .. }) => {
                    // The typed form stays in the text (NVDA reads it, the caret moves through it);
                    // on screen it is covered by the typeset drawing, so it is see-through. A
                    // display equation gets a taller line, so fractions fit.
                    fmt.color = if typeset { Color32::TRANSPARENT } else { eq_color };
                    fmt.font_id = FontId::new(if *display { size * 1.45 } else { size * 1.15 }, FontFamily::Name("maths".into()));
                }
                Some(AtomKind::Locked) if block.attr("data-graph-id").is_some() => {
                    let a = atom.unwrap();
                    let before = &chars[a.start..i];
                    fmt.valign = egui::Align::BOTTOM;
                    if !before.iter().any(|c| c.1 == ':') {
                        fmt.font_id = FontId::new(size, bold_family.clone());
                    } else if text[chars[i].0..].starts_with(crate::doc::OPEN_GRAPH) {
                        fmt.color = quiet;
                    }
                    if chars[i].1 == ' ' && j == i + 1 && !before.iter().any(|c| c.1 == ' ') {
                        fmt.line_height = Some(crate::graphpic::HEIGHT + size * 1.6);
                    }
                }
                Some(AtomKind::Locked) | Some(AtomKind::PageBreak) => {
                    fmt.color = quiet;
                    fmt.italics = true;
                }
                _ => {}
            }
            let leading = if i == starts[line] && !block.lists.is_empty() { 28.0 * block.lists.len() as f32 } else { 0.0 };
            let (bs, be) = (chars[i].0, if j < n { chars[j].0 } else { text.len() });
            // the line's own '\n' goes with it
            job.sections.push(egui::text::LayoutSection { leading_space: leading, byte_range: egui::text::ByteIndex(bs)..egui::text::ByteIndex(be), format: fmt });
        }
        job.text = text.clone();
        if job.sections.is_empty() {
            job.sections.push(egui::text::LayoutSection {
                leading_space: 0.0,
                byte_range: egui::text::ByteIndex(0)..egui::text::ByteIndex(0),
                format: TextFormat { font_id: FontId::new(17.0, FontFamily::Proportional), color: base, ..Default::default() },
            });
        }
        job
    }

    /// The toolbar: the paragraph style; Bold, Italic, Underline (pressed or not, at
    /// the caret); Bullets, Numbering; Equation, Graph, Draw, Check line. Each runs its menu
    /// command. Left and Right move between them, Home and End to the ends; in the style box Up
    /// and Down choose a style; F6 goes on, Escape back to the document. Returns what was chosen.
    fn toolbar(&mut self, ui: &mut egui::Ui) -> Vec<Cmd> {
        use egui::accesskit::{Role, Toggled};
        let (a, b) = self.selection();
        let at = if a == b { a } else { a + 1 };
        let marks = [("strong", "Bold", "Ctrl+B", Cmd::Bold), ("em", "Italic", "Ctrl+I", Cmd::Italic), ("u", "Underline", "Ctrl+U", Cmd::Underline)];
        let pressed: Vec<bool> = marks.iter().map(|m| self.nb.doc.has_mark(at, m.0)).collect();
        let styles = ["Normal text", "Heading 1", "Heading 2", "Heading 3"];
        let style_cmds = [Cmd::NormalText, Cmd::Heading1, Cmd::Heading2, Cmd::Heading3];
        let style = match self.nb.doc.blocks.get(self.caret_line()).and_then(|bl| bl.heading_level()) {
            Some(l @ 1..=3) => l as usize,
            _ => 0,
        };
        let plain: [(&str, &str, Cmd); 6] = [
            ("Bullets", "Ctrl+Shift+L", Cmd::BulletList),
            ("Numbering", "Ctrl+Shift+7", Cmd::NumberedList),
            ("Equation", "Alt+=", Cmd::InsertEquation),
            ("Graph", "", Cmd::InsertGraph),
            ("Draw", "Ctrl+Shift+G", Cmd::DrawGraph),
            ("Check line", "F9", Cmd::CheckLine),
        ];
        let mut out = Vec::new();
        let mut items: Vec<egui::Response> = Vec::new();
        ui.horizontal(|ui| {
            let r = ui.add(egui::Button::new(format!("Style: {}", styles[style])));
            ui.ctx().accesskit_node_builder(r.id, |n| {
                n.set_role(Role::ComboBox);
                n.set_label("Paragraph style".to_string());
                n.set_value(styles[style].to_string());
                n.set_keyboard_shortcut("Ctrl+Alt+1, 2, 3; Ctrl+Alt+0".to_string());
            });
            items.push(r);
            for (k, (_, name, keys, _)) in marks.iter().enumerate() {
                let text = match k {
                    0 => egui::RichText::new(*name).strong(),
                    1 => egui::RichText::new(*name).italics(),
                    _ => egui::RichText::new(*name).underline(),
                };
                let r = ui.add(egui::Button::new(text).selected(pressed[k]));
                ui.ctx().accesskit_node_builder(r.id, |n| {
                    n.set_role(Role::Button);
                    n.set_label(name.to_string());
                    n.set_toggled(if pressed[k] { Toggled::True } else { Toggled::False });
                    n.set_keyboard_shortcut(keys.to_string());
                });
                items.push(r);
            }
            for (i, (name, keys, _)) in plain.iter().enumerate() {
                if i == 2 {
                    ui.separator();
                }
                let r = ui.button(*name);
                if !keys.is_empty() {
                    ui.ctx().accesskit_node_builder(r.id, |n| n.set_keyboard_shortcut(keys.to_string()));
                }
                items.push(r);
            }
        });
        let n = items.len();
        // which control has the focus; F6 (tb_request) gives it to the one that had it last
        let focused = items.iter().position(|r| ui.ctx().memory(|m| m.has_focus(r.id)));
        if self.tb_request {
            items[self.tb_index.min(n - 1)].request_focus();
            self.tb_request = false;
        }
        if let Some(i) = focused {
            self.tb_index = i;
            // Home and End; Up and Down choose a style in the style box (egui moves left and right)
            let (home, end, up, down) = ui.ctx().input_mut(|inp| {
                (
                    inp.consume_key(egui::Modifiers::NONE, Key::Home),
                    inp.consume_key(egui::Modifiers::NONE, Key::End),
                    i == 0 && inp.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                    i == 0 && inp.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                )
            });
            if home || end {
                self.tb_index = if home { 0 } else { n - 1 };
                items[self.tb_index].request_focus();
            }
            if up || down {
                let next = if down { (style + 1).min(3) } else { style.saturating_sub(1) };
                if next != style {
                    out.push(style_cmds[next]);
                }
            }
            // the style box keeps Up and Down for itself (they would move the focus otherwise)
            if i == 0 {
                ui.ctx().memory_mut(|m| m.set_focus_lock_filter(items[0].id, egui::EventFilter { vertical_arrows: true, ..Default::default() }));
            }
        }
        self.tb_had_focus = focused.is_some();
        for (i, r) in items.iter().enumerate() {
            if r.clicked() {
                // formatting acts on the document's selection: the document gets the focus back first
                let c = match i {
                    0 => style_cmds[(style + 1) % 4],
                    1..=3 => marks[i - 1].3,
                    _ => plain[i - 4].2,
                };
                if i <= 5 {
                    self.focus_doc = true;
                }
                out.push(c);
            }
        }
        out
    }

    /// Whether the status line says its messages out loud. On unless turned off in Settings (off,
    /// a new user would hear nothing of equations, headings, table cells or the sound lessons).
    /// Off, it is read with F6 or NVDA+End. Graph mode always speaks: its words are how it says
    /// where you are.
    fn status_speaks(&self) -> bool {
        self.graph.is_some()
            || setting_bool(&self.settings, "status_speaks", true)
            || std::env::var("MATH_NOTEBOOK_STATUS_SPEAKS").as_deref() == Ok("1")
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        // The last message, then where you are: the line and the word count. It speaks only when
        // asked to (status_speaks); F6 goes to it. NVDA+End finds it by its place (below), and the
        // NVDA add-on, when it is installed, by its id "nb-status".
        if self.words_cache.0 != self.nb.doc.revision {
            self.words_cache = (self.nb.doc.revision, self.nb.doc.word_count());
        }
        let where_ = if self.graph.is_some() {
            String::new()
        } else {
            let words = self.words_cache.1;
            format!("Line {} of {}. {words} {}.", self.caret_line() + 1, self.nb.doc.blocks.len(), if words == 1 { "word" } else { "words" })
        };
        let shown = if self.status.is_empty() { where_.clone() } else if where_.is_empty() { self.status.clone() } else { format!("{}   {where_}", self.status) };
        let speaks = self.status_speaks();
        // (spoken: only the message; a zero-width space makes the same message count as new, so
        // NVDA says it again)
        let text = if speaks {
            if self.status_flip { format!("{}\u{200B}", self.status) } else { self.status.clone() }
        } else {
            shown.clone()
        };
        let r = ui.add(egui::Label::new(egui::RichText::new(&shown).size(15.0)).wrap().sense(egui::Sense::focusable_noninteractive()));
        if self.focus_status {
            r.request_focus();
            self.focus_status = false;
        }
        self.status_had_focus = ui.ctx().memory(|m| m.has_focus(r.id));
        // NVDA+End without an add-on: NVDA takes the element at the window's bottom-left corner
        // and looks up from it for a status bar (NVDA's api.getStatusBar). So the window's root
        // element has the window's inside as its box (egui gives it none, and then Windows uses
        // the outer frame, whose corner is off the window), and the status line's element covers
        // the whole bottom strip, margins included, down to that corner.
        let window = ui.ctx().content_rect();
        let strip = egui::Rect::from_min_max(egui::pos2(window.left(), ui.max_rect().top().min(r.rect.top())), window.right_bottom());
        let bounds = |b: egui::Rect| egui::accesskit::Rect { x0: b.min.x as f64, y0: b.min.y as f64, x1: b.max.x as f64, y1: b.max.y as f64 };
        ui.ctx().accesskit_node_builder(egui::accesskit_root_id(), |n| n.set_bounds(bounds(window)));
        ui.ctx().accesskit_node_builder(r.id, |n| {
            n.set_bounds(bounds(strip));
            n.set_role(egui::accesskit::Role::Status);
            n.set_live(if speaks { egui::accesskit::Live::Polite } else { egui::accesskit::Live::Off });
            n.set_author_id("nb-status".to_string());
            n.set_label(text.clone());
            n.set_value(text);
        });
    }

    fn document(&mut self, ui: &mut egui::Ui) {
        let id = egui::Id::unique(DOC_ID);
        if let Some((a, b)) = self.set_cursor.take() {
            let mut st = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let n = self.nb.doc.char_count();
            st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(b.min(n)), CCursor::new(a.min(n)))));
            st.store(ui.ctx(), id);
            self.cursor = (a.min(n), b.min(n));
        }
        let dark = ui.visuals().dark_mode;
        let typeset = setting_bool(&self.settings, "typeset_equations", true) && Self::fonts_ready(ui.ctx());
        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
            // SAFETY: the type is checked first (egui's own way of downcasting a TextBuffer).
            let doc = if egui::TextBuffer::type_id(buf) == std::any::TypeId::of::<Document>() {
                Some(unsafe { &*(buf as *const dyn egui::TextBuffer as *const Document) })
            } else {
                None
            };
            let job = match doc {
                Some(d) if Self::fonts_ready(ui.ctx()) => Self::layout_job(d, wrap, dark, typeset),
                _ => LayoutJob::simple(buf.as_str().to_string(), FontId::proportional(17.0), Color32::GRAY, wrap),
            };
            // one glyph per character, or the caret and the lines NVDA reads drift (glyphs.rs)
            crate::glyphs::lay_out(job, |job| ui.fonts_mut(|f| f.layout_job(job)))
        };
        let rev_before = self.nb.doc.revision;
        let snap = if self.burst_open { None } else { Some(self.snapshot()) };
        // Ctrl+Right and Ctrl+Left step over an equation as one word, as Word does: stepping
        // through its typed letters would make NVDA say the whole equation at each step.
        let (word_step, word_shift) = ui.input(|i| {
            let ctrl = i.modifiers.command && !i.modifiers.alt;
            let dir = if ctrl && i.key_pressed(Key::ArrowRight) { 1 } else if ctrl && i.key_pressed(Key::ArrowLeft) { -1 } else { 0 };
            (dir, i.modifiers.shift)
        });
        let before_word_step = self.cursor;
        // On the line that holds a graph's picture egui's caret would be as tall as the picture:
        // it is drawn by paint_graphs instead, as tall as the words.
        let tall = self.doc_galley.as_ref().and_then(|g| Self::tall_caret(g, self.caret())).is_some();
        let caret_stroke = ui.visuals().text_cursor.stroke;
        let area = ui.max_rect();
        let out = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if tall {
                    ui.visuals_mut().text_cursor.stroke.color = Color32::TRANSPARENT;
                }
                egui::TextEdit::multiline(&mut self.nb.doc)
                    .id(id)
                    .lock_focus(true)
                    .desired_width(f32::INFINITY)
                    .desired_rows(20)
                    .frame(egui::Frame::NONE)
                    .layouter(&mut layouter)
                    .show(ui)
            })
            .inner;
        let resp = out.response.response.clone();
        if self.focus_doc && self.dialog.is_none() && self.graph.is_none() {
            resp.request_focus();
            self.focus_doc = false;
        }
        // typing: one undo step per burst
        if self.nb.doc.revision != rev_before {
            if let Some(s) = snap {
                self.undo.push(s);
                self.redo.clear();
            }
            self.burst_open = true;
            self.last_edit = Instant::now();
        } else if self.burst_open && self.last_edit.elapsed() > Duration::from_millis(900) {
            self.burst_open = false;
        }
        if let Some(fix) = self.nb.doc.cursor_fix.take() {
            self.set_cursor = Some((fix, fix));
        }
        if let Some(msg) = self.nb.doc.refused.take() {
            self.say(msg);
        }
        if let Some(r) = out.cursor_range {
            self.cursor = (r.primary.index.0, r.secondary.index.0);
            if word_step != 0 && self.uia.is_some() {
                // The accessible document: NVDA reads the word at the caret by the document's own
                // word rule (accessible-doc's text units), so Ctrl+Right goes to the start of the
                // next such word and Ctrl+Left to the start of this one or the one before. egui's
                // own steps stop at word ends and on both sides of punctuation, and NVDA would then
                // say "space", a comma twice, or the line break.
                let to = self.doc_word_step(before_word_step.0, word_step);
                let other = if word_shift { before_word_step.1 } else { to };
                self.set_cursor = Some((to, other));
                self.cursor = (to, other);
            } else if word_step != 0 {
                let p = self.cursor.0;
                if let Some(a) = self.nb.doc.atoms.iter().find(|a| matches!(a.kind, AtomKind::Equation { .. }) && a.start < p && p < a.end()) {
                    let to = if word_step > 0 { a.end() } else { a.start };
                    let other = if word_shift { self.cursor.1 } else { to };
                    self.set_cursor = Some((to, other));
                    self.cursor = (to, other);
                }
            }
        }
        if self.nb.doc.revision != rev_before {
            // the line typed on is checked when typing stops, or on leaving it (check as I type)
            let l = self.caret_line();
            if !self.live_lines.contains(&l) {
                self.live_lines.push(l);
            }
            self.live_rev = self.nb.doc.revision;
            self.live_edit = Instant::now();
        }
        #[cfg(windows)]
        {
            let ppp = ui.ctx().pixels_per_point();
            // egui's own focus, not resp.has_focus(): that one is false whenever the main window
            // has not the Windows focus, which is the case while the document's child window has it
            let focused = ui.ctx().memory(|m| m.has_focus(resp.id));
            self.sync_uia_document(out.galley.clone(), out.galley_pos, area, ppp, focused);
        }
        // The document's name for NVDA, and each equation as a maths object with MathCAT's words.
        let ctx = ui.ctx().clone();
        ctx.accesskit_node_builder(resp.id, |n| {
            n.set_label("Document");
        });
        let galley = out.galley.clone();
        let origin = out.galley_pos;
        self.doc_galley = Some(galley.clone());
        self.paint_graphs(ui, &galley, origin, caret_stroke);
        let eqs: Vec<(usize, String, bool, usize, usize)> = self
            .nb
            .doc
            .equations()
            .map(|(i, a)| match &a.kind {
                AtomKind::Equation { latex, display, .. } => (i, latex.clone(), *display, a.start, a.end()),
                _ => unreachable!(),
            })
            .collect();
        {
            for (i, latex, display, s, e) in eqs {
                let words = match self.speech.cached(&latex, display) {
                    Some(Some(w)) => w,
                    _ => format!("Equation: {}", latex_to_plain(&latex)),
                };
                let a = galley.pos_from_cursor(CCursor::new(s));
                let b = galley.pos_from_cursor(CCursor::new(e));
                let rect = a.union(b).translate(origin.to_vec2());
                // A child area of the document (no space taken) that is the equation's node.
                let child = ui.new_child(egui::UiBuilder::new().id_salt(("equation", i)).accessibility_parent(resp.id).max_rect(rect));
                ctx.accesskit_node_builder(child.scope_id(), |n| {
                    n.set_role(egui::accesskit::Role::Math);
                    n.set_label(words);
                    n.set_description(format!("LaTeX: {latex}"));
                    n.set_bounds(egui::accesskit::Rect { x0: rect.min.x as f64, y0: rect.min.y as f64, x1: rect.max.x as f64, y1: rect.max.y as f64 });
                });
            }
        }

        if typeset {
            self.paint_equations(ui, &galley, origin);
        }
        // an empty answer line shows its words greyed (a placeholder, like a web form's)
        for line in 0..self.nb.doc.blocks.len() {
            if let Some(words) = self.answer_placeholder(line) {
                let (s, _) = self.nb.doc.line_range(line);
                let at = galley.pos_from_cursor(CCursor::new(s)).translate(origin.to_vec2());
                ui.painter().text(at.left_top() + egui::vec2(2.0, 0.0), egui::Align2::LEFT_TOP, words, FontId::new(17.0, FontFamily::Proportional), ui.visuals().weak_text_color());
            }
        }

        // list bullets and numbers, drawn in the space before the line (for sighted helpers)
        let painter = ui.painter();
        // a line the check as I type found not to follow: a thin mark in the margin
        let flag = if ui.visuals().dark_mode { Color32::from_rgb(230, 170, 60) } else { Color32::from_rgb(200, 120, 0) };
        for line in (0..self.nb.doc.blocks.len()).filter(|&l| self.nb.doc.blocks[l].attr("data-live-check").is_some()) {
            let (s, e) = self.nb.doc.line_range(line);
            let a = galley.pos_from_cursor(CCursor::new(s)).translate(origin.to_vec2());
            let b = galley.pos_from_cursor(CCursor::new(e)).translate(origin.to_vec2());
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(a.min.x - 7.0, a.min.y + 1.0), egui::pos2(a.min.x - 4.0, b.max.y - 1.0)), 1.0, flag);
        }
        let mut number = std::collections::HashMap::<u32, usize>::new();
        for (line, b) in self.nb.doc.blocks.iter().enumerate() {
            let Some(level) = b.lists.last() else { continue };
            let (s, _) = self.nb.doc.line_range(line);
            let r = galley.pos_from_cursor(CCursor::new(s)).translate(origin.to_vec2());
            let mark = if level.ordered {
                let k = number.entry(level.id).or_insert(0);
                *k += 1;
                format!("{k}.")
            } else {
                "•".into()
            };
            painter.text(egui::pos2(r.min.x - 18.0, r.center().y), egui::Align2::CENTER_CENTER, mark, FontId::proportional(16.0), ui.visuals().text_color());
        }

        self.after_caret_move(resp.has_focus());
    }

    /// The caret's box on a line made tall by a graph's picture: only as tall as the words.
    fn tall_caret(galley: &egui::Galley, caret: usize) -> Option<egui::Rect> {
        let r = galley.pos_from_cursor(CCursor::new(caret));
        (r.height() > crate::graphpic::HEIGHT).then(|| egui::Rect::from_min_max(egui::pos2(r.min.x, r.max.y - 22.0), r.max))
    }

    /// A graph's picture: made when first seen, and again when the graph has changed.
    fn picture_of(&mut self, id: &str) -> Option<std::rc::Rc<crate::graphpic::Picture>> {
        let rec = &self.nb.graphs.iter().find(|(k, _)| k == id)?.1;
        if let Some((from, pic)) = self.pictures.get(id)
            && from == rec
        {
            return Some(pic.clone());
        }
        let record: graph::GraphRecord = serde_json::from_value(rec.clone()).ok()?;
        let pic = std::rc::Rc::new(crate::graphpic::Picture::new(&record));
        self.pictures.insert(id.to_string(), (rec.clone(), pic.clone()));
        Some(pic)
    }

    /// Each graph drawn above its description, with a thin frame round both; answer lines as boxes.
    fn paint_graphs(&mut self, ui: &egui::Ui, galley: &egui::Galley, origin: egui::Pos2, caret: Stroke) {
        let clip = ui.clip_rect();
        let dark = ui.visuals().dark_mode;
        let edge = Stroke::new(1.0, if dark { Color32::from_gray(90) } else { Color32::from_gray(185) });
        let right = origin.x + galley.size().x.max(ui.max_rect().width() - 24.0);
        for line in 0..self.nb.doc.blocks.len() {
            let graph = self.graph_line_at(line);
            let answer = self.nb.doc.blocks[line].has_class("answer");
            if graph.is_none() && !answer {
                continue;
            }
            let (s, e) = self.nb.doc.line_range(line);
            let a = galley.pos_from_cursor(CCursor::new(s)).translate(origin.to_vec2());
            let b = galley.pos_from_cursor(CCursor::new(e)).translate(origin.to_vec2());
            if b.max.y < clip.min.y || a.min.y > clip.max.y {
                continue;
            }
            let whole = egui::Rect::from_min_max(egui::pos2(origin.x - 6.0, a.min.y), egui::pos2(right, b.max.y + 2.0));
            ui.painter().rect_stroke(whole, 4.0, edge, egui::StrokeKind::Inside);
            if a.height() > crate::graphpic::HEIGHT
                && let Some(pic) = graph.and_then(|id| self.picture_of(&id))
            {
                let width = crate::graphpic::WIDTH.min(whole.width() - 12.0);
                let r = egui::Rect::from_min_size(egui::pos2(origin.x, a.min.y + 6.0), egui::vec2(width, crate::graphpic::HEIGHT - 6.0));
                pic.paint(ui.painter(), r, dark);
            }
        }
        if let Some(r) = Self::tall_caret(galley, self.caret()) {
            let r = r.translate(origin.to_vec2());
            ui.painter().line_segment([r.left_top(), r.left_bottom()], caret);
        }
    }

    /// Each equation drawn typeset over its (see-through) typed form.
    fn paint_equations(&mut self, ui: &egui::Ui, galley: &egui::Galley, origin: egui::Pos2) {
        let painter = ui.painter();
        let bg = ui.visuals().panel_fill;
        let sel_bg = ui.visuals().selection.bg_fill;
        let fg = if ui.visuals().dark_mode { Color32::from_rgb(170, 205, 255) } else { Color32::from_rgb(0, 50, 130) };
        let (sa, sb) = self.selection();
        let clip = ui.clip_rect();
        if self.typeset_scaled.len() > 4000 {
            self.typeset_scaled.clear(); // (sizes made for widths the window no longer has)
        }
        for a in self.nb.doc.atoms.iter() {
            let AtomKind::Equation { latex, display, .. } = &a.kind else { continue };
            let r0 = galley.pos_from_cursor(CCursor::new(a.start)).translate(origin.to_vec2());
            let r1 = galley.pos_from_cursor(CCursor::new(a.end())).translate(origin.to_vec2());
            if r1.max.y < clip.min.y || r0.min.y > clip.max.y {
                continue;
            }
            let one_row = (r0.min.y - r1.min.y).abs() < 1.0;
            let rect = if one_row {
                egui::Rect::from_min_max(egui::pos2(r0.min.x, r0.min.y), egui::pos2(r1.max.x.max(r0.min.x + 4.0), r0.max.y))
            } else {
                egui::Rect::from_min_max(r0.min, egui::pos2(origin.x + galley.size().x, r0.max.y))
            };
            let selected = sa < sb && a.start < sb && sa < a.end();
            painter.rect_filled(rect.shrink2(egui::vec2(1.0, 0.0)), 0.0, if selected { sel_bg } else { bg });
            let line_h = rect.height();
            let base = if *display { 17.0 * 1.15 } else { 17.0 };
            let key = (latex.clone(), *display);
            let b = self.typeset.entry(key).or_insert_with(|| {
                nb_core::tex::latex_to_mathml(latex, *display)
                    .ok()
                    .and_then(|m| crate::mathdraw::layout(&m, base, &crate::mathdraw::EguiMeasure(ui.ctx())))
            });
            let scaled_cache = &mut self.typeset_scaled;
            match b {
                Some(b) => {
                    // smaller when it would not fit the space of the typed form
                    // (never below 30%: a typed form measured as no width, where a long equation wraps
                    // onto the next row, made the scale 0, and a font of size 0 stops egui)
                    let k = (rect.width() / b.w.max(1.0)).min(line_h / (b.asc + b.desc).max(1.0)).clamp(0.3, 1.0);
                    let k = (k * 1000.0).round() / 1000.0;
                    let scaled = if k < 0.999 {
                        scaled_cache
                            .entry((latex.clone(), *display, (k * 1000.0) as u32))
                            .or_insert_with(|| {
                                nb_core::tex::latex_to_mathml(latex, *display)
                                    .ok()
                                    .and_then(|m| crate::mathdraw::layout(&m, base * k, &crate::mathdraw::EguiMeasure(ui.ctx())))
                            })
                            .as_ref()
                    } else {
                        None
                    };
                    let shown = scaled.unwrap_or(b);
                    let h = shown.asc + shown.desc;
                    let baseline = rect.center().y + (shown.asc - h / 2.0);
                    crate::mathdraw::paint(painter, shown, egui::pos2(rect.min.x + 1.0, baseline), fg);
                }
                None => {
                    painter.text(rect.left_center(), egui::Align2::LEFT_CENTER, latex_to_plain(latex), FontId::new(base, FontFamily::Name("maths".into())), fg);
                }
            }
        }
        // the caret, drawn again on top (an equation's drawing must not hide it)
        if self.caret() == self.selection().1 || sa == sb {
            let c = galley.pos_from_cursor(CCursor::new(self.caret())).translate(origin.to_vec2());
            if self.nb.doc.atoms.iter().any(|a| matches!(a.kind, AtomKind::Equation { .. }) && a.start <= self.caret() && self.caret() <= a.end()) {
                painter.line_segment([c.left_top(), c.left_bottom()], Stroke::new(2.0, ui.visuals().text_cursor.stroke.color));
            }
        }
    }

    /// Said when the cursor comes to a new kind of line (heading, list) or to an equation.
    fn after_caret_move(&mut self, focused: bool) {
        if !focused {
            return;
        }
        let line = self.caret_line();
        let mut words = Vec::new();
        if line != self.last_line {
            self.live_arrived = Some(line);
            let k = self.nb.doc.blocks.get(line).map(|b| b.kind_words()).unwrap_or_default();
            let before = self.nb.doc.blocks.get(self.last_line).map(|b| b.kind_words()).unwrap_or_default();
            // (headings and tables are said by NVDA itself from the accessible document)
            let said_by_document = self.uia_active() && (k.starts_with("heading") || k == "table row");
            if !k.is_empty() && k != before && !said_by_document {
                words.push(k);
            }
            if !self.uia_active()
                && let Some(p) = self.answer_placeholder(line)
            {
                words.push(format!("{p}, blank"));
            }
            self.last_line = line;
        }
        // In a table: which cell, as NVDA says it in Word ("row 2, column 1"), and its text.
        // (With the accessible document NVDA says the row and column itself.)
        let cell = self.nb.doc.cell_at(self.caret());
        if cell != self.last_cell {
            if let Some((l, c)) = cell.filter(|_| !self.uia_active()) {
                let row = self.nb.doc.table_lines(l).iter().position(|&x| x == l).unwrap_or(0) + 1;
                let (a, b) = self.nb.doc.cell_bounds(l)[c];
                let t: String = self.nb.doc.text.chars().skip(a).take(b - a).collect();
                words.retain(|w| w != "table row");
                words.push(format!("row {row}, column {}{}", c + 1, if t.trim().is_empty() { ", blank".to_string() } else { format!(": {}", t.trim()) }));
            }
            self.last_cell = cell;
        }
        if setting_bool(&self.settings, "say_equations", true) && !self.uia_active() {
            match self.nb.doc.equation_near(self.caret()) {
                Some(i) => {
                    if let AtomKind::Equation { latex, display, .. } = self.nb.doc.atoms[i].kind.clone() {
                        let key = (i, latex.clone());
                        if self.announced_eq.as_ref() != Some(&key) {
                            self.announced_eq = Some(key);
                            words.push(self.equation_words(&latex, display));
                        }
                    }
                }
                None => self.announced_eq = None,
            }
        }
        if !words.is_empty() {
            self.pending_announce = Some((Instant::now() + ANNOUNCE_PAUSE, words.join(". ")));
        }
    }

    fn graph_view(&mut self, ui: &mut egui::Ui) {
        let Some(g) = self.graph.as_ref() else { return };
        ui.heading(format!("Graph mode: {}", g.fn_label()));
        ui.label("J and K step, Space plays, period and comma jump, I describes, Escape goes back. F1 lists all the keys.");
        // the description under the picture, one fact a line, as in the document
        let mut words: Vec<char> = g.record.summary.chars().collect();
        for i in crate::graphpic::fact_breaks(&words.clone()) {
            words[i] = '\n';
        }
        let words: String = words.into_iter().collect();
        let room = (words.lines().count().min(8) as f32 * 20.0 + 16.0).min(ui.available_height() * 0.4);
        let size = egui::vec2(ui.available_width().min(900.0), (ui.available_height() - 20.0 - room).max(200.0));
        let (resp, painter) = ui.allocate_painter(size, egui::Sense::click());
        let r = resp.rect;
        let [x0, x1] = g.span.x;
        let [y0, y1] = g.span.y;
        let px = |x: f64| r.min.x + ((x - x0) / (x1 - x0)) as f32 * r.width();
        let py = |y: f64| r.max.y - ((y - y0) / (y1 - y0)) as f32 * r.height();
        let dark = ui.visuals().dark_mode;
        crate::graphpic::frame(&painter, r, g.span.x, g.span.y, !g.is_shape(), dark);
        for (k, f) in g.functions.iter().enumerate() {
            // the function explored is thick; each keeps the colour it has in the document
            let stroke = Stroke::new(if k == g.index { 3.5 } else { 1.5 }, crate::graphpic::colour(k, dark));
            for run in crate::graphpic::curve(f, g.span.x, g.span.y) {
                painter.add(egui::Shape::line(run.iter().map(|&(x, y)| crate::graphpic::place(r, g.span.x, g.span.y, x, y)).collect(), stroke));
            }
        }
        // The points drawn by hand: round for a smooth point, square for a corner or an end,
        // hollow for an open dot; while drawing, lines through the cursor to both axes.
        for (x, y, smooth, open, mine) in g.drawn_points() {
            let c = egui::pos2(px(x), py(y));
            let color = if mine { Color32::from_rgb(30, 110, 220) } else { Color32::GRAY };
            let fill = if open { ui.visuals().extreme_bg_color } else { color };
            if smooth {
                painter.circle(c, 5.0, fill, Stroke::new(2.0, color));
            } else {
                painter.rect(egui::Rect::from_center_size(c, egui::vec2(9.0, 9.0)), 0.0, fill, Stroke::new(2.0, color), egui::StrokeKind::Middle);
            }
        }
        if g.editing() && !g.tracing {
            let guide = Stroke::new(1.0, Color32::from_rgb(220, 120, 0));
            painter.line_segment([egui::pos2(px(g.free.0), r.min.y), egui::pos2(px(g.free.0), r.max.y)], guide);
            painter.line_segment([egui::pos2(r.min.x, py(g.free.1)), egui::pos2(r.max.x, py(g.free.1))], guide);
        }
        let (cx, cy) = if g.tracing && !g.functions.is_empty() { (g.x, g.functions[g.index].y(g.x)) } else { g.free };
        if cy.is_finite() {
            painter.circle_stroke(egui::pos2(px(cx), py(cy)), 7.0, Stroke::new(3.0, Color32::from_rgb(220, 120, 0)));
        }
        // The graph takes the keys; NVDA hears its name when it gets the focus.
        if !resp.has_focus() && self.dialog.is_none() {
            resp.request_focus();
        }
        let label = format!("Graph of {}", g.fn_label());
        egui::ScrollArea::vertical().id_salt("graph-words").show(ui, |ui| ui.label(words));
        ui.ctx().accesskit_node_builder(resp.id, |n| {
            n.set_role(egui::accesskit::Role::Application);
            n.set_label(label);
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        let escape = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut retry: Option<(String, String, Vec<(u64, i64, String)>)> = None;
        let mut paste_again: Option<Vec<u8>> = None;
        let mut paste_as_is: Option<(Vec<u8>, serde_json::Value)> = None;
        let mut open_page: Option<String> = None;
        match &mut d {
            Dialog::Update { version, page, first } => {
                let words = Self::update_words(version);
                egui::Modal::new(egui::Id::unique("update")).show(ctx, |ui| {
                    ui.heading("A newer version");
                    // the words take the focus first, so NVDA reads them; Tab goes to the buttons
                    let said = ui.add(egui::Label::new(words.as_str()).sense(egui::Sense::focusable_noninteractive()));
                    let open = ui.button("Open the download page");
                    let later = ui.button("Not now");
                    if *first {
                        said.request_focus();
                        *first = false;
                        self.say(words.clone());
                    }
                    if open.clicked() {
                        open_page = Some(page.clone());
                        keep = false;
                    }
                    if later.clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::PasteTimedOut { bytes, numbers, first } => {
                let words = "The pasted picture could not be read in time. Try again, with more time, or keep it as it is?";
                egui::Modal::new(egui::Id::unique("paste-timed-out")).show(ctx, |ui| {
                    ui.heading("The picture was not read in time");
                    let said = ui.add(egui::Label::new(words).sense(egui::Sense::focusable_noninteractive()));
                    let again = ui.button("Try again");
                    let as_is = ui.button("Keep it as it is");
                    if *first {
                        said.request_focus();
                        *first = false;
                        self.say(words);
                    }
                    if again.clicked() {
                        paste_again = Some(bytes.clone());
                        keep = false;
                    }
                    if as_is.clicked() {
                        paste_as_is = Some((bytes.clone(), numbers.clone()));
                        keep = false;
                    }
                });
                // Escape: kept as it is, as for a PDF's picture
                if escape && keep {
                    paste_as_is = Some((bytes.clone(), numbers.clone()));
                }
            }
            Dialog::TimedOut { id, name, items, first } => {
                let words = Self::timed_out_words(name, items);
                egui::Modal::new(egui::Id::unique("timed-out")).show(ctx, |ui| {
                    ui.heading(if items.len() == 1 { "A picture was not read in time" } else { "Pictures were not read in time" });
                    // the words take the focus first, so that NVDA reads which page and picture;
                    // Tab goes on to the two buttons
                    let said = ui.add(egui::Label::new(words.as_str()).sense(egui::Sense::focusable_noninteractive()));
                    let again = ui.button("Try again");
                    let as_is = ui.button(if items.len() == 1 { "Keep it as it is" } else { "Keep them as they are" });
                    if *first {
                        said.request_focus();
                        *first = false;
                        self.say(words.clone());
                    }
                    if again.clicked() {
                        retry = Some((id.clone(), name.clone(), items.clone()));
                        keep = false;
                    }
                    if as_is.clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::Equation { text, editing, error, first } => {
                let title = if editing.is_some() { "Edit equation" } else { "Insert equation" };
                let mut done = false;
                egui::Modal::new(egui::Id::unique("equation")).show(ctx, |ui| {
                    ui.heading(title);
                    let l = ui.label("Equation, as plain text (x^2 + 1) or LaTeX:");
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(500.0).font(FontId::proportional(18.0))).labelled_by(l.id);
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    match Self::to_latex(text) {
                        Ok(latex) if !latex.is_empty() => {
                            ui.label(format!("LaTeX: {latex}"));
                        }
                        Ok(_) => {}
                        Err(e) => {
                            ui.label(format!("Not maths yet: {e}"));
                        }
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            done = true;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        done = true;
                    }
                });
                if done {
                    let (t, e) = (text.clone(), *editing);
                    match self.finish_equation(&t, e) {
                        Ok(()) => {
                            keep = false;
                            self.focus_doc = true;
                        }
                        Err(msg) => {
                            *error = msg.clone();
                            self.say(msg);
                        }
                    }
                }
            }
            Dialog::Find { query, replace, first } => {
                let mut go: Option<bool> = None;
                let mut all = false;
                egui::Modal::new(egui::Id::unique("find")).show(ctx, |ui| {
                    ui.heading(if replace.is_some() { "Replace" } else { "Find" });
                    let l = ui.label("Find what:");
                    let r = ui.add(egui::TextEdit::singleline(query).desired_width(400.0)).labelled_by(l.id);
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        go = Some(true);
                    }
                    if let Some(rep) = replace {
                        let l2 = ui.label("Replace with:");
                        ui.add(egui::TextEdit::singleline(rep).desired_width(400.0)).labelled_by(l2.id);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Find next").clicked() {
                            go = Some(true);
                        }
                        if ui.button("Find previous").clicked() {
                            go = Some(false);
                        }
                        if replace.is_some() && ui.button("Replace all").clicked() {
                            all = true;
                        }
                        if ui.button("Close").clicked() {
                            keep = false;
                        }
                    });
                });
                if let Some(fwd) = go {
                    let q = query.clone();
                    self.find(&q, fwd);
                    keep = false;
                    self.focus_doc = true;
                }
                if all {
                    let (q, w) = (query.clone(), replace.clone().unwrap_or_default());
                    self.replace_all(&q, &w);
                    keep = false;
                    self.focus_doc = true;
                }
            }
            Dialog::Search { query, results, selected, searched, first, to_list } => {
                let mut run = false;
                let mut chosen: Option<usize> = None;
                let mut in_list = false;
                egui::Modal::new(egui::Id::unique("search-pdfs")).show(ctx, |ui| {
                    ui.heading("Search all PDFs");
                    let l = ui.label("Words to find (every page read so far, any case):");
                    let r = ui.add(egui::TextEdit::singleline(query).desired_width(480.0)).labelled_by(l.id);
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        run = true;
                    }
                    if *searched {
                        ui.label(match results.len() {
                            0 => "Nothing found.".to_string(),
                            1 => "1 place found. Enter brings its page into the document.".to_string(),
                            n => format!("{n} places found. Up and Down move; Enter brings that page into the document."),
                        });
                    }
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        for (k, res) in results.iter().enumerate() {
                            let r = ui.selectable_label(k == *selected, Self::search_result_words(res));
                            choice_item(ui, &r, false, k, results.len());
                            if *to_list && k == *selected {
                                r.request_focus();
                                *to_list = false;
                            }
                            if r.has_focus() {
                                *selected = k;
                                in_list = true;
                            }
                            if r.clicked() {
                                chosen = Some(k);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Search").clicked() {
                            run = true;
                        }
                        if ui.button("Close").clicked() {
                            keep = false;
                        }
                    });
                });
                let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
                if in_list && !results.is_empty() && *searched {
                    if up && *selected > 0 {
                        *selected -= 1;
                        *to_list = true;
                    }
                    if down && *selected + 1 < results.len() {
                        *selected += 1;
                        *to_list = true;
                    }
                }
                if run {
                    *results = nb_core::search::search(query, 200);
                    *searched = true;
                    *selected = 0;
                    *to_list = !results.is_empty();
                    let n = results.len();
                    self.say(match n {
                        0 => format!("Nothing found for {query}."),
                        1 => "1 place found.".to_string(),
                        n => format!("{n} places found."),
                    });
                }
                if let Some(k) = chosen {
                    let r = results[k].clone();
                    self.focus_doc = true;
                    let (id, page, name) = (r["id"].as_str().unwrap_or("").to_string(), r["page"].as_u64().unwrap_or(1) as usize, r["name"].as_str().unwrap_or("").to_string());
                    self.dialog = None;
                    self.bring_page_in(&id, page, &name);
                    return;
                }
            }
            Dialog::Headings { selected, first } => {
                let hs = self.heading_lines();
                let mut chosen = None;
                egui::Modal::new(egui::Id::unique("headings")).show(ctx, |ui| {
                    ui.heading("Headings");
                    egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                        for (k, (line, words)) in hs.iter().enumerate() {
                            let r = ui.selectable_label(k == *selected, words);
                            choice_item(ui, &r, false, k, hs.len());
                            if *first && k == *selected {
                                r.request_focus();
                                *first = false;
                            }
                            if r.has_focus() {
                                *selected = k;
                            }
                            if r.clicked() {
                                chosen = Some(*line);
                            }
                        }
                    });
                    ui.label("Up and Down move, Enter goes to the heading, Escape closes.");
                });
                let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
                if up && *selected > 0 {
                    *selected -= 1;
                    *first = true;
                }
                if down && *selected + 1 < hs.len() {
                    *selected += 1;
                    *first = true;
                }
                if let Some(l) = chosen {
                    keep = false;
                    self.focus_doc = true;
                    self.go_to_line(l);
                }
            }
            Dialog::Guide { file, lines, text, jump, first } => {
                let id = egui::Id::unique("guide-text");
                let caret = egui::text_edit::TextEditState::load(ctx, id).and_then(|st| st.cursor.char_range()).map(|r| r.primary.index.0).unwrap_or(0);
                let starts: Vec<usize> = lines.iter().scan(0usize, |at, l| {
                    let s = *at;
                    *at += l.text.chars().count() + 1;
                    Some(s)
                }).collect();
                let line_here = starts.iter().rposition(|&s| s <= caret).unwrap_or(0);
                // H and Shift+H: the next and previous heading; Enter: the line's link; typing does nothing.
                let mut keys: Vec<(Key, bool)> = Vec::new();
                ctx.input_mut(|i| {
                    i.events.retain(|e| match e {
                        egui::Event::Key { key: k @ (Key::H | Key::Enter), pressed, modifiers, .. } if !modifiers.ctrl && !modifiers.alt => {
                            if *pressed {
                                keys.push((*k, modifiers.shift));
                            }
                            false
                        }
                        egui::Event::Key { key: Key::Backspace | Key::Delete | Key::Tab, modifiers, .. } if !modifiers.ctrl => false,
                        egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut => false,
                        _ => true,
                    })
                });
                let mut follow: Option<String> = None;
                for (k, shift) in keys {
                    if k == Key::H {
                        let found = if shift {
                            (0..line_here).rev().find(|&n| lines[n].heading.is_some())
                        } else {
                            (line_here + 1..lines.len()).find(|&n| lines[n].heading.is_some())
                        };
                        match found {
                            Some(n) => {
                                *jump = Some(n);
                                let w = Self::guide_line_words(&lines[n]);
                                self.say(w);
                            }
                            None => self.say(if shift { "No heading above." } else { "No more headings." }),
                        }
                    } else if let Some(href) = lines.get(line_here).and_then(|l| l.links.first()) {
                        follow = Some(href.clone());
                    } else {
                        self.say("No link on this line.");
                    }
                }
                if let Some(n) = jump.take() {
                    let mut st = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
                    let at = starts.get(n).copied().unwrap_or(0);
                    st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
                    st.store(ctx, id);
                }
                let title = lines.iter().find(|l| l.heading.as_ref().is_some_and(|h| h.0 == 1)).map(|l| l.text.clone()).unwrap_or_else(|| "User guide".into());
                egui::Modal::new(egui::Id::unique("guide")).show(ctx, |ui| {
                    ui.heading(title.as_str());
                    ui.label("H and Shift+H go from heading to heading; Enter on a line with a link follows it; Escape closes.");
                    let mut shown = text.clone();
                    egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                        let r = ui.add(egui::TextEdit::multiline(&mut shown).id(id).desired_width(760.0).desired_rows(24));
                        if *first {
                            r.request_focus();
                            *first = false;
                        }
                        ui.ctx().accesskit_node_builder(r.id, |n| {
                            n.set_label(title.clone());
                            n.set_read_only();
                        });
                    });
                    if ui.button("Close").clicked() {
                        keep = false;
                    }
                });
                if let Some(href) = follow {
                    let file = file.clone();
                    let d_now = std::mem::replace(&mut d, Dialog::Keys { selected: 0, first: false });
                    self.dialog = Some(d_now);
                    let target = self.follow_guide_link(&file, &href);
                    match (target, self.dialog.take()) {
                        (Some(n), Some(Dialog::Guide { file, lines, text, first, .. })) => {
                            let w = Self::guide_line_words(&lines[n]);
                            self.say(w);
                            d = Dialog::Guide { file, lines, text, jump: Some(n), first };
                        }
                        (_, Some(other)) => d = other,
                        (_, None) => keep = false,
                    }
                }
            }
            Dialog::SoundGuide { lesson, lesson_on, answer, heard, played, result, quiz, quiz_result, first } => {
                use crate::soundguide::{LESSONS, QUIZ, guide, lesson as lesson_sound, sounds};
                let mut play: Option<crate::soundguide::Script> = None;
                let mut words: Option<String> = None;
                let list = sounds();
                let title_of = |n: &str| list.iter().find(|s| s.0 == n).map(|s| s.1).unwrap_or("");
                let pick = |n: usize| -> usize {
                    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize).unwrap_or(7);
                    t % n
                };
                egui::Modal::new(egui::Id::unique("sound-guide")).show(ctx, |ui| {
                    ui.heading("Sound guide");
                    egui::ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
                        ui.heading("Lessons");
                        let (name, ltitle, teach, ask, answers) = LESSONS[*lesson];
                        if !*lesson_on {
                            let label = if *lesson > 0 { format!("Carry on with lesson {} of {}", *lesson + 1, LESSONS.len()) } else { "Start the lessons".to_string() };
                            let r = ui.button(label);
                            if *first {
                                r.request_focus();
                                *first = false;
                            }
                            if r.clicked() {
                                *lesson_on = true;
                                *answer = Some(answers[pick(answers.len())].0);
                                *heard = None;
                                *played = false;
                                *first = true; // the Play button takes the focus (the Start button is gone)
                                result.clear();
                                words = Some(format!("Lesson {} of {}: {ltitle}. {teach} Press Play, then answer: {ask}", *lesson + 1, LESSONS.len()));
                            }
                        } else {
                            ui.label(format!("Lesson {} of {}: {ltitle}. {teach}", *lesson + 1, LESSONS.len()));
                            ui.label(ask);
                            // (after a right answer the answer is taken away; Play it again plays
                            // the sound that was heard, not the first answer's)
                            let play_button = ui.button(if *played { "Play it again" } else { "Play" });
                            if play_button.clicked() {
                                let v = answer.or(*heard).unwrap_or(answers[0].0);
                                *heard = Some(v);
                                play = Some(lesson_sound(name, v));
                                *played = true;
                            }
                            // where the focus goes when the button it was on has gone
                            let mut focus_next = false;
                            if *first {
                                if answer.is_none() && *lesson + 1 < LESSONS.len() {
                                    focus_next = true;
                                } else {
                                    play_button.request_focus();
                                }
                                *first = false;
                            }
                            if *played && answer.is_some() {
                                ui.horizontal_wrapped(|ui| {
                                    for (value, said) in answers {
                                        if ui.button(*said).clicked() {
                                            let right = answer.unwrap();
                                            let right_words = answers.iter().find(|a| a.0 == right).map(|a| a.1).unwrap_or("");
                                            if *value == right {
                                                let last = *lesson == LESSONS.len() - 1;
                                                *result = format!("Right: {right_words}.{}", if last { " That was the last lesson. Test yourself, further down, plays mystery sounds; or open a graph and try it there." } else { "" });
                                                *answer = None;
                                                *first = true;
                                            } else {
                                                *result = format!("Not quite. It was: {right_words}. Play it again to hear it, or try another one.");
                                            }
                                            words = Some(result.clone());
                                        }
                                    }
                                });
                            }
                            if !result.is_empty() {
                                ui.label(result.as_str());
                            }
                            ui.horizontal(|ui| {
                                if ui.button("Another one").clicked() {
                                    *answer = Some(answers[pick(answers.len())].0);
                                    *heard = None;
                                    *first = true;
                                    *played = false;
                                    result.clear();
                                    words = Some(format!("Lesson {}, {ltitle}, another one. {ask}", *lesson + 1));
                                }
                                let next = (*lesson + 1 < LESSONS.len()).then(|| ui.button("Next lesson"));
                                if focus_next && let Some(n) = &next {
                                    n.request_focus();
                                }
                                if next.is_some_and(|n| n.clicked()) {
                                    *lesson += 1;
                                    let (_, t, teach, ask, a) = LESSONS[*lesson];
                                    *answer = Some(a[pick(a.len())].0);
                                    *heard = None;
                                    *first = true;
                                    *played = false;
                                    result.clear();
                                    words = Some(format!("Lesson {} of {}: {t}. {teach} Press Play, then answer: {ask}", *lesson + 1, LESSONS.len()));
                                }
                                if *lesson > 0 && ui.button("Previous lesson").clicked() {
                                    *lesson -= 1;
                                    let (_, t, teach, ask, a) = LESSONS[*lesson];
                                    *answer = Some(a[pick(a.len())].0);
                                    *heard = None;
                                    *first = true;
                                    *played = false;
                                    result.clear();
                                    words = Some(format!("Lesson {} of {}: {t}. {teach} Press Play, then answer: {ask}", *lesson + 1, LESSONS.len()));
                                }
                            });
                        }
                        ui.heading("Every sound");
                        ui.label("Points of interest have simple sounds in this version for now; 0.8.2.2's own sounds for them are not made yet.");
                        for (n, t, w) in &list {
                            let r = ui.button(format!("Play: {t}"));
                            if r.gained_focus() {
                                words = Some(format!("Play: {t}. {w}"));
                            }
                            if r.clicked() {
                                play = Some(guide(n));
                            }
                            ui.label(*w);
                        }
                        ui.heading("Test yourself");
                        let mystery = ui.button(if quiz.is_some() || !quiz_result.is_empty() { "Play a new mystery sound" } else { "Play a mystery sound" });
                        if mystery.clicked() {
                            let n = QUIZ[pick(QUIZ.len())];
                            *quiz = Some(n);
                            play = Some(guide(n));
                            *quiz_result = "Which sound was it? Choose below, or play a new one with the same button.".into();
                            words = Some(quiz_result.clone());
                        }
                        if let Some(q) = *quiz {
                            ui.horizontal_wrapped(|ui| {
                                for n in QUIZ {
                                    if ui.button(title_of(n)).clicked() {
                                        *quiz_result = if n == q { format!("Right: {}.", title_of(q)) } else { format!("Not quite: that was {}. Play a new one when you are ready.", title_of(q)) };
                                        play = Some(guide(q));
                                        *quiz = None;
                                        // the answer buttons go: the focus goes back to the mystery sound button
                                        mystery.request_focus();
                                        words = Some(quiz_result.clone());
                                    }
                                }
                            });
                        }
                        if !quiz_result.is_empty() {
                            ui.label(quiz_result.as_str());
                        }
                    });
                    if ui.button("Close").clicked() {
                        keep = false;
                    }
                });
                if let Some(w) = words {
                    self.say(w);
                }
                if let Some(sc) = play {
                    self.play_script(sc);
                }
            }
            Dialog::Keys { selected, first } => {
                let rows: Vec<(String, String)> = menus::listed().into_iter().filter(|(_, k)| !k.is_empty()).collect();
                egui::Modal::new(egui::Id::unique("keys")).show(ctx, |ui| {
                    ui.heading("Keyboard shortcuts");
                    egui::ScrollArea::vertical().max_height(480.0).show(ui, |ui| {
                        for (k, (name, key)) in rows.iter().enumerate() {
                            let r = ui.selectable_label(k == *selected, format!("{name}: {key}"));
                            choice_item(ui, &r, false, k, rows.len());
                            if *first && k == *selected {
                                r.request_focus();
                                r.scroll_to_me(None);
                                *first = false;
                            }
                        }
                    });
                    ui.label("Up and Down read the keys one by one; Escape closes. In graph mode, H lists its keys.");
                    if ui.button("Close").clicked() {
                        keep = false;
                    }
                });
                let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
                if up && *selected > 0 {
                    *selected -= 1;
                    *first = true;
                }
                if down && *selected + 1 < rows.len() {
                    *selected += 1;
                    *first = true;
                }
            }
            Dialog::Settings { first } => {
                let mut changes = serde_json::Map::new();
                egui::Modal::new(egui::Id::unique("settings")).show(ctx, |ui| {
                    ui.heading("Settings");
                    // Four groups, each a group for screen readers too: NVDA says "Reading,
                    // grouping" as Tab goes into it, as in a Windows dialog.
                    let group = |ui: &mut egui::Ui, name: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                        ui.add_space(6.0);
                        ui.scope_builder(egui::UiBuilder::new().accessibility_role(egui::accesskit::Role::Group).accessibility_label(name), |ui| {
                            ui.label(egui::RichText::new(name).strong());
                            add(ui);
                        });
                    };
                    let settings = &self.settings;
                    let on = |name: &str, default: bool| setting_bool(settings, name, default);
                    let mut focus_first = *first;
                    group(ui, "Reading", &mut |ui| {
                        let mut v = on("say_equations", true);
                        let r = ui.checkbox(&mut v, "Say equations when the cursor reaches them");
                        if focus_first {
                            r.request_focus();
                            focus_first = false;
                        }
                        if r.changed() {
                            changes.insert("say_equations".into(), v.into());
                        }
                        let mut v = settings.get("equation_speech").and_then(|v| v.as_str()) != Some("typed");
                        if ui.checkbox(&mut v, "Equations in MathCAT's words (off: as typed)").changed() {
                            changes.insert("equation_speech".into(), if v { "maths" } else { "typed" }.into());
                        }
                        let mut v = on("uia_document", true);
                        if ui.checkbox(&mut v, "NVDA reads equations inside the document, as in Word").changed() {
                            changes.insert("uia_document".into(), v.into());
                        }
                        let mut v = on("status_speaks", true);
                        if ui.checkbox(&mut v, "The status line speaks its messages").changed() {
                            changes.insert("status_speaks".into(), v.into());
                        }
                    });
                    group(ui, "Writing", &mut |ui| {
                        let mut v = on("check_lines_as_typed", false);
                        if ui.checkbox(&mut v, "Check each line as I type").changed() {
                            changes.insert("check_lines_as_typed".into(), v.into());
                        }
                        // (off unless chosen: it is the only time the program goes online)
                        let mut v = on("check_updates", false);
                        if ui.checkbox(&mut v, "Check for a newer version when Math Notebook starts").changed() {
                            changes.insert("check_updates".into(), v.into());
                        }
                    });
                    let tectonic_missing = on("check_readings", true) && !*self.tectonic_found.get_or_insert_with(|| nb_core::text_reader::reading_check::find_tectonic().is_some());
                    group(ui, "PDFs", &mut |ui| {
                        let mut v = on("read_picture_graphs", true);
                        if ui.checkbox(&mut v, "Read graphs in pictures").changed() {
                            changes.insert("read_picture_graphs".into(), v.into());
                        }
                        let mut v = on("check_readings", true);
                        if ui.checkbox(&mut v, "Check each equation by typesetting it again").changed() {
                            changes.insert("check_readings".into(), v.into());
                        }
                        // the typeset check needs Tectonic, which is not part of Math Notebook
                        if tectonic_missing {
                            ui.add(egui::Label::new(TECTONIC_MISSING).sense(egui::Sense::focusable_noninteractive()));
                        }
                    });
                    group(ui, "Graph sound", &mut |ui| {
                        let step = settings.get("step").and_then(|v| v.as_f64()).unwrap_or(0.5);
                        ui.horizontal(|ui| {
                            ui.label("Step:");
                            for s in [0.1, 0.25, 0.5, 1.0] {
                                if ui.radio(step == s, graph::format_number(s)).clicked() {
                                    changes.insert("step".into(), s.into());
                                }
                            }
                        });
                        let speed = settings.get("play_speed_ms").and_then(|v| v.as_u64()).unwrap_or(400);
                        ui.horizontal(|ui| {
                            ui.label("Play speed:");
                            for (ms, name) in [(800, "slow"), (400, "normal"), (250, "fast"), (150, "fastest")] {
                                if ui.radio(speed == ms, name).clicked() {
                                    changes.insert("play_speed_ms".into(), ms.into());
                                }
                            }
                        });
                        let mut v = on("slope_sound", false);
                        if ui.checkbox(&mut v, "Slope sound").changed() {
                            changes.insert("slope_sound".into(), v.into());
                        }
                        let mut v = on("instant_steps", false);
                        if ui.checkbox(&mut v, "Steps sound at once, with no slide").changed() {
                            changes.insert("instant_steps".into(), v.into());
                        }
                    });
                    *first = focus_first;
                    ui.add_space(6.0);
                    if ui.button("Close").clicked() {
                        keep = false;
                    }
                });
                if !changes.is_empty() {
                    match nb_core::settings::save(&serde_json::Value::Object(changes)) {
                        Ok(all) => {
                            self.settings = all;
                            self.engine.step_seconds = self.settings.get("play_speed_ms").and_then(|v| v.as_f64()).unwrap_or(400.0) / 1000.0;
                            self.say("Saved.");
                        }
                        Err(e) => self.say(e),
                    }
                }
            }
            Dialog::Recovery { drafts, selected, first, error } => {
                let mut action: Option<&str> = None;
                egui::Modal::new(egui::Id::unique("recovery")).show(ctx, |ui| {
                    ui.heading("Recover unsaved work");
                    ui.label("Choose a draft. Recovered work opens as an unsaved notebook. Save it to a file with Ctrl+S.");
                    ui.label("Recovery drafts:");
                    for (k, (_, words)) in drafts.iter().enumerate() {
                        let r = ui.selectable_label(k == *selected, words);
                        choice_item(ui, &r, false, k, drafts.len());
                        if *first && k == *selected {
                            r.request_focus();
                            *first = false;
                        }
                        if r.has_focus() {
                            *selected = k;
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                action = Some("recover");
                            }
                        }
                        if r.clicked() {
                            *selected = k;
                        }
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Recover selected draft").clicked() {
                            action = Some("recover");
                        }
                        if ui.button("Keep for later").clicked() {
                            action = Some("later");
                        }
                        if ui.button("Discard selected draft").clicked() {
                            action = Some("discard");
                        }
                    });
                });
                let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
                if up && *selected > 0 {
                    *selected -= 1;
                    *first = true;
                }
                if down && *selected + 1 < drafts.len() {
                    *selected += 1;
                    *first = true;
                }
                match action {
                    Some("later") => keep = false,
                    Some("recover") => {
                        let id = drafts[*selected].0.clone();
                        match self.recover(&id) {
                            Ok(()) => keep = false,
                            Err(_) => *error = "Could not use this recovery draft. Try opening the recovery list again.".into(),
                        }
                    }
                    Some("discard") => {
                        let (id, words) = drafts[*selected].clone();
                        let sure = crate::outside::answer(rfd::MessageDialog::new()
                            .set_title("Math Notebook")
                            .set_description(format!("Discard the recovery draft for {words}?"))
                            .set_buttons(rfd::MessageButtons::YesNo));
                        if sure == rfd::MessageDialogResult::Yes {
                            match self.drafts.discard(&id) {
                                Ok(()) => {
                                    drafts.remove(*selected);
                                    if drafts.is_empty() {
                                        keep = false;
                                        self.say("Recovery draft discarded.");
                                    } else {
                                        *selected = 0;
                                        *first = true;
                                        *error = "Recovery draft discarded.".into();
                                    }
                                }
                                Err(_) => *error = "Could not use this recovery draft. Try opening the recovery list again.".into(),
                            }
                        }
                    }
                    _ => {}
                }
            }
            Dialog::GraphMenu { title, items, selected, first, parents } => {
                // As Windows menus: Right, Enter or Space opens a submenu, Left or Escape goes back
                // to the menu it is in, Enter or Space does a command. Up and Down go round;
                // Home, End and an item's first letter go to it.
                let mut chosen = None;
                // What the teacher locked on THIS graph (graph mode holds only its own graph's
                // locks): such an item stays in the menu, so the arrows still reach it, but it is
                // unavailable (greyed, "unavailable" for NVDA) and Enter or Space does nothing.
                let locked: Vec<bool> = items.iter().map(|(_, k)| self.graph.as_ref().is_some_and(|g| g.locked(*k).is_some())).collect();
                egui::Modal::new(egui::Id::unique("graph-menu")).show(ctx, |ui| {
                    ui.heading(title.as_str());
                    egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                        for (k, (label, key)) in items.iter().enumerate() {
                            let sub = key.opens_menu();
                            let shown = if sub { format!("{label}  \u{25B6}") } else { label.clone() };
                            let text = if locked[k] { egui::RichText::new(shown).color(ui.visuals().weak_text_color()) } else { egui::RichText::new(shown) };
                            let r = ui.selectable_label(k == *selected, text);
                            choice_item(ui, &r, true, k, items.len());
                            if locked[k] {
                                ui.ctx().accesskit_node_builder(r.id, |n| n.set_disabled());
                            }
                            if sub {
                                // (in the name: NVDA then says it whatever its settings)
                                ui.ctx().accesskit_node_builder(r.id, |n| {
                                    n.set_label(format!("{label}, submenu"));
                                    n.set_has_popup(egui::accesskit::HasPopup::Menu);
                                });
                            }
                            if *first && k == *selected {
                                r.request_focus();
                                r.scroll_to_me(None);
                                *first = false;
                            }
                            // (egui makes Enter and Space on the focused item a click)
                            if r.clicked() && !locked[k] {
                                chosen = Some(*key);
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(if parents.is_empty() { "Right arrow opens a submenu (\u{25B6}). Escape closes the menu." } else { "Left arrow or Escape goes back to the menu before." });
                });
                let n = items.len();
                let (up, down, left, right, home, end, letter) = ctx.input(|i| {
                    let letter = i.events.iter().find_map(|e| match e {
                        egui::Event::Text(t) => t.chars().next().filter(|c| c.is_alphanumeric()),
                        _ => None,
                    });
                    (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::Home), i.key_pressed(Key::End), letter)
                });
                let to = if up {
                    Some((*selected + n - 1) % n)
                } else if down {
                    Some((*selected + 1) % n)
                } else if home {
                    Some(0)
                } else if end {
                    Some(n - 1)
                } else {
                    letter.and_then(|c| (1..=n).map(|d| (*selected + d) % n).find(|&k| items[k].0.to_lowercase().starts_with(&c.to_lowercase().to_string())))
                };
                if let Some(k) = to {
                    *selected = k;
                    *first = true;
                }
                if right {
                    match items[*selected].1 {
                        k if k.opens_menu() && !locked[*selected] => chosen = Some(k),
                        _ => *first = true, // (egui moves the focus with the arrows: it stays here)
                    }
                }
                if left && parents.is_empty() {
                    *first = true;
                }
                if (left || escape) && let Some((t, its, at)) = parents.pop() {
                    (*title, *items, *selected, *first) = (t, its, at, true);
                    self.dialog = Some(d);
                    return;
                }
                if let Some(k) = chosen {
                    let mut above = std::mem::take(parents);
                    above.push((title.clone(), items.clone(), items.iter().position(|i| i.1 == k).unwrap_or(*selected)));
                    self.dialog = None;
                    self.graph_key(k);
                    if k.opens_menu()
                        && let Some(Dialog::GraphMenu { parents, .. }) = &mut self.dialog
                    {
                        *parents = above;
                    }
                    if self.dialog.is_some() {
                        return; // the command opened a box of its own (the secant's other x)
                    }
                    keep = false;
                }
            }
            Dialog::Ask { title, prompt, text, first, error } => {
                let mut done = false;
                egui::Modal::new(egui::Id::unique("graph-ask")).show(ctx, |ui| {
                    ui.heading(title.as_str());
                    let l = ui.label(prompt.as_str());
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(200.0)).labelled_by(l.id);
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        done = true;
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            done = true;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
                if done && let Some(g) = self.graph.as_mut() {
                    match g.answer(text, &mut self.engine) {
                        Ok(out) => {
                            keep = false;
                            self.dialog = None;
                            self.graph_outs(out);
                            if self.dialog.is_some() {
                                return;
                            }
                        }
                        Err(e) => {
                            *error = e.clone();
                            self.say(e);
                        }
                    }
                }
            }
            Dialog::StudentGraph { id, has_formula, hide_formula, hide, locks, every, first } => {
                let mut save = false;
                egui::Modal::new(egui::Id::unique("student-graph")).show(ctx, |ui| {
                    ui.heading("Graph for students");
                    ui.label(if *has_formula { "Students always get the graph itself: its shape and sound." } else { "This graph was read from a PDF, so it has no formula to hide." });
                    let r = ui.add_enabled(*has_formula, egui::Checkbox::new(hide_formula, "Hide the formula: students get the curve's points and find the function"));
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    ui.label("Also hide these, for students to find:");
                    for (key, words) in crate::graph::HIDEABLE {
                        let mut on = hide.iter().any(|h| h == key);
                        let mut label = words.to_string();
                        if let Some(c) = label.get_mut(0..1) {
                            c.make_ascii_uppercase();
                        }
                        if ui.checkbox(&mut on, label).changed() {
                            hide.retain(|h| h != key);
                            if on {
                                hide.push(key.to_string());
                            }
                        }
                    }
                    // What students may not do on this graph. Each box says "Lock ..." in full,
                    // since Tab goes from box to box and NVDA does not read the line above them.
                    ui.label("What students may not do on this graph:");
                    for l in crate::locks::ALL {
                        let mut on = locks.has(l);
                        if ui.checkbox(&mut on, l.label()).changed() {
                            *locks = if on { locks.with(l) } else { locks.without(l) };
                        }
                    }
                    ui.checkbox(every, "Use these locks on every graph in this notebook");
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            save = true;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
                if save {
                    keep = false;
                    self.begin_step();
                    let order: Vec<String> = crate::graph::HIDEABLE.iter().map(|(k, _)| k.to_string()).filter(|k| hide.contains(k)).collect();
                    let names: Vec<String> = crate::graph::HIDEABLE.iter().filter(|(k, _)| hide.iter().any(|h| h == k)).map(|(_, w)| w.to_string()).collect();
                    let mut parts: Vec<String> = if *hide_formula { vec!["the formula".into()] } else { vec![] };
                    parts.extend(names);
                    let note = if parts.is_empty() { String::new() } else { format!("{} hidden.", parts.join(", ")) };
                    if let Some((_, g)) = self.nb.graphs.iter_mut().find(|(k, _)| k == id) {
                        g["student"] = serde_json::json!({"hideFormula": *hide_formula, "hide": order});
                    }
                    let lock_value = locks.to_value();
                    for (k, g) in self.nb.graphs.iter_mut() {
                        if (k == id || *every) && g.is_object() {
                            if !g.get("student").is_some_and(|s| s.is_object()) {
                                g["student"] = serde_json::json!({});
                            }
                            g["student"]["locks"] = lock_value.clone();
                        }
                    }
                    let locked_words: Vec<&str> = locks.list().into_iter().map(|l| l.short()).collect();
                    if let Some(b) = self.nb.doc.blocks.iter_mut().find(|b| b.attr("data-graph-id") == Some(id.as_str())) {
                        b.attrs.retain(|(k, _)| k != "data-student-note");
                        if !note.is_empty() {
                            b.attrs.push(("data-student-note".into(), note.clone()));
                        }
                    }
                    self.nb.doc.revision += 1;
                    let mut said = if note.is_empty() { "Students get the whole graph.".to_string() } else { format!("For students: {note}") };
                    if !locked_words.is_empty() {
                        said.push_str(&format!(" Locked{}: {}.", if *every { " on every graph" } else { "" }, locked_words.join(", ")));
                    } else if *every {
                        said.push_str(" No locks on any graph.");
                    }
                    self.say(said);
                }
            }
            Dialog::Spelling { m, to, selected, first } => {
                let mut action: Option<&str> = None;
                let options: Vec<(String, String)> = if m.action == "delete" {
                    vec![(format!("Delete the second \"{}\"", m.word), String::new())]
                } else {
                    m.suggestions.iter().map(|w| (w.clone(), w.clone())).collect()
                };
                let context = self.context_of(m);
                egui::Modal::new(egui::Id::unique("spelling")).show(ctx, |ui| {
                    ui.heading("Spelling");
                    ui.label(Self::describe_mistake(m));
                    ui.label(format!("In: {context}"));
                    ui.label("Suggestions:");
                    if options.is_empty() {
                        ui.label("No suggestions");
                    }
                    for (k, (label, value)) in options.iter().enumerate() {
                        let r = ui.selectable_label(k == *selected, label);
                        choice_item(ui, &r, false, k, options.len());
                        if *first && k == *selected {
                            r.request_focus();
                            *first = false;
                        }
                        if r.has_focus() || r.clicked() {
                            *selected = k;
                            *to = value.clone();
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                action = Some("change");
                            }
                        }
                    }
                    if m.action != "delete" {
                        let l = ui.label("Change to:");
                        let r = ui.add(egui::TextEdit::singleline(to).desired_width(260.0)).labelled_by(l.id);
                        if *first {
                            r.request_focus();
                            *first = false;
                        }
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            action = Some("change");
                        }
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(if m.action == "delete" { "Delete" } else { "Change" }).clicked() {
                            action = Some("change");
                        }
                        if ui.add_enabled(m.action != "delete", egui::Button::new("Change all")).clicked() {
                            action = Some("changeAll");
                        }
                        if ui.button("Ignore").clicked() {
                            action = Some("ignore");
                        }
                        if ui.button("Ignore all").clicked() {
                            action = Some("ignoreAll");
                        }
                        if ui.add_enabled(m.action != "delete", egui::Button::new("Add to dictionary")).clicked() {
                            action = Some("add");
                        }
                        if ui.button("Close").clicked() {
                            action = Some("close");
                        }
                    });
                });
                let (up, down) = ctx.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
                if up && *selected > 0 {
                    *selected -= 1;
                    *first = true;
                }
                if down && *selected + 1 < options.len() {
                    *selected += 1;
                    *first = true;
                }
                if escape || action == Some("close") {
                    // Leaving: back in the document with the word selected.
                    self.set_cursor = Some((m.end, m.start));
                    keep = false;
                } else if let Some(kind) = action {
                    let (mm, tt) = (m.clone(), to.clone());
                    self.dialog = None;
                    self.spell_action(&mm, kind, &tt);
                    if self.dialog.is_some() {
                        return;
                    }
                    keep = false;
                }
            }
            Dialog::Table { cols, rows, header, error, first } => {
                let mut insert = false;
                egui::Modal::new(egui::Id::unique("table")).show(ctx, |ui| {
                    ui.heading("Insert table");
                    let l = ui.label("Number of columns");
                    let r = ui.add(egui::TextEdit::singleline(cols).desired_width(80.0)).labelled_by(l.id);
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    let l2 = ui.label("Number of rows");
                    let r2 = ui.add(egui::TextEdit::singleline(rows).desired_width(80.0)).labelled_by(l2.id);
                    ui.checkbox(header, "First row is a header row");
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
                    }
                    if (r.lost_focus() || r2.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter)) {
                        insert = true;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Insert").clicked() {
                            insert = true;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                    ui.label("In a table, Tab and Shift+Tab move between cells; Tab in the last cell adds a row. Insert, Table adds and deletes rows and columns.");
                });
                if insert {
                    let c = cols.trim().parse::<usize>().ok().filter(|c| (1..=20).contains(c));
                    let r = rows.trim().parse::<usize>().ok().filter(|r| (1..=200).contains(r));
                    match (c, r) {
                        (None, _) => *error = "Columns must be a whole number from 1 to 20.".into(),
                        (_, None) => *error = "Rows must be a whole number from 1 to 200.".into(),
                        (Some(c), Some(r)) => {
                            keep = false;
                            self.begin_step();
                            let line = self.caret_line();
                            let at = self.nb.doc.insert_table(line, r, c, *header);
                            self.set_cursor = Some((at, at));
                            self.say(format!(
                                "Table with {c} {} and {r} {}{}. You are in the first cell. Tab moves to the next cell.",
                                if c == 1 { "column" } else { "columns" },
                                if r == 1 { "row" } else { "rows" },
                                if *header { ", the first row is the header" } else { "" }
                            ));
                        }
                    }
                    if !error.is_empty() {
                        let e = error.clone();
                        self.say(e);
                    }
                }
            }
            Dialog::Interval { eq, main, text, error, first } => {
                let mut ok = false;
                egui::Modal::new(egui::Id::unique("interval")).show(ctx, |ui| {
                    ui.heading("Interval");
                    ui.label(format!("For the equation {main}."));
                    let l = ui.label("Interval for x");
                    let r = ui.add(egui::TextEdit::singleline(text).desired_width(260.0)).labelled_by(l.id);
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        ok = true;
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            ok = true;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                    ui.label("Write where the equation applies, for example [0, 2pi], (0, pi], [0, inf), 0 to 2pi, or 0 < x <= pi. A square bracket includes that end and a round one leaves it out. Leave it empty to take the interval away.");
                });
                if ok {
                    let (e, m, t) = (*eq, main.clone(), text.clone());
                    match self.commit_interval(e, &m, &t) {
                        Ok(()) => keep = false,
                        Err(msg) => {
                            *error = msg.clone();
                            self.say(msg);
                        }
                    }
                }
            }
            Dialog::GraphBox { text, line, error, first } => {
                let mut ok = false;
                egui::Modal::new(egui::Id::unique("graph-box")).show(ctx, |ui| {
                    ui.heading("Graph from equations");
                    let l = ui.label("Functions, one on each line");
                    let r = ui.add(egui::TextEdit::multiline(text).desired_rows(4).desired_width(460.0)).labelled_by(l.id);
                    if *first {
                        r.request_focus();
                        *first = false;
                    }
                    if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.ctrl))) {
                        ok = true;
                        // (Ctrl+Enter also put a new line in the box; it is not a function)
                    }
                    if !error.is_empty() {
                        ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Make the graph").clicked() {
                            ok = true;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                    ui.label("Type each function as plain text or LaTeX, for example y = x^2 on one line and y = 2x + 3 on the next. Enter starts a new line; Control+Enter makes the graph. Tab goes to the two functions in graph mode.");
                });
                if ok {
                    let at = *line;
                    match Self::graph_box_latex(text).and_then(|l| self.put_graph(&l, at, false)) {
                        Ok(()) => keep = false,
                        Err(msg) => {
                            *error = msg.clone();
                            self.say(msg);
                        }
                    }
                }
            }
            Dialog::Convert { .. } => {
                let mut copy = false;
                let mut insert = false;
                let mut changed = false;
                if let Dialog::Convert { input, from, to, output, error, note, first, .. } = &mut d {
                    egui::Modal::new(egui::Id::unique("convert")).show(ctx, |ui| {
                        ui.heading("Convert math");
                        let l = ui.label("Math to convert");
                        let r = ui.add(egui::TextEdit::multiline(input).desired_rows(3).desired_width(520.0)).labelled_by(l.id);
                        if *first {
                            r.request_focus();
                            *first = false;
                        }
                        changed |= r.changed();
                        ui.horizontal(|ui| {
                            ui.label("It is written in:");
                            for (k, name) in ["Find out automatically", "Plain text", "LaTeX", "MathML"].iter().enumerate() {
                                let label = if k == 0 && !note.is_empty() { format!("{name} {note}") } else { name.to_string() };
                                if ui.radio(*from == k, label).clicked() {
                                    *from = k;
                                    changed = true;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Convert to:");
                            for (k, name) in ["LaTeX", "Plain text", "MathML"].iter().enumerate() {
                                if ui.radio(*to == k, *name).clicked() {
                                    *to = k;
                                    changed = true;
                                }
                            }
                        });
                        let l2 = ui.label("Result");
                        let mut shown = output.clone();
                        ui.add(egui::TextEdit::multiline(&mut shown).desired_rows(3).desired_width(520.0).interactive(true)).labelled_by(l2.id);
                        if !error.is_empty() {
                            ui.colored_label(Color32::from_rgb(200, 40, 40), error.as_str());
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Copy result").clicked() {
                                copy = true;
                            }
                            if ui.button("Insert as equation").clicked() {
                                insert = true;
                            }
                            if ui.button("Close").clicked() {
                                keep = false;
                            }
                        });
                        if ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.ctrl) {
                            copy = true;
                        }
                    });
                }
                if changed {
                    Self::run_convert(&mut d);
                    if let Dialog::Convert { error, output, .. } = &d {
                        let said = if error.is_empty() { output.clone() } else { error.clone() };
                        if !said.is_empty() {
                            self.pending_announce = Some((Instant::now() + Duration::from_millis(600), said));
                        }
                    }
                }
                if let Dialog::Convert { output, latex, error, input, .. } = &mut d {
                    if copy {
                        if output.is_empty() {
                            *error = "There is nothing to copy yet.".into();
                        } else if crate::clipboard::write(&crate::html::escape_text(output), output) {
                            self.say("Copied the result.");
                        } else {
                            *error = "Could not copy.".into();
                        }
                    }
                    if insert {
                        if latex.is_empty() {
                            *error = "There is no equation to insert yet.".into();
                        } else {
                            let (l, typed) = (latex.clone(), input.trim().to_string());
                            keep = false;
                            self.begin_step();
                            let (a, b) = self.selection();
                            // beside the equation it came from: after it, not over it
                            let here = self.equation_at_caret();
                            let at = match here {
                                Some(i) if a == b && matches!(&self.nb.doc.atoms[i].kind, AtomKind::Equation { latex, .. } if *latex == typed) => {
                                    let e = self.nb.doc.atoms[i].end();
                                    (e, e)
                                }
                                _ => (a, b),
                            };
                            let (_, end) = self.nb.doc.insert_equation(at.0, at.1, &l, false);
                            self.set_cursor = Some((end, end));
                            self.say(format!("Equation inserted: {}", latex_to_plain(&l)));
                        }
                    }
                }
            }
            Dialog::Message { title, text, first } => {
                egui::Modal::new(egui::Id::unique("message")).show(ctx, |ui| {
                    ui.heading(title.as_str());
                    ui.label(text.as_str());
                    let r = ui.button("OK");
                    if *first {
                        r.request_focus();
                        *first = false;
                        let t = text.clone();
                        self.say(t);
                    }
                    if r.clicked() {
                        keep = false;
                    }
                });
            }
        }
        if escape {
            keep = false;
            self.focus_doc = true;
        }
        if keep {
            self.dialog = Some(d);
        } else {
            self.focus_doc = true;
        }
        if let Some((id, name, items)) = retry {
            self.retry_timed_out(&id, &name, &items);
        }
        if let Some(bytes) = paste_again {
            self.paste_picture(bytes, nb_core::pipeline::PICTURE_RETRY_LIMIT);
        }
        if let Some((bytes, numbers)) = paste_as_is {
            self.insert_picture(&bytes, numbers);
        }
        if let Some(page) = open_page {
            Self::open_web_page(&page);
            self.say("Opening the download page in your browser.");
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
        if self.dialog.is_none() && self.graph.is_none() {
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
        if self.graph.is_none() {
            egui::Panel::top("toolbar").show(ui, |ui| tb_cmds = self.toolbar(ui));
        }
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        for c in tb_cmds {
            self.run(c, &ctx);
        }
        egui::CentralPanel::default().show(ui, |ui| {
            if self.graph.is_some() {
                self.graph_view(ui);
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

/// What a graph's line begins with: "Graph", or "Graph, estimated from the picture".
fn graph_prefix(line: &str) -> String {
    crate::re(r"^[^:]{1,40}:").find(line).map(|m| m.as_str().trim_end_matches(':').to_string()).unwrap_or_else(|| "Graph".into())
}

/// One menu of the graph's menus: its title, its items and the item chosen in it.
type MenuLevel = (String, Vec<(String, GKey)>, usize);

/// One choice in a list (or, with `menu`, in the graph menu), for NVDA: "list item" or "menu
/// item", "3 of 15", and never "toggle button pressed" (egui's selectable label says that, and
/// the choice with the focus is always the selected one, so every one said "pressed").
fn choice_item(ui: &egui::Ui, r: &egui::Response, menu: bool, k: usize, n: usize) {
    use egui::accesskit::Role;
    ui.ctx().accesskit_node_builder(r.id, |b| {
        b.set_role(if menu { Role::MenuItem } else { Role::ListItem });
        b.clear_toggled();
        b.set_position_in_set(k + 1);
        b.set_size_of_set(n);
    });
}
