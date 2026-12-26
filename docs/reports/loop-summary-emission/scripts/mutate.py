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

"""Mutate each check of card LOOP-SUMMARY-EMISSION and run its controls.

Usage: mutate.py TREE LOGDIR [NAME...]   (TREE is a scratch copy of the
repository; with names, only those mutations run)

Each mutation replaces one text exactly once, runs the two suites with a
timeout, and restores the file by rewriting its bytes. A mutation is caught
when a suite fails by a test failure; a build failure is reported as INVALID.
A green baseline runs first and last.
"""
import re
import subprocess
import sys
from pathlib import Path

CALL = "crates/qcore-core/src/bounded_call.rs"
CFG = "crates/qcore-core/src/cfg.rs"
LOWER = "crates/qcore-core/src/cleanup_lowering.rs"
DRIVER = "crates/qcore-verification/src/driver/loop_call.rs"
MUTATIONS = [
    ("inclusive-comparison", CALL, "q_i_{index} < q_arg_{parameter}", "q_i_{index} <= q_arg_{parameter}"),
    ("counter-type", CALL, "let ty = c_type(self.parameters[*parameter]);", 'let ty = "int8_t";'),
    ("argument-range", CALL, "fixed_width(ty) && ty.contains(value, None)", "fixed_width(ty) && value < i128::MAX"),
    ("iteration-count", CALL, "u64::try_from(argument.max(0))", "u64::try_from(argument.max(1))"),
    ("call-ceiling", CALL, "if call.event_count() > MAX_CALL_EVENTS {", "if call.event_count() == u64::MAX {"),
    ("program-ceiling", DRIVER, "if self.call_events > MAX_CALL_EVENTS {", "if self.call_events == u64::MAX {"),
    ("constant-type", DRIVER, "&& *ty != ScalarType::I32", "&& *ty == ScalarType::Bool"),
    ("argument-count", CALL, "if function.parameters.len() != arguments.len() {", "if function.parameters.len() < arguments.len() {"),
    ("body-leak", CALL, "if !own.is_empty() {", "if own.len() > 9 {"),
    ("body-releases-outer", CALL, "&& live.contains(resource)", "&& live.len() > 9"),
    ("shared-identity-lowering", LOWER, ".find(|resource| declared.contains(resource))", ".find(|resource| declared.len() > 9 && declared.contains(resource))"),
    ("shared-identity-graph", CFG, ".find(|resource| resource_set.contains(resource))", ".find(|resource| resource_set.len() > 9 && resource_set.contains(resource))"),
    ("callee-cleanup", CALL, "for resource in self.resources.iter().rev() {", "for resource in self.resources.iter().rev().skip(2) {"),
    ("callee-cleanup-order", CALL, "for resource in self.resources.iter().rev() {", "for resource in &self.resources {"),
    ("caller-cleanup-edge", LOWER, "let block = cleanup_block(self.program, cleanup, error, live)?;\n                            self", "let block = cleanup_block(self.program, cleanup, error, &[])?;\n                            self"),
    ("caller-charge", DRIVER, ".saturating_add(callee_flow.total().get(\"allocations\"))", ".saturating_add(0 * callee_flow.total().get(\"allocations\"))"),
    ("call-in-arm", DRIVER, "if position.conditional() || self.role == Role::Callee {", "if self.role == Role::Callee {"),
    ("callee-that-calls", DRIVER, "if position.conditional() || self.role == Role::Callee {", "if position.conditional() {"),
]
SUITES = [
    ["cargo", "test", "-p", "qcore-core", "--lib", "bounded_call"],
    ["cargo", "test", "-p", "qcore-compiler", "--test", "source_loop_emission"],
]
# These two make most emitted loops endless and printing; run the one native
# test whose loop prints nothing.
QUIET = {"inclusive-comparison", "counter-type"}


def run(tree: Path, log: Path, quiet: bool = False) -> str:
    """`pass`, `caught: TESTS`, `caught: timeout`, `caught: abort`, or `INVALID`."""
    text, failed, verdict = "", set(), "pass"
    for index, suite in enumerate(SUITES):
        if quiet and index == 1:
            suite = [*suite, "the_counter_reaches_the_i32_maximum_and_stops"]
        try:
            # `timeout` signals its whole group, so a looping child ends too.
            done = subprocess.run(["timeout", "-k", "5", "300", *suite], cwd=tree,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        except OSError as error:
            return f"INVALID {error}"
        output = done.stdout.decode(errors="replace")
        text += output
        if "could not compile" in output:
            verdict = "INVALID"
            break
        failed.update(re.findall(r"^test (?:bounded_call::tests::)?(\S+) \.\.\. FAILED$", output, re.M))
        if done.returncode == 124:
            verdict = "caught: timeout"
        elif done.returncode and not failed:
            verdict = "caught: abort"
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
            verdict = run(tree, logs / f"{name}.log", name in QUIET)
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
