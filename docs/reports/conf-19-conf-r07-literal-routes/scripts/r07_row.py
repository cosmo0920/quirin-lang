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

"""Card CONF-19: the r0.3 requirement-row edits for R07's literal inventory.

`integration-amendments.json` (schema quirin-amendments/2) edits the follow-up
ledger only; it has no operation for the hand-maintained requirement rows of
`docs/reviews/r0_3/acceptance_matrix.json`, their mirror in
`docs/reviews/r0_3/acceptance.json`, or that record's conformance queue. This
script carries those edits for the integrator. The card does not run `--write`.

Every edit asserts the text it replaces, so a second run, or a run on a tree
that has moved, refuses instead of writing. Without `--write` it only checks
that every edit applies. Each file keeps its own indentation.

Usage: r07_row.py [--root DIR] [--write]
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

CARD = "CONF-19"
TRACKER = "CONF-R07-LITERAL-ROUTES"
REPORT = "docs/reports/conf-19-conf-r07-literal-routes/README.md"
TEST = "compiler/tests/r07_signed_literal_routes.rs"

BOUNDARY_OLD = (
    "The fixed-width and floating-point literal routes added since are not "
    "inventoried under this requirement."
)
BOUNDARY_NEW = (
    "The fixed-width and floating-point literal routes added since V06 are "
    f"inventoried by CONF-19 ({REPORT}): 14 positions over seven reading sites "
    "(source.scalar-calls.v1's checker; the extern route's argument and "
    "declared-outcome checks; the shared value-statement decision on the "
    "extern, task, buffer and composed string routes, and the extern and "
    "buffer float bindings; the task route's fixed-width literal reader, also "
    "reached from the composed epoch route; the buffer route's record-field "
    "check; the FFI route's literal check) admit MIN and MAX of i8, i16, i32, "
    "i64 and isize at recorded widths 32 and 64 (the FFI route at the host's "
    "width) and refuse one past each, and admit the largest finite and "
    "smallest subnormal f32/f64 magnitudes and refuse the 17-digit decimal "
    "just past each rounding tie, both signs, each refusal's code and message "
    f"pinned ({TEST}). An i32 literal on the task route stays route (a3)'s "
    "(Q500) and an i32 buffer record field stays that route's i32 reader "
    "(Q051). The Lean model above states the i32/i128 rule only; CONF-19 adds "
    "no Lean."
)

PROFILE_OLD = "i32 source/emitted/task-operand literals and i128 observation predicate literals"
PROFILE_NEW = (
    "i32 source/emitted/task-operand literals and i128 observation predicate "
    "literals; i8/i16/i32/i64/isize and f32/f64 literals at the fixed-width "
    "and float positions CONF-19 inventories"
)

ENTRY_POINTS = [
    "crates/qcore-core/src/scalar_calls.rs (Checker::elab, Expr::Literal and Expr::Float)",
    "crates/qcore-core/src/scalar_values.rs (Decider::literal_at, Decider::operand)",
    "crates/qcore-frontend/src/source_extern.rs, crates/qcore-core/src/extern_call.rs (argument and declared-outcome checks)",
    "crates/qcore-frontend/src/source_tasks.rs (fixed_literal)",
    "crates/qcore-core/src/std_buffer.rs (record-field literal check)",
    "crates/qcore-core/src/ffi.rs (literal_at)",
]

STAGE_SUFFIX = f"; -p qcore-compiler --test r07_signed_literal_routes ({TEST}, CONF-19)"
NOTE_SUFFIX = (
    " The fixed-width and float literal positions added since V06 are pinned "
    "at each extremum and one past (CONF-19)."
)

CLOSED = {
    "area": TRACKER,
    "closed_by": [CARD],
    "evidence": [REPORT],
    "discharge": (
        "Fourteen signed literal positions added since V06, over seven reading "
        "sites on source.scalar-calls.v1, the extern, task, composed epoch, "
        "buffer, composed string and FFI routes, are listed in R07 and tested "
        f"({TEST}): MIN and MAX of i8, i16, i32, i64 and isize at recorded "
        "widths 32 and 64 admitted and one past each refused (460 cases), and "
        "the largest finite and smallest subnormal f32/f64 magnitudes admitted "
        "and the decimal past each rounding tie refused, both signs (600 "
        "cases), every refusal's code and message pinned. CONF-01 already "
        "corrected R07's constant-arithmetic sentence."
    ),
    "residual_trackers": [],
    "recorded_by": CARD,
}


def replace_once(text: str, old: str, new: str, where: str) -> str:
    if text.count(old) != 1:
        raise SystemExit(f"{where}: expected exactly one {old!r}")
    return text.replace(old, new)


def dump_like(raw: str, data: object) -> str:
    """`data` in the serialisation `raw` itself round-trips under."""
    second = raw.splitlines()[1]
    indent = len(second) - len(second.lstrip(" "))
    original = json.loads(raw)
    tail = "\n" if raw.endswith("\n") else ""
    for ascii_only in (False, True):
        if json.dumps(original, indent=indent, ensure_ascii=ascii_only) + tail == raw:
            return json.dumps(data, indent=indent, ensure_ascii=ascii_only) + tail
    raise SystemExit("a record does not round-trip under json.dumps; refusing to write")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[4])
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    matrix_path = args.root / "docs/reviews/r0_3/acceptance_matrix.json"
    record_path = args.root / "docs/reviews/r0_3/acceptance.json"
    matrix_raw = matrix_path.read_text(encoding="utf-8")
    record_raw = record_path.read_text(encoding="utf-8")
    matrix = json.loads(matrix_raw)
    record = json.loads(record_raw)

    rows = [row for row in matrix["requirements"] if row.get("id") == "R07"]
    findings = [finding for finding in record["findings"] if finding.get("id") == "R07"]
    if len(rows) != 1 or len(findings) != 1:
        raise SystemExit("expected exactly one R07 requirement row and one R07 finding")
    row, finding = rows[0], findings[0]

    row["remaining_boundary"] = replace_once(
        row["remaining_boundary"], BOUNDARY_OLD, BOUNDARY_NEW, "R07 matrix boundary"
    )
    finding["remaining_boundary"] = replace_once(
        finding["remaining_boundary"], BOUNDARY_OLD, BOUNDARY_NEW, "R07 record boundary"
    )
    if row["remaining_boundary"] != finding["remaining_boundary"]:
        raise SystemExit("R07: matrix and record boundaries disagree after the edit")
    if row["implemented_profile"] != PROFILE_OLD:
        raise SystemExit(f"R07: implemented_profile is {row['implemented_profile']!r}")
    row["implemented_profile"] = PROFILE_NEW
    for entry in ENTRY_POINTS:
        if entry in row["entry_points"]:
            raise SystemExit(f"R07: entry point already listed: {entry}")
        row["entry_points"].append(entry)
    source = row["support"]["source"]
    if STAGE_SUFFIX in source["test_stage"] or NOTE_SUFFIX in source["note"]:
        raise SystemExit("R07: source cell already carries CONF-19")
    source["test_stage"] += STAGE_SUFFIX
    source["note"] += NOTE_SUFFIX
    if REPORT in row["wave_evidence"] or REPORT in finding["evidence"]:
        raise SystemExit("R07: evidence already lists CONF-19")
    row["wave_evidence"].append(REPORT)
    finding["evidence"].append(REPORT)

    queue = record["open_followups"]
    entries = [entry for entry in queue if entry.get("area") == TRACKER]
    if len(entries) != 1:
        raise SystemExit(f"open_followups: expected one {TRACKER} entry")
    queue.remove(entries[0])
    if any(entry.get("area") == TRACKER for entry in record["closed_followups"]):
        raise SystemExit(f"closed_followups: {TRACKER} is already closed")
    record["closed_followups"].append(CLOSED)

    dump_like(matrix_raw, matrix)
    dump_like(record_raw, record)
    if not args.write:
        print("every edit applies; nothing written (pass --write to apply)")
        return 0
    texts = [dump_like(matrix_raw, matrix), dump_like(record_raw, record)]
    for path, text in zip((matrix_path, record_path), texts):
        path.write_text(text, encoding="utf-8")
    print("wrote R07's edits to acceptance_matrix.json and acceptance.json")
    return 0


if __name__ == "__main__":
    sys.exit(main())
