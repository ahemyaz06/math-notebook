//! Teacher mode: lines and words hidden from students,
//! answer boxes, graphs for students, and the student copy, which is the teacher's document
//! with the hidden parts taken out, so nothing hidden is in the student's file at all.

use crate::doc::{AtomKind, Block, Document, Mark, hidden_mark, hides};
use crate::equation::latex_to_plain;
use crate::graph::{Function, GraphRecord, Kind, describe_hiding, hidden_kinds, landmarks, say};
#[cfg(test)]
use crate::graph;
use crate::notebook::Notebook;
use serde_json::{Value, json};

pub const BLANK: &str = "______";

/// Ctrl+Shift+F9: lines a..=b hidden from students, or shown again when all were hidden.
pub fn hide_lines(doc: &mut Document, a: usize, b: usize) -> String {
    let all = (a..=b).all(|l| doc.blocks[l].attr("data-teacher").is_some());
    for l in a..=b {
        let blk = &mut doc.blocks[l];
        blk.attrs.retain(|(k, _)| k != "data-teacher");
        if !all {
            blk.attrs.push(("data-teacher".into(), "only".into()));
        }
    }
    doc.revision += 1;
    let (what, left_out) = if a == b { ("This line".to_string(), "it is") } else { (format!("{} lines", b - a + 1), "they are") };
    if all { format!("{what} shown to students again.") } else { format!("{what} hidden from students: {left_out} left out of the student copy.") }
}

/// Ctrl+F9: the selected words hidden (students see a blank), or shown again when the caret is
/// in hidden words.
pub fn hide_words(doc: &mut Document, a: usize, b: usize) -> String {
    // (with a selection: the hidden words it lies in, and not the ones it begins beside)
    let inside = |m: &Mark| hides(m) && m.start < m.end && m.start <= a && b <= m.end;
    if doc.marks.iter().any(inside) {
        doc.marks.retain(|m| !inside(m));
        doc.revision += 1;
        return "These words are shown to students again.".into();
    }
    if a == b {
        return "Select the words or the equation to hide first, for example the answer in a sentence.".into();
    }
    if doc.line_of(a) != doc.line_of(b.saturating_sub(1).max(a)) {
        return "Select words within one line; to hide whole lines, use Hide this line from students.".into();
    }
    if doc.text.chars().skip(a).take(b - a).any(|c| c == '\t') {
        return "Select words within one cell; to hide the whole row, use Hide this line from students.".into();
    }
    // a selection that cuts an equation takes all of it
    let (mut a, mut b) = (a, b);
    for x in &doc.atoms {
        if x.start < a && a < x.end() {
            a = x.start;
        }
        if x.start < b && b < x.end() {
            b = x.end();
        }
    }
    // hidden in part before: one hidden part now
    doc.marks.retain(|m| !(hides(m) && a <= m.start && m.end <= b));
    doc.marks.push(hidden_mark(a, b));
    doc.revision += 1;
    let mut words = String::new();
    let chars: Vec<char> = doc.text.chars().collect();
    let mut p = a;
    while p < b {
        if let Some(x) = doc.atoms.iter().find(|x| x.start == p) {
            if let AtomKind::Equation { latex, .. } = &x.kind {
                words.push_str(&latex_to_plain(latex));
            }
            p = x.end();
        } else {
            words.push(chars[p]);
            p += 1;
        }
    }
    format!("Hidden from students: {}. In the student copy they see a blank, {BLANK}.", words.trim())
}

/// An answer box after line `line` (in a table, after the table); returns the new line's number.
pub fn answer_box(doc: &mut Document, line: usize) -> usize {
    let line = doc.end_of_table(line);
    let (_, le) = doc.line_range(line);
    doc.insert(le, "\n");
    doc.blocks[line + 1] = Block { tag: "p".into(), attrs: vec![("class".into(), "answer".into()), ("data-placeholder".into(), "Your answer".into())], lists: vec![], row: None };
    line + 1
}

