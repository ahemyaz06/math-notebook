//! Save as web page: the notebook's HTML with each equation as MathML (browsers draw it and
//! NVDA reads it with MathCAT), and each graph as its picture and its description.

use crate::html::{self, HNode, escape_attr, escape_text};
use crate::notebook::Notebook;
use crate::pdfexport::GraphPng;
use crate::speech::latex_to_mathml;

/// A graph's picture and its words. The picture has an empty alt, which tells a screen reader to
/// pass it by: the words beside it say the same.
fn write_graph(id: &str, text: &str, nb: &Notebook, maker: &mut Option<GraphPng>, out: &mut String) {
    use base64::Engine as _;
    let g = crate::graphpic::exported(id, text, &nb.graphs);
    let png = g.picture.as_ref().and_then(|p| {
        if maker.is_none() {
            *maker = GraphPng::new();
        }
        maker.as_ref()?.make(p).ok()
    });
    if let Some(png) = png {
        out.push_str(&format!(r#"<p><img alt="" src="data:image/png;base64,{}"></p>"#, base64::engine::general_purpose::STANDARD.encode(png)));
    }
    out.push_str(&format!(r#"<p class="graph-line">{} {}</p>"#, escape_text(&g.name), escape_text(&g.words)));
}

fn write(nodes: &[HNode], nb: &Notebook, maker: &mut Option<GraphPng>, out: &mut String) {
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
                if let Some(id) = e.attr("data-graph-id") {
                    write_graph(id, &e.text_content(), nb, maker, out);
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
                write(&e.children, nb, maker, out);
                out.push_str(&format!("</{}>", e.tag));
            }
        }
    }
}

pub fn web_page(nb: &Notebook) -> String {
    let mut body = String::new();
    write(&html::parse(&nb.doc.to_html()), nb, &mut None, &mut body);
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{font-family:Segoe UI,sans-serif;max-width:50em;margin:2em auto;line-height:1.5}}\
.graph-line{{font-style:italic}}img{{max-width:100%}}hr.page-break{{break-after:page}}</style></head><body>\n{body}\n</body></html>\n",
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
