import { latexToOmml } from '../../../../reference/notebook/web/mathml.js';
import { readFileSync } from 'fs';
const nb = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const lat = [...nb.html.matchAll(/data-latex="([^"]*)"/g)].map(m => m[1].replace(/&amp;/g,'&').replace(/&lt;/g,'<').replace(/&gt;/g,'>').replace(/&quot;/g,'"'));
const extra = [String.raw`\int_{0}^{1} x^{2}\,dx`, String.raw`\lim_{x \to \infty} \frac{1}{x^{2}}`, String.raw`\sqrt[3]{x}`, String.raw`\sin^{2}(x) + \cos x`, String.raw`\sum_{n=1}^{\infty} \frac{1}{n^{2}}`, String.raw`\left| x \right|`];
const out = [...lat, ...extra].map(l => [l, latexToOmml(l, true), latexToOmml(l, false)]);
console.log(JSON.stringify(out));