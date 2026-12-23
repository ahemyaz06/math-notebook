//! The dialog boxes. One is open at a time (`NotebookApp::dialog`), and it is drawn again at every
//! frame, over the document. Each box is a function in a file of this folder; what a box holds
//! between frames (its text, the item chosen) is in its `Dialog` variant below.
use super::*;

mod ask;
mod convert;
mod diagram_box;
mod equation;
mod find;
mod graph_box;
mod graph_menu;
mod guide;
mod headings;
mod interval;
mod messages;
mod recovery;
mod search;
mod settings;
mod shortcuts;
mod sound_guide;
mod spelling_box;
mod student_graph;
mod table;

pub(super) enum Dialog {
    Equation { text: String, editing: Option<usize>, below: Option<usize>, error: String, first: bool },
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
    /// Insert > Graph of vertices and edges, and Ctrl+E on one: what is typed, the line a new one
    /// goes under, and the graph being changed.
    DiagramBox { text: String, line: usize, changing: Option<String>, error: String, first: bool },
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

/// One frame of the open box: what it is given, and what it leaves for `dialogs` to do once it is
/// drawn. (A box cannot do these itself while its own texts are borrowed for drawing.)
struct Turn<'a> {
    ctx: &'a egui::Context,
    /// Escape was pressed: the box closes, whatever `keep` says.
    escape: bool,
    /// The box stays open.
    keep: bool,
    /// The box has already closed itself or opened another: nothing more to do.
    settled: bool,
    /// Pictures of a PDF to read again: (PDF id, its name, the pictures).
    retry: Option<(String, String, Vec<(u64, i64, String)>)>,
    paste_again: Option<Vec<u8>>,
    paste_as_is: Option<(Vec<u8>, serde_json::Value)>,
    /// A web page to open.
    open_page: Option<String>,
}

impl NotebookApp {
    /// Draws the open box, if there is one, and does what was chosen in it.
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        // The box is taken out while it is drawn, so its function can use the whole program too.
        let Some(mut d) = self.dialog.take() else { return };
        let escape = ctx.input(|i| i.key_pressed(Key::Escape));
        let mut turn = Turn { ctx, escape, keep: true, settled: false, retry: None, paste_again: None, paste_as_is: None, open_page: None };
        match &d {
            Dialog::Update { .. } => self.update_box(&mut d, &mut turn),
            Dialog::PasteTimedOut { .. } => self.paste_timed_out_box(&mut d, &mut turn),
            Dialog::TimedOut { .. } => self.timed_out_box(&mut d, &mut turn),
            Dialog::Equation { .. } => self.equation_box(&mut d, &mut turn),
            Dialog::Find { .. } => self.find_box(&mut d, &mut turn),
            Dialog::Search { .. } => self.search_box(&mut d, &mut turn),
            Dialog::Headings { .. } => self.headings_box(&mut d, &mut turn),
            Dialog::Guide { .. } => self.guide_box(&mut d, &mut turn),
            Dialog::SoundGuide { .. } => self.sound_guide_box(&mut d, &mut turn),
            Dialog::Keys { .. } => self.shortcuts_box(&mut d, &mut turn),
            Dialog::Settings { .. } => self.settings_box(&mut d, &mut turn),
            Dialog::Recovery { .. } => self.recovery_box(&mut d, &mut turn),
            Dialog::GraphMenu { .. } => self.graph_menu_box(&mut d, &mut turn),
            Dialog::Ask { .. } => self.ask_box(&mut d, &mut turn),
            Dialog::StudentGraph { .. } => self.student_graph_box(&mut d, &mut turn),
            Dialog::Spelling { .. } => self.spelling_box(&mut d, &mut turn),
            Dialog::Table { .. } => self.table_box(&mut d, &mut turn),
            Dialog::Interval { .. } => self.interval_box(&mut d, &mut turn),
            Dialog::GraphBox { .. } => self.graph_box(&mut d, &mut turn),
            Dialog::DiagramBox { .. } => self.diagram_box(&mut d, &mut turn),
            Dialog::Convert { .. } => self.convert_box(&mut d, &mut turn),
            Dialog::Message { .. } => self.message_box(&mut d, &mut turn),
        }
        if turn.settled {
            return;
        }
        if turn.keep && !turn.escape {
            self.dialog = Some(d);
        } else {
            self.focus_doc = true;
        }
        if let Some((id, name, items)) = turn.retry {
            self.retry_timed_out(&id, &name, &items);
        }
        if let Some(bytes) = turn.paste_again {
            self.paste_picture(bytes, nb_core::pipeline::PICTURE_RETRY_LIMIT);
        }
        if let Some((bytes, numbers)) = turn.paste_as_is {
            self.insert_picture(&bytes, numbers);
        }
        if let Some(page) = turn.open_page {
            Self::open_web_page(&page);
            self.say("Opening the download page in your browser.");
        }
    }
}

/// One menu of the graph's menus: its title, its items and the item chosen in it.
pub(super) type MenuLevel = (String, Vec<(String, GKey)>, usize);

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
