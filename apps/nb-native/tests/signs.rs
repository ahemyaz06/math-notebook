//! The signs of discrete maths in the notebook itself: typed in the equation box or on a line,
//! edited, turned to text and back. No window opens.
//!
//! Run with MATH_NOTEBOOK_TEST=1 (silent).

use eframe::egui;
use egui::accesskit::{Node, NodeId, Role, TreeUpdate};
use nb_native::app::NotebookApp;
use nb_native::menus::Cmd;
use nb_native::notebook::Notebook;
use std::collections::HashMap;

fn frames(app: &mut NotebookApp, ctx: &egui::Context, n: usize, events: Vec<egui::Event>) -> HashMap<NodeId, Node> {
    let mut nodes = HashMap::new();
    let mut events = Some(events);
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 760.0))),
            events: events.take().unwrap_or_default(),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.frame(ui));
        out.textures_delta.clear(); // no screen to draw on
        let update: TreeUpdate = out.platform_output.accesskit_update.expect("AccessKit is on");
        nodes.extend(update.nodes);
    }
    nodes
}
fn setup(html: &str) -> (NotebookApp, egui::Context) {
    unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
    unsafe { std::env::set_var("MATH_NOTEBOOK_DATA", std::env::temp_dir().join("nb-native-ui-tests")) };
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    nb_native::app::set_fonts(&ctx);
    let mut app = NotebookApp::new(None);
    let mut nb = Notebook::new();
    nb.doc = nb_native::doc::Document::from_html(html);
    app.nb = nb;
    frames(&mut app, &ctx, 2, vec![]);
    (app, ctx)
}
fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }
}
fn equation(latex: &str) -> String {
    let latex = latex.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="{latex}" data-display="true"></span></p>"#)
}
/// The LaTeX of every equation in the document.
fn equations(app: &NotebookApp) -> Vec<String> {
    app.nb.doc.equations().filter_map(|(_, a)| if let nb_native::doc::AtomKind::Equation { latex, .. } = &a.kind { Some(latex.clone()) } else { None }).collect()
}
/// What the box's edit field holds.
fn field(nodes: &HashMap<NodeId, Node>) -> String {
    let n = nodes.values().find(|n| n.role() == Role::TextInput).expect("the equation box has an edit field");
    n.value().unwrap_or_default().to_string()
}
fn all_right(wrong: Vec<String>) {
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Ctrl+E and Enter, with nothing changed, wrote p \land q again as the letters plandq.
#[test]
fn opening_an_equation_and_pressing_enter_leaves_it_alone() {
    let mut wrong = Vec::new();
    for latex in [
        r"p \land q", r"p \lor \lnot q", r"\forall x \in \mathbb{Z}, x^{2} \ge 0", r"A \cup B", r"A \not\subset B", r"3 \mid 12", r"\binom{n}{k}", r"17 \equiv 5 \pmod{12}",
        r"\left\{ x \in \mathbb{Z} \mid x > 0 \right\}", r"\lim_{x \to 0} \frac{1}{x} = \text{DNE}", r"y = \hat{x}", r"\mathbf{F} = m\mathbf{a}", r"-\frac{\pi}{2}", r"y = x^2 + 1", r"\bigcup_{i=1}^{n} A_i",
        r"\begin{matrix} 1 & 2 \\ 3 & 4 \end{matrix}", r"f^{(n)}(x)", r"\overrightarrow{AB}", r"a \in R",
    ] {
        let (mut app, ctx) = setup(&equation(latex));
        let start = app.nb.doc.to_html();
        app.run(Cmd::EditEquation, &ctx);
        frames(&mut app, &ctx, 2, vec![]);
        let nodes = frames(&mut app, &ctx, 1, vec![]);
        let shown = field(&nodes);
        frames(&mut app, &ctx, 1, vec![key(egui::Key::Enter)]);
        frames(&mut app, &ctx, 2, vec![]);
        if app.nb.doc.to_html() != start {
            wrong.push(format!("{latex}, shown as {shown}, became {:?}", equations(&app)));
        }
        // and nothing was done, so there is nothing to undo
        app.run(Cmd::Undo, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if app.nb.doc.to_html() != start {
            wrong.push(format!("{latex}: undo changed it"));
        }
    }
    all_right(wrong);
}

/// The box shows typed text when typing it again gives the equation, and its LaTeX when not.
#[test]
fn the_box_shows_what_can_be_edited_without_loss() {
    let mut wrong = Vec::new();
    for (latex, shown) in [
        (r"p \land q", "p and q"),
        (r"A \cup B = \emptyset", "A union B = emptyset"),
        (r"y = x^{2} + 1", "y = x^2 + 1"),
        (r"-\frac{\pi}{2}", "-pi/2"),
        (r"\lim_{x \to 2} x^{2} = 4.", "lim_(x -> 2) x^2 = 4."),
        (r"\textcolor{red}{x^{2}}", "x^2"),
        (r"y = \hat{x}", r"y = \hat{x}"),
        (r"f^{(n)}(x)", r"f^{(n)}(x)"),
        (r"y = \text{DNE}", r"y = \text{DNE}"),
    ] {
        let (mut app, ctx) = setup(&equation(latex));
        app.run(Cmd::EditEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        let got = field(&frames(&mut app, &ctx, 1, vec![]));
        if got != shown {
            wrong.push(format!("{latex} is shown as {got}, not {shown}"));
        }
        let said = app.status();
        if said.contains("LaTeX: plain text would lose") != shown.contains(['\\', '{']) {
            wrong.push(format!("{latex}: it said {said}"));
        }
    }
    all_right(wrong);
}

#[test]
fn an_equation_with_signs_is_typed_and_changed_in_the_box() {
    let (mut app, ctx) = setup("<p></p>");
    app.run(Cmd::InsertEquation, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 1, vec![egui::Event::Text("x in A union B iff x in A or x in B".into())]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::Enter)]);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(equations(&app), [r"x \in A \cup B \iff x \in A \lor x \in B"]);
    // a word added at its end
    app.run(Cmd::EditEquation, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::End), egui::Event::Text(" union C".into())]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::Enter)]);
    frames(&mut app, &ctx, 2, vec![]);
    assert_eq!(equations(&app), [r"x \in A \cup B \iff x \in A \lor x \in B \cup C"]);
    // copied down, unchanged
    app.run(Cmd::CopyEquationDown, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    frames(&mut app, &ctx, 1, vec![key(egui::Key::Enter)]);
    frames(&mut app, &ctx, 2, vec![]);
    let both = equations(&app);
    assert!(both.len() == 2 && both[0] == both[1], "{both:?}");
}

