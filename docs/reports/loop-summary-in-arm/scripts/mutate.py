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

"""Mutate each check of card LOOP-SUMMARY-IN-ARM and run its controls.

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

OWN = "crates/qcore-core/src/ownership.rs"
DRIVER = "crates/qcore-verification/src/driver.rs"
SUMMARY = "crates/qcore-verification/src/driver/loop_summary.rs"
CALL = "crates/qcore-verification/src/driver/loop_call.rs"
MUTATIONS = [
    # The scope rule.
    ("scope-hides-live", OWN, "if !live.is_empty() {\n            return Err(OwnershipError::LiveAtScopeEnd(live));", "if live.len() > 99 {\n            return Err(OwnershipError::LiveAtScopeEnd(live));"),
    ("scope-keeps-names", OWN, "self.bindings.retain(|place, _| outside.contains(place));", "self.bindings.retain(|_, _| true);"),
    ("scope-forgets-outer-release", OWN, "self.bindings.retain(|place, _| outside.contains(place));", "self.bindings.retain(|place, binding| outside.contains(place) && !matches!(binding, Binding::Dropped));"),
    # The loop in an arm.
    ("no-scope", SUMMARY, "        if position.conditional() {\n            let body = output.ownership.split_off", "        if false {\n            let body = output.ownership.split_off"),
    ("scope-takes-the-arm", SUMMARY, "let own_operations = output.ownership.len();", "let own_operations = 0;"),
    ("no-scope-in-continuation", SUMMARY, "        if position.conditional() {\n            let body = output.ownership.split_off", "        if position == ArmPosition::Arm {\n            let body = output.ownership.split_off"),
    ("arm-records-a-step", SUMMARY, "&& !position.conditional()", "&& (!position.conditional() || start < usize::MAX)"),
    ("path-without-enclosing", SUMMARY, "            .enclosing_ownership\n            .iter()\n", "            .enclosing_ownership\n            .iter()\n            .take(0)\n"),
    ("path-innermost-only", SUMMARY, "            .enclosing_ownership\n            .iter()\n", "            .enclosing_ownership\n            .iter()\n            .rev()\n            .take(1)\n"),
    ("path-without-the-arm", SUMMARY, ".chain(&output.ownership)", ".chain(output.ownership.iter().take(0))"),
    ("enclosing-lost", DRIVER, "        output.ownership = self\n            .enclosing_ownership\n            .pop()\n            .expect(\"this level lent its own operations\");", "        self.enclosing_ownership.pop();"),
    ("maximum-flow-of-one-iteration", SUMMARY, "                output.flow = expected;\n", "                let _ = expected;\n"),
    ("repeated-body-gate", SUMMARY, "if count > 1\n            && operations", "if count > 9999\n            && operations"),
    # Copies of an arm.
    ("copies-not-applied", DRIVER, "        loop_summary::refuse_repeated_acquisitions(\n            span,\n            &condition,\n            &then_output.lowering,\n            &else_output.lowering,\n        )?;\n", ""),
    ("copies-swapped-arms", SUMMARY, "if then_copies > 1 && acquires(then_arm) || else_copies > 1 && acquires(else_arm) {", "if else_copies > 1 && acquires(then_arm) || then_copies > 1 && acquires(else_arm) {"),
    ("copies-any-loop", SUMMARY, "if then_copies > 1 && acquires(then_arm) || else_copies > 1 && acquires(else_arm) {", "if then_copies > 1 || else_copies > 1 {"),
    ("copies-not", DRIVER, "(else_copies, then_copies)\n", "(then_copies, else_copies)\n"),
    ("copies-and", DRIVER, "                        .saturating_mul(right_else)\n                        .saturating_add(left_else),", "                        .saturating_mul(right_else),"),
    ("copies-or", DRIVER, "left_then.saturating_add(left_else.saturating_mul(right_then)),", "left_else.saturating_mul(right_then),"),
    ("copies-outer-arm-only", SUMMARY, "        } => acquires(then_arm) || acquires(else_arm),", "        } => then_arm.is_empty() && else_arm.is_empty(),"),
    # Calls.
    ("call-position-unnamed", CALL, "        let why = if position.conditional()\n", "        let why = if position.conditional() && self.role == Role::Forwarded\n"),
    ("call-arm-loop-unnamed", CALL, "            .is_some_and(|body| has_summary_loop_in_arm(self.parsed, &body.statements))", "            .is_some_and(|body| body.statements.is_empty())"),
    ("call-admitted-in-arm", CALL, "if position.conditional() || self.role == Role::Forwarded {", "if self.role == Role::Forwarded {"),
]
# The limit is inside the slot, so waiting for one is never read as a timeout.
GATE = ["python3", "scripts/gate_slot.py", "build", "--", "timeout", "-k", "5", "900"]
SUITES = [
    [*GATE, "cargo", "test", "-p", "qcore-core", "--lib", "--", "--test-threads", "2", "ownership"],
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
        failed.update(re.findall(r"^test (?:ownership::tests::)?(\S+) \.\.\. FAILED$", output, re.M))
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