fn graph_formula_key(latex: &str) -> String {
    let plain = latex_to_plain(latex).replace(' ', "");
    let sides: Vec<&str> = plain.split('=').collect();
    let is_name = |s: &str| s != "x" && crate::re(r"^[A-Za-z](?:_\(?[A-Za-z0-9]+\)?)?'*(?:\([A-Za-z]\))?$").is_match(s);
    if sides.len() == 2 {
        if is_name(sides[0]) {
            return sides[1].into();
        }
        if is_name(sides[1]) {
            return sides[0].into();
        }
    }
    plain
}

/// Points along a curve, with null where it breaks.
fn sample_curve(f: &Function, x0: f64, x1: f64) -> Vec<Value> {
    let round = |v: f64| {
        if v == 0.0 {
            return 0.0;
        }
        let mag = v.abs().log10().floor() as i32;
        let k = 10f64.powi(6 - mag);
        (v * k).round() / k
    };
    let mut out: Vec<Value> = Vec::new();
    let mut prev: Option<(f64, f64)> = None;
    for i in 0..=600 {
        let x = round(x0 + (x1 - x0) * i as f64 / 600.0);
        let y = f.y(x);
        if !y.is_finite() {
            if out.last().is_some_and(|v| !v.is_null()) {
                out.push(Value::Null);
            }
            prev = None;
            continue;
        }
        if let Some((px, py)) = prev {
            let ym = f.y((px + x) / 2.0);
            let jump = !ym.is_finite() || (ym - (py + y) / 2.0).abs() > (py - y).abs() + 1e-6 * (1.0 + y.abs()) * 1e3;
            if jump && out.last().is_some_and(|v| !v.is_null()) {
                out.push(Value::Null);
            }
        }
        out.push(json!([x, round(y)]));
        prev = Some((x, y));
    }
    out
}

/// The student version of a graph, with the teacher's locks (locks.rs)
/// as its "locks" list. A graph that already has locks (one of a student copy) keeps them.
pub fn student_graph(g: &Value) -> Value {
    let teacher_locks = crate::locks::Locks::from_value(g.pointer("/student/locks"));
    let own = crate::locks::Locks::from_value(g.get("locks"));
    let mut out = student_graph_unlocked(g);
    let all = teacher_locks.union(own);
    if !all.is_empty()
        && let Some(o) = out.as_object_mut()
    {
        o.insert("locks".into(), all.to_value());
    }
    out
}

