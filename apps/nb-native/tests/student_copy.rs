//! What a teacher hides is nowhere in the student's copy: not in its text, not in its file, and
//! not said by graph mode. Headless and silent.

use nb_native::doc::{Document, Mark};
use nb_native::graph::{self, GraphRecord};
use nb_native::graph_mode::{GKey, GraphMode, Out};
use nb_native::notebook::Notebook;
use nb_native::teacher::{hide_lines, hide_words, student_copy, student_graph};
use serde_json::{Value, json};

fn nb(html: &str) -> Notebook {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let mut n = Notebook::new();
    n.name = "Quiz".into();
    n.teacher = true;
    n.doc = Document::from_html(html);
    n
}

fn graph_of(latex: &str, student: Value) -> Value {
    let mut g = serde_json::to_value(graph::make_graph(&[latex.into()], 0).unwrap()).unwrap();
    g["student"] = student;
    g
}

/// Everything the student hears from these keys on the student's version of the graph.
fn heard(g: &Value, keys: &[GKey]) -> Vec<String> {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    let rec: GraphRecord = serde_json::from_value(student_graph(g)).unwrap();
    let mut engine = nb_native::sound::Engine::new();
    let (mut m, words) = GraphMode::open("g1", &rec, 0.5, &mut engine).unwrap();
    let mut out = vec![words, rec.summary.clone()];
    for k in keys {
        for o in m.key(*k, &mut engine) {
            if let Out::Say(s) = o {
                out.push(format!("{k:?}: {s}"));
            }
        }
    }
    out
}

#[test]
fn a_hidden_part_inside_another_hidden_part_leaves_nothing_behind() {
    let mut n = nb("<p>The secret is ab and more here. Keep this.</p>");
    let at = |n: &Notebook, w: &str| n.doc.text.find(w).unwrap();
    let a = at(&n, "ab");
    hide_words(&mut n.doc, a, a + 2);
    let (s, e) = (at(&n, "secret"), at(&n, " Keep"));
    n.doc.marks.push(Mark { start: s, end: e, tag: "span".into(), attrs: vec![("data-teacher".into(), "only".into())] });
    let html = student_copy(&n).doc.to_html();
    assert_eq!(html, "<p>The ______ Keep this.</p>");
}

#[test]
fn a_picture_that_is_not_in_the_student_copy_is_not_in_its_file() {
    let mut n = nb(r#"<p>Question</p><p class="graph-line" data-picture="p1">Picture: the answer</p><p data-picture="p2">Picture: the question</p>"#);
    n.pictures = Some(json!({"p1": "ANSWERPIXELS", "p2": "QUESTIONPIXELS"}));
    hide_lines(&mut n.doc, 1, 1);
    let file = student_copy(&n).to_json();
    assert!(!file.contains("ANSWERPIXELS"), "{file}");
    assert!(file.contains("QUESTIONPIXELS"), "{file}");
}

#[test]
fn points_hidden_with_the_formula_shown_are_not_said_in_graph_mode() {
    let keys = [GKey::Period, GKey::Period, GKey::Comma, GKey::Comma, GKey::Comma, GKey::Comma, GKey::ListPoints, GKey::I];
    let said = heard(&graph_of("y = x^{2} - 4", json!({"hideFormula": false, "hide": ["zeros", "extrema"]})), &keys);
    let all = said.join("\n");
    assert!(!all.contains("x-axis") && !all.contains("valley"), "{said:#?}");
    assert!(all.contains("crosses the y-axis at"), "{said:#?}");
}

#[test]
fn hidden_corners_are_not_in_the_description() {
    for hide_formula in [false, true] {
        let said = heard(&graph_of("y = |x - 1|", json!({"hideFormula": hide_formula, "hide": ["corners"]})), &[GKey::Period, GKey::ListPoints, GKey::I]);
        assert!(!said.join("\n").contains("corner"), "{said:#?}");
    }
}

#[test]
fn hidden_peaks_and_asymptotes_are_not_listed_or_added() {
    for hide_formula in [false, true] {
        let said = heard(&graph_of("y = x^{2} - 4", json!({"hideFormula": hide_formula, "hide": ["extrema"]})), &[GKey::Comma, GKey::Comma, GKey::ListPoints, GKey::I]);
        assert!(!said.join("\n").contains("valley"), "{said:#?}");
        let said = heard(&graph_of("y = \\frac{1}{x - 2}", json!({"hideFormula": hide_formula, "hide": ["asymptotes"]})), &[GKey::Asymptotes, GKey::AddAsymptotes, GKey::ListPoints, GKey::I]);
        assert!(!said.join("\n").contains("x = 2") && !said.join("\n").contains("y = 0"), "{said:#?}");
        assert!(said.iter().any(|s| s.contains("left the asymptotes for you to find")), "{said:#?}");
    }
}

#[test]
fn nothing_hidden_says_everything() {
    let said = heard(&graph_of("y = |x - 1|", json!({"hideFormula": false, "hide": []})), &[GKey::ListPoints]);
    assert!(said.last().unwrap().contains("4 points of interest"), "{said:#?}");
}

/// (x^2 - 4)/(x - 2) is x + 2 with a hole at (2, 4): without the formula the student still
/// hears the hole, and the corner of |x - 1| at (1, 0).
#[test]
fn a_graph_without_its_formula_keeps_its_holes_and_corners() {
    let student = json!({"hideFormula": true, "hide": []});
    let said = heard(&graph_of("y = \\frac{x^{2} - 4}{x - 2}", student.clone()), &[GKey::ListPoints]);
    assert!(said.last().unwrap().contains("hole at 2, 4"), "{said:#?}");
    let said = heard(&graph_of("y = |x - 1|", student), &[GKey::ListPoints]);
    assert!(said.last().unwrap().contains("sharp corner at 1, 0"), "{said:#?}");
}

#[test]
fn a_page_graph_keeps_its_hidden_points_back() {
    let g = json!({"summary": "The curve crosses the x-axis at 2.", "span": {"x": [-5.0, 5.0], "y": [-5.0, 5.0]}, "points": [],
        "curves": [{"kind": "curve", "color": "", "samples": [[-4, -6], [0, -2], [4, 2]], "crosses_x_axis_at": [2], "turning_points": []}],
        "student": {"hideFormula": false, "hide": ["zeros"]}});
    let said = heard(&g, &[GKey::ListPoints, GKey::I]);
    let all = said.join("\n");
    assert!(!all.contains("x-axis"), "{said:#?}");
    assert!(all.contains("crosses the y-axis at minus 2") && all.contains("A curve from the page."), "{said:#?}");
}

#[test]
fn a_hidden_formula_takes_its_comment_with_it() {
    let mut n = nb(r#"<p><span class="eq" contenteditable="false" data-latex="y = x^{2} - 4"></span> <span class="comment"># opens up, valley at minus 4</span></p><p class="graph-line" data-graph-id="g1">Graph</p>"#);
    n.graphs.push(("g1".into(), graph_of("y = x^{2} - 4", json!({"hideFormula": true, "hide": ["extrema"]}))));
    let file = student_copy(&n).to_json();
    assert!(!file.contains("opens up") && !file.contains("x^{2}"), "{file}");
}
