#!/usr/bin/env python3
"""recount.py [--defs DEFS_JSON] NAME=REPORT [NAME=REPORT ...] --
W44-CALLEE-NO-CORPUS-BODY's re-count. For each `current` report (opt-in current, fluent-bit-system, ...):

* every `call to uncontracted function F` leaf of an Unknown row whose F has
  no body in ANY analysed unit of ANY of the reports given (a function row
  named F anywhere counts as a body);
* grouped by callee, with the owning provider crate by the library prefix
  (the table below; an unmatched name is `unassigned`);
* per callee: its leaves, the Unknown rows naming it, and the rows it ALONE
  blocks (every diagnostic of the row is an uncontracted call to F).

With --defs (defs.py's output over the prepared tree), each callee is also
classed: `builtin` (a compiler builtin: RUST-SIDE-CONTRACT-MIGRATION phase
2), `libc` (the host's C library declares it: quirin-provider-libc),
`body-in-unit` (a header or `#include`d .c body: the calling unit has the
body, so it is NOT a no-body callee and is listed apart), `library` (a .c
body outside every analysed unit, or a known library prefix with no body in
the tree) and `unresolved` (no definition and no known owner: a call through
a parameter or field, which no declaration can name). The ranked table holds
every class but `body-in-unit`.

Writes JSON to stdout: the SHA-256 of every input, then per route the callee
table ranked by rows alone blocked, then leaves. The function name is read
after the leading text up to the first backquote-free identifier."""
import collections
import hashlib
import json
import re
import sys

LEAF = re.compile(r"call to uncontracted function `?([A-Za-z_]\w*)")

# Owning crate by name prefix (first match wins). Libc names go only to
# quirin-provider-libc; builtins to the compiler-builtins owner
# (RUST-SIDE-CONTRACT-MIGRATION phase 2).
OWNERS = [
    (r"__builtin_|__atomic_|__sync_", "compiler-builtins"),
    (r"cfl_", "quirin-provider-cfl"),
    (r"flb_|mk_list_|mk_event_", "quirin-provider-fluent-bit"),
    (r"cio_", "qcore-provider-chunkio"),
    (r"cmt_", "qcore-provider-cmetrics"),
    (r"ctr_", "qcore-provider-ctraces"),
    (r"mpack_", "quirin-provider-mpack"),
    (r"msgpack_", "quirin-provider-msgpack"),
    (r"rd_|rd_kafka|cJSON", "qcore-provider-librdkafka"),
    (r"mk_|event_|evutil_|evbuffer_|bufferevent_", "qcore-provider-libevent"),
    (r"onig|Onig", "quirin-provider-onigmo"),
    (r"curl_", "quirin-provider-libcurl"),
    (r"SSL_|X509|EVP_|BIO_|ERR_|OPENSSL_|CRYPTO_|PEM_|RAND_|HMAC|SHA\d|ASN1_|OBJ_|BN_|RSA_|EC_", "quirin-provider-openssl"),
    (r"fluent_otel|opentelemetry__", "quirin-provider-fluent-otel-proto"),
    (r"ZSTD_|zstd", "zstd (no crate)"),
    (r"deflate|inflate|crc32|adler32|compress|uncompress|gz", "zlib (no crate)"),
    (r"sasl_", "cyrus-sasl (no crate)"),
]


def owner(name: str) -> str:
    for pattern, crate in OWNERS:
        if re.match(pattern, name):
            return crate
    return "unassigned"


TEST_DIRS = re.compile(r"/(tests?|samples?|examples?|tools|dev)/")


def classify(name: str, defs: dict) -> str:
    if name.startswith("__builtin_"):
        return "builtin"
    entries = defs.get(name, [])
    if any(e[0] == "system" for e in entries):
        return "libc"
    if any(e[0] in ("header", "included") for e in entries):
        return "body-in-unit"
    real = [e for e in entries if e[0] == "source" and not TEST_DIRS.search("/" + e[1])]
    if real or owner(name) != "unassigned":
        return "library"
    return "unresolved"


def digest(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    args = sys.argv[1:]
    defs = {}
    defs_path = None
    if args[:1] == ["--defs"]:
        defs_path = args[1]
        defs = json.load(open(defs_path))
        args = args[2:]
    routes = [arg.split("=", 1) for arg in args]
    data = {name: json.load(open(path)) for name, path in routes}
    bodies = set()
    for report in data.values():
        for unit in report["units"]:
            for function in unit["functions"]:
                bodies.add(function["function"])
    out = {"inputs": {name: {"path": path, "sha256": digest(path)} for name, path in routes},
           "routes": {}}
    if defs_path:
        out["inputs"]["defs"] = {"path": defs_path, "sha256": digest(defs_path)}
    for name, report in data.items():
        leaves = collections.Counter()
        rows = collections.Counter()
        alone = collections.Counter()
        sole_rows = collections.defaultdict(list)
        status = collections.Counter()
        row_names = collections.defaultdict(set)
        for unit in report["units"]:
            for function in unit["functions"]:
                status[function["status"]] += 1
                if function["status"] != "Unknown":
                    continue
                descriptions = [d["description"] for d in function["diagnostics"]]
                names = [m.group(1) for d in descriptions for m in [LEAF.search(d)] if m]
                open_names = [n for n in names if n not in bodies]
                for callee in open_names:
                    leaves[callee] += 1
                for callee in set(open_names):
                    rows[callee] += 1
                    row_names[callee].add(f'{unit["file"]}::{function["function"]}')
                if names and len(names) == len(descriptions) and len(set(names)) == 1 \
                        and names[0] not in bodies:
                    alone[names[0]] += 1
                    sole_rows[names[0]].append(f'{unit["file"]}::{function["function"]}')
        def own(callee):
            cls = classify(callee, defs) if defs else None
            return "quirin-provider-libc" if cls == "libc" else owner(callee)

        table = [
            {"callee": callee, "class": classify(callee, defs) if defs else None,
             "owner": own(callee), "leaves": leaves[callee],
             "rows": rows[callee], "alone": alone[callee],
             "alone_rows": sorted(sole_rows[callee]), "_rows": row_names[callee]}
            for callee in leaves
        ]
        apart = [r for r in table if r["class"] == "body-in-unit"]
        table = [r for r in table if r["class"] != "body-in-unit"]
        table.sort(key=lambda r: (-r["alone"], -r["leaves"], r["callee"]))
        apart.sort(key=lambda r: (-r["alone"], -r["leaves"], r["callee"]))
        by_owner = collections.defaultdict(lambda: {"callees": 0, "leaves": 0, "alone": 0})
        for r in table:
            by_owner[r["owner"]]["callees"] += 1
            by_owner[r["owner"]]["leaves"] += r["leaves"]
            by_owner[r["owner"]]["alone"] += r["alone"]
        out["routes"][name] = {
            "status": dict(sorted(status.items())),
            "callees": len(table),
            "leaves": sum(r["leaves"] for r in table),
            "rows_naming_one": len({row for r in table for row in r.pop("_rows")}),
            "rows_alone_blocked": sum(r["alone"] for r in table),
            "body_in_unit": {"callees": len(apart), "leaves": sum(r["leaves"] for r in apart),
                             "alone": sum(r["alone"] for r in apart)},
            "by_owner": dict(sorted(by_owner.items())),
            "by_class": dict(sorted(collections.Counter(r["class"] for r in table).items())) if defs else None,
            "table": table,
            "body_in_unit_table": [{k: v for k, v in r.items() if k != "_rows"} for r in apart],
        }
    json.dump(out, sys.stdout, indent=1)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
