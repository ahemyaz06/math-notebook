import { fileURLToPath } from 'node:url';
// Expected answers for draw.rs: the old draw.js (and describeDrawn from graph-edit.js) run on
// scripted drawings. Prints JSON.
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';
registerHooks({ resolve(specifier, context, next) { if (specifier.startsWith('/sound/')) return { url: pathToFileURL(fileURLToPath(new URL('../../../../reference/sound-lab/public/', import.meta.url)) + specifier.slice(7)).href, shortCircuit: true }; return next(specifier, context); } });
const W = new URL('../../../../reference/notebook/web/', import.meta.url).href;
const D = await import(W + 'draw.js');
const { describeDrawn } = await import(W + 'graph-edit.js');
const { exactly } = await import(W + 'graphs.js');

const scenarios = {
  parabola: [['add', -2, 4], ['add', 0, 0, true], ['add', 2, 4]],
  zigzag: [['add', -3, -1], ['add', -1, 2], ['add', 1, -2], ['add', 3, 1]],
  jump: [['add', -2, 1], ['add', 0, 1], ['start', 0, 3], ['add', 2, 3]],
  hole: [['add', -2, -2], ['add', 0, 0], ['add', 2, 2], ['open', 0, 0]],
  refusals: [['add', 0, 1], ['add', 2, 1], ['add', 1, 5], ['add', 1, 6], ['move', 1, 5, 2.5, 5], ['smooth', 0, 1], ['smooth', 1, 5], ['start', 1.5, 7], ['add', -1, 0], ['delete', 1, 5]],
  smooth: [['add', -3, 0], ['add', -1, 2, true], ['add', 1, -1, true], ['add', 3, 1]],
  connect: [['add', -2, 0], ['add', -1, 1], ['start', 1, 1], ['add', 2, 0], ['connect', 0]],
  connectjump: [['add', -2, 0], ['add', 0, 1], ['start', 0, 2], ['add', 2, 0], ['connect', 0], ['open', 0, 2], ['open', 0, 1]],
  away: [['add', -2, 1], ['add', 0, 1], ['add', 2, 1], ['open', 0, 1], ['start', 0, 3]],
  cubicish: [['add', -2, -3, true], ['add', -1, 1, true], ['add', 0.5, 0, true], ['add', 2, 2, true], ['move', 0.5, 0, 0.5, -0.5]],
};
const xs = [-3, -2.5, -2, -1, -0.5, 0, 0.25, 0.5, 1, 1.5, 2, 3];
const clean = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'function' ? undefined : x)));
const about = (f) => ({
  landmarks: clean(f.landmarks()), dots: clean(f.dots()), formulas: clean(f.formulas()), words: exactly(() => describeDrawn(f)),
  limits: xs.map((x) => clean(f.limitAt(x))), lo: f.lo, hi: f.hi, pieces: xs.map((x) => f.piece(x)),
});
const out = {};
for (const [name, ops] of Object.entries(scenarios)) {
  let d = D.emptyDrawing(), active = -1;
  const results = [];
  for (const op of ops) {
    let r;
    const [kind, ...a] = op;
    const on = (x, y) => D.pointAt(d, x, y) || { piece: -1, point: -1 };
    if (kind === 'add') r = D.addPoint(d, active, a[0], a[1], Boolean(a[2]));
    else if (kind === 'start') r = D.startPiece(d, a[0], a[1]);
    else if (kind === 'move') { const p = on(a[0], a[1]); r = D.movePoint(d, p.piece, p.point, a[2], a[3]); }
    else if (kind === 'delete') { const p = on(a[0], a[1]); r = D.deletePoint(d, p.piece, p.point); }
    else if (kind === 'smooth') { const p = on(a[0], a[1]); r = D.toggleSmooth(d, p.piece, p.point); }
    else if (kind === 'open') { const p = on(a[0], a[1]); r = D.toggleOpen(d, p.piece, p.point); }
    else if (kind === 'connect') r = D.connect(d, a[0]);
    if (r.ok) { d = r.drawing; if (r.piece !== undefined && r.piece >= 0) active = r.piece; }
    const { drawing, ...rest } = r;
    results.push(clean(rest));
  }
  const f = D.drawnFunction(d);
  const f1 = D.derivativeOf(f, 'd1'), f2 = D.derivativeOf(f1, 'd2');
  out[name] = { results, drawing: clean(d), drawn: about(f), d1: about(f1), d2: about(f2),
    slopes: d.pieces.map((p, i) => p.points.map((_, j) => clean(f.slopesAt(i, j)))) };
}
out.numbers = ['y = 2x^2 - 3x + 1', 'y = (-2)x + 0.5', 'sin(3x) + 10'].map((t) => ({ t, n: D.numbersIn(t), set: D.setNumber(t, 0, -1.25), set2: D.setNumber(t, 1, 4) }));
out.names = [[], ['f'], ['f', 'g', 'h'], ['f', 'g', 'h', 'p', 'q', 'r', 's', 'u', 'v', 'w']].map((t) => D.nextName(t));
console.log(JSON.stringify(out, null, 1));
