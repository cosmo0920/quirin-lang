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

//! Card **CROSS-MODULE-POINTER-PLACE-IDENTITY** — shared cross-unit identity
//! for C record fields and linked global variables.
//!
//! Per `docs/plans/fragment-linking/README.md` and rule 40 (`LINK-STANDING`),
//! matching a C symbol name or record tag across translation units is never
//! sufficient to identify a pointer place:
//!
//! 1. **Record-field place identity** ([`PointerPlaceIdentity::RecordField`])
//!    names a `(record_tag, field_path)` within a C `struct` whose layout agrees
//!    **transitively** across the two units under Clang's canonical layout
//!    rules (`LINK-STANDING-INDIRECT-RECORD-IDENTITY`): every record reachable
//!    from the root record — whether embedded directly or reached through a
//!    member pointer — must have a complete, unambiguous, identical canonical
//!    layout in both units.
//! 2. **Global variable place identity** ([`PointerPlaceIdentity::Global`])
//!    names a single statically linked, strong external global definition shared
//!    by the units of one linked program, together with transitive layout
//!    agreement for any tagged records referenced by its type.
//! 3. **Fail-closed refusals** ([`PlaceIdentityRefusal`]): refuses layout
//!    differences (direct or transitive), tags compared by name only without a
//!    complete layout, ambiguous layouts, unions, anonymous records,
//!    bit-fields, record casts, static/weak/common or missing/duplicate global
//!    definitions, dynamic relocations, and target/config/type mismatches.
//! 4. **No runtime object equality**: a [`PointerPlaceIdentity`] names a field
//!    of a type or a linked global symbol and **never** proves that two runtime
//!    objects are equal (`PointerPlaceIdentity::proves_runtime_object_equality`
//!    is unconditionally `false`).
//!
//! Lean 4 parity: `proof/QCore/PointerPlaceIdentity.lean` audited by
//! `proof/AuditPointerPlaceIdentity.lean`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use serde::{Deserialize, Serialize};

/// Whether a C record tag denotes a `struct` or a `union`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RecordKind {
    /// A C `struct` record.
    Struct,
    /// A C `union` record (refused as a cross-module pointer place).
    Union,
}

/// Complete, unambiguous Clang canonical layout of one tagged record in a
/// translation unit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CompleteRecordLayout {
    /// Canonical record tag (e.g. `"struct flb_chunk"`).
    pub record_tag: String,
    /// `struct` or `union`.
    pub kind: RecordKind,
    /// Whether the record is anonymous / unnamed.
    pub is_anonymous: bool,
    /// Canonical Clang layout text (with source locations stripped).
    pub canonical_layout: String,
    /// SHA-256 hex digest of `canonical_layout`.
    pub layout_sha256: String,
    /// Total record size in bytes (`sizeof`), when known.
    pub size_bytes: u64,
    /// Required record alignment in bytes (`_Alignof`), when known.
    pub align_bytes: u64,
    /// Tagged records referenced by this record's members — both embedded
    /// sub-records and records reached through member pointers
    /// (`LINK-STANDING-INDIRECT-RECORD-IDENTITY`).
    pub referenced_records: BTreeSet<String>,
}

impl CompleteRecordLayout {
    /// Construct a [`CompleteRecordLayout`] from canonical layout text,
    /// automatically computing its SHA-256 digest.
    #[must_use]
    pub fn from_canonical_text(
        record_tag: impl Into<String>,
        kind: RecordKind,
        is_anonymous: bool,
        canonical_layout: impl Into<String>,
        size_bytes: u64,
        align_bytes: u64,
        referenced_records: BTreeSet<String>,
    ) -> Self {
        let canonical_layout = canonical_layout.into();
        let layout_sha256 = qcore_schemas::sha256_hex(canonical_layout.as_bytes());
        Self {
            record_tag: record_tag.into(),
            kind,
            is_anonymous,
            canonical_layout,
            layout_sha256,
            size_bytes,
            align_bytes,
            referenced_records,
        }
    }
}

/// How one translation unit knows a tagged record's layout.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RecordLayoutState {
    /// Forward-declared / opaque in this unit (name only, no layout).
    Incomplete,
    /// Complete, unambiguous Clang canonical layout.
    Complete(CompleteRecordLayout),
    /// Multiple differing layouts for the same record tag within one unit.
    Ambiguous,
}

/// Per-unit table of Clang canonical record layouts, indexed by record tag
/// (e.g. `"struct flb_chunk"`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitRecordLayouts {
    records: BTreeMap<String, RecordLayoutState>,
}

impl UnitRecordLayouts {
    /// Create an empty layout table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert a complete record layout. If a different complete layout was
    /// already recorded for the same tag, marks the tag [`RecordLayoutState::Ambiguous`].
    pub fn insert_complete(&mut self, layout: CompleteRecordLayout) {
        let key = layout.record_tag.clone();
        self.records
            .entry(key)
            .and_modify(|existing| match existing {
                RecordLayoutState::Complete(prev)
                    if prev.layout_sha256 == layout.layout_sha256
                        && prev.canonical_layout == layout.canonical_layout
                        && prev.kind == layout.kind
                        && prev.is_anonymous == layout.is_anonymous => {}
                RecordLayoutState::Incomplete => {
                    *existing = RecordLayoutState::Complete(layout.clone());
                }
                _ => {
                    *existing = RecordLayoutState::Ambiguous;
                }
            })
            .or_insert(RecordLayoutState::Complete(layout));
    }

    /// Mark a record tag as forward-declared / incomplete (name only).
    pub fn insert_incomplete(&mut self, record_tag: impl Into<String>) {
        self.records
            .entry(record_tag.into())
            .or_insert(RecordLayoutState::Incomplete);
    }

    /// Mark a record tag as having ambiguous layouts in this unit.
    pub fn insert_ambiguous(&mut self, record_tag: impl Into<String>) {
        self.records
            .insert(record_tag.into(), RecordLayoutState::Ambiguous);
    }

    /// Look up a record tag's layout state in this unit.
    #[must_use]
    pub fn get(&self, record_tag: &str) -> Option<&RecordLayoutState> {
        self.records.get(record_tag)
    }

