#!/bin/bash
# EC2 Windows test boxes for scripts/wintest.
#   box.sh create <name>     launch a new box (ready about 20 minutes later)
#   box.sh up <name>         start it if stopped, wait for ssh, keep an RDP session open
#                            (WINTEST_SIZE, default 1600x900; WINTEST_SCALE, a desktop scale %);
#                            the first time after the box started, Edge's updater and Windows'
#                            automatic update and Defender's block at first sight are switched off
#                            (WINTEST_UPDATES=on leaves them on)
#                            and Windows Defender takes its security intelligence update before
#                            that (boot.ps1: 34 to 87 s at the first start of a box, 1 s later)
#   box.sh webview <name>    the WebView2 runtime on the box (its image's) and how old it is
#   box.sh down <name>       end the RDP session and stop the instance
#   box.sh status            state of every box
#   box.sh ssh <name> [cmd]  PowerShell on the box as Administrator
#   box.sh ime-reset <name>  end pf's hung input method (Chinese input waits 10 s per key)
#   box.sh image <name>      stop a ready box and make an image of it (WINTEST_IMAGE in config.sh)
#   box.sh patch <name>      install Windows' updates on a box (the boxes have Windows Update off)
#   box.sh fleet <n>         launch n boxes from the image for one run (ready about 5 minutes
#                            later), print their names; suite.sh --fleet <n> does it by itself
#   box.sh drop <name> ...   terminate boxes and take them off the list
# Private settings (key, pf's password, network ids, the list of boxes) live outside the repo in
# ~/.config/pecofence-wintest: see README.md.
set -uo pipefail
CONF=${WINTEST_CONF:-$HOME/.config/pecofence-wintest}
# shellcheck source=/dev/null
source "$CONF/config.sh"
export AWS_REGION=${WINTEST_REGION:-ap-northeast-1}
STATE=${WINTEST_STATE:-/tmp/pecofence-wintest}
mkdir -p "$STATE"
# Microsoft's update day: last_update_day, updates_missed, box_updates_verdict.
# shellcheck source=update-day.sh
source "$(dirname "$0")/update-day.sh"

# The image a new box is made of (box.sh create). WINTEST_AMI in config.sh names it: Amazon's
# parameter for the newest image of a Windows, written as run-instances takes it
# (resolve:ssm:/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base), so that
# a box made today has the updates of Amazon's newest image; or an image id, for a fixed one.
base_ami() {
  local a=${WINTEST_AMI:?no WINTEST_AMI in $CONF/config.sh}
  case "$a" in
    resolve:ssm:*) aws ssm get-parameter --name "${a#resolve:ssm:}" --query 'Parameter.Value' --output text ;;
    *) echo "$a" ;;
  esac
}
# The day an image was made, as seconds since the epoch (0 when the image is gone).
image_made() {
  local d
  d=$(aws ec2 describe-images --image-ids "$1" --query 'Images[0].CreationDate' --output text 2>/dev/null)
  [ -n "$d" ] && [ "$d" != None ] && date -d "$d" +%s || echo 0
}
# Whether a box may work, by the updates its Windows has: prints ok, patch or refuse
# (box_updates_verdict) and, after a space, the day of its updates. The Patched tag that
# box.sh patch writes counts, else the day the box's image was made. An "ok" is kept for the
# update day it was found for, so that a job's start asks AWS once a month.
box_updates() {
  local name=$1 iid=$2 day patched has tagged launched image launch verdict
  day=$(last_update_day)
  [ "$(cat "$STATE/updates-$name" 2>/dev/null)" = "$iid $day" ] && { echo ok; return; }
  patched=$(aws ec2 describe-tags --filters "Name=resource-id,Values=$iid" Name=key,Values=Patched --query 'Tags[0].Value' --output text)
  read -r image launch < <(aws ec2 describe-instances --instance-ids "$iid" --query 'Reservations[0].Instances[0].[ImageId,LaunchTime]' --output text)
  if [ -n "$patched" ] && [ "$patched" != None ]; then has=$(date -d "$patched" +%s); tagged=yes
  else has=$(image_made "$image"); tagged=no; fi
  launched=$(date -d "$launch" +%s)
  verdict=$(box_updates_verdict "$has" "$tagged" "$launched")
  [ "$verdict" = ok ] && echo "$iid $day" > "$STATE/updates-$name"
  echo "$verdict $(date -u -d "@$has" +%F)"
}