fn student_graph_unlocked(g: &Value) -> Value {
    let rec: GraphRecord = match serde_json::from_value(g.clone()) {
        Ok(r) => r,
        Err(_) => return g.clone(),
    };
    let opts = g.get("student").cloned().unwrap_or(Value::Null);
    let hide_formula = opts.get("hideFormula").and_then(Value::as_bool).unwrap_or(false);
    let hide: Vec<String> = opts.get("hide").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let mut out = g.clone();
    if !hide_formula && hide.is_empty() {
        if let Some(o) = out.as_object_mut() {
            o.remove("student");
        }
        return out;
    }
    // Read from a page, with no formula: its record stays (the curves' points, "units"), less the
    // points of interest kept back and the words that tell them. Graph mode leaves them out too.
    if rec.functions.is_empty() && !rec.rest.contains_key("drawing") && !rec.rest.contains_key("drawings") {
        return page_graph(g, &rec, &hide);
    }
    let fs: Vec<Function> = rec.functions.iter().filter_map(|f| Function::from_saved(&f.latex).ok()).collect();
    let span = rec.span.clone();
    let n = fs.len();
    let names: Vec<String> = opts.get("names").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let words: Vec<String> = fs
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut h = hide.clone();
            if opts.get("drawn").and_then(Value::as_bool) == Some(true) {
                h.push("beyond".into()); // a drawing shows only what is drawn
            }
            let parts = describe_hiding(f, span.x[0], span.x[1], &h);
            let name = if hide_formula {
                names.get(i).cloned().unwrap_or_else(|| if n > 1 { format!("Function {}", i + 1) } else { "The function".into() })
            } else {
                f.label.clone()
            };
            if parts.is_empty() { name } else { format!("{name}: {}", parts.join("; ")) }
        })
        .collect();
    let shown = format!("Shown for x from {} to {} and y from {} to {}.", say(span.x[0]), say(span.x[1]), say(span.y[0]), say(span.y[1]));
    let task = if hide_formula {
        format!(" {}", opts.get("note").and_then(Value::as_str).unwrap_or("Its formula is for you to find."))
    } else {
        String::new()
    };
    let uniq = hidden_names(&hide);
    let mut o = serde_json::Map::new();
    o.insert("summary".into(), json!(format!("{}. {shown}{task}", words.join(". "))));
    o.insert("span".into(), json!({"x": span.x, "y": span.y}));
    o.insert("hidden".into(), json!(uniq));
    // drawn by hand: only points, so students get them as they are
    for k in ["drawing", "drawings"] {
        if let Some(v) = g.get(k) {
            o.insert(k.into(), v.clone());
        }
    }
    let points: Vec<Value> = if hide.iter().any(|h| h == "holes") { vec![] } else { rec.points.clone() };
    o.insert("points".into(), json!(points.clone()));
    let mut curves: Vec<Value> = g.get("curves").and_then(Value::as_array).cloned().unwrap_or_default();
    if !hide_formula {
        o.insert("curves".into(), json!(curves));
        o.insert("functions".into(), serde_json::to_value(&rec.functions).unwrap());
        return Value::Object(o);
    }
    // (no link to a formula that is not there: graph mode gives a dot with one to that formula)
    let mut points: Vec<Value> = points
        .into_iter()
        .map(|mut p| {
            if let Some(m) = p.as_object_mut() {
                m.remove("function");
            }
            p
        })
        .collect();
    let hk = hidden_kinds(&hide);
    for (i, f) in fs.iter().enumerate() {
        let marks: Vec<_> = landmarks(f, span.x[0], span.x[1]).into_iter().filter(|l| !hk.contains(&l.kind)).collect();
        let label = names.get(i).cloned().unwrap_or_else(|| if n > 1 { format!("function {}", i + 1) } else { "the function".into() });
        curves.push(json!({
            "kind": "curve", "label": label, "color": "",
            "samples": sample_curve(f, span.x[0], span.x[1]),
            "turning_points": marks.iter().filter(|l| matches!(l.kind, Kind::Peak | Kind::Valley)).map(|l| json!({"kind": if l.kind == Kind::Peak {"peak"} else {"valley"}, "at": [l.x, l.y]})).collect::<Vec<_>>(),
            "crosses_x_axis_at": marks.iter().filter(|l| l.kind == Kind::Crosses).map(|l| l.x).collect::<Vec<_>>(),
            "touches_x_axis_at": marks.iter().filter(|l| l.kind == Kind::Touches).map(|l| l.x).collect::<Vec<_>>(),
            "crosses_y_axis_at": if hide.iter().any(|h| h == "yIntercept") { Value::Null } else { marks.iter().find(|l| l.kind == Kind::YAxis).map(|l| json!(l.y)).unwrap_or(Value::Null) },
            "asymptotes": marks.iter().filter(|l| l.kind == Kind::Asymptote).map(|l| l.x).collect::<Vec<_>>(),
            // sharp corners, and where the curve starts or ends
            "shapes": marks.iter().filter(|l| matches!(l.kind, Kind::Corner | Kind::End)).map(|l| json!({"kind": if l.kind == Kind::Corner {"corner"} else {"endpoint"}, "at": [l.x, l.y], "label": crate::graph_mode::landmark_words(l)})).collect::<Vec<_>>(),
        }));
        // a hole of the formula itself, (x^2 - 4)/(x - 2) at 2: an open dot students hear
        for l in marks.iter().filter(|l| l.kind == Kind::Hole) {
            if !points.iter().any(|p| p["coordinate"][0].as_f64().is_some_and(|x| (x - l.x).abs() < 1e-6)) {
                points.push(json!({"kind": "open dot", "coordinate": [l.x, l.y], "label": crate::graph_mode::landmark_words(l)}));
            }
        }
    }
    o.insert("points".into(), json!(points));
    o.insert("curves".into(), json!(curves));
    Value::Object(o)
}

