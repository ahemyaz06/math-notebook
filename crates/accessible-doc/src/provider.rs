#![allow(non_upper_case_globals)]
//! The UI Automation providers: the document (root fragment, with the Text pattern), one child
//! fragment for each embedded object, and text ranges.
use crate::text::{Edit, Text};
use crate::{Actions, Content, Label, Layout, MATHML_PROPERTY_GUID, MATHML_PROPERTY_NAME, ObjectKind, Options, Rect, Unit, WORD_MATHML_GUID};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::Globalization::LocaleNameToLCID;
use windows::Win32::System::Variant::{InitVariantFromInt32Array, VARIANT, VT_I4, VT_R8, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows_core::{AsImpl, BOOL, BSTR, GUID, HRESULT, HSTRING, IUnknown, IUnknownImpl, Interface, PCWSTR, Ref, Result, implement};

struct State {
    content: Content,
    text: Text,
    focused: bool,
    /// Bumped on every change, so child elements of an older content know they are gone.
    generation: u64,
    /// Counts the changes to the text itself, and the last of them, each with the count it
    /// made. A range a screen reader still holds from before a change is brought up to date
    /// through them (see `synced`).
    text_rev: u64,
    edits: std::collections::VecDeque<(u64, Edit)>,
    /// The labels by their id, each with a number of its own (for its runtime id).
    labels: std::collections::BTreeMap<String, (Label, u32)>,
    next_label: u32,
}

/// One of the document's elements below the document itself.
#[derive(Clone, PartialEq, Debug)]
enum ChildRef {
    /// An object, by its index in Content::objects.
    Object(usize),
    Label(String),
    /// A table, by its place in Text::tables.
    Table(usize),
    /// A table's cell: table, row, column.
    Cell(usize, usize, usize),
}

impl State {
    /// The document's own child elements, in order: the objects and the tables in the order of
    /// the text (objects inside a table belong to their cells), then the labels by where they
    /// start.
    fn children(&self) -> Vec<ChildRef> {
        self.children_of(&None)
    }

    /// The child elements of `parent` (None: the document), in order.
    fn children_of(&self, parent: &Option<ChildRef>) -> Vec<ChildRef> {
        match parent {
            None => {
                let mut out: Vec<ChildRef> = self.text.objects.iter().zip(&self.text.object_index)
                    .filter(|((os, oe), _)| self.text.cell_holding(*os, *oe).is_none())
                    .map(|(_, i)| ChildRef::Object(*i))
                    .chain((0..self.text.tables.len()).map(ChildRef::Table))
                    .collect();
                out.sort_by_key(|c| self.start_of(c));
                let mut labels: Vec<(&String, usize)> = self.labels.iter().map(|(id, (l, _))| (id, l.range.start)).collect();
                labels.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(b.0)));
                out.extend(labels.into_iter().map(|(id, _)| ChildRef::Label(id.clone())));
                out
            }
            Some(ChildRef::Table(t)) => self.text.tables.get(*t).map(|table| {
                table.rows.iter().enumerate().flat_map(|(r, row)| (0..row.len()).map(move |c| ChildRef::Cell(*t, r, c))).collect()
            }).unwrap_or_default(),
            Some(ChildRef::Cell(t, r, c)) => self.text.objects.iter().zip(&self.text.object_index)
                .filter(|((os, oe), _)| self.text.cell_holding(*os, *oe) == Some((*t, *r, *c)))
                .map(|(_, i)| ChildRef::Object(*i))
                .collect(),
            _ => vec![],
        }
    }

    /// The element `child` belongs to (None: the document).
    fn parent_of(&self, child: &ChildRef) -> Option<ChildRef> {
        match child {
            ChildRef::Object(i) => {
                let k = self.text.object_index.iter().position(|x| x == i)?;
                let (os, oe) = self.text.objects[k];
                self.text.cell_holding(os, oe).map(|(t, r, c)| ChildRef::Cell(t, r, c))
            }
            ChildRef::Cell(t, _, _) => Some(ChildRef::Table(*t)),
            _ => None,
        }
    }

    /// Where an element's text is: (start, end).
    fn span_of(&self, child: &ChildRef) -> Option<(usize, usize)> {
        match child {
            ChildRef::Object(i) => {
                let k = self.text.object_index.iter().position(|x| x == i)?;
                Some(self.text.objects[k])
            }
            ChildRef::Label(id) => self.labels.get(id).map(|(l, _)| self.label_span(l)),
            ChildRef::Table(t) => self.text.tables.get(*t).map(|x| x.span),
            ChildRef::Cell(t, r, c) => self.text.tables.get(*t)?.rows.get(*r)?.get(*c).copied(),
        }
    }

    fn start_of(&self, child: &ChildRef) -> usize {
        self.span_of(child).map(|s| s.0).unwrap_or(0)
    }

    /// The element that holds all of `a..b` (None: the document): a link the range is inside,
    /// else the table cell, else the table.
    fn enclosing(&self, a: usize, b: usize) -> Option<ChildRef> {
        if let Some(k) = self.text.object_at(a) {
            let index = self.text.object_index[k];
            if b <= self.text.objects[k].1 && matches!(self.content.objects[index].kind, ObjectKind::Link { .. }) {
                return Some(ChildRef::Object(index));
            }
        }
        if let Some((t, r, c)) = self.text.cell_holding(a, b) {
            return Some(ChildRef::Cell(t, r, c));
        }
        self.text.table_holding(a, b).map(ChildRef::Table)
    }

    /// The elements inside the range `a..b`, in the order of the text: the children of the
    /// element that holds the range (see `enclosing`) that lie in it, wholly or in part.
    fn children_in(&self, a: usize, b: usize, on_first_character: bool) -> Vec<ChildRef> {
        let parent = self.enclosing(a, b);
        if matches!(parent, Some(ChildRef::Object(_))) {
            return vec![]; // inside a link
        }
        let mut out: Vec<ChildRef> = self.children_of(&parent).into_iter().filter(|c| {
            let Some(span) = self.span_of(c) else { return false };
            match c {
                // an object: whole inside, or starting where the range starts (crate::text::is_child_of_range)
                ChildRef::Object(_) => crate::text::is_child_of_range(span, (a, b), on_first_character),
                // a label: whole inside, or starting where the range starts (a label on an empty
                // paragraph, by its line break)
                ChildRef::Label(_) => span.1 > span.0 && ((span.0 >= a && span.1 <= b) || (b > a && span.0 == a)),
                ChildRef::Table(_) | ChildRef::Cell(..) => crate::text::overlaps(span, (a, b)),
            }
        }).collect();
        out.sort_by_key(|c| self.start_of(c));
        out
    }

    /// A label on an empty paragraph (an empty range at the paragraph's start): its place. Such a
    /// paragraph reads the label's name as its text, where it would say "blank".
    fn empty_line_label_at(&self, label: &Label) -> Option<usize> {
        let n = self.text.len();
        let a = label.range.start.min(n);
        if label.range.end.min(n) != a {
            return None;
        }
        let at_start = a == 0 || self.text.chars[a - 1] == '\n';
        let empty = a == n || self.text.chars[a] == '\n';
        (at_start && empty).then_some(a)
    }
    /// Where a screen reader finds a label: its range, kept inside the text; an empty range on an
    /// empty paragraph covers that paragraph's line break, so that it can be found there.
    fn label_span(&self, label: &Label) -> (usize, usize) {
        let n = self.text.len();
        let (a, b) = (label.range.start.min(n), label.range.end.min(n));
        let (a, b) = (a.min(b), a.max(b));
        if a == b && a < n && self.text.chars[a] == '\n' { (a, a + 1) } else { (a, b) }
    }
}

/// A child element of the document, made for the content as it is now.
fn make_child(shared: &Arc<Shared>, child: ChildRef, root: Option<IRawElementProviderFragmentRoot>) -> IRawElementProviderFragment {
    match child {
        ChildRef::Object(index) => {
            let generation = shared.with(|s| s.generation);
            ObjectProvider { shared: shared.clone(), index, generation, root }.into()
        }
        ChildRef::Label(id) => LabelProvider { shared: shared.clone(), id, root }.into(),
        ChildRef::Table(t) => {
            let generation = shared.with(|s| s.generation);
            TableProvider { shared: shared.clone(), t, generation, root }.into()
        }
        ChildRef::Cell(t, r, c) => {
            let generation = shared.with(|s| s.generation);
            CellProvider { shared: shared.clone(), t, r, c, generation, root }.into()
        }
    }
}

