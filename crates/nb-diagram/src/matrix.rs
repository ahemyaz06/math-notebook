//! The same graph as a matrix, the way a book writes it (its adjacency matrix): a row and a column
//! for each point, and in each cell how many links go from the row's point to the column's. An
//! edge goes both ways, so it is in two cells; an arrow is in one, in the row where it begins. A
//! link from a point to itself counts once (some books write 2 for an edge).

use crate::walk::Key;
use crate::{Diagram, Link};

impl Diagram {
    /// The number in a cell: how many links go from the point `row` to the point `column`.
    pub fn adjacent(&self, row: usize, column: usize) -> usize {
        let goes = |l: &&Link| (l.from, l.to) == (row, column) || (!l.arrow && (l.to, l.from) == (row, column));
        self.links.iter().filter(goes).count()
    }
}

/// A cell of the matrix: the points of its row and its column (their places in `Diagram::points`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
}

impl Cell {
    fn number(&self, d: &Diagram) -> usize {
        d.adjacent(self.row, self.column)
    }

    /// "Row A, column B: 1".
    pub fn words(&self, d: &Diagram) -> String {
        format!("Row {}, column {}: {}", d.points[self.row].name, d.points[self.column].name, self.number(d))
    }

    /// To the row of a point, in the same column: "Row C: 1".
    pub(crate) fn go_to_row(&mut self, d: &Diagram, row: usize) -> String {
        self.row = row;
        format!("Row {}: {}", d.points[row].name, self.number(d))
    }

    /// An arrow key, Home or End. Only the name that changed is said, as in a table: "Column C: 1";
    /// "Last column, D: 0" where there is no next one.
    pub(crate) fn step(&mut self, d: &Diagram, key: Key) -> String {
        let last = d.points.len() - 1;
        let on = matches!(key, Key::Right | Key::Down);
        let (word, at) = if matches!(key, Key::Down | Key::Up) { ("row", &mut self.row) } else { ("column", &mut self.column) };
        let to = match key {
            Key::Home => Some(0),
            Key::End => Some(last),
            _ if on => Some(*at + 1).filter(|k| *k <= last),
            _ => at.checked_sub(1),
        };
        *at = to.unwrap_or(*at);
        let name = &d.points[*at].name;
        match to {
            Some(_) => format!("{}{} {name}: {}", word[..1].to_uppercase(), &word[1..], self.number(d)),
            None => format!("{} {word}, {name}: {}", if on { "Last" } else { "First" }, self.number(d)),
        }
    }
}
