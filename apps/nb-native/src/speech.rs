//! Equations in MathCAT's words, as 0.8.2.2's math_speech.py does it: NVDA's own copy of
//! MathCAT's rules, the [math] speech settings from the user's nvda.ini, words only (TTS None),
//! and every MathCAT call on one thread (MathCAT keeps its state per thread).
//!
//! MathCAT itself is nb-core's (crates/nb-core/src/speech.rs); here: LaTeX -> MathML, and a cache.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// LaTeX -> MathML, for MathCAT and for exports (nb-core's, shared with Version A). Each is
/// made once and remembered: the window asks for every equation's words at every frame, and
/// making the MathML again each time took over a third of a second per key press in a PDF with
/// many equations, so NVDA read the line before the one the caret had moved to.
pub fn latex_to_mathml(latex: &str, display: bool) -> Result<String, String> {
    static MADE: Mutex<Option<HashMap<(String, bool), Result<String, String>>>> = Mutex::new(None);
    let key = (latex.to_string(), display);
    if let Some(hit) = MADE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key)) {
        return hit.clone();
    }
    // (with function names not grouped apart, so MathCAT says ln(x) as "the natural log of x")
    let made = nb_core::tex::latex_to_speech_mathml(latex, display);
    let mut m = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.get_or_insert_with(HashMap::new);
    if m.len() > 5000 {
        m.clear();
    }
    m.insert(key, made.clone());
    made
}

/// Equation words, through nb-core's MathCAT (NVDA's rules and settings, one MathCAT thread).
/// This keeps a cache keyed by MathML and can be cloned into background threads.
#[derive(Clone, Default)]
pub struct Speech {
    cache: Arc<Mutex<HashMap<String, Option<String>>>>,
    /// false when MathCAT could not start (not on this computer, or muted for tests).
    pub available: Arc<Mutex<Option<bool>>>,
}

impl Speech {
    pub fn start() -> Self {
        let s = Speech::default();
        // Load the rules in the background (about a second), so the first equation is quick.
        let avail = s.available.clone();
        std::thread::spawn(move || {
            let ok = nb_core::speech::available();
            *avail.lock().unwrap() = Some(ok);
        });
        s
    }

    /// MathCAT's words for one MathML string; None when it cannot say it.
    pub fn speak_mathml(&self, mathml: &str) -> Option<String> {
        if let Some(hit) = self.cache.lock().unwrap().get(mathml) {
            return hit.clone();
        }
        let words = nb_core::speech::speak(&[mathml.to_string()]).ok().and_then(|mut v| v.pop().flatten());
        let mut cache = self.cache.lock().unwrap();
        if cache.len() > 5000 {
            cache.clear();
        }
        cache.insert(mathml.to_string(), words.clone());
        words
    }

    /// Words for an equation written in LaTeX.
    pub fn speak_latex(&self, latex: &str, display: bool) -> Option<String> {
        let mathml = latex_to_mathml(latex, display).ok()?;
        self.speak_mathml(&mathml)
    }

    /// Words already fetched: Some(None) when MathCAT could not say it, None when not asked yet.
    pub fn cached(&self, latex: &str, display: bool) -> Option<Option<String>> {
        let mathml = latex_to_mathml(latex, display).ok()?;
        self.cache.lock().unwrap().get(&mathml).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_names_are_not_grouped_apart() {
        // MathCAT said x = ln(x) as "the natural log of, times x" (the author's second look)
        let m = latex_to_mathml("x = \\ln(x)", true).unwrap();
        assert!(m.contains("<mo>=</mo><mi>ln</mi><mo>\u{2061}</mo><mrow><mo"), "{m}");
        let m = latex_to_mathml("3\\sin(x) + \\log_{2} x", false).unwrap();
        assert!(!m.contains("\u{2061}</mo></mrow>"), "{m}");
        // the first child of <semantics> stays one element
        let kept = "<semantics><mrow><mi>ln</mi><mo>\u{2061}</mo></mrow><annotation/></semantics>";
        assert_eq!(nb_core::tex::ungroup_function_names(kept), kept);
    }

    #[test]
    fn latex_becomes_mathml() {
        let m = latex_to_mathml("\\frac{1}{x^{2}}", true).unwrap();
        assert!(m.contains("<mfrac>") && m.contains("<msup>"), "{m}");
    }

    #[test]
    fn muted_in_tests_unless_asked() {
        // Run with MATH_NOTEBOOK_TEST_MATHCAT=1 to hear MathCAT's words in this test.
        let s = Speech::start();
        if std::env::var("MATH_NOTEBOOK_TEST_MATHCAT").as_deref() == Ok("1") {
            let w = s.speak_latex("\\frac{1}{x^{2}}", true).expect("MathCAT words");
            assert!(w.contains("over") || w.contains("fraction"), "{w}");
        }
    }
}
