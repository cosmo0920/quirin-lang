import json,sys,collections,re
short=lambda n: re.sub(r'<.*','',n) if not n.startswith('{') else n[:40]
f=sys.argv[2:]; n=0
C={k:collections.Counter() for k in f}
for l in open(sys.argv[1]):
    for t in json.loads(l)['threads']:
        st=[short(x) for x in t['stack']]
        if not any('build_function_cfg' in x or 'analyze_translation_unit' in x for x in st): continue
        n+=1
        for k in f:
            if k in st:
                i=st.index(k); C[k][' < '.join(st[max(0,i-3):i][::-1]) or 'SELF']+=1
for k in f: print('==',k,f'{sum(C[k].values())/n:.1%}'); [print(f'  {c/n:6.1%} {x}') for x,c in C[k].most_common(16)]
