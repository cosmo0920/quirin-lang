"""cmp.py BASE_RUN TIP_RUN BIN_BASE BIN_TIP: byte comparison of every report artifact and the console (run directory and binary name normalised)."""
import sys,hashlib,re
from pathlib import Path
a,b=Path(sys.argv[1]),Path(sys.argv[2]); ba,bb=sys.argv[3:5]
def norm(p,run,bn): return p.read_bytes().replace(run.name.encode(),b'RUN').replace(('quirin-audit-'+bn).encode(),b'BIN').replace(b'112753f1bc159be763f964e3808a1bf8d532fbd6',b'COMMIT').replace(b'2b46256a65efa9eb05c307df7afb5c867476bf4d',b'COMMIT')
for n in sorted(p.name for p in a.iterdir() if p.name.startswith('resource-diag') or p.name in('monkey-source.json','run.stdout')):
    x,y=(a/n).read_bytes(),(b/n).read_bytes()
    if x==y: print('IDENTICAL raw ',n,len(x),hashlib.sha256(x).hexdigest()[:16]); continue
    X,Y=norm(a/n,a,ba),norm(b/n,b,bb)
    if X==Y: print('IDENTICAL norm',n,len(X)); continue
    lx,ly=X.split(b'\n'),Y.split(b'\n'); d=[(i,p[:160],q[:160]) for i,(p,q) in enumerate(zip(lx,ly)) if p!=q]
    print('DIFFERS',n,len(lx),len(ly),len(d)); [print('   ',*t) for t in d[:8]]
