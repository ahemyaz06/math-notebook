//! Help > Sound guide and lessons (0.8.2.2's editor.js sound guide and graph-mode.js guide()
//! and lesson()). Each sound is a short script of timed notes played by the graph's own sound
//! engine, on a graph from minus 4 to 4 across and minus 6 to 6 up.
//!
//! Version B makes only the fitted design's notes, and its points of interest have simple note
//! patterns for now (0.8.2.2's swells, taps and wind are not made yet: new sounds wait for the
//! author's ear test). So the words here say what Version B plays, and where two sounds are the
//! same here the quiz and the lessons do not ask to tell them apart.

use crate::graph::Kind;
use crate::sound::Engine;

/// One thing a script does, at its time.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    /// A step's note: x, height, the curve's heights since the last step (for the slide), voice, bass.
    Step { x: f64, y: f64, path: Option<Vec<f64>>, voice: usize, bass: bool },
    /// The slope sound's note.
    Slope { x: f64, slope: f64 },
    /// A point of interest's pattern.
    Mark { kind: Kind, x: f64 },
}

/// Timed events: (milliseconds from the start, what).
pub type Script = Vec<(u64, Ev)>;

const B: f64 = 4.0;
pub const WINDOW: ([f64; 2], [f64; 2]) = ([-4.0, 4.0], [-6.0, 6.0]);

fn note(ms: u64, x: f64, y: f64) -> (u64, Ev) {
    (ms, Ev::Step { x, y, path: None, voice: 0, bass: false })
}
/// A curve stepped from left to right, as K or Space would play it. Returns when it ends.
fn curve(out: &mut Script, f: &dyn Fn(f64) -> f64, from: f64, to: f64, n: usize, gap: u64, start: u64, voice: usize, bass: bool, marks: &[(Kind, f64)]) -> u64 {
    let mut prev: Option<(f64, f64)> = None;
    for i in 0..n {
        let x = from + (to - from) * i as f64 / (n - 1) as f64;
        let y = f(x);
        let path = prev.map(|(px, _)| (0..=12).map(|k| f(px + (x - px) * k as f64 / 12.0)).collect());
        let ms = start + i as u64 * gap;
        out.push((ms, Ev::Step { x, y, path, voice, bass }));
        for (kind, mx) in marks {
            if (mx - x).abs() < 1e-9 {
                out.push((ms, Ev::Mark { kind: *kind, x }));
            }
        }
        prev = Some((x, y));
    }
    start + n as u64 * gap
}

/// [name, what it is, what you hear], as Help > Sound guide lists them.
pub fn sounds() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        ("scale", "The scale of a graph", "The lowest note is the bottom of the graph, the highest note its top, whatever the numbers are: here minus 6, zero and 6. In graph mode N plays them for the graph you are on and says the numbers."),
        ("above", "Above zero", "A clear note. The higher the curve, the higher the note: here 1, 3 and 6."),
        ("zero", "At zero", "Zero, home: the note with a quiet ring an octave above it."),
        ("below", "Below zero", "The same scale carries on down, with a rounder, softer sound: minus 1, minus 3, minus 6."),
        ("up", "Going up", "Steps along a rising curve: each note slides up along the curve from the last step, then rests. A steep step is a long slide, a flat one none."),
        ("down", "Going down", "Steps along a falling curve, through zero and below it."),
        ("leftright", "Left and right", "Where you are along x: the left of the graph in your left ear, the right in your right ear."),
        ("bass", "The bass line", "While playing with Space, a soft low line under the notes: the same note, an octave lower."),
        ("voices", "One sound for each function", "The same rise three times: in the sound of the first function on a graph, of the second, and of the third. Tab goes to the next function and plays its note where you are."),
        ("slope", "The slope sound", "D in graph mode. After each note, a soft second note for the slope: high is rising, the middle note is flat, low is falling. Here y = x squared: the slope note climbs from low, through the middle note at the valley, to high."),
        ("peak", "A peak", "Two short notes going up, from the middle of the scale: the highest point nearby. (This version's simple sound for now.)"),
        ("valley", "A valley", "Two short notes going down, from the middle of the scale: the lowest point nearby. (This version's simple sound for now.)"),
        ("x-axis", "Crossing the x-axis", "Two short notes at the height of zero, where the curve crosses or touches zero. (This version's simple sound for now.)"),
        ("y-axis", "Crossing the y-axis", "One short note a little above the middle of the scale, where x is zero. (This version's simple sound for now.)"),
        ("corner", "A sharp corner or an inflection point", "A note below the middle, then one above it. (This version's simple sound for now: corners and inflection points sound the same here.)"),
        ("gap", "A dot, a hole, an end, or no curve", "The top note of the scale, then the bottom note: a solid or open dot, a jump, where the curve ends, or an asymptote. The words say which. (This version's simple sound for now: they all sound the same here.)"),
    ]
}

