#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

"""Card CONF-01: the r0.3 requirement-row edits its probe replay supports.

`integration-amendments.json` (schema quirin-amendments/2) edits the follow-up
ledger, STATUS and the increment record only; it has no operation for the
hand-maintained requirement rows of `docs/reviews/r0_3/acceptance_matrix.json`
or their mirror in `docs/reviews/r0_3/acceptance.json`. This script carries
those edits for the integrator. The card does not run `--write`.

Every edit asserts the text it replaces, so a second run, or a run on a tree
that has moved, refuses instead of writing. Without `--write` it only checks
that every edit applies.

Usage: observation_cells.py [--root DIR] [--write]
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

CARD = "CONF-01"
REPORT = "docs/reports/conf-01-conf-probe-matrices-gated/README.md"
TEST = "crates/qcorec/tests/conformance_probe_matrices.rs"
GATEWAY_TEST = "crates/qcore-c-gateway/tests/o00_gateway_probe_replay.rs"
MANIFEST = "docs/reports/conf-01-conf-probe-matrices-gated/probe-matrices.json"

# row -> (old observation status, new observation cell)
CELLS = {
    "R05": (
        "recorded_not_gated",
        {
            "status": "executed",
            "test_stage": f"cargo test -p qcorec --test conformance_probe_matrices v04_axis_declaration_matrix_replays ({TEST}; rows and pins in {MANIFEST})",
            "note": "V04's 28 rows replay through the quirin binary on V04's own archived probes, pinning exit, stdout and every diagnostic's file, line, column, code and message. 11 rows reproduce as recorded; 17 moved and each names its card (D01's span and byte-offset repair for 14, W48-QR-SCALAR-TYPES-R3's extern-declaration Q020 for rows 8 and 10, CONF-04's second Q016 for row 20, re-pinned at integration in 744ca7b6a).",
        },
    ),
    "R06": (
        "recorded_not_gated",
        {
            "status": "executed",
            "test_stage": f"cargo test -p qcorec --test conformance_probe_matrices v05_source_loop_probes_replay ({TEST})",
            "note": "V05 archived no probe sources; the four programs are reconstructed from its table. All three `while` probes still refuse at Q500 and the loop-free control accepts, as recorded.",
        },
    ),
    "R07": (
        "recorded_not_gated",
        {
            "status": "executed",
            "test_stage": f"cargo test -p qcorec --test conformance_probe_matrices v06_ ({TEST}: tables A, A2, A3 and C through the quirin binary; table B through qcore-contract's public check_contract_observation, the API V06's external probe crate called)",
            "note": "158 rows (78 CLI, 28 import-adapted task rows, 52 observation rows). The 28 task-route rows now stop at Q015 (the std.concurrency import requirement) and reproduce V06's outcomes with that one line added. A10, A11 and A25 are now accepted by source.scalar-calls.v1's checked arithmetic (93a95f4c9); B47's refusal message moved with W48-QR-FLOATING-POINT's exponent literals.",
        },
    ),
    "R09": (
        "recorded_not_gated",
        {
            "status": "executed",
            "test_stage": f"cargo test -p qcorec --test conformance_probe_matrices v07_ ({TEST})",
            "note": "V07's 41 probes replay verbatim. 23 of them (the binder, task-route and task-module rows) now stop at Q015 before their property; the same 23 replayed with `#import std.concurrency;` added reproduce V07's codes, messages and spans less one line, except nine rows whose move names its card (five of them, and the verbatim empty-contract control a07, moved by CONF-05's Q021 gate and re-pinned at integration in 744ca7b6a). a10 to a10e select a verified stand-in qcore.libevent package, not a real packaged provider; a10e's verify scope launches it, so its QP006 spawn failure stands where V07's QP016 stood.",
        },
    ),
    "W06": (
        "recorded_not_gated",
        {
            "status": "executed",
            "test_stage": f"cargo test -p qcorec --test conformance_probe_matrices d01_attribution_replay ({TEST})",
            "note": "D01's seven attribution rows reproduce probe_log_after.txt exactly (file, line, column, code, message, exit).",
        },
    ),
    "W07": (
        "recorded_not_gated",
        {
            "status": "executed",
            "test_stage": f"cargo test -p qcore-c-gateway --test o00_gateway_probe_replay ({GATEWAY_TEST})",
            "note": "O00's eight cases replay through analyze_legacy_c_translation_unit with the same three (now provider-owned) modules and O00's hypothetical module. Five reproduce; O-A and O-G now read Safe (C02-P borrowed pointer-field actuals; O04-B08 aggregate stores), and O-E stays Unknown under MEMBER-EFFECT-SUMMARY's named member-release refusal.",
        },
    ),
}

# row -> list of (old, new) replacements in remaining_boundary.
BOUNDARY = {
    "R05": [
        (
            "The 28-row observation matrix is recorded_not_gated.",
            f"The 28-row observation matrix replays as a workspace test (CONF-01, {TEST}).",
        )
    ],
    "R07": [
        (
            "Constant arithmetic exists only in the observation route and stays range-checked there.",
            "Constant arithmetic is range-checked in the observation route and, since source.scalar-calls.v1 (93a95f4c9), in the source return route's checked i32 arithmetic (V06 rows A10, A11 and A25 now accept; A23 and A24, which leave i32, still refuse; CONF-01).",
        )
    ],
    "R09": [
        (
            "V07's probe matrix is recorded_not_gated, and",
            f"V07's probe matrix replays as a workspace test (CONF-01, {TEST}), and",
        )
    ],
    "W06": [
        (
            "The probe replay is recorded_not_gated.",
            f"The probe replay runs as a workspace test (CONF-01, {TEST}).",
        )
    ],
}

# row -> (old, new) in support.source.note
SOURCE_NOTE = {
    "R07": (
        "route (a3) is now pinned for acceptance at both extrema and for refusal one past each; V06's other probe rows remain recorded_not_gated.",
        "route (a3) is now pinned for acceptance at both extrema and for refusal one past each; V06's probe rows replay as workspace tests (CONF-01).",
    )
}


def replace_once(text: str, old: str, new: str, where: str) -> str:
    if text.count(old) != 1:
        raise SystemExit(f"{where}: expected exactly one {old!r}")
    return text.replace(old, new)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[4])
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    matrix_path = args.root / "docs/reviews/r0_3/acceptance_matrix.json"
    record_path = args.root / "docs/reviews/r0_3/acceptance.json"
    matrix = json.loads(matrix_path.read_text(encoding="utf-8"))
    record = json.loads(record_path.read_text(encoding="utf-8"))
    rows = {row["id"]: row for row in matrix["requirements"]}
    findings = {finding["id"]: finding for finding in record["findings"]}

    for ident, (old_status, cell) in CELLS.items():
        observation = rows[ident]["support"]["observation"]
        if observation.get("status") != old_status:
            raise SystemExit(f"{ident}: observation status is {observation.get('status')!r}")
        rows[ident]["support"]["observation"] = cell
    for ident, edits in BOUNDARY.items():
        for old, new in edits:
            rows[ident]["remaining_boundary"] = replace_once(
                rows[ident]["remaining_boundary"], old, new, f"{ident} matrix boundary"
            )
            if ident in findings:
                findings[ident]["remaining_boundary"] = replace_once(
                    findings[ident]["remaining_boundary"], old, new, f"{ident} record boundary"
                )
    for ident, (old, new) in SOURCE_NOTE.items():
        source = rows[ident]["support"]["source"]
        source["note"] = replace_once(source["note"], old, new, f"{ident} source note")
    for ident in CELLS:
        finding = findings.get(ident)
        if finding is not None and REPORT not in finding["evidence"]:
            finding["evidence"].append(REPORT)
        if rows[ident]["remaining_boundary"] != (finding or {}).get(
            "remaining_boundary", rows[ident]["remaining_boundary"]
        ):
            raise SystemExit(f"{ident}: matrix and record boundaries disagree after the edit")

    queue = record["open_followups"]
    entries = [entry for entry in queue if entry.get("area") == "CONF-PROBE-MATRICES-GATED"]
    if len(entries) != 1:
        raise SystemExit("open_followups: expected one CONF-PROBE-MATRICES-GATED entry")
    queue.remove(entries[0])
    if any(entry.get("area") == "CONF-PROBE-MATRICES-GATED" for entry in record["closed_followups"]):
        raise SystemExit("closed_followups: CONF-PROBE-MATRICES-GATED is already closed")
    record["closed_followups"].append(
        {
            "area": "CONF-PROBE-MATRICES-GATED",
            "closed_by": [CARD],
            "evidence": [REPORT],
            "discharge": "V04's 28-row matrix, V05's four loop probes, V06's 130 rows (plus 28 import-adapted task rows), V07's 41 probes (plus 23 import-adapted), D01's seven attribution rows and O00's eight gateway cases run as workspace tests pinning code, message and span; 84 CLI/API rows (77 at CONF-01's tip, seven more moved by CONF-04 and CONF-05 and re-pinned at integration in 744ca7b6a) and 3 gateway cases whose recorded outcome no longer reproduces each name the card that moved them.",
            "residual_trackers": ["CONF-R07-LITERAL-ROUTES", "CONF-O00-RECENSUS"],
            "recorded_by": CARD,
        }
    )

    if not args.write:
        print("every edit applies; nothing written (pass --write to apply)")
        return 0
    matrix_path.write_text(json.dumps(matrix, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    record_path.write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print("wrote the six rows' edits to acceptance_matrix.json and acceptance.json")
    return 0


if __name__ == "__main__":
    sys.exit(main())
