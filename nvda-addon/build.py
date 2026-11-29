"""Packs the add-on: python build.py makes mathNotebook-<version>.nvda-addon next to this file.
An .nvda-addon file is a zip of the addon folder; opening it with NVDA running installs it."""

import pathlib
import re
import zipfile

here = pathlib.Path(__file__).parent
source = here / "addon"
version = re.search(r"^version\s*=\s*(\S+)", (source / "manifest.ini").read_text(encoding="utf-8"), re.M).group(1)
out = here / f"mathNotebook-{version}.nvda-addon"
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
	for path in sorted(source.rglob("*")):
		if path.is_file() and "__pycache__" not in path.parts:
			z.write(path, path.relative_to(source).as_posix())
print(f"made {out.name}: {', '.join(zipfile.ZipFile(out).namelist())}")
