#!/bin/sh
# Builds Recall for this computer and packs it into dist/recall-<version>-<system>.tar.gz.
# The web interface has to be built already.
set -eu
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
case "$(uname -s)" in
  Darwin) system=macos ;;
  *) system=linux ;;
esac
case "$(uname -m)" in
  arm64 | aarch64) system=$system-arm64 ;;
  *) system=$system-x64 ;;
esac
name="recall-$version-$system"

cargo build --profile dist --locked -p recall-cli -p recall-server
rm -rf "dist/$name" "dist/$name.tar.gz"
mkdir -p "dist/$name"
cp target/dist/recall target/dist/recall-server LICENSE README.md CHANGELOG.md "dist/$name"
cp -R apps/web/dist "dist/$name/web"
tar -C dist -czf "dist/$name.tar.gz" "$name"
rm -r "dist/$name"
echo "dist/$name.tar.gz"
