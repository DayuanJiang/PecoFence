#!/bin/bash
# The box for tests/real-programs.ps1 and tests/real-programs-ops.ps1: twelve real programs with
# menu extensions, property pages, copy hooks, drag-and-drop handlers and icon overlays
# (assets/real-programs/installers.txt) onto a box and off again. Take a box of your own for it
# (box.sh fleet 1, dropped afterwards): never a shared one.
#   tests/real-programs.sh <box> install [--only 7zip,winrar]
#       Administrator's part over ssh (assets/real-programs/setup.ps1: downloads, unattended
#       installs, WinRAR's classic keys, pf's read access to Baidu's extension; 5 minutes), then
#       pf's part as a job (tests/real-programs-prepare.ps1: Explorer's shell, which Baidu's
#       installer ends, and the programs started once as a user's first run registers them).
#   tests/real-programs.sh <box> remove
#       every program uninstalled, and what is left said (a box that is kept needs its archive
#       types put back: the memory note on real programs says how; a fleet box is dropped).
set -uo pipefail
KIT=$(cd "$(dirname "$0")/.." && pwd)
CONF=${WINTEST_CONF:-$HOME/.config/pecofence-wintest}
BOX=${1:?box}; DO=${2:?install or remove}; shift 2
ONLY=; [ "${1:-}" = --only ] && ONLY=$2
IP=$(awk -v b="$BOX" '$1 == b {print $3}' "$CONF/boxes")
[ -n "$IP" ] || { echo "no box $BOX"; exit 2; }
"$KIT/box.sh" up "$BOX" >/dev/null || { echo "box $BOX did not come up"; exit 2; }
"$KIT/box.sh" ssh "$BOX" 'New-Item -ItemType Directory -Force C:\pf\real-programs | Out-Null'
SSHO=(-q -i "$CONF/pfwin" -o IdentitiesOnly=yes -o UserKnownHostsFile="$CONF/known_hosts")
scp "${SSHO[@]}" "$KIT/assets/real-programs/setup.ps1" "$KIT/assets/real-programs/installers.txt" "Administrator@$IP:C:/pf/real-programs/" || exit 2
# The lines come when the script has ended (about five minutes for an install).
setup() { "$KIT/box.sh" ssh "$BOX" "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\pf\\real-programs\\setup.ps1 -Do $DO ${1:+-Only $1}; exit 0" 2>&1 | tr -d '\r'; }
OUT=$(setup "$ONLY"); echo "$OUT"
[ "$DO" = install ] || exit 0
# A download that came empty on the box (Baidu Netdisk's address answers some boxes so): the
# installer is fetched here and copied over, then that program alone is installed.
for key in $(grep -o 'run again with -Only [a-z0-9]*' <<< "$OUT" | awk '{print $NF}'); do
  row=$(awk -F'\t' -v k="$key" '$1 == k' "$KIT/assets/real-programs/installers.txt")
  file=$(cut -f4 <<< "$row"); url=$(cut -f5 <<< "$row"); tmp=$(mktemp -d)
  { curl -L -s -f -o "$tmp/$file" --max-time 900 "$url" &&
    scp "${SSHO[@]}" "$tmp/$file" "Administrator@$IP:C:/pf/real-programs/dl/$file" && setup "$key"; } ||
    echo "$key: not fetched here either; copy its installer to C:\\pf\\real-programs\\dl\\$file and run: real-programs.sh $BOX install --only $key"
  rm -f "$tmp/$file"; rmdir "$tmp"
done
"$KIT/run.sh" --box "$BOX" --var ModGuard=0 "$KIT/tests/real-programs-prepare.ps1"
