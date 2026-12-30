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

//! These tests build the host without the compiler, audit driver or any
//! first-party package. They pin the extracted trust boundary independently.
use qcore_verifier_host::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

// Only `write_executable` is used here (`support/process_fixture.rs`).
#[cfg(unix)]
#[allow(dead_code)]
#[path = "support/process_fixture.rs"]
mod process_fixture;

fn request() -> VerificationRequest {
    VerificationRequest {
        protocol_version: 1,
        evidence_version: 1,
        request_id: "request".into(),
        plugin_id: PluginId::new("example.echo").unwrap(),
        capability: VerifierCapability::ResourceContracts,
        target: TargetProfile {
            library: "example".into(),
            revision: "source".into(),
            profile: "default".into(),
            dialect: "qcore".into(),
            platform: "generic".into(),
            backend: "native".into(),
        },
        unit: UnitIdentity {
            source_digest: "a".repeat(64),
            build_digest: "b".repeat(64),
            translation_unit: "unit.qcore".into(),
        },
        facts: vec![],
        assumptions: BTreeMap::new(),
    }
}
fn manifest() -> PluginManifest {
    PluginManifest {
        plugin_id: PluginId::new("example.echo").unwrap(),
        package_version: "0.1.0".into(),
        protocol_versions: BTreeSet::from([1]),
        evidence_versions: BTreeSet::from([1]),
        entrypoint: PluginEntrypoint::BuiltIn,
        package_digest: "builtin:example.echo".into(),
        targets: vec![SupportedTarget {
            library: "example".into(),
            revisions: BTreeSet::from(["source".into()]),
            profiles: BTreeSet::from(["default".into()]),
            dialects: BTreeSet::from(["qcore".into()]),
            platforms: BTreeSet::from(["generic".into()]),
            backends: BTreeSet::from(["native".into()]),
        }],
        capabilities: BTreeSet::from([VerifierCapability::ResourceContracts]),
        required_foreign_summaries: BTreeSet::new(),
        required_observation_hooks: BTreeSet::new(),
        filesystem_inputs: BTreeSet::new(),
        network_access: false,
        limits: PluginLimits::default(),
        trust_class: PluginTrustClass::FirstParty,
        certificate_checker: "example.untrusted_claims".into(),
        lean_theorem_family: "QCore.VerifierPlugin".into(),
    }
}
struct Echo(PluginManifest);
impl VerifierProvider for Echo {
    fn manifest(&self) -> &PluginManifest {
        &self.0
    }
    fn verify(
        &self,
        request: &VerificationRequest,
    ) -> Result<VerificationResponse, ProviderFailure> {
        Ok(VerificationResponse {
            protocol_version: request.protocol_version,
            request_id: request.request_id.clone(),
            plugin_id: request.plugin_id.clone(),
            verdict: ProposedVerdict::Safe,
            diagnostics: vec![],
            evidence: Some(ProposedEvidence {
                evidence_version: request.evidence_version,
                unit: request.unit.clone(),
                capability: request.capability,
                claims: request
                    .facts
                    .iter()
                    .map(|fact| EvidenceClaim {
                        fact_id: fact.fact_id.clone(),
                        subject: fact.subject.clone(),
                        predicate: fact.predicate,
                        holds: fact.holds,
                    })
                    .collect(),
                coverage: request
                    .facts
                    .iter()
                    .map(|fact| fact.fact_id.clone())
                    .collect(),
                assumptions_used: request.assumptions.clone(),
                reproducibility: Reproducibility {
                    provider_version: self.0.package_version.clone(),
                    package_digest: self.0.package_digest.clone(),
                    deterministic: true,
                },
            }),
        })
    }
}

#[test]
fn zero_provider_registry_is_independent_and_fail_closed() {
    let registry = VerifierRegistry::default();
    assert!(registry.manifests().is_empty());
    let outcome = registry.verify(&request());
    assert_eq!(outcome.verdict, ProposedVerdict::Unknown);
    assert_eq!(outcome.diagnostics[0].code, "QP002");
    assert!(outcome.certificate.is_none());
    let program = qcore_frontend::frontend::parse_source_program("verify scope check { plugin example.echo profile default capabilities { resource_contracts }; } fn main() -> unit { return; }").unwrap();
    assert!(registry.resolve_source_scopes(&program).is_err());
}

#[test]
fn standalone_host_refuses_v1_assertions_with_empty_and_nonempty_coverage() {
    let mut registry = VerifierRegistry::default();
    registry.register(Arc::new(Echo(manifest()))).unwrap();
    for facts in [
        vec![],
        vec![NormalizedFact {
            fact_id: "claim".into(),
            subject: "resource".into(),
            predicate: FactPredicate::ResourceBalanced,
            holds: true,
        }],
    ] {
        let mut request = request();
        request.facts = facts;
        let outcome = registry.verify(&request);
        assert_eq!(outcome.verdict, ProposedVerdict::Unknown);
        assert!(outcome.certificate.is_none());
        assert_eq!(outcome.diagnostics[0].code, "QP009");
    }
}

