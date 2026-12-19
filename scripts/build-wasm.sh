#!/bin/sh
# Builds the Rust core for the browser into apps/web/src/wasm.
set -eu
cd "$(dirname "$0")/.."

# The tool must have exactly the version of the library.
version=$(cargo metadata --format-version 1 --locked --filter-platform wasm32-unknown-unknown |
  sed -n 's/.*"name":"wasm-bindgen","version":"\([^"]*\)".*/\1/p')
tool=$(command -v wasm-bindgen || true)
if [ "$("$tool" --version 2>/dev/null)" != "wasm-bindgen $version" ]; then
  tool="target/tools/bin/wasm-bindgen"
fi
if [ "$("$tool" --version 2>/dev/null)" != "wasm-bindgen $version" ]; then
  cargo install wasm-bindgen-cli --version "$version" --locked --root target/tools
fi

cargo build -p recall-wasm --profile wasm --target wasm32-unknown-unknown --locked
"$tool" --target web --remove-name-section --out-dir apps/web/src/wasm target/wasm32-unknown-unknown/wasm/recall_wasm.wasm
