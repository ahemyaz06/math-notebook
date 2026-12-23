//! Math Notebook's maths, with no window, sound or files:
//! - `equation`: equations as people type them (x^2 + 1) to LaTeX and back, and their intervals;
//! - `graph`: functions from equations, their values, their points of interest and their description;
//! - `draw`: graphs drawn as shapes, `sampled`: graphs known only as points, `walk`: going along one;
//! - `grid`: a matrix written cell by cell;
//! - `linecheck`: whether a line of working follows from the line above it (F9);
//! - `signs`: the words and signs of discrete maths (p and q, A union B) and their LaTeX.
pub mod draw;
pub mod equation;
pub mod graph;
pub mod grid;
pub mod linecheck;
pub mod sampled;
pub mod signs;
pub mod walk;

/// A pattern, compiled the first time it is asked for and kept for the rest of the run. Building
/// a pattern takes far longer than using it, and many are used for every equation on every frame
/// (that made each key press take 230 to 400 ms in a PDF with many equations). Patterns made from
/// names (a document's macros) are kept too; there are only ever a few of them.
pub fn re(pattern: &str) -> &'static regex::Regex {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static MADE: Mutex<Option<HashMap<String, &'static regex::Regex>>> = Mutex::new(None);
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let made = made.get_or_insert_with(HashMap::new);
    if let Some(r) = made.get(pattern) {
        return r;
    }
    let r: &'static regex::Regex = Box::leak(Box::new(regex::Regex::new(pattern).unwrap_or_else(|e| panic!("pattern {pattern:?}: {e}"))));
    made.insert(pattern.to_string(), r);
    r
}
