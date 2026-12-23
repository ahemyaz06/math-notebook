//! A matrix written cell by cell: the grid behind Insert > Matrix. Keys go in and the words to say
//! come out; what is drawn and which key is which is the window's work.
//!
//! What is typed stands in the cell as it was typed (1/2, x^2). It is read as maths only when the
//! matrix is done, so a slip is named with its cell. A cell that was not touched keeps its LaTeX.
//!
//! Speed: a key changes one cell or reads one line of at most 20, so there is nothing to wait for.
use crate::equation::{matrix_in_latex, plain_to_latex, typed_form};

/// The most rows, and the most columns.
pub const MOST: usize = 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    /// To the start of the next row.
    Enter,
    Tab,
    BackTab,
    Space,
    Backspace,
    Delete,
    /// From now on j, k and the space are typed too, until you leave the cell.
    Letters,
    ReadRow,
    ReadColumn,
    /// The diagonal down to the right; again, the one down to the left.
    Diagonal,
    /// The numbers of the line read last, multiplied.
    Times,
    Type(char),
}

/// Where the keys go: to a cell, or to the number of rows or columns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Cells,
    Rows,
    Columns,
}

#[derive(Clone, Default)]
struct Cell {
    text: String,
    /// What it was in the equation: its typed form and its LaTeX.
    was: Option<(String, String)>,
}

/// Cells that were read together, for multiplying them.
struct Line {
    name: String,
    cells: Vec<(usize, usize)>,
}

#[derive(Debug)]
pub struct Done {
    pub latex: String,
    pub said: String,
}

pub struct Grid {
    /// All 20 by 20, so a row that is taken away and brought back still has its numbers.
    cells: Vec<Vec<Cell>>,
    rows: usize,
    columns: usize,
    /// Was the number of rows, or of columns, chosen? If not, the empty ones at the end are left out.
    chosen: (bool, bool),
    at: (usize, usize),
    place: Place,
    /// Nothing was typed since you came to this cell: the next character takes the place of all of it.
    fresh: bool,
    letters: bool,
    line: Option<Line>,
    /// The last diagonal read here went down to the right.
    went_right: bool,
    kind: String,
    /// The equation it came from, and what stands before and after the matrix in it.
    whole: String,
    around: (String, String),
    changed: bool,
}

impl Default for Grid {
    fn default() -> Grid {
        Grid::new()
    }
}

