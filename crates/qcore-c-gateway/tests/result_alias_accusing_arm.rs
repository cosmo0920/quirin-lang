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

//! Card `W43-RESULT-ALIAS-ACCUSING-UNEXERCISED-IN-CORPUS`: realistic,
//! real-code-shaped integration suite exercising both settled-state
//! derived-pointer accusing arms (`InvalidRelease` and `UseAfterRelease`) in
//! `report_derived_pointer_violations` / `report_indirect_scalar_violations`,
//! together with attributed leaves, safe controls, and fail-closed negative
//! controls.
//!
//! Every fixture uses `__SIZE_TYPE__` (never plain `long`/`unsigned long` at
//! contract positions), avoids `typedef enum`, and avoids hosted `#include`
//! headers so the declarations read identically under LP64 and LLP64
//! (`docs/development/windows-types.md`). Each test places its subject
//! function in its own `source` string.
//!
//! Note: every `Unsafe` leaf below is a provisional violation candidate over
//! synthetic trusted test contracts, never an upstream defect claim.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnostic, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;

extern fn x_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};

extern fn x_alloc_opt(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn x_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn x_len(s: ptr<const, u8>) -> usize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
};

extern fn d_chr(s: ptr<const, u8>, c: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(c);
    ensures normal resource_return_interior(s, nullable);
};

extern fn d_copy(dst: ptr<mut, u8>, src: ptr<const, u8>, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(src);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_alias(dst, nonnull);
};
";

/// LLP64-safe declarations: `__SIZE_TYPE__` binds `usize` identically on LP64
/// Linux and LLP64 Windows MSVC.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);
char *x_alloc_opt(__SIZE_TYPE__ n);
void x_free(void *p);
__SIZE_TYPE__ x_len(const char *s);
char *d_chr(const char *s, int c);
void *d_copy(void *restrict dst, const void *restrict src, __SIZE_TYPE__ n);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "result_alias_accusing_arm.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the accusing-arm fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent accusing-arm test: {reason}");
            false
        }
    }
}

fn analyze(source: &str) -> UnrestrictedLegacyResult {
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn summary_of(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection summary available: {other:?}"),
    }
}

fn status_and_diagnostics(source: &str) -> (&'static str, Vec<LegacyDiagnostic>) {
    let result = analyze(source);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = summary_of(&result)
        .functions
        .get("w")
        .expect("missing function `w`");
    (status, function.diagnostics.clone())
}

fn assert_attributed_invalid_release(label: &str, source: &str) {
    let (status, diagnostics) = status_and_diagnostics(source);
    assert_eq!(status, "Unsafe", "{label}: diagnostics={diagnostics:?}");
    let matching: Vec<_> = diagnostics
        .iter()
        .filter_map(|d| match d.kind {
            LegacyDiagnosticKind::InvalidRelease { acquisition_line } => {
                Some((d.function.as_str(), d.line, acquisition_line))
            }
            _ => None,
        })
        .collect();
    assert!(
        !matching.is_empty(),
        "{label}: expected attributed InvalidRelease leaf, got {diagnostics:?}"
    );
    for (func, line, acq_line) in matching {
        assert_eq!(func, "w", "{label}: leaf must attribute function `w`");
        assert!(acq_line > 0, "{label}: acquisition_line must be positive");
        assert!(
            line > acq_line,
            "{label}: invalid_release line ({line}) must follow acquisition_line ({acq_line})"
        );
    }
}

