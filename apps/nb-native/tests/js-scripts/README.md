# Scripts that made the expected answers

Each `*_expected.json` in `tests/` was made by running 0.8.2.2's own JavaScript
(`reference/notebook/web`) with Node on the same inputs, so the Rust port is compared with the
old app itself. Run from any folder, for example:

    node draw.mjs > ../draw_expected.json

- `draw.mjs`: drawing on graphs (draw.js), for `draw_expected.json`
- `cases.mjs`: functions in pieces (graphs.js makeGraph), for `cases_expected.json`
- `texgraphs.mjs`: TikZ and pgfplots graphs (tex.js), for `texgraphs_expected.json`
- `tex.mjs`: .tex import blocks, for `tex_expected.json`
- `guide.mjs`: the user guide (guide.js), for `guide_expected.json`
- `lc.mjs`: F9 line check (linecheck.js), for `linecheck_expected.json`
- `omml.mjs`: Word equations (mathml.js), for `omml_expected.json`
- `pgf.mjs`, `eq.mjs`, `eq2.mjs`, `lp.mjs`, `mm.mjs`, `dm.mjs`, `tm.mjs`: single checks
- `probe.mathnb`: the notebook `examples/uia_probe.rs` reads (a heading and two equations).

The scripts map `/sound/` imports to `reference/sound-lab/public` with `registerHooks`.
