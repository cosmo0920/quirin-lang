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

//! Binary content-addressed `.qc` function fragments and per-TU extraction.
//!
//! Stage 1 of the linker-like audit pipeline:
//! 1. Prepare / preprocess a single translation unit (once via Clang or source).
//! 2. For each enumerated function, extract its compact `FunctionFragment`
//!    (CFG + direct callees + per-function token slice + unit/source identity),
//!    encode it with `postcard` inside a self-validating binary `.qc` frame
//!    (`QC` magic + format version + guard + kind + schema + postcard payload),
//!    publish it atomically to a content-addressed store, and drop its CFG
//!    immediately before moving to the next function.
//! 3. Emit one compact binary `UnitFragmentManifest` `.qc` (no function bodies,
//!    no ASTs) and drop the entire translation unit state before the next TU.
//!
//! All persisted `.qc` artifacts are disposable, untrusted cache/IR objects:
//! any truncation, trailing byte, digest mismatch, or unsupported version is
//! refused fail-closed.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use qcore_schemas::contract::ResourceFunctionContract;
use qcore_schemas::contract_refutation::ContractRefutation;
use qcore_schemas::verdict::Verdict;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::audit_ir_store::{MAX_OBJECT_BYTES, ObjectId, check_instruction_depth};
use crate::diagnostic_presentation::{DiagnosticPresentation, DiagnosticSources};
use crate::fragment_link_facts::{FragmentCalls, LinkUnitFacts, LinkUnitText};
use crate::fragment_link_standing::{CalleeExportStanding, CallerLinkExpectation};
use crate::fragment_link_target::TargetContracts;
use crate::fragment_symbol_reader::{UnitReading, read_unit};
use crate::fragment_symbols::{
    AuditFacts, Binding, Symbol, SymbolTable, UnitSymbols, WaitingObligationFamily,
    WaitingObligationRecord, attribute, number,
};
use crate::index_extent::source_observations::{self, ObservationKind, SourceObservation};
use crate::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, CSourceInput, LegacyCertificateRequest,
    LegacyCfg, LegacyDiagnostic, LegacyDiagnosticKind, OriginFile, PreparedTranslationUnit,
    ResourceContracts, SourceLineMap, Token, UnrestrictedLegacyResult,
    analyze_prepared_translation_unit, build_function_cfg, function_names, matching,
    tokenize_with_conditionals,
};
use crate::member_run_facts::RunMemberFacts;
use crate::sync_run_facts::RunSyncFacts;

/// Binary `.qc` container magic bytes.
pub const BINARY_MAGIC: [u8; 2] = *b"QC";
/// Binary `.qc` container format version (big-endian `u16`).
/// Version 2 (card FLW1) shifts the container format version alongside
/// schema v15 so previously extracted v1 `.qc` containers can never be
/// confused with v2/v15 fragments at the frame header level.
pub const BINARY_FORMAT_VERSION: u16 = 2;
/// Guard bytes that text-mode transfers corrupt (matches `.qo` checkpoints).
pub const BINARY_GUARD: [u8; 4] = *b"\r\n\x1a\n";
/// Schema version for `FunctionFragment` and `UnitFragmentManifest` payloads.
/// Version 3 uses symbol-scoped contract digests so unrelated contract edits
/// reuse unchanged units while still preserving full Stage 1 Clang-typed parity.
/// Version 4 (card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT, rule 110) adds the unit
/// gate a manifest carries; every older object is refused, never reused.
/// Version 5 adds source review observations to the per-function manifest index.
/// Version 12 (fix-main-tests-4, rule 124) appends `LegacyInstruction::OffsetReturn`
/// and narrows the plain-destructor withdrawal and the offset and typedef-cast
/// return refusals, so no version-11 or older object is reused.
/// Version 15 (card FLW1) adds per-TU `member_facts`, `sync_facts`,
/// `link_exports`, and `caller_expectations` to `UnitFragmentManifest`; every
/// version-14 or older object is refused fail-closed, never reused.
/// Version 16 (cards FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET and
/// FRAGMENT-SYMBOL-TABLE) adds `link_unit` to `UnitFragmentManifest`, fills
/// the link-standing fields with Clang's types and binds the unit's target
/// into every contract digest; it also adds a symbol table to every fragment
/// and manifest entry and the unit's own symbols to the manifest.
pub const FRAGMENT_SCHEMA_VERSION: u32 = 16;
/// Header length in bytes: magic(2) + version(2) + guard(4) + kind(1) + schema(4).
const PRELUDE_LEN: usize = 13;

/// Object kind discriminator stored in the binary `.qc` frame header.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryObjectKind {
    FunctionFragment = 1,
    UnitManifest = 2,
    UnitIndex = 3,
    ComponentVerdict = 4,
}

impl BinaryObjectKind {
    fn from_byte(byte: u8) -> Result<Self, String> {
        match byte {
            1 => Ok(Self::FunctionFragment),
            2 => Ok(Self::UnitManifest),
            3 => Ok(Self::UnitIndex),
            4 => Ok(Self::ComponentVerdict),
            other => Err(format!("unsupported binary .qc object kind: {other}")),
        }
    }
}

/// Source and compile-task identity carried by every function fragment and
/// unit manifest. Never inferred from a filename alone.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct UnitIdentity {
    /// Stable unit label (e.g. repository-relative source path or compile key).
    pub unit_label: String,
    /// Spelled source file path.
    pub source_path: String,
    /// SHA-256 of the raw C source bytes.
    pub raw_source_sha256: String,
    /// SHA-256 of the validated preprocessed source bytes (if available).
    pub preprocessed_sha256: Option<String>,
    /// SHA-256 of the compile-task identity (compiler, flags, defines, includes).
    pub compile_task_sha256: String,
    /// C compiler dialect name (e.g. `"C11"`).
    pub dialect: String,
}

/// Linkage class of an extracted C function definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FunctionLinkage {
    Internal,
    External,
}

/// Compact token representation stored inside a function fragment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FragmentToken {
    pub text: String,
    pub line: usize,
}

impl From<&Token> for FragmentToken {
    fn from(token: &Token) -> Self {
        Self {
            text: token.text.clone(),
            line: token.line,
        }
    }
}

/// Full Clang-typed per-function audit result captured inside a Stage 1
/// isolated worker while the complete preprocessed TU and Clang AST are live.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypedFunctionAudit {
    pub verdict: Verdict,
    pub diagnostics: Vec<(usize, String)>,
    /// Drawn from the same diagnostic sequence; older fragments and appended gate rows
    /// may have no stored presentation. The raw rows remain stable for existing readers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub presentations: Vec<DiagnosticPresentation>,
    /// Card FRAGMENT-SITE-OBLIGATION-ATTRIBUTION: structured waiting-obligation
    /// metadata for each symbol-bearing refusal of the typed audit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting_obligations: Vec<WaitingObligationRecord>,
    pub inferred_summary: Option<ResourceFunctionContract>,
    pub refutations: Vec<ContractRefutation>,
    /// SHA-256 of the contract set in force when this typed audit ran.
    pub contracts_digest: String,
}

/// One extracted C function unit, persisted as a binary `.qc` object.
///
/// Holds only this function's CFG (or fail-closed refusal), direct callee
/// names, compact token slice, optional Stage 1 Clang-typed audit result, and
/// unit identity — never the whole TU or AST.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionFragment {
    pub unit_identity: UnitIdentity,
    pub function: String,
    pub linkage: FunctionLinkage,
    pub definition_line: usize,
    pub direct_callees: Vec<String>,
    pub tokens: Vec<FragmentToken>,
    pub cfg: Option<LegacyCfg>,
    pub cfg_refusal: Option<String>,
    pub typed_audit: Option<TypedFunctionAudit>,
    /// Card FRAGMENT-SYMBOL-TABLE: evidence only; no verdict reads it.
    pub symbols: SymbolTable,
}

/// Lightweight per-function index entry stored in [`UnitFragmentManifest`].
/// Contains no CFG or token body so the linker can plan SCCs over an entire
/// corpus in minimal memory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionManifestEntry {
    /// Non-verdict evidence from the full typed translation unit.
    pub source_observations: Vec<SourceObservation>,
    pub function: String,
    pub linkage: FunctionLinkage,
    pub definition_line: usize,
    pub direct_callees: Vec<String>,
    pub fragment_id: ObjectId,
    pub has_cfg: bool,
    /// The fragment's own symbol table, so a link reads no function body.
    pub symbols: SymbolTable,
}

/// Per-TU binary manifest listing its extracted function fragments.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitFragmentManifest {
    pub unit_identity: UnitIdentity,
    pub preprocessing_error: Option<String>,
    /// SHA-256 of the contracts consulted by this unit's defined functions and
    /// their direct callees when the manifest was extracted.
    pub unit_contracts_digest: String,
    pub functions: Vec<FunctionManifestEntry>,
    /// Card FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT (rule 110): the floor of the
    /// unit's linked verdict, the unit verdict the standard per-unit route
    /// publishes for it; `None` when the extraction ran without a gate.
    pub unit_gate: Option<UnitGateRecord>,
    /// Card FLW1 (schema v15): optional `postcard`-encoded per-TU
    /// [`RunMemberFacts`] payload (`Option<Vec<u8>>` because `RunMemberFacts`
    /// holds `OnceLock`/`Mutex` caches and does not derive `Clone`/`PartialEq`/`Eq`).
    #[serde(default)]
    pub member_facts: Option<Vec<u8>>,
    /// Card FLW1 (schema v15): optional per-TU `10p`/`10q` [`RunSyncFacts`].
    #[serde(default)]
    pub sync_facts: Option<RunSyncFacts>,
    /// Card FLW1 (schema v15): per-TU home-unit export standing indexed by
    /// unqualified C symbol name for rule 40 cross-unit link-standing checks.
    #[serde(default)]
    pub link_exports: BTreeMap<String, CalleeExportStanding>,
    /// Card FLW1 (schema v15): per-caller cross-unit link expectations indexed
    /// by caller function name.
    #[serde(default)]
    pub caller_expectations: BTreeMap<String, Vec<CallerLinkExpectation>>,
    /// Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET (schema v16): the unit's
    /// target and link configuration. The default states neither.
    #[serde(default)]
    pub link_unit: LinkUnitFacts,
    /// Card FRAGMENT-SYMBOL-TABLE (schema v16): the unit's definitions and the
    /// uses no extracted fragment owns. The default is a table nobody read.
    #[serde(default)]
    pub unit_symbols: UnitSymbols,
}

impl UnitFragmentManifest {
    /// Encode a [`RunMemberFacts`] value into the canonical `postcard` bytes
    /// carried by [`Self::member_facts`].
    pub fn encode_member_facts(facts: &RunMemberFacts) -> Result<Vec<u8>, String> {
        postcard::to_allocvec(facts).map_err(|e| format!("member_facts encode: {e}"))
    }

    /// Decode [`Self::member_facts`] back into a [`RunMemberFacts`] value.
    pub fn decode_member_facts(&self) -> Result<Option<RunMemberFacts>, String> {
        let Some(bytes) = self.member_facts.as_deref() else {
            return Ok(None);
        };
        let (facts, trailing): (RunMemberFacts, &[u8]) =
            postcard::take_from_bytes(bytes).map_err(|e| format!("member_facts decode: {e}"))?;
        if !trailing.is_empty() {
            return Err(format!(
                "member_facts payload has {} trailing byte(s)",
                trailing.len()
            ));
        }
        Ok(Some(facts))
    }
}

/// Card **FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT** (rule 110): the unit verdict the
/// standard route's per-unit projection published, kept in the manifest so the
/// linked unit verdict is never better than it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitGateRecord {
    pub verdict: Verdict,
    pub reason: Option<String>,
}

/// Card **FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT** (rule 110): what the standard
/// route's per-unit projection published for one unit, as floors: the unit's
/// verdict, and each function's verdict with the diagnostics that explain a
/// demotion the analysis itself did not report. A function the gate does not
/// list is floored at `Unknown` (it was not projected).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnitGate {
    pub unit: Option<UnitGateRecord>,
    pub functions: BTreeMap<String, (Verdict, Vec<(usize, String)>)>,
}

/// Summary returned after extracting a single translation unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractionReceipt {
    pub unit_label: String,
    pub manifest_id: ObjectId,
    pub function_count: usize,
    pub total_fragment_bytes: u64,
}

/// Compact binary value representation (matching `.qo` checkpoints) used to
/// encode [`LegacyCfg`] inside `postcard` without breaking `LegacyCfg`'s
/// `skip_serializing_if` attributes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum BinaryValue {
    Null,
    Bool(bool),
    I64(i64),
    U64(u64),
    F64Bits(u64),
    String(String),
    Array(Vec<BinaryValue>),
    Object(Vec<(String, BinaryValue)>),
}

