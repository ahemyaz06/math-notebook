//! TikZ and pgfplots graphs in a .tex file, as graphs to explore: a port of 0.8.2.2's tex.js
//! (axisGraph, tikzPlotGraph, formulaGraph, tikzBlocks, pgfToPlain).
//!
//! - pgfplots: each \addplot {formula} is a function (pgfplots measures sin in degrees, so
//!   sin(deg(x)) is the sine of x radians); \addplot coordinates are straight pieces or marks;
//!   a plot on part of the axis is that function on that part; dots, dashed lines and shaded
//!   areas are said too.
//! - TikZ: \draw plot (\x, {formula}) pieces become one graph whose formula is not shown (as on
//!   paper); straight paths with axes are a graph of straight pieces; anything else is a drawing.

use crate::equation::{latex_to_plain, parse_plain, plain_to_latex};
use crate::graph::{Function, make_graph_in};
use crate::teximport::{group_of, split_top};
use regex::Regex;
use serde_json::{Value, json};
use std::collections::HashMap;

/// What a graph block needs from the file: its styles, and a place for notes.
pub struct TikzCtx<'a> {
    pub notes: &'a mut Vec<String>,
    pub styles: &'a HashMap<String, String>,
}

fn re(p: &str) -> &'static Regex {
    crate::re(p)
}
fn js(v: f64) -> String {
    crate::draw::js(v)
}
fn precision(v: f64, digits: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let mag = v.abs().log10().floor() as i32;
    let k = 10f64.powi(digits - 1 - mag);
    let r = (v * k).round() / k;
    if r == 0.0 { 0.0 } else { r }
}
/// A number in LaTeX that is to be read back: twelve digits.
fn fmt(v: f64) -> String {
    js(precision(v, 12))
}
/// A number said: six digits.
fn spoken(v: f64) -> String {
    js(precision(v, 6)).replacen('-', "minus ", 1)
}
/// A drawn end close to a whole number is that number: plots stop a little short of a dot.
fn snap(v: f64) -> f64 {
    if (v - v.round()).abs() <= 0.06 { v.round() } else { v }
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * (1.0 + a.abs())
}

/// A number as TikZ writes one: 2, -0.5, .5, pi, -pi, 2*pi, pi/2.
pub fn tikz_number(v: &str) -> Option<f64> {
    let s: String = v.chars().filter(|c| !matches!(c, '{' | '}') && !c.is_whitespace()).collect();
    if s.is_empty() {
        return None;
    }
    if re(r"^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$").is_match(&s) {
        return s.parse().ok();
    }
    let c = re(r"^(-?)(\d*\.?\d*)\*?(pi)?(?:/(\d*\.?\d+))?$").captures(&s)?;
    let digits = c.get(2).map_or("", |m| m.as_str());
    if digits.is_empty() && c.get(3).is_none() {
        return None;
    }
    let n: f64 = if digits.is_empty() { 1.0 } else { digits.parse().ok()? };
    let d: f64 = c.get(4).map_or(Some(1.0), |m| m.as_str().parse().ok())?;
    Some(if c[1].is_empty() { 1.0 } else { -1.0 } * n * if c.get(3).is_some() { std::f64::consts::PI } else { 1.0 } / d)
}

// ---------- pgfplots maths -> plain text ----------

/// The call that is the whole of `source` (after a head that `head` matches): its argument.
fn full_call(source: &str, head: &Regex) -> Option<String> {
    let text = source.trim();
    let m = head.find(text)?;
    if !text[m.end()..].starts_with('(') {
        return None;
    }
    let (arg, end) = group_of(text, m.end(), '(', ')').ok()??;
    (end == text.len()).then_some(arg)
}

const PGF_TRIG: [&str; 7] = ["sin", "cos", "tan", "sec", "csc", "cosec", "cot"];

fn rewrite_calls(source: &str) -> Result<String, String> {
    let calls = re(r"[A-Za-z][A-Za-z0-9_]*\s*\(");
    let mut out = String::new();
    let (mut pos, mut search) = (0, 0);
    while let Some(m) = calls.find_at(source, search) {
        let paren = m.end() - 1;
        let Some((arg, end)) = group_of(source, paren, '(', ')')? else {
            search = paren;
            continue;
        };
        let name = source[m.start()..paren].trim();
        out.push_str(&source[pos..m.start()]);
        out.push_str(&rewrite(name, &arg)?);
        pos = end;
        search = end;
    }
    out.push_str(&source[pos..]);
    Ok(out)
}

fn rewrite(name: &str, arg: &str) -> Result<String, String> {
    if PGF_TRIG.contains(&name) {
        let radians = full_call(arg, &re(r"^deg\s*")).or_else(|| re(r"^(.*\S)\s+r\s*$").captures(arg).map(|c| c[1].to_string()));
        let trig = if name == "cosec" { "csc" } else { name };
        return Ok(match radians {
            Some(r) => format!("{trig}({})", rewrite_calls(&r)?),
            None => format!("{trig}(({})*pi/180)", rewrite_calls(arg)?),
        });
    }
    if name == "rad" {
        if let Some(inv) = re(r"^(asin|acos|atan)\b").captures(arg.trim()).map(|c| c[1].to_string())
            && let Some(inner) = full_call(arg, &re(r"^(asin|acos|atan)\s*"))
        {
            return Ok(format!("{inv}({})", rewrite_calls(&inner)?));
        }
        return Ok(format!("(({})*pi/180)", rewrite_calls(arg)?));
    }
    if ["asin", "acos", "atan"].contains(&name) {
        return Ok(format!("({name}({})*180/pi)", rewrite_calls(arg)?));
    }
    if name == "log10" || name == "log" {
        return Ok(format!("{}({})", if name == "log10" { "log" } else { "ln" }, rewrite_calls(arg)?));
    }
    if name == "pow" {
        let parts = split_top(arg, ",");
        if parts.len() == 2 {
            return Ok(format!("({})^({})", rewrite_calls(&parts[0])?, rewrite_calls(&parts[1])?));
        }
    }
    Ok(format!("{name}({})", rewrite_calls(arg)?))
}

