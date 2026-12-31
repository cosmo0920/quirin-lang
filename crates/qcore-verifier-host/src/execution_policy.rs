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

//! The configured route by which a caller selects a process execution profile
//! (card `P03-F`, closing P03's "default profile wiring" open item).
//!
//! Before this module, [`ProcessExecutionProfile::LinuxRlimitV1`] and
//! [`ProcessExecutionProfile::LinuxConfinedV1`] were reachable only from Rust:
//! a caller had to build a [`ConfinementPolicy`] value and chain
//! `with_execution_profile`. That left every configured route — the CLI's
//! `--config`/`--plugins` selection, and any audit that loads packages from
//! data — permanently on the historical profile, with no way to say otherwise.
//!
//! **The default does not move.** An absent `execution` block is exactly
//! [`ProcessExecutionProfile::UnenforcedLegacy`], byte-for-byte the historical
//! behavior, and this module's `Default` is that profile with no policy. What
//! it adds is the *ability to write down* a stronger selection, and the
//! fail-closed checks that keep a written selection from being weaker than it
//! reads:
//!
//! * a policy under a profile that enforces none is refused here, before a
//!   provider is even built, as well as at [`ProcessProvider::enforced_limits`];
//! * a confining profile with no policy and no named starting point is refused
//!   here for the same reason it is refused there — a policy nobody wrote is a
//!   policy nobody reviewed;
//! * a relative admitted path is refused, because what it would admit depends
//!   on the reader's working directory rather than on the configuration.
//!
//! Nothing here weakens a refusal: every check this module makes is also made
//! by the provider, and this module only makes them *earlier*, where the
//! configuration author can see them.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::confinement::ConfinementPolicy;
use crate::{ProcessExecutionProfile, ProcessProvider};

/// The configuration schema version this module accepts. A future shape change
/// bumps it and rejects the old one rather than guessing.
pub const EXECUTION_POLICY_VERSION: u16 = 1;

/// Which named filesystem starting point a confining selection begins from.
///
/// There is deliberately no "whatever the host needs" answer: the runtime
/// defaults are a *named* policy a configuration opts into, exactly as
/// [`ConfinementPolicy::linux_runtime_defaults`] is a named value a Rust caller
/// opts into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConfinementBase {
    /// Admit nothing but the package root and the paths named below.
    #[default]
    None,
    /// Begin from [`ConfinementPolicy::linux_runtime_defaults`] — the
    /// interpreter, dynamic loader and shared libraries a dynamically linked
    /// package needs — and add the paths named below.
    LinuxRuntimeDefaults,
}

impl ConfinementBase {
    /// Parses a named confinement base (`none` or `linux-runtime-defaults`),
    /// returning `None` for any unknown spelling.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "none" => Some(Self::None),
            "linux-runtime-defaults" => Some(Self::LinuxRuntimeDefaults),
            _ => None,
        }
    }
}

/// A written execution-profile selection.
///
/// Serialized shape, with every field optional so an absent block and an empty
/// object both mean the historical default:
///
/// ```json
/// {
///   "version": 1,
///   "profile": "linux-confined-v1",
///   "confinement": {
///     "base": "linux-runtime-defaults",
///     "read_only": ["/etc/qcore/policy.d"],
///     "read_write": ["/var/tmp/qcore-scratch"]
///   }
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionPolicy {
    #[serde(default = "default_version")]
    pub version: u16,
    /// The profile every provider this configuration builds runs under.
    #[serde(default)]
    pub profile: ProcessExecutionProfile,
    /// The filesystem reach a confining profile grants. Required by a
    /// confining profile and refused under every other one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confinement: Option<ConfinementSelection>,
}

const fn default_version() -> u16 {
    EXECUTION_POLICY_VERSION
}

impl Default for ExecutionPolicy {
    /// The recorded default: the historical, explicitly labeled unenforcing
    /// profile with no confinement policy.
    fn default() -> Self {
        Self {
            version: EXECUTION_POLICY_VERSION,
            profile: ProcessExecutionProfile::UnenforcedLegacy,
            confinement: None,
        }
    }
}

