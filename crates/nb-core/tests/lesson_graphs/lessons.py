"""Makes PDFs that look like calculus lesson notes, with graphs whose contents are known.

Every graph is written twice from one description: as TikZ or pgfplots for the PDF, and as a
list of what is really drawn (lines as points, dots, shaded areas, words), saved beside the PDF
as <name>.json. check.py reads the PDFs with the program's reader and compares.

    python -I lessons.py fixed <folder>              the lessons written by hand (edge cases)
    python -I lessons.py random <folder> <seed> <n>  n random lessons of 8 graphs each

Tectonic typesets them (TECTONIC, or graphing/tools/tectonic). The text is our own.
"""
import json
import math
import os
import random
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

PREAMBLE = r"""\documentclass[10pt]{article}
\usepackage{amsmath, amssymb, graphicx, fancyhdr, multicol, enumerate, xcolor}
\usepackage[left=.5in,top=.75in,right=.5in,bottom=.75in]{geometry}
\usepackage{tikz}
\usepackage{pgfplots}
\pgfplotsset{compat=1.15}
\pgfplotsset{soldot/.style={only marks,mark=*, line width=0.2pt, mark size=1.5pt}}
\pgfplotsset{holdot/.style={fill=white,only marks,mark=*, line width=1.0pt, mark size=1.5pt}}
\newcommand{\ds}{\displaystyle}
\setlength{\parindent}{0pt}
% each graph notes its page and the place of its origin in the .aux file (see places)
\makeatletter
\providecommand\lessonpage[1]{}
\newcommand\here{\protected@write\@auxout{}{\string\lessonpage{\thepage}}}
\makeatother
\tikzset{every picture/.style={remember picture}}
\begin{document}
"""

NAMES = {"deg": lambda v: v, "sin": math.sin, "cos": math.cos, "abs": abs, "sqrt": math.sqrt, "exp": math.exp, "ln": math.log}


def value(expr, x):
    try:
        v = eval(expr.replace("^", "**"), {"__builtins__": {}}, {**NAMES, "x": x})
        return v if isinstance(v, (int, float)) and math.isfinite(v) else None
    except (ZeroDivisionError, ValueError, OverflowError):
        return None