/// Moving from one element to its parent, its siblings or its children, in the order of the text.
fn navigate(shared: &Arc<Shared>, me: ChildRef, direction: NavigateDirection, root: Option<IRawElementProviderFragmentRoot>) -> Result<IRawElementProviderFragment> {
    let (parent, siblings, children) = shared.with(|s| {
        let parent = s.parent_of(&me);
        let siblings = s.children_of(&parent);
        (parent, siblings, s.children_of(&Some(me.clone())))
    });
    let pick = |c: Option<&ChildRef>| match c {
        Some(c) => Ok(make_child(shared, c.clone(), root.clone())),
        None => null_ok(),
    };
    match direction {
        NavigateDirection_Parent => match parent {
            Some(p) => Ok(make_child(shared, p, root.clone())),
            None => match &root {
                Some(r) => r.cast(),
                None => null_ok(),
            },
        },
        NavigateDirection_NextSibling | NavigateDirection_PreviousSibling => {
            let Some(i) = siblings.iter().position(|c| *c == me) else { return null_ok() };
            let j = if direction == NavigateDirection_NextSibling { i.checked_add(1) } else { i.checked_sub(1) };
            pick(j.and_then(|j| siblings.get(j)))
        }
        NavigateDirection_FirstChild => pick(children.first()),
        NavigateDirection_LastChild => pick(children.last()),
        _ => null_ok(),
    }
}

struct Shared {
    hwnd: HWND,
    options: Options,
    layout: Arc<dyn Layout>,
    actions: Arc<dyn Actions>,
    state: Mutex<State>,
    mathml_property: Option<UIA_PROPERTY_ID>,
    /// The library's own MathML property (Options::mathml_property), when registered.
    own_mathml_property: Option<UIA_PROPERTY_ID>,
}
// The window handle is only passed to UI Automation, which may call from any thread.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    /// How UI Automation may call the providers: on the window's thread only (through COM), or,
    /// with Options::answer_on_any_thread, on any thread. Everything a provider reads is behind
    /// a lock either way.
    fn provider_options(&self) -> ProviderOptions {
        if self.options.answer_on_any_thread { ProviderOptions_ServerSideProvider } else { ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading }
    }
    fn with<R>(&self, f: impl FnOnce(&State) -> R) -> R {
        f(&self.state.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Word's MathML property, registered once in this program so that its id matches NVDA's.
fn register_mathml_property() -> Option<UIA_PROPERTY_ID> {
    static ID: std::sync::OnceLock<Option<i32>> = std::sync::OnceLock::new();
    let id = ID.get_or_init(|| unsafe {
        let registrar: IUIAutomationRegistrar = CoCreateInstance(&CUIAutomationRegistrar, None, CLSCTX_INPROC_SERVER).ok()?;
        let (a, b, c, d) = WORD_MATHML_GUID;
        let name: Vec<u16> = "Word.MathML".encode_utf16().chain(Some(0)).collect();
        let info = UIAutomationPropertyInfo { guid: GUID::from_values(a, b, c, d), pProgrammaticName: PCWSTR(name.as_ptr()), r#type: UIAutomationType_String };
        registrar.RegisterProperty(&info).ok()
    });
    id.map(UIA_PROPERTY_ID)
}

/// The library's own MathML property (`MathNotebook.MathML`), registered once in this program.
fn register_own_mathml_property() -> Option<UIA_PROPERTY_ID> {
    static ID: std::sync::OnceLock<Option<i32>> = std::sync::OnceLock::new();
    let id = ID.get_or_init(|| unsafe {
        let registrar: IUIAutomationRegistrar = CoCreateInstance(&CUIAutomationRegistrar, None, CLSCTX_INPROC_SERVER).ok()?;
        let (a, b, c, d) = MATHML_PROPERTY_GUID;
        let name: Vec<u16> = MATHML_PROPERTY_NAME.encode_utf16().chain(Some(0)).collect();
        let info = UIAutomationPropertyInfo { guid: GUID::from_values(a, b, c, d), pProgrammaticName: PCWSTR(name.as_ptr()), r#type: UIAutomationType_String };
        registrar.RegisterProperty(&info).ok()
    });
    id.map(UIA_PROPERTY_ID)
}

fn uia_rect(r: Rect) -> UiaRect {
    UiaRect { left: r.left, top: r.top, width: r.width, height: r.height }
}

fn null_ok<T>() -> Result<T> {
    // S_OK with a null result: "there is none".
    Err(windows_core::Error::empty())
}

unsafe fn array_of_unknowns(items: &[IUnknown]) -> *mut SAFEARRAY {
    unsafe {
        let psa = SafeArrayCreateVector(VT_UNKNOWN, 0, items.len() as u32);
        for (i, item) in items.iter().enumerate() {
            let idx = i as i32;
            let _ = SafeArrayPutElement(psa, &idx, item.as_raw());
        }
        psa
    }
}

unsafe fn array_of_f64(items: &[f64]) -> *mut SAFEARRAY {
    unsafe {
        let psa = SafeArrayCreateVector(VT_R8, 0, items.len() as u32);
        for (i, v) in items.iter().enumerate() {
            let idx = i as i32;
            let _ = SafeArrayPutElement(psa, &idx, v as *const f64 as *const _);
        }
        psa
    }
}

unsafe fn array_of_i32(items: &[i32]) -> *mut SAFEARRAY {
    unsafe {
        let psa = SafeArrayCreateVector(VT_I4, 0, items.len() as u32);
        for (i, v) in items.iter().enumerate() {
            let idx = i as i32;
            let _ = SafeArrayPutElement(psa, &idx, v as *const i32 as *const _);
        }
        psa
    }
}

fn not_supported() -> VARIANT {
    unsafe { UiaGetReservedNotSupportedValue() }.map(VARIANT::from).unwrap_or_default()
}

fn mixed() -> VARIANT {
    unsafe { UiaGetReservedMixedAttributeValue() }.map(VARIANT::from).unwrap_or_default()
}

fn unit_of(u: TextUnit) -> Unit {
    match u {
        TextUnit_Character => Unit::Character,
        TextUnit_Format => Unit::Format,
        TextUnit_Word => Unit::Word,
        TextUnit_Line => Unit::Line,
        TextUnit_Paragraph => Unit::Paragraph,
        TextUnit_Page => Unit::Page,
        _ => Unit::Document,
    }
}

// ---------------- a log of what was asked ----------------

/// ACCESSIBLE_DOC_LOG=file: one line for each thing a screen reader asked and each thing it was
/// told, with the time in milliseconds (the last five digits of the clock's seconds, as
/// thousandths) and the thread. No text of the document is written. It is for finding where
/// time goes between a key press and speech. Without the variable this costs one check.
fn trace(what: &str) {
    static LOG: std::sync::OnceLock<Option<Mutex<std::fs::File>>> = std::sync::OnceLock::new();
    let log = LOG.get_or_init(|| {
        let path = std::env::var_os("ACCESSIBLE_DOC_LOG")?;
        std::fs::OpenOptions::new().create(true).append(true).open(path).ok().map(Mutex::new)
    });
    if let Some(file) = log {
        use std::io::Write;
        let micros = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros() % 100_000_000).unwrap_or(0);
        if let Ok(mut f) = file.lock() {
            let _ = writeln!(f, "{:>9.3} {:?} {what}", micros as f64 / 1000.0, std::thread::current().id());
        }
    }
}

// ---------------- text attributes ----------------

/// The value of one text attribute at one place.
#[derive(Clone, Debug, PartialEq)]
enum Attr {
    /// The document says nothing about this attribute.
    NotSupported,
    Bool(bool),
    Int(i32),
    Number(f64),
    Words(String),
    /// A list of numbers (the annotation types: spelling error, grammar error).
    Ints(Vec<i32>),
}

impl Attr {
    fn variant(&self) -> VARIANT {
        match self {
            Attr::NotSupported => not_supported(),
            Attr::Bool(b) => VARIANT::from(*b),
            Attr::Int(i) => VARIANT::from(*i),
            Attr::Number(f) => VARIANT::from(*f),
            Attr::Words(s) => VARIANT::from(BSTR::from(s.as_str())),
            Attr::Ints(v) => unsafe { InitVariantFromInt32Array(v) }.unwrap_or_default(),
        }
    }
}

/// 0xRRGGBB as Windows' COLORREF (0x00BBGGRR), which is what UI Automation's colours are.
fn colorref(rgb: u32) -> i32 {
    (((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)) as i32
}

/// A locale name ("fr-FR") as Windows' number for it (an LCID), which is what the language
/// attribute is. None for a name Windows does not know.
fn lcid(name: &str) -> Option<i32> {
    let id = unsafe { LocaleNameToLCID(&HSTRING::from(name), 0) };
    (id != 0).then_some(id as i32)
}

/// The attribute `id` of the character at `pos`.
fn attr_at(options: &Options, s: &State, pos: usize, id: UIA_TEXTATTRIBUTE_ID) -> Attr {
    let heading = || s.text.heading_level(s.text.paragraph_of(pos)).map(|l| l.clamp(1, 9) as i32);
    match id {
        UIA_IsReadOnlyAttributeId => return Attr::Bool(options.read_only),
        UIA_StyleNameAttributeId => return Attr::Words(heading().map(|l| format!("Heading {l}")).unwrap_or_else(|| "Normal".to_string())),
        UIA_StyleIdAttributeId => return Attr::Int(heading().map(|l| StyleId_Heading1.0 + l - 1).unwrap_or(StyleId_Normal.0)),
        _ => {}
    }
    if s.text.runs.is_empty() {
        return Attr::NotSupported; // no spans were given: nothing is claimed about formatting
    }
    let style = s.text.style_at(pos);
    let line = |on: bool| Attr::Int(if on { TextDecorationLineStyle_Single.0 } else { TextDecorationLineStyle_None.0 });
    match id {
        UIA_FontWeightAttributeId => Attr::Int(if style.bold { 700 } else { 400 }),
        UIA_IsItalicAttributeId => Attr::Bool(style.italic),
        UIA_UnderlineStyleAttributeId => line(style.underline),
        UIA_StrikethroughStyleAttributeId => line(style.strikethrough),
        UIA_IsSuperscriptAttributeId => Attr::Bool(style.superscript),
        UIA_IsSubscriptAttributeId => Attr::Bool(style.subscript),
        UIA_FontNameAttributeId => style.font.clone().map(Attr::Words).unwrap_or(Attr::NotSupported),
        UIA_FontSizeAttributeId => style.size.map(Attr::Number).unwrap_or(Attr::NotSupported),
        UIA_ForegroundColorAttributeId => style.color.map(|c| Attr::Int(colorref(c))).unwrap_or(Attr::NotSupported),
        UIA_BackgroundColorAttributeId => style.background.map(|c| Attr::Int(colorref(c))).unwrap_or(Attr::NotSupported),
        UIA_CultureAttributeId => style.language.as_deref().and_then(lcid).map(Attr::Int).unwrap_or(Attr::NotSupported),
        UIA_AnnotationTypesAttributeId => {
            let mut v = Vec::new();
            if style.spelling_error {
                v.push(AnnotationType_SpellingError.0);
            }
            if style.grammar_error {
                v.push(AnnotationType_GrammarError.0);
            }
            Attr::Ints(v)
        }
        _ => Attr::NotSupported,
    }
}

/// The pieces of a..b within which no attribute changes (formatting runs), in order.
fn pieces(s: &State, a: usize, b: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut p = a;
    while p < b {
        let q = s.text.next_boundary(p, Unit::Format).min(b);
        out.push((p, q));
        p = q;
    }
    out
}

/// The attribute `id` over a..b: its one value, or None when it changes inside the range.
/// (An empty range has the value at its place.)
fn attr_over(options: &Options, s: &State, a: usize, b: usize, id: UIA_TEXTATTRIBUTE_ID) -> Option<Attr> {
    let first = attr_at(options, s, a, id);
    pieces(s, a, b).iter().skip(1).all(|(p, _)| attr_at(options, s, *p, id) == first).then_some(first)
}

/// Whether a place with the value `have` is one a search for `wanted` is looking for.
/// (`wanted` is what the client handed over: for the annotation types a client may ask for one
/// type, and a place marked with it and with another type as well still counts.)
fn attr_matches(have: &Attr, wanted: &VARIANT) -> bool {
    match have {
        Attr::NotSupported => false,
        Attr::Bool(b) => bool::try_from(wanted).ok() == Some(*b),
        Attr::Int(i) => i32::try_from(wanted).ok() == Some(*i),
        Attr::Number(f) => f64::try_from(wanted).ok() == Some(*f),
        Attr::Words(w) => BSTR::try_from(wanted).map(|b| b.to_string() == *w).unwrap_or(false),
        Attr::Ints(v) => i32::try_from(wanted).map(|i| v.contains(&i)).unwrap_or(false),
    }
}

// ---------------- the document ----------------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, ITextProvider)]
struct DocProvider {
    shared: Arc<Shared>,
}

impl DocProvider_Impl {
    fn root(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface::<IRawElementProviderFragmentRoot>())
    }
    fn child(&self, index: usize) -> Option<IRawElementProviderFragment> {
        let (count, generation) = self.shared.with(|s| (s.content.objects.len(), s.generation));
        (index < count).then(|| ObjectProvider { shared: self.shared.clone(), index, generation, root: self.root().ok() }.into())
    }
    fn range(&self, start: usize, end: usize) -> ITextRangeProvider {
        let rev = self.shared.with(|s| s.text_rev);
        RangeProvider { shared: self.shared.clone(), root: self.root().ok(), span: Mutex::new((start, end, rev)) }.into()
    }
}

impl IRawElementProviderSimple_Impl for DocProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(self.shared.provider_options())
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_TextPatternId {
            return Ok(self.to_interface::<ITextProvider>().cast()?);
        }
        null_ok()
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let o = &self.shared.options;
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_DocumentControlTypeId.0),
            UIA_NamePropertyId => VARIANT::from(BSTR::from(o.name.as_str())),
            UIA_AutomationIdPropertyId => VARIANT::from(BSTR::from(o.effective_automation_id().as_str())),
            UIA_IsKeyboardFocusablePropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId
            | UIA_IsTextPatternAvailablePropertyId | UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(self.shared.with(|s| s.focused)),
            UIA_ProviderDescriptionPropertyId => VARIANT::from(BSTR::from("accessible-doc")),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(self.shared.hwnd) }
    }
}

