//! A matrix typed row by row, [[1, 2], [3, 4]], and read back from LaTeX. The LaTeX expected here
//! was written by hand.

use nb_maths::equation::{latex_to_plain, plain_to_latex, typed_form};
use nb_maths::graph::Function;

fn all_right(answers: Vec<(String, String, String)>) {
    let wrong: Vec<String> = answers.into_iter().filter(|(_, right, got)| right != got).map(|(what, right, got)| format!("{what}\n   should be {right}\n   but is    {got}")).collect();
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

const BOTH_WAYS: &[(&str, &str)] = &[
    ("[[0, 1], [1, 0]]", r"\begin{bmatrix} 0 & 1 \\ 1 & 0 \end{bmatrix}"),
    ("A = [[1, 2, 3], [4, 5, 6]]", r"A = \begin{bmatrix} 1 & 2 & 3 \\ 4 & 5 & 6 \end{bmatrix}"),
    ("[[1, 2]]", r"\begin{bmatrix} 1 & 2 \end{bmatrix}"),
    ("[[1], [2]]", r"\begin{bmatrix} 1 \\ 2 \end{bmatrix}"),
    // round brackets around it, and the bars of a determinant
    ("([[0, 1], [1, 0]])", r"\begin{pmatrix} 0 & 1 \\ 1 & 0 \end{pmatrix}"),
    ("|[[a, b], [c, d]]| = ad - bc", r"\begin{vmatrix} a & b \\ c & d \end{vmatrix} = ad - bc"),
    // in a cell stands anything that is maths
    ("[[-1, 1/2], [x^2, a_12]]", r"\begin{bmatrix} -1 & \frac{1}{2} \\ x^{2} & a_{12} \end{bmatrix}"),
    ("[[a_(1, 1), sin(x)], [n - 1, 0.5]]", r"\begin{bmatrix} a_{1, 1} & \sin(x) \\ n - 1 & 0.5 \end{bmatrix}"),
    ("[[p and q, not p], [1, 0]]", r"\begin{bmatrix} p \land q & \lnot p \\ 1 & 0 \end{bmatrix}"),
    // with something beside it
    ("[[1, 2], [3, 4]]^2", r"\begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}^{2}"),
    ("[[1, 2], [3, 4]]^T", r"\begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}^{T}"),
    ("[[1, 2], [3, 4]][[5], [6]]", r"\begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}\begin{bmatrix} 5 \\ 6 \end{bmatrix}"),
    ("2[[1, 0], [0, 1]] + B", r"2\begin{bmatrix} 1 & 0 \\ 0 & 1 \end{bmatrix} + B"),
    ("det(A) = 3", r"\det(A) = 3"),
];

#[test]
fn a_matrix_is_typed_row_by_row() {
    all_right(BOTH_WAYS.iter().map(|(typed, latex)| (format!("typing {typed}"), latex.to_string(), plain_to_latex(typed).unwrap_or_else(|e| e.0))).collect());
}
#[test]
fn and_read_back_from_latex() {
    all_right(BOTH_WAYS.iter().map(|(typed, latex)| (format!("reading {latex}"), typed.to_string(), latex_to_plain(latex))).collect());
    all_right(BOTH_WAYS.iter().map(|(typed, latex)| (format!("the typed form of {latex}"), typed.to_string(), typed_form(latex).unwrap_or("none".into()))).collect());
}

/// What typed text has no way to write is shown as LaTeX, not with a part missing.
#[test]
fn a_matrix_that_cannot_be_typed_stays_latex() {
    for latex in [
        r"\begin{pmatrix} a_{11} & \cdots & a_{1n} \\ \vdots & \ddots & \vdots \\ a_{m1} & \cdots & a_{mn} \end{pmatrix}",
        r"\begin{array}{cc|c} p & q & p \land q \\ \hline T & T & T \end{array}",
        r"\begin{bmatrix} 1 & \\ 3 & 4 \end{bmatrix}",
        r"\begin{bmatrix} 1 & 2 \\ 3 \end{bmatrix}",
        r"\begin{Bmatrix} 1 & 2 \\ 3 & 4 \end{Bmatrix}",
        r"\begin{matrix} 1 & 2 \\ 3 & 4 \end{matrix}",
    ] {
        assert_eq!(typed_form(latex), None, "{latex}");
    }
}

#[test]
fn a_slip_in_a_matrix_is_named() {
    let said = |typed: &str| plain_to_latex(typed).map_err(|e| e.0).unwrap_err();
    assert_eq!(said("[[1, 2], [3]]"), "Row 1 of the matrix has 2 columns and row 2 has 1. Every row needs as many.");
    assert_eq!(said("[[1, 2], [3, 4, 5]]"), "Row 1 of the matrix has 2 columns and row 2 has 3. Every row needs as many.");
    assert!(plain_to_latex("[[1, 2], [3, ]]").is_err());
}

/// Brackets inside brackets that are no rows are what they were.
#[test]
fn other_square_brackets_stay() {
    all_right(vec![
        ("one number".into(), "[[x]]".into(), plain_to_latex("[[x]]").unwrap()),
        ("a sum".into(), "[[x + 1] + 2]".into(), plain_to_latex("[[x + 1] + 2]").unwrap()),
        ("an interval".into(), "[0, 1]".into(), plain_to_latex("[0, 1]").unwrap()),
    ]);
}

#[test]
fn a_matrix_is_not_graphed() {
    assert!(Function::from_latex(r"y = \begin{bmatrix} 1 & 2 \\ 3 & 4 \end{bmatrix}").is_err());
}
