//! Word equations: the OMML for each equation must be the same as 0.8.2.2's mathml.js makes.
//! omml_expected.json was made by running reference/notebook/web/mathml.js (latexToOmml) with
//! Node on the equations of a real notebook and six more (integral, limit, cube root, sin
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

/// |x| as it is typed was two loose bars in Word, and in ln|sec x + tan x| the ln was given the first bar alone.
/// Two that belong together are the bracket Word makes itself, the same as for \left| \right|.
#[test]
fn bars_are_brackets_in_word() {
    let word = |latex: &str| nb_native::omml::latex_to_omml(latex, true).unwrap();
    for latex in [
        r"\left|x\right|",
        r"2\left|x\right|^2 + \left|\left|x\right| - 2\right|",
        r"\ln \left|x + 2\right| + C",
        r"\left|A \cup B\right| = \left|A\right| + \left|B\right| - \left|A \cap B\right|",
        r"\left|V\right|(\left|V\right| - 1)",
        r"\sum_{n=1}^{\infty} \left|a_n\right|",
        r"\frac{\left|x\right|}{x}",
    ] {
        let typed = latex.replace(r"\left|", "|").replace(r"\right|", "|");
        assert_eq!(word(&typed), word(latex), "{typed}");
    }
    let ln = word(r"\ln|\sec x + \tan x| + C");
    assert!(ln.contains(r#"ln</m:t></m:r></m:fName><m:e><m:d>"#), "{ln}");
    assert_eq!(word("2||v||^2"), word(r"2\left\|v\right\|^2"));
    for alone in [r"a | b", r"P(A|B)", r"\{x | x > 0\}"] {
        assert!(!word(alone).contains("<m:d>"), "{alone}: {}", word(alone));
    }
}

/// In Word "mod" was three slanted letters against the numbers, as if m times o times d.
#[test]
fn signs_of_discrete_maths_in_word() {
    for (latex, want) in [
        (r"17 \bmod 5", r#"<m:r><m:rPr><m:sty m:val="p"/></m:rPr><m:t xml:space="preserve"> mod </m:t></m:r>"#),
        (r"p \oplus q", r#"<m:t xml:space="preserve">⊕</m:t>"#),
        (r"p \land \lnot q", r#"<m:t xml:space="preserve">∧</m:t>"#),
        (r"\overline{A \cup B}", r#"<m:bar><m:barPr><m:pos m:val="top"/></m:barPr>"#),
        (r"\binom{n}{k}", r#"<m:type m:val="noBar"/>"#),
    ] {
        let word = nb_native::omml::latex_to_omml(latex, true).unwrap();
        assert!(word.contains(want), "{latex}: {word}");
    }
}
