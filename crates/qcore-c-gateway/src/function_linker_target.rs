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

//! Card **`FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET`** and derived
//! link-resolution prerequisite (**`CLIW2`**).
//!
//! Provides:
//! 1. [`LinkerTargetProfile`]: a canonical, fail-closed target ABI/layout
//!    identity (`triple`, `data_layout_sha256`, `pointer_width_bits`,
//!    `long_width_bits`, `abi_tag`) with deterministic [`LinkerTargetProfile::target_sha256`]
//!    fingerprinting and cross-unit unification via [`unify_unit_targets`].
//! 2. [`DerivedLinkResolutionRecord`] and [`verify_derived_link_resolution`]:
//!    fail-closed parsing and verification of `quirin-link-resolution/1`
//!    derived link-resolution payloads against a unified [`LinkerTargetProfile`],
//!    converting verified strong global definitions into an
//!    [`ExternalLinkPremise`].

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::function_linker::ExternalLinkPremise;

/// Canonical schema identifier for derived link-resolution payloads.
pub const DERIVED_LINK_RESOLUTION_SCHEMA: &str = "quirin-link-resolution/1";

/// Domain separator prefixed to canonical bytes when hashing a
/// [`LinkerTargetProfile`] in [`LinkerTargetProfile::target_sha256`].
const TARGET_PROFILE_HASH_DOMAIN: &[u8] = b"qcore-linker-target-profile/1\0";

/// Canonical target ABI and layout identity for a translation unit or linked
/// component.
///
/// Two translation units may only be linked together when every field of their
/// [`LinkerTargetProfile`] matches exactly.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LinkerTargetProfile {
    /// Target triple (e.g. `"x86_64-unknown-linux-gnu"`,
    /// `"x86_64-pc-windows-msvc"`).
    pub triple: String,
    /// SHA-256 hex digest of the compiler/target data layout specification.
    pub data_layout_sha256: String,
    /// Pointer width in bits (must be `32` or `64`).
    pub pointer_width_bits: u16,
    /// C `long` width in bits (must be `32` or `64`; distinguishes LP64 from
    /// LLP64).
    pub long_width_bits: u16,
    /// Canonical ABI tag (e.g. `"lp64"`, `"llp64"`, `"ilp32"`).
    pub abi_tag: String,
}

impl LinkerTargetProfile {
    /// Compute the deterministic, domain-separated SHA-256 hex fingerprint of
    /// this target profile using [`qcore_schemas::sha256_hex`].
    pub fn target_sha256(&self) -> String {
        let mut canonical = Vec::new();
        canonical.extend_from_slice(TARGET_PROFILE_HASH_DOMAIN);
        write_len_prefixed(&mut canonical, self.triple.as_bytes());
        write_len_prefixed(&mut canonical, self.data_layout_sha256.as_bytes());
        canonical.extend_from_slice(&self.pointer_width_bits.to_le_bytes());
        canonical.extend_from_slice(&self.long_width_bits.to_le_bytes());
        write_len_prefixed(&mut canonical, self.abi_tag.as_bytes());
        qcore_schemas::sha256_hex(&canonical)
    }

    /// Fail-closed validation of all target profile fields.
    ///
    /// Refuses empty `triple`, empty `data_layout_sha256`, invalid
    /// `pointer_width_bits` or `long_width_bits` (must be `32` or `64`), or
    /// empty `abi_tag`.
    pub fn validate(&self) -> Result<(), TargetRefusal> {
        if self.triple.trim().is_empty() {
            return Err(TargetRefusal::EmptyTriple);
        }
        if self.data_layout_sha256.trim().is_empty() {
            return Err(TargetRefusal::EmptyDataLayoutSha256);
        }
        if !matches!(self.pointer_width_bits, 32 | 64) {
            return Err(TargetRefusal::InvalidPointerWidth {
                bits: self.pointer_width_bits,
            });
        }
        if !matches!(self.long_width_bits, 32 | 64) {
            return Err(TargetRefusal::InvalidLongWidth {
                bits: self.long_width_bits,
            });
        }
        if self.abi_tag.trim().is_empty() {
            return Err(TargetRefusal::EmptyAbiTag);
        }
        Ok(())
    }
}

