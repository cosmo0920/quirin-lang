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

//! Card **FFL3 (`LINKER-LINK-STANDING`)** — rule 40 per-caller link-standing
//! verification for `--function-linker` cross-unit summary imports.
//!
//! When `--function-linker` imports a callee summary from another translation
//! unit, matching a C symbol name across translation units is never sufficient
//! (rule 40 / `ExternalLinkPremise`). Every cross-unit summary import must
//! satisfy all of the following fail-closed standing conditions:
//!
//! 1. **Explicit link premise:** The caller's target symbol is explicitly
//!    premised to a home translation unit (`home_unit`), and that home unit
//!    exports standing metadata for that exact symbol and unit label.
//! 2. **External linkage:** The definition in the home unit has external
//!    linkage (`external_linkage == true`). A `static` (internal-linkage)
//!    definition can never satisfy a cross-unit call.
//! 3. **Compile configuration agreement:** The caller unit and home unit share
//!    the same non-empty compile configuration identity (`config_id`).
//! 4. **Complete, compatible C function signatures:** Both the caller's
//!    in-scope declaration (`declared_signature`) and the home unit's
//!    definition (`defined_signature`) carry complete canonical C signatures,
//!    and those signatures agree on return type, parameter arity, parameter
//!    types (modulo C11 6.7.6.3p15 top-level parameter qualifier adjustment
//!    and canonical whitespace), and variadic status.
//!
//! Card **FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET** adds, from rule 40 and
//! for every edge ([`check_linked_call`]):
//!
//! 5. **Binding:** the definition is a plain strong definition of its own name
//!    with default visibility (rule 40 conditions (6) and (7)).
//! 6. **One definition:** no other unit of the link defines the name with
//!    external linkage (condition (8)).
//! 7. **Record layouts:** each tagged record the signature names has one
//!    layout where both units complete it (condition (15)).
//! 8. **One target:** the caller's and the home's unit have the same target.
//!    This one holds even where the other conditions are not enforced, because
//!    the home's summary was inferred under its own target's declarations.
//!
//! Any missing premise, internal linkage, configuration mismatch, missing
//! signature, or signature mismatch refuses the cross-unit import fail-closed.
//! All metadata types derive `Serialize` and `Deserialize` so they embed
//! directly inside binary `.qc` `UnitFragmentManifest` frames.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

/// Verified rule 40 standing derived from a `quirin-link-resolution/1`
/// artifact for one function-linker run (card `LINKER-LINK-STANDING`).
///
/// When present in [`crate::function_linker::LinkContext`], cross-unit calls
/// are governed by rule 40's executable-level conditions in addition to
/// Clang's per-unit type/layout/linkage checks:
/// - Run-level verification (`artifact_verified` / `artifact_refusal`):
///   compile-database digest (when applicable) and every bound file digest
///   (executable, link command, map, driver, linker, and every linked input).
/// - Per-unit linked & reproduced standing (`linked_units`): the unit labels
///   whose compile configuration is linked into the executable and reproduced
///   byte-for-byte by its own command (rule 40 conditions (3) and (11)).
/// - Per-symbol executable standing (`admitted_homes` and `symbol_refusals`):
///   for each symbol, either the admitted home unit label (rule 40 conditions
///   (4)-(13): executable image, defined in executable, strong global function,
///   default visibility, unique definition across ALL linked objects including
///   unextracted units, zero dynamic relocations, artifact link facts agree,
///   home linked & reproduced, unique route key) or the exact refusal reason.
///
/// Because a verified `quirin-link-resolution/1` artifact proves that one
/// executable links both the caller and home units, harmless macro
/// differences (e.g. `-DFLB_CORE=1` in core vs plugin) do not fail
/// `config_id` equality when both units are linked into that executable;
/// equal known targets, external strong binding, Clang signatures, and record
/// layouts remain strictly enforced fail-closed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DerivedLinkStanding {
    /// SHA-256 of the `quirin-link-resolution/1` artifact bytes.
    pub artifact_sha256: String,
    /// `true` iff rule 40 run-level checks (database digest when applicable,
    /// and every bound file digest) succeeded.
    pub artifact_verified: bool,
    /// When `!artifact_verified`, the exact run-level refusal reason.
    pub artifact_refusal: Option<String>,
    /// Unit labels whose compile configuration is linked into the executable
    /// and reproduced (`linked: true && reproduction == "equal"`).
    pub linked_units: BTreeSet<String>,
    /// Symbols admitted by rule 40 conditions (4)-(13), mapping
    /// `symbol -> home_unit_label`.
    pub admitted_homes: BTreeMap<String, String>,
    /// Symbols refused by rule 40 conditions (4)-(13), mapping
    /// `symbol -> refusal_reason`.
    pub symbol_refusals: BTreeMap<String, String>,
}

