#!/usr/bin/env python3
"""Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS, measurement only: sample
the audit's retained-product spools (`private/audit-retained-products/PID-ID/
product.qc` under the run's working directory; one per parked unit outcome,
numbered in consumption order) every few seconds until STOP_FILE exists, and
write each spool's largest observed size.

    spool_sampler.py ROOT OUT.json STOP_FILE
"""

import json
import os
import sys
import time


def main() -> int:
    root, out, stop = sys.argv[1:4]
    sizes = {}
    samples = 0
    while True:
        finished = os.path.exists(stop)
        try:
            names = os.listdir(root)
        except OSError:
            names = []
        for name in names:
            path = os.path.join(root, name, "product.qc")
            try:
                size = os.path.getsize(path)
            except OSError:
                continue
            sizes[name] = max(size, sizes.get(name, 0))
        samples += 1
        if finished:
            break
        time.sleep(5)
    def key(name):
        pid, _, ident = name.partition("-")
        return (int(pid) if pid.isdigit() else 0, int(ident) if ident.isdigit() else 0)
    ordered = sorted(sizes, key=key)
    record = {"note": "largest observed postcard spool size per parked unit outcome, sampled every 5 s; a lower-bound proxy for the in-memory product the dispatch window retains",
              "samples": samples, "spools": len(ordered),
              "total_bytes": sum(sizes.values()),
              "sizes": [[name, sizes[name]] for name in ordered]}
    with open(out, "w", encoding="utf-8") as handle:
        json.dump(record, handle, indent=1)
        handle.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