class Graph:
    """One graph. `window` is (x0, x1, y0, y1); style "tikz" or "axis" (pgfplots)."""

    def __init__(self, window, style="tikz", grid="very thin", unit=0.55, axes="center", ticks=(1, 1), label="tick", width="8cm", height="8cm", axis_colour="black", extra="", note="", axis_names=("x", "y"), small=None, at=(None, None), long_ticks=False):
        self.w, self.style, self.grid, self.unit, self.axes, self.ticks = window, style, grid, unit, axes, ticks
        self.label, self.width, self.height, self.axis_colour, self.extra, self.note = label, width, height, axis_colour, extra, note
        self.axis_names, self.small, self.at, self.tick = axis_names, small, at, "6pt" if long_ticks else "2pt"
        self.body, self.truth, self.last = [], [], []
        for n in axis_names:
            if n not in "xy":
                self.truth.append({"part": "words", "at": [0, 0], "text": f"the axis {n}"})

    # -- what is drawn --
    def inside(self, p, slack=0.0):
        x0, x1, y0, y1 = self.w
        return x0 - slack <= p[0] <= x1 + slack and y0 - slack <= p[1] <= y1 + slack

    def c(self, x, y):
        return f"({x:.5g},{y:.5g})" if self.style == "tikz" else f"(axis cs:{x:.5g},{y:.5g})"

    def curve(self, expr, a, b, opts="thick", colour="black", name=None):
        """y = expr for x from a to b, the part inside the window."""
        n = 240
        pts, run = [], []
        for k in range(n + 1):
            x = a + (b - a) * k / n
            y = value(expr, x)
            if y is not None and self.inside((x, y)):
                run.append((x, y))
            elif run:
                pts.append(run)
                run = []
        pts.append(run)
        for run in pts:
            if len(run) > 3:
                self.truth.append({"part": "line", "points": run, "colour": colour, "name": name})
        o = ",".join(t for t in (opts, colour) if t)
        if self.style == "tikz":
            # TikZ does not cut a curve at the window: draw only the parts inside
            e = expr.replace("exp", "EXP").replace("x", r"(\x)").replace("EXP", "exp")
            for run in pts:
                if len(run) > 3:
                    self.body.append(rf"\draw[{o},domain={run[0][0]:.5g}:{run[-1][0]:.5g},samples=90,variable=\x] plot ({{\x}},{{{e}}});")
        else:
            tall = 3 * (self.w[3] - self.w[2])  # far outside: a jump, or both sides of an asymptote are joined
            self.body.append(rf"\addplot[{o},domain={a}:{b},samples=201,unbounded coords=jump,restrict y to domain={self.w[2] - tall}:{self.w[3] + tall},forget plot,mark=none] {{{expr}}};")
        return self

    def path(self, points, opts="thick", colour="black", kind="line", closed=False):
        """Straight pieces."""
        seen = points + points[:1] if closed else points
        self.truth.append({"part": kind, "points": [list(p) for p in seen], "colour": colour})
        o = ",".join(t for t in (opts, colour) if t)
        self.body.append(rf"\draw[{o}] " + " -- ".join(self.c(*p) for p in points) + (" -- cycle" if closed else "") + ";")
        return self

    def bends(self, points, opts="thick", colour="black"):
        """Smooth bends through (x, y, angle of the curve there), as TikZ's to[out=, in=]."""
        pts = []
        for (x0, y0, a0), (x1, y1, a1) in zip(points, points[1:]):
            # TikZ pulls each end by 0.3915 of the distance between them
            d = 0.3915 * math.hypot(x1 - x0, y1 - y0)
            c0 = (x0 + d * math.cos(math.radians(a0)), y0 + d * math.sin(math.radians(a0)))
            c1 = (x1 - d * math.cos(math.radians(a1)), y1 - d * math.sin(math.radians(a1)))
            for k in range(41):
                t, u = k / 40, 1 - k / 40
                pts.append(tuple(u ** 3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t ** 3 * e for a, b, c, e in zip((x0, y0), c0, c1, (x1, y1))))
        self.truth.append({"part": "line", "points": pts, "colour": colour})
        self.body.append(rf"\draw[{opts},{colour}] {self.c(*points[0][:2])}" + "".join(f" to[out={a0},in={a1 + 180}] {self.c(x1, y1)}" for (_, _, a0), (x1, y1, a1) in zip(points, points[1:])) + ";")
        return self

    def round(self, cx, cy, rx, ry, opts="thick", colour="black"):
        self.truth.append({"part": "line", "colour": colour, "points": [(cx + rx * math.cos(t * math.pi / 60), cy + ry * math.sin(t * math.pi / 60)) for t in range(121)]})
        o = ",".join(t for t in (opts, colour) if t)
        if self.style == "tikz":
            self.body.append(rf"\draw[{o}] ({cx},{cy}) ellipse ({rx} and {ry});")
        else:
            self.body.append(rf"\addplot[{o},domain=0:360,samples=121,forget plot,mark=none] ({{{cx}+{rx}*cos(x)}},{{{cy}+{ry}*sin(x)}});")
        return self

    def parametric(self, fx, fy, a, b, opts="thick", colour="black"):
        pts = [(value(fx, a + (b - a) * k / 200), value(fy, a + (b - a) * k / 200)) for k in range(201)]
        self.truth.append({"part": "line", "points": pts, "colour": colour})
        o = ",".join(t for t in (opts, colour) if t)
        e = lambda s: s.replace("x", r"(\x)")
        if self.style == "tikz":
            self.body.append(rf"\draw[{o},domain={a}:{b},samples=120,variable=\x] plot ({{{e(fx)}}},{{{e(fy)}}});")
        else:
            self.body.append(rf"\addplot[{o},domain={a}:{b},samples=121,forget plot,mark=none] ({{{fx}}},{{{fy}}});")
        return self

    def dot(self, x, y, solid=True, colour="black", mark="*"):
        self.last.append((x, y, solid, colour, mark))
        self.truth.append({"part": "dot" if mark == "*" else "mark", "at": [x, y], "solid": solid, "colour": colour, "mark": mark})
        return self

    def shade(self, expr, a, b, colour="blue!20", under=None):
        """The area between y = expr and the x-axis (or y = under)."""
        pts = [(a + (b - a) * k / 60, value(expr, a + (b - a) * k / 60)) for k in range(61)]
        low = [(x, value(under, x) if under else 0.0) for x, _ in reversed(pts)]
        self.truth.append({"part": "area", "points": pts + low, "colour": colour})
        self.body.insert(0, rf"\fill[{colour}] " + " -- ".join(self.c(*p) for p in pts + low) + " -- cycle;")
        return self

    def bar(self, x0, x1, y0, y1, opts="fill=blue!15,draw=blue"):
        self.truth.append({"part": "area", "points": [(x0, y0), (x1, y0), (x1, y1), (x0, y1)], "colour": opts})
        self.body.append(rf"\draw[{opts}] {self.c(x0, y0)} rectangle {self.c(x1, y1)};")
        return self

    def words(self, x, y, text, said=None, opts=""):
        self.truth.append({"part": "words", "at": [x, y], "text": said or text})
        self.body.append(rf"\node[{opts}] at {self.c(x, y)} {{{text}}};")
        return self

    def names(self, *pairs):
        """A box with the curves' names: (name, colour) each."""
        self.extra = "legend pos=south east,legend entries={" + ",".join(f"${n}$" for n, _ in pairs) + "}"
        self.body += [rf"\addlegendimage{{very thick,{c}}}" for _, c in pairs]
        self.truth.append({"part": "words", "at": [0, 0], "text": ", ".join(n for n, _ in pairs)})
        return self

    # -- the drawing --
    def numbers(self, k):
        if self.at[k]:
            return [f"{q:g}" for q in self.at[k]]
        a, b, step = self.w[2 * k], self.w[2 * k + 1], self.ticks[k]
        first = math.ceil(a / step + 1e-9 - (0 if a % step else 1e-6))
        v = [round(n * step, 6) for n in range(first, int(math.floor(b / step + 1e-9)) + 1)]
        return [f"{q:g}" for q in v if q != 0 or self.axes == "box"]

    def tex(self):
        x0, x1, y0, y1 = self.w
        dots = []
        for x, y, solid, colour, mark in self.last:
            if self.style == "axis":
                look = "soldot" if solid else "holdot"
                if mark != "*":
                    look = f"only marks,mark={mark},mark size=3pt,thick"
                dots.append(rf"\addplot[{look},{colour}{'' if solid else ',fill=white'},forget plot] coordinates {{({x:.5g},{y:.5g})}};")
            elif mark == "*":
                dots.append(rf"\{'filldraw' if solid else 'draw'}[{colour}{'' if solid else ',thick,fill=white'}] ({x:.5g},{y:.5g}) circle (2pt);")
            else:
                dots.append(rf"\draw[thick,{colour}] plot[only marks,mark={mark},mark size=3pt] coordinates {{({x:.5g},{y:.5g})}};")
        if self.style == "tikz":
            u = self.unit
            out = [rf"\begin{{tikzpicture}}[x={u * self.scale(0):.5g}cm,y={u * self.scale(1):.5g}cm]"]
            if self.extra:
                out.append(self.extra)
            if self.grid:
                out.append(rf"\draw[xstep={self.ticks[0]},ystep={self.ticks[1]},{self.grid}] ({x0},{y0}) grid ({x1},{y1});")
            c = self.axis_colour
            px, py = 0.25 / (u * self.scale(0)), 0.25 / (u * self.scale(1))
            ax, ay = max(min(0, x1), x0), max(min(0, y1), y0)
            out.append(rf"\draw[thick,<->,{c}] ({x0 - px:.4g},{ay}) -- ({x1 + px:.4g},{ay}) node[right] {{${self.axis_names[0]}$}};")
            out.append(rf"\draw[thick,<->,{c}] ({ax},{y0 - py:.4g}) -- ({ax},{y1 + py:.4g}) node[above] {{${self.axis_names[1]}$}};")
            for v in self.numbers(0):
                out.append(rf"\draw[{c}] ({v},{ay}) ++(0,-{self.tick}) -- +(0,{2 * int(self.tick[0])}pt) node[below,yshift=-{2 * int(self.tick[0])}pt] {{\small $ {v} $}};")
            for v in self.numbers(1):
                out.append(rf"\draw[{c}] ({ax},{v}) ++(-{self.tick},0) -- +({2 * int(self.tick[0])}pt,0) node[left,xshift=-{2 * int(self.tick[0])}pt] {{\small $ {v} $}};")
            tex = "\n".join(out + self.body + dots + [r"\end{tikzpicture}"])
            return rf"\scalebox{{{self.small}}}{{{tex}}}" if self.small else tex
        lines = {"center": "axis lines=center", "box": "axis lines=box", "left": "axis lines=left"}[self.axes]
        o = [lines, f"xmin={x0}", f"xmax={x1}", f"ymin={y0}", f"ymax={y1}", "xtick={" + ",".join(self.numbers(0)) + "}", "ytick={" + ",".join(self.numbers(1)) + "}",
             "xlabel=$x$", "ylabel=$y$", f"width={self.width}", f"height={self.height}", r"ticklabel style={font=\footnotesize}"]
        if self.axes == "center":
            o.append(f"axis line style={{{self.axis_colour},<->}}")
        if self.grid:
            o += ["grid=both", f"grid style={{{self.grid}}}"]
        if self.extra:
            o.append(self.extra)
        return "\n".join([r"\begin{tikzpicture}", r"\begin{axis}[" + ",\n ".join(o) + "]"] + self.body + dots + [r"\end{axis}", r"\end{tikzpicture}"])

    def scale(self, k):
        """Steps that are not 1 are drawn as long as steps of 1."""
        return 1 / self.ticks[k]


