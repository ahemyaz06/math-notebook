//! .mathnb files: JSON {format: 'math-notebook', version: 1, name, teacher?, html, graphs, pictures}
//! (the same format the earlier JavaScript program wrote, so old notebooks still open).

use crate::doc::Document;
use crate::graph::GraphRecord;
use crate::locks::{self, Lock, Locks, Opened};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default)]
pub struct Notebook {
    pub name: String,
    pub teacher: bool,
    pub doc: Document,
    /// Graph id -> what the graph line keeps, as the file has it (numbers stay as written).
    pub graphs: Vec<(String, Value)>,
    /// Pictures and anything else the file holds that this version does not use: kept as is.
    pub pictures: Option<Value>,
    pub extra: Map<String, Value>,
    /// A student copy with locks (locks.rs): the locks a graph the student makes in it gets.
    /// None: not a locked student copy.
    pub copy_locks: Option<Locks>,
    /// The file is a student copy that was changed outside the program: what was changed opens
    /// with every lock on.
    pub tampered: bool,
}

impl Notebook {
    pub fn new() -> Self {
        Notebook { name: "Untitled".into(), doc: Document::new(), ..Default::default() }
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|_| "This is not a Math Notebook file.".to_string())?;
        let Value::Object(mut o) = v else { return Err("This is not a Math Notebook file.".into()) };
        if o.get("format").and_then(Value::as_str) != Some("math-notebook") {
            return Err("This is not a Math Notebook file.".into());
        }
        let html = o.get("html").and_then(Value::as_str).unwrap_or("").to_string();
        let name = o.get("name").and_then(Value::as_str).unwrap_or("Untitled").to_string();
        let teacher = o.get("teacher").and_then(Value::as_bool).unwrap_or(false);
        // A locked student copy: its own sealed block names the locks and the sealed graphs.
        let mut tampered = false;
        let mut copy_locks = None;
        let mut sealed_ids: Vec<String> = Vec::new();
        if let Some(block) = o.remove("studentLocks") {
            match locks::unseal("studentLocks", &block) {
                Opened::Good(v) => {
                    copy_locks = Some(Locks::from_value(v.get("locks")));
                    sealed_ids = v.get("graphs").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                }
                _ => {
                    tampered = true;
                    copy_locks = Some(Locks::all().without(Lock::Change));
                }
            }
        }
        let every_lock = |mut v: Value| {
            if let Some(m) = v.as_object_mut() {
                m.insert("locks".into(), Locks::all().to_value());
            }
            v
        };
        let mut graphs = Vec::new();
        if let Some(Value::Object(g)) = o.get("graphs") {
            for (id, rec) in g {
                match locks::unseal(id, rec) {
                    // a graph that was sealed and is now plain was unsealed by hand
                    Opened::Plain if sealed_ids.contains(id) => {
                        tampered = true;
                        graphs.push((id.clone(), every_lock(rec.clone())));
                    }
                    Opened::Plain => graphs.push((id.clone(), rec.clone())),
                    Opened::Good(v) => graphs.push((id.clone(), v)),
                    Opened::Changed(v) => {
                        tampered = true;
                        graphs.push((id.clone(), every_lock(v)));
                    }
                    Opened::Broken => tampered = true, // left out: it cannot be read
                }
            }
        }
        // (the block taken out by hand: the graphs' own locks still say what a new graph gets)
        let union = graphs.iter().fold(Locks::default(), |s, (_, v)| s.union(Locks::from_value(v.get("locks"))));
        if copy_locks.is_none() && !union.is_empty() {
            copy_locks = Some(union.without(Lock::Change));
        }
        let pictures = o.remove("pictures");
        for k in ["format", "version", "name", "teacher", "html", "graphs"] {
            o.remove(k);
        }
        Ok(Notebook { name, teacher, doc: Document::from_html(&html), graphs, pictures, extra: o, copy_locks, tampered })
    }

    /// A student copy with locks: teacher mode cannot be turned on in it.
    pub fn is_locked_copy(&self) -> bool {
        self.copy_locks.is_some() || self.graphs.iter().any(|(_, v)| !Locks::from_value(v.get("locks")).is_empty())
    }

    /// The locks of graph `id`: its own, or, for a graph the student made in a locked copy, the
    /// copy's.
    pub fn graph_locks(&self, id: &str) -> Locks {
        let own = self.graphs.iter().find(|(g, _)| g == id).and_then(|(_, v)| v.get("locks"));
        match (own, self.copy_locks) {
            (Some(l), _) => Locks::from_value(Some(l)),
            (None, Some(c)) => c,
            (None, None) => Locks::default(),
        }
    }

    /// The file's text. Graphs no longer in the document are left out, so the file does not grow.
    pub fn to_json(&self) -> String {
        let html = self.doc.to_html();
        let used: BTreeSet<String> = self.doc.blocks.iter().filter_map(|b| b.attr("data-graph-id").map(String::from)).collect();
        let mut o = Map::new();
        o.insert("format".into(), "math-notebook".into());
        o.insert("version".into(), 1.into());
        o.insert("name".into(), self.name.clone().into());
        if self.teacher {
            o.insert("teacher".into(), true.into());
        }
        o.insert("html".into(), html.into());
        let mut g = Map::new();
        let mut sealed: Vec<String> = Vec::new();
        for (id, rec) in &self.graphs {
            if used.contains(id) {
                // a graph with locks is kept sealed, so they cannot be edited out by hand
                if rec.get("locks").is_some() {
                    g.insert(id.clone(), locks::seal(id, rec));
                    sealed.push(id.clone());
                } else {
                    g.insert(id.clone(), rec.clone());
                }
            }
        }
        o.insert("graphs".into(), Value::Object(g));
        if let Some(c) = self.copy_locks {
            o.insert("studentLocks".into(), locks::seal("studentLocks", &serde_json::json!({"locks": c.to_value(), "graphs": sealed})));
        }
        if let Some(p) = &self.pictures {
            o.insert("pictures".into(), p.clone());
        }
        for (k, v) in &self.extra {
            o.insert(k.clone(), v.clone());
        }
        serde_json::to_string(&Value::Object(o)).unwrap()
    }

    pub fn graph(&self, id: &str) -> Option<GraphRecord> {
        self.graphs.iter().find(|(g, _)| g == id).and_then(|(_, r)| serde_json::from_value(r.clone()).ok())
    }

    pub fn set_graph(&mut self, id: &str, rec: &GraphRecord) {
        let v = serde_json::to_value(rec).unwrap();
        match self.graphs.iter_mut().find(|(g, _)| g == id) {
            Some(slot) => slot.1 = v,
            None => self.graphs.push((id.to_string(), v)),
        }
    }

    /// A new graph id like the old app's (eight letters and digits).
    pub fn new_graph_id(&self) -> String {
        let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1) as u64;
        loop {
            let mut id = String::new();
            for _ in 0..8 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                id.push(b"abcdefghijklmnopqrstuvwxyz0123456789"[(seed % 36) as usize] as char);
            }
            if !self.graphs.iter().any(|(g, _)| *g == id) {
                return id;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_real_notebook_saves_back_the_same() {
        // (skipped where it is not named in local-paths.json, or not there)
        let Some(path) = crate::local_test_file("notebook", "") else { return };
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let nb = Notebook::from_json(&text).unwrap();
        let again = nb.to_json();
        let a: Value = serde_json::from_str(&text).unwrap();
        let b: Value = serde_json::from_str(&again).unwrap();
        assert_eq!(a, b, "same JSON values after open and save");
        assert_eq!(nb.graphs.len(), 2);
    }

    #[test]
    fn refuses_other_files() {
        assert!(Notebook::from_json("{\"format\":\"other\"}").is_err());
        assert!(Notebook::from_json("not json").is_err());
    }

    #[test]
    fn unused_graphs_are_dropped_and_extras_kept() {
        let text = r#"{"format":"math-notebook","version":1,"name":"t","html":"<p>a</p>","graphs":{"g1":{"summary":"s","span":{"x":[-5,5],"y":[-1,1]},"functions":[],"points":[]}},"pictures":{"p1":"data"},"future":3}"#;
        let nb = Notebook::from_json(text).unwrap();
        let out: Value = serde_json::from_str(&nb.to_json()).unwrap();
        assert_eq!(out["graphs"], serde_json::json!({}));
        assert_eq!(out["pictures"]["p1"], "data");
        assert_eq!(out["future"], 3);
    }
}
