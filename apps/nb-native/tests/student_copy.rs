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

/// What the PDF reader left out is told with its places. With the asymptotes kept back, the
/// student's file must not say where a dashed line is, only that something is missing.
#[test]
fn a_page_graph_does_not_tell_what_was_left_out() {
    let mut n = nb(r#"<p class="graph-line" data-graph-id="g1">Graph</p>"#);
    let g = |hide: serde_json::Value| json!({"summary": "The graph shows x from −5 to 5 and y from −5 to 5, but 1 part of it was not read. Not read: a vertical dashed black line at x = 1.25.",
        "span": {"x": [-5.0, 5.0], "y": [-5.0, 5.0]}, "points": [], "left_out": ["a vertical dashed black line at x = 1.25, from y = −5 to 5"],
        "curves": [{"kind": "curve", "color": "", "samples": [[-4, -6], [0, -2], [4, 2]], "crosses_x_axis_at": [2], "turning_points": []}],
        "student": {"hideFormula": false, "hide": hide}});
    n.graphs.push(("g1".into(), g(json!(["asymptotes"]))));
    let file = student_copy(&n).to_json();
    assert!(!file.contains("1.25") && !file.contains("dashed"), "{file}");
    assert!(file.contains("1 part of it was not read from the PDF."), "{file}");
    // with nothing kept back, students are told what the teacher is told
    n.graphs[0].1 = g(json!([]));
    assert!(student_copy(&n).to_json().contains("x = 1.25"));
}

/// The line that shows an asymptote on a page is a curve of the graph ("dashed line y = 2.25"). With
/// the asymptotes kept back it is not in the student's file, and graph mode does not tell it.
#[test]
fn a_page_graph_keeps_the_lines_of_its_asymptotes_back() {
    let g = |hide: serde_json::Value| json!({"summary": "A blue curve. A dashed black line runs level at y = 2.25. A dashed black line is a vertical line at x = 1.25.",
        "span": {"x": [-5.0, 5.0], "y": [-5.0, 5.0]}, "points": [],
        "curves": [{"kind": "curve", "color": "blue", "samples": [[-5, 2], [0, 0], [0.9, -5]]}, {"kind": "curve", "color": "blue", "samples": [[1.7, 5], [3, 3], [5, 2.5]]},
                   {"kind": "straight pieces", "color": "black", "dashed": true, "corners": [[-5, 2.25], [5, 2.25]]},
                   {"kind": "straight pieces", "color": "black", "dashed": true, "corners": [[1.25, -5], [1.25, 5]]}],
        "student": {"hideFormula": false, "hide": hide}});
    let mut n = nb(r#"<p class="graph-line" data-graph-id="g1">Graph</p>"#);
    n.graphs.push(("g1".into(), g(json!(["asymptotes"]))));
    let file = student_copy(&n).to_json();
    assert!(!file.contains("2.25") && !file.contains("1.25") && file.contains("2 curves from the page."), "{file}");
    let said = heard(&g(json!(["asymptotes"])), &[GKey::ListPoints, GKey::I]).join("\n");
    assert!(!said.contains("2.25") && !said.contains("1.25") && !said.contains("asymptote"), "{said}");
    // with something else kept back they stay
    n.graphs[0].1 = g(json!(["zeros"]));
    let file = student_copy(&n).to_json();
    assert!(file.contains("2.25") && file.contains("1.25"), "{file}");
}

// ---------- what is hidden stays hidden when the teacher edits ----------

const HIDDEN: &str = r#"<p>Question</p><p data-teacher="only">secret</p><p>a <span data-teacher="only">word</span> b</p>"#;

fn students_see(n: &Notebook) -> String {
    student_copy(n).doc.to_html()
}
fn typed_over(n: &mut Notebook, old: &str, new: &str) {
    let a = n.doc.text.find(old).unwrap();
    n.doc.erase(a, a + old.len());
    n.doc.insert(a, new);
}

#[test]
fn a_new_answer_typed_over_a_hidden_one_is_hidden() {
    let mut n = nb(HIDDEN);
    typed_over(&mut n, "word", "answer");
    assert_eq!(students_see(&n), "<p>Question</p><p>a ______ b</p>");
    assert!(n.doc.to_html().contains(r#"<span data-teacher="only">answer</span>"#));
    // with the space after it, as Ctrl+Shift+Right selects a word
    let mut n = nb(HIDDEN);
    typed_over(&mut n, "word ", "answer ");
    assert_eq!(students_see(&n), "<p>Question</p><p>a ______b</p>");
    // the whole sentence replaced: that is a new sentence
    let mut n = nb("<p>The <span data-teacher=\"only\">cat</span> sat.</p>");
    typed_over(&mut n, "The cat sat.", "Hello");
    assert_eq!(students_see(&n), "<p>Hello</p>");
}

#[test]
fn a_hidden_line_joined_to_a_visible_one_stays_hidden() {
    let mut n = nb(HIDDEN);
    let a = n.doc.text.find("secret").unwrap();
    n.doc.erase(a - 1, a); // Backspace at its start
    assert_eq!(n.doc.text, "Questionsecret\na word b");
    assert_eq!(students_see(&n), "<p>Question______</p><p>a ______ b</p>");
    let mut n = nb(r#"<p>Q</p><p class="answer" data-placeholder="Your answer">42</p>"#);
    n.doc.erase(1, 2);
    assert_eq!(students_see(&n), "<p>Q______</p>");
}

#[test]
fn cut_and_pasted_answers_stay_hidden() {
    let through_the_clipboard = |n: &Notebook, a, b| Document::from_html(&nb_native::mathml::clean_paste(&n.doc.slice(a, b).to_html()));
    // everything, into an empty document
    let n = nb(HIDDEN);
    let all = through_the_clipboard(&n, 0, n.doc.char_count());
    let mut new = nb("<p></p>");
    new.doc.splice(0, &all);
    assert_eq!(students_see(&new), "<p>Question</p><p>a ______ b</p>");
    // the hidden line's words into the middle, and to the end, of a visible line
    let a = n.doc.text.find("secret").unwrap();
    let words = through_the_clipboard(&n, a, a + 6);
    for (at, seen) in [(3, "<p>one______ two</p>"), (7, "<p>one two______</p>")] {
        let mut new = nb("<p>one two</p>");
        new.doc.splice(at, &words);
        assert_eq!(students_see(&new), seen);
    }
    // onto an empty line: a hidden line again
    let mut new = nb("<p>one</p><p><br></p>");
    let end = new.doc.char_count();
    let end = new.doc.line_range(new.doc.line_of(end)).0;
    new.doc.splice(end, &words);
    assert!(!students_see(&new).contains("secret"));
    // into a table's cell
    let mut cell = through_the_clipboard(&n, 0, n.doc.char_count());
    cell.make_one_line();
    let mut new = nb("<p>x</p>");
    new.doc.splice(1, &cell);
    assert!(!students_see(&new).contains("secret") && !students_see(&new).contains("word"), "{}", students_see(&new));
    // visible lines into the middle of a hidden one: its end is still hidden
    let mut new = nb(r#"<p data-teacher="only">secret answer</p>"#);
    new.doc.splice(6, &Document::from_html("<p>one</p><p>two</p>"));
    assert!(!students_see(&new).contains("answer"), "{}", students_see(&new));
    // an answer box is one again
    let n = nb(r#"<p class="answer" data-placeholder="Your answer">42</p><p>x</p>"#);
    assert_eq!(through_the_clipboard(&n, 0, 4).to_html(), n.doc.to_html());
}

#[test]
fn a_replaced_word_stays_hidden_and_bold() {
    let mut n = nb(r#"<p>a <span data-teacher="only">cat</span> <strong>cat</strong> b</p>"#);
    n.doc.replace(6, 9, "dog");
    n.doc.replace(2, 5, "dog");
    assert_eq!(n.doc.to_html(), r#"<p>a <span data-teacher="only">dog</span> <strong>dog</strong> b</p>"#);
}

#[test]
fn control_f9_is_about_the_words_that_are_selected() {
    let mut n = nb("<p>alpha beta gamma</p>");
    hide_words(&mut n.doc, 0, 6);
    let said = hide_words(&mut n.doc, 6, 11); // the next word
    assert!(said.starts_with("Hidden from students: beta."), "{said}");
    assert_eq!(students_see(&n), "<p>______gamma</p>");
    // hidden words selected, or the caret in them: shown again
    assert!(hide_words(&mut n.doc, 7, 10).starts_with("These words are shown"));
    assert!(hide_words(&mut n.doc, 2, 2).starts_with("These words are shown"));
    assert_eq!(students_see(&n), "<p>alpha beta gamma</p>");
    // a selection that is hidden in part: all of it
    hide_words(&mut n.doc, 0, 5);
    assert!(hide_words(&mut n.doc, 0, 10).starts_with("Hidden from students: alpha beta."));
    assert_eq!(students_see(&n), "<p>______ gamma</p>");
}