fn write_len_prefixed(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    buf.extend_from_slice(bytes);
}

/// Fail-closed refusal produced by [`LinkerTargetProfile::validate`] or
/// [`unify_unit_targets`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum TargetRefusal {
    /// No translation units were supplied for target unification.
    NoUnits,
    /// A translation unit lacked a [`LinkerTargetProfile`].
    MissingTarget { unit_label: String },
    /// Target triple was empty or whitespace-only.
    EmptyTriple,
    /// Target data-layout SHA-256 digest was empty or whitespace-only.
    EmptyDataLayoutSha256,
    /// Pointer width was not `32` or `64`.
    InvalidPointerWidth { bits: u16 },
    /// C `long` width was not `32` or `64`.
    InvalidLongWidth { bits: u16 },
    /// Target ABI tag was empty or whitespace-only.
    EmptyAbiTag,
    /// Two translation units disagreed on one or more target profile fields.
    TargetMismatch {
        expected_unit: String,
        actual_unit: String,
        detail: String,
    },
}

impl fmt::Display for TargetRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoUnits => write!(f, "no translation units supplied for target unification"),
            Self::MissingTarget { unit_label } => {
                write!(f, "unit `{unit_label}` is missing a linker target profile")
            }
            Self::EmptyTriple => write!(f, "linker target profile has an empty target triple"),
            Self::EmptyDataLayoutSha256 => {
                write!(
                    f,
                    "linker target profile has an empty data_layout_sha256 digest"
                )
            }
            Self::InvalidPointerWidth { bits } => {
                write!(
                    f,
                    "linker target profile has unsupported pointer_width_bits `{bits}` (expected 32 or 64)"
                )
            }
            Self::InvalidLongWidth { bits } => {
                write!(
                    f,
                    "linker target profile has unsupported long_width_bits `{bits}` (expected 32 or 64)"
                )
            }
            Self::EmptyAbiTag => write!(f, "linker target profile has an empty abi_tag"),
            Self::TargetMismatch {
                expected_unit,
                actual_unit,
                detail,
            } => write!(
                f,
                "linker target mismatch between `{expected_unit}` and `{actual_unit}`: {detail}"
            ),
        }
    }
}

impl std::error::Error for TargetRefusal {}

/// Unify the [`LinkerTargetProfile`] across all supplied translation units.
///
/// Strictly fail-closed:
/// - Returns [`TargetRefusal::NoUnits`] if `units` is empty.
/// - Returns [`TargetRefusal::MissingTarget`] if any unit has `None`.
/// - Validates every unit's profile via [`LinkerTargetProfile::validate`].
/// - Returns [`TargetRefusal::TargetMismatch`] if any two units disagree on
///   `triple`, `data_layout_sha256`, `pointer_width_bits`, `long_width_bits`,
///   or `abi_tag`.
pub fn unify_unit_targets(
    units: &[(String, Option<LinkerTargetProfile>)],
) -> Result<LinkerTargetProfile, TargetRefusal> {
    let Some((first_unit, first_target_opt)) = units.first() else {
        return Err(TargetRefusal::NoUnits);
    };
    let Some(expected) = first_target_opt else {
        return Err(TargetRefusal::MissingTarget {
            unit_label: first_unit.clone(),
        });
    };
    expected.validate()?;

    for (unit_label, target_opt) in &units[1..] {
        let Some(actual) = target_opt else {
            return Err(TargetRefusal::MissingTarget {
                unit_label: unit_label.clone(),
            });
        };
        actual.validate()?;

        let mut diffs = Vec::new();
        if expected.triple != actual.triple {
            diffs.push(format!(
                "triple `{}` != `{}`",
                expected.triple, actual.triple
            ));
        }
        if expected.data_layout_sha256 != actual.data_layout_sha256 {
            diffs.push(format!(
                "data_layout_sha256 `{}` != `{}`",
                expected.data_layout_sha256, actual.data_layout_sha256
            ));
        }
        if expected.pointer_width_bits != actual.pointer_width_bits {
            diffs.push(format!(
                "pointer_width_bits {} != {}",
                expected.pointer_width_bits, actual.pointer_width_bits
            ));
        }
        if expected.long_width_bits != actual.long_width_bits {
            diffs.push(format!(
                "long_width_bits {} != {}",
                expected.long_width_bits, actual.long_width_bits
            ));
        }
        if expected.abi_tag != actual.abi_tag {
            diffs.push(format!(
                "abi_tag `{}` != `{}`",
                expected.abi_tag, actual.abi_tag
            ));
        }
        if !diffs.is_empty() {
            return Err(TargetRefusal::TargetMismatch {
                expected_unit: first_unit.clone(),
                actual_unit: unit_label.clone(),
                detail: diffs.join("; "),
            });
        }
    }

    Ok(expected.clone())
}

