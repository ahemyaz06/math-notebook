//! Walking through a graph: every key and what it says. Worked out by hand.

mod common;
use common::walk;
use nb_diagram::Diagram;
use nb_diagram::walk::{Did, Key, Walk};

/// A triangle A, B, C with D hanging from C.
const KITE: &str = "A-B, A-C, B-C, C-D";

#[test]
fn along_the_edges() {
    walk(
        KITE,
        "A, 2 edges: B, C",
        &[
            ("Right", "to B"),
            ("Right", "to C"),
            ("Right", "Last edge, to C"),
            ("Left", "to B"),
            ("Left", "First edge, to B"),
            ("Enter", "B, 2 edges: A, C"),
            ("Left", "to C"),
            ("Enter", "C, 3 edges: A, B, D"),
            ("Backspace", "Back to B, 2 edges: A, C"),
            ("Backspace", "Back to A, 2 edges: B, C"),
            ("Backspace", "This is where you began"),
            ("Enter", "Choose an edge first, with Right or Left"),
            ("Space", "A, 2 edges: B, C"),
            ("Right", "to B"),
            ("Space", "A, 2 edges: B, C. Chosen: to B"),
        ],
    );
}

#[test]
fn through_all_the_vertices() {
    walk(
        KITE,
        "A, 2 edges: B, C",
        &[
            ("Up", "First vertex, A, 2 edges: B, C"),
            ("Down", "B, 2 edges: A, C"),
            ("Down", "C, 3 edges: A, B, D"),
            ("Down", "D, 1 edge: C"),
            ("Down", "Last vertex, D, 1 edge: C"),
            // the only edge needs no choosing
            ("Enter", "C, 3 edges: A, B, D"),
            ("Home", "A, 2 edges: B, C"),
            ("End", "D, 1 edge: C"),
            ("Up", "C, 3 edges: A, B, D"),
            ("Backspace", "Back to D, 1 edge: C"),
        ],
    );
    walk("A-B, D", "A, 1 edge: B", &[("End", "D, no edges"), ("Right", "D has no edges"), ("Left", "D has no edges"), ("Enter", "D has no edges")]);
}

#[test]
fn arrows_go_one_way() {
    walk(
        "A->B, C->A, A->D",
        "A, 3 arrows: to B, to D, from C",
        &[
            ("Enter", "Choose an arrow first, with Right or Left"),
            ("Right", "arrow to B"),
            ("Right", "arrow to D"),
            ("Right", "arrow from C"),
            ("Enter", "This arrow comes from C, so you cannot walk along it. To go to C, type its name"),
            ("Left", "arrow to D"),
            ("Enter", "D, 1 arrow: from A"),
            ("Enter", "This arrow comes from A, so you cannot walk along it. To go to A, type its name"),
            ("Backspace", "Back to A, 3 arrows: to B, to D, from C"),
        ],
    );
    // edges and arrows in one graph
    walk("A-B, A->C, D->A", "A, 3 edges: B, to C, from D", &[("Right", "to B"), ("Right", "arrow to C"), ("Right", "arrow from D"), ("Right", "Last edge, arrow from D")]);
    walk("A->B, C", "A, 1 arrow: to B", &[("Right", "arrow to B"), ("Right", "Last arrow, to B"), ("End", "C, no arrows"), ("Right", "C has no arrows")]);
}

#[test]
fn numbers_and_names_of_edges() {
    walk("A-B 5, A-C: e1, A->D 2.5", "A, 3 edges: B, C, to D", &[("Right", "to B, 5"), ("Right", "to C, e1"), ("Right", "arrow to D, 2.5")]);
    walk("1-2 5, 1-3 7", "1, 2 edges: 2, 3", &[("Right", "to 2, 5"), ("Right", "to 3, 7"), ("Enter", "3, 1 edge: 1")]);
}

#[test]
fn double_edges_and_loops() {
    // the bridges of Königsberg
    walk(
        "A-B, A-B, A-C, A-C, A-D, B-D, C-D",
        "A, 5 edges: B twice, C twice, D",
        &[("Right", "to B, 1 of 2"), ("Right", "to B, 2 of 2"), ("Right", "to C, 1 of 2"), ("End", "D, 3 edges: A, B, C")],
    );
    walk("A-B 5, A-B 7", "A, 2 edges: B twice", &[("Right", "to B, 5"), ("Right", "to B, 7")]);
    walk("A-A, A-B", "A, 2 edges: itself, B", &[("Right", "to itself"), ("Enter", "Still at A, 2 edges: itself, B"), ("Backspace", "This is where you began")]);
    walk("1->1, 1->2, 2->1", "1, 3 arrows: to itself, to 2, from 2", &[("Right", "arrow to itself"), ("Right", "arrow to 2"), ("Enter", "2, 2 arrows: to 1, from 1")]);
}

