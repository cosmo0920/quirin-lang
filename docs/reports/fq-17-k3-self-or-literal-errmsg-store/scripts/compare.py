import re,sys,json
def parse(path):
    out={};cur=None
    for l in open(path):
        m=re.match(r'== (\S+) (\w+)',l)
        if m: cur=m.group(1); out[cur]={'status':m.group(2),'diags':[]}; continue
        if cur and l.startswith('   '): out[cur]['diags'].append(l.strip())
        if l.startswith('!!'): print(path,l)
    return out
res={}
for f in ['pb_decode','pb_encode']:
    b=parse(f'base-{f}.log'); t=parse(f'tip-{f}.log')
    from collections import Counter
    print(f, 'base',Counter(v['status'] for v in b.values()),'tip',Counter(v['status'] for v in t.values()))
    ret=lambda d:[x for x in d if 'return expression' in x]
    ind=lambda d:[x for x in d if 'indirect memory access' in x]
    rb=sum(len(ret(v['diags'])) for v in b.values()); rt=sum(len(ret(v['diags'])) for v in t.values())
    ib=sum(len(ind(v['diags'])) for v in b.values()); it=sum(len(ind(v['diags'])) for v in t.values())
    print('  RET leaves', rb,'->',rt,' IND leaves',ib,'->',it, ' total diags', sum(len(v['diags']) for v in b.values()),'->',sum(len(v['diags']) for v in t.values()))
    for n in sorted(set(b)|set(t)):
        bs=b.get(n,{}).get('status'); ts=t.get(n,{}).get('status')
        if bs!=ts: print('  MOVED',n,bs,'->',ts)
        bd=b.get(n,{}).get('diags',[]); td=t.get(n,{}).get('diags',[])
        if set(td)-set(bd): print('  NEW DIAG',n,sorted(set(td)-set(bd)))
    res[f]={n:{'base':b.get(n,{}).get('status'),'tip':t.get(n,{}).get('status'),'base_diagnostics':len(b.get(n,{}).get('diags',[])),'tip_diagnostics':len(t.get(n,{}).get('diags',[]))} for n in sorted(set(b)|set(t))}
json.dump(res,open('unit-reproduction.json','w'),indent=1,sort_keys=True)
