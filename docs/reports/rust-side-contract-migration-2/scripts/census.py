#!/usr/bin/env python3
"""census.py TREE [--out JSON] -- card RUST-SIDE-CONTRACT-MIGRATION's census (phase 1's script; phase 2 changes only the reads-only group text).

Every place a non-test Rust source under crates/*/src states something about
a named C callee or symbol, found mechanically and classified by hand:

  scan    every string literal in crates/*/src/**/*.rs, outside comments and
          `#[cfg(test)]` items, whose text is a C symbol: a function some
          provider `.qv` declares (`extern fn NAME`), a name of
          quirin-provider-libc's libc-names.txt, or a compiler builtin
          (`__builtin_*`, `__atomic_*`, `__sync_*`, `__c11_atomic_*`);
  classify each hit by the first matching RULE (file, optional names,
          optional line range) into
            A  expressible now in existing contract vocabulary, the loader
               can carry it (A-migrated: moved by this card);
            B  needs vocabulary or loader support (the group names what);
            C  not a contract (a word, a JSON key, a census or evidence
               identity, syntax, a refusal list, emitted code, a test);
            D  mechanism that could become data (the group says who could
               own it).

A hit no rule matches is an error (exit 1): the census is total over the
scan. The output records the SHA-256 of every input file and of their
sorted list, the counts by class, by crate and by group, and every hit.
"""
import collections
import hashlib
import json
import re
import sys
from pathlib import Path

BUILTIN = re.compile(r'^(__builtin_\w+|__sync_\w+|__atomic_\w+|__c11_atomic_\w+)$')
STR = re.compile(r'(?<![A-Za-z0-9_#])b?"((?:[^"\\\n]|\\.)*)"')

GROUPS = {
    "A-migrated:thread-sync-roles": "moved by this card: the condvar census's six libc thread-sync roles, read from libc/pthread_sync.qv's resource_thread_sync declarations (rule 10q as amended)",
    "A:errno-location-nonnull": "`nonnull_result()` (G05e) states it and the null pass reads declared results, but quirin-provider-libc has no null-property module, the route selections would have to load one, and the evidence label changes (c11-7.5p2-errno -> declared-result); the non-glibc spellings (__error, _errno, __errno) have no provider",
    "B:nonzero-argument-premise": "a site premise `the argument at P is proved nonzero on the call's path` (resource_literal_argument states equality to a literal only) bound to rule 94's guard reader, a provider owning compiler builtins, and an LLP64-stable operand type for the `l` widths",
    "B:value-identity-builtin": "a clause `the result is the value of argument P` (custody clauses say nothing of values) read by the condition readers, and a compiler-builtins provider (__builtin_expect, __builtin_expect_with_probability)",
    "B:byte-writer": "a clause `the call writes (copies or fills) the bytes its argument P points to` (resource_borrowed says custody only; written_set is an integer slot set) and a provider for the __builtin_*/_chk forms",
    "B:reads-only": "a clause `the call reads only its arguments and writes no object` (phase 2 moved the table to quirin-provider-libc libc/frame_effects.qv: 0 hits after it)",
    "B:zero-filled-allocation": "a result mode `a fresh, zero-filled object` (resource_return_owned says custody only)",
    "B:no-return-outside-custody": "the null pass and the condvar census reading resource_no_return() from the environment; non-local exits (longjmp, siglongjmp, pthread_exit) that UNDECLARABLE_C_NAMES forbids and builtins (__builtin_trap, __builtin_unreachable) need their own exit vocabulary; _exit, _Exit, quick_exit are undeclared (declaring them would widen the custody route)",
    "B:mutex-and-thread-identity": "resource_thread_sync operations for mutex lock/unlock/destroy and broadcast, and thread-identity facts (pthread_self, pthread_equal, pthread_kill, pthread_detach, detach-state attributes)",
    "B:thread-spawn": "pthread_create's entry and argument: rule 10j's libc callback declarations (queued r97 LIBC-CALLBACK-DECLARATIONS) would state them",
    "B:compiler-builtins": "a provider owning compiler builtins and vocabulary for their semantics (atomic forms and orders, va_list protocol, alloca, object_size, constant_p, classify_type)",
    "B:descriptor-close": "a clause stating that a callee closes the descriptor cell its argument names (G05i states cell protocols, not which callee closes a cell)",
    "D:program-binding-tables": "a project's census bindings (Fluent Bit wrappers, hops, allocators, releases, collector operations, lifecycle creators): a provider data file in the project's provider crate (quirin-provider-fluent-bit) could own them",
    "D:chunkio-lifecycle-api": "obligation_derivation's LIFECYCLE_API (cio_* shapes; 'a provider never extends it'): a qcore-provider-chunkio lifecycle clause or data file could own it",
    "D:contract-relation-registry": "contract_views' REGISTERED_RELATIONS between modules declaring the same function: a provider-side relation manifest could own it",
    "D:caller-frame-table": "caller_frame::FRAMES (librdkafka logger frames): a qcore-provider-librdkafka clause could own it",
    "D:descriptor-observation-calls": "descriptor_observation's interposed-call kinds (constructors, uses): a data file beside library/descriptor_native_observation.qv could own it",
    "D:checker-bindings": "the libcurl checker's binding table restates the clauses it checks: generated from quirin-provider-libcurl's declarations",
    "C:not-a-contract": "a word, JSON key, census or evidence identity, syntax node, refusal list, emitted C, or Quirin's own std library name",
}

