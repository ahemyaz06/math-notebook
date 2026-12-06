import { fileURLToPath } from 'node:url';
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';
registerHooks({ resolve(s, c, n) { if (s.startsWith('/sound/')) return { url: pathToFileURL(fileURLToPath(new URL('../../../../reference/sound-lab/public/', import.meta.url)) + s.slice(7)).href, shortCircuit: true }; return n(s, c); } });
const { pgfToPlain } = await import(new URL('../../../../reference/notebook/web/tex.js', import.meta.url).href);
for (const e of [String.raw`sin(deg(\x))`, String.raw`sin(\x)`, 'ln(x) + log10(x)', 'pow(x, 2) - 1e-3']) console.log(JSON.stringify(pgfToPlain(e)));
