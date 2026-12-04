#!/usr/bin/env python3
"""Explore dispatch policies over measured durations (model only).

policy(window_mult, lane_size_mult, cap_mult):
  a task may start if index < frontier + window_mult*jobs, or it is in the
  lane (first lane_size_mult*jobs of dispatch order), or (cap) started-
  unconsumed < cap_mult*jobs.
"""
import heapq, json, os, sys

def load(times, order_file, root):
    data = json.load(open(times))
    phase = [p for p in data["phases"] if p["phase"].startswith("units under the loaded")][0]
    seconds = {r["unit"]: r["seconds"] for r in phase["all_units"]}
    labels = [l.strip() for l in open(order_file) if l.strip()]
    d = [seconds[l] for l in labels]
    w = []
    for l in labels:
        p = os.path.join(root, l.split("/", 1)[1])
        w.append(os.path.getsize(p) if os.path.exists(p) else 0)
    return labels, d, w

def sim(d, w, jobs, wm, lm, cm):
    n = len(d)
    order = sorted(range(n), key=lambda i: (-w[i], i))
    lane = set(order[: lm * jobs])
    pending = list(order)
    done = [False] * n
    frontier = 0; now = 0.0; running = []; free = jobs; su = 0; peak = 0
    while frontier < n:
        go = True
        while free and go:
            go = False
            for pos, i in enumerate(pending):
                if i < frontier + wm * jobs or i in lane or (cm and su < cm * jobs):
                    pending.pop(pos); heapq.heappush(running, (now + d[i], i))
                    free -= 1; su += 1; peak = max(peak, su); go = True
                    break
        e, i = heapq.heappop(running); now = e; done[i] = True; free += 1
        while frontier < n and done[frontier]:
            frontier += 1; su -= 1
    return now, peak

labels, d, w = load(*sys.argv[1:4])
for jobs in (8, 16):
    for wm, lm, cm in [(1,0,1),(1,1,1),(1,0,2),(1,0,3),(1,0,4),(1,0,6)]:
        e, p = sim(d, w, jobs, wm, lm, cm)
        print(f"jobs {jobs:2} window x{wm} lane x{lm} cap x{cm}: {e:7.1f}s peak {p}")
