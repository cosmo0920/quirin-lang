#!/usr/bin/env python3
"""sel.py REPORT OUT.json : the non-Monkey units of a saved audit holding a row the access refusal alone blocks"""
import json,sys
M='indirect memory access is outside the resource projection'
r=json.load(open(sys.argv[1]));g={}
for u in r['units']:
    for f in u['functions']:
        d=f['diagnostics']
        if f['status']=='Unknown' and d and all(M in x['description'] for x in d) and u['library']!='monkey':
            lib,label=("fluent_bit","fluent-bit-chunk") if u['library']=="fluent-bit-chunk" else (u['library'],None)
            e=g.setdefault(lib,{"library":lib,"files":[]})
            if label: e["label"]=label
            if u['file'] not in e["files"]: e["files"].append(u['file'])
for e in g.values(): e["files"].sort()
json.dump({"schema_version":1,"name":"cg10-r5","description":"units holding a row blocked by the access refusal alone","groups":[g[k] for k in sorted(g)]},open(sys.argv[2],'w'),indent=1)
print({k:len(v['files']) for k,v in g.items()})
