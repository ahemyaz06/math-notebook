//! A graph of vertices and edges as the notebook's file keeps it, its picture, and its matrix drawn.
//!
//! It is a record among the graphs, like a graph of functions, but with what was typed in place of
//! curves: `{"summary": "3 vertices and 3 edges. ...", "diagram": {"typed": "A-B, B-C, C-A"}}`.

use crate::graphpic::{self, Ink};
use eframe::egui::{Color32, Pos2, Rect, Vec2};
use nb_diagram::Diagram;
use nb_diagram::layout::{Layout, Place, short};
use nb_diagram::matrix::Cell;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// Where you are: the ring round a vertex, the chosen edge, the box round a cell.
const HERE: Color32 = Color32::from_rgb(220, 120, 0);

pub fn record(typed: &str, d: &Diagram) -> Value {
    json!({"summary": d.summary(), "diagram": {"typed": typed}})
}

/// What was typed, when the record is one of vertices and edges.
pub fn typed(rec: &Value) -> Option<&str> {
    rec.get("diagram").map(|d| d["typed"].as_str().unwrap_or(""))
}

/// The picture of a graph of vertices and edges. Where everything goes (nb-diagram's `Layout`) is
/// kept with the size it was worked out for, so a frame only draws it.
#[derive(Default)]
pub struct DiagramPicture {
    made: RefCell<Option<(Vec2, Rc<Layout>)>>,
}

impl DiagramPicture {
    fn layout(&self, d: &Diagram, size: Vec2) -> Rc<Layout> {
        let mut made = self.made.borrow_mut();
        match &*made {
            Some((its, layout)) if *its == size => layout.clone(),
            _ => {
                let layout = Rc::new(Layout::new(d, [size.x, size.y]));
                *made = Some((size, layout.clone()));
                layout
            }
        }
    }

    /// The picture in `r`. `here`: the vertex you are at, which gets a ring round it, and the edge
    /// you have chosen, which is thick.
    pub fn inks(&self, d: &Diagram, r: Rect, dark: bool, here: Option<(usize, Option<usize>)>) -> Vec<Ink> {
        let l = self.layout(d, r.size());
        let at = |p: Place| Pos2::new(r.min.x + p[0], r.min.y + p[1]);
        let (ground, line, blue) = (graphpic::ground(dark), graphpic::quiet(dark), graphpic::colour(0, dark));
        let chosen = here.and_then(|(_, link)| link);

        let mut out = vec![Ink::Ground(ground)];
        // (the chosen edge last, over the others)
        for k in (0..l.links.len()).filter(|k| Some(*k) != chosen).chain(chosen) {
            let (width, colour) = if Some(k) == chosen { (4.0, HERE) } else { (l.width, line) };
            out.push(Ink::Line { points: l.links[k].iter().map(|p| at(*p)).collect(), width, colour, dashed: false });
            if let Some(head) = l.heads[k] {
                out.push(Ink::Area { corners: head.map(at).to_vec(), colour });
            }
        }
        let words = |t: &nb_diagram::layout::Text, behind: Option<Color32>| Ink::Words { at: at(t.at), text: t.words.clone(), size: t.size, colour: line, behind };
        out.extend(l.labels.iter().map(|t| words(t, Some(ground))));
        out.extend(l.points.iter().map(|p| Ink::Dot { at: at(*p), size: l.dot, fill: blue, edge: blue }));
        out.extend(l.names.iter().map(|t| words(t, None)));
        if let Some((k, _)) = here {
            let p = at(l.points[k]);
            out.push(Ink::Dot { at: p, size: l.dot + 4.0, fill: Color32::TRANSPARENT, edge: HERE });
            // in a graph with too many names for the picture, the one you are at is still there
            if l.names.is_empty() {
                let up = if p.y - r.min.y < 30.0 { 20.0 } else { -20.0 };
                out.push(Ink::Words { at: p + Vec2::new(0.0, up), text: d.points[k].name.clone(), size: 14.0, colour: line, behind: Some(ground) });
            }
        }
        out.push(Ink::Border(line));
        out
    }
}

/// The matrix in `r`, in place of the picture: the names above the columns and beside the rows,
/// and a box round the cell you are in. Of a large graph, as much as there is room for, with that
/// cell in the middle.
pub fn matrix_inks(d: &Diagram, r: Rect, dark: bool, here: Cell) -> Vec<Ink> {
    let (quiet, blue) = (graphpic::quiet(dark), graphpic::colour(0, dark));
    let names: Vec<String> = d.points.iter().map(|p| short(&p.name)).collect();
    let letters = names.iter().map(|n| n.chars().count()).max().unwrap_or(1);
    let place = Vec2::new((letters as f32 * 9.0 + 14.0).max(40.0), 30.0);
    let part = |room: f32, each: f32, at: usize| {
        let fit = ((room / each) as usize).saturating_sub(1).clamp(1, names.len());
        let first = at.saturating_sub(fit / 2).min(names.len() - fit);
        first..first + fit
    };
    let (rows, columns) = (part(r.height(), place.y, here.row), part(r.width(), place.x, here.column));
    // (the names are the first row and the first column of what is drawn)
    let middle = |row: usize, column: usize| r.min + place * Vec2::new(column as f32 + 0.5, row as f32 + 0.5);
    let words = |at: Pos2, text: &str, colour: Color32| Ink::Words { at, text: text.into(), size: 16.0, colour, behind: None };

    let mut out = vec![Ink::Ground(graphpic::ground(dark))];
    out.extend(columns.clone().enumerate().map(|(i, column)| words(middle(0, i + 1), &names[column], quiet)));
    for (j, row) in rows.clone().enumerate() {
        out.push(words(middle(j + 1, 0), &names[row], quiet));
        for (i, column) in columns.clone().enumerate() {
            let number = d.adjacent(row, column);
            out.push(words(middle(j + 1, i + 1), &number.to_string(), if number == 0 { quiet } else { blue }));
        }
    }
    let end = r.min + place * Vec2::new(columns.len() as f32 + 1.0, rows.len() as f32 + 1.0);
    let corner = r.min + place;
    for points in [vec![Pos2::new(r.min.x, corner.y), Pos2::new(end.x, corner.y)], vec![Pos2::new(corner.x, r.min.y), Pos2::new(corner.x, end.y)]] {
        out.push(Ink::Line { points, width: 1.0, colour: quiet, dashed: false });
    }
    let cell = Rect::from_center_size(middle(here.row - rows.start + 1, here.column - columns.start + 1), place - Vec2::splat(4.0));
    let round_it = vec![cell.left_top(), cell.right_top(), cell.right_bottom(), cell.left_bottom(), cell.left_top()];
    out.push(Ink::Line { points: round_it, width: 3.0, colour: HERE, dashed: false });
    out.push(Ink::Border(quiet));
    out
}
