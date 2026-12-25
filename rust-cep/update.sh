#!/bin/sh
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cep3=${1:-"$root/.pages/cep3-f4987a07b436647b47a7.bin"}
case "$cep3" in
  /*) ;;
  *) cep3="$PWD/$cep3" ;;
esac
if [ ! -f "$cep3" ]; then
  echo "Base CEP3 não encontrada: $cep3" >&2
  exit 1
fi
cd "$root"
cargo run --release --manifest-path rust-cep/Cargo.toml --example measure -- "$cep3"
python3 rust-cep/scripts/generate_bitmap.py
cargo build --release --manifest-path rust-cep/Cargo.toml
