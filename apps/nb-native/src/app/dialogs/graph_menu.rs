//! The graph menu (Ctrl+Enter) and its submenus.
use super::*;

impl NotebookApp {
    pub(super) fn graph_menu_box(&mut self, d: &mut Dialog, turn: &mut Turn) {
        let Dialog::GraphMenu { title, items, selected, first, parents } = d else { return };
        let ctx = turn.ctx;
        // As Windows menus: Right, Enter or Space opens a submenu, Left or Escape goes back
        // to the menu it is in, Enter or Space does a command. Up and Down go round;
        // Home, End and an item's first letter go to it.
        let mut chosen = None;
        // What the teacher locked on THIS graph (graph mode holds only its own graph's
        // locks): such an item stays in the menu, so the arrows still reach it, but it is
        // unavailable (greyed, "unavailable" for NVDA) and Enter or Space does nothing.
        let locked: Vec<bool> = items.iter().map(|(_, k)| self.graph.as_ref().is_some_and(|g| g.locked(*k).is_some())).collect();
        egui::Modal::new(egui::Id::unique("graph-menu")).show(ctx, |ui| {
            ui.heading(title.as_str());
            egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                for (k, (label, key)) in items.iter().enumerate() {
                    let sub = key.opens_menu();
                    let shown = if sub { format!("{label}  \u{25B6}") } else { label.clone() };
                    let text = if locked[k] { egui::RichText::new(shown).color(ui.visuals().weak_text_color()) } else { egui::RichText::new(shown) };
                    let r = ui.selectable_label(k == *selected, text);
                    choice_item(ui, &r, true, k, items.len());
                    if locked[k] {
                        ui.ctx().accesskit_node_builder(r.id, |n| n.set_disabled());
                    }
                    if sub {
                        // (in the name: NVDA then says it whatever its settings)
                        ui.ctx().accesskit_node_builder(r.id, |n| {
                            n.set_label(format!("{label}, submenu"));
                            n.set_has_popup(egui::accesskit::HasPopup::Menu);
                        });
                    }
                    if *first && k == *selected {
                        r.request_focus();
                        r.scroll_to_me(None);
                        *first = false;
                    }
                    // (egui makes Enter and Space on the focused item a click)
                    if r.clicked() && !locked[k] {
                        chosen = Some(*key);
                    }
                }
            });
            ui.add_space(4.0);
            let submenus = items.iter().any(|(_, k)| k.opens_menu());
            ui.label(if parents.is_empty() && !submenus { "Escape closes the menu." } else if parents.is_empty() { "Right arrow opens a submenu (\u{25B6}). Escape closes the menu." } else { "Left arrow or Escape goes back to the menu before." });
        });
        let n = items.len();
        let (up, down, left, right, home, end, letter) = ctx.input(|i| {
            let letter = i.events.iter().find_map(|e| match e {
                egui::Event::Text(t) => t.chars().next().filter(|c| c.is_alphanumeric()),
                _ => None,
            });
            (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight), i.key_pressed(Key::Home), i.key_pressed(Key::End), letter)
        });
        let to = if up {
            Some((*selected + n - 1) % n)
        } else if down {
            Some((*selected + 1) % n)
        } else if home {
            Some(0)
        } else if end {
            Some(n - 1)
        } else {
            letter.and_then(|c| (1..=n).map(|d| (*selected + d) % n).find(|&k| items[k].0.to_lowercase().starts_with(&c.to_lowercase().to_string())))
        };
        if let Some(k) = to {
            *selected = k;
            *first = true;
        }
        if right {
            match items[*selected].1 {
                k if k.opens_menu() && !locked[*selected] => chosen = Some(k),
                _ => *first = true, // (egui moves the focus with the arrows: it stays here)
            }
        }
        if left && parents.is_empty() {
            *first = true;
        }
        if (left || turn.escape) && let Some((t, its, at)) = parents.pop() {
            (*title, *items, *selected, *first) = (t, its, at, true);
            turn.escape = false; // (used: the menu before is shown, and stays)
            return;
        }
        if let Some(k) = chosen {
            let mut above = std::mem::take(parents);
            above.push((title.clone(), items.clone(), items.iter().position(|i| i.1 == k).unwrap_or(*selected)));
            self.dialog = None;
            self.graph_key(k);
            if k.opens_menu()
                && let Some(Dialog::GraphMenu { parents, .. }) = &mut self.dialog
            {
                *parents = above;
            }
            if self.dialog.is_some() {
                turn.settled = true; // the command opened a box of its own (the secant's other x)
                return;
            }
            turn.keep = false;
        }
    }
}
