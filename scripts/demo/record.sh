#!/bin/sh
# Records assets/demo.gif from scripts/demo/demo.tape, in containers. Needs docker, git and network (once).
#   scripts/demo/record.sh            # redo the GIF for the committed tree (HEAD)
# The tape runs without network. What it scans is pinned below: change the pins to show newer projects.
set -eu
JQ_REF=5971d496f989aaa88538b61db498e9b4790fe1d2     # jqlang/jq
RIIR_REF=202710a8d35dbc57114b00b1c75517ca4de04f98   # ansuz/RIIR
here=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fetch() { # repo ref dir
  git init -q "$3" && git -C "$3" fetch -q --depth 1 "https://github.com/$1" "$2" && git -C "$3" checkout -q FETCH_HEAD
}
fetch jqlang/jq "$JQ_REF" "$work/jq"
fetch ansuz/RIIR "$RIIR_REF" "$work/RIIR"
rm -rf "$work/jq/.git" "$work/RIIR/.git"

git -C "$here" archive --format=tar HEAD | docker build -q -f scripts/demo/Dockerfile -t riir-demo - >/dev/null
mkdir -p "$work/out"
docker run --rm --network none \
  -v "$work/jq:/demo/jq:ro" -v "$work/RIIR:/demo/RIIR:ro" -v "$work/out:/out" \
  riir-demo /demo/demo.tape
cp "$work/out/demo.gif" "$here/assets/demo.gif"
echo "wrote assets/demo.gif; remove the image with: docker rmi riir-demo"
