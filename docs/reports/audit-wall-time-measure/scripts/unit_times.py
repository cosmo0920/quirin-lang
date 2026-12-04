#!/usr/bin/env python3
"""Card AUDIT-WALL-TIME-MEASURE: where one timed opt-in current run spent its time.

    unit_times.py RUN_DIR [--json OUT] [--top N]

Reads RUN_DIR/run.stderr (timed.py: every line prefixed with seconds since
launch; the route's QCORE_AUDIT_PROGRESS lines among them), RUN_DIR/run.json
(wall, CPU, peak RSS) and RUN_DIR/run.stdout (the console: its
`preparation:` lines). Reports:

* phases, from the launch-relative stamp of each `progress:` begin/end line:
  setup (launch to the first phase: profile, contracts, providers, database
  and Monkey selection), each route phase, and the tail (the last phase's end
  to exit: folding, composition, report and sidecar writing);
* per-unit wall seconds (`done k/n LABEL in X.Xs`), per phase: count, sum,
  the slowest units, and the critical-path share (slowest unit / phase wall);
* the console's Clang `preparation:` timings, summed.

Measurement only: it reads the run's own output and changes nothing.
"""

import json
import re
import sys
from pathlib import Path

STAMP = re.compile(r"\[\s*([0-9.]+)\] (.*)")
BEGIN = re.compile(r"progress: \[\d+s\] (.+?): begin, (\d+) unit\(s\), (\d+) worker\(s\)")
END = re.compile(r"progress: \[\d+s\] (.+?): end, (\d+)/(\d+) unit\(s\) in ([0-9.]+)s")
DONE = re.compile(r"progress: \[\d+s\] (.+?): done (\d+)/(\d+) (.+) in ([0-9.]+)s$")
START = re.compile(r"progress: \[\d+s\] (.+?): start (.+)$")
PREP = re.compile(r"preparation: (\d+) unit\(s\), (\d+) Clang invocation\(s\); -E -P (\d+) us / syntax (\d+) us / line markers (\d+) us")


def analyse(run: Path, top: int) -> dict:
    record = json.loads((run / "run.json").read_text())
    phases, open_phases, units = [], {}, {}
    starts = {}
    for line in (run / "run.stderr").read_text(errors="replace").splitlines():
        stamp = STAMP.match(line)
        if not stamp:
            continue
        at, text = float(stamp.group(1)), stamp.group(2)
        if m := BEGIN.match(text):
            open_phases[m.group(1)] = {"phase": m.group(1), "units": int(m.group(2)),
                                       "workers": int(m.group(3)), "begin": at}
        elif m := END.match(text):
            phase = open_phases.pop(m.group(1), {"phase": m.group(1), "begin": None})
            phase.update(end=at, done=int(m.group(2)), reported_seconds=float(m.group(4)))
            phases.append(phase)
        elif m := START.match(text):
            starts[(m.group(1), m.group(2))] = at
        elif m := DONE.match(text):
            key = (m.group(1), m.group(4))
            units.setdefault(m.group(1), []).append({
                "unit": m.group(4), "seconds": float(m.group(5)),
                "start": starts.get(key), "end": at})
    prep = [0, 0, 0, 0, 0]
    stdout = run / "run.stdout"
    if stdout.exists():
        for line in stdout.read_text(errors="replace").splitlines():
            if m := PREP.search(line):
                prep = [a + int(b) for a, b in zip(prep, m.groups())]
    wall = record["wall_seconds"]
    first = min((p["begin"] for p in phases if p.get("begin") is not None), default=None)
    last = max((p["end"] for p in phases), default=None)
    out = {
        "run": str(run), "wall_seconds": wall, "exit": record["exit"],
        "user_seconds": record["user_seconds"], "system_seconds": record["system_seconds"],
        "max_rss_kib": record["max_rss_kib"],
        "loadavg_before": record.get("loadavg_before"), "loadavg_after": record.get("loadavg_after"),
        "setup_seconds": first, "tail_seconds": (wall - last) if last is not None else None,
        "phases": [], "clang_preparation": {
            "units": prep[0], "invocations": prep[1], "preprocess_seconds": prep[2] / 1e6,
            "syntax_seconds": prep[3] / 1e6, "line_marker_seconds": prep[4] / 1e6,
            "total_seconds": sum(prep[2:]) / 1e6},
    }
    for phase in phases:
        name = phase["phase"]
        rows = sorted(units.get(name, []), key=lambda row: -row["seconds"])
        phase_wall = (phase["end"] - phase["begin"]) if phase.get("begin") is not None else phase["reported_seconds"]
        unit_sum = sum(row["seconds"] for row in rows)
        slowest = rows[0] if rows else None
        out["phases"].append({
            "phase": name, "begin": phase.get("begin"), "end": phase["end"],
            "wall_seconds": round(phase_wall, 1), "share_of_run": round(phase_wall / wall, 4),
            "units": phase.get("units"), "workers": phase.get("workers"), "done": phase.get("done"),
            "unit_seconds_sum": round(unit_sum, 1),
            "mean_busy_workers": round(unit_sum / phase_wall, 2) if phase_wall else None,
            "slowest": slowest,
            "slowest_share_of_phase": round(slowest["seconds"] / phase_wall, 4) if slowest and phase_wall else None,
            "slowest_share_of_run": round(slowest["seconds"] / wall, 4) if slowest else None,
            "top": rows[:top],
            "all_units": rows,
        })
    return out


def main() -> int:
    args = sys.argv[1:]
    out, top = None, 15
    if "--json" in args:
        index = args.index("--json")
        out = args[index + 1]
        args = args[:index] + args[index + 2:]
    if "--top" in args:
        index = args.index("--top")
        top = int(args[index + 1])
        args = args[:index] + args[index + 2:]
    result = analyse(Path(args[0]), top)
    if out:
        Path(out).write_text(json.dumps(result, indent=2) + "\n")
    print(f"wall {result['wall_seconds']:.1f}s exit {result['exit']} user {result['user_seconds']:.0f}s "
          f"sys {result['system_seconds']:.0f}s peak RSS {result['max_rss_kib'] / 1024:.0f} MiB")
    print(f"setup {result['setup_seconds']}s; tail {result['tail_seconds']}s; "
          f"Clang preparation {result['clang_preparation']}")
    for phase in result["phases"]:
        print(f"- {phase['phase']}: {phase['wall_seconds']}s ({phase['share_of_run']:.1%} of run), "
              f"{phase['done']}/{phase['units']} units on {phase['workers']}, unit sum "
              f"{phase['unit_seconds_sum']}s, mean busy {phase['mean_busy_workers']}")
        for row in phase["top"]:
            print(f"    {row['seconds']:8.1f}s  {row['unit']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
