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

//! Card **K5-LOOP-CARRIED-LOADED-DEREFERENCE**: end-to-end integration tests
//! reproducing the `pack_header` (`cmt_encode_msgpack.c`) correlated-guard
//! loaded local dereferenced before and inside a `for` loop, plus fail-closed
//! negative controls.
//!
//! Windows LLP64 notice: fixtures use `__SIZE_TYPE__` for `size_t` and
//! `int`/`unsigned int`/`double` for scalars, with no hosted headers and no
//! hardcoded line numbers.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// Windows LLP64-safe declarations: __SIZE_TYPE__ for size_t, int/unsigned int for scalars.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
void use_val(double v); \
struct cmt_summary { unsigned int quantiles_count; double *quantiles; }; \
struct cmt_map { int type; void *parent; };";

const EXTRA: &str = "module contract;
extern fn use_val(v: f64) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "descriptor_generic.qcore".to_owned(),
            include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
        ),
        ("extra.qcore".to_owned(), EXTRA.to_owned()),
    ]))
    .expect("fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent loop-carried deref test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection: {other:?}"),
    }
}

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::UseAfterClose { .. } => "uaf".to_owned(),
        LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn outcome(body: &str) -> (&'static str, Vec<String>, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "pack_header",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result)
        .functions
        .get("pack_header")
        .expect("pack_header analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|d| key(&d.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    let mut premises = function
        .null_premises
        .iter()
        .map(|p| p.variable.clone())
        .collect::<Vec<_>>();
    premises.sort();
    premises.dedup();
    let recorded = keys
        .iter()
        .cloned()
        .chain(premises.iter().map(|name| format!("null_premise:{name}")))
        .collect::<Vec<_>>();
    verdict_lock::record_running_case(&source, status, recorded);
    (status, keys, premises)
}

#[test]
fn pack_header_correlated_guard_loop_is_admitted() {
    if !clang_available() {
        return;
    }
    let cases = [
        (
            "pack_header canonical shape",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                unsigned int n = 0;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (map->type == 2) {
                    n = summary->quantiles_count;
                    for (i = 0; i < summary->quantiles_count; i++) {
                        use_val(summary->quantiles[i]);
                    }
                }
                return (int) n;
            }",
        ),
        (
            "pack_header else-if chain with distinct constants",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                unsigned int n = 0;
                if (map->type == 1) {
                    n = 1;
                } else if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (map->type == 2) {
                    n = summary->quantiles_count;
                    for (i = 0; i < summary->quantiles_count; i++) {
                        use_val(summary->quantiles[i]);
                    }
                }
                return (int) n;
            }",
        ),
        (
            "pack_header negated early-return guard",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                unsigned int n = 0;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (map->type != 2) {
                    return 0;
                }
                n = summary->quantiles_count;
                for (i = 0; i < summary->quantiles_count; i++) {
                    use_val(summary->quantiles[i]);
                }
                return (int) n;
            }",
        ),
        (
            "pack_header plain scalar guard",
            "int pack_header(struct cmt_map *map, int kind) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                unsigned int n = 0;
                if (kind == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (kind == 2) {
                    n = summary->quantiles_count;
                    for (i = 0; i < summary->quantiles_count; i++) {
                        use_val(summary->quantiles[i]);
                    }
                }
                return (int) n;
            }",
        ),
    ];

    for (label, body) in cases {
        let (status, keys, premises) = outcome(body);
        assert_eq!(
            (status, keys),
            ("Safe", Vec::<String>::new()),
            "{label}: expected Safe with no diagnostics"
        );
        assert!(
            premises.iter().any(|v| v == "summary"),
            "{label}: expected null-deref premise on summary, got {premises:?}"
        );
    }
}

#[test]
fn pack_header_negative_controls_fail_closed() {
    if !clang_available() {
        return;
    }
    let refused_cases = [
        (
            "missing guard before loop",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                for (i = 0; i < summary->quantiles_count; i++) {
                    use_val(summary->quantiles[i]);
                }
                return 0;
            }",
        ),
        (
            "wrong guard constant",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (map->type == 3) {
                    for (i = 0; i < summary->quantiles_count; i++) {
                        use_val(summary->quantiles[i]);
                    }
                }
                return 0;
            }",
        ),
        (
            "guard field written between first and second if",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                map->type = 0;
                if (map->type == 2) {
                    for (i = 0; i < summary->quantiles_count; i++) {
                        use_val(summary->quantiles[i]);
                    }
                }
                return 0;
            }",
        ),
        (
            "loop body clears summary to null",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (map->type == 2) {
                    for (i = 0; i < summary->quantiles_count; i++) {
                        use_val(summary->quantiles[i]);
                        summary = 0;
                    }
                }
                return 0;
            }",
        ),
        (
            "loop body rebinds summary",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (map->type == 2) {
                    for (i = 0; i < summary->quantiles_count; i++) {
                        use_val(summary->quantiles[i]);
                        summary = (struct cmt_summary *) map->parent;
                    }
                }
                return 0;
            }",
        ),
        (
            "loop body writes guard field map->type",
            "int pack_header(struct cmt_map *map) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (map->type == 2) {
                    for (i = 0; i < summary->quantiles_count; i++) {
                        map->type = 0;
                        use_val(summary->quantiles[i]);
                    }
                }
                return 0;
            }",
        ),
        (
            "loop body rebinds guard base map",
            "int pack_header(struct cmt_map *map, struct cmt_map *other) {
                struct cmt_summary *summary = 0;
                unsigned int i;
                if (map->type == 2) {
                    summary = (struct cmt_summary *) map->parent;
                }
                if (map->type == 2) {
                    for (i = 0; i < summary->quantiles_count; i++) {
                        map = other;
                        use_val(summary->quantiles[i]);
                    }
                }
                return 0;
            }",
        ),
    ];

    for (label, body) in refused_cases {
        let (status, keys, _) = outcome(body);
        assert_eq!(status, "Unknown", "{label}: expected Unknown, got {status}");
        assert!(
            keys.iter().any(|k| k == "unknown_alias:summary"),
            "{label}: expected unknown_alias:summary, got {keys:?}"
        );
    }

    // Tracked/released allocation must still refuse or accuse (never Safe).
    let released_body = "int pack_header(struct cmt_map *map) {
        struct cmt_summary *summary = 0;
        unsigned int i;
        if (map->type == 2) {
            summary = k_alloc(sizeof *summary);
            if (!summary) {
                return 0;
            }
            k_free(summary);
        }
        if (map->type == 2) {
            for (i = 0; i < summary->quantiles_count; i++) {
                use_val(summary->quantiles[i]);
            }
        }
        return 0;
    }";
    let (status, keys, _) = outcome(released_body);
    assert_ne!(
        status, "Safe",
        "released tracked allocation must never be Safe, got {status} {keys:?}"
    );
}

