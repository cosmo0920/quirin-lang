#!/usr/bin/env python3
"""Card FQ-07, measurement only: compare two runs' report artifacts with the
tree-derived digests removed, to attribute a separate-tree difference.

    digest_blind.py RUN_A RUN_B

After compare.py's RUN/SIDE replacement, drops every `package_digest`,
package `digest`, `contract_bundles` value, reading-site evidence `id` and
`environment_sha256`, replaces `reading_site_environments.environments`
(keyed by digest) by its sorted values, and sorts every
`reading_site_evidence` list; then compares. Prints, per file, whether the
canonical forms are equal.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import compare  # noqa: E402

DROP = {"package_digest", "id", "environment_sha256"}


def canon(value, key=None):
    if isinstance(value, dict):
        out = {}
        for k, v in value.items():
            if k in DROP or (k == "digest" and key in ("package", "external_checker")):
                continue
            if k == "contract_bundles":
                out[k] = sorted(v) if isinstance(v, dict) else v
                continue
            if k == "environments" and key == "reading_site_environments" and isinstance(v, dict):
                out[k] = sorted(json.dumps(canon(x), sort_keys=True) for x in v.values())
                continue
            out[k] = canon(v, k)
        return out
    if isinstance(value, list):
        items = [canon(x, key) for x in value]
        if key == "reading_site_evidence":
            items = sorted(items, key=lambda x: json.dumps(x, sort_keys=True))
        return items
    return value


def main() -> int:
    a, b = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    status = 0
    for name in ("resource-diagnostics.json", "resource-diagnostics.components.json",
                 "resource-diagnostics.contracts.json"):
        x = canon(json.loads(compare.normal(a / name, a)))
        y = canon(json.loads(compare.normal(b / name, b)))
        equal = x == y
        status |= not equal
        print(name, "equal" if equal else f"differ: {compare.leaves(x, y)[:10]}")
    return status


if __name__ == "__main__":
    sys.exit(main())
