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

//! Card FQ-25 (`OWNED-NULLABLE-NULL-CONSTANT-ACTUAL`, gateway rule 122): a
//! §C04.5.1 null pointer constant at a plain `resource_owned(p, nullable)`
//! heap position designates no object; every other position, mode and
//! spelling is read as before.
//!
//! The declarations are synthetic `n_*` fixtures: a `Safe` here is `Safe`
//! over them and promotes nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "module contract;

extern fn n_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn n_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn n_use(obj: ptr<mut, u8>, opt: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(obj, nonnull);
    ensures normal resource_owned(opt, nullable);
    ensures normal resource_return_none();
};

extern fn n_grow(p: ptr<mut, u8>, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(p, nullable);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_reallocated(p, nullable);
};

extern fn n_keep(opt: ptr<mut, u8>, src: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(opt, nullable);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, global);
    ensures normal resource_return_none();
};
";

const PRELUDE: &str = "\
void *n_new(void);
void n_free(void *p);
int n_use(void *obj, void *opt);
void *n_grow(void *p, __SIZE_TYPE__ size);
int n_keep(void *opt, const char *src);
";

const SOURCE: &str = "\
int zero_actual(void *obj) { return n_use(obj, 0); }
int void_cast_actual(void *obj) { return n_use(obj, ((void *) 0)); }
int bare_void_cast_actual(void *obj) { return n_use(obj, (void *)0); }
int suffixed_actual(void *obj) { return n_use(obj, (0L)); }
int live_actual(void *obj) { int r; void *o = n_new(); if (!o) return -1; r = n_use(obj, o); n_free(o); return r; }
int null_tested_slot(void) { int r = 0; void *o = n_new(); if (o != 0) { r = n_use(o, 0); } n_free(o); return r; }
int unguarded_slot(void) { int r; void *o = n_new(); r = n_use(o, 0); n_free(o); return r; }
int nonnull_zero(void) { return n_use(0, 0); }
int nonnull_void_cast(void) { return n_use((void *) 0, 0); }
int char_cast_actual(void *obj) { return n_use(obj, (char *) 0); }
int hex_actual(void *obj) { return n_use(obj, 0x0); }
int one_cast_actual(void *obj) { return n_use(obj, (void *) 1); }
int freed_actual(void *obj) { int r; void *o = n_new(); n_free(o); r = n_use(obj, o); return r; }
void *grow_from_null(void) { void *q = n_grow(0, 16); return q; }
int keep_live(void) { int r; void *o = n_new(); if (!o) return -1; r = n_keep(o, \"k\"); n_free(o); return r; }
int keep_null(void) { return n_keep(0, \"k\"); }
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent owned nullable null constant test: {reason}");
            false
        }
    }
}

fn text() -> String {
    format!("{PRELUDE}\n{SOURCE}\n")
}

/// `(status, every diagnostic as a lock key)` of every row of the unit.
fn rows() -> BTreeMap<String, (AnalysisStatus, Vec<String>)> {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "owned_null.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixture contracts load");
    let text = text();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "zero_actual",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            let keys = row
                .diagnostics
                .iter()
                .map(|diagnostic| match &diagnostic.kind {
                    LegacyDiagnosticKind::Unsupported { description } => {
                        format!("unsupported:{description}")
                    }
                    other => format!("{other:?}"),
                })
                .collect();
            (name.clone(), (row.status, keys))
        })
        .collect()
}

/// The positive controls: each spelling of §C04.5.1 at the nullable
/// position, beside a caller's or a null-tested object at the nonnull one,
/// and a live object at the nullable one (admitted before the card too).
#[test]
fn a_null_constant_at_a_nullable_owned_position_is_no_object() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "zero_actual",
        "void_cast_actual",
        "bare_void_cast_actual",
        "suffixed_actual",
        "live_actual",
        "null_tested_slot",
        // A live object at the retaining declaration's nullable position.
        "keep_live",
    ] {
        let (status, keys) = &rows[name];
        assert_eq!(*status, AnalysisStatus::Safe, "{name}: {keys:?}");
    }
}

/// The negative controls: a null constant at the nonnull position, a
/// possibly-null or released object, another spelling, and a null constant
/// at a reallocated result's input position are refused as before.
#[test]
fn every_other_position_and_spelling_is_read_as_before() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for (name, leaf) in [
        (
            "nonnull_zero",
            "unsupported:arguments do not match resource contract for `n_use`",
        ),
        (
            "nonnull_void_cast",
            "unsupported:arguments do not match resource contract for `n_use`",
        ),
        ("unguarded_slot", "UnknownAlias { variable: \"o\" }"),
        ("freed_actual", "UnknownAlias { variable: \"o\" }"),
        (
            "char_cast_actual",
            "unsupported:arguments do not match resource contract for `n_use`",
        ),
        (
            "hex_actual",
            "unsupported:arguments do not match resource contract for `n_use`",
        ),
        (
            "one_cast_actual",
            "unsupported:arguments do not match resource contract for `n_use`",
        ),
    ] {
        let (status, keys) = &rows[name];
        assert_ne!(*status, AnalysisStatus::Safe, "{name}: {keys:?}");
        assert!(
            keys.iter().any(|key| key == leaf),
            "{name}: {leaf}: {keys:?}"
        );
    }
    // A null constant at a reallocated result's input position, and at a
    // retaining declaration's custody contract (a minted callee), keep
    // their refusal.
    for name in ["grow_from_null", "keep_null"] {
        let (status, keys) = &rows[name];
        assert_ne!(*status, AnalysisStatus::Safe, "{name}: {keys:?}");
    }
}

/// The fixture rows' verdicts, pinned by
/// `locks/owned_nullable_null_constant.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("owned_null.qcore", CONTRACTS)]);
    let text = text();
    let mut session = verdict_lock::VerdictLockSession::new("owned_nullable_null_constant");
    for (name, (status, keys)) in rows() {
        let verdict = match status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            name.clone(),
            name,
            "owned_null",
            &contracts_sha,
            &text,
            verdict,
            keys,
        );
    }
    assert_eq!(session.len(), 16);
    session.verify_or_emit(include_str!(
        "locks/owned_nullable_null_constant.verdicts.lock"
    ));
}
