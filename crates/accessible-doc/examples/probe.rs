//! A UI Automation client that reads the demo window the way NVDA does, and checks each step.
//! Start the demo first (`DEMO_HIDDEN=1` keeps it off the screen), then:
//!   cargo run -p accessible-doc --example probe
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::{BSTR, GUID, Interface, PCWSTR, w};

fn main() {
    let mut failures = 0;
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("{} {name}{}", if ok { "ok  " } else { "FAIL" }, if detail.is_empty() { String::new() } else { format!(": {detail}") });
        if !ok { failures += 1 }
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).expect("UI Automation");
        let hwnd = FindWindowW(w!("AccessibleDocDemo"), PCWSTR::null()).expect("the demo window is not open");
        let el = uia.ElementFromHandle(hwnd).expect("element");

        // 1. What NVDA's UIA.findOverlayClasses checks to treat it as a Word document.
        let automation_id = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
        let control = el.CurrentControlType().unwrap_or_default();
        check("document control type (NVDA role DOCUMENT)", control == UIA_DocumentControlTypeId, format!("{}", control.0));
        check("Word-style AutomationId", automation_id.starts_with("UIA_AutomationId_Word_Content"), automation_id.clone());
        let tp: Option<IUIAutomationTextPattern> = el.GetCurrentPatternAs(UIA_TextPatternId).ok();
        check("text pattern", tp.is_some(), String::new());
        let Some(tp) = tp else { std::process::exit(1) };
        check("name", el.CurrentName().map(|n| n.to_string()).unwrap_or_default() == "Calculus note", String::new());

        // 2. The whole text.
        let all = tp.DocumentRange().unwrap();
        let text = all.GetText(-1).unwrap().to_string();
        check("document text", text.starts_with("The chain rule\nIf f(x) = sin(x^2)"), format!("{} characters", text.chars().count()));

        // 3. Equations: the children of the document range, as NVDA's _getTextWithFieldsForUIARange gets them.
        let registrar: IUIAutomationRegistrar = CoCreateInstance(&CUIAutomationRegistrar, None, CLSCTX_INPROC_SERVER).unwrap();
        let (a, b, c, d) = accessible_doc::WORD_MATHML_GUID;
        let pname: Vec<u16> = "Word.MathML".encode_utf16().chain(Some(0)).collect();
        let info = UIAutomationPropertyInfo { guid: GUID::from_values(a, b, c, d), pProgrammaticName: PCWSTR(pname.as_ptr()), r#type: UIAutomationType_String };
        let mathml_id = UIA_PROPERTY_ID(registrar.RegisterProperty(&info).unwrap());
        // PROBE_OWN_MATHML=1 (with the demo started with DEMO_MATHML_PROPERTY=1): the library's own property too
        let own_id = (std::env::var("PROBE_OWN_MATHML").as_deref() == Ok("1")).then(|| {
            let (a, b, c, d) = accessible_doc::MATHML_PROPERTY_GUID;
            let pname: Vec<u16> = accessible_doc::MATHML_PROPERTY_NAME.encode_utf16().chain(Some(0)).collect();
            let info = UIAutomationPropertyInfo { guid: GUID::from_values(a, b, c, d), pProgrammaticName: PCWSTR(pname.as_ptr()), r#type: UIAutomationType_String };
            UIA_PROPERTY_ID(registrar.RegisterProperty(&info).unwrap())
        });
        let children = all.GetChildren().unwrap();
        // (with PROBE_LABELS=1 the labels are children too: groups, checked in part 7)
        let doc_children: Vec<IUIAutomationElement> = (0..children.Length().unwrap()).map(|i| children.GetElement(i).unwrap()).collect();
        let equations: Vec<&IUIAutomationElement> = doc_children.iter().filter(|c| c.CurrentControlType().unwrap_or_default() != UIA_GroupControlTypeId).collect();
        let count = equations.len() as i32;
        check("three equations as children of the text", count == 3, format!("{count}"));
        for i in 0..count {
            let child = equations[i as usize].clone();
            let name = child.CurrentName().map(|n| n.to_string()).unwrap_or_default();
            let v: VARIANT = child.GetCurrentPropertyValue(mathml_id).unwrap_or_default();
            let mathml = BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or_default();
            check(&format!("equation {} has Word.MathML (what NVDA gives MathCAT)", i + 1), mathml.starts_with("<math>"), mathml.chars().take(50).collect());
            check(&format!("equation {} has spoken name", i + 1), !name.is_empty(), name.clone());
            if let Some(own_id) = own_id {
                let v: VARIANT = child.GetCurrentPropertyValue(own_id).unwrap_or_default();
                let own = BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or_default();
                check(&format!("equation {} has MathNotebook.MathML, the same as Word.MathML", i + 1), own == mathml && !own.is_empty(), own.chars().take(50).collect());
            }
            let r = tp.RangeFromChild(&child).unwrap();
            let whole = r.GetText(-1).unwrap().to_string();
            check(&format!("equation {} maps back to its typed text", i + 1), !whole.is_empty() && text.contains(&whole), whole);
            let rest = r.Clone().unwrap();
            rest.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, 1).unwrap();
            let typed = rest.GetText(-1).unwrap().to_string();
            check(&format!("equation {}: inside it, the typed characters are there", i + 1), typed.len() > 3, typed);
            // NVDA finds the equation around the caret with GetEnclosingElement.
            let inside = r.Clone().unwrap();
            inside.MoveEndpointByRange(TextPatternRangeEndpoint_End, &inside, TextPatternRangeEndpoint_Start).unwrap();
            inside.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, 1).unwrap();
            // Arriving on its first character, the equation is a child of that one-character range
            // (so NVDA says it once); a character further inside has no children.
            // (With the demo's DEMO_NOT_ON_FIRST_CHARACTER=1 and PROBE_NOT_ON_FIRST_CHARACTER=1:
            // Options::object_on_its_first_character off, so that range has no child.)
            let first_kids = inside.GetChildren().unwrap();
            if std::env::var("PROBE_NOT_ON_FIRST_CHARACTER").as_deref() == Ok("1") {
                check(&format!("equation {}: its first character alone has no child", i + 1), first_kids.Length().unwrap() == 0, String::new());
                let word = r.Clone().unwrap();
                word.ExpandToEnclosingUnit(TextUnit_Word).unwrap();
                check(&format!("equation {}: a word on it still has it as child", i + 1), word.GetChildren().unwrap().Length().unwrap() == 1, word.GetText(-1).unwrap().to_string());
            } else {
                check(&format!("equation {} is the child of its first character", i + 1), first_kids.Length().unwrap() == 1, String::new());
            }
            inside.Move(TextUnit_Character, 1).unwrap();
            check(&format!("equation {}: the next character has no child", i + 1), inside.GetChildren().unwrap().Length().unwrap() == 0, inside.GetText(-1).unwrap().to_string());
            let enc = inside.GetEnclosingElement().unwrap();
            check(&format!("equation {}: the enclosing element is the document", i + 1), uia.CompareElements(&enc, &el).unwrap().as_bool(), String::new());
            let parent = uia.ControlViewWalker().unwrap().GetParentElement(&child).unwrap();
            check(&format!("equation {}'s parent is the document", i + 1), uia.CompareElements(&parent, &el).unwrap().as_bool(), String::new());
        }

        // 4. Moving by line and word, as NVDA does when reading at the caret.
        let r = all.Clone().unwrap();
        r.MoveEndpointByRange(TextPatternRangeEndpoint_End, &r, TextPatternRangeEndpoint_Start).unwrap();
        r.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
        check("first line", r.GetText(-1).unwrap().to_string() == "The chain rule\n", String::new());
        let moved = r.Move(TextUnit_Line, 1).unwrap();
        check("next line", moved == 1 && r.GetText(-1).unwrap().to_string().starts_with("If f(x)"), String::new());
        r.ExpandToEnclosingUnit(TextUnit_Word).unwrap();
        check("first word of line 2", r.GetText(-1).unwrap().to_string() == "If ", r.GetText(-1).unwrap().to_string());
        r.Move(TextUnit_Word, 1).unwrap();
        let kids = r.GetChildren().unwrap().Length().unwrap();
        check("an equation is one word, with the space after it as any word", kids == 1 && r.GetText(-1).unwrap().to_string() == "f(x) = sin(x^2) ", r.GetText(-1).unwrap().to_string());

        // 5. Headings as styles (NVDA says "heading level 1").
        let style_of = |range: &IUIAutomationTextRange| -> i32 {
            let v = range.GetAttributeValue(UIA_StyleIdAttributeId).unwrap_or_default();
            i32::try_from(&v).unwrap_or(0)
        };
        let first = all.Clone().unwrap();
        first.MoveEndpointByRange(TextPatternRangeEndpoint_End, &first, TextPatternRangeEndpoint_Start).unwrap();
        first.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
        check("line 1 is heading level 1", style_of(&first) == StyleId_Heading1.0, format!("{}", style_of(&first)));
        check("line 2 is normal text", style_of(&r) == StyleId_Normal.0, format!("{}", style_of(&r)));
        let style_name = BSTR::try_from(&first.GetAttributeValue(UIA_StyleNameAttributeId).unwrap()).map(|b| b.to_string()).unwrap_or_default();
        check("line 1's style name", style_name == "Heading 1", style_name);

        // 7. Labels (PROBE_LABELS=1, with the demo started with DEMO_LABELS=1): names for any stretch
        // of the text, as a screen reader finds them: children of the text, on their own range.
        if std::env::var("PROBE_LABELS").as_deref() == Ok("1") {
            let groups: Vec<&IUIAutomationElement> = doc_children.iter().filter(|c| c.CurrentControlType().unwrap_or_default() == UIA_GroupControlTypeId).collect();
            let ids: Vec<String> = groups.iter().map(|g| g.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default()).collect();
            check("two labels, in the order of the text (a removed one is gone)", ids == ["accessible-doc-label:title", "accessible-doc-label:answer"], format!("{ids:?}"));
            if let [title, answer] = groups[..] {
                check("a changed label has its new name", title.CurrentName().map(|n| n.to_string()).unwrap_or_default() == "The note's title", String::new());
                check("the answer label's name", answer.CurrentName().map(|n| n.to_string()).unwrap_or_default() == "Your answer to problem 1", String::new());
                let d = BSTR::try_from(&answer.GetCurrentPropertyValue(UIA_FullDescriptionPropertyId).unwrap_or_default()).map(|b| b.to_string()).unwrap_or_default();
                check("the answer label's description", d == "Write your answer here", d);
                let r = tp.RangeFromChild(answer).unwrap();
                check("an empty paragraph's label is found on its line break", r.GetText(-1).unwrap().to_string() == "\n", format!("{:?}", r.GetText(-1).unwrap().to_string()));
                let line = r.Clone().unwrap();
                line.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
                let on_line = line.GetChildren().unwrap();
                let found = (0..on_line.Length().unwrap()).any(|i| on_line.GetElement(i).unwrap().CurrentName().map(|n| n.to_string()).unwrap_or_default() == "Your answer to problem 1");
                check("reading the empty line, the label is its child", found, format!("{:?}", line.GetText(-1).unwrap().to_string()));
                let t = tp.RangeFromChild(title).unwrap().GetText(-1).unwrap().to_string();
                check("a label over a range maps back to its text", t == "The chain rule", t);
                let parent = uia.ControlViewWalker().unwrap().GetParentElement(answer).unwrap();
                check("a label's parent is the document", uia.CompareElements(&parent, &el).unwrap().as_bool(), String::new());
                let walker = uia.ControlViewWalker().unwrap();
                let last = walker.GetLastChildElement(&el).unwrap();
                check("the document's last child is the last label", last.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default() == "accessible-doc-label:answer", String::new());
                let before = walker.GetPreviousSiblingElement(&last).unwrap();
                check("labels follow the objects as siblings", before.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default() == "accessible-doc-label:title", String::new());
            }
        }

        // 6. The caret, as NVDA reads it after an arrow key.
        let sel = tp.GetSelection().unwrap();
        check("one selection (the caret)", sel.Length().unwrap() == 1, String::new());
        let caret = sel.GetElement(0).unwrap();
        check("caret at the start", caret.CompareEndpoints(TextPatternRangeEndpoint_Start, &all, TextPatternRangeEndpoint_Start).unwrap() == 0, String::new());
        let _ = caret.as_raw();
    }
    println!("{}", if failures == 0 { "ALL CHECKS PASSED".to_string() } else { format!("{failures} CHECKS FAILED") });
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
