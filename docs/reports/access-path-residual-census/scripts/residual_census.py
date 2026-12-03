#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card ACCESS-PATH-RESIDUAL-CENSUS: re-size the access-path residual families
on the current audit outputs, under corrected classifiers, and split every
leaf into deliberately refused / already closed / admissible by cause.

usage:
  residual_census.py extract REPORT.json|- UNITS_DIR --db COMPILE_DB [--db ...] --checkout ROOT [...] [--jobs N]
  residual_census.py classify REPORT.json OUT_DIR --route NAME --units UNITS_DIR --checkout ROOT [...]

`extract -` extracts every C unit of the databases under a checkout root.

`REPORT.json` is a `quirin-audit current` report (`resource-diagnostics.json`).
Nothing else of the run is read: the leaves are its Unknown rows'
diagnostics, keyed by the presented `file:line` (constraint 12a).

Transport (stage `extract`). The census-stream runner W46-ACCESS-PATH-CENSUS
read (`unit-<seq>.c` from the `indirect-census` build) belongs to the retired
compiler-example route, so each unit is given to Clang as its own build
records it: the compile-database command of the unit's file, with the output,
dependency and `-c` arguments removed and `-fsyntax-only -Wno-everything
-Xclang -ast-dump=json` added. The gateway's preprocessing keeps only the
flags it can argue leave the token stream unchanged (`CFrontendFlag`), so the
typed AST of the build command types the same text; its locations are the
original file's, which is exactly the presented coordinate of a leaf. The
construct walker is W46's own (`access_census.py`, imported unchanged from its
archive), with its line function reading the original file's offsets; a node
whose expansion location is not in the unit's main file binds to no line.

Join. A leaf `(file, function, line, family)` binds to that function's
constructs at that line of the matching kind, as W46 binds (`IND` and the
statement families to statements and `for` clauses, `COND` to the controlling
expression of its statement kind, `RET` to a `return`). Unbound leaves are
counted and listed, never classified.

Classifiers (stage `classify`), corrected as W44-CHAIN-CLASS-NOT-A-CHAIN asks:
* a declarator with an initializer is not a place: a declaration's leaf is
  classified by the access paths of its initializer, never by the declarator;
* a condition chain is one access path: `a->b && c->d` is two single paths.
A path's *shape* is `single` (one selection) or `chain` (two or more). A
leaf's class is its hardest path's (chain over single), and a leaf with no
typed access is `no-typed-access`.

