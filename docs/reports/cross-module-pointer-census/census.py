#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card CROSS-MODULE-POINTER-CENSUS: the undefined symbols of the linked
Fluent Bit executable's units, and the places through which a pointer crosses
its translation units. Reads sources and existing audit rows; decides nothing.

usage:
  census.py extract PREPARED OUT [--jobs N]
  census.py analyse PREPARED OUT --audit resource-diagnostics.json
  census.py sample  PREPARED OUT --seed N --per-kind N
  census.py recall  PREPARED OUT

PREPARED is a `quirin-audit prepare` output. `extract` closes the link of
fluent-bit-bin over CMake's link.txt files, compiles each C object of it into
OUT/obj (its own build command, for llvm-nm) and reduces Clang's JSON AST of
each unit to OUT/facts. `analyse` joins them. See the README for the method,
the definitions and what this cannot see.
"""
import argparse
import collections
import gzip
import hashlib
import json
import multiprocessing
import os
import pathlib
import random
import re
import shlex
import subprocess
import sys

BIN = "/usr/lib/llvm-21/bin/"
SCHEMA = "qcore.cross-module-pointer-census.v1"
# External deallocators: (name, parameter). Everything else that releases is
# derived from these through the linked program's own bodies.
SEEDS = {(n, 0) for n in (
    "free cfree realloc reallocarray fclose pclose closedir freeaddrinfo freeifaddrs globfree regfree dlclose "
    "munmap SSL_free SSL_CTX_free X509_free EVP_PKEY_free EVP_MD_CTX_free EVP_CIPHER_CTX_free BIO_free "
    "BIO_free_all RSA_free HMAC_CTX_free curl_easy_cleanup curl_slist_free_all sd_journal_close "
    "yaml_parser_delete yaml_event_delete "
    # defined in the program, but releasing through a function pointer
    "sqlite3_free ares_free").split()}
NOT_REGISTRARS = {"qsort", "bsearch", "qsort_r", "lfind", "lsearch"}
LINKS = {"next", "prev", "tqe_next", "tqe_prev", "tqh_first", "tqh_last", "le_next", "le_prev", "lh_first",
         "stqe_next", "stqh_first", "stqh_last", "rb_left", "rb_right", "rb_parent", "rbt_root"}


# --------------------------------------------------------------- link closure

def link_units(prepared):
    build = prepared / "fluent-bit-clang-production"
    archives = {}
    for path in sorted(build.rglob("link.txt")):
        cwd = path.parents[2]
        for line in path.read_text().splitlines():
            words = shlex.split(line)
            if words and words[0].endswith("llvm-ar") and "qc" in words[1]:
                archives[os.path.normpath(cwd / words[2])] = [os.path.normpath(cwd / w) for w in words[3:]]
    cwd = build / "src"
    objects, missing = [], []
    for word in shlex.split((cwd / "CMakeFiles/fluent-bit-bin.dir/link.txt").read_text()):
        path = os.path.normpath(cwd / word)
        if word.endswith(".o"):
            objects.append(path)
        elif word.endswith(".a"):
            if path in archives:
                objects += archives[path]
            else:
                missing.append(word)
    database = {}
    for entry in json.loads((build / "compile_commands.json").read_text()):
        if entry.get("output"):
            database[os.path.normpath(build / entry["output"])] = entry
    units, other = {}, []
    for item in dict.fromkeys(objects):
        entry = database.get(item)
        if entry and entry["file"].endswith(".c"):
            units[item] = entry
        else:
            other.append(item)
    return units, sorted(set(missing)), other


def arguments(entry):
    out, skip = [], False
    for word in shlex.split(entry["command"])[1:]:
        if skip:
            skip = False
        elif word in ("-o", "-MF", "-MT", "-MQ"):
            skip = True
        elif word not in ("-c", "-MD", "-MMD") and word != entry["file"]:
            out.append(word)
    return out


# ------------------------------------------------------------ one unit's facts

def kids(node):
    return [n for n in node.get("inner", ()) if isinstance(n, dict)]


def canonical(node):
    kind = node.get("type") or {}
    return kind.get("desugaredQualType") or kind.get("qualType") or ""


def pointer_kind(text):
    """data / function pointer, or an array of either; None otherwise."""
    text = re.sub(r"\b(const|volatile|restrict|__restrict|_Atomic)\b", "", text).strip()
    if re.search(r"\(\*[^()]*\)\s*\(", text):
        return "function"
    text = re.sub(r"(\s*\[\d*\])+$", "", text).strip()
    return "data" if text.endswith("*") else None


class Unit:
    def __init__(self, tree, main, root):
        self.main, self.root = main, root
        self.file, self.lineno = None, 0
        self.fields, self.records, self.by_type = {}, {}, {}
        self.vars, self.functions = {}, {}
        self.globals, self.out = {}, []
        self.locate(tree)
        self.tables(tree, [])
        for node in kids(tree):
            if node.get("kind") == "FunctionDecl":
                self.function(node)
            elif node.get("kind") == "VarDecl" and node.get("init"):
                self.file_scope(node)

    def locate(self, tree):
        """Clang prints a location's file and line only when they change."""
        stack = [tree]
        while stack:
            node = stack.pop()
            if isinstance(node, list):
                stack.extend(n for n in reversed(node) if isinstance(n, (dict, list)))
                continue
            if "offset" in node and "col" in node:
                self.file = node.get("file", self.file)
                self.lineno = node.get("line", self.lineno)
                node["_f"], node["_l"] = self.file, self.lineno
            stack.extend(v for k, v in reversed(list(node.items()))
                         if k != "includedFrom" and isinstance(v, (dict, list)))

    def at(self, loc):
        loc = (loc or {}).get("expansionLoc", loc or {})
        return loc.get("_f"), loc.get("_l")

    def lines(self, node):
        span = node.get("range", {})
        return self.at(span.get("begin"))[1], self.at(span.get("end"))[1]

    def rel(self, name):
        name = os.path.normpath(name) if name else name      # one header, however the include spells it
        for base in self.root:
            if name and name.startswith(base + "/"):
                return name[len(base) + 1:]
        return name

    def tables(self, node, path):
        for child in kids(node):
            kind = child.get("kind")
            if kind == "RecordDecl" and child.get("completeDefinition"):
                file, line = self.at(child.get("loc"))
                col = child.get("loc", {}).get("expansionLoc", child.get("loc", {})).get("col")
                name = child.get("name") or ""
                record = {"name": name, "where": f"{self.rel(file)}:{line}" + ("" if name else f":{col}"),
                          "union": child.get("tagUsed") == "union", "fields": []}
                self.records[child["id"]] = record
                if name:
                    self.by_type[f"{child['tagUsed']} {name}"] = record
                for field in kids(child):
                    if field.get("kind") == "FieldDecl":
                        info = (record, field.get("name") or "", pointer_kind(canonical(field)), canonical(field))
                        self.fields[field["id"]] = info
                        record["fields"].append(info)
                self.tables(child, path)
            elif kind == "TypedefDecl":
                target = [n for n in walk(child) if n.get("decl", {}).get("kind") == "RecordDecl"]
                if target and target[0]["decl"]["id"] in self.records:
                    record = self.records[target[0]["decl"]["id"]]
                    if "*" not in canonical(child):
                        record["name"] = record["name"] or child["name"]
                        self.by_type[child["name"]] = record
            elif kind == "VarDecl":
                self.vars[child["id"]] = child
                static = child.get("storageClass") == "static"
                if not static:
                    row = self.globals.setdefault(child["name"], {"type": canonical(child), "defined": False})
                    if child.get("storageClass") != "extern" or child.get("init"):
                        row["defined"] = True
            elif kind == "FunctionDecl":
                self.functions[child["id"]] = child
                if child.get("storageClass") == "static":
                    self.functions.setdefault("static:" + child["name"], child)

    # -- values ------------------------------------------------------------

    def place(self, node):
        """The pointer-valued field or external global a (stripped) lvalue names."""
        while node.get("kind") == "ParenExpr":
            node = kids(node)[0]
        if node.get("kind") == "ArraySubscriptExpr":
            base = strip(kids(node)[0])
            found = self.place(base)
            return found if found and re.search(r"\[\d*\]$", found[3]) else None
        if node.get("kind") == "MemberExpr":
            info = self.fields.get(node.get("referencedMemberDecl"))
            if not info or not info[2]:
                return None
            record, name, kind, text = info
            return ("field", f"{record['name'] or '<anonymous>'}.{name}@{record['where']}", kind, text,
                    "union" if record["union"] else "")
        if node.get("kind") == "DeclRefExpr":
            ref = node.get("referencedDecl", {})
            decl = self.vars.get(ref.get("id"))
            if decl is None and ref.get("kind") == "VarDecl" and ref.get("name") in self.globals \
                    and ref.get("id") not in self.locals:
                return None
            if decl is not None and decl.get("storageClass") != "static":
                kind = pointer_kind(canonical(decl))
                return ("global", decl["name"], kind, canonical(decl), "") if kind else None
        return None

    def origins(self, node, depth=0):
        """Where a pointer value may come from, flow-insensitively."""
        if depth > 12:
            return set()
        kind, inner = node.get("kind"), kids(node)
        if kind == "ConditionalOperator":
            return self.origins(inner[1], depth + 1) | self.origins(inner[2], depth + 1)
        if kind == "BinaryOperator":
            op = node.get("opcode")
            if op in (",", "="):
                return self.origins(inner[1], depth + 1)
            if op in ("+", "-") and "*" in canonical(node):
                return set().union(*(self.origins(n, depth + 1) for n in inner if "*" in canonical(n)
                                     or "[" in canonical(n)), set())
            return set()
        if kind == "StmtExpr":
            body = kids(inner[0]) if inner else []
            return self.origins(body[-1], depth + 1) if body else set()
        if kind == "UnaryOperator" and node.get("opcode") == "&":
            target = strip(inner[0])
            found = self.place(target)
            if found:
                return {("&place", found[0], found[1])}
            if target.get("kind") == "DeclRefExpr":
                ref = target.get("referencedDecl", {})
                if ref.get("kind") == "FunctionDecl":
                    return {("fn", self.fname(ref))}
                return {("&local", ref.get("id"))} if ref.get("id") in self.locals else {("&global", ref.get("name"))}
            return {("&other",)}
        if kind == "UnaryOperator" and node.get("opcode") in ("*", "++", "--") or kind == "ArraySubscriptExpr":
            found = self.place(node)
            return {("place", found[0], found[1])} if found else set()
        if kind in ("ImplicitCastExpr", "CStyleCastExpr", "ParenExpr", "ConstantExpr"):
            if node.get("castKind") == "NullToPointer":
                return {("null",)}
            return self.origins(inner[0], depth + 1) if inner else set()
        if kind == "CallExpr":
            return {("call", self.callee(node)[0] or "?")}
        if kind == "DeclRefExpr":
            ref = node.get("referencedDecl", {})
            if ref.get("kind") == "FunctionDecl":
                return {("fn", self.fname(ref))}
            if ref.get("id") in self.params:
                return {("param", self.params[ref["id"]])}
            if ref.get("id") in self.locals:
                return {("local", ref["id"])}
        found = self.place(node)
        return {("place", found[0], found[1])} if found else set()

    def fname(self, ref):
        static = "static:" + (ref.get("name") or "") in self.functions
        return ("static:" + self.rel(self.main) + "::" if static else "") + (ref.get("name") or "?")

    def callee(self, node):
        inner = kids(node)
        target = strip(inner[0]) if inner else {}
        if target.get("kind") == "UnaryOperator":
            target = strip(kids(target)[0])
        ref = target.get("referencedDecl", {}) if target.get("kind") == "DeclRefExpr" else {}
        if ref.get("kind") == "FunctionDecl":
            return self.fname(ref), inner[1:]
        return None, inner[1:]

    # -- walks ---------------------------------------------------------------

    def file_scope(self, node):
        self.locals, self.params = {}, {}
        self.row = {"name": "<file scope>", "static": True, "header": None, "events": [], "calls": [],
                    "aliases": {}, "derefs": [], "indirect": 0, "record_copies": 0, "params": [],
                    "assigned": [], "path": None}
        file, line = self.at(node.get("loc"))
        if file != self.main:
            return
        for child in kids(node):
            self.visit(child, None, (line, self.lines(node)[1]))
        if node.get("storageClass") != "static" and pointer_kind(canonical(node)):
            values = set().union(*(self.origins(c) for c in kids(node)), set())
            self.event("clear" if values == {("null",)} else "store",
                       ("global", node["name"], pointer_kind(canonical(node)), canonical(node), ""), line, (line, line))
        self.out.append(self.row)

    def function(self, node):
        body = [n for n in kids(node) if n.get("kind") == "CompoundStmt"]
        file, line = self.at(node.get("loc"))
        if not body or not file or file.startswith("/usr/"):
            return
        params = [n for n in kids(node) if n.get("kind") == "ParmVarDecl"]
        self.params = {p["id"]: i for i, p in enumerate(params)}
        self.locals = {n["id"]: n.get("name") for n in walk(body[0]) if n.get("kind") == "VarDecl"
                       and n.get("storageClass") != "extern"}
        static = node.get("storageClass") == "static" or "static:" + node["name"] in self.functions
        header = file != self.main and file.endswith(".h")   # an included .c is still this unit's own text
        self.row = {"name": node["name"], "static": static, "assigned": [],
                    "header": self.rel(file) if header else None,
                    "path": None if file == self.main else self.rel(file), "line": line, "events": [], "calls": [],
                    "aliases": {}, "derefs": [], "indirect": 0, "record_copies": 0,
                    "params": [canonical(p) for p in params], "names": {}}
        self.visit(body[0], None, (line, line))
        self.row["names"] = {k: v for k, v in self.locals.items() if k in self.row["aliases"]}
        self.out.append(self.row)

    def event(self, what, place, line, span, extra=None):
        self.row["events"].append([what, *place[:3], place[4], line, span[0], span[1], extra])

    def alias(self, ident, values):
        kept = [list(v) for v in values if v != ("null",)]
        if not values:
            kept = [["other"]]              # a source this reader does not name
        known = self.row["aliases"].setdefault(ident, [])
        known += [v for v in kept if v not in known]

    def visit(self, node, parent, span):
        kind, inner = node.get("kind"), kids(node)
        begin, end = self.lines(node)
        if kind == "UnaryExprOrTypeTraitExpr":
            return
        if parent in ("CompoundStmt", "CaseStmt", "DefaultStmt", "LabelStmt", "IfStmt", "ForStmt", "WhileStmt",
                      "DoStmt", "SwitchStmt") and begin:
            span = (begin, end or begin)
        if kind == "VarDecl":
            if inner and pointer_kind(canonical(node)):
                self.alias(node["id"], self.origins(inner[-1]))
        if kind == "BinaryOperator" and node.get("opcode") == "=":
            self.assignment(inner[0], inner[1], begin, span)
            target = strip_parens(inner[0])
            if self.place(target):
                for child in kids(target):
                    self.visit(child, kind, span)
                return self.visit(inner[1], kind, span)
            if canonical(node).startswith(("struct ", "union ")) and not pointer_kind(canonical(node)):
                self.row["record_copies"] += 1
        if kind == "CallExpr":
            self.call(node, begin, span)
        if kind == "InitListExpr":
            self.initialiser(node, begin or span[0], span)
        if kind == "UnaryOperator" and node.get("opcode") == "&":
            found = self.place(strip_parens(inner[0]))
            if found:
                self.event("address", found, begin, span)
                for child in kids(strip_parens(inner[0])):
                    self.visit(child, kind, span)
                return
        if kind == "UnaryOperator" and node.get("opcode") in ("++", "--"):
            found = self.place(strip_parens(inner[0]))
            if found:
                self.event("store", found, begin, span)
        if kind in ("MemberExpr", "DeclRefExpr", "ArraySubscriptExpr"):
            found = self.place(node)
            if found:
                self.event("read", found, begin, span)
                if kind == "ArraySubscriptExpr":       # one event for x->f[i]
                    base = strip(inner[0])
                    for child in kids(base) + inner[1:]:
                        self.visit(child, kind, span)
                    return
        for child in inner:
            self.visit(child, kind, span)

    def assignment(self, left, right, line, span):
        left = strip_parens(left)
        found, values = self.place(left), self.origins(right)
        if found:
            what = "clear" if values == {("null",)} else "store"
            return self.event(what, found, line, span, [list(v) for v in values])
        if left.get("kind") == "DeclRefExpr":
            ident = left.get("referencedDecl", {}).get("id")
            if ident in self.locals and pointer_kind(canonical(left)):
                self.alias(ident, values)
            elif ident in self.params and values != {("null",)} and self.params[ident] not in self.row["assigned"]:
                self.row["assigned"].append(self.params[ident])
        deref = left.get("kind") == "UnaryOperator" and left.get("opcode") == "*"
        zero = left.get("kind") == "ArraySubscriptExpr" and strip(kids(left)[1]).get("value") == "0"
        if (deref or zero) and pointer_kind(canonical(left)):
            for value in self.origins(kids(left)[0]):
                if value[0] == "param":
                    self.row["derefs"].append([value[1], "clear" if values == {("null",)} else "store", line])

    def call(self, node, line, span):
        name, args = self.callee(node)
        if name is None:
            self.row["indirect"] += 1
        rows = []
        for arg in args:
            text = canonical(arg)
            useful = pointer_kind(text) or "[" in text
            values = [list(v) for v in self.origins(arg)] if useful else []
            kind = pointer_kind(text)
            rows.append([re.sub(r"\bconst\b", "", text).strip() == "void *", kind, values])
        self.row["calls"].append([name, line, span[0], span[1], rows])

    def initialiser(self, node, line, span):
        record = self.by_type.get(re.sub(r"\b(const|volatile)\b", "", canonical(node)).strip())
        if not record:
            return
        for (rec, name, kind, text), value in zip(record["fields"], kids(node)):
            if kind and value.get("kind") != "ImplicitValueInitExpr":
                values = self.origins(value)
                if values != {("null",)}:
                    self.event("store", ("field", f"{rec['name'] or '<anonymous>'}.{name}@{rec['where']}", kind, text,
                                         "union" if rec["union"] else ""), line, span, [list(v) for v in values])


