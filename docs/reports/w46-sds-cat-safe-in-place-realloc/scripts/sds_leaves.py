"""sds_leaves.py REPORT: the slot-mover leaves of one report, by shape."""
import collections
import json
import re
import sys

d = json.load(open(sys.argv[1]))
shapes = collections.Counter()
fns = collections.defaultdict(set)
for u in d['units']:
    for f in u.get('functions', []):
        for diag in f.get('diagnostics', []):
            t = json.dumps(diag)
            if not re.search(r'\b(cfl_sds_cat_safe|cfl_sds_printf|sds_cat_safe)\b|slot-move', t):
                continue
            k = diag.get('kind', diag)
            text = k.get('Unsupported', {}).get('description') if isinstance(k, dict) else None
            text = text or t
            text = re.sub(r'slot `[^`]*`', 'slot `S`', text)
            text = re.sub(r'`(cfl_sds_cat_safe|cfl_sds_printf|sds_cat_safe)`', r'`\1`', text)
            shapes[text[:150]] += 1
            fns[text[:150]].add(f['function'])
for s, n in shapes.most_common():
    print(n, len(fns[s]), s)