class Lesson:
    def __init__(self, name, title):
        self.name, self.title, self.parts, self.graphs = name, title, [], []

    def text(self, t):
        self.parts.append(t)
        return self

    def add(self, *graphs):
        """One graph in the middle of the page, or several side by side."""
        for g in graphs:
            self.graphs.append(g)
        if len(graphs) == 1:
            self.parts.append("\\begin{center}\\here\n" + graphs[0].tex() + "\n\\end{center}")
        else:
            w = 0.96 / len(graphs)
            self.parts.append("\n".join(rf"\begin{{minipage}}{{{w:.3f}\textwidth}}\centering\here" + "\n" + g.tex() + "\n\\end{minipage}" for g in graphs) + "\n")
        return self

    def write(self, folder):
        tex = PREAMBLE + rf"\textbf{{\centerline{{\Large {self.title}}}}}" + "\n\\vskip0.1in\n" + "\n\n".join(self.parts) + "\n\\end{document}\n"
        (folder / f"{self.name}.tex").write_text(tex, encoding="utf-8")
        # (the origin of a TikZ picture can be outside its window: how far its middle is, in points)
        middle = lambda g, k: (g.w[2 * k] + g.w[2 * k + 1]) / 2 * g.unit * g.scale(k) * 72 / 2.54 * (g.small or 1) if g.style == "tikz" else 10
        truth = [{"middle": [middle(g, 0), middle(g, 1)], "window": g.w, "note": g.note, "cut": g.style == "axis", "parts": g.truth} for g in self.graphs]
        (folder / f"{self.name}.json").write_text(json.dumps(truth, indent=0), encoding="utf-8")
        return folder / f"{self.name}.tex"