/// Ctrl+Shift+E: to text and back gives the very same equation, whatever is in it.
#[test]
fn an_equation_turned_to_text_and_back_is_the_same_one() {
    let mut wrong = Vec::new();
    for (latex, says) in [
        (r"p \land q", "Plain text."),
        (r"\forall x \in \mathbb{R}, x^{2} \ge 0", "Plain text."),
        (r"\left\{ x \mid x > 0 \right\}", "Plain text."),
        (r"-\frac{\pi}{2}", "Plain text."),
        (r"\lim_{x \to 2} x^{2} = 4.", "Plain text."),
        (r"y = \hat{x}", "LaTeX."),
        (r"\lim_{x \to 0} \frac{1}{x} = \text{DNE}", "LaTeX."),
        (r"\mathbf{F} = m\mathbf{a}", "LaTeX."),
    ] {
        let (mut app, ctx) = setup(&equation(latex));
        let start = app.nb.doc.to_html();
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if app.status() != says {
            wrong.push(format!("{latex}: said {}", app.status()));
        }
        if !equations(&app).is_empty() {
            wrong.push(format!("{latex}: still an equation"));
        }
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if app.status() != "Equation." || app.nb.doc.to_html() != start {
            wrong.push(format!("{latex} came back as {:?}: {}", equations(&app), app.status()));
        }
    }
    all_right(wrong);
}