/// Linker symbol binding reported by a `quirin-link-resolution/1` record.
///
/// Only [`DerivedSymbolBinding::Global`] is admitted for cross-unit resolution;
/// local, weak, common, and interposed bindings are refused fail-closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DerivedSymbolBinding {
    Global,
    Local,
    Weak,
    Common,
    Interposed,
}

impl fmt::Display for DerivedSymbolBinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Global => "global",
            Self::Local => "local",
            Self::Weak => "weak",
            Self::Common => "common",
            Self::Interposed => "interposed",
        };
        write!(f, "{text}")
    }
}

/// Linker symbol visibility reported by a `quirin-link-resolution/1` record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DerivedSymbolVisibility {
    Default,
    Hidden,
    Protected,
    Internal,
}

impl fmt::Display for DerivedSymbolVisibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Default => "default",
            Self::Hidden => "hidden",
            Self::Protected => "protected",
            Self::Internal => "internal",
        };
        write!(f, "{text}")
    }
}

/// One resolved symbol definition entry inside a
/// [`DerivedLinkResolutionRecord`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DerivedSymbolResolution {
    /// Unqualified C symbol name.
    pub symbol: String,
    /// Translation unit label defining `symbol`.
    pub defining_unit: String,
    /// Linker binding of the chosen definition.
    pub binding: DerivedSymbolBinding,
    /// Linker visibility of the chosen definition.
    pub visibility: DerivedSymbolVisibility,
    /// Canonical [`LinkerTargetProfile::target_sha256`] of the defining object.
    pub target_sha256: String,
    /// `true` when the symbol is subject to dynamic interposition / relocation.
    #[serde(default)]
    pub interposed: bool,
    /// `true` when the symbol belongs to a runtime-opened plugin (`dlopen` /
    /// shared-object open set).
    #[serde(default)]
    pub runtime_plugin: bool,
}

/// Parsed `quirin-link-resolution/1` payload describing symbol definitions
/// resolved by a linked executable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DerivedLinkResolutionRecord {
    /// Schema identifier; must equal [`DERIVED_LINK_RESOLUTION_SCHEMA`]
    /// (`"quirin-link-resolution/1"`).
    pub schema: String,
    /// SHA-256 hex digest of the linked executable image (must be non-empty).
    pub executable_sha256: String,
    /// Optional record-level target profile fingerprint; when present it must
    /// match the unified [`LinkerTargetProfile::target_sha256`].
    #[serde(default)]
    pub target_sha256: Option<String>,
    /// `true` when the linked image opens runtime plugins (`dlopen` / shared
    /// objects), which keeps the symbol set open and is refused fail-closed.
    #[serde(default)]
    pub has_runtime_plugins: bool,
    /// Resolved symbol entries (kept as a `Vec` so duplicate definitions are
    /// never silently collapsed during JSON deserialization).
    pub symbols: Vec<DerivedSymbolResolution>,
}

