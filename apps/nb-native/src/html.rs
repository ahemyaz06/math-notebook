//! A small, forgiving HTML reader and writer for the notebook's own HTML.
//! Notebook files are written by Chromium (innerHTML), so the writer escapes the same way:
//! text gets &amp; &lt; &gt; &nbsp;, attributes get &amp; &quot; &nbsp;.

#[derive(Clone, Debug, PartialEq)]
pub enum HNode {
    Text(String),
    Element(Element),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Element {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<HNode>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    pub fn has_class(&self, class: &str) -> bool {
        self.attr("class").is_some_and(|c| c.split_whitespace().any(|x| x == class))
    }
    pub fn text_content(&self) -> String {
        let mut s = String::new();
        fn walk(n: &[HNode], s: &mut String) {
            for c in n {
                match c {
                    HNode::Text(t) => s.push_str(t),
                    HNode::Element(e) => walk(&e.children, s),
                }
            }
        }
        walk(&self.children, &mut s);
        s
    }
}

const VOID: &[&str] = &["br", "hr", "img", "input", "meta", "link", "col", "wbr", "area", "base", "source"];
/// Elements that close an open <p> (as the HTML parser does).
const CLOSES_P: &[&str] = &["p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "table", "hr", "li"];

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let end = rest[1..].find(|c: char| c == ';' || c == '&' || c.is_whitespace()).map(|e| e + 1);
        if let Some(end) = end
            && rest.as_bytes().get(end) == Some(&b';')
        {
            let name = &rest[1..end];
            let ch = if let Some(num) = name.strip_prefix('#') {
                if let Some(hex) = num.strip_prefix(['x', 'X']) {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).map(|c| c.to_string())
                } else {
                    num.parse::<u32>().ok().and_then(char::from_u32).map(|c| c.to_string())
                }
            } else {
                match name {
                    "amp" => Some("&".into()),
                    "lt" => Some("<".into()),
                    "gt" => Some(">".into()),
                    "quot" => Some("\"".into()),
                    "apos" => Some("'".into()),
                    "nbsp" => Some("\u{a0}".into()),
                    "InvisibleTimes" => Some("\u{2062}".into()),
                    "ApplyFunction" => Some("\u{2061}".into()),
                    "minus" => Some("−".into()),
                    _ => None,
                }
            };
            if let Some(c) = ch {
                out.push_str(&c);
                rest = &rest[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

pub fn escape_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '\u{a0}' => o.push_str("&nbsp;"),
            c => o.push(c),
        }
    }
    o
}

pub fn escape_attr(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '"' => o.push_str("&quot;"),
            '\u{a0}' => o.push_str("&nbsp;"),
            c => o.push(c),
        }
    }
    o
}

pub fn open_tag(tag: &str, attrs: &[(String, String)]) -> String {
    let mut s = format!("<{tag}");
    for (k, v) in attrs {
        s.push_str(&format!(" {k}=\"{}\"", escape_attr(v)));
    }
    s.push('>');
    s
}

