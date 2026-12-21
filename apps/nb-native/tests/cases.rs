//! Functions in pieces (\begin{cases}, and one formula on an interval): the graph's words and
//! its dots, against cases_expected.json, made by running the reference program's (0.8.2.2)
//! makeGraph with Node.
//! (The descriptions are our own since they are told from left to right, walk.rs: each checked by hand.)

use nb_native::graph::make_graph_in;
use serde_json::Value;

#[test]
fn the_same_pieces_as_the_old_app() {
    let expected: Value = serde_json::from_str(include_str!("cases_expected.json")).unwrap();
    let mut wrong = Vec::new();
    for c in expected.as_array().unwrap() {
        let latex = c["latex"].as_str().unwrap();
        let g = make_graph_in(&[latex.to_string()], 0, Some([-5.0, 5.0]), Some([-5.0, 5.0])).unwrap();
        let want: Vec<&str> = c["points"].as_array().unwrap().iter().map(|p| p["label"].as_str().unwrap()).collect();
        let got: Vec<&str> = g.points.iter().map(|p| p["label"].as_str().unwrap()).collect();
        assert_eq!(got, want, "the dots of {latex}");
        if g.summary != c["summary"].as_str().unwrap() {
            wrong.push(format!("{latex}\n  ours: {}\n  old:  {}", g.summary, c["summary"].as_str().unwrap()));
        }
    }
    if std::env::var("SHOW").is_ok() {
        println!("{}", wrong.join("\n"));
    }
    assert!(wrong.is_empty(), "{} descriptions differ:\n{}", wrong.len(), wrong.join("\n"));
}
