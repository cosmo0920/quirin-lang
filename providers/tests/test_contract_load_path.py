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

"""Card CONTRACT-INHERIT-ADOPTION: the load-path manifest and include pins.

`providers/contracts.py` generates `providers/contract-load-path.json` from
Cargo metadata and each `quirin-provider-*` and (card
CONTRACT-INHERIT-QCORE-PROVIDER-NAMING) `qcore-provider-*` crate's
`NAMESPACE`/`PUBLISHED` constants, and computes a provider inventory's `includes` pins from it;
`providers/package.py build` installs the pinned texts, which `verify`
accepts. Synthetic trees exercise every refusal; one test reads the real
workspace.

Card W44-PROVIDER-RESOURCE-VIEW: each crate record carries its
`resource_view`, the owned modules the resource-contract loader accepts.
Synthetic trees use a stand-in for the loader (`loader_like`); the real
workspace test runs the loader itself, through the probe example.
"""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

HERE = Path(__file__).resolve().parents[1]


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


contracts = load("provider_contracts_load_path", HERE / "contracts.py")
package = load("provider_package_load_path", HERE / "package.py")

PARENT = ("module contract;\nextern fn free(ptr: ptr<mut, u8>) -> unit\ncontract {\n"
          "    requires resource_contract_v1;\n    ensures normal resource_released(ptr, nullable);\n"
          "    ensures normal resource_return_none();\n};\n")
CHILD = ('module contract;\n#include "quirin-provider-libc:libc/memory.qv";\n'
         "extern fn wrap_free(p: ptr<mut, u8>) -> unit contract inherit libc::free;\n")


# A module written for another checker: the stand-in loader refuses it, as the
# resource loader refuses lifecycle and observation vocabularies.
POLICY = ("module contract;\nextern fn policy_step(p: ptr<mut, u8>) -> unit\ncontract {\n"
          "    requires lifecycle_policy_fact;\n};\n")


def loader_like(root, load_path_file):
    """A stand-in for `contracts.loader_resource_views`: every owned module is
    accepted unless it requires `lifecycle_policy_fact`."""
    load_path_file = Path(load_path_file)
    manifest = json.loads(load_path_file.read_text())
    return {record["name"]: [
        module for module in record["modules"]
        if "lifecycle_policy_fact" not in
        (load_path_file.parent / record["contracts"] / module).read_text()]
        for record in manifest["crates"]}


def exclude(tree, crates, reader="readers/test_reader.rs", create_reader=True):
    """Write the reviewed exclusion record (card FQ-57) for a synthetic tree:
    `crates` maps a crate to `{module: vocabulary}` (or `{module: (vocabulary, reader)}`)."""
    repo_root = tree.root.parent
    rendered_crates = {}
    for crate, modules in crates.items():
        rendered_crates[crate] = {}
        for module, spec in modules.items():
            if isinstance(spec, tuple):
                vocabulary, mod_reader = spec
            else:
                vocabulary, mod_reader = spec, reader
            if create_reader and mod_reader and not mod_reader.startswith("/") and ".." not in Path(mod_reader).parts:
                reader_file = repo_root / mod_reader
                reader_file.parent.mkdir(parents=True, exist_ok=True)
                if not reader_file.exists():
                    reader_file.write_text("// synthetic reader\n", encoding="utf-8")
            rendered_crates[crate][module] = {"vocabulary": vocabulary, "reader": mod_reader}
    document = {"schema_version": contracts.EXCLUSIONS_SCHEMA, "rule": "test",
                "crates": rendered_crates}
    (tree.root / contracts.EXCLUSIONS).write_text(contracts.render_exclusions(document))


# Card FQ-57: a module meant as a resource contract (it selects
# `resource_contract_v1`) with a typo in a clause, which the resource loader
# refuses; and one whose selector itself is misspelt, so it claims no
# vocabulary at all.
TYPO = PARENT.replace("resource_released(ptr, nullable)", "resource_relased(ptr, nullable)")
SELECTOR_TYPO = PARENT.replace("resource_contract_v1", "resource_contrct_v1")


def loader_refusing_typos(root, load_path_file):
    """`loader_like`, refusing also a misspelt clause or selector, and
    reporting the refusal text as the probe does (`refused`)."""
    load_path_file = Path(load_path_file)
    manifest = json.loads(load_path_file.read_text())
    accepted = loader_like(root, load_path_file)
    result = {}
    for record in manifest["crates"]:
        view, refused = [], {}
        for module in record["modules"]:
            text = (load_path_file.parent / record["contracts"] / module).read_text()
            if module not in accepted[record["name"]]:
                refused[module] = "unsupported or duplicate requirement"
            elif "resource_relased" in text or "resource_contrct_v1" in text:
                refused[module] = f"{module}: unsupported postcondition"
            else:
                view.append(module)
        result[record["name"]] = {"resource_view": view, "bounds_view": [], "outer_view": [],
                                  "refused": refused}
    return result


# Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS: a bounds contract v1 module, which
# the resource loader refuses and the bounds loader accepts.
BOUNDS = ("module contract;\nextern fn get_meta_len(map: ptr<mut, u8>) -> u16\ncontract {\n"
          "    requires bounds_contract_v1;\n    quant checks map, Idx #i: 22 <= #i && #i < 24;\n};\n")


def loader_with_bounds(root, load_path_file):
    """A stand-in for both loaders: a module selecting `bounds_contract_v1`
    is in the bounds view only; `loader_like` decides the resource view."""
    load_path_file = Path(load_path_file)
    manifest = json.loads(load_path_file.read_text())
    resource = loader_like(root, load_path_file)
    result = {}
    for record in manifest["crates"]:
        texts = {module: (load_path_file.parent / record["contracts"] / module).read_text()
                 for module in record["modules"]}
        bounds = [m for m in record["modules"] if "bounds_contract_v1" in texts[m]]
        result[record["name"]] = {"resource_view": [m for m in resource[record["name"]]
                                                    if m not in bounds],
                                  "bounds_view": bounds}
    return result


def inventory_like(root, load_path_file):
    """A stand-in for `contracts.probe_inventories` (card CONTRACT-LOCKS):
    one declaration per `extern fn`, its clauses the `requires`/`ensures`
    lines up to the next declaration (an inheriting child gets its parent's
    count, as elaboration would give it), `contract inherit` edges as written,
    no premises and no binding pins. Card CONTRACT-COUNT-PINS-FROM-LOCKS: a
    module in its crate's recorded resource view puts every declaration in the
    `functions` table, any other module none; no declaration is anything but
    `extern fn`."""
    load_path_file = Path(load_path_file)
    manifest = json.loads(load_path_file.read_text())
    parent_clauses = PARENT.count("requires ") + PARENT.count("ensures ")
    result = {}
    for record in manifest["crates"]:
        modules = {}
        for module in record["modules"]:
            text = (load_path_file.parent / record["contracts"] / module).read_text()
            table = "functions" if module in record.get("resource_view", []) else None
            declarations, inherits = [], []
            for chunk in text.split("extern fn ")[1:]:
                name = chunk.split("(", 1)[0]
                if "contract inherit " in chunk:
                    parent = chunk.split("contract inherit ", 1)[1].split(";", 1)[0]
                    inherits.append({"child": name, "parent": parent})
                    clauses = parent_clauses
                else:
                    clauses = chunk.count("requires ") + chunk.count("ensures ")
                mode = {"parameters": [], "result": "none"} if table else None
                declarations.append({"name": name, "clauses": clauses, "resource_table": table,
                                     "resource_mode": mode})
            modules[module] = {"declarations": declarations, "inherits": inherits,
                               "premises": {}, "premise_bindings": [],
                               "other_declarations": []}
        result[record["name"]] = modules
    return result


def lib_rs(namespace, published):
    items = ", ".join(f'"{m}"' for m in published)
    return (f'pub const NAMESPACE: &str = "{namespace}";\n'
            f"pub const PUBLISHED: &[&str] = &[{items}];\n")