impl IRawElementProviderFragment_Impl for DocProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let all = self.shared.with(|s| s.children());
        let pick = match direction {
            NavigateDirection_FirstChild => all.first(),
            NavigateDirection_LastChild => all.last(),
            _ => None, // the window's own provider gives the parent and siblings
        };
        match pick {
            Some(c) => Ok(make_child(&self.shared, c.clone(), self.root().ok())),
            None => null_ok(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut()) // a window-hosted root: UI Automation makes its id
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(uia_rect(self.shared.layout.bounds()))
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        self.shared.actions.focus();
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.root()
    }
}

impl IRawElementProviderFragmentRoot_Impl for DocProvider_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let at = self.shared.layout.index_at(x, y);
        let obj = at.and_then(|i| self.shared.with(|s| s.text.object_at(i).map(|k| s.text.object_index[k])));
        if let Some(c) = obj.and_then(|i| self.child(i)) {
            return Ok(c);
        }
        // a table's cell there
        match at.and_then(|i| self.shared.with(|s| s.text.cell_holding(i, i))) {
            Some((t, r, c)) => Ok(make_child(&self.shared, ChildRef::Cell(t, r, c), self.root().ok())),
            None => Ok(self.to_interface::<IRawElementProviderFragment>()),
        }
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        null_ok() // the document itself has the focus, not one of its objects
    }
}

