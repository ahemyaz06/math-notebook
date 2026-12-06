import { fileURLToPath } from 'node:url';
// Expected answers for guide.rs: 0.8.2.2's guide.js parseGuide and slugger on README.md and
// CHANGELOG.md: every block, and every heading's id.
const G = await import(new URL('../../../../reference/notebook/web/guide.js', import.meta.url).href);
import { readFileSync } from 'fs';
const out = {};
for (const f of ['README.md', 'CHANGELOG.md']) {
  const md = readFileSync(fileURLToPath(new URL('../../../../reference/notebook/', import.meta.url)) + f, 'utf8');
  const blocks = G.parseGuide(md);
  const slug = G.slugger();
  const ids = blocks.filter((b) => b.t === 'heading').map((b) => slug(G.plainText(G.parseInline(b.text))));
  out[f] = { blocks, ids };
}
console.log(JSON.stringify(out));