class Tree:
    """Two data crates and (card CONTRACT-INHERIT-QCORE-PROVIDER-NAMING) one
    executable crate, `qcore-provider-exe`, whose constants live in
    `src/main.rs` and which inherits from libc like the real librdkafka and
    libevent crates; plus a package named `other-provider-x`, whose prefix is
    not admitted, and the conformance harness, which owns no contracts."""

    def __init__(self, root):
        self.root = Path(root) / "providers"
        self.crate("quirin-provider-libc", "libc", ["libc/memory.qv"], {"libc/memory.qv": PARENT})
        self.crate("quirin-provider-app", "app", [], {"app/wrap.qcore": CHILD})
        self.crate("qcore-provider-exe", "exe", [], {"exe/wrap.qcore": CHILD}, binary=True)
        (self.root / "conformance/src").mkdir(parents=True)
        (self.root / "quirin-provider-plugin/src").mkdir(parents=True)

    def crate(self, name, namespace, published, modules, binary=False):
        directory = self.root / name
        (directory / "src").mkdir(parents=True, exist_ok=True)
        (directory / ("src/main.rs" if binary else "src/lib.rs")).write_text(lib_rs(namespace, published))
        for module, text in modules.items():
            path = directory / "contracts" / module
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)

    def metadata(
        self,
        app_dependencies=(
            {"name": "quirin-provider-libc", "kind": None},
            {"name": "quirin-provider-plugin", "kind": None},
        ),
    ):
        def package(name, dependencies, binary=False, directory=None):
            directory = self.root / (directory or name)
            source = directory / ("src/main.rs" if binary else "src/lib.rs")
            return {"name": name, "version": "0.1.0",
                    "manifest_path": str(directory / "Cargo.toml"),
                    "targets": [{"kind": ["bin" if binary else "lib"], "src_path": str(source)}],
                    "dependencies": list(dependencies)}
        sdk = {"name": "quirin-provider-plugin", "kind": None}
        libc = [{"name": "quirin-provider-libc", "kind": None}, sdk]
        return {"packages": [
            package("quirin-provider-libc", [sdk]),
            package("quirin-provider-app", app_dependencies),
            package("qcore-provider-exe", libc, binary=True),
            package("other-provider-x", libc),
            package("qcore-provider-conformance", libc, directory="conformance"),
            # Card W45-USER-CONTRACT-PLUGINS: the SDK owns no contracts.
            package("quirin-provider-plugin", [], directory="quirin-provider-plugin"),
        ]}


