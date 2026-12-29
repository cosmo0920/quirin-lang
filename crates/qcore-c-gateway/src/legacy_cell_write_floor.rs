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
//! Card **PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE** (gateway rule 38c
//! amended): a write of a protocol's guard or cell that rule 38c does not read
//! refuses.
//!
//! Rule 38c reads a store only as a whole statement whose place is
//! `r->PATH`, `r` a declared `struct TAG *` ([`super::descriptor_cells_route`]).
//! Any other spelling was skipped, so a body that wrote the guard through
//! `(*p).on`, `p[0].on`, `h->chan->on`, inside a condition or a `for` clause
//! was published `Safe`.
//!
//! [`settle`] reads Clang's AST of the body after its CFG is built. It finds
//! every assignment and step whose place, typed by Clang, lies in a member a
//! declared protocol of its record names, and keeps the ones for which the CFG
//! holds no rule 38c step of the same line, root and path
//! ([`crate::declared_member_write::unread`]). [`report`] refuses them
//! (`descriptor-cell-undecided`) wherever the body goes, and the transfer
//! marks its exits unmodeled, so no summary of the body is derived. Where Clang's AST of the body is not available, any
//! write of a member of that name counts.
//!
//! Card **UNREAD-MEMBER-SPELLINGS** adds the address of a protocol member that
//! is kept, or handed to anything but a declared position
//! ([`super::declared_member_address`]): the member may be written through it;
//! and an assignment of a whole record that has a protocol or embeds one that
//! has, which overwrites its guard and cells.
//!
//! Not read here, as before: a store rule 38c reads whose root is no tracked
//! object (rule 38c's stated premise: writes through other names), and a
//! record a callee fills (`memcpy`, `memset`).

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::descriptor_cell::CellPlace;
use serde_json::Value;

use super::cell_frames_route::{record_tag, type_of};
use super::declared_member_fill::fills_with_newborn;
use super::declared_member_object::Objects;
use super::declared_member_view::views;
use super::descriptor_cells_route::{
    NewRecordBirth, NewRecordGuards, ProtocolSpec, ProtocolStep, protocol_specs,
};
use super::{LegacyCfg, LegacyDiagnostic, LegacyDiagnosticKind, LegacyInstruction, Token};
use crate::declared_member_write::{member_write, token_addresses, unread};
use crate::typed_access_path::StatementIndex;
use crate::typed_c_ast::{children, kind};

/// The writes of protocol members a body's CFG carries no step for: the line
/// and the place as the refusal names it.
pub type UnreadCellWrites = BTreeSet<(usize, String)>;

/// An index of a path segment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Index {
    None,
    Literal(u64),
    Any,
}

/// One member of a place: the record it belongs to, its name and its index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Segment {
    record: Option<String>,
    pub(super) name: String,
    index: Index,
    /// The name the member is read through, when it is one name and `->`.
    root: Option<String>,
    /// The `FieldDecl` it names.
    pub(super) field: String,
}

/// `n[0].fd` as its names and indices.
fn declared_path(path: &str) -> Vec<(&str, Index)> {
    path.split('.')
        .map(|segment| match segment.split_once('[') {
            Some((name, index)) => (
                name,
                index
                    .trim_end_matches(']')
                    .parse()
                    .map_or(Index::Any, Index::Literal),
            ),
            None => (segment, Index::None),
        })
        .collect()
}

/// Whether two paths of one record may share storage: equal as far as the
/// shorter goes, an index not known on both sides matching any.
fn overlaps(place: &[(&str, Index)], declared: &[(&str, Index)]) -> bool {
    place.iter().zip(declared).all(|((a, i), (b, j))| {
        a == b
            && match (i, j) {
                (Index::Literal(i), Index::Literal(j)) => i == j,
                _ => true,
            }
    })
}

/// The expression under parentheses and conversions Clang adds.
fn bare(mut node: &Value) -> &Value {
    while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") {
        let Some(inner) = children(node).first() else {
            break;
        };
        node = inner;
    }
    node
}

