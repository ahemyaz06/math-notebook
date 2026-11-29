//! A picture reading in the notebook's own graph format and its description in the notebook's
//! words (graph_reader/describe.py): values rounded to a tenth of a grid step, no colour names
//! ("Curve 1", "The curve"), one sentence in front saying the numbers are estimates; a graph
//! whose axes have no numbers is described by its shape, never by numbers.
use serde_json::{Map, Value, json};

/// The picture reader's version (picture.VERSION): pictures read by another version are read again.
/// VERSION 7's models (pi6el round 8 + ticks5b) since 0.9.1 (the author, 2026-11-29): better on
/// real pictures than VERSION 6's. VERSION 6's are kept in graph_addon/runs/v6_backup.
pub const READER_VERSION: i64 = 7;
const ESTIMATE: &str = "Read from the picture, so the numbers are estimates, close to a tenth of a grid step.";
const LETTERS: &str = "Its axes have no numbers, so these places are only rough (the letters that mark the axes cannot be read yet).";

fn round_to(v: f64, places: usize) -> f64 {
    format!("{v:.places$}").parse().unwrap_or(v)
}
/// _round_to: v to a tenth of the grid step.
fn rt(v: f64, step: f64) -> f64 {
    let q = step / 10.0;
    round_to((v / q).round_ties_even() * q, 6) + 0.0
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
fn pt(v: &Value) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn notebook_graph(res: &Value) -> Value {
    let (sx, sy) = (f(&res["steps"]["x"]), f(&res["steps"]["y"]));
    let p = |q: &Value| json!([rt(f(&q[0]), sx), rt(f(&q[1]), sy)]);
    let mut curves = vec![];
    for c in arr(&res["curves"]) {
        let mut zs: Vec<f64> = arr(&c["crosses_x_axis_at"]).iter().map(|z| rt(f(z), sx)).collect();
        zs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        zs.dedup();
        let mut m = Map::new();
        m.insert("color".into(), json!(""));
        m.insert("dashed".into(), c["dashed"].clone());
        m.insert("label".into(), c.get("label").cloned().unwrap_or(Value::Null));
        m.insert("kind".into(), json!("curve"));
        m.insert("continues".into(), c["continues"].clone());
        m.insert("start".into(), p(&c["start"]));
        m.insert("end".into(), p(&c["end"]));
        m.insert("crosses_x_axis_at".into(), json!(zs));
        m.insert("turning_points".into(), json!(arr(&c["turning_points"]).iter().map(|t| json!({"kind": t["kind"], "at": p(&t["at"])})).collect::<Vec<_>>()));
        if let Some(y) = c.get("crosses_y_axis_at").and_then(Value::as_f64) {
            m.insert("crosses_y_axis_at".into(), json!(rt(y, sy)));
        }
        m.insert("samples".into(), c["samples"].clone());
        curves.push(Value::Object(m));
    }
    let curves = flat_dashed_as_lines(curves, sx, sy, &res["axis_span"]);
    let points: Vec<Value> = arr(&res["points"]).iter().map(|q| json!({"coordinate": p(&q["coordinate"]), "kind": q["kind"], "color": null})).collect();
    json!({"status": "estimated", "message": res["message"], "axis_labels": res["axis_labels"], "axis_span": res["axis_span"],
           "curves": curves, "points": points, "marks": [], "blank_grid": res["blank_grid"], "steps": res["steps"], "scale": res["scale"]})
}

fn flat_dashed_as_lines(curves: Vec<Value>, sx: f64, sy: f64, span: &Value) -> Vec<Value> {
    let tol = 0.02 * (f(&span["y"][1]) - f(&span["y"][0]));
    let mut lines: Vec<(f64, (f64, f64))> = vec![];
    let mut rest = vec![];
    for c in curves {
        let samples = arr(&c["samples"]);
        let mut ys: Vec<f64> = samples.iter().map(|q| f(&q[1])).collect();
        ys.push(f(&c["start"][1]));
        ys.push(f(&c["end"][1]));
        let (lo, hi) = (ys.iter().cloned().fold(f64::INFINITY, f64::min), ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
        if c["dashed"].as_bool() == Some(true) && arr(&c["turning_points"]).is_empty() && hi - lo <= tol {
            let mut sum = 0.0;
            for y in &ys {
                sum += y;
            }
            let y = rt(sum / ys.len() as f64, sy);
            let mut xs: Vec<f64> = samples.iter().map(|q| f(&q[0])).collect();
            xs.push(f(&c["start"][0]));
            xs.push(f(&c["end"][0]));
            let (mn, mx) = (xs.iter().cloned().fold(f64::INFINITY, f64::min), xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
            match lines.iter_mut().find(|(k, _)| *k == y) {
                Some(e) => e.1 = (e.1.0.min(mn), e.1.1.max(mx)),
                None => lines.push((y, (mn, mx))),
            }
        } else {
            rest.push(c);
        }
    }
    lines.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    for (y, (lo, hi)) in lines {
        let (a, b) = (rt(lo, sx), rt(hi, sx));
        rest.push(json!({"color": "", "dashed": true, "label": null, "kind": "straight pieces", "continues": [],
                         "corners": [[a, y], [b, y]], "start": [a, y], "end": [b, y], "turning_points": []}));
    }
    rest
}

/// The regular expressions `A (dashed )? ?curve` and `A (dashed )? ?line`, replaced in order.
fn rename(words: &str, noun: &str, mut name: impl FnMut(bool) -> String) -> String {
    let mut out = String::new();
    let mut i = 0;
    let b = words.as_bytes();
    while i < words.len() {
        if words[i..].starts_with("A ") {
            let mut j = i + 2;
            let dashed = words[j..].starts_with("dashed ");
            if dashed {
                j += 7;
            }
            if b.get(j) == Some(&b' ') {
                j += 1;
            }
            if words[j..].starts_with(noun) {
                out.push_str(&name(dashed));
                i = j + noun.len();
                continue;
            }
        }
        let ch = words[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// What a picture whose points lie close together says first (close_pair).
pub const CAUTION: &str = "The points on this graph lie close together; some may be wrong.";

/// The close-pair rule (the picture-reader session's LOG 78, tools/close_pairs.py): of the points
/// a reading would say (zeros, turning points, y-crossings, as the notebook rounds them), two of
/// the same kind between a quarter and half an axis step apart mark a crowded picture, where the
/// reader also goes wrong elsewhere more often. Such a reading says CAUTION first and keeps its
/// numbers. Points closer than a quarter step are one point, the first kept, as the bench counts
/// them. Both points of a pair are usually true, so the pair is not mended (measured: mending
/// loses many true points). Refusing such readings looked good on the bench but was only
/// break-even on 150 fresh pictures (the picture session's LOG 79), so they are not refused.
pub fn close_pair(res: &Value) -> bool {
    if res.get("status").and_then(Value::as_str) != Some("estimated") {
        return false;
    }
    let g = notebook_graph(res);
    let tol = [0.25 * f(&g["steps"]["x"]), 0.25 * f(&g["steps"]["y"])];
    if !(tol[0] > 0.0 && tol[1] > 0.0) {
        return false;
    }
    let mut kinds: [Vec<[f64; 2]>; 3] = [vec![], vec![], vec![]];
    for c in arr(&g["curves"]) {
        kinds[0].extend(arr(&c["crosses_x_axis_at"]).iter().map(|z| [f(z), 0.0]));
        kinds[1].extend(arr(&c["turning_points"]).iter().map(|t| pt(&t["at"])));
        if let Some(y) = c.get("crosses_y_axis_at").and_then(Value::as_f64) {
            kinds[2].push([0.0, y]);
        }
    }
    let near = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).abs() <= tol[0] && (a[1] - b[1]).abs() <= tol[1];
    kinds.iter().any(|said| {
        // the same point found on two curves counts once (rounded to 2 places, in order)
        let mut p: Vec<[f64; 2]> = said.iter().map(|q| [round_to(q[0], 2) + 0.0, round_to(q[1], 2) + 0.0]).collect();
        p.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap().then(a[1].partial_cmp(&b[1]).unwrap()));
        p.dedup();
        let mut merged: Vec<[f64; 2]> = vec![];
        for q in p {
            if !merged.iter().any(|m| near(&q, m)) {
                merged.push(q);
            }
        }
        (0..merged.len()).any(|i| {
            (i + 1..merged.len()).any(|j| ((merged[i][0] - merged[j][0]).abs() / tol[0]).max((merged[i][1] - merged[j][1]).abs() / tol[1]) <= 2.0)
        })
    })
}

/// for_notebook: what the notebook stores for a figure: {status, message, summary, graph, ...}.
pub fn for_notebook(res: &Value) -> Value {
    if res.get("status").and_then(Value::as_str) != Some("estimated") {
        let shape = res.get("shape").filter(|s| !s.is_null()).map(describe_shape).unwrap_or_default();
        let mut m = Map::new();
        m.insert("status".into(), res.get("status").cloned().unwrap_or(json!("no_numbers")));
        m.insert("message".into(), res.get("message").cloned().unwrap_or(json!("")));
        m.insert("summary".into(), json!(shape));
        if !shape.is_empty() {
            m.insert("shape_only".into(), json!(true));
            // A graph with no usable numbers can still be EXPLORED (the picture-reader session's
            // LOG 70): its curves as points in stand-in units, under a key of its own so nothing
            // that says numbers picks it up by accident.
            m.insert("shape_graph".into(), shape_graph(&res["shape"]));
        }
        if let Some(k) = res.get("kind").filter(|k| k.as_str().is_some_and(|s| !s.is_empty())) {
            m.insert("kind".into(), k.clone());
        }
        m.insert("reader_version".into(), json!(READER_VERSION));
        return Value::Object(m);
    }
    let mut g = notebook_graph(res);
    let words = crate::vector_graph::describe(&g);
    let count = arr(&g["curves"]).iter().filter(|c| c["kind"] == "curve").count();
    let mut n = 0;
    let words = rename(&words, "curve", |dashed| {
        n += 1;
        format!("{}{}", if count > 1 { format!("Curve {n}") } else { "The curve".into() }, if dashed { " (dashed)" } else { "" })
    });
    let words = rename(&words, "line", |dashed| if dashed { "A dashed line".into() } else { "A line".into() });
    let mut k = 0;
    if let Some(cs) = g["curves"].as_array_mut() {
        for c in cs.iter_mut() {
            if c["kind"] == "curve" {
                k += 1;
                c["label"] = json!(if count > 1 { format!("Curve {k}") } else { "The curve".into() });
            } else {
                c["label"] = json!(if c["dashed"].as_bool() == Some(true) { "Dashed line" } else { "Line" });
            }
        }
    }
    json!({"status": "estimated", "message": g["message"], "summary": if res.get("crowded").and_then(Value::as_bool) == Some(true) { format!("{ESTIMATE} {CAUTION} {words}") } else { format!("{ESTIMATE} {words}") }, "graph": g, "reader_version": READER_VERSION})
}

// ---------------------------------------------------------------- graphs without numbers

fn main_curves(curves: &[Value]) -> Vec<Value> {
    let mut keep: Vec<Value> = vec![];
    for c in curves {
        let samples = arr(&c["samples"]);
        let xs: Vec<f64> = if samples.is_empty() { vec![f(&c["start"][0]), f(&c["end"][0])] } else { samples.iter().map(|q| f(&q[0])).collect() };
        let ys: Vec<f64> = if samples.is_empty() { vec![f(&c["start"][1]), f(&c["end"][1])] } else { samples.iter().map(|q| f(&q[1])).collect() };
        let span = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - v.iter().cloned().fold(f64::INFINITY, f64::min);
        if c["dashed"].as_bool() == Some(true) || (span(&xs) < 1.5 && span(&ys) < 1.5) {
            continue;
        }
        if span(&ys) < 0.4 {
            continue;
        }
        if xs.iter().map(|a| a.abs()).fold(0.0, f64::max) < 0.6 || ys.iter().map(|b| b.abs()).fold(0.0, f64::max) < 0.4 {
            continue;
        }
        let mut c2 = c.clone();
        let mut s = samples.clone();
        s.sort_by(|a, b| f(&a[0]).partial_cmp(&f(&b[0])).unwrap().then(f(&a[1]).partial_cmp(&f(&b[1])).unwrap()));
        c2["samples"] = json!(s);
        keep.push(c2);
    }
    keep.sort_by(|a, b| f(&a["start"][0]).partial_cmp(&f(&b["start"][0])).unwrap());
    let mut joined: Vec<Value> = vec![];
    for c in keep {
        let (cs0, cs1) = (f(&c["start"][0]), f(&c["start"][1]));
        let mut last: Option<usize> = None;
        let mut best = f64::INFINITY;
        for (i, j) in joined.iter().enumerate() {
            let d0 = cs0 - f(&j["end"][0]);
            if (-0.6..=0.8).contains(&d0) && (cs1 - f(&j["end"][1])).abs() <= 0.8 {
                let d = d0.hypot(cs1 - f(&j["end"][1]));
                if d < best {
                    best = d;
                    last = Some(i);
                }
            }
        }
        match last {
            Some(i) => {
                let le = f(&joined[i]["end"][0]);
                let more: Vec<Value> = arr(&c["samples"]).into_iter().filter(|q| f(&q[0]) > le).collect();
                let turns: Vec<Value> = arr(&c["turning_points"]).into_iter().filter(|t| f(&t["at"][0]) > le).collect();
                let j = &mut joined[i];
                let mut s = arr(&j["samples"]);
                s.extend(more);
                j["samples"] = json!(s);
                let mut t = arr(&j["turning_points"]);
                t.extend(turns);
                j["turning_points"] = json!(t);
                let mut z = arr(&j["crosses_x_axis_at"]);
                z.extend(arr(&c["crosses_x_axis_at"]));
                j["crosses_x_axis_at"] = json!(z);
                j["end"] = c["end"].clone();
                let cont: Vec<Value> = arr(&j["continues"]).into_iter().filter(|s| s == "start").chain(arr(&c["continues"]).into_iter().filter(|s| s == "end")).collect();
                j["continues"] = json!(cont);
                if j.get("crosses_y_axis_at").is_none_or(Value::is_null) && c.get("crosses_y_axis_at").is_some_and(|v| !v.is_null()) {
                    j["crosses_y_axis_at"] = c["crosses_y_axis_at"].clone();
                }
            }
            None => joined.push(c),
        }
    }
    let size = |c: &Value| {
        let s = arr(&c["samples"]);
        let xs: Vec<f64> = s.iter().map(|q| f(&q[0])).collect();
        let ys: Vec<f64> = s.iter().map(|q| f(&q[1])).collect();
        let sp = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - v.iter().cloned().fold(f64::INFINITY, f64::min);
        sp(&xs) + sp(&ys)
    };
    let longest = joined.iter().map(size).fold(0.0, f64::max);
    joined.into_iter().filter(|c| size(c) >= 0.35 * longest).collect()
}

/// describe.py shape_graph: a graph without numbers as something to explore by ear or by keys:
/// every curve as points, its turning points and where it meets the axes, and its dots. The units
/// are STAND-INS (a tenth of the drawn frame; 0 where the axes cross): they tell where things are
/// against each other and must never be said as coordinates. `units` says so to whoever draws it.
pub fn shape_graph(shape: &Value) -> Value {
    let curves: Vec<Value> = arr(&shape["curves"])
        .iter()
        .map(|c| {
            let mut zs: Vec<f64> = arr(&c["crosses_x_axis_at"]).iter().map(f).collect();
            zs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mut m = Map::new();
            m.insert("dashed".into(), c["dashed"].clone());
            m.insert("continues".into(), c["continues"].clone());
            m.insert("start".into(), c["start"].clone());
            m.insert("end".into(), c["end"].clone());
            m.insert("turning_points".into(), json!(arr(&c["turning_points"]).iter().map(|t| json!({"kind": t["kind"], "at": t["at"]})).collect::<Vec<_>>()));
            m.insert("crosses_x_axis_at".into(), json!(zs));
            if let Some(y) = c.get("crosses_y_axis_at").filter(|v| !v.is_null()) {
                m.insert("crosses_y_axis_at".into(), y.clone());
            }
            m.insert("samples".into(), c["samples"].clone());
            Value::Object(m)
        })
        .collect();
    json!({"units": SHAPE_UNITS, "axis_span": shape["axis_span"], "curves": curves,
           "points": arr(&shape["points"]).iter().map(|p| json!({"coordinate": p["coordinate"], "kind": p["kind"]})).collect::<Vec<_>>(),
           "upright_dashed": shape.get("upright_dashed").cloned().unwrap_or(json!([]))})
}

/// What a shape graph's numbers are: never coordinates.
pub const SHAPE_UNITS: &str = "tenths of the frame, not numbers";

/// Where a place of a shape graph is, in words ("on the left, just above the x-axis"): how its
/// description says places, and how graph mode says them for a graph without numbers.
pub fn shape_place(x: f64, y: f64, span: &Value) -> String {
    where_(x, y, span)
}

fn where_(x: f64, y: f64, span: &Value) -> String {
    let (x0, x1, y0, y1) = (f(&span["x"][0]), f(&span["x"][1]), f(&span["y"][0]), f(&span["y"][1]));
    let fx = (x - x0) / 1e-9f64.max(x1 - x0);
    let mut across = if fx < 1.0 / 3.0 { "on the left" } else if fx < 2.0 / 3.0 { "in the middle" } else { "on the right" };
    if x0 < -1.0 && x < -0.3 {
        across = "left of the y-axis";
    } else if x0 < -1.0 && x.abs() <= 0.3 {
        across = "at the y-axis";
    }
    let g = (y - y0) / 1e-9f64.max(y1 - y0);
    let up = if y.abs() <= 0.3 {
        "on the x-axis"
    } else if y > 0.0 {
        if g > 0.8 { "near the top" } else if y < 1.5 { "just above the x-axis" } else { "above the x-axis" }
    } else if g < 0.2 {
        "near the bottom"
    } else if y > -1.5 {
        "just below the x-axis"
    } else {
        "below the x-axis"
    };
    format!("{across}, {up}")
}

fn straight(xs: &[f64], ys: &[f64]) -> bool {
    let n = xs.len() as f64;
    let (mut sx, mut sy) = (0.0, 0.0);
    for i in 0..xs.len() {
        sx += xs[i];
        sy += ys[i];
    }
    let (mx, my) = (sx / n, sy / n);
    let mut sxx = 0.0;
    for x in xs {
        sxx += (x - mx).powi(2);
    }
    if sxx < 1e-9 {
        return false;
    }
    let mut sxy = 0.0;
    for i in 0..xs.len() {
        sxy += (xs[i] - mx) * (ys[i] - my);
    }
    let a = sxy / sxx;
    xs.iter().zip(ys).map(|(x, y)| (y - (my + a * (x - mx))).abs()).fold(0.0, f64::max) <= 0.15
}

pub fn describe_shape(shape: &Value) -> String {
    let span = &shape["axis_span"];
    let curves = main_curves(&arr(&shape["curves"]));
    if curves.is_empty() {
        return String::new();
    }
    let mut out: Vec<String> = vec![];
    let nc = curves.len();
    for (k, c) in curves.iter().enumerate() {
        let name = if nc > 1 { format!("Curve {}", k + 1) } else { "The curve".into() };
        let mut turns = arr(&c["turning_points"]);
        turns.sort_by(|a, b| f(&a["at"][0]).partial_cmp(&f(&b["at"][0])).unwrap());
        let mut keys: Vec<(String, [f64; 2])> = vec![("start".into(), pt(&c["start"]))];
        keys.extend(turns.iter().map(|t| (t["kind"].as_str().unwrap_or("").to_string(), pt(&t["at"]))));
        keys.push(("end".into(), pt(&c["end"])));
        let samples = arr(&c["samples"]);
        let xs: Vec<f64> = samples.iter().map(|q| f(&q[0])).collect();
        let ys: Vec<f64> = samples.iter().map(|q| f(&q[1])).collect();
        let (hi, lo) = (ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max), ys.iter().cloned().fold(f64::INFINITY, f64::min));
        let top: Vec<usize> = keys.iter().enumerate().filter(|(_, (_, q))| (q[1] - hi).abs() < 0.3).map(|(i, _)| i).collect();
        let bottom: Vec<usize> = keys.iter().enumerate().filter(|(_, (_, q))| (q[1] - lo).abs() < 0.3).map(|(i, _)| i).collect();
        let cont: Vec<String> = arr(&c["continues"]).iter().filter_map(|v| v.as_str().map(String::from)).collect();
        let open_end = cont.iter().any(|s| s == "end");
        let mut words: Vec<String> = vec![];
        let (s, e) = (pt(&c["start"]), pt(&c["end"]));
        if xs.len() > 2 && turns.is_empty() && straight(&xs, &ys) {
            let way = if e[1] > s[1] + 0.3 { "rising" } else if e[1] < s[1] - 0.3 { "falling" } else { "level" };
            let ends: Vec<String> = [s, e].iter().map(|p| where_(p[0], p[1], span).replace("on the ", "the ").replace("in the ", "the ").replace("at the ", "the ")).collect();
            words.push(format!("{name} is a straight line, {way}, from {}, to {}.", ends[0], ends[1]));
        } else {
            words.push(format!("{name} starts {}{}.", where_(s[0], s[1], span), if cont.iter().any(|v| v == "start") { " and comes in from past the edge" } else { "" }));
            let mut moves = vec![];
            for kk in 1..keys.len() {
                let (a, (kind, b)) = (keys[kk - 1].1, &keys[kk]);
                let verb = if b[1] > a[1] { "rises" } else { "falls" };
                if kind == "end" {
                    let best = if open_end { "" } else if top == [kk] && b[1] > a[1] { " to its highest point" } else if bottom == [kk] && b[1] < a[1] { " to its lowest point" } else { "" };
                    moves.push(format!("{verb}{best} and ends {}{}", where_(b[0], b[1], span), if open_end { ", going on past the edge" } else { "" }));
                } else {
                    let extra = if kind == "peak" && top == [kk] { " (its highest point)" } else if kind == "valley" && bottom == [kk] { " (its lowest point)" } else { "" };
                    moves.push(format!("{verb} to a {kind}{extra} {}", where_(b[0], b[1], span)));
                }
            }
            words.push(format!("It {}.", moves.join(", then ")));
        }
        let mut zeros: Vec<f64> = arr(&c["crosses_x_axis_at"]).iter().map(|z| round_to(f(z), 1) + 0.0).collect();
        zeros.sort_by(|a, b| a.partial_cmp(b).unwrap());
        zeros.dedup();
        if !zeros.is_empty() {
            let times = match zeros.len() { 1 => "once".to_string(), 2 => "twice".to_string(), n => format!("{n} times") };
            let w = if zeros.len() == 1 { format!(", {}", where_(zeros[0], 0.0, span).split(',').next().unwrap()) } else { String::new() };
            words.push(format!("It crosses the x-axis {times}{w}."));
        }
        if let Some(y0) = c.get("crosses_y_axis_at").and_then(Value::as_f64) {
            if f(&span["x"][0]) < -1.0 {
                words.push(format!("It crosses the y-axis {} the x-axis.", if y0 > 0.3 { "above" } else if y0 < -0.3 { "below" } else { "at" }));
            }
        }
        out.push(words.join(" "));
    }
    for c in arr(&shape["curves"]) {
        let s = arr(&c["samples"]);
        let ys: Vec<f64> = s.iter().map(|q| f(&q[1])).collect();
        let xs: Vec<f64> = s.iter().map(|q| f(&q[0])).collect();
        if c["dashed"].as_bool() != Some(true) && !ys.is_empty() {
            let sp = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - v.iter().cloned().fold(f64::INFINITY, f64::min);
            if sp(&ys) < 0.4 && sp(&xs) >= 4.0 && ys.iter().map(|b| b.abs()).fold(f64::INFINITY, f64::min) >= 0.4 {
                let (mut sx, mut sy) = (0.0, 0.0);
                for i in 0..xs.len() {
                    sx += xs[i];
                    sy += ys[i];
                }
                let w = where_(sx / xs.len() as f64, sy / ys.len() as f64, span);
                out.push(format!("A level line runs across {}.", w.split(", ").nth(1).unwrap_or("")));
            }
        }
    }
    let mut dots: Vec<(String, String)> = vec![];
    for p in arr(&shape["points"]) {
        let [x, y] = pt(&p["coordinate"]);
        let kind = p["kind"].as_str().unwrap_or("").to_string();
        for (k, c) in curves.iter().enumerate() {
            let name = if nc > 1 { format!("curve {}", k + 1) } else { "the curve".into() };
            let (s, e) = (pt(&c["start"]), pt(&c["end"]));
            if (x - s[0]).hypot(y - s[1]) <= 0.6 {
                dots.push((kind.clone(), format!("at the start of {name}")));
            } else if (x - e[0]).hypot(y - e[1]) <= 0.6 {
                dots.push((kind.clone(), format!("at the end of {name}")));
            } else if arr(&c["samples"]).iter().any(|q| (x - f(&q[0])).hypot(y - f(&q[1])) <= 0.4) {
                dots.push((kind.clone(), format!("on {name}, {}", where_(x, y, span))));
            } else {
                continue;
            }
            break;
        }
    }
    let mut seen: Vec<((String, String), usize)> = vec![];
    for d in &dots {
        match seen.iter_mut().find(|(k, _)| k == d) {
            Some(e) => e.1 += 1,
            None => seen.push((d.clone(), 1)),
        }
    }
    for ((kind, where_s), n) in seen {
        out.push(if n == 1 { format!("{} {kind} is {where_s}.", if kind.starts_with("open") { "An" } else { "A" }) } else { format!("{n} {kind}s are {where_s}.") });
    }
    let level: Vec<Value> = arr(&shape["curves"]).into_iter().filter(|c| {
        let ys: Vec<f64> = arr(&c["samples"]).iter().map(|q| f(&q[1])).collect();
        c["dashed"].as_bool() == Some(true) && ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - ys.iter().cloned().fold(f64::INFINITY, f64::min) <= 0.4
    }).collect();
    let mut heights: Vec<f64> = level.iter().map(|c| {
        let ys: Vec<f64> = arr(&c["samples"]).iter().map(|q| f(&q[1])).collect();
        let mut s = 0.0;
        for y in &ys {
            s += y;
        }
        round_to(s / ys.len() as f64, 1) + 0.0
    }).collect();
    heights.sort_by(|a, b| a.partial_cmp(b).unwrap());
    heights.dedup();
    let mut merged: Vec<f64> = vec![];
    for h in heights {
        if merged.last().is_none_or(|m| h - m > 0.4) {
            merged.push(h);
        }
    }
    let upright = arr(&shape["upright_dashed"]);
    if !merged.is_empty() || !upright.is_empty() {
        let mut parts = vec![];
        if !merged.is_empty() {
            parts.push(if merged.len() > 1 { format!("{} level", merged.len()) } else { "one level".into() });
        }
        if !upright.is_empty() {
            parts.push(if upright.len() > 1 { format!("{} upright", upright.len()) } else { "one upright".into() });
        }
        out.push(format!("Dashed guide lines: {}, joining places on the curve to the axes.", parts.join(" and ")));
    }
    out.push(LETTERS.into());
    out.join(" ")
}

#[cfg(test)]
mod close_pair_tests {
    use super::*;

    fn reading(zeros: &[f64]) -> Value {
        json!({"status": "estimated", "blank_grid": false, "message": "", "steps": {"x": 1.0, "y": 1.0}, "axis_span": {"x": [-5.0, 5.0], "y": [-5.0, 5.0]},
               "curves": [{"dashed": false, "continues": [], "start": [-5.0, 3.0], "end": [5.0, 3.0], "samples": [[-5.0, 3.0], [0.0, -2.0], [5.0, 3.0]],
                           "turning_points": [], "crosses_x_axis_at": zeros}], "points": []})
    }

    /// Worked by hand: steps 1, so a quarter step is 0.25 and half a step 0.5.
    #[test]
    fn two_points_of_a_kind_within_half_a_step_are_a_close_pair() {
        assert!(close_pair(&reading(&[1.0, 1.4])), "0.4 apart: 1.6 quarter steps");
        assert!(close_pair(&reading(&[1.0, 1.5])), "0.5 apart: exactly 2 quarter steps");
        assert!(!close_pair(&reading(&[1.0, 1.6])), "0.6 apart: 2.4 quarter steps");
        assert!(!close_pair(&reading(&[1.0, 1.2])), "0.2 apart: one point (closer than a quarter step)");
        assert!(!close_pair(&reading(&[-2.0, 2.0])), "far apart");
        let mut r = reading(&[1.0, 1.4]);
        r["status"] = json!("no_scale");
        assert!(!close_pair(&r), "only a reading with numbers");
    }

    /// A crowded reading keeps its numbers and says the caution first, after the estimate sentence.
    #[test]
    fn a_crowded_reading_says_the_caution_and_keeps_its_numbers() {
        let mut r = reading(&[1.0, 1.4]);
        r["crowded"] = json!(true);
        let n = for_notebook(&r);
        assert_eq!(n["status"], "estimated");
        assert!(n["summary"].as_str().unwrap().starts_with(&format!("{ESTIMATE} {CAUTION} ")), "{}", n["summary"]);
        assert!(!for_notebook(&reading(&[1.0, 1.6]))["summary"].as_str().unwrap().contains(CAUTION));
    }
}
