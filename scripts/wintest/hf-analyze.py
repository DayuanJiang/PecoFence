# hf-analyze.py <hf.txt> <app log>: the hard page faults of pecofence.exe's threads during its start, by thread and file,
# and the ones that fall inside the drawings of 20 ms and more.
import sys, re, datetime, collections
hf, log = sys.argv[1], sys.argv[2]
EPOCH = datetime.datetime(1601, 1, 1)
def ft(s): return EPOCH + datetime.timedelta(microseconds=int(s) / 10)
P, T, H, N = [], [], [], {}
for l in open(hf, encoding='utf-8', errors='replace'):
    k, body = l[:1], l[2:].rstrip('\n')
    f = [x.strip() for x in body.split(',')]
    if len(f) < 20: continue
    if k == 'P' and 'pecofence.exe' in body.lower() and f[1] == 'Start':
        P.append((ft(f[16]), int(f[20], 16), body.split(',')[-3:] ))
    elif k == 'T':
        try: T.append((ft(f[16]), int(f[19], 16), int(f[20], 16)))
        except Exception: pass
    elif k == 'H':
        try: H.append((ft(f[19]), ft(f[16]), f[22].upper(), int(f[23], 16), int(f[24], 16) if f[24].startswith('0x') else int(f[24] or 0), f[20]))
        except Exception as e: pass
    elif k == 'N':
        name = f[-1].strip('"')
        for tok in re.findall(r'0x[0-9A-Fa-f]{12,16}', body):
            N.setdefault(tok.upper(), name)
# the app log: start and end of the start, the drawings
ls = open(log, encoding='utf-8', errors='replace').read().split('\n')
def ts(l):
    m = re.match(r'(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z', l)
    return datetime.datetime.strptime(m.group(1)[:26], '%Y-%m-%dT%H:%M:%S.%f') if m else None
t0 = ts(next(l for l in ls if 'process started' in l)); t1 = ts(next(l for l in ls if 'startup done' in l))
draws = []
for l in ls:
    m = re.search(r'content draw fence=\S+ items=(\d+) .* ms=([\d.]+) .*all_why="([^"]*)"', l)
    if m and float(m.group(2)) >= 20: draws.append((ts(l) - datetime.timedelta(milliseconds=float(m.group(2))), ts(l), m.group(1), float(m.group(2)), m.group(3)))
print('start of the process %s, startup done %s (%.0f ms)' % (t0.time(), t1.time(), (t1 - t0).total_seconds() * 1000))
# the pecofence process whose start is nearest t0
if not P: print('no pecofence process in the trace'); sys.exit()
p = min(P, key=lambda x: abs((x[0] - t0).total_seconds()))
pid = p[1]
th = sorted([t for t in T if t[1] == pid])
ui = th[0][2] if th else None
tids = {t[2] for t in th}
print('pecofence pid %d started %s (trace clock; the log says %s), threads %d, UI thread %s' % (pid, p[0].time(), t0.time(), len(th), ui))
off = (p[0] - t0)   # trace clock minus log clock at the process start (the log line comes a little later)
mine = [h for h in H if h[3] in tids and p[0] <= h[1] <= t1 + off + datetime.timedelta(seconds=1)]
def short(n): return n.split('\\')[-1] if n else '?'
by = collections.defaultdict(lambda: [0, 0.0, 0])
for a, b, fo, tid, n, ro in mine:
    key = ('UI' if tid == ui else 'other', short(N.get(fo, fo)))
    by[key][0] += 1; by[key][1] += (b - a).total_seconds() * 1000; by[key][2] += n
print('hard faults of the process from its start to 1 s after startup done: %d, waited %.0f ms in all; on the UI thread %d, %.0f ms' % (
    len(mine), sum((b - a).total_seconds() * 1000 for a, b, *_ in mine), sum(1 for h in mine if h[3] == ui), sum((h[1] - h[0]).total_seconds() * 1000 for h in mine if h[3] == ui)))
for (who, name), (c, ms, n) in sorted(by.items(), key=lambda kv: -kv[1][1])[:25]:
    print('  %-5s %-34s faults %3d  waited %7.1f ms  read %6d KB' % (who, name[:34], c, ms, n // 1024))
for a, b, items, ms, why in draws:
    inside = [h for h in mine if h[3] == ui and a + off - datetime.timedelta(milliseconds=30) <= h[1] <= b + off + datetime.timedelta(milliseconds=30)]
    files = collections.Counter(short(N.get(h[2], h[2])) for h in inside)
    print('drawing of %s items, %.0f ms (%s): UI thread hard faults in it %d, waited %.1f ms: %s' % (items, ms, why, len(inside), sum((h[1] - h[0]).total_seconds() * 1000 for h in inside), ', '.join('%s x%d' % kv for kv in files.most_common(8))))
