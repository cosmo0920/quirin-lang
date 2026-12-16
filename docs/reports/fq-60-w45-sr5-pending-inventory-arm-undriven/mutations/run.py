#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card FQ-60 mutation harness: delete each inventory arm and record which
tests turn red. Run from the worktree root through the toolchain env:

    sh <checkout>/private/toolchain/env.sh python3 \
        docs/reports/fq-60-w45-sr5-pending-inventory-arm-undriven/mutations/run.py

Every mutated file is restored by rewriting its bytes, and the round trip is
asserted; a green baseline runs after the last mutation. Logs (test lines and
exit) go beside this script; full cargo output goes under private/.
"""

import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path.cwd()
HERE = pathlib.Path(__file__).resolve().parent
PRIVATE = ROOT / "private" / "fq60-mutations"

PROJECTION = "crates/qcore-audit/src/projection.rs"
LEGACY_C = "crates/qcore-c-gateway/src/legacy_c.rs"

PENDING_ARM = (
    PROJECTION,
    "}) if summary.status == AnalysisStatus::Pending && !inventory.supports_unit_safe() => {",
    "}) if false && summary.status == AnalysisStatus::Pending && !inventory.supports_unit_safe() => {",
)
SAFE_ARM = (
    PROJECTION,
    "Ok(UnrestrictedLegacyResult::Safe(certificate)) if !inventory.supports_unit_safe() => {",
    "Ok(UnrestrictedLegacyResult::Safe(certificate)) if false && !inventory.supports_unit_safe() => {",
)
GATEWAY_PENDING_SCOPE = (
    LEGACY_C,
    "            let withheld = unread_selected_definitions(source_functions.as_deref(), &summary)\n"
    "                .or_else(|| {",
    "            let withheld = unread_selected_definitions(source_functions.as_deref(), &summary)\n"
    "                .or_else(|| if true { None } else {",
)

UNIT = ["cargo", "test", "-p", "qcore-audit", "--lib", "inventory_arm_tests"]
ROUTE = ["cargo", "test", "-p", "qcore-audit", "--test", "sr5_pending_gates"]

MUTATIONS = [
    ("pending-arm-unit", [PENDING_ARM], UNIT),
    ("safe-arm-unit", [SAFE_ARM], UNIT),
    ("pending-arm-route", [PENDING_ARM], ROUTE),
    ("safe-arm-route", [SAFE_ARM], ROUTE),
    ("gateway-pending-scope-route", [GATEWAY_PENDING_SCOPE], ROUTE),
    ("gateway-pending-scope-and-pending-arm-route", [GATEWAY_PENDING_SCOPE, PENDING_ARM], ROUTE),
    ("baseline-unit", [], UNIT),
    ("baseline-route", [], ROUTE),
]


def run(name, edits, command):
    originals = {}
    for path, old, new in edits:
        target = ROOT / path
        data = originals.setdefault(path, target.read_bytes())
        text = target.read_text()
        assert text.count(old) == 1, (name, path, old)
        target.write_text(text.replace(old, new))
    try:
        full = [sys.executable, "scripts/gate_slot.py", "build", "--", *command]
        done = subprocess.run(full, cwd=ROOT, capture_output=True, text=True)
    finally:
        for path, data in originals.items():
            (ROOT / path).write_bytes(data)
            assert (ROOT / path).read_bytes() == data, path
    output = done.stdout + done.stderr
    (PRIVATE / f"{name}.log").write_text(output)
    lines = [
        line
        for line in output.splitlines()
        if line.startswith("test ") or line.startswith("test result")
    ]
    (HERE / f"{name}.log").write_text(
        "\n".join([f"$ {' '.join(command)}", *lines, f"exit {done.returncode}", ""])
    )
    red = sorted(
        line.split()[1] for line in lines if line.endswith("FAILED") and line.startswith("test ")
    )
    return {"mutation": name, "command": " ".join(command), "exit": done.returncode, "red": red}


def main():
    PRIVATE.mkdir(parents=True, exist_ok=True)
    results = [run(*mutation) for mutation in MUTATIONS]
    (HERE / "summary.json").write_text(json.dumps(results, indent=2) + "\n")
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
