//! Search across every page read so far of every imported PDF (a feature the Rust version adds:
//! the reader is fast enough to read whole books in the background). A line matches when it holds
//! every word of the query, ignoring case; graph descriptions are searched too.
use crate::store;
use serde_json::{Value, json};

/// One match: the document, the page, the line in the page's text, and that line.
pub fn search(query: &str, limit: usize) -> Vec<Value> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    if words.is_empty() {
        return vec![];
    }
    let matches = |text: &str| {
        let t = text.to_lowercase();
        words.iter().all(|w| t.contains(w.as_str()))
    };
    let mut out = vec![];
    for doc in store::list_documents() {
        let (Some(id), Some(pages)) = (doc["id"].as_str(), doc["pages"].as_u64()) else { continue };
        let name = doc["name"].as_str().unwrap_or("");
        for n in 1..=pages as usize {
            let Ok(path) = store::page_path(id, n) else { continue };
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Ok(page) = serde_json::from_str::<Value>(&text) else { continue };
            for (line, l) in page["markdown"].as_str().unwrap_or("").split('\n').enumerate() {
                if matches(l) {
                    out.push(json!({"id": id, "name": name, "page": n, "line": line, "text": l}));
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
            for f in page["figures"].as_array().into_iter().flatten() {
                if let Some(summary) = f["numbers"]["summary"].as_str().filter(|s| matches(s)) {
                    out.push(json!({"id": id, "name": name, "page": n, "line": f["line"], "text": summary}));
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
    }
    out
}
