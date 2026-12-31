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

"""Discover canonical contract assets for repository validation (not runtime loading)."""
import json
import re
from pathlib import Path


def index_manifest(repository):
    """The corpus index. Schema 1 is `{schema_version, roots}`; schema 2 (card
    CONTRACT-INHERIT-ADOPTION) adds `load_path`, the published contract load
    path a module using `#include` is elaborated against. Roots resolve
    identically under both."""
    repository = Path(repository).resolve()
    index = repository / "contract/corpus.json"
    manifest = json.loads(index.read_text())
    version = manifest.get("schema_version")
    expected = {1: {"schema_version", "roots"}, 2: {"schema_version", "roots", "load_path"}}.get(version)
    if expected is None or set(manifest) != expected:
        raise ValueError("unsupported corpus index")
    if version == 2:
        load_path = index.parent / manifest["load_path"]
        if (not isinstance(manifest["load_path"], str) or load_path.is_symlink()
                or not load_path.resolve().is_relative_to(repository) or not load_path.is_file()):
            raise ValueError(f"invalid corpus load path: {load_path}")
    return index, manifest


def load_path(repository):
    """The load-path manifest the corpus index names, or None under schema 1."""
    index, manifest = index_manifest(repository)
    if "load_path" not in manifest:
        return None
    return json.loads((index.parent / manifest["load_path"]).read_text())


# Card CONTRACT-COUNT-PINS-FROM-LOCKS: the aggregate contract counts, derived
# from the providers' inventory locks. `tests/support/contract_locks.rs` is the
# same reader for the Rust tests: the same fields, the same refusals.
LOCK_SCHEMA = 2
RESOURCE_TABLES = ("functions", "pending_review", "relational", "retaining", "owned_unless")
LOCK_TOTAL_FIELDS = ("crates", "corpus_modules", "qcore_provider_modules",
                     "quirin_provider_modules", "resource_view_modules", "v1_declarations",
                     "rejected_declarations", *RESOURCE_TABLES, "platform_overrides")
# The 64-bit hosts a declaration's `platform_scope` admits, with the tags each
# answers to (`PlatformScope::overlaps`' probes; contract_locks.rs restates them).
PLATFORM_HOSTS = {"linux": {"linux", "lp64"}, "darwin": {"darwin", "lp64"},
                  "freebsd": {"free_bsd", "lp64"}, "windows": {"nt", "llp64"}}


def platform_hosts(declaration):
    """The hosts a lock declaration is for: all without a `platform_scope`."""
    scope = declaration.get("platform_scope")
    if scope is None:
        return set(PLATFORM_HOSTS)
    tags = set(scope.get("platforms", ()))
    if not tags or not tags <= set().union(*PLATFORM_HOSTS.values()):
        raise ValueError(f"platform scope {scope}")
    return {host for host, of in PLATFORM_HOSTS.items()
            if bool(tags & of) != scope.get("negated", False)}


