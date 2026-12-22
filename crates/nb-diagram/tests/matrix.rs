//! From a graph to its matrix and back: every key and what it says. Worked out by hand.

mod common;
use common::walk;
use nb_diagram::Diagram;
use nb_diagram::walk::{Did, Key, Walk};

/// A triangle A, B, C with D hanging from C. Its matrix, with rows and columns A, B, C, D:
/// 0 1 1 0
/// 1 0 1 0
/// 1 1 0 1
/// 0 0 1 0
const KITE: &str = "A-B, A-C, B-C, C-D";

fn matrix(typed: &str) -> Vec<Vec<usize>> {
    let d = Diagram::read(typed).unwrap();
    let n = d.points.len();
    (0..n).map(|row| (0..n).map(|column| d.adjacent(row, column)).collect()).collect()
}

/// As a reader put it: "If I'm exploring the edge from A to B, can I jump straight to its cell,
/// hear the row and column names, then return to A and explore a different neighbor without
/// starting over?"
#[test]
fn from_an_edge_to_its_cell_and_back() {
    walk(
        KITE,
        "A, 2 edges: B, C",
        &[
            ("Right", "to B"),
            ("Tab", "Matrix. Row A, column B: 1"),
            ("Tab", "Graph. A, 2 edges: B, C. Chosen: to B"),
            ("Right", "to C"),
            ("Tab", "Matrix. Row A, column C: 1"),
            ("Tab", "Graph. A, 2 edges: B, C. Chosen: to C"),
            ("Enter", "C, 3 edges: A, B, D"),
            // no edge is chosen here: the beginning of C's row
            ("Tab", "Matrix. Row C, column A: 1"),
            ("Tab", "Graph. C, 3 edges: A, B, D"),
            // where you were before is kept too
            ("Backspace", "Back to A, 2 edges: B, C"),
        ],
    );
}

/// The name that changed and the number; Space says both names. However far you went, Tab goes
/// back to where you left the graph.
#[test]
fn from_cell_to_cell() {
    walk(
        KITE,
        "A, 2 edges: B, C",
        &[
            ("Right", "to B"),
            ("Tab", "Matrix. Row A, column B: 1"),
            ("Right", "Column C: 1"),
            ("Right", "Column D: 0"),
            ("Right", "Last column, D: 0"),
            ("Down", "Row B: 0"),
            ("Down", "Row C: 1"),
            ("Down", "Row D: 0"),
            ("Down", "Last row, D: 0"),
            ("Left", "Column C: 1"),
            ("Home", "Column A: 0"),
            ("Left", "First column, A: 0"),
            ("End", "Column D: 0"),
            ("Up", "Row C: 1"),
            ("Space", "Row C, column D: 1"),
            // a letter is a vertex, and here a vertex is a row
            ("a", "Row A: 0"),
            ("Up", "First row, A: 0"),
            ("x", "No vertex begins with x"),
            ("Space", "Row A, column D: 0"),
            ("Tab", "Graph. A, 2 edges: B, C. Chosen: to B"),
            ("Right", "to C"),
        ],
    );
    // names of more than one letter, and Backspace: back to where you were
    walk("1-2, 1-10", "1, 2 edges: 2, 10", &[("Tab", "Matrix. Row 1, column 1: 0"), ("1", "Row 10: 1"), ("2", "Row 2: 1"), ("1", "Row 1: 0"), ("+0", "Row 10: 1"), ("Backspace", "Graph. 1, 2 edges: 2, 10")]);
    walk("D", "D, no edges", &[("Tab", "Matrix. Row D, column D: 0"), ("Right", "Last column, D: 0"), ("Up", "First row, D: 0"), ("Tab", "Graph. D, no edges")]);
}

/// An arrow is in the row where it begins and the column where it ends, also when it comes in.
#[test]
fn an_arrow_is_in_one_cell() {
    walk(
        "A->B, C->A, A->D",
        "A, 3 arrows: to B, to D, from C",
        &[
            ("Right", "arrow to B"),
            ("Tab", "Matrix. Row A, column B: 1"),
            ("Home", "Column A: 0"),
            ("Down", "Row B: 0"),
            ("Tab", "Graph. A, 3 arrows: to B, to D, from C. Chosen: arrow to B"),
            ("Left", "First arrow, to B"),
            ("Right", "arrow to D"),
            ("Right", "arrow from C"),
            ("Tab", "Matrix. Row C, column A: 1"),
            ("Tab", "Graph. A, 3 arrows: to B, to D, from C. Chosen: arrow from C"),
        ],
    );
}

#[test]
fn double_edges_and_loops_in_the_matrix() {
    walk(
        "A-A, A-B, A-B",
        "A, 3 edges: itself, B twice",
        &[
            ("Right", "to itself"),
            ("Tab", "Matrix. Row A, column A: 1"),
            ("Right", "Column B: 2"),
            ("Tab", "Graph. A, 3 edges: itself, B twice. Chosen: to itself"),
            ("Right", "to B, 1 of 2"),
            ("Right", "to B, 2 of 2"),
            ("Tab", "Matrix. Row A, column B: 2"),
            ("Tab", "Graph. A, 3 edges: itself, B twice. Chosen: to B, 2 of 2"),
        ],
    );
}

