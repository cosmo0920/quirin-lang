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

//! Card **CMP1 (`CROSS-MODULE-POINTER-PLACE-IDENTITY`)** — canonical place
//! identity for global variables and record fields across C translation units.
//!
//! Per `docs/plans/fragment-linking/README.md`, matching a C symbol or field
//! name across translation units is never sufficient to identify a place:
//!
//! - A global place requires non-empty symbol and target, external non-weak /
//!   non-common linkage, non-empty type spelling, and positive object size.
//! - A record-field place requires a named non-union record with a verified
//!   canonical layout digest (`layout_sha256`), non-empty target, a uniquely
//!   present non-bit-field member within the record's byte bounds, and direct
//!   (non-record-cast) access.
//! - Cross-unit unification succeeds only when both units agree on place kind,
//!   symbol or record tag and field name, target triple, canonical type
//!   spelling, offset, size, and `record_layout_sha256`.
//!
//! A record-field [`PlaceIdentity`] names a place in every object of that
//! layout; linking it relates uses of the field without proving that two
//! runtime objects are the same.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Layout evidence for a single field within a C record definition.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FieldLayoutEvidence {
    /// Declared C field identifier.
    pub name: String,
    /// Byte offset of the field from the start of the enclosing record.
    pub offset_bytes: u64,
    /// Size of the field in bytes.
    pub size_bytes: u64,
    /// Desugared C type spelling of the field (e.g. `"void *"`).
    pub type_spelling: String,
    /// Whether the field is a C bit-field.
    pub is_bitfield: bool,
    /// Whether the field has pointer type.
    pub is_pointer: bool,
}

/// Complete layout evidence for a C record (`struct` or `union`) in one
/// translation unit and target configuration.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RecordLayoutEvidence {
    /// C record tag name (empty for anonymous records).
    pub record_tag: String,
    /// Whether the record is a `union`.
    pub is_union: bool,
    /// Whether the record is anonymous (unnamed).
    pub is_anonymous: bool,
    /// Target triple / ABI identity (e.g. `"x86_64-unknown-linux-gnu"`).
    pub target: String,
    /// Total record size in bytes (`sizeof`).
    pub size_bytes: u64,
    /// Required record alignment in bytes (`_Alignof`).
    pub align_bytes: u64,
    /// Fields of the record in layout order.
    pub fields: Vec<FieldLayoutEvidence>,
}

impl RecordLayoutEvidence {
    /// Canonical JSON SHA-256 hex digest of this record layout.
    ///
    /// Covers the record tag, union/anonymous flags, target, total size,
    /// alignment, and every field's name, offset, size, type spelling, and
    /// bit-field/pointer flags.
    #[must_use]
    pub fn layout_sha256(&self) -> String {
        let canonical_json = serde_json::to_vec(self)
            .expect("RecordLayoutEvidence JSON serialization is infallible");
        qcore_schemas::sha256_hex(&canonical_json)
    }
}

/// Declaration evidence for a C global variable in one translation unit.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GlobalDeclEvidence {
    /// Linker symbol name of the global variable.
    pub symbol: String,
    /// Target triple / ABI identity.
    pub target: String,
    /// Desugared C type spelling of the global variable.
    pub type_spelling: String,
    /// Object size in bytes (`sizeof`).
    pub size_bytes: u64,
    /// Whether the declaration has external linkage (`!static`).
    pub is_external: bool,
    /// Whether the symbol has weak or tentative/common linkage.
    pub is_weak_or_common: bool,
}

/// Canonical cross-module identity of an admitted global or record-field place.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlaceIdentity {
    /// An external, non-weak, non-common global variable place.
    Global {
        symbol: String,
        target: String,
        type_spelling: String,
        size_bytes: u64,
        canonical_key: String,
    },
    /// A direct, non-bit-field member of a named non-union C struct.
    RecordField {
        record_tag: String,
        field_name: String,
        offset_bytes: u64,
        size_bytes: u64,
        field_type: String,
        record_layout_sha256: String,
        target: String,
        canonical_key: String,
    },
}

