//! Graphs of vertices and edges in the window: typed in a box, kept as one line of the document,
//! and walked through with the keys. What is maths, and every word about the graph, is in the
//! crate nb-diagram; here the keys go in and its answers are said.
use super::*;
use nb_diagram::Diagram;
use nb_diagram::walk::{Did, Key as Step, Walk};

const KEYS: &str = "Down and Up go to the next and previous vertex, Home and End to the first and last. A letter or digit goes to the vertex with that name. Right and Left choose an edge here, Enter walks along it, Backspace goes back to where you were. Space says where you are. Tab goes to the matrix, to the cell of the edge you chose. Control+E changes the graph, Control+Enter opens the menu, Escape goes back to the document.";
const MATRIX_KEYS: &str = "The adjacency matrix has a row and a column for each vertex. A cell says how many edges go from its row's vertex to its column's. Right and Left go to the next and previous column, Down and Up to the next and previous row, Home and End to the first and last column. A letter or digit goes to the row of that vertex. Space says the row and the column. Enter goes to the cell's edge in the graph. Tab goes back to where you were in the graph, Escape to the document.";

/// Where a vertex is in sound: how far left or right (-0.8 to 0.8), and its height in octaves
/// above the graphs' lowest note. The first is lowest and on the left, the last highest and on the
/// right, all evenly apart: a fourth, or less when there are more than seven, to keep them within
/// three octaves.
fn place_in_sound(k: usize, of: usize) -> (f64, f64) {
    let steps = of.saturating_sub(1).max(1) as f64;
    let t = if of < 2 { 0.0 } else { k as f64 / steps - 0.5 };
    (1.6 * t, crate::sound::FIT_OCTAVES / 2.0 + (steps * 5.0 / 12.0).min(2.6) * t)
}

/// The graph you are inside, and where you are in it.
pub struct DiagramMode {
    id: String,
    diagram: Diagram,
    walk: Walk,
    picture: crate::diagram::DiagramPicture,
}

impl DiagramMode {
    fn new(id: &str, diagram: Diagram, walk: Walk) -> DiagramMode {
        DiagramMode { id: id.to_string(), diagram, walk, picture: Default::default() }
    }
    fn here(&self) -> String {
        self.walk.here(&self.diagram)
    }
    fn name_here(&self) -> &str {
        &self.diagram.points[self.walk.at()].name
    }
}

impl NotebookApp {
    /// For tests: the graph of vertices and edges you are inside.
    pub fn diagram_mode(&self) -> Option<&DiagramMode> {
        self.diagram.as_ref()
    }

    /// For tests, which hear nothing: the notes played.
    pub fn notes_played(&self) -> &[crate::sound::Heard] {
        &self.engine.log
    }

    /// The graph of vertices and edges on this line: its id.
    pub(super) fn diagram_at(&self, line: usize) -> Option<String> {
        self.graph_line_at(line).filter(|id| self.typed_diagram(id).is_some())
    }

    pub(super) fn typed_diagram(&self, id: &str) -> Option<String> {
        self.nb.graphs.iter().find(|(k, _)| k == id).and_then(|(_, g)| crate::diagram::typed(g)).map(String::from)
    }

    /// Insert > Graph of vertices and edges.
    pub(super) fn open_diagram_box(&mut self) {
        let line = self.caret_line();
        self.say("Graph of vertices and edges. Type which vertices are joined, for example A-B, B-C, C-A, then Control+Enter.");
        self.dialog = Some(Dialog::DiagramBox { text: String::new(), line, changing: None, error: String::new(), first: true });
    }

    /// Ctrl+E on its line or inside it: the same box, with what was typed.
    pub(super) fn change_diagram(&mut self, id: &str) {
        if self.nb.doc.read_only {
            self.say(crate::doc::READ_ONLY);
            return;
        }
        if self.nb.graph_locks(id).has(crate::locks::Lock::Change) {
            self.say("Your teacher locked changing this graph.");
            return;
        }
        let Some(text) = self.typed_diagram(id) else { return };
        self.say("Change the graph. Control+Enter when it is done, Escape to leave it as it was.");
        self.dialog = Some(Dialog::DiagramBox { text, line: 0, changing: Some(id.to_string()), error: String::new(), first: true });
    }

