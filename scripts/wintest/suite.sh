#!/bin/bash
# Runs the desktop suite (suite.txt) on several EC2 boxes at once and prints one table.
#   suite.sh [--boxes ec2-2,ec2-3,ec2-4 | --fleet N] [--vm PF-Win11-2] [--in-vm] [--bin DIR]
#            [--debug-bin DIR] [--installers DIR] [--signed] [--only REGEX] [--out DIR]
# --fleet N            launches N boxes from the image for this run and terminates them at the
#                      end (box.sh image, box.sh fleet). A line that fails there runs once more
#                      on its box at once, as name~2: the boxes are gone afterwards, and on a
#                      new box the first start of a program is slow. For the same reason the
#                      guard's limit for PecoFence's own start is 2 s there (GuardStartMs).
# --bin / --debug-bin  the release and debug builds (default target/wintest-bin and
#                      target/wintest-bin-debug: build.sh, build.sh --debug); give an older
#                      release's folder to see which checks fail there.
# --installers DIR     the folder of installers.sh; without it the lines that need it are skipped.
# --signed             also the `signed` lines: they install the setup edition, which turns
#                      autostart on; Defender flags that on unsigned builds, so they wait for
#                      signed ones.
# --vm NAME            runs the `vm` lines in that Hyper-V guest; with --in-vm every ec2 line too.
# --only REGEX         only the lines whose name matches.
# Each box takes the longest job still waiting when it gets free: longest by the seconds the
# line took in the last whole run (suite-seconds.txt), else by suite.txt's minutes. After a
# whole run: cut -f1,3 <out>/times | sort > scripts/wintest/suite-seconds.txt. Run this as the background
# command itself: it returns when every job has ended. Exit code: 0 all passed, 1 a check failed
# or a job could not run.
set -uo pipefail
KIT=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$KIT/../.." && pwd)
BOXES=ec2-2,ec2-3,ec2-4; FLEET=; VM=; INVM=0; ONLY=.; INST=; SIGNED=0
BIN=$REPO/target/wintest-bin; DBIN=$REPO/target/wintest-bin-debug
OUT=${CLAUDE_JOB_DIR:-/tmp}/tmp/suite-$(date +%m%d-%H%M%S)
while [ $# -gt 0 ]; do
  case "$1" in
    --boxes) BOXES=$2; shift 2 ;;
    --fleet) FLEET=$2; shift 2 ;;
    --vm) VM=$2; shift 2 ;;
    --in-vm) INVM=1; shift ;;
    --bin) BIN=$2; shift 2 ;;
    --debug-bin) DBIN=$2; shift 2 ;;
    --installers) INST=$2; shift 2 ;;
    --signed) SIGNED=1; shift ;;
    --only) ONLY=$2; shift 2 ;;
    --out) OUT=$2; shift 2 ;;
    *) sed -n '2,22p' "$0"; exit 2 ;;
  esac
