# SPDX-License-Identifier: Apache-2.0
# FQ-49: preprocess src/flb_output.c and src/flb_output_thread.c from a
# prepared Fluent Bit compile database.  Usage: preprocess_units.py DB OUTDIR
import json, shlex, subprocess, sys, os
db = json.load(open(sys.argv[1])); out = sys.argv[2]
for e in db:
    for unit in ('src/flb_output.c', 'src/flb_output_thread.c'):
        if e['file'].endswith(unit):
            args = shlex.split(e['command'])
            # drop -o X and -c
            a=[]; skip=False
            for x in args:
                if skip: skip=False; continue
                if x == '-o': skip=True; continue
                if x == '-c': continue
                a.append(x)
            a += ['-E', '-o', os.path.join(out, os.path.basename(unit) + '.i')]
            r = subprocess.run(a, cwd=e['directory'])
            print(unit, r.returncode)
