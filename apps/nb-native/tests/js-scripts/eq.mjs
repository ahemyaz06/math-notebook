import { plainToLatex, latexToPlain } from '../../../../reference/notebook/web/equation.js';
const p = ["x^2 + 1","sqrt(x+1)","(a+b)/(c-d)","2x","3*x","x*2","sin x","sin(x)","f'(x) = 8x^3 - 3x^2","x <= 4","int_0^1 x^2 dx","lim x -> inf 1/x^2","2pi x","= (x - 2)(x + 2)","x = 2.","ln(x^2 + 1)","e^(x^2)","|x|","cbrt(x)"];
for (const x of p) console.log(JSON.stringify([x, plainToLatex(x)]));
const l = ["f(x) = 2x^{4} - x^{3} - 1","\frac{1}{x^{2}}","\frac{2x}{x^{2} + 1}","y = x\ln(x^{2} + 1)","\sqrt{x + 1}","x \le 4","2\frac{1}{2}","\int_{0}^{1} x^{2}\,dx","f''(x) = \frac{2}{(x - 1)^{3}}","e^{x^{2}}"];
for (const x of l) console.log(JSON.stringify([x, latexToPlain(x)]));
for (const x of ["x^2 + 1", "sqrt(x + 1)", "1/x^2", "sin(x) + cos(x)", "y = 3x - 2", "f(x) = (x + 1)/(x - 1)"]) console.log(JSON.stringify([x, latexToPlain(plainToLatex(x))]));
