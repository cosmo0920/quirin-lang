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
import hashlib
import json
import os
import shutil
import tempfile
from pathlib import Path
import subprocess
import tarfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]
SDK = "quirin-provider-plugin"
PROVIDER = "quirin-provider-flb-simd"
SOURCES = ("crates/qcore-schemas", "providers/quirin-plugin-runtime",
           f"providers/{SDK}", f"providers/{PROVIDER}")


def rehearse(out, audit, *, admission=False):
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
    example = "quirin-provider-starter"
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

    if admission:
        rehearse_admission(out, audit, plugin, binary)


def rehearse_admission(out, audit, plugin, binary):
    """Run a real signed checker built from the extracted SDK on Linux x86-64."""
    def output(*args):
        return subprocess.check_output(args, cwd=out)

    fixture = out / SDK / "tests/fixtures"
    body = fixture / "body-replay"
    release = out / "quirin-provider-acme"
    shutil.copytree(fixture / "example-user-crate" / release.name, release)
    (release / "Cargo.toml.tmpl").rename(release / "Cargo.toml")
    shutil.copyfile(body / "pool.qv", release / "contracts/acme/pool.qv")
    (release / "checkers").mkdir(exist_ok=True)
    output(plugin, "package", "--executable", binary / "quirin-plugin-example-checker",
           "--output", release / "checkers/pool-check")
    output(audit, "plugin", "sync", "--crate-dir", release.name)
    settings = f"{release.name}/quirin-provider-settings.json"
    payload = output(audit, "plugin", "signing-payload", "--settings", settings)
    # Only the rehearsal plays both roles. The signing key is ephemeral and
    # gone before the executable is launched. Require the Ed25519 SPKI prefix.
    with tempfile.TemporaryDirectory() as signing_dir:
        key = Path(signing_dir) / "key.pem"
        message = key.with_name("release")
        message.write_bytes(payload)
        output("openssl", "genpkey", "-algorithm", "Ed25519", "-out", key)
        der = output("openssl", "pkey", "-in", key, "-pubout", "-outform", "DER")
        if len(der) != 44 or der[:12].hex() != "302a300506032b6570032100":
            raise ValueError("unexpected Ed25519 public key encoding")
        public = der[12:].hex()
        signature = output("openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", message)
    approved = json.loads(output(audit, "plugin", "admission", "--settings", settings,
                                 "--reason", "offline release rehearsal",
                                 "--publisher-key", public, "--signature", signature.hex()))
    source = out / "implementation.c"
    shutil.copyfile(body / source.name, source)
    (out / "caller").mkdir()
    shutil.copyfile(body / "pool_user.c", out / "caller/pool_user.c")
    catalog = {
        "schema_version": 1, "extends": str(ROOT / "providers/contract-load-path.json"),
        "publisher_keys": [{"crate": release.name, "ed25519": public}],
        "includes": [approved],
        "replay_sources": [{"crate": release.name, "module": "acme/pool.qv",
                            "source": source.name, "linkage": "the fixture pool implementation",
                            "sha256": hashlib.sha256(source.read_bytes()).hexdigest()}],
    }
    (out / "signed.json").write_text(json.dumps(catalog))
    output(audit, "contracts", "--source-root", "caller", "--load-path", "signed.json",
           "--provider", release.name, "--report", "replayed.json")
    bindings = json.loads((out / "replayed.contracts.json").read_bytes())["plugin_checks"]["bindings"]
    row, = bindings
    if (row["verdict"] != "Safe" or row["execution_profile"] != "linux-admitted-v1"
            or row["isolation"]["outcome"] != "completed"
            or row["replay"]["witness"]["witness_kind"] != "user_contract_body"):
        raise ValueError(f"isolated body replay failed: {row}")
    print("Verified signed, isolated SDK checker and independent C body replay", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--audit-bin", required=True, type=Path)
    parser.add_argument("--admission", action="store_true",
                        help="also sign and execute the SDK checker (Linux x86-64, OpenSSL 3)")
    args = parser.parse_args()
    rehearse(args.out.resolve(), args.audit_bin.resolve(strict=True), admission=args.admission)
