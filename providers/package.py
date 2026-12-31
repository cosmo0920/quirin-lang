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

"""Build and verify deterministic first-party executable provider packages."""
import argparse
try:
    import fcntl
except ImportError:  # pragma: no cover - Windows has no flock
    fcntl = None
import gzip
import hashlib
import importlib.util
import io
import json
import os
import posixpath
import re
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import sys
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parent


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def templates():
    return sorted(
        list(ROOT.glob("qcore-provider-*/provider-template.json"))
        + list(ROOT.glob("quirin-provider-*/provider-template.json"))
    )


TEMPLATE_BEGIN = b"<<<qcore.provider-template.v1:begin>>>"
TEMPLATE_END = b"<<<qcore.provider-template.v1:end>>>"
CONTRACTS_BEGIN = b"<<<qcore.provider-contracts.v1:begin>>>"
CONTRACTS_END = b"<<<qcore.provider-contracts.v1:end>>>"


def embedded_template(executable_bytes):
    """Read the manifest template out of the executable without running it.

    Mirrors `qcore_verifier_host::embedded_template`, which is the checked
    implementation; this supplementary copy keeps `package.py verify` able to
    report the same refusal before it spawns anything.
    """
    if executable_bytes.count(TEMPLATE_BEGIN) != 1 or executable_bytes.count(TEMPLATE_END) != 1:
        raise ValueError("executable does not carry exactly one manifest template envelope")
    start = executable_bytes.index(TEMPLATE_BEGIN) + len(TEMPLATE_BEGIN)
    end = executable_bytes.index(TEMPLATE_END)
    if end < start:
        raise ValueError("executable's manifest template envelope is unterminated")
    return json.loads(executable_bytes[start:end].decode())


def embedded_contracts(executable_bytes):
    """Read the optional crate-owned contract inventory from an executable."""
    begins = executable_bytes.count(CONTRACTS_BEGIN)
    ends = executable_bytes.count(CONTRACTS_END)
    if begins == 0 and ends == 0:
        return None
    if begins != 1 or ends != 1:
        raise ValueError("executable does not carry exactly one provider-contracts envelope")
    start = executable_bytes.index(CONTRACTS_BEGIN) + len(CONTRACTS_BEGIN)
    end = executable_bytes.index(CONTRACTS_END)
    if end < start:
        raise ValueError("executable's provider-contracts envelope is unterminated")
    payload = executable_bytes[start:end]
    return payload, json.loads(payload.decode())


def regular_bytes(path, description):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"missing or symbolic-link {description}: {path}")
    return path.read_bytes()


def contract_path(name):
    if not isinstance(name, str):
        raise ValueError("contract inventory paths must be strings")
    path = PurePosixPath(name)
    if (path.is_absolute() or not path.parts or path.parts[0] != "contracts"
            or any(part in ("", ".", "..") for part in path.parts)
            or path.suffix not in (".qcore", ".qv") or path.as_posix() != name or "\\" in name):
        raise ValueError(f"invalid contract inventory path: {name!r}")
    return path


def installed_contract_files(package, tree="contracts"):
    root = package / tree
    if root.is_symlink() or not root.is_dir():
        raise ValueError(f"missing or symbolic-link contract directory: {root}")
    found = {}
    def unreadable(error):
        raise error

    for directory, names, files in os.walk(root, followlinks=False, onerror=unreadable):
        directory = Path(directory)
        for name in names:
            child = directory / name
            if child.is_symlink():
                raise ValueError(f"symbolic link in contract inventory: {child}")
        for name in files:
            child = directory / name
            relative = child.relative_to(package).as_posix()
            found[relative] = regular_bytes(child, "contract asset")
    return found


def reject_dual_stems(paths):
    """Refuse two extension spellings for one exact logical module path."""
    stems = {}
    for name in sorted(paths):
        path = PurePosixPath(name)
        stem = path.with_suffix("").as_posix()
        if stem in stems:
            raise ValueError(f"ambiguous contract asset stem: {stems[stem]} and {name}")
        stems[stem] = name