box_line() { grep -E "^$1 " "$CONF/boxes" 2>/dev/null | head -1; }
box_id() { box_line "$1" | awk '{print $2}'; }
box_ip() { box_line "$1" | awk '{print $3}'; }
# Tags of what a launch makes: WINTEST_TAGS adds more, for example {Key=Project,Value=x}.
tags() { echo "ResourceType=$1,Tags=[{Key=Name,Value=pecofence-wintest-$2},{Key=Purpose,Value=PecoFence desktop tests}${WINTEST_TAGS:+,$WINTEST_TAGS}]"; }

ssh_box() {
  local name=$1; shift
  ssh -i "$CONF/pfwin" -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new \
    -o UserKnownHostsFile="$CONF/known_hosts" -o ConnectTimeout=10 -o ServerAliveInterval=30 \
    -o ControlMaster=auto -o ControlPath="$STATE/ssh-$name" -o ControlPersist=15m \
    "Administrator@$(box_ip "$name")" "$@"
}

rdp_loop() {
  # One RDP session for pf at the given size, reconnecting until the stop file appears. The
  # link draws into an X server of its own (Xvfb), and every way out of this loop ends that
  # server: the link dropping, "down", "drop", and TERM, INT or HUP to the loop itself. Until
  # 2026-12-07 the link ran under xvfb-run, a /bin/sh script that ends its Xvfb in an EXIT trap,
  # which a signal skips; "down" and "drop" ended the link with a pkill -f whose pattern also
  # matched the script's own command line, so every "down" left one Xvfb behind without a
  # parent (681 of them, 7.5 GB, when the dev box ran out of memory that day).
  local name=$1 ip xv= fr= disp
  ip=$(box_ip "$name")
  rm -f "$STATE/rdp-$name.stop"
  end_link() {
    [ -n "$fr" ] && kill "$fr" 2>/dev/null
    [ -n "$xv" ] && kill "$xv" 2>/dev/null
    fr=; xv=
  }
  trap 'end_link; exit 0' TERM INT HUP
  trap end_link EXIT
  while true; do
    : > "$STATE/rdp-$name.display"
    # Xvfb picks a free display and writes its number; PF_WINTEST_XVFB marks the server as
    # this kit's (sweep_xvfb).
    PF_WINTEST_XVFB=$name Xvfb -displayfd 3 -screen 0 "${WINTEST_SIZE:-1600x900}x24" -nolisten tcp \
      3> "$STATE/rdp-$name.display" >> "$STATE/rdp-$name.log" 2>&1 &
    xv=$!
    for _ in $(seq 1 50); do [ -s "$STATE/rdp-$name.display" ] && break; sleep 0.1; done
    disp=$(head -1 "$STATE/rdp-$name.display")
    if [ -n "$disp" ]; then
      DISPLAY=":$disp" xfreerdp3 "/v:$ip" /u:pf "/p:$WINTEST_PF_PASSWORD" \
        "/size:${WINTEST_SIZE:-1600x900}" ${WINTEST_SCALE:+/scale-desktop:$WINTEST_SCALE} ${WINTEST_RDP_ARGS:-} /cert:ignore /log-level:WARN +auto-reconnect >> "$STATE/rdp-$name.log" 2>&1 &
      fr=$!
      wait "$fr"
    fi
    end_link
    wait 2>/dev/null
    [ -f "$STATE/rdp-$name.stop" ] && exit 0
    sleep 5
  done
}

