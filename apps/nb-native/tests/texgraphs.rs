//! TikZ and pgfplots graphs in .tex import: the graphs of the old app's own test files
//! (tests/fixtures), against texgraphs_expected.json, made by running
//! 0.8.2.2's tex.js texToBlocks with Node. Each graph's words, window, formulas, dots and curves.
//! (The descriptions are our own since they are told from left to right, walk.rs: each checked by hand.)

use nb_native::teximport::{Block, tex_to_blocks};
use serde_json::{Value, json};

fn near(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() < 1e-6,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| near(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| near(v, w))),
        _ => a == b,
    }
}

#[test]
fn the_same_graphs_as_the_old_app() {
    let expected: Value = serde_json::from_str(include_str!("texgraphs_expected.json")).unwrap();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut wrong = Vec::new();
    for (file, want) in expected.as_object().unwrap() {
        let got = tex_to_blocks(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap();
        let blocks: Vec<Value> = got
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Graph { graph: g } => Some(json!({
                    "type": "graph", "summary": g["summary"], "span": g["span"],
                    "functions": g.get("functions").and_then(Value::as_array).map(|a| a.iter().map(|f| f["latex"].clone()).collect::<Vec<_>>()).unwrap_or_default(),
                    "points": g["points"].as_array().cloned().unwrap_or_default().iter().map(|p| json!({"kind": p["kind"], "coordinate": p["coordinate"]})).collect::<Vec<_>>(),
                    "curves": g.get("curves").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(|c| json!({"kind": c["kind"], "label": c["label"], "corners": c.get("corners").cloned().unwrap_or(Value::Null), "samples": c.get("samples").and_then(Value::as_array).map_or(0, |s| s.len())})).collect::<Vec<_>>(),
                })),
                Block::Note { text } if text.contains("TikZ") || text.contains("pgfplots") => Some(json!({"type": "note", "text": text})),
                Block::Paragraph { runs } if runs.first().and_then(|r| r.text.as_deref()).is_some_and(|t| t.starts_with("An empty grid")) => {
                    Some(json!({"type": "paragraph", "text": runs[0].text}))
                }
                _ => None,
            })
            .collect();
        let want_blocks = want["blocks"].as_array().unwrap();
        if blocks.len() != want_blocks.len() {
            wrong.push(format!("{file}: {} graph blocks in the old app, {} here", want_blocks.len(), blocks.len()));
        }
        for (k, (w, g)) in want_blocks.iter().zip(&blocks).enumerate() {
            for key in ["type", "summary", "text", "span", "functions", "points", "curves"] {
                let (a, b) = (w.get(key).cloned().unwrap_or(Value::Null), g.get(key).cloned().unwrap_or(Value::Null));
                // the old app's samples: 601 points or so; ours the same way (teacher.rs)
                let ok = if key == "curves" {
                    a.as_array().map(|x| x.len()) == b.as_array().map(|x| x.len())
                        && a.as_array().unwrap_or(&vec![]).iter().zip(b.as_array().unwrap_or(&vec![])).all(|(p, q)| {
                            p["kind"] == q["kind"] && p["label"] == q["label"] && near(&p["corners"], &q["corners"]) && (p["samples"] == 0) == (q["samples"] == 0)
                        })
                } else {
                    near(&a, &b)
                };
                if !ok {
                    wrong.push(format!("{file} graph {k} {key}:\n  old: {a}\n  new: {b}"));
                }
            }
        }
        let notes: Vec<&String> = got.notes.iter().filter(|n| n.contains("TikZ") || n.contains("pgfplots") || n.contains("plot")).collect();
        let want_notes: Vec<&str> = want["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        if notes.iter().map(|s| s.as_str()).collect::<Vec<_>>() != want_notes {
            wrong.push(format!("{file} notes:\n  old: {want_notes:?}\n  new: {notes:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} differences:\n{}", wrong.len(), wrong.join("\n"));
}