def root_test_config_args():
    """The root workspace's test-build `--config` arguments.

    `scripts/test_link_config.py` is their one authority (docs/agents/validation.md
    "Test build storage"); it is loaded by path, as this file is by its callers.
    """
    spec = importlib.util.spec_from_file_location(
        "qcore_test_link_config", REPO / "scripts" / "test_link_config.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.cargo_config_args()


def root_workspace_executable(kind, name, probe, manifest=REPO / "Cargo.toml"):
    """Build one root-workspace `example` or `bin` and return its executable.

    Card CI-RUST-JOB-PEAK. The probes this tooling runs (the source-mode probe
    here; the view, inventory and lock probes of `contracts.py`) are built in
    the root workspace's own `target/` with the test-build configuration and
    the whole workspace's feature selection (`--workspace`), so each is the
    unit a configured `cargo test --workspace` already built and nothing is
    rebuilt beside it. A plain `cargo run -p <crate>` built the crate and its
    dependencies a second time, statically and with that crate's features
    alone. The probes only read and classify sources, so neither the
    configuration nor the features reach a package's bytes, whose release
    build `build()` runs in its own target directory as before.
    """
    if kind not in ("example", "bin"):
        raise ValueError(f"unknown probe target kind {kind!r}")
    command = ["cargo", "build", "--quiet", "--offline", "--locked",
               *root_test_config_args(),
               "--manifest-path", str(manifest), "--workspace",
               f"--{kind}", name, "--message-format=json-render-diagnostics"]
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode:
        raise ValueError(f"{probe} failed (exit {result.returncode}): building {kind} {name}: "
                         f"{result.stderr.strip()}")
    executables = []
    for line in result.stdout.splitlines():
        message = json.loads(line) if line.startswith("{") else {}
        target = message.get("target") or {}
        if (message.get("reason") == "compiler-artifact" and target.get("name") == name
                and target.get("kind") == [kind] and message.get("executable")):
            executables.append(message["executable"])
    if len(executables) != 1:
        raise ValueError(f"{probe} failed: building {kind} {name} named "
                         f"{len(executables)} executables, expected 1")
    return executables[0]


def validate_source_modes(sources, warn_legacy=False):
    """Use the frontend's header parser for new contracts and legacy warnings.

    `sources` maps exact recorded names to their on-disk files. The probe
    classifies header intent only; package and loader verification still own
    all declaration checks. Never infer mode from suffix or source regexes.
    """
    selected = {name: Path(path).resolve() for name, path in sources.items()
                if name.endswith(".qv") or (warn_legacy and name.endswith(".qcore"))}
    if not selected:
        return
    command = [root_workspace_executable("example", "source_extension_modes",
                                        "source mode probe"),
               *(str(path) for path in selected.values())]
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode:
        raise ValueError(f"source mode probe failed (exit {result.returncode}): "
                         f"{result.stderr.strip()}")
    rows = json.loads(result.stdout)
    if (not isinstance(rows, list) or len(rows) != len(selected)
            or [row.get("path") for row in rows] != [str(path) for path in selected.values()]):
        raise ValueError("source mode probe returned missing, extra or reordered paths")
    for (name, path), row in zip(selected.items(), rows):
        mode = row.get("mode")
        if name.endswith(".qv") and mode != "contract":
            detail = row.get("error") or f"{mode} source mode"
            raise ValueError(f"{path}: .qv requires contract mode: {detail}")
        if name.endswith(".qcore"):
            recommended = ".qv" if mode in ("contract", None) else ".qr"
            print(f"warning[legacy-source-extension]: {path}: outdated extension "
                  f"({mode or 'unknown'} mode); use {recommended}", file=sys.stderr)


# Card CONTRACT-INHERIT. A contract module may name another crate's published
# module with `#include "crate:module";`. The grammar is the Rust scanner's
# (`qcore_frontend::contract_inclusion`): a lowercase crate name, `:`, and a
# relative `[a-z0-9_/-]+.(qcore|qv)` module path with nonempty segments.
INCLUDE_LINE = re.compile(r"^[ \t]*#[ \t]*include\b")
INCLUDE_DIRECTIVE = re.compile(
    r'^[ \t]*#include[ \t]+"([a-z0-9][a-z0-9_-]*):([a-z0-9_-]+(?:/[a-z0-9_-]+)*\.(?:qcore|qv))"[ \t]*;[ \t]*$')
INCLUDE_PIN_FIELDS = {"crate", "version", "module", "sha256"}


def contract_include_targets(text, name):
    """The `crate:module` targets a contract text includes, in order.

    Comments are removed first, so prose about a directive is not one. A line
    that starts a directive but is not exactly the admitted form is refused,
    never skipped."""
    without_blocks = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    targets = []
    for line in without_blocks.split("\n"):
        line = line.split("//", 1)[0]
        if not INCLUDE_LINE.match(line):
            continue
        match = INCLUDE_DIRECTIVE.match(line)
        if match is None:
            raise ValueError(f"malformed #include directive in {name}: {line.strip()!r}")
        targets.append(f"{match.group(1)}:{match.group(2)}")
    return targets


def is_sha256_hex(value):
    return (isinstance(value, str) and len(value) == 64
            and all(char in "0123456789abcdef" for char in value))


def verify_contract_includes(package, inventory, found):
    """Check the identities of every included parent a package's contracts
    reach (card CONTRACT-INHERIT).

    A package whose contracts include another module must pin each reached
    module (its crate, crate version, module path and SHA-256) in the
    inventory's `includes` object and install its exact text under
    `includes/<crate>/<module>`. Verification fails if a directive is
    unpinned, a pin is unused, a pinned text is missing or changed, or an
    `includes/` tree exists without pins. Returns the number of pins, or None
    for a package that includes nothing, which is every package today."""
    pins = inventory.get("includes")
    tree = package / "includes"
    tree_present = tree.exists() or tree.is_symlink()
    pending = []
    for name, data in sorted(found.items()):
        pending.extend(contract_include_targets(data.decode("utf-8"), name))
    if pins is None:
        if pending:
            raise ValueError(f"contract includes are not pinned: {sorted(set(pending))}")
        if tree_present:
            raise ValueError("installed includes/ tree has no pinned identities")
        return None
    if not isinstance(pins, dict) or not pins:
        raise ValueError("contract include pins must be a nonempty object")
    installed = installed_contract_files(package, "includes")
    expected_files = {}
    for key, pin in pins.items():
        if not isinstance(pin, dict) or set(pin) != INCLUDE_PIN_FIELDS:
            raise ValueError(f"include pin {key!r} has unknown or missing fields")
        crate, module = pin["crate"], pin["module"]
        if (not isinstance(crate, str) or not isinstance(module, str)
                or f"{crate}:{module}" != key
                or not INCLUDE_DIRECTIVE.match(f'#include "{key}";')):
            raise ValueError(f"include pin {key!r} does not name its crate and module")
        if not isinstance(pin["version"], str) or not pin["version"]:
            raise ValueError(f"include pin {key!r} has no crate version")
        if not is_sha256_hex(pin["sha256"]):
            raise ValueError(f"invalid SHA-256 for include pin {key!r}")
        expected_files[f"includes/{crate}/{module}"] = key
    reject_dual_stems(expected_files)
    reject_dual_stems(installed)
    if set(installed) != set(expected_files):
        missing = sorted(set(expected_files) - set(installed))
        extra = sorted(set(installed) - set(expected_files))
        raise ValueError(f"included parent set mismatch: missing={missing}, extra={extra}")
    reached = set()
    while pending:
        key = pending.pop()
        if key in reached:
            continue
        if key not in pins:
            raise ValueError(f"included parent {key} is not pinned")
        reached.add(key)
        path = f"includes/{pins[key]['crate']}/{pins[key]['module']}"
        data = installed[path]
        if hashlib.sha256(data).hexdigest() != pins[key]["sha256"]:
            raise ValueError(f"included parent changed: {key}")
        pending.extend(contract_include_targets(data.decode("utf-8"), path))
    unused = sorted(set(pins) - reached)
    if unused:
        raise ValueError(f"pinned included parents no contract reaches: {unused}")
    return len(pins)


def install_includes(package, inventory, root=ROOT):
    """Install every pinned included parent (card CONTRACT-INHERIT-ADOPTION).

    `providers/contracts.py sync` writes the pins into the provider's
    `contracts.json` from the load-path manifest; the build copies each pinned
    module's text from its crate's contract directory, as that manifest names
    it, to `includes/<crate>/<module>`, and refuses a text whose digest is not
    its pin. `verify` then checks the installed tree. A package without pins
    installs nothing, which is every package today."""
    pins = inventory.get("includes")
    if not pins:
        return 0
    load_path = json.loads((root / "contract-load-path.json").read_text())
    crates = {record["name"]: record for record in load_path["crates"]}
    for key, pin in sorted(pins.items()):
        record = crates.get(pin["crate"])
        if record is None or record["version"] != pin["version"] or f"{pin['crate']}:{pin['module']}" != key:
            raise ValueError(f"include pin {key} does not match the load path")
        source = root / record["contracts"] / pin["module"]
        data = regular_bytes(source, "included parent")
        if hashlib.sha256(data).hexdigest() != pin["sha256"]:
            raise ValueError(f"included parent changed since it was pinned: {key}")
        target = package / "includes" / pin["crate"] / pin["module"]
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    return len(pins)


LOCK_FILES = ("contracts.lock", "contract-inventory.lock")


def install_locks(package, crate_dir, inventory):
    """Package each crate lock file (`contracts.lock`, `contract-inventory.lock`)
    into `package` and verify its SHA-256 against `inventory["locks"]`
    (card W45-REVISION-LOCK-NOT-PACKAGED).

    Fail-closed: refuses any lock file present in `crate_dir` that is not
    pinned in `inventory["locks"]`, any symlinked lock file, any unknown lock
    name, any invalid SHA-256, or any digest mismatch between the source lock
    and its pin. Returns `{lock_name: sha256}` in sorted order."""
    crate_dir = Path(crate_dir)
    present = set()
    for name in LOCK_FILES:
        candidate = crate_dir / name
        if candidate.is_symlink():
            raise ValueError(f"symbolic-link contract lock: {candidate}")
        if candidate.exists():
            if not candidate.is_file():
                raise ValueError(f"non-regular contract lock: {candidate}")
            present.add(name)
    pins = inventory.get("locks")
    if pins is None:
        if present:
            raise ValueError(
                f"provider crate lock files are not pinned in contracts.json: {sorted(present)}"
            )
        return {}
    if not isinstance(pins, dict) or not pins:
        raise ValueError("contract lock pins must be a nonempty object")
    installed = {}
    for name, expected in sorted(pins.items()):
        if name not in LOCK_FILES:
            raise ValueError(f"unknown contract lock pin: {name!r}")
        if not is_sha256_hex(expected):
            raise ValueError(f"invalid SHA-256 for contract lock pin {name!r}")
        source = crate_dir / name
        data = regular_bytes(source, f"contract lock {name}")
        actual = hashlib.sha256(data).hexdigest()
        if actual != expected:
            raise ValueError(f"contract lock changed since it was pinned: {name}")
        (package / name).write_bytes(data)
        installed[name] = actual
    unpinned = sorted(present - set(pins))
    if unpinned:
        raise ValueError(
            f"provider crate lock files are not pinned in contracts.json: {unpinned}"
        )
    return installed


def verify_inventory_lock_agreement(doc, found):
    """Verify a packaged `contract-inventory.lock` agrees with the packaged
    contract files (`found`, keyed by `contracts/...`)."""
    if not isinstance(doc, dict) or doc.get("schema_version") != 2:
        raise ValueError("contract-inventory.lock must have schema_version 2")
    files_map = doc.get("files")
    if not isinstance(files_map, dict) or not files_map:
        raise ValueError("contract-inventory.lock must declare a nonempty files object")
    locked = {f"contracts/{rel}": entry for rel, entry in files_map.items()}
    if set(locked) != set(found):
        missing = sorted(set(found) - set(locked))
        extra = sorted(set(locked) - set(found))
        raise ValueError(
            f"contract-inventory.lock file set mismatch: missing={missing}, extra={extra}"
        )
    for rel, entry in sorted(files_map.items()):
        expected = entry.get("sha256") if isinstance(entry, dict) else None
        if not is_sha256_hex(expected):
            raise ValueError(f"contract-inventory.lock invalid SHA-256 for {rel!r}")
        actual = hashlib.sha256(found[f"contracts/{rel}"]).hexdigest()
        if actual != expected:
            raise ValueError(
                f"contract-inventory.lock disagrees with packaged contract {rel}: "
                f"lock has {expected}, packaged file has {actual}"
            )


def verify_revision_lock_agreement(lock_path, doc, found, package):
    """Verify a packaged `contracts.lock` agrees with the packaged contract
    texts in `package/contracts` (card W45-REVISION-LOCK-NOT-PACKAGED)."""
    if not isinstance(doc, dict):
        raise ValueError("contracts.lock must be a JSON object")
    lock_version = doc.get("lock_version")
    if isinstance(lock_version, bool) or not isinstance(lock_version, int) or lock_version < 1:
        raise ValueError(f"contracts.lock has invalid lock_version: {lock_version!r}")
    for section in ("pinned", "flexible", "tip"):
        entries = doc.get(section, [])
        if not isinstance(entries, list):
            raise ValueError(f"contracts.lock `{section}` must be a list")
        for entry in entries:
            if not isinstance(entry, dict):
                raise ValueError(f"contracts.lock `{section}` entry must be an object")
            fn = entry.get("function")
            mod = entry.get("module")
            sha = entry.get("contract_sha256")
            if not isinstance(fn, str) or not fn:
                raise ValueError("contracts.lock entry has invalid function name")
            if not isinstance(mod, str) or not mod:
                raise ValueError(f"contracts.lock entry for `{fn}` has invalid module")
            if not is_sha256_hex(sha):
                raise ValueError(f"contracts.lock entry for `{fn}` has invalid contract_sha256")
            asset_key = f"contracts/{mod}"
            if asset_key not in found:
                raise ValueError(
                    f"contracts.lock entry for `{fn}` references missing module {mod!r}"
                )
    command = [
        root_workspace_executable("example", "verify_revision_lock", "revision lock probe"),
        str(Path(lock_path).resolve()),
        str(Path(package).resolve()),
    ]
    result = subprocess.run(command, capture_output=True, text=True)
    if result.returncode != 0:
        detail = result.stderr.strip() or result.stdout.strip()
        raise ValueError(
            f"contracts.lock disagrees with packaged contracts (exit {result.returncode}): {detail}"
        )


def verify_contract_locks(package, inventory, found):
    """Verify the packaged lock files against `inventory["locks"]` and against
    the packaged contract texts (card W45-REVISION-LOCK-NOT-PACKAGED).

    Fail-closed on missing lock, stray unpinned lock, symlinked lock, digest
    mismatch, malformed JSON, or contract/lock drift. Returns the count of
    verified locks, or None when no locks are pinned and none are present."""
    present = {
        name for name in LOCK_FILES
        if (package / name).exists() or (package / name).is_symlink()
    }
    pins = inventory.get("locks")
    if pins is None:
        if present:
            raise ValueError(
                f"installed contract locks have no pinned identities: {sorted(present)}"
            )
        return None
    if not isinstance(pins, dict) or not pins:
        raise ValueError("contract lock pins must be a nonempty object")
    for name, expected in pins.items():
        if name not in LOCK_FILES:
            raise ValueError(f"unknown contract lock pin: {name!r}")
        if not is_sha256_hex(expected):
            raise ValueError(f"invalid SHA-256 for contract lock pin {name!r}")
    if present != set(pins):
        missing = sorted(set(pins) - present)
        extra = sorted(present - set(pins))
        raise ValueError(f"contract lock set mismatch: missing={missing}, extra={extra}")
    for name, expected in sorted(pins.items()):
        lock_path = package / name
        data = regular_bytes(lock_path, f"contract lock {name}")
        actual = hashlib.sha256(data).hexdigest()
        if actual != expected:
            raise ValueError(f"contract lock digest mismatch: {name}")
        try:
            doc = json.loads(data.decode("utf-8"))
        except (UnicodeDecodeError, ValueError) as error:
            raise ValueError(f"malformed contract lock {name}: {error}") from error
        if name == "contract-inventory.lock":
            verify_inventory_lock_agreement(doc, found)
        elif name == "contracts.lock":
            verify_revision_lock_agreement(lock_path, doc, found, package)
    return len(pins)


def verify_contracts(package, executable_bytes, plugin_id, warn_legacy=False):
    embedded = embedded_contracts(executable_bytes)
    inventory_path = package / "contracts.json"
    installed = inventory_path.exists() or inventory_path.is_symlink()
    contract_root = package / "contracts"
    assets = contract_root.exists() or contract_root.is_symlink()
    if embedded is None and not installed and not assets:
        return None  # Compatibility for old and test-only provider packages.
    if embedded is None:
        raise ValueError("installed contract bundle has no embedded inventory")
    if not installed:
        raise ValueError("embedded contract inventory has no installed contracts.json")
    payload, inventory = embedded
    installed_bytes = regular_bytes(inventory_path, "contract inventory")
    if json.loads(installed_bytes.decode()) != inventory:
        raise ValueError("installed contracts.json diverges from the embedded inventory")
    if set(inventory) - {"includes", "locks"} != {"schema_version", "plugin_id", "contracts"}:
        raise ValueError("contract inventory has unknown or missing fields")
    if inventory["schema_version"] != 1 or inventory["plugin_id"] != plugin_id:
        raise ValueError("contract inventory schema or plugin identity mismatch")
    declared = inventory["contracts"]
    if not isinstance(declared, dict) or not declared:
        raise ValueError("contract inventory must declare a nonempty contracts object")
    normalized = {}
    for name, expected in declared.items():
        path = contract_path(name)
        if not isinstance(expected, str) or len(expected) != 64 or any(
                char not in "0123456789abcdef" for char in expected):
            raise ValueError(f"invalid SHA-256 for contract asset: {name!r}")
        normalized[path.as_posix()] = expected
    if len(normalized) != len(declared):
        raise ValueError("contract inventory contains colliding paths")
    reject_dual_stems(normalized)
    found = installed_contract_files(package)
    reject_dual_stems(found)
    if set(found) != set(normalized):
        missing = sorted(set(normalized) - set(found))
        extra = sorted(set(found) - set(normalized))
        raise ValueError(f"contract asset set mismatch: missing={missing}, extra={extra}")
    for name, expected in normalized.items():
        actual = hashlib.sha256(found[name]).hexdigest()
        if actual != expected:
            raise ValueError(f"contract asset digest mismatch: {name}")
    includes = verify_contract_includes(package, inventory, found)
    locks = verify_contract_locks(package, inventory, found)
    source_paths = {name: package / name for name in found}
    if includes is not None:
        source_paths.update({name: package / name
                             for name in installed_contract_files(package, "includes")})
    validate_source_modes(source_paths, warn_legacy=warn_legacy)
    result = {"payload_sha256": hashlib.sha256(payload).hexdigest(), "contracts": len(normalized)}
    if includes is not None:
        result["includes"] = includes
    if locks is not None:
        result["locks"] = locks
    return result


def verify(package):
    manifest = json.loads(regular_bytes(package / "verifier-plugin.json", "provider manifest"))
    if manifest.get("entrypoint") != {"kind": "executable", "path": "provider"}:
        raise ValueError("first-party package entrypoint must be provider")
    executable = package / "provider"
    executable_bytes = regular_bytes(executable, "provider executable")
    if digest(executable) != manifest["package_digest"]:
        raise ValueError(f"executable digest mismatch: {package}")
    # Bind every other declaration to the embedded template before executing.
    template = embedded_template(executable_bytes)
    declared = dict(manifest)
    declared.pop("package_digest")
    embedded = dict(template)
    embedded.pop("package_digest")
    for field in sorted(set(declared) | set(embedded)):
        if declared.get(field) != embedded.get(field):
            raise ValueError(
                f"installed manifest field `{field}` diverges from the executable's "
                f"embedded template: {package}"
            )
    contracts = verify_contracts(package, executable_bytes, manifest["plugin_id"],
                                 warn_legacy=True)
    checked = subprocess.run([str(executable.resolve()), "--verify-package"],
                             cwd=package, check=True, capture_output=True, text=True, timeout=10, env={})
    if json.loads(checked.stdout) != manifest:
        raise ValueError(f"executable manifest mismatch: {package}")
    if contracts is not None:
        checked_contracts = subprocess.run(
            [str(executable.resolve()), "--contract-manifest"], cwd=package, check=True,
            capture_output=True, text=True, timeout=10, env={})
        if json.loads(checked_contracts.stdout) != json.loads(
                (package / "contracts.json").read_text()):
            raise ValueError(f"executable contract inventory mismatch: {package}")
    return manifest


def archive(package, output):
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        contents = sorted(package.rglob("*"))
        for path in contents:
            if path.is_symlink():
                raise ValueError(f"symbolic link in package: {path}")
        files = sorted(
            (item for item in contents if item.is_file()),
            key=lambda item: item.relative_to(package).as_posix(),
        )
        for path in files:
            payload = path.read_bytes()
            relative = path.relative_to(package).as_posix()
            info = tarfile.TarInfo(f"{package.name}/{relative}")
            info.size = len(payload)
            info.mode = 0o755 if relative == "provider" else 0o644
            info.mtime = 0
            tar.addfile(info, io.BytesIO(payload))
    with output.open("wb") as handle:
        with gzip.GzipFile(filename="", mode="wb", fileobj=handle, mtime=0) as zipped:
            zipped.write(buffer.getvalue())


# Card PACKAGE-BYTES-DEPEND-ON-CHECKOUT. The release build runs in a staged
# copy of the provider workspace, so a package's bytes do not depend on where
# the repository, CARGO_HOME, the target directory or the toolchain lie.
#
# Cargo's unit hash (`-C metadata`, which rustc turns into every crate's symbol
# disambiguator) hashes a path package by its path relative to the workspace
# root, or by its absolute path when it lies outside that root. The provider
# workspace's root is `providers/`, and its path dependencies `qcore-schemas`
# (and, for `conformance`, the analysis crates) lie in `../crates`, so their
# hashes, and the symbols and code layout of every executable linking them,
# took the checkout's absolute path. The stage puts the workspace root one level
# up: `<stage>/Cargo.toml` is `providers/Cargo.toml` with its members and path
# dependencies rebased under `providers/`, beside a copy of `providers/Cargo.lock`
# and of every path package's directory at its repository-relative path, so
# every path package lies inside the root. Then every remaining absolute path a
# build embeds is remapped to a constant: the stage (to `/qcore`, so source
# paths read `/qcore/providers/...` and `/qcore/crates/...` as before), the
# target directory, CARGO_HOME (registry sources) and the toolchain's `rust-src`
# (to rustc's own `/rustc/<commit-hash>`, the path a toolchain without
# `rust-src` embeds). `build` refuses an executable that still contains any of
# those paths, the repository's or the home directory, and `reproduce` builds a
# second time from another checkout path with another CARGO_HOME and compares
# the outputs byte for byte.
STAGE_DIRECTORY = "qcore-package-source"
STAGE_MEMBERS = "providers"
SOURCE_PREFIX = "/qcore"
TARGET_PREFIX = "/target"
CARGO_HOME_PREFIX = "/cargo"
WORKSPACE_KEYS = {"members", "resolver", "dependencies", "exclude"}
MANIFEST_KEYS = {"workspace", "profile"}
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"


def cargo_home(env):
    """CARGO_HOME as cargo resolves it: the variable, else `~/.cargo`."""
    value = env.get("CARGO_HOME")
    return Path(os.path.abspath(value)) if value else Path.home() / ".cargo"


def rustc_identity(env):
    rustc = env.get("RUSTC", "rustc")
    version = subprocess.check_output([rustc, "-vV"], text=True, env=env)
    fields = dict(line.split(": ", 1) for line in version.splitlines() if ": " in line)
    sysroot = Path(subprocess.check_output([rustc, "--print", "sysroot"], text=True,
                                           env=env).strip())
    commit = fields.get("commit-hash", "")
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError(f"rustc reports no commit hash to remap rust-src to: {commit!r}")
    return version, sysroot, commit


def relative_posix(path, root, what):
    try:
        relative = Path(path).relative_to(root)
    except ValueError:
        raise ValueError(f"{what} lies outside the repository: {path}") from None
    if not relative.parts:
        raise ValueError(f"{what} is the repository root itself: {path}")
    return relative.as_posix()


def workspace_path_packages(repo, env):
    """The provider workspace's members and other path packages, as
    repository-relative directories. A git or non-crates.io source is
    refused: the stage and `reproduce` only know path and registry packages."""
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--offline",
         "--manifest-path", str(repo / "providers" / "Cargo.toml")], env=env))
    members = set(metadata["workspace_members"])
    member_roots, other_roots = [], []
    for package in metadata["packages"]:
        source = package["source"]
        if source is not None:
            if source != CRATES_IO:
                raise ValueError(f"package {package['name']} has an unsupported source {source}")
            continue
        root = relative_posix(Path(package["manifest_path"]).parent, repo,
                              f"path package {package['name']}")
        (member_roots if package["id"] in members else other_roots).append(root)
    return sorted(member_roots), sorted(other_roots)