def walk(node):
    stack = [node]
    while stack:
        current = stack.pop()
        yield current
        stack.extend(reversed(kids(current)))


def strip_parens(node):
    while node.get("kind") == "ParenExpr" and kids(node):
        node = kids(node)[0]
    return node


def strip(node):
    while node.get("kind") in ("ParenExpr", "ImplicitCastExpr", "CStyleCastExpr", "ConstantExpr") and kids(node):
        node = kids(node)[0]
    return node


def extract_unit(job):
    obj, entry, out, roots = job
    sys.setrecursionlimit(20000)
    key = hashlib.sha256(obj.encode()).hexdigest()[:16]
    base, words = pathlib.Path(out), arguments(entry)
    target = base / "obj" / f"{key}.o"
    done = subprocess.run([BIN + "clang", *words, "-w", "-c", entry["file"], "-o", str(target)],
                          cwd=entry["directory"], capture_output=True, text=True)
    if done.returncode:
        return obj, "compile: " + done.stderr[-600:]
    listing = subprocess.run([BIN + "llvm-nm", "--format=posix", str(target)], capture_output=True, text=True, check=True)
    symbols = [line.split()[:2] for line in listing.stdout.splitlines()]
    done = subprocess.run([BIN + "clang", *words, "-w", "-fsyntax-only", "-Xclang", "-ast-dump=json", entry["file"]],
                          cwd=entry["directory"], capture_output=True)
    if done.returncode:
        return obj, "ast: " + done.stderr.decode(errors="replace")[-600:]
    try:
        unit = Unit(json.loads(done.stdout), entry["file"], roots)
    except Exception as error:                          # counted and listed, never dropped
        return obj, f"walk: {type(error).__name__}: {error}"
    facts = {"object": obj, "file": unit.rel(entry["file"]), "symbols": symbols, "globals": unit.globals,
             "functions": unit.out}
    with gzip.open(base / "facts" / f"{key}.json.gz", "wt") as handle:
        json.dump(facts, handle)
    return obj, None


