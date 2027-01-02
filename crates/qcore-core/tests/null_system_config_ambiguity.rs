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

//! Card **NULL-SYSTEM-CONFIGURATION-AMBIGUITY** (gateway rule 14v):
//! LLP64-safe conformance suite for multi-configuration cross-unit export
//! decisions (`qcore_core::null_triage::travel_export`) and monotonicity of
//! travelled caller checks (`with_travelled_checks`).
//!
//! Exercises:
//! * agreeing multi-configuration external definitions (same source identity
//!   `(library, file, body_sha256)` and identical exported preconditions /
//!   summary) -> `TravelExport::Exported`;
//! * disagreeing exported preconditions across build configurations ->
//!   fail-closed `TravelExport::Ambiguous` (no export);
//! * disagreeing `returns_non_null` or parameter arity across configurations ->
//!   fail-closed `TravelExport::Ambiguous` (no export);
//! * distinct source identities (file, library, or body digest) or missing
//!   body digest across configurations -> fail-closed `TravelExport::Ambiguous`;
//! * mixed linkage (external in one configuration, internal/static in another)
//!   -> fail-closed `TravelExport::Ambiguous`;
//! * all-internal definitions -> `TravelExport::Internal` (no export, not
//!   counted ambiguous);
//! * sole external definition -> `TravelExport::Exported` even without a body
//!   digest (rule 14v backwards compatibility);
//! * LLP64-safe synthetic C fixture declarations (`__SIZE_TYPE__`,
//!   `unsigned int` enum typedef; no plain `long`, no `typedef enum`) matching
//!   two build configurations of the same C unit.

use std::collections::BTreeSet;

use qcore_core::null_deref::{NullVerdict, Outcome};
use qcore_core::null_triage::{TravelExport, travel_export, with_travelled_checks};

/// Source identity of an analysed C definition: `(library, file, body_sha256)`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SourceIdentity<'a> {
    library: &'a str,
    file: &'a str,
    body_sha256: &'a str,
}

/// Exported null summary of a single analysed configuration of a C function.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ExportedSummary<'a> {
    parameters: usize,
    /// Inferred non-null parameter positions and formal names.
    preconditions: Vec<(usize, &'a str)>,
    returns_non_null: bool,
}

/// One build configuration's analysed definition of a symbol.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ConfigDefinition<'a> {
    external: bool,
    identity: Option<SourceIdentity<'a>>,
    summary: ExportedSummary<'a>,
}

/// Mirror of `null_fold::fold`'s multi-configuration export gate built on
/// `qcore_core::null_triage::travel_export`.
fn fold_config_export<'a>(
    definitions: &'a [ConfigDefinition<'a>],
) -> (TravelExport, Option<&'a ExportedSummary<'a>>) {
    let Some(first) = definitions.first() else {
        return (TravelExport::Internal, None);
    };
    let external = definitions.iter().filter(|d| d.external).count();
    let identities: Vec<Option<&SourceIdentity<'a>>> =
        definitions.iter().map(|d| d.identity.as_ref()).collect();
    let one_identity = identities.iter().all(Option::is_some)
        && identities.iter().collect::<BTreeSet<_>>().len() == 1;
    let summaries_agree = definitions.iter().all(|d| d.summary == first.summary);
    let decision = travel_export(definitions.len(), external, one_identity, summaries_agree);
    let exported = match decision {
        TravelExport::Exported => Some(&first.summary),
        TravelExport::Internal | TravelExport::Ambiguous => None,
    };
    (decision, exported)
}

/// LLP64-safe C fixture text representing the same function analysed in two
/// build configurations (e.g., static and shared library builds). Uses
/// `__SIZE_TYPE__` and `typedef unsigned int` (never plain `long` or
/// `typedef enum`).
const LLP64_SAFE_MULTI_CONFIG_FIXTURE: &str = "\
typedef __SIZE_TYPE__ cfg_size_t;\n\
typedef unsigned int cfg_mode_t;\n\
enum { CFG_MODE_STATIC = 0, CFG_MODE_SHARED = 1 };\n\
struct cfg_ctx { int *buf; cfg_size_t len; cfg_mode_t mode; };\n\
int cfg_read_first(struct cfg_ctx *ctx, cfg_size_t idx) {\n\
    return ctx->buf[idx];\n\
}\n";

