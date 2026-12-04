#!/usr/bin/env python3
"""Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: replay run_ordered's
dispatch over measured unit durations (a model, not a measurement).

    simulate.py TIMES.json ORDER.txt SOURCE_ROOT [--json OUT]

TIMES.json is unit_times.py's output (per-unit wall seconds of the unit
phase); ORDER.txt lists the unit labels in task order (one per line, from the
run's console); SOURCE_ROOT resolves a label `LIB/PATH` to the file whose
size is its dispatch weight (current_route::source_weight). Each policy is
simulated as an event loop with `jobs` workers, a consumer that takes results
strictly in task order (instantaneous), and durations fixed to the measured
ones (contention is not modelled). Reports the phase end and the peak number
of started-but-unconsumed tasks.
"""

import heapq
import json
import os
import sys


def simulate(durations, weights, jobs, policy):
    n = len(durations)
    order = sorted(range(n), key=lambda i: (-weights[i], i))
    lane = set(order[:jobs]) if policy == "lane" else set()
    pending = list(order)
    done = [False] * n
    frontier = 0
    now = 0.0
    running = []  # (end, index)
    free = jobs
    peak = 0
    started_unconsumed = 0
    while frontier < n:
        # start what may start
        progressed = True
        while free and progressed:
            progressed = False
            for pos, index in enumerate(pending):
                if policy == "none" or index < frontier + jobs or index in lane:
                    pending.pop(pos)
                    heapq.heappush(running, (now + durations[index], index))
                    free -= 1
                    started_unconsumed += 1
                    peak = max(peak, started_unconsumed)
                    progressed = True
                    break
        end, index = heapq.heappop(running)
        now = end
        done[index] = True
        free += 1
        while frontier < n and done[frontier]:
            frontier += 1
            started_unconsumed -= 1
    return now, peak


def main() -> int:
    times, order_file, root = sys.argv[1:4]
    data = json.load(open(times))
    phase = [p for p in data["phases"] if p["phase"].startswith("units under the loaded")][0]
    seconds = {row["unit"]: row["seconds"] for row in phase["all_units"]}
    labels = [line.strip() for line in open(order_file) if line.strip()]
    durations = [seconds[label] for label in labels]
    weights = []
    for label in labels:
        path = os.path.join(root, label.split("/", 1)[1])
        weights.append(os.path.getsize(path) if os.path.exists(path) else 0)
    out = {"units": len(labels), "unit_seconds_sum": round(sum(durations), 1),
           "measured_phase_seconds": phase["wall_seconds"], "rows": []}
    for jobs in (8, 16, 24, 32):
        for policy in ("window", "lane", "none"):
            end, peak = simulate(durations, weights, jobs, policy)
            out["rows"].append({"jobs": jobs, "policy": policy, "phase_seconds": round(end, 1),
                                "peak_started_unconsumed": peak})
            print(f"jobs {jobs:2} {policy:6} phase {end:8.1f}s peak started-unconsumed {peak}")
    if "--json" in sys.argv:
        open(sys.argv[sys.argv.index("--json") + 1], "w").write(json.dumps(out, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