def rebase(path, what):
    rebased = posixpath.normpath(posixpath.join(STAGE_MEMBERS, path))
    if posixpath.isabs(path) or rebased == ".." or rebased.startswith("../"):
        raise ValueError(f"{what} path {path!r} leaves the repository")
    return rebased


def staged_manifest(manifest, excluded):
    """`providers/Cargo.toml` rebased for a workspace root one level up.

    Members and path dependencies get the `providers/` prefix; every path
    package that is not a member is excluded, so it stays a dependency rather
    than an automatic member. A key this function does not know is refused,
    never copied unrebased."""
    unknown = set(manifest) - MANIFEST_KEYS
    workspace = manifest.get("workspace")
    if unknown or not isinstance(workspace, dict) or set(workspace) - WORKSPACE_KEYS:
        raise ValueError(f"provider manifest has keys the stage cannot rebase: "
                         f"{sorted(unknown | set(workspace or {}) - WORKSPACE_KEYS)}")
    staged = {}
    for member in workspace["members"]:
        if any(char in member for char in "*?[") or member != posixpath.normpath(member):
            raise ValueError(f"provider workspace member {member!r} is not a plain path")
    staged["members"] = [rebase(member, "member") for member in workspace["members"]]
    staged["exclude"] = sorted(set(excluded) | {rebase(path, "exclude")
                                                 for path in workspace.get("exclude", [])})
    if "resolver" in workspace:
        staged["resolver"] = workspace["resolver"]
    dependencies = {}
    for name, spec in workspace.get("dependencies", {}).items():
        if isinstance(spec, dict) and "path" in spec:
            spec = dict(spec, path=rebase(spec["path"], f"dependency {name}"))
        dependencies[name] = spec
    if dependencies:
        staged["dependencies"] = dependencies
    result = {"workspace": staged}
    if "profile" in manifest:
        result["profile"] = manifest["profile"]
    return result


