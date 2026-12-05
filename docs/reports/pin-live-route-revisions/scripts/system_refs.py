#!/usr/bin/env python3
"""system_refs.py <name>...: call-like occurrences of each name in the eight
fluent-bit-system units at the system route's revision (046accf6)."""
import re, sys

S = "/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source"
UNITS = ["plugins/in_storage_backlog/sb.c", "src/flb_input_chunk.c", "src/flb_storage.c", "src/flb_task.c",
         "src/flb_engine.c", "src/flb_engine_dispatch.c", "src/flb_scheduler.c", "src/flb_output.c"]
texts = {u: open(f"{S}/{u}", encoding="utf-8", errors="replace").read().split("\n") for u in UNITS}
for name in sys.argv[1:]:
    hits = []
    for u, lines in texts.items():
        for i, l in enumerate(lines, 1):
            if re.search(r"\b" + re.escape(name) + r"\s*\(", l):
                hits.append(f"{u}:{i}")
    print(f"{name}\t{len(hits)}\t{' '.join(hits)}")
