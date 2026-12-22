# Math Notebook

A Windows notebook for doing maths with a screen reader. It works like Word and is made for
NVDA and MathCAT. You can:

- write notes and homework, typing equations as plain text, such as `(x^2 - 4)/(x - 2)`, and signs
  of logic and sets as words, such as `p implies q` (from 0.9.5);
- check each step of your work against the line above (it never gives the answer);
- explore graphs by sound, ask where a graph rises, falls or is concave up, find its asymptotes,
  and draw your own graphs with the keyboard; each graph is drawn in the document and described
  from left to right;
- open course PDFs and LaTeX files as real, readable maths, and explore the graphs in them;
- hand in your work as Word or PDF;
- make worksheets with a student copy, where hidden answers are taken out and tools can be locked.

Version 0.9 is a rewrite: Math Notebook moved from Python and Electron to Rust, and is now one
Windows program. It starts in about half a second and reads PDFs about ten times faster, with the
same results. Everything runs on your own computer: graphs in pictures are read by a small local
AI, and nothing about you or your documents is sent online. It is a beta made by one student, built first for one calculus
course, so read [Good to know](#good-to-know) before relying on it. The [changelog](CHANGELOG.md) lists everything that is new.

**0.9.5 is not released yet.** The source here is already 0.9.5; the newest version to download is
0.9.3.

## Download

Get **MathNotebook-0.9.3.zip** from the [Releases page](https://github.com/ahemyaz06/math-notebook/releases),
for 64-bit Windows 10 or 11.

1. Extract all of the zip into a folder you can write to (the Desktop, a USB stick).
2. Run **MathNotebook.exe**. Keep it beside the `runtime` folder, which holds the PDF reader and
   the picture reader. Nothing is installed, and nothing else is needed.
3. The program is not code-signed, so Windows may say "Windows protected your PC": choose
   **More info**, then **Run anyway**.

`SHA256SUMS.txt` in the release lets you check that the zip is the one published. To update,
extract the new zip into a new folder (and copy your `data` folder into it, if you made one).

**Coming from 0.9.0?** Your settings are kept, so check that two Reading settings are on. Press
**Ctrl+comma**, then **Tab** twice: NVDA says "NVDA reads equations inside the document, as in
Word" and whether it is checked (**Space** changes it). Press **Tab** once more for "The status
line speaks its messages". **Escape** closes Settings, and changes are kept at once.

## Your first ten minutes

1. Open MathNotebook.exe. The cursor is in an empty document, and NVDA stays in focus mode, as in
   Word.
2. Type `y = x^2 - 4` and press **Ctrl+Shift+E**. It becomes a real equation.
3. Press **Ctrl+G** on it. Graph mode opens: **Space** plays the curve, **J** and **K** step along
   it, **I** describes it, **Escape** goes back.
4. Press **Shift+Enter** to copy the equation down, change it, and press **F9**: you hear whether
   the new line is still the same maths.
5. Press **Ctrl+S** to save, or **Ctrl+Shift+W** for a Word file to hand in.
6. Open **Help > Sound guide and lessons** to learn the graph sounds, one idea at a time.

**F1** lists every key. Every command is also in the menus (press **Alt**). The full guide is in
the program under Help > User guide, and here: [apps/nb-native/guide/README.md](apps/nb-native/guide/README.md).

## With NVDA

- NVDA reads each equation inside the text in MathCAT's words, as it does in Word, with no
  add-on. Browse mode works too (NVDA+Space, H for headings).
- The status line speaks short messages; F6 goes to it and NVDA+End reads it.
- Tables are read as tables, and an empty answer line says just its words ("Your answer to
  problem 1").
- No add-on is needed. The NVDA add-on in `nvda-addon/` was needed by 0.9.0 for answer lines; it
  does no harm if it is installed, and acts only in Math Notebook's window.

## Optional: checking PDF equations with Tectonic

The notebook can use [Tectonic](https://tectonic-typesetting.github.io/) to typeset each equation
read from a PDF again and compare it with the page, which catches and corrects some misreadings.
Install Tectonic ([installation](https://tectonic-typesetting.github.io/book/latest/installation/)),
then put `tectonic.exe` on your PATH or set the environment variable `TECTONIC` to its full path.
The switch is Tools > Settings > PDFs.

## Good to know

- It is made for NVDA with MathCAT on Windows. Other screen readers have not been tried yet.
- PDFs made with LaTeX are read best. PDFs made other ways (Word, scans) are less sure, and an
  unusual layout can be read wrongly without a warning, so check important equations against the
  PDF.
- Numbers of graphs read from pictures are estimates, and a graph whose points lie close together
  says so. Axes drawn in a colour can be taken for curves.

More in the guide, under
[What does not work yet](apps/nb-native/guide/README.md#what-does-not-work-yet-and-what-is-not-tested).

## Not in 0.9 yet

- Braille (BRF) export: 0.8.2.2 (below) still makes braille files.
- Copying a graph as LaTeX.

## Privacy

- Nothing about you or your documents leaves your computer.
- The program goes online only to check for a newer version: when you choose Help > Check for
  updates, or at each start if you turn that on in Tools > Settings > Writing (off at first). It
  asks GitHub for the list of releases and sends nothing else.
- If you install Tectonic, Tectonic itself downloads the TeX packages it needs the first time it
  runs. Your equations are typeset on your computer.
- Spelling uses Windows' own spell checker; Add to dictionary adds the word to your Windows
  dictionary, which Word and Edge use too.
- Settings, drafts and imported PDFs are kept in `%LOCALAPPDATA%\MathNotebookRust`, or in a `data`
  folder beside MathNotebook.exe if you make one.

## What is in this repository

- [`apps/nb-native/`](apps/nb-native): **Math Notebook 0.9**, the program.
- [`crates/nb-maths/`](crates/nb-maths): its maths: equations, functions and their graphs, checking a line
  of working.
- [`crates/nb-core/`](crates/nb-core): its core: PDF reading, the picture reader, MathCAT speech,
  LaTeX to MathML.
- [`crates/nb-diagram/`](crates/nb-diagram): the graphs of graph theory, points and the edges between
  them: what is typed, what is said, and going from point to point.
- [`crates/accessible-doc/`](crates/accessible-doc/README.md): the document NVDA reads like Word,
  with equations inside the text. A library of its own.
- [`crates/graph-scene/`](crates/graph-scene): reads the points of a graph (zeros, peaks and
  valleys, where it crosses the y-axis) from its axes and traced curves. The picture reader uses it.
- [`nvda-addon/`](nvda-addon): the optional NVDA add-on.

## Building from source

Install [Rust](https://rustup.rs/), then in this folder:

```
cargo build --release -p nb-native
```

The program is `target\release\MathNotebook.exe`; it needs PDFium, ONNX Runtime and the picture
models beside it in a `runtime` folder (they are in the release zip). `bash build-release.sh` (in
Git Bash) makes the release zip. `python run_tests.py` runs all the tests, silently; those that read
PDFs and pictures need the same `runtime` folder in this folder. GitHub runs them at every push.

## The older version, 0.8.2.2

0.8.2.2 is the last Python and Electron version, kept for its braille export. Its installer and
portable zip are on the [0.8.2.2 release](https://github.com/ahemyaz06/math-notebook/releases/tag/v0.8.2.2),
and its source is at the [v0.8.2.2 tag](https://github.com/ahemyaz06/math-notebook/tree/v0.8.2.2).
It gets no new features.

## Licence

MIT, see [LICENSE](LICENSE). The libraries 0.9 is built from are listed in
`licences/THIRD-PARTY.txt` inside the release zip, with the full licence texts beside it; the
third-party parts kept in this repository are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
