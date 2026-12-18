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

//! Card CONF-01 (CONF-PROBE-MATRICES-GATED): card O00's eight gateway probe
//! cases (`docs/reports/remaining-o00/logs/probe_cases.rs.txt`), replayed
//! through the same entry point O00 used,
//! `qcore_c_gateway::legacy_c::analyze_legacy_c_translation_unit`, with the
//! same three repository contract modules (now provider-owned) and O00's
//! scratchpad-only hypothetical module (`fixtures/o00/o00_intervening.qv`).
//!
//! Each case pins the function status and every diagnostic as (line, kind,
//! message). The archived outcome (`gateway_probe.log`) is carried beside the
//! current one: a case whose outcome moved since 2026-09-07 names the card
//! that moved it in `drift`, and the test refuses a moved case without one,
//! so a moved probe is reported, never silently re-pinned.
//!
//! One adaptation, for LLP64 hosts (docs/development/windows-types.md): O00's
//! `unsigned long` size parameters are spelled `unsigned long long`, which
//! reads as the same 64-bit `u64`/`usize` on LP64 and LLP64 alike. Plain
//! `unsigned long` would be read as 32 bits on Windows and withdraw the
//! contract position there.

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, analyze_legacy_c_translation_unit,
};
use std::collections::BTreeMap;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::ResourceContracts;
use qcore_contract::contract_inclusion::{
    ContractLoadPath, PublishedContractCrate, derive_contract_namespace,
};
use qcore_contract::contract_loader::{PublishedModuleRef, load_resource_contract_selection};

// O00's three repository modules (`contract/qcore/{libc/memory,
// fluent_bit/resource_memory, chunkio/resource_open_close}.qcore` then), read
// from their provider crates today. `resource_memory` includes the libc module,
// so the three are published on an in-memory load path holding exactly these
// modules: the selection reads the current texts without depending on the
// whole published manifest's pins.
const LIBC_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");
const FB_RESOURCE_MEMORY: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/resource_memory.qv"
);
const CHUNKIO_OPEN_CLOSE: &str = include_str!(
    "../../../providers/qcore-provider-chunkio/contracts/chunkio/resource_open_close.qv"
);
const INTERVENING: &str = include_str!("fixtures/o00/o00_intervening.qv");

fn krate(name: &str, dependencies: &[&str], module: &str, text: &str) -> PublishedContractCrate {
    PublishedContractCrate {
        name: name.to_owned(),
        namespace: derive_contract_namespace(name).expect("provider crate names derive"),
        version: "0.1.0".to_owned(),
        dependencies: dependencies.iter().map(|d| (*d).to_owned()).collect(),
        modules: BTreeMap::from([(module.to_owned(), text.to_owned())]),
        published: [module.to_owned()].into_iter().collect(),
    }
}

fn selection(intervening: bool) -> ResourceContracts {
    let load_path = ContractLoadPath::new(vec![
        krate("quirin-provider-libc", &[], "libc/memory.qv", LIBC_MEMORY),
        krate(
            "quirin-provider-fluent-bit",
            &["quirin-provider-libc"],
            "fluent_bit/resource_memory.qv",
            FB_RESOURCE_MEMORY,
        ),
        krate(
            "qcore-provider-chunkio",
            &[],
            "chunkio/resource_open_close.qv",
            CHUNKIO_OPEN_CLOSE,
        ),
    ])
    .expect("the three-module load path is valid");
    let mut paths = BTreeMap::new();
    if intervening {
        paths.insert("o00_intervening.qv".to_owned(), INTERVENING.to_owned());
    }
    load_resource_contract_selection(
        &load_path,
        paths,
        &[
            PublishedModuleRef::new("quirin-provider-libc", "libc/memory.qv"),
            PublishedModuleRef::new(
                "quirin-provider-fluent-bit",
                "fluent_bit/resource_memory.qv",
            ),
            PublishedModuleRef::new("qcore-provider-chunkio", "chunkio/resource_open_close.qv"),
        ],
    )
    .unwrap_or_else(|error| panic!("O00 selection (intervening {intervening}) loads: {error}"))
}

