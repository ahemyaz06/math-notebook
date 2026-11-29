//! F9: the same verdict and the same words as 0.8.2.2's linecheck.js, line pair by line pair.
//! linecheck_expected.json was made by running reference/notebook/web/linecheck.js with Node on
//! these 30 pairs (expressions, = lines, equations, lists of answers, plus-or-minus, f'(x),
//! inequalities, integrals, limits, d/dx, letters a and b, lines naming different functions).

use nb_native::equation::plain_to_latex;
use nb_native::linecheck::{Source, check_line};

fn src(p: &str) -> Source {
    Source { plain: p.to_string(), latex: plain_to_latex(p).ok() }
}

#[test]
fn same_verdicts_and_words_as_the_old_app() {
    let cases: Vec<(Vec<String>, Option<String>, String, String, String)> = serde_json::from_str(include_str!("linecheck_expected.json")).unwrap();
    let mut wrong = Vec::new();
    for (ctx, prev, cur, verdict, message) in &cases {
        let context: Vec<Source> = ctx.iter().map(|c| src(c)).collect();
        let p = prev.as_deref().map(src);
        let r = check_line(&src(cur), p.as_ref(), &context);
        if r.verdict != verdict || &r.message != message {
            wrong.push(format!("{prev:?} -> {cur}\n  old: {verdict} | {message}\n  new: {} | {}", r.verdict, r.message));
        }
    }
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}
