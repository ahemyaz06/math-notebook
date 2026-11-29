//! Import > LaTeX: the same blocks as 0.8.2.2's tex.js on the old app's own test files
//! (reference/notebook/test-fixtures/math/*.tex). tex_expected.json was made by running tex.js's
//! texToBlocks with Node. Graphs (TikZ, pgfplots) are left out on both sides here: they are
//! compared, graph by graph, in texgraphs.rs.

use nb_native::teximport::{Block, tex_to_blocks};

#[test]
fn same_blocks_as_the_old_app() {
    let expected: serde_json::Value = serde_json::from_str(include_str!("tex_expected.json")).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notebook/test-fixtures/math");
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