def toml_key(key):
    return key if re.fullmatch(r"[A-Za-z0-9_-]+", key) else json.dumps(key)


def toml_value(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, int):
        return str(value)
    if isinstance(value, str):
        return json.dumps(value)
    if isinstance(value, list):
        return "[" + ", ".join(toml_value(item) for item in value) + "]"
    if isinstance(value, dict):
        return "{ " + ", ".join(f"{toml_key(key)} = {toml_value(item)}"
                                for key, item in value.items()) + " }"
    raise ValueError(f"cannot write {type(value).__name__} value to the staged manifest")


def toml_document(data):
    """Write `data` as TOML; `stage` checks the result parses back to it."""
    lines = []

    def table(path, values):
        scalars = {key: item for key, item in values.items() if not isinstance(item, dict)}
        if scalars or not values:
            if path:
                lines.append(f"[{'.'.join(toml_key(key) for key in path)}]")
            lines.extend(f"{toml_key(key)} = {toml_value(item)}" for key, item in scalars.items())
            lines.append("")
        for key, item in values.items():
            if isinstance(item, dict):
                table(path + [key], item)

    table([], data)
    return "\n".join(lines)


def sync_tree(files, stage):
    """Make `stage` hold exactly `files` (relative path -> source path or bytes).

    A file whose bytes are unchanged keeps its modification time, so a reused
    target directory rebuilds only what changed."""
    for relative, source in files.items():
        destination = stage / relative
        data = source if isinstance(source, bytes) else source.read_bytes()
        if destination.is_symlink() or destination.is_dir():
            raise ValueError(f"stage entry is not a regular file: {destination}")
        if not destination.exists() or destination.read_bytes() != data:
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_bytes(data)
    for directory, names, entries in os.walk(stage, topdown=False):
        directory = Path(directory)
        for name in entries:
            path = directory / name
            if path.relative_to(stage).as_posix() not in files:
                path.unlink()
        if directory != stage and not any(directory.iterdir()):
            directory.rmdir()


