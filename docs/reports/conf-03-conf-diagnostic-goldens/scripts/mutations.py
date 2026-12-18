import json,subprocess,sys,pathlib
W=pathlib.Path('.')
G=W/'compiler/tests/fixtures/diagnostic_goldens/goldens.json'
L=W/'proof/QCore/DiagnosticOwnership.lean'
S=W/'docs/QCORE_SPEC_r0_3.md'
def run(tag):
    r=subprocess.run(['cargo','test','-q','-p','qcore-compiler','--test','diagnostic_goldens'],capture_output=True,text=True)
    out=r.stdout+r.stderr
    (W/f'private/conf-03-mutations/{tag}.log').write_text(out)
    return r.returncode
def mutate(path,fn,tag):
    orig=path.read_bytes()
    try:
        path.write_bytes(fn(orig.decode()).encode())
        rc=run(tag)
    finally:
        path.write_bytes(orig)
    assert path.read_bytes()==orig
    print(tag,'exit',rc,'REJECTED' if rc!=0 else 'ACCEPTED')
def col(t):
    m=json.loads(t); m['cases'][0]['expected'][0]['column']+=1; return json.dumps(m,ensure_ascii=False)
def msg(t):
    m=json.loads(t); m['cases'][5]['expected'][0]['message']+=' '; return json.dumps(m,ensure_ascii=False)
def route(t):
    m=json.loads(t); m['cases'][7]['route']='source.std-io.v1' if m['cases'][7]['route']!='source.std-io.v1' else 'source.http.v1'; return json.dumps(m,ensure_ascii=False)
def both(t):
    m=json.loads(t); m['not_golden']['Q500']={'class':'open','reason':'x'}; return json.dumps(m,ensure_ascii=False)
def drop_exempt(t):
    m=json.loads(t); del m['not_golden']['Q001']; return json.dumps(m,ensure_ascii=False)
def drop_v03(t):
    m=json.loads(t); m['cases']=[c for c in m['cases'] if c['id']!='V03-Q500-3-t17']; return json.dumps(m,ensure_ascii=False)
mutate(G,col,'m1-column'); mutate(G,msg,'m2-message'); mutate(G,route,'m3-route'); mutate(G,both,'m4-golden-and-exempt'); mutate(G,drop_exempt,'m5-unaccounted-code'); mutate(G,drop_v03,'m6-v03-row-missing')
mutate(L,lambda t:t.replace('⟨.ownership, 103, 103⟩','⟨.usage, 103, 103⟩'),'m7-lean-owner')
mutate(L,lambda t:t.replace('⟨.pluginVerification, 700, 703⟩','⟨.pluginVerification, 700, 704⟩'),'m8-lean-extra-code')
mutate(S,lambda t:t.replace('| `Q700`–`Q703` |','| `Q700`–`Q704` |',1),'m9-spec-unemitted-code')
mutate(S,lambda t:t.replace('| `Q500` | `CEmission`','| `Q501` | `CEmission`',1),'m10-spec-drops-emitted-code')
mutate(G,lambda t:t.replace('"routes_not_golden": {}','"routes_not_golden": {"source.rc.v1": "x"}'),'m11-route-both')