    /// Parse Clang's `-fdump-record-layouts-complete
    /// -fdump-record-layouts-canonical` output into a [`UnitRecordLayouts`],
    /// stripping per-unit source locations and extracting every transitively
    /// referenced `struct <tag>` / `union <tag>` from member lines (including
    /// records reached through member pointers).
    #[must_use]
    pub fn from_clang_dump(dump: &str) -> Self {
        let mut table = Self::new();
        let mut lines = dump.lines().peekable();
        while let Some(line) = lines.next() {
            if line.trim() != "*** Dumping AST Record Layout" {
                continue;
            }
            let mut block = Vec::new();
            for line in lines.by_ref() {
                if line.trim().is_empty() {
                    break;
                }
                block.push(strip_clang_locations(line.trim_end()));
                if line.contains("[sizeof=") {
                    break;
                }
            }
            let Some(header) = block
                .first()
                .and_then(|first| first.split_once('|'))
                .map(|(_, name)| name.trim().to_owned())
            else {
                continue;
            };
            let kind = if header.starts_with("union ") {
                RecordKind::Union
            } else {
                RecordKind::Struct
            };
            let is_anonymous = header.contains("(unnamed)")
                || header.contains("(anonymous)")
                || header.trim() == "struct"
                || header.trim() == "union";

            let (size_bytes, align_bytes) = block
                .last()
                .map(|line| parse_sizeof_align(line))
                .unwrap_or((0, 0));

            let mut referenced_records = BTreeSet::new();
            for member_line in block.iter().skip(1) {
                if member_line.contains("[sizeof=") {
                    continue;
                }
                if let Some((_, rhs)) = member_line.split_once('|') {
                    for tag in extract_record_tags(rhs) {
                        if tag != header {
                            referenced_records.insert(tag);
                        }
                    }
                }
            }

            let canonical_layout = block.join("\n");
            let layout = CompleteRecordLayout::from_canonical_text(
                header,
                kind,
                is_anonymous,
                canonical_layout,
                size_bytes,
                align_bytes,
                referenced_records,
            );
            table.insert_complete(layout);
        }
        table
    }
}

/// Replace every `(unnamed at …)` / `(anonymous at …)` location in a Clang
/// layout dump line by its location-free marker.
fn strip_clang_locations(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    loop {
        let found = ["(unnamed at ", "(anonymous at "]
            .iter()
            .filter_map(|marker| rest.find(marker).map(|at| (at, *marker)))
            .min();
        let Some((at, marker)) = found else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..at]);
        out.push_str(&marker[..marker.len() - " at ".len()]);
        out.push(')');
        rest = rest[at..]
            .find(')')
            .map_or("", |close| &rest[at + close + 1..]);
    }
}

/// Parse `[sizeof=N, align=M]` from the summary line of a Clang layout block.
fn parse_sizeof_align(line: &str) -> (u64, u64) {
    let parse_kv = |key: &str| -> u64 {
        line.find(key)
            .map(|start| {
                let tail = &line[start + key.len()..];
                let digits: String = tail.chars().take_while(|ch| ch.is_ascii_digit()).collect();
                digits.parse::<u64>().unwrap_or(0)
            })
            .unwrap_or(0)
    };
    (parse_kv("sizeof="), parse_kv("align="))
}

/// Extract every `struct <ident>` and `union <ident>` tag occurring in a type
/// or member-layout fragment (including behind pointers, arrays, qualifiers,
/// and function pointer parameters).
#[must_use]
pub fn extract_record_tags(text: &str) -> BTreeSet<String> {
    let mut tags = BTreeSet::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !is_ident_start(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_ident_continue(bytes[i]) {
            i += 1;
        }
        let word = &text[start..i];
        if word == "struct" || word == "union" {
            let mut j = i;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && is_ident_start(bytes[j]) {
                let tag_start = j;
                while j < bytes.len() && is_ident_continue(bytes[j]) {
                    j += 1;
                }
                let tag_name = &text[tag_start..j];
                if !tag_name.is_empty() {
                    tags.insert(format!("{word} {tag_name}"));
                }
                i = j;
            }
        }
    }
    tags
}

fn is_ident_start(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphabetic()
}

fn is_ident_continue(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphanumeric()
}

/// Normalize ASCII whitespace inside a C type spelling.
fn normalize_type_spelling(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One step along a nested struct field path (e.g. `inner` then `buf`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FieldPathStep {
    /// Declared C member identifier at this step.
    pub field_name: String,
    /// Tag of the enclosing record for this step (e.g. `"struct outer"`).
    pub enclosing_record_tag: String,
    /// Byte offset of this member within its enclosing record.
    pub offset_bytes: u64,
    /// Size of this member in bytes.
    pub size_bytes: u64,
    /// Canonical C type spelling of this member.
    pub canonical_type: String,
    /// Whether this member is a C bit-field (refused fail-closed).
    pub is_bitfield: bool,
    /// Whether this step was reached via a record cast (refused fail-closed).
    pub via_record_cast: bool,
}

/// One translation unit's evidence for a record-field pointer place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordFieldPlaceEvidence {
    /// Stable translation unit identifier.
    pub unit_id: String,
    /// Target triple / ABI identity.
    pub target: String,
    /// Compile / link configuration identity (rule 40).
    pub config_id: String,
    /// Root record tag (e.g. `"struct flb_chunk"`).
    pub record_tag: String,
    /// Non-empty field path from the root record to the leaf member.
    pub field_path: Vec<FieldPathStep>,
    /// Clang canonical record layouts visible in this unit.
    pub layouts: UnitRecordLayouts,
}

/// Linkage classification of a C global variable definition (rule 40).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GlobalLinkage {
    /// Plain strong external definition (the only admitted linkage).
    ExternalStrong,
    /// File-scope `static` (internal linkage — refused).
    StaticInternal,
    /// Weak definition (`__attribute__((weak))` — refused).
    Weak,
    /// Tentative / common symbol (refused).
    Common,
}

/// Relocation / binding discipline of a global symbol in the linked program.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RelocationKind {
    /// Statically bound to one non-interposable definition in the linked image.
    StaticLinked,
    /// Dynamically relocated, interposable, or resolved through `dlopen`/DSO
    /// (refused fail-closed).
    DynamicRelocation,
}

/// One translation unit's rule-40 evidence for a linked global variable place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalPlaceEvidence {
    /// Stable translation unit identifier.
    pub unit_id: String,
    /// Linker symbol name of the global variable.
    pub symbol: String,
    /// Canonical home translation unit that defines the global in the link.
    pub home_unit: String,
    /// Target triple / ABI identity.
    pub target: String,
    /// Compile / link configuration identity.
    pub config_id: String,
    /// Canonical C type spelling of the global variable.
    pub canonical_type: String,
    /// Object size in bytes (`sizeof`).
    pub size_bytes: u64,
    /// Linkage of the linked definition.
    pub linkage: GlobalLinkage,
    /// Total number of external definitions of `symbol` across the link.
    /// Must be exactly `1`; `0` or `> 1` refuses fail-closed.
    pub external_definition_count: usize,
    /// Static vs. dynamic relocation status.
    pub relocation: RelocationKind,
    /// Tagged records referenced by `canonical_type` (checked transitively).
    pub referenced_records: BTreeSet<String>,
    /// Clang canonical record layouts visible in this unit.
    pub layouts: UnitRecordLayouts,
}

