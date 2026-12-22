#!/bin/bash
# The last release's portable build, for steps that compare a build with it (tests/menu-rows.ps1):
# downloaded from GitHub and unpacked into target/wintest-shellext/last-release, the folder that
# run.sh --extra @shellext copies to the box.
#   last-release.sh [tag]      default: the newest release
set -euo pipefail
REPO=$(cd "$(dirname "$0")/../.." && pwd)
TAG=${1:-$(gh release view -R DayuanJiang/PecoFence --json tagName --jq .tagName)}
OUT=$REPO/target/wintest-shellext/last-release
TMP=$(mktemp -d)
trap 'rm -r "$TMP"' EXIT
gh release download "$TAG" -R DayuanJiang/PecoFence -p '*-x64-portable.zip' -D "$TMP"
mkdir -p "$OUT.new"
unzip -q -o "$TMP"/*-x64-portable.zip -d "$OUT.new"
[ -f "$OUT.new/pecofence.exe" ] || { echo "no pecofence.exe in the zip of $TAG"; exit 2; }
[ -d "$OUT" ] && rm -r "$OUT"
mv "$OUT.new" "$OUT"
echo "$TAG" > "$OUT/release.txt"
echo "last release $TAG in $OUT"