def extract(args):
    units, missing, other = link_units(args.prepared)
    for name in ("obj", "facts"):
        (args.out / name).mkdir(parents=True, exist_ok=True)
    roots = [str(args.prepared / d) for d in ("fluent-bit-clang-source", "fluent-bit-clang-production")]
    jobs = [(o, e, str(args.out), roots) for o, e in units.items()]
    failed = {}
    with multiprocessing.Pool(args.jobs, maxtasksperchild=8) as pool:
        for obj, error in pool.imap_unordered(extract_unit, jobs):
            if error:
                failed[obj] = error
    record = {"units": len(units), "failed": failed, "archives_without_rule": missing,
              "objects_not_c": other}
    (args.out / "extract.json").write_text(json.dumps(record, indent=1) + "\n")
    print(json.dumps({**record, "objects_not_c": len(other)}, indent=1))
    return 1 if failed else 0


# --------------------------------------------------------------- the program

def load(out):
    return [json.load(gzip.open(p, "rt")) for p in sorted((out / "facts").glob("*.gz"))]


class Program:
    def __init__(self, units):
        self.units = units
        self.home = {}                       # function key -> (unit file, header or None, row)
        for unit in units:
            for row in unit["functions"]:
                if row["name"] == "<file scope>":
                    continue
                key = f"static:{unit['file']}::{row['name']}" if row["static"] else row["name"]
                self.home.setdefault(key, (unit["file"], row["header"], row))
        self.releases = self.fixpoint(set(SEEDS), self.release_step)
        self.outs = self.fixpoint(set(), self.out_step)

    def rows(self):
        for unit in self.units:
            for row in unit["functions"]:
                key = f"static:{unit['file']}::{row['name']}" if row["static"] else row["name"]
                yield unit["file"], key, row

    def resolve(self, row, value, seen=()):
        """Expand a local to everything assigned to it in the function."""
        if value[0] != "local" or value[1] in seen:
            return [value]
        out = [value]
        for other in row["aliases"].get(value[1], ()):
            out += self.resolve(row, other, (*seen, value[1]))
        return out

    def sources(self, row, value):
        """The one thing a value names, or several: (sources, single). A
        parameter the body assigns, and a local with two sources or one this
        reader cannot name, is not single."""
        found = [v for v in self.resolve(row, value) if v[0] != "local"]
        names = {tuple(v) for v in found}
        return found, len(names) == 1 and not any(v[0] == "param" and v[1] in row["assigned"] for v in found)

    def fixpoint(self, known, step):
        changed = True
        while changed:
            changed = False
            for file, key, row in self.rows():
                for item in step(key, row, known):
                    if item not in known:
                        known.add(item)
                        changed = True
        return known

    def release_step(self, key, row, known):
        for name, _, _, _, args in row["calls"]:
            for index, (_, _, values) in enumerate(args):
                if (name, index) in known:
                    for value in values:
                        found, single = self.sources(row, value)
                        if single and found[0][0] == "param":
                            yield key, found[0][1]

    def out_step(self, key, row, known):
        for index, what, _ in row["derefs"]:
            if what == "store":
                yield key, index
        for name, _, _, _, args in row["calls"]:
            for index, (_, _, values) in enumerate(args):
                if (name, index) in known:
                    for value in values:
                        if value[0] == "param":
                            yield key, value[1]


