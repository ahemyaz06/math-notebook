//! Looks at a running program's accessible-doc document and says what a screen reader would find
//! in it: how many equations, links and pictures, and which equations NVDA could not read as
//! maths. It only reads: it sends no keys, moves no caret and takes no focus, so it is safe to
//! run while the program is in use.
//!
//!   cargo run -p accessible-doc --example inspect                    # the Math Notebook's document
//!   cargo run -p accessible-doc --example inspect -- AccessibleDocDemo   # a window class of your own
//!
//! The argument is the window class of the window that answers for the document (the child
//! window, when the program gave the document one).
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW};
use windows::core::{BSTR, GUID, HSTRING, PCWSTR};

/// The window of this class: a top-level one, or a child of any top-level window.
unsafe fn find(class: &str) -> Option<HWND> {
    unsafe {
        let class = HSTRING::from(class);
        if let Ok(h) = FindWindowW(&class, PCWSTR::null()) {
            return Some(h);
        }
        let mut top = FindWindowExW(None, None, PCWSTR::null(), PCWSTR::null()).ok();
        while let Some(t) = top {
            if let Ok(h) = FindWindowExW(Some(t), None, &class, PCWSTR::null()) {
                return Some(h);
            }
            top = FindWindowExW(None, Some(t), PCWSTR::null(), PCWSTR::null()).ok();
        }
        None
    }
}

fn main() {
    let class = std::env::args().nth(1).unwrap_or_else(|| "MathNotebookDocument".to_string());
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).expect("UI Automation");
        let Some(hwnd) = find(&class) else {
            println!("No window of class {class} is open.");
            std::process::exit(1);
        };
        let el = uia.ElementFromHandle(hwnd).expect("element");
        let Ok(tp) = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) else {
            println!("The window has no text pattern: it is not an accessible-doc document (or the document is turned off).");
            std::process::exit(1);
        };
        let id = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
        println!("Document: automation id {id:?} ({})", if id.starts_with("UIA_AutomationId_Word_Content") { "NVDA takes it for a Word document" } else { "not Word-compatible" });

        let registrar: IUIAutomationRegistrar = CoCreateInstance(&CUIAutomationRegistrar, None, CLSCTX_INPROC_SERVER).expect("registrar");
        let property = |guid: (u32, u16, u16, [u8; 8]), name: &str| {
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            let info = UIAutomationPropertyInfo { guid: GUID::from_values(guid.0, guid.1, guid.2, guid.3), pProgrammaticName: PCWSTR(wide.as_ptr()), r#type: UIAutomationType_String };
            UIA_PROPERTY_ID(registrar.RegisterProperty(&info).unwrap_or(0))
        };
        let word = property(accessible_doc::WORD_MATHML_GUID, "Word.MathML");
        let own = property(accessible_doc::MATHML_PROPERTY_GUID, accessible_doc::MATHML_PROPERTY_NAME);
        let words = |e: &IUIAutomationElement, p: UIA_PROPERTY_ID| {
            let v: VARIANT = e.GetCurrentPropertyValue(p).unwrap_or_default();
            BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or_default()
        };

        let started = std::time::Instant::now();
        let all = tp.DocumentRange().expect("the document's text");
        let characters = all.GetText(-1).map(|b| b.to_string().chars().count()).unwrap_or(0);
        let children = all.GetChildren().expect("the children");
        let n = children.Length().unwrap_or(0);
        let (mut equations, mut links, mut pictures, mut labels, mut others) = (0, 0, 0, 0, 0);
        let (mut no_word, mut no_own, mut no_name, mut wrapped) = (Vec::new(), 0, 0, Vec::new());
        for i in 0..n {
            let Ok(child) = children.GetElement(i) else { continue };
            let kind = child.CurrentControlType().unwrap_or_default();
            if kind == UIA_HyperlinkControlTypeId {
                links += 1;
            } else if kind == UIA_ImageControlTypeId {
                pictures += 1;
            } else if kind == UIA_GroupControlTypeId {
                labels += 1;
            } else if kind != UIA_CustomControlTypeId {
                others += 1;
            }
            if kind != UIA_CustomControlTypeId {
                continue;
            }
            equations += 1;
            let name = child.CurrentName().map(|b| b.to_string()).unwrap_or_default();
            let typed = tp.RangeFromChild(&child).ok();
            let typed_text = typed.as_ref().and_then(|r| r.GetText(60).ok()).map(|b| b.to_string()).unwrap_or_default();
            if !words(&child, word).trim_start().starts_with('<') {
                no_word.push((equations, typed_text.clone(), name.clone()));
            }
            if !words(&child, own).trim_start().starts_with('<') {
                no_own += 1;
            }
            if name.trim().is_empty() {
                no_name += 1;
            }
            // An equation that runs over the end of its (wrapped) line is in no line whole.
            if let Some(r) = typed {
                if let Ok(line) = r.Clone() {
                    let _ = line.MoveEndpointByRange(TextPatternRangeEndpoint_End, &line, TextPatternRangeEndpoint_Start);
                    let _ = line.ExpandToEnclosingUnit(TextUnit_Line);
                    if r.CompareEndpoints(TextPatternRangeEndpoint_End, &line, TextPatternRangeEndpoint_End).unwrap_or(0) > 0 {
                        wrapped.push((equations, typed_text));
                    }
                }
            }
        }
        println!("Text: {characters} characters. Elements in it: {equations} equations, {links} links, {pictures} pictures, {labels} labels, {others} others.");
        println!("Equations without Word.MathML (NVDA without an add-on cannot read these as maths): {}", no_word.len());
        for (i, typed, name) in no_word.iter().take(8) {
            println!("  equation {i}: typed {typed:?}, name {:?}", name.chars().take(60).collect::<String>());
        }
        println!("Equations without {} (the add-on's property): {no_own}", accessible_doc::MATHML_PROPERTY_NAME);
        println!("Equations without a name: {no_name}");
        println!("Equations that run over the end of a wrapped line: {}", wrapped.len());
        for (i, typed) in wrapped.iter().take(8) {
            println!("  equation {i}: typed {typed:?}");
        }
        println!("Read in {} ms.", started.elapsed().as_millis());
    }
}
