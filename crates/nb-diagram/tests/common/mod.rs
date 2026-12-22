//! Keys pressed one after the other in a graph, and what each one has to say.

use nb_diagram::Diagram;
use nb_diagram::walk::{Key, Walk};

/// Presses the keys one after the other, two seconds apart ("+x": x right after the key before it).
pub fn walk(typed: &str, first: &str, steps: &[(&str, &str)]) {
    let d = Diagram::read(typed).unwrap();
    let mut w = Walk::start(&d, None);
    let mut wrong = vec![];
    if w.here(&d) != first {
        wrong.push(format!("at the start\n  wanted {first}\n  got    {}", w.here(&d)));
    }
    let mut now = 100.0;
    for (i, (key, want)) in steps.iter().enumerate() {
        now += if key.starts_with('+') { 0.3 } else { 2.0 };
        let k = match key.trim_start_matches('+') {
            "Down" => Key::Down,
            "Up" => Key::Up,
            "Home" => Key::Home,
            "End" => Key::End,
            "Right" => Key::Right,
            "Left" => Key::Left,
            "Enter" => Key::Enter,
            "Backspace" => Key::Back,
            "Space" => Key::Here,
            "Tab" => Key::Tab,
            c => Key::Type(c.chars().next().unwrap()),
        };
        let got = w.key(&d, k, now);
        if got != *want {
            wrong.push(format!("step {}, {key}\n  wanted {want}\n  got    {got}", i + 1));
        }
    }
    assert!(wrong.is_empty(), "{typed}: {} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