def analyse_places(program):
    """{(kind, place): {"store": {unit: [site]}, ...}}; a site is
    [function, line, begin, end, note]."""
    places = collections.defaultdict(lambda: collections.defaultdict(lambda: collections.defaultdict(list)))
    meta, seen = {}, set()

    def add(kind, name, role, unit, site):
        site = [*site, row.get("path")]
        rows = places[kind, name][role][unit]
        if site not in rows:
            rows.append(site)

    for file, key, row in program.rows():
        unit = file
        if row.get("header"):
            unit = "inline:" + row["header"]          # one body, compiled into every includer
            if (unit, row["name"]) in seen:
                continue
            seen.add((unit, row["name"]))
        for what, kind, name, pointer, union, line, begin, end, extra in row["events"]:
            meta[kind, name] = {"pointer": pointer, "union": bool(union)}
            add(kind, name, what, unit, [row["name"], line, begin, end, None])
        for name, line, begin, end, args in row["calls"]:
            home = program.home.get(name)
            callbacks = [v[1] for _, kind, values in args for v in values if kind == "function" and v[0] == "fn"]
            for index, (void, _, values) in enumerate(args):
                expanded = [(v, s, single) for v in values for found, single in [program.sources(row, v)] for s in found]
                releasing = (name, index) in program.releases
                for value, source, single in expanded:
                    if source[0] == "place":
                        meta.setdefault((source[1], source[2]), {"pointer": "data", "union": False})
                        via = row.get("names", {}).get(value[1]) if value[0] == "local" else None
                        role = "argument" if not releasing else "release" if single else "maybe release"
                        add(source[1], source[2], role, unit,
                            [row["name"], line, begin, end, via or name])
                    if source[0] == "&place" and (name, index) in program.outs:
                        add(source[1], source[2], "store", unit, [row["name"], line, begin, end, f"out of {name}"])
                if name and (name, index) in program.outs and home and not home[1]:
                    place = f"{name}#{index}"
                    for value in values:
                        if value[0] == "null":
                            continue
                        meta["out", place] = {"pointer": "data", "union": False}
                        add("out", place, "read", unit, [row["name"], line, begin, end, value[0]])
                        if value[0] == "&local":
                            for other, line2, b2, e2, args2 in row["calls"]:
                                for i2, (_, _, v2) in enumerate(args2):
                                    if (other, i2) in program.releases and any(
                                            x == ["local", value[1]] for x in v2):
                                        add("out", place, "release", unit, [row["name"], line2, b2, e2, other])
                if void and name and callbacks and name not in NOT_REGISTRARS and values != [["null"]]:
                    place = f"{name}#{index}"
                    meta["callback", place] = {"pointer": "data", "union": False}
                    add("callback", place, "store", unit, [row["name"], line, begin, end, callbacks[0]])
                    holder = "external:" + name if not home else unit if home[1] else home[0]
                    add("callback", place, "holder", holder, [name, 0, 0, 0, None])
                    for function in callbacks:
                        target = program.home.get(function)
                        if not target:
                            continue
                        where = unit if target[1] else target[0]
                        for i, text in enumerate(target[2]["params"]):
                            if re.sub(r"\bconst\b", "", text).strip() == "void *":
                                site = [target[2]["name"], target[2]["line"], target[2]["line"], target[2]["line"], None]
                                add("callback", place, "read", where, site)
                                if (function, i) in program.releases:
                                    add("callback", place, "release", where, site)
        if not row["static"] and not row.get("header"):
            for index, what, line in row["derefs"]:
                place = f"{row['name']}#{index}"
                meta["out", place] = {"pointer": "data", "union": False}
                if what == "store":
                    add("out", place, "store", unit, [row["name"], line, line, line, None])
    # an out parameter that is only relayed is stored by the relaying unit
    for name, index in program.outs:
        home = program.home.get(name)
        if home and not home[1] and ("out", f"{name}#{index}") in places:
            entry = places["out", f"{name}#{index}"]
            if not entry["store"] and not name.startswith("static:"):
                entry["store"][home[0]].append([name, home[2]["line"], home[2]["line"], home[2]["line"], "relayed", home[2].get("path")])
    return places, meta