impl ITextProvider_Impl for DocProvider_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        trace("asked: the selection");
        let (a, b) = self.shared.with(|s| {
            let n = s.text.len();
            (s.content.selection.start.min(n), s.content.selection.end.min(n))
        });
        let r: IUnknown = self.range(a.min(b), a.max(b)).cast()?;
        Ok(unsafe { array_of_unknowns(&[r]) })
    }
    fn GetVisibleRanges(&self) -> Result<*mut SAFEARRAY> {
        let n = self.shared.with(|s| s.text.len());
        let r: IUnknown = self.range(0, n).cast()?;
        Ok(unsafe { array_of_unknowns(&[r]) })
    }
    fn RangeFromChild(&self, child: Ref<IRawElementProviderSimple>) -> Result<ITextRangeProvider> {
        trace("asked: the range of an element");
        let child = child.ok()?;
        // Our objects are named "accessible-doc-object:<n>" in their AutomationId.
        let v = unsafe { child.GetPropertyValue(UIA_AutomationIdPropertyId) }?;
        let id = BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or_default();
        // The document itself: all of its text. (NVDA's links key asks this when the caret is
        // in plain text, to know how far the search goes.)
        let me = child.cast::<IUnknown>().map(|u| u.as_raw() == self.to_interface::<IUnknown>().as_raw()).unwrap_or(false);
        if me || id == self.shared.options.effective_automation_id() {
            return self.DocumentRange();
        }
        let span = if let Some(label) = id.strip_prefix("accessible-doc-label:") {
            // (labels are named "accessible-doc-label:<id>")
            self.shared.with(|s| s.labels.get(label).map(|(l, _)| s.label_span(l)))
        } else if let Some(t) = id.strip_prefix("accessible-doc-table:") {
            let t = t.parse::<usize>().ok();
            t.and_then(|t| self.shared.with(|s| s.span_of(&ChildRef::Table(t))))
        } else if let Some(cell) = id.strip_prefix("accessible-doc-cell:") {
            let n: Vec<usize> = cell.split(':').filter_map(|x| x.parse().ok()).collect();
            match n[..] {
                [t, r, c] => self.shared.with(|s| s.span_of(&ChildRef::Cell(t, r, c))),
                _ => None,
            }
        } else {
            let index = id.strip_prefix("accessible-doc-object:").and_then(|n| n.parse::<usize>().ok());
            index.and_then(|i| self.shared.with(|s| s.content.objects.get(i).map(|o| (o.range.start, o.range.end))))
        };
        match span {
            Some((a, b)) => Ok(self.range(a, b)),
            None => Err(windows_core::Error::from(windows::Win32::Foundation::E_INVALIDARG)),
        }
    }
    fn RangeFromPoint(&self, point: &UiaPoint) -> Result<ITextRangeProvider> {
        let n = self.shared.with(|s| s.text.len());
        let i = self.shared.layout.index_at(point.x, point.y).unwrap_or(n).min(n);
        Ok(self.range(i, i))
    }
    fn DocumentRange(&self) -> Result<ITextRangeProvider> {
        trace("asked: the whole text's range");
        let n = self.shared.with(|s| s.text.len());
        Ok(self.range(0, n))
    }
    fn SupportedTextSelection(&self) -> Result<SupportedTextSelection> {
        Ok(SupportedTextSelection_Single)
    }
}

// ---------------- embedded objects ----------------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IValueProvider)]
struct ObjectProvider {
    shared: Arc<Shared>,
    index: usize,
    generation: u64,
    root: Option<IRawElementProviderFragmentRoot>,
}

impl ObjectProvider_Impl {
    fn alive(&self) -> bool {
        self.shared.with(|s| s.generation == self.generation && self.index < s.content.objects.len())
    }
    fn is_link(&self) -> bool {
        self.alive() && self.shared.with(|s| matches!(s.content.objects[self.index].kind, ObjectKind::Link { .. }))
    }
}

impl IValueProvider_Impl for ObjectProvider_Impl {
    /// A link's value is its address (UI Automation hands a value on only from this pattern).
    fn Value(&self) -> Result<BSTR> {
        if !self.alive() {
            return Err(windows_core::Error::from(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)));
        }
        Ok(BSTR::from(self.shared.with(|s| match &s.content.objects[self.index].kind {
            ObjectKind::Link { url } => url.clone(),
            _ => String::new(),
        }).as_str()))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(BOOL::from(true))
    }
    fn SetValue(&self, _value: &PCWSTR) -> Result<()> {
        Err(windows_core::Error::from(HRESULT(UIA_E_INVALIDOPERATION as i32)))
    }
}

impl IInvokeProvider_Impl for ObjectProvider_Impl {
    /// A screen reader's user activated the link (Enter in NVDA's browse mode).
    fn Invoke(&self) -> Result<()> {
        trace("asked: activate a link");
        if !self.is_link() {
            return Err(windows_core::Error::from(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)));
        }
        self.shared.actions.activate(self.index);
        unsafe {
            if UiaClientsAreListening().as_bool() {
                let _ = UiaRaiseAutomationEvent(&self.to_interface::<IRawElementProviderSimple>(), UIA_Invoke_InvokedEventId);
            }
        }
        Ok(())
    }
}

impl IRawElementProviderSimple_Impl for ObjectProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(self.shared.provider_options())
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        // a link can be activated, and has its address as its value
        if pattern == UIA_InvokePatternId && self.is_link() {
            return Ok(self.to_interface::<IInvokeProvider>().cast()?);
        }
        if pattern == UIA_ValuePatternId && self.is_link() {
            return Ok(self.to_interface::<IValueProvider>().cast()?);
        }
        null_ok()
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        if !self.alive() {
            return Err(windows_core::Error::from(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)));
        }
        let obj = self.shared.with(|s| s.content.objects[self.index].clone());
        if Some(id) == self.shared.mathml_property || Some(id) == self.shared.own_mathml_property {
            return Ok(match &obj.kind {
                ObjectKind::Math { mathml } => VARIANT::from(BSTR::from(mathml.as_str())),
                _ => VARIANT::default(),
            });
        }
        let (control, localized, aria) = match &obj.kind {
            ObjectKind::Math { .. } => (UIA_CustomControlTypeId.0, "equation", "math"),
            ObjectKind::Image => (UIA_ImageControlTypeId.0, "graphic", "img"),
            ObjectKind::Link { .. } => (UIA_HyperlinkControlTypeId.0, "link", "link"),
            ObjectKind::Other { control_type } => (*control_type, "", ""),
        };
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(control),
            UIA_LocalizedControlTypePropertyId if !localized.is_empty() => VARIANT::from(BSTR::from(localized)),
            UIA_AriaRolePropertyId if !aria.is_empty() => VARIANT::from(BSTR::from(aria)),
            UIA_NamePropertyId => VARIANT::from(BSTR::from(obj.name.as_str())),
            UIA_AutomationIdPropertyId => VARIANT::from(BSTR::from(format!("accessible-doc-object:{}", self.index).as_str())),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId | UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(false),
            UIA_IsInvokePatternAvailablePropertyId | UIA_IsValuePatternAvailablePropertyId => VARIANT::from(matches!(obj.kind, ObjectKind::Link { .. })),
            UIA_ValueValuePropertyId => match &obj.kind {
                ObjectKind::Link { url } => VARIANT::from(BSTR::from(url.as_str())),
                _ => VARIANT::default(),
            },
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        null_ok()
    }
}

impl IRawElementProviderFragment_Impl for ObjectProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if matches!(direction, NavigateDirection_FirstChild | NavigateDirection_LastChild) {
            return null_ok();
        }
        navigate(&self.shared, ChildRef::Object(self.index), direction, self.root.clone())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // Unique within the document: the object's place and the content's generation.
        Ok(unsafe { array_of_i32(&[UiaAppendRuntimeId as i32, self.index as i32 + 1, self.generation as i32]) })
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let r = self.shared.with(|s| s.content.objects.get(self.index).map(|o| o.range.clone()));
        Ok(match r {
            Some(r) => uia_rect(union_rect(self.shared.layout.as_ref(), r.start, r.end)),
            None => UiaRect::default(),
        })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.root.clone().ok_or_else(windows_core::Error::empty)
    }
}

// ---------------- labels ----------------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment)]
struct LabelProvider {
    shared: Arc<Shared>,
    id: String,
    root: Option<IRawElementProviderFragmentRoot>,
}

impl LabelProvider_Impl {
    /// The label as it is now (None: it has been removed).
    fn label(&self) -> Option<(Label, u32)> {
        self.shared.with(|s| s.labels.get(&self.id).cloned())
    }
}

