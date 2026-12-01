//! The bench: read every scene in a folder and score the readings.
//!
//!     cargo run --release -- <folder of scenes> [--end never] [--parity]
//!
//! --parity   compare this reader's points with what Python's reader said, scene by scene
//! --end X    how to treat a curve's end near an axis: python (default) or never

use std::collections::HashMap;
use std::time::Instant;
use std::{env, fs};

use graph_scene::build::build;
use graph_scene::read::{EndRule, Options, read};
use graph_scene::scale::ScaleOptions;
use graph_scene::scene::{Points, Scene};
use graph_scene::score::{Outcome, judge, match_points, merge};
use graph_scene::trace::{Pixels, TraceOptions, trace};

/// Read a PNG file into plain bytes (grey: one byte per pixel; colour: three).
fn load_png(path: &std::path::Path) -> Option<(usize, usize, Vec<u8>)> {
    let decoder = png::Decoder::new(fs::File::open(path).ok()?);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some((info.width as usize, info.height as usize, buf))
}

fn same(a: &Points, b: &Points) -> bool {
    let tol = [0.011, 0.011]; // the two readers round to two decimals
    a.kinds().iter().zip(b.kinds().iter()).all(|((_, x), (_, y))| {
        let (x, y) = (merge(x, tol), merge(y, tol));
        x.len() == y.len()
            && x.iter().all(|p| y.iter().any(|q| (p[0] - q[0]).abs() <= tol[0] && (p[1] - q[1]).abs() <= tol[1]))
    })
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let dir = args.get(1).expect("give the folder of scenes");
    let parity = args.iter().any(|a| a == "--parity");
    // --kept starts from the settings that earned their place; without it, from the Python reader's
    let mut opt = if args.iter().any(|a| a == "--kept") { Options::kept() } else { Options::default() };
    if let Some(i) = args.iter().position(|a| a == "--end") {
        opt.end_rule = match args[i + 1].as_str() {
            "never" => EndRule::Never,
            "python" => EndRule::Python,
            // --end reach:3  means: carried straight on, the end reaches the axis within 3 touch distances
            other => EndRule::Reach(other.strip_prefix("reach:").and_then(|v| v.parse().ok()).expect("--end python | never | reach:N")),
        };
    }
    // one number per option: --y-gap 0.5  --y-gap-px 3  --smooth 11  --prom 5  --min-width 6
    let num = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].parse::<f64>().expect("a number"));
    if let Some(v) = num("--y-gap") {
        opt.y_gap = v;
    }
    opt.y_gap_px = num("--y-gap-px");
    if let Some(v) = num("--smooth") {
        opt.smooth = v as usize;
    }
    if let Some(v) = num("--prom") {
        opt.prom = v;
    }
    if let Some(v) = num("--min-width") {
        opt.min_width = v;
    }
    if let Some(v) = num("--raw-height") {
        opt.raw_height = v as usize;
    }
    if let Some(v) = num("--fit") {
        opt.fit = v;
    }
    if let Some(v) = num("--origin-aim") {
        opt.origin_aim = v;
    }
    if let Some(v) = num("--fit-robust") {
        opt.fit_robust = v as usize;
    }
    if let Some(v) = num("--crossing") {
        opt.crossing = v;
    }
    if let Some(v) = num("--fn-prom") {
        opt.fn_prom = v;
    }
    if let Some(v) = num("--fn-end") {
        opt.fn_end = v;
    }
    if let Some(v) = num("--fn-edge") {
        opt.fn_edge = v;
    }
    let mut files: Vec<_> = fs::read_dir(dir).expect("cannot open the folder").map(|e| e.unwrap().path()).collect();
    files.sort();
    // files whose name starts with "_" are notes other tools left in the folder (_redraw.json), not scenes
    let json: Vec<_> = files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('_')))
        .collect();
    let mut scenes: Vec<Scene> = json
        .iter()
        .map(|p| serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
        .collect();
    // --trace: do not take the curve tracks Python made; trace them here from the class map and the picture
    let mut topt = TraceOptions::default();
    if let Some(i) = args.iter().position(|a| a == "--skip") {
        topt.skip = args[i + 1].split(',').map(String::from).collect();
    }
    if let Some(v) = num("--slope-back") {
        topt.slope_back = v as usize;
    }
    if let Some(v) = num("--blob") {
        topt.blob = v;
    }
    if let Some(v) = num("--max-colour") {
        topt.max_colour = v;
    }
    topt.contest = args.iter().any(|a| a == "--contest");
    if let Some(v) = num("--turn-min-gap") {
        topt.turn_min_gap = v;
    }
    topt.turn_steep = args.iter().any(|a| a == "--turn-steep");
    if let Some(v) = num("--join-min-gap") {
        topt.join_min_gap = v;
    }
    if let Some(v) = num("--touch-colour") {
        topt.touch_colour = v;
    }
    if let Some(v) = num("--contest-len") {
        topt.contest_len = v as usize;
    }
    if let Some(v) = num("--contest-turn") {
        topt.contest_turn = v;
    }
    // --axes: take NOTHING from Python: find the axes and the scale here from the networks' output
    // (the class map, the marks, the axis numbers), then trace the curves here too.
    //   --skip-scale mend,two_ticks,multiples,numbers_origin   switches scale rules off
    let from_raw = args.iter().any(|a| a == "--axes");
    let mut sopt = ScaleOptions::default();
    if let Some(i) = args.iter().position(|a| a == "--skip-scale") {
        sopt.skip = args[i + 1].split(',').map(String::from).collect();
    }
    // --markers: a chain of evenly spaced dots along a curve is its sample markers (markers.rs)
    let markers_on = args.iter().any(|a| a == "--markers");
    let mut marker_chains = 0usize;
    if from_raw {
        let started = Instant::now();
        let (mut n, mut same_status, mut same_axes, mut same_scale, mut same_rest, mut same_curves) = (0, 0, 0, 0, 0, 0);
        let (mut both, mut shown) = (0, if args.iter().any(|a| a == "--short") { 99 } else { 0 });
        let close = |a: f64, b: f64, tol: f64| (a - b).abs() <= tol * (1.0 + a.abs().max(b.abs()));
        for (path, scene) in json.iter().zip(scenes.iter_mut()) {
            if scene.raw.is_none() {
                continue;
            }
            // --only NAME: just the pictures whose file name contains NAME
            if let Some(i) = args.iter().position(|a| a == "--only") {
                if !scene.image.contains(args[i + 1].as_str()) {
                    scene.status = "skipped".into();
                    continue;
                }
            }
            let stem = path.with_extension("");
            let seg = load_png(&stem.with_extension("raw.png"));
            let rgb = load_png(&stem.with_extension("rgb.png"));
            let (Some((w, h, seg)), Some((_, _, rgb))) = (seg, rgb) else { continue };
            let mut px = Pixels { w, h, seg, rgb };
            let py = scene.clone();
            build(scene, &mut px, &sopt);
            if scene.status == "estimated" {
                scene.tracks = trace(scene, &px, &topt).unwrap_or_default();
                if markers_on {
                    marker_chains += graph_scene::markers::chains(scene, &graph_scene::markers::MarkerOptions::default());
                }
                if scene.tracks.len() > 20 {
                    scene.status = "not_a_graph".into();
                }
            }
            n += 1;
            same_status += (scene.status == py.status) as usize;
            if scene.status != py.status && shown < 12 {
                shown += 1;
                println!("status differs: {}/{}  rust {}  python {}", scene.set, scene.image, scene.status, py.status);
            }
            if scene.status == "estimated" && py.status == "estimated" {
                both += 1;
                let (a, b) = (scene.origin.unwrap(), py.origin.unwrap());
                let ok_axes = close(a[0], b[0], 1e-6) && close(a[1], b[1], 1e-6) && scene.cross == py.cross;
                let (s, t) = (scene.scale.as_ref().unwrap(), py.scale.as_ref().unwrap());
                let ok_scale = close(s.xa, t.xa, 1e-6) && close(s.xb, t.xb, 1e-6) && close(s.ya, t.ya, 1e-6) && close(s.yb, t.yb, 1e-6);
                let (s, t) = (scene.steps.as_ref().unwrap(), py.steps.as_ref().unwrap());
                let (f, g) = (scene.frame.unwrap(), py.frame.unwrap());
                let (p, q) = (scene.axis_band.unwrap(), py.axis_band.unwrap());
                let (u, v) = (scene.axis_span.as_ref().unwrap(), py.axis_span.as_ref().unwrap());
                let ok_rest = close(s.x, t.x, 1e-6) && close(s.y, t.y, 1e-6) && f == g && p == q
                    && close(scene.char_h.unwrap(), py.char_h.unwrap(), 1e-9)
                    && close(u.x[0], v.x[0], 1e-6) && close(u.x[1], v.x[1], 1e-6) && close(u.y[0], v.y[0], 1e-6) && close(u.y[1], v.y[1], 1e-6);
                same_axes += ok_axes as usize;
                same_scale += ok_scale as usize;
                same_rest += ok_rest as usize;
                same_curves += (scene.tracks.len() == py.tracks.len()) as usize;
                if !(ok_axes && ok_scale && ok_rest) && shown < 12 {
                    shown += 1;
                    println!(
                        "differs: {}/{}  axes {ok_axes} scale {ok_scale} rest {ok_rest}\n   rust   {:?} {:?} {:?} {:?} {:?}\n   python {:?} {:?} {:?} {:?} {:?}",
                        scene.set, scene.image, scene.origin, scene.scale, scene.steps, scene.axis_band, scene.axis_span,
                        py.origin, py.scale, py.steps, py.axis_band, py.axis_span
                    );
                }
            }
        }
        if !args.iter().any(|a| a == "--short") {
            println!(
                "{n} pictures read from the networks' output in {:.0} ms (files included)",
                started.elapsed().as_secs_f64() * 1000.0
            );
            println!(
                "   same outcome as Python (read / no scale / no axes / too many lines): {same_status} of {n}\n   of the {both} both read: same axes {same_axes}, same scale {same_scale}, same steps, frame and span {same_rest}, same number of curves {same_curves}"
            );
        }
    } else if args.iter().any(|a| a == "--trace") {
        let started = Instant::now();
        let (mut traced, mut same_count) = (0, 0);
        for (path, scene) in json.iter().zip(scenes.iter_mut()) {
            if scene.status != "estimated" {
                continue;
            }
            let stem = path.with_extension("");
            let seg = load_png(&stem.with_extension("seg.png"));
            let rgb = load_png(&stem.with_extension("rgb.png"));
            let (Some((w, h, seg)), Some((_, _, rgb))) = (seg, rgb) else { continue };
            let px = Pixels { w, h, seg, rgb };
            if let Some(tracks) = trace(scene, &px, &topt) {
                traced += 1;
                same_count += (tracks.len() == scene.tracks.len()) as usize;
                scene.tracks = tracks;
                if markers_on {
                    marker_chains += graph_scene::markers::chains(scene, &graph_scene::markers::MarkerOptions::default());
                }
            }
        }
        if !args.iter().any(|a| a == "--short") {
            println!(
                "traced {traced} pictures from pixels in {:.0} ms (files included); same number of curves as Python in {same_count}",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    if markers_on && !from_raw && !args.iter().any(|a| a == "--trace") {
        // the scenes' own lines are read as they are (lines from another tool): the marker rule
        // is applied to those
        for scene in scenes.iter_mut() {
            if scene.status == "estimated" {
                marker_chains += graph_scene::markers::chains(scene, &graph_scene::markers::MarkerOptions::default());
            }
        }
    }
    if markers_on && !args.iter().any(|a| a == "--short") {
        println!("marker chains: {marker_chains}");
    }
    // --sets a,b  reads only those sets (to choose a setting on some and check it on others)
    let only: Option<Vec<String>> =
        args.iter().position(|a| a == "--sets").map(|i| args[i + 1].split(',').map(String::from).collect());
    //   --fn-bar RMS,P95,WORST  how close a function shape must lie to a line, in pixels
    let fn_bar = args
        .iter()
        .position(|a| a == "--fn-bar")
        .map(|i| args[i + 1].split(',').map(|v| v.parse::<f64>().expect("a number")).collect::<Vec<_>>())
        .map(|v| graph_scene::func::Bar { rms: v[0], p95: v[1], worst: v[2] });
    // --fn-ceiling: can the function-shape library express the true curves at all? (func.rs, ceiling.rs)
    //   --fn-show N  examples of misses
    if args.iter().any(|a| a == "--fn-ceiling") {
        let bar = fn_bar.unwrap_or(graph_scene::func::Bar { rms: 0.25, p95: 0.5, worst: 1.0 });
        let started = Instant::now();
        graph_scene::ceiling::run(&scenes, &only, bar, num("--fn-show").unwrap_or(30.0) as usize);
        println!("took {:.1} s", started.elapsed().as_secs_f64());
        return;
    }
    // --fn: function first (funcread.rs). Each traced line gets the simplest function shape that
    // lies on it; its heights are then the function's. Lines no shape fits stay as traced.
    //   --fn-merge GAP     also join two pieces one function fits, across a gap of up to GAP pixels
    //   --fn-freedom N     try only shapes with at most N free numbers
    //   --fn-keep          fit (and merge) but leave the heights as traced
    //   --threads N        how many scenes are worked on at once (default 8)
    if args.iter().any(|a| a == "--fn") {
        let mut fo = graph_scene::funcread::FnOptions::default();
        if let Some(b) = fn_bar {
            fo.bar = b;
        }
        if let Some(v) = num("--fn-merge") {
            fo.merge_gap = v;
        }
        if let Some(v) = num("--fn-freedom") {
            fo.max_freedom = v as usize;
        }
        fo.clean = !args.iter().any(|a| a == "--fn-keep");
        //   --fn-others D      a line no shape fits: points within D pixels of another line's function are that line's ink
        //   --fn-trim N        a line no shape fits: try again without N points at each end
        if let Some(v) = num("--fn-others") {
            fo.others = v;
        }
        if let Some(v) = num("--fn-trim") {
            fo.trim = v as usize;
        }
        let started = Instant::now();
        let threads = num("--threads").unwrap_or(8.0).max(1.0) as usize;
        let chunk = scenes.len().div_ceil(threads).max(1);
        let only_ref = &only;
        // Scenes are independent, so they are split into equal shares and each share is worked on
        // by its own thread. `scope` waits for every thread before going on.
        let parts: Vec<graph_scene::funcread::FnStats> = std::thread::scope(|s| {
            let handles: Vec<_> = scenes
                .chunks_mut(chunk)
                .map(|part| {
                    s.spawn(move || {
                        let mut st = graph_scene::funcread::FnStats::default();
                        for scene in part {
                            if only_ref.as_ref().is_some_and(|sets| !sets.contains(&scene.set)) {
                                continue;
                            }
                            st.add(&graph_scene::funcread::shape_tracks(scene, &fo));
                        }
                        st
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut st = graph_scene::funcread::FnStats::default();
        for p in &parts {
            st.add(p);
        }
        if !args.iter().any(|a| a == "--short") {
            let mut rows: Vec<_> = st.by_shape.iter().collect();
            rows.sort_by(|a, b| b.1.cmp(a.1));
            println!(
                "function shapes: {} lines, {} long enough to judge, {} merged away, {} carry a function, in {:.1} s\n   {}",
                st.lines, st.judged, st.merged, st.fitted, started.elapsed().as_secs_f64(),
                rows.iter().map(|(s, n)| format!("{s} {n}")).collect::<Vec<_>>().join(", ")
            );
        }
    }

    // --pieces DIR: write, for every scene that was read, the lines a function was found for, as
    // points in the picture's own pixels (DIR/<scene>.pieces.json). These are the lines the reader
    // is surest of. They can serve as curve labels.
    if let Some(i) = args.iter().position(|a| a == "--pieces") {
        let dir = std::path::PathBuf::from(&args[i + 1]);
        fs::create_dir_all(&dir).expect("cannot make the folder for the pieces");
        let (mut files, mut pieces_out) = (0usize, 0usize);
        for (path, scene) in json.iter().zip(scenes.iter()) {
            if scene.status != "estimated" || only.as_ref().is_some_and(|sets| !sets.contains(&scene.set)) {
                continue;
            }
            let (Some(o), Some(xd), Some(yd)) = (scene.origin, scene.x_dir, scene.y_dir) else { continue };
            let mut list = Vec::new();
            for t in &scene.tracks {
                let Some(fit) = &t.fit else { continue };
                if t.pts.len() < 8 {
                    continue;
                }
                let pts: Vec<[f64; 2]> = t
                    .pts
                    .iter()
                    .map(|p| [((o[0] + p[0] * xd[0] + p[1] * yd[0]) * 100.0).round() / 100.0, ((o[1] + p[0] * xd[1] + p[1] * yd[1]) * 100.0).round() / 100.0])
                    .collect();
                list.push(serde_json::json!({
                    "class": if t.dashed_share > 0.5 { 2 } else { 1 },
                    "shape": format!("{:?}", fit.shape),
                    "rms": (fit.rms * 100.0).round() / 100.0,
                    "pts": pts,
                }));
            }
            pieces_out += list.len();
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            let doc = serde_json::json!({
                "image": scene.image,
                "size": scene.size,
                "frame": scene.frame,
                "lines": scene.tracks.len(),
                "with_function": list.len(),
                "pieces": list,
            });
            fs::write(dir.join(format!("{stem}.pieces.json")), doc.to_string()).expect("cannot write a pieces file");
            files += 1;
        }
        println!("pieces: {pieces_out} lines with a function in {files} scenes -> {}", dir.display());
        return;
    }

    // --said-out FILE / --second FILE [--second-mode both|either]: see the scoring loop below
    let mut said_out: Option<Vec<String>> = args.iter().any(|a| a == "--said-out").then(Vec::new);
    let second_mode = args.iter().position(|a| a == "--second-mode").map(|i| args[i + 1].clone()).unwrap_or_else(|| "both".into());
    let mut second: HashMap<String, Option<Points>> = HashMap::new();
    if let Some(i) = args.iter().position(|a| a == "--second") {
        for line in fs::read_to_string(&args[i + 1]).expect("cannot read the --second file").lines() {
            let v: serde_json::Value = serde_json::from_str(line).expect("a line of the --second file");
            let key = v["key"].as_str().unwrap_or("").to_string();
            let pts = if v["read"].as_bool() == Some(true) { serde_json::from_value::<Points>(v.clone()).ok() } else { None };
            second.insert(key, pts);
        }
    }
    let started = Instant::now();
    let mut count: HashMap<Outcome, usize> = HashMap::new();
    let (mut graphs, mut found, mut of, mut extra, mut invented, mut refused_ok) = (0, 0, 0, 0, 0, 0);
    let (mut differ, mut compared) = (0, 0);
    let mut by_kind: [[usize; 3]; 4] = [[0; 3]; 4]; // per kind: found, missed, wrong extra
    // --cover: how well do the traced curves cover the curves the formulas name?
    let cover_on = args.iter().any(|a| a == "--cover");
    // --causes: sort every wrong and every missed point by what is around it
    let causes_on = args.iter().any(|a| a == "--causes");
    let mut cause_points: HashMap<String, usize> = HashMap::new();
    let mut cause_pics: HashMap<String, usize> = HashMap::new();
    let mut cause_wrong_pics: HashMap<String, usize> = HashMap::new();
    let mut cause_examples: HashMap<String, Vec<String>> = HashMap::new();
    let (mut paths_full, mut paths_part, mut paths_none, mut hop_tracks, mut all_tracks, mut pics_clean, mut pics_paths) = (0, 0, 0, 0, 0, 0, 0);
    for scene in &scenes {
        if only.as_ref().is_some_and(|sets| !sets.contains(&scene.set)) {
            continue;
        }
        // a formula-made answer that does not cover the whole picture cannot score a reading
        if !scene.truth_paths.is_empty() && scene.answer_ok != Some(true) && scene.status == "estimated" {
            continue;
        }
        let mut said = read(scene, opt);
        if let Some(out) = said_out.as_mut() {
            // --said-out FILE: what was said for every picture, one line each (for --second)
            let line = match &said {
                Some(p) => serde_json::json!({"key": format!("{}/{}", scene.set, scene.image), "read": true,
                    "zeros": p.zeros, "turning points": p.turning_points, "y-crossings": p.y_crossings, "dots": p.dots}),
                None => serde_json::json!({"key": format!("{}/{}", scene.set, scene.image), "read": false}),
            };
            out.push(line.to_string());
        }
        if let Some(other) = second.get(&format!("{}/{}", scene.set, scene.image)) {
            // --second FILE: another reader's points for the same picture. A point is "the same" in
            // both when it is within a quarter of an axis step (the bench's own tolerance).
            let tol = scene.tol.or_else(|| scene.steps.as_ref().map(|st| [0.25 * st.x, 0.25 * st.y]));
            if let (Some(tol), Some(b)) = (tol, other) {
                let near = |p: &[f64; 2], q: &[f64; 2]| (p[0] - q[0]).abs() <= tol[0] && (p[1] - q[1]).abs() <= tol[1];
                match (said.as_mut(), second_mode.as_str()) {
                    // both: keep only what the other reader says too (it can take away, never add)
                    (Some(a), "both") => {
                        a.zeros.retain(|p| b.zeros.iter().any(|q| near(p, q)));
                        a.turning_points.retain(|p| b.turning_points.iter().any(|q| near(p, q)));
                        a.y_crossings.retain(|p| b.y_crossings.iter().any(|q| near(p, q)));
                    }
                    // either: add what only the other reader says
                    (Some(a), "either") => {
                        for q in &b.zeros { if !a.zeros.iter().any(|p| near(p, q)) { a.zeros.push(*q); } }
                        for q in &b.turning_points { if !a.turning_points.iter().any(|p| near(p, q)) { a.turning_points.push(*q); } }
                        for q in &b.y_crossings { if !a.y_crossings.iter().any(|p| near(p, q)) { a.y_crossings.push(*q); } }
                    }
                    _ => {}
                }
            }
        }
        if scene.expect == "refuse" {
            if said.is_some() { invented += 1 } else { refused_ok += 1 }
            continue;
        }
        if parity {
            if let (Some(a), Some(b)) = (&said, &scene.python) {
                compared += 1;
                if !same(a, b) {
                    differ += 1;
                    if differ <= 12 {
                        println!("differs: {}/{}\n   rust   {:?}\n   python {:?}", scene.set, scene.image, a, b);
                    }
                }
            }
        }
        let (Some(truth), Some(tol)) = (&scene.truth, scene.tol) else { continue };
        if cover_on && scene.status == "estimated" && !scene.truth_paths.is_empty() {
            let sc = scene.scale.as_ref().unwrap();
            // each track in graph units
            let tracks: Vec<Vec<[f64; 2]>> =
                scene.tracks.iter().map(|t| t.pts.iter().map(|p| [sc.xa * p[0] + sc.xb, sc.ya * p[1] + sc.yb]).collect()).collect();
            let close = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).abs() <= tol[0] && (a[1] - b[1]).abs() <= tol[1];
            let span = scene.axis_span.as_ref().unwrap();
            let mut clean = true;
            for path in &scene.truth_paths {
                // only the part of the formula inside the drawn frame
                let inside: Vec<&[f64; 2]> = path.iter().filter(|p| p[1] >= span.y[0] && p[1] <= span.y[1]).collect();
                if inside.len() < 20 {
                    continue;
                }
                let hit = inside.iter().filter(|p| tracks.iter().any(|t| t.iter().any(|q| close(p, q)))).count();
                let share = hit as f64 / inside.len() as f64;
                if share >= 0.8 { paths_full += 1 } else if share >= 0.2 { paths_part += 1; clean = false } else { paths_none += 1; clean = false }
            }
            for t in &tracks {
                // which named curve does each point of the track follow?
                let mut on: Vec<usize> = vec![0; scene.truth_paths.len()];
                for q in t.iter().step_by(3) {
                    let mut best: Option<(f64, usize)> = None;
                    for (k, path) in scene.truth_paths.iter().enumerate() {
                        for p in path.iter().step_by(2) {
                            if close(p, q) {
                                let d = ((p[0] - q[0]) / tol[0]).abs() + ((p[1] - q[1]) / tol[1]).abs();
                                if best.is_none_or(|b| d < b.0) {
                                    best = Some((d, k));
                                }
                            }
                        }
                    }
                    if let Some((_, k)) = best {
                        on[k] += 1;
                    }
                }
                let total: usize = on.iter().sum();
                all_tracks += 1;
                if total > 0 && on.iter().filter(|n| **n as f64 >= 0.2 * total as f64).count() >= 2 {
                    hop_tracks += 1;
                    clean = false;
                }
            }
            pics_paths += 1;
            pics_clean += clean as usize;
        }
        // an answer made from a formula covers only the curves it names: points said about other
        // curves (further than two tolerances from every named curve) are left out, not counted wrong
        let said = said.map(|mut p| {
            if !scene.truth_paths.is_empty() {
                let near = |q: &[f64; 2]| {
                    scene.truth_paths.iter().any(|path| {
                        path.windows(2).any(|w| {
                            let (x0, x1) = (w[0][0].min(w[1][0]) - 2.0 * tol[0], w[0][0].max(w[1][0]) + 2.0 * tol[0]);
                            let (y0, y1) = (w[0][1].min(w[1][1]) - 2.0 * tol[1], w[0][1].max(w[1][1]) + 2.0 * tol[1]);
                            x0 <= q[0] && q[0] <= x1 && y0 <= q[1] && q[1] <= y1
                        })
                    })
                };
                p.zeros.retain(|q| near(q));
                p.turning_points.retain(|q| near(q));
                p.y_crossings.retain(|q| near(q));
            }
            if let Some(opt) = &scene.truth_optional {
                let free = |list: &Vec<[f64; 2]>, q: &[f64; 2]| list.iter().any(|o| (o[0] - q[0]).abs() <= tol[0] && (o[1] - q[1]).abs() <= tol[1]);
                p.zeros.retain(|q| !free(&opt.zeros, q));
                p.turning_points.retain(|q| !free(&opt.turning_points, q));
                p.y_crossings.retain(|q| !free(&opt.y_crossings, q));
            }
            p
        });
        if let Some(s) = &said {
            for (k, ((name, t), (_, g))) in truth.kinds().iter().zip(s.kinds().iter()).enumerate() {
                if *name == "dots" && scene.dots_unknown {
                    continue;
                }
                let (r, m, e) = match_points(&merge(t, tol), &merge(g, tol), tol);
                by_kind[k][0] += r;
                by_kind[k][1] += m;
                by_kind[k][2] += e;
            }
        }
        let j = judge(truth, said.as_ref(), tol, scene.dots_unknown);
        if causes_on && j.outcome != Outcome::FullyRight && j.outcome != Outcome::Refused {
            if let (Some(s), Some(sc), Some(frame)) = (&said, &scene.scale, scene.frame) {
                let tracks: Vec<Vec<[f64; 2]>> =
                    scene.tracks.iter().map(|t| t.pts.iter().map(|p| [sc.xa * p[0] + sc.xb, sc.ya * p[1] + sc.yb]).collect()).collect();
                let width_units = (frame[2] - frame[0]) * sc.xa.abs();
                let marks: Vec<[f64; 2]> = scene
                    .marks
                    .iter()
                    .filter(|m| matches!(m.kind.as_str(), "filled_dot" | "open_dot" | "arrow_tip"))
                    .map(|m| [sc.xa * m.st[0] + sc.xb, sc.ya * m.st[1] + sc.yb])
                    .collect();
                // distance in units of the tolerance (1 = just inside)
                let dist = |a: &[f64; 2], b: &[f64; 2]| ((a[0] - b[0]) / tol[0]).abs().max(((a[1] - b[1]) / tol[1]).abs());
                // the line nearest a point: (distance, which line, how far along it 0..1)
                let nearest = |q: &[f64; 2]| -> Option<(f64, usize, f64)> {
                    let mut best: Option<(f64, usize, f64)> = None;
                    for (i, t) in tracks.iter().enumerate() {
                        for (k, p) in t.iter().enumerate() {
                            let d = dist(p, q);
                            if best.is_none_or(|b| d < b.0) {
                                best = Some((d, i, k as f64 / (t.len().max(2) - 1) as f64));
                            }
                        }
                    }
                    best
                };
                let short = |i: usize| {
                    let t = &tracks[i];
                    (t[t.len() - 1][0] - t[0][0]).abs() < 0.15 * width_units
                };
                let mut mine: HashMap<String, usize> = HashMap::new();
                for (k, ((_, a), (_, b))) in truth.kinds().iter().zip(s.kinds().iter()).enumerate().take(3) {
                    let (a, b) = (merge(a, tol), merge(b, tol));
                    // pair true and said points as the scorer does: nearest within the tolerance
                    let mut used = vec![false; b.len()];
                    let mut missed: Vec<[f64; 2]> = Vec::new();
                    for p in &a {
                        let mut best: Option<(f64, usize)> = None;
                        for (i, q) in b.iter().enumerate() {
                            if !used[i] && (p[0] - q[0]).abs() <= tol[0] && (p[1] - q[1]).abs() <= tol[1] {
                                let d = dist(p, q);
                                if best.is_none_or(|x| d < x.0) {
                                    best = Some((d, i));
                                }
                            }
                        }
                        match best {
                            Some((_, i)) => used[i] = true,
                            None => missed.push(*p),
                        }
                    }
                    let extra: Vec<[f64; 2]> = b.iter().zip(&used).filter(|(_, u)| !**u).map(|(q, _)| *q).collect();
                    let kind = ["zero", "turning point", "y-crossing"][k];
                    // a missed point with a wrong one close by is ONE mistake: right idea, wrong place
                    let mut extra_left: Vec<[f64; 2]> = Vec::new();
                    let mut missed_left = missed.clone();
                    for q in &extra {
                        if let Some(i) = missed_left.iter().position(|p| dist(p, q) <= 4.0) {
                            missed_left.remove(i);
                            *mine.entry(format!("{kind}: said, but in the wrong place (off by 1 to 4 tolerances)")).or_default() += 1;
                        } else {
                            extra_left.push(*q);
                        }
                    }
                    for q in &extra_left {
                        let why = match nearest(q) {
                            None => "no line near it".to_string(),
                            Some((_, i, along)) => {
                                let others = tracks.iter().enumerate().any(|(o, t)| o != i && t.iter().any(|p| dist(p, q) <= 1.0));
                                if short(i) {
                                    "on a short line (a label, an arrow, a piece of something)".into()
                                } else if marks.iter().any(|m| dist(m, q) <= 1.5) {
                                    "at a dot or an arrowhead".into()
                                } else if k == 1 && others {
                                    "where two lines meet or cross".into()
                                } else if along <= 0.06 || along >= 0.94 {
                                    "at the END of a line".into()
                                } else {
                                    "in the MIDDLE of a line (the answer has nothing there)".into()
                                }
                            }
                        };
                        *mine.entry(format!("{kind} WRONGLY said: {why}")).or_default() += 1;
                    }
                    for p in &missed_left {
                        let why = match nearest(p) {
                            Some((d, _, along)) if d <= 2.0 => {
                                if along <= 0.06 || along >= 0.94 { "a line ENDS there, and it was not said" } else { "a line passes there, and it was not said" }
                            }
                            _ => "no line was traced there",
                        };
                        // where is the missed point: at the crossing of the axes, on one axis line, or in the open?
                        let (on_x, on_y) = (p[1].abs() <= tol[1], p[0].abs() <= tol[0]);
                        let place = if on_x && on_y {
                            "at the ORIGIN"
                        } else if (k == 1 && (on_x || on_y)) || (k == 0 && on_y) || (k == 2 && on_x) {
                            "on an axis line"
                        } else {
                            "away from the axis lines"
                        };
                        let place = if k == 0 && !on_y { "" } else if k == 2 && !on_x { "" } else { place };
                        *mine.entry(format!("{kind} MISSED: {why} {place}")).or_default() += 1;
                    }
                }
                for (c, n) in &mine {
                    *cause_points.entry(c.clone()).or_default() += n;
                }
                if let Some((c, _)) = mine.iter().max_by_key(|(c, n)| (**n, c.len())) {
                    *cause_pics.entry(c.clone()).or_default() += 1;
                    if j.outcome == Outcome::Wrong {
                        *cause_wrong_pics.entry(c.clone()).or_default() += 1;
                    }
                    let ex = cause_examples.entry(c.clone()).or_default();
                    if ex.len() < 6 {
                        ex.push(format!("{}/{}", scene.set, scene.image));
                    }
                }
            }
        }
        if args.iter().any(|a| a == "--each") {
            let with_fn = scene.tracks.iter().filter(|t| t.fit.is_some()).count();
            println!("EACH	{}	{}	{:?}	found {} of {} extra {}	tracks {}	paths {}	with a function {}", scene.set, scene.image, j.outcome, j.found, j.of, j.extra, scene.tracks.len(), scene.truth_paths.len(), with_fn);
            if args.iter().any(|a| a == "--show") && j.outcome != Outcome::FullyRight {
                if let Some(s) = &said {
                    for ((name, a), (_, b)) in truth.kinds().iter().zip(s.kinds().iter()).take(3) {
                        println!("      {name:15} truth {:?} | said {:?}", merge(a, tol), merge(b, tol));
                    }
                }
            }
        }
        graphs += 1;
        found += j.found;
        of += j.of;
        extra += j.extra;
        *count.entry(j.outcome).or_default() += 1;
    }
    if let (Some(lines), Some(i)) = (&said_out, args.iter().position(|a| a == "--said-out")) {
        fs::write(&args[i + 1], lines.join("\n") + "\n").expect("cannot write the --said-out file");
    }
    let took = started.elapsed();
    let c = |o| count.get(&o).copied().unwrap_or(0);
    if args.iter().any(|a| a == "--short") {
        println!("right {:3}  wrong {:3}  found {:4}  extra {:3}", c(Outcome::FullyRight), c(Outcome::Wrong), found, extra);
        return;
    }
    println!(
        "{graphs} graphs: fully right {}, one point off {}, missed some {}, WRONG {}, refused {} | invented {} of {} to refuse | points found {found} of {of}, wrong extra {extra}",
        c(Outcome::FullyRight), c(Outcome::Nearly), c(Outcome::MissedSome), c(Outcome::Wrong), c(Outcome::Refused),
        invented, invented + refused_ok
    );
    for (k, name) in ["zeros", "turning points", "y-crossings", "dots"].iter().enumerate() {
        println!("   {name:15} found {:4}  missed {:4}  wrong extra {:4}", by_kind[k][0], by_kind[k][1], by_kind[k][2]);
    }
    if causes_on {
        let mut rows: Vec<(&String, &usize)> = cause_points.iter().collect();
        rows.sort_by(|a, b| b.1.cmp(a.1));
        println!("CAUSES: points | pictures where it is the main cause | of those, pictures scored WRONG");
        for (c, n) in rows {
            let z = 0;
            println!("{n:5} | {:4} | {:3} | {c}", cause_pics.get(c).unwrap_or(&z), cause_wrong_pics.get(c).unwrap_or(&z));
            if let Some(ex) = cause_examples.get(c) {
                println!("            e.g. {}", ex.join(", "));
            }
        }
    }
    if cover_on {
        println!("   curves the formulas name: traced in full {paths_full}, in part {paths_part}, not at all {paths_none}");
        println!("   traced lines that follow TWO named curves (a hop): {hop_tracks} of {all_tracks}");
        println!("   pictures where every named curve is traced in full by lines of its own: {pics_clean} of {pics_paths}");
    }
    println!("read and scored {} scenes in {:.1} ms", scenes.len(), took.as_secs_f64() * 1000.0);
    if parity {
        println!("same answer as Python's reader on {} of {compared} scenes", compared - differ);
    }
}