impl DerivedLinkStanding {
    /// Deterministic SHA-256 digest of this standing payload for cache keys.
    pub fn digest(&self) -> Result<String, String> {
        postcard::to_allocvec(self)
            .map(|bytes| qcore_schemas::sha256_hex(&bytes))
            .map_err(|e| format!("derived_standing digest encode: {e}"))
    }
}

/// How one unit lays out a tagged record that a signature names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RecordLayout {
    /// The unit does not complete the record, so it cannot read its members.
    Incomplete,
    /// SHA-256 of Clang's canonical layout.
    Complete(String),
    /// The unit lays the name out more than once, differently.
    Ambiguous,
}

/// Canonical C function signature carried in `.qc` unit manifests for rule 40
/// cross-unit link-standing checks.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FragmentCallSignature {
    /// Desugared C return type spelling (e.g. `"int"`, `"void *"`).
    pub return_type: String,
    /// Desugared C parameter type spellings in declaration order.
    pub param_types: Vec<String>,
    /// Whether the prototype accepts trailing variadic arguments (`...`).
    pub variadic: bool,
    /// The prototype's other attributes as Clang states them (calling
    /// convention and the like).
    pub attributes: String,
    /// Every tagged record the signature names, by tag.
    pub records: BTreeMap<String, RecordLayout>,
}

impl FragmentCallSignature {
    /// Construct a new [`FragmentCallSignature`] with canonical whitespace and
    /// C11 6.7.6.3p15 top-level parameter qualifier normalization applied.
    pub fn canonical(
        return_type: impl AsRef<str>,
        param_types: impl IntoIterator<Item = impl AsRef<str>>,
        variadic: bool,
    ) -> Self {
        Self {
            return_type: normalize_type_spelling(return_type.as_ref()),
            param_types: param_types
                .into_iter()
                .map(|param| normalize_param_type(param.as_ref()))
                .collect(),
            variadic,
            attributes: String::new(),
            records: BTreeMap::new(),
        }
    }

    /// Return a canonically normalized copy of this signature.
    ///
    /// Whitespace is normalized on both return and parameter types, and
    /// top-level `const`/`volatile`/`restrict` qualifiers are stripped from
    /// parameter types per C11 6.7.6.3p15 while preserving all pointee
    /// qualifiers and return-type qualifiers.
    pub fn normalized(&self) -> Self {
        Self {
            return_type: normalize_type_spelling(&self.return_type),
            param_types: self
                .param_types
                .iter()
                .map(|param| normalize_param_type(param))
                .collect(),
            variadic: self.variadic,
            attributes: self.attributes.clone(),
            records: self.records.clone(),
        }
    }

    /// The first record whose layout differs from `other`'s, or that either
    /// side lays out more than once. A record only one side completes is
    /// opaque to the other, which cannot read its members (rule 40).
    fn differing_record<'a>(&'a self, other: &'a Self) -> Option<&'a str> {
        self.records
            .iter()
            .chain(&other.records)
            .find(
                |(name, _)| match (self.records.get(*name), other.records.get(*name)) {
                    (Some(RecordLayout::Complete(left)), Some(RecordLayout::Complete(right))) => {
                        left != right
                    }
                    (Some(RecordLayout::Ambiguous), _) | (_, Some(RecordLayout::Ambiguous)) => true,
                    (Some(_), Some(_)) => false,
                    (None, _) | (_, None) => true,
                },
            )
            .map(|(name, _)| name.as_str())
    }

    /// Equal types, record layouts aside.
    fn same_type(&self, other: &Self) -> bool {
        let (left, right) = (self.normalized(), other.normalized());
        left.return_type == right.return_type
            && left.param_types == right.param_types
            && left.variadic == right.variadic
            && left.attributes == right.attributes
    }

    /// Returns `true` iff the return type and every listed parameter type are
    /// non-empty after trimming whitespace.
    pub fn is_complete(&self) -> bool {
        !self.return_type.trim().is_empty()
            && self
                .param_types
                .iter()
                .all(|param| !param.trim().is_empty())
    }
}

impl fmt::Display for FragmentCallSignature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (", self.return_type)?;
        if self.param_types.is_empty() && !self.variadic {
            write!(f, "void")?;
        } else {
            for (index, param) in self.param_types.iter().enumerate() {
                if index > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{param}")?;
            }
            if self.variadic {
                if !self.param_types.is_empty() {
                    write!(f, ", ")?;
                }
                write!(f, "...")?;
            }
        }
        write!(f, ")")
    }
}

/// Caller-side expectation for one cross-unit callee recorded in a translation
/// unit's manifest.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CallerLinkExpectation {
    /// Unqualified C symbol name called by the caller unit.
    pub callee: String,
    /// Caller's in-scope declared C function signature for `callee`, if known.
    pub declared_signature: Option<FragmentCallSignature>,
    /// Compile configuration identity of the caller translation unit.
    pub config_id: String,
}

