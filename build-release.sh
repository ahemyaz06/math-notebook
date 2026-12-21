#!/usr/bin/env bash
# Builds the Math Notebook release zip, in Git Bash, from this folder: bash build-release.sh
#
# Why a script: an optimized build keeps the full path of every library file in its error
# messages, and on this computer those paths start with the home folder, so the user name was in
# MathNotebook.exe about 370 times (0.9.0 review, 2026-11-29). --remap-path-prefix makes rustc
# write a short stand-in instead ("cargo\registry\..."). It is set here, not in .cargo/config.toml,
# because a change of flags rebuilds everything: the release build has its own folder,
# target/dist, so everyday builds keep their cache.
#
# What it makes: dist/MathNotebook-<version>/ and dist/MathNotebook-<version>.zip, with
# MathNotebook.exe, runtime/ (PDFium, ONNX Runtime, the picture models), "Read me first.txt",
# the NVDA add-on, and licences/ (the libraries and the full text of their licences). It stops if the user name is still in the exe.
#
# Time: the first run builds every library again, about 6 to 10 minutes with 2 jobs; later runs
# take about a minute.
set -euo pipefail
cd "$(dirname "$0")"
export PATH="$HOME/.cargo/bin:$PATH"

win() { (cd "$1" && pwd -W) | sed 's#/#\\#g'; }   # a folder as Windows writes it: C:\Users\...
fwd() { (cd "$1" && pwd -W); }                     # and with forward slashes
HERE=$(win .)
CARGO_DIR=$(win "${CARGO_HOME:-$HOME/.cargo}")
RUSTUP_DIR=$(win "${RUSTUP_HOME:-$HOME/.rustup}")
FLAGS=""
for pair in "$CARGO_DIR=cargo" "$RUSTUP_DIR=rustup" "$HERE=math-notebook" \
            "$(fwd "${CARGO_HOME:-$HOME/.cargo}")=cargo" "$(fwd .)=math-notebook"; do
  FLAGS="$FLAGS --remap-path-prefix=$pair"
done
# the program's debug-file name (MathNotebook.pdb) is written without its folder
FLAGS="$FLAGS -C link-arg=/PDBALTPATH:%_PDB%"

RUSTFLAGS="$FLAGS" cargo build --release -p nb-native --target-dir target/dist
EXE=target/dist/release/MathNotebook.exe

NAME=$(basename "$HOME")
# the public GitHub address (github.com/<account>/math-notebook/releases) may start with the
# same letters, and so may GitHub's API address for it (api.github.com/repos/<account>, used by
# Help > Check for updates); they are meant to be there, so they are not counted
ALL=$(grep -a -i -o "$NAME" "$EXE" | wc -l || true)
PUBLIC=$(grep -a -i -o -E "github\.com/(repos/)?$NAME" "$EXE" | wc -l || true)
COUNT=$((ALL - PUBLIC))
if [ "$COUNT" -ne 0 ]; then
  echo "The user name is still in $EXE ($COUNT times):"
  grep -a -i -o ".\{0,40\}$NAME.\{0,40\}" "$EXE" | sort | uniq -c | sort -rn | head -5
  exit 1
fi
echo "Checked: the user name is not in MathNotebook.exe."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
OUT="dist/MathNotebook-$VERSION"
rm -rf "$OUT" "$OUT.zip"
mkdir -p "$OUT/licences"
cp "$EXE" "$OUT/"
cp -r runtime "$OUT/runtime"
for f in pdfium.dll onnxruntime.dll graph_reader/meta.json graph_reader/pixels.onnx graph_reader/numbers.onnx graph_reader/checker.onnx; do
  if [ ! -f "$OUT/runtime/$f" ]; then
    echo "runtime/$f is missing: the zip would not read PDFs or pictures. Put the runtime files in runtime/ first."
    exit 1
  fi
done
cp "release/Read me first.txt" "$OUT/"
cp nvda-addon/*.nvda-addon "$OUT/" 2>/dev/null || echo "No NVDA add-on file (python -I nvda-addon/build.py makes it)."
python -I release/licences.py "$OUT/licences"
python -I -c "import shutil,sys; shutil.make_archive(sys.argv[1], 'zip', 'dist', sys.argv[2])" "$OUT" "MathNotebook-$VERSION"
(cd dist && sha256sum "MathNotebook-$VERSION.zip" > SHA256SUMS.txt)
echo "Made $OUT.zip"
