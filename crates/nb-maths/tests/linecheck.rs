//! F9: the same verdict and the same words as 0.8.2.2's linecheck.js, line pair by line pair.
//! linecheck_expected.json was made by running reference/notebook/web/linecheck.js with Node on
//! these 30 pairs (expressions, = lines, equations, lists of answers, plus-or-minus, f'(x),
//! inequalities, integrals, limits, d/dx, letters a and b, lines naming different functions).

use nb_maths::equation::plain_to_latex;
use nb_maths::linecheck::{Source, check_line};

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

/// The verdict on a line of its own, or after another line.
fn verdict(line: &str, above: Option<&str>) -> (&'static str, String) {
    let v = check_line(&src(line), above.map(src).as_ref(), &[]);
    (v.verdict, v.message)
}
/// Runs a check that once never ended: a test that hangs says nothing.
fn answered<T: Send + 'static>(what: &str, check: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(check()));
    wait.recv_timeout(std::time::Duration::from_secs(20)).unwrap_or_else(|_| panic!("no answer in 20 seconds: {what}"))
}

/// Integrals, worked out by hand. An area takes thousands of values and the check once worked out
/// thousands of areas, so F9 stopped the whole program for minutes on some of these.
#[test]
fn every_line_with_an_integral_is_answered() {
    let cases = [
        // the fundamental theorem, right and wrong: sin(1.7^2) = 0.24895, cos(1.7^2) = -0.96852
        ("d/dx int_0^x sin(t^2) dt = sin(x^2)", "same", "two sides of this line are equal"),
        ("d/dx int_0^x sin(t^2) dt = cos(x^2)", "different", "At x = 1.7 the left side is 0.24894"),
        ("d/dx int_1^(x^2) sqrt(t^2 + 1) dt = 2x sqrt(x^4 + 1)", "same", "two sides of this line are equal"),
        // the chain rule's 2x forgotten: 2(1.7) sqrt(1.7^4 + 1) = 10.3976
        ("d/dx int_1^(x^2) sqrt(t^2 + 1) dt = sqrt(x^4 + 1)", "different", "At x = 1.7 the left side is 10.3976 and the right side is 3.0581"),
        ("int_0^u sin x dx = 1 - cos u", "same", "two sides of this line are equal"),
        ("int_0^u sin x dx = cos u", "different", "At u = 1.7 the left side is 1.12884 and the right side is minus 0.128844"),
        ("int_1^u 1/x dx = ln u", "same", "two sides of this line are equal"),
        ("int_1^u 1/x dx = 1/u", "different", "At u = 1.7 the left side is 0.530628 and the right side is 0.588235"),
        // tan u, for as long as sec^2 x has an area: past pi/2 there is none to compare
        ("int_0^u sec^2 x dx = tan u", "same", "two sides of this line are equal"),
        ("int_0^u sec^2 x dx = sec u", "different", "the left side is"),
        // an equation for u
        ("int_0^(pi/2) cot^2(x - u) dx = 9", "alone", "equal for some u, not for every u"),
        ("int_0^1 1/(x - c) dx = ln|1 - c| - ln|c|", "same", "two sides of this line are equal"),
        // there is no such area: nothing is claimed about it
        ("int_0^pi tan x dx = 0", "unsure", "could not be worked out by numbers"),
        ("int_0^3 1/(x - 1) dx = ln 2", "unsure", "could not be worked out by numbers"),
        ("int_(-1)^1 1/x^2 dx = -2", "unsure", "could not be worked out by numbers"),
        // there is one, 9/2, but numbers alone do not get close enough to say so
        ("int_(-1)^8 x^(-1/3) dx = 9/2", "unsure", ""),
        // corners and steep ends are no trouble
        ("int_0^2 |x - 1| dx = 1", "same", "two sides of this line are equal"),
        ("int_0^1 sqrt(x) dx = 2/3", "same", "two sides of this line are equal"),
        ("int_0^2 sqrt(4 - x^2) dx = pi", "same", "two sides of this line are equal"),
        ("int_0^4 sqrt(x) dx = 5", "different", "The left side is 5.33333 and the right side is 5"),
        ("int_0^1 int_0^1 x y dx dy = 1/4", "same", "two sides of this line are equal"),
        // where the two sides meet is still said when it can be worked out: u^3/3 = u^2/3
        ("int_0^u x^2 dx = u^2/3", "different", "equal only at u = 0 and u = 1"),
    ];
    let mut wrong = Vec::new();
    for (line, right, part) in cases {
        let (got, message) = answered(line, move || verdict(line, None));
        // (one side with a value and the other without is not a difference that numbers can show)
        if got != right || !message.contains(part) || message.contains("One difference") {
            wrong.push(format!("{line}\n   should be {right}: ... {part}\n   but is    {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn an_equation_with_an_integral_is_answered() {
    // 1 - cos u = 1/2: cos u = 1/2 has its solutions, cos u = 1/3 has others
    let same = answered("cos u = 1/2", || verdict("1 - cos u = 1/2", Some("int_0^u sin x dx = 1/2")));
    assert_eq!(same.0, "same", "{}", same.1);
    let other = answered("cos u = 1/3", || verdict("cos u = 1/3", Some("int_0^u sin x dx = 1/2")));
    assert_ne!(other.0, "same", "{}", other.1);
    let long = answered("a long sum", || verdict("sum_(k=1)^19000 x/k = 3", None));
    assert_ne!(long.0, "same", "{}", long.1);
}

/// The verdict on the last line, after the others.
fn verdict_after(lines: &[&str]) -> (&'static str, String) {
    let (line, above) = lines.split_last().unwrap();
    let (previous, context) = above.split_last().map_or((None, &[][..]), |(p, c)| (Some(src(p)), c));
    let context: Vec<Source> = context.iter().map(|c| src(c)).collect();
    let v = check_line(&src(line), previous.as_ref(), &context);
    (v.verdict, v.message)
}

/// Functions with no value that can be worked out this way: written in terms of themselves, as
/// every recurrence is, or not written at all. The check read f(n - 1) as f times n - 1 and called
/// f(3) = 6 "the same" as f(n) = f(n - 1) + 2; after y = 2 + dy/dx it never ended, and took the
/// whole program with it.
const NOT_KNOWN: &[(&[&str], &str)] = &[
    (&["y = 2 + dy/dx", "dy/dx = v"], "y is written in terms of itself"),
    (&["y = dy/dx * x", "dy/dx = y/x"], "y is written in terms of itself"),
    (&["f(x) = g(x) + 1", "g(x) = f(x) - 1", "f(2) = 3"], "in terms of itself"),
    (&["f(n) = f(n - 1) + 2", "f(3) = 6"], "f is written in terms of itself"),
    (&["f(n) = 2f(n - 1) + 1", "f(3) = 7"], "f is written in terms of itself"),
    (&["f(n) = f(n - 1) + 2"], "f is written in terms of itself"),
    (&["P(n) = P(n - 1) + n", "P(n + 1) = P(n) + n + 1"], "P is written in terms of itself"),
    (&["a_n = a_(n - 1) + 2", "a_3 = 6"], "a_(n - 1) is a term of a sequence"),
    (&["a_n = 2a_(n - 1)"], "a_(n - 1) is a term of a sequence"),
    (&["a_(n - 1) = a_(n - 2)"], "is a term of a sequence"),
    (&["sum_(k=1)^3 a_k = a_1 + a_2 + a_3"], "a_k is a term of a sequence"),
    (&["x_(n + 1) = x_n - f(x_n)/f'(x_n)"], "x_(n + 1) is a term of a sequence"),
    (&["(f(x + h) - f(x))/h = 2x + h"], "f is a function that no line above gives"),
    (&["int_a^b f(x) dx = F(b) - F(a)"], "F is a function that no line above gives"),
    (&["f(2) = 4", "f(3) = 9"], "f is a function that no line above gives"),
    (&["f(0) = 0"], "f is a function that no line above gives"),
    (&["h(1) = 2"], "h is a function that no line above gives"),
    (&["u = g(v)", "u = g(h(x))"], "g is a function that no line above gives"),
    (&["f(a) = f(b)"], "f is a function that no line above gives"),
    // here only the line above cannot be worked out
    (&["lim_(x->a) f(x) = f(a)", "f(x) = x^2"], "The line above could not be read, so it is not compared. f is a function that no line above gives"),
    (&["f(-x) = f(x)"], "f is a function that no line above gives"),
    (&["f(x + h) = f(x) + f(h)"], "f is a function that no line above gives"),
    (&["f(x) + 1 = 3", "f(2) = 2"], "f is a function that no line above gives"),
];
#[test]
fn a_function_that_is_not_known_is_not_guessed_at() {
    // (each in a process of its own: running out of stack cannot be caught)
    if let Ok(k) = std::env::var("NB_MATHS_NOT_KNOWN") {
        let (lines, part) = NOT_KNOWN[k.parse::<usize>().unwrap()];
        let (got, message) = verdict_after(lines);
        assert!(got == "unsure" && message.contains(part), "{got}: {message}");
        return;
    }
    let mut wrong = Vec::new();
    for (k, (lines, _)) in NOT_KNOWN.iter().enumerate() {
        let run = std::process::Command::new(std::env::current_exe().unwrap()).args(["a_function_that_is_not_known_is_not_guessed_at", "--exact", "--nocapture"]).env("NB_MATHS_NOT_KNOWN", k.to_string()).output().unwrap();
        if !run.status.success() {
            let said = String::from_utf8_lossy(&run.stderr).to_string();
            let why = said.lines().find(|l| ["same:", "different:", "unsure:", "alone:", "overflow"].iter().any(|w| l.contains(w))).unwrap_or("no reason");
            wrong.push(format!("{lines:?}: {why}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_function_that_is_known_is_worked_out() {
    let cases: &[(&[&str], &str)] = &[
        // f(f(2)) = (2^2)^2, f(3) + f(6) = 9 + 36, and the slope of x^2 + 4x^2 at 1
        (&["f(x) = x^2", "f(f(2)) = 16"], "Right: with f written above, the two sides of this line are equal."),
        (&["f(x) = x^2", "g(x) = f(x) + f(2x)", "g(3) = 45"], "Right: with g written above"),
        (&["f(x) = x^2", "g(x) = f(x) + f(2x)", "g'(1) = 10"], "Right: with g written above"),
        (&["f(x) = x^2", "f(x + h) - f(x) = 2x h + h^2"], "Right: with f written above"),
        (&["f(x) = x^2", "f(-x) = f(x)"], "Same as the line above"),
        (&["f(x) = x^2", "f(x) = f(-x)"], "The two sides of this line are equal"),
        (&["f(x) = x^2", "f(3) = 9", "f(4) = 16"], "Right: with f written above"),
        (&["f(x) = x^2", "g(x) = 3x", "f(g(2)) = 36"], "Right: with f and g written above"),
        (&["y = x^2", "y - 1 = x^2 - 1"], "Right: with y written above"),
        // eleven functions, each one more than the last: u(0) = 10
        (&["a = 1", "y = 3", "f(x) = x + 1", "g(x) = f(x) + 1", "h(x) = g(x) + 1", "k(x) = h(x) + 1", "m(x) = k(x) + 1", "n(x) = m(x) + 1", "p(x) = n(x) + 1", "q(x) = p(x) + 1",
           "r(x) = q(x) + 1", "u(x) = r(x) + 1", "u(0) = 10"], "Right: with u written above"),
        // one unknown value f(x) is a letter like any other: the same is done to both sides
        (&["lim_(x->2) f(x) = 5", "lim_(x->2) (f(x) + 3) = 8"], "Same as the line above"),
        // and these are multiplications
        (&["a(b + c) = a(b) + a(c)"], "The two sides of this line are equal"),
        (&["x(x + 1) = x(x) + x"], "The two sides of this line are equal"),
        (&["2(x + 1) = 2x + 2"], "The two sides of this line are equal"),
        (&["v_1 = v_0 + 3", "v_1 - 3 = v_0"], "Right: with v_1 written above, the two sides of this line are equal"),
        (&["P(1 + r) + P(1 - r) = 2P"], "The two sides of this line are equal"),
        (&["int_0^2 f(x) dx = 5", "int_0^2 3f(x) dx = 15"], "Same as the line above"),
        (&["sum_(k=1)^3 k a = 6a"], "The two sides of this line are equal"),
    ];
    let mut wrong = Vec::new();
    for (lines, part) in cases {
        let (got, message) = verdict_after(lines);
        if got != "same" || !message.contains(part) {
            wrong.push(format!("{lines:?}: {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// f(a) = f(b) says something about an f that is known: it is true for some a and b, not for all.
#[test]
fn a_statement_about_a_known_function_is_checked() {
    let (got, message) = verdict_after(&["f(x) = x^3 - 3x + 2", "1 = 1", "f(a) = f(b)"]);
    assert!(got == "alone" && message.contains("An equation with a and b in it"), "{got}: {message}");
    // the mean value theorem, for one c only
    let (got, message) = verdict_after(&["f(x) = x^3 - 3x + 2", "1 = 1", "f'(c) = (f(b) - f(a))/(b - a)"]);
    assert!(got == "alone" && message.contains("An equation with a, b and c in it"), "{got}: {message}");
    // but this is said for every a and b, and is wrong
    let (got, message) = verdict_after(&["f(x) = x^3 - 3x + 2", "1 = 1", "f(a + b) = f(a) + f(b)"]);
    assert!(got == "different" && message.contains("left side"), "{got}: {message}");
    // a line without f is not held back by an f above it
    let (got, message) = verdict_after(&["lim_(x->a) f(x) = f(a)", "x = 2"]);
    assert!(got == "alone" && message.contains("This line gives x a value"), "{got}: {message}");
}

/// d/dx with something before it, and with any letter after the d. F9 called d/dh (h^2) = 2h wrong
/// ("not equal for every number"): it read d over d times h.
#[test]
fn derivatives_with_any_letter_and_anywhere_in_a_product() {
    let cases: &[(&[&str], &str, &str)] = &[
        (&["d/dh (h^2) = 2h"], "same", "The two sides of this line are equal"),
        (&["d/dh (h^2) = 3h"], "different", "At h = 1.7 the left side is 3.4 and the right side is 5.1"),
        (&["d/(dh) (h^2) = 2h"], "same", "The two sides of this line are equal"),
        (&["d/dv (v^3) = 3v^2"], "same", "The two sides of this line are equal"),
        (&["d/dtheta (sin theta) = cos theta"], "same", "The two sides of this line are equal"),
        (&["d/(d theta) (sin theta) = cos theta"], "same", "The two sides of this line are equal"),
        // 1.7 cos 1.7 + sin 1.7 = 0.77263, and 1.7 cos 1.7 = -0.21903
        (&["d/dtheta (theta sin theta) = theta cos theta"], "different", "At theta = 1.7 the left side is 0.77262"),
        (&["x d/dx (x^2) = 2x^2"], "same", "The two sides of this line are equal"),
        (&["x d/dx (x^2) = 2x"], "different", "At x = 1.7 the left side is 5.78 and the right side is 3.4"),
        (&["2 d/dx (x^2) = 4x"], "same", "The two sides of this line are equal"),
        (&["-d/dx (x^2) = -2x"], "same", "The two sides of this line are equal"),
        (&["1/2 d/dx (x^2) = x"], "same", "The two sides of this line are equal"),
        // the product rule and the quotient rule, right and with one term forgotten
        (&["d/dx [x^2 sin x] = x^2 d/dx [sin x] + sin x d/dx [x^2]"], "same", "The two sides of this line are equal"),
        (&["d/dx [x^2 sin x] = d/dx [x^2] sin x + x^2 d/dx [sin x]"], "same", "The two sides of this line are equal"),
        (&["d/dx [x^2 sin x] = d/dx [x^2] sin x + d/dx [sin x]"], "different", "the left side is"),
        (&["d/dx [x^2 sin x] = d/dx [x^2] d/dx [sin x]"], "different", "the left side is"),
        (&["d/dx [(sin x)/x] = (x d/dx [sin x] - sin x d/dx [x])/x^2"], "same", "The two sides of this line are equal"),
        (&["d/dx (x^2) d/dx (x^3) = 6x^3"], "same", "The two sides of this line are equal"),
        // with the functions given above
        (&["V(h) = h^3", "dV/dh = 3h^2"], "same", "Right: this is the derivative of V written above"),
        (&["V(h) = h^3", "dV/dh = 3h"], "different", "At h = 1.7 the derivative is 8.67 and this line gives 5.1"),
        (&["y = sin theta", "dy/dtheta = cos theta"], "same", "Right: this is the derivative of y written above"),
        (&["y = w^2 + 1", "dy/dw = 2w"], "same", "Right: this is the derivative of y written above"),
        (&["y = x^2", "2 dy/dx = 4x"], "same", "Right: with y written above"),
        (&["y = x^2", "x dy/dx = 2y"], "same", "Right: with y written above"),
        (&["y = x^2", "x dy/dx = 3y"], "different", "the left side is"),
        // related rates; the chain rule and an implicit slope with nothing above that says what depends on what
        (&["dV/dt = 4pi r^2 dr/dt"], "alone", "no equation above this line"),
        (&["V(r) = 4/3 pi r^3", "dV/dt = 4pi r^2 dr/dt"], "same", "the derivative of V written above, when r changes with t"),
        (&["dy/dx = dy/du * du/dx"], "alone", "no equation above this line"),
        (&["2x dy/dx + y = 0"], "unsure", "No line above says what dy/dx is."),
        // square brackets say what d/dx applies to, a division after them too
        (&["d/dx [x^2 + 1] / 2 = x"], "same", "The two sides of this line are equal"),
        (&["(d/dx (x^2 + 1))/2 = x"], "same", "The two sides of this line are equal"),
        (&["d/dx x^2/2 = x"], "unsure", "Put brackets around what d/dx applies to"),
        // as before: without brackets d/dx takes all that follows
        (&["d/dx x^2 sin x = 2x sin x + x^2 cos x"], "same", "The two sides of this line are equal"),
        (&["d/dx (x + 1)(x + 2) = 2x + 3"], "same", "The two sides of this line are equal"),
        (&["d/dx (x^2) * 3 = 6x"], "same", "The two sides of this line are equal"),
        (&["d/dx (x^2) * 3 = 5x"], "different", "the left side is"),
        // in round brackets d/dx (x^2) sin x can be either: right in one way and wrong in the other
        (&["d/dx (x^2 sin x) = d/dx (x^2) sin x + x^2 d/dx (sin x)"], "unsure", "d/dx [x^2] sin x"),
        (&["d/dx (x^2)(sin x) = 2x sin x"], "unsure", "can be read in two ways"),
        (&["d/dx (x + 1)(x + 2) = 5x"], "different", "the left side is"),
    ];
    let mut wrong = Vec::new();
    for (lines, right, part) in cases {
        let (got, message) = verdict_after(lines);
        if got != *right || !message.contains(part) {
            wrong.push(format!("{lines:?}\n   should be {right}: ...{part}...\n   but is    {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// "P is a function here; write P(t)" was the answer to dP/dt = 2 P(t), and to every product of two
/// functions: the check knew a function only when nothing stood before it.
#[test]
fn a_function_in_a_product_is_worked_out() {
    let cases: &[(&[&str], &str, &str)] = &[
        (&["f(x) = x^2", "2f(3) = 18"], "same", "Right: with f written above"),
        (&["f(x) = x^2", "2f(3) = 9"], "different", "The left side is 18 and the right side is 9"),
        (&["f(x) = x^2", "-f(3) = -9"], "same", "Right: with f written above"),
        (&["f(x) = x^2", "x f(x) = x^3"], "same", ""),
        (&["f(x) = x^2", "f(3)^2 = 81"], "same", "Right: with f written above"),
        (&["f(x) = x^2", "2f(3)^2 = 162"], "same", "Right: with f written above"),
        (&["f(x) = x^2", "3f'(2) = 12"], "same", "Right: with f written above"),
        (&["f(x) = a x^2", "3f(2) = 12a"], "same", "Right: with f written above"),
        (&["P(t) = 3e^(2t)", "dP/dt = 2 P(t)"], "same", "Right: this is the derivative of P written above"),
        (&["P(t) = 3e^(2t)", "dP/dt = 3 P(t)"], "different", "Not the derivative of P written above"),
        // the product rule and the quotient rule with f and g given, right and wrong
        (&["f(x) = x^2", "g(x) = sin x", "d/dx [f(x) g(x)] = f'(x) g(x) + f(x) g'(x)"], "same", "Right: with"),
        (&["f(x) = x^2", "g(x) = sin x", "d/dx [f(x) g(x)] = f(x) d/dx [g(x)] + g(x) d/dx [f(x)]"], "same", "Right: with"),
        (&["f(x) = x^2", "g(x) = sin x", "d/dx [f(x) g(x)] = f'(x) g'(x)"], "different", "the left side is"),
        (&["f(x) = x^2", "g(x) = e^x", "d/dx [f(x)/g(x)] = (g(x) f'(x) - f(x) g'(x))/g(x)^2"], "same", "Right: with"),
        (&["f(x) = x^2", "g(x) = e^x", "d/dx [f(x)/g(x)] = (f(x) g'(x) - g(x) f'(x))/g(x)^2"], "different", "the left side is"),
        // with a * between them, brackets are only brackets
        (&["f(x) = x^2", "f(x) * (x + 1) = x^3 + x^2"], "same", ""),
        (&["f(x) = x^2", "f(x)(x + 1) = x^3 + x^2"], "same", ""),
    ];
    let mut wrong = Vec::new();
    for (lines, right, part) in cases {
        let (got, message) = verdict_after(lines);
        if got != *right || !message.contains(part) {
            wrong.push(format!("{lines:?}\n   should be {right}: ...{part}...\n   but is    {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// "The integral needs its dx at the end" was said of int_0^2 h^2 dh, which has its dh.
#[test]
fn an_integral_may_be_over_any_letter() {
    let cases: &[(&[&str], &str, &str)] = &[
        (&["int_0^2 h^2 dh = 8/3"], "same", "The two sides of this line are equal"),
        (&["int_0^2 h^2 dh = 4"], "different", "The left side is 2.66667 and the right side is 4"),
        (&["int_0^pi sin w dw = 2"], "same", "The two sides of this line are equal"),
        (&["int w^2 dw = w^3/3 + C"], "same", ""),
        (&["int w^2 dw = w^3 + C"], "different", ""),
        (&["int cos theta dtheta = sin theta + C"], "same", ""),
        (&["int_0^(pi/2) cos theta d theta = 1"], "same", "The two sides of this line are equal"),
        (&["int_0^1 x^2 = 1/3"], "unsure", "The integral needs its dx at the end"),
    ];
    let mut wrong = Vec::new();
    for (lines, right, part) in cases {
        let (got, message) = verdict_after(lines);
        if got != *right || !message.contains(part) {
            wrong.push(format!("{lines:?}\n   should be {right}: ...{part}...\n   but is    {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// After y = m x + b, y' = m was checked and dy/dx = m was not; d^2y/dx^2 was not read at all.
#[test]
fn a_slope_is_checked_however_it_is_written() {
    // the function, a derivative of it that is right and one that is wrong, and its order
    let functions = [
        ("y = m x + b", "m", "b", 1),
        ("y = a x^2 + b x + c", "2a x + b", "2a x", 1),
        ("y = x^3 + c", "6x", "3x^2", 2),
        ("y = a x^2 + b x + c", "2a", "2a x + b", 2),
        ("y = sin(k x) + c", "-k^2 sin(k x)", "k^2 sin(k x)", 2),
    ];
    let mut wrong = Vec::new();
    for (function, right, not_right, order) in functions {
        let spellings: &[&str] = if order == 1 { &["y'", "dy/dx", "d/dx [y]"] } else { &["y\'\'", "d^2y/dx^2", "d^2/dx^2 [y]", "d/dx [dy/dx]"] };
        for spelling in spellings {
            for (side, answer) in [(right, "same"), (not_right, "different")] {
                let line = format!("{spelling} = {side}");
                let (got, message) = verdict_after(&[function, &line]);
                if got != answer {
                    wrong.push(format!("{function} | {line}\n   should be {answer}\n   but is    {got}: {message}"));
                }
            }
        }
    }
    let cases: &[(&[&str], &str, &str)] = &[
        (&["s(t) = 1/2 a t^2 + v_0 t + s_0", "ds/dt = a t + v_0"], "same", "Right: this is the derivative of s written above"),
        (&["s(t) = 1/2 a t^2 + v_0 t + s_0", "d^2s/dt^2 = a"], "same", "Right: this is the second derivative of s written above"),
        (&["y = x^3", "dy/dx = 3x^2", "d^2y/dx^2 = 6x"], "same", ""),
        (&["y = m x + b", "x dy/dx = y - b"], "same", "Right: with y written above"),
        (&["y = theta^3 + c", "d^2y/dtheta^2 = 6theta"], "same", "Right: this is the second derivative of y written above"),
        (&["d^2/dx^2 [x^3] = 6x"], "same", "The two sides of this line are equal"),
        (&["d^2/dx^2 (x^3) = 3x^2"], "different", "At x = 1.7 the left side is 10.2 and the right side is 8.67"),
        (&["y = x^4", "d^3y/dx^3 = 24x"], "unsure", "Third and higher derivatives are not checked"),
        (&["y = x^4", "d^2y/dx = 12x^2"], "unsure", ""),
    ];
    for (lines, right, part) in cases {
        let (got, message) = verdict_after(lines);
        if got != *right || !message.contains(part) {
            wrong.push(format!("{lines:?}\n   should be {right}: ...{part}...\n   but is    {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// h(6) is h of 6 when h is a function and 6h when it is a number. h^2 in the same working, or
/// h -> 0 under the limit, says that it is a number.
#[test]
fn a_letter_that_also_stands_alone_is_a_number() {
    let cases: &[(&[&str], &str, &str)] = &[
        (&["(h(6) + h^2)/h = 6 + h"], "same", ""),
        (&["(h(6) + h^2)/h = 6 - h"], "different", ""),
        (&["lim_(h->0) h(3) = 0"], "same", ""),
        (&["lim_(h->0) (h(3)^2 + 2) = 2"], "same", ""),
        (&["x h(3) = 3 h x"], "same", ""),
        (&["A = 1/2 b h", "A = b h(1/2)"], "same", "Same as the line above"),
        (&["A = 1/2 b h", "A = b h(1/3)"], "different", ""),
        (&["int_0^1 h(3) dh = 3/2"], "same", ""),
        (&["d/dh (3h + h(2)) = 5"], "same", ""),
        (&["sum_(g=1)^3 g(2) = 12"], "same", ""),
        // here nothing says that the letter is a number
        (&["f = 3x", "f(2) = 6"], "unsure", "f is a function that no line above gives"),
        (&["f' = 2x", "f(3) = 9"], "unsure", "f is a function that no line above gives"),
        (&["df/dx = 2x", "f(3) = 9"], "unsure", "f is a function that no line above gives"),
        (&["3f(2) = 9"], "unsure", "f is a function that no line above gives"),
        (&["f(3)^2 = 9"], "unsure", "f is a function that no line above gives"),
        (&["-f(3) = 9"], "unsure", "f is a function that no line above gives"),
    ];
    let mut wrong = Vec::new();
    for (lines, right, part) in cases {
        let (got, message) = verdict_after(lines);
        if got != *right || !message.contains(part) {
            wrong.push(format!("{lines:?}\n   should be {right}: ...{part}...\n   but is    {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// y' does not say which letter changes. It was x, else t, else the first in the alphabet: the a of
/// y = cos u + a u^3.
#[test]
fn the_letter_that_changes_is_not_a_constant() {
    let cases: &[(&[&str], &str, &str)] = &[
        (&["y = cos u + a u^3", "y' = 3a u^2 - sin u"], "same", "Right: this is the derivative of y written above"),
        (&["y = cos u + a u^3", "y' = 3a u^2 + sin u"], "different", "Not the derivative of y written above. At u = "),
        (&["y = b sqrt(r)", "y' = b/(2 sqrt(r))"], "same", ""),
        (&["y = c + ln w", "y' = 1"], "different", ""),
        (&["y = n s^(5/2)", "y\'\' = (15n sqrt(s))/4"], "same", ""),
        (&["y = a w^3", "y' = 3a w^2", "y\'\' = 6a w"], "same", ""),
        (&["y = a w^3", "y' = 3a w^2", "y\'\' = 6a"], "different", ""),
        (&["y = m theta + b", "y' = m"], "same", ""),
        (&["y = v_0 s + s^2", "y' = v_0 + 2s"], "same", ""),
        // one letter, or an x or a t: no question
        (&["y = a^2", "y' = 2a"], "same", ""),
        (&["y = x^2 + u", "y' = 2x"], "same", ""),
        (&["y = t^2 + u", "y' = 2t"], "same", ""),
        (&["y = 5", "y' = 0"], "same", ""),
        // nothing says which one
        (&["y = u v", "y' = v"], "unsure", "y' does not say which letter changes. Write dy/du or dy/dv"),
        (&["y = a k^2", "y' = 2a k"], "unsure", "y' does not say which letter changes. Write dy/da or dy/dk"),
        (&["y = u v", "dy/du = v"], "same", ""),
        (&["y = u v", "y' = 3 y"], "unsure", "y' does not say which letter changes"),
    ];
    let mut wrong = Vec::new();
    for (lines, right, part) in cases {
        let (got, message) = verdict_after(lines);
        if got != *right || !message.contains(part) {
            wrong.push(format!("{lines:?}\n   should be {right}: ...{part}...\n   but is    {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// "Equal only at x = minus 49.9756, x = minus 49.9442 and 811 more" took 2.6 seconds to find and as
/// long to hear.
#[test]
fn where_two_sides_meet_is_told_when_it_is_a_few_places() {
    let cases: &[(&str, &str)] = &[
        ("x^2 = 2x", "The two sides of this line are equal only at x = 0 and x = 2, not for every x. At x = "),
        ("x^2 + 1 = 0", "They are never equal between minus 50 and 50."),
        ("sin x = cos x", "The two sides of this line are equal for some x, not for every x. At x = 1.7 the left side is 0.991665"),
        ("sin(w^2) = cos(w^3)", "The two sides of this line are equal for some w, not for every w. At w = "),
        // eight places are still told, four of them by name
        ("sin(x/5) = x sin(x/5)", "equal only at"),
    ];
    let mut wrong = Vec::new();
    for (line, part) in cases {
        let (got, message) = verdict_after(&[line]);
        if got != "different" || !message.contains(part) {
            wrong.push(format!("{line}\n   should say ...{part}...\n   but is     {got}: {message}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// Found by the testers of 25 December 2026; every answer worked out by hand.
#[test]
fn what_the_testers_found() {
    let right: &[&[&str]] = &[
        // the y' taken out on the left: y'(3y^2 - 6x) is a product, not y' at some place
        &["3x^2 + 3y^2 y' = 6y + 6x y'", "y'(3y^2 - 6x) = 6y - 3x^2"],
        &["(x + 2)y' = 3", "y'(x + 2) = 3", "y' = 3/(x + 2)"],
        // (x + 3)^2 + C = x^2 + 6x + 9 + C, and the 9 goes into C
        &["int 2(x + 3) dx", "= (x + 3)^2 + C", "= x^2 + 6x + C"],
        &["int sin(x)cos(x) dx", "= sin(x)^2/2 + C", "= -cos(x)^2/2 + C"],
        // dV/dt = 3 * 4 * 5 = 60, with the numbers before the formula
        &["V = s^3", "s = 2", "ds/dt = 5", "dV/dt = 3s^2 ds/dt", "dV/dt = 60"],
        // int_0^2 x^2 dx = 8/3
        &["int_0^2 x^2 dx", "= [x^3/3]_0^2"],
        &["int_0^2 x^2 dx", "= [x^3/3]_0^2", "= 8/3"],
        &["int_1^3 (2x + 1) dx", "= [x^2 + x]_1^3", "= 12 - 2", "= 10"],
    ];
    let wrong: &[&[&str]] = &[
        &["3x^2 + 3y^2 y' = 6y + 6x y'", "y'(3y^2 + 6x) = 6y - 3x^2"],
        &["int 2(x + 3) dx", "= (x + 3)^2 + C", "= x^2 + 5x + C"],
        // no integral: here C is a letter like any other
        &["(x + 3)^2 + C", "= x^2 + 6x + C"],
        &["V = s^3", "s = 2", "ds/dt = 5", "dV/dt = 3s^2 ds/dt", "dV/dt = 61"],
        &["int_0^2 x^2 dx", "= [x^3]_0^2"],
        &["int_0^2 x^2 dx", "= [x^3/3]_0^2", "= 7/3"],
    ];
    let mut bad = Vec::new();
    for (lines, want) in right.iter().map(|l| (l, "same")).chain(wrong.iter().map(|l| (l, "different"))) {
        let (verdict, words) = verdict_after(lines);
        if verdict != want {
            bad.push(format!("{lines:?}: {want} expected, {verdict}: {words}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn the_numbers_said_are_the_right_ones() {
    let said = |lines: &[&str]| verdict_after(lines).1;
    let rate = said(&["V = s^3", "dV/dt = 3s^2 ds/dt", "s = 2", "ds/dt = 5", "dV/dt = 50"]);
    assert!(rate.contains("60") && rate.contains("50") && !rate.contains("is 0"), "{rate}");
    // the slopes of the two lines are compared, so they are called slopes
    let slopes = said(&["int 2x cos(x^2) dx", "= -sin(x^2) + C"]);
    assert!(slopes.contains("slope"), "{slopes}");
    let none = said(&["lim_(x->0) 1/x", "= DNE"]);
    assert!(none.contains("does not exist") && !none.contains("D ="), "{none}");
    assert_eq!(nb_maths::graph::format_number(15.0 * 6.1f64.powi(4)), "20768.8");
    assert_eq!(nb_maths::graph::format_number(0.1 + 0.2), "0.3");
    assert_eq!(nb_maths::graph::format_number(-1234567.0), "-1234570");
}
