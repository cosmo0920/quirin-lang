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

"""Card W45-REVISION-LOCK-NOT-PACKAGED: package and verify provider contract locks.

`providers/package.py build` packages each provider crate's `contracts.lock`
(and `contract-inventory.lock` when present beside `Cargo.toml`), pins its
SHA-256 in the package inventory (`contracts.json` and `packages.json`), and
`providers/package.py verify` checks both the lock file's SHA-256 pin and its
agreement with the packaged contract texts (fail-closed on missing lock,
tampered lock bytes, or contract/lock drift).
"""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

REPO_ROOT = Path(__file__).resolve().parents[2]
PACKAGE_PATH = REPO_ROOT / "providers" / "package.py"
SPEC = importlib.util.spec_from_file_location("provider_package_revision_lock", PACKAGE_PATH)
package_module = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(package_module)

# A minimal resource-v1 contract module and its exact normalized declaration
# digest (`qcore_contract::contract_revision::declared_texts`).
CONTRACT_MODULE = "example/memory.qv"
CONTRACT_TEXT = (
    "module contract;\n"
    "extern fn example_free(ptr: ptr<mut, u8>) -> unit\n"
    "contract {\n"
    "    requires resource_contract_v1;\n"
    "    ensures normal resource_released(ptr, nullable);\n"
    "    ensures normal resource_return_none();\n"
    "};\n"
)
# Tokenized declaration string joined by single spaces, matching
# `qcore_contract::contract_revision::module_declaration_digests`.
NORMALIZED_DECL = (
    "extern fn example_free ( ptr : ptr < mut , u8 > ) -> unit "
    "contract { requires resource_contract_v1 ; "
    "ensures normal resource_released ( ptr , nullable ) ; "
    "ensures normal resource_return_none ( ) ; } ;"
)
DECL_SHA256 = hashlib.sha256(NORMALIZED_DECL.encode("utf-8")).hexdigest()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def make_revision_lock(module: str = CONTRACT_MODULE, decl_sha: str = DECL_SHA256) -> bytes:
    doc = {
        "lock_version": 4,
        "generated_by": "quirin-audit pin",
        "owner": "qcore-provider-example",
        "normalisation": "c-tokens-v1",
        "pinned": [
            {
                "function": "example_free",
                "module": module,
                "contract_sha256": decl_sha,
                "pinned_at": "2026-12-31T00:00:00Z",
                "identities": [],
            }
        ],
        "flexible": [],
        "tip": [],
    }
    return (json.dumps(doc, indent=2) + "\n").encode("utf-8")


def make_inventory_lock(
    module: str = CONTRACT_MODULE, contract_bytes: bytes = CONTRACT_TEXT.encode("utf-8")
) -> bytes:
    doc = {
        "schema_version": 2,
        "crate": "qcore-provider-example",
        "contracts": "qcore-provider-example/contracts",
        "regenerate": "python3 providers/contracts.py sync",
        "files": {
            module: {
                "sha256": sha256_bytes(contract_bytes),
                "declaration_count": 1,
                "clause_count": 3,
                "declarations": [
                    {
                        "name": "example_free",
                        "clauses": 3,
                        "resource_table": "functions",
                        "resource_mode": {"parameters": ["released_nullable"], "result": "none"},
                    }
                ],
                "inherits": [],
                "premises": {},
                "premise_bindings": [],
                "other_declarations": [],
            }
        },
        "resource_view": [module],
        "bounds_view": [],
        "outer_view": [],
    }
    return (json.dumps(doc, indent=2, sort_keys=True) + "\n").encode("utf-8")


