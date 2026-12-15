#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FQ-45 (FB-LEDGER-SIGNEDNESS-SITES): the checked reading of the two backlog
signedness sites.

    python3 signedness.py FLUENT_BIT_GIT REVISION OUT.json [PATH|OLD|NEW ...]

Each optional PATH|OLD|NEW replaces the one occurrence of OLD in PATH's text
before it is read: the mutation controls of controls.py.

FLUENT_BIT_GIT is a Fluent Bit clone. The script only runs ``git show`` and
``git grep`` at REVISION; it never checks out or writes there. It checks:

* the store-type premise (P-LEDGER-STORE-TYPE): ``sb.c``'s ``chunk_size`` is a
  ``size_t`` fed by ``cio_chunk_get_real_size``'s ``ssize_t``; that function
  returns ``-1`` only when the stream's type is neither ``CIO_STORE_MEM`` nor
  ``CIO_STORE_FS`` and otherwise a ``size_t`` field or ``size_t`` function
  result; ``cio_chunk_open`` returns a chunk only when one of those two
  branches opened a backend; and, over the files that name a chunkio chunk or
  stream, nothing else writes a chunk's ``st`` or a stream's ``type`` or
  creates either object;
* the release precondition: ``sb_release_output_queue_space`` compares a
  ``size_t`` sum with its ``ssize_t *required_space`` and writes the remainder
  back, and its only call is guarded by ``required_space_remainder > 0`` on an
  ``ssize_t`` remainder.