def tectonic():
    t = os.environ.get("TECTONIC") or next(str(p / "tools/tectonic/tectonic.exe") for p in Path(__file__).resolve().parents if (p / "tools/tectonic/tectonic.exe").is_file())
    return t


def typeset(files, side_by_side=2):
    exe = tectonic()

    def one(f):
        r = subprocess.run([exe, "--untrusted", "--chatter", "minimal", "--keep-intermediates", f.name], cwd=f.parent, capture_output=True, text=True, encoding="utf-8", errors="replace", creationflags=0x08000000 if os.name == "nt" else 0)
        if r.returncode:
            raise SystemExit(f"{f.name}: " + "\n".join(l for l in r.stderr.splitlines() if "error" in l)[:1500])
        places(f)
    with ThreadPoolExecutor(side_by_side) as pool:
        list(pool.map(one, files))


def places(f):
    """Adds each graph's page (from 0) and a point of it (x, distance from the top) to the list of
    what is drawn. TikZ wrote them into the .aux file while it drew."""
    aux = f.with_suffix(".aux").read_text(encoding="utf-8")
    pages, at = [], []
    for page, marks in re.findall(r"\\lessonpage\{(\d+)\}((?:(?!\\lessonpage).)*)", aux, re.S):
        pages.append(int(page) - 1)
        # (an axis writes a mark of an inner picture first; the last mark is the graph's own)
        at.append(re.findall(r"\\pgfsyspdfmark\s*\{pgfid\d+\}\{(-?\d+)\}\{(-?\d+)\}", marks)[-1])
    truth = json.loads(f.with_suffix(".json").read_text(encoding="utf-8"))
    assert len(pages) == len(truth), (f.name, len(pages), len(truth))
    for g, page, (x, y) in zip(truth, pages, at):
        g["page"], g["at"] = page, [round(int(x) / 65536 / 72.27 * 72 + g["middle"][0], 1), round(792 - int(y) / 65536 / 72.27 * 72 - g["middle"][1], 1)]
    f.with_suffix(".json").write_text(json.dumps(truth), encoding="utf-8")
    for end in (".aux", ".log"):
        f.with_suffix(end).unlink(missing_ok=True)


GREY = "line width=0.35pt, draw=gray!75"


FINE = r"\draw[step=0.5,very thin,gray!40] (-4,-4) grid (4,4);"


