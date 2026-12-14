#!/bin/bash
# Compares the pictures of two runs of tests/legacy-pixels.ps1 (or of any steps that write
# pixels.tsv: name, SHA-256 of the pixels, stood still): prints the names whose pixels differ or
# that only one run has, and "equal: N of N". Exit code 0 when every name is equal.
#   pixels-diff.sh <run folder A>/legacy-pixels <run folder B>/legacy-pixels
set -uo pipefail
[ $# -eq 2 ] || { sed -n '2,5p' "$0"; exit 2; }
a=$1/pixels.tsv; b=$2/pixels.tsv
for f in "$a" "$b"; do [ -f "$f" ] || { echo "no $f"; exit 2; }; done
clean() { sed 's/^\xEF\xBB\xBF//' "$1" | tr -d '\r' | awk -F'\t' 'NF >= 2 {print $1 "\t" $2}' | sort; }
diffs=$(join -t $'\t' -a 1 -a 2 -e missing -o 0,1.2,2.2 <(clean "$a") <(clean "$b") | awk -F'\t' '$2 != $3')
n=$(clean "$a" | wc -l); m=$(clean "$b" | wc -l)
if [ -n "$diffs" ]; then
  echo "$diffs" | awk -F'\t' '{print "DIFFERENT " $1 (($2 == "missing" || $3 == "missing") ? " (in one run only)" : "")}'
  echo "equal: $(( n - $(echo "$diffs" | wc -l) )) of $n (the other run has $m)"; exit 1
fi
echo "equal: $n of $n"
