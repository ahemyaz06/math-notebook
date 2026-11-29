//! A small window using accessible-doc: a short calculus note with three equations, a caret
//! that moves with the arrow keys (Home, End, Ctrl+Home, Ctrl+End, Up, Down, Left, Right, Ctrl+Left, Ctrl+Right),
//! and the document given to screen readers. It can be edited: typing, Enter, Backspace and
//! Delete work, and Shift with the moving keys selects. With NVDA running, arrow through it: in NVDA's
//! focus mode each equation should be spoken in MathCAT's words.
//!
//! Below the note: a second heading, a bold word, an italic and underlined phrase, a phrase in
//! French, a misspelt word, a raised 2, a picture and two links. Enter on a link (or a screen
//! reader activating it) says "Opening link" and its address; nothing is really opened.
//!
//!   cargo run -p accessible-doc --example demo
use accessible_doc::{AccessibleDocument, Actions, Content, Heading, Label, Layout, Object, ObjectKind, Options, Rect, Span, Style, Unit};
use accessible_doc::text::{Edit, Text};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CHAR_W: f64 = 10.0;
const LINE_H: f64 = 24.0;
const MARGIN: f64 = 20.0;

struct App {
    hwnd: HWND,
    content: Content,
    /// The selection's fixed end and its moving end (the caret). The same place: no selection.
    anchor: usize,
    caret: usize,
}
/// Kept apart from App: UI Automation calls back into the layout (which reads App) while the
/// document answers, so App's lock is never held while the document is called.
static DOC: OnceLock<AccessibleDocument> = OnceLock::new();
// The window handle is only used on the window's thread.
unsafe impl Send for App {}
static APP: OnceLock<Mutex<App>> = OnceLock::new();

/// DEMO_TABLE=1: a table at the end, with an equation in one cell (the probe checks it with
/// PROBE_TABLE=1). The table is not kept right while the demo is edited.
fn table_on() -> bool {
    std::env::var("DEMO_TABLE").as_deref() == Ok("1")
}

fn labels_on() -> bool {
    std::env::var("DEMO_LABELS").as_deref() == Ok("1")
}

/// DEMO_LABELS=1: labels set, changed and removed, as a program would (the probe checks them).
fn set_labels(doc: &AccessibleDocument, content: &Content) {
    let chars: Vec<char> = content.text.chars().collect();
    let empty = (1..chars.len()).find(|&i| chars[i] == '\n' && chars[i - 1] == '\n').expect("the empty paragraph");
    doc.set_label("answer", Label { range: empty..empty, name: "Your answer to problem 1".into(), description: "Write your answer here".into() });
    doc.set_label("title", Label { range: 0..14, name: "Title".into(), description: String::new() });
    // changed: the same id, a new name
    doc.set_label("title", Label { range: 0..14, name: "The note's title".into(), description: String::new() });
    // removed, and an id that is not there (does nothing)
    doc.set_label("gone", Label { range: 15..17, name: "Gone".into(), description: String::new() });
    doc.remove_label("gone");
    doc.remove_label("never set");
    eprintln!("labels: {:?}", doc.labels().iter().map(|(id, _)| id.clone()).collect::<Vec<_>>());
}

