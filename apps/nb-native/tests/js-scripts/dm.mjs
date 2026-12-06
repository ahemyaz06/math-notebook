import { plainToLatex, splitDomain } from '../../../../reference/notebook/web/equation.js';
for (const p of ["y = sin x, [0, 2pi]", "y = sin x on [0, 2pi)", "y = x^2 for 0 < x < 1", "h(t) = 2t, t in [0, 4]", "x in [0, inf)"]) console.log(JSON.stringify([p, plainToLatex(p)]));
try { plainToLatex("y = x, x in {0, 1}") } catch (e) { console.log(e.message) }
console.log(splitDomain("y = sin x, [0, 2pi]").condition);
