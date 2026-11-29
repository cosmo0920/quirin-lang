#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FB-MBL-PINNED-BODIES: the log calls' ledger effect, read from the bodies.

Computes the call closure of the functions a Fluent Bit 046accf6 log
statement calls (``flb_log_check``, ``flb_log_print``, ``flb_input_name``, and
the plugin-log pair ``flb_log_check_level``/``flb_log_suppress_check``) from
Clang's typed AST of the pinned production build, and fails unless:

* every call in the closure is direct (no function pointer);
* every function without a body in the build is on the libc/POSIX leaf list
  below (none of which calls back into the program);
* no function in the closure assigns, compound-assigns, increments or
  decrements a member named in ``LEDGER_FIELDS``;
* no function in the closure is a chunk, storage, task, engine, filter,
  stream-processor or input-instance function (``FORBIDDEN_PREFIXES``): every
  call that changes an input stream's content is a ChunkIO chunk write reached
  through ``flb_input_chunk_*`` (r88's CENSUS.md section 2).

The SHA-256 of every source file whose AST was read is recorded. Usage:
``log_closure.py <prepared fb-046accf6 directory> <out.json>``; exit 0 means
every check held. Writes are read syntactically: a write through an alias of
a ledger field (memset or memcpy over an instance) is outside it, as in r88's
census (stated premise P-MBL-CENSUS-SYNTACTIC).
"""

from __future__ import annotations

import hashlib
import json
import re
import shlex
import subprocess
import sys
from pathlib import Path

ROOTS = [
    "flb_log_check",
    "flb_log_print",
    "flb_input_name",
    "flb_log_check_level",
    "flb_log_suppress_check",
]
ROOT_UNIT = "src/flb_input_chunk.c"
LEDGER_FIELDS = {
    "mem_chunks_size",
    "mem_buf_status",
    "mem_buf_limit",
    "storage_buf_status",
    "rate_gate_status",
}
FORBIDDEN_PREFIXES = (
    "cio_",
    "flb_input_",
    "input_chunk_",
    "flb_task_",
    "flb_storage_",
    "flb_engine_",
    "flb_filter_",
    "flb_sp_",
    "flb_output_",
    "flb_router_",
)
ALLOWED_FLB_INPUT = {"flb_input_name"}
# Bodies outside the build: libc, POSIX threads and the compiler's builtins.
# None of them takes a callback.
LEAVES = {
    "__builtin_va_start", "__builtin_va_end", "__builtin_expect",
    "__builtin_memcpy", "__builtin_memset", "__builtin_object_size",
    "__errno_location", "abort", "calloc", "clock_gettime", "fflush",
    "fprintf", "fputs", "free", "fwrite", "getpid", "gettimeofday",
    "gmtime_r", "localtime_r", "malloc", "memcpy", "memmove", "memset",
    "perror", "pthread_getspecific", "pthread_mutex_lock",
    "pthread_mutex_unlock", "pthread_self", "read", "realloc", "snprintf",
    "strerror", "strerror_r", "strftime", "strlen", "strncpy", "time",
    "timespec_get", "vfprintf", "vsnprintf", "write", "atomic_load",
    "__atomic_load_n", "__atomic_store_n", "__atomic_fetch_add",
    "__c11_atomic_load", "__c11_atomic_store", "__c11_atomic_fetch_add",
    "__c11_atomic_compare_exchange_strong", "__c11_atomic_compare_exchange_weak",
    "__c11_atomic_exchange", "isatty", "strcmp", "strncmp", "__builtin_assume",
    "__builtin_ia32_pshufd", "__builtin_ia32_pmuludq128", "__builtin_rotateleft64",
}


def strip(node: dict) -> dict:
    while node.get("kind") in {"ParenExpr", "ImplicitCastExpr", "CStyleCastExpr"} and node.get("inner"):
        node = node["inner"][0]
    return node


def walk(node, visit):
    if isinstance(node, dict):
        visit(node)
        for child in node.get("inner", []) or []:
            walk(child, visit)


class Build:
    def __init__(self, prepared: Path) -> None:
        self.source = prepared / "fluent-bit-clang-source"
        database = prepared / "fluent-bit-clang-production" / "compile_commands.json"
        self.commands = {}
        for entry in json.loads(database.read_text()):
            if "fluent_bit_shared_EXPORTS" in entry["command"]:
                continue
            self.commands.setdefault(entry["file"], entry)
        self.hashes: dict[str, str] = {}
        self.cache: dict[tuple[str, str], dict | None] = {}

    def definition(self, unit: str, name: str) -> dict | None:
        key = (unit, name)
        if key in self.cache:
            return self.cache[key]
        entry = self.commands[unit]
        args = shlex.split(entry["command"])
        cut = args.index("-o")
        del args[cut : cut + 2]
        if "-c" in args:
            args.remove("-c")
        args += ["-fsyntax-only", "-Xclang", "-ast-dump=json", "-Xclang", f"-ast-dump-filter={name}"]
        output = subprocess.run(args, cwd=entry["directory"], capture_output=True, text=True, check=True).stdout
        found = None
        decoder = json.JSONDecoder()
        at = 0
        while at < len(output):
            while at < len(output) and output[at].isspace():
                at += 1
            if at >= len(output):
                break
            node, at = decoder.raw_decode(output, at)
            if (
                node.get("kind") == "FunctionDecl"
                and node.get("name") == name
                and any(child.get("kind") == "CompoundStmt" for child in node.get("inner", []))
            ):
                found = node
        self.cache[key] = found
        self.hashes.setdefault(unit, hashlib.sha256(Path(unit).read_bytes()).hexdigest())
        return found

    def defining_unit(self, name: str) -> str | None:
        pattern = re.compile(rf"^[A-Za-z_].*[\s*]{re.escape(name)}\s*\([^;]*$")
        hits = []
        for path in self.commands:
            text = Path(path).read_text(errors="replace")
            if name not in text:
                continue
            for line in text.splitlines():
                if pattern.match(line):
                    hits.append(path)
                    break
        return hits[0] if len(hits) == 1 else (None if not hits else min(hits))


def main() -> int:
    prepared, out = Path(sys.argv[1]), Path(sys.argv[2])
    build = Build(prepared)
    root_unit = str(build.source / ROOT_UNIT)
    queue = [(name, root_unit) for name in ROOTS]
    closure: dict[str, dict] = {}
    leaves: set[str] = set()
    failures: list[str] = []
    while queue:
        name, unit = queue.pop(0)
        if name in closure or name in leaves:
            continue
        node = build.definition(unit, name)
        if node is None:
            other = build.defining_unit(name)
            if other is not None and other != unit:
                unit = other
                node = build.definition(unit, name)
        if node is None:
            leaves.add(name)
            if name not in LEAVES:
                failures.append(f"leaf {name} is not on the libc/POSIX leaf list")
            continue
        callees: set[str] = set()
        writes: list[str] = []

        def visit(expr: dict) -> None:
            kind = expr.get("kind")
            if kind == "CallExpr":
                callee = strip(expr["inner"][0])
                ref = callee.get("referencedDecl", {})
                if callee.get("kind") == "DeclRefExpr" and ref.get("kind") == "FunctionDecl":
                    callees.add(ref["name"])
                else:
                    failures.append(f"{name}: indirect call")
            elif kind in {"BinaryOperator", "CompoundAssignOperator", "UnaryOperator"}:
                opcode = expr.get("opcode", "")
                if kind == "BinaryOperator" and opcode != "=":
                    return
                if kind == "UnaryOperator" and opcode not in {"++", "--"}:
                    return
                place = strip(expr["inner"][0])
                if place.get("kind") == "MemberExpr" and place.get("name") in LEDGER_FIELDS:
                    writes.append(place["name"])

        walk(node, visit)
        if writes:
            failures.append(f"{name}: writes {sorted(set(writes))}")
        if name.startswith(FORBIDDEN_PREFIXES) and name not in ALLOWED_FLB_INPUT:
            failures.append(f"{name}: forbidden function in the closure")
        closure[name] = {
            "unit": str(Path(unit).relative_to(build.source)),
            "callees": sorted(callees),
        }
        queue.extend((callee, unit) for callee in sorted(callees))
    record = {
        "schema": "fb-mbl-log-closure/1",
        "revision": "046accf6",
        "roots": ROOTS,
        "ledger_fields": sorted(LEDGER_FIELDS),
        "forbidden_prefixes": list(FORBIDDEN_PREFIXES),
        "closure": dict(sorted(closure.items())),
        "leaves": sorted(leaves),
        "inputs_sha256": {
            str(Path(path).relative_to(build.source)): digest
            for path, digest in sorted(build.hashes.items())
        },
        "failures": failures,
    }
    out.write_text(json.dumps(record, indent=1) + "\n")
    print(f"closure {len(closure)} functions, {len(leaves)} leaves, {len(failures)} failures")
    for failure in failures:
        print("FAIL", failure)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
