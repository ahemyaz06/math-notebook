//! Tables: moving between cells, adding and deleting rows and columns.
use super::*;

impl NotebookApp {
    fn select_cell(&mut self, line: usize, col: usize) {
        let b = self.nb.doc.cell_bounds(line);
        let (a, e) = b[col.min(b.len() - 1)];
        // the cell's text is selected, as in Word, so typing replaces it
        self.set_cursor = Some((e, a));
        self.last_line = line;
    }

    pub(super) fn table_command(&mut self, cmd: Cmd) {
        let Some((line, col)) = self.nb.doc.cell_at(self.caret()) else {
            self.say("Move into a table first.");
            return;
        };
        self.begin_step();
        let doc = &mut self.nb.doc;
        match cmd {
            Cmd::TableAddRow => {
                let l = doc.add_row_below(line);
                let n = doc.table_lines(l).iter().position(|&x| x == l).unwrap_or(0) + 1;
                let (s, _) = doc.cell_bounds(l)[col.min(doc.cell_bounds(l).len() - 1)];
                self.set_cursor = Some((s, s));
                self.say(format!("Row added below; you are in row {n}."));
            }
            Cmd::TableAddColumn => {
                doc.add_column(line, col);
                let (s, _) = doc.cell_bounds(line)[col + 1];
                self.set_cursor = Some((s, s));
                self.say(format!("Column added to the right; you are in column {}.", col + 2));
            }
            Cmd::TableDeleteRow if doc.table_lines(line).len() > 1 => {
                let to = doc.delete_row(line);
                let left = doc.table_lines(to.min(doc.blocks.len() - 1)).len();
                let to = if doc.blocks[to].row.is_some() { to } else { to.saturating_sub(1) };
                let b = doc.cell_bounds(to);
                let (s, _) = b[col.min(b.len() - 1)];
                self.set_cursor = Some((s, s));
                self.say(format!("Row deleted. {left} {} left.", if left == 1 { "row" } else { "rows" }));
            }
            Cmd::TableDeleteColumn if doc.cell_bounds(line).len() > 1 => {
                doc.delete_column(line, col);
                let b = doc.cell_bounds(line);
                let (s, _) = b[col.min(b.len() - 1)];
                self.set_cursor = Some((s, s));
                let n = b.len();
                self.say(format!("Column deleted. {n} {} left.", if n == 1 { "column" } else { "columns" }));
            }
            _ => {
                let to = doc.delete_table(line);
                let (s, _) = doc.line_range(to);
                self.set_cursor = Some((s, s));
                self.say("Table deleted.");
            }
        }
    }

    /// Tab and Shift+Tab in a table: the next or previous cell; Tab in the last cell adds a row.
    pub(super) fn move_cell(&mut self, dir: i32) -> bool {
        let Some((line, col)) = self.nb.doc.cell_at(self.caret()) else { return false };
        let lines = self.nb.doc.table_lines(line);
        let cells: Vec<(usize, usize)> = lines.iter().flat_map(|&l| (0..self.nb.doc.cell_bounds(l).len()).map(move |c| (l, c))).collect();
        let here = cells.iter().position(|&x| x == (line, col)).unwrap_or(0) as i32 + dir;
        if here >= cells.len() as i32 {
            self.begin_step();
            let l = self.nb.doc.add_row_below(*lines.last().unwrap());
            let (s, _) = self.nb.doc.cell_bounds(l)[0];
            self.set_cursor = Some((s, s));
            self.say(format!("Row {} added.", lines.len() + 1));
            return true;
        }
        if here < 0 {
            self.say("First cell of the table.");
            return true;
        }
        let (l, c) = cells[here as usize];
        self.select_cell(l, c);
        true
    }
}
