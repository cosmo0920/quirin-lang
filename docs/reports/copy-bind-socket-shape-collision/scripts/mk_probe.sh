#!/bin/sh
# mk.sh <tree> <dir>: write a probe crate at <dir> bound to <tree>/compiler
set -e
mkdir -p "$2/src"
cp "$(dirname "$0")/main.rs" "$2/src/main.rs"
cp "$1/Cargo.lock" "$2/Cargo.lock"
cat > "$2/Cargo.toml" <<TOML
[package]
name = "cb-probe"
version = "0.0.0"
edition = "2024"
[dependencies]
qcore-compiler = { path = "$1/compiler" }
[workspace]
TOML
