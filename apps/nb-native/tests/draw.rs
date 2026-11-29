//! Drawing on graphs: the same drawings as in draw_expected.json, which was made by running
//! 0.8.2.2's own draw.js (and describeDrawn) with Node. Every refusal, point of interest, dot,
//! formula, height and word must be the same.

use nb_native::draw::*;
use serde_json::Value;

fn close(a: f64, b: &Value, what: &str) {
    match b.as_f64() {
        Some(b) => assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} but draw.js has {b}"),
        None => assert!(a.is_nan(), "{what}: {a} but draw.js has no number"),
    }
}

fn check_marks(got: &[Mark], want: &Value, what: &str) {
    let want = want.as_array().unwrap();
    assert_eq!(got.len(), want.len(), "{what}: {got:?}\nwant {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert_eq!(g.kind, w["kind"].as_str().unwrap(), "{what}");
        close(g.x, &w["x"], what);
        close(g.y, &w["y"], what);
        if let Some(t) = w.get("touches") {
            assert_eq!(g.touches, t.as_bool().unwrap(), "{what}");
        }
        if let Some(t) = w.get("included") {
            assert_eq!(g.included, t.as_bool().unwrap(), "{what}");
        }
        if let Some(t) = w.get("side") {
            assert_eq!(g.start, t == "start", "{what}");
        }
        if g.kind == "corner" {
            close(g.slope_left, &w["slopeLeft"], what);
            close(g.slope_right, &w["slopeRight"], what);
        }
    }
}

