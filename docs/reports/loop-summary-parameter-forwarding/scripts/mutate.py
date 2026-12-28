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

"""Mutate each check of card LOOP-SUMMARY-PARAMETER-FORWARDING and run its controls.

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

CALL = "crates/qcore-core/src/bounded_call.rs"
EMIT = "crates/qcore-core/src/c_emit.rs"
DRIVER_CALL = "crates/qcore-verification/src/driver/loop_call.rs"
MUTATIONS = [
    # The rule and the function's construction.
    ("rule-admits-narrowing", CALL, "conversion_is_total(from, to, target) == Ok(true)", "conversion_is_total(from, to, target).is_ok()"),
    ("rule-not-applied", CALL, "if !forward_admitted(*from, *to, target) {", "if !forward_admitted(*from, *to, target) && position == usize::MAX {"),
    ("chain", CALL, "if function.forwarded().next().is_some() {", "if function.forwarded().nth(1).is_some() {"),
    ("forward-count", CALL, "if function.parameters.len() != arguments.len() {\n        return Err(BoundedCallRefusal::ArgumentCount {\n            expected", "if function.parameters.len() > arguments.len() {\n        return Err(BoundedCallRefusal::ArgumentCount {\n            expected"),
    ("forward-literal", CALL, "if !argument_admitted(*to, *value, function.target()) {", "if !argument_admitted(*to, *value, function.target()) && *value < 0 {"),
    ("callee-error", CALL, "if function.error.is_some() && function.error != error {", "if function.error.is_some() && error.is_none() {"),
    ("callee-sites", CALL, "if sites.contains(site) {", "if sites.contains(site) && *site == 0 {"),
    # The composed runs and the emitted intermediate function.
    ("runs-value", CALL, "ForwardedArgument::Parameter(index) => arguments[*index],", "ForwardedArgument::Parameter(index) => arguments[*index].min(1),"),
    ("runs-first-parameter", CALL, "ForwardedArgument::Parameter(index) => arguments[*index],", "ForwardedArgument::Parameter(index) => arguments[*index * 0],"),
    ("emitted-parameter", CALL, 'format!("({})q_arg_{index}", c_type(*ty))', 'format!("({})q_arg_{}", c_type(*ty), index * 0)'),
    ("emitted-epoch", CALL, '.then(|| "q_epoch".to_owned())', '.then(|| "0 * q_epoch".to_owned())'),
    ("emitted-ignores-failure", CALL, '"    if ({call} != QERR_NONE) {{"', '"    if ({call} == (enum qcore_error_tag)-1) {{"'),
    ("emit-callee-missing", EMIT, "std::iter::once(call.function()).chain(call.function().forwarded())", "std::iter::once(call.function()).chain(call.function().forwarded().take(0))"),
    ("emit-order", EMIT, "leaves.into_iter().chain(callers)", "callers.into_iter().chain(leaves)"),
    ("epochs-callee-alone", EMIT, "&& (epochs.contains(function.name()) || epochs.contains(callee.name()))", "&& epochs.contains(function.name())"),
    ("epochs-caller-alone", EMIT, "&& (epochs.contains(function.name()) || epochs.contains(callee.name()))", "&& epochs.contains(callee.name())"),
    ("callee-loop-not-computed", CALL, "BoundedStep::Call { function, .. } => function.acquires_in_loop(),", "BoundedStep::Call { .. } => false,"),
    # The route.
    ("route-forwards-again", DRIVER_CALL, "if position.conditional() || self.role == Role::Forwarded {", "if position.conditional() {"),
    ("route-in-arm", DRIVER_CALL, "if position.conditional() || self.role == Role::Forwarded {", "if self.role == Role::Forwarded {"),
    ("route-literal-in-callee", DRIVER_CALL, "if self.role == Role::Callee && !forwards {", "if self.role == Role::Callee && !forwards && arguments.is_empty() {"),
    ("route-local-hides", DRIVER_CALL, "if self.local_usage_names.contains_key(name) || self.owners.contains_key(name) {", "if self.local_usage_names.contains_key(name) && !self.owners.contains_key(name) {"),
    ("route-refusal-code", DRIVER_CALL, "if call.forwards {\n                unemittable(span, name, &message)", "if !call.forwards {\n                unemittable(span, name, &message)"),
    ("route-representative", DRIVER_CALL, "ForwardedArgument::Parameter(_) => 1,", "ForwardedArgument::Parameter(_) => 0,"),
    ("route-callee-flow", DRIVER_CALL, ".then(called)", ".then(&segments[0])"),
    ("declared-not-checked", DRIVER_CALL, "        .any(|step| matches!(step.kind, RunTimeKind::Call { .. }))", "        .any(|step| matches!(step.kind, RunTimeKind::Call { .. }) && steps.len() > 99)"),
]
# The limit is inside the slot, so waiting for one is never read as a timeout.
GATE = ["python3", "scripts/gate_slot.py", "build", "--", "timeout", "-k", "5", "900"]
SUITES = [
    [*GATE, "cargo", "test", "-p", "qcore-core", "--lib", "--", "--test-threads", "2", "bounded_call"],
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
        failed.update(re.findall(r"^test (?:bounded_call::tests::)?(\S+) \.\.\. FAILED$", output, re.M))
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