The pre-correction reading (W43's place reader and W43-INDEX-TRAVERSAL's
condition class) is reproduced only to re-home its leaves: a declaration
whose initializer holds an access, or a condition holding two or more access
paths, was a `chain` there.
"""

import collections
import gzip
import hashlib
import importlib.util
import json
import multiprocessing
import os
import pathlib
import re
import shlex
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[3]
W46 = ROOT / "docs/reports/archive/waves-40-47/w46-access-path-census/scripts/access_census.py"
SCHEMA = "qcore.access-path-residual-census.v1"
CLANG = "/usr/lib/llvm-21/bin/clang"


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


w46 = _load("w46_access_census", W46)

FAMILY_IND = w46.FAMILY_IND
STORE_THROUGH = re.compile(r"store through `[^`]*` without an out-parameter contract")
STATEMENT_FAMILIES = {
    "unrecognized assignment destination": "unrecognized-destination",
    "unsupported assignment expression": "unsupported-assignment",
    "unmodeled increment or decrement expression": "increment",
}


def family(description):
    """(family, sub) for a leaf of the measured families, else (None, None)."""
    fam, sub = w46.family(description)
    if fam is not None:
        return fam, sub
    if description in STATEMENT_FAMILIES:
        return "STMT", STATEMENT_FAMILIES[description]
    if STORE_THROUGH.fullmatch(description):
        return "STMT", "store-through"
    return None, None


# ---------------------------------------------------------------------------
# Stage A: extract (the unit's typed AST -> W46 constructs, plus raw types)
# ---------------------------------------------------------------------------

def annotate_files(node, state):
    """Give every location dict its file as `_f`. Clang's JSON dumper prints a
    location's `file` only when it differs from the last one printed, in
    document order; this replays that order (key order is preserved)."""
    if isinstance(node, dict):
        if "offset" in node and ("col" in node or "tokLen" in node):
            if "file" in node:
                state[0] = node["file"]
            node["_f"] = state[0]
        for key, value in node.items():
            if key in ("includedFrom", "_f"):
                continue
            if isinstance(value, (dict, list)):
                annotate_files(value, state)
    elif isinstance(node, list):
        for value in node:
            annotate_files(value, state)


class Unit(w46.Unit):
    """W46's unit, reading lines from the original main file's offsets."""

    def __init__(self, text, main):
        super().__init__(text)
        self.main = main

    def _offset(self, loc):
        if not loc:
            return None
        if "offset" in loc:
            return loc["offset"] if loc.get("_f") == self.main else None
        expansion = loc.get("expansionLoc")
        if expansion and expansion.get("_f") == self.main:
            return expansion.get("offset")
        return None

    def line(self, node):
        offset = self._offset(node.get("range", {}).get("begin"))
        if offset is None:
            offset = self._offset(node.get("loc"))
        if offset is None:
            return None
        return w46.bisect.bisect_right(self.starts, offset)

    def end_line(self, node):
        offset = self._offset(node.get("range", {}).get("end"))
        if offset is None:
            return None
        return w46.bisect.bisect_right(self.starts, offset)


def raw_type(node):
    t = node.get("type") or {}
    return t.get("qualType") or "", t.get("desugaredQualType") or ""


def raw_chain(top):
    """Clang's own (sugared) spellings along a path, outermost step last:
    each selection's member type and its base's type, and the root's
    declared type. W46's path keeps only typedef-resolved text."""
    steps = []
    root = None
    current = top
    for _ in range(64):
        kind = current.get("kind")
        inner = w46.children(current)
        if kind == "MemberExpr":
            base = inner[0] if inner else {}
            steps.append({"op": "->" if current.get("isArrow") else ".", "member": current.get("name"),
                          "type": raw_type(current), "base": raw_type(base),
                          "field": current.get("referencedMemberDecl")})
            current = base
            continue
        if kind == "ArraySubscriptExpr" and len(inner) == 2:
            first, second = inner
            base = first if w46.Unit(b"").kind_of(raw_type(first)[1] or raw_type(first)[0])[0] == "pointer" else second
            steps.append({"op": "[]", "type": raw_type(current), "base": raw_type(base)})
            current = base
            continue
        if kind == "UnaryOperator" and current.get("opcode") == "*":
            steps.append({"op": "*", "type": raw_type(current), "base": raw_type(inner[0] if inner else {})})
            current = inner[0] if inner else {}
            continue
        if kind in ("ParenExpr", "ImplicitCastExpr", "CStyleCastExpr") or (
                kind == "UnaryOperator" and current.get("opcode") in ("&", "++", "--")):
            if not inner:
                break
            current = inner[0]
            continue
        if kind == "DeclRefExpr":
            ref = current.get("referencedDecl", {})
            root = {"name": ref.get("name"), "kind": ref.get("kind"), "id": ref.get("id"),
                    "type": (ref.get("type") or {}).get("qualType", "")}
        break
    steps.reverse()
    return {"steps": steps, "root": root}


_original_kind_of = w46.Unit.kind_of


def _kind_of(self, text):
    """W46's kind_of splits on whitespace, so Clang's `char *const` keeps
    `*const` as one word and reads as a scalar; separate a qualifier after a
    `*` first (a correction of W46's reader, not of its classes)."""
    return _original_kind_of(self, re.sub(r"\*(?=(?:const|volatile|restrict|__restrict|_Atomic)\b)", "* ", text))


w46.Unit.kind_of = _kind_of

_original_decompose = w46.Walker.decompose


def _decompose(self, top, ctx):
    path = _original_decompose(self, top, ctx)
    path["raw"] = raw_chain(top)
    path["in_declaration"] = "declaration" in ctx
    return path


w46.Walker.decompose = _decompose