/// The members of the object the pointer expression `node` points into, when
/// it is an element of a member array.
fn element_of(node: &Value, index: Index) -> Vec<Segment> {
    let node = bare(node);
    match kind(node) {
        "UnaryOperator" if node["opcode"].as_str() == Some("&") => {
            let mut found = children(node).first().map(segments).unwrap_or_default();
            // `(&r->n[0])[1]` is another element than the one spelled.
            if index != Index::Literal(0)
                && let Some(first) = found.first_mut()
            {
                first.index = Index::Any;
            }
            found
        }
        // Pointer arithmetic: some element of the array it starts from.
        "BinaryOperator" if matches!(node["opcode"].as_str(), Some("+" | "-")) => children(node)
            .iter()
            .map(|operand| element_of(operand, Index::Any))
            .find(|found| !found.is_empty())
            .unwrap_or_default(),
        "CStyleCastExpr" => children(node)
            .last()
            .map(|inner| element_of(inner, Index::Any))
            .unwrap_or_default(),
        "MemberExpr" if type_of(node).is_some_and(|ty| ty.contains('[')) => {
            let mut found = segments(node);
            if let Some(first) = found.first_mut() {
                first.index = index;
            }
            found
        }
        _ => Vec::new(),
    }
}

/// The members of the place `node`, the innermost first.
pub(super) fn segments(node: &Value) -> Vec<Segment> {
    let node = bare(node);
    match kind(node) {
        "MemberExpr" => {
            let arrow = node["isArrow"].as_bool().unwrap_or(false);
            let Some(base) = children(node).first() else {
                return Vec::new();
            };
            let object = bare(base);
            let mut found = vec![Segment {
                record: type_of(base).and_then(|ty| record_tag(ty, arrow)),
                name: node["name"].as_str().unwrap_or_default().to_owned(),
                index: Index::None,
                root: (arrow && kind(object) == "DeclRefExpr")
                    .then(|| object["referencedDecl"]["name"].as_str().map(str::to_owned))
                    .flatten(),
                field: node["referencedMemberDecl"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            }];
            // `(&r->event)->fd` and `r->pairs->fd` lie in `r`'s own member; the
            // pointer a variable or a member holds yields no segment.
            found.extend(if arrow {
                element_of(base, Index::Literal(0))
            } else {
                segments(base)
            });
            found
        }
        "ArraySubscriptExpr" => {
            let [left, right] = children(node) else {
                return Vec::new();
            };
            let literal = |node: &Value| {
                let node = bare(node);
                (kind(node) == "IntegerLiteral")
                    .then(|| node["value"].as_str()?.parse().ok())
                    .flatten()
            };
            let (array, index) = if type_of(left).is_some_and(|ty| ty.contains('*')) {
                (left, right)
            } else {
                (right, left)
            };
            element_of(array, literal(index).map_or(Index::Any, Index::Literal))
        }
        "UnaryOperator" if node["opcode"].as_str() == Some("*") => children(node)
            .first()
            .map(|pointer| element_of(pointer, Index::Literal(0)))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// One write of a protocol member.
#[derive(Debug, PartialEq, Eq)]
struct Write {
    /// The place rule 38c would read: its root name and path.
    read_as: Option<(String, String)>,
    /// `struct TAG.PATH`, for the refusal.
    what: String,
}

fn spell(path: &[(&str, Index)]) -> String {
    path.iter()
        .map(|(name, index)| match index {
            Index::None => (*name).to_owned(),
            Index::Literal(index) => format!("{name}[{index}]"),
            Index::Any => format!("{name}[?]"),
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// The protocol member the place `node` lies in, if any.
fn protocol_write(node: &Value, specs: &BTreeMap<String, Vec<ProtocolSpec>>) -> Option<Write> {
    write_in(&segments(node), specs)
}

fn write_in(found: &[Segment], specs: &BTreeMap<String, Vec<ProtocolSpec>>) -> Option<Write> {
    (0..found.len()).find_map(|at| {
        let tag = found[at].record.as_ref()?;
        let path = found[..=at]
            .iter()
            .rev()
            // C11 6.7.2.1p13: the members of an unnamed member are its
            // record's own.
            .filter(|segment| !segment.name.is_empty())
            .map(|segment| (segment.name.as_str(), segment.index))
            .collect::<Vec<_>>();
        specs
            .get(tag)?
            .iter()
            .flat_map(|spec| {
                std::iter::once(&spec.guard).chain(spec.cells.iter().map(|(cell, _)| cell))
            })
            .any(|declared| overlaps(&path, &declared_path(declared)))
            .then(|| Write {
                read_as: found[at].root.clone().map(|root| (root, spell(&path))),
                what: format!("struct {tag}.{}", spell(&path)),
            })
    })
}

/// The protocol member that shares a union with the place `node`, if any: a
/// store to the one is a store to the other.
fn shared_member(
    facts: &crate::aggregate_value::AggregateFacts,
    node: &Value,
    specs: &BTreeMap<String, Vec<ProtocolSpec>>,
) -> Option<String> {
    let found = segments(node);
    for (at, holder) in found.iter().enumerate() {
        let Some(tag) = holder.record.as_ref() else {
            continue;
        };
        let Some(protocols) = specs.get(tag) else {
            continue;
        };
        let mut before = Vec::new();
        for segment in found[..=at].iter().rev() {
            let peers = facts.peer_names(&segment.field);
            let shared = protocols
                .iter()
                .flat_map(|spec| {
                    std::iter::once(&spec.guard).chain(spec.cells.iter().map(|(cell, _)| cell))
                })
                .find(|declared| {
                    let declared = declared_path(declared);
                    overlaps(&before, &declared)
                        && declared
                            .get(before.len())
                            .is_some_and(|(name, _)| peers.contains(name))
                });
            if let Some(shared) = shared {
                return Some(format!("struct {tag}.{shared}"));
            }
            if !segment.name.is_empty() {
                before.push((segment.name.as_str(), segment.index));
            }
        }
    }
    // A record with a protocol that is itself a member of the union.
    found
        .iter()
        .find(|segment| {
            facts.peer_reaches(&segment.field, &|tag, _, _| {
                tag.is_some_and(|tag| specs.contains_key(tag))
            })
        })
        .map(|segment| segment.name.clone())
}

/// The protocol member an address of the place `node` reaches, if any:
/// arithmetic on it reaches every element, so no index tells two apart.
fn protocol_address(node: &Value, specs: &BTreeMap<String, Vec<ProtocolSpec>>) -> Option<String> {
    let mut found = segments(node);
    for segment in &mut found {
        if segment.index != Index::None {
            segment.index = Index::Any;
        }
    }
    write_in(&found, specs).map(|write| format!("&{}", write.what))
}

/// The record an assignment to `place` overwrites whole, when it has a declared
/// protocol or embeds one that has.
fn whole_record(
    index: &StatementIndex,
    place: &Value,
    specs: &BTreeMap<String, Vec<ProtocolSpec>>,
) -> Option<Write> {
    index
        .aggregates
        .store_reaches(place, &|tag, _, _| {
            tag.is_some_and(|tag| specs.contains_key(tag))
        })
        .then(|| Write {
            read_as: None,
            what: format!("{} (the whole record)", type_of(place).unwrap_or("?")),
        })
}

/// Visit every assignment and step under `node`. `statement` is the whole
/// expression statement `node` is an operand of through parentheses and
/// commas only, when it is one.
pub(super) fn visit<'a>(
    node: &'a Value,
    statement: Option<&'a Value>,
    found: &mut dyn FnMut(&Value, &Value, Option<&Value>),
) {
    let parts = children(node);
    let place = match (kind(node), node["opcode"].as_str()) {
        ("CompoundAssignOperator", _)
        | ("BinaryOperator", Some("="))
        | ("UnaryOperator", Some("++" | "--")) => parts.first(),
        _ => None,
    };
    if let Some(place) = place {
        found(node, place, statement);
    }
    let last = parts.len().saturating_sub(1);
    for (index, child) in parts.iter().enumerate() {
        let begins = match kind(node) {
            "CompoundStmt" => true,
            // The condition of an `if` is its first child; every other
            // statement's body is its last, but a `do`'s, its first.
            "IfStmt" => index > 0,
            "DoStmt" => index == 0,
            "WhileStmt" | "ForStmt" | "SwitchStmt" | "LabelStmt" | "CaseStmt" | "DefaultStmt"
            | "AttributedStmt" => index == last,
            _ => false,
        };
        let continues = kind(node) == "ParenExpr"
            || (kind(node) == "BinaryOperator" && node["opcode"].as_str() == Some(","));
        let whole = if begins {
            Some(child)
        } else {
            statement.filter(|_| continues)
        };
        visit(child, whole, found);
    }
}

/// Whether the declaration of `callee` states what it does to a descriptor
/// cell it reaches through its parameter `position` (rule 38).
fn states_a_cell(contracts: &ResourceContracts, callee: &str, position: usize) -> bool {
    contracts
        .retaining_contract(callee)
        .or_else(|| contracts.lifetime_contract(callee))
        .is_some_and(|found| {
            let cells = &found.descriptor_cells;
            cells
                .states
                .iter()
                .map(|state| &state.place)
                .chain(cells.kinds.iter().map(|(place, _)| place))
                .map(CellPlace::parameter)
                .chain(cells.guard.iter().map(|guard| guard.parameter))
                .any(|parameter| parameter == position)
        })
}

/// Every protocol member name a write must spell, and whether it is an array.
fn first_names(specs: &BTreeMap<String, Vec<ProtocolSpec>>) -> BTreeMap<&str, bool> {
    specs
        .values()
        .flatten()
        .flat_map(|spec| {
            std::iter::once(&spec.guard).chain(spec.cells.iter().map(|(cell, _)| cell))
        })
        .filter_map(|path| {
            declared_path(path)
                .first()
                .map(|(name, index)| (*name, *index != Index::None))
        })
        .collect()
}

/// Hook 1 (after the parser builds a body's CFG): the protocol member writes
/// of `body` for which `cfg` carries no rule 38c step, and (card
/// NEW-RECORD-CELL-GUARD-NOT-CHECKED) the new raw protocol records and their
/// admitted newborn untyped fills.
pub(super) fn settle(
    cfg: &mut LegacyCfg,
    tokens: &[Token],
    body: std::ops::Range<usize>,
    contracts: &ResourceContracts,
    typed_types: &crate::typed_field_access::FunctionTypes,
) {
    if !crate::gateway_rules::enabled(rule_38_descriptor_cells::ID) {
        return;
    }
    let body = &tokens[body];
    let specs = protocol_specs(contracts);
    let names = first_names(&specs);
    // No token has to name a member: a whole record, a call and a conversion
    // name none.
    if names.is_empty() {
        return;
    }
    let steps = cfg
        .nodes
        .iter()
        .filter_map(|node| match &node.instruction {
            LegacyInstruction::CellProtocolStep { step } => match step.as_ref() {
                ProtocolStep::Store { root, path, .. } => {
                    Some((node.line, root.clone(), path.clone()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let mut unread_writes = UnreadCellWrites::new();
    let mut newborn_fill_calls = BTreeSet::new();
    let index = StatementIndex::read(&cfg.function);
    if let Some(index) = &index {
        let shared = |place: &Value| shared_member(&index.aggregates, place, &specs);
        let reached = |place: &Value| protocol_address(place, &specs).or_else(|| shared(place));
        visit(&index.function, None, &mut |node, place, statement| {
            let Some(write) = protocol_write(place, &specs)
                .or_else(|| whole_record(index, place, &specs))
                .or_else(|| {
                    shared(place).map(|member| Write {
                        read_as: None,
                        what: format!("{member} (a union shares its storage)"),
                    })
                })
            else {
                return;
            };
            let line = index.node_line(node).unwrap_or(0);
            // The step of a comma operand carries its statement's line.
            let lines = [
                Some(line),
                statement.and_then(|whole| index.node_line(whole)),
            ];
            let recorded = write.read_as.is_some_and(|(root, path)| {
                lines
                    .into_iter()
                    .flatten()
                    .any(|line| steps.contains(&(line, root.clone(), path.clone())))
            });
            if unread(true, statement.is_some(), recorded) {
                unread_writes.insert((line, write.what));
            }
        });
        unread_writes.extend(super::declared_member_address::addresses(
            index, contracts, &reached, true,
        ));
        let objects = Objects {
            facts: &index.aggregates,
            member: &|place| reached(place).is_some(),
            holds: &|tag, _, _| tag.is_some_and(|tag| specs.contains_key(tag)),
            contents: true,
        };
        let (fill_refusals, admitted_newborn) =
            fills_with_newborn(index, contracts, &objects, &|callee, _, position| {
                states_a_cell(contracts, callee, position)
            });
        unread_writes.extend(fill_refusals);
        newborn_fill_calls = admitted_newborn;
        unread_writes.extend(views(index, contracts, &objects));
    } else {
        let raw = body.iter().map(|t| t.text.as_str()).collect::<Vec<_>>();
        let (fused, origins): (Vec<_>, Vec<_>) =
            super::container_publication::fuse(&raw).into_iter().unzip();
        let texts = fused.iter().map(String::as_str).collect::<Vec<_>>();
        for at in 0..texts.len() {
            if let Some(write) = member_write(&texts, at, &|name| names.contains_key(name)) {
                let line = body.get(origins[write.start]).map_or(0, |token| token.line);
                let recorded = steps.iter().any(|(at, ..)| *at == line);
                if unread(true, true, recorded) {
                    unread_writes.insert((line, write.member.to_owned()));
                }
            }
        }
        for (at, member) in token_addresses(
            &texts,
            &|name| names.contains_key(name),
            &|name| names.get(name) == Some(&true),
            &|callee, position| {
                let defined = super::find_function_body(tokens, callee).is_some();
                super::declared_member_address::declared_position(
                    contracts, callee, position, defined,
                )
            },
        ) {
            let line = body.get(origins[at]).map_or(0, |token| token.line);
            unread_writes.insert((line, format!("&{member}")));
        }
    }
    cfg.unread_cell_writes = unread_writes;
    cfg.new_record_guards = settle_new_record_guards(
        cfg,
        &specs,
        typed_types,
        index.as_ref(),
        &newborn_fill_calls,
    );
}

/// Protocols owned directly by `struct tag` or embedded by value inside it.
fn protocols_for_record(
    tag: &str,
    specs: &BTreeMap<String, Vec<ProtocolSpec>>,
    index: Option<&StatementIndex>,
) -> Vec<ProtocolSpec> {
    let mut out = specs.get(tag).cloned().unwrap_or_default();
    if let Some(index) = index {
        for (path, embedded_tag) in index
            .aggregates
            .embedded_record_tags(tag, &|t| specs.contains_key(t))
        {
            for spec in specs.get(&embedded_tag).into_iter().flatten() {
                let mut embedded = spec.clone();
                if !path.is_empty() {
                    embedded.guard = format!("{path}.{}", spec.guard);
                }
                out.push(embedded);
            }
        }
    }
    out
}

/// Card NEW-RECORD-CELL-GUARD-NOT-CHECKED (rule 38c): collect the `ContractCall`
/// nodes that allocate a new raw record carrying a declared cell protocol, and
/// the admitted newborn untyped fills that write raw bytes into one.
fn settle_new_record_guards(
    cfg: &LegacyCfg,
    specs: &BTreeMap<String, Vec<ProtocolSpec>>,
    typed_types: &crate::typed_field_access::FunctionTypes,
    index: Option<&StatementIndex>,
    newborn_fill_calls: &BTreeSet<(usize, String)>,
) -> NewRecordGuards {
    use crate::typed_field_access::DeclaredType;
    use qcore_schemas::contract::ResourceReturnMode;

    let mut guards = NewRecordGuards::default();
    let ret_tag = index.and_then(|idx| idx.aggregates.return_record_tag(&idx.function));
    if let Some(tag) = &ret_tag {
        let protocols = protocols_for_record(tag, specs, index);
        for spec in &protocols {
            for host in &spec.hosts {
                crate::contract_dependencies::relied(host);
            }
        }
        guards.return_protocols = protocols;
    }
    let zeroing = crate::constructed_state::zeroing_allocators();
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        let LegacyInstruction::ContractCall {
            function: callee,
            destination,
            contract,
            ..
        } = &node.instruction
        else {
            continue;
        };
        if newborn_fill_calls.contains(&(node.line, callee.clone())) {
            guards.newborn_fills.insert(node_id);
        }
        let Some(dest) = destination.as_deref() else {
            continue;
        };
        if !matches!(contract.result, ResourceReturnMode::Owned { .. }) {
            continue;
        }
        let zeroed = zeroing.admits(callee);
        let dest_tag = if dest == super::return_call::RETURN_RESULT_PLACE {
            ret_tag.clone()
        } else {
            match typed_types.declared_type(dest) {
                Some(DeclaredType::RecordPointer(tag)) => Some(tag.clone()),
                _ => None,
            }
        };
        if let Some(tag) = dest_tag {
            let protocols = protocols_for_record(&tag, specs, index);
            if !protocols.is_empty() {
                let typed_ctor =
                    index.is_some_and(|idx| idx.aggregates.returns_record_pointer(callee, &tag));
                if !typed_ctor {
                    for spec in &protocols {
                        for host in &spec.hosts {
                            crate::contract_dependencies::relied(host);
                        }
                    }
                    guards
                        .births
                        .insert(node_id, NewRecordBirth { protocols, zeroed });
                }
                continue;
            }
        }
        if !guards.return_protocols.is_empty() {
            let typed_ctor = ret_tag
                .as_deref()
                .zip(index)
                .is_some_and(|(tag, idx)| idx.aggregates.returns_record_pointer(callee, tag));
            if !typed_ctor {
                guards.untyped_births.insert(node_id, zeroed);
            }
        }
    }
    guards
}

/// Hook 2 (the start of a body's analysis): refuse every unread write.
pub(super) fn report(cfg: &LegacyCfg, diagnostics: &mut BTreeSet<LegacyDiagnostic>) {
    for (line, what) in &cfg.unread_cell_writes {
        diagnostics.insert(LegacyDiagnostic {
            function: cfg.function.clone(),
            line: *line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: format!(
                    "descriptor cell `{what}` is not decided ({})",
                    rule_38_descriptor_cells::Refusal::Undecided.key()
                ),
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_overlap_as_storage_does() {
        let cell = declared_path("n[0]");
        for (place, expected) in [
            ("n[0]", true),
            ("n", true),
            ("n[1]", false),
            ("m[0]", false),
        ] {
            assert_eq!(overlaps(&declared_path(place), &cell), expected, "{place}");
        }
        assert!(overlaps(&[("n", Index::Any)], &cell));
        let nested = declared_path("event.fd");
        assert!(overlaps(&declared_path("event"), &nested));
        assert!(!overlaps(&declared_path("event.mask"), &nested));
        assert_eq!(spell(&nested), "event.fd");
        assert_eq!(spell(&[("n", Index::Any)]), "n[?]");
    }
}
