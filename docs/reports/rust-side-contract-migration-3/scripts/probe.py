#!/usr/bin/env python3
"""probe.py TREE FB_SOURCE CENSUS_JSON -- RUST-SIDE-CONTRACT-MIGRATION phase 3's probe.

Run at base (TREE a `git archive` of 49f268f62, CENSUS_JSON phase 1's
census.py over it). For each item of the card's scope it reports what the
Rust source states, who owns the names (rule 10j: quirin-provider-libc's
libc-names.txt; librdkafka's `rd_*` in qcore-provider-librdkafka), what the
providers already declare, and, for the byte writers, the seven Rust lists
side by side (the reconciliation the brief asks for before any move).

  errno       null_deref/ast.rs `is_errno_location`: its names, which are
              libc names, any provider declaration of them (custody or
              bounds), and whether libc has a bounds module declaring a
              non-null result.
  zero        constructed_state.rs `ZEROING_ALLOCATORS`, rd_calloc's body in
              the Fluent Bit checkout, any module stating
              `result_zero_filled`.
  close       legacy_descriptor_cells.rs statement_step's callee literal, any
              module stating `closes_descriptor_argument`.
  bytes       every B:byte-writer census hit by file, and the union.

Prints one JSON object; exit 0 when every moved name has one owner and no
provider states the fact yet, 1 otherwise.
"""
import collections
import json
import re
import sys
from pathlib import Path

tree, fb, census = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
gw = tree / "crates/qcore-c-gateway/src"
listed = {line.strip() for line in
          (tree / "providers/quirin-provider-libc/libc-names.txt").read_text().splitlines()
          if line.strip() and not line.startswith("#")}


def strip(text):
    return re.sub(r"//[^\n]*", "", text)


DECL = re.compile(r"extern\s+fn\s+(\w+)\s*\((.*?)\)\s*->\s*([^\n]+?)\s*\ncontract\s*\{(.*?)\};", re.S)
modules = []
for path in sorted((tree / "providers").glob("*/contracts/**/*.qv")):
    crate = path.relative_to(tree / "providers").parts[0]
    module = str(path.relative_to(tree / "providers" / crate / "contracts"))
    modules.append((crate, module, strip(path.read_text())))


def declarations(name):
    out = []
    for crate, module, text in modules:
        for found, _, result, body in DECL.findall(text):
            if found == name:
                kind = "bounds" if "bounds_contract_v1" in body else (
                    "resource" if "resource_contract_v1" in body else "other")
                out.append({"crate": crate, "module": module, "kind": kind,
                            "result": result.strip(),
                            "nonnull_result": "nonnull_result()" in body})
    return out


def stating(fact):
    return [f"{c}/{m}" for c, m, t in modules if re.search(rf"\b{fact}\s*==", t)]


load_path = json.loads((tree / "providers/contract-load-path.json").read_text())
libc = next(c for c in load_path["crates"] if c["name"] == "quirin-provider-libc")

ast = (gw / "null_deref/ast.rs").read_text()
errno_fn = re.search(r"fn is_errno_location\(name: &str\) -> bool \{\s*matches!\(name, ([^)]*)\)", ast)
errno_names = re.findall(r'"([^"]+)"', errno_fn.group(1)) if errno_fn else []
errno = {
    "rust_names": errno_names,
    "libc_names": [n for n in errno_names if n in listed],
    "not_libc_names": [n for n in errno_names if n not in listed],
    "declarations": {n: declarations(n) for n in errno_names},
    "libc_bounds_view": libc["bounds_view"],
    "walk_label": "c11-7.5p2-errno" in (gw / "null_deref/walk.rs").read_text(),
}

cs = (gw / "constructed_state.rs").read_text()
table = re.search(r"ZEROING_ALLOCATORS: \[&str; \d+\] = \[(.*?)\];", cs, re.S)
zero_names = re.findall(r'"([^"]+)"', table.group(1)) if table else []
rd_h = sorted(fb.glob("lib/librdkafka-*/src/rd.h"))
rd_body = None
if rd_h:
    text = rd_h[0].read_text()
    match = re.search(r"static RD_INLINE RD_UNUSED void \*rd_calloc\(size_t num, size_t sz\) \{(.*?)\n\}", text, re.S)
    if match:
        start = text[: match.start()].count("\n") + 1
        rd_body = {"file": str(rd_h[0].relative_to(fb)), "line": start,
                   "body": [line.strip() for line in match.group(1).strip().splitlines()]}
zero = {
    "rust_names": zero_names,
    "owners": {n: ("quirin-provider-libc" if n in listed else
                   "qcore-provider-librdkafka" if n.startswith("rd_") else None)
               for n in zero_names},
    "rd_calloc_body": rd_body,
    "modules_stating_result_zero_filled": stating("result_zero_filled"),
}

cells = (gw / "legacy_descriptor_cells.rs").read_text()
close_literal = re.findall(r'&& callee == "(\w+)"', cells)
close = {
    "rust_names": close_literal,
    "libc_names": [n for n in close_literal if n in listed],
    "declarations": {n: declarations(n) for n in close_literal},
    "modules_stating_closes_descriptor_argument": stating("closes_descriptor_argument"),
}

rows = json.loads(census.read_text())["rows"]
per = collections.defaultdict(set)
for row in rows:
    if row["group"] == "B:byte-writer":
        per[row["file"].split("/src/", 1)[1]].add(row["name"])
union = sorted(set().union(*per.values())) if per else []
bytes_ = {
    "lists": {f: sorted(n) for f, n in sorted(per.items())},
    "union": union,
    "in_every_list": sorted(set.intersection(*per.values())) if per else [],
    "libc_names": [n for n in union if n in listed],
    "builtins": [n for n in union if n.startswith("__builtin")],
    "groups": {g: d["count"] for g, d in json.loads(census.read_text())["by_group"].items()
               if g in ("A:errno-location-nonnull", "B:zero-filled-allocation",
                        "B:descriptor-close", "B:byte-writer")},
}

ok = (errno["libc_names"] == ["__errno_location"]
      and not any(d["kind"] == "bounds" for d in errno["declarations"]["__errno_location"])
      and all(zero["owners"].values())
      and not zero["modules_stating_result_zero_filled"]
      and close["libc_names"] == ["close"]
      and not close["modules_stating_closes_descriptor_argument"]
      and rd_body is not None)
print(json.dumps({"schema": "rscm3-probe/1", "errno": errno, "zero_filled": zero,
                  "descriptor_close": close, "byte_writers": bytes_, "ok": ok},
                 indent=1, sort_keys=True))
sys.exit(0 if ok else 1)
