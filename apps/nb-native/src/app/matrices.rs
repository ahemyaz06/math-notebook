//! A matrix written cell by cell in the window (Insert > Matrix, and Ctrl+E on one). Which key does
//! what in the grid, and every word about it, is in nb-maths (`grid`); here the keys go in, its
//! answers are said, and the finished matrix becomes an equation of the document.
use super::*;
use crate::graphpic::{self, Ink};
use egui::{Pos2, Rect, Vec2};
use nb_maths::grid::{Grid, Key as Step, Place};

const NAME: &str = "Matrix";
const KEYS: &str = "Type a number and press Right for the next one; Enter goes to the start of the next row. The arrows go from cell to cell, Home and End to the first and last column. Tab goes to the number of rows, then to the number of columns, where Up and Down change it, then back to the cells. J reads the row, Control+J the column, Shift+J the diagonal, and once more the other diagonal. K multiplies the numbers read last. Space says where you are. Backspace takes away the last character, Delete all of the cell. F2 types j, k and spaces too. Control+Enter puts the matrix in the document, Control+E does and opens it as text, Escape goes back without it.";

/// The matrix you are writing.
pub struct MatrixMode {
    pub grid: Grid,
    /// The equation it came from.
    editing: Option<usize>,
    /// Escape was pressed, and the next one leaves the numbers out.
    leaving: bool,
}

impl NotebookApp {
    /// For tests: the matrix that is open.
    pub fn matrix_mode(&self) -> Option<&MatrixMode> {
        self.matrix.as_ref()
    }

    /// Insert > Matrix.
    pub(super) fn new_matrix(&mut self) {
        self.open_grid(Grid::new(), None);
    }

    /// Ctrl+E on an equation with one matrix in it: the grid. False: it is for the equation box.
    pub(super) fn edit_matrix(&mut self, i: usize) -> bool {
        let Some(grid) = Grid::of(self.latex_at(i)) else { return false };
        self.open_grid(grid, Some(i));
        true
    }

    fn open_grid(&mut self, grid: Grid, editing: Option<usize>) {
        let (rows, columns) = grid.size();
        let many = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let what = if editing.is_none() { "New matrix" } else { NAME };
        self.say(format!("{what}, {} and {}. {}. F1 lists the keys.", many(rows, "row"), many(columns, "column"), grid.here()));
        self.matrix = Some(MatrixMode { grid, editing, leaving: false });
    }

