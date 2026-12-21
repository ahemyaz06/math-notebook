//! Import > LaTeX: the same blocks as 0.8.2.2's tex.js on the old app's own test files
//! (tests/fixtures/*.tex). tex_expected.json was made by running tex.js's
//! texToBlocks with Node. Graphs (TikZ, pgfplots) are left out on both sides here: they are
//! compared, graph by graph, in texgraphs.rs.

use nb_native::teximport::{Block, tex_to_blocks};

#[test]
fn same_blocks_as_the_old_app() {
    let expected: serde_json::Value = serde_json::from_str(include_str!("tex_expected.json")).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut wrong = Vec::new();
    for (file, want) in expected.as_object().unwrap() {
        let src = std::fs::read_to_string(dir.join(file)).unwrap();
        let got = tex_to_blocks(&src).unwrap();
        // (graphs are compared in texgraphs.rs; tex_expected.json leaves them out, as here)
        let blocks: Vec<&Block> = got.blocks.iter().filter(|b| !matches!(b, Block::Graph { .. }) && !matches!(b, Block::Note { text } if text.starts_with("A TikZ drawing"))).collect();
        let got_json = serde_json::to_value(&blocks).unwrap();
        if got.title.as_deref() != want["title"].as_str() {
            wrong.push(format!("{file}: title {:?} vs {:?}", got.title, want["title"]));
        }
        let (a, b) = (want["blocks"].as_array().unwrap(), got_json.as_array().unwrap());
        if a.len() != b.len() {
            wrong.push(format!("{file}: {} blocks in the old app, {} here", a.len(), b.len()));
        }
        for (k, (x, y)) in a.iter().zip(b).enumerate() {
            if x != y {
                wrong.push(format!("{file} block {k}:\n  old: {x}\n  new: {y}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn becomes_notebook_html() {
    let got = tex_to_blocks(r"\section{Limits} We know $x^2$ \textbf{grows}.\begin{itemize}\item one\item two\begin{enumerate}\item inner\end{enumerate}\end{itemize}\[ \frac{1}{x} \]").unwrap();
    let html = nb_native::teximport::blocks_html(&got.blocks);
    assert_eq!(
        html,
        r#"<h1>Limits</h1><p>We know <span class="eq" contenteditable="false" data-latex="x^2"></span> <b>grows</b>.</p><ul><li>one</li><li>two<ul><li>inner</li></ul></li></ul><p class="eq-line"><span class="eq" contenteditable="false" data-latex="\frac{1}{x}" data-display="true"></span></p>"#
    );
    // and the notebook reads it as lines: heading, paragraph, 3 list items, an equation line
    let doc = nb_native::doc::Document::from_html(&html);
    assert_eq!(doc.blocks.len(), 6);
    assert_eq!(doc.to_html(), html);
}

/// Lecture notes write \textbf{Example 1:} at the start of a paragraph or of a list item: a
/// heading, so H and 3 in NVDA go from example to example, as in a PDF's pages.
#[test]
fn examples_are_headings() {
    let html = |src: &str| nb_native::teximport::blocks_html(&tex_to_blocks(src).unwrap().blocks);
    let h = html(r"\textbf{Example 1:} Let $y=x^2$. Find it.

As in \textbf{Example 1}, go on.");
    assert!(h.starts_with(r#"<h3>Example 1</h3><p>Let <span class="eq""#), "{h}");
    assert!(h.ends_with("<p>As in <b>Example 1</b>, go on.</p>"), "{h}");
    let h = html(r"\begin{enumerate}\item \textbf{Example 2 (Ladder):} Read. \item one \item two\end{enumerate}");
    assert_eq!(h, "<h3>Example 2 (Ladder)</h3><p>Read.</p><ol><li>one</li><li>two</li></ol>");
}

/// Space asked for after a row (\\[1mm]), a drawn rule and an equation of spaces are not maths.
#[test]
fn spacing_and_rules_are_not_equations() {
    let html = nb_native::teximport::blocks_html(&tex_to_blocks(r"\begin{align*} y &= f(u)\\[1mm] &\vcenter{\hbox{\rule{0.4pt}{3em}}} u = g(v)\\[1mm] &\vcenter{\hbox{\rule{0.4pt}{3em}}} \end{align*} $$\qquad\qquad \quad$$").unwrap().blocks);
    assert_eq!(html.matches("class=\"eq\"").count(), 2, "{html}");
    assert!(!html.contains("mm") && !html.contains("rule") && !html.contains("vcenter"), "{html}");
}
