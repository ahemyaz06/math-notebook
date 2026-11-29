//! The notebook carried inside its own PDF, as a standard PDF file attachment
//! (attachments.py): an exported PDF holds `notebook.mathnb`, so importing it opens the exact
//! document instead of reading the printed page.
use crate::pdf::with_pdfium;

pub const NAME: &str = "notebook.mathnb";

/// The PDF with the notebook attached (replacing an earlier attachment of that name).
pub fn attach(pdf_bytes: &[u8], notebook_text: &str) -> Result<Vec<u8>, String> {
    with_pdfium(|p| {
        let mut doc = p
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| e.to_string())?;
        {
            let atts = doc.attachments_mut();
            for i in (0..atts.len()).rev() {
                if atts.get(i).map(|a| a.name() == NAME).unwrap_or(false) {
                    atts.delete_at_index(i).map_err(|e| e.to_string())?;
                }
            }
            atts.create_attachment_from_bytes(NAME, notebook_text.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        doc.save_to_bytes().map_err(|e| e.to_string())
    })
}

/// The attached notebook (as text), or None. Only a valid Math Notebook file counts.
pub fn read(pdf_bytes: &[u8]) -> Result<Option<String>, String> {
    with_pdfium(|p| {
        let doc = p
            .load_pdf_from_byte_slice(pdf_bytes, None)
            .map_err(|e| e.to_string())?;
        for att in doc.attachments().iter() {
            if att.name() != NAME {
                continue;
            }
            let bytes = att.save_to_bytes().map_err(|e| e.to_string())?;
            let Ok(text) = String::from_utf8(bytes) else {
                return Ok(None);
            };
            return Ok(match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(v) if v.get("format").and_then(|f| f.as_str()) == Some("math-notebook") => {
                    Some(text)
                }
                Ok(_) => continue,
                Err(_) => None,
            });
        }
        Ok(None)
    })
}