/// pgfplots maths -> plain text the graphs understand.
pub fn pgf_to_plain(expr: &str) -> Result<String, String> {
    // (\x) is how TikZ files keep a negative x safe; written out it is just x.
    let s = re(r"(^|[^A-Za-z])\(\s*\\x\s*\)").replace_all(expr, "${1}x").to_string();
    let s = re(r"\\x\b").replace_all(&s, "x").to_string();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    // In pgfplots maths 1e-9 is always a number in scientific notation.
    let sci = re(r"(^|[^A-Za-z\d.])(\d*\.?\d+)[eE]([+-]?\d+)");
    let mut out = String::new();
    let mut pos = 0;
    for c in sci.captures_iter(&s) {
        let m = c.get(0).unwrap();
        let next = s[m.end()..].chars().next();
        if next.is_some_and(|ch| ch.is_ascii_digit() || ch == '.') {
            continue;
        }
        out.push_str(&s[pos..m.start()]);
        out.push_str(&format!("{}({}*10^({}))", &c[1], &c[2], &c[3]));
        pos = m.end();
    }
    out.push_str(&s[pos..]);
    rewrite_calls(&out)
}

fn latex_of_plain(plain: &str) -> Result<String, String> {
    parse_plain(plain).map_err(|e| e.0)?; // a mistake, in words
    plain_to_latex(plain).map_err(|e| e.0)
}

fn key_values(opts: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for part in split_top(opts, ",") {
        let mut it = part.splitn(2, '=');
        let k = it.next().unwrap_or("").trim().to_string();
        if !k.is_empty() {
            out.insert(k, it.next().unwrap_or("").trim().to_string());
        }
    }
    out
}

/// Options with the file's own styles written out: [holdot] is [color=blue, fill=white, ...].
fn with_styles(opts: &str, ctx: &TikzCtx) -> String {
    let mut out = opts.to_string();
    for _ in 0..3 {
        out = split_top(&out, ",").iter().map(|p| ctx.styles.get(p.trim()).cloned().unwrap_or_else(|| p.clone())).collect::<Vec<_>>().join(",");
    }
    out
}
/// A dot drawn open (white inside) or solid, from its options.
fn is_open(opts: &str) -> bool {
    re(r"fill\s*=\s*(white|none)|mark\s*=\s*o\b|mark options\s*=\s*\{[^}]*fill\s*=\s*white|^\s*white\s*(,|$)").is_match(opts)
}
/// Arrowheads (<->, ->, -latex): which ends of the curve go on past the window.
fn arrow_ends(opts: &str) -> (bool, bool) {
    let head = re(r"^\s*arrows\s*=\s*");
    let arrow = re(r"^(\{?[A-Za-z<>|\[\]]*\}?)-(\{?[A-Za-z<>|\[\]]*\}?)$");
    for raw in split_top(opts, ",") {
        let t = head.replace(&raw, "").trim().to_string();
        if let Some(m) = arrow.captures(&t)
            && !t.contains('=')
            && (!m[1].is_empty() || !m[2].is_empty())
        {
            return (!m[1].is_empty(), !m[2].is_empty());
        }
    }
    (false, false)
}
/// The points in a pgfplots axis: (axis cs:-3,0) or (-3,0).
fn axis_points(text: &str) -> Vec<(f64, f64)> {
    re(r"\(\s*(?:axis\s+cs\s*:)?\s*([^,()]+?)\s*,\s*([^,()]+?)\s*\)")
        .captures_iter(text)
        .filter_map(|p| Some((tikz_number(&p[1])?, tikz_number(&p[2])?)))
        .collect()
}
/// A straight line drawn in a graph: a dashed vertical line is how a page shows an asymptote.
fn line_words(pts: &[(f64, f64)], dashed: bool) -> String {
    let kind = if dashed { "dashed " } else { "" };
    if pts.len() == 2 && close(pts[0].0, pts[1].0) {
        return format!("{kind}vertical line at x = {}", spoken(pts[0].0));
    }
    if pts.len() == 2 && close(pts[0].1, pts[1].1) {
        return format!("{kind}horizontal line at y = {}", spoken(pts[0].1));
    }
    format!("{kind}line through {}", pts.iter().map(|p| format!("{}, {}", spoken(p.0), spoken(p.1))).collect::<Vec<_>>().join("; then "))
}

struct Shade {
    between: bool,
    lo: Option<f64>,
    hi: Option<f64>,
}
/// A shaded area (how a page shows an integral), in words.
fn shade_words(shades: &[Shade]) -> String {
    if shades.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = shades
        .iter()
        .map(|s| {
            let range = match (s.lo, s.hi) {
                (Some(a), Some(b)) => format!(" from x = {} to {}", spoken(a), spoken(b)),
                _ => String::new(),
            };
            format!("the area {}{range}", if s.between { "between the two curves" } else { "under the curve" })
        })
        .collect();
    format!(" Shaded: {}.", parts.join("; "))
}

/// Everything a \draw / \filldraw / \fill / \path / \node command says, up to its ;
struct Draw {
    command: String,
    opts: String,
    rest: String,
}
fn draw_commands(body: &str) -> Vec<Draw> {
    let mut out = Vec::new();
    let cmd = re(r"\\(draw|filldraw|fill|path|node)\b");
    let mut search = 0;
    while let Some(m) = cmd.captures_at(body, search) {
        let whole = m.get(0).unwrap();
        let mut depth = 0i32;
        let mut i = whole.end();
        let b = body.as_bytes();
        while i < b.len() {
            match b[i] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                b';' if depth <= 0 => break,
                _ => {}
            }
            i += 1;
        }
        let text = &body[whole.end()..i.min(body.len())];
        let (opts, rest) = match re(r"^\s*\[([^\]]*)\]").captures(text) {
            Some(o) => (o[1].to_string(), text[o.get(0).unwrap().end()..].to_string()),
            None => (String::new(), text.to_string()),
        };
        out.push(Draw { command: m[1].to_string(), opts, rest });
        search = (i + 1).min(body.len());
        if search >= body.len() {
            break;
        }
    }
    out
}

/// The height of a function at x, or the height it comes to (a hole): (defined or hole, y).
fn limit_at(f: &Function, x: f64) -> (bool, f64) {
    let y = f.y(x);
    if y.is_finite() {
        return (true, y);
    }
    match (f.side_limit(x, -1.0), f.side_limit(x, 1.0)) {
        (Some(a), Some(b)) if (a - b).abs() < 1e-4 * (1.0 + a.abs()) => (true, a),
        _ => (false, f64::NAN),
    }
}

fn dot(kind: &str, x: f64, y: f64) -> Value {
    json!({"kind": kind, "coordinate": [x, y]})
}
fn dot_xy(d: &Value) -> (f64, f64) {
    (d["coordinate"][0].as_f64().unwrap_or(f64::NAN), d["coordinate"][1].as_f64().unwrap_or(f64::NAN))
}
fn record_value(rec: crate::graph::GraphRecord) -> Value {
    serde_json::to_value(rec).unwrap()
}

