//! Word equations: the OMML for each equation must be the same as 0.8.2.2's mathml.js makes.
//! omml_expected.json was made by running reference/notebook/web/mathml.js (latexToOmml) with
//! Node on the equations of the author's notebook and six more (integral, limit, cube root, sin
//! squared, sum, absolute value), as display and as inline equations.

#[test]
fn same_word_equations_as_the_old_app() {
    let cases: Vec<(String, String, String)> = serde_json::from_str(include_str!("omml_expected.json")).unwrap();
    let mut wrong = Vec::new();
    for (latex, display, inline) in &cases {
        let d = nb_native::omml::latex_to_omml(latex, true).unwrap();
        let i = nb_native::omml::latex_to_omml(latex, false).unwrap();
        if &d != display {
            wrong.push(format!("DISPLAY {latex}\n  old: {display}\n  new: {d}"));
        }
        if &i != inline {
            wrong.push(format!("INLINE {latex}\n  old: {inline}\n  new: {i}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), cases.len() * 2, wrong.join("\n"));
}