def root_premises(unit, fn):
    """Per function: how often each name is declared (parameter or local),
    and which names are address-taken (`&NAME`). Rule 10t's tracked-root
    premise needs a pointer declared exactly once, never address-taken."""
    declared = collections.Counter()
    address = set()
    stack = [fn]
    while stack:
        node = stack.pop()
        kind = node.get("kind")
        if kind in ("ParmVarDecl", "VarDecl") and node.get("name"):
            declared[node["name"]] += 1
        if kind == "UnaryOperator" and node.get("opcode") == "&":
            name = w46.declref_name(w46.children(node)[0]) if w46.children(node) else None
            if name:
                address.add(name)
        stack.extend(w46.children(node))
    return {"declared": dict(declared), "address_taken": sorted(address)}


def compile_command(entry):
    args = entry.get("arguments") or shlex.split(entry["command"])
    out = []
    skip = False
    source = entry["file"]
    for arg in args[1:]:
        if skip:
            skip = False
            continue
        if arg in ("-o", "-MF", "-MT", "-MQ"):
            skip = True
            continue
        if arg in ("-c", "-MD", "-MMD") or arg.startswith("-Werror"):
            continue
        if not arg.startswith("-") and os.path.normpath(os.path.join(entry["directory"], arg)) == source:
            continue
        out.append(arg)
    return [CLANG, *out, "-fsyntax-only", "-Wno-everything", "-Xclang", "-ast-dump=json", source]


def extract_unit(arguments):
    file, entry, functions, out_path = arguments
    command = compile_command(entry)
    completed = subprocess.run(command, cwd=entry["directory"], capture_output=True)
    if completed.returncode != 0:
        return file, {"error": completed.stderr.decode(errors="replace")[:2000]}
    tu = json.loads(completed.stdout)
    del completed
    state = [None]
    annotate_files(tu, state)
    main = entry["file"]
    text = pathlib.Path(main).read_bytes()
    unit = Unit(text, main)
    w46.collect_tables(unit, tu)
    definitions = {}
    for decl in w46.children(tu):
        if decl.get("kind") != "FunctionDecl" or (functions is not None and decl.get("name") not in functions):
            continue
        if not any(c.get("kind") == "CompoundStmt" for c in w46.children(decl)):
            continue
        if decl.get("loc", {}).get("_f") != main and decl.get("loc", {}).get("expansionLoc", {}).get("_f") != main:
            continue
        definitions[decl["name"]] = {
            "line": unit.line(decl),
            "end": unit.end_line(decl),
            "premises": root_premises(unit, decl),
            "constructs": w46.function_constructs(unit, decl),
        }
    result = {"definitions": definitions, "typedefs": unit.typedefs}
    with gzip.open(out_path, "wt") as handle:
        json.dump(result, handle)
    return file, {"definitions": len(definitions)}


def load_report(path):
    opener = gzip.open if str(path).endswith(".gz") else open
    with opener(path, "rt") as handle:
        return json.load(handle)


def leaf_functions(report):
    """{unit file: {function names}} for Unknown rows with a measured leaf."""
    wanted = collections.defaultdict(set)
    for document in report["units"]:
        for function in document["functions"]:
            if function["status"] != "Unknown":
                continue
            if any(family(d["description"])[0] for d in function["diagnostics"]):
                wanted[document["file"]].add(function["function"])
    return wanted


def unit_path(document_file, checkout_roots):
    path = pathlib.Path(document_file)
    if path.is_absolute():
        return str(path)
    for root in checkout_roots:
        candidate = pathlib.Path(root) / path
        if candidate.exists():
            return str(candidate)
    return None


