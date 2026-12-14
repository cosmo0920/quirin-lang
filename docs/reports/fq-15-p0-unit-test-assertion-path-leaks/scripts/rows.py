import json,sys
def rows(p):
    d=json.load(open(p)); out={}
    for u in d['units']:
        f=u['file'].split('/')[-1]
        for fn in u['functions']:
            st=fn.get('status')
            diags=fn['diagnostics']
            out[(f,fn['function'])]=(st,sorted(json.dumps(x,sort_keys=True) for x in diags))
        for n in u.get('not_projected',[]): out[(f,n)]=('not_projected',[])
    return out,d['diagnostic_counts']
b,bc=rows('run-base/resource-diagnostics.json'); t,tc=rows('run-tip/resource-diagnostics.json')
from collections import Counter
print('base',Counter(v[0] for v in b.values()),bc); print('tip',Counter(v[0] for v in t.values()),tc)
for k in sorted(set(b)|set(t)):
    if b.get(k)!=t.get(k):
        bs,bd=b.get(k,(None,[])); ts,td=t.get(k,(None,[]))
        rem=[x for x in bd if x not in td]; add=[x for x in td if x not in bd]
        print(k, bs,'->',ts, '\n  -',rem,'\n  +',add)
for k in [('rdunittest_acknowledge.c','ut_case_acknowledge_accept'),('rdunittest_acknowledge.c','ut_case_acknowledge_multiple_partitions'),('rdkafka_sticky_assignor.c','ut_testSameSubscriptions'),('rdunittest_acknowledge.c','ut_ack_get_type')]:
    print(k,'BASE',b.get(k)); print(k,'TIP',t.get(k))