#[test]
fn agreeing_multi_configuration_definitions_export() {
    assert!(LLP64_SAFE_MULTI_CONFIG_FIXTURE.contains("__SIZE_TYPE__"));
    assert!(LLP64_SAFE_MULTI_CONFIG_FIXTURE.contains("typedef unsigned int cfg_mode_t;"));

    let id = SourceIdentity {
        library: "libflb",
        file: "src/cfg_ctx.c",
        body_sha256: "sha256:cfg_read_first_v1",
    };
    let summary = ExportedSummary {
        parameters: 2,
        preconditions: vec![(0, "ctx")],
        returns_non_null: false,
    };
    let defs = [
        ConfigDefinition {
            external: true,
            identity: Some(id.clone()),
            summary: summary.clone(),
        },
        ConfigDefinition {
            external: true,
            identity: Some(id),
            summary: summary.clone(),
        },
    ];

    let (decision, exported) = fold_config_export(&defs);
    assert_eq!(decision, TravelExport::Exported);
    assert_eq!(decision.as_str(), "exported");
    assert_eq!(exported, Some(&summary));
}

#[test]
fn three_agreeing_configurations_export() {
    let id = SourceIdentity {
        library: "libflb",
        file: "src/cfg_ctx.c",
        body_sha256: "sha256:cfg_alloc_v1",
    };
    let summary = ExportedSummary {
        parameters: 1,
        preconditions: vec![(0, "pool")],
        returns_non_null: true,
    };
    let defs = [
        ConfigDefinition {
            external: true,
            identity: Some(id.clone()),
            summary: summary.clone(),
        },
        ConfigDefinition {
            external: true,
            identity: Some(id.clone()),
            summary: summary.clone(),
        },
        ConfigDefinition {
            external: true,
            identity: Some(id),
            summary: summary.clone(),
        },
    ];

    let (decision, exported) = fold_config_export(&defs);
    assert_eq!(decision, TravelExport::Exported);
    assert_eq!(exported, Some(&summary));
}

#[test]
fn disagreeing_preconditions_fail_closed_without_export() {
    let id = SourceIdentity {
        library: "libflb",
        file: "src/cfg_ctx.c",
        body_sha256: "sha256:cfg_read_first_v1",
    };
    let defs = [
        ConfigDefinition {
            external: true,
            identity: Some(id.clone()),
            summary: ExportedSummary {
                parameters: 2,
                preconditions: vec![(0, "ctx")],
                returns_non_null: false,
            },
        },
        ConfigDefinition {
            external: true,
            identity: Some(id),
            summary: ExportedSummary {
                parameters: 2,
                preconditions: vec![],
                returns_non_null: false,
            },
        },
    ];

    let (decision, exported) = fold_config_export(&defs);
    assert_eq!(decision, TravelExport::Ambiguous);
    assert_eq!(decision.as_str(), "ambiguous");
    assert_eq!(exported, None);
}

#[test]
fn disagreeing_nonnull_result_or_arity_fails_closed() {
    let id = SourceIdentity {
        library: "libflb",
        file: "src/cfg_ctx.c",
        body_sha256: "sha256:cfg_make_v1",
    };

    // Disagreement on returns_non_null.
    let ret_disagree = [
        ConfigDefinition {
            external: true,
            identity: Some(id.clone()),
            summary: ExportedSummary {
                parameters: 1,
                preconditions: vec![(0, "ctx")],
                returns_non_null: true,
            },
        },
        ConfigDefinition {
            external: true,
            identity: Some(id.clone()),
            summary: ExportedSummary {
                parameters: 1,
                preconditions: vec![(0, "ctx")],
                returns_non_null: false,
            },
        },
    ];
    let (decision, exported) = fold_config_export(&ret_disagree);
    assert_eq!(decision, TravelExport::Ambiguous);
    assert_eq!(exported, None);

    // Disagreement on parameter arity.
    let arity_disagree = [
        ConfigDefinition {
            external: true,
            identity: Some(id.clone()),
            summary: ExportedSummary {
                parameters: 1,
                preconditions: vec![(0, "ctx")],
                returns_non_null: false,
            },
        },
        ConfigDefinition {
            external: true,
            identity: Some(id),
            summary: ExportedSummary {
                parameters: 2,
                preconditions: vec![(0, "ctx")],
                returns_non_null: false,
            },
        },
    ];
    let (decision, exported) = fold_config_export(&arity_disagree);
    assert_eq!(decision, TravelExport::Ambiguous);
    assert_eq!(exported, None);
}

