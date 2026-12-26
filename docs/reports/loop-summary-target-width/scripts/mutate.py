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

"""Mutate each check of card LOOP-SUMMARY-TARGET-WIDTH and run its controls.

Usage: mutate.py TREE LOGDIR [NAME...]   (TREE is a scratch copy of the
repository; with names, only those mutations run)

The runner is card LOOP-SUMMARY-EMISSION's, with this card's mutations and
suites: each mutation replaces one text exactly once and is restored by
rewriting its bytes, and a green baseline runs first and last.
"""
import importlib.util
from pathlib import Path

RUNNER = Path(__file__).resolve().parents[2] / "loop-summary-emission/scripts/mutate.py"
spec = importlib.util.spec_from_file_location("loop_summary_emission_mutate", RUNNER)
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)

SUMMARY = "crates/qcore-core/src/source_loop_summary.rs"
CALL = "crates/qcore-core/src/bounded_call.rs"
EMIT = "crates/qcore-core/src/c_emit.rs"
DRIVER = "crates/qcore-verification/src/driver.rs"
ROUTES = "crates/qcore-verification/src/driver/source_routes.rs"
LOOP_CALL = "crates/qcore-verification/src/driver/loop_call.rs"
GUESS = (
    "target.or(Some(&RecordedTarget { pointer_width: crate::scalar_types::PointerWidth::W64, "
    "triple: String::new(), compiler: String::new() }))"
)
runner.MUTATIONS = [
    ("width-guessed", SUMMARY, "ty.range(target)", f"ty.range({GUESS})"),
    ("width-ignored", SUMMARY, "ty.range(target)", "ty.range(None)"),
    ("bool-counts", SUMMARY, "if !ty.is_integer() {", "if ty.is_float() {"),
    ("argument-range", CALL, "ty.contains(value, target)", "(ty.is_target_width() || ty.contains(value, target))"),
    ("argument-no-target", CALL, "ty.contains(value, target)", "(target.is_none() && ty.is_target_width() || ty.contains(value, target))"),
    ("parameter-no-target", CALL, "ty.bits(target).is_err()", "!ty.is_integer()"),
    ("function-drops-target", CALL, "parameters.iter().any(|ty| ty.is_target_width())", "parameters.is_empty()"),
    ("function-keeps-any-target", CALL, "parameters.iter().any(|ty| ty.is_target_width())", "!parameters.is_empty()"),
    ("callee-assertion", EMIT, ".chain(callees.values().filter_map(|function| function.target()))", ".chain(None)"),
    ("module-assertion", DRIVER, "log_level, checked.target_assumption.as_ref())", "log_level, None)"),
    ("stddef-include", EMIT, '"#include <stddef.h>\\n"', '"\\n"'),
    ("assumption-dropped", DRIVER, ".filter(|_| names_target_width_parameter(parsed))", ".filter(|_| false)"),
    ("assumption-always", DRIVER, ".filter(|_| names_target_width_parameter(parsed))", ".filter(|_| true)"),
    ("route-drops-target", ROUTES, "input.ranges,\n                input.target,\n            )\n            .and_then", "input.ranges,\n                None,\n            )\n            .and_then"),
    ("call-drops-target", LOOP_CALL, "&loops,\n            self.target,", "&loops,\n            None,"),
]
runner.SUITES = [
    ["cargo", "test", "-p", "qcore-core", "--lib", "--", "bounded_call", "source_loop_summary"],
    ["cargo", "test", "-p", "qcore-compiler", "--test", "source_loop_summary",
     "--test", "source_loop_emission", "--no-fail-fast"],
]
runner.QUIET = set()

if __name__ == "__main__":
    raise SystemExit(runner.main())