def lock_totals(repository):
    """The aggregate counts of `repository`'s `contract-inventory.lock` files,
    one per crate of `providers/contract-load-path.json`: locked modules (all,
    and per `qcore-provider-*`/`quirin-provider-*` prefix), Σ resource views,
    `extern fn` declarations with a resource table (v1) and per table, and the
    rejected rest (declarations without a table plus every non-`extern fn`
    declaration). Raises ValueError on a lock the load path does not state:
    missing, another schema or crate, a view differing from the load path's or
    naming no locked file, or a module whose view membership disagrees with
    its declarations' tables."""
    load_path_file = Path(repository) / "providers/contract-load-path.json"
    totals = dict.fromkeys(LOCK_TOTAL_FIELDS, 0)
    scoped = {}  # function-map name -> [has an unscoped default, hosts per scoped one]
    for record in json.loads(load_path_file.read_text())["crates"]:
        name = record["name"]
        lock_file = (load_path_file.parent / record["contracts"]).parent / "contract-inventory.lock"
        lock = json.loads(lock_file.read_text())
        if lock.get("schema_version") != LOCK_SCHEMA or lock.get("crate") != name:
            raise ValueError(f"{lock_file}: not a schema {LOCK_SCHEMA} lock of {name}")
        if lock["resource_view"] != record["resource_view"]:
            raise ValueError(f"{name}: the lock's resource view is not the load path's")
        files, view = lock["files"], set(lock["resource_view"])
        if not view <= set(files):
            raise ValueError(f"{name}: view modules {sorted(view - set(files))} are not locked")
        totals["crates"] += 1
        totals["corpus_modules"] += len(files)
        for prefix in ("qcore-provider-", "quirin-provider-"):
            if name.startswith(prefix):
                totals[prefix.replace("-", "_").rstrip("_") + "_modules"] += len(files)
        totals["resource_view_modules"] += len(view)
        for logical, entry in files.items():
            tables = [d["resource_table"] for d in entry["declarations"]]
            if not set(tables) <= {None, *RESOURCE_TABLES}:
                raise ValueError(f"{name}:{logical}: resource tables {tables}")
            # A function-map declaration carries its loaded mode; no other does.
            if any((d.get("resource_mode") is None) == (d["resource_table"] == "functions")
                   for d in entry["declarations"]):
                raise ValueError(f"{name}:{logical}: a resource mode outside the function "
                                 "map, or none inside it")
            # One name is one function-map entry; a second declaration is an
            # override only where the loader accepts it: one unscoped default
            # at most, and no two scoped declarations for one host.
            for declaration in entry["declarations"]:
                if declaration["resource_table"] != "functions":
                    continue
                hosts = platform_hosts(declaration)
                unscoped = declaration.get("platform_scope") is None
                seen = scoped.setdefault(declaration["name"], [False, []])
                if (seen[0] if unscoped else any(other & hosts for other in seen[1])):
                    raise ValueError(f"{name}:{logical}: {declaration['name']} is in the "
                                     "function map twice")
                if unscoped:
                    seen[0] = True
                else:
                    seen[1].append(hosts)
            others = len(entry["other_declarations"])
            accepted = bool(tables) and None not in tables and others == 0
            if (logical in view) != accepted:
                raise ValueError(f"{name}:{logical}: resource-view membership and resource "
                                 "tables disagree")
            totals["rejected_declarations"] += others + tables.count(None)
            # A scoped declaration loads into the platform table and no other.
            for declaration in entry["declarations"]:
                table = declaration["resource_table"]
                if table is not None:
                    totals["v1_declarations"] += 1
                    totals["platform_overrides" if declaration.get("platform_scope")
                           else table] += 1
    return totals


def _walk(directory, tracked):
    """Every path under `directory`: the filesystem walk by default, or, when
    `tracked` is given (absolute paths of the repository's tracked files),
    only those tracked paths under it, spelled as `directory / relative`.
    Card W45-TEST-HYGIENE: a test passes `tracked` so that untracked or
    ignored files never change its result."""
    if tracked is None:
        return sorted(directory.rglob("*"))
    resolved = directory.resolve()
    return sorted(directory / path.relative_to(resolved)
                  for path in tracked if path.is_relative_to(resolved))


def _tracked_paths(repository, tracked):
    """`tracked` (repository-relative paths) as absolute paths, or None."""
    if tracked is None:
        return None
    repository = Path(repository).resolve()
    return {repository / path for path in tracked}


def sources(repository, tracked=None):
    """The canonical corpus modules by logical path. `tracked`, when given,
    is the repository's tracked-file list (repository-relative paths) and
    replaces the filesystem walk."""
    repository = Path(repository).resolve()
    tracked = _tracked_paths(repository, tracked)
    index, manifest = index_manifest(repository)
    if not isinstance(manifest["roots"], list) or not manifest["roots"]:
        raise ValueError("empty or invalid corpus roots")
    result = {}
    for name in manifest["roots"]:
        directory = index.parent / name
        if not directory.resolve().is_relative_to(repository) or directory.is_symlink() or not directory.is_dir():
            raise ValueError(f"invalid corpus root: {directory}")
        for path in _walk(directory, tracked):
            if path.is_symlink():
                raise ValueError(f"symbolic link in corpus: {path}")
            if path.is_file() and path.suffix in {".qcore", ".qv"}:
                logical = path.relative_to(directory).as_posix()
                if logical in result:
                    raise ValueError(f"duplicate logical contract: {logical}")
                result[logical] = path
    if not result:
        raise ValueError("empty corpus")
    return dict(sorted(result.items()))