def extract(argv):
    report = load_report(argv[0]) if argv[0] != "-" else None
    out = pathlib.Path(argv[1])
    dbs = [argv[i + 1] for i, a in enumerate(argv) if a == "--db"]
    roots = [argv[i + 1] for i, a in enumerate(argv) if a == "--checkout"]
    jobs = int(argv[argv.index("--jobs") + 1]) if "--jobs" in argv else 6
    entries = {}
    for db in dbs:
        for entry in json.load(open(db)):
            path = entry["file"]
            if not os.path.isabs(path):
                path = os.path.normpath(os.path.join(entry["directory"], path))
                entry = dict(entry, file=path)
            entries.setdefault(path, entry)
    if report is not None:
        wanted = {unit_path(file, roots) or file: sorted(names)
                  for file, names in leaf_functions(report).items()}
    else:
        # Every C unit of the databases under a checkout root, every function.
        wanted = {path: None for path, entry in entries.items()
                  if path.endswith(".c") and any(path.startswith(str(root).rstrip("/") + "/") for root in roots)}
    (out / "units").mkdir(parents=True, exist_ok=True)
    tasks, missing = [], []
    index = {}
    for path, functions in sorted(wanted.items()):
        entry = entries.get(path)
        if entry is None:
            missing.append(path)
            continue

        target = out / "units" / (hashlib.sha256(path.encode()).hexdigest()[:16] + ".json.gz")
        index[path] = target.name
        if target.exists():
            continue
        tasks.append((path, entry, functions, str(target)))
    with multiprocessing.Pool(jobs) as pool:
        results = dict(pool.imap_unordered(extract_unit, tasks, chunksize=1))
    errors = {file: value["error"] for file, value in results.items() if "error" in value}
    for file in errors:
        index.pop(file, None)
    (out / "extract.json").write_text(json.dumps({
        "schema": SCHEMA, "units": index, "no_compile_command": missing, "clang_errors": errors,
    }, indent=1, sort_keys=True) + "\n")
    print(f"units {len(index)} extracted ({len(tasks)} this run); no compile command {len(missing)}; "
          f"clang errors {len(errors)}")
    return 0


# ---------------------------------------------------------------------------
# Stage B: classify
# ---------------------------------------------------------------------------

BUILTIN = {"signed", "unsigned", "short", "long", "char", "int", "float", "double", "_Bool", "bool",
           "__int128"}
ANON = re.compile(r"\((?:unnamed|anonymous)")
# W46's refusal causes, with the rule that refuses each on purpose.
DELIBERATE = [
    ("pointer-valued-store", "rule 10v (CG11): a pointer-valued store needs an identity-free value into an untracked owner"),
    ("union", "rule 10w: a pointer store through a union, a punning store, or a union outside the typed reach"),
    ("aggregate-value", "rule 11f: a pointer-bearing record copy refuses"),
    ("indirect-call", "rule 11p: a call through a member is an open candidate set"),
    ("call", "rule 10y / 10u: a call in the path is decided by the call's own route"),
    ("cast", "rule 10m: every cast but an implicit void * bit-cast refuses"),
    ("static-local", "rule 10t (constraint 10): a static or file-scope root outlives the call"),
    ("volatile-atomic", "rule 10t(1): a volatile or _Atomic base refuses"),
    ("statement-expression", "W46 keeps a statement expression refused"),
    ("pointer-arithmetic", "W43-INDEX-TRAVERSAL's route owns pointer arithmetic"),
    ("pointer-step", "W43-INDEX-TRAVERSAL's route owns pointer stepping"),
    ("pointer-field-step", "rule 10t: a pointer member stepped in place changes a link"),
    ("address-of-base", "W46 keeps an address-of base refused"),
    ("address-value", "rule 10n(1): an address is read only as a pointer-comparison operand or a Borrowed/data-tail actual"),
    ("bitfield", "rule 10w reads bit-fields; a bit-field outside it refuses"),
    ("incomplete-record", "a member selection needs a complete record"),
]
DELIBERATE_RULE = dict(DELIBERATE)
STRUCTURAL_RULE = {
    "global-root": "rule 10t / 12j: a file-scope root refuses (constraint 10)",
    "pointer-pointee": "rule 10t: a pointer loaded from an element or pointee of the root (`T **`) refuses",
    "deep-pointer-load": "rule 10t: a pointer loaded from a place deeper than `R->F` refuses on a root not proved never bound",
    "record-object-hop": "rule 10t: a record-object root with a hop refuses (12j reads `.`-only scalars)",
    "void-pointee": "rule 10m: a `void *` pointee is read only through a cast",
}
CLOSED_RULE = {
    "anonymous-enum-member": "rule 10n(3) (W47-ACCESS-PATH-POSITION-RESIDUALS): an inline anonymous enumeration member is a scalar",
    "enum-scalar": "W47-ACCESS-PATH-POSITIONS' enum arm (QCore.TypedAccessPathPositions): a declared `enum TAG` or enum typedef is a scalar",
    "decayed-scalar-array-member": "rule 35 (W48-BU-SINGLE-LEAF-BODIES): a decayed one-dimensional builtin-scalar array member at an admissible actual is `&PATH[0]`",
    "union-scalar-read": "rule 10w (CG13): a union member step reads a scalar neutrally",
}
ADMISSIBLE_NOTE = {
    "typedef-record-root": "a root declared through a typedef of a record (`T_t *r`): the lexical reader's `classify_specifiers` answers Opaque",
    "nested-aggregate-dot": "a `.` selection of an embedded record after the first selection, outside rule 10t's reach",
    "typedef-anonymous-aggregate": "a link through a typedef of an anonymous struct",
    "opaque-scalar-typedef": "a value whose desugared type is not a positively recognised builtin scalar, enumeration, pointer or record",
}


