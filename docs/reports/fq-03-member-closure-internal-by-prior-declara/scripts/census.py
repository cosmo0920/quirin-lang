#!/usr/bin/env python3
"""Card MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION: linkage census.

For every unit of a compile database, dump Clang's (text) AST and replay the
two readings of rule 12n's ``MemberFacts::internal`` over it:

* base: a top-level function definition is internal when its own storage
  class is ``static``;
* tip: as ``decl_is_internal``, also when its ``previousDecl`` is a
  FunctionDecl (top-level or block-scope, source order) already known to be
  internal.

Prints JSON: units read, units refused by Clang, and every (unit, name) whose
reading differs, each with whether the unit names it other than as a direct
callee (a designator, which can be a 12n candidate) and whether a parameter is
a function or `void *` pointer (a formal 12n can follow into a member).  Only those definitions can move any 12n closure, Formal
scope or definition-identity candidate.

    census.py COMPILE_COMMANDS.json OUT.json [JOBS]
"""
import json
import re
import shlex
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

CLANG = "/usr/lib/llvm-21/bin/clang"
LINE = re.compile(r"^([| `]*)[|`]-(\w+) (0x[0-9a-f]+)(.*)$")


def argv(entry):
    args = shlex.split(entry["command"]) if "command" in entry else list(entry["arguments"])
    out = [CLANG]
    skip = False
    for arg in args[1:]:
        if skip:
            skip = False
            continue
        if arg == "-o":
            skip = True
            continue
        if arg == "-c" or arg.startswith("-W") or arg.startswith("-fcolor"):
            continue
        out.append(arg)
    return out + ["-fsyntax-only", "-w", "-fno-color-diagnostics", "-Xclang", "-ast-dump"]


def census(entry):
    proc = subprocess.Popen(argv(entry), cwd=entry["directory"], stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL, text=True, errors="replace")
    internal_ids = set()
    base, tip = set(), set()
    pending = None  # (depth, name, own_static, internal)
    address_taken = set()
    callback_params = {}  # name -> whether a parameter is a function or void pointer
    params_of = None  # (depth, name) of the top-level FunctionDecl being read
    last = [(None, -1, ""), (None, -1, "")]  # the two previous (kind, depth, rest)
    for line in proc.stdout:
        m = LINE.match(line)
        if not m:
            continue
        depth = len(m.group(1))
        kind, ident, rest = m.group(2), m.group(3), m.group(4)
        if kind == "DeclRefExpr" and " Function 0x" in rest:
            ref = rest.split(" Function 0x", 1)[1].split("'")[1]
            (k1, d1, r1), (k2, d2, _) = last[1], last[0]
            direct = (k1 == "ImplicitCastExpr" and d1 == depth - 2
                      and "<FunctionToPointerDecay>" in r1
                      and k2 == "CallExpr" and d2 == depth - 4)
            if not direct:
                address_taken.add(ref)
        last = [last[1], (kind, depth, rest)]
        if params_of and depth == params_of[0] + 2 and kind == "ParmVarDecl":
            types = rest.split("'", 1)[1] if "'" in rest else ""
            if "(*)" in types or "void *" in types:
                callback_params[params_of[1]] = True
            else:
                callback_params.setdefault(params_of[1], False)
        elif params_of and depth <= params_of[0]:
            params_of = None
        if pending and depth == pending[0] + 2 and kind == "CompoundStmt":
            _, name, own, internal = pending
            if own:
                base.add(name)
            if internal:
                tip.add(name)
            pending = None
        elif pending and depth <= pending[0]:
            pending = None
        if kind != "FunctionDecl":
            continue
        head = rest.split("<", 1)[0].split()
        prev = head[head.index("prev") + 1] if "prev" in head else None
        own = rest.rstrip().split("'")[-1].split()[:1] == ["static"]
        internal = own or (prev is not None and prev in internal_ids)
        if internal:
            internal_ids.add(ident)
        if depth == 0:
            name = rest.split("'")[0].split()[-1]
            pending = (depth, name, own, internal)
            params_of = (depth, name)
    code = proc.wait()
    moved = sorted(tip - base)
    detail = {n: {"address_taken": n in address_taken,
                  "function_or_void_pointer_parameter": callback_params.get(n, False)}
              for n in moved}
    return entry["file"], code, moved, sorted(base - tip), detail


def main():
    db = json.load(open(sys.argv[1]))
    jobs = int(sys.argv[3]) if len(sys.argv) > 3 else 8
    with ThreadPoolExecutor(jobs) as pool:
        rows = list(pool.map(census, db))
    result = {
        "schema": "fq-03-linkage-census/1",
        "compile_database": sys.argv[1],
        "units": len(rows),
        "clang_failed": sorted(r[0] for r in rows if r[1] != 0),
        "newly_internal": [{"unit": r[0], "names": r[4]} for r in rows if r[2]],
        "no_longer_internal": [{"unit": r[0], "names": r[3]} for r in rows if r[3]],
    }
    json.dump(result, open(sys.argv[2], "w"), indent=1, sort_keys=True)
    print(json.dumps({k: (len(v) if isinstance(v, list) else v) for k, v in result.items()}))


if __name__ == "__main__":
    main()
