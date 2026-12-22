"""Mutations of the cut handling, each run against the crate's tests (from the worktree root)."""
import subprocess
G='crates/qcore-c-gateway/src/condvar_census.rs';L='crates/qcore-c-gateway/src/condvar_census/lifecycle.rs';A='crates/quirin-source-analysis/src/lifecycle_census.rs'
M=[('close_run off',G,'        c5.close_run();\n',''),
('skipped callee not opened',G,'        self.skipped.insert(callee, reason);\n',''),
('recorded paths not marked',G,'                path.unresolved.extend(reasons.iter().cloned());\n                path\n','                path\n'),
('scope ends not opened',G,'            if start == root {\n','            if false && start == root {\n'),
('traced runs not marked',L,'                global.unresolved.extend(reasons.iter().cloned());\n                (global, value)\n','                (global, value)\n'),
('calls not opened',G,'                call.unresolved.extend(reasons.iter().cloned());\n','                let _ = call;\n'),
('undetermined ignored',A,'undetermined: !reading.unresolved.is_empty()','undetermined: false'),
('entry cut not marked',G,'            exit.unresolved.extend(c5.cut_reasons());\n','')]
for n,p,a,b in M:
    s=open(p).read(); assert a in s,(n); open(p,'w').write(s.replace(a,b))
    try:
        r=subprocess.run(['sh','/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh','python3','scripts/gate_slot.py','build','--','cargo','test','--no-fail-fast','-p','quirin-source-analysis'],capture_output=True,text=True)
        o=r.stdout+r.stderr
        print(n,'exit',r.returncode,sorted({l.split()[1] for l in o.splitlines() if l.startswith('test ') and l.endswith('FAILED')}),[l for l in o.splitlines() if l.startswith('error[')][:2],flush=True)
    finally: open(p,'w').write(s); assert open(p).read()==s
