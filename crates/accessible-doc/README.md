# accessible-doc

A text document that screen readers can read, for any Win32 window, written in Rust on Microsoft
UI Automation (the interface NVDA, Narrator and JAWS use for documents in Windows programs).

Toolkits that draw their own text (egui, games, custom editors) usually give screen readers one
plain edit field at best. This library gives them a real document:

- moving by character, word, line, paragraph and document, in the text pattern;
- **embedded objects** that sit in the text: equations, images, links, each with a spoken name;
- links that can be found, listed and activated;
- headings, reported as heading styles ("heading level 1");
- formatting (bold, italic, underline, font, size, colour), spelling marks, and the language of
  a stretch of text;
- messages the program wants said ("Saved");
- the caret and the selection, and the events screen readers listen for;
- where everything is on the screen, for magnifiers and for finding text under the mouse.

## Maths for NVDA and MathCAT

UI Automation has no standard way to carry maths. NVDA reads maths in a UI Automation document in
one case: a document that identifies itself as a Microsoft Word document (an AutomationId starting
with `UIA_AutomationId_Word_Content`) whose equations carry Word's custom property `Word.MathML`
(GUID `{FA170AB3-3229-4E7C-827F-DD05EE0481D9}`). NVDA then speaks each equation with MathCAT
inside the text, in focus mode, as it does in Word. `Options::word_compatible_math` (on by
default) does exactly this. Screen readers other than NVDA read each equation's `name`.

This rests on how NVDA's own code works (`NVDAObjects/UIA/__init__.py`, `findOverlayClasses`;
`NVDAObjects/UIA/wordDocument.py`, `WordDocumentNode._get_mathMl`; `speech/speech.py`,
`_extendSpeechSequence_addMathForTextInfo`), checked in NVDA 2026.3. It is not a documented NVDA
interface and could change.

### The library's own MathML property

