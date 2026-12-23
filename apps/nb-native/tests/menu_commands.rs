//! Every command of the menus where a document can have the cursor: what it does fits the place,
//! one Undo takes it back, and the parts made at different times work together.
use eframe::egui;
use egui::Key;
use nb_native::app::NotebookApp;
use nb_native::doc::Document;
use nb_native::menus::{Cmd, Entry, menus};
use nb_native::notebook::Notebook;

const ESCAPE_FIRST: &str = "That is for the document. Press Escape to go back to it first.";
const TABLE: &str = "<table><tbody><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></tbody></table>";

struct Window {
    app: NotebookApp,
    ctx: egui::Context,
}

impl Window {
    fn new(html: &str) -> Self {
        let data = std::env::temp_dir().join(format!("nb-menu-commands-{}", std::process::id()));
        // SAFETY: the same values in every test of this program
        unsafe {
            std::env::set_var("MATH_NOTEBOOK_TEST", "1");
            std::env::set_var("MATH_NOTEBOOK_DATA", &data);
        }
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        nb_native::app::set_fonts(&ctx);
        let mut app = NotebookApp::new(None);
        app.use_drafts_folder(data.join("drafts"));
        app.nb.doc = Document::from_html(html);
        let mut w = Window { app, ctx };
        w.frame(vec![]);
        w
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        let mut events = Some(events);
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))),
                events: events.take().unwrap_or_default(),
                ..Default::default()
            };
            let mut out = self.ctx.run_ui(input, |ui| self.app.frame(ui));
            out.textures_delta.clear();
        }
    }

    fn key(&mut self, key: Key, shift: bool, ctrl: bool) {
        let modifiers = egui::Modifiers { shift, ctrl, command: ctrl, ..Default::default() };
        for pressed in [true, false] {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
    }

    /// The command as from the menu; what it said.
    fn run(&mut self, cmd: Cmd) -> String {
        let ctx = self.ctx.clone();
        self.app.run(cmd, &ctx);
        let said = self.app.status().to_string();
        self.frame(vec![]);
        said
    }

    /// The cursor to the start of the line with these words.
    fn go(&mut self, words: &str) {
        let line = (0..self.app.nb.doc.blocks.len()).find(|l| self.app.nb.doc.line_text(*l).contains(words)).unwrap_or_else(|| panic!("no line {words}: {:?}", self.app.nb.doc.text));
        self.app.place_caret(self.app.nb.doc.line_range(line).0);
        self.frame(vec![]);
    }

    fn html(&self) -> String {
        self.app.nb.doc.to_html()
    }

    fn typed(&mut self, text: &str) {
        self.frame(vec![egui::Event::Text(text.into())]);
    }

    /// The cursor to this character of the document, with the text from there to `to` selected.
    fn select(&mut self, from: usize, to: usize) {
        self.app.place_caret(from);
        self.frame(vec![]);
        for _ in from..to {
            self.key(Key::ArrowRight, true, false);
        }
    }

    fn lines(&self) -> Vec<String> {
        self.app.nb.doc.text.split('\n').map(String::from).collect()
    }
}

fn equation(latex: &str) -> String {
    format!(r#"<span class="eq" contenteditable="false" data-latex="{latex}" data-display="false"></span>"#)
}

#[test]
fn no_two_items_of_a_menu_share_a_letter() {
    fn letter(label: &str) -> char {
        label[label.find('&').unwrap_or_else(|| panic!("{label} has no letter")) + 1..].chars().next().unwrap().to_ascii_lowercase()
    }
    fn check(name: &str, entries: &[Entry]) {
        let mut seen: Vec<(char, &str)> = vec![];
        for e in entries {
            let label = match e {
                Entry::Item(label, ..) | Entry::Check(label, _) => *label,
                Entry::Sub(label, inside) => {
                    check(label, inside);
                    *label
                }
                Entry::Sep => continue,
            };
            let c = letter(label);
            if let Some((_, other)) = seen.iter().find(|(x, _)| *x == c) {
                panic!("{name}: {other} and {label} share {c}");
            }
            seen.push((c, label));
        }
    }
    let all = menus();
    for (name, entries) in &all {
        check(name, entries);
    }
    let mut names: Vec<char> = all.iter().map(|(n, _)| letter(n)).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len());
}

