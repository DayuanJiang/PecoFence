#!/bin/bash
# Runs tests/first-text-held.ps1 with its Administrator's helper beside the job: the helper (assets/held-admin.ps1)
# waits for the job's word, points GDI's font fallback data file at a copy, holds the copy's next open and points
# the file back. On a box of your own: the value is Windows' own (HKLM), and a run that is stopped half-way
# leaves it pointed at the copy until held-admin.ps1's end; by hand it goes back with
#   Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\LanguagePack\DataStore_V1.0' DataFilePath C:\Windows\Fonts\staticcache.dat
#   tests/first-text-held.sh --box NAME [--hold MS] [run.sh options ...]
set -uo pipefail
KIT=$(cd "$(dirname "$0")/.." && pwd)
CONF=${WINTEST_CONF:-$HOME/.config/pecofence-wintest}
BOX=; HOLD=2000
[ "${1:-}" = --box ] && { BOX=$2; shift 2; }
[ "${1:-}" = --hold ] && { HOLD=$2; shift 2; }
[ -n "$BOX" ] || { sed -n '2,7p' "$0"; exit 2; }
IP=$(awk -v b="$BOX" '$1 == b {print $3}' "$CONF/boxes")
[ -n "$IP" ] || { echo "no box $BOX"; exit 2; }
"$KIT/box.sh" up "$BOX" >/dev/null || exit 2
# The helper runs from C:\pf, outside the kit's folder, and is started by a command that does not name that
# folder: every job begins by ending the script hosts whose command line names a file of C:\pf\kit\assets
# (ctl.ps1 reset: leftovers of earlier jobs), and that ended the helper, and the ssh session around it, too.
scp -q -i "$CONF/pfwin" -o IdentitiesOnly=yes -o UserKnownHostsFile="$CONF/known_hosts" \
  "$KIT/assets/held-admin.ps1" "Administrator@$IP:C:/pf/held-admin.ps1" || exit 2
"$KIT/box.sh" ssh "$BOX" "powershell -NoProfile -ExecutionPolicy Bypass -File C:\\pf\\held-admin.ps1 -HoldMs $HOLD" &
"$KIT/run.sh" --box "$BOX" --var "HoldMs=$HOLD" "$@" "$KIT/tests/first-text-held.ps1"
code=$?
wait
exit $code
