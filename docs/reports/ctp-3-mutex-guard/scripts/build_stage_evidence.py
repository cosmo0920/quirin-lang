#!/usr/bin/env python3
"""Write `docs/reports/ctp-3-mutex-guard/ct_stage_evidence.json` (card `CTP-3`).

Every non-`proof` stage row is carried from `docs/reevaluation/ct_manifest.json`
unchanged; each case declares `supersedes` pointing to the frozen earlier lane
record that previously held its stage rows (constraint 21: those records keep
their bytes). Only `proof` moves to `executed`, bound to the named workspace
tests in `compiler/tests/ct_mutex_guard_proof_leg.rs`. Run from repo root:

    python3 docs/reports/ctp-3-mutex-guard/scripts/build_stage_evidence.py
"""

import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[4]
OUT = ROOT / "docs/reports/ctp-3-mutex-guard/ct_stage_evidence.json"

SUPERSEDES = {
    "CT26": "docs/reports/remaining-t03-ct-integration/ct_stage_evidence.json",
    "CT27": "docs/reports/remaining-t03-ct-integration/ct_stage_evidence.json",
    "CT28": "docs/reports/wave5-ct-integration/ct_stage_evidence.json",
    "CT29": "docs/reports/remaining-t03-ct-integration/ct_stage_evidence.json",
    "CT30": "docs/reports/remaining-t03-ct-integration/ct_stage_evidence.json",
    "CT31": "docs/reports/wave5-ct-integration/ct_stage_evidence.json",
    "CT32": "docs/reports/wave5-ct-integration/ct_stage_evidence.json",
    "CT33": "docs/reports/wave11-ct33/ct_stage_evidence.json",
    "CT34": "docs/reports/remaining-ct34-sanitized/ct_stage_evidence.json",
    "CT46": "docs/reports/mutex-share-cross-emission/ct_stage_evidence.json",
    "CT48": "docs/reports/wave5-ct-integration/ct_stage_evidence.json",
}

THEOREMS = {
    "CT26": "ct26_run_admitted, ct26_conserves_authority, ct26_finishes_quiescent, ct26_unguarded_read_refused",
    "CT27": "ct27_second_mutex_refused (footprint_has_at_most_one_protector), ct27_run_refused, ct27_disjoint_control_admitted",
    "CT28": "ct28_child_access_refused (guard_is_not_transferable), ct28_child_unlock_refused (only_holder_can_unlock), ct28_run_refused, ct28_own_acquisition_control_admitted",
    "CT29": "ct29_error_exit_refused (error_exit_requires_closed_invariant), ct29_run_refused, ct29_restored_control_admitted",
    "CT30": "ct30_unlock_with_live_borrow_refused (guard_borrows_die_at_unlock), ct30_run_refused, ct30_released_control_admitted",
    "CT31": "ct31_destroy_with_waiter_refused (waited_mutex_rejects_destruction), ct31_run_refused, ct31_performed_control_admitted",
    "CT32": "ct32_join_while_guard_held_refused (join_while_holding_a_guard_is_refused), ct32_run_refused, ct32_joined_outside_control_admitted",
    "CT33": "ct33_descending_lock_refused (a_non_increasing_acquisition_is_refused), ct33_run_refused, ct33_ascending_control_admits_no_cycle (a_rank_respecting_run_admits_no_cycle)",
    "CT34": "ct34_grow_onto_protected_refused (grow_refuses_an_already_protected_interval), ct34_run_refused, ct34_grow_onto_unprotected_control_admitted, ct34_grow_over_own_footprint_refused",
    "CT46": "ct46_run_admitted, ct46_conserves_authority, ct46_child_write_holds_protocol & ct46_creator_read_holds_protocol (everyReachAlongAnAdmittedTraceHoldsTheProtocol), ct46_unguarded_child_reach_refused",
    "CT48": "ct48_stale_fact_refused (use_fact_requires_a_live_guard), ct48_run_refused, ct48_reasserted_control_admitted",
}


def main():
    manifest = json.loads((ROOT / "docs/reevaluation/ct_manifest.json").read_text())
    stages = manifest["stage_vocabulary"]["stages"]
    by_id = {c["id"]: c for c in manifest["cases"]}

    matrix = {}
    for cid, supersedes in SUPERSEDES.items():
        case = by_id[cid]
        verified = {}
        for stage in stages:
            row = dict(case["stages"][stage])
            if stage == "proof":
                row["note"] = (
                    f"Route (b) checked mutex event-list binding to QCore.CtMutexGuardProofs "
                    f"(AuditCtMutexGuardProofs.lean): {THEOREMS[cid]}. "
                    f"Host-unconditional; digest cross-checked by compiler/tests/proof_leg_digests.rs."
                )
            verified[stage] = row
        matrix[cid] = {
            "supersedes": supersedes,
            "harness_verdict_mode": case["harness_verdict_mode"],
            "manifest_evidence_target": case.get("evidence_target", "linux"),
            "verified_stages": verified,
        }

    record = {
        "schema_version": 1,
        "card": "CTP-3",
        "generated": "2026-12-11",
        "report": "docs/reports/ctp-3-mutex-guard/README.md",
        "purpose": (
            "Flips the proof stage of all eleven mutex_guard CT cases (CT26-CT34, CT46, CT48) "
            "from unassessed to executed via route (b) checked mutex event-list binding to "
            "QCore.CtMutexGuardProofs (over QCore.Concurrency.MutexInvariant and "
            "QCore.MutexShareCross), superseding earlier lane records by declaration without "
            "editing them (constraint 21). Every other stage row is carried unchanged."
        ),
        "derivation_rule": (
            "Each case's named workspace test in compiler/tests/ct_mutex_guard_proof_leg.rs "
            "include_str!s fixtures/ct/<ID>/case.qr, parses, elaborates, and lowers it via "
            "qcore_frontend::source_mutex::lower_source_mutex, checks it with "
            "check_mutex_invariant_program, transcribes the lowered MutexInvariantProgram "
            "total-or-reject into the Lean MutexProgram vocabulary, recomputes the wrapping-u64 "
            "digest pin (cross-checked by compiler/tests/proof_leg_digests.rs against "
            "QCore.CtMutexGuardProofs.ct<N>_events_digest), replays the transcribed runProgram "
            "model, and runs opposite-outcome controls."
        ),
        "mapped_case_stage_matrix": matrix,
    }

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(record, indent=1) + "\n")
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
