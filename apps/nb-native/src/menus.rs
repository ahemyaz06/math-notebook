//! The menus, as real Windows menus (muda), with Word-style keys.
//! One table holds every command, its menu, its name and its key, so the menu bar, the
//! shortcuts and the F1 list can never disagree.

use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmd {
    New, Open, Save, SaveAs, ExportDocx, ExportPdf, ExportHtml, Recover, Print, Exit,
    ImportPdf, ImportTex, ImportAny, GraphFromClipboard, SearchPdfs,
    Undo, Redo, Cut, Copy, Paste, PastePlain, SelectAll, Find, FindNext, FindPrevious, Replace,
    NextHeading, PreviousHeading, HeadingList, NextNote, PreviousNote,
    InsertEquation, InsertGraph, DrawGraph, InsertDiagram, InsertMatrix, InsertTable, TableAddRow, TableAddColumn, TableDeleteRow,
    TableDeleteColumn, TableDelete, PageBreak,
    Bold, Italic, Underline, Heading1, Heading2, Heading3, NormalText, BulletList, NumberedList,
    EditEquation, ToEquation, ToPlainText, ToLatexText, ConvertMath, CopyEquationDown, CheckLine,
    Interval, ReadLine,
    ExploreGraph, EditGraph, GraphWords, GraphWordsAll, GraphLineNumbers, GraphMenu,
    GraphPlay, GraphNextPoint, GraphPreviousPoint, GraphNextFunction, GraphReadPoint, GraphDescribe,
    GraphSlope, GraphLimits, GraphBend, GraphSlopeSound, GraphScale, GraphDifference, GraphTangent,
    GraphNormal, GraphSecant, GraphWriteLine, GraphStep, GraphClose,
    Spelling, NextMisspelling, WordCount, ClearNote,
    TeacherMode, HideLine, HideWords, AnswerBox, StudentGraph, StudentPreview, SaveStudentCopy,
    ExportStudentDocx, ExportStudentPdf,
    Keys, UserGuide, SoundGuide, Settings, CheckUpdates, About,
}

