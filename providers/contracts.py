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

"""Maintain the inventories for canonical provider-owned contracts, and the
published contract load path (card CONTRACT-INHERIT-ADOPTION).

Edit contracts in their provider crate, then run `sync`. `check` never writes.
Both also derive the extending checker catalog from Cargo's opt-in members
and per-crate settings emitted by `quirin-audit plugin sync --stdout`.
Both also maintain `contract-load-path.json`: one record per
`quirin-provider-*` and `qcore-provider-*` contract crate from `cargo
metadata` and the crate's `NAMESPACE` and `PUBLISHED` constants, with every
published module's SHA-256 pinned; and a provider inventory's `includes`
pins, resolved on that load path.
Each load-path crate record also carries its `resource_view` (card
W44-PROVIDER-RESOURCE-VIEW): the owned modules the resource-contract loader
accepts, which `quirin-audit --provider NAME` selects. `sync` generates it by
running the loader (`qcore-audit`'s example `provider_resource_views`,
built by `package.py`'s `root_workspace_executable`); `check` recomputes it
and refuses a view that declares a module the loader refuses or omits one it
accepts.
Card FQ-57 (W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED): every owned module in no
view is classified (`classify_view_refusals`), and `sync` and `check` refuse a
module claiming the resource vocabulary that the loader refuses, a module not
recorded in `resource-view-exclusions.json` as written for another checker's
vocabulary, and a stale record entry; no view changes.
Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS: each record also carries its
`bounds_view`, the owned modules the bounds contract v1 loader accepts (a
separate property vocabulary, never in a resource view), computed by the same
probe; the audit routes load every bounds view when the bounds property is
selected (`QCORE_BOUNDS_PROPERTY`), and `quirin-audit pin --bounds` pins them.
Card OUTER-CONTRACT: each record also carries its `outer_view`, the owned
modules the outer contract v1 loader accepts (disjoint from both other views),
computed by the same probe; the runtime projection loads every outer view
(`QCORE_OUTER_PROJECTION`), and `quirin-audit pin --outer` pins them.
Card CONTRACT-LOCKS: both also maintain each load-path crate's
`contract-inventory.lock` (per-file SHA-256, declarations with their
elaborated clause counts, inheritance edges as written, the premise manifest
and the three views), computed with the loaders' own parser by `qcore-contract`'s
example `contract_inventory`; the corpus tests read these locks
instead of literal tables, so a contract change is a reviewed lock diff.
The retired ``contract/qcore`` compatibility tree is refused so it cannot
silently become a second source of provider contracts again.
Card CONNECT-ADOPT-DECLARED-DEPENDENCIES (`linkage_contract_v1`, contract
spec C15.2): each record's `contract_dependencies` lists every link (`quant
#link NS::NAME;`, a bare name a module-level `#include NS::NAME as quant
#link;` imports) and every cross-crate `contract inherit NS::NAME;` of its
modules, with the identity a link never writes: the target crate's version
(`since`) and the target declaration's lock digest (`sha256`). `check` also
runs the linkage check (`check_linkage`): every reliance of
`linkage-reliances.json` is linked and every link is a recorded reliance,
every `resource_body_checked` declaration is recorded, and every frame of
another crate's function is recorded (`cx_reliance_is_linked`).
"""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
# Ownership is intentionally narrow: shared language/support policies stay in
# the providers/quirin-provider-*/contracts data crates. Fluent Bit's busy-state
# API is owned by its data crate, quirin-provider-fluent-bit.
OWNERS = {
    "qcore-provider-chunkio": ("chunkio",),
    "quirin-provider-cmetrics": ("cmetrics",),
    "quirin-provider-ctraces": ("ctraces",),
    "qcore-provider-libevent": ("monkey",),
    "qcore-provider-librdkafka": ("librdkafka",),
}


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def checkout_bytes(data, *, windows=None):
    """Apply the shared checkout-digest rule (`qcore_schemas::digest`):
    raw bytes on every host; only on Windows (`sys.platform == 'win32'`)
    remove each CR that immediately precedes an LF."""
    is_windows = (sys.platform == "win32") if windows is None else bool(windows)
    return data.replace(b"\r\n", b"\n") if is_windows else data


def canonical_lf_sha256(path, *, windows=None):
    """SHA-256 of checked-out text `path` under the shared checkout-digest
    rule: raw bytes on every host; only on Windows (`sys.platform == 'win32'`)
    is each CR immediately preceding LF removed."""
    return hashlib.sha256(checkout_bytes(path.read_bytes(), windows=windows)).hexdigest()


def owned(name, selectors):
    return any(name == selector or name.startswith(selector + "/")
               or (selector.endswith(".qcore") and name == selector[:-6] + ".qv")
               for selector in selectors)


def files(directory):
    if not directory.is_dir() or directory.is_symlink():
        raise ValueError(f"missing or symbolic-link contract directory: {directory}")
    result = {}
    stems = {}
    for path in sorted(directory.rglob("*")):
        if path.is_symlink():
            raise ValueError(f"symbolic link in contract inventory: {path}")
        if path.is_file():
            name = path.relative_to(directory).as_posix()
            if path.suffix not in (".qcore", ".qv") or not re.fullmatch(r"[a-z0-9_/-]+\.(?:qcore|qv)", name):
                raise ValueError(f"unexpected contract asset: {path}")
            stem = name.removesuffix(path.suffix)
            if stem in stems:
                raise ValueError(f"ambiguous contract asset stem: {directory}/{stems[stem]} and {path}")
            stems[stem] = name
            result[name] = path
    if not result:
        raise ValueError(f"empty provider contract inventory: {directory}")
    return result


# Card CONTRACT-INHERIT-ADOPTION: the published contract load path, generated
# from Cargo metadata and each contract crate's recorded constants, and read by
# core consumers as data (`qcore_contract::load_path_manifest`).
LOAD_PATH = "contract-load-path.json"
# Card CONTRACT-INHERIT-QCORE-PROVIDER-NAMING (the user's option B): exactly
# two package-name prefixes, `qcore_contract::contract_inclusion::
# CONTRACT_CRATE_PREFIXES`. The namespace is always derived from the package
# name; there is no freely recorded namespace.
CONTRACT_CRATE_PREFIXES = ("quirin-provider-", "qcore-provider-")
# Workspace packages that carry an admitted prefix but own no contracts: the
# conformance harness (`providers/conformance`) is a test crate, not a
# contract crate, and (card W45-USER-CONTRACT-PLUGINS) the SDK for user
# contract crates and checker plugins (`providers/quirin-provider-plugin`)
# carries no production contract. Listed by name, and checked to own no
# contracts.
NON_CONTRACT_PACKAGES = ("qcore-provider-conformance", "quirin-provider-plugin")
# Only explicitly marked members of the reviewed Cargo workspace belong to
# the repository's checker catalog. External crates use their own SDK manifest.
PROVIDER_SETTINGS = "quirin-provider-settings.json"
USER_LOAD_PATH = "user-crates-load-path.json"
NAMESPACE_CONST = re.compile(r'^pub const NAMESPACE: &str = "([a-z_][a-z0-9_]*)";$', re.M)
PUBLISHED_CONST = re.compile(r'^pub const PUBLISHED: &\[&str\] = &\[([^\]]*)\];$', re.M)
STRING_LITERAL = re.compile(r'\s*"([a-z0-9_/-]+\.(?:qcore|qv))"\s*')


def cargo_metadata(root):
    """`cargo metadata --no-deps` for the providers workspace: every workspace
    package with its version and its declared dependencies."""
    command = ["cargo", "metadata", "--manifest-path", str(Path(root) / "Cargo.toml"),
               "--format-version", "1", "--no-deps", "--offline", "--locked"]
    completed = subprocess.run(command, check=True, capture_output=True, text=True)
    return json.loads(completed.stdout)


def user_load_path_packages(metadata):
    """A missing declaration or plugin file must never demote a checked
    provider into the shipped contract set, where no checker would run."""
    users = []
    for package in metadata["packages"]:
        name = package["name"]
        directory = Path(package["manifest_path"]).parent
        mode = (package.get("metadata") or {}).get("quirin", {}).get("load-path")
        plugin = directory / "quirin-plugin.json"
        uses_sdk = any(d["name"] == "quirin-provider-plugin" and d.get("kind") is None
                       for d in package["dependencies"])
        if (mode is None and not plugin.exists() and not plugin.is_symlink()
                and not (directory / PROVIDER_SETTINGS).exists()):
            continue
        if (mode != "user" or not name.startswith("quirin-provider-")
                or name in NON_CONTRACT_PACKAGES or not uses_sdk
                or plugin.is_symlink() or not plugin.is_file()):
            raise ValueError(f"{name}: checker providers need package.metadata.quirin.load-path "
                             '= "user", the SDK and a regular quirin-plugin.json')
        users.append(name)
    if len(set(users)) != len(users):
        raise ValueError("duplicate user provider name")
    return sorted(users)


def derive_namespace(name):
    """The namespace a contract crate's package name derives: the name without
    its admitted prefix, `-` read as `_`, identifier-shaped. None otherwise
    (the Rust `derive_contract_namespace`)."""
    for prefix in CONTRACT_CRATE_PREFIXES:
        if name.startswith(prefix):
            namespace = name[len(prefix):].replace("-", "_")
            return namespace if re.fullmatch(r"[a-z_][a-z0-9_]*", namespace) else None
    return None


def constants_source(package):
    """The Rust source that records a crate's constants: its library root, or
    for an executable crate (no library target) its one binary root."""
    targets = package.get("targets", [])
    libs = [t for t in targets if "lib" in t.get("kind", [])]
    bins = [t for t in targets if "bin" in t.get("kind", [])]
    chosen = libs if libs else bins
    if len(chosen) != 1:
        raise ValueError(f"{package['name']}: expected one library or one binary target")
    return Path(chosen[0]["src_path"])


def recorded_constants(lib):
    """The `NAMESPACE` and `PUBLISHED` constants a contract crate records beside
    `CONTRACTS`. Exactly one of each, in the one admitted spelling; anything
    else is refused, never guessed."""
    text = lib.read_text()
    namespaces = NAMESPACE_CONST.findall(text)
    published = PUBLISHED_CONST.findall(text)
    if len(namespaces) != 1 or len(published) != 1:
        raise ValueError(f"{lib}: expected one NAMESPACE and one PUBLISHED constant")
    items = [item for item in published[0].split(",") if item.strip()]
    modules = []
    for item in items:
        match = STRING_LITERAL.fullmatch(item)
        if match is None:
            raise ValueError(f"{lib}: malformed PUBLISHED entry {item!r}")
        modules.append(match.group(1))
    if modules != sorted(set(modules)):
        raise ValueError(f"{lib}: PUBLISHED must be sorted and unique")
    return namespaces[0], modules