WRITERS = {"memcpy", "memmove", "bcopy", "memset", "bzero", "explicit_bzero", "memccpy", "strcpy",
           "strncpy", "read", "fread", "recv", "__builtin_memcpy", "__builtin_memmove", "__builtin_memset",
           "__builtin___memcpy_chk", "__builtin___memmove_chk", "__builtin___memset_chk"}
EXPECT = {"__builtin_expect", "__builtin_expect_with_probability"}
ROLES = {"pthread_join", "pthread_cond_wait", "pthread_cond_timedwait", "pthread_cond_signal",
         "pthread_cond_init", "pthread_cond_destroy"}
GW = "crates/qcore-c-gateway/src/"
REFUSED = {"pthread_cond_broadcast", "cnd_wait", "cnd_timedwait", "cnd_signal", "cnd_broadcast",
           "pthread_rwlock_rdlock", "pthread_rwlock_wrlock", "pthread_rwlock_tryrdlock",
           "pthread_rwlock_trywrlock", "pthread_mutex_trylock", "pthread_mutex_timedlock",
           "pthread_mutexattr_settype"}

# (path or prefix, names or None, a regex the source line must match or None,
#  class, group)
RULES = [
    (GW + "condvar_census.rs", ROLES, r'^\s*(join|wait|timed_wait|signal|cond_init|cond_destroy): "', "A-migrated", "A-migrated:thread-sync-roles"),
    (GW + "condvar_census.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "condvar_census.rs", {"memcpy"}, None, "B", "B:byte-writer"),
    (GW + "condvar_census.rs", {"exit", "abort", "_exit"}, r'^\s*exits:', "B", "B:no-return-outside-custody"),
    (GW + "condvar_census.rs", {"pthread_mutex_lock", "pthread_mutex_unlock", "pthread_mutex_destroy",
                                "pthread_mutex_init"}, None, "B", "B:mutex-and-thread-identity"),
    (GW + "condvar_census.rs", {"pthread_cond_broadcast"}, r'^\s*broadcast:', "B", "B:mutex-and-thread-identity"),
    (GW + "condvar_census.rs", {"pthread_create"}, None, "B", "B:thread-spawn"),
    (GW + "condvar_census.rs", {"malloc", "calloc", "flb_malloc", "flb_calloc", "unlink", "flb_destroy"},
     None, "D", "D:program-binding-tables"),
    (GW + "condvar_census.rs", REFUSED, None, "C", "C:not-a-contract"),  # constraint 27's refusals
    (GW + "condvar_census/stop_paths.rs", {"memset", "memcpy", "memmove"}, None, "B", "B:byte-writer"),
    (GW + "condvar_census/stop_paths.rs", {"pthread_create"}, None, "B", "B:thread-spawn"),
    (GW + "condvar_census/stop_paths.rs", None, None, "B", "B:mutex-and-thread-identity"),
    (GW + "bit_count_builtins.rs", None, None, "B", "B:nonzero-argument-premise"),
    (GW + "atomic_source_route.rs", None, None, "B", "B:compiler-builtins"),
    (GW + "va_list_protocol.rs", {"__builtin_longjmp"}, None, "C", "C:not-a-contract"),
    (GW + "va_list_protocol.rs", None, None, "B", "B:compiler-builtins"),
    (GW + "null_deref/ast.rs", {"__errno_location"}, None, "A", "A:errno-location-nonnull"),
    (GW + "null_deref/ast.rs", None, None, "B", "B:no-return-outside-custody"),
    (GW + "null_deref/scope.rs", None, None, "B", "B:byte-writer"),
    (GW + "null_deref/walk.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "null_deref/walk.rs", None, None, "B", "B:compiler-builtins"),
    (GW + "null_deref/witness.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "null_deref/witness.rs", None, None, "B", "B:compiler-builtins"),
    (GW + "callback_member_closure.rs", WRITERS, None, "B", "B:byte-writer"),
    (GW + "constructed_state.rs", {"calloc", "rd_calloc"}, None, "B", "B:zero-filled-allocation"),
    (GW + "constructed_state.rs", WRITERS, None, "B", "B:byte-writer"),
    (GW + "loop_owner_premises_instance.rs", WRITERS - {"read"}, r'^\s*"\w+",$', "B", "B:byte-writer"),
    (GW + "loop_owner_premises_instance.rs", {"read"}, r'^\s*"read",$', "B", "B:byte-writer"),
    (GW + "loop_owner_premises_instance.rs", {"read"}, None, "C", "C:not-a-contract"),
    (GW + "loop_owner_premises_instance.rs", {"write"}, None, "C", "C:not-a-contract"),
    (GW + "loop_owner_premises_instance.rs", None, None, "D", "D:program-binding-tables"),
    (GW + "list_length_bound.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "list_length_bound.rs", None, None, "B", "B:reads-only"),
    (GW + "legacy_condition_desugar.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "legacy_condition_leaf_reads.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "handoff_branch.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "member_path_reading.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "typed_position_shapes.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "legacy_member_release.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "thread_entry_census.rs", EXPECT, None, "B", "B:value-identity-builtin"),
    (GW + "thread_entry_census.rs", {"pthread_create"}, None, "B", "B:thread-spawn"),
    (GW + "thread_entry_census.rs", {"memcpy"}, None, "B", "B:byte-writer"),
    (GW + "thread_entry_census.rs", None, None, "D", "D:program-binding-tables"),
    (GW + "loop_owner_coro_plugin.rs", {"read", "write"}, None, "C", "C:not-a-contract"),
    (GW + "loop_owner_coro_plugin.rs", None, None, "D", "D:program-binding-tables"),
    (GW + "loop_owner_instance.rs", {"read", "write", "exit"}, None, "C", "C:not-a-contract"),
    (GW + "loop_owner_instance.rs", None, None, "D", "D:program-binding-tables"),
    (GW + "loop_owner_property_keys.rs", None, None, "D", "D:program-binding-tables"),
    (GW + "legacy_descriptor_cells.rs", {"close"}, None, "B", "B:descriptor-close"),
    (GW, None, None, "C", "C:not-a-contract"),
    ("crates/qcore-contract/src/contract_views.rs", {"open"}, None, "C", "C:not-a-contract"),
    ("crates/qcore-contract/src/contract_views.rs", None, None, "D", "D:contract-relation-registry"),
    ("crates/qcore-contract/src/caller_frame.rs", None, None, "D", "D:caller-frame-table"),
    ("crates/qcore-contract/src/descriptor_observation.rs", None, r'"descriptor_\w+"', "C", "C:not-a-contract"),
    ("crates/qcore-contract/src/descriptor_observation.rs", None, None, "D", "D:descriptor-observation-calls"),
    ("crates/qcore-contract/src/", None, None, "C", "C:not-a-contract"),
    ("crates/qcore-verification/src/obligation_derivation.rs", None, None, "D", "D:chunkio-lifecycle-api"),
    ("crates/quirin-audit-plugin-libcurl/src/checker.rs", None, None, "D", "D:checker-bindings"),
    ("crates/quirin-source-analysis/src/condvar_join_census.rs", {"pthread_create"}, None, "B", "B:thread-spawn"),
    ("crates/quirin-source-analysis/src/lifecycle_census.rs", None, None, "D", "D:program-binding-tables"),
    ("crates/", None, None, "C", "C:not-a-contract"),
]


def universe(root):
    names, inputs = set(), []
    for qv in sorted(root.glob('providers/*/contracts/**/*.qv')):
        inputs.append(qv)
        for m in re.finditer(r'extern\s+fn\s+([A-Za-z_]\w*)', qv.read_text(errors='replace')):
            names.add(m.group(1))
    libc = root / 'providers/quirin-provider-libc/libc-names.txt'
    inputs.append(libc)
    for line in libc.read_text().splitlines():
        line = line.strip()
        if line and not line.startswith('#'):
            names.add(line.split()[0])
    return names, inputs


def strip_test_blocks(text):
    out, skip_depth, pending = [], None, False
    for ln in text.split('\n'):
        if skip_depth is not None:
            skip_depth += ln.count('{') - ln.count('}')
            out.append('')
            if skip_depth <= 0:
                skip_depth = None
            continue
        s = ln.strip()
        if s.startswith('#[cfg(test)]'):
            pending = True
            out.append('')
            continue
        if pending:
            pending = False
            if re.match(r'(pub(\(crate\))?\s+)?(mod\s+\w+\s*\{|fn\s)', s):
                skip_depth = ln.count('{') - ln.count('}')
                out.append('')
                if skip_depth <= 0 and '{' in ln:
                    skip_depth = None
                continue
        out.append(ln)
    return out


def classify(path, text, name):
    for prefix, names, lines, cls, group in RULES:
        if not (path == prefix or (prefix.endswith('/') and path.startswith(prefix))):
            continue
        if names is not None and name not in names:
            continue
        if lines is not None and not re.search(lines, text):
            continue
        return cls, group
    return None


def main():
    root = Path(sys.argv[1])
    out = sys.argv[sys.argv.index('--out') + 1] if '--out' in sys.argv else None
    names, inputs = universe(root)
    hits, unclassified = [], []
    for rs in sorted(root.glob('crates/*/src/**/*.rs')):
        inputs.append(rs)
        rel = rs.relative_to(root).as_posix()
        for no, ln in enumerate(strip_test_blocks(rs.read_text(errors='replace')), 1):
            if ln.strip().startswith('//'):
                continue
            for m in STR.finditer(ln):
                s = m.group(1)
                if s in names or BUILTIN.match(s):
                    c = classify(rel, ln, s)
                    if c is None:
                        unclassified.append((rel, no, s))
                    else:
                        hits.append({"file": rel, "line": no, "name": s, "class": c[0], "group": c[1]})
    digests = {p.relative_to(root).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in inputs}
    listing = ''.join(f"{d}  {p}\n" for p, d in sorted(digests.items()))
    crate = lambda h: h["file"].split('/')[1]
    by_file = collections.defaultdict(lambda: collections.defaultdict(list))
    for h in hits:
        by_file[h["file"]][(h["name"], h["class"], h["group"])].append(h["line"])
    report = {
        "schema": "rust-side-contract-migration-census/1",
        "inputs": {"files": len(digests), "sha256_of_listing": hashlib.sha256(listing.encode()).hexdigest()},
        "hits": len(hits),
        "unclassified": unclassified,
        "by_class": dict(sorted(collections.Counter(h["class"] for h in hits).items())),
        "by_crate": {c: dict(sorted(collections.Counter(h["class"] for h in hits if crate(h) == c).items()))
                     for c in sorted({crate(h) for h in hits})},
        "by_group": {g: {"count": sum(1 for h in hits if h["group"] == g),
                         "files": sorted({h["file"] for h in hits if h["group"] == g}),
                         "names": sorted({h["name"] for h in hits if h["group"] == g}),
                         "what": GROUPS[g]}
                     for g in GROUPS},
        "rows": [{"file": f, "name": n, "class": c, "group": g, "lines": sorted(ls)}
                 for f in sorted(by_file) for (n, c, g), ls in sorted(by_file[f].items())],
    }
    text = json.dumps(report, indent=1) + "\n"
    if out:
        Path(out).write_text(text)
        Path(out).with_suffix('.inputs.sha256').write_text(listing)
    else:
        sys.stdout.write(text)
    print(json.dumps({"hits": report["hits"], "by_class": report["by_class"],
                      "unclassified": len(unclassified)}), file=sys.stderr)
    return 1 if unclassified else 0


sys.exit(main())
