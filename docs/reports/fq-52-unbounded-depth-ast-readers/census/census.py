#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Usage: census.py COMPILE_COMMANDS.json OUT.json JOBS JDEPTH

FQ-52 census: Clang's whole-unit JSON AST depth (serde_json's count) of
every compile command of a database, with the unit's own arguments."""
import json, shlex, subprocess, sys, concurrent.futures as cf
db, out, jobs = sys.argv[1], sys.argv[2], int(sys.argv[3])
JD = sys.argv[4]
entries = json.load(open(db))
def run(e):
    args = e.get('arguments') or shlex.split(e['command'])
    kept, skip = [], False
    for a in args[1:]:
        if skip: skip = False; continue
        if a in ('-o',): skip = True; continue
        if a == '-c': continue
        kept.append(a)
    cmd = [args[0]] + kept + ['-fsyntax-only', '-w', '-Xclang', '-ast-dump=json']
    clang = subprocess.Popen(cmd, cwd=e['directory'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
    jd = subprocess.run([JD], stdin=clang.stdout, capture_output=True, text=True)
    clang.stdout.close(); rc = clang.wait()
    d, n = jd.stdout.split()
    return {'file': e['file'], 'clang_exit': rc, 'depth': int(d), 'bytes': int(n)}
rows = []
with cf.ThreadPoolExecutor(jobs) as ex:
    for r in ex.map(run, entries):
        rows.append(r)
rows.sort(key=lambda r: -r['depth'])
json.dump({'database': db, 'units': len(rows), 'rows': rows}, open(out, 'w'), indent=1)
print('units', len(rows), 'max', rows[0], 'beyond256', sum(r['depth'] > 256 for r in rows), 'clang_failed', sum(r['clang_exit'] != 0 for r in rows))