#[test]
fn a_line_with_signs_becomes_an_equation() {
    let mut wrong = Vec::new();
    for (line, latex) in [
        ("p implies q or r", r"p \implies q \lor r"),
        ("not (p and q) iff not p or not q", r"\lnot (p \land q) \iff \lnot p \lor \lnot q"),
        ("forall n in integers, 2 divides n(n + 1)", r"\forall n \in \mathbb{Z}, 2 \mid n(n + 1)"),
        ("exists x in reals, x^2 = 2", r"\exists x \in \mathbb{R}, x^{2} = 2"),
        ("A intersect B subseteq A", r"A \cap B \subseteq A"),
        ("x notin emptyset", r"x \notin \emptyset"),
        ("17 equiv 5 (mod 12)", r"17 \equiv 5\pmod{12}"),
        ("there exists x, x^2 = 2", r"\exists x, x^{2} = 2"),
        ("n choose 2 = n(n - 1)/2", r"\binom{n}{2} = \frac{n(n - 1)}{2}"),
        ("therefore x = 2", r"\therefore x = 2"),
    ] {
        let (mut app, ctx) = setup(&format!("<p>{line}</p>"));
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if equations(&app) != [latex] {
            wrong.push(format!("{line}: {:?}, {}", equations(&app), app.status()));
        }
    }
    all_right(wrong);
}

/// No word of the table is refused as "a word, not maths".
#[test]
fn every_sign_can_be_typed_on_a_line() {
    use nb_native::signs::{BUILDERS, Kind, SIGNS};
    let mut wrong = Vec::new();
    let mut lines: Vec<(String, String)> = Vec::new();
    for s in SIGNS {
        for w in s.words {
            lines.push(match s.kind {
                Kind::Before => (format!("{w} p"), s.latex.into()),
                Kind::Quantifier => (format!("{w} x in A"), s.latex.into()),
                Kind::Alone => (format!("x in {w}"), s.latex.into()),
                Kind::Name => (format!("{w}(a, b)"), s.latex.into()),
                _ => (format!("A {w} B"), s.latex.into()),
            });
        }
    }
    for (w, latex) in BUILDERS {
        lines.push(if *w == "choose" { ("n choose k".into(), r"\binom".into()) } else { (format!("{w}({})", if *w == "binom" { "n, k" } else { "A" }), latex.to_string()) });
    }
    assert!(lines.len() > 50, "{}", lines.len());
    for (line, latex) in lines {
        let (mut app, ctx) = setup(&format!("<p>{}</p>", line.replace('<', "&lt;").replace('>', "&gt;")));
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if !equations(&app).first().is_some_and(|e| e.contains(&latex)) {
            wrong.push(format!("{line}: {:?}, {}", equations(&app), app.status()));
        }
    }
    all_right(wrong);
}

/// The worst the notebook can do is to make an equation out of a sentence.
#[test]
fn a_sentence_about_sets_or_logic_stays_a_sentence() {
    let mut wrong = Vec::new();
    for line in [
        "the set A subset B",
        "A is a subset of B",
        "x is in A",
        "union of A and B",
        "Let x = 2",
        "If p then q",
        "Then",
        "Let f(x) = x^2 - 1",
        "Section 2.1",
        "Expand (x + 1)^2",
        "Integrate x^2",
        "p implies q is false",
        "unions",
        "Subsets of A",
        "A graph is a set of vertices and edges",
        "We choose k of n",
        "the complement of A",
        "so x = 2 or x = 3",
        "for all students",
        "take the set minus one point",
        "Empty set",
        "an empty set has no members",
        "set A minus set B",
        "p or q but not both",
        "Integers",
        "Union",
        "children and parents",
        "p and children",
        "chips or fish",
    ] {
        let start = format!("<p>{line}</p>");
        let (mut app, ctx) = setup(&start);
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if app.nb.doc.to_html() != start {
            wrong.push(format!("{line} became {:?}", equations(&app)));
        }
        if !app.status().starts_with("Still plain text: ") {
            wrong.push(format!("{line}: said {}", app.status()));
        }
    }
    all_right(wrong);
}

