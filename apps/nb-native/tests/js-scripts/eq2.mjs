import { latexToPlain } from '../../../../reference/notebook/web/equation.js';
const l = String.raw`f(x) = 2x^{4} - x^{3} - 1|\frac{1}{x^{2}}|\frac{2x}{x^{2} + 1}|y = x\ln(x^{2} + 1)|\sqrt{x + 1}|x \le 4|2\frac{1}{2}|\int_{0}^{1} x^{2}\,dx|f''(x) = \frac{2}{(x - 1)^{3}}|e^{x^{2}}|f''(x) = (2x - 2)(x - 1)^{2} - x^{2} - 2x \cdot 2x - \frac{1}{x} - 1^{4}|y = \frac{1}{x^{2} + 1} \cdot 2x|\lim_{x \to \infty} \frac{1}{x^{2}}|\sin^{2}(x)|\frac{d}{dx} x^{2}`.split('|');
for (const x of l) console.log(JSON.stringify([x, latexToPlain(x)]));