#[test]
fn one_word_is_not_words() {
    let mut w = Window::new("<p>Hello</p>");
    assert_eq!(w.run(Cmd::WordCount), "1 word.");
    let mut w = Window::new("<p>Hello there</p>");
    assert_eq!(w.run(Cmd::WordCount), "2 words.");
}

#[test]
fn escape_from_the_equation_copied_down_leaves_the_document_as_it_was() {
    let mut w = Window::new(&format!("<p>{}</p><p>After</p>", equation("y = x^{2}")));
    let before = w.html();
    w.run(Cmd::CopyEquationDown);
    w.key(Key::Escape, false, false);
    assert_eq!(w.html(), before);
    assert_eq!(w.run(Cmd::Undo), "Nothing to undo.");
    // and kept, it is one step
    w.run(Cmd::CopyEquationDown);
    w.key(Key::Enter, false, false);
    assert_eq!(w.lines(), ["y = x^2", "y = x^2", "After"]);
    w.run(Cmd::Undo);
    assert_eq!(w.html(), before);
}

/// What takes a line of its own goes after the table, or it would cut the table in two.
#[test]
fn a_new_line_from_inside_a_table_goes_after_the_table() {
    let html = format!("<p>{}</p><p>Before</p>{}<p>After</p>", equation("y = x^{2}"), TABLE.replace(">a<", &format!(">{}<", equation("y = x + 1"))));
    for cmd in [Cmd::PageBreak, Cmd::AnswerBox, Cmd::DrawGraph, Cmd::ExploreGraph, Cmd::CopyEquationDown] {
        let mut w = Window::new(&html);
        w.go("\tb");
        w.run(cmd);
        w.key(if cmd == Cmd::CopyEquationDown { Key::Enter } else { Key::Escape }, false, false);
        let lines = w.lines();
        assert_eq!(lines[2..4], ["y = x + 1\tb", "c\td"], "{cmd:?}: {lines:?}");
        assert!(lines.len() > 5, "{cmd:?} put nothing in: {lines:?}");
        assert_eq!(w.html().matches("<table>").count(), 1, "{cmd:?}: {}", w.html());
        w.run(Cmd::Undo);
        assert_eq!(w.html(), Document::from_html(&html).to_html(), "{cmd:?}");
    }
}

#[test]
fn a_table_row_or_a_page_break_does_not_become_a_list_item() {
    let html = format!("<p>One</p>{TABLE}<hr class=\"page-break\"><p>End</p>");
    for (place, kind) in [("c\td", "table row"), ("Page break", "page break")] {
        for cmd in [Cmd::BulletList, Cmd::NumberedList, Cmd::Heading1, Cmd::NormalText] {
            let mut w = Window::new(&html);
            let before = w.html();
            w.go(place);
            assert_eq!(w.run(cmd), kind, "{cmd:?}");
            assert_eq!(w.html(), before, "{cmd:?}");
            assert_eq!(w.run(Cmd::Undo), "Nothing to undo.", "{cmd:?} on a {kind}");
        }
    }
}

#[test]
fn in_a_table_a_cell_is_turned_into_an_equation_not_the_row() {
    let mut w = Window::new(&TABLE.replace(">c<", ">x^2<").replace(">d<", ">3x<"));
    w.go("x^2");
    assert_eq!(w.run(Cmd::ToEquation), "Equation.");
    assert_eq!(w.lines(), ["a\tb", "x^2\t3x"]);
    assert_eq!(w.app.nb.doc.equations().count(), 1);
    assert!(w.html().contains("<td>3x</td>"), "{}", w.html());
    // and back
    w.run(Cmd::ToEquation);
    assert_eq!(w.app.nb.doc.equations().count(), 0);
    assert_eq!(w.lines(), ["a\tb", "x^2\t3x"]);
    // several cells selected: they are not one equation
    let row = w.app.nb.doc.line_range(1);
    w.app.place_caret(row.0);
    w.frame(vec![]);
    w.key(Key::End, true, false);
    let before = w.html();
    assert_eq!(w.run(Cmd::ToEquation), "Select inside one cell of the table.");
    assert_eq!(w.html(), before);
}

