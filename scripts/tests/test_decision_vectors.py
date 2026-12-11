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

"""Meta-test and enrollment gate for single-source decision vectors (card TA-3).

Plan direction A:
1. Runs `gen_decision_vectors.check_generated` over tracked `.vectors.json` and
   tracked `proof/QCore/Vectors/*.lean` files (constraint 29).
2. Verifies every `.vectors.json`'s `lean_module` and `lean_audit` exist in
   tracked `proof/`, and that `lean_audit` imports `QCore.Vectors.<Mod>Vectors`
   and runs `#print axioms` on every generated `*_vectors_hold` theorem.
3. Enforces enrollment: every tracked `.rs` module under
   `crates/qcore-c-gateway/src/` or `crates/gateway-rules/` declaring a
   hand-copied `const *_VECTORS` table must be in the frozen shrinking allowlist
   `LEGACY_UNMIGRATED_VECTOR_MODULES`. New decision modules must use
   `tests/vectors/<module>.vectors.json` + `scripts/gen_decision_vectors.py`.
4. Includes fail-closed self-tests for: unenrolled modules, stale/missing/orphaned
   generated Lean files, Lean 4.35 reserved identifiers, duplicate vector IDs,
   and missing audit axiom checks.
"""

from __future__ import annotations

import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

TESTS_DIR = Path(__file__).resolve().parent
SCRIPTS_DIR = TESTS_DIR.parent
REPO_ROOT = SCRIPTS_DIR.parent
PROOF_DIR = REPO_ROOT / "proof"
VECTORS_LEAN_DIR = PROOF_DIR / "QCore" / "Vectors"

for _p in (str(TESTS_DIR), str(SCRIPTS_DIR)):
    if _p not in sys.path:
        sys.path.insert(0, _p)

import gen_decision_vectors as gdv  # noqa: E402
import gen_lean_roots  # noqa: E402
import tracked_files as tf  # noqa: E402

HAND_COPIED_VECTORS_RE = re.compile(r"\bconst\s+[A-Z0-9_]*_VECTORS\b")

# Retired hand-written Lean vector tables that were migrated to `decision-vectors/1`
# and must not reappear in their original `proof/QCore/*.lean` modules.
RETIRED_LEAN_VECTOR_TABLES: dict[str, tuple[str, ...]] = {
    "proof/QCore/ValueConnectives.lean": ("mergeVectors",),
    "proof/QCore/CellProtocolCloseActual.lean": ("admissionVectors",),
}

# Retired hand-copied Rust `const *_VECTORS` items whose enclosing module still
# stays in `LEGACY_UNMIGRATED_VECTOR_MODULES` because another legacy table remains.
RETIRED_RUST_VECTOR_CONSTANTS: dict[str, tuple[str, ...]] = {
    "crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs": (
        "ADMISSION_VECTORS",
    ),
}

