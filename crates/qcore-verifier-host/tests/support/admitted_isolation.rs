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

//! Verified packages under the fixed policy for admitted external checkers.
use super::*;

fn checker_manifest() -> PluginManifest {
    PluginManifest {
        trust_class: PluginTrustClass::ThirdParty,
        limits: PluginLimits::default(),
        ..manifest()
    }
}

fn verified(fixture: &Fixture) -> ProcessProvider {
    ProcessProvider::from_package(fixture.package())
        .unwrap()
        .with_admitted_isolation()
}

#[test]
fn admitted_shell_reads_the_package_but_cannot_write_or_downgrade() {
    let fixture = Fixture::new("admitted-shell");
    let request = request();
    fixture.response(&request);
    let frame = fixture.package().join("response.bin");
    let mut octal = String::new();
    for byte in fs::read(&frame).unwrap() {
        use std::fmt::Write;
        write!(&mut octal, "\\{byte:03o}").unwrap();
    }
    fs::write(frame, format!("{octal}\n")).unwrap();
    fixture.script(
        r#"if echo x >ran.marker; then exit 41; fi
IFS= read -r answer < response.bin
printf "$answer""#,
    );
    fixture.install(checker_manifest());
    let provider = verified(&fixture)
        .with_execution_profile(ProcessExecutionProfile::UnenforcedLegacy)
        .with_execution_profile(ProcessExecutionProfile::LinuxRlimitV1);
    assert_eq!(
        provider.execution_profile(),
        ProcessExecutionProfile::LinuxAdmittedV1
    );
    let response = provider
        .verify(&request)
        .expect("read-only package and trusted runtime");
    assert_eq!(response.verdict, ProposedVerdict::Unknown);
    let record = provider.last_execution().unwrap();
    assert_eq!(record.outcome, ProcessOutcome::Completed);
    let limits = record.enforced.as_ref().unwrap();
    let confined = limits.confinement.as_ref().unwrap();
    assert!(confined.landlock_abi >= 3);
    assert!(confined.network_mechanism.contains("seccomp"));
    assert!(limits.unenforced_kinds.is_empty());
    assert!(
        limits
            .rlimits
            .iter()
            .any(|r| r.kind == "max_open_files" && r.hard == 64)
    );
    assert!(!fixture.ran_marker().exists());
}

#[test]
fn admitted_refusals_never_reach_the_checker() {
    let fixture = Fixture::new("admitted-refusal");
    let request = request();
    fixture.response(&request);
    fixture.script(": > ran.marker\nexec /bin/cat response.bin");
    fixture.install(checker_manifest());
    let admission = ProcessExecutionProfile::LinuxAdmittedV1;
    let profile = ExecutionPolicy {
        profile: admission,
        ..Default::default()
    };
    profile.validate().unwrap();
    let extra = ExecutionPolicy {
        confinement: Some(execution_policy::ConfinementSelection::default()),
        ..profile
    };
    assert_eq!(
        extra.validate(),
        Err(ExecutionPolicyError::FixedAdmissionPolicy)
    );
    for provider in [
        verified(&fixture).with_mechanism_availability(MechanismAvailability {
            landlock: MechanismProbe::ForcedUnavailable,
            ..Default::default()
        }),
        verified(&fixture).with_confinement_policy(fixture.policy()),
        ProcessProvider::from_package(fixture.package())
            .unwrap()
            .with_confinement_policy(fixture.policy())
            .with_admitted_isolation(),
    ] {
        let provider = Arc::new(provider);
        let mut registry = VerifierRegistry::default();
        registry.register(provider.clone()).unwrap();
        let result = registry.verify(&request);
        assert_eq!(result.verdict, ProposedVerdict::Unknown);
        assert_eq!(result.diagnostics[0].code, "QP006");
        let record = provider.last_execution().unwrap();
        assert_eq!(record.profile, admission);
        assert_eq!(record.outcome, ProcessOutcome::RefusedByProfile);
        assert!(record.enforced.is_none());
        assert!(!fixture.ran_marker().exists());
    }
    // Same verified package under the historical profile, confirming that
    // the marker would actually appear if the profile were downgraded.
    ProcessProvider::from_package(fixture.package())
        .unwrap()
        .verify(&request)
        .unwrap();
    assert!(fixture.ran_marker().exists());
}

