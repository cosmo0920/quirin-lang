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
"""Card FQ-46 (CALL-FRAMES-NO-SOURCE-FIXTURE): show that the C-source
fixtures of `crates/qcore-c-gateway/tests/call_frames_c_source.rs` are tied to
the call frame's allow-list construction and to the arm it feeds.

The committed tree is never edited. The harness copies the worktree's tracked
and untracked-but-not-ignored files into a temporary directory, mutates the
copy, and builds it with its own target directory (card FQ-42's harness
design). Every anchor is checked to occur exactly once in its file before it
is replaced, so a mutation cannot land on an unrelated rule. A mutation passes
only when the failing set of the suite is exactly the expected set, including
the empty set for the two mutations recorded as unobservable on their own.
The baseline copy must be green first and the restored copy green last.

Run it with Clang on PATH or QCORE_CLANG set (private/toolchain/env.sh).

Usage: python3 docs/reports/fq-46-call-frames-no-source-fixture/scripts/mutations.py \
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

SUITE = "call_frames_c_source"
LEGACY_C = "crates/qcore-c-gateway/src/legacy_c.rs"
JOINED = "crates/qcore-c-gateway/src/legacy_joined_provenance.rs"

TWIN = "an_address_taken_twin_is_poisoned_by_the_call"
PLAIN = "a_plain_local_survives_a_contracted_call"

# The ContractCall arm's frame test in `Facts::step` (the poisoned arm).
CALL_ARM_RETAIN = (
    JOINED,
    "                    self.forget(name);\n"
    "                }\n"
    "                for names in self.bindings.values_mut() {\n"
    "                    names.retain(|name| preserved.contains(name));\n"
    "                }\n"
    "                self.present.extend(produced_sites);\n",
    "                    self.forget(name);\n"
    "                }\n"
    "                self.present.extend(produced_sites);\n",
)
# The same arm restored to the pre-JOINED-PROVENANCE-CALL-FRAMES blanket forget.
CALL_ARM_CLEAR = (
    JOINED,
    CALL_ARM_RETAIN[1],
    "                    self.forget(name);\n"
    "                }\n"
    "                self.bindings.clear();\n"
    "                self.present.extend(produced_sites);\n",
)
# `outgoing`'s re-application of the same membership after every node.
OUTGOING_FILTER = (
    JOINED,
    "    for names in out.bindings.values_mut() {\n"
    "        names.retain(|name| cfg.conditional_names.contains(name));\n"
    "    }\n",
    "",
)

MUTATIONS = [
    (
        "frame build widened: the intersection with frame_protected_locals is dropped",
        [
            (
                LEGACY_C,
                "        cfg.conditional_names = unique\n"
                "            .intersection(&parser.frame_protected)\n",
                "        cfg.conditional_names = unique\n            .iter()\n",
            )
        ],
        {TWIN},
    ),
    (
        "frame reader widened: an address-taken name stays in frame_protected_locals",
        [
            (
                LEGACY_C,
                "        if let Some(name) = body.get(cursor) {\n"
                "            protected.remove(*name);\n"
                "        }",
                "        let _ = body.get(cursor);",
            )
        ],
        {TWIN},
    ),
    (
        "call arm restored to the pre-card blanket forget (bindings.clear())",
        [CALL_ARM_CLEAR],
        {PLAIN},
    ),
    (
        "call arm's frame retain deleted alone (unobservable: outgoing re-applies it)",
        [CALL_ARM_RETAIN],
        set(),
    ),
    (
        "outgoing's membership filter deleted alone (the call arm alone poisons the twin)",
        [OUTGOING_FILTER],
        set(),
    ),
    (
        "call arm's frame retain and outgoing's membership filter both deleted",
        [CALL_ARM_RETAIN, OUTGOING_FILTER],
        {TWIN},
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
        target.write_bytes(source.read_bytes())


def run_suite(tree: pathlib.Path, target_dir: pathlib.Path) -> tuple[int, set[str], str, list[str]]:
    environment = dict(os.environ, CARGO_TARGET_DIR=str(target_dir))
    proc = subprocess.run(
        ["cargo", "test", "-p", "qcore-c-gateway", "--test", SUITE],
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
    lines = proc.stdout.splitlines()
    messages = [
        lines[index + 1].strip()[:200]
        for index, line in enumerate(lines)
        if "panicked at" in line and index + 1 < len(lines)
    ]
    summary = next(
        (line for line in lines if line.startswith("test result:")),
        proc.stderr.strip().splitlines()[-1] if proc.stderr.strip() else "(no summary)",
    )
    return proc.returncode, failed, summary, messages


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--worktree", type=pathlib.Path, default=pathlib.Path(__file__).resolve().parents[4])
    parser.add_argument("--scratch", type=pathlib.Path, default=None)
    args = parser.parse_args()
    if args.scratch is not None:
        args.scratch.mkdir(parents=True, exist_ok=True)
    scratch = pathlib.Path(tempfile.mkdtemp(prefix="fq46-mutations-", dir=args.scratch))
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
    for name, edits, expected in MUTATIONS:
        originals: dict[str, str] = {}
        stale = False
        for relative, old, new in edits:
            path = tree / relative
            originals.setdefault(relative, path.read_text())
            current = path.read_text()
            if current.count(old) != 1:
                print(f"STALE   {name}\n        anchor occurs {current.count(old)} times in {relative}")
                stale = True
                break
            path.write_text(current.replace(old, new, 1))
        if not stale:
            code, failed, summary, messages = run_suite(tree, target_dir)
        for relative, text in originals.items():
            path = tree / relative
            path.write_text(text)
            assert path.read_text() == text, f"round trip of {relative}"
        if stale:
            bad += 1
            continue
        ok = failed == expected and (code != 0) == bool(expected)
        bad += 0 if ok else 1
        print(f"{'CAUGHT' if ok else 'MISSED'}  {name}")
        print(f"        expected: {', '.join(sorted(expected)) if expected else '(none: suite stays green)'}")
        print(f"        failures: {', '.join(sorted(failed)) if failed else '(none: suite stayed green)'}")
        for message in messages:
            print(f"        panic: {message}")
        print(f"        {summary}", flush=True)
    code, failed, summary, _ = run_suite(tree, target_dir)
    print(f"\nrestored copy: {'green' if code == 0 else 'RED ' + str(sorted(failed))} ({summary})")
    print(f"mutations not behaving exactly as expected: {bad} of {len(MUTATIONS)}")
    shutil.rmtree(scratch, ignore_errors=True)
    return 1 if bad or code != 0 else 0


if __name__ == "__main__":
    sys.exit(main())