    /// The box's text becomes a graph: in a new line at `line`, or in place of the graph `changing`.
    /// A changed graph is a new record, so undoing the change finds the old one still there.
    pub(super) fn put_diagram(&mut self, text: &str, line: usize, changing: Option<&str>) -> Result<(), String> {
        let d = Diagram::read(text)?;
        let typed = text.trim();
        let place = self.diagram.as_ref().map(|m| m.name_here().to_string());
        if changing.is_some_and(|id| self.typed_diagram(id).is_some_and(|t| t.trim() == typed)) {
            let here = self.diagram.as_ref().map(|m| format!(" {}", m.here())).unwrap_or_default();
            self.say(format!("Nothing was changed.{here}"));
            return Ok(());
        }
        let line = match changing {
            Some(id) => self.nb.doc.blocks.iter().position(|b| b.attr("data-graph-id") == Some(id)).ok_or("The graph's line is not in the document any more.")?,
            None => line,
        };
        let id = self.nb.new_graph_id();
        let rec = crate::diagram::record(typed, &d);
        self.begin_step();
        self.nb.graphs.push((id.clone(), rec.clone()));
        if changing.is_some() {
            for (k, v) in &mut self.nb.doc.blocks[line].attrs {
                if k == "data-graph-id" {
                    *v = id.clone();
                }
            }
            self.write_graph_line(line);
            self.nb.doc.revision += 1;
        } else {
            // (in a table: after its last row, or the graph would cut the table in two)
            let line = self.nb.doc.table_lines(line).last().copied().unwrap_or(line);
            let line = self.line_for_graph(line);
            let words = rec["summary"].as_str().unwrap_or("");
            self.fill_graph_line(line, &id, &crate::doc::line_of_graph(&rec, "Graph", words));
        }
        let made = [vec![format!("{}.", d.counts())], d.notes()].concat().join(" ");
        if self.diagram.is_some() {
            let walk = Walk::start(&d, place.as_deref());
            self.say(format!("{made} {}", walk.here(&d)));
            self.diagram = Some(DiagramMode::new(&id, d, walk));
            self.diagram_note();
        } else {
            self.say(format!("{made} {}", crate::doc::OPEN_DIAGRAM));
        }
        Ok(())
    }

    /// Enter on its line: inside it, at the first vertex.
    pub(super) fn explore_diagram(&mut self, id: &str, typed: &str) {
        match Diagram::read(typed) {
            Ok(d) => {
                let walk = Walk::start(&d, None);
                self.say(format!("{}. {}. F1 lists the keys.", d.counts(), walk.here(&d)));
                self.diagram = Some(DiagramMode::new(id, d, walk));
                self.diagram_note();
            }
            Err(e) => self.say(format!("This graph cannot be read here. {e}")),
        }
    }

    /// The sound beside the words, a setting that is off until it is chosen: the note of the vertex
    /// you are at, the two notes of an edge you choose, one after the other as it goes, and a slide
    /// from one to the other when you walk along it.
    fn diagram_note(&mut self) {
        let Some(m) = &self.diagram else { return };
        if !setting_bool(&self.settings, "vertex_notes", false) {
            return;
        }
        let place = |k| place_in_sound(k, m.diagram.points.len());
        let sound = &mut self.engine;
        sound.voice = 0;
        sound.instant = setting_bool(&self.settings, "instant_steps", false); // (no slides)
        sound.set_window([-1.0, 1.0], [0.0, crate::sound::FIT_OCTAVES]);
        let mut note = |to: usize, from: Option<usize>, later: f64| {
            let (x, y) = place(to);
            sound.delay = later;
            sound.step(x, y, 1.0, from.map(|k| [place(k).1, y]).as_ref().map(|p| &p[..]));
            sound.delay = 0.0;
        };
        match m.walk.did() {
            Did::Nothing => {}
            Did::Told => note(m.walk.at(), None, 0.0),
            Did::Chose(from, to) => {
                note(from, None, 0.0);
                note(to, None, 0.18);
            }
            Did::Walked(from, to) => note(to, Some(from), 0.0),
        }
        self.engine.instant = false;
    }