/// A member tested twice may change between the tests under a spelling that
/// does not name it. Each write below makes the second test independent of the
/// first, so the dereference is refused.
#[test]
fn a_member_written_under_any_spelling_is_no_guard() {
    if !clang_available() {
        return;
    }
    let body = |declarations: &str, between: &str| {
        format!(
            "{declarations} int pack_header(struct cmt_map *map, struct cmt_map *other) {{
                struct cmt_summary *summary = 0;
                int n = 0;
                if (map->type == 2) {{
                    summary = (struct cmt_summary *) map->parent;
                }}
                {between}
                if (map->type == 2) {{
                    n = summary->quantiles_count;
                }}
                return n;
            }}"
        )
    };
    let writer = "static void set(struct cmt_map *m) { m->type = 2; }";
    for (declarations, between, status) in [
        ("", "", "Safe"),
        ("", "n = 3; n++;", "Safe"),
        ("", "use_val(1.0);", "Safe"),
        ("", "map->type = 2;", "Unknown"),
        ("", "other->type = 2;", "Unknown"),
        ("", "(map)->type = 2;", "Unknown"),
        ("", "(map->type) = 2;", "Unknown"),
        ("", "map[0].type = 2;", "Unknown"),
        ("", "(*map).type = 2;", "Unknown"),
        ("", "other->type++;", "Unknown"),
        ("", "other->type |= 2;", "Unknown"),
        ("", "*(int *) other = 2;", "Unknown"),
        ("", "*other = *map;", "Unknown"),
        (
            "",
            "{ struct cmt_map *again = map; again->type = 2; }",
            "Unknown",
        ),
        (writer, "set(other);", "Unknown"),
        (writer, "set(map);", "Unknown"),
        (
            "struct cmt_map *shared; static void reset(void) { shared->type = 2; }",
            "reset();",
            "Unknown",
        ),
    ] {
        let source = body(declarations, between);
        assert_eq!(outcome(&source).0, status, "{between}\n{source}");
    }
}

/// The same facts prune an edge, so a stale one would hide a double release
/// or a leak. A plain variable's guard keeps doing so.
#[test]
fn a_stale_guard_hides_no_release() {
    if !clang_available() {
        return;
    }
    let twice = |guard: &str, between: &str| {
        format!(
            "int pack_header(struct cmt_map *map, struct cmt_map *other, int kind) {{
                void *p = k_alloc(4);
                if (!p) return 0;
                if ({guard} == 2) {{
                    k_free(p);
                    {between}
                    if ({guard} != 2) {{
                        k_free(p);
                    }}
                    return 0;
                }}
                k_free(p);
                return 0;
            }}"
        )
    };
    for (guard, between, safe) in [
        ("kind", "", true),
        ("kind", "kind = 3;", false),
        ("kind", "kind++;", false),
        ("map->type", "other->type = 3;", false),
        ("map->type", "(map)->type = 3;", false),
        ("map->type", "map[0].type = 3;", false),
    ] {
        let source = twice(guard, between);
        assert_eq!(outcome(&source).0 == "Safe", safe, "{source}");
    }
    let leak = "int pack_header(struct cmt_map *map, struct cmt_map *other) {
        void *p = k_alloc(4);
        if (!p) return 0;
        if (map->type == 2) {
            other->type = 3;
            if (map->type == 2) {
                k_free(p);
            }
            return 0;
        }
        k_free(p);
        return 0;
    }";
    assert_ne!(outcome(leak).0, "Safe");
}

/// Every case above, replayed and pinned by
/// `locks/loop_carried_loaded_dereference.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "loop_carried_loaded_dereference",
        "pack_header",
        "loop_carried_loaded_dereference",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "descriptor_generic.qcore",
                include_str!("fixtures/contracts/descriptor_generic.qv"),
            ),
            ("extra.qcore", EXTRA),
        ]),
        &[
            (
                "pack_header_correlated_guard_loop_is_admitted",
                pack_header_correlated_guard_loop_is_admitted as fn(),
            ),
            (
                "pack_header_negative_controls_fail_closed",
                pack_header_negative_controls_fail_closed as fn(),
            ),
            (
                "a_member_written_under_any_spelling_is_no_guard",
                a_member_written_under_any_spelling_is_no_guard as fn(),
            ),
            (
                "a_stale_guard_hides_no_release",
                a_stale_guard_hides_no_release as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/loop_carried_loaded_dereference.verdicts.lock"
    ));
}
