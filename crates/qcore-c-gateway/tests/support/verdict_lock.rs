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

//! Card TA-2 (plan direction C): shared Rust helper for gateway verdict locks.
//!
//! Test-only code included via `#[path = "support/verdict_lock.rs"]` by gateway
//! integration tests (never compiled under `crates/*/src/`). Each migrated
//! suite reads its canonical lock file via `include_str!` (no runtime directory
//! walks) and compares every observed `(entry, contracts, contracts_sha256,
//! source_sha256, verdict, diagnostics)` tuple against the locked expectation.
//!
//! When `QCORE_VERDICT_LOCK_EMIT=<path>` is set by `scripts/gateway_verdicts.py
//! sync`, `VerdictLockSession::verify_or_emit` writes the observed cases as JSON
//! to `<path>` instead of failing on lock mismatches so `sync` can compute and
//! validate the lock diff fail-closed.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[path = "digest.rs"]
mod digest;

pub const SCHEMA_VERSION: u32 = 1;
pub const EMIT_ENV_VAR: &str = "QCORE_VERDICT_LOCK_EMIT";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerdictLockFile {
    pub schema_version: u32,
    pub suite: String,
    pub cases: BTreeMap<String, LockedCase>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub retired_cases: BTreeMap<String, RetiredCase>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LockedCase {
    pub contracts: String,
    pub contracts_sha256: String,
    pub diagnostics: Vec<String>,
    pub entry: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_rewritten_under: Option<String>,
    pub rule_citation: Option<String>,
    pub source_sha256: String,
    pub verdict: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetiredCase {
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_citation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedCase {
    pub contracts: String,
    pub contracts_sha256: String,
    pub diagnostics: Vec<String>,
    pub entry: String,
    pub source_sha256: String,
    pub verdict: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct EmittedSuite {
    schema_version: u32,
    suite: String,
    cases: BTreeMap<String, ObservedCase>,
}

/// Canonical LF-normalized SHA-256 hex digest of `text`.
pub fn canonical_lf_sha256(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    digest::sha256(normalized.as_bytes())
}

/// Deterministic LF-normalized SHA-256 hex digest over a named set of contract
/// sources. Ordering is canonicalized by source name.
pub fn canonical_contracts_sha256(sources: &[(&str, &str)]) -> String {
    let mut ordered: BTreeMap<&str, String> = BTreeMap::new();
    for (name, text) in sources {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let prev = ordered.insert(*name, normalized);
        assert!(
            prev.is_none(),
            "duplicate contract source name `{name}` in canonical_contracts_sha256"
        );
    }
    let mut payload = Vec::new();
    for (name, text) in ordered {
        payload.extend_from_slice(name.as_bytes());
        payload.push(0);
        payload.extend_from_slice(text.as_bytes());
        payload.push(0);
    }
    digest::sha256(&payload)
}

/// Fail closed if `QCORE_VERDICT_LOCK_EMIT` is set while Clang is unavailable.
/// In normal test runs without `QCORE_VERDICT_LOCK_EMIT`, returns `clang_ok`.
pub fn require_clang_if_emitting(clang_ok: bool) -> bool {
    if !clang_ok && std::env::var_os(EMIT_ENV_VAR).is_some() {
        panic!("{EMIT_ENV_VAR} is set, but Clang is unavailable; refusing to skip lock emission");
    }
    clang_ok
}

pub fn parse_lock(lock_json: &str) -> Result<VerdictLockFile, String> {
    let lock: VerdictLockFile = serde_json::from_str(lock_json)
        .map_err(|err| format!("invalid verdict lock JSON: {err}"))?;
    if lock.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "unsupported verdict lock schema_version {} (expected {SCHEMA_VERSION})",
            lock.schema_version
        ));
    }
    Ok(lock)
}

pub fn compare_against_lock(
    expected_suite: &str,
    lock: &VerdictLockFile,
    observed: &BTreeMap<String, ObservedCase>,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if lock.suite != expected_suite {
        errors.push(format!(
            "lock suite mismatch: expected `{expected_suite}`, lock declares `{}`",
            lock.suite
        ));
    }

    for (id, obs) in observed {
        match lock.cases.get(id) {
            None => errors.push(format!(
                "case `{id}` was observed at runtime but is missing from `{expected_suite}.verdicts.lock`"
            )),
            Some(locked) => {
                if locked.entry != obs.entry {
                    errors.push(format!(
                        "case `{id}`: entry mismatch (locked `{}`, observed `{}`)",
                        locked.entry, obs.entry
                    ));
                }
                if locked.contracts != obs.contracts {
                    errors.push(format!(
                        "case `{id}`: contracts mismatch (locked `{}`, observed `{}`)",
                        locked.contracts, obs.contracts
                    ));
                }
                if locked.contracts_sha256 != obs.contracts_sha256 {
                    errors.push(format!(
                        "case `{id}`: contracts_sha256 mismatch (locked `{}`, observed `{}`)",
                        locked.contracts_sha256, obs.contracts_sha256
                    ));
                }
                if locked.source_sha256 != obs.source_sha256 {
                    errors.push(format!(
                        "case `{id}`: source_sha256 mismatch (locked `{}`, observed `{}`)",
                        locked.source_sha256, obs.source_sha256
                    ));
                }
                if locked.verdict != obs.verdict {
                    errors.push(format!(
                        "case `{id}`: verdict mismatch (locked `{}`, observed `{}`)",
                        locked.verdict, obs.verdict
                    ));
                }
                if locked.diagnostics != obs.diagnostics {
                    errors.push(format!(
                        "case `{id}`: diagnostics mismatch\n  locked:   {:?}\n  observed: {:?}",
                        locked.diagnostics, obs.diagnostics
                    ));
                }
            }
        }
    }

    for id in lock.cases.keys() {
        if !observed.contains_key(id) {
            errors.push(format!(
                "case `{id}` is present in `{expected_suite}.verdicts.lock` but was not observed at runtime (orphaned lock entry)"
            ));
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub struct VerdictLockSession {
    suite: String,
    cases: BTreeMap<String, ObservedCase>,
}

impl VerdictLockSession {
    pub fn new(suite: impl Into<String>) -> Self {
        Self {
            suite: suite.into(),
            cases: BTreeMap::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        id: impl Into<String>,
        entry: impl Into<String>,
        contracts: impl Into<String>,
        contracts_sha256: impl Into<String>,
        full_source: &str,
        verdict: impl Into<String>,
        mut diagnostics: Vec<String>,
    ) {
        let id = id.into();
        diagnostics.sort();
        let observed = ObservedCase {
            contracts: contracts.into(),
            contracts_sha256: contracts_sha256.into(),
            diagnostics,
            entry: entry.into(),
            source_sha256: canonical_lf_sha256(full_source),
            verdict: verdict.into(),
        };
        let prev = self.cases.insert(id.clone(), observed);
        assert!(
            prev.is_none(),
            "duplicate verdict-lock case id `{id}` in suite `{}`",
            self.suite
        );
    }

    pub fn len(&self) -> usize {
        self.cases.len()
    }

    /// Either emit observed cases to `QCORE_VERDICT_LOCK_EMIT` (during `sync`)
    /// or fail closed if observed cases disagree with `lock_json`.
    pub fn verify_or_emit(&self, lock_json: &str) {
        if let Some(raw_path) = std::env::var_os(EMIT_ENV_VAR) {
            let path = PathBuf::from(&raw_path);
            assert!(
                !raw_path.is_empty(),
                "{EMIT_ENV_VAR} is set to an empty path"
            );
            let emitted = EmittedSuite {
                schema_version: SCHEMA_VERSION,
                suite: self.suite.clone(),
                cases: self.cases.clone(),
            };
            let serialized = serde_json::to_string_pretty(&emitted)
                .expect("observed verdict lock cases serialize to JSON")
                + "\n";
            fs::write(&path, serialized).unwrap_or_else(|err| {
                panic!(
                    "failed to write emitted verdict lock cases to `{}`: {err}",
                    path.display()
                )
            });
            return;
        }

        let lock = parse_lock(lock_json).unwrap_or_else(|err| {
            panic!(
                "failed to parse verdict lock for suite `{}`: {err}",
                self.suite
            )
        });
        if let Err(errors) = compare_against_lock(&self.suite, &lock, &self.cases) {
            panic!(
                "verdict lock drift in suite `{}` ({} difference(s)):\n  - {}\n\
                 If this change is intentional, run:\n  \
                 python3 scripts/gateway_verdicts.py sync --suite {} [--rule <rule-id>]",
                self.suite,
                errors.len(),
                errors.join("\n  - "),
                self.suite
            );
        }
    }
}

/// Card FL-05: a replay recorder for suites whose cases are spread over
/// many `#[test]` functions that share one central analysis helper. The lock
/// test installs a recording on its own thread, calls each test function in
/// turn, and the central helper reports every analysed case through
/// [`record_running_case`]; ids are `<test function>#<nn>` in call order.
/// Outside a replay (every ordinary test thread) recording is a no-op.
struct Recording {
    session: VerdictLockSession,
    entry: String,
    contracts: String,
    contracts_sha256: String,
    test: String,
    index: usize,
}

thread_local! {
    static RECORDING: std::cell::RefCell<Option<Recording>> =
        const { std::cell::RefCell::new(None) };
}

/// Report one analysed case to the replay running on this thread, if any.
pub fn record_running_case(full_source: &str, verdict: &str, diagnostics: Vec<String>) {
    RECORDING.with(|cell| {
        if let Some(recording) = cell.borrow_mut().as_mut() {
            recording.index += 1;
            let id = format!("{}#{:02}", recording.test, recording.index);
            let (entry, contracts, sha) = (
                recording.entry.clone(),
                recording.contracts.clone(),
                recording.contracts_sha256.clone(),
            );
            recording
                .session
                .record(id, entry, contracts, sha, full_source, verdict, diagnostics);
        }
    });
}

/// Replay `tests` on this thread with a recording installed, and return the
/// session holding every case their central helper reported.
pub fn replay_suite(
    suite: &str,
    entry: &str,
    contracts: &str,
    contracts_sha256: &str,
    tests: &[(&str, fn())],
) -> VerdictLockSession {
    RECORDING.with(|cell| {
        *cell.borrow_mut() = Some(Recording {
            session: VerdictLockSession::new(suite),
            entry: entry.to_owned(),
            contracts: contracts.to_owned(),
            contracts_sha256: contracts_sha256.to_owned(),
            test: String::new(),
            index: 0,
        });
    });
    for (name, test) in tests {
        RECORDING.with(|cell| {
            let mut borrowed = cell.borrow_mut();
            let recording = borrowed
                .as_mut()
                .expect("the replay recording is installed");
            recording.test = (*name).to_owned();
            recording.index = 0;
        });
        test();
    }
    RECORDING.with(|cell| {
        cell.borrow_mut()
            .take()
            .expect("the replay recording is installed")
            .session
    })
}

#[test]
fn verdict_lock_helper_self_checks() {
    // 1. Canonical LF SHA-256 normalizes CRLF and CR to LF.
    assert_eq!(
        canonical_lf_sha256("int a;\r\nint b;\r"),
        canonical_lf_sha256("int a;\nint b;\n")
    );

    // 2. Canonical contracts SHA-256 is order-independent.
    assert_eq!(
        canonical_contracts_sha256(&[("b.qv", "b\r\n"), ("a.qv", "a\n")]),
        canonical_contracts_sha256(&[("a.qv", "a\n"), ("b.qv", "b\n")])
    );

    let base_obs = ObservedCase {
        contracts: "synth".to_owned(),
        contracts_sha256: canonical_lf_sha256("contract"),
        diagnostics: vec!["unknown_alias:x".to_owned()],
        entry: "subject".to_owned(),
        source_sha256: canonical_lf_sha256("void subject(void) {}"),
        verdict: "Unknown".to_owned(),
    };
    let base_lock = VerdictLockFile {
        schema_version: SCHEMA_VERSION,
        suite: "demo".to_owned(),
        cases: BTreeMap::from([(
            "case_a".to_owned(),
            LockedCase {
                contracts: base_obs.contracts.clone(),
                contracts_sha256: base_obs.contracts_sha256.clone(),
                diagnostics: base_obs.diagnostics.clone(),
                entry: base_obs.entry.clone(),
                input_rewritten_under: None,
                rule_citation: None,
                source_sha256: base_obs.source_sha256.clone(),
                verdict: base_obs.verdict.clone(),
            },
        )]),
        retired_cases: BTreeMap::new(),
    };

    // 3. Exact match passes.
    let exact = BTreeMap::from([("case_a".to_owned(), base_obs.clone())]);
    assert!(compare_against_lock("demo", &base_lock, &exact).is_ok());

    // 4. Verdict mismatch fails closed.
    let mut flipped = exact.clone();
    flipped.get_mut("case_a").unwrap().verdict = "Safe".to_owned();
    let errs = compare_against_lock("demo", &base_lock, &flipped).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("case_a") && e.contains("verdict mismatch"))
    );

    // 5. Diagnostics mismatch fails closed.
    let mut diag_drift = exact.clone();
    diag_drift.get_mut("case_a").unwrap().diagnostics = vec![];
    let errs = compare_against_lock("demo", &base_lock, &diag_drift).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("case_a") && e.contains("diagnostics mismatch"))
    );

    // 6. Source SHA-256 mismatch fails closed.
    let mut src_drift = exact.clone();
    src_drift.get_mut("case_a").unwrap().source_sha256 =
        canonical_lf_sha256("void subject(int x) {}");
    let errs = compare_against_lock("demo", &base_lock, &src_drift).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("case_a") && e.contains("source_sha256 mismatch"))
    );

    // 7. Orphaned locked case fails closed.
    let errs = compare_against_lock("demo", &base_lock, &BTreeMap::new()).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("case_a") && e.contains("orphaned"))
    );

    // 8. Missing locked case fails closed.
    let mut extra = exact.clone();
    extra.insert("case_b".to_owned(), base_obs);
    let errs = compare_against_lock("demo", &base_lock, &extra).unwrap_err();
    assert!(
        errs.iter()
            .any(|e| e.contains("case_b") && e.contains("missing"))
    );

    // 9. Unknown JSON field fails closed (deny_unknown_fields).
    let bad_json = r#"{"schema_version":1,"suite":"demo","cases":{},"extra":true}"#;
    assert!(parse_lock(bad_json).is_err());

    // 10. Suite mismatch fails closed.
    let errs = compare_against_lock("other", &base_lock, &exact).unwrap_err();
    assert!(errs.iter().any(|e| e.contains("suite mismatch")));
}

