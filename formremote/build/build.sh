#!/usr/bin/env bash
set -euo pipefail

usage() {
  echo "usage: formremote/build/build.sh <triple>" >&2
  echo "  triples: aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-gnu x86_64-pc-windows-msvc" >&2
  exit 2
}

[ $# -eq 1 ] || usage
TRIPLE=$1
case "$TRIPLE" in
  aarch64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=11.0 ;;
  x86_64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=10.15 ;;
  x86_64-unknown-linux-gnu) ;;
  x86_64-pc-windows-msvc) export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static" ;;
  *) usage ;;
esac

HERE=$(cd "$(dirname "$0")/.." && pwd)
OUT=${OUT:-$HERE/dist}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$HERE/target}
export RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-1.100.1}
export CARGO_INCREMENTAL=0
CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HERE=/formremote --remap-path-prefix=$CARGO_HOME=/cargo"

cd "$HERE"
python3 pack.py licences
cargo build --release --locked --target "$TRIPLE" -p formremote
python3 pack.py stage --triple "$TRIPLE" --built "$CARGO_TARGET_DIR/$TRIPLE/release" --out "$OUT"
echo "compiler $(rustc --version)"