def fixed():
    """Six lessons with the drawings that are easy to misread."""
    G = Graph
    out = []

    a = Lesson("limits", "Section 1 - Limits from a Graph")
    a.text(r"\textbf{Definition:} We write $\ds\lim_{x\to a} f(x)=L$ when the values of $f(x)$ can be made as close to $L$ as we like by taking $x$ close enough to $a$, but not equal to $a$.")
    a.text(r"\textbf{Example 1:} The graph of $f$ is drawn below. Find each limit, if it exists. \begin{multicols}{3}\begin{enumerate}[(a)]\item $\ds\lim_{x\to -1} f(x)$ \item $\ds\lim_{x\to 1^-} f(x)$ \item $\ds\lim_{x\to 1^+} f(x)$\end{enumerate}\end{multicols}")
    a.add(G((-4, 6, -4, 5), "axis", GREY, note="pieces, holes, an upright dashed line").curve("3-x^2", -4, 1, "line width=0.95pt", "blue").curve("(x-2)^2-2", 1, 2.999, "line width=0.95pt", "blue").curve("1/(x-5)+1", 3, 6, "line width=0.95pt", "blue")
          .dot(-1, 2, False, "blue").dot(1, 2, True, "blue").dot(1, -1, False, "blue").path([(5, -4), (5, 5)], "dashed", "red"))
    a.text(r"\textbf{Example 2:} The greatest integer function $\lfloor x \rfloor$ gives the largest integer that is not greater than $x$. Here is its graph. At which numbers does the limit not exist?")
    g = G((-3, 4, -3, 4), "tikz", "very thin", note="level black pieces: the floor function")
    for n in range(-3, 4):
        g.path([(n, n), (n + 1, n)], "very thick")
        g.dot(n, n, True).dot(n + 1, n, False)
    a.add(g)
    a.text(r"\newpage\textbf{Example 3:} Two functions are drawn side by side. Which of them has a limit as $x$ goes to $2$?")
    a.add(G((-3, 4, -3, 4), "tikz", "very thin", 0.6, note="two side by side, left").curve("x-1", -2, 4, "very thick").dot(2, 1, False),
          G((-3, 4, -3, 4), "tikz", "very thin", 0.6, note="two side by side, right").curve("-x^2/2+2", -3, 2, "very thick").path([(2, 3), (4, 3)], "very thick").dot(2, 0, False).dot(2, 3, True))
    a.text(r"\textbf{Example 4:} Use the graph to say why the limit as $x$ goes to $0$ does not exist.")
    a.add(G((-4, 4, -2, 2), "axis", GREY, height="6cm", note="level pieces in colour").path([(-4, -1), (0, -1)], "very thick", "red").path([(0, 1), (4, 1)], "very thick", "red").dot(0, -1, False, "red").dot(0, 1, False, "red"))
    out.append(a)

    b = Lesson("asymptotes", "Section 2 - Limits at Infinity and Asymptotes")
    b.text(r"\textbf{Definition:} The line $y=L$ is a horizontal asymptote of the curve $y=f(x)$ if $f(x)$ gets as close to $L$ as we like when $x$ is large enough.")
    b.text(r"\textbf{Example 1:} The dashed lines are the asymptotes of this curve. Write their equations.")
    b.add(G((-4, 6, -4, 6), "axis", GREY, note="black dashed asymptotes on a grey grid").curve("(2*x+1)/(x-1)", -4, 0.99, "very thick", "blue").curve("(2*x+1)/(x-1)", 1.01, 6, "very thick", "blue")
          .path([(1, -4), (1, 6)], "dashed,thick").path([(-4, 2), (6, 2)], "dashed,thick"))
    b.text(r"\textbf{Example 2:} The same question for this curve.")
    b.add(G((-4, 4, -4, 4), "tikz", "very thin", note="grey dashed asymptotes on a black grid").curve("1/(x+1)+1", -4, -1.05, "very thick").curve("1/(x+1)+1", -0.95, 4, "very thick").path([(-1, -4), (-1, 4)], "dashed,thick", "gray").path([(-4, 1), (4, 1)], "dashed,thick", "gray"))
    b.text(r"\newpage\textbf{Example 3:} A solid line is sometimes used for an asymptote.")
    b.add(G((-5, 5, -3, 3), "axis", GREY, height="7cm", note="solid black asymptotes").curve("2*x/sqrt(x^2+1)", -5, 5, "very thick", "red").path([(-5, 2), (5, 2)], "thick").path([(-5, -2), (5, -2)], "thick"))
    b.text(r"\textbf{Example 4:} A curve with a slant asymptote, on paper without a grid.")
    b.add(G((-5, 5, -5, 5), "tikz", "", note="no grid, dotted slant line").curve("(x^2+1)/x", -5, -0.1, "very thick", "blue").curve("(x^2+1)/x", 0.1, 5, "very thick", "blue").path([(-5, -5), (5, 5)], "dotted,thick"))
    out.append(b)

    c = Lesson("derivatives", "Section 3 - The Derivative as a Function")
    c.text(r"\textbf{Remark:} The derivative $f'(a)$ is the slope of the tangent line to the curve $y=f(x)$ at the point $(a,f(a))$.")
    c.text(r"\textbf{Example 1:} The tangent line at $x=1$ and a secant line are drawn. Which one has the larger slope?")
    c.add(G((-3, 5, -3, 6), "tikz", "very thin", 0.6, note="tangent and secant lines, words on the graph").curve("x^2/2", -2, 3.3, "very thick").path([(-1, -1.5), (4, 3.5)], "thick", "red").path([(-1, -0.5), (4, 6)], "thick,dashed", "blue").dot(1, 0.5).dot(3, 4.5).words(3.9, 2.2, "Tangent Line", opts="red,right"))
    c.text(r"\textbf{Example 2:} Where is the tangent line level?")
    c.add(G((-4, 4, -4, 4), "tikz", "very thin", note="level black tangent lines").curve("x^3/3-x", -2.9, 2.9, "very thick").path([(-2, 0.667), (0, 0.667)], "thick").path([(0, -0.667), (2, -0.667)], "thick").dot(-1, 0.667).dot(1, -0.667))
    c.text(r"\newpage\textbf{Example 3:} A function has no derivative at a corner, at a cusp, or where the tangent line is vertical.")
    c.add(G((-3, 3, -2, 3), "axis", GREY, width="6cm", height="6cm", note="corner").curve("abs(x)-1", -3, 3, "very thick", "blue"),
          G((-3, 3, -2, 3), "axis", GREY, width="6cm", height="6cm", note="cusp").curve("(abs(x))^(2/3)", -3, 3, "very thick", "blue"),
          G((-3, 3, -2, 3), "axis", GREY, width="6cm", height="6cm", note="vertical tangent, a solid upright line").curve("sqrt(abs(x))*(x/(abs(x)+0.0001))", -3, 3, "very thick", "blue").path([(0.0, -1), (0.0, 1)], "thick", "red"))
    c.text(r"\textbf{Example 4:} Draw the graph of $f'$ on the empty grid.")
    c.add(G((-4, 4, -4, 4), "tikz", "very thin", 0.6, note="f").curve("x^2/2-2", -3.4, 3.4, "very thick", "blue"), G((-4, 4, -4, 4), "tikz", "very thin", 0.6, note="an empty grid for the answer"))
    out.append(c)

    d = Lesson("areas", "Section 4 - Areas, Maximum and Minimum Values")
    d.text(r"\textbf{Example 1:} Estimate the shaded area under the curve $y=x^2/4+1$ between $x=0$ and $x=4$.")
    d.add(G((-1, 5, -1, 6), "axis", GREY, note="a shaded area").shade("x^2/4+1", 0, 4).curve("x^2/4+1", -1, 4.4, "very thick", "blue"))
    g = G((-1, 5, -1, 6), "axis", GREY, note="rectangles under a curve")
    for k in range(4):
        g.bar(k, k + 1, 0, k * k / 4 + 1)
    d.text(r"\textbf{Example 2:} Use four rectangles and the left end of each piece.")
    d.add(g.curve("x^2/4+1", -1, 4.4, "very thick", "blue"))
    d.text(r"\newpage\textbf{Example 3:} Which of the points A, B, C and D are local maximum or minimum values?")
    d.add(G((-4, 4, -3, 4), "tikz", "very thin", 0.65, note="letters at points").curve("x^3/4-x*3/2+1", -3.2, 3, "very thick").dot(-3.2, -2.392).dot(-1.414, 2.414).dot(1.414, -0.414).dot(3, 3.25)
          .words(-3.2, -2.75, "A", opts="right").words(-1.414, 2.85, "B").words(1.414, -0.9, "C").words(3, 3.7, "D", opts="left"))
    d.text(r"\textbf{Example 4:} Two answers were marked on the curve with a cross and a square.")
    d.add(G((-4, 4, -3, 4), "axis", GREY, note="marks that are not dots").curve("cos(deg(x))*2", -4, 4, "very thick", "red").dot(0, 2, True, "black", "x").dot(3, -1.98, True, "black", "square*").dot(-3, -1.98, True, "black", "triangle*"))
    out.append(d)

    e = Lesson("implicit", "Section 5 - Curves that are not Functions")
    e.text(r"\textbf{Example 1:} The circle $x^2+y^2=9$ and its tangent line at $(3,0)$.")
    e.add(G((-4, 4, -4, 4), "tikz", "very thin", note="circle with an upright black tangent").round(0, 0, 3, 3, "very thick").path([(3, -3), (3, 3)], "very thick").dot(3, 0))
    e.text(r"\textbf{Example 2:} An ellipse, and a parabola that opens to the right.")
    e.add(G((-5, 5, -4, 4), "axis", GREY, width="8cm", height="7cm", note="ellipse").round(1, 0, 3, 2, "very thick", "blue"),
          G((-2, 6, -4, 4), "axis", GREY, width="8cm", height="7cm", note="sideways parabola and a level line").parametric("x^2/2-1", "x", -3.6, 3.6, "very thick", "red").path([(-1, 0), (5, 0)], "very thick", "blue"))
    e.text(r"\newpage\textbf{Example 3:} The area inside the triangle with corners $(-2,-1)$, $(3,-1)$ and $(3,3)$.")
    e.add(G((-4, 4, -4, 4), "tikz", "very thin", note="a triangle in black").path([(-2, -1), (3, -1), (3, 3)], "very thick", closed=True))
    e.text(r"\textbf{Example 4:} The unit square of the plane, drawn piece by piece.")
    e.add(G((-3, 3, -3, 3), "tikz", "", 0.8, note="a square from four black lines, no grid").path([(1, 1), (2, 1)], "very thick").path([(2, 1), (2, 2)], "very thick").path([(2, 2), (1, 2)], "very thick").path([(1, 2), (1, 1)], "very thick"))
    out.append(e)

    f = Lesson("styles", "Section 6 - The Same Graph in Other Styles")
    f.text(r"\textbf{Example 1:} The axes can be a box around the graph.")
    f.add(G((-3, 3, -2, 4), "axis", GREY, axes="box", note="box axes").curve("x^2-1", -3, 3, "very thick", "blue"))
    f.text(r"\textbf{Example 2:} Steps that are not one: the numbers go up by tens, and by a half.")
    f.add(G((-10, 50, -20, 100), "axis", GREY, ticks=(10, 20), note="steps of 10 and 20").curve("x^2/25", -10, 50, "very thick", "red").path([(0, 60), (40, 60)], "thick"),
          G((-1, 2, -1, 2), "axis", GREY, ticks=(0.5, 0.5), note="steps of a half").curve("x^3", -1, 1.25, "very thick", "blue"))
    f.text(r"\newpage\textbf{Example 3:} A coloured grid, and curves in grey.")
    f.add(G((-4, 4, -4, 4), "tikz", "thin,blue!25", 0.55, note="light blue grid").curve("x^2/2-2", -3.4, 3.4, "very thick"),
          G((-4, 4, -4, 4), "tikz", "very thin", 0.55, note="a grey curve beside a black one").curve("x^2/2-2", -3.4, 3.4, "very thick").curve("-x^2/2+2", -3.4, 3.4, "very thick", "gray"))
    f.text(r"\textbf{Example 4:} Two functions with a list of names, and a short piece of a curve.")
    f.add(G((-4, 4, -4, 4), "axis", GREY, note="a list of names (legend)").names(("f", "blue"), ("g", "red")).curve("x+1", -4, 3, "very thick", "blue").curve("x^2/2-1", -3, 3, "very thick", "red"),
          G((-4, 4, -4, 4), "axis", GREY, note="a very short piece").curve("x^2/2-1", -3, 1, "very thick", "red").path([(2, 2), (2.2, 2.4)], "very thick", "red"))
    out.append(f)

    h = Lesson("by-hand", "Section 7 - Graphs Drawn by Hand")
    h.text(r"\textbf{Example 1:} The curve goes through the four points. It was drawn with bends, not from a formula.")
    h.add(G((-4, 4, -4, 4), "tikz", "very thin", note="bends between points").bends([(-3, -2, 60), (-1, 2, 0), (1, -1, 0), (3, 3, 70)], "very thick").dot(-3, -2).dot(3, 3, False))
    h.text(r"\textbf{Example 2:} The height $s$ (in feet) of a ball after $t$ seconds.")
    h.add(G((-1, 6, -1, 6), "tikz", "very thin", note="axes named t and s", axis_names=("t", "s")).curve("4*x-x^2+1", 0, 4.2, "very thick", "blue"))
    h.text(r"\newpage\textbf{Example 5:} The curve and one of its points are named.")
    h.add(G((-4, 4, -4, 4), "axis", GREY, note="a formula and a point with a root, printed").curve("x^3/4", -2.5, 2.5, "very thick", "blue").dot(2, 2).words(-2, 3, "$y=\\frac{x^3}{4}$", said="formula").words(3, 1.4, "$(2,\\sqrt{4})$", said="root"))
    h.text(r"\newpage\textbf{Example 3:} Coloured axes, and a small copy of a graph.")
    h.add(G((-3, 3, -3, 3), "tikz", "", 0.8, note="blue axes, no grid", axis_colour="blue").curve("x^3/4", -2.2, 2.2, "very thick"),
          G((-4, 4, -4, 4), "tikz", "very thin", note="shrunk to six tenths", small=0.6).curve("x^2/2-2", -3.4, 3.4, "very thick", "red").path([(-4, 3), (4, 3)], "very thick"))
    h.text(r"\textbf{Example 4:} A dashed grid, and a line that ends in arrows.")
    h.add(G((-4, 4, -4, 4), "tikz", "very thin,dashed", note="a dashed black grid").path([(-3, -2), (3, 2)], "very thick,<->"),
          G((-4, 4, -4, 4), "axis", GREY, note="a level line with arrows").path([(-3, 2), (3, 2)], "very thick,<->").curve("x/2-1", -4, 4, "very thick", "blue"))
    out.append(h)

    i = Lesson("grids", "Section 8 - Grids and Axes of Every Kind")
    i.text(r"\textbf{Example 1:} The sine curve stays between $-1$ and $1$. Which lines does it only touch?")
    i.add(G((-4, 4, -1.5, 1.5), "axis", GREY, height="5cm", axes="box", note="only two level grid lines").curve("sin(deg(x))", -4, 4, "very thick", "blue"),
          G((-4, 4, -1.5, 1.5), "axis", GREY, height="5cm", axes="box", note="two grid lines and two solid lines").curve("0.8*sin(deg(x))", -4, 4, "very thick", "blue").path([(-4, 0.8), (4, 0.8)], "thick").path([(-4, -0.8), (4, -0.8)], "thick"))
    i.text(r"\textbf{Example 2:} The same function on finer paper, and with other numbers on the axes.")
    i.add(G((-4, 4, -4, 4), "tikz", "thin,gray", note="a fine grid", extra=FINE).curve("x^2/2-2", -4, 4, "very thick", "red").path([(-3, 3), (1, 3)], "very thick"),
          G((-4, 4, -4, 4), "axis", GREY, note="uneven numbers", at=((-3, -2, 1, 3), (-3, -1, 2, 3))).curve("x^2/2-2", -4, 4, "very thick", "red").path([(-2, 1), (3, 1)], "very thick"))
    i.text(r"\newpage\textbf{Example 3:} These windows do not have the origin in them.")
    i.add(G((2, 8, 1, 6), "tikz", "", 0.8, note="no origin, no grid").curve("(x-5)^2/3+2", 2, 8, "very thick", "blue").path([(3, 4), (6, 4)], "very thick"),
          G((2, 8, 1, 6), "axis", "", axes="left", note="axes at the left and below").curve("(x-5)^2/3+2", 2, 8, "very thick", "blue").path([(4, 1), (4, 6)], "dashed,thick"))
    i.text(r"\textbf{Example 4:} Grey axes, level lines only, and long marks at the numbers.")
    i.add(G((-4, 4, -4, 4), "tikz", "", 0.6, note="gray axes", axis_colour="gray").curve("x^3/8", -3, 3, "very thick").path([(-3, 2), (-1, 2)], "very thick"),
          G((-4, 4, -4, 4), "axis", "", note="level grid lines only, dashed", width="6cm", height="6cm", extra="ymajorgrids=true,grid style={dashed,gray!60}").curve("x/2", -4, 4, "very thick", "blue").path([(-4, 1.5), (4, 1.5)], "dashed,thick"),
          G((-4, 4, -4, 4), "tikz", "", 0.8, note="long tick marks", long_ticks=True).curve("x^2/2-2", -3.4, 3.4, "very thick", "blue").path([(-1, 3), (1, 3)], "very thick"))
    out.append(i)
    return out