/// Fail-closed refusal produced when parsing or verifying a
/// `quirin-link-resolution/1` payload.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DerivedLinkRefusal {
    /// JSON parsing failed.
    InvalidJson { detail: String },
    /// The unified [`LinkerTargetProfile`] supplied for verification is invalid.
    InvalidTarget(TargetRefusal),
    /// Payload `schema` does not equal [`DERIVED_LINK_RESOLUTION_SCHEMA`].
    UnsupportedSchema { found: String },
    /// Payload `executable_sha256` is empty or whitespace-only.
    MissingExecutableDigest,
    /// A required symbol or defining-unit field was empty.
    EmptyField { field: String, symbol: String },
    /// Record-level or per-symbol `target_sha256` disagreed with the unified
    /// [`LinkerTargetProfile::target_sha256`].
    TargetDigestMismatch {
        symbol: Option<String>,
        expected: String,
        actual: String,
    },
    /// A symbol was defined more than once in the link-resolution record.
    DuplicateSymbol {
        symbol: String,
        first_unit: String,
        second_unit: String,
    },
    /// A symbol had a non-global, weak, common, or interposed binding.
    UnsupportedBinding {
        symbol: String,
        binding: DerivedSymbolBinding,
    },
    /// A symbol had an unsupported visibility class.
    UnsupportedVisibility {
        symbol: String,
        visibility: DerivedSymbolVisibility,
    },
    /// The linked executable or symbol entry involves runtime-open plugins
    /// (`dlopen` / shared objects).
    RuntimeOpenPlugins { symbol: Option<String> },
}

impl fmt::Display for DerivedLinkRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson { detail } => {
                write!(f, "invalid quirin-link-resolution/1 JSON: {detail}")
            }
            Self::InvalidTarget(refusal) => {
                write!(f, "invalid unified linker target profile: {refusal}")
            }
            Self::UnsupportedSchema { found } => write!(
                f,
                "unsupported link-resolution schema `{found}` (expected `{DERIVED_LINK_RESOLUTION_SCHEMA}`)"
            ),
            Self::MissingExecutableDigest => {
                write!(f, "link-resolution record is missing executable_sha256")
            }
            Self::EmptyField { field, symbol } => {
                write!(
                    f,
                    "link-resolution entry for `{symbol}` has empty required field `{field}`"
                )
            }
            Self::TargetDigestMismatch {
                symbol: Some(sym),
                expected,
                actual,
            } => write!(
                f,
                "target digest mismatch for symbol `{sym}`: expected `{expected}`, found `{actual}`"
            ),
            Self::TargetDigestMismatch {
                symbol: None,
                expected,
                actual,
            } => write!(
                f,
                "record-level target digest mismatch: expected `{expected}`, found `{actual}`"
            ),
            Self::DuplicateSymbol {
                symbol,
                first_unit,
                second_unit,
            } => write!(
                f,
                "duplicate symbol definition `{symbol}` in `{first_unit}` and `{second_unit}`"
            ),
            Self::UnsupportedBinding { symbol, binding } => write!(
                f,
                "refused symbol `{symbol}` with unsupported binding `{binding}` (only strong `global` is admitted)"
            ),
            Self::UnsupportedVisibility { symbol, visibility } => write!(
                f,
                "refused symbol `{symbol}` with unsupported visibility `{visibility}`"
            ),
            Self::RuntimeOpenPlugins { symbol: Some(sym) } => write!(
                f,
                "refused symbol `{sym}` from runtime-open plugin (dlopen / shared object)"
            ),
            Self::RuntimeOpenPlugins { symbol: None } => write!(
                f,
                "refused link-resolution record with runtime-open plugins (dlopen / shared objects)"
            ),
        }
    }
}

impl std::error::Error for DerivedLinkRefusal {}

/// Parse a `quirin-link-resolution/1` JSON payload into a
/// [`DerivedLinkResolutionRecord`].
pub fn parse_derived_link_resolution_json(
    json: &str,
) -> Result<DerivedLinkResolutionRecord, DerivedLinkRefusal> {
    serde_json::from_str(json).map_err(|err| DerivedLinkRefusal::InvalidJson {
        detail: err.to_string(),
    })
}

