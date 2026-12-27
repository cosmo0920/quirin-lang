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

"""Emit every tracked `.qr` program with two `quirin` binaries and compare.

Each program is emitted plainly, with a recorded 64-bit target, and with that
target and the `.qv` contracts beside it (each alone, then all). Exit status, C
and diagnostics must be equal; every difference is printed.

Usage: python3 emission_corpus.py BASE_QUIRIN CARD_QUIRIN SCRATCH_DIR
"""

import subprocess
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
TARGET = ("quirin-recorded-target v1\npointer_width = 64\n"
          "triple = x86_64-unknown-linux-gnu\ncompiler = the host C compiler\n")


def configurations(program, target):
    recorded = ["--recorded-target", str(target)]
    beside = sorted({*program.parent.glob("*.qv"), *program.parent.glob("contracts/*.qv")})
    flags = [["--contracts", str(path)] for path in beside]
    yield "plain", []
    yield "target", recorded
    for path, flag in zip(beside, flags):
        yield f"target+{path.name}", recorded + flag
    if len(flags) > 1:
        yield "target+all", recorded + [word for flag in flags for word in flag]


def emit(binary, options, program):
    run = subprocess.run([binary, "emit", *options, str(program.relative_to(ROOT))], cwd=ROOT,
                         capture_output=True, timeout=300)
    return run.returncode, run.stdout, run.stderr


def main():
    base, card, scratch = sys.argv[1:]
    target = Path(scratch).resolve() / "recorded-target.txt"
    target.write_text(TARGET)
    tracked = subprocess.run(["git", "ls-files", "*.qr"], cwd=ROOT, capture_output=True,
                             text=True, check=True).stdout.splitlines()
    programs = [ROOT / name for name in tracked]
    jobs = [(p, name, options) for p in programs for name, options in configurations(p, target)]

    def compare(job):
        program, name, options = job
        return program, name, emit(base, options, program), emit(card, options, program)

    counts, emitted, moved = Counter(), set(), []
    with ThreadPoolExecutor(6) as pool:
        for program, name, before, after in pool.map(compare, jobs):
            kind = "emitted" if before[0] == 0 else "refused"
            counts[kind, "equal" if before == after else "MOVED"] += 1
            if before[0] == 0:
                emitted.add(program)
            if before != after:
                moved.append(f"{program.relative_to(ROOT)} [{name}]: exit {before[0]} -> {after[0]}")
    print(f"{len(programs)} tracked programs, {len(jobs)} runs, {len(emitted)} programs emitted")
    for key, count in sorted(counts.items()):
        print(*key, count)
    print(*moved, sep="\n")
    return 1 if moved else 0


if __name__ == "__main__":
    sys.exit(main())
