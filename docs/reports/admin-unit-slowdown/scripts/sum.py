import sys,collections
a=collections.OrderedDict(); second=False
for l in open(sys.argv[1]):
    t,k,n,c,s=l.rstrip('\n').split('\t')
    if t=='SECOND_PASS': second=True
    if t.startswith('rd_'):
        v=a.setdefault(t,collections.defaultdict(lambda:[0,0.])); v[k][0]+=int(c); v[k][1]+=float(s)
for t,v in a.items(): print(t.split('@')[1],*(f'{k}={v[k][0]}/{v[k][1]:.0f}s' for k in('build_cfg','infer_validated','analyze_cfg','row')),end='; ')
print('second_pass' if second or len(a)>1 else 'one pass')
