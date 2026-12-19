#!/bin/sh
# Differential parity run: C header vs Rust library, all four macro variants.
# usage: parity/run.sh [fuzz-runs]   (needs cc, cargo and `cargo riir`)
set -eu
cd "$(dirname "$0")/.."
N=${1:-5000}
make -s rust_libs >/dev/null 2>&1
rc=0
for v in default:"" strict:"-DJSMN_STRICT=1" links:"-DJSMN_PARENT_LINKS=1" strict_links:"-DJSMN_STRICT=1 -DJSMN_PARENT_LINKS=1"; do
  name=${v%%:*}; flags=${v#*:}
  mkdir -p parity/bin
  cc -O1 $flags parity/dump.c -o parity/bin/c_$name
  cc -O1 -DJSMN_HEADER $flags parity/dump.c rust/libjsmn_$name.a -lpthread -ldl -lm -o parity/bin/rs_$name
  echo "== $name"
  cargo riir diff --old "parity/bin/c_$name {}" --new "parity/bin/rs_$name {}" \
    --inputs parity/corpus --runs 1 --fuzz "$N" --seed 1 || rc=1
done
exit $rc