/// The written form of a [`ConfinementPolicy`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfinementSelection {
    #[serde(default)]
    pub base: ConfinementBase,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_execute: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_only: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub read_write: Vec<String>,
}

impl ConfinementSelection {
    fn policy(&self) -> ConfinementPolicy {
        let mut policy = match self.base {
            ConfinementBase::None => ConfinementPolicy::default(),
            ConfinementBase::LinuxRuntimeDefaults => ConfinementPolicy::linux_runtime_defaults(),
        };
        policy
            .read_execute
            .extend(self.read_execute.iter().cloned());
        policy.read_only.extend(self.read_only.iter().cloned());
        policy.read_write.extend(self.read_write.iter().cloned());
        policy
    }

    fn paths(&self) -> impl Iterator<Item = &String> {
        self.read_execute
            .iter()
            .chain(&self.read_only)
            .chain(&self.read_write)
    }
}

/// Why a written selection cannot be applied. Every variant is a refusal, and
/// none of them has a weaker fallback: a configuration this module rejects
/// builds no provider at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExecutionPolicyError {
    UnsupportedVersion(u16),
    /// An unrecognized execution profile name (fail-closed).
    UnknownProfile(String),
    /// An unrecognized confinement base name (fail-closed).
    UnknownConfinementBase(String),
    /// An attempt to downgrade an admitted external release below the
    /// mandatory `linux-admitted-v1` profile.
    AdmittedDowngrade {
        requested: ProcessExecutionProfile,
    },
    /// A valid execution profile that the current host cannot enforce.
    HostUnsupported(ProcessExecutionProfile),
    /// The admission profile accepts only its own immutable policy.
    FixedAdmissionPolicy,
    /// A confining profile with neither a named base nor an admitted path.
    NoPolicy(ProcessExecutionProfile),
    /// A policy under a profile that installs no confinement.
    PolicyWithoutConfinement(ProcessExecutionProfile),
    /// An admitted path whose meaning depends on the reader's directory.
    RelativePath(String),
    /// The caller required a confining execution profile, but the written
    /// policy selects a profile that enforces no confinement.
    ConfinementRequired(ProcessExecutionProfile),
}

impl fmt::Display for ExecutionPolicyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownProfile(name) => write!(
                formatter,
                "unknown execution profile `{name}`; supported profiles are \
                 `unenforced-legacy`, `linux-rlimit-v1`, `linux-confined-v1`, `linux-admitted-v1`"
            ),
            Self::UnknownConfinementBase(name) => write!(
                formatter,
                "unknown confinement base `{name}`; supported bases are `none`, \
                 `linux-runtime-defaults`"
            ),
            Self::AdmittedDowngrade { requested } => write!(
                formatter,
                "admitted external checker cannot downgrade execution profile to `{requested}`; \
                 mandatory profile is `{}`",
                ProcessExecutionProfile::LinuxAdmittedV1
            ),
            Self::HostUnsupported(profile) => write!(
                formatter,
                "execution profile `{profile}` cannot be enforced on the current host"
            ),
            Self::FixedAdmissionPolicy => formatter
                .write_str("linux-admitted-v1 has a fixed policy and accepts no confinement block"),
            Self::UnsupportedVersion(version) => write!(
                formatter,
                "unsupported execution policy version {version}; this host accepts \
                 {EXECUTION_POLICY_VERSION}"
            ),
            Self::NoPolicy(profile) => write!(
                formatter,
                "execution profile `{profile}` requires an explicit confinement policy; give it a \
                 `confinement` block, because it admits no filesystem path beyond the package root \
                 and has no default"
            ),
            Self::PolicyWithoutConfinement(profile) => write!(
                formatter,
                "execution profile `{profile}` enforces no confinement policy, so the configured \
                 `confinement` block would be a declaration nothing installs; select `{}` instead",
                ProcessExecutionProfile::LinuxConfinedV1
            ),
            Self::RelativePath(path) => write!(
                formatter,
                "admitted path `{path}` is relative, so what it admits would depend on the \
                 reader's working directory rather than on this configuration"
            ),
            Self::ConfinementRequired(profile) => write!(
                formatter,
                "execution profile `{profile}` enforces no confinement, but confined execution \
                 is required; select `{}` or `{}`",
                ProcessExecutionProfile::LinuxConfinedV1,
                ProcessExecutionProfile::LinuxAdmittedV1
            ),
        }
    }
}

