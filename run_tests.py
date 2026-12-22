"""Runs every test of the workspace, silently and quickly.

    python -I run_tests.py                 all tests
    python -I run_tests.py linecheck guide only the test programs whose name contains one of these

Cargo makes one test program per file in tests/ and one per library. Run plainly, `cargo test`
starts them one after another. This starts three groups side by side instead:
- the slow ones that read PDFs and pictures, one at a time (each already uses the network's threads);
- the ones that drive the program's window with no window open;
- the libraries' own tests.
frame_time measures speed, so it runs last, with nothing beside it.
No sound is played (MATH_NOTEBOOK_TEST=1) and no window opens.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json
import os
import re
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
CARGO = Path(shutil.which('cargo') or Path.home() / '.cargo' / 'bin' / 'cargo.exe')
ENV = dict(os.environ, MATH_NOTEBOOK_TEST='1', PATH=f'{CARGO.parent}{os.pathsep}{os.environ["PATH"]}')
SLOW = {'pdf', 'pdfimport', 'picture_time', 'features', 'import_file', 'lessons', 'lesson_graphs'}
ALONE = {'frame_time'}


def build(wanted):
    """Compiles the test programs and returns (name, kind, program, folder to run in) of each.
    Most of the time goes into linking (joining a program's parts into one file), once for every
    test program, so with names given only those are built."""
    only = []
    if wanted:
        files = {f.stem for f in HERE.glob('*/*/tests/*.rs') if any(w in f.stem for w in wanted)}
        libs = [f.parent.name for f in HERE.glob('*/*/Cargo.toml') if any(w in f.parent.name.replace('-', '_') for w in wanted)]
        only = [a for f in sorted(files) for a in ('--test', f)] + (['--lib'] if libs else [])
        if not only:
            sys.exit('No test program has a name like that.')
    r = subprocess.run([str(CARGO), 'test', '--workspace', '--no-run', '--message-format=json', *only], cwd=HERE, env=ENV,
                       capture_output=True, text=True, encoding='utf-8')
    if r.returncode:
        for line in r.stdout.splitlines():
            m = json.loads(line)
            if m.get('reason') == 'compiler-message' and m['message']['level'] == 'error':
                print(m['message']['rendered'])
        sys.exit(r.stderr[-1500:])
    out = []
    for line in r.stdout.splitlines():
        m = json.loads(line)
        if m.get('reason') == 'compiler-artifact' and m.get('executable') and m['profile']['test']:
            out.append((m['target']['name'], m['target']['kind'][0], m['executable'], os.path.dirname(m['manifest_path'])))
    return out


def run(program):
    name, _, exe, folder = program
    start = time.time()
    r = subprocess.run([exe, '--test-threads', '1'], cwd=folder, env=ENV, capture_output=True, text=True,
                       encoding='utf-8', errors='replace')
    results = re.findall(r'test result: (.*)', r.stdout)
    ok = r.returncode == 0
    print(f'{"ok  " if ok else "FAIL"} {os.path.basename(folder)}/{name}: {time.time() - start:.0f} s, '
          f'{results[-1].split(";")[0] + ";" + results[-1].split(";")[1] if results else "no result"}', flush=True)
    if not ok:
        print(r.stdout[-3500:], r.stderr[-1500:], flush=True)
    return ok, sum(int(n) for n in re.findall(r'(\d+) passed', ' '.join(results)))


def main():
    wanted = sys.argv[1:]
    start = time.time()
    programs = [p for p in build(wanted) if not wanted or any(w in p[0] for w in wanted)]
    print(f'{len(programs)} test programs ready after {time.time() - start:.0f} s', flush=True)
    groups = {'slow': [], 'window': [], 'libraries': [], 'alone': []}
    for p in programs:
        kind = 'alone' if p[0] in ALONE else 'slow' if p[0] in SLOW else 'window' if p[1] == 'test' else 'libraries'
        groups[kind].append(p)
    with ThreadPoolExecutor(3) as pool:
        done = sum(pool.map(lambda k: [run(p) for p in groups[k]], ['slow', 'window', 'libraries']), [])
    done += [run(p) for p in groups['alone']]
    failed = sum(not ok for ok, _ in done)
    print(f'{sum(n for _, n in done)} tests passed; {failed} test programs failed; {time.time() - start:.0f} s')
    sys.exit(1 if failed or not done else 0)


if __name__ == '__main__':
    main()
