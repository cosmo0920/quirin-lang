#!/usr/bin/env python3
"""Card C-IDENTITY-SITES-AFTER-UNBALANCED-BODY: cross-check of the probe.

    python3 -I unbalanced_probe.py RAW_PROBE_JSON NAMES_TXT

RAW_PROBE_JSON is the output of the ignored unit test
`c_identity::tests::probe_sites_after_a_run_to_end_digest` (the Rust
scanner's own `structure` decides which files are unbalanced; ONIGMO's
`evidence/conditional_balance.py` does not treat an `extern "C" {` block as
transparent and flags 502 files of the same trees, so it is not used to
select files). For each listed file, every line that starts in column 0
(not a directive or comment) and spells a pinned name followed by `(` is a
candidate top-level site; the check fails when a candidate name has no site
in the probe, i.e. when the scanner's per-group depth would hide a later
top-level site. Prints one line per file with candidates, exits 1 on a miss.
"""
import json
import re
import sys

probe = json.load(open(sys.argv[1]))
names = set(open(sys.argv[2]).read().split())
missing = 0
for entry in probe:
    path = f"{entry['tree']}/{entry['path']}"
    lines = open(path, encoding="utf-8", errors="replace").read().splitlines()
    found = {}
    for site in entry["sites"]:
        found.setdefault(site["name"], []).append(site["kind"])
    candidates = {}
    for number, line in enumerate(lines, 1):
        if not line or line[0].isspace() or line[0] in "#/*":
            continue
        for name in re.findall(r"\b([A-Za-z_]\w*)\s*\(", line):
            if name in names:
                candidates.setdefault(name, []).append(number)
    if not candidates and not found:
        continue
    absent = {name: at for name, at in candidates.items() if name not in found}
    missing += len(absent)
    print(f"{entry['path']}: candidates {len(candidates)}, names with sites "
          f"{len(found)}, missing {absent}")
sys.exit(1 if missing else 0)