impl BinaryValue {
    fn from_json(value: serde_json::Value) -> Result<Self, String> {
        Ok(match value {
            serde_json::Value::Null => Self::Null,
            serde_json::Value::Bool(b) => Self::Bool(b),
            serde_json::Value::Number(n) => {
                if let Some(u) = n.as_u64() {
                    Self::U64(u)
                } else if let Some(i) = n.as_i64() {
                    Self::I64(i)
                } else if let Some(f) = n.as_f64() {
                    if !f.is_finite() {
                        return Err("non-finite float in binary .qc value".into());
                    }
                    Self::F64Bits(f.to_bits())
                } else {
                    return Err("unsupported number in binary .qc value".into());
                }
            }
            serde_json::Value::String(s) => Self::String(s),
            serde_json::Value::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(Self::from_json(item)?);
                }
                Self::Array(out)
            }
            serde_json::Value::Object(map) => {
                let mut out = Vec::with_capacity(map.len());
                for (k, v) in map {
                    out.push((k, Self::from_json(v)?));
                }
                Self::Object(out)
            }
        })
    }

    fn into_json(self) -> Result<serde_json::Value, String> {
        Ok(match self {
            Self::Null => serde_json::Value::Null,
            Self::Bool(b) => serde_json::Value::Bool(b),
            Self::I64(i) => serde_json::Value::Number(i.into()),
            Self::U64(u) => serde_json::Value::Number(u.into()),
            Self::F64Bits(bits) => {
                let f = f64::from_bits(bits);
                let n = serde_json::Number::from_f64(f)
                    .ok_or_else(|| "non-finite float in binary .qc value".to_owned())?;
                serde_json::Value::Number(n)
            }
            Self::String(s) => serde_json::Value::String(s),
            Self::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    out.push(item.into_json()?);
                }
                serde_json::Value::Array(out)
            }
            Self::Object(entries) => {
                let mut map = serde_json::Map::with_capacity(entries.len());
                for (k, v) in entries {
                    map.insert(k, v.into_json()?);
                }
                serde_json::Value::Object(map)
            }
        })
    }
}

#[derive(Serialize, Deserialize)]
struct FunctionFragmentWire {
    unit_identity: UnitIdentity,
    function: String,
    linkage: FunctionLinkage,
    definition_line: usize,
    direct_callees: Vec<String>,
    tokens: Vec<FragmentToken>,
    cfg: Option<BinaryValue>,
    cfg_refusal: Option<String>,
    typed_audit: Option<BinaryValue>,
    symbols: SymbolTable,
}

#[derive(Serialize)]
struct FunctionFragmentWireRef<'a> {
    unit_identity: &'a UnitIdentity,
    function: &'a str,
    linkage: FunctionLinkage,
    definition_line: usize,
    direct_callees: &'a [String],
    tokens: &'a [FragmentToken],
    cfg: Option<BinaryValue>,
    cfg_refusal: Option<&'a str>,
    typed_audit: Option<BinaryValue>,
    symbols: &'a SymbolTable,
}

/// Content-addressed binary `.qc` fragment store using `postcard` encoding.
#[derive(Clone, Debug)]
pub struct BinaryFragmentStore {
    root: PathBuf,
    max_bytes: usize,
}

