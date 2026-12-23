//! The signs of discrete maths: logic, sets and whole numbers. One table holds, for each sign, the
//! words typed for it, its LaTeX and the character it is when pasted, so typing, pasting and
//! reading back cannot disagree. A new sign is a new row here and nothing else.

/// What a sign does, which decides where it may stand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Joins two statements. The higher the number, the tighter: in "p or q and r" the "and"
    /// (4) goes first, then the "or" (2).
    Logic(u8),
    /// Stands before a statement: not p.
    Before,
    /// Stands before a letter, and what follows is said of that letter: forall x, exists x.
    Quantifier,
    /// Compares two things: x in A, A subset B.
    Relation,
    /// Joins two sets, as + joins two numbers: A union B.
    Set,
    /// Joins two things as * does: A times B, a mod n, f circ g.
    Product,
    /// Is something by itself: emptyset, integers.
    Alone,
    /// A name with brackets after it: gcd(a, b).
    Name,
}

/// How tightly "implies" and the arrow -> join (the arrow is not in the table: calculus has it).
pub const ARROW: u8 = 1;
/// The tightest of the logic words.
pub const AND: u8 = 4;

pub struct Sign {
    /// What is typed. The first is also how the LaTeX is read back.
    pub words: &'static [&'static str],
    pub latex: &'static str,
    /// Other LaTeX with the same meaning.
    pub also: &'static [&'static str],
    /// The sign as a character.
    pub chars: &'static str,
    pub kind: Kind,
}

const fn row(words: &'static [&'static str], latex: &'static str, also: &'static [&'static str], chars: &'static str, kind: Kind) -> Sign {
    Sign { words, latex, also, chars, kind }
}

// Which LaTeX was chosen where there is a choice: the one a screen reader says best. MathCAT
// says \implies as "implies" but \Rightarrow as "rightwards double arrow", and \emptyset as
// "empty set" but \varnothing as "diameter".
pub const SIGNS: &[Sign] = &[
    // logic
    row(&["iff", "<=>"], r"\iff", &[r"\Leftrightarrow", r"\Longleftrightarrow"], "⇔⟺", Kind::Logic(0)),
    row(&["<->"], r"\leftrightarrow", &[r"\longleftrightarrow"], "↔⟷", Kind::Logic(0)),
    row(&["implies"], r"\implies", &[r"\Rightarrow", r"\Longrightarrow"], "⇒⟹", Kind::Logic(ARROW)),
    row(&["or", "lor"], r"\lor", &[r"\vee"], "∨", Kind::Logic(2)),
    row(&["xor", "oplus"], r"\oplus", &[r"\veebar"], "⊕⊻", Kind::Logic(3)),
    row(&["and", "land"], r"\land", &[r"\wedge"], "∧", Kind::Logic(AND)),
    row(&["not", "lnot", "neg"], r"\lnot", &[r"\neg"], "¬", Kind::Before),
    row(&["therefore"], r"\therefore", &[], "∴", Kind::Before),
    row(&["forall", "for all"], r"\forall", &[], "∀", Kind::Quantifier),
    row(&["exists", "there exists"], r"\exists", &[], "∃", Kind::Quantifier),
    // there is one, and only one
    row(&["exists!", "exists one"], r"\exists!", &[], "", Kind::Quantifier),
    // sets
    row(&["in"], r"\in", &[], "∈", Kind::Relation),
    row(&["notin", "not in"], r"\notin", &[r"\not\in"], "∉", Kind::Relation),
    row(&["subset"], r"\subset", &[], "⊂", Kind::Relation),
    row(&["subseteq"], r"\subseteq", &[], "⊆", Kind::Relation),
    row(&["not subset"], r"\not\subset", &[], "⊄", Kind::Relation),
    row(&["not subseteq", "nsubseteq"], r"\nsubseteq", &[r"\not\subseteq"], "⊈", Kind::Relation),
    row(&["superset", "supset"], r"\supset", &[], "⊃", Kind::Relation),
    row(&["superseteq", "supseteq"], r"\supseteq", &[], "⊇", Kind::Relation),
    row(&["union", "cup"], r"\cup", &[], "∪", Kind::Set),
    row(&["intersect", "intersection", "cap"], r"\cap", &[], "∩", Kind::Set),
    row(&["setminus", "set minus"], r"\setminus", &[], "∖", Kind::Set),
    row(&["emptyset", "empty set"], r"\emptyset", &[r"\varnothing"], "∅", Kind::Alone),
    row(&["naturals"], r"\mathbb{N}", &[], "ℕ", Kind::Alone),
    row(&["integers"], r"\mathbb{Z}", &[], "ℤ", Kind::Alone),
    row(&["rationals"], r"\mathbb{Q}", &[], "ℚ", Kind::Alone),
    row(&["reals"], r"\mathbb{R}", &[], "ℝ", Kind::Alone),
    row(&["complexes"], r"\mathbb{C}", &[], "ℂ", Kind::Alone),
    // (× is not listed as a character: between numbers it is an ordinary multiplication)
    row(&["times"], r"\times", &[], "", Kind::Product),
    row(&["circ"], r"\circ", &[], "∘", Kind::Product),
    // whole numbers
    row(&["mod"], r"\bmod", &[], "", Kind::Product),
    row(&["equiv"], r"\equiv", &[], "≡", Kind::Relation),
    row(&["not equiv"], r"\not\equiv", &[], "≢", Kind::Relation),
    row(&["divides"], r"\mid", &[], "∣", Kind::Relation),
    row(&["not divides", "nmid"], r"\nmid", &[], "∤", Kind::Relation),
    row(&["gcd"], r"\gcd", &[], "", Kind::Name),
    row(&["lcm"], r"\operatorname{lcm}", &[], "", Kind::Name),
    // the probability of something, the determinant of a matrix
    row(&["Pr"], r"\Pr", &[], "", Kind::Name),
    row(&["det"], r"\det", &[], "", Kind::Name),
    // points and links
    row(&["deg"], r"\deg", &[], "", Kind::Name),
    row(&["sim"], r"\sim", &[], "∼", Kind::Relation),
    row(&["cong"], r"\cong", &[], "≅", Kind::Relation),
];