#[test]
fn typing_a_name() {
    walk(
        KITE,
        "A, 2 edges: B, C",
        &[("c", "C, 3 edges: A, B, D"), ("C", "C, 3 edges: A, B, D"), ("x", "No vertex begins with x"), ("Backspace", "Back to A, 2 edges: B, C")],
    );
    // 1 is the vertex 1, not 10; typed quickly, 1 and 0 are 10
    walk(
        "1-2, 1-10, 1-11, 2-12",
        "1, 3 edges: 2, 10, 11",
        &[
            ("2", "2, 2 edges: 1, 12"),
            ("1", "1, 3 edges: 2, 10, 11"),
            ("1", "10, 1 edge: 1"),
            ("1", "1, 3 edges: 2, 10, 11"),
            ("1", "10, 1 edge: 1"),
            ("+2", "12, 1 edge: 2"),
            ("1", "1, 3 edges: 2, 10, 11"),
            ("+1", "11, 1 edge: 1"),
        ],
    );
    // the same letter again: the next one that begins with it
    walk(
        "Boston-Albany, Buffalo-Albany, Boston-New York",
        "Albany, 2 edges: Boston, Buffalo",
        &[
            ("b", "Boston, 2 edges: Albany, New York"),
            ("+b", "Buffalo, 1 edge: Albany"),
            ("b", "Boston, 2 edges: Albany, New York"),
            ("b", "Buffalo, 1 edge: Albany"),
            ("+o", "Boston, 2 edges: Albany, New York"),
            ("n", "New York, 1 edge: Boston"),
        ],
    );
    // a and A: the one typed, when both are there
    walk("a-B, A-c", "A, 1 edge: c", &[("a", "a, 1 edge: B"), ("A", "A, 1 edge: c"), ("b", "B, 1 edge: a"), ("C", "c, 1 edge: A")]);
}

/// After the graph is changed, you are still at the vertex you were at, if it is there.
#[test]
fn starting_at_a_vertex() {
    let d = Diagram::read(KITE).unwrap();
    assert_eq!(Walk::start(&d, Some("C")).here(&d), "C, 3 edges: A, B, D");
    assert_eq!(Walk::start(&d, Some("Z")).here(&d), "A, 2 edges: B, C");
}

/// 300 vertices and 1,000 edges: a key is far quicker than the ear.
#[test]
fn a_large_graph_answers_at_once() {
    let typed: Vec<String> = (0..1000).map(|i| format!("v{}-v{}", i % 300, (i * 7 + 1) % 300)).collect();
    let d = Diagram::read(&typed.join(", ")).unwrap();
    assert_eq!((d.points.len(), d.links.len()), (300, 1000));
    let mut w = Walk::start(&d, None);
    let from = std::time::Instant::now();
    let keys = [Key::Right, Key::Right, Key::Enter, Key::Type('v'), Key::Down, Key::Back, Key::Here, Key::End, Key::Up, Key::Home];
    for i in 0..1000 {
        assert!(!w.key(&d, keys[i % keys.len()], i as f64).is_empty());
    }
    let each = from.elapsed().as_secs_f64(); // 1,000 keys: this many seconds is that many ms a key
    assert!(each < 5.0, "{each} ms a key");
}

/// What a key did, for a sound beside its words. The points: a is 0, b is 1, c is 2.
#[test]
fn what_a_key_did() {
    let d = Diagram::read("a->b, b-c, c-c").unwrap();
    let mut w = Walk::start(&d, None);
    assert_eq!(w.did(), Did::Told, "at a, the first");
    let steps = [
        (Key::Enter, Did::Walked(0, 1)), // the only way from a
        (Key::Back, Did::Told),
        (Key::Back, Did::Nothing), // this is where you began
        (Key::Right, Did::Chose(0, 1)),
        (Key::Right, Did::Chose(0, 1)), // the last one, said again
        (Key::Here, Did::Told),
        (Key::Down, Did::Told),         // at b
        (Key::Enter, Did::Nothing),     // choose an edge first
        (Key::Right, Did::Chose(1, 2)), // the edge to c, from here
        (Key::Right, Did::Chose(0, 1)), // the arrow from a, as it points
        (Key::Enter, Did::Nothing),     // not against it
        (Key::Left, Did::Chose(1, 2)),
        (Key::Enter, Did::Walked(1, 2)),
        (Key::Down, Did::Told), // the last vertex, said again
        (Key::Left, Did::Chose(2, 2)),
        (Key::Enter, Did::Walked(2, 2)), // still at c
        (Key::Type('x'), Did::Nothing),  // no vertex begins with x
        (Key::Type('a'), Did::Told),
        (Key::End, Did::Told),
    ];
    for (i, (key, want)) in steps.into_iter().enumerate() {
        let words = w.key(&d, key, 10.0 * i as f64);
        assert_eq!(w.did(), want, "step {}, {key:?}: {words}", i + 1);
    }
    let alone = Diagram::read("D").unwrap();
    let mut w = Walk::start(&alone, None);
    for key in [Key::Right, Key::Enter] {
        assert_eq!((w.key(&alone, key, 0.0).as_str(), w.did()), ("D has no edges", Did::Nothing));
    }
}
