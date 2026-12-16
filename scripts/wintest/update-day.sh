#!/bin/bash
# Microsoft's update day for box.sh: Windows' security updates come on the second Tuesday of a
# month at 18:00 UTC, and a test box takes none by itself (Windows Update is off there).
# Sourced by box.sh; its test is update-day-test.sh.

# The last update day at or before a moment, both as seconds since the epoch (the moment: now).
last_update_day() {
  local now=${1:-$(date -u +%s)} ym first day t
  ym=$(date -u -d "@$now" +%Y-%m)
  for _ in 1 2; do
    first=$(date -u -d "$ym-01" +%u)   # the weekday of the month's first day: 1 Monday to 7 Sunday
    day=$(( (2 - first + 7) % 7 + 8 )) # its first Tuesday is day (2 - first + 7) % 7 + 1
    t=$(date -u -d "$ym-$(printf %02d "$day") 18:00" +%s)
    [ "$t" -le "$now" ] && { echo "$t"; return; }
    ym=$(date -u -d "$ym-01 -1 month" +%Y-%m)
  done
}

# What box.sh up does with a box whose Windows has the updates of a moment (the day box.sh
# patch wrote into its Patched tag, else the day its image was made): "ok"; "patch" for a box
# that was never patched and whose image lacked an update day already when the box was
# launched (a box.sh create from a base image of last month: the updates are installed before
# its first job); "refuse" for a box that was current once and stood, up or stopped, over an
# update day (box.sh patch by hand: it takes the box away for half an hour). A box lacks an
# update day by updates_missed, or when its updates are more than 35 days old.
#   box_updates_verdict <updates of: seconds> <tagged: yes|no> <launched: seconds> [now]
box_updates_verdict() {
  local has=$1 tagged=$2 launched=$3 now=${4:-$(date -u +%s)}
  stale() { updates_missed "$has" "$1" || [ $(( ($1 - has) / 86400 )) -gt 35 ]; }
  if ! stale "$now"; then echo ok
  elif [ "$tagged" = no ] && stale "$launched"; then echo patch
  else echo refuse; fi
}

# True when what was made or patched at a moment (seconds since the epoch) lacks the updates of
# the last update day, and that day is more than 3 days ago (the second value: now).
updates_missed() {
  local made=$1 now=${2:-$(date -u +%s)} day
  day=$(last_update_day "$now")
  [ "$made" -lt "$day" ] && [ $((now - day)) -gt $((3 * 86400)) ]
}