/// What a [`PointerPlaceIdentity`] denotes semantically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlaceSemanticScope {
    /// Names a field path of a C record type; shared by *all* runtime
    /// instances of that record layout and never proves two runtime objects
    /// equal.
    TypeFieldPlace,
    /// Names one linked global variable's storage across translation units;
    /// still never proves two arbitrary runtime pointer targets or objects
    /// equal.
    LinkedGlobalStorage,
}

/// Canonical cross-unit identity of a pointer place (either a record field or
/// a linked external global variable).
///
/// A [`PointerPlaceIdentity`] names a field of a type or a linked global and
/// **never** proves that two runtime objects are equal.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PointerPlaceIdentity {
    /// A direct, non-bit-field member path of a named non-union C `struct`,
    /// verified under transitive Clang canonical layout agreement.
    RecordField {
        record_tag: String,
        field_path: Vec<String>,
        leaf_type: String,
        leaf_offset_bytes: u64,
        leaf_size_bytes: u64,
        target: String,
        config_id: String,
        root_layout_sha256: String,
        transitive_layout_sha256: String,
        canonical_key: String,
    },
    /// A single statically linked, strong external global variable shared by
    /// the units of one linked program.
    Global {
        symbol: String,
        home_unit: String,
        target: String,
        config_id: String,
        canonical_type: String,
        size_bytes: u64,
        transitive_layout_sha256: Option<String>,
        canonical_key: String,
    },
}

impl PointerPlaceIdentity {
    /// Stable canonical key uniquely naming this place identity.
    #[must_use]
    pub fn canonical_key(&self) -> &str {
        match self {
            Self::RecordField { canonical_key, .. } | Self::Global { canonical_key, .. } => {
                canonical_key.as_str()
            }
        }
    }

    /// Semantic scope of this place identity.
    #[must_use]
    pub const fn semantic_scope(&self) -> PlaceSemanticScope {
        match self {
            Self::RecordField { .. } => PlaceSemanticScope::TypeFieldPlace,
            Self::Global { .. } => PlaceSemanticScope::LinkedGlobalStorage,
        }
    }

    /// Whether matching this [`PointerPlaceIdentity`] across two accesses
    /// proves that the two runtime objects are equal.
    ///
    /// Always `false`: place identity names a field of a type / linked global
    /// and never proves runtime object equality.
    #[must_use]
    pub const fn proves_runtime_object_equality(&self) -> bool {
        false
    }
}

/// Witness pairing a runtime object identifier with an accessed
/// [`PointerPlaceIdentity`]. Two distinct runtime objects (`object_id` differs)
/// may access the exact same [`PointerPlaceIdentity`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeObjectPlaceAccess {
    /// Distinct runtime object address / instance identifier.
    pub object_id: u64,
    /// Cross-unit place identity accessed on that object.
    pub place: PointerPlaceIdentity,
}

impl RuntimeObjectPlaceAccess {
    /// Returns `true` iff both accesses name the exact same cross-unit place
    /// identity.
    #[must_use]
    pub fn shares_place_identity(&self, other: &Self) -> bool {
        self.place == other.place
    }

    /// Returns `true` iff both accesses share the same place identity while
    /// referring to distinct runtime objects (`self.object_id != other.object_id`).
    #[must_use]
    pub fn same_place_distinct_objects(&self, other: &Self) -> bool {
        self.place == other.place && self.object_id != other.object_id
    }
}

/// Fail-closed refusal reason when matching a cross-module pointer place
/// identity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlaceIdentityRefusal {
    /// Direct or transitive Clang record layout differs between the two units.
    LayoutMismatch {
        record_tag: String,
        /// `true` when the differing record was reached indirectly (e.g.
        /// through a member pointer or nested member) rather than being the
        /// root record itself.
        indirect: bool,
    },
    /// A record tag was known by name only (incomplete / opaque) in at least
    /// one unit, so its layout could not be compared.
    TagComparedByNameOnly { record_tag: String },
    /// A unit laid out the same record tag more than once with differing text.
    AmbiguousRecordLayout { record_tag: String },
    /// Unions are refused as cross-module pointer places.
    UnionNotAdmitted { record_tag: String },
    /// Anonymous records have no stable cross-unit tag identity.
    AnonymousRecord { record_tag: String },
    /// Bit-fields are refused as cross-module pointer places.
    BitfieldNotAdmitted { field_name: String },
    /// Field accesses through a record cast are refused.
    RecordCastNotAdmitted { field_name: String },
    /// Field path is empty or differs between the two units.
    FieldPathMismatch,
    /// Target triples do not match across units (or are empty).
    TargetMismatch,
    /// Compile / link configuration identities do not match (or are empty).
    ConfigMismatch,
    /// Canonical types or object sizes do not match (or are empty / zero).
    TypeMismatch,
    /// Record tags or global symbol names do not match (or are empty).
    SymbolOrTagMismatch,
    /// Global variable has `static` (internal) linkage.
    StaticDefinitionNotAdmitted,
    /// Global variable has weak or common/tentative linkage.
    WeakOrCommonDefinitionNotAdmitted,
    /// Global variable has no external definition in the link.
    MissingLinkedDefinition,
    /// Global variable has more than one external definition in the link.
    DuplicateDefinitionNotAdmitted,
    /// Global variable resolves to different home translation units.
    HomeUnitMismatch,
    /// Global variable relies on dynamic relocation / interposition / `dlopen`.
    DynamicRelocationNotAdmitted,
}

