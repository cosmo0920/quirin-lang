"""repeats.py LOG : per pass, how many CFG builds repeat an earlier build's inputs (digests), overall and by key variant."""
import sys, collections
passes=[]; rows=[]
for l in open(sys.argv[1]):
    c=l.rstrip('\n').split('\t')
    if c[0]=='B': rows.append(dict(zip('fn caller tok env flags own slot premise depth ok sec'.split(),c[1:])))
    else: passes.append((c[1],float(c[2]),rows)); rows=[]
for entry,wall,rs in passes:
    if len(rs)<300: continue
    t=sum(float(r['sec']) for r in rs if r['depth']=='0')
    print(f"\n== {entry} wall {wall} builds {len(rs)} (nested {sum(r['depth']!='0' for r in rs)}) functions {len({r['fn'] for r in rs})} build time {t:.0f}s failed {sum(r['ok']!='true' for r in rs)}")
    for name,key in (('equal (without premise)',('fn','tok','env','flags','own','slot')),('equal incl. premise',('fn','tok','env','flags','own','slot','premise')),('all but env',('fn','tok','flags','own','slot')),('all but tokens',('fn','env','flags','own','slot')),('all but own',('fn','tok','env','flags','slot')),('function only',('fn',))):
        seen=set(); n=0; s=0.
        for r in rs:
            if r['depth']!='0': continue
            k=tuple(r[x] for x in key)
            if k in seen: n+=1; s+=float(r['sec'])
            seen.add(k)
        print(f"  {name:26} repeats {n:5} ({s:6.0f}s, {s/t:4.0%}) distinct {len(seen)}")
    # LRU distance
    last={}; hist=collections.Counter()
    order=[]
    for r in rs:
        if r['depth']!='0': continue
        k=tuple(r[x] for x in ('fn','tok','env','flags','own','slot'))
        if k in order: d=len(order)-order.index(k); hist[min(d,64)]+=1; order.remove(k)
        order.append(k); order=order[-64:]
    print('  LRU distance of repeats:',sorted(hist.items()))
    seen=set(); by=collections.defaultdict(lambda:[0,0,0.])
    for r in rs:
        k=tuple(r[x] for x in ('fn','tok','env','flags','own','slot')); b=by[r['caller']]; b[0]+=1
        if k not in seen: b[1]+=1; b[2]+=float(r['sec'])
        seen.add(k)
    print('  caller: builds, first-seen, first-seen seconds'); [print('   ',c,v[0],v[1],round(v[2])) for c,v in sorted(by.items(),key=lambda x:-x[1][0])]
    top=collections.defaultdict(lambda:[0,set(),0.])
    for r in rs: v=top[r['fn']]; v[0]+=1; v[1].add(tuple(r[x] for x in ('tok','env','flags','own','slot'))); v[2]+=float(r['sec'])
    print('  dearest: builds, distinct, seconds'); [print('   ',f,v[0],len(v[1]),round(v[2])) for f,v in sorted(top.items(),key=lambda x:-x[1][2])[:6]]