def load_path_manifest(root=ROOT, metadata=None):
    """The load-path manifest: one record per `quirin-provider-*` and
    `qcore-provider-*` workspace contract crate (card
    CONTRACT-INHERIT-QCORE-PROVIDER-NAMING). Name, version and dependencies
    come from Cargo metadata; a dependency counts only when it is a normal (not
    dev or build) dependency on another load-path crate. Namespace and
    published list come from the crate's constants (its `src/lib.rs`, or an
    executable crate's `src/main.rs`); the namespace must be the derived one,
    and no two crates may derive one namespace. Every published module's
    SHA-256 is pinned."""
    root = Path(root)
    metadata = cargo_metadata(root) if metadata is None else metadata
    packages = {package["name"]: package for package in metadata["packages"]}
    for name in NON_CONTRACT_PACKAGES:
        package = packages.get(name)
        if package is not None and (Path(package["manifest_path"]).resolve().parent
                                    / "contracts").exists():
            raise ValueError(f"{name} is listed as owning no contracts but has a contracts/ tree")
    users = user_load_path_packages(metadata)
    names = sorted(name for name in packages
                   if name.startswith(CONTRACT_CRATE_PREFIXES) and name not in NON_CONTRACT_PACKAGES
                   and name not in users)
    if not names:
        raise ValueError("no contract crate on the load path")
    crates = []
    owners = {}
    source_paths = {}
    for name in names:
        package = packages[name]
        directory = Path(package["manifest_path"]).resolve().parent
        if directory != (root / name).resolve():
            raise ValueError(f"contract crate {name} is not at providers/{name}")
        source = constants_source(package).resolve()
        if source.parent != directory / "src":
            raise ValueError(f"{name}: constants source {source} is not under src/")
        namespace, published = recorded_constants(source)
        derived = derive_namespace(name)
        if derived is None:
            raise ValueError(f"{name}: the package name derives no identifier-shaped namespace")
        if derived in owners:
            raise ValueError(f"{name}: namespace {derived!r} is also derived by {owners[derived]}")
        owners[derived] = name
        if namespace != derived:
            raise ValueError(f"{name}: recorded namespace {namespace!r} is not the derived {derived!r}")
        modules = files(directory / "contracts")
        source_paths.update({f"{name}/{module}": path for module, path in modules.items()})
        missing = [module for module in published if module not in modules]
        if missing:
            raise ValueError(f"{name}: publishes modules it does not own: {missing}")
        uses_sdk = any(
            d["name"] == "quirin-provider-plugin" and d.get("kind") is None
            for d in package["dependencies"]
        )
        if not uses_sdk:
            raise ValueError(
                f"{name}: every provider crate must depend on quirin-provider-plugin"
            )
        dependencies = sorted({dependency["name"] for dependency in package["dependencies"]
                               if dependency["name"] in names and dependency.get("kind") is None})
        record = {
            "name": name,
            "namespace": namespace,
            "version": package["version"],
            "contracts": f"{name}/contracts",
            "dependencies": dependencies,
            "modules": sorted(modules),
            "published": {module: canonical_lf_sha256(modules[module]) for module in published},
        }
        crates.append(record)
    package_module().validate_source_modes(source_paths)
    # Card CONNECT-ADOPT-DECLARED-DEPENDENCIES: the links and cross-crate
    # inherit directives, once every crate's namespace and version is known.
    by_namespace = {record["namespace"]: record for record in crates}
    for record in crates:
        modules = files(root / record["name"] / "contracts")
        declared = contract_dependencies(record["name"], record["namespace"], modules,
                                         by_namespace, root)
        if declared:
            record["contract_dependencies"] = declared
    return {"schema_version": 1, "crates": crates}


# Card CONNECT-ADOPT-DECLARED-DEPENDENCIES (`linkage_contract_v1`, contract
# spec C15.2, grammar G05l): a declaration's links and cross-crate inherit
# directives. This lexical reading writes the load path's
# `contract_dependencies` entry with each target's recorded identity; the Rust
# manifest reader (`qcore_contract::load_path_manifest`) rereads every module
# with the loader's own reader (`contract_dependency::scan_module`) and refuses
# an entry that differs (`QI014`), so the two never disagree silently.
LINKAGE_VOCABULARY = "linkage_contract_v1"
_IMPORT = re.compile(r"#\s*include\s+([a-z][a-z0-9_]*)\s*::\s*([A-Za-z_]\w*)\s+as\s+quant\s*#\s*link\s*;")
_LINK = re.compile(r"\bquant\s*#\s*link\s+(?:([a-z][a-z0-9_]*)\s*::\s*)?([A-Za-z_]\w*)\s*;")
_INHERIT = re.compile(r"\bcontract\s+inherit\s+([A-Za-z_]\w*)\s*::\s*([A-Za-z_]\w*)\s*;")
_RETIRED = re.compile(r"\bresource_contract_dependency\s*\(")


def _version(text):
    parts = [int(part) for part in text.split(".")]
    if len(parts) == 2:
        parts.append(0)
    if len(parts) != 3:
        raise ValueError(f"`{text}` is not a version (MAJOR.MINOR[.PATCH])")
    return {"major": parts[0], "minor": parts[1], "patch": parts[2]}


def _strip_comments(text):
    return re.sub(r"/\*.*?\*/", " ", re.sub(r"//[^\n]*", "", text), flags=re.S)


def platform_label(scope):
    """The spelling of a lock entry's `platform_scope`
    (`qcore_schemas::contract::PlatformScope::label`)."""
    platforms = "|".join(scope["platforms"])
    return f"not {platforms}" if scope.get("negated") else platforms


def lock_digest(root, crate, function):
    """The reviewed identity `crate`'s `contracts.lock` records for `function`:
    its declaration's digest, or, where `[[quant #platform ...]]` declarations
    stand beside each other, the SHA-256 of every `LABEL DIGEST` line in key
    order (`qcore_contract::contract_revision::target_identity`)."""
    lock = Path(root) / crate / "contracts.lock"
    if not lock.is_file():
        return None
    document = json.loads(lock.read_text())
    # Rust's key order: the platforms in declaration order of
    # `ContractPlatform`, then the polarity; no scope sorts first.
    order = ["nt", "linux", "darwin", "free_bsd", "lp64", "llp64"]
    found = []
    for kind in ("pinned", "flexible", "tip"):
        for entry in document.get(kind) or []:
            if entry["function"] == function:
                scope = entry.get("platform_scope")
                key = ([], False) if scope is None else (
                    [order.index(p) for p in scope["platforms"]], bool(scope.get("negated")))
                label = function if scope is None else f"{function} [{platform_label(scope)}]"
                found.append((key, label, entry["contract_sha256"]))
    if len(found) < 2:
        return found[0][2] if found else None
    text = "".join(f"{label} {digest}\n" for _, label, digest in sorted(found))
    return hashlib.sha256(text.encode()).hexdigest()


def module_links(text):
    """The links and qualified inherit directives of one module's text, as
    `(function, namespace, target, form)` in text order (the reading of
    `qcore_contract::contract_dependency::scan_module`)."""
    stripped = _strip_comments(text)
    if _RETIRED.search(stripped):
        raise ValueError("QL005: the written form `resource_contract_dependency(...)` is retired; "
                         "state `requires linkage_contract_v1;` and `quant #link NS::NAME;`")
    imports = {}
    for match in _IMPORT.finditer(stripped):
        if match.group(2) in imports:
            raise ValueError(f"QL006: `{match.group(2)}` is imported for linking twice")
        imports[match.group(2)] = match.group(1)
    body = _IMPORT.sub(lambda m: " " * len(m.group(0)), stripped)
    declarations = [(match.start(), match.group(1)) for match in
                    re.finditer(r"\bextern\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)", body)]
    found = []
    used = set()
    for match in list(_LINK.finditer(body)) + list(_INHERIT.finditer(body)):
        owners = [function for start, function in declarations if start < match.start()]
        if not owners:
            raise ValueError("QL003: a link outside a declaration")
        if match.re is _LINK:
            namespace, target = match.group(1), match.group(2)
            if namespace is None:
                if target not in imports:
                    raise ValueError(f"QL003: `quant #link {target};` names no crate")
                namespace = imports[target]
                used.add(target)
            found.append((match.start(), owners[-1], namespace, target, "link"))
        else:
            found.append((match.start(), owners[-1], match.group(1), match.group(2), "inherit"))
    unused = sorted(set(imports) - used)
    if unused:
        raise ValueError(f"QL006: link imports used by no link: {unused}")
    return [entry[1:] for entry in sorted(found)]


def contract_dependencies(name, namespace, modules, by_namespace, root):
    """Every link and cross-crate inherit directive of a crate's modules
    (`{module: path}`), in module then text order, each with its target's
    recorded identity, as the load path records them."""
    entries = []
    names_file = Path(root) / "quirin-provider-libc" / "libc-names.txt"
    libc_names = ({line.strip() for line in names_file.read_text().splitlines()
                   if line.strip() and not line.lstrip().startswith("#")}
                  if names_file.is_file() else set())
    for module in sorted(modules):
        for function, target_namespace, target, form in module_links(Path(modules[module]).read_text()):
            if form == "inherit" and target_namespace == namespace:
                continue
            if target in libc_names and target_namespace != "libc":
                raise ValueError(f"QL008: {name}/{module}: `{target_namespace}::{target}` is a "
                                 "libc/POSIX name, owned by quirin-provider-libc "
                                 "(cx_refuse_libc_target_elsewhere)")
            owner = by_namespace.get(target_namespace)
            if owner is None:
                raise ValueError(f"QL007: {name}/{module}: `{target_namespace}::{target}`: no "
                                 "load-path crate derives the namespace")
            digest = lock_digest(root, owner["name"], target)
            if digest is None and form == "link":
                raise ValueError(f"QL007: {name}/{module}: `{target_namespace}::{target}`: "
                                 f"{owner['name']}'s lock records no such declaration")
            entry = {"dependent_crate": name, "dependent": function, "module": module,
                     "target_crate": owner["name"], "target_namespace": target_namespace,
                     "target_function": target, "since": _version(owner["version"])}
            # An inherit directive whose parent no lock records (an unreviewed
            # crate) carries its version alone; the resolver holds it Pending,
            # since an unrecorded digest matches nothing.
            if digest is not None:
                entry["sha256"] = digest
            entry.update({"form": form, "vocabulary": LINKAGE_VOCABULARY})
            entries.append(entry)
    return entries


LINKAGE_RELIANCES = "linkage-reliances.json"
_FRAME = re.compile(r"\bquant\s+cell\s+([A-Za-z_]\w*)\s*:\s*[A-Za-z_]\w*\s*\|->\s*#\s*untouched\s*;")


