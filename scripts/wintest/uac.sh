#!/bin/bash
# UAC on a test box, for tests/265-run-as-admin.ps1 (its parts E and C) and tests/284-uac-prompt.ps1.
#   uac.sh admin-on <box>    pf becomes an administrator whom UAC does not ask
#                            (ConsentPromptBehaviorAdmin 0) and is signed out, so that the
#                            session box.sh's RDP loop opens next has the new token
#   uac.sh approval-on <box> pf becomes an administrator whom UAC asks (Admin Approval Mode, the
#                            prompt with Yes and No: ConsentPromptBehaviorAdmin 5), signed in again
#   uac.sh admin-off <box>   back to what user data set up: pf a standard user, UAC asks an
#                            administrator (5); pf is signed out again
#   uac.sh answer <box> <key> [seconds]
#                            for that long (default 300 s) presses <key> (an xdotool key name:
#                            Escape) at every UAC prompt the steps announce with a file
#                            C:\pf\run\uac-wait-*.txt. The prompt is on the secure desktop, where
#                            no program in pf's session can press a key: the key goes in through
#                            the RDP client's X display. UAC_SHOTS=<dir> keeps a picture of each
#                            prompt. A file uac-now-*.txt gets the key at once (the steps wrote
#                            it with the prompt already up). For a file uac-end-*.txt consent.exe
#                            is ended as Administrator: a prompt that waits minimized in the
#                            taskbar gets no key, and pf may not end it.
set -uo pipefail
KIT=$(cd "$(dirname "$0")" && pwd)
CONF=${WINTEST_CONF:-$HOME/.config/pecofence-wintest}
box=${2:?box}
POLICY="'HKLM:\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Policies\\System'"
# pf's session ends (query user exits with 1 on Server 2025 even when it lists the session);
# the RDP loop signs pf in again.
SIGN_OUT='$q = @(query user) -match "^.pf\s"; if ("$q" -match "\s(\d+)\s+(Active|Disc)") { logoff $Matches[1] }'
state() {
  for _ in $(seq 1 30); do
    "$KIT/box.sh" ssh "$box" 'query user; exit 0' 2>/dev/null | grep -q 'rdp-tcp' && break
    sleep 3
  done
  "$KIT/box.sh" ssh "$box" "\$p = Get-ItemProperty $POLICY; \"ConsentPromptBehaviorAdmin \$(\$p.ConsentPromptBehaviorAdmin); administrators: \$((Get-LocalGroupMember Administrators | ForEach-Object Name) -join ', ')\"" | tr -d '\r'
}
case "${1:-}" in
  admin-on)
    "$KIT/box.sh" ssh "$box" "Add-LocalGroupMember -Group Administrators -Member pf -ErrorAction SilentlyContinue; Set-ItemProperty $POLICY ConsentPromptBehaviorAdmin 0; $SIGN_OUT" >/dev/null
    sleep 15; state ;;
  approval-on)
    "$KIT/box.sh" ssh "$box" "Add-LocalGroupMember -Group Administrators -Member pf -ErrorAction SilentlyContinue; Set-ItemProperty $POLICY ConsentPromptBehaviorAdmin 5; $SIGN_OUT" >/dev/null
    sleep 15; state ;;
  admin-off)
    "$KIT/box.sh" ssh "$box" "Remove-LocalGroupMember -Group Administrators -Member pf -ErrorAction SilentlyContinue; Set-ItemProperty $POLICY ConsentPromptBehaviorAdmin 5; $SIGN_OUT" >/dev/null
    sleep 15; state ;;
  answer)
    key=${3:?key}; end=$(( $(date +%s) + ${4:-300} )); seen=
    ip=$(awk -v b="$box" '$1 == b {print $3}' "$CONF/boxes")
    while [ "$(date +%s)" -lt "$end" ]; do
      now=$("$KIT/box.sh" ssh "$box" 'Get-ChildItem C:\pf\run\uac-wait-*.txt, C:\pf\run\uac-now-*.txt, C:\pf\run\uac-end-*.txt -Name -ErrorAction SilentlyContinue' 2>/dev/null | tr -d '\r' | tr '\n' ' ')
      # A file that is gone is forgotten: the next run's file of that name gets its key too.
      keep=; for f in $seen; do case " $now " in *" $f "*) keep="$keep $f" ;; esac; done; seen=$keep
      for f in $now; do
        case " $seen " in *" $f "*) continue ;; esac
        seen="$seen $f"
        case "$f" in
          uac-end-*)
            "$KIT/box.sh" ssh "$box" 'Stop-Process -Name consent -Force -ErrorAction SilentlyContinue' >/dev/null 2>&1
            echo "$f: consent.exe ended"; continue ;;
          uac-wait-*) sleep 4 ;;
        esac
        # The X display of the box's RDP client: the Xvfb beside it under box.sh's xvfb-run.
        pid=$(pgrep -f "^xfreerdp3 /v:$ip " | head -1)
        [ -n "$pid" ] || { echo "no RDP client for $box"; exit 1; }
        xv=$(ps -eo ppid=,args= | awk -v p="$(ps -o ppid= -p "$pid" | tr -d ' ')" '$1 == p && $2 == "Xvfb"' | head -1)
        DISPLAY=$(awk '{print $3}' <<< "$xv"); XAUTHORITY=$(sed -n 's/.* -auth \([^ ]*\).*/\1/p' <<< "$xv")
        export DISPLAY XAUTHORITY
        [ -n "${UAC_SHOTS:-}" ] && import -window root "$UAC_SHOTS/${f%.txt}.png"
        xdotool mousemove 800 450 key "$key" && echo "$f: $key"
      done
      sleep 2
    done ;;
  *) sed -n '2,14p' "$0"; exit 1 ;;
esac
