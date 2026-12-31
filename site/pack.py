"""Puts the site together in target/site: the page, and the big files in parts
small enough for Cloudflare. Called by build.sh.

pack.py <version> <installers> <model> <engine> <out>
"""
import hashlib
import json
import shutil
import sys
from pathlib import Path

PART = 20 * 1024 * 1024
version, installers, model, engine, out = sys.argv[1], *map(Path, sys.argv[2:])
here = Path(__file__).parent
public = out / "public"

if out.exists():
    shutil.rmtree(out)
shutil.copytree(here / "public", public, ignore=shutil.ignore_patterns(".DS_Store"))
(public / "parts").mkdir()
(public / "engine").mkdir()


def parts(path):
    """The name of each part is its sum, so it can be kept forever."""
    whole = path.read_bytes()
    made = []
    for at in range(0, len(whole), PART):
        part = whole[at:at + PART]
        name = hashlib.sha256(part).hexdigest()[:32] + (".wasm" if path.suffix == ".wasm" else ".bin")
        (public / "parts" / name).write_bytes(part)
        made.append({"url": f"/parts/{name}", "size": len(part)})
    return {"size": len(whole), "sum": hashlib.sha256(whole).hexdigest(), "parts": made}


page = public / "index.html"
page.write_text(page.read_text().replace("@VERSION@", version))
shutil.copy(here.parent / "THIRD-PARTY-NOTICES.md", public / "licenses.txt")
with open(public / "licenses.txt", "a") as notices:
    notices.write("\n\n## On this website\n\nThe voice runs in the browser with the WebAssembly build of sherpa-onnx 2.0.4 "
                  "(npm package sherpa-onnx, Apache-2.0). Changed: engine.js uses files in memory in place of Node.js files.\n")

glue = (engine / "sherpa-onnx-wasm-nodejs.js").read_text()
for old, new in (
    ('if(!ENVIRONMENT_IS_NODE){throw new Error("NODERAWFS is currently only supported on Node.js environment.")}', ""),
    ("for(var _key in NODERAWFS){FS[_key]=_wrapNodeError(NODERAWFS[_key])}", ""),
    ('var nodePath=require("path")', "var nodePath=globalThis.enginePath"),
):
    if glue.count(old) != 1:
        sys.exit("The engine is not the one this was made for.")
    glue = glue.replace(old, new)
(public / "engine" / "engine.js").write_text(
    "// sherpa-onnx 2.0.4, Apache-2.0. Changed for Bolo: files are in memory, not those of Node.js.\n" + glue)
shutil.copy(engine / "sherpa-onnx-asr.js", public / "engine" / "asr.js")

(public / "engine" / "files.json").write_text(json.dumps([
    {"name": name, **parts(path)} for name, path in [
        ("engine.wasm", engine / "sherpa-onnx-wasm-nodejs.wasm"),
        *((name, model / name) for name in ("encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt")),
    ]]))
(out / "downloads.json").write_text(json.dumps({
    f"/download/{name}": {"name": name, "type": kind, **parts(installers / name)} for name, kind in [
        ("Bolo.dmg", "application/x-apple-diskimage"),
        ("Bolo-Setup.exe", "application/vnd.microsoft.portable-executable"),
    ]}))