def words(text):
    return [w for w in re.findall(r"[A-Za-z_]\w*|\*|\[|\(", text) if w not in w46.QUALIFIERS]


def is_builtin_scalar(text):
    tokens = [w for w in text.split() if w not in ("const", "restrict")]
    return bool(tokens) and all(t in BUILTIN for t in tokens)


def typedef_name(text):
    """The typedef name a sugared spelling starts with, or None."""
    tokens = words(text)
    if not tokens or tokens[0] in ("struct", "union", "enum") or tokens[0] in BUILTIN or tokens[0] == "void":
        return None
    return tokens[0]


def path_facts(path, typedefs, premises):
    """The typed facts of one W46 path this census adds."""
    unit = w46.Unit(b"")
    unit.typedefs = typedefs
    steps = path["steps"]
    raw = path.get("raw") or {"steps": [], "root": None}
    facts = set()
    root = raw.get("root") or {}
    root_text = root.get("type", "")
    name = typedef_name(root_text)
    if name and name in typedefs:
        resolved_kind, resolved, _ = unit.kind_of(root_text)
        if resolved_kind == "pointer" and re.match(r"(struct|union) ", resolved):
            facts.add("typedef-record-root")
        elif resolved_kind == "record":
            facts.add("typedef-record-root")
    for index, step in enumerate(steps):
        if index >= 1 and step["op"] == ".":
            facts.add("dot-link")
    for step in raw["steps"]:
        base_q, base_d = step["base"]
        tname = typedef_name(base_q)
        if tname and ANON.search(base_d or unit.resolve(base_q)):
            facts.add("typedef-anonymous-aggregate")
        if step["op"] in ("*", "[]") and (base_d or base_q).replace(" ", "").startswith("void*"):
            facts.add("void-pointee")
    final_q, final_d = raw["steps"][-1]["type"] if raw["steps"] else ("", "")
    final = final_d or final_q
    if final.startswith("enum ") or final.startswith("const enum "):
        facts.add("anonymous-enum-member" if ANON.search(final) else "enum-scalar")
    if path["value"] == "scalar" and not is_builtin_scalar(final) and not final.split()[0:1] == ["enum"] \
            and "enum " not in final:
        resolved = unit.resolve(final)
        if not is_builtin_scalar(resolved):
            facts.add("opaque-scalar-typedef")
    if "union" in path["causes"] and path["value"] == "scalar" and path["access"] == "read":
        facts.add("union-scalar-read")
    if path["value"] == "address" and steps and steps[-1]["op"] in ("->", ".") and "[" in final:
        facts.add("decayed-array-member")
    # Hop structure (rule 10t's reach on a root not proved never bound):
    # hops at the root alone, or at the root and the direct member `R->F`.
    hops = [i for i, s in enumerate(steps)
            if s["op"] in ("->", "*") or (s["op"] == "[]" and s.get("through") == "pointer")]
    if hops and hops[0] != 0:
        facts.add("record-object-hop")
    elif len(hops) >= 2 and steps[hops[1] - 1]["op"] in ("*", "[]"):
        facts.add("pointer-pointee")
    elif steps and steps[-1]["op"] in ("*", "[]") and path["value"] == "pointer" and len(hops) == len(steps):
        facts.add("pointer-pointee")
    elif len(hops) > 2 or (len(hops) == 2 and not (hops[1] == 1 and steps[0]["op"] == "->")):
        facts.add("deep-pointer-load")
    if path["root_kind"] == "global":
        facts.add("global-root")
    rname = path.get("root")
    if path["root_kind"] in ("formal", "local") and rname:
        if premises["declared"].get(rname, 0) != 1:
            facts.add("root-declared-twice")
        if rname in premises["address_taken"]:
            facts.add("root-address-taken")
    return facts, hops


