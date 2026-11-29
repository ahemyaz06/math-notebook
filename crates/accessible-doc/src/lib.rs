//! # accessible-doc
//!
//! A text document that screen readers can read, for any Win32 window, through Microsoft UI
//! Automation (the interface NVDA, Narrator and JAWS use for documents in Windows programs).
//!
//! You give it what the document contains: its text, its headings, the selection, and **embedded
//! objects** (equations, images, links) that sit in the text with a spoken name. It gives screen
//! readers a document with a text pattern (moving by character, word, line, paragraph), the
//! objects as child elements, headings as styles, and the events they listen for.
//!
//! ## Maths for NVDA
//! UI Automation has no standard way to carry maths. NVDA reads maths in a UI Automation
//! document in one case: a document that identifies itself as a Microsoft Word document
//! (AutomationId starting `UIA_AutomationId_Word_Content`) whose equations carry Word's
//! `Word.MathML` property. NVDA then speaks each equation with MathCAT inside the text, as in
//! Word. [`Options::word_compatible_math`] turns this on. Other screen readers read an
//! equation's [`Object::name`] (for example MathCAT's words, made by the program).
//!
//! [`Options::mathml_property`] also gives each equation's MathML as a property of the library's
//! own, `MathNotebook.MathML` ([`MATHML_PROPERTY_GUID`]), which does not depend on looking like
//! Word. An NVDA add-on (such as Math Notebook's) reads it and hands it to NVDA's maths support.
//! It is off by default; both properties can be given at once.
//!
//! ## Using it
//! ```ignore
//! let doc = AccessibleDocument::new(hwnd, Options::default(), Arc::new(MyLayout), Arc::new(MyActions));
//! doc.update(Content { text: "x squared".into(), ..Default::default() });
//! // in the window procedure:
//! if msg == WM_GETOBJECT { if let Some(r) = doc.handle_get_object(wparam, lparam) { return r; } }
//! ```
//! The window must hold the keyboard focus while the document is being edited; call
//! [`AccessibleDocument::set_focused`] when it gains or loses it.
//!
//! Positions everywhere are indexes into the text's characters (Rust `char`s), not bytes.
//!
//! ## Labels
//! Any stretch of the text can be given a name, and a description, with
//! [`AccessibleDocument::set_label`]: a word, a range, a whole paragraph, or an empty paragraph
//! (an empty range). Labels can be added, changed and removed at any time
//! ([`AccessibleDocument::remove_label`], [`AccessibleDocument::clear_labels`]); they stay
//! across [`AccessibleDocument::update`], and the program keeps their ranges right after edits.
//! Each label is a child element of the document (a Group, with the name and the description).
//! A label on an empty paragraph is read as that paragraph's text instead: the paragraph says
//! the label's name where it would say "blank" (its element is then a Text element).
//!
//! ## Tables
//! [`Content::tables`] gives the tables, each as its cells' ranges row by row ([`Table`]).
//! Screen readers get a table element and cell elements with their rows and columns (UI
//! Automation's Grid and GridItem patterns), as in Word.
//!
//! ## Formatting, spelling and language
//! [`Content::spans`] says how stretches of the text look and what they are: bold, italic,
//! underlined, struck through, raised or lowered, their font, size and colours, their language,
//! and whether a spelling or grammar checker marked them ([`Span`], [`Style`]). Spans may overlap.
//! Screen readers get them as text attributes: NVDA reports them with NVDA+F and with its
//! document formatting settings, says "spelling error" on a marked word, and reads a stretch in
//! another language with that language's voice. A content without spans claims nothing.
//!
//! ## Links
//! A [`ObjectKind::Link`] object is a link over its characters: a screen reader says "link" on
//! entering it, finds it with its links key (K in NVDA's browse mode) and in its list of links,
//! and can activate it, which calls [`Actions::activate`]. An [`ObjectKind::Image`] object is
//! a picture, said by its name.
//!
//! Objects must not overlap. One that overlaps an earlier one, or lies inside it, is not given
//! to screen readers as an element of its own; its characters are still read as text.
//!
//! ## Saying something
//! [`AccessibleDocument::announce`] has the screen reader say a message ("Saved", "3 results").

