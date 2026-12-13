#!/usr/bin/env python3
"""Card FQ-07, measurement only: one compact summary of the timing-device
runs (unit_times.py's unit phase, timed.py's wall and wait4 peak RSS, the
spool sampler's parked-product sizes, the SHA-256 of every report artifact
and of the console).

    summarise.py OUT.json RUN_DIR...
"""

import hashlib
import json
import statistics
import subprocess
import sys
from pathlib import Path

PHASE = "units under the loaded contracts"
HERE = Path(__file__).resolve().parent


def main() -> int:
    out, runs = Path(sys.argv[1]), [Path(p).resolve() for p in sys.argv[2:]]
    document = {}
    for run in runs:
        subprocess.run([sys.executable, str(HERE / "unit_times.py"), str(run),
                        "--json", str(run / "unit-times.json")],
                       check=True, stdout=subprocess.DEVNULL)
        times = json.loads((run / "unit-times.json").read_text())
        timed = json.loads((run / "run.json").read_text())
        record = {"wall_seconds": timed["wall_seconds"], "exit": timed["exit"],
                  "peak_rss_mib": round(timed["max_rss_kib"] / 1024, 1)}
        phases = times.get("phases", {})
        phase = phases.get(PHASE) if isinstance(phases, dict) else None
        if phase is None and isinstance(phases, list):
            phase = next((p for p in phases if p.get("phase") == PHASE), None)
        if phase:
            phase = {k: phase[k] for k in ("wall_seconds", "unit_seconds_sum",
                                           "mean_busy_workers", "done")}
            phase["top"] = [(t["unit"].rsplit("/", 1)[-1], t["seconds"], t["start"])
                            for t in next(p for p in times["phases"]
                                          if p["phase"] == PHASE)["top"][:6]]
        record["unit_phase"] = phase
        spools = run / "spools.json"
        if spools.exists():
            sizes = sorted(size for _, size in json.loads(spools.read_text())["sizes"])
            record["spools"] = {"count": len(sizes), "total_bytes": sum(sizes),
                                "median_bytes": statistics.median(sizes) if sizes else 0,
                                "largest_bytes": sizes[-1] if sizes else 0}
        names = sorted(p.name for p in run.glob("*.json")
                       if p.name.startswith(("resource-diagnostics", "monkey-source")))
        names.append("run.stdout")
        record["sha256"] = {n: hashlib.sha256((run / n).read_bytes()).hexdigest()
                            for n in names}
        document[run.name] = record
    out.write_text(json.dumps(document, indent=1) + "\n")
    print(json.dumps(document, indent=1)[:4000])
    return 0


if __name__ == "__main__":
    sys.exit(main())