def package_files(repo, roots, skip):
    """Every file under each package root, skipping `target` directories and
    the paths in `skip` (the target directory, which may lie inside)."""
    files = {}
    for root in roots:
        for directory, names, entries in os.walk(repo / root):
            directory = Path(directory)
            names[:] = sorted(name for name in names if name != "target"
                              and (directory / name).resolve() not in skip)
            for name in entries:
                path = directory / name
                files[path.relative_to(repo).as_posix()] = path
    return files


def workspace_inputs(repo, env, skip=None):
    """All repository-relative inputs that determine the built provider packages."""
    member_roots, other_roots = workspace_path_packages(repo, env)
    manifest = tomllib.loads((repo / "providers" / "Cargo.toml").read_text())
    staged = staged_manifest(manifest, other_roots)
    if sorted(staged["workspace"]["members"]) != member_roots:
        raise ValueError("staged members differ from the provider workspace's members")
    text = toml_document(staged)
    if tomllib.loads(text) != staged:
        raise ValueError("staged manifest does not parse back to its rebased content")
    files = package_files(repo, member_roots + other_roots, skip or set())
    files["Cargo.toml"] = text.encode()
    files["Cargo.lock"] = repo / "providers" / "Cargo.lock"
    return files


def inputs_digest(files, rustc_version, repo=REPO):
    """Deterministic SHA-256 fingerprint of all package inputs and rustc identity.

    Uses only repository-relative paths, file bytes and `rustc -vV`, so it is
    independent of checkout path, target directory and CARGO_HOME (preserving
    byte-identical `reproduce`)."""
    hasher = hashlib.sha256()
    hasher.update(b"qcore-provider-package-inputs/1\n")
    hasher.update(rustc_version.encode("utf-8"))
    hasher.update(b"\0")
    extra = {
        "providers/package.py": repo / "providers" / "package.py",
        "providers/contracts.py": repo / "providers" / "contracts.py",
        "providers/contract-load-path.json": repo / "providers" / "contract-load-path.json",
    }
    combined = dict(files)
    for rel, path in extra.items():
        if path.is_file():
            combined[rel] = path
    for relative in sorted(combined):
        source = combined[relative]
        data = source if isinstance(source, bytes) else source.read_bytes()
        hasher.update(relative.encode("utf-8"))
        hasher.update(b"\0")
        hasher.update(hashlib.sha256(data).hexdigest().encode("ascii"))
        hasher.update(b"\n")
    return hasher.hexdigest()


def current_inputs_hash(repo=REPO, env=None):
    """Compute `(inputs_sha256, rustc_version)` for the current source tree."""
    effective_env = os.environ.copy() if env is None else dict(env)
    version, _, _ = rustc_identity(effective_env)
    files = workspace_inputs(repo, effective_env)
    return inputs_digest(files, version, repo=repo), version


def stage(repo, target, env):
    """Write the staged workspace under `target` and return its root and inputs."""
    files = workspace_inputs(repo, env, {target.resolve()})
    root = target / STAGE_DIRECTORY
    root.mkdir(parents=True, exist_ok=True)
    sync_tree(files, root)
    return root, files


def remap_flags(stage_root, target, home, sysroot, commit):
    """`--remap-path-prefix` flags; rustc applies the last one that matches,
    so the more specific prefixes come later."""
    pairs = [(sysroot / "lib" / "rustlib" / "src" / "rust", f"/rustc/{commit}"),
             (home, CARGO_HOME_PREFIX), (target, TARGET_PREFIX), (stage_root, SOURCE_PREFIX)]
    return [f"--remap-path-prefix={source}={replacement}" for source, replacement in pairs]


def embedded_paths(executable_bytes, paths):
    """The given absolute paths that occur in the executable's bytes."""
    found = []
    for path in paths:
        text = str(path)
        if len(Path(text).parts) > 1 and text.encode() in executable_bytes:
            found.append(text)
    return sorted(set(found))