/// The mystery sounds: the ones that sound different from each other in this version.
pub const QUIZ: [&str; 8] = ["up", "down", "peak", "valley", "x-axis", "y-axis", "corner", "gap"];

/// What a sound of the guide plays.
pub fn guide(name: &str) -> Script {
    let mut out: Script = Vec::new();
    let notes = |out: &mut Script, ys: &[f64], gap: u64, xs: Option<&[f64]>, slope: bool| {
        for (i, &y) in ys.iter().enumerate() {
            let x = xs.map_or(-3.0 + 6.0 * i as f64 / (ys.len().max(2) - 1) as f64, |v| v[i]);
            let ms = i as u64 * gap;
            out.push(note(ms, x, y));
            if slope {
                out.push((ms, Ev::Slope { x, slope: 2.0 * x }));
            }
        }
    };
    match name {
        "scale" => notes(&mut out, &[-6.0, 0.0, 6.0], 600, Some(&[0.0, 0.0, 0.0]), false),
        "above" => notes(&mut out, &[1.0, 3.0, 6.0], 450, Some(&[0.0, 0.0, 0.0]), false),
        "zero" => notes(&mut out, &[0.0], 300, Some(&[0.0]), false),
        "below" => notes(&mut out, &[-1.0, -3.0, -6.0], 450, Some(&[0.0, 0.0, 0.0]), false),
        "up" => {
            curve(&mut out, &|x| (x + 3.0) / 2.0, -3.0, 3.0, 7, 300, 0, 0, false, &[]);
        }
        "down" => {
            curve(&mut out, &|x| 3.0 - (x + 3.0) / 1.5, -3.0, 3.0, 9, 300, 0, 0, false, &[]);
        }
        "leftright" => notes(&mut out, &[1.0, 1.0, 1.0], 500, Some(&[-4.0, 0.0, 4.0]), false),
        "bass" => {
            let ys = [0.0, 0.5, 1.0, 1.5, 2.0, 1.5, 1.0, 0.5, 0.0, -0.5, -1.0];
            for (i, &y) in ys.iter().enumerate() {
                let x = -3.0 + 6.0 * i as f64 / (ys.len() - 1) as f64;
                out.push((i as u64 * 300, Ev::Step { x, y, path: None, voice: 0, bass: true }));
            }
        }
        "voices" => {
            for v in 0..3 {
                curve(&mut out, &|x| x + 2.0, -2.0, 1.0, 4, 280, v as u64 * 1300, v, false, &[]);
            }
        }
        "slope" => {
            let xs = [-2.0, -1.5, -1.0, -0.5, 0.0, 0.5, 1.0, 1.5, 2.0];
            let ys: Vec<f64> = xs.iter().map(|x| x * x).collect();
            notes(&mut out, &ys, 450, Some(&xs), true);
        }
        "peak" => out.push((0, Ev::Mark { kind: Kind::Peak, x: 0.0 })),
        "valley" => out.push((0, Ev::Mark { kind: Kind::Valley, x: 0.0 })),
        "x-axis" => out.push((0, Ev::Mark { kind: Kind::Crosses, x: 1.0 })),
        "y-axis" => out.push((0, Ev::Mark { kind: Kind::YAxis, x: 0.0 })),
        "corner" => out.push((0, Ev::Mark { kind: Kind::Corner, x: 1.0 })),
        "gap" => out.push((0, Ev::Mark { kind: Kind::Hole, x: 1.0 })),
        _ => {}
    }
    out
}

/// A lesson: (name, title, what to know, the question, [(answer, its words)]).
pub type Lesson = (&'static str, &'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]);

