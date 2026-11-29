#![allow(non_upper_case_globals)]
//! The UI Automation providers: the document (root fragment, with the Text pattern), one child
//! fragment for each embedded object, and text ranges.
use crate::text::Text;
use crate::{Actions, Content, Label, Layout, MATHML_PROPERTY_GUID, MATHML_PROPERTY_NAME, ObjectKind, Options, Rect, Unit, WORD_MATHML_GUID};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_R8, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows_core::{AsImpl, BOOL, BSTR, GUID, HRESULT, IUnknown, IUnknownImpl, Interface, PCWSTR, Ref, Result, implement};

struct State {
    content: Content,
    text: Text,
    focused: bool,
    /// Bumped on every change, so child elements of an older content know they are gone.
    generation: u64,
    /// The labels by their id, each with a number of its own (for its runtime id).
    labels: std::collections::BTreeMap<String, (Label, u32)>,
    next_label: u32,
}

/// One of the document's child elements.
#[derive(Clone, PartialEq)]
enum ChildRef {
    Object(usize),
    Label(String),
}

impl State {
    /// The document's child elements, in order: the objects, then the labels by where they start.
    fn children(&self) -> Vec<ChildRef> {
        let mut out: Vec<ChildRef> = (0..self.content.objects.len()).map(ChildRef::Object).collect();
        let mut labels: Vec<(&String, usize)> = self.labels.iter().map(|(id, (l, _))| (id, l.range.start)).collect();
        labels.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(b.0)));
        out.extend(labels.into_iter().map(|(id, _)| ChildRef::Label(id.clone())));
        out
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
    }
}

/// The child just before or after this one, in the document's order.
fn neighbour(shared: &Arc<Shared>, me: &ChildRef, forward: bool, root: Option<IRawElementProviderFragmentRoot>) -> Result<IRawElementProviderFragment> {
    let all = shared.with(|s| s.children());
    let Some(i) = all.iter().position(|c| c == me) else { return null_ok() };
    let j = if forward { i.checked_add(1) } else { i.checked_sub(1) };
    match j.and_then(|j| all.get(j)) {
        Some(c) => Ok(make_child(shared, c.clone(), root)),
        None => null_ok(),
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
        RangeProvider { shared: self.shared.clone(), root: self.root().ok(), span: Mutex::new((start, end)) }.into()
    }
}

impl IRawElementProviderSimple_Impl for DocProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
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
        let obj = at.and_then(|i| self.shared.with(|s| s.text.object_at(i)));
        match obj.and_then(|i| self.child(i)) {
            Some(c) => Ok(c),
            None => Ok(self.to_interface::<IRawElementProviderFragment>()),
        }
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        null_ok() // the document itself has the focus, not one of its objects
    }
}

impl ITextProvider_Impl for DocProvider_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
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
        let child = child.ok()?;
        // Our objects are named "accessible-doc-object:<n>" in their AutomationId.
        let v = unsafe { child.GetPropertyValue(UIA_AutomationIdPropertyId) }?;
        let id = BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or_default();
        let span = if let Some(label) = id.strip_prefix("accessible-doc-label:") {
            // (labels are named "accessible-doc-label:<id>")
            self.shared.with(|s| s.labels.get(label).map(|(l, _)| s.label_span(l)))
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
        let n = self.shared.with(|s| s.text.len());
        Ok(self.range(0, n))
    }
    fn SupportedTextSelection(&self) -> Result<SupportedTextSelection> {
        Ok(SupportedTextSelection_Single)
    }
}

// ---------------- embedded objects ----------------

#[implement(IRawElementProviderSimple, IRawElementProviderFragment)]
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
}

