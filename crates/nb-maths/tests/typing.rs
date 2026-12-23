//! Typed text whose equation was wrong without a word about it. The LaTeX expected here was
//! written by hand, not taken from the program.

use nb_maths::equation::{FUNCTIONS, GREEK, latex_to_plain, plain_to_latex, typed_form};

fn all_right(answers: Vec<(String, String, String)>) {
    let wrong: Vec<String> = answers.into_iter().filter(|(_, right, got)| right != got).map(|(what, right, got)| format!("{what}\n   should be {right}\n   but is    {got}")).collect();
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
fn typing(cases: &[(&str, &str)]) {
    all_right(cases.iter().map(|(typed, latex)| (typed.to_string(), latex.to_string(), plain_to_latex(typed).unwrap_or_else(|e| format!("refused: {}", e.0)))).collect());
}

/// f(x)/g(x) made the fraction f(x) over g, and then (x) beside it.
#[test]
fn a_function_under_a_division_sign_keeps_its_brackets() {
    typing(&[
        ("f(x)/g(x)", r"\frac{f(x)}{g(x)}"),
        ("1/f(x)", r"\frac{1}{f(x)}"),
        ("1/f(x + h)", r"\frac{1}{f(x + h)}"),
        ("1/f(x)^2", r"\frac{1}{f(x)^{2}}"),
        ("(f'(x)g(x) - f(x)g'(x))/g(x)^2", r"\frac{f'(x)g(x) - f(x)g'(x)}{g(x)^{2}}"),
        ("lim_(x->a) f'(x)/g'(x)", r"\lim_{x \to a} \frac{f'(x)}{g'(x)}"),
        ("1/f'(f^(-1)(x))", r"\frac{1}{f'(f^{-1}(x))}"),
        ("y'(t)/x'(t)", r"\frac{y'(t)}{x'(t)}"),
        ("u(x)/v(x)", r"\frac{u(x)}{v(x)}"),
        ("p(x)/q(x) + 1", r"\frac{p(x)}{q(x)} + 1"),
        ("f(x)/g(x) h(x)", r"\frac{f(x)}{g(x)}h(x)"),
        ("f(x)/g(x)/h(x)", r"\frac{\frac{f(x)}{g(x)}}{h(x)}"),
        ("1/f_1(x)", r"\frac{1}{f_{1}(x)}"),
        ("1/f(2)", r"\frac{1}{f(2)}"),
        ("1/f(x)(x + 1)", r"\frac{1}{f(x)}(x + 1)"),
        ("1/phi(t)", r"\frac{1}{\phi(t)}"),
        ("P(A)/P(B)", r"\frac{P(A)}{P(B)}"),
        ("P(A and B)/P(B)", r"\frac{P(A \land B)}{P(B)}"),
        ("1/P(A or B)", r"\frac{1}{P(A \lor B)}"),
    ]);
}

/// The rest is read as before: a division sign takes the nearest thing, as the guide says.
#[test]
fn a_number_or_a_letter_under_a_division_sign_does_not() {
    typing(&[
        ("1/2x", r"\frac{1}{2}x"),
        ("1/2(x + 1)", r"\frac{1}{2}(x + 1)"),
        ("1/x(x + 1)", r"\frac{1}{x}(x + 1)"),
        ("a/b(c)", r"\frac{a}{b}(c)"),
        ("1/a(x + 1)", r"\frac{1}{a}(x + 1)"),
        ("1/pi(x)", r"\frac{1}{\pi}(x)"),
        ("1/e(x)", r"\frac{1}{e}(x)"),
        ("1/x^2(x + 1)", r"\frac{1}{x^{2}}(x + 1)"),
        ("d/dx(x^2)", r"\frac{d}{dx}(x^{2})"),
        ("1/2f(x)", r"\frac{1}{2}f(x)"),
        // the difference quotient, where h is a number
        ("1/h(f(x + h) - f(x))", r"\frac{1}{h}(f(x + h) - f(x))"),
        ("1/sin(x)", r"\frac{1}{\sin(x)}"),
        ("1/(2x)", r"\frac{1}{2x}"),
    ]);
}

/// A fraction with brackets beside it must not come back with the brackets inside.
#[test]
fn a_fraction_beside_brackets_is_typed_so_that_it_stays_one() {
    let cases = [
        (r"\frac{1}{g}(x)", "(1/g)(x)"),
        (r"\frac{1}{f}(x + 1)", "(1/f)(x + 1)"),
        (r"\frac{1}{h}(f(x + h) - f(x))", "1/h(f(x + h) - f(x))"),
        (r"\frac{1}{x}(x + 1)", "1/x(x + 1)"),
        (r"\frac{f(x)}{g(x)}", "(f(x))/(g(x))"),
        (r"\frac{1}{f(x)}(x + 1)", "1/(f(x))(x + 1)"),
    ];
    all_right(cases.iter().map(|(latex, typed)| (latex.to_string(), typed.to_string(), latex_to_plain(latex))).collect());
    assert_eq!(typed_form(r"\frac{f(x)}{g(x)}").as_deref(), Some("(f(x))/(g(x))"));
}

/// x_max - 1 made x with "the maximum of minus 1" under it, and x_max = 3 was refused.
#[test]
fn max_and_min_under_a_letter_are_names() {
    typing(&[
        ("x_max", r"x_{\max}"),
        ("x_max - 1", r"x_{\max} - 1"),
        ("v_max t", r"v_{\max}t"),
        ("v_max = 3", r"v_{\max} = 3"),
        ("V_max/2", r"\frac{V_{\max}}{2}"),
        ("x_min + x_max", r"x_{\min} + x_{\max}"),
        ("x_(max)", r"x_{\max}"),
        ("x_(max)^2", r"x_{\max}^{2}"),
        // these are still the largest of two numbers
        ("max(2, 3)", r"\max(2, 3)"),
        ("y = max(x, 0)", r"y = \max(x, 0)"),
        ("x_i + max(a, b)", r"x_{i} + \max(a, b)"),
    ]);
    for latex in [r"x_{\max}", r"x_{\min} = 2", r"v_{\max}t"] {
        let typed = typed_form(latex).unwrap_or_else(|| panic!("{latex} has no typed form"));
        assert_eq!(plain_to_latex(&typed).unwrap(), latex, "{typed}");
    }
}

/// dy/dx is one piece. The chain rule came out as one fraction with dy/du times du on top, 2x dy/dx
/// as 2x dy over dx, and dy/dtheta as dy/dt with "heta" beside it.
#[test]
fn a_derivative_is_one_piece() {
    let cases = [
        ("dy/dx = dy/du * du/dx", r"\frac{dy}{dx} = \frac{dy}{du}\frac{du}{dx}"),
        ("dy/dx = dy/du du/dx", r"\frac{dy}{dx} = \frac{dy}{du}\frac{du}{dx}"),
        ("f(x) d/dx [g(x)] + g(x) d/dx [f(x)]", r"f(x)\frac{d}{dx}[g(x)] + g(x)\frac{d}{dx}[f(x)]"),
        ("2x dy/dx + y = 0", r"2x\frac{dy}{dx} + y = 0"),
        ("3y^2 dy/dx = 2x", r"3y^{2}\frac{dy}{dx} = 2x"),
        ("dV/dt = 4pi r^2 dr/dt", r"\frac{dV}{dt} = 4\pi r^{2}\frac{dr}{dt}"),
        ("dV/dt = dV/dh * dh/dt", r"\frac{dV}{dt} = \frac{dV}{dh}\frac{dh}{dt}"),
        ("3 d/dx [x^2]", r"3\frac{d}{dx}[x^{2}]"),
        ("1/y dy/dx = ln x + 1", r"\frac{1}{y}\frac{dy}{dx} = \ln x + 1"),
        ("1/2 dy/dx", r"\frac{1}{2}\frac{dy}{dx}"),
        ("dy/dx dy/dx", r"\frac{dy}{dx}\frac{dy}{dx}"),
        ("-dy/dx", r"-\frac{dy}{dx}"),
        ("-sin(x) dy/dx", r"-\sin(x)\frac{dy}{dx}"),
        ("cos y dy/dx = 1", r"\cos y\frac{dy}{dx} = 1"),
        ("cos h dh/dt = 1", r"\cos h\frac{dh}{dt} = 1"),
        ("sin x d/dx [x]", r"\sin x\frac{d}{dx}[x]"),
        ("f'(u) du/dx", r"f'(u)\frac{du}{dx}"),
        ("d/dx x^2 d/dx x^3", r"\frac{d}{dx}x^{2}\frac{d}{dx}x^{3}"),
        // the slope of a curve given by x(t) and y(t)
        ("dy/dx = dy/dt / dx/dt", r"\frac{dy}{dx} = \frac{\frac{dy}{dt}}{\frac{dx}{dt}}"),
        ("dx/dy = 1/dy/dx", r"\frac{dx}{dy} = \frac{1}{\frac{dy}{dx}}"),
        // the second derivative, and any
        ("x d^2y/dx^2", r"x\frac{d^{2}y}{dx^{2}}"),
        ("d^2y/dx^2 + x dy/dx = 0", r"\frac{d^{2}y}{dx^{2}} + x\frac{dy}{dx} = 0"),
        ("2 d^2/dx^2 [f(x)]", r"2\frac{d^{2}}{dx^{2}}[f(x)]"),
        ("x d^n y/dx^n", r"x\frac{d^{n}y}{dx^{n}}"),
        // with any letter
        ("dy/dw", r"\frac{dy}{dw}"),
        ("dx/dh", r"\frac{dx}{dh}"),
        ("d/dv (v^3)", r"\frac{d}{dv}(v^{3})"),
        ("dz/dw * dw/dx", r"\frac{dz}{dw}\frac{dw}{dx}"),
        ("dy/dtheta", r"\frac{dy}{d\theta}"),
        ("dy/(d theta)", r"\frac{dy}{d\theta}"),
        ("r dr/dtheta", r"r\frac{dr}{d\theta}"),
        ("dtheta/dt = 2", r"\frac{d\theta}{dt} = 2"),
        ("2 dtheta/dt", r"2\frac{d\theta}{dt}"),
        ("d^2theta/dt^2", r"\frac{d^{2}\theta}{dt^{2}}"),
        // under an integral sign
        ("int x dy/dx dx", r"\int x\frac{dy}{dx}\,dx"),
        ("int u dv/dx dx = u v - int v du/dx dx", r"\int u\frac{dv}{dx}\,dx = uv - \int v\frac{du}{dx}\,dx"),
    ];
    typing(&cases);
    // and read back, each gives the same equation: Ctrl+E opens it as plain text
    all_right(cases.iter().map(|(_, latex)| (format!("the typed form of {latex}"), latex.to_string(), typed_form(latex).map_or("none".into(), |t| plain_to_latex(&t).unwrap_or_else(|e| e.0)))).collect());
}

/// dx was known, dh and dw were not: int sin w dw was the sine of w d w.
#[test]
fn an_integral_ends_with_any_letter_after_its_d() {
    typing(&[
        ("int w^2 dw", r"\int w^{2}\,dw"),
        ("int sin w dw", r"\int \sin w\,dw"),
        ("int_0^1 h dh", r"\int_{0}^{1} h\,dh"),
        ("int cos theta dtheta", r"\int \cos \theta\,d\theta"),
        ("int cos theta d theta", r"\int \cos \theta\,d\theta"),
        ("int dw", r"\int dw"),
        ("int dw/w", r"\int \frac{dw}{w}"),
        ("int 1/w dw", r"\int \frac{1}{w}\,dw"),
        ("int e^(2p) dp + C", r"\int e^{2p}\,dp + C"),
        ("int sin(w) cos(w) dw = 1/2 sin^2 w + C", r"\int \sin(w)\cos(w)\,dw = \frac{1}{2}\sin^{2} w + C"),
        // a d that is a letter like any other
        ("int a d x dx", r"\int ad x\,dx"),
        ("int (a d w) dx", r"\int (adw)\,dx"),
        ("int x^2 dx + d w", r"\int x^{2}\,dx + dw"),
        ("a d w", r"adw"),
        ("int b d", r"\int bd"),
        ("int d w^2 dx", r"\int dw^{2}\,dx"),
    ]);
}

/// What only looks like a derivative is read as before.
#[test]
fn other_fractions_with_a_d_are_not_derivatives() {
    typing(&[
        ("dy/dx", r"\frac{dy}{dx}"),
        ("d/dx x^2", r"\frac{d}{dx}x^{2}"),
        ("d^2y/dx^2 = 6x", r"\frac{d^{2}y}{dx^{2}} = 6x"),
        ("(dy/dx)^2", r"\left( \frac{dy}{dx} \right)^{2}"),
        ("dy/dx^2", r"\frac{dy}{dx^{2}}"),
        ("(x dy)/dx", r"\frac{x\,dy}{dx}"),
        ("x dx/2", r"\frac{x\,dx}{2}"),
        ("int x dx/2", r"\frac{\int x\,dx}{2}"),
        ("int dx/x", r"\int \frac{dx}{x}"),
        ("dx/2", r"\frac{dx}{2}"),
        ("v = d/t", r"v = \frac{d}{t}"),
        ("a d/b", r"\frac{ad}{b}"),
        ("2d/3", r"\frac{2d}{3}"),
        ("d/2x", r"\frac{d}{2}x"),
        ("b^2 - 4a c d/e", r"b^{2} - \frac{4acd}{e}"),
        ("d^2/2", r"\frac{d^{2}}{2}"),
        ("d^2/c", r"\frac{d^{2}}{c}"),
        ("-x/2", r"\frac{-x}{2}"),
        ("delta/2", r"\frac{\delta}{2}"),
    ]);
}

/// m * a * x was written max, and m * u was written mu: read back, the one is a function and the
/// other the Greek letter. LaTeX shows nothing of the space that keeps them apart.
#[test]
fn letters_side_by_side_do_not_become_a_name() {
    typing(&[
        ("F = m * a * x", "F = ma x"),
        ("m * u", "m u"),
        ("m u^2", "m u^{2}"),
        ("2m u + 1", "2m u + 1"),
        ("p * i * r^2", "p ir^{2}"),
        ("a * n * d", "an d"),
        ("2 o r", "2o r"),
        ("c * o * s", "co s"),
        ("d * x", "d x"),
        ("e^(m u)", "e^{m u}"),
        // nothing to keep apart
        ("F = m * a", "F = ma"),
        ("m v", "mv"),
        ("x y z", "xyz"),
        ("mu", r"\mu"),
        ("pi r^2", r"\pi r^{2}"),
        ("max(a, b)", r"\max(a, b)"),
        ("x sin x", r"x\sin x"),
        ("a sin(x) b", r"a\sin(x)b"),
        ("int x^2 d x", r"\int x^{2}\,dx"),
        ("int m u du", r"\int m u\,du"),
    ]);
    // every name there is, typed letter by letter, comes back as those letters
    // (in and deg are told from what is beside them: 20 in, 30 deg, x in A, deg(v))
    let signs = nb_maths::signs::SIGNS.iter().filter(|s| s.kind != nb_maths::signs::Kind::Name).flat_map(|s| s.words).copied();
    let signs = signs.filter(|w| *w != "in" && w.chars().all(|c| c.is_ascii_alphabetic()));
    let others = ["dx", "dt", "infinity", "inf", "sqrt", "cbrt", "root", "abs", "int", "sum", "prod", "text", "floor", "cases", "circ", "times", "mod"];
    let mut wrong = Vec::new();
    for name in GREEK.iter().chain(FUNCTIONS).copied().chain(signs).chain(others) {
        for typed in [name.chars().map(String::from).collect::<Vec<_>>().join(" * "), format!("2 {}", name.chars().map(String::from).collect::<Vec<_>>().join(" "))] {
            let first = plain_to_latex(&typed).unwrap();
            let again = plain_to_latex(&latex_to_plain(&first)).unwrap_or_else(|e| e.0);
            if again != first || latex_to_plain(&first).split(|c: char| !c.is_ascii_alphabetic()).any(|w| w == name) {
                wrong.push(format!("{typed} is written {first} and read back as {}", latex_to_plain(&first)));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// sin x (x + 1) prints as before, but it is sin x times the brackets now (`working.rs` has what
/// each comes to), so under a division sign the brackets stay beside the fraction, as in 1/2(x + 1).
#[test]
fn what_stands_beside_a_function() {
    typing(&[
        ("sin x (cos x - 1)", r"\sin x(\cos x - 1)"),
        ("1/sin x (cos x)", r"\frac{1}{\sin x}(\cos x)"),
        ("1/ln x (1/x)", r"\frac{1}{\ln x}\left( \frac{1}{x} \right)"),
        ("1/sin 2(x + 1)", r"\frac{1}{\sin 2(x + 1)}"),
        ("cos x^2 2x", r"\cos x^{2} \cdot 2x"),
        ("int sin x (1 + cos x) dx", r"\int \sin x(1 + \cos x)\,dx"),
        ("lim_(x->0) sin x (1/x)", r"\lim_{x \to 0} \sin x\left( \frac{1}{x} \right)"),
        ("sin x * (x + 1)", r"\sin x \cdot (x + 1)"),
        ("sin f(x)", r"\sin f(x)"),
        ("1/sin f(x)", r"\frac{1}{\sin f(x)}"),
    ]);
}

/// e^f(x) was e to the f, times x.
#[test]
fn a_function_in_an_exponent_keeps_its_brackets() {
    typing(&[
        ("e^f(x)", r"e^{f(x)}"),
        ("e^f(x) f'(x)", r"e^{f(x)}f'(x)"),
        ("e^-f(x)", r"e^{-f(x)}"),
        ("2^g(x + 1)", r"2^{g(x + 1)}"),
        ("x^h(x)", r"x^{h(x)}"),
        ("e^f(g(x))", r"e^{f(g(x))}"),
        // other letters there are numbers
        ("x^n(x + 1)", r"x^{n}(x + 1)"),
        ("e^x(x + 1)", r"e^{x}(x + 1)"),
        ("e^k(x)", r"e^{k}(x)"),
        ("2^h(2^x - 1)", r"2^{h}(2^{x} - 1)"),
        ("e^2(x + 1)", r"e^{2}(x + 1)"),
        ("e^2f(x)", r"e^{2}f(x)"),
        ("e^(f)(x)", r"e^{f}(x)"),
    ]);
}

/// Delta y/Delta x was Delta y over Delta, with the x beside the fraction. Delta and the letter
/// after it are one piece.
#[test]
fn delta_x_is_one_piece() {
    typing(&[
        ("Delta y/Delta x", r"\frac{\Delta y}{\Delta x}"),
        ("1/Delta x", r"\frac{1}{\Delta x}"),
        ("v = Delta s/Delta t", r"v = \frac{\Delta s}{\Delta t}"),
        ("Delta theta/Delta t", r"\frac{\Delta\theta}{\Delta t}"),
        ("(f(x + Delta x) - f(x))/Delta x", r"\frac{f(x + \Delta x) - f(x)}{\Delta x}"),
        ("lim_(Delta x->0) Delta y/Delta x", r"\lim_{\Delta x \to 0} \frac{\Delta y}{\Delta x}"),
        ("1/Delta x^2", r"\frac{1}{\Delta x^{2}}"),
        ("Delta x^2", r"\Delta x^{2}"),
        ("Delta t_1", r"\Delta t_{1}"),
        ("Delta t/Delta x (x + 1)", r"\frac{\Delta t}{\Delta x}(x + 1)"),
        ("2x Delta x", r"2x\Delta x"),
        ("1/2 Delta x", r"\frac{1}{2}\Delta x"),
        ("Delta x Delta y", r"\Delta x\Delta y"),
        ("sum_(i=1)^n f(x_i) Delta x", r"\sum_{i = 1}^{n} f(x_{i})\Delta x"),
        ("sin Delta x", r"\sin \Delta x"),
        // by itself it is a letter like any other
        ("Delta = b^2 - 4a c", r"\Delta = b^{2} - 4ac"),
        ("1/Delta", r"\frac{1}{\Delta}"),
        ("(-b + sqrt(Delta))/(2a)", r"\frac{-b + \sqrt{\Delta}}{2a}"),
        ("Delta(x)", r"\Delta(x)"),
        ("Delta > 0", r"\Delta > 0"),
        // the small one is a number
        ("1/delta x", r"\frac{1}{\delta}x"),
    ]);
    // and what comes back from a saved equation is typed so that it stays
    for latex in [r"\frac{\Delta y}{\Delta x}", r"\Delta x^{2}", r"\lim_{\Delta x \to 0} \frac{\Delta y}{\Delta x}", r"\Delta\theta", r"m\Delta v"] {
        assert_eq!(plain_to_latex(&latex_to_plain(latex)).unwrap(), latex);
    }
}

/// The same capital or Greek letter above and below, both times with brackets: a function.
#[test]
fn the_same_function_above_and_below() {
    typing(&[
        ("E(X)/E(Y)", r"\frac{E(X)}{E(Y)}"),
        ("2E(X)/E(Y)", r"\frac{2E(X)}{E(Y)}"),
        ("E[X]/E[Y]", r"\frac{E[X]}{E[Y]}"),
        ("phi(n)/phi(m)", r"\frac{\phi(n)}{\phi(m)}"),
        ("C(n, k)/C(m, k)", r"\frac{C(n, k)}{C(m, k)}"),
        ("T_1(a)/T_2(b)", r"\frac{T_{1}(a)}{T_{2}(b)}"),
        // only the letter: as before
        ("1/x(x + 1)", r"\frac{1}{x}(x + 1)"),
        ("a(b + c)/a(d + e)", r"\frac{a(b + c)}{a}(d + e)"),
        ("pi(b + c)/pi(d + e)", r"\frac{\pi(b + c)}{\pi}(d + e)"),
        ("A/E(Y + 1)", r"\frac{A}{E}(Y + 1)"),
        ("(E(X)/E)(Y)", r"\left( \frac{E(X)}{E} \right)(Y)"),
    ]);
    assert_eq!(latex_to_plain(r"\frac{E(X)}{E}(Y + 1)"), "((E(X))/E)(Y + 1)");
}
