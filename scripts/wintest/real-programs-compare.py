# Compares what two builds showed on the box with real programs (tests/real-programs.ps1): the
# menus row by row (missing, new, moved, state, size, icon), program by program, then the
# entries and the pages of 属性. Ends with 1 when the menus, an entry's count or a sheet's
# pages differ.
#   python3 -I scripts/wintest/real-programs-compare.py <old out>/real-programs <new out>/real-programs
import difflib, os, re, sys
old_dir, new_dir = sys.argv[1], sys.argv[2]

PROGRAMS = [
    ('WinRAR', r'^WinRAR|添加到|压缩|解压|用 WinRAR'),
    ('7-Zip', r'^7-Zip'),
    ('Bandizip', r'Bandizip|^Compress to |^Extract (Here|to)|^Compress to each'),
    ('TortoiseSVN', r'^TortoiseSVN|^SVN '),
    ('TortoiseGit', r'^TortoiseGit|^Git (Sync|Commit|Clone|Create)'),
    ('Git for Windows', r'Git (GUI|Bash) here'),
    ('Notepad++', r'Notepad\+\+'),
    ('Visual Studio Code', r'Open with Code'),
    ('PowerToys', r'PowerRename|File Locksmith'),
    ('Baidu Netdisk', r'百度网盘|用手机打开|同步至其它设备|自动备份该文件夹'),
    ('Nutstore', r'^Nutstore'),
    ('Dropbox', r'Dropbox'),
    ('PecoFence', r'^(Open ~|Open file location$|Rename ~|Delete ~|Move to fence|Put all|Return to the Desktop|Show this folder on the desktop|Move files to the desktop|Run as administrator ~)'),
]
def program(path, text):
    key = path.split(' > ')[0] if path else text
    for name, rx in PROGRAMS:
        if re.search(rx, key):
            return name
    return 'Windows'

def read(d):
    menus = {}
    p = os.path.join(d, 'shots', 'rp-menus.tsv')
    for line in open(p, encoding='utf-8-sig'):
        f = line.rstrip('\r\n').split('\t')
        if len(f) < 7:
            f += [''] * (7 - len(f))
        target, path, _i, kind, flags, icon, text = f[:7]
        menus.setdefault((target, path), []).append((kind, flags, icon, text, f[7] if len(f) > 7 else ''))
    return menus

old, new = read(old_dir), read(new_dir)
diffs = []   # (program, target, where, what)
def label(r):
    return '(separator)' if r[0] == 'sep' else (r[3] or '(a row without text)') + (' >' if r[0] == 'sub' else '')
for key in sorted(set(old) | set(new)):
    target, path = key
    where = path or 'the menu itself'
    a, b = old.get(key), new.get(key)
    if a is None or b is None:
        prog = program(path, '')
        side = 'only the new build' if a is None else 'only the old build'
        rows = b if a is None else a
        if rows and rows[0][0] == 'not opened':
            diffs.append((prog, target, where, f'the submenu did not open on {"the new" if a is None else "the old"} build within 4 s'))
        else:
            diffs.append((prog, target, where, f'{side} has this submenu ({len(rows)} rows)'))
        continue
    ka = [(r[0], r[3]) for r in a]; kb = [(r[0], r[3]) for r in b]
    sm = difflib.SequenceMatcher(None, ka, kb, autojunk=False)
    for op, i1, i2, j1, j2 in sm.get_opcodes():
        if op == 'equal':
            for x, y in zip(a[i1:i2], b[j1:j2]):
                if x[0] == 'sep':
                    continue
                if x[1] != y[1]:
                    diffs.append((program(path, x[3]), target, where, f'"{label(x)}": state "{x[1] or "normal"}" on the old build, "{y[1] or "normal"}" on the new'))
                if x[4] != y[4]:
                    diffs.append((program(path, x[3]), target, where, f'"{label(x)}": the row is {x[4]} pixels on the old build and {y[4]} on the new'))
                if x[2] != y[2]:
                    diffs.append((program(path, x[3]), target, where, f'"{label(x)}": the icon cell differs ({x[2]} old, {y[2]} new)'))
            continue
        gone = [r for r in a[i1:i2]]; came = [r for r in b[j1:j2]]
        for r in gone:
            moved = (r[0], r[3]) in kb and r[0] != 'sep'
            diffs.append((program(path, r[3]), target, where, f'"{label(r)}" at place {a.index(r)} of the old build ' + ('stands elsewhere on the new build' if moved else 'is missing on the new build')))
        for r in came:
            moved = (r[0], r[3]) in ka and r[0] != 'sep'
            if not moved:
                diffs.append((program(path, r[3]), target, where, f'"{label(r)}" at place {b.index(r)} is only on the new build'))
print(f'menus: {len(old)} on the old build, {len(new)} on the new; rows {sum(len(v) for v in old.values())} and {sum(len(v) for v in new.values())}; differences {len(diffs)}')
by = {}
for prog, target, where, what in diffs:
    by.setdefault(prog, []).append((target, where, what))
for prog in [p[0] for p in PROGRAMS] + ['Windows']:
    rows = by.get(prog, [])
    print(f'\n## {prog}: {len(rows)} differences')
    seen = {}
    for target, where, what in rows:
        seen.setdefault((where, what), []).append(target)
    for (where, what), targets in seen.items():
        print(f'- [{", ".join(targets)}] {where}: {what}')

def table(name):
    out = {}
    for tag, d in (('old', old_dir), ('new', new_dir)):
        p = os.path.join(d, 'shots', name)
        if os.path.exists(p):
            for line in open(p, encoding='utf-8-sig'):
                f = line.rstrip('\r\n').split('\t')
                out.setdefault(f[0], {})[tag] = f[1:]
    return out
other = 0
print('\n## entries (program: rows chosen | counted on old | counted on new)')
for prog, v in table('rp-entries.tsv').items():
    o, n = v.get('old', ['', '', '?', '']), v.get('new', ['', '', '?', ''])
    other += o[2] != n[2]
    print(f'- {prog}: {n[1] or o[1]} | {o[2]} | {n[2]}' + ('' if o[2] == n[2] else '   <-- DIFFERENT'))
    print(f'    old: {o[3][:300]}\n    new: {n[3][:300]}')
print('\n## pages of 属性 (target: process and pages, old | new)')
for target, v in table('rp-pages.tsv').items():
    o, n = v.get('old', ['?', '?']), v.get('new', ['?', '?'])
    other += o[1] != n[1]
    print(f'- {target}: [{o[0]}] {o[1]}  |  [{n[0]}] {n[1]}' + ('' if o[1] == n[1] else '   <-- DIFFERENT'))
sys.exit(1 if diffs or other else 0)