#[test]
fn distinct_or_missing_source_identity_fails_closed_even_when_summaries_agree() {
    let summary = ExportedSummary {
        parameters: 1,
        preconditions: vec![(0, "ctx")],
        returns_non_null: true,
    };

    let cases = [
        // Distinct body digest (e.g., #ifdef changed the body).
        (
            Some(SourceIdentity {
                library: "libflb",
                file: "src/cfg_ctx.c",
                body_sha256: "sha256:body_a",
            }),
            Some(SourceIdentity {
                library: "libflb",
                file: "src/cfg_ctx.c",
                body_sha256: "sha256:body_b",
            }),
        ),
        // Distinct file.
        (
            Some(SourceIdentity {
                library: "libflb",
                file: "src/cfg_a.c",
                body_sha256: "sha256:same",
            }),
            Some(SourceIdentity {
                library: "libflb",
                file: "src/cfg_b.c",
                body_sha256: "sha256:same",
            }),
        ),
        // Distinct library.
        (
            Some(SourceIdentity {
                library: "libflb_a",
                file: "src/cfg_ctx.c",
                body_sha256: "sha256:same",
            }),
            Some(SourceIdentity {
                library: "libflb_b",
                file: "src/cfg_ctx.c",
                body_sha256: "sha256:same",
            }),
        ),
        // Missing identity in one configuration.
        (
            Some(SourceIdentity {
                library: "libflb",
                file: "src/cfg_ctx.c",
                body_sha256: "sha256:same",
            }),
            None,
        ),
        // Missing identity in both configurations.
        (None, None),
    ];

    for (left_id, right_id) in cases {
        let defs = [
            ConfigDefinition {
                external: true,
                identity: left_id,
                summary: summary.clone(),
            },
            ConfigDefinition {
                external: true,
                identity: right_id,
                summary: summary.clone(),
            },
        ];
        let (decision, exported) = fold_config_export(&defs);
        assert_eq!(decision, TravelExport::Ambiguous);
        assert_eq!(exported, None);
    }
}

#[test]
fn mixed_linkage_fails_closed_and_all_internal_stays_internal() {
    let id = SourceIdentity {
        library: "libflb",
        file: "src/cfg_ctx.c",
        body_sha256: "sha256:same",
    };
    let summary = ExportedSummary {
        parameters: 1,
        preconditions: vec![(0, "ctx")],
        returns_non_null: false,
    };

    // Mixed linkage: external in static build, internal/static in shared build.
    let mixed = [
        ConfigDefinition {
            external: true,
            identity: Some(id.clone()),
            summary: summary.clone(),
        },
        ConfigDefinition {
            external: false,
            identity: Some(id.clone()),
            summary: summary.clone(),
        },
    ];
    let (decision, exported) = fold_config_export(&mixed);
    assert_eq!(decision, TravelExport::Ambiguous);
    assert_eq!(exported, None);

    // All internal: not exported and not counted ambiguous.
    let all_internal = [
        ConfigDefinition {
            external: false,
            identity: Some(id.clone()),
            summary: summary.clone(),
        },
        ConfigDefinition {
            external: false,
            identity: Some(id),
            summary,
        },
    ];
    let (decision, exported) = fold_config_export(&all_internal);
    assert_eq!(decision, TravelExport::Internal);
    assert_eq!(decision.as_str(), "internal");
    assert_eq!(exported, None);
}

#[test]
fn sole_external_definition_exports_even_without_digest() {
    let summary = ExportedSummary {
        parameters: 1,
        preconditions: vec![(0, "ctx")],
        returns_non_null: true,
    };
    let defs = [ConfigDefinition {
        external: true,
        identity: None,
        summary: summary.clone(),
    }];
    let (decision, exported) = fold_config_export(&defs);
    assert_eq!(decision, TravelExport::Exported);
    assert_eq!(exported, Some(&summary));
}

#[test]
fn travelled_checks_never_improve_caller_verdict() {
    for base in [
        NullVerdict::Safe,
        NullVerdict::Pending,
        NullVerdict::Unknown,
        NullVerdict::Unsafe,
    ] {
        let with_candidate =
            with_travelled_checks(base, &[Outcome::Candidate(Default::default())]);
        let with_proved = with_travelled_checks(base, &[Outcome::Proved(Default::default())]);
        assert!(with_candidate >= base);
        assert_eq!(with_proved, base);
    }
}