fn assert_attributed_use_after_release(label: &str, source: &str) {
    let (status, diagnostics) = status_and_diagnostics(source);
    assert_eq!(status, "Unsafe", "{label}: diagnostics={diagnostics:?}");
    let matching: Vec<_> = diagnostics
        .iter()
        .filter_map(|d| match d.kind {
            LegacyDiagnosticKind::UseAfterRelease { acquisition_line } => {
                Some((d.function.as_str(), d.line, acquisition_line))
            }
            _ => None,
        })
        .collect();
    assert!(
        !matching.is_empty(),
        "{label}: expected attributed UseAfterRelease leaf, got {diagnostics:?}"
    );
    for (func, line, acq_line) in matching {
        assert_eq!(func, "w", "{label}: leaf must attribute function `w`");
        assert!(acq_line > 0, "{label}: acquisition_line must be positive");
        assert!(
            line > acq_line,
            "{label}: use_after_release line ({line}) must follow acquisition_line ({acq_line})"
        );
    }
}

// -- 1. InvalidRelease accusing arm -------------------------------------------

#[test]
fn invalid_release_direct_interior_pointer_handed_to_free() {
    if !clang_available() {
        return;
    }
    // Config-line split shape: find ':' in an owned buffer and mistakenly free
    // the separator pointer instead of only the base buffer.
    let source = format!(
        "{DECLARATIONS}
void w(void) {{
    char *buf;
    char *colon;
    buf = x_alloc(64);
    colon = d_chr(buf, 58);
    if (colon) {{
        x_free(colon);
    }}
    x_free(buf);
}}
"
    );
    assert_attributed_invalid_release("direct interior pointer handed to x_free", &source);
}

#[test]
fn invalid_release_across_branch_join_of_two_interior_scans() {
    if !clang_available() {
        return;
    }
    // Delimiter fallback: scan for ';' on one arm and ':' on the other, join,
    // then hand the joined interior pointer to x_free.
    let source = format!(
        "{DECLARATIONS}
void w(int prefer_semi) {{
    char *buf;
    char *sep;
    buf = x_alloc(64);
    if (prefer_semi) {{
        sep = d_chr(buf, 59);
    }} else {{
        sep = d_chr(buf, 58);
    }}
    x_free(sep);
    x_free(buf);
}}
"
    );
    assert_attributed_invalid_release("branch-joined interior scan handed to x_free", &source);
}

#[test]
fn invalid_release_across_branch_join_with_null_arm() {
    if !clang_available() {
        return;
    }
    // One branch produces an interior pointer and the other sets NULL; the
    // join preserves the interior derivation and x_free accuses it.
    let source = format!(
        "{DECLARATIONS}
void w(int do_scan) {{
    char *buf;
    char *sep;
    buf = x_alloc(64);
    if (do_scan) {{
        sep = d_chr(buf, 58);
    }} else {{
        sep = 0;
    }}
    x_free(sep);
    x_free(buf);
}}
"
    );
    assert_attributed_invalid_release(
        "branch-joined interior-or-null pointer handed to x_free",
        &source,
    );
}

#[test]
fn invalid_release_through_local_alias_of_interior_pointer() {
    if !clang_available() {
        return;
    }
    // Copy the interior pointer into a second local (`token = sep`) before
    // erroneously passing `token` to x_free.
    let source = format!(
        "{DECLARATIONS}
void w(void) {{
    char *buf;
    char *sep;
    char *token;
    buf = x_alloc(64);
    sep = d_chr(buf, 58);
    token = sep;
    x_free(token);
    x_free(buf);
}}
"
    );
    assert_attributed_invalid_release("aliased interior pointer handed to x_free", &source);
}