CURVES = ["x^2/2-2", "3-x^2", "x^3/4-x", "x+1", "-x/2+1", "2*sin(deg(x))", "abs(x)-2", "1/x", "exp(x/2)-1", "sqrt(abs(x))-1", "(x^2-4)/(x^2+1)*2", "x^3/5-x^2/3+1", "ln(x+4)", "2/(x-1)", "4-abs(x)*1.5", "-x^3/6+x"]


def some(rng, n, seed):
    """A lesson of n graphs, each with two to five parts of any kind."""
    s = Lesson(f"random-{seed}", f"Section {seed} - Practice")
    names = ["black", "blue", "red", "green!50!black", "orange", "purple"]
    for k in range(n):
        style = rng.choice(["tikz", "axis"])
        # (no low window here: with only −1 and 1 beside the y-axis the reader says it cannot read)
        w = rng.choice([(2, 8, 1, 6), (-4, 4, -4, 4), (-5, 5, -4, 4), (-3, 6, -3, 5), (-1, 6, -2, 6), (-6, 2, -5, 3)])
        grid = rng.choice(["very thin", "very thin", "very thin,gray", ""] if style == "tikz" else [GREY, GREY, "very thin,black", ""])
        more = {}
        if style == "axis":
            if grid and rng.random() < 0.2 and w[0] == -4 and w[3] == 4:
                more["at"] = ((-3, -2, 1, 3), (-3, -1, 2, 3))
        else:
            if w == (-4, 4, -4, 4) and rng.random() < 0.3:
                more["extra"] = FINE
            more["long_ticks"], more["axis_colour"] = rng.random() < 0.4, rng.choice(["black", "black", "black", "gray"])
        g = Graph(w, style, grid, 0.85 if more.get("long_ticks") else rng.choice([0.5, 0.6, 0.7]), note=f"{style}, grid {grid or 'none'}", axes="center" if style == "tikz" else rng.choice(["center", "center", "box"]), width="8.5cm", height="8cm", **more)
        whole = lambda a, b: rng.randint(int(a), max(int(a), int(b)))
        x0, x1, y0, y1 = w
        used = set()
        for _ in range(rng.randint(1, 4)):
            kind = rng.choice(["curve", "curve", "curve", "level", "level", "upright", "dashed", "area", "slope", "bar", "circle", "mark"])
            if kind in used and kind not in ("curve", "level"):
                continue
            used.add(kind)
            colour, thick = rng.choice(names), rng.choice(["thick", "very thick"])
            if kind == "curve":
                g.curve(rng.choice(CURVES), x0, x1, thick, colour)
            elif kind == "level":
                a = whole(x0, x1 - 2)
                b, y = whole(a + 1, x1), rng.choice([v for v in range(int(y0) + 1, int(y1)) if v] or [-1, 0.5, 1])
                g.path([(a, y), (b, y)], thick, rng.choice(["black", "black", colour]))
                if rng.random() < 0.6:
                    g.dot(a, y, rng.random() < 0.5).dot(b, y, rng.random() < 0.5)
            elif kind == "upright":
                x = rng.choice([v for v in range(int(x0) + 1, int(x1)) if v])
                a = whole(y0, y1 - 2)
                g.path([(x, a), (x, a + 2 if a + 2 > y1 - 1 else whole(a + 2, y1))], thick, rng.choice(["black", colour]))
            elif kind == "dashed":
                c = rng.choice(["black", "gray", "red"])
                if rng.random() < 0.5:
                    x = rng.choice([v for v in range(int(x0) + 1, int(x1)) if v])
                    g.path([(x, y0), (x, y1)], "dashed,thick", c)
                else:
                    y = rng.choice([v for v in range(int(y0) + 1, int(y1)) if v] or [-1, 0.5, 1])
                    g.path([(x0, y), (x1, y)], "dashed,thick", c)
            elif kind == "area":
                a = whole(x0, x1 - 2)
                g.shade(rng.choice(["1", "2+x/8", "1.5+sin(deg(x))/2"]), a, whole(a + 1, x1), rng.choice(["blue!20", "gray!30", "red!15"]))
            elif kind == "slope":
                a = whole(x0, x1 - 3)
                g.path([(a, whole(y0, y1)), (a + 3, whole(y0, y1) + 0.5 if y1 > 4 else 0.5)], thick, colour)
            elif kind == "bar":
                a = whole(x0, x1 - 2)
                g.bar(a, a + 1, 0, 2, rng.choice(["fill=blue!15,draw=blue", "fill=gray!30,draw=black", "draw=red,thick"]))
            elif kind == "circle":
                g.round(rng.choice([0, 0, (x0 + x1) // 2]), 0, 2, rng.choice([1, 2]), thick, colour)
            else:
                g.dot(whole(x0 + 1, x1 - 1), rng.choice([y for y in (-1, 1, 2) if y > y0]), True, colour, rng.choice(["x", "+", "square*", "*"]))
        s.text(rf"\textbf{{Example {k + 1}:}} Describe what happens in this graph when $x$ goes to ${whole(x0, x1)}$, and say where the function is continuous.")
        s.add(g)
        if k % 2:
            s.text(r"\newpage")
    return s


def main():
    folder = Path(sys.argv[2])
    folder.mkdir(parents=True, exist_ok=True)
    if sys.argv[1] == "fixed":
        lessons = fixed()
    else:
        seed, count = int(sys.argv[3]), int(sys.argv[4])
        lessons = [some(random.Random(seed + k), 8, seed + k) for k in range(count)]
    typeset([l.write(folder) for l in lessons])
    print(len(lessons), "lessons,", sum(len(l.graphs) for l in lessons), "graphs")


if __name__ == "__main__":
    main()
