//! graph-scene: one reader for graphs. A scene (axes, scale, curves as points, marks) goes in,
//! values (zeros, turning points, y-crossings) come out. See scene.rs for the data, read.rs for the
//! reading, score.rs for how a reading is compared with the true answer.

pub mod axes;
pub mod build;
pub mod ceiling;
pub mod func;
pub mod funcread;
pub mod markers;
pub mod read;
pub mod scale;
pub mod scene;
pub mod seed;
pub mod score;
pub mod trace;