def crossing(kind, entry):
    """How the place crosses: 'units', 'inline' (only through one header's
    inline bodies) or None. A name is matched to a unit here; no object is."""
    stores = set(entry.get("store", ()))
    uses = set().union(*(entry.get(r, ()) for r in ("read", "release", "maybe release", "argument")))
    if kind == "callback":
        holders = set(entry.get("holder", ()))
        return "units" if any(s != h for s in stores for h in holders) else None
    pairs = [(s, u) for s in stores for u in uses if s != u]
    if not pairs:
        return None
    return "units" if any(not s.startswith("inline:") or not u.startswith("inline:") for s, u in pairs) else "inline"


CUSTODY = re.compile(r"unresolved resource identity|member of the formal|retain|callback|registry holder|after its object "
                     r"moved|reference|out-parameter|the slot|possibly-null|nullable|publi|unlink|escape|re-acquisition")
CALLEE = re.compile(r"call to uncontracted function `([^`]+)`")
SHAPE = re.compile(r"indirect memory access|unmodeled call, aggregate or indirect|unrecognized assignment|"
                   r"unsupported assignment|unmodeled increment|unmodeled expression|braced initializer")


PLACE_REASON = re.compile(r"member-release-through-formal|member-store-through-formal|reference-drop-unheld|"
                          r"without an out-parameter contract|the slot is neither|callback-uncontracted|"
                          r"callback-registry-undecided|unresolved resource identity")


