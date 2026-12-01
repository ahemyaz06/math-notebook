//! The picture reader's three networks, run by ONNX Runtime 1.31 (the same onnxruntime.dll as
//! 0.8.2.2's Python reader, loaded at run time). Models are plain files in a models folder with
//! their settings in meta.json, so retrained models drop in without changing code: the
//! checker's classes, the pixel finder's size, the number reader's alphabet and width all come
//! from meta.json. (graph_reader/engine.py)
use ort::session::Session;
use ort::value::Tensor;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

thread_local! {
    /// Set by whoever started this thread's picture (pipeline's time limit): when it is raised,
    /// the next network run or step stops with STOPPED instead of going on.
    static STOP: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

/// The error a picture stopped by its time limit ends with.
pub const STOPPED: &str = "stopped: the picture's time ran out";

/// This thread's pictures stop when `flag` is raised.
pub fn stop_when(flag: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    STOP.with(|s| *s.borrow_mut() = Some(flag));
}

/// Err(STOPPED) once this thread's stop flag is raised.
pub fn check_stop() -> Result<(), String> {
    let raised = STOP.with(|s| s.borrow().as_ref().is_some_and(|f| f.load(std::sync::atomic::Ordering::Relaxed)));
    if raised { Err(STOPPED.into()) } else { Ok(()) }
}

static RUNTIME: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();

fn runtime_candidates() -> Vec<PathBuf> {
    let mut out = vec![];
    if let Some(p) = std::env::var_os("MATH_NOTEBOOK_ONNXRUNTIME") {
        out.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("onnxruntime.dll"));
            out.push(dir.join("runtime").join("onnxruntime.dll"));
        }
    }
    #[cfg(debug_assertions)] // the developer's copy; never in a release build
    out.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../runtime/onnxruntime.dll"));
    out
}

/// Loads onnxruntime.dll once for the whole program, and its environment.
pub fn init_runtime() -> Result<&'static ort::environment::Environment, String> {
    RUNTIME
        .get_or_init(|| {
            let dll = runtime_candidates().into_iter().find(|p| p.is_file()).ok_or("The picture reader's runtime (onnxruntime.dll) is missing.")?;
            ort::init_from(&dll).map_err(|e| e.to_string())?.build().map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| e.clone())
}

/// The folder of the models: MATH_NOTEBOOK_GRAPH_MODELS, else graph_reader next to the program
/// (or in its runtime folder), else the workspace's runtime/graph_reader while developing.
pub fn models_dir() -> Option<PathBuf> {
    let mut c = vec![];
    if let Some(p) = std::env::var_os("MATH_NOTEBOOK_GRAPH_MODELS") {
        c.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            c.push(dir.join("graph_reader"));
            c.push(dir.join("runtime").join("graph_reader"));
        }
    }
    #[cfg(debug_assertions)] // the developer's copy; never in a release build
    c.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../runtime/graph_reader"));
    c.into_iter().find(|d| d.join("meta.json").is_file())
}

/// One network: float32 input named "x", float32 outputs.
pub struct Net {
    session: Mutex<Session>,
}

impl Net {
    pub fn load(path: &Path, threads: usize) -> Result<Net, String> {
        let env = init_runtime()?;
        let session = Session::builder(env)
            .map_err(|e| e.to_string())?
            .with_intra_threads(threads)
            .map_err(|e| e.to_string())?
            .commit_from_file(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Net { session: Mutex::new(session) })
    }

    /// Runs the network on `x` (shape, data); every output as (shape, data).
    pub fn run(&self, shape: &[usize], data: Vec<f32>) -> Result<Vec<(Vec<usize>, Vec<f32>)>, String> {
        let t = Tensor::from_array((shape.iter().map(|&d| d as i64).collect::<Vec<_>>(), data)).map_err(|e| e.to_string())?;
        check_stop()?;
        let mut s = self.session.lock().unwrap_or_else(|e| e.into_inner());
        check_stop()?;
        let outs = s.run(ort::inputs!["x" => t]).map_err(|e| e.to_string())?;
        let mut v = vec![];
        for (_, o) in outs.iter() {
            let (sh, d) = o.try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
            v.push((sh.iter().map(|&x| x as usize).collect(), d.to_vec()));
        }
        Ok(v)
    }
}

/// What the per-curve network keeps about one picture between questions (seven tensors, held by
/// ONNX Runtime and handed back with every question without being copied).
pub struct Prepared {
    values: Vec<ort::value::DynValue>,
}

/// The names of those seven tensors in both files.
const PREPARED: [&str; 7] = ["mem", "trunk", "e", "low", "ink", "tone", "where"];

/// The per-curve network: "here is a point on a curve; give me the
/// rest of that curve". Two files: curves_prepare.onnx runs once per picture (it holds the pixel
/// finder's own layers, so it costs about as much as four pixel-finder runs: about half a second
/// at 512 pixels), curves_ask.onnx once per question (about 50 to 90 ms).
pub struct Curves {
    prepare: Mutex<Session>,
    ask: Mutex<Session>,
}

