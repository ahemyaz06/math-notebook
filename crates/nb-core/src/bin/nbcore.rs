//! A command-line door into the core, used by compare/ to run Rust and Python on the same input.
//!   nbcore attach <in.pdf> <notebook.mathnb> <out.pdf>
//!   nbcore read-attachment <in.pdf>            (prints the notebook or nothing)
//!   nbcore add <in.pdf> [name]                 (prints meta.json)
//!   nbcore validate <json>                     (prints the clean settings or the refusal)
use nb_core::{attachments, pyjson, settings, store};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result: Result<String, String> = match args.first().map(String::as_str) {
        Some("attach") if args.len() == 4 => (|| {
            let pdf = std::fs::read(&args[1]).map_err(|e| e.to_string())?;
            let nb = std::fs::read_to_string(&args[2]).map_err(|e| e.to_string())?;
            std::fs::write(&args[3], attachments::attach(&pdf, &nb)?).map_err(|e| e.to_string())?;
            Ok(String::new())
        })(),
        Some("read-attachment") if args.len() == 2 => std::fs::read(&args[1])
            .map_err(|e| e.to_string())
            .and_then(|b| attachments::read(&b))
            .map(|o| o.unwrap_or_default()),
        Some("add") if args.len() >= 2 => std::fs::read(&args[1])
            .map_err(|e| e.to_string())
            .and_then(|b| {
                let name = args.get(2).cloned().unwrap_or_else(|| args[1].clone());
                store::add_document(&b, &name).map(|m| pyjson::dumps(&m))
            }),
        Some("validate") if args.len() == 2 => serde_json::from_str(&args[1])
            .map_err(|e| e.to_string())
            .and_then(|v| settings::validate(&v))
            .map(|m| pyjson::dumps(&serde_json::Value::Object(m))),
        Some("render") if args.len() == 3 => {
            nb_core::pipeline::page_image(&args[1], args[2].parse().unwrap_or(0))
                .map(|p| p.display().to_string())
        }
        // speak <list.json>: MathCAT's words for each MathML string in the list
        Some("speak") if args.len() == 2 => std::fs::read_to_string(&args[1]).map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).map_err(|e| e.to_string()))
            .map(|items| serde_json::json!(nb_core::speech::speak(&items).ok()).to_string()),
        // tex-speak <records.json>: for each {latex, display, mathml}, MathCAT's words for the given
        // (Temml) MathML and for math-core's MathML of the same LaTeX
        Some("tex-speak") if args.len() == 2 => std::fs::read_to_string(&args[1]).map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Vec<serde_json::Value>>(&t).map_err(|e| e.to_string()))
            .and_then(|recs| {
                let temml: Vec<String> = recs.iter().map(|r| r["mathml"].as_str().unwrap_or("").to_string()).collect();
                let ours: Vec<Result<String, String>> = recs.iter().map(|r| nb_core::tex::latex_to_mathml(
                    r["latex"].as_str().unwrap_or(""), r["display"].as_bool().unwrap_or(false))).collect();
                let a = nb_core::speech::speak(&temml)?;
                let ok: Vec<String> = ours.iter().map(|o| o.clone().unwrap_or_default()).collect();
                let b = nb_core::speech::speak(&ok)?;
                Ok(serde_json::Value::Array(recs.iter().enumerate().map(|(i, r)| serde_json::json!({
                    "latex": r["latex"], "temml": a[i], "rust": if ours[i].is_ok() { serde_json::json!(b[i]) } else { serde_json::json!(format!("ERROR {}", ours[i].clone().unwrap_err())) },
                    "rust_mathml": ours[i].clone().ok()})).collect()).to_string())
            }),
        // tex <records.json>: the MathML for each {latex, display} ("ERROR" where it cannot be made)
        Some("tex") if args.len() == 2 => std::fs::read_to_string(&args[1]).map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Vec<serde_json::Value>>(&t).map_err(|e| e.to_string()))
            .map(|recs| {
                let t = std::time::Instant::now();
                let out: Vec<String> = recs.iter().map(|r| nb_core::tex::latex_to_mathml(r["latex"].as_str().unwrap_or(""),
                    r["display"].as_bool().unwrap_or(false)).unwrap_or_else(|_| "ERROR".into())).collect();
                eprintln!("rust: {} ms", t.elapsed().as_millis());
                serde_json::json!(out).to_string()
            }),
        // plumb <in.pdf> [page]: the pages' characters and shapes as pdfplumber gives them (JSON)
        Some("plumb") if args.len() >= 2 => std::fs::read(&args[1]).map_err(|e| e.to_string()).and_then(|b| {
            let t = std::time::Instant::now();
            let mut doc = nb_core::plumb::Document::load(&b)?;
            let pages: Vec<usize> = match args.get(2) {
                Some(p) if p.contains(':') => { let (a, z) = p.split_once(':').unwrap(); (a.parse().unwrap_or(0)..z.parse::<usize>().unwrap_or(0).min(doc.page_count())).collect() }
                Some(p) => vec![p.parse().map_err(|_| "page?".to_string())?],
                None => (0..doc.page_count()).collect() };
            let mut out = Vec::new();
            for p in pages { out.push(doc.page(p)?.to_json()); }
            eprintln!("rust: {} ms", t.elapsed().as_millis());
            Ok(serde_json::Value::Array(out).to_string())
        }),
        // read <pdf> [page|a:b]: each page read by the PDF reading rules (JSON, as 0.8.2.2's read_page)
        Some("read") if args.len() >= 2 => std::fs::read(&args[1]).map_err(|e| e.to_string()).and_then(|b| {
            let mut doc = nb_core::plumb::Document::load(&b)?;
            let pages: Vec<usize> = match args.get(2) {
                Some(p) if p.contains(':') => { let (a, z) = p.split_once(':').unwrap(); (a.parse().unwrap_or(0)..z.parse::<usize>().unwrap_or(0).min(doc.page_count())).collect() }
                Some(p) => vec![p.parse().map_err(|_| "page?".to_string())?],
                None => (0..doc.page_count()).collect() };
            let (mut parse, mut read) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
            let mut out = Vec::new();
            for p in pages {
                let t = std::time::Instant::now();
                let page = doc.page(p)?;
                parse += t.elapsed();
                let t = std::time::Instant::now();
                out.push(match nb_core::text_reader::read_page(&page, &[]) {
                    Ok(r) => r.to_json(),
                    Err(e) => serde_json::json!({"error": e}),
                });
                read += t.elapsed();
            }
            eprintln!("rust: parse {} ms, read {} ms", parse.as_millis(), read.as_millis());
            Ok(serde_json::Value::Array(out).to_string())
        }),
        // pages <pdf> [a:b]: the PDF added to the data folder's store, and pages a+1..b read by the
        // page pipeline (records as process_page makes them, not saved; JSON list)
        Some("pages") if args.len() >= 2 => std::fs::read(&args[1]).map_err(|e| e.to_string()).and_then(|b| {
            let name = std::path::Path::new(&args[1]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let meta = nb_core::store::add_document(&b, &name)?;
            let id = meta["id"].as_str().ok_or("no id")?.to_string();
            let count = meta["pages"].as_u64().unwrap_or(0) as usize;
            let (a, z) = match args.get(2).and_then(|p| p.split_once(':')) {
                Some((a, z)) => (a.parse().unwrap_or(0), z.parse::<usize>().unwrap_or(count).min(count)),
                None => (0, count),
            };
            let t = std::time::Instant::now();
            let mut out = Vec::new();
            for n in a + 1..=z {
                out.push(nb_core::pipeline::read_page_record(&id, n, &|_| {}).unwrap_or_else(|e| serde_json::json!({"error": e})));
            }
            eprintln!("rust: {} ms", t.elapsed().as_millis());
            Ok(serde_json::Value::Array(out).to_string())
        }),
        // words <pdf> [a:b]: pdfplumber's page.extract_words() for each page, and
        // page.crop(box).dedupe_chars().extract_words(extra_attrs=['non_stroking_color']) for a
        // box over the middle of the page (JSON; the PDF opened whole, as pdf_inspector opens it)
        Some("words") if args.len() >= 2 => std::fs::read(&args[1]).map_err(|e| e.to_string()).and_then(|b| {
            use nb_core::plumb::words;
            let mut doc = nb_core::plumb::Document::load(&b)?;
            let pages: Vec<usize> = match args.get(2) {
                Some(p) if p.contains(':') => { let (a, z) = p.split_once(':').unwrap(); (a.parse().unwrap_or(0)..z.parse::<usize>().unwrap_or(0).min(doc.page_count())).collect() }
                Some(p) => vec![p.parse().map_err(|_| "page?".to_string())?],
                None => (0..doc.page_count()).collect() };
            let mut out = Vec::new();
            for i in pages {
                let page = doc.page(i)?;
                let d0 = doc.initial_doctop(i)?;
                let chars: Vec<words::WChar> = page.chars.iter().map(|c| words::WChar::of(c, d0)).collect();
                let all: Vec<_> = words::extract_words(&chars, false).iter().map(|w| w.to_json()).collect();
                let (w, h) = (page.width, page.height);
                let bx = [page.bbox[0] + w * 0.1, page.bbox[1] + h * 0.1, page.bbox[0] + w * 0.9, page.bbox[1] + h * 0.6];
                let cropped = match words::crop(&chars, bx, page.bbox) {
                    Ok(c) => serde_json::Value::Array(words::extract_words(&words::dedupe(&c), true).iter().map(|w| w.to_json()).collect()),
                    Err(e) => serde_json::json!({"error": e}),
                };
                out.push(serde_json::json!({"words": all, "cropped": cropped}));
            }
            Ok(serde_json::Value::Array(out).to_string())
        }),
        // inspect <pdf> [a:b]: the figure finder's candidate boxes on each page (JSON)
        Some("inspect") if args.len() >= 2 => std::fs::read(&args[1]).map_err(|e| e.to_string()).and_then(|b| {
            let path = std::path::Path::new(&args[1]);
            let mut doc = nb_core::plumb::Document::load(&b)?;
            let pages: Vec<usize> = match args.get(2) {
                Some(p) if p.contains(':') => { let (a, z) = p.split_once(':').unwrap(); (a.parse().unwrap_or(0)..z.parse::<usize>().unwrap_or(0).min(doc.page_count())).collect() }
                Some(p) => vec![p.parse().map_err(|_| "page?".to_string())?],
                None => (0..doc.page_count()).collect() };
            let t = std::time::Instant::now();
            let mut out = Vec::new();
            for i in pages {
                let page = doc.page(i)?;
                out.push(match nb_core::inspect::inspect_page(path, i, &page) {
                    Ok(c) => serde_json::json!(c),
                    Err(e) => serde_json::json!({"error": e}),
                });
            }
            eprintln!("rust: {} ms", t.elapsed().as_millis());
            Ok(serde_json::Value::Array(out).to_string())
        }),
        // graphs <pdf> [a:b]: for each page, each candidate box of the figure finder read by
        // the exact graph reader (JSON: per page, a list of {"bbox", "result"})
        Some("graphs") if args.len() >= 2 => std::fs::read(&args[1]).map_err(|e| e.to_string()).and_then(|b| {
            use nb_core::plumb::words;
            let path = std::path::Path::new(&args[1]);
            let mut doc = nb_core::plumb::Document::load(&b)?;
            let pages: Vec<usize> = match args.get(2) {
                Some(p) if p.contains(':') => { let (a, z) = p.split_once(':').unwrap(); (a.parse().unwrap_or(0)..z.parse::<usize>().unwrap_or(0).min(doc.page_count())).collect() }
                Some(p) => vec![p.parse().map_err(|_| "page?".to_string())?],
                None => (0..doc.page_count()).collect() };
            let mut out = Vec::new();
            for i in pages {
                let page = doc.page(i)?;
                let d0 = doc.initial_doctop(i)?;
                let chars: Vec<words::WChar> = page.chars.iter().map(|c| words::WChar::of(c, d0)).collect();
                let page_words = words::extract_words(&chars, false);
                let boxes = nb_core::inspect::inspect_page(path, i, &page).unwrap_or_default();
                let found: Vec<serde_json::Value> = boxes.iter().map(|bx| {
                    let r = nb_core::vector_graph::read_vector_graph(&page, &chars, &page_words, *bx)
                        .unwrap_or_else(|e| serde_json::json!({"status": "error", "why": e}));
                    serde_json::json!({"bbox": bx, "result": r})
                }).collect();
                out.push(serde_json::Value::Array(found));
            }
            Ok(serde_json::Value::Array(out).to_string())
        }),
        // resize <jobs.json>: Pillow-exact resizing. Each job {"in", "out", "w", "h", "filter", "gray"}
        // reads a PNG, resizes it (grey first if "gray") and writes the bytes raw to "out".
        Some("resize") if args.len() == 2 => std::fs::read_to_string(&args[1]).map_err(|e| e.to_string()).and_then(|t| {
            use nb_core::pilresize::{Filter, Img, resize};
            let jobs: Vec<serde_json::Value> = serde_json::from_str(&t).map_err(|e| e.to_string())?;
            for j in jobs {
                let img = image::open(j["in"].as_str().unwrap()).map_err(|e| e.to_string())?.into_rgb8();
                let mut im = Img::from_rgb(&img);
                if j["gray"].as_bool() == Some(true) {
                    im = im.to_gray();
                }
                let f = match j["filter"].as_str().unwrap() { "nearest" => Filter::Nearest, "bilinear" => Filter::Bilinear, _ => Filter::Lanczos };
                let out = resize(&im, j["w"].as_u64().unwrap() as usize, j["h"].as_u64().unwrap() as usize, f);
                std::fs::write(j["out"].as_str().unwrap(), &out.data).map_err(|e| e.to_string())?;
            }
            Ok(String::from("ok"))
        }),
        // pictures <list.json>: the picture reader on each PNG in the list (JSON, one result each)
        Some("pictures") if args.len() == 2 => std::fs::read_to_string(&args[1]).map_err(|e| e.to_string()).and_then(|t| {
            use nb_core::graph_reader as gr;
            let files: Vec<String> = serde_json::from_str(&t).map_err(|e| e.to_string())?;
            let dir = gr::engine::models_dir().ok_or("no models")?;
            let models = gr::engine::Models::load(&dir)?;
            let t0 = std::time::Instant::now();
            let mut out = vec![];
            for f in files {
                let r = (|| -> Result<serde_json::Value, String> {
                    let r = gr::read(&models, &gr::open_flat(std::path::Path::new(&f))?)?;
                    Ok(serde_json::json!({"read": r, "notebook": gr::describe::for_notebook(&r)}))
                })();
                out.push(r.unwrap_or_else(|e| serde_json::json!({"error": e})));
            }
            eprintln!("rust: {} ms", t0.elapsed().as_millis());
            Ok(serde_json::Value::Array(out).to_string())
        }),
        // filled <pdf> [a:b]: pages read and saved by process_page, then every waiting picture read
        // by the picture reader (fill_figure); the final page records (JSON list)
        Some("filled") if args.len() >= 2 => std::fs::read(&args[1]).map_err(|e| e.to_string()).and_then(|b| {
            let name = std::path::Path::new(&args[1]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let meta = nb_core::store::add_document(&b, &name)?;
            let id = meta["id"].as_str().ok_or("no id")?.to_string();
            let count = meta["pages"].as_u64().unwrap_or(0) as usize;
            let (a, z) = match args.get(2).and_then(|p| p.split_once(':')) {
                Some((a, z)) => (a.parse().unwrap_or(0), z.parse::<usize>().unwrap_or(count).min(count)),
                None => (0, count),
            };
            let mut out = Vec::new();
            for n in a + 1..=z {
                let rec = nb_core::pipeline::process_page(&id, n, &|_| {})?;
                for f in rec["figures"].as_array().cloned().unwrap_or_default() {
                    if f["pending"].as_bool() == Some(true) {
                        nb_core::pipeline::fill_figure(&id, n, f["line"].as_i64().unwrap_or(-1))?;
                    }
                }
                let path = nb_core::store::page_path(&id, n)?;
                out.push(serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?);
            }
            Ok(serde_json::Value::Array(out).to_string())
        }),
        // spell <texts.json>: the Windows spell checker's mistakes for each text (JSON)
        Some("spell") if args.len() == 2 => std::fs::read_to_string(&args[1]).map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).map_err(|e| e.to_string()))
            .and_then(|texts| nb_core::spelling::check(&texts))
            .map(|r| serde_json::Value::Array(r.iter().map(|l| serde_json::Value::Array(l.iter().map(|m| m.to_json()).collect())).collect()).to_string()),
        _ => Err("usage: nbcore attach|read-attachment|add|validate ...".into()),
    };
    match result {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprint!("{e}");
            ExitCode::from(1)
        }
    }
}
