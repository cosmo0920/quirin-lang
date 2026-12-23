import json,sys,collections,re
short=lambda n: re.sub(r'<.*','',n) if not n.startswith('{') else ''
n=0;c=collections.Counter()
for l in open(sys.argv[1]):
    for t in json.loads(l)['threads']:
        st=[short(x) for x in t['stack']]
        if 'build_function_cfg_unscoped' not in st: continue
        n+=1
        if 'closure_prepared' in st: c['*closure*']+=1; continue
        for x in set(st[:st.index('build_function_cfg_unscoped')]):
            if x: c[x]+=1
print(n)
for k,v in c.most_common(70): print(f'{v/n:6.1%} {k}')
