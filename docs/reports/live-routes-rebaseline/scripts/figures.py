#!/usr/bin/env python3
"""LIVE-ROUTES-REBASELINE: each finished route of a measurement output's
sides, summarised exactly as evaluation_profiles.py summarize does, beside
the committed baseline of its profile (equal or the differing keys).

usage: figures.py REPOSITORY OUTPUT
"""
import json
import sys
from pathlib import Path

PROFILES = {"corpus": "eight-home", "twelve-home": "twelve-home",
            "system": "fluent-bit-system", "slice": "fluent-bit-tail-pause"}


def main():
    repo, out = Path(sys.argv[1]), Path(sys.argv[2])
    sys.path.insert(0, str(repo / "scripts"))
    import evaluation_profiles as ep
    result = {}
    for side in sorted((out / "sides").iterdir()):
        for route, profile in PROFILES.items():
            directory = side / route
            exit_file = directory / f"{route}.exit"
            if not exit_file.is_file() or exit_file.read_text().strip() != "0":
                result.setdefault(side.name, {})[route] = "not finished"
                continue
            inner = directory / "corpus" if route in ("corpus", "twelve-home") else directory
            null = directory / f"{'corpus' if route in ('corpus', 'twelve-home') else route}-null.jsonl"
            figures = ep.summarize(inner / "resource-diagnostics.json", null)
            baseline = json.loads((repo / "contract/evaluations" / profile / "baseline.json")
                                  .read_text())["figures"]
            result.setdefault(side.name, {})[route] = {
                "figures": figures,
                "against_committed_baseline": "equal" if figures == baseline else
                sorted(k for k in set(figures) | set(baseline) if figures.get(k) != baseline.get(k)),
            }
    print(json.dumps(result, indent=1))


if __name__ == "__main__":
    main()
