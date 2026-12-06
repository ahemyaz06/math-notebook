//! Asks a window's documents the UI Automation questions NVDA asks, and times each answer: who
//! answers (the provider description: Chromium's own UIA, or the MSAA/IA2 bridge), the whole text,
//! moving line by line, and the selection. Useful to find out why a browser-based window
//! (WebView2) makes NVDA slow or stuck.
//!   cargo run -p accessible-doc --example chromium_probe -- "<window title>"
use std::time::Instant;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::{BSTR, HSTRING, PCWSTR};

fn main() {
    let title = std::env::args().nth(1).expect("window title");
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).expect("UI Automation");
        let hwnd = FindWindowW(PCWSTR::null(), &HSTRING::from(title.as_str())).expect("window not found");
        let t = Instant::now();
        let root = uia.ElementFromHandle(hwnd).expect("element");
        println!("window element: {} ms", t.elapsed().as_millis());
        let docs_cond = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_DocumentControlTypeId.0)).unwrap();
        let t = Instant::now();
        let docs = root.FindAll(TreeScope_Descendants, &docs_cond).expect("find documents");
        let n = docs.Length().unwrap_or(0);
        println!("documents: {n} ({} ms)", t.elapsed().as_millis());
        for i in 0..n {
            let d = docs.GetElement(i).unwrap();
            let desc = d.GetCurrentPropertyValue(UIA_ProviderDescriptionPropertyId).ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| b.to_string()).unwrap_or_default();
            let fw = d.CurrentFrameworkId().map(|b| b.to_string()).unwrap_or_default();
            let name = d.CurrentName().map(|b| b.to_string()).unwrap_or_default();
            println!("\ndocument {i}: name {name:?}, framework {fw:?}\n  provider: {desc}");
            let Ok(tp) = d.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) else {
                println!("  no text pattern (so NVDA reads it through IA2, not UIA text)");
                continue;
            };
            let t = Instant::now();
            let all = tp.DocumentRange().unwrap();
            let text = all.GetText(-1).map(|b| b.to_string()).unwrap_or_default();
            println!("  whole text: {} characters in {} ms", text.chars().count(), t.elapsed().as_millis());
            println!("  starts: {:?}", text.chars().take(160).collect::<String>());
            let r = all.Clone().unwrap();
            r.MoveEndpointByRange(TextPatternRangeEndpoint_End, &r, TextPatternRangeEndpoint_Start).unwrap();
            r.ExpandToEnclosingUnit(TextUnit_Line).unwrap();
            let mut slowest = 0u128;
            for line in 0..25 {
                let t = Instant::now();
                let s = r.GetText(-1).map(|b| b.to_string()).unwrap_or_default();
                let moved = r.Move(TextUnit_Line, 1).unwrap_or(0);
                let ms = t.elapsed().as_millis();
                slowest = slowest.max(ms);
                println!("  line {line:2} ({ms} ms): {:?}", s.chars().take(90).collect::<String>());
                if moved == 0 {
                    break;
                }
            }
            println!("  slowest line step: {slowest} ms");
            let t = Instant::now();
            let sel = tp.GetSelection();
            println!("  selection: {} ({} ms)", sel.map(|s| s.Length().unwrap_or(0)).unwrap_or(-1), t.elapsed().as_millis());
        }
    }
}
