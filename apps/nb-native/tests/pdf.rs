//! Save as PDF, read back with PDFium (the engine nb-core uses): one page per page break, the
//! words are real text in reading order, and the notebook comes back out of the file.
//! With NB_NATIVE_PDF_PICTURE=folder, page 1 is also saved as a picture to look at.

use nb_native::doc::Document;
use nb_native::equation::latex_to_plain;
use pdfium_render::prelude::*;

#[test]
fn the_pdf_reads_back() {
    let doc = Document::from_html(
        r#"<h1>Workshop 31</h1><p>We know <b>this</b>: <span class="eq" contenteditable="false" data-latex="f(x) = x^{2}"></span> is a parabola.</p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="f'(x) = \frac{2x}{x^{2} + 1}" data-display="true"></span></p><ul><li>first point</li><li>second point</li></ul><table><tr><th scope="col">x</th><th scope="col">f(x)</th></tr><tr><td>1</td><td>2</td></tr></table><hr class="page-break"><h2>Next page</h2><p>The end.</p>"#,
    );
    let words = |latex: &str, _: bool| format!("Equation: {}", latex_to_plain(latex));
    let nb = r#"{"format":"math-notebook","version":1,"name":"W","html":"<p>x</p>"}"#;
    let bytes = nb_native::pdfexport::make_pdf(&doc, &[], "Workshop 31", &words, Some(nb)).unwrap();
    let (pages, text1, text2) = nb_core::pdf::with_pdfium(|p| {
        let pdf = p.load_pdf_from_byte_slice(&bytes, None).map_err(|e| e.to_string())?;
        let n = pdf.pages().len();
        let t1 = pdf.pages().get(0).unwrap().text().unwrap().all();
        let t2 = pdf.pages().get(1).unwrap().text().unwrap().all();
        if let Ok(dir) = std::env::var("NB_NATIVE_PDF_PICTURE") {
            let img = pdf.pages().get(0).unwrap().render_with_config(&PdfRenderConfig::new().set_target_width(900)).unwrap().as_image();
            img.into_rgb8().save(std::path::Path::new(&dir).join("pdf-page1.png")).unwrap();
        }
        Ok((n, t1, t2))
    })
    .unwrap();
    assert_eq!(pages, 2, "the page break starts page 2");
    let flat = text1.split_whitespace().collect::<Vec<_>>().join(" ");
    for want in ["Workshop 31", "We know this:", "is a parabola.", "first point", "second point"] {
        assert!(flat.contains(want), "{want:?} in {flat:?}");
    }
    assert!(flat.find("Workshop").unwrap() < flat.find("first point").unwrap(), "in reading order");
    assert!(text2.contains("Next page") && text2.contains("The end."));
    assert_eq!(nb_core::attachments::read(&bytes).unwrap().as_deref(), Some(nb));
}
