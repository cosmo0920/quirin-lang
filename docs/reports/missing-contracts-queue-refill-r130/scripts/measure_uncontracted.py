#!/usr/bin/env python3
"""measure_uncontracted.py -- R130-REFILL queue measurement.

Static call-site frequency, across Fluent Bit ``src/`` and ``plugins/`` (``*.c``),
of every called function that has no ``resource_contract_v1`` declaration in
any provider crate on the load paths (``providers/contract-load-path.json`` and
``providers/user-crates-load-path.json``; ``quant #view_of`` projections are
``resource_contract_v1`` declarations and so count as declared).

Method (measurement, not a safety claim):

* Comments, string and character literals and preprocessor directive lines
  (with their continuations) are blanked before scanning.
* A *call site* is ``name (`` whose preceding token is not a type position
  (identifier other than ``return``/``else``/``case``/``do``/``goto``/``sizeof``,
  or ``*`` after one).  C keywords are not callees.
* A *definition* is ``name ( ... ) {`` at a type position; it is ``static``
  (and ``static inline``) when those words precede it in its declaration.
  Definitions are collected under ``src/``, ``include/``, ``plugins/`` and
  ``lib/``.
* Excluded: function-like or object-like macros with no non-static function
  definition anywhere (``#define name``), names whose every definition is
  ``static`` (static inlines and unit-local functions), and names whose every
  counted call site is in
  a unit that itself defines the callee (functions defined in the calling unit
  only).  Other sites in the defining unit still count, as in rows #1-#46.
* The owning library is the directory of the non-static definition(s):
  ``src`` (Fluent Bit core), ``plugins/<p>`` (plugin-internal), ``lib/<x>``;
  names with no definition in the tree are ``external``.

Usage: measure_uncontracted.py <fluent-bit-source-root> <repo-root> <out-dir>
Writes <out-dir>/candidates.tsv (every candidate), <out-dir>/sites.tsv (every
counted site) and <out-dir>/summary.json.
"""
import json
import os
import re
import sys
from collections import defaultdict

KEYWORDS = set("""
if else for while do switch case default return goto break continue sizeof
typeof __typeof__ _Alignof alignof _Static_assert static_assert __attribute__
__attribute __asm__ asm __asm volatile __volatile__ __extension__ defined
__builtin_offsetof offsetof _Generic __declspec __builtin_expect
void char short int long unsigned signed float double struct union enum const
_Bool bool
""".split())
NOT_TYPE_WORDS = {"return", "else", "case", "do", "goto", "sizeof"}

# The eight units of the r128 FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT selection
# (docs/reports/fb-plugin-chunk-lifecycle-audit/path-gap/selection.json).
CENSUS_UNITS = [
    "src/flb_input_chunk.c", "src/flb_input.c", "src/flb_filter.c",
    "src/flb_output.c", "src/flb_task.c", "src/flb_engine_dispatch.c",
    "plugins/in_tail/tail.c", "lib/chunkio/src/cio_chunk.c",
]
# The eight fluent-bit-system units the r129 cards' system_refs.sh probed.
SYSTEM_UNITS = [
    "plugins/in_storage_backlog/sb.c", "src/flb_input_chunk.c",
    "src/flb_storage.c", "src/flb_task.c", "src/flb_engine.c",
    "src/flb_engine_dispatch.c", "src/flb_scheduler.c", "src/flb_output.c",
]

IDENT = re.compile(r"\b([A-Za-z_][A-Za-z0-9_]*)\s*\(")
DEFINE = re.compile(r"^[ \t]*#[ \t]*define[ \t]+([A-Za-z_][A-Za-z0-9_]*)", re.M)


def strip(text):
    """Blank comments, literals and preprocessor lines; keep offsets/newlines."""
    out = list(text)
    i, n = 0, len(text)
    line_start = True
    while i < n:
        c = text[i]
        if line_start and c in " \t":
            i += 1
            continue
        if line_start and c == "#":
            # preprocessor directive with continuation lines
            j = i
            while j < n:
                if text[j] == "\n":
                    if j > 0 and text[j - 1] == "\\":
                        j += 1
                        continue
                    break
                j += 1
            for k in range(i, j):
                if out[k] != "\n":
                    out[k] = " "
            i = j
            continue
        line_start = False
        if c == "\n":
            line_start = True
            i += 1
        elif text.startswith("/*", i):
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            for k in range(i, j):
                if out[k] != "\n":
                    out[k] = " "
            i = j
        elif text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            for k in range(i, j):
                out[k] = " "
            i = j
        elif c in "\"'":
            j = i + 1
            while j < n and text[j] != c and text[j] != "\n":
                j += 2 if text[j] == "\\" else 1
            for k in range(i + 1, min(j, n)):
                if out[k] != "\n":
                    out[k] = " "
            i = j + 1
        else:
            i += 1
    return "".join(out)


