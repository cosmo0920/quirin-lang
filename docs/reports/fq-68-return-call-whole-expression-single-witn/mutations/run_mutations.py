#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FQ-68 mutation harness: which rows of return_position_modeled_call.rs see
the whole-expression premise.

Each mutation rewrites legacy_return_call.rs, runs the test binary, records the
per-test outcomes, then restores the original bytes (asserting the round trip).
A green baseline runs last. Run from the worktree root through env.sh and the
build lane of scripts/gate_slot.py; logs go to the directory named by --out.
"""
from __future__ import annotations

import argparse
import pathlib
import re
import subprocess
import sys

SOURCE = pathlib.Path("crates/qcore-c-gateway/src/legacy_return_call.rs")
EXTENT = "    (close == texts.len() - 1).then_some(name)\n"
TEST = "return_position_modeled_call"
SOLE = "a_tail_after_the_call_cannot_launder_the_produced_site"

OFF = "    let _ = close;\n    Some(name)\n"
MUTATIONS = [
    # (name, replacement for EXTENT, test binary, extra test-harness args)
    ("extent-off", OFF, TEST, []),
    # The same mutation with the pre-FQ-68 sole witness skipped, which is what
    # deleting it would leave.
    ("extent-off-without-sole-witness", OFF, TEST, ["--skip", SOLE]),
    ("extent-off-adversarial", OFF, "adversarial_never_safe", []),
    ("baseline", EXTENT, TEST, []),
    ("baseline-adversarial", EXTENT, "adversarial_never_safe", []),
]


def cargo(test: str, extra: list[str]) -> subprocess.CompletedProcess[str]:
    config = subprocess.run(
        [sys.executable, "scripts/test_link_config.py"], check=True, capture_output=True, text=True
    ).stdout.split()
    return subprocess.run(
        ["cargo", "test", *config, "-p", "qcore-c-gateway", "--test", test, "--", *extra],
        capture_output=True,
        text=True,
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, type=pathlib.Path)
    out = parser.parse_args().out
    out.mkdir(parents=True, exist_ok=True)
    original = SOURCE.read_bytes()
    assert original.decode().count(EXTENT) == 1, "mutation site moved"
    summary = []
    try:
        for name, replacement, test, extra in MUTATIONS:
            SOURCE.write_bytes(original.decode().replace(EXTENT, replacement).encode())
            result = cargo(test, extra)
            (out / f"{name}.log").write_text(result.stdout + result.stderr)
            failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED$", result.stdout, re.M)))
            counts = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", result.stdout)
            summary.append(f"{name}: exit {result.returncode}; passed/failed {counts}; red {failed}")
    finally:
        SOURCE.write_bytes(original)
    assert SOURCE.read_bytes() == original, "restore round trip failed"
    (out / "summary.txt").write_text("\n".join(summary) + "\n")
    print("\n".join(summary))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
