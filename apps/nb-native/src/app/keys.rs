//! Which keys the window takes before the document's own field sees them.
use super::*;

/// What a key asks of the clipboard: Ctrl+C, X and V, and the older Ctrl+Insert, Shift+Delete and
/// Shift+Insert.
fn clipboard_key(e: &egui::Event) -> Option<Cmd> {
    let egui::Event::Key { key, pressed: true, modifiers: m, .. } = e else { return None };
    match (key, m.ctrl, m.shift, m.alt) {
        (Key::C | Key::Insert, true, false, false) => Some(Cmd::Copy),
        (Key::X, true, false, false) | (Key::Delete, false, true, false) => Some(Cmd::Cut),
        (Key::V, true, false, false) | (Key::Insert, false, true, false) => Some(Cmd::Paste),
        _ => None,
    }
}

/// A box's text field knows these keys only as egui's own events.
pub(super) fn clipboard_keys_in_a_box(ctx: &egui::Context) {
    ctx.input_mut(|i| {
        for e in &mut i.events {
            *e = match clipboard_key(e) {
                Some(Cmd::Copy) => egui::Event::Copy,
                Some(Cmd::Cut) => egui::Event::Cut,
                Some(_) => egui::Event::Paste(crate::clipboard::read_text().unwrap_or_default().replace("\r\n", "\n")),
                None => continue,
            };
        }
    });
}