impl BinaryFragmentStore {
    pub fn new(root: impl Into<PathBuf>, max_bytes: usize) -> Result<Self, String> {
        if max_bytes == 0 || max_bytes > MAX_OBJECT_BYTES {
            return Err("binary .qc object limit must be between 1 and 64 MiB".into());
        }
        Ok(Self {
            root: root.into(),
            max_bytes,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn object_path(&self, id: &ObjectId) -> PathBuf {
        self.root
            .join("objects")
            .join(format!("{}.qc", id.as_str()))
    }

    pub fn manifest_path(&self, id: &ObjectId) -> PathBuf {
        self.root
            .join("manifests")
            .join(format!("{}.qc", id.as_str()))
    }

    /// Encode and atomically publish a [`FunctionFragment`] as a binary `.qc`.
    pub fn write_function(&self, fragment: &FunctionFragment) -> Result<(ObjectId, u64), String> {
        if let Some(cfg) = &fragment.cfg {
            check_instruction_depth(cfg)?;
        }
        let cfg_wire = match &fragment.cfg {
            Some(cfg) => Some(BinaryValue::from_json(
                serde_json::to_value(cfg).map_err(|e| format!("binary .qc cfg encode: {e}"))?,
            )?),
            None => None,
        };
        let typed_audit_wire = match &fragment.typed_audit {
            Some(audit) => Some(BinaryValue::from_json(
                serde_json::to_value(audit)
                    .map_err(|e| format!("binary .qc typed_audit encode: {e}"))?,
            )?),
            None => None,
        };
        let wire = FunctionFragmentWireRef {
            unit_identity: &fragment.unit_identity,
            function: &fragment.function,
            linkage: fragment.linkage,
            definition_line: fragment.definition_line,
            direct_callees: &fragment.direct_callees,
            tokens: &fragment.tokens,
            cfg: cfg_wire,
            cfg_refusal: fragment.cfg_refusal.as_deref(),
            typed_audit: typed_audit_wire,
            symbols: &fragment.symbols,
        };
        let bytes = self.encode_frame(BinaryObjectKind::FunctionFragment, &wire)?;
        drop(wire);
        let len = bytes.len() as u64;
        let id = ObjectId::try_from(qcore_schemas::sha256_hex(&bytes))?;
        let directory = self.root.join("objects");
        fs::create_dir_all(&directory).map_err(io_error)?;
        self.publish(&directory.join(format!("{}.qc", id.as_str())), &bytes)?;
        Ok((id, len))
    }

    /// Read and validate a [`FunctionFragment`] from its content-addressed `.qc`.
    pub fn read_function(&self, id: &ObjectId) -> Result<FunctionFragment, String> {
        let bytes = self.read_checked_bytes(&self.object_path(id), id)?;
        let wire: FunctionFragmentWire =
            self.decode_frame(&bytes, BinaryObjectKind::FunctionFragment)?;
        drop(bytes);
        let cfg = match wire.cfg {
            Some(value) => {
                let parsed: LegacyCfg = serde_json::from_value(value.into_json()?)
                    .map_err(|e| format!("binary .qc cfg decode: {e}"))?;
                check_instruction_depth(&parsed)?;
                Some(parsed)
            }
            None => None,
        };
        let typed_audit = match wire.typed_audit {
            Some(value) => Some(
                serde_json::from_value(value.into_json()?)
                    .map_err(|e| format!("binary .qc typed_audit decode: {e}"))?,
            ),
            None => None,
        };
        Ok(FunctionFragment {
            unit_identity: wire.unit_identity,
            function: wire.function,
            linkage: wire.linkage,
            definition_line: wire.definition_line,
            direct_callees: wire.direct_callees,
            tokens: wire.tokens,
            cfg,
            cfg_refusal: wire.cfg_refusal,
            typed_audit,
            symbols: wire.symbols,
        })
    }

    /// Encode and atomically publish a [`UnitFragmentManifest`] as a binary `.qc`,
    /// and update the incremental unit index for fast reuse on matching inputs.
    pub fn write_manifest(&self, manifest: &UnitFragmentManifest) -> Result<ObjectId, String> {
        let bytes = self.encode_frame(BinaryObjectKind::UnitManifest, manifest)?;
        let id = ObjectId::try_from(qcore_schemas::sha256_hex(&bytes))?;
        let directory = self.root.join("manifests");
        fs::create_dir_all(&directory).map_err(io_error)?;
        self.publish(&directory.join(format!("{}.qc", id.as_str())), &bytes)?;
        // Record incremental reuse index `(unit_label, raw_source_sha256, compile_task_sha256) -> manifest_id`.
        if !manifest.unit_identity.raw_source_sha256.is_empty()
            && !manifest.unit_identity.compile_task_sha256.is_empty()
        {
            let index_dir = self.root.join("unit-index");
            fs::create_dir_all(&index_dir).map_err(io_error)?;
            let key = unit_index_key(
                &manifest.unit_identity.unit_label,
                &manifest.unit_identity.raw_source_sha256,
                &manifest.unit_identity.compile_task_sha256,
            );
            let index_bytes = self.encode_frame(BinaryObjectKind::UnitIndex, &id)?;
            let index_path = index_dir.join(format!("{key}.qc"));
            let _ = self.publish_overwrite(&index_path, &index_bytes);
        }
        Ok(id)
    }

    /// Look up and fail-closed-verify an existing binary `.qc` manifest for
    /// `(unit_label, raw_source_sha256, compile_task_sha256)` whose
    /// symbol-scoped contracts digest matches `contracts`. Returns `None` if
    /// absent, if any contract consulted by this unit changed, or if the
    /// manifest or any referenced function `.qc` fails digest/header
    /// verification.
    pub fn find_reusable_manifest(
        &self,
        unit_label: &str,
        raw_source_sha256: &str,
        compile_task_sha256: &str,
        contracts: &ResourceContracts,
    ) -> Option<(ObjectId, UnitFragmentManifest)> {
        if raw_source_sha256.is_empty() || compile_task_sha256.is_empty() {
            return None;
        }
        let key = unit_index_key(unit_label, raw_source_sha256, compile_task_sha256);
        let index_path = self.root.join("unit-index").join(format!("{key}.qc"));
        let index_bytes = fs::read(&index_path).ok()?;
        let manifest_id: ObjectId = self
            .decode_frame(&index_bytes, BinaryObjectKind::UnitIndex)
            .ok()?;
        let manifest = self.read_manifest(&manifest_id).ok()?;
        if manifest.unit_identity.unit_label != unit_label
            || manifest.unit_identity.raw_source_sha256 != raw_source_sha256
            || manifest.unit_identity.compile_task_sha256 != compile_task_sha256
        {
            return None;
        }
        if manifest.preprocessing_error.is_none()
            && manifest.unit_contracts_digest
                != for_target(
                    &unit_contracts_digest(&manifest.functions, contracts),
                    manifest.link_unit.target.as_deref(),
                )
        {
            return None;
        }
        // Fail-closed: verify every referenced function `.qc` fragment exists
        // and matches its SHA-256 digest before admitting reuse.
        for entry in &manifest.functions {
            self.read_checked_bytes(&self.object_path(&entry.fragment_id), &entry.fragment_id)
                .ok()?;
        }
        Some((manifest_id, manifest))
    }

    /// Write a cached binary `.qc` component verdict keyed by `cache_key` (SHA-256).
    pub fn write_component_cache<T: Serialize>(
        &self,
        cache_key: &str,
        value: &T,
    ) -> Result<(), String> {
        let json_value =
            serde_json::to_value(value).map_err(|e| format!("binary .qc cache encode: {e}"))?;
        let binary_value = BinaryValue::from_json(json_value)?;
        let bytes = self.encode_frame(BinaryObjectKind::ComponentVerdict, &binary_value)?;
        let dir = self.root.join("verdicts");
        fs::create_dir_all(&dir).map_err(io_error)?;
        self.publish_overwrite(&dir.join(format!("{cache_key}.qc")), &bytes)
    }

    /// Read and validate a cached binary `.qc` component verdict by `cache_key`.
    pub fn read_component_cache<T: DeserializeOwned>(&self, cache_key: &str) -> Option<T> {
        let path = self.root.join("verdicts").join(format!("{cache_key}.qc"));
        let bytes = fs::read(&path).ok()?;
        let binary_value: BinaryValue = self
            .decode_frame(&bytes, BinaryObjectKind::ComponentVerdict)
            .ok()?;
        let json_value = binary_value.into_json().ok()?;
        serde_json::from_value(json_value).ok()
    }

    /// Remove cached component verdicts (`verdicts/*.qc`) while keeping
    /// extracted manifests, objects, and unit index intact.
    pub fn clear_verdict_cache(&self) -> Result<ClearCacheSummary, String> {
        let verdict_files = remove_qc_files(&self.root.join("verdicts"))?;
        Ok(ClearCacheSummary {
            verdict_files,
            ..ClearCacheSummary::default()
        })
    }

    /// Remove all cached verdicts, manifests, function objects, unit-index
    /// entries, and temporary run files (`run-contracts-*.json`,
    /// `tmp-req-*.json`) inside this fragment store.
    pub fn clear_all(&self) -> Result<ClearCacheSummary, String> {
        let verdict_files = remove_qc_files(&self.root.join("verdicts"))?;
        let manifest_files = remove_qc_files(&self.root.join("manifests"))?;
        let object_files = remove_qc_files(&self.root.join("objects"))?;
        let unit_index_files = remove_qc_files(&self.root.join("unit-index"))?;
        let mut temp_files = remove_files_with_ext(&self.root.join("member-facts"), "qm")?;
        if self.root.exists() {
            for entry in fs::read_dir(&self.root).map_err(io_error)? {
                let path = entry.map_err(io_error)?.path();
                if !path.is_file() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if ((name.starts_with("run-contracts-") || name.starts_with("tmp-req-"))
                    && name.ends_with(".json"))
                    || (name.starts_with("run-member-facts-")
                        && (name.ends_with(".bin") || name.ends_with(".qm")))
                {
                    fs::remove_file(&path).map_err(io_error)?;
                    temp_files += 1;
                }
            }
        }
        Ok(ClearCacheSummary {
            verdict_files,
            manifest_files,
            object_files,
            unit_index_files,
            temp_files,
        })
    }

    /// Read and validate a [`UnitFragmentManifest`] from disk.
    pub fn read_manifest(&self, id: &ObjectId) -> Result<UnitFragmentManifest, String> {
        let bytes = self.read_checked_bytes(&self.manifest_path(id), id)?;
        self.decode_frame(&bytes, BinaryObjectKind::UnitManifest)
    }

    /// List all manifest IDs present in `manifests/*.qc` in deterministic order.
    pub fn list_manifests(&self) -> Result<Vec<ObjectId>, String> {
        let directory = self.root.join("manifests");
        if !directory.exists() {
            return Ok(Vec::new());
        }
        let mut ids = Vec::new();
        for entry in fs::read_dir(&directory).map_err(io_error)? {
            let path = entry.map_err(io_error)?.path();
            if path.extension().and_then(|e| e.to_str()) != Some("qc") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            ids.push(ObjectId::try_from(stem.to_owned())?);
        }
        ids.sort();
        Ok(ids)
    }

    fn encode_frame<T: Serialize>(
        &self,
        kind: BinaryObjectKind,
        value: &T,
    ) -> Result<Vec<u8>, String> {
        let mut frame = Vec::with_capacity(PRELUDE_LEN);
        frame.extend_from_slice(&BINARY_MAGIC);
        frame.extend_from_slice(&BINARY_FORMAT_VERSION.to_be_bytes());
        frame.extend_from_slice(&BINARY_GUARD);
        frame.push(kind as u8);
        frame.extend_from_slice(&FRAGMENT_SCHEMA_VERSION.to_le_bytes());
        let frame =
            postcard::to_extend(value, frame).map_err(|e| format!("binary .qc encode: {e}"))?;
        if frame.len() > self.max_bytes {
            return Err("binary .qc object exceeds byte limit".into());
        }
        Ok(frame)
    }

    fn decode_frame<T: DeserializeOwned>(
        &self,
        bytes: &[u8],
        expected_kind: BinaryObjectKind,
    ) -> Result<T, String> {
        if bytes.len() < PRELUDE_LEN {
            return Err("binary .qc object is truncated".into());
        }
        if bytes[0..2] != BINARY_MAGIC {
            return Err("binary .qc magic mismatch".into());
        }
        let version = u16::from_be_bytes([bytes[2], bytes[3]]);
        if version != BINARY_FORMAT_VERSION {
            return Err(format!("unsupported binary .qc format version: {version}"));
        }
        if bytes[4..8] != BINARY_GUARD {
            return Err("binary .qc guard mismatch (corrupted transfer)".into());
        }
        let kind = BinaryObjectKind::from_byte(bytes[8])?;
        if kind != expected_kind {
            return Err(format!(
                "binary .qc kind mismatch: expected {expected_kind:?}, found {kind:?}"
            ));
        }
        let schema = u32::from_le_bytes([bytes[9], bytes[10], bytes[11], bytes[12]]);
        if schema != FRAGMENT_SCHEMA_VERSION {
            return Err(format!("unsupported binary .qc schema version: {schema}"));
        }
        let (value, trailing): (T, &[u8]) = postcard::take_from_bytes(&bytes[PRELUDE_LEN..])
            .map_err(|e| format!("binary .qc decode: {e}"))?;
        if !trailing.is_empty() {
            return Err(format!(
                "binary .qc object has {} trailing byte(s)",
                trailing.len()
            ));
        }
        Ok(value)
    }

    fn read_checked_bytes(&self, path: &Path, expected: &ObjectId) -> Result<Vec<u8>, String> {
        let file = File::open(path).map_err(io_error)?;
        let metadata = file.metadata().map_err(io_error)?;
        if !metadata.is_file() || metadata.len() > self.max_bytes as u64 {
            return Err("binary .qc object is not a bounded regular file".into());
        }
        let mut bytes = Vec::new();
        file.take(self.max_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(io_error)?;
        if bytes.len() > self.max_bytes {
            return Err("binary .qc object exceeds byte limit".into());
        }
        if qcore_schemas::sha256_hex(&bytes) != expected.as_str() {
            return Err("binary .qc digest mismatch".into());
        }
        Ok(bytes)
    }

    fn publish(&self, destination: &Path, bytes: &[u8]) -> Result<(), String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temporary = destination.with_extension(format!(
            "tmp-{}-{}.qc",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(io_error)?;
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _cleanup = Cleanup(temporary.clone());
        file.write_all(bytes).map_err(io_error)?;
        drop(file);
        match fs::hard_link(&temporary, destination) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let existing = fs::read(destination).map_err(io_error)?;
                if existing == bytes {
                    Ok(())
                } else {
                    Err("existing binary .qc object has different bytes".into())
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                if destination.exists() {
                    let existing = fs::read(destination).map_err(io_error)?;
                    if existing == bytes {
                        Ok(())
                    } else {
                        Err("existing binary .qc object has different bytes".into())
                    }
                } else {
                    fs::rename(&temporary, destination).map_err(io_error)
                }
            }
            Err(error) => Err(io_error(error)),
        }
    }

    fn publish_overwrite(&self, destination: &Path, bytes: &[u8]) -> Result<(), String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temporary = destination.with_extension(format!(
            "tmp-idx-{}-{}.qc",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(io_error)?;
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let _cleanup = Cleanup(temporary.clone());
        file.write_all(bytes).map_err(io_error)?;
        drop(file);
        fs::rename(&temporary, destination).map_err(io_error)
    }
}

/// Counts of cache files removed by [`BinaryFragmentStore::clear_verdict_cache`]
/// or [`BinaryFragmentStore::clear_all`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClearCacheSummary {
    pub verdict_files: usize,
    pub manifest_files: usize,
    pub object_files: usize,
    pub unit_index_files: usize,
    pub temp_files: usize,
}

impl ClearCacheSummary {
    #[must_use]
    pub fn total(&self) -> usize {
        self.verdict_files
            + self.manifest_files
            + self.object_files
            + self.unit_index_files
            + self.temp_files
    }
}

fn remove_qc_files(directory: &Path) -> Result<usize, String> {
    remove_files_with_ext(directory, "qc")
}

fn remove_files_with_ext(directory: &Path, ext: &str) -> Result<usize, String> {
    if !directory.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in fs::read_dir(directory).map_err(io_error)? {
        let path = entry.map_err(io_error)?.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some(ext) {
            fs::remove_file(&path).map_err(io_error)?;
            removed += 1;
        }
    }
    Ok(removed)
}

fn unit_index_key(unit_label: &str, raw_source_sha256: &str, compile_task_sha256: &str) -> String {
    qcore_schemas::sha256_hex(
        format!("{unit_label}\0{raw_source_sha256}\0{compile_task_sha256}").as_bytes(),
    )
}

fn io_error(error: std::io::Error) -> String {
    format!("binary .qc I/O: {error}")
}

/// Extract a single prepared translation unit into per-function binary `.qc`
/// fragments and one binary [`UnitFragmentManifest`], consuming the prepared
/// unit so its preprocessed text and Clang state are dropped immediately.
pub fn extract_prepared_unit(
    store: &BinaryFragmentStore,
    prepared: PreparedTranslationUnit,
    unit_label: impl Into<String>,
    compile_task_sha256: impl Into<String>,
    contracts: &ResourceContracts,
) -> Result<ExtractionReceipt, String> {
    let unit_label = unit_label.into();
    // Run full Clang-typed analysis once while `prepared` and Clang's typed
    // AST are live in this isolated worker process, so every extracted
    // binary `.qc` fragment carries full `Safe` parity.
    let typed_results = match prepared.preprocessed_source() {
        Ok(_) => {
            let results = crate::with_audit_unit_lifetimes(|| {
                run_typed_unit_analysis(&prepared, &unit_label, contracts)
            });
            crate::clang_reuse::reclaim_allocator_pages();
            results
        }
        Err(_) => BTreeMap::new(),
    };
    extract_prepared_unit_gated(
        store,
        prepared,
        unit_label,
        compile_task_sha256,
        contracts,
        typed_results,
        None,
    )
}

/// Card **FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT** (rule 110): extract a prepared
/// unit from typed results the caller already computed, floored by `gate`
/// (the standard route's per-unit publication). With a gate every defined
/// function carries a typed audit: its analysed verdict joined with its
/// floor, an unlisted function `Unknown`; a function whose floored verdict
/// is not `Safe` exports no inferred summary.
pub fn extract_prepared_unit_gated(
    store: &BinaryFragmentStore,
    prepared: PreparedTranslationUnit,
    unit_label: impl Into<String>,
    compile_task_sha256: impl Into<String>,
    contracts: &ResourceContracts,
    typed_results: BTreeMap<String, TypedFunctionAudit>,
    gate: Option<UnitGate>,
) -> Result<ExtractionReceipt, String> {
    let facts = LinkUnitFacts::read(
        prepared.dialect(),
        prepared.definitions(),
        prepared.preprocessor_options(),
    );
    extract_prepared_unit_as(
        store,
        prepared,
        unit_label,
        compile_task_sha256,
        contracts,
        typed_results,
        gate,
        facts,
    )
}

/// [`extract_prepared_unit`] for a caller whose unit was prepared without some
/// option of its compile command, so that `facts` cannot be read from it.
pub fn extract_prepared_unit_with_facts(
    store: &BinaryFragmentStore,
    prepared: PreparedTranslationUnit,
    unit_label: impl Into<String>,
    compile_task_sha256: impl Into<String>,
    contracts: &ResourceContracts,
    facts: LinkUnitFacts,
) -> Result<ExtractionReceipt, String> {
    let unit_label = unit_label.into();
    let typed_results = match prepared.preprocessed_source() {
        Ok(_) => {
            let results = crate::with_audit_unit_lifetimes(|| {
                run_typed_unit_analysis(&prepared, &unit_label, contracts)
            });
            crate::clang_reuse::reclaim_allocator_pages();
            results
        }
        Err(_) => BTreeMap::new(),
    };
    extract_prepared_unit_as(
        store,
        prepared,
        unit_label,
        compile_task_sha256,
        contracts,
        typed_results,
        None,
        facts,
    )
}

#[allow(clippy::too_many_arguments)]
fn extract_prepared_unit_as(
    store: &BinaryFragmentStore,
    mut prepared: PreparedTranslationUnit,
    unit_label: impl Into<String>,
    compile_task_sha256: impl Into<String>,
    contracts: &ResourceContracts,
    typed_results: BTreeMap<String, TypedFunctionAudit>,
    gate: Option<UnitGate>,
    facts: LinkUnitFacts,
) -> Result<ExtractionReceipt, String> {
    // Line-marked preprocessing is only needed before this point (for
    // inventory, locations, and certificate issuance); drop it before the
    // extraction passes so large headers do not stay resident.
    prepared.drop_line_marked_source();
    let unit_label = unit_label.into();
    let source_path = match prepared.input() {
        CSourceInput::DeclaredFile { spelled, .. } => spelled.clone(),
        CSourceInput::AnonymousText => "<anonymous>".to_owned(),
        CSourceInput::HistoricalStdin => "<stdin>".to_owned(),
    };
    let raw_source_sha256 = qcore_schemas::sha256_hex(prepared.raw_source().as_bytes());
    let preprocessed_sha256 = prepared
        .preprocessed_source()
        .ok()
        .map(|s| qcore_schemas::sha256_hex(s.as_bytes()));
    let dialect = format!("{:?}", prepared.dialect());
    let identity = UnitIdentity {
        unit_label: unit_label.clone(),
        source_path,
        raw_source_sha256,
        preprocessed_sha256,
        compile_task_sha256: compile_task_sha256.into(),
        dialect,
    };

    let receipt = match prepared.preprocessed_source() {
        Ok(source) => {
            let defs = prepared.inventory().definitions();
            let selected: BTreeSet<&str> = defs.iter().map(String::as_str).collect();
            let unit_gate = gate.as_ref().and_then(|gate| gate.unit.clone());
            let observations = source_observations::collect(&prepared, contracts, &unit_label);
            crate::clang_reuse::reclaim_allocator_pages();
            let symbols = read_unit(
                &C11TranslationUnit {
                    source,
                    preprocessor_options: prepared.preprocessor_options().to_vec(),
                    dialect: prepared.dialect(),
                    input: prepared.frontend_input(),
                    ..Default::default()
                },
                Some(prepared.locations()),
            );
            crate::clang_reuse::reclaim_allocator_pages();
            let typed_results = match &gate {
                Some(gate) => apply_gate(typed_results, gate, defs),
                None => typed_results,
            };
            extract_source_with_identity(
                store,
                identity,
                source,
                Some(&selected),
                contracts,
                &typed_results,
                unit_gate,
                observations,
                LinkInput {
                    facts,
                    analysed_target: crate::legacy_c::unit_target(prepared.preprocessor_options()),
                    unit: LinkUnitText {
                        text: source,
                        request: LegacyCertificateRequest {
                            include_paths: prepared.include_paths().to_vec(),
                            definitions: prepared.definitions().to_vec(),
                            preprocessor_options: prepared.preprocessor_options().to_vec(),
                            input: prepared.input().clone(),
                        },
                        dialect: prepared.dialect(),
                    },
                },
                symbols,
            )?
        }
        Err(error) => {
            let manifest = UnitFragmentManifest {
                unit_identity: identity,
                preprocessing_error: Some(error.to_string()),
                unit_contracts_digest: String::new(),
                functions: Vec::new(),
                unit_gate: gate.and_then(|gate| gate.unit),
                member_facts: None,
                sync_facts: None,
                link_exports: BTreeMap::new(),
                caller_expectations: BTreeMap::new(),
                link_unit: facts,
                unit_symbols: UnitSymbols::unread(&error.to_string()),
            };
            let manifest_id = store.write_manifest(&manifest)?;
            ExtractionReceipt {
                unit_label,
                manifest_id,
                function_count: 0,
                total_fragment_bytes: 0,
            }
        }
    };
    // Explicitly drop the prepared translation unit (raw/preprocessed buffers
    // and Clang metadata) before returning to the caller.
    drop(prepared);
    Ok(receipt)
}

/// Rule 110: join every defined function's typed audit with its floor.
fn apply_gate(
    mut typed_results: BTreeMap<String, TypedFunctionAudit>,
    gate: &UnitGate,
    definitions: &[String],
) -> BTreeMap<String, TypedFunctionAudit> {
    for function in definitions {
        let (floor, extra) = gate.functions.get(function).cloned().unwrap_or_else(|| {
            (
                Verdict::Unknown,
                vec![(
                    0,
                    "not projected by the unit's standard per-unit analysis (rule 110)".to_owned(),
                )],
            )
        });
        let audit = typed_results
            .entry(function.clone())
            .or_insert_with(|| TypedFunctionAudit {
                verdict: Verdict::Unknown,
                diagnostics: Vec::new(),
                presentations: Vec::new(),
                waiting_obligations: Vec::new(),
                inferred_summary: None,
                refutations: Vec::new(),
                contracts_digest: String::new(),
            });
        let joined = audit.verdict.join(floor);
        if joined != audit.verdict {
            audit.diagnostics.extend(extra);
        }
        audit.verdict = joined;
        if audit.verdict != Verdict::Safe {
            audit.inferred_summary = None;
        }
    }
    typed_results
}

/// Extract raw or preprocessed C source directly into binary `.qc` function
/// fragments (useful for no-build routes and unit tests).
pub fn extract_source_unit(
    store: &BinaryFragmentStore,
    unit_label: impl Into<String>,
    source_path: impl Into<String>,
    source: &str,
    dialect: CCompilerDialect,
    contracts: &ResourceContracts,
) -> Result<ExtractionReceipt, String> {
    let unit_label = unit_label.into();
    let source_path = source_path.into();
    let digest = qcore_schemas::sha256_hex(source.as_bytes());
    let facts = LinkUnitFacts::read(dialect, &[], &[]);
    let identity = UnitIdentity {
        unit_label,
        source_path,
        raw_source_sha256: digest.clone(),
        preprocessed_sha256: Some(digest.clone()),
        compile_task_sha256: for_target(&format!("{digest}\0{dialect:?}"), facts.target.as_deref()),
        dialect: format!("{dialect:?}"),
    };
    extract_source_with_identity(
        store,
        identity,
        source,
        None,
        contracts,
        &BTreeMap::new(),
        None,
        Ok(BTreeMap::new()),
        LinkInput {
            analysed_target: facts.target.clone(),
            facts,
            unit: LinkUnitText {
                text: source,
                request: LegacyCertificateRequest {
                    include_paths: Vec::new(),
                    definitions: Vec::new(),
                    preprocessor_options: Vec::new(),
                    input: CSourceInput::AnonymousText,
                },
                dialect,
            },
        },
        read_unit(
            &C11TranslationUnit {
                source,
                dialect,
                ..Default::default()
            },
            None,
        ),
    )
}

/// Stable SHA-256 of the contract set in force, used when a caller needs a
/// global contracts digest.
pub fn contracts_digest(contracts: &ResourceContracts) -> String {
    let symbols = contracts.platform_functions().keys();
    with_platform_declarations(
        serde_json::to_vec(contracts.functions()),
        &symbols.map(String::as_str).collect(),
        contracts,
    )
    .map(|bytes| qcore_schemas::sha256_hex(&bytes))
    .unwrap_or_default()
}

/// Symbol-scoped SHA-256 over ONLY the contracts for `symbols`, covering
/// every contract table consulted for a symbol.
fn symbols_contracts_digest(symbols: &BTreeSet<&str>, contracts: &ResourceContracts) -> String {
    let slice: Vec<_> = symbols
        .iter()
        .map(|&sym| {
            (
                sym,
                contracts.functions().get(sym),
                contracts.relational_contract(sym),
                contracts.quant_variant_contract(sym),
                contracts.retaining().get(sym),
                contracts.owned_unless(sym),
                contracts.written_on_return(sym),
            )
        })
        .collect();
    let bytes = with_platform_declarations(serde_json::to_vec(&slice), symbols, contracts);
    qcore_schemas::sha256_hex(&bytes.expect("serializable contracts"))
}

/// Symbol-scoped SHA-256 over ONLY the contracts for `function` and its
/// `direct_callees`, used to validate Stage 1 [`TypedFunctionAudit`] reuse in
/// Stage 3 without invalidating functions on unrelated contract edits.
pub fn function_contracts_digest(
    function: &str,
    direct_callees: &[String],
    contracts: &ResourceContracts,
) -> String {
    let mut symbols = BTreeSet::new();
    symbols.insert(function);
    for callee in direct_callees {
        symbols.insert(callee.as_str());
    }
    symbols_contracts_digest(&symbols, contracts)
}

/// Symbol-scoped SHA-256 over ONLY the contracts consulted by a translation
/// unit's defined functions and their direct callees.
pub fn unit_contracts_digest(
    functions: &[FunctionManifestEntry],
    contracts: &ResourceContracts,
) -> String {
    let mut symbols = BTreeSet::new();
    for entry in functions {
        symbols.insert(entry.function.as_str());
        for callee in &entry.direct_callees {
            symbols.insert(callee.as_str());
        }
    }
    symbols_contracts_digest(&symbols, contracts)
}

/// Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET: `digest`, a digest over the
/// loaded contracts, with the target they are read under. The two determine
/// the declarations in force.
#[must_use]
pub fn for_target(digest: &str, target: Option<&str>) -> String {
    let state = match target {
        Some(target) => format!("{digest}\0target\0{target}"),
        None => format!("{digest}\0no target"),
    };
    qcore_schemas::sha256_hex(state.as_bytes())
}

/// Card PLATFORM-ONLY-DECLARATION-SCOPE: `selected` followed by the
/// platform-scoped declarations of `symbols`. A unit's analysis reads the one
/// its target admits, which no other table shows. Without any the bytes, and
/// so the digest, are what they were.
fn with_platform_declarations(
    selected: serde_json::Result<Vec<u8>>,
    symbols: &BTreeSet<&str>,
    contracts: &ResourceContracts,
) -> serde_json::Result<Vec<u8>> {
    let mut bytes = selected?;
    let scoped: Vec<_> = symbols
        .iter()
        .filter_map(|&symbol| contracts.platform_functions().get_key_value(symbol))
        .collect();
    if !scoped.is_empty() {
        bytes.extend(serde_json::to_vec(&scoped)?);
    }
    Ok(bytes)
}

fn run_typed_unit_analysis(
    prepared: &PreparedTranslationUnit,
    unit_label: &str,
    contracts: &ResourceContracts,
) -> BTreeMap<String, TypedFunctionAudit> {
    let Some(entry) = prepared.inventory().definitions().first() else {
        return BTreeMap::new();
    };
    typed_results_from(
        &analyze_prepared_translation_unit(prepared, entry, contracts),
        unit_label,
        contracts,
        prepared,
    )
}

/// The per-function typed audits of one unit's analysis result (empty for a
/// refused analysis or one with no partial summary).
pub fn typed_results_from(
    outcome: &Result<UnrestrictedLegacyResult, crate::legacy_c::LegacyCError>,
    unit_label: &str,
    contracts: &ResourceContracts,
    prepared: &PreparedTranslationUnit,
) -> BTreeMap<String, TypedFunctionAudit> {
    let digest = contracts_digest(contracts);
    let Ok(outcome) = outcome else {
        return BTreeMap::new();
    };
    let (summary, inferred_summaries) = match outcome {
        UnrestrictedLegacyResult::Safe(cert) => {
            let inferred: BTreeMap<String, ResourceFunctionContract> = cert
                .summaries
                .iter()
                .map(|r| (r.function.clone(), r.contract.clone()))
                .collect();
            (&cert.summary, inferred)
        }
        UnrestrictedLegacyResult::Unsafe(summary) => (summary, BTreeMap::new()),
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => (summary, BTreeMap::new()),
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => return BTreeMap::new(),
    };
    // A task label can include a target suffix. Use the declared spelling unless the
    // label is the actual filename (e.g. a project-relative suffix of an absolute path).
    let primary = match prepared.input() {
        CSourceInput::DeclaredFile { spelled, .. } if !Path::new(spelled).ends_with(unit_label) => {
            spelled
        }
        _ => unit_label,
    };
    let preprocessed_text = prepared.preprocessed_source().ok();
    let preprocessed_lines: Vec<&str> = preprocessed_text
        .map(|text| text.lines().collect())
        .unwrap_or_default();
    let sources = preprocessed_text
        .filter(|_| {
            summary
                .functions
                .values()
                .any(|f| !f.diagnostics.is_empty())
        })
        .map(|text| DiagnosticSources::new(prepared.locations(), prepared.raw_source(), text));
    let mut out = BTreeMap::new();
    for (name, fn_summary) in &summary.functions {
        let verdict = match fn_summary.status {
            AnalysisStatus::Safe => Verdict::Safe,
            AnalysisStatus::Pending => Verdict::Pending,
            AnalysisStatus::Unknown => Verdict::Unknown,
            AnalysisStatus::Unsafe => Verdict::Unsafe,
        };
        let diagnostics = fn_summary
            .diagnostics
            .iter()
            .map(|d| (d.line, format!("{:?}", d.kind)))
            .collect();
        let waiting_obligations = extract_waiting_obligations(
            &fn_summary.diagnostics,
            prepared.locations(),
            &preprocessed_lines,
        );
        let refutations = fn_summary
            .refutations
            .iter()
            .map(|r| ContractRefutation {
                unit: unit_label.to_owned(),
                kind: r.kind,
                clause: r.clause.clone(),
                origin: (r.line > 0).then(|| format!("{unit_label}:{}", r.line)),
                reason: r.reason.clone(),
            })
            .collect();
        let inferred_summary = inferred_summaries.get(name).cloned();
        out.insert(
            name.clone(),
            TypedFunctionAudit {
                verdict,
                diagnostics,
                presentations: sources.as_ref().map_or_else(Vec::new, |sources| {
                    fn_summary
                        .diagnostics
                        .iter()
                        .map(|d| sources.describe(d, primary))
                        .collect()
                }),
                waiting_obligations,
                inferred_summary,
                refutations,
                contracts_digest: digest.clone(),
            },
        );
    }
    out
}

/// Card **FRAGMENT-SITE-OBLIGATION-ATTRIBUTION**: record structured
/// `(symbol, line, source_line)` waiting-obligation metadata for every
/// symbol-bearing refusal in a Stage 1 typed audit. Refusals without a clear
/// symbol emit no record and remain unattributed (fail-closed).
fn extract_waiting_obligations(
    diagnostics: &[LegacyDiagnostic],
    locations: &SourceLineMap,
    preprocessed_lines: &[&str],
) -> Vec<WaitingObligationRecord> {
    let mut records = Vec::new();
    for (diag_idx, diagnostic) in diagnostics.iter().enumerate() {
        let diagnostic_index = number(diag_idx);
        let line = number(diagnostic.line);
        let source_line = locations
            .original(diagnostic.line)
            .filter(|origin| origin.file == OriginFile::Primary)
            .map_or(0, |origin| number(origin.line));
        let mut push = |family: WaitingObligationFamily, is_place: bool, symbol: String| {
            if symbol.is_empty() {
                return;
            }
            records.push(WaitingObligationRecord {
                diagnostic_index,
                family,
                symbol,
                is_place,
                line,
                source_line,
            });
        };
        match &diagnostic.kind {
            // Violation candidates are not waiting obligations.
            LegacyDiagnosticKind::Leak { .. }
            | LegacyDiagnosticKind::DoubleRelease { .. }
            | LegacyDiagnosticKind::ReleaseAfterEscape { .. }
            | LegacyDiagnosticKind::CustodyConflict { .. }
            | LegacyDiagnosticKind::InvalidRelease { .. }
            | LegacyDiagnosticKind::UseAfterRelease { .. }
            | LegacyDiagnosticKind::KindMismatchedRelease { .. }
            | LegacyDiagnosticKind::UseAfterClose { .. }
            | LegacyDiagnosticKind::CountedUser { .. } => {}
            LegacyDiagnosticKind::UnknownAlias { variable } => {
                if let Some((is_place, sym)) = parse_waiting_symbol_ref(variable) {
                    push(WaitingObligationFamily::UnknownAlias, is_place, sym);
                }
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => {
                if is_identifier(&diagnostic.function) {
                    push(
                        WaitingObligationFamily::SummaryConflict,
                        false,
                        diagnostic.function.clone(),
                    );
                }
            }
            LegacyDiagnosticKind::Unsupported { description } => {
                if let Some(callee) = crate::legacy_c::review_hold::held_call(description)
                    .or_else(|| crate::legacy_c::pin_hold::held_call(description))
                    .or_else(|| crate::legacy_c::caller_frame_hold::held_call(description))
                    .or_else(|| crate::legacy_c::conflict_hold::held_call(description))
                    .or_else(|| crate::legacy_c::refuted_contract::held_call(description))
                    .or_else(|| crate::legacy_c::cell_frames_route::frame_held_call(description))
                    .or_else(|| {
                        crate::retained_by::named_undecided_retention(description)
                            .map(|(callee, _, _)| callee)
                    })
                {
                    if is_identifier(callee) {
                        push(WaitingObligationFamily::HeldCall, false, callee.to_owned());
                    }
                    continue;
                }
                if description.starts_with("C operator `") {
                    continue;
                }
                if description.starts_with("call to uncontracted function `")
                    || description.starts_with("call to `")
                    || description.starts_with("discarded owned result of resource API `")
                    || description.starts_with("arguments beyond the declared parameters of `")
                    || description.starts_with("arguments do not match resource contract for `")
                    || description.starts_with("nested call `")
                {
                    if let Some((false, sym)) = first_quoted_symbol_ref(description)
                        && !is_c_type_operator(&sym)
                    {
                        push(WaitingObligationFamily::CallRefusal, false, sym);
                    }
                    continue;
                }
                if description == "call has an unmodeled formal address or borrowed expression"
                    || description
                        == "resource call with a formal embedded in an unmodeled expression"
                {
                    if let Some(line_text) = diagnostic
                        .line
                        .checked_sub(1)
                        .and_then(|idx| preprocessed_lines.get(idx))
                    {
                        for callee in direct_callees_on_line(line_text) {
                            push(WaitingObligationFamily::CallRefusal, false, callee);
                        }
                    }
                    continue;
                }
                if description.starts_with("store through `") {
                    if let Some((is_place, sym)) = first_quoted_symbol_ref(description) {
                        push(WaitingObligationFamily::IndirectAccess, is_place, sym);
                    }
                    continue;
                }
                if description == "indirect memory access is outside the resource projection"
                    || description == "unrecognized assignment destination"
                    || description == "unsupported assignment expression"
                {
                    if let Some(line_text) = diagnostic
                        .line
                        .checked_sub(1)
                        .and_then(|idx| preprocessed_lines.get(idx))
                    {
                        for field in member_fields_on_line(line_text) {
                            push(WaitingObligationFamily::IndirectAccess, true, field);
                        }
                    }
                    continue;
                }
                // Other symbol-bearing `Unsupported` refusals (e.g., nullable
                // resource or callback/retention checks naming a symbol).
                for (is_place, sym) in quoted_symbol_refs(description) {
                    if !is_place && is_c_type_operator(&sym) {
                        continue;
                    }
                    push(WaitingObligationFamily::OtherRefusal, is_place, sym);
                }
            }
        }
    }
    records.sort();
    records.dedup();
    records
}

fn is_c_type_operator(text: &str) -> bool {
    matches!(
        text,
        "sizeof" | "_Alignof" | "alignof" | "typeof" | "__typeof" | "__typeof__"
    )
}

/// Parse a C identifier or member-access place (`p->field`, `s.field`) into
/// `(is_place, symbol_name)`. Rejects anything with non-identifier syntax.
fn parse_waiting_symbol_ref(span: &str) -> Option<(bool, String)> {
    let span = span.trim();
    let member = span.rfind("->").map(|at| at + 2);
    let member = member.max(span.rfind('.').map(|at| at + 1));
    match member {
        Some(at) => {
            let (base, field) = (&span[..at], span[at..].trim());
            let plain = base
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_->.* ".contains(c));
            (plain && is_identifier(field)).then(|| (true, field.to_owned()))
        }
        None => is_identifier(span).then(|| (false, span.to_owned())),
    }
}

fn quoted_symbol_refs(description: &str) -> Vec<(bool, String)> {
    description
        .split('`')
        .skip(1)
        .step_by(2)
        .filter_map(parse_waiting_symbol_ref)
        .collect()
}

fn first_quoted_symbol_ref(description: &str) -> Option<(bool, String)> {
    description
        .split('`')
        .skip(1)
        .step_by(2)
        .find_map(parse_waiting_symbol_ref)
}

/// Extract member-field names (`-> field` or `. field`) from one analysed C
/// source line. Plain pointer dereferences (`*p`) yield nothing.
fn member_fields_on_line(line_text: &str) -> Vec<String> {
    let (tokens, _) = tokenize_with_conditionals(line_text);
    let mut fields = BTreeSet::new();
    for (idx, token) in tokens.iter().enumerate() {
        let text = token.text.as_str();
        if text == "->"
            && let Some(next) = tokens.get(idx + 1)
            && is_identifier(&next.text)
        {
            fields.insert(next.text.clone());
        } else if text == "-"
            && tokens.get(idx + 1).is_some_and(|next| next.text == ">")
            && let Some(field) = tokens.get(idx + 2)
            && is_identifier(&field.text)
        {
            fields.insert(field.text.clone());
        } else if text == "."
            && idx > 0
            && let Some(prev) = tokens.get(idx - 1)
            && (is_identifier(&prev.text) || prev.text == ")" || prev.text == "]")
            && let Some(field) = tokens.get(idx + 1)
            && is_identifier(&field.text)
        {
            fields.insert(field.text.clone());
        }
    }
    fields.into_iter().collect()
}

/// Extract direct call target identifiers (`callee(`) from one analysed C
/// source line, excluding C keywords, type operators, and member slot calls.
fn direct_callees_on_line(line_text: &str) -> Vec<String> {
    let (tokens, _) = tokenize_with_conditionals(line_text);
    let mut callees = BTreeSet::new();
    for (idx, token) in tokens.iter().enumerate() {
        if is_identifier(&token.text)
            && !is_c_keyword(&token.text)
            && !is_c_type_operator(&token.text)
            && tokens.get(idx + 1).is_some_and(|next| next.text == "(")
            && (idx == 0 || !matches!(tokens[idx - 1].text.as_str(), "." | ">" | "->"))
        {
            callees.insert(token.text.clone());
        }
    }
    callees.into_iter().collect()
}

/// What a unit's fragments need beyond its text to be linked.
struct LinkInput<'a> {
    facts: LinkUnitFacts,
    /// The target the typed results were computed under.
    analysed_target: Option<String>,
    unit: LinkUnitText<'a>,
}

#[allow(clippy::too_many_arguments)]
fn extract_source_with_identity(
    store: &BinaryFragmentStore,
    unit_identity: UnitIdentity,
    source: &str,
    selected: Option<&BTreeSet<&str>>,
    contracts: &ResourceContracts,
    typed_results: &BTreeMap<String, TypedFunctionAudit>,
    unit_gate: Option<UnitGateRecord>,
    mut observations: Result<BTreeMap<String, Vec<SourceObservation>>, String>,
    link: LinkInput<'_>,
    mut symbols: Result<UnitReading, String>,
) -> Result<ExtractionReceipt, String> {
    let target_contracts = TargetContracts::new(contracts, [link.facts.target.as_deref()]);
    let (tokens, conditionals) = tokenize_with_conditionals(source);
    let mut definitions: Vec<String> = function_names(&tokens, &conditionals)
        .definitions()
        .to_vec();
    if let Some(selected) = selected {
        definitions.retain(|name| selected.contains(name.as_str()));
    }

    // Single linear O(T) pass to index every defined function's token span,
    // avoiding O(F * T) rescans of large preprocessed translation units.
    let needed: BTreeSet<&str> = definitions.iter().map(String::as_str).collect();
    let indexed = index_function_spans(&tokens, &needed);

    let mut entries = Vec::with_capacity(definitions.len());
    let mut total_fragment_bytes = 0u64;

    for function in definitions {
        let Some(&(decl_start, body_start, body_end, definition_line)) =
            indexed.spans.get(function.as_str())
        else {
            continue;
        };
        let declared_static_in_tokens = indexed.static_declared.contains(function.as_str());
        let direct_callees = extract_all_direct_callees(&tokens[body_start..=body_end]);
        let fn_tokens = tokens[decl_start..=body_end]
            .iter()
            .map(FragmentToken::from)
            .collect::<Vec<_>>();

        // When full Stage 1 Clang-typed analysis already produced a result for
        // this function, stamp its symbol-scoped contract digest and skip
        // redundant re-lowering via `build_function_cfg`.
        let typed_audit = typed_results.get(&function).cloned().map(|mut audit| {
            audit.contracts_digest = for_target(
                &function_contracts_digest(&function, &direct_callees, contracts),
                link.analysed_target.as_deref(),
            );
            audit
        });
        let (cfg, cfg_refusal) = if typed_audit.is_some() {
            (None, None)
        } else {
            let in_force = target_contracts.of(link.facts.target.as_deref());
            match build_function_cfg(&tokens, &function, in_force) {
                Ok(cfg) => (Some(cfg), None),
                Err(error) => (None, Some(error.to_string())),
            }
        };
        let has_cfg = cfg.is_some() || typed_audit.is_some();
        let source_observations = match &mut observations {
            Ok(rows) => rows.remove(&function).unwrap_or_default(),
            Err(reason) => vec![SourceObservation {
                status: Verdict::Unknown,
                kind: ObservationKind::SourceReviewUnavailable,
                site: unit_identity.unit_label.clone(),
                message: reason.clone(),
            }],
        };
        let mut symbol_table = match &mut symbols {
            Ok(reading) => reading.functions.get_mut(&function).map(|read| {
                let audit = typed_audit.as_ref().map(|audit| AuditFacts {
                    verdict: audit.verdict,
                    diagnostics: &audit.diagnostics,
                    waiting_obligations: &audit.waiting_obligations,
                    has_observations: !source_observations.is_empty(),
                });
                let mut table = read.table.clone();
                attribute(&mut table, audit, &read.locals);
                table
            }),
            Err(_) => None,
        };
        let symbol_table = symbol_table.take().unwrap_or_else(|| {
            let why = match &symbols {
                Ok(_) => "Clang's AST holds no body of this function",
                Err(reason) => reason,
            };
            SymbolTable::from_callee_names(&function, definition_line, &direct_callees, why)
        });
        let linkage = resolve_function_linkage(&function, declared_static_in_tokens, &symbol_table);
        let fragment = FunctionFragment {
            unit_identity: unit_identity.clone(),
            function: function.clone(),
            linkage,
            definition_line,
            direct_callees: direct_callees.clone(),
            tokens: fn_tokens,
            cfg,
            cfg_refusal,
            typed_audit,
            symbols: symbol_table.clone(),
        };
        let (fragment_id, bytes_written) = store.write_function(&fragment)?;
        drop(fragment);
        total_fragment_bytes = total_fragment_bytes.saturating_add(bytes_written);
        entries.push(FunctionManifestEntry {
            source_observations,
            function,
            linkage,
            definition_line,
            direct_callees,
            fragment_id,
            has_cfg,
            symbols: symbol_table,
        });
    }

    // Drop whole-TU tokenization, span index, observations, and raw symbol
    // reading before launching Clang for `fragment_link_facts::standing` so
    // the phases do not stack in memory.
    drop(indexed);
    drop(tokens);
    drop(conditionals);
    drop(observations);
    let extracted = entries.iter().map(|entry| entry.function.clone()).collect();
    let unit_symbols = symbols.map_or_else(
        |reason| UnitSymbols::unread(&reason),
        |reading| reading.into_unit_symbols(&extracted),
    );
    crate::clang_reuse::reclaim_allocator_pages();

    let function_count = entries.len();
    let unit_label = unit_identity.unit_label.clone();
    let unit_contracts_digest = for_target(
        &unit_contracts_digest(&entries, contracts),
        link.facts.target.as_deref(),
    );
    let calls = entries
        .iter()
        .map(|entry| FragmentCalls {
            function: &entry.function,
            external: entry.linkage == FunctionLinkage::External,
            callees: &entry.direct_callees,
        })
        .collect::<Vec<_>>();
    let (link_exports, caller_expectations) =
        crate::fragment_link_facts::standing(&unit_label, &link.facts, &link.unit, &calls);
    let manifest = UnitFragmentManifest {
        unit_identity,
        preprocessing_error: None,
        unit_contracts_digest,
        functions: entries,
        unit_gate,
        member_facts: None,
        sync_facts: None,
        link_exports,
        caller_expectations,
        link_unit: link.facts,
        unit_symbols,
    };
    let manifest_id = store.write_manifest(&manifest)?;
    Ok(ExtractionReceipt {
        unit_label,
        manifest_id,
        function_count,
        total_fragment_bytes,
    })
}

struct IndexedFunctionSpans<'a> {
    spans: std::collections::HashMap<&'a str, (usize, usize, usize, usize)>,
    /// Functions in `needed` that have at least one file-scope declaration or
    /// definition with the `static` storage-class specifier (C11 6.2.2p4).
    static_declared: BTreeSet<&'a str>,
}

/// Single-pass O(T) index of `(decl_start, body_start, body_end, definition_line)`
/// and file-scope `static` declarations for every function name in `needed`
/// at file scope (brace depth 0).
fn index_function_spans<'a>(
    tokens: &'a [Token],
    needed: &BTreeSet<&str>,
) -> IndexedFunctionSpans<'a> {
    let mut spans = std::collections::HashMap::with_capacity(needed.len());
    let mut static_declared = BTreeSet::new();
    if needed.is_empty() {
        return IndexedFunctionSpans {
            spans,
            static_declared,
        };
    }
    let mut item_start = 0usize;
    let mut paren_depth = 0usize;
    let mut index = 0usize;
    let len = tokens.len();
    while index < len {
        match tokens[index].text.as_str() {
            ";" if paren_depth == 0 => {
                item_start = index + 1;
                index += 1;
            }
            "(" => {
                paren_depth += 1;
                index += 1;
            }
            ")" => {
                paren_depth = paren_depth.saturating_sub(1);
                index += 1;
            }
            "{" if paren_depth == 0 => {
                if let Some(close) = matching(tokens, index, "{", "}") {
                    item_start = close + 1;
                    index = close + 1;
                } else {
                    break;
                }
            }
            name if paren_depth == 0
                && needed.contains(name)
                && tokens.get(index + 1).map(|t| t.text.as_str()) == Some("(") =>
            {
                if let Some(paren_close) = matching(tokens, index + 1, "(", ")") {
                    if has_static_storage_class(&tokens[item_start..index]) {
                        static_declared.insert(name);
                    }
                    if tokens.get(paren_close + 1).map(|t| t.text.as_str()) == Some("{")
                        && let Some(body_end) = matching(tokens, paren_close + 1, "{", "}")
                    {
                        spans.entry(name).or_insert((
                            item_start,
                            paren_close + 1,
                            body_end,
                            tokens[index].line,
                        ));
                        item_start = body_end + 1;
                        index = body_end + 1;
                        continue;
                    }
                    index = paren_close + 1;
                    continue;
                }
                index += 1;
            }
            _ => {
                index += 1;
            }
        }
    }
    IndexedFunctionSpans {
        spans,
        static_declared,
    }
}

/// Returns whether a file-scope declaration prefix (before the declarator name)
/// carries the `static` storage-class specifier at parenthesis/bracket depth 0
/// and is not inside an initializer expression.
fn has_static_storage_class(decl_prefix: &[Token]) -> bool {
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut saw_static = false;
    for token in decl_prefix {
        match token.text.as_str() {
            "(" => paren_depth += 1,
            ")" => paren_depth = paren_depth.saturating_sub(1),
            "[" => bracket_depth += 1,
            "]" => bracket_depth = bracket_depth.saturating_sub(1),
            "=" if paren_depth == 0 && bracket_depth == 0 => return false,
            "static" if paren_depth == 0 && bracket_depth == 0 => saw_static = true,
            _ => {}
        }
    }
    saw_static
}

/// Resolve a function's export linkage from all declarations of the unit:
/// both the file-scope token scan and Clang's symbol table. Fail-closed: if
/// either reading reports internal linkage, the export is `Internal`.
fn resolve_function_linkage(
    function: &str,
    declared_static_in_tokens: bool,
    symbol_table: &SymbolTable,
) -> FunctionLinkage {
    let internal_in_symbols = symbol_table.defined.iter().any(|defined| {
        defined.binding == Binding::Internal
            && matches!(&defined.symbol, Symbol::Function(name) if name == function)
    });
    if declared_static_in_tokens || internal_in_symbols {
        FunctionLinkage::Internal
    } else {
        FunctionLinkage::External
    }
}

fn extract_all_direct_callees(body_tokens: &[Token]) -> Vec<String> {
    let mut callees = BTreeSet::new();
    for index in 0..body_tokens.len().saturating_sub(1) {
        if body_tokens[index + 1].text != "(" {
            continue;
        }
        let name = body_tokens[index].text.as_str();
        if is_identifier(name) && !is_c_keyword(name) {
            callees.insert(name.to_owned());
        }
    }
    callees.into_iter().collect()
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_c_keyword(text: &str) -> bool {
    matches!(
        text,
        "if" | "else"
            | "while"
            | "for"
            | "do"
            | "switch"
            | "case"
            | "default"
            | "return"
            | "sizeof"
            | "_Alignof"
            | "alignof"
            | "typeof"
            | "__typeof__"
            | "_Generic"
            | "_Static_assert"
            | "static_assert"
            | "goto"
            | "break"
            | "continue"
    )
}

#[cfg(test)]
mod gate_tests {
    use super::*;

    fn audit(verdict: Verdict) -> TypedFunctionAudit {
        TypedFunctionAudit {
            verdict,
            diagnostics: Vec::new(),
            presentations: Vec::new(),
            waiting_obligations: Vec::new(),
            inferred_summary: Some(ResourceFunctionContract::default()),
            refutations: Vec::new(),
            contracts_digest: String::new(),
        }
    }

    /// Rule 110: the floor joins, never lowers; an unlisted or untyped
    /// function is `Unknown`; a demoted function exports no summary.
    #[test]
    fn a_gate_floors_every_defined_function() {
        let typed = BTreeMap::from([
            ("kept".to_owned(), audit(Verdict::Safe)),
            ("demoted".to_owned(), audit(Verdict::Safe)),
            ("worse".to_owned(), audit(Verdict::Unsafe)),
            ("unlisted".to_owned(), audit(Verdict::Safe)),
        ]);
        let gate = UnitGate {
            unit: None,
            functions: BTreeMap::from([
                ("kept".to_owned(), (Verdict::Safe, Vec::new())),
                (
                    "demoted".to_owned(),
                    (
                        Verdict::Unknown,
                        vec![(4, "certificate refused".to_owned())],
                    ),
                ),
                ("worse".to_owned(), (Verdict::Unknown, Vec::new())),
                ("untyped".to_owned(), (Verdict::Safe, Vec::new())),
            ]),
        };
        let definitions = ["kept", "demoted", "worse", "unlisted", "untyped"]
            .map(str::to_owned)
            .to_vec();
        let gated = apply_gate(typed, &gate, &definitions);
        assert_eq!(gated["kept"].verdict, Verdict::Safe);
        assert!(gated["kept"].inferred_summary.is_some());
        assert_eq!(gated["demoted"].verdict, Verdict::Unknown);
        assert!(gated["demoted"].inferred_summary.is_none());
        assert_eq!(
            gated["demoted"].diagnostics,
            [(4, "certificate refused".to_owned())]
        );
        assert_eq!(gated["worse"].verdict, Verdict::Unsafe);
        assert_eq!(gated["unlisted"].verdict, Verdict::Unknown);
        assert_eq!(gated["untyped"].verdict, Verdict::Unknown);
    }

    fn temp_store(label: &str) -> (PathBuf, BinaryFragmentStore) {
        static NEXT_DIR: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qcore-flw1-{label}-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed),
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp fragment store dir");
        let store =
            BinaryFragmentStore::new(&dir, MAX_OBJECT_BYTES).expect("create fragment store");
        (dir, store)
    }

    #[test]
    fn schema_v15_manifest_round_trip_preserves_link_standing_and_facts() {
        use crate::fragment_link_standing::FragmentCallSignature;
        use crate::sync_run_facts::SiteDecision;

        let (dir, store) = temp_store("v15-roundtrip");
        let identity = UnitIdentity {
            unit_label: "src/worker.c".to_owned(),
            source_path: "src/worker.c".to_owned(),
            raw_source_sha256: "a".repeat(64),
            preprocessed_sha256: Some("b".repeat(64)),
            compile_task_sha256: "cfg-01".to_owned(),
            dialect: "C11".to_owned(),
        };

        let member_facts = RunMemberFacts::new(
            Vec::new(),
            BTreeMap::from([("src/extra.cpp".to_owned(), "non-C unit".to_owned())]),
        );
        let encoded_member_facts =
            UnitFragmentManifest::encode_member_facts(&member_facts).expect("encode member_facts");

        let sync_facts = RunSyncFacts::from_verdicts(
            [("worker_run", "loop_close", SiteDecision::Discharged)],
            [("worker_run", "cond_wait", SiteDecision::Discharged)],
            ["10p".to_owned()],
        );

        let link_exports = BTreeMap::from([
            (
                "worker_run".to_owned(),
                CalleeExportStanding {
                    symbol: "worker_run".to_owned(),
                    unit_label: "src/worker.c".to_owned(),
                    config_id: "cfg-01".to_owned(),
                    external_linkage: true,
                    binding: None,
                    defined_signature: Some(FragmentCallSignature::canonical(
                        "int",
                        ["void *"],
                        false,
                    )),
                },
            ),
            (
                "worker_helper".to_owned(),
                CalleeExportStanding {
                    symbol: "worker_helper".to_owned(),
                    unit_label: "src/worker.c".to_owned(),
                    config_id: "cfg-01".to_owned(),
                    external_linkage: false,
                    binding: None,
                    defined_signature: None,
                },
            ),
        ]);

        let caller_expectations = BTreeMap::from([(
            "worker_run".to_owned(),
            vec![CallerLinkExpectation {
                callee: "external_sink".to_owned(),
                declared_signature: Some(FragmentCallSignature::canonical(
                    "void",
                    ["const char *"],
                    false,
                )),
                config_id: "cfg-01".to_owned(),
            }],
        )]);

        let manifest = UnitFragmentManifest {
            unit_identity: identity,
            preprocessing_error: None,
            unit_contracts_digest: "c".repeat(64),
            functions: Vec::new(),
            unit_gate: None,
            member_facts: Some(encoded_member_facts),
            sync_facts: Some(sync_facts),
            link_exports,
            caller_expectations,
            link_unit: LinkUnitFacts::default(),
            unit_symbols: UnitSymbols::default(),
        };

        let manifest_id = store.write_manifest(&manifest).expect("write v15 manifest");
        let loaded = store
            .read_manifest(&manifest_id)
            .expect("read v15 manifest");
        assert_eq!(loaded, manifest);

        let decoded_member = loaded
            .decode_member_facts()
            .expect("decode member_facts")
            .expect("member_facts present");
        assert_eq!(decoded_member.unread, member_facts.unread);
        assert!(decoded_member.units.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_v14_frame_is_refused_fail_closed() {
        let (dir, store) = temp_store("v14-refused");
        let identity = UnitIdentity {
            unit_label: "src/legacy.c".to_owned(),
            source_path: "src/legacy.c".to_owned(),
            raw_source_sha256: "1".repeat(64),
            preprocessed_sha256: None,
            compile_task_sha256: "cfg-legacy".to_owned(),
            dialect: "C11".to_owned(),
        };
        let manifest = UnitFragmentManifest {
            unit_identity: identity,
            preprocessing_error: None,
            unit_contracts_digest: String::new(),
            functions: Vec::new(),
            unit_gate: None,
            member_facts: None,
            sync_facts: None,
            link_exports: BTreeMap::new(),
            caller_expectations: BTreeMap::new(),
            link_unit: LinkUnitFacts::default(),
            unit_symbols: UnitSymbols::default(),
        };

        let mut frame = store
            .encode_frame(BinaryObjectKind::UnitManifest, &manifest)
            .expect("encode current frame");
        assert_eq!(
            u32::from_le_bytes([frame[9], frame[10], frame[11], frame[12]]),
            FRAGMENT_SCHEMA_VERSION
        );
        // Downgrade the schema header to v14 and verify fail-closed refusal.
        frame[9..13].copy_from_slice(&14u32.to_le_bytes());

        let err = store
            .decode_frame::<UnitFragmentManifest>(&frame, BinaryObjectKind::UnitManifest)
            .expect_err("v14 frame must be refused fail-closed");
        assert!(
            err.contains("unsupported binary .qc schema version: 14"),
            "unexpected error: {err}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn format_v1_frame_header_is_refused_fail_closed() {
        let (dir, store) = temp_store("fmt-v1-refused");
        let identity = UnitIdentity {
            unit_label: "src/legacy_fmt.c".to_owned(),
            source_path: "src/legacy_fmt.c".to_owned(),
            raw_source_sha256: "2".repeat(64),
            preprocessed_sha256: None,
            compile_task_sha256: "cfg-legacy-fmt".to_owned(),
            dialect: "C11".to_owned(),
        };
        let manifest = UnitFragmentManifest {
            unit_identity: identity,
            preprocessing_error: None,
            unit_contracts_digest: String::new(),
            functions: Vec::new(),
            unit_gate: None,
            member_facts: None,
            sync_facts: None,
            link_exports: BTreeMap::new(),
            caller_expectations: BTreeMap::new(),
            link_unit: LinkUnitFacts::default(),
            unit_symbols: UnitSymbols::default(),
        };

        let mut frame = store
            .encode_frame(BinaryObjectKind::UnitManifest, &manifest)
            .expect("encode v2/v15 frame");
        assert_eq!(u16::from_be_bytes([frame[2], frame[3]]), 2);
        // Downgrade the container format version header to v1 and verify fail-closed refusal.
        frame[2..4].copy_from_slice(&1u16.to_be_bytes());

        let err = store
            .decode_frame::<UnitFragmentManifest>(&frame, BinaryObjectKind::UnitManifest)
            .expect_err("v1 format header must be refused fail-closed");
        assert!(
            err.contains("unsupported binary .qc format version: 1"),
            "unexpected error: {err}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_source_unit_populates_link_exports_from_extracted_functions() {
        let (dir, store) = temp_store("extract-link-exports");
        let source = r#"
static int helper(void) { return 0; }
int public_api(void) { return helper(); }
"#;
        let contracts = ResourceContracts::default();
        let receipt = extract_source_unit(
            &store,
            "src/sample.c",
            "src/sample.c",
            source,
            CCompilerDialect::C11,
            &contracts,
        )
        .expect("extract source unit");

        let manifest = store
            .read_manifest(&receipt.manifest_id)
            .expect("read extracted manifest");
        assert_eq!(manifest.link_exports.len(), 2);

        let helper = manifest
            .link_exports
            .get("helper")
            .expect("helper export standing");
        assert_eq!(helper.symbol, "helper");
        assert_eq!(helper.unit_label, "src/sample.c");
        // The link configuration, not the file's own compile task.
        assert_eq!(helper.config_id, manifest.link_unit.config_id());
        assert_ne!(helper.config_id, manifest.unit_identity.compile_task_sha256);
        assert!(!helper.external_linkage);
        assert_eq!(helper.defined_signature, None);

        let public_api = manifest
            .link_exports
            .get("public_api")
            .expect("public_api export standing");
        assert_eq!(public_api.symbol, "public_api");
        assert_eq!(public_api.unit_label, "src/sample.c");
        assert_eq!(public_api.config_id, helper.config_id);
        assert!(public_api.external_linkage);
        if crate::clang_command().is_ok() {
            let signature = public_api.defined_signature.as_ref().expect("Clang's type");
            assert_eq!(signature.return_type, "int");
            assert!(signature.param_types.is_empty() && !signature.variadic);
        }

        assert!(manifest.member_facts.is_none());
        assert!(manifest.sync_facts.is_none());
        assert!(manifest.caller_expectations.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    fn sample_manifest_entry(function: &str, direct_callees: &[&str]) -> FunctionManifestEntry {
        FunctionManifestEntry {
            source_observations: Vec::new(),
            function: function.to_owned(),
            linkage: FunctionLinkage::External,
            definition_line: 1,
            direct_callees: direct_callees.iter().map(|s| (*s).to_owned()).collect(),
            fragment_id: ObjectId::try_from("a".repeat(64)).expect("valid object id"),
            has_cfg: true,
            symbols: SymbolTable::default(),
        }
    }

    #[test]
    fn quant_variants_contract_changes_both_function_and_unit_digests() {
        use qcore_schemas::quant_variant_contract::{
            QuantVariantArm, QuantVariantContract, QuantVariantFragment,
        };
        use qcore_schemas::relational_post::{RelationOp, ReturnRelation};

        let callees = vec!["callee_qv".to_owned()];
        let manifest_entries = vec![sample_manifest_entry("caller", &["callee_qv"])];

        let mut contracts = ResourceContracts::default();
        let fn_before = function_contracts_digest("caller", &callees, &contracts);
        let unit_before = unit_contracts_digest(&manifest_entries, &contracts);

        // Adding a quant_variant contract on a consulted callee must invalidate both digests.
        let qv_v1 = QuantVariantContract {
            subject_param: Some(0),
            arms: vec![
                QuantVariantArm {
                    relation: ReturnRelation {
                        op: RelationOp::Eq,
                        constant: 0,
                    },
                    fragment: QuantVariantFragment::Out {
                        param: 0,
                        nullable: false,
                    },
                },
                QuantVariantArm {
                    relation: ReturnRelation {
                        op: RelationOp::Ne,
                        constant: 0,
                    },
                    fragment: QuantVariantFragment::None,
                },
            ],
            base_contract: ResourceFunctionContract::default(),
        };
        contracts.insert_quant_variant("callee_qv", qv_v1);
        let fn_after_add = function_contracts_digest("caller", &callees, &contracts);
        let unit_after_add = unit_contracts_digest(&manifest_entries, &contracts);
        assert_ne!(fn_before, fn_after_add);
        assert_ne!(unit_before, unit_after_add);

        // Mutating the quant_variant contract on the consulted callee must invalidate both again.
        let qv_v2 = QuantVariantContract {
            subject_param: Some(0),
            arms: vec![
                QuantVariantArm {
                    relation: ReturnRelation {
                        op: RelationOp::Eq,
                        constant: 0,
                    },
                    fragment: QuantVariantFragment::Written { param: 0 },
                },
                QuantVariantArm {
                    relation: ReturnRelation {
                        op: RelationOp::Ne,
                        constant: 0,
                    },
                    fragment: QuantVariantFragment::None,
                },
            ],
            base_contract: ResourceFunctionContract::default(),
        };
        contracts.insert_quant_variant("callee_qv", qv_v2);
        let fn_after_mutate = function_contracts_digest("caller", &callees, &contracts);
        let unit_after_mutate = unit_contracts_digest(&manifest_entries, &contracts);
        assert_ne!(fn_after_add, fn_after_mutate);
        assert_ne!(unit_after_add, unit_after_mutate);

        // Adding a quant_variant contract on an unrelated symbol must not change either digest.
        contracts.insert_quant_variant(
            "unrelated_callee",
            QuantVariantContract {
                subject_param: Some(0),
                arms: vec![
                    QuantVariantArm {
                        relation: ReturnRelation {
                            op: RelationOp::Eq,
                            constant: 0,
                        },
                        fragment: QuantVariantFragment::Custody { param: 0 },
                    },
                    QuantVariantArm {
                        relation: ReturnRelation {
                            op: RelationOp::Ne,
                            constant: 0,
                        },
                        fragment: QuantVariantFragment::None,
                    },
                ],
                base_contract: ResourceFunctionContract::default(),
            },
        );
        assert_eq!(
            fn_after_mutate,
            function_contracts_digest("caller", &callees, &contracts)
        );
        assert_eq!(
            unit_after_mutate,
            unit_contracts_digest(&manifest_entries, &contracts)
        );
    }

    #[test]
    fn written_on_return_contract_changes_both_function_and_unit_digests() {
        use qcore_schemas::relational_post::{RelationOp, ReturnRelation, WrittenOnReturn};

        let callees = vec!["callee_wor".to_owned()];
        let manifest_entries = vec![sample_manifest_entry("caller", &["callee_wor"])];

        let mut contracts = ResourceContracts::default();
        let fn_before = function_contracts_digest("caller", &callees, &contracts);
        let unit_before = unit_contracts_digest(&manifest_entries, &contracts);

        // Adding a written_on_return contract on a consulted callee must invalidate both digests.
        contracts.insert_written_on_return(
            "callee_wor",
            vec![WrittenOnReturn {
                parameter: 0,
                relation: ReturnRelation {
                    op: RelationOp::Eq,
                    constant: 0,
                },
                byte_count_parameter: None,
            }],
        );
        let fn_after_add = function_contracts_digest("caller", &callees, &contracts);
        let unit_after_add = unit_contracts_digest(&manifest_entries, &contracts);
        assert_ne!(fn_before, fn_after_add);
        assert_ne!(unit_before, unit_after_add);

        // Mutating the written_on_return contract on the consulted callee must invalidate both again.
        contracts.insert_written_on_return(
            "callee_wor",
            vec![WrittenOnReturn {
                parameter: 1,
                relation: ReturnRelation {
                    op: RelationOp::Ge,
                    constant: 0,
                },
                byte_count_parameter: None,
            }],
        );
        let fn_after_mutate = function_contracts_digest("caller", &callees, &contracts);
        let unit_after_mutate = unit_contracts_digest(&manifest_entries, &contracts);
        assert_ne!(fn_after_add, fn_after_mutate);
        assert_ne!(unit_after_add, unit_after_mutate);

        // Adding a written_on_return contract on an unrelated symbol must not change either digest.
        contracts.insert_written_on_return(
            "unrelated_callee",
            vec![WrittenOnReturn {
                parameter: 0,
                relation: ReturnRelation {
                    op: RelationOp::Eq,
                    constant: 0,
                },
                byte_count_parameter: None,
            }],
        );
        assert_eq!(
            fn_after_mutate,
            function_contracts_digest("caller", &callees, &contracts)
        );
        assert_eq!(
            unit_after_mutate,
            unit_contracts_digest(&manifest_entries, &contracts)
        );
    }

    #[test]
    fn symbol_reader_uses_frontend_input_for_prefix_map_builtin_file() {
        use crate::fragment_symbols::{OpenCause, Symbol, SymbolKind};
        use crate::legacy_c::{LegacyFunctionScope, prepare_translation_unit};

        if crate::clang_command().is_err() {
            return;
        }

        let (dir, store) = temp_store("symbol-reader-frontend-input");
        let src_dir = dir.join("src");
        fs::create_dir_all(&src_dir).expect("create src dir");

        let spelled = "src/mapped_unit.c";
        let positive_source = format!(
            "_Static_assert(__builtin_strlen(__builtin_FILE()) == {} \
             && __builtin_FILE()[0] == 's' \
             && __builtin_FILE()[4] == 'm' \
             && __builtin_FILE()[16] == 'c', \"mapped file\");\n\
             extern int mapped_callee(void);\n\
             int probe(void) {{ return mapped_callee(); }}\n",
            spelled.len()
        );
        fs::write(dir.join(spelled), &positive_source).expect("write mapped unit");

        let unit = C11TranslationUnit {
            source: &positive_source,
            dialect: CCompilerDialect::C11,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            input: CSourceInput::DeclaredFile {
                spelled: spelled.to_owned(),
                directory: dir.clone(),
            },
            ..Default::default()
        };
        let prepared = prepare_translation_unit(&unit);
        assert!(
            prepared.preprocessed_source().is_ok(),
            "prefix-map unit must be admitted: {:?}",
            prepared.preprocessed_source()
        );

        let contracts = ResourceContracts::default();
        let receipt = extract_prepared_unit(&store, prepared, spelled, "cfg-map", &contracts)
            .expect("extract prepared unit");
        let manifest = store
            .read_manifest(&receipt.manifest_id)
            .expect("read manifest");

        assert!(manifest.preprocessing_error.is_none());
        assert!(
            manifest.unit_symbols.open.is_empty(),
            "symbol reader must fold __builtin_FILE to {spelled}, not <stdin>: {:?}",
            manifest.unit_symbols.open
        );
        assert!(manifest.unit_symbols.complete_for(SymbolKind::Function));
        assert!(
            manifest
                .unit_symbols
                .defined
                .iter()
                .any(|d| d.symbol == Symbol::Function("probe".to_owned()))
        );
        let probe = manifest
            .functions
            .iter()
            .find(|entry| entry.function == "probe")
            .expect("probe manifest entry");
        assert!(
            probe.symbols.open.is_empty(),
            "probe fragment symbols must be complete: {:?}",
            probe.symbols.open
        );
        assert!(
            probe
                .symbols
                .undefined
                .iter()
                .any(|u| u.symbol == Symbol::Function("mapped_callee".to_owned()))
        );

        // Fail-closed negative control 1: a declared-file unit asserting
        // `__builtin_FILE()` is `<stdin>` must be rejected by `read_unit` and
        // by preparation rather than folding to `<stdin>`.
        let stdin_assert_source = "_Static_assert(__builtin_strlen(__builtin_FILE()) == 7 \
             && __builtin_FILE()[0] == '<', \"stdin\");\n\
             int probe(void) { return 0; }\n";
        let stdin_read = read_unit(
            &C11TranslationUnit {
                source: stdin_assert_source,
                dialect: CCompilerDialect::C11,
                input: CSourceInput::DeclaredFile {
                    spelled: spelled.to_owned(),
                    directory: dir.clone(),
                },
                ..Default::default()
            },
            None,
        );
        assert!(
            stdin_read.is_err(),
            "read_unit with DeclaredFile must not fold __builtin_FILE to <stdin>"
        );

        // Fail-closed negative control 2: an anonymous unit naming
        // `__builtin_FILE()` must be refused fail-closed and leave
        // `unit_symbols` unread.
        let anon_unit = C11TranslationUnit {
            source: stdin_assert_source,
            dialect: CCompilerDialect::C11,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            input: CSourceInput::AnonymousText,
            ..Default::default()
        };
        let anon_prepared = prepare_translation_unit(&anon_unit);
        assert!(
            anon_prepared.preprocessed_source().is_err(),
            "anonymous unit with __builtin_FILE must be refused fail-closed"
        );
        let anon_receipt =
            extract_prepared_unit(&store, anon_prepared, "<anonymous>", "cfg-anon", &contracts)
                .expect("extract refused anonymous unit");
        let anon_manifest = store
            .read_manifest(&anon_receipt.manifest_id)
            .expect("read anonymous manifest");
        assert!(anon_manifest.preprocessing_error.is_some());
        assert!(
            !anon_manifest
                .unit_symbols
                .complete_for(SymbolKind::Function)
        );
        assert!(
            anon_manifest
                .unit_symbols
                .open
                .iter()
                .any(|mark| mark.cause == OpenCause::UnitUnread)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prior_static_declaration_makes_export_linkage_internal() {
        // Card LINKER-EXPORT-LINKAGE-FROM-ALL-DECLARATIONS: C11 6.2.2p4 gives
        // internal linkage when a prior file-scope declaration says `static`,
        // even when the definition omits `static`. Negative controls verify
        // genuine external linkage (including C99 `[static 4]` array params).
        let (dir, store) = temp_store("linkage-all-decls");
        let source = r#"
static int prior_static(void);
int prior_static(void) { return 1; }

static int prior_static_then_extern(void);
extern int prior_static_then_extern(void);
int prior_static_then_extern(void) { return 2; }

static int direct_static(void) { return 3; }

int genuine_ext(void);
int genuine_ext(void) { return 4; }

extern int explicit_ext(void);
int explicit_ext(void) { return 5; }

int bare_ext(void) { return 6; }

int array_param_ext(int n, int v[static 4]) { return n + v[0]; }
"#;
        let contracts = ResourceContracts::default();
        let receipt = extract_source_unit(
            &store,
            "src/linkage.c",
            "src/linkage.c",
            source,
            CCompilerDialect::C11,
            &contracts,
        )
        .expect("extract source unit");

        let manifest = store
            .read_manifest(&receipt.manifest_id)
            .expect("read manifest");

        let has_clang = crate::clang_command().is_ok();
        let expected_internal = ["prior_static", "prior_static_then_extern", "direct_static"];
        let expected_external = ["genuine_ext", "explicit_ext", "bare_ext", "array_param_ext"];

        for name in expected_internal {
            let entry = manifest
                .functions
                .iter()
                .find(|entry| entry.function == name)
                .unwrap_or_else(|| panic!("missing manifest entry for {name}"));
            assert_eq!(
                entry.linkage,
                FunctionLinkage::Internal,
                "{name} must have Internal linkage in manifest"
            );
            let fragment = store
                .read_function(&entry.fragment_id)
                .expect("read fragment");
            assert_eq!(
                fragment.linkage,
                FunctionLinkage::Internal,
                "{name} must have Internal linkage in fragment"
            );
            let export = manifest
                .link_exports
                .get(name)
                .unwrap_or_else(|| panic!("missing link_export for {name}"));
            assert!(
                !export.external_linkage,
                "{name} must not have external_linkage in link_exports"
            );
            if has_clang {
                let defined = manifest
                    .unit_symbols
                    .defined
                    .iter()
                    .find(|d| d.symbol == Symbol::Function(name.to_owned()))
                    .unwrap_or_else(|| panic!("missing unit_symbols entry for {name}"));
                assert_eq!(defined.binding, Binding::Internal);
            }
        }

        for name in expected_external {
            let entry = manifest
                .functions
                .iter()
                .find(|entry| entry.function == name)
                .unwrap_or_else(|| panic!("missing manifest entry for {name}"));
            assert_eq!(
                entry.linkage,
                FunctionLinkage::External,
                "{name} must have External linkage in manifest"
            );
            let fragment = store
                .read_function(&entry.fragment_id)
                .expect("read fragment");
            assert_eq!(
                fragment.linkage,
                FunctionLinkage::External,
                "{name} must have External linkage in fragment"
            );
            let export = manifest
                .link_exports
                .get(name)
                .unwrap_or_else(|| panic!("missing link_export for {name}"));
            assert!(
                export.external_linkage,
                "{name} must have external_linkage in link_exports"
            );
            if has_clang {
                let defined = manifest
                    .unit_symbols
                    .defined
                    .iter()
                    .find(|d| d.symbol == Symbol::Function(name.to_owned()))
                    .unwrap_or_else(|| panic!("missing unit_symbols entry for {name}"));
                assert_eq!(defined.binding, Binding::External);
            }
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_function_linkage_is_fail_closed_across_token_and_symbol_readings() {
        use crate::fragment_symbols::{DefinedSymbol, DefinitionForm};

        let table_with_binding = |name: &str, binding: Binding| SymbolTable {
            defined: vec![DefinedSymbol {
                symbol: Symbol::Function(name.to_owned()),
                binding,
                form: DefinitionForm::FunctionBody,
                line: 1,
                link_name: None,
                uses: Vec::new(),
            }],
            undefined: Vec::new(),
            obligations: Vec::new(),
            open: Vec::new(),
        };

        // Either reading reporting internal linkage yields Internal (fail-closed).
        assert_eq!(
            resolve_function_linkage("f", false, &table_with_binding("f", Binding::Internal)),
            FunctionLinkage::Internal
        );
        assert_eq!(
            resolve_function_linkage("f", true, &table_with_binding("f", Binding::NotShown)),
            FunctionLinkage::Internal
        );
        assert_eq!(
            resolve_function_linkage("f", true, &table_with_binding("f", Binding::External)),
            FunctionLinkage::Internal
        );
        // Genuine external linkage when neither reading reports internal.
        assert_eq!(
            resolve_function_linkage("f", false, &table_with_binding("f", Binding::External)),
            FunctionLinkage::External
        );

        // Token-level all-declaration scan handles multi-declarator prototypes
        // and ignores parameter names inside another function's prototype.
        let source = r#"
static int a(void), multi_static(void);
int multi_static(void) { return 1; }
static int holder(int param_fn(void));
int param_fn(void) { return 2; }
int array_param(int n, int v[static 4]) { return n + v[0]; }
"#;
        let (tokens, _) = tokenize_with_conditionals(source);
        let needed: BTreeSet<&str> = ["multi_static", "param_fn", "array_param"]
            .into_iter()
            .collect();
        let indexed = index_function_spans(&tokens, &needed);
        assert!(indexed.static_declared.contains("multi_static"));
        assert!(!indexed.static_declared.contains("param_fn"));
        assert!(!indexed.static_declared.contains("array_param"));
    }

    #[test]
    fn extract_waiting_obligations_records_every_refusal_family_and_skips_symbol_free_refusals() {
        use crate::legacy_c::map_marked_preprocessing;

        let preprocessed = "\
void *p = make();
held_api(p);
b->ptr = q;
*raw = 1;
__asm__ volatile(\"\" ::: \"memory\");
formal_call(&p);
";
        let marked = format!("# 10 \"unit.c\"\n{preprocessed}");
        let locations = map_marked_preprocessing(&marked, preprocessed);
        let lines: Vec<&str> = preprocessed.lines().collect();

        let diagnostics = vec![
            // 0: CallRefusal (uncontracted)
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 1,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: "call to uncontracted function `make`".to_owned(),
                },
            },
            // 1: HeldCall (review hold)
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 2,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: crate::legacy_c::review_hold::hold_description("held_api"),
                },
            },
            // 2: IndirectAccess (member write with no symbol in prose)
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 3,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: "indirect memory access is outside the resource projection"
                        .to_owned(),
                },
            },
            // 3: Negative control — plain local dereference has no symbol
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 4,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: "indirect memory access is outside the resource projection"
                        .to_owned(),
                },
            },
            // 4: Negative control — inline assembly has no symbol
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 5,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: "inline assembly is outside the resource projection".to_owned(),
                },
            },
            // 5: CallRefusal with no callee in prose
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 6,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: "call has an unmodeled formal address or borrowed expression"
                        .to_owned(),
                },
            },
            // 6: UnknownAlias (global)
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 1,
                kind: LegacyDiagnosticKind::UnknownAlias {
                    variable: "g_box".to_owned(),
                },
            },
            // 7: UnknownAlias (member place)
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 3,
                kind: LegacyDiagnosticKind::UnknownAlias {
                    variable: "b->ptr".to_owned(),
                },
            },
            // 8: SummaryConflict
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 1,
                kind: LegacyDiagnosticKind::SummaryConflict {
                    inferred: Box::new(ResourceFunctionContract::default()),
                    declared: Box::new(ResourceFunctionContract::default()),
                },
            },
            // 9: Negative control — violation candidate is not a waiting obligation
            LegacyDiagnostic {
                function: "f".to_owned(),
                line: 1,
                kind: LegacyDiagnosticKind::Leak {
                    acquisition_line: 1,
                },
            },
        ];

        let records = extract_waiting_obligations(&diagnostics, &locations, &lines);
        assert_eq!(
            records,
            vec![
                WaitingObligationRecord {
                    diagnostic_index: 0,
                    family: WaitingObligationFamily::CallRefusal,
                    symbol: "make".to_owned(),
                    is_place: false,
                    line: 1,
                    source_line: 10,
                },
                WaitingObligationRecord {
                    diagnostic_index: 1,
                    family: WaitingObligationFamily::HeldCall,
                    symbol: "held_api".to_owned(),
                    is_place: false,
                    line: 2,
                    source_line: 11,
                },
                WaitingObligationRecord {
                    diagnostic_index: 2,
                    family: WaitingObligationFamily::IndirectAccess,
                    symbol: "ptr".to_owned(),
                    is_place: true,
                    line: 3,
                    source_line: 12,
                },
                WaitingObligationRecord {
                    diagnostic_index: 5,
                    family: WaitingObligationFamily::CallRefusal,
                    symbol: "formal_call".to_owned(),
                    is_place: false,
                    line: 6,
                    source_line: 15,
                },
                WaitingObligationRecord {
                    diagnostic_index: 6,
                    family: WaitingObligationFamily::UnknownAlias,
                    symbol: "g_box".to_owned(),
                    is_place: false,
                    line: 1,
                    source_line: 10,
                },
                WaitingObligationRecord {
                    diagnostic_index: 7,
                    family: WaitingObligationFamily::UnknownAlias,
                    symbol: "ptr".to_owned(),
                    is_place: true,
                    line: 3,
                    source_line: 12,
                },
                WaitingObligationRecord {
                    diagnostic_index: 8,
                    family: WaitingObligationFamily::SummaryConflict,
                    symbol: "f".to_owned(),
                    is_place: false,
                    line: 1,
                    source_line: 10,
                },
            ]
        );
    }
}