/// As it is said: NVDA passes over a "-" or a "/" at most settings, and -2 would be heard as 2.
fn spoken(cell: &str) -> String {
    if cell.trim().is_empty() {
        return "empty".into();
    }
    let words = cell.replace('-', " minus ").replace('/', " over ").replace('*', " times ").replace('^', " to the ");
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How many: "1 row", "4 rows".
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// A number as a fraction in lowest terms: -3, 0.25, 2/3. None: it is something else.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Number {
    top: i128,
    bottom: i128,
}
impl Number {
    fn new(top: i128, bottom: i128) -> Option<Number> {
        let (mut a, mut b) = (top.checked_abs()?, bottom.checked_abs()?);
        if b == 0 {
            return None;
        }
        while b != 0 {
            (a, b) = (b, a % b);
        }
        let sign = if bottom < 0 { -1 } else { 1 };
        Some(Number { top: sign * top / a, bottom: sign * bottom / a })
    }
    fn read(text: &str) -> Result<Number, Unread> {
        let text = text.trim();
        let (minus, text) = text.strip_prefix('-').map_or((1, text), |t| (-1, t));
        let part = |t: &str| {
            let t = t.trim();
            let (whole, after) = t.split_once('.').unwrap_or((t, ""));
            if whole.len() + after.len() == 0 || !(whole.to_string() + after).chars().all(|c| c.is_ascii_digit()) {
                return Err(Unread::NoNumber);
            }
            let top = format!("0{whole}{after}").parse().map_err(|_| Unread::TooLarge)?;
            let bottom = 10i128.checked_pow(after.len() as u32).ok_or(Unread::TooLarge)?;
            Number::new(top, bottom).ok_or(Unread::NoNumber)
        };
        let (above, below) = match text.split_once('/') {
            Some((a, b)) => (part(a)?, part(b)?),
            None => (part(text)?, Number { top: 1, bottom: 1 }),
        };
        if below.top == 0 {
            return Err(Unread::NoNumber);
        }
        above.times(Number { top: minus * below.bottom, bottom: below.top }).ok_or(Unread::TooLarge)
    }
    fn times(self, other: Number) -> Option<Number> {
        // (each top against the other bottom first: smaller numbers on the way)
        let a = Number::new(self.top, other.bottom)?;
        let b = Number::new(other.top, self.bottom)?;
        Number::new(a.top.checked_mul(b.top)?, a.bottom.checked_mul(b.bottom)?)
    }
    /// 3, 0.02 or 1/3: a decimal where the numbers were decimals and it ends.
    fn write(self, as_fraction: bool) -> String {
        let places = (0..30).find(|n| 10i128.pow(*n) % self.bottom == 0);
        match places {
            _ if self.bottom == 1 => self.top.to_string(),
            Some(n) if !as_fraction && self.top.checked_mul(10i128.pow(n) / self.bottom).is_some() => {
                let digits = format!("{:0>1$}", (self.top * (10i128.pow(n) / self.bottom)).abs(), n as usize + 1);
                let (whole, after) = digits.split_at(digits.len() - n as usize);
                format!("{}{whole}.{after}", if self.top < 0 { "-" } else { "" })
            }
            _ => format!("{}/{}", self.top, self.bottom),
        }
    }
}
enum Unread {
    NoNumber,
    TooLarge,
}

impl Grid {
    /// An empty matrix, 5 by 5.
    pub fn new() -> Grid {
        Grid {
            cells: vec![vec![Cell::default(); MOST]; MOST],
            rows: 5,
            columns: 5,
            chosen: (false, false),
            at: (0, 0),
            place: Place::Cells,
            fresh: true,
            letters: false,
            line: None,
            went_right: false,
            kind: "bmatrix".into(),
            whole: String::new(),
            around: Default::default(),
            changed: false,
        }
    }

    /// The one matrix in an equation, with what stands around it kept. None: there is none, there
    /// are more, or a cell has something that typed text cannot hold.
    pub fn of(latex: &str) -> Option<Grid> {
        let m = matrix_in_latex(latex)?;
        let (rows, columns) = (m.rows.len(), m.rows[0].len());
        if rows > MOST || columns > MOST {
            return None;
        }
        let mut g = Grid { rows, columns, chosen: (true, true), kind: m.kind, whole: latex.into(), around: (m.before, m.after), ..Grid::new() };
        for (r, row) in m.rows.iter().enumerate() {
            for (c, latex) in row.iter().enumerate() {
                let text = typed_form(latex)?;
                g.cells[r][c] = Cell { text: text.clone(), was: Some((text, latex.trim().into())) };
            }
        }
        Some(g)
    }

    pub fn size(&self) -> (usize, usize) {
        (self.rows, self.columns)
    }
    pub fn at(&self) -> (usize, usize) {
        self.at
    }
    pub fn place(&self) -> Place {
        self.place
    }
    /// What was typed in a cell.
    pub fn text(&self, row: usize, column: usize) -> &str {
        &self.cells[row][column].text
    }
    pub fn changed(&self) -> bool {
        self.changed
    }
    /// Was it made from an equation in the document?
    pub fn is_new(&self) -> bool {
        self.whole.is_empty()
    }

    fn cell(&mut self) -> &mut Cell {
        &mut self.cells[self.at.0][self.at.1]
    }
    fn said(&self) -> String {
        spoken(self.text(self.at.0, self.at.1))
    }
    fn is_empty(&self, row: usize, column: usize) -> bool {
        self.text(row, column).trim().is_empty()
    }

