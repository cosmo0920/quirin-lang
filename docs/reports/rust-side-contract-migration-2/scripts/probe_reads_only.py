#!/usr/bin/env python3
"""probe_reads_only.py TREE -- card RUST-SIDE-CONTRACT-MIGRATION phase 2's probe.

For each C library name of rule 48's `list_length_bound::READ_ONLY_LIBRARY`
(the compiler builtin `__builtin_expect` excluded: it is no libc name and
stays with RSCM-VALUE-IDENTITY-BUILTINS), report where the providers declare
it: the declaring crate and module, whether every pointer parameter is
`ptr<const, ...>`, and whether every clause is custody-only
(`resource_borrowed`, `resource_return_none`). Then report whether any
provider module already states a frame-effect fact (`object_writes`).

The table is read from the Rust source itself, so the probe runs at base.
Exit 0 when every name is a libc name (quirin-provider-libc's
libc-names.txt, so rule 10j places its facts there), no provider module
states the fact yet, and every resource declaration found is in
quirin-provider-libc with only const pointer parameters and custody-only
clauses (a name may have none); 1 otherwise.
"""
import json
import re
import sys
from pathlib import Path

tree = Path(sys.argv[1])
source = (tree / "crates/qcore-c-gateway/src/list_length_bound.rs").read_text()
table = re.search(r"READ_ONLY_LIBRARY: &\[&str\] = &\[(.*?)\];", source, re.S)
names = re.findall(r'"([^"]+)"', table.group(1)) if table else []
libc_names = sorted(n for n in names if not n.startswith("__builtin_"))

DECL = re.compile(r"extern\s+fn\s+(\w+)\s*\((.*?)\)\s*->\s*([^\n]+?)\s*\ncontract\s*\{(.*?)\};", re.S)


def strip(text):
    return re.sub(r"//[^\n]*", "", text)


found = {name: [] for name in libc_names}
effect_modules = []
for path in sorted((tree / "providers").glob("*/contracts/**/*.qv")):
    text = strip(path.read_text())
    crate = path.relative_to(tree / "providers").parts[0]
    module = str(path.relative_to(tree / "providers" / crate / "contracts"))
    if "object_writes" in text:
        effect_modules.append(f"{crate}/{module}")
    for name, params, result, body in DECL.findall(text):
        if name not in found:
            continue
        pointers = re.findall(r"ptr<\s*(\w+)", params)
        clauses = [c.strip() for c in body.split(";") if c.strip()]
        custody = [c for c in clauses if c.startswith("ensures")]
        found[name].append({
            "crate": crate,
            "module": module,
            "pointer_parameters": len(pointers),
            "all_pointers_const": all(p == "const" for p in pointers),
            "result": result.strip(),
            "custody_only": all(
                re.match(r"ensures normal resource_(borrowed\(\w+\)|return_none\(\))$", c)
                for c in custody),
        })

listed = {line.strip() for line in
          (tree / "providers/quirin-provider-libc/libc-names.txt").read_text().splitlines()
          if line.strip() and not line.startswith("#")}
undeclared = sorted(name for name, rows in found.items() if not rows)
ok = bool(libc_names) and not effect_modules and all(n in listed for n in libc_names) and all(
    row["crate"] == "quirin-provider-libc" and row["all_pointers_const"] and row["custody_only"]
    for rows in found.values() for row in rows)
print(json.dumps({
    "schema": "rscm2-probe-reads-only/1",
    "table": names,
    "libc_names": libc_names,
    "declarations": found,
    "modules_stating_object_writes": effect_modules,
    "not_in_libc_names": sorted(n for n in libc_names if n not in listed),
    "without_resource_declaration": undeclared,
    "ok": ok,
}, indent=1, sort_keys=True))
sys.exit(0 if ok else 1)
