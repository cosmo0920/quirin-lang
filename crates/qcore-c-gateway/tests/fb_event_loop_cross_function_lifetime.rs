// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card `FB-EVENT-LOOP-CROSS-FUNCTION-LIFETIME`:
//! S3 residuals — conditional record correlation, rich cross-unit replay, and
//! threaded teardown.
//!
//! This LLP64-safe integration suite exercises:
//! 1. **Event-loop registration & teardown positive controls**:
//!    - Same-holder path registration + exact matching removal certifies `Safe`
//!      and rechecks under `check_legacy_safety_certificate`.
//!    - Tracked event loop destroyed (`resource_released(loop, nonnull)`) before
//!      releasing the registered object certifies `Safe` and rechecks cleanly.
//! 2. **Cross-function registration & unproven loop-path equality fail-closed controls**:
//!    - Registering at a path holder without ending it before exit fails closed
//!      (`Unknown`, `retention-undecided`, never `Safe`).
//!    - Releasing a registered object while still held by the loop fails closed
//!      (`retention-released-while-held`, never `Safe`).
//!    - Removing through a distinct unproved path (`config->evl` instead of
//!      `coll->evl`) poisons the record (`retention-removal-poisoned`, never `Safe`).
//! 3. **Conditional host-to-record correlation fail-closed controls**:
//!    - A guarded `quant not #threaded in { quant registered #c: ev_coll.event |-> ev_coll.evl; }: [[local]]`
//!      protocol in `loop_lifetime_summary::run_evidence` never reaches
//!      `Standing::Validated` (remains `Standing::DeclaredAssumption` carrying
//!      `loop-protocol-instance-correlation:...`), and never supplies a closed footprint.
//!    - `loop_lifetime_source::condition_at` stays `Truth::Unknown` across
//!      intervening calls or distinct objects.
//! 4. **Rich cross-unit lifetime replay fail-closed controls**:
//!    - A clean `Safe` removal-only home exports via `export_cross_unit_homes`
//!      with an `InferredLifetimeSummary` and certifies a caller under
//!      `analyze_prepared_translation_unit_with_cross_unit` and
//!      `check_legacy_safety_certificate`.
//!    - A non-`Safe` registration-only home is withheld from export.
//!    - Tampering with the imported `removals` or `cross_unit_import_obligations`
//!      is refused fail-closed at analysis and certificate replay.
//! 5. **Threaded teardown fail-closed controls**:
//!    - In `loop_lifetime_summary`, releasing an incoming registration without a
//!      prior concrete holder destroy emits an undischarged `Requirement`, and
//!      destroying a lifted/unresolved holder emits `open` without ending the
//!      record; `fold` demotes every transitive caller to `refused`.
//!    - A C11 threaded-teardown pattern with an uncontracted worker join and
//!      member-path loop destroy before freeing collectors fails closed (never `Safe`).
//!    - Running positive and fail-closed analyses across `std::thread::scope`
//!      worker threads reproduces the exact verdicts with no silent obligation drop.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! `-> unit`, `ptr<mut, u8>`, `resource_released(p, nonnull)`, no plain `long`
//! at contract positions, no `typedef enum`, no `<stddef.h>`). Contracts are
//! synthetic test assumptions.

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::callback_member_closure::MemberFacts;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyProgramSummary, PreparedTranslationUnit, ResourceContracts, UnrestrictedLegacyResult,
    analyze_prepared_translation_unit_with_cross_unit, analyze_unrestricted_c11,
    check_legacy_safety_certificate, export_cross_unit_homes, prepare_translation_unit,
};
use qcore_c_gateway::loop_lifetime_source;
use qcore_c_gateway::loop_lifetime_summary::{
    self as lifetime, Ending, Event, Path, Registration, ReleaseEffect, Root, Standing, Summary,
};
use qcore_c_gateway::member_run_facts::RunMemberFacts;
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_core::local_condition::Truth;
use qcore_schemas::contract::CrossUnitObligation;
use qcore_schemas::loop_lifetime::ConditionBinding;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` scalars,
// no plain `long` at contract positions, no `typedef enum`, no `<stddef.h>`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct ev_loop { int fd; };
struct ev_obj { int state; };
struct ev_cfg { struct ev_loop *evl; };
struct ev_instance { int is_threaded; int other; struct ev_cfg *config; };
struct ev_coll {
    int id;
    struct ev_loop *evl;
    struct ev_instance *instance;
    struct ev_obj event;
    struct ev_obj timer;
};
void *ev_alloc(size_t n);
void ev_free(void *p);
struct ev_loop *ev_loop_create(void);
void ev_loop_destroy(struct ev_loop *loop);
int ev_add(struct ev_loop *loop, void *data);
int ev_del(struct ev_loop *loop, void *data);
void ev_opaque(struct ev_instance *ins);
int ev_worker_join(struct ev_instance *ins);
";

const BASE_CONTRACTS_QV: &str = "\
module contract;

extern fn ev_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn ev_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn ev_loop_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn ev_loop_destroy(loop: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(loop, nonnull);
    ensures normal resource_return_none();
};

extern fn ev_add(loop: ptr<mut, u8>, data: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(loop);
    ensures normal resource_borrowed(data);
    ensures normal resource_retained_by(data, loop);
    ensures normal resource_return_none();
};

extern fn ev_del(loop: ptr<mut, u8>, data: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(loop);
    ensures normal resource_borrowed(data);
    quant live #loop: #holds(data) |-> #absent;
    ensures normal resource_return_none();
};
";

const GUARDED_PROTOCOL_CONTRACTS_QV: &str = "\
module contract;

extern fn ev_add(loop: ptr<mut, u8>, data: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(loop);
    ensures normal resource_borrowed(data);
    ensures normal resource_retained_by(data, loop);
    ensures normal resource_return_none();
};

extern fn ev_del(loop: ptr<mut, u8>, data: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(loop);
    ensures normal resource_borrowed(data);
    quant live #loop: #holds(data) |-> #absent;
    ensures normal resource_return_none();
};

extern fn ev_loop_destroy(loop: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(loop, nonnull);
    ensures normal resource_return_none();
};

extern fn ev_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn ev_host_start(ins: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ins);
    ensures normal resource_return_none();
    quant #threaded = (#ins.is_threaded != 0);
    quant not #threaded in {
        quant registered #c: ev_coll.event |-> ev_coll.evl;
    }: [[local]];
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "fb_event_loop_cross_function_lifetime.qv".to_owned(),
        BASE_CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic LLP64 contracts load")
}

fn guarded_protocol_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "fb_event_loop_guarded_protocol.qv".to_owned(),
        GUARDED_PROTOCOL_CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic guarded protocol contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent FB-EVENT-LOOP-CROSS-FUNCTION-LIFETIME test: {reason}"
            );
            false
        }
    }
}

fn prepared_unit(source: &str) -> PreparedTranslationUnit {
    prepare_translation_unit(&C11TranslationUnit {
        source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    })
}

fn analyze_entry(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts();
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &env,
    )
    .expect("fixture compiles")
}

fn program_summary(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary: {other:?}"),
    }
}

fn diagnostic_descriptions(result: &UnrestrictedLegacyResult, entry: &str) -> Vec<String> {
    program_summary(result).functions[entry]
        .diagnostics
        .iter()
        .map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => description.clone(),
            other => format!("{other:?}"),
        })
        .collect()
}

fn formal_path(scope: &str, index: usize, field: &str) -> Path {
    Path {
        root: Root::Formal {
            scope: scope.to_owned(),
            index,
        },
        fields: vec![field.to_owned()],
    }
}

#[test]
fn positive_controls_exact_path_removal_and_destroy_before_free_are_safe() {
    if !clang_available() {
        return;
    }

    let same_holder = analyze_entry(
        "void cycle_same_holder(struct ev_coll *coll) {\n\
             ev_add(coll->evl, &coll->event);\n\
             ev_del(coll->evl, &coll->event);\n\
         }\n",
        "cycle_same_holder",
    );
    match &same_holder {
        UnrestrictedLegacyResult::Safe(cert) => {
            check_legacy_safety_certificate(cert)
                .expect("same-holder registration+removal certificate rechecks");
            assert_eq!(
                cert.summary.functions["cycle_same_holder"].status,
                AnalysisStatus::Safe
            );
        }
        other => panic!("expected Safe for same-holder cycle, got {other:?}"),
    }

    let loop_destroyed_first = analyze_entry(
        "void destroy_loop_then_free(void) {\n\
             struct ev_loop *loop = ev_loop_create();\n\
             if (!loop) return;\n\
             void *obj = ev_alloc(16);\n\
             if (!obj) { ev_loop_destroy(loop); return; }\n\
             ev_add(loop, obj);\n\
             ev_loop_destroy(loop);\n\
             ev_free(obj);\n\
         }\n",
        "destroy_loop_then_free",
    );
    match &loop_destroyed_first {
        UnrestrictedLegacyResult::Safe(cert) => {
            check_legacy_safety_certificate(cert)
                .expect("loop-destroy-before-free certificate rechecks");
            assert_eq!(
                cert.summary.functions["destroy_loop_then_free"].status,
                AnalysisStatus::Safe
            );
        }
        other => panic!("expected Safe for loop-destroy-before-free, got {other:?}"),
    }
}

#[test]
fn cross_function_registration_and_unproven_path_equality_fail_closed() {
    if !clang_available() {
        return;
    }

    // Cross-function registration leaving a record held at exit must refuse.
    let reg_only = analyze_entry(
        "void start_collector(struct ev_coll *coll) {\n\
             ev_add(coll->evl, &coll->event);\n\
         }\n",
        "start_collector",
    );
    assert!(
        !matches!(reg_only, UnrestrictedLegacyResult::Safe(_)),
        "unended cross-function registration must fail closed, got {reg_only:?}"
    );
    let reg_diags = diagnostic_descriptions(&reg_only, "start_collector");
    assert!(
        reg_diags.iter().any(|d| d.contains("retention-undecided")),
        "expected retention-undecided, got {reg_diags:?}"
    );

    // Unproven loop-path equality (`coll->evl` vs `config->evl`) poisons on removal.
    let wrong_path = analyze_entry(
        "void remove_via_config_evl(struct ev_coll *coll, struct ev_cfg *config) {\n\
             ev_add(coll->evl, &coll->event);\n\
             ev_del(config->evl, &coll->event);\n\
         }\n",
        "remove_via_config_evl",
    );
    assert!(
        !matches!(wrong_path, UnrestrictedLegacyResult::Safe(_)),
        "removal via distinct unproved path must fail closed, got {wrong_path:?}"
    );
    let wrong_diags = diagnostic_descriptions(&wrong_path, "remove_via_config_evl");
    assert!(
        wrong_diags
            .iter()
            .any(|d| d.contains("retention-removal-poisoned")),
        "expected retention-removal-poisoned, got {wrong_diags:?}"
    );

    // Releasing an object while still registered on a live loop must fail closed.
    let free_while_held = analyze_entry(
        "void free_before_loop_destroy(void) {\n\
             struct ev_loop *loop = ev_loop_create();\n\
             if (!loop) return;\n\
             void *obj = ev_alloc(16);\n\
             if (!obj) { ev_loop_destroy(loop); return; }\n\
             ev_add(loop, obj);\n\
             ev_free(obj);\n\
             ev_loop_destroy(loop);\n\
         }\n",
        "free_before_loop_destroy",
    );
    assert!(
        !matches!(free_while_held, UnrestrictedLegacyResult::Safe(_)),
        "freeing while held by loop must fail closed, got {free_while_held:?}"
    );
    let free_diags = diagnostic_descriptions(&free_while_held, "free_before_loop_destroy");
    assert!(
        free_diags
            .iter()
            .any(|d| d.contains("retention-released-while-held")),
        "expected retention-released-while-held, got {free_diags:?}"
    );
}

#[test]
fn conditional_host_to_record_correlation_stays_declared_assumption_and_never_validated() {
    if !clang_available() {
        return;
    }

    let source = format!(
        "{BASE_C_DECLS}\n\
         void ev_host_start(struct ev_instance *ins);\n\
         void register_coll(struct ev_coll *coll) {{ ev_add(coll->evl, &coll->event); }}\n\
         void call_with_flag(struct ev_instance *ins) {{ if (!ins->is_threaded) ev_host_start(ins); }}\n\
         void call_after_opaque(struct ev_instance *ins) {{ if (!ins->is_threaded) {{ ev_opaque(ins); ev_host_start(ins); }} }}\n\
         void call_other_instance(struct ev_instance *a, struct ev_instance *b) {{ if (!a->is_threaded) ev_host_start(b); }}\n"
    );
    let env = guarded_protocol_contracts();
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let facts = loop_lifetime_source::read_unit(&source, &unit, &env)
        .expect("source facts parse cleanly");

    // Local condition grounding: exact field holds, but intervening opaque call
    // or distinct instance stays Truth::Unknown.
    let binding = ConditionBinding {
        name: "threaded".to_owned(),
        parameter: 0,
        members: vec!["is_threaded".to_owned()],
    };
    let find_host_call = |fn_name: &str| {
        facts.functions[fn_name]
            .calls
            .iter()
            .find(|c| c.callee == "ev_host_start")
            .expect("host call present")
    };
    assert_eq!(
        loop_lifetime_source::condition_at(&binding, find_host_call("call_with_flag"), &[&facts]),
        Truth::No
    );
    assert_eq!(
        loop_lifetime_source::condition_at(
            &binding,
            find_host_call("call_after_opaque"),
            &[&facts]
        ),
        Truth::Unknown
    );
    assert_eq!(
        loop_lifetime_source::condition_at(
            &binding,
            find_host_call("call_other_instance"),
            &[&facts]
        ),
        Truth::Unknown
    );

    // Run-wide evidence: a conditional protocol NEVER reaches Standing::Validated
    // even with zero unread units and a matching registration; it remains a
    // DeclaredAssumption demanding record.instance == hosting actual correlation.
    let mut member_facts = MemberFacts::default();
    member_facts.lifetime_source = Some(facts);
    let mut run = RunMemberFacts::default();
    run.units.push(member_facts);
    let evidence = lifetime::run_evidence(&run, &env);
    let guarded = evidence
        .protocols
        .iter()
        .find(|p| p.host == "ev_host_start" && p.guard.is_some())
        .expect("guarded protocol evidence emitted");
    match &guarded.standing {
        Standing::DeclaredAssumption { premise, reasons } => {
            assert!(
                premise.contains("loop-protocol-instance-correlation:ev_host_start:threaded"),
                "unexpected premise: {premise}"
            );
            assert!(
                reasons
                    .iter()
                    .any(|r| r.contains("record.instance == hosting actual")),
                "expected instance correlation reason, got {reasons:?}"
            );
        }
        other => panic!(
            "conditional protocol must stay DeclaredAssumption (never Validated), got {other:?}"
        ),
    }

    // The unended registration root `register_coll` must be refused in the fold.
    assert!(
        evidence
            .refused
            .iter()
            .any(|key| key.ends_with(":register_coll")),
        "unended registration root must be demoted to refused: {:?}",
        evidence.refused
    );
}

#[test]
fn cross_unit_lifetime_export_replay_and_tamper_controls() {
    if !clang_available() {
        return;
    }

    let base = contracts();
    let digest = "b".repeat(64);

    // Home A: clean removal-only helper (`Safe`), eligible for cross-unit export.
    let removal_home_src = format!(
        "{BASE_C_DECLS}\n\
         void remote_stop(struct ev_loop *loop, void *data) {{ ev_del(loop, data); }}\n"
    );
    let removal_home = prepared_unit(&removal_home_src);
    let exports = export_cross_unit_homes(
        &removal_home,
        &base,
        &BTreeSet::from(["remote_stop".to_owned()]),
        &digest,
    )
    .expect("removal home export runs");
    assert_eq!(exports.len(), 1, "clean Safe removal home must export");
    assert_eq!(exports[0].home.function, "remote_stop");
    let effect = exports[0]
        .lifetime
        .clone()
        .expect("removal home carries ordered lifetime summary");
    assert!(effect.effects.is_empty());
    assert_eq!(effect.removals.len(), 1);

    // Home B: unended registration-only helper (not `Safe`), MUST be withheld.
    let reg_home_src = format!(
        "{BASE_C_DECLS}\n\
         void remote_start(struct ev_coll *coll) {{ ev_add(coll->evl, &coll->event); }}\n"
    );
    let reg_home = prepared_unit(&reg_home_src);
    let withheld = export_cross_unit_homes(
        &reg_home,
        &base,
        &BTreeSet::from(["remote_start".to_owned()]),
        &digest,
    )
    .expect("registration home export runs");
    assert!(
        withheld.is_empty(),
        "non-Safe registration home must be withheld from cross-unit export: {withheld:?}"
    );

    // Caller unit registering and invoking `remote_stop` cleanly certifies `Safe`
    // and rechecks under `check_legacy_safety_certificate`.
    let caller_src = format!(
        "{BASE_C_DECLS}\n\
         void remote_stop(struct ev_loop *loop, void *data);\n\
         void caller_cycle(struct ev_coll *coll) {{\n\
             ev_add(coll->evl, &coll->event);\n\
             remote_stop(coll->evl, &coll->event);\n\
         }}\n"
    );
    let caller = prepared_unit(&caller_src);
    let mut env = base.clone();
    env.set_lifetime_imports(BTreeMap::from([("remote_stop".to_owned(), effect.clone())]));
    env.set_cross_unit_import_identities(BTreeMap::from([(
        "remote_stop".to_owned(),
        exports[0].home.import_identity(),
    )]));
    env.set_link_resolution_sha256(Some(digest.clone()));

    let clean_outcome = analyze_prepared_translation_unit_with_cross_unit(
        &caller,
        "caller_cycle",
        &env,
        std::slice::from_ref(&exports[0].home),
    )
    .expect("cross-unit caller analysis runs");
    let UnrestrictedLegacyResult::Safe(cert) = clean_outcome else {
        panic!("expected Safe for clean cross-unit caller, got {clean_outcome:?}");
    };
    check_legacy_safety_certificate(&cert)
        .expect("replayed cross-unit removal caller certificate rechecks");

    // Tampering with imported removals must be refused by certificate replay.
    let mut bad_removals = effect.clone();
    bad_removals.removals.clear();
    let mut tampered_cert = cert.clone();
    tampered_cert.contracts.set_lifetime_imports(BTreeMap::from([(
        "remote_stop".to_owned(),
        bad_removals,
    )]));
    assert!(
        check_legacy_safety_certificate(&tampered_cert).is_err(),
        "tampered lifetime removals must fail certificate verification"
    );

    // Tampering with exported obligations must be refused fail-closed at analysis.
    let mut tampered_env = env.clone();
    tampered_env.set_cross_unit_import_obligations(BTreeMap::from([(
        "remote_stop".to_owned(),
        BTreeSet::from([CrossUnitObligation {
            rule: "37".to_owned(),
            name: "forged_lifetime_premise".to_owned(),
        }]),
    )]));
    let tampered_err = analyze_prepared_translation_unit_with_cross_unit(
        &caller,
        "caller_cycle",
        &tampered_env,
        std::slice::from_ref(&exports[0].home),
    )
    .expect_err("tampered cross-unit obligation slot must be refused");
    assert!(
        tampered_err.to_string().contains("obligations differ"),
        "unexpected error for tampered slot: {tampered_err}"
    );
}

#[test]
fn threaded_teardown_summary_and_c11_controls_fail_closed() {
    // 1. Abstract S3 summary model: releasing an incoming registration without a
    // prior concrete holder destroy emits a Requirement; a lifted/unresolved
    // holder destroy emits `open` and never ends the record; `fold` demotes all
    // transitive callers.
    let obj = formal_path("unit:teardown", 0, "event");
    let holder = formal_path("unit:teardown", 0, "evl");
    let other_holder = formal_path("unit:teardown", 1, "evl");
    let reg = Registration {
        object: obj.clone(),
        holder: holder.clone(),
        poisoned: false,
    };

    // Unmatched removal through `config->evl` poisons; subsequent exact removal
    // cannot discharge; only concrete holder destroy before release discharges.
    let poisoned_release = lifetime::path(&[
        Event::Register(reg.clone()),
        Event::Remove(Some(obj.clone()), Some(other_holder)),
        Event::Remove(Some(obj.clone()), Some(holder.clone())),
        Event::Release(obj.clone()),
    ]);
    assert!(
        poisoned_release
            .requirements
            .iter()
            .any(|r| r.reason == "retention-removal-poisoned"),
        "poisoned record released without destroy must emit retention-removal-poisoned: {poisoned_release:?}"
    );

    // Concrete holder destroy before release discharges even a poisoned record.
    let joined_destroy_then_release = lifetime::path(&[
        Event::Register(Registration {
            poisoned: true,
            ..reg.clone()
        }),
        Event::Destroy(holder.clone()),
        Event::Release(obj.clone()),
    ]);
    assert!(
        joined_destroy_then_release.requirements.is_empty()
            && joined_destroy_then_release.open.is_empty(),
        "concrete holder destroy before release should discharge: {joined_destroy_then_release:?}"
    );

    // Lifted/unresolved holder destroy (e.g. unproved worker loop identity) cannot
    // discharge a release and records open evidence.
    let lifted_holder = Path {
        root: Root::Lifted("worker-footprint".to_owned()),
        fields: vec!["evl".to_owned()],
    };
    let lifted_reg = Registration {
        object: Path {
            root: Root::Lifted("worker-footprint".to_owned()),
            fields: vec!["event".to_owned()],
        },
        holder: lifted_holder.clone(),
        poisoned: false,
    };
    let forged_callee = Summary {
        may_release: BTreeSet::from([ReleaseEffect {
            object: lifted_reg.object.clone(),
            destroyed_before: BTreeSet::from([lifted_holder.clone()]),
        }]),
        must_end: BTreeSet::from([Ending::Destroy(lifted_holder)]),
        ..Default::default()
    };
    let unjoined_lifted = lifetime::path(&[
        Event::Register(lifted_reg),
        Event::Call(forged_callee),
    ]);
    assert!(
        !unjoined_lifted.requirements.is_empty(),
        "lifted destroy prefix must never discharge incoming registration: {unjoined_lifted:?}"
    );

    // Demote-only fold propagates threaded teardown refusal to every caller.
    let summaries = BTreeMap::from([(
        "worker_teardown".to_owned(),
        Summary {
            open: BTreeSet::from(["unjoined worker thread teardown".to_owned()]),
            ..Default::default()
        },
    )]);
    let callers = BTreeMap::from([
        (
            "worker_teardown".to_owned(),
            BTreeSet::from(["input_exit_all".to_owned()]),
        ),
        (
            "input_exit_all".to_owned(),
            BTreeSet::from(["engine_shutdown".to_owned()]),
        ),
    ]);
    let refused = lifetime::fold(&BTreeSet::new(), &summaries, &callers);
    assert_eq!(
        refused,
        BTreeSet::from([
            "worker_teardown".to_owned(),
            "input_exit_all".to_owned(),
            "engine_shutdown".to_owned(),
        ])
    );

    // 2. C11 threaded teardown control: uncontracted worker join + member-path
    // loop destroy before releasing collector must fail closed (never Safe).
    if !clang_available() {
        return;
    }
    let threaded_teardown = analyze_entry(
        "void threaded_teardown(struct ev_coll *coll, struct ev_instance *ins) {\n\
             ev_add(coll->evl, &coll->event);\n\
             ev_worker_join(ins);\n\
             ev_loop_destroy(coll->evl);\n\
             ev_free(coll);\n\
         }\n",
        "threaded_teardown",
    );
    assert!(
        !matches!(threaded_teardown, UnrestrictedLegacyResult::Safe(_)),
        "threaded teardown without proven join/destroy contract must fail closed, got {threaded_teardown:?}"
    );
}

#[test]
fn spawned_thread_analyses_preserve_positive_and_fail_closed_verdicts() {
    if !clang_available() {
        return;
    }

    let (safe_verdict, unended_verdict, poisoned_verdict) = std::thread::scope(|scope| {
        let h_safe = scope.spawn(|| {
            analyze_entry(
                "void thread_safe_cycle(struct ev_coll *coll) {\n\
                     ev_add(coll->evl, &coll->event);\n\
                     ev_del(coll->evl, &coll->event);\n\
                 }\n",
                "thread_safe_cycle",
            )
        });
        let h_unended = scope.spawn(|| {
            analyze_entry(
                "void thread_unended(struct ev_coll *coll) {\n\
                     ev_add(coll->evl, &coll->event);\n\
                 }\n",
                "thread_unended",
            )
        });
        let h_poisoned = scope.spawn(|| {
            analyze_entry(
                "void thread_poisoned(struct ev_coll *coll, struct ev_cfg *config) {\n\
                     ev_add(coll->evl, &coll->event);\n\
                     ev_del(config->evl, &coll->event);\n\
                 }\n",
                "thread_poisoned",
            )
        });
        (
            h_safe.join().expect("safe thread joins"),
            h_unended.join().expect("unended thread joins"),
            h_poisoned.join().expect("poisoned thread joins"),
        )
    });

    assert!(
        matches!(safe_verdict, UnrestrictedLegacyResult::Safe(_)),
        "spawned thread positive control must remain Safe: {safe_verdict:?}"
    );
    assert!(
        !matches!(unended_verdict, UnrestrictedLegacyResult::Safe(_)),
        "spawned thread unended registration must remain fail-closed: {unended_verdict:?}"
    );
    assert!(
        !matches!(poisoned_verdict, UnrestrictedLegacyResult::Safe(_)),
        "spawned thread poisoned removal must remain fail-closed: {poisoned_verdict:?}"
    );
}