/// Home-unit export standing for one defined function recorded in a
/// translation unit's manifest.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CalleeExportStanding {
    /// Unqualified C symbol name defined in `unit_label`.
    pub symbol: String,
    /// Stable label of the translation unit defining `symbol`.
    pub unit_label: String,
    /// Compile configuration identity of the defining translation unit.
    pub config_id: String,
    /// `true` iff the definition has external linkage (not `static`).
    pub external_linkage: bool,
    /// Why the symbol is not a plain strong definition of its own name (weak,
    /// inline, renamed, hidden, ...); `None` when Clang shows no such reason.
    pub binding: Option<String>,
    /// Defining unit's C function signature for `symbol`, if known.
    pub defined_signature: Option<FragmentCallSignature>,
}

/// Which side(s) lacked a complete C function signature during link-standing
/// verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SignatureSide {
    Caller,
    Callee,
    Both,
}

impl fmt::Display for SignatureSide {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Caller => write!(f, "caller"),
            Self::Callee => write!(f, "callee"),
            Self::Both => write!(f, "caller and callee"),
        }
    }
}

/// Fail-closed verdict for importing a cross-unit callee summary into a caller
/// translation unit under rule 40.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LinkStandingVerdict {
    /// All rule 40 link-standing conditions are satisfied; cross-unit summary
    /// import is admitted.
    Admitted,
    /// No explicit `ExternalLinkPremise` binds `callee` to a matching home-unit
    /// export for `caller_unit`.
    RefusedUnpremised { callee: String, caller_unit: String },
    /// The premised home unit defines `callee` with internal (`static`) linkage.
    RefusedInternalLinkage { callee: String, home_unit: String },
    /// Caller and home translation units were compiled under different (or
    /// missing) compile configurations.
    RefusedConfigMismatch {
        callee: String,
        caller_config: String,
        home_config: String,
    },
    /// Either the caller declaration, the home definition, or both lacked a
    /// complete C function signature.
    RefusedMissingSignature { callee: String, side: SignatureSide },
    /// The caller's declared signature and the home unit's defined signature
    /// disagree.
    RefusedSignatureMismatch {
        callee: String,
        declared: FragmentCallSignature,
        defined: FragmentCallSignature,
    },
    /// The home's symbol is not a plain strong definition of its own name.
    RefusedBinding {
        callee: String,
        home_unit: String,
        binding: String,
    },
    /// Another unit also defines `callee` with external linkage.
    RefusedDuplicateDefinition { callee: String, units: Vec<String> },
    /// The two units were analysed for different targets, or one's is unknown.
    RefusedTargetMismatch {
        callee: String,
        caller_target: Option<String>,
        home_target: Option<String>,
    },
    /// Equal types that name a record the two units lay out differently.
    RefusedRecordLayout { callee: String, record: String },
    /// Rule 40 derived link-resolution standing failed (unverified artifact
    /// digest, unlinked/unreproduced caller or home, dynamic relocation,
    /// unextracted duplicate definition, or refused symbol facts).
    RefusedDerivedStanding { callee: String, reason: String },
}

impl LinkStandingVerdict {
    /// Returns `true` iff cross-unit summary import is admitted.
    pub fn is_admitted(&self) -> bool {
        matches!(self, Self::Admitted)
    }

    /// The function a refusal is about.
    pub fn callee(&self) -> Option<&str> {
        match self {
            Self::Admitted => None,
            Self::RefusedUnpremised { callee, .. }
            | Self::RefusedInternalLinkage { callee, .. }
            | Self::RefusedConfigMismatch { callee, .. }
            | Self::RefusedMissingSignature { callee, .. }
            | Self::RefusedSignatureMismatch { callee, .. }
            | Self::RefusedBinding { callee, .. }
            | Self::RefusedDuplicateDefinition { callee, .. }
            | Self::RefusedTargetMismatch { callee, .. }
            | Self::RefusedRecordLayout { callee, .. }
            | Self::RefusedDerivedStanding { callee, .. } => Some(callee),
        }
    }

