#!/bin/sh
# Builds target/installer/Bolo-Setup.exe for 64-bit Windows 10 and 11, on a Mac
# or Linux with mingw-w64 and makensis.
set -eu
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
  cargo build --release --target x86_64-pc-windows-gnu
mkdir -p target/installer
makensis -V2 -DVERSION="$version" installer/windows/bolo.nsi
ls -l target/installer/Bolo-Setup.exe
shasum -a 256 target/installer/Bolo-Setup.exe