# Card PROVIDER-PACKAGE-PY-WRITES-EXECUTABLE-IN-PROCESS. Install a built
# executable through a separate, single-threaded child process so the
# packaging process never holds a write descriptor on the destination inode.
# While a process holds one, a fork by any other thread copies it into the
# child, which keeps it until its own `exec`; executing the installed binary
# in that window fails with `ETXTBSY` on Linux (close-on-exec and temp+rename
# do not close that window). Using `sys.executable -c` works on Linux, macOS,
# and Windows without assuming external utilities like `tee` or `install`.
_EXECUTABLE_INSTALLER_SCRIPT = (
    "import os, shutil, sys\n"
    "src, dst = sys.argv[1], sys.argv[2]\n"
    "with open(src, 'rb') as fin, open(dst, 'xb') as fout:\n"
    "    shutil.copyfileobj(fin, fout)\n"
    "os.chmod(dst, 0o755)\n"
)


def install_executable(source, destination, writer=None):
    """Install `source` to `destination` with mode `0o755` out-of-process.

    The calling process never opens `destination` for writing: a short-lived
    child process creates and writes `destination`, sets `0o755`, and exits
    before this function returns. Fail-closed: refuses symlinked or non-regular
    inputs/outputs, existing destinations, non-zero writer exits, byte
    mismatches, and (on POSIX) mode mismatches.
    """
    source = Path(source)
    destination = Path(destination)
    expected = regular_bytes(source, "provider executable")
    if destination.exists() or destination.is_symlink():
        raise ValueError(f"destination executable already exists: {destination}")
    command = (
        list(writer)
        if writer is not None
        else [sys.executable, "-c", _EXECUTABLE_INSTALLER_SCRIPT]
    )
    if not command:
        raise ValueError("no executable installer command configured")
    try:
        result = subprocess.run(
            [*command, str(source), str(destination)],
            capture_output=True,
            text=True,
        )
    except OSError as error:
        raise ValueError(
            f"{destination}: out-of-process executable installer could not start: {error}"
        ) from error
    if result.returncode != 0:
        detail = result.stderr.strip() or result.stdout.strip()
        raise ValueError(
            f"{destination}: out-of-process executable installer failed "
            f"(exit {result.returncode}): {detail}"
        )
    written = regular_bytes(destination, "installed executable")
    if written != expected:
        raise ValueError(
            f"{destination}: out-of-process executable installer wrote {len(written)} bytes "
            f"that differ from {source} ({len(expected)} bytes)"
        )
    if os.name != "nt":
        mode = destination.stat().st_mode & 0o7777
        if mode != 0o755:
            raise ValueError(
                f"{destination}: out-of-process executable installer left mode "
                f"{oct(mode)}, expected 0o755"
            )


def build(output, target, checks=True, quiet=False):
    if output.exists():
        raise ValueError(f"output already exists: {output}")
    env = os.environ.copy()
    env.update(CARGO_INCREMENTAL="0", SOURCE_DATE_EPOCH="0")
    # Prevent ambient build flags from changing a supposedly identical package.
    env.pop("RUSTFLAGS", None)
    if checks:
        subprocess.run([sys.executable, str(ROOT / "contracts.py"), "check"], check=True,
                       stdout=subprocess.DEVNULL if quiet else None)
    version, sysroot, commit = rustc_identity(env)
    home = cargo_home(env)
    stage_root, staged_files = stage(REPO, target, env)
    inputs_sha256 = inputs_digest(staged_files, version, repo=REPO)
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        remap_flags(stage_root, target, home, sysroot, commit))
    command = ["cargo", "build", "--manifest-path", str(stage_root / "Cargo.toml"),
               "--locked", "--offline", "--release", "--target-dir", str(target), "-j", "2"]
    for template in templates():
        command += ["-p", template.parent.name]
    subprocess.run(command, check=True, env=env,
                   stdout=subprocess.DEVNULL if quiet else None)
    if (stage_root / "Cargo.lock").read_bytes() != (ROOT / "Cargo.lock").read_bytes():
        raise ValueError("the staged build changed its copy of providers/Cargo.lock")
    forbidden = [REPO, stage_root, target, home, sysroot, Path.home()]
    forbidden += [path.resolve() for path in forbidden]
    for template in templates():
        executable = target / "release" / template.parent.name
        leaked = embedded_paths(executable.read_bytes(), forbidden)
        if leaked:
            raise ValueError(f"{executable} embeds build-host paths {leaked}: its bytes "
                             "would depend on the checkout")
    output.mkdir(parents=True)
    artifacts = []
    for template in templates():
        manifest = json.loads(template.read_text())
        package = output / manifest["plugin_id"]
        package.mkdir()
        executable = target / "release" / template.parent.name
        install_executable(executable, package / "provider")
        contracts_inventory = json.loads((template.parent / "contracts.json").read_text())
        shutil.copyfile(template.parent / "contracts.json", package / "contracts.json")
        shutil.copytree(template.parent / "contracts", package / "contracts")
        install_includes(package, contracts_inventory)
        installed_locks = install_locks(package, template.parent, contracts_inventory)
        manifest["package_digest"] = digest(package / "provider")
        (package / "verifier-plugin.json").write_text(json.dumps(manifest, indent=2) + "\n")
        if checks:
            verify(package)
        archive_path = output / (package.name + ".tar.gz")
        archive(package, archive_path)
        artifact = {"plugin_id": manifest["plugin_id"],
                    "executable_sha256": manifest["package_digest"],
                    "manifest_sha256": digest(package / "verifier-plugin.json"),
                    "contracts_manifest_sha256": digest(package / "contracts.json"),
                    "archive_sha256": digest(archive_path)}
        if installed_locks:
            artifact["locks"] = installed_locks
        artifacts.append(artifact)
    record = {"schema_version": 1, "protocol_version": 1, "evidence_versions": [1, 2],
              "semantic_profile": "per_package_declared_profiles", "artifacts": artifacts,
              "rustc": version,
              "lock_sha256": digest(ROOT / "Cargo.lock"),
              "inputs_sha256": inputs_sha256}
    (output / "packages.json").write_text(json.dumps(record, indent=2) + "\n")
    if not quiet:
        print(json.dumps(record, indent=2))
    return record