# Ends the X servers that dead RDP links left: an Xvfb without a parent, older than 5 minutes,
# that is this kit's (PF_WINTEST_XVFB in its environment: the loop was ended by KILL) or was
# started by xvfb-run, the kit's way until 2026-12-07 and still that of older checkouts, with
# an authority file that no running process uses any more.
sweep_xvfb() {
  local pid age auth used=
  while read -r pid age; do
    [ "${age:-0}" -ge 300 ] || continue
    if tr '\0' '\n' < "/proc/$pid/environ" 2>/dev/null | grep -q '^PF_WINTEST_XVFB='; then
      kill "$pid" 2>/dev/null; continue
    fi
    auth=$(tr '\0' ' ' < "/proc/$pid/cmdline" 2>/dev/null | grep -o '/tmp/xvfb-run\.[A-Za-z0-9]*/Xauthority')
    [ -n "$auth" ] || continue
    [ -n "$used" ] || used=$(cat /proc/[0-9]*/environ 2>/dev/null | tr '\0' '\n' | grep '^XAUTHORITY=' | sort -u; echo .)
    grep -qxF "XAUTHORITY=$auth" <<< "$used" && continue
    kill "$pid" 2>/dev/null && rm -r -- "${auth%/*}" 2>/dev/null
  done < <(ps -eo pid=,ppid=,etimes=,comm= | awk '$2 == 1 && $4 == "Xvfb" {print $1, $3}')
}

