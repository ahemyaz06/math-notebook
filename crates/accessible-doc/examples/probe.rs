//! A UI Automation client that reads the demo window the way NVDA does, and checks each step.
//! Start the demo first (`DEMO_HIDDEN=1` keeps it off the screen), then:
//!   cargo run -p accessible-doc --example probe
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::{VARIANT, VariantGetElementCount, VariantGetInt32Elem};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowTextW, PostMessageW, WM_APP, WM_CHAR, WM_KEYDOWN};
use windows::core::{BSTR, GUID, Interface, PCWSTR};

fn main() {
    let mut failures = 0;
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("{} {name}{}", if ok { "ok  " } else { "FAIL" }, if detail.is_empty() { String::new() } else { format!(": {detail}") });
        if !ok { failures += 1 }
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).expect("UI Automation");
        // PROBE_CLASS: the demo's window class, when it was started with DEMO_CLASS
        let class = windows::core::HSTRING::from(std::env::var("PROBE_CLASS").unwrap_or_else(|_| "AccessibleDocDemo".to_string()));
        let hwnd = FindWindowW(&class, PCWSTR::null()).expect("the demo window is not open");
        let el = uia.ElementFromHandle(hwnd).expect("element");

        // 1. What NVDA's UIA.findOverlayClasses checks to treat it as a Word document.
        let automation_id = el.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default();
        let control = el.CurrentControlType().unwrap_or_default();
        check("document control type (NVDA role DOCUMENT)", control == UIA_DocumentControlTypeId, format!("{}", control.0));
        if std::env::var("PROBE_NOT_WORD").as_deref() != Ok("1") {
            check("Word-style AutomationId", automation_id.starts_with("UIA_AutomationId_Word_Content"), automation_id.clone());
        }
        let tp: Option<IUIAutomationTextPattern> = el.GetCurrentPatternAs(UIA_TextPatternId).ok();
        check("text pattern", tp.is_some(), String::new());
        let Some(tp) = tp else { std::process::exit(1) };
        check("name", el.CurrentName().map(|n| n.to_string()).unwrap_or_default() == "Calculus note", String::new());

        // 2. The whole text.
        let all = tp.DocumentRange().unwrap();
        let text = all.GetText(-1).unwrap().to_string();

        // PROBE_EDIT=1: edits the demo and checks what a screen reader finds after each edit.
        // It posts the demo's own messages to the demo's window (no real keys, no focus), so run
        // it on a hidden copy with a window class of its own (DEMO_CLASS, PROBE_CLASS): it
        // changes that copy's text. (Only these checks run.)
        if std::env::var("PROBE_EDIT").as_deref() == Ok("1") {
            let wait = || std::thread::sleep(std::time::Duration::from_millis(120));
            let post = |msg: u32, w: usize, l: isize| {
                let _ = PostMessageW(Some(hwnd), msg, WPARAM(w), LPARAM(l));
                wait();
            };
            let select = |a: usize, b: usize| post(WM_APP + 2, a, b as isize);
            let key = |vk: u16| post(WM_KEYDOWN, vk as usize, 0);
            let typed = |text: &str| text.chars().for_each(|c| post(WM_CHAR, c as usize, 0));
            let (enter, backspace, delete) = (0x0Du16, 0x08u16, 0x2Eu16);
            let whole = || tp.DocumentRange().unwrap().GetText(-1).unwrap().to_string();
            let caret = || tp.GetSelection().unwrap().GetElement(0).unwrap();
            let text_of = |r: &IUIAutomationTextRange| r.GetText(-1).map(|b| b.to_string()).unwrap_or_default();
            let empty = |r: &IUIAutomationTextRange| r.CompareEndpoints(TextPatternRangeEndpoint_Start, r, TextPatternRangeEndpoint_End).unwrap() == 0;
            let line_at_caret = || {
                let r = caret();
                r.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
                r
            };
            let n = text.chars().count();

            // Enter at the very end: an empty last line, which is read as empty (NVDA: "blank")
            select(n, n);
            let before = caret();
            key(enter);
            check("Enter at the end adds a line break", whole() == format!("{text}\n"), String::new());
            check("the old caret range is not the new one (NVDA sees that the caret moved)", !caret().Compare(&before).unwrap().as_bool(), String::new());
            let line = line_at_caret();
            check("the new last line is empty, not the line above", empty(&line) && text_of(&line).is_empty(), format!("{:?}", text_of(&line)));
            let c = caret();
            c.ExpandToEnclosingUnit(TextUnit_Character).unwrap();
            check("there is no character on the empty last line", text_of(&c).is_empty(), format!("{:?}", text_of(&c)));
            let up = caret();
            let moved = up.Move(TextUnit_Line, -1).unwrap();
            up.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
            check("one line up from it is the last line with text", moved == -1 && text_of(&up).starts_with("Here is a picture"), text_of(&up));
            let down = up.Clone().unwrap();
            let moved = down.Move(TextUnit_Line, 1).unwrap();
            check("and one line down from that is the empty line again", moved == 1 && text_of(&down).is_empty(), format!("{moved} {:?}", text_of(&down)));

            // typing on the new line
            typed("abc");
            check("typed characters arrive", whole() == format!("{text}\nabc"), String::new());
            check("the line at the caret is what was typed", text_of(&line_at_caret()) == "abc", text_of(&line_at_caret()));

            // Backspace: the caret's old place is still a different place (NVDA compares the two)
            let before = caret();
            key(backspace);
            check("Backspace removes the character before the caret", whole() == format!("{text}\nab"), String::new());
            check("after Backspace the old caret range is not the new one", !caret().Compare(&before).unwrap().as_bool(), String::new());

            // a selection that is deleted: the range NVDA kept for it is empty afterwards
            select(n + 1, n + 3);
            let old_selection = caret();
            check("two characters are selected", text_of(&old_selection) == "ab", text_of(&old_selection));
            let line_above = old_selection.Clone().unwrap();
            line_above.Move(TextUnit_Line, -1).unwrap();
            line_above.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
            let above_before = text_of(&line_above);
            key(delete);
            check("Delete removes the selection", whole() == format!("{text}\n"), String::new());
            check("the old selection's range is empty now (NVDA: nothing was unselected)", empty(&old_selection) && text_of(&old_selection).is_empty(), format!("{:?}", text_of(&old_selection)));
            check("the new selection is empty too", empty(&caret()), String::new());
            check("a range held on the line above still reads that line", text_of(&line_above) == above_before, text_of(&line_above));

            // a selection that is typed over, in the middle of the text
            let at = text.find("slope").map(|b| text[..b].chars().count()).unwrap();
            select(at, at + 5);
            let old_selection = caret();
            let following = old_selection.Clone().unwrap();
            following.Move(TextUnit_Word, 1).unwrap();
            check("a word is selected, and the word after it is held too", text_of(&old_selection) == "slope" && text_of(&following) == "is ", format!("{:?} {:?}", text_of(&old_selection), text_of(&following)));
            typed("x");
            check("typing replaces the selection", whole().contains("the x is 0."), String::new());
            check("the old selection's range is empty now", empty(&old_selection), format!("{:?}", text_of(&old_selection)));
            check("the range held on the word after it still reads that word", text_of(&following) == "is ", text_of(&following));
            check("the caret is after the typed character", text_of(&line_at_caret()) == "At x = 0 the x is 0.\n" && !empty(&line_at_caret()), text_of(&line_at_caret()));

            // an equation that is edited keeps being an equation; one that is deleted is gone
            let eq_at = text.find("f(x) = sin").map(|b| text[..b].chars().count()).unwrap();
            select(eq_at + 4, eq_at + 4);
            typed("2");
            let line2 = line_at_caret();
            check("typing inside an equation keeps it an element of its line", line2.GetChildren().unwrap().Length().unwrap() == 2, text_of(&line2));
            let first = tp.RangeFromChild(&line2.GetChildren().unwrap().GetElement(0).unwrap()).unwrap();
            check("the equation's range grew with the typed character", text_of(&first) == "f(x)2 = sin(x^2)", text_of(&first));
            select(eq_at, eq_at + 16);
            key(backspace);
            let line2 = line_at_caret();
            check("a deleted equation is no longer an element", line2.GetChildren().unwrap().Length().unwrap() == 1 && text_of(&line2).starts_with("If  then"), text_of(&line2));

            // headings follow their paragraphs when a line is added above them
            select(0, 0);
            key(enter);
            let style = |r: &IUIAutomationTextRange| i32::try_from(&r.GetAttributeValue(UIA_StyleIdAttributeId).unwrap_or_default()).unwrap_or(0);
            let second = tp.DocumentRange().unwrap().FindText(&BSTR::from("More to read"), false, false).unwrap();
            second.ExpandToEnclosingUnit(TextUnit_Paragraph).unwrap();
            check("a heading is still a heading after a line was added above", style(&second) == StyleId_Heading1.0 + 1, format!("{}", style(&second)));
            println!("{}", if failures == 0 { "ALL CHECKS PASSED".to_string() } else { format!("{failures} CHECKS FAILED") });
            std::process::exit(if failures == 0 { 0 } else { 1 });
        }

        // PROBE_WRAP=1 (with the demo started with DEMO_WRAP=50): the second equation of line 2
        // runs over the end of the wrapped line. It belongs to the line it starts on.
        // With PROBE_MATH_ONCE=1 as well (and DEMO_MATH_ONCE=1): its end on the next line reads as a space.
        if std::env::var("PROBE_WRAP").as_deref() == Ok("1") {
            let once = std::env::var("PROBE_MATH_ONCE").as_deref() == Ok("1");
            let line = all.Clone().unwrap();
            line.MoveEndpointByRange(TextPatternRangeEndpoint_End, &line, TextPatternRangeEndpoint_Start).unwrap();
            line.Move(TextUnit_Line, 1).unwrap();
            line.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
            let read = line.GetText(-1).unwrap().to_string();
            let expected = if once { "If   then the derivative is f'(x) = " } else { "If f(x) = sin(x^2) then the derivative is f'(x) = " };
            check("the wrapped line ends inside the second equation", read == expected, format!("{read:?}"));
            let kids = line.GetChildren().unwrap();
            check("the line an equation starts on has it as a child, though it runs on", kids.Length().unwrap() == 2, format!("{}", kids.Length().unwrap()));
            if kids.Length().unwrap() == 2 {
                let whole = tp.RangeFromChild(&kids.GetElement(1).unwrap()).unwrap();
                check("that equation's own range runs past the end of the line", whole.CompareEndpoints(TextPatternRangeEndpoint_End, &line, TextPatternRangeEndpoint_End).unwrap() > 0, String::new());
            }
            let next = line.Clone().unwrap();
            next.Move(TextUnit_Line, 1).unwrap();
            let read = next.GetText(-1).unwrap().to_string();
            let expected = if once { " .\n" } else { "2x cos(x^2).\n" };
            check("the next line starts with the equation's end", read == expected, format!("{read:?}"));
            check("the line an equation ends on does not have it as a child", next.GetChildren().unwrap().Length().unwrap() == 0, String::new());
            println!("{}", if failures == 0 { "ALL CHECKS PASSED".to_string() } else { format!("{failures} CHECKS FAILED") });
            std::process::exit(if failures == 0 { 0 } else { 1 });
        }

        // PROBE_NOT_WORD=1 (with the demo started with DEMO_NOT_WORD=1): not Word-compatible. The
        // picture's name is then read in place of its placeholder character. (Only these checks run.)
        if std::env::var("PROBE_NOT_WORD").as_deref() == Ok("1") {
            check("not a Word-style AutomationId", automation_id == "Demo", automation_id.clone());
            let cond = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ImageControlTypeId.0)).unwrap();
            let picture = el.FindFirst(TreeScope_Descendants, &cond).unwrap();
            let pr = tp.RangeFromChild(&picture).unwrap();
            let read = pr.GetText(-1).unwrap().to_string();
            check("the picture's text is its name", read == "a parabola opening upward", read);
            pr.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
            let read = pr.GetText(-1).unwrap().to_string();
            check("reading its line, the name stands in the placeholder's place", read.starts_with("Here is a picture: a parabola opening upward and a second link"), read);
            println!("{}", if failures == 0 { "ALL CHECKS PASSED".to_string() } else { format!("{failures} CHECKS FAILED") });
            std::process::exit(if failures == 0 { 0 } else { 1 });
        }

        // PROBE_MATH_ONCE=1 (with the demo started with DEMO_MATH_ONCE=1): Options::math_text_only_in_pieces.
        // A range that holds a whole equation reads a space for it; a piece of it reads as typed.
        // (Only these checks run: the others expect the typed form.)
        if std::env::var("PROBE_MATH_ONCE").as_deref() == Ok("1") {
            let line = all.Clone().unwrap();
            line.MoveEndpointByRange(TextPatternRangeEndpoint_End, &line, TextPatternRangeEndpoint_Start).unwrap();
            line.Move(TextUnit_Line, 1).unwrap();
            line.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
            let read = line.GetText(-1).unwrap().to_string();
            check("a line with two equations: a space stands for each", read == "If   then the derivative is  .\n", format!("{read:?}"));
            check("the line still has its two equations as children", line.GetChildren().unwrap().Length().unwrap() == 2, String::new());
            let word = line.Clone().unwrap();
            word.MoveEndpointByRange(TextPatternRangeEndpoint_End, &word, TextPatternRangeEndpoint_Start).unwrap();
            word.Move(TextUnit_Word, 1).unwrap();
            word.ExpandToEnclosingUnit(TextUnit_Word).unwrap();
            let read = word.GetText(-1).unwrap().to_string();
            check("the equation as a word: a space, and the space after it", read == "  " && word.GetChildren().unwrap().Length().unwrap() == 1, format!("{read:?}"));
            let piece = word.Clone().unwrap();
            piece.MoveEndpointByRange(TextPatternRangeEndpoint_End, &piece, TextPatternRangeEndpoint_Start).unwrap();
            piece.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, 1).unwrap();
            check("its first character alone is the typed character", piece.GetText(-1).unwrap().to_string() == "f", piece.GetText(-1).unwrap().to_string());
            piece.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, 3).unwrap();
            check("a piece of the equation reads as typed", piece.GetText(-1).unwrap().to_string() == "f(x)", piece.GetText(-1).unwrap().to_string());
            let kids = line.GetChildren().unwrap();
            let whole = tp.RangeFromChild(&kids.GetElement(0).unwrap()).unwrap();
            check("the equation's own range still spans its typed characters", whole.CompareEndpoints(TextPatternRangeEndpoint_End, &piece, TextPatternRangeEndpoint_End).unwrap() > 0, String::new());
            println!("{}", if failures == 0 { "ALL CHECKS PASSED".to_string() } else { format!("{failures} CHECKS FAILED") });
            std::process::exit(if failures == 0 { 0 } else { 1 });
        }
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
        // (the links and the picture are children too: checked in part 8)
        let equations: Vec<&IUIAutomationElement> = doc_children.iter().filter(|c| c.CurrentControlType().unwrap_or_default() == UIA_CustomControlTypeId).collect();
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
            let groups: Vec<&IUIAutomationElement> = doc_children.iter().filter(|c| c.CurrentAutomationId().map(|b| b.to_string().starts_with("accessible-doc-label:")).unwrap_or(false)).collect();
            let ids: Vec<String> = groups.iter().map(|g| g.CurrentAutomationId().map(|b| b.to_string()).unwrap_or_default()).collect();
            check("two labels, in the order of the text (a removed one is gone)", ids == ["accessible-doc-label:title", "accessible-doc-label:answer"], format!("{ids:?}"));
            if let [title, answer] = groups[..] {
                check("a changed label has its new name", title.CurrentName().map(|n| n.to_string()).unwrap_or_default() == "The note's title", String::new());
                check("the answer label's name", answer.CurrentName().map(|n| n.to_string()).unwrap_or_default() == "Your answer to problem 1", String::new());
                // a named group is "embedded object" to NVDA's Word support; a label on an empty
                // line is a Text element instead, and a label over words stays a group
                check("a label on an empty line is a Text element", answer.CurrentControlType().unwrap_or_default() == UIA_TextControlTypeId, String::new());
                check("a label over words is a group", title.CurrentControlType().unwrap_or_default() == UIA_GroupControlTypeId, String::new());
                let d = BSTR::try_from(&answer.GetCurrentPropertyValue(UIA_FullDescriptionPropertyId).unwrap_or_default()).map(|b| b.to_string()).unwrap_or_default();
                check("the answer label's description", d == "Write your answer here", d);
                let r = tp.RangeFromChild(answer).unwrap();
                check("an empty paragraph's label is found on its line break, and reads its name", r.GetText(-1).unwrap().to_string() == "Your answer to problem 1\n", format!("{:?}", r.GetText(-1).unwrap().to_string()));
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

        // 7b. A table (PROBE_TABLE=1, with the demo started with DEMO_TABLE=1), as NVDA's
        // UIATextInfo._getControlFieldForUIAObject reads one: the table's rows and columns (Grid
        // pattern), each cell's row and column (GridItem pattern), and a range's enclosing element.
        if std::env::var("PROBE_TABLE").as_deref() == Ok("1") {
            let tables: Vec<&IUIAutomationElement> = doc_children.iter().filter(|c| c.CurrentControlType().unwrap_or_default() == UIA_TableControlTypeId).collect();
            check("one table, a child of the document", tables.len() == 1, format!("{}", tables.len()));
            if let [table] = tables[..] {
                let grid: Option<IUIAutomationGridPattern> = table.GetCurrentPatternAs(UIA_GridPatternId).ok();
                check("the table has the Grid pattern", grid.is_some(), String::new());
                if let Some(grid) = grid {
                    let (rows, columns) = (grid.CurrentRowCount().unwrap_or(-1), grid.CurrentColumnCount().unwrap_or(-1));
                    check("3 rows and 2 columns (NVDA: table with 3 rows and 2 columns)", rows == 3 && columns == 2, format!("{rows} x {columns}"));
                    let int_prop = |e: &IUIAutomationElement, id: UIA_PROPERTY_ID| i32::try_from(&e.GetCurrentPropertyValue(id).unwrap_or_default()).ok();
                    check("the row count as a property too (NVDA reads it so)", int_prop(table, UIA_GridRowCountPropertyId) == Some(3), String::new());
                    let cell = grid.GetItem(1, 1).unwrap();
                    check("a cell is a data item (NVDA: table cell)", cell.CurrentControlType().unwrap_or_default() == UIA_DataItemControlTypeId, String::new());
                    let item: Option<IUIAutomationGridItemPattern> = cell.GetCurrentPatternAs(UIA_GridItemPatternId).ok();
                    check("the cell has the GridItem pattern", item.is_some(), String::new());
                    if let Some(item) = item {
                        check("its row and column (NVDA: row 2, column 2)", item.CurrentRow().unwrap_or(-1) == 1 && item.CurrentColumn().unwrap_or(-1) == 1, String::new());
                        let owner = item.CurrentContainingGrid().unwrap();
                        check("its table", uia.CompareElements(&owner, table).unwrap().as_bool(), String::new());
                    }
                    check("the row and column as properties too", int_prop(&cell, UIA_GridItemRowPropertyId) == Some(1) && int_prop(&cell, UIA_GridItemColumnPropertyId) == Some(1), String::new());
                    let cr = tp.RangeFromChild(&cell).unwrap();
                    check("a cell maps back to its text", cr.GetText(-1).unwrap().to_string() == "1", format!("{:?}", cr.GetText(-1).unwrap().to_string()));
                    let parent = uia.ControlViewWalker().unwrap().GetParentElement(&cell).unwrap();
                    check("a cell's parent is its table", uia.CompareElements(&parent, table).unwrap().as_bool(), String::new());
                    // a range inside one cell: that cell holds it
                    // ("f(x)" is in the note above the table too: search the table's own text)
                    let inside = tp.RangeFromChild(table).unwrap().FindText(&BSTR::from("f(x)"), false, false).unwrap();
                    let holder = inside.GetEnclosingElement().unwrap();
                    let hi: Option<IUIAutomationGridItemPattern> = holder.GetCurrentPatternAs(UIA_GridItemPatternId).ok();
                    check("text in a cell has its cell as the enclosing element", hi.is_some_and(|h| h.CurrentRow().unwrap_or(-1) == 0 && h.CurrentColumn().unwrap_or(-1) == 1), String::new());
                    // a row's line: the table holds it, and its two cells are inside
                    let line = tp.RangeFromChild(&grid.GetItem(1, 0).unwrap()).unwrap();
                    line.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
                    let holder = line.GetEnclosingElement().unwrap();
                    check("a row's line has the table as the enclosing element", uia.CompareElements(&holder, table).unwrap().as_bool(), format!("{:?}", line.GetText(-1).unwrap().to_string()));
                    let kids = line.GetChildren().unwrap();
                    let kinds: Vec<i32> = (0..kids.Length().unwrap()).map(|i| kids.GetElement(i).unwrap().CurrentControlType().unwrap_or_default().0).collect();
                    check("the row's two cells are inside its line", kinds == [UIA_DataItemControlTypeId.0, UIA_DataItemControlTypeId.0], format!("{kinds:?}"));
                    // the line before the table: the table is not in it
                    let before = all.FindText(&BSTR::from("Values"), false, false).unwrap();
                    before.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
                    let holder = before.GetEnclosingElement().unwrap();
                    check("the line before the table is the document's", uia.CompareElements(&holder, &el).unwrap().as_bool(), String::new());
                    // an equation in a cell: the cell's child, still with its MathML
                    let eq_cell = grid.GetItem(2, 1).unwrap();
                    let walker = uia.ControlViewWalker().unwrap();
                    let eq = walker.GetFirstChildElement(&eq_cell);
                    check("an equation in a cell is that cell's child", eq.as_ref().is_ok_and(|e| e.CurrentControlType().unwrap_or_default() == UIA_CustomControlTypeId), String::new());
                    if let Ok(eq) = eq {
                        let v: VARIANT = eq.GetCurrentPropertyValue(mathml_id).unwrap_or_default();
                        check("it has its Word.MathML", BSTR::try_from(&v).map(|b| b.to_string().starts_with("<math>")).unwrap_or(false), String::new());
                        let p = walker.GetParentElement(&eq).unwrap();
                        check("its parent is the cell", uia.CompareElements(&p, &eq_cell).unwrap().as_bool(), String::new());
                        let in_cell = tp.RangeFromChild(&eq_cell).unwrap().GetChildren().unwrap();
                        check("the cell's text has the equation inside it", in_cell.Length().unwrap() == 1, String::new());
                    }
                    check("an equation in a table is not one of the document's own children", doc_children.iter().filter(|c| c.CurrentControlType().unwrap_or_default() == UIA_CustomControlTypeId).count() == 3, String::new());
                }
            }
        }

        // 8. Formatting, spelling and language, as NVDA's UIATextInfo._getFormatFieldAtRange reads them.
        let find = |words: &str| all.FindText(&BSTR::from(words), false, false).unwrap_or_else(|_| panic!("{words:?} is not in the text"));
        let int = |r: &IUIAutomationTextRange, id: UIA_TEXTATTRIBUTE_ID| i32::try_from(&r.GetAttributeValue(id).unwrap_or_default()).ok();
        let flag = |r: &IUIAutomationTextRange, id: UIA_TEXTATTRIBUTE_ID| bool::try_from(&r.GetAttributeValue(id).unwrap_or_default()).ok();
        let same = |v: &VARIANT, reserved: windows::core::Result<windows::core::IUnknown>| match (windows::core::IUnknown::try_from(v), reserved) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        let is_mixed = |r: &IUIAutomationTextRange, id: UIA_TEXTATTRIBUTE_ID| same(&r.GetAttributeValue(id).unwrap_or_default(), uia.ReservedMixedAttributeValue());
        let annotations = |r: &IUIAutomationTextRange| -> Vec<i32> {
            let v = r.GetAttributeValue(UIA_AnnotationTypesAttributeId).unwrap_or_default();
            (0..VariantGetElementCount(&v)).filter_map(|i| VariantGetInt32Elem(&v, i).ok()).collect()
        };
        let text_of = |r: &IUIAutomationTextRange| r.GetText(-1).map(|b| b.to_string()).unwrap_or_default();
        let important = find("important");
        check("a bold word has font weight 700 (NVDA: bold)", int(&important, UIA_FontWeightAttributeId) == Some(700), format!("{:?}", int(&important, UIA_FontWeightAttributeId)));
        check("the bold word is not italic", flag(&important, UIA_IsItalicAttributeId) == Some(false), String::new());
        let plain = find("This is");
        check("plain text has font weight 400", int(&plain, UIA_FontWeightAttributeId) == Some(400), format!("{:?}", int(&plain, UIA_FontWeightAttributeId)));
        let line = important.Clone().unwrap();
        line.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
        check("a line with bold and plain text: the weight is mixed", is_mixed(&line, UIA_FontWeightAttributeId), String::new());
        check("that line is one style (normal text), not mixed", int(&line, UIA_StyleIdAttributeId) == Some(StyleId_Normal.0), String::new());
        let run = important.Clone().unwrap();
        run.ExpandToEnclosingUnit(TextUnit_Format).unwrap();
        check("the bold word is one formatting run", text_of(&run) == "important", text_of(&run));
        let moved = run.Move(TextUnit_Format, 1).unwrap();
        check("the next formatting run is the plain text up to the link", moved == 1 && text_of(&run) == ": read the ", text_of(&run));
        let test = find("before the test");
        check("an italic, underlined phrase", flag(&test, UIA_IsItalicAttributeId) == Some(true) && int(&test, UIA_UnderlineStyleAttributeId) == Some(TextDecorationLineStyle_Single.0), String::new());
        check("it is not struck through", int(&test, UIA_StrikethroughStyleAttributeId) == Some(TextDecorationLineStyle_None.0), String::new());
        let french = find("la r\u{e8}gle de d\u{e9}rivation en cha\u{ee}ne");
        check("a French phrase has the French language number (1036)", int(&french, UIA_CultureAttributeId) == Some(0x040C), format!("{:?}", int(&french, UIA_CultureAttributeId)));
        let no_language = r.GetAttributeValue(UIA_CultureAttributeId).unwrap_or_default();
        check("text with no language given: not supported (NVDA keeps its own language)", same(&no_language, uia.ReservedNotSupportedValue()), String::new());
        let misspelt = find("mispelled");
        check("a misspelt word has the spelling error annotation", annotations(&misspelt) == [AnnotationType_SpellingError.0], format!("{:?}", annotations(&misspelt)));
        check("a word that is not marked has no annotation", annotations(&plain).is_empty() && !is_mixed(&plain, UIA_AnnotationTypesAttributeId), format!("{:?}", annotations(&plain)));
        let raised = find("x2 has");
        raised.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, 1).unwrap();
        raised.MoveEndpointByRange(TextPatternRangeEndpoint_End, &raised, TextPatternRangeEndpoint_Start).unwrap();
        raised.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, 1).unwrap();
        check("a raised character is superscript", text_of(&raised) == "2" && flag(&raised, UIA_IsSuperscriptAttributeId) == Some(true), text_of(&raised));
        let found = all.FindAttribute(UIA_FontWeightAttributeId, &VARIANT::from(700), false).map(|r| text_of(&r)).unwrap_or_default();
        check("searching for bold text finds the bold word", found == "important", found);
        let found = all.FindAttribute(UIA_AnnotationTypesAttributeId, &VARIANT::from(AnnotationType_SpellingError.0), true).map(|r| text_of(&r)).unwrap_or_default();
        check("searching backward for a spelling error finds the misspelt word", found == "mispelled", found);
        let second = find("More to read");
        second.ExpandToEnclosingUnit(TextUnit_Paragraph).unwrap();
        check("the second heading is heading level 2", style_of(&second) == StyleId_Heading1.0 + 1, format!("{}", style_of(&second)));

        // 9. Links and the picture: children of the text, in the order of the text (they are
        // given to the library before the equations), as NVDA's links key and its list find them.
        let (eq, ln, im) = (UIA_CustomControlTypeId.0, UIA_HyperlinkControlTypeId.0, UIA_ImageControlTypeId.0);
        // (labels and tables, checked in parts 7 and 7b, are left out here)
        let kinds: Vec<i32> = doc_children.iter().map(|c| c.CurrentControlType().unwrap_or_default().0).filter(|k| [eq, ln, im].contains(k)).collect();
        check("the children are in the order of the text", kinds == [eq, eq, eq, ln, im, ln], format!("{kinds:?}"));
        let cond = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_HyperlinkControlTypeId.0)).unwrap();
        let links = el.FindAll(TreeScope_Descendants, &cond).unwrap();
        check("two links are found from the document (NVDA's list of links)", links.Length().unwrap() == 2, format!("{}", links.Length().unwrap()));
        if links.Length().unwrap() == 2 {
            let link = links.GetElement(0).unwrap();
            let lr = tp.RangeFromChild(&link).unwrap();
            check("a link maps back to its text", text_of(&lr) == "OpenStax chapter on the chain rule", text_of(&lr));
            let v = link.GetCurrentPropertyValue(UIA_ValueValuePropertyId).unwrap_or_default();
            let url = BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or_default();
            check("a link has its address as its value", url.starts_with("https://openstax.org/"), url.clone());
            // a character in the middle of the link: the link encloses it, and it is no child
            let inside = lr.Clone().unwrap();
            inside.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, 5).unwrap();
            inside.MoveEndpointByRange(TextPatternRangeEndpoint_End, &inside, TextPatternRangeEndpoint_Start).unwrap();
            let at_caret = inside.GetEnclosingElement().unwrap();
            check("the caret inside a link: the link is the enclosing element", uia.CompareElements(&at_caret, &link).unwrap().as_bool(), String::new());
            inside.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, 1).unwrap();
            check("a character inside a link: the link encloses it", uia.CompareElements(&inside.GetEnclosingElement().unwrap(), &link).unwrap().as_bool(), text_of(&inside));
            check("a character inside a link has no child", inside.GetChildren().unwrap().Length().unwrap() == 0, String::new());
            let wider = lr.Clone().unwrap();
            wider.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, 3).unwrap();
            check("a range that reaches past the link: the document encloses it", uia.CompareElements(&wider.GetEnclosingElement().unwrap(), &el).unwrap().as_bool(), text_of(&wider));
            let before = lr.Clone().unwrap();
            before.MoveEndpointByRange(TextPatternRangeEndpoint_End, &before, TextPatternRangeEndpoint_Start).unwrap();
            before.Move(TextUnit_Character, -1).unwrap();
            check("the caret just before a link: the document encloses it", uia.CompareElements(&before.GetEnclosingElement().unwrap(), &el).unwrap().as_bool(), String::new());
            let whole = tp.RangeFromChild(&el).map(|r| text_of(&r)).unwrap_or_default();
            check("the document maps to all of its text (asked by NVDA's links key)", whole == text, format!("{} characters", whole.chars().count()));
            // Activating it. Windows brings a window to the front when one of its elements is
            // activated through UI Automation, and the demo then has the keyboard. So this step
            // runs only when asked for (PROBE_ACTIVATE=1), at a moment when nobody is typing.
            let invoke: Option<IUIAutomationInvokePattern> = link.GetCurrentPatternAs(UIA_InvokePatternId).ok();
            check("a link can be activated (invoke)", invoke.is_some(), String::new());
            match invoke {
                Some(invoke) if std::env::var("PROBE_ACTIVATE").as_deref() == Ok("1") => {
                    let done = invoke.Invoke();
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    let mut buffer = [0u16; 300];
                    let n = GetWindowTextW(hwnd, &mut buffer) as usize;
                    let title = String::from_utf16_lossy(&buffer[..n]);
                    check("activating the link reaches the program", done.is_ok() && title == format!("Opened {url}"), title);
                }
                _ => println!("skip activating the link (PROBE_ACTIVATE=1 does it; the demo window then comes to the front)"),
            }
            let equation_invoke: Option<IUIAutomationInvokePattern> = equations[0].GetCurrentPatternAs(UIA_InvokePatternId).ok();
            check("an equation cannot be activated", equation_invoke.is_none(), String::new());
        }
        let cond = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ImageControlTypeId.0)).unwrap();
        let picture = el.FindFirst(TreeScope_Descendants, &cond);
        check("the picture is found from the document (NVDA's graphics key)", picture.is_ok(), String::new());
        if let Ok(picture) = picture {
            let pr = tp.RangeFromChild(&picture).unwrap();
            // Word-compatible: NVDA's Word support says the picture's name itself, so the text keeps
            // the placeholder (with the name there as well, the name was said twice).
            let name = picture.CurrentName().map(|n| n.to_string()).unwrap_or_default();
            check("the picture has its name", name == "a parabola opening upward", name);
            check("the picture's text is its placeholder, not its name a second time", text_of(&pr) == "\u{fffc}", format!("{:?}", text_of(&pr)));
            pr.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
            check("its line does not hold the name", !text_of(&pr).contains("parabola"), format!("{:?}", text_of(&pr)));
        }

        // 6. The caret, as NVDA reads it after an arrow key.
        let sel = tp.GetSelection().unwrap();
        check("one selection (the caret)", sel.Length().unwrap() == 1, String::new());
        let caret = sel.GetElement(0).unwrap();
        let before_caret = all.Clone().unwrap();
        before_caret.MoveEndpointByRange(TextPatternRangeEndpoint_End, &caret, TextPatternRangeEndpoint_Start).unwrap();
        let before_caret = before_caret.GetText(-1).unwrap().to_string();
        check("caret at the start", caret.CompareEndpoints(TextPatternRangeEndpoint_Start, &all, TextPatternRangeEndpoint_Start).unwrap() == 0, format!("{} characters before it", before_caret.chars().count()));
        let _ = caret.as_raw();
    }
    println!("{}", if failures == 0 { "ALL CHECKS PASSED".to_string() } else { format!("{failures} CHECKS FAILED") });
    std::process::exit(if failures == 0 { 0 } else { 1 });
}