impl fmt::Display for PlaceIdentityRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LayoutMismatch {
                record_tag,
                indirect: false,
            } => write!(
                f,
                "record `{record_tag}` has differing canonical layouts across units"
            ),
            Self::LayoutMismatch {
                record_tag,
                indirect: true,
            } => write!(
                f,
                "transitively reachable record `{record_tag}` has differing canonical layouts across units"
            ),
            Self::TagComparedByNameOnly { record_tag } => write!(
                f,
                "record `{record_tag}` lacks a complete layout in at least one unit (tag-by-name-only comparison refused)"
            ),
            Self::AmbiguousRecordLayout { record_tag } => write!(
                f,
                "record `{record_tag}` has multiple differing layouts within a unit"
            ),
            Self::UnionNotAdmitted { record_tag } => {
                write!(
                    f,
                    "union record `{record_tag}` is not admitted as a cross-module pointer place"
                )
            }
            Self::AnonymousRecord { record_tag } => {
                write!(
                    f,
                    "anonymous record `{record_tag}` is not admitted as a cross-module pointer place"
                )
            }
            Self::BitfieldNotAdmitted { field_name } => {
                write!(
                    f,
                    "bit-field `{field_name}` is not admitted as a cross-module pointer place"
                )
            }
            Self::RecordCastNotAdmitted { field_name } => {
                write!(
                    f,
                    "field `{field_name}` accessed via record cast is not admitted"
                )
            }
            Self::FieldPathMismatch => f.write_str("field path is empty or differs across units"),
            Self::TargetMismatch => f.write_str("target triple is empty or differs across units"),
            Self::ConfigMismatch => {
                f.write_str("compile/link configuration identity is empty or differs across units")
            }
            Self::TypeMismatch => {
                f.write_str("canonical type spelling or size is empty/zero or differs across units")
            }
            Self::SymbolOrTagMismatch => {
                f.write_str("record tag or global symbol is empty or differs across units")
            }
            Self::StaticDefinitionNotAdmitted => {
                f.write_str("static (internal-linkage) global definition is not admitted")
            }
            Self::WeakOrCommonDefinitionNotAdmitted => {
                f.write_str("weak or common global definition is not admitted")
            }
            Self::MissingLinkedDefinition => {
                f.write_str("global variable has no linked external definition")
            }
            Self::DuplicateDefinitionNotAdmitted => {
                f.write_str("duplicate external global definitions are not admitted")
            }
            Self::HomeUnitMismatch => {
                f.write_str("global variable resolves to different home units")
            }
            Self::DynamicRelocationNotAdmitted => {
                f.write_str("dynamically relocated or interposable global is not admitted")
            }
        }
    }
}

impl std::error::Error for PlaceIdentityRefusal {}

/// Compare Clang canonical layouts transitively over every record reachable
/// from `root_tags` (both embedded records and records reached through member
/// pointers, per `LINK-STANDING-INDIRECT-RECORD-IDENTITY`).
///
/// Fails closed if any reachable record:
/// - is missing or `Incomplete` in either unit (`TagComparedByNameOnly`),
/// - is `Ambiguous` in either unit (`AmbiguousRecordLayout`),
/// - is anonymous (`AnonymousRecord`), or
/// - differs in kind, canonical layout text, or layout digest (`LayoutMismatch`).
pub fn verify_transitive_record_layouts(
    root_tags: &BTreeSet<String>,
    left: &UnitRecordLayouts,
    right: &UnitRecordLayouts,
) -> Result<BTreeMap<String, String>, PlaceIdentityRefusal> {
    verify_transitive_record_layouts_with_indirect_seeds(root_tags, &BTreeSet::new(), left, right)
}

fn verify_transitive_record_layouts_with_indirect_seeds(
    root_tags: &BTreeSet<String>,
    indirect_seeds: &BTreeSet<String>,
    left: &UnitRecordLayouts,
    right: &UnitRecordLayouts,
) -> Result<BTreeMap<String, String>, PlaceIdentityRefusal> {
    let mut verified = BTreeMap::<String, String>::new();
    let mut queue = VecDeque::<String>::new();
    let mut queued = BTreeSet::<String>::new();

    for root in root_tags.iter().chain(indirect_seeds.iter()) {
        let trimmed = root.trim();
        if trimmed.is_empty() {
            return Err(PlaceIdentityRefusal::SymbolOrTagMismatch);
        }
        if queued.insert(trimmed.to_owned()) {
            queue.push_back(trimmed.to_owned());
        }
    }

    while let Some(tag) = queue.pop_front() {
        let indirect = !root_tags.contains(&tag);
        let left_state = left.get(&tag);
        let right_state = right.get(&tag);

        let (left_layout, right_layout) = match (left_state, right_state) {
            (Some(RecordLayoutState::Ambiguous), _) | (_, Some(RecordLayoutState::Ambiguous)) => {
                return Err(PlaceIdentityRefusal::AmbiguousRecordLayout { record_tag: tag });
            }
            (Some(RecordLayoutState::Complete(l)), Some(RecordLayoutState::Complete(r))) => (l, r),
            _ => {
                return Err(PlaceIdentityRefusal::TagComparedByNameOnly { record_tag: tag });
            }
        };

        if left_layout.is_anonymous || right_layout.is_anonymous {
            return Err(PlaceIdentityRefusal::AnonymousRecord { record_tag: tag });
        }
        if left_layout.kind != right_layout.kind
            || left_layout.layout_sha256 != right_layout.layout_sha256
            || left_layout.canonical_layout != right_layout.canonical_layout
            || left_layout.size_bytes != right_layout.size_bytes
            || left_layout.align_bytes != right_layout.align_bytes
        {
            return Err(PlaceIdentityRefusal::LayoutMismatch {
                record_tag: tag,
                indirect,
            });
        }

        verified.insert(tag.clone(), left_layout.layout_sha256.clone());

        for next_tag in left_layout
            .referenced_records
            .iter()
            .chain(right_layout.referenced_records.iter())
        {
            let trimmed = next_tag.trim();
            if !trimmed.is_empty() && queued.insert(trimmed.to_owned()) {
                queue.push_back(trimmed.to_owned());
            }
        }
    }

    Ok(verified)
}

/// Deterministic SHA-256 digest over a verified transitive layout map.
fn transitive_digest(verified: &BTreeMap<String, String>) -> String {
    let mut material = String::new();
    for (tag, digest) in verified {
        material.push_str(tag);
        material.push('=');
        material.push_str(digest);
        material.push('\n');
    }
    qcore_schemas::sha256_hex(material.as_bytes())
}

/// Check that a record tag is a complete, named `struct` (not a `union`, not
/// anonymous, not incomplete, not ambiguous) in the given unit.
fn require_named_struct<'a>(
    record_tag: &str,
    layouts: &'a UnitRecordLayouts,
) -> Result<&'a CompleteRecordLayout, PlaceIdentityRefusal> {
    match layouts.get(record_tag) {
        Some(RecordLayoutState::Complete(layout)) => {
            if layout.kind == RecordKind::Union {
                return Err(PlaceIdentityRefusal::UnionNotAdmitted {
                    record_tag: record_tag.to_owned(),
                });
            }
            if layout.is_anonymous {
                return Err(PlaceIdentityRefusal::AnonymousRecord {
                    record_tag: record_tag.to_owned(),
                });
            }
            Ok(layout)
        }
        Some(RecordLayoutState::Ambiguous) => Err(PlaceIdentityRefusal::AmbiguousRecordLayout {
            record_tag: record_tag.to_owned(),
        }),
        Some(RecordLayoutState::Incomplete) | None => {
            Err(PlaceIdentityRefusal::TagComparedByNameOnly {
                record_tag: record_tag.to_owned(),
            })
        }
    }
}