fn sample() -> Content {
    let lines = [
        "The chain rule",
        "If f(x) = sin(x^2) then the derivative is f'(x) = 2x cos(x^2).",
        "At x = 0 the slope is 0.",
        "The limit lim_(x->0) sin(x)/x = 1 is used to prove it.",
    ];
    let mut lines = lines.to_vec();
    // DEMO_LABELS=1: an empty paragraph before the last line, for a label (the probe checks it)
    if labels_on() {
        lines.insert(3, "");
    }
    // formatting, a language, a spelling mark, a picture (one placeholder character) and links
    lines.extend([
        "More to read",
        "This is important: read the OpenStax chapter on the chain rule before the test.",
        "In French it is called la r\u{e8}gle de d\u{e9}rivation en cha\u{ee}ne.",
        "A mispelled word is marked, and x2 has a raised 2.",
        "Here is a picture: \u{fffc} and a second link, the NVDA user guide.",
    ]);
    // DEMO_TABLE=1: "Values", then three rows of two cells split by tabs
    if table_on() {
        lines.extend(["Values", "x\tf(x)", "0\t1", "2\ty^3"]);
    }
    let text = lines.join("\n");
    let find = |s: &str| {
        let byte = text.find(s).unwrap();
        let start = text[..byte].chars().count();
        start..start + s.chars().count()
    };
    let math = |typed: &str, mathml: &str, words: &str| Object { range: find(typed), kind: ObjectKind::Math { mathml: mathml.into() }, name: words.into() };
    let link = |words: &str, url: &str| Object { range: find(words), kind: ObjectKind::Link { url: url.into() }, name: words.into() };
    let span = |words: &str, style: Style| Span { range: find(words), style };
    let raised = find("x2 has").start + 1; // the 2 of "x2"
    let heading2 = text[..text.find("More to read").unwrap()].matches('\n').count();
    let mut content = Content {
        spans: vec![
            span("important", Style { bold: true, ..Default::default() }),
            span("before the test", Style { italic: true, underline: true, ..Default::default() }),
            span("la r\u{e8}gle de d\u{e9}rivation en cha\u{ee}ne", Style { language: Some("fr-FR".into()), ..Default::default() }),
            span("mispelled", Style { spelling_error: true, ..Default::default() }),
            Span { range: raised..raised + 1, style: Style { superscript: true, ..Default::default() } },
        ],
        objects: vec![
            link("OpenStax chapter on the chain rule", "https://openstax.org/books/calculus-volume-1/pages/3-6-the-chain-rule"),
            Object { range: find("\u{fffc}"), kind: ObjectKind::Image, name: "a parabola opening upward".into() },
            link("NVDA user guide", "https://www.nvaccess.org/files/nvda/documentation/userGuide.html"),
            math("f(x) = sin(x^2)", "<math><mi>f</mi><mo>(</mo><mi>x</mi><mo>)</mo><mo>=</mo><mi>sin</mi><mo>&#x2061;</mo><mo>(</mo><msup><mi>x</mi><mn>2</mn></msup><mo>)</mo></math>",
                 "f of x is equal to sine of x squared"),
            math("f'(x) = 2x cos(x^2)", "<math><msup><mi>f</mi><mo>&#x2032;</mo></msup><mo>(</mo><mi>x</mi><mo>)</mo><mo>=</mo><mn>2</mn><mi>x</mi><mi>cos</mi><mo>&#x2061;</mo><mo>(</mo><msup><mi>x</mi><mn>2</mn></msup><mo>)</mo></math>",
                 "f prime of x is equal to 2 x cosine of x squared"),
            math("lim_(x->0) sin(x)/x = 1", "<math><munder><mo>lim</mo><mrow><mi>x</mi><mo>&#x2192;</mo><mn>0</mn></mrow></munder><mfrac><mrow><mi>sin</mi><mo>&#x2061;</mo><mi>x</mi></mrow><mi>x</mi></mfrac><mo>=</mo><mn>1</mn></math>",
                 "the limit as x approaches 0 of, the fraction sine x over x, is equal to 1"),
        ],
        headings: vec![Heading { paragraph: 0, level: 1 }, Heading { paragraph: heading2, level: 2 }],
        selection: 0..0,
        tables: vec![],
        text,
    };
    if table_on() {
        // each row's cells, from the row's start: the text before the tab, and after it
        let chars: Vec<char> = content.text.chars().collect();
        let start = content.text[..content.text.find("x\tf(x)").unwrap()].chars().count();
        let mut rows = Vec::new();
        let mut p = start;
        for _ in 0..3 {
            let tab = p + chars[p..].iter().position(|c| *c == '\t').unwrap();
            let end = tab + 1 + chars[tab + 1..].iter().position(|c| *c == '\n').unwrap_or(chars.len() - tab - 1);
            rows.push(vec![p..tab, tab + 1..end]);
            p = end + 1;
        }
        let y3 = rows[2][1].clone();
        content.tables.push(accessible_doc::Table { rows });
        content.objects.push(Object { range: y3, kind: ObjectKind::Math { mathml: "<math><msup><mi>y</mi><mn>3</mn></msup></math>".into() }, name: "y cubed".into() });
    }
    content
}