def verify_modules_per_directory(per_directory, expected_total):
    """Fail-closed sum check for `corpus.contract_modules_per_directory`
    (card D02-BUCKETS-STALE, residual D02-B00-LEDGER-SNAPSHOT).

    Every directory entry must map a non-empty string to a non-negative int
    (excluding bool), and the sum of per-directory counts must equal
    `expected_total` (the live `corpus.contract_modules` count). Raises
    ValueError on any mismatch rather than publishing a stale snapshot beside
    a live total.
    """
    if not isinstance(per_directory, dict) or not per_directory:
        raise ValueError("contract_modules_per_directory must be a non-empty mapping")
    if isinstance(expected_total, bool) or not isinstance(expected_total, int) or expected_total < 0:
        raise ValueError(f"invalid expected contract_modules total: {expected_total!r}")
    running = 0
    for directory, count in per_directory.items():
        if not isinstance(directory, str) or not directory:
            raise ValueError(f"invalid contract directory key: {directory!r}")
        if isinstance(count, bool) or not isinstance(count, int) or count < 0:
            raise ValueError(f"invalid module count for directory {directory!r}: {count!r}")
        running += count
    if running != expected_total:
        raise ValueError(
            f"contract_modules_per_directory sums to {running} against "
            f"contract_modules = {expected_total}; refusing stale or mismatched tally "
            "(D02-B00-LEDGER-SNAPSHOT)"
        )
    return running


def modules_per_directory(repository, tracked=None):
    """Live per-directory count of canonical contract modules on disk.

    Each logical path from `sources(repository, tracked)` is bucketed by its
    top-level directory (or `.` if directly under a root), sorted by directory
    name, and verified fail-closed to sum to `len(sources)`.
    """
    corpus_sources = sources(repository, tracked)
    counts = {}
    for logical in corpus_sources:
        directory = logical.split("/", 1)[0] if "/" in logical else "."
        counts[directory] = counts.get(directory, 0) + 1
    ordered = dict(sorted(counts.items()))
    verify_modules_per_directory(ordered, len(corpus_sources))
    return ordered


def clause_pin_summary(repository, tracked=None):
    """Live clause-pin summary derived from provider `contract-inventory.lock`
    files named by `providers/contract-load-path.json` (card D02-BUCKETS-STALE,
    residual D02-B00-LEDGER-SNAPSHOT).

    Replaces B00's frozen 59-module `clause_pin_table` snapshot. Cross-checks
    every lockfile's schema, crate identity, per-file declaration/clause counts,
    and exact logical-module set equality against `sources(repository, tracked)`;
    raises ValueError on any discrepancy.
    """
    repository = Path(repository).resolve()
    corpus_sources = sources(repository, tracked)
    load_path_file = repository / "providers/contract-load-path.json"
    if not load_path_file.is_file():
        raise ValueError(f"missing load-path manifest: {load_path_file}")
    records = json.loads(load_path_file.read_text(encoding="utf-8"))["crates"]
    locked_files = {}
    locked_crates = 0
    files_carrying_extern = 0
    extern_function_entries = 0
    total_pinned_clauses = 0
    for record in records:
        name = record["name"]
        lock_file = (load_path_file.parent / record["contracts"]).parent / "contract-inventory.lock"
        if not lock_file.is_file():
            raise ValueError(f"missing contract inventory lock: {lock_file}")
        lock = json.loads(lock_file.read_text(encoding="utf-8"))
        if lock.get("schema_version") != LOCK_SCHEMA or lock.get("crate") != name:
            raise ValueError(f"{lock_file}: not a schema {LOCK_SCHEMA} lock of {name}")
        locked_crates += 1
        for logical, entry in lock["files"].items():
            if logical in locked_files:
                raise ValueError(f"{logical} is locked by both {locked_files[logical]} and {name}")
            locked_files[logical] = name
            declarations = entry["declarations"]
            if entry["declaration_count"] != len(declarations):
                raise ValueError(
                    f"{name}:{logical}: declaration_count ({entry['declaration_count']}) "
                    f"!= len(declarations) ({len(declarations)})"
                )
            clause_sum = sum(d["clauses"] for d in declarations)
            if entry["clause_count"] != clause_sum:
                raise ValueError(
                    f"{name}:{logical}: clause_count ({entry['clause_count']}) "
                    f"!= sum(clauses) ({clause_sum})"
                )
            if declarations:
                files_carrying_extern += 1
            extern_function_entries += len(declarations)
            total_pinned_clauses += clause_sum
    if set(locked_files) != set(corpus_sources):
        missing = sorted(set(corpus_sources) - set(locked_files))
        extra = sorted(set(locked_files) - set(corpus_sources))
        raise ValueError(
            f"contract-inventory.lock module set ({len(locked_files)}) disagrees with "
            f"canonical corpus sources ({len(corpus_sources)}): "
            f"missing_from_locks={missing[:5]}, extra_in_locks={extra[:5]}"
        )
    locked_modules = len(locked_files)
    without_extern = locked_modules - files_carrying_extern
    return {
        "source": "providers/*/contract-inventory.lock (schema 2, checked by compiler/tests/qcore_contract_corpus.rs)",
        "lock_schema_version": LOCK_SCHEMA,
        "locked_crates": locked_crates,
        "locked_modules": locked_modules,
        "files_carrying_extern_contracts": files_carrying_extern,
        "extern_function_entries": extern_function_entries,
        "total_pinned_clauses": total_pinned_clauses,
        "note": (
            f"derived live from {locked_crates} provider contract-inventory.lock files "
            f"covering all {locked_modules} canonical contract modules; "
            f"{files_carrying_extern} modules declare extern functions "
            f"({extern_function_entries} entries, {total_pinned_clauses} pinned clauses) and "
            f"{without_extern} modules declare no extern functions"
        ),
    }