/// Verify a parsed [`DerivedLinkResolutionRecord`] against the unified
/// [`LinkerTargetProfile`] and convert verified symbol entries into an
/// [`ExternalLinkPremise`].
///
/// Strictly fail-closed:
/// - Refuses invalid `unified_target`.
/// - Refuses any schema other than [`DERIVED_LINK_RESOLUTION_SCHEMA`].
/// - Refuses missing/empty `executable_sha256`.
/// - Refuses runtime-open plugins (`has_runtime_plugins` or per-symbol
///   `runtime_plugin`).
/// - Refuses record-level or per-symbol `target_sha256` mismatch against
///   `unified_target.target_sha256()`.
/// - Refuses duplicate symbol definitions.
/// - Refuses weak, common, local, or interposed definitions.
/// - Refuses unsupported visibility (admits `Default` and `Hidden` only).
pub fn verify_derived_link_resolution(
    record: &DerivedLinkResolutionRecord,
    unified_target: &LinkerTargetProfile,
) -> Result<ExternalLinkPremise, DerivedLinkRefusal> {
    unified_target
        .validate()
        .map_err(DerivedLinkRefusal::InvalidTarget)?;

    if record.schema != DERIVED_LINK_RESOLUTION_SCHEMA {
        return Err(DerivedLinkRefusal::UnsupportedSchema {
            found: record.schema.clone(),
        });
    }

    if record.executable_sha256.trim().is_empty() {
        return Err(DerivedLinkRefusal::MissingExecutableDigest);
    }

    if record.has_runtime_plugins {
        return Err(DerivedLinkRefusal::RuntimeOpenPlugins { symbol: None });
    }

    let expected_target_sha256 = unified_target.target_sha256();
    if let Some(record_target) = &record.target_sha256
        && record_target != &expected_target_sha256
    {
        return Err(DerivedLinkRefusal::TargetDigestMismatch {
            symbol: None,
            expected: expected_target_sha256,
            actual: record_target.clone(),
        });
    }

    let mut homes: BTreeMap<String, String> = BTreeMap::new();
    for entry in &record.symbols {
        if entry.symbol.trim().is_empty() {
            return Err(DerivedLinkRefusal::EmptyField {
                field: "symbol".to_owned(),
                symbol: entry.symbol.clone(),
            });
        }
        if entry.defining_unit.trim().is_empty() {
            return Err(DerivedLinkRefusal::EmptyField {
                field: "defining_unit".to_owned(),
                symbol: entry.symbol.clone(),
            });
        }
        if entry.runtime_plugin {
            return Err(DerivedLinkRefusal::RuntimeOpenPlugins {
                symbol: Some(entry.symbol.clone()),
            });
        }
        if entry.interposed || entry.binding == DerivedSymbolBinding::Interposed {
            return Err(DerivedLinkRefusal::UnsupportedBinding {
                symbol: entry.symbol.clone(),
                binding: DerivedSymbolBinding::Interposed,
            });
        }
        if entry.binding != DerivedSymbolBinding::Global {
            return Err(DerivedLinkRefusal::UnsupportedBinding {
                symbol: entry.symbol.clone(),
                binding: entry.binding,
            });
        }
        if !matches!(
            entry.visibility,
            DerivedSymbolVisibility::Default | DerivedSymbolVisibility::Hidden
        ) {
            return Err(DerivedLinkRefusal::UnsupportedVisibility {
                symbol: entry.symbol.clone(),
                visibility: entry.visibility,
            });
        }
        if entry.target_sha256 != expected_target_sha256 {
            return Err(DerivedLinkRefusal::TargetDigestMismatch {
                symbol: Some(entry.symbol.clone()),
                expected: expected_target_sha256,
                actual: entry.target_sha256.clone(),
            });
        }
        if let Some(first_unit) = homes.get(&entry.symbol) {
            return Err(DerivedLinkRefusal::DuplicateSymbol {
                symbol: entry.symbol.clone(),
                first_unit: first_unit.clone(),
                second_unit: entry.defining_unit.clone(),
            });
        }
        homes.insert(entry.symbol.clone(), entry.defining_unit.clone());
    }

    Ok(ExternalLinkPremise {
        premise: format!(
            "derived:{}:exe={}:target={}",
            DERIVED_LINK_RESOLUTION_SCHEMA, record.executable_sha256, expected_target_sha256,
        ),
        homes,
    })
}

