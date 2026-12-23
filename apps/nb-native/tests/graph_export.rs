//! A graph in the PDF and Word files: drawn above its description, as decoration for a
//! screen reader, and the description whole and without the notebook's keys.
//! With NB_NATIVE_EXPORT_FILES=folder, both files are saved there to look at.

use nb_native::doc::Document;
use nb_native::graph;
use pdfium_render::prelude::*;

fn notebook() -> (Document, Vec<(String, serde_json::Value)>) {
    let mut html = String::from("<h1>Two graphs</h1><p>Before.</p>");
    let mut graphs = vec![];
    for (id, latex) in [("g1", r"y = \frac{1}{x}"), ("g2", r"y = \frac{x^{2} - 4}{x - 2}")] {
        let rec = graph::make_graph(&[latex.into()], 0).unwrap();
        html += &format!(r#"<p class="graph-line" data-graph-id="{id}">{}</p>"#, nb_native::html::escape_text(&format!("Graph: Description: {} Press Enter to explore it by sound.", rec.summary)));
        graphs.push((id.to_string(), serde_json::to_value(&rec).unwrap()));
    }
    // a graph whose record is missing: only its words
    html += r#"<p class="graph-line" data-graph-id="gone">Graph: Description: y = 7: level. Press Enter to explore it by sound.</p><p>After.</p>"#;
    (Document::from_html(&html), graphs)
}

fn save(name: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("NB_NATIVE_EXPORT_FILES") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

#[test]
fn a_pdf_has_its_graphs() {
    let (doc, graphs) = notebook();
    let words = |l: &str, _: bool| l.to_string();
    let bytes = nb_native::pdfexport::make_pdf(&doc, &graphs, "Two graphs", &words, None).unwrap();
    save("graphs.pdf", &bytes);
    let raw = String::from_utf8_lossy(&bytes);
    assert!(!raw.contains("/Figure"), "the pictures are decoration: the words are read once");
    let (blue, text) = nb_core::pdf::with_pdfium(|p| {
        let pdf = p.load_pdf_from_byte_slice(&bytes, None).map_err(|e| e.to_string())?;
        let mut text = String::new();
        let mut blue = 0;
        for page in pdf.pages().iter() {
            text += &page.text().unwrap().all();
            let img = page.render_with_config(&PdfRenderConfig::new().set_target_width(612)).unwrap().as_image().into_rgb8();
            blue += img.pixels().filter(|p| p[2] > 150 && p[0] < 90).count();
        }
        Ok((blue, text))
    })
    .unwrap();
    assert!(blue > 400, "the curves are drawn: {blue} blue dots");
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("vertical asymptote at x = 0") && flat.contains("Graph: Description: y = 7: level.") && flat.contains("After."), "{flat}");
    assert!(!flat.contains("Press Enter"), "{flat}");
}

#[test]
fn a_word_document_has_its_graphs() {
    let (doc, graphs) = notebook();
    let (bytes, problems) = nb_native::docx::make_docx(&doc, &graphs, "Two graphs");
    save("graphs.docx", &bytes);
    assert!(problems.is_empty());
    let raw = String::from_utf8_lossy(&bytes);
    assert_eq!(raw.matches("<wp:inline").count(), 2);
    assert_eq!(raw.matches("adec:decorative ").count(), 2, "marked as decoration: the words are read once");
    assert!(raw.contains("> Description: y = 1/x: starts at the left edge, goes down without end, beside the vertical asymptote at x = 0;"));
    assert!(raw.contains("word/media/graph2.png") && raw.contains(r#"Target="media/graph2.png""#));
    assert!(!raw.contains("Press Enter"));
    // the picture is a PNG with a blue curve in it
    let at = bytes.windows(8).position(|w| w == b"\x89PNG\r\n\x1a\n").expect("a PNG");
    let img = image::load_from_memory(&bytes[at..]).unwrap().into_rgb8();
    assert_eq!(img.width(), 1140);
    assert!(img.pixels().filter(|p| p[2] > 150 && p[0] < 90).count() > 2000);
}

/// A graph of vertices and edges is drawn in both files too, above its words.
#[test]
fn vertices_and_edges_are_drawn_in_both_files() {
    let typed = "A->B 5, B-C, C-A, C-C: loop";
    let d = nb_diagram::Diagram::read(typed).unwrap();
    let graphs = vec![("d1".to_string(), nb_native::diagram::record(typed, &d))];
    let line = format!("Graph: Description: {} Press Enter to explore it.", d.summary());
    let doc = Document::from_html(&format!(r#"<p>Before.</p><p class="graph-line" data-graph-id="d1">{line}</p>"#));

    let words = |l: &str, _: bool| l.to_string();
    let bytes = nb_native::pdfexport::make_pdf(&doc, &graphs, "Vertices", &words, None).unwrap();
    save("vertices.pdf", &bytes);
    assert!(!String::from_utf8_lossy(&bytes).contains("/Figure"), "decoration: the words are read once");
    let (blue, orange, text) = nb_core::pdf::with_pdfium(|p| {
        let pdf = p.load_pdf_from_byte_slice(&bytes, None).map_err(|e| e.to_string())?;
        let page = pdf.pages().get(0).unwrap();
        let img = page.render_with_config(&PdfRenderConfig::new().set_target_width(1224)).unwrap().as_image().into_rgb8();
        let count = |f: &dyn Fn(&image::Rgb<u8>) -> bool| img.pixels().filter(|p| f(p)).count();
        Ok((count(&|p| p[2] > 150 && p[0] < 90), count(&|p| p[0] > 200 && p[2] < 60), page.text().unwrap().all()))
    })
    .unwrap();
    assert!(blue > 300, "three dots: {blue} blue places");
    assert_eq!(orange, 0, "where you are is not for a file");
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("Graph: Description: 3 vertices, 3 edges and 1 arrow.") && !flat.contains("Press Enter"), "{flat}");

    let (bytes, problems) = nb_native::docx::make_docx(&doc, &graphs, "Vertices");
    save("vertices.docx", &bytes);
    assert!(problems.is_empty());
    let raw = String::from_utf8_lossy(&bytes);
    assert_eq!((raw.matches("<wp:inline").count(), raw.matches("adec:decorative ").count()), (1, 1));
    let at = bytes.windows(8).position(|w| w == b"\x89PNG\r\n\x1a\n").expect("a PNG");
    let img = image::load_from_memory(&bytes[at..]).unwrap().into_rgb8();
    if let Ok(dir) = std::env::var("NB_NATIVE_EXPORT_FILES") {
        img.save(std::path::Path::new(&dir).join("vertices.png")).unwrap();
    }
    assert!(img.pixels().filter(|p| p[2] > 150 && p[0] < 90).count() > 300);
}

/// A description shortened with F4 is whole in the file, and still short in the notebook.
#[test]
fn a_shortened_description_is_whole_in_the_pdf() {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", std::env::temp_dir().join(format!("nb-native-export-{}", std::process::id()))) };
    let mut app = nb_native::app::NotebookApp::new(None);
    let mut rec = serde_json::to_value(graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap()).unwrap();
    rec["summary"] = "A parabola. It has a valley at 0, minus 4.".into();
    app.nb.graphs = vec![("g".into(), rec)];
    app.nb.doc = Document::from_html(r#"<p class="graph-line" data-graph-id="g" data-short="true">Graph: A parabola. The rest of the description is hidden; F4 shows it. Press Enter to explore it by sound.</p>"#);
    let before = app.nb.doc.to_html();
    let (bytes, _) = app.pdf_bytes(false).unwrap();
    let text = nb_core::pdf::with_pdfium(|p| Ok(p.load_pdf_from_byte_slice(&bytes, None).unwrap().pages().get(0).unwrap().text().unwrap().all())).unwrap();
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains("Graph: Description: A parabola. It has a valley at 0, minus 4."), "{flat}");
    assert!(!flat.contains("F4") && !flat.contains("Press Enter"), "{flat}");
    assert_eq!(app.nb.doc.to_html(), before);
    assert!(nb_core::attachments::read(&bytes).unwrap().unwrap().contains("data-short"));
}

/// A web page showed only the words of a graph, and told the reader to press Enter.
#[test]
fn a_web_page_has_its_graphs() {
    let mut nb = nb_native::notebook::Notebook::new();
    (nb.doc, nb.graphs) = notebook();
    let page = nb_native::export::web_page(&nb);
    save("graphs.html", page.as_bytes());
    assert_eq!(page.matches(r#"<img alt="" src="data:image/png;base64,"#).count(), 2, "decoration: the words are read once");
    assert!(page.contains("Description: y = 1/x: starts at the left edge") && page.contains("Graph: Description: y = 7: level.") && page.contains("After."));
    assert!(!page.contains("Press Enter"));
}