/// The interval box writes the equation again from its typed form.
#[test]
fn an_interval_is_not_given_to_an_equation_that_typed_text_cannot_hold() {
    let start = equation(r"y = \hat{x}");
    let (mut app, ctx) = setup(&start);
    app.run(Cmd::Interval, &ctx);
    let nodes = frames(&mut app, &ctx, 2, vec![]);
    assert!(!nodes.values().any(|n| n.role() == Role::TextInput), "no box opens");
    assert!(app.status().contains("Ctrl+E"), "{}", app.status());
    assert_eq!(app.nb.doc.to_html(), start);
}

/// Names of maths typed without spaces are still maths.
#[test]
fn names_run_together_are_still_maths() {
    let mut wrong = Vec::new();
    for line in ["sinx + cosx", "y = sqrtx", "2pirh", "dy = 2x dx", "costheta", "sinxcosx", "x = thetainf", "y = arctanx", "2as + at + by = an"] {
        let (mut app, ctx) = setup(&format!("<p>{line}</p>"));
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if equations(&app).len() != 1 {
            wrong.push(format!("{line}: {}", app.status()));
        }
    }
    all_right(wrong);
}

/// The guide says so: LaTeX and typed text in one line become one real equation.
#[test]
fn typed_text_and_latex_can_be_mixed() {
    let mut wrong = Vec::new();
    for (typed, latex) in [
        (r"\frac{1}{2}x^2 + sqrt(x)", r"\frac{1}{2}x^{2} + \sqrt{x}"),
        (r"p and \lnot q", r"p \land \lnot q"),
        (r"x \in A union B", r"x \in A \cup B"),
        // LaTeX through and through stays as it was written
        (r"\frac{x^2}{2}", r"\frac{x^2}{2}"),
        (r"x = 2 \text{ or } x = 3", r"x = 2 \text{ or } x = 3"),
        (r"y = \hat{x} + \sqrt{2}", r"y = \hat{x} + \sqrt{2}"),
        (r"A \cup B", r"A \cup B"),
    ] {
        // on a line, and in the equation box
        let (mut app, ctx) = setup(&format!("<p>{typed}</p>"));
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        let line = equations(&app);
        let (mut app, ctx) = setup("<p></p>");
        app.run(Cmd::InsertEquation, &ctx);
        frames(&mut app, &ctx, 2, vec![]);
        frames(&mut app, &ctx, 1, vec![egui::Event::Text(typed.into())]);
        frames(&mut app, &ctx, 1, vec![key(egui::Key::Enter)]);
        frames(&mut app, &ctx, 2, vec![]);
        if line != [latex] || equations(&app) != [latex] {
            wrong.push(format!("{typed}: on a line {line:?}, in the box {:?}", equations(&app)));
        }
    }
    all_right(wrong);
}

/// A slope or an integral over an angle is maths too, not the word "dtheta".
#[test]
fn a_slope_over_an_angle_is_typed_on_a_line() {
    let mut wrong = Vec::new();
    for (line, latex) in [
        ("dy/dtheta = 2 cos theta", r"\frac{dy}{d\theta} = 2\cos \theta"),
        ("dr/dphi = 3", r"\frac{dr}{d\phi} = 3"),
        ("int sin theta dtheta", r"\int \sin \theta\,d\theta"),
        ("d/dtheta (theta^2) = 2theta", r"\frac{d}{d\theta}(\theta^{2}) = 2\theta"),
        ("dw/dh = 4", r"\frac{dw}{dh} = 4"),
        ("F = m * a * x", r"F = ma x"),
    ] {
        let (mut app, ctx) = setup(&format!("<p>{line}</p>"));
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if equations(&app) != [latex] {
            wrong.push(format!("{line}: {:?}, {}", equations(&app), app.status()));
        }
    }
    all_right(wrong);
}