/// A fixed grid: every character is CHAR_W wide, every paragraph one line.
struct Grid;
impl Grid {
    fn origin() -> (f64, f64) {
        let app = APP.get().unwrap().lock().unwrap();
        let mut p = POINT { x: 0, y: 0 };
        unsafe { let _ = ClientToScreen(app.hwnd, &mut p); }
        (p.x as f64, p.y as f64)
    }
    fn line_col(index: usize) -> (usize, usize) {
        let app = APP.get().unwrap().lock().unwrap();
        let chars: Vec<char> = app.content.text.chars().collect();
        let (mut line, mut col) = (0, 0);
        for c in chars.iter().take(index) {
            if *c == '\n' { line += 1; col = 0 } else { col += 1 }
        }
        (line, col)
    }
}
impl Layout for Grid {
    fn bounds(&self) -> Rect {
        let (x, y) = Grid::origin();
        let mut r = RECT::default();
        let hwnd = APP.get().unwrap().lock().unwrap().hwnd;
        unsafe { let _ = GetClientRect(hwnd, &mut r); }
        Rect { left: x, top: y, width: r.right as f64, height: r.bottom as f64 }
    }
    fn char_rect(&self, index: usize) -> Rect {
        let (x, y) = Grid::origin();
        let (line, col) = Grid::line_col(index);
        Rect { left: x + MARGIN + col as f64 * CHAR_W, top: y + MARGIN + line as f64 * LINE_H, width: CHAR_W, height: LINE_H }
    }
    /// DEMO_WRAP=n: every paragraph wraps after n characters, for the probe's checks of an
    /// equation that runs over the end of a line (PROBE_WRAP=1). The window itself still draws
    /// and moves by paragraphs, so this is for the probe, not for listening.
    fn line_starts(&self) -> Option<Vec<usize>> {
        let width: usize = std::env::var("DEMO_WRAP").ok()?.parse().ok().filter(|w| *w > 0)?;
        let app = APP.get().unwrap().lock().unwrap();
        let mut starts = Vec::new();
        let mut at = 0;
        for paragraph in app.content.text.split('\n') {
            let n = paragraph.chars().count();
            starts.extend((0..n.max(1)).step_by(width).map(|k| at + k));
            at += n + 1;
        }
        Some(starts)
    }
    fn index_at(&self, px: f64, py: f64) -> Option<usize> {
        let (x, y) = Grid::origin();
        let line = ((py - y - MARGIN) / LINE_H).floor().max(0.0) as usize;
        let col = ((px - x - MARGIN) / CHAR_W).floor().max(0.0) as usize;
        let app = APP.get().unwrap().lock().unwrap();
        let mut idx = 0;
        for (i, l) in app.content.text.split('\n').enumerate() {
            let n = l.chars().count();
            if i == line { return Some(idx + col.min(n)); }
            idx += n + 1;
        }
        None
    }
}

struct Act;
impl Actions for Act {
    fn select(&self, range: std::ops::Range<usize>) {
        let hwnd = APP.get().unwrap().lock().unwrap().hwnd;
        select(range.start, range.end);
        unsafe { let _ = InvalidateRect(Some(hwnd), None, true); }
    }
    fn activate(&self, object: usize) {
        // only noted here; the window does the work when UI Automation has its answer
        let hwnd = APP.get().unwrap().lock().unwrap().hwnd;
        unsafe { let _ = PostMessageW(Some(hwnd), WM_OPEN_LINK, WPARAM(object), LPARAM(0)); }
    }
}

