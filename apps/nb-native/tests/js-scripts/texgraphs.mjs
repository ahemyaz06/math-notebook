import { fileURLToPath } from 'node:url';
// Expected graphs for textikz.rs: 0.8.2.2's texToBlocks on the old app's TikZ test files.
// Each graph block: its words, window, formulas, dots and curves (without their sample points).
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';
registerHooks({ resolve(specifier, context, next) { if (specifier.startsWith('/sound/')) return { url: pathToFileURL(fileURLToPath(new URL('../../../../reference/sound-lab/public/', import.meta.url)) + specifier.slice(7)).href, shortCircuit: true }; return next(specifier, context); } });
const { texToBlocks } = await import(new URL('../../../../reference/notebook/web/tex.js', import.meta.url).href);
import { readFileSync } from 'fs';
const dir = fileURLToPath(new URL('../../../../reference/notebook/test-fixtures/math/', import.meta.url));
const out = {};
for (const f of ['homework.tex', 'tikz-varieties.tex', 'worksheet-tikz.tex']) {
  const r = texToBlocks(readFileSync(dir + f, 'utf8'));
  out[f] = {
    blocks: r.blocks.filter((b) => b.type === 'graph' || (b.type === 'note' && /TikZ|pgfplots/.test(b.text)) || (b.type === 'paragraph' && /^An empty grid/.test(b.runs?.[0]?.text || ''))).map((b) => (b.type !== 'graph' ? { type: b.type, text: b.text ?? b.runs[0].text } : {
      type: 'graph', summary: b.graph.summary, span: b.graph.span, functions: (b.graph.functions || []).map((g) => g.latex),
      points: (b.graph.points || []).map((p) => ({ kind: p.kind, coordinate: p.coordinate })),
      curves: (b.graph.curves || []).map((c) => ({ kind: c.kind, label: c.label, corners: c.corners, samples: c.samples ? c.samples.length : 0 })),
    })),
    notes: r.notes.filter((n) => /TikZ|pgfplots|plot/.test(n)),
  };
}
console.log(JSON.stringify(out, null, 1));