impl IRawElementProviderSimple_Impl for LabelProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(self.shared.provider_options())
    }
    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        null_ok()
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let Some((label, _)) = self.label() else {
            return Err(windows_core::Error::from(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)));
        };
        // A label on an empty paragraph is that paragraph's text (its name is read as the text,
        // see GetText), so it is a Text element: NVDA reads a Text element's words and adds no
        // role. A named Group, NVDA's Word support calls "embedded object" (wordDocument.py,
        // _getControlFieldForUIAObject): the author heard "Your answer to problem 2, embedded
        // object" (2026-11-29).
        let on_empty_line = self.shared.with(|s| s.empty_line_label_at(&label).is_some());
        Ok(match id {
            UIA_ControlTypePropertyId if on_empty_line => VARIANT::from(UIA_TextControlTypeId.0),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_GroupControlTypeId.0),
            UIA_NamePropertyId => VARIANT::from(BSTR::from(label.name.as_str())),
            UIA_FullDescriptionPropertyId if !label.description.is_empty() => VARIANT::from(BSTR::from(label.description.as_str())),
            UIA_AutomationIdPropertyId => VARIANT::from(BSTR::from(format!("accessible-doc-label:{}", self.id).as_str())),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId | UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(false),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        null_ok()
    }
}

impl IRawElementProviderFragment_Impl for LabelProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if matches!(direction, NavigateDirection_FirstChild | NavigateDirection_LastChild) {
            return null_ok();
        }
        navigate(&self.shared, ChildRef::Label(self.id.clone()), direction, self.root.clone())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // Unique within the document: objects use positive numbers, labels negative ones.
        let serial = self.label().map(|(_, n)| n).unwrap_or(0);
        Ok(unsafe { array_of_i32(&[UiaAppendRuntimeId as i32, -1 - serial as i32]) })
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let span = self.shared.with(|s| s.labels.get(&self.id).map(|(l, _)| s.label_span(l)));
        Ok(match span {
            Some((a, b)) => uia_rect(union_rect(self.shared.layout.as_ref(), a, b)),
            None => UiaRect::default(),
        })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.root.clone().ok_or_else(windows_core::Error::empty)
    }
}

// ---------------- tables ----------------
//
// A table is a Table element with UI Automation's Grid pattern (how many rows and columns, and
// the cell at a row and column); each cell is a DataItem element with the GridItem pattern (its
// row, its column, and its table). That is what NVDA reads a table from in Word
// (NVDAObjects/UIA/__init__.py, _getControlFieldForUIAObject: "table-rowcount",
// "table-rownumber" and so on): "table with 3 rows and 2 columns", "row 2, column 1".

fn gone() -> windows_core::Error {
    windows_core::Error::from(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IGridProvider)]
struct TableProvider {
    shared: Arc<Shared>,
    t: usize,
    generation: u64,
    root: Option<IRawElementProviderFragmentRoot>,
}

impl TableProvider_Impl {
    /// (rows, columns), while this table is still the one the document has.
    fn size(&self) -> Option<(usize, usize)> {
        self.shared.with(|s| (s.generation == self.generation).then(|| s.text.tables.get(self.t).map(|x| (x.rows.len(), x.columns))).flatten())
    }
}

impl IRawElementProviderSimple_Impl for TableProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(self.shared.provider_options())
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_GridPatternId {
            return Ok(self.to_interface::<IGridProvider>().cast()?);
        }
        null_ok()
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let (rows, columns) = self.size().ok_or_else(gone)?;
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_TableControlTypeId.0),
            UIA_LocalizedControlTypePropertyId => VARIANT::from(BSTR::from("table")),
            UIA_AutomationIdPropertyId => VARIANT::from(BSTR::from(format!("accessible-doc-table:{}", self.t).as_str())),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId | UIA_IsEnabledPropertyId | UIA_IsGridPatternAvailablePropertyId => VARIANT::from(true),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(false),
            UIA_GridRowCountPropertyId => VARIANT::from(rows as i32),
            UIA_GridColumnCountPropertyId => VARIANT::from(columns as i32),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        null_ok()
    }
}

impl IRawElementProviderFragment_Impl for TableProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        navigate(&self.shared, ChildRef::Table(self.t), direction, self.root.clone())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // Unique within the document: [0, table] (objects start with a positive number, labels
        // with a negative one), and the content's generation.
        Ok(unsafe { array_of_i32(&[UiaAppendRuntimeId as i32, 0, self.t as i32 + 1, self.generation as i32]) })
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let span = self.shared.with(|s| s.text.tables.get(self.t).map(|x| x.span));
        Ok(span.map(|(a, b)| uia_rect(union_rect(self.shared.layout.as_ref(), a, b))).unwrap_or_default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.root.clone().ok_or_else(windows_core::Error::empty)
    }
}

impl IGridProvider_Impl for TableProvider_Impl {
    fn GetItem(&self, row: i32, column: i32) -> Result<IRawElementProviderSimple> {
        let (r, c) = (usize::try_from(row).ok(), usize::try_from(column).ok());
        let exists = self.shared.with(|s| s.generation == self.generation && matches!((r, c), (Some(r), Some(c)) if s.text.tables.get(self.t).and_then(|x| x.rows.get(r)?.get(c)).is_some()));
        match (exists, r, c) {
            (true, Some(r), Some(c)) => make_child(&self.shared, ChildRef::Cell(self.t, r, c), self.root.clone()).cast(),
            _ => Err(windows_core::Error::from(windows::Win32::Foundation::E_INVALIDARG)),
        }
    }
    fn RowCount(&self) -> Result<i32> {
        Ok(self.size().ok_or_else(gone)?.0 as i32)
    }
    fn ColumnCount(&self) -> Result<i32> {
        Ok(self.size().ok_or_else(gone)?.1 as i32)
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IGridItemProvider)]
struct CellProvider {
    shared: Arc<Shared>,
    t: usize,
    r: usize,
    c: usize,
    generation: u64,
    root: Option<IRawElementProviderFragmentRoot>,
}

impl CellProvider_Impl {
    fn span(&self) -> Option<(usize, usize)> {
        self.shared.with(|s| if s.generation == self.generation { s.span_of(&ChildRef::Cell(self.t, self.r, self.c)) } else { None })
    }
}

impl IRawElementProviderSimple_Impl for CellProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(self.shared.provider_options())
    }
    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_GridItemPatternId {
            return Ok(self.to_interface::<IGridItemProvider>().cast()?);
        }
        null_ok()
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        self.span().ok_or_else(gone)?;
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_DataItemControlTypeId.0),
            UIA_LocalizedControlTypePropertyId => VARIANT::from(BSTR::from("cell")),
            UIA_AutomationIdPropertyId => VARIANT::from(BSTR::from(format!("accessible-doc-cell:{}:{}:{}", self.t, self.r, self.c).as_str())),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId | UIA_IsEnabledPropertyId | UIA_IsGridItemPatternAvailablePropertyId => VARIANT::from(true),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(false),
            UIA_GridItemRowPropertyId => VARIANT::from(self.r as i32),
            UIA_GridItemColumnPropertyId => VARIANT::from(self.c as i32),
            UIA_GridItemRowSpanPropertyId | UIA_GridItemColumnSpanPropertyId => VARIANT::from(1i32),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        null_ok()
    }
}

impl IRawElementProviderFragment_Impl for CellProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        navigate(&self.shared, ChildRef::Cell(self.t, self.r, self.c), direction, self.root.clone())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(unsafe { array_of_i32(&[UiaAppendRuntimeId as i32, 0, self.t as i32 + 1, self.r as i32 + 1, self.c as i32 + 1, self.generation as i32]) })
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(self.span().map(|(a, b)| uia_rect(union_rect(self.shared.layout.as_ref(), a, b))).unwrap_or_default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        self.root.clone().ok_or_else(windows_core::Error::empty)
    }
}

impl IGridItemProvider_Impl for CellProvider_Impl {
    fn Row(&self) -> Result<i32> {
        self.span().ok_or_else(gone)?;
        Ok(self.r as i32)
    }
    fn Column(&self) -> Result<i32> {
        self.span().ok_or_else(gone)?;
        Ok(self.c as i32)
    }
    fn RowSpan(&self) -> Result<i32> {
        Ok(1)
    }
    fn ColumnSpan(&self) -> Result<i32> {
        Ok(1)
    }
    fn ContainingGrid(&self) -> Result<IRawElementProviderSimple> {
        self.span().ok_or_else(gone)?;
        make_child(&self.shared, ChildRef::Table(self.t), self.root.clone()).cast()
    }
}