impl std::error::Error for ExecutionPolicyError {}

impl ExecutionPolicy {
    /// The historical default, named rather than implied.
    #[must_use]
    pub fn unenforced_legacy() -> Self {
        Self::default()
    }

    /// The Linux rlimit-enforcing profile (`linux-rlimit-v1`).
    #[must_use]
    pub fn linux_rlimit() -> Self {
        Self {
            version: EXECUTION_POLICY_VERSION,
            profile: ProcessExecutionProfile::LinuxRlimitV1,
            confinement: None,
        }
    }

    /// A confining Linux policy starting from
    /// [`ConfinementBase::LinuxRuntimeDefaults`].
    #[must_use]
    pub fn linux_confined_runtime_defaults() -> Self {
        Self {
            version: EXECUTION_POLICY_VERSION,
            profile: ProcessExecutionProfile::LinuxConfinedV1,
            confinement: Some(ConfinementSelection {
                base: ConfinementBase::LinuxRuntimeDefaults,
                ..ConfinementSelection::default()
            }),
        }
    }

    /// The fixed, mandatory admission profile (`linux-admitted-v1`).
    #[must_use]
    pub fn linux_admitted() -> Self {
        Self {
            version: EXECUTION_POLICY_VERSION,
            profile: ProcessExecutionProfile::LinuxAdmittedV1,
            confinement: None,
        }
    }

    /// Whether this selection uses a confining execution profile.
    #[must_use]
    pub const fn is_confining(&self) -> bool {
        self.profile.confines()
    }

    /// Checks the written selection and additionally requires a confining
    /// execution profile (`linux-confined-v1` or `linux-admitted-v1`).
    ///
    /// Fails closed on any non-confining profile (`unenforced-legacy`,
    /// `linux-rlimit-v1`) rather than silently downgrading.
    pub fn validate_confined(&self) -> Result<(), ExecutionPolicyError> {
        self.validate()?;
        if !self.profile.confines() {
            return Err(ExecutionPolicyError::ConfinementRequired(self.profile));
        }
        Ok(())
    }

    /// Checks the written selection without building anything.
    ///
    /// Called by [`Self::apply`] and separately available so a configuration
    /// loader can refuse a bad selection before it opens a package.
    pub fn validate(&self) -> Result<(), ExecutionPolicyError> {
        if self.version != EXECUTION_POLICY_VERSION {
            return Err(ExecutionPolicyError::UnsupportedVersion(self.version));
        }
        if self.profile == ProcessExecutionProfile::LinuxAdmittedV1 {
            return if self.confinement.is_some() {
                Err(ExecutionPolicyError::FixedAdmissionPolicy)
            } else {
                Ok(())
            };
        }
        match (&self.confinement, self.profile.confines()) {
            (None, true) => return Err(ExecutionPolicyError::NoPolicy(self.profile)),
            (Some(_), false) => {
                return Err(ExecutionPolicyError::PolicyWithoutConfinement(self.profile));
            }
            _ => {}
        }
        if let Some(selection) = &self.confinement {
            if selection.base == ConfinementBase::None && selection.paths().next().is_none() {
                return Err(ExecutionPolicyError::NoPolicy(self.profile));
            }
            for path in selection.paths() {
                if !path.starts_with('/') {
                    return Err(ExecutionPolicyError::RelativePath(path.clone()));
                }
            }
        }
        Ok(())
    }