# Frozen set of 105 tracked Rust modules declaring `const *_VECTORS`
# (shrunk from 108 in card TA-5 after retiring the 3 pilot modules:
# `borrowed_actual_decay_cast.rs`, `custody_free_copy.rs`,
# `derived_null_premise_literal.rs`).
#
# Do NOT append new modules to this allowlist. New decision modules must use
# `tests/vectors/<module>.vectors.json` + `python3 scripts/gen_decision_vectors.py`.
LEGACY_UNMIGRATED_VECTOR_MODULES = frozenset({
    "crates/gateway-rules/rule-32a-caller-frame-hold/src/hold.rs",
    "crates/gateway-rules/rule-33-removed-selection/src/lib.rs",
    "crates/gateway-rules/rule-34-element-destroyer/src/destroyer_order.rs",
    "crates/gateway-rules/rule-35-literal-decay/src/array_member_decay.rs",
    "crates/gateway-rules/rule-35-literal-decay/src/literal_read.rs",
    "crates/gateway-rules/rule-36-exact-formal-return/src/flow.rs",
    "crates/gateway-rules/rule-38-descriptor-cells/src/cells.rs",
    "crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs",
    "crates/gateway-rules/rule-38-descriptor-cells/src/frame.rs",
    "crates/gateway-rules/rule-38-descriptor-cells/src/initial_member.rs",
    "crates/gateway-rules/rule-38-descriptor-cells/src/protocol.rs",
    "crates/qcore-c-gateway/src/address_arrow_place.rs",
    "crates/qcore-c-gateway/src/aggregate_value.rs",
    "crates/qcore-c-gateway/src/ampersand_runs.rs",
    "crates/qcore-c-gateway/src/bit_count_builtins.rs",
    "crates/qcore-c-gateway/src/bit_count_paths.rs",
    "crates/qcore-c-gateway/src/borrowed_path_local.rs",
    "crates/qcore-c-gateway/src/bound_untracked.rs",
    "crates/qcore-c-gateway/src/bound_untracked_store_address.rs",
    "crates/qcore-c-gateway/src/call_exits.rs",
    "crates/qcore-c-gateway/src/call_instantiation.rs",
    "crates/qcore-c-gateway/src/callback_contracts.rs",
    "crates/qcore-c-gateway/src/callback_member_attribution.rs",
    "crates/qcore-c-gateway/src/callback_member_closure.rs",
    "crates/qcore-c-gateway/src/candidate_composition.rs",
    "crates/qcore-c-gateway/src/carried_publication.rs",
    "crates/qcore-c-gateway/src/cast_semantics.rs",
    "crates/qcore-c-gateway/src/condition_acquisition.rs",
    "crates/qcore-c-gateway/src/condvar_census/declared_roles.rs",
    "crates/qcore-c-gateway/src/connective_footprints.rs",
    "crates/qcore-c-gateway/src/cross_unit_carry.rs",
    "crates/qcore-c-gateway/src/cross_unit_relational.rs",
    "crates/qcore-c-gateway/src/deep_unit_ast.rs",
    "crates/qcore-c-gateway/src/detach_same_item.rs",
    "crates/qcore-c-gateway/src/field_link_join.rs",
    "crates/qcore-c-gateway/src/function_pointer_formal.rs",
    "crates/qcore-c-gateway/src/function_typedef_pointer.rs",
    "crates/qcore-c-gateway/src/handoff_branch.rs",
    "crates/qcore-c-gateway/src/handoff_direct.rs",
    "crates/qcore-c-gateway/src/indirect_calls.rs",
    "crates/qcore-c-gateway/src/inout_realloc_slot.rs",
    "crates/qcore-c-gateway/src/layout_extents.rs",
    "crates/qcore-c-gateway/src/ledger_route.rs",
    "crates/qcore-c-gateway/src/legacy_call_argument_access.rs",
    "crates/qcore-c-gateway/src/legacy_callback_forward.rs",
    "crates/qcore-c-gateway/src/legacy_carried_link.rs",
    "crates/qcore-c-gateway/src/legacy_cast_semantics.rs",
    "crates/qcore-c-gateway/src/legacy_cross_unit.rs",
    "crates/qcore-c-gateway/src/legacy_derived_base_reading.rs",
    "crates/qcore-c-gateway/src/legacy_element_release.rs",
    "crates/qcore-c-gateway/src/legacy_embedded_container.rs",
    "crates/qcore-c-gateway/src/legacy_joined_leak_witness.rs",
    "crates/qcore-c-gateway/src/legacy_keep_or_deliver_summary.rs",
    "crates/qcore-c-gateway/src/legacy_link_member.rs",
    "crates/qcore-c-gateway/src/legacy_loop_reacquisition_leak.rs",
    "crates/qcore-c-gateway/src/legacy_mark_leafless.rs",
    "crates/qcore-c-gateway/src/legacy_member_move_out.rs",
    "crates/qcore-c-gateway/src/legacy_out_slot_fresh_object.rs",
    "crates/qcore-c-gateway/src/legacy_out_slot_rewrite.rs",
    "crates/qcore-c-gateway/src/legacy_refused_test.rs",
    "crates/qcore-c-gateway/src/legacy_released_binding.rs",
    "crates/qcore-c-gateway/src/legacy_scalar_return_value.rs",
    "crates/qcore-c-gateway/src/legacy_settled_leak.rs",
    "crates/qcore-c-gateway/src/list_length_bound.rs",
    "crates/qcore-c-gateway/src/logical_and_operand.rs",
    "crates/qcore-c-gateway/src/loop_generations.rs",
    "crates/qcore-c-gateway/src/loop_measure.rs",
    "crates/qcore-c-gateway/src/member_definition_identity.rs",
    "crates/qcore-c-gateway/src/member_erased_formal.rs",
    "crates/qcore-c-gateway/src/member_handoff.rs",
    "crates/qcore-c-gateway/src/member_run_facts.rs",
    "crates/qcore-c-gateway/src/member_store_retention.rs",
    "crates/qcore-c-gateway/src/nested_call_effects.rs",
    "crates/qcore-c-gateway/src/neutral_init_summary.rs",
    "crates/qcore-c-gateway/src/null_premise.rs",
    "crates/qcore-c-gateway/src/owned_out_formal.rs",
    "crates/qcore-c-gateway/src/owned_out_member.rs",
    "crates/qcore-c-gateway/src/parenthesised_member_operand.rs",
    "crates/qcore-c-gateway/src/pointer_offset_place.rs",
    "crates/qcore-c-gateway/src/pointer_store.rs",
    "crates/qcore-c-gateway/src/pointer_typedef_member.rs",
    "crates/qcore-c-gateway/src/realloc_co_actual.rs",
    "crates/qcore-c-gateway/src/record_object_place.rs",
    "crates/qcore-c-gateway/src/reference_count.rs",
    "crates/qcore-c-gateway/src/relational_object_type.rs",
    "crates/qcore-c-gateway/src/relational_post.rs",
    "crates/qcore-c-gateway/src/residual_access_reading.rs",
    "crates/qcore-c-gateway/src/retained_by.rs",
    "crates/qcore-c-gateway/src/return_cast_view.rs",
    "crates/qcore-c-gateway/src/scalar_element_address.rs",
    "crates/qcore-c-gateway/src/slot_move_borrow.rs",
    "crates/qcore-c-gateway/src/slot_move_co_actual.rs",
    "crates/qcore-c-gateway/src/slot_move_forms.rs",
    "crates/qcore-c-gateway/src/slot_move_summary.rs",
    "crates/qcore-c-gateway/src/slot_pointee_stored_back.rs",
    "crates/qcore-c-gateway/src/statement_expression.rs",
    "crates/qcore-c-gateway/src/thread_local_read.rs",
    "crates/qcore-c-gateway/src/type_query_positions.rs",
    "crates/qcore-c-gateway/src/typed_place.rs",
    "crates/qcore-c-gateway/src/typedef_scalar_element.rs",
    "crates/qcore-c-gateway/src/union_bitfield.rs",
    "crates/qcore-c-gateway/src/va_list_protocol.rs",
    "crates/qcore-c-gateway/src/value_connective.rs",
    "crates/qcore-c-gateway/src/variadic_tail_actuals.rs",
    "crates/qcore-c-gateway/src/void_view.rs",
})


