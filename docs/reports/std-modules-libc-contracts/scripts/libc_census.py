import re, glob, json, sys

root = sys.argv[1]
names = set(open(f"{root}/providers/quirin-provider-libc/libc-names.txt").read().split())
decl = set()
for f in glob.glob(f"{root}/providers/quirin-provider-libc/contracts/libc/*.qv"):
    decl |= set(re.findall(r"^extern fn (\w+)\(", open(f).read(), re.M))
srcs = sorted(glob.glob(f"{root}/crates/qcore-core/src/*c_emit.rs")) + [
    f"{root}/crates/qcore-core/src/io_emit.rs"
] + [
    f"{root}/crates/qcore-core/src/{h}"
    for h in ("qcore_socket_compat.h", "qcore_event_poll_compat.h", "c11_threads_compat.h")
]
used = {}
for s in srcs:
    for m in re.findall(r"\b([A-Za-z_]\w*)\s*\(", open(s).read()):
        if m in names:
            used.setdefault(m, set()).add(s.split("/")[-1])
out = {
    "used": len(used),
    "declared": sorted(k for k in used if k in decl),
    "undeclared": {k: sorted(v) for k, v in sorted(used.items()) if k not in decl},
}
print(json.dumps(out, indent=1))
