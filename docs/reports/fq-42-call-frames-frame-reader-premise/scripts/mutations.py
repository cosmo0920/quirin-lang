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
"""Card FQ-42 (CALL-FRAMES-FRAME-READER-PREMISE): falsify every exclusion of
the call frame's reader, from the call-frame rule's side.

`cfg.conditional_names` = `unique_local_names ∩ frame_protected_locals −
formals` is the frame the call arm of `Facts::step` keeps names for. Each
mutation below removes one exclusion of that construction and names the
controls of `frame_reader_premise` (tests/unit/call_frame_reader_premise.rs)
that must go red. A control going red means the analyzer settled, across a
contracted call, a site whose name the call may rewrite or does not designate:
the unsound call-frame decision.

The committed tree is never edited. The harness copies the worktree's tracked
and untracked-but-not-ignored files into a temporary directory, mutates the
copy, and builds it with its own target directory. Every anchor is checked to
occur exactly once in its file before it is replaced: a non-unique anchor
mutates an unrelated rule (the defect `JOINED-PROVENANCE-CALL-FRAMES` §5
recorded). A mutation passes only when the failing set of the suite is
exactly the expected set, so attribution is exact, and the baseline copy must
be green first.

Usage: python3 docs/reports/fq-42-call-frames-frame-reader-premise/scripts/mutations.py \
           [--worktree DIR] [--scratch DIR]
"""
from __future__ import annotations

import argparse
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

SUITE = "frame_reader_premise"
LEGACY_C = "crates/qcore-c-gateway/src/legacy_c.rs"
TYPED = "crates/qcore-c-gateway/src/typed_field_access.rs"

MUTATIONS = [
    (
        "static duration: a `static`/`_Thread_local` local enters the frame",
        LEGACY_C,
        "                && !static_duration.contains(name)\n",
        "",
        {"a_static_local_is_not_carried_across_a_call"},
    ),
    (
        "block-scope extern (card FQ-42's fix reverted): an `extern` local enters the frame",
        LEGACY_C,
        "                && !linkage.contains(name)\n",
        "",
        {
            "a_block_scope_extern_object_is_not_carried_across_a_call",
            "a_block_scope_extern_is_outside_the_frame_reader_itself",
        },
    ),
    (
        "file scope: a name the unit declares at file scope enters the frame",
        LEGACY_C,
        "                && !file_scope.contains(name)\n",
        "",
        {"a_file_scope_object_is_not_carried_across_a_call"},
    ),
    (
        "address-taken: a name a `&` reaches stays in the frame",
        LEGACY_C,
        "        if let Some(name) = body.get(cursor) {\n            protected.remove(*name);\n        }",
        "        let _ = body.get(cursor);",
        {"an_address_taken_local_is_not_carried_across_a_call"},
    ),
    (
        "shadowed (reader): `unique_local_names` keeps a name declared twice",
        TYPED,
        "    seen.retain(|name| !repeated.contains(name));\n",
        "    let _ = &repeated;\n",
        {"a_shadowed_local_is_not_carried_across_a_call"},
    ),
    (
        "shadowed (frame build): the intersection with `unique_local_names` is dropped",
        LEGACY_C,
        "        cfg.conditional_names = unique\n            .intersection(&parser.frame_protected)\n",
        "        cfg.conditional_names = parser\n            .frame_protected\n            .iter()\n",
        {"a_shadowed_local_is_not_carried_across_a_call"},
    ),
    (
        "formal: the formal subtraction is dropped",
        LEGACY_C,
        "            .filter(|name| !parser.formal_parameters.contains(*name))\n",
        "            .filter(|_| true)\n",
        {"a_formal_shadowed_in_the_body_is_not_carried_across_a_call"},
    ),
]


def copy_tree(worktree: pathlib.Path, into: pathlib.Path) -> None:
    listed = subprocess.run(
        ["git", "-C", str(worktree), "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        check=True,
        capture_output=True,
    ).stdout.split(b"\0")
    for raw in listed:
        if not raw:
            continue
        relative = raw.decode()
        source = worktree / relative
        if not source.is_file():
            continue  # a submodule gitlink or a deleted file
        target = into / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, target)


def run_suite(tree: pathlib.Path, target_dir: pathlib.Path) -> tuple[int, set[str], str, list[str]]:
    environment = dict(os.environ, CARGO_TARGET_DIR=str(target_dir))
    proc = subprocess.run(
        ["cargo", "test", "-p", "qcore-c-gateway", "--lib", SUITE],
        cwd=tree,
        env=environment,
        capture_output=True,
        text=True,
    )
    failed = {
        line.split()[1].rsplit("::", 1)[-1]
        for line in proc.stdout.splitlines()
        if line.startswith("test ") and line.rstrip().endswith("FAILED")
    }
    # The first line of each panic message: which assertion the mutation
    # broke, so a control reported red is shown to have *settled* the site.
    lines = proc.stdout.splitlines()
    messages = [
        lines[index + 1].strip()[:160]
        for index, line in enumerate(lines)
        if "panicked at" in line and index + 1 < len(lines)
    ]
    summary = next(
        (line for line in proc.stdout.splitlines() if line.startswith("test result:")),
        proc.stderr.strip().splitlines()[-1] if proc.stderr.strip() else "(no summary)",
    )
    return proc.returncode, failed, summary, messages


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--worktree", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[4])
    parser.add_argument("--scratch", type=pathlib.Path, default=None)
    args = parser.parse_args()
    scratch = pathlib.Path(tempfile.mkdtemp(prefix="fq42-mutations-", dir=args.scratch))
    tree = scratch / "tree"
    target_dir = scratch / "target"
    copy_tree(args.worktree.resolve(), tree)
    print(f"temporary copy: {tree}")
    code, failed, summary, _ = run_suite(tree, target_dir)
    print(f"baseline: {summary}", flush=True)
    if code != 0:
        print(f"the copy is not green before mutating (failures: {sorted(failed)})", file=sys.stderr)
        return 2
    bad = 0
    for name, relative, old, new, expected in MUTATIONS:
        path = tree / relative
        original = path.read_text()
        occurrences = original.count(old)
        if occurrences != 1:
            print(f"STALE   {name}\n        anchor occurs {occurrences} times in {relative}")
            bad += 1
            continue
        path.write_text(original.replace(old, new, 1))
        code, failed, summary, messages = run_suite(tree, target_dir)
        path.write_text(original)
        ok = code != 0 and failed == expected
        bad += 0 if ok else 1
        print(f"{'CAUGHT' if ok else 'MISSED'}  {name}")
        print(f"        expected: {', '.join(sorted(expected))}")
        print(f"        failures: {', '.join(sorted(failed)) if failed else '(none: suite stayed green)'}")
        for message in messages:
            print(f"        panic: {message}")
        print(f"        {summary}", flush=True)
    code, failed, summary, _ = run_suite(tree, target_dir)
    print(f"\nrestored copy: {'green' if code == 0 else 'RED ' + str(sorted(failed))} ({summary})")
    print(f"mutations not caught exactly as expected: {bad} of {len(MUTATIONS)}")
    shutil.rmtree(tree, ignore_errors=True)
    return 1 if bad or code != 0 else 0


if __name__ == "__main__":
    sys.exit(main())