fn union_rect(layout: &dyn Layout, start: usize, end: usize) -> Rect {
    let rects: Vec<Rect> = (start..end.max(start + 1)).map(|i| layout.char_rect(i)).collect();
    let left = rects.iter().map(|r| r.left).fold(f64::INFINITY, f64::min);
    let top = rects.iter().map(|r| r.top).fold(f64::INFINITY, f64::min);
    let right = rects.iter().map(|r| r.left + r.width).fold(f64::NEG_INFINITY, f64::max);
    let bottom = rects.iter().map(|r| r.top + r.height).fold(f64::NEG_INFINITY, f64::max);
    Rect { left, top, width: (right - left).max(0.0), height: (bottom - top).max(0.0) }
}

// ---------------- text ranges ----------------

#[implement(ITextRangeProvider)]
struct RangeProvider {
    shared: Arc<Shared>,
    root: Option<IRawElementProviderFragmentRoot>,
    /// Start, end, and the count of text changes (State::text_rev) these two belong to.
    span: Mutex<(usize, usize, u64)>,
}

/// A range's start and end in the text as it is now.
///
/// A screen reader keeps ranges across changes to the text. NVDA remembers the last selection
/// to say what was selected or unselected, and after the selected text was deleted its old
/// range pointed at whatever text stood at those numbers now: NVDA said that text, or nothing,
/// and "unselected" (the author, 2026-11-29). So a range that holds text follows each change, as
/// a range in Word does: over deleted text it becomes empty.
///
/// An empty range (a caret's place) keeps its numbers. NVDA finds out that the caret moved by
/// comparing its old place with the new one, and after Backspace the two would be the same
/// place if the old one followed the change.
fn synced(range: &RangeProvider) -> (usize, usize) {
    let (a, b) = synced_numbers(range);
    let n = range.shared.with(|s| s.text.len());
    (a.min(n), b.min(n))
}

/// The same, but a place past the end of the text is left there. Two ranges are compared by
/// these numbers: after Backspace at the very end of the text, the caret's old place is past
/// the end, and it must not look like the caret's new place at the end (NVDA would think the
/// caret had not moved, and say nothing for the deleted character).
fn synced_numbers(range: &RangeProvider) -> (usize, usize) {
    range.shared.with(|s| {
        let mut span = range.span.lock().unwrap_or_else(|e| e.into_inner());
        let (mut a, mut b, rev) = *span;
        if rev != s.text_rev {
            if a != b {
                for (_, edit) in s.edits.iter().filter(|(made, _)| *made > rev) {
                    let after = edit.range_after(a..b);
                    (a, b) = (after.start, after.end);
                }
            }
            *span = (a, b, s.text_rev);
        }
        (a, b)
    })
}

impl RangeProvider_Impl {
    fn get(&self) -> (usize, usize) {
        synced(self)
    }
    fn set(&self, a: usize, b: usize) {
        let rev = self.shared.with(|s| s.text_rev);
        *self.span.lock().unwrap_or_else(|e| e.into_inner()) = (a.min(b), a.max(b), rev);
    }
    /// The span of another range, when it is one of this library's own. A client may hand back
    /// a range of some other text provider (UI Automation's rule: answer E_INVALIDARG then);
    /// reading that one as ours would read memory that is not ours. Every range of ours shares
    /// one table of functions (vtable), so that is what tells them apart.
    fn other(&self, r: &ITextRangeProvider) -> Option<(usize, usize)> {
        let mine = self.to_interface::<ITextRangeProvider>();
        if !std::ptr::eq(r.vtable(), mine.vtable()) {
            return None;
        }
        let p: &RangeProvider = unsafe { r.as_impl() };
        Some(synced_numbers(p))
    }
    fn make(&self, a: usize, b: usize) -> ITextRangeProvider {
        let rev = self.shared.with(|s| s.text_rev);
        RangeProvider { shared: self.shared.clone(), root: self.root.clone(), span: Mutex::new((a, b, rev)) }.into()
    }
    fn object(&self, index: usize) -> Option<IRawElementProviderSimple> {
        let generation = self.shared.with(|s| s.generation);
        Some(ObjectProvider { shared: self.shared.clone(), index, generation, root: self.root.clone() }.into())
    }
}

fn endpoint(span: (usize, usize), which: TextPatternRangeEndpoint) -> usize {
    if which == TextPatternRangeEndpoint_Start { span.0 } else { span.1 }
}