pub mod text;
#[cfg(windows)]
mod provider;

use std::ops::Range;

/// A text unit, as UI Automation names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Character,
    Format,
    Word,
    Line,
    Paragraph,
    Page,
    Document,
}

/// What an embedded object is.
#[derive(Clone, Debug, PartialEq)]
pub enum ObjectKind {
    /// An equation, with its MathML (`<math>…</math>`).
    Math { mathml: String },
    /// A picture, said by its [`Object::name`]; one placeholder character is enough for it in
    /// the text. In Word-compatible mode NVDA says the name itself. Otherwise the name is read
    /// in place of the picture's characters.
    Image,
    /// A link over its characters, which are its text. It can be activated
    /// ([`Actions::activate`]).
    Link { url: String },
    /// Anything else, with a UI Automation control type id (UIA_*ControlTypeId).
    Other { control_type: i32 },
}

/// Something that sits in the text: its characters, what it is, and the words a screen reader
/// says for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub range: Range<usize>,
    pub kind: ObjectKind,
    pub name: String,
}

/// A name, and a description, for a stretch of the text (see "Labels" above).
///
/// `range` is in the same positions as [`Content`] and [`Object`]: indexes into the text's
/// characters. An empty range names the paragraph it is in when that paragraph is empty (a
/// screen reader finds it on that paragraph's line break). `description` may be empty.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Label {
    pub range: Range<usize>,
    pub name: String,
    pub description: String,
}

/// How a stretch of the text looks and what it is. Everything is off or unset by default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    /// Raised above the line (an exponent typed as text).
    pub superscript: bool,
    /// Lowered below the line.
    pub subscript: bool,
    /// The font's name ("Cambria").
    pub font: Option<String>,
    /// The font's size in points.
    pub size: Option<f64>,
    /// The text's colour, as 0xRRGGBB.
    pub color: Option<u32>,
    /// The colour behind the text, as 0xRRGGBB.
    pub background: Option<u32>,
    /// The language, as a locale name ("fr-FR", "de", "en-GB"). A screen reader can change its
    /// voice for it.
    pub language: Option<String>,
    /// A spelling checker marked this stretch.
    pub spelling_error: bool,
    /// A grammar checker marked this stretch.
    pub grammar_error: bool,
}

impl Style {
    /// Lays `over` on top of this style: what `over` turns on is on, and a value `over` sets
    /// (font, size, colours, language) replaces this one's.
    pub fn lay_over(&mut self, over: &Style) {
        self.bold |= over.bold;
        self.italic |= over.italic;
        self.underline |= over.underline;
        self.strikethrough |= over.strikethrough;
        self.superscript |= over.superscript;
        self.subscript |= over.subscript;
        self.spelling_error |= over.spelling_error;
        self.grammar_error |= over.grammar_error;
        if over.font.is_some() {
            self.font = over.font.clone();
        }
        if over.size.is_some() {
            self.size = over.size;
        }
        if over.color.is_some() {
            self.color = over.color;
        }
        if over.background.is_some() {
            self.background = over.background;
        }
        if over.language.is_some() {
            self.language = over.language.clone();
        }
    }
}

/// A style over a stretch of the text. `range` is in the same positions as [`Content`] and
/// [`Object`]: indexes into the text's characters.
///
/// Spans may overlap; where they do, their styles are laid on top of each other in the order
/// given (see [`Style::lay_over`]). A span over the whole text, given first, sets what holds
/// everywhere (the document's language, its font).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
}

/// A heading: the paragraph (counted from 0) and its level (1 to 9).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heading {
    pub paragraph: usize,
    pub level: u8,
}