class LoadPathManifest(unittest.TestCase):
    def test_exact_owner_selector_admits_new_spelling_without_broadening_owner(self):
        # A legacy `.qcore` selector admits its own `.qv` spelling, and no
        # other stem (the pre-f4018a92 intent; the migration collapsed both
        # assertions onto the `.qv` spelling, leaving the legacy branch unexercised).
        selector = ("fluent_bit/busy_state.qcore",)
        self.assertTrue(contracts.owned("fluent_bit/busy_state.qcore", selector))
        self.assertTrue(contracts.owned("fluent_bit/busy_state.qv", selector))
        self.assertFalse(contracts.owned("fluent_bit/busy_state_extra.qv", selector))
        selector = ("fluent_bit/busy_state.qv",)
        self.assertTrue(contracts.owned("fluent_bit/busy_state.qv", selector))
        self.assertFalse(contracts.owned("fluent_bit/busy_state.qcore", selector))
        self.assertFalse(contracts.owned("fluent_bit/busy_state_extra.qv", selector))

    def test_generated_from_metadata_and_constants(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            manifest = contracts.load_path_manifest(tree.root, tree.metadata())
            self.assertEqual([c["name"] for c in manifest["crates"]],
                             ["qcore-provider-exe", "quirin-provider-app", "quirin-provider-libc"])
            exe, app, libc = manifest["crates"]
            self.assertEqual(exe["namespace"], "exe")
            self.assertEqual(exe["dependencies"], ["quirin-provider-libc"])
            self.assertEqual(exe["modules"], ["exe/wrap.qcore"])
            self.assertEqual(app["dependencies"], ["quirin-provider-libc"])
            self.assertEqual(app["namespace"], "app")
            self.assertEqual(libc["published"],
                             {"libc/memory.qv": hashlib.sha256(PARENT.encode()).hexdigest()})
            self.assertEqual(libc["contracts"], "quirin-provider-libc/contracts")

    def test_qv_published_module_and_include_pin_keep_exact_paths(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            (tree.root / "quirin-provider-libc/contracts/libc/memory.qv").unlink()
            (tree.root / "quirin-provider-app/contracts/app/wrap.qcore").unlink()
            tree.crate("quirin-provider-libc", "libc", ["libc/memory.qv"],
                       {"libc/memory.qv": PARENT})
            child = CHILD.replace("memory.qcore", "memory.qv")
            tree.crate("quirin-provider-app", "app", [], {"app/wrap.qv": child})
            manifest = contracts.load_path_manifest(tree.root, tree.metadata())
            libc = manifest["crates"][2]
            self.assertEqual(libc["modules"], ["libc/memory.qv"])
            self.assertEqual(libc["published"],
                             {"libc/memory.qv": hashlib.sha256(PARENT.encode()).hexdigest()})
            pins = contracts.include_pins(
                contracts.files(tree.root / "quirin-provider-app/contracts"), manifest, tree.root)
            self.assertEqual(pins["quirin-provider-libc:libc/memory.qv"]["module"],
                             "libc/memory.qv")

    def test_dual_extension_same_stem_is_refused_before_manifest_selection(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            # The fixture already owns `libc/memory.qv`; the legacy spelling
            # of the same stem beside it is the ambiguous pair (EXT-01).
            owned_qv = tree.root / "quirin-provider-libc/contracts/libc/memory.qv"
            self.assertTrue(owned_qv.is_file())
            sibling = owned_qv.with_suffix(".qcore")
            self.assertFalse(sibling.exists())
            sibling.write_text(PARENT)
            with self.assertRaisesRegex(ValueError, "ambiguous contract asset stem"):
                contracts.load_path_manifest(tree.root, tree.metadata())

    def test_dev_and_build_dependencies_are_not_contract_edges(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            metadata = tree.metadata((
                {"name": "quirin-provider-libc", "kind": "dev"},
                {"name": "quirin-provider-plugin", "kind": None},
            ))
            app = contracts.load_path_manifest(tree.root, metadata)["crates"][1]
            self.assertEqual(app["name"], "quirin-provider-app")
            self.assertEqual(app["dependencies"], [])

    def test_both_prefixes_derive_and_a_shared_namespace_is_refused(self):
        """Card CONTRACT-INHERIT-QCORE-PROVIDER-NAMING (option B): exactly two
        prefixes derive a namespace; a crate under each prefix with the same
        remainder derives one namespace twice and is refused; an executable
        crate records its constants in `src/main.rs`; a recorded namespace
        must still be the derived one; the conformance harness is not a
        contract crate, and may not grow a contract tree."""
        self.assertEqual(contracts.derive_namespace("quirin-provider-fluent-bit"), "fluent_bit")
        self.assertEqual(contracts.derive_namespace("qcore-provider-librdkafka"), "librdkafka")
        self.assertEqual(contracts.derive_namespace("qcore-provider-libevent"), "libevent")
        for refused in ("other-provider-x", "qcore-provider-", "qcore-provider-1x", "libc"):
            self.assertIsNone(contracts.derive_namespace(refused), refused)
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            tree.crate("qcore-provider-libc", "libc", [], {"libc/other.qcore": PARENT}, binary=True)
            metadata = tree.metadata()
            metadata["packages"].append({
                "name": "qcore-provider-libc", "version": "0.1.0",
                "manifest_path": str(tree.root / "qcore-provider-libc/Cargo.toml"),
                "targets": [{"kind": ["bin"],
                             "src_path": str(tree.root / "qcore-provider-libc/src/main.rs")}],
                "dependencies": [{"name": "quirin-provider-plugin", "kind": None}]})
            with self.assertRaisesRegex(ValueError, "namespace 'libc' is also derived by"):
                contracts.load_path_manifest(tree.root, metadata)
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            (tree.root / "qcore-provider-exe/src/main.rs").write_text(lib_rs("other", []))
            with self.assertRaisesRegex(ValueError, "not the derived"):
                contracts.load_path_manifest(tree.root, tree.metadata())
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            (tree.root / "conformance/contracts").mkdir()
            with self.assertRaisesRegex(ValueError, "owning no contracts"):
                contracts.load_path_manifest(tree.root, tree.metadata())

    def test_recorded_constants_are_checked(self):
        cases = [
            ("other", ["libc/memory.qv"], "not the derived"),
            ("libc", ["libc/absent.qcore"], "does not own"),
            ("libc", ["libc/memory.qv", "libc/memory.qv"], "sorted and unique"),
        ]
        for namespace, published, message in cases:
            with self.subTest(message=message), tempfile.TemporaryDirectory() as temporary:
                tree = Tree(temporary)
                (tree.root / "quirin-provider-libc/src/lib.rs").write_text(lib_rs(namespace, published))
                with self.assertRaisesRegex(ValueError, message):
                    contracts.load_path_manifest(tree.root, tree.metadata())
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            (tree.root / "quirin-provider-libc/src/lib.rs").write_text("// nothing recorded\n")
            with self.assertRaisesRegex(ValueError, "one NAMESPACE"):
                contracts.load_path_manifest(tree.root, tree.metadata())

    def test_stale_manifest_is_refused_and_sync_rewrites_it(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            metadata = tree.metadata()
            contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                         views=loader_like)
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_like)
            (tree.root / "quirin-provider-libc/contracts/libc/memory.qv").write_text(
                PARENT.replace("nullable", "nonnull"))
            with self.assertRaisesRegex(ValueError, "stale"):
                contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_like)

    def test_resource_views_are_generated_by_sync_and_checked(self):
        """A view is the loader's, never a hand list: `sync` writes it, and
        `check` refuses a view that declares a module the loader refuses,
        omits one it accepts, or is missing."""
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            tree.crate("quirin-provider-app", "app", [], {"app/policy.qcore": POLICY})
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": "source-policy"}})
            metadata = tree.metadata()
            written = contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                                   views=loader_like)
            views = {c["name"]: c["resource_view"] for c in written["crates"]}
            self.assertEqual(views, {"qcore-provider-exe": ["exe/wrap.qcore"],
                                     "quirin-provider-app": ["app/wrap.qcore"],
                                     "quirin-provider-libc": ["libc/memory.qv"]})
            load_path_file = tree.root / "contract-load-path.json"
            self.assertEqual(json.loads(load_path_file.read_text()), written)
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_like)
            good = load_path_file.read_bytes()

            def declare(view):
                manifest = json.loads(good)
                for record in manifest["crates"]:
                    if record["name"] == "quirin-provider-app":
                        if view is None:
                            del record["resource_view"]
                        else:
                            record["resource_view"] = view
                load_path_file.write_text(json.dumps(manifest, indent=2) + "\n")

            cases = [
                (["app/policy.qcore", "app/wrap.qcore"],
                 r"quirin-provider-app declares modules the resource loader refuses: "
                 r"\['app/policy.qcore'\]"),
                ([], r"quirin-provider-app omits modules the resource loader accepts: "
                     r"\['app/wrap.qcore'\]"),
                (None, "quirin-provider-app declares no resource view"),
            ]
            for view, message in cases:
                with self.subTest(view=view):
                    declare(view)
                    with self.assertRaisesRegex(ValueError, message):
                        contracts.maintain_load_path(tree.root, metadata=metadata,
                                                     views=loader_like)
            # Restored by rewriting the bytes; the round trip is exact.
            load_path_file.write_bytes(good)
            self.assertEqual(load_path_file.read_bytes(), good)
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_like)

    def test_a_refused_module_is_classified_or_sync_and_check_fail(self):
        """Card FQ-57 (W44-RESOURCE-VIEW-REFUSAL-UNCLASSIFIED): a module in no
        view is either recorded as another vocabulary or refused, by `sync`
        and by `check`; a module that claims the resource vocabulary is never
        excluded; and classification changes no view."""
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            tree.crate("quirin-provider-app", "app", [], {"app/policy.qcore": POLICY,
                                                          "app/release.qv": PARENT})
            metadata = tree.metadata()
            path = tree.root / contracts.LOAD_PATH
            # Positive control: the policy module recorded; sync and check pass,
            # and the views are exactly the loader's.
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": "source-policy"}})
            written = contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                                   views=loader_refusing_typos)
            self.assertEqual({c["name"]: c["resource_view"] for c in written["crates"]},
                             {"qcore-provider-exe": ["exe/wrap.qcore"],
                              "quirin-provider-app": ["app/release.qv", "app/wrap.qcore"],
                              "quirin-provider-libc": ["libc/memory.qv"]})
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)
            good = path.read_bytes()
            exclusions = (tree.root / contracts.EXCLUSIONS).read_bytes()

            def both_refuse(message, new_module=False):
                """`sync` and `check` both refuse, and nothing is written. A
                module new to the tree makes `check` refuse the manifest as
                stale first; `sync` then names the defect."""
                for sync in (True, False):
                    with self.subTest(sync=sync, message=message):
                        with self.assertRaisesRegex(
                                ValueError, "stale contract load-path manifest"
                                if new_module and not sync else message):
                            contracts.maintain_load_path(tree.root, sync=sync, metadata=metadata,
                                                         views=loader_refusing_typos)
                        self.assertEqual(path.read_bytes(), good)

            # Negative control: the same module unrecorded is unclassified.
            (tree.root / contracts.EXCLUSIONS).unlink()
            both_refuse(r"quirin-provider-app:app/policy.qcore is in no loader's view and is "
                        r"not recorded")
            (tree.root / contracts.EXCLUSIONS).write_bytes(exclusions)
            # A typo'd resource module fails, recorded or not, with the
            # loader's refusal text: added as a new module, and as an edit of
            # a module the view already holds.
            module = tree.root / "quirin-provider-app/contracts/app/typo.qv"
            module.write_text(TYPO)
            both_refuse(r"quirin-provider-app:app/typo.qv claims the resource vocabulary but "
                        r"the resource loader refuses it \(resource loader: app/typo.qv: "
                        r"unsupported postcondition\)", new_module=True)
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": "source-policy",
                                                   "app/typo.qv": "lifecycle"}})
            both_refuse(r"app/typo.qv claims the resource vocabulary", new_module=True)
            (tree.root / contracts.EXCLUSIONS).write_bytes(exclusions)
            # A misspelt selector claims nothing, so it is unclassified.
            module.write_text(SELECTOR_TYPO)
            both_refuse(r"quirin-provider-app:app/typo.qv is in no loader's view and is not "
                        r"recorded", new_module=True)
            module.unlink()
            wrap = tree.root / "quirin-provider-app/contracts/app/release.qv"
            original = wrap.read_bytes()
            wrap.write_text(TYPO)
            both_refuse(r"quirin-provider-app:app/release.qv claims the resource vocabulary but "
                        r"the resource loader refuses it")
            wrap.write_bytes(original)
            self.assertEqual(wrap.read_bytes(), original)
            # Stale or malformed exclusions are refused.
            cases = [
                ({"quirin-provider-app": {"app/policy.qcore": "source-policy",
                                          "app/wrap.qcore": "lifecycle"}},
                 r"excludes quirin-provider-app:app/wrap.qcore, which a loader accepts"),
                ({"quirin-provider-app": {"app/policy.qcore": "source-policy",
                                          "app/absent.qv": "lifecycle"}},
                 r"names quirin-provider-app:app/absent.qv, which quirin-provider-app does "
                 r"not own"),
                ({"quirin-provider-app": {"app/policy.qcore": "source-policy"},
                  "quirin-provider-gone": {"gone/a.qv": "lifecycle"}},
                 r"names quirin-provider-gone, which is not on the load path"),
                ({"quirin-provider-app": {"app/policy.qcore": "made-up"}},
                 r"app/policy.qcore needs a vocabulary of"),
            ]
            for crates, message in cases:
                exclude(tree, crates)
                both_refuse(message)
            (tree.root / contracts.EXCLUSIONS).write_text(
                json.dumps(json.loads(exclusions), indent=4))
            both_refuse("not in canonical form")
            (tree.root / contracts.EXCLUSIONS).write_bytes(exclusions)
            self.assertEqual((tree.root / contracts.EXCLUSIONS).read_bytes(), exclusions)
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)

    def test_classification_matches_the_lean_table(self):
        """Card FQ-57: `classify_module` row for row as Lean
        `QCore.ResourceViewClassification.classify_table`."""
        table = {
            (True, True, True): "stale-exclusion", (True, True, False): "view",
            (True, False, True): "stale-exclusion", (True, False, False): "view",
            (False, True, True): "malformed-resource", (False, True, False): "malformed-resource",
            (False, False, True): "excluded", (False, False, False): "unclassified",
        }
        for row, expected in table.items():
            with self.subTest(row=row):
                self.assertEqual(contracts.classify_module(*row), expected)

    def test_resource_vocabulary_claim_is_read_outside_comments(self):
        self.assertTrue(contracts.claims_resource_vocabulary(PARENT))
        self.assertTrue(contracts.claims_resource_vocabulary(CHILD))
        self.assertTrue(contracts.claims_resource_vocabulary(TYPO))
        self.assertFalse(contracts.claims_resource_vocabulary(SELECTOR_TYPO))
        self.assertFalse(contracts.claims_resource_vocabulary(POLICY))
        self.assertFalse(contracts.claims_resource_vocabulary(
            "// No resource_contract_v1 marker; no contract inherit.\n" + POLICY))
        self.assertFalse(contracts.claims_resource_vocabulary(
            "/* requires resource_contract_v1; */\n" + POLICY))

    def test_exclusion_vocabulary_probes_and_reader_checks(self):
        """Card RESOURCE-VIEW-EXCLUSION-VOCABULARY-UNCHECKED: every recorded
        exclusion's `reader` path must exist (and be git-tracked in a repo) and
        its module must satisfy the structural probe for its recorded
        vocabulary; unknown vocabularies, missing/untracked readers, empty or
        malformed modules, and vocabulary mismatches all fail closed."""
        import subprocess
        # Every registered vocabulary has a matching structural probe.
        self.assertEqual(set(contracts.EXCLUSION_VOCABULARY_PROBES),
                         set(contracts.EXCLUSION_VOCABULARIES))
        samples = {
            "allocator-profile": (
                "module contract;\n"
                "extern fn alloc_x(n: usize) -> ptr<mut, u8>\ncontract {\n"
                "    requires ordinary_allocator_profile == 1;\n"
                "    ensures normal result_null == 0;\n};\n"
            ),
            "callee-effect": (
                "module contract;\n"
                "extern fn eff_x() -> unit\ncontract {\n"
                '    ensures normal callee == "calloc";\n'
                "    ensures normal result_zero_filled == 1;\n};\n"
            ),
            "declared-model": (
                "module contract;\n"
                "extern fn model_x() -> i32\ncontract {\n"
                "    quant condition entry #ok(#x: integer) = (#x == 0);\n};\n"
            ),
            "language-corpus": (
                "module contract;\n"
                "quant axis credits : credit<Count<Item>>;\n"
                "extern fn keep_credit(c: quant<n where n := 1> use one) -> unit\ncontract {\n"
                "    requires caller_owns_credit;\n};\n"
            ),
            "lifecycle": (
                "module contract;\n"
                "resource type Handle {\n"
                "    repr: ptr<mut, u8>;\n"
                "    destructor: handle_close noexcept;\n}\n"
                "extern fn handle_close(h: own<Handle> use one) -> unit\ncontract {\n"
                "    ensures normal handle_closed;\n};\n"
            ),
            "observation": (
                "module contract;\n"
                "extern fn obs_x() -> unit\ncontract {\n"
                "    ensures normal observed_count == 1;\n};\n"
            ),
            "source-policy": POLICY,
        }
        # Positive: every vocabulary sample passes its own structural probe.
        for vocab, text in samples.items():
            with self.subTest(positive_vocab=vocab):
                self.assertIsNone(contracts.probe_exclusion_vocabulary(vocab, text))

        # Negative: unknown vocabulary, empty, missing header, unbalanced braces,
        # empty contract block, and cross-vocabulary mismatches all fail closed.
        self.assertIsNotNone(contracts.probe_exclusion_vocabulary("unknown-vocab", POLICY))
        for bad_name, bad_text in (
            ("empty", ""),
            ("comments-only", "// just a comment\n"),
            ("no-module-header", "extern fn f() -> unit contract { ensures normal ok; };\n"),
            ("unbalanced-brace", "module contract;\nextern fn f() -> unit contract { ensures normal ok;\n"),
            ("empty-contract", "module contract;\nextern fn f() -> unit contract { };\n"),
            ("no-extern-fn", "module contract;\nerror E { Bad; }\n"),
        ):
            for vocab in samples:
                with self.subTest(bad=bad_name, vocab=vocab):
                    self.assertIsNotNone(contracts.probe_exclusion_vocabulary(vocab, bad_text))

        # Cross-vocabulary mismatches: POLICY (source-policy) fails every other probe,
        # and callee-effect fails observation and source-policy.
        for other in set(samples) - {"source-policy"}:
            with self.subTest(policy_as=other):
                self.assertIsNotNone(contracts.probe_exclusion_vocabulary(other, POLICY))
        self.assertIsNotNone(
            contracts.probe_exclusion_vocabulary("observation", samples["callee-effect"]))
        self.assertIsNotNone(
            contracts.probe_exclusion_vocabulary("source-policy", samples["callee-effect"]))
        self.assertIsNotNone(
            contracts.probe_exclusion_vocabulary("source-policy", samples["allocator-profile"]))
        self.assertIsNotNone(
            contracts.probe_exclusion_vocabulary("source-policy", samples["lifecycle"]))

        # End-to-end check on a git-initialized synthetic tree:
        # missing reader, untracked reader, traversal reader, unknown vocab,
        # and vocabulary mismatch all fail `maintain_load_path` (both sync and check).
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            tree.crate("quirin-provider-app", "app", [], {"app/policy.qcore": POLICY})
            metadata = tree.metadata()
            repo_root = tree.root.parent
            reader_rel = "readers/policy_reader.rs"
            reader_path = repo_root / reader_rel
            reader_path.parent.mkdir(parents=True, exist_ok=True)
            reader_path.write_text("// tracked reader\n", encoding="utf-8")
            subprocess.run(["git", "-C", str(repo_root), "init", "-q"], check=True)
            subprocess.run(["git", "-C", str(repo_root), "add", reader_rel], check=True)

            # Positive: tracked reader + matching vocabulary passes sync and check.
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": ("source-policy", reader_rel)}},
                    create_reader=False)
            contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                         views=loader_refusing_typos)
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)

            # Negative 1: missing reader path fails check.
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": ("source-policy", "readers/missing.rs")}},
                    create_reader=False)
            with self.assertRaisesRegex(ValueError, r"reader path `readers/missing.rs` does not exist"):
                contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)

            # Negative 2: existing but untracked reader file fails check in git repo.
            untracked_rel = "readers/untracked.rs"
            (repo_root / untracked_rel).write_text("// untracked\n", encoding="utf-8")
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": ("source-policy", untracked_rel)}},
                    create_reader=False)
            with self.assertRaisesRegex(ValueError, r"reader path `readers/untracked.rs` is not tracked by git"):
                contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)

            # Negative 3: path traversal reader fails check.
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": ("source-policy", "../escape.rs")}},
                    create_reader=False)
            with self.assertRaisesRegex(ValueError, r"must not contain traversal"):
                contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)

            # Negative 4: unknown vocabulary fails check.
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": ("bogus-vocab", reader_rel)}},
                    create_reader=False)
            with self.assertRaisesRegex(ValueError, r"needs a vocabulary of"):
                contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)

            # Negative 5: mismatched vocabulary syntax (POLICY recorded as lifecycle) fails check.
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": ("lifecycle", reader_rel)}},
                    create_reader=False)
            with self.assertRaisesRegex(ValueError, r"app/policy\.qcore \(lifecycle\): lifecycle module must declare"):
                contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)

            # Restore valid exclusion and confirm check passes again.
            exclude(tree, {"quirin-provider-app": {"app/policy.qcore": ("source-policy", reader_rel)}},
                    create_reader=False)
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_refusing_typos)

    def test_bounds_views_are_generated_by_sync_and_checked(self):
        """Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS: the bounds view is the
        bounds loader's, written by `sync` beside the resource view, checked by
        `check`, and disjoint from the resource view."""
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            tree.crate("quirin-provider-app", "app", [], {"app/meta.qv": BOUNDS})
            metadata = tree.metadata()
            written = contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                                   views=loader_with_bounds)
            bounds = {c["name"]: c["bounds_view"] for c in written["crates"]}
            resource = {c["name"]: c["resource_view"] for c in written["crates"]}
            self.assertEqual(bounds, {"qcore-provider-exe": [], "quirin-provider-app": ["app/meta.qv"],
                                      "quirin-provider-libc": []})
            self.assertEqual(resource["quirin-provider-app"], ["app/wrap.qcore"])
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_with_bounds)
            load_path_file = tree.root / "contract-load-path.json"
            good = load_path_file.read_bytes()

            def declare(key, view):
                manifest = json.loads(good)
                for record in manifest["crates"]:
                    if record["name"] == "quirin-provider-app":
                        if view is None:
                            del record[key]
                        else:
                            record[key] = view
                load_path_file.write_text(json.dumps(manifest, indent=2) + "\n")

            cases = [
                ("bounds_view", [], r"quirin-provider-app omits modules the bounds loader accepts: "
                                    r"\['app/meta.qv'\]"),
                ("bounds_view", None, "quirin-provider-app declares no bounds view"),
                ("resource_view", ["app/meta.qv", "app/wrap.qcore"],
                 r"quirin-provider-app declares modules the resource loader refuses: "
                 r"\['app/meta.qv'\]"),
            ]
            for key, view, message in cases:
                with self.subTest(key=key, view=view):
                    declare(key, view)
                    with self.assertRaisesRegex(ValueError, message):
                        contracts.maintain_load_path(tree.root, metadata=metadata,
                                                     views=loader_with_bounds)
            load_path_file.write_bytes(good)
            self.assertEqual(load_path_file.read_bytes(), good)

            def both(root, load_path_file):
                views = loader_with_bounds(root, load_path_file)
                views["quirin-provider-app"]["resource_view"] = ["app/meta.qv", "app/wrap.qcore"]
                return views

            with self.assertRaisesRegex(ValueError, "in both the resource and the bounds view"):
                contracts.maintain_load_path(tree.root, sync=True, metadata=metadata, views=both)

    def test_a_probe_failure_or_an_unowned_view_is_an_error_not_an_empty_view(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            metadata = tree.metadata()
            path = tree.root / contracts.LOAD_PATH
            contracts.maintain_load_path(tree.root, sync=True, metadata=metadata, views=loader_like)
            good = path.read_bytes()

            def interrupted(root, candidate):
                self.assertNotEqual(candidate, path)
                self.assertEqual(candidate.parent, path.parent)
                self.assertEqual(path.read_bytes(), good)
                raise ValueError("interrupted probe")

            with self.assertRaisesRegex(ValueError, "interrupted probe"):
                contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                             views=interrupted)
            self.assertEqual(path.read_bytes(), good)
            # No repository workspace above this tree: the probe cannot run.
            with self.assertRaisesRegex(ValueError, "resource view probe failed"):
                contracts.maintain_load_path(tree.root, sync=True, metadata=metadata)

            def unowned(root, load_path_file):
                views = loader_like(root, load_path_file)
                views["quirin-provider-libc"] = ["libc/absent.qcore"]
                return views

            with self.assertRaisesRegex(ValueError, "not sorted, unique and owned"):
                contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                             views=unowned)

            def partial(root, load_path_file):
                views = loader_like(root, load_path_file)
                del views["quirin-provider-libc"]
                return views

            with self.assertRaisesRegex(ValueError, "not the load path's"):
                contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                             views=partial)
            self.assertEqual(path.read_bytes(), good)
            contracts.maintain_load_path(tree.root, metadata=metadata, views=loader_like)

    def test_include_pins_install_and_verify(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            load_path = contracts.maintain_load_path(tree.root, sync=True, metadata=tree.metadata(),
                                                     views=loader_like)
            provider = {"app/wrap.qcore": tree.root / "quirin-provider-app/contracts/app/wrap.qcore"}
            pins = contracts.include_pins(provider, load_path, tree.root)
            key = "quirin-provider-libc:libc/memory.qv"
            self.assertEqual(list(pins), [key])
            self.assertEqual(pins[key]["sha256"], hashlib.sha256(PARENT.encode()).hexdigest())
            built = Path(temporary) / "qcore.example"
            (built / "contracts/app").mkdir(parents=True)
            (built / "contracts/app/wrap.qcore").write_text(CHILD)
            inventory = {"schema_version": 1, "plugin_id": "qcore.example",
                         "contracts": {"contracts/app/wrap.qcore": hashlib.sha256(CHILD.encode()).hexdigest()},
                         "includes": pins}
            self.assertEqual(package.install_includes(built, inventory, tree.root), 1)
            found = package.installed_contract_files(built)
            self.assertEqual(package.verify_contract_includes(built, inventory, found), 1)
            # A parent that changed after pinning is refused at build time.
            (tree.root / "quirin-provider-libc/contracts/libc/memory.qv").write_text("changed")
            with self.assertRaisesRegex(ValueError, "changed since it was pinned"):
                package.install_includes(Path(temporary) / "again", inventory, tree.root)

    def test_an_unpublished_or_unknown_include_is_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            (tree.root / "quirin-provider-libc/src/lib.rs").write_text(lib_rs("libc", []))
            load_path = contracts.load_path_manifest(tree.root, tree.metadata())
            provider = {"app/wrap.qcore": tree.root / "quirin-provider-app/contracts/app/wrap.qcore"}
            with self.assertRaisesRegex(ValueError, "not a published load-path module"):
                contracts.include_pins(provider, load_path, tree.root)
            with self.assertRaisesRegex(ValueError, "not a published load-path module"):
                contracts.include_pins(provider, {"schema_version": 1, "crates": []}, tree.root)

    def test_inventory_locks_are_generated_by_sync_and_checked(self):
        """Card CONTRACT-LOCKS: `sync` writes one `contract-inventory.lock` per
        load-path crate; `check` refuses a contract changed without its lock, a
        lock changed without its contract, a missing lock, a lock outside every
        load-path crate and a probe that does not describe exactly the tree."""
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            metadata = tree.metadata()
            load_path = contracts.maintain_load_path(tree.root, sync=True, metadata=metadata,
                                                     views=loader_like)
            rows = contracts.maintain_inventory_locks(tree.root, load_path, sync=True,
                                                      probe=inventory_like)
            self.assertEqual([(r["crate"], r["files"], r["declarations"], r["clauses"])
                              for r in rows],
                             [("qcore-provider-exe", 1, 1, 3), ("quirin-provider-app", 1, 1, 3),
                              ("quirin-provider-libc", 1, 1, 3)])
            lock_file = tree.root / "quirin-provider-app" / contracts.INVENTORY_LOCK
            lock = json.loads(lock_file.read_text())
            source = tree.root / "quirin-provider-app/contracts/app/wrap.qcore"
            self.assertEqual(lock["crate"], "quirin-provider-app")
            self.assertEqual(lock["resource_view"], ["app/wrap.qcore"])
            self.assertEqual((lock["bounds_view"], lock["outer_view"]), ([], []))
            self.assertEqual(lock["files"]["app/wrap.qcore"], {
                "sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
                "declaration_count": 1, "clause_count": 3,
                "declarations": [{"name": "wrap_free", "clauses": 3,
                                  "resource_table": "functions",
                                  "resource_mode": {"parameters": [], "result": "none"}}],
                "inherits": [{"child": "wrap_free", "parent": "libc::free"}],
                "premises": {}, "premise_bindings": [], "other_declarations": []})
            self.assertEqual(lock_file.read_text(), contracts.canonical(lock))
            contracts.maintain_inventory_locks(tree.root, load_path, probe=inventory_like)

            good_lock, good_source = lock_file.read_bytes(), source.read_bytes()
            mutations = [
                (source, good_source + b"// a comment changes the digest\n",
                 r"stale contract inventory lock: .*app/wrap.qcore differs in \['sha256'\]"),
                (lock_file, good_lock.replace(b'"clauses": 3', b'"clauses": 4'),
                 r"app/wrap.qcore differs in \['declarations'\]"),
                (lock_file, good_lock.replace(b'"resource_table": "functions"',
                                              b'"resource_table": "retaining"'),
                 r"app/wrap.qcore differs in \['declarations'\]"),
                (lock_file, good_lock.replace(b'"libc::free"', b'"libc::malloc"'),
                 r"app/wrap.qcore differs in \['inherits'\]"),
                (lock_file, good_lock.replace(b'"app/wrap.qcore"\n  ]', b'\n  ]'),
                 "resource_view differs"),
                (lock_file, good_lock.replace(b"\n", b"\r\n"), "byte form differs"),
            ]
            for path, mutated, message in mutations:
                with self.subTest(message=message):
                    original = path.read_bytes()
                    self.assertNotEqual(mutated, original)
                    path.write_bytes(mutated)
                    try:
                        with self.assertRaisesRegex(ValueError, message):
                            contracts.maintain_inventory_locks(tree.root, load_path,
                                                               probe=inventory_like)
                    finally:
                        # Restored by rewriting the bytes; the round trip is exact.
                        path.write_bytes(original)
                    self.assertEqual(path.read_bytes(), original)

            lock_file.unlink()
            with self.assertRaisesRegex(ValueError, "missing contract inventory lock"):
                contracts.maintain_inventory_locks(tree.root, load_path, probe=inventory_like)
            lock_file.write_bytes(good_lock)
            stray = tree.root / "conformance" / contracts.INVENTORY_LOCK
            stray.write_text("{}\n")
            with self.assertRaisesRegex(ValueError, "outside a load-path crate"):
                contracts.maintain_inventory_locks(tree.root, load_path, probe=inventory_like)
            stray.unlink()

            def missing_module(root, load_path_file):
                facts = inventory_like(root, load_path_file)
                facts["quirin-provider-app"].pop("app/wrap.qcore")
                return facts

            def missing_crate(root, load_path_file):
                facts = inventory_like(root, load_path_file)
                facts.pop("qcore-provider-exe")
                return facts

            # Card CONTRACT-COUNT-PINS-FROM-LOCKS: the inventory probe's tables
            # must agree with the provider probe's resource view, one table set
            # per module, and name only the loader's four tables.
            def tables(*values, mode=None):
                def probe(root, load_path_file):
                    facts = inventory_like(root, load_path_file)
                    declarations = facts["quirin-provider-app"]["app/wrap.qcore"]["declarations"]
                    for declaration, value in zip(declarations, values):
                        declaration["resource_table"] = value
                        declaration["resource_mode"] = mode
                    return facts
                return probe

            def other_declaration(root, load_path_file):
                facts = inventory_like(root, load_path_file)
                facts["quirin-provider-app"]["app/wrap.qcore"]["other_declarations"] = ["Kind"]
                return facts

            with self.assertRaisesRegex(ValueError, "not the contract files"):
                contracts.maintain_inventory_locks(tree.root, load_path, probe=missing_module)
            with self.assertRaisesRegex(ValueError, "not the load path's"):
                contracts.maintain_inventory_locks(tree.root, load_path, probe=missing_crate)
            for probe, message in [(tables(None), "resource view and the inventory probe"),
                                   (tables("function"), "inventory probe gives resource tables"),
                                   (tables("functions"), "resource mode outside the function map"),
                                   (tables("retaining", mode={"parameters": []}),
                                    "resource mode outside the function map"),
                                   (other_declaration, "resource view and the inventory probe")]:
                with self.subTest(message=message):
                    with self.assertRaisesRegex(ValueError, message):
                        contracts.maintain_inventory_locks(tree.root, load_path, probe=probe)
            contracts.maintain_inventory_locks(tree.root, load_path, probe=inventory_like)

    def test_checker_registration_cannot_fall_through_to_shipped(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            metadata = tree.metadata(app_dependencies=[{"name": "quirin-provider-plugin"}])
            app = metadata["packages"][1]
            # Shipped providers must depend on quirin-provider-plugin without
            # being treated as user checker providers.
            shipped_default = contracts.load_path_manifest(tree.root, metadata)
            self.assertIn(app["name"], [c["name"] for c in shipped_default["crates"]])
            # A shipped provider missing quirin-provider-plugin is refused.
            app["dependencies"] = []
            with self.assertRaisesRegex(ValueError, "must depend on quirin-provider-plugin"):
                contracts.load_path_manifest(tree.root, metadata)
            app["dependencies"] = [{"name": "quirin-provider-plugin"}]
            # Marking load-path = "user" without quirin-plugin.json refuses.
            app["metadata"] = {"quirin": {"load-path": "user"}}
            with self.assertRaisesRegex(ValueError, "checker providers need"):
                contracts.load_path_manifest(tree.root, metadata)
            (tree.root / app["name"] / "quirin-plugin.json").write_text("{}")
            self.assertEqual(contracts.user_load_path_packages(metadata), [app["name"]])
            shipped = contracts.load_path_manifest(tree.root, metadata)
            self.assertNotIn(app["name"], [c["name"] for c in shipped["crates"]])
            app["dependencies"] = []
            with self.assertRaisesRegex(ValueError, "checker providers need"):
                contracts.load_path_manifest(tree.root, metadata)

    def test_catalog_generation_collects_all_members_before_installing(self):
        with tempfile.TemporaryDirectory() as temporary:
            tree = Tree(temporary)
            metadata = tree.metadata()
            for item in metadata["packages"][:2]:
                directory = tree.root / item["name"]
                item["metadata"] = {"quirin": {"load-path": "user"}}
                item["dependencies"] = [{"name": "quirin-provider-plugin"}]
                if item["name"].endswith("-app"):
                    (directory / "contracts/app/wrap.qcore").write_text(PARENT)
                module, = contracts.files(directory / "contracts")
                plugin = {"schema_version": 1, "overrides": [], "checkers": [
                    {"module": module, "functions": ["free"], "package": "checkers/free"}]}
                (directory / "quirin-plugin.json").write_text(json.dumps(plugin))
                (directory / "contracts.lock").write_text("{}")

            def render(directory):
                doc = json.loads((directory / "quirin-plugin.json").read_text())
                modules = sorted(contracts.files(directory / "contracts"))
                doc.update(provider_class="repository_provider", crate={
                    "name": directory.name, "namespace": contracts.derive_namespace(directory.name),
                    "version": "0.1.0", "modules": modules, "resource_view": modules,
                    "contracts": "contracts"})
                return doc

            def generate(sync=True, renderer=render):
                return contracts.maintain_user_load_path(tree.root, sync, metadata, renderer)

            rows, _ = generate()
            self.assertEqual([row["crate"] for row in rows],
                             ["quirin-provider-app", "quirin-provider-libc"])
            catalog = tree.root / contracts.USER_LOAD_PATH
            paths = [catalog] + [tree.root / path for path in json.loads(catalog.read_text())["includes"]]
            before = [path.read_bytes() for path in paths]
            metadata["packages"].reverse()
            generate()
            generate(sync=False)
            self.assertEqual(before, [path.read_bytes() for path in paths])

            def fail_last(directory):
                if directory.name.endswith("-libc"):
                    raise ValueError("failed rendering libc")
                return dict(render(directory), extension_elements=[{"name": "app.changed"}])

            with self.assertRaisesRegex(ValueError, "failed rendering libc"):
                generate(renderer=fail_last)
            self.assertEqual(before, [path.read_bytes() for path in paths])
            paths[1].write_text(json.dumps(dict(json.loads(before[1]), overrides=[{"reason": "review"}])))
            with self.assertRaisesRegex(ValueError, "must override nothing"):
                generate()
            paths[1].write_bytes(before[1])
            catalog.write_text("{}")
            with self.assertRaisesRegex(ValueError, "stale checker catalog"):
                generate(sync=False)
            generate()
            self.assertEqual(catalog.read_bytes(), before[0])
            app = paths[1].parent / "contracts/app"
            (app / "other.qv").write_text(PARENT)
            with self.assertRaisesRegex(ValueError, "other.qv:free"):
                generate()

    def test_the_real_workspace_manifest_is_current(self):
        manifest = contracts.maintain_load_path()
        names = [c["name"] for c in manifest["crates"]]
        self.assertTrue(all(name.startswith(("quirin-provider-", "qcore-provider-")) for name in names))
        self.assertIn("quirin-provider-fluent-bit", names)
        self.assertNotIn("qcore-provider-conformance", names)
        # CMetrics and CTraces still have executables but are checked user crates.
        self.assertNotIn("quirin-provider-plugin", names)
        self.assertNotIn("quirin-plugin-runtime", names)
        self.assertIn("quirin-provider-fluent-otel-proto", names)
        self.assertEqual(len(names), 10)
        self.assertEqual(sum(name.startswith("qcore-provider-") for name in names), 3)
        rows, records = contracts.maintain_user_load_path()
        # 12 -> 23 by Waves AK to AR: cares, nghttp2, zstd, flb-libco, snappy,
        # jansson, lwrb, rbtree, tutf8e, libbacktrace and avro.
        self.assertEqual(len(rows), 23)
        self.assertTrue(set(names).isdisjoint(r["name"] for r in records))
        catalog = json.loads((HERE / contracts.USER_LOAD_PATH).read_text())
        self.assertEqual(catalog["includes"], [
            f"{r['name']}/{contracts.PROVIDER_SETTINGS}" for r in records])
        self.assertEqual(catalog["crates"], [])
        self.assertEqual(catalog["checkers"], [])
        for record in records:
            if record["name"] in ("quirin-provider-cmetrics", "quirin-provider-ctraces"):
                self.assertEqual(record["dependencies"], ["quirin-provider-shared"])
        edges = {c["name"]: c["dependencies"] for c in manifest["crates"]}
        self.assertEqual(edges["quirin-provider-fluent-bit"], ["quirin-provider-libc"])
        for name in ("qcore-provider-librdkafka", "qcore-provider-libevent"):
            self.assertIn("quirin-provider-libc", edges[name])
        namespaces = [c["namespace"] for c in manifest["crates"]]
        self.assertEqual(len(namespaces), len(set(namespaces)))
        # Combined W46 cards: 54 selected modules, 219 resource declarations, 118 corpus modules.
        # 54 -> 55 by card W47-LOOP-OWNER-CONTRACTS: `fluent_bit/loop_owner.qv`.
        # 55 -> 56 (libc 16 -> 17) by card W47-CONDVAR-JOIN-PUBLICATION:
        # `libc/pthread_sync.qv`.
        # 56 -> 57 (fluent-bit 19 -> 20) by card W47-CONDVAR-JOIN-STOP-PATHS:
        # `fluent_bit/lib_engine_thread.qv`, five declarations awaiting review.
        # 57 -> 58 by card W47-LOOP-OWNER-INSTANCE-FLOW: `fluent_bit/input_instance.qv`.
        # 58 -> 60 (libevent) by cards CONTRACT-PIN-TIP-MODE (`monkey/vhost_set.qv`)
        # and MONKEY-VHOST-PROPERTY-CUSTODY (`monkey/string.qv`); this pin was
        # left stale by both (PROVIDER-LOAD-PATH-VIEW-PIN-STALE).
        # 60 -> 61 by card W43-ABI-ENUM-AND-CONST-PP: `librdkafka/client.qv`.
        # 61 -> 63 by card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION:
        # `monkey/event_loop.qv` and `fluent_bit/input_collector_registration.qv`.
        # 63 -> 64 by card FB-TEARDOWN-DESTROY-DECLARATIONS:
        # `fluent_bit/teardown_destroy.qv`.
        views = {c["name"]: c["resource_view"] for c in manifest["crates"]}
        # b5f74d79a added librdkafka/logging.qv: the committed view became 65.
        # e76b048f6 added librdkafka/log_caller_frame.qv before this card: 66.
        # Card CONTRACT-LOCKS: the loader's views (recomputed above) are read
        # against each crate's `contract-inventory.lock`, not a literal count
        # (66 modules in all and 17 in libc at base 6c4855745), and every lock
        # is checked against its tree with the loaders' own parser.
        locks = {name: json.loads((HERE / name / contracts.INVENTORY_LOCK).read_text())
                 for name in names}
        for name in names:
            for key in (contracts.RESOURCE_VIEW, contracts.BOUNDS_VIEW, contracts.OUTER_VIEW):
                self.assertEqual(locks[name][key], next(
                    c[key] for c in manifest["crates"] if c["name"] == name), (name, key))
        self.assertEqual(sum(len(view) for view in views.values()),
                         sum(len(lock["resource_view"]) for lock in locks.values()))
        inventory = contracts.maintain_inventory_locks(load_path=manifest)
        self.assertEqual([row["crate"] for row in inventory], names)
        self.assertIn("librdkafka/logging.qv", views["qcore-provider-librdkafka"])
        self.assertIn("librdkafka/log_caller_frame.qv", views["qcore-provider-librdkafka"])
        self.assertEqual(views["quirin-provider-shared"], [])
        self.assertEqual(views["quirin-provider-libc"], locks["quirin-provider-libc"]["resource_view"])
        self.assertTrue(views["quirin-provider-libc"])
        # Card CHUNKIO-META-LEN-BOUNDS-CONTRACTS: the one bounds module, in its
        # crate's bounds view and in no resource view. Card
        # CG16-BOUNDS-TRANSPORT-AND-CHUNKIO-NEIGHBOURS adds the second,
        # `chunkio/file_st_bounds.qv`.
        # Card NULL-SAFETY-PROPERTY adds the three `quant null-deref` modules
        # (bounds contract v1, read only by the null-dereference property).
        # Card NULL-TRIAGE-UNRESOLVED-PATHS adds cfl's first bounds view
        # (`cfl_list_size`'s `nonnull_result_range`). Card
        # CELL-RESULT-SET-WRITTEN-SET-DERIVATION adds Fluent Bit's second,
        # `fluent_bit/result_range.qv` (`flb_pipe_create`'s written sets).
        # Card CELL-GUARD-RESULT-RANGE-CHECKED adds libevent's first,
        # `monkey/result_range.qv`, and libc's first, `libc/result_sets.qv`;
        # this pin was left stale (providers/tests
        # is outside the scoped card gate).
        bounds = {c["name"]: c["bounds_view"] for c in manifest["crates"]}
        self.assertEqual({name: view for name, view in bounds.items() if view},
                         {"qcore-provider-chunkio": ["chunkio/file_st_bounds.qv",
                                                     "chunkio/meta_len_bounds.qv"],
                          "qcore-provider-libevent": ["monkey/result_range.qv"],
                          "qcore-provider-librdkafka": ["librdkafka/null_deref.qv"],
                          "quirin-provider-cfl": ["cfl/null_deref.qv"],
                          "quirin-provider-fluent-bit": ["fluent_bit/null_deref.qv",
                                                         "fluent_bit/result_range.qv"],
                          "quirin-provider-fluent-otel-proto": ["fluent_otel_proto/wellformed.qv"],
                          "quirin-provider-libc": ["libc/null_deref.qv", "libc/result_sets.qv"]})
        # Card FQ-57: every module in no view is recorded as another
        # vocabulary (71 since `language/value_identity_builtins.qv`,
        # card RSCM-VALUE-IDENTITY-BUILTINS); none claims the resource one.
        self.assertEqual(contracts.classify_view_refusals(HERE, manifest, {}), {
            "excluded": 71, "vocabularies": {
                "allocator-profile": 1, "callee-effect": 6, "declared-model": 3,
                "language-corpus": 1, "lifecycle": 10, "observation": 18,
                "source-policy": 32}})
        self.assertNotIn("chunkio/meta_len_bounds.qv", views["qcore-provider-chunkio"])
        self.assertNotIn("chunkio/file_st_bounds.qv", views["qcore-provider-chunkio"])
        # The real inventories: exactly the two crates that inherit carry pins.
        rows = {row["crate"]: row["includes"] for row in contracts.maintain(load_path=manifest)}
        self.assertEqual(rows, {"qcore-provider-chunkio": 0, "quirin-provider-cmetrics": 0,
                                "quirin-provider-ctraces": 0, "qcore-provider-libevent": 1,
                                "qcore-provider-librdkafka": 2})


class ContractDependencies(unittest.TestCase):
    """Card CONNECT-ADOPT-DECLARED-DEPENDENCIES (`linkage_contract_v1`,
    contract spec C15.2): the load path's `contract_dependencies` entry, read
    lexically here with each target's recorded identity, and checked against
    the loader's own reader by `qcore_contract::load_path_manifest`."""

    TEXT = ("module contract;\n#include libc::free as quant #link;\n"
            "// quant #link libc::calloc; a comment\n"
            "extern fn acme_open(n: usize) -> ptr<mut, u8>\ncontract {\n"
            "    requires resource_contract_v1;\n    requires linkage_contract_v1;\n"
            "    premises {\n        link { quant #link libc::malloc; };\n    };\n};\n"
            "extern fn acme_close(p: ptr<mut, u8>) -> unit\ncontract {\n"
            "    requires linkage_contract_v1;\n    quant #link free;\n};\n"
            "extern fn acme_alloc(n: usize) -> ptr<mut, u8> contract inherit libc::malloc;\n"
            "extern fn acme_own(n: usize) -> ptr<mut, u8> contract inherit acme::acme_open;\n")

    def tree(self, temporary):
        root = Path(temporary)
        lock = {"pinned": [], "flexible": [
            {"function": name, "module": "libc/memory.qv", "contract_sha256": digit * 64}
            for name, digit in (("malloc", "a"), ("free", "b"))]}
        (root / "quirin-provider-libc").mkdir()
        (root / "quirin-provider-libc" / "contracts.lock").write_text(json.dumps(lock))
        path = root / "open.qv"
        path.write_text(self.TEXT)
        by_namespace = {"libc": {"name": "quirin-provider-libc", "version": "0.1.0"},
                        "acme": {"name": "quirin-provider-acme", "version": "0.3.0"}}
        return root, path, by_namespace

    def test_entries_follow_declarations_in_text_order_with_identity(self):
        with tempfile.TemporaryDirectory() as temporary:
            root, path, by_namespace = self.tree(temporary)
            entries = contracts.contract_dependencies("quirin-provider-acme", "acme",
                                                      {"acme/open.qv": path}, by_namespace, root)
        self.assertEqual([(e["dependent"], e["target_function"], e["form"]) for e in entries],
                         [("acme_open", "malloc", "link"), ("acme_close", "free", "link"),
                          ("acme_alloc", "malloc", "inherit")])
        self.assertEqual(entries[0]["since"], {"major": 0, "minor": 1, "patch": 0})
        self.assertEqual(entries[0]["sha256"], "a" * 64)
        self.assertEqual(entries[1]["sha256"], "b" * 64)
        self.assertTrue(all(e["vocabulary"] == "linkage_contract_v1" for e in entries))
        self.assertEqual(entries[0]["module"], "acme/open.qv")

    def test_a_target_s_identity_covers_its_platform_siblings(self):
        # Card CONTRACT-PIN-PER-PLATFORM: the text Rust's `target_identity`
        # hashes (crates/qcore-audit/tests/contract_pin_per_platform.rs).
        entry = {"function": "f", "module": "m.qv", "contract_sha256": "aa"}
        scoped = {**entry, "contract_sha256": "bb", "platform_scope": {"platforms": ["nt"]}}
        with tempfile.TemporaryDirectory() as temporary:
            lock = Path(temporary) / "quirin-provider-x" / "contracts.lock"
            lock.parent.mkdir()

            def identity(*entries):
                lock.write_text(json.dumps({"pinned": list(entries), "flexible": []}))
                return contracts.lock_digest(temporary, "quirin-provider-x", "f")
            self.assertIsNone(identity())
            self.assertEqual(identity(entry), "aa")
            self.assertEqual(identity(scoped), "bb")
            both = hashlib.sha256(b"f aa\nf [nt] bb\n").hexdigest()
            self.assertEqual(identity(entry, scoped), both)
            self.assertEqual(identity(scoped, entry), both)

    def test_unknown_crate_or_function_and_the_retired_form_are_refused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root, path, by_namespace = self.tree(temporary)
            for text, code in (
                    (self.TEXT.replace("libc::malloc; }", "cfl::malloc; }"), "QL007"),
                    (self.TEXT.replace("libc::malloc; }", "libc::calloc; }"), "QL007"),
                    (self.TEXT.replace("quant #link free;",
                                       "requires resource_contract_dependency(\"x\", a::b);"),
                     "QL005"),
                    (self.TEXT.replace("quant #link free;", "quant #link libc::free;"), "QL006"),
                    (self.TEXT.replace("quant #link free;", "quant #link realloc;"), "QL003")):
                path.write_text(text)
                with self.assertRaises(ValueError) as caught:
                    contracts.contract_dependencies("quirin-provider-acme", "acme",
                                                    {"acme/open.qv": path}, by_namespace, root)
                self.assertIn(code, str(caught.exception))

    def test_no_link_no_entry(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "open.qv"
            path.write_text(PARENT)
            self.assertEqual(contracts.contract_dependencies(
                "quirin-provider-libc", "libc", {"libc/memory.qv": path}, {}, temporary), [])


class LinkageCheck(unittest.TestCase):
    """Card CONNECT-ADOPT-DECLARED-DEPENDENCIES: the enforcement check
    (`cx_reliance_is_linked`) over a recorded reliance set."""

    WRAPPER = ("module contract;\n"
               "extern fn acme_free(p: ptr<mut, u8>) -> unit\ncontract {\n"
               "    requires resource_contract_v1;\n{links}    requires resource_body_checked;\n"
               "    ensures normal resource_released(p, nonnull);\n"
               "    ensures normal resource_return_none();\n}};\n")

    def run_check(self, links, record):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            contracts_dir = root / "quirin-provider-acme" / "contracts" / "acme"
            contracts_dir.mkdir(parents=True)
            (contracts_dir / "free.qv").write_text(self.WRAPPER.replace("{links}", links).replace("}}", "}"))
            (root / contracts.LINKAGE_RELIANCES).write_text(json.dumps(
                {"schema": "quirin-linkage-reliances/1", "declarations": record}))
            stated = [{"dependent": "acme_free", "form": "link", "target_namespace": "libc",
                       "target_function": "free"}] if "#link" in links else []
            load_path = {"crates": [
                {"name": "quirin-provider-acme", "namespace": "acme",
                 "contracts": "quirin-provider-acme/contracts",
                 **({"contract_dependencies": stated} if stated else {})},
                {"name": "quirin-provider-libc", "namespace": "libc",
                 "contracts": "quirin-provider-libc/contracts"}]}
            libc = root / "quirin-provider-libc" / "contracts" / "libc"
            libc.mkdir(parents=True)
            (libc / "memory.qv").write_text(
                "module contract;\nextern fn free(p: ptr<mut, u8>) -> unit\ncontract {\n"
                "    requires resource_contract_v1;\n    ensures normal resource_released(p, nullable);\n"
                "    ensures normal resource_return_none();\n};\n")
            return contracts.check_linkage(root, load_path)

    RECORD = [{"crate": "quirin-provider-acme", "function": "acme_free",
               "kind": "body-checked-specification", "targets": ["libc::free"],
               "reading": "body calls free"}]
    LINK = "    requires linkage_contract_v1;\n    quant #link libc::free;\n"

    def test_a_wrapper_release_resting_on_libc_free_must_link_it(self):
        self.assertEqual(self.run_check(self.LINK, self.RECORD)["links"], 1)
        with self.assertRaises(ValueError) as caught:
            self.run_check("", self.RECORD)
        self.assertIn("cx_reliance_is_linked", str(caught.exception))

    def test_a_body_checked_declaration_must_be_recorded(self):
        with self.assertRaises(ValueError) as caught:
            self.run_check(self.LINK, [])
        self.assertIn("not in linkage-reliances.json", str(caught.exception))

    def test_a_reliance_that_only_yields_unknown_is_not_required(self):
        # Recorded with no targets (its reading decides nothing across crates):
        # no link is required, and a link would be refused as unrecorded.
        record = [dict(self.RECORD[0], targets=[], reading="only an undeclared callee")]
        self.assertEqual(self.run_check("", record)["links"], 0)
        with self.assertRaises(ValueError):
            self.run_check(self.LINK, record)


class CalleeEffectCheck(unittest.TestCase):
    """Card CONNECT-LIBC-EFFECT-CLAIMS: a declared task/defer effect of a libc
    callee is quirin-provider-libc's (`cx_refuse_libc_effect_elsewhere`); a
    call-site observation stays with the observing crate
    (`cx_observation_accepted`)."""

    EFFECT = ('extern fn effect_send() -> unit\ncontract { ensures normal callee == "send"; '
              "ensures normal task_spawn == 0; ensures normal defer == 0; };\n")
    OWN_EFFECT = ('extern fn effect_acme_free() -> unit\ncontract { ensures normal callee == '
                  '"acme_free"; ensures normal task_spawn == 0; ensures normal defer == 0; };\n')
    OBSERVATION = ('extern fn acme_path() -> unit\ncontract { ensures normal path_calls == '
                   '"send,__errno_location,perror"; };\n')

    def run_check(self, acme, libc, names="# list\nsend\nperror\n__errno_location\n"):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for crate, text in (("quirin-provider-acme", acme), ("quirin-provider-libc", libc)):
                directory = root / crate / "contracts" / crate.rsplit("-", 1)[1]
                directory.mkdir(parents=True)
                (directory / "effects.qv").write_text("module contract;\n" + text)
            if names is not None:
                (root / "quirin-provider-libc" / "libc-names.txt").write_text(names)
            crates = [{"name": crate, "contracts": f"{crate}/contracts"}
                      for crate in ("quirin-provider-acme", "quirin-provider-libc")]
            return contracts.check_libc_effects(root, crates)

    def test_a_libc_effect_declaration_outside_libc_is_refused(self):
        with self.assertRaises(ValueError) as caught:
            self.run_check(self.EFFECT + self.OWN_EFFECT, "")
        self.assertIn("QL010", str(caught.exception))
        self.assertIn("cx_refuse_libc_effect_elsewhere", str(caught.exception))
        self.assertIn("effect_send", str(caught.exception))

    def test_the_moved_declaration_is_accepted_in_libc(self):
        self.assertEqual(self.run_check(self.OWN_EFFECT, self.EFFECT),
                         {"libc_effect_declarations": 1})

    def test_an_observation_in_the_observing_crate_is_accepted(self):
        self.assertEqual(self.run_check(self.OBSERVATION + self.OWN_EFFECT, self.EFFECT),
                         {"libc_effect_declarations": 1})

    def test_libc_holds_no_effect_of_another_owners_callee(self):
        with self.assertRaises(ValueError) as caught:
            self.run_check("", self.EFFECT + self.OWN_EFFECT)
        self.assertIn("which is no libc name", str(caught.exception))

    def test_a_missing_names_list_refuses(self):
        with self.assertRaises(ValueError) as caught:
            self.run_check(self.OWN_EFFECT, self.EFFECT, names=None)
        self.assertIn("QL010", str(caught.exception))

    def test_the_shipped_and_user_load_paths_pass(self):
        root = Path(contracts.ROOT)
        crates = (json.loads((root / contracts.LOAD_PATH).read_text())["crates"]
                  + contracts.maintain_user_load_path(root)[1])
        self.assertEqual(contracts.check_libc_effects(root, crates),
                         {"libc_effect_declarations": 3})


class FluentOtelProtoLinkage(unittest.TestCase):
    """Card OTEL-PROTO-PHASE-B1: a cmetrics declaration whose body-checked
    reading rests on the shipped quirin-provider-fluent-otel-proto declaration
    of a generated `__free_unpacked` must link it; the real generated module
    is the target, and an unlinked reliance fails the check."""

    TARGET = "opentelemetry__proto__collector__metrics__v1__export_metrics_service_request__free_unpacked"
    WRAPPER = ("module contract;\n"
               "extern fn cmt_request_free(p: ptr<mut, u8>) -> unit\ncontract {\n"
               "    requires resource_contract_v1;\n{links}    requires resource_body_checked;\n"
               "    ensures normal resource_released(p, nullable);\n"
               "    ensures normal resource_return_none();\n};\n")
    RECORD = [{"crate": "qcore-provider-cmetrics", "function": "cmt_request_free",
               "kind": "body-checked-specification",
               "targets": ["fluent_otel_proto::" + TARGET],
               "reading": "body calls the generated __free_unpacked"}]

    def run_check(self, linked):
        crate = HERE / "quirin-provider-fluent-otel-proto" / "contracts" / "fluent_otel_proto"
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            cmetrics = root / "qcore-provider-cmetrics" / "contracts" / "cmetrics"
            cmetrics.mkdir(parents=True)
            links = (f"    requires linkage_contract_v1;\n    quant #link fluent_otel_proto::{self.TARGET};\n"
                     if linked else "")
            (cmetrics / "free.qv").write_text(self.WRAPPER.replace("{links}", links))
            otel = root / "quirin-provider-fluent-otel-proto" / "contracts" / "fluent_otel_proto"
            otel.mkdir(parents=True)
            (otel / "generated.qv").write_text((crate / "generated.qv").read_text())
            (root / contracts.LINKAGE_RELIANCES).write_text(json.dumps(
                {"schema": "quirin-linkage-reliances/1", "declarations": self.RECORD}))
            stated = [{"dependent": "cmt_request_free", "form": "link",
                       "target_namespace": "fluent_otel_proto", "target_function": self.TARGET}]
            load_path = {"crates": [
                {"name": "qcore-provider-cmetrics", "namespace": "cmetrics",
                 "contracts": "qcore-provider-cmetrics/contracts",
                 **({"contract_dependencies": stated} if linked else {})},
                {"name": "quirin-provider-fluent-otel-proto", "namespace": "fluent_otel_proto",
                 "contracts": "quirin-provider-fluent-otel-proto/contracts"}]}
            return contracts.check_linkage(root, load_path)

    def test_a_reliance_on_a_generated_release_must_be_linked(self):
        self.assertEqual(self.run_check(True)["links"], 1)
        with self.assertRaises(ValueError) as caught:
            self.run_check(False)
        self.assertIn("cx_reliance_is_linked", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