def family(text):
    if CALLEE.match(text):
        return "callee"
    if SHAPE.search(text):
        return "shape"
    return "custody" if CUSTODY.search(text) else "other"


def blockers(program, places, meta, cross, report):
    """Join every diagnostic of every Unknown row to the crossing places its
    statement uses, and count the rows with no other diagnostic."""
    index = collections.defaultdict(list)
    for (kind, name), entry in places.items():
        for role, units in entry.items():
            if role == "holder":
                continue
            for unit, sites in units.items():
                for function, line, begin, end, note, _ in sites:
                    index[unit, function].append((begin or line, end or line, kind, name, role, note))
    external = {k for k in program.home if not k.startswith("static:")}
    audited, rows = 0, []
    totals, named_place = collections.Counter(), collections.Counter()
    for unit in report["units"]:
        for function in unit["functions"]:
            audited += 1
            if function["status"] != "Unknown":
                continue
            file, leaves = unit["file"], []
            for leaf in function["diagnostics"]:
                text, origin = leaf["description"], leaf.get("origin") or ""
                where, _, number = origin.rpartition(":")
                kinds, single, used = set(), True, set()
                group = family(text)
                callee = CALLEE.match(text)
                linked = bool(callee and callee[1] in external and program.home[callee[1]][0] != file
                              and not program.home[callee[1]][1])
                if where == file and number.isdigit():
                    named = re.search(r"`([^`]*)`", text)
                    for begin, end, kind, name, role, note in index.get((file, function["function"]), ()):
                        if not begin or not begin <= int(number) <= end or end - begin > 12:
                            continue
                        if group == "custody" and "unresolved resource identity" in text:
                            tail = name.split("@")[0].rpartition(".")[2]
                            spelled = named[1] if named else ""
                            if not (note == spelled or re.search(rf"(->|\.){re.escape(tail)}\b", spelled)
                                    or (kind == "global" and name == spelled)):
                                continue
                        if (kind, name) in cross:
                            kinds.add(kind)
                            used.add((kind, name))
                        elif kind == "field":
                            single = False
                    if group == "custody" and "callback" in text:
                        kinds &= {"callback"}
                leaves.append((group, frozenset(kinds), single, linked, used))
                reason = PLACE_REASON.search(text)
                if reason:
                    named_place[reason[0], next(iter(sorted(kinds)), "no crossing place")] += 1
                totals[group] += 1
                for kind in kinds if group in ("custody", "shape") else ():
                    totals[group, kind] += 1
                totals["callee-linked"] += linked
            rows.append((file, function["function"], leaves))
    alone = {}
    for kind in ("field", "global", "out", "callback"):
        def pick(test):
            return sorted(f"{f}::{n}" for f, n, leaves in rows if leaves and all(test(x) for x in leaves))
        alone[kind] = {
            "custody_only": pick(lambda x: x[0] == "custody" and x[1] == {kind}),
            "custody_or_shape": pick(lambda x: x[0] in ("custody", "shape") and x[1] == {kind} and x[2]),
            "upper_bound": pick(lambda x: x[0] in ("custody", "shape") and kind in x[1]),
            "with_linked_callees": pick(lambda x: x[0] in ("custody", "shape") and kind in x[1] or x[3]),
        }
    detail = []
    for file, name, leaves in rows:
        for kind in ("field", "global", "out", "callback"):
            if f"{file}::{name}" in alone[kind]["custody_only"]:
                for place in sorted(set().union(*(x[4] for x in leaves))):
                    detail.append({"row": f"{file}::{name}", "place": list(place), **{
                        role: sorted(places[place].get(role, ())) for role in ("store", "read", "release")}})
    linked = sorted(f"{f}::{n}" for f, n, leaves in rows if leaves and all(x[3] for x in leaves))
    status = {(u["file"], f["function"]): f["status"] for u in report["units"] for f in u["functions"]}
    waits = {}
    for unit in report["units"]:
        for function in unit["functions"]:
            key = (unit["file"], function["function"])
            if f"{key[0]}::{key[1]}" in set(linked):
                names = {CALLEE.match(x["description"])[1] for x in function["diagnostics"]}
                waits[key] = {(program.home[n][0], n) for n in names}
    safe, grew = set(), True
    first = sum(all(status.get(c) == "Safe" for c in callees) for callees in waits.values())
    while grew:
        grew = False
        for key, callees in waits.items():
            if key not in safe and all(status.get(c) == "Safe" or c in safe for c in callees):
                safe.add(key)
                grew = True
    reasons = {f"{a} / {b}": n for (a, b), n in sorted(named_place.items())}
    return {"custody_only_places": detail, "place_reasons": reasons, "linked_callee_rows_with_every_callee_safe": first, "the_same_after_propagation": len(safe),
            "linked_callee_rows_with_an_unaudited_callee": sum(any(c not in status for c in v) for v in waits.values()),"audited_functions": audited, "unknown": len(rows), "no_diagnostic": sum(not r[2] for r in rows),
            "leaves": {" / ".join(k) if isinstance(k, tuple) else k: v for k, v in sorted(totals.items(), key=str)},
            "alone": alone, "alone_linked_callee_symbol": linked}


