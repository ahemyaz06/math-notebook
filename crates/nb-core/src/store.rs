//! Documents kept by their SHA-256 fingerprint (a hash of the file's bytes, so the same PDF
//! imported twice is stored once): documents/<id>/source.pdf, meta.json and pages/<n>.json.
use crate::pyjson;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub fn documents_dir() -> PathBuf {
    crate::paths::data_dir().join("documents")
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn document_dir(id: &str) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("Unknown document.".into());
    }
    Ok(documents_dir().join(id))
}

fn now() -> String {
    // Local time as Python's time.strftime('%Y-%m-%d %H:%M').
    crate::clock::local_minute()
}

/// Store a PDF once by its fingerprint and return its meta (id, name, pages, opened).
pub fn add_document(pdf_bytes: &[u8], name: &str) -> Result<Value, String> {
    let head = &pdf_bytes[..pdf_bytes.len().min(1024)];
    if !head.windows(5).any(|w| w == b"%PDF-") {
        return Err("This file is not a PDF.".into());
    }
    let id = hex::encode(Sha256::digest(pdf_bytes));
    let folder = document_dir(&id)?;
    std::fs::create_dir_all(folder.join("pages")).map_err(|e| e.to_string())?;
    let source = folder.join("source.pdf");
    if !source.exists() {
        std::fs::write(&source, pdf_bytes).map_err(|e| e.to_string())?;
    }
    let pages = crate::pdf::page_count(pdf_bytes)?;
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty());
    let meta =
        json!({"id": id, "name": base.unwrap_or("document.pdf"), "pages": pages, "opened": now()});
    std::fs::write(folder.join("meta.json"), pyjson::dumps_indent1(&meta))
        .map_err(|e| e.to_string())?;
    Ok(meta)
}

/// Every stored document, the most recently opened first.
pub fn list_documents() -> Vec<Value> {
    let mut out: Vec<Value> = std::fs::read_dir(documents_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("meta.json")).ok())
        .filter_map(|t| serde_json::from_str(&t).ok())
        .collect();
    let key = |m: &Value| {
        m.get("opened")
            .and_then(|o| o.as_str())
            .unwrap_or("")
            .to_string()
    };
    out.sort_by_key(|m| std::cmp::Reverse(key(m))); // stable, like Python's sorted(reverse=True)
    out
}

pub fn load_meta(id: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(document_dir(id)?.join("meta.json")).map_err(|_| {
        "This document is not in the notebook any more. Import the PDF again.".to_string()
    })?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub fn page_path(id: &str, number: usize) -> Result<PathBuf, String> {
    Ok(document_dir(id)?
        .join("pages")
        .join(format!("{number}.json")))
}