#[test]
fn invalid_release_through_rederived_exact_over_interior() {
    if !clang_available() {
        return;
    }
    // Re-deriving an exact alias (`d_copy`) over an interior pointer keeps
    // `Interior` extent, so freeing the re-derived pointer still accuses.
    let source = format!(
        "{DECLARATIONS}
void w(void) {{
    char *buf;
    char *sep;
    char *dst;
    buf = x_alloc(64);
    sep = d_chr(buf, 58);
    if (sep) {{
        dst = d_copy(sep, \"x\", 1);
        x_free(dst);
    }}
    x_free(buf);
}}
"
    );
    assert_attributed_invalid_release(
        "exact-over-interior re-derived pointer handed to x_free",
        &source,
    );
}

// -- 2. UseAfterRelease accusing arm ------------------------------------------

#[test]
fn use_after_release_passing_derived_pointer_after_base_free() {
    if !clang_available() {
        return;
    }
    // Parse a field with `d_chr`, free the backing buffer, then pass the
    // derived pointer to `x_len`.
    let source = format!(
        "{DECLARATIONS}
void w(void) {{
    char *buf;
    char *val;
    buf = x_alloc(64);
    val = d_chr(buf, 58);
    x_free(buf);
    x_len(val);
}}
"
    );
    assert_attributed_use_after_release(
        "passing derived pointer to x_len after base free",
        &source,
    );
}

#[test]
fn use_after_release_reading_derived_pointer_after_base_free() {
    if !clang_available() {
        return;
    }
    // Dereference `*val` after freeing the backing buffer `buf`.
    let source = format!(
        "{DECLARATIONS}
int w(void) {{
    char *buf;
    char *val;
    int ch = 0;
    buf = x_alloc(64);
    val = d_chr(buf, 58);
    if (!val) {{
        x_free(buf);
        return 0;
    }}
    x_free(buf);
    ch = *val;
    return ch;
}}
"
    );
    assert_attributed_use_after_release("reading *val after base free", &source);
}

#[test]
fn use_after_release_returning_derived_pointer_after_base_free() {
    if !clang_available() {
        return;
    }
    // Classic dangling-slice return: free the owning buffer and return the
    // derived interior pointer to the caller.
    let source = format!(
        "{DECLARATIONS}
char *w(void) {{
    char *buf;
    char *val;
    buf = x_alloc(64);
    val = d_chr(buf, 58);
    if (!val) {{
        x_free(buf);
        return 0;
    }}
    x_free(buf);
    return val;
}}
"
    );
    assert_attributed_use_after_release("returning derived pointer after base free", &source);
}

#[test]
fn use_after_release_branch_joined_base_free_then_use() {
    if !clang_available() {
        return;
    }
    // Base is freed on only one branch (`if (drop)`), then `val` is passed to
    // `x_len` after the join where the site carries `LIVE | RELEASED`.
    let source = format!(
        "{DECLARATIONS}
void w(int drop) {{
    char *buf;
    char *val;
    buf = x_alloc(64);
    val = d_chr(buf, 58);
    if (drop) {{
        x_free(buf);
    }}
    x_len(val);
    if (!drop) {{
        x_free(buf);
    }}
}}
"
    );
    assert_attributed_use_after_release("branch-joined base free before x_len(val)", &source);
}

#[test]
fn use_after_release_branch_joined_base_free_then_read() {
    if !clang_available() {
        return;
    }
    // Base is freed on only one branch, then `*val` is read after the join.
    let source = format!(
        "{DECLARATIONS}
int w(int drop) {{
    char *buf;
    char *val;
    int ch = 0;
    buf = x_alloc(64);
    val = d_chr(buf, 58);
    if (!val) {{
        x_free(buf);
        return 0;
    }}
    if (drop) {{
        x_free(buf);
    }}
    ch = *val;
    if (!drop) {{
        x_free(buf);
    }}
    return ch;
}}
"
    );
    assert_attributed_use_after_release("branch-joined base free before *val read", &source);
}

#[test]
fn use_after_release_takes_precedence_when_releasing_interior_after_base_free() {
    if !clang_available() {
        return;
    }
    // Freeing the base first, then freeing the derived interior pointer, must
    // report `UseAfterRelease` (precedence over `InvalidRelease`).
    let source = format!(
        "{DECLARATIONS}
void w(void) {{
    char *buf;
    char *val;
    buf = x_alloc(64);
    val = d_chr(buf, 58);
    x_free(buf);
    x_free(val);
}}
"
    );
    assert_attributed_use_after_release(
        "x_free(val) after x_free(buf) reports UseAfterRelease",
        &source,
    );
}

// -- 3. Safe controls ---------------------------------------------------------

#[test]
fn safe_control_use_derived_pointer_while_base_live_then_free_base() {
    if !clang_available() {
        return;
    }
    // Parse with `d_chr`, null-check, read `*val` and call `x_len(val)` while
    // `buf` is live, then release only `buf`.
    let source = format!(
        "{DECLARATIONS}
int w(void) {{
    char *buf;
    char *val;
    int ch = 0;
    buf = x_alloc(64);
    val = d_chr(buf, 58);
    if (val) {{
        x_len(val);
        ch = *val;
    }}
    x_free(buf);
    return ch;
}}
"
    );
    let (status, diagnostics) = status_and_diagnostics(&source);
    assert_eq!(
        (status, diagnostics.as_slice()),
        ("Safe", &[][..]),
        "safe control must certify with zero diagnostics"
    );
}

#[test]
fn safe_control_nullable_alloc_checked_before_derived_use_and_base_free() {
    if !clang_available() {
        return;
    }
    // Nullable allocation checked before deriving and reading; both paths
    // release cleanly.
    let source = format!(
        "{DECLARATIONS}
int w(void) {{
    char *buf;
    char *val;
    int ch = 0;
    buf = x_alloc_opt(64);
    if (!buf) {{
        return -1;
    }}
    val = d_chr(buf, 58);
    if (val) {{
        ch = *val;
    }}
    x_free(buf);
    return ch;
}}
"
    );
    let (status, diagnostics) = status_and_diagnostics(&source);
    assert_eq!(
        (status, diagnostics.as_slice()),
        ("Safe", &[][..]),
        "checked nullable base + checked derived read must certify Safe"
    );
}

// -- 4. Fail-closed negative controls -----------------------------------------

#[test]
fn fail_closed_unchecked_nullable_derived_dereference_is_not_safe() {
    if !clang_available() {
        return;
    }
    // `d_chr` is nullable; dereferencing `*val` without a null check must
    // fail closed (non-`Safe`).
    let source = format!(
        "{DECLARATIONS}
int w(void) {{
    char *buf;
    char *val;
    int ch = 0;
    buf = x_alloc(64);
    val = d_chr(buf, 58);
    ch = *val;
    x_free(buf);
    return ch;
}}
"
    );
    let (status, diagnostics) = status_and_diagnostics(&source);
    assert_ne!(
        status, "Safe",
        "unchecked nullable derived dereference must not certify Safe: {diagnostics:?}"
    );
}

#[test]
fn fail_closed_unchecked_nullable_base_dereference_is_not_safe() {
    if !clang_available() {
        return;
    }
    // `x_alloc_opt` is nullable; dereferencing `*buf` without checking `buf`
    // must fail closed (non-`Safe`).
    let source = format!(
        "{DECLARATIONS}
int w(void) {{
    char *buf;
    char *val;
    int ch = 0;
    buf = x_alloc_opt(64);
    ch = *buf;
    val = d_chr(buf, 58);
    if (val) {{
        x_len(val);
    }}
    x_free(buf);
    return ch;
}}
"
    );
    let (status, diagnostics) = status_and_diagnostics(&source);
    assert_ne!(
        status, "Safe",
        "unchecked nullable base dereference must not certify Safe: {diagnostics:?}"
    );
}

#[test]
fn fail_closed_releasing_exact_alias_refuses_rather_than_certifying() {
    if !clang_available() {
        return;
    }
    // `d_copy` returns an exact alias of `buf`; freeing `q` is refused
    // (`Unknown`), never certified `Safe` and never falsely accused.
    let source = format!(
        "{DECLARATIONS}
void w(void) {{
    char *buf;
    char *q;
    buf = x_alloc(64);
    q = d_copy(buf, \"x\", 1);
    x_free(q);
}}
"
    );
    let (status, diagnostics) = status_and_diagnostics(&source);
    assert_eq!(
        status, "Unknown",
        "releasing an exact alias must refuse as Unknown: {diagnostics:?}"
    );
}

#[test]
fn fail_closed_mixed_identity_and_interior_release_refuses() {
    if !clang_available() {
        return;
    }
    // `p` is an interior pointer on one branch and the base identity on the
    // other; releasing `p` must refuse (`Unknown`), never certify `Safe`.
    let source = format!(
        "{DECLARATIONS}
void w(int flag) {{
    char *buf;
    char *p;
    buf = x_alloc(64);
    if (flag) {{
        p = d_chr(buf, 58);
    }} else {{
        p = buf;
    }}
    x_free(p);
}}
"
    );
    let (status, diagnostics) = status_and_diagnostics(&source);
    assert_eq!(
        status, "Unknown",
        "releasing a mixed identity/interior binding must refuse as Unknown: {diagnostics:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/result_alias_accusing_arm.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "result_alias_accusing_arm",
        "w",
        "result_alias_accusing_arm",
        &verdict_lock::canonical_contracts_sha256(&[(
            "result_alias_accusing_arm.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "invalid_release_direct_interior_pointer_handed_to_free",
                invalid_release_direct_interior_pointer_handed_to_free as fn(),
            ),
            (
                "invalid_release_across_branch_join_of_two_interior_scans",
                invalid_release_across_branch_join_of_two_interior_scans as fn(),
            ),
            (
                "invalid_release_across_branch_join_with_null_arm",
                invalid_release_across_branch_join_with_null_arm as fn(),
            ),
            (
                "invalid_release_through_local_alias_of_interior_pointer",
                invalid_release_through_local_alias_of_interior_pointer as fn(),
            ),
            (
                "invalid_release_through_rederived_exact_over_interior",
                invalid_release_through_rederived_exact_over_interior as fn(),
            ),
            (
                "use_after_release_passing_derived_pointer_after_base_free",
                use_after_release_passing_derived_pointer_after_base_free as fn(),
            ),
            (
                "use_after_release_reading_derived_pointer_after_base_free",
                use_after_release_reading_derived_pointer_after_base_free as fn(),
            ),
            (
                "use_after_release_returning_derived_pointer_after_base_free",
                use_after_release_returning_derived_pointer_after_base_free as fn(),
            ),
            (
                "use_after_release_branch_joined_base_free_then_use",
                use_after_release_branch_joined_base_free_then_use as fn(),
            ),
            (
                "use_after_release_branch_joined_base_free_then_read",
                use_after_release_branch_joined_base_free_then_read as fn(),
            ),
            (
                "use_after_release_takes_precedence_when_releasing_interior_after_base_free",
                use_after_release_takes_precedence_when_releasing_interior_after_base_free
                    as fn(),
            ),
            (
                "safe_control_use_derived_pointer_while_base_live_then_free_base",
                safe_control_use_derived_pointer_while_base_live_then_free_base as fn(),
            ),
            (
                "safe_control_nullable_alloc_checked_before_derived_use_and_base_free",
                safe_control_nullable_alloc_checked_before_derived_use_and_base_free as fn(),
            ),
            (
                "fail_closed_unchecked_nullable_derived_dereference_is_not_safe",
                fail_closed_unchecked_nullable_derived_dereference_is_not_safe as fn(),
            ),
            (
                "fail_closed_unchecked_nullable_base_dereference_is_not_safe",
                fail_closed_unchecked_nullable_base_dereference_is_not_safe as fn(),
            ),
            (
                "fail_closed_releasing_exact_alias_refuses_rather_than_certifying",
                fail_closed_releasing_exact_alias_refuses_rather_than_certifying as fn(),
            ),
            (
                "fail_closed_mixed_identity_and_interior_release_refuses",
                fail_closed_mixed_identity_and_interior_release_refuses as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/result_alias_accusing_arm.verdicts.lock"
    ));
}