#[test]
fn rows_left_are_counted_whichever_row_goes() {
    for row in ["a\tb", "c\td"] {
        let mut w = Window::new(&format!("{TABLE}<p>End</p>"));
        w.go(row);
        assert_eq!(w.run(Cmd::TableDeleteRow), "Row deleted. 1 row left.", "{row:?}");
    }
}

/// A row hidden from students stays hidden when the notebook is saved and opened again.
#[test]
fn a_hidden_table_row_is_still_hidden_after_saving() {
    let mut w = Window::new(&format!("{TABLE}<p>End</p>"));
    w.app.nb.teacher = true;
    w.go("c\td");
    w.run(Cmd::HideLine);
    let opened = Notebook::from_json(&w.app.nb.to_json()).unwrap();
    let copy = nb_native::teacher::student_copy(&opened);
    assert_eq!(copy.doc.text, "a\tb\nEnd");
    // what a row had from elsewhere is kept too
    let html = r#"<table><tr class="odd"><td>a</td></tr></table>"#;
    assert_eq!(Document::from_html(html).to_html(), html);
}

#[test]
fn several_hidden_lines_are_they() {
    let mut w = Window::new("<p>One</p><p>Two</p>");
    w.app.nb.teacher = true;
    w.go("One");
    assert_eq!(w.run(Cmd::HideLine), "This line hidden from students: it is left out of the student copy.");
    w.run(Cmd::Undo);
    w.select(0, 5);
    assert_eq!(w.run(Cmd::HideLine), "2 lines hidden from students: they are left out of the student copy.");
}

/// Shift+Down selects a line and its end: the line after it is not selected.
#[test]
fn a_line_selected_with_shift_down_is_one_line() {
    for cmd in [Cmd::HideLine, Cmd::Heading1, Cmd::BulletList] {
        let mut w = Window::new("<p>One</p><p>Two</p>");
        w.app.nb.teacher = true;
        w.go("One");
        w.key(Key::ArrowDown, true, false);
        w.run(cmd);
        assert!(w.html().ends_with("<p>Two</p>") && !w.html().starts_with("<p>One"), "{cmd:?}: {}", w.html());
    }
}

#[test]
fn headings_and_lists_are_for_every_selected_line() {
    let html = format!("<p>One</p><p>Two</p>{TABLE}<p>End</p>");
    for (cmd, words, want) in [
        (Cmd::Heading2, "3 lines: heading level 2", format!("<h2>One</h2><h2>Two</h2>{TABLE}<h2>End</h2>")),
        (Cmd::BulletList, "3 lines: bullet", format!("<ul><li>One</li><li>Two</li></ul>{TABLE}<ul><li>End</li></ul>")),
    ] {
        let mut w = Window::new(&html);
        let all = w.app.nb.doc.char_count();
        w.select(0, all);
        assert_eq!(w.run(cmd), words);
        assert_eq!(w.html(), want);
        w.run(Cmd::Undo);
        assert_eq!(w.html(), html);
    }
    // a list with one line that is not in it yet: that line joins; all in it: the list ends
    let mut w = Window::new("<ul><li>One</li></ul><p>Two</p>");
    w.select(0, 7);
    assert_eq!(w.run(Cmd::BulletList), "bullet");
    assert_eq!(w.html(), "<ul><li>One</li><li>Two</li></ul>");
    assert_eq!(w.run(Cmd::BulletList), "2 lines: not a list item.");
    assert_eq!(w.html(), "<p>One</p><p>Two</p>");
}

