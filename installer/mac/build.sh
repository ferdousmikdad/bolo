#!/bin/sh
# Builds Bolo.app and target/installer/Bolo.dmg, for Apple chips and Intel.
#
# Not signed by Apple: another Mac blocks the first start, and the user allows
# it in System Settings, Privacy & Security, Open Anyway. With an own signing
# certificate in the keychain macOS keeps the permissions between builds.
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

out=target/installer
app=$out/Bolo.app
rm -rf "$app" "$out/Bolo.dmg"
inside=$app/Contents
mkdir -p "$inside/MacOS" "$inside/Resources/model" "$inside/Frameworks"
lipo -create -output "$inside/MacOS/bolo" \
  target/aarch64-apple-darwin/release/bolo target/x86_64-apple-darwin/release/bolo
sed "s/@VERSION@/$version/g" installer/mac/Info.plist > "$inside/Info.plist"
cp vendor/model/* "$inside/Resources/model/"
cp vendor/mac/*.dylib "$inside/Frameworks/"
cp assets/menu*.png LICENSE THIRD-PARTY-NOTICES.md "$inside/Resources/"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/Bolo.iconset"
for size in 16 32 128 256 512; do
  double=$((size * 2))
  sips -z $size $size assets/icon.png --out "$work/Bolo.iconset/icon_${size}x${size}.png" >/dev/null
  sips -z $double $double assets/icon.png --out "$work/Bolo.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$work/Bolo.iconset" -o "$inside/Resources/Bolo.icns"

name=${BOLO_SIGN:-Mikuda own signing}
who=$(security find-identity -p codesigning 2>/dev/null | awk -v name="\"$name\"" 'index($0, name) { print $2; exit }')
who=${who:--}
for one in "$inside"/Frameworks/*.dylib; do
  codesign --force --timestamp=none --sign "$who" "$one"
done
codesign --force --timestamp=none --sign "$who" --identifier com.ferdousmikdad.bolo "$app"
codesign --verify --deep --strict "$app"

mkdir "$work/disk"
cp -R "$app" "$work/disk/"
ln -s /Applications "$work/disk/Applications"
hdiutil create -volname Bolo -srcfolder "$work/disk" -ov -format ULFO "$out/Bolo.dmg" >/dev/null
hdiutil verify "$out/Bolo.dmg" 2>&1 | tail -n 1
ls -l "$out/Bolo.dmg"
shasum -a 256 "$out/Bolo.dmg"
