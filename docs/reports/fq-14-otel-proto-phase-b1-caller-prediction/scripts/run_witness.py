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

"""Build and run the FQ-14 allocation-failure witness on the pinned ctraces.

Compiles harness/otel_failure_witness.c (which includes the pinned
lib/ctraces/src/ctr_encode_opentelemetry.c unmodified) and the pinned ctraces
sources under ASan/LSan, links the pinned production archives of cfl,
fluent-otel-proto, xxhash and mpack, wraps calloc/malloc/realloc/free, runs
every scenario in its own process and writes `witness.json`.

Usage (Linux, Clang with sanitizer runtimes; the pinned checkout is only read):
  python3 run_witness.py --pin <c-gateway-wave-pin dir> --work <private dir> \
      --out <report dir>/witness.json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
HARNESS = HERE.parent / "harness" / "otel_failure_witness.c"

SCENARIOS = [
    "spans_fail_first",
    "spans_fail_second",
    "spans_no_failure",
    "scope_fail_first",
    "scope_fail_second",
    "scope_no_failure",
]

CTRACES_SOURCES = [
    "ctraces.c",
    "ctr_attributes.c",
    "ctr_id.c",
    "ctr_link.c",
    "ctr_log.c",
    "ctr_random.c",
    "ctr_resource.c",
    "ctr_scope.c",
    "ctr_span.c",
    "ctr_utils.c",
    "ctr_version.c",
]

ARCHIVES = [
    "libfluent-otel-proto.a",
    "libcfl.a",
    "libxxhash.a",
    "libmpack-static.a",
]

WRAPPED = ["calloc", "malloc", "realloc", "free"]

SANITIZE = ["-fsanitize=address", "-fno-omit-frame-pointer", "-O0", "-g"]


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def compile_flags(pin: Path) -> list[str]:
    """The pinned compile-database flags of the encoder, minus output/input."""
    database = json.loads(
        (pin / "fluent-bit-clang-source/build/compile_commands.json").read_text()
    )
    for entry in database:
        if entry["file"].endswith("lib/ctraces/src/ctr_encode_opentelemetry.c"):
            words = entry["command"].split()
            break
    else:
        raise SystemExit("encoder not in the pinned compile database")
    flags = []
    skip = False
    for word in words[1:]:
        if skip:
            skip = False
            continue
        if word in ("-o", "-c"):
            skip = True
            continue
        if word.startswith("-D__FILENAME__") or word.startswith("-Wa,"):
            continue
        if word.startswith(("-D", "-I", "-std=")):
            flags.append(word)
    return flags


def run(cmd: list[str], **kwargs) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, check=False, text=True, capture_output=True, **kwargs)


LEAK_HEAD = re.compile(r"^(Direct|Indirect) leak of (\d+) byte\(s\) in (\d+) object\(s\)")
FRAME = re.compile(r"^\s+#(\d+) 0x[0-9a-f]+ in (\S+) (\S+)")


def parse_lsan(stderr: str, source_name: str) -> list[dict]:
    """Each LSan leak record of the recoverable check: kind, bytes, and the
    encoder frames of its stack. The exit-time check is off
    (); parsing still stops at the first SUMMARY line."""
    leaks = []
    current = None
    for line in stderr.splitlines():
        if line.startswith("SUMMARY: "):
            break
        head = LEAK_HEAD.match(line)
        if head:
            current = {
                "kind": head.group(1).lower(),
                "bytes": int(head.group(2)),
                "objects": int(head.group(3)),
                "encoder_frames": [],
            }
            leaks.append(current)
            continue
        frame = FRAME.match(line)
        if frame and current is not None:
            function, location = frame.group(2), frame.group(3)
            if source_name in location:
                line_no = location.rsplit(source_name, 1)[1].split(":")
                current["encoder_frames"].append(
                    {"function": function, "line": int(line_no[1]) if len(line_no) > 1 else None}
                )
        elif not line.strip():
            current = None
    return leaks


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pin", required=True, type=Path)
    parser.add_argument("--work", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--cc", default=os.environ.get("QCORE_CLANG", "clang"))
    args = parser.parse_args()

    source = args.pin / "fluent-bit-clang-source"
    encoder = source / "lib/ctraces/src/ctr_encode_opentelemetry.c"
    archives = args.pin / "fluent-bit-clang-production/library"
    args.work.mkdir(parents=True, exist_ok=False)

    flags = compile_flags(args.pin) + [f"-I{source / 'lib/ctraces/src'}"]
    objects = []
    for name in CTRACES_SOURCES:
        obj = args.work / (name + ".o")
        result = run([args.cc, *flags, *SANITIZE, "-c", str(source / "lib/ctraces/src" / name), "-o", str(obj)])
        if result.returncode != 0:
            sys.stderr.write(result.stderr)
            return 1
        objects.append(str(obj))
    driver_obj = args.work / "otel_failure_witness.o"
    result = run([args.cc, *flags, *SANITIZE, "-c", str(HARNESS), "-o", str(driver_obj)])
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        return 1
    binary = args.work / "otel-failure-witness"
    link = [
        args.cc, *SANITIZE, "-o", str(binary), str(driver_obj), *objects,
        *[str(archives / a) for a in ARCHIVES],
        *[f"-Wl,--wrap={symbol}" for symbol in WRAPPED],
        "-lm", "-lpthread",
    ]
    result = run(link)
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        return 1

    cc_version = run([args.cc, "--version"]).stdout.splitlines()[0]
    env = dict(os.environ)
    env["ASAN_OPTIONS"] = "detect_leaks=1:leak_check_at_exit=0:abort_on_error=0"
    env["LSAN_OPTIONS"] = "report_objects=0:use_unaligned=0"
    runs = []
    for scenario in SCENARIOS:
        result = run([str(binary), scenario], env=env)
        (args.work / f"{scenario}.stdout").write_text(result.stdout)
        (args.work / f"{scenario}.stderr").write_text(result.stderr)
        witness = None
        lsan = None
        for line in result.stdout.splitlines():
            if line.startswith("WITNESS "):
                witness = json.loads(line[len("WITNESS "):])
            elif line.startswith("LSAN "):
                lsan = json.loads(line[len("LSAN "):])
        if witness is None or lsan is None:
            sys.stderr.write(f"{scenario}: no witness record (exit {result.returncode})\n")
            return 1
        witness["exit"] = result.returncode
        witness["lsan_leaks_reported"] = lsan["leaks_reported"]
        witness["lsan_leaks"] = parse_lsan(result.stderr, "ctr_encode_opentelemetry.c")
        runs.append(witness)

    record = {
        "schema": "quirin-fq14-alloc-failure-witness/1",
        "pinned_checkout": "66910c10a4d7eafa810b84229cf2dcf7b0f26f97",
        "encoder_source": "lib/ctraces/src/ctr_encode_opentelemetry.c",
        "encoder_sha256": sha256(encoder),
        "harness_sha256": sha256(HARNESS),
        "archives": {a: sha256(archives / a) for a in ARCHIVES},
        "compiler": cc_version,
        "sanitize": SANITIZE,
        "wrapped": WRAPPED,
        "runs": runs,
    }
    args.out.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