fn check_shape(f: &Shape, want: &Value, what: &str) {
    check_marks(&f.landmarks(), &want["landmarks"], &format!("{what} landmarks"));
    let dots = f.dots();
    let wd = want["dots"].as_array().unwrap();
    assert_eq!(dots.len(), wd.len(), "{what} dots: {dots:?}\nwant {wd:?}");
    for (g, w) in dots.iter().zip(wd) {
        assert_eq!(g.kind(), w["kind"].as_str().unwrap(), "{what} dot");
        close(g.x, &w["x"], what);
        close(g.y, &w["y"], what);
        for (have, key) in [(g.jump, "jump"), (g.hole, "hole"), (g.single, "single"), (g.away, "away")] {
            assert_eq!(have, w[key].as_bool().unwrap_or(false), "{what} dot {key}");
        }
    }
    let fs = f.formulas();
    let wf = want["formulas"].as_array().unwrap();
    assert_eq!(fs.len(), wf.len(), "{what} formulas: {fs:?}\nwant {wf:?}");
    for (g, w) in fs.iter().zip(wf) {
        assert_eq!(g.kind, w["kind"].as_str().unwrap(), "{what}");
        assert_eq!(g.text, w["text"].as_str().unwrap(), "{what}");
        close(g.from, &w["from"], what);
        close(g.to, &w["to"], what);
        match g.slope {
            Some(s) => close(s, &w["slope"], what),
            None => assert!(w["slope"].is_null(), "{what} slope"),
        }
    }
    let words: Vec<String> = want["words"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    assert_eq!(describe_drawn(f), words, "{what} words");
    let xs = [-3.0, -2.5, -2.0, -1.0, -0.5, 0.0, 0.25, 0.5, 1.0, 1.5, 2.0, 3.0];
    for (x, w) in xs.iter().zip(want["limits"].as_array().unwrap()) {
        let l = f.limit_at(*x);
        assert_eq!(l.defined, w["defined"].as_bool().unwrap(), "{what} defined at {x}");
        assert_eq!(l.hole, w.get("hole").and_then(Value::as_bool).unwrap_or(false), "{what} hole at {x}");
        close(l.y, &w["y"], &format!("{what} height at {x}"));
    }
    for (x, w) in xs.iter().zip(want["pieces"].as_array().unwrap()) {
        assert_eq!(f.piece(*x), w.as_i64().unwrap(), "{what} piece at {x}");
    }
    let (lo, hi) = f.bounds();
    close(lo, &want["lo"], what);
    close(hi, &want["hi"], what);
}

#[test]
fn the_same_drawings_as_the_old_app() {
    let expected: Value = serde_json::from_str(include_str!("draw_expected.json")).unwrap();
    let scenarios: Vec<(&str, Vec<(&str, Vec<f64>)>)> = vec![
        ("parabola", vec![("add", vec![-2., 4.]), ("add", vec![0., 0., 1.]), ("add", vec![2., 4.])]),
        ("zigzag", vec![("add", vec![-3., -1.]), ("add", vec![-1., 2.]), ("add", vec![1., -2.]), ("add", vec![3., 1.])]),
        ("jump", vec![("add", vec![-2., 1.]), ("add", vec![0., 1.]), ("start", vec![0., 3.]), ("add", vec![2., 3.])]),
        ("hole", vec![("add", vec![-2., -2.]), ("add", vec![0., 0.]), ("add", vec![2., 2.]), ("open", vec![0., 0.])]),
        (
            "refusals",
            vec![
                ("add", vec![0., 1.]),
                ("add", vec![2., 1.]),
                ("add", vec![1., 5.]),
                ("add", vec![1., 6.]),
                ("move", vec![1., 5., 2.5, 5.]),
                ("smooth", vec![0., 1.]),
                ("smooth", vec![1., 5.]),
                ("start", vec![1.5, 7.]),
                ("add", vec![-1., 0.]),
                ("delete", vec![1., 5.]),
            ],
        ),
        ("smooth", vec![("add", vec![-3., 0.]), ("add", vec![-1., 2., 1.]), ("add", vec![1., -1., 1.]), ("add", vec![3., 1.])]),
        ("connect", vec![("add", vec![-2., 0.]), ("add", vec![-1., 1.]), ("start", vec![1., 1.]), ("add", vec![2., 0.]), ("connect", vec![0.])]),
        (
            "connectjump",
            vec![
                ("add", vec![-2., 0.]),
                ("add", vec![0., 1.]),
                ("start", vec![0., 2.]),
                ("add", vec![2., 0.]),
                ("connect", vec![0.]),
                ("open", vec![0., 2.]),
                ("open", vec![0., 1.]),
            ],
        ),
        ("away", vec![("add", vec![-2., 1.]), ("add", vec![0., 1.]), ("add", vec![2., 1.]), ("open", vec![0., 1.]), ("start", vec![0., 3.])]),
        (
            "cubicish",
            vec![
                ("add", vec![-2., -3., 1.]),
                ("add", vec![-1., 1., 1.]),
                ("add", vec![0.5, 0., 1.]),
                ("add", vec![2., 2., 1.]),
                ("move", vec![0.5, 0., 0.5, -0.5]),
            ],
        ),
    ];
    for (name, ops) in scenarios {
        let want = &expected[name];
        let mut d = Drawing::default();
        let mut active: Option<usize> = None;
        for (i, (kind, a)) in ops.iter().enumerate() {
            let on = |d: &Drawing, x: f64, y: f64| point_at(d, x, y).unwrap_or((usize::MAX, usize::MAX));
            let r = match *kind {
                "add" => add_point(&d, active, a[0], a[1], a.get(2) == Some(&1.0)),
                "start" => start_piece(&d, a[0], a[1]),
                "move" => {
                    let (p, q) = on(&d, a[0], a[1]);
                    move_point(&d, p, q, a[2], a[3])
                }
                "delete" => {
                    let (p, q) = on(&d, a[0], a[1]);
                    delete_point(&d, p, q)
                }
                "smooth" => {
                    let (p, q) = on(&d, a[0], a[1]);
                    toggle_smooth(&d, p, q)
                }
                "open" => {
                    let (p, q) = on(&d, a[0], a[1]);
                    toggle_open(&d, p, q)
                }
                _ => connect(&d, a[0] as usize),
            };
            let w = &want["results"][i];
            let what = format!("{name}, step {}", i + 1);
            match r {
                Err(reason) => {
                    assert!(!w["ok"].as_bool().unwrap(), "{what}: refused ({reason}) but draw.js kept it");
                    assert_eq!(reason, w["reason"].as_str().unwrap(), "{what}");
                }
                Ok(done) => {
                    assert!(w["ok"].as_bool().unwrap(), "{what}: kept but draw.js refused: {}", w["reason"]);
                    assert_eq!(done.piece.map_or(-1, |p| p as i64), w["piece"].as_i64().unwrap(), "{what} piece");
                    if let Some(p) = w.get("point") {
                        assert_eq!(done.point as u64, p.as_u64().unwrap(), "{what} point");
                    }
                    if let Some(h) = w.get("how") {
                        assert_eq!(done.how, h.as_str().unwrap(), "{what}");
                    }
                    if let Some(s) = w.get("smooth") {
                        assert_eq!(done.smooth, s.as_bool().unwrap(), "{what}");
                    }
                    if let Some(s) = w.get("open") {
                        assert_eq!(done.open, s.as_bool().unwrap(), "{what}");
                    }
                    if let Some(s) = w.get("swapped") {
                        match done.swapped {
                            Some((x, y)) => (close(x, &s["x"], &what), close(y, &s["y"], &what)),
                            None => (assert!(s.is_null(), "{what} swapped"), ()),
                        };
                    }
                    if let Some(f) = w.get("from") {
                        close(done.from.0, &f["x"], &what);
                        close(done.from.1, &f["y"], &what);
                        close(done.to.0, &w["to"]["x"], &what);
                        close(done.to.1, &w["to"]["y"], &what);
                    }
                    d = done.drawing;
                    if let Some(p) = done.piece {
                        active = Some(p);
                    }
                }
            }
        }
        assert_eq!(serde_json::to_value(&d).unwrap(), want["drawing"], "{name}: the drawing as saved");
        let f = Shape::drawn(&d);
        check_shape(&f, &want["drawn"], &format!("{name}"));
        let f1 = f.derivative();
        check_shape(&f1, &want["d1"], &format!("{name}, derivative"));
        check_shape(&f1.derivative(), &want["d2"], &format!("{name}, second derivative"));
        if let Shape::Drawn(dr) = &f {
            for (i, p) in d.pieces.iter().enumerate() {
                for j in 0..p.points.len() {
                    let (l, r) = dr.slopes_at(i, j);
                    let w = &want["slopes"][i][j];
                    for (have, key) in [(l, "left"), (r, "right")] {
                        match have {
                            Some(v) => close(v, &w[key], &format!("{name} slope {key} at piece {i} point {j}")),
                            None => assert!(w[key].is_null(), "{name} slope {key} at piece {i} point {j}"),
                        }
                    }
                }
            }
        }
    }
    for w in expected["numbers"].as_array().unwrap() {
        let t = w["t"].as_str().unwrap();
        let got: Vec<f64> = numbers_in(t).iter().map(|n| n.0).collect();
        let want: Vec<f64> = w["n"].as_array().unwrap().iter().map(|n| n["value"].as_f64().unwrap()).collect();
        assert_eq!(got, want, "numbers in {t}");
        assert_eq!(set_number(t, 0, -1.25), w["set"].as_str().unwrap());
        assert_eq!(set_number(t, 1, 4.0), w["set2"].as_str().unwrap());
    }
    let taken: Vec<Vec<String>> = vec![vec![], vec!["f".into()], vec!["f".into(), "g".into(), "h".into()], "fghpqrsuvw".chars().map(|c| c.to_string()).collect()];
    for (t, w) in taken.iter().zip(expected["names"].as_array().unwrap()) {
        assert_eq!(next_name(t), w.as_str().unwrap());
    }
}
