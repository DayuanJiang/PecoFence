#!/bin/bash
# The test of pixels-diff.sh: runs it on small folders made here (pixels.tsv and shots/*.png as a
# run of tests/legacy-pixels.ps1 leaves them) and compares what it prints and how it ends.
#   scripts/wintest/pixels-diff-test.sh        prints "pixels-diff: N checks passed" or the failures
# Needs ImageMagick (convert, compare), as pixels-diff.sh does for the pictures it looks into.
set -uo pipefail
KIT=$(cd "$(dirname "$0")" && pwd)
T=$(mktemp -d /tmp/pixels-diff-test.XXXXXX); trap 'rm -r "$T"' EXIT
failed=0; checks=0
# A grey picture of 60 x 30 with the pixels of the list (x,y ...) one or more levels lighter.
picture() { # <file> <levels> <x,y> ...
  local file=$1 v=$((129 + $2)) draw=""; shift 2
  for p in "$@"; do draw="$draw point $p"; done
  mkdir -p "$(dirname "$file")"
  if [ -n "$draw" ]; then convert -size 60x30 "xc:rgb(129,129,129)" -fill "rgb($v,$v,$v)" -draw "$draw" "PNG32:$file"
  else convert -size 60x30 "xc:rgb(129,129,129)" "PNG32:$file"; fi
}
# A run folder: <folder> <name> <hash> <levels> <points...>, one picture a call.
add() { local d=$1 name=$2 hash=$3; shift 3; printf '%s\t%s\tTrue\r\n' "$name" "$hash" >> "$d/pixels.tsv"; picture "$d/shots/$name.png" "$@"; }
# <what> <wanted exit code> <wanted text> <run> <references...>
check() {
  local what=$1 code=$2 want=$3 out got; shift 3
  out=$(bash "$KIT/pixels-diff.sh" "$@" 2>&1); got=$?
  checks=$((checks + 1))
  if [ "$got" -ne "$code" ] || ! grep -qF "$want" <<< "$out"; then
    failed=$((failed + 1)); echo "FAIL $what: exit $got (wanted $code), wanted the text '$want', got:"; sed 's/^/    /' <<< "$out"
  fi
}
ten="3,3 5,3 7,3 9,3 11,3 13,3 15,3 17,3 19,3 21,3"
thirty="$ten 3,9 5,9 7,9 9,9 11,9 13,9 15,9 17,9 19,9 21,9 3,15 5,15 7,15 9,15 11,15 13,15 15,15 17,15 19,15 21,15"
forty="$thirty 3,21 5,21 7,21 9,21 11,21 13,21 15,21 17,21 19,21 21,21"
fortyfour="$forty 3,27 5,27 7,27 9,27"
fitview=glass-dark-100-pomodoro-en-1   # its view has a row with size "fit"
plain=glass-dark-100-todo-en-1
mkdir -p "$T/ref" "$T/ref2"
add "$T/ref" $fitview aaaa 0; add "$T/ref" $plain bbbb 0
add "$T/ref2" $fitview aaab 1 3,3; add "$T/ref2" $plain bbbb 0

mkdir "$T/same"; add "$T/same" $fitview aaaa 0; add "$T/same" $plain bbbb 0
check 'equal hashes' 0 'equal: 2 of 2' "$T/same" "$T/ref"

mkdir "$T/near"; add "$T/near" $fitview cccc 1 $ten; add "$T/near" $plain bbbb 0
check 'a fit view one level apart in ten pixels' 0 "WITHIN ONE LEVEL $fitview: 10 pixels apart" "$T/near" "$T/ref"
check 'a fit view one level apart in ten pixels: the count' 0 'equal: 1 of 2; within one level (a text sized to the fence): 1' "$T/near" "$T/ref"
check 'the nearer of two references is enough' 0 "WITHIN ONE LEVEL $fitview" "$T/near" "$T/ref2" "$T/ref"
checks=$((checks + 1))
out=$(PIXELS_NEAR=0 bash "$KIT/pixels-diff.sh" "$T/near" "$T/ref" 2>&1); got=$?
if [ "$got" -ne 1 ] || ! grep -qF "DIFFERENT $fitview" <<< "$out"; then failed=$((failed + 1)); echo "FAIL PIXELS_NEAR=0: exit $got, got: $out"; fi

