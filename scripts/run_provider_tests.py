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

"""Run the providers workspace's test targets serially, optionally sharded across CI runners.

The provider workspace's conformance binaries launch process providers under
declared wall-clock timeouts, so targets run strictly one at a time within each
shard (never concurrently on the same host). Sharding partitions the full
``cargo metadata`` target list deterministically so the union across shards
``1..=N`` is an exact disjoint cover of every workspace test target (fail-closed:
a newly added crate or integration test is automatically assigned to a shard).
"""

from __future__ import annotations

import argparse
import dataclasses
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from typing import Optional, Sequence

REPO_ROOT = Path(__file__).resolve().parents[1]
MANIFEST = REPO_ROOT / "providers" / "Cargo.toml"


@dataclasses.dataclass(frozen=True)
class ProviderTarget:
    uid: str
    args: tuple[str, ...]
    heavy: bool = False


def parse_shard(text: str) -> tuple[int, int]:
    parts = text.split("/")
    if len(parts) != 2:
        raise argparse.ArgumentTypeError("expected I/N (e.g. 1/3)")
    try:
        index = int(parts[0])
        total = int(parts[1])
    except ValueError as error:
        raise argparse.ArgumentTypeError("expected integer I/N (e.g. 1/3)") from error
    if total < 1 or index < 1 or index > total:
        raise argparse.ArgumentTypeError(f"shard {index}/{total} out of range (need 1 <= I <= N)")
    return (index, total)


def discover_targets(meta: dict) -> list[ProviderTarget]:
    """Enumerate every test target in ``providers/Cargo.toml`` deterministically."""
    member_ids = set(meta.get("workspace_members", []))
    packages = sorted(
        (pkg for pkg in meta["packages"] if not member_ids or pkg["id"] in member_ids),
        key=lambda pkg: pkg["name"],
    )
    targets: list[ProviderTarget] = []
    has_doctest = False
    for pkg in packages:
        name = pkg["name"]
        for target in sorted(pkg.get("targets", []), key=lambda t: (tuple(t["kind"]), t["name"])):
            kinds = set(target.get("kind", []))
            if "lib" in kinds or "rlib" in kinds or "proc-macro" in kinds:
                if target.get("test", True):
                    targets.append(
                        ProviderTarget(
                            uid=f"{name}::lib::{target['name']}",
                            args=("-p", name, "--lib"),
                            heavy=False,
                        )
                    )
                if target.get("doctest", True):
                    has_doctest = True
            elif "bin" in kinds and target.get("test", True):
                targets.append(
                    ProviderTarget(
                        uid=f"{name}::bin::{target['name']}",
                        args=("-p", name, "--bin", target["name"]),
                        heavy=False,
                    )
                )
            elif "test" in kinds:
                targets.append(
                    ProviderTarget(
                        uid=f"{name}::test::{target['name']}",
                        args=("-p", name, "--test", target["name"]),
                        heavy=(name == "conformance"),
                    )
                )
    if has_doctest:
        targets.append(ProviderTarget(uid="doc-tests", args=("--workspace", "--doc"), heavy=False))
    return targets


def shard_targets(targets: Sequence[ProviderTarget], index: int, total: int) -> list[ProviderTarget]:
    """Deterministically partition targets into ``total`` shards, spreading heavy
    conformance integration tests evenly across every shard."""
    if total < 1 or index < 1 or index > total:
        raise ValueError(f"invalid shard {index}/{total}")

    def split_round_robin(subset: Sequence[ProviderTarget]) -> list[ProviderTarget]:
        ordered = sorted(subset, key=lambda t: t.uid)
        return [t for pos, t in enumerate(ordered) if pos % total == (index - 1)]

    heavy = [t for t in targets if t.heavy]
    light = [t for t in targets if not t.heavy]
    return split_round_robin(heavy) + split_round_robin(light)


def load_metadata(cargo: str, manifest: Path) -> dict:
    output = subprocess.run(
        [
            cargo,
            "metadata",
            "--manifest-path",
            str(manifest),
            "--no-deps",
            "--format-version",
            "1",
            "--locked",
            "--offline",
        ],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(output)


def parse_args(argv: Sequence[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run providers workspace test targets serially with optional CI sharding.",
    )
    parser.add_argument(
        "--shard",
        type=parse_shard,
        metavar="I/N",
        help="run only 1-based shard I of N (deterministic disjoint cover of all targets)",
    )
    parser.add_argument(
        "--manifest-path",
        type=Path,
        default=MANIFEST,
        help="path to providers/Cargo.toml",
    )
    return parser.parse_args(argv)


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parse_args(list(sys.argv[1:] if argv is None else argv))
    cargo = os.environ.get("CARGO", "cargo")
    meta = load_metadata(cargo, args.manifest_path)
    all_targets = discover_targets(meta)
    if args.shard is not None:
        index, total = args.shard
        selected = shard_targets(all_targets, index, total)
        print(
            f"providers shard {index}/{total}: running {len(selected)} of {len(all_targets)} targets",
            flush=True,
        )
    else:
        selected = all_targets
        print(f"providers: running all {len(selected)} targets serially", flush=True)

    failed: list[tuple[str, int]] = []
    started_all = time.monotonic()
    for target in selected:
        cmd = [
            cargo,
            "test",
            "--manifest-path",
            str(args.manifest_path),
            "--locked",
            "--offline",
            "--no-fail-fast",
            *target.args,
        ]
        t0 = time.monotonic()
        print(f"=== {target.uid} ===", flush=True)
        code = subprocess.run(cmd).returncode
        elapsed = time.monotonic() - t0
        status = "ok" if code == 0 else f"FAILED (exit {code})"
        print(f"{status:16s} {elapsed:6.2f}s {target.uid}", flush=True)
        if code != 0:
            failed.append((target.uid, code))

    total_elapsed = time.monotonic() - started_all
    print(
        f"providers summary: {len(selected) - len(failed)}/{len(selected)} ok "
        f"in {total_elapsed:.1f}s",
        flush=True,
    )
    if failed:
        for uid, code in failed:
            print(f"FAILED provider target {uid} (exit {code})", file=sys.stderr, flush=True)
        return 101
    return 0


if __name__ == "__main__":
    sys.exit(main())
