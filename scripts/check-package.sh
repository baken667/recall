#!/bin/sh
# Unpacks an archive far from the source and checks that both programs work.
# Run: scripts/check-package.sh dist/recall-0.1.1-linux-x64.tar.gz
set -eu
archive=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work=$(mktemp -d)
server=
trap '[ -z "$server" ] || kill "$server"; rm -rf "$work"' EXIT
cd "$work"
tar -xzf "$archive" --strip-components 1
./recall --version

port=3917
RECALL_AUTH=none RECALL_FOLDER="$work/data" RECALL_LISTEN="127.0.0.1:$port" ./recall-server > log 2>&1 &
server=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do
  curl -fs "http://localhost:$port/v1/about" > about && break
  sleep 1
done
cat log about
echo
curl -fs "http://localhost:$port/" | grep -q '<title>Recall</title>'