def prev_token(s, pos):
    """Return (token, start) of the token before pos (skipping spaces)."""
    j = pos - 1
    while j >= 0 and s[j].isspace():
        j -= 1
    if j < 0:
        return "", -1
    if s[j].isalnum() or s[j] == "_":
        k = j
        while k >= 0 and (s[k].isalnum() or s[k] == "_"):
            k -= 1
        return s[k + 1:j + 1], k + 1
    return s[j], j


def type_position(s, pos):
    tok, start = prev_token(s, pos)
    while tok == "*":
        tok, start = prev_token(s, start)
    if tok and (tok[0].isalpha() or tok[0] == "_"):
        return tok not in NOT_TYPE_WORDS
    return False


def close_paren(s, pos):
    depth = 0
    for j in range(pos, len(s)):
        if s[j] == "(":
            depth += 1
        elif s[j] == ")":
            depth -= 1
            if depth == 0:
                return j
    return -1


def header_words(s, pos):
    j = pos
    while j > 0 and s[j - 1] not in ";}{":
        j -= 1
    return set(re.findall(r"[A-Za-z_]+", s[j:pos]))


BYVALUE_TYPES = {"msgpack_object", "msgpack_object_kv", "mpack_tag_t", "va_list"}


def def_flags(s, p0, cp, brace):
    """Omission-class hints read from a definition (not a custody reading)."""
    fl = set()
    depth, parts, cur = 0, [], []
    for ch in s[p0:cp]:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
    parts.append("".join(cur))
    for prm in parts:
        prm = " ".join(prm.split())
        if not prm or prm == "void" or "*" in prm or "[" in prm or "(" in prm:
            continue
        words = prm.replace("const ", "").split()
        if words[0] in ("struct", "union") or words[0] in BYVALUE_TYPES:
            fl.add("by-value-param:" + words[0] + ("_" + words[1] if words[0] in ("struct", "union") else ""))
        if "(" in prm:
            pass
    if re.search(r"\(\s*\*", s[p0:cp]):
        fl.add("function-pointer-param")
    depth, end = 0, len(s)
    for j in range(brace, len(s)):
        if s[j] == "{":
            depth += 1
        elif s[j] == "}":
            depth -= 1
            if depth == 0:
                end = j
                break
    body = s[brace:end]
    if "FLB_TLS_GET" in body or "pthread_getspecific" in body:
        fl.add("thread-local-read")
    return fl


def scan(path):
    try:
        raw = open(path, encoding="utf-8", errors="replace").read()
    except OSError:
        return raw_none()
    s = strip(raw)
    calls, defs = [], []
    for m in IDENT.finditer(s):
        name = m.group(1)
        if name in KEYWORDS:
            continue
        if type_position(s, m.start()):
            cp = close_paren(s, m.end() - 1)
            if cp < 0:
                continue
            k = cp + 1
            while k < len(s) and s[k].isspace():
                k += 1
            if k < len(s) and s[k] == "{":
                words = header_words(s, m.start())
                inline = bool(words & {"inline", "__inline", "__inline__"})
                # a header `inline` (static or not) is not declarable either
                defs.append((name, "static" in words or (inline and path.endswith(".h")),
                             inline, def_flags(s, m.end(), cp, k)))
            continue
        tok, start = prev_token(s, m.start())
        if tok == "." or (tok == ">" and start > 0 and s[start - 1] == "-"):
            continue  # member call through a function pointer
        line = s.count("\n", 0, m.start()) + 1
        calls.append((name, line))
    macros = set(DEFINE.findall(raw))
    # msgpack-c generates its packers from pack_template.h:
    # `msgpack_pack_inline_func(_str)` defines the header inline `msgpack_pack_str`.
    for suffix in re.findall(r"msgpack_pack_inline_func(?:_[a-z]+)?\((_[A-Za-z0-9_]+)\)", s):
        defs.append(("msgpack_pack" + suffix, True, True, set()))
    return calls, defs, macros


def raw_none():
    return [], [], set()


def walk(root, sub, exts):
    base = os.path.join(root, sub)
    for d, _dirs, files in os.walk(base):
        for f in files:
            if f.endswith(exts):
                yield os.path.join(d, f)


def owner_of(rel):
    parts = rel.split("/")
    if parts[0] in ("src", "include"):
        return "src"
    if parts[0] == "plugins":
        return "plugins/" + parts[1]
    if parts[0] == "lib":
        return "lib/" + parts[1]
    return parts[0]