// ---------- pgfplots ----------

struct Source {
    text: String,
    domain: [f64; 2],
    arrows: (bool, bool),
}

fn axis_graph(axis_opts: &str, body: &str, ctx: &mut TikzCtx) -> Option<Value> {
    let axis = key_values(axis_opts);
    let num = |v: Option<&String>| v.and_then(|s| tikz_number(s));
    let mut sources: Vec<Source> = Vec::new();
    let mut points: Vec<Value> = Vec::new();
    let mut curves: Vec<Value> = Vec::new();
    let mut lines: Vec<(Vec<(f64, f64)>, bool)> = Vec::new();
    let mut shades: Vec<Shade> = Vec::new();
    // name path=f: which plot it is (and whether it is a plot of 0), for fill between
    let mut named: HashMap<String, (bool, usize, bool)> = HashMap::new();
    let domain_of = |t: &str| -> Option<[f64; 2]> {
        let d: Vec<Option<f64>> = t.split(':').map(tikz_number).collect();
        if d.len() == 2 && d.iter().all(|v| v.is_some()) { Some([d[0].unwrap(), d[1].unwrap()]) } else { None }
    };
    let domain: Option<Vec<Option<f64>>> = axis.get("domain").map(|d| d.split(':').map(tikz_number).collect());
    let addplot = re(r"\\addplot\+?\s*(\[[^\]]*\])?\s*");
    let mut search = 0;
    while let Some(m) = addplot.captures_at(body, search) {
        let whole = m.get(0).unwrap();
        search = whole.end().max(search + 1);
        let raw = with_styles(m.get(1).map_or("", |o| &o.as_str()[1..o.as_str().len() - 1]), ctx);
        let opts = key_values(&raw);
        let rest = &body[whole.end()..];
        if rest.starts_with("coordinates") {
            let Ok(Some((g, end))) = group_of(rest, "coordinates".len(), '{', '}') else { continue };
            let mut pts: Vec<(f64, f64)> =
                re(r"\(\s*([^,()]+)\s*,\s*([^()]+?)\s*\)").captures_iter(&g).filter_map(|p| Some((tikz_number(&p[1])?, tikz_number(&p[2])?))).collect();
            let dashed = raw.contains("dash");
            if raw.contains("only marks") || pts.len() == 1 {
                for p in &pts {
                    points.push(dot(if is_open(&raw) { "open dot" } else { "solid dot" }, p.0, p.1));
                }
            } else if pts.len() == 2 && (dashed || close(pts[0].0, pts[1].0)) {
                lines.push((pts, dashed));
            } else if pts.len() >= 2 {
                pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                curves.push(json!({"kind": "line", "color": opts.get("color").cloned().unwrap_or_default(), "label": format!("line through {} points", pts.len()), "corners": pts.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>()}));
            }
            search = whole.end() + end;
            continue;
        }
        if re(r"^(table|file|gnuplot|\()").is_match(rest) {
            ctx.notes.push("A pgfplots plot from a table, a file or with parametric coordinates was not read.".into());
            continue;
        }
        // \addplot fill between[of=f and g, soft clip={domain=0:1}]: the area between two named plots.
        if let Some(between) = re(r"^fill\s+between\s*(\[[^\]]*(?:\{[^}]*\}[^\]]*)*\])?").captures(rest) {
            let o = key_values(between.get(1).map_or("", |b| &b.as_str()[1..b.as_str().len() - 1]));
            let clip = re(r"domain\s*=\s*([^,}\]]+)").captures(o.get("soft clip").map_or("", |s| s.as_str())).and_then(|c| domain_of(&c[1]));
            let of: Vec<String> = re(r"\s+and\s+").split(o.get("of").map_or("", |s| s.as_str())).map(|s| s.trim().to_string()).collect();
            // Between a curve and a plot of 0 (the x-axis) is the area under the curve.
            let axis_line = of.iter().any(|n| named.get(n).is_some_and(|v| v.0));
            shades.push(Shade { between: !axis_line, lo: clip.map(|c| c[0]), hi: clip.map(|c| c[1]) });
            for n in &of {
                if let Some(v) = named.get_mut(n)
                    && v.0
                {
                    v.2 = true;
                }
            }
            search = whole.end() + between.get(0).unwrap().end();
            continue;
        }
        if !rest.starts_with('{') {
            continue;
        }
        let Ok(Some((g, end))) = group_of(rest, 0, '{', '}') else { continue };
        search = whole.end() + end;
        let plot_domain: Option<Vec<Option<f64>>> = opts.get("domain").map(|d| d.split(':').map(tikz_number).collect()).or_else(|| domain.clone());
        // \addplot[fill=...] {x^2} \closedcycle: the area under the curve over its domain.
        let fill = opts.get("fill");
        let filled = re(r"^\s*\\closedcycle").is_match(&rest[end..]) || fill.is_some_and(|f| !f.is_empty() && f != "none" && !f.contains("white"));
        if filled {
            let pd = plot_domain.clone().unwrap_or_default();
            shades.push(Shade { between: false, lo: pd.first().copied().flatten(), hi: pd.get(1).copied().flatten() });
            // The same curve drawn again in full is the graph; the filled part only marks the area.
            if body.matches(&format!("{{{g}}}")).count() >= 2 {
                continue;
            }
        }
        match pgf_to_plain(&g).and_then(|p| latex_of_plain(&p)) {
            Ok(latex) => {
                if let Some(n) = opts.get("name path") {
                    named.insert(n.clone(), (re(r"^\s*0\s*$").is_match(&g), sources.len(), false));
                }
                // pgfplots draws a plot over its domain, or the axis's, or -5 to 5.
                let own = match &plot_domain {
                    Some(d) if d.len() == 2 && d.iter().all(|v| v.is_some()) => [d[0].unwrap(), d[1].unwrap()],
                    _ => [-5.0, 5.0],
                };
                sources.push(Source { text: latex, domain: [own[0].min(own[1]), own[0].max(own[1])], arrows: arrow_ends(&raw) });
            }
            Err(e) => ctx.notes.push(format!("A plotted function could not be read: {g} ({e})")),
        }
    }
    // Dots, dashed lines and other straight lines drawn with TikZ inside the axis.
    let mut unread = 0;
    for d in draw_commands(body) {
        let raw = with_styles(&d.opts, ctx);
        let pts = axis_points(&d.rest);
        if pts.is_empty() {
            if d.command != "node" && d.command != "path" {
                unread += 1;
            }
            continue;
        }
        if re(r"\bcircle\b").is_match(&d.rest) && d.command != "node" {
            // \fill[white, draw=blue] (axis cs:-3,0) circle[radius=3pt] is open; \fill[blue] is solid; \draw alone is open.
            let open = if d.command == "fill" { re(r"^\s*white\s*(,|$)|fill\s*=\s*white").is_match(&raw) } else { is_open(&raw) || (d.command == "draw" && !raw.contains("fill")) };
            points.push(dot(if open { "open dot" } else { "solid dot" }, pts[0].0, pts[0].1));
            continue;
        }
        if d.command == "node" || re(r"\bnode\b").is_match(&d.rest) {
            let content = re(r"\{([^{}]*(?:\{[^{}]*\}[^{}]*)*)\}\s*$").captures(&d.rest).map(|c| c[1].to_string()).unwrap_or_default();
            let kind = if re(r"\\circ\b|\\ocircle").is_match(&content) {
                Some("open dot")
            } else if content.contains("bullet") {
                Some("solid dot")
            } else if raw.contains("circle") && content.trim().is_empty() {
                Some(if is_open(&raw) || !raw.contains("fill") { "open dot" } else { "solid dot" })
            } else {
                None
            };
            if let Some(k) = kind {
                points.push(dot(k, pts[0].0, pts[0].1));
            }
            continue; // otherwise a label
        }
        if pts.len() >= 2 && d.rest.contains("--") {
            lines.push((pts, re(r"dash|dotted").is_match(&raw)));
            continue;
        }
        unread += 1;
    }
    if unread > 0 {
        ctx.notes.push(format!(
            "{unread} {} drawn inside a pgfplots graph could not be read; check the graph against the page.",
            if unread == 1 { "thing" } else { "things" }
        ));
    }
    let x = [num(axis.get("xmin")), num(axis.get("xmax"))];
    let y = [num(axis.get("ymin")), num(axis.get("ymax"))];
    // Without xmin and xmax the axis is as wide as what is plotted.
    let widest = (!sources.is_empty()).then(|| {
        [sources.iter().map(|s| s.domain[0]).fold(f64::INFINITY, f64::min), sources.iter().map(|s| s.domain[1]).fold(f64::NEG_INFINITY, f64::max)]
    });
    let xr: Option<[f64; 2]> = match (x[0], x[1]) {
        (Some(a), Some(b)) if a < b => Some([a, b]),
        _ => match &domain {
            Some(d) if d.len() == 2 && d.iter().all(|v| v.is_some()) => Some([d[0].unwrap(), d[1].unwrap()]),
            _ => widest,
        },
    };
    let yr: Option<[f64; 2]> = match (y[0], y[1]) {
        (Some(a), Some(b)) if a < b => Some([a, b]),
        _ => None,
    };
    // A plot of 0 named only for fill between is the x-axis, not a function to describe.
    let drop: Vec<usize> = named.values().filter(|n| n.2).map(|n| n.1).collect();
    // A plot drawn on only part of the axis is that function on that part. An arrowhead means
    // the curve goes on past that end; an open dot drawn at an end leaves that point out.
    let kept: Vec<String> = sources
        .iter()
        .enumerate()
        .filter(|(i, _)| !drop.contains(i))
        .map(|(_, src)| {
            let end = |v: f64, left: bool| -> Option<&'static str> {
                let arrow = if left { src.arrows.0 } else { src.arrows.1 };
                let at_edge = match xr {
                    None => true,
                    Some(r) => {
                        if left {
                            v <= r[0] + 1e-9
                        } else {
                            v >= r[1] - 1e-9
                        }
                    }
                };
                if arrow || at_edge {
                    return None;
                }
                let yv = Function::from_latex(&src.text).map(|f| f.y(v)).unwrap_or(f64::NAN);
                let d = points.iter().find(|p| {
                    let (px, py) = dot_xy(p);
                    close(px, v) && (py - yv).abs() < 0.05 * (1.0 + yv.abs())
                });
                Some(if d.is_some_and(|d| d["kind"] == "open dot") { "<" } else { "\\le" })
            };
            let (lo, hi) = (end(src.domain[0], true), end(src.domain[1], false));
            if lo.is_none() && hi.is_none() {
                return src.text.clone();
            }
            let condition = format!(
                "{}x{}",
                lo.map(|o| format!("{} {o} ", fmt(src.domain[0]))).unwrap_or_default(),
                hi.map(|o| format!(" {o} {}", fmt(src.domain[1]))).unwrap_or_default()
            );
            format!("f(x) = \\begin{{cases}} {} & {condition} \\end{{cases}}", src.text)
        })
        .collect();
    if kept.is_empty() && curves.is_empty() && points.is_empty() && lines.is_empty() {
        return None;
    }
    let mut graph = if !kept.is_empty() {
        match make_graph_in(&kept, 0, xr, yr) {
            Ok(r) => record_value(r),
            Err(e) => {
                ctx.notes.push(format!("A plotted function could not be read: {e}"));
                return None;
            }
        }
    } else {
        let mut words: Vec<String> = curves.iter().map(|c| c["label"].as_str().unwrap_or("").to_string()).collect();
        words.extend(lines.iter().map(|(p, d)| line_words(p, *d)));
        let mut summary = words.join("; ");
        if !points.is_empty() {
            summary += &format!(
                "{}{} marked {}",
                if !curves.is_empty() || !lines.is_empty() { "; " } else { "" },
                points.len(),
                if points.len() == 1 { "point" } else { "points" }
            );
        }
        summary.push('.');
        let mut cs = summary.chars();
        let summary = match cs.next() {
            Some(c) => c.to_uppercase().collect::<String>() + cs.as_str(),
            None => summary,
        };
        json!({"summary": summary, "span": {"x": xr.unwrap_or([-5.0, 5.0]), "y": yr.unwrap_or([-5.0, 5.0])}, "functions": [], "points": []})
    };
    // A plot simply stops at the end of its domain: pgfplots draws no dot there.
    let own_points: Vec<String> = graph["points"].as_array().cloned().unwrap_or_default().iter().filter_map(|p| p["label"].as_str().map(String::from)).collect();
    let mut summary = graph["summary"].as_str().unwrap_or("").to_string();
    for label in own_points {
        summary = summary.replacen(&format!("; {label}"), "", 1).replacen(&format!(": {label}; "), ": ", 1).replacen(&format!(": {label}."), ".", 1);
    }
    let mut all_curves = graph["curves"].as_array().cloned().unwrap_or_default();
    all_curves.extend(curves);
    graph["curves"] = json!(all_curves);
    if !points.is_empty() && !kept.is_empty() {
        summary += &format!(
            " Marked: {}.",
            points
                .iter()
                .map(|p| {
                    let (px, py) = dot_xy(p);
                    format!("{} at {}, {}", p["kind"].as_str().unwrap_or(""), spoken(px), spoken(py))
                })
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    if !lines.is_empty() && !kept.is_empty() {
        summary += &format!(" Also drawn: {}.", lines.iter().map(|(p, d)| line_words(p, *d)).collect::<Vec<_>>().join("; "));
    }
    summary += &shade_words(&shades);
    graph["summary"] = json!(summary);
    graph["points"] = json!(points);
    Some(graph)
}

// ---------- TikZ drawings of functions ----------

const NUM: &str = r"(-?\d*\.?\d+)";
fn point_re() -> String {
    format!(r"\(\s*{NUM}\s*,\s*{NUM}\s*\)")
}
fn pt_of(c: &regex::Captures, i: usize) -> (f64, f64) {
    (c[i].parse().unwrap_or(f64::NAN), c[i + 1].parse().unwrap_or(f64::NAN))
}

struct Plot {
    expr: String,
    lo: f64,
    hi: f64,
    left: bool,
    right: bool,
    label: Option<String>,
}

fn tikz_plot_graph(body: &str, ctx: &mut TikzCtx) -> Option<Value> {
    let p = point_re();
    let mut plots: Vec<Plot> = Vec::new();
    let mut polylines: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut dots: Vec<Value> = Vec::new();
    let mut shades: Vec<(Shade, String)> = Vec::new();
    let (mut x, mut y, mut clip): (Option<[f64; 2]>, Option<[f64; 2]>, Option<[f64; 4]>) = (None, None, None);
    let plot_re = re(r"plot\s*(\[([^\]]*)\])?\s*\(\s*\{?\s*\\([A-Za-z]+)\s*\}?\s*,");
    for d in draw_commands(body) {
        let dashed = re(r"dash|dot|help lines|gr[ae]y|very thin").is_match(&d.opts);
        // A plot of a formula.
        if let Some(plot) = plot_re.captures(&d.rest)
            && d.command != "node"
        {
            let after = plot.get(0).unwrap().end();
            let Ok(Some((g, gend))) = group_of(&d.rest, after, '{', '}') else { continue };
            let mut opts = key_values(&d.opts);
            opts.extend(key_values(plot.get(2).map_or("", |m| m.as_str())));
            let variable = opts.get("variable").cloned().unwrap_or_else(|| "\\x".into()).trim_start_matches('\\').to_string();
            if variable != plot[3] {
                ctx.notes.push("A TikZ plot of a curve given by two formulas (parametric) was not read.".into());
                continue;
            }
            let domain: Vec<Option<f64>> = opts.get("domain").map_or("-5:5", |s| s.as_str()).split(':').map(tikz_number).collect();
            if domain.len() != 2 || domain.iter().any(|v| v.is_none()) {
                continue;
            }
            let (a, b) = (domain[0].unwrap(), domain[1].unwrap());
            let expr = crate::re(&format!(r"\\{}\b", regex::escape(&variable))).replace_all(&g, "\\x").to_string();
            let label = re(r"^\s*\)\s*node\s*(\[[^\]]*\])?\s*\{\s*\$([^$]*)\$\s*\}").captures(&d.rest[gend..]).map(|c| c[2].to_string());
            // \fill (0,0) -- plot (\x, {\x^2}) -- (2,0) -- cycle: a shaded area under the curve.
            let fill_opt = re(r"(^|,)\s*fill\b").find_iter(&d.opts).any(|m| !re(r"^\s*=\s*white").is_match(&d.opts[m.end()..]));
            if (d.command == "fill" || fill_opt) && re(r"--\s*cycle").is_match(&d.rest) {
                shades.push((Shade { between: false, lo: Some(a.min(b)), hi: Some(a.max(b)) }, expr.clone()));
                if d.command == "fill" {
                    continue;
                }
            }
            plots.push(Plot {
                expr,
                lo: a.min(b),
                hi: a.max(b),
                left: re(r"<-|latex-|stealth-").is_match(&d.opts),
                right: re(r"->|-latex|-stealth").is_match(&d.opts),
                label,
            });
            continue;
        }
        // Points listed with plot coordinates {(0,0) (1,1)}.
        if let Some(c) = re(r"plot\s*(\[[^\]]*\])?\s*coordinates\s*\{([^}]*)\}").captures(&d.rest) {
            polylines.push(crate::re(&p).captures_iter(&c[2]).map(|m| pt_of(&m, 1)).collect());
            continue;
        }
        // plot ({cos(\x r)}, {sin(\x r)}): x is a formula too, so this is not a function of x.
        if re(r"plot\s*(\[[^\]]*\])?\s*\(\s*\{").is_match(&d.rest) && d.command != "node" {
            ctx.notes.push("A TikZ plot of a curve given by two formulas (parametric) was not read.".into());
            continue;
        }
        // A straight path (a) -- (b) -- (c).
        if let Some(line) = crate::re(&format!(r"^\s*{p}((?:\s*--\s*{p})+)")).find(&d.rest)
            && d.command != "node"
        {
            let pts: Vec<(f64, f64)> = crate::re(&p).captures_iter(&d.rest[..line.end()]).map(|m| pt_of(&m, 1)).collect();
            if dashed {
                continue;
            }
            let horizontal = pts.iter().all(|q| q.1 == 0.0);
            let vertical = pts.iter().all(|q| q.0 == 0.0);
            if pts.len() == 2 && horizontal {
                x = Some([pts[0].0.min(pts[1].0), pts[0].0.max(pts[1].0)]);
                continue;
            }
            if pts.len() == 2 && vertical {
                y = Some([pts[0].1.min(pts[1].1), pts[0].1.max(pts[1].1)]);
                continue;
            }
            // A graph goes left to right; anything that turns back (a box, an arrow) is a drawing.
            let up = pts.windows(2).all(|w| w[1].0 > w[0].0);
            let down = pts.windows(2).all(|w| w[1].0 < w[0].0);
            if up || down {
                polylines.push(pts);
            }
            continue;
        }
        // Dots.
        let at = crate::re(&format!(r"at\s*{p}\s*\{{([^}}]*)\}}"))
            .captures(&d.rest)
            .or_else(|| crate::re(&format!(r"^\s*{p}\s*node\s*(?:\[[^\]]*\])?\s*\{{([^}}]*)\}}")).captures(&d.rest));
        if let Some(at) = at
            && (d.command == "node" || d.rest.contains("node"))
        {
            let content = at[3].to_string();
            let circle = d.opts.contains("circle") && content.trim().is_empty();
            let kind = if re(r"\\circ\b|\\ocircle").is_match(&content) {
                Some("open dot")
            } else if content.contains("bullet") {
                Some("solid dot")
            } else if circle {
                Some(if re(r"fill\s*=\s*white").is_match(&d.opts) || !d.opts.contains("fill") { "open dot" } else { "solid dot" })
            } else {
                None
            };
            if let Some(k) = kind {
                let (px, py) = pt_of(&at, 1);
                dots.push(dot(k, px, py));
            }
            continue;
        }
        if let Some(round) = crate::re(&format!(r"^\s*{p}\s*circle")).captures(&d.rest) {
            let open = re(r"fill\s*=\s*white").is_match(&d.opts) || (d.command == "draw" && !d.opts.contains("fill"));
            let (px, py) = pt_of(&round, 1);
            dots.push(dot(if open { "open dot" } else { "solid dot" }, px, py));
            continue;
        }
        if let Some(rect) = crate::re(&format!(r"^\s*{p}\s*rectangle\s*{p}")).captures(&d.rest)
            && format!("{}{}", d.opts, d.command).contains("clip")
        {
            let (a, b) = pt_of(&rect, 1);
            let (c, e) = pt_of(&rect, 3);
            clip = Some([a, b, c, e]);
        }
    }
    for m in crate::re(&format!(r"\\clip\s*{p}\s*rectangle\s*{p}")).captures_iter(body) {
        let (a, b) = pt_of(&m, 1);
        let (c, e) = pt_of(&m, 3);
        clip = Some([a, b, c, e]);
    }
    if let Some(c) = clip {
        x = x.or(Some([c[0].min(c[2]), c[0].max(c[2])]));
        y = y.or(Some([c[1].min(c[3]), c[1].max(c[3])]));
    }
    // Only filled, never drawn: the shaded area's edge is the curve.
    if plots.is_empty() {
        plots.extend(shades.iter().map(|(s, e)| Plot { expr: e.clone(), lo: s.lo.unwrap(), hi: s.hi.unwrap(), left: false, right: false, label: None }));
    }
    if plots.is_empty() && polylines.is_empty() {
        return None;
    }
    // Straight lines alone are a graph only with axes: a box and an arrow are a drawing.
    if plots.is_empty() && x.is_none() && y.is_none() {
        return None;
    }
    let mut graph = if plots.is_empty() {
        json!({"summary": "", "span": null, "curves": [], "points": []})
    } else {
        match formula_graph(&plots, &dots, x, y) {
            Ok(g) => g,
            Err(e) => {
                ctx.notes.push(format!("A function drawn with TikZ could not be read: {} ({e})", plots.iter().map(|p| p.expr.clone()).collect::<Vec<_>>().join("; ")));
                return None;
            }
        }
    };
    // Straight pieces side by side are one function with a break between them; pieces that
    // overlap in x are separate lines.
    let mut sorted: Vec<Vec<(f64, f64)>> = polylines
        .iter()
        .map(|pts| {
            let mut v = pts.clone();
            v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            v
        })
        .collect();
    sorted.sort_by(|a, b| a[0].0.partial_cmp(&b[0].0).unwrap());
    let side_by_side = sorted.windows(2).all(|w| w[1][0].0 >= w[0].last().unwrap().0 - 1e-9);
    let mut curves = graph["curves"].as_array().cloned().unwrap_or_default();
    let xy = |v: &[(f64, f64)]| v.iter().map(|q| json!([q.0, q.1])).collect::<Vec<_>>();
    if side_by_side && sorted.len() > 1 {
        let mut corners: Vec<Value> = Vec::new();
        for (k, pts) in sorted.iter().enumerate() {
            if k > 0 {
                corners.push(Value::Null);
            }
            corners.extend(xy(pts));
        }
        curves.push(json!({"kind": "line", "label": "the graph", "color": "", "corners": corners}));
    } else {
        for pts in &sorted {
            curves.push(json!({"kind": "line", "label": if sorted.len() > 1 { "a line" } else { "the graph" }, "color": "", "corners": xy(pts)}));
        }
    }
    graph["curves"] = json!(curves);
    let pt = |q: (f64, f64)| format!("{}, {}", spoken(q.0), spoken(q.1));
    let mut summary = graph["summary"].as_str().unwrap_or("").to_string();
    if plots.is_empty() {
        let all: Vec<(f64, f64)> = polylines.iter().flatten().copied().collect();
        let pad = |lo: f64, hi: f64| [(lo - 1.0).floor(), (hi + 1.0).ceil()];
        let minx = all.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
        let maxx = all.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
        let miny = all.iter().map(|q| q.1).fold(0.0, f64::min);
        let maxy = all.iter().map(|q| q.1).fold(0.0, f64::max);
        let span = json!({"x": x.unwrap_or(pad(minx, maxx)), "y": y.unwrap_or(pad(miny, maxy))});
        graph["points"] = json!(dots);
        let sx = [span["x"][0].as_f64().unwrap(), span["x"][1].as_f64().unwrap()];
        let sy = [span["y"][0].as_f64().unwrap(), span["y"][1].as_f64().unwrap()];
        graph["span"] = span;
        summary = format!(
            "{}.{} Shown for x from {} to {} and y from {} to {}.",
            sorted.iter().map(|pts| format!("Straight pieces through {}", pts.iter().map(|q| pt(*q)).collect::<Vec<_>>().join("; then "))).collect::<Vec<_>>().join(". "),
            if dots.is_empty() {
                String::new()
            } else {
                format!(" Dots: {}.", dots.iter().map(|d| format!("{} at {}", d["kind"].as_str().unwrap_or(""), pt(dot_xy(d)))).collect::<Vec<_>>().join("; "))
            },
            spoken(sx[0]),
            spoken(sx[1]),
            spoken(sy[0]),
            spoken(sy[1])
        );
    } else if !polylines.is_empty() {
        summary += &format!(
            " Also straight pieces through {}.",
            polylines.iter().map(|pts| pts.iter().map(|q| pt(*q)).collect::<Vec<_>>().join("; then ")).collect::<Vec<_>>().join(". And ")
        );
    }
    summary += &shade_words(&shades.into_iter().map(|s| s.0).collect::<Vec<_>>());
    graph["summary"] = json!(summary);
    Some(graph)
}

struct Piece {
    plain: String,
    latex: String,
    f: Function,
    lo: f64,
    hi: f64,
    label: Option<String>,
}

/// Plots of formulas, with their dots, as one function. The formula is not kept: the printed
/// page shows only the drawing, so the graph holds the curve, its points and dots (as a student
/// copy whose formula is hidden).
fn formula_graph(plots: &[Plot], dots: &[Value], x: Option<[f64; 2]>, y: Option<[f64; 2]>) -> Result<Value, String> {
    let mut all: Vec<Piece> = Vec::new();
    for p in plots {
        let plain = pgf_to_plain(&p.expr)?;
        let latex = latex_of_plain(&plain)?;
        let f = Function::from_latex(&latex)?;
        all.push(Piece {
            plain,
            latex,
            f,
            lo: if p.left { f64::NEG_INFINITY } else { snap(p.lo) },
            hi: if p.right { f64::INFINITY } else { snap(p.hi) },
            label: p.label.clone(),
        });
    }
    all.sort_by(|a, b| a.lo.partial_cmp(&b.lo).unwrap());
    // Plots side by side are the pieces of one function; plots of different formulas over the
    // same x are different functions, told apart by their labels when the page has them.
    let overlap = |a: &Piece, b: &Piece| a.hi.min(b.hi) - a.lo.max(b.lo) > 1e-6;
    let mut groups: Vec<(Option<String>, Vec<usize>)> = Vec::new();
    for (i, p) in all.iter().enumerate() {
        let mut g = p.label.as_ref().and_then(|l| groups.iter().position(|q| q.0.as_ref() == Some(l)));
        if g.is_none() {
            g = groups.iter().position(|q| (p.label.is_none() || q.0.is_none()) && q.1.iter().all(|&r| all[r].plain == p.plain || !overlap(&all[r], p)));
        }
        let gi = match g {
            Some(gi) => gi,
            None => {
                groups.push((None, vec![]));
                groups.len() - 1
            }
        };
        groups[gi].1.push(i);
        if groups[gi].0.is_none() {
            groups[gi].0 = p.label.clone();
        }
    }
    let several = groups.len() > 1;
    struct Built {
        pieces: Vec<(f64, f64, usize)>,
        latex: String,
        spoken: String,
    }
    let any_f = all.iter().any(|p| p.label.as_ref().is_some_and(|l| re(r"f\s*\(\s*x\s*\)").is_match(l)));
    let mut built: Vec<Built> = Vec::new();
    for (k, (label, members)) in groups.iter().enumerate() {
        let mut pieces: Vec<(f64, f64, usize)> = members.iter().map(|&i| (all[i].lo, all[i].hi, i)).collect();
        // One formula drawn in parts (left and right of an asymptote) is one function.
        if pieces.len() > 1 && pieces.iter().all(|p| all[p.2].plain == all[pieces[0].2].plain) {
            let hi = pieces.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
            pieces = vec![(pieces[0].0, hi, pieces[0].2)];
        }
        // Each end belongs to its piece when a solid dot sits there (or nothing marks it open
        // and no earlier piece already has that x); an open dot leaves it out.
        let owns_end = |i: usize, b: f64, earlier: bool| -> bool {
            let (ok, v) = limit_at(&all[i].f, b);
            let at = |kind: &str| {
                dots.iter().any(|d| {
                    let (dx, dy) = dot_xy(d);
                    d["kind"] == kind && close(dx, b) && ok && (dy - v).abs() < 0.05 * (1.0 + v.abs())
                })
            };
            if at("open dot") {
                return false;
            }
            if at("solid dot") {
                return true;
            }
            !earlier
        };
        let rows: Vec<Option<String>> = pieces
            .iter()
            .enumerate()
            .map(|(n, &(lo, hi, i))| {
                let before = pieces[..n].iter().any(|q| close(q.1, lo) && owns_end(q.2, lo, false));
                let l = if lo.is_finite() { format!("{} {} ", fmt(lo), if owns_end(i, lo, before) { "\\le" } else { "<" }) } else { String::new() };
                let h = if hi.is_finite() { format!(" {} {}", if owns_end(i, hi, false) { "\\le" } else { "<" }, fmt(hi)) } else { String::new() };
                (!l.is_empty() || !h.is_empty()).then(|| format!("{} & {l}x{h}", all[i].latex))
            })
            .collect();
        // The page's own name for the curve: f(x), g(x), or a label such as $h$.
        let letter = label.as_ref().and_then(|l| re(r"^\s*([A-Za-z])\s*(\(\s*x\s*\))?\s*$").captures(l).map(|c| c[1].to_string()));
        let name = if several {
            letter.as_ref().map(|l| format!("{l}(x)")).unwrap_or_else(|| "y".into())
        } else if any_f {
            "f(x)".into()
        } else {
            "y".into()
        };
        let latex = if rows.iter().all(|r| r.is_none()) && pieces.len() == 1 {
            format!("{name} = {}", all[pieces[0].2].latex)
        } else {
            let body: Vec<String> = pieces.iter().zip(&rows).map(|(p, r)| r.clone().unwrap_or_else(|| format!("{} & \\text{{otherwise}}", all[p.2].latex))).collect();
            format!("{name} = \\begin{{cases}} {} \\end{{cases}}", body.join(" \\\\ "))
        };
        let spoken_name = match (&letter, label) {
            (Some(l), _) => format!("{l}(x)"),
            (None, Some(l)) => latex_to_plain(l),
            _ => format!("Function {}", k + 1),
        };
        built.push(Built { pieces, latex, spoken: spoken_name });
    }
    let full = make_graph_in(&built.iter().map(|b| b.latex.clone()).collect::<Vec<_>>(), 0, x, y)?;
    let mut full = record_value(full);
    // Where the drawing simply stops (a domain end with nothing drawn there) there is no dot:
    // the curve's start or end is said instead. Dots stay where they are drawn, and where two
    // pieces of the same function meet (a jump).
    let shared = |pieces: &[(f64, f64, usize)], b: f64| pieces.iter().any(|p| close(p.1, b)) && pieces.iter().any(|p| close(p.0, b));
    let drawn = |pt: &Value| {
        let (px, py) = dot_xy(pt);
        dots.iter().any(|d| {
            let (dx, dy) = dot_xy(d);
            d["kind"] == pt["kind"] && close(dx, px) && (dy - py).abs() < 0.05
        })
    };
    let points = full["points"].as_array().cloned().unwrap_or_default();
    let (dropped, mut kept): (Vec<Value>, Vec<Value>) = points.into_iter().partition(|pt| {
        let owner = pt["function"].as_u64().unwrap_or(0) as usize;
        !(drawn(pt) || shared(&built[owner.min(built.len() - 1)].pieces, dot_xy(pt).0))
    });
    // Dots drawn in the picture that the pieces' own ends did not already make, each with the
    // function it sits on.
    let extra: Vec<Value> = dots
        .iter()
        .filter(|d| {
            let (dx, dy) = dot_xy(d);
            !kept.iter().any(|p| {
                let (px, py) = dot_xy(p);
                p["kind"] == d["kind"] && close(px, dx) && (py - dy).abs() < 0.05
            })
        })
        .cloned()
        .collect();
    let owner = |d: &Value| -> usize {
        let (dx, dy) = dot_xy(d);
        built
            .iter()
            .position(|b| {
                b.pieces.iter().any(|p| {
                    let (ok, v) = limit_at(&all[p.2].f, dx);
                    ok && (v - dy).abs() < 0.05 * (1.0 + v.abs())
                })
            })
            .unwrap_or(0)
    };
    let coord = |d: &Value| {
        let (a, b) = dot_xy(d);
        format!("{}, {}", js(a), js(b))
    };
    for d in &extra {
        let mut e = d.clone();
        e["function"] = json!(owner(d));
        e["label"] = json!(format!("{} at {}", d["kind"].as_str().unwrap_or(""), coord(d)));
        kept.push(e);
    }
    full["points"] = json!(kept);
    full["student"] = json!({
        "hideFormula": true, "hide": [], "drawn": true,
        "note": if several { "Drawn on the page; their formulas are not shown, as on paper." } else { "Drawn on the page; its formula is not shown, as on paper." },
    });
    if several {
        full["student"]["names"] = json!(built.iter().map(|b| b.spoken.clone()).collect::<Vec<_>>());
    }
    let mut graph = crate::teacher::student_graph(&full);
    let mut summary = graph["summary"].as_str().unwrap_or("").to_string();
    for pt in &dropped {
        let label = pt["label"].as_str().unwrap_or("");
        summary = summary.replacen(&format!("; {label}"), "", 1).replacen(&format!(": {label}; "), ": ", 1);
    }
    if !extra.is_empty() {
        summary += &format!(" Also drawn: {}.", extra.iter().map(|d| format!("{} at {}", d["kind"].as_str().unwrap_or(""), coord(d))).collect::<Vec<_>>().join("; "));
    }
    graph["summary"] = json!(summary);
    Ok(graph)
}

/// A tikzpicture as blocks: its graphs, an empty grid to draw on, or a note.
pub enum TikzBlock {
    Graph(Value),
    Paragraph(String),
    Note(String),
}

pub fn tikz_blocks(body: &str, ctx: &mut TikzCtx) -> Vec<TikzBlock> {
    // A box placed on the page itself ([remember picture, overlay]) is page furniture.
    if re(r"^\s*\[[^\]]*\b(remember picture|overlay)\b").is_match(body) {
        return vec![];
    }
    let axes: Vec<(usize, String)> = re(r"\\begin\{(axis|semilogyaxis|semilogxaxis|loglogaxis)\}").captures_iter(body).map(|c| (c.get(0).unwrap().end(), c[1].to_string())).collect();
    if axes.is_empty() {
        return match tikz_plot_graph(body, ctx) {
            Some(g) => vec![TikzBlock::Graph(g)],
            None => vec![TikzBlock::Note("A TikZ drawing (not a pgfplots graph), so it was not read.".into())],
        };
    }
    let mut out = Vec::new();
    for (start, name) in axes {
        let opt = group_of(body, start, '[', ']').ok().flatten();
        let from = opt.as_ref().map_or(start, |o| o.1);
        let Ok((end, _)) = crate::teximport::environment_end(body, from, &name) else {
            out.push(TikzBlock::Note("A pgfplots graph with nothing that could be read.".into()));
            continue;
        };
        let inside = &body[from..end];
        let opts = opt.as_ref().map_or("", |o| o.0.as_str());
        if let Some(g) = axis_graph(opts, inside, ctx) {
            out.push(TikzBlock::Graph(g));
            continue;
        }
        // An axis with nothing drawn on it is a grid to sketch on.
        let o = key_values(opts);
        let range = |a: &str, b: &str| match (o.get(a).and_then(|v| tikz_number(v)), o.get(b).and_then(|v| tikz_number(v))) {
            (Some(p), Some(q)) => Some(format!("{} to {}", spoken(p), spoken(q))),
            _ => None,
        };
        if !re(r"\\(addplot|draw|fill|node|filldraw)\b").is_match(inside) {
            let xs = range("xmin", "xmax").map(|r| format!(", x from {r}")).unwrap_or_default();
            let ys = range("ymin", "ymax").map(|r| format!(", y from {r}")).unwrap_or_default();
            out.push(TikzBlock::Paragraph(format!("An empty grid to draw on{xs}{ys}.")));
        } else {
            out.push(TikzBlock::Note("A pgfplots graph with nothing that could be read.".into()));
        }
    }
    out
}

/// TikZ and pgfplots styles a file defines (\tikzset{holdot/.style={fill=white, ...}}).
pub fn tikz_styles(src: &str) -> HashMap<String, String> {
    let mut styles = HashMap::new();
    let style = re(r"([A-Za-z][\w ]*?)\s*/\.style\s*=\s*\{");
    let mut search = 0;
    while let Some(m) = style.captures_at(src, search) {
        let whole = m.get(0).unwrap();
        search = whole.end();
        if let Ok(Some((g, end))) = group_of(src, whole.end() - 1, '{', '}') {
            styles.insert(m[1].trim().to_string(), g);
            search = end;
        }
    }
    styles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pgfplots_maths_in_plain_text() {
        assert_eq!(pgf_to_plain("sin(deg(\\x))").unwrap(), "sin(x)");
        assert_eq!(pgf_to_plain("sin(\\x)").unwrap(), "sin((x)*pi/180)", "pgfplots measures sin in degrees");
        assert_eq!(pgf_to_plain("ln(x) + log10(x)").unwrap(), "ln(x) + log(x)");
        assert_eq!(pgf_to_plain("pow(x, 2) - 1e-3").unwrap(), "(x)^( 2) - (1*10^(-3))", "as the old pgfToPlain writes it");
        assert_eq!(tikz_number("-pi/2"), Some(-std::f64::consts::FRAC_PI_2));
        assert_eq!(tikz_number("2*pi"), Some(2.0 * std::f64::consts::PI));
        assert_eq!(tikz_number(".5"), Some(0.5));
        assert_eq!(tikz_number("inf"), None);
    }
}