impl ITextRangeProvider_Impl for RangeProvider_Impl {
    fn Clone(&self) -> Result<ITextRangeProvider> {
        let (a, b) = self.get();
        Ok(self.make(a, b))
    }
    fn Compare(&self, range: Ref<ITextRangeProvider>) -> Result<BOOL> {
        let other = range.ok().ok().and_then(|r| self.other(r));
        Ok(BOOL::from(other == Some(synced_numbers(self))))
    }
    fn CompareEndpoints(&self, which: TextPatternRangeEndpoint, target: Ref<ITextRangeProvider>, target_which: TextPatternRangeEndpoint) -> Result<i32> {
        let other = target.ok().ok().and_then(|r| self.other(r)).ok_or_else(|| windows_core::Error::from(windows::Win32::Foundation::E_INVALIDARG))?;
        let a = endpoint(synced_numbers(self), which) as i64;
        let b = endpoint(other, target_which) as i64;
        Ok((a - b).signum() as i32)
    }
    fn ExpandToEnclosingUnit(&self, unit: TextUnit) -> Result<()> {
        trace(&format!("asked: expand to unit {}", unit.0));
        let (a, _) = self.get();
        let (s, e) = self.shared.with(|st| st.text.enclosing(a, unit_of(unit)));
        self.set(s, e);
        Ok(())
    }
    fn FindAttribute(&self, id: UIA_TEXTATTRIBUTE_ID, val: &VARIANT, backward: BOOL) -> Result<ITextRangeProvider> {
        // The first stretch of this range (the last, searching backward) where the attribute has
        // this value: neighbouring pieces with the value are one stretch.
        let (a, b) = self.get();
        let o = &self.shared.options;
        let back = backward.as_bool();
        let found = self.shared.with(|s| {
            let mut hits: Vec<(usize, usize)> = pieces(s, a, b).into_iter().filter(|(p, _)| attr_matches(&attr_at(o, s, *p, id), val)).collect();
            if back {
                hits.reverse();
            }
            let mut stretch: Option<(usize, usize)> = None;
            for (p, q) in hits {
                match stretch {
                    None => stretch = Some((p, q)),
                    Some((s0, e0)) if !back && e0 == p => stretch = Some((s0, q)),
                    Some((s0, e0)) if back && s0 == q => stretch = Some((p, e0)),
                    Some(_) => break,
                }
            }
            stretch
        });
        match found {
            Some((p, q)) => Ok(self.make(p, q)),
            None => null_ok(),
        }
    }
    fn FindText(&self, text: &BSTR, backward: BOOL, ignore_case: BOOL) -> Result<ITextRangeProvider> {
        let (a, b) = self.get();
        let needle: Vec<char> = text.to_string().chars().collect();
        let hay = self.shared.with(|s| s.text.chars[a..b].to_vec());
        if needle.is_empty() || needle.len() > hay.len() {
            return null_ok();
        }
        let eq = |x: &char, y: &char| if ignore_case.as_bool() { x.to_lowercase().eq(y.to_lowercase()) } else { x == y };
        let fits = |i: usize| hay[i..i + needle.len()].iter().zip(&needle).all(|(x, y)| eq(x, y));
        let mut places: Box<dyn Iterator<Item = usize>> = Box::new(0..=hay.len() - needle.len());
        if backward.as_bool() {
            places = Box::new((0..=hay.len() - needle.len()).rev());
        }
        for i in places {
            if fits(i) {
                return Ok(self.make(a + i, a + i + needle.len()));
            }
        }
        null_ok()
    }
    fn GetAttributeValue(&self, id: UIA_TEXTATTRIBUTE_ID) -> Result<VARIANT> {
        trace(&format!("asked: attribute {}", id.0));
        // One value when the whole range has it; "mixed" when it changes inside the range (a
        // screen reader then asks again for smaller pieces: formatting runs, words, characters).
        let (a, b) = self.get();
        Ok(match self.shared.with(|s| attr_over(&self.shared.options, s, a, b, id)) {
            Some(value) => value.variant(),
            None => mixed(),
        })
    }
    fn GetBoundingRectangles(&self) -> Result<*mut SAFEARRAY> {
        let (a, b) = self.get();
        let layout = self.shared.layout.clone();
        // One rectangle for each line the range covers.
        let lines: Vec<(usize, usize)> = self.shared.with(|s| {
            let mut out = Vec::new();
            let mut p = a;
            while p < b {
                let (_, e) = s.text.enclosing(p, Unit::Line);
                out.push((p, e.min(b)));
                if e <= p { break; }
                p = e;
            }
            out
        });
        let mut v = Vec::new();
        for (s, e) in lines {
            let r = union_rect(layout.as_ref(), s, e);
            v.extend([r.left, r.top, r.width, r.height]);
        }
        Ok(unsafe { array_of_f64(&v) })
    }
    fn GetEnclosingElement(&self) -> Result<IRawElementProviderSimple> {
        trace("asked: the enclosing element");
        // Always the document, never an object: NVDA (as for Word) speaks an equation once, and
        // leaves out its typed form, only when the equation is a child inside the text it reads.
        // (Tested by ear with NVDA 2026.3.1: with the object as the enclosing element, NVDA said
        // the maths words and then the typed form as well.)
        //
        // A link is different: a range inside a link has the link as its enclosing element, as
        // in Word and in web pages. That is how a screen reader knows the caret is in a link (to
        // say "link" once on entering it, and to activate the link there).
        //
        // So is a table: a range inside one cell has that cell, and a range over several cells
        // the table. That is how a screen reader knows the row and column (an equation in a cell
        // is the cell's child, so it is still a child inside the text).
        let (a, b) = self.get();
        match self.shared.with(|s| s.enclosing(a, b)) {
            Some(ChildRef::Object(i)) => self.object(i).ok_or_else(windows_core::Error::empty),
            Some(c) => make_child(&self.shared, c, self.root.clone()).cast(),
            None => match &self.root {
                Some(r) => r.cast(),
                None => null_ok(),
            },
        }
    }
    fn GetText(&self, max: i32) -> Result<BSTR> {
        trace("asked: text");
        let (a, b) = self.get();
        let b = if max >= 0 { b.min(a + max as usize) } else { b };
        let hide = self.shared.options.hide_object_text_at_start;
        Ok(BSTR::from(self.shared.with(|s| {
            if !hide {
                // A picture that is whole inside this range is read by its name, in place of its
                // characters: a screen reader takes a picture's words from the text, not from its
                // name. Not in Word-compatible mode: there NVDA's Word support says the name
                // itself, and with the name in the text as well it was said twice (the author,
                // 2026-11-29: "graphic, a parabola opening upward, a parabola opening upward").
                // With Options::math_text_only_in_pieces, an equation that is whole inside a
                // range of more than one character is read as one space (its maths is said
                // instead; a range inside the equation still has its typed characters).
                let math_as_space = self.shared.options.math_text_only_in_pieces && b - a > 1;
                let mut out = String::new();
                let mut p = a;
                // (and the end of an equation that wrapped onto this line: it was said on the
                // line it starts on)
                if let Some((os, oe, k)) = s.text.object_at(a).map(|k| (s.text.objects[k].0, s.text.objects[k].1, k)) {
                    let math = matches!(s.content.objects[s.text.object_index[k]].kind, ObjectKind::Math { .. });
                    if math_as_space && math && os < a && oe < b {
                        out.push(' ');
                        p = oe;
                    }
                }
                // what is read in place of some characters: (start, end, words), in order
                let mut instead: Vec<(usize, usize, &str)> = Vec::new();
                for (k, (os, oe)) in s.text.objects.iter().enumerate() {
                    let object = &s.content.objects[s.text.object_index[k]];
                    let words = match &object.kind {
                        ObjectKind::Image if !object.name.is_empty() && !self.shared.options.word_compatible_math => Some(object.name.as_str()),
                        ObjectKind::Math { .. } if math_as_space => Some(" "),
                        _ => None,
                    };
                    if let (true, Some(words)) = (*os >= p && *oe <= b, words) {
                        instead.push((*os, *oe, words));
                    }
                }
                // A label on an empty paragraph: its name is read before the line break, as the
                // paragraph's text ("Your answer to problem 1" where NVDA would say "blank"). The
                // empty last line has no line break: there the empty range at it reads the name.
                for (label, _) in s.labels.values() {
                    if let Some(at) = s.empty_line_label_at(label)
                        && !label.name.is_empty()
                        && ((a <= at && at < b && at >= p) || (a == at && b == at && at == s.text.len()))
                    {
                        instead.push((at, at, label.name.as_str()));
                    }
                }
                instead.sort_by_key(|(start, end, _)| (*start, *end));
                for (start, end, words) in instead {
                    if start < p {
                        continue;
                    }
                    out.push_str(&s.text.slice(p, start));
                    out.push_str(words);
                    p = end;
                }
                out.push_str(&s.text.slice(p, b));
                return if max >= 0 { out.chars().take(max as usize).collect() } else { out };
            }
            // Leave out each object that starts inside this range (its maths is spoken instead).
            (a..b).filter(|i| !s.text.objects.iter().any(|(os, oe)| *os >= a && *os < b && (*os..*oe).contains(i)))
                .map(|i| s.text.chars[i]).collect::<String>()
        }).as_str()))
    }
    fn Move(&self, unit: TextUnit, count: i32) -> Result<i32> {
        trace(&format!("asked: move by unit {} x {count}", unit.0));
        let (a, b) = self.get();
        let u = unit_of(unit);
        let degenerate = a == b;
        let (moved_to, moved) = self.shared.with(|s| {
            // A range that is not empty moves from its start, as one unit.
            let start = if degenerate { a } else { s.text.enclosing(a, u).0 };
            s.text.move_by(start, u, count)
        });
        if degenerate {
            self.set(moved_to, moved_to);
        } else {
            let (s2, e2) = self.shared.with(|s| s.text.enclosing(moved_to, u));
            self.set(s2, e2);
        }
        Ok(moved)
    }
    fn MoveEndpointByUnit(&self, which: TextPatternRangeEndpoint, unit: TextUnit, count: i32) -> Result<i32> {
        trace(&format!("asked: move an end by unit {} x {count}", unit.0));
        let (a, b) = self.get();
        let p = endpoint((a, b), which);
        let (to, moved) = self.shared.with(|s| s.text.move_by(p, unit_of(unit), count));
        if which == TextPatternRangeEndpoint_Start {
            self.set(to, b.max(to));
        } else {
            self.set(a.min(to), to);
        }
        Ok(moved)
    }
    fn MoveEndpointByRange(&self, which: TextPatternRangeEndpoint, target: Ref<ITextRangeProvider>, target_which: TextPatternRangeEndpoint) -> Result<()> {
        let other = target.ok().ok().and_then(|r| self.other(r)).ok_or_else(|| windows_core::Error::from(windows::Win32::Foundation::E_INVALIDARG))?;
        let to = endpoint(other, target_which);
        let (a, b) = self.get();
        if which == TextPatternRangeEndpoint_Start {
            self.set(to, b.max(to));
        } else {
            self.set(a.min(to), to);
        }
        Ok(())
    }
    fn Select(&self) -> Result<()> {
        trace("asked: select a range");
        let (a, b) = self.get();
        self.shared.actions.select(a..b);
        Ok(())
    }
    fn AddToSelection(&self) -> Result<()> {
        Err(windows_core::Error::from(HRESULT(UIA_E_INVALIDOPERATION as i32)))
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Err(windows_core::Error::from(HRESULT(UIA_E_INVALIDOPERATION as i32)))
    }
    fn ScrollIntoView(&self, _top: BOOL) -> Result<()> {
        let (a, b) = self.get();
        self.shared.actions.scroll_into_view(a..b);
        Ok(())
    }
    fn GetChildren(&self) -> Result<*mut SAFEARRAY> {
        trace("asked: the elements in a range");
        let (a, b) = self.get();
        // The children of the element that holds this range (the document, a table, or a cell)
        // that lie in it, in the order of the text. An object counts when it is whole inside, or
        // starts where this range starts (see crate::text::is_child_of_range): arriving on an
        // equation's first character, NVDA says the whole equation once, unless
        // Options::object_on_its_first_character is off. A label on an empty paragraph is found
        // by its line break. A table or a cell counts when any of it is inside.
        let first = self.shared.options.object_on_its_first_character;
        let children = self.shared.with(|s| s.children_in(a, b, first));
        let items: Vec<IUnknown> = children.into_iter().filter_map(|c| make_child(&self.shared, c, self.root.clone()).cast::<IUnknown>().ok()).collect();
        Ok(unsafe { array_of_unknowns(&items) })
    }
}