# Ends what dead RDP clients left of their file clipboard. Every xfreerdp3 mounts a FUSE folder of
# its own, /tmp/FreeRDP.<pid>.<address>, and takes it away when it ends; a client that was ended
# by KILL (the dev box out of memory) leaves it mounted, 100 and more of them on 2026-12-07. A
# folder whose pid is gone is unmounted and removed. Nothing here looks into such a folder or asks
# for its state: that hangs when a client is stuck in its own folder (the mounts are read from
# /proc/mounts, the names from a plain listing of /tmp).
sweep_fuse() {
  local dir pid
  while read -r dir; do
    pid=${dir#/tmp/FreeRDP.}; pid=${pid%%.*}
    [[ "$pid" =~ ^[0-9]+$ ]] || continue
    [ -e "/proc/$pid" ] && continue
    grep -q " $dir fuse " /proc/mounts && fusermount -u -z "$dir" 2>/dev/null
    rmdir "$dir" 2>/dev/null
  done < <(command ls -1U /tmp 2>/dev/null | grep -E '^FreeRDP\.[0-9]+\.[0-9a-fx]+$' | sed 's|^|/tmp/|')
}

case "${1:-}" in
  create)
    name=${2:?name}
    [ -n "$(box_id "$name")" ] && { echo "box $name exists"; exit 1; }
    # Amazon's newest image of the Windows that WINTEST_AMI names. When even that one was made
    # before Microsoft's last update day (and the day is more than 3 days ago), the box's first
    # box.sh up installs Windows' updates before any job runs on it.
    ami=$(base_ami) || exit 1
    made=$(image_made "$ami")
    echo "image $ami, $(aws ec2 describe-images --image-ids "$ami" --query 'Images[0].Name' --output text), made $(date -u -d "@$made" +%F)"
    [ "$(box_updates_verdict "$made" no "$(date +%s)")" = ok ] || echo "it lacks Microsoft's update day of $(date -u -d "@$(last_update_day)" +%F): box.sh up $name installs Windows' updates first (box.sh patch, about 40 minutes)"
    iid=$(aws ec2 run-instances --image-id "$ami" --instance-type "${WINTEST_TYPE:-m6i.xlarge}" \
      --subnet-id "$WINTEST_SUBNET" --security-group-ids "$WINTEST_SG" --user-data "file://$CONF/userdata.ps1" \
      --block-device-mappings 'DeviceName=/dev/sda1,Ebs={VolumeSize=60,VolumeType=gp3,DeleteOnTermination=true}' \
      --metadata-options HttpTokens=required \
      --tag-specifications "$(tags instance "$name")" "$(tags volume "$name")" \
      --query 'Instances[0].InstanceId' --output text) || exit 1
    aws ec2 wait instance-running --instance-ids "$iid"
    ip=$(aws ec2 describe-instances --instance-ids "$iid" --query 'Reservations[0].Instances[0].PrivateIpAddress' --output text)
    echo "$name $iid $ip" >> "$CONF/boxes"
    echo "created $name $iid $ip; user data needs about 20 minutes, then: box.sh up $name"
    ;;
  up)
    name=${2:?name}; iid=$(box_id "$name")
    [ -z "$iid" ] && { echo "no box $name in $CONF/boxes"; exit 1; }
    st=$(aws ec2 describe-instances --instance-ids "$iid" --query 'Reservations[0].Instances[0].State.Name' --output text)
    # A box takes no security update by itself: it has those of the day box.sh patch wrote
    # into its Patched tag, else those of its image (the kit's image of a fleet box, Amazon's
    # base image of a box.sh create). Asked at every up, so also at every job of a box that
    # stays up (run.sh begins with up): a box whose updates are over 35 days old, or older than
    # Microsoft's last update day once that day is more than 3 days ago, is refused until
    # box.sh patch ran; a new box whose image lacked the update day already at its launch is
    # patched here, before its first job. WINTEST_UPDATES=on (box.sh patch itself) and
    # WINTEST_OLD_IMAGE=1 (the box a new image is made of) pass.
    patch_first=
    if [ "${WINTEST_UPDATES:-off}" != on ] && [ -z "${WINTEST_OLD_IMAGE:-}" ]; then
      read -r verdict has < <(box_updates "$name" "$iid")
      case "$verdict" in
        refuse) echo "box $name: its Windows has the updates of $has, before Microsoft's update day of $(date -u -d "@$(last_update_day)" +%F) or over 35 days old. First: box.sh patch $name" >&2; exit 1 ;;
        patch) patch_first=$has ;;
      esac
    fi
    if [ "$st" = stopped ]; then aws ec2 start-instances --instance-ids "$iid" >/dev/null; fi
    [ "$st" != running ] && aws ec2 wait instance-running --instance-ids "$iid"
    for _ in $(seq 1 60); do
      ssh_box "$name" 'Test-Path C:\userdata.done' 2>/dev/null | grep -q True && break
      sleep 10
    done
    ssh_box "$name" 'Test-Path C:\userdata.done' 2>/dev/null | grep -q True || { echo "box $name: no ssh or user data not done"; exit 1; }
    if [ -n "$patch_first" ]; then
      echo "box $name: its image is of $patch_first, before Microsoft's update day of $(date -u -d "@$(last_update_day)" +%F): Windows' updates first (box.sh patch)" >&2
      "$0" patch "$name" >&2 || exit 1
    fi
    sweep_xvfb
    sweep_fuse
    # No second loop while the first one waits to connect again (its client was ended: two loops
    # then take pf's session from each other for good, and every screen grab fails).
    # WINTEST_NO_RDP=1: no RDP loop, pf stays on the console session, for a box whose monitors
    # have different scales (hyperv/vdd-two-monitors.ps1: an RDP session gives all one scale).
    if [ -z "${WINTEST_NO_RDP:-}" ] && ! pgrep -f "^xfreerdp3 /v:$(box_ip "$name") " >/dev/null && ! pgrep -f "box.sh _rdp $name\$" >/dev/null; then
      setsid nohup "$0" _rdp "$name" >/dev/null 2>&1 < /dev/null &
    fi
    # pf's session counts as ready once it is an RDP session (the console is only 800x600).
    for _ in $(seq 1 30); do
      ssh_box "$name" 'query user; exit 0' 2>/dev/null | grep -q "$([ -n "${WINTEST_NO_RDP:-}" ] && echo 'pf  *console' || echo rdp-tcp)" && break
      sleep 3
    done
    # Once per start of the box, before its first job: Edge's updater and Windows' automatic update
    # off (or left on: WINTEST_UPDATES=on), Defender's security intelligence update taken (boot.ps1
    # says why); its lines go to stderr.
    ssh_box "$name" "powershell -NoProfile -EncodedCommand $({ echo "\$PfUpdates = '${WINTEST_UPDATES:-off}'"; grep -v '^#' "$(dirname "$0")/boot.ps1"; } | iconv -f UTF-8 -t UTF-16LE | base64 -w0)" 2>/dev/null | grep -E '^(updates|defender):' >&2
    # query user exits with 1 on Server 2025 even when it lists the session.
    ssh_box "$name" "$([ "${WINTEST_UPDATES:-off}" = on ] || echo 'Stop-Service wuauserv -Force -ErrorAction SilentlyContinue; ')query user; exit 0" 2>/dev/null | tail -1
    ;;
  _rdp) rdp_loop "${2:?name}" ;;
  down)
    name=${2:?name}; iid=$(box_id "$name")
    touch "$STATE/rdp-$name.stop"
    # Only the link itself (the pattern is anchored): its loop then ends the link's X server.
    pkill -f "^xfreerdp3 /v:$(box_ip "$name") " 2>/dev/null
    ssh -O exit -o ControlPath="$STATE/ssh-$name" x 2>/dev/null
    aws ec2 stop-instances --instance-ids "$iid" --query 'StoppingInstances[0].CurrentState.Name' --output text
    ;;
  status)
    while read -r name iid ip; do
      [ -z "$name" ] && continue
      st=$(aws ec2 describe-instances --instance-ids "$iid" --query 'Reservations[0].Instances[0].State.Name' --output text)
      lock=$(cat "$STATE/locks/$name/owner" 2>/dev/null | head -1)
      rdp=$(pgrep -f "^xfreerdp3 /v:$ip " >/dev/null && echo rdp || echo no-rdp)
      echo "$name $iid $ip $st $rdp ${lock:+locked: $lock}"
    done < "$CONF/boxes"
    ;;
  ime-reset)
    # pf's input method hangs now and then: every key then waits 10 s and arrives as a plain
    # letter, in every program. pf cannot end its two processes; Windows starts ctfmon again by
    # itself and ChsIME with the next Chinese word.
    name=${2:?name}
    ssh_box "$name" 'Get-Process ChsIME, ctfmon -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 6; Get-Process ctfmon -ErrorAction SilentlyContinue | Select-Object Name, Id, StartTime | Format-Table -AutoSize | Out-String; exit 0'
    ;;
  image)
    # The image holds everything a ready box has (pf, PFJob, WebView2, Everything, the fonts), so a
    # box launched from it needs no user data and no hand work.
    name=${2:?name}; iid=$(box_id "$name")
    [ -z "$iid" ] && { echo "no box $name in $CONF/boxes"; exit 1; }
    "$0" down "$name" >/dev/null
    aws ec2 wait instance-stopped --instance-ids "$iid"
    ami=$(aws ec2 create-image --instance-id "$iid" --name "pecofence-wintest-$(date +%Y%m%d-%H%M%S)" \
      --tag-specifications "$(tags image image)" "$(tags snapshot image)" \
      --query ImageId --output text) || exit 1
    # The copy of a 60 GB disk takes about 15 minutes (aws's own wait gives up after 10).
    while st=$(aws ec2 describe-images --image-ids "$ami" --query 'Images[0].State' --output text); [ "$st" = pending ]; do sleep 20; done
    [ "$st" = available ] || { echo "image $ami: $st"; exit 1; }
    [ -n "${WINTEST_IMAGE:-}" ] && echo "the image before was $WINTEST_IMAGE: aws ec2 deregister-image --image-id $WINTEST_IMAGE --delete-associated-snapshots"
    sed -i '/^WINTEST_IMAGE=/d' "$CONF/config.sh"; echo "WINTEST_IMAGE=$ami" >> "$CONF/config.sh"
    echo "image $ami of $name; box.sh fleet <n> launches boxes from it"
    ;;
  patch)
    # Windows' security updates on a box. boot.ps1 keeps Windows Update off on the boxes, so a box
    # and the image get them only here: after Microsoft's update day of each month, before a release
    # test, and when a security notice names an update. A fleet box: box.sh image <name> afterwards.
    # A round installs what Windows Update offers and restarts the box; the round that finds nothing
    # ends it (about 40 minutes for two months of updates).
    name=${2:?name}; iid=$(box_id "$name")
    [ -z "$iid" ] && { echo "no box $name in $CONF/boxes"; exit 1; }
    WINTEST_UPDATES=on "$0" up "$name" >/dev/null || exit 1
    scp -q -i "$CONF/pfwin" -o IdentitiesOnly=yes -o UserKnownHostsFile="$CONF/known_hosts" -o ControlPath="$STATE/ssh-$name" \
      "$(dirname "$0")/patch.ps1" "Administrator@$(box_ip "$name"):C:/pf/patch.ps1" || exit 1
    # The update service reads its policy at its start: without the restart a search still fails
    # with 0x80240438 on a box that had the updates off.
    ssh_box "$name" 'Restart-Service wuauserv -Force; Register-ScheduledTask -TaskName PFPatch -User SYSTEM -RunLevel Highest -Force -Action (New-ScheduledTaskAction -Execute powershell.exe -Argument "-NoProfile -ExecutionPolicy Bypass -File C:\pf\patch.ps1") | Out-Null; exit 0'
    line=
    for _ in 1 2 3 4 5 6; do
      ssh_box "$name" 'Remove-Item C:\pf\patch.log -ErrorAction SilentlyContinue; Start-ScheduledTask PFPatch; exit 0'
      until line=$(ssh_box "$name" 'Get-Content C:\pf\patch.log -ErrorAction SilentlyContinue' 2>/dev/null | tr -d '\r' | grep '^done:'); do sleep 30; done
      ssh_box "$name" 'Get-Content C:\pf\patch.log' 2>/dev/null | tr -d '\r' | grep -v '^start'
      [[ "$line" == *"found 0,"* ]] && break
      ssh_box "$name" 'shutdown /r /t 0' >/dev/null 2>&1
      ssh -O exit -o ControlPath="$STATE/ssh-$name" x 2>/dev/null
      sleep 90
      until ssh_box "$name" 'exit 0' >/dev/null 2>&1; do sleep 15; done
    done
    ssh_box "$name" 'Unregister-ScheduledTask -TaskName PFPatch -Confirm:$false; exit 0'
    [[ "$line" == *"found 0,"* ]] || { echo "box $name: updates are still offered after six rounds"; exit 1; }
    # A .NET update leaves the framework's native images for Windows to compile in an idle hour: they are
    # compiled now, so that an image made of this box does not hand every box the invalid ones (ngen.ps1).
    scp -q -i "$CONF/pfwin" -o IdentitiesOnly=yes -o UserKnownHostsFile="$CONF/known_hosts" -o ControlPath="$STATE/ssh-$name" \
      "$(dirname "$0")/ngen.ps1" "Administrator@$(box_ip "$name"):C:/pf/ngen.ps1" || exit 1
    ssh_box "$name" 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\pf\ngen.ps1; exit 0' | tr -d '\r'
    aws ec2 create-tags --resources "$iid" --tags "Key=Patched,Value=$(date -u +%FT%H:%MZ)"
    echo "box $name has every update Windows Update offers (${line#done: })"
    ;;
  fleet)
    n=${2:?how many boxes}
    [ -n "${WINTEST_IMAGE:-}" ] || { echo "no WINTEST_IMAGE in $CONF/config.sh: box.sh image <a ready box>" >&2; exit 1; }
    # An image has the security updates of the day it was made, and its boxes take none: refused
    # when it is over 35 days old, or made before Microsoft's last update day once that day is
    # more than 3 days ago.
    made=$(date -d "$(aws ec2 describe-images --image-ids "$WINTEST_IMAGE" --query 'Images[0].CreationDate' --output text)" +%s)
    age=$(( ($(date +%s) - made) / 86400 ))
    new="WINTEST_OLD_IMAGE=1 box.sh fleet 1, box.sh patch <name>, box.sh image <name>"
    [ "$age" -gt 35 ] && [ -z "${WINTEST_OLD_IMAGE:-}" ] && { echo "the image is $age days old: $new" >&2; exit 1; }
    updates_missed "$made" && [ -z "${WINTEST_OLD_IMAGE:-}" ] && { echo "the image was made before Microsoft's update day of $(date -u -d "@$(last_update_day)" +%F): $new" >&2; exit 1; }
    # A box that turns itself off is terminated: see the PFExpire task below.
    ids=$(aws ec2 run-instances --count "$n" --image-id "$WINTEST_IMAGE" --instance-type "${WINTEST_TYPE:-m6i.xlarge}" \
      --subnet-id "$WINTEST_SUBNET" --security-group-ids "$WINTEST_SG" --metadata-options HttpTokens=required \
      --instance-initiated-shutdown-behavior terminate \
      --tag-specifications "$(tags instance fleet)" "$(tags volume fleet)" --query 'Instances[].InstanceId' --output text) || exit 1
    # shellcheck disable=SC2086
    aws ec2 wait instance-running --instance-ids $ids
    names=
    # shellcheck disable=SC2086
    while read -r iid ip; do
      name=ec2-${iid: -5}
      flock "$CONF/boxes.lock" bash -c 'echo "$1" >> "$2"' _ "$name $iid $ip" "$CONF/boxes"
      # The address may have been another box's: its host key goes.
      ssh-keygen -R "$ip" -f "$CONF/known_hosts" >/dev/null 2>&1
      names+=" $name"
    done < <(aws ec2 describe-instances --instance-ids $ids --query 'Reservations[].Instances[].[InstanceId,PrivateIpAddress]' --output text)
    # A fleet box lives for one run. If nobody drops it (the dev box restarted mid-run), it turns
    # itself off after WINTEST_FLEET_HOURS (3) and is gone. warm.ps1 reads the programs' files
    # ahead: a new box's disk is filled from the image as it is read.
    # ngen.ps1 compiles, at the same time, the .NET native images an image made right after a .NET
    # update left in Windows' queue: without them PowerShell starts in 1.4 to 2 s on every box.
    # Its process is held by its handle from the start ($n.Handle), and the wait for it ends
    # after 15 minutes: one box of a fleet of 8 stood in this command for 24 minutes with both
    # scripts ended (2026-12-16), and the fleet waited for it. The reading, not reproduced: the
    # object Start-Process gives knows its process by the id alone, ngen.ps1 ends within a
    # second when nothing waits and warm.ps1 runs four minutes, so WaitForExit waited for
    # another process that had the id by then.
    expire="Register-ScheduledTask -TaskName PFExpire -User SYSTEM -Force -Action (New-ScheduledTaskAction -Execute shutdown.exe -Argument '/s /f /t 0') -Trigger (New-ScheduledTaskTrigger -Once -At (Get-Date).AddHours(${WINTEST_FLEET_HOURS:-3})) | Out-Null; exit 0"
    ready=
    for name in $names; do
      { "$0" up "$name" >/dev/null &&
        ssh_box "$name" "$expire" &&
        scp -q -i "$CONF/pfwin" -o IdentitiesOnly=yes -o UserKnownHostsFile="$CONF/known_hosts" -o ControlPath="$STATE/ssh-$name" \
          "$(dirname "$0")/warm.ps1" "$(dirname "$0")/ngen.ps1" "Administrator@$(box_ip "$name"):C:/pf/" &&
        ssh_box "$name" '$n = Start-Process powershell.exe -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File C:\pf\ngen.ps1" -WindowStyle Hidden -PassThru -RedirectStandardOutput C:\pf\ngen.txt; $null = $n.Handle; powershell -NoProfile -ExecutionPolicy Bypass -File C:\pf\warm.ps1 | Out-Null; $null = $n.WaitForExit(900000); Get-Content C:\pf\ngen.txt; exit 0' > "$STATE/ngen-$name.txt" &&
        echo "$name" >> "$STATE/fleet-$$"; } &
    done
    wait
    # What ngen.ps1 compiled on each box (nothing, when the image was made after Windows' own run).
    for name in $names; do sed -n "s/^ngen:/$name ngen:/p" "$STATE/ngen-$name.txt" 2>/dev/null | tr -d '\r' >&2; rm -f "$STATE/ngen-$name.txt"; done
    ready=$(sort "$STATE/fleet-$$" 2>/dev/null | paste -sd,); rm -f "$STATE/fleet-$$"
    for name in $names; do
      [[ ",$ready," == *",$name,"* ]] || { echo "box $name did not get ready: dropped" >&2; "$0" drop "$name" >&2; }
    done
    [ -n "$ready" ] || exit 1
    echo "$ready"
    ;;
  drop)
    shift
    ids=()
    for name in "$@"; do
      iid=$(box_id "$name"); ip=$(box_ip "$name")
      [ -z "$iid" ] && { echo "no box $name in $CONF/boxes"; continue; }
      ids+=("$iid")
      # The RDP loop first, so that it does not connect again once its stop file is gone.
      pkill -f "box.sh _rdp $name\$" 2>/dev/null
      pkill -f "^xfreerdp3 /v:$ip " 2>/dev/null
      ssh -O exit -o ControlPath="$STATE/ssh-$name" x 2>/dev/null
      flock "$CONF/boxes.lock" sed -i "/^$name /d" "$CONF/boxes"
      ssh-keygen -R "$ip" -f "$CONF/known_hosts" >/dev/null 2>&1
      rm -f "$STATE/rdp-$name.log" "$STATE/rdp-$name.stop" "$STATE/rdp-$name.display" "$STATE/take-$name.lock" "$STATE/updates-$name"
    done
    [ ${#ids[@]} -gt 0 ] && aws ec2 terminate-instances --instance-ids "${ids[@]}" \
      --query 'TerminatingInstances[].[InstanceId,CurrentState.Name]' --output text
    ;;
  webview)
    # The runtime every web page of PecoFence runs on. A box keeps its image's (boot.ps1): a newer
    # one comes only with a new image (README.md, "The boxes").
    name=${2:?name}
    ssh_box "$name" '$f = Get-Item "C:\Program Files (x86)\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe" | Sort-Object LastWriteTime | Select-Object -Last 1; $busy = Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -like "*\Microsoft\EdgeUpdate\Install\*" -or ($_.Name -eq "setup.exe" -and $_.ExecutablePath -like "*\Microsoft\Edge*") }; "WebView2 runtime " + $f.VersionInfo.FileVersion + ", built " + $f.LastWriteTimeUtc.ToString("yyyy-MM-dd") + ", " + [int]((Get-Date).ToUniversalTime() - $f.LastWriteTimeUtc).TotalDays + " days ago" + $(if ($busy) { "; the updater of Edge is installing" }); exit 0'
    ;;
  ssh) name=${2:?name}; shift 2; ssh_box "$name" "$@" ;;
  *) sed -n '2,19p' "$0"; exit 1 ;;
esac
