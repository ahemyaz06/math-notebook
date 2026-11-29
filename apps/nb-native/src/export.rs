//! Save as web page: the notebook's HTML with each equation as MathML (browsers draw it and
//! NVDA reads it with MathCAT), and each graph line as its description.

use crate::html::{self, HNode, escape_attr, escape_text};
use crate::notebook::Notebook;
use crate::speech::latex_to_mathml;

fn write(nodes: &[HNode], out: &mut String) {
    for n in nodes {
        match n {
            HNode::Text(t) => out.push_str(&escape_text(t)),
            HNode::Element(e) => {
                if e.tag == "span" && e.has_class("eq") {
                    let latex = e.attr("data-latex").unwrap_or("");
                    let display = e.attr("data-display") == Some("true");
                    match latex_to_mathml(latex, display) {
                        Ok(m) => out.push_str(&m),
                        Err(_) => out.push_str(&escape_text(latex)),
                    }
                    continue;
                }
                out.push('<');
                out.push_str(&e.tag);
                for (k, v) in &e.attrs {
                    if k == "contenteditable" {
                        continue;
                    }
                    out.push_str(&format!(" {k}=\"{}\"", escape_attr(v)));
                }
                out.push('>');
                if ["br", "hr", "img"].contains(&e.tag.as_str()) {
                    continue;
                }
                write(&e.children, out);
                out.push_str(&format!("</{}>", e.tag));
            }
        }
    }
}

pub fn web_page(nb: &Notebook) -> String {
    let mut body = String::new();
    write(&html::parse(&nb.doc.to_html()), &mut body);
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{font-family:Segoe UI,sans-serif;max-width:50em;margin:2em auto;line-height:1.5}}\
.graph-line{{font-style:italic}}hr.page-break{{break-after:page}}</style></head><body>\n{body}\n</body></html>\n",
        escape_text(&nb.name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equations_become_mathml() {
        let mut nb = Notebook::new();
        nb.doc = crate::doc::Document::from_html(r#"<p class="eq-line"><span class="eq" contenteditable="false" data-latex="x^{2}" data-display="true"></span></p>"#);
        let page = web_page(&nb);
        assert!(page.contains("<math") && page.contains("<msup>"), "{page}");
        assert!(!page.contains("contenteditable"));
    }
}
