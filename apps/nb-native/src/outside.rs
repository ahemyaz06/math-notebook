//! Everything that reaches out of the program: Windows' file and message boxes, web pages, the
//! printer and the clipboard. With MATH_NOTEBOOK_TEST=1 none of it happens, so a test that presses
//! keys at random cannot open a window on the screen or change what was copied. A file box then
//! answers as if Cancel was pressed, and the clipboard is one of the program's own.

use std::path::PathBuf;
use std::sync::Mutex;

pub fn testing() -> bool {
    std::env::var("MATH_NOTEBOOK_TEST").as_deref() == Ok("1")
}

/// Windows' Open and Save boxes. None: cancelled.
pub trait Ask {
    fn ask_open(self) -> Option<PathBuf>;
    fn ask_save(self) -> Option<PathBuf>;
}
impl Ask for rfd::FileDialog {
    fn ask_open(self) -> Option<PathBuf> {
        if testing() { None } else { self.pick_file() }
    }
    fn ask_save(self) -> Option<PathBuf> {
        if testing() { None } else { self.save_file() }
    }
}

/// A question box's answer.
pub fn answer(question: rfd::MessageDialog) -> rfd::MessageDialogResult {
    if testing() { rfd::MessageDialogResult::Cancel } else { question.show() }
}

/// Windows opens ("open") or prints ("print") a file or web page with the program it has for it.
/// True when it took it.
pub fn shell(verb: &str, what: &str, visible: bool) -> bool {
    if testing() {
        return true;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (verb, what) = (wide(verb), wide(what));
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), what.as_ptr(), std::ptr::null(), std::ptr::null(), visible as i32) };
        r as isize > 32
    }
    #[cfg(not(windows))]
    {
        let _ = (verb, what, visible);
        false
    }
}

/// The tests' clipboard: its HTML and its text.
pub static COPIED: Mutex<Option<(String, String)>> = Mutex::new(None);
