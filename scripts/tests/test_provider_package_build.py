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

"""Card PROVIDER-PACKAGE-PY-WRITES-EXECUTABLE-IN-PROCESS.

`providers/package.py build` must install each provider executable through an
out-of-process writer so the packaging process never holds a write descriptor
on the destination executable inode (preventing `ETXTBSY` when concurrent
threads fork before `verify()` executes the installed binary).
"""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

PACKAGE_PATH = Path(__file__).resolve().parents[2] / "providers/package.py"
SPEC = importlib.util.spec_from_file_location("provider_package_build", PACKAGE_PATH)
package_module = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(package_module)


class OutOfProcessExecutableInstall(unittest.TestCase):
    def test_install_executable_copies_bytes_and_sets_0755(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            src = root / "built-provider"
            dst = root / "installed-provider"
            payload = bytes(range(256)) * 1200  # 307,200 bytes
            src.write_bytes(payload)
            package_module.install_executable(src, dst)
            self.assertEqual(dst.read_bytes(), payload)
            self.assertFalse(dst.is_symlink())
            self.assertTrue(dst.is_file())
            if os.name != "nt":
                self.assertEqual(dst.stat().st_mode & 0o7777, 0o755)

    @unittest.skipIf(os.name == "nt", "POSIX executable script and ETXTBSY test")
    def test_install_executable_runs_immediately_under_concurrent_forks(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            src = root / "runnable-src"
            src.write_bytes(b"#!/bin/sh\nprintf 'provider-ok'\n")
            stop = threading.Event()
            errors = []

            def forker():
                while not stop.is_set():
                    try:
                        subprocess.run(
                            ["/bin/true"],
                            check=True,
                            stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL,
                        )
                    except BaseException as exc:  # pragma: no cover
                        errors.append(exc)
                        break

            threads = [threading.Thread(target=forker, daemon=True) for _ in range(4)]
            for thread in threads:
                thread.start()
            try:
                for idx in range(20):
                    dst = root / f"provider-{idx}"
                    package_module.install_executable(src, dst)
                    result = subprocess.run(
                        [str(dst)],
                        check=True,
                        capture_output=True,
                        text=True,
                    )
                    self.assertEqual(result.stdout, "provider-ok")
            finally:
                stop.set()
                for thread in threads:
                    thread.join(timeout=5)
            self.assertEqual(errors, [])

    def test_install_executable_refuses_existing_destination_and_writer_failures(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            src = root / "src"
            src.write_bytes(b"provider bytes")

            existing = root / "existing"
            existing.write_bytes(b"old")
            with self.assertRaisesRegex(ValueError, "already exists"):
                package_module.install_executable(src, existing)

            with self.assertRaisesRegex(ValueError, "could not start"):
                package_module.install_executable(
                    src, root / "missing-writer", writer=["/nonexistent/qcore-writer"]
                )

            with self.assertRaisesRegex(ValueError, r"failed \(exit 3\): refused"):
                package_module.install_executable(
                    src,
                    root / "nonzero",
                    writer=[
                        sys.executable,
                        "-c",
                        "import sys; sys.stderr.write('refused\\n'); sys.exit(3)",
                    ],
                )

            with self.assertRaisesRegex(ValueError, "missing or symbolic-link"):
                package_module.install_executable(
                    src,
                    root / "no-output",
                    writer=[sys.executable, "-c", "pass"],
                )

            with self.assertRaisesRegex(ValueError, "differ from"):
                package_module.install_executable(
                    src,
                    root / "truncated",
                    writer=[
                        sys.executable,
                        "-c",
                        "import sys; open(sys.argv[2], 'wb').write(b'short')",
                    ],
                )

            if os.name != "nt":
                with self.assertRaisesRegex(ValueError, "expected 0o755"):
                    package_module.install_executable(
                        src,
                        root / "wrong-mode",
                        writer=[
                            sys.executable,
                            "-c",
                            "import os, shutil, sys; shutil.copyfile(sys.argv[1], sys.argv[2]); os.chmod(sys.argv[2], 0o644)",
                        ],
                    )

                with self.assertRaisesRegex(ValueError, "missing or symbolic-link"):
                    package_module.install_executable(
                        src,
                        root / "symlink-output",
                        writer=[
                            sys.executable,
                            "-c",
                            "import os, sys; os.symlink(sys.argv[1], sys.argv[2])",
                        ],
                    )

    @unittest.skipIf(os.name == "nt", "POSIX shebang executable fixture for build()")
    def test_build_installs_provider_out_of_process_without_in_process_copyfile(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            fake_root = root / "providers"
            crate_dir = fake_root / "qcore-provider-example"
            contracts_dir = crate_dir / "contracts" / "example"
            contracts_dir.mkdir(parents=True)
            contract_file = contracts_dir / "policy.qcore"
            contract_bytes = b"module contract;\n"
            contract_file.write_bytes(contract_bytes)

            contracts_inventory = {
                "schema_version": 1,
                "plugin_id": "qcore.example",
                "contracts": {
                    "contracts/example/policy.qcore": hashlib.sha256(
                        contract_bytes
                    ).hexdigest()
                },
            }
            contracts_json_bytes = (json.dumps(contracts_inventory, indent=2) + "\n").encode()
            (crate_dir / "contracts.json").write_bytes(contracts_json_bytes)

            template_obj = {
                "plugin_id": "qcore.example",
                "entrypoint": {"kind": "executable", "path": "provider"},
                "package_digest": "",
            }
            template_path = crate_dir / "provider-template.json"
            template_json_bytes = (json.dumps(template_obj, indent=2) + "\n").encode()
            template_path.write_bytes(template_json_bytes)
            (fake_root / "Cargo.lock").write_bytes(b"# fake lock\n")

            target = root / "target"
            stage_root = target / package_module.STAGE_DIRECTORY
            stage_root.mkdir(parents=True)
            (stage_root / "Cargo.lock").write_bytes(b"# fake lock\n")
            release_dir = target / "release"
            release_dir.mkdir(parents=True)

            # Build a real POSIX shell executable carrying the embedded template
            # and contracts envelopes, and responding to --verify-package and
            # --contract-manifest so package.build()'s verify() executes it.
            built_exec = release_dir / "qcore-provider-example"
            script_bytes = (
                b"#!/bin/sh\n"
                b'if [ "$1" = "--verify-package" ]; then\n'
                b'  cat verifier-plugin.json\n'
                b'  exit 0\n'
                b'fi\n'
                b'if [ "$1" = "--contract-manifest" ]; then\n'
                b'  cat contracts.json\n'
                b'  exit 0\n'
                b'fi\n'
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
            real_copyfile = shutil.copyfile
            real_subprocess_run = subprocess.run
            installed_provider = output / "qcore.example" / "provider"

            def guarded_copyfile(src, dst, *args, **kwargs):
                if Path(dst).resolve() == installed_provider.resolve():
                    raise AssertionError(
                        "build() must not call shutil.copyfile in-process for the executable"
                    )
                return real_copyfile(src, dst, *args, **kwargs)

            def fake_subprocess_run(command, *args, **kwargs):
                if command and command[0] == "cargo":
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
                patch.object(package_module.shutil, "copyfile", side_effect=guarded_copyfile),
                patch.object(
                    package_module.subprocess, "run", side_effect=fake_subprocess_run
                ),
            ):
                record = package_module.build(output, target, checks=True, quiet=True)

            self.assertEqual(len(record["artifacts"]), 1)
            self.assertEqual(
                record["artifacts"][0]["executable_sha256"],
                hashlib.sha256(script_bytes).hexdigest(),
            )
            self.assertEqual(installed_provider.read_bytes(), script_bytes)
            self.assertEqual(installed_provider.stat().st_mode & 0o7777, 0o755)


if __name__ == "__main__":
    unittest.main()