def discover_hand_copied_vector_modules(repo_root: Path = REPO_ROOT) -> set[str]:
    """Return tracked `.rs` paths under gateway/rule src declaring `const *_VECTORS`."""
    found: set[str] = set()
    for base in (repo_root / "crates/qcore-c-gateway/src", repo_root / "crates/gateway-rules"):
        for path in tf.tracked_files(base):
            if path.suffix != ".rs":
                continue
            if HAND_COPIED_VECTORS_RE.search(path.read_text(encoding="utf-8")):
                found.add(path.relative_to(repo_root).as_posix())
    return found


def check_enrollment(
    hand_copied_modules: set[str],
    legacy_allowlist: frozenset[str] = LEGACY_UNMIGRATED_VECTOR_MODULES,
) -> list[str]:
    """Fail closed if any non-allowlisted module declares hand-copied `const *_VECTORS`."""
    errors: list[str] = []
    for mod in sorted(hand_copied_modules - legacy_allowlist):
        errors.append(
            f"unenrolled decision-vector module `{mod}` declares hand-copied `const *_VECTORS`; "
            "add a single-source `tests/vectors/<module>.vectors.json` and run "
            "`python3 scripts/gen_decision_vectors.py` instead"
        )
    return errors


def check_retired_lean_tables(
    lean_texts: dict[str, str],
    retired: dict[str, tuple[str, ...]] = RETIRED_LEAN_VECTOR_TABLES,
) -> list[str]:
    """Fail closed if a retired hand-written Lean vector table reappears."""
    errors: list[str] = []
    for rel_path, def_names in sorted(retired.items()):
        text = lean_texts.get(rel_path)
        if text is None:
            errors.append(
                f"retired Lean vector guard: expected tracked file `{rel_path}` is missing"
            )
            continue
        for def_name in def_names:
            if re.search(rf"\bdef\s+{re.escape(def_name)}\b", text):
                errors.append(
                    f"retired hand-written Lean vector table `def {def_name}` reappeared in "
                    f"`{rel_path}`; keep it in `tests/vectors/*.vectors.json` and generated "
                    "`proof/QCore/Vectors/*Vectors.lean`"
                )
    return errors