/// The other way round: Enter on a cell goes to its edge in the graph.
#[test]
fn from_a_cell_to_its_edge() {
    walk(
        KITE,
        "A, 2 edges: B, C",
        &[
            ("Tab", "Matrix. Row A, column A: 0"),
            ("Enter", "No edge from A to itself"),
            ("End", "Column D: 0"),
            ("Enter", "No edge from A to D"),
            ("c", "Row C: 1"),
            ("Enter", "Graph. C, 3 edges: A, B, D. Chosen: to D"),
            ("Enter", "D, 1 edge: C"),
            ("Backspace", "Back to C, 3 edges: A, B, D"),
            ("Backspace", "Back to A, 2 edges: B, C"),
        ],
    );
    // not against an arrow
    walk("A->B", "A, 1 arrow: to B", &[("Tab", "Matrix. Row A, column A: 0"), ("b", "Row B: 0"), ("Enter", "No arrow from B to A"), ("a", "Row A: 0"), ("Right", "Column B: 1"), ("Enter", "Graph. A, 1 arrow: to B. Chosen: arrow to B")]);
}

#[test]
fn the_numbers() {
    assert_eq!(matrix(KITE), [[0, 1, 1, 0], [1, 0, 1, 0], [1, 1, 0, 1], [0, 0, 1, 0]]);
    assert_eq!(matrix("A-B, B-C, C-D, D-A, A-C"), [[0, 1, 1, 1], [1, 0, 1, 0], [1, 1, 0, 1], [1, 0, 1, 0]]);
    assert_eq!(matrix("A->B, B->C, C->A"), [[0, 1, 0], [0, 0, 1], [1, 0, 0]]);
    // edges and an arrow; two edges between A and B; a loop at C, which counts once
    assert_eq!(matrix("A-B, A-B, B->C, C-C"), [[0, 2, 0], [2, 0, 1], [0, 0, 1]]);
    assert_eq!(matrix("A<->B 5"), [[0, 1], [1, 0]]);
    assert_eq!(matrix("A, B"), [[0, 0], [0, 0]]);
}

/// A matrix and the graph it belongs to, as a course prints them: Cornell CS280, spring 2001,
/// handout 30, definition 30.4 (arrows, with loops) and example 30.2 (a cycle through 4 vertices).
#[test]
fn as_a_course_prints_it() {
    assert_eq!(matrix("a->a, a->b, a->c, b->a, b->c, c->b, c->c"), [[1, 1, 1], [1, 0, 1], [0, 1, 1]]);
    assert_eq!(matrix("1-2, 2-3, 3-4, 4-1"), [[0, 1, 0, 1], [1, 0, 1, 0], [0, 1, 0, 1], [1, 0, 1, 0]]);
}

/// 300 graphs made by chance. From every edge at every vertex: its cell, and back with nothing lost.
#[test]
fn from_every_edge_and_back() {
    let mut seed = 20261222u64;
    let mut chance = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let mut edges_tried = 0;
    for _ in 0..300 {
        let n = 1 + chance(9);
        let typed: Vec<String> = (0..1 + chance(14)).map(|_| format!("v{}{}v{}", chance(n), if chance(3) == 0 { "->" } else { "-" }, chance(n))).collect();
        let typed = typed.join(", ");
        let d = Diagram::read(&typed).unwrap();
        // every edge is counted in the cells of both its ends, a loop and an arrow in one
        let counted: usize = matrix(&typed).iter().flatten().sum();
        assert_eq!(counted, d.links.iter().map(|l| if l.arrow || l.from == l.to { 1 } else { 2 }).sum::<usize>(), "{typed}");
        for at in 0..d.points.len() {
            let mut w = Walk::start(&d, Some(&d.points[at].name));
            for _ in d.ways(at) {
                let chosen = w.key(&d, Key::Right, 0.0);
                let link = w.chosen(&d).unwrap();
                let l = &d.links[link];
                let to_cell = w.key(&d, Key::Tab, 0.0);
                let (row, column) = if l.arrow || l.from == at { (l.from, l.to) } else { (l.to, l.from) };
                let want = format!("Matrix. Row {}, column {}: {}", d.points[row].name, d.points[column].name, d.adjacent(row, column));
                assert_eq!(to_cell, want, "{typed}: at {}, {chosen}", d.points[at].name);
                assert!(d.adjacent(row, column) > 0, "{typed}: {want}");
                for _ in 0..chance(6) {
                    w.key(&d, [Key::Down, Key::Up, Key::Left, Key::Right, Key::Home, Key::End][chance(6) as usize], 0.0);
                }
                let back = w.key(&d, Key::Tab, 0.0);
                assert!(back.starts_with("Graph. ") && back.ends_with(&format!(". Chosen: {chosen}")), "{typed}: {chosen}, then {back}");
                assert_eq!((w.at(), w.chosen(&d)), (at, Some(link)), "{typed}");
                edges_tried += 1;
            }
        }
    }
    assert!(edges_tried > 2000, "{edges_tried}");
}

/// The matrix has no notes; back in the graph you hear the vertex you are at.
#[test]
fn no_sound_in_the_matrix() {
    let d = Diagram::read(KITE).unwrap();
    let mut w = Walk::start(&d, None);
    for key in [Key::Tab, Key::Right, Key::Down, Key::Here, Key::Type('c'), Key::Type('x')] {
        w.key(&d, key, 0.0);
        assert_eq!(w.did(), Did::Nothing, "{key:?}");
    }
    w.key(&d, Key::Tab, 0.0);
    assert_eq!(w.did(), Did::Told);
}