impl Curves {
    /// None when the two files are not in the models folder: the reader then works without a
    /// second opinion, as before.
    pub fn load(dir: &Path, threads: usize) -> Result<Option<Curves>, String> {
        let (p, a) = (dir.join("curves_prepare.onnx"), dir.join("curves_ask.onnx"));
        if !p.is_file() || !a.is_file() {
            return Ok(None);
        }
        let env = init_runtime()?;
        let open = |path: &Path| -> Result<Session, String> {
            Session::builder(env).map_err(|e| e.to_string())?.with_intra_threads(threads).map_err(|e| e.to_string())?
                .commit_from_file(path).map_err(|e| format!("{}: {e}", path.display()))
        };
        Ok(Some(Curves { prepare: Mutex::new(open(&p)?), ask: Mutex::new(open(&a)?) }))
    }

    /// Once per picture: `x` is the pixel finder's own input (1, 3, size, size), `page` the middle
    /// value of each of its three colour channels.
    pub fn prepare(&self, size: usize, x: Vec<f32>, page: [f32; 3]) -> Result<Prepared, String> {
        let tx = Tensor::from_array((vec![1i64, 3, size as i64, size as i64], x)).map_err(|e| e.to_string())?;
        let tp = Tensor::from_array((vec![1i64, 3, 1, 1], page.to_vec())).map_err(|e| e.to_string())?;
        check_stop()?;
        let mut s = self.prepare.lock().unwrap_or_else(|e| e.into_inner());
        check_stop()?;
        let mut outs = s.run(ort::inputs!["x" => tx, "page" => tp]).map_err(|e| e.to_string())?;
        let mut values = Vec::with_capacity(PREPARED.len());
        for name in PREPARED {
            values.push(outs.remove(name).ok_or_else(|| format!("curves_prepare.onnx gives no \"{name}\""))?);
        }
        Ok(Prepared { values })
    }

    /// One question: the point as shares of the square's width and height. Returns the answer's
    /// grid (rows, columns), one score per spot row by row, and the four class scores.
    pub fn ask(&self, prep: &Prepared, x: f32, y: f32) -> Result<(usize, usize, Vec<f32>, [f32; 4]), String> {
        let pt = Tensor::from_array((vec![1i64, 1, 2], vec![x, y])).map_err(|e| e.to_string())?;
        let mut inputs: Vec<(std::borrow::Cow<'_, str>, ort::session::SessionInputValue<'_>)> =
            PREPARED.iter().zip(&prep.values).map(|(name, v)| ((*name).into(), v.into())).collect();
        inputs.push(("pt".into(), pt.into()));
        check_stop()?;
        let mut s = self.ask.lock().unwrap_or_else(|e| e.into_inner());
        check_stop()?;
        let outs = s.run(inputs).map_err(|e| e.to_string())?;
        let (shape, maps) = outs["maps"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        let (_, cls) = outs["cls"].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        if shape.len() != 4 || cls.len() != 4 {
            return Err("curves_ask.onnx gave an answer of an unexpected shape".into());
        }
        Ok((shape[2] as usize, shape[3] as usize, maps.to_vec(), [cls[0], cls[1], cls[2], cls[3]]))
    }
}

/// The three networks and their settings from meta.json, and the per-curve network when its
/// files are there.
pub struct Models {
    pub dir: PathBuf,
    pub meta: Value,
    pub checker: Net,
    pub pixels: Net,
    pub numbers: Net,
    pub curves: Option<Curves>,
}

impl Models {
    pub fn load(dir: &Path) -> Result<Models, String> {
        let meta: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("meta.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        // 0.8.2.2's onnxruntime sessions use 4 threads.
        Ok(Models {
            checker: Net::load(&dir.join("checker.onnx"), 4)?,
            pixels: Net::load(&dir.join("pixels.onnx"), 4)?,
            numbers: Net::load(&dir.join("numbers.onnx"), 4)?,
            // a per-curve network that cannot be loaded is no reason to lose the reader
            curves: Curves::load(dir, 4).unwrap_or_else(|e| {
                eprintln!("the per-curve network was not loaded: {e}");
                None
            }),
            dir: dir.to_path_buf(),
            meta,
        })
    }
    pub fn checker_classes(&self) -> Vec<String> {
        self.meta["checker_classes"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
    }
    pub fn pixel_size(&self) -> usize {
        self.meta["pixel_size"].as_u64().unwrap_or(512) as usize
    }
    pub fn heat_types(&self) -> Vec<String> {
        self.meta["heat_types"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
    }
    pub fn number_alphabet(&self) -> Vec<char> {
        self.meta["number_alphabet"].as_str().unwrap_or("").chars().collect()
    }
    pub fn number_width(&self) -> usize {
        self.meta["number_width"].as_u64().unwrap_or(128) as usize
    }
}