    /// Returns a human-readable refusal reason for non-admitted verdicts.
    pub fn refusal_reason(&self) -> Option<String> {
        match self {
            Self::Admitted => None,
            Self::RefusedUnpremised {
                callee,
                caller_unit,
            } => Some(format!(
                "cross-unit call `{callee}` from `{caller_unit}` lacks an explicit matching home-unit link premise"
            )),
            Self::RefusedInternalLinkage { callee, home_unit } => Some(format!(
                "cross-unit call `{callee}` targets internal-linkage (`static`) definition in `{home_unit}`"
            )),
            Self::RefusedConfigMismatch {
                callee,
                caller_config,
                home_config,
            } => Some(format!(
                "cross-unit call `{callee}` compile configuration mismatch: caller `{caller_config}` != home `{home_config}`"
            )),
            Self::RefusedMissingSignature { callee, side } => Some(format!(
                "cross-unit call `{callee}` cannot verify C function type: missing {side} signature"
            )),
            Self::RefusedSignatureMismatch {
                callee,
                declared,
                defined,
            } => Some(format!(
                "cross-unit call `{callee}` signature mismatch: caller declared `{declared}` != home defined `{defined}`"
            )),
            Self::RefusedBinding {
                callee,
                home_unit,
                binding,
            } => Some(format!(
                "cross-unit call `{callee}`: `{home_unit}` gives it no plain strong definition ({binding})"
            )),
            Self::RefusedDuplicateDefinition { callee, units } => Some(format!(
                "cross-unit call `{callee}` has more than one external definition: {}",
                units.join(", ")
            )),
            Self::RefusedTargetMismatch {
                callee,
                caller_target,
                home_target,
            } => {
                let spelled = |target: &Option<String>| {
                    target.clone().unwrap_or_else(|| "unknown".to_owned())
                };
                Some(format!(
                    "cross-unit call `{callee}` target mismatch: caller `{}` != home `{}`",
                    spelled(caller_target),
                    spelled(home_target)
                ))
            }
            Self::RefusedRecordLayout { callee, record } => Some(format!(
                "cross-unit call `{callee}`: `{record}` has no one layout in the two units"
            )),
            Self::RefusedDerivedStanding { callee, reason } => Some(format!(
                "cross-unit call `{callee}` refused by derived link-resolution standing: {reason}"
            )),
        }
    }
}

impl fmt::Display for LinkStandingVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.refusal_reason() {
            None => write!(f, "admitted"),
            Some(reason) => write!(f, "{reason}"),
        }
    }
}

/// Verify rule 40 per-caller link standing for importing a cross-unit callee
/// summary from `home_unit` into `caller_unit`.
///
/// Strictly fail-closed: returns [`LinkStandingVerdict::Admitted`] **only**
/// when:
/// - `expectation.callee` is non-empty,
/// - `home_unit` is `Some(home)` with a non-empty home unit label,
/// - `export` is `Some(export)` whose `unit_label == home` and
///   `symbol == expectation.callee`,
/// - `export.external_linkage` is `true`,
/// - `expectation.config_id` and `export.config_id` are non-empty and equal,
/// - both `expectation.declared_signature` and `export.defined_signature` are
///   `Some` and complete, and
/// - their canonically normalized [`FragmentCallSignature`]s are equal.
pub fn check_cross_unit_link_standing(
    caller_unit: &str,
    expectation: &CallerLinkExpectation,
    home_unit: Option<&str>,
    export: Option<&CalleeExportStanding>,
) -> LinkStandingVerdict {
    check_cross_unit_link_standing_inner(caller_unit, expectation, home_unit, export, true)
}

fn check_cross_unit_link_standing_inner(
    caller_unit: &str,
    expectation: &CallerLinkExpectation,
    home_unit: Option<&str>,
    export: Option<&CalleeExportStanding>,
    require_equal_config: bool,
) -> LinkStandingVerdict {
    let callee = expectation.callee.as_str();
    let Some(premised_home) = home_unit.filter(|unit| !unit.is_empty()) else {
        return LinkStandingVerdict::RefusedUnpremised {
            callee: expectation.callee.clone(),
            caller_unit: caller_unit.to_string(),
        };
    };

    if callee.is_empty() {
        return LinkStandingVerdict::RefusedUnpremised {
            callee: expectation.callee.clone(),
            caller_unit: caller_unit.to_string(),
        };
    }

    let Some(export) = export else {
        return LinkStandingVerdict::RefusedUnpremised {
            callee: expectation.callee.clone(),
            caller_unit: caller_unit.to_string(),
        };
    };

    if export.unit_label != premised_home || export.symbol != callee {
        return LinkStandingVerdict::RefusedUnpremised {
            callee: expectation.callee.clone(),
            caller_unit: caller_unit.to_string(),
        };
    }

    if !export.external_linkage {
        return LinkStandingVerdict::RefusedInternalLinkage {
            callee: expectation.callee.clone(),
            home_unit: premised_home.to_string(),
        };
    }

    if let Some(binding) = &export.binding {
        return LinkStandingVerdict::RefusedBinding {
            callee: expectation.callee.clone(),
            home_unit: premised_home.to_string(),
            binding: binding.clone(),
        };
    }

    if require_equal_config
        && (expectation.config_id.is_empty()
            || export.config_id.is_empty()
            || expectation.config_id != export.config_id)
    {
        return LinkStandingVerdict::RefusedConfigMismatch {
            callee: expectation.callee.clone(),
            caller_config: expectation.config_id.clone(),
            home_config: export.config_id.clone(),
        };
    }

    let declared = expectation
        .declared_signature
        .as_ref()
        .filter(|sig| sig.is_complete());
    let defined = export
        .defined_signature
        .as_ref()
        .filter(|sig| sig.is_complete());

    let (declared, defined) = match (declared, defined) {
        (Some(declared), Some(defined)) => (declared, defined),
        (None, None) => {
            return LinkStandingVerdict::RefusedMissingSignature {
                callee: expectation.callee.clone(),
                side: SignatureSide::Both,
            };
        }
        (None, Some(_)) => {
            return LinkStandingVerdict::RefusedMissingSignature {
                callee: expectation.callee.clone(),
                side: SignatureSide::Caller,
            };
        }
        (Some(_), None) => {
            return LinkStandingVerdict::RefusedMissingSignature {
                callee: expectation.callee.clone(),
                side: SignatureSide::Callee,
            };
        }
    };

    if !declared.same_type(defined) {
        return LinkStandingVerdict::RefusedSignatureMismatch {
            callee: expectation.callee.clone(),
            declared: declared.clone(),
            defined: defined.clone(),
        };
    }

    if let Some(record) = declared.differing_record(defined) {
        return LinkStandingVerdict::RefusedRecordLayout {
            callee: expectation.callee.clone(),
            record: record.to_owned(),
        };
    }

    LinkStandingVerdict::Admitted
}

