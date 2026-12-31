#!/bin/sh
# Puts bolo.ferdousmikdad.com together in target/site.
#
#   sh site/build.sh <version> <folder with Bolo.dmg and Bolo-Setup.exe>
#   cd site && npx wrangler dev       # look at it here
#   cd site && npx wrangler deploy    # put it online
set -eu
version=$1
installers=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."
engine=target/web-engine
if [ ! -f $engine/package/sherpa-onnx-wasm-nodejs.wasm ]; then
  mkdir -p $engine
  curl -fL --progress-bar https://registry.npmjs.org/sherpa-onnx/-/sherpa-onnx-2.0.4.tgz -o $engine/engine.tgz
  [ "$(shasum -a 512 $engine/engine.tgz | cut -d ' ' -f 1)" = "05aa46f9d9ac98944bf31eb15429de5d96b520bef419a61334e640a5276baa7b9b037e72db2b1bf76bf372fc5b2aab477daa152aae56801afe104056a9235a91" ] || { echo "This is not the right engine."; exit 1; }
  tar -xzf $engine/engine.tgz -C $engine
fi
python3 -I site/pack.py "$version" "$installers" vendor/model $engine/package target/site
du -sh target/site