/// One blank for two cells would take a cell out of the student's table.
#[test]
fn words_are_hidden_within_one_cell() {
    let mut w = Window::new(TABLE);
    w.app.nb.teacher = true;
    w.select(0, 3);
    assert_eq!(w.run(Cmd::HideWords), "Select words within one cell; to hide the whole row, use Hide this line from students.");
    assert_eq!(w.html(), TABLE);
}

/// In graph mode what would change the document, which is not on the screen, waits for Escape;
/// the teacher's choices for a graph too, or the open graph would write over them.
#[test]
fn graph_mode_leaves_the_document_behind_alone() {
    let mut w = Window::new(&format!("<p>{}</p>", equation("y = x^{2} - 4")));
    w.app.nb.teacher = true;
    w.key(Key::G, false, true);
    assert!(w.app.graph_mode().is_some());
    let before = w.html();
    for cmd in [Cmd::DrawGraph, Cmd::GraphWords, Cmd::GraphWordsAll, Cmd::Interval, Cmd::StudentGraph, Cmd::GraphFromClipboard, Cmd::ImportPdf, Cmd::ImportTex, Cmd::ImportAny, Cmd::SearchPdfs] {
        assert_eq!(w.run(cmd), ESCAPE_FIRST, "{cmd:?}");
        assert_eq!(w.html(), before, "{cmd:?}");
        assert!(w.app.graph_mode().is_some(), "{cmd:?}");
    }
}