#[cfg(unix)]
fn create_fifo(path: &std::path::Path) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: `c_path` is a valid NUL-terminated C string; `mkfifo` only reads
    // the pointer for the duration of the syscall.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) };
    assert_eq!(
        rc,
        0,
        "mkfifo({}): {}",
        path.display(),
        std::io::Error::last_os_error()
    );
}

#[cfg(unix)]
#[test]
fn closed_input_does_not_mask_descendant_timeout_or_accept_a_partial_request() {
    use std::{
        fs,
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };
    let package = std::env::temp_dir().join(format!(
        "qcore-host-closed-input-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&package).unwrap();
    let script = package.join("provider.sh");
    let mut manifest = manifest();
    manifest.entrypoint = PluginEntrypoint::Executable {
        path: "provider.sh".into(),
    };
    manifest.package_digest = "a".repeat(64);
    manifest.limits.timeout_ms = 40;
    let mut request = request();
    // Larger than Linux's and macOS's maximum dynamically grown pipe capacity:
    // closing input necessarily interrupts transmission, even if the parent
    // gets the first scheduler time slice.
    request.request_id = "x".repeat(8 * 1024 * 1024);
    manifest.limits.output_bytes = 16 * 1024 * 1024;
    let write_script = |body: &str| {
        process_fixture::write_executable(&script, format!("#!/bin/sh\n{body}\n").as_bytes());
    };
    // The descendant outlives the declared budget by construction; the bound
    // below is derived from these two declared figures, never from a fixed
    // wall-clock constant (card `VERIFIER-HOST-EARLY-ARM-OVERLOAD`).
    //
    // Synchronize the direct child with its background descendant via a FIFO
    // handshake so the direct child exits 0 only after the descendant has
    // started and written its started marker. Under heavy CPU load the 40 ms
    // deadline can fire before the shell finishes starting the descendant and
    // exiting; such a run is demonstrably vacuous (`exit_code.is_none()` while
    // the full budget elapsed without the descendant finishing) and is retried
    // up to a bounded limit rather than silently accepted as a passing
    // exercise of the arm (card `VERIFIER-HOST-EARLY-ARM-VACUOUS-UNDER-LOAD`).
    let budget_ms = manifest.limits.timeout_ms;
    let descendant_ms: u64 = 300;
    assert!(budget_ms < descendant_ms);
    const MAX_EARLY_ARM_ATTEMPTS: usize = 16;
    let mut vacuous_retries: usize = 0;
    let mut exercised = None;
    for attempt in 0..MAX_EARLY_ARM_ATTEMPTS {
        let ready_fifo_name = format!("descendant-{attempt}.ready.fifo");
        let started_name = format!("descendant-{attempt}.started");
        let marker_name = format!("descendant-{attempt}.marker");
        let ready_fifo = package.join(&ready_fifo_name);
        let started_marker = package.join(&started_name);
        let descendant_marker = package.join(&marker_name);
        create_fifo(&ready_fifo);
        write_script(&format!(
            "exec 0<&-\n\
             (: > {started_name}; : > {ready_fifo_name}; /bin/sleep {}.{:03}; : > {marker_name}) &\n\
             : < {ready_fifo_name}\n\
             exit 0",
            descendant_ms / 1000,
            descendant_ms % 1000
        ));
        let provider = UnverifiedProvider::new(manifest.clone(), &package).unwrap();
        let start = Instant::now();
        let result = provider.verify(&request);
        let observed = start.elapsed();
        let record = provider.last_execution().unwrap();
        // Causal, so load cannot move it: the descendant writes its marker
        // before it exits, so a host that waited for the descendant anywhere
        // before returning finds the marker already present.
        assert!(
            !descendant_marker.exists(),
            "attempt {attempt} (vacuous_retries={vacuous_retries}): descendant finished before verify returned: result={result:?}, record={record:?}"
        );
        // An early deadline is never a load-induced vacuous run; fail
        // immediately rather than retrying.
        assert!(
            budget_ms <= record.wall_time_ms,
            "attempt {attempt} (vacuous_retries={vacuous_retries}): budget {budget_ms} ms, record {} ms, observed {observed:?}, result={result:?}",
            record.wall_time_ms
        );
        let descendant_started = started_marker.exists();
        let direct_child_exited_zero = record.exit_code == Some(0);
        if !direct_child_exited_zero || !descendant_started {
            // Demonstrably vacuous: the deadline beat the shell before the
            // direct child could start the descendant, finish the FIFO
            // handshake, and exit 0. Only a timeout or deadline-time broken
            // pipe with no direct-child exit qualifies; any other outcome fails
            // immediately.
            assert!(
                record.exit_code.is_none()
                    && matches!(
                        result,
                        Err(ProviderFailure::Timeout) | Err(ProviderFailure::RequestUnconsumed(_))
                    ),
                "attempt {attempt} (vacuous_retries={vacuous_retries}): non-vacuous mismatch: result={result:?}, record={record:?}, descendant_started={descendant_started}"
            );
            vacuous_retries += 1;
            continue;
        }
        exercised = Some((result, observed, record, descendant_marker));
        break;
    }
    let (result, observed, record, descendant_marker) = exercised.unwrap_or_else(|| {
        panic!(
            "early arm remained vacuous across all {MAX_EARLY_ARM_ATTEMPTS} attempts (vacuous_retries={vacuous_retries}): descendant never started and handed off before the {budget_ms} ms deadline"
        )
    });
    assert_eq!(
        result,
        Err(ProviderFailure::Timeout),
        "exercised after {vacuous_retries} vacuous retries: record={record:?}"
    );
    // The declared budget governs the host's execution record, which starts
    // after the request is encoded. Encoding the 8 MiB request is host work
    // outside the budget and, unoptimised, dominates `observed` under load:
    // a fixed one-second guard over `observed` failed at load ~100 while this
    // record stayed at the budget (report
    // `docs/reports/fq-84-verifier-host-early-arm-overload/`). The deadline
    // fired no earlier than the budget, the record fits inside the caller's
    // own observation, and the execution ended before the descendant could.
    assert_eq!(record.outcome, ProcessOutcome::WallClockTimeout);
    assert_eq!(record.exit_code, Some(0));
    assert!(
        budget_ms <= record.wall_time_ms
            && u128::from(record.wall_time_ms) <= observed.as_millis()
            && record.wall_time_ms < descendant_ms,
        "budget {budget_ms} ms, record {} ms, observed {observed:?}, descendant {descendant_ms} ms, vacuous_retries {vacuous_retries}",
        record.wall_time_ms
    );
    std::thread::sleep(Duration::from_millis(descendant_ms + 50));
    assert!(
        !descendant_marker.exists(),
        "descendant survived timeout and wrote marker (vacuous_retries={vacuous_retries})"
    );

    write_script("exec 0<&-\n/bin/sleep 0.3\n: > live.marker");
    // Allow the shell to execute the close even on a slower macOS scheduler;
    // it stays alive beyond this deadline, so Timeout would still be wrong.
    manifest.limits.timeout_ms = 100;
    let provider = UnverifiedProvider::new(manifest.clone(), &package).unwrap();
    let result = provider.verify(&request);
    // On Linux the host holds no read end while it writes, so the closed input
    // breaks the pipe and the refusal names the unconsumed request (card
    // `HOST-UNREAD-REQUEST-ACCEPTANCE-BY-SCHEDULING`; `Io` before it). Other
    // Unix hosts keep a read end from the spawn as their consumption probe, so
    // the pipe cannot break there and a provider alive at its deadline is a
    // timeout. Both refuse.
    #[cfg(target_os = "linux")]
    assert!(
        matches!(result, Err(ProviderFailure::RequestUnconsumed(_))),
        "{result:?}"
    );
    #[cfg(not(target_os = "linux"))]
    assert_eq!(result, Err(ProviderFailure::Timeout));
    std::thread::sleep(Duration::from_millis(350));
    assert!(!package.join("live.marker").exists());

    // The oversized request forces a broken pipe even when the host writes
    // first. Once all pipes close, a failed exit must take precedence over
    // that transport symptom, including stderr detail and signal exits.
    manifest.limits.timeout_ms = 1000;
    for (body, code, signal) in [
        ("exec 0<&-\nexit 6", Some(6), None),
        ("exec 0<&-\necho denied >&2\nexit 6", Some(6), None),
        ("exec 0<&-\nkill -TERM $$", None, Some(15)),
    ] {
        write_script(body);
        let provider = UnverifiedProvider::new(manifest.clone(), &package).unwrap();
        let failure = provider.verify(&request).unwrap_err();
        let record = provider.last_execution().unwrap();
        assert_eq!(record.outcome, ProcessOutcome::Terminated, "{failure}");
        assert_eq!(record.exit_code, code);
        assert_eq!(record.signal, signal);
        if body.contains("denied") {
            assert!(failure.to_string().contains("denied"), "{failure}");
        }
    }

    // Even a valid response cannot erase the host's incomplete-request state.
    let response = VerificationResponse {
        protocol_version: request.protocol_version,
        request_id: request.request_id.clone(),
        plugin_id: request.plugin_id.clone(),
        verdict: ProposedVerdict::Unknown,
        evidence: None,
        diagnostics: vec![],
    };
    fs::write(
        package.join("response.bin"),
        encode_protocol_frame(&response, manifest.limits.output_bytes).unwrap(),
    )
    .unwrap();
    write_script("exec 0<&-\n/bin/cat response.bin");
    manifest.limits.timeout_ms = 1000;
    let provider = UnverifiedProvider::new(manifest.clone(), &package).unwrap();
    let result = provider.verify(&request);
    assert!(
        matches!(result, Err(ProviderFailure::RequestUnconsumed(_))),
        "{result:?}"
    );
    assert_eq!(
        provider.last_execution().unwrap().outcome,
        ProcessOutcome::RequestUnconsumed
    );
    // The same large response succeeds when the provider consumes the whole
    // request. This also pins active-pipe progress within the unchanged budget.
    write_script("/bin/cat > /dev/null\n/bin/cat response.bin");
    let provider = UnverifiedProvider::new(manifest, &package).unwrap();
    assert_eq!(provider.verify(&request), Ok(response));
    fs::remove_dir_all(package).unwrap();
}