LIBC_CRATE = "providers/quirin-provider-libc"
LIBC_NAMES = LIBC_CRATE + "/libc-names.txt"
# Hand-maintained Win32 OS API names the libc crate owns beside the generated
# glibc list (libc/win32/, `[[quant #platform Windows]]`).
WIN32_NAMES = LIBC_CRATE + "/win32-names.txt"
_EXTERN_FN = re.compile(r"^\s*(?:unsafe\s+)?extern\s+fn\s+([A-Za-z_][A-Za-z0-9_]*)", re.MULTILINE)


def declared_functions(path):
    """`extern fn` names a contract module declares, `//` comments removed."""
    text = "\n".join(line.split("//", 1)[0] for line in Path(path).read_text().split("\n"))
    return _EXTERN_FN.findall(text)


def libc_names(repository):
    """The libc/POSIX name list owned by the libc crate, with its Win32 OS API
    names when that list exists; fail closed if the libc list is absent or empty."""
    path = Path(repository).resolve() / LIBC_NAMES
    names = {line.strip() for line in path.read_text().split("\n") if line.strip() and not line.startswith("#")}
    if not names:
        raise ValueError(f"empty libc name list: {path}")
    win32 = Path(repository).resolve() / WIN32_NAMES
    if win32.is_file():
        names |= {line.strip() for line in win32.read_text().split("\n")
                  if line.strip() and not line.startswith("#")}
    return names


# The crates that restate libc and Win32 names for one property of their own, and
# the only vocabulary each may use: its `requires` marker and its `quant` keyword.
_PARALLEL = ("parallel_contract_v1", "#parallel")
_BOUNDS = ("array_bounds_contract_v1", "#bounds")
SINGLE_PROPERTY_CRATES = {
    "providers/quirin-parallel-provider-libc": _PARALLEL,
    "providers/quirin-parallel-provider-windows": _PARALLEL,
    "providers/quirin-bounds-provider-libc": _BOUNDS,
}


def _contract_clauses(text):
    """The top-level clauses of the first `contract { ... };` of `text`, or
    None when there is none or its braces do not balance."""
    start = re.search(r"\bcontract\s*\{", text)
    if start is None:
        return None
    clauses, depth, current = [], 0, ""
    for character in text[start.end():]:
        if character == "}" and depth == 0:
            return clauses + ([current.strip()] if current.strip() else [])
        depth += (character == "{") - (character == "}")
        if character == ";" and depth == 0:
            clauses.append(current.strip())
            current = ""
        else:
            current += character
    return None


def _single_property_only(path, vocabulary):
    """The functions `path` declares with `vocabulary` and nothing else: its
    `requires` marker once and at least one of its `quant` clauses."""
    marker, keyword = vocabulary
    text = _uncommented(path.read_text(encoding="utf-8"))
    only, other = set(), set()
    for name, rest in re.findall(
            r"\bextern\s+fn\s+([A-Za-z_]\w*)(.*?)(?=\bextern\s+fn\b|\Z)", text, re.S):
        clauses = _contract_clauses(rest) or []
        quants = [c for c in clauses if re.match(r"quant\s+" + re.escape(keyword) + r"\b", c)]
        plain = [c for c in clauses if c not in quants]
        exact = quants and plain == ["requires " + marker]
        (only if exact else other).add(name)
    return only - other


