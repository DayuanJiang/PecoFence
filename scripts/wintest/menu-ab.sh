#!/bin/bash
# An A/B of the wait for an icon menu and of the memory at rest: two builds in turns on one
# box (tests/251-menu-wait.ps1 part B, 8 minutes a run), then the medians side by side.
#   menu-ab.sh <build A dir> <build B dir> [box] [rounds]     default: any free box, 3 rounds
# A build dir is what run.sh --bin takes; WINTEST_AB_OUT says where the runs go.
set -uo pipefail
KIT=$(cd "$(dirname "$0")" && pwd)
A=${1:?build A dir}; B=${2:?build B dir}; BOX=${3:-any}; ROUNDS=${4:-3}
OUT=${WINTEST_AB_OUT:-$(mktemp -d "${TMPDIR:-/tmp}/menu-ab.XXXX")}
for r in $(seq "$ROUNDS"); do
  for b in a b; do
    dir=$A; [ "$b" = b ] && dir=$B
    "$KIT/run.sh" --box "$BOX" --bin "$dir" --out "$OUT/$b$r" --timeout 1200 --var Part=B "$KIT/tests/251-menu-wait.ps1" | tail -2
  done
done
python3 -I - "$OUT" <<'EOF'
import glob, statistics, sys
rows = {}
for b in 'ab':
    for f in sorted(glob.glob(f'{sys.argv[1]}/{b}*/251-menu-wait/shots/ab.txt')):
        for line in open(f, encoding='utf-8-sig'):
            key, _, value = line.strip().partition('=')
            if value:
                rows.setdefault(key, {'a': [], 'b': []})[b].append(float(value))
print(f"{'':32s}{'A median':>10s}{'B median':>10s}{'B - A':>9s}   every run of A | of B")
for key, v in rows.items():
    if v['a'] and v['b']:
        a, b = statistics.median(v['a']), statistics.median(v['b'])
        print(f"{key:32s}{a:10.1f}{b:10.1f}{b - a:+9.1f}   {v['a']} | {v['b']}")
EOF
echo "runs: $OUT"
