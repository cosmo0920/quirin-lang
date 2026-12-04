#!/usr/bin/env python3
"""Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: the unit-phase task
order of one run, read from its console (unit lines, two-space indented, in
consumption order), restricted to the labels the run's progress lines timed.

    task_order.py RUN_DIR OUT.txt
"""

import json
import re
import sys
from pathlib import Path

LINE = re.compile(r"^  (\S[^:]*): ")


def main() -> int:
    run, out = Path(sys.argv[1]), Path(sys.argv[2])
    times = json.loads((run / "times.json").read_text())
    phase = [p for p in times["phases"] if p["phase"].startswith("units under the loaded")][0]
    timed = {row["unit"] for row in phase["all_units"]}
    order = []
    for line in (run / "run.stdout").read_text().splitlines():
        match = LINE.match(line)
        if match and match.group(1) in timed and match.group(1) not in order:
            order.append(match.group(1))
    missing = sorted(timed - set(order))
    out.write_text("\n".join(order) + "\n")
    print(f"{len(order)} ordered of {len(timed)} timed; missing {missing[:5]}")
    return 0 if not missing else 1


if __name__ == "__main__":
    sys.exit(main())
