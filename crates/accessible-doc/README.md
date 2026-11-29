# accessible-doc

A text document that screen readers can read, for any Win32 window, written in Rust on Microsoft
UI Automation (the interface NVDA, Narrator and JAWS use for documents in Windows programs).

Toolkits that draw their own text (egui, games, custom editors) usually give screen readers one
plain edit field at best. This library gives them a real document:

- moving by character, word, line, paragraph and document, in the text pattern;
- **embedded objects** that sit in the text: equations, images, links, each with a spoken name;
- headings, reported as heading styles ("heading level 1");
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
- The window that answers `WM_GETOBJECT` must hold the keyboard focus while the document is used.
  In a toolkit that already answers `WM_GETOBJECT` for its main window (egui with AccessKit, for
  example), give the document a child window of its own.
- Never hold a lock that your `Layout` needs while calling the document: UI Automation can call
  back into the layout from inside `update` and `handle_get_object`.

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
  FullDescription, AutomationId `accessible-doc-label:<id>`), after the objects and in the order
  of the text. A range's children include the labels inside it, as for objects, and
  `RangeFromChild` gives a label's range back.
- What NVDA says for a label depends on the screen reader. With `word_compatible_math`, NVDA's
  Word support says a label's name and then "embedded object" (it gives a named group that role).
  An add-on can make it say the name alone (Math Notebook's does).

## Trying it

```
cargo run -p accessible-doc --example demo     # a window with a short note and three equations
cargo run -p accessible-doc --example probe    # reads the demo as NVDA does and checks each step
```

`DEMO_HIDDEN=1` keeps the demo window off the screen for the probe.

## Tests

- `cargo test -p accessible-doc`: the text units (words, lines, objects, wrapped lines).
- The probe with the library's own property as well: start the demo with `DEMO_MATHML_PROPERTY=1`
  and run the probe with `PROBE_OWN_MATHML=1` (42 checks: the 39 below, and each equation's
  `MathNotebook.MathML` the same as its `Word.MathML`).
- Moving by character without the whole equation on its first character
  (`Options::object_on_its_first_character` off): start the demo with
  `DEMO_NOT_ON_FIRST_CHARACTER=1` and run the probe with `PROBE_NOT_ON_FIRST_CHARACTER=1`
  (each equation's first character alone has no child; a word on it still has).
- Labels: start the demo with `DEMO_LABELS=1` (it adds an empty paragraph, sets two labels,
  changes one, removes one, and removes an id that is not there) and run the probe with
  `PROBE_LABELS=1` (10 more checks: the labels in the order of the text, the changed name, the
  description, the empty paragraph's label on its line break and as the child of that line, a
  label's range back to its text, its parent, and its place among the siblings).
- The probe: 39 checks, among them NVDA's Word-document conditions, the three equations as children
  of the text with their `Word.MathML`, mapping each back to its text, each equation as the child of
  its first character (and of no later one), the document as the enclosing element, moving by line
  and word, heading styles and names, and the caret.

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