def libc_placement_violations(repository, tracked=None):
    """Every (module, name) declaring a libc/POSIX function outside the libc crate.

    Scanned: every canonical corpus module and every contract source under `providers/`.
    A name is libc/POSIX when it is in the libc crate's generated name list or is
    declared by a module of the libc crate itself. Card W43-LIBC-CONTRACTS.
    A declaration of `SINGLE_PROPERTY_CRATES` in that crate's vocabulary alone is
    no second libc contract: it states no resource or effect clause.
    """
    repository = Path(repository).resolve()
    crate = (repository / LIBC_CRATE).resolve()
    names = libc_names(repository)
    modules = {path.resolve() for path in sources(repository, tracked).values()}
    providers = repository / "providers"
    if providers.is_dir():
        modules |= {path.resolve() for path in _walk(providers, _tracked_paths(repository, tracked))
                    if path.suffix in {".qcore", ".qv"} and path.is_file()}
    owned = [path for path in modules if path.is_relative_to(crate)]
    if not owned:
        raise ValueError(f"no contract module under {crate}")
    for path in owned:
        names |= set(declared_functions(path))
    violations = []
    for path in sorted(modules):
        if path.is_relative_to(crate):
            continue
        relative = path.relative_to(repository).as_posix()
        vocabulary = SINGLE_PROPERTY_CRATES.get("/".join(relative.split("/")[:2]))
        allowed = _single_property_only(path, vocabulary) if vocabulary else set()
        for name in declared_functions(path):
            if name in names and name not in allowed:
                violations.append((path.relative_to(repository).as_posix(), name))
    return violations


_INCLUDE = re.compile(r'^[ \t]*#[ \t]*include[ \t]+"([a-z0-9][a-z0-9_-]*):([a-z0-9_/-]+\.(?:qcore|qv))"[ \t]*;', re.M)
_INHERIT = re.compile(r"\bcontract\s+inherit\s+(?:([A-Za-z_]\w*)::)?([A-Za-z_]\w*)\s*;")


def _uncommented(text):
    return "\n".join(line.split("//", 1)[0] for line in text.split("\n"))


def libc_inheritance(repository, tracked=None):
    """Card CONTRACT-INHERIT-ADOPTION: how modules outside the libc crate take
    libc contracts by reference instead of restating them.

    Returns `(references, violations)`. A reference is `(module, child,
    "libc::NAME")` for every `contract inherit libc::NAME;`. It is admitted
    only when the module `#include`s a libc module the libc crate publishes
    (per the load-path manifest the corpus index names) and that module
    declares NAME; anything else is a violation row `(module, problem)`, as is
    an include of an unpublished libc module. The placement rule is thereby
    kept: the libc contract text stays in the libc crate, and the child names a
    Fluent Bit (or other) function, never a libc one (`libc_placement_violations`).
    """
    repository = Path(repository).resolve()
    crate = (repository / LIBC_CRATE).resolve()
    manifest = load_path(repository)
    published = set()
    if manifest is not None:
        for record in manifest["crates"]:
            if record["name"] == "quirin-provider-libc":
                published = set(record["published"])
    modules = {path.resolve() for path in sources(repository, tracked).values()}
    providers = repository / "providers"
    if providers.is_dir():
        modules |= {path.resolve() for path in _walk(providers, _tracked_paths(repository, tracked))
                    if path.suffix in {".qcore", ".qv"} and path.is_file()}
    references, violations = [], []
    for path in sorted(modules):
        if path.is_relative_to(crate):
            continue
        text = _uncommented(path.read_text())
        name = path.relative_to(repository).as_posix()
        included = set()
        for crate_name, module in _INCLUDE.findall(text):
            if crate_name != "quirin-provider-libc":
                continue
            if module not in published:
                violations.append((name, f"includes unpublished libc module {module}"))
                continue
            included |= set(declared_functions(crate / "contracts" / module))
        for match in _INHERIT.finditer(text):
            namespace, parent = match.groups()
            if namespace != "libc":
                continue
            children = re.findall(r"extern\s+fn\s+([A-Za-z_]\w*)", text[:match.start()])
            child = children[-1] if children else "?"
            references.append((name, child, f"libc::{parent}"))
            if parent not in included:
                violations.append((name, f"{child} inherits libc::{parent}, which no included libc module declares"))
    return references, violations