/// Match a record-field place across two translation units, returning a shared
/// [`PointerPlaceIdentity::RecordField`] iff all fail-closed admission rules
/// and transitive Clang layout checks succeed.
pub fn match_record_field_place(
    left: &RecordFieldPlaceEvidence,
    right: &RecordFieldPlaceEvidence,
) -> Result<PointerPlaceIdentity, PlaceIdentityRefusal> {
    let left_target = left.target.trim();
    let right_target = right.target.trim();
    if left_target.is_empty() || right_target.is_empty() || left_target != right_target {
        return Err(PlaceIdentityRefusal::TargetMismatch);
    }

    let left_cfg = left.config_id.trim();
    let right_cfg = right.config_id.trim();
    if left_cfg.is_empty() || right_cfg.is_empty() || left_cfg != right_cfg {
        return Err(PlaceIdentityRefusal::ConfigMismatch);
    }

    let left_tag = left.record_tag.trim();
    let right_tag = right.record_tag.trim();
    if left_tag.is_empty() || right_tag.is_empty() || left_tag != right_tag {
        return Err(PlaceIdentityRefusal::SymbolOrTagMismatch);
    }

    if left.field_path.is_empty() || left.field_path.len() != right.field_path.len() {
        return Err(PlaceIdentityRefusal::FieldPathMismatch);
    }

    // Refuse casts and bit-fields up front on either side.
    for step in left.field_path.iter().chain(right.field_path.iter()) {
        if step.via_record_cast {
            return Err(PlaceIdentityRefusal::RecordCastNotAdmitted {
                field_name: step.field_name.clone(),
            });
        }
        if step.is_bitfield {
            return Err(PlaceIdentityRefusal::BitfieldNotAdmitted {
                field_name: step.field_name.clone(),
            });
        }
    }

    // Root record must be a named, complete, non-union struct in both units.
    let left_root = require_named_struct(left_tag, &left.layouts)?;
    let _right_root = require_named_struct(right_tag, &right.layouts)?;

    // Validate every step along the field path.
    let mut root_tags = BTreeSet::new();
    root_tags.insert(left_tag.to_owned());
    let mut indirect_seeds = BTreeSet::new();

    let mut path_names = Vec::with_capacity(left.field_path.len());
    for (ls, rs) in left.field_path.iter().zip(right.field_path.iter()) {
        let l_name = ls.field_name.trim();
        let r_name = rs.field_name.trim();
        let l_enc = ls.enclosing_record_tag.trim();
        let r_enc = rs.enclosing_record_tag.trim();
        if l_name.is_empty() || l_name != r_name || l_enc.is_empty() || l_enc != r_enc {
            return Err(PlaceIdentityRefusal::FieldPathMismatch);
        }

        // Every enclosing record along the path must also be a named non-union struct.
        let l_enc_layout = require_named_struct(l_enc, &left.layouts)?;
        let _r_enc_layout = require_named_struct(r_enc, &right.layouts)?;

        let l_type = normalize_type_spelling(&ls.canonical_type);
        let r_type = normalize_type_spelling(&rs.canonical_type);
        if l_type.is_empty() || l_type != r_type {
            return Err(PlaceIdentityRefusal::TypeMismatch);
        }
        if ls.size_bytes == 0 || ls.size_bytes != rs.size_bytes {
            return Err(PlaceIdentityRefusal::TypeMismatch);
        }
        if ls.offset_bytes != rs.offset_bytes
            || ls
                .offset_bytes
                .checked_add(ls.size_bytes)
                .is_none_or(|end| l_enc_layout.size_bytes > 0 && end > l_enc_layout.size_bytes)
        {
            return Err(PlaceIdentityRefusal::LayoutMismatch {
                record_tag: l_enc.to_owned(),
                indirect: l_enc != left_tag,
            });
        }

        root_tags.insert(l_enc.to_owned());
        for referenced in extract_record_tags(&l_type) {
            indirect_seeds.insert(referenced);
        }
        path_names.push(l_name.to_owned());
    }

    // Perform transitive Clang layout comparison over the root record, every
    // enclosing record on the path, and every record transitively reachable
    // through embedded members or member pointers.
    let verified = verify_transitive_record_layouts_with_indirect_seeds(
        &root_tags,
        &indirect_seeds,
        &left.layouts,
        &right.layouts,
    )?;
    let trans_sha = transitive_digest(&verified);

    let leaf = left
        .field_path
        .last()
        .expect("field_path is non-empty after guard");
    let leaf_type = normalize_type_spelling(&leaf.canonical_type);
    let path_joined = path_names.join(".");
    let canonical_key = format!(
        "record_field:{left_target}:{left_cfg}:{left_tag}.{path_joined}@{}+{}:{leaf_type}#{trans_sha}",
        leaf.offset_bytes, leaf.size_bytes
    );

    Ok(PointerPlaceIdentity::RecordField {
        record_tag: left_tag.to_owned(),
        field_path: path_names,
        leaf_type,
        leaf_offset_bytes: leaf.offset_bytes,
        leaf_size_bytes: leaf.size_bytes,
        target: left_target.to_owned(),
        config_id: left_cfg.to_owned(),
        root_layout_sha256: left_root.layout_sha256.clone(),
        transitive_layout_sha256: trans_sha,
        canonical_key,
    })
}