def classify_path(path, typedefs, premises, calls=()):
    """(group, cause, facts) for one path: group is `deliberate`, `closed`,
    `admissible` or `shape-admitted`."""
    facts, hops = path_facts(path, typedefs, premises)
    causes = set(path["causes"])
    if "union-scalar-read" in facts:
        causes.discard("union")
    for cause, _ in DELIBERATE:
        if cause in causes:
            return "deliberate", cause, facts
    for cause in causes:
        if cause.startswith("root:") or cause == "function-designator":
            return "deliberate", "literal-or-computed-root", facts
    for fact in ("global-root", "void-pointee", "pointer-pointee", "record-object-hop"):
        if fact in facts:
            return "deliberate", fact, facts
    dot = "dot-link" in facts
    if "deep-pointer-load" in facts:
        if dot:
            return "admissible", "nested-aggregate-dot", facts
        return "deliberate", "deep-pointer-load", facts
    for fact in ("typedef-anonymous-aggregate", "opaque-scalar-typedef"):
        if fact in facts:
            return "admissible", fact, facts
    if "typedef-record-root" in facts and len(path["steps"]) >= 2:
        return "admissible", "typedef-record-root", facts
    for fact in ("anonymous-enum-member", "enum-scalar", "union-scalar-read"):
        if fact in facts:
            return "closed", fact, facts
    if "decayed-array-member" in facts and path["call_argument"]:
        return "closed", "decayed-scalar-array-member", facts
    # The shape is one a landed route reads; what holds the leaf is a premise.
    if path["call_argument"] and path["value"] in ("pointer", "address"):
        return "shape-admitted", "pointer-actual", facts
    if path["access"] == "null-store":
        # Rule 10v admits a null store only into an untracked owner.
        return "shape-admitted", "null-store-owner-premise", facts
    if path["value"] == "address" and not path["call_argument"]:
        # Rule 10n(1) reads an address only as a pointer-comparison operand
        # or a Borrowed/data-tail actual.
        return "deliberate", "address-value", facts
    if calls:
        # The statement holds a call: the call's own route (its contract,
        # rule 12k's naming of an uncontracted callee) decides it.
        return "shape-admitted", "call-in-construct", facts
    if facts & {"root-declared-twice", "root-address-taken"}:
        return "shape-admitted", "root-premise", facts
    if path["value"] == "pointer" and path["access"] == "read":
        return "shape-admitted", "pointer-value-read", facts
    return "shape-admitted", "flow-premise", facts


PRECEDENCE = {"deliberate": 0, "admissible": 1, "shape-admitted": 2, "closed": 3}


def classify_leaf(constructs, fam, typedefs, premises):
    paths = [p for c in constructs for p in c["paths"]]
    decided = [(p, *classify_path(p, typedefs, premises, c["calls"])) for c in constructs for p in c["paths"]]
    shape = "no-typed-access"
    if paths:
        shape = "chain" if any(len(p["steps"]) >= 2 for p in paths) else "single"
    # Pre-correction class (to re-home W44-CHAIN-CLASS-NOT-A-CHAIN's leaves).
    old = shape
    declaration = any(p.get("in_declaration") for p in paths)
    if shape != "chain" and paths and (declaration or (fam == "COND" and len(paths) >= 2)):
        old = "chain"
    if not decided:
        return {"shape": shape, "old": old, "group": "no-typed-access", "cause": "no-typed-access",
                "paths": [], "facts": []}
    group = min((d[1] for d in decided), key=PRECEDENCE.get)
    causes = sorted({d[2] for d in decided if d[1] == group})
    facts = sorted(set().union(*(d[3] for d in decided)))
    position = sorted({("call-argument" if p["call_argument"] else
                        "condition" if fam == "COND" else "return" if fam == "RET" else "statement")
                       for p in paths})
    return {"shape": shape, "old": old, "group": group,
            "cause": causes[0] if len(causes) == 1 else "several:" + "+".join(causes),
            "causes": causes, "facts": facts, "position": position,
            "paths": [{"root": p["root"], "root_kind": p["root_kind"],
                       "steps": "".join((s["op"] if s["op"] != "[]" else "[]") + (s["member"] or "") for s in p["steps"]),
                       "value": p["value"], "access": p["access"], "group": g, "cause": c}
                      for p, g, c, _ in decided]}


