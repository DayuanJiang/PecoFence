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

# True when what was made or patched at a moment (seconds since the epoch) lacks the updates of
# the last update day, and that day is more than 3 days ago (the second value: now).
updates_missed() {
  local made=$1 now=${2:-$(date -u +%s)} day
  day=$(last_update_day "$now")
  [ "$made" -lt "$day" ] && [ $((now - day)) -gt $((3 * 86400)) ]
}
