//! File > Import with a file that is not a PDF or LaTeX (a name typed in the Windows file box):
//! a notebook opens as File > Open opens it, anything else is refused with a reason. Before, a
//! notebook given to Import was read as LaTeX and its inner code came into the document.

use eframe::egui;
use nb_native::app::NotebookApp;

fn setup(name: &str) -> (NotebookApp, std::path::PathBuf) {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let dir = std::env::temp_dir().join(format!("nb-native-import-file-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", dir.join("data")) };
    let ctx = egui::Context::default();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    app.use_drafts_folder(dir.join("drafts"));
    (app, dir)
}

const NOTEBOOK: &str = r#"{"format": "math-notebook", "version": 1, "name": "Calculus notes", "html": "<h1>Calculus notes</h1><p class=\"eq-line\"><span class=\"eq\" contenteditable=\"false\" data-latex=\"f(x) = x^{3} - 3x\" data-display=\"true\"></span></p>"}"#;

#[test]
fn a_notebook_given_to_import_opens_as_a_notebook() {
    for (case, file) in [("named", "Calculus notes.mathnb"), ("renamed", "Calculus notes.txt")] {
        let (mut app, dir) = setup(case);
        let path = dir.join(file);
        std::fs::write(&path, NOTEBOOK).unwrap();
        app.import_file(&path);
        let text = app.nb.doc.text.clone();
        assert!(text.starts_with("Calculus notes"), "{case}: {text:?}");
        assert!(!text.contains("math-notebook") && !text.contains("data-latex"), "{case}: the file's code came in: {text:?}");
        assert_eq!(app.nb.doc.equations().count(), 1, "{case}: the equation is an equation");
    }
}

#[test]
fn a_file_import_cannot_read_is_refused() {
    let (mut app, dir) = setup("other");
    let path = dir.join("shopping.txt");
    std::fs::write(&path, "milk\neggs\n").unwrap();
    let before = app.nb.doc.text.clone();
    app.import_file(&path);
    assert_eq!(app.nb.doc.text, before, "nothing came in");
    assert!(app.status().starts_with("shopping.txt cannot be imported"), "{}", app.status());
}