def verify_dir(directory, check_source_tree=True):
    """Verify a complete built package directory against `package.py verify` and
    (by default) the current source tree's lock, rustc and inputs fingerprint.

    Fail-closed: raises ValueError on any missing, symlinked, tampered, or
    stale package or index."""
    if directory.is_symlink() or not directory.is_dir():
        raise ValueError(f"package directory is missing or a symbolic link: {directory}")
    index_path = directory / "packages.json"
    record = json.loads(regular_bytes(index_path, "packages index").decode("utf-8"))
    if record.get("schema_version") != 1:
        raise ValueError(f"unsupported packages.json schema_version in {directory}: "
                         f"{record.get('schema_version')!r}")
    expected_lock = digest(ROOT / "Cargo.lock")
    if record.get("lock_sha256") != expected_lock:
        raise ValueError(f"prebuilt packages lock_sha256 mismatch in {directory}: "
                         f"got {record.get('lock_sha256')!r}, expected {expected_lock!r}")
    if check_source_tree:
        expected_inputs, expected_rustc = current_inputs_hash(REPO)
        if record.get("rustc") != expected_rustc:
            raise ValueError(f"prebuilt packages rustc mismatch in {directory}")
        if record.get("inputs_sha256") != expected_inputs:
            raise ValueError(f"prebuilt packages do not match current source tree in {directory}: "
                             f"got inputs_sha256={record.get('inputs_sha256')!r}, "
                             f"expected {expected_inputs!r}")
    artifacts = record.get("artifacts")
    if not isinstance(artifacts, list) or not artifacts:
        raise ValueError(f"packages.json has no artifacts in {directory}")
    expected_ids = sorted(json.loads(t.read_text())["plugin_id"] for t in templates())
    recorded_ids = [a.get("plugin_id") for a in artifacts if isinstance(a, dict)]
    if len(recorded_ids) != len(artifacts) or sorted(recorded_ids) != expected_ids:
        raise ValueError(f"packages.json plugin set mismatch in {directory}: "
                         f"got {sorted(str(x) for x in recorded_ids)}, expected {expected_ids}")
    for artifact in artifacts:
        plugin_id = artifact["plugin_id"]
        pkg_dir = directory / plugin_id
        if pkg_dir.is_symlink() or not pkg_dir.is_dir():
            raise ValueError(f"missing or symbolic-link package directory: {pkg_dir}")
        verify(pkg_dir)
        if digest(pkg_dir / "provider") != artifact.get("executable_sha256"):
            raise ValueError(f"packages.json executable_sha256 mismatch for {plugin_id}")
        if digest(pkg_dir / "verifier-plugin.json") != artifact.get("manifest_sha256"):
            raise ValueError(f"packages.json manifest_sha256 mismatch for {plugin_id}")
        if digest(pkg_dir / "contracts.json") != artifact.get("contracts_manifest_sha256"):
            raise ValueError(f"packages.json contracts_manifest_sha256 mismatch for {plugin_id}")
        if "locks" in artifact:
            locks = artifact["locks"]
            if not isinstance(locks, dict) or not locks:
                raise ValueError(f"packages.json invalid locks for {plugin_id}")
            for lock_name, lock_digest in locks.items():
                if lock_name not in LOCK_FILES:
                    raise ValueError(
                        f"packages.json unknown lock {lock_name!r} for {plugin_id}"
                    )
                if digest(pkg_dir / lock_name) != lock_digest:
                    raise ValueError(
                        f"packages.json {lock_name} sha256 mismatch for {plugin_id}"
                    )
    return record


def ensure_shared(cache_dir, target_dir):
    """Return a verified package directory under `cache_dir` keyed by the
    current inputs hash, building it once under an exclusive file lock."""
    inputs_hash, _ = current_inputs_hash(REPO)
    cache_dir.mkdir(parents=True, exist_ok=True)
    dest = cache_dir / inputs_hash
    lock_path = cache_dir / f"{inputs_hash}.lock"
    fd = os.open(str(lock_path), os.O_CREAT | os.O_RDWR, 0o644)
    try:
        if fcntl is not None:
            fcntl.flock(fd, fcntl.LOCK_EX)
        if dest.exists():
            verify_dir(dest)
            return dest
        staging = cache_dir / f".staging-{inputs_hash}-{os.getpid()}"
        if staging.exists():
            shutil.rmtree(staging)
        try:
            build(staging, target_dir, checks=True, quiet=True)
            verify_dir(staging)
            os.rename(staging, dest)
        except Exception:
            if staging.exists():
                shutil.rmtree(staging, ignore_errors=True)
            raise
        return dest
    finally:
        if fcntl is not None:
            fcntl.flock(fd, fcntl.LOCK_UN)
        os.close(fd)


# The second build of `reproduce` copies the checkout's files except these
# top-level directories: `docs/` (1.4 GB of reports; no build reads it) and the
# submodule, which the provider build does not read either. Whatever else the
# second build would need and lacks fails it, never passes it.
REPRODUCE_SKIPPED = ("docs/", "third_party/")


