//! What is said about a graph, in the words of the class: vertices, edges and arrows.

use crate::{Diagram, Link, typed};

/// "no edges", "1 edge", "5 edges".
pub fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        0 => format!("no {many}"),
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// "twice", "3 times".
pub fn times(n: usize) -> String {
    if n == 2 { "twice".into() } else { format!("{n} times") }
}

/// "a", "a and b", "a, b and c".
pub fn and(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The different things in a list, in the order they first come, and how many of each.
fn counted<T: PartialEq>(list: impl Iterator<Item = T>) -> Vec<(T, usize)> {
    let mut out: Vec<(T, usize)> = vec![];
    for x in list {
        // (the links are sorted, so equal ones are near the end of what is there)
        match out.iter_mut().rev().find(|(y, _)| *y == x) {
            Some((_, n)) => *n += 1,
            None => out.push((x, 1)),
        }
    }
    out
}

impl Diagram {
    /// "A to B", "A to itself".
    fn ends(&self, l: &Link) -> String {
        let name = |i: usize| &self.points[i].name;
        if l.from == l.to { format!("{} to itself", name(l.from)) } else { format!("{} to {}", name(l.from), name(l.to)) }
    }

    /// "3 vertices and 3 edges".
    pub fn counts(&self) -> String {
        let arrows = self.links.iter().filter(|l| l.arrow).count();
        let edges = self.links.len() - arrows;
        let mut parts = vec![count(self.points.len(), "vertex", "vertices")];
        if edges > 0 || arrows == 0 {
            parts.push(count(edges, "edge", "edges"));
        }
        if arrows > 0 {
            parts.push(count(arrows, "arrow", "arrows"));
        }
        and(&parts)
    }

    /// The line in the document: how many vertices and edges, then their names.
    pub fn summary(&self) -> String {
        let (arrows, edges): (Vec<&Link>, Vec<&Link>) = self.links.iter().partition(|l| l.arrow);
        let names: Vec<&str> = self.points.iter().map(|p| p.name.as_str()).collect();
        let mut out = format!("{}. {}: {}.", self.counts(), if names.len() == 1 { "Vertex" } else { "Vertices" }, names.join(", "));
        for (links, one, many) in [(edges, "Edge", "Edges"), (arrows, "Arrow", "Arrows")] {
            if links.is_empty() {
                continue;
            }
            let told: Vec<String> = counted(links.iter().map(|l| (l.from, l.to, l.label.as_str(), self.ends(l))))
                .into_iter()
                .map(|((_, _, label, ends), n)| {
                    let label = match label {
                        "" => String::new(),
                        l if typed::is_number(l) => format!(" = {l}"),
                        l => format!(" ({l})"),
                    };
                    format!("{ends}{label}{}", if n > 1 { format!(" {}", times(n)) } else { String::new() })
                })
                .collect();
            out += &format!(" {}: {}.", if links.len() == 1 { one } else { many }, told.join(", "));
        }
        out
    }

    /// What was read as it was typed, but is easy to type by accident and to miss by ear.
    pub fn notes(&self) -> Vec<String> {
        const NAMED: usize = 3;
        let mut out = vec![];
        if self.links.is_empty() && self.points.len() > 1 {
            out.push("For an edge, put a dash between its two vertices, such as A-B.".into());
        }
        // (names that differ only in capital letters are beside each other in the order)
        for two in self.points.windows(2).filter(|w| w[0].name.to_lowercase() == w[1].name.to_lowercase()).take(NAMED) {
            out.push(format!("{} and {} differ only in capital letters, so they are two vertices.", two[0].name, two[1].name));
        }
        let several: Vec<String> = counted(self.links.iter().map(|l| (l.from, l.to, l.arrow, self.ends(l))))
            .into_iter()
            .filter(|(_, n)| *n > 1)
            .map(|((.., ends), n)| format!("{ends} {}", times(n)))
            .collect();
        if !several.is_empty() {
            let named = several[..several.len().min(NAMED)].join(", ");
            let more = if several.len() > NAMED { format!(" and {} more", several.len() - NAMED) } else { String::new() };
            out.push(format!("More than one edge between the same two vertices: {named}{more}."));
        }
        out
    }
}
