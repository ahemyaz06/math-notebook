import { latexToMathml } from '../../../../reference/notebook/web/mathml.js';
for (const l of [String.raw`f''(x) = \frac{2}{(x - 1)^{3}}`, String.raw`y = x\ln(x^{2} + 1)`, String.raw`\lim_{x \to \infty} \frac{1}{x^{2}}`, String.raw`\int_{0}^{1} x^{2}\,dx`, String.raw`\sqrt[3]{x}`, String.raw`\left| \frac{x}{2} \right|`]) console.log(latexToMathml(l, true) + "\n");