def construct_matches(construct, fam, sub):
    if fam in ("IND", "STMT"):
        return construct["kind"] == "statement"
    return w46.construct_matches(construct, fam, sub)


def origin_line(leaf, source):
    """The presented original line of a leaf (`origin` = `FILE:LINE`, rule
    12a), when FILE is the unit's own source; the report's `line` is the
    internal preprocessed coordinate and is never used here."""
    origin = leaf.get("origin") or ""
    file, _, line = origin.rpartition(":")
    if not file or not line.isdigit() or not source.endswith("/" + file.lstrip("/")):
        return None
    return int(line)


def classify(argv):
    report = load_report(argv[0])
    out = pathlib.Path(argv[1])
    route = argv[argv.index("--route") + 1]
    roots = [argv[i + 1] for i, a in enumerate(argv) if a == "--checkout"]
    units = pathlib.Path(argv[argv.index("--units") + 1]) if "--units" in argv else out
    index = json.loads((units / "extract.json").read_text())
    rows = []
    unbound = collections.Counter()
    unbound_rows = []
    functions = {}
    for unit_index, document in enumerate(report["units"]):
        source = (document.get("compile_configuration") or {}).get("file") \
            or unit_path(document["file"], roots) or document["file"]
        name = index["units"].get(source)
        data = None
        if name:
            with gzip.open(units / "units" / name, "rt") as handle:
                data = json.load(handle)
        for function in document["functions"]:
            if function["status"] != "Unknown":
                continue
            key = (f"{document['file']}#{unit_index}", function["function"])
            leaves = [d for d in function["diagnostics"] if family(d["description"])[0]]
            functions[key] = {"diagnostics": len(function["diagnostics"]), "leaves": len(leaves),
                              "library": document.get("library")}
            if not leaves:
                continue
            definition = (data or {}).get("definitions", {}).get(function["function"])
            groups = collections.defaultdict(list)
            for leaf in leaves:
                fam, sub = family(leaf["description"])
                groups[(fam, sub if fam != "STMT" else None, origin_line(leaf, source))].append((sub, leaf))
            for (fam, sub, line), members in groups.items():
                if definition is None:
                    reason = "no-unit" if data is None else "no-definition"
                    unbound[reason] += len(members)
                    unbound_rows.append({"file": key[0], "function": key[1], "line": line, "family": fam,
                                         "reason": reason, "count": len(members)})
                    continue
                at_line = [c for c in definition["constructs"] if line is not None and line in c["lines"]]
                constructs = [c for c in at_line if construct_matches(c, fam, sub)]
                if not constructs and fam in ("IND", "STMT"):
                    constructs = ([c for c in at_line if c["kind"] == "return" and c["paths"]]
                                  or [c for c in at_line if c["kind"] == "condition" and c["paths"]]
                                  or [c for c in at_line if c["kind"] == "return"])
                if not constructs:
                    unbound["no-construct"] += len(members)
                    unbound_rows.append({"file": key[0], "function": key[1], "line": line, "family": fam,
                                         "reason": "no-construct", "count": len(members)})
                    continue
                decided = classify_leaf(constructs, fam, data.get("typedefs", {}), definition["premises"])
                for leaf_sub, leaf in members:
                    rows.append({"route": route, "file": key[0], "function": key[1], "line": line,
                                 "family": fam, "sub": leaf_sub, **decided})
    with gzip.open(out / "leaves.jsonl.gz", "wt") as handle:
        handle.write(json.dumps({"schema": SCHEMA, "route": route}) + "\n")
        for row in rows:
            handle.write(json.dumps(row, sort_keys=True) + "\n")
    summary = summarise(rows, functions, unbound)
    summary["route"] = route
    summary["unbound_rows"] = unbound_rows[:200]
    (out / "summary.json").write_text(json.dumps(summary, indent=1, sort_keys=True) + "\n")
    print(json.dumps({k: summary[k] for k in ("leaves", "unknown_functions", "unbound")}))
    return 0


