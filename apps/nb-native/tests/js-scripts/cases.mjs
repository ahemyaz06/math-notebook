import { fileURLToPath } from 'node:url';
// Expected answers for functions in pieces: 0.8.2.2's makeGraph on \begin{cases} and intervals.
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';
registerHooks({ resolve(specifier, context, next) { if (specifier.startsWith('/sound/')) return { url: pathToFileURL(fileURLToPath(new URL('../../../../reference/sound-lab/public/', import.meta.url)) + specifier.slice(7)).href, shortCircuit: true }; return next(specifier, context); } });
const W = new URL('../../../../reference/notebook/web/', import.meta.url).href;
const { makeGraph } = await import(W + 'graphs.js');
const cases = [
  String.raw`f(x) = \begin{cases} x^{2} & x < 0 \\ x + 1 & x \ge 0 \end{cases}`,
  String.raw`y = \begin{cases} x & x \le 1 \\ 2 - x & \text{otherwise} \end{cases}`,
  String.raw`y = \sin x, \quad x \in [0, 2\pi]`,
  String.raw`f(x) = \begin{cases} x + 1 & x \ne 1 \\ 5 & x = 1 \end{cases}`,
  String.raw`y = \begin{cases} 1 & x < 2 \\ 3 & x > 2 \end{cases}`,
  String.raw`y = x^{2}, \quad 0 < x < 2`,
];
const out = cases.map((c) => { const g = makeGraph([{ text: c, format: 'latex' }], { x: [-5, 5], y: [-5, 5] }); return { latex: c, summary: g.summary, points: g.points }; });
console.log(JSON.stringify(out, null, 1));
