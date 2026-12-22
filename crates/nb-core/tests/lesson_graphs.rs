//! The graphs of eight lesson PDFs, read and compared with summaries.json. The PDFs are made by
//! lesson_graphs/lessons.py, which knows what is drawn on each graph; lesson_graphs/check.py saved
//! the summaries after every one agreed with that: each part is read, or is named as not read.
//! After a wanted change of the reader, run check.py with --save (its first lines say how).
use nb_core::plumb::{Document, words};

fn folder() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lesson_graphs/pdfs")
}

/// The words of every graph in a PDF, in the order they are found.
fn summaries(path: &std::path::Path) -> Vec<String> {
    let mut doc = Document::load(&std::fs::read(path).unwrap()).unwrap();
    let mut out = vec![];
    for i in 0..doc.page_count() {
        let page = doc.page(i).unwrap();
        let top = doc.initial_doctop(i).unwrap();
        let chars: Vec<words::WChar> = page.chars.iter().map(|c| words::WChar::of(c, top)).collect();
        let page_words = words::extract_words(&chars, false);
        let boxes = nb_core::inspect::inspect_page(path, i, &page).unwrap();
        for (_, r) in nb_core::vector_graph::read_boxes(&page, &chars, &page_words, &boxes) {
            out.push(r.unwrap()["summary"].as_str().unwrap_or("").to_string());
        }
    }
    out
}

#[test]
fn every_lesson_graph_is_read_or_says_what_is_missing() {
    let expected: std::collections::BTreeMap<String, Vec<String>> = serde_json::from_str(&std::fs::read_to_string(folder().join("summaries.json")).unwrap()).unwrap();
    assert_eq!(expected.values().map(Vec::len).sum::<usize>(), 48);
    let (mut whole, mut partly) = (0, 0);
    for (name, wanted) in &expected {
        let got = summaries(&folder().join(format!("{name}.pdf")));
        for (n, (g, w)) in got.iter().zip(wanted).enumerate() {
            assert_eq!(g, w, "{name}, graph {}", n + 1);
            // the first sentence tells it, and the end names it
            let first = g.split(". ").next().unwrap();
            assert_eq!(first.contains("not read"), g.contains(" Not read: "), "{g}");
            if first.contains("not read") { partly += 1 } else { whole += 1 }
        }
        assert_eq!(got.len(), wanted.len(), "{name}");
    }
    println!("{whole} read whole, {partly} say what is missing");
}

/// What went wrong before: told by name, so a mistake in the saved list would not hide it.
#[test]
fn what_was_wrong_before() {
    let of = |name: &str| summaries(&folder().join(format!("{name}.pdf"))).join("\n");
    let implicit = of("implicit");
    assert!(implicit.contains("goes around and closes: it reaches from x = −3 to 3 and from y = −3 to 3"), "a circle is not a point: {implicit}");
    assert!(implicit.contains("joining (−2, −1), (3, −1), (3, 3) and (−2, −1)"), "a triangle has its corners: {implicit}");
    let styles = of("styles");
    assert!(!styles.contains("magenta"), "a light blue grid is no curve: {styles}");
    assert!(styles.contains("a box with the words “f, g”"), "{styles}");
    let asymptotes = of("asymptotes");
    assert!(asymptotes.contains("A dashed black line comes in from the left edge at (−4, 2), runs level at y = 2 across the y-axis at y = 2 to the right edge at (6, 2)."), "{asymptotes}");
    assert!(asymptotes.contains("A dashed black line is a vertical line at x = 1, from y = −4 to 6."), "{asymptotes}");
    let limits = of("limits");
    assert!(limits.contains("A black line starts at the solid dot at (1, 1), runs level at y = 1 to the open dot at (2, 1)."), "the steps of the floor function: {limits}");
    // (the upper graph's curve goes on, hidden, through the lower graph)
    assert!(!asymptotes.split('\n').nth(1).unwrap().contains("blue"), "{asymptotes}");
    assert!(!of("by-hand").split('\n').next().unwrap().contains("straight line"), "bends are not straight");
}