    /// Where you are, in full.
    pub fn here(&self) -> String {
        match self.place {
            Place::Cells => format!("Row {}, column {}: {}", self.at.0 + 1, self.at.1 + 1, self.said()),
            Place::Rows => format!("Rows: {}. Up and Down change it.", self.rows),
            Place::Columns => format!("Columns: {}. Up and Down change it.", self.columns),
        }
    }

    /// The size without the empty rows and columns at the end, where that was not chosen.
    fn used(&self) -> (usize, usize) {
        let full = |r: usize, c: usize| !self.is_empty(r, c);
        let rows = (0..self.rows).rev().find(|r| (0..self.columns).any(|c| full(*r, c))).map_or(0, |r| r + 1);
        let columns = (0..self.columns).rev().find(|c| (0..self.rows).any(|r| full(r, *c))).map_or(0, |c| c + 1);
        (if self.chosen.0 { self.rows } else { rows }, if self.chosen.1 { self.columns } else { columns })
    }

    pub fn key(&mut self, key: Key) -> String {
        match self.place {
            Place::Cells => self.key_in_cell(key),
            place => self.key_in_size(key, place == Place::Rows),
        }
    }

    fn key_in_size(&mut self, key: Key, rows: bool) -> String {
        let what = if rows { "row" } else { "column" };
        let n = if rows { self.rows } else { self.columns };
        let to = match key {
            Key::Up if n == MOST => return format!("{} is the most.", count(n, what)),
            Key::Down if n == 1 => return format!("{} is the least.", count(n, what)),
            Key::Up => n + 1,
            Key::Down => n - 1,
            Key::Tab => return self.go_to(if rows { Place::Columns } else { Place::Cells }),
            Key::BackTab => return self.go_to(if rows { Place::Cells } else { Place::Rows }),
            Key::Enter => return self.go_to(Place::Cells),
            Key::Space => return self.here(),
            _ => return format!("Up and Down change the number of {what}s. Tab goes on."),
        };
        self.changed = true;
        self.line = None;
        let lost = if rows {
            self.rows = to;
            self.chosen.0 = true;
            to < n && (0..self.columns).any(|c| !self.is_empty(to, c))
        } else {
            self.columns = to;
            self.chosen.1 = true;
            to < n && (0..self.rows).any(|r| !self.is_empty(r, to))
        };
        self.at = (self.at.0.min(self.rows - 1), self.at.1.min(self.columns - 1));
        let said = count(to, what);
        if lost { format!("{said}. What is in {what} {n} is left out. Up brings it back.") } else { said }
    }

    fn go_to(&mut self, place: Place) -> String {
        self.place = place;
        self.leave();
        self.here()
    }
    /// What belonged to the cell you were in ends.
    fn leave(&mut self) {
        (self.fresh, self.letters, self.line, self.went_right) = (true, false, None, false);
    }

    fn move_to(&mut self, row: usize, column: usize) -> String {
        let (r, c) = self.at;
        self.at = (row, column);
        self.leave();
        match (row != r, column != c) {
            (true, false) => format!("Row {}: {}", row + 1, self.said()),
            (false, true) => format!("Column {}: {}", column + 1, self.said()),
            _ => self.here(),
        }
    }
    fn edge(&self, what: &str) -> String {
        let said = self.said();
        let mut letters = said.chars();
        // ("Empty": it begins a sentence here. Letters of maths stay as they are.)
        let said = if said == "empty" { letters.next().map(|c| c.to_ascii_uppercase()).into_iter().chain(letters).collect() } else { said };
        format!("{what} {said}")
    }