def check_linkage(root, load_path):
    """Card CONNECT-ADOPT-DECLARED-DEPENDENCIES: the linkage check
    (`cx_reliance_is_linked`, `cx_unlinked_reliance_fails_the_check`). The
    reviewed record `linkage-reliances.json` lists every cross-crate reliance
    a `Safe` or `Unsafe` can rest on that no contract text states by itself
    (a body-checked specification's callees, a frame of another crate's
    function). Fail-closed: every `resource_body_checked` declaration and
    every frame naming a function another crate declares must be recorded,
    every recorded reliance must be linked, and every link must be a recorded
    reliance (an inherit directive is its own link). Returns the counts."""
    root = Path(root)
    record = json.loads((root / LINKAGE_RELIANCES).read_text())
    if record.get("schema") != "quirin-linkage-reliances/1":
        raise ValueError(f"{LINKAGE_RELIANCES}: unsupported schema")
    recorded = {}
    for entry in record["declarations"]:
        key = (entry["crate"], entry["function"])
        if key in recorded:
            raise ValueError(f"{LINKAGE_RELIANCES}: {key} recorded twice")
        if not entry.get("reading"):
            raise ValueError(f"{LINKAGE_RELIANCES}: {key} states no reading")
        recorded[key] = entry
    by_namespace = {c["namespace"]: c["name"] for c in load_path["crates"]}
    declared_by = {}
    body_checked = set()
    frames = {}
    for crate in load_path["crates"]:
        for module, path in files(root / crate["contracts"]).items():
            text = _strip_comments(Path(path).read_text())
            starts = [(m.start(), m.group(1)) for m in
                      re.finditer(r"\bextern\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)", text)]
            for index, (start, function) in enumerate(starts):
                end = starts[index + 1][0] if index + 1 < len(starts) else len(text)
                block = text[start:end]
                declared_by.setdefault(function, set()).add(crate["name"])
                if re.search(r"\brequires\s+resource_body_checked\s*;", block):
                    body_checked.add((crate["name"], function))
                for callee in _FRAME.findall(block):
                    frames.setdefault((crate["name"], function), set()).add(callee)
    failures = []
    for key in sorted(body_checked):
        if key not in recorded:
            failures.append(f"{key[0]}:{key[1]} is resource_body_checked and not in "
                            f"{LINKAGE_RELIANCES} (record its callees' crates)")
    for key, callees in sorted(frames.items()):
        foreign = sorted(c for c in callees if key[0] not in declared_by.get(c, {key[0]}))
        if foreign and key not in recorded:
            failures.append(f"{key[0]}:{key[1]} frames {foreign}, declared by another crate, "
                            f"and is not in {LINKAGE_RELIANCES}")
    links = {}
    for crate in load_path["crates"]:
        for dependency in crate.get("contract_dependencies", []):
            if dependency["form"] == "link":
                links.setdefault((crate["name"], dependency["dependent"]), set()).add(
                    f"{dependency['target_namespace']}::{dependency['target_function']}")
    for key in sorted(set(recorded) | set(links)):
        required = set(recorded.get(key, {}).get("targets", []))
        for target in required:
            namespace = target.split("::", 1)[0]
            if by_namespace.get(namespace) == key[0]:
                failures.append(f"{key[0]}:{key[1]} records a same-crate reliance {target}")
        stated = links.get(key, set())
        if required - stated:
            failures.append(f"{key[0]}:{key[1]} relies on {sorted(required - stated)} "
                            "without linking it (cx_reliance_is_linked)")
        if stated - required:
            failures.append(f"{key[0]}:{key[1]} links {sorted(stated - required)}, which "
                            f"{LINKAGE_RELIANCES} records as no reliance")
    if failures:
        raise ValueError("linkage check: " + "; ".join(failures))
    return {"recorded": len(recorded), "linked_declarations": len(links),
            "links": sum(len(v) for v in links.values()),
            "inherit_links": sum(1 for c in load_path["crates"]
                                 for d in c.get("contract_dependencies", [])
                                 if d["form"] == "inherit")}


# Card CONNECT-LIBC-EFFECT-CLAIMS (user decision of 2026-11-27, "Option A";
# rule 10j). A declared task/defer effect of a callee is a fact about that
# callee at every call site, so it belongs to the callee's owner: the effect of
# a libc callee to quirin-provider-libc (`libc/callee_effects.qv`). A call-site
# observation (`path_calls`, `path_call_sequences`: the calls of the observing
# body) names a libc function only as one of that body's calls and stays with
# the observing crate. Formulas of the CX block (qcore_schemas::connect::FORMULAS,
# Lean QCore.MeasureConnect): `cx_refuse_libc_effect_elsewhere`,
# `cx_refuse_foreign_effect_in_libc`, `cx_effect_refused_is_a_misplaced_effect`,
# `cx_libc_owner_effect_accepted`, `cx_observation_accepted`,
# `cx_effect_refusal_fails_the_check` and `cx_failed_effect_check_has_a_refusal`.
_EFFECT_CALLEE = re.compile(r'\bcallee\s*==\s*"([A-Za-z_]\w*)"')
_EFFECT_FACT = re.compile(r"\b(?:task_spawn|defer)\s*==")


def check_libc_effects(root, crates):
    """The callee-effect ownership check (QL010). `crates` are load-path
    records (`name`, `contracts`) of the shipped and user load paths. A
    declaration stating a `task_spawn` or `defer` fact for a `callee` that is a
    libc/POSIX name (`quirin-provider-libc/libc-names.txt`) is refused in any
    crate but quirin-provider-libc (`cx_refuse_libc_effect_elsewhere`); one in
    quirin-provider-libc whose callee is no libc name is refused as well (it
    belongs to that callee's owner). Anything else, observations included, is
    not this check's (`cx_observation_accepted`). Fail-closed: a missing names
    list refuses. Returns the counts."""
    root = Path(root)
    names_file = root / "quirin-provider-libc" / "libc-names.txt"
    if not names_file.is_file():
        raise ValueError(f"QL010: {names_file} is missing; the callee-effect check cannot run")
    libc_names = {line.strip() for line in names_file.read_text().splitlines()
                  if line.strip() and not line.lstrip().startswith("#")}
    failures = []
    owned = 0
    for crate in crates:
        for module, path in files(root / crate["contracts"]).items():
            for function, block in declaration_blocks(Path(path).read_text()):
                if not _EFFECT_FACT.search(block):
                    continue
                for callee in _EFFECT_CALLEE.findall(block):
                    libc = callee in libc_names
                    if libc and crate["name"] != "quirin-provider-libc":
                        failures.append(
                            f"QL010: {crate['name']}/{module}: `{function}` declares the task/defer "
                            f"effect of libc callee `{callee}`, owned by quirin-provider-libc "
                            "(cx_refuse_libc_effect_elsewhere)")
                    elif not libc and crate["name"] == "quirin-provider-libc":
                        failures.append(
                            f"QL010: quirin-provider-libc/{module}: `{function}` declares the "
                            f"task/defer effect of `{callee}`, which is no libc name")
                    elif libc:
                        owned += 1
    if failures:
        raise ValueError("callee-effect check: " + "; ".join(failures))
    return {"libc_effect_declarations": owned}


def declared_functions(text):
    """The `extern fn NAME` declarations of a module, comments removed (the
    lexical reading of `qcore_audit::user_plugins::declared_functions`)."""
    stripped = re.sub(r"/\*.*?\*/", " ", re.sub(r"//[^\n]*", "", text), flags=re.S)
    return re.findall(r"\bextern\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)", stripped)


def declaration_blocks(text):
    """Each `extern fn` declaration's text, comments removed.

    `alias extern fn NAME = TARGET;` declarations inherit their target's
    contract block so downstream checks (callee-effect, version range) see the
    same body without regex-bleeding across `;`."""
    stripped = re.sub(r"/\*.*?\*/", " ", re.sub(r"//[^\n]*", "", text), flags=re.S)
    alias_re = re.compile(
        r"\balias\s+extern\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)\s*=\s*([A-Za-z_][A-Za-z0-9_]*)\s*;"
    )
    aliases = alias_re.findall(stripped)
    without_aliases = alias_re.sub("", stripped)
    blocks = re.findall(r"\bextern\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)(.*?)\};", without_aliases, re.S)
    by_name = {name: block for name, block in blocks}
    for alias_name, target_name in aliases:
        if target_name in by_name:
            blocks.append((alias_name, by_name[target_name]))
    return blocks


def write_manifest(path, document, complete=None):
    """Publish only complete JSON. Keep the probe beside the destination
    so all relative contract paths resolve exactly as they do after install."""
    if path.is_symlink():
        raise ValueError(f"symbolic-link manifest: {path}")
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=f".{path.name}.",
                                     suffix=".json", delete=False) as handle:
        candidate = Path(handle.name)
    try:
        def render():
            candidate.write_text(json.dumps(document, indent=2, ensure_ascii=False) + "\n",
                                 encoding="utf-8", newline="\n")
        render()
        if complete is not None:
            document = complete(candidate)
            render()
        if not path.exists() or path.read_bytes() != candidate.read_bytes():
            candidate.chmod(path.stat().st_mode & 0o777 if path.exists() else 0o644)
            candidate.replace(path)
    finally:
        candidate.unlink(missing_ok=True)
    return document