def symbols(units):
    defined = collections.defaultdict(list)
    for unit in units:
        for name, kind in unit["symbols"]:
            if kind in "TDBRVWCuS":
                defined[name].append((kind, unit["file"]))
    out = collections.Counter()
    names = collections.defaultdict(set)
    for unit in units:
        for name, kind in unit["symbols"]:
            if kind in ("U", "w"):
                homes = defined.get(name)
                group = "not defined by a C unit" if not homes else (
                    "function" if homes[0][0] in "TW" else "data")
                out[group] += 1
                names[group].add(name)
    types = {n: g["type"] for u in units for n, g in u["globals"].items()}
    shapes = collections.Counter(
        "pointer or array of pointers" if pointer_kind(types.get(n, "")) == "data" else
        "function pointer" if pointer_kind(types.get(n, "")) else
        "record" if re.match(r"(const )?(struct|union) ", types.get(n, "")) or re.match(
            r"(const )?[A-Z_a-z]+(_t)?\b", types.get(n, "")) and not re.match(
            r"(const |volatile |unsigned |signed )*(char|short|int|long|float|double|_Bool|enum )", types.get(n, ""))
        else "scalar or array of scalars" if n in types else "not seen in the AST" for n in names["data"])
    double = {n: sorted({f for _, f in h}) for n, h in defined.items() if len({f for _, f in h}) > 1}
    return {"references": dict(out), "names": {k: len(v) for k, v in names.items()},
            "data_shapes": dict(shapes), "data_names": sorted(names["data"]), "defined_twice": double}


def library(name, entry):
    path = name.split("@")[1] if "@" in name else sorted(entry["store"])[0].removeprefix("inline:")
    parts = path.split("/")
    return "/".join(parts[:2]) if parts[0] == "lib" else "fluent-bit"


KINDS = {"field": "record field", "global": "external global", "out": "out parameter", "callback": "callback user data"}


def analyse(args):
    units = load(args.out)
    program = Program(units)
    places, meta = analyse_places(program)
    cross = {k: c for k, e in places.items() if (c := crossing(k[0], e)) and
             (meta[k]["pointer"] == "data")}
    functions = sum(1 for k, e in places.items() if crossing(k[0], e) and meta[k]["pointer"] == "function")
    summary, listing = {}, []
    for kind in KINDS:
        rows = [(k, places[k]) for k, c in cross.items() if k[0] == kind and c == "units"]
        real = lambda e, role: {u for u in e.get(role, ()) if not u.startswith("inline:")}
        owner = [k for k, e in rows if len(e["store"]) == 1 and len(e.get("release", ())) == 1]
        summary[kind] = {
            "places_seen": sum(1 for k in places if k[0] == kind and meta[k]["pointer"] == "data"),
            "crossing": len(rows),
            "crossing_only_through_inline_bodies": sum(1 for k, c in cross.items() if k[0] == kind and c == "inline"),
            "released_somewhere": sum(1 for _, e in rows if e.get("release")),
            "released_outside_a_storing_unit": sum(1 for _, e in rows if set(e.get("release", ())) - set(e["store"])),
            "one_storing_unit": sum(1 for _, e in rows if len(e["store"]) == 1),
            "one_storing_one_releasing_unit": len(owner),
            "one_storing_one_other_releasing_unit": sum(
                1 for k in owner if set(places[k]["store"]) != set(places[k]["release"])),
            "possibly_released_only": sum(1 for _, e in rows if e.get("maybe release") and not e.get("release")),
            "held_outside_the_c_units": sum(1 for _, e in rows if any(h.startswith("external:") for h in e.get("holder", ()))),
            "stored_only_by_initialisers": sum(1 for _, e in rows if all(
                s[0] == "<file scope>" for sites in e["store"].values() for s in sites)),
            "address_taken": sum(1 for _, e in rows if e.get("address")),
            "in_a_union": sum(1 for k, _ in rows if meta[k]["union"]),
            "by_library": dict(collections.Counter(library(k[1], e) for k, e in rows).most_common()),
            "list_links": sum(1 for k, _ in rows if k[1].split("@")[0].rpartition(".")[2] in LINKS),
            "storing_units": len(set().union(*(real(e, "store") for _, e in rows), set())),
            "reading_units": len(set().union(*(real(e, "read") | real(e, "argument") for _, e in rows), set())),
            "releasing_units": len(set().union(*(real(e, "release") for _, e in rows), set())),
        }
        for key, entry in rows:
            listing.append({"kind": kind, "place": key[1], **{role: sorted(entry.get(role, ())) for role in (
                "store", "read", "release", "holder")}})
    report = json.loads(args.audit.read_text())
    record = {
        "schema": SCHEMA, "fluent_bit": report["fluent_bit_revision"], "units": len(units),
        "functions": sum(1 for _, _, r in program.rows() if r["name"] != "<file scope>" and not r["header"]),
        "undefined_symbols": symbols(units), "kinds": summary, "crossing_function_pointer_places": functions,
        "blind": {"indirect_calls": sum(r["indirect"] for _, _, r in program.rows() if not r.get("header")),
                  "record_copies": sum(r["record_copies"] for _, _, r in program.rows() if not r.get("header"))},
        "releasing_functions": len({n for n, _ in program.releases}),
        "audit": {"sha256": hashlib.sha256(args.audit.read_bytes()).hexdigest(),
                  "units": dict(collections.Counter(u["library"] for u in report["units"])),
                  **blockers(program, places, meta, {k for k, c in cross.items() if c == "units"}, report)},
    }
    (args.out / "census.json").write_text(json.dumps(record, indent=1, sort_keys=True) + "\n")
    text = "".join(json.dumps(r) + "\n" for r in sorted(listing, key=lambda r: (r["kind"], r["place"])))
    (args.out / "places.jsonl.gz").write_bytes(gzip.compress(text.encode(), 9, mtime=0))
    with gzip.open(args.out / "sites.json.gz", "wt") as handle:
        json.dump([[*k, places[k]] for k, c in sorted(cross.items()) if c == "units"], handle)
    short = json.loads(json.dumps(record))
    short["undefined_symbols"]["defined_twice"] = len(short["undefined_symbols"]["defined_twice"])
    short["undefined_symbols"]["data_names"] = len(short["undefined_symbols"]["data_names"])
    short["audit"].pop("custody_only_places")
    short["audit"]["alone_linked_callee_symbol"] = len(short["audit"]["alone_linked_callee_symbol"])
    for rows in short["audit"]["alone"].values():
        rows.update({k: len(v) for k, v in rows.items()})
    print(json.dumps(short, indent=1))
    return 0


