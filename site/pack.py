"""Puts the site together in target/site. Called by build.sh.

pack.py <version> <installers> <voice.wasm> <out>
"""
import json
import re
import shutil
import sys
from pathlib import Path

version, installers, voice, public = sys.argv[1], *map(Path, sys.argv[2:])
here = Path(__file__).parent

if public.exists():
    shutil.rmtree(public)
shutil.copytree(here / "public", public, ignore=shutil.ignore_patterns(".DS_Store"))
page = public / "index.html"
page.write_text(page.read_text().replace("@VERSION@", version))
shutil.copy(voice, public / "voice.wasm")
(public / "download").mkdir()
for name in ("Bolo.dmg", "Bolo-Setup.exe"):
    shutil.copy(installers / name, public / "download" / name)
notices = (here.parent / "THIRD-PARTY-NOTICES.md").read_text()
(public / "licenses.txt").write_text(
    notices + "\n\n## On this website\n\nThe page hears with the same tinyasr and the same models, not changed: "
    "/voice.wasm is tinyasr as WebAssembly, and the browser gets the models from Hugging Face.\n")

# The page offers the languages of the app, from the same place.
source = (here.parent / "src" / "languages.rs").read_text()
origin = re.search(r'FROM: &str = "([^"]+)"', source)[1]
one = r'File \{\s*name: "([^"]+)",\s*size: ([\d_]+),\s*sum:\s*"(\w+)",?\s*\}'


def file(match):
    return {"url": f"{origin}/{match[0]}.gz", "size": int(match[1]), "sum": match[2]}


files = [file(match) for match in re.findall(one, source.split("const FILES")[1])]
languages = [
    {"code": code, "name": name, "own": own, **files[int(at)]}
    for code, name, own, at in re.findall(r'^    l\("([^"]+)", "([^"]+)", "([^"]+)", (\d+)\),$', source, re.M)
]
count = int(re.search(r"ALL: \[Language; (\d+)\]", source)[1])
if len(languages) != count:
    sys.exit(f"{len(languages)} languages of {count} were read.")
quiet = file(re.search("QUIET: File = " + one, source).groups())
(public / "languages.json").write_text(json.dumps({"quiet": quiet, "languages": languages}, ensure_ascii=False))
