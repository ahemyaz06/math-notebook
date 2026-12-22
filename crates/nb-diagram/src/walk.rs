//! Going through a graph key by key. You are always at one point. Its links are chosen one by one
//! and walked along; the other keys go to a point directly. Every key answers with a few words,
//! the name first. Tab goes to the cell of the chosen link in the graph's matrix, and back to where
//! you left the graph.
//!
//! Speed: a key looks at the links once (at most 1,000) and at the names once (at most 300). That
//! is thousandths of a millisecond to hundredths, so what you wait for is only the voice.

use crate::Diagram;
use crate::matrix::Cell;
use crate::words::{count, times};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// The next and the previous point in the order of their names; the first and the last.
    Down,
    Up,
    Home,
    End,
    /// The next and the previous link at this point.
    Right,
    Left,
    /// Along the chosen link.
    Enter,
    /// To the point you were at before.
    Back,
    /// Where you are, again.
    Here,
    /// To the graph's matrix, and back.
    Tab,
    /// A letter or a digit of a name.
    Type(char),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// No direction.
    Edge,
    /// An arrow that begins here.
    Out,
    /// An arrow that ends here.
    In,
}

/// What the last key did, for a sound beside its words.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Did {
    /// Nothing that sounds: the words say why, or you are in the matrix.
    Nothing,
    /// It told where you are, after going there or without.
    #[default]
    Told,
    /// It chose a link: its two ends, an arrow's as it points, else from where you are.
    Chose(usize, usize),
    /// It walked along a link, from one point to the other.
    Walked(usize, usize),
}

/// A link as it is met at one of its ends: which link, and the point at its other end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    pub link: usize,
    pub to: usize,
    pub kind: Kind,
}

impl Diagram {
    /// The links at a point: first those you can walk along, then the arrows that come in, each
    /// in the order of the names at their other ends.
    pub fn ways(&self, at: usize) -> Vec<Way> {
        let mut out: Vec<Way> = self
            .links
            .iter()
            .enumerate()
            .filter_map(|(link, l)| {
                let (to, kind) = match l.arrow {
                    false if l.from == at => (l.to, Kind::Edge),
                    false if l.to == at => (l.from, Kind::Edge),
                    true if l.from == at => (l.to, Kind::Out),
                    true if l.to == at => (l.from, Kind::In),
                    _ => return None,
                };
                Some(Way { link, to, kind })
            })
            .collect();
        out.sort_by_key(|w| (w.kind == Kind::In, w.to, w.kind == Kind::Out));
        out
    }
}

/// Names typed quicker than this many seconds from key to key are one name ("1", "0": 10).
const TYPING: f64 = 1.0;

#[derive(Clone, Debug, Default)]
pub struct Walk {
    at: usize,
    /// The link chosen here: its place in `ways`.
    chosen: Option<usize>,
    /// The points you were at before, for Backspace.
    been: Vec<usize>,
    /// Where you are in the matrix, while you are there. All of the above stays as you left it.
    cell: Option<Cell>,
    typed: String,
    typed_at: f64,
    did: Did,
}