    /// Resolves a checker binding's optional `execution_profile` and
    /// `confinement` fields against the host fallback policy and admission
    /// status (card W45-PLUGIN-EXECUTION-PROFILE).
    ///
    /// Fails closed on:
    /// - any unknown profile name;
    /// - any attempt to downgrade an admitted external release below
    ///   `linux-admitted-v1` or attach custom filesystem grants to it;
    /// - any invalid confinement policy (missing policy on `linux-confined-v1`,
    ///   policy on a non-confining profile, relative paths).
    pub fn resolve_for_binding(
        requested_profile: Option<&str>,
        confinement: Option<ConfinementSelection>,
        fallback: &Self,
        is_admitted: bool,
    ) -> Result<Self, ExecutionPolicyError> {
        if is_admitted {
            if let Some(raw) = requested_profile {
                let parsed = ProcessExecutionProfile::parse(raw)
                    .ok_or_else(|| ExecutionPolicyError::UnknownProfile(raw.to_owned()))?;
                if parsed != ProcessExecutionProfile::LinuxAdmittedV1 {
                    return Err(ExecutionPolicyError::AdmittedDowngrade { requested: parsed });
                }
            }
            if confinement.is_some() {
                return Err(ExecutionPolicyError::FixedAdmissionPolicy);
            }
            return Ok(Self::linux_admitted());
        }

        let resolved = match requested_profile {
            Some(raw) => {
                let parsed = ProcessExecutionProfile::parse(raw)
                    .ok_or_else(|| ExecutionPolicyError::UnknownProfile(raw.to_owned()))?;
                Self {
                    version: EXECUTION_POLICY_VERSION,
                    profile: parsed,
                    confinement,
                }
            }
            None => {
                if let Some(conf) = confinement {
                    Self {
                        version: EXECUTION_POLICY_VERSION,
                        profile: fallback.profile,
                        confinement: Some(conf),
                    }
                } else {
                    fallback.clone()
                }
            }
        };
        resolved.validate()?;
        Ok(resolved)
    }

    /// Applies the written selection to a provider.
    ///
    /// Additive: a default policy returns the provider with the profile it
    /// already had, which is the historical one. Refuses to downgrade a
    /// provider already pinned to `linux-admitted-v1`.
    pub fn apply(
        &self,
        provider: ProcessProvider,
    ) -> Result<ProcessProvider, ExecutionPolicyError> {
        self.validate()?;
        if provider.execution_profile() == ProcessExecutionProfile::LinuxAdmittedV1 {
            if self.profile != ProcessExecutionProfile::LinuxAdmittedV1 {
                return Err(ExecutionPolicyError::AdmittedDowngrade {
                    requested: self.profile,
                });
            }
            if self.confinement.is_some() {
                return Err(ExecutionPolicyError::FixedAdmissionPolicy);
            }
        }
        let provider = provider.with_execution_profile(self.profile);
        Ok(match &self.confinement {
            Some(selection) => provider.with_confinement_policy(selection.policy()),
            None => provider,
        })
    }

