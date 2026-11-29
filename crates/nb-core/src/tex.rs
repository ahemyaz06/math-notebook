//! LaTeX to MathML exactly as the HTML editor makes it (web/mathml.js latexToMathml): the
//! editor's own Temml, run inside the program by QuickJS (a small JavaScript engine). Both
//! versions of the notebook therefore give MathCAT the same MathML and NVDA says the same words.
//! Test: compare/test_tex_mathml.py (same output as Temml in Node for every lecture-note formula).
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};

type Job = (String, bool, Sender<Result<String, String>>);
static WORKER: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();

const TEMML: &str = include_str!("../assets/temml.mjs");

/// web/mathml.js: temmlSource (\mbox and \hbox become \text, \nicefrac becomes \tfrac), then
/// renderToString with the editor's options. Backslashes are made with fromCharCode(92).
const GLUE: &str = r#"
globalThis.temml = temml$1;
const BS = String.fromCharCode(92);
const BOX = new RegExp(BS + BS + '[mh]box(?![A-Za-z])' + BS + 's*' + BS + '{', 'g');
const NICE = new RegExp(BS + BS + 'nicefrac(?![A-Za-z])', 'g');
globalThis.nbLatexToMathml = (latex, display) => temml.renderToString(
  latex.replace(BOX, BS + 'text{').replace(NICE, BS + 'tfrac'),
  { displayMode: display, annotate: true, throwOnError: true, xml: true });
"#;

fn worker() -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    std::thread::Builder::new().name("Temml".into()).spawn(move || {
        let setup = (|| -> Result<(rquickjs::Runtime, rquickjs::Context), String> {
            let rt = rquickjs::Runtime::new().map_err(|e| e.to_string())?;
            rt.set_max_stack_size(8 * 1024 * 1024);
            let ctx = rquickjs::Context::full(&rt).map_err(|e| e.to_string())?;
            let script = TEMML.replace("export { temml$1 as default };", "") + GLUE;
            ctx.with(|c| c.eval::<(), _>(script).map_err(|e| format!("Temml did not load: {e}")))?;
            Ok((rt, ctx))
        })();
        for (latex, display, reply) in rx {
            let answer = match &setup {
                Err(e) => Err(e.clone()),
                Ok((_, ctx)) => ctx.with(|c| {
                    let f: rquickjs::Function = c.globals().get("nbLatexToMathml").map_err(|e| e.to_string())?;
                    f.call::<_, String>((latex, display)).map_err(|_| {
                        let msg: Option<String> = c.catch().as_exception().and_then(|e| e.message());
                        msg.unwrap_or_else(|| "This LaTeX could not be read.".into())
                    })
                }),
            };
            let _ = reply.send(answer);
        }
    }).expect("Temml thread");
    tx
}

/// The MathML for one LaTeX formula (as the editor makes it), or Temml's reason it cannot.
pub fn latex_to_mathml(latex: &str, display: bool) -> Result<String, String> {
    let lost = || "The LaTeX reader stopped.".to_string();
    let tx = WORKER.get_or_init(|| Mutex::new(worker())).lock().map_err(|_| lost())?.clone();
    let (reply, answer) = channel();
    tx.send((latex.to_string(), display, reply)).map_err(|_| lost())?;
    answer.recv().map_err(|_| lost())?
}

#[cfg(test)]
mod tests {
    #[test]
    fn makes_the_editors_mathml() {
        let m = super::latex_to_mathml("x^2", false).unwrap();
        assert!(m.starts_with("<math") && m.contains("<msup>") && m.contains("<annotation encoding=\"application/x-tex\">x^2</annotation>"), "{m}");
        assert!(super::latex_to_mathml(r"\frac{1}{", false).is_err());
    }
}

/// MathML for speech: latex_to_mathml with function names ungrouped, so MathCAT says ln(x) as
/// "the natural log of x" (Version A's browser does this with mathml.js ungroupFunctionNames).
/// Exports (Word) keep latex_to_mathml's MathML unchanged.
pub fn latex_to_speech_mathml(latex: &str, display: bool) -> Result<String, String> {
    latex_to_mathml(latex, display).map(|m| ungroup_function_names(&m))
}

/// Temml writes a function's name and its invisible "apply function" sign as a group of their
/// own (<mrow><mi>ln</mi><mo>&#x2061;</mo></mrow>). MathCAT then says ln(x) as "the natural log
/// of, times x"; without the group it says "the natural log of x". An mrow draws nothing, so
/// only the words change. The rule of mathml.js ungroupFunctionNames: not when the group is the
/// first child of <semantics>, which must stay one element. (Written by Version B, moved here.)
pub fn ungroup_function_names(mathml: &str) -> String {
    const APPLY: &str = "<mo>\u{2061}</mo></mrow>";
    let mut out = String::with_capacity(mathml.len());
    let mut rest = mathml;
    while let Some(end) = rest.find(APPLY) {
        // the <mrow> this group opens with: the last one before it, with no other row between
        let head = &rest[..end];
        let open = head.rfind("<mrow>");
        let nested = open.is_some_and(|o| head[o + 6..].contains("<mrow") || head[o + 6..].contains("</mrow>"));
        match open {
            Some(o) if !nested && !head[..o].ends_with("<semantics>") => {
                out.push_str(&head[..o]);
                out.push_str(&head[o + 6..]);
                out.push_str("<mo>\u{2061}</mo>");
            }
            _ => {
                out.push_str(head);
                out.push_str(APPLY);
            }
        }
        rest = &rest[end + APPLY.len()..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod ungroup_tests {
    use super::*;

    #[test]
    fn function_names_are_not_grouped_apart() {
        // MathCAT said x = ln(x) as "the natural log of, times x" (the author's second look at B)
        let m = latex_to_speech_mathml(r"x = \ln(x)", true).unwrap();
        assert!(m.contains("<mo>=</mo><mi>ln</mi><mo>\u{2061}</mo><mrow><mo"), "{m}");
        let m = latex_to_speech_mathml(r"3\sin(x) + \log_{2} x", false).unwrap();
        assert!(!m.contains("\u{2061}</mo></mrow>"), "{m}");
        let kept = "<semantics><mrow><mi>ln</mi><mo>\u{2061}</mo></mrow><annotation/></semantics>";
        assert_eq!(ungroup_function_names(kept), kept);
    }
}