/// Match a linked global variable place across two translation units, returning
/// a shared [`PointerPlaceIdentity::Global`] iff all rule-40 linkage,
/// uniqueness, static-relocation, and transitive record-layout checks succeed.
pub fn match_global_place(
    left: &GlobalPlaceEvidence,
    right: &GlobalPlaceEvidence,
) -> Result<PointerPlaceIdentity, PlaceIdentityRefusal> {
    let left_target = left.target.trim();
    let right_target = right.target.trim();
    if left_target.is_empty() || right_target.is_empty() || left_target != right_target {
        return Err(PlaceIdentityRefusal::TargetMismatch);
    }

    let left_cfg = left.config_id.trim();
    let right_cfg = right.config_id.trim();
    if left_cfg.is_empty() || right_cfg.is_empty() || left_cfg != right_cfg {
        return Err(PlaceIdentityRefusal::ConfigMismatch);
    }

    let left_sym = left.symbol.trim();
    let right_sym = right.symbol.trim();
    if left_sym.is_empty() || right_sym.is_empty() || left_sym != right_sym {
        return Err(PlaceIdentityRefusal::SymbolOrTagMismatch);
    }

    // Linkage checks: only ExternalStrong is admitted.
    for linkage in [left.linkage, right.linkage] {
        match linkage {
            GlobalLinkage::ExternalStrong => {}
            GlobalLinkage::StaticInternal => {
                return Err(PlaceIdentityRefusal::StaticDefinitionNotAdmitted);
            }
            GlobalLinkage::Weak | GlobalLinkage::Common => {
                return Err(PlaceIdentityRefusal::WeakOrCommonDefinitionNotAdmitted);
            }
        }
    }

    // Relocation checks: dynamic relocations / interposition / dlopen refused.
    if left.relocation == RelocationKind::DynamicRelocation
        || right.relocation == RelocationKind::DynamicRelocation
    {
        return Err(PlaceIdentityRefusal::DynamicRelocationNotAdmitted);
    }

    // Uniqueness checks: exactly one external definition in the link.
    for count in [
        left.external_definition_count,
        right.external_definition_count,
    ] {
        if count == 0 {
            return Err(PlaceIdentityRefusal::MissingLinkedDefinition);
        }
        if count > 1 {
            return Err(PlaceIdentityRefusal::DuplicateDefinitionNotAdmitted);
        }
    }

    // Both units must resolve to the exact same non-empty home unit.
    let left_home = left.home_unit.trim();
    let right_home = right.home_unit.trim();
    if left_home.is_empty() || right_home.is_empty() || left_home != right_home {
        return Err(PlaceIdentityRefusal::HomeUnitMismatch);
    }

    let left_type = normalize_type_spelling(&left.canonical_type);
    let right_type = normalize_type_spelling(&right.canonical_type);
    if left_type.is_empty()
        || left_type != right_type
        || left.size_bytes == 0
        || left.size_bytes != right.size_bytes
    {
        return Err(PlaceIdentityRefusal::TypeMismatch);
    }

    // Collect every tagged record referenced by the global's type (explicitly
    // listed or spelled in canonical_type) and verify transitive layout
    // agreement across both units.
    let mut referenced = left.referenced_records.clone();
    referenced.extend(right.referenced_records.iter().cloned());
    referenced.extend(extract_record_tags(&left_type));

    let transitive_layout_sha256 = if referenced.is_empty() {
        None
    } else {
        let verified =
            verify_transitive_record_layouts(&referenced, &left.layouts, &right.layouts)?;
        Some(transitive_digest(&verified))
    };

    let layout_suffix = transitive_layout_sha256
        .as_deref()
        .map(|sha| format!("#{sha}"))
        .unwrap_or_default();
    let canonical_key = format!(
        "global:{left_target}:{left_cfg}:{left_home}:{left_sym}:{}:{left_type}{layout_suffix}",
        left.size_bytes
    );

    Ok(PointerPlaceIdentity::Global {
        symbol: left_sym.to_owned(),
        home_unit: left_home.to_owned(),
        target: left_target.to_owned(),
        config_id: left_cfg.to_owned(),
        canonical_type: left_type,
        size_bytes: left.size_bytes,
        transitive_layout_sha256,
        canonical_key,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: &str = "x86_64-unknown-linux-gnu";
    const CONFIG: &str = "gnu17:O2:FLB_HAVE_CHUNK=1";

    const SAMPLE_DUMP_OK: &str = "\
*** Dumping AST Record Layout
         0 | struct inner
         0 |   void * buf
         8 |   unsigned long len
           | [sizeof=16, align=8]

*** Dumping AST Record Layout
         0 | struct outer
         0 |   struct inner * child
         8 |   int flags
           | [sizeof=16, align=8]
";

    const SAMPLE_DUMP_INNER_DIFFERS: &str = "\
*** Dumping AST Record Layout
         0 | struct inner
         0 |   void * buf
         8 |   unsigned int len
           | [sizeof=16, align=8]

*** Dumping AST Record Layout
         0 | struct outer
         0 |   struct inner * child
         8 |   int flags
           | [sizeof=16, align=8]
";

    const SAMPLE_DUMP_INNER_INCOMPLETE: &str = "\
*** Dumping AST Record Layout
         0 | struct outer
         0 |   struct inner * child
         8 |   int flags
           | [sizeof=16, align=8]
";

    const SAMPLE_DUMP_UNION: &str = "\
*** Dumping AST Record Layout
         0 | union raw_slot
         0 |   void * ptr
         0 |   unsigned long bits
           | [sizeof=8, align=8]
";

    fn outer_child_evidence(unit_id: &str, dump: &str) -> RecordFieldPlaceEvidence {
        RecordFieldPlaceEvidence {
            unit_id: unit_id.to_owned(),
            target: TARGET.to_owned(),
            config_id: CONFIG.to_owned(),
            record_tag: "struct outer".to_owned(),
            field_path: vec![FieldPathStep {
                field_name: "child".to_owned(),
                enclosing_record_tag: "struct outer".to_owned(),
                offset_bytes: 0,
                size_bytes: 8,
                canonical_type: "struct inner *".to_owned(),
                is_bitfield: false,
                via_record_cast: false,
            }],
            layouts: UnitRecordLayouts::from_clang_dump(dump),
        }
    }

    fn global_evidence(unit_id: &str) -> GlobalPlaceEvidence {
        GlobalPlaceEvidence {
            unit_id: unit_id.to_owned(),
            symbol: "g_chunk_pool".to_owned(),
            home_unit: "src/flb_chunk.c".to_owned(),
            target: TARGET.to_owned(),
            config_id: CONFIG.to_owned(),
            canonical_type: "struct outer *".to_owned(),
            size_bytes: 8,
            linkage: GlobalLinkage::ExternalStrong,
            external_definition_count: 1,
            relocation: RelocationKind::StaticLinked,
            referenced_records: BTreeSet::from(["struct outer".to_owned()]),
            layouts: UnitRecordLayouts::from_clang_dump(SAMPLE_DUMP_OK),
        }
    }

    #[test]
    fn positive_record_field_cross_unit_match_with_transitive_layout() {
        let a = outer_child_evidence("src/producer.c", SAMPLE_DUMP_OK);
        let b = outer_child_evidence("src/consumer.c", SAMPLE_DUMP_OK);
        let id = match_record_field_place(&a, &b).expect("identical transitive layouts match");
        assert_eq!(id.semantic_scope(), PlaceSemanticScope::TypeFieldPlace);
        assert!(!id.proves_runtime_object_equality());
        match &id {
            PointerPlaceIdentity::RecordField {
                record_tag,
                field_path,
                leaf_type,
                leaf_offset_bytes,
                leaf_size_bytes,
                ..
            } => {
                assert_eq!(record_tag, "struct outer");
                assert_eq!(field_path, &vec!["child".to_owned()]);
                assert_eq!(leaf_type, "struct inner *");
                assert_eq!(*leaf_offset_bytes, 0);
                assert_eq!(*leaf_size_bytes, 8);
            }
            PointerPlaceIdentity::Global { .. } => panic!("expected RecordField"),
        }
    }

    #[test]
    fn positive_nested_field_path_and_self_referential_cycle_match() {
        let dump = "\
*** Dumping AST Record Layout
         0 | struct node
         0 |   struct node * next
         8 |   void * payload
           | [sizeof=16, align=8]

*** Dumping AST Record Layout
         0 | struct container
         0 |   struct node head
           | [sizeof=16, align=8]
";
        let make = |unit: &str| RecordFieldPlaceEvidence {
            unit_id: unit.to_owned(),
            target: TARGET.to_owned(),
            config_id: CONFIG.to_owned(),
            record_tag: "struct container".to_owned(),
            field_path: vec![
                FieldPathStep {
                    field_name: "head".to_owned(),
                    enclosing_record_tag: "struct container".to_owned(),
                    offset_bytes: 0,
                    size_bytes: 16,
                    canonical_type: "struct node".to_owned(),
                    is_bitfield: false,
                    via_record_cast: false,
                },
                FieldPathStep {
                    field_name: "payload".to_owned(),
                    enclosing_record_tag: "struct node".to_owned(),
                    offset_bytes: 8,
                    size_bytes: 8,
                    canonical_type: "void *".to_owned(),
                    is_bitfield: false,
                    via_record_cast: false,
                },
            ],
            layouts: UnitRecordLayouts::from_clang_dump(dump),
        };
        let id = match_record_field_place(&make("u1.c"), &make("u2.c"))
            .expect("nested field path with self-referential struct terminates and matches");
        assert!(id.canonical_key().contains("struct container.head.payload"));
    }

    #[test]
    fn refuses_indirect_transitive_layout_mismatch_one_pointer_level_down() {
        // `struct outer` has identical direct layout in both units, but
        // `struct inner` (reached through `struct inner * child`) differs.
        let a = outer_child_evidence("src/a.c", SAMPLE_DUMP_OK);
        let b = outer_child_evidence("src/b.c", SAMPLE_DUMP_INNER_DIFFERS);
        let err = match_record_field_place(&a, &b).unwrap_err();
        assert_eq!(
            err,
            PlaceIdentityRefusal::LayoutMismatch {
                record_tag: "struct inner".to_owned(),
                indirect: true,
            }
        );
    }

    #[test]
    fn refuses_tag_compared_by_name_only_without_layout() {
        // Unit B knows `struct outer` but leaves `struct inner` incomplete.
        let a = outer_child_evidence("src/a.c", SAMPLE_DUMP_OK);
        let mut b = outer_child_evidence("src/b.c", SAMPLE_DUMP_INNER_INCOMPLETE);
        b.layouts.insert_incomplete("struct inner");
        let err = match_record_field_place(&a, &b).unwrap_err();
        assert_eq!(
            err,
            PlaceIdentityRefusal::TagComparedByNameOnly {
                record_tag: "struct inner".to_owned(),
            }
        );
    }

    #[test]
    fn refuses_direct_layout_difference_and_ambiguous_layout() {
        let dump_a = "\
*** Dumping AST Record Layout
         0 | struct box
         0 |   void * p
           | [sizeof=8, align=8]
";
        let dump_b = "\
*** Dumping AST Record Layout
         0 | struct box
         0 |   int tag
         8 |   void * p
           | [sizeof=16, align=8]
";
        let make = |unit: &str, dump: &str, offset: u64| RecordFieldPlaceEvidence {
            unit_id: unit.to_owned(),
            target: TARGET.to_owned(),
            config_id: CONFIG.to_owned(),
            record_tag: "struct box".to_owned(),
            field_path: vec![FieldPathStep {
                field_name: "p".to_owned(),
                enclosing_record_tag: "struct box".to_owned(),
                offset_bytes: offset,
                size_bytes: 8,
                canonical_type: "void *".to_owned(),
                is_bitfield: false,
                via_record_cast: false,
            }],
            layouts: UnitRecordLayouts::from_clang_dump(dump),
        };
        let err =
            match_record_field_place(&make("a.c", dump_a, 0), &make("b.c", dump_b, 8)).unwrap_err();
        assert_eq!(
            err,
            PlaceIdentityRefusal::LayoutMismatch {
                record_tag: "struct box".to_owned(),
                indirect: false,
            }
        );

        let mut ambig = make("b.c", dump_a, 0);
        ambig.layouts.insert_ambiguous("struct box");
        let err = match_record_field_place(&make("a.c", dump_a, 0), &ambig).unwrap_err();
        assert_eq!(
            err,
            PlaceIdentityRefusal::AmbiguousRecordLayout {
                record_tag: "struct box".to_owned(),
            }
        );
    }

    #[test]
    fn refuses_union_bitfield_and_record_cast() {
        // Union
        let union_ev = RecordFieldPlaceEvidence {
            unit_id: "u.c".to_owned(),
            target: TARGET.to_owned(),
            config_id: CONFIG.to_owned(),
            record_tag: "union raw_slot".to_owned(),
            field_path: vec![FieldPathStep {
                field_name: "ptr".to_owned(),
                enclosing_record_tag: "union raw_slot".to_owned(),
                offset_bytes: 0,
                size_bytes: 8,
                canonical_type: "void *".to_owned(),
                is_bitfield: false,
                via_record_cast: false,
            }],
            layouts: UnitRecordLayouts::from_clang_dump(SAMPLE_DUMP_UNION),
        };
        assert_eq!(
            match_record_field_place(&union_ev, &union_ev).unwrap_err(),
            PlaceIdentityRefusal::UnionNotAdmitted {
                record_tag: "union raw_slot".to_owned(),
            }
        );

        // Bit-field
        let a = outer_child_evidence("a.c", SAMPLE_DUMP_OK);
        let mut bf = outer_child_evidence("b.c", SAMPLE_DUMP_OK);
        bf.field_path[0].is_bitfield = true;
        assert_eq!(
            match_record_field_place(&a, &bf).unwrap_err(),
            PlaceIdentityRefusal::BitfieldNotAdmitted {
                field_name: "child".to_owned(),
            }
        );

        // Record cast
        let mut cast = outer_child_evidence("b.c", SAMPLE_DUMP_OK);
        cast.field_path[0].via_record_cast = true;
        assert_eq!(
            match_record_field_place(&a, &cast).unwrap_err(),
            PlaceIdentityRefusal::RecordCastNotAdmitted {
                field_name: "child".to_owned(),
            }
        );
    }

    #[test]
    fn positive_global_place_match_and_fail_closed_refusals() {
        let a = global_evidence("src/a.c");
        let b = global_evidence("src/b.c");
        let id = match_global_place(&a, &b).expect("strong static-linked unique global matches");
        assert_eq!(id.semantic_scope(), PlaceSemanticScope::LinkedGlobalStorage);
        assert!(!id.proves_runtime_object_equality());

        // Static definition refused
        let mut static_g = b.clone();
        static_g.linkage = GlobalLinkage::StaticInternal;
        assert_eq!(
            match_global_place(&a, &static_g).unwrap_err(),
            PlaceIdentityRefusal::StaticDefinitionNotAdmitted
        );

        // Weak and common definitions refused
        let mut weak_g = b.clone();
        weak_g.linkage = GlobalLinkage::Weak;
        assert_eq!(
            match_global_place(&a, &weak_g).unwrap_err(),
            PlaceIdentityRefusal::WeakOrCommonDefinitionNotAdmitted
        );
        let mut common_g = b.clone();
        common_g.linkage = GlobalLinkage::Common;
        assert_eq!(
            match_global_place(&a, &common_g).unwrap_err(),
            PlaceIdentityRefusal::WeakOrCommonDefinitionNotAdmitted
        );

        // Missing and duplicate definitions refused
        let mut missing_g = b.clone();
        missing_g.external_definition_count = 0;
        assert_eq!(
            match_global_place(&a, &missing_g).unwrap_err(),
            PlaceIdentityRefusal::MissingLinkedDefinition
        );
        let mut dup_g = b.clone();
        dup_g.external_definition_count = 2;
        assert_eq!(
            match_global_place(&a, &dup_g).unwrap_err(),
            PlaceIdentityRefusal::DuplicateDefinitionNotAdmitted
        );

        // Dynamic relocation refused
        let mut dyn_g = b.clone();
        dyn_g.relocation = RelocationKind::DynamicRelocation;
        assert_eq!(
            match_global_place(&a, &dyn_g).unwrap_err(),
            PlaceIdentityRefusal::DynamicRelocationNotAdmitted
        );

        // Home unit mismatch refused
        let mut home_g = b.clone();
        home_g.home_unit = "src/other.c".to_owned();
        assert_eq!(
            match_global_place(&a, &home_g).unwrap_err(),
            PlaceIdentityRefusal::HomeUnitMismatch
        );

        // Indirect layout mismatch on a record referenced by the global's type
        let mut layout_g = b.clone();
        layout_g.layouts = UnitRecordLayouts::from_clang_dump(SAMPLE_DUMP_INNER_DIFFERS);
        assert_eq!(
            match_global_place(&a, &layout_g).unwrap_err(),
            PlaceIdentityRefusal::LayoutMismatch {
                record_tag: "struct inner".to_owned(),
                indirect: true,
            }
        );

        // Target mismatch refused
        let mut target_g = b.clone();
        target_g.target = "aarch64-unknown-linux-gnu".to_owned();
        assert_eq!(
            match_global_place(&a, &target_g).unwrap_err(),
            PlaceIdentityRefusal::TargetMismatch
        );
    }

    #[test]
    fn place_identity_never_proves_runtime_object_equality() {
        let a = outer_child_evidence("src/a.c", SAMPLE_DUMP_OK);
        let b = outer_child_evidence("src/b.c", SAMPLE_DUMP_OK);
        let place = match_record_field_place(&a, &b).expect("matched place");

        let obj1_access = RuntimeObjectPlaceAccess {
            object_id: 0x1000,
            place: place.clone(),
        };
        let obj2_access = RuntimeObjectPlaceAccess {
            object_id: 0x2000,
            place: place.clone(),
        };

        assert!(!place.proves_runtime_object_equality());
        assert!(obj1_access.shares_place_identity(&obj2_access));
        assert!(obj1_access.same_place_distinct_objects(&obj2_access));
    }

    #[test]
    fn refuses_anonymous_record_config_target_and_field_path_mismatches() {
        let anon_dump = "\
*** Dumping AST Record Layout
         0 | struct (unnamed at foo.c:1:1)
         0 |   void * p
           | [sizeof=8, align=8]
";
        let anon_ev = RecordFieldPlaceEvidence {
            unit_id: "foo.c".to_owned(),
            target: TARGET.to_owned(),
            config_id: CONFIG.to_owned(),
            record_tag: "struct (unnamed)".to_owned(),
            field_path: vec![FieldPathStep {
                field_name: "p".to_owned(),
                enclosing_record_tag: "struct (unnamed)".to_owned(),
                offset_bytes: 0,
                size_bytes: 8,
                canonical_type: "void *".to_owned(),
                is_bitfield: false,
                via_record_cast: false,
            }],
            layouts: UnitRecordLayouts::from_clang_dump(anon_dump),
        };
        assert_eq!(
            match_record_field_place(&anon_ev, &anon_ev).unwrap_err(),
            PlaceIdentityRefusal::AnonymousRecord {
                record_tag: "struct (unnamed)".to_owned(),
            }
        );

        let a = outer_child_evidence("a.c", SAMPLE_DUMP_OK);
        let mut bad_target = outer_child_evidence("b.c", SAMPLE_DUMP_OK);
        bad_target.target = "aarch64-unknown-linux-gnu".to_owned();
        assert_eq!(
            match_record_field_place(&a, &bad_target).unwrap_err(),
            PlaceIdentityRefusal::TargetMismatch
        );

        let mut bad_cfg = outer_child_evidence("b.c", SAMPLE_DUMP_OK);
        bad_cfg.config_id = "gnu17:O2:FLB_HAVE_CHUNK=0".to_owned();
        assert_eq!(
            match_record_field_place(&a, &bad_cfg).unwrap_err(),
            PlaceIdentityRefusal::ConfigMismatch
        );

        let mut empty_path = outer_child_evidence("b.c", SAMPLE_DUMP_OK);
        empty_path.field_path.clear();
        assert_eq!(
            match_record_field_place(&a, &empty_path).unwrap_err(),
            PlaceIdentityRefusal::FieldPathMismatch
        );
    }

    #[test]
    fn global_scalar_matches_and_global_incomplete_record_refuses() {
        let mut scalar_a = global_evidence("a.c");
        scalar_a.canonical_type = "void *".to_owned();
        scalar_a.referenced_records.clear();
        scalar_a.layouts = UnitRecordLayouts::new();
        let mut scalar_b = scalar_a.clone();
        scalar_b.unit_id = "b.c".to_owned();
        let id = match_global_place(&scalar_a, &scalar_b).expect("scalar global matches");
        assert!(matches!(
            id,
            PointerPlaceIdentity::Global {
                transitive_layout_sha256: None,
                ..
            }
        ));

        let a = global_evidence("a.c");
        let mut incomplete_b = global_evidence("b.c");
        incomplete_b.layouts = UnitRecordLayouts::from_clang_dump(SAMPLE_DUMP_INNER_INCOMPLETE);
        incomplete_b.layouts.insert_incomplete("struct inner");
        assert_eq!(
            match_global_place(&a, &incomplete_b).unwrap_err(),
            PlaceIdentityRefusal::TagComparedByNameOnly {
                record_tag: "struct inner".to_owned(),
            }
        );
    }
}
