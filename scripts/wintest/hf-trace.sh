#!/bin/bash
# hf-trace.sh <box> <bin dir> <out dir> <steps.ps1> [run.sh options]: what a job's programs read from the disk through
# hard page faults (a page of a program's code, of a font or of a mapped file that is not in memory is read when it is
# first touched; on the UI thread that read is a stall no stack names: the thread stands in ordinary code).
# Restarts the box, records the kernel's hard page faults with the processes, threads and file names (logman, "NT
# Kernel Logger") while the steps run as the box's first job, and brings the trace's rows back: <out>/hf.txt (H a hard
# fault, P a start or end of pecofence.exe, T a thread's start, N a file's name), then prints hf-analyze.py's table
# for the first start of pecofence.exe in the job's log: the faults by thread and file, and the ones inside the
# drawings of 20 ms and more. The test boxes run Windows Server, which reads nothing ahead for a program (no
# Prefetch): what a PC with Windows 10 or 11 reads at a program's start falls on the first use here.
#   scripts/wintest/hf-trace.sh ec2-3 target/wintest-bin /tmp/hf scripts/wintest/tests/first-run-layout.ps1
# Found with it (2026-12-07): the first text drawing of a start takes five such reads on the UI thread (d2d1.dll
# three, d3d10warp.dll one, the font cache's file one), under 1 ms each on an idle disk, tens of ms on a busy one.
KIT=$(cd "$(dirname "$0")" && pwd)
[ $# -ge 4 ] || { sed -n '2,13p' "$0"; exit 1; }
box=$1; bin=$2; out=$3; steps=$4; shift 4
state=${WINTEST_STATE:-/tmp/pecofence-wintest}
mkdir -p "$out"
"$KIT/box.sh" ssh "$box" 'Restart-Computer -Force' >/dev/null 2>&1
ssh -O exit -o ControlPath="$state/ssh-$box" x 2>/dev/null
sleep 40
for t in $(seq 1 60); do "$KIT/box.sh" ssh "$box" 'query user; exit 0' 2>/dev/null | grep -q 'rdp-tcp' && break; sleep 3; done
B64=$(base64 -w0 "$KIT/assets/hf-filter.ps1")
"$KIT/box.sh" ssh "$box" "[IO.File]::WriteAllText('C:/pf/hf-filter.ps1', [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('$B64'))); Remove-Item C:/pf/hf.etl, C:/pf/hf.csv, C:/pf/hf-out.txt -ErrorAction SilentlyContinue; logman start 'NT Kernel Logger' -p 'Windows Kernel Trace' '(process,thread,img,hf,file)' -o C:/pf/hf.etl -ets -bs 1024 -nb 64 512" > "$out/trace-start.txt" 2>&1
"$KIT/run.sh" --box "$box" --bin "$bin" --out "$out/run" "$@" "$steps" > "$out/run.txt" 2>&1
"$KIT/box.sh" ssh "$box" "logman stop 'NT Kernel Logger' -ets | Out-Null; tracerpt C:/pf/hf.etl -o C:/pf/hf.csv -of CSV -y | Out-Null; powershell -NoProfile -ExecutionPolicy Bypass -File C:/pf/hf-filter.ps1" > "$out/trace-stop.txt" 2>&1
"$KIT/box.sh" ssh "$box" 'Get-Content C:/pf/hf-out.txt' > "$out/hf.txt" 2>/dev/null
"$KIT/box.sh" ssh "$box" 'Remove-Item C:/pf/hf.etl, C:/pf/hf.csv, C:/pf/hf-out.txt, C:/pf/hf-filter.ps1 -ErrorAction SilentlyContinue' >/dev/null 2>&1
echo "trace: $(tail -1 "$out/trace-stop.txt"); rows brought back: $(wc -l < "$out/hf.txt")"
# The job's first start: the log the steps kept of it (logs/app-1.log), or the only one.
log=$(find "$out/run" -name 'app-1.log' | head -1)
[ -n "$log" ] || log=$(find "$out/run" -name 'pecofence.*.log' ! -name '*share*' ! -name '*prev*' | head -1)
[ -n "$log" ] && python3 "$KIT/hf-analyze.py" "$out/hf.txt" "$log"
