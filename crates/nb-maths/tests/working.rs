//! F9 on whole pieces of work, as a student writes them in a calculus course, each worked out by
//! hand. The last line is the one that is checked. "same" is right work, "different" wrong work;
//! "alone" and "unsure" claim nothing. Calling right work wrong is the worst answer, and calling
//! wrong work right the next.

use nb_maths::equation::plain_to_latex;
use nb_maths::linecheck::{Source, check_line};

fn src(p: &str) -> Source {
    Source { plain: p.to_string(), latex: plain_to_latex(p).ok() }
}

/// The verdict on the last step of "x^2 = 4 | x = 2, x = -2".
fn verdict(work: &str) -> (&'static str, String) {
    let steps: Vec<Source> = work.split(" | ").map(src).collect();
    let (line, above) = steps.split_last().unwrap();
    let (previous, context) = above.split_last().map_or((None, &[][..]), |(p, c)| (Some(p), c));
    let v = check_line(line, previous, context);
    (v.verdict, v.message)
}

/// Each: the work, the verdict, and words that are in the message.
fn check(cases: &[(&str, &str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(work, right, part)| {
            let (got, message) = verdict(work);
            (got != *right || !message.contains(part)).then(|| format!("{work}\n   should be {right}: ...{part}...\n   but is    {got}: {message}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// Where the two sides meet, at 1/3 or the square root of 2, rounding decided whether "less than"
/// held: x > 1/3 was "not the same" as 3x - 1 > 0.
#[test]
fn the_ends_of_an_inequality() {
    const SAME: &str = "the same numbers make both lines true";
    check(&[
        ("3x - 1 > 0 | x > 1/3", "same", SAME),
        ("6x - 4 > 0 | 6x > 4 | x > 4/6", "same", SAME),
        ("x^2 <= 2 | -sqrt(2) <= x <= sqrt(2)", "same", SAME),
        ("12x^2 - 4 < 0 | -1/sqrt(3) < x < 1/sqrt(3)", "same", SAME),
        ("e^x > 2 | x > ln 2", "same", SAME),
        ("abs(x - 1) <= 1/3 | 2/3 <= x <= 4/3", "same", SAME),
        // the slope of f is worked out by numbers, to nine or ten digits
        ("f(x) = x^3 - 3x | f'(x) < 0 | -1 < x < 1", "same", SAME),
        ("f(x) = x^3 - 3x | f'(x) = 3x^2 - 3 | f'(x) < 0 | 3x^2 - 3 < 0", "same", SAME),
        ("f(x) = x e^(-x) | f'(x) = (1 - x) e^(-x) | f'(x) > 0 | x < 1", "same", SAME),
        ("f(x) = x^3 - 2x^2 | f''(x) > 0 | x > 2/3", "same", SAME),
        // an end that is lost or added
        ("x^2 <= 2 | -sqrt(2) < x < sqrt(2)", "different", "1.41421"),
        ("3x - 1 > 0 | x >= 1/3", "different", "x = 0.333333 makes this line true"),
        ("f(x) = x^3 - 3x | f'(x) < 0 | -1 <= x <= 1", "different", "makes this line true"),
        ("f(x) = x^3 - 3x | f'(x) < 0 | -1 < x < 2", "different", "makes this line true"),
    ]);
}

/// A line that has no value at a number is not true there. The check passed over such numbers.
#[test]
fn an_inequality_where_a_side_has_no_value() {
    check(&[
        ("x/(x - 1) >= 0 | x(x - 1) >= 0", "different", "x = 1 makes this line true, but the line above has no value there"),
        ("ln x < 0 | x < 1", "different", "makes this line true, but the line above has no value there"),
        ("ln x < 0 | 0 < x < 1", "same", ""),
        ("sqrt(x) < 3 | x < 9", "different", "makes this line true, but the line above has no value there"),
        ("sqrt(x) < 3 | 0 <= x < 9", "same", ""),
        ("x/(x - 1) >= 0 | x(x - 1) >= 0 | x/(x - 1) >= 0", "different", "x = 1 makes the line above true, but this line has no value there"),
        ("(x - 2)/(x + 1) > 0 | (x - 2)(x + 1) > 0", "same", ""),
    ]);
}

/// Only x from -50 to 50 was tried, and "between minus 50 and 50" was easy to miss.
#[test]
fn solutions_far_from_zero() {
    check(&[
        ("x(60 - x) = 0 | x = 0", "different", "The line above has x = 60, which is missing here"),
        ("x(60 - x) = 0 | x = 0, x = 60", "same", "Same solutions as the line above: x = 0 and x = 60."),
        ("x(60 - x) = 0 | x = 0, x = 70", "different", "This line has x = 70, which the line above does not"),
        ("x^2 = 10000 | x = 100, x = -100", "same", "Same solutions as the line above: x = minus 100 and x = 100."),
        ("x^2 = 10000 | x = 100", "different", "x = minus 100, which is missing here"),
        ("x^2 - 101x + 100 = 0 | x = 1", "different", "x = 100, which is missing here"),
        ("4x^3 = 14400x | x = 0", "different", "x = minus 60 and x = 60, which are missing here"),
        ("x - 3 = 0 | (x - 3)(x - 5)(x - 6) = 0", "different", "This line has x = 5 and x = 6, which the line above does not."),
        ("ln x = 4 | x = e^4", "same", "x = 54.5982"),
        ("ln x = 5 | x = 5^e", "different", "x = 148.413"),
        ("3x = 300 | x = 1000", "different", "This line has x = 1000"),
        ("e^(-0.01t) = 1/2 | t = 100 ln 2", "same", "t = 69.3147"),
        ("2400 - 4x = 0 | x = 600", "same", ""),
        ("2400 - 4x = 0 | x = 60", "different", "x = 600"),
        ("sqrt(x) = 1000 | x = 1000000", "same", ""),
        ("sqrt(x) = 1000 | x = 100000", "different", ""),
        // from the slope of a function
        ("A(x) = 2400x - 2x^2 | A'(x) = 0 | x = 600", "same", ""),
        ("A(x) = 2400x - 2x^2 | A'(x) = 0 | x = 1200", "different", "x = 1200"),
        ("V(x) = x^3 - 180x^2 + 6000x | V'(x) = 0 | x = 20", "different", "x = 100, which is missing here"),
        // nothing far away: as before
        ("x^2 = 4 | x = 2, x = -2", "same", "between minus 50 and 50: x = minus 2 and x = 2."),
        // a curve that only comes close to zero, or is too small to be told from it, has no zeros there
        ("x e^(-x) = 0 | x = 0", "same", "x = 0"),
        ("(x - 3)/(x^2 + 1) = 0 | x = 3", "same", "x = 3"),
        ("(ln x)/x = 0 | x = 1", "same", "x = 1"),
        ("f(x) = x/(x^2 + 1) | f'(x) = 0 | x = 1, x = -1", "same", ""),
        ("f(x) = x e^(-x^2) | f'(x) = 0 | x = 1/sqrt(2), x = -1/sqrt(2)", "same", ""),
        ("1/(x - 100) = 0 | x = 100", "different", ""),
        ("2^x = 8 | x = 3", "same", ""),
        // the waves go on for ever: only the near ones are compared
        ("sin(x/5) = 0 | sin(x/5) cos(x/5) = 0", "different", ""),
        ("x cos(x/20) = 0 | x = 0, x = 10pi, x = -10pi", "same", "between minus 50 and 50"),
        // more letters than one
        ("V = 100 r | r = V/100", "same", ""),
        ("x^2 > 3600 | x > 60", "different", ""),
        ("x^2 > 3600 | x > 60 | x > 60", "same", ""),
        ("x < 200 | x < 100", "different", ""),
    ]);
}

/// A slope is measured a small step to the left and to the right. A curve that bends sharply was
/// taken for one with a corner, which has no slope there.
#[test]
fn the_slope_of_a_sharp_bend_and_of_a_corner() {
    check(&[
        // 3(100)^2 - 360(100) + 6000 = 0
        ("V(x) = x^3 - 180x^2 + 6000x | V'(100) = 0", "same", ""),
        ("V(x) = x^3 - 180x^2 + 6000x | V'(100) = 1", "different", "The left side is 0"),
        ("f(x) = 1000x^2 | f'(0) = 0", "same", ""),
        ("f(x) = e^(5x) | f'(10) = 5e^50", "same", ""),
        ("f(x) = e^(-x) | f'(-80) = -e^80", "same", ""),
        ("f(x) = x abs(x) | f'(0) = 0", "same", ""),
        ("f(x) = sin(50x) | f'(0) = 50", "same", ""),
        ("f(x) = sin(50x) | f''(1) = -2500 sin 50", "same", ""),
        // corners, a cusp, a gap, and an upright tangent
        ("f(x) = abs(x) | f'(0) = 0", "unsure", ""),
        ("f(x) = abs(x - 100) | f'(100) = 0", "unsure", ""),
        ("f(x) = 1000 abs(x) + x^2 | f'(0) = 0", "unsure", ""),
        ("f(x) = 0.01 abs(x - 3) + x | f'(3) = 1", "unsure", ""),
        ("f(x) = x^(2/3) | f'(0) = 0", "unsure", ""),
        ("f(x) = x^(1/3) | f'(0) = 0", "unsure", ""),
        ("f(x) = abs(x)/x | f'(0) = 0", "unsure", ""),
    ]);
}

/// ln(x^2) = 4 and 2 ln x = 4 differ by "the same on both sides" wherever both have a value.
#[test]
fn a_solution_where_the_other_line_has_no_value() {
    const DONE: &str = "Same as the line above: the same was done to both sides.";
    check(&[
        ("ln(x^2) = 4 | 2 ln x = 4", "different", "The line above has x = minus 7.38906, where this line has no value"),
        ("ln(x^2) = 4 | 2 ln abs(x) = 4", "same", ""),
        ("x^4 = 16 | ln(x^4) = ln 16 | 4 ln x = ln 16", "different", "x = minus 2, where this line has no value"),
        ("(x^2 - 1)/(x - 1) = 2 | x + 1 = 2", "different", "This line has x = 1, where the line above has no value"),
        ("(x^2 - 1)/(x - 1) = 2 | x = 1", "different", "x = 1, where the line above has no value"),
        ("(x^2 - x - 6)/(x - 3) = 5 | x + 2 = 5", "different", "x = 3, where the line above has no value"),
        ("(x^2 - x - 6)/(x - 3) = 7 | x + 2 = 7", "same", DONE),
        ("1/(x - 2) + 3 = 1/(x - 2) + x + 1 | x = 2", "different", "x = 2, where the line above has no value"),
        ("(x^2 - 1)/(x - 1) = 200 | x + 1 = 200", "same", DONE),
        ("3/(x - 1) = 6 | 3 = 6(x - 1)", "same", ""),
        ("2 ln x = 4 | ln x = 2", "same", DONE),
        ("sqrt(x) = 3 | 2 sqrt(x) = 6", "same", DONE),
        ("y/(x - 1) = 2 | y = 2(x - 1)", "same", ""),
        // small numbers, not rounded to the same one
        ("x = 0.0000001 | x = 0.0000002", "different", ""),
    ]);
}

/// "u = x^2" was "not equal for every number", because only y and f(x) could be given a name.
#[test]
fn any_letter_can_be_a_name() {
    check(&[
        ("int x e^(x^2) dx | u = x^2", "alone", "This line names u"),
        ("y = sin u | u = x^2", "alone", "This line names u and the line above names y"),
        ("s = 16t^2 | v = 32t", "alone", "This line names v and the line above names s"),
        ("100 = 2x + 2y | y = 50 - x | A = x y", "alone", "This line names A"),
        ("f(x) = x^2 sin x | u = x^2 | v = sin x", "alone", "This line names v"),
        ("f(x) = x^2 | f'(3) = 6 | y = 9 + 6(x - 3)", "alone", "This line names y"),
        // the same name again further down
        ("A = x y | y = 50 - x | A = x(50 - x)", "same", "Same as A further up"),
        ("A = x y | y = 50 - x | A = x(50 + x)", "different", "Not the same as A further up"),
        ("f(x) = x^2 - 4 | g(x) = x + 2 | f(x) = (x - 2)(x + 2)", "same", "Same as f further up"),
        ("h = 32/x^2 | S(x) = x^2 + 4x h | S(x) = x^2 + 128/x", "same", ""),
        ("h = 32/x^2 | S(x) = x^2 + 4x h | S(x) = x^2 + 32/x", "different", ""),
        // the slope of a name, of anything it is made of
        ("A = x y | y = 50 - x | dA/dx = 50 - 2x", "same", "the derivative of A"),
        ("A = x y | y = 50 - x | dA/dx = 50 - x", "different", "Not the derivative of A"),
        ("s = 16t^2 | ds/dt = 32t", "same", ""),
        ("s = 16t^2 | ds/dt = 16t", "different", ""),
        ("V = 4/3 pi r^3 | dV/dr = 4pi r^2", "same", ""),
        ("V = 4/3 pi r^3 | dV/dr = 4/3 pi r^2", "different", ""),
        ("h = 10 - r | V(r) = pi r^2 h | V'(r) = 20pi r - 3pi r^2", "same", ""),
        ("h = 10 - r | V(r) = pi r^2 h | V'(r) = 2pi r h", "different", ""),
        ("h = 32/x^2 | S(x) = x^2 + 4x h | S'(x) = 2x + 4h", "different", ""),
        // the same equation written for another letter is still compared with it
        ("100 = 2x + 2y | y = 50 - x", "same", ""),
        ("100 = 2x + 2y | y = 50 + x", "different", ""),
        ("F = m a | a = F/m", "same", ""),
        ("F = m a | a = m/F", "different", ""),
        ("v = v_0 + a t | t = (v - v_0)/a", "same", ""),
        ("v = v_0 + a t | t = (v + v_0)/a", "different", ""),
        ("y = 2x + 3 | x = (y - 3)/2", "same", ""),
        ("y = 2x + 3 | x = (y + 3)/2", "different", ""),
        ("x = y + 3 | y = x - 3", "same", ""),
        ("x = y + 3 | y = x + 3", "different", ""),
        ("V = 100 r | r = V/100", "same", ""),
        ("V = 100 r | r = 100V", "different", ""),
    ]);
}

/// x = 3 after x^2 + y^2 = 25 was "not the same solutions as the line above".
#[test]
fn a_value_that_is_given_is_put_in() {
    check(&[
        ("x^2 + y^2 = 25 | x = 3", "alone", "This line gives x a value"),
        ("V = pi r^2 h | r = 3", "alone", "This line gives r a value"),
        ("f(x) = (3x + 1)/(x - 2) | x = 2", "alone", "This line gives x a value"),
        ("x^2 + y^2 = 25 | x = 3 | 9 + y^2 = 25", "same", "With x = 3"),
        ("x^2 + y^2 = 25 | x = 3 | 9 + y^2 = 5", "different", "With x = 3"),
        ("x^2 + y^2 = 25 | x = 3 | y = 4, y = -4", "same", "With x = 3"),
        ("x^2 + y^2 = 25 | x = 3 | 9 + y^2 = 25 | y^2 = 16", "same", "Same as the line above"),
        ("x^2 + y^2 = 25 | x = 3 | 9 + y^2 = 25 | y^2 = 34", "different", ""),
        ("V = pi r^2 h | r = 3 | V = 9pi h", "same", "With r = 3"),
        ("V = pi r^2 h | r = 3 | V = 6pi h", "different", "With r = 3"),
        ("V = s^3 | s = 2 | V = 8", "same", "With s = 2"),
        ("V = s^3 | s = 2 | V = 6", "different", "With s = 2: the left side of this line is 8 and the right side is 6"),
        ("f(x) = x^2 - 4x | f'(x) = 0 | x = 2 | f(2) = -4", "same", ""),
        ("f(x) = x^2 - 4x | f'(x) = 0 | x = 2 | f(x) = -4", "same", "With x = 2"),
        ("f(x) = x^2 - 4x | f'(x) = 0 | x = 2 | f(x) = 4", "different", "With x = 2"),
        // the general rule after a value: the value is not put in
        ("V = 4/3 pi r^3 | r = 5 | dV/dr = 4pi r^2", "same", ""),
        ("V = 4/3 pi r^3 | r = 5 | dV/dr = 4pi r", "different", ""),
        ("s = 16t^2 | t = 2 | ds/dt = 32t", "same", ""),
        ("s = 16t^2 | t = 2 | ds/dt = 64", "same", "With t = 2"),
        ("s = 16t^2 | t = 2 | ds/dt = 32", "different", ""),
        // f(a) says something about f, and does not name another one
        ("f(x) = x^3 | f(a) = a^3", "same", ""),
        ("f(x) = x^3 | f(a) = a^2", "different", ""),
        ("f(x) = x^3 | a = 2 | f(a) = 8", "same", "With a = 2"),
        ("f(x) = x^3 | a = 2 | f(a) = 6", "different", "With a = 2: the left side of this line is 8 and the right side is 6"),
        ("f(x) = x^3 | f'(a) = 3a^2", "same", ""),
        ("f(x) = x^3 | f'(a) = 3a", "different", ""),
        // x = 6 at one moment: how fast x changes then is not 0
        ("x = 6 | dx/dt = 1", "alone", ""),
        ("x^2 + y^2 = 100 | x = 6 | dx/dt = 3", "alone", ""),
        // an answer is not a given value
        ("2x = 6 | x = 3", "same", ""),
        ("2x = 6 | x = 4", "different", ""),
        ("a x = 3a | x = 3", "same", ""),
        // two unknowns
        ("a + b = 3 | 2a + b = 5 | a = 2, b = 1", "same", "a = 2 and b = 1 make"),
        ("a + b = 3 | 2a + b = 5 | a = 1, b = 2", "different", "With a = 1 and b = 2 the left side of the line above is 4 and the right side is 5"),
        ("a + b = 3 | 2a + b = 5 | a = 1, b = 3", "different", "of a line further up is 4 and the right side is 3"),
        ("x + y = 10 | x - y = 2 | x = 6 | y = 4", "same", "With x = 6"),
        ("x + y = 10 | x - y = 2 | x = 6 | y = 5", "different", "With x = 6"),
        ("V = pi r^2 h | r = 3, h = 2 | V = 18pi", "same", "With r = 3 and h = 2"),
        ("V = pi r^2 h | r = 3, h = 2 | V = 12pi", "different", "With r = 3 and h = 2"),
    ]);
}

/// f'(x) = 0 asks for the numbers that make it true. It was "not the derivative of f written above".
#[test]
fn an_equation_to_solve_is_not_a_mistake() {
    const SOLVE: &str = "An equation to solve: its two sides are equal only at";
    check(&[
        ("f(x) = x^2 - 4x | f'(x) = 2x - 4 | f'(x) = 0", "alone", "equal only at x = 2"),
        ("f(x) = x^2 - 4x | f'(x) = 0", "alone", "equal only at x = 2"),
        ("f(x) = x^2 - 4x | f'(x) = 2x - 4 | 2x - 4 = 0", "alone", SOLVE),
        ("f(x) = x^2 - 4x | f'(x) = 2x - 4 | 0 = 2x - 4", "alone", SOLVE),
        ("f(x) = x^2 - 4x | f'(x) = 2x - 4 | f'(x) = 6", "alone", "equal only at x = 5"),
        // a sign lost on the way: the equation is another one than the line above asks for
        ("f(x) = x^2 - 4x | f'(x) = 2x - 4 | 2x + 4 = 0", "alone", "equal only at x = minus 2. The line above is 0 at x = 2."),
        ("f(x) = x e^(-x) | f'(x) = (1 - x)/e^x | 1 - x = 0", "alone", "An equation to solve: its two sides are equal only at x = 1."),
        ("f(x) = x^2 - 4x | f(x) = 0", "alone", "equal only at x = 0 and x = 4"),
        ("f(x) = x^2 - 4x | f(x) = 0 | x = 0, x = 4", "same", ""),
        ("f(x) = x^2 - 4x | f(x) = 0 | x = 4", "different", "x = 0, which is missing here"),
        ("f(x) = x^2 - 4x | f'(x) = 0 | 2x - 4 = 0 | x = 2", "same", ""),
        ("f(x) = x^2 - 4x | f'(x) = 0 | x = 3", "different", ""),
        ("f(x) = 2400x - 2x^2 | f'(x) = 0", "alone", "equal only at x = 600"),
        // only f' is written
        ("f'(x) = 2x - 4 | f'(x) = 0", "alone", "equal only at x = 2"),
        ("f'(x) = 2x - 4 | f'(x) = 0 | x = 2", "same", ""),
        ("f'(x) = 2x - 4 | f'(x) = 0 | x = -2", "different", ""),
        ("f'(x) = 2x - 4 | f'(3) = 2", "same", ""),
        ("f'(x) = 2x - 4 | f'(3) = 3", "different", ""),
        ("y' = 2x - 4 | y' = 0 | x = 2", "same", ""),
        ("dy/dx = 2x - 4 | dy/dx = 0 | x = 2", "same", ""),
        ("y = x^2 - 4x | dy/dx = 2x - 4 | dy/dx = 0", "alone", "equal only at x = 2"),
        ("y = x^2 - 4 | y = 0", "alone", "equal only at x = minus 2 and x = 2"),
        // the derivative and the equation on one line
        ("f(x) = x^2 - 4x | f'(x) = 2x - 4 = 0", "same", "Right: this is the derivative of f written above. Its last part makes an equation to solve, true only at x = 2."),
        ("f(x) = x^2 - 4x | f'(x) = 2x - 4 = 0 | x = 2", "same", ""),
        ("f(x) = x^2 - 4x | f'(x) = 2x - 4 = 0 | x = -2", "different", ""),
        ("f(x) = x^2 - 4x | f'(x) = 2x + 4 = 0", "different", "Not the derivative of f"),
        ("f'(x) = 2x - 4 = 0 | x = 2", "same", ""),
        // never true, so not an equation that somebody would solve
        ("f(x) = 3x + 2 | f'(x) = 0", "different", "Not the derivative of f"),
        ("x^2 + 1 = 0", "different", "They are never equal"),
        // a derivative that comes to a number is a claim
        ("f(x) = x^2 | f'(x) = 5", "different", "Not the derivative of f"),
        ("d/dx (x^2) = 2", "different", ""),
        ("d/dx [x^2 + 1] = 0", "different", ""),
        // the two sides differ by the same amount everywhere: never true, with one letter or more
        ("y = m + x | y' = 0", "different", "Not the derivative of y written above"),
        ("y = m x + b | y' = 0", "alone", "An equation"),
        ("g(u) = n - c + sin(3u) | -g'(2) = -3 - 3 cos 6", "different", ""),
        ("g(u) = n - c + sin(3u) | -g'(2) = -3 cos 6", "same", ""),
        ("x + y + 1 = x + y + 2", "different", ""),
        // -1/x, not -1: a claim about the derivative, as f'(x) = 5 is
        ("y = 1/x | x dy/dx = -1", "different", ""),
        ("y = 1/x | x^2 dy/dx = -1", "same", ""),
        ("y = x^2 | 1 + y' = 5", "different", ""),
        ("y = x^2 | y' = 2x | 1 + y' = 5", "alone", "equal only at x = 2"),
        ("y = x^2 - 6x | x y' = 0", "alone", "equal only at x = 0 and x = 3"),
        // rules for every number, right and wrong
        ("(x + 1)^2 = x^2 + 1", "different", "equal only at x = 0, not for every x"),
        ("sin^2 x = 1 + cos^2 x", "different", ""),
        ("lim_(x->2) x^2 = 5", "different", ""),
        // other equations that are true for some numbers only
        ("tan x = 1", "alone", "An equation to solve: its two sides are equal for some x, not for every x."),
        ("sin(x/5) = 0", "alone", "between minus 50 and 50 its two sides are equal only at x = minus 47.1239"),
        ("x^2 + y^2 = 25", "alone", "An equation with x and y in it"),
        ("x^2 = 9 = 3^2", "alone", "An equation to solve"),
        ("f(x) = x^2 | f'(c) = (f(3) - f(1))/(3 - 1)", "alone", "equal only at c = 2"),
        ("y = 100 e^(k t) | 50 = 100 e^(5k)", "alone", "equal only at k = minus 0.138629"),
        ("f(x) = a x^2 + b x | f(1) = 3 | a + b = 3", "same", ""),
        ("f(x) = a x^2 + b x | f(1) = 3 | a - b = 3", "different", ""),
        ("f(x) = x^2 | f'(x) = 2x | m = f'(3)", "alone", "This line gives m a value"),
        ("f(x) = x^2 | f'(x) = 2x | m = f'(3) | m = 6", "same", ""),
        ("f(x) = x^2 | f'(x) = 2x | m = f'(3) | m = 9", "different", ""),
        ("lim_(x->2^-) (k x + 1) = lim_(x->2^+) (x^2 - 1)", "alone", "equal only at k = 1"),
        // where two curves meet
        ("f(x) = x^2 | g(x) = x + 2 | f(x) = g(x)", "alone", "equal only at x = minus 1 and x = 2"),
        ("f(x) = x^2 | g(x) = x + 2 | x^2 = x + 2", "alone", "equal only at x = minus 1 and x = 2"),
        ("y = x^2 | y = x + 2 | x^2 = x + 2 | x = 2, x = -1", "same", ""),
        ("f(x) = x^2 | g(x) = x + 2 | x^2 = x + 3", "different", ""),
    ]);
}

/// 9^(1/2) = 3 after 8^(2/3) = 4 is another exercise, not a wrong step.
#[test]
fn two_lines_that_are_each_true() {
    const OTHER: &str = "The two sides of this line are equal. It is not the next step of the line above";
    check(&[
        ("8^(2/3) = 4 | 9^(1/2) = 3", "same", OTHER),
        ("int_0^1 x dx = 1/2 | int_1^2 x dx = 3/2", "same", OTHER),
        ("lim_(x->0^-) 1/x = -inf | lim_(x->0^+) 1/x = inf", "same", OTHER),
        ("d/dx (x^2) = 2x | d/dx (sin x) = cos x", "same", OTHER),
        ("8^(2/3) = 4 | 9^(1/2) = 4", "different", ""),
        ("d/dx (x^2) = 2x | d/dx (sin x) = -cos x", "different", ""),
        // a step from one expression to the next has to come to the same
        ("x^2 + 1 | (x + 1)^2 = x^2 + 2x + 1", "different", ""),
    ]);
}

/// From f' back to f: the slope of the new line has to be the line above.
#[test]
fn back_from_a_derivative_to_the_function() {
    check(&[
        ("f'(x) = 6x | f(x) = 3x^2 + C", "same", "Right: its derivative is the line above."),
        ("f'(x) = 6x | f(x) = 6x^2 + C", "different", "At x = 1.7, C = 0.4 its derivative is 20.4 and the line above is 10.2"),
        ("f''(x) = 12x | f'(x) = 6x^2 + C", "same", ""),
        ("f''(x) = 12x | f'(x) = 6x^2 + C | f(x) = 2x^3 + C x + D", "same", ""),
        ("f''(x) = 12x | f'(x) = 6x^2 + C | f(x) = 2x^3 + D", "different", ""),
        ("f''(x) = 12x | f(x) = 2x^3 + C x + D", "same", "Right: its second derivative is the line above."),
        ("dy/dx = 2x | y = x^2 + C", "same", ""),
        ("dy/dx = 2x | y = x + C", "different", ""),
        ("y' = cos x | y = sin x + C", "same", ""),
        ("y' = cos x | y = -sin x + C", "different", ""),
        ("v(t) = 32t | s(t) = 16t^2 + C", "alone", ""),
        // C from a point
        ("f'(x) = 6x | f(x) = 3x^2 + C | f(0) = 4 | C = 4 | f(x) = 3x^2 + 4", "same", "With C = 4"),
        ("f'(x) = 6x | f(x) = 3x^2 + C | f(0) = 4 | C = 4 | f(x) = 3x^2 + 5", "different", ""),
        ("f'(x) = 6x | f(x) = 3x^2 + C | f(0) = 4 | C = 5", "different", ""),
        ("f'(x) = 6x | int 6x dx = 3x^2 + C", "same", ""),
    ]);
}

/// Squaring can add a solution, and the last line leaves it out again.
#[test]
fn a_false_solution_is_rightly_left_out() {
    check(&[
        ("sqrt(x + 2) = x | x + 2 = x^2 | x^2 - x - 2 = 0 | x = 2", "same", "x = minus 1 is left out, and it does not make a line further up true"),
        ("ln x + ln(x - 3) = ln 4 | ln(x(x - 3)) = ln 4 | x^2 - 3x = 4 | x = 4", "same", "x = minus 1 is left out"),
        ("x^2 = 4x | x^2 - 4x = 0 | x = 4", "different", "x = 0, which is missing here"),
        ("sqrt(x + 2) = x | x + 2 = x^2 | x^2 - x - 2 = 0 | x = -1", "different", "x = 2, which is missing here"),
    ]);
}

/// u = x^2 turns an integral over x into one over u, and back.
#[test]
fn substitution_there_and_back() {
    check(&[
        ("y = u^3 | u = 2x + 1 | dy/du = 3u^2", "same", ""),
        ("y = u^3 | u = 2x + 1 | dy/du = 3u^2 | du/dx = 2", "same", ""),
        ("y = u^3 | u = 2x + 1 | dy/du = 3u^2 | du/dx = 2 | dy/dx = 6(2x + 1)^2", "same", ""),
        ("y = u^3 | u = 2x + 1 | dy/dx = 3u^2 * 2", "same", ""),
        ("y = u^3 | u = 2x + 1 | dy/dx = dy/du * du/dx", "same", ""),
        ("y = u^3 | u = 2x + 1 | dy/dx = 3u^2", "different", ""),
        ("u = 2x + 1 | y = u^3 | dy/dx = 5", "different", "At x = 1.7 the derivative is 116.16"),
        ("u = 2x + 1 | y = u^3 | dy/dx = 0", "alone", "equal only at x = minus 0.5"),
        ("u = 3x | y = x e^u | dy/dx = e^(3x) + 3x e^(3x)", "same", ""),
        ("u = 3x | y = x e^u | dy/dx = e^u", "different", ""),
        ("y = x u | u = sin x | dy/dx = sin x + x cos x", "same", ""),
        ("y = x u | u = sin x | dy/dx = u", "different", ""),
        ("y = cos u | u = 3x | y' = -3 sin(3x)", "same", ""),
        ("y = cos u | u = 3x | y' = -sin(3x)", "different", ""),
        // integrals
        ("u = x^2 | int x e^(x^2) dx = 1/2 int e^u du", "same", ""),
        ("u = x^2 | int x e^(x^2) dx = int e^u du", "different", ""),
        ("u = x^2 | int x e^(x^2) dx = 1/2 int e^u du | = 1/2 e^u + C", "same", ""),
        ("u = x^2 | int x e^(x^2) dx = 1/2 int e^u du | = 1/2 e^u + C | = 1/2 e^(x^2) + C", "same", ""),
        ("u = x^2 | int x e^(x^2) dx = 1/2 int e^u du | = 1/2 e^u + C | = e^(x^2) + C", "different", ""),
        ("int 2x cos(x^2) dx | u = x^2 | int 2x cos(x^2) dx = int cos u du | = sin u + C | = sin(x^2) + C", "same", ""),
        ("int x e^x dx = x e^x - int e^x dx", "same", ""),
        ("int x e^x dx = x e^x + int e^x dx", "different", ""),
        ("int (x^2 + sin x) dx = int x^2 dx + int sin x dx", "same", ""),
        // nobody has written what u is
        ("int 2x cos(x^2) dx | = int cos u du", "unsure", "no line says what u is"),
        ("int x e^(x^2) dx | = 1/2 int e^u du | = 1/2 e^u + C | = 1/2 e^(x^2) + C", "unsure", "no line says what u is"),
        // but a u that was there from the start is only lost
        ("2x + u | = 2x", "different", ""),
    ]);
}

/// u = x^2, du = 2x dx or v = sin x only say what a letter is: the next step goes on from the line
/// before them, not from them.
#[test]
fn a_letter_given_on_the_way() {
    check(&[
        ("int 2x cos(x^2) dx | u = x^2 | int cos u du", "same", "With u written above: same as the line before it"),
        ("int 2x cos(x^2) dx | u = x^2 | = int cos u du", "same", "With u written above: equal to the line before it"),
        ("int 2x cos(x^2) dx | u = x^2 | du = 2x dx | int cos u du", "same", "With u written above: same as the line before it"),
        ("int 2x cos(x^2) dx | u = x^2 | du = 2x dx | = int cos u du", "same", ""),
        ("int 2x cos(x^2) dx | u = x^2 | du/dx = 2x | int cos u du", "same", ""),
        ("int cos(3x) dx | u = 3x | 1/3 int cos u du", "same", ""),
        ("int cos(3x) dx | u = 3x | dx = du/3 | int 1/3 cos u du", "same", ""),
        ("int cos(3x) dx | u = 3x | int cos u du", "different", "With u written above: not the same as the line before it"),
        ("int 2x (x^2 + 1)^3 dx | u = x^2 + 1 | du = 2x dx | int u^3 du", "same", ""),
        ("int 2x (x^2 + 1)^3 dx | u = x^2 + 1 | du = 2x dx | int u^4 du", "different", ""),
        ("int 1/(1 + x^2) dx | x = tan t | int 1 dt", "same", ""),
        // the limits change with the letter
        ("int_0^2 2x cos(x^2) dx | u = x^2 | int_0^4 cos u du", "same", ""),
        ("int_0^2 2x cos(x^2) dx | u = x^2 | int_0^2 cos u du", "different", "the line before it is minus 0.756802 and this line is 0.909297"),
        ("int_0^2 2x cos(x^2) dx | u = x^2 | x = 0, u = 0 | x = 2, u = 4 | int_0^4 cos u du", "same", ""),
        ("int_0^2 2x cos(x^2) dx | u = x^2 | x = 0, u = 0 | x = 2, u = 4 | int_0^2 cos u du", "different", ""),
        ("lim_(x->0) sin(3x)/x | u = 3x | lim_(u->0) 3 sin u/u", "same", ""),
        // in parts, with the letters or with what they stand for
        ("int x cos x dx | u = x | v = sin x | x sin x - int sin x dx", "same", "With u and v written above: same as the line before them"),
        ("int x cos x dx | u = x | v = sin x | u v - int v du", "same", ""),
        ("int x cos x dx | u = x | dv = cos x dx | du = dx | v = sin x | = x sin x - int sin x dx", "same", ""),
        ("int x cos x dx | u = x | v = sin x | x sin x + int sin x dx", "different", ""),
        // no integral
        ("A = x y | y = 50 - x | x(50 - x)", "same", "With y written above: same as the line before it"),
        ("A = x y | y = 50 - x | x(50 + x)", "different", ""),
        ("V = pi r^2 h | h = 3r | 3pi r^3", "same", ""),
        ("x^2 + 2x | a = x + 1 | a^2 - 1", "same", ""),
        ("sin(x^2) | u = x^2 | cos u", "different", ""),
        ("e^(2x) + e^x = 6 | u = e^x | u^2 + u = 6", "same", "With u written above: same as the line before it"),
        // the same turned round, and the d of a letter that could be a product
        ("int x sqrt(x + 1) dx | u = x + 1 | du = dx | x = u - 1 | int (u - 1) sqrt(u) du", "same", ""),
        ("int x sqrt(x + 1) dx | u = x + 1 | x = u - 1 | du = dx | int (u - 1) sqrt(u) du", "same", ""),
        ("int x sqrt(x + 1) dx | u = x + 1 | x = u - 1 | du = dx | int (u + 1) sqrt(u) du", "different", ""),
        ("int sin x cos^2 x dx | u = cos x | -du = sin x dx | = -int u^2 du", "same", ""),
        ("int sin x cos^2 x dx | u = cos x | -du = sin x dx | = int u^2 du", "different", ""),
        ("int x cos x dx | u = x | dv = cos x dx | v = sin x | = x sin x - int sin x dx", "same", ""),
        ("int x cos x dx | u = x | dv = cos x dx | v = sin x | = x sin x + int sin x dx", "different", ""),
        // u = sqrt(x + 1) is never negative
        ("int x/sqrt(x + 1) dx | x = u^2 - 1 | int 2(u^2 - 1) du", "same", "Right for positive numbers, not for all"),
        ("int x/sqrt(x + 1) dx | u = sqrt(x + 1) | x = u^2 - 1 | dx = 2u du | int 2(u^2 - 1) du", "same", ""),
        ("int x/sqrt(x + 1) dx | x = u^2 - 1 | int (u^2 - 1) du", "different", ""),
        ("int sqrt(9 - x^2) dx | x = 3 sin t | dx = 3 cos t dt | int 9 cos^2 t dt", "same", "Right for some t"),
        ("int sqrt(9 - x^2) dx | x = 3 sin t | dx = 3 cos t dt | int 3 cos^2 t dt", "different", ""),
        // nothing comes before the letter
        ("u = x^2 | sin u", "alone", "This line uses u, which is only given above"),
        ("w = x + 1 | u = w^2 | sin u + w", "alone", "This line uses u and w"),
        ("y = 2x + 1 | y + 1 = 2x", "different", ""),
        ("y = 2x + 1 | x = (y + 1)/2", "different", ""),
        ("y = x^2/(x + 1) | ln y = 2 ln x + ln(x + 1)", "different", ""),
        // its own right side, written another way
        ("a = x^2 - 1 | (x - 1)(x + 1)", "same", "Same as the line above"),
        ("a = x^2 - 1 | (x - 1)(x + 2)", "different", "Not the same as the line above"),
        ("int x^2 dx | u = x^2 + 2x + 1 | (x + 1)^2", "same", "Same as the line above"),
        ("x^2 + 1 | y = x^2 - 4 | (x - 2)(x + 3)", "different", "Not the same as the line above"),
        // a derivative that somebody works on says more than what a letter is
        ("A = pi r^2 | dA/dr = 2pi r | 3pi r", "different", "Not the same as the line above"),
        ("V = pi r^2 h | r = h/2 | dV/dh = 3pi h^2/4 | pi h^2", "different", "Not the same as the line above"),
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0 | dy/dx = -x/y | -y/x", "different", "Not the same as the line above"),
        // numbers put in as well
        ("A = l w | l = 50 - w | w = 20 | 30 * 20", "same", ""),
        ("A = l w | l = 50 - w | w = 20 | 30 * 30", "different", ""),
        ("A = pi r^2 | r = 3 | 9pi", "same", "With r = 3: same as the line before it"),
    ]);
}

/// y = 2x + 1, then x = 2y + 1: the way to an inverse function.
#[test]
fn x_and_y_exchanged() {
    check(&[
        ("y = 2x + 1 | x = 2y + 1", "alone", "the line above with x and y exchanged"),
        ("f(x) = 2x + 1 | y = 2x + 1 | x = 2y + 1 | y = (x - 1)/2", "same", ""),
        ("f(x) = 2x + 1 | y = 2x + 1 | x = 2y + 1 | y = (x + 1)/2", "different", ""),
        ("y = 2x + 1 | x = 2y - 1", "different", ""),
    ]);
}

/// y in d/dx (x y), r in dA/dt after A = pi r^2 and g in f(x) = g(x)^2 change, though no line says
/// how. They were taken for constants, so a line that had lost dy/dx was "right".
#[test]
fn a_lost_rate_is_found() {
    check(&[
        ("x y = 1 | d/dx (x y) = y", "different", "y changes with x, and dy/dx is missing"),
        ("x^2 y = 4 | d/dx (x^2 y) = 2x y", "different", "dy/dx is missing"),
        ("x + y = 10 | d/dx (x + y) = 1", "different", "dy/dx is missing"),
        ("sin y = x | d/dx (sin y) = 0", "different", "dy/dx is missing"),
        ("x^2 + y^2 = 25 | d/dx (x^2 + y^2) = 2x", "different", "dy/dx is missing"),
        ("x^2 + y^2 = 25 | d/dx (x^2 + y^2) = d/dx (25) | 2x = 0", "different", "dy/dx is missing"),
        ("d/dx (y^2) = 2y", "different", "dy/dx is missing"),
        ("A = pi r^2 | dA/dt = 0", "different", "Not the derivative of A written above: r changes with t, and dr/dt is missing."),
        ("A = pi r^2 | dA/dt = 2pi r", "different", "dr/dt is missing"),
        ("A = pi r^2 | dA/dt = pi r dr/dt", "different", "Not the derivative of A written above"),
        ("A = pi r^2 | d/dt (pi r^2) = 0", "different", "dr/dt is missing"),
        ("y = x^2 | dy/dt = 2x", "different", "dx/dt is missing"),
        ("f(x) = g(x)^2 | f'(x) = 2g(x)", "different", "Not the derivative of f written above: g prime is missing."),
        ("f(x) = 1/g(x) | f'(x) = -1/g(x)^2", "different", "g prime is missing"),
        ("h(x) = f(x)^2 + g(x)^2 | h'(x) = 2f(x) + 2g(x)", "different", "f prime and g prime are missing"),
        ("f(x) = x g(x) | f'(x) = 2g(x)", "different", "Not the derivative of f written above"),
        ("h(x) = f(x) g(x) | h'(x) = f'(x) g'(x)", "different", "Not the derivative of h written above"),
        ("h(x) = f(x)/g(x) | h'(x) = f'(x)/g'(x)", "different", "Not the derivative of h written above"),
        // f(x) with its brackets is said to change with x, unlike the r of a tank
        ("h(x) = f(x) g(x) | h'(x) = f(x) g'(x)", "different", "f prime is missing"),
        ("y = f(x) + g(x) | dy/dx = f'(x)", "different", "g prime is missing"),
        ("V(t) = pi r(t)^2 h(t) | V'(t) = pi r(t)^2 h'(t)", "different", "r prime is missing"),
        ("y = f(g(x)) | y' = f'(g(x))", "different", "g prime is missing"),
        ("y = f(g(x)) | y' = f'(x) g'(x)", "different", "Not the derivative of y written above"),
        ("V(t) = 4/3 pi r(t)^3 | V'(t) = 4pi r(t)^2", "different", "r prime is missing"),
        ("h(x) = f(x) + g(x) | h'(x) = f(x) + g(x)", "different", "Not the derivative of h written above"),
        ("V = 1/3 pi r^2 h | dV/dt = 2/3 pi r h", "different", ""),
        ("d/dx (f(x)^2) = 2f(x)", "different", "f prime is missing"),
        ("d/dt (r(t)^3) = 3r(t)^2", "different", "r prime is missing"),
    ]);
}

#[test]
fn a_rate_that_is_there_is_checked() {
    check(&[
        ("d/dx (x y) = y + x dy/dx", "same", "when y changes with x"),
        ("x y = 1 | d/dx (x y) = y + x dy/dx", "same", ""),
        ("x y = 1 | d/dx (x y) = y + x y'", "same", ""),
        ("x^2 + y^2 = 25 | d/dx (x^2 + y^2) = 2x + 2y dy/dx", "same", ""),
        ("A = pi r^2 | dA/dt = 2pi r dr/dt", "same", "Right: this is the derivative of A written above, when r changes with t."),
        ("V(r) = 4/3 pi r^3 | dV/dt = 4pi r^2 dr/dt", "same", ""),
        ("V = 1/3 pi r^2 h | dV/dt = 1/3 pi (2r h dr/dt + r^2 dh/dt)", "same", "when h and r change with t"),
        ("z = x^2 + y^2 | dz/dt = 2x dx/dt + 2y dy/dt", "same", ""),
        ("F = m a | dF/dt = m da/dt", "same", ""),
        ("y = u^3 | dy/dx = 3u^2 du/dx", "same", ""),
        ("f(x) = g(x)^2 | f'(x) = 2g(x) g'(x)", "same", "Right: this is the derivative of f written above, whatever function g is."),
        ("f(x) = x g(x) | f'(x) = g(x) + x g'(x)", "same", ""),
        ("h(x) = f(x)/g(x) | h'(x) = (f'(x) g(x) - f(x) g'(x))/g(x)^2", "same", ""),
        ("y = f(g(x)) | y' = f'(g(x)) g'(x)", "same", ""),
        ("y = f(x)^3 | dy/dx = 3f(x)^2 f'(x)", "same", ""),
        ("V(t) = 4/3 pi r(t)^3 | V'(t) = 4pi r(t)^2 r'(t)", "same", ""),
        ("V(t) = 4/3 pi r(t)^3 | V'(t) = 4pi r^2 dr/dt", "same", ""),
        ("d/dx [f(x) g(x)] = f'(x) g(x) + f(x) g'(x)", "same", ""),
        ("d/dx int_1^x f(t) dt = f(x)", "same", ""),
        ("h(x) = f(x) g(x) | h'(2) = f'(2) g(2) + f(2) g'(2)", "same", ""),
        // a letter that is a constant stays one
        ("y = m x + b | y' = m", "same", ""),
        ("y = x^2 + u | y' = 2x", "same", ""),
        ("s = v t | ds/dt = v", "same", ""),
        ("V = pi r^2 h | dV/dr = 2pi r h", "same", ""),
        ("P = P_0 e^(k t) | dP/dt = k P", "same", ""),
        ("f(x) = r | f'(x) = 0", "same", ""),
        ("y = C | dy/dx = 0", "same", ""),
        ("v = v_0 | dv/dt = 0", "same", ""),
    ]);
}

/// After an equation that ties x and y together, its derivative ties their rates together.
#[test]
fn both_sides_of_an_equation_are_differentiated() {
    const FOLLOWS: &str = "Right: this follows from the line above, when y changes with x.";
    check(&[
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0", "same", FOLLOWS),
        ("x^2 + y^2 = 25 | 2x + 2y y' = 0", "same", FOLLOWS),
        ("x^2 + y^2 = 25 | d/dx (x^2 + y^2) = d/dx (25)", "same", ""),
        ("x^2 + y^2 = 25 | d/dx (x^2 + y^2) = 0", "same", ""),
        ("x^2 + y^2 = 25 | d/dx (x^2 + y^2) = d/dx (25) | 2x + 2y dy/dx = 0", "same", FOLLOWS),
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0 | 2y dy/dx = -2x", "same", FOLLOWS),
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0 | 2y dy/dx = -2x | dy/dx = -x/y", "same", FOLLOWS),
        ("x^2 + y^2 = 25 | dy/dx = -x/y", "same", FOLLOWS),
        ("x^3 + y^3 = 6x y | 3x^2 + 3y^2 dy/dx = 6y + 6x dy/dx", "same", FOLLOWS),
        ("x^3 + y^3 = 6x y | 3x^2 + 3y^2 dy/dx = 6y + 6x dy/dx | dy/dx = (2y - x^2)/(y^2 - 2x)", "same", FOLLOWS),
        ("sin(x + y) = y^2 cos x | cos(x + y) (1 + y') = 2y y' cos x - y^2 sin x", "same", ""),
        // right only on the curve itself: 3x^2/(2y) is 3y/(2x) where y^2 is x^3
        ("y^2 = x^3 | dy/dx = 3y/(2x)", "same", ""),
        // wrong
        ("x^2 + y^2 = 25 | 2x + 2y = 0", "different", ""),
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 25", "different", "Not what follows from the line above"),
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0 | dy/dx = x/y", "different", "Not what follows from the line above"),
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0 | dy/dx = -y/x", "different", ""),
        ("x^3 + y^3 = 6x y | 3x^2 + 3y^2 dy/dx = 6y", "different", ""),
        ("x y = 1 | x dy/dx = 0", "different", ""),
        // how fast one side changes, when the other does
        ("x^2 + y^2 = 100 | 2x dx/dt + 2y dy/dt = 0", "same", "when x and y change with t"),
        ("z^2 = x^2 + y^2 | 2z dz/dt = 2x dx/dt + 2y dy/dt", "same", ""),
        ("z^2 = x^2 + y^2 | z dz/dt = x dx/dt + y dy/dt", "same", ""),
        ("x^2 + y^2 = 100 | 2x dx/dt + 2y dy/dt = 100", "different", ""),
        ("x^2 + y^2 = 100 | 2x dx/dt + 2y dy/dt = 0 | dy/dt = -x/y dx/dt", "same", ""),
        ("x^2 + y^2 = 100 | 2x dx/dt + 2y dy/dt = 0 | dy/dt = -y/x dx/dt", "different", ""),
        ("x^2 + y^2 = 100 | x = 6 | y = 8 | dx/dt = 3 | dy/dt = -9/4", "same", "With x = 6 and y = 8"),
        ("x^2 + y^2 = 100 | x = 6 | y = 8 | dx/dt = 3 | dy/dt = 9/4", "different", "With x = 6 and y = 8"),
        ("x^2 + y^2 = 100 | 2x dx/dt + 2y dy/dt = 0 | x = 6 | y = 8 | dx/dt = 3 | 2(6)(3) + 2(8) dy/dt = 0", "same", ""),
        ("x y = 12 | x = 3 | y = 4 | dy/dt = 3 | dx/dt = -9/4", "same", "With x = 3 and y = 4"),
        ("x y = 12 | x = 3 | y = 4 | dy/dt = 3 | dx/dt = -5/4", "different", "With x = 3 and y = 4"),
        ("x^2 + y^2 = 100 | 2x dx/dt + 2y dy/dt = 0 | x = 6 | y = 8 | dy/dt = 3 | dx/dt = 4", "different", "With x = 6 and y = 8"),
        ("x^2 + y^2 = 100 | dy/dt = 3 | x = 6 | y = 8 | dx/dt = 4", "different", "With x = 6 and y = 8"),
        // a slope that is the same number everywhere
        ("(x + y)^2 = 15 | dy/dx = -1", "same", FOLLOWS),
        ("(x + y)^2 = 15 | 2(x + y)(1 + dy/dx) = 0 | dy/dx = -1", "same", FOLLOWS),
        ("(x + y)^2 = 15 | dy/dx = 1", "different", "Not what follows from the line above: there dy/dx is minus 1."),
        ("z^2 = x^2 + y^2 | 2z dz/dt = 2x dx/dt + 2y dy/dt | 10 dz/dt = 22 | dz/dt = 2.2", "same", ""),
        ("z^2 = x^2 + y^2 | 2z dz/dt = 2x dx/dt + 2y dy/dt | 10 dz/dt = 22 | dz/dt = 22", "different", "there dz/dt is 2.2"),
        // where is the circle flat?
        ("x^2 + y^2 = 25 | dy/dx = 0", "alone", ""),
        // the rate of V is given, the rate of h is asked
        ("V = 1/12 pi h^3 | dV/dt = 1/4 pi h^2 dh/dt | dV/dt = 2 | h = 3 | dh/dt = 8/(9pi)", "same", "With h = 3"),
        ("V = 1/12 pi h^3 | dV/dt = 1/4 pi h^2 dh/dt | dV/dt = 2 | h = 3 | dh/dt = 9pi/8", "different", "With h = 3"),
        ("V = 1/12 pi h^3 | dV/dt = 1/4 pi h^2 dh/dt | dV/dt = 2 | h = 3 | 2 = 1/4 pi (3)^2 dh/dt", "same", "With h = 3"),
        ("A = pi r^2 | dA/dt = 6 | r = 2 | dr/dt = 3/(2pi)", "same", "With r = 2"),
        ("A = pi r^2 | dA/dt = 6 | 2pi r dr/dt = 6", "same", ""),
        ("A = pi r^2 | dA/dt = 6 | pi r dr/dt = 6", "different", ""),
        ("A = x y | dA/dx = 0 | y + x dy/dx = 0", "same", ""),
        ("V = 4/3 pi r^3 | dr/dt = 2 | r = 5 | dV/dt = 4pi (5)^2 (2)", "same", "With r = 5"),
        ("V = 4/3 pi r^3 | dr/dt = 2 | r = 5 | dV/dt = 100pi", "different", "With r = 5"),
        ("A = pi r^2 | dr/dt = 3 | dA/dt = 2pi r dr/dt", "same", ""),
        ("A = pi r^2 | dr/dt = 3 | dA/dt = 6pi r", "same", ""),
        ("V = 4/3 pi r^3 | dV/dt = 4pi r^2 dr/dt | dV/dt = 4pi (5)^2 (2) | dV/dt = 200pi", "same", ""),
        ("V = 4/3 pi r^3 | dV/dt = 4pi r^2 dr/dt | dV/dt = 4pi (5)^2 (2) | dV/dt = 100pi", "different", "314.159"),
    ]);
}

/// y'' has to fit the equation as y' does.
#[test]
fn second_derivatives_of_an_equation_are_checked() {
    const CIRCLE: &str = "x^2 + y^2 = 25 | 2x + 2y y' = 0";
    let after = |line: &str| format!("{CIRCLE} | {line}");
    let owned: Vec<(String, &str)> = [
        ("2 + 2(y')^2 + 2y y'' = 0", "same"),
        ("2 + 2(y')^2 + 2y y'' = 0 | y'' = -(1 + (y')^2)/y", "same"),
        ("2 + 2(y')^2 + 2y y'' = 0 | y'' = -25/y^3", "same"),
        ("2 + 2(y')^2 + 2y y'' = 0 | y' = -x/y", "same"),
        ("2 + 2y y'' = 0", "different"),
        ("2 + 2y' y'' = 0", "unsure"),
    ]
    .map(|(line, verdict)| (after(line), verdict))
    .to_vec();
    check(&owned.iter().map(|(lines, verdict)| (lines.as_str(), *verdict, "")).collect::<Vec<_>>());
    check(&[
        ("x^2 + y^2 = 25 | dy/dx = -x/y | d^2y/dx^2 = -(y - x dy/dx)/y^2", "same", ""),
        ("x^2 + y^2 = 25 | dy/dx = -x/y | d^2y/dx^2 = -(y - x(-x/y))/y^2", "same", ""),
        ("x^2 + y^2 = 25 | dy/dx = -x/y | d^2y/dx^2 = -(y^2 + x^2)/y^3", "same", ""),
        ("x^2 + y^2 = 25 | dy/dx = -x/y | d^2y/dx^2 = -25/y^3", "same", ""),
        ("x^2 + y^2 = 25 | y'' = -25/y^3", "same", ""),
        ("x^2 + y^2 = 25 | dy/dx = -x/y | d^2y/dx^2 = -(y + x dy/dx)/y^2", "different", ""),
        ("x^2 + y^2 = 25 | dy/dx = -x/y | d^2y/dx^2 = -(y^2 - x^2)/y^3", "different", ""),
        ("x y = 1 | y + x y' = 0 | 2y' + x y'' = 0", "same", ""),
        ("x y = 1 | y + x y' = 0 | y' + x y'' = 0", "different", ""),
        ("d/dx (x dy/dx) = dy/dx + x d^2y/dx^2", "same", ""),
        ("d/dx (x dy/dx) = dy/dx", "different", ""),
        ("y = x u | d^2y/dx^2 = 2 du/dx + x d^2u/dx^2", "same", ""),
        ("y = x u | d^2y/dx^2 = x d^2u/dx^2", "different", ""),
        ("h(x) = f(x)^2 | h''(x) = 2f'(x)^2 + 2f(x) f''(x)", "same", ""),
        ("h(x) = f(x)^2 | h''(x) = 2f(x) f''(x)", "different", ""),
    ]);
}

/// A box with a square bottom that has to hold 32: a longer side makes it lower.
#[test]
fn what_an_equation_ties_together_changes_together() {
    check(&[
        ("x^2 h = 32 | S = x^2 + 4x h | dS/dx = 2x - 128/x^2", "same", "Right: this follows from a line further up, when h changes with x."),
        ("V = x^2 h | V = 32 | S = x^2 + 4x h | dS/dx = 2x - 128/x^2", "same", "when h changes with x"),
        ("x^2 h = V | S = x^2 + 4x h | dS/dx = 2x - 4V/x^2", "same", ""),
        ("x^2 h = 32 | S = x^2 + 4x h | dS/dx = 2x + 4h + 4x dh/dx", "same", ""),
        ("x^2 h = 32 | S = x^2 + 4x h | dS/dx = 2x + 128/x^2", "different", "Not the derivative of S written above, when h changes with x."),
        ("x^2 h = 32 | S = x^2 + 4x h | dS/dx = 2x + 4h", "different", "h changes with x, and dh/dx is missing"),
        ("x^2 h = 32 | d/dx (x^2 h) = 2x h", "different", "dh/dx is missing"),
        ("A = x y | x + y = 10 | dA/dx = 10 + 2x", "different", ""),
        ("2l + 2w = 100 | A = l w | dA/dl = 50 - 2l", "same", ""),
        ("a + b = 10 | P = a b | dP/da = 10 - 2a", "same", ""),
        ("a + b = 10 | P = a b | dP/da = b", "different", ""),
        // at one moment it holds 8
        ("V = s^3 | V = 8 | dV/dt = 3s^2 ds/dt", "same", "Right: this is the derivative of V written above"),
        ("V = s^3 | V = 8 | dV/dt = 0", "different", "ds/dt is missing"),
        // the r of a circle stays
        ("x^2 + y^2 = r^2 | 2x + 2y dy/dx = 0", "same", "when y changes with x"),
        ("x^2 + y^2 = r^2 | d/dx (x^2 + y^2) = d/dx (r^2) | 2x + 2y dy/dx = 0", "same", ""),
        // the same thing said again, with what is known now
        ("a = dv/dt | v = ds/dt | a = d^2s/dt^2", "same", ""),
        ("v = ds/dt | a = dv/dt | a = d^2s/dt^2", "same", ""),
    ]);
}

/// dy/dx where a line above gives x: by t as y is, or by y itself.
#[test]
fn a_slope_over_a_letter_that_is_given() {
    const SOME: &str = "Right for some y, not for every y.";
    check(&[
        ("x = cos t | y = sin t | dy/dx = cos t/(-sin t)", "same", "Right: this is the derivative of y written above"),
        ("x = cos t | y = sin t | dy/dx = -cot t", "same", ""),
        ("x = t^2 | y = t^3 | dy/dx = (3t^2)/(2t)", "same", ""),
        ("x = t^2 | y = t^3 | dy/dx = (dy/dt)/(dx/dt)", "same", ""),
        ("x = t^2 | y = t^3 | dy/dx = 3t^2", "different", ""),
        ("x = t^2 | y = t^3 | d^2y/dx^2 = 3/(4t)", "same", ""),
        ("x = t^2 | y = t^3 | d^2y/dx^2 = 3", "different", ""),
        ("x = y^2 | dx/dy = 2y", "same", ""),
        ("x = y^2 | 1 = 2y dy/dx", "same", ""),
        ("x = y^2 | 1 = 2y dy/dx | dy/dx = 1/(2y)", "same", ""),
        ("x = y^2 | 1 = 2y dy/dx | dy/dx = 2y", "different", ""),
        ("x = y^2 | d^2y/dx^2 = -1/(4y^3)", "same", ""),
        ("x = sin y | 1 = cos y dy/dx", "same", ""),
        ("x = sin y | 1 = cos y dy/dx | dy/dx = 1/cos y", "same", ""),
        ("x = tan y | dx/dy = sec^2 y | dy/dx = 1/(sec^2 y)", "same", ""),
        ("x = tan y | dy/dx = 1/(1 + x^2)", "same", ""),
        // the root is cos y only where cos y is not negative, as it is for y = arcsin x
        ("x = sin y | 1 = cos y dy/dx | dy/dx = 1/cos y | dy/dx = 1/sqrt(1 - x^2)", "same", SOME),
        ("sin y = x | cos y dy/dx = 1 | dy/dx = 1/cos y | dy/dx = 1/sqrt(1 - x^2)", "same", SOME),
        ("cos y = x | -sin y dy/dx = 1 | dy/dx = -1/sqrt(1 - x^2)", "same", SOME),
        ("sin y = x | cos y dy/dx = 1 | dy/dx = 1/sqrt(1 + x^2)", "different", ""),
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0 | dy/dx = -x/sqrt(25 - x^2)", "same", SOME),
        // y = 0 is on this curve, and there the wrong line holds: nobody means that
        ("sin(y + x) = sin x | -3 dy/dx cos(x + y) + 3cos(y + x) = 3cos x", "different", ""),
    ]);
}

/// Nobody means a negative radius: r = sqrt(A/pi) is right, and what it leaves out is said. But x
/// may well be negative, and there the -6 is missing.
#[test]
fn sizes_are_positive() {
    const POSITIVE: &str = "Right for positive numbers, not for all.";
    check(&[
        ("A = pi r^2 | r = sqrt(A/pi)", "same", "Right for positive numbers, not for all. At r = minus 1.3 the left side is minus 1.3 and the right side is 1.3."),
        ("A = pi r^2 | r = sqrt(A/2)", "different", ""),
        ("E = 1/2 m v^2 | v = sqrt(2E/m)", "same", POSITIVE),
        ("v^2 = 2g h | v = sqrt(2g h)", "same", POSITIVE),
        ("v^2 = 2g h | v = sqrt(g h)", "different", ""),
        ("A = s^2 | P = 4s | P = 4sqrt(A)", "same", POSITIVE),
        ("A = s^2 | P = 4s | P = 2sqrt(A)", "different", ""),
        ("T = 2pi sqrt(L/g) | dT/dL = pi/sqrt(L g)", "same", POSITIVE),
        ("T = 2pi sqrt(L/g) | dT/dL = pi/sqrt(g)", "different", "Not the derivative of T written above."),
        ("v = sqrt(2g h) | dv/dh = g/sqrt(2g h) | dv/dh = sqrt(g/(2h))", "same", POSITIVE),
        ("v = sqrt(G M/r) | T = 2pi r/v | T = 2pi sqrt(r^3/(G M))", "same", POSITIVE),
        ("1/2 k A^2 = 1/2 m v^2 + 1/2 k x^2 | v^2 = k/m (A^2 - x^2) | v = sqrt(k/m (A^2 - x^2))", "same", POSITIVE),
        ("r^2 = 36 | r = 6", "same", "Right for positive numbers, not for all. The line above has r = minus 6, which is missing here."),
        ("r^2 = 36 | r = 5", "different", ""),
        ("r^2 = 2r | r = 2", "same", POSITIVE),
        ("r^2 < 9 | r < 3", "same", POSITIVE),
        ("sqrt(a^2 b) | a sqrt(b)", "same", POSITIVE),
        ("int 1/sqrt(a^2 - x^2) dx = arcsin(x/a)", "same", POSITIVE),
        ("int 1/sqrt(a^2 - x^2) dx = arcsin(a x)", "different", ""),
        ("sqrt(a^2 + b^2) | a + b", "different", ""),
        // solved for x or t, those are sizes too, from there on
        ("V = x^2 h | x = sqrt(V/h)", "same", POSITIVE),
        ("h = 1/2 g t^2 | t = sqrt(2h/g)", "same", POSITIVE),
        ("h = 1/2 g t^2 | t = sqrt(h/g)", "different", ""),
        ("h = 1/2 g t^2 | t = sqrt(2h/g) | v = g t | v = g sqrt(2h/g) | v = sqrt(2g h)", "same", POSITIVE),
        ("y = x^2 | x = sqrt(y)", "different", ""),
        // the side x of a square, once the line has only its area
        ("A = x^2 | P = 4x | P = 4 sqrt(A)", "same", POSITIVE),
        ("A = x^2 | P = 4x | P = 2 sqrt(A)", "different", ""),
        ("A = x^2 | A = 36 | x = 6", "same", "Right for positive numbers, not for all. The line above has x = minus 6, which is missing here."),
        ("A = x^2 | A = 36 | x = 18", "different", ""),
        ("y = x^2 | y = 36 | x = 6", "different", "x = minus 6, which is missing here"),
        ("f = x^2 - 9 | f = 0 | x = 3", "different", "x = minus 3, which is missing here"),
        // and where a size is to be as small as it can be
        ("S = x + 100/x | dS/dx = 1 - 100/x^2 | dS/dx = 0 | x = 10", "same", "Right for positive numbers, not for all. The line above has x = minus 10, which is missing here."),
        ("S(x) = x + 100/x | S'(x) = 1 - 100/x^2 | S'(x) = 0 | x = 10", "same", POSITIVE),
        ("S = x + 100/x | S'(x) = 1 - 100/x^2 | S'(x) = 0 | x = 10", "same", POSITIVE),
        ("S = x + 100/x | S' = 1 - 100/x^2 | 1 - 100/x^2 = 0 | x = 10", "same", POSITIVE),
        ("S = x + 100/x | S' = 1 - 100/x^2 | 1 = 100/x^2 | x^2 = 100 | x = 10", "same", POSITIVE),
        ("s(t) = t^3 - 12t | s'(t) = 3t^2 - 12 | 3t^2 - 12 = 0 | t = 2", "same", POSITIVE),
        ("f(x) = x + 100/x | f'(x) = 1 - 100/x^2 | 1 - 100/x^2 = 0 | x = 10", "different", "x = minus 10, which is missing here"),
        ("f(x) = x^4 - 6x^2 | f'(x) = 4x^3 - 12x | f''(x) = 12x^2 - 12 | f''(x) = 0 | x = 1", "different", "x = minus 1, which is missing here"),
        ("x^2 = 100 | x = 10 | S = x + 100/x | S' = 1 - 100/x^2", "same", ""),
        ("S(x) = x + 100/x | S'(x) = 1 - 100/x^2 | S'(x) = 0 | x = -10", "different", ""),
        ("S(x) = x + 100/x | S'(x) = 1 - 100/x^2 | S'(x) = 0 | x = 20", "different", ""),
        ("f(x) = x + 100/x | f'(x) = 1 - 100/x^2 | f'(x) = 0 | x = 10", "different", "x = minus 10, which is missing here"),
        ("V(x) = x(60 - 2x)^2 | V'(x) = 0 | x = 10", "different", "x = 30, which is missing here"),
        // (with four letters most numbers tried gave the roots no value)
        ("F = G M m/r^2 | r = (sqrt(G) sqrt(M) sqrt(m))/sqrt(F)", "same", POSITIVE),
        ("F = G M m/r^2 | r = -(sqrt(G) sqrt(M) sqrt(m))/sqrt(F)", "different", ""),
        // both negative is what nobody thinks of; one of them may be
        ("y/(2sqrt(x y)) | sqrt(y/x)/2", "same", POSITIVE),
        ("sqrt(x^2 y) | x sqrt(y)", "different", ""),
        ("sqrt(x^2) | x", "different", ""),
        ("x^2 = 36 | x = 6", "different", "which is missing here"),
        // k is what is asked for here, and no size
        ("int_0^k 2x dx = 9 | k^2 = 9 | k = 3", "different", "which is missing here"),
        ("sqrt(a^2) = a", "different", ""),
        ("x^2 < 9 | x < 3", "different", ""),
    ]);
}

/// After V = pi r^2 h the work goes on with V in it: then V is one number, and h changes with r.
#[test]
fn a_named_size_may_stay_as_it_is() {
    check(&[
        ("S = 2pi r^2 + 2pi r h | V = pi r^2 h | h = V/(pi r^2) | S = 2pi r^2 + 2V/r | dS/dr = 4pi r - 2V/r^2", "same", "With V constant: this is the derivative of S written above."),
        ("S = 2pi r^2 + 2pi r h | V = pi r^2 h | h = V/(pi r^2) | S = 2pi r^2 + 2V/r | dS/dr = 4pi r + 2V/r^2", "different", "With V constant: not the derivative of S written above."),
        ("V = x^2 h | S = x^2 + 4x h | dS/dx = 2x - 4V/x^2", "same", "With V constant: this follows from a line further up, when h changes with x."),
        ("V = x^2 h | S = x^2 + 4x h | S = x^2 + 4V/x | dS/dx = 2x + 4V/x^2", "unsure", "with V constant it is not right"),
        ("V = x^2 h | S = x^2 + 4x h | dS/dx = 2x + 4h", "same", "Right: this is the derivative of S written above."),
        ("V = x^2 h | dV/dx = 2x h", "same", "Right: this is the derivative of V written above."),
        ("A = x y | P = 2x + 2y | y = A/x | P = 2x + 2A/x", "same", ""),
        ("A = x y | P = 2x + 2y | y = A/x | P = 2x + 2A/x | dP/dx = 2 - 2A/x^2", "same", "With A constant"),
        ("A = x y | P = 2x + 2y | y = A/x | P = 2x + 2A/x | P' = 2 - 2A/x^2 | 2 - 2A/x^2 = 0", "alone", "With A constant: an equation with A and x in it"),
        ("A = x y | P = 2x + 2y | y = A/x | P = 2x + 2A/x | P' = 2 - 2A/x^2 | 2 - 2A/x^2 = 0 | x^2 = A", "same", "With A constant"),
        ("A = x y | P = 2x + 2y | y = A/x | P = 2x + 2A/x | P' = 2 - 2A/x^2 | 2 - 2A/x^2 = 0 | x^2 = 2A", "different", ""),
        ("F = m a | a = F/m | da/dm = -F/m^2", "same", "With F constant"),
        ("F = m a | a = F/m | da/dm = F/m^2", "different", ""),
        ("F = m a | da/dm = -F/m^2", "same", "With F constant"),
        ("F = m a | da/dm = -a/m", "same", "With F constant"),
        ("P = n R T/V | V = n R T/P | dV/dT = n R/P", "same", "With P constant"),
        ("P = 2l + 2w | l = P/2 - w | dl/dw = -1", "same", "With P constant"),
        ("p = m v | F = (m v^2)/r | dp/dv = -(F r)/v^2", "same", "With F constant"),
        // what stays constant matters for a derivative only
        ("I = V/R | P = V I | P = I^2 R", "same", "Same as the line above."),
        ("I = V/R | P = V I | P = I^2/R", "different", ""),
        ("p = m v | E = 1/2 m v^2 | E = 1/2 p v", "same", "Same as the line above."),
        ("p = m v | E = 1/2 m v^2 | E = p^2/m", "different", ""),
        // the line with F says nothing more once m is given by it
        ("F = (m v^2)/r | p = m v | m = (F r)/v^2 | p = (F r)/v | dp/dv = -(F r)/v^2", "same", "With F constant: this is the derivative of p written above."),
        // (this one is m, the derivative of m v: the other way to mean it)
        ("F = (m v^2)/r | p = m v | m = (F r)/v^2 | p = (F r)/v | dp/dv = (F r)/v^2", "unsure", "with F constant it is not right"),
        ("F = (m v^2)/r | p = m v | m = (F r)/v^2 | p = (F r)/v | dp/dv = (F r)/v", "different", ""),
        // nothing is constant that the derivative goes over
        ("K = 1/2 m v^2 | v = sqrt(2K/m) | dv/dK = 2/sqrt(2m K)", "different", "Not the derivative of v written above"),
        ("K = 1/2 m v^2 | v = sqrt(2K/m) | dv/dK = 1/(m v)", "same", "Right: this is the derivative of v written above."),
        // (it is a letter of its own there, that l is given by)
        ("A = l w | l = A/w | dl/dA = 1/w", "same", "Right: this is the derivative of l written above."),
        ("A = l w | l = A/w | dl/dA = 1/w^2", "different", "Not the derivative of l written above."),
        ("A = x y | y = A/x | dy/dA = 1/x", "same", "Right: this is the derivative of y written above."),
        ("P = F/A | A = F/P | dA/dP = -F/P^2", "same", "Right: this is the derivative of A written above."),
        ("p = m v | m = p/v | dm/dp = 1/v", "same", "Right: this is the derivative of m written above."),
        ("V = pi r^2 h | r = sqrt(V/(pi h)) | dr/dV = 1/(2 pi r h)", "same", "Right: this is the derivative of r written above."),
        // V^2 with V constant would have no derivative to speak of
        ("V = pi r^2 h | z = V^2 | dz/dr = 4V^2/r", "same", "Right: this is the derivative of z written above."),
        ("P = 2l + 2w | l = P/2 - w | dl/dw = 0", "different", "With P constant"),
        ("P V = n R T | V = n R T/P | dV/dP = -n R T/P^2", "same", "Right: this is the derivative of V written above."),
        ("P V = n R T | V = n R T/P | dV/dP = -V/P", "same", ""),
        ("P V = n R T | V = n R T/P | dV/dP = V/P", "different", ""),
        ("I = V/R | P = I^2 R | dP/dR = -V^2/R^2", "same", "Right: this is the derivative of P written above."),
        ("I = V/R | P = I^2 R | dP/dR = I^2", "same", "With I constant"),
        // u with a k in it is no size: the chain rule was forgotten
        ("u = k x + 1 | y = x u^3 | dy/dx = u^3 + 3k x u^2", "same", "Right: this is the derivative of y written above."),
        ("u = k x + 1 | y = x u^3 | dy/dx = u^3", "different", ""),
        ("r = k x + 1 | y = x r^3 | dy/dx = r^3", "different", ""),
        ("r = k x + 1 | y = x r^3 | dy/dx = r^3 + 3k x r^2", "same", "Right: this is the derivative of y written above."),
        ("z = x y | w = z^2 + x | dw/dx = 1", "unsure", "If a number was put in for y and dy/dx"),
        ("A = l w | z = A^2 | dz/dl = 2A w", "same", "Right: this is the derivative of z written above."),
        ("A = x y | w = A^2 | dw/dx = 2A y", "unsure", "It is right only if y does not change with x."),
        ("p = m v | E = p^2/(2m) | dE/dm = -p^2/(2m^2)", "same", "With p constant"),
        ("p = m v | E = p^2/(2m) | dE/dm = p^2/(2m^2)", "unsure", "with p constant it is not right"),
        ("p = m v | E = p^2/(2m) | dE/dm = p^2/m^2", "different", ""),
        // but not what the derivative is taken of
        ("y = m + t | d/dt (y) = 0", "different", ""),
        ("A = x y | d/dx (A) = 0", "unsure", "If a number was put in for y and dy/dx"),
        ("S = 2pi r^2 + 2pi r h | V = pi r^2 h | d/dr (2pi r^2 + 2V/r) = 4pi r - 2V/r^2", "same", "With V constant"),
        // written with p, it is over p
        ("E = 1/2 m v^2 | p = m v | E = p^2/(2m) | dE/dp = p/m", "same", "Right: this is the derivative of E written above."),
        ("E = 1/2 m v^2 | p = m v | E = p^2/(2m) | dE/dp = v", "same", ""),
        ("E = 1/2 m v^2 | p = m v | E = p^2/(2m) | dE/dp = 2p/m", "different", ""),
    ]);
}

/// The derivative of a product is not the product of the derivatives, whatever b and h are.
#[test]
fn rates_are_not_multiplied() {
    check(&[
        ("A = 1/2 b h | dA/dt = 1/2 db/dt dh/dt", "different", "Not the derivative of A written above, when b and h change with t."),
        ("A = b h | dA/dt = b dh/dt + h db/dt", "same", ""),
        ("V = pi r^2 h | dV/dt = 40pi dr/dt + 16pi dh/dt", "unsure", "If a number was put in for h and r"),
    ]);
}

/// After x = 3 sin theta, theta is what arcsin(x/3) gives, and its cosine is not negative.
#[test]
fn the_angle_of_a_substitution_is_small() {
    const SOME: &str = "Right for some theta, not for every theta.";
    check(&[
        ("x = 3sin theta | sqrt(9 - x^2) | sqrt(9 - 9sin^2 theta) | 3cos theta", "same", SOME),
        ("x = 3sin theta | sqrt(9 - x^2) | 3sin theta", "different", ""),
        ("x = a sin theta | sqrt(a^2 - x^2) | a cos theta", "same", SOME),
        ("x = 2tan theta | sqrt(x^2 + 4) | 2sec theta", "same", SOME),
        ("x = 2tan theta | sqrt(x^2 + 4) | 2tan theta", "different", ""),
        ("x = 3sin theta | int sqrt(9 - x^2) dx = int 9cos^2 theta dtheta", "same", SOME),
        ("y = sin x | y' = sqrt(1 - sin^2 x)", "different", ""),
    ]);
}

/// What the check cannot know it says, and it calls nothing wrong for it.
#[test]
fn a_rate_put_in_without_saying_so() {
    check(&[
        ("A = pi r^2 | dA/dt = 2pi r (3)", "unsure", "It is right if dr/dt is 3, which no line above says"),
        ("V = pi r^2 h | dV/dt = pi r^2 dh/dt", "unsure", "It is right only if r does not change with t"),
        ("V = 1/3 pi r^2 h | dV/dt = 1/3 pi (2r(3) h + r^2 (2))", "unsure", "It is right if dh/dt is 2 and dr/dt is 3, which no line above says"),
        ("h(x) = f(x) + g(x) | h'(x) = 5", "unsure", "If a number was put in for f prime and g prime"),
        ("h(x) = f(x) g(x) | h'(x) = 2x g(x) + 3x^2 f(x)", "unsure", "If a number was put in for f prime and g prime"),
        ("d/dx (x y) = y", "unsure", "It is right only if y does not change with x"),
        ("d/dx (r^2) = 0", "unsure", "It is right only if r does not change with x"),
        ("A = x y | dA/dx = y", "unsure", "It is right only if y does not change with x"),
        ("V = 4/3 pi r^3 | dV/dt = 4pi (5)^2 (2)", "unsure", "If a number was put in"),
        ("V = 4/3 pi r^3 | dV/dt = 4pi (5)^2 dr/dt", "unsure", "It is right if r is 5, which no line above says"),
        ("x^2 + y^2 = 100 | 2(6)(3) + 2(8) dy/dt = 0", "unsure", ""),
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0 | 2(3) + 2(4) dy/dx = 0", "unsure", ""),
        ("h(x) = f(x) g(x) | h'(x) = 2x g(x) + f(x) g'(x)", "unsure", ""),
        ("h(x) = f(x) g(x) | h'(2) = 3(4) + 5(6)", "unsure", ""),
        ("C = 2pi r | dC/dt = 2pi dr/dt | dC/dt = 2pi (3)", "unsure", "If a number was put in for dr/dt, write it on a line above."),
        ("x y = 21 | y + x dy/dx = 0 | y + x = 0", "unsure", "No line above says what dy/dx is."),
        ("x y = 21 | y + x y' = 0 | y + x = 0", "unsure", "No line above says what y prime is."),
        // the square of a slope, or a second derivative?
        ("x^2 + y^2 = 25 | 2x + 2y dy/dx = 0 | 2 + 2 dy/dx^2 + 2y d^2y/dx^2 = 0", "unsure", "dy/dx^2 can be read in two ways. Write (dy/dx)^2 for the square of dy/dx, or d^2y/dx^2 for the second derivative."),
        ("y = x^3 | d^2y/dx = 6x", "unsure", "Write d^2y/dx^2 for the second derivative."),
        ("s = t^3 | ds/dt^2 = 6t", "unsure", "Write (ds/dt)^2 for the square of ds/dt, or d^2s/dt^2 for the second derivative."),
        ("v(t) = 3t^2 | v'(t) = a(t)", "unsure", ""),
        ("d/dx (x^2 + y^2) = 0", "unsure", ""),
        // given, not claimed
        ("y' = 2y", "unsure", ""),
        ("dP/dt = k P", "unsure", ""),
        ("2x + 2y dy/dx = 0", "unsure", ""),
        ("F'(x) = f(x) | G'(x) = f(x) | F(x) = G(x) + C", "unsure", ""),
        ("z^2 = x^2 + y^2 | dz/dt = 3", "alone", ""),
        // the way back from a derivative is not a step of algebra
        ("P'(t) = k P(t) | P(t) = P(0) e^(k t)", "unsure", ""),
    ]);
}

#[test]
fn a_limit_that_goes_two_ways_does_not_exist() {
    check(&[
        ("lim_(x->0^+) 1/x = inf", "same", ""),
        ("lim_(x->0) 1/x^2 = inf", "same", ""),
        ("lim_(x->0) 1/x = inf", "different", "has no value"),
        ("lim_(x->pi/2) tan x = inf", "different", "has no value"),
        ("lim_(x->0) abs(x)/x = 1", "different", "has no value"),
        ("f(x) = 3x + 5 | f'(x) = lim_(h->0) (3(x + h) + 5 - 3x + 5)/h", "different", "has no value"),
        ("lim_(h->0) (abs(x + h) - abs(x))/h = abs(x)/x", "same", ""),
    ]);
}

/// sin x (cos x - 1) was the sine of all of it. On paper, and in MathCAT's words, it is sin x times
/// the brackets. (Typed; what it means; what it does not mean.)
#[test]
fn what_a_function_without_brackets_takes() {
    let meant = [
        ("sin x (cos x - 1)", "(sin x)(cos x - 1)", "sin(x (cos x - 1))"),
        ("2 sin x (cos x)", "2 (sin x)(cos x)", "2 sin(x cos x)"),
        ("ln x (x^2 + 1)", "(ln x)(x^2 + 1)", "ln(x (x^2 + 1))"),
        ("cos 2x (2)", "2 cos(2x)", "cos(4x)"),
        ("cos x^2 (2x)", "(cos(x^2)) 2x", "cos(2x^3)"),
        ("cos x^2 2x", "(cos(x^2)) 2x", "cos(2x^3)"),
        ("sin^2 x (cos x)", "(sin(x))^2 cos x", "(sin(x cos x))^2"),
        ("sin theta (1 + cos theta)", "(sin theta)(1 + cos theta)", "sin(theta (1 + cos theta))"),
        ("log_2 x (x + 1)", "(log_2(x)) (x + 1)", "log_2(x (x + 1))"),
        ("sin x [x + 1]", "(sin x)(x + 1)", "sin(x (x + 1))"),
        ("sin x e^x", "(sin x) e^x", "sin(x e^x)"),
        ("cos x e^(sin x)", "e^(sin(x)) cos(x)", "cos(x e^(sin x))"),
        ("ln x sqrt(x)", "sqrt(x) ln(x)", "ln(x sqrt(x))"),
        ("sin x |x|", "|x| sin(x)", "sin(x |x|)"),
        ("sin x 2", "2 sin(x)", "sin(2x)"),
        ("1/sin x (cos x)", "(cos x)/(sin x)", "1/(sin(x) cos(x))"),
        ("sin A (1 + cos A)", "(sin A)(1 + cos A)", "sin(A (1 + cos A))"),
        ("cos 2(x + 1) (2)", "2 cos(2x + 2)", "cos(4x + 4)"),
        ("ln sin x (cos x)", "ln(sin(x)) cos(x)", "ln(sin(x) cos(x))"),
        // a number, pi or a constant is not the whole of it yet
        ("sin 2(x + 1)", "sin(2x + 2)", "(sin 2)(x + 1)"),
        ("sin pi(x - 1)", "sin(pi x - pi)", "(sin pi)(x - 1)"),
        ("a sin b(x - c)", "a sin(b x - b c)", "a (sin b)(x - c)"),
        ("A sin B(x - C)", "A sin(B x - B C)", "A (sin B)(x - C)"),
        ("sin 2 sqrt(x)", "sin(2 sqrt(x))", "(sin 2) sqrt(x)"),
        ("ln 2e^x", "ln(2 e^x)", "(ln 2) e^x"),
        ("cos n pi x", "cos(n pi x)", "(cos(n pi)) x"),
        ("sin 2x y", "sin(2 x y)", "(sin(2x)) y"),
        ("sin sqrt(2) t", "sin(t sqrt(2))", "(sin(sqrt(2))) t"),
    ];
    let wrong: Vec<String> = meant
        .iter()
        .filter_map(|(typed, is, is_not)| {
            let (right, other) = (verdict(&format!("{typed} | {is}")), verdict(&format!("{typed} | {is_not}")));
            ((right.0, other.0) != ("same", "different")).then(|| format!("{typed}\n   {} as {is}: {}\n   {} as {is_not}: {}", right.0, right.1, other.0, other.1))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), meant.len(), wrong.join("\n"));
}

/// The derivative by its definition, with Delta x for h: F9 took Delta for a number and x for x.
#[test]
fn delta_x_is_one_letter() {
    check(&[
        ("lim_(Delta x->0) (2x + Delta x) = 2x", "same", ""),
        ("lim_(Delta x->0) ((x + Delta x)^2 - x^2)/(Delta x) = 2x", "same", ""),
        ("lim_(Delta x->0) ((x + Delta x)^2 - x^2)/(Delta x) = 0", "alone", "its two sides are equal only at x = 0"),
        ("lim_(Delta x->0) ((x + Delta x)^2 - x^2)/(Delta x) = 2", "alone", "its two sides are equal only at x = 1"),
        ("lim_(Delta x->0) ((x + Delta x)^2 - x^2)/(Delta x) | = 0", "different", ""),
        ("lim_(Delta x->0) (2x Delta x + (Delta x)^2)/(Delta x) | = lim_(Delta x->0) (2x + Delta x) | = 2x", "same", ""),
        ("lim_(Delta t->0) ((t + Delta t)^2 - t^2)/Delta t = 2t", "same", ""),
        ("f(x) = x^2 | f'(x) = lim_(Delta x->0) ((x + Delta x)^2 - x^2)/Delta x", "same", "Right: this is the derivative of f written above."),
        ("f(x) = x^3 | f'(x) = lim_(Delta x->0) (f(x + Delta x) - f(x))/Delta x", "same", ""),
        ("f(x) = x^3 | f'(x) = lim_(Delta x->0) (f(x + Delta x) - f(x))/(2 Delta x)", "different", ""),
        ("f(x) = 3x + 1 | (f(x + Delta x) - f(x))/Delta x | 3", "same", ""),
        ("f(x) = 3x + 1 | (f(x + Delta x) - f(x))/Delta x | 3 + Delta x", "different", "Delta x ="),
        // Delta x^2 is the square of Delta x
        ("(x + Delta x)^2 - x^2 | 2x Delta x + Delta x^2", "same", ""),
        ("(x + Delta x)^2 - x^2 | x Delta x + Delta x^2", "different", ""),
        // and it goes to 0 from both sides
        ("sqrt((Delta x)^2)/Delta x | 1", "different", "Delta x = minus"),
        ("lim_(Delta x->0) |Delta x|/Delta x = 1", "different", "has no value"),
        ("v = Delta s/Delta t | v Delta t = Delta s", "same", ""),
        ("y = x^2 | Delta y = (x + Delta x)^2 - x^2 | Delta y = 2x Delta x + (Delta x)^2", "same", ""),
    ]);
}

/// "x = 2 or x = -2" is a list of answers, and "x < -1 or x > 1" how an inequality ends.
#[test]
fn or_and_and_between_answers() {
    check(&[
        ("x^2 = 4 | x = 2 or x = -2", "same", ""),
        ("x^2 = 4 | x = 2 and x = -2", "same", ""),
        ("x^2 = 4 | x = 2 or x = 3", "different", "x = 3"),
        ("(x - 1)(x + 2) = 0 | x - 1 = 0 or x + 2 = 0 | x = 1 or x = -2", "same", ""),
        ("(x - 1)(x + 2) = 4 | x - 1 = 4 or x + 2 = 4", "different", ""),
        ("|x - 2| = 5 | x - 2 = 5 or x - 2 = -5", "same", ""),
        ("x = 3 and y = 4", "alone", "gives values to x and y"),
        ("x^2 > 4 | x < -2 or x > 2", "same", ""),
        ("x^2 > 4 | x > 2", "different", ""),
        ("x^2 > 4 | x > -2 or x < 2", "different", ""),
        ("x^2 < 4 | x > -2 and x < 2", "same", ""),
        ("x^2 < 4 | x > -2 or x < 2", "different", ""),
        ("x^2 >= 4 | x < -2 or x >= 2", "different", "x = minus 2"),
        ("x < -2 or x > 2 | |x| > 2", "same", ""),
        ("f'(x) = 3x^2 - 3 | f'(x) > 0 | x < -1 or x > 1", "same", ""),
        ("f'(x) = 3x^2 - 3 | f'(x) > 0 | x < -1 or x > 2", "different", ""),
        ("x^2 (x - 3) >= 0 | x = 0 or x >= 3", "same", ""),
        ("x^2 (x - 3) >= 0 | x >= 3", "different", "x = 0"),
        ("(x^2 - 1)(x^2 - 9) < 0 | -3 < x < -1 or 1 < x < 3", "same", ""),
        ("1/x > 1 | x > 0 and x < 1", "same", ""),
        // these are not answers
        ("p or q", "unsure", "\"or\""),
    ]);
}

/// 3x^2 - 3 = 0 has the solutions 1 and -1, and on [0, 2] only 1 counts.
#[test]
fn an_interval_further_up_leaves_solutions_out() {
    let f = "f(x) = x^3 - 3x on [0, 2] | f'(x) = 3x^2 - 3 | ";
    let s = "s(t) = t^3 - 3t, 0 <= t <= 2 | s'(t) = 3t^2 - 3 | ";
    check(&[
        (&format!("{f}3x^2 - 3 = 0 | x = 1"), "same", "x = minus 1 is left out, and it is not between 0 and 2."),
        (&format!("{f}f'(x) = 0 | x = 1"), "same", "x = minus 1 is left out"),
        (&format!("{f}3x^2 - 3 = 0 | x^2 = 1 | x = 1"), "same", ""),
        (&format!("{f}3x^2 - 3 = 0 | x = 1, x = -1"), "same", ""),
        (&format!("{f}3x^2 - 3 = 0 | x = -1"), "different", "x = 1, which is missing here"),
        (&format!("{f}3x^2 - 3 = 0 | x = 2"), "different", ""),
        (&format!("{f}f'(x) > 0 | x > 1"), "same", ""),
        (&format!("{s}3t^2 - 3 = 0 | t = 1"), "same", "t = minus 1 is left out"),
        ("0 <= x <= 2 | x^2 = 1 | x = 1", "same", ""),
        ("x > 0 | x^2 = 9 | x = 3", "same", "x = minus 3 is left out"),
        ("x >= 0 | x^2 = 3x | x = 3", "different", "x = 0"),
        ("x > 0 | x^2 = 3x | x = 3", "same", "x = 0 is left out"),
        ("x != 0 | x^2 = 3x | x = 3", "same", "x = 0 is left out"),
        ("0 <= t <= 2 | t^2 = 1 | t = 1", "same", ""),
        ("x > 0 | x^2 > 9 | x > 3", "same", ""),
        ("x > 0 | x^2 > 9 | x > 2", "different", ""),
        ("x > 0 | sqrt(x^2) | x", "same", ""),
        // it holds for v as for s
        ("s(t) = t^3 - 3t, 0 <= t <= 2 | v(t) = 3t^2 - 3 | 3t^2 - 3 = 0 | t = 1", "same", "t = minus 1 is left out, and it is not between 0 and 2."),
        // without one all of them count, and x > 2 is only the answer to 2x > 4
        ("x^2 = 9 | x = 3", "different", ""),
        ("2x > 4 | x > 2 | x^2 = 9 | x = 3", "different", ""),
    ]);
}

/// sin x = 1/2 has solutions without end. The answers are those of one turn, or of the interval, or
/// they have an n in them.
#[test]
fn answers_to_an_equation_with_sine() {
    let f = "f(x) = x + 2 cos x on [0, 2pi] | f'(x) = 1 - 2 sin x | ";
    check(&[
        // all those of one turn
        ("sin x = 1/2 | x = pi/6, x = 5pi/6", "same", "Same solutions as the line above from 0 to 2 pi: x = 0.523599 and x = 2.61799. There are more outside that."),
        ("sin x = 1/2 | x = pi/6 or x = 5pi/6", "same", "from 0 to 2 pi"),
        ("cos x = 1/2 | x = pi/3, x = -pi/3", "same", "from minus pi to pi"),
        ("cos x = 1/2 | x = +-pi/3", "same", "from minus pi to pi"),
        ("cos x = 1/2 | x = pi/3, x = 5pi/3", "same", "from 0 to 2 pi"),
        ("sin x = 0 | x = 0, x = pi, x = 2pi", "same", "from 0 to 2 pi"),
        ("sin x = 0 | x = 0, x = pi", "same", "x = 6.28319, at the end, is one too."),
        ("tan x = 1 | x = pi/4, x = 5pi/4", "same", ""),
        ("x sin x = 0 | x = 0, x = pi, x = 2pi", "same", ""),
        ("cos x (2 sin x - 1) = 0 | cos x = 0 or sin x = 1/2 | x = pi/2, x = 3pi/2, x = pi/6, x = 5pi/6", "same", ""),
        ("cos^2 x = 1/2 | cos x = +-1/sqrt(2) | x = pi/4, x = 3pi/4, x = 5pi/4, x = 7pi/4", "same", ""),
        ("cos x = 1/3 | x = arccos(1/3), x = 2pi - arccos(1/3)", "same", "from 0 to 2 pi"),
        // some of them: whether that is right hangs on the interval
        ("sin x = 1/2 | x = pi/6", "unsure", "x = 0.523599 is a solution, but not the only one: from 0 to 2 pi the line above has x = 2.61799 too."),
        ("tan x = 1 | x = pi/4", "unsure", "x = 3.92699"),
        ("sin x = 0 | x = 0", "unsure", "x = 3.14159 and x = 6.28319"),
        ("sin^2 x = 1/4 | x = pi/6, x = 5pi/6", "unsure", "are solutions, but not the only ones"),
        // one between them is forgotten, or one is wrong
        ("sin x = 0 | x = 0, x = 2pi", "different", "The line above has x = 3.14159, which is missing here."),
        ("sin x = 1/2 | x = pi/6, x = 7pi/6", "different", "This line has x = 3.66519, which the line above does not; and from 0 to 2 pi the line above has x = 2.61799, which is missing here."),
        ("sin x = 1/2 | x = pi/3", "different", ""),
        ("cos x = 1/2 | x = pi/6, x = -pi/6", "different", ""),
        // the interval is given
        ("0 <= x <= 2pi | sin x = 1/2 | x = pi/6, x = 5pi/6", "same", "Same solutions as the line above from 0 to 2 pi: x = 0.523599 and x = 2.61799."),
        ("0 <= x <= 2pi | sin x = 1/2 | x = pi/6", "different", "From 0 to 2 pi the line above has x = 2.61799, which is missing here."),
        ("0 <= x <= pi/2 | sin x = 1/2 | x = pi/6", "same", "from 0 to pi over 2"),
        ("0 <= x <= 2pi | sin x = 0 | x = 0, x = pi", "different", "x = 6.28319"),
        ("0 <= x < 2pi | sin x = 0 | x = 0, x = pi", "same", ""),
        ("0 <= x <= 2pi | sin x = 1/2 | x = pi/6, x = 7pi/6", "different", ""),
        ("0 <= x <= 2pi | sin x > 0 | 0 < x < pi", "same", ""),
        ("s(t) = cos(pi t/4), 0 <= t <= 10 | v(t) = -pi/4 sin(pi t/4) | sin(pi t/4) = 0 | t = 0, t = 4, t = 8", "same", "from 0 to 10"),
        // an inequality is answered for one turn too
        ("sin x > 1/2 | pi/6 < x < 5pi/6", "same", "Same as the line above from 0 to 2 pi. There is more outside that."),
        ("cos x > 0 | -pi/2 < x < pi/2", "same", "from minus pi to pi"),
        ("cos x > 0 | 0 < x < pi/2 or 3pi/2 < x < 2pi", "same", "from 0 to 2 pi"),
        ("cos x > 0 | 0 < x < pi/2", "different", ""),
        ("sin x > 1/2 | pi/6 < x < pi", "different", "x = 3"),
        ("sin x < 2 | x > -10", "different", ""),
        ("sin x > 2 | x > 10", "different", ""),
        ("sin(x/10) > 1/2 | x > 5pi/3", "different", ""),
        ("sin(x/10) > 1/2 | 5pi/3 < x < 25pi/3", "same", ""),
        ("sin(pi t/4) = 0 | t = 0, t = 4, t = 8", "unsure", "the line above has t = minus 4 and t = 12 too"),
        (&format!("{f}f'(x) = 0 | sin x = 1/2 | x = pi/6, x = 5pi/6"), "same", "from 0 to 2 pi"),
        (&format!("{f}f'(x) = 0 | sin x = 1/2 | x = pi/6"), "different", "x = 2.61799"),
        // with n for every turn
        ("sin x = 0 | x = n pi", "same", "Same solutions as the line above, when n is any whole number."),
        ("sin x = 0 | x = 2n pi", "different", "x = 3.14159, which is missing here"),
        ("cos x = 0 | x = n pi", "different", ""),
        ("cos x = 0 | x = pi/2 + n pi", "same", ""),
        ("cos x = 0 | x = (2n + 1) pi/2", "same", ""),
        ("cos x = 1/2 | x = pi/3 + 2pi n, x = -pi/3 + 2pi n", "same", ""),
        ("cos x = 1/2 | x = pi/3 + 2pi n, x = 5pi/3 + 2pi n", "same", ""),
        ("cos x = 1/2 | x = +-pi/3 + 2pi n", "same", ""),
        ("cos x = 1/2 | x = pi/3 + 2pi n", "different", "x = 5.23599, which is missing here"),
        ("sin 2x = 0 | 2x = n pi", "same", ""),
        ("sin 2x = 0 | 2x = n pi | x = n pi/2", "same", ""),
        ("sin 2x = 0 | 2x = n pi | x = 2n pi", "different", ""),
        ("cos x = 1/2 | x = pi/3 + 2pi n, x = -pi/3 + 2pi n | x = pi/3, x = 5pi/3", "same", "from 0 to 2 pi"),
        ("cos x = 1/2 | x = pi/3 + 2pi n, x = -pi/3 + 2pi n | x = pi/3 + 2pi n, x = 5pi/3 + 2pi n", "same", ""),
        ("sin theta = 0 | theta = k pi", "same", "when k is any whole number"),
        ("sin(w t) = 0 | w t = n pi | t = (n pi)/w", "same", ""),
        ("sin(w t) = 0 | t = (n pi)/w", "same", ""),
        ("sin(w t) = 0 | t = (2n pi)/w", "different", ""),
        // arcsin, arccos and arctan give one of them
        ("tan theta = 3/4 | theta = arctan(3/4)", "same", "Right: arctan gives one of the solutions. Here it gives theta = 0.643501, and from 0 to 2 pi the line above has theta = 3.78509 too."),
        ("tan theta = 3/4 | theta = arctan(4/3)", "different", ""),
        ("tan theta = 3/4 | theta = 0.6435", "different", "theta = 0.643501"),
        ("tan theta = y/50 | theta = arctan(y/50)", "same", ""),
        ("tan theta = y/50 | theta = arctan(50/y)", "different", ""),
        ("sin theta = x/3 | theta = arcsin(x/3)", "same", ""),
        ("x = 3 sin theta | sin theta = x/3 | theta = arcsin(x/3)", "same", ""),
        ("sin x = 1/3 | x = arcsin(1/3)", "same", "x = 2.80176"),
        // solutions that come to an end are all wanted, as before
        ("x = cos x | x = 0.739085", "same", ""),
        ("x = 2 sin x | x = 0", "different", ""),
    ]);
}
