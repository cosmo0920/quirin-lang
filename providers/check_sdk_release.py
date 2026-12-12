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

"""Exercise an offline source release and a separately installed checker.

Run under the rust-suite gate slot. The output must be a fresh directory.
Uses the host binary supplied by the caller and never contacts a registry.
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]
SDK = "quirin-provider-plugin"
PROVIDER = "quirin-provider-flb-simd"
SOURCES = ("crates/qcore-schemas", "providers/quirin-plugin-runtime",
           f"providers/{SDK}", f"providers/{PROVIDER}")


def rehearse(out, audit):
    out.mkdir(parents=True)
    env = dict(os.environ, CARGO_TARGET_DIR=str(out / "target"), CARGO_NET_OFFLINE="true")

    def run(*args, cwd=out):
        print("+", *args, flush=True)
        subprocess.run(args, cwd=cwd, env=env, check=True)

    members = []
    patches = []
    for source in SOURCES:
        manifest = ROOT / source / "Cargo.toml"
        name = manifest.parent.name
        run("cargo", "package", "--manifest-path", manifest, "--allow-dirty", "--locked",
            "--offline", "--no-verify", "--exclude-lockfile", cwd=ROOT)
        archive, = (out / "target/package").glob(f"{name}-[0-9]*.crate")
        with tarfile.open(archive) as crate:
            crate.extractall(out, filter="data")
        # The SDK requires sibling directories named after their packages.
        (out / archive.stem).rename(out / name)
        package = tomllib.loads((out / name / "Cargo.toml").read_text())
        if (package["package"]["name"] != name or package["package"].get("publish") is False
                or (out / name / "checkers").exists()):
            raise ValueError(f"{name}: unexpected source package contents")
        for dep, entry in package.get("dependencies", {}).items():
            if "path" in entry or "version" not in entry:
                raise ValueError(f"{name}: unversioned or local dependency {dep}")
        members.append(name)
        if name != PROVIDER:
            patches.append(f'{name} = {{ path = "{name}" }}')
    # Model the unpublished dependency chain using only extracted archives.
    (out / "Cargo.toml").write_text(
        f'[workspace]\nresolver = "2"\nmembers = {json.dumps(members)}\n'
        '[profile.dev]\ndebug = 0\n[patch.crates-io]\n' + "\n".join(patches) + "\n")
    run("cargo", "build", "--offline", "--bins", "-p", SDK, "-p", PROVIDER)
    run("cargo", "test", "--locked", "--offline", "-p", SDK)
    suffix = ".exe" if os.name == "nt" else ""
    binary = out / "target/debug"
    plugin = binary / f"quirin-plugin{suffix}"
    example = "quirin-provider-acme"
    run(plugin, "new", example, "--name", example)
    run(plugin, "check", example)
    run(plugin, "check", PROVIDER)
    checker = out / PROVIDER / "checkers/flb-simd-check"
    checker.parent.mkdir()
    run(plugin, "package", "--executable", binary / f"quirin-flb-simd-check{suffix}",
        "--output", checker)
    run(plugin, "verify", checker)
    extended = out / "user.json"
    run(plugin, "load-path", "--extends", ROOT / "providers/contract-load-path.json",
        "--output", extended, out / PROVIDER)
    run(audit, "plugin", "views", "--load-path", extended, "--write")
    run(audit, "plugin", "views", "--load-path", extended)
    run(audit, "pin", "--verify-contracts", "--load-path", extended)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--audit-bin", required=True, type=Path)
    args = parser.parse_args()
    rehearse(args.out.resolve(), args.audit_bin.resolve(strict=True))
