"""Compare two condvar_path_budgets readings: compare.py LEFT.json RIGHT.json."""
import json,sys
a,b=[json.load(open(f)) for f in sys.argv[1:3]]
print('pairs equal',a['thread_sync_pairs']==b['thread_sync_pairs'],'sites equal',a['sites']==b['sites'])
for x in sorted(set(a['sites'])^set(b['sites'])): print('  ','-+'[x in b['sites']],x[-300:])
A,B=a['releases'],b['releases']
new=B.keys()-A.keys(); gone=A.keys()-B.keys()
import collections
print('releases',len(A),len(B),'new',len(new),collections.Counter(B[k]['verdict'] for k in new),'gone',len(gone))
print('moved',[(k[-120:],A[k]['verdict'],B[k]['verdict']) for k in A.keys()&B.keys() if A[k]['verdict']!=B[k]['verdict']])
print('entry_exits equal', a['entry_exits']==b['entry_exits'])
if a['lifecycle'] or b['lifecycle']:
    la,lb=a['lifecycle'],b['lifecycle']; print('clause status equal',la['status']==lb['status'],'calls',len(la['calls']),len(lb['calls']),len(set(la['calls'])-set(lb['calls'])))
