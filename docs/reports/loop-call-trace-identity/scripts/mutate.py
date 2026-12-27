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

"""Mutate each check of card LOOP-CALL-TRACE-IDENTITY and run its controls.

Usage: mutate.py TREE LOGDIR [NAME...]   (TREE is a scratch copy of the
repository; with names, only those mutations run)

Each mutation replaces one text exactly once, runs the suites in order with a
timeout until one fails, and restores the file by rewriting its bytes. A
mutation is caught when a suite fails by a test failure, and the failures named
are that suite's; a build failure is reported as INVALID.
A green baseline runs first and last.
"""
import re
import subprocess
import sys
from pathlib import Path

IDENTITY = "crates/qcore-core/src/iteration_identity.rs"
CALL = "crates/qcore-core/src/bounded_call.rs"
LOWER = "crates/qcore-core/src/cleanup_lowering.rs"
CFG = "crates/qcore-core/src/cfg.rs"
EMIT = "crates/qcore-core/src/c_emit.rs"
DRIVER_CALL = "crates/qcore-verification/src/driver/loop_call.rs"
DRIVER_LOOP = "crates/qcore-verification/src/driver/loop_summary.rs"
MUTATIONS = [
    ("epoch-limit", IDENTITY, "epochs.end <= IDENTITY_EPOCHS)", "epochs.end <= IDENTITY_EPOCHS + 1)"),
    ("epoch-wide-literal", IDENTITY, "if count > 1 && site >=", "if count > 2 && site >="),
    ("epoch-upper-half", IDENTITY, ".checked_add(site / ITERATION_IDENTITY_STRIDE)", ".checked_add(site / u64::MAX)"),
    ("identity-ignores-epoch", IDENTITY, "    epoch\n        .checked_mul(", "    epoch\n        .min(0)\n        .checked_mul("),
    ("trace-ignores-iteration", CALL, "event.trace(self.epochs.start, iteration)", "event.trace(self.epochs.start, iteration.min(0))"),
    ("trace-ignores-epoch", CALL, "trace.push(event.trace(self.epochs.start, 0));", "trace.push(event.trace(0, 0));"),
    ("emitted-ignores-counter", CALL, "(q_epoch + (uint64_t)q_i_{index})", "(q_epoch + 0 * (uint64_t)q_i_{index})"),
    ("emitted-ignores-epoch", CALL, "(q_epoch + (uint64_t)q_i_{index})", "(0 * q_epoch + (uint64_t)q_i_{index})"),
    ("emitted-call-epoch", CALL, 'format!("UINT64_C({})", self.epochs.start)', 'format!("UINT64_C({})", self.epochs.end)'),
    ("emitted-cleanup-literal", CALL, 'epochs.then_some("q_epoch"),\n                    "        ",', 'epochs.then_some("q_epoch").filter(|_| false),\n                    "        ",'),
    ("call-collision", CALL, "if site == other && start < end {", "if site == other && start + 1 < end {"),
    ("call-end", CALL, "call.epochs.end.max(epochs.end)", "call.epochs.end.max(epochs.start)"),
    ("shared-computed", CALL, "&& epochs.contains(", "&& epochs.end == 0 && epochs.contains("),
    ("shared-literal", CALL, ".find(|site| identities.contains(site))", ".find(|site| **site == u64::MAX && identities.contains(site))"),
    ("lowering-epoch-order", LOWER, "if call.epochs().start < *epochs {", "if call.epochs().end < *epochs {"),
    ("lowering-shared", LOWER, "call.shared_identity(declared)", "call.shared_identity(declared).filter(|id| *id == 0)"),
    ("graph-epoch-overlap", CFG, "if pair[1].start < pair[0].end {", "if pair[1].end < pair[0].end {"),
    ("graph-shared", CFG, "call.shared_identity(&resource_set)", "call.shared_identity(&resource_set).filter(|id| *id == 0)"),
    ("emit-literal-loop", EMIT, "if function.acquires_in_loop()", "if function.acquires_in_loop() && call.epochs().start > 9"),
    ("emit-literal-later-call", EMIT, "call.epochs().start > 0", "call.epochs().start > 9"),
    ("emit-always-computed", EMIT, "if function.acquires_in_loop()", "if !function.resources().is_empty()"),
    ("driver-epoch-not-advanced", DRIVER_CALL, "self.call_epoch = bounded.epochs().end;", "self.call_epoch = bounded.epochs().start;"),
    ("driver-loop-not-scoped", DRIVER_LOOP, "self.summary_loops += 1;", "self.summary_loops += 0;"),
]
# The limit is inside the slot, so waiting for one is never read as a timeout.
GATE = ["python3", "scripts/gate_slot.py", "build", "--", "timeout", "-k", "5", "900"]
SUITES = [
    [*GATE, "cargo", "test", "-p", "qcore-core", "--lib", "--", "--test-threads", "2", "iteration_identity", "bounded_call"],
    [*GATE, "cargo", "test", "-p", "qcore-compiler", "--test", "source_loop_emission", "--", "--test-threads", "2"],
    [*GATE, "cargo", "test", "-p", "qcore-compiler", "--test", "source_loop_summary", "--", "--test-threads", "2"],
]


def run(tree: Path, log: Path) -> str:
    """`pass`, `caught: TESTS`, `caught: timeout`, `caught: abort`, or `INVALID`."""
    text, failed, verdict = "", set(), "pass"
    for suite in SUITES:
        try:
            done = subprocess.run(suite, cwd=tree,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        except OSError as error:
            return f"INVALID {error}"
        output = done.stdout.decode(errors="replace")
        text += output
        if "could not compile" in output:
            verdict = "INVALID"
            break
        failed.update(re.findall(r"^test (?:(?:iteration_identity|bounded_call)::tests::)?(\S+) \.\.\. FAILED$", output, re.M))
        if done.returncode == 124:
            verdict = "caught: timeout"
        elif done.returncode and not failed:
            verdict = "caught: abort"
        if done.returncode:
            break
    log.write_text(text)
    return "caught: " + ", ".join(sorted(failed)) if failed else verdict


def main() -> int:
    tree, logs = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    logs.mkdir(parents=True, exist_ok=True)
    bad = 0
    print("baseline-before:", first := run(tree, logs / "baseline-before.log"), flush=True)
    bad += first != "pass"
    for name, file, old, new in MUTATIONS:
        if sys.argv[3:] and name not in sys.argv[3:]:
            continue
        path = tree / file
        original = path.read_bytes()
        source = original.decode()
        if source.count(old) != 1:
            print(f"{name}: INVALID, the text occurs {source.count(old)} times")
            bad += 1
            continue
        try:
            path.write_text(source.replace(old, new))
            verdict = run(tree, logs / f"{name}.log")
        finally:
            path.write_bytes(original)
        assert path.read_bytes() == original
        print(f"{name}: {verdict}", flush=True)
        bad += not verdict.startswith("caught")
    print("baseline-after:", last := run(tree, logs / "baseline-after.log"), flush=True)
    bad += last != "pass"
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