def checkout_files(repo):
    """The checkout's tracked and untracked, not ignored, regular files."""
    listed = subprocess.run(
        ["git", "-C", str(repo), "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        check=True, capture_output=True).stdout.decode().split("\0")
    files = {}
    for name in sorted(set(filter(None, listed))):
        path = repo / name
        if name.startswith(REPRODUCE_SKIPPED) or path.is_symlink() or not path.is_file():
            continue
        files[name] = path
    return files


def link_or_copy(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    try:
        os.link(source, destination)
    except OSError:
        shutil.copyfile(source, destination)


def index_entry(name):
    """A crate's path in a registry index (cargo's layout)."""
    name = name.lower()
    if len(name) <= 2:
        return f"{len(name)}/{name}"
    if len(name) == 3:
        return f"3/{name[0]}/{name}"
    return f"{name[:2]}/{name[2:4]}/{name}"


def populate_cargo_home(source, destination, lock):
    """A second CARGO_HOME holding exactly what an offline build of `lock`
    reads: each registry package's `.crate` file and index entry, and the
    cargo configuration files. Registry sources are unpacked there anew."""
    packages = [package for package in tomllib.loads(lock.read_text())["package"]
                if "source" in package]
    for package in packages:
        if package["source"] != CRATES_IO:
            raise ValueError(f"package {package['name']} has an unsupported source "
                             f"{package['source']}")
    copied = 0
    for name in ("config.toml", "config"):
        if (source / name).is_file():
            link_or_copy(source / name, destination / name)
    for kind in ("cache", "index"):
        for registry in sorted((source / "registry" / kind).glob("*")):
            target = destination / "registry" / kind / registry.name
            if kind == "index" and (registry / "config.json").is_file():
                link_or_copy(registry / "config.json", target / "config.json")
            # Two versions of one crate share one index entry: link it once.
            relatives = sorted({f"{package['name']}-{package['version']}.crate"
                                if kind == "cache"
                                else f".cache/{index_entry(package['name'])}"
                                for package in packages})
            for relative in relatives:
                if (registry / relative).is_file():
                    link_or_copy(registry / relative, target / relative)
                    copied += 1
    return copied


def tree_bytes(root):
    return {path.relative_to(root).as_posix(): path.read_bytes()
            for path in sorted(root.rglob("*")) if path.is_file()}


def reproduce(output, target, work):
    """Build the packages twice and require identical bytes.

    The first build is `build` itself, into `output`. The second runs the
    `package.py` of a copy of this checkout at another path (under `work`),
    with another CARGO_HOME (also under `work`) and its own fresh target
    directory. It skips only the checks, which write nothing: `contracts.py
    check`, which the first build ran over the same sources, and each
    package's `verify`, which the first build ran on bytes the second must
    equal. (Both build root-workspace probes, which a second checkout would
    rebuild from nothing.) Every file of the two outputs, `packages.json` and
    the archives included, must be equal. After a match `work` and the first
    build's stage are removed; after a difference both are kept."""
    if work.exists():
        raise ValueError(f"work directory already exists: {work}")
    build(output, target)
    checkout = work / "second-checkout"
    for name, path in checkout_files(REPO).items():
        destination = checkout / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_bytes(path.read_bytes())
    env = os.environ.copy()
    home = work / "second-cargo-home"
    populate_cargo_home(cargo_home(env), home, ROOT / "Cargo.lock")
    env["CARGO_HOME"] = str(home)
    second = work / "second-packages"
    subprocess.run([sys.executable, str(checkout / "providers" / "package.py"), "build",
                    "--output", str(second), "--target-dir", str(work / "second-target"),
                    "--skip-checks"], check=True, env=env, stdout=subprocess.DEVNULL)
    first, again = tree_bytes(output), tree_bytes(second)
    differing = sorted(name for name in set(first) | set(again)
                       if first.get(name) != again.get(name))
    if differing:
        raise ValueError(f"package bytes depend on the checkout: {differing} differ between "
                         f"{output} and {second} (kept for inspection)")
    shutil.rmtree(work)
    # The first build's stage too (38 MB), so the target directory a check run
    # leaves is the release build alone, as before the stage existed (CI's
    # provider suite runs beside it); the next build writes the stage anew.
    shutil.rmtree(target / STAGE_DIRECTORY)
    print(f"reproduced {len(first)} files byte for byte from a second checkout path and "
          f"CARGO_HOME", file=sys.stderr)


def contracts_module():
    """`contracts.py`, loaded by path (the user-crate list and the user load
    path's name)."""
    spec = importlib.util.spec_from_file_location("qcore_provider_contracts", ROOT / "contracts.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def checkers(target, audit_bin=None):
    """Card OPENSSL-PROVIDER-PLUGIN: build every user crate's checker plugin,
    install each as the verified package its `quirin-plugin.json` bindings
    name (`<crate>/<package>`, a build product the crate ignores), and check
    the generated user load path against the installed packages: its views
    (`quirin-audit plugin views`, no write) and the user crates' locks
    (`quirin-audit pin --verify-contracts`). The package layout is the SDK's
    (`quirin_provider_plugin::package`): the executable and
    `verifier-plugin.json`, its embedded template with `package_digest` set
    to the executable's SHA-256."""
    contracts = contracts_module()
    env = os.environ.copy()
    env.update(CARGO_INCREMENTAL="0", SOURCE_DATE_EPOCH="0")
    env.pop("RUSTFLAGS", None)
    installed = []
    for name in contracts.user_load_path_packages(contracts.cargo_metadata(ROOT)):
        crate = ROOT / name
        manifest = tomllib.loads((crate / "Cargo.toml").read_text())
        binaries = [entry["name"] for entry in manifest.get("bin", [])
                    if entry["name"].endswith("-check")]
        bindings = json.loads((crate / "quirin-plugin.json").read_text())["checkers"]
        packages = sorted({binding["package"] for binding in bindings})
        if len(binaries) != 1 or len(packages) != 1:
            raise ValueError(f"{name}: expected one checker binary for one package, found "
                             f"{binaries} for {packages}")
        subprocess.run(["cargo", "build", "--manifest-path", str(ROOT / "Cargo.toml"),
                        "--locked", "--offline", "--release", "--target-dir", str(target),
                        "-p", name, "--bin", binaries[0]], check=True, env=env)
        exe_suffix = ".exe" if os.name == "nt" else ""
        executable = target / "release" / f"{binaries[0]}{exe_suffix}"
        data = regular_bytes(executable, "checker executable")
        template = embedded_template(data)
        if template["entrypoint"] != {"kind": "executable", "path": binaries[0]}:
            raise ValueError(f"{executable}: its template's entrypoint is not {binaries[0]}")
        package = crate / packages[0]
        if (not re.fullmatch(r"checkers/[a-z0-9_-]+", packages[0])
                or package.parent.is_symlink() or package.is_symlink()):
            raise ValueError(f"{name}: invalid checker package {packages[0]}")
        if package.exists():
            shutil.rmtree(package)
        package.mkdir(parents=True)
        install_executable(executable, package / binaries[0])
        template["package_digest"] = digest(package / binaries[0])
        (package / "verifier-plugin.json").write_text(json.dumps(template, indent=2) + "\n")
        # The installed executable's bytes are the digested ones and carry
        # the template the manifest restates.
        if regular_bytes(package / binaries[0], "installed checker") != data:
            raise ValueError(f"{package}: the installed executable differs from the build")
        installed.append({"crate": name, "package": str(package.relative_to(ROOT)),
                          "plugin_id": template["plugin_id"],
                          "executable_sha256": template["package_digest"]})
    if installed:
        if audit_bin is not None:
            audit = str(audit_bin)
        else:
            workspace = REPO / "Cargo.toml"
            audit = root_workspace_executable("bin", "quirin-audit", "user load path check", workspace)
        load_path = str(ROOT / contracts.USER_LOAD_PATH)
        for command in (["plugin", "views", "--load-path", load_path],
                        ["pin", "--verify-contracts", "--load-path", load_path]):
            completed = subprocess.run([audit, *command], capture_output=True, text=True)
            if completed.returncode != 0:
                raise ValueError(f"quirin-audit {' '.join(command[:2])} on {load_path} failed "
                                 f"(exit {completed.returncode}): {completed.stdout.strip()} "
                                 f"{completed.stderr.strip()}")
    print(json.dumps({"checkers": installed}, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    build_parser = sub.add_parser("build")
    build_parser.add_argument("--output", required=True, type=Path)
    build_parser.add_argument("--target-dir", type=Path, default=ROOT / "target" / "packaging")
    # `reproduce`'s second build only: no contracts.py check, no verify.
    build_parser.add_argument("--skip-checks", action="store_true",
                              help=argparse.SUPPRESS)
    reproduce_parser = sub.add_parser(
        "reproduce", help="build, then build again from a second checkout path and "
        "CARGO_HOME, and require byte-identical outputs")
    reproduce_parser.add_argument("--output", required=True, type=Path)
    reproduce_parser.add_argument("--target-dir", type=Path,
                                  default=ROOT / "target" / "packaging")
    reproduce_parser.add_argument("--work-dir", type=Path,
                                  help="the second checkout, CARGO_HOME, target and output "
                                  "(default: <output>.reproduce)")
    verify_parser = sub.add_parser("verify")
    verify_parser.add_argument("package", type=Path)
    verify_dir_parser = sub.add_parser(
        "verify-dir", help="verify a full built package directory and check it matches the "
        "current source tree (fail-closed)")
    verify_dir_parser.add_argument("directory", type=Path)
    sub.add_parser("inputs-hash", help="print the SHA-256 fingerprint of the current package inputs")
    ensure_parser = sub.add_parser(
        "ensure-shared", help="ensure a verified package directory exists under --cache-dir, "
        "building once under an exclusive lock if absent")
    ensure_parser.add_argument("--cache-dir", required=True, type=Path)
    ensure_parser.add_argument("--target-dir", type=Path,
                               default=ROOT / "target" / "conformance-artifacts")
    checkers_parser = sub.add_parser(
        "checkers", help="build and install the user crates' checker plugins, and check the "
        "user load path against them (card OPENSSL-PROVIDER-PLUGIN)")
    checkers_parser.add_argument("--target-dir", type=Path,
                                 default=ROOT / "target" / "checkers")
    checkers_parser.add_argument(
        "--audit-bin", type=Path,
        help="path to an already-built quirin-audit executable for user load-path checks")
    args = parser.parse_args()
    if args.command == "build":
        build(args.output.resolve(), args.target_dir.resolve(),
              checks=not args.skip_checks)
    elif args.command == "checkers":
        checkers(
            args.target_dir.resolve(),
            audit_bin=args.audit_bin.resolve() if args.audit_bin is not None else None,
        )
    elif args.command == "reproduce":
        output = args.output.resolve()
        work = (args.work_dir or output.with_name(output.name + ".reproduce")).resolve()
        reproduce(output, args.target_dir.resolve(), work)
    elif args.command == "verify-dir":
        print(json.dumps(verify_dir(args.directory.resolve()), indent=2))
    elif args.command == "inputs-hash":
        inputs_hash, _ = current_inputs_hash(REPO)
        print(inputs_hash)
    elif args.command == "ensure-shared":
        print(ensure_shared(args.cache_dir.resolve(), args.target_dir.resolve()))
    else:
        print(json.dumps(verify(args.package.resolve()), indent=2))


if __name__ == "__main__":
    main()