/// A table: its cells, row by row, each the range of its own text (without whatever separates
/// the cells in the text, such as a tab, and without the line break that ends a row). An empty
/// cell is an empty range at its place. Rows may have different numbers of cells; the table has
/// as many columns as its longest row.
///
/// A screen reader gets a table element (its rows and columns) with one cell element for each
/// cell (its row and column), and a range of text inside a cell knows that cell: NVDA says "table
/// with 3 rows and 2 columns" on coming into it, "row 2, column 1" on each cell, and "out of
/// table" on leaving it, as in Word. Objects (equations) inside a cell are that cell's children.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub rows: Vec<Vec<Range<usize>>>,
}

/// Everything the document contains at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    /// The text; "\n" ends a paragraph.
    pub text: String,
    pub objects: Vec<Object>,
    pub headings: Vec<Heading>,
    /// The selection; an empty range is the caret.
    pub selection: Range<usize>,
    /// Formatting, spelling marks and languages over stretches of the text. Empty: nothing is
    /// said about formatting at all (a screen reader is told "not supported", not "not bold").
    pub spans: Vec<Span>,
    /// The tables, in the order of the text. Tables must not overlap each other.
    pub tables: Vec<Table>,
}

/// A rectangle in screen pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// Where things are on the screen. Screen readers use it to show the place (magnifiers,
/// a sighted helper following along) and to find text under the mouse.
pub trait Layout: Send + Sync {
    /// The whole document's box on the screen.
    fn bounds(&self) -> Rect;
    /// The box of character `index` (the caret's place at the end).
    fn char_rect(&self, index: usize) -> Rect;
    /// The character at a point on the screen.
    fn index_at(&self, x: f64, y: f64) -> Option<usize>;
    /// Where each visual line starts, when lines wrap. None: each paragraph is one line.
    fn line_starts(&self) -> Option<Vec<usize>> {
        None
    }
}

/// What a screen reader may ask the program to do.
pub trait Actions: Send + Sync {
    /// Select this range (or put the caret there, for an empty range).
    fn select(&self, range: Range<usize>);
    /// Scroll so this range can be seen.
    fn scroll_into_view(&self, _range: Range<usize>) {}
    /// Give the document the keyboard focus.
    fn focus(&self) {}
    /// Activate object `object` (its index in [`Content::objects`]): a screen reader's user
    /// pressed Enter on a link. Like the others, this is called while UI Automation waits for
    /// the answer: note what was asked and do the work afterwards (do not open a dialog here).
    fn activate(&self, _object: usize) {}
}

