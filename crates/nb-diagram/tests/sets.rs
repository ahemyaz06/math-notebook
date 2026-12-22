//! A graph as a book writes it, V = {a, b, c}, E = {{a, b}, {b, c}}, and the vertices and edges it
//! is. The answers were worked out by hand.

use nb_diagram::Diagram;

/// A graph in short: its vertices, then its edges (A-B, and A>B for an arrow), with their labels.
fn short(d: &Diagram) -> String {
    let name = |i: usize| d.points[i].name.as_str();
    let points: Vec<&str> = d.points.iter().map(|p| p.name.as_str()).collect();
    let label = |l: &str| if l.is_empty() { String::new() } else { format!("[{l}]") };
    let links: Vec<String> = d.links.iter().map(|l| format!("{}{}{}{}", name(l.from), if l.arrow { ">" } else { "-" }, name(l.to), label(&l.label))).collect();
    format!("{} | {}", points.join(" "), links.join(" ")).trim_end().to_string()
}

fn all(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(typed, want)| {
            let got = match Diagram::read(typed) {
                Ok(d) => short(&d),
                Err(e) => format!("refused: {e}"),
            };
            (got != *want).then(|| format!("{typed:?}\n  wanted {want}\n  got    {got}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_vertices_and_the_edges() {
    all(&[
        ("V = {a, b, c}, E = {{a, b}, {b, c}}", "a b c | a-b b-c"),
        ("V={a,b,c,d};E={{a,b},{c,b}}", "a b c d | a-b b-c"),
        ("E = {{a, b}, {b, c}}\nV = {a, b, c, d}", "a b c d | a-b b-c"),
        ("V = {a, b, c} E = {{a, b}}", "a b c | a-b"),
        // round brackets are a pair in order: the first goes to the second
        ("V = {1, 2, 3}, E = {(1, 2), (2, 3), (3, 3)}", "1 2 3 | 1>2 2>3 3>3"),
        // no edges
        ("V = {a, b, c}", "a b c |"),
        ("V = {a, b}, E = {}", "a b |"),
        ("V = {a, b}, E = \u{2205}", "a b |"),
        // only the edges: the vertices are theirs
        ("E = {{a, b}, {b, c}}", "a b c | a-b b-c"),
        ("{{a, b}, {b, c}}", "a b c | a-b b-c"),
        ("{a, b}, {b, c}", "a b c | a-b b-c"),
        ("(a, b), (b, c)", "a b c | a>b b>c"),
        ("(a, b)", "a b | a>b"),
        ("{a, b}, {a, b}, {a, a}", "a b | a-a a-b a-b"),
        ("V = {New York, Boston, Room 5}, E = {{New York, Boston}}", "Boston New York Room 5 | Boston-New York"),
    ]);
}

#[test]
fn the_words_round_them() {
    all(&[
        ("G = (V, E), V = {a, b}, E = {{a, b}}", "a b | a-b"),
        ("G = (V, E) where V = {a, b} and E = {{a, b}}", "a b | a-b"),
        ("Let G = (V, E) with V = {a, b}, and E = {{a, b}}", "a b | a-b"),
        ("V(G) = {a, b}, E(G) = {{a, b}}", "a b | a-b"),
        // from a .tex file
        (r"V = \{a, b\}, E = \{\{a, b\}\}", "a b | a-b"),
        // a relation on a set, and the two sides of a bipartite graph
        ("A = {1, 2, 3}, R = {(1, 1), (1, 2)}", "1 2 3 | 1>1 1>2"),
        ("R = {(1, 1), (1, 2)}", "1 2 | 1>1 1>2"),
        ("X = {a, b}, Y = {c, d}, E = {{a, c}, {b, d}}", "a b c d | a-c b-d"),
        ("V_1 = {a}, V_2 = {b}, E = {{a, b}}", "a b | a-b"),
        ("G = ({a, b, c}, {{a, b}, {b, c}})", "a b c | a-b b-c"),
        ("({1, 2}, {(1, 2)})", "1 2 | 1>2"),
        ("vertices = {a, b, c}, edges = {{a, b}}", "a b c | a-b"),
        ("Vertices {a, b} and edges {a-b}", "a b | a-b"),
        // whole sentences
        ("Let A = {1, 2, 3}. R = {(1, 2)}.", "1 2 3 | 1>2"),
        ("Let A = {1, 2, 3} and let R = {(1, 2), (2, 2)}. ", "1 2 3 | 1>2 2>2"),
        ("R = {(1, 2)} on A = {1, 2, 3}", "1 2 3 | 1>2"),
    ]);
}

#[test]
fn short_ways_to_write_an_edge() {
    all(&[
        ("V = {a, b, c}, E = {ab, bc}", "a b c | a-b b-c"),
        ("E = {ab, bc}", "a b c | a-b b-c"),
        ("V = {1, 2, 3}, E = {12, 23}", "1 2 3 | 1-2 2-3"),
        // edges that have names
        ("e1 = {a, b}, e2 = {b, c}, e3 = {a, b}", "a b c | a-b[e1] a-b[e3] b-c[e2]"),
        ("V = {a, b, c}, E = {e1, e2}, e1 = {a, b}, e2 = (b, c)", "a b c | a-b[e1] b>c[e2]"),
        // the notebook's own way, beside a set or in one
        ("V = {a, b, c, d}, a-b, b->c 5", "a b c d | a-b b>c[5]"),
        ("E = {a-b, b-c 5, c->a: x}", "a b c | a-b b-c[5] c>a[x]"),
        // a number or a name after the pair
        ("{a, b} 5, {b, c} 7", "a b c | a-b[5] b-c[7]"),
        ("V = {a, b, c}, E = {{a, b}: 5, (b, c): -2.5, {a, c}: e1}", "a b c | a-b[5] a-c[e1] b>c[-2.5]"),
        ("(a, b): e1", "a b | a>b[e1]"),
        ("E = {{a, b} 12 km}", "a b | a-b[12 km]"),
    ]);
}

/// What can be read two ways is not guessed, and a slip is named.
#[test]
fn slips() {
    all(&[
        ("V = {a, b}, E = {{a, c}}", "refused: c is on an edge, but it is not in the set of vertices. Add it there, or change the edge."),
        ("V = {a, b}, a-b, b-c", "refused: c is on an edge, but it is not in the set of vertices. Add it there, or change the edge."),
        ("V = {a, b}, x", "refused: x is not in the set of vertices. Add it there."),
        ("{a, b}", "refused: {a, b}: for an edge write a-b. For vertices without an edge write V = {a, b}."),
        ("{a, b, c}", "refused: {a, b, c}: an edge has two vertices. For vertices without an edge write V = {a, b, c}."),
        ("E = {{a, b, c}}", "refused: {a, b, c}: an edge has two vertices, such as {a, b}."),
        ("E = {(a, b, 5)}", "refused: (a, b, 5): an edge has two vertices, such as (a, b). For an edge with a number write a->b 5."),
        ("E = {{a}}", "refused: {a}: an edge has two vertices. For one from a to itself write {a, a}."),
        ("E = {{}}", "refused: {}: an edge has two vertices, such as {a, b}."),
        ("E = {a, b}", "refused: E = {a, b}: each edge needs brackets of its own, such as E = {{a, b}}."),
        ("V = {a, b, c}, E = {a, b}", "refused: E = {a, b}: each edge needs brackets of its own, such as E = {{a, b}}."),
        ("E = {e1, e2}", "refused: e1: which two vertices does this edge join? Write it as {a, b}, or add e1 = {a, b}."),
        ("V = {v1, v2}, E = {e1}", "refused: e1: which two vertices does this edge join? Write it as {a, b}, or add e1 = {a, b}."),
        ("V = {a, b, c}, E = {ab, bd}", "refused: d is on an edge, but it is not in the set of vertices. Add it there, or change the edge."),
        ("e1 = {a, b, c}", "refused: {a, b, c}: an edge has two vertices, such as {a, b}."),
        ("V = {a-b, c}", "refused: a-b: this set holds the vertices. Put the edges in E = {{a, b}}, or beside it."),
        ("V = {1, 2, ..., 10}", "refused: ...: the notebook cannot fill in what the dots stand for. Write all of them."),
        ("1, 2, \u{2026}, 10", "refused: \u{2026}: the notebook cannot fill in what the dots stand for. Write all of them."),
        ("V = {a, b} 5", "refused: 5 after {a, b}: put a comma between them."),
        ("{a, b} e1", "refused: e1 after {a, b}: put a comma between them, or a colon if it is the edge's name."),
        ("R = {(a, b): a divides b}", "refused: : a divides b: the notebook cannot work out a set from a rule. Write out what is in it."),
        ("e1 = {a, b}: 5", "refused: 5 after {a, b}: this edge has the name e1 already."),
        ("V = {a, b}, E = {a b}", "refused: a b: which two vertices does this edge join? Write it as {a, b}."),
        ("E = [a, b]", "refused: A set is written with { and }, such as V = {a, b}."),
        ("V = {a, b}, E = [a-b]", "refused: A set is written with { and }, such as V = {a, b}."),
        ("{}", "refused: {}: an edge has two vertices, such as {a, b}."),
        ("V = {a, b", "refused: There is a { without its }."),
        ("V = {a, b}}", "refused: There is a } without its {."),
        ("E = {(a, b}, {b, c)}", "refused: A ( ends with a }."),
        ("V {a, b}", "refused: V {a, b}: write = between them, such as V = {a, b}."),
        ("Draw V = {a, b}", "refused: Draw V: the name of a set is one word, such as V = {a, b}."),
        ("V = {{a, b}, c}", "refused: c: which two vertices does this edge join? Write it as {a, b}, or add c = {a, b}."),
        ("E = {{{a, b}, c}}", "refused: {{a, b}, c}: an edge has two vertices, such as {a, b}."),
        ("R = {(a, b) | a < b}", "refused: | a < b: the notebook cannot work out a set from a rule. Write out what is in it."),
        ("R = {(a, b) : a < b}", "refused: : a < b: the notebook cannot work out a set from a rule. Write out what is in it."),
        ("V = {x | x < 5}", "refused: x | x < 5: the notebook cannot work out a set from a rule. Write out what is in it."),
        ("E = {{a, b} {b, c}}", "a b c | a-b b-c"),
        ("E = {{a, b} b}", "refused: b after {a, b}: put a comma between them."),
        ("G = ({a, b})", "refused: ({a, b}): a graph is written with both its sets, such as G = ({a, b}, {{a, b}})."),
        ("G = (a, b, c)", "refused: (a, b, c): a set is written with { and }, such as V = {a, b}."),
        ("{{{{{{a, b}}}}}}", "refused: There are too many brackets inside each other."),
    ]);
}

/// 1,000 graphs made at random, written as sets in a random way and read back.
#[test]
fn any_graph_as_sets() {
    const NAMES: [&str; 8] = ["1", "2", "10", "a", "B", "b2", "New York", "x_1"];
    let mut seed = 20261222u64;
    let mut pick = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for round in 0..1000 {
        let edges: Vec<(usize, usize, bool)> = (0..pick(8)).map(|_| (pick(8), pick(8), pick(2) == 0)).collect();
        let space = [" ", "", "  "][pick(3)];
        let sets: Vec<String> = edges.iter().map(|(a, b, arrow)| if *arrow { format!("({},{space}{})", NAMES[*a], NAMES[*b]) } else { format!("{{{},{space}{}}}", NAMES[*a], NAMES[*b]) }).collect();
        let v = format!("V{space}={space}{{{}}}", NAMES.join(&format!(",{space}")));
        let e = format!("E{space}={space}{{{}}}", sets.join(&format!("{space},{space}")));
        let between = [", ", "\n", "; ", " and ", " "][pick(5)];
        let typed = if pick(2) == 0 { format!("{v}{between}{e}") } else { format!("{e}{between}{v}") };
        let d = Diagram::read(&typed).unwrap_or_else(|m| panic!("round {round}: {typed:?}: {m}"));
        assert_eq!(d.points.len(), 8, "round {round}: {typed:?}");
        let place = |i: usize| NAMES.iter().position(|n| *n == d.points[i].name).unwrap();
        let mut got: Vec<_> = d.links.iter().map(|l| (place(l.from), place(l.to), l.arrow)).collect();
        // (an edge without an arrow has no first vertex)
        let mut want: Vec<_> = edges.iter().map(|&(a, b, arrow)| if arrow { (a, b, true) } else { (a.min(b), a.max(b), false) }).collect();
        for l in got.iter_mut().filter(|l| !l.2) {
            (l.0, l.1) = (l.0.min(l.1), l.0.max(l.1));
        }
        got.sort();
        want.sort();
        assert_eq!(got, want, "round {round}: {typed:?}");
    }
}

/// Brackets inside brackets without end are refused, and do not stop the program.
#[test]
fn a_hundred_thousand_brackets() {
    for bracket in ["{", "("] {
        assert_eq!(Diagram::read(&bracket.repeat(100_000)).unwrap_err(), "There are too many brackets inside each other.");
    }
    assert!(Diagram::read(&"{a,b}".repeat(100_000)).is_err());
}

/// Any text gets an answer: a graph, or a sentence that says what is in the way.
#[test]
fn any_text_has_an_answer() {
    const PARTS: [&str; 27] = [
        "{", "}", "(", ")", "{", "}", ",", ", ", ";", "\n", "=", " = ", ":", ".", " ", "|", "-", "->", "a", "b", "1", "V", "E", "V = {", "E = {", "\u{2205}", "\u{e9}",
    ];
    let mut seed = 5u64;
    for _ in 0..200_000 {
        let mut typed = String::new();
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut left = seed;
        for _ in 0..(seed >> 60) {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            left ^= seed >> 33;
            typed += PARTS[(left % 27) as usize];
        }
        match Diagram::read(&typed) {
            Ok(d) => assert!(!d.points.is_empty(), "{typed:?}"),
            Err(e) => assert!(e.ends_with('.') && e.len() > 10, "{typed:?}: {e:?}"),
        }
    }
}
