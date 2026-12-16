import json, os, subprocess, sys
W = "/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-61"
old = f"{W}/private/measure/fq61/sides"
new = f"{W}/private/measure/fq61-serial"
for side in ("tip", "base"):
    for route in ("system", "slice"):
        inv = json.load(open(f"{old}/{side}/{route}/invocation.json"))
        sub = lambda s: s.replace(old, new)
        cmd = [sub(c) for c in inv["command"]]
        env = dict(os.environ)
        env.update({k: sub(v) for k, v in inv["environment"].items()})
        out = f"{new}/{side}/{route}"
        os.makedirs(out, exist_ok=True)
        wd = sub(inv["working_directory"]); os.makedirs(wd, exist_ok=True)
        json.dump({"command": cmd, "environment": inv["environment"]}, open(f"{out}/invocation.json", "w"), indent=1)
        with open(f"{out}/console.log", "w") as o, open(f"{out}/stderr.log", "w") as e:
            rc = subprocess.call(["sh", "/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh"] + cmd, env=env, cwd=wd, stdout=o, stderr=e)
        open(f"{out}/exit", "w").write(f"{rc}\n")
        print(side, route, rc, flush=True)