class PackageRevisionLockVerification(unittest.TestCase):
    def make_package(
        self,
        root: Path,
        *,
        contract_text: str = CONTRACT_TEXT,
        revision_lock: bytes | None = None,
        inventory_lock: bytes | None = None,
        pin_locks: bool = True,
    ):
        package = root / "qcore.example"
        contract_bytes = contract_text.encode("utf-8")
        asset = package / "contracts" / CONTRACT_MODULE
        asset.parent.mkdir(parents=True, exist_ok=True)
        asset.write_bytes(contract_bytes)

        locks_pins = {}
        if revision_lock is not None:
            (package / "contracts.lock").write_bytes(revision_lock)
            if pin_locks:
                locks_pins["contracts.lock"] = sha256_bytes(revision_lock)
        if inventory_lock is not None:
            (package / "contract-inventory.lock").write_bytes(inventory_lock)
            if pin_locks:
                locks_pins["contract-inventory.lock"] = sha256_bytes(inventory_lock)

        inventory = {
            "schema_version": 1,
            "plugin_id": "qcore.example",
            "contracts": {f"contracts/{CONTRACT_MODULE}": sha256_bytes(contract_bytes)},
        }
        if locks_pins:
            inventory["locks"] = dict(sorted(locks_pins.items()))

        payload = (json.dumps(inventory, indent=2) + "\n").encode("utf-8")
        (package / "contracts.json").write_bytes(payload)
        executable = (
            b"prefix"
            + package_module.CONTRACTS_BEGIN
            + payload
            + package_module.CONTRACTS_END
            + b"suffix"
        )
        return package, executable

    def test_untampered_package_with_locks_verifies(self):
        with tempfile.TemporaryDirectory() as temporary:
            package, executable = self.make_package(
                Path(temporary),
                revision_lock=make_revision_lock(),
                inventory_lock=make_inventory_lock(),
            )
            result = package_module.verify_contracts(package, executable, "qcore.example")
            self.assertEqual(result["contracts"], 1)
            self.assertEqual(result["locks"], 2)

    def test_untampered_package_with_revision_lock_only_verifies(self):
        with tempfile.TemporaryDirectory() as temporary:
            package, executable = self.make_package(
                Path(temporary),
                revision_lock=make_revision_lock(),
                inventory_lock=None,
            )
            result = package_module.verify_contracts(package, executable, "qcore.example")
            self.assertEqual(result["contracts"], 1)
            self.assertEqual(result["locks"], 1)

    def test_missing_lock_file_fails_closed(self):
        for lock_name in ("contracts.lock", "contract-inventory.lock"):
            with self.subTest(lock_name=lock_name), tempfile.TemporaryDirectory() as temporary:
                package, executable = self.make_package(
                    Path(temporary),
                    revision_lock=make_revision_lock(),
                    inventory_lock=make_inventory_lock(),
                )
                (package / lock_name).unlink()
                with self.assertRaisesRegex(ValueError, "contract lock set mismatch"):
                    package_module.verify_contracts(package, executable, "qcore.example")

    def test_stray_unpinned_lock_file_fails_closed(self):
        with tempfile.TemporaryDirectory() as temporary:
            package, executable = self.make_package(
                Path(temporary),
                revision_lock=make_revision_lock(),
                pin_locks=False,
            )
            with self.assertRaisesRegex(ValueError, "no pinned identities"):
                package_module.verify_contracts(package, executable, "qcore.example")

    def test_symlinked_lock_file_fails_closed(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            package, executable = self.make_package(
                root, revision_lock=make_revision_lock()
            )
            outside = root / "outside.lock"
            outside.write_bytes((package / "contracts.lock").read_bytes())
            (package / "contracts.lock").unlink()
            try:
                os.symlink(outside, package / "contracts.lock")
            except OSError as error:
                self.skipTest(f"symbolic links unavailable: {error}")
            with self.assertRaisesRegex(ValueError, "symbolic-link"):
                package_module.verify_contracts(package, executable, "qcore.example")

    def test_tampered_lock_bytes_fail_closed_with_digest_mismatch(self):
        for lock_name in ("contracts.lock", "contract-inventory.lock"):
            with self.subTest(lock_name=lock_name), tempfile.TemporaryDirectory() as temporary:
                package, executable = self.make_package(
                    Path(temporary),
                    revision_lock=make_revision_lock(),
                    inventory_lock=make_inventory_lock(),
                )
                lock_path = package / lock_name
                lock_path.write_bytes(lock_path.read_bytes() + b"\n")
                with self.assertRaisesRegex(ValueError, f"contract lock digest mismatch: {lock_name}"):
                    package_module.verify_contracts(package, executable, "qcore.example")

    def test_tampered_contract_vs_revision_lock_fails_closed(self):
        with tempfile.TemporaryDirectory() as temporary:
            # Even if contracts.json is re-hashed to match the modified contract
            # text, contracts.lock still pins the original declaration digest.
            tampered_contract = CONTRACT_TEXT.replace("nullable", "nonnull")
            package, executable = self.make_package(
                Path(temporary),
                contract_text=tampered_contract,
                revision_lock=make_revision_lock(decl_sha=DECL_SHA256),
            )
            with self.assertRaisesRegex(ValueError, "contracts.lock disagrees with packaged contracts"):
                package_module.verify_contracts(package, executable, "qcore.example")

    def test_tampered_contract_vs_inventory_lock_fails_closed(self):
        with tempfile.TemporaryDirectory() as temporary:
            tampered_contract = CONTRACT_TEXT.replace("nullable", "nonnull")
            package, executable = self.make_package(
                Path(temporary),
                contract_text=tampered_contract,
                inventory_lock=make_inventory_lock(
                    contract_bytes=CONTRACT_TEXT.encode("utf-8")
                ),
            )
            with self.assertRaisesRegex(
                ValueError, "contract-inventory.lock disagrees with packaged contract"
            ):
                package_module.verify_contracts(package, executable, "qcore.example")

    def test_revision_lock_referencing_missing_module_fails_closed(self):
        with tempfile.TemporaryDirectory() as temporary:
            package, executable = self.make_package(
                Path(temporary),
                revision_lock=make_revision_lock(module="example/missing.qv"),
            )
            with self.assertRaisesRegex(ValueError, "references missing module"):
                package_module.verify_contracts(package, executable, "qcore.example")

    @unittest.skipIf(os.name == "nt", "POSIX shebang executable fixture for build()")
    def test_build_packages_locks_records_sha256_and_verifies(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fake_root = root / "providers"
            crate_dir = fake_root / "qcore-provider-example"
            contracts_dir = crate_dir / "contracts" / "example"
            contracts_dir.mkdir(parents=True)
            contract_bytes = CONTRACT_TEXT.encode("utf-8")
            (contracts_dir / "memory.qv").write_bytes(contract_bytes)

            rev_lock_bytes = make_revision_lock()
            inv_lock_bytes = make_inventory_lock()
            (crate_dir / "contracts.lock").write_bytes(rev_lock_bytes)
            (crate_dir / "contract-inventory.lock").write_bytes(inv_lock_bytes)

            contracts_inventory = {
                "schema_version": 1,
                "plugin_id": "qcore.example",
                "contracts": {f"contracts/{CONTRACT_MODULE}": sha256_bytes(contract_bytes)},
                "locks": {
                    "contract-inventory.lock": sha256_bytes(inv_lock_bytes),
                    "contracts.lock": sha256_bytes(rev_lock_bytes),
                },
            }
            contracts_json_bytes = (json.dumps(contracts_inventory, indent=2) + "\n").encode("utf-8")
            (crate_dir / "contracts.json").write_bytes(contracts_json_bytes)

            template_obj = {
                "plugin_id": "qcore.example",
                "entrypoint": {"kind": "executable", "path": "provider"},
                "package_digest": "",
            }
            template_path = crate_dir / "provider-template.json"
            template_json_bytes = (json.dumps(template_obj, indent=2) + "\n").encode("utf-8")
            template_path.write_bytes(template_json_bytes)
            (fake_root / "Cargo.lock").write_bytes(b"# fake lock\n")

            target = root / "target"
            stage_root = target / package_module.STAGE_DIRECTORY
            stage_root.mkdir(parents=True)
            (stage_root / "Cargo.lock").write_bytes(b"# fake lock\n")
            release_dir = target / "release"
            release_dir.mkdir(parents=True)

            built_exec = release_dir / "qcore-provider-example"
            script_bytes = (
                b"#!/bin/sh\n"
                b'if [ "$1" = "--verify-package" ]; then\n'
                b"  cat verifier-plugin.json\n"
                b"  exit 0\n"
                b"fi\n"
                b'if [ "$1" = "--contract-manifest" ]; then\n'
                b"  cat contracts.json\n"
                b"  exit 0\n"
                b"fi\n"
                b"exit 1\n"
                b"# "
                + package_module.TEMPLATE_BEGIN
                + template_json_bytes
                + package_module.TEMPLATE_END
                + b"\n# "
                + package_module.CONTRACTS_BEGIN
                + contracts_json_bytes
                + package_module.CONTRACTS_END
                + b"\n"
            )
            built_exec.write_bytes(script_bytes)

            output = root / "out"
            real_subprocess_run = subprocess.run

            def fake_subprocess_run(command, *args, **kwargs):
                if command and command[0] == "cargo" and "build" in command and "--release" in command:
                    return subprocess.CompletedProcess(command, 0, "", "")
                if len(command) >= 2 and str(command[1]).endswith("contracts.py"):
                    return subprocess.CompletedProcess(command, 0, "", "")
                return real_subprocess_run(command, *args, **kwargs)

            with (
                patch.object(package_module, "ROOT", fake_root),
                patch.object(package_module, "templates", return_value=[template_path]),
                patch.object(
                    package_module,
                    "rustc_identity",
                    return_value=("rustc 1.0.0\n", root / "sysroot", "a" * 40),
                ),
                patch.object(package_module, "stage", return_value=(stage_root, {})),
                patch.object(package_module, "inputs_digest", return_value="0" * 64),
                patch.object(package_module, "validate_source_modes", return_value=None),
                patch.object(
                    package_module.subprocess, "run", side_effect=fake_subprocess_run
                ),
            ):
                record = package_module.build(output, target, checks=True, quiet=True)

            pkg_dir = output / "qcore.example"
            self.assertEqual((pkg_dir / "contracts.lock").read_bytes(), rev_lock_bytes)
            self.assertEqual((pkg_dir / "contract-inventory.lock").read_bytes(), inv_lock_bytes)
            self.assertEqual(
                record["artifacts"][0]["locks"],
                {
                    "contract-inventory.lock": sha256_bytes(inv_lock_bytes),
                    "contracts.lock": sha256_bytes(rev_lock_bytes),
                },
            )
            # Direct verify() on the built package succeeds.
            with patch.object(package_module, "validate_source_modes", return_value=None):
                manifest = package_module.verify(pkg_dir)
                self.assertEqual(manifest["plugin_id"], "qcore.example")

    def test_install_locks_refuses_unpinned_or_drifted_source_lock(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            crate_dir = root / "crate"
            pkg_dir = root / "pkg"
            crate_dir.mkdir()
            pkg_dir.mkdir()
            lock_bytes = make_revision_lock()
            (crate_dir / "contracts.lock").write_bytes(lock_bytes)

            with self.assertRaisesRegex(ValueError, "not pinned"):
                package_module.install_locks(pkg_dir, crate_dir, {"contracts": {}})

            with self.assertRaisesRegex(ValueError, "changed since it was pinned"):
                package_module.install_locks(
                    pkg_dir,
                    crate_dir,
                    {"contracts": {}, "locks": {"contracts.lock": "0" * 64}},
                )

    def test_shipped_executable_provider_crates_verify_locks(self):
        import shutil
        for crate in (
            "qcore-provider-chunkio",
            "qcore-provider-libevent",
            "qcore-provider-librdkafka",
            "quirin-provider-cmetrics",
            "quirin-provider-ctraces",
        ):
            with self.subTest(crate=crate), tempfile.TemporaryDirectory() as temporary:
                crate_dir = REPO_ROOT / "providers" / crate
                pkg_dir = Path(temporary) / crate
                pkg_dir.mkdir()
                inventory = json.loads((crate_dir / "contracts.json").read_text())
                self.assertIn("locks", inventory)
                self.assertIn("contracts.lock", inventory["locks"])
                shutil.copyfile(crate_dir / "contracts.json", pkg_dir / "contracts.json")
                shutil.copytree(crate_dir / "contracts", pkg_dir / "contracts")
                package_module.install_includes(pkg_dir, inventory, root=REPO_ROOT / "providers")
                installed = package_module.install_locks(pkg_dir, crate_dir, inventory)
                self.assertEqual(installed, inventory["locks"])
                found = package_module.installed_contract_files(pkg_dir)
                count = package_module.verify_contract_locks(pkg_dir, inventory, found)
                self.assertEqual(count, len(inventory["locks"]))


if __name__ == "__main__":
    unittest.main()