done
# Another name would go to run-hyperv.sh as a guest's, that is to the maintainer's own PC.
for b in ${BOXES//,/ }; do
  [[ "$b" == ec2-* ]] || { echo "--boxes takes names that begin with ec2-, not '$b' (a Hyper-V guest: --vm)" >&2; exit 2; }
done
mkdir -p "$OUT"
T0=$(date +%s)

# The jobs: ec2, resize and uac lines go to the box queue, vm lines (and with --in-vm the ec2 ones)
# to the guest queue, unit to the first box; longest first.
: > "$OUT/queue-ec2"; : > "$OUT/queue-vm"; : > "$OUT/skipped"
grep -v -E '^\s*(#|$)' "$KIT/suite.txt" |
  awk -v f="$KIT/suite-seconds.txt" 'BEGIN { while ((getline l < f) > 0) { split(l, a, "\t"); s[a[1]] = a[2] } }
    { print (($1 in s) ? s[$1] : $2 * 60), $0 }' |
  sort -k1,1nr | cut -d' ' -f2- | while read -r name min where build file opts; do
  [[ "$name" =~ $ONLY ]] || continue
  if [ "$where" = manual ]; then echo "$name	manual: see the header of tests/$file" >> "$OUT/skipped"; continue; fi
  if [ "$where" = signed ]; then
    if [ "$SIGNED" = 0 ]; then echo "$name	installs the setup edition (autostart on): only for signed builds, --signed" >> "$OUT/skipped"; continue; fi
    where=ec2
  fi
  if [[ "$opts" == *@installers* && -z "$INST" ]]; then echo "$name	needs --installers (installers.sh)" >> "$OUT/skipped"; continue; fi
  SHELLEXT=$REPO/target/wintest-shellext
  if [[ "$opts" == *@shellext* && ! -f "$SHELLEXT/pf_shellext_fault.dll" ]]; then echo "$name	needs the test shell extension (build.sh)" >> "$OUT/skipped"; continue; fi
  opts=${opts//@shellext/$SHELLEXT}
  # Steps that compare with the last release take it from the same folder: fetched once.
  steps=$file; [[ "$opts" =~ --steps\ ([^\ ]+) ]] && steps=${BASH_REMATCH[1]}
  if grep -q 'PfExtra\\last-release' "$KIT/tests/$steps" && [ ! -f "$SHELLEXT/last-release/pecofence.exe" ]; then
    "$KIT/last-release.sh" > "$OUT/last-release.log" 2>&1 || { echo "$name	needs the last release (last-release.sh failed: last-release.log)" >> "$OUT/skipped"; continue; }
  fi
  # A line's --extra folder is written from the repository's root: the same folder wherever
  # this script is called from.
  if [[ "$opts" =~ (^|\ )--extra\ ([^/@\ ][^\ ]*) ]]; then opts=${opts/--extra ${BASH_REMATCH[2]}/--extra $REPO/${BASH_REMATCH[2]}}; fi
  line="$name	$where	$build	$file	${opts//@installers/$INST}"
  if [ "$where" = vm ] || { [ "$where" = ec2 ] && [ "$INVM" = 1 ]; }; then
    if [ -z "$VM" ]; then echo "$name	needs a guest (--vm)" >> "$OUT/skipped"; else echo "$line" >> "$OUT/queue-vm"; fi
  else
    echo "$line" >> "$OUT/queue-ec2"
  fi
done

# Takes the first line off a queue, or prints nothing when it is empty.
pop() { flock "$1.lock" bash -c 'head -n 1 "$1"; sed -i 1d "$1"' _ "$1"; }

run_one() {  # target name where build file opts
  local target=$1 name=$2 where=$3 build=$4 file=$5 opts=$6 bin=$BIN t=$(date +%s)
  [ "$build" = debug ] && bin=$DBIN
  # A fleet box's disk fills from the image as it is read: PecoFence's first start took 1.46 s
  # there once (0.2 to 0.45 s otherwise), over the guard's 1 s for a start.
  local fleet=${FLEET:+--var GuardStartMs=2000}
  {
    case "$where" in
      unit) "$KIT/unit.sh" --box "$target" --out "$OUT/$name" ;;
      resize) "$KIT/tests/free-placement.sh" --box "$target" $opts $fleet --bin "$bin" --out "$OUT/$name" ;;
      uac)
        # The steps' UAC prompts are ended from here: no program in pf's session can do it.
        "$KIT/uac.sh" answer "$target" Escape 1200 > "$OUT/$name.uac.txt" 2>&1 &
        local answer=$!
        "$KIT/run.sh" --box "$target" --bin "$bin" --out "$OUT/$name" $fleet $opts "$KIT/tests/$file"
        kill "$answer" 2>/dev/null ;;
      vm|ec2)
        if [[ "$target" == ec2-* ]]; then
          "$KIT/run.sh" --box "$target" --bin "$bin" --out "$OUT/$name" $fleet $opts "$KIT/tests/$file"
        else
          "$KIT/hyperv/run-hyperv.sh" --vm "$target" --bin "$bin" --out "$OUT/$name" $opts "$KIT/tests/$file"
        fi ;;
    esac
  } > "$OUT/$name.txt" 2>&1
  echo "$name	$target	$(( $(date +%s) - t ))" >> "$OUT/times"
}

