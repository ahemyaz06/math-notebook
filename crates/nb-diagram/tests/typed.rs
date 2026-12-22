//! What is typed, and the vertices and edges it is. The answers were worked out by hand.

use nb_diagram::Diagram;

/// A graph in short: its vertices, then its edges (A-B, and A>B for an arrow), with their labels.
fn short(d: &Diagram) -> String {
    let name = |i: usize| d.points[i].name.as_str();
    let points: Vec<&str> = d.points.iter().map(|p| p.name.as_str()).collect();
    let links: Vec<String> = d
        .links
        .iter()
        .map(|l| format!("{}{}{}{}", name(l.from), if l.arrow { ">" } else { "-" }, name(l.to), if l.label.is_empty() { String::new() } else { format!("[{}]", l.label) }))
        .collect();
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
fn edges() {
    all(&[
        ("A-B, B-C, C-A", "A B C | A-B A-C B-C"),
        ("A-B", "A B | A-B"),
        (" A - B ;B-C\nC-D ", "A B C D | A-B B-C C-D"),
        ("A-B,\r\n\r\n,C-D,", "A B C D | A-B C-D"),
        // a chain is the edges along it
        ("A-B-C-A", "A B C | A-B A-C B-C"),
        ("1-2-3-4", "1 2 3 4 | 1-2 2-3 3-4"),
    ]);
}

#[test]
fn arrows() {
    all(&[
        ("A->B, B->C", "A B C | A>B B>C"),
        ("A<-B", "A B | B>A"),
        ("A<->B", "A B | A>B B>A"),
        ("A->B->C->A", "A B C | A>B B>C C>A"),
        ("A -> B, B - C", "A B C | A>B B-C"),
        ("A<-B->C", "A B C | B>A B>C"),
    ]);
}

/// Word turns "--" into a long dash and "->" into an arrow sign; other programs write "--" and "-->".
#[test]
fn other_dashes_and_arrows() {
    all(&[
        ("A–B, B—C, C−D, D‑E, E--F", "A B C D E F | A-B B-C C-D D-E E-F"),
        ("A→B, B←C, C↔D", "A B C D | A>B C>B C>D D>C"),
        ("A-->B, B<--C, C<-->D", "A B C D | A>B C>B C>D D>C"),
    ]);
}

#[test]
fn a_number_or_a_name_on_an_edge() {
    all(&[
        ("A-B 5, B-C 2.5", "A B C | A-B[5] B-C[2.5]"),
        ("A-B: 5, B-C:7", "A B C | A-B[5] B-C[7]"),
        ("A-B: e1, A-C: R1 5 ohm", "A B C | A-B[e1] A-C[R1 5 ohm]"),
        ("A-B: -3", "A B | A-B[-3]"),
        ("A-B 5 km", "A B | A-B[5 km]"),
        ("A->B 5, C<-A 2", "A B C | A>B[5] A>C[2]"),
        ("A<->B 5", "A B | A>B[5] B>A[5]"),
        // numbers as names, beside numbers of edges
        ("1-2 5, 2-3 7", "1 2 3 | 1-2[5] 2-3[7]"),
        // a dash inside a name given to an edge is no edge
        ("A-B: R-1", "A B | A-B[R-1]"),
    ]);
}

#[test]
fn a_vertex_with_no_edges() {
    all(&[("A-B, D", "A B D | A-B"), ("A", "A |"), ("C, A, B", "A B C |"), ("A, A-B", "A B | A-B"), ("AB, BC", "AB BC |")]);
}

#[test]
fn longer_names() {
    all(&[
        ("New York-Boston 215, Boston - Albany 170", "Albany Boston New York | Albany-Boston[170] Boston-New York[215]"),
        // 2 comes before 10
        ("v1-v2, v2-v10, v10-v1", "v1 v2 v10 | v1-v2 v1-v10 v2-v10"),
        ("10-9, 9-1", "1 9 10 | 1-9 9-10"),
        ("x_1-x_2", "x_1 x_2 | x_1-x_2"),
        ("New   York-Boston", "Boston New York | Boston-New York"),
    ]);
}

/// The bridges of Königsberg have two pairs of double edges; a relation can join a number to itself.
#[test]
fn double_edges_and_loops() {
    all(&[
        ("A-B, A-B, A-C, A-C, A-D, B-D, C-D", "A B C D | A-B A-B A-C A-C A-D B-D C-D"),
        ("A-B, B-A", "A B | A-B A-B"),
        ("A-A, A-B", "A B | A-A A-B"),
        ("1->1, 1->2, 2->1", "1 2 | 1>1 1>2 2>1"),
    ]);
}

/// a and A are two names in maths. They are beside each other in the order of the vertices.
#[test]
fn small_and_capital_letters_are_different() {
    all(&[("a-B, A-c", "A a B c | A-c a-B")]);
}

/// What can be read two ways is never guessed: the message shows how to write it.
#[test]
fn two_ways_to_read_it() {
    all(&[
        ("A-B -3", "refused: A-B -3: put a colon before a negative number, such as A-B: -3."),
        ("1-2 -5", "refused: 1-2 -5: put a colon before a negative number, such as 1-2: -5."),
        ("1 -2", "refused: 1 -2: for an edge write 1-2. For a negative number put a colon after the edge, such as A-B: -2."),
        ("Room 5-Room 6", "refused: Room 5: a number after a space belongs to an edge. Write the name as one word: Room5."),
        ("B 5", "refused: B 5: a number after a space belongs to an edge. Write the name as one word: B5."),
        ("A-B-C 5", "refused: A-B-C 5: this is 2 edges with one number. Write each edge with its own, such as A-B 5, B-C 5."),
        ("A-B-C: 5", "refused: A-B-C: 5: this is 2 edges with one number. Write each edge with its own, such as A-B 5, B-C 5."),
        ("A->B->C: e", "refused: A->B->C: e: this is 2 edges with one name. Write each edge with its own, such as A->B: e1, B->C: e2."),
        ("A-B 5: e1", "refused: A-B 5: e1: put the number after the colon too, such as A-B: e1 5."),
    ]);
}

#[test]
fn slips() {
    all(&[
        ("", "refused: Type at least one edge, such as A-B."),
        (" , ;\n", "refused: Type at least one edge, such as A-B."),
        ("A-", "refused: A-: a vertex is missing after the dash. An edge has two, such as A-B."),
        ("A-B, C->", "refused: C->: a vertex is missing after the arrow. An edge has two, such as A-B."),
        ("-B", "refused: -B: a vertex is missing before the dash. An edge has two, such as A-B."),
        ("A->->B", "refused: A->->B: a vertex is missing between two arrows. An edge has two, such as A-B."),
        ("A: 5", "refused: A: 5: a colon comes after an edge, such as A-B: 5."),
        ("A-B:", "refused: A-B: nothing comes after the colon. Write the edge's number or name there, or leave the colon out."),
        ("A=B", "refused: A=B: a vertex's name cannot have = in it. For an edge write A-B."),
        ("A>B", "refused: A>B: a vertex's name cannot have > in it. For an arrow write A->B."),
    ]);
}

#[test]
fn a_very_large_graph_is_refused() {
    let edges = |n: usize| (0..n).map(|i| format!("{}-{}", i % 40, i % 37)).collect::<Vec<_>>().join(", ");
    assert_eq!(Diagram::read(&edges(1000)).unwrap().links.len(), 1000);
    assert_eq!(Diagram::read(&edges(1001)).unwrap_err(), "This has 1001 edges. A graph here can have up to 1000.");
    let points = |n: usize| (0..n).map(|i| format!("v{i}")).collect::<Vec<_>>().join(", ");
    assert_eq!(Diagram::read(&points(300)).unwrap().points.len(), 300);
    assert_eq!(Diagram::read(&points(301)).unwrap_err(), "This has 301 vertices. A graph here can have up to 300.");
}

/// 2,000 graphs made at random, each typed in a random way (its order, its signs, its spaces), read
/// back and compared with what was made. NAMES is already in the order the vertices should have.
#[test]
fn any_graph_typed_in_any_way() {
    const NAMES: [&str; 11] = ["1", "2", "10", "A", "a", "B", "b2", "b10", "New York", "x_1", "\u{e9}t\u{e9}"];
    let mut seed = 20261222u64;
    let mut pick = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for round in 0..2000 {
        let mut items: Vec<String> = vec![];
        let mut used = [false; NAMES.len()];
        let mut want: Vec<(usize, usize, bool, String)> = vec![];
        for _ in 0..pick(9) {
            let (a, b) = (pick(NAMES.len()), pick(NAMES.len()));
            (used[a], used[b]) = (true, true);
            let label = ["", "", "5", "2.5", "12 km"][pick(5)];
            let after = if label.is_empty() { String::new() } else { format!("{}{label}", [" ", ": ", ":", "  "][pick(4)]) };
            let sp = [" ", ""][pick(2)];
            let (sign, ends): (&str, Vec<(usize, usize, bool)>) = match pick(4) {
                0 => (["->", "-->", "\u{2192}"][pick(3)], vec![(a, b, true)]),
                1 => (["<-", "<--", "\u{2190}"][pick(3)], vec![(b, a, true)]),
                2 => (["<->", "\u{2194}"][pick(2)], vec![(a, b, true), (b, a, true)]),
                _ => (["-", "--", "\u{2013}", "\u{2212}"][pick(4)], vec![(a.min(b), a.max(b), false)]),
            };
            want.extend(ends.into_iter().map(|(p, q, arrow)| (p, q, arrow, label.to_string())));
            items.push(format!("{}{sp}{sign}{sp}{}{after}", NAMES[a], NAMES[b]));
        }
        for _ in 0..pick(3) {
            let a = pick(NAMES.len());
            used[a] = true;
            items.insert(pick(items.len() + 1), NAMES[a].to_string());
        }
        if items.is_empty() {
            continue;
        }
        let typed = items.iter().fold(String::new(), |t, i| t + i + [", ", ",", "; ", "\n", " ,\r\n"][pick(5)]);
        let d = Diagram::read(&typed).unwrap_or_else(|e| panic!("round {round}: {typed:?}: {e}"));
        let names: Vec<&str> = d.points.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, NAMES.iter().zip(used).filter(|(_, u)| *u).map(|(n, _)| *n).collect::<Vec<_>>(), "round {round}: {typed:?}");
        let place = |i: usize| NAMES.iter().position(|n| *n == names[i]).unwrap();
        let mut got: Vec<_> = d.links.iter().map(|l| (place(l.from), place(l.to), l.arrow, l.label.clone())).collect();
        assert!(got.is_sorted_by_key(|l| (l.0, l.1)), "round {round}: {typed:?}");
        got.sort();
        want.sort();
        assert_eq!(got, want, "round {round}: {typed:?}");
    }
}