/// One premised cross-unit call as the linker sees it.
#[derive(Clone, Copy, Debug)]
pub struct LinkedCall<'a> {
    pub caller_unit: &'a str,
    pub caller_target: Option<&'a str>,
    pub expectation: &'a CallerLinkExpectation,
    pub home_unit: Option<&'a str>,
    pub home_target: Option<&'a str>,
    pub export: Option<&'a CalleeExportStanding>,
    /// Every unit that defines the callee with external linkage.
    pub definitions: &'a [String],
    /// Verified rule 40 standing derived from a `quirin-link-resolution/1`
    /// artifact, when present (`LINKER-LINK-STANDING`).
    pub derived_standing: Option<&'a DerivedLinkStanding>,
}

/// Decide one cross-unit import. The targets must agree always; the rest of
/// rule 40's conditions are decided when `enforce` holds
/// (`QCore.FragmentLinkStanding.standing` and
/// `QCore.FragmentLinkStanding.standingDerived`).
#[must_use]
pub fn check_linked_call(call: &LinkedCall<'_>, enforce: bool) -> LinkStandingVerdict {
    let callee = &call.expectation.callee;
    if call.caller_target != call.home_target {
        return LinkStandingVerdict::RefusedTargetMismatch {
            callee: callee.clone(),
            caller_target: call.caller_target.map(str::to_owned),
            home_target: call.home_target.map(str::to_owned),
        };
    }
    if !enforce {
        return LinkStandingVerdict::Admitted;
    }
    if let Some(derived) = call.derived_standing {
        if !derived.artifact_verified {
            return LinkStandingVerdict::RefusedDerivedStanding {
                callee: callee.clone(),
                reason: derived.artifact_refusal.clone().unwrap_or_else(|| {
                    "link resolution artifact digests did not verify".to_owned()
                }),
            };
        }
        if !derived.linked_units.contains(call.caller_unit) {
            return LinkStandingVerdict::RefusedDerivedStanding {
                callee: callee.clone(),
                reason: format!(
                    "caller unit `{}` is not a linked, reproduced configuration of the executable",
                    call.caller_unit
                ),
            };
        }
        if let Some(reason) = derived.symbol_refusals.get(callee) {
            return LinkStandingVerdict::RefusedDerivedStanding {
                callee: callee.clone(),
                reason: reason.clone(),
            };
        }
        if derived.admitted_homes.get(callee).map(String::as_str) != call.home_unit {
            return LinkStandingVerdict::RefusedDerivedStanding {
                callee: callee.clone(),
                reason: "symbol is not admitted by the verified link resolution artifact"
                    .to_owned(),
            };
        }
        if !call
            .home_unit
            .is_some_and(|home| derived.linked_units.contains(home))
        {
            return LinkStandingVerdict::RefusedDerivedStanding {
                callee: callee.clone(),
                reason: "home unit is not a linked, reproduced configuration of the executable"
                    .to_owned(),
            };
        }
        if call.caller_target.is_none() {
            return LinkStandingVerdict::RefusedTargetMismatch {
                callee: callee.clone(),
                caller_target: None,
                home_target: None,
            };
        }
    }
    // A home without an external definition is refused below for that reason.
    if call.export.is_some_and(|export| export.external_linkage)
        && call
            .definitions
            .iter()
            .any(|unit| Some(unit.as_str()) != call.home_unit)
    {
        return LinkStandingVerdict::RefusedDuplicateDefinition {
            callee: callee.clone(),
            units: call.definitions.to_vec(),
        };
    }
    check_cross_unit_link_standing_inner(
        call.caller_unit,
        call.expectation,
        call.home_unit,
        call.export,
        call.derived_standing.is_none(),
    )
}

