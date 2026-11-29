//! A small window using accessible-doc: a short calculus note with three equations, a caret
//! that moves with the arrow keys (Home, End, Ctrl+Home, Ctrl+End, Up, Down, Left, Right, Ctrl+Left, Ctrl+Right),
//! and the document given to screen readers. With NVDA running, arrow through it: in NVDA's
//! focus mode each equation should be spoken in MathCAT's words.
//!
//!   cargo run -p accessible-doc --example demo
use accessible_doc::{AccessibleDocument, Actions, Content, Heading, Label, Layout, Object, ObjectKind, Options, Rect, Unit};
use accessible_doc::text::Text;
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_RIGHT, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CHAR_W: f64 = 10.0;
const LINE_H: f64 = 24.0;
const MARGIN: f64 = 20.0;

struct App {
    hwnd: HWND,
    content: Content,
}
/// Kept apart from App: UI Automation calls back into the layout (which reads App) while the
/// document answers, so App's lock is never held while the document is called.
static DOC: OnceLock<AccessibleDocument> = OnceLock::new();
// The window handle is only used on the window's thread.
unsafe impl Send for App {}
static APP: OnceLock<Mutex<App>> = OnceLock::new();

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
    let text = lines.join("\n");
    let find = |s: &str| {
        let byte = text.find(s).unwrap();
        let start = text[..byte].chars().count();
        start..start + s.chars().count()
    };
    let math = |typed: &str, mathml: &str, words: &str| Object { range: find(typed), kind: ObjectKind::Math { mathml: mathml.into() }, name: words.into() };
    Content {
        objects: vec![
            math("f(x) = sin(x^2)", "<math><mi>f</mi><mo>(</mo><mi>x</mi><mo>)</mo><mo>=</mo><mi>sin</mi><mo>&#x2061;</mo><mo>(</mo><msup><mi>x</mi><mn>2</mn></msup><mo>)</mo></math>",
                 "f of x is equal to sine of x squared"),
            math("f'(x) = 2x cos(x^2)", "<math><msup><mi>f</mi><mo>&#x2032;</mo></msup><mo>(</mo><mi>x</mi><mo>)</mo><mo>=</mo><mn>2</mn><mi>x</mi><mi>cos</mi><mo>&#x2061;</mo><mo>(</mo><msup><mi>x</mi><mn>2</mn></msup><mo>)</mo></math>",
                 "f prime of x is equal to 2 x cosine of x squared"),
            math("lim_(x->0) sin(x)/x = 1", "<math><munder><mo>lim</mo><mrow><mi>x</mi><mo>&#x2192;</mo><mn>0</mn></mrow></munder><mfrac><mrow><mi>sin</mi><mo>&#x2061;</mo><mi>x</mi></mrow><mi>x</mi></mfrac><mo>=</mo><mn>1</mn></math>",
                 "the limit as x approaches 0 of, the fraction sine x over x, is equal to 1"),
        ],
        headings: vec![Heading { paragraph: 0, level: 1 }],
        selection: 0..0,
        text,
    }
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
        move_caret(range.end);
        unsafe { let _ = InvalidateRect(Some(hwnd), None, true); }
    }
}

fn move_caret(to: usize) {
    let to = {
        let mut app = APP.get().unwrap().lock().unwrap();
        let n = app.content.text.chars().count();
        let to = to.min(n);
        app.content.selection = to..to;
        to
    };
    if let Some(doc) = DOC.get() {
        doc.set_selection(to..to);
    }
}

fn key(vk: u16) {
    let (caret, content) = {
        let app = APP.get().unwrap().lock().unwrap();
        (app.content.selection.end, app.content.clone())
    };
    let t = Text::new(&content, None);
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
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
            let (s, e) = if x == VK_DOWN.0 { if line_end >= t.len() { return } t.enclosing(line_end, Unit::Line) }
                         else { if line_start == 0 { return } t.enclosing(line_start - 1, Unit::Line) };
            let last = if e > s && t.chars.get(e - 1) == Some(&'\n') { e - 1 } else { e };
            (s + col).min(last)
        }
        _ => return,
    };
    move_caret(to);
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
                    (app.content.text.clone(), app.content.selection.end)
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
        let class = w!("AccessibleDocDemo");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_IBEAM).unwrap(),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0), ..Default::default() };
        RegisterClassW(&wc);
        let hidden = std::env::var("DEMO_HIDDEN").as_deref() == Ok("1");
        let style = if hidden { WS_OVERLAPPEDWINDOW } else { WS_OVERLAPPEDWINDOW | WS_VISIBLE };
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("accessible-doc demo"), style, CW_USEDEFAULT, CW_USEDEFAULT, 900, 260, None, None, Some(instance.into()), None).unwrap();
        APP.set(Mutex::new(App { hwnd, content: sample() })).ok();
        // DEMO_MATHML_PROPERTY=1: also the library's own MathNotebook.MathML (the probe checks it with PROBE_OWN_MATHML=1)
        let options = Options { name: "Calculus note".into(), automation_id: "Demo".into(), mathml_property: std::env::var("DEMO_MATHML_PROPERTY").as_deref() == Ok("1"), object_on_its_first_character: std::env::var("DEMO_NOT_ON_FIRST_CHARACTER").as_deref() != Ok("1"), ..Default::default() };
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