    /// Every key that is not a menu's goes to the grid.
    pub(super) fn take_matrix_keys(&mut self, ctx: &egui::Context) {
        enum Press {
            Step(Step),
            Done,
            Help,
            Escape,
        }
        let mut pressed = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key { key: Key::Enter, pressed: true, modifiers, repeat, .. } if modifiers.ctrl && !modifiers.alt => {
                    if !repeat {
                        pressed.push(Press::Done);
                    }
                    false
                }
                egui::Event::Key { key: Key::J, pressed: true, modifiers, repeat, .. } if modifiers.ctrl && !modifiers.alt && !modifiers.shift => {
                    if !repeat {
                        pressed.push(Press::Step(Step::ReadColumn));
                    }
                    false
                }
                egui::Event::Key { modifiers, .. } if modifiers.ctrl || modifiers.alt => true,
                egui::Event::Key { key, pressed: true, repeat, modifiers, .. } => {
                    pressed.extend(match key {
                        Key::ArrowDown => Some(Press::Step(Step::Down)),
                        Key::ArrowUp => Some(Press::Step(Step::Up)),
                        Key::ArrowRight => Some(Press::Step(Step::Right)),
                        Key::ArrowLeft => Some(Press::Step(Step::Left)),
                        Key::Home => Some(Press::Step(Step::Home)),
                        Key::End => Some(Press::Step(Step::End)),
                        Key::Backspace => Some(Press::Step(Step::Backspace)),
                        Key::Delete => Some(Press::Step(Step::Delete)),
                        // (held down, these would run on past where you meant to stop)
                        Key::Enter if !repeat => Some(Press::Step(Step::Enter)),
                        Key::Tab if !repeat => Some(Press::Step(if modifiers.shift { Step::BackTab } else { Step::Tab })),
                        Key::Space if !repeat => Some(Press::Step(Step::Space)),
                        Key::J if !repeat => Some(Press::Step(if modifiers.shift { Step::Diagonal } else { Step::ReadRow })),
                        Key::K if !repeat => Some(Press::Step(Step::Times)),
                        Key::F2 if !repeat => Some(Press::Step(Step::Letters)),
                        Key::F1 => Some(Press::Help),
                        Key::Escape if !repeat => Some(Press::Escape),
                        _ => None,
                    });
                    false
                }
                egui::Event::Key { .. } => false,
                egui::Event::Text(t) => {
                    pressed.extend(t.chars().filter(|c| !c.is_whitespace() && !c.is_control()).map(|c| Press::Step(Step::Type(c))));
                    false
                }
                _ => true,
            })
        });
        for p in pressed {
            let Some(m) = self.matrix.as_mut() else { return };
            let leaving = std::mem::take(&mut m.leaving);
            let (changed, new) = (m.grid.changed(), m.editing.is_none());
            match p {
                Press::Step(s) => {
                    let words = m.grid.key(s);
                    // (nothing to say: j as a letter, when J has just read the row)
                    if !words.is_empty() {
                        self.say(words);
                    }
                }
                Press::Done => {
                    if let Err(e) = self.keep_matrix() {
                        self.say(e);
                    }
                }
                Press::Help => self.say(KEYS),
                Press::Escape if changed && !leaving => {
                    m.leaving = true;
                    self.say(if new {
                        "This matrix is not in the document. Control+Enter puts it there, Escape again leaves it out."
                    } else {
                        "Your changes are not in the document. Control+Enter puts them there, Escape again leaves them out."
                    });
                }
                Press::Escape => {
                    self.close_matrix();
                    // Shown, not said (as for a graph): NVDA reads the line.
                    self.status = "Back to the document.".into();
                }
            }
        }
    }

    fn close_matrix(&mut self) {
        self.matrix = None;
        self.focus_doc = true;
    }

    /// The matrix becomes an equation, or takes the place of the one it came from. Which one it is.
    fn keep_matrix(&mut self) -> Result<Option<usize>, String> {
        let Some(m) = self.matrix.as_mut() else { return Ok(None) };
        let (done, editing) = (m.grid.done()?, m.editing);
        let said = if m.grid.changed() { done.said } else { "Nothing was changed.".into() };
        self.put_equation(&done.latex, editing)?;
        // (NVDA reads the line itself when it can read the document)
        let words = if self.uia_active() { said } else { format!("{said} {}", self.status) };
        self.close_matrix();
        self.say(words);
        let end = self.set_cursor.map(|c| c.0);
        Ok(editing.or_else(|| self.nb.doc.atoms.iter().position(|a| Some(a.end()) == end)))
    }

    /// Ctrl+E in the grid: the equation box, where something can be written beside the matrix.
    pub(super) fn matrix_as_text(&mut self) {
        if self.matrix.as_ref().is_some_and(|m| m.editing.is_none() && !m.grid.changed()) {
            self.close_matrix();
            self.open_equation_dialog(None, None, None);
            return;
        }
        match self.keep_matrix() {
            Ok(i) => self.open_equation_dialog(i, None, None),
            Err(e) => self.say(e),
        }
    }

    pub(super) fn matrix_view(&mut self, ui: &mut egui::Ui) {
        let Some(m) = &self.matrix else { return };
        ui.heading(NAME);
        ui.label("Type a number, then Right. Enter: the next row. Tab: rows and columns. J, Shift+J, Control+J: read a line. K: multiply it. Control+Enter: done. F1 lists all the keys.");
        let (rows, columns) = m.grid.size();
        let mark = |place: Place, words: String| {
            let words = egui::RichText::new(words).size(18.0);
            if m.grid.place() == place { words.strong().underline() } else { words }
        };
        ui.horizontal(|ui| {
            ui.label(mark(Place::Rows, format!("Rows: {rows}")));
            ui.add_space(20.0);
            ui.label(mark(Place::Columns, format!("Columns: {columns}")));
        });
        let size = egui::vec2(ui.available_width().min(900.0), (ui.available_height() - 10.0).max(200.0));
        let (resp, painter) = ui.allocate_painter(size, egui::Sense::click());
        graphpic::show(&painter, resp.rect, inks(&m.grid, resp.rect, ui.visuals().dark_mode));
        // The grid keeps the focus: Tab and the arrows are its own, and do not move it on.
        if !resp.has_focus() && self.dialog.is_none() {
            resp.request_focus();
        }
        let keys = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, keys));
        ui.ctx().accesskit_node_builder(resp.id, |n| {
            n.set_role(egui::accesskit::Role::Application);
            n.set_label(NAME);
        });
    }
}

/// The cells in `r`, a box round each and a thick one round the cell you are in. Of a large matrix,
/// as much as there is room for, with that cell in the middle.
fn inks(g: &Grid, r: Rect, dark: bool) -> Vec<Ink> {
    let (quiet, blue) = (graphpic::quiet(dark), graphpic::colour(0, dark));
    let ((rows, columns), (row, column)) = (g.size(), g.at());
    let letters = (0..rows).flat_map(|r| (0..columns).map(move |c| (r, c))).map(|(r, c)| g.text(r, c).chars().count()).max().unwrap_or(0);
    let each = Vec2::new((letters as f32 * 10.0 + 20.0).clamp(50.0, r.width() / 2.0), 36.0);
    let part = |room: f32, each: f32, at: usize, of: usize| {
        let fit = ((room / each) as usize).clamp(1, of);
        let first = at.saturating_sub(fit / 2).min(of - fit);
        first..first + fit
    };
    let (down, across) = (part(r.height(), each.y, row, rows), part(r.width(), each.x, column, columns));
    let mut out = vec![Ink::Ground(graphpic::ground(dark))];
    let mut here = None;
    for (j, y) in down.enumerate() {
        for (i, x) in across.clone().enumerate() {
            let cell = Rect::from_min_size(r.min + each * Vec2::new(i as f32, j as f32), each).shrink(2.0);
            let round_it = vec![cell.left_top(), cell.right_top(), cell.right_bottom(), cell.left_bottom(), cell.left_top()];
            if !g.text(y, x).is_empty() {
                let at: Pos2 = cell.center();
                out.push(Ink::Words { at, text: g.text(y, x).into(), size: 18.0, colour: blue, behind: None });
            }
            if (y, x) == (row, column) && g.place() == Place::Cells {
                here = Some(Ink::Line { points: round_it, width: 3.0, colour: Color32::from_rgb(220, 120, 0), dashed: false });
            } else {
                out.push(Ink::Line { points: round_it, width: 1.0, colour: quiet, dashed: false });
            }
        }
    }
    out.extend(here);
    out
}
