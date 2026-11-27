#!/bin/sh
# Construit ardoise.exe (compilation croisée Linux -> Windows) puis l'installateur NSIS.
# Prérequis : mingw-w64, nsis, et soit la cible rustup x86_64-pc-windows-gnu,
# soit (sans accès à rustup) un rustc + rust-src de la distribution avec RUST_SRC=<chemin de library/>
# patché pour Windows (voir docs) : la std est alors recompilée avec -Zbuild-std.
set -e
cd "$(dirname "$0")/.."
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
if [ -n "$RUST_SRC" ]; then
  __CARGO_TESTS_ONLY_SRC_ROOT="$RUST_SRC" RUSTC_BOOTSTRAP=1 \
    cargo build --release -Zbuild-std=std,panic_abort --target x86_64-pc-windows-gnu
else
  cargo build --release --target x86_64-pc-windows-gnu
fi
mkdir -p dist
makensis -V2 installer/ardoise.nsi
echo "-> dist/Ardoise-Setup-$VERSION.exe"
