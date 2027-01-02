// SPDX-License-Identifier: Apache-2.0

//! Source review on the prepared function-linker route. These observations identify
//! unresolved obligations for review. They are never an input to a custody verdict.

use super::{
    ANALYSIS_STACK, BoundsContracts, C11TranslationUnit, Shape, address_actual, analyze_function,
    callee_name, decl_ref, defined_names, function_references, index_unit, kids, kind,
    named_outside_bodies, offset_of, qual, shape, strip, target_facts,
};
use crate::index_invalidation::{self, Event, IntType};
use crate::legacy_c::{PreparedTranslationUnit, ResourceContracts};
use crate::loop_walk_order::{
    ForExitSource, ForIncrementPhase, LoopKind, PassEnd, joins_for_exit,
    records_increment_observations, rejoins_pass,
};
use qcore_contract::array_bounds_contract::{bounds_provider_search, load_bounds_providers};
use qcore_contract::audited_project::AuditedProject;
use qcore_core::array_refinement::{ArrayExtent, IndexRefinement, RefinementVerdict};
use qcore_schemas::contract::ResourceParameterMode;
use qcore_schemas::relational_post::{RelationOp, ReturnRelation};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ObservationKind {
    FixedArrayWrite,
    UninitializedCallArgument,
    ReleaseAfterEscape,
    UncheckedZeroIndexDeref,
    LoopCarriedDanglingPointer,
    UncheckedSnprintfTruncation,
    UncheckedNullableReturn,
    SourceReviewUnavailable,
}

/// A reason the local source check cannot establish a write bound or an argument's
/// initialization. Absence of observations carries no clearance for either property.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SourceObservation {
    pub status: qcore_schemas::verdict::Verdict,
    pub kind: ObservationKind,
    pub site: String,
    pub message: String,
}

pub(crate) fn collect(
    prepared: &PreparedTranslationUnit,
    contracts: &ResourceContracts,
    primary: &str,
) -> Result<BTreeMap<String, Vec<SourceObservation>>, String> {
    let source = prepared
        .preprocessed_source()
        .map_err(ToString::to_string)?;
    let names = prepared.inventory().definitions();
    if names.is_empty() {
        return Ok(BTreeMap::new());
    }
    let unit = C11TranslationUnit {
        source,
        preprocessor_options: prepared.preprocessor_options().to_vec(),
        dialect: prepared.dialect(),
        ..Default::default()
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(ANALYSIS_STACK)
            .spawn_scoped(scope, || {
                let (ast, struct_embeddings) = selected_ast_and_struct_embeddings(
                    source,
                    &unit,
                    &names.iter().cloned().collect(),
                )?;
                let index = index_unit(&ast);
                let defined = defined_names(&ast);
                let (intra_tu_writes, confirmed_written_on_return) =
                    infer_intra_tu_write_summaries(&index.functions, &defined, contracts);
                let written_body_confirmed =
                    verify_declared_written_bodies(&index.functions, contracts, &intra_tu_writes);
                let mut variadic_tails =
                    qcore_contract::contract_loader::declared_variadic_data_tails(contracts)
                        .unwrap_or_default();
                variadic_tails.extend(
                    qcore_contract::contract_loader::declared_variadic_borrowed_tails(contracts)
                        .unwrap_or_default(),
                );
                let unit_target = crate::legacy_c::unit_target(&unit.preprocessor_options);
                let target_triple = unit_target
                    .as_deref()
                    .unwrap_or(ResourceContracts::UNKNOWN_TARGET);
                let depends_on = qcore_contract::depends_on_contract::load_depends_on_contracts(
                    contracts.source_assumptions(),
                )?
                .specialize_for_target(target_triple);
                let discharged_depends = verify_tu_depends_on(
                    &index.functions,
                    &defined,
                    &named_outside_bodies(&ast),
                    &depends_on,
                );
                let mut array_bounds =
                    qcore_contract::array_bounds_contract::load_array_bounds_contracts(
                        contracts.source_assumptions(),
                    )?;
                // The audited project is not known here, so only the tool's own
                // `providers/` may supply contracts by default.
                let search = bounds_provider_search(AuditedProject::default());
                if !contracts.source_assumptions().is_empty()
                    && let Ok((mut provider_bounds, _)) = load_bounds_providers(&[], &search)
                    && provider_bounds.extend(array_bounds.clone()).is_ok()
                {
                    array_bounds = provider_bounds;
                }
                let array_bounds = array_bounds.specialize_for_target(target_triple);
                let mut target = None;
                let mut by_function = BTreeMap::new();
                let lines = std::iter::once(0)
                    .chain(source.match_indices('\n').map(|(offset, _)| offset + 1))
                    .collect::<Vec<_>>();
                for name in names {
                    let mut review = Review {
                        contracts,
                        intra_tu_writes: &intra_tu_writes,
                        written_body_confirmed: &written_body_confirmed,
                        confirmed_written_on_return: &confirmed_written_on_return,
                        variadic_tails: &variadic_tails,
                        depends_on: &depends_on,
                        array_bounds: &array_bounds,
                        struct_embeddings: &struct_embeddings,
                        typedefs: &index.typedefs,
                        formal_params: BTreeSet::new(),
                        decl_desugared_types: BTreeMap::new(),
                        local_types: BTreeMap::new(),
                        unsigned_locals: BTreeSet::new(),
                        int_types: BTreeMap::new(),
                        unsigned_bit_widths: BTreeMap::new(),
                        signed_bit_widths: BTreeMap::new(),
                        const_locals: BTreeMap::new(),
                        array_extents: BTreeMap::new(),
                        array_dims: BTreeMap::new(),
                        array_names: BTreeMap::new(),
                        array_alias_ptrs: BTreeMap::new(),
                        array_byte_sizes: BTreeMap::new(),
                        write_verdicts: BTreeMap::new(),
                        witnesses: BTreeSet::new(),
                        reassigned_locals: BTreeSet::new(),
                        guard_decls: BTreeMap::new(),
                        decayed: BTreeSet::new(),
                        handed_out: BTreeSet::new(),
                        defined: &defined,
                        arrays: BTreeSet::new(),
                        writes: BTreeMap::new(),
                        observations: BTreeSet::new(),
                        unsafe_observations: BTreeSet::new(),
                        goto_targets: BTreeMap::new(),
                        forward_only_labels: BTreeSet::new(),
                        break_exit: None,
                        continue_exit: None,
                        switch_context: None,
                    };
                    let decl = index.functions.get(name);
                    let Some(body) =
                        decl.and_then(|decl| kids(decl).find(|n| kind(n) == "CompoundStmt"))
                    else {
                        by_function.insert(
                            name.clone(),
                            vec![SourceObservation {
                                status: qcore_schemas::verdict::Verdict::Unknown,
                                kind: ObservationKind::SourceReviewUnavailable,
                                site: primary.to_owned(),
                                message: format!("missing typed definition for {name}"),
                            }],
                        );
                        continue;
                    };
                    review.witnesses = protected_witnesses(body);
                    review.forward_only_labels = collect_forward_only_labels(body);
                    let param_ids: Vec<String> = decl
                        .into_iter()
                        .flat_map(|decl| kids(decl))
                        .filter(|n| kind(n) == "ParmVarDecl")
                        .filter_map(|parm| {
                            let id = parm["id"].as_str()?;
                            let ty = qual(parm);
                            let written_ty = parm["type"]["qualType"].as_str().unwrap_or(&ty);
                            review
                                .decl_desugared_types
                                .insert(id.to_owned(), ty.clone());
                            if is_unsigned_int_type(&ty) || is_unsigned_int_type(written_ty) {
                                review.unsigned_locals.insert(id.to_owned());
                            }
                            if let Some(int_type) = IntType::of_spelling(&ty) {
                                review.int_types.insert(id.to_owned(), int_type);
                            }
                            if let Some(bits) = unsigned_int_bit_width(&ty, written_ty) {
                                review.unsigned_bit_widths.insert(id.to_owned(), bits);
                            } else if let Some(bits) = signed_int_bit_width(&ty, written_ty) {
                                review.signed_bit_widths.insert(id.to_owned(), bits);
                            }
                            Some(id.to_owned())
                        })
                        .collect();
                    // A parameter the body may reassign can point at a local.
                    let mut reassigned = BTreeSet::new();
                    assigned_ids(body, &mut reassigned);
                    review.formal_params = param_ids
                        .iter()
                        .filter(|id| !reassigned.contains(*id))
                        .cloned()
                        .collect();
                    reassigned_local_ids(body, &mut review.reassigned_locals);
                    review.guard_decls = guard_decls(
                        decl.into_iter()
                            .flat_map(|decl| kids(decl))
                            .filter(|n| kind(n) == "ParmVarDecl"),
                        body,
                    );
                    decayed_members(body, &mut review.decayed);
                    let decayed = &review.decayed;
                    review.witnesses.retain(|id| !decayed.contains(id));
                    review.handed_out_arrays(body);
                    let mut entry_state = State {
                        address_taken_so_far: review.decayed.clone(),
                        ..State::default()
                    };
                    for effect in discharged_depends.get(name).into_iter().flatten() {
                        entry_state.assume(effect, &param_ids);
                    }
                    review.walk(body, &mut entry_state);
                    review.record_unwalked_writes(body);
                    let mut unsafe_writes: BTreeMap<usize, String> = review
                        .write_verdicts
                        .iter()
                        .filter(|(_, (verdict, _))| *verdict == RefinementVerdict::Unsafe)
                        .map(|(offset, (_, message))| (*offset, message.clone()))
                        .collect();
                    if !review.writes.is_empty() || !unsafe_writes.is_empty() {
                        if target.is_none() {
                            target = Some(target_facts(&unit)?);
                        }
                        let bounds = analyze_function(
                            &index,
                            target.as_ref().expect("loaded target"),
                            &BoundsContracts::default(),
                            source,
                            name,
                        );
                        // Aggregate all element-access and dereference bounds results per
                        // source offset using worst-case precedence:
                        // violation > non-in-bounds > in-bounds. This prevents an in-bounds
                        // outer dimension of `a[0][i]` from masking an unproved/OOB inner
                        // dimension at the same offset.
                        let mut bounds_by_offset: BTreeMap<usize, String> = BTreeMap::new();
                        for access in bounds.accesses {
                            if !matches!(access.kind, "element-access" | "dereference")
                                || access.actual.starts_with("excluded:")
                            {
                                continue;
                            }
                            let Some(offset) = access.offset else {
                                continue;
                            };
                            bounds_by_offset
                                .entry(offset)
                                .and_modify(|cur| {
                                    if *cur == "violation" {
                                        return;
                                    }
                                    if access.actual == "violation"
                                        || (*cur == "in-bounds" && access.actual != "in-bounds")
                                    {
                                        *cur = access.actual.clone();
                                    }
                                })
                                .or_insert(access.actual);
                        }
                        let mut seen_offsets: BTreeSet<usize> = BTreeSet::new();
                        for (offset, actual) in bounds_by_offset {
                            seen_offsets.insert(offset);
                            // Two readers of one write: neither's proof stands
                            // against the other's refutation.
                            if actual == "in-bounds" {
                                if let Some(message) = unsafe_writes.remove(&offset) {
                                    review.observations.insert((
                                        offset,
                                        ObservationKind::FixedArrayWrite,
                                        format!("{message}; the bounds consumer disagrees"),
                                    ));
                                }
                                continue;
                            }
                            let Some(array) = review.writes.get(&offset) else {
                                continue;
                            };
                            let walked = review
                                .write_verdicts
                                .get(&offset)
                                .map_or(RefinementVerdict::Unknown, |(verdict, _)| *verdict);
                            let violation = actual == "violation";
                            match walked {
                                RefinementVerdict::Unsafe => {}
                                RefinementVerdict::Safe if !violation => {}
                                RefinementVerdict::Unknown if violation => {
                                    unsafe_writes.insert(
                                        offset,
                                        format!("write to automatic array {array}: violation"),
                                    );
                                }
                                RefinementVerdict::Safe | RefinementVerdict::Unknown => {
                                    review.observations.insert((
                                        offset,
                                        ObservationKind::FixedArrayWrite,
                                        format!("write to automatic array {array}: {actual}"),
                                    ));
                                }
                            }
                        }
                        // Fail-closed: any inventoried write not reported by the bounds
                        // consumer still emits `Unknown` unless proved `Safe` or `Unsafe`.
                        for (&offset, array) in &review.writes {
                            if seen_offsets.contains(&offset) {
                                continue;
                            }
                            let walked = review
                                .write_verdicts
                                .get(&offset)
                                .map_or(RefinementVerdict::Unknown, |(verdict, _)| *verdict);
                            if walked == RefinementVerdict::Unknown {
                                review.observations.insert((
                                    offset,
                                    ObservationKind::FixedArrayWrite,
                                    format!("write to automatic array {array}: unproved"),
                                ));
                            }
                        }
                    }
                    let mut function_observations: Vec<SourceObservation> = review
                        .observations
                        .into_iter()
                        .map(|(offset, kind, message)| {
                            let line = lines.partition_point(|start| *start <= offset);
                            SourceObservation {
                                status: qcore_schemas::verdict::Verdict::Unknown,
                                kind,
                                site: prepared.locations().site(line, primary),
                                message,
                            }
                        })
                        .collect();
                    for (offset, message) in unsafe_writes {
                        let line = lines.partition_point(|start| *start <= offset);
                        function_observations.push(SourceObservation {
                            status: qcore_schemas::verdict::Verdict::Unsafe,
                            kind: ObservationKind::FixedArrayWrite,
                            site: prepared.locations().site(line, primary),
                            message,
                        });
                    }
                    for (offset, kind, message) in review.unsafe_observations {
                        let line = lines.partition_point(|start| *start <= offset);
                        function_observations.push(SourceObservation {
                            status: qcore_schemas::verdict::Verdict::Unsafe,
                            kind,
                            site: prepared.locations().site(line, primary),
                            message,
                        });
                    }
                    if !function_observations.is_empty() {
                        function_observations.sort();
                        function_observations.dedup();
                        by_function.insert(name.clone(), function_observations);
                    }
                }
                Ok(by_function)
            })
            .map_err(|error| format!("cannot start the source review: {error}"))?
            .join()
            .map_err(|_| "source review worker panicked".to_owned())?
    })
}

/// Read the selected Clang JSON AST declarations for `wanted` functions while
/// simultaneously populating the closed TU [`StructEmbeddingRegistry`] from
/// complete `RecordDecl` definitions in the same single pass (Card X1 / U17,
/// Rule 11rb). Preserves rule 13r (`DepthGuard` / `DEPTH_REFUSAL`).
fn selected_ast_and_struct_embeddings(
    source: &str,
    unit: &C11TranslationUnit<'_>,
    wanted: &BTreeSet<String>,
) -> Result<
    (
        Value,
        qcore_contract::distinct_type_disjointness::StructEmbeddingRegistry,
    ),
    String,
> {
    use crate::deep_unit_ast::DEPTH_REFUSAL;
    crate::typed_c_ast::translation_unit_ast_read(source, unit, |reader| {
        select_declarations_with_struct_embeddings(reader, wanted)
    })
    .map_err(|error| {
        if error.contains(DEPTH_REFUSAL) {
            DEPTH_REFUSAL.to_owned()
        } else {
            error
        }
    })
}

fn select_declarations_with_struct_embeddings(
    input: impl std::io::Read,
    wanted: &BTreeSet<String>,
) -> Result<
    (
        Value,
        qcore_contract::distinct_type_disjointness::StructEmbeddingRegistry,
    ),
    serde_json::Error,
> {
    use serde::de::DeserializeSeed;
    let mut kept = Vec::new();
    let mut struct_embeddings =
        qcore_contract::distinct_type_disjointness::StructEmbeddingRegistry::new();
    let mut typedefs = BTreeMap::new();
    let mut deserializer = serde_json::Deserializer::from_reader(std::io::BufReader::new(
        crate::deep_unit_ast::DepthGuard::new(input),
    ));
    deserializer.disable_recursion_limit();
    SourceObsTopSeed {
        wanted,
        kept: &mut kept,
        struct_embeddings: &mut struct_embeddings,
        typedefs: &mut typedefs,
    }
    .deserialize(&mut deserializer)?;
    Ok((
        serde_json::json!({ "kind": "TranslationUnitDecl", "inner": kept }),
        struct_embeddings,
    ))
}

struct SourceObsTopSeed<'a> {
    wanted: &'a BTreeSet<String>,
    kept: &'a mut Vec<Value>,
    struct_embeddings: &'a mut qcore_contract::distinct_type_disjointness::StructEmbeddingRegistry,
    typedefs: &'a mut BTreeMap<String, String>,
}

impl<'de> serde::de::DeserializeSeed<'de> for SourceObsTopSeed<'_> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> serde::de::Visitor<'de> for SourceObsTopSeed<'_> {
    type Value = ();
    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a Clang translation-unit AST")
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            if key == "inner" {
                map.next_value_seed(SourceObsInnerSeed {
                    wanted: self.wanted,
                    kept: &mut *self.kept,
                    struct_embeddings: &mut *self.struct_embeddings,
                    typedefs: &mut *self.typedefs,
                })?;
            } else {
                map.next_value::<serde::de::IgnoredAny>()?;
            }
        }
        Ok(())
    }
}

struct SourceObsInnerSeed<'a> {
    wanted: &'a BTreeSet<String>,
    kept: &'a mut Vec<Value>,
    struct_embeddings: &'a mut qcore_contract::distinct_type_disjointness::StructEmbeddingRegistry,
    typedefs: &'a mut BTreeMap<String, String>,
}

impl<'de> serde::de::DeserializeSeed<'de> for SourceObsInnerSeed<'_> {
    type Value = ();
    fn deserialize<D: serde::Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> serde::de::Visitor<'de> for SourceObsInnerSeed<'_> {
    type Value = ();
    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the translation unit's declarations")
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while let Some(decl) = seq.next_element::<Value>()? {
            let name = decl["name"].as_str().unwrap_or("");
            match kind(&decl) {
                "FunctionDecl" if self.wanted.contains(name) => self.kept.push(decl),
                "FunctionDecl" => {
                    let parameters = kids(&decl)
                        .filter(|c| kind(c) == "ParmVarDecl")
                        .map(|c| {
                            serde_json::json!({"kind": "ParmVarDecl", "type": c["type"].clone()})
                        })
                        .collect::<Vec<_>>();
                    self.kept.push(serde_json::json!({
                        "kind": "FunctionDecl", "name": name, "inner": parameters,
                        "functionRefs": function_references(&decl),
                        "defined": kids(&decl).any(|c| kind(c) == "CompoundStmt"),
                    }));
                }
                "VarDecl" => self.kept.push(serde_json::json!({
                    "kind": "VarDecl", "id": decl["id"].clone(), "name": name, "type": decl["type"].clone(),
                    "functionRefs": function_references(&decl),
                })),
                "EnumDecl" => self.kept.push(decl),
                "TypedefDecl" => {
                    if !name.is_empty() {
                        self.typedefs.insert(name.to_owned(), qual(&decl));
                    }
                    self.kept.push(serde_json::json!({
                        "kind": "TypedefDecl", "name": name, "type": decl["type"].clone(),
                    }));
                }
                "RecordDecl" => {
                    collect_struct_embeddings(&decl, self.struct_embeddings, self.typedefs);
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn collect_struct_embeddings(
    decl: &Value,
    registry: &mut qcore_contract::distinct_type_disjointness::StructEmbeddingRegistry,
    typedefs: &BTreeMap<String, String>,
) {
    if kind(decl) != "RecordDecl" || decl["completeDefinition"].as_bool() != Some(true) {
        return;
    }
    let tag_used = decl["tagUsed"].as_str().unwrap_or("");
    if !matches!(tag_used, "struct" | "union") {
        return;
    }
    let name = decl["name"].as_str().unwrap_or("");
    if name.is_empty() {
        return;
    }
    let mut embedded = BTreeSet::new();
    collect_record_member_embeds(decl, &mut embedded, registry, typedefs);
    let key = if tag_used == "struct" {
        name.to_owned()
    } else {
        format!("union:{name}")
    };
    registry.register_struct(key, embedded);
}

fn collect_record_member_embeds(
    record: &Value,
    embedded: &mut BTreeSet<String>,
    registry: &mut qcore_contract::distinct_type_disjointness::StructEmbeddingRegistry,
    typedefs: &BTreeMap<String, String>,
) {
    for child in kids(record) {
        match kind(child) {
            "FieldDecl" => {
                if let Some(tag) = extract_by_value_record_embed(&qual(child), typedefs) {
                    embedded.insert(tag);
                }
            }
            "RecordDecl" => {
                let child_name = child["name"].as_str().unwrap_or("");
                if child_name.is_empty() {
                    // Anonymous nested struct/union contributes its fields directly
                    // to the enclosing record's by-value storage.
                    collect_record_member_embeds(child, embedded, registry, typedefs);
                } else {
                    // Named nested struct/union is registered under its own tag;
                    // any field of that type will link it via its `FieldDecl`.
                    collect_struct_embeddings(child, registry, typedefs);
                }
            }
            _ => {}
        }
    }
}

fn is_c_qualifier_tok(tok: &str) -> bool {
    matches!(
        tok,
        "const" | "volatile" | "restrict" | "__restrict" | "__restrict__" | "_Atomic"
    )
}

fn is_c_ident_tok(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn resolve_typedef_chain<'a>(
    mut ident: &'a str,
    typedefs: &'a BTreeMap<String, String>,
) -> Option<&'a str> {
    let mut resolved = None;
    for _ in 0..8 {
        let next = typedefs.get(ident)?.trim();
        resolved = Some(next);
        let tokens: Vec<&str> = next
            .split_whitespace()
            .filter(|tok| !is_c_qualifier_tok(tok))
            .collect();
        if let [single] = tokens.as_slice()
            && is_c_ident_tok(single)
            && *single != ident
            && typedefs.contains_key(*single)
        {
            ident = single;
            continue;
        }
        break;
    }
    resolved
}

fn resolve_pointer_type_with_typedefs(ty: &str, typedefs: &BTreeMap<String, String>) -> String {
    let trimmed = ty.trim();
    let star_count = trimmed.bytes().filter(|&b| b == b'*').count();
    if star_count == 1
        && let Some((lhs, rhs)) = trimmed.split_once('*')
        && rhs.split_whitespace().all(is_c_qualifier_tok)
    {
        let tokens: Vec<&str> = lhs
            .split_whitespace()
            .filter(|tok| !is_c_qualifier_tok(tok))
            .collect();
        if let [ident] = tokens.as_slice()
            && is_c_ident_tok(ident)
            && let Some(target) = resolve_typedef_chain(ident, typedefs)
        {
            return format!("{target} *");
        }
    } else if star_count == 0 {
        let tokens: Vec<&str> = trimmed
            .split_whitespace()
            .filter(|tok| !is_c_qualifier_tok(tok))
            .collect();
        if let [ident] = tokens.as_slice()
            && is_c_ident_tok(ident)
            && let Some(target) = resolve_typedef_chain(ident, typedefs)
        {
            return target.to_owned();
        }
    }
    trimmed.to_owned()
}

fn extract_by_value_record_embed(ty: &str, typedefs: &BTreeMap<String, String>) -> Option<String> {
    let trimmed = ty.trim();
    if trimmed.contains('*') || trimmed.contains('(') {
        return None;
    }
    // Strip array dimensions (e.g. `struct inner[4]`, `struct inner[]`) because
    // an array member embeds elements of `struct inner` by value.
    let base = trimmed.split('[').next().unwrap_or("").trim();
    let tokens: Vec<&str> = base
        .split_whitespace()
        .filter(|tok| !is_c_qualifier_tok(tok))
        .collect();
    match tokens.as_slice() {
        ["struct", tag] if is_c_ident_tok(tag) => Some((*tag).to_owned()),
        ["union", tag] if is_c_ident_tok(tag) => Some(format!("union:{tag}")),
        [ident] if is_c_ident_tok(ident) => {
            let resolved = resolve_typedef_chain(ident, typedefs)?;
            if resolved.contains('*') || resolved.contains('(') {
                return None;
            }
            let r_tokens: Vec<&str> = resolved
                .split('[')
                .next()
                .unwrap_or("")
                .split_whitespace()
                .filter(|tok| !is_c_qualifier_tok(tok))
                .collect();
            match r_tokens.as_slice() {
                ["struct", tag] if is_c_ident_tok(tag) => Some((*tag).to_owned()),
                ["union", tag] if is_c_ident_tok(tag) => Some(format!("union:{tag}")),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb): the locals of a
/// body that [`status_witness::admitted`](crate::status_witness::admitted)
/// keeps as status witnesses: automatic (a `VarDecl` with no storage class),
/// not `volatile`, and never the base of a `&` anywhere in the body. Nothing
/// but a statement naming such a variable can change it, and the walk reads
/// every such statement.
fn protected_witnesses(body: &Value) -> BTreeSet<String> {
    local_decls(std::iter::empty(), body)
        .into_iter()
        .filter(|(_, decl)| crate::status_witness::admitted(*decl))
        .map(|(id, _)| id)
        .collect()
}

/// Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS (rule 11rb, clause 3): the
/// declaration facts of every parameter and local a correlated guard may key
/// on. A parameter is an automatic object of the activation, so it is
/// admitted on the same terms as a local.
fn guard_decls<'a>(
    params: impl Iterator<Item = &'a Value>,
    body: &Value,
) -> BTreeMap<String, crate::status_witness::WitnessDecl> {
    local_decls(params, body)
}

/// The parameters (`params`, automatic) and local `VarDecl`s of a body, with
/// storage, qualifier and address-taken facts.
fn local_decls<'a>(
    params: impl Iterator<Item = &'a Value>,
    body: &Value,
) -> BTreeMap<String, crate::status_witness::WitnessDecl> {
    fn visit<'a>(
        node: &'a Value,
        locals: &mut BTreeMap<&'a str, (bool, bool)>,
        taken: &mut BTreeSet<&'a str>,
    ) {
        match kind(node) {
            "VarDecl" => {
                if let Some(id) = node["id"].as_str() {
                    locals.insert(
                        id,
                        (
                            node["storageClass"].as_str().is_none(),
                            qual(node).contains("volatile"),
                        ),
                    );
                }
            }
            "UnaryOperator" if node["opcode"] == "&" => {
                if let Some(id) = kids(node).next().and_then(direct_object_base_id) {
                    taken.insert(id);
                }
            }
            _ => {}
        }
        for child in crate::typed_c_ast::children(node) {
            visit(child, locals, taken);
        }
    }
    let (mut locals, mut taken) = (BTreeMap::new(), BTreeSet::new());
    for param in params {
        if let Some(id) = param["id"].as_str() {
            locals.insert(id, (true, qual(param).contains("volatile")));
        }
    }
    visit(body, &mut locals, &mut taken);
    locals
        .into_iter()
        .map(|(id, (automatic, volatile))| {
            (
                id.to_owned(),
                crate::status_witness::WitnessDecl {
                    automatic,
                    volatile,
                    address_taken: taken.contains(id),
                },
            )
        })
        .collect()
}

/// Card ARRAY-BOUNDS-INDEX-INVALIDATION: the variables an array member of
/// which decays outside a subscript. That hands out a pointer into the object,
/// as `&` does.
fn decayed_members(node: &Value, out: &mut BTreeSet<String>) {
    for child in crate::typed_c_ast::children(node) {
        if kind(node) != "ArraySubscriptExpr"
            && kind(child) == "ImplicitCastExpr"
            && child["castKind"] == "ArrayToPointerDecay"
            && let Some(member) = kids(child).next().map(strip)
            && kind(member) == "MemberExpr"
            && let Some(id) = lvalue_base_id(member)
        {
            out.insert(id.to_owned());
        }
        decayed_members(child, out);
    }
}

/// Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb): every variable a
/// statement may write: an assignment's, compound assignment's or
/// increment's variable, a variable whose address is taken, and a declared
/// variable.
fn assigned_ids(node: &Value, out: &mut BTreeSet<String>) {
    match kind(node) {
        "BinaryOperator" if node["opcode"] == "=" => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "CompoundAssignOperator" => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--" | "&")) => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "VarDecl" => {
            if let Some(id) = node["id"].as_str() {
                out.insert(id.to_owned());
            }
        }
        _ => {}
    }
    for child in crate::typed_c_ast::children(node) {
        assigned_ids(child, out);
    }
}

/// Card UNINIT-ARG-LOCAL-POINTER-ALIAS: every local/parameter whose own
/// storage is directly written or address-taken anywhere in the body
/// (`p = ...`, `p += ...`, `p++`, `p--`, `&p`). Stops at pointer dereference
/// (`*p = ...`, `p->f = ...`) via `direct_object_base_id`, because storing
/// through `p` mutates the pointee rather than reassigning `p`.
fn reassigned_local_ids(node: &Value, out: &mut BTreeSet<String>) {
    match kind(node) {
        "BinaryOperator" if node["opcode"] == "=" => {
            if let Some(id) = kids(node).next().and_then(direct_object_base_id) {
                out.insert(id.to_owned());
            }
        }
        "CompoundAssignOperator" => {
            if let Some(id) = kids(node).next().and_then(direct_object_base_id) {
                out.insert(id.to_owned());
            }
        }
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--" | "&")) => {
            if let Some(id) = kids(node).next().and_then(direct_object_base_id) {
                out.insert(id.to_owned());
            }
        }
        _ => {}
    }
    for child in crate::typed_c_ast::children(node) {
        reassigned_local_ids(child, out);
    }
}

/// Card `UNINIT-ARG-CONDITION-ASSIGNMENT`: automatic locals unconditionally
/// written by a plain assignment (`v = rhs`) whenever `node` is evaluated to
/// completion. Short-circuited right-hand sides (`&&`, `||`), conditional
/// branches (`?:`), unevaluated operands (`sizeof`), GNU statement expressions
/// (`({ ... })`), and unknown AST node kinds are skipped fail-closed.
fn collect_expr_must_assigned(node: &Value, out: &mut BTreeSet<String>) {
    let children = crate::typed_c_ast::children(node);
    match kind(node) {
        "BinaryOperator" => {
            if let [left, right] = children {
                match node["opcode"].as_str() {
                    Some("=") => {
                        collect_expr_must_assigned(right, out);
                        collect_expr_must_assigned(left, out);
                        if let Some((id, _, _)) = decl_ref(left) {
                            out.insert(id.to_owned());
                        }
                    }
                    Some("&&" | "||") => {
                        // Only the left operand is unconditionally evaluated.
                        collect_expr_must_assigned(left, out);
                    }
                    _ => {
                        collect_expr_must_assigned(left, out);
                        collect_expr_must_assigned(right, out);
                    }
                }
            }
        }
        "ConditionalOperator" => {
            if let [cond, _, _] = children {
                collect_expr_must_assigned(cond, out);
            }
        }
        "ParenExpr"
        | "ImplicitCastExpr"
        | "CStyleCastExpr"
        | "UnaryOperator"
        | "CallExpr"
        | "MemberExpr"
        | "ArraySubscriptExpr"
        | "CompoundAssignOperator"
        | "ConstantExpr"
        | "InitListExpr" => {
            for child in children {
                collect_expr_must_assigned(child, out);
            }
        }
        _ => {}
    }
}

/// Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb): the walk reads a
/// loop body once, from the incoming state, so a status recorded before the
/// loop would reach a later pass although a statement of the loop rewrote its
/// witness. On loop entry, every status whose witness the loop's statements
/// (`parts`: condition, increment and body) may write is dropped. Card
/// SOURCE-REVIEW-GUARD-WITNESS-ALIAS (rule 11rb, clause 3): so is every
/// correlated guard whose base the loop may write.
/// True when every write to `target_id` inside `parts` is a unit increment
/// (`x++` / `++x` / `x += 1`), never a decrement or general assignment.
fn only_incremented_in(parts: &[Value], target_id: &str) -> bool {
    fn walk_inc(node: &Value, target_id: &str, saw_inc: &mut bool) -> bool {
        match kind(node) {
            "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--")) => {
                if let [left] = crate::typed_c_ast::children(node)
                    && let Some((id, _, _)) = decl_ref(left)
                    && id == target_id
                {
                    if node["opcode"] == "++" {
                        *saw_inc = true;
                    } else {
                        return false;
                    }
                }
            }
            "CompoundAssignOperator" => {
                if let [left, right] = crate::typed_c_ast::children(node)
                    && let Some((id, _, _)) = decl_ref(left)
                    && id == target_id
                {
                    if node["opcode"] == "+="
                        && signed_int_literal(operand(right)).is_some_and(|k| k >= 0)
                    {
                        *saw_inc = true;
                    } else {
                        return false;
                    }
                }
            }
            "BinaryOperator" if node["opcode"] == "=" => {
                if let [left, _] = crate::typed_c_ast::children(node)
                    && let Some((id, _, _)) = decl_ref(left)
                    && id == target_id
                {
                    return false;
                }
            }
            _ => {}
        }
        for child in kids(node) {
            if !walk_inc(child, target_id, saw_inc) {
                return false;
            }
        }
        true
    }
    let mut saw_inc = false;
    for part in parts {
        if !walk_inc(part, target_id, &mut saw_inc) {
            return false;
        }
    }
    saw_inc
}

/// True when `node` contains any `continue`, `goto`, or label statement that
/// could divert control flow back into an enclosing loop or allow jumping past
/// an unconditional exit.
fn contains_continue_goto_or_label(node: &Value) -> bool {
    if matches!(
        kind(node),
        "ContinueStmt" | "GotoStmt" | "IndirectGotoStmt" | "LabelStmt"
    ) {
        return true;
    }
    crate::typed_c_ast::children(node)
        .iter()
        .any(contains_continue_goto_or_label)
}

/// True when `node` unconditionally exits the immediately enclosing loop via
/// `break` or `return` on every path (assuming no `continue`/`goto`/label
/// inside `node`). Nested loops and switches return `false` because their
/// `break` exits only the inner construct.
fn stmt_exits_enclosing_loop(node: &Value) -> bool {
    match kind(node) {
        "BreakStmt" | "ReturnStmt" => true,
        "CompoundStmt" => crate::typed_c_ast::children(node)
            .last()
            .is_some_and(stmt_exits_enclosing_loop),
        "IfStmt" => match crate::typed_c_ast::children(node) {
            [_, yes, no] => stmt_exits_enclosing_loop(yes) && stmt_exits_enclosing_loop(no),
            _ => false,
        },
        _ => false,
    }
}

/// True when `node` unconditionally exits the immediately enclosing loop and
/// contains no `continue`, `goto`, or label statements.
fn stmt_unconditionally_exits_loop(node: &Value) -> bool {
    !contains_continue_goto_or_label(node) && stmt_exits_enclosing_loop(node)
}

/// Like [`assigned_ids`], but omits writes inside branches of a loop body that
/// unconditionally exit the loop (`break` / `return` with no `continue`,
/// `goto`, or labels). Those writes can never reach a loop back-edge; their
/// effect within the exiting branch and after the loop is still tracked by
/// `walk` and `break_exit`. Nested loops/switches fall back to [`assigned_ids`]
/// because their `break` does not exit the outer loop.
fn loop_carried_assigned_ids(node: &Value, out: &mut BTreeSet<String>) {
    if stmt_unconditionally_exits_loop(node) {
        return;
    }
    match kind(node) {
        "ForStmt" | "WhileStmt" | "DoStmt" | "SwitchStmt" => {
            assigned_ids(node, out);
            return;
        }
        "IfStmt" => {
            if let [cond, rest @ ..] = crate::typed_c_ast::children(node) {
                assigned_ids(cond, out);
                for branch in rest {
                    loop_carried_assigned_ids(branch, out);
                }
            }
            return;
        }
        "BinaryOperator" if node["opcode"] == "=" => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "CompoundAssignOperator" => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--" | "&")) => {
            if let Some(id) = kids(node).next().and_then(lvalue_base_id) {
                out.insert(id.to_owned());
            }
        }
        "VarDecl" => {
            if let Some(id) = node["id"].as_str() {
                out.insert(id.to_owned());
            }
        }
        _ => {}
    }
    for child in crate::typed_c_ast::children(node) {
        loop_carried_assigned_ids(child, out);
    }
}

/// Conservative check: true when `node` may execute a call, inline assembly,
/// an atomic operation, or a write to any storage other than a protected automatic local witness.
fn may_write_memory(node: &Value, witnesses: &BTreeSet<String>) -> bool {
    match kind(node) {
        "AtomicExpr" | "CallExpr" | "GCCAsmStmt" | "MSAsmStmt" | "AsmStmt" => return true,
        "BinaryOperator" if node["opcode"] == "=" => {
            let direct_witness = kids(node)
                .next()
                .and_then(|l| decl_ref(strip(l)))
                .is_some_and(|(id, _, _)| witnesses.contains(id));
            if !direct_witness {
                return true;
            }
        }
        "CompoundAssignOperator" => {
            let direct_witness = kids(node)
                .next()
                .and_then(|l| decl_ref(strip(l)))
                .is_some_and(|(id, _, _)| witnesses.contains(id));
            if !direct_witness {
                return true;
            }
        }
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--")) => {
            let direct_witness = kids(node)
                .next()
                .and_then(|l| decl_ref(strip(l)))
                .is_some_and(|(id, _, _)| witnesses.contains(id));
            if !direct_witness {
                return true;
            }
        }
        _ => {}
    }
    crate::typed_c_ast::children(node)
        .iter()
        .any(|child| may_write_memory(child, witnesses))
}

/// One call whose result a condition may test: its callee, the slots a
/// relational disposition may fill (by address), and, card
/// OUT-PARAM-ON-RETURN-INIT (rule 123), the variables a standing
/// return-correlated write fills, each exactly `&x`, with its relation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SliceKey {
    /// Address of a slice path: `&rkbuf->rkbuf_reader`, `&slice`, `&s.reader`.
    AddrOf(GuardKey),
    /// Pointer value of a slice path: `slice`, `rkbuf->slice_ptr`.
    PtrVal(GuardKey),
}

impl SliceKey {
    fn base_id(&self) -> &str {
        match self {
            Self::AddrOf(k) | Self::PtrVal(k) => &k.base_id,
        }
    }
}

/// Strictly positive, non-overflowing byte count for slice-underflow
/// correlation (card `UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION`, Lean parity
/// `QCore.UninitLibrdkafkaReadCorrelation`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SliceLen {
    /// Exact positive byte count (`1..=u32::MAX`).
    Const(u64),
    /// `sizeof(T)` for a canonical C type `T` (always `>= 1` by C11 §6.5.3.4).
    SizeofType(String),
    /// Non-negative constant offset `<= u32::MAX / 2` plus `sizeof(T)`
    /// (from `rd_slice_peek(slice, off, dst, sizeof(v))`).
    OffsetPlusSizeof(u64, String),
    /// Non-address-taken automatic local proven `>= 1` at the read call site.
    Var(String),
}

impl SliceLen {
    fn mentions_var(&self, var_id: &str) -> bool {
        matches!(self, Self::Var(id) if id == var_id)
    }
}

/// Card `UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION`: pure decision predicate for
/// recording a slice-underflow fact `len > rd_slice_remains(slice)` on the
/// `== 0` failure edge of `rd_slice_read` / `rd_slice_peek`.
/// Mirrors `QCore.UninitLibrdkafkaReadCorrelation.sliceUnderflowRecorded`.
const fn slice_underflow_recorded(
    is_slice_reader: bool,
    slice_pure: bool,
    len_positive: bool,
    no_overflow: bool,
    edge_implies_zero: bool,
) -> bool {
    is_slice_reader && slice_pure && len_positive && no_overflow && edge_implies_zero
}

/// Card `UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION`: whether `check_len >= underflow_len`
/// holds structurally so that `underflow_len > remains` implies `check_len > remains`.
/// Mirrors `QCore.UninitLibrdkafkaReadCorrelation.sliceLenCovers`.
fn slice_len_covers(check_len: &SliceLen, underflow_len: &SliceLen) -> bool {
    match (check_len, underflow_len) {
        (SliceLen::Const(c), SliceLen::Const(u)) => *c >= *u,
        (SliceLen::SizeofType(t1), SliceLen::SizeofType(t2)) => t1 == t2,
        (SliceLen::OffsetPlusSizeof(o1, t1), SliceLen::OffsetPlusSizeof(o2, t2)) => {
            t1 == t2 && *o1 >= *o2
        }
        (SliceLen::OffsetPlusSizeof(_, t1), SliceLen::SizeofType(t2)) => t1 == t2,
        (SliceLen::Var(v1), SliceLen::Var(v2)) => v1 == v2,
        _ => false,
    }
}

/// Card `UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION`: pure decision predicate for
/// pruning an unreachable edge whose comparison `check_len OP rd_slice_remains(slice)`
/// contradicts an active slice-underflow fact `underflow_len > rd_slice_remains(slice)`.
/// Mirrors `QCore.UninitLibrdkafkaReadCorrelation.sliceUnderflowContradicts`.
const fn slice_underflow_contradicts(
    slice_matches: bool,
    len_covers: bool,
    eff_op_contradicts_gt: bool,
    not_invalidated: bool,
) -> bool {
    slice_matches && len_covers && eff_op_contradicts_gt && not_invalidated
}

/// Card `UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION`: pure decision predicate for
/// whether a `rd_slice_read` / `rd_slice_peek` write covers the full destination
/// object `&x` (refusing partial writes fail-closed).
/// Mirrors `QCore.UninitLibrdkafkaReadCorrelation.rdSliceWriteCoversObject`.
const fn rd_slice_write_covers_object(
    exact_actual: bool,
    size_covers_object: bool,
    stands: bool,
) -> bool {
    exact_actual && size_covers_object && stands
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CallStatus {
    callee: String,
    relational: bool,
    outputs: Vec<(usize, String)>,
    written: Vec<(String, ReturnRelation)>,
    possible_returns: Option<BTreeSet<i64>>,
    /// Proven lower bound `ret >= lo` from the callee's same-TU body
    /// (`QCore.GuardedCallStatusJoin`).
    return_lower_bound: Option<i64>,
    /// Card **RETURN-CORRELATED-WRITE-BYTE-COUNT**: when the call's return
    /// value passed through a narrowing integer conversion, the representable
    /// range `[lo, hi]` of the narrowed type.
    narrowed_bounds: Option<(i64, i64)>,
    /// Card **UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION**: for `rd_slice_read` /
    /// `rd_slice_peek` with a strictly positive, non-overflowing byte count,
    /// the slice-underflow fact `(slice_key, required_len)` that holds when
    /// the call returns `0` (`required_len > rd_slice_remains(slice)`).
    failure_slice_underflow: Option<(SliceKey, SliceLen)>,
}

/// Narrow a proven lower bound `lo` (`ret >= lo`) by branch edge `edge`
/// (`QCore.GuardedCallStatusJoin.narrowLowerBound`).
fn narrow_lower_bound(lo: i64, edge: ReturnRelation) -> i64 {
    match edge.op {
        RelationOp::Ne => {
            if edge.constant == lo {
                lo.saturating_add(1)
            } else {
                lo
            }
        }
        RelationOp::Ge => lo.max(edge.constant),
        RelationOp::Gt => lo.max(edge.constant.saturating_add(1)),
        RelationOp::Eq => lo.max(edge.constant),
        RelationOp::Lt | RelationOp::Le => lo,
    }
}

/// Whether `ret >= lo` guarantees `fact.holds(ret)`
/// (`QCore.GuardedCallStatusJoin.lowerBoundImplies`).
fn lower_bound_implies(lo: i64, fact: ReturnRelation) -> bool {
    match fact.op {
        RelationOp::Gt | RelationOp::Ne => lo > fact.constant,
        RelationOp::Ge => lo >= fact.constant,
        RelationOp::Eq | RelationOp::Lt | RelationOp::Le => false,
    }
}

fn format_refinement_range(r: &IndexRefinement) -> String {
    match (r.lo, r.hi) {
        (Some(lo), Some(hi)) if lo == hi => format!("exact {lo}"),
        (Some(lo), Some(hi)) => format!("[{lo}, {hi}]"),
        (Some(lo), None) => format!("[{lo}, +inf)"),
        (None, Some(hi)) => format!("(-inf, {hi}]"),
        (None, None) => "unconstrained".to_owned(),
    }
}

fn relation_impossible_in_refinement(rel: ReturnRelation, r: &IndexRefinement) -> bool {
    if let (Some(lo), Some(hi)) = (r.lo, r.hi)
        && lo == hi
    {
        return !rel.holds(lo);
    }
    let c = i128::from(rel.constant);
    match rel.op {
        RelationOp::Eq => r.lo.is_some_and(|lo| lo > c) || r.hi.is_some_and(|hi| hi < c),
        RelationOp::Lt => r.lo.is_some_and(|lo| lo >= c),
        RelationOp::Le => r.lo.is_some_and(|lo| lo > c),
        RelationOp::Gt => r.hi.is_some_and(|hi| hi <= c),
        RelationOp::Ge => r.hi.is_some_and(|hi| hi < c),
        RelationOp::Ne => false,
    }
}

/// Card OUT-PARAM-ON-RETURN-INIT (rule 123): the variable `x` of an actual
/// that is exactly `&x`, allowing only a qualification cast, so the callee's
/// pointee type is `x`'s own.
fn exact_address_actual(node: &Value) -> Option<&str> {
    let mut node = strip(node);
    while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        let inner = strip(kids(node).next()?);
        let ok = node["castKind"] == "NoOp"
            || (node["castKind"] == "BitCast"
                && (matches!(qual(node).as_str(), "void *" | "unsigned char *" | "char *")
                    || (matches!(qual(node).as_str(), "void **" | "const void **")
                        && qual(inner).matches('*').count() >= 2)));
        if !ok {
            break;
        }
        node = inner;
    }
    if kind(node) == "UnaryOperator" && node["opcode"] == "&" {
        let (id, decl_kind, _) = decl_ref(kids(node).next()?)?;
        if decl_kind == "VarDecl" {
            return Some(id);
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct GuardKey {
    base_id: String,
    fields: Vec<String>,
    /// Some member of the path is reached through `->`.
    through_pointer: bool,
    /// True iff the path is a single-hop pointer root `p->f(.g)*` with no
    /// nested `->` hops and no `union` member access along the chain.
    single_arrow_struct_path: bool,
}

impl GuardKey {
    /// Returns the C struct field path segments of this guard key, excluding
    /// any trailing predicate tag (`>0`, `&mask`, `==const`).
    fn struct_field_path(&self) -> &[String] {
        let len = self
            .fields
            .iter()
            .take_while(|seg| {
                seg.as_bytes()
                    .first()
                    .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'_')
            })
            .count();
        &self.fields[..len]
    }
}

/// Non-empty, sorted, deduplicated conjunction of guard literals.
type GuardConj = Vec<(GuardKey, bool)>;

const MAX_GUARD_CONJ_ATOMS: usize = 4;
const MAX_FINITE_CONST_VALUES: usize = 8;

fn canonical_conj(atoms: impl IntoIterator<Item = (GuardKey, bool)>) -> Option<GuardConj> {
    let set: BTreeSet<(GuardKey, bool)> = atoms.into_iter().collect();
    if set.is_empty() || set.len() > MAX_GUARD_CONJ_ATOMS {
        return None;
    }
    for (k, truth) in &set {
        if set.contains(&(k.clone(), !*truth)) {
            return None;
        }
    }
    Some(set.into_iter().collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct EscapedHandle {
    var_name: String,
    holder_field: String,
    /// Strict variable inequalities `(a, b)` (`a < b`) proved to hold on every
    /// path that performed this escape without unlinking/nulling it.
    active_strict_lt: BTreeSet<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct UncheckedZeroIndex {
    var_name: String,
    container_expr: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SnprintfResult {
    var_name: String,
    cap_const: Option<i128>,
    cap_var: Option<String>,
}

#[derive(Default, Clone)]
struct State {
    missing: BTreeMap<String, String>,
    /// A named call result and the slots that call received directly by address.
    statuses: BTreeMap<String, CallStatus>,
    /// Automatic variables definitely initialized whenever a conjunction of
    /// pure guard predicates (`x`, `p->f`, `flags & M`, `a && b`) holds.
    guarded_init: BTreeMap<GuardConj, BTreeSet<String>>,
    /// Card GUARDED-CALL-STATUS-JOIN: call statuses valid whenever a guard
    /// conjunction holds (e.g. `sp_process_data` on `task->aggregate_keys != 1`
    /// whose return value `ret` is tested after the `if/else` join). Invalidated
    /// identically to `guarded_init` and `statuses`.
    guarded_statuses: BTreeMap<GuardConj, BTreeMap<String, CallStatus>>,
    /// Non-address-taken automatic scalar flags and non-pointer local struct/union
    /// member paths (`x`, `u.f`) whose exact truth value is known along the
    /// current path (e.g. `drop = FLB_FALSE`, `plugin_instance.generic = NULL`).
    known_bool: BTreeMap<GuardKey, bool>,
    /// Pending return-correlated finite constant-value sets for out-params:
    /// `guard_key -> Vec<(var_id, ReturnRelation, BTreeSet<i64>)>`. Promoted
    /// into `possible_values` when `guard_key` is tested with a relation
    /// implying `ReturnRelation`; cleared on any call/asm/atomic/memory write.
    pending_const_outs: BTreeMap<GuardKey, Vec<(String, ReturnRelation, BTreeSet<i64>)>>,
    /// Automatic locals whose current integer value is proven to lie in a small
    /// finite set of constants (prunes unreachable `else` branches in exhaustive
    /// `if/else if` chains). Cleared for address-taken locals on any call/write.
    possible_values: BTreeMap<String, BTreeSet<i64>>,
    /// Decidable linear-difference index refinements per automatic scalar local
    /// (`qcore_core::array_refinement::IndexRefinement`).
    refinements: BTreeMap<String, IndexRefinement>,
    /// Local `char[N]` arrays guaranteed NUL-terminated within at most `max_len`
    /// bytes (C11 §7.21.6.5 `snprintf`/`vsnprintf` postcondition).
    nul_terminated_max: BTreeMap<String, u64>,
    /// Pointer pairs `(ptr_id, base_id)` proven in-bounds (`base <= ptr <= base + ext`)
    /// via discharged `quant #depends_on ... ensures in_bounds(#ptr, #base)`.
    in_bounds_ptrs: BTreeSet<(String, String)>,
    /// Card ARRAY-ACCESS-SHAPES-NOT-INVENTORIED: pointer locals provably equal
    /// to `&arr[0]` for a local fixed-size array (`ptr_id -> arr_id`), subject
    /// to rule 11rd invalidation.
    ptr_array_aliases: BTreeMap<String, String>,
    /// Card UNINIT-ARG-LOCAL-POINTER-ALIAS: block-local automatic non-volatile
    /// non-address-taken never-reassigned pointer locals initialized to `&x`
    /// with matching pointee type (`ptr_id -> target_var_id`). Intersected on
    /// control-flow joins.
    local_ptr_aliases: BTreeMap<String, String>,
    /// Card UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION: proved slice-underflow
    /// facts `(slice_key, required_len)` meaning `required_len > rd_slice_remains(slice)`
    /// holds on the current path. Invalidated on any memory write, mutating
    /// call (other than `rd_slice_remains` / `__builtin_expect`), base-variable
    /// mutation, assembly, real loop entry, or non-matching join.
    slice_underflow: BTreeSet<(SliceKey, SliceLen)>,
    /// Card UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION: block-local non-address-taken
    /// scalar aliases `var_id -> SliceLen` (e.g. `size_t __len = (size_t)(sizeof(v));`
    /// inside `rd_kafka_buf_check_len`). Cleared on mutation, intersected on join.
    slice_len_aliases: BTreeMap<String, SliceLen>,
    /// Automatic pointer locals holding a fresh heap allocation returned by a
    /// `resource_return_owned` callee inside this function (provably disjoint
    /// from pre-existing formal parameters until reassigned or address-taken).
    fresh_owned_ptrs: BTreeSet<String>,
    /// Locally owned heap handles acquired via a `resource_return_owned` callee
    /// inside this function (`var_id -> var_name`).
    owned_handles: BTreeMap<String, String>,
    /// Locally owned handles that escaped into a non-fresh external object's
    /// member field (`holder->field = owned_var`) and have not been proved
    /// unlinked or nulled.
    escaped_owned: BTreeMap<String, EscapedHandle>,
    /// Strict variable inequalities `(lhs_id, rhs_id)` meaning `lhs < rhs`
    /// proved on the current path.
    strict_lt: BTreeSet<(String, String)>,
    /// Guarded strict inequalities `(status_var_id, exact_const) -> {(lhs, rhs)}`
    /// meaning whenever `status_var == exact_const` holds, `lhs < rhs` holds.
    guarded_strict_lt: BTreeMap<(String, i64), BTreeSet<(String, String)>>,
    /// Pointer locals assigned `&(base->...ptr[0].member)` without proving a
    /// non-empty length (`size > 0` / `size != 0` / `ptr != NULL`).
    unchecked_zero_index_ptrs: BTreeMap<String, UncheckedZeroIndex>,
    /// Member paths (normalized string keys like `base_id.via.map.size`) proved
    /// non-zero (`> 0` or `!= 0`) on the current path.
    nonzero_member_paths: BTreeSet<String>,
    /// Pointer locals holding a stale pointer derived from a loop-refilled
    /// local object (`var_id -> (var_name, source_name)`).
    stale_loop_ptrs: BTreeMap<String, (String, String)>,
    /// Automatic locals holding an `snprintf`/`vsnprintf` return value whose
    /// truncation bound (`ret < cap`) has not been verified on the current path.
    snprintf_unbounded_ret: BTreeMap<String, SnprintfResult>,
    /// Automatic pointer locals initialized from a `resource_return_owned(nullable)`
    /// callee that have not yet been checked `!= NULL` (`var_id -> (var_name, alloc_name)`).
    nullable_owned_ptrs: BTreeMap<String, (String, String)>,
    /// Pending pointer-return `in_bounds(ret, #BASE)` bindings (`ret_var -> base_var`),
    /// promoted into `in_bounds_ptrs` when `ret_var != NULL` holds on an edge.
    pending_in_bounds: BTreeMap<String, String>,
    /// Automatic locals whose address (`&v`) has been taken on at least one path
    /// reaching the current program point. Before `&v` is taken, no pointer to `v`
    /// can exist, so `known_bool` on `v` is immune to aliasing calls.
    address_taken_so_far: BTreeSet<String>,
    returned: bool,
}

impl State {
    fn join(&mut self, other: Self) {
        if self.returned {
            *self = other;
        } else if !other.returned {
            let mut next_statuses = BTreeMap::new();
            let mut status_ids: BTreeSet<String> = self.statuses.keys().cloned().collect();
            status_ids.extend(other.statuses.keys().cloned());
            for id in status_ids {
                match (self.statuses.get(&id), other.statuses.get(&id)) {
                    (Some(left), Some(right)) => {
                        if left == right {
                            next_statuses.insert(id, left.clone());
                        } else {
                            let mut shared: Vec<(String, ReturnRelation)> = Vec::new();
                            for w in &left.written {
                                let ok_on_right = right.written.contains(w)
                                    || !other.missing.contains_key(&w.0)
                                    || other
                                        .refinements
                                        .get(&id)
                                        .is_some_and(|r| relation_impossible_in_refinement(w.1, r));
                                if ok_on_right && !shared.contains(w) {
                                    shared.push(w.clone());
                                }
                            }
                            for w in &right.written {
                                let ok_on_left = !self.missing.contains_key(&w.0)
                                    || self
                                        .refinements
                                        .get(&id)
                                        .is_some_and(|r| relation_impossible_in_refinement(w.1, r));
                                if ok_on_left && !shared.contains(w) {
                                    shared.push(w.clone());
                                }
                            }
                            let possible_returns =
                                match (&left.possible_returns, &right.possible_returns) {
                                    (Some(a), Some(b)) => Some(a.union(b).copied().collect()),
                                    _ => None,
                                };
                            let return_lower_bound =
                                match (left.return_lower_bound, right.return_lower_bound) {
                                    (Some(a), Some(b)) => Some(a.min(b)),
                                    _ => None,
                                };
                            if !shared.is_empty() {
                                let narrowed_bounds =
                                    match (left.narrowed_bounds, right.narrowed_bounds) {
                                        (Some((l1, h1)), Some((l2, h2))) => {
                                            Some((l1.max(l2), h1.min(h2)))
                                        }
                                        (Some(b), None) | (None, Some(b)) => Some(b),
                                        (None, None) => None,
                                    };
                                let failure_slice_underflow = if left.failure_slice_underflow
                                    == right.failure_slice_underflow
                                {
                                    left.failure_slice_underflow.clone()
                                } else {
                                    None
                                };
                                next_statuses.insert(
                                    id,
                                    CallStatus {
                                        callee: String::new(),
                                        relational: false,
                                        outputs: Vec::new(),
                                        written: shared,
                                        possible_returns,
                                        return_lower_bound,
                                        narrowed_bounds,
                                        failure_slice_underflow,
                                    },
                                );
                            }
                        }
                    }
                    (Some(left), None) => {
                        let kept: Vec<(String, ReturnRelation)> =
                            left.written
                                .iter()
                                .filter(|(v, rel)| {
                                    !other.missing.contains_key(v)
                                        || other.refinements.get(&id).is_some_and(|r| {
                                            relation_impossible_in_refinement(*rel, r)
                                        })
                                })
                                .cloned()
                                .collect();
                        if !kept.is_empty() {
                            next_statuses.insert(
                                id,
                                CallStatus {
                                    callee: String::new(),
                                    relational: false,
                                    outputs: Vec::new(),
                                    written: kept,
                                    possible_returns: None,
                                    return_lower_bound: None,
                                    narrowed_bounds: left.narrowed_bounds,
                                    failure_slice_underflow: None,
                                },
                            );
                        }
                    }
                    (None, Some(right)) => {
                        let kept: Vec<(String, ReturnRelation)> = right
                            .written
                            .iter()
                            .filter(|(v, rel)| {
                                !self.missing.contains_key(v)
                                    || self
                                        .refinements
                                        .get(&id)
                                        .is_some_and(|r| relation_impossible_in_refinement(*rel, r))
                            })
                            .cloned()
                            .collect();
                        if !kept.is_empty() {
                            next_statuses.insert(
                                id,
                                CallStatus {
                                    callee: String::new(),
                                    relational: false,
                                    outputs: Vec::new(),
                                    written: kept,
                                    possible_returns: None,
                                    return_lower_bound: None,
                                    narrowed_bounds: right.narrowed_bounds,
                                    failure_slice_underflow: None,
                                },
                            );
                        }
                    }
                    (None, None) => {}
                }
            }
            self.statuses = next_statuses;
            self.address_taken_so_far
                .extend(other.address_taken_so_far.iter().cloned());
            // Propagate boolean-flag guarded initialization across branches:
            // if one branch has `flag == !truth` (unreachable when `flag == truth`)
            // and the other initializes `v` (either unconditionally or guarded by
            // `flag == truth`), then after the join `flag == truth` guarantees `v`
            // is initialized. If both branches are reachable when `flag == truth`,
            // `v` is guaranteed iff BOTH branches guarantee `v` under `flag == truth`.
            let mut flag_candidates: BTreeSet<GuardKey> = self.known_bool.keys().cloned().collect();
            flag_candidates.extend(other.known_bool.keys().cloned());
            for conj in self.guarded_init.keys().chain(other.guarded_init.keys()) {
                if let [(key, _)] = conj.as_slice()
                    && (!key.through_pointer || key.fields.is_empty())
                {
                    flag_candidates.insert(GuardKey {
                        base_id: key.base_id.clone(),
                        fields: key.fields.clone(),
                        through_pointer: false,
                        single_arrow_struct_path: false,
                    });
                }
            }
            let all_missing: BTreeSet<String> = self
                .missing
                .keys()
                .chain(other.missing.keys())
                .cloned()
                .collect();
            let mut extra_guarded: BTreeMap<GuardConj, BTreeSet<String>> = BTreeMap::new();
            for flag in flag_candidates {
                let through_pointer = self.address_taken_so_far.contains(&flag.base_id);
                let key = GuardKey {
                    base_id: flag.base_id.clone(),
                    fields: flag.fields.clone(),
                    through_pointer,
                    single_arrow_struct_path: false,
                };
                let direct_key = GuardKey {
                    base_id: flag.base_id.clone(),
                    fields: flag.fields.clone(),
                    through_pointer: false,
                    single_arrow_struct_path: false,
                };
                let ptr_key = GuardKey {
                    base_id: flag.base_id.clone(),
                    fields: flag.fields.clone(),
                    through_pointer: true,
                    single_arrow_struct_path: false,
                };
                for truth in [true, false] {
                    let conj = vec![(key.clone(), truth)];
                    let direct_conj = vec![(direct_key.clone(), truth)];
                    let ptr_conj = vec![(ptr_key.clone(), truth)];
                    let s_unreachable = self.known_bool.get(&direct_key).copied() == Some(!truth);
                    let o_unreachable = other.known_bool.get(&direct_key).copied() == Some(!truth);
                    let branch_inited = |st: &State| -> BTreeSet<String> {
                        let written = st.written_when(&direct_key, truth);
                        let g_direct = st.guarded_init.get(&direct_conj);
                        let g_ptr = st.guarded_init.get(&ptr_conj);
                        all_missing
                            .iter()
                            .filter(|v| {
                                !st.missing.contains_key(v.as_str())
                                    || g_direct.is_some_and(|g| g.contains(v.as_str()))
                                    || g_ptr.is_some_and(|g| g.contains(v.as_str()))
                                    || written.contains(*v)
                            })
                            .cloned()
                            .collect()
                    };
                    let combined = match (s_unreachable, o_unreachable) {
                        (true, true) => BTreeSet::new(),
                        (true, false) => branch_inited(&other),
                        (false, true) => branch_inited(self),
                        (false, false) => {
                            let mut a = branch_inited(self);
                            let b = branch_inited(&other);
                            a.retain(|v| b.contains(v));
                            a
                        }
                    };
                    if !combined.is_empty() {
                        extra_guarded.entry(conj).or_default().extend(combined);
                    }
                }
            }
            self.guarded_init.retain(|key, vars| {
                let Some(other_vars) = other.guarded_init.get(key) else {
                    return false;
                };
                vars.retain(|id| other_vars.contains(id));
                !vars.is_empty()
            });
            self.guarded_statuses.retain(|key, gmap| {
                let Some(other_gmap) = other.guarded_statuses.get(key) else {
                    return false;
                };
                gmap.retain(|sid, st| other_gmap.get(sid) == Some(st));
                !gmap.is_empty()
            });
            for (k, vars) in extra_guarded {
                self.guarded_init.entry(k).or_default().extend(vars);
            }
            self.known_bool
                .retain(|k, val| other.known_bool.get(k) == Some(val));
            self.pending_const_outs
                .retain(|k, v| other.pending_const_outs.get(k) == Some(v));
            let mut merged_vals = BTreeMap::new();
            for (id, vals) in &self.possible_values {
                if let Some(other_vals) = other.possible_values.get(id) {
                    let union: BTreeSet<i64> = vals.union(other_vals).copied().collect();
                    if union.len() <= MAX_FINITE_CONST_VALUES {
                        merged_vals.insert(id.clone(), union);
                    }
                }
            }
            self.possible_values = merged_vals;
            self.missing.extend(other.missing);
            let mut merged_refs = BTreeMap::new();
            for (id, r) in &self.refinements {
                if let Some(or) = other.refinements.get(id) {
                    let joined = r.join(or);
                    if joined != IndexRefinement::top() {
                        merged_refs.insert(id.clone(), joined);
                    }
                }
            }
            self.refinements = merged_refs;
            let mut merged_nul = BTreeMap::new();
            for (id, &max_a) in &self.nul_terminated_max {
                if let Some(&max_b) = other.nul_terminated_max.get(id) {
                    merged_nul.insert(id.clone(), max_a.max(max_b));
                }
            }
            self.nul_terminated_max = merged_nul;
            self.in_bounds_ptrs
                .retain(|pair| other.in_bounds_ptrs.contains(pair));
            self.ptr_array_aliases
                .retain(|k, v| other.ptr_array_aliases.get(k) == Some(v));
            self.local_ptr_aliases
                .retain(|k, v| other.local_ptr_aliases.get(k) == Some(v));
            self.slice_underflow
                .retain(|fact| other.slice_underflow.contains(fact));
            self.slice_len_aliases
                .retain(|k, v| other.slice_len_aliases.get(k) == Some(v));
            self.pending_in_bounds
                .retain(|k, v| other.pending_in_bounds.get(k) == Some(v));
            self.fresh_owned_ptrs
                .retain(|id| other.fresh_owned_ptrs.contains(id));
            self.owned_handles
                .retain(|id, name| other.owned_handles.get(id) == Some(name));
            for (id, other_esc) in other.escaped_owned {
                match self.escaped_owned.get_mut(&id) {
                    Some(self_esc) => {
                        self_esc
                            .active_strict_lt
                            .retain(|pair| other_esc.active_strict_lt.contains(pair));
                    }
                    None => {
                        self.escaped_owned.insert(id, other_esc);
                    }
                }
            }
            self.strict_lt.retain(|pair| other.strict_lt.contains(pair));
            self.guarded_strict_lt.retain(|key, pairs| {
                let Some(other_pairs) = other.guarded_strict_lt.get(key) else {
                    return false;
                };
                pairs.retain(|pair| other_pairs.contains(pair));
                !pairs.is_empty()
            });
            for (id, info) in other.unchecked_zero_index_ptrs {
                self.unchecked_zero_index_ptrs.entry(id).or_insert(info);
            }
            self.nonzero_member_paths
                .retain(|path| other.nonzero_member_paths.contains(path));
            for (id, info) in other.stale_loop_ptrs {
                self.stale_loop_ptrs.entry(id).or_insert(info);
            }
            for (id, info) in other.snprintf_unbounded_ret {
                self.snprintf_unbounded_ret.entry(id).or_insert(info);
            }
            for (id, info) in other.nullable_owned_ptrs {
                self.nullable_owned_ptrs.entry(id).or_insert(info);
            }
        }
    }

    /// A discharged `depends_on` effect, as a fact about the parameters at
    /// entry: it ends as any other range does.
    fn assume(
        &mut self,
        effect: &qcore_contract::depends_on_contract::DependsOnEffect,
        params: &[String],
    ) {
        use qcore_contract::depends_on_contract::DependsOnEffect;
        match effect {
            DependsOnEffect::NonNegative { param_index, .. } => {
                if let Some(id) = params.get(*param_index) {
                    self.refinements
                        .insert(id.clone(), IndexRefinement::non_negative());
                }
            }
            DependsOnEffect::Range {
                param_index,
                lo,
                hi,
                ..
            } => {
                if let Some(id) = params.get(*param_index) {
                    let range = IndexRefinement::range(i128::from(*lo), i128::from(*hi));
                    self.refinements.insert(id.clone(), range);
                }
            }
            DependsOnEffect::InBounds {
                ptr_index,
                base_index,
                ..
            } => {
                if let (Some(ptr), Some(base)) = (params.get(*ptr_index), params.get(*base_index)) {
                    self.in_bounds_ptrs.insert((ptr.clone(), base.clone()));
                }
            }
            DependsOnEffect::Initialized { .. }
            | DependsOnEffect::Custody { .. }
            | DependsOnEffect::Extent { .. }
            | DependsOnEffect::ReturnRange { .. }
            | DependsOnEffect::ReturnInBounds { .. } => {}
        }
    }

    /// The variables the call whose result `flag` holds wrote when the flag
    /// has this truth. Until its address is taken, only named writes change it.
    fn written_when(&self, flag: &GuardKey, truth: bool) -> BTreeSet<String> {
        if !flag.fields.is_empty() || self.address_taken_so_far.contains(&flag.base_id) {
            return BTreeSet::new();
        }
        let op = if truth {
            RelationOp::Ne
        } else {
            RelationOp::Eq
        };
        let edge = ReturnRelation::new(op, 0);
        self.statuses
            .get(&flag.base_id)
            .into_iter()
            .flat_map(|call| &call.written)
            .filter(|(_, relation)| edge.implies(*relation))
            .map(|(id, _)| id.clone())
            .collect()
    }

    fn forget_status(&mut self, id: &str) {
        self.statuses.remove(id);
        self.pending_in_bounds.retain(|k, v| k != id && v != id);
        self.in_bounds_ptrs.retain(|(p, b)| p != id && b != id);
        self.ptr_array_aliases.retain(|p, _| p != id);
        for status in self.statuses.values_mut() {
            status.outputs.retain(|(_, output)| output != id);
            status.written.retain(|(output, _)| output != id);
        }
        self.guarded_statuses.retain(|_, gmap| {
            gmap.remove(id);
            for status in gmap.values_mut() {
                status.outputs.retain(|(_, output)| output != id);
                status.written.retain(|(output, _)| output != id);
            }
            gmap.retain(|_, st| !st.outputs.is_empty() || !st.written.is_empty());
            !gmap.is_empty()
        });
    }

    fn invalidate_guard_base(&mut self, base_id: &str) {
        self.guarded_init
            .retain(|conj, _| conj.iter().all(|(key, _)| key.base_id != base_id));
        self.guarded_statuses
            .retain(|conj, _| conj.iter().all(|(key, _)| key.base_id != base_id));
        self.known_bool.retain(|key, _| key.base_id != base_id);
        self.pending_const_outs
            .retain(|key, _| key.base_id != base_id);
        for entries in self.pending_const_outs.values_mut() {
            entries.retain(|(var_id, _, _)| var_id != base_id);
        }
        self.pending_const_outs.retain(|_, v| !v.is_empty());
        self.possible_values.remove(base_id);
        self.fresh_owned_ptrs.remove(base_id);
        self.strict_lt.retain(|(a, b)| a != base_id && b != base_id);
        self.guarded_strict_lt.retain(|(k, _), pairs| {
            if k == base_id {
                return false;
            }
            pairs.retain(|(a, b)| a != base_id && b != base_id);
            !pairs.is_empty()
        });
        for esc in self.escaped_owned.values_mut() {
            esc.active_strict_lt
                .retain(|(a, b)| a != base_id && b != base_id);
        }
        let prefix = format!("{base_id}.");
        self.nonzero_member_paths
            .retain(|p| p != base_id && !p.starts_with(&prefix));
        self.slice_underflow
            .retain(|(sk, len)| sk.base_id() != base_id && !len.mentions_var(base_id));
        self.slice_len_aliases
            .retain(|k, len| k != base_id && !len.mentions_var(base_id));
        for st in self.statuses.values_mut() {
            if st
                .failure_slice_underflow
                .as_ref()
                .is_some_and(|(sk, len)| sk.base_id() == base_id || len.mentions_var(base_id))
            {
                st.failure_slice_underflow = None;
            }
        }
    }

    fn invalidate_all_pointer_guards(&mut self) {
        self.guarded_init
            .retain(|conj, _| conj.iter().all(|(key, _)| !key.through_pointer));
        self.guarded_statuses
            .retain(|conj, _| conj.iter().all(|(key, _)| !key.through_pointer));
        let taken = &self.address_taken_so_far;
        self.known_bool
            .retain(|key, _| !taken.contains(&key.base_id));
        self.pending_const_outs.clear();
        self.possible_values.retain(|id, _| !taken.contains(id));
        // The store may link an object a parameter reaches into a fresh one.
        self.fresh_owned_ptrs.clear();
        self.slice_underflow.clear();
        for st in self.statuses.values_mut() {
            st.failure_slice_underflow = None;
        }
    }

    fn invalidate_pointer_guards_except_formals(&mut self, formal_params: &BTreeSet<String>) {
        self.guarded_init.retain(|conj, _| {
            conj.iter().all(|(key, _)| {
                !key.through_pointer
                    || (key.single_arrow_struct_path && formal_params.contains(&key.base_id))
            })
        });
        self.guarded_statuses.retain(|conj, _| {
            conj.iter().all(|(key, _)| {
                !key.through_pointer
                    || (key.single_arrow_struct_path && formal_params.contains(&key.base_id))
            })
        });
        let taken = &self.address_taken_so_far;
        self.known_bool
            .retain(|key, _| !taken.contains(&key.base_id));
        self.pending_const_outs.clear();
        self.possible_values.retain(|id, _| !taken.contains(id));
        self.slice_underflow.clear();
        for st in self.statuses.values_mut() {
            st.failure_slice_underflow = None;
        }
    }
}

impl State {
    /// Drop every fact that ties a variable's value to another's, or to a
    /// small set: after assembly, or where control may enter from elsewhere.
    fn end_correlations(&mut self) {
        self.statuses.clear();
        self.guarded_init.clear();
        self.guarded_statuses.clear();
        self.known_bool.clear();
        self.pending_const_outs.clear();
        self.possible_values.clear();
        self.fresh_owned_ptrs.clear();
        self.slice_underflow.clear();
        self.slice_len_aliases.clear();
    }
}

fn is_union_type(node: &Value) -> bool {
    let ty = node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or("");
    ty.contains("union ")
}

/// True when `arg` is a C string literal format string whose every `%`
/// directive uses a read-only C11 conversion specifier (explicitly rejecting
/// `%n` and any unrecognized or unterminated specifier, fail-closed).
fn printf_format_literal_has_no_percent_n(arg: &Value) -> bool {
    let inner = operand(arg);
    if kind(inner) != "StringLiteral" {
        return false;
    }
    let Some(raw) = inner["value"].as_str() else {
        return false;
    };
    let s = raw
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(raw);
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            return false;
        }
        if bytes[i] == b'%' {
            i += 1;
            continue;
        }
        // Flags
        while i < bytes.len() && matches!(bytes[i], b'-' | b'+' | b' ' | b'#' | b'0') {
            i += 1;
        }
        // Width
        if i < bytes.len() && bytes[i] == b'*' {
            i += 1;
        } else {
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
        }
        // Precision
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            if i < bytes.len() && bytes[i] == b'*' {
                i += 1;
            } else {
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
        }
        // Length modifiers
        while i < bytes.len() && matches!(bytes[i], b'h' | b'l' | b'j' | b'z' | b't' | b'L') {
            i += 1;
        }
        if i >= bytes.len() {
            return false;
        }
        // Only C11 read-only conversion specifiers; `%n` and unknowns fail closed.
        if !matches!(
            bytes[i],
            b'd' | b'i'
                | b'o'
                | b'u'
                | b'x'
                | b'X'
                | b'f'
                | b'F'
                | b'e'
                | b'E'
                | b'g'
                | b'G'
                | b'a'
                | b'A'
                | b'c'
                | b's'
                | b'p'
        ) {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether a desugared type is spelled only with the words of C's arithmetic
/// types, or is a named enumeration.
fn is_builtin_scalar_type(ty: &str) -> bool {
    let words = || {
        ty.split_whitespace()
            .filter(|word| !matches!(*word, "const" | "volatile" | "register"))
    };
    if words().next() == Some("enum") {
        return words().count() == 2;
    }
    words().next().is_some()
        && words().all(|word| {
            matches!(
                word,
                "char"
                    | "short"
                    | "int"
                    | "long"
                    | "signed"
                    | "unsigned"
                    | "float"
                    | "double"
                    | "_Bool"
                    | "bool"
                    | "__int64"
                    | "__int128"
            )
        })
}

fn is_scalar_non_pointer_arg(node: &Value) -> bool {
    let ty = node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or("");
    let trimmed = ty.trim();
    !trimmed.is_empty()
        && !trimmed.contains('*')
        && !trimmed.contains('[')
        && !trimmed.contains('(')
        && !trimmed.contains("struct ")
        && !trimmed.contains("union ")
}

fn is_depth_one_const_pointer_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    if trimmed.contains('[') || trimmed.contains('(') {
        return false;
    }
    let Some((pointee, after_star)) = trimmed.split_once('*') else {
        return false;
    };
    if after_star.contains('*') {
        return false;
    }
    pointee
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .any(|tok| tok == "const")
}

/// What a guard reads of its object, and so which conversions between the
/// object and the test still read it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GuardRead {
    /// Whether it is zero.
    Truth,
    /// Some of its bits.
    Bits,
    /// Its value.
    Value,
}

/// The object a guard reads, unless a conversion changes what `read` reads.
fn guard_operand(node: &Value, read: GuardRead) -> Option<&Value> {
    let mut node = strip(node);
    while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        let inner = strip(kids(node).next()?);
        let kept = match node["castKind"].as_str()? {
            "LValueToRValue" | "NoOp" | "BitCast" => true,
            "IntegralToBoolean" | "PointerToBoolean" => read == GuardRead::Truth,
            "IntegralCast" => {
                let to = IntType::of_spelling(&qual(node))?;
                match IntType::of_spelling(&qual(inner)) {
                    Some(from) => {
                        from.embeds(to) || read != GuardRead::Value && from.bits_embed(to)
                    }
                    // `_Bool` and an enumeration are no wider than `int`.
                    None => to.min_bits >= 32,
                }
            }
            _ => false,
        };
        if !kept {
            return None;
        }
        node = inner;
    }
    Some(node)
}

fn guard_path(node: &Value, read: GuardRead) -> Option<GuardKey> {
    let node = guard_operand(node, read)?;
    if let Some((id, _, _)) = decl_ref(node) {
        return Some(GuardKey {
            base_id: id.to_owned(),
            fields: Vec::new(),
            through_pointer: false,
            single_arrow_struct_path: false,
        });
    }
    if kind(node) == "MemberExpr"
        && !qual(node).contains("volatile")
        && let Some(field) = node["name"].as_str()
        && let Some(base) = kids(node).next()
        && let Some(mut key) = guard_path(base, GuardRead::Value)
    {
        let is_arrow = node["isArrow"].as_bool().unwrap_or(true);
        let union_base = is_union_type(base);
        if key.fields.is_empty() {
            key.single_arrow_struct_path = is_arrow && !union_base;
        } else {
            key.single_arrow_struct_path = key.single_arrow_struct_path && !is_arrow && !union_base;
        }
        key.fields.push(field.to_owned());
        key.through_pointer |= is_arrow;
        return Some(key);
    }
    None
}

/// A constant whose value every type it passes through holds.
fn eval_const_int_expr(node: &Value) -> Option<i128> {
    let node = strip(node);
    if kind(node) == "GenericSelectionExpr" {
        return eval_const_int_expr(crate::generic_association::selected(node)?);
    }
    if matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        let value = eval_const_int_expr(kids(node).next()?)?;
        return match node["castKind"].as_str()? {
            "NoOp" | "LValueToRValue" | "NullToPointer" => Some(value),
            "IntegralToBoolean" => Some(i128::from(value != 0)),
            "IntegralCast" => in_own_type(node, value),
            _ => None,
        };
    }
    if kind(node) == "IntegerLiteral" {
        return node["value"].as_str()?.parse::<i128>().ok();
    }
    if kind(node) == "CXXBoolLiteralExpr" {
        return node["value"].as_bool().map(i128::from);
    }
    if kind(node) == "UnaryOperator"
        && let [inner] = crate::typed_c_ast::children(node)
    {
        let v = eval_const_int_expr(inner)?;
        let value = match node["opcode"].as_str() {
            Some("-") => v.checked_neg(),
            Some("+") => Some(v),
            Some("~") => Some(!v),
            Some("!") => Some(i128::from(v == 0)),
            _ => None,
        }?;
        return in_own_type(node, value);
    }
    if kind(node) == "BinaryOperator"
        && let [left, right] = crate::typed_c_ast::children(node)
    {
        let l = eval_const_int_expr(left)?;
        let r = eval_const_int_expr(right)?;
        let value = match node["opcode"].as_str() {
            Some("+") => l.checked_add(r),
            Some("-") => l.checked_sub(r),
            Some("*") => l.checked_mul(r),
            Some("/") if r != 0 => l.checked_div(r),
            Some("<<") if (0..32).contains(&r) => l.checked_mul(1_i128 << r),
            Some(">>") if (0..32).contains(&r) => Some(l >> r),
            Some("|") => Some(l | r),
            Some("&") => Some(l & r),
            Some("^") => Some(l ^ r),
            _ => None,
        }?;
        return in_own_type(node, value);
    }
    None
}

fn const_mask_tag(node: &Value) -> Option<String> {
    if let Some(mask) = eval_const_int_expr(node) {
        return Some(format!("&{mask}"));
    }
    if let Some((id, decl_kind, _)) = decl_ref(operand(node))
        && decl_kind == "EnumConstantDecl"
    {
        return Some(format!("&enum:{id}"));
    }
    None
}

fn const_eq_tag(node: &Value) -> Option<String> {
    if let Some(val) = eval_const_int_expr(node) {
        return Some(format!("=={val}"));
    }
    if let Some((id, decl_kind, _)) = decl_ref(operand(node))
        && decl_kind == "EnumConstantDecl"
    {
        return Some(format!("==enum:{id}"));
    }
    None
}

fn is_const_nonzero_condition(node: &Value) -> bool {
    eval_const_int_expr(node).is_some_and(|v| v != 0)
}

fn extract_guard(node: &Value) -> Option<(GuardKey, bool)> {
    let value = status_operand(node);
    if kind(value) == "UnaryOperator"
        && value["opcode"] == "!"
        && let Some(inner) = kids(value).next()
    {
        let (key, truth) = extract_guard(inner)?;
        return Some((key, !truth));
    }
    if kind(value) == "BinaryOperator"
        && let [left, right] = crate::typed_c_ast::children(value)
    {
        match value["opcode"].as_str() {
            Some("==") => {
                if signed_int_literal(right) == Some(0) || is_null_expr(right) {
                    return guard_path(left, GuardRead::Truth).map(|key| (key, false));
                }
                if signed_int_literal(left) == Some(0) || is_null_expr(left) {
                    return guard_path(right, GuardRead::Truth).map(|key| (key, false));
                }
                if let Some(tag) = const_eq_tag(right) {
                    return guard_path(left, GuardRead::Value).map(|mut key| {
                        key.fields.push(tag);
                        (key, true)
                    });
                }
                if let Some(tag) = const_eq_tag(left) {
                    return guard_path(right, GuardRead::Value).map(|mut key| {
                        key.fields.push(tag);
                        (key, true)
                    });
                }
                return None;
            }
            Some("!=") => {
                if signed_int_literal(right) == Some(0) || is_null_expr(right) {
                    return guard_path(left, GuardRead::Truth).map(|key| (key, true));
                }
                if signed_int_literal(left) == Some(0) || is_null_expr(left) {
                    return guard_path(right, GuardRead::Truth).map(|key| (key, true));
                }
                if let Some(tag) = const_eq_tag(right) {
                    return guard_path(left, GuardRead::Value).map(|mut key| {
                        key.fields.push(tag);
                        (key, false)
                    });
                }
                if let Some(tag) = const_eq_tag(left) {
                    return guard_path(right, GuardRead::Value).map(|mut key| {
                        key.fields.push(tag);
                        (key, false)
                    });
                }
                return None;
            }
            Some(">") if signed_int_literal(right) == Some(0) || is_null_expr(right) => {
                return guard_path(left, GuardRead::Value).map(|mut key| {
                    key.fields.push(">0".to_owned());
                    (key, true)
                });
            }
            Some("<") if signed_int_literal(left) == Some(0) || is_null_expr(left) => {
                return guard_path(right, GuardRead::Value).map(|mut key| {
                    key.fields.push(">0".to_owned());
                    (key, true)
                });
            }
            Some("&") => {
                if let Some(tag) = const_mask_tag(right) {
                    return guard_path(left, GuardRead::Bits).map(|mut key| {
                        key.fields.push(tag);
                        (key, true)
                    });
                }
                if let Some(tag) = const_mask_tag(left) {
                    return guard_path(right, GuardRead::Bits).map(|mut key| {
                        key.fields.push(tag);
                        (key, true)
                    });
                }
                return None;
            }
            _ => return None,
        }
    }
    guard_path(value, GuardRead::Truth).map(|key| (key, true))
}

fn extract_guard_conj(node: &Value) -> Option<GuardConj> {
    fn collect_atoms(node: &Value, out: &mut Vec<(GuardKey, bool)>) -> bool {
        let value = status_operand(node);
        if kind(value) == "BinaryOperator"
            && value["opcode"] == "&&"
            && let [left, right] = crate::typed_c_ast::children(value)
        {
            return collect_atoms(left, out) && collect_atoms(right, out);
        }
        let Some(atom) = extract_guard(value) else {
            return false;
        };
        out.push(atom);
        true
    }
    let mut atoms = Vec::new();
    if !collect_atoms(node, &mut atoms) {
        return None;
    }
    canonical_conj(atoms)
}

fn is_null_expr(node: &Value) -> bool {
    let node = operand(node);
    matches!(kind(node), "GNUNullExpr") || signed_int_literal(node) == Some(0)
}

fn lvalue_base_id(node: &Value) -> Option<&str> {
    let node = operand(node);
    if let Some((id, _, _)) = decl_ref(node) {
        return Some(id);
    }
    if matches!(
        kind(node),
        "MemberExpr" | "ArraySubscriptExpr" | "UnaryOperator"
    ) {
        return kids(node).next().and_then(lvalue_base_id);
    }
    None
}

/// Base local/parameter whose own storage is addressed by `&expr`.
/// Unlike `lvalue_base_id`, stops at pointer dereference (`p->f` / `*p`)
/// because `&p->f` takes the address of `(*p).f` (pointee memory), NOT the
/// address of the local pointer variable `p` itself.
fn direct_object_base_id(node: &Value) -> Option<&str> {
    let node = operand(node);
    if let Some((id, _, _)) = decl_ref(node) {
        return Some(id);
    }
    match kind(node) {
        "MemberExpr" if node["isArrow"].as_bool() == Some(false) => {
            kids(node).next().and_then(direct_object_base_id)
        }
        "ArraySubscriptExpr" => kids(node).next().and_then(direct_object_base_id),
        _ => None,
    }
}

struct Review<'a> {
    contracts: &'a ResourceContracts,
    /// Sound intra-TU out-parameter write summaries inferred from static/local
    /// definitions in the same translation unit that carry no declared contract.
    intra_tu_writes: &'a BTreeMap<String, IntraTuWriteSummary>,
    /// Card OUT-PARAM-WRITTEN-BODY-CHECK: for every function defined in this
    /// translation unit, the subset of its declared `resource_written(p)`
    /// parameter indices confirmed to write through `p` on every normal return
    /// path. Presence as a key marks the unit as a defining unit for that
    /// function; any declared written index absent from the set is withdrawn.
    written_body_confirmed: &'a BTreeMap<String, BTreeSet<usize>>,
    /// Card RETURN-CORRELATED-WRITE-BODY-CHECK: declared `written_on_return`
    /// facts confirmed against each defining function's body in this unit.
    confirmed_written_on_return:
        &'a BTreeMap<String, Vec<qcore_schemas::relational_post::WrittenOnReturn>>,
    /// Declared variadic data-tail callees (`resource_variadic_data_tail` /
    /// `resource_variadic_borrowed_tail`) for arity checks in Rule 11rb
    /// field-invariance preservation.
    variadic_tails: &'a BTreeSet<String>,
    /// Loaded cross-function `quant #depends_on` contracts.
    depends_on: &'a qcore_contract::depends_on_contract::DependsOnContractTable,
    /// Loaded `quant #bounds` contracts (`out_range`, `ret_range`).
    array_bounds: &'a qcore_contract::array_bounds_contract::ArrayBoundsContractTable,
    /// Card X1 (U17, Rule 11rb): closed TU registry of complete named `struct`
    /// definitions and their direct by-value embedded `struct` member tags.
    struct_embeddings: &'a qcore_contract::distinct_type_disjointness::StructEmbeddingRegistry,
    /// File-scope `TypedefDecl` map (`name -> desugared type`) for resolving
    /// pointer-to-typedef spellings (e.g. `flb_a_t *` -> `struct flb_a *`).
    typedefs: &'a BTreeMap<String, String>,
    /// Formal parameter declaration IDs of the current function
    /// (`ParmVarDecl`) that its body never reassigns: they hold what the
    /// caller passed, which no local's address can be.
    formal_params: BTreeSet<String>,
    /// Desugared C types (`qual(decl)`) for formal parameters and automatic
    /// locals, used for C11 §6.5(7) distinct-struct-type disjointness (Card X1).
    decl_desugared_types: BTreeMap<String, String>,
    /// Declared `qualType` for automatic locals, used to prove exact-size
    /// `memcpy`/`memset` full-object initialization.
    local_types: BTreeMap<String, String>,
    /// Automatic locals whose C type is an unsigned integer (always `>= 0`).
    unsigned_locals: BTreeSet<String>,
    /// Integer types of the parameters and automatic locals.
    int_types: BTreeMap<String, IntType>,
    /// Upper-bound bit width for automatic unsigned integer locals/params (e.g. 64 for `uint64_t`).
    unsigned_bit_widths: BTreeMap<String, u32>,
    /// Upper-bound bit width for automatic signed integer locals/params (e.g. 32 for `int`).
    signed_bit_widths: BTreeMap<String, u32>,
    /// Exact constant values for non-address-taken `const`-qualified automatic integer locals.
    const_locals: BTreeMap<String, i128>,
    /// Constant element counts for automatic fixed-size arrays (`T a[N]`).
    array_extents: BTreeMap<String, u64>,
    /// All constant dimensions for automatic fixed-size arrays (`T a[M][N]` -> `[M, N]`).
    array_dims: BTreeMap<String, Vec<u64>>,
    /// Source names of automatic fixed-size arrays (`var_id -> name`).
    array_names: BTreeMap<String, String>,
    /// Pointer locals assigned from a fixed-size local array anywhere in the
    /// function (`ptr_id -> (arr_id, arr_name)`), kept monotonically so
    /// `p[i] = 1` / `*(p + i) = 1` stays inventoried fail-closed even when
    /// exact `State::ptr_array_aliases` is lost.
    array_alias_ptrs: BTreeMap<String, (String, String)>,
    /// Known byte sizes for byte-element fixed-size arrays (`char a[N]`).
    array_byte_sizes: BTreeMap<String, u64>,
    /// What every walked state says of each fixed-array write: `Safe` or
    /// `Unsafe` only when all of them say so ([`Review::record_write`]).
    write_verdicts: BTreeMap<usize, (RefinementVerdict, String)>,
    /// Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS: [`protected_witnesses`]
    /// of the body.
    witnesses: BTreeSet<String>,
    /// Card UNINIT-ARG-LOCAL-POINTER-ALIAS: [`reassigned_local_ids`] of the
    /// body.
    reassigned_locals: BTreeSet<String>,
    /// Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS: [`guard_decls`] of the
    /// function.
    guard_decls: BTreeMap<String, crate::status_witness::WitnessDecl>,
    /// [`decayed_members`] of the body.
    decayed: BTreeSet<String>,
    /// [`Review::handed_out_arrays`] of the body.
    handed_out: BTreeSet<String>,
    /// [`defined_names`] of the unit.
    defined: &'a BTreeSet<String>,
    arrays: BTreeSet<String>,
    writes: BTreeMap<usize, String>,
    observations: BTreeSet<(usize, ObservationKind, String)>,
    unsafe_observations: BTreeSet<(usize, ObservationKind, String)>,
    goto_targets: BTreeMap<String, State>,
    /// Card ARRAY-INDEX-RANGE-PRECISION: top-level labels in `body` reached
    /// only by `GotoStmt`s written strictly before them, with no backward
    /// `goto`, indirect `goto`, `&&label`, or `asm` anywhere in `body`.
    forward_only_labels: BTreeSet<String>,
    break_exit: Option<State>,
    /// Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): the joined states
    /// of the `continue` statements of the innermost enclosing loop; they
    /// reach a `for`'s increment and a `while`'s or `do`'s condition.
    continue_exit: Option<State>,
    /// Card SOURCE-REVIEW-NESTED-CASE-INITIALIZATION: entry state of the
    /// innermost enclosing `SwitchStmt`, joined at any `case` or `default`
    /// label belonging to that `switch` (at any nesting depth, without
    /// crossing into an inner `SwitchStmt`).
    switch_context: Option<SwitchContext>,
}

/// Entry state of the innermost enclosing `SwitchStmt`.
struct SwitchContext {
    incoming: State,
    const_locals: BTreeMap<String, i128>,
    has_default: bool,
}

/// The `break` and `continue` states of the enclosing loop, saved while an
/// inner loop collects its own.
struct SavedExits {
    break_exit: Option<State>,
    continue_exit: Option<State>,
}

fn is_sizeof_expr(node: &Value) -> bool {
    let mut node = strip(node);
    while kind(node) == "ImplicitCastExpr" {
        let Some(inner) = kids(node).next() else {
            return false;
        };
        node = strip(inner);
    }
    kind(node) == "UnaryExprOrTypeTraitExpr" && node["name"] == "sizeof"
}

/// Whether `operand OP constant`, as C compares them, says the same as the
/// relation on the operand's integer value. `operand` is the comparison's own
/// child, conversions included. A signed comparison does. An unsigned one
/// reads a negative constant as a large value, and a negative operand too: it
/// is exact for an unsigned operand against a non-negative constant, and for
/// `==` and `!=` over a signed one.
fn comparison_is_exact(operand: &Value, op: RelationOp, constant: i64) -> bool {
    let unsigned = |node: &Value| {
        is_unsigned_int_type(&qual(node))
            || node["type"]["desugaredQualType"]
                .as_str()
                .is_some_and(is_unsigned_int_type)
    };
    if !unsigned(operand) {
        return true;
    }
    let mut own = strip(operand);
    while kind(own) == "ImplicitCastExpr"
        && let Some(inner) = kids(own).next()
    {
        own = strip(inner);
    }
    if unsigned(own) {
        constant >= 0
    } else {
        matches!(op, RelationOp::Eq | RelationOp::Ne)
    }
}

/// Card ARRAY-BOUNDS-INDEX-INVALIDATION: the event a call is.
fn call_event(callee: Option<&str>) -> Event {
    if callee.is_some_and(index_invalidation::returns_again) {
        Event::Entry
    } else {
        Event::Call
    }
}

/// Whether a declaration states, beside its custody, only that the call runs
/// a callback: nothing it is given is kept.
fn only_calls_back(declared: &qcore_schemas::retained_by::RetainingContract) -> bool {
    use qcore_schemas::callback::CallbackClause;
    use qcore_schemas::retained_by::RetainingContract;
    let mut rest = declared.clone();
    rest.callbacks.retain(|clause| {
        !matches!(
            clause,
            CallbackClause::Invoked { .. }
                | CallbackClause::Table { .. }
                | CallbackClause::RegistryInvoked { .. }
        )
    });
    rest == RetainingContract::custody_only(declared.contract.clone())
}

/// The event of a node that is neither a call nor a named write. Clang gives
/// the `__atomic_*` builtins a node of their own.
fn node_event(node: &Value) -> Option<Event> {
    match kind(node) {
        "GCCAsmStmt" | "MSAsmStmt" | "AsmStmt" => Some(Event::Asm),
        "LabelStmt" | "CaseStmt" | "DefaultStmt" => Some(Event::Entry),
        "AtomicExpr" => Some(Event::Call),
        _ => None,
    }
}

/// An assignment, compound assignment, increment or decrement.
fn writes_operand(node: &Value) -> bool {
    match kind(node) {
        "BinaryOperator" => node["opcode"] == "=",
        "CompoundAssignOperator" => true,
        "UnaryOperator" => matches!(node["opcode"].as_str(), Some("++" | "--")),
        _ => false,
    }
}

fn has_effect(node: &Value) -> bool {
    kind(node) == "CallExpr"
        || writes_operand(node)
        || node_event(node).is_some()
        || kids(node).any(has_effect)
}

/// The variable whose own storage an lvalue names: the variable, or a member
/// or array element of it, reached through no pointer.
fn owned_object(node: &Value) -> Option<&str> {
    let mut node = strip(node);
    loop {
        match kind(node) {
            "MemberExpr" if node["isArrow"] == false => node = strip(kids(node).next()?),
            "ArraySubscriptExpr" => {
                node = strip(kids(node).next()?);
                if kind(node) != "ImplicitCastExpr" || node["castKind"] != "ArrayToPointerDecay" {
                    return None;
                }
                node = strip(kids(node).next()?);
            }
            _ => return decl_ref(node).map(|(id, _, _)| id),
        }
    }
}

/// A pointer value through conversions that keep the address it holds.
fn pointer_value(node: &Value) -> &Value {
    let mut node = strip(node);
    loop {
        let inner = if kind(node) == "GenericSelectionExpr" {
            crate::generic_association::selected(node)
        } else if matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr")
            && matches!(
                node["castKind"].as_str(),
                Some("LValueToRValue" | "NoOp" | "BitCast" | "ArrayToPointerDecay")
            )
        {
            kids(node).next()
        } else {
            None
        };
        let Some(inner) = inner else {
            return node;
        };
        node = strip(inner);
    }
}

/// The variable whose pointer value (or decayed array) an operand reads. A
/// `volatile` one may hold another value at the next read.
fn pointer_object(node: &Value) -> Option<&str> {
    let object = pointer_value(node);
    let ty = qual(object);
    let reads_pointer = ty.ends_with(']') || ty.contains('*');
    let (id, _, _) = decl_ref(object)?;
    (reads_pointer && !ty.ends_with("volatile") && !ty.contains("_Atomic")).then_some(id)
}

/// The array variable an operand passes a pointer to.
fn decayed_array(node: &Value) -> Option<&str> {
    let mut node = strip(node);
    while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        let inner = strip(kids(node).next()?);
        if node["castKind"] == "ArrayToPointerDecay" {
            return decl_ref(inner).map(|(id, _, _)| id);
        }
        node = inner;
    }
    None
}

/// Whether a format is a literal without an `n` conversion, which would store
/// through its argument (C11 §7.21.6.1p8).
fn stores_nothing(format: &Value) -> bool {
    let format = operand(format);
    let Some(text) = format["value"].as_str() else {
        return false;
    };
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        rest = rest[at + 1..]
            .trim_start_matches(|c: char| c.is_ascii_digit() || "-+ #'.*$hlLqjztwI".contains(c));
        if rest.starts_with('n') {
            return false;
        }
        rest = rest.get(1..).unwrap_or("");
    }
    kind(format) == "StringLiteral"
}

/// `value` when the node's type holds it on every target.
fn in_own_type(node: &Value, value: i128) -> Option<i128> {
    let exact = IndexRefinement::exact(value);
    let ty = IntType::of_spelling(&qual(node))?;
    (index_invalidation::converted(&exact, None, ty) == exact).then_some(value)
}

fn signed_int_literal(node: &Value) -> Option<i64> {
    let mut node = strip(node);
    while kind(node) == "ImplicitCastExpr"
        && node["castKind"] == "IntegralCast"
        && !qual(node).starts_with("unsigned")
    {
        node = strip(kids(node).next()?);
    }
    if kind(node) == "IntegerLiteral" {
        return node["value"].as_str()?.parse::<i64>().ok();
    }
    if kind(node) == "UnaryOperator"
        && let [inner] = crate::typed_c_ast::children(node)
    {
        let inner = strip(inner);
        if kind(inner) == "IntegerLiteral" {
            let value = inner["value"].as_str()?.parse::<i128>().ok()?;
            return match node["opcode"].as_str() {
                Some("-") => i64::try_from(-value).ok(),
                Some("+") => i64::try_from(value).ok(),
                _ => None,
            };
        }
    }
    None
}

/// The literal an initializer or assignment stores, unless the conversion to
/// the object's type changes it.
fn stored_literal(node: &Value) -> Option<i64> {
    let value = signed_int_literal(node)?;
    let kept = IntType::of_spelling(&qual(node)).is_none()
        || in_own_type(node, i128::from(value)).is_some();
    kept.then_some(value)
}

fn spelled(ty: &Value) -> String {
    ty["desugaredQualType"]
        .as_str()
        .or_else(|| ty["qualType"].as_str())
        .unwrap_or("")
        .to_owned()
}

fn flip_relation(op: RelationOp) -> RelationOp {
    match op {
        RelationOp::Eq => RelationOp::Eq,
        RelationOp::Ne => RelationOp::Ne,
        RelationOp::Lt => RelationOp::Gt,
        RelationOp::Le => RelationOp::Ge,
        RelationOp::Gt => RelationOp::Lt,
        RelationOp::Ge => RelationOp::Le,
    }
}

fn operand(node: &Value) -> &Value {
    let mut value = strip(node);
    loop {
        if matches!(kind(value), "ImplicitCastExpr" | "CStyleCastExpr") {
            let Some(inner) = kids(value).next() else {
                break;
            };
            value = strip(inner);
        } else if kind(value) == "GenericSelectionExpr" {
            let Some(selected) = crate::generic_association::selected(value) else {
                break;
            };
            value = strip(selected);
        } else {
            break;
        }
    }
    value
}

fn out_mode(mode: Option<&ResourceParameterMode>) -> bool {
    matches!(mode, Some(ResourceParameterMode::Out { .. }))
}

/// Card OUT-PARAM-UNCONDITIONAL-WRITERS (`resource_written(p)`, contract
/// specification §C04.2): whether a declared unconditional plain write
/// initializes the local `&NAME` designates. Every fact is needed: the callee
/// is named directly (a cast or indirect callee has no declaration to read),
/// the declaration has no return-code classes, its arity matches the call,
/// the position is declared written, and the actual is the uncast address.
/// The Lean model is `QCore.SourceReviewObservations.writtenDischarges`, bound
/// by the `decision-vectors/1` rows of
/// `tests/vectors/source_review_written.vectors.json`.
const fn written_discharges(
    direct_callee: bool,
    plain_declaration: bool,
    arity_matches: bool,
    declared_written: bool,
    uncast_address: bool,
) -> bool {
    direct_callee && plain_declaration && arity_matches && declared_written && uncast_address
}

/// Card OUT-PARAM-WRITTEN-BODY-CHECK: whether a declared `resource_written(p)`
/// clause stands in the current translation unit.
///
/// - In a non-defining unit (`!defined_in_tu`), the declared clause is a
///   reviewed, externally pinned assumption and stands.
/// - In a defining unit (`defined_in_tu`), the clause stands only when the
///   function's own body is confirmed to store through `p` on every normal
///   return path (`body_writes_all_paths`); otherwise it is withdrawn
///   fail-closed.
///
/// The Lean model is `QCore.OutParamWrittenBodyCheck.writtenClauseStands`,
/// bound by `tests/vectors/out_param_written_body_check.vectors.json`.
pub const fn written_clause_stands(defined_in_tu: bool, body_writes_all_paths: bool) -> bool {
    !defined_in_tu || body_writes_all_paths
}

/// Card OUT-PARAM-WRITTEN-BODY-CHECK: combined discharge decision for a
/// declared `resource_written(p)` clause, joining [`written_clause_stands`]
/// with [`written_discharges`].
///
/// The Lean model is
/// `QCore.OutParamWrittenBodyCheck.writtenWithBodyCheckDischarges`, bound by
/// `tests/vectors/out_param_written_body_check.vectors.json`.
pub const fn written_with_body_check_discharges(
    direct_callee: bool,
    plain_declaration: bool,
    arity_matches: bool,
    declared_written: bool,
    uncast_address: bool,
    defined_in_tu: bool,
    body_writes_all_paths: bool,
) -> bool {
    written_clause_stands(defined_in_tu, body_writes_all_paths)
        && written_discharges(
            direct_callee,
            plain_declaration,
            arity_matches,
            declared_written,
            uncast_address,
        )
}

/// Card OUT-PARAM-UNCONDITIONAL-WRITERS: a `resource_written` position
/// initializes `NAME` only when the actual is `&NAME` itself (through
/// parentheses), with no conversion: the stored value then has `NAME`'s own
/// type and covers the whole object. A cast address may cover less.
fn uncast_address(node: &Value) -> bool {
    let node = strip(node);
    kind(node) == "UnaryOperator" && node["opcode"] == "&"
}

/// Card UNINIT-ARG-STORE-THROUGH-ADDRESS: whether an assignment `lhs = rhs`
/// whose left-hand side is `*(&x)` initializes the addressed automatic local
/// variable `x`. Every fact is required (fail-closed):
/// - `plain_assignment`: plain `=` (not `+=` or other compound assignment);
/// - `deref_of_address`: stripping only parentheses, `lhs` is `*(&target)`
///   with no intervening cast or pointer arithmetic;
/// - `direct_var_ref`: `target` (through parentheses only) is a direct
///   `DeclRefExpr` to a `VarDecl` (not a member, subscript, or parameter);
/// - `automatic_local`: the `VarDecl` is a tracked automatic local of the
///   current function (not `static`/`extern`).
///
/// The Lean model is `QCore.UninitStoreThroughAddress.storeThroughAddressDischarges`.
const fn store_through_address_discharges(
    plain_assignment: bool,
    deref_of_address: bool,
    direct_var_ref: bool,
    automatic_local: bool,
) -> bool {
    plain_assignment && deref_of_address && direct_var_ref && automatic_local
}

/// Card UNINIT-ARG-STORE-THROUGH-ADDRESS: when `lhs` is `*(&x)` through
/// parentheses only (with no cast, pointer arithmetic, double dereference,
/// member access, or subscript), returns the `VarDecl` id of `x`.
fn store_through_exact_address(lhs: &Value) -> Option<&str> {
    let deref = strip(lhs);
    if kind(deref) != "UnaryOperator" || deref["opcode"] != "*" {
        return None;
    }
    let addr = strip(kids(deref).next()?);
    if kind(addr) != "UnaryOperator" || addr["opcode"] != "&" {
        return None;
    }
    let (id, decl_kind, _) = decl_ref(kids(addr).next()?)?;
    (decl_kind == "VarDecl").then_some(id)
}

/// Card UNINIT-ARG-LOCAL-POINTER-ALIAS: whether a `VarDecl` `T *p = init;`
/// establishes a sound must-alias binding `p -> x` for an automatic local `x`.
/// Every fact is required (fail-closed):
/// - `automatic_non_volatile_unaddressed`: `p` is an automatic local `VarDecl`
///   with no storage class, not `volatile`, and never address-taken (`&p`)
///   anywhere in the body (`self.witnesses.contains(ptr_id)`);
/// - `never_reassigned`: `p` is never directly assigned, compound-assigned,
///   incremented, decremented, or address-taken anywhere in the body;
/// - `init_is_exact_addr_of_local`: `init`, through parentheses only (no cast
///   or pointer arithmetic), is `&x` for a tracked automatic local `VarDecl`;
/// - `pointee_matches_target`: `p`'s pointee type (with at most `const`/
///   `restrict` qualifiers on the pointer itself) equals `x`'s desugared type.
///
/// The Lean model is `QCore.UninitLocalPointerAlias.localPointerAliasAdmitted`.
const fn local_pointer_alias_admitted(
    automatic_non_volatile_unaddressed: bool,
    never_reassigned: bool,
    init_is_exact_addr_of_local: bool,
    pointee_matches_target: bool,
) -> bool {
    automatic_non_volatile_unaddressed
        && never_reassigned
        && init_is_exact_addr_of_local
        && pointee_matches_target
}

/// Card UNINIT-ARG-LOCAL-POINTER-ALIAS: whether a store `lhs = rhs` through a
/// tracked local pointer alias `p` discharges the aliased local `x`'s missing
/// initialization. Every fact is required (fail-closed):
/// - `plain_assignment`: plain `=` (not `+=` or other compound assignment);
/// - `deref_of_local_ptr`: `lhs`, through parentheses only, is `*p` where `p`
///   is an lvalue-to-rvalue read of a `VarDecl` (no cast, pointer arithmetic,
///   double dereference, subscript, or increment);
/// - `alias_binding_present`: `p -> x` holds in the current path state;
/// - `target_is_automatic_local`: `x` is a tracked automatic local `VarDecl`;
/// - `deref_type_matches_target`: the dereference expression's desugared type
///   equals `x`'s desugared type.
///
/// The Lean model is `QCore.UninitLocalPointerAlias.localPointerAliasStoreDischarges`.
const fn local_pointer_alias_store_discharges(
    plain_assignment: bool,
    deref_of_local_ptr: bool,
    alias_binding_present: bool,
    target_is_automatic_local: bool,
    deref_type_matches_target: bool,
) -> bool {
    plain_assignment
        && deref_of_local_ptr
        && alias_binding_present
        && target_is_automatic_local
        && deref_type_matches_target
}

fn normalize_pointee_type(ty: &str, typedefs: &BTreeMap<String, String>) -> String {
    let resolved = resolve_pointer_type_with_typedefs(ty, typedefs);
    resolved.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Extract the pointee type of a single-level pointer spelling `T * [const|restrict]`,
/// refusing `volatile` / `_Atomic` pointer qualifiers and non-pointer types.
fn pointer_pointee_type(ptr_ty: &str, typedefs: &BTreeMap<String, String>) -> Option<String> {
    let (lhs, rhs) = ptr_ty.trim().rsplit_once('*')?;
    if !rhs
        .split_whitespace()
        .all(|tok| matches!(tok, "const" | "restrict" | "__restrict" | "__restrict__"))
    {
        return None;
    }
    Some(normalize_pointee_type(lhs, typedefs))
}

/// Card UNINIT-ARG-LOCAL-POINTER-ALIAS: when `init` is `&x` through
/// parentheses only (with no cast, pointer arithmetic, member access, or
/// subscript), returns the `VarDecl` id of `x`.
fn exact_address_of_local_var(init: &Value) -> Option<&str> {
    let addr = strip(init);
    if kind(addr) != "UnaryOperator" || addr["opcode"] != "&" {
        return None;
    }
    let (id, decl_kind, _) = decl_ref(kids(addr).next()?)?;
    (decl_kind == "VarDecl").then_some(id)
}

/// Card UNINIT-ARG-LOCAL-POINTER-ALIAS: when `lhs` is `*p` through parentheses
/// only (with no cast, pointer arithmetic, double dereference, subscript, or
/// increment/decrement), returns `(ptr_var_id, deref_desugared_type)`.
fn deref_of_local_pointer(lhs: &Value) -> Option<(&str, String)> {
    let deref = strip(lhs);
    if kind(deref) != "UnaryOperator" || deref["opcode"] != "*" {
        return None;
    }
    let ptr_val = strip(kids(deref).next()?);
    if kind(ptr_val) != "ImplicitCastExpr" || ptr_val["castKind"] != "LValueToRValue" {
        return None;
    }
    let (id, decl_kind, _) = decl_ref(kids(ptr_val).next()?)?;
    (decl_kind == "VarDecl").then(|| (id, qual(deref)))
}

// Result classes compare the actual returned integer. A narrowing or sign-changing
// cast does not identify the same set of values.
fn status_operand(node: &Value) -> &Value {
    let mut node = strip(node);
    loop {
        if kind(node) == "ImplicitCastExpr"
            && node["castKind"] == "LValueToRValue"
            && let Some(inner) = kids(node).next()
        {
            node = strip(inner);
        } else if kind(node) == "GenericSelectionExpr"
            && let Some(selected) = crate::generic_association::selected(node)
        {
            node = strip(selected);
        } else {
            break;
        }
    }
    node
}

impl Review<'_> {
    fn walk(&mut self, node: &Value, state: &mut State) {
        let node_kind = kind(node);
        let children = crate::typed_c_ast::children(node);
        if node_kind == "LabelStmt" {
            let label_id = node["declId"].as_str();
            let is_forward_only = label_id.is_some_and(|id| self.forward_only_labels.contains(id));
            if let Some(id) = label_id
                && let Some(incoming) = self.goto_targets.remove(id)
            {
                state.join(incoming);
            }
            if state.returned {
                if self.switch_context.is_some() && contains_switch_label(node) {
                    for child in children {
                        self.walk(child, state);
                    }
                }
                return;
            }
            // A label may be reached past the initializer of a `const` local.
            self.const_locals.clear();
            if !is_forward_only {
                // A label may be reached from another path or backward jump.
                self.range_event(Event::Entry, state);
                self.buffer_event(Event::Entry, state);
                for id in &self.unsigned_locals {
                    state
                        .refinements
                        .insert(id.clone(), IndexRefinement::non_negative());
                }
            }
            for child in children {
                self.walk(child, state);
            }
            return;
        }
        if matches!(node_kind, "CaseStmt" | "DefaultStmt") {
            // Card SOURCE-REVIEW-NESTED-CASE-INITIALIZATION: a label nested
            // below the switch body's own statements is entered from the
            // innermost enclosing switch, not only from the statement before.
            if let Some(ctx) = self.switch_context.as_mut() {
                if node_kind == "DefaultStmt" {
                    ctx.has_default = true;
                }
                state.join(ctx.incoming.clone());
            }
            if state.returned {
                return;
            }
            self.const_locals.clear();
            self.range_event(Event::Entry, state);
            self.buffer_event(Event::Entry, state);
            if let Some(sub) = children.last() {
                self.walk(sub, state);
            }
            return;
        }
        if state.returned {
            if self.switch_context.is_some() && contains_switch_label(node) {
                self.walk_returned_for_switch_labels(node, state);
            }
            return;
        }
        match (node_kind, children) {
            ("UnaryExprOrTypeTraitExpr" | "OffsetOfExpr", _) => {}
            ("GenericSelectionExpr", _) => {
                if let Some(selected) = crate::generic_association::selected(node) {
                    self.walk(selected, state);
                }
            }
            ("VarDecl", _) => {
                let Some(id) = node["id"].as_str() else {
                    return;
                };
                if matches!(node["storageClass"].as_str(), Some("static" | "extern")) {
                    return;
                }
                let ty = qual(node);
                let written_ty = node["type"]["qualType"].as_str().unwrap_or(&ty).to_owned();
                self.decl_desugared_types.insert(id.to_owned(), ty.clone());
                self.local_types.insert(id.to_owned(), written_ty.clone());
                let is_unsigned = is_unsigned_int_type(&ty) || is_unsigned_int_type(&written_ty);
                if let Some(ty) = IntType::of_spelling(&ty) {
                    self.int_types.insert(id.to_owned(), ty);
                }
                if is_unsigned {
                    self.unsigned_locals.insert(id.to_owned());
                    state
                        .refinements
                        .insert(id.to_owned(), IndexRefinement::non_negative());
                }
                if let Some(bits) = unsigned_int_bit_width(&ty, &written_ty) {
                    self.unsigned_bit_widths.insert(id.to_owned(), bits);
                } else if let Some(bits) = signed_int_bit_width(&ty, &written_ty) {
                    self.signed_bit_widths.insert(id.to_owned(), bits);
                }
                let is_const_int = self.witnesses.contains(id)
                    && (is_const_int_type(&ty) || is_const_int_type(&written_ty));
                if let Shape::Fixed { element, count } = shape(&ty) {
                    self.arrays.insert(id.to_owned());
                    if let Some(arr_name) = node["name"].as_str() {
                        self.array_names.insert(id.to_owned(), arr_name.to_owned());
                    }
                    if let Ok(count_u64) = u64::try_from(count) {
                        self.array_extents.insert(id.to_owned(), count_u64);
                        let mut dims = vec![count_u64];
                        let mut cur_elem = element.clone();
                        while let Shape::Fixed {
                            element: next_elem,
                            count: next_count,
                        } = shape(&cur_elem)
                        {
                            if let Ok(next_u64) = u64::try_from(next_count) {
                                dims.push(next_u64);
                                cur_elem = next_elem;
                            } else {
                                break;
                            }
                        }
                        self.array_dims.insert(id.to_owned(), dims);
                        if matches!(
                            normalize_c_type(&element),
                            "char" | "unsigned char" | "signed char" | "uint8_t" | "int8_t"
                        ) {
                            self.array_byte_sizes.insert(id.to_owned(), count_u64);
                        }
                    }
                } else if node.get("init").is_none()
                    && matches!(shape(&ty), Shape::NotArray)
                    && (ty.contains('*') || !ty.starts_with("struct ") && !ty.starts_with("union "))
                    && let Some(name) = node["name"].as_str()
                {
                    state.missing.insert(id.to_owned(), name.to_owned());
                }
                for child in children {
                    self.walk(child, state);
                    self.save_status(id, status_operand(child), state);
                    self.record_fresh_owned_ptr(id, status_operand(child), state);
                    if let Some(var_name) = node["name"].as_str() {
                        self.record_owned_handle(id, var_name, operand(child), state);
                        self.record_snprintf_result(id, var_name, operand(child), state);
                    }
                    let key = GuardKey {
                        base_id: id.to_owned(),
                        fields: Vec::new(),
                        through_pointer: false,
                        single_arrow_struct_path: false,
                    };
                    self.record_known_bool(key, child, false, state);
                    if is_const_int && let Some(val) = self.eval_refinement_bound(child) {
                        self.const_locals.insert(id.to_owned(), val);
                    }
                    if let Some(r) = self.index_refinement(child, state) {
                        state.refinements.insert(id.to_owned(), r);
                    }
                    if self.witnesses.contains(id)
                        && let Some(slen) = self.positive_slice_len(child, state)
                    {
                        state.slice_len_aliases.insert(id.to_owned(), slen);
                    }
                    self.record_ptr_array_alias(id, child, state);
                    self.record_local_ptr_alias(id, &ty, child, state);
                }
            }
            ("BinaryOperator", [left, right]) if node["opcode"] == "=" => {
                let lhs_stripped = strip(left);
                // The destination's index and the value are unsequenced
                // (C11 §6.5.16p3): the index may be read before a call in
                // the value establishes anything.
                let before_value = self.write_verdict(lhs_stripped, state);
                self.walk(right, state);
                let rhs_ref = self.index_refinement(right, state);
                // Evaluate subscript index refinement BEFORE walking `left` so
                // postfix `arr[i++] = v` sees `i`'s pre-increment refinement.
                let pre_write = self.write_verdict(lhs_stripped, state);
                self.walk(left, state);
                if let Some((id, _, var_name)) = decl_ref(left) {
                    state.missing.remove(id);
                    state.local_ptr_aliases.remove(id);
                    state.forget_status(id);
                    state.invalidate_guard_base(id);
                    state.owned_handles.remove(id);
                    state.escaped_owned.remove(id);
                    state.unchecked_zero_index_ptrs.remove(id);
                    state.stale_loop_ptrs.remove(id);
                    state.snprintf_unbounded_ret.remove(id);
                    state.nullable_owned_ptrs.remove(id);
                    self.record_unchecked_zero_index(id, var_name, right, state);
                    self.record_snprintf_result(id, var_name, operand(right), state);
                    if !self.witnesses.contains(id) {
                        if self.local_types.contains_key(id) {
                            state.invalidate_pointer_guards_except_formals(&self.formal_params);
                        } else {
                            state.invalidate_all_pointer_guards();
                        }
                    }
                    let member_prefix = format!("member:{id}.");
                    state
                        .refinements
                        .retain(|k, _| !k.starts_with(&member_prefix));
                    self.save_status(id, status_operand(right), state);
                    self.record_fresh_owned_ptr(id, status_operand(right), state);
                    self.record_owned_handle(id, var_name, operand(right), state);
                    let key = GuardKey {
                        base_id: id.to_owned(),
                        fields: Vec::new(),
                        through_pointer: false,
                        single_arrow_struct_path: false,
                    };
                    self.record_known_bool(key, right, false, state);
                    self.record_pending_const_outs(left, right, state);
                    if let Some(r) = rhs_ref {
                        state.refinements.insert(id.to_owned(), r);
                    } else if self.unsigned_locals.contains(id) {
                        state
                            .refinements
                            .insert(id.to_owned(), IndexRefinement::non_negative());
                    } else {
                        state.refinements.remove(id);
                    }
                    self.record_ptr_array_alias(id, right, state);
                } else {
                    if let Some(id) = store_through_exact_address(left)
                        && store_through_address_discharges(
                            true,
                            true,
                            true,
                            self.local_types.contains_key(id),
                        )
                    {
                        state.missing.remove(id);
                        state.forget_status(id);
                        state.refinements.remove(id);
                    } else if let Some((ptr_id, deref_ty)) = deref_of_local_pointer(left)
                        && let Some(target_id) = state.local_ptr_aliases.get(ptr_id).cloned()
                    {
                        let target_is_local = self.local_types.contains_key(&target_id);
                        let deref_matches =
                            self.decl_desugared_types
                                .get(&target_id)
                                .is_some_and(|target_ty| {
                                    normalize_pointee_type(&deref_ty, self.typedefs)
                                        == normalize_pointee_type(target_ty, self.typedefs)
                                });
                        if local_pointer_alias_store_discharges(
                            true,
                            true,
                            true,
                            target_is_local,
                            deref_matches,
                        ) {
                            state.missing.remove(&target_id);
                            state.forget_status(&target_id);
                            state.refinements.remove(&target_id);
                        }
                    }
                    state.invalidate_all_pointer_guards();
                    if let Some(base_id) = lvalue_base_id(left) {
                        state.invalidate_guard_base(base_id);
                        let member_prefix = format!("member:{base_id}.");
                        state
                            .refinements
                            .retain(|k, _| !k.starts_with(&member_prefix));
                    }
                    if let Some(key) = guard_path(left, GuardRead::Value)
                        && !key.through_pointer
                    {
                        let bit_field = lhs_stripped["objectKind"] == "bitfield";
                        self.record_known_bool(key, right, bit_field, state);
                    }
                    self.record_pending_const_outs(left, right, state);
                    self.record_member_escape(lhs_stripped, right, state);
                    self.check_snprintf_truncation_store(lhs_stripped, right, state);
                }
                self.store_event(left, state);
                if let Some((offset, name)) = self.fixed_array_write(lhs_stripped, state) {
                    self.record_write(offset, before_value);
                    self.record_write(offset, pre_write);
                    self.writes.insert(offset, name);
                } else if pre_write.0 == RefinementVerdict::Unsafe
                    && let Some(offset) = offset_of(lhs_stripped)
                {
                    self.record_write(offset, pre_write);
                }
            }
            ("BinaryOperator", [left, right])
                if matches!(node["opcode"].as_str(), Some("&&" | "||")) =>
            {
                self.walk(left, state);
                let mut rhs_state = state.clone();
                let rhs_truth = node["opcode"] == "&&";
                self.on_edge(left, rhs_truth, &mut rhs_state);
                self.walk(right, &mut rhs_state);
                state.join(rhs_state);
            }
            ("IfStmt", [condition, yes, rest @ ..]) => {
                self.walk(condition, state);
                let before_missing: BTreeSet<String> = state.missing.keys().cloned().collect();
                const SENTINEL: &str = "";
                let guard = self.keyed_guard_conj(condition);
                if let Some(ref conj) = guard {
                    // Sentinel marker: removed if `yes` or `no` mutates any base in
                    // `conj` (or makes a call / memory write when `through_pointer`).
                    // Non-empty set ensures nested `IfStmt` joins preserve the sentinel.
                    state
                        .guarded_init
                        .entry(conj.clone())
                        .or_default()
                        .insert(SENTINEL.to_owned());
                }
                let mut other = state.clone();
                let known = strip(condition)["value"]
                    .as_str()
                    .and_then(|v| v.parse::<i64>().ok());
                state.returned = known == Some(0);
                other.returned = known.is_some_and(|v| v != 0);
                self.on_edge(condition, true, state);
                self.on_edge(condition, false, &mut other);
                self.walk(yes, state);
                if let [no] = rest {
                    self.walk(no, &mut other);
                }
                let mut learned: Vec<(GuardConj, BTreeSet<String>)> = Vec::new();
                let mut learned_statuses: Vec<(GuardConj, BTreeMap<String, CallStatus>)> =
                    Vec::new();
                if let Some(conj) = guard {
                    let yes_guard_ok = state
                        .guarded_init
                        .get_mut(&conj)
                        .is_some_and(|vars| vars.remove(SENTINEL));
                    let no_guard_ok = other
                        .guarded_init
                        .get_mut(&conj)
                        .is_some_and(|vars| vars.remove(SENTINEL));
                    state.guarded_init.retain(|_, vars| !vars.is_empty());
                    other.guarded_init.retain(|_, vars| !vars.is_empty());
                    // Soundness: only record a correlated guard when NEITHER
                    // branch mutated any guard base (or aliased memory for `->`).
                    if yes_guard_ok && no_guard_ok {
                        if !state.returned {
                            let inited: BTreeSet<String> = before_missing
                                .iter()
                                .filter(|id| !state.missing.contains_key(id.as_str()))
                                .cloned()
                                .collect();
                            if !inited.is_empty() {
                                learned.push((conj.clone(), inited));
                            }
                            let yes_st: BTreeMap<String, CallStatus> = state
                                .statuses
                                .iter()
                                .filter(|(_, st)| !st.written.is_empty() || !st.outputs.is_empty())
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect();
                            if !yes_st.is_empty() {
                                learned_statuses.push((conj.clone(), yes_st));
                            }
                            for (inner_conj, vars) in &state.guarded_init {
                                let vars: BTreeSet<String> =
                                    vars.iter().filter(|v| !v.is_empty()).cloned().collect();
                                if !vars.is_empty()
                                    && let Some(lifted) = canonical_conj(
                                        conj.iter().cloned().chain(inner_conj.iter().cloned()),
                                    )
                                {
                                    learned.push((lifted, vars));
                                }
                            }
                        }
                        if !other.returned && conj.len() == 1 {
                            let neg_atom = (conj[0].0.clone(), !conj[0].1);
                            let inited: BTreeSet<String> = before_missing
                                .iter()
                                .filter(|id| !other.missing.contains_key(id.as_str()))
                                .cloned()
                                .collect();
                            if !inited.is_empty() {
                                learned.push((vec![neg_atom.clone()], inited));
                            }
                            let no_st: BTreeMap<String, CallStatus> = other
                                .statuses
                                .iter()
                                .filter(|(_, st)| !st.written.is_empty() || !st.outputs.is_empty())
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect();
                            if !no_st.is_empty() {
                                learned_statuses.push((vec![neg_atom.clone()], no_st));
                            }
                            for (inner_conj, vars) in &other.guarded_init {
                                let vars: BTreeSet<String> =
                                    vars.iter().filter(|v| !v.is_empty()).cloned().collect();
                                if !vars.is_empty()
                                    && let Some(lifted) = canonical_conj(
                                        std::iter::once(neg_atom.clone())
                                            .chain(inner_conj.iter().cloned()),
                                    )
                                {
                                    learned.push((lifted, vars));
                                }
                            }
                        }
                    }
                }
                let mut learned_guarded_lt = Vec::new();
                if !state.returned && !other.returned {
                    let mut const_vars: BTreeSet<String> = state
                        .refinements
                        .keys()
                        .chain(other.refinements.keys())
                        .cloned()
                        .collect();
                    const_vars.retain(|id| self.witnesses.contains(id));
                    for var_id in const_vars {
                        let c1 = state
                            .refinements
                            .get(&var_id)
                            .and_then(|r| match (r.lo, r.hi) {
                                (Some(lo), Some(hi)) if lo == hi => i64::try_from(lo).ok(),
                                _ => None,
                            });
                        let c2 = other
                            .refinements
                            .get(&var_id)
                            .and_then(|r| match (r.lo, r.hi) {
                                (Some(lo), Some(hi)) if lo == hi => i64::try_from(lo).ok(),
                                _ => None,
                            });
                        if let (Some(v1), Some(v2)) = (c1, c2)
                            && v1 != v2
                        {
                            if !state.strict_lt.is_empty() {
                                learned_guarded_lt
                                    .push(((var_id.clone(), v1), state.strict_lt.clone()));
                            }
                            if !other.strict_lt.is_empty() {
                                learned_guarded_lt
                                    .push(((var_id.clone(), v2), other.strict_lt.clone()));
                            }
                        }
                    }
                }
                state.join(other);
                for (k, pairs) in learned_guarded_lt {
                    state.guarded_strict_lt.entry(k).or_default().extend(pairs);
                }
                for (k, vars) in learned {
                    state.guarded_init.entry(k).or_default().extend(vars);
                }
                for (k, st_map) in learned_statuses {
                    state.guarded_statuses.entry(k).or_default().extend(st_map);
                }
                state.guarded_init.retain(|_, vars| !vars.is_empty());
            }
            ("ReturnStmt", _) => {
                for child in children {
                    self.walk(child, state);
                }
                state.returned = true;
            }
            ("BreakStmt", _) => {
                if let Some(exit) = &mut self.break_exit {
                    exit.join(state.clone());
                } else {
                    self.break_exit = Some(state.clone());
                }
                state.returned = true;
            }
            ("ContinueStmt", _) => {
                // Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): the
                // state reaches the loop's next part (`rejoins_pass`).
                if let Some(exit) = &mut self.continue_exit {
                    exit.join(state.clone());
                } else {
                    self.continue_exit = Some(state.clone());
                }
                state.returned = true;
            }
            ("GotoStmt", _) => {
                if let Some(id) = node["targetLabelDeclId"].as_str() {
                    let snapshot = state.clone();
                    self.goto_targets
                        .entry(id.to_owned())
                        .and_modify(|existing| existing.join(snapshot.clone()))
                        .or_insert(snapshot);
                }
                state.returned = true;
            }
            ("ConditionalOperator", [test, yes, no]) => {
                self.walk(test, state);
                let mut other = state.clone();
                self.on_edge(test, true, state);
                self.on_edge(test, false, &mut other);
                self.walk(yes, state);
                self.walk(no, &mut other);
                state.join(other);
            }
            ("UnaryOperator", [left]) | ("CompoundAssignOperator", [left, _])
                if kind(node) == "CompoundAssignOperator"
                    || matches!(node["opcode"].as_str(), Some("++" | "--")) =>
            {
                let lhs_stripped = strip(left);
                let before_value = self.write_verdict(lhs_stripped, state);
                if let [_, right] = children {
                    self.walk(right, state);
                }
                let pre_write = self.write_verdict(lhs_stripped, state);
                self.walk(left, state);
                if let Some((id, _, _)) = decl_ref(left) {
                    state.local_ptr_aliases.remove(id);
                    state.forget_status(id);
                    let delta = match node["opcode"].as_str() {
                        Some("++") => Some(1i128),
                        Some("--") => Some(-1i128),
                        Some("+=") => children.get(1).and_then(|r| self.eval_refinement_bound(r)),
                        Some("-=") => children
                            .get(1)
                            .and_then(|r| self.eval_refinement_bound(r))
                            .and_then(i128::checked_neg),
                        _ => None,
                    };
                    if let Some(d) = delta
                        && let Some(cur) = state.refinements.get(id).cloned()
                        && (d >= 0 && cur.hi.is_some_and(|h| h < i128::from(i32::MAX))
                            || d < 0 && cur.lo.is_some_and(|l| l > i128::from(i32::MIN)))
                    {
                        state.refinements.insert(
                            id.to_owned(),
                            index_invalidation::computed(
                                &cur.add_const(d),
                                self.int_types.get(id).copied(),
                            ),
                        );
                    } else if self.unsigned_locals.contains(id) {
                        state
                            .refinements
                            .insert(id.to_owned(), IndexRefinement::non_negative());
                    } else {
                        state.refinements.remove(id);
                    }
                }
                // Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS: a named write to a
                // guard's base forgets the guard, as an assignment does.
                if !decl_ref(left).is_some_and(|(id, _, _)| self.witnesses.contains(id)) {
                    state.invalidate_all_pointer_guards();
                }
                if let Some(base_id) = lvalue_base_id(left) {
                    state.invalidate_guard_base(base_id);
                    let member_prefix = format!("member:{base_id}.");
                    state
                        .refinements
                        .retain(|k, _| !k.starts_with(&member_prefix));
                }
                self.store_event(left, state);
                if let Some((offset, name)) = self.fixed_array_write(lhs_stripped, state) {
                    self.record_write(offset, before_value);
                    self.record_write(offset, pre_write);
                    self.writes.insert(offset, name);
                } else if pre_write.0 == RefinementVerdict::Unsafe
                    && let Some(offset) = offset_of(lhs_stripped)
                {
                    self.record_write(offset, pre_write);
                }
            }
            ("UnaryOperator", [inner]) if node["opcode"] == "&" => {
                self.walk(inner, state);
                if let Some(id) = direct_object_base_id(inner) {
                    state.address_taken_so_far.insert(id.to_owned());
                    state.known_bool.retain(|k, _| k.base_id != id);
                }
            }
            ("WhileStmt", [condition, body]) => {
                let always_true = is_const_nonzero_condition(condition);
                let pre_refs = state.refinements.clone();
                let radix_iters = self.radix_division_loop_bound(condition, body);
                let byte_accum = if always_true {
                    self.detect_byte_accum_init(body, &pre_refs, &state.missing)
                } else {
                    None
                };
                self.drop_loop_written_statuses(children, state);
                self.loop_events(children, state);
                self.mark_loop_carried_stale_ptrs(condition, body, state);
                // Inductively verify pre-loop sentinel status invariants
                // `(s != K) ==> initialized(v)` for witnesses `s` with exact
                // pre-loop value `K` that are written inside the `while` loop
                // (e.g. `int last_plugin = -1; while (...) { switch (opt) { ... } }`).
                if !state.missing.is_empty()
                    && !contains_goto_or_label(body)
                    && !contains_switch_label(body)
                {
                    let mut candidates: BTreeSet<(String, i64, String)> = BTreeSet::new();
                    for (s_id, r) in &pre_refs {
                        if self.witnesses.contains(s_id)
                            && let (Some(lo), Some(hi)) = (r.lo, r.hi)
                            && lo == hi
                            && let Ok(k) = i64::try_from(lo)
                            && state
                                .refinements
                                .get(s_id)
                                .is_none_or(|cur| cur.lo != Some(lo) || cur.hi != Some(hi))
                        {
                            for v_id in state.missing.keys() {
                                if v_id != s_id {
                                    candidates.insert((s_id.clone(), k, v_id.clone()));
                                }
                            }
                        }
                    }
                    if !candidates.is_empty() {
                        let verified = self
                            .verify_while_sentinel_invariants(condition, body, state, candidates);
                        install_sentinel_invariants(state, &verified);
                    }
                }
                // Radix-division loop bound: when an unsigned `W`-bit local `q`
                // is unconditionally divided by `R >= 2` (or shifted right by
                // `S >= 1`) every iteration of `while (q != 0)`, the loop runs
                // at most `max_iters` times, bounding unit-incremented counters.
                let mut radix_post_bounds: Vec<(String, i128, i128)> = Vec::new();
                if let Some(max_iters) = radix_iters {
                    for (id, pre) in &pre_refs {
                        if self.witnesses.contains(id)
                            && let (Some(pre_lo), Some(pre_hi)) = (pre.lo, pre.hi)
                            && pre_lo >= 0
                            && let Some(inc_per_iter) = unit_increments_per_iteration(body, id)
                            && let Some(entry_delta) = i128::from(inc_per_iter)
                                .checked_mul(i128::from(max_iters.saturating_sub(1)))
                            && let Some(exit_delta) =
                                i128::from(inc_per_iter).checked_mul(i128::from(max_iters))
                            && let Some(entry_hi) = pre_hi.checked_add(entry_delta)
                            && let Some(exit_hi) = pre_hi.checked_add(exit_delta)
                            && exit_hi <= i128::from(i32::MAX)
                            && self.survives_events(id, children)
                            && self
                                .int_types
                                .get(id)
                                .is_some_and(|ty| ty.holds(pre_lo) && ty.holds(exit_hi))
                        {
                            state
                                .refinements
                                .insert(id.clone(), IndexRefinement::range(pre_lo, entry_hi));
                            radix_post_bounds.push((id.clone(), pre_lo, exit_hi));
                        }
                    }
                }
                state.slice_underflow.clear();
                self.walk(condition, state);
                let incoming = state.clone();
                // Card ARRAY-INDEX-RANGE-PRECISION: `while` with a unit-step
                // counter (`while (i < N) { ... i++; ... }`). When `i` has
                // `[pre_lo, pre_hi]` before the loop, is unchanged by
                // `condition`, survives all loop events, is only unit-incremented
                // `inc_per_iter` times per iteration in `body`, and `cond == true`
                // bounds `i <= cond_hi` with `ty.holds(pre_lo)` and
                // `ty.holds(max(pre_hi, cond_hi + inc_per_iter))` (no wrap),
                // then `i` stays `>= pre_lo` in `body` and in `[pre_lo, post_hi]`
                // on every exit (Lean `while_step_post_bound_sound`).
                let mut while_step_post_bounds: Vec<(String, i128, i128)> = Vec::new();
                if !always_true {
                    let mut cond_true_probe = incoming.clone();
                    self.on_edge(condition, true, &mut cond_true_probe);
                    for (id, pre) in &pre_refs {
                        if let (Some(pre_lo), Some(pre_hi)) = (pre.lo, pre.hi)
                            && self.unchanged_by(id, &[condition])
                            && self.survives_events(id, children)
                            && let Some(inc_per_iter) = unit_increments_per_iteration(body, id)
                            && let Some(cond_hi) =
                                cond_true_probe.refinements.get(id).and_then(|r| r.hi)
                            && let Some(step_hi) = cond_hi.checked_add(i128::from(inc_per_iter))
                            && let post_hi = pre_hi.max(step_hi)
                            && self
                                .int_types
                                .get(id)
                                .is_some_and(|ty| ty.holds(pre_lo) && ty.holds(post_hi))
                        {
                            let entry_ref = state
                                .refinements
                                .entry(id.clone())
                                .or_insert_with(IndexRefinement::top);
                            entry_ref.lo =
                                entry_ref.lo.map_or(Some(pre_lo), |lo| Some(lo.max(pre_lo)));
                            while_step_post_bounds.push((id.clone(), pre_lo, post_hi));
                        }
                    }
                }
                let saved = self.enter_loop();
                self.on_edge(condition, true, state);
                if let Some((discharge_idx, target_id)) = byte_accum
                    && kind(body) == "CompoundStmt"
                {
                    for (idx, stmt) in crate::typed_c_ast::children(body).iter().enumerate() {
                        self.walk(stmt, state);
                        if idx == discharge_idx && !state.returned {
                            state.missing.remove(&target_id);
                        }
                    }
                } else {
                    self.walk(body, state);
                }
                let break_exit = self.leave_loop(LoopKind::While, saved, state);
                if always_true {
                    if let Some(exit) = break_exit {
                        *state = exit;
                    } else {
                        state.returned = true;
                    }
                } else {
                    state.join(incoming);
                    if !state.returned {
                        for (id, lo, hi) in &while_step_post_bounds {
                            let r = state
                                .refinements
                                .entry(id.clone())
                                .or_insert_with(IndexRefinement::top);
                            r.lo = r.lo.map_or(Some(*lo), |cur| Some(cur.max(*lo)));
                            r.hi = r.hi.map_or(Some(*hi), |cur| Some(cur.min(*hi)));
                        }
                        if !has_effect(condition) {
                            self.on_edge(condition, false, state);
                        }
                    }
                    if let Some(exit) = break_exit {
                        state.join(exit);
                    }
                    if !state.returned {
                        for (id, lo, hi) in radix_post_bounds {
                            state.refinements.insert(id, IndexRefinement::range(lo, hi));
                        }
                    }
                }
            }
            ("DoStmt", [body, condition]) => {
                let always_true = is_const_nonzero_condition(condition);
                let pre_refs = state.refinements.clone();
                self.drop_loop_written_statuses(children, state);
                // Entry/back-edge invariant for `do { ... v++ ... } while (cond)`:
                // if `v` has `[pre_lo, pre_hi]` before `do`, is only incremented in
                // `body`, and `cond == true` narrows `v <= cond_hi`, then on entry to
                // every iteration `v` lies in `[pre_lo, max(pre_hi, cond_hi)]`.
                let mut cond_state = state.clone();
                self.on_edge(condition, true, &mut cond_state);
                for (id, pre) in &pre_refs {
                    if let (Some(pre_lo), Some(pre_hi)) = (pre.lo, pre.hi)
                        && only_incremented_in(std::slice::from_ref(body), id)
                        && let Some(cond_hi) = cond_state.refinements.get(id).and_then(|r| r.hi)
                        && let Some(pre_lo) = self
                            .int_types
                            .get(id)
                            .and_then(|ty| ty.lower_after_increments(pre_lo))
                    {
                        state.refinements.insert(
                            id.clone(),
                            IndexRefinement::range(pre_lo, pre_hi.max(cond_hi)),
                        );
                    }
                }
                self.loop_events(children, state);
                if eval_const_int_expr(condition) != Some(0) {
                    state.slice_underflow.clear();
                }
                let widened_entry = state.clone();
                let verdicts_before = self.write_verdicts.clone();
                let saved = self.enter_loop();
                self.walk(body, state);
                // Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): a
                // `continue` reaches the condition, and so the exit.
                let break_exit = self.leave_loop(LoopKind::Do, saved, state);
                self.walk(condition, state);
                // One Kleene step: `widened_entry` covers every state at the
                // header, so the true edge of the condition covers every
                // state returning there, and that joined with the state
                // before the loop covers the header again. A body write is
                // then judged by the second pass, whose entry is the
                // intersection of the two covers.
                if !state.returned {
                    let mut back = state.clone();
                    self.on_edge(condition, true, &mut back);
                    let mut tightened = widened_entry;
                    let mut improved = false;
                    for (id, pre) in &pre_refs {
                        if let Some(back) = back.refinements.get(id) {
                            let mut header = pre.join(back);
                            let widened = tightened.refinements.get(id);
                            if header.hi.is_some() && widened.is_none_or(|cur| cur.hi.is_none()) {
                                header.lo = header.lo.max(widened.and_then(|cur| cur.lo));
                                tightened.refinements.insert(id.clone(), header);
                                improved = true;
                            }
                        }
                    }
                    if improved {
                        self.write_verdicts = verdicts_before;
                        let saved = self.enter_loop();
                        self.walk(body, &mut tightened);
                        let _ = self.leave_loop(LoopKind::Do, saved, &mut tightened);
                        self.walk(condition, &mut tightened);
                    }
                }
                if always_true {
                    if let Some(exit) = break_exit {
                        *state = exit;
                    } else {
                        state.returned = true;
                    }
                } else {
                    if !state.returned {
                        self.on_edge(condition, false, state);
                    }
                    if let Some(exit) = break_exit {
                        state.join(exit);
                    }
                }
            }
            // Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): a first pass
            // runs the initializer, the condition, the body and only then the
            // increment, so the walk reads them in that order. Clang keeps
            // every part, an absent one as an empty child.
            ("ForStmt", [init, condition_variable, condition, increment, body]) => {
                let always_true =
                    kind(condition).is_empty() || is_const_nonzero_condition(condition);
                let mut after_init_pre_drop = state.clone();
                self.walk(init, &mut after_init_pre_drop);
                // On the first iteration, `condition` is evaluated immediately after
                // `init` and before `body`/`increment` have ever run. Any outer local
                // discharged by a pure first-iteration condition (e.g. `if (evl->n > 0)
                // event = ...; for (i = 0; i < evl->n; ...)`) remains initialized for
                // all iterations of `body`.
                let first_iter_discharged: Vec<String> =
                    if kind(condition_variable).is_empty() && !has_effect(condition) {
                        let mut first_iter = after_init_pre_drop.clone();
                        self.on_edge(condition, true, &mut first_iter);
                        after_init_pre_drop
                            .missing
                            .keys()
                            .filter(|id| !first_iter.missing.contains_key(id.as_str()))
                            .cloned()
                            .collect()
                    } else {
                        Vec::new()
                    };
                *state = after_init_pre_drop.clone();
                // Rule 11rb: after the initializer, before the condition.
                self.drop_loop_written_statuses(&children[1..], state);
                self.loop_events(&children[1..], state);
                state.slice_underflow.clear();
                // Inductively verify pre-loop sentinel status invariants
                // `(s != K) ==> initialized(v)` for witnesses `s` with exact
                // pre-loop value `K` that are written inside the loop (e.g.
                // `ret = -1; for (...) { if (...) ret = decode(..., &out); if (ret == -1) continue; use(out); }`).
                if !state.missing.is_empty()
                    && !contains_goto_or_label(body)
                    && !contains_switch_label(body)
                {
                    let mut candidates: BTreeSet<(String, i64, String)> = BTreeSet::new();
                    for (s_id, r) in &after_init_pre_drop.refinements {
                        if self.witnesses.contains(s_id)
                            && let (Some(lo), Some(hi)) = (r.lo, r.hi)
                            && lo == hi
                            && let Ok(k) = i64::try_from(lo)
                            && state
                                .refinements
                                .get(s_id)
                                .is_none_or(|cur| cur.lo != Some(lo) || cur.hi != Some(hi))
                        {
                            for v_id in state.missing.keys() {
                                if v_id != s_id {
                                    candidates.insert((s_id.clone(), k, v_id.clone()));
                                }
                            }
                        }
                    }
                    if !candidates.is_empty() {
                        let verified = self.verify_for_sentinel_invariants(
                            condition_variable,
                            condition,
                            increment,
                            body,
                            state,
                            candidates,
                        );
                        install_sentinel_invariants(state, &verified);
                    }
                }
                self.walk(condition_variable, state);
                self.walk(condition, state);
                // The state at the first condition test. Both `init` and the
                // first `condition` evaluation always execute before a `for`
                // loop can exit (C11 §6.8.5.3).
                let entry = state.clone();
                let saved = self.enter_loop();
                // Card SOURCE-REVIEW-FOR-INCREMENT-PRECISION (rule 11rc):
                // A later pass starts after the increment, so any status,
                // guard, or refinement the increment invalidates must stay
                // invalidated for the body (e.g. `mutate(c)` in the
                // increment). Compute that invalidation state without
                // recording observations, writes, or verdicts from the
                // pre-body condition-test state: the increment only runs
                // after the body falls through or hits `continue`, where it
                // is walked and checked below.
                let mut after_increment = entry.clone();
                // RETURN-CORRELATED-WRITE-FOR-CONDITION: an increment runs only
                // after a true condition (Lean
                // `for_true_edge_holds_in_increment`).
                self.on_edge(condition, true, &mut after_increment);
                if records_increment_observations(ForIncrementPhase::PreBodyInvalidation) {
                    self.walk(increment, &mut after_increment);
                } else {
                    let saved_observations = self.observations.clone();
                    let saved_unsafe_observations = self.unsafe_observations.clone();
                    let saved_writes = self.writes.clone();
                    let saved_verdicts = self.write_verdicts.clone();
                    let saved_gotos = self.goto_targets.clone();
                    let saved_const_locals = self.const_locals.clone();
                    let saved_break = self.break_exit.clone();
                    let saved_continue = self.continue_exit.clone();
                    self.walk(increment, &mut after_increment);
                    self.observations = saved_observations;
                    self.unsafe_observations = saved_unsafe_observations;
                    self.writes = saved_writes;
                    self.write_verdicts = saved_verdicts;
                    self.goto_targets = saved_gotos;
                    self.const_locals = saved_const_locals;
                    self.break_exit = saved_break;
                    self.continue_exit = saved_continue;
                }
                state.join(after_increment);
                for (id, r) in &entry.refinements {
                    if r.lo.is_some_and(|lo| lo >= 0)
                        && only_incremented_in(&children[1..], id)
                        && !state
                            .refinements
                            .get(id)
                            .is_some_and(|cur| cur.lo.is_some_and(|lo| lo >= 0))
                    {
                        state
                            .refinements
                            .entry(id.clone())
                            .or_insert_with(IndexRefinement::top)
                            .lo = r.lo;
                    }
                }
                self.on_edge(condition, true, state);
                for id in &first_iter_discharged {
                    state.missing.remove(id);
                }
                // Card ARRAY-INDEX-RANGE-PRECISION: counted-step `for` loop
                // invariants (unsigned/bounded lower bound, count-down upper
                // bound, and separate unit-incremented counters).
                let mut separate_counter_post_bounds: Vec<(String, i128, i128)> = Vec::new();
                if let Some((counter_node, step)) = parse_for_step(increment)
                    && let Some((key, Some(int_type))) = self.refinement_key(counter_node)
                    && self.unchanged_by(&key, &[condition_variable, condition, body])
                    && self.survives_events(&key, std::slice::from_ref(increment))
                    && let Some(init_r) = after_init_pre_drop.refinements.get(&key)
                {
                    match step {
                        ForStep::Inc(step_k) => {
                            if let Some(init_lo) = init_r.lo
                                && let Some(cond_hi) =
                                    state.refinements.get(&key).and_then(|r| r.hi)
                                && let Some(next_hi) = cond_hi.checked_add(step_k)
                                && int_type.holds(init_lo)
                                && int_type.holds(next_hi)
                            {
                                // Lean `unsigned_for_lower_bound_invariant`: `i + step_k`
                                // cannot wrap/overflow when `cond_hi + step_k` fits in
                                // `int_type`, so `i >= init_lo` holds on every pass.
                                let r = state
                                    .refinements
                                    .entry(key.clone())
                                    .or_insert_with(IndexRefinement::top);
                                r.lo = r.lo.map_or(Some(init_lo), |lo| Some(lo.max(init_lo)));

                                // Lean `separate_counter_for_bound_sound`: every other
                                // automatic counter `k` only unit-incremented in `body`
                                // is bounded by the iteration count of `i`.
                                if cond_hi >= init_lo
                                    && let Some(span) = cond_hi.checked_sub(init_lo)
                                {
                                    let max_prior_iters = span / step_k;
                                    if let Some(max_total_iters) = max_prior_iters.checked_add(1) {
                                        for (k_id, k_pre) in &after_init_pre_drop.refinements {
                                            if k_id == &key || !self.witnesses.contains(k_id) {
                                                continue;
                                            }
                                            if let (Some(k_lo), Some(k_hi)) = (k_pre.lo, k_pre.hi)
                                                && k_lo >= 0
                                                && self.unchanged_by(
                                                    k_id,
                                                    &[condition_variable, condition, increment],
                                                )
                                                && self.survives_events(k_id, &children[1..])
                                                && let Some(inc_per_iter) =
                                                    unit_increments_per_iteration(body, k_id)
                                                && let Some(entry_delta) = i128::from(inc_per_iter)
                                                    .checked_mul(max_prior_iters)
                                                && let Some(exit_delta) = i128::from(inc_per_iter)
                                                    .checked_mul(max_total_iters)
                                                && let Some(entry_hi) =
                                                    k_hi.checked_add(entry_delta)
                                                && let Some(exit_hi) = k_hi.checked_add(exit_delta)
                                                && self.int_types.get(k_id).is_some_and(|ty| {
                                                    ty.holds(k_lo) && ty.holds(exit_hi)
                                                })
                                            {
                                                state.refinements.insert(
                                                    k_id.clone(),
                                                    IndexRefinement::range(k_lo, entry_hi),
                                                );
                                                separate_counter_post_bounds.push((
                                                    k_id.clone(),
                                                    k_lo,
                                                    exit_hi,
                                                ));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        ForStep::Dec(step_k) => {
                            if let Some(init_hi) = init_r.hi
                                && let Some(cond_lo) =
                                    state.refinements.get(&key).and_then(|r| r.lo)
                                && let Some(next_lo) = cond_lo.checked_sub(step_k)
                                && int_type.holds(init_hi)
                                && int_type.holds(next_lo)
                            {
                                // Lean `countdown_for_upper_bound_invariant`: `i - step_k`
                                // cannot underflow/wrap when `cond_lo - step_k` fits in
                                // `int_type`, so `i <= init_hi` holds on every pass.
                                let r = state
                                    .refinements
                                    .entry(key.clone())
                                    .or_insert_with(IndexRefinement::top);
                                r.hi = r.hi.map_or(Some(init_hi), |hi| Some(hi.min(init_hi)));
                            }
                        }
                    }
                }
                let after_cond_true_refs = state.refinements.clone();
                self.walk(body, state);
                // A fall-through or a `continue` reaches the increment; a
                // `break` skips it. Observations in the increment are
                // recorded only here, from the body's end joined with every
                // `continue` (`ForIncrementPhase::PostBodyJoined`).
                let break_exit = self.leave_loop(LoopKind::For, saved, state);
                debug_assert!(records_increment_observations(
                    ForIncrementPhase::PostBodyJoined
                ));
                self.walk(increment, state);
                if always_true {
                    if let Some(exit) = break_exit
                        && joins_for_exit(ForExitSource::BreakExit)
                    {
                        *state = exit;
                    } else {
                        state.returned = true;
                    }
                } else {
                    // Card SOURCE-REVIEW-FOR-INCREMENT-PRECISION (rule 11rc):
                    // the loop exits from condition-test states (not the state
                    // before the initializer) and any `break` exits. `entry`
                    // reflects both `init` and the first `condition`
                    // evaluation (C11 §6.8.5.3), preserving guaranteed
                    // initializations from both while keeping short-circuited
                    // RHS and loop-body writes unproved.
                    if joins_for_exit(ForExitSource::ConditionTest) {
                        state.join(entry);
                    }
                    if let Some(exit) = break_exit
                        && joins_for_exit(ForExitSource::BreakExit)
                    {
                        state.join(exit);
                    }
                }
                if !state.returned {
                    for (k_id, k_lo, k_hi) in separate_counter_post_bounds {
                        let r = state
                            .refinements
                            .entry(k_id)
                            .or_insert_with(IndexRefinement::top);
                        r.lo = r.lo.map_or(Some(k_lo), |lo| Some(lo.max(k_lo)));
                        r.hi = r.hi.map_or(Some(k_hi), |hi| Some(hi.min(k_hi)));
                    }
                }
                // Post-loop strict-inequality fact for a padding loop
                // `for (cnt = orig; [status == C &&] cnt < bound; cnt++)`:
                // when `orig < bound` held (unconditionally or under
                // `status == C`), at least one iteration runs and `cnt > orig`.
                self.record_padding_loop_strict_lt(
                    init,
                    condition,
                    increment,
                    body,
                    &after_init_pre_drop,
                    state,
                );
                // Cleanup-loop discharge for escaped handles:
                // `for (; cnt > orig; cnt--) { ... if (p->field == cap) cap = NULL; ... }`
                // discharges `cap` from `escaped_owned` when `(orig, cnt)` is
                // proved on entry to the loop on every path that escaped `cap`.
                self.discharge_escaped_in_cleanup_loop(
                    condition,
                    body,
                    &after_init_pre_drop,
                    state,
                );
                // Post-loop bound of `for (i = init; i < bound && ...; i++)`:
                // every pass enters with `i <= cond_hi`, and `i` leaves the
                // body unchanged, so on exit `i` is `init`'s value or one past
                // a value the condition admitted.
                let inc_node = strip(increment);
                if kind(inc_node) == "UnaryOperator"
                    && inc_node["opcode"] == "++"
                    && let [counter] = crate::typed_c_ast::children(inc_node)
                    && let Some((key, Some(int_type))) = self.refinement_key(counter)
                    && self.unchanged_by(&key, &[condition_variable, condition, body])
                    && let Some(init_r) = after_init_pre_drop.refinements.get(&key)
                    && let (Some(init_lo), Some(init_hi)) = (init_r.lo, init_r.hi)
                    && init_lo >= 0
                    && let Some(cond_hi) = after_cond_true_refs.get(&key).and_then(|r| r.hi)
                    && cond_hi < i128::from(i32::MAX)
                {
                    let post = IndexRefinement::range(init_lo, init_hi.max(cond_hi + 1));
                    let post = index_invalidation::converted(&post, None, int_type);
                    state.refinements.insert(key, post);
                }
            }
            ("ForStmt", _) => {
                // Fail closed on a `for` whose parts cannot be told apart: the
                // function's row is `Unknown` whatever the walk reads after.
                self.observations.insert((
                    offset_of(node).unwrap_or(0),
                    ObservationKind::SourceReviewUnavailable,
                    "for statement without its five parts".to_owned(),
                ));
                self.range_event(Event::Entry, state);
                self.buffer_event(Event::Entry, state);
                let incoming = state.clone();
                state.statuses.clear();
                let saved = self.enter_loop();
                for child in children {
                    self.walk(child, state);
                }
                let break_exit = self.leave_loop(LoopKind::For, saved, state);
                state.join(incoming);
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            ("SwitchStmt", [condition, body]) => {
                state.slice_underflow.clear();
                self.walk(condition, state);
                let incoming = state.clone();
                let consts = self.const_locals.clone();
                let saved_switch = self.switch_context.replace(SwitchContext {
                    incoming: incoming.clone(),
                    const_locals: consts,
                    has_default: false,
                });
                let saved_break = self.break_exit.take();
                if kind(body) != "CompoundStmt" {
                    self.walk(body, state);
                    let _ = std::mem::replace(&mut self.switch_context, saved_switch);
                    let break_exit = std::mem::replace(&mut self.break_exit, saved_break);
                    state.join(incoming);
                    if let Some(exit) = break_exit {
                        state.join(exit);
                    }
                } else {
                    let mut branch = State {
                        returned: true,
                        ..State::default()
                    };
                    for stmt in crate::typed_c_ast::children(body) {
                        self.walk_switch_stmt(stmt, &mut branch);
                    }
                    let has_default = std::mem::replace(&mut self.switch_context, saved_switch)
                        .is_some_and(|ctx| ctx.has_default);
                    let break_exit = std::mem::replace(&mut self.break_exit, saved_break);
                    let mut out = State {
                        returned: true,
                        ..State::default()
                    };
                    if !branch.returned {
                        out.join(branch);
                    }
                    if let Some(exit) = break_exit {
                        out.join(exit);
                    }
                    if !has_default {
                        out.join(incoming);
                    }
                    *state = out;
                }
            }
            ("WhileStmt" | "DoStmt", _) => {
                // Preserve the incoming possibility around a possibly skipped assignment.
                let incoming = state.clone();
                self.drop_loop_written_statuses(children, state);
                self.loop_events(children, state);
                let saved = self.enter_loop();
                for child in children {
                    self.walk(child, state);
                }
                let kind = if node_kind == "DoStmt" {
                    LoopKind::Do
                } else {
                    LoopKind::While
                };
                let break_exit = self.leave_loop(kind, saved, state);
                state.join(incoming);
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            ("SwitchStmt", _) => {
                // A `continue` in a `switch` targets the enclosing loop.
                let incoming = state.clone();
                let consts = self.const_locals.clone();
                let saved_switch = self.switch_context.replace(SwitchContext {
                    incoming: incoming.clone(),
                    const_locals: consts,
                    has_default: false,
                });
                let saved_break = self.break_exit.take();
                for child in children {
                    self.walk(child, state);
                }
                let _ = std::mem::replace(&mut self.switch_context, saved_switch);
                let break_exit = std::mem::replace(&mut self.break_exit, saved_break);
                state.join(incoming);
                if let Some(exit) = break_exit {
                    state.join(exit);
                }
            }
            ("MemberExpr", _) if node["isArrow"].as_bool() == Some(true) => {
                if let Some(base) = kids(node).next() {
                    self.walk(base, state);
                    if let Some((var_id, _, _)) = decl_ref(operand(base))
                        && let Some(offset) = offset_of(node)
                    {
                        let field = node["name"].as_str().unwrap_or("?");
                        if let Some(info) = state.unchecked_zero_index_ptrs.get(var_id) {
                            self.unsafe_observations.insert((
                                offset,
                                ObservationKind::UncheckedZeroIndexDeref,
                                format!(
                                    "dereference of `{}->{field}` derived from unchecked zero-index `{}`",
                                    info.var_name, info.container_expr
                                ),
                            ));
                        }
                        if let Some((var_name, src_name)) = state.stale_loop_ptrs.get(var_id) {
                            self.unsafe_observations.insert((
                                offset,
                                ObservationKind::LoopCarriedDanglingPointer,
                                format!(
                                    "dereference of `{var_name}->{field}`: loop-carried pointer derived from `{src_name}` is not reset across loop refill"
                                ),
                            ));
                        }
                        if let Some((var_name, alloc_name)) = state.nullable_owned_ptrs.get(var_id)
                        {
                            self.unsafe_observations.insert((
                                offset,
                                ObservationKind::UncheckedNullableReturn,
                                format!(
                                    "dereference of `{var_name}->{field}` without NULL check after nullable `{alloc_name}`"
                                ),
                            ));
                        }
                    }
                }
            }
            ("CallExpr", [_, args @ ..]) => {
                let callee = callee_name(node);
                let pre_call_address_taken = state.address_taken_so_far.clone();
                for (i, arg) in args.iter().enumerate() {
                    self.walk(arg, state);
                    if let Some((id, _, _)) = decl_ref(operand(arg))
                        && let Some(name) = state.missing.get(id)
                        && let Some(offset) = offset_of(arg)
                    {
                        let target = callee.as_deref().unwrap_or("indirect call");
                        self.observations.insert((offset, ObservationKind::UninitializedCallArgument,
                            format!("argument {} of {target}: initialization of automatic {name} is unproved", i + 1)));
                    }
                }
                self.check_call_release_after_escape(callee.as_deref(), args, state);
                self.check_call_unchecked_nullable_arg(callee.as_deref(), args, state);
                // Card S3 (Rule 11rb, §C04.27): preserve `->` struct-field
                // guards across a call ONLY when `field_invariance::decide_step`
                // proves the call non-mutating for `(base, field)`; invalidate
                // fail-closed otherwise.
                self.invalidate_pointer_guards_on_call(
                    callee.as_deref(),
                    crate::builtin_expect_root::literal_hint_call(node),
                    args,
                    &pre_call_address_taken,
                    state,
                );
                for (i, arg) in args.iter().enumerate() {
                    if let Some(id) = address_actual(arg) {
                        state.forget_status(id);
                        state.invalidate_guard_base(id);
                        state.owned_handles.remove(id);
                        state.escaped_owned.remove(id);
                        state.snprintf_unbounded_ret.remove(id);
                        state.nullable_owned_ptrs.remove(id);
                        if self.unsigned_locals.contains(id) {
                            state
                                .refinements
                                .insert(id.to_owned(), IndexRefinement::non_negative());
                        } else {
                            state.refinements.remove(id);
                        }
                        let Some(name) = &callee else {
                            continue;
                        };
                        if i == 0
                            && matches!(name.as_str(), "memcpy" | "memset")
                            && args.len() == 3
                            && full_object_size_arg(
                                &args[2],
                                id,
                                self.local_types.get(id).map(String::as_str),
                            )
                        {
                            state.missing.remove(id);
                            continue;
                        }
                        let refuted = self.contracts.refuted_by_body().contains_key(name);
                        let plain = self.contracts.relational_contract(name).is_none();
                        if !refuted
                            && let Some(contract) = self.contracts.functions().get(name)
                            && plain
                            && contract.parameters.len() == args.len()
                            && out_mode(contract.parameters.get(i))
                        {
                            state.missing.remove(id);
                            continue;
                        }
                        // Card OUT-PARAM-UNCONDITIONAL-WRITERS: a written
                        // position stands in the function map or, beside a
                        // retention or slot clause (`resource_out_derived`),
                        // in the retaining table, whose custody it does not
                        // change. A retaining declaration its unit's body
                        // withdrew is not read.
                        let declared = (!refuted)
                            .then(|| {
                                self.contracts.functions().get(name).or_else(|| {
                                    self.contracts
                                        .retaining_contract(name)
                                        .filter(|retaining| !retaining.references_withdrawn)
                                        .map(|retaining| &retaining.contract)
                                })
                            })
                            .flatten();
                        // Card OUT-PARAM-WRITTEN-BODY-CHECK: in a defining
                        // unit, withdraw `resource_written(p)` fail-closed
                        // unless every normal return path of the body stores
                        // through `p`. In a non-defining unit, the external
                        // declaration stands.
                        let (defined_in_tu, body_writes_all_paths) =
                            match self.written_body_confirmed.get(name) {
                                Some(confirmed) => (true, confirmed.contains(&i)),
                                None => (false, false),
                            };
                        if let Some(contract) = declared
                            && written_with_body_check_discharges(
                                true,
                                plain,
                                contract.parameters.len() == args.len(),
                                contract.writes_on_every_return(i),
                                uncast_address(arg),
                                defined_in_tu,
                                body_writes_all_paths,
                            )
                        {
                            state.missing.remove(id);
                            continue;
                        }
                        if plain
                            && declared.is_none()
                            && uncast_address(arg)
                            && let Some(summary) = self.intra_tu_writes.get(name)
                            && (if summary.variadic {
                                args.len() >= summary.arity
                            } else {
                                args.len() == summary.arity
                            })
                            && summary.unconditional_writes.contains(&i)
                        {
                            state.missing.remove(id);
                        }
                    }
                }
                self.range_event_for_call(node, state);
                if !self.reads_only(node) {
                    self.buffer_event(call_event(callee.as_deref()), state);
                }
                self.out_range(node, args, state);
                // C11 §7.21.6.5: `snprintf(buf, n, ...)` / `vsnprintf(buf, n, ...)`
                // with `1 <= n <= sizeof(buf)` always NUL-terminates `buf` within `n` bytes.
                if matches!(
                    self.library_callee(node).as_deref(),
                    Some("snprintf" | "vsnprintf")
                ) && args.len() >= 2
                    && let Some((buf_id, _, _)) = decl_ref(operand(&args[0]))
                    && let Some(&cap) = self.array_byte_sizes.get(buf_id)
                {
                    state.nul_terminated_max.remove(buf_id);
                    if let Some(sz) = self.eval_refinement_bound(&args[1])
                        && sz >= 1
                        && sz <= i128::from(cap)
                        && !self.key_decl(buf_id).volatile
                        && let Ok(max_len) = u64::try_from(sz - 1)
                    {
                        state.nul_terminated_max.insert(buf_id.to_owned(), max_len);
                    }
                }
                // C11 §7.22.4 / POSIX / `_Noreturn` functions never return to caller.
                if matches!(
                    callee.as_deref(),
                    Some(
                        "exit"
                            | "_exit"
                            | "_Exit"
                            | "quick_exit"
                            | "thrd_exit"
                            | "abort"
                            | "__assert_fail"
                            | "pthread_exit"
                    )
                ) || children
                    .first()
                    .is_some_and(|c| qual(c).contains("noreturn"))
                {
                    state.returned = true;
                }
            }
            _ => {
                for child in children {
                    self.walk(child, state);
                }
                // An atomic builtin may write the pointee of any guard (rule 11rb).
                if kind(node) == "AtomicExpr" {
                    state.invalidate_all_pointer_guards();
                }
                if let Some(event) = node_event(node) {
                    self.range_event(event, state);
                    self.buffer_event(event, state);
                }
            }
        }
    }

    /// Card SOURCE-REVIEW-FOR-INCREMENT-ORDER (rule 11rc): start collecting
    /// a loop's own `break` and `continue` states.
    fn enter_loop(&mut self) -> SavedExits {
        SavedExits {
            break_exit: self.break_exit.take(),
            continue_exit: self.continue_exit.take(),
        }
    }

    /// Restore the enclosing loop's exits, join the `continue` states into
    /// `state` (the state the loop's next part is read from, per
    /// [`rejoins_pass`]) and return the `break` states, which skip it.
    fn leave_loop(
        &mut self,
        kind: LoopKind,
        saved: SavedExits,
        state: &mut State,
    ) -> Option<State> {
        let continue_exit = std::mem::replace(&mut self.continue_exit, saved.continue_exit);
        let break_exit = std::mem::replace(&mut self.break_exit, saved.break_exit);
        if let Some(exit) = continue_exit
            && rejoins_pass(kind, PassEnd::Continue)
        {
            state.join(exit);
        }
        break_exit
    }

    /// The range a bounds contract gives the variable a call stored through
    /// `&x`, read after the call has ended what was known of it.
    fn out_range(&self, call: &Value, args: &[Value], state: &mut State) {
        if let Some(name) = self.library_callee(call)
            && let Some((position, lo, hi)) = self.array_bounds.out_range_of(&name)
            && let Some(arg) = args.get(position)
            && uncast_address(arg)
            && let Some(id) = address_actual(arg)
            && args
                .iter()
                .filter(|a| address_actual(a) == Some(id))
                .count()
                == 1
            && self
                .guard_decls
                .get(id)
                .is_some_and(|decl| decl.automatic && !decl.volatile)
            && let Some(&ty) = self.int_types.get(id)
        {
            let stored = index_invalidation::converted(&IndexRefinement::range(lo, hi), None, ty);
            state.refinements.insert(id.to_owned(), stored);
        }
    }

    fn walk_switch_stmt(&mut self, node: &Value, branch: &mut State) {
        match kind(node) {
            "CaseStmt" => {
                if let Some(ctx) = self.switch_context.as_ref() {
                    // Entered past any initializer of the body.
                    self.const_locals.clone_from(&ctx.const_locals);
                    branch.join(ctx.incoming.clone());
                }
                // Clang nests the labelled statement as the last child of CaseStmt.
                if let Some(sub) = crate::typed_c_ast::children(node).last() {
                    self.walk_switch_stmt(sub, branch);
                }
            }
            "DefaultStmt" => {
                if let Some(ctx) = self.switch_context.as_mut() {
                    ctx.has_default = true;
                    self.const_locals.clone_from(&ctx.const_locals);
                    branch.join(ctx.incoming.clone());
                }
                if let Some(sub) = crate::typed_c_ast::children(node).last() {
                    self.walk_switch_stmt(sub, branch);
                }
            }
            _ => self.walk(node, branch),
        }
    }

    /// Card SOURCE-REVIEW-NESTED-CASE-INITIALIZATION: descend through a
    /// compound/branch/loop statement that is unreachable on fall-through
    /// (`state.returned == true`) when it contains a `case` or `default` label
    /// belonging to the enclosing `switch`, without evaluating skipped guards
    /// or loop initializers.
    fn walk_returned_for_switch_labels(&mut self, node: &Value, state: &mut State) {
        let children = crate::typed_c_ast::children(node);
        match (kind(node), children) {
            ("IfStmt", [_, yes, rest @ ..]) => {
                let mut other = state.clone();
                self.walk(yes, state);
                if let [no] = rest {
                    self.walk(no, &mut other);
                }
                state.join(other);
            }
            ("WhileStmt", [condition, body]) => {
                let always_true = is_const_nonzero_condition(condition);
                let saved = self.enter_loop();
                self.walk(body, state);
                let mut break_exit = self.leave_loop(LoopKind::While, saved, state);
                if !state.returned {
                    self.drop_loop_written_statuses(children, state);
                    self.loop_events(children, state);
                    self.walk(condition, state);
                    let mut pass2 = state.clone();
                    self.on_edge(condition, true, &mut pass2);
                    let saved2 = self.enter_loop();
                    self.walk(body, &mut pass2);
                    let break_exit2 = self.leave_loop(LoopKind::While, saved2, &mut pass2);
                    if let Some(exit2) = break_exit2 {
                        if let Some(exit1) = &mut break_exit {
                            exit1.join(exit2);
                        } else {
                            break_exit = Some(exit2);
                        }
                    }
                    if !pass2.returned {
                        state.join(pass2);
                    }
                }
                if always_true {
                    if let Some(exit) = break_exit {
                        *state = exit;
                    } else {
                        state.returned = true;
                    }
                } else {
                    if !state.returned {
                        self.on_edge(condition, false, state);
                    }
                    if let Some(exit) = break_exit {
                        state.join(exit);
                    }
                }
            }
            ("DoStmt", [body, condition]) => {
                let always_true = is_const_nonzero_condition(condition);
                let saved = self.enter_loop();
                self.walk(body, state);
                let mut break_exit = self.leave_loop(LoopKind::Do, saved, state);
                if !state.returned {
                    self.drop_loop_written_statuses(children, state);
                    self.loop_events(children, state);
                    self.walk(condition, state);
                    let mut pass2 = state.clone();
                    self.on_edge(condition, true, &mut pass2);
                    let saved2 = self.enter_loop();
                    self.walk(body, &mut pass2);
                    let break_exit2 = self.leave_loop(LoopKind::Do, saved2, &mut pass2);
                    if let Some(exit2) = break_exit2 {
                        if let Some(exit1) = &mut break_exit {
                            exit1.join(exit2);
                        } else {
                            break_exit = Some(exit2);
                        }
                    }
                    if !pass2.returned {
                        state.join(pass2);
                    }
                }
                if always_true {
                    if let Some(exit) = break_exit {
                        *state = exit;
                    } else {
                        state.returned = true;
                    }
                } else {
                    if !state.returned {
                        self.on_edge(condition, false, state);
                    }
                    if let Some(exit) = break_exit {
                        state.join(exit);
                    }
                }
            }
            ("ForStmt", [_, condition_variable, condition, increment, body]) => {
                let always_true =
                    kind(condition).is_empty() || is_const_nonzero_condition(condition);
                let saved = self.enter_loop();
                self.walk(body, state);
                let mut break_exit = self.leave_loop(LoopKind::For, saved, state);
                if !state.returned {
                    self.drop_loop_written_statuses(&children[1..], state);
                    self.loop_events(&children[1..], state);
                    self.walk(increment, state);
                    self.walk(condition_variable, state);
                    self.walk(condition, state);
                    let mut pass2 = state.clone();
                    self.on_edge(condition, true, &mut pass2);
                    let saved2 = self.enter_loop();
                    self.walk(body, &mut pass2);
                    let break_exit2 = self.leave_loop(LoopKind::For, saved2, &mut pass2);
                    if !pass2.returned {
                        self.walk(increment, &mut pass2);
                    }
                    if let Some(exit2) = break_exit2 {
                        if let Some(exit1) = &mut break_exit {
                            exit1.join(exit2);
                        } else {
                            break_exit = Some(exit2);
                        }
                    }
                    if !pass2.returned {
                        state.join(pass2);
                    }
                }
                if always_true {
                    if let Some(exit) = break_exit {
                        *state = exit;
                    } else {
                        state.returned = true;
                    }
                } else {
                    if !state.returned {
                        self.on_edge(condition, false, state);
                    }
                    if let Some(exit) = break_exit {
                        state.join(exit);
                    }
                }
            }
            _ => {
                for child in children {
                    self.walk(child, state);
                }
            }
        }
    }

    /// Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS (rule 11rb, clause 3): a
    /// correlated guard's base must be an automatic, non-`volatile`,
    /// never-address-taken local or parameter (`status_witness::admitted`).
    /// Guards reached through `->` (`through_pointer`) are additionally
    /// invalidated on every call, non-witness memory write, inline asm, label,
    /// and loop with memory writes.
    fn guard_atom_admitted(&self, key: &GuardKey) -> bool {
        let decl = self.key_decl(&key.base_id);
        if key.through_pointer {
            crate::status_witness::admitted(decl)
        } else {
            crate::status_witness::guard_admitted(decl, false)
        }
    }

    fn keyed_guard(&self, node: &Value) -> Option<(GuardKey, bool)> {
        extract_guard(node).filter(|(key, _)| self.guard_atom_admitted(key))
    }

    fn keyed_guard_conj(&self, node: &Value) -> Option<GuardConj> {
        extract_guard_conj(node)
            .filter(|conj| conj.iter().all(|(key, _)| self.guard_atom_admitted(key)))
    }

    /// Card S3 (Rule 11rb, §C04.27, `QCore.FieldInvarianceAcrossCall`):
    /// Preserve `->` struct-field guards across a call ONLY when
    /// `field_invariance::decide_step` proves the call non-mutating for
    /// `(key.base_id, guarded_path)`; invalidate fail-closed otherwise.
    fn invalidate_pointer_guards_on_call(
        &self,
        callee: Option<&str>,
        is_literal_builtin_expect: bool,
        args: &[Value],
        pre_call_address_taken: &BTreeSet<String>,
        state: &mut State,
    ) {
        let taken = &state.address_taken_so_far;
        state
            .known_bool
            .retain(|key, _| !taken.contains(&key.base_id));
        state.pending_const_outs.clear();
        state.possible_values.retain(|id, _| !taken.contains(id));

        let callee_contracts = self.callee_contracts_for_field_invariance(callee, args.len());
        let pre_call_fresh_owned = state.fresh_owned_ptrs.clone();
        state.guarded_init.retain(|conj, _| {
            conj.iter().all(|(key, _)| {
                if !key.through_pointer {
                    return true;
                }
                self.pointer_guard_preserved_by_call(
                    callee,
                    key,
                    &callee_contracts,
                    args,
                    pre_call_address_taken,
                    &pre_call_fresh_owned,
                )
            })
        });
        state.guarded_statuses.retain(|conj, _| {
            conj.iter().all(|(key, _)| {
                if !key.through_pointer {
                    return true;
                }
                self.pointer_guard_preserved_by_call(
                    callee,
                    key,
                    &callee_contracts,
                    args,
                    pre_call_address_taken,
                    &pre_call_fresh_owned,
                )
            })
        });
        if self.may_link_arguments(callee, args.len()) {
            state.fresh_owned_ptrs.clear();
        }
        if !is_literal_builtin_expect && !matches!(callee, Some("rd_slice_remains")) {
            state.slice_underflow.clear();
            for st in state.statuses.values_mut() {
                st.failure_slice_underflow = None;
            }
        }
    }

    /// Whether a call may leave one of its arguments, or an object it reaches
    /// otherwise, inside another: no contract bounds it, nor a body of the unit
    /// that stores no pointer, or its contract keeps an argument. A fresh
    /// object then no longer stands alone.
    fn may_link_arguments(&self, callee: Option<&str>, arg_count: usize) -> bool {
        use qcore_schemas::contract::ResourceParameterMode;
        let contracts = self.callee_contracts_for_field_invariance(callee, arg_count);
        if contracts.is_empty() {
            return !callee
                .and_then(|name| self.intra_tu_writes.get(name))
                .and_then(|summary| summary.writes_only_params.as_ref())
                .is_some_and(|writes| !writes.stores_pointer);
        }
        // A contract in neither other table is the retaining table's, which
        // also holds those that only call a callback.
        let keeps = callee.is_some_and(|name| {
            self.contracts.relational_contract(name).is_none()
                && !self.contracts.functions().contains_key(name)
                && !self
                    .contracts
                    .retaining_contract(name)
                    .is_some_and(only_calls_back)
        });
        keeps
            || contracts.iter().any(|c| {
                !c.container_effects.is_empty()
                    || c.parameters
                        .iter()
                        .any(|mode| matches!(mode, ResourceParameterMode::Stored { .. }))
            })
    }

    /// Record that the local `var_id` holds a heap object a contracted callee
    /// the unit does not define has just made. Only a name whose every change
    /// the review sees keeps the fact, and a counted reference
    /// (`resource_return_kind(reference)`) may be to an object that stood
    /// before.
    fn record_fresh_owned_ptr(&self, var_id: &str, rhs: &Value, state: &mut State) {
        let inner = strip(rhs);
        if kind(inner) != "CallExpr" || !crate::status_witness::admitted(self.key_decl(var_id)) {
            return;
        }
        let children = crate::typed_c_ast::children(inner);
        let Some(name) = self.library_callee(inner) else {
            return;
        };
        let args = children.get(1..).unwrap_or(&[]);
        let contracts = self.callee_contracts_for_field_invariance(Some(&name), args.len());
        if !self.may_link_arguments(Some(&name), args.len())
            && contracts.iter().all(|c| {
                c.result_kind.is_heap()
                    && matches!(
                        c.result,
                        qcore_schemas::contract::ResourceReturnMode::Owned { .. }
                    )
            })
        {
            state.fresh_owned_ptrs.insert(var_id.to_owned());
        }
    }

    /// Record that `var_id` holds a locally owned heap handle acquired from a
    /// contracted `resource_return_owned` callee.
    fn record_owned_handle(&self, var_id: &str, var_name: &str, rhs: &Value, state: &mut State) {
        if kind(rhs) != "CallExpr" {
            return;
        }
        let Some(name) = callee_name(rhs) else {
            return;
        };
        let args = crate::typed_c_ast::children(rhs).get(1..).unwrap_or(&[]);
        let declared = self.contracts.functions().get(&name).or_else(|| {
            self.contracts
                .retaining_contract(&name)
                .filter(|r| !r.references_withdrawn)
                .map(|r| &r.contract)
        });
        if let Some(contract) = declared
            && contract.parameters.len() == args.len()
            && contract.result_kind.is_heap()
            && let qcore_schemas::contract::ResourceReturnMode::Owned { nullable } = contract.result
        {
            state
                .owned_handles
                .insert(var_id.to_owned(), var_name.to_owned());
            if nullable {
                state
                    .nullable_owned_ptrs
                    .insert(var_id.to_owned(), (var_name.to_owned(), name));
            }
        }
    }

    /// Flag passing an unchecked nullable owned struct pointer directly to a
    /// contracted callee expecting a borrowed parameter (e.g.
    /// `p = alloc_obj(...); use_obj(p, 0);`).
    fn check_call_unchecked_nullable_arg(
        &mut self,
        callee: Option<&str>,
        args: &[Value],
        state: &State,
    ) {
        if state.nullable_owned_ptrs.is_empty() {
            return;
        }
        let Some(name) = callee else {
            return;
        };
        let declared = self.contracts.functions().get(name).or_else(|| {
            self.contracts
                .retaining_contract(name)
                .filter(|r| !r.references_withdrawn)
                .map(|r| &r.contract)
        });
        let Some(contract) = declared else {
            return;
        };
        if contract.parameters.len() != args.len() {
            return;
        }
        for (i, arg) in args.iter().enumerate() {
            if !matches!(
                contract.parameters.get(i),
                Some(ResourceParameterMode::Borrowed)
            ) {
                continue;
            }
            let Some((var_id, _, _)) = decl_ref(operand(arg)) else {
                continue;
            };
            let Some((var_name, alloc_name)) = state.nullable_owned_ptrs.get(var_id) else {
                continue;
            };
            let is_struct_ptr = self
                .decl_desugared_types
                .get(var_id)
                .is_some_and(|ty| ty.starts_with("struct ") && ty.contains('*'));
            if is_struct_ptr && let Some(offset) = offset_of(arg) {
                self.unsafe_observations.insert((
                    offset,
                    ObservationKind::UncheckedNullableReturn,
                    format!(
                        "argument {} of {name}: unchecked nullable `{var_name}` from `{alloc_name}` passed without NULL check",
                        i + 1
                    ),
                ));
            }
        }
    }

    /// Record escape of a locally owned handle stored into a member field of a
    /// non-fresh external object (`holder->field = owned_var`), or discharge
    /// an earlier escape into `->field` when `->field` is overwritten with a
    /// different value.
    fn record_member_escape(&self, lhs: &Value, right: &Value, state: &mut State) {
        if kind(lhs) != "MemberExpr" || lhs["isArrow"].as_bool() != Some(true) {
            return;
        }
        let Some(field_name) = lhs["name"].as_str() else {
            return;
        };
        let rhs_ref = decl_ref(operand(right)).map(|(id, _, _)| id);
        // If `holder->field` is overwritten with a different value (e.g.
        // restoring `holder->field = saved_ptr`), any handle
        // previously escaped into `->field` is no longer referenced there.
        state
            .escaped_owned
            .retain(|id, esc| esc.holder_field != field_name || rhs_ref == Some(id.as_str()));
        let Some(base) = kids(lhs).next() else {
            return;
        };
        if let Some((base_id, _, _)) = decl_ref(operand(base))
            && state.fresh_owned_ptrs.contains(base_id)
        {
            return;
        }
        let Some(owned_id) = rhs_ref else {
            return;
        };
        let Some(var_name) = state.owned_handles.get(owned_id).cloned() else {
            return;
        };
        state.escaped_owned.insert(
            owned_id.to_owned(),
            EscapedHandle {
                var_name,
                holder_field: field_name.to_owned(),
                active_strict_lt: state.strict_lt.clone(),
            },
        );
    }

    /// Record when a local receives the return value of `snprintf`/`vsnprintf`
    /// so subsequent stores into length/offset fields without verifying
    /// `ret < cap` (C11 §7.21.6.5 truncation semantics) are flagged.
    fn record_snprintf_result(&self, var_id: &str, var_name: &str, rhs: &Value, state: &mut State) {
        if kind(rhs) != "CallExpr" {
            return;
        }
        let Some(name) = callee_name(rhs) else {
            return;
        };
        if !matches!(name.as_str(), "snprintf" | "vsnprintf") {
            return;
        }
        let args = crate::typed_c_ast::children(rhs).get(1..).unwrap_or(&[]);
        let Some(cap_arg) = args.get(1) else {
            return;
        };
        let cap_const = self
            .eval_refinement_bound(cap_arg)
            .or_else(|| signed_int_literal(cap_arg).map(i128::from));
        let cap_var = decl_ref(operand(cap_arg)).map(|(id, _, _)| id.to_owned());
        if cap_const.is_some() || cap_var.is_some() {
            state.snprintf_unbounded_ret.insert(
                var_id.to_owned(),
                SnprintfResult {
                    var_name: var_name.to_owned(),
                    cap_const,
                    cap_var,
                },
            );
        }
    }

    /// Flag storing an unchecked `snprintf`/`vsnprintf` return value into a
    /// struct length/offset member (`c->header_len = ret`) or using it directly
    /// as a fixed-array write index (`buf[ret] = '\0'`) when `ret < cap` /
    /// `ret < extent` has not been proved on the current path.
    fn check_snprintf_truncation_store(&mut self, lhs: &Value, right: &Value, state: &State) {
        if kind(lhs) == "ArraySubscriptExpr"
            && let [arr_expr, idx_expr] = crate::typed_c_ast::children(lhs)
            && let Some((arr_id, _, arr_name)) = decl_ref(operand(arr_expr))
            && let Some(&ext) = self.array_extents.get(arr_id)
            && let Some((var_id, _, _)) = decl_ref(operand(idx_expr))
            && let Some(info) = state.snprintf_unbounded_ret.get(var_id)
        {
            let bounded_by_ext = state
                .refinements
                .get(var_id)
                .and_then(|r| r.hi)
                .is_some_and(|hi| hi < i128::from(ext));
            let bounded_by_cap = info.cap_const.is_some_and(|cap| {
                cap <= i128::from(ext)
                    && state
                        .refinements
                        .get(var_id)
                        .and_then(|r| r.hi)
                        .is_some_and(|hi| hi < cap)
            });
            if !(bounded_by_ext || bounded_by_cap)
                && let Some(offset) = offset_of(lhs)
            {
                self.unsafe_observations.insert((
                    offset,
                    ObservationKind::UncheckedSnprintfTruncation,
                    format!(
                        "write to fixed array `{arr_name}[{}]` using unchecked snprintf/vsnprintf return without verifying `< {ext}`",
                        info.var_name
                    ),
                ));
            }
            return;
        }
        if kind(lhs) != "MemberExpr" {
            return;
        }
        let Some(field) = lhs["name"].as_str() else {
            return;
        };
        let is_len_field = field.contains("len")
            || field.contains("offset")
            || field.contains("pos")
            || field.contains("used")
            || field.contains("written");
        if !is_len_field {
            return;
        }
        let Some((var_id, _, _)) = decl_ref(operand(right)) else {
            return;
        };
        let Some(info) = state.snprintf_unbounded_ret.get(var_id) else {
            return;
        };
        let bounded_by_const = info.cap_const.is_some_and(|cap| {
            state
                .refinements
                .get(var_id)
                .and_then(|r| r.hi)
                .is_some_and(|hi| hi < cap)
        });
        let bounded_by_var = info.cap_var.as_ref().is_some_and(|cap_v| {
            state
                .strict_lt
                .contains(&(var_id.to_owned(), cap_v.clone()))
        });
        if bounded_by_const || bounded_by_var {
            return;
        }
        if let Some(offset) = offset_of(lhs) {
            let cap_desc = info
                .cap_const
                .map(|c| c.to_string())
                .unwrap_or_else(|| "buffer capacity".to_owned());
            self.unsafe_observations.insert((
                offset,
                ObservationKind::UncheckedSnprintfTruncation,
                format!(
                    "store of unchecked snprintf/vsnprintf return `{}` into `->{field}` without verifying `< {cap_desc}`",
                    info.var_name
                ),
            ));
        }
    }

    /// Record when a pointer local is assigned `&(base->...ptr[0].member)`
    /// without a proved non-zero length guard (`size > 0` / `size != 0` /
    /// `ptr != NULL`) on the current path. Taking the address of a member of
    /// element 0 of a potentially-NULL pointer produces a non-NULL offset
    /// pointer (`0 + offsetof(...)`) that bypasses `if (!val)`.
    fn record_unchecked_zero_index(
        &self,
        var_id: &str,
        var_name: &str,
        right: &Value,
        state: &mut State,
    ) {
        let rhs = operand(right);
        if kind(rhs) != "UnaryOperator" || rhs["opcode"] != "&" {
            return;
        }
        let Some(inner) = kids(rhs).next().map(strip) else {
            return;
        };
        if kind(inner) != "MemberExpr" || inner["isArrow"].as_bool() != Some(false) {
            return;
        }
        let Some(sub) = kids(inner).next().map(operand) else {
            return;
        };
        if kind(sub) != "ArraySubscriptExpr" {
            return;
        }
        let [arr_expr, idx_expr] = crate::typed_c_ast::children(sub) else {
            return;
        };
        let idx_is_zero = signed_int_literal(idx_expr) == Some(0) || is_null_expr(idx_expr);
        if !idx_is_zero {
            return;
        }
        let arr = operand(arr_expr);
        let Some((base_path, ptr_field)) = member_path_and_leaf(arr) else {
            return;
        };
        if ptr_field != "ptr" && ptr_field != "data" && ptr_field != "items" {
            return;
        }
        let ptr_key = format!("{base_path}.{ptr_field}");
        let guarded = state.nonzero_member_paths.contains(&ptr_key)
            || ["size", "len", "count", "length"].iter().any(|len_f| {
                state
                    .nonzero_member_paths
                    .contains(&format!("{base_path}.{len_f}"))
            });
        if !guarded {
            state.unchecked_zero_index_ptrs.insert(
                var_id.to_owned(),
                UncheckedZeroIndex {
                    var_name: var_name.to_owned(),
                    container_expr: format!(
                        "&(...{ptr_field}[0].{})",
                        inner["name"].as_str().unwrap_or("?")
                    ),
                },
            );
        }
    }

    /// Detect loop-carried dangling pointers across a `while` loop whose
    /// condition calls a refill/next function taking `&source` (e.g.
    /// `while ((ret = decoder_next(&dec, &ev)) == 0)`): any outer pointer local
    /// derived from `source` inside `body` without being unconditionally reset
    /// before use carries iteration `k`'s pointer across iteration `k+1`'s
    /// refill/zone-clear.
    fn mark_loop_carried_stale_ptrs(&self, condition: &Value, body: &Value, state: &mut State) {
        let mut refilled_locals = BTreeMap::new();
        collect_call_addressed_locals(condition, &mut refilled_locals);
        if refilled_locals.is_empty() {
            return;
        }
        let mut body_declared = BTreeSet::new();
        collect_declared_var_ids(body, &mut body_declared);
        // Find pointers derived from any refilled local (transitively through
        // `map = ev.body; ... val = &(map->...[i].val);`).
        let mut derived_from: BTreeMap<String, (String, String)> = BTreeMap::new();
        for (src_id, src_name) in &refilled_locals {
            derived_from.insert(src_id.clone(), (src_name.clone(), src_name.clone()));
        }
        let mut changed = true;
        while changed {
            changed = false;
            collect_derived_ptr_assignments(body, &mut derived_from, &mut changed);
        }
        for (ptr_id, (ptr_name, src_name)) in derived_from {
            if refilled_locals.contains_key(&ptr_id) || body_declared.contains(&ptr_id) {
                continue;
            }
            if !self.local_types.contains_key(&ptr_id) {
                continue;
            }
            state.stale_loop_ptrs.insert(ptr_id, (ptr_name, src_name));
        }
    }

    /// Check whether a call releases a locally owned handle that escaped into
    /// an external object's member field without being proved unlinked/nulled.
    fn check_call_release_after_escape(
        &mut self,
        callee: Option<&str>,
        args: &[Value],
        state: &mut State,
    ) {
        let Some(name) = callee else {
            return;
        };
        let declared = self.contracts.functions().get(name).or_else(|| {
            self.contracts
                .retaining_contract(name)
                .filter(|r| !r.references_withdrawn)
                .map(|r| &r.contract)
        });
        let Some(contract) = declared else {
            return;
        };
        if contract.parameters.len() != args.len() {
            return;
        }
        for (i, arg) in args.iter().enumerate() {
            if !matches!(
                contract.parameters.get(i),
                Some(ResourceParameterMode::Released { .. })
            ) {
                continue;
            }
            let Some((var_id, _, _)) = decl_ref(operand(arg)) else {
                continue;
            };
            if let Some(escaped) = state.escaped_owned.remove(var_id)
                && let Some(offset) = offset_of(arg)
            {
                self.unsafe_observations.insert((
                    offset,
                    ObservationKind::ReleaseAfterEscape,
                    format!(
                        "argument {} of {name}: release of `{}` after escape into `->{}`",
                        i + 1,
                        escaped.var_name,
                        escaped.holder_field
                    ),
                ));
            }
            state.owned_handles.remove(var_id);
        }
    }

    /// If a `for` loop has the padding form
    /// `for (cnt = orig; [status == C &&] cnt < bound; cnt++)` with no early
    /// exit and `orig`/`cnt` unchanged in `body`, propagate `orig < bound`
    /// (unconditional or guarded by `status == C`) into `orig < cnt` after the
    /// loop.
    fn record_padding_loop_strict_lt(
        &self,
        init: &Value,
        condition: &Value,
        increment: &Value,
        body: &Value,
        pre: &State,
        state: &mut State,
    ) {
        let init_node = strip(init);
        if kind(init_node) != "BinaryOperator" || init_node["opcode"] != "=" {
            return;
        }
        let [init_lhs, init_rhs] = crate::typed_c_ast::children(init_node) else {
            return;
        };
        let (Some((cnt_id, _, _)), Some((orig_id, _, _))) =
            (decl_ref(init_lhs), decl_ref(operand(init_rhs)))
        else {
            return;
        };
        if cnt_id == orig_id {
            return;
        }
        let inc_node = strip(increment);
        let inc_matches = kind(inc_node) == "UnaryOperator"
            && inc_node["opcode"] == "++"
            && matches!(
                crate::typed_c_ast::children(inc_node),
                [counter] if decl_ref(counter).is_some_and(|(id, _, _)| id == cnt_id)
            );
        if !inc_matches || contains_early_exit(body) {
            return;
        }
        let mut body_assigned = BTreeSet::new();
        assigned_ids(body, &mut body_assigned);
        if body_assigned.contains(cnt_id) || body_assigned.contains(orig_id) {
            return;
        }
        let mut conjuncts = Vec::new();
        collect_and_conjuncts(condition, &mut conjuncts);
        let mut bound_id: Option<String> = None;
        let mut status_guard: Option<(String, i64)> = None;
        for atom in conjuncts {
            if kind(atom) != "BinaryOperator" {
                return;
            }
            let [lhs, rhs] = crate::typed_c_ast::children(atom) else {
                return;
            };
            let Some(op) = atom["opcode"].as_str().and_then(RelationOp::from_c) else {
                return;
            };
            match op {
                RelationOp::Lt if decl_ref(operand(lhs)).is_some_and(|(id, _, _)| id == cnt_id) => {
                    if let Some((b_id, _, _)) = decl_ref(operand(rhs)) {
                        bound_id = Some(b_id.to_owned());
                    } else {
                        return;
                    }
                }
                RelationOp::Gt if decl_ref(operand(rhs)).is_some_and(|(id, _, _)| id == cnt_id) => {
                    if let Some((b_id, _, _)) = decl_ref(operand(lhs)) {
                        bound_id = Some(b_id.to_owned());
                    } else {
                        return;
                    }
                }
                RelationOp::Eq => {
                    let eq_pair = if let (Some((var_id, _, _)), Some(c)) = (
                        decl_ref(operand(lhs)),
                        signed_int_literal(rhs).or_else(|| is_null_expr(rhs).then_some(0)),
                    ) {
                        Some((var_id.to_owned(), c))
                    } else if let (Some((var_id, _, _)), Some(c)) = (
                        decl_ref(operand(rhs)),
                        signed_int_literal(lhs).or_else(|| is_null_expr(lhs).then_some(0)),
                    ) {
                        Some((var_id.to_owned(), c))
                    } else {
                        None
                    };
                    let Some(pair) = eq_pair else {
                        return;
                    };
                    if status_guard.is_some() {
                        return;
                    }
                    status_guard = Some(pair);
                }
                _ => return,
            }
        }
        let Some(bound_id) = bound_id else {
            return;
        };
        let orig_lt_bound = (orig_id.to_owned(), bound_id);
        let orig_lt_cnt = (orig_id.to_owned(), cnt_id.to_owned());
        match status_guard {
            None => {
                if pre.strict_lt.contains(&orig_lt_bound) {
                    state.strict_lt.insert(orig_lt_cnt);
                }
            }
            Some((ref st_var, st_val)) => {
                let st_exact = pre.refinements.get(st_var).is_some_and(|r| {
                    r.lo == Some(i128::from(st_val)) && r.hi == Some(i128::from(st_val))
                });
                if st_exact && pre.strict_lt.contains(&orig_lt_bound) {
                    state.strict_lt.insert(orig_lt_cnt);
                } else if pre
                    .guarded_strict_lt
                    .get(&(st_var.clone(), st_val))
                    .is_some_and(|pairs| pairs.contains(&orig_lt_bound))
                {
                    state
                        .guarded_strict_lt
                        .entry((st_var.clone(), st_val))
                        .or_default()
                        .insert(orig_lt_cnt);
                }
            }
        }
    }

    /// If a `for` loop has the cleanup form `for (; cnt > orig; ...)` (or
    /// `orig < cnt`), discharge any escaped handle whose entry `active_strict_lt`
    /// proves `(orig, cnt)` and whose body unlinks/nulls the handle.
    fn discharge_escaped_in_cleanup_loop(
        &self,
        condition: &Value,
        body: &Value,
        pre: &State,
        state: &mut State,
    ) {
        if state.escaped_owned.is_empty() {
            return;
        }
        let cond = strip(condition);
        if kind(cond) != "BinaryOperator" {
            return;
        }
        let [lhs, rhs] = crate::typed_c_ast::children(cond) else {
            return;
        };
        let pair = match cond["opcode"].as_str() {
            Some(">") => match (decl_ref(operand(lhs)), decl_ref(operand(rhs))) {
                (Some((cnt, _, _)), Some((orig, _, _))) => Some((orig.to_owned(), cnt.to_owned())),
                _ => None,
            },
            Some("<") => match (decl_ref(operand(lhs)), decl_ref(operand(rhs))) {
                (Some((orig, _, _)), Some((cnt, _, _))) => Some((orig.to_owned(), cnt.to_owned())),
                _ => None,
            },
            _ => None,
        };
        let Some(needed_lt) = pair else {
            return;
        };
        state.escaped_owned.retain(|var_id, escaped| {
            let entry_proves_lt = pre
                .escaped_owned
                .get(var_id)
                .is_some_and(|e| e.active_strict_lt.contains(&needed_lt));
            !(entry_proves_lt && body_unlinks_and_nulls_handle(body, var_id, &escaped.holder_field))
        });
    }

    fn drop_loop_written_statuses(&self, parts: &[Value], state: &mut State) {
        let mut assigned = BTreeSet::new();
        for part in parts {
            loop_carried_assigned_ids(part, &mut assigned);
        }
        state
            .statuses
            .retain(|id, _| crate::status_witness::survives_loop_entry(assigned.contains(id)));
        for id in &assigned {
            state.fresh_owned_ptrs.remove(id);
        }
        state.guarded_init.retain(|conj, _| {
            conj.iter().all(|(key, _)| {
                crate::status_witness::survives_loop_entry(assigned.contains(&key.base_id))
            })
        });
        state.guarded_statuses.retain(|conj, gmap| {
            gmap.retain(|id, _| crate::status_witness::survives_loop_entry(assigned.contains(id)));
            !gmap.is_empty()
                && conj.iter().all(|(key, _)| {
                    crate::status_witness::survives_loop_entry(assigned.contains(&key.base_id))
                })
        });
        if parts.iter().any(|p| may_write_memory(p, &self.witnesses)) {
            let pre_loop_address_taken = state.address_taken_so_far.clone();
            let pre_loop_fresh_owned = state.fresh_owned_ptrs.clone();
            state.guarded_init.retain(|conj, _| {
                conj.iter().all(|(key, _)| {
                    !key.through_pointer
                        || self.loop_preserves_pointer_guard(
                            parts,
                            key,
                            &pre_loop_address_taken,
                            &pre_loop_fresh_owned,
                        )
                })
            });
            state.guarded_statuses.retain(|conj, _| {
                conj.iter().all(|(key, _)| {
                    !key.through_pointer
                        || self.loop_preserves_pointer_guard(
                            parts,
                            key,
                            &pre_loop_address_taken,
                            &pre_loop_fresh_owned,
                        )
                })
            });
            let taken = &state.address_taken_so_far;
            state
                .known_bool
                .retain(|key, _| !taken.contains(&key.base_id));
            state.pending_const_outs.clear();
            state.possible_values.retain(|id, _| !taken.contains(id));
        }
        state
            .known_bool
            .retain(|key, _| !assigned.contains(&key.base_id));
        state.pending_const_outs.clear();
        state.possible_values.retain(|id, _| !assigned.contains(id));
        for id in &assigned {
            if !self.witnesses.contains(id) {
                state.address_taken_so_far.insert(id.clone());
            }
        }
        state.nul_terminated_max.clear();
        state
            .pending_in_bounds
            .retain(|ptr, base| !assigned.contains(ptr) && !assigned.contains(base));
        state
            .in_bounds_ptrs
            .retain(|(ptr, base)| !assigned.contains(ptr) && !assigned.contains(base));
        state
            .ptr_array_aliases
            .retain(|ptr, _| !assigned.contains(ptr));
        for id in &assigned {
            let member_prefix = format!("member:{id}.");
            state
                .refinements
                .retain(|k, _| !k.starts_with(&member_prefix));
            if let Some(r) = state.refinements.get_mut(id) {
                // Loop body may execute arbitrarily many times; drop upper bound
                // and keep lower bound only if the variable is unsigned (zero) or
                // monotonically incremented in the loop.
                r.hi = None;
                r.symbolic_lt.clear();
                r.lo =
                    r.lo.filter(|_| only_incremented_in(parts, id))
                        .and_then(|lo| self.int_types.get(id)?.lower_after_increments(lo))
                        .or_else(|| self.unsigned_locals.contains(id).then_some(0));
            }
        }
    }

    /// Whether an assignment to the variable `id` leaves the member `key`
    /// reads alone, as [`State::invalidate_pointer_guards_except_formals`]
    /// decides it outside a loop: no pointer reaches a witness, and a formal
    /// parameter the body never assigns cannot point at a local.
    fn write_preserves_guard(&self, id: &str, key: &GuardKey) -> bool {
        id != key.base_id
            && self.local_types.contains_key(id)
            && (self.witnesses.contains(id)
                || key.single_arrow_struct_path && self.formal_params.contains(&key.base_id))
    }

    /// True when every memory-writing operation in `parts` is either a named
    /// write [`Self::write_preserves_guard`] admits or a contracted call that
    /// preserves `key`.
    fn loop_preserves_pointer_guard(
        &self,
        parts: &[Value],
        key: &GuardKey,
        pre_loop_address_taken: &BTreeSet<String>,
        pre_loop_fresh_owned: &BTreeSet<String>,
    ) -> bool {
        fn walk(
            review: &Review<'_>,
            node: &Value,
            key: &GuardKey,
            pre_loop_address_taken: &BTreeSet<String>,
            pre_loop_fresh_owned: &BTreeSet<String>,
        ) -> bool {
            match kind(node) {
                "AtomicExpr" | "GCCAsmStmt" | "MSAsmStmt" | "AsmStmt" => return false,
                _ if writes_operand(node) => {
                    if !kids(node)
                        .next()
                        .and_then(|left| decl_ref(strip(left)))
                        .is_some_and(|(id, _, _)| review.write_preserves_guard(id, key))
                    {
                        return false;
                    }
                }
                "CallExpr" => {
                    let children = crate::typed_c_ast::children(node);
                    let callee = callee_name(node);
                    let args = children.get(1..).unwrap_or(&[]);
                    let contracts =
                        review.callee_contracts_for_field_invariance(callee.as_deref(), args.len());
                    if !review.pointer_guard_preserved_by_call(
                        callee.as_deref(),
                        key,
                        &contracts,
                        args,
                        pre_loop_address_taken,
                        pre_loop_fresh_owned,
                    ) {
                        return false;
                    }
                }
                _ => {}
            }
            crate::typed_c_ast::children(node).iter().all(|child| {
                walk(
                    review,
                    child,
                    key,
                    pre_loop_address_taken,
                    pre_loop_fresh_owned,
                )
            })
        }
        parts.iter().all(|part| {
            walk(
                self,
                part,
                key,
                pre_loop_address_taken,
                pre_loop_fresh_owned,
            )
        })
    }

    fn callee_contracts_for_field_invariance(
        &self,
        callee: Option<&str>,
        arg_count: usize,
    ) -> Vec<&qcore_schemas::contract::ResourceFunctionContract> {
        let Some(name) = callee else {
            return Vec::new();
        };
        let is_variadic = self.variadic_tails.contains(name);
        let arity_ok = |c: &qcore_schemas::contract::ResourceFunctionContract| {
            if is_variadic {
                arg_count >= c.parameters.len()
            } else {
                arg_count == c.parameters.len()
            }
        };
        if let Some(relational) = self.contracts.relational_contract(name) {
            if relational.withdrawn.is_none()
                && !relational.classes.is_empty()
                && relational.classes.iter().all(|ec| arity_ok(&ec.contract))
            {
                return relational.classes.iter().map(|ec| &ec.contract).collect();
            }
            return Vec::new();
        }
        if let Some(c) = self.contracts.functions().get(name) {
            return if arity_ok(c) { vec![c] } else { Vec::new() };
        }
        if let Some(retaining) = self
            .contracts
            .retaining_contract(name)
            .filter(|r| !r.references_withdrawn)
        {
            return if arity_ok(&retaining.contract) {
                vec![&retaining.contract]
            } else {
                Vec::new()
            };
        }
        Vec::new()
    }

    fn pointer_guard_preserved_by_call(
        &self,
        callee: Option<&str>,
        key: &GuardKey,
        callee_contracts: &[&qcore_schemas::contract::ResourceFunctionContract],
        args: &[Value],
        pre_call_address_taken: &BTreeSet<String>,
        pre_call_fresh_owned: &BTreeSet<String>,
    ) -> bool {
        use qcore_contract::field_invariance::{
            BaseAliasStatus, CalleeContractStatus, FieldPathRelation, InterveningStep,
            InvarianceDecision, classify_path_relation, contract_covers_field, decide_step,
        };

        if !key.single_arrow_struct_path {
            return false;
        }
        let guarded_path = key.struct_field_path();
        if guarded_path.is_empty() {
            return false;
        }
        // A body of this unit that writes only through its parameters is held
        // to its arguments below, as a contract is. What it reaches through
        // another pointer must differ from the guarded object in type.
        let writes_only_params = || {
            let summary = self.intra_tu_writes.get(callee?)?;
            let arity_matches = if summary.variadic {
                args.len() >= summary.arity
            } else {
                args.len() == summary.arity
            };
            let base_type = self.decl_desugared_types.get(&key.base_id)?;
            let reached = &summary.writes_only_params.as_ref()?.reached;
            (arity_matches
                && reached
                    .iter()
                    .all(|ty| self.pointees_differ_in_type(base_type, ty)))
            .then_some(())
        };
        if callee_contracts.is_empty() && writes_only_params().is_none() {
            return decide_step(InterveningStep::Call {
                alias_status: BaseAliasStatus::Disjoint,
                contract_status: CalleeContractStatus::Uncontracted,
            }) == InvarianceDecision::Preserve;
        }

        let snprintf_readonly_varargs = callee == Some("snprintf")
            && !self.defined.contains("snprintf")
            && args
                .get(2)
                .is_some_and(printf_format_literal_has_no_percent_n);
        let mut base_positions: Vec<usize> = Vec::new();
        let mut has_possible_alias = false;
        for (i, arg) in args.iter().enumerate() {
            // C11 §7.21.6.5: `snprintf(dst, n, fmt, ...)` with a literal format
            // string containing only read-only conversion specifiers (no `%n`)
            // never writes through variadic arguments `args[3..]` (e.g. `(void *) src`
            // for `%p` in `flb_storage_quarantine_chunk`).
            if snprintf_readonly_varargs && i >= 3 {
                continue;
            }
            if let Some((id, _, _)) = decl_ref(operand(arg))
                && id == key.base_id
            {
                base_positions.push(i);
                continue;
            }
            if !self.arg_provably_disjoint_from_guarded_base(
                arg,
                &key.base_id,
                pre_call_address_taken,
                pre_call_fresh_owned,
            ) {
                has_possible_alias = true;
            }
        }

        let (alias_status, contract_status) = if has_possible_alias {
            (
                BaseAliasStatus::PossibleAlias,
                CalleeContractStatus::ContractedNoFieldClause,
            )
        } else if base_positions.is_empty() {
            (
                BaseAliasStatus::Disjoint,
                CalleeContractStatus::ContractedNoFieldClause,
            )
        } else {
            let mut best_rel: Option<FieldPathRelation> = None;
            let mut all_covered = true;
            for c in callee_contracts {
                for &pos in &base_positions {
                    let covering_rel = c
                        .field_unchanged
                        .iter()
                        .filter(|eff| eff.param_index == pos)
                        .map(|eff| classify_path_relation(&eff.field_path, guarded_path, false))
                        .find(|&rel| contract_covers_field(rel));
                    match covering_rel {
                        Some(rel) => {
                            best_rel = Some(best_rel.unwrap_or(rel));
                        }
                        None => {
                            all_covered = false;
                            break;
                        }
                    }
                }
                if !all_covered {
                    break;
                }
            }
            let status = if all_covered {
                CalleeContractStatus::FieldUnchanged(
                    best_rel.unwrap_or(FieldPathRelation::DisjointSibling),
                )
            } else {
                CalleeContractStatus::ContractedNoFieldClause
            };
            (BaseAliasStatus::PassedAsArg, status)
        };

        decide_step(InterveningStep::Call {
            alias_status,
            contract_status,
        }) == InvarianceDecision::Preserve
    }

    /// True when `local_id` is a standalone automatic stack variable (scalar,
    /// pointer, or unrelated struct) whose storage cannot be or contain the
    /// `struct T` object pointed to by `base_id`. Even if `&local_id` was
    /// taken in an earlier loop iteration, `&local_id` still addresses only
    /// `local_id`'s own stack slot and cannot alias `base_id->field`.
    fn local_object_cannot_contain_guarded_struct(&self, local_id: &str, base_id: &str) -> bool {
        use qcore_contract::distinct_type_disjointness::{
            PointeeKind, TypeRelation, classify_c_pointer_pointee,
        };
        let Some(base_ty) = self.decl_desugared_types.get(base_id) else {
            return false;
        };
        let resolved_base = resolve_pointer_type_with_typedefs(base_ty, self.typedefs);
        let base_cls = classify_c_pointer_pointee(&resolved_base);
        let (PointeeKind::NamedStruct, Some(base_tag)) = (base_cls.kind, base_cls.tag) else {
            return false;
        };
        let Some(local_ty) = self.decl_desugared_types.get(local_id) else {
            return false;
        };
        let resolved_local = resolve_pointer_type_with_typedefs(local_ty, self.typedefs);
        let trimmed = resolved_local.trim();
        // A standalone pointer (`char *`, `void *`) or scalar (`size_t`, `int`,
        // `long`) automatic variable on the stack cannot contain a `struct T`.
        // Any other name may be a typedef of an unnamed structure or union,
        // which Clang prints without either word.
        if trimmed.contains('*') || is_builtin_scalar_type(trimmed) {
            return true;
        }
        // A standalone `struct S` automatic variable can only contain `struct T`
        // if `S == T` or `S` transitively embeds `T`.
        let local_ptr_ty = format!("{trimmed} *");
        let local_cls = classify_c_pointer_pointee(&local_ptr_ty);
        if let (PointeeKind::NamedStruct, Some(local_tag)) = (local_cls.kind, local_cls.tag) {
            return matches!(
                self.struct_embeddings
                    .struct_relation(&base_tag, &local_tag),
                TypeRelation::DistinctUnrelated | TypeRelation::LeftEmbedsRight
            );
        }
        false
    }

    fn arg_provably_disjoint_from_guarded_base(
        &self,
        arg: &Value,
        base_id: &str,
        pre_call_address_taken: &BTreeSet<String>,
        pre_call_fresh_owned: &BTreeSet<String>,
    ) -> bool {
        if is_scalar_non_pointer_arg(arg) || is_null_expr(arg) {
            return true;
        }
        let inner = operand(arg);
        if kind(inner) == "StringLiteral" {
            return true;
        }
        // A freshly allocated heap object returned by a `resource_return_owned`
        // callee inside this function cannot alias a pre-existing formal parameter.
        if let Some((id, _, _)) = decl_ref(inner)
            && id != base_id
            && pre_call_fresh_owned.contains(id)
            && self.formal_params.contains(base_id)
        {
            return true;
        }
        let ty = arg["type"]["desugaredQualType"]
            .as_str()
            .or_else(|| arg["type"]["qualType"].as_str())
            .unwrap_or("");
        if is_depth_one_const_pointer_type(ty) {
            return true;
        }
        let local_id = address_actual(arg).or_else(|| {
            decl_ref(inner)
                .map(|(id, _, _)| id)
                .filter(|id| self.arrays.contains(*id))
        });
        if let Some(id) = local_id
            && id != base_id
            && self.local_types.contains_key(id)
            && (self.formal_params.contains(base_id)
                || !pre_call_address_taken.contains(id)
                || self.local_object_cannot_contain_guarded_struct(id, base_id))
        {
            return true;
        }
        // Card X1 (U17, Rule 11rb): C11 §6.5(7) strict-aliasing distinct-struct-type
        // disjointness. Require both the argument expression's type and its
        // cast-stripped operand type to be provably disjoint from the guarded
        // base pointer's declared type so C-style casts from `void *`/`char *`
        // or the same struct type cannot spoof disjointness.
        if let Some(base_ty) = self.decl_desugared_types.get(base_id) {
            let inner_ty = inner["type"]["desugaredQualType"]
                .as_str()
                .or_else(|| inner["type"]["qualType"].as_str())
                .unwrap_or("");
            if self.pointees_differ_in_type(base_ty, ty)
                && self.pointees_differ_in_type(base_ty, inner_ty)
            {
                return true;
            }
        }
        false
    }

    /// Whether pointers of the two types cannot reach one object
    /// (C11 §6.5p7): distinct structures, neither embedding the other.
    fn pointees_differ_in_type(&self, left: &str, right: &str) -> bool {
        let left = resolve_pointer_type_with_typedefs(left, self.typedefs);
        let right = resolve_pointer_type_with_typedefs(right, self.typedefs);
        self.struct_embeddings.decide_c_pointer_pair(&left, &right)
            == qcore_contract::distinct_type_disjointness::AliasDecision::Disjoint
    }

    fn apply_guard_atom(key: GuardKey, effective: bool, state: &mut State) {
        let atom = (key, effective);
        let mut discharged: Vec<String> = Vec::new();
        let mut reduced: Vec<(GuardConj, BTreeSet<String>)> = Vec::new();
        for (conj, vars) in &state.guarded_init {
            if conj.contains(&atom) {
                let rem: GuardConj = conj.iter().filter(|a| *a != &atom).cloned().collect();
                if rem.is_empty() {
                    discharged.extend(vars.iter().filter(|v| !v.is_empty()).cloned());
                } else {
                    let clean_vars: BTreeSet<String> =
                        vars.iter().filter(|v| !v.is_empty()).cloned().collect();
                    if !clean_vars.is_empty() {
                        reduced.push((rem, clean_vars));
                    }
                }
            }
        }
        for id in discharged {
            state.missing.remove(&id);
        }
        for (rem, vars) in reduced {
            state.guarded_init.entry(rem).or_default().extend(vars);
        }
    }

    /// Greatest-fixed-point verification of inductive loop invariants
    /// `I(s, K, v) := (s != K) ==> initialized(v)` for a `ForStmt` whose entry
    /// satisfies `s == K` (base case holds vacuously).
    fn verify_for_sentinel_invariants(
        &mut self,
        condition_variable: &Value,
        condition: &Value,
        increment: &Value,
        body: &Value,
        base_state: &State,
        mut current: BTreeSet<(String, i64, String)>,
    ) -> BTreeSet<(String, i64, String)> {
        let saved_observations = self.observations.clone();
        let saved_writes = self.writes.clone();
        let saved_verdicts = self.write_verdicts.clone();
        let saved_gotos = self.goto_targets.clone();
        let saved_break = self.break_exit.clone();
        let saved_continue = self.continue_exit.clone();

        let mut verified = BTreeSet::new();
        for _ in 0..4 {
            let mut trial = base_state.clone();
            install_sentinel_invariants(&mut trial, &current);
            self.walk(condition_variable, &mut trial);
            self.walk(condition, &mut trial);
            let entry = trial.clone();
            let saved = self.enter_loop();
            let mut after_increment = entry.clone();
            self.walk(increment, &mut after_increment);
            trial.join(after_increment);
            self.on_edge(condition, true, &mut trial);
            self.walk(body, &mut trial);
            let _break_exit = self.leave_loop(LoopKind::For, saved, &mut trial);
            self.walk(increment, &mut trial);

            let next: BTreeSet<(String, i64, String)> = current
                .iter()
                .filter(|(s_id, k, v_id)| {
                    if trial.returned || !trial.missing.contains_key(v_id) {
                        return true;
                    }
                    let k128 = i128::from(*k);
                    if trial
                        .refinements
                        .get(s_id)
                        .is_some_and(|r| r.lo == Some(k128) && r.hi == Some(k128))
                    {
                        return true;
                    }
                    let ne_k = ReturnRelation::new(RelationOp::Ne, *k);
                    trial.statuses.get(s_id).is_some_and(|st| {
                        st.written
                            .iter()
                            .any(|(wv, wrel)| wv == v_id && ne_k.implies(*wrel))
                    })
                })
                .cloned()
                .collect();

            if next.is_empty() {
                break;
            }
            if next == current {
                verified = current;
                break;
            }
            current = next;
        }

        self.observations = saved_observations;
        self.writes = saved_writes;
        self.write_verdicts = saved_verdicts;
        self.goto_targets = saved_gotos;
        self.break_exit = saved_break;
        self.continue_exit = saved_continue;
        verified
    }

    /// Greatest-fixed-point verification of inductive loop invariants
    /// `I(s, K, v) := (s != K) ==> initialized(v)` for a `WhileStmt` whose entry
    /// satisfies `s == K` (base case holds vacuously).
    fn verify_while_sentinel_invariants(
        &mut self,
        condition: &Value,
        body: &Value,
        base_state: &State,
        mut current: BTreeSet<(String, i64, String)>,
    ) -> BTreeSet<(String, i64, String)> {
        let saved_observations = self.observations.clone();
        let saved_writes = self.writes.clone();
        let saved_verdicts = self.write_verdicts.clone();
        let saved_gotos = self.goto_targets.clone();
        let saved_break = self.break_exit.clone();
        let saved_continue = self.continue_exit.clone();

        let mut verified = BTreeSet::new();
        for _ in 0..4 {
            let mut trial = base_state.clone();
            install_sentinel_invariants(&mut trial, &current);
            self.walk(condition, &mut trial);
            let saved = self.enter_loop();
            self.on_edge(condition, true, &mut trial);
            self.walk(body, &mut trial);
            let _break_exit = self.leave_loop(LoopKind::While, saved, &mut trial);

            let next: BTreeSet<(String, i64, String)> = current
                .iter()
                .filter(|(s_id, k, v_id)| {
                    if trial.returned || !trial.missing.contains_key(v_id) {
                        return true;
                    }
                    let k128 = i128::from(*k);
                    if trial
                        .refinements
                        .get(s_id)
                        .is_some_and(|r| r.lo == Some(k128) && r.hi == Some(k128))
                    {
                        return true;
                    }
                    let ne_k = ReturnRelation::new(RelationOp::Ne, *k);
                    trial.statuses.get(s_id).is_some_and(|st| {
                        st.written
                            .iter()
                            .any(|(wv, wrel)| wv == v_id && ne_k.implies(*wrel))
                    })
                })
                .cloned()
                .collect();

            if next.is_empty() {
                break;
            }
            if next == current {
                verified = current;
                break;
            }
            current = next;
        }

        self.observations = saved_observations;
        self.writes = saved_writes;
        self.write_verdicts = saved_verdicts;
        self.goto_targets = saved_gotos;
        self.break_exit = saved_break;
        self.continue_exit = saved_continue;
        verified
    }

    /// Recognize a `while (1)` full-object byte-accumulation read loop:
    /// ```c
    /// received = 0;
    /// while (1) {
    ///     bytes = read(fd, (char *)&target + received, sizeof(target) - received);
    ///     if (bytes <= 0) { ... continue/break/return; }
    ///     received += bytes;
    ///     if (received != sizeof(target)) { continue; }
    ///     received = 0; // or exits
    ///     ... use(target) ...
    /// }
    /// ```
    /// Returns `(discharge_after_stmt_idx, target_id)` when every byte
    /// `[0, sizeof(target))` is provably written before statements after
    /// `discharge_after_stmt_idx` execute.
    fn detect_byte_accum_init(
        &self,
        body: &Value,
        pre_refs: &BTreeMap<String, IndexRefinement>,
        missing: &BTreeMap<String, String>,
    ) -> Option<(usize, String)> {
        if kind(body) != "CompoundStmt"
            || contains_goto_or_label(body)
            || contains_switch_label(body)
        {
            return None;
        }
        let stmts = crate::typed_c_ast::children(body);
        if stmts.len() < 4 {
            return None;
        }
        for i0 in 0..=stmts.len() - 4 {
            let s0 = strip(&stmts[i0]);
            if kind(s0) != "BinaryOperator" || s0["opcode"] != "=" {
                continue;
            }
            let [lhs0, rhs0] = crate::typed_c_ast::children(s0) else {
                continue;
            };
            let Some((bytes_id, _, _)) = decl_ref(strip(lhs0)) else {
                continue;
            };
            if !self.witnesses.contains(bytes_id) {
                continue;
            }
            let call = operand(rhs0);
            if kind(call) != "CallExpr" {
                continue;
            }
            let Some(callee) = self.library_callee(call) else {
                continue;
            };
            if !matches!(callee.as_str(), "read" | "flb_pipe_r" | "recv") {
                continue;
            }
            let args = &crate::typed_c_ast::children(call)[1..];
            if args.len() < 3 {
                continue;
            }
            let Some((target_id, recv_id)) = byte_ptr_plus_offset(&args[1]) else {
                continue;
            };
            if !missing.contains_key(target_id) || !self.witnesses.contains(recv_id) {
                continue;
            }
            // `received` must start at exact 0 before the loop.
            if !pre_refs
                .get(recv_id)
                .is_some_and(|r| r.lo == Some(0) && r.hi == Some(0))
            {
                continue;
            }
            let target_ty = self.local_types.get(target_id).map(String::as_str);
            if !sizeof_minus_var(&args[2], target_id, target_ty, recv_id) {
                continue;
            }
            // No writes to `received` before `i0`.
            let mut pre_written = BTreeSet::new();
            for s in &stmts[..i0] {
                assigned_ids(s, &mut pre_written);
            }
            if pre_written.contains(recv_id) {
                continue;
            }
            // `i1`: `if (bytes <= 0)` / `if (bytes < 1)` whose then-branch never falls through.
            let s1 = strip(&stmts[i0 + 1]);
            if kind(s1) != "IfStmt" {
                continue;
            }
            let s1_kids = crate::typed_c_ast::children(s1);
            if s1_kids.len() != 2
                || !is_var_le_zero_or_lt_one(&s1_kids[0], bytes_id)
                || !stmt_never_falls_through(&s1_kids[1])
            {
                continue;
            }
            // `i2`: `received += bytes` (or `received = received + bytes`).
            if !is_var_add_assign(&stmts[i0 + 2], recv_id, bytes_id) {
                continue;
            }
            // `i3`: `if (received != sizeof(target))` / `if (received < sizeof(target))`
            // whose then-branch never falls through.
            let s3 = strip(&stmts[i0 + 3]);
            if kind(s3) != "IfStmt" {
                continue;
            }
            let s3_kids = crate::typed_c_ast::children(s3);
            if s3_kids.len() != 2
                || !is_var_ne_or_lt_sizeof(&s3_kids[0], recv_id, target_id, target_ty)
                || !stmt_never_falls_through(&s3_kids[1])
            {
                continue;
            }
            // After `i3`, either the loop resets `received = 0` immediately with no
            // later writes to `received`, or every path after `i3` exits the loop.
            let tail = &stmts[i0 + 4..];
            let tail_resets = tail.first().is_some_and(|s| is_var_zero_assign(s, recv_id)) && {
                let mut later_written = BTreeSet::new();
                for s in &tail[1..] {
                    assigned_ids(s, &mut later_written);
                }
                !later_written.contains(recv_id)
            };
            let tail_exits = tail.iter().any(stmt_unconditionally_exits_loop);
            if !tail_resets && !tail_exits {
                continue;
            }
            return Some((i0 + 3, target_id.to_owned()));
        }
        None
    }

    /// Sound upper bound on iterations of `while (q != 0)` / `while (q > 0)`
    /// when `q` is a protected integer local of known bit width `W <= 64`
    /// unconditionally divided by constant `R >= 2` (both signed and unsigned,
    /// since C11 §6.5.5 integer division truncates toward zero) or right-shifted
    /// by `1 <= S < W` (unsigned only) once per iteration with no other writes
    /// and no `continue`/`goto`/labels in `body`.
    fn radix_division_loop_bound(&self, condition: &Value, body: &Value) -> Option<u32> {
        let q_id = extract_nonzero_var_condition(condition)?;
        if !self.witnesses.contains(q_id) {
            return None;
        }
        let (width_bits, is_signed) = if let Some(&bits) = self.unsigned_bit_widths.get(q_id) {
            (bits, false)
        } else if let Some(&bits) = self.signed_bit_widths.get(q_id) {
            (bits, true)
        } else {
            return None;
        };
        if contains_continue_goto_or_label(body) || kind(body) != "CompoundStmt" {
            return None;
        }
        if count_writes_to_var(body, q_id) != 1 {
            return None;
        }
        for stmt in crate::typed_c_ast::children(body) {
            if let Some(iters) =
                self.extract_unconditional_radix_step(stmt, q_id, width_bits, is_signed)
            {
                return Some(iters);
            }
        }
        None
    }

    fn extract_unconditional_radix_step(
        &self,
        stmt: &Value,
        q_id: &str,
        width_bits: u32,
        is_signed: bool,
    ) -> Option<u32> {
        let div_iters = |r: u128| {
            if is_signed {
                max_signed_radix_div_iters(width_bits, r)
            } else {
                max_radix_div_iters(width_bits, r)
            }
        };
        let s = strip(stmt);
        if kind(s) == "CompoundAssignOperator"
            && let [left, right] = crate::typed_c_ast::children(s)
            && decl_ref(strip(left)).is_some_and(|(id, _, _)| id == q_id)
            && IntType::of_spelling(&qual(left))
                .zip(IntType::of_spelling(&spelled(&s["computeLHSType"])))
                .is_some_and(|(own, computed)| own.embeds(computed))
        {
            match s["opcode"].as_str() {
                Some("/=") => {
                    let r = self
                        .eval_refinement_bound(right)
                        .or_else(|| eval_const_int_expr(right))?;
                    if r >= 2 {
                        return div_iters(r as u128);
                    }
                }
                Some(">>=") if !is_signed => {
                    let shift = self
                        .eval_refinement_bound(right)
                        .or_else(|| eval_const_int_expr(right))?;
                    if shift >= 1 && shift < i128::from(width_bits) {
                        return Some(width_bits.div_ceil(shift as u32));
                    }
                }
                _ => {}
            }
        }
        if kind(s) == "BinaryOperator"
            && s["opcode"] == "="
            && let [left, right] = crate::typed_c_ast::children(s)
            && decl_ref(strip(left)).is_some_and(|(id, _, _)| id == q_id)
        {
            // Only the conversion to `q`'s own type may follow the step, and
            // only a value-keeping one may precede it.
            let mut rhs = strip(right);
            while kind(rhs) == "ImplicitCastExpr"
                && let Some(inner) = kids(rhs).next()
            {
                rhs = strip(inner);
            }
            if kind(rhs) == "BinaryOperator"
                && let [rl, rr] = crate::typed_c_ast::children(rhs)
                && guard_operand(rl, GuardRead::Value)
                    .and_then(decl_ref)
                    .is_some_and(|(id, _, _)| id == q_id)
            {
                match rhs["opcode"].as_str() {
                    Some("/") => {
                        let r = self
                            .eval_refinement_bound(rr)
                            .or_else(|| eval_const_int_expr(rr))?;
                        if r >= 2 {
                            return div_iters(r as u128);
                        }
                    }
                    Some(">>") if !is_signed => {
                        let shift = self
                            .eval_refinement_bound(rr)
                            .or_else(|| eval_const_int_expr(rr))?;
                        if shift >= 1 && shift < i128::from(width_bits) {
                            return Some(width_bits.div_ceil(shift as u32));
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }

    fn call_outputs(&self, node: &Value, state: &State) -> Option<CallStatus> {
        let mut node = strip(node);
        let mut narrowed_bounds: Option<(i64, i64)> = None;
        loop {
            if kind(node) == "GenericSelectionExpr" {
                node = strip(crate::generic_association::selected(node)?);
                continue;
            }
            if kind(node) == "ImplicitCastExpr" && node["castKind"] == "IntegralCast" {
                let inner = strip(kids(node).next()?);
                // `_Bool` (`{0, 1}`) widening to any integer type is strictly
                // value-preserving, so all return relations (`!= 0`, `== 0`, ...)
                // remain exact. Any other integer conversion (C11 §6.3.1.3p1)
                // is value-preserving on every constant representable by the
                // destination type, so `narrow(v) != k` implies `v != k` iff
                // `k` lies in the destination type's representable range `[lo, hi]`.
                if !matches!(normalize_c_type(&qual(inner)), "_Bool" | "bool") {
                    let dst_bounds = int_type_bounds(IntType::of_spelling(&qual(node))?)?;
                    narrowed_bounds = Some(match narrowed_bounds {
                        None => dst_bounds,
                        Some((lo, hi)) => (lo.max(dst_bounds.0), hi.min(dst_bounds.1)),
                    });
                }
                node = inner;
                continue;
            }
            if matches!(kind(node), "CStyleCastExpr" | "ImplicitCastExpr")
                && matches!(node["castKind"].as_str(), Some("BitCast" | "NoOp"))
                && qual(node).contains('*')
            {
                let inner = strip(kids(node).next()?);
                if qual(inner).contains('*') {
                    // Pointer-to-pointer cast (e.g. `(char *) const_void_fn(...)`)
                    // preserves NULL / non-NULL identity (C11 §6.3.2.3).
                    node = inner;
                    continue;
                }
            }
            break;
        }
        if kind(node) != "CallExpr" {
            return None;
        }
        let name = callee_name(node)?;
        // Card UNINIT-ARG-RELATIONAL-CONTRACT-NOT-APPLIED / C06.4: a
        // declaration refuted by its own body in phase 1 must fail closed at
        // every call site in phase 2.
        if self.contracts.refuted_by_body().contains_key(&name) {
            return None;
        }
        let arguments = &crate::typed_c_ast::children(node)[1..];
        let relational = self.contracts.relational_contract(&name);
        if let Some(relational) = relational
            && (relational.withdrawn.is_some()
                || relational
                    .classes
                    .iter()
                    .any(|class| class.contract.parameters.len() != arguments.len()))
        {
            return None;
        }
        // Card OUT-PARAM-ON-RETURN-INIT (rule 123) and
        // RETURN-CORRELATED-WRITE-BYTE-COUNT and
        // RETURN-CORRELATED-WRITE-BODY-CHECK: a return-correlated write counts
        // only while its declaration stands at this arity (and, in a defining
        // unit, is confirmed against its own body), at an actual that is
        // exactly `&x`, and — for the counted form `resource_written(buf, count)` —
        // only when the `count` actual equals `sizeof(x)` (or `sizeof(T)` for `x`'s type).
        let mut written = effective_written_on_return(
            self.contracts,
            self.defined,
            self.confirmed_written_on_return,
            &name,
            arguments.len(),
        )
        .unwrap_or_default()
        .iter()
        .filter_map(|fact| {
            let id = exact_address_actual(arguments.get(fact.parameter)?)?;
            if let Some(count_param) = fact.byte_count_parameter {
                let count_arg = arguments.get(count_param)?;
                if !exact_sizeof_arg(
                    count_arg,
                    id,
                    self.local_types.get(id).map(String::as_str),
                    self.decl_desugared_types.get(id).map(String::as_str),
                ) {
                    return None;
                }
            } else if matches!(name.as_str(), "rd_slice_read" | "rd_slice_peek") {
                // Card UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION: `rd_slice_read`
                // and `rd_slice_peek` write `size` bytes into `dst`; refuse
                // partial writes fail-closed when `size` does not cover
                // `sizeof(*dst)`.
                let size_idx = if name == "rd_slice_read" { 2 } else { 3 };
                let size_arg = arguments.get(size_idx)?;
                let written_ty = self.local_types.get(id).map(String::as_str);
                let desugared_ty = self.decl_desugared_types.get(id).map(String::as_str);
                let covers = exact_sizeof_arg(size_arg, id, written_ty, desugared_ty)
                    || full_object_size_arg(size_arg, id, written_ty)
                    || self.slice_len_covers_object(size_arg, state, written_ty, desugared_ty);
                if !rd_slice_write_covers_object(true, covers, true) {
                    return None;
                }
            }
            Some((id.to_owned(), fact.relation))
        })
        .collect::<Vec<_>>();
        if let Some(retaining) = self
            .contracts
            .retaining_contract(&name)
            .filter(|r| !r.references_withdrawn && r.contract.parameters.len() == arguments.len())
        {
            for derived in &retaining.derived_outs {
                if let Some(rel) = derived.nonnull_on_return
                    && let Some(arg) = arguments.get(derived.slot)
                    && let Some(id) = exact_address_actual(arg)
                {
                    let entry = (id.to_owned(), rel);
                    if !written.contains(&entry) {
                        written.push(entry);
                    }
                }
            }
        }
        if let Some(relational) = relational {
            for class in &relational.classes {
                for (i, arg) in arguments.iter().enumerate() {
                    if out_mode(class.contract.parameters.get(i))
                        && let Some(id) = exact_address_actual(arg)
                    {
                        let entry = (id.to_owned(), class.relation);
                        if !written.contains(&entry) {
                            written.push(entry);
                        }
                    }
                }
            }
        }
        if let Some(dep_contract) = self.callee_depends_on(node) {
            use qcore_contract::depends_on_contract::{DependsOnCondition, DependsOnEffect};
            for clause in &dep_contract.clauses {
                if !clause.producer.is_empty() {
                    continue;
                }
                if let DependsOnEffect::Initialized { param_index, .. } = &clause.effect
                    && let Some(arg) = arguments.get(*param_index)
                    && let Some(id) = exact_address_actual(arg)
                {
                    let rel = match &clause.condition {
                        Some(DependsOnCondition::RetNonNull) => {
                            Some(ReturnRelation::new(RelationOp::Ne, 0))
                        }
                        Some(DependsOnCondition::RetNull) => {
                            Some(ReturnRelation::new(RelationOp::Eq, 0))
                        }
                        Some(DependsOnCondition::RetRelation(r)) => Some(*r),
                        None => None,
                    };
                    if let Some(rel) = rel {
                        let entry = (id.to_owned(), rel);
                        if !written.contains(&entry) {
                            written.push(entry);
                        }
                    }
                }
            }
        }
        let mut possible_returns = None;
        let return_lower_bound = self
            .intra_tu_writes
            .get(&name)
            .filter(|summary| {
                if summary.variadic {
                    arguments.len() >= summary.arity
                } else {
                    arguments.len() == summary.arity
                }
            })
            .and_then(|summary| summary.return_lower_bound);
        if relational.is_none()
            && written.is_empty()
            && let Some(summary) = self.intra_tu_writes.get(&name)
            && (if summary.variadic {
                arguments.len() >= summary.arity
            } else {
                arguments.len() == summary.arity
            })
        {
            for &(param_idx, relation) in &summary.return_correlated_writes {
                if let Some(arg) = arguments.get(param_idx)
                    && let Some(id) = exact_address_actual(arg)
                {
                    written.push((id.to_owned(), relation));
                }
            }
            possible_returns = summary.possible_returns.clone();
        }
        // Close `written` under finite `possible_returns`: if only one value
        // `k` in `possible_returns` fails `rel` (e.g. `possible_returns = {-1, 0}`
        // and `rel = Eq(0)`), then `ret != k` implies `rel`.
        if let Some(returns) = &possible_returns {
            let mut extra_written = Vec::new();
            for (id, rel) in &written {
                let mut failing = returns
                    .iter()
                    .copied()
                    .filter(|&v| !rel.holds(i128::from(v)));
                if let Some(only_fail) = failing.next()
                    && failing.next().is_none()
                {
                    let ne_rel = ReturnRelation::new(RelationOp::Ne, only_fail);
                    let entry = (id.clone(), ne_rel);
                    if !written.contains(&entry) && !extra_written.contains(&entry) {
                        extra_written.push(entry);
                    }
                }
            }
            written.extend(extra_written);
        }
        // Card RETURN-CORRELATED-WRITE-BYTE-COUNT: under an implicit integer
        // conversion to a type representing `[lo, hi]`, only a `!= k` relation
        // whose constant `k` lies in `[lo, hi]` remains sound (`narrow(v) != k`
        // implies `v != k`). `==` and non-representable constants are refused.
        if let Some((lo, hi)) = narrowed_bounds {
            written.retain(|(_, rel)| {
                crate::return_correlated_write::narrowed_fact_admitted(*rel, lo, hi)
            });
            if written.is_empty() {
                return None;
            }
            return Some(CallStatus {
                callee: name,
                relational: false,
                outputs: Vec::new(),
                written,
                possible_returns: None,
                return_lower_bound: None,
                narrowed_bounds: Some((lo, hi)),
                failure_slice_underflow: None,
            });
        }
        if relational.is_none() && written.is_empty() {
            return None;
        }
        let failure_slice_underflow = self.extract_slice_underflow(&name, arguments, state);
        Some(CallStatus {
            callee: name,
            relational: relational.is_some(),
            outputs: if relational.is_some() {
                arguments
                    .iter()
                    .enumerate()
                    .filter_map(|(i, arg)| address_actual(arg).map(|id| (i, id.to_owned())))
                    .collect()
            } else {
                Vec::new()
            },
            written,
            possible_returns,
            return_lower_bound,
            narrowed_bounds: None,
            failure_slice_underflow,
        })
    }

    fn extract_slice_underflow(
        &self,
        callee: &str,
        arguments: &[Value],
        state: &State,
    ) -> Option<(SliceKey, SliceLen)> {
        match (callee, arguments) {
            ("rd_slice_read", [slice_arg, _dst_arg, size_arg]) => {
                let skey = slice_key(slice_arg)?;
                let len = self.positive_slice_len(size_arg, state)?;
                slice_underflow_recorded(true, true, true, true, true).then_some((skey, len))
            }
            ("rd_slice_peek", [slice_arg, offset_arg, _dst_arg, size_arg]) => {
                let skey = slice_key(slice_arg)?;
                let offset = eval_const_int_expr(offset_arg)?;
                let max_half = i128::from(u32::MAX / 2);
                if offset < 0 || offset > max_half {
                    return None;
                }
                let size_len = self.positive_slice_len(size_arg, state)?;
                let combined = combine_offset_slice_len(offset as u64, size_len)?;
                slice_underflow_recorded(true, true, true, true, true).then_some((skey, combined))
            }
            _ => None,
        }
    }

    /// Whether `size_arg` (including an unmutated block-local `size_t __len2 = (size_t)sizeof(v);`
    /// alias tracked in `state.slice_len_aliases`) provably covers the full destination object.
    fn slice_len_covers_object(
        &self,
        size_arg: &Value,
        state: &State,
        written_ty: Option<&str>,
        desugared_ty: Option<&str>,
    ) -> bool {
        match self.positive_slice_len(size_arg, state) {
            Some(SliceLen::Const(n)) => written_ty
                .and_then(fixed_scalar_type_size)
                .or_else(|| desugared_ty.and_then(fixed_scalar_type_size))
                .is_some_and(|expected| n >= expected),
            Some(SliceLen::SizeofType(ty)) => {
                written_ty.is_some_and(|w| normalize_c_type(w) == ty)
                    || desugared_ty.is_some_and(|d| normalize_c_type(d) == ty)
            }
            _ => false,
        }
    }

    fn positive_slice_len(&self, expr: &Value, state: &State) -> Option<SliceLen> {
        if has_effect(expr) {
            return None;
        }
        let mut node = strip(expr);
        loop {
            if matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
                let cast_kind = node["castKind"].as_str()?;
                let inner = strip(kids(node).next()?);
                let lossless = match cast_kind {
                    "NoOp" | "LValueToRValue" => true,
                    "IntegralCast" => is_unsigned_int_type(&qual(node)),
                    _ => false,
                };
                if lossless {
                    node = inner;
                    continue;
                }
                return None;
            }
            break;
        }
        if kind(node) == "UnaryExprOrTypeTraitExpr" && node["name"].as_str() == Some("sizeof") {
            let (written_ty, desugared_ty) = if let Some(inner) = kids(node).next()
                && let Some((id, _, _)) = decl_ref(operand(inner))
            {
                (
                    self.local_types.get(id).map(String::as_str),
                    self.decl_desugared_types.get(id).map(String::as_str),
                )
            } else {
                (
                    node["argType"]["qualType"].as_str(),
                    node["argType"]["desugaredQualType"].as_str(),
                )
            };
            if let Some(n) = written_ty
                .and_then(fixed_scalar_type_size)
                .or_else(|| desugared_ty.and_then(fixed_scalar_type_size))
            {
                return Some(SliceLen::Const(n));
            }
            let canonical = desugared_ty.or(written_ty).map(normalize_c_type)?;
            if !canonical.is_empty() {
                return Some(SliceLen::SizeofType(canonical.to_owned()));
            }
            return None;
        }
        if let Some(n) = eval_const_int_expr(node) {
            let max_half = i128::from(u32::MAX / 2);
            if n >= 1 && n <= max_half {
                return Some(SliceLen::Const(n as u64));
            }
            return None;
        }
        if kind(node) == "BinaryOperator"
            && node["opcode"].as_str() == Some("+")
            && let [lhs, rhs] = crate::typed_c_ast::children(node)
        {
            let max_half = i128::from(u32::MAX / 2);
            if let Some(o) = eval_const_int_expr(lhs)
                && (0..=max_half).contains(&o)
                && let Some(rlen) = self.positive_slice_len(rhs, state)
            {
                return combine_offset_slice_len(o as u64, rlen);
            }
            if let Some(o) = eval_const_int_expr(rhs)
                && (0..=max_half).contains(&o)
                && let Some(llen) = self.positive_slice_len(lhs, state)
            {
                return combine_offset_slice_len(o as u64, llen);
            }
            return None;
        }
        if let Some((id, _, _)) = decl_ref(node) {
            if let Some(aliased) = state.slice_len_aliases.get(id) {
                return Some(aliased.clone());
            }
            if self.witnesses.contains(id)
                && state
                    .refinements
                    .get(id)
                    .is_some_and(|r| r.lo.is_some_and(|lo| lo >= 1))
            {
                return Some(SliceLen::Var(id.to_owned()));
            }
        }
        None
    }

    fn contradicts_slice_underflow(
        &self,
        left: &Value,
        eff_op: RelationOp,
        right: &Value,
        state: &State,
    ) -> bool {
        let (check_slice, check_len_expr, norm_op) = if let Some(sk) = rd_slice_remains_arg(right) {
            (sk, left, eff_op)
        } else if let Some(sk) = rd_slice_remains_arg(left) {
            (sk, right, flip_relation(eff_op))
        } else {
            return false;
        };
        let op_contradicts_gt = matches!(norm_op, RelationOp::Le | RelationOp::Lt | RelationOp::Eq);
        if !op_contradicts_gt {
            return false;
        }
        let Some(check_len) = self.positive_slice_len(check_len_expr, state) else {
            return false;
        };
        state.slice_underflow.iter().any(|(u_slice, u_len)| {
            slice_underflow_contradicts(
                *u_slice == check_slice,
                slice_len_covers(&check_len, u_len),
                op_contradicts_gt,
                true,
            )
        })
    }

    fn record_pending_const_outs(&self, left: &Value, right: &Value, state: &mut State) {
        let call = status_operand(right);
        if kind(call) != "CallExpr" {
            return;
        }
        let Some(callee) = callee_name(call) else {
            return;
        };
        let Some(summary) = self.intra_tu_writes.get(&callee) else {
            return;
        };
        if summary.return_correlated_const_writes.is_empty() {
            return;
        }
        let arguments = &crate::typed_c_ast::children(call)[1..];
        let arity_ok = if summary.variadic {
            arguments.len() >= summary.arity
        } else {
            arguments.len() == summary.arity
        };
        if !arity_ok {
            return;
        }
        let Some(lhs_key) = guard_path(left, GuardRead::Value) else {
            return;
        };
        if lhs_key.through_pointer || !self.guard_atom_admitted(&lhs_key) {
            return;
        }
        for (param_idx, rel, vals) in &summary.return_correlated_const_writes {
            let Some(arg) = arguments.get(*param_idx) else {
                continue;
            };
            let mut arg_node = strip(arg);
            while matches!(kind(arg_node), "ImplicitCastExpr" | "CStyleCastExpr") {
                if arg_node["castKind"] != "NoOp" {
                    break;
                }
                let Some(inner) = kids(arg_node).next() else {
                    break;
                };
                arg_node = strip(inner);
            }
            if kind(arg_node) == "UnaryOperator"
                && arg_node["opcode"] == "&"
                && let Some(inner) = kids(arg_node).next()
                && let Some((var_id, decl_kind, _)) = decl_ref(inner)
                && matches!(decl_kind, "VarDecl" | "ParmVarDecl")
                && self
                    .guard_decls
                    .get(var_id)
                    .is_some_and(|d| d.automatic && !d.volatile)
            {
                state
                    .pending_const_outs
                    .entry(lhs_key.clone())
                    .or_default()
                    .push((var_id.to_owned(), *rel, vals.clone()));
            }
        }
    }

    fn save_status(&self, id: &str, value: &Value, state: &mut State) {
        if let Some(outputs) = self.call_outputs(value, state) {
            state.statuses.insert(id.to_owned(), outputs);
        }
        let call = pointer_value(value);
        if kind(call) == "CallExpr"
            && self.library_callee(call).is_some()
            && let Some(dep_contract) = self.callee_depends_on(call)
        {
            use qcore_contract::depends_on_contract::{DependsOnCondition, DependsOnEffect};
            let arguments = &crate::typed_c_ast::children(call)[1..];
            for clause in &dep_contract.clauses {
                if !clause.producer.is_empty() {
                    continue;
                }
                if let DependsOnEffect::ReturnInBounds { base_index, .. } = &clause.effect
                    && let Some(base_arg) = arguments.get(*base_index)
                    && let Some(base_id) = pointer_object(base_arg)
                {
                    match clause.condition {
                        Some(DependsOnCondition::RetNonNull) => {
                            state
                                .pending_in_bounds
                                .insert(id.to_owned(), base_id.to_owned());
                        }
                        None => {
                            state
                                .in_bounds_ptrs
                                .insert((id.to_owned(), base_id.to_owned()));
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Card ARRAY-INDEX-CALLEE-WRITE-SET: if `call` invokes a standard
    /// destination-only memory function (`memcpy`/`memmove`/`memset`/`strncpy`,
    /// not defined in this unit) at arity 3 whose first argument decays from a
    /// declared automatic non-volatile local array of this function, return
    /// that array's declaration ID.
    fn dest_only_local_array<'a>(&self, call: &'a Value) -> Option<&'a str> {
        let callee = self.library_callee(call)?;
        if !index_invalidation::is_dest_only_memory_callee(&callee) {
            return None;
        }
        let args = crate::typed_c_ast::children(call).get(1..)?;
        if args.len() != 3 {
            return None;
        }
        let dst_id = decayed_array(&args[0])?;
        (self.arrays.contains(dst_id)
            && self
                .guard_decls
                .get(dst_id)
                .is_some_and(|d| d.automatic && !d.volatile))
        .then_some(dst_id)
    }

    fn key_root_id(key: &str) -> &str {
        let id = key.strip_prefix("member:").unwrap_or(key);
        id.split('.').next().unwrap_or(id)
    }

    /// Card ARRAY-INDEX-CALLEE-WRITE-SET: apply range invalidation for `call`,
    /// using [`index_invalidation::range_survives_dest_only_call`] when `call`
    /// is a proven destination-only memory write into a declared automatic
    /// local array, and falling back fail-closed to [`Self::range_event`].
    fn range_event_for_call(&self, call: &Value, state: &mut State) {
        if let Some(dst_id) = self.dest_only_local_array(call) {
            state.refinements.retain(|key, _| {
                let same_object = Self::key_root_id(key) == dst_id;
                index_invalidation::range_survives_dest_only_call(
                    self.key_decl(key),
                    key.contains("->"),
                    true,
                    same_object,
                )
            });
            let survives = |id: &String| {
                let same_object = Self::key_root_id(id) == dst_id;
                index_invalidation::range_survives_dest_only_call(
                    self.key_decl(id),
                    false,
                    true,
                    same_object,
                )
            };
            state
                .pending_in_bounds
                .retain(|ptr, base| survives(ptr) && survives(base));
            state
                .in_bounds_ptrs
                .retain(|(ptr, base)| survives(ptr) && survives(base));
            state.ptr_array_aliases.retain(|ptr, _| survives(ptr));
        } else {
            self.range_event(call_event(callee_name(call).as_deref()), state);
        }
    }

    /// Card ARRAY-BOUNDS-INDEX-INVALIDATION: drop every range `event` may
    /// change ([`index_invalidation::range_survives`]). A name the function
    /// does not declare is not automatic.
    fn range_event(&self, event: Event, state: &mut State) {
        if matches!(event, Event::Asm | Event::Entry) {
            state.end_correlations();
            // Another path here may have taken any address the body takes.
            let taken = self.guard_decls.iter().filter(|(_, d)| d.address_taken);
            state
                .address_taken_so_far
                .extend(taken.map(|(id, _)| id.clone()));
        }
        state.refinements.retain(|key, _| {
            index_invalidation::range_survives(self.key_decl(key), key.contains("->"), event)
        });
        let survives =
            |id: &String| index_invalidation::range_survives(self.key_decl(id), false, event);
        state
            .pending_in_bounds
            .retain(|ptr, base| survives(ptr) && survives(base));
        state
            .in_bounds_ptrs
            .retain(|(ptr, base)| survives(ptr) && survives(base));
        state.ptr_array_aliases.retain(|ptr, _| survives(ptr));
    }

    /// Drop every string length `event` may change: the array is the object,
    /// and a pointer to it is handed out where it decays.
    fn buffer_event(&self, event: Event, state: &mut State) {
        state.nul_terminated_max.retain(|id, _| {
            let mut decl = self.key_decl(id);
            decl.address_taken |= self.handed_out.contains(id);
            index_invalidation::range_survives(decl, false, event)
        });
    }

    /// The name of a function called directly that the unit does not define:
    /// what a library function or a contract says of the name says nothing of
    /// the unit's own body.
    fn library_callee(&self, call: &Value) -> Option<String> {
        callee_name(call).filter(|name| !self.defined.contains(name))
    }

    /// A call of an ISO C function that writes nothing and returns no pointer
    /// into its arguments.
    fn reads_only(&self, call: &Value) -> bool {
        matches!(
            self.library_callee(call).as_deref(),
            Some("strlen" | "strcmp" | "strncmp" | "memcmp")
        )
    }

    /// The `depends_on` contract of a call's callee, at its declared arity.
    /// A callee whose body is defined in this unit is not trusted on an
    /// unverified contract clause (card DEPENDS-ON-UNFOUNDED-CLEARANCES);
    /// `intra_tu_writes` derives any return-correlated initialization from the
    /// unit's own body instead.
    fn callee_depends_on(
        &self,
        call: &Value,
    ) -> Option<&qcore_contract::depends_on_contract::DependsOnFunctionContract> {
        let contract = self.depends_on.get(&self.library_callee(call)?)?;
        let arguments = crate::typed_c_ast::children(call).len().saturating_sub(1);
        (contract.params.len() == arguments).then_some(contract)
    }

    /// The local arrays a pointer to which leaves the expression it is formed
    /// in: an array that decays anywhere but under a subscript, as the
    /// destination of a formatted write, or as an operand a library function
    /// only reads.
    fn handed_out_arrays(&mut self, node: &Value) {
        let children = crate::typed_c_ast::children(node);
        match (kind(node), children) {
            ("UnaryExprOrTypeTraitExpr", _) => return,
            ("ArraySubscriptExpr", [base, index]) if decayed_array(base).is_some() => {
                self.handed_out_arrays(index);
                return;
            }
            ("CallExpr", [_, args @ ..]) => {
                let callee = self.library_callee(node);
                let format = match callee.as_deref() {
                    Some("snprintf" | "vsnprintf") => args.get(2),
                    _ => None,
                };
                let reads = self.reads_only(node)
                    || callee.as_deref() == Some("snprintf") && format.is_some_and(stores_nothing);
                for (i, arg) in args.iter().enumerate() {
                    let kept = reads || i == 0 && format.is_some();
                    if !(kept && decayed_array(arg).is_some()) {
                        self.handed_out_arrays(arg);
                    }
                }
                return;
            }
            _ => {}
        }
        if let Some(id) = decayed_array(node) {
            self.handed_out.insert(id.to_owned());
            return;
        }
        for child in children {
            self.handed_out_arrays(child);
        }
    }

    /// Whether no part writes the object of `key`, by name or by an event.
    /// A `case` of a `switch` inside a part is entered from that part.
    fn unchanged_by(&self, key: &str, parts: &[&Value]) -> bool {
        parts.iter().all(|part| {
            let mut written = BTreeSet::new();
            assigned_ids(part, &mut written);
            !written.contains(key) && self.survives_events(key, std::slice::from_ref(*part))
        })
    }

    /// Whether a range of `key` outlives every event of the parts.
    fn survives_events(&self, key: &str, parts: &[Value]) -> bool {
        let mut probe = State::default();
        probe
            .refinements
            .insert(key.to_owned(), IndexRefinement::exact(0));
        self.loop_events(parts, &mut probe);
        probe.refinements.contains_key(key)
    }

    /// `ptr - base` for a pair known to satisfy `base <= ptr`.
    fn in_bounds_difference(&self, node: &Value, state: &State) -> bool {
        let node = strip(node);
        let [ptr, base] = crate::typed_c_ast::children(node) else {
            return false;
        };
        kind(node) == "BinaryOperator"
            && node["opcode"] == "-"
            && pointer_object(ptr)
                .zip(pointer_object(base))
                .is_some_and(|(ptr, base)| {
                    state
                        .in_bounds_ptrs
                        .contains(&(ptr.to_owned(), base.to_owned()))
                })
    }

    /// The range of a call's result: a declared return range, or the length
    /// of a buffer known to hold a terminator.
    fn call_range(&self, call: &Value, state: &State) -> Option<IndexRefinement> {
        use qcore_contract::depends_on_contract::DependsOnEffect;
        if self.library_callee(call).as_deref() == Some("strlen")
            && let [_, arg] = crate::typed_c_ast::children(call)
            && let Some(&max_len) = state.nul_terminated_max.get(decayed_array(arg)?)
        {
            return Some(IndexRefinement::range(0, i128::from(max_len)));
        }
        let name = self.library_callee(call)?;
        self.callee_depends_on(call)
            .into_iter()
            .flat_map(|contract| &contract.clauses)
            .find_map(|clause| match clause.effect {
                DependsOnEffect::ReturnRange { lo, hi }
                    if clause.producer.is_empty() && clause.condition.is_none() =>
                {
                    Some(IndexRefinement::range(i128::from(lo), i128::from(hi)))
                }
                _ => None,
            })
            .or_else(|| {
                let (lo, hi) = self.array_bounds.ret_range_of(&name)?;
                Some(IndexRefinement::range(lo, hi))
            })
            .or_else(|| {
                let args = crate::typed_c_ast::children(call).get(1..)?;
                let (len_idx, strict_lt, may_be_neg_one) =
                    self.array_bounds.ret_bound_param_of(&name).or_else(|| {
                        let (arity, idx, strict_lt, may_be_neg_one) =
                            index_invalidation::builtin_ret_bound_param(&name)?;
                        (args.len() == arity).then_some((idx, strict_lt, may_be_neg_one))
                    })?;
                let arg = args.get(len_idx)?;
                let arg_ref = self.index_refinement(arg, state)?;
                if !arg_ref.lo.is_some_and(|lo| lo >= 0) {
                    return None;
                }
                let bound_hi = arg_ref.hi?;
                let hi = if strict_lt {
                    bound_hi.checked_sub(1)?
                } else {
                    bound_hi
                };
                let lo = if may_be_neg_one { -1 } else { 0 };
                (hi >= lo).then_some(IndexRefinement::range(lo, hi))
            })
    }

    /// Card UNINIT-ARG-LOCAL-POINTER-ALIAS: record `ptr_id -> target_id` when
    /// `T *p = &x;` initializes an automatic, non-volatile, non-address-taken,
    /// never-reassigned local pointer `p` to the exact uncast address `&x` of a
    /// tracked automatic local `x` with matching pointee type.
    fn record_local_ptr_alias(&self, ptr_id: &str, ptr_ty: &str, init: &Value, state: &mut State) {
        let Some(target_id) = exact_address_of_local_var(init) else {
            return;
        };
        let target_is_local = self.local_types.contains_key(target_id);
        let pointee_matches = pointer_pointee_type(ptr_ty, self.typedefs).is_some_and(|pointee| {
            self.decl_desugared_types
                .get(target_id)
                .is_some_and(|target_ty| {
                    pointee == normalize_pointee_type(target_ty, self.typedefs)
                })
        });
        if local_pointer_alias_admitted(
            self.witnesses.contains(ptr_id),
            !self.reassigned_locals.contains(ptr_id),
            target_is_local,
            pointee_matches,
        ) {
            state
                .local_ptr_aliases
                .insert(ptr_id.to_owned(), target_id.to_owned());
        }
    }

    /// Record pointer-to-array alias facts when `ptr_id` is initialized or
    /// assigned `rhs` (e.g. `p = a`, `p = &a[0]`, `p = a + k`).
    fn record_ptr_array_alias(&mut self, ptr_id: &str, rhs: &Value, state: &mut State) {
        if let Some(arr_id) = self.exact_array_alias_source(rhs, state) {
            let arr_name = self
                .array_names
                .get(&arr_id)
                .cloned()
                .unwrap_or_else(|| arr_id.clone());
            self.array_alias_ptrs
                .insert(ptr_id.to_owned(), (arr_id.clone(), arr_name));
            state.ptr_array_aliases.insert(ptr_id.to_owned(), arr_id);
        } else if let Some((arr_id, arr_name)) = self.inexact_array_alias_source(rhs, state) {
            self.array_alias_ptrs
                .insert(ptr_id.to_owned(), (arr_id, arr_name));
        }
    }

    fn exact_array_alias_source(&self, expr: &Value, state: &State) -> Option<String> {
        let inner = operand(expr);
        if let Some((id, _, _)) = decl_ref(inner) {
            if self.arrays.contains(id) {
                return Some(id.to_owned());
            }
            if let Some(arr_id) = state.ptr_array_aliases.get(id) {
                return Some(arr_id.clone());
            }
        }
        if kind(inner) == "UnaryOperator"
            && inner["opcode"] == "&"
            && let [sub] = crate::typed_c_ast::children(inner)
            && kind(strip(sub)) == "ArraySubscriptExpr"
            && let [base, idx] = crate::typed_c_ast::children(strip(sub))
            && let Some((id, _, _)) = decl_ref(operand(base))
            && self.arrays.contains(id)
            && self.eval_refinement_bound(idx) == Some(0)
        {
            return Some(id.to_owned());
        }
        None
    }

    fn inexact_array_alias_source(&self, expr: &Value, state: &State) -> Option<(String, String)> {
        let inner = strip(expr);
        if let Some((id, _, name)) = decl_ref(operand(inner)) {
            if self.arrays.contains(id) {
                return Some((id.to_owned(), name.to_owned()));
            }
            if let Some(arr_id) = state.ptr_array_aliases.get(id) {
                let arr_name = self
                    .array_names
                    .get(arr_id)
                    .cloned()
                    .unwrap_or_else(|| arr_id.clone());
                return Some((arr_id.clone(), arr_name));
            }
            if let Some(pair) = self.array_alias_ptrs.get(id) {
                return Some(pair.clone());
            }
        }
        if kind(inner) == "UnaryOperator"
            && inner["opcode"] == "&"
            && let [sub] = crate::typed_c_ast::children(inner)
            && kind(strip(sub)) == "ArraySubscriptExpr"
            && let [base, _] = crate::typed_c_ast::children(strip(sub))
        {
            return self.inexact_array_alias_source(base, state);
        }
        if kind(inner) == "BinaryOperator"
            && matches!(inner["opcode"].as_str(), Some("+" | "-"))
            && let [lhs, rhs] = crate::typed_c_ast::children(inner)
        {
            if let Some(hit) = self.inexact_array_alias_source(lhs, state) {
                return Some(hit);
            }
            if inner["opcode"] == "+" {
                return self.inexact_array_alias_source(rhs, state);
            }
        }
        None
    }

    /// Extract a fixed-array write target from `a[i]`, `a[0][i]`, `a[i][0]`,
    /// `p[i]` (when `p` aliases `a`), `*(a + i)`, `*(i + a)`, `*(a - i)`,
    /// `*(p + i)`, `*(a[0] + i)`, or `*a`.
    /// Returns `(exact_array_id, array_name, dim_indices, is_deref_or_alias)`
    /// where each dim index is `(Option<&Value>, negated)` (`None` means exact `0`).
    #[allow(clippy::type_complexity)]
    fn extract_array_write_target<'n>(
        &self,
        destination: &'n Value,
        state: &State,
    ) -> Option<(Option<String>, String, Vec<(Option<&'n Value>, bool)>, bool)> {
        let dest = strip(destination);
        match kind(dest) {
            "ArraySubscriptExpr" => {
                let mut indices = Vec::new();
                let mut cur = dest;
                while kind(cur) == "ArraySubscriptExpr" {
                    let [base, idx] = crate::typed_c_ast::children(cur) else {
                        return None;
                    };
                    indices.push((Some(idx), false));
                    cur = operand(base);
                }
                indices.reverse();
                let (id, _, name) = decl_ref(cur)?;
                if self.arrays.contains(id) {
                    Some((Some(id.to_owned()), name.to_owned(), indices, false))
                } else if let Some(arr_id) = state.ptr_array_aliases.get(id) {
                    let arr_name = self
                        .array_names
                        .get(arr_id)
                        .cloned()
                        .unwrap_or_else(|| name.to_owned());
                    Some((Some(arr_id.clone()), arr_name, indices, true))
                } else if let Some((_, arr_name)) = self.array_alias_ptrs.get(id) {
                    Some((None, arr_name.clone(), indices, true))
                } else {
                    None
                }
            }
            "UnaryOperator" if dest["opcode"] == "*" => {
                let [ptr_child] = crate::typed_c_ast::children(dest) else {
                    return None;
                };
                let ptr_expr = strip(ptr_child);
                if kind(ptr_expr) == "BinaryOperator"
                    && matches!(ptr_expr["opcode"].as_str(), Some("+" | "-"))
                    && let [lhs, rhs] = crate::typed_c_ast::children(ptr_expr)
                {
                    let neg = ptr_expr["opcode"] == "-";
                    if let Some((exact_id, arr_name, mut dims)) =
                        self.extract_ptr_base_dims(lhs, state)
                    {
                        dims.push((Some(rhs), neg));
                        return Some((exact_id, arr_name, dims, true));
                    }
                    if !neg
                        && let Some((exact_id, arr_name, mut dims)) =
                            self.extract_ptr_base_dims(rhs, state)
                    {
                        dims.push((Some(lhs), false));
                        return Some((exact_id, arr_name, dims, true));
                    }
                } else if let Some((exact_id, arr_name, mut dims)) =
                    self.extract_ptr_base_dims(ptr_expr, state)
                {
                    dims.push((None, false));
                    return Some((exact_id, arr_name, dims, true));
                }
                None
            }
            _ => None,
        }
    }

    #[allow(clippy::type_complexity)]
    fn extract_ptr_base_dims<'n>(
        &self,
        expr: &'n Value,
        state: &State,
    ) -> Option<(Option<String>, String, Vec<(Option<&'n Value>, bool)>)> {
        let cur = operand(expr);
        if kind(cur) == "ArraySubscriptExpr" {
            let mut indices = Vec::new();
            let mut node = cur;
            while kind(node) == "ArraySubscriptExpr" {
                let [base, idx] = crate::typed_c_ast::children(node) else {
                    return None;
                };
                indices.push((Some(idx), false));
                node = operand(base);
            }
            indices.reverse();
            let (id, _, name) = decl_ref(node)?;
            if self.arrays.contains(id) {
                return Some((Some(id.to_owned()), name.to_owned(), indices));
            }
            if let Some(arr_id) = state.ptr_array_aliases.get(id) {
                let arr_name = self
                    .array_names
                    .get(arr_id)
                    .cloned()
                    .unwrap_or_else(|| name.to_owned());
                return Some((Some(arr_id.clone()), arr_name, indices));
            }
            if let Some((_, arr_name)) = self.array_alias_ptrs.get(id) {
                return Some((None, arr_name.clone(), indices));
            }
            return None;
        }
        let (id, _, name) = decl_ref(cur)?;
        if self.arrays.contains(id) {
            Some((Some(id.to_owned()), name.to_owned(), Vec::new()))
        } else if let Some(arr_id) = state.ptr_array_aliases.get(id) {
            let arr_name = self
                .array_names
                .get(arr_id)
                .cloned()
                .unwrap_or_else(|| name.to_owned());
            Some((Some(arr_id.clone()), arr_name, Vec::new()))
        } else if let Some((_, arr_name)) = self.array_alias_ptrs.get(id) {
            Some((None, arr_name.clone(), Vec::new()))
        } else {
            None
        }
    }

    /// What one state says of a write to a fixed local array, with the
    /// message of an out-of-bounds one.
    fn write_verdict(&self, destination: &Value, state: &State) -> (RefinementVerdict, String) {
        let Some((exact_id, name, dim_indices, _)) =
            self.extract_array_write_target(destination, state)
        else {
            return (RefinementVerdict::Unknown, String::new());
        };
        let Some(arr_id) = exact_id else {
            return (RefinementVerdict::Unknown, String::new());
        };
        let Some(dims) = self.array_dims.get(&arr_id) else {
            return (RefinementVerdict::Unknown, String::new());
        };
        let mut combined = RefinementVerdict::Safe;
        let mut unsafe_msg = String::new();
        for (dim_idx, (idx_opt, neg)) in dim_indices.into_iter().enumerate() {
            let Some(&count) = dims.get(dim_idx) else {
                combined = combined.join(RefinementVerdict::Unknown);
                continue;
            };
            let idx_ref = match idx_opt {
                None => Some(IndexRefinement::exact(0)),
                Some(idx_node) => self.index_refinement(idx_node, state).map(|r| {
                    if neg {
                        IndexRefinement {
                            lo: r.hi.and_then(i128::checked_neg),
                            hi: r.lo.and_then(i128::checked_neg),
                            ..IndexRefinement::top()
                        }
                    } else {
                        r
                    }
                }),
            };
            let dim_verdict = match idx_ref {
                Some(ref index) if !index.lo.zip(index.hi).is_some_and(|(lo, hi)| lo > hi) => {
                    let v = index.check_bounds(&ArrayExtent::Const(count));
                    if v == RefinementVerdict::Unsafe && unsafe_msg.is_empty() {
                        unsafe_msg = format!(
                            "write to automatic array {name}[{count}]: out-of-bounds index ({})",
                            format_refinement_range(index)
                        );
                    }
                    v
                }
                _ => RefinementVerdict::Unknown,
            };
            combined = combined.join(dim_verdict);
        }
        (combined, unsafe_msg)
    }

    /// One more state's reading of the write at `offset`. The increment of a
    /// `for`, and a destination's index, are read from more than one.
    fn record_write(&mut self, offset: usize, (verdict, message): (RefinementVerdict, String)) {
        self.write_verdicts
            .entry(offset)
            .and_modify(|(known, _)| {
                if *known != verdict {
                    *known = RefinementVerdict::Unknown;
                }
            })
            .or_insert((verdict, message));
    }

    /// The truth a stored constant gives a flag no pointer reaches yet. A
    /// bit-field may keep none of a nonzero constant's bits.
    fn record_known_bool(&self, key: GuardKey, value: &Value, bit_field: bool, state: &mut State) {
        let tracked = self.witnesses.contains(&key.base_id)
            || (self
                .guard_decls
                .get(&key.base_id)
                .is_some_and(|d| d.automatic && !d.volatile)
                && !state.address_taken_so_far.contains(&key.base_id));
        let truth = stored_literal(value)
            .map(|v| v != 0)
            .or_else(|| is_null_expr(value).then_some(false));
        if tracked
            && let Some(truth) = truth
            && !(truth && bit_field)
        {
            state.known_bool.insert(key, truth);
        }
    }

    fn key_decl(&self, key: &str) -> crate::status_witness::WitnessDecl {
        let id = key.strip_prefix("member:").unwrap_or(key);
        let id = id.split('.').next().unwrap_or(id);
        let mut decl =
            self.guard_decls
                .get(id)
                .copied()
                .unwrap_or(crate::status_witness::WitnessDecl {
                    automatic: false,
                    volatile: false,
                    address_taken: false,
                });
        decl.address_taken |= self.decayed.contains(id);
        decl
    }

    /// The part of a store its destination's name does not show: a store
    /// through a pointer, or into an object a pointer may also reach.
    fn store_event(&self, left: &Value, state: &mut State) {
        match owned_object(left) {
            None => {
                self.range_event(Event::PointerStore, state);
                self.buffer_event(Event::PointerStore, state);
            }
            Some(id) => {
                state.nul_terminated_max.remove(id);
                if !crate::status_witness::admitted(self.key_decl(id)) {
                    state.refinements.retain(|key, _| !key.contains("->"));
                }
            }
        }
    }

    /// Every event of an expression the walk does not read in order: the
    /// variables it names in a write, its stores, calls and assembly.
    fn apply_effects(&self, node: &Value, state: &mut State) {
        let mut written = BTreeSet::new();
        assigned_ids(node, &mut written);
        for id in &written {
            let member_prefix = format!("member:{id}.");
            state
                .refinements
                .retain(|key, _| key != id && !key.starts_with(&member_prefix));
            state.ptr_array_aliases.retain(|ptr, _| ptr != id);
        }
        self.loop_events(std::slice::from_ref(node), state);
    }

    /// Card `UNINIT-ARG-CONDITION-ASSIGNMENT`: discharge automatic locals
    /// unconditionally assigned by a plain assignment (`v = rhs`) inside an
    /// expression that is guaranteed to have been evaluated on the current
    /// edge (such as the RHS of `&&` on the true edge). Short-circuited
    /// subexpressions (`&&`/`||` RHS, `?:` arms), unevaluated operands
    /// (`sizeof`), GNU statement expressions, and unknown AST nodes are
    /// skipped fail-closed.
    fn discharge_expr_must_assigned(&self, node: &Value, state: &mut State) {
        let mut assigned = BTreeSet::new();
        collect_expr_must_assigned(node, &mut assigned);
        for id in assigned {
            state.missing.remove(&id);
        }
    }

    /// The stores, calls, assembly and labels of a loop, any of which may
    /// precede any other on a later pass. The variables a loop names in a
    /// write are [`drop_loop_written_statuses`]'s.
    fn loop_events(&self, parts: &[Value], state: &mut State) {
        self.events_in(parts, false, state);
    }

    /// The part of an event that ends [`State::fresh_owned_ptrs`]: a store
    /// other than to a named local, an atomic access, or a call that may link
    /// one object into another.
    fn fresh_event(&self, node: &Value, state: &mut State) {
        let links = match kind(node) {
            "AtomicExpr" => true,
            "CallExpr" => {
                let arguments = crate::typed_c_ast::children(node).len().saturating_sub(1);
                self.may_link_arguments(callee_name(node).as_deref(), arguments)
            }
            _ if writes_operand(node) => !kids(node)
                .next()
                .and_then(|left| decl_ref(strip(left)))
                .is_some_and(|(id, _, _)| self.local_types.contains_key(id)),
            _ => false,
        };
        if links {
            state.fresh_owned_ptrs.clear();
        }
    }

    /// A `case` of a `switch` inside the parts (`in_switch`) is entered from
    /// that `switch`, whose state the walk carries to it.
    fn events_in(&self, parts: &[Value], in_switch: bool, state: &mut State) {
        for node in parts {
            self.fresh_event(node, state);
            match kind(node) {
                "CaseStmt" | "DefaultStmt" if in_switch => {}
                "UnaryExprOrTypeTraitExpr" => continue,
                "CallExpr" => {
                    self.range_event_for_call(node, state);
                    if !self.reads_only(node) {
                        let event = call_event(callee_name(node).as_deref());
                        self.buffer_event(event, state);
                    }
                }
                _ if writes_operand(node) => {
                    if let Some(left) = kids(node).next() {
                        self.store_event(left, state);
                    }
                }
                _ => {
                    if let Some(event) = node_event(node) {
                        self.range_event(event, state);
                        self.buffer_event(event, state);
                    }
                }
            }
            let in_switch = in_switch || kind(node) == "SwitchStmt";
            self.events_in(crate::typed_c_ast::children(node), in_switch, state);
        }
    }

    /// The write (`a[i] = ...`, `a[0][i] = ...`, `a[i][0] = ...`, `p[i] = ...`,
    /// `*(a + i) = ...`, `a[i] += ...`, `a[i]++`) of an automatic fixed array
    /// this review reports.
    fn fixed_array_write(&self, destination: &Value, state: &State) -> Option<(usize, String)> {
        let (exact_id, name, dim_indices, is_deref_or_alias) =
            self.extract_array_write_target(destination, state)?;
        let has_non_literal = dim_indices
            .iter()
            .any(|(idx, _)| idx.is_some_and(|n| kind(operand(n)) != "IntegerLiteral"));
        if has_non_literal || exact_id.is_none() || (is_deref_or_alias && !dim_indices.is_empty()) {
            return Some((offset_of(destination)?, name));
        }
        None
    }

    /// A write behind a `return` or a jump is not walked, although a label
    /// may reach it. It is reported unless the bounds consumer decides it.
    fn record_unwalked_writes(&mut self, node: &Value) {
        let is_write = (kind(node) == "BinaryOperator" && node["opcode"] == "=")
            || kind(node) == "CompoundAssignOperator"
            || (kind(node) == "UnaryOperator"
                && matches!(node["opcode"].as_str(), Some("++" | "--")));
        if is_write {
            let empty = State::default();
            if let Some((offset, name)) = kids(node)
                .next()
                .and_then(|left| self.fixed_array_write(strip(left), &empty))
            {
                self.writes.entry(offset).or_insert(name);
            }
        }
        for child in crate::typed_c_ast::children(node) {
            self.record_unwalked_writes(child);
        }
    }

    /// The object a range is kept for, and what its type alone says. Neither
    /// a `volatile` nor an atomic object keeps a value between two reads.
    fn refinement_key(&self, node: &Value) -> Option<(String, Option<IntType>)> {
        let node = strip(node);
        let ty = qual(node);
        if ty.contains("volatile") || ty.contains("_Atomic") {
            return None;
        }
        let int_type = IntType::of_spelling(&ty);
        if let Some((id, _, _)) = decl_ref(node) {
            return Some((id.to_owned(), int_type));
        }
        if kind(node) == "MemberExpr" {
            let mut fields = Vec::new();
            let mut cur = node;
            while kind(cur) == "MemberExpr" {
                if qual(cur).contains("volatile") {
                    return None;
                }
                let name = cur["name"].as_str()?;
                // An arrow stays in the key: the object is a pointee.
                let arrow = if cur["isArrow"].as_bool().unwrap_or(true) {
                    "->"
                } else {
                    ""
                };
                fields.push(format!("{arrow}{name}"));
                cur = operand(kids(cur).next()?);
            }
            let (base_id, _, _) = decl_ref(cur)?;
            fields.reverse();
            return Some((format!("member:{base_id}.{}", fields.join(".")), int_type));
        }
        None
    }

    /// The object a comparison operand reads, through conversions that keep
    /// its value; `false` when one of them changes negative values.
    fn compared_object<'n>(&self, node: &'n Value) -> Option<(&'n Value, bool)> {
        let mut node = strip(node);
        let mut kept = true;
        while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
            let inner = strip(kids(node).next()?);
            match node["castKind"].as_str()? {
                "LValueToRValue" | "NoOp" => {}
                "IntegralCast" => {
                    let from = IntType::of_spelling(&qual(inner))?;
                    let to = IntType::of_spelling(&qual(node))?;
                    if !from.embeds(to) {
                        if !from.changes_only_negatives(to) || to.min_bits < 32 {
                            return None;
                        }
                        kept = false;
                    }
                }
                _ => return None,
            }
            node = inner;
        }
        Some((node, kept))
    }

    /// A constant whose value the expression's own type holds.
    fn eval_refinement_bound(&self, node: &Value) -> Option<i128> {
        let node = strip(node);
        if matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
            let value = self.eval_refinement_bound(kids(node).next()?)?;
            return match node["castKind"].as_str()? {
                "LValueToRValue" | "NoOp" => Some(value),
                "IntegralCast" => in_own_type(node, value),
                _ => None,
            };
        }
        if kind(node) == "IntegerLiteral" {
            return signed_int_literal(node).map(i128::from);
        }
        if let Some((id, _, _)) = decl_ref(node)
            && let Some(&val) = self.const_locals.get(id)
        {
            return Some(val);
        }
        if kind(node) == "CallExpr"
            && let Some(name) = callee_name(node)
            && let Some(summary) = self.intra_tu_writes.get(&name)
            && let Some(k) = summary.const_return
        {
            let args_len = crate::typed_c_ast::children(node).len().saturating_sub(1);
            let arity_ok = if summary.variadic {
                args_len >= summary.arity
            } else {
                args_len == summary.arity
            };
            if arity_ok {
                return in_own_type(node, i128::from(k));
            }
        }
        if kind(node) == "UnaryOperator"
            && matches!(node["opcode"].as_str(), Some("-" | "+"))
            && let Some(inner) = kids(node).next()
        {
            let value = self.eval_refinement_bound(inner)?;
            return in_own_type(
                node,
                if node["opcode"] == "-" {
                    value.checked_neg()?
                } else {
                    value
                },
            );
        }
        if kind(node) == "UnaryExprOrTypeTraitExpr"
            && node["name"].as_str() == Some("sizeof")
            && let Some(inner) = kids(node).next()
            && let Some((id, _, _)) = decl_ref(operand(inner))
            && let Some(&bytes) = self.array_byte_sizes.get(id)
        {
            return Some(i128::from(bytes));
        }
        if kind(node) == "BinaryOperator"
            && node["opcode"] == "/"
            && let [left, right] = crate::typed_c_ast::children(node)
            && let (left_op, right_op) = (operand(left), operand(right))
            && kind(left_op) == "UnaryExprOrTypeTraitExpr"
            && left_op["name"].as_str() == Some("sizeof")
            && kind(right_op) == "UnaryExprOrTypeTraitExpr"
            && right_op["name"].as_str() == Some("sizeof")
            && let Some(left_inner) = kids(left_op).next()
            && let Some((arr_id, _, _)) = decl_ref(operand(left_inner))
            && let Some(&count) = self.array_extents.get(arr_id)
            && let Some(right_inner) = kids(right_op).next().map(operand)
        {
            let matches_elem = match (kind(right_inner), crate::typed_c_ast::children(right_inner))
            {
                ("ArraySubscriptExpr", [base, idx]) => {
                    decl_ref(operand(base)).is_some_and(|(id, _, _)| id == arr_id)
                        && signed_int_literal(operand(idx)) == Some(0)
                }
                ("UnaryOperator", [inner]) if right_inner["opcode"] == "*" => {
                    decl_ref(operand(inner)).is_some_and(|(id, _, _)| id == arr_id)
                }
                _ => false,
            };
            if matches_elem {
                return Some(i128::from(count));
            }
        }
        if kind(node) == "BinaryOperator"
            && let [left, right] = crate::typed_c_ast::children(node)
        {
            let l = self.eval_refinement_bound(left)?;
            let r = self.eval_refinement_bound(right)?;
            let value = match node["opcode"].as_str() {
                Some("+") => l.checked_add(r),
                Some("-") => l.checked_sub(r),
                Some("*") => l.checked_mul(r),
                Some("/") if r != 0 => l.checked_div(r),
                _ => None,
            }?;
            return in_own_type(node, value);
        }
        None
    }

    fn narrow_refinement_range(
        &self,
        lhs: &Value,
        op: RelationOp,
        rhs_ref: &IndexRefinement,
        truth: bool,
        state: &mut State,
    ) {
        let Some((object, kept)) = self.compared_object(lhs) else {
            return;
        };
        let eff_op = if truth { op } else { op.negated() };
        // `a + b` compared in a signed type of at least `int` width is the
        // mathematical sum (C11 §6.5p5), and in an unsigned type it is exact
        // when `a_hi + b_hi <= type_max` (no wrap, C11 §6.2.5p9).
        if kind(object) == "BinaryOperator"
            && object["opcode"] == "+"
            && let [a, b] = crate::typed_c_ast::children(object)
        {
            let sum_ty = IntType::of_spelling(&qual(object));
            let signed_sum = sum_ty.is_some_and(|ty| ty.signed == Some(true) && ty.min_bits >= 32);
            if kept && signed_sum {
                let exact = |node: &Value| {
                    let range = self.index_refinement(node, state)?;
                    range.lo.filter(|lo| range.hi == Some(*lo))
                };
                let shifted = if let Some(k) = exact(b) {
                    Some((a, k))
                } else {
                    exact(a).map(|k| (b, k))
                };
                if let Some((inner, k)) = shifted
                    && k > 0
                {
                    self.narrow_refinement_range(inner, op, &rhs_ref.add_const(-k), truth, state);
                    return;
                }
            }
            // Card FIXED-ARRAY-WRITE-BOUND-SHAPES: `a + b < rhs` / `<= rhs` /
            // `== rhs` with non-negative operand(s) narrows each operand's upper
            // bound (never its lower bound) when `a + b` cannot wrap.
            if matches!(eff_op, RelationOp::Lt | RelationOp::Le | RelationOp::Eq)
                && let Some(rhs_hi) = rhs_ref.hi
            {
                let a_ref = self.index_refinement(a, state);
                let b_ref = self.index_refinement(b, state);
                let no_wrap = if signed_sum {
                    kept || rhs_hi <= i128::from(i32::MAX)
                } else if kept
                    && let Some(ty) = sum_ty
                    && ty.signed == Some(false)
                {
                    let (_, type_max) = ty.guaranteed();
                    matches!(
                        (&a_ref, &b_ref),
                        (
                            Some(IndexRefinement {
                                lo: Some(a_lo),
                                hi: Some(a_hi),
                                ..
                            }),
                            Some(IndexRefinement {
                                lo: Some(b_lo),
                                hi: Some(b_hi),
                                ..
                            }),
                        ) if *a_lo >= 0
                            && *b_lo >= 0
                            && a_hi.checked_add(*b_hi).is_some_and(|sum| sum <= type_max)
                    )
                } else {
                    false
                };
                if no_wrap {
                    let upper_op = if eff_op == RelationOp::Lt {
                        RelationOp::Lt
                    } else {
                        RelationOp::Le
                    };
                    if let Some(b_lo) = b_ref.as_ref().and_then(|r| r.lo).filter(|&lo| lo >= 0)
                        && let Some(bound) = rhs_hi.checked_sub(b_lo)
                        && self.compared_object(a).is_some_and(|(_, a_kept)| a_kept)
                    {
                        self.narrow_refinement_range(
                            a,
                            upper_op,
                            &IndexRefinement {
                                lo: None,
                                hi: Some(bound),
                                symbolic_lt: Vec::new(),
                            },
                            true,
                            state,
                        );
                    }
                    if let Some(a_lo) = a_ref.as_ref().and_then(|r| r.lo).filter(|&lo| lo >= 0)
                        && let Some(bound) = rhs_hi.checked_sub(a_lo)
                        && self.compared_object(b).is_some_and(|(_, b_kept)| b_kept)
                    {
                        self.narrow_refinement_range(
                            b,
                            upper_op,
                            &IndexRefinement {
                                lo: None,
                                hi: Some(bound),
                                symbolic_lt: Vec::new(),
                            },
                            true,
                            state,
                        );
                    }
                }
            }
            return;
        }
        let Some((key, int_type)) = self.refinement_key(object) else {
            return;
        };
        let op = if truth {
            op
        } else {
            match op {
                RelationOp::Eq => RelationOp::Ne,
                RelationOp::Ne => RelationOp::Eq,
                RelationOp::Lt => RelationOp::Ge,
                RelationOp::Le => RelationOp::Gt,
                RelationOp::Gt => RelationOp::Le,
                RelationOp::Ge => RelationOp::Lt,
            }
        };
        let mut current = state
            .refinements
            .get(&key)
            .cloned()
            .or_else(|| int_type.map(IntType::range))
            .unwrap_or_else(IndexRefinement::top);
        if !kept && current.lo.is_none_or(|lo| lo < 0) {
            // C11 §6.3.1.8 (Lean `c11_unsigned_lt_implies_nonneg`): the
            // comparison reads a negative value as one above the lower half of
            // the unsigned type, so an upper bound inside that half implies
            // `lhs >= 0`, and a lower bound says nothing.
            if !matches!(op, RelationOp::Lt | RelationOp::Le | RelationOp::Eq)
                || rhs_ref.hi.is_none_or(|hi| hi > i128::from(i32::MAX))
            {
                return;
            }
            current = current.narrow_ge(0);
        }
        let narrowed = match (op, rhs_ref.lo, rhs_ref.hi) {
            (RelationOp::Lt, _, Some(hi)) => current.narrow_lt(hi),
            (RelationOp::Le, _, Some(hi)) => current.narrow_le(hi),
            (RelationOp::Gt, Some(lo), _) => current.narrow_gt(lo),
            (RelationOp::Ge, Some(lo), _) => current.narrow_ge(lo),
            (RelationOp::Eq, Some(lo), Some(hi)) => current.narrow_ge(lo).narrow_le(hi),
            (RelationOp::Ne, Some(lo), Some(hi)) if lo == hi => {
                let mut trimmed = current;
                if trimmed.lo == Some(lo) {
                    trimmed = trimmed.narrow_gt(lo);
                }
                if trimmed.hi == Some(hi) {
                    trimmed = trimmed.narrow_lt(hi);
                }
                trimmed
            }
            _ => current,
        };
        if narrowed != IndexRefinement::top() {
            state.refinements.insert(key, narrowed);
        }
    }

    /// The range of a value, conversions included: what an index expression
    /// yields and what an assignment stores.
    fn index_refinement(&self, index: &Value, state: &State) -> Option<IndexRefinement> {
        let node = strip(index);
        if let Some(k) = self.eval_refinement_bound(node) {
            return Some(IndexRefinement::exact(k));
        }
        let own_type = IntType::of_spelling(&qual(node));
        if matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
            let inner = kids(node).next()?;
            if matches!(node["castKind"].as_str(), Some("LValueToRValue" | "NoOp")) {
                return self.index_refinement(inner, state);
            }
            let to = own_type?;
            let from = IntType::of_spelling(&qual(inner));
            return Some(match self.index_refinement(inner, state) {
                Some(value) if node["castKind"] == "IntegralCast" => {
                    index_invalidation::converted(&value, from, to)
                }
                _ => match from {
                    Some(from) if from.embeds(to) => from.range(),
                    _ => to.range(),
                },
            })
            .filter(|value| *value != IndexRefinement::top());
        }
        if kind(node) == "CallExpr" {
            return self
                .call_range(node, state)
                .map(|value| index_invalidation::computed(&value, own_type))
                .filter(|value| *value != IndexRefinement::top());
        }
        if let Some((key, int_type)) = self.refinement_key(node) {
            return state
                .refinements
                .get(&key)
                .cloned()
                .or_else(|| int_type.map(IntType::range))
                .filter(|value| *value != IndexRefinement::top());
        }
        let computed = |value: IndexRefinement| {
            Some(index_invalidation::computed(&value, own_type))
                .filter(|value| *value != IndexRefinement::top())
        };
        if kind(node) == "UnaryOperator"
            && let [inner] = crate::typed_c_ast::children(node)
        {
            let is_postfix = node["isPostfix"].as_bool().unwrap_or(false);
            match node["opcode"].as_str() {
                Some("++") => {
                    let base = self.index_refinement(inner, state)?;
                    return if is_postfix {
                        Some(base)
                    } else {
                        computed(base.add_const(1))
                    };
                }
                Some("--") => {
                    let base = self.index_refinement(inner, state)?;
                    return if is_postfix {
                        Some(base)
                    } else {
                        computed(base.add_const(-1))
                    };
                }
                _ => {}
            }
        }
        if kind(node) == "BinaryOperator"
            && let [left, right] = crate::typed_c_ast::children(node)
        {
            match node["opcode"].as_str() {
                Some("+") => {
                    if let Some(k) = self.eval_refinement_bound(right) {
                        return computed(self.index_refinement(left, state)?.add_const(k));
                    }
                    if let Some(k) = self.eval_refinement_bound(left) {
                        return computed(self.index_refinement(right, state)?.add_const(k));
                    }
                }
                Some("-") => {
                    if let Some(k) = self.eval_refinement_bound(right) {
                        return computed(self.index_refinement(left, state)?.add_const(-k));
                    }
                    if self.in_bounds_difference(node, state) {
                        return Some(IndexRefinement::non_negative());
                    }
                }
                Some("&") => {
                    if let Some(mask) = self.eval_refinement_bound(right)
                        && mask >= 0
                    {
                        return Some(IndexRefinement::range(0, mask));
                    }
                    if let Some(mask) = self.eval_refinement_bound(left)
                        && mask >= 0
                    {
                        return Some(IndexRefinement::range(0, mask));
                    }
                }
                Some(">>") => {
                    if let Some(shift) = self.eval_refinement_bound(right)
                        && (0..64).contains(&shift)
                        && let Some(lhs_ref) = self.index_refinement(left, state)
                        && let Some(lo) = lhs_ref.lo
                        && lo >= 0
                    {
                        let type_bits = decl_ref(operand(left))
                            .and_then(|(id, _, _)| self.unsigned_bit_widths.get(id).copied())
                            .or_else(|| {
                                let ty = qual(left);
                                let written_ty = left["type"]["qualType"].as_str().unwrap_or(&ty);
                                unsigned_int_bit_width(&ty, written_ty)
                            });
                        let shift_u32 = shift as u32;
                        // Fail closed when shift count is >= the operand's bit width (C11 §6.5.7p3 UB).
                        if let Some(bits) = type_bits
                            && shift_u32 >= bits
                        {
                            return None;
                        }
                        let effective_hi = lhs_ref.hi.or_else(|| {
                            type_bits.and_then(|bits| {
                                if bits <= 64 {
                                    let max_u128 = if bits == 64 {
                                        u128::from(u64::MAX)
                                    } else {
                                        (1u128 << bits) - 1
                                    };
                                    i128::try_from(max_u128).ok()
                                } else {
                                    None
                                }
                            })
                        });
                        let new_lo = lo >> shift_u32;
                        let new_hi = effective_hi.map(|hi| hi >> shift_u32);
                        return Some(IndexRefinement {
                            lo: Some(new_lo),
                            hi: new_hi,
                            symbolic_lt: Vec::new(),
                        });
                    }
                }
                Some("%") => {
                    if let Some(modulus) = self.eval_refinement_bound(right)
                        && modulus > 0
                        && self
                            .index_refinement(left, state)
                            .is_some_and(|l| l.lo.is_some_and(|lo| lo >= 0))
                    {
                        return Some(IndexRefinement::range(0, modulus - 1));
                    }
                }
                Some("*") => {
                    let scaled = |value: IndexRefinement, k: i128| {
                        computed(IndexRefinement {
                            lo: value.lo.and_then(|l| l.checked_mul(k)),
                            hi: value.hi.and_then(|h| h.checked_mul(k)),
                            symbolic_lt: Vec::new(),
                        })
                    };
                    if let Some(k) = self.eval_refinement_bound(right)
                        && k > 0
                    {
                        return scaled(self.index_refinement(left, state)?, k);
                    }
                    if let Some(k) = self.eval_refinement_bound(left)
                        && k > 0
                    {
                        return scaled(self.index_refinement(right, state)?, k);
                    }
                }
                _ => {}
            }
        }
        if kind(node) == "ConditionalOperator"
            && let [test, yes, no] = crate::typed_c_ast::children(node)
        {
            let mut yes_state = state.clone();
            self.apply_effects(test, &mut yes_state);
            let mut no_state = yes_state.clone();
            self.on_edge(test, true, &mut yes_state);
            self.on_edge(test, false, &mut no_state);
            let a = self.index_refinement(yes, &yes_state)?;
            let b = self.index_refinement(no, &no_state)?;
            return Some(a.join(&b));
        }
        None
    }

    fn on_edge(&self, condition: &Value, truth: bool, state: &mut State) {
        let value = status_operand(condition);
        if crate::builtin_expect_root::literal_hint_call(value)
            && let [_, arg0, _] = crate::typed_c_ast::children(value)
        {
            let arg0 = strip(arg0);
            if kind(arg0) == "ImplicitCastExpr" && arg0["castKind"] == "IntegralCast" {
                if let Some(inner) = kids(arg0).next().map(strip)
                    && matches!(
                        normalize_c_type(&qual(inner)),
                        "_Bool"
                            | "bool"
                            | "char"
                            | "signed char"
                            | "unsigned char"
                            | "short"
                            | "unsigned short"
                            | "int"
                            | "long"
                    )
                {
                    self.on_edge(inner, truth, state);
                    return;
                }
            } else if !matches!(kind(arg0), "ImplicitCastExpr" | "CStyleCastExpr")
                || matches!(
                    arg0["castKind"].as_str(),
                    Some("NoOp" | "LValueToRValue" | "IntegralToBoolean")
                )
            {
                self.on_edge(arg0, truth, state);
                return;
            }
        }
        if kind(value) == "UnaryOperator" && value["opcode"] == "!" {
            if let Some(inner) = kids(value).next() {
                self.on_edge(inner, !truth, state);
            }
            return;
        }
        if let Some((var_id, _, _)) = decl_ref(operand(value)) {
            if truth {
                state.nullable_owned_ptrs.remove(var_id);
            } else {
                state.escaped_owned.remove(var_id);
                state.stale_loop_ptrs.remove(var_id);
            }
        }
        if truth && let Some((base_path, leaf)) = member_path_and_leaf(operand(value)) {
            state
                .nonzero_member_paths
                .insert(format!("{base_path}.{leaf}"));
        }
        if kind(value) == "BinaryOperator"
            && let [left, right] = crate::typed_c_ast::children(value)
        {
            match value["opcode"].as_str() {
                Some("&&") if truth => {
                    self.on_edge(left, true, state);
                    self.apply_effects(right, state);
                    self.discharge_expr_must_assigned(right, state);
                    self.on_edge(right, true, state);
                    return;
                }
                Some("||") if !truth => {
                    self.on_edge(left, false, state);
                    self.apply_effects(right, state);
                    self.on_edge(right, false, state);
                    return;
                }
                Some("||") => {
                    let mut left_state = state.clone();
                    self.on_edge(left, true, &mut left_state);
                    let mut right_state = state.clone();
                    self.on_edge(left, false, &mut right_state);
                    self.apply_effects(right, &mut right_state);
                    self.on_edge(right, true, &mut right_state);
                    left_state.join(right_state);
                    *state = left_state;
                    return;
                }
                Some("&&") => {
                    let mut left_state = state.clone();
                    self.on_edge(left, false, &mut left_state);
                    let mut right_state = state.clone();
                    self.on_edge(left, true, &mut right_state);
                    self.apply_effects(right, &mut right_state);
                    self.on_edge(right, false, &mut right_state);
                    left_state.join(right_state);
                    *state = left_state;
                    return;
                }
                _ => {}
            }
        }
        if let Some((key, key_truth)) = self.keyed_guard(value) {
            let effective = if truth { key_truth } else { !key_truth };
            Self::apply_guard_atom(key, effective, state);
        } else if let Some((mut key, key_truth)) = extract_guard(value)
            && key.fields.is_empty()
            && !key.through_pointer
            && self
                .guard_decls
                .get(&key.base_id)
                .is_some_and(|d| d.automatic && !d.volatile && d.address_taken)
        {
            let effective = if truth { key_truth } else { !key_truth };
            key.through_pointer = true;
            Self::apply_guard_atom(key, effective, state);
        }
        // What the condition writes, the walk has already ended.
        let effects = has_effect(value);
        let (status, edge) = match crate::typed_c_ast::children(value) {
            [left, right] if kind(value) == "BinaryOperator" => {
                let Some(op) = value["opcode"].as_str().and_then(RelationOp::from_c) else {
                    return;
                };
                if !state.slice_underflow.is_empty() {
                    let eff_op = if truth { op } else { op.negated() };
                    if self.contradicts_slice_underflow(left, eff_op, right, state) {
                        state.returned = true;
                        return;
                    }
                }
                let unsigned_cmp =
                    is_unsigned_int_type(&qual(left)) || is_unsigned_int_type(&qual(right));
                // `i >= 0 && i < p->n` implies `p->n > 0`, discharging guards
                // recorded under `if (p->n > 0)` (e.g. `mk_event_foreach`).
                if truth && !has_effect(value) {
                    let (lower, upper) = match op {
                        RelationOp::Lt => (Some(left), right),
                        RelationOp::Gt => (Some(right), left),
                        _ => (None, right),
                    };
                    if lower
                        .and_then(|node| self.index_refinement(node, state))
                        .is_some_and(|r| r.lo.is_some_and(|lo| lo >= 0))
                        && let Some((upper, true)) = self.compared_object(upper)
                        && let Some(mut key) = guard_path(upper, GuardRead::Value)
                        && self.guard_atom_admitted(&key)
                    {
                        key.fields.push(">0".to_owned());
                        Self::apply_guard_atom(key, true, state);
                    }
                }
                let exact_const = |node: &Value, state: &State| -> Option<i64> {
                    let r = self.index_refinement(node, state)?;
                    match (r.lo, r.hi) {
                        (Some(lo), Some(hi)) if lo == hi => i64::try_from(lo).ok(),
                        _ => None,
                    }
                };
                let right_exact = exact_const(right, state);
                let left_exact = exact_const(left, state);
                // A comparison that itself writes or calls compares a value
                // the object may no longer hold.
                if !has_effect(value) {
                    let eff_op = if truth { op } else { op.negated() };
                    if let (Some((lhs_id, _, _)), Some((rhs_id, _, _))) =
                        (decl_ref(operand(left)), decl_ref(operand(right)))
                        && lhs_id != rhs_id
                    {
                        match eff_op {
                            RelationOp::Lt => {
                                state
                                    .strict_lt
                                    .insert((lhs_id.to_owned(), rhs_id.to_owned()));
                            }
                            RelationOp::Gt => {
                                state
                                    .strict_lt
                                    .insert((rhs_id.to_owned(), lhs_id.to_owned()));
                            }
                            _ => {}
                        }
                    }
                    if eff_op == RelationOp::Eq {
                        let eq_const = if let (Some((var_id, _, _)), Some(c)) = (
                            decl_ref(operand(left)),
                            signed_int_literal(right)
                                .or_else(|| is_null_expr(right).then_some(0))
                                .or(right_exact),
                        ) {
                            Some((var_id.to_owned(), c))
                        } else if let (Some((var_id, _, _)), Some(c)) = (
                            decl_ref(operand(right)),
                            signed_int_literal(left)
                                .or_else(|| is_null_expr(left).then_some(0))
                                .or(left_exact),
                        ) {
                            Some((var_id.to_owned(), c))
                        } else {
                            None
                        };
                        if let Some((var_id, c)) = eq_const {
                            if c == 0 {
                                state.escaped_owned.remove(&var_id);
                                state.stale_loop_ptrs.remove(&var_id);
                            }
                            if let Some(pairs) = state.guarded_strict_lt.get(&(var_id, c)).cloned()
                            {
                                state.strict_lt.extend(pairs);
                            }
                        }
                    }
                    if eff_op == RelationOp::Ne {
                        if (signed_int_literal(right) == Some(0) || is_null_expr(right))
                            && let Some((var_id, _, _)) = decl_ref(operand(left))
                        {
                            state.nullable_owned_ptrs.remove(var_id);
                        } else if (signed_int_literal(left) == Some(0) || is_null_expr(left))
                            && let Some((var_id, _, _)) = decl_ref(operand(right))
                        {
                            state.nullable_owned_ptrs.remove(var_id);
                        }
                    }
                    // Track `p->...size > 0`, `p->...size != 0`, `p->...ptr != NULL`
                    // on the edge where it holds.
                    if matches!(eff_op, RelationOp::Ne | RelationOp::Gt) {
                        if (signed_int_literal(right) == Some(0) || is_null_expr(right))
                            && let Some((base_path, leaf)) = member_path_and_leaf(operand(left))
                        {
                            state
                                .nonzero_member_paths
                                .insert(format!("{base_path}.{leaf}"));
                        }
                    } else if eff_op == RelationOp::Lt
                        && (signed_int_literal(left) == Some(0) || is_null_expr(left))
                        && let Some((base_path, leaf)) = member_path_and_leaf(operand(right))
                    {
                        state
                            .nonzero_member_paths
                            .insert(format!("{base_path}.{leaf}"));
                    }
                    if let Some(rhs_ref) = self.index_refinement(right, state) {
                        self.narrow_refinement_range(left, op, &rhs_ref, truth, state);
                    }
                    if let Some(lhs_ref) = self.index_refinement(left, state) {
                        let op = flip_relation(op);
                        self.narrow_refinement_range(right, op, &lhs_ref, truth, state);
                    }
                    // Discharge `snprintf_unbounded_ret` once `ret < cap` holds
                    // on this edge (via narrowed upper bound or `strict_lt`).
                    if !state.snprintf_unbounded_ret.is_empty() {
                        let refs = &state.refinements;
                        let lt = &state.strict_lt;
                        state.snprintf_unbounded_ret.retain(|var_id, info| {
                            let bounded_const = info.cap_const.is_some_and(|cap| {
                                refs.get(var_id)
                                    .and_then(|r| r.hi)
                                    .is_some_and(|hi| hi < cap)
                            });
                            let bounded_var = info
                                .cap_var
                                .as_ref()
                                .is_some_and(|cap_v| lt.contains(&(var_id.clone(), cap_v.clone())));
                            !(bounded_const || bounded_var)
                        });
                    }
                }
                if let Some(constant) =
                    signed_int_literal(right).or_else(|| is_null_expr(right).then_some(0))
                {
                    if !comparison_is_exact(left, op, constant) {
                        return;
                    }
                    let rel = ReturnRelation::new(op, constant);
                    (
                        status_operand(left),
                        if truth { rel } else { rel.negated() },
                    )
                } else if let Some(constant) =
                    signed_int_literal(left).or_else(|| is_null_expr(left).then_some(0))
                {
                    if !comparison_is_exact(right, op, constant) {
                        return;
                    }
                    let rel = ReturnRelation::new(flip_relation(op), constant);
                    (
                        status_operand(right),
                        if truth { rel } else { rel.negated() },
                    )
                } else if let Some(constant) = right_exact {
                    if !comparison_is_exact(left, op, constant) {
                        return;
                    }
                    let rel = ReturnRelation::new(op, constant);
                    (
                        status_operand(left),
                        if truth { rel } else { rel.negated() },
                    )
                } else if let Some(constant) = left_exact {
                    if !comparison_is_exact(right, op, constant) {
                        return;
                    }
                    let rel = ReturnRelation::new(flip_relation(op), constant);
                    (
                        status_operand(right),
                        if truth { rel } else { rel.negated() },
                    )
                } else if is_sizeof_expr(right) {
                    // C11 §6.5.3.4: `1 <= sizeof(T) < SIZE_MAX`, so `x == sizeof(T)`
                    // implies `x >= 1` (and `x != -1`) even across the usual arithmetic
                    // conversion `ssize_t -> size_t`. `>=` / `>` are NOT narrowed under
                    // unsigned comparison because `(size_t)(-1) > sizeof(T)`.
                    let eff = if truth { op } else { op.negated() };
                    if eff == RelationOp::Eq {
                        let Some((call, _)) = self.compared_object(left) else {
                            return;
                        };
                        if kind(call) == "CallExpr"
                            && self.library_callee(call).as_deref() == Some("read")
                            && let [_, _, buf_arg, count_arg] = crate::typed_c_ast::children(call)
                            && let Some(id) = exact_address_actual(buf_arg)
                            && full_object_size_arg(
                                count_arg,
                                id,
                                self.local_types.get(id).map(String::as_str),
                            )
                            && full_object_size_arg(
                                right,
                                id,
                                self.local_types.get(id).map(String::as_str),
                            )
                        {
                            state.missing.remove(id);
                        }
                        (call, ReturnRelation::new(RelationOp::Ge, 1))
                    } else if !unsigned_cmp && matches!(eff, RelationOp::Ge | RelationOp::Gt) {
                        (status_operand(left), ReturnRelation::new(RelationOp::Ge, 1))
                    } else {
                        return;
                    }
                } else if is_sizeof_expr(left) {
                    let flipped = flip_relation(op);
                    let eff = if truth { flipped } else { flipped.negated() };
                    if eff == RelationOp::Eq {
                        let Some((call, _)) = self.compared_object(right) else {
                            return;
                        };
                        if kind(call) == "CallExpr"
                            && self.library_callee(call).as_deref() == Some("read")
                            && let [_, _, buf_arg, count_arg] = crate::typed_c_ast::children(call)
                            && let Some(id) = exact_address_actual(buf_arg)
                            && full_object_size_arg(
                                count_arg,
                                id,
                                self.local_types.get(id).map(String::as_str),
                            )
                            && full_object_size_arg(
                                left,
                                id,
                                self.local_types.get(id).map(String::as_str),
                            )
                        {
                            state.missing.remove(id);
                        }
                        (call, ReturnRelation::new(RelationOp::Ge, 1))
                    } else if !unsigned_cmp && matches!(eff, RelationOp::Ge | RelationOp::Gt) {
                        (
                            status_operand(right),
                            ReturnRelation::new(RelationOp::Ge, 1),
                        )
                    } else {
                        return;
                    }
                } else {
                    return;
                }
            }
            _ => {
                let rel = ReturnRelation::new(RelationOp::Ne, 0);
                (value, if truth { rel } else { rel.negated() })
            }
        };
        let status_node = if kind(status) == "BinaryOperator" && status["opcode"] == "=" {
            crate::typed_c_ast::children(status)
                .get(1)
                .map(status_operand)
                .unwrap_or(status)
        } else {
            status
        };
        if !effects
            && let Some(gkey) = guard_path(status_node, GuardRead::Value)
            && !gkey.through_pointer
            && let Some(entries) = state.pending_const_outs.get(&gkey).cloned()
        {
            for (var_id, req_rel, vals) in entries {
                if edge.implies(req_rel) {
                    state
                        .possible_values
                        .entry(var_id)
                        .and_modify(|existing| existing.retain(|v| vals.contains(v)))
                        .or_insert(vals);
                }
            }
        }
        if !effects
            && let Some((vid, _, _)) = decl_ref(status_node)
            && let Some(domain) = state.possible_values.get_mut(vid)
        {
            domain.retain(|&v| edge.holds(i128::from(v)));
            if domain.is_empty() {
                state.returned = true;
                return;
            }
        }
        // Card SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (rule 11rb): a call
        // tested where it stands is its own witness; a named status is read
        // only through a protected witness (loop entry already dropped one
        // the loop may rewrite).
        // Card OUT-PARAM-ON-RETURN-INIT (rule 123) reads the same witness:
        // every status reaching here is a direct call or a protected local.
        let witness_id = decl_ref(status_node)
            .filter(|(id, _, _)| !effects && self.witnesses.contains(*id))
            .map(|(id, _, _)| id.to_owned());
        if edge.implies(ReturnRelation::new(RelationOp::Ne, 0))
            && let Some(ref wid) = witness_id
            && let Some(base_id) = state.pending_in_bounds.get(wid).cloned()
        {
            state.in_bounds_ptrs.insert((wid.clone(), base_id));
        }
        // Card GUARDED-CALL-STATUS-JOIN: narrow any guard-conditioned CallStatus
        // for `witness_id` and promote discharged outputs/writes into `guarded_init`.
        if let Some(ref wid) = witness_id {
            let mut promoted: Vec<(GuardConj, Vec<String>)> = Vec::new();
            for (conj, gmap) in &mut state.guarded_statuses {
                let Some(gst) = gmap.get_mut(wid) else {
                    continue;
                };
                let mut g_singleton = None;
                if let Some(ref mut domain) = gst.possible_returns {
                    domain.retain(|&v| edge.holds(i128::from(v)));
                    if domain.len() == 1 {
                        g_singleton = domain.iter().next().copied();
                    }
                }
                if let Some(ref mut lo) = gst.return_lower_bound {
                    *lo = narrow_lower_bound(*lo, edge);
                }
                let g_lo = gst.return_lower_bound;
                let mut discharged = Vec::new();
                if gst.relational
                    && !self.contracts.refuted_by_body().contains_key(&gst.callee)
                    && let Some(relational) = self.contracts.relational_contract(&gst.callee)
                    && relational.withdrawn.is_none()
                {
                    let contract = relational.select(edge).or_else(|| {
                        g_lo.and_then(|lo| {
                            relational.select(ReturnRelation::new(RelationOp::Ge, lo))
                        })
                    });
                    if let Some(contract) = contract {
                        for (i, id) in &gst.outputs {
                            if out_mode(contract.parameters.get(*i)) {
                                discharged.push(id.clone());
                            }
                        }
                    }
                }
                for (id, fact) in &gst.written {
                    let site = crate::return_correlated_write::WriteSite {
                        stands: true,
                        exact_actual: true,
                        witness: true,
                    };
                    if crate::return_correlated_write::discharges_counted(
                        site,
                        true,
                        gst.narrowed_bounds,
                        Some(edge),
                        *fact,
                    ) || g_singleton.is_some_and(|v| fact.holds(i128::from(v)))
                        || g_lo.is_some_and(|lo| lower_bound_implies(lo, *fact))
                    {
                        discharged.push(id.clone());
                    }
                }
                if !discharged.is_empty() {
                    promoted.push((conj.clone(), discharged));
                }
            }
            for (conj, ids) in promoted {
                state.guarded_init.entry(conj).or_default().extend(ids);
            }
        }
        let result = self.call_outputs(status_node, state).or_else(|| {
            witness_id
                .as_deref()
                .and_then(|id| state.statuses.get(id).cloned())
        });
        let Some(status) = result else {
            return;
        };
        let mut narrowed_singleton = None;
        let mut narrowed_lo = status
            .return_lower_bound
            .map(|lo| narrow_lower_bound(lo, edge));
        if let Some(ref wid) = witness_id
            && let Some(st) = state.statuses.get_mut(wid)
        {
            if let Some(ref mut domain) = st.possible_returns {
                domain.retain(|&v| edge.holds(i128::from(v)));
                if domain.len() == 1 {
                    narrowed_singleton = domain.iter().next().copied();
                }
            }
            if let Some(ref mut lo) = st.return_lower_bound {
                *lo = narrow_lower_bound(*lo, edge);
                narrowed_lo = Some(*lo);
            }
        }
        // `QCore.GuardedCallStatusJoin.singletonRefinementImplies`: when
        // sequential guards narrow a non-narrowed return witness to an exact
        // singleton `[v, v]` (e.g. `if (ret > 0) continue; if (ret < 0) goto err;`),
        // `wid == v` holds on this path.
        if narrowed_singleton.is_none()
            && status.narrowed_bounds.is_none()
            && let Some(ref wid) = witness_id
            && let Some(r) = state.refinements.get(wid)
            && let (Some(lo), Some(hi)) = (r.lo, r.hi)
            && lo == hi
            && let Ok(v) = i64::try_from(lo)
        {
            narrowed_singleton = Some(v);
        }
        if status.relational
            && !self
                .contracts
                .refuted_by_body()
                .contains_key(&status.callee)
            && let Some(relational) = self.contracts.relational_contract(&status.callee)
            && relational.withdrawn.is_none()
        {
            let contract = relational
                .select(edge)
                .or_else(|| {
                    narrowed_singleton
                        .and_then(|v| relational.select(ReturnRelation::new(RelationOp::Eq, v)))
                })
                .or_else(|| {
                    narrowed_lo
                        .and_then(|lo| relational.select(ReturnRelation::new(RelationOp::Ge, lo)))
                });
            if let Some(contract) = contract {
                for (i, id) in &status.outputs {
                    if out_mode(contract.parameters.get(*i)) {
                        state.missing.remove(id);
                    }
                }
            }
        }
        for (id, fact) in &status.written {
            let site = crate::return_correlated_write::WriteSite {
                stands: true,
                exact_actual: true,
                witness: true,
            };
            if crate::return_correlated_write::discharges_counted(
                site,
                true,
                status.narrowed_bounds,
                Some(edge),
                *fact,
            ) || narrowed_singleton.is_some_and(|v| fact.holds(i128::from(v)))
                || narrowed_lo.is_some_and(|lo| lower_bound_implies(lo, *fact))
            {
                state.missing.remove(id);
            }
        }
        if let Some((slice_key, slice_len)) = &status.failure_slice_underflow
            && slice_underflow_recorded(
                true,
                true,
                true,
                true,
                edge.implies(ReturnRelation::new(RelationOp::Eq, 0)),
            )
        {
            state
                .slice_underflow
                .insert((slice_key.clone(), slice_len.clone()));
        }
    }
}

fn slice_key(node: &Value) -> Option<SliceKey> {
    if has_effect(node) {
        return None;
    }
    let mut node = strip(node);
    while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        let cast_kind = node["castKind"].as_str()?;
        if !matches!(cast_kind, "NoOp" | "LValueToRValue") {
            return None;
        }
        node = strip(kids(node).next()?);
    }
    if kind(node) == "UnaryOperator"
        && node["opcode"].as_str() == Some("&")
        && let Some(inner) = kids(node).next()
    {
        return Some(SliceKey::AddrOf(guard_path(inner, GuardRead::Value)?));
    }
    Some(SliceKey::PtrVal(guard_path(node, GuardRead::Value)?))
}

fn rd_slice_remains_arg(node: &Value) -> Option<SliceKey> {
    let mut node = strip(node);
    while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        let cast_kind = node["castKind"].as_str()?;
        if !matches!(cast_kind, "NoOp" | "LValueToRValue") {
            return None;
        }
        node = strip(kids(node).next()?);
    }
    if kind(node) != "CallExpr" || callee_name(node).as_deref() != Some("rd_slice_remains") {
        return None;
    }
    let [_, slice_arg] = crate::typed_c_ast::children(node) else {
        return None;
    };
    slice_key(slice_arg)
}

fn combine_offset_slice_len(offset: u64, size_len: SliceLen) -> Option<SliceLen> {
    let max_half = u64::from(u32::MAX / 2);
    if offset > max_half {
        return None;
    }
    if offset == 0 {
        return Some(size_len);
    }
    match size_len {
        SliceLen::Const(n) if n <= max_half => offset.checked_add(n).map(SliceLen::Const),
        SliceLen::SizeofType(ty) => Some(SliceLen::OffsetPlusSizeof(offset, ty)),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct IntraTuWriteSummary {
    arity: usize,
    variadic: bool,
    unconditional_writes: BTreeSet<usize>,
    return_correlated_writes: Vec<(usize, ReturnRelation)>,
    return_correlated_const_writes: Vec<(usize, ReturnRelation, BTreeSet<i64>)>,
    const_return: Option<i64>,
    possible_returns: Option<BTreeSet<i64>>,
    /// Proven lower bound `ret >= lo` across all `ReturnStmt`s in this same-TU body.
    return_lower_bound: Option<i64>,
    /// [`body_writes_only_locals_and_params`]: disjoint arguments, and
    /// [`ParamWrites::reached`], then preserve a pointer guard.
    writes_only_params: Option<ParamWrites>,
}

/// What a body that writes only through its parameters does with them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ParamWrites {
    /// The pointer types through which it may write, itself or by a call, an
    /// object its caller did not hand it.
    reached: BTreeSet<String>,
    /// It stores a pointer, or an object that may hold one, through a pointer.
    stores_pointer: bool,
}

/// `Some` when `body` contains no asm or atomics, every call targets a
/// contracted all-borrowed callee with only local/parameter arguments, and
/// every write is either a direct assignment to an automatic local/parameter
/// or a single-step write through a formal pointer parameter.
///
/// A parameter it reassigns or takes the address of, a cast, and a local
/// pointer may each point anywhere ([`ParamWrites::reached`]). A parameter only
/// stepped stays in the object of its argument.
fn body_writes_only_locals_and_params(
    body: &Value,
    param_ids: &BTreeSet<String>,
    contracts: &ResourceContracts,
) -> Option<ParamWrites> {
    let mut local_ids = BTreeSet::new();
    let mut local_arrays = BTreeSet::new();
    let mut moved = BTreeSet::new();
    let mut collect_stack = vec![body];
    while let Some(node) = collect_stack.pop() {
        if kind(node) == "VarDecl"
            && !matches!(node["storageClass"].as_str(), Some("static" | "extern"))
            && let Some(id) = node["id"].as_str()
        {
            local_ids.insert(id.to_owned());
            if qual(node).trim_end().ends_with(']') {
                local_arrays.insert(id.to_owned());
            }
        }
        if (kind(node) == "BinaryOperator" && node["opcode"] == "="
            || kind(node) == "UnaryOperator" && node["opcode"] == "&")
            && let Some((id, _, _)) = kids(node).next().and_then(|n| decl_ref(operand(n)))
        {
            moved.insert(id.to_owned());
        }
        collect_stack.extend(crate::typed_c_ast::children(node));
    }
    fn expr_uses_only_locals_or_params(
        node: &Value,
        local_ids: &BTreeSet<String>,
        param_ids: &BTreeSet<String>,
    ) -> bool {
        if kind(node) == "DeclRefExpr" {
            return decl_ref(node)
                .is_some_and(|(id, _, _)| local_ids.contains(id) || param_ids.contains(id));
        }
        crate::typed_c_ast::children(node)
            .iter()
            .all(|child| expr_uses_only_locals_or_params(child, local_ids, param_ids))
    }
    fn lhs_allowed(
        lhs: &Value,
        local_ids: &BTreeSet<String>,
        param_ids: &BTreeSet<String>,
    ) -> bool {
        let inner = strip(lhs);
        if let Some((id, _, _)) = decl_ref(inner) {
            return local_ids.contains(id) || param_ids.contains(id);
        }
        match kind(inner) {
            "ArraySubscriptExpr" => kids(inner)
                .next()
                .and_then(|b| decl_ref(operand(b)))
                .is_some_and(|(id, _, _)| local_ids.contains(id) || param_ids.contains(id)),
            "UnaryOperator" if inner["opcode"] == "*" => kids(inner)
                .next()
                .and_then(|b| decl_ref(operand(b)))
                .is_some_and(|(id, _, _)| param_ids.contains(id)),
            "MemberExpr" => kids(inner)
                .next()
                .and_then(|b| decl_ref(operand(b)))
                .is_some_and(|(id, _, _)| {
                    if inner["isArrow"].as_bool().unwrap_or(false) {
                        param_ids.contains(id)
                    } else {
                        local_ids.contains(id) || param_ids.contains(id)
                    }
                }),
            _ => false,
        }
    }
    let type_of = |node: &Value| {
        node["type"]["desugaredQualType"]
            .as_str()
            .or_else(|| node["type"]["qualType"].as_str())
            .unwrap_or("")
            .to_owned()
    };
    let mut reached = BTreeSet::new();
    let mut stores_pointer = false;
    let mut reach = |pointer: &Value| {
        let mut bare = strip(pointer);
        while kind(bare) == "ImplicitCastExpr" {
            let Some(inner) = kids(bare).next() else {
                break;
            };
            bare = strip(inner);
        }
        let handed = decl_ref(bare).is_some_and(|(id, _, _)| {
            param_ids.contains(id) && !moved.contains(id) || local_arrays.contains(id)
        });
        if !handed {
            reached.insert(type_of(pointer));
            reached.insert(type_of(operand(pointer)));
        }
    };
    let mut stack = vec![body];
    while let Some(node) = stack.pop() {
        match kind(node) {
            "AtomicExpr" | "GCCAsmStmt" | "MSAsmStmt" | "AsmStmt" => return None,
            "CallExpr" => {
                let children = crate::typed_c_ast::children(node);
                let callee = callee_name(node)?;
                let args = children.get(1..).unwrap_or(&[]);
                let contract = contracts.functions().get(&callee)?;
                if contract.parameters.len() != args.len()
                    || !contract
                        .parameters
                        .iter()
                        .all(|p| matches!(p, ResourceParameterMode::Borrowed))
                    || !args
                        .iter()
                        .all(|a| expr_uses_only_locals_or_params(a, &local_ids, param_ids))
                {
                    return None;
                }
                for arg in args {
                    let own_object = address_actual(arg).is_some();
                    if !own_object
                        && !is_scalar_non_pointer_arg(arg)
                        && !is_null_expr(arg)
                        && kind(operand(arg)) != "StringLiteral"
                        && !is_depth_one_const_pointer_type(&type_of(arg))
                    {
                        reach(arg);
                    }
                }
            }
            "BinaryOperator" if node["opcode"] == "=" => {
                if !kids(node)
                    .next()
                    .is_some_and(|l| lhs_allowed(l, &local_ids, param_ids))
                {
                    return None;
                }
            }
            "CompoundAssignOperator"
                if !kids(node)
                    .next()
                    .is_some_and(|l| lhs_allowed(l, &local_ids, param_ids)) =>
            {
                return None;
            }
            "UnaryOperator"
                if matches!(node["opcode"].as_str(), Some("++" | "--"))
                    && !kids(node)
                        .next()
                        .is_some_and(|l| lhs_allowed(l, &local_ids, param_ids)) =>
            {
                return None;
            }
            _ => {}
        }
        if writes_operand(node)
            && let Some(left) = kids(node).next().map(strip)
            && (kind(left) != "MemberExpr" || left["isArrow"] == true)
            && decl_ref(left).is_none()
            && let Some(pointer) = kids(left).next()
        {
            reach(pointer);
            stores_pointer |= !is_scalar_non_pointer_arg(left);
        }
        stack.extend(crate::typed_c_ast::children(node));
    }
    Some(ParamWrites {
        reached,
        stores_pointer,
    })
}

/// Card GUARDED-CALL-STATUS-JOIN: prove a lower bound `ret >= lo` across all
/// `ReturnStmt`s in a same-TU function body when every return is either a
/// signed integer literal or a counter of the body's own, only ever set to a
/// constant `>= 0` and incremented (`v++`, `++v`, `v += K`). Returns `None`
/// fail-closed on any unrecognized return expression or fall-through.
///
/// Card ARRAY-BOUNDS-INDEX-INVALIDATION (rule 11rd): a counter is an admitted
/// local whose type an increment leaves nonnegative; a parameter, a `static`,
/// a global or a `volatile` object holds what someone else stored, and
/// assembly or a second return may give any variable another value.
fn compute_return_lower_bound(body: &Value) -> Option<i64> {
    if ends_values(body) {
        return None;
    }
    let own: BTreeSet<String> = protected_witnesses(body);
    let mut nonneg_candidates: BTreeSet<String> = BTreeSet::new();
    let mut disqualified: BTreeSet<String> = BTreeSet::new();
    let mut return_exprs: Vec<&Value> = Vec::new();
    let mut stack: Vec<&Value> = vec![body];
    let grows = |object: &Value| {
        IntType::of_spelling(&qual(object))
            .is_some_and(|ty| ty.lower_after_increments(0) == Some(0))
    };
    while let Some(node) = stack.pop() {
        match kind(node) {
            "VarDecl" => {
                if let Some(id) = node["id"].as_str()
                    && let Some(init) = kids(node).next()
                {
                    if stored_literal(init).is_some_and(|v| v >= 0) {
                        nonneg_candidates.insert(id.to_owned());
                    } else {
                        disqualified.insert(id.to_owned());
                    }
                }
            }
            _ if writes_operand(node) => {
                let children = crate::typed_c_ast::children(node);
                if let [left, rest @ ..] = children
                    && let Some((id, _, _)) = decl_ref(operand(left))
                {
                    let constant = rest.first().and_then(stored_literal).filter(|v| *v >= 0);
                    match node["opcode"].as_str() {
                        Some("=") if constant.is_some() => {
                            nonneg_candidates.insert(id.to_owned());
                        }
                        Some("++") if grows(left) => {}
                        // The sum is computed in the wider of the two types.
                        Some("+=")
                            if constant.is_some()
                                && grows(left)
                                && rest.first().is_some_and(|addend| {
                                    IntType::of_spelling(&qual(addend))
                                        .zip(IntType::of_spelling(&qual(left)))
                                        .is_some_and(|(addend, own)| {
                                            own.is_unsigned() || addend.embeds(own)
                                        })
                                }) => {}
                        _ => {
                            disqualified.insert(id.to_owned());
                        }
                    }
                }
            }
            "ReturnStmt" => {
                let expr = kids(node).next()?;
                return_exprs.push(expr);
            }
            _ => {}
        }
        for child in kids(node) {
            stack.push(child);
        }
    }
    if return_exprs.is_empty() {
        return None;
    }
    let mut min_bound: Option<i64> = None;
    for expr in return_exprs {
        let bound = if let Some(v) = stored_literal(expr) {
            v
        } else if let Some((id, _, _)) = kept_nonnegative(expr).and_then(decl_ref)
            && own.contains(id)
            && nonneg_candidates.contains(id)
            && !disqualified.contains(id)
        {
            0
        } else {
            return None;
        };
        min_bound = Some(min_bound.map_or(bound, |m| m.min(bound)));
    }
    min_bound
}

#[derive(Clone, Debug, Default)]
struct WritePathState {
    /// The variables only a named write changes
    /// ([`status_witness::admitted`](crate::status_witness::admitted)).
    admitted: BTreeSet<String>,
    /// Automatic, non-`volatile` local variables whose address is taken in the
    /// body. Tracked only across intervals containing no aliasing calls or
    /// non-parameter/non-`errno` pointer stores.
    addr_taken_locals: BTreeSet<String>,
    written: BTreeSet<usize>,
    var_guarded: BTreeMap<(String, ReturnRelation), BTreeSet<usize>>,
    /// Branch-refined integer/pointer relations known to hold on tracked locals.
    var_rels: BTreeMap<String, Vec<ReturnRelation>>,
    written_consts: BTreeMap<usize, BTreeSet<i64>>,
    var_guarded_consts: BTreeMap<(String, ReturnRelation, usize), BTreeSet<i64>>,
    returned: bool,
}

impl WritePathState {
    fn is_tracked(&self, id: &str) -> bool {
        self.admitted.contains(id) || self.addr_taken_locals.contains(id)
    }

    /// `id` was written: no call result or branch relation it held stands.
    fn forget(&mut self, id: &str) {
        self.var_guarded.retain(|(v, _), _| v != id);
        self.var_guarded_consts.retain(|(v, _, _), _| v != id);
        self.var_rels.remove(id);
    }

    /// A call or pointer store that may alias an address-taken local.
    fn forget_addr_taken(&mut self) {
        if self.addr_taken_locals.is_empty() {
            return;
        }
        let taken = &self.addr_taken_locals;
        self.var_guarded.retain(|(v, _), _| !taken.contains(v));
        self.var_guarded_consts
            .retain(|(v, _, _), _| !taken.contains(v));
        self.var_rels.retain(|v, _| !taken.contains(v));
    }

    /// A store or call that may reach any `*param`.
    fn end_consts(&mut self) {
        self.written_consts.clear();
        self.var_guarded_consts.clear();
    }

    /// Everything the statements of `node` may change, in any order.
    fn end_written_in(&mut self, node: &Value) {
        let mut assigned = BTreeSet::new();
        assigned_ids(node, &mut assigned);
        for id in &assigned {
            self.forget(id);
        }
        self.forget_addr_taken();
        self.end_consts();
        if ends_values(node) {
            self.var_guarded.clear();
            self.var_rels.clear();
        }
    }

    fn join(&mut self, other: Self) {
        match (self.returned, other.returned) {
            (true, true) => {}
            (true, false) => *self = other,
            (false, true) => {}
            (false, false) => {
                self.written.retain(|idx| other.written.contains(idx));
                self.var_guarded.retain(|k, vars| {
                    let Some(other_vars) = other.var_guarded.get(k) else {
                        return false;
                    };
                    vars.retain(|idx| other_vars.contains(idx));
                    !vars.is_empty()
                });
                self.var_rels.retain(|v, rels| {
                    let Some(other_rels) = other.var_rels.get(v) else {
                        return false;
                    };
                    rels.retain(|r| other_rels.contains(r));
                    !rels.is_empty()
                });
                let mut merged_consts = BTreeMap::new();
                for (idx, vals) in &self.written_consts {
                    if let Some(other_vals) = other.written_consts.get(idx) {
                        let union: BTreeSet<i64> = vals.union(other_vals).copied().collect();
                        if !union.is_empty() && union.len() <= MAX_FINITE_CONST_VALUES {
                            merged_consts.insert(*idx, union);
                        }
                    }
                }
                self.written_consts = merged_consts;
                let mut merged_guarded_consts = BTreeMap::new();
                for (k, vals) in &self.var_guarded_consts {
                    if let Some(other_vals) = other.var_guarded_consts.get(k) {
                        let union: BTreeSet<i64> = vals.union(other_vals).copied().collect();
                        if !union.is_empty() && union.len() <= MAX_FINITE_CONST_VALUES {
                            merged_guarded_consts.insert(k.clone(), union);
                        }
                    }
                }
                self.var_guarded_consts = merged_guarded_consts;
            }
        }
    }
}

struct IntraTuReturn {
    written: BTreeSet<usize>,
    ret_val: Option<i64>,
    guarded: Vec<(ReturnRelation, BTreeSet<usize>)>,
    ret_rels: Vec<ReturnRelation>,
    written_consts: BTreeMap<usize, BTreeSet<i64>>,
    guarded_consts: Vec<(ReturnRelation, usize, BTreeSet<i64>)>,
}

/// The object an expression reads through conversions no nonnegative value
/// leaves negative.
fn kept_nonnegative(node: &Value) -> Option<&Value> {
    let mut node = strip(node);
    while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        let inner = strip(kids(node).next()?);
        let kept = match node["castKind"].as_str()? {
            "LValueToRValue" | "NoOp" => true,
            "IntegralCast" => {
                let to = IntType::of_spelling(&qual(node))?;
                to.is_unsigned() || IntType::of_spelling(&qual(inner))?.embeds(to)
            }
            _ => false,
        };
        if !kept {
            return None;
        }
        node = inner;
    }
    Some(node)
}

/// Whether assembly, or a second return, may give any variable another value.
fn ends_values(node: &Value) -> bool {
    let ends = if kind(node) == "CallExpr" {
        call_event(callee_name(node).as_deref()) == Event::Entry
    } else {
        node_event(node) == Some(Event::Asm)
    };
    ends || kids(node).any(ends_values)
}

/// Whether `body`'s control flow is modeled by `check_defined_written_on_return_fact`:
/// no `switch`, `asm`, indirect `goto`, or `&&label`, and any `goto`/`label`
/// forms a forward-only DAG targeting top-level `LabelStmt`s of `body`.
fn is_modeled_return_write_cf(body: &Value) -> bool {
    fn walk_cf(
        node: &Value,
        top_level_stmt: bool,
        order: &mut usize,
        labels: &mut BTreeMap<String, (usize, bool)>,
        gotos: &mut Vec<(String, usize)>,
        bail: &mut bool,
    ) {
        if *bail {
            return;
        }
        let my_order = *order;
        *order += 1;
        match kind(node) {
            "IndirectGotoStmt" | "AddrLabelExpr" | "SwitchStmt" | "GCCAsmStmt" | "MSAsmStmt" => {
                *bail = true;
                return;
            }
            "LabelStmt" => {
                let Some(id) = node["declId"].as_str().filter(|s| !s.is_empty()) else {
                    *bail = true;
                    return;
                };
                if !top_level_stmt || labels.insert(id.to_owned(), (my_order, true)).is_some() {
                    *bail = true;
                    return;
                }
                for child in crate::typed_c_ast::children(node) {
                    walk_cf(child, true, order, labels, gotos, bail);
                }
                return;
            }
            "GotoStmt" => {
                let Some(target) = node["targetLabelDeclId"].as_str().filter(|s| !s.is_empty())
                else {
                    *bail = true;
                    return;
                };
                gotos.push((target.to_owned(), my_order));
                return;
            }
            _ => {}
        }
        for child in crate::typed_c_ast::children(node) {
            walk_cf(child, false, order, labels, gotos, bail);
        }
    }

    let mut order = 0usize;
    let mut labels = BTreeMap::new();
    let mut gotos = Vec::new();
    let mut bail = false;
    for stmt in crate::typed_c_ast::children(body) {
        walk_cf(stmt, true, &mut order, &mut labels, &mut gotos, &mut bail);
        if bail {
            return false;
        }
    }
    for (target, goto_order) in &gotos {
        let Some(&(label_order, is_top_level)) = labels.get(target) else {
            return false;
        };
        if !is_top_level || *goto_order >= label_order {
            return false;
        }
    }
    true
}

fn is_errno_accessor_call(node: &Value) -> bool {
    kind(node) == "CallExpr"
        && crate::typed_c_ast::children(node).len() == 1
        && matches!(
            callee_name(node).as_deref(),
            Some("__errno_location" | "__error" | "_errno" | "___errno")
        )
}

fn is_errno_deref(node: &Value) -> bool {
    let node = strip(node);
    kind(node) == "UnaryOperator"
        && node["opcode"] == "*"
        && kids(node)
            .next()
            .is_some_and(|inner| is_errno_accessor_call(strip(inner)))
}

fn may_alias_addr_taken_local(node: &Value, ptr_params: &BTreeMap<String, usize>) -> bool {
    let children = crate::typed_c_ast::children(node);
    match (kind(node), children) {
        ("GCCAsmStmt" | "MSAsmStmt", _) => return true,
        ("CallExpr", _) if !is_errno_accessor_call(node) => return true,
        ("BinaryOperator", [left, _]) if node["opcode"] == "=" => {
            let lhs = strip(left);
            let is_param_store = kind(lhs) == "UnaryOperator"
                && lhs["opcode"] == "*"
                && kids(lhs)
                    .next()
                    .and_then(|inner| whole_param(inner, ptr_params))
                    .is_some();
            let is_direct_local = decl_ref(operand(left)).is_some();
            if !is_param_store && !is_direct_local && !is_errno_deref(lhs) {
                return true;
            }
        }
        ("CompoundAssignOperator" | "UnaryOperator", [left, ..])
            if writes_operand(node) && decl_ref(left).is_none() =>
        {
            return true;
        }
        _ => {}
    }
    children
        .iter()
        .any(|child| may_alias_addr_taken_local(child, ptr_params))
}

fn effective_written_on_return<'a>(
    contracts: &'a ResourceContracts,
    defined: &BTreeSet<String>,
    confirmed: &'a BTreeMap<String, Vec<qcore_schemas::relational_post::WrittenOnReturn>>,
    name: &str,
    arity: usize,
) -> Option<&'a [qcore_schemas::relational_post::WrittenOnReturn]> {
    if defined.contains(name) {
        let _ = contracts.standing_written_on_return(name, arity)?;
        let facts = confirmed.get(name)?;
        (!facts.is_empty()).then_some(facts.as_slice())
    } else {
        contracts.standing_written_on_return(name, arity)
    }
}

#[derive(Clone, Copy)]
struct IntraTuWalkCtx<'a> {
    ptr_params: &'a BTreeMap<String, usize>,
    prev_summaries: &'a BTreeMap<String, IntraTuWriteSummary>,
    prev_confirmed: &'a BTreeMap<String, Vec<qcore_schemas::relational_post::WrittenOnReturn>>,
    defined: &'a BTreeSet<String>,
    contracts: &'a ResourceContracts,
}

fn check_defined_written_on_return_fact(
    body: &Value,
    params: &[&Value],
    assigned: &BTreeSet<String>,
    fact: qcore_schemas::relational_post::WrittenOnReturn,
    base_ctx: IntraTuWalkCtx<'_>,
) -> bool {
    if !is_modeled_return_write_cf(body) {
        return crate::return_correlated_write::body_confirms(true, false, &[], fact.relation);
    }
    let Some(param) = params.get(fact.parameter) else {
        return crate::return_correlated_write::body_confirms(true, false, &[], fact.relation);
    };
    let Some(param_id) = param["id"].as_str() else {
        return crate::return_correlated_write::body_confirms(true, false, &[], fact.relation);
    };
    if !qual(param).contains('*') || assigned.contains(param_id) {
        return crate::return_correlated_write::body_confirms(true, false, &[], fact.relation);
    }
    let single_ptr_param = BTreeMap::from([(param_id.to_owned(), fact.parameter)]);
    let ctx = IntraTuWalkCtx {
        ptr_params: &single_ptr_param,
        ..base_ctx
    };
    let decls = guard_decls(params.iter().copied(), body);
    let mut returns = Vec::new();
    let mut pending_labels = BTreeMap::new();
    let mut end = WritePathState {
        admitted: decls
            .iter()
            .filter(|(_, decl)| crate::status_witness::admitted(**decl))
            .map(|(id, _)| id.clone())
            .collect(),
        addr_taken_locals: decls
            .iter()
            .filter(|(_, decl)| decl.automatic && !decl.volatile && decl.address_taken)
            .map(|(id, _)| id.clone())
            .collect(),
        ..WritePathState::default()
    };
    walk_intra_tu_writes(body, &ctx, &mut end, &mut returns, &mut pending_labels);
    if !pending_labels.is_empty() {
        return crate::return_correlated_write::body_confirms(true, false, &[], fact.relation);
    }
    if !end.returned {
        returns.push(IntraTuReturn {
            written: end.written.clone(),
            ret_val: None,
            guarded: Vec::new(),
            ret_rels: Vec::new(),
            written_consts: end.written_consts.clone(),
            guarded_consts: Vec::new(),
        });
    }
    let exits: Vec<crate::return_correlated_write::ReturnExit> = returns
        .iter()
        .map(|r| {
            let written = r.written.contains(&fact.parameter)
                || r.guarded.iter().any(|(guard_rel, ps)| {
                    ps.contains(&fact.parameter) && fact.relation.implies(*guard_rel)
                })
                || r.ret_rels
                    .iter()
                    .any(|ret_rel| ret_rel.implies(fact.relation.negated()));
            crate::return_correlated_write::ReturnExit {
                written,
                ret_val: r.ret_val,
            }
        })
        .collect();
    crate::return_correlated_write::body_confirms(true, true, &exits, fact.relation)
}

fn infer_intra_tu_write_summaries(
    functions: &BTreeMap<String, &Value>,
    defined: &BTreeSet<String>,
    contracts: &ResourceContracts,
) -> (
    BTreeMap<String, IntraTuWriteSummary>,
    BTreeMap<String, Vec<qcore_schemas::relational_post::WrittenOnReturn>>,
) {
    let mut summaries = BTreeMap::new();
    let mut confirmed_written: BTreeMap<
        String,
        Vec<qcore_schemas::relational_post::WrittenOnReturn>,
    > = BTreeMap::new();
    for _pass in 0..6 {
        let prev = summaries.clone();
        let prev_confirmed = confirmed_written.clone();
        for (name, decl) in functions {
            let name = name.as_str();
            // Resource contracts remain authoritative for write/init and
            // return-status facts (`unconditional_writes`,
            // `return_correlated_writes`, `const_return`, `possible_returns`).
            // `.qv` contracts cannot express finite constant-value domains for
            // pointer out-params (e.g. `*plugin_type ∈ {2, 4}` when `ret != NULL`),
            // so `return_correlated_const_writes` is still derived directly from
            // the TU's AST body even when a helper has a resource contract.
            let has_contract = contracts.functions().contains_key(name)
                || contracts.relational_contract(name).is_some()
                || contracts.retaining_contract(name).is_some();
            let Some(body) = kids(decl).find(|n| kind(n) == "CompoundStmt") else {
                continue;
            };
            let params: Vec<&Value> = kids(decl).filter(|n| kind(n) == "ParmVarDecl").collect();
            let arity = params.len();
            let variadic = decl["variadic"].as_bool().unwrap_or(false);
            let declared_written = contracts.standing_written_on_return(name, arity);
            let has_contract = has_contract || declared_written.is_some();
            let mut assigned = BTreeSet::new();
            reassigned_direct_ids(body, &mut assigned);
            if defined.contains(name)
                && let Some(declared_facts) = declared_written
            {
                let empty_ptr_params = BTreeMap::new();
                let base_ctx = IntraTuWalkCtx {
                    ptr_params: &empty_ptr_params,
                    prev_summaries: &prev,
                    prev_confirmed: &prev_confirmed,
                    defined,
                    contracts,
                };
                let kept: Vec<_> = declared_facts
                    .iter()
                    .copied()
                    .filter(|&fact| {
                        check_defined_written_on_return_fact(
                            body, &params, &assigned, fact, base_ctx,
                        )
                    })
                    .collect();
                if kept.is_empty() {
                    confirmed_written.remove(name);
                } else {
                    confirmed_written.insert(name.to_owned(), kept);
                }
            }
            let mut ptr_params = BTreeMap::new();
            for (idx, param) in params.iter().enumerate() {
                let Some(id) = param["id"].as_str() else {
                    continue;
                };
                if qual(param).contains('*') && !assigned.contains(id) {
                    ptr_params.insert(id.to_owned(), idx);
                }
            }
            if ptr_params.is_empty() {
                continue;
            }
            let param_id_set: BTreeSet<String> = params
                .iter()
                .filter_map(|p| p["id"].as_str().map(ToOwned::to_owned))
                .collect();
            let writes_only_params =
                body_writes_only_locals_and_params(body, &param_id_set, contracts);
            if contains_goto_or_label(body) {
                if has_contract {
                    continue;
                }
                let mut unconditional = BTreeSet::new();
                collect_unconditional_prefix_writes(body, &ptr_params, &mut unconditional);
                if has_only_trailing_or_no_return(body) {
                    collect_unconditional_suffix_writes(body, &ptr_params, &mut unconditional);
                }
                if !unconditional.is_empty() || writes_only_params.is_some() {
                    summaries.insert(
                        name.to_owned(),
                        IntraTuWriteSummary {
                            arity,
                            variadic,
                            unconditional_writes: unconditional,
                            return_correlated_writes: Vec::new(),
                            return_correlated_const_writes: Vec::new(),
                            const_return: None,
                            possible_returns: None,
                            return_lower_bound: None,
                            writes_only_params,
                        },
                    );
                }
                continue;
            }
            let mut returns: Vec<IntraTuReturn> = Vec::new();
            let mut pending_labels = BTreeMap::new();
            let mut end = WritePathState {
                admitted: guard_decls(params.iter().copied(), body)
                    .into_iter()
                    .filter(|(_, decl)| crate::status_witness::admitted(*decl))
                    .map(|(id, _)| id)
                    .collect(),
                ..WritePathState::default()
            };
            let walk_ctx = IntraTuWalkCtx {
                ptr_params: &ptr_params,
                prev_summaries: &prev,
                prev_confirmed: &prev_confirmed,
                defined,
                contracts,
            };
            walk_intra_tu_writes(body, &walk_ctx, &mut end, &mut returns, &mut pending_labels);
            if !end.returned {
                returns.push(IntraTuReturn {
                    written: end.written.clone(),
                    ret_val: None,
                    guarded: Vec::new(),
                    ret_rels: Vec::new(),
                    written_consts: end.written_consts.clone(),
                    guarded_consts: Vec::new(),
                });
            }
            if returns.is_empty() {
                continue;
            }
            let possible_returns = if !has_contract && returns.iter().all(|r| r.ret_val.is_some()) {
                let set: BTreeSet<i64> = returns.iter().filter_map(|r| r.ret_val).collect();
                if set.is_empty() { None } else { Some(set) }
            } else {
                None
            };
            let const_return = possible_returns
                .as_ref()
                .filter(|s| s.len() == 1)
                .and_then(|s| s.iter().next().copied());
            let return_lower_bound = if end.returned {
                compute_return_lower_bound(body)
            } else {
                None
            };
            let mut summary = IntraTuWriteSummary {
                arity,
                variadic,
                unconditional_writes: BTreeSet::new(),
                return_correlated_writes: Vec::new(),
                return_correlated_const_writes: Vec::new(),
                const_return,
                possible_returns,
                return_lower_bound,
                writes_only_params,
            };
            for &idx in ptr_params.values() {
                if !has_contract {
                    if returns.iter().all(|r| r.written.contains(&idx)) {
                        summary.unconditional_writes.insert(idx);
                    } else {
                        for relation in [
                            ReturnRelation::new(RelationOp::Eq, 0),
                            ReturnRelation::new(RelationOp::Eq, 1),
                            ReturnRelation::new(RelationOp::Ne, 0),
                            ReturnRelation::new(RelationOp::Ne, -1),
                            ReturnRelation::new(RelationOp::Ge, 0),
                        ] {
                            let mut matched_known = false;
                            let mut matched_unknown_write = false;
                            let mut matched_guarded = false;
                            let mut saw_excluded_constant = false;
                            let mut all_satisfying_write = true;
                            for r in &returns {
                                match r.ret_val {
                                    Some(v) => {
                                        if relation.holds(v.into()) {
                                            matched_known = true;
                                            if !r.written.contains(&idx) {
                                                all_satisfying_write = false;
                                                break;
                                            }
                                        } else {
                                            saw_excluded_constant = true;
                                        }
                                    }
                                    None => {
                                        if r.written.contains(&idx) {
                                            matched_unknown_write = true;
                                        } else if r.guarded.iter().any(|(guard_rel, params)| {
                                            params.contains(&idx) && relation.implies(*guard_rel)
                                        }) {
                                            matched_guarded = true;
                                        } else if r
                                            .ret_rels
                                            .iter()
                                            .any(|ret_rel| ret_rel.implies(relation.negated()))
                                        {
                                            saw_excluded_constant = true;
                                        } else {
                                            all_satisfying_write = false;
                                            break;
                                        }
                                    }
                                }
                            }
                            if all_satisfying_write
                                && (matched_known
                                    || matched_guarded
                                    || (matched_unknown_write && saw_excluded_constant))
                            {
                                summary.return_correlated_writes.push((idx, relation));
                            }
                        }
                    }
                }
                for relation in [
                    ReturnRelation::new(RelationOp::Eq, 0),
                    ReturnRelation::new(RelationOp::Eq, 1),
                    ReturnRelation::new(RelationOp::Ne, 0),
                    ReturnRelation::new(RelationOp::Ne, -1),
                    ReturnRelation::new(RelationOp::Ge, 0),
                ] {
                    let mut matched_known = false;
                    let mut matched_unknown_write = false;
                    let mut matched_guarded = false;
                    let mut saw_excluded_constant = false;
                    let mut all_satisfying_const = true;
                    let mut acc: BTreeSet<i64> = BTreeSet::new();
                    for r in &returns {
                        match r.ret_val {
                            Some(v) => {
                                if relation.holds(v.into()) {
                                    matched_known = true;
                                    if let Some(vals) = r.written_consts.get(&idx) {
                                        acc.extend(vals.iter().copied());
                                    } else {
                                        all_satisfying_const = false;
                                        break;
                                    }
                                } else {
                                    saw_excluded_constant = true;
                                }
                            }
                            None => {
                                if let Some(vals) = r.written_consts.get(&idx) {
                                    matched_unknown_write = true;
                                    acc.extend(vals.iter().copied());
                                } else if let Some((_, _, vals)) =
                                    r.guarded_consts.iter().find(|(guard_rel, p, _)| {
                                        *p == idx && relation.implies(*guard_rel)
                                    })
                                {
                                    matched_guarded = true;
                                    acc.extend(vals.iter().copied());
                                } else {
                                    all_satisfying_const = false;
                                    break;
                                }
                            }
                        }
                    }
                    if all_satisfying_const
                        && !acc.is_empty()
                        && acc.len() <= MAX_FINITE_CONST_VALUES
                        && (matched_known
                            || matched_guarded
                            || (matched_unknown_write && saw_excluded_constant))
                    {
                        summary
                            .return_correlated_const_writes
                            .push((idx, relation, acc));
                    }
                }
            }
            if !summary.unconditional_writes.is_empty()
                || !summary.return_correlated_writes.is_empty()
                || !summary.return_correlated_const_writes.is_empty()
                || summary.const_return.is_some()
                || summary.return_lower_bound.is_some()
                || summary.writes_only_params.is_some()
            {
                summaries.insert(name.to_owned(), summary);
            }
        }
        if summaries == prev && confirmed_written == prev_confirmed {
            break;
        }
    }
    (summaries, confirmed_written)
}

/// Card OUT-PARAM-WRITTEN-BODY-CHECK: per-path write state while checking
/// whether a defining unit's body stores through a declared `resource_written(p)`
/// parameter on every normal return path.
#[derive(Clone, Copy, Debug, Default)]
struct WrittenBodyState {
    written: bool,
    returned: bool,
}

impl WrittenBodyState {
    fn join(&mut self, other: Self) {
        match (self.returned, other.returned) {
            (true, true) | (false, true) => {}
            (true, false) => *self = other,
            (false, false) => {
                self.written = self.written && other.written;
            }
        }
    }
}

struct WrittenBodyContext<'a> {
    target_id: &'a str,
    pointee_type: Option<&'a str>,
    functions: &'a BTreeMap<String, &'a Value>,
    contracts: &'a ResourceContracts,
    intra_tu_writes: &'a BTreeMap<String, IntraTuWriteSummary>,
    prev_confirmed: &'a BTreeMap<String, BTreeSet<usize>>,
}

/// Card OUT-PARAM-WRITTEN-BODY-CHECK: for every function defined in this
/// translation unit, checks each declared `resource_written(p)` parameter
/// against the function's own body.
///
/// Returns an entry for every function defined in `functions`; its set
/// contains only those declared `resource_written` parameter indices confirmed
/// to store through `p` on every normal return path (directly `*p = ...`, via
/// full-object `memset`/`memcpy`, or by passing `p` to another confirmed or
/// external standing written position). Any declared written parameter absent
/// from its function's set is withdrawn fail-closed.
fn verify_declared_written_bodies(
    functions: &BTreeMap<String, &Value>,
    contracts: &ResourceContracts,
    intra_tu_writes: &BTreeMap<String, IntraTuWriteSummary>,
) -> BTreeMap<String, BTreeSet<usize>> {
    let mut confirmed: BTreeMap<String, BTreeSet<usize>> = functions
        .keys()
        .map(|name| (name.clone(), BTreeSet::new()))
        .collect();

    // Least fixed point: starts empty so recursive or mutually recursive
    // callees can never self-justify an unwritten parameter.
    for _pass in 0..8 {
        let prev = confirmed.clone();
        for (name, decl) in functions {
            let name = name.as_str();
            if contracts.relational_contract(name).is_some() {
                continue;
            }
            let declared = contracts.functions().get(name).or_else(|| {
                contracts
                    .retaining_contract(name)
                    .filter(|retaining| !retaining.references_withdrawn)
                    .map(|retaining| &retaining.contract)
            });
            let Some(contract) = declared else {
                continue;
            };
            if contract.written.is_empty() {
                continue;
            }
            let Some(body) = kids(decl).find(|n| kind(n) == "CompoundStmt") else {
                continue;
            };
            let params: Vec<&Value> = kids(decl).filter(|n| kind(n) == "ParmVarDecl").collect();
            if params.len() != contract.parameters.len() {
                continue;
            }
            let mut assigned = BTreeSet::new();
            reassigned_direct_ids(body, &mut assigned);
            let mut verified = BTreeSet::new();
            for &idx in &contract.written {
                let Some(param) = params.get(idx) else {
                    continue;
                };
                let Some(target_id) = param["id"].as_str() else {
                    continue;
                };
                let param_qual = qual(param);
                if !param_qual.contains('*') || assigned.contains(target_id) {
                    continue;
                }
                let pointee_type = pointee_qual_type(&param_qual);
                let ctx = WrittenBodyContext {
                    target_id,
                    pointee_type: pointee_type.as_deref(),
                    functions,
                    contracts,
                    intra_tu_writes,
                    prev_confirmed: &prev,
                };
                if body_writes_param_on_every_return(body, &ctx) {
                    verified.insert(idx);
                }
            }
            confirmed.insert(name.to_owned(), verified);
        }
        if confirmed == prev {
            break;
        }
    }
    confirmed
}

fn pointee_qual_type(ptr_qual: &str) -> Option<String> {
    let trimmed = ptr_qual.trim();
    let stripped = trimmed
        .strip_suffix("const")
        .or_else(|| trimmed.strip_suffix("restrict"))
        .map(str::trim)
        .unwrap_or(trimmed);
    stripped.strip_suffix('*').map(|s| s.trim().to_owned())
}

fn exact_param_id(node: &Value, target_id: &str) -> bool {
    let mut node = strip(node);
    while kind(node) == "ImplicitCastExpr"
        && matches!(node["castKind"].as_str(), Some("LValueToRValue" | "NoOp"))
    {
        match kids(node).next() {
            Some(inner) => node = strip(inner),
            None => return false,
        }
    }
    decl_ref(node).is_some_and(|(id, _, _)| id == target_id)
}

fn bitcast_param_id(node: &Value, target_id: &str) -> bool {
    let mut node = strip(node);
    while kind(node) == "ImplicitCastExpr"
        && matches!(
            node["castKind"].as_str(),
            Some("LValueToRValue" | "NoOp" | "BitCast")
        )
    {
        match kids(node).next() {
            Some(inner) => node = strip(inner),
            None => return false,
        }
    }
    decl_ref(node).is_some_and(|(id, _, _)| id == target_id)
}

fn full_pointee_size_arg(size_arg: &Value, target_id: &str, pointee_type: Option<&str>) -> bool {
    let arg = operand(size_arg);
    if kind(arg) == "UnaryExprOrTypeTraitExpr" && arg["name"].as_str() == Some("sizeof") {
        if let Some(inner) = kids(arg).next() {
            let inner = strip(inner);
            if kind(inner) == "UnaryOperator"
                && inner["opcode"] == "*"
                && let Some(ptr) = kids(inner).next()
                && exact_param_id(ptr, target_id)
            {
                return true;
            }
        }
        if let Some(arg_ty) = arg["argType"]["qualType"].as_str()
            && let Some(pointee) = pointee_type
            && normalize_c_type(arg_ty) == normalize_c_type(pointee)
        {
            return true;
        }
    }
    false
}

/// Non-null guard on the SPECIFIC target parameter `target_id` only.
/// Under `resource_written(p)` (§C04.2), `p` is guaranteed non-null when the
/// caller passes `&x`, so `if (p != NULL)` / `if (p)` always takes the `then`
/// arm and `if (p == NULL)` / `if (!p)` always takes the `else` arm. Guards on
/// any OTHER pointer parameter return `None` so both arms are explored.
fn nonnull_single_param_guard(cond: &Value, target_id: &str) -> Option<bool> {
    let value = status_operand(cond);
    if kind(value) == "UnaryOperator" && value["opcode"] == "!" {
        return kids(value)
            .next()
            .and_then(|inner| nonnull_single_param_guard(inner, target_id))
            .map(|b| !b);
    }
    if decl_ref(value).is_some_and(|(id, _, _)| id == target_id) {
        return Some(true);
    }
    if kind(value) == "BinaryOperator"
        && let [left, right] = crate::typed_c_ast::children(value)
    {
        let op = value["opcode"].as_str()?;
        let is_target_null = (decl_ref(status_operand(left))
            .is_some_and(|(id, _, _)| id == target_id)
            && is_null_expr(right))
            || (decl_ref(status_operand(right)).is_some_and(|(id, _, _)| id == target_id)
                && is_null_expr(left));
        if is_target_null {
            return match op {
                "!=" => Some(true),
                "==" => Some(false),
                _ => None,
            };
        }
    }
    None
}

fn contains_indirect_goto(node: &Value) -> bool {
    if kind(node) == "IndirectGotoStmt" {
        return true;
    }
    crate::typed_c_ast::children(node)
        .iter()
        .any(contains_indirect_goto)
}

fn call_writes_target_param(
    node: &Value,
    arguments: &[Value],
    ctx: &WrittenBodyContext<'_>,
) -> bool {
    let Some(callee) = callee_name(node) else {
        return false;
    };
    if matches!(callee.as_str(), "memset" | "memcpy")
        && arguments.len() == 3
        && bitcast_param_id(&arguments[0], ctx.target_id)
        && full_pointee_size_arg(&arguments[2], ctx.target_id, ctx.pointee_type)
    {
        return true;
    }
    if ctx.contracts.relational_contract(&callee).is_some() {
        return false;
    }
    let declared = ctx.contracts.functions().get(&callee).or_else(|| {
        ctx.contracts
            .retaining_contract(&callee)
            .filter(|retaining| !retaining.references_withdrawn)
            .map(|retaining| &retaining.contract)
    });
    if let Some(contract) = declared {
        if contract.parameters.len() != arguments.len() {
            return false;
        }
        for (arg_idx, arg) in arguments.iter().enumerate() {
            if !exact_param_id(arg, ctx.target_id) {
                continue;
            }
            if out_mode(contract.parameters.get(arg_idx)) {
                return true;
            }
            if contract.writes_on_every_return(arg_idx)
                && written_clause_stands(
                    ctx.functions.contains_key(&callee),
                    ctx.prev_confirmed
                        .get(&callee)
                        .is_some_and(|confirmed| confirmed.contains(&arg_idx)),
                )
            {
                return true;
            }
        }
        return false;
    }
    if let Some(summary) = ctx.intra_tu_writes.get(&callee)
        && (if summary.variadic {
            arguments.len() >= summary.arity
        } else {
            arguments.len() == summary.arity
        })
    {
        for &p in &summary.unconditional_writes {
            if arguments
                .get(p)
                .is_some_and(|arg| exact_param_id(arg, ctx.target_id))
            {
                return true;
            }
        }
    }
    false
}

fn stmt_directly_writes_target(stmt: &Value, ctx: &WrittenBodyContext<'_>) -> bool {
    match (kind(stmt), crate::typed_c_ast::children(stmt)) {
        ("BinaryOperator", [left, _]) if stmt["opcode"] == "=" => {
            let lhs = strip(left);
            kind(lhs) == "UnaryOperator"
                && lhs["opcode"] == "*"
                && kids(lhs)
                    .next()
                    .is_some_and(|inner| exact_param_id(inner, ctx.target_id))
        }
        ("CallExpr", [_, arguments @ ..]) => call_writes_target_param(stmt, arguments, ctx),
        _ => false,
    }
}

fn body_writes_param_on_every_return(body: &Value, ctx: &WrittenBodyContext<'_>) -> bool {
    if contains_indirect_goto(body) {
        return false;
    }
    if contains_goto_or_label(body) {
        // Fail-closed on unmodeled goto/label control flow: confirm only if
        // the parameter is unconditionally written in the straight-line prefix
        // before any control-flow statement, goto, label, or return, or in the
        // straight-line suffix of a body with no early returns.
        for stmt in crate::typed_c_ast::children(body) {
            if is_control_flow_stmt(stmt) {
                break;
            }
            if stmt_directly_writes_target(stmt, ctx) {
                return true;
            }
        }
        if has_only_trailing_or_no_return(body) {
            let stmts = crate::typed_c_ast::children(body);
            let slice = if stmts.last().is_some_and(|s| kind(s) == "ReturnStmt") {
                &stmts[..stmts.len() - 1]
            } else {
                stmts
            };
            for stmt in slice.iter().rev() {
                if kind(stmt) == "LabelStmt" {
                    if let Some(inner) = crate::typed_c_ast::children(stmt).last()
                        && !is_control_flow_stmt(inner)
                        && stmt_directly_writes_target(inner, ctx)
                    {
                        return true;
                    }
                    break;
                }
                if is_control_flow_stmt(stmt) {
                    break;
                }
                if stmt_directly_writes_target(stmt, ctx) {
                    return true;
                }
            }
        }
        return false;
    }
    let mut returns = Vec::new();
    let mut state = WrittenBodyState::default();
    walk_declared_written_body(body, ctx, &mut state, &mut returns);
    if !state.returned {
        returns.push(state.written);
    }
    !returns.is_empty() && returns.iter().all(|&w| w)
}

fn walk_declared_written_body(
    node: &Value,
    ctx: &WrittenBodyContext<'_>,
    state: &mut WrittenBodyState,
    returns: &mut Vec<bool>,
) {
    if state.returned {
        return;
    }
    let children = crate::typed_c_ast::children(node);
    match (kind(node), children) {
        ("BinaryOperator", [left, right]) if node["opcode"] == "=" => {
            walk_declared_written_body(right, ctx, state, returns);
            if state.returned {
                return;
            }
            let lhs = strip(left);
            if kind(lhs) == "UnaryOperator"
                && lhs["opcode"] == "*"
                && kids(lhs)
                    .next()
                    .is_some_and(|inner| exact_param_id(inner, ctx.target_id))
            {
                state.written = true;
            }
        }
        ("BinaryOperator", [first, rest @ ..])
            if matches!(node["opcode"].as_str(), Some("&&" | "||")) =>
        {
            walk_declared_written_body(first, ctx, state, returns);
            for operand in rest {
                let skipped = *state;
                walk_declared_written_body(operand, ctx, state, returns);
                state.join(skipped);
            }
        }
        ("ConditionalOperator", [test, yes, no]) => {
            walk_declared_written_body(test, ctx, state, returns);
            let mut other = *state;
            walk_declared_written_body(yes, ctx, state, returns);
            walk_declared_written_body(no, ctx, &mut other, returns);
            state.join(other);
        }
        ("CallExpr", [callee_expr, arguments @ ..]) => {
            for arg in arguments {
                walk_declared_written_body(arg, ctx, state, returns);
                if state.returned {
                    return;
                }
            }
            if call_writes_target_param(node, arguments, ctx) {
                state.written = true;
            }
            if matches!(
                callee_name(node).as_deref(),
                Some(
                    "exit"
                        | "_exit"
                        | "_Exit"
                        | "quick_exit"
                        | "thrd_exit"
                        | "abort"
                        | "__assert_fail"
                        | "pthread_exit"
                )
            ) || qual(callee_expr).contains("noreturn")
            {
                state.returned = true;
            }
        }
        ("ReturnStmt", []) => {
            returns.push(state.written);
            state.returned = true;
        }
        ("ReturnStmt", [expr]) => {
            walk_declared_written_body(expr, ctx, state, returns);
            if !state.returned {
                returns.push(state.written);
                state.returned = true;
            }
        }
        ("IfStmt", [cond, then_branch]) => {
            walk_declared_written_body(cond, ctx, state, returns);
            if state.returned {
                return;
            }
            match nonnull_single_param_guard(cond, ctx.target_id) {
                Some(true) => walk_declared_written_body(then_branch, ctx, state, returns),
                Some(false) => {}
                None => {
                    let mut then_state = *state;
                    walk_declared_written_body(then_branch, ctx, &mut then_state, returns);
                    state.join(then_state);
                }
            }
        }
        ("IfStmt", [cond, then_branch, else_branch]) => {
            walk_declared_written_body(cond, ctx, state, returns);
            if state.returned {
                return;
            }
            match nonnull_single_param_guard(cond, ctx.target_id) {
                Some(true) => walk_declared_written_body(then_branch, ctx, state, returns),
                Some(false) => walk_declared_written_body(else_branch, ctx, state, returns),
                None => {
                    let mut then_state = *state;
                    let mut else_state = *state;
                    walk_declared_written_body(then_branch, ctx, &mut then_state, returns);
                    walk_declared_written_body(else_branch, ctx, &mut else_state, returns);
                    then_state.join(else_state);
                    *state = then_state;
                }
            }
        }
        ("WhileStmt", [cond, body]) => {
            let always_true =
                signed_int_literal(cond).is_some_and(|v| v != 0) && !contains_break_stmt(body);
            walk_declared_written_body(cond, ctx, state, returns);
            if state.returned {
                return;
            }
            let mut inner = *state;
            walk_declared_written_body(body, ctx, &mut inner, returns);
            if always_true {
                state.returned = true;
            }
        }
        ("WhileStmt" | "ForStmt" | "DoStmt" | "SwitchStmt", _) => {
            // Fail-closed: do not credit writes that only happen inside loops
            // or switches, while recording any `return` inside them with the
            // pre-statement written state.
            let mut inner = *state;
            for child in children {
                walk_declared_written_body(child, ctx, &mut inner, returns);
            }
        }
        _ => {
            for child in children {
                walk_declared_written_body(child, ctx, state, returns);
            }
        }
    }
}

fn reassigned_direct_ids(node: &Value, out: &mut BTreeSet<String>) {
    match kind(node) {
        "BinaryOperator" | "CompoundAssignOperator"
            if matches!(
                node["opcode"].as_str(),
                Some("=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=")
            ) =>
        {
            if let Some(lhs) = kids(node).next()
                && let Some((id, _, _)) = decl_ref(operand(lhs))
            {
                out.insert(id.to_owned());
            }
        }
        "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--" | "&")) => {
            if let Some(inner) = kids(node).next()
                && let Some((id, _, _)) = decl_ref(operand(inner))
            {
                out.insert(id.to_owned());
            }
        }
        _ => {}
    }
    for child in crate::typed_c_ast::children(node) {
        reassigned_direct_ids(child, out);
    }
}

fn contains_goto_or_label(node: &Value) -> bool {
    if matches!(kind(node), "GotoStmt" | "IndirectGotoStmt" | "LabelStmt") {
        return true;
    }
    crate::typed_c_ast::children(node)
        .iter()
        .any(contains_goto_or_label)
}

/// Whether `node` contains a `CaseStmt` or `DefaultStmt` belonging to the
/// enclosing `SwitchStmt` (without crossing into a nested `SwitchStmt`).
fn contains_switch_label(node: &Value) -> bool {
    match kind(node) {
        "CaseStmt" | "DefaultStmt" => true,
        "SwitchStmt" => false,
        _ => crate::typed_c_ast::children(node)
            .iter()
            .any(contains_switch_label),
    }
}

fn contains_return_stmt(node: &Value) -> bool {
    if kind(node) == "ReturnStmt" {
        return true;
    }
    crate::typed_c_ast::children(node)
        .iter()
        .any(contains_return_stmt)
}

fn direct_param_deref_write(node: &Value, ptr_params: &BTreeMap<String, usize>) -> Option<usize> {
    let node = strip(node);
    if kind(node) == "BinaryOperator"
        && node["opcode"] == "="
        && let [left, _] = crate::typed_c_ast::children(node)
    {
        let lhs = strip(left);
        if kind(lhs) == "UnaryOperator"
            && lhs["opcode"] == "*"
            && let Some(inner) = kids(lhs).next()
        {
            return whole_param(inner, ptr_params);
        }
    }
    None
}

fn is_control_flow_stmt(node: &Value) -> bool {
    matches!(
        kind(node),
        "IfStmt"
            | "WhileStmt"
            | "ForStmt"
            | "DoStmt"
            | "SwitchStmt"
            | "ReturnStmt"
            | "GotoStmt"
            | "IndirectGotoStmt"
            | "LabelStmt"
    ) || contains_goto_or_label(node)
        || contains_return_stmt(node)
}

fn collect_unconditional_prefix_writes(
    body: &Value,
    ptr_params: &BTreeMap<String, usize>,
    out: &mut BTreeSet<usize>,
) {
    for stmt in crate::typed_c_ast::children(body) {
        if is_control_flow_stmt(stmt) {
            break;
        }
        if let Some(idx) = direct_param_deref_write(stmt, ptr_params) {
            out.insert(idx);
        }
    }
}

fn has_only_trailing_or_no_return(body: &Value) -> bool {
    let stmts = crate::typed_c_ast::children(body);
    let prefix = if stmts.last().is_some_and(|s| kind(s) == "ReturnStmt") {
        &stmts[..stmts.len() - 1]
    } else {
        stmts
    };
    !prefix.iter().any(contains_return_stmt)
}

fn collect_unconditional_suffix_writes(
    body: &Value,
    ptr_params: &BTreeMap<String, usize>,
    out: &mut BTreeSet<usize>,
) {
    let stmts = crate::typed_c_ast::children(body);
    let slice = if stmts.last().is_some_and(|s| kind(s) == "ReturnStmt") {
        &stmts[..stmts.len() - 1]
    } else {
        stmts
    };
    for stmt in slice.iter().rev() {
        if kind(stmt) == "LabelStmt" {
            if let Some(inner) = crate::typed_c_ast::children(stmt).last()
                && let Some(idx) = direct_param_deref_write(inner, ptr_params)
            {
                out.insert(idx);
            }
            break;
        }
        if is_control_flow_stmt(stmt) {
            break;
        }
        if let Some(idx) = direct_param_deref_write(stmt, ptr_params) {
            out.insert(idx);
        }
    }
}

fn nonnull_param_guard(cond: &Value, ptr_params: &BTreeMap<String, usize>) -> Option<bool> {
    let value = status_operand(cond);
    if kind(value) == "UnaryOperator" && value["opcode"] == "!" {
        return kids(value)
            .next()
            .and_then(|inner| nonnull_param_guard(inner, ptr_params))
            .map(|b| !b);
    }
    if let Some((id, _, _)) = decl_ref(value)
        && ptr_params.contains_key(id)
    {
        return Some(true);
    }
    if kind(value) == "BinaryOperator"
        && let [left, right] = crate::typed_c_ast::children(value)
    {
        let op = value["opcode"].as_str()?;
        let is_param_null = (decl_ref(status_operand(left))
            .is_some_and(|(id, _, _)| ptr_params.contains_key(id))
            && is_null_expr(right))
            || (decl_ref(status_operand(right))
                .is_some_and(|(id, _, _)| ptr_params.contains_key(id))
                && is_null_expr(left));
        if is_param_null {
            return match op {
                "!=" => Some(true),
                "==" => Some(false),
                _ => None,
            };
        }
    }
    None
}

fn contains_break_stmt(node: &Value) -> bool {
    if kind(node) == "BreakStmt" {
        return true;
    }
    if matches!(
        kind(node),
        "WhileStmt" | "ForStmt" | "DoStmt" | "SwitchStmt"
    ) {
        return false;
    }
    crate::typed_c_ast::children(node)
        .iter()
        .any(contains_break_stmt)
}

/// The parameter `node` reads under its own type: through `*(char *) out` a
/// function stores one byte of the caller's object, not the object.
fn whole_param(node: &Value, ptr_params: &BTreeMap<String, usize>) -> Option<usize> {
    let mut node = strip(node);
    while kind(node) == "ImplicitCastExpr" {
        node = strip(kids(node).next()?);
    }
    let (id, _, _) = decl_ref(node)?;
    ptr_params.get(id).copied()
}

fn is_int_or_ptr_type(node: &Value) -> bool {
    let q = qual(node);
    if IntType::of_spelling(&q).is_some() || q.contains('*') {
        return true;
    }
    node["type"]["desugaredQualType"]
        .as_str()
        .is_some_and(|t| IntType::of_spelling(t).is_some() || t.contains('*'))
}

fn var_relation_cond(cond: &Value) -> Option<(String, ReturnRelation)> {
    let value = status_operand(cond);
    if kind(value) == "UnaryOperator"
        && value["opcode"] == "!"
        && let Some(inner) = kids(value).next()
    {
        let inner = status_operand(inner);
        if is_int_or_ptr_type(inner)
            && let Some((id, _, _)) = decl_ref(inner)
        {
            return Some((id.to_owned(), ReturnRelation::new(RelationOp::Eq, 0)));
        }
    }
    if is_int_or_ptr_type(value)
        && let Some((id, _, _)) = decl_ref(value)
    {
        return Some((id.to_owned(), ReturnRelation::new(RelationOp::Ne, 0)));
    }
    if kind(value) == "BinaryOperator"
        && let [left, right] = crate::typed_c_ast::children(value)
        && let Some(op) = value["opcode"].as_str().and_then(RelationOp::from_c)
    {
        if let Some(c) = signed_int_literal(right).or_else(|| is_null_expr(right).then_some(0))
            && comparison_is_exact(left, op, c)
            && let Some((id, _, _)) = decl_ref(status_operand(left))
        {
            return Some((id.to_owned(), ReturnRelation::new(op, c)));
        }
        if let Some(c) = signed_int_literal(left).or_else(|| is_null_expr(left).then_some(0))
            && comparison_is_exact(right, op, c)
            && let Some((id, _, _)) = decl_ref(status_operand(right))
        {
            return Some((id.to_owned(), ReturnRelation::new(flip_relation(op), c)));
        }
    }
    None
}

fn call_relation_writes_on_edge(cond: &Value, truth: bool, ctx: &IntraTuWalkCtx<'_>) -> Vec<usize> {
    let ptr_params = ctx.ptr_params;
    let prev_summaries = ctx.prev_summaries;
    let contracts = ctx.contracts;
    let value = status_operand(cond);
    let (call_node, edge) = if kind(value) == "BinaryOperator"
        && let [left, right] = crate::typed_c_ast::children(value)
        && let Some(op) = value["opcode"].as_str().and_then(RelationOp::from_c)
    {
        if let Some(c) = signed_int_literal(right)
            && comparison_is_exact(left, op, c)
        {
            let rel = ReturnRelation::new(op, c);
            (
                status_operand(left),
                if truth { rel } else { rel.negated() },
            )
        } else if let Some(c) = signed_int_literal(left)
            && comparison_is_exact(right, op, c)
        {
            let rel = ReturnRelation::new(flip_relation(op), c);
            (
                status_operand(right),
                if truth { rel } else { rel.negated() },
            )
        } else {
            return Vec::new();
        }
    } else {
        return Vec::new();
    };
    if kind(call_node) != "CallExpr" {
        return Vec::new();
    }
    let Some(callee) = callee_name(call_node) else {
        return Vec::new();
    };
    if contracts.refuted_by_body().contains_key(&callee) {
        return Vec::new();
    }
    let arguments = &crate::typed_c_ast::children(call_node)[1..];
    let mut out = Vec::new();
    if let Some(facts) = effective_written_on_return(
        contracts,
        ctx.defined,
        ctx.prev_confirmed,
        &callee,
        arguments.len(),
    ) {
        for fact in facts {
            if edge.implies(fact.relation)
                && let Some(arg) = arguments.get(fact.parameter)
                && let Some(pidx) = whole_param(arg, ptr_params)
            {
                out.push(pidx);
            }
        }
    }
    if let Some(retaining) = contracts
        .retaining_contract(&callee)
        .filter(|r| !r.references_withdrawn && r.contract.parameters.len() == arguments.len())
    {
        for derived in &retaining.derived_outs {
            if let Some(rel) = derived.nonnull_on_return
                && edge.implies(rel)
                && let Some(arg) = arguments.get(derived.slot)
                && let Some(pidx) = whole_param(arg, ptr_params)
            {
                out.push(pidx);
            }
        }
    }
    if let Some(relational) = contracts.relational_contract(&callee)
        && relational.withdrawn.is_none()
        && let Some(contract) = relational.select(edge)
    {
        for (i, arg) in arguments.iter().enumerate() {
            if out_mode(contract.parameters.get(i))
                && let Some(pidx) = whole_param(arg, ptr_params)
            {
                out.push(pidx);
            }
        }
    }
    if let Some(summary) = prev_summaries.get(&callee)
        && (if summary.variadic {
            arguments.len() >= summary.arity
        } else {
            arguments.len() == summary.arity
        })
    {
        for &(p, rel) in &summary.return_correlated_writes {
            if edge.implies(rel)
                && let Some(arg) = arguments.get(p)
                && let Some(pidx) = whole_param(arg, ptr_params)
            {
                out.push(pidx);
            }
        }
    }
    out
}

fn record_intra_tu_call_var_guard(
    id: &str,
    rhs: &Value,
    ctx: &IntraTuWalkCtx<'_>,
    state: &mut WritePathState,
) {
    let ptr_params = ctx.ptr_params;
    let prev_summaries = ctx.prev_summaries;
    let contracts = ctx.contracts;
    let call = strip(rhs);
    if kind(call) != "CallExpr" || !state.admitted.contains(id) {
        return;
    }
    let Some(callee) = callee_name(call) else {
        return;
    };
    if contracts.refuted_by_body().contains_key(&callee) {
        return;
    }
    let arguments = &crate::typed_c_ast::children(call)[1..];
    if let Some(facts) = effective_written_on_return(
        contracts,
        ctx.defined,
        ctx.prev_confirmed,
        &callee,
        arguments.len(),
    ) {
        for fact in facts {
            if let Some(arg) = arguments.get(fact.parameter)
                && let Some(pidx) = whole_param(arg, ptr_params)
            {
                state
                    .var_guarded
                    .entry((id.to_owned(), fact.relation))
                    .or_default()
                    .insert(pidx);
            }
        }
    }
    if let Some(retaining) = contracts
        .retaining_contract(&callee)
        .filter(|r| !r.references_withdrawn && r.contract.parameters.len() == arguments.len())
    {
        for derived in &retaining.derived_outs {
            if let Some(rel) = derived.nonnull_on_return
                && let Some(arg) = arguments.get(derived.slot)
                && let Some(pidx) = whole_param(arg, ptr_params)
            {
                state
                    .var_guarded
                    .entry((id.to_owned(), rel))
                    .or_default()
                    .insert(pidx);
            }
        }
    }
    if let Some(relational) = contracts.relational_contract(&callee)
        && relational.withdrawn.is_none()
    {
        for class in &relational.classes {
            for (i, arg) in arguments.iter().enumerate() {
                if out_mode(class.contract.parameters.get(i))
                    && let Some(pidx) = whole_param(arg, ptr_params)
                {
                    state
                        .var_guarded
                        .entry((id.to_owned(), class.relation))
                        .or_default()
                        .insert(pidx);
                }
            }
        }
    }
    if let Some(summary) = prev_summaries.get(&callee)
        && (if summary.variadic {
            arguments.len() >= summary.arity
        } else {
            arguments.len() == summary.arity
        })
    {
        for &(p, rel) in &summary.return_correlated_writes {
            if let Some(arg) = arguments.get(p)
                && let Some(pidx) = whole_param(arg, ptr_params)
            {
                state
                    .var_guarded
                    .entry((id.to_owned(), rel))
                    .or_default()
                    .insert(pidx);
            }
        }
        for (p, rel, vals) in &summary.return_correlated_const_writes {
            // Through a cast the callee may store another object's bytes.
            if let Some(arg) = arguments.get(*p)
                && guard_operand(arg, GuardRead::Value).is_some_and(|n| qual(n) == qual(arg))
                && let Some(pidx) = whole_param(arg, ptr_params)
            {
                state
                    .var_guarded_consts
                    .insert((id.to_owned(), *rel, pidx), vals.clone());
            }
        }
    }
}

fn walk_intra_tu_writes(
    node: &Value,
    ctx: &IntraTuWalkCtx<'_>,
    state: &mut WritePathState,
    returns: &mut Vec<IntraTuReturn>,
    pending_labels: &mut BTreeMap<String, WritePathState>,
) {
    let node_kind = kind(node);
    let children = crate::typed_c_ast::children(node);
    if node_kind == "LabelStmt" {
        if let Some(id) = node["declId"].as_str()
            && let Some(incoming) = pending_labels.remove(id)
        {
            state.join(incoming);
        }
        if !state.returned {
            for child in children {
                walk_intra_tu_writes(child, ctx, state, returns, pending_labels);
            }
        }
        return;
    }
    if state.returned {
        return;
    }
    let ptr_params = ctx.ptr_params;
    let prev_summaries = ctx.prev_summaries;
    match (node_kind, children) {
        ("GotoStmt", _) => {
            if let Some(target) = node["targetLabelDeclId"].as_str()
                && !target.is_empty()
            {
                let outgoing = state.clone();
                pending_labels
                    .entry(target.to_owned())
                    .and_modify(|existing| existing.join(outgoing.clone()))
                    .or_insert(outgoing);
            }
            state.returned = true;
        }
        ("VarDecl", [init]) => {
            walk_intra_tu_writes(init, ctx, state, returns, pending_labels);
            if let Some(id) = node["id"].as_str() {
                state.forget(id);
                record_intra_tu_call_var_guard(id, init, ctx, state);
            }
        }
        ("BinaryOperator", [left, right]) if node["opcode"] == "=" => {
            walk_intra_tu_writes(right, ctx, state, returns, pending_labels);
            let lhs = strip(left);
            if kind(lhs) == "UnaryOperator"
                && lhs["opcode"] == "*"
                && let Some(inner) = kids(lhs).next()
                && let Some(idx) = whole_param(inner, ptr_params)
            {
                state.written.insert(idx);
                // Two parameters may point at one object, but an unreassigned
                // parameter cannot alias a local variable of this activation.
                state.end_consts();
                if let Some(c) = stored_literal(right) {
                    state.written_consts.insert(idx, BTreeSet::from([c]));
                }
            } else if is_errno_deref(lhs) {
                // Storing into thread-local `errno` (`*__errno_location() = ...`)
                // cannot alias any local variable or parameter pointee.
            } else if let Some((id, _, _)) = decl_ref(operand(left)) {
                let can_copy = state.is_tracked(id)
                    && decl_ref(status_operand(right)).is_some_and(|(src_id, _, _)| {
                        src_id != id
                            && state.is_tracked(src_id)
                            && qual(operand(left)) == qual(status_operand(right))
                    });
                let (copied_guarded, copied_rels) =
                    if can_copy && let Some((src_id, _, _)) = decl_ref(status_operand(right)) {
                        let g: Vec<(ReturnRelation, BTreeSet<usize>)> = state
                            .var_guarded
                            .iter()
                            .filter(|((v, _), _)| v == src_id)
                            .map(|((_, rel), ps)| (*rel, ps.clone()))
                            .collect();
                        let r = state.var_rels.get(src_id).cloned().unwrap_or_default();
                        (g, r)
                    } else {
                        (Vec::new(), Vec::new())
                    };
                state.forget(id);
                if !state.admitted.contains(id) {
                    state.end_consts();
                }
                for (rel, ps) in copied_guarded {
                    state
                        .var_guarded
                        .entry((id.to_owned(), rel))
                        .or_default()
                        .extend(ps);
                }
                if !copied_rels.is_empty() {
                    state.var_rels.insert(id.to_owned(), copied_rels);
                }
                record_intra_tu_call_var_guard(id, right, ctx, state);
            } else {
                // Non-local memory write could alias `*param` or an address-taken local.
                state.written_consts.clear();
                state.var_guarded_consts.clear();
                state.forget_addr_taken();
            }
        }
        ("CompoundAssignOperator" | "UnaryOperator", [left, ..]) if writes_operand(node) => {
            for child in children {
                walk_intra_tu_writes(child, ctx, state, returns, pending_labels);
            }
            match decl_ref(left) {
                Some((id, _, _)) if state.is_tracked(id) => {
                    state.forget(id);
                    if !state.admitted.contains(id) {
                        state.end_consts();
                    }
                }
                _ => {
                    state.end_consts();
                    state.forget_addr_taken();
                }
            }
        }
        ("BinaryOperator", [first, rest @ ..])
            if matches!(node["opcode"].as_str(), Some("&&" | "||")) =>
        {
            walk_intra_tu_writes(first, ctx, state, returns, pending_labels);
            for operand in rest {
                let skipped = state.clone();
                walk_intra_tu_writes(operand, ctx, state, returns, pending_labels);
                state.join(skipped);
            }
        }
        ("ConditionalOperator", [test, yes, no]) => {
            walk_intra_tu_writes(test, ctx, state, returns, pending_labels);
            let mut other = state.clone();
            walk_intra_tu_writes(yes, ctx, state, returns, pending_labels);
            walk_intra_tu_writes(no, ctx, &mut other, returns, pending_labels);
            state.join(other);
        }
        ("CallExpr", [_, arguments @ ..]) => {
            for arg in arguments {
                walk_intra_tu_writes(arg, ctx, state, returns, pending_labels);
            }
            if !is_errno_accessor_call(node) {
                // Any non-errno call may overwrite `*param` or an address-taken local.
                state.end_consts();
                state.forget_addr_taken();
            }
            if ends_values(node) {
                state.var_guarded.clear();
                state.var_rels.clear();
            }
            if let Some(callee) = callee_name(node)
                && let Some(summary) = prev_summaries.get(&callee)
                && (if summary.variadic {
                    arguments.len() >= summary.arity
                } else {
                    arguments.len() == summary.arity
                })
            {
                for &p in &summary.unconditional_writes {
                    if let Some(arg) = arguments.get(p)
                        && let Some(pidx) = whole_param(arg, ptr_params)
                    {
                        state.written.insert(pidx);
                    }
                }
            }
        }
        ("ReturnStmt", []) => {
            returns.push(IntraTuReturn {
                written: state.written.clone(),
                ret_val: None,
                guarded: Vec::new(),
                ret_rels: Vec::new(),
                written_consts: state.written_consts.clone(),
                guarded_consts: Vec::new(),
            });
            state.returned = true;
        }
        ("ReturnStmt", [expr]) => {
            walk_intra_tu_writes(expr, ctx, state, returns, pending_labels);
            let guarded = decl_ref(status_operand(expr))
                .filter(|(ret_id, _, _)| state.is_tracked(ret_id))
                .map(|(ret_id, _, _)| {
                    state
                        .var_guarded
                        .iter()
                        .filter(|((v, _), _)| v == ret_id)
                        .map(|((_, rel), params)| (*rel, params.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let ret_rels = decl_ref(status_operand(expr))
                .filter(|(ret_id, _, _)| state.is_tracked(ret_id))
                .and_then(|(ret_id, _, _)| state.var_rels.get(ret_id).cloned())
                .unwrap_or_default();
            let guarded_consts = decl_ref(status_operand(expr))
                .filter(|(ret_id, _, _)| state.admitted.contains(*ret_id))
                .map(|(ret_id, _, _)| {
                    state
                        .var_guarded_consts
                        .iter()
                        .filter(|((v, _, _), _)| v == ret_id)
                        .map(|((_, rel, pidx), vals)| (*rel, *pidx, vals.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let ret_val = stored_literal(expr).or_else(|| is_null_expr(expr).then_some(0));
            returns.push(IntraTuReturn {
                written: state.written.clone(),
                ret_val,
                guarded,
                ret_rels,
                written_consts: state.written_consts.clone(),
                guarded_consts,
            });
            state.returned = true;
        }
        ("IfStmt", [cond, then_branch]) => {
            walk_intra_tu_writes(cond, ctx, state, returns, pending_labels);
            match nonnull_param_guard(cond, ptr_params) {
                Some(true) => {
                    walk_intra_tu_writes(then_branch, ctx, state, returns, pending_labels);
                }
                Some(false) => {}
                None => {
                    let before_written = state.written.clone();
                    let mut then_state = state.clone();
                    for pidx in call_relation_writes_on_edge(cond, true, ctx) {
                        then_state.written.insert(pidx);
                    }
                    if let Some((var_id, rel)) = var_relation_cond(cond) {
                        for ((v, grel), params) in &state.var_guarded {
                            if v == &var_id && rel.implies(*grel) {
                                then_state.written.extend(params.iter().copied());
                            }
                        }
                        for ((v, grel, pidx), vals) in &state.var_guarded_consts {
                            if v == &var_id && rel.implies(*grel) {
                                then_state.written_consts.insert(*pidx, vals.clone());
                            }
                        }
                        if state.is_tracked(&var_id) {
                            let entry = then_state.var_rels.entry(var_id).or_default();
                            if !entry.contains(&rel) {
                                entry.push(rel);
                            }
                        }
                    }
                    walk_intra_tu_writes(
                        then_branch,
                        ctx,
                        &mut then_state,
                        returns,
                        pending_labels,
                    );
                    let mut else_state = state.clone();
                    for pidx in call_relation_writes_on_edge(cond, false, ctx) {
                        else_state.written.insert(pidx);
                    }
                    if let Some((var_id, rel)) = var_relation_cond(cond) {
                        let neg = rel.negated();
                        for ((v, grel), params) in &state.var_guarded {
                            if v == &var_id && neg.implies(*grel) {
                                else_state.written.extend(params.iter().copied());
                            }
                        }
                        for ((v, grel, pidx), vals) in &state.var_guarded_consts {
                            if v == &var_id && neg.implies(*grel) {
                                else_state.written_consts.insert(*pidx, vals.clone());
                            }
                        }
                        if state.is_tracked(&var_id) {
                            let entry = else_state.var_rels.entry(var_id).or_default();
                            if !entry.contains(&neg) {
                                entry.push(neg);
                            }
                        }
                    }
                    let mut newly_guarded = None;
                    if !then_state.returned
                        && let Some((var_id, rel)) = var_relation_cond(cond)
                    {
                        let mut branch_assigned = BTreeSet::new();
                        assigned_ids(then_branch, &mut branch_assigned);
                        let safe_for_var = state.admitted.contains(&var_id)
                            || (state.addr_taken_locals.contains(&var_id)
                                && !may_alias_addr_taken_local(then_branch, ptr_params));
                        if safe_for_var
                            && !branch_assigned.contains(&var_id)
                            && !ends_values(then_branch)
                        {
                            let newly: BTreeSet<usize> = then_state
                                .written
                                .difference(&before_written)
                                .copied()
                                .collect();
                            if !newly.is_empty() {
                                newly_guarded = Some(((var_id, rel), newly));
                            }
                        }
                    }
                    else_state.join(then_state);
                    if let Some((k, newly)) = newly_guarded {
                        else_state.var_guarded.entry(k).or_default().extend(newly);
                    }
                    *state = else_state;
                }
            }
        }
        ("IfStmt", [cond, then_branch, else_branch]) => {
            walk_intra_tu_writes(cond, ctx, state, returns, pending_labels);
            match nonnull_param_guard(cond, ptr_params) {
                Some(true) => {
                    walk_intra_tu_writes(then_branch, ctx, state, returns, pending_labels);
                }
                Some(false) => {
                    walk_intra_tu_writes(else_branch, ctx, state, returns, pending_labels);
                }
                None => {
                    let mut then_state = state.clone();
                    for pidx in call_relation_writes_on_edge(cond, true, ctx) {
                        then_state.written.insert(pidx);
                    }
                    if let Some((var_id, rel)) = var_relation_cond(cond) {
                        for ((v, grel), params) in &state.var_guarded {
                            if v == &var_id && rel.implies(*grel) {
                                then_state.written.extend(params.iter().copied());
                            }
                        }
                        for ((v, grel, pidx), vals) in &state.var_guarded_consts {
                            if v == &var_id && rel.implies(*grel) {
                                then_state.written_consts.insert(*pidx, vals.clone());
                            }
                        }
                        if state.is_tracked(&var_id) {
                            let entry = then_state.var_rels.entry(var_id).or_default();
                            if !entry.contains(&rel) {
                                entry.push(rel);
                            }
                        }
                    }
                    walk_intra_tu_writes(
                        then_branch,
                        ctx,
                        &mut then_state,
                        returns,
                        pending_labels,
                    );
                    let mut else_state = state.clone();
                    for pidx in call_relation_writes_on_edge(cond, false, ctx) {
                        else_state.written.insert(pidx);
                    }
                    if let Some((var_id, rel)) = var_relation_cond(cond) {
                        let neg = rel.negated();
                        for ((v, grel), params) in &state.var_guarded {
                            if v == &var_id && neg.implies(*grel) {
                                else_state.written.extend(params.iter().copied());
                            }
                        }
                        for ((v, grel, pidx), vals) in &state.var_guarded_consts {
                            if v == &var_id && neg.implies(*grel) {
                                else_state.written_consts.insert(*pidx, vals.clone());
                            }
                        }
                        if state.is_tracked(&var_id) {
                            let entry = else_state.var_rels.entry(var_id).or_default();
                            if !entry.contains(&neg) {
                                entry.push(neg);
                            }
                        }
                    }
                    walk_intra_tu_writes(
                        else_branch,
                        ctx,
                        &mut else_state,
                        returns,
                        pending_labels,
                    );
                    then_state.join(else_state);
                    *state = then_state;
                }
            }
        }
        ("WhileStmt", [cond, body]) => {
            let always_true =
                signed_int_literal(cond).is_some_and(|v| v != 0) && !contains_break_stmt(body);
            // The body's writes precede its next pass and what follows it.
            state.end_written_in(node);
            let mut inner = state.clone();
            walk_intra_tu_writes(cond, ctx, &mut inner, returns, pending_labels);
            walk_intra_tu_writes(body, ctx, &mut inner, returns, pending_labels);
            if always_true {
                state.returned = true;
            }
        }
        ("WhileStmt" | "ForStmt" | "DoStmt" | "SwitchStmt", _) => {
            // Conservative: do not credit writes that only happen inside loops or switches,
            // but still record any returns inside them with the pre-loop written set.
            // The body's writes precede its next pass and what follows it.
            state.end_written_in(node);
            let mut inner = state.clone();
            for child in children {
                walk_intra_tu_writes(child, ctx, &mut inner, returns, pending_labels);
            }
        }
        _ => {
            for child in children {
                walk_intra_tu_writes(child, ctx, state, returns, pending_labels);
            }
            if let Some(event) = node_event(node) {
                state.end_consts();
                state.forget_addr_taken();
                if event == Event::Asm {
                    state.var_guarded.clear();
                    state.var_rels.clear();
                }
            }
        }
    }
}

/// Card **RETURN-CORRELATED-WRITE-BYTE-COUNT**: representable range `[lo, hi]`
/// of an integer type on every supported target (LLP64-safe: `long` uses its
/// 32-bit minimum width; plain `char` with target-defined signedness returns
/// `None` fail-closed).
fn int_type_bounds(ty: IntType) -> Option<(i64, i64)> {
    match ty.signed? {
        true => {
            if ty.min_bits >= 64 {
                Some((i64::MIN, i64::MAX))
            } else {
                let half = 1i64 << (ty.min_bits - 1);
                Some((-half, half - 1))
            }
        }
        false => {
            if ty.min_bits >= 63 {
                Some((0, i64::MAX))
            } else {
                Some((0, (1i64 << ty.min_bits) - 1))
            }
        }
    }
}

/// Card **RETURN-CORRELATED-WRITE-BYTE-COUNT**: whether `size_arg` is an exact
/// `sizeof(target)` or `sizeof(T)` where `T` matches `target`'s written or
/// desugared C type. Partial counts (e.g. `sizeof(x) - 1`, `4`) and mismatched
/// types (`sizeof(int)` for a pointer) return `false` fail-closed.
fn exact_sizeof_arg(
    size_arg: &Value,
    target_id: &str,
    target_written_type: Option<&str>,
    target_desugared_type: Option<&str>,
) -> bool {
    let arg = operand(size_arg);
    if kind(arg) == "UnaryExprOrTypeTraitExpr" && arg["name"].as_str() == Some("sizeof") {
        if let Some(inner) = kids(arg).next()
            && let Some((id, _, _)) = decl_ref(operand(inner))
            && id == target_id
        {
            return true;
        }
        let arg_written = arg["argType"]["qualType"].as_str().map(normalize_c_type);
        let arg_desugared = arg["argType"]["desugaredQualType"]
            .as_str()
            .map(normalize_c_type);
        let var_written = target_written_type.map(normalize_c_type);
        let var_desugared = target_desugared_type.map(normalize_c_type);
        if (arg_written.is_some() && arg_written == var_written)
            || (arg_desugared.is_some() && arg_desugared == var_desugared)
            || (arg_written.is_some() && arg_written == var_desugared)
            || (arg_desugared.is_some() && arg_desugared == var_written)
        {
            return true;
        }
    }
    false
}

fn full_object_size_arg(size_arg: &Value, target_id: &str, target_type: Option<&str>) -> bool {
    let arg = operand(size_arg);
    if kind(arg) == "UnaryExprOrTypeTraitExpr" && arg["name"].as_str() == Some("sizeof") {
        if let Some(inner) = kids(arg).next()
            && let Some((id, _, _)) = decl_ref(operand(inner))
            && id == target_id
        {
            return true;
        }
        if let Some(arg_ty) = arg["argType"]["qualType"].as_str()
            && let Some(var_ty) = target_type
            && normalize_c_type(arg_ty) == normalize_c_type(var_ty)
        {
            return true;
        }
    }
    if let Some(n) = signed_int_literal(arg)
        && n > 0
        && let Some(var_ty) = target_type
        && let Some(expected) = fixed_scalar_type_size(var_ty)
        && (n as u64) >= expected
    {
        return true;
    }
    false
}

fn normalize_c_type(ty: &str) -> &str {
    ty.trim()
        .trim_start_matches("const ")
        .trim_start_matches("volatile ")
        .trim()
}

fn is_unsigned_int_type(ty: &str) -> bool {
    let t = normalize_c_type(ty);
    t.starts_with("unsigned")
        || matches!(
            t,
            "size_t"
                | "__SIZE_TYPE__"
                | "uint8_t"
                | "uint16_t"
                | "uint32_t"
                | "uint64_t"
                | "uintptr_t"
        )
}

fn is_const_int_type(ty: &str) -> bool {
    let trimmed = ty.trim();
    if trimmed.contains('*') || trimmed.contains('[') {
        return false;
    }
    let has_const =
        trimmed.starts_with("const ") || trimmed.contains(" const ") || trimmed.ends_with(" const");
    if !has_const {
        return false;
    }
    let base = trimmed
        .replace("const ", "")
        .replace(" const", "")
        .trim()
        .to_owned();
    !matches!(base.as_str(), "float" | "double" | "long double") && !base.is_empty()
}

fn unsigned_int_bit_width(canonical_ty: &str, written_ty: &str) -> Option<u32> {
    let check = |ty: &str| -> Option<u32> {
        match normalize_c_type(ty) {
            "uint8_t" | "unsigned char" => Some(8),
            "uint16_t" | "unsigned short" | "unsigned short int" => Some(16),
            "uint32_t" | "unsigned int" | "unsigned" => Some(32),
            "uint64_t"
            | "unsigned long long"
            | "unsigned long long int"
            | "unsigned long"
            | "unsigned long int"
            | "size_t"
            | "__SIZE_TYPE__"
            | "uintptr_t" => Some(64),
            _ => None,
        }
    };
    check(written_ty).or_else(|| check(canonical_ty))
}

fn install_sentinel_invariants(state: &mut State, invariants: &BTreeSet<(String, i64, String)>) {
    for (s_id, k, v_id) in invariants {
        let rel = ReturnRelation::new(RelationOp::Ne, *k);
        let status = state
            .statuses
            .entry(s_id.clone())
            .or_insert_with(|| CallStatus {
                callee: String::new(),
                relational: false,
                outputs: Vec::new(),
                written: Vec::new(),
                possible_returns: None,
                return_lower_bound: None,
                narrowed_bounds: None,
                failure_slice_underflow: None,
            });
        let entry = (v_id.clone(), rel);
        if !status.written.contains(&entry) {
            status.written.push(entry);
        }
    }
}

fn signed_int_bit_width(canonical_ty: &str, written_ty: &str) -> Option<u32> {
    let check = |ty: &str| -> Option<u32> {
        match normalize_c_type(ty) {
            "int8_t" | "signed char" => Some(8),
            "int16_t" | "short" | "short int" | "signed short" | "signed short int" => Some(16),
            "int32_t" | "int" | "signed" | "signed int" => Some(32),
            "int64_t"
            | "long long"
            | "long long int"
            | "signed long long"
            | "signed long long int"
            | "long"
            | "long int"
            | "signed long"
            | "signed long int"
            | "ssize_t"
            | "ptrdiff_t"
            | "intptr_t" => Some(64),
            _ => None,
        }
    };
    check(written_ty).or_else(|| check(canonical_ty))
}

fn max_signed_radix_div_iters(width_bits: u32, radix: u128) -> Option<u32> {
    if width_bits == 0 || width_bits > 64 || radix < 2 {
        return None;
    }
    let mut max_abs = 1u128 << (width_bits - 1);
    let mut iters = 0u32;
    while max_abs > 0 {
        max_abs /= radix;
        iters += 1;
    }
    Some(iters)
}

fn max_radix_div_iters(width_bits: u32, radix: u128) -> Option<u32> {
    if width_bits == 0 || width_bits > 64 || radix < 2 {
        return None;
    }
    let mut max_val = (1u128 << width_bits) - 1;
    let mut iters = 0u32;
    while max_val > 0 {
        max_val /= radix;
        iters += 1;
    }
    Some(iters)
}

fn extract_nonzero_var_condition(condition: &Value) -> Option<&str> {
    let v = status_operand(condition);
    if let Some((id, _, _)) = decl_ref(v) {
        return Some(id);
    }
    if kind(v) == "BinaryOperator"
        && let [left, right] = crate::typed_c_ast::children(v)
    {
        match v["opcode"].as_str() {
            Some("!=") => {
                if is_null_expr(right) {
                    return decl_ref(operand(left)).map(|(id, _, _)| id);
                }
                if is_null_expr(left) {
                    return decl_ref(operand(right)).map(|(id, _, _)| id);
                }
            }
            Some(">") if is_null_expr(right) => {
                return decl_ref(operand(left)).map(|(id, _, _)| id);
            }
            Some("<") if is_null_expr(left) => {
                return decl_ref(operand(right)).map(|(id, _, _)| id);
            }
            _ => {}
        }
    }
    None
}

fn count_writes_to_var(node: &Value, target_id: &str) -> usize {
    let mut count = 0usize;
    let is_write = match kind(node) {
        "BinaryOperator" => node["opcode"] == "=",
        "CompoundAssignOperator" => true,
        "UnaryOperator" => matches!(node["opcode"].as_str(), Some("++" | "--" | "&")),
        _ => false,
    };
    if is_write
        && kids(node)
            .next()
            .and_then(lvalue_base_id)
            .is_some_and(|id| id == target_id)
    {
        count += 1;
    }
    for child in crate::typed_c_ast::children(node) {
        count += count_writes_to_var(child, target_id);
    }
    count
}

/// Card ARRAY-INDEX-RANGE-PRECISION: positive step direction of a `for` loop's
/// increment expression (`i++`/`++i`/`i += k` or `i--`/`--i`/`i -= k`, `k > 0`).
enum ForStep {
    Inc(i128),
    Dec(i128),
}

fn parse_for_step(increment: &Value) -> Option<(&Value, ForStep)> {
    let node = strip(increment);
    match kind(node) {
        "UnaryOperator" => {
            let [counter] = crate::typed_c_ast::children(node) else {
                return None;
            };
            match node["opcode"].as_str()? {
                "++" => Some((counter, ForStep::Inc(1))),
                "--" => Some((counter, ForStep::Dec(1))),
                _ => None,
            }
        }
        "CompoundAssignOperator" => {
            let [counter, rhs] = crate::typed_c_ast::children(node) else {
                return None;
            };
            let k = eval_const_int_expr(rhs)?;
            if k <= 0 {
                return None;
            }
            match node["opcode"].as_str()? {
                "+=" => Some((counter, ForStep::Inc(k))),
                "-=" => Some((counter, ForStep::Dec(k))),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Card ARRAY-INDEX-RANGE-PRECISION: top-level labels in `body` reached only
/// by `GotoStmt`s written strictly before them, with no backward `goto`,
/// indirect `goto`, `&&label`, or `asm` anywhere in `body`.
fn collect_forward_only_labels(body: &Value) -> BTreeSet<String> {
    fn walk_labels(
        node: &Value,
        top_level_stmt: bool,
        order: &mut usize,
        labels: &mut BTreeMap<String, (usize, bool)>,
        gotos: &mut Vec<(String, usize)>,
        bail: &mut bool,
    ) {
        if *bail {
            return;
        }
        let my_order = *order;
        *order += 1;
        match kind(node) {
            "IndirectGotoStmt" | "AddrLabelExpr" | "GCCAsmStmt" => {
                *bail = true;
                return;
            }
            "LabelStmt" => {
                let Some(id) = node["declId"].as_str().filter(|s| !s.is_empty()) else {
                    *bail = true;
                    return;
                };
                labels.insert(id.to_owned(), (my_order, top_level_stmt));
                for child in crate::typed_c_ast::children(node) {
                    walk_labels(child, top_level_stmt, order, labels, gotos, bail);
                }
                return;
            }
            "GotoStmt" => {
                let Some(target) = node["targetLabelDeclId"].as_str().filter(|s| !s.is_empty())
                else {
                    *bail = true;
                    return;
                };
                gotos.push((target.to_owned(), my_order));
                return;
            }
            _ => {}
        }
        for child in crate::typed_c_ast::children(node) {
            walk_labels(child, false, order, labels, gotos, bail);
        }
    }

    let mut order = 0usize;
    let mut labels = BTreeMap::new();
    let mut gotos = Vec::new();
    let mut bail = false;
    for stmt in crate::typed_c_ast::children(body) {
        walk_labels(stmt, true, &mut order, &mut labels, &mut gotos, &mut bail);
        if bail {
            return BTreeSet::new();
        }
    }
    let mut targeted = BTreeSet::new();
    for (target, goto_order) in &gotos {
        let Some(&(label_order, _)) = labels.get(target) else {
            return BTreeSet::new();
        };
        if *goto_order >= label_order {
            return BTreeSet::new();
        }
        targeted.insert(target.clone());
    }
    labels
        .into_iter()
        .filter(|(id, (_, is_top_level))| *is_top_level && targeted.contains(id))
        .map(|(id, _)| id)
        .collect()
}

/// Counts unit increments (`i++`, `++i`, `i += 1`) to `target_id` inside `body`
/// when `target_id` has no other writes and is never written inside a nested loop.
fn unit_increments_per_iteration(body: &Value, target_id: &str) -> Option<u32> {
    fn walk_count(node: &Value, target_id: &str, count: &mut u32) -> bool {
        match kind(node) {
            "ForStmt" | "WhileStmt" | "DoStmt" => {
                let mut nested = BTreeSet::new();
                assigned_ids(node, &mut nested);
                return !nested.contains(target_id);
            }
            "UnaryOperator" if matches!(node["opcode"].as_str(), Some("++" | "--" | "&")) => {
                if let [left] = crate::typed_c_ast::children(node)
                    && lvalue_base_id(left).is_some_and(|id| id == target_id)
                {
                    if node["opcode"] == "++" && decl_ref(strip(left)).is_some() {
                        *count = count.saturating_add(1);
                    } else {
                        return false;
                    }
                }
            }
            "CompoundAssignOperator" => {
                if let [left, right] = crate::typed_c_ast::children(node)
                    && lvalue_base_id(left).is_some_and(|id| id == target_id)
                {
                    if node["opcode"] == "+="
                        && decl_ref(strip(left)).is_some()
                        && eval_const_int_expr(right) == Some(1)
                    {
                        *count = count.saturating_add(1);
                    } else {
                        return false;
                    }
                }
            }
            "BinaryOperator" if node["opcode"] == "=" => {
                if let [left, _] = crate::typed_c_ast::children(node)
                    && lvalue_base_id(left).is_some_and(|id| id == target_id)
                {
                    return false;
                }
            }
            _ => {}
        }
        for child in crate::typed_c_ast::children(node) {
            if !walk_count(child, target_id, count) {
                return false;
            }
        }
        true
    }
    let mut count = 0u32;
    if walk_count(body, target_id, &mut count) && count >= 1 {
        Some(count)
    } else {
        None
    }
}

fn fixed_scalar_type_size(ty: &str) -> Option<u64> {
    match normalize_c_type(ty) {
        "uint8_t" | "int8_t" | "char" | "unsigned char" | "signed char" | "bool" | "_Bool" => {
            Some(1)
        }
        "uint16_t" | "int16_t" => Some(2),
        "uint32_t" | "int32_t" => Some(4),
        "uint64_t" | "int64_t" => Some(8),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ProducerCallRecord {
    producer: String,
    arg_var_ids: Vec<Option<String>>,
    nonnull: bool,
    is_null: bool,
    relations: BTreeSet<ReturnRelation>,
}

impl ProducerCallRecord {
    fn satisfies(
        &self,
        cond: Option<&qcore_contract::depends_on_contract::DependsOnCondition>,
    ) -> bool {
        use qcore_contract::depends_on_contract::DependsOnCondition;
        match cond {
            None => true,
            Some(DependsOnCondition::RetNonNull) => self.nonnull,
            Some(DependsOnCondition::RetNull) => self.is_null,
            Some(DependsOnCondition::RetRelation(req)) => {
                self.relations.iter().any(|r| r.implies(*req))
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
struct DepPathState {
    producer_calls: BTreeMap<String, ProducerCallRecord>,
    returned: bool,
}

impl DepPathState {
    /// `id` was written: no record of its old value stands.
    fn forget(&mut self, id: &str) {
        self.producer_calls.retain(|result, record| {
            result != id && !record.arg_var_ids.iter().flatten().any(|arg| arg == id)
        });
    }

    fn forget_all(&mut self, ids: &BTreeSet<String>) {
        for id in ids {
            self.forget(id);
        }
    }
}

impl DepPathState {
    fn join(&mut self, other: Self) {
        match (self.returned, other.returned) {
            (true, true) => {}
            (true, false) => *self = other,
            (false, true) => {}
            (false, false) => {
                self.producer_calls.retain(|id, left| {
                    let Some(right) = other.producer_calls.get(id) else {
                        return false;
                    };
                    if left.producer != right.producer || left.arg_var_ids != right.arg_var_ids {
                        return false;
                    }
                    left.nonnull &= right.nonnull;
                    left.is_null &= right.is_null;
                    left.relations.retain(|r| right.relations.contains(r));
                    true
                });
            }
        }
    }
}

/// The variables of a caller only its own named writes change
/// ([`status_witness::admitted`](crate::status_witness::admitted)).
type DepLocals = BTreeMap<String, crate::status_witness::WitnessDecl>;

/// What an actual is, for as long as the variable it names keeps its value:
/// `x`, or the address `&x`, which every value of `x` shares.
fn dep_arg_var_id(arg: &Value, locals: &DepLocals) -> Option<String> {
    if let Some(id) = exact_address_actual(arg) {
        return Some(format!("&{id}"));
    }
    let value = pointer_value(arg);
    let (id, _, _) = decl_ref(value)?;
    (qual(value).ends_with(']')
        || locals
            .get(id)
            .is_some_and(|decl| crate::status_witness::admitted(*decl)))
    .then(|| id.to_owned())
}

/// `var_id` receives the value of `rhs`.
fn dep_record_call(var_id: &str, rhs: &Value, locals: &DepLocals, state: &mut DepPathState) {
    state.forget(var_id);
    let call = pointer_value(rhs);
    if kind(call) == "CallExpr"
        && let Some(producer) = callee_name(call)
        && locals
            .get(var_id)
            .is_some_and(|decl| crate::status_witness::admitted(*decl))
    {
        // An actual that names the result variable is its value before the
        // call (`p = f(p)`).
        let args = crate::typed_c_ast::children(call)[1..]
            .iter()
            .map(|arg| dep_arg_var_id(arg, locals).filter(|id| id != var_id))
            .collect();
        state.producer_calls.insert(
            var_id.to_owned(),
            ProducerCallRecord {
                producer,
                arg_var_ids: args,
                nonnull: false,
                is_null: false,
                relations: BTreeSet::new(),
            },
        );
    }
}

fn dep_apply_edge(cond: &Value, truth: bool, state: &mut DepPathState) {
    let value = status_operand(cond);
    match kind(value) {
        "UnaryOperator" if value["opcode"] == "!" => {
            if let Some(inner) = kids(value).next() {
                dep_apply_edge(inner, !truth, state);
            }
        }
        "BinaryOperator" if value["opcode"] == "&&" && truth => {
            for child in kids(value) {
                dep_apply_edge(child, true, state);
            }
        }
        "BinaryOperator" if value["opcode"] == "||" && !truth => {
            for child in kids(value) {
                dep_apply_edge(child, false, state);
            }
        }
        "BinaryOperator" => {
            let children = crate::typed_c_ast::children(value);
            if let [left, right] = children
                && let Some(op_str) = value["opcode"].as_str()
            {
                if matches!(op_str, "==" | "!=") {
                    let is_eq = op_str == "==";
                    let eff_null = if truth { is_eq } else { !is_eq };
                    if is_null_expr(right)
                        && let Some((id, _, _)) = decl_ref(status_operand(left))
                        && let Some(rec) = state.producer_calls.get_mut(id)
                    {
                        if eff_null {
                            rec.is_null = true;
                        } else {
                            rec.nonnull = true;
                        }
                    } else if is_null_expr(left)
                        && let Some((id, _, _)) = decl_ref(status_operand(right))
                        && let Some(rec) = state.producer_calls.get_mut(id)
                    {
                        if eff_null {
                            rec.is_null = true;
                        } else {
                            rec.nonnull = true;
                        }
                    }
                }
                if let Some(op) = RelationOp::from_c(op_str) {
                    if let Some(c) = signed_int_literal(right)
                        && comparison_is_exact(left, op, c)
                        && let Some((id, _, _)) = decl_ref(status_operand(left))
                        && let Some(rec) = state.producer_calls.get_mut(id)
                    {
                        let rel = ReturnRelation::new(op, c);
                        rec.relations
                            .insert(if truth { rel } else { rel.negated() });
                    } else if let Some(c) = signed_int_literal(left)
                        && comparison_is_exact(right, op, c)
                        && let Some((id, _, _)) = decl_ref(status_operand(right))
                        && let Some(rec) = state.producer_calls.get_mut(id)
                    {
                        let rel = ReturnRelation::new(flip_relation(op), c);
                        rec.relations
                            .insert(if truth { rel } else { rel.negated() });
                    }
                }
            }
        }
        _ => {
            if let Some((id, _, _)) = decl_ref(value)
                && let Some(rec) = state.producer_calls.get_mut(id)
            {
                if truth {
                    rec.nonnull = true;
                } else {
                    rec.is_null = true;
                }
            }
        }
    }
}

fn dep_call_satisfies(
    consumer_args: &[Value],
    clause: &qcore_contract::depends_on_contract::DependsOnClause,
    locals: &DepLocals,
    state: &DepPathState,
) -> bool {
    use qcore_contract::depends_on_contract::DependsOnArg;
    let matches_args = |rec: &ProducerCallRecord| -> bool {
        if rec.producer != clause.producer || !rec.satisfies(clause.condition.as_ref()) {
            return false;
        }
        for (prod_idx, binding) in clause.args.iter().enumerate() {
            if let DependsOnArg::Formal { param_index, .. } = binding {
                let Some(consumer_arg) = consumer_args.get(*param_index) else {
                    return false;
                };
                let Some(consumer_var) = dep_arg_var_id(consumer_arg, locals) else {
                    return false;
                };
                if rec.arg_var_ids.get(prod_idx).and_then(|v| v.as_deref())
                    != Some(consumer_var.as_str())
                {
                    return false;
                }
            }
        }
        true
    };
    if let Some((_, ret_idx)) = &clause.return_binding {
        let Some(ret_arg) = consumer_args.get(*ret_idx) else {
            return false;
        };
        let Some(ret_var) = dep_arg_var_id(ret_arg, locals) else {
            return false;
        };
        state.producer_calls.get(&ret_var).is_some_and(matches_args)
    } else {
        state.producer_calls.values().any(matches_args)
    }
}

/// The call sites of one consumer in one caller.
struct DepSites<'a> {
    consumer: &'a str,
    arity: usize,
    clause: &'a qcore_contract::depends_on_contract::DependsOnClause,
    locals: DepLocals,
    /// Call sites reached with the clause's premises, by source offset.
    satisfied: BTreeSet<usize>,
    violated: bool,
}

impl DepSites<'_> {
    fn walk_all(&mut self, nodes: &[Value], state: &mut DepPathState) {
        for node in nodes {
            self.walk(node, state);
        }
    }

    /// Code after a `return` is read with the state it was left with: a label
    /// there starts from no record.
    fn walk(&mut self, node: &Value, state: &mut DepPathState) {
        let children = crate::typed_c_ast::children(node);
        match (kind(node), children) {
            ("VarDecl", _) => {
                self.walk_all(children, state);
                if let Some(id) = node["id"].as_str() {
                    match children {
                        [init] if node["storageClass"].as_str().is_none() => {
                            dep_record_call(id, init, &self.locals, state);
                        }
                        _ => state.forget(id),
                    }
                }
            }
            ("BinaryOperator", [left, right]) if node["opcode"] == "=" => {
                self.walk_all(children, state);
                if let Some((id, _, _)) = decl_ref(left) {
                    dep_record_call(id, right, &self.locals, state);
                } else if let Some(id) = owned_object(left) {
                    state.forget(id);
                }
            }
            _ if writes_operand(node) => {
                self.walk_all(children, state);
                if let Some(id) = children.first().and_then(owned_object) {
                    state.forget(id);
                }
            }
            ("CallExpr", [callee, args @ ..]) => {
                self.walk(callee, state);
                self.walk_all(args, state);
                if callee_name(node).as_deref() == Some(self.consumer) {
                    let satisfied = args.len() == self.arity
                        && !state.returned
                        && dep_call_satisfies(args, self.clause, &self.locals, state);
                    match offset_of(node) {
                        Some(offset) if satisfied => {
                            self.satisfied.insert(offset);
                        }
                        _ => self.violated = true,
                    }
                }
                if callee_name(node)
                    .as_deref()
                    .is_some_and(index_invalidation::returns_again)
                {
                    state.producer_calls.clear();
                }
            }
            ("ReturnStmt", _) => {
                self.walk_all(children, state);
                state.returned = true;
            }
            ("LabelStmt" | "CaseStmt" | "DefaultStmt", _) => {
                state.producer_calls.clear();
                state.returned = false;
                self.walk_all(children, state);
            }
            ("GCCAsmStmt" | "MSAsmStmt", _) => {
                self.walk_all(children, state);
                state.producer_calls.clear();
            }
            ("IfStmt" | "ConditionalOperator", [condition, yes, rest @ ..]) if rest.len() < 2 => {
                self.walk(condition, state);
                let mut other = state.clone();
                dep_apply_edge(condition, true, state);
                self.walk(yes, state);
                dep_apply_edge(condition, false, &mut other);
                self.walk_all(rest, &mut other);
                state.join(other);
            }
            ("BinaryOperator", [left, right])
                if matches!(node["opcode"].as_str(), Some("&&" | "||")) =>
            {
                self.walk(left, state);
                let skipped = state.clone();
                dep_apply_edge(left, node["opcode"] == "&&", state);
                self.walk(right, state);
                state.join(skipped);
            }
            ("ForStmt", [init, rest @ ..]) => {
                self.walk(init, state);
                self.walk_repeated(rest, state);
            }
            (
                "WhileStmt"
                | "DoStmt"
                | "SwitchStmt"
                | "ForStmt"
                | "IfStmt"
                | "ConditionalOperator"
                | "BinaryConditionalOperator"
                | "StmtExpr",
                _,
            ) => self.walk_repeated(children, state),
            _ => self.walk_all(children, state),
        }
    }

    /// Parts that may run in another order, again, or not at all: only what
    /// none of them writes stands inside and after them.
    fn walk_repeated(&mut self, parts: &[Value], state: &mut DepPathState) {
        let mut assigned = BTreeSet::new();
        for part in parts {
            assigned_ids(part, &mut assigned);
        }
        state.forget_all(&assigned);
        let mut inner = state.clone();
        self.walk_all(parts, &mut inner);
        if parts.iter().any(contains_goto_or_label) {
            state.producer_calls.clear();
        }
    }
}

/// Every parameter named by `clause.effect` must be bound by the producer
/// call's arguments or return value (card DEPENDS-ON-UNFOUNDED-CLEARANCES);
/// otherwise the producer call never sees or produces that parameter and
/// checking it establishes nothing about it.
fn clause_binds_effect_params(
    clause: &qcore_contract::depends_on_contract::DependsOnClause,
) -> bool {
    use qcore_contract::depends_on_contract::{DependsOnArg, DependsOnEffect};
    let is_bound = |idx: usize| -> bool {
        clause
            .return_binding
            .as_ref()
            .is_some_and(|(_, ret_idx)| *ret_idx == idx)
            || clause.args.iter().any(|arg| {
                matches!(arg, DependsOnArg::Formal { param_index, .. } if *param_index == idx)
            })
    };
    match &clause.effect {
        DependsOnEffect::Initialized { param_index, .. }
        | DependsOnEffect::Custody { param_index, .. }
        | DependsOnEffect::NonNegative { param_index, .. }
        | DependsOnEffect::Range { param_index, .. } => is_bound(*param_index),
        DependsOnEffect::InBounds {
            ptr_index,
            base_index,
            ..
        } => is_bound(*ptr_index) && is_bound(*base_index),
        DependsOnEffect::Extent {
            ptr_index,
            len_index,
            ..
        } => is_bound(*ptr_index) && is_bound(*len_index),
        DependsOnEffect::ReturnRange { .. } | DependsOnEffect::ReturnInBounds { .. } => false,
    }
}

/// Fail-closed in-TU verifier for `quant #depends_on` contracts:
/// discharges a clause's `DependsOnEffect` onto a consumer function's entry
/// state ONLY when the consumer is `static` and named in this unit only by
/// direct calls (a closed caller set), has at least one call site, EVERY
/// parameter named by the effect is bound by the producer call's arguments or
/// return value, and EVERY call site satisfies the producer call, argument/return
/// bindings, and `when` guard condition. A producer the unit defines is not the
/// one the clause names.
fn verify_tu_depends_on(
    functions: &BTreeMap<String, &Value>,
    defined: &BTreeSet<String>,
    named_elsewhere: &BTreeSet<String>,
    table: &qcore_contract::depends_on_contract::DependsOnContractTable,
) -> BTreeMap<String, Vec<qcore_contract::depends_on_contract::DependsOnEffect>> {
    let mut discharged: BTreeMap<
        String,
        Vec<qcore_contract::depends_on_contract::DependsOnEffect>,
    > = BTreeMap::new();
    for (consumer, contract) in &table.functions {
        let Some(decl) = functions.get(consumer) else {
            continue;
        };
        let arity = kids(decl).filter(|n| kind(n) == "ParmVarDecl").count();
        if decl["storageClass"].as_str() != Some("static")
            || arity != contract.params.len()
            || named_elsewhere.contains(consumer)
        {
            continue;
        }
        for clause in &contract.clauses {
            if clause.producer.is_empty()
                || defined.contains(&clause.producer)
                || !clause_binds_effect_params(clause)
            {
                continue;
            }
            let (mut references, mut sites, mut violated) = (0, 0, false);
            for caller in functions.values() {
                let Some(body) = kids(caller).find(|n| kind(n) == "CompoundStmt") else {
                    continue;
                };
                let named = function_references(body)
                    .iter()
                    .filter(|name| *name == consumer)
                    .count();
                if named == 0 {
                    continue;
                }
                references += named;
                let params = kids(caller).filter(|n| kind(n) == "ParmVarDecl");
                let mut walk = DepSites {
                    consumer,
                    arity,
                    clause,
                    locals: local_decls(params, body),
                    satisfied: BTreeSet::new(),
                    violated: false,
                };
                walk.walk(body, &mut DepPathState::default());
                sites += walk.satisfied.len();
                violated |= walk.violated;
            }
            if sites > 0 && sites == references && !violated {
                discharged
                    .entry(consumer.clone())
                    .or_default()
                    .push(clause.effect.clone());
            }
        }
    }
    discharged
}

fn stmt_never_falls_through(node: &Value) -> bool {
    let node = strip(node);
    match kind(node) {
        "ReturnStmt" | "BreakStmt" | "ContinueStmt" | "GotoStmt" => true,
        "CompoundStmt" => crate::typed_c_ast::children(node)
            .iter()
            .any(stmt_never_falls_through),
        "IfStmt" => match crate::typed_c_ast::children(node) {
            [_, yes, no] => stmt_never_falls_through(yes) && stmt_never_falls_through(no),
            _ => false,
        },
        _ => false,
    }
}

fn byte_ptr_address(node: &Value) -> Option<&str> {
    let mut node = strip(node);
    let mut saw_byte_ptr = false;
    while matches!(kind(node), "ImplicitCastExpr" | "CStyleCastExpr") {
        let ty = qual(node);
        if matches!(
            ty.as_str(),
            "char *" | "unsigned char *" | "signed char *" | "uint8_t *" | "int8_t *"
        ) {
            saw_byte_ptr = true;
        }
        let inner = strip(kids(node).next()?);
        node = inner;
    }
    if !saw_byte_ptr {
        return None;
    }
    if kind(node) == "UnaryOperator"
        && node["opcode"] == "&"
        && let Some((id, decl_kind, _)) = kids(node).next().and_then(decl_ref)
        && decl_kind == "VarDecl"
    {
        return Some(id);
    }
    None
}

fn byte_ptr_plus_offset(node: &Value) -> Option<(&str, &str)> {
    let node = operand(node);
    if kind(node) == "BinaryOperator"
        && node["opcode"] == "+"
        && let [left, right] = crate::typed_c_ast::children(node)
    {
        if let Some(target_id) = byte_ptr_address(left)
            && let Some((recv_id, _, _)) = decl_ref(operand(right))
        {
            return Some((target_id, recv_id));
        }
        if let Some(target_id) = byte_ptr_address(right)
            && let Some((recv_id, _, _)) = decl_ref(operand(left))
        {
            return Some((target_id, recv_id));
        }
    }
    None
}

fn sizeof_minus_var(node: &Value, target_id: &str, target_ty: Option<&str>, var_id: &str) -> bool {
    let node = operand(node);
    if kind(node) == "BinaryOperator"
        && node["opcode"] == "-"
        && let [left, right] = crate::typed_c_ast::children(node)
    {
        return full_object_size_arg(left, target_id, target_ty)
            && decl_ref(operand(right)).is_some_and(|(id, _, _)| id == var_id);
    }
    false
}

fn is_var_le_zero_or_lt_one(cond: &Value, var_id: &str) -> bool {
    let cond = status_operand(cond);
    if kind(cond) != "BinaryOperator" {
        return false;
    }
    let [left, right] = crate::typed_c_ast::children(cond) else {
        return false;
    };
    match cond["opcode"].as_str() {
        Some("<=") => {
            decl_ref(status_operand(left)).is_some_and(|(id, _, _)| id == var_id)
                && signed_int_literal(right) == Some(0)
        }
        Some("<") => {
            decl_ref(status_operand(left)).is_some_and(|(id, _, _)| id == var_id)
                && signed_int_literal(right) == Some(1)
        }
        Some(">=") => {
            signed_int_literal(left) == Some(0)
                && decl_ref(status_operand(right)).is_some_and(|(id, _, _)| id == var_id)
        }
        Some(">") => {
            signed_int_literal(left) == Some(1)
                && decl_ref(status_operand(right)).is_some_and(|(id, _, _)| id == var_id)
        }
        _ => false,
    }
}

fn is_var_add_assign(stmt: &Value, dst_id: &str, add_id: &str) -> bool {
    let stmt = strip(stmt);
    if kind(stmt) == "CompoundAssignOperator"
        && stmt["opcode"] == "+="
        && let [left, right] = crate::typed_c_ast::children(stmt)
    {
        return decl_ref(strip(left)).is_some_and(|(id, _, _)| id == dst_id)
            && decl_ref(operand(right)).is_some_and(|(id, _, _)| id == add_id);
    }
    if kind(stmt) == "BinaryOperator"
        && stmt["opcode"] == "="
        && let [left, right] = crate::typed_c_ast::children(stmt)
        && decl_ref(strip(left)).is_some_and(|(id, _, _)| id == dst_id)
    {
        let rhs = operand(right);
        if kind(rhs) == "BinaryOperator"
            && rhs["opcode"] == "+"
            && let [a, b] = crate::typed_c_ast::children(rhs)
        {
            let a_id = decl_ref(operand(a)).map(|(id, _, _)| id);
            let b_id = decl_ref(operand(b)).map(|(id, _, _)| id);
            return (a_id == Some(dst_id) && b_id == Some(add_id))
                || (a_id == Some(add_id) && b_id == Some(dst_id));
        }
    }
    false
}

fn is_var_ne_or_lt_sizeof(
    cond: &Value,
    var_id: &str,
    target_id: &str,
    target_ty: Option<&str>,
) -> bool {
    let cond = status_operand(cond);
    if kind(cond) != "BinaryOperator" {
        return false;
    }
    let [left, right] = crate::typed_c_ast::children(cond) else {
        return false;
    };
    match cond["opcode"].as_str() {
        Some("!=") => {
            (decl_ref(operand(left)).is_some_and(|(id, _, _)| id == var_id)
                && full_object_size_arg(right, target_id, target_ty))
                || (full_object_size_arg(left, target_id, target_ty)
                    && decl_ref(operand(right)).is_some_and(|(id, _, _)| id == var_id))
        }
        Some("<") => {
            decl_ref(operand(left)).is_some_and(|(id, _, _)| id == var_id)
                && full_object_size_arg(right, target_id, target_ty)
        }
        Some(">") => {
            full_object_size_arg(left, target_id, target_ty)
                && decl_ref(operand(right)).is_some_and(|(id, _, _)| id == var_id)
        }
        _ => false,
    }
}

fn is_var_zero_assign(stmt: &Value, var_id: &str) -> bool {
    let stmt = strip(stmt);
    if kind(stmt) == "BinaryOperator"
        && stmt["opcode"] == "="
        && let [left, right] = crate::typed_c_ast::children(stmt)
    {
        return decl_ref(strip(left)).is_some_and(|(id, _, _)| id == var_id)
            && eval_const_int_expr(right) == Some(0);
    }
    false
}

fn member_path_and_leaf(node: &Value) -> Option<(String, String)> {
    let cur = operand(node);
    if kind(cur) != "MemberExpr" {
        return None;
    }
    let leaf = cur["name"].as_str()?.to_owned();
    let mut parts = Vec::new();
    let mut base = kids(cur).next().map(operand)?;
    while kind(base) == "MemberExpr" {
        parts.push(base["name"].as_str()?.to_owned());
        base = kids(base).next().map(operand)?;
    }
    let (base_id, _, _) = decl_ref(base)?;
    parts.push(base_id.to_owned());
    parts.reverse();
    Some((parts.join("."), leaf))
}

fn collect_call_addressed_locals(node: &Value, out: &mut BTreeMap<String, String>) {
    if kind(node) == "CallExpr" {
        for arg in crate::typed_c_ast::children(node).get(1..).unwrap_or(&[]) {
            let a = operand(arg);
            if kind(a) == "UnaryOperator"
                && a["opcode"] == "&"
                && let Some(inner) = kids(a).next()
                && let Some((id, _, name)) = decl_ref(operand(inner))
            {
                out.insert(id.to_owned(), name.to_owned());
            }
        }
    }
    for child in kids(node) {
        collect_call_addressed_locals(child, out);
    }
}

fn collect_declared_var_ids(node: &Value, out: &mut BTreeSet<String>) {
    if kind(node) == "VarDecl"
        && let Some(id) = node["id"].as_str()
    {
        out.insert(id.to_owned());
    }
    for child in kids(node) {
        collect_declared_var_ids(child, out);
    }
}

fn expr_references_any(
    node: &Value,
    sources: &BTreeMap<String, (String, String)>,
) -> Option<String> {
    if let Some((id, _, _)) = decl_ref(operand(node))
        && let Some((_, src_name)) = sources.get(id)
    {
        return Some(src_name.clone());
    }
    for child in kids(node) {
        if let Some(src) = expr_references_any(child, sources) {
            return Some(src);
        }
    }
    None
}

fn collect_derived_ptr_assignments(
    node: &Value,
    derived: &mut BTreeMap<String, (String, String)>,
    changed: &mut bool,
) {
    if kind(node) == "BinaryOperator"
        && node["opcode"] == "="
        && let [lhs, rhs] = crate::typed_c_ast::children(node)
        && let Some((lhs_id, _, lhs_name)) = decl_ref(lhs)
        && !derived.contains_key(lhs_id)
        && let Some(src_name) = expr_references_any(rhs, derived)
    {
        derived.insert(lhs_id.to_owned(), (lhs_name.to_owned(), src_name));
        *changed = true;
    }
    for child in kids(node) {
        collect_derived_ptr_assignments(child, derived, changed);
    }
}

fn contains_early_exit(node: &Value) -> bool {
    if matches!(kind(node), "BreakStmt" | "ReturnStmt" | "GotoStmt") {
        return true;
    }
    kids(node).any(contains_early_exit)
}

fn collect_and_conjuncts<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
    let cur = strip(node);
    if kind(cur) == "BinaryOperator"
        && cur["opcode"] == "&&"
        && let [lhs, rhs] = crate::typed_c_ast::children(cur)
    {
        collect_and_conjuncts(lhs, out);
        collect_and_conjuncts(rhs, out);
        return;
    }
    out.push(cur);
}

fn body_unlinks_and_nulls_handle(node: &Value, var_id: &str, holder_field: &str) -> bool {
    let cur = strip(node);
    if kind(cur) == "BinaryOperator"
        && cur["opcode"] == "="
        && let [lhs, rhs] = crate::typed_c_ast::children(cur)
        && decl_ref(lhs).is_some_and(|(id, _, _)| id == var_id)
        && is_null_expr(rhs)
    {
        return true;
    }
    if kind(cur) == "IfStmt"
        && let [cond, yes, ..] = crate::typed_c_ast::children(cur)
    {
        let cond_node = strip(cond);
        if kind(cond_node) == "BinaryOperator"
            && cond_node["opcode"] == "=="
            && let [lhs, rhs] = crate::typed_c_ast::children(cond_node)
        {
            let matches_member = |member: &Value, var: &Value| {
                let m = operand(member);
                kind(m) == "MemberExpr"
                    && m["isArrow"].as_bool() == Some(true)
                    && m["name"].as_str() == Some(holder_field)
                    && decl_ref(operand(var)).is_some_and(|(id, _, _)| id == var_id)
            };
            if (matches_member(lhs, rhs) || matches_member(rhs, lhs))
                && body_unlinks_and_nulls_handle(yes, var_id, holder_field)
            {
                return true;
            }
        }
    }
    kids(cur).any(|child| body_unlinks_and_nulls_handle(child, var_id, holder_field))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::{C11TranslationUnit, prepare_translation_unit};
    use qcore_schemas::contract::{ResourceFunctionContract, ResourceReturnMode};
    use qcore_schemas::relational_post::{ExitClass, RelationalContract, RelationalOrigin};

    fn observe(
        source: &str,
        contracts: &ResourceContracts,
    ) -> BTreeMap<String, Vec<SourceObservation>> {
        let unit = C11TranslationUnit {
            source,
            ..Default::default()
        };
        let prepared = prepare_translation_unit(&unit);
        collect(&prepared, contracts, "test.c").expect("source observations")
    }

    /// Card OUT-PARAM-UNCONDITIONAL-WRITERS: the shared `decision-vectors/1`
    /// rows (`QCore.SourceReviewObservations.writtenDischarges`).
    #[test]
    fn written_decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../../tests/vectors/source_review_written.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "source_review_written",
            |row| {
                written_discharges(
                    row.bool("direct_callee"),
                    row.bool("plain_declaration"),
                    row.bool("arity_matches"),
                    row.bool("declared_written"),
                    row.bool("uncast_address"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 32);
        harness.finish();
    }

    /// Card OUT-PARAM-WRITTEN-BODY-CHECK: the shared `decision-vectors/1`
    /// rows (`QCore.OutParamWrittenBodyCheck.writtenClauseStands` and
    /// `writtenWithBodyCheckDischarges`).
    #[test]
    fn written_body_check_decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../../tests/vectors/out_param_written_body_check.vectors.json"
        ));
        let mut harness = vf.harness();
        let stands_rows = harness.assert_table(
            "written_clause_stands",
            |row| {
                written_clause_stands(row.bool("defined_in_tu"), row.bool("body_writes_all_paths"))
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(stands_rows.len(), 4);
        let discharge_rows = harness.assert_table(
            "written_with_body_check_discharges",
            |row| {
                written_with_body_check_discharges(
                    row.bool("direct_callee"),
                    row.bool("plain_declaration"),
                    row.bool("arity_matches"),
                    row.bool("declared_written"),
                    row.bool("uncast_address"),
                    row.bool("defined_in_tu"),
                    row.bool("body_writes_all_paths"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(discharge_rows.len(), 12);
        harness.finish();
    }

    #[test]
    fn switch_and_do_while_prove_initialization_only_when_every_branch_writes() {
        let source = r#"
void sink(int x);

void switch_all_branches(int k) {
    int v;
    switch (k) {
        case 0: v = 1; break;
        case 1: v = 2; break;
        default: return;
    }
    sink(v);
}

void switch_missing_default(int k) {
    int v;
    switch (k) {
        case 0: v = 1; break;
        case 1: v = 2; break;
    }
    sink(v);
}

void switch_uninitialized_arm(int k) {
    int v;
    switch (k) {
        case 0: v = 1; break;
        default: break;
    }
    sink(v);
}

void do_while_writes(void) {
    int v;
    do { v = 7; } while (0);
    sink(v);
}

void do_while_early_break(int c) {
    int v;
    do {
        if (c) break;
        v = 7;
    } while (0);
    sink(v);
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(!obs.contains_key("switch_all_branches"), "{obs:?}");
        assert!(obs.contains_key("switch_missing_default"), "{obs:?}");
        assert!(obs.contains_key("switch_uninitialized_arm"), "{obs:?}");
        assert!(!obs.contains_key("do_while_writes"), "{obs:?}");
        assert!(obs.contains_key("do_while_early_break"), "{obs:?}");
    }

    /// Card SOURCE-REVIEW-NESTED-CASE-INITIALIZATION: `case` and `default`
    /// labels nested inside `if`, loops, or inner compound statements of a
    /// `switch` body must join the enclosing `switch`'s entry state, without
    /// crossing into an inner `switch`.
    #[test]
    fn nested_switch_labels_join_enclosing_switch_entry_state() {
        let source = r#"
int c(void);
void sink(void *x);
void sink_int(int x);

void nested_case_in_if(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (c()) {
    case 1:
            sink(k);
        }
        break;
    }
}

void nested_case_in_if_after_break(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        break;
    if (c()) {
    case 1:
        sink(k);
    }
    break;
    }
}

void nested_case_in_if_zero(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (0) {
    case 1:
            sink(k);
        }
        break;
    }
}

void nested_case_in_else(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (c()) {
            ;
        } else {
    case 1:
            sink(k);
        }
        break;
    }
}

void nested_case_in_compound(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        {
    case 1:
            sink(k);
        }
        break;
    }
}

void nested_case_in_while(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        while (c()) {
    case 1:
            sink(k);
            break;
        }
        break;
    }
}

void nested_case_in_while_after_break(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        break;
    while (c()) {
    case 1:
        sink(k);
        break;
    }
    }
}

void nested_case_in_while_duffs_uninit(int n) {
    void *k;
    switch (n) {
    case 0:
        break;
    while (c()) {
        sink(k);
    case 1:
        ;
    }
    }
}

void nested_case_in_while_duffs_init(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        break;
    while (c()) {
        sink(k);
    case 1:
        k = p;
    }
    }
}

void nested_case_in_for(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        for (int i = 0; i < 4; i++) {
    case 1:
            sink(k);
            break;
        }
        break;
    }
}

void nested_case_in_for_skips_init(int n) {
    int i;
    switch (n) {
    case 0:
        for (i = 0; i < 4; i++) {
    case 1:
            sink_int(i);
            break;
        }
        break;
    }
}

void nested_default_in_if_uninit(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (c()) {
    default:
            sink(k);
        }
        break;
    }
}

void nested_default_in_if_init(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        break;
    if (c()) {
    default:
        k = p;
        break;
    }
    }
    sink(k);
}

void nested_case_initialized_before_use(int n, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        if (c()) {
    case 1:
            k = p;
            sink(k);
        }
        break;
    }
}

void inner_switch_does_not_inherit_outer_incoming(int n, int m, void *p) {
    void *k;
    switch (n) {
    case 0:
        k = p;
        switch (m) {
        case 1:
            sink(k);
            break;
        }
        break;
    }
}

void inner_switch_default_does_not_satisfy_outer_switch(int n, int m, void *p) {
    void *k;
    switch (n) {
    case 0:
        switch (m) {
        default:
            k = p;
            break;
        }
        break;
    }
    sink(k);
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        let has_uninit = |fn_name: &str| {
            obs.get(fn_name).is_some_and(|items| {
                items.iter().any(|o| {
                    o.kind == ObservationKind::UninitializedCallArgument
                        && o.status == qcore_schemas::verdict::Verdict::Unknown
                })
            })
        };
        for must_flag in [
            "nested_case_in_if",
            "nested_case_in_if_after_break",
            "nested_case_in_if_zero",
            "nested_case_in_else",
            "nested_case_in_compound",
            "nested_case_in_while",
            "nested_case_in_while_after_break",
            "nested_case_in_while_duffs_uninit",
            "nested_case_in_for",
            "nested_case_in_for_skips_init",
            "nested_default_in_if_uninit",
            "inner_switch_default_does_not_satisfy_outer_switch",
        ] {
            assert!(
                has_uninit(must_flag),
                "expected UninitializedCallArgument (Unknown) for {must_flag}, got: {:?}",
                obs.get(must_flag)
            );
        }
        for must_be_clean in [
            "nested_case_in_while_duffs_init",
            "nested_default_in_if_init",
            "nested_case_initialized_before_use",
            "inner_switch_does_not_inherit_outer_incoming",
        ] {
            assert!(
                !obs.contains_key(must_be_clean),
                "expected clean observations for {must_be_clean}, got: {:?}",
                obs.get(must_be_clean)
            );
        }
    }

    #[test]
    fn negative_return_status_guard_clears_conditional_out_parameter() {
        let source = r#"
int fill(int *out);
void sink(int x);

void guarded_negative(void) {
    int v;
    int ret = fill(&v);
    if (ret == -1) return;
    sink(v);
}

void unguarded(void) {
    int v;
    int ret = fill(&v);
    (void)ret;
    sink(v);
}
"#;
        let mut contracts = ResourceContracts::default();
        let ok_contract = ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Out { nullable: false }],
            result: ResourceReturnMode::None,
            ..Default::default()
        };
        let err_contract = ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Borrowed],
            result: ResourceReturnMode::None,
            ..Default::default()
        };
        contracts.insert_relational(
            "fill",
            RelationalContract {
                classes: vec![
                    ExitClass {
                        relation: ReturnRelation::new(RelationOp::Ne, -1),
                        contract: ok_contract,
                    },
                    ExitClass {
                        relation: ReturnRelation::new(RelationOp::Eq, -1),
                        contract: err_contract,
                    },
                ],
                origin: RelationalOrigin::Declared,
                withdrawn: None,
            },
        );
        let obs = observe(source, &contracts);
        assert!(!obs.contains_key("guarded_negative"), "{obs:?}");
        assert!(obs.contains_key("unguarded"), "{obs:?}");
    }

    #[test]
    fn correlated_guard_and_short_circuit_prove_init_only_when_guard_unmutated() {
        let source = r#"
struct ctx { const char *limit; };
void sink(int x);
void mutate(struct ctx *c);

void correlated_ok(struct ctx *c, int other) {
    int current_size;
    int max_size;
    const char *limit = c->limit;
    if (limit) {
        max_size = 100;
        if (max_size <= 0) {
            return;
        }
        current_size = 10;
        if (current_size >= max_size) {
            return;
        }
    }
    sink(other);
    if (limit && current_size < max_size) {
        sink(current_size);
        sink(max_size);
    }
    if (limit) {
        sink(max_size);
    }
}

void correlated_through_pointer(struct ctx *c, int other) {
    int current_size;
    int max_size;
    if (c->limit) {
        max_size = 100;
        if (max_size <= 0) {
            return;
        }
        current_size = 10;
        if (current_size >= max_size) {
            return;
        }
    }
    sink(other);
    if (c->limit && current_size < max_size) {
        sink(current_size);
        sink(max_size);
    }
    if (c->limit) {
        sink(max_size);
    }
}

void correlated_unguarded_use(struct ctx *c) {
    int max_size;
    if (c->limit) {
        max_size = 100;
    }
    sink(max_size);
}

void correlated_mutated_by_call(struct ctx *c) {
    int max_size;
    if (c->limit) {
        max_size = 100;
    }
    mutate(c);
    if (c->limit) {
        sink(max_size);
    }
}

void correlated_mutated_in_else(int flag) {
    int x;
    if (flag) {
        x = 1;
    } else {
        flag = 1;
    }
    if (flag) {
        sink(x);
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("correlated_ok"),
            "expected correlated_ok clean, got {:?}",
            obs.get("correlated_ok")
        );
        // Card SOURCE-REVIEW-GUARD-WITNESS-ALIAS: `sink(other)` may rewrite
        // `c->limit`, so the pointer-member guard is not keyed.
        assert!(
            obs.contains_key("correlated_through_pointer"),
            "a guard through `->` must stay Unknown"
        );
        assert!(
            obs.contains_key("correlated_unguarded_use"),
            "unguarded use must stay Unknown"
        );
        assert!(
            obs.contains_key("correlated_mutated_by_call"),
            "pointer passed to call must invalidate guard"
        );
        assert!(
            obs.contains_key("correlated_mutated_in_else"),
            "guard mutated in else branch must stay Unknown"
        );
    }

    #[test]
    fn for_init_proves_post_loop_use_while_body_only_init_stays_unproved() {
        let source = r#"
void sink(unsigned int v);
void for_init_ok(unsigned int n) {
    unsigned int j;
    for (j = 0; j < n; j++) {
        sink(j);
    }
    sink(j);
}
void for_body_only_unproved(unsigned int n) {
    unsigned int j;
    unsigned int k;
    for (j = 0; j < n; j++) {
        k = j;
    }
    sink(k);
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("for_init_ok"),
            "expected for_init_ok clean, got {:?}",
            obs.get("for_init_ok")
        );
        assert!(
            obs.contains_key("for_body_only_unproved"),
            "variable initialized only inside loop body must stay unproved"
        );
    }

    #[test]
    fn intra_tu_static_out_param_and_exact_memcpy_discharge_fail_closed() {
        let source = r#"
typedef unsigned int uint32_t;
void *memcpy(void *dst, const void *src, __SIZE_TYPE__ n);
void sink_i(int v);
void sink_u32(uint32_t v);

static void write_always(int *out) {
    if (out != 0) {
        *out = 7;
    }
}

static int write_on_zero(int flag, int *out) {
    if (!flag) {
        return -1;
    }
    *out = 42;
    return 0;
}

static int write_maybe(int flag, int *out) {
    if (flag) {
        *out = 1;
    }
    return 0;
}

void caller_unconditional_ok(void) {
    int x;
    write_always(&x);
    sink_i(x);
}

void caller_on_zero_ok(int flag) {
    int x;
    if (write_on_zero(flag, &x) == 0) {
        sink_i(x);
    }
}

void caller_on_zero_unguarded_stays_unknown(int flag) {
    int x;
    write_on_zero(flag, &x);
    sink_i(x);
}

void caller_maybe_stays_unknown(int flag) {
    int x;
    if (write_maybe(flag, &x) == 0) {
        sink_i(x);
    }
}

void caller_memcpy_full_ok(const void *src) {
    uint32_t a;
    uint32_t b;
    memcpy(&a, src, sizeof(a));
    sink_u32(a);
    memcpy(&b, src, 4);
    sink_u32(b);
}

void caller_memcpy_partial_stays_unknown(const void *src) {
    uint32_t a;
    memcpy(&a, src, 2);
    sink_u32(a);
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("caller_unconditional_ok"),
            "expected caller_unconditional_ok clean, got {:?}",
            obs.get("caller_unconditional_ok")
        );
        assert!(
            !obs.contains_key("caller_on_zero_ok"),
            "expected caller_on_zero_ok clean, got {:?}",
            obs.get("caller_on_zero_ok")
        );
        assert!(
            obs.contains_key("caller_on_zero_unguarded_stays_unknown"),
            "unguarded use after conditional writer must stay Unknown"
        );
        assert!(
            obs.contains_key("caller_maybe_stays_unknown"),
            "unproved branch in static helper must stay Unknown"
        );
        assert!(
            !obs.contains_key("caller_memcpy_full_ok"),
            "expected caller_memcpy_full_ok clean, got {:?}",
            obs.get("caller_memcpy_full_ok")
        );
        assert!(
            obs.contains_key("caller_memcpy_partial_stays_unknown"),
            "partial memcpy must stay Unknown"
        );
    }

    #[test]
    fn array_refinement_proves_sizeof_and_unsigned_guards_and_keeps_unguarded_vsnprintf_unknown() {
        let source = r#"
int vsnprintf_stub(char *buf, __SIZE_TYPE__ n);

void sizeof_guard_ok(int v_len) {
    char tmp[4096];
    if (v_len <= 0 || v_len >= sizeof(tmp)) {
        return;
    }
    tmp[v_len] = '\0';
}

void unsigned_guard_ok(__SIZE_TYPE__ len) {
    char addr_buf[46];
    if (len < 46) {
        addr_buf[len] = '\0';
    }
}

void unguarded_vsnprintf_stays_unknown(void) {
    char buf[256];
    int ret = vsnprintf_stub(buf, 255);
    if (ret >= 0) {
        buf[ret] = '\0';
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("sizeof_guard_ok"),
            "expected sizeof_guard_ok clean, got {:?}",
            obs.get("sizeof_guard_ok")
        );
        assert!(
            !obs.contains_key("unsigned_guard_ok"),
            "expected unsigned_guard_ok clean, got {:?}",
            obs.get("unsigned_guard_ok")
        );
        assert!(
            obs.contains_key("unguarded_vsnprintf_stays_unknown"),
            "real unguarded vsnprintf stack write must stay Unknown"
        );
    }

    #[test]
    fn cycle8_for_post_bound_do_kleene_signed_plus_k_and_snprintf_strlen_prove_safe() {
        let source = r#"
int snprintf(char *buf, __SIZE_TYPE__ n, const char *fmt, ...);
__SIZE_TYPE__ strlen(const char *s);
int inflate_stub(void);

void json_parse_digits_shape(const char *s, __SIZE_TYPE__ length) {
    __SIZE_TYPE__ index;
    char buffer[32];
    if (length > sizeof(buffer) - 1) {
        length = sizeof(buffer) - 1;
    }
    for (index = 0; index < length && s[index] != '\0'; index++) {
        buffer[index] = s[index];
    }
    buffer[index] = '\0';
}

void gzip_do_while_shape(void) {
    int buffer_lengths[100];
    int buffer_index = 0;
    do {
        int st = inflate_stub();
        if (st == 0) {
            buffer_lengths[buffer_index] = 1;
            if (buffer_index >= 99) {
                return;
            }
            buffer_index++;
        } else if (st == 1) {
            buffer_lengths[buffer_index] = 2;
            break;
        } else {
            return;
        }
    } while (1);
}

void mp_raw_skip_shape(int max_depth) {
    int depth = 0;
    int pending[64];
    if (max_depth <= 0) {
        max_depth = 64;
    } else if (max_depth > 64) {
        max_depth = 64;
    }
    while (depth >= 0) {
        if (depth + 1 < max_depth) {
            depth++;
            pending[depth] = 1;
        } else {
            depth--;
        }
    }
}

void utils_mkdir_snprintf_strlen_shape(const char *dir) {
    char tmp[4096];
    __SIZE_TYPE__ len;
    int ret = snprintf(tmp, sizeof(tmp), "%s", dir);
    if (ret < 0 || ret >= (int)sizeof(tmp)) {
        return;
    }
    len = strlen(tmp);
    if (len > 0 && tmp[len - 1] == '/') {
        tmp[len - 1] = '\0';
    }
}

void unguarded_do_while_stays_unknown(void) {
    int buffer_lengths[100];
    int buffer_index = 0;
    do {
        buffer_lengths[buffer_index] = 1;
        buffer_index++;
    } while (inflate_stub() == 0);
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        for clean in [
            "json_parse_digits_shape",
            "gzip_do_while_shape",
            "mp_raw_skip_shape",
            "utils_mkdir_snprintf_strlen_shape",
        ] {
            assert!(
                !obs.contains_key(clean),
                "expected {clean} clean, got {:?}",
                obs.get(clean)
            );
        }
        assert!(
            obs.contains_key("unguarded_do_while_stays_unknown"),
            "unguarded do-while increment must stay Unknown"
        );
    }

    #[test]
    fn exact_full_object_read_discharges_and_partial_read_stays_unknown() {
        let source = r#"
__PTRDIFF_TYPE__ read(int fd, void *buf, __SIZE_TYPE__ count);
void consume(void *p);

void full_read_ok(int fd) {
    void *notification;
    while (read(fd, &notification, sizeof(notification)) == sizeof(notification)) {
        consume(notification);
    }
}

void partial_read_stays_unknown(int fd) {
    void *notification;
    if (read(fd, &notification, sizeof(notification)) > 0) {
        consume(notification);
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("full_read_ok"),
            "expected full_read_ok clean, got {:?}",
            obs.get("full_read_ok")
        );
        assert!(
            obs.contains_key("partial_read_stays_unknown"),
            "partial read (> 0) must stay Unknown"
        );
    }

    #[test]
    fn quant_depends_on_discharges_verified_static_callers_and_refuses_violations() {
        use qcore_contract::contract_loader::load_resource_contract_sources;

        let qv = r#"
module contract;

extern fn parse_subseconds_unrelated_refused(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on flb_strptime(_, _, _) -> #p when ret != null ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(len);
    ensures normal resource_return_none();
};

extern fn parse_subseconds_ok(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on parse_len(_) -> #len when ret >= 0 ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(len);
    ensures normal resource_return_none();
};

extern fn parse_subseconds_unguarded(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on parse_len(_) -> #len when ret >= 0 ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(len);
    ensures normal resource_return_none();
};

extern fn copy_prefix_in_bounds_narrow_refused(base: ptr<const, u8>, zone: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on strchr(#base, _) -> #zone when ret != null ensures in_bounds(#zone, #base);
    ensures normal resource_borrowed(base);
    ensures normal resource_borrowed(zone);
    ensures normal resource_return_none();
};

extern fn copy_prefix_in_bounds(base: ptr<const, u8>, zone: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on strchr(#base, _) -> #zone when ret != null ensures in_bounds(#zone, #base);
    ensures normal resource_borrowed(base);
    ensures normal resource_borrowed(zone);
    ensures normal resource_return_none();
};

extern fn exported_consumer_refused(p: ptr<const, u8>, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on parse_len(_) -> #len when ret >= 0 ensures nonneg(#len);
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(len);
    ensures normal resource_return_none();
};
"#;
        let contracts = load_resource_contract_sources(&BTreeMap::from([(
            "depends.qv".to_owned(),
            qv.to_owned(),
        )]))
        .expect("load depends_on contract");

        let source = r#"
const char *flb_strptime(const char *s, const char *fmt, void *tm);
int parse_len(const char *s);
const char *strchr(const char *s, int c);

static int parse_subseconds_unrelated_refused(const char *p, int len) {
    char buf[16];
    if (len > 9) {
        len = 9;
    }
    buf[len + 2] = '\0';
    return len;
}

static int parse_subseconds_ok(const char *p, int len) {
    char buf[16];
    if (len > 9) {
        len = 9;
    }
    buf[len + 2] = '\0';
    return len;
}

static int parse_subseconds_unguarded(const char *p, int len) {
    char buf[16];
    if (len > 9) {
        len = 9;
    }
    buf[len + 2] = '\0';
    return len;
}

static int copy_prefix_in_bounds_narrow_refused(const char *base, const char *zone) {
    char addr_buf[46];
    int len = (int)(zone - base);
    if (len < 46) {
        addr_buf[len] = '\0';
    }
    return len;
}

static int copy_prefix_in_bounds(const char *base, const char *zone) {
    char addr_buf[46];
    __PTRDIFF_TYPE__ len = zone - base;
    if (len < 46) {
        addr_buf[len] = '\0';
    }
    return (int)len;
}

int exported_consumer_refused(const char *p, int len) {
    char buf[16];
    if (len > 9) {
        len = 9;
    }
    buf[len + 2] = '\0';
    return len;
}

int caller_unrelated(const char *s, int s_len, void *tm) {
    const char *p = flb_strptime(s, "%Y", tm);
    if (p != 0) {
        return parse_subseconds_unrelated_refused(p, s_len);
    }
    return -1;
}

int caller_ok(const char *s) {
    int s_len = parse_len(s);
    if (s_len >= 0) {
        return parse_subseconds_ok(s, s_len);
    }
    return -1;
}

int caller_missing_guard(const char *s) {
    int s_len = parse_len(s);
    /* Missing `if (s_len >= 0)` guard! */
    return parse_subseconds_unguarded(s, s_len);
}

int caller_in_bounds(const char *host) {
    const char *zone = strchr(host, '%');
    if (zone != 0) {
        copy_prefix_in_bounds_narrow_refused(host, zone);
        return copy_prefix_in_bounds(host, zone);
    }
    return 0;
}

int caller_exported(const char *s) {
    int s_len = parse_len(s);
    if (s_len >= 0) {
        return exported_consumer_refused(s, s_len);
    }
    return -1;
}
"#;
        let obs = observe(source, &contracts);
        assert!(
            obs.contains_key("parse_subseconds_unrelated_refused"),
            "clause naming unrelated #len must stay Unknown"
        );
        assert!(
            !obs.contains_key("parse_subseconds_ok"),
            "verified static caller with bound #len should discharge nonneg(#len): {:?}",
            obs.get("parse_subseconds_ok")
        );
        assert!(
            obs.contains_key("copy_prefix_in_bounds_narrow_refused"),
            "narrowing (int)(zone - base) without <= INT_MAX bound must stay Unknown"
        );
        assert!(
            !obs.contains_key("copy_prefix_in_bounds"),
            "verified static caller with ptrdiff_t diff should discharge in_bounds(#zone, #base): {:?}",
            obs.get("copy_prefix_in_bounds")
        );
        assert!(
            obs.contains_key("parse_subseconds_unguarded"),
            "missing `when ret >= 0` guard must keep consumer Unknown"
        );
        assert!(
            obs.contains_key("exported_consumer_refused"),
            "non-static exported consumer must never discharge from in-TU callers alone"
        );
    }

    #[test]
    fn card_c1_depends_on_ast_and_cast_gaps_discharge_fail_closed() {
        let contract_source = r#"
module contract;

extern fn snappy_uncompressed_length(buf: ptr<const, u8>, len: usize, result: ptr<mut, u8>) -> bool
contract {
    requires resource_contract_v1;
    quant #depends_on when ret != 0 ensures initialized(#result);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(len);
    ensures normal resource_borrowed(result);
    ensures normal resource_return_none();
};

extern fn long_ret_writer(result: ptr<mut, u8>) -> isize
contract {
    requires resource_contract_v1;
    quant #depends_on when ret != 0 ensures initialized(#result);
    ensures normal resource_borrowed(result);
    ensures normal resource_return_none();
};

extern fn long_ret_zero_writer(result: ptr<mut, u8>) -> isize
contract {
    requires resource_contract_v1;
    quant #depends_on when ret == 0 ensures initialized(#result);
    ensures normal resource_borrowed(result);
    ensures normal resource_return_none();
};

extern fn strchr(s: ptr<const, u8>, c: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    quant #depends_on when ret != null ensures in_bounds(ret, #s);
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(c);
    ensures normal resource_return_interior(s, nullable);
};

extern fn flb_utf8_len(s: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on ensures range(ret, 1..6);
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
};

extern fn flb_input_chunk_flush(ic: ptr<mut, u8>, size: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    quant #depends_on when ret != null ensures initialized(#size);
    ensures normal resource_borrowed(ic);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_none();
};
"#;
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &BTreeMap::from([("c1.qv".to_owned(), contract_source.to_owned())]),
        )
        .expect("load c1 depends_on contracts");
        let source = r#"
typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ssize_t;
extern _Bool snappy_uncompressed_length(const char *buf, size_t len, size_t *result);
extern ssize_t long_ret_writer(size_t *result);
extern ssize_t long_ret_zero_writer(size_t *result);
extern void *flb_malloc(size_t size);
extern char *strchr(const char *s, int c);
extern void *memcpy(void *dst, const void *src, size_t n);
extern int flb_utf8_len(const char *s);
extern int flb_utf8_decode(unsigned int *state, unsigned int *codepoint, unsigned char byte);
extern const void *flb_input_chunk_flush(void *ic, size_t *size);
extern void flb_event_chunk_update(void *evc, char *buf, size_t size);

/* 1. flb_snappy.c:88: _Bool -> int widening IntegralCast preserves != 0 */
int c1_snappy_bool_to_int(const char *in_data, size_t in_len) {
    size_t tmp_len;
    int result;
    result = snappy_uncompressed_length(in_data, in_len, &tmp_len);
    if (result == 0) {
        return -1;
    }
    flb_malloc(tmp_len);
    return 0;
}

/* 1b. Narrowing ssize_t -> int preserves != 0: (int) 0 is 0, so a nonzero
   narrowed value had a nonzero source (card RETURN-CORRELATED-WRITE-BYTE-COUNT,
   QCore.ReturnCorrelatedWrite). */
int c1_narrowing_int_not_zero(void) {
    size_t tmp_len;
    int result;
    result = long_ret_writer(&tmp_len);
    if (result == 0) {
        return -1;
    }
    flb_malloc(tmp_len);
    return 0;
}

/* 1c. Negative control: narrowing does NOT preserve == 0 (1 << 32 narrows to 0) */
int c1_narrowing_int_zero_stays_unproved(void) {
    size_t tmp_len;
    int result;
    result = long_ret_zero_writer(&tmp_len);
    if (result != 0) {
        return -1;
    }
    flb_malloc(tmp_len);
    return 0;
}

/* 2. flb_http_client.c:867: glibc C23 _Generic strchr + if (zone_id) + len = zone_id - out_host */
#define strchr_generic(S, C) \
    _Generic(0 ? (S) : (void *) 1, \
             const void *: (const char *) (strchr(S, C)), \
             default: strchr(S, C))

int c1_http_client_strchr_diff(char *out_host) {
    ssize_t len;
    char *zone_id;
    char addr_buf[46];
    if (out_host && out_host[0] != '[') {
        zone_id = strchr_generic(out_host, '%');
        if (zone_id) {
            len = zone_id - out_host;
            if (len < 46) {
                memcpy(addr_buf, out_host, len);
                addr_buf[len] = '\0';
            }
        }
    }
    return 0;
}

int c1_http_client_strchr_const_generic(const char *out_host) {
    ssize_t len;
    const char *zone_id;
    char addr_buf[46];
    if (out_host && out_host[0] != '[') {
        zone_id = strchr_generic(out_host, '%');
        if (zone_id) {
            len = zone_id - out_host;
            if (len < 46) {
                addr_buf[len] = '\0';
            }
        }
    }
    return 0;
}

/* 2a. Negative control: narrowing ptrdiff_t -> int may turn negative above INT_MAX */
int c1_http_client_strchr_narrowed_int(char *out_host) {
    int len;
    char *zone_id;
    char addr_buf[46];
    if (out_host && out_host[0] != '[') {
        zone_id = strchr_generic(out_host, '%');
        if (zone_id) {
            len = zone_id - out_host;
            if (len < 46) {
                addr_buf[len] = '\0';
            }
        }
    }
    return 0;
}

/* 2b. Negative control: missing if (zone_id) guard must NOT prove non-negative */
int c1_http_client_strchr_unguarded(char *out_host) {
    int len;
    char *zone_id;
    char addr_buf[46];
    zone_id = strchr_generic(out_host, '%');
    len = zone_id - out_host;
    if (len < 46) {
        addr_buf[len] = '\0';
    }
    return 0;
}

/* 3. flb_utils.c:1149: loop-bound only reassigned immediately before break */
int c1_utils_utf8_break_only_reassign(const char *str, size_t str_len, int i) {
    int ret, utf_sequence_length, utf_sequence_number;
    unsigned int state = 0, codepoint = 0;
    char tmp[16];
    utf_sequence_length = flb_utf8_len(str + i);
    for (utf_sequence_number = 0; utf_sequence_number < utf_sequence_length; utf_sequence_number++) {
        ret = flb_utf8_decode(&state, &codepoint, (unsigned char) str[i]);
        if (ret == 12) {
            if (utf_sequence_number == 0) {
                tmp[utf_sequence_number] = str[i];
                utf_sequence_length = utf_sequence_number + 1;
                i++;
            } else {
                utf_sequence_length = utf_sequence_number;
            }
            break;
        }
        tmp[utf_sequence_number] = str[i];
        ++i;
    }
    return 0;
}

/* 3b. Negative control: loop-bound reassigned WITHOUT break must stay unproved */
int c1_utils_utf8_loop_carried_reassign(const char *str, int i, int cond) {
    int utf_sequence_length, utf_sequence_number;
    char tmp[16];
    utf_sequence_length = flb_utf8_len(str + i);
    for (utf_sequence_number = 0; utf_sequence_number < utf_sequence_length; utf_sequence_number++) {
        if (cond) {
            utf_sequence_length = 100;
        }
        tmp[utf_sequence_number] = str[i];
        ++i;
    }
    return 0;
}

/* 3c. Negative control: continue inside exiting branch may loop back with mutated bound */
int c1_utils_utf8_continue_before_break(const char *str, int i, int cond, int other) {
    int utf_sequence_length, utf_sequence_number;
    char tmp[16];
    utf_sequence_length = flb_utf8_len(str + i);
    for (utf_sequence_number = 0; utf_sequence_number < utf_sequence_length; utf_sequence_number++) {
        if (cond) {
            utf_sequence_length = 100;
            if (other) {
                continue;
            }
            break;
        }
        tmp[utf_sequence_number] = str[i];
        ++i;
    }
    return 0;
}

/* 3d. Negative control: break inside an INNER loop does not exit the outer loop */
int c1_utils_utf8_inner_loop_break(const char *str, int i, int cond) {
    int utf_sequence_length, utf_sequence_number, k;
    char tmp[16];
    utf_sequence_length = flb_utf8_len(str + i);
    for (utf_sequence_number = 0; utf_sequence_number < utf_sequence_length; utf_sequence_number++) {
        for (k = 0; k < 2; k++) {
            if (cond) {
                utf_sequence_length = 100;
                break;
            }
        }
        tmp[utf_sequence_number] = str[i];
        ++i;
    }
    return 0;
}

/* 4. flb_engine_dispatch.c:204: (char *) CStyleCastExpr wrapping flb_input_chunk_flush */
int c1_engine_dispatch_cast_flush(void *ic, void *evc) {
    char *buf_data;
    size_t buf_size;
    buf_data = (char *) flb_input_chunk_flush(ic, &buf_size);
    if (!buf_data) {
        return -1;
    }
    flb_event_chunk_update(evc, buf_data, buf_size);
    return 0;
}

/* 4b. Negative control: unguarded flb_input_chunk_flush must stay unproved */
int c1_engine_dispatch_unguarded(void *ic, void *evc) {
    char *buf_data;
    size_t buf_size;
    buf_data = (char *) flb_input_chunk_flush(ic, &buf_size);
    flb_event_chunk_update(evc, buf_data, buf_size);
    return 0;
}

/* 4c. Negative control: integer-to-pointer cast must NOT be treated as pointer-to-pointer BitCast */
int c1_int_to_ptr_cast_stays_unproved(void *evc) {
    char *buf_data;
    size_t buf_size;
    buf_data = (char *) long_ret_writer(&buf_size);
    if (!buf_data) {
        return -1;
    }
    flb_event_chunk_update(evc, buf_data, buf_size);
    return 0;
}
"#;
        let obs = observe(source, &contracts);
        assert!(
            !obs.contains_key("c1_snappy_bool_to_int"),
            "widening _Bool -> int must preserve != 0: {:?}",
            obs.get("c1_snappy_bool_to_int")
        );
        assert!(
            !obs.contains_key("c1_narrowing_int_not_zero"),
            "narrowing ssize_t -> int must preserve != 0: {:?}",
            obs.get("c1_narrowing_int_not_zero")
        );
        assert!(
            obs.contains_key("c1_narrowing_int_zero_stays_unproved"),
            "narrowing ssize_t -> int must not preserve == 0"
        );
        assert!(
            !obs.contains_key("c1_http_client_strchr_diff"),
            "_Generic strchr + if (zone_id) must prove zone_id - out_host >= 0: {:?}",
            obs.get("c1_http_client_strchr_diff")
        );
        assert!(
            !obs.contains_key("c1_http_client_strchr_const_generic"),
            "_Generic const strchr + if (zone_id) must prove zone_id - out_host >= 0: {:?}",
            obs.get("c1_http_client_strchr_const_generic")
        );
        assert!(
            obs.contains_key("c1_http_client_strchr_narrowed_int"),
            "narrowing ptrdiff_t -> int without <= INT_MAX bound must stay unproved"
        );
        assert!(
            obs.contains_key("c1_http_client_strchr_unguarded"),
            "unguarded strchr result must stay unproved"
        );
        assert!(
            !obs.contains_key("c1_utils_utf8_break_only_reassign"),
            "loop-bound reassigned only before unconditional break must preserve upper bound: {:?}",
            obs.get("c1_utils_utf8_break_only_reassign")
        );
        assert!(
            obs.contains_key("c1_utils_utf8_loop_carried_reassign"),
            "loop-carried reassignment of bound must stay unproved"
        );
        assert!(
            obs.contains_key("c1_utils_utf8_continue_before_break"),
            "branch with continue before break must stay unproved"
        );
        assert!(
            obs.contains_key("c1_utils_utf8_inner_loop_break"),
            "break in inner loop must not excuse outer loop bound reassignment"
        );
        assert!(
            !obs.contains_key("c1_engine_dispatch_cast_flush"),
            "pointer-to-pointer (char *) cast on flb_input_chunk_flush must preserve != null: {:?}",
            obs.get("c1_engine_dispatch_cast_flush")
        );
        assert!(
            obs.contains_key("c1_engine_dispatch_unguarded"),
            "unguarded flb_input_chunk_flush must stay unproved"
        );
        assert!(
            obs.contains_key("c1_int_to_ptr_cast_stays_unproved"),
            "IntegralToPointer cast must stay unproved"
        );
    }

    #[test]
    fn f1_correlated_guards_bitmask_conjunct_and_pointer_call_sensitivity() {
        let source = r#"
enum { CMT_FILTER_PREFIX = (1 << 1) };
struct cfg { int limit; unsigned int flags; };
void sink_int(int x);
void sink_ptr(void *p);
void mutate(void);

/* 1a. Conjunct guard `a != 0 && b != 0` + `else if` after bitmask guard
   followed by early-return on the bitmask guard (cmt_filter.c pattern). */
int f1_cmt_filter_else_if_conjunct(unsigned int flags, void *compare_ctx, void *compare) {
    int matched;
    if (flags & CMT_FILTER_PREFIX) {
        matched = 1;
    } else if (compare_ctx != 0 && compare != 0) {
        matched = 2;
    }
    if (flags & CMT_FILTER_PREFIX) {
        sink_int(matched);
        return 0;
    }
    if (compare_ctx != 0 && compare != 0) {
        sink_int(matched);
        return 0;
    }
    return 1;
}

/* 1b. Control: without the early-return on `flags & CMT_FILTER_PREFIX`,
   `compare_ctx && compare` alone does not guarantee `matched` if `flags` was
   also set and `yes` branch did not initialize `matched`. */
int f1_cmt_filter_missing_early_return(unsigned int flags, void *compare_ctx, void *compare) {
    int matched;
    if (flags & CMT_FILTER_PREFIX) {
        mutate();
    } else if (compare_ctx != 0 && compare != 0) {
        matched = 2;
    }
    if (compare_ctx != 0 && compare != 0) {
        sink_int(matched);
    }
    return 0;
}

/* 1c. Bitmask guard with unsigned shift mask + conjunct second `if (G && extra)`. */
void f1_bitmask_unsigned_shift_and_conjunct(unsigned int flags, int extra) {
    int x;
    if (flags & (1U << 3)) {
        x = 42;
    }
    mutate();
    if ((flags & (1U << 3)) && extra) {
        sink_int(x);
    }
}

/* 1d. Pointer-member guard with NO intervening call or memory write discharges. */
void f1_pointer_member_pure_between(struct cfg *c) {
    int x;
    if (c->limit) {
        x = 7;
    }
    int y = 1;
    if (c->limit && y) {
        sink_int(x);
    }
}

/* 1e. Control: pointer-member guard with intervening call stays Unknown (rule 11rb). */
void f1_pointer_member_call_between(struct cfg *c) {
    int x;
    if (c->limit) {
        x = 7;
    }
    mutate();
    if (c->limit) {
        sink_int(x);
    }
}

/* 1f. Control: pointer-member guard with intervening pointer store stays Unknown. */
void f1_pointer_member_store_between(struct cfg *c, int *alias) {
    int x;
    if (c->limit) {
        x = 7;
    }
    *alias = 1;
    if (c->limit) {
        sink_int(x);
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("f1_cmt_filter_else_if_conjunct"),
            "cmt_filter else-if conjunct + bitmask early-return must discharge: {:?}",
            obs.get("f1_cmt_filter_else_if_conjunct")
        );
        assert!(
            obs.contains_key("f1_cmt_filter_missing_early_return"),
            "without early-return on outer guard, inner else-if guard must stay Unknown"
        );
        assert!(
            !obs.contains_key("f1_bitmask_unsigned_shift_and_conjunct"),
            "unsigned shift bitmask guard must survive call and discharge in conjunct: {:?}",
            obs.get("f1_bitmask_unsigned_shift_and_conjunct")
        );
        assert!(
            !obs.contains_key("f1_pointer_member_pure_between"),
            "pure pointer-member guard with no call/store between must discharge: {:?}",
            obs.get("f1_pointer_member_pure_between")
        );
        assert!(
            obs.contains_key("f1_pointer_member_call_between"),
            "call between pointer-member guards must keep Unknown"
        );
        assert!(
            obs.contains_key("f1_pointer_member_store_between"),
            "pointer store between pointer-member guards must keep Unknown"
        );
    }

    #[test]
    fn f1_mk_event_foreach_loop_entry_discharge_and_controls() {
        let source = r#"
struct mk_event { int fd; };
struct epoll_ev { struct { void *ptr; } data; };
struct mk_event_ctx { struct epoll_ev *events; };
struct mk_event_loop { int n_events; struct mk_event_ctx *data; };
void handle_event(struct mk_event *ev);
void mutate_evl(struct mk_event_loop *evl);

/* 2a. Exact mk_event_foreach macro expansion pattern. */
void f1_mk_event_foreach_ok(struct mk_event_loop *evl) {
    struct mk_event *event;
    int __i;
    struct mk_event_ctx *__ctx = evl->data;
    if (evl->n_events > 0) {
        event = (struct mk_event *) __ctx->events[0].data.ptr;
    }
    for (__i = 0; __i < evl->n_events; __i++, event = (struct mk_event *) __ctx->events[__i].data.ptr) {
        handle_event(event);
    }
}

/* 2b. Control: use AFTER the for loop stays Unknown (loop may run 0 times). */
void f1_mk_event_foreach_post_loop_unknown(struct mk_event_loop *evl) {
    struct mk_event *event;
    int __i;
    struct mk_event_ctx *__ctx = evl->data;
    if (evl->n_events > 0) {
        event = (struct mk_event *) __ctx->events[0].data.ptr;
    }
    for (__i = 0; __i < evl->n_events; __i++, event = (struct mk_event *) __ctx->events[__i].data.ptr) {
        handle_event(event);
    }
    handle_event(event);
}

/* 2c. Control: mutating call between `if (evl->n_events > 0)` and `for` stays Unknown. */
void f1_mk_event_foreach_mutated_between(struct mk_event_loop *evl) {
    struct mk_event *event;
    int __i;
    struct mk_event_ctx *__ctx = evl->data;
    if (evl->n_events > 0) {
        event = (struct mk_event *) __ctx->events[0].data.ptr;
    }
    mutate_evl(evl);
    for (__i = 0; __i < evl->n_events; __i++, event = (struct mk_event *) __ctx->events[__i].data.ptr) {
        handle_event(event);
    }
}

/* 2d. Control: loop starting at negative `__i = -1` does NOT imply `evl->n_events > 0`. */
void f1_mk_event_foreach_negative_start(struct mk_event_loop *evl) {
    struct mk_event *event;
    int __i;
    struct mk_event_ctx *__ctx = evl->data;
    if (evl->n_events > 0) {
        event = (struct mk_event *) __ctx->events[0].data.ptr;
    }
    for (__i = -1; __i < evl->n_events; __i++) {
        handle_event(event);
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("f1_mk_event_foreach_ok"),
            "mk_event_foreach pattern must discharge inside loop body: {:?}",
            obs.get("f1_mk_event_foreach_ok")
        );
        assert!(
            obs.contains_key("f1_mk_event_foreach_post_loop_unknown"),
            "post-loop use after mk_event_foreach must stay Unknown"
        );
        assert!(
            obs.contains_key("f1_mk_event_foreach_mutated_between"),
            "mutating call between if and for must keep Unknown"
        );
        assert!(
            obs.contains_key("f1_mk_event_foreach_negative_start"),
            "negative loop start must not imply n_events > 0"
        );
    }

    #[test]
    fn f1_infinite_loop_break_dominated_init_while_for_do() {
        let source = r#"
void use_pair(void *buf, __SIZE_TYPE__ len);
int produce(void **buf, __SIZE_TYPE__ *len);
int step(int k);

/* 3a. `for (;;)` with all breaks dominated by initialization. */
int f1_for_forever_break_ok(int limit) {
    void *buf;
    __SIZE_TYPE__ len;
    for (;;) {
        if (step(limit) < 0) {
            return -1;
        }
        buf = (void *) 0;
        len = 16;
        if (step(limit) == 0) {
            break;
        }
    }
    use_pair(buf, len);
    return 0;
}

/* 3b. Control: `for (;;)` with one break before initialization stays Unknown. */
int f1_for_forever_early_break_unknown(int limit) {
    void *buf;
    __SIZE_TYPE__ len;
    for (;;) {
        if (step(limit) < 0) {
            break;
        }
        buf = (void *) 0;
        len = 16;
        if (step(limit) == 0) {
            break;
        }
    }
    use_pair(buf, len);
    return 0;
}

/* 3c. `while (1U)` with break-dominated initialization. */
int f1_while_1u_break_ok(int limit) {
    void *buf;
    __SIZE_TYPE__ len;
    while (1U) {
        buf = (void *) 0;
        len = 32;
        if (step(limit) == 0) {
            break;
        }
    }
    use_pair(buf, len);
    return 0;
}

/* 3d. `do { ... } while (1)` with break-dominated initialization. */
int f1_do_while_1_break_ok(int limit) {
    void *buf;
    __SIZE_TYPE__ len;
    do {
        if (step(limit) < 0) {
            return -1;
        }
        buf = (void *) 0;
        len = 64;
        if (step(limit) == 0) {
            break;
        }
    } while (1);
    use_pair(buf, len);
    return 0;
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("f1_for_forever_break_ok"),
            "for(;;) with break-dominated init must discharge: {:?}",
            obs.get("f1_for_forever_break_ok")
        );
        assert!(
            obs.contains_key("f1_for_forever_early_break_unknown"),
            "for(;;) with uninitialized break path must stay Unknown"
        );
        assert!(
            !obs.contains_key("f1_while_1u_break_ok"),
            "while(1U) with break-dominated init must discharge: {:?}",
            obs.get("f1_while_1u_break_ok")
        );
        assert!(
            !obs.contains_key("f1_do_while_1_break_ok"),
            "do-while(1) with break-dominated init must discharge: {:?}",
            obs.get("f1_do_while_1_break_ok")
        );
    }

    #[test]
    fn f1_const_local_offset_early_exit_and_fail_closed_lower_bound() {
        let contract_source = r#"
module contract;

extern fn search_ge_neg1(s: ptr<const, u8>, c: i32, len: i32) -> i32
contract {
    requires resource_contract_v1;
    quant #depends_on ensures range(ret, -1..100000);
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(len);
    ensures normal resource_return_none();
};
"#;
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &BTreeMap::from([("f1_test.qv".to_owned(), contract_source.to_owned())]),
        )
        .expect("load f1_test contract");
        let source = r#"
struct uri { const char *data; int len; };
int search_ge_neg1(const char *s, int c, int len);
int search_uncontracted(const char *s, int c, int len);

/* 4a. mk_user.c pattern WITH return_range(-1, ...) contract:
   const offset=2, const user_len=255, limit >= -1 narrowed by `limit != -1`
   to `>= 0` and `limit + offset >= user_len` early-exit to `<= 252 < 255`.
   `u->len` is read again after the call, which may have changed it (rule
   11rd), so its lower bound does not stand. */
int f1_mk_user_const_local_reread(struct uri *u) {
    const int offset = 2;
    const int user_len = 255;
    char user[255];
    int limit;
    if (u->len <= 2) {
        return -1;
    }
    limit = search_ge_neg1(u->data + offset, '/', u->len - offset);
    if (limit == -1) {
        limit = u->len - offset;
    }
    if (limit + offset >= user_len) {
        return -1;
    }
    user[limit] = '\0';
    return 0;
}

/* 4a'. The same read of a local copy, which the call cannot change. */
int f1_mk_user_const_local_copy_ok(struct uri *u) {
    const int offset = 2;
    const int user_len = 255;
    char user[255];
    int limit;
    int len = u->len;
    if (len <= 2) {
        return -1;
    }
    limit = search_ge_neg1(u->data + offset, '/', len - offset);
    if (limit == -1) {
        limit = len - offset;
    }
    if (limit + offset >= user_len) {
        return -1;
    }
    user[limit] = '\0';
    return 0;
}

/* 4b. Control (fail-closed): WITHOUT a lower-bound contract on search_uncontracted,
   `limit` could be `-2`, so `user[limit]` MUST stay Unknown! */
int f1_mk_user_uncontracted_stays_unknown(struct uri *u) {
    const int offset = 2;
    const int user_len = 255;
    char user[255];
    int limit;
    if (u->len <= 2) {
        return -1;
    }
    limit = search_uncontracted(u->data + offset, '/', u->len - offset);
    if (limit == -1) {
        limit = u->len - offset;
    }
    if (limit + offset >= user_len) {
        return -1;
    }
    user[limit] = '\0';
    return 0;
}
"#;
        let obs = observe(source, &contracts);
        assert!(
            !obs.contains_key("f1_mk_user_const_local_copy_ok"),
            "const local offset + user_len with proved lower bound must discharge: {:?}",
            obs.get("f1_mk_user_const_local_copy_ok")
        );
        assert!(
            obs.contains_key("f1_mk_user_const_local_reread"),
            "a member read again after a call keeps no bound"
        );
        assert!(
            obs.contains_key("f1_mk_user_uncontracted_stays_unknown"),
            "uncontracted search callee must NOT fabricate limit >= 0"
        );
    }

    #[test]
    fn f1_radix_division_loop_bound_and_controls() {
        let source = r#"
typedef unsigned long long uint64_t;
typedef unsigned int uint32_t;

/* 5a. mk_lib.c pattern: uint64_t /= 16 runs at most 16 iterations,
   so tmp[i++] (and post-loop tmp[i] = '\0') are in bounds of char tmp[32]. */
void f1_radix_hex_u64_ok(uint64_t num, const char *hex) {
    uint64_t quotient = num;
    int i = 0;
    char tmp[32];
    while (quotient != 0) {
        uint64_t remainder = quotient % 16;
        tmp[i++] = hex[remainder];
        quotient /= 16;
    }
    tmp[i] = '\0';
}

/* 5b. Right-shift variant: uint32_t >>= 4 runs at most 8 iterations. */
void f1_radix_shift_u32_ok(uint32_t num, const char *hex) {
    uint32_t q = num;
    int i = 0;
    char tmp[8];
    while (q != 0) {
        tmp[i++] = hex[q & 15];
        q >>= 4;
    }
}

/* 5c. Control: buffer too small (`char tmp[15]` for 16 hex digits) stays Unknown. */
void f1_radix_too_small_unknown(uint64_t num, const char *hex) {
    uint64_t quotient = num;
    int i = 0;
    char tmp[15];
    while (quotient != 0) {
        uint64_t remainder = quotient % 16;
        tmp[i++] = hex[remainder];
        quotient /= 16;
    }
}

/* 5d. Control: signed right-shift (`>>=`) is implementation-defined in C11 and
   arithmetic shift of `-1` does not terminate -> stays Unknown. */
void f1_radix_signed_unknown(long long num, const char *hex) {
    long long quotient = num;
    int i = 0;
    char tmp[32];
    while (quotient != 0) {
        tmp[i++] = hex[0];
        quotient >>= 4;
    }
}

/* 5e. Control: conditional division inside `if` does NOT guarantee termination bound. */
void f1_radix_conditional_div_unknown(uint64_t num, int cond, const char *hex) {
    uint64_t quotient = num;
    int i = 0;
    char tmp[32];
    while (quotient != 0) {
        tmp[i++] = hex[quotient % 16];
        if (cond) {
            quotient /= 16;
        }
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("f1_radix_hex_u64_ok"),
            "uint64_t /= 16 into char[32] must discharge: {:?}",
            obs.get("f1_radix_hex_u64_ok")
        );
        assert!(
            !obs.contains_key("f1_radix_shift_u32_ok"),
            "uint32_t >>= 4 into char[8] must discharge: {:?}",
            obs.get("f1_radix_shift_u32_ok")
        );
        assert!(
            obs.contains_key("f1_radix_too_small_unknown"),
            "char[15] for 16-iteration u64 hex loop must stay Unknown"
        );
        assert!(
            obs.contains_key("f1_radix_signed_unknown"),
            "signed quotient must stay Unknown"
        );
        assert!(
            obs.contains_key("f1_radix_conditional_div_unknown"),
            "conditional division must stay Unknown"
        );
    }

    #[test]
    fn j1_derived_nonnull_on_return_and_void_pp_cast() {
        let contract_source = r#"
module contract;

extern fn wasm_malloc(module_inst: ptr<mut, u8>, size: u64, p_native: ptr<mut, ptr<mut, u8>>) -> u64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(module_inst);
    ensures normal resource_borrowed(size);
    ensures normal resource_borrowed(p_native);
    ensures normal resource_out_derived_nonnull_on_return(p_native, module_inst, nullable, ne, 0);
    ensures normal resource_return_none();
};
"#;
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &BTreeMap::from([("j1_wasm.qv".to_owned(), contract_source.to_owned())]),
        )
        .expect("load j1_wasm contract");
        let source = r#"
unsigned int wasm_malloc(void *module_inst, __SIZE_TYPE__ size, void **p_native);
void use_ptr(char *p);
void use_char(char c);

/* 1a. wasm_copy_value pattern: `(void **) &native` + `if (offset != 0)`. */
unsigned int j1_wasm_copy_ok(void *inst, __SIZE_TYPE__ len) {
    unsigned int offset;
    char *native;
    offset = wasm_malloc(inst, len + 1, (void **) &native);
    if (offset != 0) {
        use_ptr(native);
    }
    return offset;
}

/* 1b. Control: unchecked use after wasm_malloc stays Unknown. */
unsigned int j1_wasm_unchecked_unknown(void *inst, __SIZE_TYPE__ len) {
    unsigned int offset;
    char *native;
    offset = wasm_malloc(inst, len + 1, (void **) &native);
    use_ptr(native);
    return offset;
}

/* 1c. Control: use on `offset == 0` branch stays Unknown. */
unsigned int j1_wasm_zero_branch_unknown(void *inst, __SIZE_TYPE__ len) {
    unsigned int offset;
    char *native;
    offset = wasm_malloc(inst, len + 1, (void **) &native);
    if (offset == 0) {
        use_ptr(native);
    }
    return offset;
}

/* 1d. Control: `(void **) &small_char` (not a pointer-to-pointer) stays Unknown. */
unsigned int j1_wasm_non_ptr_cast_unknown(void *inst, __SIZE_TYPE__ len) {
    unsigned int offset;
    char small_char;
    offset = wasm_malloc(inst, len + 1, (void **) &small_char);
    if (offset != 0) {
        use_char(small_char);
    }
    return offset;
}
"#;
        let obs = observe(source, &contracts);
        assert!(
            !obs.contains_key("j1_wasm_copy_ok"),
            "resource_out_derived_nonnull_on_return with (void **)&native must discharge: {:?}",
            obs.get("j1_wasm_copy_ok")
        );
        assert!(
            obs.contains_key("j1_wasm_unchecked_unknown"),
            "unchecked use must stay Unknown"
        );
        assert!(
            obs.contains_key("j1_wasm_zero_branch_unknown"),
            "use on failure branch must stay Unknown"
        );
        assert!(
            obs.contains_key("j1_wasm_non_ptr_cast_unknown"),
            "(void **)&char must not peel as pointer-to-pointer"
        );
    }

    #[test]
    fn j1_two_level_pointer_guard_with_field_address_taken() {
        let source = r#"
struct ev { int fd; };
struct ev_ctx { struct ev *events[4]; };
struct ev_loop { int n_events; struct ev_ctx *data; };
struct worker {
    struct ev_loop *event_loop;
    int mutex;
    int control_channel[2];
};
void lock_mutex(int *m);
void escape_worker(struct worker **w);
void dispatch(struct ev *e);
void side_effect(void);

/* 2a. downstream_worker_thread pattern: `&worker->mutex` and
   `&worker->control_channel[0]` take addresses of pointee fields, NOT of
   the local pointer `worker` itself, so `worker->event_loop->n_events > 0`
   correlates with `for (__i = 0; __i < worker->event_loop->n_events; ...)`. */
void j1_two_level_ptr_ok(void *data) {
    struct worker *worker;
    struct ev *event;
    worker = (struct worker *) data;
    lock_mutex(&worker->mutex);
    lock_mutex(&worker->control_channel[0]);
    {
        int __i;
        struct ev_ctx *__ctx = worker->event_loop->data;
        if (worker->event_loop->n_events > 0) {
            event = __ctx->events[0];
        }
        for (__i = 0;
             __i < worker->event_loop->n_events;
             __i++, event = ((__i < worker->event_loop->n_events) ? __ctx->events[__i] : (void *) 0)) {
            dispatch(event);
        }
    }
}

/* 2b. Control: `&worker` takes address of local `worker` itself -> stays Unknown. */
void j1_worker_addr_taken_unknown(void *data) {
    struct worker *worker;
    struct ev *event;
    worker = (struct worker *) data;
    escape_worker(&worker);
    {
        int __i;
        struct ev_ctx *__ctx = worker->event_loop->data;
        if (worker->event_loop->n_events > 0) {
            event = __ctx->events[0];
        }
        for (__i = 0; __i < worker->event_loop->n_events; __i++) {
            dispatch(event);
        }
    }
}

/* 2c. Control: call between `if` and `for` invalidates `through_pointer` guard. */
void j1_two_level_ptr_call_between_unknown(void *data) {
    struct worker *worker;
    struct ev *event;
    worker = (struct worker *) data;
    lock_mutex(&worker->mutex);
    {
        int __i;
        struct ev_ctx *__ctx = worker->event_loop->data;
        if (worker->event_loop->n_events > 0) {
            event = __ctx->events[0];
        }
        side_effect();
        for (__i = 0; __i < worker->event_loop->n_events; __i++) {
            dispatch(event);
        }
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("j1_two_level_ptr_ok"),
            "2-level pointer guard with &worker->field must discharge: {:?}",
            obs.get("j1_two_level_ptr_ok")
        );
        assert!(
            obs.contains_key("j1_worker_addr_taken_unknown"),
            "address-taken local pointer &worker must stay Unknown"
        );
        assert!(
            obs.contains_key("j1_two_level_ptr_call_between_unknown"),
            "call between if and for must invalidate through_pointer guard"
        );
    }

    #[test]
    fn j1_correlated_sentinel_exit_if_else_if_chains() {
        let source = r#"
void my_exit(int code) __attribute__((noreturn));
void use_help(void *buf, __SIZE_TYPE__ sz);
void use_size(__SIZE_TYPE__ sz);

static void fill_help(void **buf, __SIZE_TYPE__ *sz) {
    *buf = (void *) 0;
    *sz = 42;
}

static int decode_maybe(int ok, __SIZE_TYPE__ *out_sz) {
    if (!ok) {
        return -1;
    }
    *out_sz = 10;
    return 0;
}

static int decode_always(__SIZE_TYPE__ *out_sz) {
    *out_sz = 20;
    return 0;
}

/* 4a. Pattern A (flb_help_plugin): `opt = NULL`, every branch that sets `opt`
   initializes `help_buf` & `help_size`, omitted `else` keeps `opt == NULL`,
   and `if (!opt) my_exit(1)` eliminates the omitted `else`. */
void j1_pattern_a_help_plugin_ok(int type, void *a, void *b, void *c) {
    void *opt = (void *) 0;
    void *help_buf;
    __SIZE_TYPE__ help_size;
    if (type == 1) {
        opt = a;
        fill_help(&help_buf, &help_size);
    } else if (type == 2) {
        opt = b;
        fill_help(&help_buf, &help_size);
    } else if (type == 3) {
        opt = c;
        fill_help(&help_buf, &help_size);
    }
    if (!opt) {
        my_exit(1);
    }
    use_help(help_buf, help_size);
}

/* 4b. Pattern A negative control: one branch sets `opt` WITHOUT initializing
   `help_buf`/`help_size` -> stays Unknown. */
void j1_pattern_a_missing_init_unknown(int type, void *a, void *b) {
    void *opt = (void *) 0;
    void *help_buf;
    __SIZE_TYPE__ help_size;
    if (type == 1) {
        opt = a;
        fill_help(&help_buf, &help_size);
    } else if (type == 2) {
        opt = b;
    }
    if (!opt) {
        my_exit(1);
    }
    use_help(help_buf, help_size);
}

/* 4c. Pattern B (flb_parser_decoder_do): `ret = -1` before loop, `if/else if`
   calls decoders that initialize `dec_size` on `ret != -1`, `if (ret == -1)`
   continues/breaks, and `dec_size` is initialized on all non-sentinel `continue`
   paths. */
void j1_pattern_b_decoder_loop_ok(int n, int backend, int ok, int try_next, int do_next) {
    int ret = -1;
    __SIZE_TYPE__ dec_size;
    int i;
    for (i = 0; i < n; i++) {
        if (backend == 1) {
            ret = decode_maybe(ok, &dec_size);
        } else if (backend == 2) {
            ret = decode_always(&dec_size);
        }
        if (ret == -1) {
            if (try_next) {
                continue;
            }
            break;
        }
        use_size(dec_size);
        dec_size = 0;
        if (do_next) {
            continue;
        }
        break;
    }
}

/* 4d. Pattern B negative control: one branch sets `ret = 0` without
   initializing `dec_size` -> stays Unknown. */
void j1_pattern_b_missing_init_unknown(int n, int backend, int ok) {
    int ret = -1;
    __SIZE_TYPE__ dec_size;
    int i;
    for (i = 0; i < n; i++) {
        if (backend == 1) {
            ret = decode_maybe(ok, &dec_size);
        } else if (backend == 2) {
            ret = 0;
        }
        if (ret == -1) {
            continue;
        }
        use_size(dec_size);
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("j1_pattern_a_help_plugin_ok"),
            "Pattern A sentinel-exit if/else-if chain must discharge: {:?}",
            obs.get("j1_pattern_a_help_plugin_ok")
        );
        assert!(
            obs.contains_key("j1_pattern_a_missing_init_unknown"),
            "Pattern A with branch setting opt without init must stay Unknown"
        );
        assert!(
            !obs.contains_key("j1_pattern_b_decoder_loop_ok"),
            "Pattern B sentinel-exit decoder loop must discharge: {:?}",
            obs.get("j1_pattern_b_decoder_loop_ok")
        );
        assert!(
            obs.contains_key("j1_pattern_b_missing_init_unknown"),
            "Pattern B with branch setting ret=0 without init must stay Unknown"
        );
    }

    #[test]
    fn j1_signed_radix_division_loop_bound_and_controls() {
        let source = r#"
/* 5a. chunk_header (lib/monkey/mk_server/mk_lib.c:645): signed `int quotient`,
   `i = 1`, `char tmp[32]`, `quotient = quotient / 16` -> at most 8 iterations,
   so `i` is in [1, 8] < 32. */
void j1_chunk_header_signed_int_ok(int num, const char *hex) {
    int i = 1;
    int quotient = num;
    char tmp[32];
    while (quotient != 0) {
        int remainder = quotient % 16;
        tmp[i++] = hex[remainder & 15];
        quotient = quotient / 16;
    }
}

/* 5b. Signed 64-bit `/=` 16 -> at most 16 iterations -> fits in `char tmp[16]`. */
void j1_signed_i64_div_assign_ok(long long num, const char *hex) {
    int i = 0;
    long long quotient = num;
    char tmp[16];
    while (quotient != 0) {
        tmp[i++] = hex[0];
        quotient /= 16;
    }
}

/* 5c. Control: signed `int` `/ 16` starting at `i = 1` reaches `i = 8`, which
   is out of bounds for `char tmp[8]` -> stays Unknown. */
void j1_signed_int_too_small_unknown(int num, const char *hex) {
    int i = 1;
    int quotient = num;
    char tmp[8];
    while (quotient != 0) {
        tmp[i++] = hex[0];
        quotient = quotient / 16;
    }
}

/* 5d. Control: signed `>>` is implementation-defined / non-terminating -> Unknown. */
void j1_signed_shift_unknown(int num, const char *hex) {
    int i = 0;
    int quotient = num;
    char tmp[32];
    while (quotient != 0) {
        tmp[i++] = hex[0];
        quotient = quotient >> 4;
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        assert!(
            !obs.contains_key("j1_chunk_header_signed_int_ok"),
            "signed int quotient = quotient / 16 into char[32] must discharge: {:?}",
            obs.get("j1_chunk_header_signed_int_ok")
        );
        assert!(
            !obs.contains_key("j1_signed_i64_div_assign_ok"),
            "signed long long quotient /= 16 into char[16] must discharge: {:?}",
            obs.get("j1_signed_i64_div_assign_ok")
        );
        assert!(
            obs.contains_key("j1_signed_int_too_small_unknown"),
            "i=1 + 8 iterations into char[8] must stay Unknown"
        );
        assert!(
            obs.contains_key("j1_signed_shift_unknown"),
            "signed right shift must stay Unknown"
        );
    }

    #[test]
    fn v2_array_index_refinement_unsigned_shift_sizeof_and_oob_unsafe() {
        let source = r#"
void v2_unsigned_mod_ok(unsigned int i) {
    char buf[32];
    buf[i % 32] = 1;
}
void v2_bitmask_ok(unsigned int i) {
    char buf[16];
    buf[i & 15] = 1;
}
void v2_unsigned_shift_ok(unsigned int x) {
    char buf[16];
    buf[x >> 28] = 1;
}
void v2_sizeof_elem_loop_ok(void) {
    int events[16];
    for (__SIZE_TYPE__ i = 0; i < sizeof(events) / sizeof(events[0]); i++) {
        events[i] = 1;
    }
}
void v2_signed_mod_unknown(int i) {
    char buf[32];
    buf[i % 32] = 1;
}
void v2_signed_shift_unknown(int x) {
    char buf[16];
    buf[x >> 28] = 1;
}
void v2_provable_oob_unsafe(void) {
    char buf[32];
    buf[32] = 1;
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        for ok_fn in [
            "v2_unsigned_mod_ok",
            "v2_bitmask_ok",
            "v2_unsigned_shift_ok",
            "v2_sizeof_elem_loop_ok",
        ] {
            assert!(
                !obs.contains_key(ok_fn),
                "{ok_fn} should discharge Safe, got: {:?}",
                obs.get(ok_fn)
            );
        }
        for unk_fn in ["v2_signed_mod_unknown", "v2_signed_shift_unknown"] {
            let rows = obs.get(unk_fn).expect("must stay Unknown");
            assert_eq!(rows.len(), 1, "{unk_fn}: {rows:?}");
            assert_eq!(rows[0].kind, ObservationKind::FixedArrayWrite);
            assert_eq!(rows[0].status, qcore_schemas::verdict::Verdict::Unknown);
        }
        let oob = obs
            .get("v2_provable_oob_unsafe")
            .expect("provable OOB must be flagged");
        assert_eq!(oob.len(), 1, "oob: {oob:?}");
        assert_eq!(oob[0].kind, ObservationKind::FixedArrayWrite);
        assert_eq!(oob[0].status, qcore_schemas::verdict::Verdict::Unsafe);
    }

    #[test]
    fn snprintf_percent_p_preserves_pointer_guard_while_percent_n_invalidates_fail_closed() {
        let contracts =
            qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
                "snprintf_guard.qv".to_owned(),
                r#"
module contract;
extern fn snprintf(dst: ptr<mut, u8>, n: usize, fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(n);
    ensures normal resource_borrowed(fmt);
    ensures normal resource_variadic_borrowed_tail();
    ensures normal resource_return_none();
};
extern fn log_vals(a: i64, b: i64) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
};
"#
                .to_owned(),
            )]))
            .expect("parse contracts");
        let source = r#"
struct ctx_s { const char *limit; };
struct chunk_s { int fd; };
int snprintf(char *dst, __SIZE_TYPE__ n, const char *fmt, ...);
void log_vals(long long a, long long b);

void ok_snprintf_percent_p(struct ctx_s *ctx, struct chunk_s *src) {
    char name[64];
    long long cur;
    long long max;
    if (ctx->limit) {
        cur = 10;
        max = 100;
    }
    snprintf(name, sizeof(name), "%p", (void *) src);
    if (ctx->limit) {
        log_vals(cur, max);
    }
}

void unk_snprintf_percent_n(struct ctx_s *ctx, struct chunk_s *src) {
    char name[64];
    long long cur;
    long long max;
    if (ctx->limit) {
        cur = 10;
        max = 100;
    }
    snprintf(name, sizeof(name), "%n", (void *) src);
    if (ctx->limit) {
        log_vals(cur, max);
    }
}
"#;
        let obs = observe(source, &contracts);
        assert!(
            !obs.contains_key("ok_snprintf_percent_p"),
            "snprintf(\"%p\", (void *)src) must preserve ctx->limit guard, got: {:?}",
            obs.get("ok_snprintf_percent_p")
        );
        let bad = obs
            .get("unk_snprintf_percent_n")
            .expect("snprintf(\"%n\", ...) must invalidate pointer guard fail-closed");
        assert!(
            bad.iter()
                .any(|r| r.kind == ObservationKind::UninitializedCallArgument),
            "expected UninitializedCallArgument for %n, got: {bad:?}"
        );
    }

    #[test]
    fn fresh_owned_heap_and_disjoint_loop_calls_preserve_formal_pointer_guard() {
        let contracts =
            qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
                "help_guard.qv".to_owned(),
                r#"
module contract;
extern fn get_map(cfg: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cfg);
    ensures normal resource_return_owned(nullable);
};
extern fn destroy_map(map: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(map, nonnull);
    ensures normal resource_return_none();
};
extern fn pack_entry(pck: ptr<mut, u8>, entry: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pck);
    ensures normal resource_borrowed(entry);
    ensures normal resource_return_none();
};
"#
                .to_owned(),
            )]))
            .expect("parse contracts");
        let source = r#"
struct mk_list { struct mk_list *next; };
struct cfg_s { int x; };
struct entry_s { int v; struct mk_list _head; };
struct ins_s { int flags; struct cfg_s *config; struct mk_list _head; };
struct pck_s { int n; };

struct mk_list *get_map(struct cfg_s *cfg);
void destroy_map(struct mk_list *map);
void pack_entry(struct pck_s *pck, struct entry_s *entry);

void ok_help_output_shape(struct ins_s *ins) {
    struct pck_s pck = {0};
    struct mk_list *http_map;
    struct mk_list *tls_map;
    struct mk_list *head;
    struct entry_s *m;

    if (ins->flags & 2) {
        tls_map = get_map(ins->config);
    }
    if (ins->flags & 4) {
        http_map = get_map(ins->config);
        if (http_map) {
            for (head = http_map->next; head != http_map; head = head->next) {
                m = (struct entry_s *)0;
                pack_entry(&pck, m);
            }
            destroy_map(http_map);
        }
    }
    if (ins->flags & 2) {
        destroy_map(tls_map);
    }
}

void unk_non_fresh_list_destroy_invalidates(struct ins_s *ins, struct mk_list *ext_map) {
    struct mk_list *tls_map;
    if (ins->flags & 2) {
        tls_map = get_map(ins->config);
    }
    destroy_map(ext_map);
    if (ins->flags & 2) {
        destroy_map(tls_map);
    }
}
"#;
        let obs = observe(source, &contracts);
        assert!(
            !obs.contains_key("ok_help_output_shape"),
            "fresh owned http_map + disjoint loop calls must preserve ins->flags guard, got: {:?}",
            obs.get("ok_help_output_shape")
        );
        let bad = obs.get("unk_non_fresh_list_destroy_invalidates").expect(
            "non-fresh embedded mk_list * destroy must invalidate ins->flags guard fail-closed",
        );
        assert!(
            bad.iter()
                .any(|r| r.kind == ObservationKind::UninitializedCallArgument),
            "expected UninitializedCallArgument for non-fresh ext_map, got: {bad:?}"
        );
    }

    #[test]
    fn same_tu_param_only_helper_preserves_disjoint_pointer_guard() {
        let contracts =
            qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
                "log_only.qv".to_owned(),
                r#"
module contract;
extern fn log_vals(a: i64, b: i64) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
};
extern fn chunk_content_size(ch: ptr<mut, u8>) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_return_none();
};
"#
                .to_owned(),
            )]))
            .expect("parse contracts");
        let source = r#"
struct mk_list { struct mk_list *next; };
struct chunk_s { struct mk_list _head; };
struct stream_s { struct mk_list chunks; };
struct ctx_s { const char *storage_rejected_limit; };
void log_vals(long long a, long long b);
long long chunk_content_size(struct chunk_s *ch);

static long long dlq_total_size(struct stream_s *st) {
    long long total = 0;
    struct mk_list *head;
    struct chunk_s *ch;
    for (head = st->chunks.next; head != &st->chunks; head = head->next) {
        ch = (struct chunk_s *)0;
        long long sz = chunk_content_size(ch);
        if (sz > 0) {
            total += sz;
        }
    }
    return total;
}

static inline void sanitize_name(const char *in, char *out, __SIZE_TYPE__ out_sz) {
    __SIZE_TYPE__ i;
    if (out_sz == 0) {
        return;
    }
    if (!in) {
        in = "no-tag";
    }
    for (i = 0; i < out_sz - 1 && in[i] != '\0'; i++) {
        out[i] = (in[i] == '/') ? '_' : in[i];
    }
    out[i] = '\0';
}

void ok_storage_quarantine_shape(struct ctx_s *ctx, struct stream_s *dlq, const char *tag, const char *out_name) {
    char safe_tag[64];
    char safe_out[64];
    long long current_size;
    long long max_size;

    if (ctx->storage_rejected_limit) {
        max_size = 100;
        current_size = dlq_total_size(dlq);
    }
    sanitize_name(tag, safe_tag, sizeof(safe_tag));
    sanitize_name(out_name ? out_name : "out", safe_out, sizeof(safe_out));
    if (ctx->storage_rejected_limit) {
        log_vals(current_size, max_size);
    }
}
"#;
        let obs = observe(source, &contracts);
        assert!(
            !obs.contains_key("ok_storage_quarantine_shape"),
            "same-TU param-only sanitize_name must preserve ctx->storage_rejected_limit guard, got: {:?}",
            obs.get("ok_storage_quarantine_shape")
        );
    }

    #[test]
    fn loop_address_taken_scalar_and_ptr_locals_cannot_alias_guarded_struct() {
        let contracts =
            qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
                "sp_loop.qv".to_owned(),
                r#"
module contract;
extern fn sp_proc(out_buf: ptr<mut, ptr<mut, u8>>, out_size: ptr<mut, u8>, task: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(gt, 0, resource_out(out_buf, nullable));
    ensures normal resource_on_return(le, 0, resource_borrowed(out_buf));
    ensures normal resource_borrowed(out_size);
    ensures normal resource_on_return(gt, 0, resource_written(out_size));
    ensures normal resource_borrowed(task);
    ensures normal resource_field_unchanged(task, aggregate_keys);
    ensures normal resource_field_unchanged(task, window.type);
    ensures normal resource_return_none();
};
extern fn sp_pack(out_buf: ptr<mut, ptr<mut, u8>>, out_size: ptr<mut, u8>, task: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_out(out_buf, nullable);
    ensures normal resource_borrowed(out_size);
    ensures normal resource_written(out_size);
    ensures normal resource_borrowed(task);
    ensures normal resource_field_unchanged(task, aggregate_keys);
    ensures normal resource_field_unchanged(task, window.type);
    ensures normal resource_return_none();
};
extern fn use_out(buf: ptr<mut, u8>, sz: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(sz);
    ensures normal resource_return_none();
};
"#
                .to_owned(),
            )]))
            .expect("parse contracts");
        let source = r#"
struct win_s { int type; };
struct task_s { int aggregate_keys; struct win_s window; };
void sp_pack(char **out_buf, __SIZE_TYPE__ *out_size, struct task_s *task);
void use_out(char *buf, __SIZE_TYPE__ sz);

static int sp_proc(char **out_buf, __SIZE_TYPE__ *out_size, struct task_s *task) {
    int records = 0;
    if (!task) {
        return -1;
    }
    if (task->aggregate_keys == 2) {
        return 0;
    }
    records++;
    *out_buf = (char *)0;
    *out_size = 1;
    return records;
}

void ok_sp_do_loop(struct task_s *tasks, int n) {
    char *out_buf;
    __SIZE_TYPE__ out_size;
    struct task_s *task;
    int ret;
    for (int i = 0; i < n; i++) {
        task = &tasks[i];
        if (task->aggregate_keys == 1) {
            ret = 1;
            if (task->window.type == 0) {
                sp_pack(&out_buf, &out_size, task);
            }
        } else {
            ret = sp_proc(&out_buf, &out_size, task);
            if (ret == -1) {
                continue;
            }
        }
        if (ret == 0) {
            continue;
        }
        if (task->aggregate_keys != 1 || task->window.type == 0) {
            use_out(out_buf, out_size);
        }
    }
}
"#;
        let obs = observe(source, &contracts);
        assert!(
            !obs.contains_key("ok_sp_do_loop"),
            "standalone stack &out_buf/&out_size cannot alias struct task_s *task in loop, got: {:?}",
            obs.get("ok_sp_do_loop")
        );
    }

    /// Card ARRAY-BOUNDS-INDEX-INVALIDATION, sixth step: a fresh object, a
    /// guard kept through a loop and the arguments a format only reads,
    /// crossed with every event. In each function `v` is set under
    /// `ins->flags` and read under the same test; an `unk_` one may change
    /// `ins->flags` between the two.
    #[test]
    fn guards_kept_across_fresh_objects_and_loops_end_at_every_event() {
        let contracts =
            qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
                "guard_events.qv".to_owned(),
                r#"
module contract;
extern fn make(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
};
extern fn own_make(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
};
extern fn look_up(k: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(reference);
};
extern fn wrap(kept: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(kept);
    ensures normal resource_return_owned(nonnull);
    ensures normal resource_retained_by(kept, result);
};
extern fn touch(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
extern fn put(owner: ptr<mut, u8>, item: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(owner, nonnull);
    ensures normal resource_stored(item, owner, nonnull);
    ensures normal resource_return_none();
};
extern fn touch_other(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
extern fn touch_slot(at: ptr<mut, u8>, o: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(at);
    ensures normal resource_borrowed(o);
    ensures normal resource_return_none();
};
extern fn log_line(k: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(k);
    ensures normal resource_variadic_borrowed_tail();
    ensures normal resource_return_none();
};
extern fn pack(p: ptr<mut, u8>, v: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(v);
    ensures normal resource_callback_registry_invoked(p, _, _);
    ensures normal resource_return_none();
};
extern fn publish(entry: ptr<mut, u8>, list: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(entry);
    ensures normal resource_published(entry, list);
    ensures normal resource_borrowed(list);
    ensures normal resource_return_none();
};
extern fn use_int(v: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};
extern fn snprintf(dst: ptr<mut, u8>, n: usize, fmt: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(n);
    ensures normal resource_borrowed(fmt);
    ensures normal resource_variadic_borrowed_tail();
    ensures normal resource_return_none();
};
"#
                .to_owned(),
            )]))
            .expect("parse contracts");
        let prelude = r#"
struct other_s;
struct ins_s { int flags; struct ins_s *owner; int n; };
struct ins_s *make(int k);
struct ins_s *own_make(int k);
struct ins_s *look_up(int k);
struct ins_s *wrap(struct ins_s *kept);
int touch(struct ins_s *p);
void put(struct ins_s *owner, struct ins_s *item);
void use_int(int v);
int pack(struct ins_s *p, int v);
void publish(struct ins_s *entry, struct ins_s *list);
void log_line(int k, ...);
void touch_slot(struct ins_s **at, struct other_s *o);
void mystery(struct ins_s *a, struct ins_s *b);
int snprintf(char *dst, __SIZE_TYPE__ n, const char *fmt, ...);
int setjmp(int *env);
extern struct ins_s *shared;
struct ins_s *own_make(int k) { return shared; }
struct other_s { struct other_s *next; struct ins_s *in; int n; };
struct box_s { struct ins_s in; int n; };
int touch_other(struct other_s *o);
static void h_fill(char *out, const char *in, int n) {
    int i;
    if (!in) { in = "none"; }
    for (i = 0; i < n; i++) { out[i] = in[i]; }
}
static void h_step(char *out, const char *in, int n) { while (n-- > 0) { *out = *in; out++; } }
static void h_walk(struct other_s *o) {
    struct other_s *at;
    int sum = 0;
    for (at = o->next; at; at = at->next) { sum += touch_other(at); }
    o->n = sum;
}
static void h_walk_param(struct other_s *o, int *n) { o = o->next; o->n = *n; }
static void h_own_objects(struct other_s *o) {
    struct ins_s s = {0};
    int a[3];
    a[0] = 1;
    s.flags = a[0];
    touch(&s);
    o->n = s.flags;
}
static int h_count_ins(struct ins_s *o) {
    int n = 0;
    struct ins_s *at;
    for (at = o->owner; at != o; at = at->owner) { n++; }
    return n;
}
static void h_link(struct ins_s *o, struct ins_s *i) { o->owner = i; }
static void h_reset(struct ins_s *o) { o->flags = 0; }
static void h_reset_int(int *o) { *o = 0; }
static void h_reset_index(int *o) { o[0] = 0; }
static void h_moved_param(struct other_s *o, struct ins_s *i) { i = o->in; i->flags = 0; }
static void h_moved_in_loop(struct other_s *o, struct ins_s *i) {
    int k;
    for (k = 0; k < 2; k++) { i->flags = 0; i = o->in; }
}
static void h_local_index(struct other_s *o) { int *q = &o->in->flags; q[0] = 0; o->n = 1; }
static void h_local_array_of_pointers(struct other_s *o) {
    struct ins_s *q[1] = { o->in };
    q[0]->flags = 0;
}
static void h_cast(struct other_s *o) { ((struct ins_s *)o)->flags = 0; }
static void h_call_reached(struct other_s *o) { struct ins_s *i = o->in; touch(i); }
static void h_call_member(struct other_s *o) { touch(o->in); }
static void h_call_moved(struct other_s *o, struct ins_s *i) { i = o->in; touch(i); }
static void h_call_exposed(struct other_s *o, struct ins_s *i) {
    touch_slot(&i, o);
    i->flags = 0;
}
static void h_call_unknown(struct other_s *o) { mystery(o->in, 0); }
static void h_global(int *o) { shared->flags = 0; *o = 0; }
static void h_static_local(struct other_s *o) { static struct ins_s *s; s = o->in; s->flags = 0; }
static void h_box(struct box_s *b) { b->in.flags = 0; }
static void h_box_walk(struct other_s *o, struct box_s *b) { b = (struct box_s *)o->in; b->n = 0; }
static void h_asm(struct other_s *o) { __asm__ volatile("" ::: "memory"); o->n = 0; }
"#;
        // name, parameters, before the first test, between the two tests.
        let ins = "struct ins_s *ins";
        let cases: &[(&str, &str, &str, &str)] = &[
            // A fresh object handed to a call.
            ("ok_fresh", ins, "struct ins_s *p = make(k);", "touch(p);"),
            (
                "ok_fresh_assigned",
                ins,
                "struct ins_s *p; p = make(k);",
                "touch(p);",
            ),
            (
                "ok_fresh_after_branch",
                ins,
                "struct ins_s *p; if (k) p = make(1); else p = make(2);",
                "touch(p);",
            ),
            (
                "ok_fresh_kept_through_local_store",
                ins,
                "struct ins_s *p = make(k); int n = 0; n = k;",
                "touch(p);",
            ),
            (
                "ok_fresh_kept_through_a_callback",
                ins,
                "struct ins_s *p = make(k); struct ins_s own = {0}; pack(&own, k);",
                "touch(p);",
            ),
            (
                "unk_published_links",
                ins,
                "struct ins_s *p = make(k); publish(p, ins);",
                "touch(p);",
            ),
            (
                "unk_formal_becomes_fresh",
                ins,
                "struct ins_s *p = make(k); if (!p) return; ins = p;",
                "touch(p);",
            ),
            (
                "unk_formal_becomes_fresh_later",
                ins,
                "struct ins_s *p = make(k); if (k) ins = p;",
                "touch(p);",
            ),
            (
                "unk_reassigned",
                ins,
                "struct ins_s *p = make(k); p = ins;",
                "touch(p);",
            ),
            (
                "unk_reassigned_between",
                ins,
                "struct ins_s *p = make(k);",
                "p = ins; touch(p);",
            ),
            (
                "unk_reassigned_on_one_path",
                ins,
                "struct ins_s *p = make(k); if (k) p = ins;",
                "touch(p);",
            ),
            (
                "unk_reassigned_in_comma",
                ins,
                "struct ins_s *p = make(k);",
                "touch((p = ins, p));",
            ),
            (
                "unk_chosen",
                ins,
                "struct ins_s *p = k ? make(k) : ins;",
                "touch(p);",
            ),
            (
                "unk_volatile_pointer",
                ins,
                "struct ins_s *volatile p = make(k);",
                "touch(p);",
            ),
            (
                "unk_static_pointer",
                ins,
                "static struct ins_s *p; p = make(k); mystery(ins, 0);",
                "touch(p);",
            ),
            (
                "unk_global_pointer",
                ins,
                "shared = make(k);",
                "touch(shared);",
            ),
            (
                "unk_address_taken",
                ins,
                "struct ins_s *p = make(k); struct ins_s **pp = &p; *pp = ins;",
                "touch(p);",
            ),
            (
                "unk_asm",
                ins,
                "struct ins_s *p = make(k); __asm__(\"\" : \"+r\"(p));",
                "touch(p);",
            ),
            (
                "unk_label",
                ins,
                "struct ins_s *p; p = ins; if (k) goto l; p = make(k); l:;",
                "touch(p);",
            ),
            (
                "unk_label_later",
                ins,
                "struct ins_s *p = make(k); again:;",
                "touch(p); p = ins; if (k) goto again;",
            ),
            (
                "unk_case",
                ins,
                "struct ins_s *p = ins; switch (k) { case 1: p = make(k); case 2: ; }",
                "touch(p);",
            ),
            (
                "unk_second_return",
                ins,
                "struct ins_s *p = make(k); int env[8]; if (setjmp(env)) k = 1;",
                "touch(p);",
            ),
            (
                "unk_member_store_links",
                ins,
                "struct ins_s *p = make(k); if (!p) return; p->owner = ins;",
                "touch(p);",
            ),
            (
                "unk_star_store_links",
                ins,
                "struct ins_s *p = make(k); if (!p) return; struct ins_s *q = p; q->owner = ins;",
                "touch(p);",
            ),
            (
                "unk_uncontracted_call_links",
                ins,
                "struct ins_s *p = make(k); mystery(p, ins);",
                "touch(p);",
            ),
            (
                "unk_stored_argument_links",
                ins,
                "struct ins_s *p = make(k); put(p, ins);",
                "touch(p);",
            ),
            (
                "unk_constructor_keeps_argument",
                ins,
                "struct ins_s *p = wrap(ins);",
                "touch(p);",
            ),
            (
                "unk_counted_reference",
                ins,
                "struct ins_s *p = look_up(k);",
                "touch(p);",
            ),
            (
                "unk_own_definition",
                ins,
                "struct ins_s *p = own_make(k);",
                "touch(p);",
            ),
            // A guard kept through a loop.
            (
                "ok_loop_counts",
                ins,
                "",
                "for (int i = 0; i < k; i++) { touch(0); }",
            ),
            (
                "ok_loop_assigns_local",
                ins,
                "int n = 0;",
                "for (int j = 0; j < 9; j++) { n = k; n += 2; touch(0); }",
            ),
            (
                "ok_loop_assigns_reached_local",
                ins,
                "int n = 0; int *q = &n;",
                "for (int i = 0; i < 3; i++) { n = i; }",
            ),
            (
                "ok_loop_fresh",
                ins,
                "struct ins_s *p = make(k);",
                "for (int i = 0; i < k; i++) { touch(p); }",
            ),
            (
                "ok_loop_do",
                ins,
                "int i = 0;",
                "do { i++; } while (i < 9);",
            ),
            (
                "unk_loop_struct_reached_by_local",
                ins,
                "struct ins_s s = {0}; struct ins_s t = {0}; struct ins_s *q = &s; ins = q; t.flags = 1;",
                "for (int i = 0; i < 2; i++) { s = t; }",
            ),
            (
                "unk_loop_member_store",
                ins,
                "",
                "for (int i = 0; i < 2; i++) { ins->flags = i; }",
            ),
            (
                "unk_loop_other_member_store",
                "struct ins_s *ins, struct ins_s *o",
                "",
                "for (int j = 0; j < 9; j++) { o->flags = 1; }",
            ),
            (
                "unk_loop_member_increment",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { ins->flags++; }",
            ),
            (
                "unk_loop_member_compound",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { ins->flags |= 1; }",
            ),
            (
                "unk_loop_step_store",
                ins,
                "",
                "for (int i = 0; i < 2; ins->flags = ++i) { }",
            ),
            ("unk_loop_condition_call", ins, "", "while (touch(ins)) { }"),
            (
                "unk_loop_step_call",
                ins,
                "",
                "for (int i = 0; i < 2; i += touch(ins)) { }",
            ),
            (
                "unk_loop_do_condition_call",
                ins,
                "",
                "do { } while (touch(ins));",
            ),
            (
                "unk_loop_uncontracted_call",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { mystery(0, 0); }",
            ),
            (
                "unk_loop_nested_store",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { for (int i = 0; i < 2; i++) { ins->flags = i; } }",
            ),
            (
                "unk_loop_nested_call",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { do { touch(ins); } while (0); }",
            ),
            (
                "unk_loop_base",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { ins = ins->owner; }",
            ),
            (
                "unk_loop_asm",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { __asm__ volatile(\"\" ::: \"memory\"); }",
            ),
            (
                "unk_loop_atomic",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { __atomic_store_n(&ins->flags, 1, 0); }",
            ),
            (
                "unk_loop_label",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { l: touch(0); if (j == 3) goto l; }",
            ),
            (
                "unk_loop_fresh_reassigned",
                ins,
                "struct ins_s *p = make(k);",
                "for (int i = 0; i < k; i++) { touch(p); p = ins; }",
            ),
            (
                "unk_loop_fresh_reassigned_outer",
                ins,
                "struct ins_s *p = make(k);",
                "for (int j = 0; j < 9; j++) { for (int i = 0; i < 2; i++) { touch(p); } p = ins; }",
            ),
            (
                "unk_loop_global_store",
                ins,
                "",
                "for (int j = 0; j < 9; j++) { shared = 0; }",
            ),
            // The same, read again on the next pass.
            (
                "ok_next_pass_local",
                ins,
                "int n = 0;",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } n = i; }",
            ),
            (
                "ok_next_pass_fresh",
                ins,
                "struct ins_s *p = make(k);",
                "for (int i = 0; i < 9; i++) { touch(p); if (ins->flags) { use_int(v); }  }",
            ),
            (
                "unk_next_pass_member_store",
                ins,
                "",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } ins->flags = i; }",
            ),
            (
                "unk_next_pass_call",
                ins,
                "",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } touch(ins); }",
            ),
            (
                "unk_next_pass_uncontracted_call",
                ins,
                "",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } mystery(0, 0); }",
            ),
            (
                "unk_next_pass_asm",
                ins,
                "",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } __asm__ volatile(\"\" ::: \"memory\"); }",
            ),
            (
                "unk_next_pass_atomic",
                ins,
                "",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } __atomic_store_n(&ins->flags, 1, 0); }",
            ),
            (
                "unk_next_pass_second_return",
                ins,
                "int env[8];",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } if (setjmp(env)) { return; } }",
            ),
            (
                "unk_next_pass_format",
                ins,
                "char b[32];",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } snprintf(b, sizeof b, \"%n\", &ins->flags); }",
            ),
            (
                "unk_next_pass_nested",
                ins,
                "",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } do { ins->flags = i; } while (0); }",
            ),
            (
                "unk_next_pass_fresh_reassigned",
                ins,
                "struct ins_s *p = make(k);",
                "for (int i = 0; i < 9; i++) { touch(p); if (ins->flags) { use_int(v); } p = ins; }",
            ),
            (
                "unk_next_pass_fresh_linked",
                ins,
                "struct ins_s *p = make(k); if (!p) return;",
                "for (int i = 0; i < 9; i++) { touch(p); if (ins->flags) { use_int(v); } p->owner = ins; }",
            ),
            (
                "unk_next_pass_formal_was_fresh",
                ins,
                "struct ins_s *p = make(k); if (!p) return; ins = p;",
                "for (int i = 0; i < 9; i++) {  if (ins->flags) { use_int(v); } touch(p); }",
            ),
            // A helper of the unit.
            (
                "ok_helper_fills_a_local",
                ins,
                "char b[8];",
                "h_fill(b, 0, 8);",
            ),
            (
                "ok_helper_steps_its_parameter",
                ins,
                "char b[8];",
                "h_step(b, 0, 8);",
            ),
            (
                "ok_helper_walks_another_type",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_walk(o);",
            ),
            (
                "ok_helper_walks_its_parameter",
                "struct ins_s *ins, struct other_s *o",
                "int n = 0;",
                "h_walk_param(o, &n);",
            ),
            (
                "ok_helper_own_objects",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_own_objects(o);",
            ),
            (
                "ok_helper_fresh",
                ins,
                "struct ins_s *p = make(k); if (!p) return;",
                "h_reset(p);",
            ),
            (
                "ok_fresh_counted_by_a_helper",
                ins,
                "struct ins_s *p = make(k); if (!p) return;",
                "h_count_ins(p); touch(p);",
            ),
            (
                "unk_helper_links",
                ins,
                "struct ins_s *p = make(k); if (!p) return; h_link(p, ins);",
                "touch(p);",
            ),
            (
                "ok_loop_helper",
                ins,
                "char b[8];",
                "for (int i = 0; i < 9; i++) { h_step(b, 0, 8); }",
            ),
            ("unk_helper_given_the_object", ins, "", "h_reset(ins);"),
            (
                "unk_helper_given_the_member",
                ins,
                "",
                "h_reset_int(&ins->flags);",
            ),
            (
                "unk_helper_given_the_member_by_index",
                ins,
                "",
                "h_reset_index(&ins->flags);",
            ),
            (
                "unk_helper_given_an_alias",
                ins,
                "struct ins_s *q = ins;",
                "h_reset(q);",
            ),
            (
                "unk_helper_given_a_reassigned_formal",
                ins,
                "struct ins_s *p = make(k); if (!p) return; ins = p;",
                "h_reset(p);",
            ),
            (
                "unk_helper_in_loop",
                ins,
                "",
                "for (int i = 0; i < 9; i++) { h_reset(ins); }",
            ),
            (
                "unk_helper_moved_param",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_moved_param(o, 0);",
            ),
            (
                "unk_helper_moved_in_loop",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_moved_in_loop(o, 0);",
            ),
            (
                "unk_helper_local_index",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_local_index(o);",
            ),
            (
                "unk_helper_local_array_of_pointers",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_local_array_of_pointers(o);",
            ),
            (
                "unk_helper_cast",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_cast(o);",
            ),
            (
                "unk_helper_call_reached",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_call_reached(o);",
            ),
            (
                "unk_helper_call_member",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_call_member(o);",
            ),
            (
                "unk_helper_call_moved",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_call_moved(o, 0);",
            ),
            (
                "unk_helper_call_exposed",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_call_exposed(o, 0);",
            ),
            (
                "unk_helper_call_unknown",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_call_unknown(o);",
            ),
            (
                "unk_helper_static_local",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_static_local(o);",
            ),
            (
                "unk_helper_box_walk",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_box_walk(o, 0);",
            ),
            (
                "unk_helper_asm",
                "struct ins_s *ins, struct other_s *o",
                "",
                "h_asm(o);",
            ),
            ("unk_helper_global", ins, "int n;", "h_global(&n);"),
            (
                "unk_helper_box",
                "struct ins_s *ins, struct box_s *x",
                "",
                "h_box(x);",
            ),
            (
                "unk_formal_read_back_from_a_slot",
                "struct ins_s *ins, struct ins_s **slot",
                "struct ins_s *p = make(k); *slot = p; if (!p) return; ins = *slot;",
                "touch(p);",
            ),
            (
                "unk_formal_read_back_from_a_global",
                ins,
                "struct ins_s *p = make(k); shared = p; if (!p) return; ins = shared;",
                "touch(p);",
            ),
            (
                "unk_formal_assigned_in_an_earlier_loop",
                ins,
                "struct ins_s *p = make(k); if (!p) return; for (int i = 0; i < k; i++) { ins = p; }",
                "touch(p);",
            ),
            (
                "unk_next_pass_formal_becomes_fresh",
                ins,
                "struct ins_s *p = make(k); if (!p) return;",
                "for (int i = 0; i < 9; i++) { touch(p); if (ins->flags) { use_int(v); } ins = p; }",
            ),
            // Arguments behind the declared ones.
            (
                "ok_tail_values",
                ins,
                "int n = 0;",
                "log_line(1, k, n, \"a\");",
            ),
            (
                "ok_tail_fresh",
                ins,
                "struct ins_s *p = make(k);",
                "log_line(1, p);",
            ),
            ("unk_tail_object", ins, "", "log_line(1, ins);"),
            ("unk_tail_member", ins, "", "log_line(1, &ins->flags);"),
            (
                "unk_tail_alias",
                ins,
                "struct ins_s *q = ins;",
                "log_line(1, 2, q);",
            ),
            (
                "unk_tail_formal_becomes_fresh",
                ins,
                "struct ins_s *p = make(k); if (!p) return; ins = p;",
                "log_line(1, p);",
            ),
            // A format that only reads its arguments.
            (
                "ok_format",
                ins,
                "char b[32];",
                "snprintf(b, sizeof b, \"%5.2d%% %p\", k, (void *)ins);",
            ),
            (
                "ok_loop_format",
                ins,
                "char b[32];",
                "for (int j = 0; j < 9; j++) { snprintf(b, sizeof b, \"%p\", (void *)ins); }",
            ),
            (
                "unk_format_writes",
                ins,
                "char b[32];",
                "snprintf(b, sizeof b, \"%d%n\", k, &ins->flags);",
            ),
            (
                "unk_format_writes_short",
                ins,
                "char b[32];",
                "snprintf(b, sizeof b, \"%d%hhn\", k, (signed char *)&ins->flags);",
            ),
            (
                "unk_format_writes_split",
                ins,
                "char b[32];",
                "snprintf(b, sizeof b, \"%\" \"n\", &ins->flags);",
            ),
            (
                "unk_format_writes_escaped",
                ins,
                "char b[32];",
                "snprintf(b, sizeof b, \"\\x25n\", &ins->flags);",
            ),
            (
                "unk_format_writes_after_backslash",
                ins,
                "char b[32];",
                "snprintf(b, sizeof b, \"\\\\%n\", &ins->flags);",
            ),
            (
                "unk_format_variable",
                "struct ins_s *ins, const char *f",
                "char b[32];",
                "snprintf(b, sizeof b, f, &ins->flags);",
            ),
            (
                "unk_format_destination",
                ins,
                "",
                "snprintf((char *)ins, 4, \"%d\", k);",
            ),
            (
                "unk_format_argument_stores",
                ins,
                "char b[32];",
                "snprintf(b, sizeof b, \"%d\", ins->flags = k);",
            ),
            (
                "unk_format_loop_writes",
                ins,
                "char b[32];",
                "for (int j = 0; j < 9; j++) { snprintf(b, sizeof b, \"%n\", &ins->flags); }",
            ),
        ];
        let mut source = prelude.to_owned();
        for (name, params, before, between) in cases {
            source += &format!(
                "void {name}({params}, int k) {{ int v; int w; {before} \
                 if (ins->flags) {{ v = 1; }} {between} \
                 if (ins->flags) {{ use_int(v); }} }}\n"
            );
        }
        source += r#"
void unk_link_later_in_loop(struct ins_s *ins, int k) {
    struct ins_s *p = make(k);
    if (!p) return;
    for (int j = 0; j < 9; j++) {
        int v;
        if (ins->flags) { v = 1; }
        touch(p);
        if (ins->flags) { use_int(v); }
        p->owner = ins;
    }
}
void unk_alias_links_later_in_loop(struct ins_s *ins, int k) {
    struct ins_s *p = make(k);
    struct ins_s *q = p;
    if (!p) return;
    for (int j = 0; j < 9; j++) {
        int v;
        if (ins->flags) { v = 1; }
        touch(p);
        if (ins->flags) { use_int(v); }
        q->owner = ins;
    }
}
void unk_call_links_later_in_loop(struct ins_s *ins, int k) {
    struct ins_s *p = make(k);
    for (int j = 0; j < 9; j++) {
        int v;
        if (ins->flags) { v = 1; }
        touch(p);
        if (ins->flags) { use_int(v); }
        mystery(p, ins);
    }
}
void unk_reassigned_later_in_loop(struct ins_s *ins, int k) {
    struct ins_s *p = make(k);
    for (int j = 0; j < 9; j++) {
        int v;
        if (ins->flags) { v = 1; }
        touch(p);
        if (ins->flags) { use_int(v); }
        p = ins;
    }
}
void unk_base_is_a_local(int k) {
    struct ins_s *p = make(k);
    struct ins_s *q = p;
    int v;
    if (!q) return;
    if (q->flags) { v = 1; }
    touch(p);
    if (q->flags) { use_int(v); }
}
void unk_next_pass_stores_struct_a_local_reaches(int k) {
    struct ins_s s = {0};
    struct ins_s t = {1};
    struct ins_s *q = &s;
    int v;
    if (q->flags) { v = 1; }
    for (int i = 0; i < 2; i++) {
        if (q->flags) { use_int(v); }
        s = t;
    }
}
void unk_loop_stores_struct_a_local_reaches(int k) {
    struct ins_s s = {0};
    struct ins_s t = {1};
    struct ins_s *q = &s;
    int v;
    if (q->flags) { v = 1; }
    for (int i = 0; i < 2; i++) { s = t; }
    if (q->flags) { use_int(v); }
}
"#;
        let obs = observe(&source, &contracts);
        let kept = |name: &str| {
            !obs.get(name).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::UninitializedCallArgument)
            })
        };
        let wrong: Vec<&str> = cases
            .iter()
            .map(|(name, ..)| *name)
            .chain([
                "unk_next_pass_stores_struct_a_local_reaches",
                "unk_link_later_in_loop",
                "unk_alias_links_later_in_loop",
                "unk_call_links_later_in_loop",
                "unk_reassigned_later_in_loop",
                "unk_base_is_a_local",
                "unk_loop_stores_struct_a_local_reaches",
            ])
            .filter(|name| kept(name) != name.starts_with("ok_"))
            .collect();
        assert!(wrong.is_empty(), "{wrong:?}");

        // What ISO C says of `snprintf` says nothing of the unit's own body.
        let own = observe(
            &format!(
                "{prelude}
int snprintf(char *dst, __SIZE_TYPE__ n, const char *fmt, ...) {{ return 0; }}
void unk_own_snprintf(struct ins_s *ins) {{
    char b[8];
    int v;
    if (ins->flags) {{ v = 1; }}
    snprintf(b, sizeof b, \"%p\", (void *)ins);
    if (ins->flags) {{ use_int(v); }}
}}
"
            ),
            &contracts,
        );
        assert!(
            own.get("unk_own_snprintf").is_some_and(|rows| rows
                .iter()
                .any(|r| r.kind == ObservationKind::UninitializedCallArgument)),
            "{own:?}"
        );
    }

    /// Card ARRAY-BOUNDS-INDEX-INVALIDATION: a local whose address a loop hands
    /// out stays apart from the guarded object only where its type cannot hold
    /// one. A typedef of an unnamed structure or union prints as its own name.
    #[test]
    fn a_local_that_may_hold_the_guarded_struct_ends_the_guard_in_a_loop() {
        let contracts =
            qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
                "local_holds.qv".to_owned(),
                r#"
module contract;
extern fn wipe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
extern fn use_int(v: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};
"#
                .to_owned(),
            )]))
            .expect("parse contracts");
        // name, the local, what `b` points to, what the call is given.
        let cases = [
            ("ok_number", "int z;", "ins", "&z"),
            ("ok_size", "__SIZE_TYPE__ z;", "ins", "&z"),
            ("ok_pointer", "char *z;", "ins", "&z"),
            ("ok_enum", "enum e_s z;", "ins", "&z"),
            ("ok_other_struct", "struct other_s z;", "ins", "&z"),
            ("unk_same_struct", "struct ins_s z;", "&z", "&z"),
            ("unk_box", "struct box_s z;", "&z.in", "&z"),
            ("unk_named_typedef", "nbox z;", "&z.in", "&z"),
            (
                "unk_unnamed_struct",
                "struct { int n; struct ins_s in; } z;",
                "&z.in",
                "&z",
            ),
            ("unk_unnamed_struct_typedef", "ubox z;", "&z.in", "&z"),
            ("unk_unnamed_union_typedef", "uuni z;", "&z.in", "&z"),
            ("unk_unnamed_typedef_twice", "ubox2 z;", "&z.in", "&z"),
            ("unk_union", "union u_s z;", "&z.in", "&z"),
            ("unk_array", "struct ins_s z[2];", "&z[1]", "z"),
            ("unk_array_typedef", "arr z;", "&z[1]", "&z"),
            ("unk_unnamed_typedef_array", "ubox z[2];", "&z[1].in", "z"),
        ];
        let mut source = r#"
struct ins_s { int flags; int n; };
struct other_s { int n; };
struct box_s { int n; struct ins_s in; };
enum e_s { E_A, E_B };
union u_s { struct ins_s in; int n; };
typedef struct box_s nbox;
typedef struct { int n; struct ins_s in; } ubox;
typedef ubox ubox2;
typedef union { struct ins_s in; int n; } uuni;
typedef struct ins_s arr[2];
void wipe(void *p);
void use_int(int v);
"#
        .to_owned();
        for (name, local, pointee, handed) in cases {
            source.push_str(&format!(
                "void {name}(struct ins_s *ins, int k) {{ {local} int v; int i;
                 struct ins_s *b = {pointee};
                 for (i = 0; i < 2; i++) {{ if (b->flags & 2) {{ v = k; }} wipe({handed});
                 if (b->flags & 2) {{ use_int(v); }} }} }}\n"
            ));
        }
        let obs = observe(&source, &contracts);
        for (name, ..) in cases {
            let refused = obs.get(name).is_some_and(|rows| {
                rows.iter()
                    .any(|row| row.kind == ObservationKind::UninitializedCallArgument)
            });
            assert_eq!(
                refused,
                name.starts_with("unk_"),
                "{name}: {:?}",
                obs.get(name)
            );
        }
    }

    #[test]
    fn release_after_escape_flags_unguarded_padding_loop_and_clears_when_guarded() {
        let mut contracts = ResourceContracts::default();
        contracts.insert_contract(
            "alloc_buf",
            ResourceFunctionContract {
                parameters: vec![ResourceParameterMode::Borrowed],
                result: ResourceReturnMode::Owned { nullable: true },
                result_kind: qcore_schemas::contract::ResourceKind::Heap,
                ..Default::default()
            },
        );
        contracts.insert_contract(
            "free_buf",
            ResourceFunctionContract {
                parameters: vec![ResourceParameterMode::Released { nullable: true }],
                result: ResourceReturnMode::None,
                ..Default::default()
            },
        );
        let source = r#"
struct node { char *name; };
char *alloc_buf(int n);
void free_buf(char *p);
struct node *get_last(void *list);
void push_dummy(void *list);
void pop_last(void *list);

int unpatched(void *list, __SIZE_TYPE__ key_count, __SIZE_TYPE__ orig_count) {
    char *cap = alloc_buf(128);
    if (cap == (void *)0) return -1;
    int result = 0;
    __SIZE_TYPE__ cnt = 0;
    for (cnt = orig_count; result == 0 && cnt < key_count; cnt++) {
        push_dummy(list);
    }
    if (result == 0) {
        struct node *last = get_last(list);
        last->name = cap;
    }
    for (; cnt > orig_count; cnt--) {
        struct node *last = get_last(list);
        if (last != (void *)0) {
            pop_last(list);
            if (last->name == cap) {
                cap = (void *)0;
            }
        }
    }
    if (cap != (void *)0) {
        free_buf(cap);
    }
    return result;
}

int patched(void *list, __SIZE_TYPE__ key_count, __SIZE_TYPE__ orig_count) {
    char *cap = alloc_buf(128);
    if (cap == (void *)0) return -1;
    int result = 0;
    __SIZE_TYPE__ cnt = 0;
    if (orig_count >= key_count) {
        result = 2;
    }
    for (cnt = orig_count; result == 0 && cnt < key_count; cnt++) {
        push_dummy(list);
    }
    if (result == 0) {
        struct node *last = get_last(list);
        last->name = cap;
    }
    for (; cnt > orig_count; cnt--) {
        struct node *last = get_last(list);
        if (last != (void *)0) {
            pop_last(list);
            if (last->name == cap) {
                cap = (void *)0;
            }
        }
    }
    if (cap != (void *)0) {
        free_buf(cap);
    }
    return result;
}
"#;
        let obs = observe(source, &contracts);
        let unpatched_rows = obs.get("unpatched").expect("unpatched must report Unsafe");
        assert!(
            unpatched_rows.iter().any(|row| {
                row.status == qcore_schemas::verdict::Verdict::Unsafe
                    && row.kind == ObservationKind::ReleaseAfterEscape
            }),
            "expected Unsafe ReleaseAfterEscape on unpatched, got {unpatched_rows:?}"
        );
        let patched_has_rae = obs.get("patched").is_some_and(|rows| {
            rows.iter()
                .any(|row| row.kind == ObservationKind::ReleaseAfterEscape)
        });
        assert!(
            !patched_has_rae,
            "patched must discharge ReleaseAfterEscape, got {:?}",
            obs.get("patched")
        );
    }

    #[test]
    fn empty_map_zero_index_and_loop_carried_dangling_ptr_detected_and_cleared_when_patched() {
        let source = r#"
struct obj { int type; union { struct { unsigned int size; struct kv *ptr; } map; } via; };
struct kv { struct obj key; struct obj val; };
struct ev { struct obj *body; };
struct dec { int dummy; };
int dec_next(struct dec *d, struct ev *e);
void sink(int x);

void unpatched_zero_index(struct dec *d) {
    struct ev ev;
    struct obj *map;
    struct obj *val = (void *)0;
    while (dec_next(d, &ev) == 0) {
        map = ev.body;
        val = &(map->via.map.ptr[0].val);
        if (!val) {
            return;
        }
        sink(val->type);
    }
}

void unpatched_loop_uaf(struct dec *d, int use_key) {
    struct ev ev;
    struct obj *map;
    struct obj *val = (void *)0;
    unsigned int i;
    while (dec_next(d, &ev) == 0) {
        map = ev.body;
        if (use_key) {
            for (i = 0; i < map->via.map.size; i++) {
                val = &(map->via.map.ptr[i].val);
                break;
            }
        }
        if (!val) {
            return;
        }
        sink(val->type);
    }
}

void patched_both(struct dec *d, int use_key) {
    struct ev ev;
    struct obj *map;
    struct obj *val = (void *)0;
    unsigned int i;
    while (dec_next(d, &ev) == 0) {
        val = (void *)0;
        map = ev.body;
        if (map == (void *)0 || map->via.map.size == 0) {
            continue;
        }
        if (use_key) {
            for (i = 0; i < map->via.map.size; i++) {
                val = &(map->via.map.ptr[i].val);
                break;
            }
        } else {
            val = &(map->via.map.ptr[0].val);
        }
        if (!val) {
            return;
        }
        sink(val->type);
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        let z_rows = obs
            .get("unpatched_zero_index")
            .expect("unpatched_zero_index must report Unsafe");
        assert!(
            z_rows.iter().any(|r| {
                r.status == qcore_schemas::verdict::Verdict::Unsafe
                    && r.kind == ObservationKind::UncheckedZeroIndexDeref
            }),
            "expected UncheckedZeroIndexDeref, got {z_rows:?}"
        );
        let uaf_rows = obs
            .get("unpatched_loop_uaf")
            .expect("unpatched_loop_uaf must report Unsafe");
        assert!(
            uaf_rows.iter().any(|r| {
                r.status == qcore_schemas::verdict::Verdict::Unsafe
                    && r.kind == ObservationKind::LoopCarriedDanglingPointer
            }),
            "expected LoopCarriedDanglingPointer, got {uaf_rows:?}"
        );
        let patched_bad = obs.get("patched_both").is_some_and(|rows| {
            rows.iter().any(|r| {
                matches!(
                    r.kind,
                    ObservationKind::UncheckedZeroIndexDeref
                        | ObservationKind::LoopCarriedDanglingPointer
                )
            })
        });
        assert!(
            !patched_bad,
            "patched_both must clear both defects, got {:?}",
            obs.get("patched_both")
        );
    }

    #[test]
    fn unchecked_snprintf_truncation_flags_only_missing_capacity_guard() {
        let source = r#"
struct client { char *buf; __SIZE_TYPE__ size; __SIZE_TYPE__ header_len; };
int snprintf(char *s, __SIZE_TYPE__ n, const char *fmt, ...);

int unpatched(struct client *c, const char *uri, int mode) {
    int ret;
    if (mode) {
        ret = snprintf(c->buf, 2048, "GET %s HTTP/1.1\r\n", uri);
    } else {
        ret = snprintf(c->buf, 2048, "POST %s HTTP/1.1\r\n", uri);
    }
    if (ret == -1) {
        return -1;
    }
    c->header_len = ret;
    return 0;
}

int patched_reject(struct client *c, const char *uri) {
    int ret = snprintf(c->buf, 2048, "GET %s HTTP/1.1\r\n", uri);
    if (ret < 0 || ret >= 2048) {
        return -1;
    }
    c->header_len = ret;
    return 0;
}

int patched_clamp(struct client *c, const char *uri) {
    int ret = snprintf(c->buf, 2048, "GET %s HTTP/1.1\r\n", uri);
    if (ret < 0) {
        return -1;
    }
    if (ret >= 2048) {
        ret = 2047;
    }
    c->header_len = ret;
    return 0;
}

void unpatched_array_write(const char *s) {
    char buf[256];
    int ret = snprintf(buf, 255, "%s", s);
    if (ret >= 0) {
        buf[ret] = '\0';
    }
}

void patched_array_write(const char *s) {
    char buf[256];
    int ret = snprintf(buf, 255, "%s", s);
    if (ret >= 0 && ret < 256) {
        buf[ret] = '\0';
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        for bad_fn in ["unpatched", "unpatched_array_write"] {
            let rows = obs.get(bad_fn).expect("unpatched must report Unsafe");
            assert!(
                rows.iter().any(|r| {
                    r.status == qcore_schemas::verdict::Verdict::Unsafe
                        && r.kind == ObservationKind::UncheckedSnprintfTruncation
                }),
                "expected Unsafe UncheckedSnprintfTruncation on {bad_fn}, got {rows:?}"
            );
        }
        for ok_fn in ["patched_reject", "patched_clamp", "patched_array_write"] {
            let has_trunc = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::UncheckedSnprintfTruncation)
            });
            assert!(
                !has_trunc,
                "{ok_fn} must clear UncheckedSnprintfTruncation, got {:?}",
                obs.get(ok_fn)
            );
        }
    }

    #[test]
    fn unchecked_nullable_return_flags_missing_null_check_and_clears_when_guarded() {
        let mut contracts = ResourceContracts::default();
        contracts.insert_contract(
            "make_client",
            ResourceFunctionContract {
                parameters: vec![],
                result: ResourceReturnMode::Owned { nullable: true },
                result_kind: qcore_schemas::contract::ResourceKind::Heap,
                ..Default::default()
            },
        );
        contracts.insert_contract(
            "set_client_buf",
            ResourceFunctionContract {
                parameters: vec![
                    ResourceParameterMode::Borrowed,
                    ResourceParameterMode::Borrowed,
                ],
                result: ResourceReturnMode::None,
                ..Default::default()
            },
        );
        let source = r#"
struct cli { int size; };
struct cli *make_client(void);
int set_client_buf(struct cli *c, int sz);

int unpatched_call(void) {
    struct cli *c = make_client();
    set_client_buf(c, 0);
    return 0;
}

int unpatched_deref(void) {
    struct cli *c = make_client();
    return c->size;
}

int patched_guard(void) {
    struct cli *c = make_client();
    if (!c) {
        return -1;
    }
    set_client_buf(c, 0);
    return c->size;
}
"#;
        let obs = observe(source, &contracts);
        for bad_fn in ["unpatched_call", "unpatched_deref"] {
            let rows = obs.get(bad_fn).expect("unpatched must report Unsafe");
            assert!(
                rows.iter().any(|r| {
                    r.status == qcore_schemas::verdict::Verdict::Unsafe
                        && r.kind == ObservationKind::UncheckedNullableReturn
                }),
                "expected Unsafe UncheckedNullableReturn on {bad_fn}, got {rows:?}"
            );
        }
        let patched_has_null = obs.get("patched_guard").is_some_and(|rows| {
            rows.iter()
                .any(|r| r.kind == ObservationKind::UncheckedNullableReturn)
        });
        assert!(
            !patched_has_null,
            "patched_guard must clear UncheckedNullableReturn, got {:?}",
            obs.get("patched_guard")
        );
    }

    #[test]
    fn array_access_shapes_inventoried_in_fixed_array_write() {
        let source = r#"
void bad_ptr_arith_deref_unbounded(int i) {
    int a[4];
    *(a + i) = 1;
}

void bad_ptr_arith_deref_oob(void) {
    int a[4];
    *(a + 8) = 1;
}

void bad_ptr_arith_deref_commuted_unbounded(int i) {
    int a[4];
    *(i + a) = 1;
}

void ok_ptr_arith_deref_bounded(int i) {
    int a[4];
    if (i >= 0 && i < 4) {
        *(a + i) = 1;
    }
}

void bad_ptr_alias_subscript_unbounded(int i) {
    int a[4];
    int *p = a;
    p[i] = 1;
}

void bad_ptr_alias_subscript_oob(void) {
    int a[4];
    int *p = a;
    p[4] = 1;
}

void bad_ptr_alias_reassigned_unbounded(int i) {
    int a[4];
    int *p = a;
    p++;
    if (i >= 0 && i < 4) {
        p[i] = 1;
    }
}

void ok_ptr_alias_subscript_bounded(int i) {
    int a[4];
    int *p = a;
    if (i >= 0 && i < 4) {
        p[i] = 1;
    }
}

void bad_2d_inner_unbounded(int i) {
    int a[4][8];
    a[0][i] = 1;
}

void bad_2d_inner_oob(void) {
    int a[4][8];
    a[0][8] = 1;
}

void ok_2d_inner_bounded(int i) {
    int a[4][8];
    if (i >= 0 && i < 8) {
        a[0][i] = 1;
    }
}

void bad_2d_outer_unbounded(int i) {
    int a[4][8];
    a[i][0] = 1;
}

void bad_2d_outer_oob(void) {
    int a[4][8];
    a[4][0] = 1;
}

void ok_2d_outer_bounded(int i) {
    int a[4][8];
    if (i >= 0 && i < 4) {
        a[i][0] = 1;
    }
}

void bad_compound_assign_unbounded(int i) {
    int a[4] = {0};
    a[i] += 1;
}

void bad_compound_assign_oob(void) {
    int a[4] = {0};
    a[4] += 1;
}

void ok_compound_assign_bounded(int i) {
    int a[4] = {0};
    if (i >= 0 && i < 4) {
        a[i] += 1;
    }
}

void bad_post_inc_unbounded(int i) {
    int a[4] = {0};
    a[i]++;
}

void bad_post_inc_oob(void) {
    int a[4] = {0};
    a[4]++;
}

void ok_post_inc_bounded(int i) {
    int a[4] = {0};
    if (i >= 0 && i < 4) {
        a[i]++;
    }
}
"#;
        let obs = observe(source, &ResourceContracts::default());
        for bad_fn in [
            "bad_ptr_arith_deref_unbounded",
            "bad_ptr_arith_deref_commuted_unbounded",
            "bad_ptr_alias_subscript_unbounded",
            "bad_ptr_alias_reassigned_unbounded",
            "bad_2d_inner_unbounded",
            "bad_2d_outer_unbounded",
            "bad_compound_assign_unbounded",
            "bad_post_inc_unbounded",
        ] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report FixedArrayWrite"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::FixedArrayWrite
                        && r.status != qcore_schemas::verdict::Verdict::Safe
                }),
                "{bad_fn} must report non-Safe FixedArrayWrite, got {rows:?}"
            );
        }
        for oob_fn in [
            "bad_ptr_arith_deref_oob",
            "bad_ptr_alias_subscript_oob",
            "bad_2d_inner_oob",
            "bad_2d_outer_oob",
            "bad_compound_assign_oob",
            "bad_post_inc_oob",
        ] {
            let rows = obs
                .get(oob_fn)
                .unwrap_or_else(|| panic!("{oob_fn} must report Unsafe FixedArrayWrite"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::FixedArrayWrite
                        && r.status == qcore_schemas::verdict::Verdict::Unsafe
                }),
                "{oob_fn} must report Unsafe FixedArrayWrite, got {rows:?}"
            );
        }
        for ok_fn in [
            "ok_ptr_arith_deref_bounded",
            "ok_ptr_alias_subscript_bounded",
            "ok_2d_inner_bounded",
            "ok_2d_outer_bounded",
            "ok_compound_assign_bounded",
            "ok_post_inc_bounded",
        ] {
            let has_write = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::FixedArrayWrite)
            });
            assert!(
                !has_write,
                "{ok_fn} must clear FixedArrayWrite when provably in-bounds, got {:?}",
                obs.get(ok_fn)
            );
        }
    }

    #[test]
    fn array_index_callee_write_set_source_review_positive_and_fail_closed_controls() {
        // Windows LLP64-safe fixture (__SIZE_TYPE__ for size_t).
        let src = r#"
void lookup_len(int *out);
void unknown_callee(void *dst, const void *src, __SIZE_TYPE__ n);
void *memcpy(void *dst, const void *src, __SIZE_TYPE__ n);
void *memmove(void *dst, const void *src, __SIZE_TYPE__ n);
void *memset(void *dst, int c, __SIZE_TYPE__ n);
char *strncpy(char *dst, const char *src, __SIZE_TYPE__ n);

struct Holder { int len; };
int g_len;

void ok_memcpy_disjoint_local_array(const char *src) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    memcpy(buf, src, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}

void ok_memmove_disjoint_local_array(const char *src) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    memmove(buf, src, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}

void ok_memset_disjoint_local_array(void) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    memset(buf, 0, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}

void ok_strncpy_disjoint_local_array(const char *src) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    strncpy(buf, src, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}

void bad_memcpy_overlap_addr_of_index(const char *src) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    memcpy(&i, src, sizeof(i));
    buf[i] = '\0';
}

void bad_memcpy_param_char_ptr(char *dst, const char *src) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    memcpy(dst, src, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}

void bad_memcpy_param_void_ptr(void *dst, const char *src) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    memcpy(dst, src, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}

void bad_memcpy_static_array_dst(const char *src) {
    int i = 0;
    static char sbuf[64];
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    memcpy(sbuf, src, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}

void bad_memcpy_global_index(const char *src) {
    char buf[64];
    if (g_len < 0 || g_len > 63) { return; }
    memcpy(buf, src, (__SIZE_TYPE__)g_len);
    buf[g_len] = '\0';
}

void bad_memcpy_static_index(const char *src) {
    static int s_len;
    char buf[64];
    lookup_len(&s_len);
    if (s_len < 0 || s_len > 63) { return; }
    memcpy(buf, src, (__SIZE_TYPE__)s_len);
    buf[s_len] = '\0';
}

void bad_memcpy_pointer_reached_index(struct Holder *h, const char *src) {
    char buf[64];
    if (h->len < 0 || h->len > 63) { return; }
    memcpy(buf, src, (__SIZE_TYPE__)h->len);
    buf[h->len] = '\0';
}

void bad_unknown_callee(const char *src) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    unknown_callee(buf, src, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}
"#;
        let obs = observe(src, &ResourceContracts::default());
        for ok_fn in [
            "ok_memcpy_disjoint_local_array",
            "ok_memmove_disjoint_local_array",
            "ok_memset_disjoint_local_array",
            "ok_strncpy_disjoint_local_array",
        ] {
            let has_write = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::FixedArrayWrite)
            });
            assert!(
                !has_write,
                "{ok_fn} must clear FixedArrayWrite when dst is a disjoint local array, got {:?}",
                obs.get(ok_fn)
            );
        }
        for bad_fn in [
            "bad_memcpy_overlap_addr_of_index",
            "bad_memcpy_param_char_ptr",
            "bad_memcpy_param_void_ptr",
            "bad_memcpy_static_array_dst",
            "bad_memcpy_global_index",
            "bad_memcpy_static_index",
            "bad_memcpy_pointer_reached_index",
            "bad_unknown_callee",
        ] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report FixedArrayWrite"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::FixedArrayWrite
                        && r.status != qcore_schemas::verdict::Verdict::Safe
                }),
                "{bad_fn} must stay non-Safe FixedArrayWrite (fail-closed), got {rows:?}"
            );
        }

        // Redefined `memcpy` in the same translation unit must stay fail-closed.
        let redefined_src = r#"
void lookup_len(int *out);
void *memcpy(void *dst, const void *src, __SIZE_TYPE__ n) { (void)src; (void)n; return dst; }
void bad_redefined_memcpy(const char *src) {
    int i = 0;
    char buf[64];
    lookup_len(&i);
    if (i < 0 || i > 63) { return; }
    memcpy(buf, src, (__SIZE_TYPE__)i);
    buf[i] = '\0';
}
"#;
        let redefined_obs = observe(redefined_src, &ResourceContracts::default());
        let rows = redefined_obs
            .get("bad_redefined_memcpy")
            .expect("unit-defined memcpy must report FixedArrayWrite");
        assert!(
            rows.iter().any(|r| {
                r.kind == ObservationKind::FixedArrayWrite
                    && r.status != qcore_schemas::verdict::Verdict::Safe
            }),
            "unit-defined memcpy must stay non-Safe (fail-closed), got {rows:?}"
        );
    }

    #[test]
    fn uninit_arg_condition_assignment_positive_and_fail_closed_controls() {
        // Card UNINIT-ARG-CONDITION-ASSIGNMENT: LLP64-safe fixture.
        let src = r#"
void *next_buf(void);
void *get_elem(int i);
int get_a(void);
int get_b(void);
int check_ptr(void *p);
void use_ptr(void *p);
void use_int(int v);
void use_two(int a, int b);

void ok_while_and_rhs_assign(int a) {
    void *rkbuf;
    while (a && (rkbuf = next_buf())) {
        use_ptr(rkbuf);
    }
}

void ok_if_and_cmp_two_assigns(int x) {
    int n, o;
    if (x && (n = get_a()) >= (o = get_b())) {
        use_two(n, o);
    }
}

void ok_if_and_chained_use_in_cond_and_body(int x) {
    void *p;
    if (x && (p = next_buf()) && check_ptr(p)) {
        use_ptr(p);
    }
}

void ok_for_init_after_loop(int n) {
    int j;
    for (j = 0; j < n; j++) {
    }
    use_int(j);
}

void ok_for_unconditional_cond_after_loop(void) {
    void *elem;
    for (int i = 0; (elem = get_elem(i)) != 0; i++) {
        use_ptr(elem);
    }
    use_ptr(elem);
}

void ok_for_and_rhs_cond_in_body(int n) {
    void *elem;
    for (int i = 0; i < n && (elem = get_elem(i)) != 0; i++) {
        use_ptr(elem);
    }
}

void ok_if_else_both_init_after_and(int x) {
    int v;
    if (x && (v = get_a()) > 0) {
        use_int(v);
    } else {
        v = 0;
    }
    use_int(v);
}

void ok_if_and_else_returns(int x) {
    int v;
    if (x && (v = get_a()) > 0) {
    } else {
        return;
    }
    use_int(v);
}

void ok_if_negated_and_in_else(int x) {
    int v;
    if (!(x && (v = get_a()) > 0)) {
        return;
    }
    use_int(v);
}

void bad_if_and_rhs_in_else(int x) {
    int v;
    if (x && (v = get_a()) > 0) {
    } else {
        use_int(v);
    }
}

void bad_if_and_rhs_after_if(int x) {
    int v;
    if (x && (v = get_a()) > 0) {
        use_int(v);
    }
    use_int(v);
}

void bad_while_and_rhs_after_loop(int a) {
    void *rkbuf;
    while (a && (rkbuf = next_buf())) {
        use_ptr(rkbuf);
    }
    use_ptr(rkbuf);
}

void bad_for_and_rhs_after_loop(int n) {
    void *elem;
    for (int i = 0; i < n && (elem = get_elem(i)) != 0; i++) {
        use_ptr(elem);
    }
    use_ptr(elem);
}

void bad_for_body_only_after_loop(int n) {
    int v;
    for (int i = 0; i < n; i++) {
        v = i;
    }
    use_int(v);
}

void bad_if_or_rhs_in_then(int x) {
    int v;
    if (x || (v = get_a()) > 0) {
        use_int(v);
    }
}

void bad_if_or_rhs_in_else(int x) {
    int v;
    if (x || (v = get_a()) > 0) {
    } else {
        use_int(v);
    }
}

void bad_if_and_nested_or_rhs(int x, int y) {
    int v;
    if (x && (y || (v = get_a()) > 0)) {
        use_int(v);
    }
}

void bad_if_and_negated_inner_and(int x, int y) {
    int v;
    if (x && !(y && (v = get_a()) > 0)) {
        use_int(v);
    }
}

void bad_if_and_ternary_branch(int x, int y) {
    int v;
    if (x && (y ? (v = get_a()) : 1)) {
        use_int(v);
    }
}

void bad_if_and_sizeof_assign(int x) {
    int v;
    if (x && sizeof(v = get_a())) {
        use_int(v);
    }
}
"#;
        let obs = observe(src, &ResourceContracts::default());
        for ok_fn in [
            "ok_while_and_rhs_assign",
            "ok_if_and_cmp_two_assigns",
            "ok_if_and_chained_use_in_cond_and_body",
            "ok_for_init_after_loop",
            "ok_for_unconditional_cond_after_loop",
            "ok_for_and_rhs_cond_in_body",
            "ok_if_else_both_init_after_and",
            "ok_if_and_else_returns",
            "ok_if_negated_and_in_else",
        ] {
            let has_uninit = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::UninitializedCallArgument)
            });
            assert!(
                !has_uninit,
                "{ok_fn} must prove initialization (no UninitializedCallArgument), got {:?}",
                obs.get(ok_fn)
            );
        }
        for bad_fn in [
            "bad_if_and_rhs_in_else",
            "bad_if_and_rhs_after_if",
            "bad_while_and_rhs_after_loop",
            "bad_for_and_rhs_after_loop",
            "bad_for_body_only_after_loop",
            "bad_if_or_rhs_in_then",
            "bad_if_or_rhs_in_else",
            "bad_if_and_nested_or_rhs",
            "bad_if_and_negated_inner_and",
            "bad_if_and_ternary_branch",
            "bad_if_and_sizeof_assign",
        ] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report UninitializedCallArgument"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::UninitializedCallArgument
                        && r.status == qcore_schemas::verdict::Verdict::Unknown
                }),
                "{bad_fn} must stay fail-closed Unknown UninitializedCallArgument, got {rows:?}"
            );
        }
    }

    #[test]
    fn store_through_exact_address_initializes_local_and_fails_closed() {
        let src = r#"
#define WRITE_DST(dstptr, val) do { *(dstptr) = (val); } while (0)

void sink_int(int v);
void sink_ptr(int *p);
int id_int(int v);

void ok_store_through_addr(void) {
    int x;
    *(&x) = 42;
    sink_int(x);
}

void ok_store_through_addr_no_parens(void) {
    int x;
    *&x = 42;
    sink_int(x);
}

void ok_store_through_addr_nested_parens(void) {
    int x;
    ((*(&((x))))) = 42;
    sink_int(x);
}

void ok_store_through_addr_macro(void) {
    int x;
    WRITE_DST(&x, 7);
    sink_int(x);
}

void ok_store_through_addr_pointer_local(void) {
    int y = 1;
    int *p;
    *(&p) = &y;
    sink_ptr(p);
}

void ok_store_through_addr_both_branches(int cond) {
    int x;
    if (cond) {
        *(&x) = 1;
    } else {
        *(&x) = 2;
    }
    sink_int(x);
}

void bad_store_through_addr_ptr_arith_zero(void) {
    int x;
    *(&x + 0) = 1;
    sink_int(x);
}

void bad_store_through_addr_ptr_arith_nonzero(void) {
    int x;
    *(&x + 1) = 1;
    sink_int(x);
}

void bad_store_through_addr_narrow_cast(void) {
    int x;
    *(unsigned char *)(&x) = 1;
    sink_int(x);
}

void bad_store_through_addr_same_type_cast(void) {
    int x;
    *(int *)(&x) = 1;
    sink_int(x);
}

void bad_store_through_addr_compound_assign(void) {
    int x;
    *(&x) += 1;
    sink_int(x);
}

void bad_store_through_addr_one_branch(int cond) {
    int x;
    if (cond) {
        *(&x) = 1;
    }
    sink_int(x);
}

void bad_store_through_addr_rhs_reads_x(void) {
    int x;
    *(&x) = id_int(x);
    sink_int(x);
}

void bad_store_through_addr_double_deref(void) {
    int *p;
    **(&p) = 1;
    sink_ptr(p);
}

// Reassigned local alias stays fail-closed (non-reassigned `int *p = &x; *p = 1;`
// is discharged by card UNINIT-ARG-LOCAL-POINTER-ALIAS and tested separately below).
void bad_store_through_addr_reassigned_alias(void) {
    int x;
    int y = 0;
    int *p = &x;
    p = &y;
    *p = 1;
    sink_int(x);
}

void bad_store_through_addr_subscript(void) {
    int x;
    (&x)[0] = 1;
    sink_int(x);
}
"#;
        let obs = observe(src, &ResourceContracts::default());

        for ok_fn in [
            "ok_store_through_addr",
            "ok_store_through_addr_no_parens",
            "ok_store_through_addr_nested_parens",
            "ok_store_through_addr_macro",
            "ok_store_through_addr_pointer_local",
            "ok_store_through_addr_both_branches",
        ] {
            let has_uninit = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::UninitializedCallArgument)
            });
            assert!(
                !has_uninit,
                "{ok_fn} must discharge UninitializedCallArgument via *(&x) = e, got {:?}",
                obs.get(ok_fn)
            );
        }

        for bad_fn in [
            "bad_store_through_addr_ptr_arith_zero",
            "bad_store_through_addr_ptr_arith_nonzero",
            "bad_store_through_addr_narrow_cast",
            "bad_store_through_addr_same_type_cast",
            "bad_store_through_addr_compound_assign",
            "bad_store_through_addr_one_branch",
            "bad_store_through_addr_rhs_reads_x",
            "bad_store_through_addr_double_deref",
            "bad_store_through_addr_reassigned_alias",
            "bad_store_through_addr_subscript",
        ] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report UninitializedCallArgument"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::UninitializedCallArgument
                        && r.status == qcore_schemas::verdict::Verdict::Unknown
                }),
                "{bad_fn} must stay Unknown UninitializedCallArgument (fail-closed), got {rows:?}"
            );
        }
    }

    #[test]
    fn local_pointer_alias_initializes_local_and_fails_closed() {
        // LLP64-safe: uses `int`, `unsigned char`, and a local `typedef int my_i32`
        // rather than `long` or hosted `<stdint.h>` headers.
        let src = r#"
typedef int my_i32;

#define READ_I32_LIKE(dstptr, val) \
    do { \
        my_i32 *_vp = (dstptr); \
        my_i32 _v = (val); \
        *_vp = _v; \
    } while (0)

void sink_int(int v);
void sink_i32(my_i32 v);
void sink_ptr(int *p);
int id_int(int v);
void mutate_ptr(int **pp);

void ok_alias_basic(void) {
    int x;
    int *p = &x;
    *p = 42;
    sink_int(x);
}

void ok_alias_do_while_macro(void) {
    my_i32 x;
    READ_I32_LIKE(&x, 7);
    sink_i32(x);
}

void ok_alias_parens(void) {
    int x;
    int *p = (&(x));
    (*(p)) = 42;
    sink_int(x);
}

void ok_alias_const_ptr(void) {
    int x;
    int * const p = &x;
    *p = 42;
    sink_int(x);
}

void ok_alias_restrict_ptr(void) {
    int x;
    int * restrict p = &x;
    *p = 42;
    sink_int(x);
}

void ok_alias_pointer_local(void) {
    int y = 1;
    int *x;
    int **pp = &x;
    *pp = &y;
    sink_ptr(x);
}

void ok_alias_both_branches(int cond) {
    int x;
    int *p = &x;
    if (cond) {
        *p = 1;
    } else {
        *p = 2;
    }
    sink_int(x);
}

void ok_alias_typedef_mix(void) {
    int x;
    my_i32 *p = &x;
    *p = 9;
    sink_int(x);
}

void bad_alias_reassigned(void) {
    int x;
    int y = 0;
    int *p = &x;
    p = &y;
    *p = 1;
    sink_int(x);
}

void bad_alias_cond_reassigned(int cond) {
    int x;
    int y = 0;
    int *p = &x;
    if (cond) {
        p = &y;
    }
    *p = 1;
    sink_int(x);
}

void bad_alias_reassigned_after_loop_write(void) {
    int x;
    int y = 0;
    int *p = &x;
    for (int i = 0; i < 2; i++) {
        if (i == 1) {
            *p = 1;
        }
        p = &y;
    }
    sink_int(x);
}

void bad_alias_uninit_then_assigned(void) {
    int x;
    int *p;
    p = &x;
    *p = 1;
    sink_int(x);
}

void bad_alias_incremented(void) {
    int x;
    int *p = &x;
    p++;
    *p = 1;
    sink_int(x);
}

void bad_alias_ptr_arith_zero(void) {
    int x;
    int *p = &x;
    *(p + 0) = 1;
    sink_int(x);
}

void bad_alias_ptr_arith_one(void) {
    int x;
    int *p = &x;
    *(p + 1) = 1;
    sink_int(x);
}

void bad_alias_subscript(void) {
    int x;
    int *p = &x;
    p[0] = 1;
    sink_int(x);
}

void bad_alias_narrow_cast_init(void) {
    int x;
    unsigned char *p = (unsigned char *)&x;
    *p = 1;
    sink_int(x);
}

void bad_alias_same_type_cast_init(void) {
    int x;
    int *p = (int *)&x;
    *p = 1;
    sink_int(x);
}

void bad_alias_cast_at_deref(void) {
    int x;
    int *p = &x;
    *(unsigned char *)p = 1;
    sink_int(x);
}

void bad_alias_addr_taken(void) {
    int x;
    int *p = &x;
    mutate_ptr(&p);
    *p = 1;
    sink_int(x);
}

void bad_alias_volatile_ptr(void) {
    int x;
    int * volatile p = &x;
    *p = 1;
    sink_int(x);
}

void bad_alias_volatile_pointee(void) {
    int x;
    volatile int *p = &x;
    *p = 1;
    sink_int(x);
}

void bad_alias_one_branch(int cond) {
    int x;
    int *p = &x;
    if (cond) {
        *p = 1;
    }
    sink_int(x);
}

void bad_alias_read_before_write(void) {
    int x;
    int *p = &x;
    sink_int(x);
    *p = 1;
}

void bad_alias_rhs_reads_x(void) {
    int x;
    int *p = &x;
    *p = id_int(x);
    sink_int(x);
}

void bad_alias_compound_assign(void) {
    int x;
    int *p = &x;
    *p += 1;
    sink_int(x);
}

void bad_alias_chained(void) {
    int x;
    int *p = &x;
    int *q = p;
    *q = 1;
    sink_int(x);
}

void bad_alias_double_deref(void) {
    int *x;
    int **pp = &x;
    **pp = 1;
    sink_ptr(x);
}
"#;
        let obs = observe(src, &ResourceContracts::default());

        for ok_fn in [
            "ok_alias_basic",
            "ok_alias_do_while_macro",
            "ok_alias_parens",
            "ok_alias_const_ptr",
            "ok_alias_restrict_ptr",
            "ok_alias_pointer_local",
            "ok_alias_both_branches",
            "ok_alias_typedef_mix",
        ] {
            let has_uninit = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::UninitializedCallArgument)
            });
            assert!(
                !has_uninit,
                "{ok_fn} must discharge UninitializedCallArgument via local pointer alias, got {:?}",
                obs.get(ok_fn)
            );
        }

        for bad_fn in [
            "bad_alias_reassigned",
            "bad_alias_cond_reassigned",
            "bad_alias_reassigned_after_loop_write",
            "bad_alias_uninit_then_assigned",
            "bad_alias_incremented",
            "bad_alias_ptr_arith_zero",
            "bad_alias_ptr_arith_one",
            "bad_alias_subscript",
            "bad_alias_narrow_cast_init",
            "bad_alias_same_type_cast_init",
            "bad_alias_cast_at_deref",
            "bad_alias_addr_taken",
            "bad_alias_volatile_ptr",
            "bad_alias_volatile_pointee",
            "bad_alias_one_branch",
            "bad_alias_read_before_write",
            "bad_alias_rhs_reads_x",
            "bad_alias_compound_assign",
            "bad_alias_chained",
            "bad_alias_double_deref",
        ] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report UninitializedCallArgument"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::UninitializedCallArgument
                        && r.status == qcore_schemas::verdict::Verdict::Unknown
                }),
                "{bad_fn} must stay Unknown UninitializedCallArgument (fail-closed), got {rows:?}"
            );
        }
    }

    #[test]
    fn source_review_for_increment_precision_positive_and_negative() {
        // LLP64-clean: only `int` and pointers, no plain `long` or enum.
        let src = r#"
void use_int(int v);
int cond(void);
struct ctx { const char *limit; };
void mutate(struct ctx *c);

// Positive 1: increment read only from body end (body always writes x).
void ok_for_body_writes_increment_uses(void) {
    int x;
    for (;; use_int(x)) {
        x = 1;
    }
}

// Positive 2: bounded for loop where body writes x before increment uses it.
void ok_for_bounded_body_writes_increment_uses(int n) {
    int i;
    int x;
    for (i = 0; i < n; i++, use_int(x)) {
        x = i;
    }
}

// Positive 3: every continue writes x before reaching the increment.
void ok_for_continue_after_write_increment_uses(int n) {
    int i;
    int x;
    for (i = 0; i < n; i++, use_int(x)) {
        x = i;
        if (cond()) {
            continue;
        }
        x = i + 1;
    }
}

// Positive 4: break skips the increment, so every path reaching increment wrote x.
void ok_for_break_before_write_increment_uses(int n) {
    int i;
    int x;
    for (i = 0; i < n; i++, use_int(x)) {
        if (cond()) {
            break;
        }
        x = i;
    }
}

// Positive 5: body always returns, so increment is unreachable.
void ok_for_body_returns_increment_unreachable(int n) {
    int i;
    int x;
    for (i = 0; i < n; use_int(x)) {
        return;
    }
}

// Positive 6: initializer write survives post-loop exit (not joined with before-init).
void ok_for_init_write_survives_exit(int c) {
    int x;
    for (x = 0; c; ) {
    }
    use_int(x);
}

// Positive 7: always-true loop where break always follows write.
void ok_for_always_true_break_after_write(void) {
    int x;
    for (;;) {
        x = 1;
        if (cond()) {
            break;
        }
    }
    use_int(x);
}

// Negative 1: continue skips initialization before reaching increment.
void bad_for_continue_skips_write_increment_uses(int n) {
    int i;
    int x;
    for (i = 0; i < n; i++, use_int(x)) {
        if (cond()) {
            continue;
        }
        x = i;
    }
}

// Negative 2: conditional body write leaves x uninitialized at increment.
void bad_for_partial_body_write_increment_uses(int n) {
    int i;
    int x;
    for (i = 0; i < n; i++, use_int(x)) {
        if (cond()) {
            x = i;
        }
    }
}

// Negative 3: break before initialization reaches post-loop use.
void bad_for_break_before_init_post_use(int n) {
    int i;
    int x;
    for (i = 0; i < n; i++) {
        if (cond()) {
            break;
        }
        x = 1;
    }
    use_int(x);
}

// Negative 4: always-true loop with break before initialization.
void bad_for_always_true_break_before_init(void) {
    int x;
    for (;;) {
        if (cond()) {
            break;
        }
        x = 1;
    }
    use_int(x);
}

// Negative 5: body-only init when loop may execute 0 times MUST stay Unknown.
void bad_for_body_only_init_zero_iters(int n) {
    int i;
    int x;
    for (i = 0; i < n; i++) {
        x = 1;
    }
    use_int(x);
}

// Negative 6: increment call still invalidates pre-loop guard for later passes.
void bad_for_increment_invalidates_guard(struct ctx *c, int n) {
    int i;
    int m;
    if (c->limit) {
        m = 100;
    }
    for (i = 0; i < n; mutate(c), i++) {
        if (c->limit) {
            use_int(m);
        }
    }
}

// Negative 7: increment write still does not initialize first-pass body use.
void bad_for_increment_write_body_use(int n) {
    int i;
    int x;
    for (i = 0; i < n; x = 1, i++) {
        use_int(x);
    }
}
"#;
        let obs = observe(src, &ResourceContracts::default());

        for ok_fn in [
            "ok_for_body_writes_increment_uses",
            "ok_for_bounded_body_writes_increment_uses",
            "ok_for_continue_after_write_increment_uses",
            "ok_for_break_before_write_increment_uses",
            "ok_for_body_returns_increment_unreachable",
            "ok_for_init_write_survives_exit",
            "ok_for_always_true_break_after_write",
        ] {
            let has_uninit = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::UninitializedCallArgument)
            });
            assert!(
                !has_uninit,
                "{ok_fn} must discharge UninitializedCallArgument, got {:?}",
                obs.get(ok_fn)
            );
        }

        for bad_fn in [
            "bad_for_continue_skips_write_increment_uses",
            "bad_for_partial_body_write_increment_uses",
            "bad_for_break_before_init_post_use",
            "bad_for_always_true_break_before_init",
            "bad_for_body_only_init_zero_iters",
            "bad_for_increment_invalidates_guard",
            "bad_for_increment_write_body_use",
        ] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report UninitializedCallArgument"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::UninitializedCallArgument
                        && r.status == qcore_schemas::verdict::Verdict::Unknown
                }),
                "{bad_fn} must stay Unknown UninitializedCallArgument (fail-closed), got {rows:?}"
            );
        }
    }

    #[test]
    fn return_correlated_write_body_check_enforces_defining_unit_body() {
        let contracts_src = r#"
module contract;

extern fn helper_eq0(ctx: ptr<mut, u8>, flag: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();
};

extern fn helper_ne_neg1(ctx: ptr<mut, u8>, flag: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(ne, -1, resource_written(out));
    ensures normal resource_return_none();
};

extern fn helper_pair(flag: i32, a: ptr<mut, u8>, b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_on_return(eq, 0, resource_written(a));
    ensures normal resource_on_return(eq, 0, resource_written(b));
    ensures normal resource_return_none();
};

extern fn inner_eq0(flag: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();
};

extern fn outer_eq0(flag: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flag);
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();
};
"#;
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &BTreeMap::from([("body_check.qv".to_owned(), contracts_src.to_owned())]),
        )
        .expect("contracts load");

        let assert_safe = |label: &str, src: &str| {
            let obs = observe(src, &contracts);
            let rows = obs.get("subject").cloned().unwrap_or_default();
            assert!(
                rows.is_empty(),
                "{label}: expected Safe (no observations), got {rows:?}"
            );
        };
        let assert_uninit = |label: &str, src: &str, var: &str| {
            let obs = observe(src, &contracts);
            let rows = obs.get("subject").cloned().unwrap_or_default();
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::UninitializedCallArgument
                        && r.status == qcore_schemas::verdict::Verdict::Unknown
                        && r.message.contains(var)
                }),
                "{label}: expected Unknown UninitializedCallArgument naming `{var}`, got {rows:?}"
            );
        };

        // 1. Admitted: `return -1;` without write + `*out = 42; return 0;` confirms `eq 0`.
        assert_safe(
            "valid_eq0",
            r#"
void sink_int(int v);
static int helper_eq0(unsigned char *ctx, int flag, int *out) {
    (void)ctx;
    if (flag < 0) {
        return -1;
    }
    *out = 42;
    return 0;
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
        );

        // 2. Admitted: `return -1;` without write + `*out = flag; return 0;` confirms `ne -1`.
        assert_safe(
            "valid_ne_neg1",
            r#"
void sink_int(int v);
static int helper_ne_neg1(unsigned char *ctx, int flag, int *out) {
    (void)ctx;
    if (flag == 0) {
        return -1;
    }
    *out = flag;
    return 0;
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_ne_neg1(ctx, flag, &val) != -1) {
        sink_int(val);
    }
    return 0;
}
"#,
        );

        // 3. Negative: `return 0;` without write on one branch -> withdrawn.
        assert_uninit(
            "return_zero_without_write",
            r#"
void sink_int(int v);
static int helper_eq0(unsigned char *ctx, int flag, int *out) {
    (void)ctx;
    if (flag == 0) {
        return 0;
    }
    *out = 42;
    return 0;
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
            "val",
        );

        // 4. Negative: dynamic `return rc;` without write -> withdrawn.
        assert_uninit(
            "dynamic_return_without_write",
            r#"
void sink_int(int v);
int unknown_rc(void);
static int helper_eq0(unsigned char *ctx, int flag, int *out) {
    (void)ctx;
    if (flag == 0) {
        int rc = unknown_rc();
        return rc;
    }
    *out = 42;
    return 0;
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
            "val",
        );

        // 5. Negative: other pointer param null check skips write and returns 0 -> withdrawn.
        assert_uninit(
            "other_ptr_null_skips_write",
            r#"
void sink_int(int v);
static int helper_eq0(unsigned char *ctx, int flag, int *out) {
    (void)flag;
    if (ctx == 0) {
        return 0;
    }
    *out = 42;
    return 0;
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
            "val",
        );

        // 6. Forward-only top-level cleanup `goto` confirms when the cleanup label
        //    returns outside the declared relation; backward `goto` and `switch`
        //    remain unmodeled -> withdrawn.
        assert_safe(
            "forward_cleanup_goto",
            r#"
void sink_int(int v);
static int helper_eq0(unsigned char *ctx, int flag, int *out) {
    (void)ctx;
    if (flag == 0) {
        goto fail;
    }
    *out = 42;
    return 0;
fail:
    return -1;
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
        );
        assert_uninit(
            "unmodeled_backward_goto",
            r#"
void sink_int(int v);
static int helper_eq0(unsigned char *ctx, int flag, int *out) {
    (void)ctx;
retry:
    if (flag == 0) {
        flag = 1;
        goto retry;
    }
    *out = 42;
    return 0;
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
            "val",
        );
        assert_uninit(
            "unmodeled_switch",
            r#"
void sink_int(int v);
static int helper_eq0(unsigned char *ctx, int flag, int *out) {
    (void)ctx;
    switch (flag) {
    case 0:
        *out = 1;
        return 0;
    default:
        return 0;
    }
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
            "val",
        );

        // 7. Negative: reassigned out-parameter -> withdrawn.
        assert_uninit(
            "reassigned_out_param",
            r#"
void sink_int(int v);
static int helper_eq0(unsigned char *ctx, int flag, int *out) {
    (void)ctx;
    int local = 0;
    if (flag == 0) {
        out = &local;
    }
    *out = 42;
    return 0;
}
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
            "val",
        );

        // 8. Multi-slot declaration: written slot confirmed, unwritten slot withdrawn.
        assert_safe(
            "multi_slot_written_confirmed",
            r#"
void sink_int(int v);
static int helper_pair(int flag, int *a, int *b) {
    (void)b;
    if (flag == 0) {
        return -1;
    }
    *a = 1;
    return 0;
}
int subject(int flag) {
    int x;
    int y;
    if (helper_pair(flag, &x, &y) == 0) {
        sink_int(x);
    }
    return 0;
}
"#,
        );
        assert_uninit(
            "multi_slot_unwritten_withdrawn",
            r#"
void sink_int(int v);
static int helper_pair(int flag, int *a, int *b) {
    (void)b;
    if (flag == 0) {
        return -1;
    }
    *a = 1;
    return 0;
}
int subject(int flag) {
    int x;
    int y;
    if (helper_pair(flag, &x, &y) == 0) {
        sink_int(y);
    }
    return 0;
}
"#,
            "y",
        );

        // 9. Chained same-TU helper whose declared fact is withdrawn does not confirm outer.
        assert_uninit(
            "chained_withdrawn_helper",
            r#"
void sink_int(int v);
static int inner_eq0(int flag, int *out) {
    if (flag == 0) {
        return 0;
    }
    *out = 1;
    return 0;
}
static int outer_eq0(int flag, int *out) {
    int rc = inner_eq0(flag, out);
    return rc;
}
int subject(int flag) {
    int val;
    if (outer_eq0(flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
            "val",
        );

        // 10. External / non-defining unit keeps the declared fact.
        assert_safe(
            "external_non_defining_unit",
            r#"
void sink_int(int v);
int helper_eq0(unsigned char *ctx, int flag, int *out);
int subject(unsigned char *ctx, int flag) {
    int val;
    if (helper_eq0(ctx, flag, &val) == 0) {
        sink_int(val);
    }
    return 0;
}
"#,
        );
    }

    #[test]
    fn fixed_array_write_bound_shapes_and_negative_controls() {
        // Card FIXED-ARRAY-WRITE-BOUND-SHAPES:
        // 1. Cast-and-`||` sizeof guard (`mk_http_parser.c:601`)
        // 2. Guard on a sum with non-negative operands (`mk_user.c:60`)
        // 3. Call return bounded by size argument (`rdkafka_offset.c:209`)
        let src = r#"
__SIZE_TYPE__ fread(void *ptr, __SIZE_TYPE__ size, __SIZE_TYPE__ nmemb, void *stream);
__SIZE_TYPE__ strftime(char *s, __SIZE_TYPE__ max, const char *fmt, const void *tm);
int snprintf(char *s, __SIZE_TYPE__ n, const char *fmt, ...);

int ok_cast_or_sizeof_size_t(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_cast_or_sizeof_ulong_int(int len) {
    char tmp[64];
    if ((unsigned long) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_cast_or_sizeof_ptrdiff(__PTRDIFF_TYPE__ len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_cast_or_sizeof_swapped(int len) {
    char tmp[64];
    if (sizeof(tmp) - 1 < (__SIZE_TYPE__) len || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_cast_or_sizeof_len_minus_1(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len - 1] = '\0';
    return 0;
}

int bad_cast_narrowing_i64_to_u32(long long len) {
    char tmp[64];
    if ((unsigned int) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_narrowing_size_to_u32(__SIZE_TYPE__ len) {
    char tmp[64];
    if ((unsigned int) len > sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_wrong_bound_sizeof(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len > sizeof(tmp) || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_inverted_condition(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len <= sizeof(tmp) - 1 || len == 0) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_missing_guard(int len) {
    char tmp[64];
    tmp[len] = '\0';
    return 0;
}

int bad_cast_unsigned_lower_bound(int len) {
    char tmp[64];
    if ((__SIZE_TYPE__) len < 1) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int bad_cast_sub32_unsigned_short(short len) {
    char tmp[50000];
    if ((unsigned short) len >= 40000) {
        return -1;
    }
    tmp[len] = '\0';
    return 0;
}

int ok_sum_guard_signed_nonneg(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (limit + offset >= 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int ok_sum_guard_signed_sizeof(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (limit + offset >= sizeof(user)) { return -1; }
    user[limit] = '\0';
    return 0;
}

int ok_sum_guard_commuted(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (offset + limit >= 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int ok_sum_guard_swapped_cmp(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (64 <= limit + offset) { return -1; }
    user[limit] = '\0';
    return 0;
}

int ok_sum_guard_bounded_unsigned(__SIZE_TYPE__ limit, __SIZE_TYPE__ offset) {
    char user[64];
    if (limit > 1000 || offset > 1000) { return -1; }
    if (limit + offset >= sizeof(user)) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_negative_offset(int limit, int offset) {
    char user[64];
    if (limit < 0) { return -1; }
    if (limit + offset >= 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_negative_limit_signed_sizeof(int limit, int offset) {
    char user[64];
    if (offset < 0) { return -1; }
    if (limit + offset >= sizeof(user)) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_unbounded_unsigned_wrap(__SIZE_TYPE__ limit, __SIZE_TYPE__ offset) {
    char user[64];
    if (limit + offset >= sizeof(user)) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_wrong_bound(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (limit + offset > 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_inverted(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    if (limit + offset < 64) { return -1; }
    user[limit] = '\0';
    return 0;
}

int bad_sum_guard_missing(int limit, int offset) {
    char user[64];
    if (limit < 0 || offset < 0) { return -1; }
    user[limit] = '\0';
    return 0;
}

void ok_fread_builtin_sizeof_minus_1(void *fp) {
    char buf[64];
    __SIZE_TYPE__ r = fread(buf, 1, sizeof(buf) - 1, fp);
    buf[r] = '\0';
}

void ok_fread_bounded_var_arg(void *fp, __SIZE_TYPE__ cap) {
    char buf[64];
    if (cap >= sizeof(buf)) { return; }
    __SIZE_TYPE__ r = fread(buf, 1, cap, fp);
    buf[r] = '\0';
}

void ok_strftime_builtin_sizeof(const void *tm) {
    char buf[64];
    __SIZE_TYPE__ r = strftime(buf, sizeof(buf), "%Y", tm);
    buf[r] = '\0';
}

void bad_fread_wrong_bound_sizeof(void *fp) {
    char buf[64];
    __SIZE_TYPE__ r = fread(buf, 1, sizeof(buf), fp);
    buf[r] = '\0';
}

void bad_fread_unbounded_arg(void *fp, __SIZE_TYPE__ n) {
    char buf[64];
    __SIZE_TYPE__ r = fread(buf, 1, n, fp);
    buf[r] = '\0';
}

void bad_fread_negative_signed_arg(void *fp, int n) {
    char buf[64];
    if (n > 32) { return; }
    __SIZE_TYPE__ r = fread(buf, 1, (__SIZE_TYPE__)n, fp);
    buf[r] = '\0';
}

void bad_snprintf_not_bounded(const char *s) {
    char buf[64];
    int r = snprintf(buf, sizeof(buf), "%s", s);
    if (r < 0) { return; }
    buf[r] = '\0';
}
"#;
        let obs = observe(src, &ResourceContracts::default());
        for ok_fn in [
            "ok_cast_or_sizeof_size_t",
            "ok_cast_or_sizeof_ulong_int",
            "ok_cast_or_sizeof_ptrdiff",
            "ok_cast_or_sizeof_swapped",
            "ok_cast_or_sizeof_len_minus_1",
            "ok_sum_guard_signed_nonneg",
            "ok_sum_guard_signed_sizeof",
            "ok_sum_guard_commuted",
            "ok_sum_guard_swapped_cmp",
            "ok_sum_guard_bounded_unsigned",
            "ok_fread_builtin_sizeof_minus_1",
            "ok_fread_bounded_var_arg",
            "ok_strftime_builtin_sizeof",
        ] {
            let has_write = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::FixedArrayWrite)
            });
            assert!(
                !has_write,
                "{ok_fn} must clear FixedArrayWrite, got {:?}",
                obs.get(ok_fn)
            );
        }
        for bad_fn in [
            "bad_cast_narrowing_i64_to_u32",
            "bad_cast_narrowing_size_to_u32",
            "bad_cast_wrong_bound_sizeof",
            "bad_cast_inverted_condition",
            "bad_cast_missing_guard",
            "bad_cast_unsigned_lower_bound",
            "bad_cast_sub32_unsigned_short",
            "bad_sum_guard_negative_offset",
            "bad_sum_guard_negative_limit_signed_sizeof",
            "bad_sum_guard_unbounded_unsigned_wrap",
            "bad_sum_guard_wrong_bound",
            "bad_sum_guard_inverted",
            "bad_sum_guard_missing",
            "bad_fread_wrong_bound_sizeof",
            "bad_fread_unbounded_arg",
            "bad_fread_negative_signed_arg",
            "bad_snprintf_not_bounded",
        ] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report FixedArrayWrite"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::FixedArrayWrite
                        && r.status != qcore_schemas::verdict::Verdict::Safe
                }),
                "{bad_fn} must stay non-Safe FixedArrayWrite (fail-closed), got {rows:?}"
            );
        }

        // Redefined `fread` in the same translation unit must stay fail-closed.
        let redefined_src = r#"
__SIZE_TYPE__ fread(void *ptr, __SIZE_TYPE__ size, __SIZE_TYPE__ nmemb, void *stream) {
    (void)ptr; (void)size; (void)nmemb; (void)stream;
    return 999;
}
void bad_redefined_fread(void *fp) {
    char buf[64];
    __SIZE_TYPE__ r = fread(buf, 1, sizeof(buf) - 1, fp);
    buf[r] = '\0';
}
"#;
        let redefined_obs = observe(redefined_src, &ResourceContracts::default());
        let rows = redefined_obs
            .get("bad_redefined_fread")
            .expect("unit-defined fread must report FixedArrayWrite");
        assert!(
            rows.iter().any(|r| {
                r.kind == ObservationKind::FixedArrayWrite
                    && r.status != qcore_schemas::verdict::Verdict::Safe
            }),
            "unit-defined fread must stay non-Safe (fail-closed), got {rows:?}"
        );
    }

    /// Card `UNINIT-ARG-LIBRDKAFKA-READ-CORRELATION`: librdkafka's
    /// `rd_kafka_buf_read_*` / `rd_kafka_buf_peek_*` correlated-exit macros
    /// (`if (!rd_slice_read(...)) rd_kafka_buf_check_len(...)`), plus
    /// fail-closed negative controls.
    #[test]
    fn uninit_arg_librdkafka_read_correlation_positive_and_negative() {
        // LLP64-clean: uses `__SIZE_TYPE__` and fixed-width typedefs, no plain `long` at contract positions.
        let contracts_src = r#"
module contract;
extern fn rd_slice_read(slice: ptr<mut, u8>, dst: ptr<mut, u8>, size: usize) -> usize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(slice);
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(size);
    ensures normal resource_on_return(ne, 0, resource_written(dst));
    ensures normal resource_return_none();
};
extern fn rd_slice_peek(slice: ptr<const, u8>, offset: usize, dst: ptr<mut, u8>, size: usize) -> usize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(slice);
    ensures normal resource_borrowed(offset);
    ensures normal resource_borrowed(dst);
    ensures normal resource_borrowed(size);
    ensures normal resource_on_return(ne, 0, resource_written(dst));
    ensures normal resource_return_none();
};
"#;
        let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
            &BTreeMap::from([("rd_slice.qv".to_owned(), contracts_src.to_owned())]),
        )
        .expect("load rd_slice contracts");

        let src = r#"
typedef __SIZE_TYPE__ size_t;
typedef int int32_t;
typedef short int16_t;

typedef struct rd_slice_s {
    const void *base;
    size_t read;
    size_t end;
} rd_slice_t;

typedef struct rd_kafka_buf_s {
    rd_slice_t rkbuf_reader;
} rd_kafka_buf_t;

size_t rd_slice_read(rd_slice_t *slice, void *dst, size_t size);
size_t rd_slice_peek(const rd_slice_t *slice, size_t offset, void *dst, size_t size);
size_t rd_slice_remains(const rd_slice_t *slice);
size_t unknown_slice_read(rd_slice_t *slice, void *dst, size_t size);
void parse_fail(rd_kafka_buf_t *rkbuf);
int32_t bswap32(int32_t x);
void sink_i32(int32_t x);

int ok_unconditional_goto(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v)))
        goto err_parse;
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int ok_unconditional_return(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v)))
        return -1;
    sink_i32(v);
    return 0;
}

int ok_correlated_check_len_macro(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    do {
        if (__builtin_expect(!!(!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))), 0)) {
            do {
                size_t __len = (size_t)(sizeof(v));
                if (__builtin_expect(!!(__len > rd_slice_remains(&rkbuf->rkbuf_reader)), 0)) {
                    parse_fail(rkbuf);
                    goto err_parse;
                }
            } while (0);
        }
    } while (0);
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int ok_correlated_read_i32_with_alias(rd_kafka_buf_t *rkbuf) {
    int32_t x;
    do {
        int32_t *_vp = &x;
        int32_t _v;
        do {
            if (__builtin_expect(!!(!rd_slice_read(&rkbuf->rkbuf_reader, &_v, sizeof(_v))), 0)) {
                do {
                    size_t __len = (size_t)(sizeof(_v));
                    if (__builtin_expect(!!(__len > rd_slice_remains(&rkbuf->rkbuf_reader)), 0)) {
                        parse_fail(rkbuf);
                        goto err_parse;
                    }
                } while (0);
            }
        } while (0);
        *_vp = bswap32(_v);
    } while (0);
    sink_i32(x);
    return 0;
err_parse:
    return -1;
}

int ok_correlated_read_i32_len2_alias(rd_kafka_buf_t *rkbuf) {
    int32_t x;
    do {
        int32_t _v;
        int32_t *_vp = &x;
        do {
            size_t __len2 = (size_t)(sizeof(_v));
            if (!rd_slice_read(&rkbuf->rkbuf_reader, &_v, __len2)) {
                do {
                    size_t __len0 = (size_t)(__len2);
                    if (__builtin_expect(!!(__len0 > rd_slice_remains(&rkbuf->rkbuf_reader)), 0)) {
                        parse_fail(rkbuf);
                        goto err_parse;
                    }
                } while (0);
            }
        } while (0);
        *_vp = bswap32(_v);
    } while (0);
    sink_i32(x);
    return 0;
err_parse:
    return -1;
}

int ok_correlated_check_len_flipped(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
        size_t __len = (size_t)(sizeof(v));
        if (rd_slice_remains(&rkbuf->rkbuf_reader) < __len) {
            return -1;
        }
    }
    sink_i32(v);
    return 0;
}

int ok_correlated_larger_check_len(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
        if (8 > rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int ok_correlated_status_var(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    size_t r = rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v));
    if (!r) {
        if (sizeof(v) > rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int ok_correlated_peek_zero_offset(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    do {
        if (__builtin_expect(!!(!rd_slice_peek(&rkbuf->rkbuf_reader, 0, &v, sizeof(v))), 0)) {
            do {
                size_t __len = (size_t)(0 + sizeof(v));
                if (__builtin_expect(!!(__len > rd_slice_remains(&rkbuf->rkbuf_reader)), 0)) {
                    parse_fail(rkbuf);
                    goto err_parse;
                }
            } while (0);
        }
    } while (0);
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int ok_correlated_peek_const_offset(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    do {
        if (__builtin_expect(!!(!rd_slice_peek(&rkbuf->rkbuf_reader, 4, &v, sizeof(v))), 0)) {
            do {
                size_t __len = (size_t)(4 + sizeof(v));
                if (__builtin_expect(!!(__len > rd_slice_remains(&rkbuf->rkbuf_reader)), 0)) {
                    parse_fail(rkbuf);
                    goto err_parse;
                }
            } while (0);
        }
    } while (0);
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int ok_correlated_direct_slice_ptr(rd_slice_t *slice) {
    int32_t v;
    if (!rd_slice_read(slice, &v, sizeof(v))) {
        if (sizeof(v) > rd_slice_remains(slice))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_fallthrough_no_exit(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
        if (sizeof(v) > rd_slice_remains(&rkbuf->rkbuf_reader)) {
            parse_fail(rkbuf);
        }
    }
    sink_i32(v);
    return 0;
}

int bad_fallthrough_unrelated_cond(rd_kafka_buf_t *rkbuf, int flag) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
        if (flag)
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_ignored_return(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v));
    sink_i32(v);
    return 0;
}

int bad_wrong_polarity(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v)))
        goto err_parse;
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_partial_write_sizeof_minus_1(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v) - 1))
        goto err_parse;
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_partial_write_small_const(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, 2))
        goto err_parse;
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_partial_write_zero_len(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, 0)) {
        if (0 > rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_partial_write_peek(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_peek(&rkbuf->rkbuf_reader, 0, &v, 2))
        goto err_parse;
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_different_slice(rd_kafka_buf_t *rkbuf1, rd_kafka_buf_t *rkbuf2) {
    int32_t v;
    if (!rd_slice_read(&rkbuf1->rkbuf_reader, &v, sizeof(v))) {
        if (sizeof(v) > rd_slice_remains(&rkbuf2->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_smaller_check_len(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
        if (2 > rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_inverted_check_len_op(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
        if (sizeof(v) < rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_mutated_slice_before_check(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
        parse_fail(rkbuf);
        if (sizeof(v) > rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_peek_dynamic_offset(rd_kafka_buf_t *rkbuf, size_t dyn_off) {
    int32_t v;
    if (!rd_slice_peek(&rkbuf->rkbuf_reader, dyn_off, &v, sizeof(v))) {
        if (dyn_off + sizeof(v) > rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}

int bad_partial_len2_alias(rd_kafka_buf_t *rkbuf) {
    int32_t _v;
    size_t __len2 = (size_t)(2);
    if (!rd_slice_read(&rkbuf->rkbuf_reader, &_v, __len2)) {
        if (__len2 > rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(bswap32(_v));
    return 0;
err_parse:
    return -1;
}

int bad_no_contract_writer(rd_kafka_buf_t *rkbuf) {
    int32_t v;
    if (!unknown_slice_read(&rkbuf->rkbuf_reader, &v, sizeof(v))) {
        if (sizeof(v) > rd_slice_remains(&rkbuf->rkbuf_reader))
            goto err_parse;
    }
    sink_i32(v);
    return 0;
err_parse:
    return -1;
}
"#;
        let obs = observe(src, &contracts);

        for ok_fn in [
            "ok_unconditional_goto",
            "ok_unconditional_return",
            "ok_correlated_check_len_macro",
            "ok_correlated_read_i32_with_alias",
            "ok_correlated_read_i32_len2_alias",
            "ok_correlated_check_len_flipped",
            "ok_correlated_larger_check_len",
            "ok_correlated_status_var",
            "ok_correlated_peek_zero_offset",
            "ok_correlated_peek_const_offset",
            "ok_correlated_direct_slice_ptr",
        ] {
            let has_uninit = obs.get(ok_fn).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.kind == ObservationKind::UninitializedCallArgument)
            });
            assert!(
                !has_uninit,
                "{ok_fn} must discharge UninitializedCallArgument via librdkafka read correlation, got {:?}",
                obs.get(ok_fn)
            );
        }

        for bad_fn in [
            "bad_fallthrough_no_exit",
            "bad_fallthrough_unrelated_cond",
            "bad_ignored_return",
            "bad_wrong_polarity",
            "bad_partial_write_sizeof_minus_1",
            "bad_partial_write_small_const",
            "bad_partial_len2_alias",
            "bad_partial_write_zero_len",
            "bad_partial_write_peek",
            "bad_different_slice",
            "bad_smaller_check_len",
            "bad_inverted_check_len_op",
            "bad_mutated_slice_before_check",
            "bad_peek_dynamic_offset",
            "bad_no_contract_writer",
        ] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report UninitializedCallArgument"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::UninitializedCallArgument
                        && r.status == qcore_schemas::verdict::Verdict::Unknown
                }),
                "{bad_fn} must stay Unknown UninitializedCallArgument (fail-closed), got {rows:?}"
            );
        }
    }

    #[test]
    fn singleton_refinement_discharges_two_sided_return_guards() {
        let mut contracts = ResourceContracts::default();
        let ok_contract = ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Out { nullable: false }],
            result: ResourceReturnMode::None,
            ..Default::default()
        };
        let err_contract = ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Borrowed],
            result: ResourceReturnMode::None,
            ..Default::default()
        };
        contracts.insert_relational(
            "parse_key",
            RelationalContract {
                classes: vec![
                    ExitClass {
                        relation: ReturnRelation::new(RelationOp::Eq, 0),
                        contract: ok_contract,
                    },
                    ExitClass {
                        relation: ReturnRelation::new(RelationOp::Ne, 0),
                        contract: err_contract,
                    },
                ],
                origin: RelationalOrigin::Declared,
                withdrawn: None,
            },
        );
        contracts.insert_contract(
            "consume_key",
            ResourceFunctionContract {
                parameters: vec![ResourceParameterMode::Released { nullable: true }],
                result: ResourceReturnMode::None,
                ..Default::default()
            },
        );

        let src = r#"
int parse_key(void **out);
void consume_key(void *k);

int ok_two_sided_guards(int n) {
    int i;
    for (i = 0; i < n; i++) {
        void *k;
        int ret = parse_key(&k);
        if (ret > 0) {
            continue;
        }
        if (ret < 0) {
            return -1;
        }
        consume_key(k);
    }
    return 0;
}

int bad_missing_negative_guard(int n) {
    int i;
    for (i = 0; i < n; i++) {
        void *k;
        int ret = parse_key(&k);
        if (ret > 0) {
            continue;
        }
        consume_key(k);
    }
    return 0;
}

int bad_non_singleton_interval(int n) {
    int i;
    for (i = 0; i < n; i++) {
        void *k;
        int ret = parse_key(&k);
        if (ret > 1) {
            continue;
        }
        if (ret < 0) {
            return -1;
        }
        consume_key(k);
    }
    return 0;
}
"#;
        let obs = observe(src, &contracts);
        let ok_has_uninit = obs.get("ok_two_sided_guards").is_some_and(|rows| {
            rows.iter()
                .any(|r| r.kind == ObservationKind::UninitializedCallArgument)
        });
        assert!(
            !ok_has_uninit,
            "ok_two_sided_guards must discharge UninitializedCallArgument via singleton [0, 0] refinement, got {:?}",
            obs.get("ok_two_sided_guards")
        );

        for bad_fn in ["bad_missing_negative_guard", "bad_non_singleton_interval"] {
            let rows = obs
                .get(bad_fn)
                .unwrap_or_else(|| panic!("{bad_fn} must report UninitializedCallArgument"));
            assert!(
                rows.iter().any(|r| {
                    r.kind == ObservationKind::UninitializedCallArgument
                        && r.status == qcore_schemas::verdict::Verdict::Unknown
                }),
                "{bad_fn} must stay Unknown UninitializedCallArgument (fail-closed), got {rows:?}"
            );
        }
    }
}