#[test]
fn admitted_profile_refuses_unbounded_or_unverified_packages() {
    let fixture = Fixture::new("admitted-limits");
    fixture.script(": > ran.marker\nexit 0");
    let mut excessive = checker_manifest();
    excessive.limits.timeout_ms = u64::MAX;
    fixture.install(excessive);
    let provider = verified(&fixture);
    assert!(provider.verify(&request()).is_err());
    let record = provider.last_execution().unwrap();
    assert_eq!(record.outcome, ProcessOutcome::RefusedByProfile);
    assert!(record.detail.contains("maximum deadline"));
    assert!(record.enforced.is_none());
    assert!(!fixture.ran_marker().exists());
    let unverified = UnverifiedProvider::new(checker_manifest(), fixture.package())
        .unwrap()
        .with_execution_profile(ProcessExecutionProfile::LinuxAdmittedV1);
    assert!(
        unverified
            .enforced_limits()
            .unwrap_err()
            .to_string()
            .contains("verified package")
    );
}

#[test]
fn admitted_failed_exec_never_reports_planned_enforcement() {
    let fixture = Fixture::new("admitted-no-exec");
    fixture.script(": > ran.marker");
    fixture.install(checker_manifest());
    fs::set_permissions(
        fixture.package().join("provider.sh"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    let provider = verified(&fixture);
    assert!(matches!(
        provider.verify(&request()),
        Err(ProviderFailure::Spawn(_))
    ));
    let record = provider.last_execution().unwrap();
    assert_eq!(record.outcome, ProcessOutcome::SpawnFailed);
    assert!(record.enforced.is_none() && record.quota_observed.is_none());
    assert!(!fixture.ran_marker().exists());
}

#[test]
fn admitted_native_checker_denies_external_resources_and_inherited_descriptors() {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    let fixture = Fixture::new("admitted-native");
    let request = request();
    fixture.response(&request);
    let secret = fs::File::open(fixture.outside().join("secret.txt")).unwrap();
    // A harmless read handle intentionally lacking CLOEXEC, above the
    // admitted descriptor ceiling. A lower RLIMIT_NOFILE by itself does
    // not close it. No shared descriptor flag is changed by this test.
    // SAFETY: fcntl duplicates a live fd. Only the resulting handle is owned.
    let fd = unsafe { libc::fcntl(secret.as_raw_fd(), libc::F_DUPFD, 100) };
    assert!(fd >= 100);
    // SAFETY: fcntl returned a newly allocated descriptor.
    let inherited = unsafe { OwnedFd::from_raw_fd(fd) };
    let source = fixture.root.join("checker.rs");
    fs::write(
        &source,
        include_str!("isolated_checker.rs").replace("INHERITED_TEST_FD", &fd.to_string()),
    )
    .unwrap();
    let binary = fixture.package().join("provider.sh");
    let build = std::process::Command::new("rustc")
        .args(["--edition", "2024"])
        .arg(source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    fixture.install(checker_manifest());
    let provider = verified(&fixture);
    let result = provider.verify(&request);
    let record = provider.last_execution().unwrap();
    assert!(result.is_ok(), "{result:?}, {record:?}");
    assert_eq!(record.outcome, ProcessOutcome::Completed);
    assert!(!fixture.ran_marker().exists());
    assert!(!fixture.outside().join("write").exists());
    drop(inherited);

    std::os::unix::fs::symlink(
        fixture.outside().join("secret.txt"),
        fixture.package().join("alias"),
    )
    .unwrap();
    assert!(provider.verify(&request).is_err());
    let refused = provider.last_execution().unwrap();
    assert_eq!(refused.outcome, ProcessOutcome::RefusedByProfile);
    assert!(refused.enforced.is_none());
}
