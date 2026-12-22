//! Where a graph's picture puts everything. The picture is for people who see it, beside the words,
//! so what is tested is what would mislead them: an edge through a vertex that is not its own, a
//! name on an edge, two arrows on one line, a number that could belong to another edge.
use nb_diagram::Diagram;
use nb_diagram::layout::{Layout, Text};

/// As large as in the document.
const SIZE: [f32; 2] = [380.0, 234.0];

fn picture(text: &str) -> (Diagram, Layout) {
    let d = Diagram::read(text).unwrap();
    let l = Layout::new(&d, SIZE);
    (d, l)
}
fn away(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// How far `p` is from the line through these places.
fn from_line(p: [f32; 2], line: &[[f32; 2]]) -> f32 {
    line.windows(2)
        .map(|w| {
            let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            let t = (((p[0] - w[0][0]) * dx + (p[1] - w[0][1]) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
            away(p, [w[0][0] + t * dx, w[0][1] + t * dy])
        })
        .fold(f32::INFINITY, f32::min)
}
/// Left, top, right, bottom.
fn edges_of(t: &Text) -> [f32; 4] {
    let [w, h] = t.room();
    [t.at[0] - w / 2.0, t.at[1] - h / 2.0, t.at[0] + w / 2.0, t.at[1] + h / 2.0]
}
fn overlap(a: &Text, b: &Text) -> bool {
    let (a, b) = (edges_of(a), edges_of(b));
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
fn crossed(t: &Text, line: &[[f32; 2]]) -> bool {
    let [l, t, r, b] = edges_of(t);
    line.windows(2).any(|w| {
        (0..=60).any(|k| {
            let s = k as f32 / 60.0;
            let p = [w[0][0] + s * (w[1][0] - w[0][0]), w[0][1] + s * (w[1][1] - w[0][1])];
            p[0] > l && p[0] < r && p[1] > t && p[1] < b
        })
    })
}
/// Everything drawn is a place in the picture.
fn inside(l: &Layout) {
    let within = |p: [f32; 2]| p[0] >= 0.0 && p[0] <= SIZE[0] && p[1] >= 0.0 && p[1] <= SIZE[1];
    assert!(l.points.iter().all(|p| within(*p)), "{:?}", l.points);
    assert!(l.links.iter().flatten().all(|p| within(*p)));
    assert!(l.heads.iter().flatten().flatten().all(|p| within(*p)));
    for t in l.names.iter().chain(&l.labels) {
        let [a, b, c, d] = edges_of(t);
        assert!(within([a, b]) && within([c, d]), "{} at {:?}", t.words, t.at);
    }
}
/// Every vertex joined with every other.
fn complete(n: usize) -> String {
    let names: Vec<String> = (1..=n).map(|k| format!("V{k}")).collect();
    let mut out = vec![];
    for i in 0..n {
        for j in i + 1..n {
            out.push(format!("{}-{}", names[i], names[j]));
        }
    }
    out.join(", ")
}

#[test]
fn the_first_vertex_is_at_the_top_and_the_others_follow_clockwise() {
    let (_, l) = picture("A-B, B-C, C-A");
    let [a, b, c] = l.points[..] else { panic!() };
    assert!((a[0] - 190.0).abs() < 0.5, "A is in the middle: {a:?}");
    assert!(a[1] < b[1] && (b[1] - c[1]).abs() < 0.01, "{b:?} {c:?}");
    assert!(c[0] < a[0] && a[0] < b[0], "B is on the right, C on the left");
    assert!((a[0] - c[0] - (b[0] - a[0])).abs() < 0.01, "as far left as right");
    // two are beside each other, and one alone is in the middle
    let (_, l) = picture("A-B");
    assert!((l.points[0][1] - l.points[1][1]).abs() < 0.01 && l.points[0][0] < 100.0 && l.points[1][0] > 280.0, "{:?}", l.points);
    let (_, l) = picture("A");
    assert!(away(l.points[0], [190.0, 117.0]) < 15.0, "{:?}", l.points);
}

#[test]
fn no_edge_runs_through_another_vertex_or_a_name() {
    for n in 3..=12 {
        let (d, l) = picture(&complete(n));
        inside(&l);
        assert_eq!((l.points.len(), l.links.len(), l.names.len()), (n, n * (n - 1) / 2, n));
        for (link, line) in d.links.iter().zip(&l.links) {
            for (k, p) in l.points.iter().enumerate() {
                if k == link.from || k == link.to {
                    // it ends at the vertex's dot
                    assert!((from_line(*p, line) - l.dot).abs() < 0.5, "{n} vertices: {} from its own vertex, whose dot is {}", from_line(*p, line), l.dot);
                } else {
                    assert!(from_line(*p, line) > l.dot + 1.0, "{n} vertices: edge {link:?} is {} from vertex {k}", from_line(*p, line));
                }
            }
            for name in &l.names {
                assert!(!crossed(name, line), "{n} vertices: the name {} is on an edge", name.words);
            }
        }
    }
}

#[test]
fn names_are_not_on_each_other_and_a_long_one_is_cut() {
    for n in [1, 2, 3, 8, 15, 24, 40] {
        let names: Vec<String> = (0..n).map(|k| format!("Town{k}")).collect();
        let (_, l) = picture(&names.join(", "));
        inside(&l);
        assert_eq!(l.names.len(), n, "{n} names are drawn");
        for i in 0..n {
            assert!(l.names[i].words == names[i] || n > 9, "{} is {}", names[i], l.names[i].words);
            for j in 0..i {
                assert!(!overlap(&l.names[i], &l.names[j]), "{n} names: {} is on {}", l.names[i].words, l.names[j].words);
            }
            // beside its own vertex
            assert!(l.points.iter().all(|p| away(*p, l.names[i].at) > away(l.points[i], l.names[i].at) - 0.01 || n > 24), "{n} names");
        }
    }
    let (_, l) = picture("The department of mathematics and statistics - B");
    inside(&l);
    assert!(l.names[1].words.ends_with('…') && l.names[1].words.starts_with("The dep"), "{}", l.names[1].words);
    // three hundred names have no room: none is drawn, and not only some
    let (_, l) = picture(&(1..=300).map(|k| k.to_string()).collect::<Vec<_>>().join(", "));
    assert!(l.names.is_empty() && l.points.len() == 300);
}

#[test]
fn an_arrow_points_at_its_end() {
    let (d, l) = picture("A->B, C<-B, C->A");
    inside(&l);
    for (k, link) in d.links.iter().enumerate() {
        let head = l.heads[k].expect("an arrow has a head");
        let (from, to) = (l.points[link.from], l.points[link.to]);
        // the tip is the corner at the dot of the vertex it goes to, and the other two are behind it
        assert!((away(head[0], to) - l.dot).abs() < 1.5, "{} away", away(head[0], to));
        assert!(away(head[1], from) < away(head[0], from) && away(head[2], from) < away(head[0], from));
        assert!((away(head[1], head[0]) - away(head[2], head[0])).abs() < 0.01, "both sides are alike");
        // the line stops inside the head, not at its tip
        let end = *l.links[k].last().unwrap();
        assert!(away(end, head[0]) > 3.0 && away(end, to) > l.dot + 3.0);
        assert!(away(l.links[k][0], from) < l.dot + 0.5, "it starts at its first vertex");
    }
    let (_, l) = picture("A-B, B-C, C-A");
    assert!(l.heads.iter().all(|h| h.is_none()));
}

#[test]
fn edges_between_the_same_two_vertices_are_apart() {
    for (text, least) in [("A<->B, B-C, C-A", 8.0), ("A-B, A-B, B-C, C-A", 8.0), ("A-B, A-B, A-B, B-C, C-D, D-A", 6.0), ("A->B, B->A, A-B", 6.0), ("A-B, A-B", 8.0)] {
        let (d, l) = picture(text);
        inside(&l);
        let middle = |line: &[[f32; 2]]| line[line.len() / 2 - usize::from(line.len() % 2 == 0 && line.len() > 2)];
        for i in 0..d.links.len() {
            for j in 0..i {
                let (a, b) = (&d.links[i], &d.links[j]);
                if (a.from.min(a.to), a.from.max(a.to)) != (b.from.min(b.to), b.from.max(b.to)) {
                    continue;
                }
                let between = if l.links[i].len() > 2 { from_line(middle(&l.links[i]), &l.links[j]) } else { from_line(middle(&l.links[j]), &l.links[i]) };
                assert!(between > least, "{text}: {between} apart");
            }
        }
        // and none of them has come upon a third vertex
        for (link, line) in d.links.iter().zip(&l.links) {
            for (k, p) in l.points.iter().enumerate().filter(|(k, _)| *k != link.from && *k != link.to) {
                assert!(from_line(*p, line) > l.dot + 1.0, "{text}: vertex {k}");
            }
        }
    }
}

#[test]
fn an_edge_to_itself_is_a_ring_outside_and_the_name_is_beyond_it() {
    let (d, l) = picture("A-A, A-B, B-C, C-A, C->C: 4");
    inside(&l);
    for (k, link) in d.links.iter().enumerate().filter(|(_, l)| l.from == l.to) {
        let (at, ring) = (l.points[link.from], &l.links[k]);
        let far = ring.iter().map(|p| away(*p, at)).fold(0.0, f32::max);
        assert!(far > 14.0, "a ring that can be seen: {far}");
        assert!(away(ring[0], at) < l.dot + 0.6);
        // no other edge meets it, away from its vertex
        for (other, line) in l.links.iter().enumerate().filter(|(o, _)| *o != k) {
            assert!(ring.iter().filter(|p| away(**p, at) > l.dot + 4.0).all(|p| from_line(*p, line) > 2.0), "edge {other}");
        }
        assert!(!crossed(&l.names[link.from], ring), "the name {}", l.names[link.from].words);
        assert!(away(l.names[link.from].at, at) > far);
    }
    assert!(l.heads[d.links.iter().position(|l| l.from == l.to && l.arrow).unwrap()].is_some());
}

#[test]
fn a_number_is_on_its_own_edge_and_not_on_another_number() {
    let k5 = "A-B 1, A-C 2, A-D 3, A-E 4, B-C 5, B-D 6, B-E 7, C-D 8, C-E 9, D-E 10";
    // both diagonals of a square cross in the middle, where both numbers would be
    let k4 = "A-B 12, A-C 25, A-D 7, B-C 40, B-D 31, C-D 100";
    let towns = "Amy-Ben, Ben-Carlos, Carlos-Dana, Dana-Amy, Amy-Carlos, Rochester-Buffalo 75 miles, Buffalo-Amy";
    for text in [k5, k4, towns, "A->B 5, B->A 7", "A-B 5, A-B 6, A-B 7", "A-A 3, A-B 4, B-B: loop", "A-B: the long road, B-C: e2, C-A"] {
        let (d, l) = picture(text);
        inside(&l);
        let labelled: Vec<usize> = (0..d.links.len()).filter(|k| !d.links[*k].label.is_empty()).collect();
        assert_eq!(l.labels.iter().map(|t| t.words.clone()).collect::<Vec<_>>(), labelled.iter().map(|k| d.links[*k].label.clone()).collect::<Vec<_>>());
        for (i, (label, k)) in l.labels.iter().zip(&labelled).enumerate() {
            assert!(from_line(label.at, &l.links[*k]) < 0.5, "{text}: {} is {} from its edge", label.words, from_line(label.at, &l.links[*k]));
            // (where two edges cross, it would be on both)
            for (j, line) in l.links.iter().enumerate().filter(|(j, _)| j != k) {
                assert!(from_line(label.at, line) > 6.0, "{text}: {} is on edge {j} too", label.words);
            }
            for other in l.labels[..i].iter().chain(&l.names) {
                assert!(!overlap(label, other), "{text}: {} is on {}", label.words, other.words);
            }
            for p in &l.points {
                let [w, h] = label.room();
                assert!((label.at[0] - p[0]).abs() > w / 2.0 || (label.at[1] - p[1]).abs() > h / 2.0, "{text}: {} hides a vertex", label.words);
            }
        }
    }
}

/// A graph as large as one may be is laid out in a moment, and any graph at all without a place
/// that is no number.
#[test]
fn any_graph_can_be_laid_out() {
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % n as u64) as usize
    };
    for _ in 0..200 {
        let n = 1 + next(30);
        let text: Vec<String> = (0..1 + next(50))
            .map(|_| {
                let sign = ["-", "->", "<->"][next(3)];
                let label = ["", ": 5", ": e1"][next(3)];
                format!("P{}{sign}P{}{label}", next(n), next(n))
            })
            .collect();
        let (d, l) = picture(&text.join(", "));
        inside(&l);
        assert_eq!((l.points.len(), l.links.len(), l.heads.len()), (d.points.len(), d.links.len(), d.links.len()));
        assert!(l.links.iter().all(|line| line.len() > 1));
    }
    let big: Vec<String> = (0..1000).map(|k| format!("{}-{}: {k}", k % 300, (k * 7 + 1 + k / 300) % 300)).collect();
    let d = Diagram::read(&big.join(", ")).unwrap();
    let start = std::time::Instant::now();
    let l = Layout::new(&d, SIZE);
    let took = start.elapsed().as_millis();
    inside(&l);
    eprintln!("300 vertices and 1,000 edges: {took} ms");
    assert!(took < 1000, "{took} ms");
    // the most numbers that places are looked for
    let d = Diagram::read(&big[..200].join(", ")).unwrap();
    let start = std::time::Instant::now();
    inside(&Layout::new(&d, SIZE));
    let took = start.elapsed().as_millis();
    eprintln!("200 numbers: {took} ms");
    assert!(took < 1000, "{took} ms");
}
