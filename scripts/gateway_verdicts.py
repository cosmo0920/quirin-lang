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

"""Gateway verdict lock sync and rule-citation gate (card TA-2, plan direction C).

Mirrors `providers/contracts.py check|sync`:

- `python3 scripts/gateway_verdicts.py check [--base <rev>]`
  1. Validates canonical JSON formatting (`sort_keys=True, indent=2` + `\\n`) and
     schema (`schema_version: 1`) of every tracked
     `crates/qcore-c-gateway/tests/locks/*.verdicts.lock`.
  2. Enforces enrollment (user decision 3): every tracked top-level
     `crates/qcore-c-gateway/tests/<suite>.rs` not in the frozen
     `LEGACY_UNLOCKED_GATEWAY_TESTS` allowlist must have a tracked
     `crates/qcore-c-gateway/tests/locks/<suite>.verdicts.lock`, and no orphaned
     locks or already-migrated allowlist entries may remain.
  3. When `--base <rev>` (or `QUIRIN_CARD_GATE_BASE`) is set:
     - Refuses `Unknown -> Safe` or `Pending -> Safe` without a new, valid
       `rule_citation` resolving to a tracked `docs/agents/rules/<id>.md` or
       tracked `proof/QCore/<Mod>.lean`.
     - Refuses `source_sha256` changes on a case that stays non-`Safe` without
       a new, valid `input_rewritten_under` citation.
     - Refuses deleting a locked case without a non-empty `retired_cases`
       entry (`reason`).
     - Refuses pinned-verdict expectation flips in allowlisted (unlocked)
       gateway integration test suites until that suite migrates to a lock.

- `python3 scripts/gateway_verdicts.py sync --suite <suite> [--rule <id>] [--retire-reason <text>]`
  1. Fails closed if Clang (`QCORE_CLANG` or `clang` on `PATH`) is unavailable.
  2. Runs `cargo test <test_link_config> -p qcore-c-gateway --test <suite>` with
     `QCORE_VERDICT_LOCK_EMIT=<tmp>`; on any test failure or missing emission,
     writes nothing and exits non-zero.
  3. Merges observed cases into `crates/qcore-c-gateway/tests/locks/<suite>.verdicts.lock`,
     enforcing all rule-citation, rewrite-citation, and retire-reason gates
     before writing canonical JSON.

Tracked-file discovery uses `scripts/tests/tracked_files.py` exclusively
(constraint 29 / W45-TEST-HYGIENE).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[1]
SCRIPTS_DIR = REPO_ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))
if str(SCRIPTS_DIR / "tests") not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR / "tests"))

import test_link_config  # noqa: E402
import tracked_files as tf  # noqa: E402

GATEWAY_TESTS_DIR = REPO_ROOT / "crates/qcore-c-gateway/tests"
LOCKS_DIR = GATEWAY_TESTS_DIR / "locks"
RULES_DIR = REPO_ROOT / "docs/agents/rules"
PROOF_QCORE_DIR = REPO_ROOT / "proof/QCore"

SCHEMA_VERSION = 1
EMIT_ENV_VAR = "QCORE_VERDICT_LOCK_EMIT"
LOCK_SUFFIX = ".verdicts.lock"

ALLOWED_VERDICTS = frozenset({"Safe", "Unsafe", "Unknown", "Pending"})
TOP_LEVEL_KEYS = frozenset({"schema_version", "suite", "cases", "retired_cases"})
REQUIRED_CASE_KEYS = frozenset({
    "contracts",
    "contracts_sha256",
    "diagnostics",
    "entry",
    "rule_citation",
    "source_sha256",
    "verdict",
})
ALLOWED_CASE_KEYS = REQUIRED_CASE_KEYS | frozenset({"input_rewritten_under"})
ALLOWED_RETIRED_KEYS = frozenset({"reason", "rule_citation"})
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")

# Non-suite subdirectories under crates/qcore-c-gateway/tests/
NON_SUITE_SUBDIRS = frozenset({"unit", "support", "fixtures", "locks"})

# Verdict-expectation tokens used to detect pinned verdict flips in unlocked
# allowlisted gateway integration tests when `--base` is supplied.
VERDICT_TOKEN_RE = re.compile(
    r'("Safe"|"Unsafe"|"Unknown"|"Pending"'
    r'|AnalysisStatus::(?:Safe|Unsafe|Unknown|Pending)\b'
    r'|\.(?:safe|unsafe_|unknown|refused|refuses_return)\s*\('
    r'|\bsafe\s*\(\s*\))'
)

# Frozen set of 303 top-level gateway integration test files present on TA-2's
# base revision `97501e6b8` that do not yet have `.verdicts.lock` files.
# Generated once on `97501e6b8` via:
#   git ls-files 'crates/qcore-c-gateway/tests/*.rs'
# keeping top-level `crates/qcore-c-gateway/tests/<stem>.rs` entries and
# excluding the 5 TA-2 pilot suites (`indirect_chain_access`,
# `return_position_pointer_leaf`, `cg06_value_connectives`,
# `return_expression_families`, `slot_move_interior_borrow`).
#
# Do NOT append new files to this allowlist. Any new gateway integration test
# file, and any allowlisted file whose pinned verdict is flipped, must ship a
# `crates/qcore-c-gateway/tests/locks/<suite>.verdicts.lock` and be removed
# from this set (user decision 3; docs/agents/validation.md).
LEGACY_UNLOCKED_GATEWAY_TESTS = frozenset({
    "abi_enum_const_pp",
    "access_path_position_residuals",
    "access_path_positions",
    "access_path_statements",
    "address_of_member",
    "adversarial_never_safe",
    "ag1_indirect_member_access",
    "ag2_unresolved_alias",
    "alias_aggregate",
    "ampersand_run_parity",
    "app_rk_callbacks",
    "assignment_destination_suffix",
    "atomic_publication_source",
    "atomic_source_route",
    "atomic_weak_memory_events",
    "boolean_frame_helpers",
    "borrow_liveness_boundary",
    "borrow_residuals_boundary",
    "borrowed_field_actuals",
    "bound_untracked_roots",
    "bounds_body_evidence",
    "branch_condition_calls",
    "builtin_expect_null_test",
    "c03_neutral_frame_recursion_probe",
    "c_numeric_abi_llp64",
    "c_numeric_domain",
    "call_argument_access",
    "call_with_deref_actual",
    "callback_candidate_scope",
    "callback_literal_premise",
    "callback_member_data_only",
    "callback_member_released_effect_order",
    "callback_requirement_fold",
    "callback_table_member_path_states",
    "callee_retention_class1",
    "caller_frame_hold",
    "cast_formalization",
    "cell_array_slots",
    "cell_guard_result_range",
    "cell_protocol_close_actual",
    "cell_protocol_fb_declarations",
    "cell_protocol_per_end_guards",
    "cell_protocol_release_window_frames",
    "cell_result_set_alignment",
    "certificate_scope",
    "cfl_mpack_external_declarations",
    "cg02_elaboration",
    "cg03_call_instantiation",
    "cg05_elaborator_call_footprints",
    "cg05_nested_call_effects",
    "cg06_connective_footprints",
    "cg07_statement_expressions",
    "cg08_casts_and_type_queries",
    "cg10_sole_residual_contracts",
    "cg11_pointer_stores",
    "cg12_void_view_readback",
    "cg14_aggregate_values",
    "cg16_index_extents",
    "cg21_call_exits",
    "cg22_callback_registry",
    "cg22_indirect_calls",
    "cg22_op_callbacks",
    "cg24_frames_and_relations",
    "cg26_tail_residual_actuals",
    "cg26_variadics",
    "cg30_dialects_flags_types",
    "chained_assignment",
    "chained_tail",
    "checked_allocator_constructors",
    "checked_result_null",
    "chunk_source_reason_codes",
    "chunkio_meta_len_bounds",
    "clang_gap_phase1",
    "clang_gap_phase2",
    "clang_gap_phase3",
    "clang_gap_phase4",
    "collector_identity",
    "condition_acquisition",
    "condition_call_desugar",
    "condition_leaf_reads",
    "const_scalar_cursor",
    "constant_do_while",
    "constructor_residuals",
    "container_root_reach",
    "contextual_recursion",
    "contract_clause_standing",
    "contract_conflict_hold",
    "contract_deferred_review",
    "contract_dependencies",
    "contract_noreturn_borrowed_tails",
    "contract_pin_hold",
    "counted_users_conditioned",
    "cross_unit_elements_released",
    "cross_unit_summary",
    "custody_summary_regression",
    "declared_entry_check",
    "deep_unit_ast",
    "deref_parts_null",
    "derived_result",
    "derived_result_returned",
    "descriptor_cell_protocols",
    "descriptor_cells",
    "descriptor_custody",
    "detach_lookup_membership",
    "detach_same_item",
    "detach_wrapper_composition",
    "e01_denominator_coverage",
    "e01_f1_raw_tokenizer",
    "e01_raw_cond",
    "e01_source_enumeration",
    "e01_stdin_attribution",
    "element_destroyer",
    "element_release_summary",
    "embedded_list_borrowed_container",
    "event_holder_frame",
    "event_loop_retention",
    "event_removal_wrapper",
    "exposed_leak_mechanisms",
    "field_link_join",
    "fixture_text_support",
    "fluent_otel_proto_contracts",
    "footprint_connection",
    "frame_holder_shadowed_name",
    "frame_interior_custody",
    "function_linker",
    "function_pointer_declarators",
    "gapo_return_correctness",
    "gateway_c_location",
    "gateway_rule_switches",
    "generic_selection",
    "guard_correlated_census",
    "handoff_candidate_own_callbacks",
    "handoff_direct_call",
    "hash_contracts",
    "in_place_mention_guard",
    "in_place_regex_certified",
    "in_place_regex_failure_use",
    "index_traversal",
    "indexed_collection",
    "indirect_access_sole_blockers",
    "indirect_access_sole_residuals",
    "indirect_access_sole_residuals_r2",
    "indirect_access_sole_residuals_r3",
    "indirect_scalar_access",
    "intrusive_list_iteration",
    "jumped_shadow_formal_readings",
    "k1_call_actual_access",
    "k2_no_typed_access",
    "k3_pointer_valued_stores",
    "k5_local_origin_aliases",
    "k6_direct_position_access",
    "k7_residual_causes",
    "later_declarator_initialiser",
    "layout_extents",
    "leak_pin_audit",
    "lexical_closure_nested_assignment",
    "libc_gap_declarations",
    "libc_reading_dependencies",
    "libc_reading_site_evidence",
    "librdkafka_header_inlines",
    "link_member_premises",
    "list_length_bound",
    "literal_decay_readings",
    "loader_abi",
    "loader_abi_modes",
    "log_print_member_contracts",
    "loop_lifetime_s3",
    "loop_measure",
    "loop_reacquisition_leak",
    "loop_site_generations",
    "loop_switch_condition_calls",
    "loops_recursion_budgets",
    "may_alias_boundary",
    "member_access_projection",
    "member_effect_component_scope",
    "member_effect_stores",
    "member_effect_summary",
    "member_path_direct_call",
    "member_path_invocation_premise",
    "member_path_release",
    "member_release_untyped_base",
    "member_store_retention",
    "member_value_helper",
    "metric_aggregate_contracts",
    "metric_trace_contract_gaps",
    "monkey_vhost_property_custody",
    "name_keyed_holder_shadowing",
    "neighbours",
    "neutral_expression_positions",
    "neutral_frame_recursion",
    "neutral_reach_census",
    "null_candidate_triage",
    "null_member_invariant_scope",
    "null_member_premise",
    "null_premise_custody",
    "null_safety_property",
    "null_triage_unresolved_paths",
    "null_witness_guard_correlation",
    "nullable_guarded_release",
    "nullable_lazy_constructor",
    "o04_arms",
    "o04_b08",
    "o04_b09b10",
    "o04_constructor_caller",
    "o04_read_bound",
    "o04_trace",
    "onigmo_user_crate_fixtures",
    "op_constructor_declarations",
    "openssl_callback_slots",
    "openssl_undeclared_handshake_callbacks",
    "openssl_unstated_callback_slots",
    "ordered_lifetime",
    "otel_null_conditional_reading",
    "out_parameter_body_summary",
    "out_parameter_scalar_frame_premise",
    "out_slot_call_write_aliasing",
    "out_slot_keep_or_deliver",
    "outer_record_graph",
    "owned_out_formal_delivery",
    "owned_out_member_slot",
    "parenthesised_callee",
    "premise_flow_dependencies",
    "prepared_failure",
    "prepared_translation_unit",
    "prod_contracts",
    "publication_custody",
    "quant_index_checks",
    "reach_gate_positions",
    "reader_gaps",
    "reading_site_domain",
    "refcount_reference_returning",
    "refcount_resource_kind",
    "reference_drop_null_accepting",
    "refused_call_hand_on",
    "refused_store_hand_on",
    "refuted_contract_foreign_unlink",
    "refuted_contract_withdrawal",
    "relational_postconditions",
    "released_binding_correlation",
    "resource_kinds",
    "resource_kinds_lean",
    "result_constructors",
    "result_set_derivation",
    "retaining_call_minted_name",
    "retention_guard",
    "retention_null_constant",
    "retry_lifetime",
    "return_code_handoff",
    "return_family_deref_resolved_cast",
    "return_family_star_cast",
    "return_family_star_outside_parentheses",
    "return_family_type_group",
    "return_family_untracked_arith_access",
    "return_family_untracked_conditional_access",
    "return_family_untracked_deref_cast",
    "return_family_untracked_member_cast",
    "return_family_untracked_reversed_subscript",
    "return_position_modeled_call",
    "return_refused_call_lowering",
    "return_strict_member_null",
    "review_hold_standing",
    "rko_union_layout",
    "rule32a_hold",
    "rule33_switch",
    "rule36_switch",
    "rule37_switch",
    "rule50_consumer_composition",
    "scalar_form_census",
    "scalar_member_store",
    "scalar_noop_alias",
    "scalar_precedence",
    "scalar_read_identity",
    "scalar_route_exit_edge",
    "scalar_statement_forms",
    "serve_forwarded_callback_formals",
    "settled_leak_joined",
    "settled_leak_other_refusal",
    "sizeof_operand",
    "small_bundle",
    "sr5_soundness",
    "storage_duration_volatile",
    "sub_object_stores",
    "summary_validation_premises",
    "sup07_refused_test_accusation",
    "thread_key_in_place",
    "thread_local_custody_free_read",
    "typed_body_comparison",
    "typed_const_pointer_value",
    "typed_field_access",
    "typed_root_declarations",
    "union_bitfield_places",
    "union_opaque_writes",
    "untracked_base_null_join",
    "va_loop_pointer_arg",
    "verdict_fold",
    "w46_external_callee_contracts",
    "w46_libc_event_contract_gaps",
    "w46_routing_query_contracts",
    "w47_callee_closure_r2",
    "w48_bottom_up_callee_bodies",
    "w48_callee_closure_r3",
    "w48_external_callee_contracts",
    "written_set_derivation",
})


def canonical_json(data: Any) -> str:
    """Canonical JSON serialization matching `providers/contracts.py`."""
    return json.dumps(data, indent=2, sort_keys=True) + "\n"


def discover_rule_ids() -> set[str]:
    """Return tracked rule IDs from `docs/agents/rules/<id>.md` (excluding README.md)."""
    rule_ids: set[str] = set()
    for path in tf.tracked_files(RULES_DIR):
        if path.suffix != ".md" or path.name == "README.md":
            continue
        rule_ids.add(path.stem)
    return rule_ids


def discover_lean_modules() -> set[str]:
    """Return tracked `QCore.<Module>` names from `proof/QCore/**/*.lean`."""
    modules: set[str] = set()
    for rel in tf.tracked_relative(PROOF_QCORE_DIR):
        if not rel.endswith(".lean"):
            continue
        mod_path = rel[: -len(".lean")].replace("/", ".")
        modules.add(f"QCore.{mod_path}")
    return modules


def discover_top_level_gateway_tests() -> set[str]:
    """Return stems of tracked top-level `crates/qcore-c-gateway/tests/<stem>.rs`."""
    stems: set[str] = set()
    for rel in tf.tracked_relative(GATEWAY_TESTS_DIR):
        if "/" in rel or not rel.endswith(".rs"):
            continue
        stems.add(rel[: -len(".rs")])
    return stems


def discover_tracked_locks() -> dict[str, Path]:
    """Return `{suite_stem: Path}` for tracked `crates/qcore-c-gateway/tests/locks/*.verdicts.lock`."""
    locks: dict[str, Path] = {}
    for path in tf.tracked_files(LOCKS_DIR):
        if not path.name.endswith(LOCK_SUFFIX):
            continue
        stem = path.name[: -len(LOCK_SUFFIX)]
        locks[stem] = path
    return locks


def resolve_citation(
    citation: str,
    known_rules: set[str],
    known_lean_modules: set[str],
) -> bool:
    """Return True iff `citation` resolves to a tracked rule doc or tracked Lean module.

    Accepted spellings:
    - `<id>` matching `docs/agents/rules/<id>.md` (e.g. `"118"`, `"10z"`, `"13a"`)
    - `docs/agents/rules/<id>.md`
    - `QCore.<Module>` matching `proof/QCore/<Module>.lean`
    - `proof/QCore/<Module>.lean`
    """
    if not isinstance(citation, str) or not citation or citation != citation.strip():
        return False
    if citation in known_rules:
        return True
    if citation.startswith("docs/agents/rules/") and citation.endswith(".md"):
        stem = citation[len("docs/agents/rules/") : -len(".md")]
        return "/" not in stem and stem in known_rules
    if citation in known_lean_modules:
        return True
    if citation.startswith("proof/QCore/") and citation.endswith(".lean"):
        rel = citation[len("proof/QCore/") : -len(".lean")]
        return f"QCore.{rel.replace('/', '.')}" in known_lean_modules
    return False


def validate_lock_text(
    raw_text: str,
    suite_expected: str | None,
    known_rules: set[str],
    known_lean_modules: set[str],
) -> tuple[dict[str, Any] | None, list[str]]:
    """Validate canonical formatting, schema, and citations of a `.verdicts.lock`."""
    errors: list[str] = []
    label = suite_expected or "<lock>"
    try:
        data = json.loads(raw_text)
    except json.JSONDecodeError as exc:
        return None, [f"lock `{label}`: invalid JSON: {exc}"]

    if not isinstance(data, dict):
        return None, [f"lock `{label}`: top-level JSON value must be an object"]

    expected_text = canonical_json(data)
    if raw_text != expected_text:
        errors.append(
            f"lock `{label}`: non-canonical JSON formatting (must be sort_keys=True, indent=2, "
            f"LF line endings, trailing newline); run `python3 scripts/gateway_verdicts.py sync --suite {label}`"
        )

    extra_top = sorted(set(data.keys()) - TOP_LEVEL_KEYS)
    if extra_top:
        errors.append(f"lock `{label}`: unknown top-level key(s): {extra_top}")

    if data.get("schema_version") != SCHEMA_VERSION:
        errors.append(
            f"lock `{label}`: unsupported schema_version {data.get('schema_version')!r} "
            f"(expected {SCHEMA_VERSION})"
        )

    suite = data.get("suite")
    if not isinstance(suite, str) or not suite:
        errors.append(f"lock `{label}`: `suite` must be a non-empty string")
    elif suite_expected is not None and suite != suite_expected:
        errors.append(
            f"lock `{label}`: `suite` field is {suite!r}, expected {suite_expected!r}"
        )

    cases = data.get("cases")
    if not isinstance(cases, dict):
        errors.append(f"lock `{label}`: `cases` must be an object")
        return data, errors

    for case_id, case in cases.items():
        if not isinstance(case_id, str) or not case_id:
            errors.append(f"lock `{label}`: empty or non-string case id {case_id!r}")
            continue
        if not isinstance(case, dict):
            errors.append(f"lock `{label}` case `{case_id}`: value must be an object")
            continue
        missing = sorted(REQUIRED_CASE_KEYS - set(case.keys()))
        if missing:
            errors.append(f"lock `{label}` case `{case_id}`: missing required key(s): {missing}")
        extra = sorted(set(case.keys()) - ALLOWED_CASE_KEYS)
        if extra:
            errors.append(f"lock `{label}` case `{case_id}`: unknown key(s): {extra}")

        verdict = case.get("verdict")
        if verdict not in ALLOWED_VERDICTS:
            errors.append(
                f"lock `{label}` case `{case_id}`: invalid verdict {verdict!r} "
                f"(expected one of {sorted(ALLOWED_VERDICTS)})"
            )
        for sha_key in ("source_sha256", "contracts_sha256"):
            val = case.get(sha_key)
            if not isinstance(val, str) or not SHA256_RE.match(val):
                errors.append(
                    f"lock `{label}` case `{case_id}`: `{sha_key}` must be 64 lowercase hex chars"
                )
        for str_key in ("entry", "contracts"):
            val = case.get(str_key)
            if not isinstance(val, str) or not val:
                errors.append(
                    f"lock `{label}` case `{case_id}`: `{str_key}` must be a non-empty string"
                )
        diags = case.get("diagnostics")
        if not isinstance(diags, list) or not all(isinstance(d, str) for d in diags):
            errors.append(
                f"lock `{label}` case `{case_id}`: `diagnostics` must be a list of strings"
            )
        elif diags != sorted(diags):
            errors.append(
                f"lock `{label}` case `{case_id}`: `diagnostics` must be sorted canonically"
            )

        cit = case.get("rule_citation")
        if cit is not None:
            if not isinstance(cit, str) or not resolve_citation(
                cit, known_rules, known_lean_modules
            ):
                errors.append(
                    f"lock `{label}` case `{case_id}`: `rule_citation` {cit!r} resolves to "
                    "neither a tracked `docs/agents/rules/<id>.md` nor a tracked `proof/QCore/<Mod>.lean`"
                )

        rw = case.get("input_rewritten_under")
        if rw is not None:
            if not isinstance(rw, str) or not resolve_citation(
                rw, known_rules, known_lean_modules
            ):
                errors.append(
                    f"lock `{label}` case `{case_id}`: `input_rewritten_under` {rw!r} resolves to "
                    "neither a tracked `docs/agents/rules/<id>.md` nor a tracked `proof/QCore/<Mod>.lean`"
                )

    if "retired_cases" in data:
        retired = data["retired_cases"]
        if not isinstance(retired, dict) or not retired:
            errors.append(
                f"lock `{label}`: `retired_cases` must be a non-empty object when present"
            )
        else:
            for case_id, entry in retired.items():
                if case_id in cases:
                    errors.append(
                        f"lock `{label}` case `{case_id}`: cannot appear in both `cases` and `retired_cases`"
                    )
                if not isinstance(entry, dict):
                    errors.append(
                        f"lock `{label}` retired case `{case_id}`: value must be an object"
                    )
                    continue
                extra = sorted(set(entry.keys()) - ALLOWED_RETIRED_KEYS)
                if extra:
                    errors.append(
                        f"lock `{label}` retired case `{case_id}`: unknown key(s): {extra}"
                    )
                reason = entry.get("reason")
                if not isinstance(reason, str) or not reason.strip():
                    errors.append(
                        f"lock `{label}` retired case `{case_id}`: `reason` must be a non-empty string"
                    )
                rcit = entry.get("rule_citation")
                if rcit is not None and (
                    not isinstance(rcit, str)
                    or not resolve_citation(rcit, known_rules, known_lean_modules)
                ):
                    errors.append(
                        f"lock `{label}` retired case `{case_id}`: `rule_citation` {rcit!r} resolves "
                        "to neither a tracked `docs/agents/rules/<id>.md` nor a tracked `proof/QCore/<Mod>.lean`"
                    )

    return data, errors


def check_lock_diff(
    suite: str,
    base_lock: dict[str, Any] | None,
    new_lock: dict[str, Any],
    known_rules: set[str],
    known_lean_modules: set[str],
) -> list[str]:
    """Enforce rule-citation, rewrite-citation, and retire-reason gates on a lock pair."""
    if base_lock is None:
        return []
    errors: list[str] = []
    base_cases = base_lock.get("cases", {})
    new_cases = new_lock.get("cases", {})
    retired_cases = new_lock.get("retired_cases", {})

    for case_id, old_case in sorted(base_cases.items()):
        if case_id not in new_cases:
            retired = retired_cases.get(case_id)
            if (
                not isinstance(retired, dict)
                or not isinstance(retired.get("reason"), str)
                or not retired["reason"].strip()
            ):
                errors.append(
                    f"suite `{suite}` case `{case_id}`: deleted locked case without a retire "
                    "reason in `retired_cases`; re-run sync with `--retire-reason <text>`"
                )
            elif retired.get("rule_citation") is not None and not resolve_citation(
                retired["rule_citation"], known_rules, known_lean_modules
            ):
                errors.append(
                    f"suite `{suite}` retired case `{case_id}`: `rule_citation` "
                    f"{retired['rule_citation']!r} resolves to neither a tracked "
                    "`docs/agents/rules/<id>.md` nor a tracked `proof/QCore/<Mod>.lean`"
                )
            continue

        new_case = new_cases[case_id]
        old_verdict = old_case.get("verdict")
        new_verdict = new_case.get("verdict")

        # (a) Unknown -> Safe and (b) Pending -> Safe require a new, valid rule_citation.
        if old_verdict in ("Unknown", "Pending") and new_verdict == "Safe":
            cit = new_case.get("rule_citation")
            old_cit = old_case.get("rule_citation")
            if not isinstance(cit, str) or not cit.strip():
                errors.append(
                    f"suite `{suite}` case `{case_id}`: `{old_verdict} -> Safe` transition "
                    "requires a non-null `rule_citation` (pass `--rule <rule-id>` to sync)"
                )
            elif cit == old_cit:
                errors.append(
                    f"suite `{suite}` case `{case_id}`: `{old_verdict} -> Safe` transition "
                    f"must update `rule_citation` (unchanged from base: {cit!r})"
                )
            elif not resolve_citation(cit, known_rules, known_lean_modules):
                errors.append(
                    f"suite `{suite}` case `{case_id}`: `rule_citation` {cit!r} resolves to "
                    "neither a tracked `docs/agents/rules/<id>.md` nor a tracked `proof/QCore/<Mod>.lean`"
                )

        # (d) source_sha256 change on a case that stays non-Safe requires input_rewritten_under.
        if (
            old_verdict != "Safe"
            and new_verdict != "Safe"
            and old_case.get("source_sha256") != new_case.get("source_sha256")
        ):
            rw = new_case.get("input_rewritten_under")
            old_rw = old_case.get("input_rewritten_under")
            if not isinstance(rw, str) or not rw.strip():
                errors.append(
                    f"suite `{suite}` case `{case_id}`: `source_sha256` changed on non-Safe "
                    f"case (`{old_verdict} -> {new_verdict}`) without `input_rewritten_under` "
                    "(pass `--rule <rule-id>` to sync)"
                )
            elif rw == old_rw:
                errors.append(
                    f"suite `{suite}` case `{case_id}`: `source_sha256` changed on non-Safe "
                    f"case (`{old_verdict} -> {new_verdict}`) with unchanged "
                    f"`input_rewritten_under` ({rw!r})"
                )
            elif not resolve_citation(rw, known_rules, known_lean_modules):
                errors.append(
                    f"suite `{suite}` case `{case_id}`: `input_rewritten_under` {rw!r} resolves "
                    "to neither a tracked `docs/agents/rules/<id>.md` nor a tracked `proof/QCore/<Mod>.lean`"
                )

    return errors


def check_enrollment(
    top_level_test_stems: set[str],
    lock_stems: set[str],
    legacy_allowlist: frozenset[str],
) -> list[str]:
    """Enforce user decision 3: every non-allowlisted gateway test file must have a lock."""
    errors: list[str] = []
    for stem in sorted(top_level_test_stems - legacy_allowlist):
        if stem not in lock_stems:
            errors.append(
                f"gateway integration test `crates/qcore-c-gateway/tests/{stem}.rs` is not in "
                "LEGACY_UNLOCKED_GATEWAY_TESTS and has no verdict lock "
                f"`crates/qcore-c-gateway/tests/locks/{stem}{LOCK_SUFFIX}` "
                "(user decision 3; see docs/agents/validation.md#gateway-verdict-locks)"
            )
    for stem in sorted(lock_stems):
        if stem not in top_level_test_stems:
            errors.append(
                f"orphaned verdict lock `crates/qcore-c-gateway/tests/locks/{stem}{LOCK_SUFFIX}` "
                f"has no corresponding test file `crates/qcore-c-gateway/tests/{stem}.rs`"
            )
        if stem in legacy_allowlist:
            errors.append(
                f"migrated suite `{stem}` has a verdict lock and must be removed from "
                "LEGACY_UNLOCKED_GATEWAY_TESTS in scripts/gateway_verdicts.py"
            )
    return errors


def _strip_line_comment(line: str) -> str:
    """Strip a `//` comment outside string literals (heuristic for Rust test lines)."""
    in_str = False
    escaped = False
    for idx, ch in enumerate(line):
        if escaped:
            escaped = False
            continue
        if ch == "\\" and in_str:
            escaped = True
            continue
        if ch == '"':
            in_str = not in_str
            continue
        if not in_str and ch == "/" and idx + 1 < len(line) and line[idx + 1] == "/":
            return line[:idx]
    return line


def _suite_stem_for_test_path(rel_path: str) -> str | None:
    prefix = "crates/qcore-c-gateway/tests/"
    if not rel_path.startswith(prefix) or not rel_path.endswith(".rs"):
        return None
    sub = rel_path[len(prefix) :]
    if "/" not in sub:
        return sub[: -len(".rs")]
    head = sub.split("/", 1)[0]
    if head in NON_SUITE_SUBDIRS:
        return None
    return head


def check_unlocked_verdict_flips(
    diff_text: str,
    lock_stems: set[str],
    legacy_allowlist: frozenset[str],
) -> list[str]:
    """Detect pinned-verdict expectation flips in allowlisted (unlocked) gateway tests."""
    errors: list[str] = []
    current_path: str | None = None
    removed_tokens: set[str] = set()
    added_tokens: set[str] = set()
    flagged_suites: set[str] = set()

    def flush_hunk() -> None:
        if current_path is None:
            return
        stem = _suite_stem_for_test_path(current_path)
        if stem is None or stem in lock_stems or stem not in legacy_allowlist:
            return
        if stem in flagged_suites:
            return
        if removed_tokens and added_tokens and removed_tokens != added_tokens:
            flagged_suites.add(stem)
            errors.append(
                f"allowlisted suite `{stem}` (edited in `{current_path}`) flips a pinned verdict "
                f"expectation ({sorted(removed_tokens)} -> {sorted(added_tokens)}) without a "
                f"verdict lock; migrate it to `crates/qcore-c-gateway/tests/locks/{stem}{LOCK_SUFFIX}` "
                "and remove it from LEGACY_UNLOCKED_GATEWAY_TESTS "
                "(docs/agents/validation.md#gateway-verdict-locks)"
            )

    for raw_line in diff_text.splitlines():
        if raw_line.startswith("diff --git "):
            flush_hunk()
            removed_tokens = set()
            added_tokens = set()
            current_path = None
        elif raw_line.startswith("+++ b/"):
            current_path = raw_line[len("+++ b/") :]
        elif raw_line.startswith("@@ "):
            flush_hunk()
            removed_tokens = set()
            added_tokens = set()
        elif raw_line.startswith("-") and not raw_line.startswith("---"):
            code = _strip_line_comment(raw_line[1:])
            for match in VERDICT_TOKEN_RE.finditer(code):
                removed_tokens.add(match.group(1))
        elif raw_line.startswith("+") and not raw_line.startswith("+++"):
            code = _strip_line_comment(raw_line[1:])
            for match in VERDICT_TOKEN_RE.finditer(code):
                added_tokens.add(match.group(1))

    flush_hunk()
    return errors


def _git_show_optional(rev: str, rel_path: str) -> str | None:
    result = subprocess.run(
        ["git", "-C", str(REPO_ROOT), "show", f"{rev}:{rel_path}"],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        return None
    return result.stdout


def _git_diff_gateway_tests(base: str) -> str:
    result = subprocess.run(
        [
            "git",
            "-C",
            str(REPO_ROOT),
            "diff",
            "-U0",
            base,
            "--",
            "crates/qcore-c-gateway/tests",
        ],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(
            f"`git diff -U0 {base} -- crates/qcore-c-gateway/tests` failed (exit {result.returncode}): "
            + result.stderr.strip()
        )
    return result.stdout


def require_clang(env: dict[str, str] | None = None) -> str:
    """Fail-closed check that Clang (`QCORE_CLANG` or `clang` on PATH) is runnable."""
    env_map = env if env is not None else dict(os.environ)
    explicit = env_map.get("QCORE_CLANG")
    if explicit is not None:
        if not explicit.strip():
            raise RuntimeError("QCORE_CLANG is set but empty; refusing to sync verdict locks")
        clang_path = explicit
    else:
        found = shutil.which("clang", path=env_map.get("PATH", ""))
        if not found:
            raise RuntimeError(
                "Clang not found (set QCORE_CLANG or run through private/toolchain/env.sh); "
                "refusing to sync verdict locks"
            )
        clang_path = found
    try:
        probe = subprocess.run(
            [clang_path, "--version"],
            capture_output=True,
            text=True,
            env=env_map,
        )
    except OSError as exc:
        raise RuntimeError(
            f"failed to execute Clang `{clang_path}` ({exc}); refusing to sync verdict locks"
        ) from exc
    if probe.returncode != 0:
        raise RuntimeError(
            f"`{clang_path} --version` failed (exit {probe.returncode}); "
            "refusing to sync verdict locks"
        )
    return clang_path


def merge_observed_into_lock(
    suite: str,
    observed_cases: dict[str, dict[str, Any]],
    existing_lock: dict[str, Any] | None,
    rule: str | None,
    retire_reason: str | None,
    known_rules: set[str],
    known_lean_modules: set[str],
) -> tuple[dict[str, Any], list[str]]:
    """Merge emitted observed cases into an existing (or new) lock dict, fail-closed."""
    errors: list[str] = []
    if rule is not None and not resolve_citation(rule, known_rules, known_lean_modules):
        errors.append(
            f"--rule {rule!r} resolves to neither a tracked `docs/agents/rules/<id>.md` "
            "nor a tracked `proof/QCore/<Mod>.lean`"
        )
        return {}, errors

    existing_cases = existing_lock.get("cases", {}) if existing_lock else {}
    existing_retired = (
        dict(existing_lock.get("retired_cases", {})) if existing_lock else {}
    )
    merged_cases: dict[str, dict[str, Any]] = {}

    for case_id, obs in sorted(observed_cases.items()):
        old = existing_cases.get(case_id)
        entry: dict[str, Any] = {
            "contracts": obs["contracts"],
            "contracts_sha256": obs["contracts_sha256"],
            "diagnostics": sorted(obs["diagnostics"]),
            "entry": obs["entry"],
            "rule_citation": old.get("rule_citation") if old else None,
            "source_sha256": obs["source_sha256"],
            "verdict": obs["verdict"],
        }
        if old and old.get("input_rewritten_under") is not None:
            entry["input_rewritten_under"] = old["input_rewritten_under"]

        if old is not None:
            old_v = old.get("verdict")
            new_v = entry["verdict"]
            if old_v in ("Unknown", "Pending") and new_v == "Safe":
                if rule is None:
                    errors.append(
                        f"suite `{suite}` case `{case_id}`: `{old_v} -> Safe` transition "
                        "requires `--rule <rule-id>`"
                    )
                else:
                    entry["rule_citation"] = rule
            if (
                old_v != "Safe"
                and new_v != "Safe"
                and old.get("source_sha256") != entry["source_sha256"]
            ):
                if rule is None:
                    errors.append(
                        f"suite `{suite}` case `{case_id}`: `source_sha256` changed on non-Safe "
                        f"case (`{old_v} -> {new_v}`) and requires `--rule <rule-id>`"
                    )
                else:
                    entry["input_rewritten_under"] = rule

        # If a previously retired case reappears, remove it from retired_cases.
        existing_retired.pop(case_id, None)
        merged_cases[case_id] = entry

    for old_id in sorted(existing_cases.keys()):
        if old_id not in merged_cases:
            if not retire_reason or not retire_reason.strip():
                errors.append(
                    f"suite `{suite}` case `{old_id}`: removed from test output; "
                    "pass `--retire-reason <text>` to retire a locked case"
                )
            else:
                retired_entry: dict[str, Any] = {"reason": retire_reason.strip()}
                if rule is not None:
                    retired_entry["rule_citation"] = rule
                existing_retired[old_id] = retired_entry

    new_lock: dict[str, Any] = {
        "schema_version": SCHEMA_VERSION,
        "suite": suite,
        "cases": merged_cases,
    }
    if existing_retired:
        new_lock["retired_cases"] = existing_retired

    if not errors:
        errors.extend(
            check_lock_diff(
                suite, existing_lock, new_lock, known_rules, known_lean_modules
            )
        )
    return new_lock, errors


def cmd_check(base: str | None) -> int:
    known_rules = discover_rule_ids()
    known_lean_modules = discover_lean_modules()
    top_level_tests = discover_top_level_gateway_tests()
    tracked_locks = discover_tracked_locks()

    errors: list[str] = []
    errors.extend(
        check_enrollment(
            top_level_tests, set(tracked_locks.keys()), LEGACY_UNLOCKED_GATEWAY_TESTS
        )
    )

    for suite, lock_path in sorted(tracked_locks.items()):
        raw = lock_path.read_text(encoding="utf-8")
        new_lock, val_errors = validate_lock_text(
            raw, suite, known_rules, known_lean_modules
        )
        errors.extend(val_errors)
        if base and new_lock is not None:
            rel_path = lock_path.relative_to(REPO_ROOT).as_posix()
            base_raw = _git_show_optional(base, rel_path)
            base_lock = json.loads(base_raw) if base_raw is not None else None
            errors.extend(
                check_lock_diff(
                    suite, base_lock, new_lock, known_rules, known_lean_modules
                )
            )

    if base:
        try:
            diff_text = _git_diff_gateway_tests(base)
        except RuntimeError as exc:
            errors.append(str(exc))
        else:
            errors.extend(
                check_unlocked_verdict_flips(
                    diff_text, set(tracked_locks.keys()), LEGACY_UNLOCKED_GATEWAY_TESTS
                )
            )

    if errors:
        for err in errors:
            print(f"error: {err}", file=sys.stderr)
        return 1
    print(
        f"gateway_verdicts check: OK ({len(tracked_locks)} lock(s), "
        f"{len(top_level_tests)} top-level gateway test(s)"
        + (f", base={base}" if base else "")
        + ")"
    )
    return 0


def cmd_sync(suite: str, rule: str | None, retire_reason: str | None) -> int:
    try:
        clang_path = require_clang()
    except RuntimeError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    test_file = GATEWAY_TESTS_DIR / f"{suite}.rs"
    if not test_file.is_file():
        print(
            f"error: suite `{suite}` has no test file at `{test_file.relative_to(REPO_ROOT)}`",
            file=sys.stderr,
        )
        return 1

    known_rules = discover_rule_ids()
    known_lean_modules = discover_lean_modules()
    if rule is not None and not resolve_citation(rule, known_rules, known_lean_modules):
        print(
            f"error: --rule {rule!r} resolves to neither a tracked `docs/agents/rules/<id>.md` "
            "nor a tracked `proof/QCore/<Mod>.lean`",
            file=sys.stderr,
        )
        return 1

    lock_path = LOCKS_DIR / f"{suite}{LOCK_SUFFIX}"
    existing_lock: dict[str, Any] | None = None
    if lock_path.is_file():
        existing_lock, val_errors = validate_lock_text(
            lock_path.read_text(encoding="utf-8"),
            suite,
            known_rules,
            known_lean_modules,
        )
        if existing_lock is None:
            for err in val_errors:
                print(f"error: existing lock unreadable: {err}", file=sys.stderr)
            return 1

    with tempfile.TemporaryDirectory(prefix="qcore-verdict-lock-") as tmp_dir:
        emit_path = Path(tmp_dir) / f"{suite}.observed.json"
        env = dict(os.environ)
        env[EMIT_ENV_VAR] = str(emit_path)
        env.setdefault("QCORE_CLANG", clang_path)
        cmd = [
            "cargo",
            "test",
            *test_link_config.cargo_config_args(),
            "-p",
            "qcore-c-gateway",
            "--test",
            suite,
        ]
        result = subprocess.run(cmd, cwd=str(REPO_ROOT), env=env)
        if result.returncode != 0:
            print(
                f"error: cargo test for suite `{suite}` failed (exit {result.returncode}); "
                "verdict lock NOT written",
                file=sys.stderr,
            )
            return result.returncode

        if not emit_path.is_file():
            print(
                f"error: suite `{suite}` did not emit observed verdicts to {EMIT_ENV_VAR}; "
                "verdict lock NOT written",
                file=sys.stderr,
            )
            return 1

        try:
            emitted = json.loads(emit_path.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            print(
                f"error: emitted verdict JSON for `{suite}` is invalid ({exc}); "
                "verdict lock NOT written",
                file=sys.stderr,
            )
            return 1

        if emitted.get("schema_version") != SCHEMA_VERSION or emitted.get("suite") != suite:
            print(
                f"error: emitted verdict header mismatch for `{suite}`; verdict lock NOT written",
                file=sys.stderr,
            )
            return 1

        observed_cases = emitted.get("cases")
        if not isinstance(observed_cases, dict) or not observed_cases:
            print(
                f"error: suite `{suite}` emitted 0 cases; verdict lock NOT written",
                file=sys.stderr,
            )
            return 1

    new_lock, errors = merge_observed_into_lock(
        suite,
        observed_cases,
        existing_lock,
        rule,
        retire_reason,
        known_rules,
        known_lean_modules,
    )
    if errors:
        for err in errors:
            print(f"error: {err}", file=sys.stderr)
        print("verdict lock NOT written", file=sys.stderr)
        return 1

    rendered = canonical_json(new_lock)
    _, val_errors = validate_lock_text(rendered, suite, known_rules, known_lean_modules)
    if val_errors:
        for err in val_errors:
            print(f"error: {err}", file=sys.stderr)
        print("verdict lock NOT written", file=sys.stderr)
        return 1

    LOCKS_DIR.mkdir(parents=True, exist_ok=True)
    lock_path.write_text(rendered, encoding="utf-8")
    print(
        f"gateway_verdicts sync: wrote {lock_path.relative_to(REPO_ROOT)} "
        f"({len(new_lock['cases'])} case(s))"
    )
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Check or synchronize gateway verdict lock files."
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_check = sub.add_parser("check", help="Validate verdict locks and rule-citation gates.")
    p_check.add_argument(
        "--base",
        default=os.environ.get("QUIRIN_CARD_GATE_BASE") or None,
        help="Git base revision for transition/rewrite/retire/flip diff checks "
        "(defaults to QUIRIN_CARD_GATE_BASE if set).",
    )

    p_sync = sub.add_parser("sync", help="Run a suite and update its verdict lock fail-closed.")
    p_sync.add_argument("--suite", required=True, help="Gateway integration test stem.")
    p_sync.add_argument(
        "--rule",
        default=None,
        help="Rule ID (`docs/agents/rules/<id>.md`) or Lean module (`QCore.<Mod>`) "
        "justifying Unknown/Pending -> Safe transitions or non-Safe input rewrites.",
    )
    p_sync.add_argument(
        "--retire-reason",
        default=None,
        help="Reason recorded in `retired_cases` when deleting a previously locked case.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command == "check":
        return cmd_check(args.base)
    if args.command == "sync":
        return cmd_sync(args.suite, args.rule, args.retire_reason)
    parser.error(f"unknown command: {args.command}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
