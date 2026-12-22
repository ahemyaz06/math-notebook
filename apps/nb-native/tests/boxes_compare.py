"""Compares what a screen reader is given by every dialog box in two versions of the program.

    python -I boxes_compare.py <old1> <old2> <new1> <new2>

Each is a folder tests/boxes.rs wrote (BOXES_OUT). Each version is run twice: a step that differs
between two runs of one version differs by chance and says nothing. Run both versions with the same
TECTONIC, MATH_NOTEBOOK_PDFIUM, MATH_NOTEBOOK_ONNXRUNTIME and MATH_NOTEBOOK_GRAPH_MODELS, or the
Settings box differs for a reason that is not the program.
"""
import re
import sys
from pathlib import Path


def steps(folder, name):
    return re.split(r"(?m)^(?=== |----$)", (Path(folder) / name).read_text(encoding="utf-8"))


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    folders = sys.argv[1:5]
    names = sorted(p.name for p in Path(folders[0]).glob("*.txt"))
    for f in folders[1:]:
        assert sorted(p.name for p in Path(f).glob("*.txt")) == names, f"{f} has other boxes than {folders[0]}"
    total = chance = other = 0
    for n in names:
        a, b, c, d = (steps(f, n) for f in folders)
        if len({len(a), len(b), len(c), len(d)}) > 1:
            print(f"{n}: not the same number of steps")
            other += 1
        for i, (p, q, r, s) in enumerate(zip(a, b, c, d)):
            total += 1
            chance += p != q or r != s
            if not {p, q} & {r, s}:
                other += 1
                if other <= 10:
                    old, new = p.splitlines(), r.splitlines()
                    print(f"{n}, step {i}: {old[0]}")
                    print("\n".join(["  old " + x[:300] for x in old if x not in new] + ["  new " + x[:300] for x in new if x not in old]))
    print(f"{total} steps; {chance} differ between two runs of one version; {other} differ between the versions")
    sys.exit(other > 0)


if __name__ == "__main__":
    main()