/// How the document presents itself.
#[derive(Clone, Debug)]
pub struct Options {
    /// The document's accessible name ("Document", or the file name).
    pub name: String,
    /// Its AutomationId (an identifier for scripts and tests).
    pub automation_id: String,
    /// Present the document so NVDA reads equations with MathCAT (see the crate documentation).
    pub word_compatible_math: bool,
    /// The plain text of a range that starts at an object leaves out that object's own
    /// characters. Off by default: tested by ear with NVDA 2026.3.1, NVDA then says "blank" for
    /// a word or character that is all equation and does not speak the maths at all. With it
    /// off (as in Word), moving by word onto an equation says its maths and then its typed form,
    /// and arriving on its first character says the maths and then that character; reading by
    /// line says only the maths.
    pub hide_object_text_at_start: bool,
    /// A one-character range on an object's first character has that object as its child, so a
    /// screen reader moving by character says the whole object there (NVDA: the maths, then
    /// the character). On by default, as it was. Off: moving by character gives just the
    /// character; ranges of more than one character (a line, a word) still have the object.
    pub object_on_its_first_character: bool,
    /// A range that holds a whole equation, and is longer than one character, reads one space
    /// in place of the equation's typed form. A range inside the equation (a character of it)
    /// still reads its characters as they are.
    ///
    /// The end of an equation that wrapped onto this line (a range that starts inside the
    /// equation and goes on past its end) reads as one space too: the equation was said on the
    /// line it starts on.
    ///
    /// What it is for: NVDA moving by word (Ctrl+Left, Ctrl+Right) says an equation's maths and
    /// then its typed form as well, as it does in Word (it leaves the typed form out only when
    /// reading by line). An equation is one word, so with this on the word's text is the space,
    /// and the maths is all that is left to say. Moving by character still reads the typed form.
    ///
    /// Heard with NVDA 2026.3.1 (2026-11-29): by word the maths once, by character the typed
    /// characters. Off by default, because it needs a maths reader to be there (NVDA 2026 has
    /// MathCAT built in): without one, an equation read by line or by word would be silent.
    pub math_text_only_in_pieces: bool,
    /// A screen reader's questions are answered on whichever thread they arrive on, not only on
    /// the window's own thread.
    ///
    /// Why: a screen reader asks one question at a time and waits for each answer. With this
    /// off, every question waits until the window's thread is free, and a thread that is busy
    /// drawing (a toolkit that redraws after each key, and waits for the screen's refresh) lets
    /// each one wait. Measured in Math Notebook, 2026-11-29: the caret moved 1.5 ms after the
    /// key, and NVDA's next question was answered about 115 ms later. With this on, the answer
    /// does not wait for the drawing.
    ///
    /// What it asks of the program: `Layout` and `Actions` are then called from other threads
    /// (they are `Send + Sync` for this), so they must take what they need from behind a lock,
    /// and `Actions` must only note what was asked. Off by default.
    pub answer_on_any_thread: bool,
    pub read_only: bool,
    /// Also give each equation's MathML as the library's own UI Automation property,
    /// `MathNotebook.MathML` ([`MATHML_PROPERTY_GUID`], a string), for screen-reader add-ons that
    /// read it. Independent of `word_compatible_math`. Off by default.
    pub mathml_property: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { name: "Document".into(), automation_id: "Document".into(), word_compatible_math: true, hide_object_text_at_start: false, object_on_its_first_character: true, math_text_only_in_pieces: false, answer_on_any_thread: false, read_only: false, mathml_property: false }
    }
}

impl Options {
    /// The AutomationId given to screen readers (with Word's prefix in Word-compatible mode).
    pub fn effective_automation_id(&self) -> String {
        if self.word_compatible_math {
            format!("UIA_AutomationId_Word_Content_{}", self.automation_id)
        } else {
            self.automation_id.clone()
        }
    }
}

#[cfg(windows)]
pub use provider::AccessibleDocument;

/// Word's custom UI Automation property for an equation's MathML (Word build 14326 and later),
/// as NVDA registers it: GUID {FA170AB3-3229-4E7C-827F-DD05EE0481D9}, "Word.MathML", a string.
pub const WORD_MATHML_GUID: (u32, u16, u16, [u8; 8]) = (0xFA170AB3, 0x3229, 0x4E7C, [0x82, 0x7F, 0xDD, 0x05, 0xEE, 0x04, 0x81, 0xD9]);

/// The library's own UI Automation property for an equation's MathML ([`Options::mathml_property`]):
/// GUID {6E2D9B0A-4C3F-4E1B-9A57-2B8F0C1D7E31}, programmatic name [`MATHML_PROPERTY_NAME`], a
/// string. A client registers the same GUID with `IUIAutomationRegistrar::RegisterProperty` to
/// read it (as Math Notebook's NVDA add-on does with NVDA's `CustomPropertyInfo`).
pub const MATHML_PROPERTY_GUID: (u32, u16, u16, [u8; 8]) = (0x6E2D9B0A, 0x4C3F, 0x4E1B, [0x9A, 0x57, 0x2B, 0x8F, 0x0C, 0x1D, 0x7E, 0x31]);

/// The programmatic name of [`MATHML_PROPERTY_GUID`].
pub const MATHML_PROPERTY_NAME: &str = "MathNotebook.MathML";
