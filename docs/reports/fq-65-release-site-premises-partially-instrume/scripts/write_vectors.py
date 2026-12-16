#!/usr/bin/env python3
"""Card FQ-65: write the `release_site_premises` decision vectors.

The JSON this writes is the single source; this script only enumerates it.
`settles` covers the all-pass gate, each single-condition gate, every
two-condition gate and the all-refusing gate (1 + 7 + 21 + 1 = 30 rows; a
Lean `decide` over all 2^7 gates exceeds the default recursion depth, and
exhaustiveness is the theorem `settles_iff_no_blocker`, not a vector).
`blocks` asks, for each premise, whether the census lists it, over the
all-pass gate, each single-condition gate and the all-refusing gate
(7 x 9 = 63 rows).

Usage: python3 write_vectors.py <repo-root>
"""
import itertools
import json
import pathlib
import sys

FIELDS = [
    ("unnamed", "not_named_by_facts", "notNamedByFacts"),
    ("not_live", "not_live", "notLive"),
    ("nullable", "nullable_site", "nullableSite"),
    ("unresolved", "unresolved_effect", "unresolvedEffect"),
    ("contained", "contained", "contained"),
    ("field_linked", "field_links", "fieldLinks"),
    ("replaced", "conditional_replacements", "conditionalReplacements"),
]


def gate_id(bits):
    held = [census for (_, census, _), bit in zip(FIELDS, bits) if bit]
    return "none" if not held else "_".join(held)


def main():
    root = pathlib.Path(sys.argv[1])
    settles = []
    for bits in itertools.product([False, True], repeat=len(FIELDS)):
        if sum(bits) not in (0, 1, 2, len(FIELDS)):
            continue
        settles.append({
            "id": f"gate_{gate_id(bits)}",
            "input": {field: bit for (field, _, _), bit in zip(FIELDS, bits)},
            "expected": not any(bits),
        })
    gates = [tuple([False] * 7)]
    gates += [tuple(i == j for j in range(7)) for i in range(7)]
    gates.append(tuple([True] * 7))
    blocks = []
    for index, (_, census, lean) in enumerate(FIELDS):
        for bits in gates:
            row = {"premise": lean}
            row.update({field: bit for (field, _, _), bit in zip(FIELDS, bits)})
            blocks.append({
                "id": f"{census}_at_{gate_id(bits)}",
                "input": row,
                "expected": bits[index],
            })
    bool_fields = [{"name": field, "lean_kind": "bool", "lean_type": "Bool"}
                   for field, _, _ in FIELDS]
    spec = {
        "schema_version": 1,
        "module": "release_site_premises",
        "lean_module": "QCore.ReleaseSitePremises",
        "lean_audit": "AuditReleaseSitePremises.lean",
        "tables": [
            {
                "name": "settles",
                "lean_fn": "settles",
                "call_style": "struct",
                "lean_input_type": "Gate",
                "lean_output_type": "Bool",
                "output_kind": "bool",
                "expected_count": len(settles),
                "fields": bool_fields,
                "vectors": settles,
            },
            {
                "name": "blocks",
                "lean_fn": "blocksArgs",
                "call_style": "args",
                "lean_output_type": "Bool",
                "output_kind": "bool",
                "expected_count": len(blocks),
                "fields": [{"name": "premise", "lean_kind": "enum",
                            "lean_type": "SitePremise"}] + bool_fields,
                "vectors": blocks,
            },
        ],
    }
    out = root / "crates/qcore-c-gateway/tests/vectors/release_site_premises.vectors.json"
    out.write_text(json.dumps(spec, indent=2) + "\n")
    print(out, len(settles), len(blocks))


if __name__ == "__main__":
    main()