def declared_set(repo):
    declared, models = set(), defaultdict(set)
    for lp in ("providers/contract-load-path.json", "providers/user-crates-load-path.json"):
        d = json.load(open(os.path.join(repo, lp)))
        for crate in d["crates"]:
            for mod in crate["modules"]:
                p = os.path.join(repo, "providers", crate["contracts"], mod)
                text = open(p).read()
                code = "\n".join(l for l in text.splitlines() if not l.lstrip().startswith("//"))
                blocks = re.split(r"(?m)^\s*extern fn\s+", code)[1:]
                for b in blocks:
                    name = re.match(r"[A-Za-z_][A-Za-z0-9_]*", b).group(0)
                    end = b.find("\n};")
                    body = b if end < 0 else b[:end]
                    if "resource_contract_v1" in body:
                        declared.add(name)
                    else:
                        models[name].add(crate["name"] + ":" + mod)
    return declared, models


LIB_CRATE = {
    "src": "quirin-provider-fluent-bit",
    "lib/cfl": "quirin-provider-cfl",
    "lib/cmetrics": "qcore-provider-cmetrics",
    "lib/ctraces": "qcore-provider-ctraces",
    "lib/chunkio": "qcore-provider-chunkio",
    "lib/librdkafka-2.15.0": "qcore-provider-librdkafka",
    "lib/msgpack-c": "quirin-provider-msgpack",
    "lib/mpack-amalgamation-1.1.1": "quirin-provider-mpack",
    "lib/monkey": "qcore-provider-libevent",
    "lib/onigmo": "quirin-provider-onigmo",
    "lib/fluent-otel-proto": "quirin-provider-fluent-otel-proto",
}


def header_names(dirs):
    """Identifiers written `name (` in the host's system headers (prototypes)."""
    names = set()
    for d, recurse in dirs:
        if not os.path.isdir(d):
            continue
        for dd, sub, files in os.walk(d):
            for f in files:
                if f.endswith(".h"):
                    try:
                        t = strip(open(os.path.join(dd, f), errors="replace").read())
                    except OSError:
                        continue
                    names |= set(IDENT.findall(t))
            if not recurse:
                sub[:] = []
            else:
                sub[:] = [x for x in sub if x not in ("openssl", "curl")]
    return names


def crate_of(owners, name, libc, openssl, curl):
    """Provider crate a declaration would belong to, or a non-crate class."""
    libs = [o for o in owners if o in LIB_CRATE]
    if "src" in owners:
        return LIB_CRATE["src"]
    if name.startswith("mpack_"):
        # mpack is vendored into cmetrics/ctraces/cprofiles as well
        return LIB_CRATE["lib/mpack-amalgamation-1.1.1"]
    if name in openssl:
        return "quirin-provider-openssl"
    if name in curl:
        return "quirin-provider-libcurl"
    shims = {"lib/monkey", "lib/wasm-micro-runtime-WAMR-2.4.1", "lib/jemalloc-5.3.0",
             "lib/nghttp2-1.65.0", "lib/libbacktrace-b9e4006"}
    if (name in libc and set(owners) <= shims
            and not name.startswith(("ZSTD_", "ZDICT_", "yaml_", "yy_", "__builtin"))):
        return "quirin-provider-libc"  # POSIX/libc (portability shims ignored)
    if libs and len(libs) == len(owners):
        return LIB_CRATE[libs[0]]
    if libs:
        # a vendored copy (xxhash, protobuf-c, rbtree, libco) also built
        # inside a crate-owned library: no crate owns the function itself
        return "no-provider-crate:" + ",".join(owners)
    if owners and all(o.startswith("plugins/") for o in owners):
        return "plugin-internal"
    if owners:
        return "no-provider-crate:" + ",".join(owners)
    return "external-unclassified"


def mentions(repo, names):
    """Where an omission or earlier decision may already be recorded."""
    queue = open(os.path.join(repo, "docs/plans/fluent-bit-system-coverage/"
                              "missing-contracts-queue.md")).read().splitlines()
    rows = defaultdict(set)
    for line in queue:
        m = re.match(r"\| \*\*(\d+)\*\* \|", line)
        tag = "#" + m.group(1) if m else ("bullet" if line.startswith("- ") else None)
        if not tag:
            continue
        for w in set(re.findall(r"[A-Za-z_][A-Za-z0-9_]*", line)) & names:
            rows[w].add(tag)
    comments = defaultdict(set)
    for d, _s, files in os.walk(os.path.join(repo, "providers")):
        for f in files:
            if f.endswith(".qv"):
                rel = os.path.relpath(os.path.join(d, f), os.path.join(repo, "providers"))
                for line in open(os.path.join(d, f), errors="replace"):
                    if line.lstrip().startswith("//"):
                        for w in set(re.findall(r"[A-Za-z_][A-Za-z0-9_]*", line)) & names:
                            comments[w].add(rel)
    return rows, comments