/// The names the file's "hidden" list gives the points each choice keeps back.
fn hidden_names(hide: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for h in hide {
        let names: &[&str] = match h.as_str() {
            "zeros" => &["x-axis", "origin"],
            "yIntercept" => &["y-axis", "origin"],
            "extrema" => &["maximum", "minimum"],
            "holes" => &["open-point", "solid-point", "jump"],
            "asymptotes" => &["asymptote"],
            "corners" => &["corner", "endpoint"],
            _ => &[],
        };
        for n in names {
            if !out.contains(n) {
                out.push(n);
            }
        }
    }
    out
}

/// The student version of a graph read from a page, with some kinds of points kept back.
fn page_graph(g: &Value, rec: &GraphRecord, hide: &[String]) -> Value {
    let mut out = g.clone();
    let Some(o) = out.as_object_mut() else { return out };
    for k in ["student", "read"] {
        o.remove(k);
    }
    o.insert("hidden".into(), json!(hidden_names(hide)));
    let has = |k: &str| hide.iter().any(|h| h == k);
    if has("holes") {
        o.insert("points".into(), json!([]));
    }
    // The line that shows an asymptote goes with it (a graph of such lines alone keeps them: there
    // they are the functions).
    if has("asymptotes")
        && let Some(curves) = o.get_mut("curves").and_then(Value::as_array_mut)
        && !curves.iter().all(|c| nb_maths::graph::is_guide_line(c, &rec.span))
    {
        curves.retain(|c| !nb_maths::graph::is_guide_line(c, &rec.span));
    }
    let mut n = 0;
    for c in o.get_mut("curves").and_then(Value::as_array_mut).into_iter().flatten() {
        n += 1;
        let Some(c) = c.as_object_mut() else { continue };
        for (key, fields) in
            [("zeros", &["crosses_x_axis_at", "touches_x_axis_at"][..]), ("yIntercept", &["crosses_y_axis_at"]), ("extrema", &["turning_points"]), ("asymptotes", &["asymptotes"]), ("corners", &["shapes"])]
        {
            if has(key) {
                for f in fields {
                    c.remove(*f);
                }
            }
        }
    }
    let curves = if n == 1 { "A curve".to_string() } else { format!("{n} curves") };
    let shown = if rec.rest.get("units").and_then(Value::as_str) == Some("shape") {
        String::new()
    } else {
        format!(" Shown for x from {} to {} and y from {} to {}.", say(rec.span.x[0]), say(rec.span.x[1]), say(rec.span.y[0]), say(rec.span.y[1]))
    };
    // What the PDF reader left out is told with its places, and those can be what is kept back (an
    // asymptote is a dashed line): the student learns only that something is missing.
    let missing = match o.remove("left_out").as_ref().and_then(Value::as_array).map_or(0, Vec::len) {
        0 => String::new(),
        1 => " 1 part of it was not read from the PDF.".into(),
        n => format!(" {n} parts of it were not read from the PDF."),
    };
    o.insert("summary".into(), json!(format!("{curves} from the page.{shown} Some of its points are for you to find.{missing}")));
    out
}

/// The end of the comment that follows position `at` with only spaces between, if there is one.
fn comment_after(doc: &Document, at: usize) -> Option<usize> {
    doc.marks
        .iter()
        .filter(|m| m.start >= at && m.start < m.end && m.attrs.iter().any(|(k, v)| k == "class" && v.split(' ').any(|c| c == "comment")))
        .filter(|m| doc.text.chars().skip(at).take(m.start - at).all(|c| c == ' ' || c == '\u{a0}'))
        .map(|m| m.end)
        .max()
}

/// Replace chars a..b of the document with text (no equation or mark kept inside).
fn replace_range(doc: &mut Document, a: usize, b: usize, text: &str) {
    doc.atoms.retain(|x| !(x.start >= a && x.end() <= b));
    doc.marks.retain(|m| !(m.start >= a && m.end <= b && m.start < m.end));
    doc.delete(a, b);
    doc.insert(a, text);
}

