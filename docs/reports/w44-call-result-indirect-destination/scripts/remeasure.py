"""Re-measure `ACCESS = CALL(...)` refusals over a saved `current` audit (read only)."""
import json,re,collections,sys,os
A,ROOT=sys.argv[1:3]
d=json.load(open(A))
GATE='indirect memory access is outside the resource projection'
cache={}
def lines(p):
    if p not in cache:
        try: cache[p]=open(os.path.join(ROOT,p),errors='replace').read().split('\n')
        except OSError: cache[p]=None
    return cache[p]
def stmt(o):
    m=re.match(r'(.*):(\d+)$',o or '')
    if not m: return None
    L=lines(m[1])
    if L is None: return None
    n=int(m[2])-1; s=''
    for i in range(n,min(n+12,len(L))):
        s+=' '+L[i].strip()
        if ';' in L[i]: break
    s=re.sub(r'/\*.*?\*/','',s)
    return re.sub(r'\s+',' ',s.split(';')[0]).strip()
CALL=re.compile(r'^(?P<l>[^=!<>]*(?:->|\.|\[|^\*)[^=!<>]*?)\s*=\s*(?P<cast>(?:\([\w\s]+\**\s*\)\s*)*)(?P<c>[A-Za-z_]\w*)\s*\((?P<a>.*)\)$')
seen=set();leaves=0;fn=collections.defaultdict(set);tot=collections.defaultdict(list);callees=collections.Counter();nos=0;gate=0
for u in d['units']:
    for f in u['functions']:
        if f['status']!='Unknown': continue
        k=(u['file'],f['function'])
        for g in f['diagnostics']:
            tot[k].append(g)
            if g['description']!=GATE: continue
            gate+=1
            s=stmt(g.get('origin'))
            if s is None: nos+=1; continue
            m=CALL.match(s)
            if m and m['c'] not in('sizeof','if','while','for','return'):
                leaves+=1; fn[k].add((g['origin'],s,m['c'])); callees[m['c']]+=1
sole={k:v for k,v in fn.items() if all(g['description']==GATE and any(o==g.get('origin') for o,_,_ in v) for g in tot[k])}
print('gate leaves',gate,'no source',nos,'| call-result store leaves',leaves,'functions',len(fn),'sole',len(sole))
for k,v in sorted(sole.items()):
    for o,s,c in sorted(v): print('SOLE',k[1],o,'|',s)
print(callees.most_common(70))
json.dump({f'{k[0]}::{k[1]}':sorted(v) for k,v in fn.items()},open(sys.argv[3],'w'),indent=1)