/// Parse an HTML fragment into nodes. Comments, <!doctype>, and <script>/<style> contents are dropped.
pub fn parse(src: &str) -> Vec<HNode> {
    let mut stack: Vec<Element> = vec![Element { tag: "#root".into(), ..Default::default() }];
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut text_start = 0;
    let flush_text = |stack: &mut Vec<Element>, a: usize, b: usize| {
        if b > a {
            let t = decode_entities(&src[a..b]);
            let top = stack.last_mut().unwrap();
            if let Some(HNode::Text(prev)) = top.children.last_mut() {
                prev.push_str(&t);
            } else {
                top.children.push(HNode::Text(t));
            }
        }
    };
    let close_to = |stack: &mut Vec<Element>, depth: usize| {
        while stack.len() > depth {
            let e = stack.pop().unwrap();
            stack.last_mut().unwrap().children.push(HNode::Element(e));
        }
    };
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if src[i..].starts_with("<!--") {
            flush_text(&mut stack, text_start, i);
            i = src[i..].find("-->").map(|e| i + e + 3).unwrap_or(bytes.len());
            text_start = i;
            continue;
        }
        if src[i..].starts_with("<!") || src[i..].starts_with("<?") {
            flush_text(&mut stack, text_start, i);
            i = src[i..].find('>').map(|e| i + e + 1).unwrap_or(bytes.len());
            text_start = i;
            continue;
        }
        let closing = bytes.get(i + 1) == Some(&b'/');
        let name_start = i + if closing { 2 } else { 1 };
        let name_len = src[name_start..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == ':')).unwrap_or(0);
        if name_len == 0 {
            i += 1; // a lone '<' is text
            continue;
        }
        flush_text(&mut stack, text_start, i);
        let tag = src[name_start..name_start + name_len].to_ascii_lowercase();
        // attributes
        let mut j = name_start + name_len;
        let mut attrs = Vec::new();
        let mut self_closing = false;
        loop {
            while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                j += 1;
            }
            if j >= bytes.len() {
                break;
            }
            if bytes[j] == b'>' {
                j += 1;
                break;
            }
            if bytes[j] == b'/' {
                self_closing = true;
                j += 1;
                continue;
            }
            let ks = j;
            while j < bytes.len() && !(bytes[j] as char).is_whitespace() && bytes[j] != b'=' && bytes[j] != b'>' && bytes[j] != b'/' {
                j += 1;
            }
            let key = src[ks..j].to_ascii_lowercase();
            while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                j += 1;
            }
            let mut value = String::new();
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && (bytes[j] as char).is_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let q = bytes[j];
                    let vs = j + 1;
                    let ve = src[vs..].find(q as char).map(|e| vs + e).unwrap_or(bytes.len());
                    value = decode_entities(&src[vs..ve]);
                    j = (ve + 1).min(bytes.len());
                } else {
                    let vs = j;
                    while j < bytes.len() && !(bytes[j] as char).is_whitespace() && bytes[j] != b'>' {
                        j += 1;
                    }
                    value = decode_entities(&src[vs..j]);
                }
            }
            if !key.is_empty() {
                attrs.push((key, value));
            }
        }
        i = j;
        text_start = i;
        if closing {
            if let Some(depth) = stack.iter().rposition(|e| e.tag == tag)
                && depth > 0
            {
                close_to(&mut stack, depth);
            }
            continue;
        }
        if tag == "script" || tag == "style" {
            let end = format!("</{tag}");
            i = src[i..].to_ascii_lowercase().find(&end).map(|e| i + e).unwrap_or(bytes.len());
            i = src[i..].find('>').map(|e| i + e + 1).unwrap_or(bytes.len());
            text_start = i;
            continue;
        }
        if CLOSES_P.contains(&tag.as_str())
            && let Some(depth) = stack.iter().rposition(|e| e.tag == "p")
            && !stack[depth..].iter().any(|e| ["div", "li", "td", "th"].contains(&e.tag.as_str()))
        {
            close_to(&mut stack, depth);
        }
        if tag == "li"
            && let Some(depth) = stack.iter().rposition(|e| e.tag == "li")
            && !stack[depth..].iter().any(|e| e.tag == "ul" || e.tag == "ol")
        {
            close_to(&mut stack, depth);
        }
        let el = Element { tag: tag.clone(), attrs, children: Vec::new() };
        if VOID.contains(&tag.as_str()) || self_closing {
            stack.last_mut().unwrap().children.push(HNode::Element(el));
        } else {
            stack.push(el);
        }
    }
    flush_text(&mut stack, text_start, bytes.len());
    close_to(&mut stack, 1);
    stack.pop().unwrap().children
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_notebook_html() {
        let n = parse(r#"<p>a &amp; b&nbsp;</p><p class="eq-line"><span class="eq" contenteditable="false" data-latex="x &lt; 2" data-display="true"></span></p><p><br></p>"#);
        assert_eq!(n.len(), 3);
        let HNode::Element(p) = &n[0] else { panic!() };
        assert_eq!(p.text_content(), "a & b\u{a0}");
        let HNode::Element(p2) = &n[1] else { panic!() };
        let HNode::Element(eq) = &p2.children[0] else { panic!() };
        assert_eq!(eq.attr("data-latex"), Some("x < 2"));
        assert!(p2.has_class("eq-line"));
    }
    #[test]
    fn unclosed_paragraphs_close() {
        let n = parse("<p>one<p>two<ul><li>a<li>b</ul>");
        assert_eq!(n.len(), 3);
    }
}
