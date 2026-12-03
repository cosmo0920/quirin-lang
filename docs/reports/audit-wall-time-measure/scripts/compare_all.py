#!/usr/bin/env python3
"""Card AUDIT-WALL-TIME-MEASURE: the prepare byte-identity pairs.

    compare_all.py MEASURE_DIR OUT.json

Runs compare_prep.py's comparison on the equal-length interleaved prepares:
the same binary twice (every base pair and every tip pair: the noise floor) and base vs tip (b1/t1,
b2/t2, b3/t3), and reports, per base-vs-tip pair, the files that differ
beyond the union of the noise-floor pairs, and the masked step records'
JSON paths that differ.
"""

import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SAME = [("b1", "b2"), ("b1", "b3"), ("b2", "b3"), ("t1", "t2"), ("t1", "t3"), ("t2", "t3")]
PAIRS = SAME + [("b1", "t1"), ("b2", "t2"), ("b3", "t3")]


def main() -> int:
    measure, out = Path(sys.argv[1]), Path(sys.argv[2])
    results = {}
    for left, right in PAIRS:
        target = measure / f"cmp-{left}-{right}.json"
        subprocess.run([sys.executable, str(HERE / "compare_prep.py"), str(measure / f"prep-{left}"),
                        str(measure / f"prep-{right}"), "--json", str(target)],
                       check=True, stdout=subprocess.DEVNULL)
        results[f"{left}-{right}"] = json.loads(target.read_text())
    floor = set().union(*(set(results[f"{l}-{r}"]["differing"]) for l, r in SAME))
    summary = {}
    for key, data in results.items():
        summary[key] = {
            "identical": data["identical"], "differing": len(data["differing"]),
            "only_left": data["only_left"], "only_right": data["only_right"],
            "named_identical": data["named"], "records_equal_masked": data["records_equal_masked"],
            "beyond_noise_floor": sorted(set(data["differing"]) - floor),
            "record_differences": data.get("record_differences"),
        }
    document = {"noise_floor_files": len(floor), "noise_floor": sorted(floor), "pairs": summary}
    out.write_text(json.dumps(document, indent=2) + "\n")
    print(json.dumps({k: {kk: vv for kk, vv in v.items()} for k, v in summary.items()}, indent=1))
    print("noise floor files:", len(floor))
    return 0


if __name__ == "__main__":
    sys.exit(main())