/// Words that are not one sign but build something: binom(n, k), n choose k, overline(A).
pub const BUILDERS: &[(&str, &str)] = &[("binom", r"\binom"), ("choose", r"\choose"), ("overline", r"\overline"), ("bar", r"\bar")];

pub fn by_word(word: &str) -> Option<&'static Sign> {
    SIGNS.iter().find(|s| s.words.contains(&word))
}
pub fn by_char(c: char) -> Option<&'static Sign> {
    SIGNS.iter().find(|s| s.chars.contains(c))
}
/// By the sign's LaTeX, whichever of its names is used.
pub fn by_latex(latex: &str) -> Option<&'static Sign> {
    SIGNS.iter().find(|s| s.latex == latex || s.also.contains(&latex))
}

/// Typed text without the signs above that are two words or more: in "A set minus B", "set" is
/// not a word of a sentence.
pub fn without_phrases(text: &str) -> String {
    let phrases: Vec<&str> = SIGNS.iter().flat_map(|s| s.words).copied().filter(|w| w.contains(' ')).collect();
    crate::re(&format!(r"\b(?:{})\b", phrases.join("|"))).replace_all(text, " ").into_owned()
}

/// One of the words this file knows, typed as a whole word.
pub fn is_word(word: &str) -> bool {
    BUILDERS.iter().any(|(w, _)| *w == word) || SIGNS.iter().any(|s| s.words.iter().any(|w| w.split(' ').any(|part| part == word)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_word_character_or_command_is_in_two_rows() {
        let mut seen = std::collections::HashSet::new();
        for s in SIGNS {
            for name in s.words.iter().chain([&s.latex]).chain(s.also) {
                assert!(seen.insert(name.to_string()), "{name} is there twice");
            }
            for c in s.chars.chars() {
                assert!(seen.insert(c.to_string()), "{c} is there twice");
            }
        }
    }
}
