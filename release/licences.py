"""Writes the licences folder of the release zip: python -I release/licences.py <folder>
(run by build-release.sh, from the workspace folder).

- THIRD-PARTY.txt: every library MathNotebook.exe is built from, with version, licence and home page.
- LICENCE-TEXTS.txt: the licence texts of those libraries. Licences such as MIT ask for their text and
  copyright line to go along with every copy of the program, so a list of names is not enough. Many
  libraries share the same text, so each text is written once, under the libraries it covers.
- PDFium.txt and ONNX-Runtime.txt: the texts of the two DLLs in the runtime folder.
- Math-Notebook.txt: this program's own licence.

Where the texts come from: cargo keeps the source of every library, nearly always with its licence
file. The few that lack one are in release/licence-texts, taken from the library's own repository at
the version used (TEXTS_HERE). A library with no text at all stops the build, so none is forgotten.
"""
from pathlib import Path
import json
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
TEXTS = HERE / 'licence-texts'
LINE = '=' * 70
# libraries whose published package has no licence file: start of the name -> files in licence-texts
TEXTS_HERE = {
    'accesskit': ['accesskit-MIT.txt', 'accesskit-APACHE.txt', 'accesskit-chromium.txt'],
    'alloc-stdlib': ['alloc-stdlib-BSD.txt'],
    'clipboard-win': ['clipboard-win-BSL.txt'],
    'dasp_sample': ['dasp-MIT.txt'],
    'ecolor': ['egui-MIT.txt'], 'eframe': ['egui-MIT.txt'], 'egui': ['egui-MIT.txt'], 'emath': ['egui-MIT.txt'],
    'epaint': ['egui-MIT.txt'],
    'krilla': ['krilla-MIT.txt', 'krilla-NOTICE.txt'],
    'profiling': ['profiling-MIT.txt'],
    'roman-numerals-rs': ['roman-numerals-LICENCE.txt'],
    'rquickjs': ['rquickjs-MIT.txt'],
}
# texts deeper inside a package: code or fonts from others that are built into the program
DEEPER = {
    'epaint_default_fonts': ['fonts/*.txt'],
    'krilla': ['icc/LICENSE'],
    'regex-syntax': ['src/unicode_tables/LICENSE-UNICODE'],
    'rquickjs-sys': ['quickjs/LICENSE'],
    'tracing-core': ['src/spin/LICENSE'],
}
LICENCE_FILE = re.compile(r'(?i)(licen[cs]e|copying|notice|unlicense|copyright)')


def libraries():
    """The packages the program is built from: the dependency graph, walked from nb-native."""
    meta = json.loads(subprocess.run(
        ['cargo', 'metadata', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc'],
        capture_output=True, text=True, encoding='utf-8', check=True).stdout)
    nodes = {n['id']: n for n in meta['resolve']['nodes']}
    packages = {p['id']: p for p in meta['packages']}
    seen, todo = set(), [next(p['id'] for p in meta['packages'] if p['name'] == 'nb-native')]
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] in (None, 'normal') for k in d['dep_kinds'])]
    return sorted((packages[i] for i in seen if packages[i]['source']), key=lambda p: (p['name'], p['version']))


def licence_files(package):
    folder = Path(package['manifest_path']).parent
    files = sorted(f for f in folder.iterdir()
                   if f.is_file() and LICENCE_FILE.match(f.name) and f.suffix.lower() not in ('.rs', '.py'))
    choice = package.get('license') or ''
    files = [f for f in files if 'gpl' not in f.name.lower()]  # offered as another choice, never used
    if 'MIT' in choice and 'AND' not in choice and re.search(r'OR|/', choice):
        # "MIT or another": used under MIT, so the other text is not needed (a notice still is)
        files = [f for f in files if 'mit' in f.name.lower() or re.match(r'(?i)notice|copyright', f.name)] or files
    if not files:
        name = max((n for n in TEXTS_HERE if package['name'].startswith(n)), key=len, default=None)
        files = [TEXTS / t for t in TEXTS_HERE.get(name, [])]
    if not files:
        sys.exit(f"{package['name']} {package['version']} ({choice}) has no licence text: put it in "
                 'release/licence-texts and name it in TEXTS_HERE (release/licences.py).')
    for pattern in DEEPER.get(package['name'], []):
        found = sorted(folder.glob(pattern))
        if not found:
            sys.exit(f"{package['name']}: {pattern} is not there any more (release/licences.py, DEEPER)")
        files += found
    return files


def read(path):
    return path.read_bytes().decode('utf-8', errors='replace').replace('\r\n', '\n').strip('\n')


def write(path, text):
    path.write_text(text.rstrip('\n') + '\n', encoding='utf-8', newline='\r\n')


def main():
    out = Path(sys.argv[1])
    libs = libraries()
    rows, texts = [], {}  # texts: the text without its spacing -> (the text, the libraries under it)
    for p in libs:
        home = p.get('repository') or p.get('homepage') or ''
        rows.append(f"{p['name']} {p['version']}: {p.get('license') or 'see its home page'}  {home}")
        if 'MPL' in (p.get('license') or ''):
            rows.append(f"  (its source code: https://crates.io/crates/{p['name']}/{p['version']})")
        for f in licence_files(p):
            text = read(f)
            names = texts.setdefault(' '.join(text.split()), (text, []))[1]
            if (name := f"{p['name']} {p['version']}") not in names:
                names.append(name)
    temml = read(HERE.parent / 'crates/nb-core/assets/TEMML-LICENSE.txt')
    texts[' '.join(temml.split())] = (temml, ['Temml'])

    write(out / 'THIRD-PARTY.txt', '\n'.join([
        'Math Notebook is built from these open-source libraries.',
        'Each is used under the licence named here. The texts are in LICENCE-TEXTS.txt.', '', *rows, '',
        'Beside the program (runtime folder): PDFium (BSD-3-Clause, https://pdfium.googlesource.com/pdfium/;',
        'texts in PDFium.txt) and ONNX Runtime (MIT, https://github.com/microsoft/onnxruntime; texts in',
        'ONNX-Runtime.txt).',
        'Inside the program: Temml 0.14 (MIT, https://temml.org), run by QuickJS (MIT).']))
    parts = [f'The licence texts of the {len(libs)} libraries in Math Notebook, and of Temml.\n'
             'Each text is here once, under the names of the libraries it covers.']
    for text, names in sorted(texts.values(), key=lambda t: (-len(t[1]), t[1][0])):
        parts.append(f'{LINE}\nLicence of: {", ".join(names)}\n{LINE}\n\n{text}')
    write(out / 'LICENCE-TEXTS.txt', '\n\n'.join(parts))
    for name, folder, first in (('PDFium', 'pdfium', 'pdfium.txt'), ('ONNX-Runtime', 'onnxruntime', 'LICENSE.txt')):
        files = sorted((TEXTS / folder).iterdir(), key=lambda f: (f.name != first, f.name))
        write(out / f'{name}.txt', '\n\n'.join(f'{LINE}\n{f.stem}\n{LINE}\n\n{read(f)}' for f in files))
    # LICENSE is at the top of the public repository, and one folder up in the private one
    own = next(f for f in (HERE.parent / 'LICENSE', HERE.parent.parent / 'LICENSE') if f.exists())
    write(out / 'Math-Notebook.txt', read(own))
    print(f'Licences: {len(libs)} libraries, {len(texts)} different texts.')


if __name__ == '__main__':
    main()
