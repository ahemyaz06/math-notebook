import { mathmlToLatex } from '../../../../notebook/web/mathml.js';
for (const m of ["<math><mfrac><mn>1</mn><msup><mi>x</mi><mn>2</mn></msup></mfrac></math>", "<math><mi>sin</mi><mo>&#x2061;</mo><mi>θ</mi></math>", "<mml:math><mml:msqrt><mml:mi>x</mml:mi></mml:msqrt></mml:math>",
 "<math><mrow><mo stretchy='true' fence='true'>(</mo><mi>a</mi><mo>+</mo><mi>b</mi><mo stretchy='true' fence='true'>)</mo></mrow><mo>=</mo><munderover><mo>∑</mo><mrow><mi>k</mi><mo>=</mo><mn>0</mn></mrow><mi>n</mi></munderover><msub><mi>c</mi><mi>k</mi></msub></math>"]) console.log(JSON.stringify(mathmlToLatex(m)));