def maintain_user_load_path(root=ROOT, sync=False, metadata=None, render=None):
    """Render the checker catalog from reviewed Cargo members, without
    installing or executing any checker. Keep paths relative to each owner."""
    root = Path(root)
    metadata = cargo_metadata(root) if metadata is None else metadata
    packages = {package["name"]: package for package in metadata["packages"]}
    present = user_load_path_packages(metadata)
    if not present:
        raise ValueError("empty repository checker catalog")
    if render is None:
        audit = package_module().root_workspace_executable(
            "bin", "quirin-audit", "provider settings", root.resolve().parent / "Cargo.toml")

        def render(directory):
            command = [audit, "plugin", "sync", "--crate-dir", str(directory),
                       "--provider-class", "repository_provider", "--stdout"]
            return json.loads(subprocess.check_output(command))

    load_path_file = root / USER_LOAD_PATH
    if load_path_file.is_symlink():
        raise ValueError(f"symbolic-link user load path: {load_path_file}")
    # An explicit override always requires review. Never drop one on refresh.
    if load_path_file.exists() and json.loads(load_path_file.read_text()).get("overrides", []):
        raise ValueError(f"{load_path_file} must override nothing")
    settings = {}
    rows = []
    records = []
    owners = {}
    for package in packages.values():
        name = package["name"]
        if name in NON_CONTRACT_PACKAGES or not name.startswith(CONTRACT_CRATE_PREFIXES):
            continue
        namespace = derive_namespace(name)
        if not namespace or namespace in owners:
            raise ValueError(f"{name}: invalid or duplicate namespace {namespace}")
        owners[namespace] = package
    for name in present:
        package = packages[name]
        directory = Path(package["manifest_path"]).resolve().parent
        if directory != (root / name).resolve():
            raise ValueError(f"user crate {name} is not at providers/{name}")
        modules = files(directory / "contracts")
        manifest = json.loads((directory / "quirin-plugin.json").read_text())
        if manifest.get("schema_version") != 1:
            raise ValueError(f"{name}: quirin-plugin.json schema is not 1")
        if not manifest.get("checkers"):
            raise ValueError(f"{name}: missing checker bindings")
        if manifest.get("overrides", []) != []:
            raise ValueError(f"{name}: repository checker providers must override nothing")
        bound = set()
        for binding in manifest.get("checkers", []):
            if not re.fullmatch(r"checkers/[a-z0-9_-]+", binding["package"]):
                raise ValueError(f"{name}: invalid checker package {binding['package']}")
            if binding["module"] not in modules:
                raise ValueError(f"{name}: a checker binds {binding['module']}, which it does not own")
            module_functions = set(declared_functions(modules[binding["module"]].read_text()))
            if not set(binding["functions"]) <= module_functions:
                raise ValueError(f"{name}: a checker of {binding['module']} binds functions it does "
                                 "not declare")
            if not binding["functions"] or binding["functions"] != sorted(set(binding["functions"])):
                raise ValueError(f"{name}: checker functions must be nonempty, sorted and unique")
            bound.update((binding["module"], fn) for fn in binding["functions"])
        declared_names = set()
        unbound = []
        ranged = (directory / "library-versions.json").is_file()
        for module, path in modules.items():
            for function, body in declaration_blocks(path.read_text()):
                declared_names.add(function)
                if (module, function) not in bound:
                    unbound.append(f"{module}:{function}")
                if ranged and "resource_library_version(" not in body:
                    raise ValueError(f"{name}:{module}: `{function}` states no library version "
                                     "range, but the crate declares a version source")
        if unbound:
            raise ValueError(f"{name}: declarations no checker binds would apply unchecked: {unbound}")
        if not (directory / "contracts.lock").is_file():
            raise ValueError(f"{name}: no contracts.lock; run `quirin-audit pin --load-path "
                             f"providers/{USER_LOAD_PATH}` after review")
        path = directory / PROVIDER_SETTINGS
        if path.is_symlink():
            raise ValueError(f"symbolic-link provider settings: {path}")
        if path.exists() and json.loads(path.read_text()).get("overrides", []):
            raise ValueError(f"{path} must override nothing")
        doc = render(directory)
        record = doc["crate"]
        if (doc.get("schema_version") != 1 or doc.get("provider_class") != "repository_provider"
                or doc.get("checkers") != manifest["checkers"] or doc.get("overrides") != []
                or record.get("name") != name or record.get("namespace") != derive_namespace(name)
                or record.get("contracts") != "contracts" or record.get("version") != package["version"]
                or record.get("modules") != sorted(modules)):
            raise ValueError(f"{name}: provider settings disagree with the crate")
        links = contract_dependencies(name, record["namespace"], modules, owners, root)
        if links:
            record["contract_dependencies"] = links
        else:
            record.pop("contract_dependencies", None)
        settings[f"{name}/{PROVIDER_SETTINGS}"] = doc
        records.append({**record, "contracts": f"{name}/contracts"})
        rows.append({"crate": name, "modules": len(modules), "declarations": len(declared_names),
                     "checker_bindings": len(manifest["checkers"]),
                     "resource_view": len(record[RESOURCE_VIEW])})
    catalog = {"schema_version": 1, "extends": LOAD_PATH, "includes": list(settings),
               "crates": [], "overrides": [], "checkers": []}
    # Collect and validate all candidates first. Publish the index last.
    outputs = {root / k: v for k, v in settings.items()}
    outputs[load_path_file] = catalog
    for path, document in outputs.items():
        if sync:
            write_manifest(path, document)
        elif not path.is_file() or json.loads(path.read_text()) != document:
            raise ValueError(f"stale checker catalog or settings: {path}; "
                             "run `python3 providers/contracts.py sync`")
    return rows, records