    fn key_in_cell(&mut self, key: Key) -> String {
        let (r, c) = self.at;
        match key {
            Key::Left if c == 0 => self.edge("First column."),
            Key::Right if c + 1 == self.columns => self.edge("Last column."),
            Key::Up if r == 0 => self.edge("First row."),
            Key::Down if r + 1 == self.rows => self.edge("Last row."),
            Key::Home if c == 0 => self.edge("First column."),
            Key::End if c + 1 == self.columns => self.edge("Last column."),
            Key::Left => self.move_to(r, c - 1),
            Key::Right => self.move_to(r, c + 1),
            Key::Up => self.move_to(r - 1, c),
            Key::Down => self.move_to(r + 1, c),
            Key::Home => self.move_to(r, 0),
            Key::End => self.move_to(r, self.columns - 1),
            Key::Enter if r + 1 == self.rows => "Last row. Control+Enter puts the matrix in the document.".into(),
            Key::Enter => {
                self.move_to(r + 1, 0);
                self.here()
            }
            Key::Tab => self.go_to(Place::Rows),
            Key::BackTab => self.go_to(Place::Columns),
            Key::Space if self.letters => self.typed(' '),
            Key::Space => self.here(),
            Key::Backspace => {
                if self.cell().text.pop().is_some() {
                    self.changed = true;
                }
                (self.fresh, self.line) = (false, None);
                self.said()
            }
            Key::Delete => {
                self.changed |= !self.cell().text.is_empty();
                self.cell().text.clear();
                self.line = None;
                self.said()
            }
            Key::Letters => {
                (self.letters, self.fresh) = (true, false);
                self.edge("All letters are typed now, also j and k.")
            }
            Key::Type('j' | 'J' | 'k' | 'K') if !self.letters => String::new(), // (they are commands)
            Key::Type(ch) => self.typed(ch),
            Key::ReadRow | Key::Diagonal | Key::Times if self.letters => String::new(),
            Key::ReadRow => {
                let columns = self.used().1;
                self.went_right = false;
                self.read(format!("Row {}", r + 1), (0..columns).map(|c| (r, c)).collect(), false)
            }
            Key::ReadColumn => {
                let rows = self.used().0;
                self.went_right = false;
                self.read(format!("Column {}", c + 1), (0..rows).map(|r| (r, c)).collect(), false)
            }
            Key::Diagonal => {
                let (rows, columns) = self.used();
                self.went_right = !self.went_right;
                let (name, cells): (&str, Vec<_>) = if self.went_right {
                    let first = r.min(c);
                    let name = if r == c { "Main diagonal" } else { "Diagonal down to the right" };
                    (name, (0..MOST).map(|k| (r - first + k, c - first + k)).collect())
                } else {
                    let first = r.min(columns.saturating_sub(1).saturating_sub(c));
                    ("Diagonal down to the left", (0..=c + first).map(|k| (r - first + k, c + first - k)).collect())
                };
                self.read(name.into(), cells.into_iter().filter(|(r, c)| *r < rows && *c < columns).collect(), true)
            }
            Key::Times => self.multiply(),
        }
    }

    fn typed(&mut self, ch: char) -> String {
        if std::mem::take(&mut self.fresh) {
            self.cell().text.clear();
        }
        self.cell().text.push(ch);
        self.changed = true;
        self.line = None;
        self.said()
    }

    /// The cells of a line, one after the other; `placed` with the place of each.
    fn read(&mut self, name: String, cells: Vec<(usize, usize)>, placed: bool) -> String {
        let said = if cells.iter().all(|(r, c)| *r >= self.used().0 || *c >= self.used().1 || self.is_empty(*r, *c)) {
            format!("{name} is empty.")
        } else if placed {
            let each = |(r, c): &(usize, usize)| format!("row {}, column {}: {}", r + 1, c + 1, spoken(self.text(*r, *c)));
            format!("{name}: {}", cells.iter().map(each).collect::<Vec<_>>().join("; "))
        } else {
            format!("{name}: {}", cells.iter().map(|(r, c)| spoken(self.text(*r, *c))).collect::<Vec<_>>().join(", "))
        };
        self.line = Some(Line { name, cells });
        said
    }

