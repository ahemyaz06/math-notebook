//! The document as a real UI Automation text document (crates/accessible-doc), so NVDA can read
//! each equation with MathCAT inside the text, in focus mode, as in Word. Behind the setting
//! "uia_document" (on by default).
//!
//! egui and AccessKit answer screen readers for the main window. The document gets a child
//! window of its own (no size, no painting): it holds the keyboard focus while the document is
//! being edited, answers WM_GETOBJECT with the accessible document, and passes every key on to
//! the main window, so typing works the same as without it. Dialogs, graph mode and the menus give the
//! focus back to the main window and to AccessKit.
//!
//! Locks: UI Automation calls back into the layout from inside the document's own calls, so the
//! layout's data (Geo) is never locked while the document is called.

#[cfg(windows)]
mod imp {
    use accessible_doc::{AccessibleDocument, Actions, Content, Heading, Layout, Object, ObjectKind, Options, Rect};
    use eframe::egui::{self, text::CCursor};
    use std::collections::HashMap;
    use std::ops::Range;
    use std::sync::{Arc, Mutex};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, ValidateRect};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Where the document's text is drawn, for the layout's answers.
    pub struct Geo {
        galley: Option<Arc<egui::Galley>>,
        /// The galley's top left and the visible document area, in egui points.
        pos: egui::Pos2,
        area: egui::Rect,
        ppp: f32,
        parent: isize,
        /// Lines that are one line for screen readers, however they wrap on the screen.
        whole: Vec<Range<usize>>,
    }

    /// The document asked for (the caret placed, the focus) by a screen reader.
    #[derive(Default)]
    pub struct Pending {
        pub select: Option<Range<usize>>,
        pub focus: bool,
    }

    static DOC: Mutex<Option<Arc<AccessibleDocument>>> = Mutex::new(None);
    static PARENT: Mutex<isize> = Mutex::new(0);

    /// MATH_NOTEBOOK_UIA_LOG=file: what the child window was asked and what it did (for finding faults).
    pub fn log(what: impl FnOnce() -> String) {
        if let Some(p) = std::env::var_os("MATH_NOTEBOOK_UIA_LOG") {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() % 100_000).unwrap_or(0);
                let _ = writeln!(f, "{t:>6} {}", what());
            }
        }
    }

    fn doc() -> Option<Arc<AccessibleDocument>> {
        DOC.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    struct DocLayout(Arc<Mutex<Geo>>);
    impl DocLayout {
        fn screen(g: &Geo) -> (f64, f64) {
            let mut p = POINT { x: 0, y: 0 };
            unsafe { ClientToScreen(g.parent as HWND, &mut p) };
            (p.x as f64, p.y as f64)
        }
        fn rect(g: &Geo, r: egui::Rect) -> Rect {
            let (sx, sy) = Self::screen(g);
            let k = g.ppp as f64;
            Rect { left: sx + r.min.x as f64 * k, top: sy + r.min.y as f64 * k, width: r.width() as f64 * k, height: r.height() as f64 * k }
        }
    }
    impl Layout for DocLayout {
        fn bounds(&self) -> Rect {
            let g = self.0.lock().unwrap_or_else(|e| e.into_inner());
            Self::rect(&g, g.area)
        }
        fn char_rect(&self, index: usize) -> Rect {
            let g = self.0.lock().unwrap_or_else(|e| e.into_inner());
            let Some(gal) = &g.galley else { return Rect::default() };
            let a = gal.pos_from_cursor(CCursor::new(index));
            let b = gal.pos_from_cursor(CCursor::new(index + 1));
            // the character reaches to the next one on the same row (a caret box at a row's end)
            let w = if (b.min.y - a.min.y).abs() < 0.5 && b.min.x > a.min.x { b.min.x - a.min.x } else { 1.0 };
            let r = egui::Rect::from_min_size(a.min, egui::vec2(w, a.height())).translate(g.pos.to_vec2());
            Self::rect(&g, r)
        }
        fn index_at(&self, x: f64, y: f64) -> Option<usize> {
            let g = self.0.lock().unwrap_or_else(|e| e.into_inner());
            let gal = g.galley.as_ref()?;
            let (sx, sy) = Self::screen(&g);
            let k = g.ppp as f64;
            let p = egui::vec2(((x - sx) / k) as f32 - g.pos.x, ((y - sy) / k) as f32 - g.pos.y);
            Some(gal.cursor_from_pos(p).index.0)
        }
        fn line_starts(&self) -> Option<Vec<usize>> {
            let g = self.0.lock().unwrap_or_else(|e| e.into_inner());
            let gal = g.galley.as_ref()?;
            Some(super::line_starts_of(gal.rows.iter().map(|r| r.char_count_including_newline().0), &g.whole))
        }
    }

    struct DocActions(Arc<Mutex<Pending>>, egui::Context);
    impl Actions for DocActions {
        fn select(&self, range: Range<usize>) {
            self.0.lock().unwrap_or_else(|e| e.into_inner()).select = Some(range);
            self.1.request_repaint();
        }
        fn scroll_into_view(&self, range: Range<usize>) {
            // the caret goes there; the document scrolls to the caret
            self.select(range.start..range.start);
        }
        fn focus(&self) {
            self.0.lock().unwrap_or_else(|e| e.into_inner()).focus = true;
            self.1.request_repaint();
        }
    }

    unsafe extern "system" fn child_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_GETOBJECT => {
                    let d = doc();
                    let r = d.as_ref().and_then(|d| d.handle_get_object(w, l));
                    log(|| format!("WM_GETOBJECT lparam {} doc {} answered {:?}", l as i32, d.is_some(), r));
                    if let Some(r) = r {
                        return r;
                    }
                    DefWindowProcW(h, msg, w, l)
                }
                WM_SETFOCUS | WM_KILLFOCUS => {
                    log(|| format!("{}", if msg == WM_SETFOCUS { "WM_SETFOCUS" } else { "WM_KILLFOCUS" }));
                    if let Some(d) = doc() {
                        d.set_focused(msg == WM_SETFOCUS);
                    }
                    0
                }
                // Keys go to the main window, which makes their characters again itself (the
                // ones Windows made for this window are taken out, so none comes twice).
                WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
                    let mut m: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut m, h, WM_CHAR, WM_SYSDEADCHAR, PM_REMOVE) != 0 {
                        let (c, k) = (m.wParam, m.message);
                        log(|| format!("  dropped char {c:#x} (message {k:#x})"));
                    }
                    log(|| format!("key message {msg:#x} vk {w:#x} lparam {l:#x}: to the main window"));
                    let parent = *PARENT.lock().unwrap_or_else(|e| e.into_inner());
                    PostMessageW(parent as HWND, msg, w, l);
                    0
                }
                WM_CHAR | WM_DEADCHAR | WM_SYSCHAR | WM_SYSDEADCHAR => {
                    log(|| format!("  char {w:#x} arrived at the child (dropped)"));
                    0
                }
                WM_NCHITTEST => HTTRANSPARENT as LRESULT,
                WM_ERASEBKGND => 1,
                WM_PAINT => {
                    ValidateRect(h, std::ptr::null());
                    0
                }
                _ => DefWindowProcW(h, msg, w, l),
            }
        }
    }

    pub struct UiaDoc {
        child: isize,
        parent: isize,
        doc: Arc<AccessibleDocument>,
        geo: Arc<Mutex<Geo>>,
        pending: Arc<Mutex<Pending>>,
        sent: Option<Content>,
        rows: (usize, i32),
        mathml: HashMap<(String, bool), String>,
        last_want: std::cell::Cell<bool>,
        last_focus: std::cell::Cell<isize>,
    }

    impl UiaDoc {
        /// The child window and its document, for the main window `parent`.
        pub fn create(parent: isize, ctx: egui::Context) -> Option<UiaDoc> {
            unsafe {
                let class: Vec<u16> = "MathNotebookDocument\0".encode_utf16().collect();
                let instance = GetModuleHandleW(std::ptr::null());
                let wc = WNDCLASSW { lpfnWndProc: Some(child_proc), hInstance: instance, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
                RegisterClassW(&wc); // (again after the first time: it is already there, which is fine)
                let name: Vec<u16> = "Document\0".encode_utf16().collect();
                let child = CreateWindowExW(0, class.as_ptr(), name.as_ptr(), WS_CHILD, 0, 0, 0, 0, parent as HWND, std::ptr::null_mut(), instance, std::ptr::null());
                if child.is_null() {
                    return None;
                }
                *PARENT.lock().unwrap_or_else(|e| e.into_inner()) = parent;
                let geo = Arc::new(Mutex::new(Geo { galley: None, pos: egui::Pos2::ZERO, area: egui::Rect::NOTHING, parent, ppp: 1.0, whole: vec![] }));
                let pending = Arc::new(Mutex::new(Pending::default()));
                // Word-compatible (NVDA without the add-on) and the library's own MathNotebook.MathML (the add-on)
                // (moving by character onto an equation's first character says just that character,
                // not the whole equation again)
                // (moving by word onto an equation says its maths once, without its typed form after
                // it; moving by character still reads the typed characters. It needs a maths reader,
                // and NVDA has MathCAT built in.)
                let options = Options {
                    name: "Document".into(),
                    automation_id: "Document".into(),
                    mathml_property: true,
                    object_on_its_first_character: false,
                    math_text_only_in_pieces: true,
                    // NVDA's questions are answered at once, not when this window's thread has
                    // finished drawing: measured, the caret moves 1.5 ms after a key, but on the
                    // window's thread NVDA's next question waits about 115 ms. (MATH_NOTEBOOK_UIA_ONE_THREAD=1
                    // answers on the window's thread again, to compare.)
                    answer_on_any_thread: std::env::var("MATH_NOTEBOOK_UIA_ONE_THREAD").as_deref() != Ok("1"),
                    ..Default::default()
                };
                let doc = Arc::new(AccessibleDocument::new(child as isize, options, Arc::new(DocLayout(geo.clone())), Arc::new(DocActions(pending.clone(), ctx))));
                *DOC.lock().unwrap_or_else(|e| e.into_inner()) = Some(doc.clone());
                // shown only now: a screen reader that asks at once finds the document already there
                ShowWindow(child, SW_SHOWNA);
                log(|| format!("created: child {:x}, parent {:x}, maths property {}", child as isize, parent, doc.math_property_registered()));
                Some(UiaDoc { child: child as isize, parent, doc, geo, pending, sent: None, rows: (0, 0), mathml: HashMap::new(), last_want: Default::default(), last_focus: Default::default() })
            }
        }

        /// Whether NVDA's maths property could be registered (it can, on Windows 10 and later).
        pub fn math_ready(&self) -> bool {
            self.doc.math_property_registered()
        }

        /// Where the text is now (after each frame's layout).
        pub fn set_geometry(&mut self, galley: Arc<egui::Galley>, pos: egui::Pos2, area: egui::Rect, ppp: f32, whole: Vec<Range<usize>>) {
            let mut changed = false;
            let rows = (galley.rows.len(), (galley.rect.width() * 10.0) as i32);
            {
                let mut g = self.geo.lock().unwrap_or_else(|e| e.into_inner());
                g.galley = Some(galley);
                g.pos = pos;
                g.area = area;
                g.ppp = ppp;
                if g.whole != whole {
                    g.whole = whole;
                    changed = true;
                }
            }
            if rows != self.rows || changed {
                self.rows = rows;
                self.doc.layout_changed(); // the lines wrap differently now
            }
        }

        /// An equation's MathML, made once (Temml, the same as the editor's).
        pub fn mathml(&mut self, latex: &str, display: bool) -> String {
            self.mathml
                .entry((latex.to_string(), display))
                .or_insert_with(|| crate::speech::latex_to_mathml(latex, display).unwrap_or_default())
                .clone()
        }

        /// The document's content now; screen readers are told only what changed.
        pub fn sync(&mut self, content: Content) {
            match &self.sent {
                Some(s) if s.text == content.text && s.objects == content.objects && s.headings == content.headings => {
                    if s.selection != content.selection {
                        self.doc.set_selection(content.selection.clone());
                        self.sent = Some(content);
                    }
                }
                _ => {
                    let new_line = self.sent.as_ref().is_some_and(|sent| typed_line_break(sent, &content));
                    self.doc.update(content.clone());
                    self.sent = Some(content);
                    // Enter: "new line". NVDA itself says
                    // nothing on an empty new line. It waits for a typed word's echo to finish.
                    if new_line {
                        self.doc.announce("new line");
                    }
                }
            }
        }

        /// The labels the document should have now: others are removed, these set (a label that
        /// has not changed is left as it is).
        pub fn sync_labels(&mut self, wanted: Vec<(String, accessible_doc::Label)>) {
            for (id, _) in self.doc.labels() {
                if !wanted.iter().any(|(w, _)| *w == id) {
                    self.doc.remove_label(&id);
                }
            }
            for (id, label) in wanted {
                self.doc.set_label(&id, label);
            }
        }

        /// Only the caret or the selection moved.
        pub fn sync_selection(&mut self, selection: Range<usize>) {
            if let Some(s) = &mut self.sent
                && s.selection != selection
            {
                s.selection = selection.clone();
                self.doc.set_selection(selection);
            }
        }

        /// The keyboard focus: in the child while the document is being edited, else in the main
        /// window (dialogs, graph mode). Only while this program is the one in front.
        pub fn want_focus(&self, want: bool) {
            unsafe {
                let fg = GetForegroundWindow() as isize;
                let f = GetFocus() as isize;
                if want != self.last_want.get() || f != self.last_focus.get() {
                    self.last_want.set(want);
                    self.last_focus.set(f);
                    let (p, c) = (self.parent, self.child);
                    log(|| format!("want focus {want}: foreground {}, focus {}", if fg == p { "main" } else { "other" }, if f == p { "main" } else if f == c { "child" } else { "other" }));
                }
                if fg != self.parent {
                    return;
                }
                if want && f == self.parent {
                    SetFocus(self.child as HWND);
                } else if !want && f == self.child {
                    SetFocus(self.parent as HWND);
                }
            }
        }

        /// What a screen reader asked for since the last frame.
        pub fn take_pending(&self) -> Pending {
            std::mem::take(&mut *self.pending.lock().unwrap_or_else(|e| e.into_inner()))
        }
    }

    impl Drop for UiaDoc {
        fn drop(&mut self) {
            unsafe {
                if GetFocus() as isize == self.child {
                    SetFocus(self.parent as HWND);
                }
                *DOC.lock().unwrap_or_else(|e| e.into_inner()) = None;
                DestroyWindow(self.child as HWND);
            }
        }
    }

    /// Whether the change from `old` to `new` is a typed line break: one change to the text
    /// that puts a line break in, with the caret left just after a line break.
    fn typed_line_break(old: &Content, new: &Content) -> bool {
        let caret = new.selection.end;
        if new.selection.start != caret || caret == 0 || old.text == new.text {
            return false;
        }
        let (before, after): (Vec<char>, Vec<char>) = (old.text.chars().collect(), new.text.chars().collect());
        let Some(edit) = accessible_doc::text::Edit::between(&before, &after) else { return false };
        edit.inserted >= 1 && after.get(caret - 1) == Some(&'\n') && (after.get(edit.start) == Some(&'\n') || edit.inserted == 1)
    }

    /// Helpers to build the content.
    pub fn object(range: Range<usize>, mathml: String, name: String) -> Object {
        Object { range, kind: ObjectKind::Math { mathml }, name }
    }
    pub fn heading(paragraph: usize, level: u8) -> Heading {
        Heading { paragraph, level }
    }
}

#[cfg(windows)]
pub use imp::*;

/// Where each line starts for a screen reader: each row on the screen is a line (`rows`: their
/// lengths), but a stretch in `whole` (a graph's description) is one line however many rows it takes.
pub fn line_starts_of(rows: impl Iterator<Item = usize>, whole: &[std::ops::Range<usize>]) -> Vec<usize> {
    let mut out = vec![];
    let mut at = 0;
    for n in rows {
        if !whole.iter().any(|w| w.start < at && at <= w.end) {
            out.push(at);
        }
        at += n;
    }
    out
}

#[test]
fn a_graph_line_is_one_line() {
    // "Before" | a graph of 30 characters on three rows | "After" on two rows
    assert_eq!(line_starts_of([7, 12, 10, 9, 4, 2].into_iter(), &[7..37]), [0, 7, 38, 42]);
    assert_eq!(line_starts_of([7, 12].into_iter(), &[]), [0, 7]);
}