    /// The same selection over a package that has not been verified.
    ///
    /// Separate on purpose (card `P01-F3`): applying a policy must not be a way
    /// to turn an [`crate::UnverifiedProvider`] into a registrable one, so this
    /// returns the unverified type it was given.
    pub fn apply_unverified(
        &self,
        provider: crate::UnverifiedProvider,
    ) -> Result<crate::UnverifiedProvider, ExecutionPolicyError> {
        self.validate()?;
        let provider = provider.with_execution_profile(self.profile);
        Ok(match &self.confinement {
            Some(selection) => provider.with_confinement_policy(selection.policy()),
            None => provider,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recorded_default_is_the_historical_unenforcing_profile() {
        let policy = ExecutionPolicy::default();
        assert_eq!(policy.profile, ProcessExecutionProfile::UnenforcedLegacy);
        assert!(policy.confinement.is_none());
        assert!(policy.validate().is_ok());
        // An absent block and an empty object are the same selection, so a
        // configuration that says nothing selects the default explicitly.
        let empty: ExecutionPolicy = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, policy);
    }

    #[test]
    fn a_confining_selection_without_a_policy_is_refused() {
        let policy = ExecutionPolicy {
            profile: ProcessExecutionProfile::LinuxConfinedV1,
            ..ExecutionPolicy::default()
        };
        assert_eq!(
            policy.validate(),
            Err(ExecutionPolicyError::NoPolicy(
                ProcessExecutionProfile::LinuxConfinedV1
            ))
        );
        // An empty block is also no policy: it would admit only the package
        // root, which cannot start a dynamically linked package, and it names
        // nothing a reviewer could have reviewed.
        let empty = ExecutionPolicy {
            profile: ProcessExecutionProfile::LinuxConfinedV1,
            confinement: Some(ConfinementSelection::default()),
            ..ExecutionPolicy::default()
        };
        assert_eq!(
            empty.validate(),
            Err(ExecutionPolicyError::NoPolicy(
                ProcessExecutionProfile::LinuxConfinedV1
            ))
        );
    }

    #[test]
    fn a_policy_under_a_non_confining_profile_is_refused_in_the_other_direction() {
        for profile in [
            ProcessExecutionProfile::UnenforcedLegacy,
            ProcessExecutionProfile::LinuxRlimitV1,
        ] {
            let policy = ExecutionPolicy {
                profile,
                confinement: Some(ConfinementSelection {
                    base: ConfinementBase::LinuxRuntimeDefaults,
                    ..ConfinementSelection::default()
                }),
                ..ExecutionPolicy::default()
            };
            assert_eq!(
                policy.validate(),
                Err(ExecutionPolicyError::PolicyWithoutConfinement(profile))
            );
        }
    }

    #[test]
    fn a_relative_admitted_path_is_refused() {
        let policy = ExecutionPolicy {
            profile: ProcessExecutionProfile::LinuxConfinedV1,
            confinement: Some(ConfinementSelection {
                base: ConfinementBase::LinuxRuntimeDefaults,
                read_write: vec!["scratch".into()],
                ..ConfinementSelection::default()
            }),
            ..ExecutionPolicy::default()
        };
        assert_eq!(
            policy.validate(),
            Err(ExecutionPolicyError::RelativePath("scratch".into()))
        );
    }

    #[test]
    fn an_unsupported_version_is_refused_rather_than_guessed() {
        let policy = ExecutionPolicy {
            version: 2,
            ..ExecutionPolicy::default()
        };
        assert_eq!(
            policy.validate(),
            Err(ExecutionPolicyError::UnsupportedVersion(2))
        );
    }

    #[test]
    fn a_named_base_expands_to_the_same_policy_a_rust_caller_would_build() {
        let selection = ConfinementSelection {
            base: ConfinementBase::LinuxRuntimeDefaults,
            read_write: vec!["/var/tmp/scratch".into()],
            ..ConfinementSelection::default()
        };
        let expected = ConfinementPolicy::linux_runtime_defaults()
            .admitting_read_write("/var/tmp/scratch".to_owned());
        assert_eq!(selection.policy(), expected);
    }

    #[test]
    fn the_written_form_round_trips() {
        let policy = ExecutionPolicy {
            version: 1,
            profile: ProcessExecutionProfile::LinuxConfinedV1,
            confinement: Some(ConfinementSelection {
                base: ConfinementBase::LinuxRuntimeDefaults,
                read_only: vec!["/etc/qcore".into()],
                ..ConfinementSelection::default()
            }),
        };
        let text = serde_json::to_string(&policy).unwrap();
        assert!(text.contains("linux-confined-v1"));
        assert!(text.contains("linux-runtime-defaults"));
        assert_eq!(
            serde_json::from_str::<ExecutionPolicy>(&text).unwrap(),
            policy
        );
        // The default serializes without a confinement key at all, so a
        // configuration that keeps the default keeps its historical bytes.
        let default = serde_json::to_string(&ExecutionPolicy::default()).unwrap();
        assert!(!default.contains("confinement"));
        assert!(default.contains("unenforced-legacy"));
    }

    #[test]
    fn named_confining_policies_validate_and_require_confinement_refuses_non_confining_profiles() {
        let confined = ExecutionPolicy::linux_confined_runtime_defaults();
        assert!(confined.is_confining());
        assert_eq!(confined.profile, ProcessExecutionProfile::LinuxConfinedV1);
        assert!(confined.validate().is_ok());
        assert!(confined.validate_confined().is_ok());

        let admitted = ExecutionPolicy::linux_admitted();
        assert!(admitted.is_confining());
        assert_eq!(admitted.profile, ProcessExecutionProfile::LinuxAdmittedV1);
        assert!(admitted.validate().is_ok());
        assert!(admitted.validate_confined().is_ok());

        for profile in [
            ProcessExecutionProfile::UnenforcedLegacy,
            ProcessExecutionProfile::LinuxRlimitV1,
        ] {
            let policy = ExecutionPolicy {
                profile,
                ..ExecutionPolicy::default()
            };
            assert!(!policy.is_confining());
            assert!(policy.validate().is_ok());
            assert_eq!(
                policy.validate_confined(),
                Err(ExecutionPolicyError::ConfinementRequired(profile))
            );
        }
    }

    #[test]
    fn resolve_for_binding_selects_supported_profiles_and_refuses_unknown_or_downgrade() {
        let default_host = ExecutionPolicy::default();

        // Absent binding profile inherits the host fallback policy.
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(None, None, &default_host, false),
            Ok(ExecutionPolicy::unenforced_legacy())
        );

        // Explicit valid profile selections on non-admitted bindings.
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("unenforced-legacy"),
                None,
                &default_host,
                false
            ),
            Ok(ExecutionPolicy::unenforced_legacy())
        );
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("linux-rlimit-v1"),
                None,
                &default_host,
                false
            ),
            Ok(ExecutionPolicy::linux_rlimit())
        );
        let runtime_conf = ConfinementSelection {
            base: ConfinementBase::LinuxRuntimeDefaults,
            ..ConfinementSelection::default()
        };
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("linux-confined-v1"),
                Some(runtime_conf.clone()),
                &default_host,
                false
            ),
            Ok(ExecutionPolicy::linux_confined_runtime_defaults())
        );
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("linux-admitted-v1"),
                None,
                &default_host,
                false
            ),
            Ok(ExecutionPolicy::linux_admitted())
        );

        // Unknown profile names fail closed for both non-admitted and admitted bindings.
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("linux-super-v99"),
                None,
                &default_host,
                false
            ),
            Err(ExecutionPolicyError::UnknownProfile(
                "linux-super-v99".into()
            ))
        );
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("linux-super-v99"),
                None,
                &default_host,
                true
            ),
            Err(ExecutionPolicyError::UnknownProfile(
                "linux-super-v99".into()
            ))
        );

        // Admitted external releases stay pinned to linux-admitted-v1 and refuse
        // every downgrade and every custom confinement block.
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(None, None, &default_host, true),
            Ok(ExecutionPolicy::linux_admitted())
        );
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("linux-admitted-v1"),
                None,
                &default_host,
                true
            ),
            Ok(ExecutionPolicy::linux_admitted())
        );
        for downgraded in ["unenforced-legacy", "linux-rlimit-v1", "linux-confined-v1"] {
            let expected = ProcessExecutionProfile::parse(downgraded).unwrap();
            assert_eq!(
                ExecutionPolicy::resolve_for_binding(Some(downgraded), None, &default_host, true),
                Err(ExecutionPolicyError::AdmittedDowngrade {
                    requested: expected
                })
            );
        }
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("linux-admitted-v1"),
                Some(runtime_conf.clone()),
                &default_host,
                true
            ),
            Err(ExecutionPolicyError::FixedAdmissionPolicy)
        );
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(None, Some(runtime_conf), &default_host, true),
            Err(ExecutionPolicyError::FixedAdmissionPolicy)
        );

        // Confining profile without confinement fails closed.
        assert_eq!(
            ExecutionPolicy::resolve_for_binding(
                Some("linux-confined-v1"),
                None,
                &default_host,
                false
            ),
            Err(ExecutionPolicyError::NoPolicy(
                ProcessExecutionProfile::LinuxConfinedV1
            ))
        );
    }
}
