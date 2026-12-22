//! A graph as a book writes it: V = {a, b, c}, E = {{a, b}, {b, c}}. What is in curly brackets has
//! no order, so {a, b} is an edge; round brackets are a pair in order, so (a, b) is an arrow.
//!
//! First the brackets are taken apart: the text becomes a list of items, each with the words
//! before its bracket and, inside it, a list of items again. Then a set is known by what is in
//! it: pairs are edges, names are vertices.

use crate::typed::{Reading, cut, is_number, wrong_name};

struct Item {
    words: String,
    /// The bracket after the words, and what is in it.
    inside: Option<(char, Vec<Item>)>,
    /// What comes after the bracket: the number of an edge, or its name after a colon.
    label: String,
    /// It comes right after another bracket, with no comma between them.
    follows: bool,
}

impl Item {
    /// The bracket and what is in it, as it was typed.
    fn bracket(&self) -> String {
        let Some((open, items)) = &self.inside else { return String::new() };
        let items: Vec<String> = items.iter().map(|i| [i.words.clone(), i.bracket()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")).collect();
        format!("{open}{}{}", items.join(", "), other(*open))
    }
    /// The names in it, when it holds names only.
    fn names(&self) -> Option<Vec<&str>> {
        let (_, items) = self.inside.as_ref()?;
        items.iter().map(|i| i.inside.is_none().then_some(i.words.as_str())).collect()
    }
    fn is_round(&self) -> bool {
        matches!(self.inside, Some(('(', _)))
    }
}

/// The bracket that goes with this one.
fn other(bracket: char) -> char {
    match bracket {
        '{' => '}',
        '}' => '{',
        '(' => ')',
        _ => '(',
    }
}

/// Words after a bracket that belong to it: "5" and ": 5" are the number of an edge, ": e1" is its
/// name.
fn label_in(words: &str) -> Option<&str> {
    let after_colon = words.strip_prefix(':').map(str::trim);
    let one_word = |w: &&str| !w.is_empty() && w.chars().all(|c| c.is_alphanumeric() || c == '_');
    after_colon.filter(one_word).or(Some(after_colon.unwrap_or(words)).filter(|w| is_number(w)))
}

fn take_apart(text: &str) -> Result<Vec<Item>, String> {
    // for each bracket that is open: the bracket, the words before it, and the list it is in
    let mut open: Vec<(char, String, bool, Vec<Item>)> = vec![];
    let (mut list, mut words, mut follows): (Vec<Item>, String, bool) = (vec![], String::new(), false);
    let tidy = |words: &mut String| std::mem::take(words).split_whitespace().collect::<Vec<_>>().join(" ");
    let mut left = text.chars().chain([',']).peekable();
    while let Some(c) = left.next() {
        // (the end of a sentence)
        let c = if c == '.' && follows && words.trim().is_empty() && !left.peek().is_some_and(|d| d.is_ascii_digit()) { ',' } else { c };
        match c {
            '{' | '(' => {
                // (the deepest there is a use for: an edge in E in G = (V, E))
                if open.len() == 4 {
                    return Err("There are too many brackets inside each other.".into());
                }
                open.push((c, tidy(&mut words), follows, std::mem::take(&mut list)));
                follows = false;
            }
            '}' | ')' | ',' | ';' | '\n' | '\r' => {
                let words = tidy(&mut words);
                if let (true, Some(label), Some(before)) = (follows, label_in(&words), list.last_mut()) {
                    before.label = label.into();
                } else if !words.is_empty() {
                    list.push(Item { words, inside: None, label: String::new(), follows });
                }
                follows = false;
                if other(c) == '(' && c != ')' {
                    continue; // (a comma, a semicolon or a new line)
                }
                let Some((bracket, words, before, around)) = open.pop() else { return Err(format!("There is a {c} without its {}.", other(c))) };
                if other(bracket) != c {
                    return Err(format!("A {bracket} ends with a {c}."));
                }
                let inside = std::mem::replace(&mut list, around);
                for (k, item) in inside.iter().enumerate().filter(|(_, i)| i.inside.is_none()) {
                    if item.words.contains('|') || (item.follows && item.words.starts_with(':')) {
                        return Err(format!("{}: the notebook cannot work out a set from a rule. Write out what is in it.", item.words));
                    }
                    if item.follows {
                        return Err(format!("{} after {}: put a comma between them.", item.words, inside[k - 1].bracket()));
                    }
                }
                list.push(Item { words, inside: Some((bracket, inside)), label: String::new(), follows: before });
                follows = true;
            }
            c => words.push(c),
        }
    }
    match open.last() {
        Some((bracket, ..)) => Err(format!("There is a {bracket} without its {}.", other(*bracket))),
        None => Ok(list),
    }
}

/// "and E =" is E =, "Let V =" is V =.
fn without_words(words: &str) -> &str {
    let mut left = words;
    loop {
        let (first, rest) = left.split_once(' ').unwrap_or((left, ""));
        if !["and", "where", "with", "let", "on"].contains(&first.to_lowercase().as_str()) {
            return left;
        }
        left = rest;
    }
}

/// An edge from the two names in a bracket. `name`: e1 in e1 = {a, b}.
fn pair(r: &mut Reading, item: &Item, name: &str) -> Result<(), String> {
    let (shown, names) = (item.bracket(), item.names().unwrap_or_default());
    if !name.is_empty() && !item.label.is_empty() {
        return Err(format!("{} after {shown}: this edge has the name {name} already.", item.label));
    }
    let sign = if item.is_round() { "->" } else { "-" };
    match names[..] {
        [a, b] => {
            for name in [a, b] {
                if let Some(wrong) = wrong_name(name) {
                    return Err(wrong);
                }
                if name.contains(':') || cut(name).0.len() > 1 {
                    return Err(format!("{name}: a vertex's name cannot have a dash or a colon in it."));
                }
            }
            r.link(a, b, item.is_round(), if name.is_empty() { &item.label } else { name });
            Ok(())
        }
        [a] => Err(format!("{shown}: an edge has two vertices. For one from {a} to itself write {}.", shown.replacen(a, &format!("{a}, {a}"), 1))),
        [a, b, n] if is_number(n) => Err(format!("{shown}: an edge has two vertices, such as {}. For an edge with a number write {a}{sign}{b} {n}.", if item.is_round() { "(a, b)" } else { "{a, b}" })),
        _ => Err(format!("{shown}: an edge has two vertices, such as {}.", if item.is_round() { "(a, b)" } else { "{a, b}" })),
    }
}

/// An edge in the set of edges that has no brackets: ab, a-b, or the name of one that is written
/// out beside the set.
fn in_the_edges(r: &mut Reading, words: &str, named: &[&str]) -> Result<(), String> {
    if let Some(wrong) = wrong_name(words).filter(|_| !words.contains(['<', '>'])) {
        return Err(wrong);
    }
    if words.contains(':') || cut(words).0.len() > 1 {
        return r.item(words);
    }
    if named.contains(&words) {
        return Ok(());
    }
    let letters: Vec<String> = words.chars().map(String::from).collect();
    if let [a, b] = &letters[..] {
        let alike = |test: fn(char) -> bool| words.chars().all(test);
        if (r.has(a) && r.has(b)) || alike(char::is_alphabetic) || alike(char::is_numeric) {
            r.link(a, b, false, "");
            return Ok(());
        }
    }
    let or_its_name = if words.contains(' ') { String::new() } else { format!(", or add {words} = {{a, b}}") };
    Err(format!("{words}: which two vertices does this edge join? Write it as {{a, b}}{or_its_name}."))
}

pub(crate) fn read(text: &str, r: &mut Reading) -> Result<(), String> {
    // (from a .tex file: \{ and \emptyset)
    let text = text.replace("\\{", "{").replace("\\}", "}").replace("\\emptyset", "\u{2205}").replace("\\varnothing", "\u{2205}");
    let mut items: Vec<Item> = vec![];
    for mut item in take_apart(&text)? {
        // V(G) = {...} is V = {...}
        if item.follows && item.words.starts_with('=') && items.last().is_some_and(|b| b.is_round() && !b.words.is_empty() && b.names().is_some_and(|n| n.len() == 1)) {
            let before = items.pop().unwrap();
            (item.words, item.follows) = (format!("{} {}", before.words, item.words), before.follows);
        }
        // G = ({a, b}, {{a, b}}) is both sets
        let words = without_words(&item.words);
        if (words.is_empty() || words.ends_with('='))
            && let Some(('(', sets)) = &mut item.inside
            && sets.iter().any(|s| s.inside.is_some() && !s.is_round())
        {
            if sets.len() != 2 || sets.iter().any(|s| s.inside.is_none() || !s.words.is_empty()) {
                return Err(format!("{}: a graph is written with both its sets, such as G = ({{a, b}}, {{{{a, b}}}}).", item.bracket()));
            }
            for (name, mut set) in ["V =", "E ="].into_iter().zip(std::mem::take(sets)) {
                (set.words, set.follows) = (name.into(), false);
                items.push(set);
            }
            continue;
        }
        items.push(item);
    }

    // what each one is
    let mut vertices: Vec<&str> = vec![];
    let mut there_is_a_set = false;
    let mut edges: Vec<(&Item, &str)> = vec![]; // with their names
    let mut sets_of_edges: Vec<(&Item, &str)> = vec![];
    let mut plain: Vec<&str> = vec![];
    let mut whole: Vec<&Item> = vec![]; // G = (V, E)
    let mut alone: Vec<&Item> = vec![]; // {a, b} with no name before it
    for (k, item) in items.iter().enumerate() {
        let words = without_words(&item.words);
        if item.inside.is_none() {
            if words.split_once('=').is_some_and(|(_, set)| set.trim() == "\u{2205}") {
                continue;
            }
            if item.follows && !words.is_empty() {
                let before = &items[k - 1];
                if words.contains('|') || words.starts_with(':') {
                    return Err(format!("{words}: the notebook cannot work out a set from a rule. Write out what is in it."));
                }
                let an_edge = before.words.is_empty() && before.names().is_some_and(|n| n.len() == 2);
                return Err(format!("{words} after {}: put a comma between them{}.", before.bracket(), if an_edge { ", or a colon if it is the edge's name" } else { "" }));
            }
            plain.extend(Some(words).filter(|w| !w.is_empty()));
            continue;
        }
        let shown = item.bracket();
        let word = words.trim_end_matches('=').trim_end().to_lowercase();
        let name = match words.strip_suffix('=') {
            _ if ["vertices", "nodes", "points"].contains(&word.as_str()) => "V",
            _ if ["edges", "arrows", "arcs"].contains(&word.as_str()) => "E",
            Some(name) => name.trim(),
            None if words.is_empty() => "",
            None if item.is_round() || cut(words).0.len() > 1 => return Err(format!("{words}{shown}: a vertex's name cannot have brackets in it.")),
            None => return Err(format!("{words} {shown}: write = between them, such as {words} = {shown}.")),
        };
        if name.contains(' ') || (name.is_empty() && !words.is_empty()) {
            return Err(format!("{name}: the name of a set is one word, such as V = {{a, b}}.").trim_start_matches(": ").to_string());
        }
        let is_a_set = name.starts_with(char::is_uppercase);
        if is_a_set && !item.label.is_empty() {
            return Err(format!("{} after {shown}: put a comma between them.", item.label));
        }
        match item.names() {
            _ if item.is_round() && is_a_set => whole.push(item),
            _ if item.is_round() => edges.push((item, name)),
            Some(names) if is_a_set && !name.starts_with('E') => {
                there_is_a_set = true;
                vertices.extend(names);
            }
            Some(_) if name.is_empty() => alone.push(item),
            Some(_) if !is_a_set => edges.push((item, name)),
            _ => sets_of_edges.push((item, name)),
        }
    }
    if let ([item], 1, "") = (&alone[..], items.len(), items[0].label.as_str()) {
        let (shown, names) = (item.bracket(), item.names().unwrap_or_default());
        match names[..] {
            [] => {}
            [a, b] => return Err(format!("{shown}: for an edge write {a}-{b}. For vertices without an edge write V = {shown}.")),
            _ => return Err(format!("{shown}: an edge has two vertices. For vertices without an edge write V = {shown}.")),
        }
    }
    if let Some(item) = whole.iter().find(|i| i.names().is_none_or(|n| n.len() != 2)) {
        return Err(format!("{}: a set is written with {{ and }}, such as V = {{a, b}}.", item.bracket()));
    }

    for name in &vertices {
        if let Some(wrong) = wrong_name(name) {
            return Err(wrong);
        }
        if name.contains(':') || cut(name).0.len() > 1 {
            return Err(format!("{name}: this set holds the vertices. Put the edges in E = {{{{a, b}}}}, or beside it."));
        }
        r.point(name);
    }
    let in_the_set = r.count();
    let names_of_edges: Vec<&str> = edges.iter().map(|(_, name)| *name).filter(|n| !n.is_empty()).collect();
    for (item, name) in alone.into_iter().map(|i| (i, "")).chain(edges) {
        pair(r, item, name)?;
    }
    for (item, name) in sets_of_edges {
        if let Some(names) = item.names()
            && names.len() > 1
            && names.iter().all(|n| !names_of_edges.contains(n) && (r.has(n) || n.chars().count() == 1))
        {
            return Err(format!("{name} = {}: each edge needs brackets of its own, such as {name} = {{{{{}, {}}}}}.", item.bracket(), names[0], names[1]));
        }
        let (_, members) = item.inside.as_ref().unwrap();
        for m in members {
            match (&m.inside, m.words.as_str()) {
                (None, words) => in_the_edges(r, words, &names_of_edges)?,
                (Some(_), "") => pair(r, m, "")?,
                (Some(_), words) => return Err(format!("{words} {}: put a comma between them.", m.bracket())),
            }
        }
    }
    for words in plain {
        r.item(words)?;
    }
    if there_is_a_set && let Some((name, on_an_edge)) = r.after(in_the_set) {
        return Err(if on_an_edge {
            format!("{name} is on an edge, but it is not in the set of vertices. Add it there, or change the edge.")
        } else {
            format!("{name} is not in the set of vertices. Add it there.")
        });
    }
    Ok(())
}
