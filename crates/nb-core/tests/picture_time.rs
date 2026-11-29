//! The picture time limit (the author's rule, 2026-11-27): once a PDF's pages are all read, a
//! picture still waiting for the picture reader has a few seconds; if they run out, the app is
//! told which page and which picture, and "Try again" reads it with a longer limit.
//! Uses the course PDFs named in reference/local-paths.json (skipped when that is missing),
//! with the limit made 1 ms so the pictures run out of time.
use nb_core::{pipeline, reader::Reader, store};
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn pictures_run_out_of_time_and_can_be_tried_again() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let Ok(paths) = std::fs::read_to_string(root.join("reference/local-paths.json")) else {
        eprintln!("skipped: no reference/local-paths.json");
        return;
    };
    let folder = PathBuf::from(serde_json::from_str::<Value>(&paths).unwrap()["pdf_folder"].as_str().unwrap());
    let data = std::env::temp_dir().join(format!("nb-picture-time-{}", std::process::id()));
    // SAFETY: set before any other thread of this test program reads the environment.
    unsafe {
        std::env::set_var("MATH_NOTEBOOK_DATA", &data);
        std::env::set_var("MATH_NOTEBOOK_TEST", "1");
        std::env::set_var("MATH_NOTEBOOK_PICTURE_LIMIT_MS", "1");
        // An optimized build looks only beside the program, so the workspace's runtime is named.
        let runtime = root.join("runtime");
        std::env::set_var("MATH_NOTEBOOK_PDFIUM", runtime.join("pdfium.dll"));
        std::env::set_var("MATH_NOTEBOOK_ONNXRUNTIME", runtime.join("onnxruntime.dll"));
        std::env::set_var("MATH_NOTEBOOK_GRAPH_MODELS", runtime.join("graph_reader"));
    }
    let mut pdfs: Vec<PathBuf> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf"))).collect();
    pdfs.sort();
    let reader = Reader::new();
    for pdf in pdfs {
        let meta = store::add_document(&std::fs::read(&pdf).unwrap(), &pdf.file_name().unwrap().to_string_lossy()).unwrap();
        let id = meta["id"].as_str().unwrap().to_string();
        reader.request(&id).unwrap();
        wait_until("the PDF and its pictures", Duration::from_secs(300), || {
            let s = reader.snapshot(&id);
            s["state"].as_str().is_some_and(|st| st.starts_with("done")) && s["figures_waiting"] == 0
        });
        let snap = reader.snapshot(&id);
        let timed = snap["pictures_timed_out"].as_array().unwrap().clone();
        if timed.is_empty() {
            continue; // no pictures in this PDF
        }
        // Each one names its page, its line and its picture, and is saved as not read in time.
        let first = &timed[0];
        let (page, line) = (first["page"].as_u64().unwrap() as usize, first["line"].as_i64().unwrap());
        assert!(first["picture"].as_str().is_some_and(|p| p.ends_with(".png")), "{first}");
        let record = pipeline::load_saved_page(&id, page).unwrap();
        let fig = record["figures"].as_array().unwrap().iter().find(|f| f["line"] == line).unwrap();
        assert_eq!(fig["timed_out"], true, "{fig}");
        assert_eq!(fig["pending"], false, "{fig}");
        assert_eq!(fig["numbers"]["status"], "timed_out", "{fig}");
        assert_eq!(fig["numbers"]["message"], pipeline::TIMED_OUT_MESSAGE);
        // "Try again" with a longer limit: it is read, and leaves the list.
        assert!(reader.retry_picture(&id, page, line, Some(Duration::from_secs(30))).unwrap());
        assert!(!reader.retry_picture(&id, page, line, None).unwrap(), "only a picture that ran out of time is tried again");
        wait_until("the picture tried again", Duration::from_secs(60), || reader.snapshot(&id)["figures_waiting"] == 0);
        let record = pipeline::load_saved_page(&id, page).unwrap();
        let fig = record["figures"].as_array().unwrap().iter().find(|f| f["line"] == line).unwrap();
        assert!(fig.get("timed_out").is_none(), "{fig}");
        assert_eq!(fig["pending"], false, "{fig}");
        assert_ne!(fig["numbers"]["status"], "timed_out", "{fig}");
        assert!(fig["picture_reader"].is_number(), "{fig}");
        let left = reader.snapshot(&id)["pictures_timed_out"].as_array().unwrap().len();
        assert_eq!(left, timed.len() - 1);
        // Without a limit (None), the same picture reads as before.
        let picture = store::document_dir(&id).unwrap().join("pages").join(first["picture"].as_str().unwrap());
        let a = pipeline::read_graph_numbers(&picture).unwrap();
        let b = pipeline::read_graph_numbers_within(&picture, &|| None).unwrap();
        assert_eq!(a, b);
        // A time already over stops it at once.
        let t = Instant::now();
        let e = pipeline::read_graph_numbers_within(&picture, &|| Some(Instant::now())).unwrap_err();
        assert_eq!(e, nb_core::graph_reader::engine::STOPPED);
        assert!(t.elapsed() < Duration::from_secs(1));
        // A pasted picture: within its limit it reads as without one; with no time it says so.
        let bytes = std::fs::read(&picture).unwrap();
        assert_eq!(pipeline::read_picture_bytes_within(&bytes, pipeline::PASTED_PICTURE_LIMIT).unwrap(), pipeline::read_picture_bytes(&bytes).unwrap());
        let t = Instant::now();
        let r = pipeline::read_picture_bytes_within(&bytes, Duration::ZERO).unwrap();
        assert_eq!(r["status"], "timed_out", "{r}");
        assert!(t.elapsed() < Duration::from_secs(1));
        let _ = std::fs::remove_dir_all(&data);
        return;
    }
    panic!("no course PDF had a picture to read");
}
