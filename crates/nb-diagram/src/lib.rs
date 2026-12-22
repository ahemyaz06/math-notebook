//! Points and links between them, with no window, sound or files. A graph of graph theory is one:
//! its points are the vertices and its links the edges. A circuit (parts between junctions) or a
//! force diagram can be another, so a link may have a direction, a number and a name.
//! - `typed`: what is typed ("A-B, B->C 5"), read into points and links;
//! - `sets`: the same as a book writes it, V = {a, b}, E = {{a, b}};
//! - `words`: what is said about them;
//! - `walk`: going from point to point along the links, key by key;
//! - `matrix`: the same graph as a matrix, a row and a column for each point;
//! - `layout`: where a picture of it puts everything.
pub mod layout;
pub mod matrix;
mod sets;
pub mod typed;
pub mod walk;
pub mod words;

/// The points are sorted by name (2 before 10), and the links by their two ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagram {
    pub points: Vec<Point>,
    pub links: Vec<Link>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
}

/// A link between the points `from` and `to` (their places in `Diagram::points`).
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub from: usize,
    pub to: usize,
    /// It goes one way only, from `from` to `to`.
    pub arrow: bool,
    /// Its number or its name, as typed; empty when it has none.
    pub label: String,
}

impl Diagram {
    /// The graph that `text` types, or what is in the way.
    pub fn read(text: &str) -> Result<Diagram, String> {
        typed::read(text)
    }
}
