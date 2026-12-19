#!/bin/sh
# Builds the web interface into apps/web/dist.
set -eu
cd "$(dirname "$0")/.."
./scripts/build-wasm.sh
bun install --frozen-lockfile
bun scripts/licenses.ts
cd apps/web
bun run build