impl IRawElementProviderSimple_Impl for ObjectProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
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
        match direction {
            NavigateDirection_Parent => match &self.root {
                Some(r) => r.cast(),
                None => null_ok(),
            },
            NavigateDirection_NextSibling => neighbour(&self.shared, &ChildRef::Object(self.index), true, self.root.clone()),
            NavigateDirection_PreviousSibling => neighbour(&self.shared, &ChildRef::Object(self.index), false, self.root.clone()),
            _ => null_ok(),
        }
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
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        null_ok()
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let Some((label, _)) = self.label() else {
            return Err(windows_core::Error::from(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)));
        };
        Ok(match id {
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
        let me = ChildRef::Label(self.id.clone());
        match direction {
            NavigateDirection_Parent => match &self.root {
                Some(r) => r.cast(),
                None => null_ok(),
            },
            NavigateDirection_NextSibling => neighbour(&self.shared, &me, true, self.root.clone()),
            NavigateDirection_PreviousSibling => neighbour(&self.shared, &me, false, self.root.clone()),
            _ => null_ok(),
        }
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
    span: Mutex<(usize, usize)>,
}

impl RangeProvider_Impl {
    fn get(&self) -> (usize, usize) {
        let n = self.shared.with(|s| s.text.len());
        let (a, b) = *self.span.lock().unwrap();
        (a.min(n), b.min(n))
    }
    fn set(&self, a: usize, b: usize) {
        *self.span.lock().unwrap() = (a.min(b), a.max(b));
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
        let (a, b) = *p.span.lock().ok()?;
        Some((a, b))
    }
    fn make(&self, a: usize, b: usize) -> ITextRangeProvider {
        RangeProvider { shared: self.shared.clone(), root: self.root.clone(), span: Mutex::new((a, b)) }.into()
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
        Ok(BOOL::from(other == Some(self.get())))
    }
    fn CompareEndpoints(&self, which: TextPatternRangeEndpoint, target: Ref<ITextRangeProvider>, target_which: TextPatternRangeEndpoint) -> Result<i32> {
        let other = target.ok().ok().and_then(|r| self.other(r)).ok_or_else(|| windows_core::Error::from(windows::Win32::Foundation::E_INVALIDARG))?;
        let a = endpoint(self.get(), which) as i64;
        let b = endpoint(other, target_which) as i64;
        Ok((a - b).signum() as i32)
    }
    fn ExpandToEnclosingUnit(&self, unit: TextUnit) -> Result<()> {
        let (a, _) = self.get();
        let (s, e) = self.shared.with(|st| st.text.enclosing(a, unit_of(unit)));
        self.set(s, e);
        Ok(())
    }
    fn FindAttribute(&self, _id: UIA_TEXTATTRIBUTE_ID, _val: &VARIANT, _backward: BOOL) -> Result<ITextRangeProvider> {
        null_ok()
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
        let (a, b) = self.get();
        Ok(match id {
            UIA_IsReadOnlyAttributeId => VARIANT::from(self.shared.options.read_only),
            UIA_StyleNameAttributeId => {
                self.shared.with(|s| {
                    let para_of = |i: usize| s.text.chars[..i.min(s.text.len())].iter().filter(|c| **c == '\n').count();
                    let name = |p: usize| s.content.headings.iter().find(|h| h.paragraph == p)
                        .map(|h| format!("Heading {}", h.level.clamp(1, 9))).unwrap_or_else(|| "Normal".to_string());
                    let last = if b > a { b - 1 } else { a };
                    let (pa, pb) = (para_of(a), para_of(last));
                    if (pa..=pb).all(|p| name(p) == name(pa)) { VARIANT::from(BSTR::from(name(pa).as_str())) } else { mixed() }
                })
            }
            UIA_StyleIdAttributeId => {
                // Headings by paragraph; a range across paragraphs with different styles is mixed.
                self.shared.with(|s| {
                    let para_of = |i: usize| s.text.chars[..i.min(s.text.len())].iter().filter(|c| **c == '\n').count();
                    let style = |p: usize| s.content.headings.iter().find(|h| h.paragraph == p)
                        .map(|h| StyleId_Heading1.0 + (h.level.clamp(1, 9) as i32 - 1)).unwrap_or(StyleId_Normal.0);
                    let last = if b > a { b - 1 } else { a };
                    let (pa, pb) = (para_of(a), para_of(last));
                    if (pa..=pb).all(|p| style(p) == style(pa)) { VARIANT::from(style(pa)) } else { mixed() }
                })
            }
            _ => not_supported(),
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
        // Always the document, never an object: NVDA (as for Word) speaks an equation once, and
        // leaves out its typed form, only when the equation is a child inside the text it reads.
        // (Tested by ear with NVDA 2026.3.1: with the object as the enclosing element, NVDA said
        // the maths words and then the typed form as well.)
        match &self.root {
            Some(r) => r.cast(),
            None => null_ok(),
        }
    }
    fn GetText(&self, max: i32) -> Result<BSTR> {
        let (a, b) = self.get();
        let b = if max >= 0 { b.min(a + max as usize) } else { b };
        let hide = self.shared.options.hide_object_text_at_start;
        Ok(BSTR::from(self.shared.with(|s| {
            if !hide {
                return s.text.slice(a, b);
            }
            // Leave out each object that starts inside this range (its maths is spoken instead).
            (a..b).filter(|i| !s.text.objects.iter().any(|(os, oe)| *os >= a && *os < b && (*os..*oe).contains(i)))
                .map(|i| s.text.chars[i]).collect::<String>()
        }).as_str()))
    }
    fn Move(&self, unit: TextUnit, count: i32) -> Result<i32> {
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
        let (a, b) = self.get();
        let p = endpoint((a, b), which);
        let (to, moved) = self.shared.with(|s| s.text.move_by(p, unit_of(unit), count));
        if which == TextPatternRangeEndpoint_Start {
            *self.span.lock().unwrap() = (to, b.max(to));
        } else {
            *self.span.lock().unwrap() = (a.min(to), to);
        }
        Ok(moved)
    }
    fn MoveEndpointByRange(&self, which: TextPatternRangeEndpoint, target: Ref<ITextRangeProvider>, target_which: TextPatternRangeEndpoint) -> Result<()> {
        let other = target.ok().ok().and_then(|r| self.other(r)).ok_or_else(|| windows_core::Error::from(windows::Win32::Foundation::E_INVALIDARG))?;
        let to = endpoint(other, target_which);
        let (a, b) = self.get();
        if which == TextPatternRangeEndpoint_Start {
            *self.span.lock().unwrap() = (to, b.max(to));
        } else {
            *self.span.lock().unwrap() = (a.min(to), to);
        }
        Ok(())
    }
    fn Select(&self) -> Result<()> {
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
        let (a, b) = self.get();
        // The objects inside this range, and the object that starts where this range starts (see
        // crate::text::is_child_of_range): arriving on an equation's first character, NVDA says
        // the whole equation once, unless Options::object_on_its_first_character is off.
        let first = self.shared.options.object_on_its_first_character;
        let ids: Vec<usize> = self.shared.with(|s| s.text.objects.iter().enumerate()
            .filter(|(_, (os, oe))| crate::text::is_child_of_range((*os, *oe), (a, b), first))
            .map(|(i, _)| i).collect());
        let mut items: Vec<IUnknown> = ids.into_iter().filter_map(|i| self.object(i)).filter_map(|o| o.cast().ok()).collect();
        // and the labels found the same way (a label on an empty paragraph, by its line break)
        let labels: Vec<String> = self.shared.with(|s| {
            let mut v: Vec<(usize, String)> = s.labels.iter()
                .map(|(id, (l, _))| (s.label_span(l), id))
                .filter(|((ls, le), _)| le > ls && ((*ls >= a && *le <= b) || (b > a && *ls == a)))
                .map(|((ls, _), id)| (ls, id.clone())).collect();
            v.sort();
            v.into_iter().map(|(_, id)| id).collect()
        });
        for id in labels {
            if let Ok(u) = make_child(&self.shared, ChildRef::Label(id), self.root.clone()).cast::<IUnknown>() {
                items.push(u);
            }
        }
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
            state: Mutex::new(State { content, text, focused: false, generation: 1, labels: Default::default(), next_label: 0 }), mathml_property, own_mathml_property,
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
            let text_changed = s.content.text != content.text || s.content.objects != content.objects || s.content.headings != content.headings;
            let selection_changed = s.content.selection != content.selection;
            if text_changed {
                s.text = Text::new(&content, self.shared.layout.line_starts());
                s.generation += 1;
            }
            s.content = content;
            (text_changed, selection_changed)
        };
        unsafe {
            if UiaClientsAreListening().as_bool() {
                if text_changed {
                    let _ = UiaRaiseAutomationEvent(&self.root, UIA_Text_TextChangedEventId);
                }
                if selection_changed {
                    let _ = UiaRaiseAutomationEvent(&self.root, UIA_Text_TextSelectionChangedEventId);
                }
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

    /// Only the selection (or caret) changed.
    pub fn set_selection(&self, selection: std::ops::Range<usize>) {
        let mut c = self.shared.with(|s| s.content.clone());
        c.selection = selection;
        self.update(c);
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
