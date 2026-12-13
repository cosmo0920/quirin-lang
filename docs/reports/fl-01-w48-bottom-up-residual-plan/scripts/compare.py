import json, sys
def load(p):
    d = json.load(open(p)); rows = {}
    for u in d['units']:
        for f in u['functions']:
            rows[(u['file'], f['function'])] = f
    return d, rows
b, br = load(sys.argv[1]); t, tr = load(sys.argv[2])
def counts(rows, unit):
    c = {}
    for (u, _), f in rows.items():
        if u == unit: c[f['status']] = c.get(f['status'], 0) + 1
    return c
for u in sorted({k[0] for k in br}):
    print(u, 'BASE', counts(br, u), 'TIP', counts(tr, u))
print('row sets equal:', set(br) == set(tr))
moved = []
for k in sorted(br):
    x, y = br[k], tr.get(k)
    if y is None: continue
    if x['status'] != y['status']:
        moved.append(k); print('MOVE', k, x['status'], '->', y['status'])
    elif [ (d['category'], d['description'], d.get('origin')) for d in x['diagnostics']] != [ (d['category'], d['description'], d.get('origin')) for d in y['diagnostics']]:
        print('DIAG-CHANGE', k, x['status'])
    elif x.get('contract_dependencies') != y.get('contract_dependencies'):
        print('DEP-CHANGE', k, x['status'])
for k in moved:
    x, y = br[k], tr[k]
    print('\n==', k[1]); print(' BASE diagnostics:', [d['description'] + ' @' + str(d.get('origin')) for d in x['diagnostics']])
    print(' TIP  diagnostics:', [d['description'] for d in y['diagnostics']])
    print(' TIP  deps:', json.dumps(y.get('contract_dependencies')))
    print(' TIP  assumptions keys:', {kk: (vv if len(str(vv)) < 200 else str(vv)[:200]) for kk, vv in y['hypothesis_context'].items() if kk not in ('scope',)})
print('unit statuses BASE', [(u['file'], u['status'], u['reason']) for u in b['units']])
print('unit statuses TIP ', [(u['file'], u['status'], u['reason']) for u in t['units']])
print('diagnostic_counts BASE', b['diagnostic_counts'], 'TIP', t['diagnostic_counts'])