`Options::mathml_property` (off by default) also gives each equation's MathML as a property of
the library's own: `MathNotebook.MathML`, GUID `{6E2D9B0A-4C3F-4E1B-9A57-2B8F0C1D7E31}`, a
string (`MATHML_PROPERTY_GUID`, `MATHML_PROPERTY_NAME`). It does not depend on the document
looking like Word: an NVDA add-on registers the same GUID (NVDA's `CustomPropertyInfo`) and hands
the MathML to NVDA's maths support. Math Notebook's add-on (`rust-notebook/nvda-addon`) does this,
and falls back to `Word.MathML`. Both properties can be given at once, so the document works with
the add-on and without it.

## Using it

```rust
use accessible_doc::*;
use std::sync::Arc;

let doc = AccessibleDocument::new(hwnd, Options::default(), Arc::new(my_layout), Arc::new(my_actions));
doc.update(Content {
    text: "If f(x) = x^2 then f'(x) = 2x.".into(),
    objects: vec![Object { range: 3..13, kind: ObjectKind::Math { mathml: "<math>…</math>".into() },
                           name: "f of x is equal to x squared".into() }],
    headings: vec![],
    selection: 0..0,
});
// In the window procedure:
//   WM_GETOBJECT => if let Some(r) = doc.handle_get_object(wparam, lparam) { return r }
//   WM_SETFOCUS / WM_KILLFOCUS => doc.set_focused(..)
// After each change: doc.update(..) or doc.set_selection(..)
```

- Positions are indexes into the text's characters (`char`s), not bytes.
- `Layout` tells it where characters are on the screen; `Actions` lets a screen reader move the
  caret or scroll.
- `Layout::line_starts` must begin a line after every line break. A list that does not is out of
  step with the text (the drawing counted characters another way), so it is not used, and each
  paragraph is then one line. (A notebook drawing that counted one glyph too many made NVDA read
  "P", then "roblem 15": 2026-11-30.)
- The window that answers `WM_GETOBJECT` must hold the keyboard focus while the document is used.
  In a toolkit that already answers `WM_GETOBJECT` for its main window (egui with AccessKit, for
  example), give the document a child window of its own.
- Never hold a lock that your `Layout` needs while calling the document: UI Automation can call
  back into the layout from inside `update` and `handle_get_object`.

## Editing

The program tells the document its new content after each change (`update`). Two things then
keep a screen reader right:

- **An empty last line is empty.** When the text ends with a line break and the caret is after
  it, the line (and the word, and the character) there is empty, and NVDA says "blank". Before,
  it was given the line above: after Enter at the end of the text, and on the last line, NVDA
  read the line above again.
- **Ranges follow the change.** A screen reader keeps ranges from before a change. NVDA
  remembers the last selection to say what was selected or unselected; after the selected text
  was deleted or typed over, its old range pointed at whatever stood at those numbers now, and
  NVDA said that text (or nothing) and "unselected". Now a range that holds text follows each
  change, as a range in Word does: over deleted text it becomes empty, and after it, it moves.
  - An empty range (a caret's place) keeps its numbers, on purpose. NVDA learns that the caret
    moved by comparing its old place with the new one, and after Backspace the two would be the
    same place if the old one followed the change.
  - The last 64 changes are remembered; a range older than that keeps its numbers.
- `text::Edit` is the same arithmetic for the program's own marks: `Edit::between(old, new)`
  finds the one change between two texts, and `range_after` says where a span, an object or a
  label is after it. The demo uses it.

How fast: finding the change is one walk from each end of the text, at each `update` that
changes the text. Bringing a range up to date is a few additions, only when it is next used.

## Answering on any thread

`Options::answer_on_any_thread` (off by default; on in Math Notebook).

- A screen reader asks one question at a time and waits for each answer. NVDA asks about 20
  for one line.
- With the option off, each question is answered on the window's own thread, when that thread
  is free. A toolkit that redraws the window after each key and waits for the screen's refresh
  (egui does) keeps that thread busy just when the screen reader starts asking.
- Measured in Math Notebook with the library's own log, 2026-11-29. The notebook moved the
  caret 1.5 ms after a key either way. From the key to the last question of NVDA's reading, in
  the middle case, for keys that moved the caret or changed the text:
  - typing a character: 52 ms with the option off, 19 ms with it on (39 and 97 presses);
  - Right arrow: 55 ms, then 33 ms (34 and 19 presses);
  - Backspace: 47 ms, then 33 ms (24 and 11 presses);
  - Up arrow: 129 ms, then 70 ms (7 and 4 presses, a small sample).
  - Left, Down and Enter were about 30 ms both ways.
- A key that does not move the caret (Down on the last line) takes about 110 ms either way: NVDA
  waits that long by its own rule before it reads, in any program.
- Some presses still take over 100 ms with the option on. The question "which element is this
  window?" (WM_GETOBJECT) is always answered on the window's thread.
- With the option on, a question is answered on the thread it arrives on. What the answers are
  made from is behind locks either way.
- What it asks of the program: `Layout` and `Actions` are then called from other threads. They
  must take what they need from behind a lock, and `Actions` must only note what was asked.
- The demo: `DEMO_ANY_THREAD=1`, or the word `threads` after the program's name. All probe
  modes pass with it on and with it off.

## Formatting, spelling and language

`Content::spans` says how stretches of the text look and what they are.

```rust
let bold = Style { bold: true, ..Default::default() };
let french = Style { language: Some("fr-FR".into()), ..Default::default() };
let misspelt = Style { spelling_error: true, ..Default::default() };
content.spans = vec![Span { range: 8..17, style: bold }, Span { range: 40..71, style: french }, Span { range: 80..89, style: misspelt }];
```

- A `Style` has: `bold`, `italic`, `underline`, `strikethrough`, `superscript`, `subscript`,
  `font`, `size` (points), `color` and `background` (0xRRGGBB), `language` (a locale name such as
  "fr-FR"), `spelling_error`, `grammar_error`.
- Spans may overlap. Their styles are laid on top of each other in the order given: what a span
  turns on is on, and a value it sets (font, size, colours, language) replaces an earlier one.
  A span over the whole text, given first, sets what holds everywhere.
- With no spans at all, the document claims nothing about formatting: a screen reader is told
  "not supported", not "not bold".
- What NVDA does with them (from NVDA's own code, `UIATextInfo._getFormatFieldAtRange`):
  - NVDA+F says the formatting at the caret; its document formatting settings choose what is
    said while reading (font attributes are off by default in NVDA).
  - a marked word is announced as a spelling error (on by default), and in browse mode W goes to
    the next one;
  - a stretch with a language is read with that language's voice (when NVDA's automatic
    language switching is on and the synthesizer has that language).
- `FindAttribute` works for all of these (the first or last stretch with a value).

How fast: the spans are turned into "runs" once, when the content is set. A run is a stretch
with one style throughout. A screen reader asks about one run at a time, and each question is a
binary search over the runs. The cost that is felt is elsewhere: NVDA makes a few calls across
processes for every run on a line, so a line with ten style changes costs about ten times a
plain line. Mark only what differs.

## Links and pictures

- An `ObjectKind::Link { url }` object is a link over its characters, which are its text.
  - On entering it a screen reader says "link"; a range inside the link has the link as its
    enclosing element (as in Word and in web pages), so the screen reader knows where it is.
  - It is found from the document: NVDA's browse mode K and Shift+K, and NVDA+F7 (the list).
  - It can be activated (UI Automation's Invoke): `Actions::activate(index)` is called with the
    link's index in `Content::objects`. Its address is its value.
  - Enter in the program's own editing (focus mode) is the program's key, as before.
- An `ObjectKind::Image` object is a picture, said by its `name`. One placeholder character in
  the text is enough for it. NVDA's browse mode G finds it.
  - In Word-compatible mode NVDA's Word support says the name itself, and the text keeps the
    placeholder. (With the name in the text as well, NVDA said it twice.)
  - Otherwise the name is read in place of the picture's characters, because a screen reader
    takes a picture's words from the text.
- **Objects must not overlap.** One that overlaps an earlier one, or lies inside it (an equation
  inside a link), is not given to screen readers as an element; its characters are still read.
  (NVDA walks the elements inside a range again and again; one inside another would not end.)
- The elements are given in the order of the text, whatever their order in `Content::objects`.

## An equation once when moving by word

`Options::math_text_only_in_pieces` (off by default; heard with NVDA, see below).

- The problem: moving by word (Ctrl+Left, Ctrl+Right), NVDA says an equation's maths and then
  its typed form as well. It does the same in Word. NVDA's Word support leaves the typed form
  out only when reading by line (`wordDocument.py`, `getTextWithFields`: only when `extraDetail`
  is off, and NVDA turns it on for words and characters).
- What the option does: a range that holds a whole equation, and is longer than one character,
  reads one space in place of the typed form. An equation is one word, so by word only the
  maths is left to say. A range inside the equation still reads its characters, so moving by
  character reads the typed form as before.
- The end of an equation that wrapped onto the next line reads as one space too (see "An
  equation that wraps").
- Use it only where a maths reader is sure to be there (NVDA 2026 has MathCAT built in).
  Without one, an equation read by line or by word would be silent.

## An equation that wraps

An equation that runs over the end of a wrapped line belongs to the line it starts on: it is a
child of that line's range, so NVDA says its maths there. The line it ends on does not have it.

- Before, it was a child of neither line (it is whole in neither), and NVDA read its typed form
  on both. Measured on one open notebook, 2026-11-29: 8 of 157 equations.
- The line it ends on still begins with the typed rest of the equation. With
  `Options::math_text_only_in_pieces` that rest reads as one space, so the equation is said
  once, on the line it starts on.
- `inspect` counts the equations that wrap.

## Word-compatible mode and the program's version number

In Word-compatible mode NVDA's Word support reads the program's version number on every piece
of text it reads (to decide about one Word feature). A program file with no version information
makes NVDA write an error with a traceback to its log each time ("Unable to parse Office
version"). NVDA carries on, but writing the log takes time, and reading feels slower.

- Any version of numbers and dots stops it ("0.9.0"). It is set in the program file's version
  resource.
- With an add-on that takes NVDA's Word classes off the document (as Math Notebook's does),
  that code does not run at all.
- Nothing else helps: NVDA reads the number from the program file on disk (or from a Windows
  package, for a packaged program), so the library cannot answer for it.
- Measured with the demo and NVDA's log, 2026-11-29, 12 line moves each (a small sample):
  without a version number NVDA logged 3.5 errors for each Up or Down (7 at most) and began to
  speak 30 ms after the key in the middle case; with one, no errors and 19 ms. That is about
  3 ms for each error. Moving by word was 11 ms either way.

## Saying something

`doc.announce("Saved")` has the screen reader say a message without moving anything (UI
Automation's notification event, Windows 10 version 1709 and later). NVDA says it only while
the program is the one in front.

- `announce` waits its turn: NVDA finishes what it is saying first (the echo of a typed word,
  for one). `announce_now` cuts in.

## Labels

Any stretch of the text can be given a name, and a description: a word, a range, a whole
paragraph, or an empty paragraph. Any program can add, change or remove labels at any time.

```rust
doc.set_label("answer-1", Label { range: 120..120, name: "Your answer to problem 1".into(), description: String::new() });
doc.set_label("answer-1", Label { range: 121..121, ..label });   // the same id: changed
doc.remove_label("answer-1");                                    // an id that is not there does nothing
doc.clear_labels();
let all: Vec<(String, Label)> = doc.labels();
```

- `range` is in the same positions as `Content` and `Object`: indexes into the text's characters
  (Rust `char`s), not bytes.
- An empty range names the paragraph it is in when that paragraph is empty. A screen reader
  finds it on that paragraph's line break.
- Labels stay across `update`. After an edit that moves the text, the program sets them again
  with their new ranges.
- For a screen reader, each label is a child element of the document (a Group, with Name and
  FullDescription, AutomationId `accessible-doc-label:<id>`), after the objects and tables. A
  range's children include the labels inside it, in the order of the text, and `RangeFromChild`
  gives a label's range back.
- **A label on an empty paragraph is read as that paragraph's text**: the paragraph's line break
  reads the label's name before it (`"Your answer to problem 1\n"`), so the line says the name
  where it would say "blank", and the label is a Text element. Why: NVDA's Word support calls a
  named Group "embedded object" (`wordDocument.py`, `_getControlFieldForUIAObject`), and the
  author heard "Your answer to problem 2, embedded object" (2026-11-29). A Text element adds no
  role word. A label over words stays a Group.

## Tables

`Content::tables` gives the tables: each a `Table` of rows, each row its cells' ranges (the
cell's own text, without the tab or line break between cells).

```rust
// "x\tf(x)\n0\t1": two rows of two cells
content.tables = vec![Table { rows: vec![vec![0..1, 2..6], vec![7..8, 9..10]] }];
```

- Screen readers get a Table element (UI Automation's Grid pattern: rows and columns, the cell at
  a row and column) with one DataItem element for each cell (the GridItem pattern: its row, its
  column, its table). This is what NVDA reads a table from in Word: "table with 2 rows and 2
  columns" on coming into it, "row 2, column 1" on each cell, "out of table" on leaving it.
- A range inside one cell has that cell as its enclosing element; a range over several cells
  has the table. An equation inside a cell is that cell's child (so it is still a child inside the
  text, and said once).
- Tables must not overlap; one that overlaps an earlier one is left out.
- Lists are not given as elements: NVDA's Word support never says "list" in a Word document (it
  turns lists into plain text on purpose, `wordDocument.py`), and says a bullet only when the
  bullet is a character of the text.

## Trying it

```
cargo run -p accessible-doc --example demo     # a window with a short note and three equations
cargo run -p accessible-doc --example probe    # reads the demo as NVDA does and checks each step
```

The demo can be edited: typing, Enter, Backspace and Delete work, and Shift with the moving
keys selects. What is marked (equations, links, formatting, headings) follows each change.

The demo's note has, below the three equations: a second heading, a bold word, an italic and
underlined phrase, a phrase in French, a misspelt word, a raised 2, a picture and two links.
Enter on a link says "Opening link" and its address (nothing is really opened).

`DEMO_HIDDEN=1` keeps the demo window off the screen for the probe.

`DEMO_CLASS=Name` gives the demo a window class of its own and `PROBE_CLASS=Name` has the probe
read that one: a test copy can then run beside a demo that is open for listening.

```
cargo run -p accessible-doc --example inspect    # what a screen reader finds in a running program's document
```

`inspect` only reads (no keys, no caret, no focus), so it is safe while the program is in use.
It counts the equations, links, pictures and labels, lists equations that have no MathML, and
lists equations that run over the end of a wrapped line. Without an argument it looks for the
Math Notebook's document; give it another window class to look at another program.

`PROBE_ACTIVATE=1` also activates a link. Windows brings a window to the front when one of its
elements is activated through UI Automation, hidden or not, so the demo then has the keyboard
until it is closed. Run it only when nobody is typing. Without it the probe skips that one step.

`ACCESSIBLE_DOC_LOG=file` (in any program that uses the library) writes one line for each
thing a screen reader asked and each thing it was told, with the time and the thread. No text
of the document is written. It shows where the time goes between a key press and speech.

## Tests

- `cargo test -p accessible-doc`: the text units (words, lines, objects, wrapped lines,
  paragraphs and headings), an empty last line, spans turned into runs, a change moving what
  was marked, overlapping objects left out, and tables and their cells (10 tests).
- Tables: start the demo with `DEMO_TABLE=1` (a table of three rows at the end, an equation in
  one cell) and run the probe with `PROBE_TABLE=1` (rows and columns, each cell's row and column
  and table, the enclosing element inside a cell and over a row, the equation as the cell's
  child).
- Editing: start a hidden copy of the demo with a window class of its own
  (`DEMO_HIDDEN=1 DEMO_CLASS=AccessibleDocTest`) and run the probe with
  `PROBE_CLASS=AccessibleDocTest PROBE_EDIT=1` (28 checks). The probe posts the demo's own
  messages to that window (no real keys, no focus) and changes that copy's text: Enter at the
  end and the empty last line, typing, Backspace (the caret's old place stays a different
  place), a selection deleted and one typed over (the range kept for it is empty afterwards,
  ranges held elsewhere still read their text), typing inside an equation, an equation deleted,
  and a heading that keeps its paragraph.
- The probe with the library's own property as well: start the demo with `DEMO_MATHML_PROPERTY=1`
  and run the probe with `PROBE_OWN_MATHML=1` (75 checks: the 72 below, and each equation's
  `MathNotebook.MathML` the same as its `Word.MathML`).
- An equation once by word (`Options::math_text_only_in_pieces`): start the demo with
  `DEMO_MATH_ONCE=1` and run the probe with `PROBE_MATH_ONCE=1` (10 checks: a line and a word
  read a space for each whole equation and still have it as a child; a piece of an equation
  reads as typed).
- Not Word-compatible: start the demo with `DEMO_NOT_WORD=1` and run the probe with
  `PROBE_NOT_WORD=1` (6 checks: the picture's name is read in place of its placeholder).
- An equation that wraps: start the demo with `DEMO_WRAP=50` (every paragraph wraps after 50
  characters; for the probe, the window still draws by paragraphs) and run the probe with
  `PROBE_WRAP=1` (9 checks: the line the equation starts on has it as a child, the line it ends
  on does not). With `DEMO_MATH_ONCE=1` and `PROBE_MATH_ONCE=1` as well: the equation's end on
  the next line reads as a space.
- Moving by character without the whole equation on its first character
  (`Options::object_on_its_first_character` off): start the demo with
  `DEMO_NOT_ON_FIRST_CHARACTER=1` and run the probe with `PROBE_NOT_ON_FIRST_CHARACTER=1`
  (each equation's first character alone has no child; a word on it still has).
- Labels: start the demo with `DEMO_LABELS=1` (it adds an empty paragraph, sets two labels,
  changes one, removes one, and removes an id that is not there) and run the probe with
  `PROBE_LABELS=1` (10 more checks: the labels in the order of the text, the changed name, the
  description, the empty paragraph's label on its line break and as the child of that line, a
  label's range back to its text, its parent, and its place among the siblings).
- The probe: 72 checks (73 with `PROBE_ACTIVATE=1`), among them NVDA's Word-document conditions,
  the three equations as children of the text with their `Word.MathML`, mapping each back to its
  text, each equation as the child of its first character (and of no later one), the document as
  the enclosing element, moving by line and word, heading styles and names, and the caret.
  - Formatting: bold, italic, underline, superscript, the French language number, the spelling
    annotation, "mixed" for a line with two weights, formatting runs, and searching for an
    attribute forward and backward.
  - Links and the picture: found from the document, in the order of the text, mapped back to
    their text, the link as the enclosing element of the text inside it (and the document just
    outside it), the address as the value, activation reaching the program, and the picture's
    name with its placeholder left in the text.

## Heard with NVDA 2026.3.1 (the author, 2026-11-29, in Math Notebook 0.9.1, no add-on)

- A table: "table with 3 rows and 2 columns, row 1, column 1, x, column 2, f(x)" on coming into
  it by line, as in Word.
- An empty answer line said its label's words, without "embedded object".

## Heard with NVDA 2026.3.1 (the author, 2026-11-29, Word-compatible mode, no add-on)

- A link is said as a link, and Enter on it reaches the program ("Opening link" and its address,
  said through `announce`).
- The picture is said as a graphic with its name. With the name also in the text it was said
  twice ("graphic, a parabola opening upward, a parabola opening upward, out of graphic"); the
  text now keeps the placeholder in Word-compatible mode, and it is said once (by line, by word,
  and in browse mode).
- Reading by line: each equation once, in the maths reader's words, also on a line with two.
- Browse mode (NVDA+Space): K and Shift+K find the links and say "no next link" after the last;
  H and Shift+H find both headings; G finds the picture.
- With `Options::math_text_only_in_pieces`: moving by word (Ctrl+Left, Ctrl+Right) onto an
  equation says its maths once, with no typed form after it; Left and Right inside it say the
  typed characters one by one; reading by line is as before, each equation once.

What NVDA said was read from NVDA's own log (General settings, Logging level "Input/output":
it then writes every key and every spoken phrase to `%TEMP%\nvda.log`). That log records
everything NVDA says, in every program, so the level is set back afterwards.

## Not yet heard with NVDA (added 2026-11-29)

- Checked by the probe only: an equation that wraps, the list of links (NVDA+F7), the
  picture's name outside Word-compatible mode, the empty last line, and ranges following a
  change (no "unselected" after deleting a selection).
- Formatting, the spelling mark, the language change, and the words "link" and "heading": these
  are said only when NVDA's own settings for them are on (Document formatting: links, headings,
  spelling errors, font attributes; Speech: automatic language switching). They were off in the
  test above, so nothing was said for them, as it should be. Checked by the probe.

## Heard with NVDA 2026.3.1 (three ear tests, 2026-11-26)

- Reading by line (Up and Down arrow): each equation is said in MathCAT's words inside the
  sentence, with no typed form.
- Moving by word onto an equation: its maths words, then its typed form. Moving by character onto
  its first character: its maths words, then that character; the next characters are read one by
  one. This is NVDA's own way of speaking words and characters (the same code reads Word).
  With `object_on_its_first_character` off (Math Notebook 0.9 uses it off), arriving on the first
  character says just that character.
- Leaving an equation's typed text out (`hide_object_text_at_start`) made NVDA say "blank" and
  skip the maths, so it is off by default.
- With an equation as the enclosing element of a character inside it, NVDA said the maths and
  then the whole typed form on arriving at that character; the document is therefore always the
  enclosing element (arriving now says the maths and then just that one character).
- Up and Down keep the caret's column, as in Word and Notepad.
- Headings are reported only when NVDA's "Report headings" setting is on.

## Licence

MIT, like the rest of this repository.
