import json,re,sys
from pathlib import Path
M=Path(sys.argv[1])
for r in sorted(M.glob('run-*-rdkafka_*-*')):
    n=r.name[4:]; u=n.split('-')[1]
    e=(r/'run.stderr').read_text(errors='replace')
    t=re.findall(r'under the loaded contracts: done \S+ \S*/'+u+r'\.c in ([\d.]+)s',e)
    L=[float(x.split()[1]) for x in (M/('load-'+n)).read_text().splitlines()] if (M/('load-'+n)).exists() else []
    s=json.loads((r/'slot.json').read_text())
    print(n,t,'load1 min/med/max',min(L),sorted(L)[len(L)//2],max(L),(r/'load.before').read_text()[:14],'->',(r/'load.after').read_text()[:14],{k:v for k,v in s.items() if re.search('rss|peak|exit|wall',k)}, {k:v for k,v in json.loads((r/'run.json').read_text()).items() if re.search('rss|exit|wall|elapsed',k)})