impl PlaceIdentity {
    /// Stable canonical key uniquely naming this place identity.
    #[must_use]
    pub fn canonical_key(&self) -> &str {
        match self {
            Self::Global { canonical_key, .. } | Self::RecordField { canonical_key, .. } => {
                canonical_key.as_str()
            }
        }
    }
}

/// Fail-closed refusal reason when deriving or unifying a cross-module place
/// identity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlaceIdentityRefusal {
    /// Unions are not admitted as cross-module pointer places.
    UnionNotAdmitted,
    /// Bit-fields are not admitted as cross-module pointer places.
    BitfieldNotAdmitted,
    /// Anonymous records have no stable cross-unit tag identity.
    AnonymousRecord,
    /// Field accesses performed through a record cast are not admitted.
    RecordCastNotAdmitted,
    /// Requested field does not exist in the record (or field names differ).
    FieldNotFound,
    /// Global variable is internal (`static`), weak, or common.
    NonExternalOrWeakGlobal,
    /// Target triples do not match across translation units.
    TargetMismatch,
    /// Record layout digest, offset, size, tag, or canonical key does not match.
    LayoutMismatch,
    /// Type spellings or place kinds do not match (or type spelling is empty).
    TypeMismatch,
    /// Symbol name or target identity is empty.
    EmptySymbolOrTarget,
}

impl fmt::Display for PlaceIdentityRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::UnionNotAdmitted => "union records are not admitted as cross-module places",
            Self::BitfieldNotAdmitted => {
                "bit-field members are not admitted as cross-module places"
            }
            Self::AnonymousRecord => "anonymous records are not admitted as cross-module places",
            Self::RecordCastNotAdmitted => {
                "field accesses via record casts are not admitted as cross-module places"
            }
            Self::FieldNotFound => "record field was not found or does not match",
            Self::NonExternalOrWeakGlobal => {
                "global variable must have strong external linkage (non-static, non-weak, non-common)"
            }
            Self::TargetMismatch => "cross-unit target identities do not match",
            Self::LayoutMismatch => "cross-unit layout, offset, size, or digest does not match",
            Self::TypeMismatch => "cross-unit type spelling or place kind does not match",
            Self::EmptySymbolOrTarget => "symbol name and target identity must be non-empty",
        };
        f.write_str(message)
    }
}

impl std::error::Error for PlaceIdentityRefusal {}

