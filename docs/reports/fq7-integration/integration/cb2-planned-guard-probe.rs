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

//! Card **CB-2** (gateway rule 11qc): an acquisition guarded by a test that a
//! later outermost test of the same unchanged operands repeats is not live on
//! the later test's false edge.
//!
//! The measured shape is Fluent Bit 26af7778b95's
//! `plugins/processor_cumulative_to_delta/cumulative_to_delta_core.c`
//! (`series_state_update_histogram`, `series_state_update_exp_histogram`).
//! Positive controls: the correlated edge drops the identity (no leak leaf);
//! negative controls: every declined premise keeps the base reading, and a
//! genuine leak stays reported.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available, contract_sources, contracts};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

fn full(body: &str) -> String {
    format!("{DECLARATIONS}\n{body}\n")
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let source = full(body);
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error:?}\n{source}"));
    let (status, summary) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            ("Safe", Some(&certificate.summary))
        }
        UnrestrictedLegacyResult::Unsafe(summary) => ("Unsafe", Some(summary)),
        UnrestrictedLegacyResult::Unknown { partial, .. } => ("Unknown", partial.as_ref()),
    };
    let mut keys = summary
        .and_then(|summary| summary.functions.get("subject"))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .map(|diagnostic| key(&diagnostic.kind))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    keys.sort();
    keys.dedup();
    (status, keys)
}

#[test]
fn fq7_probe() {
    if !clang_available() { panic!("no clang"); }
    println!("PROBE a_null_leaf_first: {:?}", outcome("int subject(int flag) { void *nb; nb = q_maybe_alloc(); if (nb == 0) return -1; q_nullable_free(nb); nb = 0; if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; } if (flag == 1) { q_nullable_free(nb); } return 0; }"));
    println!("PROBE b_null_leaf_first_param: {:?}", outcome("int subject(int flag, void *seed) { void *nb; nb = seed; if (flag == 1 && !nb) { nb = q_maybe_alloc(); if (nb == 0) return -1; if (flag == 1) { q_nullable_free(nb); } } return 0; }"));
    println!("PROBE c_flag_n_control: {:?}", outcome("int subject(int flag, unsigned n) { void *nb; nb = 0; if (flag == 1 && n > 0) { nb = q_maybe_alloc(); if (nb == 0) return -1; } if (flag == 1) { q_nullable_free(nb); } return 0; }"));
    println!("PROBE d_flag_null_first: {:?}", outcome("int subject(int flag, int k) { void *nb; void *m; m = 0; nb = 0; if (k > 0) m = &flag; if (flag == 1 && !m) { nb = q_maybe_alloc(); if (nb == 0) return -1; } if (flag == 1) { q_nullable_free(nb); } return 0; }"));
}
