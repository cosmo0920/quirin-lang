#!/usr/bin/env python3
"""Card FQ-65: summarise a seven-way release-site premise census.

Reads the JSON lines `QCORE_RELEASE_PREMISES` names (one per reached
site-premise gate of `legacy_joined_provenance::release_site`, written by a
`quirin-audit` built with `--features qcore-c-gateway/release-premise-census`)
and prints the census as JSON: visits, distinct (function, site, source)
triples, visits blocked by each premise, visits that settle, and the
distribution of blocker sets.

Usage: python3 census.py <census.jsonl>
"""
import collections
import json
import sys

PREMISES = [
    "not_named_by_facts",
    "not_live",
    "nullable_site",
    "unresolved_effect",
    "contained",
    "field_links",
    "conditional_replacements",
]


def main():
    visits = [json.loads(line) for line in open(sys.argv[1], encoding="utf-8") if line.strip()]
    for visit in visits:
        unknown = set(visit["blockers"]) - set(PREMISES)
        if unknown:
            raise SystemExit(f"unknown premise {sorted(unknown)} in {visit}")
    triples = collections.defaultdict(list)
    for visit in visits:
        triples[(visit["function"], visit["site"], visit["source"])].append(visit)
    per_premise = {
        premise: {
            "visits": sum(premise in visit["blockers"] for visit in visits),
            "distinct": sum(
                any(premise in visit["blockers"] for visit in group)
                for group in triples.values()
            ),
        }
        for premise in PREMISES
    }
    sets = collections.Counter("+".join(visit["blockers"]) or "(none)" for visit in visits)
    summary = {
        "visits": len(visits),
        "distinct_triples": len(triples),
        "settled_visits": sum(not visit["blockers"] for visit in visits),
        "blocked_by": per_premise,
        "blocker_sets": dict(sorted(sets.items(), key=lambda item: (-item[1], item[0]))),
        "named_but_blocked": sum(
            "not_named_by_facts" not in visit["blockers"] and bool(visit["blockers"])
            for visit in visits
        ),
        "triples": [
            {
                "function": function,
                "site": site,
                "source": source,
                "visits": len(group),
                "blocker_sets": sorted({"+".join(v["blockers"]) or "(none)" for v in group}),
            }
            for (function, site, source), group in sorted(triples.items())
        ],
    }
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
