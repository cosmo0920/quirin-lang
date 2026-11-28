"""sds_rows.py REPORT: the slot-mover rows of one opt-in current report."""
import collections
import json
import sys

d = json.load(open(sys.argv[1]))
names = {'format_metric_type', 'append_bytes_value', 'sds_cat_safe', 'format_bool',
         'format_double', 'format_int64', 'format_string'}
leaves = collections.Counter()
fns = set()
for u in d['units']:
    for f in u.get('functions', []):
        if f['function'] in names:
            print('ROW', u['file'].split('/')[-1], f['function'], f['status'])
        for diag in f.get('diagnostics', []):
            t = json.dumps(diag)
            for key in ('cfl_sds_cat_safe', 'cfl_sds_printf', 'sds_cat_safe', 'slot-move-undecided',
                        'slot-move-alias'):
                if key in t:
                    leaves[key] += 1
                    fns.add((u['file'], f['function'], f['status']))
print('leaves', dict(leaves))
print('functions', len(fns), dict(collections.Counter(s for _, _, s in fns)))
uncontracted = [x for x in fns]
