//! Math Notebook: a native Rust window (egui for drawing, AccessKit to tell NVDA what is on it).
// The maths is a library of its own (crates/nb-maths), under the names it always had here.
pub use nb_maths::{draw, equation, graph, linecheck, re, sampled, signs, walk};

pub mod app;
pub mod doc;
pub mod docx;
pub mod drafts;
pub mod export;
pub mod glyphs;
pub mod graph_mode;
pub mod graphpic;
pub mod guide;
pub mod html;
pub mod locks;
pub mod mathml;
pub mod clipboard;
pub mod diagram;
pub mod mathdraw;
pub mod menus;
pub mod notebook;
pub mod omml;
pub mod outside;
pub mod pdfexport;
pub mod pdfimport;
pub mod soundguide;
pub mod sound;
pub mod speech;
pub mod teacher;
pub mod teximport;
pub mod textikz;
pub mod uiadoc;
pub mod update;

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