impl Walk {
    /// Begins at the point with this name, or at the first.
    pub fn start(d: &Diagram, name: Option<&str>) -> Walk {
        Walk { at: name.and_then(|n| d.points.iter().position(|p| p.name == n)).unwrap_or(0), ..Default::default() }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn did(&self) -> Did {
        self.did
    }

    /// The chosen link (its place in `Diagram::links`).
    pub fn chosen(&self, d: &Diagram) -> Option<usize> {
        self.chosen.and_then(|k| d.ways(self.at).get(k).map(|w| w.link))
    }

    /// The cell you are in, while you are in the matrix.
    pub fn cell(&self) -> Option<Cell> {
        self.cell
    }

    /// Where you are: "A, 2 edges: B, C"; in the matrix "Row A, column B: 1".
    pub fn here(&self, d: &Diagram) -> String {
        if let Some(cell) = self.cell {
            return cell.words(d);
        }
        let ways = d.ways(self.at);
        let told: Vec<String> = ways
            .chunk_by(|a, b| (a.to, a.kind) == (b.to, b.kind))
            .map(|same| {
                let end = self.end(d, &same[0]);
                let words = match same[0].kind {
                    Kind::Edge => end.to_string(),
                    Kind::Out => format!("to {end}"),
                    Kind::In => format!("from {end}"),
                };
                if same.len() > 1 { format!("{words} {}", times(same.len())) } else { words }
            })
            .collect();
        let word = link_word(d, &ways);
        let mut out = format!("{}, {}", d.points[self.at].name, count(ways.len(), word, &format!("{word}s")));
        if !told.is_empty() {
            out += &format!(": {}", told.join(", "));
        }
        out
    }

    pub fn key(&mut self, d: &Diagram, key: Key, now: f64) -> String {
        if !matches!(key, Key::Type(_)) {
            self.typed.clear();
        }
        self.did = Did::Told;
        if let Some(cell) = self.cell {
            return self.in_matrix(d, cell, key, now);
        }
        let last = d.points.len() - 1;
        match key {
            Key::Down if self.at == last => format!("Last vertex, {}", self.here(d)),
            Key::Up if self.at == 0 => format!("First vertex, {}", self.here(d)),
            Key::Down => self.go(d, self.at + 1),
            Key::Up => self.go(d, self.at - 1),
            Key::Home => self.go(d, 0),
            Key::End => self.go(d, last),
            Key::Right | Key::Left => self.choose(d, key == Key::Right),
            Key::Enter => self.walk(d),
            Key::Back => match self.been.pop() {
                Some(p) => {
                    (self.at, self.chosen) = (p, None);
                    format!("Back to {}", self.here(d))
                }
                None => self.nothing("This is where you began"),
            },
            Key::Here => self.here_and_chosen(d),
            Key::Type(c) => match self.named(d, c, now, self.at) {
                Some(i) => self.go(d, i),
                None => self.nothing(format!("No vertex begins with {c}")),
            },
            Key::Tab => self.go_to_matrix(d),
        }
    }

    /// "A, 2 edges: B, C. Chosen: to B".
    fn here_and_chosen(&self, d: &Diagram) -> String {
        match self.chosen {
            Some(k) => format!("{}. Chosen: {}", self.here(d), self.way_words(d, &d.ways(self.at), k, false)),
            None => self.here(d),
        }
    }

    /// To the cell of the chosen link, or to the beginning of this point's row.
    fn go_to_matrix(&mut self, d: &Diagram) -> String {
        let cell = match self.chosen.map(|k| d.ways(self.at)[k]) {
            // (an arrow is in the row where it begins, also when it comes in here)
            Some(w) if w.kind == Kind::In => Cell { row: w.to, column: self.at },
            Some(w) => Cell { row: self.at, column: w.to },
            None => Cell { row: self.at, column: 0 },
        };
        self.cell = Some(cell);
        self.nothing(format!("Matrix. {}", cell.words(d)))
    }

    /// A key in the matrix.
    fn in_matrix(&mut self, d: &Diagram, mut cell: Cell, key: Key, now: f64) -> String {
        if matches!(key, Key::Tab | Key::Back) {
            self.cell = None;
            return format!("Graph. {}", self.here_and_chosen(d));
        }
        self.did = Did::Nothing;
        let words = match key {
            Key::Enter => return self.go_to_edge(d, cell),
            Key::Here => cell.words(d),
            Key::Type(c) => match self.named(d, c, now, cell.row) {
                Some(row) => cell.go_to_row(d, row),
                None => format!("No vertex begins with {c}"),
            },
            _ => cell.step(d, key),
        };
        self.cell = Some(cell);
        words
    }

    /// From a cell to its link in the graph: at the point where it begins, with the link chosen.
    fn go_to_edge(&mut self, d: &Diagram, cell: Cell) -> String {
        let Some(k) = d.ways(cell.row).iter().position(|w| w.to == cell.column && w.kind != Kind::In) else {
            let to = if cell.row == cell.column { "itself" } else { &d.points[cell.column].name };
            return format!("No {} from {} to {to}", link_word(d, &[]), d.points[cell.row].name);
        };
        self.cell = None;
        self.go(d, cell.row);
        (self.chosen, self.did) = (Some(k), Did::Chose(cell.row, cell.column));
        format!("Graph. {}", self.here_and_chosen(d))
    }

    fn nothing(&mut self, why: impl Into<String>) -> String {
        self.did = Did::Nothing;
        why.into()
    }

    fn go(&mut self, d: &Diagram, to: usize) -> String {
        if to != self.at {
            self.been.push(self.at);
            self.at = to;
        }
        self.chosen = None;
        self.here(d)
    }

    fn choose(&mut self, d: &Diagram, on: bool) -> String {
        let ways = d.ways(self.at);
        let word = link_word(d, &ways);
        if ways.is_empty() {
            return self.nothing(format!("{} has no {word}s", d.points[self.at].name));
        }
        let last = ways.len() - 1;
        let (k, end) = match (self.chosen, on) {
            (None, true) => (0, false),
            (None, false) => (last, false),
            (Some(k), true) => ((k + 1).min(last), k == last),
            (Some(k), false) => (k.saturating_sub(1), k == 0),
        };
        self.chosen = Some(k);
        self.did = if ways[k].kind == Kind::In { Did::Chose(ways[k].to, self.at) } else { Did::Chose(self.at, ways[k].to) };
        if end {
            // ("Last arrow, to B", not "Last arrow, arrow to B")
            return format!("{} {word}, {}", if on { "Last" } else { "First" }, self.way_words(d, &ways, k, word == "arrow"));
        }
        self.way_words(d, &ways, k, false)
    }

    fn walk(&mut self, d: &Diagram) -> String {
        let ways = d.ways(self.at);
        let word = link_word(d, &ways);
        let way = match (self.chosen, &ways[..]) {
            (_, []) => return self.nothing(format!("{} has no {word}s", d.points[self.at].name)),
            (Some(k), _) => ways[k],
            (None, [only]) => *only,
            (None, _) => return self.nothing(format!("Choose an {word} first, with Right or Left")),
        };
        let name = &d.points[way.to].name;
        if way.kind == Kind::In {
            return self.nothing(format!("This arrow comes from {name}, so you cannot walk along it. To go to {name}, type its name"));
        }
        self.did = Did::Walked(self.at, way.to);
        if way.to == self.at {
            self.chosen = None;
            return format!("Still at {}", self.here(d));
        }
        self.go(d, way.to)
    }

    /// The point that a letter goes to from the point `at`, with the letters typed just before it.
    fn named(&mut self, d: &Diagram, c: char, now: f64, at: usize) -> Option<usize> {
        let mut found = None;
        if !self.typed.is_empty() && now - self.typed_at < TYPING {
            let text = format!("{}{c}", self.typed);
            found = find(d, &text, false, at);
            if found.is_some() {
                self.typed = text;
            }
        }
        if found.is_none() {
            self.typed = c.to_string();
            found = find(d, &self.typed, true, at);
        }
        self.typed_at = now;
        if found.is_none() {
            self.typed.clear();
        }
        found
    }

    /// The name at the other end of a link.
    fn end<'a>(&self, d: &'a Diagram, w: &Way) -> &'a str {
        if w.to == self.at { "itself" } else { &d.points[w.to].name }
    }

    /// A link as it is chosen: "to B", "arrow from C, 5"; "to B, 1 of 2" when two are the same.
    fn way_words(&self, d: &Diagram, ways: &[Way], k: usize, plain: bool) -> String {
        let label = |w: &Way| d.links[w.link].label.as_str();
        let w = &ways[k];
        let mut out = match w.kind {
            Kind::Edge => "to ",
            Kind::Out if plain => "to ",
            Kind::Out => "arrow to ",
            Kind::In if plain => "from ",
            Kind::In => "arrow from ",
        }
        .to_string();
        out += self.end(d, w);
        if !label(w).is_empty() {
            out += &format!(", {}", label(w));
        }
        let same: Vec<usize> = (0..ways.len()).filter(|&i| (ways[i].to, ways[i].kind, label(&ways[i])) == (w.to, w.kind, label(w))).collect();
        if same.len() > 1 {
            out += &format!(", {} of {}", same.iter().position(|&i| i == k).unwrap() + 1, same.len());
        }
        out
    }
}

/// The point called `text`, or the next one after `at` that begins with it. `fresh`: a name just
/// begun, so typing the name of the point `at` goes on to the next one, as in a list of Windows.
fn find(d: &Diagram, text: &str, fresh: bool, at: usize) -> Option<usize> {
    let low = text.to_lowercase();
    let called = |same: &dyn Fn(&str) -> bool| d.points.iter().position(|p| same(&p.name));
    let exact = called(&|n| n == text).or_else(|| called(&|n| n.to_lowercase() == low));
    if exact.is_some_and(|i| !(fresh && i == at)) {
        return exact;
    }
    let n = d.points.len();
    (fresh as usize..n + fresh as usize).map(|k| (at + k) % n).find(|&i| d.points[i].name.to_lowercase().starts_with(&low))
}

/// What the links at a point are called: "arrow" when all are arrows (at a point without any:
/// when all of the graph's are).
fn link_word(d: &Diagram, ways: &[Way]) -> &'static str {
    let arrows = if ways.is_empty() { !d.links.is_empty() && d.links.iter().all(|l| l.arrow) } else { ways.iter().all(|w| w.kind != Kind::Edge) };
    if arrows { "arrow" } else { "edge" }
}
