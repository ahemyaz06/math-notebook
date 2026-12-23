//! Discrete maths typed as words: logic (p and q), sets (A union B), whole numbers (a mod n) and
//! counting (n choose k). The LaTeX expected here was written by hand, not taken from the program.
//!
//! Two promises are tested as well as the words themselves:
//! - an equation without these words is read exactly as before (letters stay letters);
//! - `typed_form` gives the typed words only when typing them gives the same equation again.

use nb_maths::equation::{latex_to_plain, mixed_to_latex, parse_plain, plain_to_latex, typed_form};
use nb_maths::graph::Function;
use nb_maths::linecheck::{Source, check_line};

/// Every wrong answer at once, not only the first: (what was given, what it should make, what it made).
fn all_right<T: PartialEq + std::fmt::Debug>(answers: impl IntoIterator<Item = (String, T, T)>) {
    let wrong: Vec<String> = answers.into_iter().filter(|(_, right, got)| right != got).map(|(what, right, got)| format!("{what}\n   should be {right:?}\n   but is    {got:?}")).collect();
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
fn typing(typed: &str, latex: &str) -> (String, Result<String, String>, Result<String, String>) {
    (format!("typing {typed}"), Ok(latex.into()), plain_to_latex(typed).map_err(|e| e.0))
}
fn reading(latex: &str, typed: &str) -> (String, Result<String, String>, Result<String, String>) {
    (format!("reading {latex}"), Ok(typed.into()), Ok(latex_to_plain(latex)))
}

/// Typed text and the LaTeX it makes. Read back, the LaTeX gives the same text again.
const BOTH_WAYS: &[(&str, &str)] = &[
    // logic
    ("p and q", r"p \land q"),
    ("p or q", r"p \lor q"),
    ("not p", r"\lnot p"),
    ("p xor q", r"p \oplus q"),
    ("p implies q", r"p \implies q"),
    ("p iff q", r"p \iff q"),
    ("p -> q", r"p \to q"),
    ("p <-> q", r"p \leftrightarrow q"),
    ("therefore q", r"\therefore q"),
    ("p and not q", r"p \land \lnot q"),
    ("not (p and q) iff not p or not q", r"\lnot (p \land q) \iff \lnot p \lor \lnot q"),
    ("(p or q) and (p or r)", r"(p \lor q) \land (p \lor r)"),
    ("(p -> q) and p implies q", r"(p \to q) \land p \implies q"),
    // for all, there exists
    ("forall x in integers, x^2 >= 0", r"\forall x \in \mathbb{Z}, x^{2} \ge 0"),
    ("forall x exists y (x < y)", r"\forall x \exists y (x < y)"),
    ("exists n in naturals, n > 5", r"\exists n \in \mathbb{N}, n > 5"),
    ("not forall x P(x) iff exists x not P(x)", r"\lnot \forall x P(x) \iff \exists x \lnot P(x)"),
    ("forall epsilon > 0 exists delta > 0", r"\forall \epsilon > 0 \exists \delta > 0"),
    ("exists! x in A, P(x)", r"\exists! x \in A, P(x)"),
    ("chi(G) <= 4", r"\chi(G) \le 4"),
    ("psi(n) = 2n", r"\psi(n) = 2n"),
    ("Pr(A | B) = 0.5", r"\Pr(A \mid B) = 0.5"),
    // sets
    ("x in A", r"x \in A"),
    ("x notin A", r"x \notin A"),
    ("A subset B", r"A \subset B"),
    ("A subseteq B", r"A \subseteq B"),
    ("A not subset B", r"A \not\subset B"),
    ("A not subseteq B", r"A \nsubseteq B"),
    ("A superset B", r"A \supset B"),
    ("A superseteq B", r"A \supseteq B"),
    ("A union B", r"A \cup B"),
    ("A intersect B", r"A \cap B"),
    ("A setminus B", r"A \setminus B"),
    ("A times B", r"A \times B"),
    ("A - B", "A - B"),
    ("emptyset subseteq A", r"\emptyset \subseteq A"),
    ("{}", r"\{\}"),
    ("{1, 2, 3}", r"\{1, 2, 3\}"),
    ("x in {1, 2, 3}", r"x \in \{1, 2, 3\}"),
    ("{x | x > 0}", r"\{x \mid x > 0\}"),
    ("{x : x > 0}", r"\{x : x > 0\}"),
    ("{x in integers | x > 0}", r"\{x \in \mathbb{Z} \mid x > 0\}"),
    ("{2k | k in integers}", r"\{2k \mid k \in \mathbb{Z}\}"),
    ("{(x, y) | x < y}", r"\{(x, y) \mid x < y\}"),
    ("{x | |x| < 2}", r"\{x \mid |x| < 2\}"),
    ("S = {x | x > 0}", r"S = \{x \mid x > 0\}"),
    ("S = {x in reals | x^2 = 4}", r"S = \{x \in \mathbb{R} \mid x^{2} = 4\}"),
    ("A union B = {x | x in A or x in B}", r"A \cup B = \{x \mid x \in A \lor x \in B\}"),
    ("|A union B| = |A| + |B| - |A intersect B|", r"|A \cup B| = |A| + |B| - |A \cap B|"),
    ("P(A union B) = P(A) + P(B)", r"P(A \cup B) = P(A) + P(B)"),
    ("overline(A union B) = overline(A) intersect overline(B)", r"\overline{A \cup B} = \overline{A} \cap \overline{B}"),
    ("bar(x)", r"\bar{x}"),
    ("(a, b) in A times B", r"(a, b) \in A \times B"),
    ("R subseteq A times A", r"R \subseteq A \times A"),
    ("integers^+", r"\mathbb{Z}^{+}"),
    ("2 integers", r"2\mathbb{Z}"),
    ("x in rationals", r"x \in \mathbb{Q}"),
    // functions
    ("f : A -> B", r"f : A \to B"),
    ("f : integers -> integers", r"f : \mathbb{Z} \to \mathbb{Z}"),
    ("(f circ g)(x) = f(g(x))", r"(f \circ g)(x) = f(g(x))"),
    ("90^circ", r"90^{\circ}"),
    // whole numbers
    ("a mod n = r", r"a \bmod n = r"),
    ("a equiv b (mod n)", r"a \equiv b\pmod{n}"),
    ("a not equiv b (mod n)", r"a \not\equiv b\pmod{n}"),
    ("a | b", r"a \mid b"),
    ("a | b and b | c implies a | c", r"a \mid b \land b \mid c \implies a \mid c"),
    ("a not divides b", r"a \nmid b"),
    ("gcd(a, b) = 1", r"\gcd(a, b) = 1"),
    ("lcm(4, 6) = 12", r"\operatorname{lcm}(4, 6) = 12"),
    // counting
    ("binom(n, k)", r"\binom{n}{k}"),
    ("binom(n, k) = (n!)/(k!(n - k)!)", r"\binom{n}{k} = \frac{n!}{k!(n - k)!}"),
    ("sum_(k = 0)^n binom(n, k) = 2^n", r"\sum_{k = 0}^{n} \binom{n}{k} = 2^{n}"),
    // points and links
    ("deg(v) = 3", r"\deg(v) = 3"),
    ("sum_(v in V) deg(v) = 2|E|", r"\sum_{v \in V} \deg(v) = 2|E|"),
    ("a sim b", r"a \sim b"),
    ("G cong H", r"G \cong H"),
    // the same words in calculus: between plain comparisons books print "or" and "and" as words
    ("x = 2 or x = 3", r"x = 2 \text{ or } x = 3"),
    ("x > 0 and x < 5", r"x > 0 \text{ and } x < 5"),
    ("x = 1 or x = 2 or x = 3", r"x = 1 \text{ or } x = 2 \text{ or } x = 3"),
    ("{x | x < 0 or x > 2}", r"\{x \mid x < 0 \text{ or } x > 2\}"),
    // ... but in a line of logic they are its signs, like the rest of the line
    ("not (x = 2 or x = 3)", r"\lnot (x = 2 \lor x = 3)"),
    ("x in A or x > 3", r"x \in A \lor x > 3"),
    ("(-inf, 3) union (3, inf)", r"(-\infty, 3) \cup (3, \infty)"),
    ("x in (-inf, 3) union (3, inf)", r"x \in (-\infty, 3) \cup (3, \infty)"),
    ("t in [0, 4]", r"t \in [0, 4]"),
];

#[test]
fn a_typed_word_makes_its_sign_and_reads_back() {
    let mut bad = Vec::new();
    for (typed, latex) in BOTH_WAYS {
        match plain_to_latex(typed) {
            Ok(l) if l == *latex => {}
            other => bad.push(format!("typing {typed}\n   wanted {latex}\n   got    {other:?}")),
        }
        let back = latex_to_plain(latex);
        if back != *typed {
            bad.push(format!("reading {latex}\n   wanted {typed}\n   got    {back}"));
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn other_ways_to_type_the_same_sign() {
    let cases = [
        ("for all x in reals, x + 0 = x", r"\forall x \in \mathbb{R}, x + 0 = x"),
        ("x + 0 = x for all x > 0", r"x + 0 = x \; \forall x > 0"),
        ("there exists x in A", r"\exists x \in A"),
        ("x not in A", r"x \notin A"),
        ("A intersection B", r"A \cap B"),
        ("A cup B", r"A \cup B"),
        ("A cap B", r"A \cap B"),
        ("A set minus B", r"A \setminus B"),
        ("empty set", r"\emptyset"),
        ("a divides b", r"a \mid b"),
        ("n choose k", r"\binom{n}{k}"),
        ("2n choose n", r"\binom{2n}{n}"),
        ("n choose k = n!/(k!(n - k)!)", r"\binom{n}{k} = \frac{n!}{k!(n - k)!}"),
        ("(n choose k) x^k y^(n - k)", r"\binom{n}{k}x^{k}y^{n - k}"),
        ("(n + 1) choose (k + 1)", r"\binom{n + 1}{k + 1}"),
        ("n choose k + n choose (k + 1) = (n + 1) choose (k + 1)", r"\binom{n}{k} + \binom{n}{k + 1} = \binom{n + 1}{k + 1}"),
        ("sum_(k=0)^n (n choose k) = 2^n", r"\sum_{k = 0}^{n} \binom{n}{k} = 2^{n}"),
        ("f: A -> B", r"f : A \to B"),
        ("exists x in A : x > 0", r"\exists x \in A : x > 0"),
        ("3 times 4", r"3 \times 4"),
        ("cases(1, x < 0 or x > 2; 0, otherwise)", r"\begin{cases} 1 & x < 0 \text{ or } x > 2 \\ 0 & \text{otherwise} \end{cases}"),
        ("= p and q", r"= p \land q"),
        ("p and q.", r"p \land q"),
    ];
    for (typed, latex) in cases {
        assert_eq!(plain_to_latex(typed).as_deref(), Ok(latex), "typing {typed}");
    }
}

#[test]
fn a_pasted_sign_is_read_as_its_word() {
    let cases = [
        ("p ∧ q", r"p \land q"),
        ("¬p ∨ q", r"\lnot p \lor q"),
        ("p ⊕ q", r"p \oplus q"),
        ("p → q", r"p \to q"),
        ("p ⇒ q", r"p \implies q"),
        ("p ⇔ q", r"p \iff q"),
        ("p ↔ q", r"p \leftrightarrow q"),
        ("∀x ∈ ℤ, x² ≥ 0", r"\forall x \in \mathbb{Z}, x^{2} \ge 0"),
        ("∃y (y > x)", r"\exists y (y > x)"),
        ("A ∪ B ⊆ C", r"A \cup B \subseteq C"),
        ("A ∩ B = ∅", r"A \cap B = \emptyset"),
        ("x ∉ A ∖ B", r"x \notin A \setminus B"),
        ("A × B", r"A \times B"),
        ("a ≡ b (mod n)", r"a \equiv b\pmod{n}"),
        ("f ∘ g", r"f \circ g"),
        ("a ∣ b", r"a \mid b"),
        // between numbers and small letters × is an ordinary multiplication, as before
        ("3 × 4", r"3 \cdot 4"),
        ("l × w", "lw"),
    ];
    for (typed, latex) in cases {
        assert_eq!(plain_to_latex(typed).as_deref(), Ok(latex), "pasting {typed}");
    }
}

#[test]
fn other_latex_of_the_same_sign_reads_as_the_same_word() {
    let cases = [
        (r"p \wedge q", "p and q"),
        (r"p \vee q", "p or q"),
        (r"\neg p", "not p"),
        (r"p \Rightarrow q", "p implies q"),
        (r"p\Rightarrow q", "p implies q"),
        (r"p \Leftrightarrow q", "p iff q"),
        (r"p \rightarrow q", "p -> q"),
        (r"x \not\in A", "x notin A"),
        (r"x\in A\cup B", "x in A union B"),
        (r"A \not\subseteq B", "A not subseteq B"),
        (r"\varnothing", "emptyset"),
        (r"a \equiv b \pmod n", "a equiv b (mod n)"),
        (r"a \equiv b \pmod{12}", "a equiv b (mod 12)"),
        (r"\left\{ x \mid x > 0 \right\}", "{ x | x > 0 }"),
        (r"f\colon A \to B", "f : A -> B"),
        (r"a \not= b", "a != b"),
        (r"3 \times 4", "3 * 4"),
        (r"V = l \times w", "V = l * w"),
        (r"\mathbb{R} \times \mathbb{R}", "reals times reals"),
        (r"\{1, 2\} \times \{3, 4\}", "{1, 2} times {3, 4}"),
    ];
    for (latex, typed) in cases {
        assert_eq!(latex_to_plain(latex), typed, "reading {latex}");
    }
}

#[test]
fn letters_stay_letters() {
    // what each of these gave before the words existed: inches, names in a subscript, words run
    // together, and brackets used as before
    let cases = [
        ("V = 20 in^3", "V = 20in^{3}"),
        ("x = 5 in", "x = 5in"),
        ("5 in + 3 in", "5in + 3in"),
        ("12 in = 1", "12in = 1"),
        ("(5 in)(3 in)", "(5in)(3in)"),
        ("5 in * 3 in", "5in \\cdot 3in"),
        ("v = 3 in/s", "v = 3i\\frac{n}{s}"),
        ("V_in", "V_{i}n"),
        ("pandq", "pandq"),
        ("xinA", "xinA"),
        ("nor", "nor"),
        ("30 deg", "30deg"),
        ("2 bar", "2bar"),
        ("{a, b}", "\\{a, b\\}"),
        ("a|b|c", "a|b|c"),
        ("|x| + |y|", "|x| + |y|"),
        ("binomial", "binomial"),
    ];
    for (typed, latex) in cases {
        let got = plain_to_latex(typed);
        if typed == "v = 3 in/s" {
            // (the fraction takes what is before it: only that no sign appears matters here)
            assert!(!got.clone().unwrap().contains(r"\in"), "{got:?}");
            continue;
        }
        assert_eq!(got.as_deref(), Ok(latex), "typing {typed}");
    }
}

#[test]
fn intervals_after_a_function_are_still_intervals() {
    let cases = [
        ("y = sin x, x in [0, 2pi]", r"y = \sin x, \quad x \in [0, 2\pi]"),
        ("y = x^2 for 0 < x < 1", r"y = x^{2}, \quad \text{for } 0 < x < 1"),
        ("y = x^2 {0 < x < 1}", r"y = x^{2}, \quad 0 < x < 1"),
        ("x in [0, inf)", r"x \in [0, \infty)"),
    ];
    for (typed, latex) in cases {
        assert_eq!(plain_to_latex(typed).as_deref(), Ok(latex), "typing {typed}");
    }
    assert!(plain_to_latex("y = x, x in {0, 1}").unwrap_err().0.starts_with("Curly braces make a set"));
}

#[test]
fn a_mistake_says_what_is_wrong() {
    let cases = [
        ("p and", "ends too early"),
        ("and q", "and"),
        ("p => q", "implies"),
        ("x => 3", ">="),
        ("n + 1 choose k", "brackets"),
        ("n choose k + 1", "brackets"),
        ("x in A such that x > 0", "\"such\" is a word"),
        ("(p and q", "Expected \")\""),
        ("{x | x > 0", "Expected \"}\""),
        ("overline A", "overline(A)"),
    ];
    for (typed, part) in cases {
        match plain_to_latex(typed) {
            Err(e) => assert!(e.0.contains(part), "{typed}: {}", e.0),
            Ok(l) => panic!("{typed} was read as {l}"),
        }
    }
}

#[test]
fn a_sentence_is_not_read_as_logic() {
    for text in ["Two in a row: a^2 + b^2", "Problem 3: x", "a: b"] {
        assert!(plain_to_latex(text).is_err(), "{text} became {:?}", plain_to_latex(text));
    }
}

#[test]
fn a_very_deep_line_is_answered_quickly() {
    // (with room to spare: a test build uses several times the stack that the program does)
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(|| {
            // each try at a reading must not double the work at every bracket
            let start = std::time::Instant::now();
            let _ = plain_to_latex(&"{a | ".repeat(60));
            let _ = plain_to_latex(&"a | (".repeat(60));
            let _ = plain_to_latex(&format!("p and {}", "a | (b".repeat(60)));
            assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
            // one that goes on and on is refused; it used to end the program
            for line in ["(".repeat(5000), format!("p and {}", "(".repeat(5000)), format!("{}x{}", "(".repeat(300), ")".repeat(300))] {
                assert!(plain_to_latex(&line).unwrap_err().0.contains("too many brackets"));
            }
            assert!(plain_to_latex(&format!("{}x{}", "(".repeat(60), ")".repeat(60))).is_ok());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn graphs_and_the_line_check_do_not_guess_at_logic() {
    for latex in [r"A \cup B", r"p \land q", r"y = x \bmod 2", r"\forall x, x > 0", r"y = \{x \mid x > 0\}"] {
        let e = Function::from_latex(latex).expect_err(latex);
        assert!(!e.is_empty());
    }
    // 156 degrees F is a temperature, not 156 times a letter F
    assert!(Function::from_latex(r"156^{\circ} F").unwrap_err().contains("\"degrees\""));
    // a multiplication written with times is still a number: the area of a 3 by x box
    let f = Function::from_latex(r"y = 3 \times x").unwrap();
    assert_eq!(f.y(2.0), 6.0);
    let source = |l: &str| Source { plain: latex_to_plain(l), latex: Some(l.to_string()) };
    let v = check_line(&source(r"\lnot p \lor q"), Some(&source(r"p \implies q")), &[]);
    assert_eq!(v.message, "Could not check this line. This line has \"or\" in it, which the check cannot work out.");
    // "or" was read as the letters o and r, and f composed with g as f times o times g: each of
    // these correct lines was called wrong
    for (latex, verdict) in [
        (r"\lim_{x \to \infty} f(x) = L \mbox{ or } \lim_{x \to -\infty} f(x) = L", "alone"),
        (r"F = f \circ g", "unsure"),
        (r"\sin(30^\circ) = \frac{1}{2}", "unsure"),
    ] {
        assert_eq!(check_line(&source(latex), None, &[]).verdict, verdict, "{latex}");
    }
    // V = L times W is checked as the multiplication it is
    let v = check_line(&source(r"V = 2 \cdot W \cdot L"), Some(&source(r"V = L \times W \times 2")), &[]);
    assert_eq!(v.verdict, "same", "{}", v.message);
}

#[test]
fn the_typed_form_is_given_only_when_nothing_is_lost() {
    // what makes no difference to the maths: colour, the full stop of a sentence, -(a/b) or (-a)/b
    for (latex, typed) in [
        (r"\textcolor{red}{x^{2}} + 1", "x^2 + 1"),
        (r"y = x^{2}.", "y = x^2."),
        (r"-\frac{\pi}{2} \le x \le \frac{\pi}{2}", "-pi/2 <= x <= pi/2"),
        (r"e^{-x/7}", "e^(-x/7)"),
    ] {
        assert_eq!(typed_form(latex).as_deref(), Some(typed), "{latex}");
    }
    for (_, latex) in BOTH_WAYS {
        assert!(typed_form(latex).is_some(), "{latex} has a typed form: {}", latex_to_plain(latex));
    }
    // calculus: harmless differences of spelling do not matter
    for latex in [
        r"x^{2} + 1", r"y = \dfrac{1}{x}", r"a \cdot b", r"3 \times 4", r"x \geq 4", r"\left( x + 1 \right)^2", r"\int_0^1 x^2 \, dx",
        r"\lim\limits_{x \to 0} \frac{\sin x}{x}", r"f(x) = \begin{cases} 1 & \text{if } x < 0 \\ 0 & \text{otherwise} \end{cases}",
        r"y = \sin x, \quad x \in [0, 2\pi]", r"2\frac{1}{2}", r"p \Rightarrow q", r"\varnothing", r"x > 0 \text{ and } x < 5", r"y = \lfloor x \rfloor",
        r"\int x^2 \, \mathrm{d}x", r"\sin(30^\circ)", r"\underline{\hspace{2cm}}",
    ] {
        assert_eq!(typed_form(latex), Some(latex_to_plain(latex)), "{latex}");
    }
    // something would be lost: a hat, words, an arrow over a letter, a matrix, a sign with no word
    for latex in [
        r"\hat{x} = 2", r"x = \text{DNE}", r"\vec{v} + \vec{w}", r"\begin{Bmatrix} 1 & 2 \\ 3 & 4 \end{Bmatrix}", r"\mathbb{P}(A)",
        r"f(x) \text{ and } g(x)", r"\boxed{x = \frac{1}{2}}", r"5 \text{ cm}", r"\partial f", r"x \propto y", r"\frac{1}{", r"\mathbf{F} = m\mathbf{a}",
    ] {
        assert_eq!(typed_form(latex), None, "{latex} reads as {}", latex_to_plain(latex));
    }
}

#[test]
fn a_parsed_word_is_not_an_equals_sign() {
    // F9 and the graphs take Rel for = and <: a word of logic must never be one
    let tree = parse_plain("x in A").unwrap();
    assert!(!matches!(tree, nb_maths::equation::Node::Rel { .. }), "{tree:?}");
}

/// "Divides" is a statement of its own (3 | 12). In a calculus line, a bar without its partner is
/// a forgotten one, and saying nothing would turn |x - 3| into something else.
#[test]
fn a_forgotten_bar_is_still_an_error() {
    for typed in [
        "y = 2|x - 3", "f(x) = 3|x + 2", "g(x) = |x| + 3|x", "y < 2|x", "y = x^2|", "|x| + 3|y", "3|x| + 2|y", "lim_(x->0) 3|x", "lim_(x->0) x|x = 0",
        "int_0^2 x|x - 1 dx", "sum_(n=1)^5 2|n - 3", "sin(2|x)", "sqrt(2|x - 1)", "ln 2|x", "ln(2|x)", "(2|x - 3)^2", "e^(2|x)", "y = x^2, [0, 2|x]", "[0, 2|x]", "d/dx (2|x)", "1/(2|x)",
        "f(2|x)", "2|x - 3)", "x|x - 1 >= 0", "2 <= 3|x",
    ] {
        let error = plain_to_latex(typed).expect_err(typed).0;
        assert!(["|", ")", "ends too early"].iter().any(|w| error.contains(w)), "{typed}: {error}");
    }
    // and these are what the bar is for
    for (typed, latex) in [
        ("3 | 12", r"3 \mid 12"), ("2 | n^2", r"2 \mid n^{2}"), ("a | b implies a | bc", r"a \mid b \implies a \mid bc"), ("n | a - b", r"n \mid a - b"),
        ("n | (a - b)", r"n \mid (a - b)"), ("(a | b) and (b | c)", r"(a \mid b) \land (b \mid c)"), ("not (2 | n)", r"\lnot (2 \mid n)"), ("a | b, b | c", r"a \mid b, b \mid c"),
        ("P(A | B)", r"P(A \mid B)"), ("{n in integers | 3 | n}", r"\{n \in \mathbb{Z} \mid 3 \mid n\}"), ("{x | |x| < 2}", r"\{x \mid |x| < 2\}"), ("d | gcd(a, b)", r"d \mid \gcd(a, b)"),
        ("P(A | B) = (P(A intersect B))/(P(B))", r"P(A \mid B) = \frac{P(A \cap B)}{P(B)}"), ("n = 2k iff 2 | n", r"n = 2k \iff 2 \mid n"),
    ] {
        assert_eq!(plain_to_latex(typed).as_deref(), Ok(latex), "{typed}");
    }
}

#[test]
fn a_slip_in_calculus_is_not_taken_for_logic() {
    let slips = [
        "lim_(t<->inf) h = 0", "y = x^2 =on [0, 5)", "y = x^2 ={0 < x < 2}", "S = {0 < x < 2}", "x |in (-inf, 2]", "in|t_0^1 t dx", "su|m_(n=1)^inf 2",
        "y = x, [0, 2x|3]", "f(x) = cases(1, x < 0; (2|x), x > 0)", "f(x) = cases(1, x < 0; 2|x, x > 0)", "f(x) = cases(1, x < 0; x, iff x > 2)",
    ];
    all_right(slips.map(|typed| (typed.to_string(), None, plain_to_latex(typed).ok())));
    // the bar is what is wrong here, not the bracket after it
    assert_eq!(plain_to_latex("(x|2)^2)").unwrap_err().0, "Expected \"|\" before \")\".");
    // but a sum over the divisors of n is a sum, and Collatz's rule asks whether 2 divides n
    let bars = [
        ("sum_(d | n) d", r"\sum_{d \mid n} d"), ("prod_(p | n) p", r"\prod_{p \mid n} p"), ("sum_(x in A) x", r"\sum_{x \in A} x"),
        ("f(n) = cases(n/2, 2 | n; 3n + 1, otherwise)", r"f(n) = \begin{cases} \frac{n}{2} & 2 \mid n \\ 3n + 1 & \text{otherwise} \end{cases}"),
    ];
    all_right(bars.iter().flat_map(|(typed, latex)| [typing(typed, latex), reading(latex, typed)]));
}

#[test]
fn a_name_or_inches_before_an_interval() {
    // V_in is a name and 20 in is a length: neither is the word "in"
    all_right([
        ("y = x_in, x in [-1, 1]", r"y = x_{i}n, \quad x \in [-1, 1]"), ("y = V_in, [0, 5]", r"y = V_{i}n, \quad x \in [0, 5]"),
        ("y = V_in on [0, 5]", r"y = V_{i}n, \quad x \in [0, 5]"), ("y = 2x_in {0 < x < 2}", r"y = 2x_{i}n, \quad 0 < x < 2"),
        ("y = 20 in, [0, 5]", r"y = 20in, \quad x \in [0, 5]"), ("y = 20 in on [0, 5]", r"y = 20in, \quad x \in [0, 5]"),
        ("x in (-inf, 2.]", r"x \in (-\infty, 2]"),
    ].map(|(typed, latex)| typing(typed, latex)));
}

#[test]
fn an_interval_or_a_set_can_belong_to_the_statement() {
    let cases = [
        ("(A union B) times C", r"(A \cup B) \times C"),
        ("A times (B times C)", r"A \times (B \times C)"),
        ("A × (B × C)", r"A \times (B \times C)"),
        ("S = T union {x | x > 2}", r"S = T \cup \{x \mid x > 2\}"),
        ("x^2 = 1 iff x in {-1, 1}", r"x^{2} = 1 \iff x \in \{-1, 1\}"),
        ("x^2 <= 1 iff x in [-1, 1]", r"x^{2} \le 1 \iff x \in [-1, 1]"),
        ("x^2 = x implies x in [0, 1]", r"x^{2} = x \implies x \in [0, 1]"),
        ("S = T union [0, 1]", r"S = T \cup [0, 1]"),
        ("A = [0, 2]", r"A = [0, 2]"),
        ("reals = (-inf, inf)", r"\mathbb{R} = (-\infty, \infty)"),
        ("forall x in {0, 1}", r"\forall x \in \{0, 1\}"),
        ("forall x in [0, 1]", r"\forall x \in [0, 1]"),
        ("x^2 >= 0 for all x > 0", r"x^{2} \ge 0 \; \forall x > 0"),
        ("x + 0 = x for all x in reals", r"x + 0 = x \; \forall x \in \mathbb{R}"),
        ("y = x^2 for x > 0 and x < 5", r"y = x^{2}, \quad \text{for } x > 0 \text{ and } x < 5"),
        ("f(x) = cases(x, x > 0 and x < 2; 0, otherwise)", r"f(x) = \begin{cases} x & x > 0 \text{ and } x < 2 \\ 0 & \text{otherwise} \end{cases}"),
    ];
    all_right(cases.iter().flat_map(|(typed, latex)| [typing(typed, latex), typing(&latex_to_plain(latex), latex)]));
    // and "and" in a condition still says where a graph is drawn
    let f = Function::from_latex(r"y = x^{2}, \quad \text{for } x > 0 \text{ and } x < 5").unwrap();
    assert_eq!((f.y(2.0), f.y(-1.0).is_nan(), f.y(6.0).is_nan()), (4.0, true, true));
    let f = Function::from_latex(r"f(x) = \begin{cases} x & x > 0 \text{ and } x < 2 \\ 0 & \text{otherwise} \end{cases}").unwrap();
    assert_eq!((f.y(1.0), f.y(3.0), f.y(-1.0)), (1.0, 0.0, 0.0));
}

#[test]
fn other_spellings_of_latex() {
    all_right([
        (r"x {\in} A", "x in A"), (r"\nexists x", "not exists x"), (r"\dbinom{n}{k}", "binom(n, k)"), (r"\mathbb Z", "integers"),
        (r"\mathbb{Z}_{n}", "integers_n"), (r"\mathbb{Z}^{+}", "integers^+"),
    ].map(|(latex, typed)| reading(latex, typed)));
    all_right([(r"{n \choose k}", r"\binom{n}{k}"), (r"\mathbb{Z}_{n}", r"\mathbb{Z}_{n}"), (r"\mathbb{Z}^{+}", r"\mathbb{Z}^{+}")].map(|(latex, again)| typing(&latex_to_plain(latex), again)));
    // LaTeX with typed words in it
    all_right([(r"\frac{1}{2} in rationals", r"\frac{1}{2} \in \mathbb{Q}"), (r"x \in A and y \in B", r"x \in A \land y \in B"), (r"\neg p or q", r"\lnot p \lor q")].map(|(mixed, latex)| (mixed.to_string(), Some(latex.to_string()), mixed_to_latex(mixed))));
    all_right([r"x \in A \land y \in B", r"V_{in} = 5", r"\mathbb{R} \setminus \{0\}", r"\sin(x)"].map(|whole| (whole.to_string(), None, mixed_to_latex(whole))));
}

#[test]
fn oplus_nmid_and_exists_one_are_words_too() {
    all_right([typing("p oplus q", r"p \oplus q"), typing("Pr(A | B) = Pr(A intersect B)/Pr(B)", r"\Pr(A \mid B) = \frac{\Pr(A \cap B)}{\Pr(B)}"), typing("5 nmid 12", r"5 \nmid 12"), typing("exists one x, P(x)", r"\exists! x, P(x)")]);
    // a forgotten bar after Pr is still an error, and children are no letter chi
    assert!(plain_to_latex("Pr(x | 2").is_err());
    assert!(plain_to_latex("p and children").is_err());
    all_right([typing("x chi", r"x\chi"), typing("2psi", r"2\psi")]);
}