/// Parse and verify a `quirin-link-resolution/1` JSON payload in one step.
pub fn verify_derived_link_resolution_json(
    json: &str,
    unified_target: &LinkerTargetProfile,
) -> Result<ExternalLinkPremise, DerivedLinkRefusal> {
    let record = parse_derived_link_resolution_json(json)?;
    verify_derived_link_resolution(&record, unified_target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lp64_linux_target() -> LinkerTargetProfile {
        LinkerTargetProfile {
            triple: "x86_64-unknown-linux-gnu".to_owned(),
            data_layout_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
                .to_owned(),
            pointer_width_bits: 64,
            long_width_bits: 64,
            abi_tag: "lp64".to_owned(),
        }
    }

    fn llp64_windows_target() -> LinkerTargetProfile {
        LinkerTargetProfile {
            triple: "x86_64-pc-windows-msvc".to_owned(),
            data_layout_sha256: "a1b2c3d4e5f60718293a4b5c6d7e8f90123456789abcdef0123456789abcdef0"
                .to_owned(),
            pointer_width_bits: 64,
            long_width_bits: 32,
            abi_tag: "llp64".to_owned(),
        }
    }

    fn sample_symbol(
        symbol: &str,
        defining_unit: &str,
        target: &LinkerTargetProfile,
    ) -> DerivedSymbolResolution {
        DerivedSymbolResolution {
            symbol: symbol.to_owned(),
            defining_unit: defining_unit.to_owned(),
            binding: DerivedSymbolBinding::Global,
            visibility: DerivedSymbolVisibility::Default,
            target_sha256: target.target_sha256(),
            interposed: false,
            runtime_plugin: false,
        }
    }

    fn sample_record(target: &LinkerTargetProfile) -> DerivedLinkResolutionRecord {
        DerivedLinkResolutionRecord {
            schema: DERIVED_LINK_RESOLUTION_SCHEMA.to_owned(),
            executable_sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                .to_owned(),
            target_sha256: Some(target.target_sha256()),
            has_runtime_plugins: false,
            symbols: vec![
                sample_symbol("flb_sds_create_len", "src/flb_sds.c", target),
                sample_symbol("flb_chunk_destroy", "src/flb_input_chunk.c", target),
            ],
        }
    }

    #[test]
    fn valid_lp64_and_llp64_profiles_have_distinct_digests() {
        let lp64 = lp64_linux_target();
        let llp64 = llp64_windows_target();

        assert_eq!(lp64.validate(), Ok(()));
        assert_eq!(llp64.validate(), Ok(()));

        let lp64_digest = lp64.target_sha256();
        let llp64_digest = llp64.target_sha256();
        assert_eq!(lp64_digest.len(), 64);
        assert_eq!(llp64_digest.len(), 64);
        assert_ne!(lp64_digest, llp64_digest);
        assert_eq!(lp64_digest, lp64.target_sha256());
    }

    #[test]
    fn unify_unit_targets_succeeds_for_identical_units() {
        let lp64 = lp64_linux_target();
        let units = vec![
            ("src/flb_sds.c".to_owned(), Some(lp64.clone())),
            ("src/flb_http_client.c".to_owned(), Some(lp64.clone())),
        ];

        let unified = unify_unit_targets(&units).expect("identical targets should unify");
        assert_eq!(unified, lp64);
    }

    #[test]
    fn refuses_empty_units_and_missing_target() {
        assert_eq!(unify_unit_targets(&[]), Err(TargetRefusal::NoUnits));

        let lp64 = lp64_linux_target();
        let missing_second = vec![
            ("src/a.c".to_owned(), Some(lp64)),
            ("src/b.c".to_owned(), None),
        ];
        assert_eq!(
            unify_unit_targets(&missing_second),
            Err(TargetRefusal::MissingTarget {
                unit_label: "src/b.c".to_owned(),
            })
        );
    }

    #[test]
    fn refuses_empty_triple_empty_layout_invalid_bit_widths_and_empty_abi() {
        let mut empty_triple = lp64_linux_target();
        empty_triple.triple = "   ".to_owned();
        assert_eq!(empty_triple.validate(), Err(TargetRefusal::EmptyTriple));

        let mut empty_layout = lp64_linux_target();
        empty_layout.data_layout_sha256.clear();
        assert_eq!(
            empty_layout.validate(),
            Err(TargetRefusal::EmptyDataLayoutSha256)
        );

        let mut bad_ptr = lp64_linux_target();
        bad_ptr.pointer_width_bits = 16;
        assert_eq!(
            bad_ptr.validate(),
            Err(TargetRefusal::InvalidPointerWidth { bits: 16 })
        );

        let mut bad_long = lp64_linux_target();
        bad_long.long_width_bits = 128;
        assert_eq!(
            bad_long.validate(),
            Err(TargetRefusal::InvalidLongWidth { bits: 128 })
        );

        let mut empty_abi = lp64_linux_target();
        empty_abi.abi_tag = String::new();
        assert_eq!(empty_abi.validate(), Err(TargetRefusal::EmptyAbiTag));
    }

    #[test]
    fn refuses_lp64_vs_llp64_target_mismatch() {
        let units = vec![
            ("src/linux_unit.c".to_owned(), Some(lp64_linux_target())),
            (
                "src/windows_unit.c".to_owned(),
                Some(llp64_windows_target()),
            ),
        ];

        let err = unify_unit_targets(&units).expect_err("LP64 vs LLP64 must be refused");
        match err {
            TargetRefusal::TargetMismatch {
                expected_unit,
                actual_unit,
                detail,
            } => {
                assert_eq!(expected_unit, "src/linux_unit.c");
                assert_eq!(actual_unit, "src/windows_unit.c");
                assert!(detail.contains("long_width_bits 64 != 32"));
                assert!(detail.contains("abi_tag `lp64` != `llp64`"));
            }
            other => panic!("expected TargetMismatch, got {other:?}"),
        }
    }

    #[test]
    fn refuses_data_layout_mismatch_even_with_same_triple() {
        let lp64 = lp64_linux_target();
        let mut altered_layout = lp64.clone();
        altered_layout.data_layout_sha256 =
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff".to_owned();

        let units = vec![
            ("src/a.c".to_owned(), Some(lp64)),
            ("src/b.c".to_owned(), Some(altered_layout)),
        ];
        let err = unify_unit_targets(&units).expect_err("data layout mismatch must be refused");
        match err {
            TargetRefusal::TargetMismatch { detail, .. } => {
                assert!(detail.contains("data_layout_sha256"));
            }
            other => panic!("expected TargetMismatch, got {other:?}"),
        }
    }

    #[test]
    fn verifies_valid_derived_link_resolution_json_into_external_link_premise() {
        let target = lp64_linux_target();
        let record = sample_record(&target);
        let json = serde_json::to_string(&record).expect("serialize record");

        let premise = verify_derived_link_resolution_json(&json, &target)
            .expect("valid derived link resolution must succeed");

        assert_eq!(
            premise.home_for("flb_sds_create_len"),
            Some("src/flb_sds.c")
        );
        assert_eq!(
            premise.home_for("flb_chunk_destroy"),
            Some("src/flb_input_chunk.c")
        );
        assert_eq!(premise.home_for("unknown_symbol"), None);
        assert!(premise.premise.contains(DERIVED_LINK_RESOLUTION_SCHEMA));
        assert!(premise.premise.contains(&record.executable_sha256));
        assert!(premise.premise.contains(&target.target_sha256()));
    }

    #[test]
    fn refuses_wrong_schema_version() {
        let target = lp64_linux_target();
        let mut record = sample_record(&target);
        record.schema = "quirin-link-resolution/2".to_owned();

        assert_eq!(
            verify_derived_link_resolution(&record, &target),
            Err(DerivedLinkRefusal::UnsupportedSchema {
                found: "quirin-link-resolution/2".to_owned(),
            })
        );
    }

    #[test]
    fn refuses_missing_executable_digest() {
        let target = lp64_linux_target();
        let mut record = sample_record(&target);
        record.executable_sha256 = "   ".to_owned();

        assert_eq!(
            verify_derived_link_resolution(&record, &target),
            Err(DerivedLinkRefusal::MissingExecutableDigest)
        );
    }

    #[test]
    fn refuses_duplicate_symbol_definitions() {
        let target = lp64_linux_target();
        let mut record = sample_record(&target);
        record.symbols.push(sample_symbol(
            "flb_sds_create_len",
            "src/flb_sds_alt.c",
            &target,
        ));

        assert_eq!(
            verify_derived_link_resolution(&record, &target),
            Err(DerivedLinkRefusal::DuplicateSymbol {
                symbol: "flb_sds_create_len".to_owned(),
                first_unit: "src/flb_sds.c".to_owned(),
                second_unit: "src/flb_sds_alt.c".to_owned(),
            })
        );
    }

    #[test]
    fn refuses_weak_common_local_and_interposed_bindings() {
        let target = lp64_linux_target();

        for bad_binding in [
            DerivedSymbolBinding::Weak,
            DerivedSymbolBinding::Common,
            DerivedSymbolBinding::Local,
            DerivedSymbolBinding::Interposed,
        ] {
            let mut record = sample_record(&target);
            record.symbols[0].binding = bad_binding;
            assert_eq!(
                verify_derived_link_resolution(&record, &target),
                Err(DerivedLinkRefusal::UnsupportedBinding {
                    symbol: "flb_sds_create_len".to_owned(),
                    binding: bad_binding,
                })
            );
        }

        let mut interposed_flag = sample_record(&target);
        interposed_flag.symbols[0].interposed = true;
        assert_eq!(
            verify_derived_link_resolution(&interposed_flag, &target),
            Err(DerivedLinkRefusal::UnsupportedBinding {
                symbol: "flb_sds_create_len".to_owned(),
                binding: DerivedSymbolBinding::Interposed,
            })
        );
    }

    #[test]
    fn refuses_target_digest_mismatch_at_record_and_symbol_level() {
        let lp64 = lp64_linux_target();
        let llp64 = llp64_windows_target();

        let mut bad_record_target = sample_record(&lp64);
        bad_record_target.target_sha256 = Some(llp64.target_sha256());
        assert_eq!(
            verify_derived_link_resolution(&bad_record_target, &lp64),
            Err(DerivedLinkRefusal::TargetDigestMismatch {
                symbol: None,
                expected: lp64.target_sha256(),
                actual: llp64.target_sha256(),
            })
        );

        let mut bad_symbol_target = sample_record(&lp64);
        bad_symbol_target.symbols[1].target_sha256 = llp64.target_sha256();
        assert_eq!(
            verify_derived_link_resolution(&bad_symbol_target, &lp64),
            Err(DerivedLinkRefusal::TargetDigestMismatch {
                symbol: Some("flb_chunk_destroy".to_owned()),
                expected: lp64.target_sha256(),
                actual: llp64.target_sha256(),
            })
        );
    }

    #[test]
    fn refuses_runtime_open_plugins_at_record_and_symbol_level() {
        let target = lp64_linux_target();

        let mut record_plugins = sample_record(&target);
        record_plugins.has_runtime_plugins = true;
        assert_eq!(
            verify_derived_link_resolution(&record_plugins, &target),
            Err(DerivedLinkRefusal::RuntimeOpenPlugins { symbol: None })
        );

        let mut symbol_plugin = sample_record(&target);
        symbol_plugin.symbols[0].runtime_plugin = true;
        assert_eq!(
            verify_derived_link_resolution(&symbol_plugin, &target),
            Err(DerivedLinkRefusal::RuntimeOpenPlugins {
                symbol: Some("flb_sds_create_len".to_owned()),
            })
        );
    }

    #[test]
    fn round_trips_with_postcard_and_serde_json() {
        let target = lp64_linux_target();
        let record = sample_record(&target);

        let target_json = serde_json::to_string(&target).expect("target json encode");
        let target_from_json: LinkerTargetProfile =
            serde_json::from_str(&target_json).expect("target json decode");
        assert_eq!(target_from_json, target);

        let target_postcard = postcard::to_allocvec(&target).expect("target postcard encode");
        let target_from_postcard: LinkerTargetProfile =
            postcard::from_bytes(&target_postcard).expect("target postcard decode");
        assert_eq!(target_from_postcard, target);

        let record_json = serde_json::to_string(&record).expect("record json encode");
        let record_from_json: DerivedLinkResolutionRecord =
            serde_json::from_str(&record_json).expect("record json decode");
        assert_eq!(record_from_json, record);

        let record_postcard = postcard::to_allocvec(&record).expect("record postcard encode");
        let record_from_postcard: DerivedLinkResolutionRecord =
            postcard::from_bytes(&record_postcard).expect("record postcard decode");
        assert_eq!(record_from_postcard, record);
    }
}