    fn multiply(&mut self) -> String {
        if self.line.is_none() {
            let columns = self.used().1;
            self.line = Some(Line { name: format!("Row {}", self.at.0 + 1), cells: (0..columns).map(|c| (self.at.0, c)).collect() });
        }
        let line = self.line.as_ref().unwrap();
        if line.cells.iter().all(|(r, c)| self.is_empty(*r, *c)) {
            return format!("{} is empty.", line.name);
        }
        let mut product = Some(Number { top: 1, bottom: 1 });
        for (r, c) in &line.cells {
            let place = format!("Row {}, column {} is {}", r + 1, c + 1, spoken(self.text(*r, *c)));
            match Number::read(self.text(*r, *c)) {
                Ok(n) => product = product.and_then(|p| p.times(n)),
                Err(Unread::TooLarge) => product = None,
                Err(Unread::NoNumber) if self.is_empty(*r, *c) => return format!("{place}, so there is no product."),
                Err(Unread::NoNumber) => return format!("{place}, not a number, so there is no product."),
            }
        }
        let numbers: Vec<&str> = line.cells.iter().map(|(r, c)| self.text(*r, *c)).collect();
        if let [one] = numbers[..] {
            return format!("{} has only one number, {}.", line.name, spoken(one));
        }
        let Some(product) = product else { return "The product is too large to work out here.".into() };
        let product = product.write(numbers.iter().any(|n| n.contains('/')));
        format!("{}: {} is {}", line.name, numbers.iter().map(|n| spoken(n)).collect::<Vec<_>>().join(" times "), spoken(&product))
    }

    /// The equation, or what is still wrong; then you are at the cell it is about.
    pub fn done(&mut self) -> Result<Done, String> {
        let (rows, columns) = self.used();
        if (0..self.rows).all(|r| (0..self.columns).all(|c| self.is_empty(r, c))) {
            return Err("The matrix is empty. Type a number, or press Escape to go back.".into());
        }
        let mut lines = Vec::new();
        for r in 0..rows {
            let mut line = Vec::new();
            for c in 0..columns {
                match self.latex_of(r, c) {
                    Ok(latex) => line.push(latex),
                    Err(e) => {
                        self.go_to(Place::Cells);
                        self.at = (r, c);
                        return Err(format!("Row {}, column {}{e}", r + 1, c + 1));
                    }
                }
            }
            lines.push(line.join(" & "));
        }
        let kind = &self.kind;
        let latex = if self.changed {
            format!("{}\\begin{{{kind}}} {} \\end{{{kind}}}{}", self.around.0, lines.join(" \\\\ "), self.around.1)
        } else {
            self.whole.clone()
        };
        Ok(Done { latex, said: format!("{rows} by {columns} matrix.") })
    }

    fn latex_of(&self, row: usize, column: usize) -> Result<String, String> {
        let cell = &self.cells[row][column];
        if let Some((text, latex)) = &cell.was
            && *text == cell.text
        {
            return Ok(latex.clone());
        }
        let text = cell.text.trim();
        if text.is_empty() {
            return Err(" is empty. Type a number there, 0 if there is none.".into());
        }
        let mut depth = 0;
        let comma = text.chars().any(|ch| {
            depth += "([{".contains(ch) as i32 - ")]}".contains(ch) as i32;
            ch == ',' && depth <= 0
        });
        if comma {
            return Err(match text.split_once(',') {
                Some((a, b)) if Number::read(a).is_ok() && b.chars().all(|c| c.is_ascii_digit()) && !b.is_empty() => format!(": a comma parts two numbers. Write {a}.{b} with a point."),
                _ => ": a comma parts two numbers, and a cell has one.".into(),
            });
        }
        let latex = plain_to_latex(text).map_err(|e| format!(": {}", e.0))?;
        // what the grid could not open again must not go in
        if latex.trim().is_empty() || latex.contains("\\begin{") || typed_form(&latex).is_none() {
            return Err(": this cannot stand in a cell.".into());
        }
        Ok(latex)
    }
}
