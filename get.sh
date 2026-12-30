#!/bin/sh
# Fetches the voice model and the engine that runs it into vendor/, and
# checks each file. Needed once before building.
set -eu
cd "$(dirname "$0")"
model=https://huggingface.co/csukuangfj2/sherpa-onnx-streaming-zipformer-bn-vosk-2026-02-09/resolve/4a761bfbd996b144c15ab101c0feb3a10078df0c
engine=https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/sherpa-onnx-v2.0.4
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p vendor/model vendor/mac vendor/windows

check() {
  [ "$(shasum -a 256 "$2" | cut -d ' ' -f 1)" = "$1" ] || { echo "$2 is not the right file."; exit 1; }
}
for one in \
  779f2412d6fa56f76be9fe71349cdf3edd10434ae9b1fc5e49834fb904320516:encoder.onnx \
  fc03e8ca154593b95748198a56de115d4e6048d97c41692f93dfefb05f3693b4:decoder.onnx \
  1df7319f4f9c36d7130cacaf629e1d52e904070e7a14bca9d4f209edeb162da6:joiner.onnx \
  6f3a4d64d7da07e7dd7f3fd679e07607be3ec149d1b807726dbb8bbcc80a9fe1:tokens.txt; do
  file=${one#*:}
  curl -fL --progress-bar "$model/$file" -o "$work/$file"
  check "${one%%:*}" "$work/$file"
  mv "$work/$file" "vendor/model/$file"
done
# "no-tts": without the part that speaks, which would bring a GPL library.
curl -fL --progress-bar "$engine-osx-universal2-shared-no-tts.tar.bz2" -o "$work/mac.tar.bz2"
check 45b7e718e7cc33421b1f19351578b8fbe74badc7672e58eb1f61314254c93a0d "$work/mac.tar.bz2"
curl -fL --progress-bar "$engine-win-x64-shared-MT-Release-no-tts.tar.bz2" -o "$work/win.tar.bz2"
check 156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8 "$work/win.tar.bz2"
tar -xjf "$work/mac.tar.bz2" -C "$work"
tar -xjf "$work/win.tar.bz2" -C "$work"
cp "$work"/sherpa-onnx-*osx*/lib/libonnxruntime.dylib "$work"/sherpa-onnx-*osx*/lib/libsherpa-onnx-c-api.dylib vendor/mac/
cp "$work"/sherpa-onnx-*win*/lib/onnxruntime.dll "$work"/sherpa-onnx-*win*/lib/sherpa-onnx-c-api.dll vendor/windows/
echo "All there."
