//! What a graph's line says, and the slips the notebook points out. Worked out by hand.

use nb_diagram::Diagram;

fn all(cases: &[(&str, &str)], what: impl Fn(&Diagram) -> String) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(typed, want)| {
            let got = what(&Diagram::read(typed).unwrap());
            (got != *want).then(|| format!("{typed:?}\n  wanted {want}\n  got    {got}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_line_in_the_document() {
    all(
        &[
            ("A-B, B-C, C-A", "3 vertices and 3 edges. Vertices: A, B, C. Edges: A to B, A to C, B to C."),
            ("A-B", "2 vertices and 1 edge. Vertices: A, B. Edge: A to B."),
            ("A", "1 vertex and no edges. Vertex: A."),
            ("A, B", "2 vertices and no edges. Vertices: A, B."),
            ("A-B, D", "3 vertices and 1 edge. Vertices: A, B, D. Edge: A to B."),
            ("A->B, B->C, C->A", "3 vertices and 3 arrows. Vertices: A, B, C. Arrows: A to B, B to C, C to A."),
            ("A->B", "2 vertices and 1 arrow. Vertices: A, B. Arrow: A to B."),
            ("A-B, B->C, C->B", "3 vertices, 1 edge and 2 arrows. Vertices: A, B, C. Edge: A to B. Arrows: B to C, C to B."),
            // a number after =, a name in brackets
            ("A-B 5, A-C 2.5", "3 vertices and 2 edges. Vertices: A, B, C. Edges: A to B = 5, A to C = 2.5."),
            ("1-2 5", "2 vertices and 1 edge. Vertices: 1, 2. Edge: 1 to 2 = 5."),
            ("A-B: -3", "2 vertices and 1 edge. Vertices: A, B. Edge: A to B = -3."),
            ("A-B 12 km", "2 vertices and 1 edge. Vertices: A, B. Edge: A to B = 12 km."),
            ("A-B: e1", "2 vertices and 1 edge. Vertices: A, B. Edge: A to B (e1)."),
            ("A-A, A-B", "2 vertices and 2 edges. Vertices: A, B. Edges: A to itself, A to B."),
            // the bridges of Königsberg
            ("A-B, A-B, A-C, A-C, A-D, B-D, C-D", "4 vertices and 7 edges. Vertices: A, B, C, D. Edges: A to B twice, A to C twice, A to D, B to D, C to D."),
            ("A-B, A-B, B-A", "2 vertices and 3 edges. Vertices: A, B. Edges: A to B 3 times."),
            ("A-B 5, A-B 7", "2 vertices and 2 edges. Vertices: A, B. Edges: A to B = 5, A to B = 7."),
            ("A-B 5, A-B 7, A-B 5", "2 vertices and 3 edges. Vertices: A, B. Edges: A to B = 5 twice, A to B = 7."),
        ],
        Diagram::summary,
    );
}

/// What was read is right, but may not be what was meant.
#[test]
fn slips_that_are_easy_to_miss_by_ear() {
    all(
        &[
            ("A-B, B-C", ""),
            ("A", ""),
            ("A->B, B->A", ""),
            ("AB, BC, CA", "For an edge, put a dash between its two vertices, such as A-B."),
            ("a-B, A-c", "A and a differ only in capital letters, so they are two vertices."),
            ("A-B, B-A", "More than one edge between the same two vertices: A to B twice."),
            // every edge typed from both of its ends
            ("A-B, A-C, B-A, B-C, C-A, C-B", "More than one edge between the same two vertices: A to B twice, A to C twice, B to C twice."),
            ("A-B 5, B-A 7", "More than one edge between the same two vertices: A to B twice."),
            ("A->B, A->B, A->B", "More than one edge between the same two vertices: A to B 3 times."),
            ("1-2, 1-2, 1-3, 1-3, 1-4, 1-4, 1-5, 1-5, 1-6, 1-6", "More than one edge between the same two vertices: 1 to 2 twice, 1 to 3 twice, 1 to 4 twice and 2 more."),
            ("a-A, a-A", "A and a differ only in capital letters, so they are two vertices. More than one edge between the same two vertices: A to a twice."),
        ],
        |d| d.notes().join(" "),
    );
}