/// The declarations every case shares. `unsigned long long`: see the module
/// note (LLP64).
const OPEN: &str = "struct cio_chunk *cio_chunk_open(struct cio_ctx *ctx, struct cio_stream *st, const char *name, int flags, unsigned long long size, int *err);";
const CLOSE: &str = "void cio_chunk_close(struct cio_chunk *ch, int delete);";
const CALLOC: &str = "void *flb_calloc(unsigned long long count, unsigned long long size);";

const INDIRECT: &str = "unsupported: indirect memory access is outside the resource projection";

struct Case {
    id: &'static str,
    entry: &'static str,
    /// Whether O00 loaded its hypothetical module for this case.
    intervening: bool,
    body: String,
    /// `gateway_probe.log`, 2026-09-07.
    archived: (&'static str, &'static [(usize, &'static str)]),
    /// The tree's outcome.
    current: (&'static str, &'static [(usize, &'static str)]),
    /// Required exactly when `current` differs from `archived`.
    drift: Option<&'static str>,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            id: "O-A-caller-member-args",
            entry: "caller",
            intervening: false,
            body: format!(
                "\n{OPEN}\n{CLOSE}\nstruct storage {{ struct cio_ctx *cio; struct cio_stream *stream; }};\nstruct cio_chunk *caller(struct storage *storage, const char *name)\n{{\n    int err;\n    struct cio_chunk *chunk;\n    chunk = cio_chunk_open(storage->cio, storage->stream, name, 1, 262144, &err);\n    if (!chunk) {{\n        return 0;\n    }}\n    cio_chunk_close(chunk, 1);\n    return 0;\n}}\n"
            ),
            archived: ("Unknown", &[(9, INDIRECT), (13, "unknown_alias: chunk")]),
            current: ("Safe", &[]),
            drift: Some(
                "card C02-P (12103a8e4, borrowed_actual.rs): a typed pointer-field read is \
                 admitted as a Borrowed actual of a contracted call, so the constructor \
                 binds `chunk` and the close discharges it; O00 blocker B01 is gone",
            ),
        },
        Case {
            id: "O-B-caller-local-args",
            entry: "caller",
            intervening: false,
            body: format!(
                "\n{OPEN}\n{CLOSE}\nstruct cio_chunk *caller(struct cio_ctx *ctx, struct cio_stream *st, const char *name, int *err)\n{{\n    struct cio_chunk *chunk;\n    chunk = cio_chunk_open(ctx, st, name, 1, 262144, err);\n    if (!chunk) {{\n        return 0;\n    }}\n    cio_chunk_close(chunk, 1);\n    return 0;\n}}\n"
            ),
            archived: ("Safe", &[]),
            current: ("Safe", &[]),
            drift: None,
        },
        Case {
            id: "O-C-discard-local-args",
            entry: "scan",
            intervening: false,
            body: format!(
                "\n{OPEN}\nint scan(struct cio_ctx *ctx, struct cio_stream *st, const char *name, int *err)\n{{\n    cio_chunk_open(ctx, st, name, 1, 0, err);\n    return 0;\n}}\n"
            ),
            archived: (
                "Unknown",
                &[(
                    5,
                    "unsupported: discarded owned result of resource API `cio_chunk_open`",
                )],
            ),
            current: (
                "Unknown",
                &[(
                    5,
                    "unsupported: discarded owned result of resource API `cio_chunk_open`",
                )],
            ),
            drift: None,
        },
        Case {
            id: "O-D-discard-member-args",
            entry: "scan",
            intervening: false,
            body: format!(
                "\n{OPEN}\nstruct options {{ int flags; }};\nstruct ctx_t {{ struct options options; }};\nint scan(struct ctx_t *ctx, struct cio_stream *st, const char *name, int *err)\n{{\n    cio_chunk_open(ctx, st, name, ctx->options.flags, 0, err);\n    return 0;\n}}\n"
            ),
            archived: ("Unknown", &[(7, INDIRECT)]),
            current: ("Unknown", &[(7, INDIRECT)]),
            drift: None,
        },
        Case {
            id: "O-E-close-member-receiver",
            entry: "destroy",
            intervening: false,
            body: format!(
                "\n{CLOSE}\nstruct ic {{ struct cio_chunk *chunk; }};\nvoid destroy(struct ic *ic, int del)\n{{\n    cio_chunk_close(ic->chunk, del);\n}}\n"
            ),
            archived: ("Unknown", &[(6, INDIRECT)]),
            current: (
                "Unknown",
                &[(
                    6,
                    "unsupported: release of `ic->chunk`, a member of the formal `ic` (member-release-through-formal)",
                )],
            ),
            drift: Some(
                "card MEMBER-EFFECT-SUMMARY step 1 (8977ba29a, rule 38i): the release \
                 through a formal's member is named per premise instead of the generic \
                 indirect-access refusal; the status stays Unknown",
            ),
        },
        Case {
            id: "O-F-four-arm-cleanup",
            entry: "caller",
            intervening: true,
            body: format!(
                "\n{OPEN}\n{CLOSE}\nint up_force(struct cio_chunk *ch);\nint write_header(struct cio_chunk *ch);\n{CALLOC}\nvoid flb_free(void *ptr);\nvoid *caller(struct cio_ctx *ctx, struct cio_stream *st, const char *name, int *err)\n{{\n    int ret;\n    struct cio_chunk *chunk;\n    void *ic;\n    chunk = cio_chunk_open(ctx, st, name, 1, 262144, err);\n    if (!chunk) {{\n        return 0;\n    }}\n    ret = up_force(chunk);\n    if (ret == -1) {{\n        cio_chunk_close(chunk, 1);\n        return 0;\n    }}\n    ret = write_header(chunk);\n    if (ret == -1) {{\n        cio_chunk_close(chunk, 1);\n        return 0;\n    }}\n    ic = flb_calloc(1, 64);\n    if (!ic) {{\n        cio_chunk_close(chunk, 1);\n        return 0;\n    }}\n    cio_chunk_close(chunk, 1);\n    flb_free(ic);\n    return 0;\n}}\n"
            ),
            archived: ("Safe", &[]),
            current: ("Safe", &[]),
            drift: None,
        },
        Case {
            id: "O-G-success-member-store",
            entry: "caller",
            intervening: false,
            body: format!(
                "\n{OPEN}\n{CLOSE}\n{CALLOC}\nstruct ic {{ struct cio_chunk *chunk; }};\nstruct ic *caller(struct cio_ctx *ctx, struct cio_stream *st, const char *name, int *err)\n{{\n    struct cio_chunk *chunk;\n    struct ic *ic;\n    chunk = cio_chunk_open(ctx, st, name, 1, 262144, err);\n    if (!chunk) {{\n        return 0;\n    }}\n    ic = flb_calloc(1, 64);\n    if (!ic) {{\n        cio_chunk_close(chunk, 1);\n        return 0;\n    }}\n    ic->chunk = chunk;\n    return ic;\n}}\n"
            ),
            archived: ("Unknown", &[(19, INDIRECT), (20, "unknown_alias: ic")]),
            current: ("Safe", &[]),
            drift: Some(
                "card O04-B08 (2718e6f24, aggregate_store.rs): the typed aggregate field \
                 store `ic->chunk = chunk` is a Stored transfer into the returned owned \
                 aggregate; O00 blocker B08 is gone",
            ),
        },
        Case {
            id: "O-H-success-stored-contract",
            entry: "caller",
            intervening: true,
            body: format!(
                "\n{OPEN}\n{CLOSE}\n{CALLOC}\nvoid ic_bind_chunk(void *ic, struct cio_chunk *ch);\nvoid *caller(struct cio_ctx *ctx, struct cio_stream *st, const char *name, int *err)\n{{\n    struct cio_chunk *chunk;\n    void *ic;\n    chunk = cio_chunk_open(ctx, st, name, 1, 262144, err);\n    if (!chunk) {{\n        return 0;\n    }}\n    ic = flb_calloc(1, 64);\n    if (!ic) {{\n        cio_chunk_close(chunk, 1);\n        return 0;\n    }}\n    ic_bind_chunk(ic, chunk);\n    return ic;\n}}\n"
            ),
            archived: ("Safe", &[]),
            current: ("Safe", &[]),
            drift: None,
        },
    ]
}

fn render(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::Leak { acquisition_line } => {
            format!("leak: acquired line {acquisition_line}")
        }
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias: {variable}"),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported: {description}"),
        other => format!("{other:?}"),
    }
}

fn status_name(status: &AnalysisStatus) -> String {
    format!("{status:?}")
}

/// Analyse one case: its status and its sorted (line, rendered kind) list.
fn observe(case: &Case, contracts: &ResourceContracts) -> (String, Vec<(usize, String)>) {
    let summary = analyze_legacy_c_translation_unit(&case.body, case.entry, contracts)
        .unwrap_or_else(|error| panic!("{}: analysis error {error:?}", case.id));
    let mut diagnostics: Vec<(usize, String)> = summary
        .functions
        .values()
        .flat_map(|function| function.diagnostics.iter())
        .map(|diagnostic| (diagnostic.line, render(&diagnostic.kind)))
        .collect();
    diagnostics.sort();
    (status_name(&summary.status), diagnostics)
}

/// The gateway verdict lock (user decision 3): the eight cases' verdicts and
/// diagnostics, so a move toward Safe needs a rule citation at `sync`.
#[test]
fn verdict_lock_matches() {
    // The analysis is token-level and needs no Clang.
    if !verdict_lock::require_clang_if_emitting(true) {
        return;
    }
    let mut session = verdict_lock::VerdictLockSession::new("o00_gateway_probe_replay");
    let repository = selection(false);
    let with_intervening = selection(true);
    let mut sources = vec![
        ("libc/memory.qv", LIBC_MEMORY),
        ("fluent_bit/resource_memory.qv", FB_RESOURCE_MEMORY),
        ("chunkio/resource_open_close.qv", CHUNKIO_OPEN_CLOSE),
    ];
    let repository_sha = verdict_lock::canonical_contracts_sha256(&sources);
    sources.push(("o00_intervening.qv", INTERVENING));
    let intervening_sha = verdict_lock::canonical_contracts_sha256(&sources);
    for case in &cases() {
        let (contracts, label, sha) = if case.intervening {
            (
                &with_intervening,
                "o00-repository+intervening",
                &intervening_sha,
            )
        } else {
            (&repository, "o00-repository", &repository_sha)
        };
        let (status, diagnostics) = observe(case, contracts);
        session.record(
            case.id,
            case.entry,
            label,
            sha.as_str(),
            &case.body,
            status,
            diagnostics
                .into_iter()
                .map(|(line, text)| format!("{line}:{text}"))
                .collect(),
        );
    }
    assert_eq!(session.len(), 8);
    session.verify_or_emit(include_str!("locks/o00_gateway_probe_replay.verdicts.lock"));
}

#[test]
fn o00_gateway_probe_cases_replay_with_their_recorded_or_attributed_outcome() {
    let repository = selection(false);
    let with_intervening = selection(true);

    let cases = cases();
    assert_eq!(cases.len(), 8, "O00 archived eight probe cases");
    let mut failures = Vec::new();
    for case in &cases {
        let contracts = if case.intervening {
            &with_intervening
        } else {
            &repository
        };
        let (status, diagnostics) = observe(case, contracts);
        let expected: Vec<(usize, String)> = case
            .current
            .1
            .iter()
            .map(|(line, text)| (*line, (*text).to_owned()))
            .collect();
        if status != case.current.0 || diagnostics != expected {
            failures.push(format!(
                "{}: expected {} {:?}, got {status} {diagnostics:?}",
                case.id, case.current.0, expected
            ));
        }
        let moved = case.archived != case.current;
        assert_eq!(
            moved,
            case.drift.is_some(),
            "{}: a moved outcome needs a drift attribution, an unmoved one none",
            case.id
        );
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