/// "Open the link that is object number wparam", sent to the window by itself.
const WM_OPEN_LINK: u32 = WM_APP + 1;

/// What a real program would open: here it is only said, and shown in the window's title.
fn open_link(hwnd: HWND, object: usize) {
    let url = {
        let app = APP.get().unwrap().lock().unwrap();
        match app.content.objects.get(object).map(|o| &o.kind) {
            Some(ObjectKind::Link { url }) => url.clone(),
            _ => return,
        }
    };
    let title: Vec<u16> = format!("Opened {url}").encode_utf16().chain(Some(0)).collect();
    unsafe { let _ = SetWindowTextW(hwnd, PCWSTR(title.as_ptr())); }
    if let Some(doc) = DOC.get() {
        doc.announce(&format!("Opening link {url}"));
    }
}

/// The link the caret is in, as its number among the objects.
fn link_at_caret() -> Option<usize> {
    let app = APP.get().unwrap().lock().unwrap();
    if app.content.selection.end > app.content.selection.start {
        return None;
    }
    let caret = app.caret;
    app.content.objects.iter().position(|o| matches!(o.kind, ObjectKind::Link { .. }) && o.range.contains(&caret))
}

/// "Select from wparam to lparam", sent to the window by the probe (it sends no keys).
const WM_SELECT: u32 = WM_APP + 2;

/// The selection from `anchor` to `caret` (the same place: just the caret).
fn select(anchor: usize, caret: usize) {
    let range = {
        let mut app = APP.get().unwrap().lock().unwrap();
        let n = app.content.text.chars().count();
        (app.anchor, app.caret) = (anchor.min(n), caret.min(n));
        app.content.selection = app.anchor.min(app.caret)..app.anchor.max(app.caret);
        app.content.selection.clone()
    };
    if let Some(doc) = DOC.get() {
        doc.set_selection(range);
    }
}

/// Puts `insert` in place of the characters start..end, as typing, Enter, Backspace and Delete do.
/// What is marked in the text (equations, links, formatting, headings) follows the change.
fn replace(start: usize, end: usize, insert: &str) {
    let content = {
        let mut app = APP.get().unwrap().lock().unwrap();
        let old: Vec<char> = app.content.text.chars().collect();
        let (start, end) = (start.min(old.len()), end.min(old.len()));
        let edit = Edit { start, removed: end - start, inserted: insert.chars().count() };
        let mut new = old.clone();
        new.splice(start..end, insert.chars());
        // a heading stays with its paragraph: by where the paragraph starts
        let paragraph_start = |chars: &[char], number: usize| chars.iter().enumerate().filter(|(_, c)| **c == '\n').map(|(i, _)| i + 1).nth(number.wrapping_sub(1)).unwrap_or(0);
        for h in &mut app.content.headings {
            let at = edit.start_after(paragraph_start(&old, h.paragraph));
            h.paragraph = new[..at.min(new.len())].iter().filter(|c| **c == '\n').count();
        }
        for o in &mut app.content.objects {
            o.range = edit.range_after(o.range.clone());
        }
        app.content.objects.retain(|o| o.range.end > o.range.start);
        for sp in &mut app.content.spans {
            sp.range = edit.range_after(sp.range.clone());
        }
        app.content.text = new.iter().collect();
        let caret = start + edit.inserted;
        (app.anchor, app.caret) = (caret, caret);
        app.content.selection = caret..caret;
        app.content.clone()
    };
    if let Some(doc) = DOC.get() {
        doc.update(content);
    }
}

/// Backspace, or Delete (`forward`): the selection, or else one character.
fn delete(forward: bool) {
    let (selection, caret, n) = {
        let app = APP.get().unwrap().lock().unwrap();
        (app.content.selection.clone(), app.caret, app.content.text.chars().count())
    };
    if selection.end > selection.start {
        replace(selection.start, selection.end, "");
    } else if forward && caret < n {
        replace(caret, caret + 1, "");
    } else if !forward && caret > 0 {
        replace(caret - 1, caret, "");
    }
}

