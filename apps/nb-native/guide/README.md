# Math Notebook user guide

Math Notebook is a document editor for maths that works like Word and reads well with NVDA
and MathCAT. You write notes and homework, type equations as plain text, explore graphs by
sound, draw your own graphs, open course PDFs and LaTeX files, and hand in Word or PDF files.

This is a beta: it is updated often and some parts are not finished yet. The section "What does
not work yet, and what is not tested" says which. Help > About shows your version; new versions
are on the releases page.

In the app, Help > User guide opens this guide in a window of its own. Each part starts with a
heading, so H goes from part to part and the Contents list links to each one. Alt+Tab goes back
to your document, and Escape closes the guide.

## Start here: your first ten minutes

You do not need to learn everything at once. These six steps cover most of a normal day.

1. Open MathNotebook.exe in the folder you extracted it to. The cursor is in an empty document. NVDA stays in focus mode, as in Word.
2. Type a line of maths as plain text, for example y = x^2 - 4, and press Ctrl+Shift+E.
   It becomes a real equation that MathCAT can read.
3. Press Ctrl+G on that equation. Graph mode opens. Press Space to hear the curve, J and K to
   step along it, I to hear a description, and Escape to go back to your document. Ctrl+Enter
   there opens a menu of everything else, so you do not have to remember the keys.
4. Press Shift+Enter. The equation is copied onto a new line, ready to change: this is how you
   work a problem one step at a time. After changing it, press F9 to check that the new line is
   still the same maths as the one above.
5. Press Ctrl+S to save. To hand it in, press Ctrl+Shift+W for a Word file.
6. When you are ready to learn the graph sounds, open Help > Sound guide and lessons. The
   lessons take one idea at a time.

If you forget a key: F1 lists every key in the app. In graph mode, F1, H or the question mark
lists the graph keys. Every command is also in the menus
(press Alt), with its key written beside it.

## The keys you will use most

- Ctrl+Shift+E: make the line (or the selection) an equation, or an equation plain text again. It says which: "Equation." or "Plain text."
- Ctrl+E: change the equation at the cursor, in a box, as plain text.
- Shift+Enter: copy the equation above onto a new line.
- F9: check this line against the line above.
- Ctrl+Shift+R: read the current line with its equations spelled out.
- Ctrl+G: open the equation's graph in graph mode.
- Ctrl+Shift+G: make an empty graph to draw on.
- Ctrl+Shift+I: import a PDF (File > Import).
- Ctrl+S: save (a notebook never saved asks where). Ctrl+Shift+S: save as. Ctrl+Shift+W: save as
  Word. PDF and web page are in File > Save as.
- Ctrl+Z and Ctrl+Y: undo and redo anything, equations included.
- F1: every key.

## The menus and the toolbar

Press Alt for the seven menus: File, Edit, Insert, Format, Math, Tools and Help. Related commands
are grouped in submenus: File > Import, File > Save as, Edit > Go to, Format > Table, Math > Graph
and Tools > Teacher. Settings is in the Tools menu (Ctrl+comma).

File > Import has one item for each kind of file Math Notebook can read: PDF (Ctrl+Shift+I) and
LaTeX (.tex). Each opens a file box that shows only that kind of file. "Any file it can read" opens
one box for both, and the file's ending says how it is read. Word documents and web pages can be
saved (File > Save as) but not imported.

A small toolbar sits above the document: paragraph style, bold, italic, underline, bullets,
numbering, Equation, Graph, Draw and Check line. It is a single Tab stop; the arrow keys move
along it, and F6 goes between the toolbar and the document.


## Writing

The keys are Word's, so most of what you know from Word works here.

- Bold, italic, underline: Ctrl+B, Ctrl+I, Ctrl+U. The status line says "Bold on" or "off".
- Headings: Ctrl+Alt+1, 2 and 3 for levels 1 to 3. Ctrl+Alt+0 goes back to normal text.
- Lists: Ctrl+Shift+L for bullets, Ctrl+Shift+7 for numbers. Tab and Shift+Tab move an item in
  and out a level. Enter on an empty item ends the list. With several lines selected, headings and
  lists change all of them.
- Tables: Insert > Table asks for columns, rows and a header row. Tab and Shift+Tab move between
  cells, Tab in the last cell adds a row, and Enter adds a row below. Format > Table adds and deletes
  rows and columns; Delete and Backspace only change the words in the cells.
- Page break: Ctrl+Enter.
- Find and replace: Ctrl+F finds (Enter goes to the match), F3 and Shift+F3 find again, Ctrl+H
  replaces one or all. Tools > Word count counts words.
- Pasting: text from a web page keeps its headings, lists, tables, bold and italic, and its
  maths (MathML) becomes real equations. Ctrl+Shift+V pastes plain text only. What you paste into
  a table's cell becomes one line.
- Copying a graph: select its whole line (Home, then Shift+Down), then Ctrl+C or Ctrl+X. In the
  same window it is pasted as a graph of its own, as it was when you copied it. In another window
  or program only its words are pasted.
- Printing: Ctrl+P.

### Undo, saving and recovering work

- Ctrl+Z undoes and Ctrl+Y (or Ctrl+Shift+Z) redoes every kind of change: typing, equations,
  lines copied down, tables, Replace and spelling fixes. Typing counts as one step until you move
  the cursor or use a command. Up to 500 steps are kept for the open document.
- Ctrl+S saves a notebook file (.mathnb).
- If the app or the computer crashes, your unsaved work is kept as a draft, even for a document
  you never saved. The next time you start, choose a draft to recover, or later use File >
  Recover unsaved work. It opens as an unsaved copy; press Ctrl+S to choose where to keep it.

### Spelling

