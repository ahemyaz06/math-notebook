"""Reads the lessons' PDFs with the program's reader and compares with what was really drawn.

    python -I check.py <nbcore.exe> <folder> [-v] [--save]

--save writes the readings into summaries.json, which tests/lesson_graphs.rs compares with, but
only when every reading agrees with what was drawn.

For every graph: which drawn parts are missing from the reading, which read curves were never
drawn, and whether the reader said that something was left out ("left_out"). The two answers
must agree: a part is missing exactly when the reader says so.
"""
import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


def segments(points):
    return list(zip(points, points[1:])) or [(points[0], points[0])]


def near(p, line, tol):
    """Is p within tol (a fraction of the window, both ways) of a line given as points?"""
    px, py = p[0] / tol[0], p[1] / tol[1]
    for (ax, ay), (bx, by) in segments(line):
        ax, ay, bx, by = ax / tol[0], ay / tol[1], bx / tol[0], by / tol[1]
        dx, dy = bx - ax, by - ay
        d = dx * dx + dy * dy
        t = 0 if d == 0 else max(0, min(1, ((px - ax) * dx + (py - ay) * dy) / d))
        if (ax + t * dx - px) ** 2 + (ay + t * dy - py) ** 2 <= 1:
            return True
    return False


def along(points, n=60):
    """n points spread evenly along a line."""
    seg = segments(points)
    long = [((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2) ** 0.5 for a, b in seg]
    total, out = sum(long) or 1, []
    for (a, b), l in zip(seg, long):
        k = max(1, round(n * l / total))
        out += [(a[0] + (b[0] - a[0]) * i / k, a[1] + (b[1] - a[1]) * i / k) for i in range(k + 1)]
    return out


def line_of(curve):
    return curve.get("samples") or curve.get("corners") or [curve["start"], curve["end"]]


# (TeX's purple is a crimson; the reader names colours by the nearest one it knows)
COLOURS = {"green!50!black": "green", "": "black", "purple": "red"}


def compare(graph, r):
    """(missing parts, read things never drawn)"""
    x0, x1, y0, y1 = graph["window"]
    tol = (0.012 * (x1 - x0), 0.012 * (y1 - y0))
    curves = [(line_of(c), c["color"]) for c in r["curves"]]
    missing, wrong = [], []
    for p in graph["parts"]:
        if p["part"] == "line":
            pts, col = along(p["points"]), COLOURS.get(p["colour"], p["colour"])
            if graph["cut"]:  # pgfplots hides what is outside the window
                pts = [q for q in pts if x0 <= q[0] <= x1 and y0 <= q[1] <= y1]
                if not pts:
                    continue  # nothing of it is on the page
            same = [l for l, c in curves if c == col]
            hit = sum(any(near(q, l, tol) for l in same) for q in pts) / len(pts)
            if hit < 0.97:
                missing.append(f"{p['colour']} line {hit:.0%} from ({p['points'][0][0]:.4g}, {p['points'][0][1]:.4g}) to ({p['points'][-1][0]:.4g}, {p['points'][-1][1]:.4g})")
        elif p["part"] == "dot":
            kind = "solid dot" if p["solid"] else "open dot"
            if not any(q["kind"] == kind and near(p["at"], [q["coordinate"]], tol) for q in r["points"]):
                missing.append(f"{kind} at {p['at']}")
        elif p["part"] == "words":
            if p["text"] not in r["summary"].split("Not read:")[0]:
                missing.append(f"the words {p['text']!r}")
        else:
            if p["part"] == "area" and graph["cut"]:
                across, up = zip(*p["points"])
                if min(max(across), x1) - max(min(across), x0) < tol[0] or min(max(up), y1) - max(min(up), y0) < tol[1]:
                    continue  # nothing of it is on the page
            missing.append(p["part"] + (f" {p['mark']} at {p['at']}" if p["part"] == "mark" else ""))
    drawn = [p["points"] for p in graph["parts"] if p["part"] in ("line", "area")]
    drawn = [d + d[:1] for d in drawn]
    for (l, col) in curves:
        pts = along(l)
        hit = sum(any(near(q, d, tol) for d in drawn) for q in pts) / len(pts)
        if hit < 0.95:
            wrong.append(f"{col} line {hit:.0%} true, from {l[0]} to {l[-1]}")
    dots = [p["at"] for p in graph["parts"] if p["part"] in ("dot", "mark")]
    wrong += [f"{q['kind']} at {q['coordinate']}" for q in r["points"] if not any(near(q["coordinate"], [d], tol) for d in dots)]
    # the numbers the graph is said to show, against its window (axes can go a little further)
    for name, got, a, b in (("x", r["axis_span"]["x"], x0, x1), ("y", r["axis_span"]["y"], y0, y1)):
        if abs(got[0] - a) > 0.1 * (b - a) or abs(got[1] - b) > 0.1 * (b - a):
            wrong.append(f"{name} from {got[0]} to {got[1]}, but it is drawn from {a} to {b}")
    return missing, wrong


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    exe, folder, loud = str(Path(sys.argv[1]).resolve()), Path(sys.argv[2]), "-v" in sys.argv
    files = sorted(f for f in folder.glob("*.json") if f.with_suffix(".pdf").is_file())
    # (without PDFium the reader finds no graphs, and says so only on its error output)
    os.environ.setdefault("MATH_NOTEBOOK_PDFIUM", str(Path(__file__).resolve().parents[4] / "runtime" / "pdfium.dll"))
    read = lambda f: json.loads(subprocess.run([exe, "graphs", str(f.with_suffix(".pdf"))], capture_output=True, check=True, creationflags=0x08000000).stdout)
    with ThreadPoolExecutor(2) as pool:
        answers = list(pool.map(read, files))
    count = dict(graphs=0, refused=0, whole=0, silent=0, warned=0, false_alarm=0, invented=0, other_number=0)
    for f, pages in zip(files, answers):
        graphs = json.loads(f.read_text(encoding="utf-8"))
        used = set()
        for n, g in enumerate(graphs):
            count["graphs"] += 1
            name = f"{f.stem} {n + 1} ({g['note']})"
            x, y = g["at"]
            here = [(k, b) for k, b in enumerate(pages[g["page"]]) if b["bbox"][0] - 6 <= x <= b["bbox"][2] + 6 and b["bbox"][1] - 6 <= y <= b["bbox"][3] + 6]
            exact = [(k, b["result"]) for k, b in here if b["result"]["status"] == "exact"]
            if not exact:
                count["refused"] += 1
                print(f"NOT READ     {name}: {[b['result'].get('message', b['result']) for _, b in here] or 'no drawing was found here'}")
                continue
            k, r = min(exact, key=lambda e: len(compare(g, e[1])[0]))
            if (g["page"], k) in used:
                print(f"ONE FOR TWO  {name}: the same reading as another graph")
            used.add((g["page"], k))
            missing, wrong = compare(g, r)
            said = r.get("left_out") or []
            if wrong:
                count["invented"] += 1
            if len(said) != len(missing):
                count["other_number"] += 1
                if loud:
                    print(f"other number: {len(missing)} missing, {len(said)} said")
            verdict = "whole" if not missing and not said else "warned" if missing and said else "silent" if missing else "false_alarm"
            count[verdict] += 1
            if loud or verdict in ("silent", "false_alarm") or wrong:
                print(f"{verdict.upper():12} {name}")
                for m in missing:
                    print("     missing:", m)
                for w in wrong:
                    print("     never drawn:", w)
                for s in said:
                    print("     said:", s)
        for i, page in enumerate(pages):
            for k, b in enumerate(page):
                if b["result"]["status"] == "exact" and (i, k) not in used:
                    print(f"EXTRA GRAPH  {f.stem} page {i + 1}: {b['result']['summary'][:160]}")
    print(count)
    if "--save" in sys.argv:
        if count["silent"] or count["false_alarm"] or count["invented"] or count["refused"]:
            sys.exit("Not saved: some readings do not agree with what was drawn.")
        said = {f.stem: [b["result"].get("summary", "") for page in pages for b in page] for f, pages in zip(files, answers)}
        (folder / "summaries.json").write_text(json.dumps(said, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