/// Normalize ASCII whitespace inside a C type spelling.
fn normalize_type_spelling(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Derive a canonical [`PlaceIdentity::Global`] from global declaration
/// evidence, refusing internal, weak, common, untyped, zero-sized, or
/// unnamed/untargeted declarations fail-closed.
pub fn derive_global_place(
    decl: &GlobalDeclEvidence,
) -> Result<PlaceIdentity, PlaceIdentityRefusal> {
    let symbol = decl.symbol.trim();
    let target = decl.target.trim();
    if symbol.is_empty() || target.is_empty() {
        return Err(PlaceIdentityRefusal::EmptySymbolOrTarget);
    }
    if !decl.is_external || decl.is_weak_or_common {
        return Err(PlaceIdentityRefusal::NonExternalOrWeakGlobal);
    }
    let type_spelling = normalize_type_spelling(&decl.type_spelling);
    if type_spelling.is_empty() {
        return Err(PlaceIdentityRefusal::TypeMismatch);
    }
    if decl.size_bytes == 0 {
        return Err(PlaceIdentityRefusal::LayoutMismatch);
    }

    let canonical_key = format!(
        "global:{target}:{symbol}:{}:{type_spelling}",
        decl.size_bytes
    );
    Ok(PlaceIdentity::Global {
        symbol: symbol.to_string(),
        target: target.to_string(),
        type_spelling,
        size_bytes: decl.size_bytes,
        canonical_key,
    })
}

/// Derive a canonical [`PlaceIdentity::RecordField`] from record layout
/// evidence, refusing record casts, unions, anonymous records, empty targets,
/// missing or duplicate fields, bit-fields, untyped fields, and out-of-bounds
/// or zero-sized layouts fail-closed.
pub fn derive_record_field_place(
    record: &RecordLayoutEvidence,
    field_name: &str,
    accessed_via_record_cast: bool,
) -> Result<PlaceIdentity, PlaceIdentityRefusal> {
    if accessed_via_record_cast {
        return Err(PlaceIdentityRefusal::RecordCastNotAdmitted);
    }
    if record.is_union {
        return Err(PlaceIdentityRefusal::UnionNotAdmitted);
    }
    let record_tag = record.record_tag.trim();
    if record.is_anonymous || record_tag.is_empty() {
        return Err(PlaceIdentityRefusal::AnonymousRecord);
    }
    let target = record.target.trim();
    if target.is_empty() {
        return Err(PlaceIdentityRefusal::EmptySymbolOrTarget);
    }
    if record.size_bytes == 0 || record.align_bytes == 0 {
        return Err(PlaceIdentityRefusal::LayoutMismatch);
    }

    let requested_field = field_name.trim();
    if requested_field.is_empty() {
        return Err(PlaceIdentityRefusal::FieldNotFound);
    }

    let mut matching = record
        .fields
        .iter()
        .filter(|field| field.name.trim() == requested_field);
    let Some(field) = matching.next() else {
        return Err(PlaceIdentityRefusal::FieldNotFound);
    };
    if matching.next().is_some() {
        return Err(PlaceIdentityRefusal::LayoutMismatch);
    }
    if field.is_bitfield {
        return Err(PlaceIdentityRefusal::BitfieldNotAdmitted);
    }

    let field_type = normalize_type_spelling(&field.type_spelling);
    if field_type.is_empty() {
        return Err(PlaceIdentityRefusal::TypeMismatch);
    }
    if field.size_bytes == 0
        || field
            .offset_bytes
            .checked_add(field.size_bytes)
            .is_none_or(|end| end > record.size_bytes)
    {
        return Err(PlaceIdentityRefusal::LayoutMismatch);
    }

    let record_layout_sha256 = record.layout_sha256();
    let canonical_key = format!(
        "record_field:{target}:{record_tag}:{requested_field}@{}+{}:{field_type}#{record_layout_sha256}",
        field.offset_bytes, field.size_bytes
    );

    Ok(PlaceIdentity::RecordField {
        record_tag: record_tag.to_string(),
        field_name: requested_field.to_string(),
        offset_bytes: field.offset_bytes,
        size_bytes: field.size_bytes,
        field_type,
        record_layout_sha256,
        target: target.to_string(),
        canonical_key,
    })
}

/// Unify two cross-unit [`PlaceIdentity`] values.
///
/// Returns `Ok(a.clone())` iff both identify the exact same place across
/// translation units (same variant, symbol or record tag + field name, target,
/// type, offset, size, `record_layout_sha256`, and canonical key). Otherwise
/// returns the specific fail-closed [`PlaceIdentityRefusal`].
pub fn unify_cross_unit_places(
    a: &PlaceIdentity,
    b: &PlaceIdentity,
) -> Result<PlaceIdentity, PlaceIdentityRefusal> {
    match (a, b) {
        (
            PlaceIdentity::Global {
                symbol: sym_a,
                target: tgt_a,
                type_spelling: ty_a,
                size_bytes: sz_a,
                canonical_key: key_a,
            },
            PlaceIdentity::Global {
                symbol: sym_b,
                target: tgt_b,
                type_spelling: ty_b,
                size_bytes: sz_b,
                canonical_key: key_b,
            },
        ) => {
            if sym_a.trim().is_empty()
                || sym_b.trim().is_empty()
                || tgt_a.trim().is_empty()
                || tgt_b.trim().is_empty()
            {
                return Err(PlaceIdentityRefusal::EmptySymbolOrTarget);
            }
            if tgt_a != tgt_b {
                return Err(PlaceIdentityRefusal::TargetMismatch);
            }
            if sym_a != sym_b {
                return Err(PlaceIdentityRefusal::LayoutMismatch);
            }
            if ty_a.trim().is_empty() || ty_b.trim().is_empty() || ty_a != ty_b {
                return Err(PlaceIdentityRefusal::TypeMismatch);
            }
            if sz_a != sz_b || *sz_a == 0 || key_a.trim().is_empty() || key_a != key_b {
                return Err(PlaceIdentityRefusal::LayoutMismatch);
            }
            Ok(a.clone())
        }
        (
            PlaceIdentity::RecordField {
                record_tag: tag_a,
                field_name: fld_a,
                offset_bytes: off_a,
                size_bytes: sz_a,
                field_type: ty_a,
                record_layout_sha256: sha_a,
                target: tgt_a,
                canonical_key: key_a,
            },
            PlaceIdentity::RecordField {
                record_tag: tag_b,
                field_name: fld_b,
                offset_bytes: off_b,
                size_bytes: sz_b,
                field_type: ty_b,
                record_layout_sha256: sha_b,
                target: tgt_b,
                canonical_key: key_b,
            },
        ) => {
            if tgt_a.trim().is_empty() || tgt_b.trim().is_empty() {
                return Err(PlaceIdentityRefusal::EmptySymbolOrTarget);
            }
            if tag_a.trim().is_empty() || tag_b.trim().is_empty() {
                return Err(PlaceIdentityRefusal::AnonymousRecord);
            }
            if tgt_a != tgt_b {
                return Err(PlaceIdentityRefusal::TargetMismatch);
            }
            if tag_a != tag_b {
                return Err(PlaceIdentityRefusal::LayoutMismatch);
            }
            if fld_a.trim().is_empty() || fld_b.trim().is_empty() || fld_a != fld_b {
                return Err(PlaceIdentityRefusal::FieldNotFound);
            }
            if ty_a.trim().is_empty() || ty_b.trim().is_empty() || ty_a != ty_b {
                return Err(PlaceIdentityRefusal::TypeMismatch);
            }
            if off_a != off_b
                || sz_a != sz_b
                || *sz_a == 0
                || sha_a.trim().is_empty()
                || sha_a != sha_b
                || key_a.trim().is_empty()
                || key_a != key_b
            {
                return Err(PlaceIdentityRefusal::LayoutMismatch);
            }
            Ok(a.clone())
        }
        (PlaceIdentity::Global { .. }, PlaceIdentity::RecordField { .. })
        | (PlaceIdentity::RecordField { .. }, PlaceIdentity::Global { .. }) => {
            Err(PlaceIdentityRefusal::TypeMismatch)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_global_decl() -> GlobalDeclEvidence {
        GlobalDeclEvidence {
            symbol: "g_flb_ctx".to_string(),
            target: "x86_64-unknown-linux-gnu".to_string(),
            type_spelling: "struct flb_ctx *".to_string(),
            size_bytes: 8,
            is_external: true,
            is_weak_or_common: false,
        }
    }

    fn sample_record_layout() -> RecordLayoutEvidence {
        RecordLayoutEvidence {
            record_tag: "flb_input_instance".to_string(),
            is_union: false,
            is_anonymous: false,
            target: "x86_64-unknown-linux-gnu".to_string(),
            size_bytes: 24,
            align_bytes: 8,
            fields: vec![
                FieldLayoutEvidence {
                    name: "id".to_string(),
                    offset_bytes: 0,
                    size_bytes: 4,
                    type_spelling: "int".to_string(),
                    is_bitfield: false,
                    is_pointer: false,
                },
                FieldLayoutEvidence {
                    name: "context".to_string(),
                    offset_bytes: 8,
                    size_bytes: 8,
                    type_spelling: "void *".to_string(),
                    is_bitfield: false,
                    is_pointer: true,
                },
                FieldLayoutEvidence {
                    name: "config".to_string(),
                    offset_bytes: 16,
                    size_bytes: 8,
                    type_spelling: "struct flb_config *".to_string(),
                    is_bitfield: false,
                    is_pointer: true,
                },
            ],
        }
    }

    #[test]
    fn canonical_global_identity_and_unification() {
        let decl_a = sample_global_decl();
        let decl_b = sample_global_decl();

        let place_a = derive_global_place(&decl_a).expect("valid external global");
        let place_b = derive_global_place(&decl_b).expect("valid external global");

        assert_eq!(place_a, place_b);
        assert_eq!(
            place_a.canonical_key(),
            "global:x86_64-unknown-linux-gnu:g_flb_ctx:8:struct flb_ctx *"
        );

        let unified = unify_cross_unit_places(&place_a, &place_b).expect("identical globals unify");
        assert_eq!(unified, place_a);
    }

    #[test]
    fn canonical_record_field_identity_and_unification() {
        let rec_a = sample_record_layout();
        let rec_b = sample_record_layout();
        let expected_sha = rec_a.layout_sha256();
        assert_eq!(expected_sha.len(), 64);
        assert_eq!(expected_sha, rec_b.layout_sha256());

        let place_a =
            derive_record_field_place(&rec_a, "context", false).expect("valid record field");
        let place_b =
            derive_record_field_place(&rec_b, "context", false).expect("valid record field");

        assert_eq!(place_a, place_b);
        assert_eq!(
            place_a.canonical_key(),
            format!(
                "record_field:x86_64-unknown-linux-gnu:flb_input_instance:context@8+8:void *#{expected_sha}"
            )
        );

        let unified =
            unify_cross_unit_places(&place_a, &place_b).expect("identical record fields unify");
        assert_eq!(unified, place_a);
    }

    #[test]
    fn union_is_refused() {
        let mut rec = sample_record_layout();
        rec.is_union = true;

        assert_eq!(
            derive_record_field_place(&rec, "context", false),
            Err(PlaceIdentityRefusal::UnionNotAdmitted)
        );
    }

    #[test]
    fn bitfield_is_refused() {
        let mut rec = sample_record_layout();
        rec.fields[0].is_bitfield = true;

        assert_eq!(
            derive_record_field_place(&rec, "id", false),
            Err(PlaceIdentityRefusal::BitfieldNotAdmitted)
        );
    }

    #[test]
    fn anonymous_record_is_refused() {
        let mut rec = sample_record_layout();
        rec.is_anonymous = true;
        assert_eq!(
            derive_record_field_place(&rec, "context", false),
            Err(PlaceIdentityRefusal::AnonymousRecord)
        );

        let mut empty_tag = sample_record_layout();
        empty_tag.record_tag = "   ".to_string();
        assert_eq!(
            derive_record_field_place(&empty_tag, "context", false),
            Err(PlaceIdentityRefusal::AnonymousRecord)
        );
    }

    #[test]
    fn record_cast_is_refused() {
        let rec = sample_record_layout();

        assert_eq!(
            derive_record_field_place(&rec, "context", true),
            Err(PlaceIdentityRefusal::RecordCastNotAdmitted)
        );
    }

    #[test]
    fn missing_field_is_refused() {
        let rec = sample_record_layout();

        assert_eq!(
            derive_record_field_place(&rec, "nonexistent", false),
            Err(PlaceIdentityRefusal::FieldNotFound)
        );
    }

    #[test]
    fn internal_and_weak_globals_are_refused() {
        let mut internal = sample_global_decl();
        internal.is_external = false;
        assert_eq!(
            derive_global_place(&internal),
            Err(PlaceIdentityRefusal::NonExternalOrWeakGlobal)
        );

        let mut weak = sample_global_decl();
        weak.is_weak_or_common = true;
        assert_eq!(
            derive_global_place(&weak),
            Err(PlaceIdentityRefusal::NonExternalOrWeakGlobal)
        );
    }

    #[test]
    fn empty_symbol_or_target_is_refused() {
        let mut empty_sym = sample_global_decl();
        empty_sym.symbol = "  ".to_string();
        assert_eq!(
            derive_global_place(&empty_sym),
            Err(PlaceIdentityRefusal::EmptySymbolOrTarget)
        );

        let mut empty_tgt = sample_global_decl();
        empty_tgt.target.clear();
        assert_eq!(
            derive_global_place(&empty_tgt),
            Err(PlaceIdentityRefusal::EmptySymbolOrTarget)
        );

        let mut rec_empty_tgt = sample_record_layout();
        rec_empty_tgt.target = "".to_string();
        assert_eq!(
            derive_record_field_place(&rec_empty_tgt, "context", false),
            Err(PlaceIdentityRefusal::EmptySymbolOrTarget)
        );
    }

    #[test]
    fn offset_mismatch_is_refused() {
        let rec_a = sample_record_layout();
        let mut rec_b = sample_record_layout();
        rec_b.size_bytes = 32;
        rec_b.fields[1].offset_bytes = 16;
        rec_b.fields[2].offset_bytes = 24;

        let place_a = derive_record_field_place(&rec_a, "context", false).unwrap();
        let place_b = derive_record_field_place(&rec_b, "context", false).unwrap();

        assert_eq!(
            unify_cross_unit_places(&place_a, &place_b),
            Err(PlaceIdentityRefusal::LayoutMismatch)
        );
    }

    #[test]
    fn size_mismatch_is_refused() {
        let decl_a = sample_global_decl();
        let mut decl_b = sample_global_decl();
        decl_b.size_bytes = 4;

        let g_a = derive_global_place(&decl_a).unwrap();
        let g_b = derive_global_place(&decl_b).unwrap();
        assert_eq!(
            unify_cross_unit_places(&g_a, &g_b),
            Err(PlaceIdentityRefusal::LayoutMismatch)
        );

        let rec_a = sample_record_layout();
        let mut rec_b = sample_record_layout();
        rec_b.fields[1].size_bytes = 4;
        let f_a = derive_record_field_place(&rec_a, "context", false).unwrap();
        let f_b = derive_record_field_place(&rec_b, "context", false).unwrap();
        assert_eq!(
            unify_cross_unit_places(&f_a, &f_b),
            Err(PlaceIdentityRefusal::LayoutMismatch)
        );
    }

    #[test]
    fn sibling_layout_digest_mismatch_is_refused() {
        let rec_a = sample_record_layout();
        let mut rec_b = sample_record_layout();
        // Same target field (`context` at offset 8, size 8, `void *`), but a
        // macro-conditional sibling field changes the enclosing layout digest.
        rec_b.size_bytes = 32;
        rec_b.fields.push(FieldLayoutEvidence {
            name: "debug_cookie".to_string(),
            offset_bytes: 24,
            size_bytes: 8,
            type_spelling: "unsigned long long".to_string(),
            is_bitfield: false,
            is_pointer: false,
        });

        let place_a = derive_record_field_place(&rec_a, "context", false).unwrap();
        let place_b = derive_record_field_place(&rec_b, "context", false).unwrap();
        assert_ne!(rec_a.layout_sha256(), rec_b.layout_sha256());

        assert_eq!(
            unify_cross_unit_places(&place_a, &place_b),
            Err(PlaceIdentityRefusal::LayoutMismatch)
        );
    }

    #[test]
    fn target_mismatch_is_refused() {
        let decl_a = sample_global_decl();
        let mut decl_b = sample_global_decl();
        decl_b.target = "aarch64-unknown-linux-gnu".to_string();

        let g_a = derive_global_place(&decl_a).unwrap();
        let g_b = derive_global_place(&decl_b).unwrap();
        assert_eq!(
            unify_cross_unit_places(&g_a, &g_b),
            Err(PlaceIdentityRefusal::TargetMismatch)
        );

        let rec_a = sample_record_layout();
        let mut rec_b = sample_record_layout();
        rec_b.target = "aarch64-unknown-linux-gnu".to_string();
        let f_a = derive_record_field_place(&rec_a, "context", false).unwrap();
        let f_b = derive_record_field_place(&rec_b, "context", false).unwrap();
        assert_eq!(
            unify_cross_unit_places(&f_a, &f_b),
            Err(PlaceIdentityRefusal::TargetMismatch)
        );
    }

    #[test]
    fn type_mismatch_is_refused() {
        let decl_a = sample_global_decl();
        let mut decl_b = sample_global_decl();
        decl_b.type_spelling = "void *".to_string();

        let g_a = derive_global_place(&decl_a).unwrap();
        let g_b = derive_global_place(&decl_b).unwrap();
        assert_eq!(
            unify_cross_unit_places(&g_a, &g_b),
            Err(PlaceIdentityRefusal::TypeMismatch)
        );

        let rec_a = sample_record_layout();
        let mut rec_b = sample_record_layout();
        rec_b.fields[1].type_spelling = "char *".to_string();
        let f_a = derive_record_field_place(&rec_a, "context", false).unwrap();
        let f_b = derive_record_field_place(&rec_b, "context", false).unwrap();
        assert_eq!(
            unify_cross_unit_places(&f_a, &f_b),
            Err(PlaceIdentityRefusal::TypeMismatch)
        );
    }

    #[test]
    fn cross_variant_and_distinct_field_or_tag_unification_refused() {
        let g = derive_global_place(&sample_global_decl()).unwrap();
        let rec = sample_record_layout();
        let f_ctx = derive_record_field_place(&rec, "context", false).unwrap();
        let f_cfg = derive_record_field_place(&rec, "config", false).unwrap();

        assert_eq!(
            unify_cross_unit_places(&g, &f_ctx),
            Err(PlaceIdentityRefusal::TypeMismatch)
        );
        assert_eq!(
            unify_cross_unit_places(&f_ctx, &f_cfg),
            Err(PlaceIdentityRefusal::FieldNotFound)
        );

        let mut other_tag = sample_record_layout();
        other_tag.record_tag = "flb_output_instance".to_string();
        let f_other = derive_record_field_place(&other_tag, "context", false).unwrap();
        assert_eq!(
            unify_cross_unit_places(&f_ctx, &f_other),
            Err(PlaceIdentityRefusal::LayoutMismatch)
        );
    }

    #[test]
    fn serde_json_and_postcard_round_trip() {
        let global = derive_global_place(&sample_global_decl()).unwrap();
        let record = sample_record_layout();
        let field = derive_record_field_place(&record, "context", false).unwrap();
        let refusals = vec![
            PlaceIdentityRefusal::UnionNotAdmitted,
            PlaceIdentityRefusal::BitfieldNotAdmitted,
            PlaceIdentityRefusal::AnonymousRecord,
            PlaceIdentityRefusal::RecordCastNotAdmitted,
            PlaceIdentityRefusal::FieldNotFound,
            PlaceIdentityRefusal::NonExternalOrWeakGlobal,
            PlaceIdentityRefusal::TargetMismatch,
            PlaceIdentityRefusal::LayoutMismatch,
            PlaceIdentityRefusal::TypeMismatch,
            PlaceIdentityRefusal::EmptySymbolOrTarget,
        ];

        for place in [&global, &field] {
            let json = serde_json::to_string(place).expect("json serialize place");
            let from_json: PlaceIdentity =
                serde_json::from_str(&json).expect("json deserialize place");
            assert_eq!(&from_json, place);

            let bytes = postcard::to_stdvec(place).expect("postcard serialize place");
            let from_postcard: PlaceIdentity =
                postcard::from_bytes(&bytes).expect("postcard deserialize place");
            assert_eq!(&from_postcard, place);
        }

        let rec_json = serde_json::to_string(&record).expect("json serialize record");
        let rec_from_json: RecordLayoutEvidence =
            serde_json::from_str(&rec_json).expect("json deserialize record");
        assert_eq!(rec_from_json, record);

        let rec_bytes = postcard::to_stdvec(&record).expect("postcard serialize record");
        let rec_from_postcard: RecordLayoutEvidence =
            postcard::from_bytes(&rec_bytes).expect("postcard deserialize record");
        assert_eq!(rec_from_postcard, record);

        let ref_json = serde_json::to_string(&refusals).expect("json serialize refusals");
        let ref_from_json: Vec<PlaceIdentityRefusal> =
            serde_json::from_str(&ref_json).expect("json deserialize refusals");
        assert_eq!(ref_from_json, refusals);

        let ref_bytes = postcard::to_stdvec(&refusals).expect("postcard serialize refusals");
        let ref_from_postcard: Vec<PlaceIdentityRefusal> =
            postcard::from_bytes(&ref_bytes).expect("postcard deserialize refusals");
        assert_eq!(ref_from_postcard, refusals);
    }
}
