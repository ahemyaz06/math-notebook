//! The scene: what is left of a graph once we know where things are.
//!
//! A picture reaches this point after the networks have found the axes, the curve pixels and the
//! numbers. A PDF drawing can reach it straight from its drawing instructions. From here on no rule
//! may ask where the scene came from.
//!
//! Rust notes for a first reading:
//! - `struct` is a named bundle of fields (like a Python class holding only data).
//! - `Vec<T>` is a growable list of T. `Option<T>` is "a T, or nothing" (Python's None).
//! - `#[derive(Deserialize)]` asks the serde library to write, at compile time, the code that
//!   fills the struct from JSON. No hand-written parsing.

use serde::Deserialize;

/// value = a * place + b, for each axis. `place` is in pixels along that axis from the origin.
#[derive(Debug, Clone, Deserialize)]
pub struct Scale {
    pub xa: f64,
    pub xb: f64,
    pub ya: f64,
    pub yb: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Steps {
    pub x: f64,
    pub y: f64,
}

/// One traced curve: points (c, m) in pixels from the origin, c along the x-axis and m along the
/// y-axis direction (m grows downward on the screen).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Track {
    pub pts: Vec<[f64; 2]>,
    #[serde(default)]
    pub dashed_share: f64,
    /// The function shape that lies on this line, when one was found (funcread.rs). Never in a file.
    #[serde(skip)]
    pub fit: Option<crate::func::Fit>,
    /// True once the points have been replaced by the fitted function's own heights: they are
    /// smooth, so reading them needs no averaging.
    #[serde(skip)]
    pub clean: bool,
}

/// A small thing the pixel finder marked: a dot, an arrow tip, a tick.
#[derive(Debug, Clone, Deserialize)]
pub struct Mark {
    pub kind: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub sure: f64,
    /// The same place measured along the axes from the origin: [along x, along y].
    pub st: [f64; 2],
    /// Does the mark lie on a pixel the network called text? (A letter "o" is not an open dot.)
    #[serde(default)]
    pub on_text: bool,
    /// True for a dot that is one of a chain of sample markers along a curve (markers.rs): the
    /// curve runs through its centre; it marks no axis crossing and is no bump on the line.
    #[serde(default)]
    pub marker: bool,
}

/// One axis number as the number reader gave it: the box around it in the picture
/// [left, top, right, bottom] and the value it read. (`box` is a reserved word in Rust, so the
/// field is written r#box.)
#[derive(Debug, Clone, Deserialize)]
pub struct Label {
    pub r#box: [f64; 4],
    pub value: f64,
}

/// A mark as the pixel finder gave it, before the axes are known.
#[derive(Debug, Clone, Deserialize)]
pub struct RawMark {
    pub kind: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub sure: f64,
}

/// The networks' own output for a picture, before any rule: marks and axis numbers. (The class map
/// and the picture itself are in two image files beside the scene.)
#[derive(Debug, Clone, Deserialize)]
pub struct Raw {
    pub marks: Vec<RawMark>,
    pub labels: Vec<Label>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Span {
    pub x: [f64; 2],
    pub y: [f64; 2],
}

/// Lists of points by kind. Used three times: what the truth is, what Python's reader said, and
/// what this reader says.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Points {
    #[serde(default)]
    pub zeros: Vec<[f64; 2]>,
    #[serde(default, rename = "turning points")]
    pub turning_points: Vec<[f64; 2]>,
    #[serde(default, rename = "y-crossings")]
    pub y_crossings: Vec<[f64; 2]>,
    #[serde(default)]
    pub dots: Vec<[f64; 2]>,
}

impl Points {
    /// The four lists in a fixed order, with their names.
    pub fn kinds(&self) -> [(&'static str, &Vec<[f64; 2]>); 4] {
        [
            ("zeros", &self.zeros),
            ("turning points", &self.turning_points),
            ("y-crossings", &self.y_crossings),
            ("dots", &self.dots),
        ]
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Scene {
    pub set: String,
    pub image: String,
    /// "read" or "refuse" (axes without numbers must be refused).
    pub expect: String,
    /// "estimated" when a scale was found; anything else means nothing was read.
    pub status: String,
    #[serde(default)]
    pub size: Option<[f64; 2]>,
    #[serde(default)]
    pub origin: Option<[f64; 2]>,
    #[serde(default)]
    pub x_dir: Option<[f64; 2]>,
    #[serde(default)]
    pub y_dir: Option<[f64; 2]>,
    #[serde(default)]
    pub scale: Option<Scale>,
    #[serde(default)]
    pub steps: Option<Steps>,
    /// [left, top, right, bottom] of everything drawn as axis or grid, in pixels.
    #[serde(default)]
    pub frame: Option<[f64; 4]>,
    /// Where the x-axis line is drawn across its own direction, in pixels: [from, to].
    #[serde(default)]
    pub axis_band: Option<[f64; 2]>,
    /// The height of the axis numbers' characters, in pixels.
    #[serde(default)]
    pub char_h: Option<f64>,
    /// Do the two axes cross inside the picture (rather than form a box)?
    #[serde(default)]
    pub cross: Option<bool>,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub marks: Vec<Mark>,
    #[serde(default)]
    pub axis_span: Option<Span>,
    /// What Python's reader said for this scene (for checking the port).
    #[serde(default)]
    pub python: Option<Points>,
    /// The true answer, and how far a point may be off and still count: [in x, in y].
    #[serde(default)]
    pub truth: Option<Points>,
    #[serde(default)]
    pub tol: Option<[f64; 2]>,
    #[serde(default)]
    pub dots_unknown: bool,
    /// When the answer came from a formula: each curve the formula names, as points in graph units.
    /// The picture may draw other curves too; what the reader says about those is not scored.
    #[serde(default)]
    pub truth_paths: Vec<Vec<[f64; 2]>>,
    /// Points at the very ends of the drawn curves (a curve that starts at its peak or at a zero):
    /// saying them is not wrong, and leaving them out is not a miss.
    #[serde(default)]
    pub truth_optional: Option<Points>,
    /// For a formula-made answer: does it name every curve drawn, with no jump counted as a zero?
    /// (tools/bench_clean.py). None for hand-made answers, which are complete.
    #[serde(default)]
    pub answer_ok: Option<bool>,
    #[serde(default)]
    pub raw: Option<Raw>,
    /// True once build.rs has found the axes and the scale itself (nothing taken from Python).
    #[serde(default)]
    pub built: bool,
}