// ---------------- the handle the program keeps ----------------

/// A document that screen readers can read, for one window. Keep it as long as the window.
pub struct AccessibleDocument {
    shared: Arc<Shared>,
    root: IRawElementProviderSimple,
}

// Safety: the providers keep all their state behind a Mutex and UI Automation may already call
// them from any thread (they are free-threaded objects); the handle only raises events and hands
// the root to UiaReturnRawElementProvider, which are allowed from any thread.
unsafe impl Send for AccessibleDocument {}
unsafe impl Sync for AccessibleDocument {}

impl AccessibleDocument {
    /// `hwnd`: the window that holds the keyboard focus while the document is used.
    pub fn new(hwnd: isize, options: Options, layout: Arc<dyn Layout>, actions: Arc<dyn Actions>) -> AccessibleDocument {
        let mathml_property = if options.word_compatible_math { register_mathml_property() } else { None };
        let own_mathml_property = if options.mathml_property { register_own_mathml_property() } else { None };
        let content = Content::default();
        let text = Text::new(&content, layout.line_starts());
        let shared = Arc::new(Shared {
            hwnd: HWND(hwnd as *mut _), options, layout, actions,
            state: Mutex::new(State { content, text, focused: false, generation: 1, text_rev: 0, edits: Default::default(), labels: Default::default(), next_label: 0 }), mathml_property, own_mathml_property,
        });
        let root: IRawElementProviderSimple = DocProvider { shared: shared.clone() }.into();
        AccessibleDocument { shared, root }
    }

    /// Whether the property NVDA reads equations from could be registered (Word-compatible mode).
    pub fn math_property_registered(&self) -> bool {
        self.shared.mathml_property.is_some()
    }

    /// Whether the library's own `MathNotebook.MathML` property could be registered
    /// ([`Options::mathml_property`]).
    pub fn own_math_property_registered(&self) -> bool {
        self.shared.own_mathml_property.is_some()
    }

    /// New content. Screen readers are told what changed (text, selection).
    pub fn update(&self, content: Content) {
        let (text_changed, selection_changed) = {
            let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            let text_changed = s.content.text != content.text || s.content.objects != content.objects || s.content.headings != content.headings || s.content.tables != content.tables;
            let spans_changed = s.content.spans != content.spans;
            let selection_changed = s.content.selection != content.selection;
            // the change to the text itself, for the ranges a screen reader still holds
            let edit = if s.content.text != content.text { Edit::between(&s.text.chars, &content.text.chars().collect::<Vec<char>>()) } else { None };
            if text_changed || spans_changed {
                s.text = Text::new(&content, self.shared.layout.line_starts());
            }
            if let Some(edit) = edit {
                s.text_rev += 1;
                let made = s.text_rev;
                s.edits.push_back((made, edit));
                if s.edits.len() > 64 {
                    s.edits.pop_front(); // (a range older than these keeps its numbers)
                }
            }
            if text_changed {
                // (new formatting alone leaves the objects as they are)
                s.generation += 1;
            }
            s.content = content;
            (text_changed || spans_changed, selection_changed)
        };
        trace(&format!("told: new content (text changed: {text_changed}, selection changed: {selection_changed})"));
        self.changed(text_changed, selection_changed);
    }

    fn changed(&self, text: bool, selection: bool) {
        unsafe {
            if UiaClientsAreListening().as_bool() {
                if text {
                    let _ = UiaRaiseAutomationEvent(&self.root, UIA_Text_TextChangedEventId);
                }
                if selection {
                    let _ = UiaRaiseAutomationEvent(&self.root, UIA_Text_TextSelectionChangedEventId);
                }
            }
        }
    }

    /// Has the screen reader say `message` ("Saved", "new line"), without moving anything. It
    /// waits its turn: what is being said is finished first (a typed word's echo, for one).
    /// It is said only while this program is the one in front. (UI Automation's notification
    /// event, Windows 10 version 1709 and later; on an older Windows nothing is said.)
    pub fn announce(&self, message: &str) {
        self.notify(message, NotificationProcessing_All);
    }

    /// As [`AccessibleDocument::announce`], but at once: what is being said is cut off.
    pub fn announce_now(&self, message: &str) {
        self.notify(message, NotificationProcessing_ImportantMostRecent);
    }

    fn notify(&self, message: &str, how: NotificationProcessing) {
        trace("told: a message to say");
        unsafe {
            if UiaClientsAreListening().as_bool() {
                let _ = UiaRaiseNotificationEvent(&self.root, NotificationKind_Other, how, &BSTR::from(message), &BSTR::from("accessible-doc"));
            }
        }
    }

    /// Gives a stretch of the text a name and a description, or changes the label with this id.
    /// The label stays until it is removed, across [`AccessibleDocument::update`]; after an edit
    /// that moves the text, set it again with its new range.
    pub fn set_label(&self, id: &str, label: Label) {
        {
            let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            let serial = match s.labels.get(id) {
                Some((old, _)) if *old == label => return,
                Some((_, n)) => *n,
                None => {
                    s.next_label += 1;
                    s.next_label
                }
            };
            s.labels.insert(id.to_string(), (label, serial));
        }
        self.labels_changed(true);
    }

    /// Removes the label with this id. An id that is not there does nothing.
    pub fn remove_label(&self, id: &str) {
        let changed = self.shared.state.lock().unwrap_or_else(|e| e.into_inner()).labels.remove(id).is_some();
        self.labels_changed(changed);
    }

    /// Removes every label.
    pub fn clear_labels(&self) {
        let changed = {
            let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            let had = !s.labels.is_empty();
            s.labels.clear();
            had
        };
        self.labels_changed(changed);
    }

    /// The labels there are now, with their ids, in id order.
    pub fn labels(&self) -> Vec<(String, Label)> {
        self.shared.with(|s| s.labels.iter().map(|(id, (l, _))| (id.clone(), l.clone())).collect())
    }

    /// Screen readers read the text again when its labels changed.
    fn labels_changed(&self, changed: bool) {
        if changed {
            unsafe {
                if UiaClientsAreListening().as_bool() {
                    let _ = UiaRaiseAutomationEvent(&self.root, UIA_Text_TextChangedEventId);
                }
            }
        }
    }

    /// Only the selection (or caret) changed. (Nothing is copied or compared but the two
    /// numbers, so this costs the same in a long document as in a short one.)
    pub fn set_selection(&self, selection: std::ops::Range<usize>) {
        let changed = {
            let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            let changed = s.content.selection != selection;
            s.content.selection = selection;
            changed
        };
        trace(&format!("told: the selection (changed: {changed})"));
        self.changed(false, changed);
    }

    /// Lines wrapped differently (the window was resized): call after the layout changed.
    pub fn layout_changed(&self) {
        let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        let content = s.content.clone();
        s.text = Text::new(&content, self.shared.layout.line_starts());
    }

    /// The window gained or lost the keyboard focus.
    pub fn set_focused(&self, focused: bool) {
        let changed = {
            let mut s = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            let c = s.focused != focused;
            s.focused = focused;
            c
        };
        if changed && focused {
            unsafe {
                if UiaClientsAreListening().as_bool() {
                    let _ = UiaRaiseAutomationEvent(&self.root, UIA_AutomationFocusChangedEventId);
                }
            }
        }
    }

    /// Answer WM_GETOBJECT for the window. Returns the result to give back, or None for
    /// requests that are not for UI Automation (then call DefWindowProc as usual).
    pub fn handle_get_object(&self, wparam: usize, lparam: isize) -> Option<isize> {
        if lparam as i32 == UiaRootObjectId {
            trace("asked: the document itself (WM_GETOBJECT)");
            let r: LRESULT = unsafe { UiaReturnRawElementProvider(self.shared.hwnd, WPARAM(wparam), LPARAM(lparam), &self.root) };
            return Some(r.0);
        }
        None
    }
}

impl Drop for AccessibleDocument {
    fn drop(&mut self) {
        unsafe {
            let _ = UiaDisconnectProvider(&self.root);
        }
    }
}