pub const LESSONS: [Lesson; 11] = [
    ("pitch", "Higher and lower", "The higher the curve, the higher the note. The lowest note is the bottom of the graph and the highest note is its top. You will hear two notes.",
        "Was the second note higher or lower than the first?", &[("higher", "Higher"), ("lower", "Lower")]),
    ("side", "Left and right", "Where you are along x is where the sound is: the left of the graph in your left ear, the middle in both ears, the right in your right ear. Headphones make this clear. You will hear one note.",
        "Where was the note?", &[("left", "Left"), ("middle", "Middle"), ("right", "Right")]),
    ("direction", "Going up, going down", "Stepping along a curve with K, each note slides in from the last step and then rests. A slide up means the curve is rising, a slide down means it is falling, and no slide means it is flat. You will hear seven steps from left to right.",
        "Was the curve going up, going down, or flat?", &[("up", "Going up"), ("down", "Going down"), ("flat", "Flat")]),
    ("steep", "Steep and gentle", "A steep curve climbs a lot in each step, so its slides are long and its notes far apart. A gentle curve has short slides and notes close together. You will hear two rising lines, one after the other.",
        "Which line was steeper?", &[("first", "The first"), ("second", "The second")]),
    ("bend", "How a curve bends", "On a straight line every step is the same size. When the steps grow, the curve is getting steeper, bending upward, like x squared. When the steps shrink, it is flattening out, like a square root. You will hear a curve that rises all the way.",
        "Did it get steeper or flatten out?", &[("steeper", "It got steeper"), ("flatter", "It flattened out")]),
    ("sign", "Above zero, below zero, at zero", "The scale does not break at zero, so the colour of the sound says which side you are on. Above zero the note is clear. Below zero it is rounder and duller. Exactly at zero a quiet higher note rings with it. You will hear the same note three times.",
        "Where was it?", &[("above", "Above zero"), ("below", "Below zero"), ("zero", "At zero")]),
    ("turn", "Peaks and valleys", "Through a valley the notes fall and then rise, and at its lowest point two short notes go down. Over a peak they rise and then fall, and at its highest point two short notes go up. Period and comma jump to these points. You will hear a curve from left to right.",
        "Was it a peak or a valley?", &[("peak", "A peak"), ("valley", "A valley")]),
    ("dots", "Dots and gaps", "A solid dot is on the graph: its note plays, then the top and bottom notes mark it. Where the point is missing (an open dot, or no curve at all) there is no note, only the top and bottom notes. You will hear a rising line with something in its middle.",
        "What was in the middle?", &[("solid", "A solid dot"), ("gap", "A missing point")]),
    ("two", "Two functions", "Each function on a graph has its own sound. Tab goes to the next function and plays its note at the same x, so you hear at once whether it is higher or lower there. Two functions never sound together. You will hear the first function, then the second.",
        "Was the second function higher or lower there?", &[("higher", "Higher"), ("lower", "Lower")]),
    ("slope", "The slope sound", "D turns the slope sound on. After each note comes a second, softer note for the slope: the middle note means flat, a higher one rising, a lower one falling. You will hear the middle note by itself first, then one step with its slope note.",
        "Was the curve rising or falling there?", &[("rising", "Rising"), ("falling", "Falling")]),
    ("shape", "Which graph is it", "Now a whole graph, as Space plays it. Listen for where it rises and falls and how it bends.",
        "Which graph was it?", &[("lineUp", "A line going up"), ("lineDown", "A line going down"), ("valley", "A valley, like x squared"), ("peak", "A peak, like minus x squared"), ("wave", "A wave, like sine")]),
];