/// Normalize ASCII whitespace and pointer/punctuation spacing in a C type
/// spelling without altering type tokens or qualifiers.
pub fn normalize_type_spelling(raw: &str) -> String {
    let mut tokens: Vec<&str> = Vec::new();
    let bytes = raw.as_bytes();
    let mut index = 0;

    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            index += 1;
            continue;
        }
        if matches!(byte, b'*' | b'(' | b')' | b'[' | b']' | b',') {
            tokens.push(&raw[index..index + 1]);
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && !matches!(bytes[index], b'*' | b'(' | b')' | b'[' | b']' | b',')
        {
            index += 1;
        }
        tokens.push(&raw[start..index]);
    }

    let mut out = String::new();
    for (pos, token) in tokens.iter().enumerate() {
        if pos > 0 {
            let prev = tokens[pos - 1];
            let needs_space = match (*token, prev) {
                (",", _) | (")", _) | ("]", _) => false,
                (_, "(") | (_, "[") => false,
                ("*", "*") => false,
                ("(", _) => prev != "(" && prev != "*",
                ("[", _) => false,
                ("*", _) => true,
                (_, "*") => true,
                (_, ",") => true,
                _ => true,
            };
            if needs_space {
                out.push(' ');
            }
        }
        out.push_str(token);
    }
    out
}

/// Normalize a C parameter type spelling: applies [`normalize_type_spelling`]
/// and drops top-level `const`/`volatile`/`restrict` qualifiers per
/// C11 6.7.6.3p15 while preserving all pointee qualifiers and leaving complex
/// declarators (function pointers / arrays) untouched.
pub fn normalize_param_type(raw: &str) -> String {
    let normalized = normalize_type_spelling(raw);
    if normalized.is_empty() || normalized.contains('(') || normalized.contains('[') {
        return normalized;
    }

    if let Some(last_star) = normalized.rfind('*') {
        let prefix = normalized[..=last_star].trim_end();
        let suffix = normalized[last_star + 1..].trim();
        if suffix.is_empty() {
            return prefix.to_string();
        }
        let kept_suffix: Vec<&str> = suffix
            .split_ascii_whitespace()
            .filter(|tok| !is_top_level_cvr_qualifier(tok))
            .collect();
        if kept_suffix.is_empty() {
            prefix.to_string()
        } else {
            format!("{prefix} {}", kept_suffix.join(" "))
        }
    } else {
        let tokens: Vec<&str> = normalized.split_ascii_whitespace().collect();
        let mut start = 0;
        let mut end = tokens.len();
        while start < end && is_top_level_cvr_qualifier(tokens[start]) {
            start += 1;
        }
        while end > start && is_top_level_cvr_qualifier(tokens[end - 1]) {
            end -= 1;
        }
        if start < end {
            tokens[start..end].join(" ")
        } else {
            normalized
        }
    }
}