mkdir "$T/plain"; add "$T/plain" $fitview aaaa 0; add "$T/plain" $plain dddd 1 $ten
check 'a view without a fit row one level apart' 1 "DIFFERENT $plain: 10 pixels apart, by up to 1 levels, from $T/ref" "$T/plain" "$T/ref"

mkdir "$T/two"; add "$T/two" $fitview eeee 2 3,3; add "$T/two" $plain bbbb 0
check 'a fit view two levels apart in one pixel' 1 "DIFFERENT $fitview: 1 pixels apart, by up to 2 levels" "$T/two" "$T/ref"

mkdir "$T/thirty"; add "$T/thirty" $fitview ffff 1 $thirty; add "$T/thirty" $plain bbbb 0
check 'a fit view one level apart in thirty pixels' 0 "WITHIN ONE LEVEL $fitview: 30 pixels apart" "$T/thirty" "$T/ref"

mkdir "$T/many"; add "$T/many" $fitview ffff 1 $forty; add "$T/many" $plain bbbb 0
check 'a fit view one level apart in forty pixels' 1 "DIFFERENT $fitview: 40 pixels apart, by up to 1 levels" "$T/many" "$T/ref"
check 'the nearest reference is named' 1 "DIFFERENT $fitview: 39 pixels apart, by up to 1 levels, from $T/ref2" "$T/many" "$T/ref" "$T/ref2"

mkdir "$T/nopng"; add "$T/nopng" $fitview cccc 1 $ten; add "$T/nopng" $plain bbbb 0; rm "$T/nopng/shots/$fitview.png"
check 'a fit view whose picture file is gone' 1 "DIFFERENT $fitview" "$T/nopng" "$T/ref"

mkdir "$T/lacks"; add "$T/lacks" $plain bbbb 0
check 'a run without one of the pictures' 1 "MISSING $fitview" "$T/lacks" "$T/ref"

mkdir "$T/new"; add "$T/new" $fitview aaaa 0; add "$T/new" $plain bbbb 0; add "$T/new" glass-dark-100-clock-en-9 9999 0
check 'a picture no reference has' 1 'DIFFERENT glass-dark-100-clock-en-9 (no reference has it)' "$T/new" "$T/ref"

# The Fluent light plate's line: every picture of the run 42 to 46 pixels apart by up to 2 levels.
lfit=fluent-light-100-pomodoro-en-1; lplain=fluent-light-100-todo-en-1
mkdir -p "$T/lref"; add "$T/lref" $lfit aaaa 0; add "$T/lref" $lplain bbbb 0
mkdir "$T/plate"; add "$T/plate" $lfit 1111 2 $fortyfour; add "$T/plate" $lplain 2222 2 $fortyfour
check "the plate's line in every picture" 3 "every different picture is the Fluent light plate's line (2): run the look once more" "$T/plate" "$T/lref"
mkdir "$T/plate2"; add "$T/plate2" $lfit 1111 2 $fortyfour; add "$T/plate2" $lplain 3333 1 $ten
check "the plate's line beside another difference" 1 "DIFFERENT $lplain: 10 pixels apart, by up to 1 levels" "$T/plate2" "$T/lref"
mkdir -p "$T/dref"; add "$T/dref" $plain bbbb 0
mkdir "$T/plate3"; add "$T/plate3" $plain 4444 2 $fortyfour
check 'the same pixels in another look' 1 "DIFFERENT $plain: 44 pixels apart, by up to 2 levels" "$T/plate3" "$T/dref"

[ "$failed" -eq 0 ] && echo "pixels-diff: $checks checks passed" || echo "pixels-diff: $failed of $checks checks failed"
[ "$failed" -eq 0 ]