worker() {  # target queue
  local line
  while line=$(pop "$2") && [ -n "$line" ]; do
    IFS=$'\t' read -r name where build file opts <<< "$line"
    run_one "$1" "$name" "$where" "$build" "$file" "$opts"
    # A box that does not come up would fail every job it takes: its job goes back to the
    # queue and the other boxes share what is left.
    if grep -q "^box $1 did not come up" "$OUT/$name.txt"; then
      flock "$2.lock" bash -c 'printf "%s\n" "$2" | cat - "$1" > "$1.new" && mv "$1.new" "$1"' _ "$2" "$line"
      sed -i "/^$name\t$1\t/d" "$OUT/times"
      echo "box $1 did not come up: it takes no more jobs"
      return
    fi
    if [ -n "$FLEET" ] && { ! grep -q -E '^== total: [0-9]+ passed, 0 failed' "$OUT/$name.txt" || grep -q ', TIMEOUT' "$OUT/$name.txt"; }; then
      run_one "$1" "$name~2" "$where" "$build" "$file" "$opts"
    fi
  done
}

if [ -n "$FLEET" ] && [ -s "$OUT/queue-ec2" ]; then
  BOXES=$("$KIT/box.sh" fleet "$FLEET") || { echo "no fleet box got ready"; exit 2; }
  # shellcheck disable=SC2064
  trap "'$KIT/box.sh' drop ${BOXES//,/ } > /dev/null" EXIT
  trap 'exit 130' INT TERM
  echo "fleet: $BOXES ready after $(( $(date +%s) - T0 )) s"
fi
IFS=, read -r -a boxes <<< "$BOXES"
echo "suite: $(wc -l < "$OUT/queue-ec2") jobs on ${#boxes[@]} boxes, $(wc -l < "$OUT/queue-vm") in ${VM:-no guest}, $(wc -l < "$OUT/skipped") skipped; results in $OUT"
for b in "${boxes[@]}"; do worker "$b" "$OUT/queue-ec2" & sleep 0.3; done
[ -n "$VM" ] && worker "$VM" "$OUT/queue-vm" &
wait
[ -s "$OUT/queue-ec2" ] && echo "$(wc -l < "$OUT/queue-ec2") jobs did not run: no box was left for them"

# One table: passed and failed per job, the failures, the skipped lines.
fails=0
printf '\n%-20s %-11s %6s %6s %6s\n' job where passed failed sec
while IFS=$'\t' read -r name target sec; do
  tot=$(grep -E '^== total: ' "$OUT/$name.txt" | tail -n 1)
  p=$(sed -E 's/.*total: ([0-9]+) passed.*/\1/' <<< "$tot"); f=$(sed -E 's/.*passed, ([0-9]+) failed.*/\1/' <<< "$tot")
  if [ -z "$tot" ]; then p=-; f='did not run'; fails=$((fails + 1)); elif [ "$f" != 0 ]; then fails=$((fails + 1)); fi
  printf '%-20s %-11s %6s %6s %6s\n' "$name" "$target" "$p" "$f" "$sec"
done < <(sort "$OUT/times")
echo
for t in $(sort "$OUT/times" | cut -f1); do
  if grep -q -E '^\s+FAIL ' "$OUT/$t.txt" || ! grep -q '^== total: ' "$OUT/$t.txt"; then
    echo "-- $t"; grep -E '^\s+FAIL |^steps not started|^PARSE|^no |screenshots of the failures' "$OUT/$t.txt" | head -n 12
  fi
done
[ -s "$OUT/skipped" ] && { echo; echo "skipped:"; sed 's/^/   /' "$OUT/skipped"; }
echo
echo "suite: $(wc -l < "$OUT/times") jobs, $fails with failures, $(( ($(date +%s) - T0) / 60 )) min; results in $OUT"
[ "$fails" = 0 ] && [ ! -s "$OUT/queue-ec2" ]