def package_module():
    """`package.py`, loaded by path, so pins are computed with the verifier's
    own directive scanner."""
    spec = importlib.util.spec_from_file_location("qcore_provider_package", ROOT / "package.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def include_pins(contracts, load_path, root=ROOT):
    """The `includes` pins of a provider inventory: every module its contracts
    reach through `#include "crate:module";`, transitively, resolved on the
    load path (crate, crate version, module, SHA-256). Empty when nothing is
    included. A target that is not a published module of a load-path crate is
    refused here, before any package is built."""
    contract_include_targets = package_module().contract_include_targets
    crates = {record["name"]: record for record in load_path["crates"]}
    pending = []
    for name, path in contracts.items():
        pending.extend(contract_include_targets(path.read_text(), name))
    pins = {}
    while pending:
        key = pending.pop()
        if key in pins:
            continue
        crate, module = key.split(":", 1)
        record = crates.get(crate)
        if record is None or module not in record["published"]:
            raise ValueError(f"#include \"{key}\" is not a published load-path module")
        path = Path(root) / record["contracts"] / module
        pins[key] = {"crate": crate, "version": record["version"], "module": module,
                     "sha256": canonical_lf_sha256(path)}
        pending.extend(contract_include_targets(path.read_text(), key))
    return dict(sorted(pins.items()))


# Card W44-PROVIDER-RESOURCE-VIEW: each crate's resource view is what the
# resource-contract loader itself accepts, so it is computed by the loader and
# never listed by hand. The probe is `quirin-audit`'s own selection and
# loader (`qcore_audit::providers::probe_resource_views`), built from the
# repository workspace that contains this providers workspace.
RESOURCE_VIEW = "resource_view"
# Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS: the bounds loader's view, from the
# same probe run.
BOUNDS_VIEW = "bounds_view"
# Card OUTER-CONTRACT: the outer contract loader's view, from the same probe.
OUTER_VIEW = "outer_view"


# Card FQ-57 (W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED): the probe's refusal
# text for each owned module the resource loader refuses, used only to name
# the defect when `classify_view_refusals` refuses a module.
REFUSED = "refused"


def loader_resource_views(root, load_path_file):
    """The loaders' views of every crate on `load_path_file`: `{crate:
    {"resource_view": [module, ...], "bounds_view": [module, ...],
    "outer_view": [module, ...]}}`, sorted owned modules (card
    CHUNKIO-META-LEN-BOUNDS-CONTRACTS added the bounds view, card OUTER-CONTRACT
    the outer view). Runs the probe example in the repository workspace; any failure of
    the probe is an error, never an empty view."""
    workspace = Path(root).resolve().parent / "Cargo.toml"
    command = [package_module().root_workspace_executable(
                   "example", "provider_resource_views", "resource view probe", workspace),
               str(Path(load_path_file).resolve())]
    completed = subprocess.run(command, capture_output=True, text=True)
    if completed.returncode != 0:
        raise ValueError(f"resource view probe failed (exit {completed.returncode}): "
                         f"{completed.stderr.strip()}")
    probe = json.loads(completed.stdout)
    return {name: {RESOURCE_VIEW: record[RESOURCE_VIEW], BOUNDS_VIEW: record[BOUNDS_VIEW],
                   OUTER_VIEW: record[OUTER_VIEW], REFUSED: record[REFUSED]}
            for name, record in probe["crates"].items()}


def split_views(value):
    """A probe value: `{"resource_view": [...], "bounds_view": [...],
    "outer_view": [...]}`, or a bare list, which is a resource view beside
    empty bounds and outer views (the form of a stand-in loader that knows no
    other vocabulary); a value without `outer_view` has an empty one."""
    if isinstance(value, list):
        return value, [], []
    return value[RESOURCE_VIEW], value[BOUNDS_VIEW], value.get(OUTER_VIEW, [])


# Card W45-CONTRACT-REVISION-MODE: every crate with a resource view keeps a
# generated `contracts.lock` beside its Cargo.toml. `quirin-audit pin
# --verify-contracts` (no source needed) checks that each lock lists exactly
# the crate's current declarations, revision modes and contract-text digests;
# the source identities themselves are compared at audit time.
LOCK_FILE = "contracts.lock"
PACKAGE_LOCK_FILES = ("contracts.lock", "contract-inventory.lock")


def lock_pins(provider):
    """The `locks` pins of a provider inventory (card W45-REVISION-LOCK-NOT-PACKAGED):
    the checkout SHA-256 of each lock file (`contracts.lock`, `contract-inventory.lock`)
    present beside the provider crate's Cargo.toml. Refuses symbolic links."""
    provider = Path(provider)
    pins = {}
    for name in sorted(PACKAGE_LOCK_FILES):
        path = provider / name
        if path.is_symlink():
            raise ValueError(f"symbolic-link contract lock: {path}")
        if path.is_file():
            pins[name] = canonical_lf_sha256(path)
    return pins


def verify_locks(root, load_path_file):
    """Run `quirin-audit pin --verify-contracts` over the load path and
    return its report lines. Any failure of the probe, or a stale or missing
    lock, is an error naming the command that regenerates the locks."""
    workspace = Path(root).resolve().parent / "Cargo.toml"
    command = [package_module().root_workspace_executable(
                   "bin", "quirin-audit", "contract lock probe", workspace),
               "pin", "--verify-contracts", "--load-path", str(Path(load_path_file).resolve())]
    completed = subprocess.run(command, capture_output=True, text=True)
    if completed.returncode != 0:
        raise ValueError(f"contract locks are stale or unreadable (exit {completed.returncode}): "
                         f"{completed.stdout.strip()} {completed.stderr.strip()}; review the "
                         "contracts, then run `quirin-audit pin --source-root <checkout>`")
    return completed.stdout.strip().splitlines()


def maintain_views_lock(root, sync=False):
    """Run `quirin-audit views --sync` (or `--check`) to verify every
    multi-module contract declaration (both declarative `quant #view_of` links
    and `REGISTERED_RELATIONS`) and maintain `providers/contract-views.lock`."""
    repo_root = Path(root).resolve().parent
    workspace = repo_root / "Cargo.toml"
    corpus = repo_root / "contract" / "corpus.json"
    lock_file = Path(root).resolve() / "contract-views.lock"
    command = [
        package_module().root_workspace_executable(
            "bin", "quirin-audit", "contract views probe", workspace),
        "views",
        "--sync" if sync else "--check",
        "--corpus", str(corpus),
        "--lock", str(lock_file),
    ]
    completed = subprocess.run(command, capture_output=True, text=True)
    if completed.returncode != 0:
        raise ValueError(
            f"contract views check failed (exit {completed.returncode}): "
            f"{completed.stdout.strip()} {completed.stderr.strip()}"
        )
    return completed.stdout.strip()


# Card CONTRACT-LOCKS (user decision 1 of 2026-10-24): every load-path crate
# keeps a generated `contract-inventory.lock` beside its Cargo.toml. It is the
# contract pin the tests read instead of literal tables: per module its
# SHA-256, its `extern fn` declarations in source order with their elaborated
# clause counts (and the per-file totals), its `contract inherit` edges as
# written, its premise manifest (the premises each function reads, and the
# `qcore-premise-binding-manifest-v1` pins) and the crate's three loader views
# as the load path records them. `sync` writes it; `check` refuses a lock that
# differs by one byte. It is not the `contracts.lock` above, which `quirin-audit
# pin` writes and whose format this card does not touch.
# Card CONTRACT-COUNT-PINS-FROM-LOCKS (schema 2): each declaration also records
# its `resource_table`, the resource-contract table it lands in when the v1
# loader loads its module alone (`functions`, `pending_review`, `relational`,
# `retaining`, `owned_unless` (card R130-CFL-ARENA-EXT); null when the loader refuses the module) with, for a
# `functions` declaration, its `resource_mode` (the loaded contract,
# serialized; the function-map mode pin) and, when it states one, its
# `platform_scope` (`[[quant #platform ...]]`), and each file its
# `other_declarations`, the non-`extern fn` declaration names. The corpus
# tests derive their aggregate counts from these locks
# (`tests/support/contract_locks.rs`, `scripts/contract_corpus.py`
# `lock_totals`) instead of pinning literals outside `providers/`.
INVENTORY_LOCK = "contract-inventory.lock"
INVENTORY_SCHEMA = 2
RESOURCE_TABLES = ("functions", "pending_review", "relational", "retaining", "owned_unless")


def probe_inventories(root, load_path_file):
    """The parse-derived facts of every module on `load_path_file`: `{crate:
    {module: {"declarations", "inherits", "premises", "premise_bindings",
    "other_declarations"}}}`,
    from the probe example in the repository workspace, which parses,
    elaborates and reads premises with the loaders' own code. Any failure of
    the probe is an error, never an empty inventory."""
    workspace = Path(root).resolve().parent / "Cargo.toml"
    command = [package_module().root_workspace_executable(
                   "example", "contract_inventory", "contract inventory probe", workspace),
               str(Path(load_path_file).resolve())]
    completed = subprocess.run(command, capture_output=True, text=True)
    if completed.returncode != 0:
        raise ValueError(f"contract inventory probe failed (exit {completed.returncode}): "
                         f"{completed.stderr.strip()}")
    probe = json.loads(completed.stdout)
    if probe.get("schema_version") != 2:
        raise ValueError("contract inventory probe: unsupported schema")
    return {name: record["modules"] for name, record in probe["crates"].items()}


def inventory_lock(root, record, facts):
    """One crate's lock document from its load-path `record` (views included)
    and the probe's `facts` for it. The probe must describe exactly the
    crate's contract files; the digests are computed here, independently."""
    modules = files(Path(root) / record["contracts"])
    if set(facts) != set(modules):
        raise ValueError(f"{record['name']}: inventory probe describes {sorted(facts)}, "
                         f"not the contract files {sorted(modules)}")
    entries = {}
    for name, path in modules.items():
        fact = facts[name]
        declarations = [{"name": d["name"], "clauses": d["clauses"],
                         "resource_table": d["resource_table"],
                         "resource_mode": d["resource_mode"],
                         # Only for a `[[quant #platform ...]]` declaration.
                         **({"platform_scope": d["platform_scope"]}
                            if "platform_scope" in d else {})} for d in fact["declarations"]]
        # A module the v1 loader accepts gives every declaration a table; one
        # it refuses gives none (contract_inventory's `resource_tables`).
        tables = {d["resource_table"] for d in declarations}
        if not tables <= {None, *RESOURCE_TABLES} or (None in tables and len(tables) > 1):
            raise ValueError(f"{record['name']}:{name}: inventory probe gives resource tables "
                             f"{sorted(map(str, tables))}")
        # A function-map declaration carries its loaded mode; no other does.
        if any((d["resource_mode"] is None) == (d["resource_table"] == "functions")
               for d in declarations):
            raise ValueError(f"{record['name']}:{name}: inventory probe gives a resource mode "
                             "outside the function map, or none inside it")
        entries[name] = {
            "sha256": canonical_lf_sha256(path),
            "declaration_count": len(declarations),
            "clause_count": sum(d["clauses"] for d in declarations),
            "declarations": declarations,
            "inherits": [{"child": i["child"], "parent": i["parent"]} for i in fact["inherits"]],
            "premises": {function: [{"name": p["name"], "origin": p["origin"]} for p in premises]
                         for function, premises in fact["premises"].items()},
            "premise_bindings": [{"declaration": b["declaration"], "premise": b["premise"],
                                  "sha256": b["sha256"]} for b in fact["premise_bindings"]],
            "other_declarations": list(fact["other_declarations"]),
        }
        # The resource view (the provider probe's) and the resource tables
        # (the inventory probe's) must state one acceptance, or the readers
        # of the aggregate counts would refuse the lock.
        accepted = bool(declarations) and None not in tables and not fact["other_declarations"]
        if (name in record[RESOURCE_VIEW]) != accepted:
            raise ValueError(f"{record['name']}:{name}: the resource view and the inventory "
                             "probe's resource tables disagree")
    return {
        "schema_version": INVENTORY_SCHEMA,
        "crate": record["name"],
        "contracts": record["contracts"],
        "regenerate": "python3 providers/contracts.py sync",
        "files": entries,
        RESOURCE_VIEW: record[RESOURCE_VIEW],
        BOUNDS_VIEW: record[BOUNDS_VIEW],
        OUTER_VIEW: record[OUTER_VIEW],
    }


def canonical(document):
    """The one byte form of a lock: sorted keys, two-space indent, ASCII,
    final newline. Lists keep their order, which is sorted or source order."""
    return json.dumps(document, indent=2, sort_keys=True, ensure_ascii=True) + "\n"


def maintain_inventory_locks(root=ROOT, load_path=None, sync=False, probe=None):
    """Write (`sync`) or compare (`check`) every load-path crate's
    `contract-inventory.lock`. `load_path` is the current manifest with its
    views (`maintain_load_path`'s result); `probe(root, load_path_file)`
    computes the parse-derived facts (default `probe_inventories`). A stale,
    missing or symbolic-link lock, or a lock in a directory that is no
    load-path crate, is an error. Returns one summary row per crate."""
    root = Path(root)
    probe = probe_inventories if probe is None else probe
    load_path = maintain_load_path(root) if load_path is None else load_path
    facts = probe(root, root / LOAD_PATH)
    crates = {record["name"] for record in load_path["crates"]}
    if set(facts) != crates:
        raise ValueError(f"inventory probe names crates {sorted(facts)}, "
                         f"not the load path's {sorted(crates)}")
    for stray in sorted(root.glob(f"*/{INVENTORY_LOCK}")):
        if stray.parent.name not in crates:
            raise ValueError(f"contract inventory lock outside a load-path crate: {stray}")
    rows = []
    for record in load_path["crates"]:
        document = inventory_lock(root, record, facts[record["name"]])
        text = canonical(document)
        lock = root / record["name"] / INVENTORY_LOCK
        if lock.is_symlink():
            raise ValueError(f"symbolic-link contract inventory lock: {lock}")
        if sync:
            lock.write_bytes(text.encode())
        elif not lock.is_file():
            raise ValueError(f"missing contract inventory lock: {lock}; review the contracts, "
                             "then run `python3 providers/contracts.py sync`")
        elif lock.read_bytes() != text.encode():
            raise ValueError(f"stale contract inventory lock: {lock}; "
                             f"{'; '.join(lock_difference(lock, document)) or 'byte form differs'}; "
                             "review the contracts, then run `python3 providers/contracts.py sync`")
        entries = document["files"].values()
        rows.append({"crate": record["name"], "files": len(document["files"]),
                     "declarations": sum(f["declaration_count"] for f in entries),
                     "clauses": sum(f["clause_count"] for f in entries),
                     "inventory_lock_sha256": hashlib.sha256(text.encode()).hexdigest()})
    return rows


def lock_difference(lock, document):
    """Which modules and top-level fields of a committed lock differ from the
    tree's document, for the refusal message."""
    try:
        declared = json.loads(lock.read_text())
    except ValueError:
        return ["unparsable lock"]
    reasons = []
    old, new = declared.get("files", {}), document["files"]
    for name in sorted(set(old) | set(new)):
        if name not in new:
            reasons.append(f"{name} is locked but not in the tree")
        elif name not in old:
            reasons.append(f"{name} is in the tree but not locked")
        elif old[name] != new[name]:
            fields = sorted(k for k in set(old[name]) | set(new[name])
                            if old[name].get(k) != new[name].get(k))
            reasons.append(f"{name} differs in {fields}")
    reasons.extend(f"{key} differs" for key in sorted(set(declared) | set(document))
                   if key != "files" and declared.get(key) != document.get(key))
    return reasons


def with_resource_views(load_path, views):
    """`load_path` with each crate's `resource_view`, `bounds_view` and
    `outer_view` from `views`, validated: one of each per crate, sorted,
    unique, owned and disjoint (a module is in at most one vocabulary's
    view)."""
    crates = {record["name"]: record for record in load_path["crates"]}
    if set(views) != set(crates):
        raise ValueError(f"resource view probe names crates {sorted(views)}, "
                         f"not the load path's {sorted(crates)}")
    result = {"schema_version": load_path["schema_version"], "crates": []}
    for record in load_path["crates"]:
        view, bounds, outer = (list(v) for v in split_views(views[record["name"]]))
        if view != sorted(set(view)) or not set(view) <= set(record["modules"]):
            raise ValueError(f"{record['name']}: resource view {view} is not sorted, unique and owned")
        if bounds != sorted(set(bounds)) or not set(bounds) <= set(record["modules"]):
            raise ValueError(f"{record['name']}: bounds view {bounds} is not sorted, unique and owned")
        if set(view) & set(bounds):
            raise ValueError(f"{record['name']}: modules in both the resource and the bounds view: "
                             f"{sorted(set(view) & set(bounds))}")
        if outer != sorted(set(outer)) or not set(outer) <= set(record["modules"]):
            raise ValueError(f"{record['name']}: outer view {outer} is not sorted, unique and owned")
        if set(outer) & (set(view) | set(bounds)):
            raise ValueError(f"{record['name']}: modules in the outer view and another view: "
                             f"{sorted(set(outer) & (set(view) | set(bounds)))}")
        result["crates"].append({**record, RESOURCE_VIEW: view, BOUNDS_VIEW: bounds,
                                 OUTER_VIEW: outer})
    return result


# Card FQ-57 (W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED): a module the resource
# loader refuses was silently left out of its crate's resource view, whatever
# the reason. Every owned module in no view (resource, bounds or outer) is now
# classified, and `sync` and `check` both refuse:
# - a malformed resource module: one that claims the resource vocabulary
#   (outside comments, a `requires resource_contract_v1;` selector, which C04
#   makes mandatory on every resource declaration, or a `contract inherit`,
#   which elaborates its parent's resource clauses, C15) yet is refused;
# - an unclassified module: one that is recorded in no exclusion of
#   `resource-view-exclusions.json`, the reviewed record naming each module
#   written for another checker's vocabulary;
# - a stale exclusion: one naming a module that is not owned, is in a view,
#   names an unknown vocabulary or is not in canonical form.
# Classification never adds a module to a view and never removes one: the
# views stay exactly the loaders' (Lean QCore.ResourceViewClassification).
EXCLUSIONS = "resource-view-exclusions.json"
EXCLUSIONS_SCHEMA = "quirin-resource-view-exclusions/1"
EXCLUSION_VOCABULARIES = {
    "lifecycle": "lifecycle and composition declarations (resource or error types, "
                 "destructors, imported-trace boundaries) read by the structural corpus "
                 "and contract-view consumers",
    "observation": "native observation predicates read by the contract-observation "
                   "interpreter and the cycle 18/19 observation scripts",
    "source-policy": "source-transition, teardown and wait policies read by their own "
                     "source-analysis and verification consumers",
    "allocator-profile": "allocator-profile premises read by the contract loader's "
                         "profile reader",
    "callee-effect": "callee and frame effect, descriptor-close and zero-fill models "
                     "read by their gateway consumers",
    "declared-model": "declared models (atomic events, hash state, tracked self-init) "
                      "that install no ordinary call summary",
    "language-corpus": "language-feature modules read only by the contract corpus tests",
}
_RESOURCE_CLAIM = re.compile(r"\brequires\s+resource_contract_v1\s*;|\bcontract\s+inherit\b")
_ALLOCATOR_PROFILE_REQ = re.compile(r"\brequires\s+[A-Za-z_]\w*allocator_profile\b")
_CALLEE_IDENTITY = re.compile(r'\bensures\s+normal\s+callee\s*==\s*"[^"]+"\s*;')
_CALLEE_EFFECT_CLAUSE = re.compile(
    r"\bensures\s+normal\s+(?:task_spawn|defer|closes_descriptor_argument|"
    r"object_writes|result_zero_filled|result_is_argument)\s*=="
)
_QUANT_MODEL_CLAUSE = re.compile(r"\bquant\s+(?:condition|effect)\b")
_QUANT_AXIS_DECL = re.compile(r"\bquant\s+axis\s+[A-Za-z_]\w*\s*:")
_RESOURCE_TYPE_DECL = re.compile(r"\bresource\s+type\s+([A-Za-z_]\w*)\s*\{")
_ERROR_TYPE_DECL = re.compile(r"\berror\s+([A-Za-z_]\w*)\s*\{")
_ANY_CLAUSE = re.compile(r"\b(?:requires|ensures|quant\s+(?:condition|effect|normal|any|checks|cell))\b")
_SOURCE_POLICY_CLAUSE = re.compile(r"\b(?:requires|ensures|quant\s+condition)\b")


def _tracked_files(repo_root):
    """Return the set of git-tracked relative POSIX paths under `repo_root`,
    or None if `repo_root` is not a git repository/worktree. Fail-closed if
    `repo_root` has a `.git` entry but `git ls-files` fails."""
    repo_root = Path(repo_root).resolve()
    if not (repo_root / ".git").exists():
        return None
    completed = subprocess.run(
        ["git", "-C", str(repo_root), "ls-files", "-z"],
        capture_output=True,
    )
    if completed.returncode != 0:
        stderr = completed.stderr.decode("utf-8", errors="replace").strip()
        raise ValueError(f"git ls-files failed for {repo_root}: {stderr}")
    return {
        entry for entry in completed.stdout.decode("utf-8").split("\0") if entry
    }


def check_exclusion_reader(repo_root, reader, tracked=None):
    """Verify that a recorded exclusion `reader` path is a clean relative POSIX
    path to a non-empty, regular (non-symlink) file inside `repo_root`, and
    tracked by git when `tracked` is provided. Returns an error string or
    None."""
    if not isinstance(reader, str) or not reader.strip():
        return "reader path is empty"
    if reader != reader.strip() or "\\" in reader or reader.startswith("/"):
        return f"reader path `{reader}` must be a clean relative POSIX path"
    parts = Path(reader).parts
    if not parts or any(part in ("", ".", "..") for part in parts):
        return f"reader path `{reader}` must not contain traversal or empty segments"
    repo_root = Path(repo_root).resolve()
    candidate = repo_root / reader
    if candidate.is_symlink():
        return f"reader path `{reader}` must not be a symbolic link"
    if not candidate.is_file():
        return f"reader path `{reader}` does not exist"
    resolved = candidate.resolve()
    if not resolved.is_relative_to(repo_root):
        return f"reader path `{reader}` escapes repository root"
    if not candidate.read_text(encoding="utf-8", errors="replace").strip():
        return f"reader path `{reader}` is empty"
    if tracked is not None and reader not in tracked:
        return f"reader path `{reader}` is not tracked by git"
    return None


def _scan_balanced(text, start, open_ch, close_ch):
    """Return index of matching `close_ch` for `open_ch` at `start`, skipping
    string literals, or -1 if unbalanced."""
    depth = 0
    in_string = False
    escape = False
    for index in range(start, len(text)):
        ch = text[index]
        if in_string:
            if escape:
                escape = False
            elif ch == "\\":
                escape = True
            elif ch == '"':
                in_string = False
            continue
        if ch == '"':
            in_string = True
        elif ch == open_ch:
            depth += 1
        elif ch == close_ch:
            depth -= 1
            if depth == 0:
                return index
    return -1


def _check_balanced_delimiters(text):
    """Verify string literals, parentheses and braces are balanced across
    `text`. Returns an error string or None."""
    stack = []
    in_string = False
    escape = False
    pairs = {")": "(", "}": "{"}
    for ch in text:
        if in_string:
            if escape:
                escape = False
            elif ch == "\\":
                escape = True
            elif ch == '"':
                in_string = False
            continue
        if ch == '"':
            in_string = True
        elif ch in "({":
            stack.append(ch)
        elif ch in ")}":
            if not stack or stack[-1] != pairs[ch]:
                return f"unmatched `{ch}`"
            stack.pop()
    if in_string:
        return "unterminated string literal"
    if stack:
        return f"unclosed `{stack[-1]}`"
    return None


def _parse_excluded_module(text):
    """Structurally parse a non-resource `.qv` module after stripping comments.
    Returns `(stripped, declarations)` where each declaration is
    `{"name", "params", "return_type", "body"}`, or raises `ValueError` on
    empty/malformed module syntax."""
    stripped = _strip_comments(text)
    if not stripped.strip():
        raise ValueError("module is empty")
    if not re.match(r"^\s*module\s+contract\s*;", stripped):
        raise ValueError("module does not begin with `module contract;`")
    balance_error = _check_balanced_delimiters(stripped)
    if balance_error is not None:
        raise ValueError(f"malformed syntax ({balance_error})")
    declarations = []
    for match in re.finditer(r"\bextern\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", stripped):
        name = match.group(1)
        paren_start = match.end() - 1
        paren_end = _scan_balanced(stripped, paren_start, "(", ")")
        if paren_end < 0:
            raise ValueError(f"extern fn `{name}` has unclosed parameter list")
        params = stripped[paren_start + 1:paren_end].strip()
        tail = stripped[paren_end + 1:]
        contract_match = re.search(r"\bcontract\s*\{", tail)
        if contract_match is None:
            raise ValueError(f"extern fn `{name}` has no `contract {{ ... }};` block")
        sig_between = tail[:contract_match.start()]
        ret_match = re.search(r"->\s*(.*?)(?:\beffects\s*\{|$)", sig_between, re.S)
        return_type = ret_match.group(1).strip() if ret_match else ""
        brace_start = paren_end + 1 + contract_match.end() - 1
        brace_end = _scan_balanced(stripped, brace_start, "{", "}")
        if brace_end < 0:
            raise ValueError(f"extern fn `{name}` has unclosed contract block")
        after_brace = stripped[brace_end + 1:].lstrip()
        if not after_brace.startswith(";"):
            raise ValueError(f"extern fn `{name}` contract block is not terminated by `;`")
        body = stripped[brace_start + 1:brace_end].strip()
        if not body:
            raise ValueError(f"extern fn `{name}` has an empty contract block")
        declarations.append({
            "name": name,
            "params": params,
            "return_type": return_type,
            "body": body,
        })
    if not declarations:
        raise ValueError("module declares no `extern fn ... contract { ... };` blocks")
    return stripped, declarations


def _is_callee_effect_block(body):
    return (
        _CALLEE_IDENTITY.search(body) is not None
        and _CALLEE_EFFECT_CLAUSE.search(body) is not None
    )


def _probe_allocator_profile(stripped, declarations):
    if _RESOURCE_TYPE_DECL.search(stripped) or _QUANT_AXIS_DECL.search(stripped):
        return "allocator-profile module must not declare `resource type` or `quant axis`"
    if not any(_ALLOCATOR_PROFILE_REQ.search(d["body"]) for d in declarations):
        return "allocator-profile module has no `requires ...allocator_profile` premise"
    if not any(re.search(r"\bensures\s+normal\b", d["body"]) for d in declarations):
        return "allocator-profile module has no `ensures normal` clause"
    return None


def _probe_callee_effect(stripped, declarations):
    if (_RESOURCE_TYPE_DECL.search(stripped)
            or _ERROR_TYPE_DECL.search(stripped)
            or _QUANT_AXIS_DECL.search(stripped)):
        return "callee-effect module must not declare `resource type`, `error`, or `quant axis`"
    for decl in declarations:
        if not _is_callee_effect_block(decl["body"]):
            return (f"callee-effect declaration `{decl['name']}` must state "
                    '`ensures normal callee == "...";` and a callee-effect fact')
    return None


def _probe_declared_model(stripped, declarations):
    if not any(_QUANT_MODEL_CLAUSE.search(d["body"]) for d in declarations):
        return "declared-model module has no `quant condition` or `quant effect` clause"
    for decl in declarations:
        if not _ANY_CLAUSE.search(decl["body"]):
            return f"declared-model declaration `{decl['name']}` has no recognized clause"
    return None


def _probe_language_corpus(stripped, declarations):
    if not _QUANT_AXIS_DECL.search(stripped):
        return "language-corpus module has no `quant axis` declaration"
    for decl in declarations:
        if not _ANY_CLAUSE.search(decl["body"]):
            return f"language-corpus declaration `{decl['name']}` has no recognized clause"
    return None


def _probe_lifecycle(stripped, declarations):
    has_resource_type = False
    for match in _RESOURCE_TYPE_DECL.finditer(stripped):
        brace_end = _scan_balanced(stripped, match.end() - 1, "{", "}")
        if brace_end < 0:
            return f"lifecycle `resource type {match.group(1)}` has unclosed body"
        body = stripped[match.end():brace_end]
        if not (re.search(r"\brepr\s*:", body) and re.search(r"\bdestructor\s*:", body)):
            return (f"lifecycle `resource type {match.group(1)}` must declare `repr:` "
                    "and `destructor:`")
        has_resource_type = True
    has_error_type = False
    for match in _ERROR_TYPE_DECL.finditer(stripped):
        brace_end = _scan_balanced(stripped, match.end() - 1, "{", "}")
        if brace_end < 0:
            return f"lifecycle `error {match.group(1)}` has unclosed body"
        if not stripped[match.end():brace_end].strip():
            return f"lifecycle `error {match.group(1)}` has an empty body"
        has_error_type = True
    if not (has_resource_type or has_error_type):
        return "lifecycle module must declare at least one `resource type` or `error` type"
    for decl in declarations:
        if not _ANY_CLAUSE.search(decl["body"]):
            return f"lifecycle declaration `{decl['name']}` has no recognized clause"
    return None


def _probe_observation(stripped, declarations):
    if (_RESOURCE_TYPE_DECL.search(stripped)
            or _ERROR_TYPE_DECL.search(stripped)
            or _QUANT_AXIS_DECL.search(stripped)):
        return "observation module must not declare `resource type`, `error`, or `quant axis`"
    if all(_is_callee_effect_block(d["body"]) for d in declarations):
        return "observation module matches callee-effect vocabulary instead of observation"
    for decl in declarations:
        if decl["params"] != "" or decl["return_type"] != "unit":
            return (f"observation declaration `{decl['name']}` must have signature `() -> unit`, "
                    f"not `({decl['params']}) -> {decl['return_type']}`")
        if not re.search(r"\bensures\s+normal\b", decl["body"]):
            return f"observation declaration `{decl['name']}` has no `ensures normal` clause"
    return None


def _probe_source_policy(stripped, declarations):
    if _RESOURCE_TYPE_DECL.search(stripped) or _QUANT_AXIS_DECL.search(stripped):
        return "source-policy module must not declare `resource type` or `quant axis`"
    if any(_ALLOCATOR_PROFILE_REQ.search(d["body"]) for d in declarations):
        return "source-policy module claims allocator-profile vocabulary"
    if all(_is_callee_effect_block(d["body"]) for d in declarations):
        return "source-policy module matches callee-effect vocabulary instead of source-policy"
    for decl in declarations:
        if not _SOURCE_POLICY_CLAUSE.search(decl["body"]):
            return (f"source-policy declaration `{decl['name']}` has no `requires`, `ensures`, "
                    "or `quant condition` clause")
    return None


EXCLUSION_VOCABULARY_PROBES = {
    "allocator-profile": _probe_allocator_profile,
    "callee-effect": _probe_callee_effect,
    "declared-model": _probe_declared_model,
    "language-corpus": _probe_language_corpus,
    "lifecycle": _probe_lifecycle,
    "observation": _probe_observation,
    "source-policy": _probe_source_policy,
}


def probe_exclusion_vocabulary(vocabulary, text):
    """Run the structural probe for `vocabulary` over a non-resource `.qv`
    module's text (card RESOURCE-VIEW-EXCLUSION-VOCABULARY-UNCHECKED). Returns
    an error string when the module is empty, malformed, or does not match the
    claimed vocabulary, or None when it passes."""
    probe = EXCLUSION_VOCABULARY_PROBES.get(vocabulary)
    if probe is None:
        return f"no structural probe registered for vocabulary `{vocabulary}`"
    try:
        stripped, declarations = _parse_excluded_module(text)
    except ValueError as error:
        return str(error)
    return probe(stripped, declarations)


def claims_resource_vocabulary(text):
    """Whether a module's text, comments stripped, selects the resource
    vocabulary: a `requires resource_contract_v1;` selector or a `contract
    inherit` declaration. A lexical reading, used only to refuse more."""
    return _RESOURCE_CLAIM.search(_strip_comments(text)) is not None


def render_exclusions(document):
    return json.dumps(document, indent=2, sort_keys=True, ensure_ascii=False) + "\n"


def read_exclusions(root):
    """The reviewed exclusion record, `{crate: {module: {"vocabulary": ...,
    "reader": ...}}}`. A missing record excludes nothing; a malformed one, or
    one not in canonical form, is refused."""
    path = Path(root) / EXCLUSIONS
    if path.is_symlink():
        raise ValueError(f"symbolic-link resource view exclusions: {path}")
    if not path.exists():
        return {}
    text = path.read_text(encoding="utf-8")
    document = json.loads(text)
    if (not isinstance(document, dict) or set(document) != {"schema_version", "rule", "crates"}
            or document["schema_version"] != EXCLUSIONS_SCHEMA
            or not isinstance(document["crates"], dict)):
        raise ValueError(f"{path}: not a {EXCLUSIONS_SCHEMA} record")
    if text != render_exclusions(document):
        raise ValueError(f"{path}: not in canonical form (sorted keys, two-space indent)")
    for crate, modules in document["crates"].items():
        if not isinstance(modules, dict) or not modules:
            raise ValueError(f"{path}: {crate} lists no modules")
        for module, entry in modules.items():
            if (not isinstance(entry, dict) or set(entry) != {"vocabulary", "reader"}
                    or entry["vocabulary"] not in EXCLUSION_VOCABULARIES
                    or not isinstance(entry["reader"], str) or not entry["reader"].strip()):
                raise ValueError(f"{path}: {crate}:{module} needs a vocabulary of "
                                 f"{sorted(EXCLUSION_VOCABULARIES)} and a nonempty reader")
    return document["crates"]


def classify_module(in_view, claims_resource, recorded):
    """One owned module's class: `view` (in a loader's view), `excluded`
    (recorded as another vocabulary), or a refusal `stale-exclusion`,
    `malformed-resource` or `unclassified`. Mirrors Lean
    `QCore.ResourceViewClassification.classify` row for row."""
    if in_view:
        return "stale-exclusion" if recorded else "view"
    if claims_resource:
        return "malformed-resource"
    return "excluded" if recorded else "unclassified"


def classify_view_refusals(root, load_path, raw_views, exclusions=None):
    """Classify every owned module of `load_path` (its views already set)
    that no loader admits. Returns `{"excluded": n, "vocabularies": {v: n}}`;
    refuses (one ValueError naming every case) a malformed resource module,
    an unclassified module, a stale exclusion, a missing/untracked reader path,
    or a module that fails its recorded vocabulary's structural probe.
    `raw_views` is the probe's output, whose `refused` text names each loader
    refusal."""
    root = Path(root)
    exclusions = read_exclusions(root) if exclusions is None else exclusions
    repo_root = root.resolve().parent
    tracked = _tracked_files(repo_root) if exclusions else None
    records = {record["name"]: record for record in load_path["crates"]}
    reasons = []
    counts = {}
    for crate in sorted(set(exclusions) - set(records)):
        reasons.append(f"{EXCLUSIONS} names {crate}, which is not on the load path")
    for name, record in records.items():
        recorded = exclusions.get(name, {})
        raw = raw_views.get(name)
        refused = raw.get(REFUSED, {}) if isinstance(raw, dict) else {}
        views = set(record[RESOURCE_VIEW]) | set(record[BOUNDS_VIEW]) | set(record[OUTER_VIEW])
        for module in sorted(set(recorded) - set(record["modules"])):
            reasons.append(f"{EXCLUSIONS} names {name}:{module}, which {name} does not own")
        for module in record["modules"]:
            text = (root / record["contracts"] / module).read_text(encoding="utf-8")
            kind = classify_module(module in views, claims_resource_vocabulary(text),
                                   module in recorded)
            why = refused.get(module)
            why = f" (resource loader: {why})" if why else ""
            if kind == "stale-exclusion":
                reasons.append(f"{EXCLUSIONS} excludes {name}:{module}, which a loader accepts")
            elif kind == "malformed-resource":
                reasons.append(f"{name}:{module} claims the resource vocabulary but the resource "
                               f"loader refuses it{why}: a malformed resource module is never "
                               "left out of the view")
            elif kind == "unclassified":
                reasons.append(f"{name}:{module} is in no loader's view and is not recorded in "
                               f"{EXCLUSIONS}{why}: fix it, or record the vocabulary it is "
                               "written for")
            elif kind == "excluded":
                entry = recorded[module]
                vocabulary = entry["vocabulary"]
                reader_error = check_exclusion_reader(repo_root, entry["reader"], tracked=tracked)
                if reader_error is not None:
                    reasons.append(f"{EXCLUSIONS} {name}:{module}: {reader_error}")
                probe_error = probe_exclusion_vocabulary(vocabulary, text)
                if probe_error is not None:
                    reasons.append(f"{EXCLUSIONS} {name}:{module} ({vocabulary}): {probe_error}")
                if reader_error is None and probe_error is None:
                    counts[vocabulary] = counts.get(vocabulary, 0) + 1
    if reasons:
        raise ValueError("unclassified resource view refusals: " + "; ".join(reasons))
    return {"excluded": sum(counts.values()), "vocabularies": dict(sorted(counts.items()))}


def views_with_classification(root, load_path, raw_views):
    """`with_resource_views`, then `classify_view_refusals` on the result."""
    result = with_resource_views(load_path, raw_views)
    classify_view_refusals(root, result, raw_views)
    return result


def view_difference(declared, computed):
    """Why a declared view differs from the loader's: per crate, the declared
    modules the loader refuses and the accepted modules the view omits."""
    reasons = []
    for key, kind in ((RESOURCE_VIEW, "resource"), (BOUNDS_VIEW, "bounds"),
                      (OUTER_VIEW, "outer")):
        computed_views = {record["name"]: record.get(key) for record in computed["crates"]}
        for record in declared.get("crates", []):
            expected = computed_views.get(record["name"])
            if expected is None:
                continue
            view = record.get(key)
            if view is None:
                reasons.append(f"{record['name']} declares no {kind} view")
                continue
            refused = sorted(set(view) - set(expected))
            omitted = sorted(set(expected) - set(view))
            if refused:
                reasons.append(f"{record['name']} declares modules the {kind} loader refuses: {refused}")
            if omitted:
                reasons.append(f"{record['name']} omits modules the {kind} loader accepts: {omitted}")
            if not refused and not omitted and view != expected:
                reasons.append(f"{record['name']}'s {kind} view is not sorted and unique")
    return reasons


def maintain_load_path(root=ROOT, sync=False, metadata=None, views=None):
    """Write (`sync`) or compare (`check`) the load-path manifest, resource
    views included. Returns it. `views(root, load_path_file)` computes the
    views; the default runs the resource loader (`loader_resource_views`)."""
    root = Path(root)
    views = loader_resource_views if views is None else views
    load_path = load_path_manifest(root, metadata)
    load_path_file = root / LOAD_PATH
    if load_path_file.is_symlink():
        raise ValueError(f"symbolic-link load-path manifest: {load_path_file}")
    if sync:
        return write_manifest(load_path_file, load_path, complete=lambda candidate:
                              views_with_classification(root, load_path,
                                                        views(root, candidate)))
    if not load_path_file.is_file():
        raise ValueError(f"stale contract load-path manifest: {load_path_file}")
    declared = json.loads(load_path_file.read_text())
    stripped = {**declared, "crates": [
        {key: value for key, value in record.items()
         if key not in (RESOURCE_VIEW, BOUNDS_VIEW, OUTER_VIEW)}
        for record in declared.get("crates", [])]}
    if stripped != load_path:
        raise ValueError(f"stale contract load-path manifest: {load_path_file}")
    load_path = views_with_classification(root, load_path, views(root, load_path_file))
    if declared != load_path:
        reasons = "; ".join(view_difference(declared, load_path)) or "resource views differ"
        raise ValueError(f"stale resource view in {load_path_file}: {reasons}; "
                         "run `python3 providers/contracts.py sync`")
    return load_path


def maintain(root=ROOT, sync=False, load_path=None):
    """Provider inventories. `load_path` resolves include pins; without one no
    module is published, so any `#include` in a provider contract is refused."""
    root = Path(root)
    legacy = root.parent / "contract/qcore"
    if legacy.exists() or legacy.is_symlink():
        raise ValueError(f"legacy contract corpus must be absent: {legacy}")
    load_path = {"schema_version": 1, "crates": []} if load_path is None else load_path
    rows = []
    claimed = set()
    source_paths = {}
    canonical_by_crate = {}
    for crate in OWNERS:
        provider = root / crate
        if provider.is_symlink():
            raise ValueError(f"symbolic-link provider directory: {provider}")
        canonical_by_crate[crate] = files(provider / "contracts")
        source_paths.update({f"{crate}/{name}": path
                             for name, path in canonical_by_crate[crate].items()})
    package_module().validate_source_modes(source_paths)
    for crate, selectors in OWNERS.items():
        provider = root / crate
        canonical = canonical_by_crate[crate]
        template_path = provider / "provider-template.json"
        if template_path.is_symlink() or not template_path.is_file():
            raise ValueError(f"missing or symbolic-link provider template: {template_path}")
        template = json.loads(template_path.read_text())
        for name in canonical:
            if not owned(name, selectors) or name in claimed:
                raise ValueError(f"unowned or multiply owned contract: {crate}/{name}")
            claimed.add(name)
        expected = {
            "schema_version": 1,
            "plugin_id": template["plugin_id"],
            "contracts": {"contracts/" + name: canonical_lf_sha256(path) for name, path in canonical.items()},
        }
        pins = include_pins(canonical, load_path, root)
        if pins:
            expected["includes"] = pins
        locks = lock_pins(provider)
        if locks:
            expected["locks"] = locks
        inventory = provider / "contracts.json"
        if inventory.is_symlink():
            raise ValueError(f"symbolic-link contract inventory: {inventory}")
        if sync:
            inventory.write_text(json.dumps(expected, indent=2) + "\n")
        else:
            if inventory.is_symlink() or not inventory.is_file():
                raise ValueError(f"missing or symbolic-link contract inventory: {inventory}")
            if json.loads(inventory.read_text()) != expected:
                raise ValueError(f"stale provider contract inventory: {inventory}")
        rows.append({"provider": template["plugin_id"], "crate": crate,
                     "contracts": len(canonical), "includes": len(pins),
                     "locks": len(locks),
                     "inventory_sha256": canonical_lf_sha256(inventory)})
    return rows


def maintain_source_contract_pins(root=ROOT, sync=False):
    """Keep schema_version >= 2 `contract/profiles/*/source-contracts.json`
    inventory digest pins synchronized with the checkout digest of each
    referenced provider `contracts.json`."""
    root = Path(root).resolve()
    profiles_dir = root.parent / "contract" / "profiles"
    if not profiles_dir.is_dir():
        return []
    checked = []
    for config_path in sorted(profiles_dir.glob("*/source-contracts.json")):
        if config_path.is_symlink():
            raise ValueError(f"symbolic-link source-contracts config: {config_path}")
        config = json.loads(config_path.read_text(encoding="utf-8"))
        if config.get("schema_version", 1) < 2:
            continue
        changed = False
        for binding in config.get("bindings", []):
            contract = binding.get("contract")
            if not isinstance(contract, dict) or "manifest" not in contract or "sha256" not in contract:
                continue
            manifest = (config_path.parent / contract["manifest"]).resolve()
            if not manifest.is_file():
                raise ValueError(f"missing referenced contract inventory in {config_path}: {manifest}")
            expected = canonical_lf_sha256(manifest)
            if contract["sha256"] != expected:
                if sync:
                    contract["sha256"] = expected
                    changed = True
                else:
                    raise ValueError(
                        f"stale contract inventory digest in {config_path}: "
                        f"pinned {contract['sha256']}, actual {expected} ({manifest}); "
                        "run `python3 providers/contracts.py sync`"
                    )
            checked.append({
                "config": config_path.relative_to(root.parent).as_posix(),
                "manifest": manifest.relative_to(root.parent).as_posix(),
                "sha256": expected,
            })
        if changed:
            config_path.write_text(json.dumps(config, indent=2) + "\n", encoding="utf-8", newline="\n")
    return checked


def corpus_index_document(load_path):
    """Derive `contract/corpus.json` from `contract-load-path.json` in
    canonical sorted order."""
    return {
        "schema_version": 2,
        "load_path": "../providers/contract-load-path.json",
        "roots": sorted(f"../providers/{record['contracts']}" for record in load_path["crates"]),
    }


def maintain_corpus_index(root=ROOT, load_path=None, sync=False):
    """Write (`sync`) or verify (`check`) `contract/corpus.json` against
    `contract-load-path.json`. Fail closed on any missing, extra, or
    out-of-order root."""
    root = Path(root).resolve()
    if load_path is None:
        load_path = json.loads((root / LOAD_PATH).read_text(encoding="utf-8"))
    corpus_path = root.parent / "contract" / "corpus.json"
    if corpus_path.is_symlink():
        raise ValueError(f"symbolic-link corpus index: {corpus_path}")
    expected = corpus_index_document(load_path)
    expected_text = json.dumps(expected, indent=2) + "\n"
    if sync:
        corpus_path.parent.mkdir(parents=True, exist_ok=True)
        corpus_path.write_text(expected_text, encoding="utf-8", newline="\n")
        return expected
    if not corpus_path.is_file():
        raise ValueError(
            f"missing corpus index: {corpus_path}; run `python3 providers/contracts.py sync`"
        )
    actual = json.loads(corpus_path.read_text(encoding="utf-8"))
    if actual != expected:
        actual_roots = actual.get("roots", []) if isinstance(actual, dict) else []
        expected_roots = expected["roots"]
        missing = sorted(set(expected_roots) - set(actual_roots))
        extra = sorted(set(actual_roots) - set(expected_roots))
        details = []
        if missing:
            details.append(f"missing roots {missing}")
        if extra:
            details.append(f"extra roots {extra}")
        if not details and actual_roots != expected_roots:
            details.append("roots are not in canonical contract-load-path.json order")
        if not details:
            details.append("metadata differs from contract-load-path.json")
        raise ValueError(
            f"stale corpus index {corpus_path}: {'; '.join(details)}; "
            "run `python3 providers/contracts.py sync`"
        )
    return expected


def _user_load_path_modules(root):
    """Map every module path declared on `user-crates-load-path.json` (and its
    `includes` provider settings files) to its owning crate name."""
    user_path = Path(root) / USER_LOAD_PATH
    if not user_path.is_file():
        return {}
    doc = json.loads(user_path.read_text(encoding="utf-8"))
    modules = {}
    for record in doc.get("crates", []):
        for module in record.get("modules", []):
            modules[module] = record["name"]
    for inc_rel in doc.get("includes", []):
        inc_path = (Path(root) / inc_rel).resolve()
        if inc_path.is_file():
            settings = json.loads(inc_path.read_text(encoding="utf-8"))
            record = settings.get("crate", {})
            for module in record.get("modules", []):
                modules[module] = record["name"]
    return modules


def check_views_lock_on_active_load_path(root=ROOT, load_path=None):
    """Verify every `detailed` and `view` module in `providers/contract-views.lock`
    belongs to a crate on the active `contract-load-path.json`, naming the exact
    stale relation and retired crate on failure."""
    root = Path(root).resolve()
    if load_path is None:
        load_path = json.loads((root / LOAD_PATH).read_text(encoding="utf-8"))
    lock_file = root / "contract-views.lock"
    if not lock_file.is_file():
        raise ValueError(f"missing contract views lock: {lock_file}")
    active_modules = {}
    for record in load_path["crates"]:
        for module in record.get("modules", []):
            active_modules[module] = record["name"]
    user_modules = _user_load_path_modules(root)
    lock_doc = json.loads(lock_file.read_text(encoding="utf-8"))
    failures = []
    for rel in lock_doc.get("relations", []):
        fn = rel.get("function", "<unknown>")
        for role in ("detailed", "view"):
            module = rel.get(role)
            if module not in active_modules:
                if module in user_modules:
                    failures.append(
                        f"stale relation `{fn}` ({role} `{module}`): module belongs to "
                        f"retired/user-load-path crate `{user_modules[module]}`, not on {LOAD_PATH}"
                    )
                else:
                    failures.append(
                        f"stale relation `{fn}` ({role} `{module}`): module does not belong to "
                        f"any crate on {LOAD_PATH}"
                    )
    if failures:
        raise ValueError("contract views active load-path check: " + "; ".join(failures))
    return len(lock_doc.get("relations", []))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["check", "sync", "check-users", "sync-users"],
                        help="use the -users suffix for only the extending checker catalog")
    args = parser.parse_args()
    try:
        if args.action in ("check-users", "sync-users"):
            rows, _ = maintain_user_load_path(sync=args.action == "sync-users")
            print(json.dumps({"user_crates": rows}, indent=2))
            return
        load_path = maintain_load_path(sync=args.action == "sync")
        corpus = maintain_corpus_index(ROOT, load_path=load_path, sync=args.action == "sync")
        inventory = maintain_inventory_locks(load_path=load_path, sync=args.action == "sync")
        rows = maintain(sync=args.action == "sync", load_path=load_path)
        source_contract_pins = maintain_source_contract_pins(ROOT, sync=args.action == "sync")
        locks = verify_locks(ROOT, ROOT / LOAD_PATH)
        views = maintain_views_lock(ROOT, sync=args.action == "sync")
        views_active = check_views_lock_on_active_load_path(ROOT, load_path=load_path)
        user_crates, user_records = maintain_user_load_path(ROOT, sync=args.action == "sync")
        linkage = check_linkage(ROOT, load_path)
        linkage["callee_effects"] = check_libc_effects(ROOT, load_path["crates"] + user_records)
        legacy_sources = {}
        for record in load_path["crates"]:
            directory = ROOT / record["contracts"]
            legacy_sources.update({f"{record['name']}/{name}": path
                                   for name, path in files(directory).items()})
        for crate in OWNERS:
            legacy_sources.update({f"{crate}/{name}": path
                                   for name, path in files(ROOT / crate / "contracts").items()})
        package_module().validate_source_modes(legacy_sources, warn_legacy=True)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"provider contracts: {error}\n")
    print(json.dumps({
        "locks": locks,
        "views": views,
        "views_active_relations": views_active,
        "corpus_roots": len(corpus["roots"]),
        "linkage": linkage,
        "user_crates": user_crates,
        "inventory_locks": inventory,
        "providers": rows,
        "source_contract_pins": source_contract_pins,
        "total_contracts": sum(r["contracts"] for r in rows),
        "load_path": [{"crate": c["name"], "namespace": c["namespace"], "version": c["version"],
                       "dependencies": c["dependencies"], "modules": len(c["modules"]),
                       "published": sorted(c["published"]),
                       "resource_view": len(c[RESOURCE_VIEW]),
                       "bounds_view": len(c[BOUNDS_VIEW]),
                       "outer_view": len(c[OUTER_VIEW])} for c in load_path["crates"]],
    }, indent=2))


if __name__ == "__main__":
    main()
