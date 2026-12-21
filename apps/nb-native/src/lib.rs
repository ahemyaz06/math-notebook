//! Math Notebook: a native Rust window (egui for drawing, AccessKit to tell NVDA what is on it).
pub mod app;
pub mod doc;
pub mod docx;
pub mod draw;
pub mod drafts;
pub mod equation;
pub mod export;
pub mod glyphs;
pub mod graph;
pub mod graph_mode;
pub mod graphpic;
pub mod guide;
pub mod html;
pub mod linecheck;
pub mod locks;
pub mod mathml;
pub mod clipboard;
pub mod mathdraw;
pub mod menus;
pub mod notebook;
pub mod omml;
pub mod outside;
pub mod pdfexport;
pub mod pdfimport;
pub mod sampled;
pub mod soundguide;
pub mod sound;
pub mod speech;
pub mod teacher;
pub mod teximport;
pub mod textikz;
pub mod uiadoc;
pub mod walk;
pub mod update;

/// A pattern, compiled the first time it is asked for and kept for the rest of the run. Building
/// a pattern takes far longer than using it, and many are used for every equation on every frame
/// (that made each key press take 230 to 400 ms in a PDF with many equations). Patterns made from
/// names (a document's macros) are kept too; there are only ever a few of them.
pub fn re(pattern: &str) -> &'static regex::Regex {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static MADE: Mutex<Option<HashMap<String, &'static regex::Regex>>> = Mutex::new(None);
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let made = made.get_or_insert_with(HashMap::new);
    if let Some(r) = made.get(pattern) {
        return r;
    }
    let r: &'static regex::Regex = Box::leak(Box::new(regex::Regex::new(pattern).unwrap_or_else(|e| panic!("pattern {pattern:?}: {e}"))));
    made.insert(pattern.to_string(), r);
    r
}

/// Portable mode: the folder named "data" beside the program, when there is one (so the program
/// runs from a USB stick and leaves nothing behind). None: nb-core's usual place is used.
pub fn portable_data_folder(exe: &std::path::Path) -> Option<std::path::PathBuf> {
    let data = exe.parent()?.join("data");
    data.is_dir().then_some(data)
}

/// A file on this computer that some tests read: a real notebook, course PDFs, a graph
/// picture. Their places are in `rust-notebook/local-paths.json`, which is not in git, so that no
/// one's own folders are in the public code. For example:
/// `{"notebook": "D:\\notes\\math.mathnb", "pdf_folder": "D:\\notes\\math", "graph_picture": "D:\\pictures\\graph.png"}`.
/// `name` is a file inside that folder ("" for the place itself). None when the place is not
/// named there or the file is not there: the test is then skipped.
#[doc(hidden)]
pub fn local_test_file(key: &str, name: &str) -> Option<std::path::PathBuf> {
    let list = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-paths.json");
    let places: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(list).ok()?).ok()?;
    let mut path = std::path::PathBuf::from(places.get(key)?.as_str()?);
    if !name.is_empty() {
        path.push(name);
    }
    path.exists().then_some(path)
}

#[cfg(test)]
mod portable_tests {
    #[test]
    fn a_data_folder_beside_the_program_is_used() {
        let dir = std::env::temp_dir().join(format!("nb-native-portable-{}", std::process::id()));
        let exe = dir.join("MathNotebook.exe");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(super::portable_data_folder(&exe), None, "no data folder: the usual place");
        std::fs::write(dir.join("data"), "a file, not a folder").unwrap();
        assert_eq!(super::portable_data_folder(&exe), None, "a file named data is not a folder");
        std::fs::remove_file(dir.join("data")).unwrap();
        std::fs::create_dir(dir.join("data")).unwrap();
        assert_eq!(super::portable_data_folder(&exe), Some(dir.join("data")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
