// Math Notebook, Version B: the native Rust window.
#![windows_subsystem = "windows"]

use eframe::egui;
use nb_native::{app, menus};

/// Portable mode: a folder named "data" beside the program keeps the settings, drafts and
/// imported PDFs there, as 0.8.2.2's portable version did (nothing goes to AppData). Without
/// that folder, nb-core's usual place is used (%LOCALAPPDATA%\MathNotebookRust). A data folder
/// given in MATH_NOTEBOOK_DATA always wins.
fn use_portable_data_folder() {
    if std::env::var_os("MATH_NOTEBOOK_DATA").is_some_and(|d| !d.is_empty()) {
        return;
    }
    if let Some(data) = std::env::current_exe().ok().and_then(|exe| nb_native::portable_data_folder(&exe)) {
        // SAFETY: the very first thing the program does, before any other thread is started.
        unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", &data) };
    }
}

fn main() -> eframe::Result {
    use_portable_data_folder();
    // nb-native --export-pdf notebook.mathnb out.pdf: the PDF without opening a window (for tests
    // and comparisons).
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.len() == 4 && args[1] == "--export-pdf" {
        let text = std::fs::read_to_string(&args[2]).expect("the notebook");
        let nb = nb_native::notebook::Notebook::from_json(&text).expect("a notebook");
        let speech = nb_native::speech::Speech::start();
        let words = |latex: &str, display: bool| {
            speech.speak_latex(latex, display).unwrap_or_else(|| format!("Equation: {}", nb_native::equation::latex_to_plain(latex)))
        };
        let pdf = nb_native::pdfexport::make_pdf(&nb.doc, &nb.name, &words, Some(&nb.to_json())).expect("the PDF");
        std::fs::write(&args[3], pdf).expect("written");
        return Ok(());
    }
    let file = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    // the picture reader's models load in the background, so a pasted graph is read at once
    std::thread::spawn(nb_core::pipeline::warm_picture_reader);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Math Notebook").with_inner_size([1000.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Math Notebook (native)",
        options,
        Box::new(move |cc| {
            app::set_fonts(&cc.egui_ctx);
            // The real Windows menu bar (NVDA reads it like any program's).
            let bar = menus::build();
            let mut main_window: Option<isize> = None;
            #[cfg(windows)]
            {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                if let Ok(h) = cc.window_handle()
                    && let RawWindowHandle::Win32(w) = h.as_raw()
                {
                    // SAFETY: the window lives as long as the app; muda only adds its menu bar to it.
                    unsafe {
                        let _ = bar.menu.init_for_hwnd(w.hwnd.get());
                        quiet_alt_keys(w.hwnd.get());
                    }
                    main_window = Some(w.hwnd.get());
                }
            }
            let ctx = cc.egui_ctx.clone();
            muda::MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: muda::MenuEvent| {
                // hand the click to the window's own queue and wake it
                app::MENU_EVENTS.lock().unwrap().push(e.id);
                ctx.request_repaint();
            })));
            let mut a = app::NotebookApp::new(Some(bar));
            a.hwnd = main_window;
            if let Some(f) = file {
                a.open_path(f);
            }
            Ok(Box::new(a))
        }),
    )
}

/// Alt+= (insert equation), Alt+F7 and other Alt keys that are not menu letters would make
/// Windows beep while it looks for a menu with that letter. The window's own keys handle them,
/// so the beep is taken out: Alt with a key that no menu starts with is answered here.
#[cfg(windows)]
unsafe fn quiet_alt_keys(hwnd: isize) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_SYSCHAR;
    unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
        // The menu letters of File, Import, Edit, Insert, Format, Math, Tools, Help.
        const LETTERS: &[u8] = b"fpeiomth";
        if msg == WM_SYSCHAR {
            let c = (w as u8 as char).to_ascii_lowercase() as u8;
            if !LETTERS.contains(&c) && c != b' ' {
                return 0;
            }
        }
        unsafe { DefSubclassProc(h, msg, w, l) }
    }
    unsafe {
        SetWindowSubclass(hwnd as HWND, Some(proc), 0x6e62, 0);
    }
}