fn is_top_level_cvr_qualifier(token: &str) -> bool {
    matches!(
        token,
        "const" | "volatile" | "restrict" | "__restrict" | "__restrict__"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_signature() -> FragmentCallSignature {
        FragmentCallSignature {
            return_type: "int".to_string(),
            param_types: vec!["const char *".to_string(), "unsigned long".to_string()],
            variadic: false,
            attributes: String::new(),
            records: BTreeMap::new(),
        }
    }

    fn sample_expectation(sig: Option<FragmentCallSignature>) -> CallerLinkExpectation {
        CallerLinkExpectation {
            callee: "flb_sds_create_len".to_string(),
            declared_signature: sig,
            config_id: "linux-x86_64-c11-lp64".to_string(),
        }
    }

    fn sample_export(
        external_linkage: bool,
        sig: Option<FragmentCallSignature>,
    ) -> CalleeExportStanding {
        CalleeExportStanding {
            symbol: "flb_sds_create_len".to_string(),
            unit_label: "src/flb_sds.c".to_string(),
            config_id: "linux-x86_64-c11-lp64".to_string(),
            external_linkage,
            binding: None,
            defined_signature: sig,
        }
    }

    #[test]
    fn admits_matching_external_premised_call() {
        let expectation = sample_expectation(Some(sample_signature()));
        let export = sample_export(true, Some(sample_signature()));

        let verdict = check_cross_unit_link_standing(
            "src/flb_http_client.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&export),
        );

        assert_eq!(verdict, LinkStandingVerdict::Admitted);
        assert!(verdict.is_admitted());
        assert_eq!(verdict.refusal_reason(), None);
    }

    #[test]
    fn admits_canonical_whitespace_and_top_level_param_qualifiers() {
        let declared = FragmentCallSignature {
            return_type: "  void* ".to_string(),
            param_types: vec![
                "const   char*   const".to_string(),
                "const unsigned int".to_string(),
            ],
            variadic: false,
            attributes: String::new(),
            records: BTreeMap::new(),
        };
        let defined = FragmentCallSignature {
            return_type: "void *".to_string(),
            param_types: vec!["const char *".to_string(), "unsigned int".to_string()],
            variadic: false,
            attributes: String::new(),
            records: BTreeMap::new(),
        };
        let expectation = sample_expectation(Some(declared));
        let export = sample_export(true, Some(defined));

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&export),
        );

        assert_eq!(verdict, LinkStandingVerdict::Admitted);
    }

    #[test]
    fn refuses_unpremised_when_home_unit_absent() {
        let expectation = sample_expectation(Some(sample_signature()));
        let export = sample_export(true, Some(sample_signature()));

        let verdict =
            check_cross_unit_link_standing("src/caller.c", &expectation, None, Some(&export));

        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedUnpremised {
                callee: "flb_sds_create_len".to_string(),
                caller_unit: "src/caller.c".to_string(),
            }
        );
        assert!(!verdict.is_admitted());
    }

    #[test]
    fn refuses_unpremised_when_export_absent_or_wrong_unit() {
        let expectation = sample_expectation(Some(sample_signature()));
        let wrong_unit_export = sample_export(true, Some(sample_signature()));

        let missing_export = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            None,
        );
        assert_eq!(
            missing_export,
            LinkStandingVerdict::RefusedUnpremised {
                callee: "flb_sds_create_len".to_string(),
                caller_unit: "src/caller.c".to_string(),
            }
        );

        let mismatched_unit = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/other_unit.c"),
            Some(&wrong_unit_export),
        );
        assert_eq!(
            mismatched_unit,
            LinkStandingVerdict::RefusedUnpremised {
                callee: "flb_sds_create_len".to_string(),
                caller_unit: "src/caller.c".to_string(),
            }
        );
    }

    #[test]
    fn refuses_internal_static_linkage() {
        let expectation = sample_expectation(Some(sample_signature()));
        let static_export = sample_export(false, Some(sample_signature()));

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&static_export),
        );

        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedInternalLinkage {
                callee: "flb_sds_create_len".to_string(),
                home_unit: "src/flb_sds.c".to_string(),
            }
        );
    }

    #[test]
    fn refuses_compile_config_mismatch_or_empty_config() {
        let expectation = sample_expectation(Some(sample_signature()));
        let mut other_config_export = sample_export(true, Some(sample_signature()));
        other_config_export.config_id = "windows-x86_64-c11-llp64".to_string();

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&other_config_export),
        );

        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedConfigMismatch {
                callee: "flb_sds_create_len".to_string(),
                caller_config: "linux-x86_64-c11-lp64".to_string(),
                home_config: "windows-x86_64-c11-llp64".to_string(),
            }
        );

        let mut empty_caller = sample_expectation(Some(sample_signature()));
        empty_caller.config_id.clear();
        let mut empty_home = sample_export(true, Some(sample_signature()));
        empty_home.config_id.clear();
        let empty_verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &empty_caller,
            Some("src/flb_sds.c"),
            Some(&empty_home),
        );
        assert_eq!(
            empty_verdict,
            LinkStandingVerdict::RefusedConfigMismatch {
                callee: "flb_sds_create_len".to_string(),
                caller_config: String::new(),
                home_config: String::new(),
            }
        );
    }

    #[test]
    fn refuses_missing_caller_signature() {
        let expectation = sample_expectation(None);
        let export = sample_export(true, Some(sample_signature()));

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&export),
        );

        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedMissingSignature {
                callee: "flb_sds_create_len".to_string(),
                side: SignatureSide::Caller,
            }
        );
    }

    #[test]
    fn refuses_missing_callee_and_both_signatures() {
        let caller_only = sample_expectation(Some(sample_signature()));
        let missing_callee_export = sample_export(true, None);
        let callee_verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &caller_only,
            Some("src/flb_sds.c"),
            Some(&missing_callee_export),
        );
        assert_eq!(
            callee_verdict,
            LinkStandingVerdict::RefusedMissingSignature {
                callee: "flb_sds_create_len".to_string(),
                side: SignatureSide::Callee,
            }
        );

        let missing_both_caller = sample_expectation(None);
        let both_verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &missing_both_caller,
            Some("src/flb_sds.c"),
            Some(&missing_callee_export),
        );
        assert_eq!(
            both_verdict,
            LinkStandingVerdict::RefusedMissingSignature {
                callee: "flb_sds_create_len".to_string(),
                side: SignatureSide::Both,
            }
        );
    }

    #[test]
    fn refuses_return_type_mismatch() {
        let declared = FragmentCallSignature::canonical("void *", ["const char *"], false);
        let defined = FragmentCallSignature::canonical("char *", ["const char *"], false);
        let expectation = sample_expectation(Some(declared.clone()));
        let export = sample_export(true, Some(defined.clone()));

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&export),
        );

        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedSignatureMismatch {
                callee: "flb_sds_create_len".to_string(),
                declared,
                defined,
            }
        );
    }

    #[test]
    fn refuses_arity_mismatch() {
        let declared = FragmentCallSignature::canonical("int", ["const char *"], false);
        let defined =
            FragmentCallSignature::canonical("int", ["const char *", "unsigned long"], false);
        let expectation = sample_expectation(Some(declared.clone()));
        let export = sample_export(true, Some(defined.clone()));

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&export),
        );

        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedSignatureMismatch {
                callee: "flb_sds_create_len".to_string(),
                declared,
                defined,
            }
        );
    }

    #[test]
    fn refuses_param_type_and_pointee_const_mismatch() {
        let declared = FragmentCallSignature::canonical("int", ["char *"], false);
        let defined = FragmentCallSignature::canonical("int", ["const char *"], false);
        let expectation = sample_expectation(Some(declared.clone()));
        let export = sample_export(true, Some(defined.clone()));

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&export),
        );

        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedSignatureMismatch {
                callee: "flb_sds_create_len".to_string(),
                declared,
                defined,
            }
        );
    }

    #[test]
    fn refuses_variadic_mismatch() {
        let declared = FragmentCallSignature::canonical("int", ["const char *"], false);
        let defined = FragmentCallSignature::canonical("int", ["const char *"], true);
        let expectation = sample_expectation(Some(declared.clone()));
        let export = sample_export(true, Some(defined.clone()));

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&export),
        );

        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedSignatureMismatch {
                callee: "flb_sds_create_len".to_string(),
                declared,
                defined,
            }
        );
    }

    #[test]
    fn refuses_symbol_mismatch_and_incomplete_signature() {
        let expectation = sample_expectation(Some(sample_signature()));
        let mut wrong_symbol_export = sample_export(true, Some(sample_signature()));
        wrong_symbol_export.symbol = "other_symbol".to_string();

        let verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &expectation,
            Some("src/flb_sds.c"),
            Some(&wrong_symbol_export),
        );
        assert_eq!(
            verdict,
            LinkStandingVerdict::RefusedUnpremised {
                callee: "flb_sds_create_len".to_string(),
                caller_unit: "src/caller.c".to_string(),
            }
        );

        let blank_return = FragmentCallSignature {
            return_type: "   ".to_string(),
            param_types: vec!["int".to_string()],
            variadic: false,
            attributes: String::new(),
            records: BTreeMap::new(),
        };
        let incomplete_caller = sample_expectation(Some(blank_return));
        let valid_export = sample_export(true, Some(sample_signature()));
        let incomplete_verdict = check_cross_unit_link_standing(
            "src/caller.c",
            &incomplete_caller,
            Some("src/flb_sds.c"),
            Some(&valid_export),
        );
        assert_eq!(
            incomplete_verdict,
            LinkStandingVerdict::RefusedMissingSignature {
                callee: "flb_sds_create_len".to_string(),
                side: SignatureSide::Caller,
            }
        );
    }

    #[test]
    fn postcard_and_serde_json_round_trip() {
        let sig = sample_signature();
        let expectation = sample_expectation(Some(sig.clone()));
        let export = sample_export(true, Some(sig.clone()));
        let verdicts = vec![
            LinkStandingVerdict::Admitted,
            LinkStandingVerdict::RefusedUnpremised {
                callee: "foo".to_string(),
                caller_unit: "a.c".to_string(),
            },
            LinkStandingVerdict::RefusedInternalLinkage {
                callee: "foo".to_string(),
                home_unit: "b.c".to_string(),
            },
            LinkStandingVerdict::RefusedConfigMismatch {
                callee: "foo".to_string(),
                caller_config: "cfg-a".to_string(),
                home_config: "cfg-b".to_string(),
            },
            LinkStandingVerdict::RefusedMissingSignature {
                callee: "foo".to_string(),
                side: SignatureSide::Callee,
            },
            LinkStandingVerdict::RefusedSignatureMismatch {
                callee: "foo".to_string(),
                declared: sig.clone(),
                defined: FragmentCallSignature::canonical("void", ["int"], true),
            },
        ];

        let exp_bytes = postcard::to_stdvec(&expectation).expect("postcard encode expectation");
        let exp_back: CallerLinkExpectation =
            postcard::from_bytes(&exp_bytes).expect("postcard decode expectation");
        assert_eq!(exp_back, expectation);

        let exp_json = serde_json::to_string(&expectation).expect("json encode expectation");
        let exp_json_back: CallerLinkExpectation =
            serde_json::from_str(&exp_json).expect("json decode expectation");
        assert_eq!(exp_json_back, expectation);

        let export_bytes = postcard::to_stdvec(&export).expect("postcard encode export");
        let export_back: CalleeExportStanding =
            postcard::from_bytes(&export_bytes).expect("postcard decode export");
        assert_eq!(export_back, export);

        let export_json = serde_json::to_string(&export).expect("json encode export");
        let export_json_back: CalleeExportStanding =
            serde_json::from_str(&export_json).expect("json decode export");
        assert_eq!(export_json_back, export);

        for verdict in &verdicts {
            let bytes = postcard::to_stdvec(verdict).expect("postcard encode verdict");
            let decoded: LinkStandingVerdict =
                postcard::from_bytes(&bytes).expect("postcard decode verdict");
            assert_eq!(&decoded, verdict);

            let json = serde_json::to_string(verdict).expect("json encode verdict");
            let json_decoded: LinkStandingVerdict =
                serde_json::from_str(&json).expect("json decode verdict");
            assert_eq!(&json_decoded, verdict);
        }
    }
}