    /// Every key that is not a menu's goes to the graph. The letters are the vertices' names here,
    /// so they come as typed text; what else can be done has a key of its own or is in the menu.
    pub(super) fn take_diagram_keys(&mut self, ctx: &egui::Context) {
        enum Press {
            Step(Step),
            Do(GKey),
        }
        let mut pressed = Vec::new();
        let now = ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key { key: Key::Enter, pressed: true, modifiers, repeat, .. } if modifiers.ctrl && !modifiers.alt => {
                    if !repeat {
                        pressed.push(Press::Do(GKey::Menu));
                    }
                    false
                }
                egui::Event::Key { modifiers, .. } if modifiers.ctrl || modifiers.alt => true,
                egui::Event::Key { key, pressed: true, repeat, .. } => {
                    pressed.extend(match key {
                        Key::ArrowDown => Some(Press::Step(Step::Down)),
                        Key::ArrowUp => Some(Press::Step(Step::Up)),
                        Key::Home => Some(Press::Step(Step::Home)),
                        Key::End => Some(Press::Step(Step::End)),
                        Key::ArrowRight => Some(Press::Step(Step::Right)),
                        Key::ArrowLeft => Some(Press::Step(Step::Left)),
                        // (held down, these would run on past where you meant to stop)
                        Key::Enter if !repeat => Some(Press::Step(Step::Enter)),
                        Key::Backspace if !repeat => Some(Press::Step(Step::Back)),
                        Key::Space if !repeat => Some(Press::Step(Step::Here)),
                        Key::Tab if !repeat => Some(Press::Step(Step::Tab)),
                        Key::F1 => Some(Press::Do(GKey::Help)),
                        Key::Escape => Some(Press::Do(GKey::Escape)),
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
            });
            i.time
        });
        for p in pressed {
            match p {
                Press::Step(s) => {
                    let Some(m) = self.diagram.as_mut() else { return };
                    let words = m.walk.key(&m.diagram, s, now);
                    self.say(words);
                    self.diagram_note();
                }
                Press::Do(k) => self.diagram_command(k),
            }
        }
    }

    /// The commands that are not steps, from their keys and from the menu.
    pub(super) fn diagram_command(&mut self, k: GKey) {
        let Some(m) = self.diagram.as_mut() else { return };
        match k {
            GKey::Menu => {
                let (title, other) = match m.walk.cell() {
                    Some(_) => ("Graph menu, in the matrix".to_string(), "Back to the graph (Tab)"),
                    None => (format!("Graph menu, at {}", m.name_here()), "The matrix (Tab)"),
                };
                let items = [
                    ("Where you are (Space)", GKey::V),
                    ("Describe the graph", GKey::I),
                    (other, GKey::Tab),
                    ("Change the graph (Ctrl+E)", GKey::Draw),
                    ("All the keys (F1)", GKey::Help),
                    ("Back to the document (Escape)", GKey::Escape),
                ];
                self.say(title.clone());
                self.dialog = Some(Dialog::GraphMenu { title, items: items.map(|(w, k)| (w.to_string(), k)).to_vec(), selected: 0, first: true, parents: vec![] });
            }
            GKey::V | GKey::Tab => {
                let words = m.walk.key(&m.diagram, if k == GKey::Tab { Step::Tab } else { Step::Here }, 0.0);
                self.say(words);
                self.diagram_note();
            }
            GKey::I => {
                let words = m.diagram.summary();
                self.say(words);
            }
            GKey::Draw => {
                let id = m.id.clone();
                self.change_diagram(&id);
            }
            GKey::Help => {
                let keys = if m.walk.cell().is_some() { MATRIX_KEYS } else { KEYS };
                self.say(keys)
            }
            GKey::Escape => {
                self.diagram = None;
                self.focus_doc = true;
                // Shown, not said (as for a graph of functions): NVDA reads the graph's line.
                self.status = "Back to the document.".into();
            }
            _ => {}
        }
    }

    pub(super) fn diagram_view(&mut self, ui: &mut egui::Ui) {
        const NAME: &str = "Graph of vertices and edges";
        let Some(m) = &self.diagram else { return };
        ui.heading(NAME);
        let cell = m.walk.cell();
        ui.label(match cell {
            Some(_) => "Right and Left: the next column. Down and Up: the next row. Tab: back to the graph. F1 lists all the keys.",
            None => "Down and Up: the next vertex. Right and Left: choose an edge. Enter: walk along it. Tab: the matrix. Escape goes back. F1 lists all the keys.",
        });
        let words = m.diagram.summary();
        let size = egui::vec2(ui.available_width().min(900.0), (ui.available_height() * 0.7).max(200.0));
        let (resp, painter) = ui.allocate_painter(size, egui::Sense::click());
        let dark = ui.visuals().dark_mode;
        let inks = match cell {
            Some(cell) => crate::diagram::matrix_inks(&m.diagram, resp.rect, dark, cell),
            None => m.picture.inks(&m.diagram, resp.rect, dark, Some((m.walk.at(), m.walk.chosen(&m.diagram)))),
        };
        crate::graphpic::show(&painter, resp.rect, inks);
        // The graph keeps the focus: Tab and the arrows are its own, and do not move it on.
        if !resp.has_focus() && self.dialog.is_none() {
            resp.request_focus();
        }
        let keys = egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true };
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, keys));
        egui::ScrollArea::vertical().id_salt("graph-words").show(ui, |ui| ui.label(words));
        ui.ctx().accesskit_node_builder(resp.id, |n| {
            n.set_role(egui::accesskit::Role::Application);
            n.set_label(NAME);
        });
    }
}