/// Every command of the menus, in every kind of place.
#[test]
fn every_command_can_be_taken_back_and_saved() {
    fn all(entries: &[Entry], out: &mut Vec<Cmd>) {
        for e in entries {
            match e {
                Entry::Item(_, _, c) | Entry::Check(_, c) => out.push(*c),
                Entry::Sub(_, inside) => all(inside, out),
                Entry::Sep => {}
            }
        }
    }
    let mut cmds = vec![];
    for (_, entries) in menus() {
        all(&entries, &mut cmds);
    }
    // (these are about the whole notebook, or are Undo itself)
    cmds.retain(|c| !matches!(c, Cmd::New | Cmd::Exit | Cmd::Undo | Cmd::Redo | Cmd::StudentPreview));
    let html = format!(
        "<h1>Head</h1><p>Some text</p><p>So {} is it</p><p class=\"eq-line\">{}</p><ul><li>item</li></ul>{}<hr class=\"page-break\"><p></p><p>Last</p>",
        equation("x^{2}"),
        equation("y = 2x"),
        TABLE.replace(">b<", &format!(">{}<", equation("z = 1")))
    );
    let mut wrong = vec![];
    for place in ["Head", "Some text", "So ", "y = 2x", "item", "z = 1", "c\td", "Page break", "Last"] {
        let mut w = Window::new(&html);
        w.app.nb.teacher = true;
        for &cmd in &cmds {
            w.app.nb.doc = Document::from_html(&html);
            w.app.nb.teacher = true;
            w.frame(vec![]);
            w.go(place);
            let before = w.html();
            while w.run(Cmd::Undo) != "Nothing to undo." {}
            w.app.nb.doc = Document::from_html(&html);
            w.go(place);
            w.run(cmd);
            for _ in 0..3 {
                w.key(Key::Escape, false, false); // out of a box, or of the graph
            }
            let after = w.html();
            if Document::from_html(&after).to_html() != after {
                wrong.push(format!("{cmd:?} at {place:?} is not opened as it was saved: {after}"));
            }
            let undone = w.run(Cmd::Undo);
            if after == before && undone != "Nothing to undo." && !matches!(cmd, Cmd::Bold | Cmd::Italic | Cmd::Underline) {
                wrong.push(format!("{cmd:?} at {place:?} changed nothing, but there is something to undo"));
            }
            if after != before && w.html() != before {
                wrong.push(format!("{cmd:?} at {place:?} is not taken back by one Undo"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What the teacher hid stays hidden when it is turned into text and back, or into an equation.
#[test]
fn hidden_words_stay_hidden_as_an_equation() {
    let students = |w: &Window| nb_native::teacher::student_copy(&w.app.nb).doc.text;
    for turn in [Cmd::ToPlainText, Cmd::ToLatexText, Cmd::ToEquation] {
        let mut w = Window::new(&format!("<p>So {} it is</p>", equation("x = 4")));
        w.app.nb.teacher = true;
        w.select(3, 4);
        w.run(Cmd::HideWords);
        w.app.place_caret(4);
        w.frame(vec![]);
        w.run(turn);
        assert_eq!(students(&w), "So ______ it is", "{turn:?}");
        assert_eq!(w.run(Cmd::ToEquation), "Equation.", "{turn:?}");
        assert_eq!(students(&w), "So ______ it is", "{turn:?}: {}", w.html());
    }
    // part of what becomes the equation was hidden: all of it is, as a selection that cuts one
    let mut w = Window::new("<p>x = 4</p>");
    w.app.nb.teacher = true;
    w.select(4, 5);
    w.run(Cmd::HideWords);
    w.go("x = 4");
    assert_eq!(w.run(Cmd::ToEquation), "Equation.");
    assert_eq!(students(&w), "______", "{}", w.html());
    // bold stays bold
    let mut w = Window::new("<p>a <strong>big x^2</strong></p>");
    w.select(6, 9);
    w.run(Cmd::ToEquation);
    assert!(w.html().starts_with("<p>a <strong>big <span class=\"eq\"") && w.html().ends_with("</span></strong></p>"), "{}", w.html());
}

/// "Bold off" is true of the next letter typed, wherever it is said.
#[test]
fn bold_off_is_off() {
    for (key, tag, name) in [(Key::B, "strong", "Bold"), (Key::I, "em", "Italic"), (Key::U, "u", "Underline")] {
        let (on, off) = (format!("{name} on"), format!("{name} off"));
        let mut w = Window::new("<p></p>");
        for (says, text) in [(&on, "one"), (&off, " two"), (&on, " three")] {
            w.key(key, false, true);
            assert_eq!(w.app.status(), says.as_str());
            w.typed(text);
        }
        assert_eq!(w.html(), format!("<p><{tag}>one</{tag}> two<{tag}> three</{tag}></p>"));
        // on and off again with nothing typed between
        let mut w = Window::new("<p>a</p>");
        w.key(key, false, true);
        w.key(key, false, true);
        assert_eq!(w.app.status(), off);
        w.typed("b");
        assert_eq!(w.html(), "<p>ba</p>");
        // in the middle of it, off and on again
        let mut w = Window::new(&format!("<p>x<{tag}>abcd</{tag}></p>"));
        w.app.place_caret(3);
        w.frame(vec![]);
        w.key(key, false, true);
        assert_eq!(w.app.status(), off);
        w.typed("-");
        assert_eq!(w.html(), format!("<p>x<{tag}>ab</{tag}>-<{tag}>cd</{tag}></p>"));
        w.app.place_caret(3);
        w.frame(vec![]);
        w.key(key, false, true);
        w.key(key, false, true);
        assert_eq!(w.app.status(), on);
        w.typed("+");
        assert_eq!(w.html(), format!("<p>x<{tag}>ab+</{tag}>-<{tag}>cd</{tag}></p>"));
        // a selection that has it only at its start: all of it gets it
        let mut w = Window::new(&format!("<p><{tag}>ab</{tag}>cd</p>"));
        w.select(0, 4);
        assert_eq!(w.run(if tag == "strong" { Cmd::Bold } else if tag == "em" { Cmd::Italic } else { Cmd::Underline }), on);
    }
}

#[test]
fn two_lines_are_not_one_equation() {
    let mut w = Window::new("<p>x^2</p><p>3x</p>");
    w.select(0, 6);
    let before = w.html();
    assert_eq!(w.run(Cmd::ToEquation), "Select inside one line.");
    assert_eq!(w.html(), before);
}

#[test]
fn a_table_from_inside_a_table_goes_after_it() {
    let mut w = Window::new(&format!("{TABLE}<p>End</p>"));
    w.go("a\tb");
    w.run(Cmd::InsertTable);
    w.key(Key::Enter, false, false);
    assert_eq!(w.lines()[..3], ["a\tb", "c\td", "\t"], "{}", w.html());
    assert_eq!(w.html().matches("<table>").count(), 2, "{}", w.html());
}

/// Typing in a table changes the words of its cells; its rows and columns stay.
#[test]
fn typing_keeps_a_table_whole() {
    let html = format!("<p>Top</p>{TABLE}<p>End</p>");
    const CELLS: &str = "The cells of a table stay apart. Format, Table deletes a column.";
    const ROWS: &str = "The rows of a table stay apart. Format, Table deletes a row.";
    // (Top, a tab b, c tab d, End: the characters are counted from 0)
    for (at, key, words) in [
        (6, Key::Backspace, CELLS),
        (5, Key::Delete, CELLS),
        (8, Key::Backspace, ROWS),
        (7, Key::Delete, ROWS),
        (4, Key::Backspace, ROWS),
        (3, Key::Delete, ROWS),
        (11, Key::Delete, ROWS),
        (12, Key::Backspace, ROWS),
    ] {
        let mut w = Window::new(&html);
        let before = w.html();
        w.app.place_caret(at);
        w.frame(vec![]);
        w.key(key, false, false);
        assert_eq!(w.html(), before, "{key:?} at {at}");
        assert_eq!(w.app.status(), words, "{key:?} at {at}");
        assert_eq!(w.app.caret_and_anchor(), (at, at), "{key:?} at {at}: the cursor stays");
    }
    // Enter: a whole row below
    for at in [4, 5, 6, 7] {
        let mut w = Window::new(&html);
        w.app.place_caret(at);
        w.frame(vec![]);
        w.key(Key::Enter, false, false);
        assert_eq!(w.app.status(), "Row added below; you are in row 2.");
        assert_eq!(w.lines(), ["Top", "a\tb", "\t", "c\td", "End"], "Enter at {at}");
    }
    // Shift+Enter is still "copy the equation above down"
    let mut w = Window::new(&html.replace("Top", &equation("x = 1")));
    w.go("a\tb");
    w.key(Key::Enter, true, false);
    w.key(Key::Enter, false, false);
    assert_eq!(w.lines(), ["x = 1", "a\tb", "c\td", "x = 1", "End"]);
    // cells selected: their words go, or are typed over
    let mut w = Window::new(&html);
    w.select(4, 7);
    w.key(Key::Delete, false, false);
    assert_eq!(w.lines(), ["Top", "\t", "c\td", "End"]);
    let mut w = Window::new(&html);
    w.select(4, 7);
    w.typed("z");
    assert_eq!(w.lines(), ["Top", "z\t", "c\td", "End"]);
    // whole rows selected: they go
    let mut w = Window::new(&html);
    w.select(4, 8);
    w.key(Key::Delete, false, false);
    assert_eq!(w.lines(), ["Top", "c\td", "End"]);
    let mut w = Window::new(&html);
    w.select(4, 11);
    w.key(Key::Delete, false, false);
    assert_eq!(w.html(), "<p>Top</p><p><br></p><p>End</p>");
    // an empty line beside the table can go
    let mut w = Window::new(&format!("{TABLE}<p></p><p>End</p>"));
    w.app.place_caret(8);
    w.frame(vec![]);
    w.key(Key::Backspace, false, false);
    assert_eq!(w.lines(), ["a\tb", "c\td", "End"]);
    assert_eq!(w.html().matches("<tr>").count(), 2, "{}", w.html());
    // everything selected
    let mut w = Window::new(TABLE);
    w.select(0, 7);
    w.key(Key::Delete, false, false);
    assert_eq!(w.html(), "<p><br></p>");
}
