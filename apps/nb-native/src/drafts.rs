//! Unsaved work kept as drafts, as 0.8.2.2 does (editor.js checkpointDraft / draftHtml and
//! desktop/recovery.cjs). The files are nb-core's Recovery: `<pid>-<uuid>.json` in the data
//! folder's `recovery` folder, the same for Version A, Version B and 0.8.2.2's format.
//! The caret is kept as an empty `<span class="recovery-caret-<uuid>">` in the draft's HTML.

use crate::doc::{AtomKind, Mark};
use crate::notebook::Notebook;
use serde_json::{Value, json};

pub const MARKER: &str = "recovery-caret-";

/// The notebook's JSON with a caret marker at `caret`, and the marker's class.
pub fn draft_content(nb: &Notebook, caret: usize) -> (String, String) {
    let mut copy = nb.clone();
    let mut at = caret.min(copy.doc.char_count());
    // inside an equation: the marker goes after it (as draftHtml)
    if let Some(a) = copy.doc.atoms.iter().find(|a| a.start < at && at < a.end() && matches!(a.kind, AtomKind::Equation { .. })) {
        at = a.end();
    }
    let class = format!("{MARKER}{}", nb_core::recovery::uuid());
    copy.doc.marks.push(Mark { start: at, end: at, tag: "span".into(), attrs: vec![("class".into(), class.clone())] });
    (copy.to_json(), class)
}

/// A recovered notebook, with the caret where it was (the marker taken out).
pub fn from_draft(content: &str, caret: Option<&str>) -> Result<(Notebook, usize), String> {
    let mut nb = Notebook::from_json(content)?;
    let mut pos = 0;
    let found = nb.doc.marks.iter().position(|m| {
        m.start == m.end && m.attrs.iter().any(|(k, v)| k == "class" && v.starts_with(MARKER) && caret.is_none_or(|c| c == v))
    });
    if let Some(i) = found {
        pos = nb.doc.marks[i].start;
        nb.doc.marks.remove(i);
    }
    Ok((nb, pos))
}

pub struct Drafts {
    store: nb_core::recovery::Recovery,
}

impl Drafts {
    pub fn new() -> Self {
        Drafts { store: nb_core::recovery::Recovery::new(nb_core::paths::data_dir().join("recovery")) }
    }
    /// Drafts kept in a folder of their own (tests).
    pub fn in_folder(folder: std::path::PathBuf) -> Self {
        Drafts { store: nb_core::recovery::Recovery::new(folder) }
    }
    pub fn write(&self, nb: &Notebook, caret: usize) -> Result<(), String> {
        let (content, class) = draft_content(nb, caret);
        self.store.write(&json!(nb.name), &json!(content), &json!(class))
    }
    pub fn clear(&self) -> Result<(), String> {
        self.store.clear()
    }
    /// (id, words for the list) of each draft, newest first, and how many could not be read.
    pub fn list(&self) -> Result<(Vec<(String, String)>, u64), String> {
        let v = self.store.list()?;
        let drafts = v["drafts"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|d| {
                        let name = d["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Untitled");
                        (d["id"].as_str().unwrap_or("").to_string(), format!("{name} — {}", when(d["updated"].as_f64().unwrap_or(0.0))))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok((drafts, v["unreadable"].as_u64().unwrap_or(0)))
    }
    pub fn take(&self, id: &str) -> Result<(Notebook, usize), String> {
        let d: Value = self.store.take(id)?;
        from_draft(d["content"].as_str().unwrap_or(""), d["caret"].as_str())
    }
    pub fn discard(&self, id: &str) -> Result<(), String> {
        self.store.discard(id)
    }
}

impl Default for Drafts {
    fn default() -> Self {
        Self::new()
    }
}

/// "26 November 2026, 14:05" from milliseconds since 1970 (local time).
fn when(ms: f64) -> String {
    let secs = (ms / 1000.0) as i64 + local_offset_seconds();
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // civil from days (Howard Hinnant's algorithm)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!("{d} {} {y}, {:02}:{:02}", MONTHS[(m - 1) as usize], rem / 3600, rem % 3600 / 60)
}

#[cfg(windows)]
fn local_offset_seconds() -> i64 {
    // TIME_ZONE_INFORMATION: Bias, StandardName[32], StandardDate, StandardBias, DaylightName[32],
    // DaylightDate, DaylightBias (minutes; local time = UTC - (Bias + the season's bias)).
    #[repr(C)]
    struct Tzi {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: [u16; 8],
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: [u16; 8],
        daylight_bias: i32,
    }
    unsafe extern "system" {
        fn GetTimeZoneInformation(tz: *mut Tzi) -> u32;
    }
    let mut tz = Tzi { bias: 0, standard_name: [0; 32], standard_date: [0; 8], standard_bias: 0, daylight_name: [0; 32], daylight_date: [0; 8], daylight_bias: 0 };
    let r = unsafe { GetTimeZoneInformation(&mut tz) };
    // 1: standard time, 2: daylight saving time (its own shift: 60 minutes in most zones, not all)
    let season = match r {
        1 => tz.standard_bias,
        2 => tz.daylight_bias,
        _ => 0,
    };
    -((tz.bias + season) as i64) * 60
}
#[cfg(not(windows))]
fn local_offset_seconds() -> i64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_offset_is_a_real_time_zone() {
        // (on this laptop in November: -18000, UTC-5, as Windows' own TimeZoneInfo says)
        let s = local_offset_seconds();
        eprintln!("local offset: {s} s");
        assert!(s % 900 == 0 && s.abs() <= 14 * 3600, "{s}");
    }

    #[test]
    fn the_caret_comes_back_where_it_was() {
        let mut nb = Notebook::new();
        nb.name = "Work".into();
        nb.doc = crate::doc::Document::from_html(r#"<p>ab<span class="eq" contenteditable="false" data-latex="x^{2}"></span>cd</p>"#);
        // caret inside the equation's typed form: kept after the equation
        let (content, class) = draft_content(&nb, 3);
        assert!(content.contains(&format!(r#"<span class=\"{class}\"></span>cd"#)), "{content}");
        let (back, caret) = from_draft(&content, Some(&class)).unwrap();
        assert_eq!(caret, 5); // "ab" + "x^2" (3 chars)
        assert_eq!(back.doc.to_html(), nb.doc.to_html(), "the marker is gone again");
        assert_eq!(back.name, "Work");
    }

    #[test]
    fn drafts_go_through_nb_core_files() {
        let dir = std::env::temp_dir().join(format!("nb-native-drafts-{}", nb_core::recovery::uuid()));
        let d = Drafts { store: nb_core::recovery::Recovery::new(dir.clone()) };
        let mut nb = Notebook::new();
        nb.doc = crate::doc::Document::from_html("<p>unsaved</p>");
        d.write(&nb, 4).unwrap();
        let (list, bad) = d.list().unwrap();
        assert_eq!((list.len(), bad), (1, 0));
        assert!(list[0].1.starts_with("Untitled — "), "{}", list[0].1);
        let (back, caret) = d.take(&list[0].0).unwrap();
        assert_eq!((back.doc.to_html().as_str(), caret), ("<p>unsaved</p>", 4));
        d.clear().unwrap();
        assert!(d.list().unwrap().0.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dates_in_words() {
        // 2026-11-26 12:00 UTC is 1795694400000 ms; with the offset taken out, the date is right
        let s = when(1795694400000.0 - local_offset_seconds() as f64 * 1000.0);
        assert_eq!(s, "26 November 2026, 12:00");
    }
}