/// A typed character, or a line break, in place of the selection.
fn type_text(text: &str) {
    let selection = APP.get().unwrap().lock().unwrap().content.selection.clone();
    replace(selection.start, selection.end, text);
}

fn key(vk: u16) {
    let (caret, anchor, content) = {
        let app = APP.get().unwrap().lock().unwrap();
        (app.caret, app.anchor, app.content.clone())
    };
    let t = Text::new(&content, None);
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    let (line_start, line_end) = t.enclosing(caret, Unit::Line);
    let to = match vk {
        x if x == VK_LEFT.0 && ctrl => t.move_by(caret, Unit::Word, -1).0,
        x if x == VK_RIGHT.0 && ctrl => t.move_by(caret, Unit::Word, 1).0,
        x if x == VK_LEFT.0 => caret.saturating_sub(1),
        x if x == VK_RIGHT.0 => (caret + 1).min(t.len()),
        x if x == VK_HOME.0 && ctrl => 0,
        x if x == VK_END.0 && ctrl => t.len(),
        x if x == VK_HOME.0 => line_start,
        x if x == VK_END.0 => if line_end > line_start && t.chars.get(line_end - 1) == Some(&'\n') { line_end - 1 } else { line_end },
        x if x == VK_DOWN.0 || x == VK_UP.0 => {
            let col = caret - line_start;
            let (s, e) = if x == VK_DOWN.0 {
                if line_end >= t.len() {
                    // the last line: below it there is only an empty line, when the text ends with a line break
                    if caret == t.len() || t.chars.last() != Some(&'\n') { return }
                    (t.len(), t.len())
                } else {
                    t.enclosing(line_end, Unit::Line)
                }
            } else {
                if line_start == 0 { return }
                t.enclosing(line_start - 1, Unit::Line)
            };
            let last = if e > s && t.chars.get(e - 1) == Some(&'\n') { e - 1 } else { e };
            (s + col).min(last)
        }
        _ => return,
    };
    select(if shift { anchor } else { to }, to);
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_GETOBJECT => {
                if let Some(doc) = DOC.get() {
                    if let Some(r) = doc.handle_get_object(wparam.0, lparam.0) {
                        return LRESULT(r);
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                if let Some(doc) = DOC.get() { doc.set_focused(msg == WM_SETFOCUS) }
                LRESULT(0)
            }
            WM_OPEN_LINK => {
                open_link(hwnd, wparam.0);
                LRESULT(0)
            }
            WM_SELECT => {
                select(wparam.0, lparam.0 as usize);
                let _ = InvalidateRect(Some(hwnd), None, true);
                LRESULT(0)
            }
            // Enter: on a link (with nothing selected) it opens the link; anywhere else, a new line
            WM_KEYDOWN if wparam.0 as u16 == VK_RETURN.0 => {
                match link_at_caret() {
                    Some(object) => open_link(hwnd, object),
                    None => type_text("\n"),
                }
                let _ = InvalidateRect(Some(hwnd), None, true);
                LRESULT(0)
            }
            WM_KEYDOWN if wparam.0 as u16 == VK_BACK.0 || wparam.0 as u16 == VK_DELETE.0 => {
                delete(wparam.0 as u16 == VK_DELETE.0);
                let _ = InvalidateRect(Some(hwnd), None, true);
                LRESULT(0)
            }
            // a typed character (the control characters that Enter, Backspace and Escape also send are left out)
            WM_CHAR => {
                if let Some(c) = char::from_u32(wparam.0 as u32).filter(|c| !c.is_control()) {
                    type_text(&c.to_string());
                    let _ = InvalidateRect(Some(hwnd), None, true);
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                key(wparam.0 as u16);
                let _ = InvalidateRect(Some(hwnd), None, true);
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let font = CreateFontW(20, 10, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, FF_MODERN.0 as u32, w!("Consolas"));
                let old = SelectObject(dc, font.into());
                let (text, caret) = {
                    let app = APP.get().unwrap().lock().unwrap();
                    (app.content.text.clone(), app.caret)
                };
                let mut idx = 0;
                for (i, line) in text.split('\n').enumerate() {
                    let wide: Vec<u16> = line.encode_utf16().collect();
                    let y = (MARGIN + i as f64 * LINE_H) as i32;
                    let _ = TextOutW(dc, MARGIN as i32, y, &wide);
                    let n = line.chars().count();
                    if caret >= idx && caret <= idx + n {
                        let x = (MARGIN + (caret - idx) as f64 * CHAR_W) as i32;
                        let r = RECT { left: x, top: y, right: x + 2, bottom: y + LINE_H as i32 - 2 };
                        FillRect(dc, &r, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                    }
                    idx += n + 1;
                }
                SelectObject(dc, old);
                let _ = DeleteObject(font.into());
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let instance = GetModuleHandleW(None).unwrap();
        // DEMO_CLASS: a window class of its own, for a second copy beside one that is open (the probe: PROBE_CLASS)
        let class_name = windows::core::HSTRING::from(std::env::var("DEMO_CLASS").unwrap_or_else(|_| "AccessibleDocDemo".to_string()));
        let class = PCWSTR(class_name.as_ptr());
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_IBEAM).unwrap(),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0), ..Default::default() };
        RegisterClassW(&wc);
        let hidden = std::env::var("DEMO_HIDDEN").as_deref() == Ok("1");
        let style = if hidden { WS_OVERLAPPEDWINDOW } else { WS_OVERLAPPEDWINDOW | WS_VISIBLE };
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("accessible-doc demo"), style, CW_USEDEFAULT, CW_USEDEFAULT, 900, 380, None, None, Some(instance.into()), None).unwrap();
        APP.set(Mutex::new(App { hwnd, content: sample(), anchor: 0, caret: 0 })).ok();
        // DEMO_MATHML_PROPERTY=1: also the library's own MathNotebook.MathML (the probe checks it with PROBE_OWN_MATHML=1)
        // DEMO_NOT_WORD=1: not Word-compatible (the probe checks the picture's name with PROBE_NOT_WORD=1)
        // DEMO_ANY_THREAD=1, or the word "threads" after the program's name: questions are answered on any thread
        let any_thread = std::env::var("DEMO_ANY_THREAD").as_deref() == Ok("1") || std::env::args().any(|a| a == "threads");
        let options = Options { name: "Calculus note".into(), automation_id: "Demo".into(), answer_on_any_thread: any_thread, word_compatible_math: std::env::var("DEMO_NOT_WORD").as_deref() != Ok("1"), mathml_property: std::env::var("DEMO_MATHML_PROPERTY").as_deref() == Ok("1"), object_on_its_first_character: std::env::var("DEMO_NOT_ON_FIRST_CHARACTER").as_deref() != Ok("1"),
            // DEMO_MATH_ONCE=1, or the word "once" after the program's name: by word an equation is said once, without its typed form (the probe checks it with PROBE_MATH_ONCE=1)
            math_text_only_in_pieces: std::env::var("DEMO_MATH_ONCE").as_deref() == Ok("1") || std::env::args().any(|a| a == "once"), ..Default::default() };
        let doc = AccessibleDocument::new(hwnd.0 as isize, options, Arc::new(Grid), Arc::new(Act));
        let content = APP.get().unwrap().lock().unwrap().content.clone();
        doc.update(content.clone());
        if labels_on() {
            set_labels(&doc, &content);
        }
        eprintln!("math property registered: {}", doc.math_property_registered());
        DOC.set(doc).ok();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = PCWSTR::null();
    }
}
