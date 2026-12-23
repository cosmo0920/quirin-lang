import json,sys,collections,re
def clean(n): 
    n=re.sub(r'::h[0-9a-f]{16}$','',n); n=re.sub(r'<impl [^>]*>','<impl>',n); return n
self_=collections.Counter(); incl=collections.Counter(); n=0
for l in open(sys.argv[1]):
    for t in json.loads(l)['threads']:
        st=[clean(x) for x in t['stack']]
        if not any('build_function_cfg' in x or 'analyze_translation_unit_under_holds' in x for x in st): continue
        n+=1; self_[st[0]]+=1
        q=[x for x in st if 'qcore' in x or 'legacy' in x]
        for x in set(st): incl[x]+=1
print('samples',n)
print('-- self'); [print(f'{c/n:6.1%} {k}') for k,c in self_.most_common(15)]
print('-- inclusive'); [print(f'{c/n:6.1%} {k}') for k,c in incl.most_common(int(sys.argv[2]) if len(sys.argv)>2 else 45)]