def check_retired_rust_constants(
    rust_texts: dict[str, str],
    retired: dict[str, tuple[str, ...]] = RETIRED_RUST_VECTOR_CONSTANTS,
) -> list[str]:
    """Fail closed if a retired hand-copied Rust `const *_VECTORS` reappears."""
    errors: list[str] = []
    for rel_path, const_names in sorted(retired.items()):
        text = rust_texts.get(rel_path)
        if text is None:
            errors.append(
                f"retired Rust vector guard: expected tracked file `{rel_path}` is missing"
            )
            continue
        for const_name in const_names:
            if re.search(rf"\bconst\s+{re.escape(const_name)}\b", text):
                errors.append(
                    f"retired hand-copied Rust vector constant `const {const_name}` reappeared in "
                    f"`{rel_path}`; keep it in `tests/vectors/*.vectors.json`"
                )
    return errors


def validate_audit_bindings(
    spec: dict,
    source_label: str,
    tracked_proof_files: set[str],
    audit_texts: dict[str, str],
) -> list[str]:
    """Verify `lean_module` and `lean_audit` exist and check every generated theorem/def."""
    errors: list[str] = []
    stem = gdv.lean_module_stem(spec["lean_module"])
    lean_rel = f"QCore/{stem}.lean"
    if lean_rel not in tracked_proof_files:
        errors.append(f"{source_label}: lean_module `{spec['lean_module']}` (`proof/{lean_rel}`) is not tracked")

    audit_name = spec["lean_audit"]
    if audit_name not in tracked_proof_files:
        errors.append(f"{source_label}: lean_audit `proof/{audit_name}` is not tracked")
        return errors

    text = audit_texts[audit_name]
    vectors_mod = f"QCore.Vectors.{stem}Vectors"
    if f"import {vectors_mod}" not in text:
        errors.append(
            f"{source_label}: `proof/{audit_name}` must `import {vectors_mod}`"
        )
    for table in spec["tables"]:
        if table.get("call_style", "struct") == "data":
            vec_def = f"{vectors_mod}.{gdv.snake_to_camel(table['name'])}Vectors"
            if f"#print axioms {vec_def}" not in text:
                errors.append(
                    f"{source_label}: `proof/{audit_name}` missing `#print axioms {vec_def}`"
                )
        else:
            thm = f"{vectors_mod}.{table['name']}_vectors_hold"
            if f"#print axioms {thm}" not in text:
                errors.append(
                    f"{source_label}: `proof/{audit_name}` missing `#print axioms {thm}`"
                )
    return errors


class DecisionVectorsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.crate_files = tf.tracked_files(REPO_ROOT / "crates")
        cls.vector_files = gdv.discover_vector_files(cls.crate_files, REPO_ROOT)
        cls.vectors_lean_files = tf.tracked_files(VECTORS_LEAN_DIR)
        cls.qcore_files = tf.tracked_files(PROOF_DIR / "QCore")
        cls.proof_rel_files = set(tf.tracked_relative(PROOF_DIR))
        cls.hand_copied = discover_hand_copied_vector_modules(REPO_ROOT)

    def test_generated_lean_vectors_are_up_to_date(self):
        self.assertGreaterEqual(len(self.vector_files), 6)
        errors = gdv.check_generated(
            self.vector_files,
            self.vectors_lean_files,
            REPO_ROOT,
            VECTORS_LEAN_DIR,
        )
        self.assertEqual(errors, [], "\n".join(errors))

    def test_lean_roots_include_generated_vector_modules(self):
        stale = gen_lean_roots.stale(self.qcore_files, PROOF_DIR)
        self.assertEqual(stale, [], f"stale Lean roots: {stale}")

    def test_every_vector_file_is_audited_in_lean(self):
        audit_texts: dict[str, str] = {}
        errors: list[str] = []
        for path in self.vector_files:
            rel = path.relative_to(REPO_ROOT).as_posix()
            spec = json.loads(path.read_text(encoding="utf-8"))
            audit_name = spec["lean_audit"]
            if audit_name in self.proof_rel_files and audit_name not in audit_texts:
                audit_texts[audit_name] = (PROOF_DIR / audit_name).read_text(encoding="utf-8")
            errors.extend(
                validate_audit_bindings(spec, rel, self.proof_rel_files, audit_texts)
            )
        self.assertEqual(errors, [], "\n".join(errors))

    def test_no_unenrolled_hand_copied_vector_modules(self):
        errors = check_enrollment(self.hand_copied, LEGACY_UNMIGRATED_VECTOR_MODULES)
        self.assertEqual(errors, [], "\n".join(errors))

    def test_retired_pilots_stay_gone(self):
        retired = {
            "crates/qcore-c-gateway/src/borrowed_actual_decay_cast.rs",
            "crates/qcore-c-gateway/src/custody_free_copy.rs",
            "crates/qcore-c-gateway/src/derived_null_premise_literal.rs",
        }
        self.assertEqual(self.hand_copied & retired, set())
        self.assertEqual(LEGACY_UNMIGRATED_VECTOR_MODULES & retired, set())

    def test_retired_lean_tables_stay_gone(self):
        lean_texts: dict[str, str] = {}
        for rel_path in RETIRED_LEAN_VECTOR_TABLES:
            proof_rel = rel_path.removeprefix("proof/")
            if proof_rel in self.proof_rel_files:
                lean_texts[rel_path] = (REPO_ROOT / rel_path).read_text(encoding="utf-8")
        errors = check_retired_lean_tables(lean_texts, RETIRED_LEAN_VECTOR_TABLES)
        self.assertEqual(errors, [], "\n".join(errors))

    def test_self_check_retired_lean_table_reappearance_fails_closed(self):
        fake_text = (
            "namespace QCore.ValueConnectives\n"
            "def mergeVectors : List (String × Bool) := []\n"
            "end QCore.ValueConnectives\n"
        )
        errors = check_retired_lean_tables(
            {"proof/QCore/ValueConnectives.lean": fake_text},
            RETIRED_LEAN_VECTOR_TABLES,
        )
        self.assertTrue(
            any("mergeVectors" in e and "ValueConnectives.lean" in e for e in errors),
            f"expected retired Lean table error naming mergeVectors, got: {errors}",
        )

    def test_self_check_data_table_schema_and_audit_binding(self):
        data_spec = {
            "schema_version": 1,
            "module": "sample_data",
            "lean_module": "QCore.ValueConnectives",
            "lean_audit": "AuditValueConnectives.lean",
            "tables": [
                {
                    "name": "sample_rows",
                    "call_style": "data",
                    "lean_output_type": "Bool",
                    "fields": [
                        {"name": "source", "lean_kind": "string", "lean_type": "String"}
                    ],
                    "output_kind": "bool",
                    "vectors": [
                        {
                            "id": "row_1",
                            "input": {"source": 'int f(void) { return "a\\b"; }'},
                            "expected": True,
                        }
                    ],
                }
            ],
        }
        rendered = gdv.render_lean_module(data_spec, "synthetic.vectors.json")
        self.assertIn("def sampleRowsVectors : List (String × Bool) :=", rendered)
        self.assertNotIn("theorem ", rendered)

        # Data table with lean_fn must fail closed.
        bad_fn = json.loads(json.dumps(data_spec))
        bad_fn["tables"][0]["lean_fn"] = "someFn"
        with self.assertRaises(gdv.VectorSpecError):
            gdv.validate_spec(bad_fn, "bad_fn.vectors.json")

        # Control character in string field must fail closed.
        bad_ctrl = json.loads(json.dumps(data_spec))
        bad_ctrl["tables"][0]["vectors"][0]["input"]["source"] = "bad\x00source"
        with self.assertRaises(gdv.VectorSpecError):
            gdv.validate_spec(bad_ctrl, "bad_ctrl.vectors.json")

        # Audit missing `#print axioms QCore.Vectors.ValueConnectivesVectors.sampleRowsVectors` fails closed.
        errors = validate_audit_bindings(
            data_spec,
            "synthetic.vectors.json",
            self.proof_rel_files,
            {"AuditValueConnectives.lean": "import QCore.Vectors.ValueConnectivesVectors\n"},
        )
        self.assertTrue(
            any("#print axioms QCore.Vectors.ValueConnectivesVectors.sampleRowsVectors" in e for e in errors),
            f"expected missing data-table #print axioms error, got: {errors}",
        )

    def test_self_check_unenrolled_module_fails_closed(self):
        fake = "crates/qcore-c-gateway/src/unmigrated_new_rule.rs"
        errors = check_enrollment(self.hand_copied | {fake}, LEGACY_UNMIGRATED_VECTOR_MODULES)
        self.assertTrue(
            any(fake in e and "vectors.json" in e for e in errors),
            f"expected unenrolled module error naming {fake}, got: {errors}",
        )

    def test_self_check_stale_and_missing_and_orphan_lean_fail_closed(self):
        sample_vec = self.vector_files[0]
        spec = json.loads(sample_vec.read_text(encoding="utf-8"))
        out_name = gdv.output_lean_filename(spec["lean_module"])
        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            # Missing generated file fails closed.
            missing_errors = gdv.check_generated([sample_vec], [], REPO_ROOT, tmp_dir)
            self.assertTrue(
                any("missing" in e and out_name in e for e in missing_errors),
                f"expected missing error for {out_name}, got: {missing_errors}",
            )
            # Stale generated file fails closed.
            stale_path = tmp_dir / out_name
            stale_path.write_text("-- stale content\n", encoding="utf-8")
            stale_errors = gdv.check_generated([sample_vec], [stale_path], REPO_ROOT, tmp_dir)
            self.assertTrue(
                any("stale" in e and out_name in e for e in stale_errors),
                f"expected stale error for {out_name}, got: {stale_errors}",
            )
            # Orphaned generated file fails closed.
            rendered = gdv.render_all([sample_vec], REPO_ROOT)[out_name]
            stale_path.write_text(rendered, encoding="utf-8")
            orphan_path = tmp_dir / "OrphanModuleVectors.lean"
            orphan_path.write_text("-- orphan\n", encoding="utf-8")
            orphan_errors = gdv.check_generated(
                [sample_vec], [stale_path, orphan_path], REPO_ROOT, tmp_dir
            )
            self.assertTrue(
                any("orphaned" in e and "OrphanModuleVectors.lean" in e for e in orphan_errors),
                f"expected orphan error, got: {orphan_errors}",
            )

    def test_self_check_lean_435_reserved_names_rejected(self):
        base_spec = {
            "schema_version": 1,
            "module": "sample_mod",
            "lean_module": "QCore.SampleMod",
            "lean_audit": "AuditSampleMod.lean",
            "tables": [
                {
                    "name": "sample_table",
                    "lean_fn": "decideSample",
                    "call_style": "args",
                    "lean_output_type": "Bool",
                    "fields": [{"name": "flag", "lean_kind": "bool", "lean_type": "Bool"}],
                    "output_kind": "bool",
                    "vectors": [{"id": "case_ok", "input": {"flag": True}, "expected": True}],
                }
            ],
        }
        for forbidden in sorted(gdv.FORBIDDEN_LEAN_435_NAMES):
            # Forbidden table name
            spec = json.loads(json.dumps(base_spec))
            spec["tables"][0]["name"] = forbidden
            with self.assertRaises(gdv.VectorSpecError):
                gdv.validate_spec(spec, "synthetic.vectors.json")
            # Forbidden field name
            spec = json.loads(json.dumps(base_spec))
            spec["tables"][0]["fields"][0]["name"] = forbidden
            spec["tables"][0]["vectors"][0]["input"] = {forbidden: True}
            with self.assertRaises(gdv.VectorSpecError):
                gdv.validate_spec(spec, "synthetic.vectors.json")
            # Forbidden vector id
            spec = json.loads(json.dumps(base_spec))
            spec["tables"][0]["vectors"][0]["id"] = forbidden
            with self.assertRaises(gdv.VectorSpecError):
                gdv.validate_spec(spec, "synthetic.vectors.json")
            # Forbidden enum value
            spec = json.loads(json.dumps(base_spec))
            spec["tables"][0]["fields"][0] = {
                "name": "kind",
                "lean_kind": "enum",
                "lean_type": "Kind",
            }
            spec["tables"][0]["vectors"][0]["input"] = {"kind": forbidden}
            with self.assertRaises(gdv.VectorSpecError):
                gdv.validate_spec(spec, "synthetic.vectors.json")

    def test_self_check_duplicate_vector_id_and_empty_table_rejected(self):
        spec = {
            "schema_version": 1,
            "module": "sample_mod",
            "lean_module": "QCore.SampleMod",
            "lean_audit": "AuditSampleMod.lean",
            "tables": [
                {
                    "name": "sample_table",
                    "lean_fn": "decideSample",
                    "call_style": "args",
                    "lean_output_type": "Bool",
                    "fields": [{"name": "flag", "lean_kind": "bool", "lean_type": "Bool"}],
                    "output_kind": "bool",
                    "vectors": [
                        {"id": "dup", "input": {"flag": True}, "expected": True},
                        {"id": "dup", "input": {"flag": False}, "expected": False},
                    ],
                }
            ],
        }
        with self.assertRaises(gdv.VectorSpecError):
            gdv.validate_spec(spec, "dup.vectors.json")

        spec["tables"][0]["vectors"] = []
        with self.assertRaises(gdv.VectorSpecError):
            gdv.validate_spec(spec, "empty.vectors.json")

    def test_self_check_missing_audit_binding_fails_closed(self):
        spec = json.loads(self.vector_files[0].read_text(encoding="utf-8"))
        audit_name = spec["lean_audit"]
        errors = validate_audit_bindings(
            spec,
            "synthetic.vectors.json",
            self.proof_rel_files,
            {audit_name: "-- empty audit\n"},
        )
        self.assertTrue(
            any("import QCore.Vectors." in e for e in errors),
            f"expected missing import error, got: {errors}",
        )
        self.assertTrue(
            any("#print axioms QCore.Vectors." in e for e in errors),
            f"expected missing #print axioms error, got: {errors}",
        )

    def test_retired_rust_constants_stay_gone(self):
        crate_rel = {p.relative_to(REPO_ROOT).as_posix() for p in self.crate_files}
        rust_texts: dict[str, str] = {}
        for rel_path in RETIRED_RUST_VECTOR_CONSTANTS:
            if rel_path in crate_rel:
                rust_texts[rel_path] = (REPO_ROOT / rel_path).read_text(encoding="utf-8")
        errors = check_retired_rust_constants(rust_texts, RETIRED_RUST_VECTOR_CONSTANTS)
        self.assertEqual(errors, [], "\n".join(errors))

    def test_self_check_retired_cpca_reappearance_fails_closed(self):
        fake_lean = (
            "namespace QCore.CellProtocolCloseActual\n"
            "def admissionVectors : List (Site × Bool) := []\n"
            "end QCore.CellProtocolCloseActual\n"
        )
        lean_errors = check_retired_lean_tables(
            {"proof/QCore/CellProtocolCloseActual.lean": fake_lean},
            {"proof/QCore/CellProtocolCloseActual.lean": ("admissionVectors",)},
        )
        self.assertTrue(
            any("admissionVectors" in e and "CellProtocolCloseActual.lean" in e for e in lean_errors),
            f"expected retired Lean table error naming admissionVectors, got: {lean_errors}",
        )

        fake_rust = "pub const ADMISSION_VECTORS: &[(Site, bool)] = &[];\n"
        rust_errors = check_retired_rust_constants(
            {"crates/gateway-rules/rule-38-descriptor-cells/src/close_actual.rs": fake_rust},
            RETIRED_RUST_VECTOR_CONSTANTS,
        )
        self.assertTrue(
            any("ADMISSION_VECTORS" in e and "close_actual.rs" in e for e in rust_errors),
            f"expected retired Rust constant error naming ADMISSION_VECTORS, got: {rust_errors}",
        )


if __name__ == "__main__":
    unittest.main()