/// The student copy: teacher-only lines out, hidden words blanked, answer boxes emptied,
/// review notes dropped, graphs replaced by their student versions.
pub fn student_copy(nb: &Notebook) -> Notebook {
    let mut copy = nb.clone();
    copy.teacher = false;
    let doc = &mut copy.doc;
    // hidden words -> blanks. Parts that overlap or touch (one hidden inside another) are one
    // blank: done one by one, the first blank would move the text under the second. From the
    // end, so positions stay right.
    let is_hidden = |m: &Mark| m.attrs.iter().any(|(k, _)| k == "data-teacher");
    let mut parts: Vec<(usize, usize)> = doc.marks.iter().filter(|m| is_hidden(m) && m.start < m.end).map(|m| (m.start, m.end)).collect();
    doc.marks.retain(|m| !is_hidden(m));
    parts.sort();
    let mut blanks: Vec<(usize, usize)> = Vec::new();
    for (a, b) in parts {
        match blanks.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => blanks.push((a, b)),
        }
    }
    for (a, b) in blanks.into_iter().rev() {
        replace_range(doc, a, b, BLANK);
    }
    // teacher-only lines out (from the last)
    for line in (0..doc.blocks.len()).rev() {
        if doc.blocks[line].attr("data-teacher").is_some() {
            let (s, e) = doc.line_range(line);
            if doc.blocks.len() == 1 {
                doc.delete(s, e);
                doc.blocks[0] = Block::paragraph();
            } else if line + 1 < doc.blocks.len() {
                doc.atoms.retain(|x| !(x.start >= s && x.end() <= e));
                doc.delete(s, e + 1);
                // the line below moved up into this place: keep its own kind
            } else {
                doc.atoms.retain(|x| !(x.start >= s && x.end() <= e));
                doc.delete(s - 1, e);
            }
        }
    }
    // answer boxes emptied, review notes dropped
    for line in (0..doc.blocks.len()).rev() {
        if doc.blocks[line].has_class("answer") {
            let (s, e) = doc.line_range(line);
            doc.atoms.retain(|x| !(x.start >= s && x.end() <= e));
            doc.delete(s, e);
        }
        let b = &mut doc.blocks[line];
        b.attrs.retain(|(k, _)| k != "data-warning");
        b.remove_class("warned");
    }
    // graphs: the student version under a new id; a hidden formula's own equation is blanked
    let mut graphs = Vec::new();
    for line in 0..doc.blocks.len() {
        let Some(id) = doc.blocks[line].attr("data-graph-id").map(String::from) else { continue };
        let Some((_, g)) = nb.graphs.iter().find(|(k, _)| *k == id) else { continue };
        let hide_formula = g.pointer("/student/hideFormula").and_then(Value::as_bool).unwrap_or(false);
        if hide_formula {
            let formulas: Vec<String> = g.get("functions").and_then(Value::as_array).map(|a| a.iter().filter_map(|f| f.get("latex").and_then(Value::as_str)).map(graph_formula_key).collect()).unwrap_or_default();
            let mut eqs: Vec<(usize, usize)> = doc
                .atoms
                .iter()
                .filter(|x| matches!(&x.kind, AtomKind::Equation { latex, .. } if formulas.contains(&graph_formula_key(latex))))
                .map(|x| (x.start, x.end()))
                .collect();
            eqs.sort_by_key(|e| std::cmp::Reverse(e.0));
            for (a, b) in eqs {
                // its comment goes too ("# the parabola" may be the answer)
                let b = comment_after(doc, b).unwrap_or(b);
                replace_range(doc, a, b, BLANK);
            }
        }
        let new_id = format!("s{}{}", graphs.len(), &nb_core::recovery::uuid()[..6]);
        let student = student_graph(g);
        let summary = student.get("summary").and_then(Value::as_str).unwrap_or("").to_string();
        let blk = &mut doc.blocks[line];
        for (k, v) in blk.attrs.iter_mut() {
            if k == "data-graph-id" {
                *v = new_id.clone();
            }
        }
        blk.attrs.retain(|(k, _)| k != "data-student-note" && k != "data-short");
        // (the picture would show what is hidden; locks alone keep it)
        if hide_formula || g.pointer("/student/hide").and_then(Value::as_array).is_some_and(|h| !h.is_empty()) {
            blk.attrs.retain(|(k, _)| k != "data-picture");
        }
        let (s, e) = doc.line_range(line);
        replace_range(doc, s, e, "");
        let text = crate::doc::graph_line_text("Graph", &summary);
        let n = text.chars().count();
        doc.insert(s, &text);
        doc.atoms.push(crate::doc::Atom { start: s, len: n, kind: AtomKind::Locked });
        doc.atoms.sort_by_key(|x| x.start);
        graphs.push((new_id, student));
    }
    // Locks: every graph of a locked copy carries its list (an empty one too), so the file seals
    // them all and a graph the student makes in the copy is told apart; that graph gets every
    // lock the copy uses except drawing (it is the student's own graph to draw on).
    let union = graphs.iter().fold(nb.copy_locks.unwrap_or_default(), |s, (_, v)| s.union(crate::locks::Locks::from_value(v.get("locks"))));
    if !union.is_empty() || nb.copy_locks.is_some() {
        for (_, v) in graphs.iter_mut() {
            if v.get("locks").is_none()
                && let Some(o) = v.as_object_mut()
            {
                o.insert("locks".into(), json!([]));
            }
        }
        copy.copy_locks = Some(union.without(crate::locks::Lock::Change));
    }
    copy.graphs = graphs;
    // Pictures: only those a line of the copy still has. (One left in would put a hidden line's
    // picture, or the picture of a graph with its formula hidden, in the student's file.)
    let used: Vec<String> = copy.doc.blocks.iter().filter_map(|b| b.attr("data-picture").map(String::from)).collect();
    if let Some(all) = copy.pictures.as_mut().and_then(Value::as_object_mut) {
        all.retain(|name, _| used.contains(name));
    }
    if copy.pictures.as_ref().and_then(Value::as_object).is_some_and(|all| all.is_empty()) {
        copy.pictures = None;
    }
    copy.name = format!("{} (student copy)", nb.name);
    copy.extra.insert("studentCopy".into(), json!(true));
    copy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nb(html: &str) -> Notebook {
        let mut n = Notebook::new();
        n.name = "Quiz".into();
        n.teacher = true;
        n.doc = Document::from_html(html);
        n
    }

    #[test]
    fn hidden_lines_and_words_are_not_in_the_student_copy() {
        let mut n = nb("<p>Question 1</p><p>The answer is 42.</p><p>Question 2</p>");
        assert_eq!(hide_lines(&mut n.doc, 1, 1), "This line hidden from students: it is left out of the student copy.");
        assert_eq!(n.doc.to_html(), r#"<p>Question 1</p><p data-teacher="only">The answer is 42.</p><p>Question 2</p>"#);
        // "2" in "Question 2" hidden as words
        let at = n.doc.text.rfind('2').unwrap();
        let at = n.doc.text[..at].chars().count();
        assert_eq!(hide_words(&mut n.doc, at, at + 1), "Hidden from students: 2. In the student copy they see a blank, ______.");
        let s = student_copy(&n);
        assert_eq!(s.doc.to_html(), "<p>Question 1</p><p>Question ______</p>");
        assert_eq!(s.name, "Quiz (student copy)");
        assert!(!s.teacher && s.to_json().contains("\"studentCopy\":true"));
        // the teacher's own document is unchanged
        assert!(n.doc.to_html().contains("The answer is 42."));
        // hide again: shown again
        assert_eq!(hide_lines(&mut n.doc, 1, 1), "This line shown to students again.");
        assert_eq!(hide_words(&mut n.doc, at, at), "These words are shown to students again.");
    }

    #[test]
    fn answer_boxes_come_out_empty_and_equations_can_be_hidden() {
        let mut n = nb(r#"<p>Solve <span class="eq" contenteditable="false" data-latex="x^{2} = 4"></span></p>"#);
        let line = answer_box(&mut n.doc, 0);
        let (s, _) = n.doc.line_range(line);
        n.doc.insert(s, "x = 2 or -2");
        assert_eq!(n.doc.to_html(), r#"<p>Solve <span class="eq" contenteditable="false" data-latex="x^{2} = 4"></span></p><p class="answer" data-placeholder="Your answer">x = 2 or -2</p>"#);
        let copy = student_copy(&n);
        assert_eq!(copy.doc.to_html(), r#"<p>Solve <span class="eq" contenteditable="false" data-latex="x^{2} = 4"></span></p><p class="answer" data-placeholder="Your answer"><br></p>"#);
        // hiding the equation itself (selection cutting into it takes all of it)
        assert!(hide_words(&mut n.doc, 6, 8).starts_with("Hidden from students: x^2 = 4."));
        assert_eq!(student_copy(&n).doc.to_html(), r#"<p>Solve ______</p><p class="answer" data-placeholder="Your answer"><br></p>"#);
    }

    #[test]
    fn a_graph_for_students_without_its_formula() {
        let mut n = nb(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="f(x) = x^{2} - 4" data-display="true"></span></p><p class="graph-line" data-graph-id="g1">Graph: y = x^2 - 4: ...</p>"#);
        let mut g = serde_json::to_value(graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap()).unwrap();
        g["student"] = json!({"hideFormula": true, "hide": ["extrema"]});
        n.graphs.push(("g1".into(), g));
        let s = student_copy(&n);
        let html = s.doc.to_html();
        assert!(html.starts_with(r#"<p class="eq-line">______</p>"#), "the formula f(x) = x^2 - 4 is a blank too: {html}");
        let (_, sg) = &s.graphs[0];
        assert!(sg.get("functions").is_none(), "no formula in the student's file");
        let summary = sg["summary"].as_str().unwrap();
        assert!(summary.starts_with("The function: crosses the x-axis at x = minus 2; crosses the y-axis at y = minus 4; crosses the x-axis at x = 2. Shown for x from minus 5 to 5"), "{summary}");
        assert!(summary.ends_with("Its formula is for you to find.") && !summary.contains("valley"), "{summary}");
        assert!(sg["curves"][0]["samples"].as_array().unwrap().len() > 500);
        assert!(sg["curves"][0]["turning_points"].as_array().unwrap().is_empty(), "the valley is hidden");
        assert!(html.contains("Graph: Description: The function: crosses the x-axis"));
    }

    #[test]
    fn a_student_explores_the_graph_without_its_formula() {
        use crate::graph_mode::{GKey, GraphMode, Out};
        let mut g = serde_json::to_value(graph::make_graph(&["y = x^{2} - 4".into()], 0).unwrap()).unwrap();
        g["student"] = json!({"hideFormula": true, "hide": ["extrema"]});
        let rec: GraphRecord = serde_json::from_value(student_graph(&g)).unwrap();
        let mut engine = crate::sound::Engine::new();
        let (mut m, words) = GraphMode::open("g1", &rec, 0.5, &mut engine).unwrap();
        assert!(words.starts_with("Graph mode. the function. x 0, y minus 4."), "{words}");
        let said = |o: Vec<Out>| o.into_iter().filter_map(|x| if let Out::Say(s) = x { Some(s) } else { None }).collect::<Vec<_>>().join(" | ");
        // its points, with the heights of x^2 - 4 (worked by hand: at 1 it is -3)
        assert!((m.functions[0].y(1.0) + 3.0).abs() < 0.01, "{}", m.functions[0].y(1.0));
        assert_eq!(said(m.key(GKey::Period, &mut engine)), "crosses the x-axis at 2");
        assert_eq!(said(m.key(GKey::Comma, &mut engine)), "crosses the y-axis at minus 4");
        assert_eq!(said(m.key(GKey::Comma, &mut engine)), "crosses the x-axis at minus 2");
        assert_eq!(said(m.key(GKey::Comma, &mut engine)), "No more points of interest to the left.", "the valley is hidden");
        // I: the words the student copy came with
        assert_eq!(said(m.key(GKey::I, &mut engine)), rec.summary);
    }
}
