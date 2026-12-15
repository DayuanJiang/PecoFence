#!/bin/bash
# Compares the pictures of a run of tests/legacy-pixels.ps1 (or of any steps that write
# pixels.tsv: name, SHA-256 of the pixels, stood still) with reference runs of the program
# before a change: a picture is equal when one of the reference runs has the same pixels under
# its name (a few views have two states between runs of one build: a fit row in Liquid Glass).
# Prints the names that differ or that no reference has, and "equal: N of N". Exit code 0 when
# every picture is equal.
#   pixels-diff.sh <run>/legacy-pixels <reference run>/legacy-pixels [<another reference> ...]
set -uo pipefail
[ $# -ge 2 ] || { sed -n '2,8p' "$0"; exit 2; }
run=$1/pixels.tsv; shift
[ -f "$run" ] || { echo "no $run"; exit 2; }
clean() { sed 's/^\xEF\xBB\xBF//' "$1" | tr -d '\r' | awk -F'\t' 'NF >= 2 {print $1 "\t" $2}'; }
refs=$(for r in "$@"; do [ -f "$r/pixels.tsv" ] || { echo "no $r/pixels.tsv" >&2; exit 2; }; clean "$r/pixels.tsv"; done | sort -u) || exit 2
n=0; bad=0
while IFS=$'\t' read -r name hash; do
  n=$((n + 1))
  if ! grep -qxF "$name"$'\t'"$hash" <<< "$refs"; then
    bad=$((bad + 1))
    if grep -q "^$name"$'\t' <<< "$refs"; then echo "DIFFERENT $name"; else echo "DIFFERENT $name (no reference has it)"; fi
  fi
done < <(clean "$run" | sort)
echo "equal: $((n - bad)) of $n"
[ "$bad" -eq 0 ]