/// The sound for one lesson's question; variant is the right answer.
pub fn lesson(name: &str, variant: &str) -> Script {
    let mut out: Script = Vec::new();
    match name {
        "pitch" => {
            let (a, b) = if variant == "higher" { (1.0, 4.0) } else { (4.0, 1.0) };
            out.push(note(0, 0.0, a));
            out.push(note(700, 0.0, b));
        }
        "side" => out.push(note(0, match variant {
            "left" => -4.0,
            "right" => 4.0,
            _ => 0.0,
        }, 2.0)),
        "direction" => {
            let f: fn(f64) -> f64 = match variant {
                "up" => |x| x,
                "down" => |x| -x,
                _ => |_| 2.0,
            };
            curve(&mut out, &f, -3.0, 3.0, 7, 350, 0, 0, false, &[]);
        }
        "steep" => {
            let gentle = |x: f64| 0.5 * x;
            let steep = |x: f64| 1.8 * x;
            let first: &dyn Fn(f64) -> f64 = if variant == "first" { &steep } else { &gentle };
            let second: &dyn Fn(f64) -> f64 = if variant == "first" { &gentle } else { &steep };
            let end = curve(&mut out, first, -3.0, 3.0, 5, 350, 0, 0, false, &[]);
            curve(&mut out, second, -3.0, 3.0, 5, 350, end + 500, 0, false, &[]);
        }
        "bend" => {
            let f: fn(f64) -> f64 = if variant == "steeper" { |x| (x + 3.0).powi(2) / 6.0 } else { |x| 6.0 - (3.0 - x).powi(2) / 6.0 };
            curve(&mut out, &f, -3.0, 3.0, 7, 350, 0, 0, false, &[]);
        }
        "sign" => {
            let y = match variant {
                "above" => 2.5,
                "below" => -2.5,
                _ => 0.0,
            };
            for ms in [0, 600, 1200] {
                out.push(note(ms, 0.0, y));
            }
        }
        "turn" => {
            let s = if variant == "valley" { 1.0 } else { -1.0 };
            let kind = if s > 0.0 { Kind::Valley } else { Kind::Peak };
            curve(&mut out, &move |x: f64| s * (x * x / 1.5 - 3.0), -3.0, 3.0, 7, 350, 0, 0, false, &[(kind, 0.0)]);
        }
        "dots" => {
            // The line y = x + 2 from minus 1 to 1, with the dot (or the gap) in the middle, at 0.
            out.push(note(0, -1.0, 1.0));
            out.push(note(400, -0.5, 1.5));
            if variant == "solid" {
                out.push(note(800, 0.0, 2.0));
                out.push((800, Ev::Mark { kind: Kind::Dot, x: 0.0 }));
            } else {
                out.push((800, Ev::Mark { kind: Kind::Hole, x: 0.0 }));
            }
            out.push(note(1300, 0.5, 2.5));
            out.push(note(1700, 1.0, 3.0));
        }
        "two" => {
            let (a, b) = if variant == "higher" { (1.0, 4.0) } else { (4.0, 1.0) };
            out.push(note(0, 0.0, a));
            out.push((800, Ev::Step { x: 0.0, y: b, path: None, voice: 1, bass: false }));
        }
        "slope" => {
            out.push((0, Ev::Slope { x: 0.0, slope: 0.0 }));
            out.push(note(900, 0.0, 2.0));
            out.push((900, Ev::Slope { x: 0.0, slope: if variant == "rising" { 1.5 } else { -1.5 } }));
        }
        "shape" => {
            let f: fn(f64) -> f64 = match variant {
                "lineUp" => |x| 1.2 * x,
                "lineDown" => |x| -1.2 * x,
                "valley" => |x| x * x / 1.5 - 3.0,
                "peak" => |x| 3.0 - x * x / 1.5,
                _ => |x| 3.0 * (1.6 * x).sin(),
            };
            curve(&mut out, &f, -3.0, 3.0, 13, 300, 0, 0, true, &[]);
        }
        _ => {}
    }
    out.sort_by_key(|e| e.0);
    out
}

/// One event, played now.
pub fn play(ev: &Ev, engine: &mut Engine, step_seconds: f64) {
    match ev {
        Ev::Step { x, y, path, voice, bass } => {
            let (v, b, s) = (engine.voice, engine.bass, engine.step_seconds);
            engine.voice = *voice;
            engine.bass = *bass;
            engine.step_seconds = step_seconds;
            engine.step(*x, *y, B, path.as_deref());
            engine.voice = v;
            engine.bass = b;
            engine.step_seconds = s;
        }
        Ev::Slope { x, slope } => engine.slope_note(*x, *slope, B),
        Ev::Mark { kind, x } => engine.landmark(*kind, *x, B),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lessons_play_what_they_ask_about() {
        unsafe { std::env::set_var("MATH_NOTEBOOK_TEST", "1") };
        let mut e = Engine::new();
        e.set_window(WINDOW.0, WINDOW.1);
        let heard = |e: &mut Engine, s: Script| {
            e.log.clear();
            for (_, ev) in &s {
                play(ev, e, 0.35);
            }
            e.log.clone()
        };
        // higher: the second note is higher than the first
        let h = heard(&mut e, lesson("pitch", "higher"));
        assert!(h[1].to > h[0].to);
        let h = heard(&mut e, lesson("pitch", "lower"));
        assert!(h[1].to < h[0].to);
        // left is in the left ear
        let h = heard(&mut e, lesson("side", "left"));
        assert!(h[0].pan < -0.5, "{}", h[0].pan);
        // below zero sounds as below; at zero as home
        assert!(heard(&mut e, lesson("sign", "below")).iter().all(|n| n.below));
        assert!(heard(&mut e, lesson("sign", "zero")).iter().all(|n| n.home));
        // going up: each step higher than the last
        let h = heard(&mut e, lesson("direction", "up"));
        assert!(h.windows(2).all(|w| w[1].to > w[0].to));
        // the second function's note is in the second voice
        let h = heard(&mut e, lesson("two", "lower"));
        assert_eq!((h[0].voice, h[1].voice), (0, 1));
        // every lesson and guide sound plays something, every answer of every lesson
        for (name, _, _, _, answers) in LESSONS {
            for (a, _) in answers {
                assert!(!lesson(name, a).is_empty(), "{name} {a}");
            }
        }
        for (name, _, _) in sounds() {
            assert!(!guide(name).is_empty(), "{name}");
        }
    }
}
