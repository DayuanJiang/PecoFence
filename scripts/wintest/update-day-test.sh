#!/bin/bash
# The test of update-day.sh.
#   scripts/wintest/update-day-test.sh        prints "update-day: N checks passed" or the failures
set -uo pipefail
# shellcheck source=update-day.sh
source "$(cd "$(dirname "$0")" && pwd)/update-day.sh"
failed=0; checks=0
at() { date -u -d "$1" +%s; }
# <what> <a moment> <the update day wanted>
day() {
  local got; got=$(date -u -d "@$(last_update_day "$(at "$2")")" '+%F %H:%M')
  checks=$((checks + 1))
  [ "$got" = "$3" ] || { failed=$((failed + 1)); echo "FAIL $1: at $2 the last update day is $got, wanted $3"; }
}
# <what> <made> <now> <yes|no>
missed() {
  local got=no; updates_missed "$(at "$2")" "$(at "$3")" && got=yes
  checks=$((checks + 1))
  [ "$got" = "$4" ] || { failed=$((failed + 1)); echo "FAIL $1: made $2, now $3: missed is $got, wanted $4"; }
}
# <what> <updates of> <tagged: yes|no> <launched> <now> <ok|patch|refuse>
verdict() {
  local got; got=$(box_updates_verdict "$(at "$2")" "$3" "$(at "$4")" "$(at "$5")")
  checks=$((checks + 1))
  [ "$got" = "$6" ] || { failed=$((failed + 1)); echo "FAIL $1: updates of $2, tagged $3, launched $4, now $5: $got, wanted $6"; }
}
# December 2026 begins on a Tuesday: its second Tuesday is the 8th.
day 'a month that begins on a Tuesday'      '2026-12-16 02:00' '2026-12-08 18:00'
day 'the day before the update day'         '2026-12-07 12:00' '2026-11-10 18:00'
day 'the update day, a minute before 18:00' '2026-12-08 17:59' '2026-11-10 18:00'
day 'the update day at 18:00'               '2026-12-08 18:00' '2026-12-08 18:00'
day 'the day after the update day'          '2026-12-09 00:00' '2026-12-08 18:00'
# July 2026 begins on a Wednesday: its first Tuesday is the 7th, its second the 14th.
day 'a month that begins on a Wednesday'    '2026-07-31 00:00' '2026-07-14 18:00'
day 'that month, before its update day'     '2026-07-13 23:00' '2026-06-09 18:00'
# January 2027 begins on a Friday (the 12th); before it, the day is December's.
day 'the first days of a year'              '2027-01-05 09:00' '2026-12-08 18:00'
day 'January after its update day'          '2027-01-13 00:00' '2027-01-12 18:00'
day "a month's first day"                   '2026-09-01 00:00' '2026-08-11 18:00'
# An image of 2026-12-14 has December's updates; January's come on 2027-01-12.
missed 'made after the last update day'             '2026-12-14 23:26' '2026-12-16 02:00' no
missed 'a new update day, two hours ago'            '2026-12-14 23:26' '2027-01-12 20:00' no
missed 'a new update day, three days ago less a minute' '2026-12-14 23:26' '2027-01-15 17:59' no
missed 'a new update day, more than three days ago' '2026-12-14 23:26' '2027-01-15 18:01' yes
missed 'made on the update day before 18:00'        '2027-01-12 17:00' '2027-01-20 00:00' yes
missed 'made on the update day after 18:00'         '2027-01-12 19:00' '2027-01-20 00:00' no
missed 'made a day before, two days after'          '2026-12-07 12:00' '2026-12-10 12:00' no
missed 'made a day before, four days after'         '2026-12-07 12:00' '2026-12-12 12:00' yes
# A box of box.sh create from Amazon's base image: the image of 2026-12-11 has December's updates.
verdict "a new box from this month's base image"            '2026-12-11 10:45' no  '2026-12-16 08:00' '2026-12-16 09:00' ok
verdict 'that box, still up after the next update day'       '2026-12-11 10:45' no  '2026-12-16 08:00' '2027-01-16 09:00' refuse
verdict 'that box, two days after the next update day'       '2026-12-11 10:45' no  '2026-12-16 08:00' '2027-01-14 09:00' ok
verdict 'a new box from a base image of October'             '2026-10-29 06:18' no  '2026-12-16 08:00' '2026-12-16 09:00' patch
verdict 'a new box when even the newest image is too old'    '2026-12-11 10:45' no  '2027-01-16 08:00' '2027-01-16 09:00' patch
verdict 'a box patched this month'                           '2026-12-12 00:00' yes '2026-11-20 08:00' '2026-12-16 09:00' ok
verdict 'a patched box over the next update day'             '2026-12-12 00:00' yes '2026-11-20 08:00' '2027-01-16 09:00' refuse
verdict 'a box patched after the update day'                 '2027-01-13 05:00' yes '2026-11-20 08:00' '2027-01-16 09:00' ok
verdict 'updates of 36 days ago, the box was current once'   '2026-12-09 00:00' no  '2026-12-10 08:00' '2027-01-14 09:00' refuse
verdict 'updates of 36 days ago at the launch'               '2026-12-09 00:00' no  '2027-01-14 08:00' '2027-01-14 09:00' patch
[ "$failed" -eq 0 ] && echo "update-day: $checks checks passed" || echo "update-day: $failed of $checks checks failed"
[ "$failed" -eq 0 ]
