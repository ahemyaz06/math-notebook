import { fileURLToPath } from 'node:url';
import { registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';
registerHooks({ resolve(specifier, context, next) { if (specifier.startsWith('/sound/')) return { url: pathToFileURL(fileURLToPath(new URL('../../../../reference/sound-lab/public/', import.meta.url)) + specifier.slice(7)).href, shortCircuit: true }; return next(specifier, context); } });
const { texToBlocks } = await import(new URL('../../../../reference/notebook/web/tex.js', import.meta.url).href);
import { readFileSync, readdirSync } from 'fs';
const dir = fileURLToPath(new URL('../../../../reference/notebook/test-fixtures/math/', import.meta.url));
const clean = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === false ? undefined : x)));
const out = {};
for (const f of readdirSync(dir).filter((f) => f.endsWith('.tex'))) {
  const r = texToBlocks(readFileSync(dir + f, 'utf8'));
  out[f] = { title: r.title, blocks: clean(r.blocks.filter((b) => b.type !== 'graph' && !(b.type === 'note' && b.text.startsWith('A TikZ drawing')))) };
}
console.log(JSON.stringify(out));