/// Run the unrestricted C11 route and report its answer to the running replay
/// (a no-op elsewhere): the program verdict, with the diagnostics of every
/// function. `note` names what the source does not show, such as the entry
/// function or a contract one case adds; empty when there is nothing to say.
pub fn analyze_recorded_c11(
    unit: &qcore_c_gateway::legacy_c::C11TranslationUnit<'_>,
    entry: &str,
    contracts: &qcore_c_gateway::legacy_c::ResourceContracts,
    note: &str,
) -> Result<
    qcore_c_gateway::legacy_c::UnrestrictedLegacyResult,
    qcore_c_gateway::legacy_c::LegacyCError,
> {
    use qcore_c_gateway::legacy_c::{UnrestrictedLegacyResult, analyze_unrestricted_c11};
    let result = analyze_unrestricted_c11(unit, entry, contracts)?;
    let (verdict, summary) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => ("Safe", Some(&certificate.summary)),
        UnrestrictedLegacyResult::Unsafe(summary) => ("Unsafe", Some(summary)),
        UnrestrictedLegacyResult::Unknown { partial, .. } => ("Unknown", partial.as_ref()),
    };
    let diagnostics = summary
        .into_iter()
        .flat_map(|summary| summary.functions.values())
        .flat_map(|function| &function.diagnostics)
        .map(|diagnostic| format!("{:?}", diagnostic.kind))
        .collect();
    let source = if note.is_empty() {
        unit.source.to_owned()
    } else {
        format!("// {note}\n{}", unit.source)
    };
    record_running_case(&source, verdict, diagnostics);
    Ok(result)
}

/// Report a route that admits or refuses a source, rather than deciding a
/// verdict, to the running replay (a no-op elsewhere). An admission is recorded
/// as `Safe` and a refusal as `Unknown` with its reason, so the lock gate asks
/// for a rule citation before a pinned refusal may become an admission.
pub fn record_admission<T, E: std::fmt::Debug>(source: &str, outcome: &Result<T, E>) {
    match outcome {
        Ok(_) => record_running_case(source, "Safe", Vec::new()),
        Err(reason) => record_running_case(source, "Unknown", vec![format!("{reason:?}")]),
    }
}
