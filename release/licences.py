"""Lists every library MathNotebook.exe is built from, with its version, licence and home page,
from `cargo metadata` (run from the rust-notebook folder by build-release.sh). The runtime files
(PDFium, ONNX Runtime) and Temml are named at the end, since cargo does not know them."""
import json
import subprocess

meta = json.loads(subprocess.run(
    ["cargo", "metadata", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"],
    capture_output=True, text=True, check=True).stdout)
# only what the program uses: walk the dependency graph from nb-native
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
packages = {p["id"]: p for p in meta["packages"]}
root = next(p["id"] for p in meta["packages"] if p["name"] == "nb-native")
seen, todo = set(), [root]
while todo:
    i = todo.pop()
    if i in seen:
        continue
    seen.add(i)
    for d in nodes[i]["deps"]:
        if any(k["kind"] in (None, "normal") for k in d["dep_kinds"]):
            todo.append(d["pkg"])

print("Math Notebook is built from these open-source libraries.")
print("Each is used under the licence named here; the licence texts are at each home page.")
print()
for p in sorted((packages[i] for i in seen if packages[i]["source"]), key=lambda p: p["name"]):
    home = p.get("repository") or p.get("homepage") or ""
    print(f"{p['name']} {p['version']}: {p.get('license') or 'see its home page'}  {home}")
print()
print("Beside the program (runtime folder): PDFium (BSD-3-Clause, https://pdfium.googlesource.com/pdfium/),")
print("ONNX Runtime (MIT, https://github.com/microsoft/onnxruntime).")
print("Inside the program: Temml 0.14 (MIT, https://temml.org), run by QuickJS (MIT).")