- F7 goes through the misspelled words from the cursor on, as in Word. Each word is read with its
  line. Choose a suggestion with the arrow keys and press Enter, or press Tab to reach Change to (your own
  word), Change, Change all, Ignore, Ignore all and Add to dictionary. A doubled word ("the
  the") can be deleted.
- Alt+F7 jumps to the next misspelled word and reads its suggestions, without opening the box.
- It is the Windows spell checker, so Add to dictionary also teaches Word and Edge. Equations,
  graph descriptions and maths names such as sin, ln and arcsin are not checked.

### Moving around without browse mode

The document is one edit field, as in Word, so you can stay in focus mode the whole time.
(NVDA+Space still switches to browse mode whenever you want it.)

- Ctrl+PageDown and Ctrl+PageUp: next and previous heading.
- Ctrl+Shift+H: a list of all the headings.
- F8 and Shift+F8: next and previous review note (notes left by PDF import).
- Ctrl+F: find text.
- Ctrl+Shift+R: read the current line with equations spelled out.

## Maths

### Making an equation

- Type maths as plain text, such as (x^2 - 4)/(x - 2) or sqrt(x+1), then press Ctrl+Shift+E.
  The line (or just your selection) becomes a real equation.
- Alt+= opens a box to type a new equation in.
- LaTeX works too: type it, or switch to it with Ctrl+L while editing an equation.
- The two can be mixed on one line: \frac{1}{2}x^2 + sqrt(x) becomes one equation, with a real
  square root.
- A line can start with = to carry on from the line above, as in factoring: write x^2 - 4, and
  on the next line = (x - 2)(x + 2). F9 on that line says whether the two are equal.
- A few things to know about how plain text is read: 1/2x is a half times x (write 1/(2x) for
  one over 2x); f(x)/g(x) is f of x over g of x; sin 2x is the sine of 2x, and sin x * x is sin x
  times x; sin x (x + 1) is sin x times the brackets, but sin 2(x + 1) is the sine of all of it;
  -x^2 is minus x squared (write (-x)^2 for the other); 2^3^2 is 2 to the power 9; x_max and x_min
  are names, x with a small max or min.
- Derivatives and integrals are typed as they are said: dy/dx, d/dx (x^2 + 1), d^2y/dx^2,
  int x^2 dx, int_0^1 x^2 dx. Any letter can follow the d, as in dr/dtheta or int w^2 dw.

### Signs for logic, sets and whole numbers

For discrete mathematics, type the word and it becomes the sign. NVDA then says the sign's name.

- Logic: p and q, p or q, not p, p xor q, p implies q, p iff q (if and only if), therefore q.
  "And" goes before "or", and "implies" and "iff" come last, so p or q implies r means
  (p or q) implies r. Brackets work as usual: not (p and q).
- For all and there exists: forall x in integers, x^2 >= 0. Also exists x, and not exists x.
  "For all x" and "there exists x" with a space work too. exists! x means that there is exactly
  one.
- Sets: x in A, x not in A, A union B, A intersect B, A setminus B (what is in A but not in B),
  A times B, emptyset. A subseteq B: every member of A is in B. A subset B: the same, and most
  books mean that A and B are not equal. overline(A) or bar(A) draws a line over A, for its
  complement.
- Sets with their members or their rule: {1, 2, 3}, and {x in integers | x > 0}, the set of all x in
  the integers such that x is greater than 0. The sets of numbers are naturals, integers,
  rationals, reals and complexes.
- The size of a set, how many things are in it: |A|, |A union B|, |{1, 2, 3}|. You hear "size of".
  Bars around a number or a function are its absolute value, as in calculus.
- Whole numbers: 3 divides 12, 5 not divides 12, 17 mod 5, 17 equiv 5 (mod 12), gcd(12, 18),
  lcm(4, 6), and n choose k or binom(n, k).
- Probability: Pr(A), and Pr(A | B), the probability of A given B.
- Others: f circ g (f composed with g), deg(v), a sim b, G cong H, chi(G), psi(n).
- A matrix, numbers in rows and columns, is typed row by row. Each row has its own square brackets,
  and there is one more pair around all of them: [[1, 2], [3, 4]] has 1 and 2 in its first row, and
  3 and 4 in its second. ([[1, 2], [3, 4]]) draws round brackets around it, and |[[1, 2], [3, 4]]|
  is its determinant. Every row needs as many numbers as the first.

Things to know:

- Between two comparisons, such as x = 2 or x = 3, "or" and "and" stay words, as calculus books
  print them. In logic and with sets they are the signs.
- A line with ordinary words, such as "A is a subset of B", stays text.
- F9 and graphs do not work with these signs or with a matrix: F9 says "Could not check", and Ctrl+G says which sign
  cannot be graphed.

### Reading and changing an equation

- NVDA reads each equation where it stands, in MathCAT's words, once per line, as it does in Word:
  for example "y is equal to, the natural log of x". Browse mode works too (NVDA+Space). This is
  Tools > Settings > Reading, "NVDA reads equations inside the document", on at first.
- With that setting off, the notebook says the equation when the cursor reaches it, through the
  status line, in NVDA's own MathCAT words with your NVDA maths settings. Without NVDA's MathCAT it
  says the typed form, "Equation: y = ln(x)". Tools > Settings > Reading can choose the typed form,
  or turn this off.
- An equation is one piece of the text: the arrow keys go past it, typing inside it is refused
  ("Inside an equation. Press Control+E to edit it."), and Backspace or Delete removes it whole.
- Ctrl+E edits it in a box as plain text. An equation that plain text cannot hold whole, such as
  one with a hat over a letter or with words in it, opens as LaTeX, and the box says so. Enter with
  nothing changed leaves the equation exactly as it was. Enter beside an equation starts a new line.
- Ctrl+T turns an equation back into plain text, Ctrl+L into LaTeX text. Ctrl+Shift+E makes
  either one an equation again; if you changed nothing in it, it is the very same equation.
  Ctrl+Shift+E on an equation also gives its text: plain, or LaTeX when plain text would lose part
  of it.
- Letters in equations reach NVDA as plain letters, so it says "x", not "x normalized". They
  still look italic on screen.
- Saying equations can be turned off in Tools > Settings > Reading.

### Working a problem line by line

- Enter after an equation always starts a new line.
- Shift+Enter (or F11) copies the nearest equation above down: onto this line if it is empty,
  otherwise onto a new line below. Change it to make your next step.

### Checking a step with F9

Press F9 on an equation to hear whether it is still the same maths as the equation above it.
It works the two lines out at the same fixed numbers (inside the interval, if the line has one).
It uses rules, not AI, and it never tells you the answer. Some examples:

- Under (x+1)^2, the line x^2 + 1 gives: "Not the same as the line above. At x = 1.7 the line
  above is 7.29 and this line is 3.89".
- Under x^2 = 2x, the line x = 2 gives: "the line above has x = 0, which is missing here".
  Several answers can be listed: x = 2, x = -2. The word or works too: x = 2 or x = -2.
- An interval holds for the lines under it, so answers outside it can be left out. Write it on a
  line of its own, 0 <= x <= 2pi, or after the function, f(x) = x^3 - 3x on [0, 2].
- sin x = 1/2 has answers without end. Give those of one turn, x = pi/6, x = 5pi/6, or all of them
  with a letter for any whole number, x = pi/6 + 2pi n, x = 5pi/6 + 2pi n.
- Inequalities must be true for the same numbers. Two parts are joined with or: x < -1 or x > 1.
- f'(x) = ..., y' = ... and dy/dx = ... are compared with the slope of the function above, and
  f''(x), y'' and d^2y/dx^2 with its second derivative. Any letter works: dy/dt, dr/dtheta. When y'
  could be over more than one letter, as under y = uv, it asks you to write dy/du or dy/dv.
- d/dx (...) = ... is compared with the slope of what is in its brackets. Without brackets, d/dx
  takes all that is multiplied after it: d/dx x^2 sin x is the slope of x^2 sin x. Square brackets
  stop it: d/dx [x^2] sin x is the slope of x^2, times sin x.
- Letters that change with another one are noticed. Under x^2 + y^2 = 25, the line
  2x + 2y dy/dx = 0 is right. Under V = s^3, the line dV/dt = 3s^2 gives: "s changes with t, and
  ds/dt is missing". Numbers for one moment go on lines of their own: s = 2, then ds/dt = 5.
- Lines that only say what a letter is, such as u = x^2, du = 2x dx or y = 50 - x, are passed over:
  the next step is compared with the line before them. Under int 2x cos(x^2) dx and u = x^2, the
  line int cos u du gives: "With u written above: same as the line before it."
- Lengths, areas, masses and other sizes are taken as positive when a line is right only then, and
  it says so: "Right for positive numbers, not for all".
- Delta x is one letter, as in (f(x + Delta x) - f(x))/Delta x.
- Limits and integrals are worked out with numbers, for example `lim_(x->2) ... = 4` (or
  `lim x -> 2 ... = 4`, without brackets) and `int_0^1 x^2 dx = 1/3`. A limit too slow to see
  in numbers, such as ln(ln x) as x grows, is said to be one the check cannot tell. An integral
  with no limits is checked by taking the slope of your answer.
- Under f(x) = x^2, the line f(3) = 9 gives: "Right: with f written above, the two sides of this
  line are equal."
- It also notices when one line has a value where the other has none, such as (x^2 - 4)/(x - 2)
  and x + 2 at x = 2.

A line that starts with = (an equation, or still text) must be equal to what the line above ends
with: "Equal to the line above", or "Not equal to the line above" with the numbers. Each line of
a factoring can start with =, one under the other. Words or a heading end
a piece of work, so a new problem is not compared with the last one. When it cannot tell (a sum
that goes on to infinity, a limit that settles too slowly, a name it has no value for such as
x with a hat, a function that no line above gives, an integral that takes too long) it says
"Could not check" instead of guessing. Matching at every number it tries is strong evidence, but
not a proof.

### Comments

Anything after # or // is a comment, as in programming, and never becomes maths. Type
y = x^2 # the parabola and press Ctrl+Shift+E: y = x^2 becomes the equation and "# the parabola"
stays as words beside it. This also works in the equation box and the graph box. In LaTeX text,
% starts a comment too (write `\%` for a percent sign).

Comments are never copied down or graphed. They stay ordinary words in the line, after the
equation.

### Intervals

Write where an equation applies right after it, the way your class writes it:

- y = sin x, [0, 2pi]
- y = sin x on [0, 2pi)
- y = tan x, x in (-pi/2, pi/2)
- y = x^2, [0, inf)
- y = x^2 for 0 < x < 1, or y = x^2 {0 < x < 1}

A square bracket keeps that end; a round bracket leaves it out. Or put the cursor on an equation
and press Ctrl+Shift+D (Math > Interval for the equation), then type [0, 2pi], (0, pi], 0 to 2pi or
0 < x <= pi. An empty box takes the interval away. The equation then shows x ∈ [0, 2π], and its
graph is drawn only on that interval.

### Converting between plain text, LaTeX and MathML

Ctrl+Shift+M opens the converter. It changes plain text, LaTeX and MathML into each other, in any
direction, and updates as you type; the result is said after a short pause. Control+Enter copies
the result, and "Insert as equation" puts it in the document. All conversions are done by rules, not
AI. The Word equations were checked against Microsoft's own converter in Word on 119 equations.

## Graphs

### Making a graph

- From an equation: press Ctrl+G on it (plain text, LaTeX, or a piecewise function written with
  \begin{cases}). A graph line is put under the equation and graph mode opens.
- From several equations: Insert > Graph from equations (or Graph on the toolbar). Type one
  function on each line, as plain text or LaTeX (the equations on your line are already there),
  then press Control+Enter. Tab goes between the functions in graph mode.
- To draw your own: Ctrl+Shift+G (Insert > Graph to draw on, or Draw on the toolbar) makes an empty
  graph from minus 5 to 5 and opens it ready to draw on. See "Drawing a graph" below.

Any letter can be the one that changes, not only x. The letter on its own side of the = goes up,
and the other letter goes across:

- A = 1200 - 4y^2: y goes across, A goes up. You hear "y 2, A 1184", and "crosses the y-axis at
  y = 17.32" where A is 0.
- x = 100 - 4y: x as a function of y. y goes across and x goes up, the other way round from usual.
- h(t) = -16t^2 + 64t: t goes across, y goes up. A(y) = 100y - 4y^2: y across, A up.
- It can be written either way round: 1200 - 4y^2 = A is the same as A = 1200 - 4y^2.
- An interval or pieces use the same letter: A = 1200 - 4y^2, [0, 17.32], or for 0 < y < 17.32, or
  t in [0, 4].
- y = 100 - 4y has y on both sides, so it is an equation to solve, not a graph; the notebook says
  so. To graph 100 - 4y as y changes, give the height another letter: x = 100 - 4y.
- All the functions on one graph share the letter that goes across.
- Every other letter needs a number. y = mx + b is not graphed: the notebook names m and b, and you
  type numbers in their place, such as y = 2x + 1. It also says so when there is something in the
  equation that a graph cannot work out: an integral, a limit, a derivative, max, or f(x) with no
  formula for f.

The window is chosen for you: it covers every hole and jump, the zeros, peaks and valleys up to
100 away (y = 100 - 4x shows x from minus 5 to 30, to reach its zero at 25), and the height fits
the curve. A function with an interval is drawn only there, with a solid dot at an end it keeps
and an open dot at an end it leaves out, and the window fits the interval. In graph mode, W makes
the graph wider (see "The size of the graph" below).

The graph line in the document tells the graph from left to right, the way the eye follows it: where
it starts, which way it goes, what it crosses on the way, and where it turns, jumps or ends. For
y = x^2 - 4: "starts at the left edge, goes down across the x-axis at x = minus 2 to a valley at 0,
minus 4, on the y-axis; goes up across the x-axis at x = 2 to the right edge". A graph with many
waves is told for its first part, then how many peaks and valleys it has in all. A graph keeps its
line to itself: what you type at the start of the line goes on a new line above it, and what you type
at the end goes on a new line below. When a teacher
hides the peaks and valleys, which way the graph goes is not told either.

The graph itself is drawn on the same line, above the words, and drawn again when you change it. When
you come to the line you hear all of it: "Graph: Description: ...". Anywhere on it, Enter opens the
graph and F4 shortens the description or shows it again. It is one line of ordinary text: Left and
Right read it by character, Shift with the arrow keys selects part of it or (Shift+Down) all of it,
and Ctrl+C copies. You cannot type in it, because the program writes it from the graph. Select all of
it and press Delete to remove the graph.

A graph read from a PDF has a long description (where the curve starts, turns and crosses), so
its line starts with the first sentence only:

- F4 on the graph's line: show the whole description, or hide it again.
- Shift+F4: the same for every graph in the document.
- F2: the numbers in these descriptions, rounded or as read. Rounded is the nearest half when the
  number is very close to it, otherwise one decimal: 1.01 is 1, 3.49 is 3.5, 2.71 is 2.7. As read
  is what was measured from the drawing, to two decimals. The choice is kept.

### Listening to a graph: the graph mode keys

Enter on a graph line (or Ctrl+G) opens graph mode. Escape goes back to the same place in your
document. Most of these keys are also in Math > Graph.

You do not have to remember them: Ctrl+Enter (or M) opens a menu of
everything you can do where you are. Each item says its own key, so you learn the keys as you go.
Up and Down move in the menu, and Enter or Space does the command. An item that says "submenu" opens
another menu: Right arrow, Enter or Space opens it, and Left arrow or Escape goes back to the menu
before. Escape in the first menu closes it. A letter goes to the next item that starts with it.
While drawing is on, M is the drawing menu and Ctrl+Enter is still this one.

The menu is short, and most commands are in its five submenus:

- Points of interest: next and previous point of interest, every point of interest said in one go, go to an x
  you type, the start and the end of the curve.
- This function: slope, limits, bend, its asymptotes, describe.
- Derivatives: add the derivative or the second derivative as a curve of its own (or take them
  away), where it rises and falls, where it is concave up and concave down.
- Lines: tangent, normal, secant, a horizontal line y = a number, the asymptotes as lines, and
  writing a line into the document.
- More: the lowest and highest note, the slope sound, the step, wider and narrower, the difference
  of two functions.

Moving along the curve:

- J and K: step back and forward along the curve. The point is read when you stop.
- Where a curve ends, J and K stop and say "The curve ends here". On a graph from a PDF or a
  picture, an arrow drawn at the end means the curve goes on: you hear "An arrow shows the curve
  continues beyond the edge of the graph" instead. A curve that the picture's edge cuts off says
  "The curve reaches the edge of the graph".
- Space: play the curve from where you are. Space again stops and reads the point.
- Period and comma: next and previous point of interest (zeros, peaks, valleys, corners, dots,
  inflection points, and where it crosses another function). An inflection point has no sound of
  its own; it is said when you land on it: "inflection point at 2, minus 16".
- Home and End: the two ends of the curve.
- F: change the step size (0.1, 0.25, 0.5 or 1; on a wide graph also longer steps, up to a tenth
  of its width).
- D: turn the slope sound on or off (see "What the sounds mean" below).

Asking questions:

- V: read the point you are on.
- I: describe the whole graph.
- S: the slope here, for example "slope 2, rising", "flat" or "vertical". At a corner you hear
  both sides; at a jump, "the curve jumps here".
- L: the limits from the left and the right and the value here, then what that means: continuous,
  a hole, a jump, a vertical asymptote, or the curve is only on one side.
- B: how the curve bends where you are, from the second derivative, and the inflection points on the
  graph (where the bending changes). On y = x^4 - 4x^3 at x = 1: "concave down, bending downward like
  a cap. The second derivative is minus 12. Inflection points on this graph: 0, 0 and 2, minus 16."
  A corner where the bending changes (|x^2 - 4| at 2) is not an inflection point, and neither is an
  asymptote (1/x at 0); a vertical tangent can be one (the cube root at 0). It works on formulas and
  on drawings (to check a sketch: "concave up on the left"), not on curves read from a PDF picture.
- N: play the lowest note, zero and the highest note of this graph, with the numbers they stand
  for. (While drawing is on, N starts a new piece instead.)

In the submenus (no keys of their own):

- Where it is concave up and concave down: every stretch of the graph, from the second derivative,
  then the inflection points. On y = x^3 - 3x shown from minus 5 to 5: "concave down from x = minus 5
  to 0; concave up from x = 0 to 5. Inflection point at 0, 0." Where the function has no value the
  stretch stops: on 1/(x - 2) + 1, "concave down from x = minus 5 to 2; not defined at x = 2;
  concave up from x = 2 to 5".
- Where it rises and falls: the same, from the first derivative. On y = x^3 - 3x: "rising from
  x = minus 5 to minus 1; falling from x = minus 1 to 1; rising from x = 1 to 5".
- Its asymptotes: vertical (x = 2), horizontal (y = 1, and on which side) and slant (y = x for
  (x^2 + 1)/x). "Add its horizontal and slant asymptotes as lines" puts them on the graph like a
  tangent line: Tab goes to them, E writes one into the document, Backspace takes it back. A
  vertical asymptote is not a function of x, so it is said and not added; period and comma stop at it.
- The derivative and the second derivative as curves: the same as the apostrophe while drawing, but
  for any written or drawn function, without drawing. They are kept in the graph.
- A horizontal line, y = a number you type: you hear where it meets the curve, for example "It meets
  y = x^2 - 1 at x = minus 2 and x = 2". Handy for "where is f(x) = 3?".
- Go to an x you type, and every point of interest of this function said in one go.

Tangent, normal and secant lines:

- T: add the tangent line to the curve where you are. You hear its equation, for example "Tangent
  line at x = 1, where y is 1: y = 2x minus 1". Where there is no single tangent (a corner, a jump,
  the end of the curve, a vertical tangent) it says why and adds nothing. (While drawing is on, T
  changes an equation's numbers instead; use the menu.)
- Shift+T: add the normal line where you are, the line through the point at a right angle to the
  tangent. Its slope is minus 1 over the tangent's slope: on y = x^2 at x = 1 the tangent has slope
  2, so you hear "Normal line at x = 1, where y is 1: y = minus 0.5x plus 1.5". Where the tangent is
  flat the normal is a vertical line, which is said and not added; where the tangent is vertical
  the normal is flat. (While drawing is on, use the menu.)
- In the menu, "Add a secant line through this point and another one" asks for the other x. You
  hear its equation and its slope, which is the average rate of change between the two points.
- A line is a function on the graph like the others: it is drawn in the picture, Tab goes to it, and
  it has its own sound. Stepping along the curve, the place where the tangent touches, and the
  places a secant or a normal crosses, are points of interest. Several lines can be on the graph at once.
- Backspace (or Delete) takes back the last line or curve you added, and says which. The menu can
  also remove all the lines. They are not saved in the graph: they are gone when you leave graph
  mode.
- E: write the line in your document, under the graph, so you keep it: "Normal line to y = x^2 at
  x = 1:" and then the equation, y = -(1/2)x + 3/2. Fractions stay fractions; numbers that are not
  a simple fraction (the tangent to sin x) are written to four decimals, and you hear that they are
  rounded. On a line, E writes that line; on the curve, the newest line made from it. A second line
  goes under the first. (While drawing is on, use the menu.)

More than one function:

- Tab and Shift+Tab: next and previous function. Each function has its own sound, and its note
  plays where you are, so you hear at once whether it is higher or lower than the one you left.
- Minus: the difference between this function and the one you came from, as a curve of its own:
  above zero where this one is higher, zero where they cross. Minus again takes it away.

Moving freely:

- Arrow keys: move anywhere on the graph. When you land on a curve its tone plays and the point is
  said as "on" that function. C puts you back on the function.

The size of the graph (for a graph you already have):

- W: twice as wide, to hear more of the curve. minus 5 to 5 becomes minus 10 to 10; a graph that
  starts at 0 keeps starting there and grows to the right (0 to 20 becomes 0 to 40).
- Shift+W: half as wide, to hear a part of it closely.
- In the menu, "Type the size of the graph": type x from and to, such as -50, 50. Add y from and to
  after them, or leave those out and the height fits the curves.
- For a graph of equations the height is fitted to the curves again each time. The document keeps
  the new size, and the graph's line says it. A very wide graph gets a longer step, so it is not
  hundreds of key presses across. (While drawing is on, W is drawing's own size box.)

The question and the equation:

- Q: read the question the graph belongs to: the nearest line with words above the graph in your
  document (Ctrl+G puts the graph just under the equation, so this is the line above that).
- On the screen, for anyone looking with you, graph mode shows the question at the top, then the
  graph's equations as maths, then the graph itself as big as the window allows, with each axis's
  letter at its end.

A function with a formula, or one you drew, is said to two decimals: y = x² at 0.5 is "0.25", a
zero at 1.73 is "1.73". A curve read from a PDF is measured from its drawing, so its numbers are
rounded: the nearest half when the number is within 0.06 of it, otherwise one decimal (1.97 is
"2", 2.71 is "2.7").

### What the sounds mean

You do not need to memorise this: Help > Sound guide and lessons teaches it with eleven short
lessons, one idea each, and has a quiz.

- Higher on the graph is a higher note. The lowest note is always the bottom of the graph and the
  highest note its top, whatever the numbers are, so a curve that climbs to 200 is as easy to hear
  as one that climbs to 2.
- Each step slides into its note along the curve: a steep step is a long slide, a flat step has
  none. Nothing slides across a jump.
- Below zero the sound is rounder. At zero a quiet octave rings with the note.
- Left and right are heard in stereo: the left of the graph in your left ear.
- While playing with Space, a soft bass line plays the same note an octave lower, so the steps
  feel joined up.
- Points of interest have simple sounds in this version: a peak, two short notes going up; a
  valley, two going down; crossing the x-axis, two short notes at zero; the y-axis, one short note;
  a corner or an inflection point, a low note then a high one; a dot, a hole, a jump, an end or an
  asymptote, the top note then the bottom note (the words say which). 0.8.2.2's own sounds for them
  (a bump, wind, a chime) are not made yet.
- The slope sound (D): after each step's note comes a second, softer note for the slope. High means
  rising, the middle note means flat, low means falling. At a peak or a valley it passes the middle
  note. The step's note fades first, so you never hear the two together.

Tools > Settings > Graph sound has the step, the playing speed, the slope sound, and steps that
sound at once with no slide.

### Drawing a graph

Ctrl+D in graph mode turns drawing on and off, on any graph (also Math > Graph > Draw on the graph).
Ctrl+Shift+G in the document makes an empty graph with drawing already on.

Two keys do most of the work:

- Arrow keys move the cursor, and Enter puts a point there. Each new point is joined to the last
  one, and you hear what you made: "Point at 1, 2. Line from 0, 0: slope 2, rising", and "Peak at
  1, 2" when the next point makes one.
- M (or Enter on a point you already put) opens a menu of everything you
  can do at that place. Each item says its own key, so you can learn the keys from the menu as you
  go. Arrow keys move in the menu, Enter chooses, Escape closes it.

The other keys, for when you know them:

- Period and comma: next and previous point you put down.
- On a point: G moves it with the arrow keys while the graph follows (Enter puts it down, Escape
  puts it back). R makes the curve smooth there, or a sharp corner again. O makes it an open or a
  solid dot. Delete removes it.
- Away from a point: R chooses whether new points are joined by straight lines or smooth curves.
- N starts a new piece, not joined to the rest. Starting it at the same x where another piece ends,
  at a different height, makes a jump; one of the two dots is open. The menu can connect pieces.
- E adds an equation (it is checked first; one that cannot be graphed is refused with the reason).
  T plays with its numbers: Left and Right choose a number, Up and Down change it, and the curve's
  note moves with it. Escape when done.
- An arrow key at the edge says so; pressed again it makes the graph one unit bigger. W sets the
  size with numbers.
- Backspace takes back the last thing you did, whatever it was, and says what: "Undone: the point
  at 1, 2 is taken away". Press it again for the thing before. Delete away from a point does the
  same (on a point, Delete deletes that point). Ctrl+Z is the same undo, and Ctrl+Y does it again.
- All the graph mode keys still work while drawing: Space plays what you drew, I describes it, S
  and L give the slope and limits.

A drawing always stays a function of x. A second point straight above or below another, a piece
over a stretch that is already drawn, a vertical line, or a point moved past its neighbour is
refused, and you hear why. Smooth parts only rise or only fall between two points, so every peak
and valley is exactly at a point you put down. A corner, a smooth point and a corner make a true
parabola. The menu tells you the formula of the line or curve under the cursor (y = 2x + 1).

Several functions on one graph: in the menu, "Start a new function to draw" adds g(x) next to f(x),
then h(x). Each is its own function, so they may cross. Tab goes between them, and Enter draws on
the one you last went to (what is said then starts with its name, "g(x): Point at 2, 1").

The menu can also make the graph's line in the document show the equations instead of the
description: each drawn part's formula and where it applies (y = 2x from x = 0 to 1). The same
item switches back. The file keeps your points.

On screen: a square for a corner or an end, a circle for a smooth point, a hollow circle for an
open dot, dashed lines for what Enter would draw, and lines from the cursor to both axes.

### Derivatives as curves

With drawing on (Ctrl+D), apostrophe (or the menu) adds the derivative of the selected function as
a curve of its own and selects it, so Space plays it and J and K step along it. Press apostrophe on it again for
the second derivative; a third time takes both away. The derivative follows its function when you
move a point or change a number.

- For a drawing it is exact. A straight line gives a flat stretch at its slope. A sharp corner has
  no slope, so the derivative jumps there, with an open dot on each side. A smooth point gives one
  value.
- For an equation it is worked out by the rules of calculus (power, product, quotient and chain
  rule, and the derivatives of sin, ln, e^x and the rest), so it is exact: the second derivative
  of x^2 + 1000 is 2 everywhere. S on an equation uses the same rules. Where the function has a
  corner, a jump, a hole or an asymptote, the derivative has no value. Where the rows of a
  function in pieces meet smoothly (x^2 up to 1, then 2x - 1), the derivative is there, with the
  slope both rows come to.
- A derivative often goes outside the graph: under y = x squared, shown from minus 2.5 to 30, the
  derivative runs from minus 10 to 10. Such a curve has a scale of its own that reaches as far as it
  does, so it is as clear to hear as the function. Tab then says "on its own scale", its notes are
  not higher or lower than the other functions' in the same way, and N plays its lowest and highest
  note. The same holds for a difference made with minus.

## Matrices

A matrix is a block of numbers in rows and columns. Rows go across, columns go down, and "2 by 3"
means 2 rows and 3 columns. The number in row 1, column 2 is called the entry 1, 2.

Ctrl+Alt+M, or Insert > Matrix, opens an empty one with 5 rows and 5 columns. You begin at row 1,
column 1:

- Type a number, such as 24, and press Right for the next column. Enter is only for the next row: it
  goes to its first column. What you type on a full cell takes the place of what was there.
- The arrows go from cell to cell and say what is in each. Home and End go to the first and last
  column. Space says the row and the column again.
- Tab goes to the number of rows, Tab again to the number of columns, and once more back to the
  cells. Up and Down change the number by one, up to 20. When you take a row away that had numbers,
  you hear so, and Up brings it back with them.
- You do not have to set the size first. Empty rows and columns at the end are left out, unless you
  chose the number yourself.
- A cell can hold a fraction, a power or a letter too: 1/2, x^2, a. Only j and k are commands: press
  F2 first to type them. F2 is for spaces too, and ends when you leave the cell.
- Ctrl+Enter puts the matrix in the document, as an equation. When a cell between the numbers is
  empty, or cannot be read, you are told and taken to it; nothing is filled in for you.
- Escape goes back without it. When you have typed something, it asks you to press Escape again.

To hear a line of numbers:

- J reads the row you are in, and Ctrl+J the column.
- Shift+J reads the diagonal through your cell, down to the right, with the row and column of each
  number. Shift+J again reads the one down to the left.
- K multiplies the numbers of the line you read last: "Main diagonal: 1 times 4 is 4".

For example, a 2 by 2 matrix has a number called its determinant: the product of the main diagonal
minus the product of the other one. In the matrix with 1, 2 in the first row and 3, 4 in the second,
Shift+J and K at row 1, column 1 give 4. Go to row 1, column 2: Shift+J twice and K give 6. 4 minus
6 is minus 2.

Ctrl+E on a matrix in the document opens it in this way again, with A = or a power beside it left as
it is. Ctrl+E once more opens all of it as text, where you can write something beside it. An equation
with two matrices in it opens as text at once.

## Graphs of vertices and edges

In discrete maths a graph is not a curve. It is a set of points, called vertices, and the edges that
join some of them: cities and the roads between them, or people and who knows whom. Only which
vertices are joined matters, not where they are drawn.

Insert > Graph of vertices and edges opens a box. Type which vertices are joined and press
Ctrl+Enter:

- A-B, B-C, C-A is a triangle: three vertices and three edges. A comma or a new line goes between
  the edges. A-B-C-A gives the same triangle.
- A->B is an arrow, for a graph whose edges have a direction. A<->B is two arrows, one each way.
- A-B 5 is an edge with a number, such as a distance. A-B: e1 is an edge with a name. A negative
  number needs the colon as well: A-B: -3.
- D alone is a vertex with no edges.
- The way a book writes it works too: V = {a, b, c}, E = {{a, b}, {b, c}}. Curly brackets make an
  edge and round brackets make an arrow, so a relation can be typed as well: R = {(1, 2), (2, 3)}.

What could be read in two ways is not guessed: a message says what is in the way and how to write
it. A graph can have up to 300 vertices and 1,000 edges.

The graph becomes one line of your document: "Graph: Description: 3 vertices and 3 edges. Vertices:
A, B, C. Edges: A to B, A to C, B to C. Press Enter to explore it." F4 leaves only the first
sentence of the description, and Ctrl+E opens the box again to change the graph.

Enter on the line goes inside the graph. You are always at one vertex, and hear its name first and
then where its edges go: "A, 2 edges: B, C".

- Down and Up: the next and the previous vertex, in the order of their names. Home and End: the
  first and the last.
- A letter or a digit: the vertex with that name.
- Right and Left: choose one of the edges at this vertex ("to B"). Enter walks along it, and you are
  at B.
- Backspace: back to the vertex you were at before.
- Space: where you are, again.
- F1: all the keys. Ctrl+Enter: a menu, which can also describe the whole graph.
- Escape: back to the document.

With arrows you hear which way they go, first those that leave and then those that arrive: "A, 2
arrows: to B, from C". Enter does not walk along an arrow the wrong way.

Tab shows the same graph as a matrix. Books call it the adjacency matrix: it has a row and a column
for each vertex, and the number in a cell says how many edges go from the row's vertex to the
column's. Tab goes straight to the cell of the edge you chose: "Matrix. Row A, column B: 1". Tab
again goes back to where you were in the graph, with the same edge still chosen, so Right goes on
to the next one. In the matrix:

- Right and Left: the next and the previous column. Down and Up: the next and the previous row. You
  hear the name that changed and the number: "Column C: 1". Home and End: the first and the last
  column.
- A letter or a digit: the row of that vertex.
- Space: the row, the column and the number again.
- Enter: to the cell's edge in the graph.

An edge is in two cells, one in the row of each of its ends. An arrow is in one, in the row where it
begins. An edge from a vertex to itself counts as 1 here; some books write 2.

Notes can go with the words. They are off until you choose them: Tools > Settings > Graph sound >
Notes in graphs of vertices and edges. Then each vertex has a note of its own, the first the lowest
and on the left, the last the highest and on the right. Walking along an edge slides from one note
to the other; going to a vertex in any other way plays only its note. Choosing an edge plays its two
notes one after the other, and for an arrow in the order it points.

On screen, and in Word and PDF files, the graph is drawn with its vertices on an oval, so that no
edge runs through a vertex it does not belong to. Inside the graph a ring shows the vertex you are
at.

## Opening course files

### LaTeX files (.tex)

If your teacher gives you the LaTeX source (the file the PDF was made from), use it: it holds the
exact maths, so nothing has to be guessed. File > Import > LaTeX (.tex) turns it into a notebook:

- Sections become headings, and inline and display maths become equations (each row of an align
  on its own line).
- Lists, tables, bold and italic are kept, and the file's own \newcommand definitions are used.
- Graphs drawn with pgfplots (\addplot) and TikZ drawings of functions become graphs you can
  explore by sound, with their open and solid dots, dashed lines (asymptotes) and arrowheads. Two
  labelled functions on the same axes stay two functions. An empty set of axes becomes an empty
  grid to draw on.
- The exam class works: each \question is a heading with its points, parts and choices are lists,
  and solutions are left out unless the file prints answers.
- Other pictures are named, not shown. A mistake in the file (a { never closed) loses only that
  part. Whatever could not be read gets a review note at the end (F8 goes there).


### PDF files

File > Import > PDF (Ctrl+Shift+I; Ctrl+I is italic, as in Word). Pages are added at the end of the
document as they are read, and you can keep working meanwhile.

How pages are read:

- PDFs made with LaTeX, which most course notes and homework are, are rebuilt from the letters and
  symbols in the file, using their positions to tell a fraction from an exponent.
- Graphs drawn by LaTeX are read exactly and can be explored by sound: curves, the level steps of a
  function such as the floor function with their solid and open dots, and asymptotes. A level
  asymptote is a line of its own, called "dashed line y = 2". A vertical one is a point of interest:
  K steps over it to the next piece ("vertical asymptote at x = 1. The curve goes on at x 1.75, y 6").
- If something drawn on such a graph could not be read, its first sentence says so: "but 2 parts of
  it were not read". The end of the description (F4) names each part and its place, for example
  "Not read: a shaded area from x = 0 to 2 and y = 0 to 4". These parts are not in graph mode. They
  are often shaded areas, rectangles, gray curves and printed words.
- Graphs in pictures (screenshots, scans, textbook pictures) are read from the picture, in well
  under a second each. They become a graph line too ("Graph, estimated from the picture: ..."), with
  the same graph mode, points and sounds. Their numbers are estimates, close to a tenth of a grid
  step, so check anything important against the picture.
- A graph whose axes have no numbers (or only letters, such as a, b, f(a)) becomes a "Graph, shape
  only" line that describes its shape. Press Enter on it to explore it in graph mode: J, K, Space
  and the sounds work as usual, and places are said in words ("left of the y-axis, just above the
  x-axis"), never as numbers. Period and comma go to its peaks, valleys and axis crossings, S says
  which way it goes and B how it bends. Tangent lines, limits and drawing need real numbers, so
  they say why they cannot be used.
- A graph whose points are very close together (two zeros or two turning points less than half a
  grid step apart) starts its description with "The points on this graph lie close together; some
  may be wrong." Such crowded pictures are read wrongly more often, so check its points against
  the picture.
- A picture that is not a graph (a bar chart, a diagram, several graphs side by side) says so.
  No numbers are ever made up.
- Pages that are scans, or whose formulas are drawn as shapes (as in OpenStax textbooks), say that
  their text cannot be read. Their graphs and pictures are still read.
- Tools > Settings > PDFs > Read graphs in pictures turns the picture reader off.

Review notes: where something might be wrong, the line is underlined with a review note. F8 and
Shift+F8 go to the next and previous note and read it. Edit > Go to > Remove the review note on
this line clears it once
you have fixed the line. Blank pages are marked "This page is blank".

Reading by rules can still get an equation wrong, so check important equations against the PDF.
If you switch notebooks during an import, the rest of the pages stay out of the new notebook;
import the PDF again to get them. Changing the setting affects only PDFs imported afterwards.

### Checking PDF equations with Tectonic (optional)

For PDF pages, the notebook can typeset each equation again and compare it with
the page. It corrects some mistakes (such as a subscript read as an exponent) and leaves the rest
as read. The switch is Tools > Settings > PDFs > Check each equation by typesetting it again. It
is on, but does
nothing until Tectonic is installed, and it makes reading slower (seconds per page).

Tectonic is not included. To use it, install it yourself
([installing Tectonic](https://tectonic-typesetting.github.io/book/latest/installation/), or the
Windows zip from its [releases](https://github.com/tectonic-typesetting/tectonic/releases)). Then
put tectonic.exe on your PATH, or set the environment variable TECTONIC to its full path. The first time
it runs, Tectonic downloads the TeX packages it needs from its own servers (once).

Tried with Tectonic 0.17.0 on 868 equations from one calculus course: 863 matched, 1 was corrected,
and 4 real misreadings were caught but could not be corrected (they stay as read, without a warning).
It only helps with PDFs made by LaTeX.

## Sharing your work

Nobody else needs Math Notebook to read your work.

Everything is saved from one place, File > Save as, as in Word: Notebook, Word document, PDF and Web
page. Each opens the same save box, and its Save as type list can switch to any other.
A PDF or Word copy is a copy: the notebook file itself is saved with Ctrl+S.

- Graphs are drawn in Word and PDF files, above their descriptions. The description is whole there,
  also when F4 shortened it in the notebook. The picture is marked as decoration, so a screen reader
  reads "Graph: Description: ..." once.
- Word: File > Save as > Word document (Ctrl+Shift+W). Every equation is a real Word equation, so
  Word, NVDA and MathCAT read it as maths. You do not need Word installed to make the file. This is
  the best format to share with other screen reader users.
- PDF: File > Save as > PDF makes a tagged PDF with the headings as bookmarks. It also carries your
  notebook inside it as a standard attachment, so when Math Notebook opens that PDF again you get
  your document back exactly, graphs and all. Other PDF readers just show and print it as usual.
- Print: Ctrl+P.

## Teacher mode

For a TA, tutor or disability services office making a worksheet, or for making your own practice
sheets: Tools > Teacher > Teacher mode. Then, from the same menu:

- Hide this line from students (Ctrl+Shift+F9): hides a whole line, such as a hint or a worked
  solution.
- Hide the selected words (Ctrl+F9): the student copy shows a blank (______) there.
- Insert answer box: write the answer in it; students get the box empty.
- Graph for students (on a graph line): hide the formula, so students hear the curve and find the
  function, and any of the zeros, the y-intercept, peaks and valleys, holes and dots, and asymptotes.
  Hidden points are not announced in graph mode either.
  The same box can lock tools on that graph: drawing on it, points of interest, the slope, limits,
  derivatives, asymptotes, tangent and normal lines, secant lines, horizontal lines, and making it
  wider or narrower. Each is a check box that starts with "Lock". "Use these locks on every graph in
  this notebook" gives them to all graphs at once. In the student copy a locked tool is refused from
  its key, the menus and Ctrl+Enter, and the student hears, for example, "Your teacher locked
  tangent lines on this graph." A graph the student makes in the copy gets the same locks, except
  drawing. Teacher mode cannot be turned on in a locked copy. Locks are for practice and homework,
  not for exams: a student who can see the formula can graph it in a new notebook.
  Graphs of vertices and edges have nothing to hide. Of the locks, only the one on changing the
  graph means something for them.
- Preview student copy: shows exactly what students get, read only, with graphs that sound as theirs
  will.
- Save student copy, or save it as Word or PDF. Hidden parts are removed from these files, not just
  hidden. Your own file is the answer key and reopens in teacher mode.

## Settings

Tools > Settings (Ctrl+comma) is one window in four groups. Tab goes from choice to choice, and
NVDA says each group's name as you come into it. A change is kept at once. Close, or Escape, goes
back to the document.

- Reading: say equations when the cursor reaches them; say them in MathCAT's words (off: as typed);
  NVDA reads equations inside the document, as in Word; the status line speaks its messages.
- Writing: check each line as I type; check for a newer version when Math Notebook starts.
- PDFs: read graphs in pictures; check each equation by typesetting it again (needs Tectonic, see
  "Checking PDF equations with Tectonic").
- Graph sound: the step, the playing speed, the slope sound, and steps that sound at once with no
  slide.

Your settings are kept in %LOCALAPPDATA%\MathNotebookRust\settings.json, or for the portable
version in settings.json in its data folder.

## Installing and updating

Math Notebook 0.9 comes as a zip; nothing is installed. Extract all of it into a folder you can
write to (the Desktop, a USB stick), then run MathNotebook.exe. Keep the files together: the
`runtime` folder beside it holds the PDF reader and the picture reader. Windows may warn first,
because the program is not code-signed: in "Windows protected your PC" choose More info, then Run
anyway.

Your settings, unsaved-work drafts and imported PDFs are kept in %LOCALAPPDATA%\MathNotebookRust,
apart from 0.8.2.2's, so both versions can be used side by side. A folder named `data` beside
MathNotebook.exe keeps them there instead (portable: take the folder with you).

To update, close Math Notebook, extract the new zip into a new folder, and copy your `data` folder
into it if you have one.

### Checking for updates

Help > Check for updates asks GitHub whether a newer version is out. If one is, it says its
number and offers to open its download page in your browser; nothing is downloaded or installed
by itself. To check each time Math Notebook starts, turn on Tools > Settings > Writing, "Check
for a newer version when Math Notebook starts" (off at first). At start it says something only
when a newer version is out.

This is the only time Math Notebook goes online, and it sends GitHub nothing about you or your
documents. See [what changed](CHANGELOG.md).


## What does not work yet, and what is not tested

The app is used every day with NVDA and MathCAT, and automatic tests drive the real app with key
presses and check what it does and says. What is left is below.

Not built yet:

- Copying a graph as LaTeX (pgfplots).
- 0.8.2.2's own sounds for points of interest, and most of its sound choices in Settings (sound
  design, volume, bass).
- In drawings: letters as numbers to change (y = a x^2), asymptotes, a formula for an equation's
  derivative, and hiding parts of a drawing in a student copy.
- Hearing two functions at once: they are heard one at a time, on purpose.
- floor, ceiling, round, max and min cannot be graphed. Vertical lines are described but not traced
  (they are not functions of x).
- Font sizes, colours and alignment.

Things to know:

- Intervals: y = 2x, (1, 2) (round brackets straight after a comma) is read as a point, not an
  interval; write "on (1, 2)" or "x in (1, 2)". Only intervals of x, one per equation. Curly braces
  {-2pi, 2pi} are a set of two numbers, not an interval.
- Comments: # and // always start a comment beside an equation; there is no way to write them as maths.
- Numbers: 1e-9 is not read as a number (it could mean 1 times e, minus 9); write 10^(-9).
- Equations from PDFs that plain text cannot say exactly (matrices, unusual symbols) come back exactly
  only if you change nothing while stepping through them.
- PDFs: the labels inside a drawn figure (y, y = f(x), (b, f(b))) can come out as short separate
  equations when the figure is not recognised as a graph. PDFs made with Word, or scanned, are less
  sure than LaTeX ones, and an unusual layout can be read wrongly without a warning.
- Pictures: axes drawn in a colour (not black or grey) can be taken for curves, so a picture can say
  more curves than it shows. Lines drawn across a graph (a level line, guide lines) can be counted
  as curves too.
- .tex files: pgfplots plots from tables, files or parametric coordinates, and TikZ drawings that are
  not graphs of functions, are not read; they are named in a review note.
- Tectonic check: it cannot see a mistake that splits one equation into pieces on separate lines.
- Spelling: only the language Windows uses for you is checked (US English if there is no spell checker
  for it). Add to dictionary is not run by the tests, because it writes to your real Windows dictionary.
- Access8Math: if NVDA's maths voice is Access8Math, square brackets can be spoken in Chinese. That
  comes from Access8Math's own dictionary; choosing MathCAT as the speech source in Access8Math's
  settings avoids it.
- Tried on one computer only: Windows 11 with NVDA, MathCAT and Access8Math, in US English. Other
  screen readers (JAWS, Narrator) have not been tried.


## Third-party files

Equations become MathML with Temml (MIT licence), run inside the program. The PDF reader is PDFium
(BSD licence) and the picture reader runs with ONNX Runtime (MIT licence). The other libraries the
program is built from, and their licences, are listed in the `licences` folder of the zip.