def sample(args):
    """Print a seeded sample of crossing places, one storing site and one use
    in another unit each, to be checked by hand against the source."""
    sites = json.load(gzip.open(args.out / "sites.json.gz", "rt"))
    chooser = random.Random(args.seed)
    number = 0

    def show(entry, role, unit):
        function, line, begin, end, note, included = chooser.choice(entry[role][unit])
        path = args.prepared / "fluent-bit-clang-source" / (included or unit.removeprefix("inline:"))
        text = ""
        if line and path.exists():
            text = " ".join(path.read_text(errors="replace").splitlines()[line - 1:max(line, min(end, line + 2))])
        print(f"  {role} [{len(entry[role])} units] {unit}:{line} {function} ({note}): {' '.join(text.split())[:230]}")

    for kind in KINDS:
        rows = [s for s in sites if s[0] == kind]
        count = args.per_kind * (2 if kind == "field" else 1)
        for _, name, entry in chooser.sample(rows, min(count, len(rows))):
            number += 1
            print(f"{number}. {kind} {name}")
            roles = ("holder",) if kind == "callback" else ("read", "argument", "release", "maybe release")
            pairs = sorted((s, role, u) for s in entry["store"] for role in roles for u in entry.get(role, ()) if u != s)
            store, role, unit = chooser.choice(pairs)
            show(entry, "store", store)
            show(entry, role, unit)
            if role != "release" and entry.get("release"):
                show(entry, "release", chooser.choice(sorted(entry["release"])))
    return 0


RELEASE_TEXT = re.compile(r"^\s*\w*(?:free|destroy)\w*\(\s*(\w+(?:->\w+)+)\s*\);")


def recall(args):
    """Every whole-line `*free*(a->b);` or `*destroy*(a->b);` of the linked
    units' own text, against the uses recorded for that line."""
    counts, missed = collections.Counter(), []
    for unit in load(args.out):
        path = args.prepared / "fluent-bit-clang-source" / unit["file"]
        if not path.exists():
            continue
        lines = {}
        for number, text in enumerate(path.read_text(errors="replace").splitlines(), 1):
            found = RELEASE_TEXT.match(text)
            if found:
                lines[number] = found[1].rpartition("->")[2]
        inside = [r for r in unit["functions"] if not r.get("path") and not r.get("header")]
        reads = {(e[5], e[2].split("@")[0].rpartition(".")[2]) for r in inside for e in r["events"]}
        calls = {c[1] for r in inside for c in r["calls"]}
        for number, field in sorted(lines.items()):
            state = "recorded" if (number, field) in reads else "read, not recorded" if number in calls else "not compiled"
            counts[state] += 1
            if state == "read, not recorded":
                missed.append(f"{unit['file']}:{number}")
    print(json.dumps({"counts": counts, "missed": missed}, indent=1))
    return 0


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="stage", required=True)
    for name, run in (("extract", extract), ("analyse", analyse), ("sample", sample), ("recall", recall)):
        stage = sub.add_parser(name)
        stage.set_defaults(run=run)
        stage.add_argument("prepared", type=pathlib.Path)
        stage.add_argument("out", type=pathlib.Path)
    sub.choices["extract"].add_argument("--jobs", type=int, default=8)
    sub.choices["analyse"].add_argument("--audit", type=pathlib.Path, required=True)
    sub.choices["sample"].add_argument("--seed", type=int, default=1)
    sub.choices["sample"].add_argument("--per-kind", type=int, default=10)
    args = parser.parse_args()
    return args.run(args)


if __name__ == "__main__":
    sys.exit(main())