/// Ctrl+T on a matrix gave "0 1 ; 1 0", which is no matrix any more.
#[test]
fn a_matrix_as_text_keeps_its_shape() {
    let mut wrong = Vec::new();
    for (latex, text, says) in [
        (r"\begin{bmatrix} 0 & 1 \\ 1 & 0 \end{bmatrix}", "[[0, 1], [1, 0]]", "Plain text."),
        (r"A^{2} = \begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}^{2}", "A^2 = ([[1, 2], [3, 4]])^2", "Plain text."),
        (r"\begin{array}{c|c} p & q \\ \hline T & T \end{array}", r"\begin{array}{c|c} p & q \\ \hline T & T \end{array}", "LaTeX, because plain text cannot hold this table."),
        // the rest as before, also when something small is lost
        (r"x^{2}", "x^2", "Plain text."),
        (r"y = \hat{x}", "y = hat x", "Plain text."),
    ] {
        let (mut app, ctx) = setup(&equation(latex));
        app.run(Cmd::ToPlainText, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        if app.nb.doc.text.trim() != text || app.status() != says {
            wrong.push(format!("{latex}: {:?}, said {}", app.nb.doc.text, app.status()));
        }
    }
    all_right(wrong);
}

/// A line of typed rows becomes a matrix, and a slip in it is named.
#[test]
fn typed_rows_become_a_matrix() {
    for (line, latex, says) in [
        ("A = [[1, 2], [3, 4]]", r"A = \begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}", "Equation."),
        ("[[1, 2], [3]]", "", "Still plain text: Row 1 of the matrix has 2 columns and row 2 has 1. Every row needs as many."),
    ] {
        let (mut app, ctx) = setup(&format!("<p>{line}</p>"));
        app.run(Cmd::ToEquation, &ctx);
        frames(&mut app, &ctx, 1, vec![]);
        assert_eq!((equations(&app).join(" "), app.status().to_string()), (latex.to_string(), says.to_string()), "{line}");
    }
}

fn typed_in_the_box(texts: &[&str]) -> (NotebookApp, egui::Context) {
    let (mut app, ctx) = setup("<p></p>");
    app.run(Cmd::InsertEquation, &ctx);
    frames(&mut app, &ctx, 2, vec![]);
    for text in texts {
        frames(&mut app, &ctx, 2, vec![egui::Event::Text(text.to_string())]);
        frames(&mut app, &ctx, 1, vec![key(egui::Key::Enter)]);
        let up = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() };
        frames(&mut app, &ctx, 2, vec![up]);
    }
    (app, ctx)
}

/// After a mistake the keyboard was in no field, and what was typed next went nowhere.
#[test]
fn after_a_mistake_the_box_goes_on_listening() {
    let (app, _) = typed_in_the_box(&["sqrt(", "x)"]);
    assert_eq!(equations(&app), [r"\sqrt{x}"], "{}", app.status());
}

/// As the guide says: "This also works in the equation box".
#[test]
fn a_comment_in_the_box_stays_beside_the_equation() {
    let (mut app, ctx) = typed_in_the_box(&["y = x^2 # the parabola"]);
    assert_eq!(equations(&app), ["y = x^{2}"], "{}", app.status());
    assert!(app.nb.doc.text.ends_with(" # the parabola"), "{:?}", app.nb.doc.text);
    app.run(Cmd::Undo, &ctx);
    assert!(app.nb.doc.text.is_empty() && equations(&app).is_empty(), "one step to undo");
}

#[test]
fn a_backslash_between_sets_is_their_difference() {
    let (app, _) = typed_in_the_box(&[r"A \ B"]);
    assert_eq!(equations(&app), [r"A \setminus B"], "{}", app.status());
}
