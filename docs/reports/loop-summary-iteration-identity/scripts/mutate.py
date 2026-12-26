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

"""Mutate each check of card LOOP-SUMMARY-ITERATION-IDENTITY and run its controls.

Usage: mutate.py TREE LOGDIR [NAME...]   (TREE is a scratch copy of the
repository; with names, only those mutations run)

Each mutation replaces one text exactly once, runs the three suites with a
timeout, and restores the file by rewriting its bytes. A mutation is caught
when a suite fails by a test failure; a build failure is reported as INVALID.
A green baseline runs first and last.
"""
import re
import subprocess
import sys
from pathlib import Path

IDENTITY = "crates/qcore-core/src/iteration_identity.rs"
LOWER = "crates/qcore-core/src/cleanup_lowering.rs"
OWNERSHIP = "crates/qcore-core/src/ownership.rs"
DRIVER = "crates/qcore-verification/src/driver/loop_summary.rs"
MUTATIONS = [
    ("literal-every-iteration", IDENTITY, "if iteration == 0 {", "if iteration < u64::MAX {"),
    ("narrower-stride", IDENTITY, "= 1 << 32;", "= 1 << 31;"),
    ("wide-literal", IDENTITY, "if site >= ITERATION_IDENTITY_STRIDE {", "if site == u64::MAX {"),
    ("driver-ignores-iteration", DRIVER, "match iteration_identity(*resource, iteration) {", "match iteration_identity(*resource, iteration.min(0)) {"),
    ("driver-duplicate", DRIVER, "if !repeats || !self.resources.contains(&identity) => {", "if !repeats || identity > 0 => {"),
    ("driver-custody-gate", DRIVER, "if count > 1\n", "if count > 1 << 40\n"),
    ("driver-outer-drop", DRIVER, "Ok(()) => outer_drop.map_or(Ok(()), |place| {", "Ok(()) => outer_drop.filter(String::is_empty).map_or(Ok(()), |place| {"),
    ("lowering-duplicate-declared", LOWER, "if declared.len() != self.resources.len() {", "if declared.len() > self.resources.len() {"),
    ("lowering-duplicate-acquired", LOWER, "if !acquired.insert(*resource) {", "if !acquired.insert(*resource) && declared.is_empty() {"),
    ("lowering-leak", LOWER, "SourceOp::Return(_) => {\n                    if !custody.live.is_empty() {", "SourceOp::Return(_) => {\n                    if custody.live.len() > 9 {"),
    ("ownership-name", OWNERSHIP, "let owner = Place::name(owner);\n        if self.bindings.contains_key(&owner) {", "let owner = Place::name(owner);\n        if self.bindings.contains_key(&owner) && id == u64::MAX {"),
]
GATE = ["python3", "scripts/gate_slot.py", "build", "--"]
SUITES = [
    [*GATE, "cargo", "test", "-p", "qcore-core", "--lib", "iteration_identity", "--", "--test-threads", "2"],
    [*GATE, "cargo", "test", "-p", "qcore-compiler", "--test", "source_loop_emission", "--", "--test-threads", "2"],
    [*GATE, "cargo", "test", "-p", "qcore-compiler", "--test", "source_loop_summary", "--", "--test-threads", "2"],
]


def run(tree: Path, log: Path) -> str:
    """`pass`, `caught: TESTS`, `caught: timeout`, `caught: abort`, or `INVALID`."""
    text, failed, verdict = "", set(), "pass"
    for suite in SUITES:
        try:
            # `timeout` signals its whole group, so a looping child ends too.
            done = subprocess.run(["timeout", "-k", "5", "900", *suite], cwd=tree,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        except OSError as error:
            return f"INVALID {error}"
        output = done.stdout.decode(errors="replace")
        text += output
        if "could not compile" in output:
            verdict = "INVALID"
            break
        failed.update(re.findall(r"^test (?:iteration_identity::tests::)?(\S+) \.\.\. FAILED$", output, re.M))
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