def main():
    src_root, repo, out = sys.argv[1:4]
    os.makedirs(out, exist_ok=True)
    declared, models = declared_set(repo)

    file_defs = defaultdict(set)          # rel -> names defined there
    nonstatic_owner = defaultdict(set)    # name -> owners of non-static defs
    nonstatic_files = defaultdict(set)
    static_any = set()
    flags = defaultdict(set)              # name -> omission-class hints
    macros = set()
    sites = []                            # (name, rel, line) in src/ + plugins/
    for sub, exts in (("src", (".c", ".h")), ("include", (".h", ".c")),
                      ("plugins", (".c", ".h")), ("lib", (".c", ".h", ".cc"))):
        for p in walk(src_root, sub, exts):
            rel = os.path.relpath(p, src_root)
            calls, defs, mac = scan(p)
            macros |= mac
            for name, is_static, _inl, fl in defs:
                file_defs[rel].add(name)
                if is_static:
                    static_any.add(name)
                else:
                    nonstatic_owner[name].add(owner_of(rel))
                    nonstatic_files[name].add(rel)
                    flags[name] |= fl
            if sub in ("src", "plugins") and p.endswith(".c"):
                for name, line in calls:
                    sites.append((name, rel, line))
            elif rel in CENSUS_UNITS:
                for name, line in calls:
                    sites.append((name, rel, line))

    def excluded(name):
        if name in nonstatic_owner:
            return None
        if name in macros:
            return "macro"
        if name in static_any:
            return "static-only"
        return None

    counted = defaultdict(list)
    census = defaultdict(lambda: defaultdict(int))
    system = defaultdict(lambda: defaultdict(int))
    for name, rel, line in sites:
        if name in declared or excluded(name):
            continue
        if rel in CENSUS_UNITS:
            census[name][rel] += 1
        if rel in SYSTEM_UNITS:
            system[name][rel] += 1
        if rel.startswith(("src/", "plugins/")):
            counted[name].append((rel, line))

    # A function defined in the calling unit only: every counted site is in a
    # unit that itself defines the callee (a unit-local helper).
    for name in list(counted):
        if all(name in file_defs.get(rel, ()) for rel, _ in counted[name]):
            del counted[name]
            census.pop(name, None)
            system.pop(name, None)
    inc = "/usr/include"
    libc = header_names([(inc, False), (inc + "/sys", True), (inc + "/arpa", True),
                         (inc + "/netinet", True), (inc + "/net", True),
                         (inc + "/x86_64-linux-gnu", True)])
    openssl = header_names([(inc + "/openssl", True), (inc + "/x86_64-linux-gnu/openssl", True)])
    curl = header_names([(inc + "/curl", True), (inc + "/x86_64-linux-gnu/curl", True)])
    qrows, qcomments = mentions(repo, set(counted))
    rows = []
    for name, ss in counted.items():
        owners = sorted(nonstatic_owner.get(name, ())) or ["external"]
        rows.append({
            "name": name,
            "calls": len(ss),
            "files": len({r for r, _ in ss}),
            "owner": ",".join(owners),
            "crate": crate_of([o for o in owners if o != "external"], name, libc, openssl, curl),
            "defined_in": ",".join(sorted(nonstatic_files.get(name, ()))),
            "also_macro": name in macros,
            "hints": ",".join(sorted(flags.get(name, ()))),
            "non_v1_models": ",".join(sorted(models.get(name, ()))),
            "census_units": ",".join(f"{u}:{c}" for u, c in sorted(census[name].items())),
            "system_units": ",".join(f"{u}:{c}" for u, c in sorted(system[name].items())),
            "queue_mentions": ",".join(sorted(qrows.get(name, ()))),
            "provider_comment_mentions": ",".join(sorted(qcomments.get(name, ()))),
        })
    rows.sort(key=lambda r: (-r["calls"], -r["files"], r["name"]))
    cols = list(rows[0].keys())
    with open(os.path.join(out, "candidates.tsv"), "w") as f:
        f.write("\t".join(cols) + "\n")
        for r in rows:
            f.write("\t".join(str(r[c]) for c in cols) + "\n")
    with open(os.path.join(out, "sites.tsv"), "w") as f:
        for name in sorted(counted):
            for rel, line in counted[name]:
                f.write(f"{name}\t{rel}\t{line}\n")
    by_owner = defaultdict(lambda: [0, 0])
    for r in rows:
        by_owner[r["crate"]][0] += 1
        by_owner[r["crate"]][1] += r["calls"]
    json.dump({
        "source_root": src_root,
        "declared_resource_v1_functions": len(declared),
        "candidates": len(rows),
        "candidate_call_sites": sum(r["calls"] for r in rows),
        "by_crate": {k: {"functions": v[0], "calls": v[1]}
                     for k, v in sorted(by_owner.items(), key=lambda kv: -kv[1][1])},
    }, open(os.path.join(out, "summary.json"), "w"), indent=1)


if __name__ == "__main__":
    main()