ENTRIES = {
    "W43-INDIRECT-UNTYPED-SINGLE-ACCESS": lambda r: r["shape"] == "single",
    "W44-CHAIN-NESTED-AGGREGATE": lambda r: r["shape"] == "chain" and "dot-link" in r["facts"],
    "W44-CHAIN-TYPEDEF-ROOT": lambda r: r["shape"] == "chain" and "typedef-record-root" in r["facts"],
    "W44-CHAIN-CLASS-NOT-A-CHAIN": lambda r: r["old"] == "chain" and r["shape"] != "chain",
}


def summarise(rows, functions, unbound):
    by_function = collections.defaultdict(list)
    for row in rows:
        by_function[(row["file"], row["function"])].append(row)

    def sole(selector):
        """Unknown functions every one of whose diagnostics is a bound leaf
        the selector accepts."""
        hits = set()
        for key, leaves in by_function.items():
            if len(leaves) == functions[key]["diagnostics"] and all(selector(r) for r in leaves):
                hits.add(key)
        return hits

    def table(selector_rows, key):
        counter = collections.Counter()
        funcs = collections.defaultdict(set)
        for row in selector_rows:
            counter[key(row)] += 1
            funcs[key(row)].add((row["file"], row["function"]))
        return {k: {"leaves": n, "functions": len(funcs[k])} for k, n in counter.items()}

    result = {
        "schema": SCHEMA,
        "leaves": len(rows),
        "unknown_functions": len(functions),
        "functions_with_leaves": len(by_function),
        "unbound": dict(unbound),
        "by_family": table(rows, lambda r: r["family"] + (":" + r["sub"] if r["sub"] else "")),
        "by_shape": table(rows, lambda r: r["shape"]),
        "by_group": table(rows, lambda r: r["group"]),
        "by_group_cause": table(rows, lambda r: r["group"] + " / " + r["cause"]),
    }
    entries = {}
    for name, selector in ENTRIES.items():
        selected = [r for r in rows if selector(r)]
        keys = {(r["file"], r["function"]) for r in selected}
        entry = {
            "leaves": len(selected),
            "functions": len(keys),
            "family_sole": len(sole(lambda r, s=selector: s(r))),
            "by_family": table(selected, lambda r: r["family"]),
            "by_group": table(selected, lambda r: r["group"]),
            "by_group_cause": table(selected, lambda r: r["group"] + " / " + r["cause"]),
            "by_position": table(selected, lambda r: "+".join(r.get("position") or ["none"])),
            "facts": dict(collections.Counter(f for r in selected for f in r["facts"])),
        }
        if name == "W44-CHAIN-CLASS-NOT-A-CHAIN":
            entry["rehomed"] = table(selected, lambda r: r["shape"])
        entries[name] = entry
    result["entries"] = entries
    # Ranking of admissible causes: functions a cause alone blocks (every
    # diagnostic of the function is a leaf admissible by that one cause, or
    # already closed), then leaves.
    admissible = collections.Counter()
    admissible_functions = collections.defaultdict(set)
    for row in rows:
        if row["group"] != "admissible":
            continue
        for cause in row["causes"]:
            admissible[cause] += 1
            admissible_functions[cause].add((row["file"], row["function"]))
    ranking = []
    for cause in admissible:
        alone = sole(lambda r, c=cause: (r["group"] == "admissible" and r["causes"] == [c])
                     or r["group"] == "closed")
        ranking.append({"cause": cause, "sole_blocked": len(alone), "leaves": admissible[cause],
                        "functions": len(admissible_functions[cause]),
                        "sole_examples": sorted(f"{f}:{fn}" for f, fn in alone)[:12]})
    ranking.sort(key=lambda r: (-r["sole_blocked"], -r["leaves"], r["cause"]))
    result["ranking"] = ranking
    deliberate = collections.Counter(r["cause"] for r in rows if r["group"] == "deliberate")
    result["deliberate_sole"] = {
        cause: len(sole(lambda r, c=cause: r["group"] == "deliberate" and r["cause"] == c))
        for cause in deliberate}
    return result


def main():
    if len(sys.argv) < 4 or sys.argv[1] not in ("extract", "classify"):
        print(__doc__)
        return 2
    return extract(sys.argv[2:]) if sys.argv[1] == "extract" else classify(sys.argv[2:])


if __name__ == "__main__":
    sys.exit(main())
