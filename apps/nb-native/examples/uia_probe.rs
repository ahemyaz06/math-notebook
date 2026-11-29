//! Reads Version B's document the way NVDA does, through UI Automation, when the accessible
//! document is on (MATH_NOTEBOOK_UIA_DOCUMENT=1). Start nb-native with a notebook first, then:
//!   cargo run -p nb-native --example uia_probe -- "<window title>" "<the document's text>" <equations>
//! It checks NVDA's Word-document conditions, the text, each equation as a child of the text with
//! its Word.MathML and spoken name, the focus, the caret, and that typing still reaches the
//! document (a key sent through the child window's own path).
//!
//! Starting the notebook window takes the front of the screen: keys the author presses meanwhile
//! go into it. Run this only when the author has said the screen is free.
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW, PostMessageW, WM_KEYDOWN, WM_KEYUP};
use windows::core::{BSTR, GUID, HSTRING, Interface, PCWSTR, w};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (title, want_text, want_eqs) = (args[1].clone(), args[2].replace("\\n", "\n"), args[3].parse::<i32>().unwrap());
    let mut failures = 0;
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("{} {name}{}", if ok { "ok  " } else { "FAIL" }, if detail.is_empty() { String::new() } else { format!(": {detail}") });
        if !ok {
            failures += 1
        }
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).expect("UI Automation");
        let main = FindWindowW(PCWSTR::null(), &HSTRING::from(title.as_str())).expect("the notebook window is not open");
        let child = FindWindowExW(Some(main), None, w!("MathNotebookDocument"), PCWSTR::null());
        check("the document's own child window", child.is_ok(), String::new());
        let Ok(child) = child else { std::process::exit(1) };
        let el = uia.ElementFromHandle(child).expect("element");
        let id = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
        check("document control type", el.CurrentControlType().unwrap_or_default() == UIA_DocumentControlTypeId, String::new());
        check("Word-style AutomationId (NVDA's gate for maths)", id.starts_with("UIA_AutomationId_Word_Content"), id);
        check("name", el.CurrentName().map(|n| n.to_string()).unwrap_or_default() == "Document", String::new());
        let tp: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).expect("text pattern");
        let all = tp.DocumentRange().unwrap();
        let text = all.GetText(-1).unwrap().to_string();
        check("the document's text", text == want_text, format!("{text:?}"));
        // equations: children of the text, with Word.MathML for MathCAT and a spoken name
        let registrar: IUIAutomationRegistrar = CoCreateInstance(&CUIAutomationRegistrar, None, CLSCTX_INPROC_SERVER).unwrap();
        let (a, b, c, d) = accessible_doc::WORD_MATHML_GUID;
        let pname: Vec<u16> = "Word.MathML".encode_utf16().chain(Some(0)).collect();
        let info = UIAutomationPropertyInfo { guid: GUID::from_values(a, b, c, d), pProgrammaticName: PCWSTR(pname.as_ptr()), r#type: UIAutomationType_String };
        let mathml_id = UIA_PROPERTY_ID(registrar.RegisterProperty(&info).unwrap());
        let children = all.GetChildren().unwrap();
        let n = children.Length().unwrap();
        check("equations as children of the text", n == want_eqs, format!("{n}"));
        for i in 0..n {
            let e = children.GetElement(i).unwrap();
            let v: VARIANT = e.GetCurrentPropertyValue(mathml_id).unwrap_or_default();
            let mathml = BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or_default();
            check(&format!("equation {} has Word.MathML", i + 1), mathml.contains("<math"), mathml.chars().take(60).collect());
            let name = e.CurrentName().map(|n| n.to_string()).unwrap_or_default();
            check(&format!("equation {} has a spoken name", i + 1), !name.is_empty(), name);
            let r = tp.RangeFromChild(&e).unwrap();
            let typed = r.GetText(-1).unwrap().to_string();
            check(&format!("equation {} maps back to its typed text", i + 1), !typed.is_empty() && text.contains(&typed), typed);
        }
        // headings as heading styles
        let first = all.Clone().unwrap();
        first.ExpandToEnclosingUnit(TextUnit_Character).unwrap();
        let style: VARIANT = first.GetAttributeValue(UIA_StyleIdAttributeId).map(|v| v).unwrap_or_default();
        check("the first line is Heading 1", i32::try_from(&style).unwrap_or(0) == StyleId_Heading1.0, format!("{style:?}"));
        // the focus is in the document (with the window in front), and the caret is reported
        // The probe never brings the window to the front itself: the author's own key presses
        // would then go into the test window. The focus is checked only when it is in front.
        let f = uia.GetFocusedElement().ok();
        let focused = f.as_ref().and_then(|f| f.CurrentAutomationId().ok()).map(|b| b.to_string()).unwrap_or_default();
        let what = f.as_ref().map(|f| format!("{} ({}), window in front: {}", f.CurrentName().map(|n| n.to_string()).unwrap_or_default(), focused,
            windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == main)).unwrap_or_default();
        if windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == main {
            check("the keyboard focus is in the document", focused.starts_with("UIA_AutomationId_Word_Content"), what);
        } else {
            println!("skip the keyboard focus (the window is not in front): {what}");
        }
        let sel = tp.GetSelection().unwrap();
        check("a caret", sel.Length().unwrap_or(0) == 1, String::new());
        // typing still reaches the document: End (as a key through the child window), then the text is unchanged,
        // and the caret is at the end of the first line
        let caret_at = || {
            let caret = tp.GetSelection().unwrap().GetElement(0).unwrap();
            let before = all.Clone().unwrap();
            before.MoveEndpointByRange(TextPatternRangeEndpoint_End, &caret, TextPatternRangeEndpoint_Start).unwrap();
            before.GetText(-1).unwrap().to_string().chars().count()
        };
        let key = |vk: usize, scan: isize| {
            let _ = PostMessageW(Some(child), WM_KEYDOWN, WPARAM(vk), LPARAM(0x0100_0001 | (scan << 16)));
            let _ = PostMessageW(Some(child), WM_KEYUP, WPARAM(vk), LPARAM((0xC100_0001u32 as isize) | (scan << 16)));
            std::thread::sleep(std::time::Duration::from_millis(600));
        };
        println!("     caret before: {}", caret_at());
        key(0x24, 0x47); // Home
        println!("     caret after Home: {}", caret_at());
        key(0x23, 0x4F); // End
        let at = caret_at();
        println!("     text after: {:?}", tp.DocumentRange().unwrap().GetText(-1).unwrap().to_string());
        let first_line = want_text.split('\n').next().unwrap().chars().count();
        check("End, sent through the child window, moved the caret to the end of the line", at == first_line, format!("caret at {at}, line has {first_line}"));
        let _ = Interface::as_raw(&el);
    }
    println!("{}", if failures == 0 { "all checks passed".to_string() } else { format!("{failures} checks failed") });
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