At Fluent Bit 046accf6 (the pinned revision of FB-BACKLOG-ACCOUNTING) it also
requires the census's SHA-256 pins and the cited line numbers. Exit 0 when
every check holds; 1 otherwise, naming each failure. A failure is a reading
that no longer holds, never a defect claim.
"""

import hashlib
import json
import re
import subprocess
import sys

REPO, REVISION, OUT = sys.argv[1], sys.argv[2], sys.argv[3]
MUTATIONS = [arg.split("|", 2) for arg in sys.argv[4:]]
PINNED = "046accf6aded7906f66a1baf0202da349e521736"

SB = "plugins/in_storage_backlog/sb.c"
IC = "src/flb_input_chunk.c"
CHUNK_C = "lib/chunkio/src/cio_chunk.c"
CHUNK_H = "lib/chunkio/include/chunkio/cio_chunk.h"
STREAM_C = "lib/chunkio/src/cio_stream.c"
FILE_C = "lib/chunkio/src/cio_file.c"
FILE_H = "lib/chunkio/include/chunkio/cio_file.h"
MEMFS_H = "lib/chunkio/include/chunkio/cio_memfs.h"
COMPAT_H = "lib/chunkio/include/chunkio/chunkio_compat.h"
STORAGE_C = "src/flb_storage.c"

# FB-BACKLOG-ACCOUNTING census.json pins (the files it read at 046accf6).
CENSUS_SHA256 = {
    SB: "705012c176a27a34d0d101c40bc4b28eb7e5ef35595a40b20c2a3a2b8670cf04",
    IC: "0fdf7af3f6b976c7790fb6ded755e5f4cd20ea813cb7d868907a3c16eb10db8d",
    FILE_C: "1c3eb285307108deb2b22c68cf282c0121619a35bbe36adc216f276d51925257",
    CHUNK_C: "8f6064c742b3fcc53d75b66dbd07d5c7f03d2f245ec7716f8605a2c3a6efd6c8",
    STREAM_C: "5226efb40578e3fc78de3c57cdb9e9e6adfa17b5d3aa2252c9545a7b777a2634",
}

# The lines the follow-up and this report cite, at 046accf6.
PINNED_LINES = {
    "sb.chunk_size_decl": 299,
    "sb.chunk_size_assign": 317,
    "sb.chunk_size_negative_test": 319,
    "chunk.real_size_def": 336,
    "chunk.real_size_minus_one": 360,
    "chunk.open_def": 30,
    "chunk.open_st": 68,
    "chunk.open_fs_backend": 81,
    "chunk.open_mem_backend": 85,
    "chunk.open_null_backend": 88,
    "stream.type_store": 162,
    "sb.release_def": 525,
    "sb.release_param": 526,
    "sb.released_decl": 531,
    "sb.released_zero": 549,
    "sb.released_add": 554,
    "sb.release_compare": 570,
    "sb.release_remainder": 575,
    "ic.remainder_decl": 1107,
    "ic.remainder_guard": 1127,
    "ic.release_call": 1128,
}

CHUNKIO_SCOPE = ["src", "plugins", "include", "lib/chunkio/src", "lib/chunkio/include"]

sha = {}
failures = []
checks = []
lines_found = {}


def git(*args):
    return subprocess.run(["git", "-C", REPO, *args], check=True, capture_output=True,
                          text=True).stdout


def read(path):
    text = git("show", f"{REVISION}:{path}")
    sha[path] = hashlib.sha256(text.encode()).hexdigest()
    for target, old, new in MUTATIONS:
        if target == path:
            if text.count(old) != 1:
                raise SystemExit(f"mutation {old!r} does not occur once in {path}")
            text = text.replace(old, new)
    return text.split("\n")


def check(cid, holds, detail):
    checks.append({"id": cid, "holds": bool(holds), "detail": detail})
    if not holds:
        failures.append(f"{cid}: {detail}")


def body(lines, signature_re):
    """1-based (start, end) of the one definition whose first line matches
    (prototypes, which reach `;` before `{`, are skipped), by brace matching
    from its first `{`; None if absent or ambiguous."""
    spans = []
    for i, line in enumerate(lines):
        if not re.match(signature_re, line):
            continue
        depth = 0
        opened = False
        for j in range(i, len(lines)):
            if not opened and ";" in lines[j] and "{" not in lines[j]:
                break
            for ch in lines[j]:
                if ch == "{":
                    depth += 1
                    opened = True
                elif ch == "}":
                    depth -= 1
            if opened and depth == 0:
                spans.append((i + 1, j + 1))
                break
    return spans[0] if len(spans) == 1 else None


def find(lines, span, needle_re, key, count=1):
    """The 1-based lines inside span matching needle_re; record the first
    under key and require exactly `count` matches."""
    lo, hi = span
    hits = [n for n in range(lo, hi + 1) if re.search(needle_re, lines[n - 1])]
    check(key, len(hits) == count, f"{needle_re!r} in lines {lo}-{hi}: {hits}")
    if hits:
        lines_found[key] = hits[0]
    return hits


def require_body(lines, signature_re, key):
    span = body(lines, signature_re)
    check(key, span is not None, f"exactly one definition matching {signature_re!r}")
    if span:
        lines_found[key] = span[0]
    return span


# ---------------------------------------------------------------------------
# 1. The store-type premise
# ---------------------------------------------------------------------------
sb = read(SB)
span = require_body(sb, r"^static int sb_append_chunk_to_segregated_backlogs\(", "sb.append_def")
if span:
    find(sb, span, r"^\s*size_t\s+chunk_size;", "sb.chunk_size_decl")
    find(sb, span, r"^\s*chunk_size = cio_chunk_get_real_size\(target_chunk\);", "sb.chunk_size_assign")
    find(sb, span, r"^\s*if \(chunk_size < 0\) \{", "sb.chunk_size_negative_test")
    find(sb, span, r"\bchunk_size\s*=[^=]", "sb.chunk_size_single_store")

check("chunk_h.real_size_ssize_t",
      "ssize_t cio_chunk_get_real_size(struct cio_chunk *ch);" in read(CHUNK_H),
      "cio_chunk_get_real_size is declared to return ssize_t")

chunk = read(CHUNK_C)
span = require_body(chunk, r"^ssize_t cio_chunk_get_real_size\(struct cio_chunk \*ch\)", "chunk.real_size_def")
if span:
    lo, hi = span
    returns = [(n, chunk[n - 1].strip()) for n in range(lo, hi + 1) if "return" in chunk[n - 1]]
    check("chunk.real_size_returns",
          [r for _, r in returns] == ["return mf->buf_len;", "return cio_file_real_size(cf);",
                                      "return cf->fs_size;", "return -1;"],
          f"the body's returns are buf_len, cio_file_real_size, fs_size, -1: {returns}")
    mem = find(chunk, span, r"^\s*if \(type == CIO_STORE_MEM\) \{", "chunk.real_size_mem_branch")
    fs = find(chunk, span, r"^\s*else if \(type == CIO_STORE_FS\) \{", "chunk.real_size_fs_branch")
    minus = find(chunk, span, r"^\s*return -1;", "chunk.real_size_minus_one")
    find(chunk, span, r"^\s*type = ch->st->type;", "chunk.real_size_type_read")
    # `return -1;` is the function's last statement, after the if/else-if
    # chain, at the function's own indentation: reached only when neither
    # branch's test held (each branch returns).
    if mem and fs and minus:
        check("chunk.real_size_minus_one_after_chain",
              mem[0] < fs[0] < minus[0] and minus[0] == hi - 1
              and chunk[minus[0] - 1].startswith("    return"),
              f"return -1 at {minus[0]} closes the chain {mem[0]}/{fs[0]}, body ends {hi}")

check("memfs_h.buf_len_size_t", re.search(r"^\s*size_t buf_len;", "\n".join(read(MEMFS_H)), re.M),
      "cio_memfs.buf_len is size_t")
file_h = "\n".join(read(FILE_H))
check("file_h.fs_size_size_t", re.search(r"^\s*size_t fs_size;", file_h, re.M),
      "cio_file.fs_size is size_t")
check("file_h.real_size_size_t", "size_t cio_file_real_size(struct cio_file *cf);" in file_h,
      "cio_file_real_size is declared to return size_t")
cfile = read(FILE_C)
span = require_body(cfile, r"^size_t cio_file_real_size\(struct cio_file \*cf\)", "file.real_size_def")
if span:
    lo, hi = span
    returns = [cfile[n - 1].strip() for n in range(lo, hi + 1) if "return" in cfile[n - 1]]
    check("file.real_size_returns", returns == ["return 0;", "return file_size;"],
          f"cio_file_real_size returns 0 on a failed size read, else its size_t: {returns}")
    find(cfile, span, r"^\s*size_t\s+file_size;", "file.real_size_size_t_local")

span = require_body(chunk, r"^struct cio_chunk \*cio_chunk_open\(", "chunk.open_def")
if span:
    find(chunk, span, r"^\s*void \*backend = NULL;", "chunk.open_backend_null")
    find(chunk, span, r"(?<![>.\w])backend\s*=[^=]", "chunk.open_backend_writes", count=3)
    find(chunk, span, r"^\s*ch->st = st;", "chunk.open_st")
    fsb = find(chunk, span, r"^\s*backend = cio_file_open\(", "chunk.open_fs_backend")
    memb = find(chunk, span, r"^\s*backend = cio_memfs_open\(", "chunk.open_mem_backend")
    null = find(chunk, span, r"^\s*if \(!backend\) \{", "chunk.open_null_backend")
    ret = find(chunk, span, r"^\s*return ch;", "chunk.open_return_ch")
    if fsb and memb and null and ret:
        check("chunk.open_branches",
              re.match(r"^\s*if \(st->type == CIO_STORE_FS\) \{", chunk[fsb[0] - 2])
              and re.match(r"^\s*else if \(st->type == CIO_STORE_MEM\) \{", chunk[memb[0] - 3])
              and fsb[0] < memb[0] < null[0] < ret[0],
              "backend is opened only under the FS and MEM tests, then tested before return ch")
        tail = [chunk[n - 1].strip() for n in range(null[0], null[0] + 6)]
        check("chunk.open_null_returns_null", tail[-1] == "}" and tail[-2] == "return NULL;",
              f"a NULL backend frees the chunk and returns NULL: {tail}")

stream = read(STREAM_C)
span = require_body(stream, r"^struct cio_stream \*cio_stream_create\(", "stream.create_def")
if span:
    find(stream, span, r"^\s*st->type = type;", "stream.type_store")

# Writers: over every file in scope that names a chunkio chunk or stream, the
# only `st` store is cio_chunk_open's, the only `type` store into a chunkio
# stream is cio_stream_create's (flb_storage.c's is a flb_storage_input), no
# chunk or stream object is declared by value and both are allocated only by
# their constructors. Writes through memcpy, aliasing casts or code outside the
# scope are not read (trust boundary 28 with P-LEDGER-ABI).
listed = git("grep", "-l", "-E", r"cio_stream|cio_chunk", REVISION, "--", *CHUNKIO_SCOPE)
scope_files = sorted(line.split(":", 1)[1] for line in listed.splitlines() if line)
st_writes, type_writes, objects, allocations, copies = [], [], [], [], []
for path in scope_files:
    for n, line in enumerate(read(path), 1):
        if re.search(r"(->|\.)st\s*=[^=]", line):
            st_writes.append(f"{path}:{n}")
        if re.search(r"(->|\.)type\s*=[^=]", line):
            type_writes.append((f"{path}:{n}", line.strip()))
        if re.search(r"struct cio_(chunk|stream)\s+[A-Za-z_]\w*\s*(;|=|\[)", line):
            objects.append(f"{path}:{n}")
        if re.search(r"sizeof\(\s*struct cio_(chunk|stream)\s*\)", line):
            allocations.append(f"{path}:{n}")
        if re.search(r"memcpy\([^;]*struct cio_(chunk|stream)\b", line):
            copies.append(f"{path}:{n}")
chunk_line = lines_found.get("chunk.open_st")
stream_line = lines_found.get("stream.type_store")
check("writers.st", st_writes == [f"{CHUNK_C}:{chunk_line}"], f"st stores: {st_writes}")
# The other `type` stores in scope, each into a struct that is not a chunkio
# stream (an unlisted store fails the reading).
NOT_A_STREAM = {
    "ctxt->limit.type = FLB_CHUNK_TRACE_LIMIT_TIME;": "src/flb_chunk_trace.c",
    "ctxt->limit.type = FLB_CHUNK_TRACE_LIMIT_COUNT;": "src/flb_chunk_trace.c",
    "config->event_thread_init.type = FLB_ENGINE_EV_THREAD_ENGINE;": "src/flb_engine.c",
    "config->notification_event.type = FLB_ENGINE_EV_NOTIFICATION;": "src/flb_engine.c",
    "si->type = in->storage_type;": STORAGE_C,
}
expected_type = f"{STREAM_C}:{stream_line}"
others = [(at, text) for at, text in type_writes if at != expected_type]
storage_si = "\n".join(read(STORAGE_C))
check("writers.type",
      expected_type in {at for at, _ in type_writes}
      and all(NOT_A_STREAM.get(text) == at.split(":")[0] for at, text in others)
      and re.search(r"^\s*struct flb_storage_input \*si;", storage_si, re.M)
      and not re.search(r"struct cio_stream\s*\*\s*si\b", storage_si),
      f"type stores: {type_writes}")
check("writers.objects", objects == [], f"by-value chunk/stream objects: {objects}")
check("writers.allocations",
      allocations == [f"{CHUNK_C}:{lines_found.get('chunk.open_def', 0) + 31}",
                      f"{STREAM_C}:{lines_found.get('stream.create_def', 0) + 44}"],
      f"sizeof(struct cio_chunk|cio_stream): {allocations}")
check("writers.copies", copies == [], f"memcpy of a chunk/stream: {copies}")

check("compat.ssize_t", "typedef SSIZE_T ssize_t;" in read(COMPAT_H),
      "on Windows chunkio's ssize_t is SSIZE_T (pointer-width, as size_t)")

# ---------------------------------------------------------------------------
# 2. The release requirement
# ---------------------------------------------------------------------------
span = require_body(sb, r"^int sb_release_output_queue_space\(", "sb.release_def")
if span:
    lo, hi = span
    check("sb.release_param", re.match(r"^\s*ssize_t\s+\*required_space\)", sb[lo]),
          f"the second parameter is ssize_t *required_space: {sb[lo].strip()!r}")
    lines_found["sb.release_param"] = lo + 1
    find(sb, span, r"^\s*size_t\s+released_space;", "sb.released_decl")
    find(sb, span, r"^\s*released_space = 0;", "sb.released_zero")
    find(sb, span, r"^\s*released_space \+= chunk->size;", "sb.released_add")
    find(sb, span, r"^\s*if \(released_space >= \*required_space\) \{", "sb.release_compare")
    find(sb, span, r"^\s*\*required_space -= released_space;", "sb.release_remainder")
    find(sb, span, r"required_space", "sb.release_requirement_uses", count=3)
    find(sb, span, r"\breleased_space\s*(=|\+=|-=)[^=]", "sb.released_writes", count=2)
check("sb.chunk_size_field",
      re.search(r"struct sb_out_chunk \{[^}]*\n\s*size_t\s+size;", "\n".join(sb)),
      "sb_out_chunk.size is size_t")

holders = git("grep", "-l", "sb_release_output_queue_space(", REVISION, "--", "*.c", "*.h")
sites = []
for holder in sorted(line.split(":", 1)[1] for line in holders.splitlines() if line):
    sites += [f"{holder}:{n}:{text}" for n, text in enumerate(read(holder), 1)
              if "sb_release_output_queue_space(" in text]
call_sites = [s for s in sites if not re.search(r":\d+:\s*(extern\s+)?int sb_release_output_queue_space\(", s)]
ic = read(IC)
check("ic.single_call", len(call_sites) == 1 and call_sites[0].startswith(f"{IC}:"),
      f"one call of sb_release_output_queue_space: {call_sites}")
if len(call_sites) == 1 and call_sites[0].startswith(f"{IC}:"):
    n = int(call_sites[0].split(":")[1])
    lines_found["ic.release_call"] = n
    check("ic.remainder_guard", ic[n - 2].strip() == "if (required_space_remainder > 0) {",
          f"the call's guard: {ic[n - 2].strip()!r}")
    lines_found["ic.remainder_guard"] = n - 1
    check("ic.release_argument", ic[n].strip() == "&required_space_remainder);",
          f"the argument: {ic[n].strip()!r}")
    span = require_body(ic, r"^int flb_input_chunk_release_space_compound\(", "ic.compound_def")
    if span:
        check("ic.call_in_compound", span[0] <= n <= span[1], f"call {n} in {span}")
        find(ic, span, r"^\s*ssize_t\s+required_space_remainder;", "ic.remainder_decl")

# ---------------------------------------------------------------------------
# Pinned revision: digests and cited lines
# ---------------------------------------------------------------------------
resolved = git("rev-parse", f"{REVISION}^{{commit}}").strip()
if resolved == PINNED:
    for path, digest in CENSUS_SHA256.items():
        check(f"pin.{path}", sha.get(path) == digest, f"{sha.get(path)} == census {digest}")
    for key, line in PINNED_LINES.items():
        check(f"line.{key}", lines_found.get(key) == line, f"{lines_found.get(key)} == {line}")

result = {
    "schema": "fq-45-signedness-reading/1",
    "revision": resolved,
    "pinned": resolved == PINNED,
    "mutations": MUTATIONS,
    "sha256": dict(sorted(sha.items())),
    "scope_files": len(scope_files),
    "lines": dict(sorted(lines_found.items())),
    "checks": checks,
    "failures": failures,
    "holds": not failures,
}
with open(OUT, "w", encoding="utf-8") as out:
    json.dump(result, out, indent=1, sort_keys=True)
    out.write("\n")
for failure in failures:
    print("FAIL", failure)
print(f"{len(checks)} checks, {len(failures)} failures at {resolved}")
sys.exit(1 if failures else 0)
