#!/bin/bash
# Compares the pictures of a run of tests/legacy-pixels.ps1 (or of any steps that write
# pixels.tsv: name, SHA-256 of the pixels, stood still) with reference runs of the program
# before a change: a picture is equal when one of the reference runs has the same pixels under
# its name.
#
# A view with a row whose text is sized to the fence (size "fit": the clocks, the pomodoro) has
# more than one picture on a test box, in every build. Direct2D draws so large a text from its
# outlines, and without a graphics card a few pixels at the text's edges come out one level of
# 255 apart depending on where DirectComposition put the fence's surface in its atlas texture
# (one of two places, the other one at the next drawing) and on the size of that texture (five
# sizes seen, chosen when the fence starts). Measured 2026-12-16 at 100 %: 1,008 pictures of
# seven views, one picture for each place and size, at most 15 pixels apart; the same in a
# unit test without the program. So a picture of such a view that no reference has is compared
# pixel by pixel with the references' pictures (shots/<name>.png, ImageMagick's compare): one
# that is one level apart in at most PIXELS_NEAR pixels (32; the most measured is 19 on the
# screen and 23 in the unit test) from one of them is "within one level", is listed, and does
# not fail the run. PIXELS_NEAR=0 switches that off. Other views
# and larger differences are different as before; a different picture's line says how many
# pixels and levels it is apart from the nearest reference's picture.
#
# One more picture of the same kind is not allowed for, since it is rare and touches every
# view; the look is run once more then: in Fluent light the fence's plate has a faint sheen, a gradient from its top left to
# its bottom right, and where the plate's own surface lies at its other place in the atlas
# (3 of 96 starts) one line of that gradient comes out a level apart: every picture of the
# run is then 42 to 46 pixels apart, by up to 2 levels, on the line 3x + 4y = 690 from the
# window's corner (in the picture: from 180,0 down to 0,135). When every different picture of
# a run is that line (a Fluent light picture 42 to 46 pixels apart by up to 2 levels), the
# last line says so and the exit code is 3: run the look once more.
#
# Prints the names that differ, that no reference has or that the run lacks, and "equal: N of
# N". Exit code 0 when every picture is equal or within one level and the run has every
# picture of the references; 3 for the plate's line alone; else 1.
#   pixels-diff.sh <run>/legacy-pixels <reference run>/legacy-pixels [<another reference> ...]
# Its own test: scripts/wintest/pixels-diff-test.sh
set -uo pipefail
[ $# -ge 2 ] || { sed -n '2,35p' "$0"; exit 2; }
KIT=$(cd "$(dirname "$0")" && pwd)
dir=$1; run=$1/pixels.tsv; shift
[ -f "$run" ] || { echo "no $run"; exit 2; }
clean() { sed 's/^\xEF\xBB\xBF//' "$1" | tr -d '\r' | awk -F'\t' 'NF >= 2 {print $1 "\t" $2}'; }
refs=$(for r in "$@"; do [ -f "$r/pixels.tsv" ] || { echo "no $r/pixels.tsv" >&2; exit 2; }; clean "$r/pixels.tsv"; done | sort -u) || exit 2
# The views with a fit row, by their recorded view; a picture's name is <look>-<scale>-<view>.
fit=$(grep -lE '"size": *"fit"' "$KIT"/assets/legacy-views/views/*.json 2>/dev/null | sed 's|.*/||; s|\.json$||')
near_max=${PIXELS_NEAR:-32}
# How far the run's picture is from the nearest reference's: "<pixels> <levels> <reference>",
# nothing when no picture can be compared.
apart() {
  local name=$1 a b n peak best=""
  a=$dir/shots/$name.png; [ -f "$a" ] || return 1
  command -v compare > /dev/null || { echo "compare (ImageMagick) is not installed: $name is not compared pixel by pixel" >&2; return 1; }
  for r in "${refdirs[@]}"; do
    b=$r/shots/$name.png; [ -f "$b" ] || continue
    # The count of pixels that differ, then the largest difference of a channel as a part of 1.
    n=$(compare -metric AE "$a" "$b" null: 2>&1) || true
    [[ "$n" =~ ^[0-9]+$ ]] || continue
    [ -z "$best" ] || [ "$n" -lt "${best%% *}" ] || continue
    peak=$(compare -metric PAE "$a" "$b" null: 2>&1 | sed -E 's/.*\(([0-9.e-]+)\).*/\1/') || true
    best="$n $(awk -v p="$peak" 'BEGIN { printf "%d", p * 255 + 0.5 }') $r"
  done
  [ -n "$best" ] && echo "$best"
}
# A view with a fit row, by the picture's name.
fit_view() { [ "$near_max" -gt 0 ] && grep -qxF "$(sed -E 's/^[a-z]+-[a-z]+-[0-9]+-//' <<< "$1")" <<< "$fit"; }
refdirs=("$@")
n=0; bad=0; close=0; plate=0
while IFS=$'\t' read -r name hash; do
  n=$((n + 1))
  if ! grep -qxF "$name"$'\t'"$hash" <<< "$refs"; then
    if ! grep -q "^$name"$'\t' <<< "$refs"; then
      bad=$((bad + 1)); echo "DIFFERENT $name (no reference has it)"
    elif how=$(apart "$name"); then
      read -r pixels levels ref <<< "$how"
      if fit_view "$name" && [ "$pixels" -le "$near_max" ] && [ "$levels" -le 1 ]; then
        close=$((close + 1)); echo "WITHIN ONE LEVEL $name: $pixels pixels apart from $ref"
      else
        bad=$((bad + 1)); echo "DIFFERENT $name: $pixels pixels apart, by up to $levels levels, from $ref"
        # The Fluent light plate's line (the header).
        if [[ "$name" == fluent-light-* ]] && [ "$pixels" -ge 42 ] && [ "$pixels" -le 46 ] && [ "$levels" -le 2 ]; then plate=$((plate + 1)); fi
      fi
    else
      bad=$((bad + 1)); echo "DIFFERENT $name"
    fi
  fi
done < <(clean "$run" | sort)
# A picture every reference has and the run has not: a view that was not drawn.
have=$(clean "$run" | cut -f1 | sort -u)
while read -r name; do
  [ -n "$name" ] || continue
  if ! grep -qxF "$name" <<< "$have"; then bad=$((bad + 1)); n=$((n + 1)); echo "MISSING $name (the run has no such picture)"; fi
done < <(cut -f1 <<< "$refs" | sort -u)
if [ "$close" -gt 0 ]; then
  echo "equal: $((n - bad - close)) of $n; within one level (a text sized to the fence): $close"
else
  echo "equal: $((n - bad)) of $n"
fi
if [ "$bad" -gt 0 ] && [ "$plate" -eq "$bad" ]; then
  echo "every different picture is the Fluent light plate's line ($plate): run the look once more"
  exit 3
fi
[ "$bad" -eq 0 ]
