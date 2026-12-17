import subprocess, sys, time, os
n=int(sys.argv[1]); reps=int(sys.argv[2]); binary=sys.argv[3]; warm=float(sys.argv[4])
spin=[subprocess.Popen(['sh','-c','while :; do :; done']) for _ in range(n)]
try:
    time.sleep(warm)
    for i in range(reps):
        load=open('/proc/loadavg').read().split()[0]
        r=subprocess.run([binary,'closed_input','--nocapture'],capture_output=True,text=True)
        lines=[l for l in (r.stdout+r.stderr).splitlines() if 'PROBE' in l or 'panicked' in l or 'test result' in l]
        print(f'rep={i} load1={load} exit={r.returncode}', *lines, sep='\n  ', flush=True)
finally:
    for p in spin: p.kill()
    for p in spin: p.wait()
