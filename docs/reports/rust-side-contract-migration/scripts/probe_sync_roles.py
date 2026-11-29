#!/usr/bin/env python3
"""probe_sync_roles.py TREE -- card RUST-SIDE-CONTRACT-MIGRATION's probe: do
the six libc thread-synchronization roles of the condvar census's Rust table
(`condvar_census::FLUENT_BIT_SYNC`: join, wait, timed_wait, signal,
cond_init, cond_destroy) agree with the `resource_thread_sync` declarations
of quirin-provider-libc's libc/pthread_sync.qv, name for name and at the
argument positions the census reads (the condvar or thread first, a wait's
mutex second)? Prints JSON; exits 0 on agreement, 1 otherwise."""
import json
import re
import sys
from pathlib import Path

ROLE_OF = {
    "join": "join",
    "cond_wait": "wait",
    "cond_timedwait": "timed_wait",
    "cond_signal": "signal",
    "cond_init": "cond_init",
    "cond_destroy": "cond_destroy",
}


def declared(tree: Path):
    text = (tree / "providers/quirin-provider-libc/contracts/libc/pthread_sync.qv").read_text()
    out = {}
    for m in re.finditer(r"extern fn (\w+)\(([^)]*)\)[^;]*?contract \{(.*?)\};", text, re.S):
        name, params, body = m.groups()
        clause = re.search(r"resource_thread_sync\(([^)]*)\)", body)
        if not clause:
            continue
        params = re.findall(r"(\w+)\s*:", params)
        args = [a.strip() for a in clause.group(1).split(",")]
        operation = args[-1]
        objects = [params.index(a) for a in args[:-1]]
        out.setdefault(ROLE_OF[operation], []).append({"function": name, "positions": objects})
    return out


def rust_table(tree: Path):
    text = (tree / "crates/qcore-c-gateway/src/condvar_census.rs").read_text()
    block = text[text.index("pub const FLUENT_BIT_SYNC"):]
    out = {}
    for role in ROLE_OF.values():
        m = re.search(rf"\n\s+{role}: \"(\w+)\",", block)
        out[role] = m.group(1) if m else None
    return out


def main() -> int:
    tree = Path(sys.argv[1])
    decl, table = declared(tree), rust_table(tree)
    expected = {"wait": [0, 1], "timed_wait": [0, 1]}
    rows, ok = [], True
    for role in ROLE_OF.values():
        entries = decl.get(role, [])
        agree = (
            len(entries) == 1
            and entries[0]["function"] == table[role]
            and entries[0]["positions"] == expected.get(role, [0])
        )
        ok &= agree
        rows.append({"role": role, "rust": table[role], "declared": entries, "agree": agree})
    print(json.dumps({"agree": ok, "roles": rows}, indent=1))
    return 0 if ok else 1


sys.exit(main())