impl NotebookApp {
    /// Keys of the menus are taken out of the input before the edit field sees them.
    pub(super) fn take_shortcuts(&mut self, ctx: &egui::Context) -> Vec<Cmd> {
        let shortcuts = &self.shortcuts;
        let mut found = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                if let Some(cmd) = clipboard_key(e) {
                    found.push(cmd);
                    return false;
                }
                if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
                    for (s, cmd) in shortcuts {
                        if s.key == *key && s.ctrl == modifiers.ctrl && s.shift == modifiers.shift && s.alt == modifiers.alt {
                            // Select all stays the edit field's own.
                            if matches!(cmd, Cmd::SelectAll) {
                                return true;
                            }
                            found.push(*cmd);
                            return false;
                        }
                    }
                    // Ctrl+Shift+Z: redo, as well as Ctrl+Y (as in Word; the guide names both)
                    if *key == Key::Z && modifiers.ctrl && modifiers.shift && !modifiers.alt {
                        found.push(Cmd::Redo);
                        return false;
                    }
                    // Shift+Enter: copy the equation above down (as F11)
                    if *key == Key::Enter && modifiers.shift && !modifiers.ctrl && !modifiers.alt {
                        found.push(Cmd::CopyEquationDown);
                        return false;
                    }
                }
                true
            });
            // Alt+= also arrives as the text "="; Ctrl+Alt+digit as a digit
            if found.iter().any(|c| matches!(c, Cmd::InsertEquation | Cmd::InsertMatrix | Cmd::Heading1 | Cmd::Heading2 | Cmd::Heading3 | Cmd::NormalText | Cmd::NumberedList)) {
                i.events.retain(|e| !matches!(e, egui::Event::Text(_)));
            }
        });
        found
    }

    /// Enter and Down where the line asks for more than a new line:
    /// - Enter on a graph line opens graph mode (the line says "Press Enter to explore it by
    ///   sound"; a graph line is never split by Enter);
    /// - Down on a graph line that is the last line makes a new line after it (as after a table
    ///   in Word), so the caret is never stuck at a graph;
    /// - Enter on an empty list item ends the list there, as in Word;
    /// - Enter in a table makes a whole row below (a new line there was a row of one cell).
    /// Everywhere else Enter is a new line, also beside an equation (Ctrl+E edits one).
    pub(super) fn take_line_keys(&mut self, ctx: &egui::Context) -> Vec<Cmd> {
        self.take_graph_line_keys(ctx);
        let (a, b) = self.selection();
        let line = self.caret_line();
        let on_graph = self.graph_line_at(line).is_some();
        let last = line + 1 == self.nb.doc.blocks.len();
        let empty_item = self.nb.doc.blocks.get(line).and_then(|bl| bl.lists.last().map(|l| l.ordered))
            .filter(|_| self.nb.doc.line_text(line).trim().is_empty() && self.line_equations(line).is_empty());
        // (with Shift these keys select: egui's consume_key would take them too)
        let shift = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, modifiers, .. } if modifiers.shift)));
        let take = |key: Key| !shift && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        if self.nb.doc.blocks.get(line).is_some_and(|b| b.row.is_some()) && take(Key::Enter) {
            return vec![Cmd::TableAddRow];
        }
        if a != b {
            return vec![];
        }
        if on_graph && take(Key::Enter) {
            return vec![Cmd::ExploreGraph];
        }
        if on_graph && last && !self.nb.doc.read_only && take(Key::ArrowDown) {
            self.begin_step();
            let (_, end) = self.nb.doc.line_range(line);
            if self.nb.doc.insert(end, "
") == 1 {
                self.set_cursor = Some((end + 1, end + 1));
                self.say("New line after the graph.");
            }
            return vec![];
        }
        if let Some(ordered) = empty_item
            && !self.nb.doc.read_only
            && take(Key::Enter)
        {
            self.begin_step();
            self.nb.doc.toggle_list(line, ordered);
            self.say("List ended.");
        }
        vec![]
    }

    /// A graph's line is one line to the arrow keys, as it is to NVDA, however many lines it takes
    /// on the screen: Up and Down go past it whole, Home and End to its two ends. With Shift they
    /// select. (Down on a graph that ends the document makes a line after it: take_line_keys.)
    fn take_graph_line_keys(&mut self, ctx: &egui::Context) {
        let Some(galley) = self.doc_galley.clone() else { return };
        let (caret, anchor) = self.cursor;
        let doc = &self.nb.doc;
        let line = self.caret_line();
        let last = line + 1 >= doc.blocks.len();
        let (start, end) = doc.line_range(line);
        let on_graph = self.graph_line_at(line).is_some();
        let under_graph = line > 0 && self.graph_line_at(line - 1).is_some();
        if !on_graph && !under_graph {
            return;
        }
        let row = |at: usize| galley.layout_from_cursor(CCursor::new(at)).row;
        let first_row = row(caret) == row(start);
        let target = |key: Key, shift: bool| match key {
            Key::ArrowDown if on_graph && !last => Some(end + 1),
            Key::ArrowDown if on_graph && shift => Some(end),
            Key::ArrowUp if line > 0 && (on_graph || first_row) => {
                let (s, e) = doc.line_range(line - 1);
                // into a graph: its start; into ordinary text: the start of its last line there
                let on_last = if under_graph { s } else { (s..=e).find(|&k| row(k) == row(e)).unwrap_or(s) };
                Some(on_last)
            }
            Key::ArrowUp if on_graph => Some(start),
            Key::Home if on_graph => Some(start),
            Key::End if on_graph => Some(end),
            _ => None,
        };
        let mut found = None;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } if found.is_none() && !modifiers.ctrl && !modifiers.alt && !modifiers.command => {
                    found = target(*key, modifiers.shift).map(|to| (to, if modifiers.shift { anchor } else { to }));
                    found.is_none()
                }
                _ => true,
            });
        });
        if found.is_some() {
            self.set_cursor = found;
        }
    }

    pub(super) fn take_graph_keys(&mut self, ctx: &egui::Context) -> Vec<(GKey, bool)> {
        let mut keys = Vec::new();
        let editing = self.graph.as_ref().is_some_and(|g| g.editing());
        ctx.input_mut(|i| {
            for e in &i.events {
                if let egui::Event::Key { key, pressed: true, modifiers, repeat, .. } = e {
                    if *key == Key::Enter && modifiers.ctrl && !modifiers.alt {
                        keys.push((GKey::Menu, false));
                        continue;
                    }
                    // Ctrl+D draws; while drawing, Ctrl+Z and Ctrl+Y undo and redo the drawing
                    if modifiers.ctrl && !modifiers.alt {
                        match key {
                            Key::D if !repeat && !modifiers.shift => keys.push((GKey::Draw, false)),
                            Key::Z if editing => keys.push((if modifiers.shift { GKey::Redo } else { GKey::Undo }, *repeat)),
                            Key::Y if editing => keys.push((GKey::Redo, *repeat)),
                            _ => {}
                        }
                    }
                    if modifiers.ctrl || modifiers.alt {
                        continue;
                    }
                    let s = modifiers.shift;
                    let k = match key {
                        Key::J => Some(GKey::J),
                        Key::K => Some(GKey::K),
                        Key::ArrowLeft => Some(GKey::Left),
                        Key::ArrowRight => Some(GKey::Right),
                        Key::ArrowUp => Some(GKey::Up),
                        Key::ArrowDown => Some(GKey::Down),
                        Key::Space if !repeat => Some(GKey::Space),
                        Key::Tab => Some(if s { GKey::ShiftTab } else { GKey::Tab }),
                        Key::Period => Some(GKey::Period),
                        Key::Comma => Some(GKey::Comma),
                        Key::V => Some(GKey::V),
                        Key::Enter if !repeat => Some(GKey::Enter),
                        Key::I => Some(GKey::I),
                        Key::S => Some(GKey::S),
                        Key::L => Some(GKey::L),
                        Key::B => Some(GKey::B),
                        Key::D if !repeat => Some(GKey::D),
                        Key::N => Some(GKey::N),
                        Key::F => Some(if s { GKey::ShiftF } else { GKey::F }),
                        Key::W => Some(if s { GKey::ShiftW } else { GKey::W }),
                        Key::C => Some(GKey::C),
                        Key::Q => Some(GKey::Question),
                        Key::Home => Some(GKey::Home),
                        Key::End => Some(GKey::End),
                        Key::H | Key::Questionmark | Key::F1 => Some(GKey::Help),
                        Key::Escape => Some(GKey::Escape),
                        Key::T if !repeat => Some(if s { GKey::Normal } else { GKey::Tangent }),
                        Key::E if !repeat => Some(GKey::WriteLine),
                        Key::Backspace if !repeat => Some(GKey::Back),
                        Key::Delete if !repeat => Some(GKey::Delete),
                        Key::Minus if !repeat => Some(GKey::Minus),
                        Key::M => Some(GKey::M),
                        Key::R if !repeat => Some(GKey::R),
                        Key::O if !repeat => Some(GKey::O),
                        Key::G if !repeat => Some(GKey::G),
                        Key::Quote if !repeat => Some(GKey::Quote),
                        _ => None,
                    };
                    if let Some(k) = k {
                        keys.push((k, *repeat));
                    }
                }
            }
            i.events.retain(|e| match e {
                egui::Event::Key { key: Key::Enter, modifiers, .. } if modifiers.ctrl => false,
                egui::Event::Key { key: Key::D, modifiers, .. } if modifiers.ctrl && !modifiers.alt && !modifiers.shift => false,
                egui::Event::Key { key: Key::Z | Key::Y, modifiers, .. } if editing && modifiers.ctrl && !modifiers.alt => false,
                egui::Event::Key { modifiers, .. } => modifiers.ctrl || modifiers.alt,
                egui::Event::Text(_) => false,
                _ => true,
            });
        });
        keys
    }
}