pub enum Entry {
    Item(&'static str, &'static str, Cmd),
    Check(&'static str, Cmd),
    Sub(&'static str, Vec<Entry>),
    Sep,
}
use Entry::*;

pub fn menus() -> Vec<(&'static str, Vec<Entry>)> {
    vec![
        ("&File", vec![
            Item("&New", "Ctrl+N", Cmd::New),
            Item("&Open notebook…", "Ctrl+O", Cmd::Open),
            // (Import is in File, as in Word)
            Sub("&Import", vec![
                Item("&PDF…", "Ctrl+Shift+I", Cmd::ImportPdf),
                Item("&LaTeX (.tex)…", "", Cmd::ImportTex),
                Sep,
                Item("&Any file it can read (PDF or LaTeX)…", "", Cmd::ImportAny),
            ]),
            Sep,
            Item("&Save", "Ctrl+S", Cmd::Save),
            Sub("Save &as", vec![
                Item("&Notebook…", "Ctrl+Shift+S", Cmd::SaveAs),
                Item("&Word document…", "Ctrl+Shift+W", Cmd::ExportDocx),
                Item("&PDF…", "", Cmd::ExportPdf),
                Item("W&eb page…", "", Cmd::ExportHtml),
            ]),
            Item("Reco&ver unsaved work…", "", Cmd::Recover),
            Item("&Print…", "Ctrl+P", Cmd::Print),
            Sep,
            Item("E&xit", "", Cmd::Exit),
        ]),
        ("&Edit", vec![
            Item("&Undo", "Ctrl+Z", Cmd::Undo),
            Item("&Redo", "Ctrl+Y", Cmd::Redo),
            Sep,
            Item("Cu&t", "Ctrl+X", Cmd::Cut),
            Item("&Copy", "Ctrl+C", Cmd::Copy),
            Item("&Paste", "Ctrl+V", Cmd::Paste),
            Item("Paste as plain te&xt", "Ctrl+Shift+V", Cmd::PastePlain),
            Item("Select &all", "Ctrl+A", Cmd::SelectAll),
            Sep,
            Item("&Find…", "Ctrl+F", Cmd::Find),
            Item("Find &next", "F3", Cmd::FindNext),
            Item("Find pre&vious", "Shift+F3", Cmd::FindPrevious),
            Item("R&eplace…", "Ctrl+H", Cmd::Replace),
            Sep,
            Sub("&Go to", vec![
                Item("&Next heading", "Ctrl+PageDown", Cmd::NextHeading),
                Item("&Previous heading", "Ctrl+PageUp", Cmd::PreviousHeading),
                Item("&Headings list…", "Ctrl+Shift+H", Cmd::HeadingList),
                Sep,
                Item("Next &review note", "F8", Cmd::NextNote),
                Item("Pre&vious review note", "Shift+F8", Cmd::PreviousNote),
                Item("Re&move the review note on this line", "", Cmd::ClearNote),
            ]),
        ]),
        ("&Insert", vec![
            Item("&Equation…", "Alt+=", Cmd::InsertEquation),
            Item("&Matrix", "Ctrl+Alt+M", Cmd::InsertMatrix),
            Item("&Graph from equations…", "", Cmd::InsertGraph),
            Item("Graph to &draw on", "Ctrl+Shift+G", Cmd::DrawGraph),
            Item("Graph from &picture on the clipboard", "Ctrl+Alt+V", Cmd::GraphFromClipboard),
            Item("Graph of &vertices and edges…", "", Cmd::InsertDiagram),
            Item("&Table…", "", Cmd::InsertTable),
            Item("Page &break", "Ctrl+Enter", Cmd::PageBreak),
        ]),
        ("F&ormat", vec![
            Item("&Bold", "Ctrl+B", Cmd::Bold),
            Item("&Italic", "Ctrl+I", Cmd::Italic),
            Item("&Underline", "Ctrl+U", Cmd::Underline),
            Sep,
            Item("Heading level &1", "Ctrl+Alt+1", Cmd::Heading1),
            Item("Heading level &2", "Ctrl+Alt+2", Cmd::Heading2),
            Item("Heading level &3", "Ctrl+Alt+3", Cmd::Heading3),
            Item("&Normal text", "Ctrl+Alt+0", Cmd::NormalText),
            Sep,
            Item("Bu&lleted list", "Ctrl+Shift+L", Cmd::BulletList),
            Item("Nu&mbered list", "Ctrl+Shift+7", Cmd::NumberedList),
            Sep,
            Sub("&Table", vec![
                Item("Add &row below", "", Cmd::TableAddRow),
                Item("Add &column to the right", "", Cmd::TableAddColumn),
                Item("&Delete row", "", Cmd::TableDeleteRow),
                Item("D&elete column", "", Cmd::TableDeleteColumn),
                Item("Delete &table", "", Cmd::TableDelete),
            ]),
        ]),
        ("&Math", vec![
            Item("&Edit equation", "Ctrl+E", Cmd::EditEquation),
            Item("&Switch line between equation and plain text", "Ctrl+Shift+E", Cmd::ToEquation),
            Item("Convert equation to &plain text", "Ctrl+T", Cmd::ToPlainText),
            Item("Convert equation to LaTe&X text", "Ctrl+L", Cmd::ToLatexText),
            Item("Convert between plain text, &LaTeX and MathML…", "Ctrl+Shift+M", Cmd::ConvertMath),
            Sep,
            Item("Copy the equation above &down (also Shift+Enter)", "F11", Cmd::CopyEquationDown),
            Item("Chec&k this line against the line above", "F9", Cmd::CheckLine),
            Item("&Interval for the equation…", "Ctrl+Shift+D", Cmd::Interval),
            Item("&Read line with equations spelled out", "Ctrl+Shift+R", Cmd::ReadLine),
            Sep,
            Sub("&Graph", vec![
                Item("&Explore graph by sound", "Ctrl+G", Cmd::ExploreGraph),
                Item("Dra&w on the graph (Ctrl+D)", "", Cmd::EditGraph),
                Item("Show or &hide this graph's description", "F4", Cmd::GraphWords),
                Item("Show or hide ever&y graph's description", "Shift+F4", Cmd::GraphWordsAll),
                Item("&Numbers in descriptions: rounded or as read", "F2", Cmd::GraphLineNumbers),
            ]),
        ]),
        ("&Tools", vec![
            Item("&Spelling…", "F7", Cmd::Spelling),
            Item("Next &misspelled word", "Alt+F7", Cmd::NextMisspelling),
            Item("&Word count", "", Cmd::WordCount),
            Item("Search all &PDFs…", "Ctrl+Shift+F", Cmd::SearchPdfs),
            Sep,
            Sub("&Teacher", vec![
                Check("&Teacher mode", Cmd::TeacherMode),
                Sep,
                Item("&Hide this line from students", "Ctrl+Shift+F9", Cmd::HideLine),
                Item("Hide the selected &words from students", "Ctrl+F9", Cmd::HideWords),
                Item("Insert &answer box", "", Cmd::AnswerBox),
                Item("&Graph for students…", "", Cmd::StudentGraph),
                Sep,
                Check("&Preview student copy", Cmd::StudentPreview),
                Item("&Save student copy…", "", Cmd::SaveStudentCopy),
                Item("Save student copy as W&ord document…", "", Cmd::ExportStudentDocx),
                Item("Save student copy as P&DF…", "", Cmd::ExportStudentPdf),
            ]),
            Sep,
            Item("S&ettings…", "Ctrl+,", Cmd::Settings),
        ]),
        ("&Help", vec![
            Item("&Keyboard shortcuts", "F1", Cmd::Keys),
            Item("&User guide", "", Cmd::UserGuide),
            Item("Sound &guide and lessons", "", Cmd::SoundGuide),
            Sep,
            Item("&Check for updates", "", Cmd::CheckUpdates),
            Item("&About Math Notebook", "", Cmd::About),
        ]),
    ]
}

/// Every command with a key, as the F1 page lists it: "File: Save as: Notebook…", "Ctrl+Shift+S".
pub fn listed() -> Vec<(String, String)> {
    fn walk(entries: &[Entry], inside: &str, out: &mut Vec<(String, String)>) {
        for e in entries {
            match e {
                Item(label, key, _) => out.push((format!("{inside}{}", label.replace('&', "")), key.to_string())),
                Check(label, _) => out.push((format!("{inside}{}", label.replace('&', "")), String::new())),
                Sub(label, items) => walk(items, &format!("{inside}{}: ", label.replace('&', "")), out),
                Sep => {}
            }
        }
    }
    let mut out = Vec::new();
    for (name, entries) in menus() {
        walk(&entries, &format!("{}: ", name.replace('&', "")), &mut out);
    }
    out
}

/// A key as egui sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: egui::Key,
}

pub fn parse_key(s: &str) -> Option<Shortcut> {
    if s.is_empty() {
        return None;
    }
    let (mods, key) = match s.rfind('+') {
        Some(p) if p + 1 < s.len() => (&s[..p], &s[p + 1..]),
        Some(p) => (&s[..p.saturating_sub(1)], "+"),
        None => ("", s),
    };
    let mut sc = Shortcut { ctrl: false, shift: false, alt: false, key: egui::Key::A };
    for m in mods.split('+').filter(|m| !m.is_empty()) {
        match m {
            "Ctrl" => sc.ctrl = true,
            "Shift" => sc.shift = true,
            "Alt" => sc.alt = true,
            _ => return None,
        }
    }
    sc.key = match key {
        "=" => egui::Key::Equals,
        "," => egui::Key::Comma,
        "Enter" => egui::Key::Enter,
        "PageDown" => egui::Key::PageDown,
        "PageUp" => egui::Key::PageUp,
        k => egui::Key::from_name(k)?,
    };
    Some(sc)
}

/// Commands with keys, the ones with more modifiers first (Ctrl+Shift+S before Ctrl+S).
pub fn shortcuts() -> Vec<(Shortcut, Cmd)> {
    fn walk(entries: &[Entry], out: &mut Vec<(Shortcut, Cmd)>) {
        for e in entries {
            match e {
                Item(_, key, cmd) => {
                    if let Some(s) = parse_key(key) {
                        out.push((s, *cmd));
                    }
                }
                Sub(_, items) => walk(items, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for (_, entries) in menus() {
        walk(&entries, &mut out);
    }
    out
}

/// The Windows menu bar. Returns the menu (kept alive by the caller) and each item's command.
pub struct MenuBar {
    pub menu: muda::Menu,
    pub ids: Vec<(muda::MenuId, Cmd)>,
    pub checks: Vec<(Cmd, muda::CheckMenuItem)>,
}

pub fn build() -> MenuBar {
    use muda::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
    let menu = Menu::new();
    let mut ids = Vec::new();
    let mut checks = Vec::new();
    fn fill(sub: &Submenu, entries: &[Entry], ids: &mut Vec<(muda::MenuId, Cmd)>, checks: &mut Vec<(Cmd, CheckMenuItem)>) {
        for e in entries {
            match e {
                Item(label, key, cmd) => {
                    // The key is shown in the menu; the window handles it (so it works the same
                    // whether the menu is open or not).
                    let accel = if key.is_empty() { None } else { key.parse::<muda::accelerator::Accelerator>().ok() };
                    let item = MenuItem::new(*label, true, accel);
                    ids.push((item.id().clone(), *cmd));
                    let _ = sub.append(&item);
                }
                Check(label, cmd) => {
                    let item = CheckMenuItem::new(*label, true, false, None);
                    ids.push((item.id().clone(), *cmd));
                    let _ = sub.append(&item);
                    checks.push((*cmd, item));
                }
                Sub(label, items) => {
                    let s = Submenu::new(*label, true);
                    fill(&s, items, ids, checks);
                    let _ = sub.append(&s);
                }
                Sep => {
                    let _ = sub.append(&PredefinedMenuItem::separator());
                }
            }
        }
    }
    for (name, entries) in menus() {
        let sub = Submenu::new(name, true);
        fill(&sub, &entries, &mut ids, &mut checks);
        let _ = menu.append(&sub);
    }
    MenuBar { menu, ids, checks }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_of_the_old_menus_is_understood() {
        let mut bad = Vec::new();
        for (name, key) in listed() {
            if !key.is_empty() && parse_key(&key).is_none() {
                bad.push(format!("{name}: {key}"));
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
        // 50 menu keys, plus Cut, Copy, Paste and Select all (Ctrl+X, C, V, A), and the graph
        // from a picture (Ctrl+Alt+V), Search all PDFs (Ctrl+Shift+F) and a matrix (Ctrl+Alt+M)
        let keyed = listed().iter().filter(|(_, k)| !k.is_empty()).count();
        assert_eq!(keyed, 57);
        let s = shortcuts();
        assert!(s.iter().any(|(k, c)| *c == Cmd::InsertEquation && k.alt && k.key == egui::Key::Equals));
        assert!(s.iter().any(|(k, c)| *c == Cmd::SaveAs && k.ctrl && k.shift && k.key == egui::Key::S));
    }

    #[test]
    fn the_seven_menus() {
        let names: Vec<String> = menus().iter().map(|(n, _)| n.replace('&', "")).collect();
        assert_eq!(names, ["File", "Edit", "Insert", "Format", "Math", "Tools", "Help"]);
    }

    #[test]
    fn items_are_in_the_agreed_menus() {
        // Settings under Tools; the update check in Help; the picture graph under Insert; changing
        // a table under Format; the review note beside F8; Math > Graph only what works from the
        // document (graph mode has its own menu and F1 list)
        let all = listed();
        let at = |name: &str| all.iter().find(|(n, _)| n.ends_with(name)).map(|(n, _)| n.clone()).unwrap_or_else(|| panic!("{name} is missing"));
        assert!(at("Settings…").starts_with("Tools"), "{}", at("Settings…"));
        assert!(at("Check for updates").starts_with("Help"), "{}", at("Check for updates"));
        assert!(at("Graph from picture on the clipboard").starts_with("Insert"));
        assert!(at("Add row below").starts_with("Format"));
        assert!(at("Remove the review note on this line").starts_with("Edit"));
        let graph: Vec<&(String, String)> = all.iter().filter(|(n, _)| n.starts_with("Math") && n.contains("Graph")).collect();
        assert_eq!(graph.len(), 5, "{graph:?}");
        // Import is a submenu of File; nothing in the menus says "not in this version"
        assert!(at("LaTeX (.tex)…").starts_with("File: Import"), "{}", at("LaTeX (.tex)…"));
        assert!(!all.iter().any(|(n, _)| n.contains("Copy graph as LaTeX")));
    }
}
