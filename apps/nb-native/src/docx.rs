//! Save as Word document (.docx). Every equation becomes a real
//! Word equation (OMML, see omml.rs), so Word, NVDA and MathCAT read it as maths. No Word needed.
//! The file is a plain ZIP (stored, not compressed), written here.

use crate::doc::{AtomKind, Document};
use crate::omml::latex_to_omml;

#[derive(Clone, Debug, PartialEq)]
enum Run {
    Text { text: String, bold: bool, italic: bool, underline: bool },
    Latex(String),
    LineBreak,
}

enum Block {
    Heading(u8, Vec<Run>),
    Paragraph(Vec<Run>),
    Equation(String),
    PageBreak,
    List { ordered: bool, items: Vec<(usize, Vec<Run>)>, start: usize },
    Table { rows: Vec<Vec<Vec<Run>>>, header: bool },
    /// A graph: its picture over its description.
    Graph(crate::graphpic::Exported),
}

fn esc(s: &str) -> String {
    s.chars()
        .filter(|&c| !matches!(c as u32, 0..=8 | 0x0b | 0x0c | 0x0e..=0x1f | 0xfffe | 0xffff))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The inline content of chars a..b as runs.
fn runs(doc: &Document, a: usize, b: usize) -> Vec<Run> {
    let chars: Vec<char> = doc.text.chars().collect();
    let mut out: Vec<Run> = Vec::new();
    let mut p = a;
    while p < b {
        if let Some(atom) = doc.atoms.iter().find(|x| x.start == p) {
            match &atom.kind {
                AtomKind::Equation { latex, .. } => out.push(Run::Latex(latex.clone())),
                AtomKind::Break => out.push(Run::LineBreak),
                AtomKind::PageBreak | AtomKind::Raw(_) => {}
                AtomKind::Locked => out.push(Run::Text { text: chars[atom.start..atom.end().min(b)].iter().collect(), bold: false, italic: false, underline: false }),
            }
            p = atom.end().max(p + 1);
            continue;
        }
        let has = |tags: &[&str]| doc.marks.iter().any(|m| m.start <= p && p < m.end && tags.contains(&m.tag.as_str()));
        let (bold, italic, underline) = (has(&["strong", "b"]), has(&["em", "i"]), has(&["u"]));
        let c = if chars[p] == '\u{a0}' { ' ' } else { chars[p] };
        match out.last_mut() {
            Some(Run::Text { text, bold: b0, italic: i0, underline: u0 }) if *b0 == bold && *i0 == italic && *u0 == underline => text.push(c),
            _ => out.push(Run::Text { text: c.to_string(), bold, italic, underline }),
        }
        p += 1;
    }
    while matches!(out.last(), Some(Run::LineBreak)) {
        out.pop();
    }
    out
}

fn blocks(doc: &Document, graphs: &[(String, serde_json::Value)]) -> Vec<Block> {
    let mut out = Vec::new();
    let starts = doc.line_starts();
    let n = doc.char_count();
    let range = |l: usize| (starts[l], starts.get(l + 1).map(|x| x - 1).unwrap_or(n));
    let mut line = 0;
    while line < doc.blocks.len() {
        let b = &doc.blocks[line];
        let (s, e) = range(line);
        if let Some(row) = &b.row {
            let id = row.table_id;
            let header = row.cells.first().is_some_and(|c| c.0 == "th");
            let mut rows = Vec::new();
            while line < doc.blocks.len() && doc.blocks[line].row.as_ref().is_some_and(|r| r.table_id == id) {
                let (s, e) = range(line);
                let chars: Vec<char> = doc.text.chars().collect();
                let mut cells = Vec::new();
                let mut cs = s;
                loop {
                    let ce = (cs..e).find(|&i| chars[i] == '\t').unwrap_or(e);
                    cells.push(runs(doc, cs, ce));
                    if ce >= e {
                        break;
                    }
                    cs = ce + 1;
                }
                rows.push(cells);
                line += 1;
            }
            out.push(Block::Table { rows, header });
            continue;
        }
        if let Some(first) = b.lists.first() {
            let id = first.id;
            let ordered = first.ordered;
            let start = first.attrs.iter().find(|(k, _)| k == "start").and_then(|(_, v)| v.parse().ok()).unwrap_or(1);
            let mut items = Vec::new();
            while line < doc.blocks.len() && doc.blocks[line].lists.first().is_some_and(|l| l.id == id) {
                let (s, e) = range(line);
                items.push((doc.blocks[line].lists.len() - 1, runs(doc, s, e)));
                line += 1;
            }
            out.push(Block::List { ordered, items, start });
            continue;
        }
        if b.tag == "hr" {
            out.push(Block::PageBreak);
        } else if let Some(id) = b.attr("data-graph-id") {
            let text: String = doc.text.chars().skip(s).take(e - s).collect();
            out.push(Block::Graph(crate::graphpic::exported(id, &text, graphs)));
        } else if let Some(level) = b.heading_level() {
            out.push(Block::Heading(level, runs(doc, s, e)));
        } else {
            let eqs: Vec<_> = doc.atoms.iter().filter(|a| a.start >= s && a.end() <= e && matches!(a.kind, AtomKind::Equation { .. })).collect();
            let text: String = doc.text.chars().skip(s).take(e - s).collect();
            let only = eqs.len() == 1 && text.trim().chars().count() == eqs[0].len;
            match (only, eqs.first().map(|a| &a.kind)) {
                (true, Some(AtomKind::Equation { latex, display, .. })) if b.has_class("eq-line") || *display => out.push(Block::Equation(latex.clone())),
                _ => out.push(Block::Paragraph(runs(doc, s, e))),
            }
        }
        line += 1;
    }
    out
}

fn text_run(text: &str, bold: bool, italic: bool, underline: bool) -> String {
    let props = format!(
        "{}{}{}",
        if bold { "<w:b/><w:bCs/>" } else { "" },
        if italic { "<w:i/><w:iCs/>" } else { "" },
        if underline { "<w:u w:val=\"single\"/>" } else { "" }
    );
    let mut out = String::new();
    let mut part = String::new();
    let flush = |part: &mut String, out: &mut String| {
        if !part.is_empty() {
            out.push_str(&format!(
                "<w:r>{}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
                if props.is_empty() { String::new() } else { format!("<w:rPr>{props}</w:rPr>") },
                esc(part)
            ));
            part.clear();
        }
    };
    for c in text.chars() {
        if c == '\t' || c == '\n' {
            flush(&mut part, &mut out);
            out.push_str(&format!(
                "<w:r>{}{}</w:r>",
                if props.is_empty() { String::new() } else { format!("<w:rPr>{props}</w:rPr>") },
                if c == '\t' { "<w:tab/>" } else { "<w:br/>" }
            ));
        } else {
            part.push(c);
        }
    }
    flush(&mut part, &mut out);
    out
}

fn runs_xml(runs: &[Run], problems: &mut Vec<String>) -> String {
    runs.iter()
        .map(|r| match r {
            Run::LineBreak => "<w:r><w:br/></w:r>".to_string(),
            Run::Latex(l) => latex_to_omml(l, false).unwrap_or_else(|e| {
                problems.push(format!("{l}: {e}"));
                text_run(l, false, false, false)
            }),
            Run::Text { text, bold, italic, underline } => text_run(text, *bold, *italic, *underline),
        })
        .collect()
}

fn paragraph(style: Option<&str>, body: &str, extra: &str) -> String {
    let ppr = if style.is_some() || !extra.is_empty() {
        format!("<w:pPr>{}{extra}</w:pPr>", style.map(|s| format!("<w:pStyle w:val=\"{s}\"/>")).unwrap_or_default())
    } else {
        String::new()
    };
    format!("<w:p>{ppr}{body}</w:p>")
}

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

fn styles() -> String {
    let headings: Vec<String> = (1..=6)
        .map(|n| {
            let sz = [36, 30, 26, 24, 24, 24][n - 1];
            format!(
                "<w:style w:type=\"paragraph\" w:styleId=\"Heading{n}\"><w:name w:val=\"heading {n}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"9\"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before=\"{}\" w:after=\"120\"/><w:outlineLvl w:val=\"{}\"/></w:pPr><w:rPr><w:b/><w:bCs/><w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/></w:rPr></w:style>",
                if n == 1 { 360 } else { 240 },
                n - 1
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:styles {NS}>\n<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"24\"/><w:szCs w:val=\"24\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault>\n<w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\n<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\n{}\n<w:style w:type=\"paragraph\" w:styleId=\"ListParagraph\"><w:name w:val=\"List Paragraph\"/><w:basedOn w:val=\"Normal\"/><w:uiPriority w:val=\"34\"/><w:qFormat/><w:pPr><w:ind w:left=\"720\"/><w:contextualSpacing/></w:pPr></w:style>\n<w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\"><w:name w:val=\"Normal Table\"/><w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>\n<w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/><w:basedOn w:val=\"TableNormal\"/><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr><w:tblPr><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/></w:tblBorders></w:tblPr></w:style>\n</w:styles>",
        headings.join("\n")
    )
}

fn numbering(lists: &[(usize, bool, usize, usize)]) -> String {
    let levels = |ordered: bool| -> String {
        (0..9)
            .map(|l| {
                let format = if ordered { ["decimal", "lowerLetter", "lowerRoman"][l % 3] } else { "bullet" };
                let text = if ordered { format!("%{}.", l + 1) } else { ["•", "o", "▪"][l % 3].to_string() };
                let font = if l % 3 == 1 { "Courier New" } else { "Calibri" };
                let bullet = if ordered { String::new() } else { format!("<w:rPr><w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\" w:hint=\"default\"/></w:rPr>") };
                format!(
                    "<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr>{bullet}</w:lvl>",
                    720 * (l + 1)
                )
            })
            .collect()
    };
    let nums: Vec<String> = lists
        .iter()
        .map(|&(num, ordered, level, start)| {
            format!(
                "<w:num w:numId=\"{num}\"><w:abstractNumId w:val=\"{}\"/>{}</w:num>",
                if ordered { 1 } else { 0 },
                if ordered { format!("<w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride>") } else { String::new() }
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering {NS}>\n<w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{}</w:abstractNum>\n<w:abstractNum w:abstractNumId=\"1\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{}</w:abstractNum>\n{}\n</w:numbering>",
        levels(false),
        levels(true),
        nums.join("\n")
    )
}

/// Picture number `n`, in line with the text. Marked as decorative (Word's own mark, in "View Alt
/// Text"), so a screen reader goes straight to the description under it.
fn picture_xml(n: usize) -> String {
    // Word measures pictures in EMU: 12700 for each point
    let (w, h) = ((crate::pdfexport::PICTURE.x * 12700.0) as i64, (crate::pdfexport::PICTURE.y * 12700.0) as i64);
    format!(
        "<w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:docPr id=\"{n}\" name=\"Graph {n}\"><a:extLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:ext uri=\"{{C183D7F6-B498-43B3-948B-1728B52AA6E4}}\"><adec:decorative xmlns:adec=\"http://schemas.microsoft.com/office/drawing/2017/decorative\" val=\"1\"/></a:ext></a:extLst></wp:docPr>\
<a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Graph {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"rIdGraph{n}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
    )
}

/// The .docx bytes and the equations that could not become Word equations. `graphs`: the
/// notebook's graphs, drawn above their descriptions.
pub fn make_docx(doc: &Document, graphs: &[(String, serde_json::Value)], title: &str) -> (Vec<u8>, Vec<String>) {
    let mut pictures: Vec<Vec<u8>> = Vec::new();
    let mut maker = None;
    let mut problems = Vec::new();
    let mut lists = Vec::new();
    let mut body = Vec::new();
    for b in blocks(doc, graphs) {
        body.push(match b {
            Block::Heading(level, r) => paragraph(Some(&format!("Heading{}", level.clamp(1, 6))), &runs_xml(&r, &mut problems), ""),
            Block::Graph(g) => {
                let png = g.picture.as_ref().and_then(|p| maker.get_or_insert_with(crate::pdfexport::GraphPng::new).as_ref()?.make(p).ok());
                let mut xml = String::new();
                if let Some(png) = png {
                    pictures.push(png);
                    // (kept on one page with the description under it)
                    xml = paragraph(None, &picture_xml(pictures.len()), "<w:keepNext/><w:spacing w:after=\"60\"/>");
                }
                let words = text_run(&g.name, true, false, false) + &text_run(&format!(" {}", g.words), false, false, false);
                xml + &paragraph(None, &words, "<w:keepLines/>")
            }
            Block::PageBreak => "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>".into(),
            Block::Equation(l) => {
                let x = latex_to_omml(&l, true).unwrap_or_else(|e| {
                    problems.push(format!("{l}: {e}"));
                    text_run(&l, false, false, false)
                });
                paragraph(None, &x, "")
            }
            Block::List { ordered, items, start } => {
                let num = lists.len() + 1;
                lists.push((num, ordered, items.first().map(|i| i.0.min(8)).unwrap_or(0), start));
                items
                    .iter()
                    .map(|(level, r)| {
                        paragraph(Some("ListParagraph"), &runs_xml(r, &mut problems), &format!("<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{num}\"/></w:numPr>", level.min(&8)))
                    })
                    .collect()
            }
            Block::Table { rows, header } => {
                let columns = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
                let grid = format!("<w:tblGrid>{}</w:tblGrid>", "<w:gridCol w:w=\"2000\"/>".repeat(columns));
                let rows_xml: String = rows
                    .iter()
                    .enumerate()
                    .map(|(n, cells)| {
                        let h = n == 0 && header;
                        let cells_xml: String = (0..columns)
                            .map(|k| {
                                let mut r = cells.get(k).cloned().unwrap_or_default();
                                if h {
                                    for x in &mut r {
                                        if let Run::Text { bold, .. } = x {
                                            *bold = true;
                                        }
                                    }
                                }
                                format!("<w:tc><w:tcPr><w:tcW w:w=\"0\" w:type=\"auto\"/></w:tcPr>{}</w:tc>", paragraph(None, &runs_xml(&r, &mut problems), ""))
                            })
                            .collect();
                        format!("<w:tr>{}{cells_xml}</w:tr>", if h { "<w:trPr><w:tblHeader/></w:trPr>" } else { "" })
                    })
                    .collect();
                format!(
                    "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblLook w:val=\"04A0\" w:firstRow=\"{}\" w:lastRow=\"0\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr>{grid}{rows_xml}</w:tbl>{}",
                    if header { 1 } else { 0 },
                    paragraph(None, "", "")
                )
            }
            Block::Paragraph(r) => paragraph(None, &runs_xml(&r, &mut problems), ""),
        });
    }
    let body = if body.is_empty() { paragraph(None, "", "") } else { body.join("\n") };
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document {NS}><w:body>\n{body}\n<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>\n</w:body></w:document>"
    );
    let now = "2026-01-01T00:00:00Z";
    let images: String = (1..=pictures.len())
        .map(|n| format!("<Relationship Id=\"rIdGraph{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/graph{n}.png\"/>"))
        .collect();
    let parts: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>".into()),
        ("_rels/.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>".into()),
        ("word/_rels/document.xml.rels", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>{images}</Relationships>")),
        ("word/document.xml", document),
        ("word/styles.xml", styles()),
        ("word/numbering.xml", numbering(&lists)),
        ("docProps/core.xml", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:language>en-US</dc:language><dcterms:created xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now}</dcterms:modified></cp:coreProperties>", esc(title))),
    ];
    let mut files: Vec<(String, Vec<u8>)> = parts.into_iter().map(|(n, d)| (n.to_string(), d.into_bytes())).collect();
    files.extend(pictures.into_iter().enumerate().map(|(k, png)| (format!("word/media/graph{}.png", k + 1), png)));
    (zip(&files), problems)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, t) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = 0xffffffffu32;
    for &b in bytes {
        c = table[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8);
    }
    c ^ 0xffffffff
}

/// A plain ZIP file (stored). A fixed date (1 Jan 2026) keeps the same document the same bytes.
pub fn zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let (time, date) = (0u16, (((2026 - 1980) << 9) | (1 << 5) | 1) as u16);
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let crc = crc32(data);
        let offset = out.len() as u32;
        let n = name.as_bytes();
        out.extend(0x04034b50u32.to_le_bytes());
        out.extend(20u16.to_le_bytes());
        out.extend(0x0800u16.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(time.to_le_bytes());
        out.extend(date.to_le_bytes());
        out.extend(crc.to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((data.len() as u32).to_le_bytes());
        out.extend((n.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(n);
        out.extend(data);
        central.extend(0x02014b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(0x0800u16.to_le_bytes());
        central.extend(0u16.to_le_bytes());
        central.extend(time.to_le_bytes());
        central.extend(date.to_le_bytes());
        central.extend(crc.to_le_bytes());
        central.extend((data.len() as u32).to_le_bytes());
        central.extend((data.len() as u32).to_le_bytes());
        central.extend((n.len() as u16).to_le_bytes());
        central.extend([0u8; 12]); // extra, comment, disk, internal attrs, external attrs (4)
        central.extend(offset.to_le_bytes());
        central.extend(n);
    }
    let start = out.len() as u32;
    let size = central.len() as u32;
    out.extend(central);
    out.extend(0x06054b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0u8; 2]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_of_known_text() {
        // The standard check value of CRC-32: "123456789" -> CBF43926
        assert_eq!(crc32(b"123456789"), 0xCBF43926);
    }

    #[test]
    fn word_document_has_word_equations() {
        let doc = Document::from_html(r#"<h1>q1</h1><p class="eq-line"><span class="eq" contenteditable="false" data-latex="f(x) = \frac{1}{x^{2}}" data-display="true"></span></p><p>so <strong>bold</strong> and <span class="eq" contenteditable="false" data-latex="x = 0"></span></p><ul><li>a</li><li>b</li></ul>"#);
        let (bytes, problems) = make_docx(&doc, &[], "Test");
        assert!(problems.is_empty(), "{problems:?}");
        let text = String::from_utf8_lossy(&bytes);
        assert!(bytes.starts_with(b"PK\x03\x04"));
        assert!(text.contains("<w:pStyle w:val=\"Heading1\"/>"));
        assert!(text.contains("<m:oMathPara>") && text.contains("<m:f><m:num>"), "a display equation with a fraction");
        assert!(text.contains("<m:sSup>"), "x squared is a superscript");
        assert!(text.contains("<w:b/><w:bCs/>"));
        assert!(text.contains("<w:numId w:val=\"1\"/>"));
    }
}
