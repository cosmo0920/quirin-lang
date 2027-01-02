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

//! Existing-C parallel-race extractor and cross-TU analyzer (`c.parallel.race.v1`).
//!
//! Reads C translation units with the gateway tokenizer, extracts per-function
//! [`ParallelFunctionSummary`] records driven by [`ParallelContractTable`]
//! (`quant #parallel` contracts), and delegates race / join-before-free
//! verification to [`qcore_core::parallel_race::check_parallel_program`].
//!
//! Fail-closed: `goto`, indirect function-pointer calls, and unreadable lock
//! arguments record `unmodeled_reasons` so affected concurrent paths never
//! report `Safe`. Redundant parentheses around a place are removed first
//! ([`crate::grouped_place`]). A member reached through any other base (a cast,
//! a call, an element, a conditional, the tail of a chain) is an
//! [`UnreadAccess`] and makes the report `Unknown` (card
//! UNREAD-MEMBER-SPELLINGS).
//!
//! Every selection of a member of a shared root is recorded (card
//! PARALLEL-RACE-UNREAD-PLAIN-USES): as a read, a write, a write through the
//! member, an address handed to a call, or unread, which a kept address is.
//! An address that is only compared, or that stands in `sizeof`, reads
//! nothing. Card PARALLEL-RACE-ARRAY-MEMBER-DECAY looks up struct/union member
//! declarations across the audited translation units so an array member used as
//! a value (`memcpy(ctx->buf, x, 4)`, `work(ctx->buf)`, `int *q = ctx->buf`)
//! is treated as decaying to the address of its first element rather than a
//! plain read. Card PARALLEL-RACE-ADDRESS-TAKING-CALLEES recognizes standard
//! synchronizing/atomic address-taking callees (`pthread_cond_*`,
//! `pthread_mutex_*`, `__atomic_*`, `atomic_*`) and audited read-only callees
//! whose bodies only read their pointer parameter without mutating or escaping
//! it, while keeping mutating and unmodeled callees fail-closed.

use std::collections::{BTreeMap, BTreeSet};

use qcore_contract::parallel_contract::{ParallelClause, ParallelContractTable};
use qcore_core::parallel_race::{
    AccessKind, ArrayDecayOutcome, FieldAccess, MemberDeclClass, ParallelDiscipline,
    ParallelFunctionSummary, ReleaseSite, SignalCallSite, SignalRegistration, SpawnSite,
    UnreadAccess, UnreadCause, ValueUseContext, WHOLE_OBJECT_FIELD, WholeObjectCall,
    array_member_value_use, check_parallel_program, check_signal_handlers,
    classify_threading_domains,
};
pub use qcore_core::parallel_race::{
    ParallelAuditReport, ParallelDiagnostic, ParallelDiagnosticKind, ParallelSeverityBreakdown,
    ParallelVerdict, UnsafeSeverity, classify_async_signal_severity, is_fatal_crash_signal,
};

use crate::legacy_c::{Token, matching, tokenize_with_conditionals};

fn is_ident(s: &str) -> bool {
    crate::composable_syntax::is_c_non_keyword_ident(s)
}

/// Declared array / bit-field kind of a struct/union member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MemberDeclKind {
    /// Array member with `dims >= 1` dimensions (e.g. `int buf[16]` has `1`,
    /// `int mat[4][4]` has `2`, `char flex[]` has `1`).
    Array { dims: usize },
    /// Non-zero-width bit-field belonging to contiguous storage-unit run `unit`
    /// inside its enclosing record (C11 §3.14p3 / card `CT10-TASK-FAILURE-LIFETIME`).
    Bitfield { unit: usize },
    /// Non-array, non-bitfield member (scalar, pointer, struct/union value, function pointer).
    NonArray,
}

/// Struct/union member declarations extracted from C translation units
/// (card PARALLEL-RACE-ARRAY-MEMBER-DECAY).
#[derive(Clone, Debug, Default)]
struct RecordMemberTable {
    /// `type_key` (`"struct TAG"`, `"union TAG"`, or `"typedef_name"`) ->
    /// `field_name` -> declared array vs. non-array kind.
    records: BTreeMap<String, BTreeMap<String, MemberDeclKind>>,
    /// Typedef aliases (`"job_t" -> "struct job"` or `"alias_t" -> "job_t"`).
    aliases: BTreeMap<String, String>,
}

impl RecordMemberTable {
    fn extend(&mut self, other: Self) {
        for (ty, fields) in other.records {
            self.records.entry(ty).or_default().extend(fields);
        }
        for (alias, target) in other.aliases {
            self.aliases.entry(alias).or_insert(target);
        }
    }

    /// Look up `field` on `owner_type` (following typedef aliases up to 8 hops)
    /// and classify it given `subscript_count` trailing `[...]` subscripts.
    fn classify_member(
        &self,
        owner_type: Option<&str>,
        field: &str,
        subscript_count: usize,
    ) -> MemberDeclClass {
        if let Some(mut ty) = owner_type {
            for _ in 0..8 {
                if let Some(fields) = self.records.get(ty)
                    && let Some(&kind) = fields.get(field)
                {
                    return match kind {
                        MemberDeclKind::Array { dims } if subscript_count < dims => {
                            MemberDeclClass::DecayingArray
                        }
                        MemberDeclKind::Array { .. }
                        | MemberDeclKind::Bitfield { .. }
                        | MemberDeclKind::NonArray => MemberDeclClass::NonArray,
                    };
                }
                match self.aliases.get(ty) {
                    Some(next) if next != ty => ty = next.as_str(),
                    _ => break,
                }
            }
        }
        // Chained member fallback (e.g. `r->stream->user_data` where `owner_type`
        // is `r`'s struct, not `stream`'s): if at least one record in the TU
        // declares `field` and EVERY declaration of `field` is non-array (or
        // fully subscripted), classify as `NonArray`; otherwise fail closed.
        let mut saw_decl = false;
        for fields in self.records.values() {
            if let Some(&kind) = fields.get(field) {
                saw_decl = true;
                if matches!(kind, MemberDeclKind::Array { dims } if subscript_count < dims) {
                    return MemberDeclClass::UnknownType;
                }
            }
        }
        if saw_decl {
            MemberDeclClass::NonArray
        } else {
            MemberDeclClass::UnknownType
        }
    }

    /// Return the bit-field storage-unit identifier for `field` on `owner_type`
    /// (following typedef aliases up to 8 hops), if `field` is declared as a
    /// non-zero-width bit-field.
    ///
    /// Fail-closed: when `owner_type` is unknown and multiple records declare
    /// `field` as a bit-field in different units, returns `Some(usize::MAX)` so
    /// concurrent accesses conservatively collide.
    fn bitfield_unit(&self, owner_type: Option<&str>, field: &str) -> Option<usize> {
        if let Some(mut ty) = owner_type {
            for _ in 0..8 {
                if let Some(fields) = self.records.get(ty)
                    && let Some(&kind) = fields.get(field)
                {
                    return match kind {
                        MemberDeclKind::Bitfield { unit } => Some(unit),
                        MemberDeclKind::Array { .. } | MemberDeclKind::NonArray => None,
                    };
                }
                match self.aliases.get(ty) {
                    Some(next) if next != ty => ty = next.as_str(),
                    _ => break,
                }
            }
        }
        let mut found: Option<usize> = None;
        for fields in self.records.values() {
            if let Some(&MemberDeclKind::Bitfield { unit }) = fields.get(field) {
                match found {
                    None => found = Some(unit),
                    Some(prev) if prev == unit => {}
                    Some(_) => return Some(usize::MAX),
                }
            }
        }
        found
    }
}

/// Extract struct/union member declarations and typedef aliases from `tokens`.
fn extract_record_members(tokens: &[Token]) -> RecordMemberTable {
    let mut table = RecordMemberTable::default();
    let mut i = 0usize;
    while i < tokens.len() {
        // `typedef struct [Tag] { ... } Alias1, *AliasPtr;`
        // or `typedef struct Tag Alias;` / `typedef OldType NewType;`
        if tokens[i].text == "typedef" {
            let stmt_end = find_typedef_end(tokens, i + 1);
            parse_typedef_stmt(&tokens[i + 1..stmt_end], &mut table);
            i = (stmt_end + 1).min(tokens.len());
            continue;
        }
        // `struct Tag { ... }` or `union Tag { ... }`
        if matches!(tokens[i].text.as_str(), "struct" | "union") {
            let kw = tokens[i].text.as_str();
            if tokens.get(i + 1).is_some_and(|t| is_ident(&t.text))
                && tokens.get(i + 2).is_some_and(|t| t.text == "{")
                && let Some(close) = matching(tokens, i + 2, "{", "}")
            {
                let key = format!("{kw} {}", tokens[i + 1].text);
                let fields = parse_record_body(&tokens[i + 3..close], kw == "union", &mut table);
                table.records.entry(key).or_default().extend(fields);
                i = close + 1;
                continue;
            }
        }
        i += 1;
    }
    table
}

fn find_typedef_end(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while i < tokens.len() {
        match tokens[i].text.as_str() {
            "{" | "(" => depth += 1,
            "}" | ")" => depth = depth.saturating_sub(1),
            ";" if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    tokens.len()
}

fn parse_typedef_stmt(stmt: &[Token], table: &mut RecordMemberTable) {
    if stmt.is_empty() {
        return;
    }
    if matches!(stmt[0].text.as_str(), "struct" | "union") {
        let kw = stmt[0].text.as_str();
        // `typedef struct Tag { ... } Alias1, *AliasPtr`
        // or `typedef struct { ... } Alias1`
        let (tag, brace_pos) = if stmt.get(1).is_some_and(|t| is_ident(&t.text))
            && stmt.get(2).is_some_and(|t| t.text == "{")
        {
            (Some(format!("{kw} {}", stmt[1].text)), Some(2usize))
        } else if stmt.get(1).is_some_and(|t| t.text == "{") {
            (None, Some(1usize))
        } else {
            (None, None)
        };
        if let Some(open) = brace_pos
            && let Some(close) = matching(stmt, open, "{", "}")
        {
            let fields = parse_record_body(&stmt[open + 1..close], kw == "union", table);
            if let Some(ref tag_key) = tag {
                table
                    .records
                    .entry(tag_key.clone())
                    .or_default()
                    .extend(fields.clone());
            }
            for alias in extract_non_pointer_typedef_names(&stmt[close + 1..]) {
                if let Some(ref tag_key) = tag {
                    table.aliases.insert(alias, tag_key.clone());
                } else {
                    table
                        .records
                        .entry(alias)
                        .or_default()
                        .extend(fields.clone());
                }
            }
            return;
        }
        // `typedef struct Tag Alias;`
        if stmt.len() >= 3 && is_ident(&stmt[1].text) {
            let target = format!("{kw} {}", stmt[1].text);
            for alias in extract_non_pointer_typedef_names(&stmt[2..]) {
                table.aliases.insert(alias, target.clone());
            }
        }
        return;
    }
    // `typedef ExistingType NewType;`
    if stmt.len() >= 2 && is_ident(&stmt[0].text) && !is_c_scalar_or_qualifier(&stmt[0].text) {
        let target = stmt[0].text.clone();
        for alias in extract_non_pointer_typedef_names(&stmt[1..]) {
            table.aliases.insert(alias, target.clone());
        }
    }
}

/// Extract non-pointer typedef alias names from the declarator list after a
/// typedef base type (e.g. `job_t, *job_ptr_t` -> `["job_t"]`).
fn extract_non_pointer_typedef_names(tokens: &[Token]) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    for idx in 0..=tokens.len() {
        let at_end = idx == tokens.len();
        let split = if at_end {
            true
        } else {
            match tokens[idx].text.as_str() {
                "(" | "[" | "{" => {
                    depth += 1;
                    false
                }
                ")" | "]" | "}" => {
                    depth = depth.saturating_sub(1);
                    false
                }
                "," if depth == 0 => true,
                _ => false,
            }
        };
        if split {
            let part = &tokens[start..idx];
            if !part.is_empty()
                && !part
                    .iter()
                    .any(|t| matches!(t.text.as_str(), "*" | "[" | "("))
                && let Some(name) = part.last().filter(|t| is_ident(&t.text))
            {
                out.push(name.text.clone());
            }
            start = idx + 1;
        }
    }
    out
}

/// Parse the field declarations inside a `struct { ... }` / `union { ... }` body.
///
/// Tracks contiguous runs of non-zero-width bit-fields (C11 §3.14p3 / §6.7.2.1p12):
/// a zero-width bit-field (`: 0`) or a non-bitfield member breaks the current
/// storage-unit run inside a `struct`; inside a `union`, all bit-fields share
/// storage unit `0`.
fn parse_record_body(
    body: &[Token],
    is_union: bool,
    table: &mut RecordMemberTable,
) -> BTreeMap<String, MemberDeclKind> {
    let mut fields = BTreeMap::new();
    let mut current_bitfield_run: Option<usize> = None;
    let mut next_bitfield_run: usize = 0;
    let mut i = 0usize;
    let mut stmt_start = 0usize;
    let mut depth = 0usize;
    while i < body.len() {
        match body[i].text.as_str() {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth = depth.saturating_sub(1),
            ";" if depth == 0 => {
                parse_record_field_decl(
                    &body[stmt_start..i],
                    is_union,
                    &mut current_bitfield_run,
                    &mut next_bitfield_run,
                    table,
                    &mut fields,
                );
                stmt_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    fields
}

fn parse_record_field_decl(
    decl: &[Token],
    is_union: bool,
    current_bitfield_run: &mut Option<usize>,
    next_bitfield_run: &mut usize,
    table: &mut RecordMemberTable,
    out: &mut BTreeMap<String, MemberDeclKind>,
) {
    if decl.is_empty() {
        return;
    }
    // Check for nested `struct [Tag] { ... } [declarators]` or `union [Tag] { ... } [declarators]`.
    if let Some(open) = decl.iter().position(|t| t.text == "{")
        && let Some(close) = matching(decl, open, "{", "}")
    {
        if !is_union {
            *current_bitfield_run = None;
        }
        let nested_is_union = decl[..open].iter().any(|t| t.text == "union");
        let inner_fields = parse_record_body(&decl[open + 1..close], nested_is_union, table);
        // Register named nested struct/union tag if present.
        if open >= 2
            && matches!(decl[open - 2].text.as_str(), "struct" | "union")
            && is_ident(&decl[open - 1].text)
        {
            let key = format!("{} {}", decl[open - 2].text, decl[open - 1].text);
            table
                .records
                .entry(key)
                .or_default()
                .extend(inner_fields.clone());
        }
        let tail = &decl[close + 1..];
        if tail.is_empty() {
            // Anonymous nested struct/union: members are promoted into the parent.
            out.extend(inner_fields);
        } else {
            parse_field_declarator_list(
                tail,
                is_union,
                current_bitfield_run,
                next_bitfield_run,
                out,
            );
        }
        return;
    }
    parse_field_declarator_list(
        decl,
        is_union,
        current_bitfield_run,
        next_bitfield_run,
        out,
    );
}

fn bitfield_width_is_zero(width_tokens: &[Token]) -> bool {
    let mut slice = width_tokens;
    while slice.len() >= 2
        && slice.first().is_some_and(|t| t.text == "(")
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    matches!(
        slice
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .as_slice(),
        ["0"] | ["0u"] | ["0U"] | ["0l"] | ["0L"] | ["0ul"] | ["0UL"] | ["0ull"] | ["0ULL"]
    )
}

fn parse_field_declarator_list(
    tokens: &[Token],
    is_union: bool,
    current_bitfield_run: &mut Option<usize>,
    next_bitfield_run: &mut usize,
    out: &mut BTreeMap<String, MemberDeclKind>,
) {
    let mut start = 0usize;
    let mut depth = 0usize;
    for idx in 0..=tokens.len() {
        let at_end = idx == tokens.len();
        let split = if at_end {
            true
        } else {
            match tokens[idx].text.as_str() {
                "(" | "[" | "{" => {
                    depth += 1;
                    false
                }
                ")" | "]" | "}" => {
                    depth = depth.saturating_sub(1);
                    false
                }
                "," if depth == 0 => true,
                _ => false,
            }
        };
        if split {
            let part = &tokens[start..idx];
            if let Some((name, kind)) = parse_single_field_declarator(
                part,
                is_union,
                current_bitfield_run,
                next_bitfield_run,
            ) {
                out.insert(name, kind);
            }
            start = idx + 1;
        }
    }
}

fn parse_single_field_declarator(
    part: &[Token],
    is_union: bool,
    current_bitfield_run: &mut Option<usize>,
    next_bitfield_run: &mut usize,
) -> Option<(String, MemberDeclKind)> {
    if part.is_empty() {
        return None;
    }
    // Detect bit-field `: width` at depth 0.
    let mut depth = 0usize;
    let mut colon_pos: Option<usize> = None;
    for (idx, tok) in part.iter().enumerate() {
        match tok.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            ":" if depth == 0 => {
                colon_pos = Some(idx);
                break;
            }
            _ => {}
        }
    }
    if let Some(colon) = colon_pos {
        if bitfield_width_is_zero(&part[colon + 1..]) {
            if !is_union {
                *current_bitfield_run = None;
            }
            return None;
        }
        let unit = if is_union {
            0
        } else {
            *current_bitfield_run.get_or_insert_with(|| {
                let u = *next_bitfield_run;
                *next_bitfield_run += 1;
                u
            })
        };
        let slice = &part[..colon];
        let mut last_ident_pos: Option<usize> = None;
        let mut pos = 0usize;
        while pos < slice.len() {
            match slice[pos].text.as_str() {
                "(" => {
                    pos = matching(slice, pos, "(", ")").map_or(slice.len(), |c| c + 1);
                    continue;
                }
                t if is_ident(t) => {
                    last_ident_pos = Some(pos);
                }
                _ => {}
            }
            pos += 1;
        }
        let name_pos = last_ident_pos?;
        let name = slice[name_pos].text.clone();
        if is_c_scalar_or_qualifier(&name) {
            return None;
        }
        return Some((name, MemberDeclKind::Bitfield { unit }));
    }
    if !is_union {
        *current_bitfield_run = None;
    }
    let slice = part;
    if slice.is_empty() {
        return None;
    }
    // Function-pointer declarator: `... (*name) (...)` or `... (*name[N]) (...)`.
    for (idx, tok) in slice.iter().enumerate() {
        if tok.text == "("
            && let Some(close) = matching(slice, idx, "(", ")")
            && slice.get(close + 1).is_some_and(|t| t.text == "(")
        {
            let inner = &slice[idx + 1..close];
            if let Some(star) = inner.iter().rposition(|t| t.text == "*")
                && let Some(name_tok) = inner.get(star + 1)
                && is_ident(&name_tok.text)
            {
                let (_, dims) = count_subscripts(inner, star + 2);
                let kind = if dims > 0 {
                    MemberDeclKind::Array { dims }
                } else {
                    MemberDeclKind::NonArray
                };
                return Some((name_tok.text.clone(), kind));
            }
        }
    }
    // Standard declarator: find the first `[` at depth 0 (after skipping any
    // `__attribute__((...))` groups), take the identifier immediately before it
    // (or the last identifier at depth 0), and count trailing `[...]` groups.
    let mut first_bracket: Option<usize> = None;
    let mut last_ident_pos: Option<usize> = None;
    let mut pos = 0usize;
    while pos < slice.len() {
        match slice[pos].text.as_str() {
            "(" => {
                pos = matching(slice, pos, "(", ")").map_or(slice.len(), |c| c + 1);
                continue;
            }
            "[" => {
                first_bracket = Some(pos);
                break;
            }
            t if is_ident(t) => {
                last_ident_pos = Some(pos);
            }
            _ => {}
        }
        pos += 1;
    }
    let name_pos = last_ident_pos?;
    let name = slice[name_pos].text.clone();
    let dims = if let Some(br) = first_bracket {
        count_subscripts(slice, br).1
    } else {
        0
    };
    let kind = if dims > 0 {
        MemberDeclKind::Array { dims }
    } else {
        MemberDeclKind::NonArray
    };
    Some((name, kind))
}

/// Per-function set of formal parameter indices whose bodies are provably
/// read-only and non-escaping with respect to the pointed-to object
/// (card PARALLEL-RACE-ADDRESS-TAKING-CALLEES).
#[derive(Clone, Debug, Default)]
struct ReadOnlyParamTable {
    params: BTreeMap<String, BTreeSet<usize>>,
}

impl ReadOnlyParamTable {
    fn is_read_only(&self, callee: &str, arg_idx: usize) -> bool {
        self.params
            .get(callee)
            .is_some_and(|indices| indices.contains(&arg_idx))
    }
}

/// Standard synchronizing or atomic callees whose argument at `arg_idx` is a
/// self-synchronized handle or atomic target (card
/// PARALLEL-RACE-ADDRESS-TAKING-CALLEES). Non-atomic out-parameters (e.g.
/// `ret` of `__atomic_load` or `expected` of compare-exchange) are excluded so
/// they stay fail-closed.
fn is_synchronizing_or_atomic_address_arg(callee: &str, arg_idx: usize) -> bool {
    match callee {
        "pthread_cond_signal"
        | "pthread_cond_broadcast"
        | "pthread_cond_init"
        | "pthread_cond_destroy" => arg_idx == 0,
        "pthread_cond_wait" | "pthread_cond_timedwait" | "pthread_cond_clockwait" => {
            arg_idx == 0 || arg_idx == 1
        }
        "pthread_mutex_lock"
        | "pthread_mutex_trylock"
        | "pthread_mutex_timedlock"
        | "pthread_mutex_clocklock"
        | "pthread_mutex_unlock"
        | "pthread_mutex_init"
        | "pthread_mutex_destroy"
        | "pthread_mutex_consistent" => arg_idx == 0,
        "__atomic_load_n"
        | "__atomic_load"
        | "__atomic_store_n"
        | "__atomic_store"
        | "__atomic_exchange_n"
        | "__atomic_exchange"
        | "__atomic_compare_exchange_n"
        | "__atomic_compare_exchange"
        | "__atomic_fetch_add"
        | "__atomic_fetch_sub"
        | "__atomic_fetch_and"
        | "__atomic_fetch_xor"
        | "__atomic_fetch_or"
        | "__atomic_fetch_nand"
        | "__atomic_add_fetch"
        | "__atomic_sub_fetch"
        | "__atomic_and_fetch"
        | "__atomic_xor_fetch"
        | "__atomic_or_fetch"
        | "__atomic_nand_fetch"
        | "__atomic_test_and_set"
        | "__atomic_clear" => arg_idx == 0,
        "__atomic_is_lock_free" => arg_idx == 1,
        "atomic_init"
        | "atomic_store"
        | "atomic_store_explicit"
        | "atomic_load"
        | "atomic_load_explicit"
        | "atomic_exchange"
        | "atomic_exchange_explicit"
        | "atomic_compare_exchange_strong"
        | "atomic_compare_exchange_strong_explicit"
        | "atomic_compare_exchange_weak"
        | "atomic_compare_exchange_weak_explicit"
        | "atomic_fetch_add"
        | "atomic_fetch_add_explicit"
        | "atomic_fetch_sub"
        | "atomic_fetch_sub_explicit"
        | "atomic_fetch_or"
        | "atomic_fetch_or_explicit"
        | "atomic_fetch_xor"
        | "atomic_fetch_xor_explicit"
        | "atomic_fetch_and"
        | "atomic_fetch_and_explicit"
        | "atomic_flag_test_and_set"
        | "atomic_flag_test_and_set_explicit"
        | "atomic_flag_clear"
        | "atomic_flag_clear_explicit"
        | "atomic_is_lock_free" => arg_idx == 0,
        _ => false,
    }
}

/// Standard synchronizing/atomic callees whose argument at `arg_idx` is a
/// `const` read-only input pointer (`abstime`, `attr`, `val_ptr`).
fn is_readonly_sync_or_atomic_arg(callee: &str, arg_idx: usize) -> bool {
    matches!(
        (callee, arg_idx),
        ("pthread_cond_timedwait", 2)
            | ("pthread_cond_clockwait", 3)
            | ("pthread_cond_init", 1)
            | ("pthread_mutex_timedlock", 1)
            | ("pthread_mutex_clocklock", 2)
            | ("pthread_mutex_init", 1)
            | ("__atomic_store", 1)
            | ("__atomic_exchange", 1)
            | ("__atomic_compare_exchange", 2)
    )
}

/// Extract provably read-only, non-escaping parameter indices for functions
/// defined in `unit_tokens` via a least-fixed-point pass (card
/// PARALLEL-RACE-ADDRESS-TAKING-CALLEES). If a function name is defined in
/// multiple translation units, a parameter index is marked read-only only when
/// every definition is provably read-only on that parameter.
fn extract_read_only_params(
    unit_tokens: &[&[Token]],
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
) -> ReadOnlyParamTable {
    type FuncDef<'a> = (Vec<String>, BTreeMap<String, String>, &'a [Token]);
    let mut func_defs: BTreeMap<String, Vec<FuncDef<'_>>> = BTreeMap::new();
    for tokens in unit_tokens {
        let mut idx = 0usize;
        while idx < tokens.len() {
            if is_ident(&tokens[idx].text)
                && tokens.get(idx + 1).is_some_and(|t| t.text == "(")
                && let Some(close_paren) = matching(tokens, idx + 1, "(", ")")
                && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
                && let Some(close_brace) = matching(tokens, close_paren + 1, "{", "}")
            {
                let func_name = tokens[idx].text.clone();
                let param_tokens = &tokens[idx + 2..close_paren];
                let params = extract_param_names(param_tokens);
                let var_types = extract_param_types(param_tokens);
                let body = &tokens[close_paren + 2..close_brace];
                func_defs
                    .entry(func_name)
                    .or_default()
                    .push((params, var_types, body));
                idx = close_brace + 1;
                continue;
            }
            idx += 1;
        }
    }

    let mut table = ReadOnlyParamTable::default();
    for _ in 0..8 {
        let mut changed = false;
        for (func_name, defs) in &func_defs {
            let min_params = defs.iter().map(|(p, _, _)| p.len()).min().unwrap_or(0);
            for param_idx in 0..min_params {
                if table.is_read_only(func_name, param_idx) {
                    continue;
                }
                let all_ro = defs.iter().all(|(params, var_types, body)| {
                    param_body_is_read_only(
                        body,
                        &params[param_idx],
                        var_types.get(&params[param_idx]).map(String::as_str),
                        contracts,
                        records,
                        &table,
                    )
                });
                if all_ro {
                    table
                        .params
                        .entry(func_name.clone())
                        .or_default()
                        .insert(param_idx);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    table
}

/// Returns `true` iff every occurrence of `param` in `body` is a provably
/// read-only, non-escaping use of the object pointed to by `param`.
fn param_body_is_read_only(
    body: &[Token],
    param: &str,
    param_type: Option<&str>,
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
    ro_params: &ReadOnlyParamTable,
) -> bool {
    if body
        .iter()
        .any(|t| matches!(t.text.as_str(), "asm" | "__asm" | "__asm__"))
    {
        return false;
    }
    let mut i = 0usize;
    while i < body.len() {
        if body[i].text == "sizeof" {
            let end = after_size_operand(body, i + 1);
            if !arg_has_array_subscript(&body[i + 1..end]) {
                i = end.max(i + 1);
                continue;
            }
        }
        if body[i].text != param {
            i += 1;
            continue;
        }
        // Skip member names (`x.param` / `x->param`) and type tags (`struct param`).
        if (i >= 1 && body[i - 1].text == ".")
            || (i >= 2 && body[i - 2].text == "-" && body[i - 1].text == ">")
            || (i >= 1 && matches!(body[i - 1].text.as_str(), "struct" | "union" | "enum"))
        {
            i += 1;
            continue;
        }
        if !param_use_is_read_only(body, i, param_type, contracts, records, ro_params) {
            return false;
        }
        i += 1;
    }
    true
}

/// Classify one evaluated occurrence of formal parameter `body[i]` inside a
/// callee body. Returns `true` only when the use neither mutates nor escapes
/// the pointed-to object (fail-closed).
fn param_use_is_read_only(
    body: &[Token],
    i: usize,
    param_type: Option<&str>,
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
    ro_params: &ReadOnlyParamTable,
) -> bool {
    if around(body, i, i + 1) == Around::Unevaluated {
        return true;
    }
    if address_taken(body, i) != Some(false) {
        return false;
    }

    // Form A: member selection chain `p->field`, `p->a.b`, `p->buf[k]`.
    if let Some((first_field, first_after)) =
        body.get(i + 1).and_then(|_| selected_member(body, i + 1))
    {
        let (mut end, first_subscripts) = count_subscripts(body, first_after);
        let mut chained = false;
        while let Some((_, next_after)) = body.get(end).and_then(|_| selected_member(body, end)) {
            chained = true;
            end = after_subscripts(body, next_after);
        }
        if body.get(end).is_some_and(|t| t.text == "(")
            || is_write_context(body, i, end)
            || written_through(body, i, end)
        {
            return false;
        }
        let value_ctx = classify_value_use_context(body, i, end, contracts, ro_params);
        if !chained {
            let decl_class = records.classify_member(param_type, first_field, first_subscripts);
            return matches!(
                array_member_value_use(decl_class, value_ctx),
                ArrayDecayOutcome::NoAccess | ArrayDecayOutcome::Access(AccessKind::Read)
            );
        }
        return !matches!(
            value_ctx,
            ValueUseContext::MutatingMemOp
                | ValueUseContext::UnmodeledCallArg
                | ValueUseContext::PointerEscape
        );
    }

    // Form B1: direct subscript `p[idx]`.
    let sub_end = after_subscripts(body, i + 1);
    if sub_end > i + 1 {
        if selected_member_at(body, sub_end)
            || body.get(sub_end).is_some_and(|t| t.text == "(")
            || is_write_context(body, i, sub_end)
            || written_through(body, i, sub_end)
        {
            return false;
        }
        let value_ctx = classify_value_use_context(body, i, sub_end, contracts, ro_params);
        return !matches!(
            value_ctx,
            ValueUseContext::MutatingMemOp
                | ValueUseContext::UnmodeledCallArg
                | ValueUseContext::PointerEscape
        );
    }

    // Form B2: direct dereference `*p` (possibly through casts `*(const int *)p`).
    let uncast = before_casts(body, i);
    if is_dereferenced(body, uncast) {
        let mut place = (uncast - 1, i + 1);
        while let Around::Group(open, close) = around(body, place.0, place.1)
            && open + 1 == place.0
            && close == place.1
        {
            place = (open, close + 1);
        }
        if selected_member_at(body, place.1)
            || body.get(place.1).is_some_and(|t| t.text == "(")
            || is_write_context(body, place.0, place.1)
            || written_through(body, place.0, place.1)
        {
            return false;
        }
        let value_ctx = classify_value_use_context(body, place.0, place.1, contracts, ro_params);
        return !matches!(
            value_ctx,
            ValueUseContext::MutatingMemOp
                | ValueUseContext::UnmodeledCallArg
                | ValueUseContext::PointerEscape
        );
    }

    // Form C: null / pointer comparison or boolean truthiness test.
    if is_comparison(body, i, i + 1) {
        return true;
    }
    if i >= 1
        && body[i - 1].text == "!"
        && body
            .get(i + 1)
            .is_none_or(|t| !matches!(t.text.as_str(), "(" | "[" | "." | "-"))
    {
        return true;
    }
    let prev_logical = i >= 2
        && ((body[i - 2].text == "&" && body[i - 1].text == "&")
            || (body[i - 2].text == "|" && body[i - 1].text == "|"));
    let next_logical = matches!(
        (
            body.get(i + 1).map(|t| t.text.as_str()),
            body.get(i + 2).map(|t| t.text.as_str()),
        ),
        (Some("&"), Some("&")) | (Some("|"), Some("|"))
    );
    if prev_logical
        && body
            .get(i + 1)
            .is_none_or(|t| matches!(t.text.as_str(), ")" | "&" | "|" | ";" | "," | "?" | ":"))
    {
        return true;
    }
    if next_logical
        && i.checked_sub(1).is_none_or(|p| {
            matches!(
                body[p].text.as_str(),
                "(" | "&" | "|" | "!" | "=" | "return" | "?" | ":" | ","
            )
        })
    {
        return true;
    }
    if body.get(i + 1).is_some_and(|t| t.text == "?") {
        return true;
    }
    if i >= 2
        && matches!(body[i - 2].text.as_str(), "if" | "while")
        && body[i - 1].text == "("
        && body.get(i + 1).is_some_and(|t| t.text == ")")
    {
        return true;
    }

    // Form D: whole argument to a provably read-only callee.
    let first = uncast
        .checked_sub(1)
        .is_some_and(|at| matches!(body[at].text.as_str(), "(" | ","));
    let whole = first
        && body
            .get(i + 1)
            .is_some_and(|t| matches!(t.text.as_str(), ")" | ","));
    if whole
        && around(body, uncast, i + 1) == Around::Call
        && let Some((callee, arg_idx)) = enclosing_call_arg(body, uncast)
        && (matches!(
            (callee, arg_idx),
            ("memcpy" | "memmove", 1) | ("memcmp", 0 | 1)
        ) || is_readonly_sync_or_atomic_arg(callee, arg_idx)
            || contracts.is_read_only_param(callee, arg_idx)
            || ro_params.is_read_only(callee, arg_idx))
    {
        return true;
    }

    false
}

/// Extract per-function [`ParallelFunctionSummary`] records from one C
/// translation unit (`unit_path`, `source`).
#[must_use]
pub fn extract_unit_parallel_summaries(
    unit_path: &str,
    source: &str,
    contracts: &ParallelContractTable,
) -> BTreeMap<String, ParallelFunctionSummary> {
    let tokens = crate::grouped_place::ungrouped(tokenize_with_conditionals(source).0);
    let records = extract_record_members(&tokens);
    let ro_params = extract_read_only_params(&[tokens.as_slice()], contracts, &records);
    extract_unit_parallel_summaries_with_records(
        unit_path, source, &tokens, contracts, &records, &ro_params,
    )
}

fn extract_unit_parallel_summaries_with_records(
    unit_path: &str,
    source: &str,
    tokens: &[Token],
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
    ro_params: &ReadOnlyParamTable,
) -> BTreeMap<String, ParallelFunctionSummary> {
    let mut out = BTreeMap::new();
    let mut file_callback_regs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut file_contracted_ext_cbs: BTreeSet<String> = BTreeSet::new();
    let mut file_spawns: Vec<SpawnSite> = Vec::new();

    // Scan file-scope designated initializers (`.FIELD = FUNC`) for static
    // plugin/vtable callback tables (e.g. `struct flb_input_plugin = { .cb_init = ... };`).
    let mut scan = 0usize;
    while scan + 3 < tokens.len() {
        if tokens[scan].text == "."
            && is_ident(&tokens[scan + 1].text)
            && tokens[scan + 2].text == "="
            && tokens.get(scan + 3).is_some_and(|t| is_ident(&t.text))
            && tokens.get(scan + 4).is_none_or(|t| t.text != "(")
        {
            file_callback_regs
                .entry(tokens[scan + 1].text.clone())
                .or_default()
                .insert(tokens[scan + 3].text.clone());
        }
        scan += 1;
    }

    // Scan dynamic-loader member assignments (`x->FIELD = (CAST)GetProcAddress(h, "SYM")`
    // or `dlsym(h, "SYM")`). Fail-closed: only register `FIELD` when `SYM` is
    // explicitly declared in the loaded parallel contract table.
    extract_contracted_dyn_callback_regs(
        source,
        contracts,
        &mut file_callback_regs,
        &mut file_contracted_ext_cbs,
    );

    // Scan file-scope static descriptor initializers declared by loaded
    // `quirin-parallel-provider-*` contracts (`descriptor_workers` /
    // `descriptor_concurrent`), keeping `qcore-c-gateway` project-agnostic.
    extract_descriptor_spawns(tokens, unit_path, contracts, &mut file_spawns);

    // Scan file-scope non-`const` globals and `pthread_mutex_t` variables so
    // concurrent global writes (Probe P3) and non-`main` `pthread_mutex_init`
    // re-initializations (TH1) are tracked fail-closed.
    let (file_globals, file_global_mutexes) = extract_file_scope_globals(tokens);

    let mut idx = 0usize;
    while idx < tokens.len() {
        // Locate top-level function definitions: `NAME ( params ) { body }`.
        if is_ident(&tokens[idx].text)
            && tokens.get(idx + 1).is_some_and(|t| t.text == "(")
            && let Some(close_paren) = matching(tokens, idx + 1, "(", ")")
            && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
            && let Some(close_brace) = matching(tokens, close_paren + 1, "{", "}")
        {
            let func_name = tokens[idx].text.clone();
            let param_tokens = &tokens[idx + 2..close_paren];
            let params = extract_param_names(param_tokens);
            let var_types = extract_param_types(param_tokens);
            let body = &tokens[close_paren + 2..close_brace];

            let mut summary = ParallelFunctionSummary {
                function: func_name.clone(),
                unit_path: unit_path.to_owned(),
                formal_params: params.clone(),
                ..Default::default()
            };
            let local_vars: BTreeSet<String> = params.iter().cloned().collect();
            let mut state = FlowState {
                param_aliases: params.into_iter().collect(),
                var_types,
                local_vars,
                file_globals: file_globals.clone(),
                file_global_mutexes: file_global_mutexes.clone(),
                ..Default::default()
            };
            let mut gotos = GotoTable::default();
            walk_block(
                body,
                &func_name,
                contracts,
                records,
                ro_params,
                false,
                &mut state,
                &mut gotos,
                &mut summary,
            );
            summary.all_call_sites = collect_direct_call_sites(body);
            summary.handler_terminates = slice_is_terminal_crash_path(body);
            // Record concrete struct types aliased from `void *` context parameters
            // (e.g. `struct flb_http *ctx = out_context;`), excluding typed per-request
            // or per-event parameters like `struct flb_http_response *res`.
            let formal_set: BTreeSet<&str> =
                summary.formal_params.iter().map(String::as_str).collect();
            for alias in &state.param_aliases {
                if !formal_set.contains(alias.as_str())
                    && let Some(ty) = state.var_types.get(alias)
                {
                    summary.shared_param_types.insert(ty.clone());
                }
            }
            if summary.formal_params.len() == 1 {
                let (arm_calls, arm_terminal) =
                    extract_signal_switch_arms(body, &summary.formal_params[0]);
                summary.signal_arm_calls = arm_calls;
                summary.signal_arm_terminal = arm_terminal;
            }
            for label in gotos.pending.keys() {
                summary
                    .unmodeled_reasons
                    .insert(format!("unresolved `goto {label}`"));
            }
            out.insert(func_name, summary);
            idx = close_brace + 1;
            continue;
        }
        idx += 1;
    }

    // Attach file-scope callback registrations and multi-worker plugin spawns
    // to the first function summary in the unit (or a synthetic file-scope carrier).
    if !file_callback_regs.is_empty()
        || !file_contracted_ext_cbs.is_empty()
        || !file_spawns.is_empty()
    {
        if let Some(first) = out.values_mut().next() {
            for (field, funcs) in file_callback_regs {
                first
                    .callback_registrations
                    .entry(field)
                    .or_default()
                    .extend(funcs);
            }
            first
                .contracted_external_callbacks
                .extend(file_contracted_ext_cbs);
            first.spawns.extend(file_spawns);
        } else {
            out.insert(
                format!("__file_scope__::{unit_path}"),
                ParallelFunctionSummary {
                    function: format!("__file_scope__::{unit_path}"),
                    unit_path: unit_path.to_owned(),
                    callback_registrations: file_callback_regs,
                    contracted_external_callbacks: file_contracted_ext_cbs,
                    spawns: file_spawns,
                    ..Default::default()
                },
            );
        }
    }

    out
}

/// Extract per-function summaries across multiple C translation units and run
/// the cross-TU parallel-race checker (`c.parallel.race.v1`).
#[must_use]
pub fn analyze_c_units_parallel(
    units: &[(String, String)],
    contracts: &ParallelContractTable,
) -> ParallelAuditReport {
    // Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE: `(w)->f`, `(*w).f`
    // and `(w->f)` are the access `w->f`; the readers below know one spelling.
    let tokenized: Vec<(&str, &str, Vec<Token>)> = units
        .iter()
        .map(|(unit_path, source)| {
            let tokens = crate::grouped_place::ungrouped(tokenize_with_conditionals(source).0);
            (unit_path.as_str(), source.as_str(), tokens)
        })
        .collect();
    let mut records = RecordMemberTable::default();
    for (_, _, tokens) in &tokenized {
        records.extend(extract_record_members(tokens));
    }
    let token_slices: Vec<&[Token]> = tokenized.iter().map(|(_, _, t)| t.as_slice()).collect();
    let ro_params = extract_read_only_params(&token_slices, contracts, &records);
    let mut all_summaries = BTreeMap::new();
    for (unit_path, source, tokens) in &tokenized {
        let unit_summaries = extract_unit_parallel_summaries_with_records(
            unit_path, source, tokens, contracts, &records, &ro_params,
        );
        all_summaries.extend(unit_summaries);
    }
    let disciplines = disciplines_from_contracts(contracts);
    let mut report = check_parallel_program(&all_summaries, &disciplines);
    let mut async_signal_unsafe = BTreeSet::new();
    let mut async_signal_safe = BTreeSet::new();
    for name in contracts.functions.keys() {
        if contracts.is_async_signal_unsafe(name) {
            async_signal_unsafe.insert(name.clone());
        } else if contracts.is_async_signal_safe(name) {
            async_signal_safe.insert(name.clone());
        }
    }
    check_signal_handlers(
        &all_summaries,
        &async_signal_unsafe,
        &async_signal_safe,
        &mut report,
    );
    let mut single_threaded = BTreeSet::new();
    let mut multi_threaded = BTreeSet::new();
    for name in contracts.functions.keys() {
        if contracts.is_multi_threaded(name) {
            multi_threaded.insert(name.clone());
        } else if contracts.is_single_threaded(name) {
            single_threaded.insert(name.clone());
        }
    }
    classify_threading_domains(
        &all_summaries,
        &single_threaded,
        &multi_threaded,
        &mut report,
    );
    report
}

/// Convert [`ParallelContractTable`] clauses into kernel [`ParallelDiscipline`]s.
#[must_use]
pub fn disciplines_from_contracts(
    contracts: &ParallelContractTable,
) -> BTreeMap<String, Vec<ParallelDiscipline>> {
    let mut out: BTreeMap<String, Vec<ParallelDiscipline>> = BTreeMap::new();
    for (func, contract) in &contracts.functions {
        let mut list = Vec::new();
        for clause in &contract.clauses {
            match clause {
                ParallelClause::GuardedBy {
                    field, lock_field, ..
                } => {
                    list.push(ParallelDiscipline::GuardedBy {
                        field: field.clone(),
                        lock_field: lock_field.clone(),
                    });
                }
                ParallelClause::Immutable { field, .. } => {
                    list.push(ParallelDiscipline::Immutable {
                        field: field.clone(),
                    });
                }
                ParallelClause::ThreadConfined { .. } => {
                    list.push(ParallelDiscipline::ThreadConfined);
                }
                ParallelClause::SingleThreaded => {
                    list.push(ParallelDiscipline::SingleThreaded);
                }
                _ => {}
            }
        }
        if !list.is_empty() {
            out.insert(func.clone(), list);
        }
    }
    let immutable_members = contracts.immutable_members();
    if !immutable_members.is_empty() {
        out.insert(
            "__immutable_members__".to_owned(),
            immutable_members
                .into_iter()
                .map(|(parent, field)| ParallelDiscipline::ImmutableChained { parent, field })
                .collect(),
        );
    }
    let parallel_init = contracts.parallel_initialized_members();
    if !parallel_init.is_empty() {
        out.insert(
            "__parallel_initialized__".to_owned(),
            parallel_init
                .into_iter()
                .map(
                    |(parent, field, init_fn)| ParallelDiscipline::ParallelInitialized {
                        parent,
                        field,
                        init_fn,
                    },
                )
                .collect(),
        );
    }
    out
}

fn extract_param_names(tokens: &[Token]) -> Vec<String> {
    let mut params = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let mut depth = 0usize;
    for tok in tokens {
        match tok.text.as_str() {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                if let Some(name) = last_ident(&current) {
                    params.push(name.to_owned());
                }
                current.clear();
            }
            other => {
                if depth == 0 {
                    current.push(other);
                }
            }
        }
    }
    if let Some(name) = last_ident(&current) {
        params.push(name.to_owned());
    }
    params
}

fn last_ident<'a>(slice: &[&'a str]) -> Option<&'a str> {
    slice.iter().rev().copied().find(|s| is_ident(s))
}

/// Extract `var_name -> "struct TAG"` / `"typedef_name"` from a parameter list.
fn extract_param_types(tokens: &[Token]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut current: Vec<&str> = Vec::new();
    let mut depth = 0usize;
    for tok in tokens {
        match tok.text.as_str() {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                if let Some((name, ty)) = parse_param_var_type(&current) {
                    out.insert(name, ty);
                }
                current.clear();
            }
            other => {
                if depth == 0 {
                    current.push(other);
                }
            }
        }
    }
    if let Some((name, ty)) = parse_param_var_type(&current) {
        out.insert(name, ty);
    }
    out
}

/// Returns `true` when `tok` is a C type qualifier, storage-class specifier, or
/// built-in scalar type keyword rather than a user-defined typedef name.
fn is_c_scalar_or_qualifier(tok: &str) -> bool {
    matches!(
        tok,
        "const"
            | "volatile"
            | "restrict"
            | "__restrict"
            | "__restrict__"
            | "register"
            | "static"
            | "extern"
            | "inline"
            | "struct"
            | "union"
            | "enum"
            | "void"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
            | "_Bool"
            | "bool"
            | "size_t"
            | "ssize_t"
            | "int8_t"
            | "uint8_t"
            | "int16_t"
            | "uint16_t"
            | "int32_t"
            | "uint32_t"
            | "int64_t"
            | "uint64_t"
            | "intptr_t"
            | "uintptr_t"
            | "ptrdiff_t"
            | "off_t"
            | "time_t"
    )
}

/// Parse a function parameter declaration (including non-pointer typedef
/// structs/handles such as `msgpack_object o` or `stream_handle_t st`) into
/// `(param_name, type_key)`.
fn parse_param_var_type(slice: &[&str]) -> Option<(String, String)> {
    if let Some(pair) = parse_decl_var_type(slice) {
        return Some(pair);
    }
    let name = last_ident(slice)?;
    let name_pos = slice.iter().rposition(|&s| s == name)?;
    let prefix = &slice[..name_pos];
    let ty = prefix
        .iter()
        .copied()
        .find(|&s| is_ident(s) && !is_c_scalar_or_qualifier(s))?;
    Some((name.to_owned(), ty.to_owned()))
}

/// Parse a simple C declaration prefix (e.g. `struct reload_ctx *reload`,
/// `const struct flb_config *config`, `flb_ctx_t *ctx`) into `(var_name, type_key)`.
fn parse_decl_var_type(slice: &[&str]) -> Option<(String, String)> {
    crate::composable_syntax::parse_c_declarator_type_and_ident(slice)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FlowState {
    must_held_locks: BTreeSet<String>,
    /// Roots spawned so far -> set of `(entry_function, optional thread_id handle)`.
    /// Tracking per-worker pairs lets multiple workers share the same `arg_root`
    /// while discharging each worker independently once its `thread_id` is joined.
    spawned_roots: BTreeMap<String, BTreeSet<(String, Option<String>)>>,
    /// Roots spawned via `&root` (value objects passed by address to a worker,
    /// so `root = other;` in the spawner writes the whole shared object).
    address_taken_spawned_roots: BTreeSet<String>,
    /// Thread IDs guaranteed joined on every path reaching this point.
    checked_joined: BTreeSet<String>,
    /// Roots registered via `register_worker` (e.g. `flb_tp_thread_create`)
    /// that do not become concurrently live until `start_worker` runs.
    deferred_roots: BTreeMap<String, BTreeSet<(String, Option<String>)>>,
    /// Formal parameters and locals directly aliased from them (`ctx = arg;`).
    param_aliases: BTreeSet<String>,
    /// Most recent spawn result variable -> `(arg_root, entry_function, thread_id, polarity)`,
    /// so a spawn-failure check (`if (!th)` for null-fails handles, or `if (ret != 0)` /
    /// `if (ret < 0)` for zero-is-success spawners like `pthread_create`) clears only that
    /// failed worker on the failure branch and NEVER clears a live worker on `if (ret == 0)`.
    spawn_result_roots: BTreeMap<String, (String, String, Option<String>, SpawnFailurePolarity)>,
    /// Locals freshly heap-allocated inside the current loop body
    /// (`th_ins = flb_calloc(...)`), so each loop iteration passes a disjoint
    /// per-worker object.
    loop_fresh_allocs: BTreeSet<String>,
    /// Declared receiver struct/typedef type per variable name (`reload -> "struct reload_ctx"`).
    var_types: BTreeMap<String, String>,
    /// Channel/pipe handles on which a send *may* have occurred on some path
    /// reaching this program point (joined by union).
    may_sent_channels: BTreeSet<String>,
    /// Channel/pipe handles on which a receive is guaranteed on every path
    /// reaching this program point (joined by intersection).
    must_received_channels: BTreeSet<String>,
    /// Non-loop accesses recorded on paths reaching this point, mapped to the
    /// `may_sent_channels` set that was active when the access occurred.
    pre_send_accesses: BTreeMap<usize, BTreeSet<String>>,
    /// Event loops on which `mk_event_wait` / `event_wait` has executed on
    /// every path reaching this point (joined by intersection).
    waited_loops: BTreeSet<String>,
    /// Event handles removed via `mk_event_del` (joined by union, fail-closed).
    deleted_loop_events: BTreeSet<String>,
    /// Active `mk_event_foreach(ev_var, loop_key)` context while walking its body.
    active_foreach_event: Option<(String, String)>,
    /// Simple pointer/handle aliases for thread-id containers (`thi.th <-> th`).
    tid_handle_aliases: BTreeMap<String, BTreeSet<String>>,
    /// `pthread_attr_t` variables configured with `PTHREAD_CREATE_DETACHED`.
    detached_attrs: BTreeSet<String>,
    /// Formal parameters and local variables shadowing file-scope globals.
    local_vars: BTreeSet<String>,
    /// File-scope non-`const` globals in this translation unit.
    file_globals: BTreeSet<String>,
    /// File-scope `pthread_mutex_t` variables in this translation unit.
    file_global_mutexes: BTreeSet<String>,
    /// Local variables bound to a canonical static mutex handle returned by a
    /// `quant #parallel static_mutex #ID;` allocator (joined by exact-match intersection).
    static_mutex_aliases: BTreeMap<String, String>,
    /// Local pointer variables derived from a member selection (`&ctx->count`,
    /// `ctx->sub`) rather than the whole shared root object.
    member_aliases: BTreeSet<String>,
}

impl FlowState {
    fn join_with(&mut self, other: &Self) {
        self.must_held_locks
            .retain(|lock| other.must_held_locks.contains(lock));
        self.checked_joined
            .retain(|tid| other.checked_joined.contains(tid));
        self.must_received_channels
            .retain(|ch| other.must_received_channels.contains(ch));
        self.waited_loops
            .retain(|lp| other.waited_loops.contains(lp));
        self.may_sent_channels
            .extend(other.may_sent_channels.iter().cloned());
        self.deleted_loop_events
            .extend(other.deleted_loop_events.iter().cloned());
        for (acc_idx, other_may_sent) in &other.pre_send_accesses {
            self.pre_send_accesses
                .entry(*acc_idx)
                .and_modify(|existing| existing.extend(other_may_sent.iter().cloned()))
                .or_insert_with(|| other_may_sent.clone());
        }
        for (root, workers) in &other.spawned_roots {
            self.spawned_roots
                .entry(root.clone())
                .or_default()
                .extend(workers.iter().cloned());
        }
        self.address_taken_spawned_roots
            .extend(other.address_taken_spawned_roots.iter().cloned());
        for (root, workers) in &other.deferred_roots {
            self.deferred_roots
                .entry(root.clone())
                .or_default()
                .extend(workers.iter().cloned());
        }
        self.param_aliases
            .extend(other.param_aliases.iter().cloned());
        for (k, v) in &other.spawn_result_roots {
            self.spawn_result_roots
                .entry(k.clone())
                .or_insert_with(|| v.clone());
        }
        self.loop_fresh_allocs
            .extend(other.loop_fresh_allocs.iter().cloned());
        for (k, v) in &other.var_types {
            self.var_types.entry(k.clone()).or_insert_with(|| v.clone());
        }
        for (k, v) in &other.tid_handle_aliases {
            self.tid_handle_aliases
                .entry(k.clone())
                .or_default()
                .extend(v.iter().cloned());
        }
        self.detached_attrs
            .extend(other.detached_attrs.iter().cloned());
        self.local_vars.extend(other.local_vars.iter().cloned());
        self.static_mutex_aliases
            .retain(|var, canonical| other.static_mutex_aliases.get(var) == Some(canonical));
        self.member_aliases
            .extend(other.member_aliases.iter().cloned());
    }

    fn record_joined_tid(&mut self, tid: String) {
        self.checked_joined.insert(tid.clone());
        // If `tid` is `prefix.field` and `prefix` aliases another handle `alt`,
        // also mark `alt.field` as joined (e.g. `thi->th = th; pthread_join(thi->th->tid, NULL)`).
        if let Some((prefix, suffix)) = tid.rsplit_once('.')
            && let Some(alts) = self.tid_handle_aliases.get(prefix)
        {
            for alt in alts {
                self.checked_joined.insert(format!("{alt}.{suffix}"));
            }
        }
    }

    fn live_concurrent_entries(&self, root: &str) -> BTreeSet<String> {
        let Some(workers) = self.spawned_roots.get(root) else {
            return BTreeSet::new();
        };
        workers
            .iter()
            .filter(|(_, tid_opt)| match tid_opt {
                Some(tid) => !self.checked_joined.contains(tid),
                None => true,
            })
            .map(|(entry, _)| entry.clone())
            .collect()
    }

    fn is_shared_root(&self, root: &str) -> bool {
        self.param_aliases.contains(root) || self.spawned_roots.contains_key(root)
    }

    fn is_whole_object_root(&self, root: &str) -> bool {
        self.is_shared_root(root) && !self.member_aliases.contains(root)
    }

    fn remove_failed_worker(&mut self, arg_root: &str, entry: &str, tid: &Option<String>) {
        let key = (entry.to_owned(), tid.clone());
        if let Some(workers) = self.spawned_roots.get_mut(arg_root) {
            workers.remove(&key);
            if workers.is_empty() {
                self.spawned_roots.remove(arg_root);
            }
        }
        if let Some(workers) = self.deferred_roots.get_mut(arg_root) {
            workers.remove(&key);
            if workers.is_empty() {
                self.deferred_roots.remove(arg_root);
            }
        }
    }
}

/// Forward `goto LABEL;` state table for one function body.
///
/// Forward jumps join their outgoing [`FlowState`] into `pending[LABEL]` and
/// merge when `LABEL:` is reached. Any backward jump (targeting a label already
/// in `seen_labels`) or unresolved jump (still in `pending` at function end)
/// records an `unmodeled_reasons` entry (fail-closed).
#[derive(Default)]
struct GotoTable {
    pending: BTreeMap<String, FlowState>,
    seen_labels: BTreeSet<String>,
}

impl GotoTable {
    fn record_jump(
        &mut self,
        label: &str,
        line: usize,
        state: &FlowState,
        summary: &mut ParallelFunctionSummary,
    ) {
        if self.seen_labels.contains(label) {
            summary
                .unmodeled_reasons
                .insert(format!("unmodeled backward `goto {label}` at line {line}"));
            return;
        }
        match self.pending.get_mut(label) {
            Some(existing) => existing.join_with(state),
            None => {
                self.pending.insert(label.to_owned(), state.clone());
            }
        }
    }
}

/// Walk a block of statements. Returns `true` if control unconditionally exits
/// the block (`return`, `break`, `continue`, or `goto`) with no subsequent
/// reachable label resuming fallthrough.
#[allow(clippy::too_many_arguments)]
fn walk_block(
    tokens: &[Token],
    function: &str,
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
    ro_params: &ReadOnlyParamTable,
    in_loop: bool,
    state: &mut FlowState,
    gotos: &mut GotoTable,
    summary: &mut ParallelFunctionSummary,
) -> bool {
    let mut idx = 0usize;
    let mut dead = false;
    while idx < tokens.len() {
        let text = tokens[idx].text.as_str();

        // Label definition: `LABEL :` (excluding `case` / `default`).
        if is_ident(text) && tokens.get(idx + 1).is_some_and(|t| t.text == ":") {
            gotos.seen_labels.insert(text.to_owned());
            if let Some(incoming) = gotos.pending.remove(text) {
                if dead {
                    *state = incoming;
                    dead = false;
                } else {
                    state.join_with(&incoming);
                }
            }
            idx += 2;
            continue;
        }

        // Skip unreachable statements after `return`/`goto` until a label
        // resumes execution (still stepping cleanly over balanced blocks).
        if dead {
            if text == "{"
                && let Some(close) = matching(tokens, idx, "{", "}")
            {
                idx = close + 1;
                continue;
            }
            let stmt_end = find_stmt_end(tokens, idx);
            idx = if stmt_end < tokens.len() && tokens[stmt_end].text == ";" {
                stmt_end + 1
            } else {
                stmt_end.max(idx + 1)
            };
            continue;
        }

        match text {
            "{" => {
                if let Some(close) = matching(tokens, idx, "{", "}") {
                    let exited = walk_block(
                        &tokens[idx + 1..close],
                        function,
                        contracts,
                        records,
                        ro_params,
                        in_loop,
                        state,
                        gotos,
                        summary,
                    );
                    if exited {
                        dead = true;
                    }
                    idx = close + 1;
                    continue;
                }
            }
            "if" => {
                if tokens.get(idx + 1).is_some_and(|t| t.text == "(")
                    && let Some(close_cond) = matching(tokens, idx + 1, "(", ")")
                {
                    let cond_tokens = &tokens[idx + 2..close_cond];
                    scan_expr_tokens(
                        cond_tokens,
                        function,
                        contracts,
                        records,
                        ro_params,
                        in_loop,
                        state,
                        summary,
                    );
                    let mut then_state = state.clone();
                    let spawn_branch =
                        spawn_branch_outcome_in_condition(cond_tokens, &state.spawn_result_roots);
                    if let Some((
                        SpawnBranchOutcome::ThenFailed,
                        failed_root,
                        failed_entry,
                        failed_tid,
                    )) = &spawn_branch
                    {
                        then_state.remove_failed_worker(failed_root, failed_entry, failed_tid);
                    }
                    if let Some((ev_var, loop_key)) = &state.active_foreach_event
                        && state.waited_loops.contains(loop_key)
                        && let Some(ch_key) = foreach_matched_channel_in_condition(
                            cond_tokens,
                            ev_var,
                            &state.deleted_loop_events,
                        )
                    {
                        then_state.must_received_channels.insert(ch_key);
                    }
                    let (next_after_then, then_exited) = walk_single_stmt(
                        tokens,
                        close_cond + 1,
                        function,
                        contracts,
                        records,
                        ro_params,
                        in_loop,
                        &mut then_state,
                        gotos,
                        summary,
                    );
                    if tokens
                        .get(next_after_then)
                        .is_some_and(|t| t.text == "else")
                    {
                        let mut else_state = state.clone();
                        if let Some((
                            SpawnBranchOutcome::ElseFailed,
                            failed_root,
                            failed_entry,
                            failed_tid,
                        )) = &spawn_branch
                        {
                            else_state.remove_failed_worker(failed_root, failed_entry, failed_tid);
                        }
                        let (next_after_else, else_exited) = walk_single_stmt(
                            tokens,
                            next_after_then + 1,
                            function,
                            contracts,
                            records,
                            ro_params,
                            in_loop,
                            &mut else_state,
                            gotos,
                            summary,
                        );
                        match (then_exited, else_exited) {
                            (true, true) => dead = true,
                            (true, false) => *state = else_state,
                            (false, true) => *state = then_state,
                            (false, false) => {
                                then_state.join_with(&else_state);
                                *state = then_state;
                            }
                        }
                        idx = next_after_else;
                    } else {
                        // Only join `then_state` if the `then` branch can fall through.
                        if !then_exited {
                            state.join_with(&then_state);
                        }
                        idx = next_after_then;
                    }
                    continue;
                }
            }
            "mk_event_foreach" => {
                if tokens.get(idx + 1).is_some_and(|t| t.text == "(")
                    && let Some(close_cond) = matching(tokens, idx + 1, "(", ")")
                {
                    record_arguments(
                        tokens,
                        idx + 1,
                        close_cond,
                        &[],
                        in_loop,
                        contracts,
                        records,
                        ro_params,
                        state,
                        summary,
                    );
                    let args = split_call_args(&tokens[idx + 2..close_cond]);
                    let ev_var = args.first().and_then(|a| extract_simple_ident(a));
                    let loop_key = args.get(1).and_then(|a| extract_channel_key(a));
                    let mut loop_state = state.clone();
                    loop_state.loop_fresh_allocs.clear();
                    let saved_foreach = loop_state.active_foreach_event.clone();
                    loop_state.active_foreach_event = ev_var.zip(loop_key);
                    let (next, _) = walk_single_stmt(
                        tokens,
                        close_cond + 1,
                        function,
                        contracts,
                        records,
                        ro_params,
                        true,
                        &mut loop_state,
                        gotos,
                        summary,
                    );
                    loop_state.active_foreach_event = saved_foreach;
                    state.join_with(&loop_state);
                    idx = next;
                    continue;
                }
            }
            "for" | "while" => {
                if tokens.get(idx + 1).is_some_and(|t| t.text == "(")
                    && let Some(close_cond) = matching(tokens, idx + 1, "(", ")")
                {
                    scan_expr_tokens(
                        &tokens[idx + 2..close_cond],
                        function,
                        contracts,
                        records,
                        ro_params,
                        true,
                        state,
                        summary,
                    );
                    let mut loop_state = state.clone();
                    loop_state.loop_fresh_allocs.clear();
                    let (next, _) = walk_single_stmt(
                        tokens,
                        close_cond + 1,
                        function,
                        contracts,
                        records,
                        ro_params,
                        true,
                        &mut loop_state,
                        gotos,
                        summary,
                    );
                    state.join_with(&loop_state);
                    idx = next;
                    continue;
                }
            }
            "goto" => {
                let stmt_end = find_stmt_end(tokens, idx);
                if let Some(label_tok) = tokens.get(idx + 1)
                    && is_ident(&label_tok.text)
                {
                    gotos.record_jump(&label_tok.text, tokens[idx].line, state, summary);
                } else {
                    summary.unmodeled_reasons.insert(format!(
                        "unmodeled computed `goto` at line {}",
                        tokens[idx].line
                    ));
                }
                dead = true;
                idx = if stmt_end < tokens.len() && tokens[stmt_end].text == ";" {
                    stmt_end + 1
                } else {
                    stmt_end.max(idx + 1)
                };
                continue;
            }
            _ => {}
        }

        // Plain statement up to `;` (respecting parentheses).
        let stmt_end = find_stmt_end(tokens, idx);
        let stmt = &tokens[idx..stmt_end];
        scan_expr_tokens(
            stmt, function, contracts, records, ro_params, in_loop, state, summary,
        );
        if matches!(
            stmt.first().map(|t| t.text.as_str()),
            Some("return" | "break" | "continue")
        ) {
            dead = true;
        }
        idx = if stmt_end < tokens.len() && tokens[stmt_end].text == ";" {
            stmt_end + 1
        } else {
            stmt_end.max(idx + 1)
        };
    }
    dead
}

#[allow(clippy::too_many_arguments)]
fn walk_single_stmt(
    tokens: &[Token],
    start: usize,
    function: &str,
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
    ro_params: &ReadOnlyParamTable,
    in_loop: bool,
    state: &mut FlowState,
    gotos: &mut GotoTable,
    summary: &mut ParallelFunctionSummary,
) -> (usize, bool) {
    if start >= tokens.len() {
        return (start, false);
    }
    if tokens[start].text == "{"
        && let Some(close) = matching(tokens, start, "{", "}")
    {
        let exited = walk_block(
            &tokens[start + 1..close],
            function,
            contracts,
            records,
            ro_params,
            in_loop,
            state,
            gotos,
            summary,
        );
        return (close + 1, exited);
    }
    let end = find_stmt_end(tokens, start);
    let stmt = &tokens[start..end];
    if stmt.first().is_some_and(|t| t.text == "goto") {
        if let Some(label_tok) = stmt.get(1)
            && is_ident(&label_tok.text)
        {
            gotos.record_jump(&label_tok.text, stmt[0].line, state, summary);
        } else {
            summary.unmodeled_reasons.insert(format!(
                "unmodeled computed `goto` at line {}",
                stmt[0].line
            ));
        }
        let next = if end < tokens.len() && tokens[end].text == ";" {
            end + 1
        } else {
            end.max(start + 1)
        };
        return (next, true);
    }
    scan_expr_tokens(
        stmt, function, contracts, records, ro_params, in_loop, state, summary,
    );
    let exited = matches!(
        stmt.first().map(|t| t.text.as_str()),
        Some("return" | "break" | "continue")
    );
    let next = if end < tokens.len() && tokens[end].text == ";" {
        end + 1
    } else {
        end.max(start + 1)
    };
    (next, exited)
}

fn find_stmt_end(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while i < tokens.len() {
        match tokens[i].text.as_str() {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            ";" | "{" | "}" if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    tokens.len()
}

#[allow(clippy::too_many_arguments)]
fn scan_expr_tokens(
    tokens: &[Token],
    function: &str,
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
    ro_params: &ReadOnlyParamTable,
    in_loop: bool,
    state: &mut FlowState,
    summary: &mut ParallelFunctionSummary,
) {
    // Record local variable struct/typedef declarations (`struct foo *x;` or `struct foo *x = ...;`).
    let mut decl_lhs_end = 0usize;
    {
        let decl_end = tokens
            .iter()
            .position(|t| t.text == "=")
            .unwrap_or(tokens.len());
        let decl_slice: Vec<&str> = tokens[..decl_end].iter().map(|t| t.text.as_str()).collect();
        if let Some((name, ty)) = parse_decl_var_type(&decl_slice) {
            state.local_vars.insert(name.clone());
            state.var_types.insert(name, ty);
            decl_lhs_end = decl_end;
        } else if is_local_decl_prefix(&decl_slice)
            && let Some(name) = last_ident(&decl_slice)
        {
            state.local_vars.insert(name.to_owned());
            decl_lhs_end = decl_end;
        }
    }

    // Track runtime member callback registrations: `x->FIELD = FUNC;` / `x.FIELD = FUNC;`
    if let Some(eq_pos) = tokens.iter().position(|t| t.text == "=")
        && tokens.get(eq_pos + 1).is_none_or(|t| t.text != "=")
        && eq_pos >= 2
        && is_ident(&tokens[eq_pos - 1].text)
        && ((eq_pos >= 3 && tokens[eq_pos - 3].text == "-" && tokens[eq_pos - 2].text == ">")
            || tokens[eq_pos - 2].text == ".")
        && let Some(rhs_fn) = extract_simple_ident(&tokens[eq_pos + 1..])
    {
        summary
            .callback_registrations
            .entry(tokens[eq_pos - 1].text.clone())
            .or_default()
            .insert(rhs_fn);
    }

    // Track simple parameter aliases: `[type *] lhs = [(cast)] rhs;`
    // and per-loop fresh heap allocations (`th_ins = flb_calloc(...)`).
    if let Some(eq_pos) = tokens.iter().position(|t| t.text == "=")
        && tokens.get(eq_pos + 1).is_none_or(|t| t.text != "=")
        && eq_pos >= 1
        && is_ident(&tokens[eq_pos - 1].text)
    {
        let lhs = &tokens[eq_pos - 1].text;
        let rhs = &tokens[eq_pos + 1..];
        // Any reassignment to `lhs` invalidates its prior static-mutex binding;
        // if `rhs` is itself a bound local handle, propagate the canonical name.
        state.static_mutex_aliases.remove(lhs);
        if let Some(rhs_ident) = extract_simple_ident(rhs)
            && let Some(canonical) = state.static_mutex_aliases.get(&rhs_ident).cloned()
        {
            state.static_mutex_aliases.insert(lhs.clone(), canonical);
        }
        if let Some(rhs_ident) = extract_simple_ident(rhs)
            && rhs_ident
                .split('.')
                .next()
                .is_some_and(|root| state.param_aliases.contains(root))
        {
            state.param_aliases.insert(lhs.clone());
            if rhs_ident.contains('.') {
                state.member_aliases.insert(lhs.clone());
            } else {
                state.member_aliases.remove(lhs.as_str());
            }
        }
        if let (Some(lhs_key), Some(rhs_key)) =
            (extract_lhs_tid_key(&tokens[..eq_pos]), extract_tid_key(rhs))
            && lhs_key != rhs_key
        {
            state
                .tid_handle_aliases
                .entry(lhs_key.clone())
                .or_default()
                .insert(rhs_key.clone());
            state
                .tid_handle_aliases
                .entry(rhs_key)
                .or_default()
                .insert(lhs_key);
        }
        if in_loop
            && rhs.iter().any(|t| {
                matches!(
                    t.text.as_str(),
                    "malloc" | "calloc" | "flb_malloc" | "flb_calloc"
                )
            })
        {
            state.loop_fresh_allocs.insert(lhs.clone());
        }
    }

    let mut i = 0usize;
    while i < tokens.len() {
        // Indirect call via `(*fp)(...)` -> fail-closed unmodeled.
        if tokens[i].text == "("
            && tokens.get(i + 1).is_some_and(|t| t.text == "*")
            && let Some(close_fp) = matching(tokens, i, "(", ")")
            && tokens.get(close_fp + 1).is_some_and(|t| t.text == "(")
        {
            summary.unmodeled_reasons.insert(format!(
                "indirect function-pointer call at line {}",
                tokens[i].line
            ));
        }

        // Direct call: `ident ( args... )`
        if is_ident(&tokens[i].text)
            && tokens.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close_paren) = matching(tokens, i + 1, "(", ")")
        {
            let callee = tokens[i].text.as_str();
            let call_line = tokens[i].line;
            let args = split_call_args(&tokens[i + 2..close_paren]);

            let is_primitive = contracts.spawn_of(callee).is_some()
                || contracts.register_worker_of(callee).is_some()
                || contracts.is_start_worker(callee)
                || contracts.callback_register_of(callee).is_some()
                || contracts.join_of(callee).is_some()
                || contracts.lock_of(callee).is_some()
                || contracts.unlock_of(callee).is_some()
                || contracts.static_mutex_of(callee).is_some()
                || contracts.channel_send_of(callee).is_some()
                || contracts.channel_recv_of(callee).is_some()
                || contracts.channel_create_of(callee).is_some()
                || contracts.event_wait_of(callee).is_some()
                || is_builtin_channel_or_event_callee(callee)
                || is_release_callee(callee);

            // Check if this is an indirect call via struct member (`x->cb(...)`).
            let is_member_call = (i >= 2 && tokens[i - 2].text == "-" && tokens[i - 1].text == ">")
                || (i >= 1 && tokens[i - 1].text == ".");
            if is_member_call {
                summary.callback_calls.push((callee.to_owned(), call_line));
            } else {
                summary.all_call_sites.push(SignalCallSite {
                    callee: callee.to_owned(),
                    line: call_line,
                });
                if !is_primitive {
                    summary.direct_calls.insert(callee.to_owned());
                    summary
                        .call_site_locks
                        .entry(callee.to_owned())
                        .and_modify(|existing| {
                            existing.retain(|l| state.must_held_locks.contains(l));
                        })
                        .or_insert_with(|| state.must_held_locks.clone());

                    // Card PARALLEL-RACE-WHOLE-OBJECT-WRITES: standard whole-object
                    // memory operations record whole-object writes/reads on shared
                    // roots; other callees without a data-effect contract record a
                    // `WholeObjectCall` (refused if the callee also has no body).
                    match callee {
                        "memset" | "bzero" => {
                            if let Some(root) = args.first().and_then(|a| extract_passed_root(a))
                                && state.is_shared_root(&root)
                            {
                                record_whole_object_access(
                                    &root,
                                    call_line,
                                    AccessKind::Write,
                                    in_loop,
                                    state,
                                    summary,
                                );
                            }
                        }
                        "memcpy" | "memmove" => {
                            if let Some(root) = args.first().and_then(|a| extract_passed_root(a))
                                && state.is_shared_root(&root)
                            {
                                record_whole_object_access(
                                    &root,
                                    call_line,
                                    AccessKind::Write,
                                    in_loop,
                                    state,
                                    summary,
                                );
                            }
                            if let Some(root) = args.get(1).and_then(|a| extract_passed_root(a))
                                && state.is_shared_root(&root)
                            {
                                record_whole_object_access(
                                    &root,
                                    call_line,
                                    AccessKind::Read,
                                    in_loop,
                                    state,
                                    summary,
                                );
                            }
                        }
                        "memcmp" => {
                            for arg in args.iter().take(2) {
                                if let Some(root) = extract_passed_root(arg)
                                    && state.is_shared_root(&root)
                                {
                                    record_whole_object_access(
                                        &root,
                                        call_line,
                                        AccessKind::Read,
                                        in_loop,
                                        state,
                                        summary,
                                    );
                                }
                            }
                        }
                        "pthread_attr_setdetachstate" | "pthread_mutex_init" => {}
                        _ => {
                            for (arg_idx, arg) in args.iter().enumerate() {
                                if let Some(root) = extract_passed_root(arg)
                                    && state.is_shared_root(&root)
                                {
                                    if is_synchronizing_or_atomic_address_arg(callee, arg_idx) {
                                        continue;
                                    }
                                    if is_readonly_sync_or_atomic_arg(callee, arg_idx)
                                        || contracts.is_read_only_param(callee, arg_idx)
                                    {
                                        record_whole_object_access(
                                            &root,
                                            call_line,
                                            AccessKind::Read,
                                            in_loop,
                                            state,
                                            summary,
                                        );
                                    } else {
                                        summary.whole_object_calls.insert(WholeObjectCall {
                                            line: call_line,
                                            callee: callee.to_owned(),
                                            owner_type: state.var_types.get(&root).cloned(),
                                            may_be_shared: true,
                                            after_spawn_before_join: !state
                                                .live_concurrent_entries(&root)
                                                .is_empty(),
                                            root,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // The branches below read the arguments a contract gives a role
            // and step over the rest, whose members are accesses all the same.
            let roles = modelled_arguments(contracts, callee).or_else(|| {
                (is_release_callee(callee)
                    && args
                        .first()
                        .is_some_and(|a| extract_simple_ident(a).is_some()))
                .then(Vec::new)
            });
            if let Some(roles) = roles {
                record_arguments(
                    tokens,
                    i + 1,
                    close_paren,
                    &roles,
                    in_loop,
                    contracts,
                    records,
                    ro_params,
                    state,
                    summary,
                );
            }

            if let Some((sig_idx, handler_idx)) = contracts.signal_register_of(callee) {
                let sig_name = args.get(sig_idx).and_then(|a| extract_simple_ident(a));
                let handler_fn = args.get(handler_idx).and_then(|a| extract_simple_ident(a));
                if let (Some(signal_name), Some(handler)) = (sig_name, handler_fn)
                    && !matches!(handler.as_str(), "SIG_IGN" | "SIG_DFL" | "SIG_ERR" | "NULL")
                {
                    summary.signal_registrations.push(SignalRegistration {
                        signal_name,
                        handler,
                        line: call_line,
                    });
                }
                i = close_paren + 1;
                continue;
            }

            if let Some((field, func_idx)) = contracts.callback_register_of(callee) {
                if let Some(target_fn) = args.get(func_idx).and_then(|a| extract_simple_ident(a)) {
                    summary
                        .callback_registrations
                        .entry(field.to_owned())
                        .or_default()
                        .insert(target_fn);
                }
                i = close_paren + 1;
                continue;
            }

            if let Some((entry_idx, arg_idx, return_tid_field)) =
                contracts.register_worker_of(callee)
            {
                let entry_fn = args.get(entry_idx).and_then(|a| extract_simple_ident(a));
                let arg_root = args.get(arg_idx).and_then(|a| extract_simple_ident(a));
                let arg_is_indexed_slot = args
                    .get(arg_idx)
                    .is_some_and(|a| arg_has_array_subscript(a))
                    || arg_root
                        .as_ref()
                        .is_some_and(|r| state.loop_fresh_allocs.contains(r));
                let assigned_lhs = (i >= 2 && tokens[i - 1].text == "=")
                    .then(|| extract_lhs_tid_key(&tokens[..i - 1]))
                    .flatten();
                let tid = match (&assigned_lhs, return_tid_field) {
                    (Some(lhs), Some(field)) => Some(format!("{lhs}.{field}")),
                    _ => None,
                };
                if let (Some(entry_function), Some(arg_root)) = (entry_fn, arg_root) {
                    if args
                        .get(arg_idx)
                        .is_some_and(|a| arg_passes_address_of_root(a))
                    {
                        state.address_taken_spawned_roots.insert(arg_root.clone());
                    }
                    state
                        .deferred_roots
                        .entry(arg_root.clone())
                        .or_default()
                        .insert((entry_function.clone(), tid.clone()));
                    if let Some(lhs) = assigned_lhs {
                        state.spawn_result_roots.insert(
                            lhs,
                            (
                                arg_root.clone(),
                                entry_function.clone(),
                                tid.clone(),
                                SpawnFailurePolarity::NullFails,
                            ),
                        );
                    }
                    summary.spawns.push(SpawnSite {
                        caller: function.to_owned(),
                        line: call_line,
                        entry_function,
                        arg_root,
                        thread_id: tid,
                        in_loop,
                        arg_is_indexed_slot,
                        detached: false,
                    });
                } else {
                    summary.unmodeled_reasons.insert(format!(
                        "unreadable register_worker arguments to `{callee}` at line {call_line}"
                    ));
                }
                i = close_paren + 1;
                continue;
            }

            if contracts.is_start_worker(callee) {
                let deferred = std::mem::take(&mut state.deferred_roots);
                let total_deferred: usize = deferred.values().map(BTreeSet::len).sum();
                let single_worker = if total_deferred == 1 {
                    deferred.iter().next().and_then(|(root, workers)| {
                        workers
                            .iter()
                            .next()
                            .map(|(entry, tid)| (root.clone(), entry.clone(), tid.clone()))
                    })
                } else {
                    None
                };
                for (root, workers) in deferred {
                    state.spawned_roots.entry(root).or_default().extend(workers);
                }
                if let Some((arg_root, entry, tid)) = single_worker
                    && i >= 2
                    && tokens[i - 1].text == "="
                    && is_ident(&tokens[i - 2].text)
                {
                    state.spawn_result_roots.insert(
                        tokens[i - 2].text.clone(),
                        (arg_root, entry, tid, SpawnFailurePolarity::NonZeroFails),
                    );
                }
                i = close_paren + 1;
                continue;
            }

            if callee == "pthread_attr_setdetachstate" && args.len() >= 2 {
                let sets_detached = args[1]
                    .iter()
                    .any(|t| t.text == "PTHREAD_CREATE_DETACHED" || t.text == "1");
                if sets_detached && let Some(attr) = extract_simple_ident(args[0]) {
                    state.detached_attrs.insert(attr);
                }
                i = close_paren + 1;
                continue;
            }

            if (callee == "pthread_once" || callee == "call_once") && args.len() >= 2 {
                if let (Some(once_ctrl), Some(init_fn)) =
                    (extract_simple_ident(args[0]), extract_simple_ident(args[1]))
                {
                    summary.once_registrations.push((once_ctrl, init_fn));
                }
                i = close_paren + 1;
                continue;
            }

            if callee == "pthread_mutex_init" && !args.is_empty() {
                if let Some(mutex) = extract_simple_ident(args[0])
                    && state.file_global_mutexes.contains(&mutex)
                    && !state.local_vars.contains(&mutex)
                    && function != "main"
                {
                    summary.global_mutex_reinits.push((mutex, call_line));
                }
                i = close_paren + 1;
                continue;
            }

            if let Some((entry_idx, arg_idx, tid_idx)) = contracts.spawn_of(callee) {
                // Skip internal spawn wrapper implementations (e.g. `flb_tp_thread_start`,
                // `flb_worker_create`, `mk_utils_worker_spawn`) which are already
                // contracted at their caller boundary.
                if contracts.is_start_worker(function) || contracts.spawn_of(function).is_some() {
                    i = close_paren + 1;
                    continue;
                }
                let entry_fn = args.get(entry_idx).and_then(|a| extract_simple_ident(a));
                let arg_root = args.get(arg_idx).and_then(|a| {
                    extract_simple_ident(a).or_else(|| is_null_ptr_arg(a).then(String::new))
                });
                let detached = callee == "pthread_create"
                    && args
                        .get(1)
                        .and_then(|a| extract_simple_ident(a))
                        .is_some_and(|attr| state.detached_attrs.contains(&attr));
                let arg_is_indexed_slot = args
                    .get(arg_idx)
                    .is_some_and(|a| arg_has_array_subscript(a))
                    || arg_root
                        .as_ref()
                        .is_some_and(|r| state.loop_fresh_allocs.contains(r));
                let tid = tid_idx
                    .and_then(|ti| args.get(ti))
                    .and_then(|a| extract_tid_key(a));
                if let (Some(entry_function), Some(arg_root)) = (entry_fn, arg_root) {
                    if args
                        .get(arg_idx)
                        .is_some_and(|a| arg_passes_address_of_root(a))
                    {
                        state.address_taken_spawned_roots.insert(arg_root.clone());
                    }
                    state
                        .spawned_roots
                        .entry(arg_root.clone())
                        .or_default()
                        .insert((entry_function.clone(), tid.clone()));
                    // If the spawn result is assigned (`ret = pthread_create(...)` or
                    // `th = flb_tp_thread_create(...)`), remember `ret -> (arg_root, entry, tid)`
                    // so `if (ret != 0)` / `if (!th)` clears that worker on the failure arm.
                    if i >= 2 && tokens[i - 1].text == "=" && is_ident(&tokens[i - 2].text) {
                        state.spawn_result_roots.insert(
                            tokens[i - 2].text.clone(),
                            (
                                arg_root.clone(),
                                entry_function.clone(),
                                tid.clone(),
                                SpawnFailurePolarity::NonZeroFails,
                            ),
                        );
                    }
                    summary.spawns.push(SpawnSite {
                        caller: function.to_owned(),
                        line: call_line,
                        entry_function,
                        arg_root,
                        thread_id: tid,
                        in_loop,
                        arg_is_indexed_slot,
                        detached,
                    });
                } else {
                    summary.unmodeled_reasons.insert(format!(
                        "unreadable spawn arguments to `{callee}` at line {call_line}"
                    ));
                }
                i = close_paren + 1;
                continue;
            }

            if let Some(tid_idx) = contracts.join_of(callee) {
                if let Some(tid) = args.get(tid_idx).and_then(|a| extract_tid_key(a)) {
                    state.record_joined_tid(tid);
                } else {
                    summary.unmodeled_reasons.insert(format!(
                        "unreadable join thread-id argument to `{callee}` at line {call_line}"
                    ));
                }
                i = close_paren + 1;
                continue;
            }

            // Channel / event-loop creation and registration bindings.
            if let Some((r_idx, w_idx, ev_idx)) = contracts
                .channel_create_of(callee)
                .or_else(|| (callee == "mk_event_channel_create").then_some((1, 2, Some(3))))
            {
                let r_key = args.get(r_idx).and_then(|a| extract_channel_key(a));
                let w_key = args.get(w_idx).and_then(|a| extract_channel_key(a));
                let ev_key = ev_idx
                    .and_then(|idx| args.get(idx))
                    .and_then(|a| extract_channel_key(a));
                if let (Some(rk), Some(wk)) = (&r_key, &w_key)
                    && rk != wk
                {
                    summary.channel_aliases.push((wk.clone(), rk.clone()));
                }
                if let (Some(rk), Some(ek)) = (&r_key, &ev_key)
                    && rk != ek
                {
                    summary.channel_aliases.push((ek.clone(), rk.clone()));
                } else if let (Some(wk), Some(ek)) = (&w_key, &ev_key)
                    && wk != ek
                {
                    summary.channel_aliases.push((ek.clone(), wk.clone()));
                }
                if let Some(ek) = ev_key {
                    state.deleted_loop_events.remove(&ek);
                }
                i = close_paren + 1;
                continue;
            }

            if callee == "mk_event_add" {
                let fd_key = args.get(1).and_then(|a| extract_channel_key(a));
                let ev_key = args.get(4).and_then(|a| extract_channel_key(a));
                if let (Some(fk), Some(ek)) = (&fd_key, &ev_key)
                    && fk != ek
                {
                    summary.channel_aliases.push((ek.clone(), fk.clone()));
                }
                if let Some(ek) = ev_key {
                    state.deleted_loop_events.remove(&ek);
                }
                i = close_paren + 1;
                continue;
            }

            if callee == "mk_event_del" {
                if let Some(ev_key) = args.get(1).and_then(|a| extract_channel_key(a)) {
                    state.deleted_loop_events.insert(ev_key);
                }
                i = close_paren + 1;
                continue;
            }

            if let Some(loop_idx) = contracts
                .event_wait_of(callee)
                .or_else(|| matches!(callee, "mk_event_wait" | "mk_event_wait_2").then_some(0))
            {
                if let Some(loop_key) = args.get(loop_idx).and_then(|a| extract_channel_key(a)) {
                    state.waited_loops.insert(loop_key);
                }
                i = close_paren + 1;
                continue;
            }

            // Directional channel/pipe SEND (`flb_pipe_w`, `mk_pipe_w`, `mk_event_inject`,
            // or contracted `channel_send`). Fail-closed: unreadable handles do not stamp.
            if let Some(ch_idx) = contracts.channel_send_of(callee).or(match callee {
                "flb_pipe_w" | "mk_pipe_w" => Some(0),
                "mk_event_inject" => Some(1),
                _ => None,
            }) {
                if let Some(ch_key) = args.get(ch_idx).and_then(|a| extract_channel_key(a)) {
                    if in_loop {
                        summary.loop_sent_channels.insert(ch_key.clone());
                    } else {
                        *summary.sent_channels.entry(ch_key.clone()).or_insert(0) += 1;
                        if !state.may_sent_channels.contains(&ch_key) {
                            for (&acc_idx, acc_may_sent) in &state.pre_send_accesses {
                                if !acc_may_sent.contains(&ch_key)
                                    && let Some(acc) = summary.accesses.get_mut(acc_idx)
                                {
                                    acc.before_send_channels.insert(ch_key.clone());
                                }
                            }
                        }
                    }
                    state.may_sent_channels.insert(ch_key);
                }
                i = close_paren + 1;
                continue;
            }

            // Directional channel/pipe RECEIVE (`flb_pipe_r`, `mk_pipe_r`, or contracted
            // `channel_recv`). Fail-closed: unreadable handles do not establish receipt.
            if let Some(ch_idx) = contracts
                .channel_recv_of(callee)
                .or_else(|| matches!(callee, "flb_pipe_r" | "mk_pipe_r").then_some(0))
            {
                if let Some(ch_key) = args.get(ch_idx).and_then(|a| extract_channel_key(a)) {
                    state.must_received_channels.insert(ch_key);
                }
                i = close_paren + 1;
                continue;
            }

            if let Some(id_idx) = contracts.static_mutex_of(callee) {
                if i >= 2
                    && tokens[i - 1].text == "="
                    && is_ident(&tokens[i - 2].text)
                    && (i < 3 || !matches!(tokens[i - 3].text.as_str(), "." | ">"))
                    && let Some(tag) = args
                        .get(id_idx)
                        .and_then(|a| extract_static_mutex_tag(a, &state.local_vars))
                {
                    state
                        .static_mutex_aliases
                        .insert(tokens[i - 2].text.clone(), format!("static_mutex::{tag}"));
                }
                i = close_paren + 1;
                continue;
            }

            if let Some(lock_idx) = contracts.lock_of(callee) {
                if let Some(lock_field) = args.get(lock_idx).and_then(|a| {
                    resolve_lock_field(a, contracts, &state.static_mutex_aliases, &state.local_vars)
                }) {
                    state.must_held_locks.insert(lock_field);
                } else {
                    summary.unmodeled_reasons.insert(format!(
                        "unreadable lock argument to `{callee}` at line {call_line}"
                    ));
                }
                i = close_paren + 1;
                continue;
            }

            if let Some(lock_idx) = contracts.unlock_of(callee) {
                if let Some(lock_field) = args.get(lock_idx).and_then(|a| {
                    resolve_lock_field(a, contracts, &state.static_mutex_aliases, &state.local_vars)
                }) {
                    state.must_held_locks.remove(&lock_field);
                } else {
                    state.must_held_locks.clear();
                    summary.unmodeled_reasons.insert(format!(
                        "unreadable unlock argument to `{callee}` at line {call_line}"
                    ));
                }
                i = close_paren + 1;
                continue;
            }

            if is_release_callee(callee)
                && let Some(target) = args.first().and_then(|a| extract_simple_ident(a))
            {
                let after_spawn = !state.live_concurrent_entries(&target).is_empty();
                summary.releases.push(ReleaseSite {
                    function: function.to_owned(),
                    line: call_line,
                    target,
                    checked_joined: state.checked_joined.clone(),
                    after_spawn,
                });
                i = close_paren + 1;
                continue;
            }
        }

        if let Some(next) = record_selection(
            tokens, i, in_loop, contracts, records, ro_params, state, summary,
        ) {
            i = next;
            continue;
        }

        // Card PARALLEL-RACE-WHOLE-OBJECT-WRITES: a store through a shared root
        // (`*ctx = other`, `ctx[0] = other`, `*(ctx + 1) = other`, or `ctx = other`
        // when `&ctx` was spawned) writes every member of the shared object.
        if is_ident(&tokens[i].text)
            && state.is_whole_object_root(&tokens[i].text)
            && is_whole_object_store_at(
                tokens,
                i,
                decl_lhs_end,
                state.address_taken_spawned_roots.contains(&tokens[i].text),
            )
        {
            let root = tokens[i].text.clone();
            record_whole_object_access(
                &root,
                tokens[i].line,
                AccessKind::Write,
                in_loop,
                state,
                summary,
            );
        }

        // File-scope mutable global access (Probe P3): unshadowed identifier
        // declared at file scope, not a call, member name, tag, or `&g`.
        if is_ident(&tokens[i].text)
            && state.file_globals.contains(&tokens[i].text)
            && !state.local_vars.contains(&tokens[i].text)
            && tokens.get(i + 1).is_none_or(|t| t.text != "(")
            && (i == 0
                || !matches!(
                    tokens[i - 1].text.as_str(),
                    "." | ">" | "&" | "struct" | "union" | "enum"
                ))
        {
            let is_write = is_write_context(tokens, i, i + 1);
            let live_worker_entries: BTreeSet<String> = state
                .spawned_roots
                .keys()
                .flat_map(|root| state.live_concurrent_entries(root))
                .collect();
            let after_spawn_before_join = !live_worker_entries.is_empty();
            let acc_idx = summary.accesses.len();
            summary.accesses.push(FieldAccess {
                function: function.to_owned(),
                line: tokens[i].line,
                root: "__global__".to_owned(),
                owner_type: Some("__global__".to_owned()),
                field: tokens[i].text.clone(),
                kind: if is_write {
                    AccessKind::Write
                } else {
                    AccessKind::Read
                },
                must_held_locks: state.must_held_locks.clone(),
                after_spawn_before_join,
                live_worker_entries,
                is_shared_root: true,
                before_send_channels: BTreeSet::new(),
                must_received_channels: state.must_received_channels.clone(),
            });
            if !in_loop {
                state
                    .pre_send_accesses
                    .insert(acc_idx, state.may_sent_channels.clone());
            }
        }

        i += 1;
    }
}

/// Record a whole-object read or write on `root` (field `*`).
fn record_whole_object_access(
    root: &str,
    line: usize,
    kind: AccessKind,
    in_loop: bool,
    state: &mut FlowState,
    summary: &mut ParallelFunctionSummary,
) {
    let live_worker_entries = state.live_concurrent_entries(root);
    let acc_idx = summary.accesses.len();
    summary.accesses.push(FieldAccess {
        function: summary.function.clone(),
        line,
        root: root.to_owned(),
        owner_type: state.var_types.get(root).cloned(),
        field: WHOLE_OBJECT_FIELD.to_owned(),
        kind,
        must_held_locks: state.must_held_locks.clone(),
        after_spawn_before_join: !live_worker_entries.is_empty(),
        live_worker_entries,
        is_shared_root: state.is_shared_root(root),
        before_send_channels: BTreeSet::new(),
        must_received_channels: state.must_received_channels.clone(),
    });
    if !in_loop {
        state
            .pre_send_accesses
            .insert(acc_idx, state.may_sent_channels.clone());
    }
}

/// Returns `true` when `arg` contains a member selection (`.` or `->`).
fn arg_has_member_selection(arg: &[Token]) -> bool {
    arg.iter().any(|t| t.text == ".")
        || arg
            .windows(2)
            .any(|pair| pair[0].text == "-" && pair[1].text == ">")
}

/// Returns `true` when `arg` passes the address of a root (`&root`, `(void *)&root`).
fn arg_passes_address_of_root(arg: &[Token]) -> bool {
    if arg_has_member_selection(arg) {
        return false;
    }
    let mut slice = arg;
    while slice.first().is_some_and(|t| t.text == "(")
        && let Some(close) = matching(slice, 0, "(", ")")
        && close + 1 < slice.len()
    {
        slice = &slice[close + 1..];
    }
    slice.first().is_some_and(|t| t.text == "&")
}

/// Extract the root identifier when a call argument passes the whole object
/// (e.g. `ctx`, `&ctx`, `(void *)ctx`, `ctx + 1`, `&ctx[i]`) without selecting
/// a member.
fn extract_passed_root(arg: &[Token]) -> Option<String> {
    if arg_has_member_selection(arg) {
        return None;
    }
    let mut slice = arg;
    loop {
        if slice
            .first()
            .is_some_and(|t| matches!(t.text.as_str(), "&" | "*"))
        {
            slice = &slice[1..];
            continue;
        }
        if slice.first().is_some_and(|t| t.text == "(")
            && let Some(close) = matching(slice, 0, "(", ")")
            && close + 1 < slice.len()
        {
            slice = &slice[close + 1..];
            continue;
        }
        break;
    }
    if slice.is_empty() || !is_ident(&slice[0].text) {
        return None;
    }
    let root = slice[0].text.as_str();
    if slice.len() == 1 {
        return Some(root.to_owned());
    }
    let after_idx = after_subscripts(slice, 1);
    if after_idx == slice.len() {
        return Some(root.to_owned());
    }
    // Pointer arithmetic `ctx + n` or `ctx - n` (excluding comparisons/logical ops).
    if matches!(slice[1].text.as_str(), "+" | "-")
        && !slice
            .iter()
            .any(|t| matches!(t.text.as_str(), "=" | "!" | "<" | ">" | "&" | "|"))
    {
        return Some(root.to_owned());
    }
    None
}

/// Returns `true` when `tokens[i]` is a store through a shared root:
/// `*ctx = other`, `ctx[0] = other`, `*(ctx + 1) = other`, `((T *)ctx)[0] = other`,
/// or `ctx = other` when `&ctx` was spawned.
fn is_whole_object_store_at(
    tokens: &[Token],
    i: usize,
    decl_lhs_end: usize,
    is_addr_spawned: bool,
) -> bool {
    if i < decl_lhs_end {
        return false;
    }
    if tokens.get(i + 1).is_some_and(|t| t.text == "(") {
        return false;
    }
    if i > 0
        && matches!(
            tokens[i - 1].text.as_str(),
            "." | ">" | "struct" | "union" | "enum"
        )
    {
        return false;
    }
    // Exclude pointer declarators (`void *ctx = arg;`, `const int *p = arg;`).
    if i >= 1 && tokens[i - 1].text == "*" {
        let mut p = i - 1;
        while p > 0
            && matches!(
                tokens[p - 1].text.as_str(),
                "*" | "const" | "volatile" | "restrict" | "__restrict" | "__restrict__"
            )
        {
            p -= 1;
        }
        if p > 0 && is_c_scalar_or_qualifier(&tokens[p - 1].text) {
            return false;
        }
    }
    let end = after_subscripts(tokens, i + 1);
    if selected_member_at(tokens, end) {
        return false;
    }
    if end != i + 1 && is_write_context(tokens, i, end) {
        return true;
    }
    if is_addr_spawned && is_write_context(tokens, i, i + 1) {
        return true;
    }
    written_through(tokens, i, end)
}

/// The arguments the walker gives a synchronisation or registration role when
/// `callee` has one: it reads those handles and no other argument.
fn modelled_arguments(contracts: &ParallelContractTable, callee: &str) -> Option<Vec<usize>> {
    if let Some((signal, handler)) = contracts.signal_register_of(callee) {
        return Some(vec![signal, handler]);
    }
    if let Some((_, function)) = contracts.callback_register_of(callee) {
        return Some(vec![function]);
    }
    if let Some((entry, argument, _)) = contracts.register_worker_of(callee) {
        return Some(vec![entry, argument]);
    }
    if contracts.is_start_worker(callee) {
        return Some(vec![0]);
    }
    if let Some((entry, argument, tid)) = contracts.spawn_of(callee) {
        return Some([entry, argument].into_iter().chain(tid).collect());
    }
    if let Some((read, write, event)) = contracts
        .channel_create_of(callee)
        .or_else(|| (callee == "mk_event_channel_create").then_some((1, 2, Some(3))))
    {
        return Some([read, write].into_iter().chain(event).collect());
    }
    match callee {
        "mk_event_add" => return Some(vec![1, 4]),
        "mk_event_del" | "mk_event_inject" => return Some(vec![1]),
        "mk_event_wait" | "mk_event_wait_2" | "flb_pipe_w" | "mk_pipe_w" | "flb_pipe_r"
        | "mk_pipe_r" => return Some(vec![0]),
        _ => {}
    }
    contracts
        .join_of(callee)
        .or_else(|| contracts.event_wait_of(callee))
        .or_else(|| contracts.channel_send_of(callee))
        .or_else(|| contracts.channel_recv_of(callee))
        .or_else(|| contracts.lock_of(callee))
        .or_else(|| contracts.unlock_of(callee))
        .or_else(|| contracts.static_mutex_of(callee))
        .map(|handle| vec![handle])
}

/// Record the member selections in the arguments between `open` and `close`
/// but for those in `roles`. The operand of `sizeof` is not evaluated unless a
/// variable array type stands in it.
#[allow(clippy::too_many_arguments)]
fn record_arguments(
    tokens: &[Token],
    open: usize,
    close: usize,
    roles: &[usize],
    in_loop: bool,
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
    ro_params: &ReadOnlyParamTable,
    state: &mut FlowState,
    summary: &mut ParallelFunctionSummary,
) {
    let (mut argument, mut depth, mut at) = (0usize, 0usize, open + 1);
    while at < close {
        match tokens[at].text.as_str() {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            "," if depth == 0 => argument += 1,
            "sizeof" => {
                let end = after_size_operand(tokens, at + 1);
                if !arg_has_array_subscript(&tokens[at + 1..end]) {
                    at = end;
                    continue;
                }
            }
            _ => {}
        }
        at = (!roles.contains(&argument))
            .then(|| {
                record_selection(
                    tokens, at, in_loop, contracts, records, ro_params, state, summary,
                )
            })
            .flatten()
            .unwrap_or(at + 1);
    }
}

/// The index after the operand of `sizeof` at `at`: `( .. )`, or a place whose
/// parentheses were dropped as redundant.
fn after_size_operand(tokens: &[Token], at: usize) -> usize {
    if tokens.get(at).is_some_and(|t| t.text == "(") {
        return matching(tokens, at, "(", ")").map_or(at, |close| close + 1);
    }
    let mut end = at;
    if tokens.get(at).is_some_and(|t| is_ident(&t.text)) {
        end = at + 1;
        loop {
            end = after_subscripts(tokens, end);
            match tokens.get(end).and_then(|_| selected_member(tokens, end)) {
                Some((_, after)) => end = after,
                None => break,
            }
        }
    }
    end
}

/// Record the member selection that stands at `i`, if one does, and give the
/// index to go on from.
#[allow(clippy::too_many_arguments)]
fn record_selection(
    tokens: &[Token],
    i: usize,
    in_loop: bool,
    contracts: &ParallelContractTable,
    records: &RecordMemberTable,
    ro_params: &ReadOnlyParamTable,
    state: &mut FlowState,
    summary: &mut ParallelFunctionSummary,
) -> Option<usize> {
    // `root -> field` (the lexer emits `-`, `>`) or `root . field`.
    if is_ident(&tokens[i].text)
        && let Some((field, after)) = tokens
            .get(i + 1)
            .and_then(|_| selected_member(tokens, i + 1))
    {
        let root = tokens[i].text.as_str();
        if tokens.get(after).is_some_and(|t| t.text == "(") {
            // Member function-pointer call (`ctx->callback(...)`): resolved
            // against the program's registrations (fail-closed if unresolved).
            summary
                .callback_calls
                .push((field.to_owned(), tokens[i].line));
        }
        let (_, subscript_count) = count_subscripts(tokens, after);
        let decl_class = records.classify_member(
            state.var_types.get(root).map(String::as_str),
            field,
            subscript_count,
        );
        let (kinds, cause) = match member_use(tokens, i, after, decl_class, contracts, ro_params) {
            MemberUse::Accesses(kinds) => (kinds, None),
            MemberUse::Unread(cause) => (Vec::new(), Some(cause)),
        };
        if let Some(cause) = cause {
            summary.unread_accesses.insert(UnreadAccess {
                line: tokens[i].line,
                field: field.to_owned(),
                parent_member: None,
                resolved_path: None,
                cause,
                kind: AccessKind::Read,
                may_be_shared: state.is_shared_root(root),
                owner_types: state.var_types.get(root).cloned().into_iter().collect(),
                after_spawn_before_join: !state.live_concurrent_entries(root).is_empty(),
                must_held_locks: state.must_held_locks.clone(),
            });
        }
        let bitfield_unit =
            records.bitfield_unit(state.var_types.get(root).map(String::as_str), field);
        for kind in kinds {
            let live_worker_entries = state.live_concurrent_entries(root);
            let acc_idx = summary.accesses.len();
            summary.accesses.push(FieldAccess {
                function: summary.function.clone(),
                line: tokens[i].line,
                root: root.to_owned(),
                owner_type: state.var_types.get(root).cloned(),
                field: field.to_owned(),
                kind,
                must_held_locks: state.must_held_locks.clone(),
                after_spawn_before_join: !live_worker_entries.is_empty(),
                live_worker_entries: live_worker_entries.clone(),
                is_shared_root: state.is_shared_root(root),
                before_send_channels: BTreeSet::new(),
                must_received_channels: state.must_received_channels.clone(),
            });
            if !in_loop {
                state
                    .pre_send_accesses
                    .insert(acc_idx, state.may_sent_channels.clone());
            }
            if let Some(unit) = bitfield_unit {
                let unit_acc_idx = summary.accesses.len();
                summary.accesses.push(FieldAccess {
                    function: summary.function.clone(),
                    line: tokens[i].line,
                    root: root.to_owned(),
                    owner_type: state.var_types.get(root).cloned(),
                    field: format!("__bitfield_unit_{unit}"),
                    kind,
                    must_held_locks: state.must_held_locks.clone(),
                    after_spawn_before_join: !live_worker_entries.is_empty(),
                    live_worker_entries,
                    is_shared_root: state.is_shared_root(root),
                    before_send_channels: BTreeSet::new(),
                    must_received_channels: state.must_received_channels.clone(),
                });
                if !in_loop {
                    state
                        .pre_send_accesses
                        .insert(unit_acc_idx, state.may_sent_channels.clone());
                }
            }
        }
        return Some(after);
    }

    // Any other member selection: `)->f`, `].f`, or the tail of a chain.
    let (field, after) = selected_member(tokens, i)?;
    let start = base_start(tokens, i)?;
    // The walker has still to see the name of a member that is called.
    let next = if tokens.get(after).is_some_and(|t| t.text == "(") {
        after - 1
    } else {
        after
    };
    if only_compared(tokens, start, contracts, ro_params) {
        return Some(next);
    }
    let base = &tokens[start..i];
    let calls = base
        .windows(2)
        .any(|pair| (is_ident(&pair[0].text) || pair[0].text == ")") && pair[1].text == "(");
    let roots: Vec<&str> = (0..base.len())
        .filter(|at| {
            is_ident(&base[*at].text)
                && (*at == 0 || !matches!(base[at - 1].text.as_str(), "." | ">"))
        })
        .map(|at| base[at].text.as_str())
        .collect();
    // The types the base spells or its shared variables have.
    let mut owner_types: BTreeSet<String> = base
        .windows(2)
        .filter(|pair| matches!(pair[0].text.as_str(), "struct" | "union"))
        .map(|pair| format!("{} {}", pair[0].text, pair[1].text))
        .collect();
    let mut untyped = calls;
    for root in roots.iter().filter(|root| state.is_shared_root(root)) {
        match state.var_types.get(*root) {
            Some(ty) => {
                owner_types.insert(ty.clone());
            }
            None => untyped |= owner_types.is_empty(),
        }
    }
    if untyped {
        owner_types.clear();
    }
    let (_, subscript_count) = count_subscripts(tokens, after);
    let chained_decl_class = records.classify_member(None, field, subscript_count);
    let (cause, kind) = match member_use(
        tokens,
        start,
        after,
        chained_decl_class,
        contracts,
        ro_params,
    ) {
        MemberUse::Accesses(kinds) if kinds.contains(&AccessKind::Write) => {
            (UnreadCause::Base, AccessKind::Write)
        }
        MemberUse::Accesses(kinds) if kinds.contains(&AccessKind::WriteThrough) => {
            (UnreadCause::Base, AccessKind::WriteThrough)
        }
        MemberUse::Accesses(kinds) if kinds.contains(&AccessKind::AddressPassed) => {
            (UnreadCause::Base, AccessKind::AddressPassed)
        }
        MemberUse::Unread(cause) => (cause, AccessKind::Read),
        _ => (UnreadCause::Base, AccessKind::Read),
    };
    let live = |root: &str| !state.live_concurrent_entries(root).is_empty();
    let parent_member = (!calls)
        .then(|| {
            base.last()
                .filter(|tok| is_ident(&tok.text))
                .map(|tok| tok.text.clone())
        })
        .flatten();
    let sep_is_arrow = tokens[i].text == "-";
    let resolved_path = (cause == UnreadCause::Base)
        .then(|| resolve_chain_object_path(base, sep_is_arrow, field, state, records))
        .flatten();
    summary.unread_accesses.insert(UnreadAccess {
        line: tokens[i].line,
        field: field.to_owned(),
        parent_member,
        resolved_path,
        cause,
        kind,
        may_be_shared: calls || roots.iter().any(|root| state.is_shared_root(root)),
        owner_types,
        after_spawn_before_join: roots.iter().any(|root| live(root))
            || (calls && state.spawned_roots.keys().any(|root| live(root))),
        must_held_locks: state.must_held_locks.clone(),
    });
    Some(next)
}

fn canonical_record_type<'a>(ty: &'a str, records: &'a RecordMemberTable) -> &'a str {
    let mut cur = ty;
    for _ in 0..8 {
        match records.aliases.get(cur) {
            Some(next) if next != cur => cur = next.as_str(),
            _ => break,
        }
    }
    cur
}

fn record_types_compatible(a: &str, b: &str, records: &RecordMemberTable) -> bool {
    a == b || canonical_record_type(a, records) == canonical_record_type(b, records)
}

/// Parse a simple C record pointer cast `(struct Tag *)`, `(union Tag *)`, or
/// `(typedef_name *)` (with optional `const`/`volatile`/`restrict` qualifiers).
/// Rejects scalar casts (`(void *)`, `(char *)`, `(int *)`), double pointers,
/// and any other form (fail-closed).
fn parse_simple_record_ptr_cast(cast_tokens: &[Token]) -> Option<String> {
    let mut s = cast_tokens;
    let is_qual = |t: &Token| {
        matches!(
            t.text.as_str(),
            "const" | "volatile" | "restrict" | "__restrict" | "__restrict__"
        )
    };
    while s.first().is_some_and(is_qual) {
        s = &s[1..];
    }
    while s.last().is_some_and(is_qual) {
        s = &s[..s.len() - 1];
    }
    if s.last().is_none_or(|t| t.text != "*") {
        return None;
    }
    s = &s[..s.len() - 1];
    if s.last().is_some_and(|t| t.text == "*") {
        return None;
    }
    while s.last().is_some_and(is_qual) {
        s = &s[..s.len() - 1];
    }
    match s {
        [kw, tag] if matches!(kw.text.as_str(), "struct" | "union") && is_ident(&tag.text) => {
            Some(format!("{} {}", kw.text, tag.text))
        }
        [ty] if is_ident(&ty.text) && !is_c_scalar_or_qualifier(&ty.text) => Some(ty.text.clone()),
        _ => None,
    }
}

/// Resolve a chained, element, or compatible-cast member base (`p->a->f`,
/// `p->in.f`, `p->a[i].f`, `((struct job *) arg)->a->f`) rooted at a known
/// variable to a canonical structured object path (card
/// PARALLEL-RACE-UNREAD-BASE-PRECISION).
///
/// Returns `None` (fail-closed `Unknown`) for genuinely unreadable bases:
/// pointer arithmetic `(p + 1)->f`, function calls `f(p)->x`, conditionals
/// `(c ? p : q)->x`, direct root subscripts `p[i].x`, or casts between
/// incompatible record types.
fn resolve_chain_object_path(
    base: &[Token],
    sep_is_arrow: bool,
    field: &str,
    state: &FlowState,
    records: &RecordMemberTable,
) -> Option<String> {
    if base.is_empty() {
        return None;
    }
    let mut pos = if is_ident(&base[0].text) {
        1usize
    } else if base[0].text == "("
        && let Some(outer_close) = matching(base, 0, "(", ")")
    {
        let inner = &base[1..outer_close];
        if inner.first().is_some_and(|t| t.text == "(")
            && let Some(cast_close) = matching(inner, 0, "(", ")")
        {
            let cast_ty = parse_simple_record_ptr_cast(&inner[1..cast_close])?;
            let mut operand = &inner[cast_close + 1..];
            while operand.len() >= 2
                && operand.first().is_some_and(|t| t.text == "(")
                && operand.last().is_some_and(|t| t.text == ")")
                && matching(operand, 0, "(", ")") == Some(operand.len() - 1)
            {
                operand = &operand[1..operand.len() - 1];
            }
            if operand.len() != 1 || !is_ident(&operand[0].text) {
                return None;
            }
            let root = operand[0].text.as_str();
            if let Some(existing_ty) = state.var_types.get(root)
                && !record_types_compatible(existing_ty, &cast_ty, records)
            {
                return None;
            }
            outer_close + 1
        } else {
            return None;
        }
    } else {
        return None;
    };

    // Direct root subscript (`ctx[0].count`) stays fail-closed: the root may
    // point into an array of distinct objects not covered by `&ctx->lock`.
    if base.get(pos).is_some_and(|t| t.text == "[") {
        return None;
    }

    let mut path = String::new();
    while pos < base.len() {
        let step_arrow = base[pos].text == "-";
        let (seg_field, after_seg) = selected_member(base, pos)?;
        if !path.is_empty() {
            path.push_str(if step_arrow { "->" } else { "." });
        }
        path.push_str(seg_field);
        let (after_subs, sub_count) = count_subscripts(base, after_seg);
        for _ in 0..sub_count {
            path.push_str("[*]");
        }
        pos = after_subs;
    }

    if path.is_empty() {
        path.push_str(field);
    } else {
        path.push_str(if sep_is_arrow { "->" } else { "." });
        path.push_str(field);
    }

    Some(path)
}

/// What the expression around `root->field` does to the member.
#[derive(Clone, Debug, PartialEq, Eq)]
enum MemberUse {
    /// No access at all when empty.
    Accesses(Vec<AccessKind>),
    Unread(UnreadCause),
}

/// What an operator token after some other token is applied to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Preceding {
    /// Nothing, an operator, a cast or a controlling expression: a `*` or `&`
    /// that follows is unary.
    Operator,
    /// The end of a value: a `*` or `&` that follows is binary.
    Value,
    /// `(name)`: a cast or a value.
    Unclear,
}

/// The index of the bracket that opens what `close` closes.
fn opening(tokens: &[Token], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    (0..=close).rev().find(|at| {
        match tokens[*at].text.as_str() {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0
    })
}

/// What ends right before `at`.
fn preceding(tokens: &[Token], at: usize) -> Preceding {
    let Some(last) = at.checked_sub(1) else {
        return Preceding::Operator;
    };
    match tokens[last].text.as_str() {
        "]" => Preceding::Value,
        ")" => {
            let Some(open) = opening(tokens, last) else {
                return Preceding::Unclear;
            };
            if let Some(before) = open.checked_sub(1) {
                match tokens[before].text.as_str() {
                    "if" | "while" | "for" | "switch" => return Preceding::Operator,
                    "sizeof" => return Preceding::Value,
                    text if is_ident(text) || matches!(text, ")" | "]") => {
                        return Preceding::Value;
                    }
                    _ => {}
                }
            }
            let held = &tokens[open + 1..last];
            if held.last().is_some_and(|t| t.text == "*")
                || held.iter().any(|t| {
                    crate::composable_syntax::is_c_keyword(t.text.as_str()) && t.text != "sizeof"
                })
            {
                Preceding::Operator
            } else if matches!(held, [name] if is_ident(&name.text)) {
                Preceding::Unclear
            } else {
                Preceding::Value
            }
        }
        // `x++ * y`: the operator is a postfix one.
        sign @ ("+" | "-") if last >= 1 && tokens[last - 1].text == sign => {
            preceding(tokens, last - 1)
        }
        text if is_ident(text)
            || text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '"' | '\'')) =>
        {
            Preceding::Value
        }
        _ => Preceding::Operator,
    }
}

/// Whether the operand at `start` has its address taken; `None` when a cast
/// cannot be told from a value. `a && b` and `a & b` read `b`.
fn address_taken(tokens: &[Token], start: usize) -> Option<bool> {
    let signs = tokens[..start]
        .iter()
        .rev()
        .take_while(|t| t.text == "&")
        .count();
    match signs {
        0 => Some(false),
        1 => match preceding(tokens, start - 1) {
            Preceding::Operator => Some(true),
            Preceding::Value => Some(false),
            Preceding::Unclear => None,
        },
        more => Some(more % 2 == 1),
    }
}

/// The index after the subscripts that stand at `at`, and how many `[...]`
/// subscript groups were skipped.
fn count_subscripts(tokens: &[Token], mut at: usize) -> (usize, usize) {
    let mut count = 0usize;
    while tokens.get(at).is_some_and(|t| t.text == "[")
        && let Some(close) = matching(tokens, at, "[", "]")
    {
        at = close + 1;
        count += 1;
    }
    (at, count)
}

/// The index after the subscripts that stand at `at`.
fn after_subscripts(tokens: &[Token], at: usize) -> usize {
    count_subscripts(tokens, at).0
}

fn is_dereferenced(tokens: &[Token], start: usize) -> bool {
    start >= 1
        && tokens[start - 1].text == "*"
        && preceding(tokens, start - 1) == Preceding::Operator
}

/// What stands around the operand `start..end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Around {
    /// The parentheses `(` .. `)` of a grouped expression.
    Group(usize, usize),
    /// The arguments of a call.
    Call,
    /// `(name)( .. )`: the operand of a cast or the arguments of a call.
    Unclear(usize, usize),
    /// `sizeof ( .. )`.
    Unevaluated,
    /// A controlling expression, an initializer, an index, the statement.
    Other,
}

/// The nearest bracket around `start..end`.
fn around(tokens: &[Token], start: usize, end: usize) -> Around {
    let mut at = start;
    while let Some(last) = at.checked_sub(1) {
        match tokens[last].text.as_str() {
            ")" | "]" | "}" => match opening(tokens, last) {
                Some(open) => at = open,
                None => return Around::Other,
            },
            "(" => {
                let Some(close) = matching(tokens, last, "(", ")") else {
                    return Around::Other;
                };
                if close < end {
                    return Around::Other;
                }
                return match last.checked_sub(1).map(|at| tokens[at].text.as_str()) {
                    Some("if" | "while" | "for" | "switch") => Around::Other,
                    Some("sizeof") => Around::Unevaluated,
                    Some(text) if is_ident(text) || text == "]" => Around::Call,
                    Some(")") => match preceding(tokens, last) {
                        Preceding::Operator => Around::Group(last, close),
                        Preceding::Value => Around::Call,
                        Preceding::Unclear => Around::Unclear(last, close),
                    },
                    _ => Around::Group(last, close),
                };
            }
            "[" | "{" | ";" => return Around::Other,
            _ => at = last,
        }
    }
    Around::Other
}

/// The start of the casts before the unary expression at `start`, where
/// `(name)` is one.
fn before_casts(tokens: &[Token], mut start: usize) -> usize {
    while start >= 1
        && tokens[start - 1].text == ")"
        && preceding(tokens, start) != Preceding::Value
        && let Some(open) = opening(tokens, start - 1)
        && !open
            .checked_sub(1)
            .is_some_and(|at| matches!(tokens[at].text.as_str(), "if" | "while" | "for" | "switch"))
    {
        start = open;
    }
    start
}

/// The use of the member selected at `start..after` (`root->field`).
fn member_use(
    tokens: &[Token],
    start: usize,
    after: usize,
    decl_class: MemberDeclClass,
    contracts: &ParallelContractTable,
    ro_params: &ReadOnlyParamTable,
) -> MemberUse {
    let end = after_subscripts(tokens, after);
    let subscripted = end != after;
    let next = |at: usize| tokens.get(at).map(|t| t.text.as_str());
    let selects = selected_member_at(tokens, end);
    match address_taken(tokens, start) {
        None => return MemberUse::Unread(UnreadCause::UnclearOperand),
        // `&p->in.f` is the address of what a later step selects; `&p->q->f`
        // reads `q` to get there.
        Some(true) if selects => {
            let loads = !subscripted && next(end) == Some("-");
            return MemberUse::Accesses(if loads {
                vec![AccessKind::Read]
            } else {
                Vec::new()
            });
        }
        Some(true) if next(end) != Some("(") => {
            return address_use(tokens, start - 1, end, subscripted, contracts, ro_params);
        }
        _ => {}
    }
    if selects || next(end) == Some("(") {
        return MemberUse::Accesses(vec![AccessKind::Read]);
    }
    let written = is_write_context(tokens, start, end);
    if subscripted && written {
        return MemberUse::Accesses(vec![AccessKind::WriteThrough]);
    }
    // `*p->f++ = 1`: the operator belongs to the member, the write does not.
    let stepped = matches!(
        (next(end), next(end + 1)),
        (Some("+"), Some("+")) | (Some("-"), Some("-"))
    );
    let own = if written && (stepped || !is_dereferenced(tokens, before_casts(tokens, start))) {
        AccessKind::Write
    } else {
        AccessKind::Read
    };
    let end_after_step = if stepped { end + 2 } else { end };
    let through = written_through(tokens, start, end_after_step);
    if own == AccessKind::Write || through {
        let mut kinds = Vec::new();
        if own == AccessKind::Write || !through {
            kinds.push(own);
        }
        if through {
            kinds.push(AccessKind::WriteThrough);
        }
        return MemberUse::Accesses(kinds);
    }
    // Value-use context: classify array-member decay and mutating/escaping uses
    // via `qcore_core::parallel_race::array_member_value_use`.
    let value_ctx = classify_value_use_context(tokens, start, end, contracts, ro_params);
    match array_member_value_use(decl_class, value_ctx) {
        ArrayDecayOutcome::NoAccess => MemberUse::Accesses(Vec::new()),
        ArrayDecayOutcome::Access(kind) => MemberUse::Accesses(vec![kind]),
        ArrayDecayOutcome::KeptAddress => MemberUse::Unread(UnreadCause::KeptAddress),
    }
}

/// Returns `true` when `start` sits on the RHS of a pointer variable
/// declaration (`int *q = ctx->buf`, `void *p = ctx->buf`).
fn is_pointer_binding_rhs(tokens: &[Token], start: usize) -> bool {
    if start == 0 || tokens[start - 1].text != "=" {
        return false;
    }
    // Exclude `==`, `!=`, `<=`, `>=`.
    if start >= 2
        && matches!(
            tokens[start - 2].text.as_str(),
            "=" | "!" | "<" | ">" | "+" | "-" | "*" | "/" | "%" | "&" | "|" | "^"
        )
    {
        return false;
    }
    // Walk back to the start of the statement/declaration.
    let mut stmt_start = start - 1;
    while stmt_start > 0 && !matches!(tokens[stmt_start - 1].text.as_str(), ";" | "{" | "}") {
        stmt_start -= 1;
    }
    let lhs = &tokens[stmt_start..start - 1];
    if lhs.len() < 3 {
        return false;
    }
    // Pointer declarator: ends with an identifier preceded by `*` (e.g. `int *q`,
    // `const char *p`, `struct foo *q`), and does not contain `->` or `.` on LHS.
    let mut depth = 0usize;
    let mut saw_star = false;
    for tok in lhs {
        match tok.text.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "*" if depth == 0 => saw_star = true,
            "." | ">" if depth == 0 => return false,
            _ => {}
        }
    }
    saw_star && lhs.last().is_some_and(|t| is_ident(&t.text))
}

/// Classify the syntactic value-use context around `start..end` when the member
/// is not directly written, written-through, `&`-taken, member-selected, or
/// called (`QCore.ParallelRace.ValueUseContext`).
fn classify_value_use_context(
    tokens: &[Token],
    start: usize,
    end: usize,
    contracts: &ParallelContractTable,
    ro_params: &ReadOnlyParamTable,
) -> ValueUseContext {
    let next = |at: usize| tokens.get(at).map(|t| t.text.as_str());
    let (mut s, mut e, mut cast_to_ptr) = (start, end, false);
    loop {
        let uncast = before_casts(tokens, s);
        if uncast != s {
            if tokens[uncast..s].iter().any(|t| t.text == "*") {
                cast_to_ptr = true;
            }
            s = uncast;
        }
        if s >= 1 && tokens[s - 1].text == "sizeof" {
            return ValueUseContext::Unevaluated;
        }
        if is_dereferenced(tokens, s) {
            return ValueUseContext::DereferencedRead;
        }
        if is_comparison(tokens, s, e) {
            return ValueUseContext::AddressComparison;
        }
        let first = matches!(
            s.checked_sub(1).map(|at| tokens[at].text.as_str()),
            Some("(" | ",")
        );
        let whole = first && matches!(next(e), Some(")" | ","));
        match around(tokens, s, e) {
            Around::Unevaluated => return ValueUseContext::Unevaluated,
            Around::Call => {
                if let Some((callee, arg_idx)) = enclosing_call_arg(tokens, s) {
                    if matches!(
                        (callee, arg_idx),
                        ("memset" | "bzero" | "memcpy" | "memmove", 0)
                    ) {
                        return ValueUseContext::MutatingMemOp;
                    }
                    if whole {
                        if matches!(
                            (callee, arg_idx),
                            ("memcpy" | "memmove", 1) | ("memcmp", 0 | 1)
                        ) || contracts.is_read_only_param(callee, arg_idx)
                            || ro_params.is_read_only(callee, arg_idx)
                        {
                            return ValueUseContext::ReadOnlyCallArg;
                        }
                        return ValueUseContext::UnmodeledCallArg;
                    }
                }
                return if cast_to_ptr {
                    ValueUseContext::PointerEscape
                } else {
                    ValueUseContext::PlainValue
                };
            }
            Around::Group(open, close) if open + 1 == s && close == e => {
                (s, e) = (open, close + 1);
            }
            _ => {
                if cast_to_ptr || is_pointer_binding_rhs(tokens, s) {
                    return ValueUseContext::PointerEscape;
                }
                return ValueUseContext::PlainValue;
            }
        }
    }
}

fn selected_member_at(tokens: &[Token], at: usize) -> bool {
    at < tokens.len() && selected_member(tokens, at).is_some()
}

/// Whether the value of `start..end`, or a sum it stands in, is dereferenced
/// and written: `*v = 1`, `*(v + 1) = 1`, `((char *) v)[0] = 1`.
fn written_through(tokens: &[Token], start: usize, end: usize) -> bool {
    let (mut start, mut end, mut dereferenced) = (start, end, false);
    loop {
        start = before_casts(tokens, start);
        while is_dereferenced(tokens, start) {
            dereferenced = true;
            start = before_casts(tokens, start - 1);
        }
        if dereferenced && is_write_context(tokens, start, end) {
            return true;
        }
        let (Around::Group(open, close) | Around::Unclear(open, close)) =
            around(tokens, start, end)
        else {
            return false;
        };
        start = open;
        end = after_subscripts(tokens, close + 1);
        dereferenced |= end != close + 1;
        if dereferenced && is_write_context(tokens, start, end) {
            return true;
        }
    }
}

/// Locate the enclosing direct call `(callee_name, arg_index)` for an argument
/// starting at `start`.
fn enclosing_call_arg(tokens: &[Token], start: usize) -> Option<(&str, usize)> {
    let mut depth = 0usize;
    let mut commas = 0usize;
    let mut at = start;
    while let Some(prev) = at.checked_sub(1) {
        match tokens[prev].text.as_str() {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" if depth > 0 => depth -= 1,
            "," if depth == 0 => commas += 1,
            "(" if depth == 0 => {
                let callee = prev
                    .checked_sub(1)
                    .map(|idx| tokens[idx].text.as_str())
                    .filter(|s| is_ident(s))?;
                return Some((callee, commas));
            }
            ";" | "{" => return None,
            _ => {}
        }
        at = prev;
    }
    None
}

/// The use of an address: `sign` is the `&`, `end` follows its operand.
fn address_use(
    tokens: &[Token],
    sign: usize,
    end: usize,
    subscripted: bool,
    contracts: &ParallelContractTable,
    ro_params: &ReadOnlyParamTable,
) -> MemberUse {
    let next = |at: usize| tokens.get(at).map(|t| t.text.as_str());
    let (mut start, mut end, mut cast) = (sign, end, false);
    loop {
        let uncast = before_casts(tokens, start);
        cast |= uncast != start;
        start = uncast;
        if is_dereferenced(tokens, start) {
            // `*&p->f` is the member; an element or a cast of it is a part.
            let mut place = (start - 1, end);
            while let Around::Group(open, close) = around(tokens, place.0, place.1)
                && open + 1 == place.0
                && close == place.1
            {
                place = (open, close + 1);
            }
            let written = is_write_context(tokens, place.0, place.1)
                || written_through(tokens, place.0, place.1);
            let whole = !subscripted && !cast;
            return MemberUse::Accesses(vec![match (written, whole) {
                (true, true) if is_write_context(tokens, place.0, place.1) => AccessKind::Write,
                (true, _) => AccessKind::WriteThrough,
                (false, _) => AccessKind::Read,
            }]);
        }
        if is_comparison(tokens, start, end) {
            // `&p->a[i]` may read a pointer `a`.
            return if subscripted {
                MemberUse::Unread(UnreadCause::KeptAddress)
            } else {
                MemberUse::Accesses(Vec::new())
            };
        }
        let first = matches!(
            start.checked_sub(1).map(|at| tokens[at].text.as_str()),
            Some("(" | ",")
        );
        let whole = first && matches!(next(end), Some(")" | ","));
        match around(tokens, start, end) {
            Around::Call if whole => {
                if let Some((callee, arg_idx)) = enclosing_call_arg(tokens, start) {
                    if is_synchronizing_or_atomic_address_arg(callee, arg_idx) {
                        return MemberUse::Accesses(if subscripted {
                            vec![AccessKind::Read]
                        } else {
                            Vec::new()
                        });
                    }
                    if is_readonly_sync_or_atomic_arg(callee, arg_idx)
                        || contracts.is_read_only_param(callee, arg_idx)
                        || ro_params.is_read_only(callee, arg_idx)
                    {
                        return MemberUse::Accesses(vec![AccessKind::Read]);
                    }
                }
                return MemberUse::Accesses(vec![AccessKind::AddressPassed]);
            }
            Around::Unevaluated => return MemberUse::Accesses(Vec::new()),
            Around::Group(open, close) if open + 1 == start && close == end => {
                (start, end) = (open, close + 1);
                // `(&p->f)[0] = 1` and `(&p->in)->f`, whose step is recorded.
                let element = after_subscripts(tokens, end);
                if element != end {
                    return MemberUse::Accesses(vec![
                        if is_write_context(tokens, start, element) {
                            AccessKind::WriteThrough
                        } else {
                            AccessKind::Read
                        },
                    ]);
                }
                if selected_member_at(tokens, end) {
                    return MemberUse::Accesses(Vec::new());
                }
            }
            _ => return MemberUse::Unread(UnreadCause::KeptAddress),
        }
    }
}

/// Whether `start..end` is a whole operand of `==` or `!=`.
fn is_comparison(tokens: &[Token], start: usize, end: usize) -> bool {
    let next = |at: usize| tokens.get(at).map(|t| t.text.as_str());
    let before = start >= 2
        && tokens[start - 1].text == "="
        && matches!(tokens[start - 2].text.as_str(), "=" | "!");
    let after = matches!((next(end), next(end + 1)), (Some("=" | "!"), Some("=")));
    let ends = matches!(
        next(end),
        None | Some(")" | "," | ";" | "?" | ":" | "&" | "|")
    );
    let begins = start.checked_sub(1).is_none_or(|at| {
        matches!(
            tokens[at].text.as_str(),
            "(" | "," | "&" | "|" | "?" | ":" | "=" | "!" | "return"
        )
    });
    before && ends || after && begins
}

/// Whether the operand at `start` is `&name->a.b` in a comparison or
/// synchronizing/atomic address argument: it reads no member.
fn only_compared(
    tokens: &[Token],
    start: usize,
    contracts: &ParallelContractTable,
    ro_params: &ReadOnlyParamTable,
) -> bool {
    if address_taken(tokens, start) != Some(true) || !is_ident(&tokens[start].text) {
        return false;
    }
    let Some((_, mut end)) = tokens
        .get(start + 1)
        .and_then(|_| selected_member(tokens, start + 1))
    else {
        return false;
    };
    while tokens.get(end).is_some_and(|t| t.text == ".")
        && let Some((_, after)) = selected_member(tokens, end)
    {
        end = after;
    }
    !selected_member_at(tokens, end)
        && !matches!(tokens.get(end).map(|t| t.text.as_str()), Some("[" | "("))
        && address_use(tokens, start - 1, end, false, contracts, ro_params)
            == MemberUse::Accesses(Vec::new())
}

/// The member and the index after it when a selection stands at `at`.
fn selected_member(tokens: &[Token], at: usize) -> Option<(&str, usize)> {
    let name = match tokens[at].text.as_str() {
        "." => at + 1,
        "-" if tokens.get(at + 1).is_some_and(|t| t.text == ">") => at + 2,
        _ => return None,
    };
    let field = tokens.get(name).filter(|t| is_ident(&t.text))?;
    Some((field.text.as_str(), name + 1))
}

/// The first token of the postfix expression that ends before `end`. `None`
/// when nothing stands there: `.f = 1` is a designator, no access.
fn base_start(tokens: &[Token], end: usize) -> Option<usize> {
    let mut at = end;
    loop {
        let last = at.checked_sub(1)?;
        let start = match tokens[last].text.as_str() {
            close @ (")" | "]") => {
                let open = if close == ")" { "(" } else { "[" };
                let mut depth = 0usize;
                let opener = (0..=last).rev().find(|k| {
                    match tokens[*k].text.as_str() {
                        text if text == close => depth += 1,
                        text if text == open => depth -= 1,
                        _ => {}
                    }
                    depth == 0
                });
                // An unmatched bracket is still a base that is not read.
                let Some(opener) = opener else {
                    return Some(0);
                };
                let applied = opener.checked_sub(1).is_some_and(|before| {
                    is_ident(&tokens[before].text)
                        || matches!(tokens[before].text.as_str(), ")" | "]")
                });
                if applied {
                    at = opener;
                    continue;
                }
                opener
            }
            text if is_ident(text) => last,
            _ => return None,
        };
        at = match start
            .checked_sub(1)
            .map(|before| tokens[before].text.as_str())
        {
            Some(".") => start - 1,
            Some(">") if start >= 2 && tokens[start - 2].text == "-" => start - 2,
            _ => return Some(start),
        };
    }
}

fn is_write_context(tokens: &[Token], start: usize, after: usize) -> bool {
    // Prefix `++` / `--`
    if start >= 2
        && ((tokens[start - 2].text == "+" && tokens[start - 1].text == "+")
            || (tokens[start - 2].text == "-" && tokens[start - 1].text == "-"))
    {
        return true;
    }
    let direct = tokens
        .get(after)
        .map(|t| t.text.as_str())
        .is_some_and(|next| {
            let next2 = tokens.get(after + 1).map(|t| t.text.as_str());
            let shifted = tokens.get(after + 2).is_some_and(|t| t.text == "=");
            match (next, next2) {
                ("<", Some("<")) | (">", Some(">")) => shifted, // `<<=`, `>>=`
                ("=", Some("=")) => false,                      // `==`
                ("=", _) => true,                               // `=`
                ("+", Some("+")) | ("-", Some("-")) => true,
                ("+" | "-" | "*" | "/" | "%" | "&" | "|" | "^", Some("=")) => true,
                _ => false,
            }
        });
    if direct {
        return true;
    }
    // Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: parenthesised writes
    // (`(x) = v`, `(b->f) = v`, `(b->f)++`, `++(b->f)`, `(b->f) += 1`,
    // `(p[0]) = v`).
    if after > start
        && start > 0
        && tokens[start - 1].text == "("
        && tokens.get(after).is_some_and(|t| t.text == ")")
    {
        let texts = tokens.iter().map(|t| t.text.as_str()).collect::<Vec<_>>();
        return crate::lexical_nested_assignment::expr_written_around(&texts, start, after - 1);
    }
    false
}

fn split_call_args(tokens: &[Token]) -> Vec<&[Token]> {
    match crate::composable_syntax::split_balanced_ranges(
        tokens,
        |tok| tok.text.as_str(),
        crate::composable_syntax::SyntaxBudget::default(),
    ) {
        Ok(ranges) => ranges
            .into_iter()
            .filter(|(start, end)| start < end)
            .map(|(start, end)| &tokens[start..end])
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// Extract the primary identifier from an argument expression, stripping
/// leading `&` and C casts like `(void *) ctx`.
fn extract_simple_ident(arg: &[Token]) -> Option<String> {
    let mut slice = arg;
    loop {
        if slice.first().is_some_and(|t| t.text == "&") {
            slice = &slice[1..];
            continue;
        }
        // Strip leading cast `( ... )` when followed by more tokens.
        if slice.first().is_some_and(|t| t.text == "(")
            && let Some(close) = matching(slice, 0, "(", ")")
            && close + 1 < slice.len()
        {
            slice = &slice[close + 1..];
            continue;
        }
        break;
    }
    if slice.len() == 1 && is_ident(&slice[0].text) {
        return Some(slice[0].text.clone());
    }
    // Support `&base->field` and `&base->field[idx]` (e.g. `&runtime->workers[i]`).
    if slice.len() >= 4
        && is_ident(&slice[0].text)
        && slice[1].text == "-"
        && slice[2].text == ">"
        && is_ident(&slice[3].text)
    {
        return Some(format!("{}.{}", slice[0].text, slice[3].text));
    }
    None
}

/// Scan `source` for dynamic-loader member callback assignments of the form
/// `x->FIELD = [(cast)] GetProcAddress(mod, "SYM")` or `dlsym(mod, "SYM")`.
/// Fail-closed: only records `FIELD -> SYM` when `SYM` is explicitly declared
/// in `contracts`.
fn extract_contracted_dyn_callback_regs(
    source: &str,
    contracts: &ParallelContractTable,
    out: &mut BTreeMap<String, BTreeSet<String>>,
    contracted_external_fields: &mut BTreeSet<String>,
) {
    for raw_line in source.lines() {
        let line = raw_line.trim();
        let Some(eq_idx) = line.find('=') else {
            continue;
        };
        if line[eq_idx + 1..].starts_with('=') {
            continue;
        }
        let lhs = line[..eq_idx].trim_end();
        let rhs = line[eq_idx + 1..].trim();
        let field = if let Some((_, tail)) = lhs.rsplit_once("->") {
            tail.trim()
        } else if let Some((_, tail)) = lhs.rsplit_once('.') {
            tail.trim()
        } else {
            continue;
        };
        if !is_ident(field) {
            continue;
        }
        let Some(loader_pos) = rhs.find("GetProcAddress(").or_else(|| rhs.find("dlsym(")) else {
            continue;
        };
        let args = &rhs[loader_pos..];
        let Some(open_q) = args.find('"') else {
            continue;
        };
        let after_open = &args[open_q + 1..];
        let Some(close_q) = after_open.find('"') else {
            continue;
        };
        let sym = &after_open[..close_q];
        if is_ident(sym) && contracts.functions.contains_key(sym) {
            out.entry(field.to_owned())
                .or_default()
                .insert(sym.to_owned());
            contracted_external_fields.insert(field.to_owned());
        }
    }
}

/// Scan top-level designated-initializer blocks (`= { ... };`) driven purely by
/// `quant #parallel descriptor_workers` and `descriptor_concurrent` rules from
/// loaded `quirin-parallel-provider-*` contracts.
///
/// Project-agnostic: `qcore-c-gateway` carries zero framework-specific struct or
/// callback names; each target project registers its own descriptor rules in its
/// `quirin-parallel-provider-*` crate.
fn extract_descriptor_spawns(
    tokens: &[Token],
    unit_path: &str,
    contracts: &ParallelContractTable,
    out: &mut Vec<SpawnSite>,
) {
    let worker_rules = contracts.descriptor_workers_rules();
    let concurrent_rules = contracts.descriptor_concurrent_rules();
    let flagged_rules = contracts.descriptor_flagged_worker_rules();
    if worker_rules.is_empty() && concurrent_rules.is_empty() && flagged_rules.is_empty() {
        return;
    }

    let mut i = 0usize;
    while i + 1 < tokens.len() {
        if tokens[i].text == "="
            && tokens[i + 1].text == "{"
            && let Some(close_brace) = matching(tokens, i + 1, "{", "}")
        {
            let header_start = i.saturating_sub(6);
            let header = &tokens[header_start..i];
            let matching_worker_rules: Vec<(&str, &str)> = worker_rules
                .iter()
                .filter(|(st, _, _)| header.iter().any(|t| t.text == *st))
                .map(|(_, cf, cb)| (*cf, *cb))
                .collect();
            let matching_concurrent_cbs: BTreeSet<&str> = concurrent_rules
                .iter()
                .filter(|(st, _)| header.iter().any(|t| t.text == *st))
                .map(|(_, cb)| *cb)
                .collect();
            let matching_flagged_rules: Vec<(&str, &str, &str)> = flagged_rules
                .iter()
                .filter(|(st, _, _, _)| header.iter().any(|t| t.text == *st))
                .map(|(_, ff, fnm, cb)| (*ff, *fnm, *cb))
                .collect();

            if !matching_worker_rules.is_empty()
                || !matching_concurrent_cbs.is_empty()
                || !matching_flagged_rules.is_empty()
            {
                let body = &tokens[i + 2..close_brace];
                let mut numeric_fields: BTreeMap<&str, usize> = BTreeMap::new();
                let mut ident_fields: BTreeMap<&str, Vec<(String, usize)>> = BTreeMap::new();
                let mut expr_idents: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
                let mut depth = 0usize;
                let mut j = 0usize;
                while j + 3 < body.len() {
                    if body[j].text == "{" {
                        depth += 1;
                    } else if body[j].text == "}" {
                        depth = depth.saturating_sub(1);
                    } else if depth == 0 && body[j].text == "." && body[j + 2].text == "=" {
                        let field = body[j + 1].text.as_str();
                        let val = &body[j + 3];
                        if let Ok(n) = val.text.parse::<usize>() {
                            numeric_fields.insert(field, n);
                        } else if is_ident(&val.text) && val.text != "NULL" {
                            ident_fields
                                .entry(field)
                                .or_default()
                                .push((val.text.clone(), val.line));
                        }
                        let mut k = j + 3;
                        while k < body.len() && body[k].text != "," && body[k].text != "}" {
                            if is_ident(&body[k].text) {
                                expr_idents
                                    .entry(field)
                                    .or_default()
                                    .insert(body[k].text.as_str());
                            }
                            k += 1;
                        }
                    }
                    j += 1;
                }

                for (count_field, cb_field) in matching_worker_rules {
                    if numeric_fields.get(count_field).copied().unwrap_or(0) >= 2
                        && let Some(cbs) = ident_fields.get(cb_field)
                    {
                        for (cb_fn, cb_line) in cbs {
                            out.push(SpawnSite {
                                caller: format!("__descriptor_workers__::{unit_path}"),
                                line: *cb_line,
                                entry_function: cb_fn.clone(),
                                arg_root: String::new(),
                                thread_id: None,
                                in_loop: true,
                                arg_is_indexed_slot: false,
                                detached: false,
                            });
                        }
                    }
                }
                for cb_field in matching_concurrent_cbs {
                    if let Some(cbs) = ident_fields.get(cb_field) {
                        for (cb_fn, cb_line) in cbs {
                            out.push(SpawnSite {
                                caller: format!("__descriptor_concurrent__::{unit_path}"),
                                line: *cb_line,
                                entry_function: cb_fn.clone(),
                                arg_root: String::new(),
                                thread_id: None,
                                in_loop: true,
                                arg_is_indexed_slot: false,
                                detached: false,
                            });
                        }
                    }
                }
                for (flags_field, flag_name, cb_field) in matching_flagged_rules {
                    if expr_idents
                        .get(flags_field)
                        .is_some_and(|set| set.contains(flag_name))
                        && let Some(cbs) = ident_fields.get(cb_field)
                    {
                        for (cb_fn, cb_line) in cbs {
                            out.push(SpawnSite {
                                caller: format!("__descriptor_flagged_worker__::{unit_path}"),
                                line: *cb_line,
                                entry_function: cb_fn.clone(),
                                arg_root: String::new(),
                                thread_id: None,
                                in_loop: false,
                                arg_is_indexed_slot: false,
                                detached: false,
                            });
                        }
                    }
                }
            }
            i = close_brace + 1;
            continue;
        }
        i += 1;
    }
}

/// Return true when `arg` is a null pointer literal (`0`, `NULL`, `(void *)0`,
/// `((void *)0)`), common in preprocessed C `pthread_create(..., NULL)` calls.
fn is_null_ptr_arg(arg: &[Token]) -> bool {
    let mut slice = arg;
    loop {
        if slice.len() >= 2
            && slice.first().is_some_and(|t| t.text == "(")
            && matching(slice, 0, "(", ")").is_some_and(|close| close + 1 == slice.len())
        {
            slice = &slice[1..slice.len() - 1];
            continue;
        }
        if slice.first().is_some_and(|t| t.text == "(")
            && let Some(close) = matching(slice, 0, "(", ")")
            && close + 1 < slice.len()
        {
            slice = &slice[close + 1..];
            continue;
        }
        break;
    }
    slice.len() == 1 && matches!(slice[0].text.as_str(), "0" | "NULL")
}

/// Return true when `slice` begins with a C declaration specifier/type token.
fn is_local_decl_prefix(slice: &[&str]) -> bool {
    if slice.len() < 2 {
        return false;
    }
    if crate::composable_syntax::is_c_builtin_type_keyword(slice[0])
        || matches!(
            slice[0],
            "static" | "pthread_t" | "pthread_mutex_t" | "pthread_attr_t"
        )
    {
        return true;
    }
    // Typedef-named automatic local declaration: `<typedef_name> [*...] <var_name>`
    // (e.g. `flb_sds_t name = NULL;`, `msgpack_object o;`), excluding control
    // keywords (`return`, `goto`, `case`, `else`, `sizeof`) and call/member
    // expressions via `composable_syntax::parse_c_declarator_ident`.
    !crate::composable_syntax::is_c_keyword(slice[0])
        && crate::composable_syntax::parse_c_declarator_ident(slice)
            .is_some_and(|ident| !crate::composable_syntax::is_c_keyword(&ident))
}

/// Scan top-level (file-scope) variable declarations in a C translation unit,
/// returning `(mutable_globals, global_pthread_mutexes)`.
fn extract_file_scope_globals(tokens: &[Token]) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut globals = BTreeSet::new();
    let mut mutexes = BTreeSet::new();
    let mut i = 0usize;
    let mut stmt_start = 0usize;
    while i < tokens.len() {
        // Skip function definitions: `NAME ( ... ) { ... }`.
        if is_ident(&tokens[i].text)
            && tokens.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close_paren) = matching(tokens, i + 1, "(", ")")
            && tokens.get(close_paren + 1).is_some_and(|t| t.text == "{")
            && let Some(close_brace) = matching(tokens, close_paren + 1, "{", "}")
        {
            i = close_brace + 1;
            stmt_start = i;
            continue;
        }
        // Skip balanced brace blocks (struct/union/enum bodies or initializers).
        if tokens[i].text == "{"
            && let Some(close_brace) = matching(tokens, i, "{", "}")
        {
            i = close_brace + 1;
            continue;
        }
        if tokens[i].text == ";" {
            let stmt = &tokens[stmt_start..i];
            if !stmt.is_empty() && stmt[0].text != "typedef" && !stmt.iter().any(|t| t.text == "(")
            {
                let decl_end = stmt
                    .iter()
                    .position(|t| t.text == "=" || t.text == "[")
                    .unwrap_or(stmt.len());
                let decl = &stmt[..decl_end];
                // Exclude bare `struct foo { ... };` / `enum bar { ... };` with no declarator.
                let after_brace = decl
                    .iter()
                    .rposition(|t| t.text == "}")
                    .map_or(0, |pos| pos + 1);
                let tail = &decl[after_brace..];
                let is_mutex = decl.iter().any(|t| t.text == "pthread_mutex_t");
                let is_const = decl.iter().any(|t| t.text == "const");
                // C11 §6.2.4p4: `_Thread_local` / `__thread` / `thread_local`
                // objects have thread storage duration (private per thread).
                let is_thread_local = decl.iter().any(|t| {
                    matches!(
                        t.text.as_str(),
                        "__thread" | "_Thread_local" | "thread_local"
                    )
                });
                if !is_thread_local
                    && let Some(name) = tail
                        .iter()
                        .rev()
                        .find(|t| is_ident(&t.text))
                        .map(|t| t.text.as_str())
                {
                    // Guard against `struct Tag;` forward declarations (`tail` has `struct Tag`).
                    let is_bare_tag = tail.len() >= 2
                        && matches!(
                            tail[tail.len() - 2].text.as_str(),
                            "struct" | "union" | "enum"
                        );
                    if !is_bare_tag && name != "pthread_mutex_t" {
                        if is_mutex {
                            mutexes.insert(name.to_owned());
                        } else if !is_const {
                            globals.insert(name.to_owned());
                        }
                    }
                }
            }
            i += 1;
            stmt_start = i;
            continue;
        }
        i += 1;
    }
    (globals, mutexes)
}

/// Extract a thread-id key from `&tid`, `tid`, `&ctx->tid`, `ctx->tid`,
/// `thi->th->tid`, `(pthread_t) th->tid`, or `&runtime->workers[i].thread`.
fn extract_tid_key(arg: &[Token]) -> Option<String> {
    let mut slice = arg;
    loop {
        if slice.first().is_some_and(|t| t.text == "&") {
            slice = &slice[1..];
            continue;
        }
        if slice.first().is_some_and(|t| t.text == "(")
            && let Some(close) = matching(slice, 0, "(", ")")
            && close + 1 < slice.len()
        {
            slice = &slice[close + 1..];
            continue;
        }
        break;
    }
    if slice.is_empty() || !is_ident(&slice[0].text) {
        return None;
    }
    let mut parts = vec![slice[0].text.as_str()];
    let mut pos = 1usize;
    while pos < slice.len() {
        if slice[pos].text == "-"
            && slice.get(pos + 1).is_some_and(|t| t.text == ">")
            && let Some(field) = slice.get(pos + 2)
            && is_ident(&field.text)
        {
            parts.push(field.text.as_str());
            pos += 3;
        } else if slice[pos].text == "."
            && let Some(field) = slice.get(pos + 1)
            && is_ident(&field.text)
        {
            parts.push(field.text.as_str());
            pos += 2;
        } else if slice[pos].text == "["
            && let Some(close_br) = matching(slice, pos, "[", "]")
        {
            pos = close_br + 1;
        } else {
            return None;
        }
    }
    Some(parts.join("."))
}

/// Extract the LHS target key before `=` (handling both plain `th = ...`,
/// typed declarations `struct flb_tp_thread *th = ...`, and struct-member
/// assignments `thi->th = ...`).
fn extract_lhs_tid_key(lhs_tokens: &[Token]) -> Option<String> {
    if lhs_tokens.is_empty() {
        return None;
    }
    if let Some(key) = extract_tid_key(lhs_tokens) {
        return Some(key);
    }
    // Fall back to the final identifier for typed declarations (`struct T *th`).
    let last = lhs_tokens.last()?;
    is_ident(&last.text).then(|| last.text.clone())
}

/// Extract a canonical channel/pipe/event handle key from an argument expression
/// such as `&ctx->ch_event[0]`, `ctx->ch_event[1]`, `&ctx->event`, `ctx->evl`,
/// or `ch[1]`. Fail-closed: returns `None` for literals, `NULL`, function calls,
/// dynamic array subscripts (`ch[i]`), or complex expressions.
fn extract_channel_key(arg: &[Token]) -> Option<String> {
    let mut slice = arg;
    loop {
        if slice.first().is_some_and(|t| t.text == "&") {
            slice = &slice[1..];
            continue;
        }
        if slice.first().is_some_and(|t| t.text == "(")
            && let Some(close) = matching(slice, 0, "(", ")")
            && close + 1 < slice.len()
        {
            slice = &slice[close + 1..];
            continue;
        }
        break;
    }
    if slice.is_empty() || !is_ident(&slice[0].text) {
        return None;
    }
    if matches!(slice[0].text.as_str(), "NULL" | "SIG_IGN" | "SIG_DFL") {
        return None;
    }
    let mut last_field = slice[0].text.as_str();
    let mut pos = 1usize;
    while pos < slice.len() {
        if slice[pos].text == "-"
            && slice.get(pos + 1).is_some_and(|t| t.text == ">")
            && let Some(field) = slice.get(pos + 2)
            && is_ident(&field.text)
        {
            last_field = field.text.as_str();
            pos += 3;
        } else if slice[pos].text == "."
            && let Some(field) = slice.get(pos + 1)
            && is_ident(&field.text)
        {
            last_field = field.text.as_str();
            pos += 2;
        } else if slice[pos].text == "["
            && let Some(close_br) = matching(slice, pos, "[", "]")
            && close_br + 1 == slice.len()
            && close_br == pos + 2
            && matches!(slice[pos + 1].text.as_str(), "0" | "1")
        {
            pos = close_br + 1;
        } else {
            return None;
        }
    }
    Some(last_field.to_owned())
}

fn is_builtin_channel_or_event_callee(callee: &str) -> bool {
    matches!(
        callee,
        "mk_event_channel_create"
            | "mk_event_add"
            | "mk_event_del"
            | "mk_event_inject"
            | "mk_event_wait"
            | "mk_event_wait_2"
            | "flb_pipe_w"
            | "flb_pipe_r"
            | "mk_pipe_w"
            | "mk_pipe_r"
    )
}

/// Detect an event-dispatch guard inside `mk_event_foreach(ev_var, loop)`:
/// `ev_var == &ctx->event` or `ev_var->fd == ctx->ch_event[0]` (or reversed).
fn foreach_matched_channel_in_condition(
    cond: &[Token],
    ev_var: &str,
    deleted_events: &BTreeSet<String>,
) -> Option<String> {
    let eq_pos = (0..cond.len().saturating_sub(1))
        .find(|&i| cond[i].text == "=" && cond[i + 1].text == "=")?;
    let lhs = &cond[..eq_pos];
    let rhs = &cond[eq_pos + 2..];
    let is_ev_expr = |s: &[Token]| {
        (s.len() == 1 && s[0].text == ev_var)
            || (s.len() == 4
                && s[0].text == ev_var
                && s[1].text == "-"
                && s[2].text == ">"
                && s[3].text == "fd")
    };
    let target = if is_ev_expr(lhs) {
        rhs
    } else if is_ev_expr(rhs) {
        lhs
    } else {
        return None;
    };
    let ch_key = extract_channel_key(target)?;
    if deleted_events.contains(&ch_key) {
        return None;
    }
    Some(ch_key)
}

/// Extract a compile-time constant tag (integer literal or non-local macro/enum
/// identifier) from a `static_mutex` allocator argument. Fail-closed: dynamic
/// expressions or local variables return `None`.
fn extract_static_mutex_tag(arg: &[Token], local_vars: &BTreeSet<String>) -> Option<String> {
    let mut slice = arg;
    while slice.len() >= 2
        && slice.first().is_some_and(|t| t.text == "(")
        && slice.last().is_some_and(|t| t.text == ")")
        && matching(slice, 0, "(", ")") == Some(slice.len() - 1)
    {
        slice = &slice[1..slice.len() - 1];
    }
    if slice.len() != 1 {
        return None;
    }
    let tok = slice[0].text.as_str();
    let is_int_lit = tok.chars().all(|c| c.is_ascii_digit())
        || (tok.len() > 2
            && (tok.starts_with("0x") || tok.starts_with("0X"))
            && tok[2..].chars().all(|c| c.is_ascii_hexdigit()));
    if is_int_lit {
        return Some(tok.to_owned());
    }
    if is_ident(tok) && !local_vars.contains(tok) {
        return Some(tok.to_owned());
    }
    None
}

/// Resolve a lock argument to its canonical lock key, normalizing local handles
/// bound by `static_mutex` allocators as well as inline `alloc(TAG)` calls.
fn resolve_lock_field(
    arg: &[Token],
    contracts: &ParallelContractTable,
    static_mutex_aliases: &BTreeMap<String, String>,
    local_vars: &BTreeSet<String>,
) -> Option<String> {
    if arg.len() >= 3
        && is_ident(&arg[0].text)
        && arg[1].text == "("
        && matching(arg, 1, "(", ")") == Some(arg.len() - 1)
        && let Some(id_idx) = contracts.static_mutex_of(&arg[0].text)
    {
        let call_args = split_call_args(&arg[2..arg.len() - 1]);
        if let Some(tag) = call_args
            .get(id_idx)
            .and_then(|a| extract_static_mutex_tag(a, local_vars))
        {
            return Some(format!("static_mutex::{tag}"));
        }
    }
    let field = extract_lock_field(arg)?;
    if arg.len() == 1
        && is_ident(&arg[0].text)
        && let Some(canonical) = static_mutex_aliases.get(&field)
    {
        return Some(canonical.clone());
    }
    Some(field)
}

/// Extract the lock field name from `&ctx->lock`, `&ctx.lock`, `ctx->lock`,
/// `&runtime->workers[i].mutex`, or plain `lock`.
fn extract_lock_field(arg: &[Token]) -> Option<String> {
    let mut slice = arg;
    while slice.first().is_some_and(|t| t.text == "&") {
        slice = &slice[1..];
    }
    if slice.len() == 1 && is_ident(&slice[0].text) {
        return Some(slice[0].text.clone());
    }
    if slice.len() == 4
        && is_ident(&slice[0].text)
        && slice[1].text == "-"
        && slice[2].text == ">"
        && is_ident(&slice[3].text)
    {
        return Some(slice[3].text.clone());
    }
    if slice.len() == 3
        && is_ident(&slice[0].text)
        && slice[1].text == "."
        && is_ident(&slice[2].text)
    {
        return Some(slice[2].text.clone());
    }
    // `&base->arr[i].mutex` or `a->b.mutex` -> trailing `.field`
    if let Some(dot_pos) = slice.iter().rposition(|t| t.text == ".")
        && let Some(member) = slice.get(dot_pos + 1)
        && dot_pos + 2 == slice.len()
        && is_ident(&member.text)
    {
        return Some(member.text.clone());
    }
    // Chained `->` lock path (`&ctx->a->lock`, `&ctx->a[i]->lock`): resolve to
    // the structured path after root so distinct sub-object locks never alias.
    if slice.len() > 4 && is_ident(&slice[0].text) {
        let mut pos = 1usize;
        let mut path = String::new();
        let mut ok = true;
        while pos < slice.len() {
            let step_arrow = slice[pos].text == "-";
            if let Some((seg, after_seg)) = selected_member(slice, pos) {
                if !path.is_empty() {
                    path.push_str(if step_arrow { "->" } else { "." });
                }
                path.push_str(seg);
                let (after_subs, sub_count) = count_subscripts(slice, after_seg);
                for _ in 0..sub_count {
                    path.push_str("[*]");
                }
                pos = after_subs;
            } else {
                ok = false;
                break;
            }
        }
        if ok && !path.is_empty() {
            return Some(path);
        }
    }
    None
}

fn arg_has_array_subscript(arg: &[Token]) -> bool {
    arg.iter().any(|t| t.text == "[")
}

/// Return-value failure convention of a recorded thread-spawn call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpawnFailurePolarity {
    /// Zero indicates success; non-zero / negative indicates failure
    /// (`pthread_create`, `thrd_create`, `flb_worker_create`, `start_worker`).
    NonZeroFails,
    /// Null / zero indicates failure (pointer-returning `register_worker`).
    NullFails,
}

/// Which arm of an `if (cond)` branch corresponds to spawn failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpawnBranchOutcome {
    /// The `then` arm is the spawn-failure path.
    ThenFailed,
    /// The `else` arm is the spawn-failure path (`then` is the live-worker path).
    ElseFailed,
}

/// Classify a branch condition on a recorded spawn result variable respecting
/// the spawner's return-value polarity.
///
/// Soundness (card `CT10-TASK-FAILURE-LIFETIME`): for `NonZeroFails` spawners
/// such as `pthread_create`, `ret == 0` and `!ret` mean spawn *succeeded* and
/// must NEVER remove the live worker from the `then` branch.
fn spawn_branch_outcome_in_condition(
    cond: &[Token],
    spawn_result_roots: &BTreeMap<String, (String, String, Option<String>, SpawnFailurePolarity)>,
) -> Option<(SpawnBranchOutcome, String, String, Option<String>)> {
    if spawn_result_roots.is_empty() {
        return None;
    }
    let texts: Vec<&str> = cond.iter().map(|t| t.text.as_str()).collect();
    match texts.as_slice() {
        ["!", name] => {
            let (root, entry, tid, polarity) = spawn_result_roots.get(*name)?;
            let outcome = match polarity {
                SpawnFailurePolarity::NullFails => SpawnBranchOutcome::ThenFailed,
                SpawnFailurePolarity::NonZeroFails => SpawnBranchOutcome::ElseFailed,
            };
            Some((outcome, root.clone(), entry.clone(), tid.clone()))
        }
        [name, "=", "=", "0"] => {
            let (root, entry, tid, polarity) = spawn_result_roots.get(*name)?;
            let outcome = match polarity {
                SpawnFailurePolarity::NullFails => SpawnBranchOutcome::ThenFailed,
                SpawnFailurePolarity::NonZeroFails => SpawnBranchOutcome::ElseFailed,
            };
            Some((outcome, root.clone(), entry.clone(), tid.clone()))
        }
        [name, "!", "=", "0"] => {
            let (root, entry, tid, polarity) = spawn_result_roots.get(*name)?;
            let outcome = match polarity {
                SpawnFailurePolarity::NonZeroFails => SpawnBranchOutcome::ThenFailed,
                SpawnFailurePolarity::NullFails => SpawnBranchOutcome::ElseFailed,
            };
            Some((outcome, root.clone(), entry.clone(), tid.clone()))
        }
        [name, "<", "0"] | [name, "=", "=", "-", "1"] => {
            let (root, entry, tid, _) = spawn_result_roots.get(*name)?;
            Some((
                SpawnBranchOutcome::ThenFailed,
                root.clone(),
                entry.clone(),
                tid.clone(),
            ))
        }
        [name, "=", "=", "NULL"] => {
            let (root, entry, tid, _) = spawn_result_roots.get(*name)?;
            Some((
                SpawnBranchOutcome::ThenFailed,
                root.clone(),
                entry.clone(),
                tid.clone(),
            ))
        }
        [name, "!", "=", "NULL"] => {
            let (root, entry, tid, _) = spawn_result_roots.get(*name)?;
            Some((
                SpawnBranchOutcome::ElseFailed,
                root.clone(),
                entry.clone(),
                tid.clone(),
            ))
        }
        _ => None,
    }
}

fn is_release_callee(callee: &str) -> bool {
    matches!(callee, "free" | "flb_free" | "pthread_mutex_destroy") || callee.ends_with("_destroy")
}

fn collect_direct_call_sites(tokens: &[Token]) -> Vec<SignalCallSite> {
    let mut calls = Vec::new();
    let mut i = 0usize;
    while i < tokens.len() {
        if is_ident(&tokens[i].text)
            && tokens.get(i + 1).is_some_and(|t| t.text == "(")
            && !(i >= 2 && tokens[i - 2].text == "-" && tokens[i - 1].text == ">")
            && !(i >= 1 && tokens[i - 1].text == ".")
        {
            calls.push(SignalCallSite {
                callee: tokens[i].text.clone(),
                line: tokens[i].line,
            });
        }
        i += 1;
    }
    calls
}

fn slice_has_recovery_exit(tokens: &[Token]) -> bool {
    tokens
        .iter()
        .any(|t| matches!(t.text.as_str(), "return" | "longjmp" | "siglongjmp"))
}

fn slice_has_terminal_crash_call(tokens: &[Token]) -> bool {
    tokens.windows(2).any(|w| {
        matches!(
            w[0].text.as_str(),
            "abort" | "_exit" | "_Exit" | "exit" | "raise"
        ) && w[1].text == "("
    })
}

/// Conservative check for whether a C token slice unconditionally terminates
/// the process (crash-reporting path) with no recovery `return` / `longjmp` /
/// `siglongjmp`. Ambiguous paths return `false` (defaulting to `High`).
fn slice_is_terminal_crash_path(tokens: &[Token]) -> bool {
    !slice_has_recovery_exit(tokens) && slice_has_terminal_crash_call(tokens)
}

/// Extract per-signal reachable call sites and conservative terminal
/// crash-reporting evidence when a signal handler dispatches on its parameter
/// via `switch (sig_param) { case SIG: ... return|break|abort; }`.
/// Arms ending in `return` or `abort()` cannot reach code after the switch;
/// arms ending in `break` reach code after the switch (excluding sibling cases).
#[allow(clippy::type_complexity)]
fn extract_signal_switch_arms(
    body: &[Token],
    sig_param: &str,
) -> (
    BTreeMap<String, Vec<SignalCallSite>>,
    BTreeMap<String, bool>,
) {
    // Collect every `switch (sig_param) { ... }` at top level of `body`.
    // Tuple: (arm_calls, arm_stops_flow, arm_crash_terminates, arm_has_recovery_exit).
    type SwitchArmMap = BTreeMap<String, (Vec<SignalCallSite>, bool, bool, bool)>;
    let mut switches: Vec<(usize, usize, SwitchArmMap)> = Vec::new();
    let mut all_case_sigs: BTreeSet<String> = BTreeSet::new();
    let mut i = 0usize;
    while i < body.len() {
        if body[i].text == "switch"
            && body.get(i + 1).is_some_and(|t| t.text == "(")
            && let Some(close_paren) = matching(body, i + 1, "(", ")")
            && body.get(close_paren + 1).is_some_and(|t| t.text == "{")
            && let Some(close_brace) = matching(body, close_paren + 1, "{", "}")
        {
            let cond = &body[i + 2..close_paren];
            if cond.len() == 1 && cond[0].text == sig_param {
                let sw = &body[close_paren + 2..close_brace];
                let mut sw_arms: SwitchArmMap = BTreeMap::new();
                let mut pos = 0usize;
                while pos < sw.len() {
                    if sw[pos].text == "case"
                        && let Some(sig_tok) = sw.get(pos + 1)
                        && is_ident(&sig_tok.text)
                        && sw.get(pos + 2).is_some_and(|t| t.text == ":")
                    {
                        // Handle stacked fallthrough labels (`case SIGSEGV: case SIGFPE: ...`).
                        let mut labels = vec![sig_tok.text.clone()];
                        pos += 3;
                        while pos + 2 < sw.len()
                            && sw[pos].text == "case"
                            && is_ident(&sw[pos + 1].text)
                            && sw[pos + 2].text == ":"
                        {
                            labels.push(sw[pos + 1].text.clone());
                            pos += 3;
                        }
                        let arm_start = pos;
                        let mut arm_end = arm_start;
                        let mut depth = 0usize;
                        while arm_end < sw.len() {
                            if sw[arm_end].text == "{" {
                                depth += 1;
                            } else if sw[arm_end].text == "}" {
                                depth = depth.saturating_sub(1);
                            } else if depth == 0
                                && matches!(sw[arm_end].text.as_str(), "case" | "default")
                            {
                                break;
                            }
                            arm_end += 1;
                        }
                        let arm_slice = &sw[arm_start..arm_end];
                        let stops_flow = arm_slice
                            .iter()
                            .rposition(|t| {
                                matches!(
                                    t.text.as_str(),
                                    "return" | "abort" | "_exit" | "_Exit" | "exit" | "raise"
                                )
                            })
                            .is_some_and(|idx| !arm_slice[idx..].iter().any(|t| t.text == "break"));
                        let has_recovery = slice_has_recovery_exit(arm_slice);
                        let crash_terminates = !has_recovery
                            && arm_slice
                                .iter()
                                .rposition(|t| {
                                    matches!(
                                        t.text.as_str(),
                                        "abort" | "_exit" | "_Exit" | "exit" | "raise"
                                    )
                                })
                                .is_some_and(|idx| {
                                    !arm_slice[idx..].iter().any(|t| t.text == "break")
                                });
                        let has_break = arm_slice.iter().any(|t| t.text == "break");
                        if stops_flow || has_break {
                            let calls = collect_direct_call_sites(arm_slice);
                            for lbl in labels {
                                all_case_sigs.insert(lbl.clone());
                                sw_arms.insert(
                                    lbl,
                                    (calls.clone(), stops_flow, crash_terminates, has_recovery),
                                );
                            }
                        }
                        pos = arm_end;
                        continue;
                    }
                    pos += 1;
                }
                if !sw_arms.is_empty() {
                    switches.push((i, close_brace + 1, sw_arms));
                }
                i = close_brace + 1;
                continue;
            }
        }
        i += 1;
    }

    let mut arms = BTreeMap::new();
    let mut terminal_map = BTreeMap::new();
    for sig in all_case_sigs {
        let mut calls = Vec::new();
        let mut cursor = 0usize;
        let mut stopped = false;
        let mut crash_terminated = false;
        let mut saw_recovery = false;
        for (sw_start, sw_end, sw_arms) in &switches {
            let prefix = &body[cursor..*sw_start];
            calls.extend(collect_direct_call_sites(prefix));
            saw_recovery |= slice_has_recovery_exit(prefix);
            if let Some((arm_calls, arm_stops, arm_crash_term, arm_recovery)) = sw_arms.get(&sig) {
                calls.extend(arm_calls.iter().cloned());
                saw_recovery |= *arm_recovery;
                if *arm_stops {
                    stopped = true;
                    crash_terminated = *arm_crash_term && !saw_recovery;
                    break;
                }
            }
            cursor = *sw_end;
        }
        if !stopped {
            let suffix = &body[cursor..];
            calls.extend(collect_direct_call_sites(suffix));
            saw_recovery |= slice_has_recovery_exit(suffix);
            crash_terminated = !saw_recovery && slice_has_terminal_crash_call(suffix);
        }
        arms.insert(sig.clone(), calls);
        terminal_map.insert(sig, crash_terminated);
    }
    (arms, terminal_map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use qcore_contract::parallel_contract::{builtin_parallel_contracts, load_parallel_contracts};
    use qcore_core::parallel_race::{ParallelDiagnosticKind, ParallelVerdict};

    fn contracts_with_worker(worker_qv: &str) -> ParallelContractTable {
        let mut table = builtin_parallel_contracts().expect("builtin parallel contracts");
        let extra = load_parallel_contracts(&BTreeMap::from([(
            "worker.qv".to_owned(),
            worker_qv.to_owned(),
        )]))
        .expect("worker parallel contract");
        table.extend(extra).expect("merge parallel contracts");
        table
    }

    #[test]
    fn guarded_worker_with_lock_and_join_is_safe() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.count, #ctx.lock;
    quant #parallel immutable #ctx.limit;
};
"#,
        );
        let c_src = r#"
void *worker_fn(void *arg) {
    struct job *ctx = arg;
    int lim = ctx->limit;
    pthread_mutex_lock(&ctx->lock);
    ctx->count = ctx->count + lim;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    pthread_join(tid, 0);
    flb_free(ctx);
    return 0;
}
"#;
        let report = analyze_c_units_parallel(&[("job.c".into(), c_src.into())], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Safe,
            "{:?}",
            report.diagnostics
        );
        assert!(report.worker_entries.contains("worker_fn"));
    }

    #[test]
    fn unlocked_worker_write_and_immutable_write_report_unsafe() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.count, #ctx.lock;
    quant #parallel immutable #ctx.limit;
};
"#,
        );
        let c_src = r#"
void *worker_fn(void *arg) {
    struct job *ctx = arg;
    ctx->count = 1;
    ctx->limit = 2;
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    flb_worker_create(worker_fn, ctx, &tid, 0);
    flb_free(ctx);
    return 0;
}
"#;
        let report = analyze_c_units_parallel(&[("job.c".into(), c_src.into())], &contracts);
        assert_eq!(report.verdict, ParallelVerdict::Unsafe);
        assert!(report.diagnostics.iter().any(|d| matches!(
            d.kind,
            ParallelDiagnosticKind::UnguardedAccess { ref field, .. } if field == "count"
        )));
        assert!(report.diagnostics.iter().any(|d| matches!(
            d.kind,
            ParallelDiagnosticKind::ImmutableWrite { ref field } if field == "limit"
        )));
        assert!(report.diagnostics.iter().any(|d| matches!(
            d.kind,
            ParallelDiagnosticKind::FreeBeforeJoin { ref target } if target == "ctx"
        )));
    }

    /// Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE: at the base every
    /// spelling but the first recorded no access, so the report was `Safe`.
    #[test]
    fn a_parenthesised_base_is_the_same_access() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.count, #ctx.lock;
};
"#,
        );
        let report = |count: &str, lock: &str| {
            let source = format!(
                "void *worker_fn(void *arg) {{ struct job *ctx = arg; {lock} {count} = 1; \
                 return 0; }} int run_master(struct job *ctx) {{ pthread_t tid; \
                 pthread_create(&tid, 0, worker_fn, ctx); pthread_join(tid, 0); \
                 flb_free(ctx); return 0; }}"
            );
            analyze_c_units_parallel(&[("job.c".into(), source)], &contracts)
        };
        let plain = report("ctx->count", "");
        assert_eq!(plain.verdict, ParallelVerdict::Unsafe);
        assert_eq!(
            report("ctx->count", "pthread_mutex_lock(&ctx->lock);").verdict,
            ParallelVerdict::Safe
        );
        for (count, lock) in [
            ("(ctx)->count", "&(ctx)->lock"),
            ("((ctx))->count", "&((ctx))->lock"),
            ("(*ctx).count", "&(*ctx).lock"),
            ("(ctx->count)", "&(ctx->lock)"),
            ("((ctx)->count)", "&((ctx)->lock)"),
        ] {
            assert_eq!(report(count, ""), plain, "{count}");
            let held = report(count, &format!("pthread_mutex_lock({lock});"));
            assert_eq!(held.verdict, ParallelVerdict::Safe, "{count} under {lock}");
        }
    }

    /// A read through an unread base is refused whoever writes the member: an
    /// exemption for a member "nobody writes" (`304450012`, removed) counted
    /// recorded plain writes only, and cleared every spawner below but the
    /// first.
    #[test]
    fn a_read_through_an_unread_base_is_refused_whoever_writes_the_member() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
};
"#,
        );
        let verdict = |worker: &str, master: &str| {
            let source = format!(
                "void *worker_fn(void *arg) {{ struct job *ctx = arg; {worker} return 0; }} \
                 int run_master(struct job *ctx) {{ pthread_t tid; struct part *b = ctx->a; \
                 pthread_create(&tid, 0, worker_fn, ctx); {master} pthread_join(tid, 0); \
                 flb_free(ctx); return 0; }}"
            );
            analyze_c_units_parallel(&[("job.c".into(), source)], &contracts).verdict
        };
        for master in [
            "ctx->a->f = 1;",
            "b->f[0] = 1;",
            "ctx->a->f[0] = 1;",
            "*(&b->f) = 1;",
            "int *u = &b->f; *u = 1;",
            "int *u = &ctx->a->f; *u = 1;",
            "set(&b->f);",
            "set(&ctx->a->f);",
            "*b = other;",
            "memset(b, 0, sizeof(*b));",
            "",
        ] {
            assert_eq!(
                verdict("use(ctx->a->f);", master),
                ParallelVerdict::Unknown,
                "{master}"
            );
        }
        for worker in ["ctx->a->f[0] = 1;", "ctx->a->f <<= 1;"] {
            assert_eq!(
                verdict(worker, "use(ctx->a->f);"),
                ParallelVerdict::Unknown,
                "{worker}"
            );
        }
    }

    /// Card UNREAD-MEMBER-SPELLINGS: a base that is no variable recorded no
    /// access, so a worker that holds no lock was `Safe`.
    #[test]
    fn a_member_through_an_unread_base_refuses_the_report() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.count, #ctx.lock;
};
"#,
        );
        let analysed = |worker: &str, helper: &str, master: &str| {
            let source = format!(
                "{helper} void *worker_fn(void *arg) {{ struct job *ctx = arg; \
                 struct job *own = make(); struct job kept[2]; {worker} return 0; }} \
                 int run_master(struct job *ctx, struct job *other) {{ pthread_t tid; \
                 pthread_create(&tid, 0, worker_fn, ctx); {master} pthread_join(tid, 0); \
                 flb_free(ctx); return 0; }}"
            );
            analyze_c_units_parallel(&[("job.c".into(), source)], &contracts)
        };
        let verdict = |worker: &str| analysed(worker, "", "").verdict;
        for (worker, expected) in [
            ("ctx->count = 1;", ParallelVerdict::Unsafe),
            ("((struct job *) ctx)->count = 1;", ParallelVerdict::Unknown),
            ("((struct job *) arg)->count = 1;", ParallelVerdict::Unknown),
            ("ctx[0].count = 1;", ParallelVerdict::Unknown),
            ("(ctx + 1)->count = 1;", ParallelVerdict::Unknown),
            ("(c ? ctx : ctx)->count = 1;", ParallelVerdict::Unknown),
            ("id(ctx)->count = 1;", ParallelVerdict::Unknown),
            ("(*id)(ctx)->count = 1;", ParallelVerdict::Unknown),
            // The result of a call may be the shared context.
            ("current()->count = 1;", ParallelVerdict::Unknown),
            ("ctx->next->count = 1;", ParallelVerdict::Unknown),
            ("ctx->in.count = 1;", ParallelVerdict::Unknown),
            ("ctx->all[2].count = 1;", ParallelVerdict::Unknown),
            (
                "if (((struct job *) ctx)->count) { work(); }",
                ParallelVerdict::Unknown,
            ),
            ("work(1, ctx[0].count);", ParallelVerdict::Unknown),
            ("x = y && ctx[0].count;", ParallelVerdict::Unknown),
            ("x = y & ctx[0].count;", ParallelVerdict::Unknown),
            // The held lock names no object the unread base could be compared to.
            (
                "pthread_mutex_lock(&ctx->lock); ctx[0].count = 1;",
                ParallelVerdict::Unknown,
            ),
            // Objects of the worker's own, as `own->count` is no shared access.
            ("own->count = 1;", ParallelVerdict::Safe),
            ("own->next->count = 1;", ParallelVerdict::Safe),
            ("((struct job *) own)->count = 1;", ParallelVerdict::Safe),
            ("kept[1].count = 1;", ParallelVerdict::Safe),
            // The callee may use the address (card PARALLEL-RACE-UNREAD-PLAIN-USES).
            ("work(&ctx[0].count);", ParallelVerdict::Unknown),
            // A designator reads nothing.
            ("struct job j = { .count = 1 };", ParallelVerdict::Safe),
        ] {
            assert_eq!(verdict(worker), expected, "{worker}");
        }

        // The spawner, while the worker may run.
        for (master, expected) in [
            ("((struct job *) ctx)->count = 1;", ParallelVerdict::Unknown),
            ("id(ctx)->count = 1;", ParallelVerdict::Unknown),
            ("other[0].count = 1;", ParallelVerdict::Safe),
            (
                "pthread_join(tid, 0); ctx[0].count = 1;",
                ParallelVerdict::Safe,
            ),
        ] {
            assert_eq!(analysed("", "", master).verdict, expected, "{master}");
        }

        // A helper, where a discipline names the member.
        for (member, expected) in [
            ("count", ParallelVerdict::Unknown),
            ("other", ParallelVerdict::Safe),
        ] {
            let helper = format!("void help(struct job *j) {{ j[0].{member} = 1; }}");
            assert_eq!(
                analysed("help(ctx);", &helper, "").verdict,
                expected,
                "{member}"
            );
        }
    }

    const GUARDED_JOB: &str = r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.count, #ctx.lock;
    quant #parallel guarded_by #ctx.buf, #ctx.lock;
    quant #parallel immutable #ctx.limit;
};
"#;

    /// The verdict of a worker with `body` beside a spawner that runs `master`
    /// between the spawn and the join.
    fn job_verdict(contracts: &ParallelContractTable, body: &str, master: &str) -> ParallelVerdict {
        let source = format!(
            "void *worker_fn(void *arg) {{ struct job *ctx = arg; {body} return 0; }} \
             int run_master(struct job *ctx) {{ pthread_t tid; \
             pthread_create(&tid, 0, worker_fn, ctx); {master} pthread_join(tid, 0); \
             flb_free(ctx); return 0; }}"
        );
        analyze_c_units_parallel(&[("job.c".into(), source)], contracts).verdict
    }

    /// Card PARALLEL-RACE-UNREAD-PLAIN-USES: every use of a guarded member
    /// without its lock, and the same use under it. At the base the uses
    /// marked `silent` left the unlocked worker `Safe`.
    #[test]
    fn every_use_of_a_shared_member_is_recorded() {
        use ParallelVerdict::{Safe, Unknown, Unsafe};
        let contracts = contracts_with_worker(GUARDED_JOB);
        for (body, free, held) in [
            ("ctx->count = 1;", Unsafe, Safe),
            ("ctx->count <<= 1;", Unsafe, Safe),
            // A second operand of `&&` or `&`: silent.
            ("if (y && ctx->count) { work(); }", Unsafe, Safe),
            ("x = y & ctx->count;", Unsafe, Safe),
            ("x = f(y) & ctx->count;", Unsafe, Safe),
            ("x = a[0] && ctx->count;", Unsafe, Safe),
            ("x = 3 & ctx->count;", Unsafe, Safe),
            // The elements and the pointee: a write was silent or a read.
            ("ctx->buf[0] = 1;", Unsafe, Safe),
            ("ctx->buf[ctx->count] = 1;", Unsafe, Safe),
            ("*ctx->buf = 1;", Unsafe, Safe),
            ("*(ctx->buf + 1) = 1;", Unsafe, Safe),
            ("x = ctx->buf[0];", Unsafe, Safe),
            // An address dereferenced where it stands: silent.
            ("*(&ctx->count) = 1;", Unsafe, Safe),
            ("*&ctx->count = 1;", Unsafe, Safe),
            ("(*&ctx->count)++;", Unsafe, Safe),
            ("x = *&ctx->count;", Unsafe, Safe),
            ("*(char *) &ctx->count = 1;", Unsafe, Safe),
            ("(&ctx->count)[0] = 1;", Unsafe, Safe),
            // A kept address: silent. The lock does not cover later uses.
            ("int *u = &ctx->count; *u = 1;", Unknown, Unknown),
            ("int *u; u = &ctx->count;", Unknown, Unknown),
            ("int *u = (int *) &ctx->count;", Unknown, Unknown),
            ("int *u = c ? &ctx->count : 0;", Unknown, Unknown),
            ("int *u = &ctx->buf[1];", Unknown, Unknown),
            ("int *u = &ctx->count + 1;", Unknown, Unknown),
            ("return &ctx->count;", Unknown, Unknown),
            ("work(&ctx->count + 1);", Unknown, Unknown),
            ("int *u[1] = { &ctx->count };", Unknown, Unknown),
            // `(size)` is a cast of an address or a value.
            ("x = (size) & ctx->count;", Unknown, Unknown),
            // An address a callee takes: silent.
            ("work(&ctx->count);", Unknown, Safe),
            ("work(1, (void *) &ctx->count);", Unknown, Safe),
            ("work(&ctx->buf[1]);", Unknown, Safe),
            // The arguments of modelled calls that have no role: silent.
            ("flb_pipe_w(ch, &x, ctx->count);", Unsafe, Safe),
            ("flb_pipe_w(ch, &ctx->count, sizeof(int));", Unknown, Safe),
            ("flb_free(ctx->buf);", Unsafe, Safe),
            // No access of the member.
            ("x = sizeof(&ctx->count);", Safe, Safe),
            ("if (p == &ctx->count) { work(); }", Safe, Safe),
            ("if (&ctx->count != p) { work(); }", Safe, Safe),
            ("flb_pipe_w(ch, &x, sizeof(ctx->count));", Safe, Safe),
            ("flb_pipe_w(ch, &x, sizeof(*&ctx->count));", Safe, Safe),
            (
                "flb_pipe_w(ch, &x, sizeof(int) * ctx->count);",
                Unsafe,
                Safe,
            ),
        ] {
            assert_eq!(job_verdict(&contracts, body, ""), free, "{body}");
            let locked =
                format!("pthread_mutex_lock(&ctx->lock); {body} pthread_mutex_unlock(&ctx->lock);");
            assert_eq!(job_verdict(&contracts, &locked, ""), held, "held: {body}");
        }
    }

    /// The same uses of an immutable member and of one no discipline names.
    #[test]
    fn an_indirect_write_of_an_immutable_or_undeclared_member_is_unknown() {
        use ParallelVerdict::{Safe, Unknown, Unsafe};
        let contracts = contracts_with_worker(GUARDED_JOB);
        for (body, expected) in [
            ("x = y && ctx->limit;", Safe),
            ("x = ctx->limit[0];", Safe),
            ("*&ctx->limit = 1;", Unsafe),
            ("ctx->limit[0] = 1;", Unknown),
            ("*ctx->limit = 1;", Unknown),
            ("*(char *) &ctx->limit = 1;", Unknown),
            ("(&ctx->limit)[0] = 1;", Unknown),
            ("ctx->limit <<= 1;", Unsafe),
            ("*(char *) ctx->limit = 1;", Unknown),
            ("*ctx->limit++ = 1;", Unsafe),
            ("x = *ctx->limit;", Safe),
            ("++*ctx->limit;", Unknown),
            ("*(ctx->limit + 1) += 1;", Unknown),
            ("work(&ctx->limit);", Unknown),
            ("int *u = &ctx->limit;", Unknown),
            ("x = y && ctx->plain;", Safe),
            ("ctx->plain = 1;", Safe),
            ("ctx->plain[0] = 1;", Unknown),
            ("work(&ctx->plain);", Unknown),
            ("int *u = &ctx->plain;", Unknown),
            // Objects of the worker's own.
            ("own->count = 1; own->buf[0] = 1; work(&own->count);", Safe),
            ("int *u = &own->count; *u = 1;", Safe),
        ] {
            assert_eq!(job_verdict(&contracts, body, ""), expected, "{body}");
        }
        for (body, master, expected) in [
            ("ctx->plain[0] = 1;", "x = ctx->plain;", Unknown),
            ("x = ctx->plain;", "ctx->plain[0] = 1;", Unknown),
            ("ctx->plain[0] = 1;", "ctx->plain = 0;", Unsafe),
            ("x = ctx->plain;", "work(&ctx->plain);", Unknown),
            ("x = ctx->plain;", "int *u = &ctx->plain;", Unknown),
            ("x = ctx->plain;", "x = y && ctx->plain;", Safe),
            ("ctx->plain = 1;", "x = y && ctx->plain;", Unsafe),
            // The worker is joined.
            (
                "x = ctx->plain;",
                "pthread_join(tid, 0); int *u = &ctx->plain; *u = 1;",
                Safe,
            ),
        ] {
            let found = job_verdict(&contracts, body, master);
            assert_eq!(found, expected, "{body} | {master}");
        }
    }

    /// A helper that several workers run: an unread base counts where it may
    /// reach the context they share.
    #[test]
    fn a_helper_of_several_workers_refuses_an_unread_base_of_their_context() {
        let contracts = contracts_with_worker("module contract;\n#import std.contract.parallel;\n");
        for (parameter, access, expected) in [
            ("struct job *j", "j->count = 1;", ParallelVerdict::Unsafe),
            ("struct job *j", "j[0].count = 1;", ParallelVerdict::Unknown),
            (
                "void *j",
                "((struct job *) j)->count = 1;",
                ParallelVerdict::Unknown,
            ),
            (
                "void *j",
                "((job_t *) j)->count = 1;",
                ParallelVerdict::Unknown,
            ),
            (
                "struct job *j",
                "id(j)->count = 1;",
                ParallelVerdict::Unknown,
            ),
            // The type of a call's result is not known.
            (
                "struct other *j",
                "id(j)->count = 1;",
                ParallelVerdict::Unknown,
            ),
            ("struct other *j", "j->count = 1;", ParallelVerdict::Safe),
            ("struct other *j", "j[0].count = 1;", ParallelVerdict::Safe),
        ] {
            let source = format!(
                "void help({parameter}) {{ {access} }} \
                 void *worker_fn(void *arg) {{ struct job *ctx = arg; help(ctx); return 0; }} \
                 int run_master(struct job *ctx) {{ pthread_t a; pthread_t b; \
                 pthread_create(&a, 0, worker_fn, ctx); \
                 pthread_create(&b, 0, worker_fn, ctx); \
                 pthread_join(a, 0); pthread_join(b, 0); return 0; }}"
            );
            let report = analyze_c_units_parallel(&[("job.c".into(), source)], &contracts);
            assert_eq!(report.verdict, expected, "{parameter}: {access}");
        }
    }

    #[test]
    fn the_shared_unread_access_vectors_hold() {
        use crate::decision_vectors::VectorRow;
        use qcore_core::parallel_race::{
            UnreadPosition, confined_verdict, conflict_verdict, guarded_verdict, immutable_verdict,
            uncovered_verdict, unread_refuses,
        };
        fn used(row: &VectorRow, name: &str) -> AccessKind {
            match row.str(name) {
                "read" => AccessKind::Read,
                "write" => AccessKind::Write,
                "writeThrough" => AccessKind::WriteThrough,
                "addressPassed" => AccessKind::AddressPassed,
                other => panic!("unknown use `{other}`"),
            }
        }
        fn expected(row: &VectorRow) -> ParallelVerdict {
            match row.expected_str() {
                "Safe" => ParallelVerdict::Safe,
                "Unknown" => ParallelVerdict::Unknown,
                "Unsafe" => ParallelVerdict::Unsafe,
                other => panic!("unknown verdict `{other}`"),
            }
        }
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/parallel_unread_access.vectors.json"
        ));
        let mut harness = vf.harness();
        harness.assert_table(
            "refusal",
            |row| {
                let position = match row.str("position") {
                    "workerEntry" => UnreadPosition::WorkerEntry,
                    "checkedHelper" => UnreadPosition::Helper { checked: true },
                    "uncheckedHelper" => UnreadPosition::Helper { checked: false },
                    "master" => UnreadPosition::Master,
                    other => panic!("unknown position `{other}`"),
                };
                unread_refuses(position, row.bool("shared"), row.bool("live"))
            },
            VectorRow::expected_bool,
        );
        harness.assert_table(
            "guarded",
            |row| guarded_verdict(used(row, "use"), row.bool("held")),
            expected,
        );
        harness.assert_table(
            "immutable",
            |row| immutable_verdict(used(row, "use")),
            expected,
        );
        harness.assert_table(
            "confined",
            |row| confined_verdict(used(row, "use")),
            expected,
        );
        harness.assert_table(
            "uncovered",
            |row| uncovered_verdict(used(row, "use"), row.bool("some_lock")),
            expected,
        );
        harness.assert_table(
            "conflict",
            |row| {
                conflict_verdict(
                    used(row, "first"),
                    used(row, "second"),
                    row.bool("synchronized"),
                )
            },
            expected,
        );
        harness.finish();
    }

    #[test]
    fn thread_confined_master_access_before_join_reports_unsafe() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel thread_confined #ctx;
};
"#,
        );
        let c_src = r#"
void *worker_fn(void *arg) {
    struct job *ctx = arg;
    ctx->count = 1;
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    ctx->count = 2;
    pthread_join(tid, 0);
    flb_free(ctx);
    return 0;
}
"#;
        let report = analyze_c_units_parallel(&[("job.c".into(), c_src.into())], &contracts);
        assert_eq!(report.verdict, ParallelVerdict::Unsafe);
        assert!(report.diagnostics.iter().any(|d| matches!(
            d.kind,
            ParallelDiagnosticKind::ConfinedMasterAccess { ref field, .. } if field == "count"
        )));
    }

    #[test]
    fn indirect_call_in_worker_refuses_unknown_fail_closed() {
        let contracts = builtin_parallel_contracts().unwrap();
        let c_src = r#"
void *worker_fn(void *arg) {
    struct job *ctx = arg;
    ctx->callback(ctx);
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    pthread_join(tid, 0);
    return 0;
}
"#;
        let report = analyze_c_units_parallel(&[("job.c".into(), c_src.into())], &contracts);
        assert_eq!(report.verdict, ParallelVerdict::Unknown);
    }

    #[test]
    fn forward_goto_cleanup_joins_locksets_soundly() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_ok(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.state, #ctx.lock;
};

extern fn worker_bad(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.state, #ctx.lock;
};
"#,
        );
        // Both paths into `error_lock:` hold `ctx->lock` -> Safe.
        let safe_src = r#"
void *worker_ok(void *arg) {
    struct job *ctx = arg;
    pthread_mutex_lock(&ctx->lock);
    if (ctx->ready) {
        goto error_lock;
    }
    ctx->state = 1;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
error_lock:
    ctx->state = 2;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_ok, ctx);
    pthread_join(tid, 0);
    return 0;
}
"#;
        let ok = analyze_c_units_parallel(&[("ok.c".into(), safe_src.into())], &contracts);
        assert_eq!(ok.verdict, ParallelVerdict::Safe, "{:?}", ok.diagnostics);

        // One path jumps to `error_lock:` WITHOUT holding `ctx->lock` -> Unsafe!
        let bad_src = r#"
void *worker_bad(void *arg) {
    struct job *ctx = arg;
    if (ctx->ready) {
        goto error_lock;
    }
    pthread_mutex_lock(&ctx->lock);
    ctx->state = 1;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
error_lock:
    ctx->state = 2;
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_bad, ctx);
    pthread_join(tid, 0);
    return 0;
}
"#;
        let bad = analyze_c_units_parallel(&[("bad.c".into(), bad_src.into())], &contracts);
        assert_eq!(
            bad.verdict,
            ParallelVerdict::Unsafe,
            "{:?}",
            bad.diagnostics
        );
        assert!(bad.diagnostics.iter().any(|d| matches!(
            d.kind,
            ParallelDiagnosticKind::UnguardedAccess { ref field, .. } if field == "state"
        )));
    }

    #[test]
    fn backward_goto_refuses_unknown_fail_closed() {
        let contracts = builtin_parallel_contracts().unwrap();
        let c_src = r#"
void *worker_fn(void *arg) {
    struct job *ctx = arg;
retry:
    if (ctx->ready) {
        goto retry;
    }
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    pthread_join(tid, 0);
    return 0;
}
"#;
        let report = analyze_c_units_parallel(&[("job.c".into(), c_src.into())], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unknown,
            "{:?}",
            report.diagnostics
        );
    }

    #[test]
    fn registered_member_callback_is_resolved_and_checked() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel guarded_by #ctx.count, #ctx.lock;
};
"#,
        );
        // Registered callback holds lock -> Safe.
        let safe_src = r#"
void safe_cb(struct job *ctx) {
    pthread_mutex_lock(&ctx->lock);
    ctx->count = 1;
    pthread_mutex_unlock(&ctx->lock);
}

void *worker_fn(void *arg) {
    struct job *ctx = arg;
    ctx->cb_work(ctx);
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    ctx->cb_work = safe_cb;
    pthread_create(&tid, 0, worker_fn, ctx);
    pthread_join(tid, 0);
    return 0;
}
"#;
        let ok = analyze_c_units_parallel(&[("cb_ok.c".into(), safe_src.into())], &contracts);
        assert_eq!(ok.verdict, ParallelVerdict::Safe, "{:?}", ok.diagnostics);

        // Registered callback writes guarded field without lock -> Unsafe!
        let bad_src = r#"
void racy_cb(struct job *ctx) {
    ctx->count = 1;
}

void *worker_fn(void *arg) {
    struct job *ctx = arg;
    ctx->cb_work(ctx);
    return 0;
}

int run_master(struct job *ctx) {
    pthread_t tid;
    ctx->cb_work = racy_cb;
    pthread_create(&tid, 0, worker_fn, ctx);
    pthread_join(tid, 0);
    return 0;
}
"#;
        let bad = analyze_c_units_parallel(&[("cb_bad.c".into(), bad_src.into())], &contracts);
        assert_eq!(
            bad.verdict,
            ParallelVerdict::Unsafe,
            "{:?}",
            bad.diagnostics
        );
        assert!(bad.diagnostics.iter().any(|d| matches!(
            d.kind,
            ParallelDiagnosticKind::UnguardedAccess { ref field, .. } if field == "count"
        )));
    }

    #[test]
    fn disjoint_struct_types_with_same_field_name_do_not_conflict() {
        let contracts = builtin_parallel_contracts().unwrap();
        let c_src = r#"
void *worker_a(void *arg) {
    struct alpha_ctx *a = arg;
    a->flb = 0;
    return 0;
}

void *worker_b(void *arg) {
    struct beta_ctx *b = arg;
    int x = b->flb;
    return 0;
}

int run_both(struct alpha_ctx *a, struct beta_ctx *b) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker_a, a);
    pthread_create(&t2, 0, worker_b, b);
    pthread_join(t1, 0);
    pthread_join(t2, 0);
    return 0;
}
"#;
        let report = analyze_c_units_parallel(&[("disjoint.c".into(), c_src.into())], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Safe,
            "disjoint struct types must not collide on shared field name `flb`: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn signal_handler_calling_localtime_is_unsafe_and_patched_flag_handler_is_safe() {
        let contracts = builtin_parallel_contracts().unwrap();
        let unpatched = r#"
static void flb_signal_handler_status_line(void) {
    long now = time(0);
    localtime(&now);
    write(2, "sig", 3);
}

static void flb_signal_init(void) {
    signal(SIGHUP, &flb_signal_handler);
    signal(SIGCONT, &flb_signal_handler);
}

static void flb_signal_handler(int sig) {
    flb_signal_handler_status_line();
    flb_signal_init();
    switch (sig) {
    case SIGCONT:
        dump_requested = 1;
        break;
    case SIGHUP:
        flb_utils_error(1);
        break;
    }
}
"#;
        let bad =
            analyze_c_units_parallel(&[("fluent-bit.c".into(), unpatched.into())], &contracts);
        assert_eq!(bad.verdict, ParallelVerdict::Unsafe);
        assert!(bad.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::AsyncSignalUnsafeCall { signal_name, callee, .. }
                if signal_name == "SIGHUP" && callee == "localtime"
        )));
        assert!(bad.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::AsyncSignalUnsafeCall { signal_name, callee, .. }
                if signal_name == "SIGCONT" && callee == "localtime"
        )));
        assert!(bad.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::AsyncSignalUnsafeCall { signal_name, callee, .. }
                if signal_name == "SIGHUP" && callee == "flb_utils_error"
        )));

        let patched = r#"
static void flb_signal_handler_status_line(void) {
    long now = time(0);
    localtime(&now);
    write(2, "sig", 3);
}

static void flb_signal_init(void) {
    signal(SIGHUP, &flb_signal_handler);
    signal(SIGCONT, &flb_signal_handler);
}

static void flb_signal_handler(int sig) {
    switch (sig) {
    case SIGCONT:
        caught_sigcont = 1;
        dump_requested = 1;
        flb_signal_init();
        return;
    case SIGHUP:
        caught_sighup = 1;
        flb_signal_init();
        return;
    }
    flb_signal_handler_status_line();
    abort();
}
"#;
        let good = analyze_c_units_parallel(&[("fluent-bit.c".into(), patched.into())], &contracts);
        assert_eq!(
            good.verdict,
            ParallelVerdict::Safe,
            "patched SIGHUP/SIGCONT arms must be async-signal-safe: {:?}",
            good.diagnostics
        );
    }

    #[test]
    fn signal_handler_calling_uncontracted_external_is_unknown_fail_closed() {
        let contracts = builtin_parallel_contracts().unwrap();
        let src = r#"
static void on_hup(int sig) {
    unknown_external_logger(sig);
}
static void init(void) {
    signal(SIGHUP, on_hup);
}
"#;
        let report = analyze_c_units_parallel(&[("sig.c".into(), src.into())], &contracts);
        assert_eq!(report.verdict, ParallelVerdict::Unknown);
        assert!(report.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::Unmodeled { reason }
                if reason.contains("unknown_external_logger")
        )));
    }

    #[test]
    fn dynamic_getprocaddress_callback_resolves_only_when_contracted() {
        let contracts = builtin_parallel_contracts().unwrap();
        let contracted = r#"
static void *worker(void *arg) {
    ProfileState *ps = (ProfileState *)arg;
    ps->wmm_tbp(1);
    ps->wmm_tep(1);
    return 0;
}
static void start(ProfileState *ps) {
    ps->wmm_tbp = (WMM_TPFUNC)GetProcAddress(ps->wmm, "timeBeginPeriod");
    ps->wmm_tep = (WMM_TPFUNC)GetProcAddress(ps->wmm, "timeEndPeriod");
    pthread_create(&ps->thread, 0, worker, ps);
}
"#;
        let ok =
            analyze_c_units_parallel(&[("lj_profile.c".into(), contracted.into())], &contracts);
        assert_eq!(
            ok.verdict,
            ParallelVerdict::Safe,
            "contracted GetProcAddress callbacks should resolve cleanly: {:?}",
            ok.diagnostics
        );

        let uncontracted = r#"
static void *worker(void *arg) {
    ProfileState *ps = (ProfileState *)arg;
    ps->unknown_cb(1);
    return 0;
}
static void start(ProfileState *ps) {
    ps->unknown_cb = (CB)dlsym(ps->lib, "arbitrary_uncontracted_plugin_fn");
    pthread_create(&ps->thread, 0, worker, ps);
}
"#;
        let unknown =
            analyze_c_units_parallel(&[("plugin.c".into(), uncontracted.into())], &contracts);
        assert_eq!(
            unknown.verdict,
            ParallelVerdict::Unknown,
            "uncontracted dlsym callback must stay Unknown (fail-closed): {:?}",
            unknown.diagnostics
        );
    }

    #[test]
    fn async_signal_severity_classification_matrix() {
        let contracts = builtin_parallel_contracts().unwrap();

        // 1. Nonfatal signal (SIGHUP) reaching localtime -> Unsafe [High].
        let nonfatal = r#"
static void on_hup(int sig) {
    long now = time(0);
    localtime(&now);
    (void)sig;
}
static void init(void) {
    signal(SIGHUP, on_hup);
}
"#;
        let r1 = analyze_c_units_parallel(&[("nonfatal.c".into(), nonfatal.into())], &contracts);
        assert_eq!(r1.verdict, ParallelVerdict::Unsafe);
        assert!(r1.diagnostics.iter().any(|d| {
            d.verdict == ParallelVerdict::Unsafe
                && d.severity == Some(UnsafeSeverity::High)
                && matches!(
                    &d.kind,
                    ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                        signal_name,
                        callee,
                        terminal_crash_path: false,
                        ..
                    } if signal_name == "SIGHUP" && callee == "localtime"
                )
        }));

        // 2. Fatal crash-reporting path (SIGSEGV -> abort()) reaching snprintf -> Unsafe [Medium].
        let fatal_crash = r#"
static void on_crash(int sig) {
    char buf[64];
    snprintf(buf, sizeof(buf), "sig=%d", sig);
    write(2, buf, 8);
    abort();
}
static void init(void) {
    signal(SIGSEGV, on_crash);
}
"#;
        let r2 = analyze_c_units_parallel(&[("crash.c".into(), fatal_crash.into())], &contracts);
        assert_eq!(r2.verdict, ParallelVerdict::Unsafe);
        assert!(r2.diagnostics.iter().any(|d| {
            d.verdict == ParallelVerdict::Unsafe
                && d.severity == Some(UnsafeSeverity::Medium)
                && matches!(
                    &d.kind,
                    ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                        signal_name,
                        callee,
                        terminal_crash_path: true,
                        ..
                    } if signal_name == "SIGSEGV" && callee == "snprintf"
                )
        }));

        // 3. Shared handler receiving fatal (SIGSEGV -> abort) and nonfatal (SIGHUP -> break).
        let shared = r#"
static void shared_handler(int sig) {
    long now = time(0);
    localtime(&now);
    switch (sig) {
    case SIGSEGV:
        abort();
    case SIGHUP:
        break;
    }
}
static void init(void) {
    signal(SIGSEGV, shared_handler);
    signal(SIGHUP, shared_handler);
}
"#;
        let r3 = analyze_c_units_parallel(&[("shared.c".into(), shared.into())], &contracts);
        assert_eq!(r3.verdict, ParallelVerdict::Unsafe);
        assert!(r3.diagnostics.iter().any(|d| {
            d.severity == Some(UnsafeSeverity::Medium)
                && matches!(
                    &d.kind,
                    ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                        signal_name,
                        terminal_crash_path: true,
                        ..
                    } if signal_name == "SIGSEGV"
                )
        }));
        assert!(r3.diagnostics.iter().any(|d| {
            d.severity == Some(UnsafeSeverity::High)
                && matches!(
                    &d.kind,
                    ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                        signal_name,
                        terminal_crash_path: false,
                        ..
                    } if signal_name == "SIGHUP"
                )
        }));

        // 4. Fatal signal (SIGSEGV) with recovery path (siglongjmp / return) -> Unsafe [High].
        let recovery = r#"
static void segv_recover(int sig) {
    long now = time(0);
    localtime(&now);
    siglongjmp(env, sig);
}
static void init(void) {
    signal(SIGSEGV, segv_recover);
}
"#;
        let r4 = analyze_c_units_parallel(&[("recover.c".into(), recovery.into())], &contracts);
        assert_eq!(r4.verdict, ParallelVerdict::Unsafe);
        assert!(r4.diagnostics.iter().any(|d| {
            d.verdict == ParallelVerdict::Unsafe
                && d.severity == Some(UnsafeSeverity::High)
                && matches!(
                    &d.kind,
                    ParallelDiagnosticKind::AsyncSignalUnsafeCall {
                        signal_name,
                        terminal_crash_path: false,
                        ..
                    } if signal_name == "SIGSEGV"
                )
        }));

        // 5. Unrecognized signal context -> Unsafe [High].
        let unrecognized = r#"
static void on_custom(int sig) {
    long now = time(0);
    localtime(&now);
    abort();
}
static void init(void) {
    signal(SIGUSR9, on_custom);
}
"#;
        let r5 = analyze_c_units_parallel(&[("custom.c".into(), unrecognized.into())], &contracts);
        assert_eq!(r5.verdict, ParallelVerdict::Unsafe);
        assert!(r5.diagnostics.iter().any(|d| {
            d.severity == Some(UnsafeSeverity::High)
                && matches!(
                    &d.kind,
                    ParallelDiagnosticKind::AsyncSignalUnsafeCall { signal_name, .. }
                        if signal_name == "SIGUSR9"
                )
        }));

        // 6. Uncontracted external call stays Unknown with severity == None.
        let uncontracted = r#"
static void on_segv(int sig) {
    uncontracted_crash_dump(sig);
    abort();
}
static void init(void) {
    signal(SIGSEGV, on_segv);
}
"#;
        let r6 = analyze_c_units_parallel(&[("unknown.c".into(), uncontracted.into())], &contracts);
        assert_eq!(r6.verdict, ParallelVerdict::Unknown);
        assert!(
            r6.diagnostics
                .iter()
                .all(|d| d.verdict == ParallelVerdict::Unknown && d.severity.is_none())
        );
    }

    #[test]
    fn multi_worker_plugin_descriptor_audits_concurrent_cb_flush_races() {
        let contracts = builtin_parallel_contracts().unwrap();

        let racy = r#"
static void cb_demo_flush(void *ev, void *flush, void *ins, void *out_context, void *cfg) {
    struct demo_ctx *ctx = out_context;
    ctx->count = ctx->count + 1;
}
struct flb_output_plugin out_demo_plugin = {
    .name = "demo",
    .cb_flush = cb_demo_flush,
    .workers = 2,
};
"#;
        let bad = analyze_c_units_parallel(&[("out_demo.c".into(), racy.into())], &contracts);
        assert_eq!(bad.verdict, ParallelVerdict::Unsafe);
        assert!(bad.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::UnsynchronizedRace { field, .. } if field == "count"
        )));

        let locked = r#"
static void cb_demo_flush(void *ev, void *flush, void *ins, void *out_context, void *cfg) {
    struct demo_ctx *ctx = out_context;
    pthread_mutex_lock(&ctx->lock);
    ctx->count = ctx->count + 1;
    pthread_mutex_unlock(&ctx->lock);
}
struct flb_output_plugin out_demo_plugin = {
    .name = "demo",
    .cb_flush = cb_demo_flush,
    .workers = 2,
};
"#;
        let good = analyze_c_units_parallel(&[("out_demo.c".into(), locked.into())], &contracts);
        assert_eq!(
            good.verdict,
            ParallelVerdict::Safe,
            "locked multi-worker cb_flush must be Safe: {:?}",
            good.diagnostics
        );

        let single = racy.replace(".workers = 2", ".workers = 1");
        let ok_single = analyze_c_units_parallel(&[("out_demo.c".into(), single)], &contracts);
        assert_eq!(ok_single.verdict, ParallelVerdict::Safe);
    }

    #[test]
    fn transitive_helper_race_detection_and_caller_lock_propagation() {
        let contracts = builtin_parallel_contracts().unwrap();

        // Helper mutates shared `struct demo_ctx *ctx` without lock -> Unsafe.
        let racy_helper = r#"
static void bump_counter(struct demo_ctx *ctx) {
    ctx->count = ctx->count + 1;
}
static void cb_demo_flush(void *ev, void *flush, void *ins, void *out_context, void *cfg) {
    struct demo_ctx *ctx = out_context;
    bump_counter(ctx);
}
struct flb_output_plugin out_demo_plugin = {
    .name = "demo",
    .cb_flush = cb_demo_flush,
    .workers = 2,
};
"#;
        let bad = analyze_c_units_parallel(&[("helper.c".into(), racy_helper.into())], &contracts);
        assert_eq!(bad.verdict, ParallelVerdict::Unsafe);
        assert!(bad.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::UnsynchronizedRace { field, .. } if field == "count"
        )));

        // Caller holds `ctx->lock` around helper call -> propagated -> Safe.
        let locked_caller = r#"
static void bump_counter(struct demo_ctx *ctx) {
    ctx->count = ctx->count + 1;
}
static void cb_demo_flush(void *ev, void *flush, void *ins, void *out_context, void *cfg) {
    struct demo_ctx *ctx = out_context;
    pthread_mutex_lock(&ctx->lock);
    bump_counter(ctx);
    pthread_mutex_unlock(&ctx->lock);
}
struct flb_output_plugin out_demo_plugin = {
    .name = "demo",
    .cb_flush = cb_demo_flush,
    .workers = 2,
};
"#;
        let good =
            analyze_c_units_parallel(&[("helper.c".into(), locked_caller.into())], &contracts);
        assert_eq!(
            good.verdict,
            ParallelVerdict::Safe,
            "caller-held lock propagated into helper must be Safe: {:?}",
            good.diagnostics
        );
    }

    #[test]
    fn custom_non_fluent_bit_provider_registers_own_concurrent_descriptors() {
        // Load ONLY `libc` + a custom third-party provider contract (no Fluent Bit).
        let mut contracts =
            qcore_contract::parallel_contract::load_parallel_providers(&["libc".to_owned()])
                .unwrap();
        let custom_qv = r#"
module contract;
#import std.contract.parallel;

extern fn __my_httpd_descriptors() -> unit
contract {
    requires parallel_contract_v1;
    quant #parallel {
        descriptor_workers my_httpd_module, threads, on_request;
        descriptor_concurrent my_httpd_middleware, on_filter;
    };
};
"#;
        let extra = load_parallel_contracts(&BTreeMap::from([(
            "my_httpd_parallel.qv".to_owned(),
            custom_qv.to_owned(),
        )]))
        .unwrap();
        contracts.extend(extra).unwrap();

        let src = r#"
static void handle_req(void *user_data) {
    struct httpd_state *st = user_data;
    st->hits = st->hits + 1;
}
struct my_httpd_module api_mod = {
    .threads = 4,
    .on_request = handle_req,
};
"#;
        let report = analyze_c_units_parallel(&[("api_mod.c".into(), src.into())], &contracts);
        assert_eq!(report.verdict, ParallelVerdict::Unsafe);
        assert!(report.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::UnsynchronizedRace { field, .. } if field == "hits"
        )));
    }

    #[test]
    fn register_worker_return_tid_join_before_destroy_is_safe_and_unjoined_is_unsafe() {
        let contracts = builtin_parallel_contracts().unwrap();
        let safe_src = r#"
static void input_worker(void *arg) {
    struct thi *thi = arg;
    thi->ready = 1;
}

int start_input(struct thi *thi, void *cfg) {
    struct flb_tp_thread *th;
    th = flb_tp_thread_create(thi->tp, input_worker, thi, cfg);
    if (!th) {
        input_thread_instance_destroy(thi);
        return -1;
    }
    flb_tp_thread_start(thi->tp, th);
    pthread_join(th->tid, 0);
    input_thread_instance_destroy(thi);
    return 0;
}
"#;
        let safe = analyze_c_units_parallel(&[("in_th.c".into(), safe_src.into())], &contracts);
        assert_eq!(
            safe.verdict,
            ParallelVerdict::Safe,
            "joining th->tid before destroy must be Safe: {:?}",
            safe.diagnostics
        );

        let unjoined_src = r#"
static void input_worker(void *arg) {
    struct thi *thi = arg;
    thi->ready = 1;
}

int start_input(struct thi *thi, void *cfg) {
    struct flb_tp_thread *th;
    th = flb_tp_thread_create(thi->tp, input_worker, thi, cfg);
    flb_tp_thread_start(thi->tp, th);
    input_thread_instance_destroy(thi);
    return 0;
}
"#;
        let bad = analyze_c_units_parallel(&[("in_th.c".into(), unjoined_src.into())], &contracts);
        assert_eq!(
            bad.verdict,
            ParallelVerdict::Unsafe,
            "{:?}",
            bad.diagnostics
        );
        assert!(bad.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::FreeBeforeJoin { target } if target == "thi"
        )));
    }

    #[test]
    fn multi_worker_shared_root_per_worker_join_discharges_only_joined_worker() {
        let contracts = builtin_parallel_contracts().unwrap();
        let safe_src = r#"
static void *worker_a(void *arg) {
    struct ctx *c = arg;
    c->res_a = 1;
    return 0;
}

static void *worker_b(void *arg) {
    struct ctx *c = arg;
    c->res_b = 2;
    return 0;
}

int test_shared_ctx(void) {
    struct ctx stop_context;
    pthread_t tid_a;
    pthread_t tid_b;
    int x;
    int y;
    pthread_create(&tid_a, 0, worker_a, &stop_context);
    pthread_create(&tid_b, 0, worker_b, &stop_context);
    pthread_join(tid_a, 0);
    x = stop_context.res_a;
    pthread_join(tid_b, 0);
    y = stop_context.res_b;
    return x + y;
}
"#;
        let safe = analyze_c_units_parallel(&[("multi.c".into(), safe_src.into())], &contracts);
        assert_eq!(
            safe.verdict,
            ParallelVerdict::Safe,
            "reading res_a after joining worker_a must be Safe even while worker_b is live: {:?}",
            safe.diagnostics
        );

        let racy_src = r#"
static void *worker_a(void *arg) {
    struct ctx *c = arg;
    c->res_a = 1;
    return 0;
}

static void *worker_b(void *arg) {
    struct ctx *c = arg;
    c->res_b = 2;
    return 0;
}

int test_shared_ctx_racy(void) {
    struct ctx stop_context;
    pthread_t tid_a;
    pthread_t tid_b;
    int y;
    pthread_create(&tid_a, 0, worker_a, &stop_context);
    pthread_create(&tid_b, 0, worker_b, &stop_context);
    pthread_join(tid_a, 0);
    y = stop_context.res_b;
    pthread_join(tid_b, 0);
    return y;
}
"#;
        let racy = analyze_c_units_parallel(&[("multi.c".into(), racy_src.into())], &contracts);
        assert_eq!(
            racy.verdict,
            ParallelVerdict::Unsafe,
            "{:?}",
            racy.diagnostics
        );
        assert!(racy.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::UnsynchronizedRace { field, .. } if field == "res_b"
        )));
    }

    #[test]
    fn mk_event_channel_and_pipe_handoff_is_safe_and_post_foreach_is_unsafe() {
        let contracts = builtin_parallel_contracts().unwrap();
        let safe_pipe_src = r#"
static void *event_worker(void *arg) {
    struct flb_ctx *ctx = arg;
    struct mk_event *event;
    int val;
    mk_event_wait(ctx->evl);
    mk_event_foreach(event, ctx->evl) {
        flb_pipe_r(ctx->ch_event[0], &val, sizeof(val));
        int x = ctx->payload;
    }
    return 0;
}

int start_with_pipe(struct flb_ctx *ctx) {
    pthread_t tid;
    int val = 1;
    mk_event_channel_create(ctx->evl, &ctx->ch_event[0], &ctx->ch_event[1], &ctx->event);
    pthread_create(&tid, 0, event_worker, ctx);
    ctx->payload = 42;
    flb_pipe_w(ctx->ch_event[1], &val, sizeof(val));
    pthread_join(tid, 0);
    return 0;
}
"#;
        let safe_pipe =
            analyze_c_units_parallel(&[("ev_pipe.c".into(), safe_pipe_src.into())], &contracts);
        assert_eq!(
            safe_pipe.verdict,
            ParallelVerdict::Safe,
            "ordered mk_event_channel + flb_pipe_w -> mk_event_wait + flb_pipe_r must be Safe: {:?}",
            safe_pipe.diagnostics
        );

        let safe_inject_src = r#"
static void *inject_worker(void *arg) {
    struct flb_ctx *ctx = arg;
    struct mk_event *event;
    mk_event_wait(ctx->evl);
    mk_event_foreach(event, ctx->evl) {
        if (event == &ctx->event) {
            int x = ctx->payload;
        }
    }
    return 0;
}

int start_with_inject(struct flb_ctx *ctx) {
    pthread_t tid;
    mk_event_channel_create(ctx->evl, &ctx->ch_event[0], &ctx->ch_event[1], &ctx->event);
    pthread_create(&tid, 0, inject_worker, ctx);
    ctx->payload = 99;
    mk_event_inject(ctx->evl, &ctx->event, 1, 0);
    pthread_join(tid, 0);
    return 0;
}
"#;
        let safe_inject =
            analyze_c_units_parallel(&[("ev_inj.c".into(), safe_inject_src.into())], &contracts);
        assert_eq!(
            safe_inject.verdict,
            ParallelVerdict::Safe,
            "ordered mk_event_inject -> mk_event_wait + mk_event_foreach guard must be Safe: {:?}",
            safe_inject.diagnostics
        );

        // Accessing `ctx->payload` AFTER `mk_event_foreach` (which may run 0 times)
        // must NOT assume `flb_pipe_r` executed -> Unsafe.
        let after_foreach_src = r#"
static void *after_foreach_worker(void *arg) {
    struct flb_ctx *ctx = arg;
    struct mk_event *event;
    int val;
    mk_event_wait(ctx->evl);
    mk_event_foreach(event, ctx->evl) {
        flb_pipe_r(ctx->ch_event[0], &val, sizeof(val));
    }
    int y = ctx->payload;
    return 0;
}

int start_after_foreach(struct flb_ctx *ctx) {
    pthread_t tid;
    int val = 1;
    pthread_create(&tid, 0, after_foreach_worker, ctx);
    ctx->payload = 42;
    flb_pipe_w(ctx->ch_event[1], &val, sizeof(val));
    pthread_join(tid, 0);
    return 0;
}
"#;
        let after_foreach = analyze_c_units_parallel(
            &[("ev_after.c".into(), after_foreach_src.into())],
            &contracts,
        );
        assert_eq!(after_foreach.verdict, ParallelVerdict::Unsafe);
    }

    #[test]
    fn asymmetric_startup_pipe_with_unordered_teardown_write_stays_unsafe() {
        // Mirrors `flb_lib.c:924` vs `:983`: startup pipe orders worker's initial
        // `ctx->status = 1` before master's post-recv read, but does NOT order
        // worker's subsequent loop/teardown access against master's teardown write.
        let contracts = builtin_parallel_contracts().unwrap();
        let src = r#"
static void flb_lib_worker(void *data) {
    struct flb_ctx *ctx = data;
    int val = 1;
    ctx->status = 1;
    flb_pipe_w(ctx->ch_manager[1], &val, sizeof(val));
    while (ctx->status == 1) {
        int running = ctx->status;
    }
}

int flb_start_and_stop(struct flb_ctx *ctx) {
    int val;
    flb_worker_create(flb_lib_worker, ctx, &ctx->tid, ctx->config);
    flb_pipe_r(ctx->ch_manager[0], &val, sizeof(val));
    int started = ctx->status;
    ctx->status = 0;
    pthread_join(ctx->tid, 0);
    return started;
}
"#;
        let report = analyze_c_units_parallel(&[("flb_lib.c".into(), src.into())], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unsafe,
            "asymmetric startup-only pipe must NOT suppress unordered teardown race: {:?}",
            report.diagnostics
        );
        assert!(report.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::UnsynchronizedRace { field, .. } if field == "status"
        )));
    }

    #[test]
    fn unsynchronized_error_path_write_without_lock_stays_unsafe() {
        // Mirrors `flb_chunk_trace.c:292`: write on an error path when lock is not held.
        let contracts = builtin_parallel_contracts().unwrap();
        let src = r#"
static void *trace_worker(void *arg) {
    struct flb_chunk_trace *t = arg;
    pthread_mutex_lock(&t->lock);
    t->active = 1;
    pthread_mutex_unlock(&t->lock);
    return 0;
}

int trace_update(struct flb_chunk_trace *t, int err) {
    pthread_t tid;
    pthread_create(&tid, 0, trace_worker, t);
    if (err) {
        t->active = 0;
        pthread_join(tid, 0);
        return -1;
    }
    pthread_mutex_lock(&t->lock);
    t->active = 2;
    pthread_mutex_unlock(&t->lock);
    pthread_join(tid, 0);
    return 0;
}
"#;
        let report =
            analyze_c_units_parallel(&[("flb_chunk_trace.c".into(), src.into())], &contracts);
        assert_eq!(report.verdict, ParallelVerdict::Unsafe);
        assert!(report.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::UnsynchronizedRace { field, .. } if field == "active"
        )));
    }

    #[test]
    fn unknown_or_unmatched_channel_handle_and_loop_send_stay_unsafe_fail_closed() {
        let contracts = builtin_parallel_contracts().unwrap();

        // 1. Unmatched channel handles (`ch_a` vs `ch_b`) -> Unsafe.
        let unmatched_src = r#"
static void *w_unmatched(void *arg) {
    struct flb_ctx *ctx = arg;
    int val;
    flb_pipe_r(ctx->ch_b[0], &val, sizeof(val));
    int x = ctx->payload;
    return 0;
}
int m_unmatched(struct flb_ctx *ctx) {
    pthread_t tid;
    int val = 1;
    pthread_create(&tid, 0, w_unmatched, ctx);
    ctx->payload = 7;
    flb_pipe_w(ctx->ch_a[1], &val, sizeof(val));
    pthread_join(tid, 0);
    return 0;
}
"#;
        let r1 =
            analyze_c_units_parallel(&[("unmatched.c".into(), unmatched_src.into())], &contracts);
        assert_eq!(r1.verdict, ParallelVerdict::Unsafe);

        // 2. Unreadable channel handle (`get_fd(ctx)`) -> fail-closed Unsafe.
        let unreadable_src = r#"
static void *w_unreadable(void *arg) {
    struct flb_ctx *ctx = arg;
    int val;
    flb_pipe_r(get_fd(ctx), &val, sizeof(val));
    int x = ctx->payload;
    return 0;
}
int m_unreadable(struct flb_ctx *ctx) {
    pthread_t tid;
    int val = 1;
    pthread_create(&tid, 0, w_unreadable, ctx);
    ctx->payload = 7;
    flb_pipe_w(get_fd(ctx), &val, sizeof(val));
    pthread_join(tid, 0);
    return 0;
}
"#;
        let r2 = analyze_c_units_parallel(
            &[("unreadable.c".into(), unreadable_src.into())],
            &contracts,
        );
        assert_eq!(r2.verdict, ParallelVerdict::Unsafe);

        // 3. Dynamic array subscript (`ch[i]`) -> fail-closed Unsafe.
        let dyn_idx_src = r#"
static void *w_dyn(void *arg) {
    struct flb_ctx *ctx = arg;
    int val;
    int i = 0;
    flb_pipe_r(ctx->ch[i], &val, sizeof(val));
    int x = ctx->payload;
    return 0;
}
int m_dyn(struct flb_ctx *ctx) {
    pthread_t tid;
    int val = 1;
    int i = 1;
    pthread_create(&tid, 0, w_dyn, ctx);
    ctx->payload = 7;
    flb_pipe_w(ctx->ch[i], &val, sizeof(val));
    pthread_join(tid, 0);
    return 0;
}
"#;
        let r3 = analyze_c_units_parallel(&[("dyn.c".into(), dyn_idx_src.into())], &contracts);
        assert_eq!(r3.verdict, ParallelVerdict::Unsafe);

        // 4. Send inside a loop -> fail-closed Unsafe (iteration 2 write can race
        //    with iteration 1 read).
        let loop_send_src = r#"
static void *w_loop(void *arg) {
    struct flb_ctx *ctx = arg;
    int val;
    flb_pipe_r(ctx->ch[0], &val, sizeof(val));
    int x = ctx->payload;
    return 0;
}
int m_loop(struct flb_ctx *ctx) {
    pthread_t tid;
    int val = 1;
    int n;
    pthread_create(&tid, 0, w_loop, ctx);
    for (n = 0; n < 4; n++) {
        ctx->payload = n;
        flb_pipe_w(ctx->ch[1], &val, sizeof(val));
    }
    pthread_join(tid, 0);
    return 0;
}
"#;
        let r4 = analyze_c_units_parallel(&[("loop.c".into(), loop_send_src.into())], &contracts);
        assert_eq!(r4.verdict, ParallelVerdict::Unsafe);
    }

    #[test]
    fn conditional_pthread_join_struct_member_tid_before_destroy_is_safe_and_pre_join_is_unsafe() {
        // Mirrors `flb_input_thread.c:671-672`: conditional error teardown joining
        // `th->tid` (or `thi->th->tid`) before `input_thread_instance_destroy(thi)`.
        let contracts = builtin_parallel_contracts().unwrap();
        let safe_cond_src = r#"
static void input_worker(void *arg) {
    struct thi *thi = arg;
    thi->ready = 1;
}

int init_input_thread(struct thi *thi, void *cfg, int err) {
    struct flb_tp_thread *th;
    int ret;
    th = flb_tp_thread_create(thi->tp, input_worker, thi, cfg);
    if (!th) {
        input_thread_instance_destroy(thi);
        return -1;
    }
    ret = flb_tp_thread_start(thi->tp, th);
    if (ret != 0) {
        input_thread_instance_destroy(thi);
        return -1;
    }
    if (err) {
        pthread_join(th->tid, NULL);
        input_thread_instance_destroy(thi);
        return -1;
    }
    return 0;
}
"#;
        let safe_cond =
            analyze_c_units_parallel(&[("in_th_cond.c".into(), safe_cond_src.into())], &contracts);
        assert_eq!(
            safe_cond.verdict,
            ParallelVerdict::Safe,
            "conditional pthread_join(th->tid, NULL) before destroy must be Safe: {:?}",
            safe_cond.diagnostics
        );

        let safe_nested_src = r#"
static void input_worker(void *arg) {
    struct thi *thi = arg;
    thi->ready = 1;
}

int init_nested_tid(struct thi *thi, void *cfg) {
    thi->th = flb_tp_thread_create(thi->tp, input_worker, thi, cfg);
    if (!thi->th) {
        input_thread_instance_destroy(thi);
        return -1;
    }
    flb_tp_thread_start(thi->tp, thi->th);
    pthread_join(thi->th->tid, NULL);
    input_thread_instance_destroy(thi);
    return 0;
}
"#;
        let safe_nested = analyze_c_units_parallel(
            &[("in_th_nested.c".into(), safe_nested_src.into())],
            &contracts,
        );
        assert_eq!(
            safe_nested.verdict,
            ParallelVerdict::Safe,
            "nested struct-member pthread_join(thi->th->tid, NULL) before destroy must be Safe: {:?}",
            safe_nested.diagnostics
        );

        let pre_join_destroy_src = r#"
static void input_worker(void *arg) {
    struct thi *thi = arg;
    thi->ready = 1;
}

int bad_destroy_before_join(struct thi *thi, void *cfg) {
    struct flb_tp_thread *th;
    th = flb_tp_thread_create(thi->tp, input_worker, thi, cfg);
    flb_tp_thread_start(thi->tp, th);
    input_thread_instance_destroy(thi);
    pthread_join(th->tid, NULL);
    return 0;
}
"#;
        let bad = analyze_c_units_parallel(
            &[("in_th_bad.c".into(), pre_join_destroy_src.into())],
            &contracts,
        );
        assert_eq!(bad.verdict, ParallelVerdict::Unsafe);
        assert!(bad.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::FreeBeforeJoin { target } if target == "thi"
        )));
    }

    #[test]
    fn file_scope_global_race_is_unsafe_and_mutex_guarded_is_safe() {
        let contracts = contracts_with_worker("");
        let racy_src = r#"
static int shared_counter = 0;

static void *worker(void *arg) {
    shared_counter++;
    return 0;
}

int main(void) {
    pthread_t t1, t2;
    pthread_create(&t1, ((void *)0), worker, ((void *)0));
    pthread_create(&t2, ((void *)0), worker, ((void *)0));
    pthread_join(t1, ((void *)0));
    pthread_join(t2, ((void *)0));
    return shared_counter;
}
"#;
        let racy = analyze_c_units_parallel(&[("probe_p3.c".into(), racy_src.into())], &contracts);
        assert_eq!(
            racy.verdict,
            ParallelVerdict::Unsafe,
            "Probe P3: two workers writing a file-scope global without a lock must be Unsafe: {:?}",
            racy.diagnostics
        );
        assert!(racy.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::UnsynchronizedRace { field, .. } if field == "shared_counter"
        )));

        let safe_src = r#"
static int shared_counter = 0;
static pthread_mutex_t g_lock;

static void *worker(void *arg) {
    pthread_mutex_lock(&g_lock);
    shared_counter++;
    pthread_mutex_unlock(&g_lock);
    return 0;
}

int main(void) {
    pthread_t t1, t2;
    pthread_mutex_init(&g_lock, ((void *)0));
    pthread_create(&t1, ((void *)0), worker, ((void *)0));
    pthread_create(&t2, ((void *)0), worker, ((void *)0));
    pthread_join(t1, ((void *)0));
    pthread_join(t2, ((void *)0));
    return 0;
}
"#;
        let safe =
            analyze_c_units_parallel(&[("probe_p3_safe.c".into(), safe_src.into())], &contracts);
        assert_eq!(
            safe.verdict,
            ParallelVerdict::Safe,
            "mutex-guarded file-scope global with init in main must be Safe: {:?}",
            safe.diagnostics
        );
    }

    #[test]
    fn global_pthread_mutex_reinit_in_non_main_is_unsafe() {
        let contracts = contracts_with_worker("");
        let src = r#"
static pthread_mutex_t throttle_mut;

int cb_throttle_init(void) {
    pthread_mutex_init(&throttle_mut, ((void *)0));
    return 0;
}
"#;
        let report = analyze_c_units_parallel(&[("throttle.c".into(), src.into())], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unsafe,
            "TH1: pthread_mutex_init on file-scope mutex outside main must be Unsafe: {:?}",
            report.diagnostics
        );
        assert!(report.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::GlobalMutexReinit { mutex } if mutex == "throttle_mut"
        )));
    }

    #[test]
    fn pthread_once_global_mutex_init_is_safe_while_direct_or_multi_once_stays_unsafe() {
        let contracts = contracts_with_worker("");
        // Single `pthread_once` control invoked from multiple functions, no direct calls -> Safe.
        let safe_src = r#"
static pthread_once_t init_once = PTHREAD_ONCE_INIT;
static pthread_mutex_t g_lock;

void init_global_lock(void) {
    pthread_mutex_init(&g_lock, ((void *)0));
}

int entry_a(void) {
    pthread_once(&init_once, init_global_lock);
    return 0;
}

int entry_b(void) {
    pthread_once(&init_once, init_global_lock);
    return 0;
}
"#;
        let report =
            analyze_c_units_parallel(&[("once_safe.c".into(), safe_src.into())], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Safe,
            "single pthread_once-only mutex init should be Safe: {:?}",
            report.diagnostics
        );

        // Direct call alongside `pthread_once` -> still Unsafe.
        let direct_call_src = r#"
static pthread_once_t init_once = PTHREAD_ONCE_INIT;
static pthread_mutex_t g_lock;

void init_global_lock(void) {
    pthread_mutex_init(&g_lock, ((void *)0));
}

int entry_a(void) {
    pthread_once(&init_once, init_global_lock);
    init_global_lock();
    return 0;
}
"#;
        let report = analyze_c_units_parallel(
            &[("once_direct.c".into(), direct_call_src.into())],
            &contracts,
        );
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unsafe,
            "direct call to pthread_once init function must stay Unsafe: {:?}",
            report.diagnostics
        );

        // Two distinct `pthread_once_t` controls targeting the same init function -> still Unsafe.
        let multi_once_src = r#"
static pthread_once_t init_once_a = PTHREAD_ONCE_INIT;
static pthread_once_t init_once_b = PTHREAD_ONCE_INIT;
static pthread_mutex_t g_lock;

void init_global_lock(void) {
    pthread_mutex_init(&g_lock, ((void *)0));
}

int entry_a(void) {
    pthread_once(&init_once_a, init_global_lock);
    return 0;
}

int entry_b(void) {
    pthread_once(&init_once_b, init_global_lock);
    return 0;
}
"#;
        let report = analyze_c_units_parallel(
            &[("once_multi.c".into(), multi_once_src.into())],
            &contracts,
        );
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unsafe,
            "two distinct pthread_once controls for one init function must stay Unsafe: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn a_detached_write_is_unsafe_only_where_the_member_itself_is_written() {
        let contracts = contracts_with_worker("");
        let verdict = |write: &str| {
            let src = format!(
                r#"
struct cfg {{ int on; int *slots; }};
struct reload {{ struct cfg *config; }};
static void *do_reload(void *data) {{
    struct reload *r = data;
    {write}
    return 0;
}}
int trigger(struct reload *r) {{
    pthread_t tid;
    pthread_attr_t attr;
    pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
    pthread_create(&tid, &attr, do_reload, r);
    return 0;
}}
"#
            );
            analyze_c_units_parallel(&[("d.c".into(), src)], &contracts).verdict
        };
        assert_eq!(verdict("r->config->on = 1;"), ParallelVerdict::Unsafe);
        assert_eq!(verdict("r->config->on++;"), ParallelVerdict::Unsafe);
        // What is written depends on the member's type or on the callee.
        assert_eq!(
            verdict("r->config->slots[0] = 1;"),
            ParallelVerdict::Unknown
        );
        assert_eq!(verdict("*r->config->slots = 1;"), ParallelVerdict::Unknown);
        assert_eq!(verdict("set(&r->config->on);"), ParallelVerdict::Unknown);
    }

    #[test]
    fn detached_thread_unlocked_chained_write_is_unsafe() {
        let contracts = contracts_with_worker("");
        let src = r#"
struct flb_config {
    int enable_hot_reload;
};
struct flb_ctx {
    struct flb_config *config;
};
struct reload_ctx {
    struct flb_ctx *flb;
};

static void *do_reload(void *data) {
    struct reload_ctx *reload = data;
    reload->flb->config->enable_hot_reload = 1;
    return 0;
}

int trigger_reload(struct reload_ctx *reload) {
    pthread_t tid;
    pthread_attr_t attr;
    pthread_attr_init(&attr);
    pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
    pthread_create(&tid, &attr, do_reload, reload);
    return 0;
}
"#;
        let report = analyze_c_units_parallel(&[("fleet.c".into(), src.into())], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Unsafe,
            "S2: detached thread performing unlocked chained write must be Unsafe: {:?}",
            report.diagnostics
        );
        assert!(report.diagnostics.iter().any(|d| matches!(
            &d.kind,
            ParallelDiagnosticKind::DetachedThreadUnsynchronizedWrite { field, spawner }
                if field == "enable_hot_reload" && spawner == "trigger_reload"
        )));
    }

    #[test]
    fn single_threaded_and_multi_threaded_contracts_classify_conditional_vs_blocking_unsafe() {
        let contract_src = r#"
module contract;
#import std.contract.parallel;

extern fn pthread_create(t: ptr<mut, u8>, a: ptr<const, u8>, entry: fnptr, arg: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel {
        spawn #entry(#arg) -> #t;
    };
};

extern fn init_mode(v: i32) -> unit
contract {
    requires parallel_contract_v1;
    quant #parallel {
        single_threaded;
    };
};

extern fn worker_read_mode(arg: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel {
        multi_threaded;
    };
};
"#;
        let contracts = qcore_contract::parallel_contract::load_parallel_contracts(
            &BTreeMap::from([("test.qv".to_owned(), contract_src.to_owned())]),
        )
        .unwrap();
        let src = r#"
static int g_mode = 0;
static int g_hits = 0;

void *init_mode(void *arg) {
    g_mode = 1;
    return arg;
}

void *worker_read_mode(void *arg) {
    int x = g_mode;
    g_hits = g_hits + x;
    return 0;
}

void launch(void *arg) {
    pthread_t t0;
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t0, 0, init_mode, arg);
    pthread_create(&t1, 0, worker_read_mode, arg);
    pthread_create(&t2, 0, worker_read_mode, arg);
}
"#;
        let report = analyze_c_units_parallel(&[("domain.c".into(), src.into())], &contracts);
        assert_eq!(report.verdict, ParallelVerdict::Unsafe);
        // `g_mode` race involves `single_threaded` `init_mode` -> ConditionalSingleThreadRace (Low).
        assert!(
            report.diagnostics.iter().any(|d| {
                d.verdict == ParallelVerdict::Unsafe
                    && d.severity == Some(UnsafeSeverity::Low)
                    && matches!(
                        &d.kind,
                        ParallelDiagnosticKind::ConditionalSingleThreadRace {
                            field,
                            single_threaded_function,
                            ..
                        } if field == "g_mode" && single_threaded_function == "init_mode"
                    )
            }),
            "expected ConditionalSingleThreadRace (Low) on g_mode, got {:?}",
            report.diagnostics
        );
        // `g_hits` race is multi_threaded vs multi_threaded -> unconditional Unclassified Unsafe.
        assert!(
            report.diagnostics.iter().any(|d| {
                d.verdict == ParallelVerdict::Unsafe
                    && d.severity.is_none()
                    && matches!(
                        &d.kind,
                        ParallelDiagnosticKind::UnsynchronizedRace { field, .. } if field == "g_hits"
                    )
            }),
            "expected unconditional UnsynchronizedRace on g_hits, got {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn thread_local_globals_and_c11_mtx_lock_are_race_free() {
        let contracts = qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let src = r#"
static __thread int tls_flag = 0;
static _Thread_local void *tls_arg = 0;
static int g_locked_cnt = 0;
static int g_mtx;

static void *worker(void *arg) {
    tls_flag = 1;
    tls_arg = arg;
    mtx_lock(&g_mtx);
    g_locked_cnt = g_locked_cnt + 1;
    mtx_unlock(&g_mtx);
    return 0;
}

void spawn_two(void *arg) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker, arg);
    pthread_create(&t2, 0, worker, arg);
}
"#;
        let report = analyze_c_units_parallel(&[("tls_mtx.c".into(), src.into())], &contracts);
        assert_eq!(
            report.verdict,
            ParallelVerdict::Safe,
            "TLS globals and C11 mtx_lock-protected global must be Safe: {:?}",
            report.diagnostics
        );
    }

    #[test]
    fn static_mutex_handle_aliases_resolve_across_functions_and_stay_fail_closed() {
        let contracts = qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let same_static_mutex_src = r#"
static int g_shared_list = 0;

static void *worker_a(void *arg) {
    void *mtx_a;
    mtx_a = sqlite3MutexAlloc(SQLITE_MUTEX_STATIC_MAIN);
    sqlite3_mutex_enter(mtx_a);
    g_shared_list = g_shared_list + 1;
    sqlite3_mutex_leave(mtx_a);
    return arg;
}

static void *worker_b(void *arg) {
    void *mtx_b;
    mtx_b = sqlite3MutexAlloc(SQLITE_MUTEX_STATIC_MAIN);
    sqlite3_mutex_enter(mtx_b);
    g_shared_list = g_shared_list - 1;
    sqlite3_mutex_leave(mtx_b);
    return arg;
}

void launch(void *arg) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker_a, arg);
    pthread_create(&t2, 0, worker_b, arg);
}
"#;
        let safe_report = analyze_c_units_parallel(
            &[("same_static_mtx.c".into(), same_static_mutex_src.into())],
            &contracts,
        );
        assert_eq!(
            safe_report.verdict,
            ParallelVerdict::Safe,
            "same static_mutex constant via distinct locals must be Safe: {:?}",
            safe_report.diagnostics
        );

        let different_static_mutex_src = r#"
static int g_shared_list = 0;

static void *worker_a(void *arg) {
    void *mtx_a;
    mtx_a = sqlite3MutexAlloc(SQLITE_MUTEX_STATIC_MAIN);
    sqlite3_mutex_enter(mtx_a);
    g_shared_list = g_shared_list + 1;
    sqlite3_mutex_leave(mtx_a);
    return arg;
}

static void *worker_b(void *arg) {
    void *mtx_b;
    mtx_b = sqlite3MutexAlloc(SQLITE_MUTEX_STATIC_MEM);
    sqlite3_mutex_enter(mtx_b);
    g_shared_list = g_shared_list - 1;
    sqlite3_mutex_leave(mtx_b);
    return arg;
}

void launch(void *arg) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker_a, arg);
    pthread_create(&t2, 0, worker_b, arg);
}
"#;
        let unsafe_report = analyze_c_units_parallel(
            &[(
                "diff_static_mtx.c".into(),
                different_static_mutex_src.into(),
            )],
            &contracts,
        );
        assert_eq!(
            unsafe_report.verdict,
            ParallelVerdict::Unsafe,
            "distinct static_mutex constants must remain Unsafe: {:?}",
            unsafe_report.diagnostics
        );
    }

    #[test]
    fn typedef_value_and_handle_helper_params_disjoint_from_shared_context_are_safe_and_shared_stays_unknown()
     {
        let contracts = qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let safe_src = r#"
struct worker_ctx {
    int id;
};

static int inspect_value_and_stream(value_obj_t obj, stream_handle_t st) {
    if (obj.via.flag) {
        return ((stream_state_t *)st->state)->status;
    }
    return obj.via.map.size;
}

static void *worker(void *arg) {
    struct worker_ctx *ctx = arg;
    value_obj_t local_obj;
    stream_handle_t local_st;
    int r = inspect_value_and_stream(local_obj, local_st);
    return ctx;
}

void launch(void *arg) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker, arg);
    pthread_create(&t2, 0, worker, arg);
}
"#;
        let safe_report = analyze_c_units_parallel(
            &[("typedef_disjoint.c".into(), safe_src.into())],
            &contracts,
        );
        assert_eq!(
            safe_report.verdict,
            ParallelVerdict::Safe,
            "helper chaining on typedef params disjoint from shared worker context must be Safe: {:?}",
            safe_report.diagnostics
        );

        let shared_src = r#"
static int inspect_shared(shared_ctx_t ctx) {
    return ctx.inner.flag;
}

static void *worker(void *arg) {
    shared_ctx_t *ctx = arg;
    int r = inspect_shared(*ctx);
    return ctx;
}

void launch(void *arg) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker, arg);
    pthread_create(&t2, 0, worker, arg);
}
"#;
        let unknown_report = analyze_c_units_parallel(
            &[("typedef_shared.c".into(), shared_src.into())],
            &contracts,
        );
        assert_eq!(
            unknown_report.verdict,
            ParallelVerdict::Unknown,
            "helper chaining on a typedef param matching the shared worker context type must stay Unknown: {:?}",
            unknown_report.diagnostics
        );
    }

    #[test]
    fn single_threaded_helper_contract_exempts_unread_base_while_uncontracted_stays_unknown() {
        let mut contracts =
            qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let extra =
            qcore_contract::parallel_contract::load_parallel_contracts(&BTreeMap::from([(
                "single_threaded_helper.qv".to_owned(),
                r#"
module contract;
#import std.contract.parallel;

extern fn vm_helper_confined(vm: ptr<mut, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel {
        single_threaded;
        async_signal_unsafe;
    };
};
"#
                .to_owned(),
            )]))
            .unwrap();
        contracts.extend(extra).unwrap();

        let src = r#"
static int vm_helper_confined(void *vm) {
    return ((vm_state_t *)vm)->inner.flag;
}

static void *worker(void *arg) {
    int r = vm_helper_confined(arg);
    return arg;
}

void launch(void *arg) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker, arg);
    pthread_create(&t2, 0, worker, arg);
}
"#;
        let safe_report =
            analyze_c_units_parallel(&[("vm_confined.c".into(), src.into())], &contracts);
        assert_eq!(
            safe_report.verdict,
            ParallelVerdict::Safe,
            "single_threaded contracted helper must not report multi-worker unread-base Unknown: {:?}",
            safe_report.diagnostics
        );

        let uncontracted_src = src.replace("vm_helper_confined", "vm_helper_uncontracted");
        let unknown_report = analyze_c_units_parallel(
            &[("vm_uncontracted.c".into(), uncontracted_src)],
            &contracts,
        );
        assert_eq!(
            unknown_report.verdict,
            ParallelVerdict::Unknown,
            "uncontracted helper with unread-base access must remain Unknown: {:?}",
            unknown_report.diagnostics
        );
    }

    #[test]
    fn detached_helper_disjoint_param_type_is_safe_while_shared_param_type_stays_unsafe() {
        let contracts = qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let safe_src = r#"
struct detached_ctx {
    int mode;
};
struct local_arena {
    int used;
};

static void bump_local_arena(struct local_arena *a) {
    a->used = a->used + 1;
}

static void *detached_worker(void *arg) {
    struct detached_ctx *ctx = arg;
    struct local_arena local;
    bump_local_arena(&local);
    return ctx;
}

void spawn_detached(struct detached_ctx *ctx) {
    pthread_t tid;
    pthread_attr_t attr;
    pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
    pthread_create(&tid, &attr, detached_worker, ctx);
}
"#;
        let safe_report = analyze_c_units_parallel(
            &[("detached_disjoint.c".into(), safe_src.into())],
            &contracts,
        );
        assert_eq!(
            safe_report.verdict,
            ParallelVerdict::Safe,
            "detached helper writing a disjoint struct parameter must be Safe: {:?}",
            safe_report.diagnostics
        );

        let unsafe_src = r#"
struct detached_ctx {
    int mode;
};

static void mutate_shared_ctx(struct detached_ctx *ctx) {
    ctx->mode = 1;
}

static void *detached_worker(void *arg) {
    struct detached_ctx *ctx = arg;
    mutate_shared_ctx(ctx);
    return ctx;
}

void spawn_detached(struct detached_ctx *ctx) {
    pthread_t tid;
    pthread_attr_t attr;
    pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
    pthread_create(&tid, &attr, detached_worker, ctx);
}
"#;
        let unsafe_report = analyze_c_units_parallel(
            &[("detached_shared.c".into(), unsafe_src.into())],
            &contracts,
        );
        assert_eq!(
            unsafe_report.verdict,
            ParallelVerdict::Unsafe,
            "detached helper writing the shared detached context type must remain Unsafe: {:?}",
            unsafe_report.diagnostics
        );
    }

    #[test]
    fn immutable_member_chained_read_is_safe_and_write_or_kept_address_stays_unsafe_or_unknown() {
        let mut contracts =
            qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let extra =
            qcore_contract::parallel_contract::load_parallel_contracts(&BTreeMap::from([(
                "immutable_chained.qv".to_owned(),
                r#"
module contract;
#import std.contract.parallel;

extern fn __immutable_test_members() -> unit
contract {
    requires parallel_contract_v1;
    quant #parallel {
        immutable_member cfg.level;
    };
};
"#
                .to_owned(),
            )]))
            .unwrap();
        contracts.extend(extra).unwrap();

        let make_src = |stmt: &str| {
            format!(
                r#"
struct inner_cfg {{ int level; int mutable_flag; }};
struct plugin_ctx {{ struct inner_cfg *cfg; }};

static int read_helper(struct plugin_ctx *ctx) {{
    {stmt}
    return 0;
}}

static void *worker(void *arg) {{
    struct plugin_ctx *ctx = arg;
    return (void *)(long)read_helper(ctx);
}}

void launch(struct plugin_ctx *ctx) {{
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker, ctx);
    pthread_create(&t2, 0, worker, ctx);
}}
"#
            )
        };

        let safe_report = analyze_c_units_parallel(
            &[("imm_read.c".into(), make_src("int x = ctx->cfg->level;"))],
            &contracts,
        );
        assert_eq!(
            safe_report.verdict,
            ParallelVerdict::Safe,
            "chained read of contracted immutable_member must be Safe: {:?}",
            safe_report.diagnostics
        );

        let write_report = analyze_c_units_parallel(
            &[("imm_write.c".into(), make_src("ctx->cfg->level = 2;"))],
            &contracts,
        );
        assert_eq!(
            write_report.verdict,
            ParallelVerdict::Unsafe,
            "chained write of contracted immutable_member must be Unsafe: {:?}",
            write_report.diagnostics
        );

        let addr_report = analyze_c_units_parallel(
            &[("imm_addr.c".into(), make_src("int *p = &ctx->cfg->level;"))],
            &contracts,
        );
        assert_eq!(
            addr_report.verdict,
            ParallelVerdict::Unknown,
            "taking address of contracted immutable_member must remain Unknown: {:?}",
            addr_report.diagnostics
        );

        let uncontracted_report = analyze_c_units_parallel(
            &[(
                "imm_other.c".into(),
                make_src("int y = ctx->cfg->mutable_flag;"),
            )],
            &contracts,
        );
        assert_eq!(
            uncontracted_report.verdict,
            ParallelVerdict::Unknown,
            "uncontracted chained member read must remain Unknown: {:?}",
            uncontracted_report.diagnostics
        );
    }

    #[test]
    fn typedef_local_variable_shadows_file_scope_global_while_unshadowed_global_stays_unsafe() {
        let contracts = qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let shadowed_src = r#"
static int name = 0;

static void *worker(void *arg) {
    str_handle_t name = 0;
    name = make_str();
    use_str(name);
    return arg;
}

void launch(void *arg) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker, arg);
    pthread_create(&t2, 0, worker, arg);
}
"#;
        let safe_report = analyze_c_units_parallel(
            &[("shadowed_typedef.c".into(), shadowed_src.into())],
            &contracts,
        );
        assert_eq!(
            safe_report.verdict,
            ParallelVerdict::Safe,
            "typedef-declared local variable must shadow file-scope global of same name: {:?}",
            safe_report.diagnostics
        );

        let unshadowed_src = r#"
static int name = 0;

static void *worker(void *arg) {
    name = 1;
    return arg;
}

void launch(void *arg) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker, arg);
    pthread_create(&t2, 0, worker, arg);
}
"#;
        let unsafe_report = analyze_c_units_parallel(
            &[("unshadowed_global.c".into(), unshadowed_src.into())],
            &contracts,
        );
        assert_eq!(
            unsafe_report.verdict,
            ParallelVerdict::Unsafe,
            "unshadowed file-scope global write must remain Unsafe: {:?}",
            unsafe_report.diagnostics
        );
    }

    #[test]
    fn parallel_initialized_and_read_only_contracts_prove_safe_and_catch_unauthorized_writes() {
        let mut contracts =
            qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let extra =
            qcore_contract::parallel_contract::load_parallel_contracts(&BTreeMap::from([(
                "init_and_ro.qv".to_owned(),
                r#"
module contract;
#import std.contract.parallel;

extern fn inspect_list_ro(list: ptr<const, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel read_only #list;
};

extern fn __init_once_test_members() -> unit
contract {
    requires parallel_contract_v1;
    quant #parallel {
        parallel_initialized stream.user_data by conn_init;
    };
};
"#
                .to_owned(),
            )]))
            .unwrap();
        contracts.extend(extra).unwrap();

        let safe_src = r#"
struct inner_stream { void *user_data; };
struct req_ctx { struct inner_stream *stream; int fields; };

static void conn_init(struct req_ctx *r, void *ud) {
    r->stream->user_data = ud;
}

static int handle_req(struct req_ctx *r) {
    void *ud = r->stream->user_data;
    int n = inspect_list_ro(&r->fields);
    return n + (ud != 0);
}

static void *worker(void *arg) {
    struct req_ctx *r = arg;
    conn_init(r, arg);
    return (void *)(long)handle_req(r);
}

void launch(struct req_ctx *r) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker, r);
    pthread_create(&t2, 0, worker, r);
}
"#;
        let safe_report =
            analyze_c_units_parallel(&[("init_ro_safe.c".into(), safe_src.into())], &contracts);
        assert_eq!(
            safe_report.verdict,
            ParallelVerdict::Safe,
            "write in designated init_fn, read in worker, and read_only &member call must be Safe: {:?}",
            safe_report.diagnostics
        );

        let bad_write_src = safe_src.replace(
            "void *ud = r->stream->user_data;",
            "r->stream->user_data = 0; void *ud = 0;",
        );
        let unsafe_report =
            analyze_c_units_parallel(&[("init_bad_write.c".into(), bad_write_src)], &contracts);
        assert_eq!(
            unsafe_report.verdict,
            ParallelVerdict::Unsafe,
            "write to parallel_initialized member outside init_fn must be Unsafe: {:?}",
            unsafe_report.diagnostics
        );

        let uncontracted_call_src = safe_src.replace("inspect_list_ro", "mutate_list_unknown");
        let unknown_report = analyze_c_units_parallel(
            &[("ro_uncontracted.c".into(), uncontracted_call_src)],
            &contracts,
        );
        assert_eq!(
            unknown_report.verdict,
            ParallelVerdict::Unknown,
            "passing &member to uncontracted callee must remain Unknown: {:?}",
            unknown_report.diagnostics
        );
    }

    /// Card PARALLEL-RACE-WHOLE-OBJECT-WRITES: whole-object stores (`*ctx = other`,
    /// `ctx[0] = other`, `memset(ctx, ...)`, `memcpy(ctx, ...)`) write every member
    /// of the shared object, and passing a shared root to a callee with neither
    /// body nor contract refuses the report (`Unknown`).
    #[test]
    fn whole_object_writes_and_uncontracted_root_calls_are_fail_closed() {
        let mut contracts =
            qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let extra =
            qcore_contract::parallel_contract::load_parallel_contracts(&BTreeMap::from([(
                "whole_obj_ro.qv".to_owned(),
                r#"
module contract;
#import std.contract.parallel;

extern fn inspect_whole_ro(c: ptr<const, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel read_only #c;
};
"#
                .to_owned(),
            )]))
            .unwrap();
        contracts.extend(extra).unwrap();

        let make_pair = |worker_body: &str, master_body: &str, helper: &str| {
            format!(
                r#"
struct job {{ int n; int count; int limit; pthread_mutex_t lock; }};
{helper}
void *worker_fn(void *arg) {{
    struct job *ctx = arg;
    struct job other;
    struct job *own = 0;
    {worker_body}
    return 0;
}}
int run_master(struct job *ctx) {{
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    {master_body}
    pthread_join(tid, 0);
    return 0;
}}
"#
            )
        };

        // Fail-closed negative controls: whole-object writes without lock beside
        // a spawner that reads `ctx->n` must report Unsafe, never Safe.
        for stmt in [
            "*ctx = other;",
            "(*ctx) = other;",
            "ctx[0] = other;",
            "*(ctx + 1) = other;",
            "((struct job *)ctx)[0] = other;",
            "memset(ctx, 0, sizeof(*ctx));",
            "memcpy(ctx, &other, sizeof(*ctx));",
            "memmove(ctx, &other, sizeof(*ctx));",
            "bzero(ctx, sizeof(*ctx));",
        ] {
            let report = analyze_c_units_parallel(
                &[(
                    "whole_write.c".into(),
                    make_pair(stmt, "int v = ctx->n;", ""),
                )],
                &contracts,
            );
            assert_eq!(
                report.verdict,
                ParallelVerdict::Unsafe,
                "unlocked whole-object write `{stmt}` beside concurrent read must be Unsafe: {:?}",
                report.diagnostics
            );
        }

        // Positive control: the same whole-object writes under a common lock are Safe.
        for stmt in [
            "*ctx = other;",
            "memset(ctx, 0, sizeof(*ctx));",
            "memcpy(ctx, &other, sizeof(*ctx));",
        ] {
            let worker =
                format!("pthread_mutex_lock(&ctx->lock); {stmt} pthread_mutex_unlock(&ctx->lock);");
            let master =
                "pthread_mutex_lock(&ctx->lock); int v = ctx->n; pthread_mutex_unlock(&ctx->lock);";
            let report = analyze_c_units_parallel(
                &[("whole_locked.c".into(), make_pair(&worker, master, ""))],
                &contracts,
            );
            assert_eq!(
                report.verdict,
                ParallelVerdict::Safe,
                "locked whole-object write `{stmt}` with common lock must be Safe: {:?}",
                report.diagnostics
            );
        }

        // Whole-object read (`memcpy(&other, ctx, ...)`) races with unlocked write
        // in spawner (Unsafe) and is Safe beside read-only spawner.
        let read_vs_write = analyze_c_units_parallel(
            &[(
                "whole_read_race.c".into(),
                make_pair("memcpy(&other, ctx, sizeof(*ctx));", "ctx->n = 1;", ""),
            )],
            &contracts,
        );
        assert_eq!(
            read_vs_write.verdict,
            ParallelVerdict::Unsafe,
            "whole-object read via memcpy beside unlocked write must be Unsafe: {:?}",
            read_vs_write.diagnostics
        );
        let read_vs_read = analyze_c_units_parallel(
            &[(
                "whole_read_safe.c".into(),
                make_pair("memcpy(&other, ctx, sizeof(*ctx));", "int v = ctx->n;", ""),
            )],
            &contracts,
        );
        assert_eq!(
            read_vs_read.verdict,
            ParallelVerdict::Safe,
            "whole-object read via memcpy beside read-only spawner must be Safe: {:?}",
            read_vs_read.diagnostics
        );

        // Positive control: whole-object writes on a local non-shared object stay Safe.
        let local_report = analyze_c_units_parallel(
            &[(
                "whole_local.c".into(),
                make_pair(
                    "*own = other; memset(own, 0, sizeof(*own)); undefined_elsewhere(own);",
                    "int v = ctx->n;",
                    "",
                ),
            )],
            &contracts,
        );
        assert_eq!(
            local_report.verdict,
            ParallelVerdict::Safe,
            "whole-object writes and external calls on non-shared locals must stay Safe: {:?}",
            local_report.diagnostics
        );

        // Fail-closed negative control: shared root handed to a callee with neither
        // body nor contract refuses the report (Unknown), with or without a lock.
        for worker in [
            "undefined_elsewhere(ctx);",
            "pthread_mutex_lock(&ctx->lock); undefined_elsewhere(ctx); pthread_mutex_unlock(&ctx->lock);",
        ] {
            let report = analyze_c_units_parallel(
                &[(
                    "whole_ext.c".into(),
                    make_pair(worker, "int v = ctx->n;", ""),
                )],
                &contracts,
            );
            assert_eq!(
                report.verdict,
                ParallelVerdict::Unknown,
                "passing shared root to bodyless uncontracted callee `{worker}` must be Unknown: {:?}",
                report.diagnostics
            );
        }

        // Master passing shared root to bodyless uncontracted callee while worker
        // is live refuses (Unknown); after join is Safe.
        let master_live_ext = analyze_c_units_parallel(
            &[(
                "master_live_ext.c".into(),
                make_pair("int v = ctx->n;", "undefined_elsewhere(ctx);", ""),
            )],
            &contracts,
        );
        assert_eq!(
            master_live_ext.verdict,
            ParallelVerdict::Unknown,
            "master passing live shared root to bodyless uncontracted callee must be Unknown: {:?}",
            master_live_ext.diagnostics
        );
        let master_post_join = r#"
struct job { int n; };
void *worker_fn(void *arg) { struct job *ctx = arg; int v = ctx->n; return 0; }
int run_master(struct job *ctx) {
    pthread_t tid;
    struct job other;
    pthread_create(&tid, 0, worker_fn, ctx);
    pthread_join(tid, 0);
    *ctx = other;
    undefined_elsewhere(ctx);
    return 0;
}
"#;
        let post_join_report = analyze_c_units_parallel(
            &[("master_post_join.c".into(), master_post_join.into())],
            &contracts,
        );
        assert_eq!(
            post_join_report.verdict,
            ParallelVerdict::Safe,
            "whole-object write and external call after pthread_join must be Safe: {:?}",
            post_join_report.diagnostics
        );

        // Positive control: callee WITH a body in the audited translation units
        // (reading only) is Safe, and callee WITH a `read_only` contract is Safe
        // beside a read and Unsafe beside an unlocked write.
        let with_body = analyze_c_units_parallel(
            &[(
                "whole_body.c".into(),
                make_pair(
                    "read_helper(ctx);",
                    "int v = ctx->n;",
                    "static int read_helper(struct job *c) { return c->n; }",
                ),
            )],
            &contracts,
        );
        assert_eq!(
            with_body.verdict,
            ParallelVerdict::Safe,
            "passing shared root to a helper with an audited read-only body must be Safe: {:?}",
            with_body.diagnostics
        );
        let with_ro_safe = analyze_c_units_parallel(
            &[(
                "whole_ro_safe.c".into(),
                make_pair("inspect_whole_ro(ctx);", "int v = ctx->n;", ""),
            )],
            &contracts,
        );
        assert_eq!(
            with_ro_safe.verdict,
            ParallelVerdict::Safe,
            "passing shared root to read_only contracted callee beside read must be Safe: {:?}",
            with_ro_safe.diagnostics
        );
        let with_ro_unsafe = analyze_c_units_parallel(
            &[(
                "whole_ro_unsafe.c".into(),
                make_pair("inspect_whole_ro(ctx);", "ctx->n = 1;", ""),
            )],
            &contracts,
        );
        assert_eq!(
            with_ro_unsafe.verdict,
            ParallelVerdict::Unsafe,
            "passing shared root to read_only contracted callee beside unlocked write must be Unsafe: {:?}",
            with_ro_unsafe.diagnostics
        );

        // Master value-object write (`&ctx` spawned, then `ctx = other;` before join) is Unsafe.
        let value_root_src = r#"
struct job { int n; };
void *worker_fn(void *arg) { struct job *ctx = arg; int v = ctx->n; return 0; }
int run_master(void) {
    pthread_t tid;
    struct job ctx;
    struct job other;
    pthread_create(&tid, 0, worker_fn, &ctx);
    ctx = other;
    pthread_join(tid, 0);
    return 0;
}
"#;
        let value_root_report = analyze_c_units_parallel(
            &[("value_root.c".into(), value_root_src.into())],
            &contracts,
        );
        assert_eq!(
            value_root_report.verdict,
            ParallelVerdict::Unsafe,
            "writing a value root spawned by &ctx before join must be Unsafe: {:?}",
            value_root_report.diagnostics
        );

        // Disciplines: guarded_by and immutable both catch whole-object writes.
        let guarded_contracts = contracts_with_worker(GUARDED_JOB);
        let guarded_unlocked = analyze_c_units_parallel(
            &[(
                "whole_guarded_unlocked.c".into(),
                make_pair("*ctx = other;", "", ""),
            )],
            &guarded_contracts,
        );
        assert_eq!(
            guarded_unlocked.verdict,
            ParallelVerdict::Unsafe,
            "whole-object write without guarded_by lock must be Unsafe: {:?}",
            guarded_unlocked.diagnostics
        );
        let immutable_locked = analyze_c_units_parallel(
            &[(
                "whole_immutable_locked.c".into(),
                make_pair(
                    "pthread_mutex_lock(&ctx->lock); *ctx = other; pthread_mutex_unlock(&ctx->lock);",
                    "",
                    "",
                ),
            )],
            &guarded_contracts,
        );
        assert_eq!(
            immutable_locked.verdict,
            ParallelVerdict::Unsafe,
            "whole-object write overwrites immutable member even under lock and must be Unsafe: {:?}",
            immutable_locked.diagnostics
        );
    }

    /// Card PARALLEL-RACE-ARRAY-MEMBER-DECAY: an array member used as a value
    /// (`ctx->buf` where `buf` is declared `int buf[16]`) decays to `&ctx->buf[0]`.
    /// Mutating stdlib ops (`memcpy`, `memset`, `memmove`, `bzero`), unmodeled
    /// callees (`work(ctx->buf)`), and pointer escapes (`int *q = ctx->buf;`)
    /// must never be certified `Safe` without synchronization, while race-free
    /// read-only uses (`ctx->buf[0]`, `*ctx->buf`, `memcmp`, `read_only` callee,
    /// `sizeof`) stay `Safe`.
    #[test]
    fn array_member_decay_is_not_recorded_as_plain_read() {
        let mut contracts =
            qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let extra =
            qcore_contract::parallel_contract::load_parallel_contracts(&BTreeMap::from([(
                "array_decay_ro.qv".to_owned(),
                r#"
module contract;
#import std.contract.parallel;

extern fn inspect_buf_ro(b: ptr<const, u8>) -> i32
contract {
    requires parallel_contract_v1;
    quant #parallel read_only #b;
};
"#
                .to_owned(),
            )]))
            .unwrap();
        contracts.extend(extra).unwrap();

        let make_src = |worker_body: &str, master_body: &str| {
            format!(
                r#"
struct job {{
    int buf[16];
    int mat[4][4];
    int count;
    int *ptr;
    pthread_mutex_t lock;
}};
void *worker_fn(void *arg) {{
    struct job *ctx = arg;
    struct job *own = 0;
    int x[4];
    int dst[4];
    {worker_body}
    return 0;
}}
int run_master(struct job *ctx) {{
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    {master_body}
    pthread_join(tid, 0);
    return 0;
}}
"#
            )
        };

        // 1. Mutating memops on decaying array member without lock beside
        //    spawner reading `ctx->buf[0]` -> Unsafe.
        for stmt in [
            "memcpy(ctx->buf, x, 4);",
            "memmove(ctx->buf, x, 4);",
            "memset(ctx->buf, 0, 4);",
            "bzero(ctx->buf, 4);",
            "memcpy(ctx->mat[0], x, 4);",
        ] {
            let master = if stmt.contains("mat") {
                "int v = ctx->mat[0][0];"
            } else {
                "int v = ctx->buf[0];"
            };
            let report = analyze_c_units_parallel(
                &[("arr_mut.c".into(), make_src(stmt, master))],
                &contracts,
            );
            assert_eq!(
                report.verdict,
                ParallelVerdict::Unsafe,
                "unlocked mutating op `{stmt}` on array member must be Unsafe: {:?}",
                report.diagnostics
            );
        }

        // 2. Pointer escape of decaying array member -> Unknown, even under lock.
        for stmt in [
            "int *q = ctx->buf; q[0] = 1;",
            "int *q; q = ctx->buf; q[0] = 1;",
            "int *q = (int *)ctx->buf; q[0] = 1;",
            "int *q = ctx->buf + 1; q[0] = 1;",
            "int *q = ctx->mat[0]; q[0] = 1;",
            "work(ctx->buf + 1);",
        ] {
            let unlocked = analyze_c_units_parallel(
                &[("arr_esc.c".into(), make_src(stmt, "int v = ctx->buf[0];"))],
                &contracts,
            );
            assert_eq!(
                unlocked.verdict,
                ParallelVerdict::Unknown,
                "unlocked escape `{stmt}` on array member must be Unknown: {:?}",
                unlocked.diagnostics
            );
            let locked_worker =
                format!("pthread_mutex_lock(&ctx->lock); {stmt} pthread_mutex_unlock(&ctx->lock);");
            let locked_master = "pthread_mutex_lock(&ctx->lock); int v = ctx->buf[0]; pthread_mutex_unlock(&ctx->lock);";
            let locked = analyze_c_units_parallel(
                &[(
                    "arr_esc_locked.c".into(),
                    make_src(&locked_worker, locked_master),
                )],
                &contracts,
            );
            assert_eq!(
                locked.verdict,
                ParallelVerdict::Unknown,
                "locked escape `{stmt}` on array member must stay Unknown: {:?}",
                locked.diagnostics
            );
        }

        // 3. Unmodeled callee taking decaying array member -> Unknown without
        //    lock, Safe with common lock.
        let unmodeled_unlocked = analyze_c_units_parallel(
            &[(
                "arr_call.c".into(),
                make_src("work(ctx->buf);", "int v = ctx->buf[0];"),
            )],
            &contracts,
        );
        assert_eq!(
            unmodeled_unlocked.verdict,
            ParallelVerdict::Unknown,
            "passing array member to unmodeled callee without lock must be Unknown: {:?}",
            unmodeled_unlocked.diagnostics
        );
        let unmodeled_locked = analyze_c_units_parallel(
            &[(
                "arr_call_locked.c".into(),
                make_src(
                    "pthread_mutex_lock(&ctx->lock); work(ctx->buf); pthread_mutex_unlock(&ctx->lock);",
                    "pthread_mutex_lock(&ctx->lock); int v = ctx->buf[0]; pthread_mutex_unlock(&ctx->lock);",
                ),
            )],
            &contracts,
        );
        assert_eq!(
            unmodeled_locked.verdict,
            ParallelVerdict::Safe,
            "passing array member to callee under common lock must be Safe: {:?}",
            unmodeled_locked.diagnostics
        );

        // 4. Positive controls: race-free read-only uses stay Safe.
        for stmt in [
            "int v = ctx->buf[0];",
            "int v = *ctx->buf;",
            "int v = ctx->mat[0][0];",
            "memcpy(dst, ctx->buf, 4);",
            "memcmp(ctx->buf, dst, 4);",
            "inspect_buf_ro(ctx->buf);",
            "int sz = sizeof(ctx->buf);",
            "if (ctx->buf == dst) { work(); }",
            "int v = ctx->count;",
            "work(ctx->count);",
            "int *q = ctx->ptr;",
            "memcpy(own->buf, x, 4); int *q = own->buf; q[0] = 1;",
        ] {
            let report = analyze_c_units_parallel(
                &[("arr_ro.c".into(), make_src(stmt, "int v = ctx->buf[0];"))],
                &contracts,
            );
            assert_eq!(
                report.verdict,
                ParallelVerdict::Safe,
                "read-only or local use `{stmt}` must stay Safe: {:?}",
                report.diagnostics
            );
        }
    }

    /// Card PARALLEL-RACE-ADDRESS-TAKING-CALLEES: standard synchronizing and
    /// atomic address-taking callees (`pthread_cond_*`, `pthread_mutex_*`,
    /// `__atomic_*`, `atomic_*`) and audited same-TU read-only helpers taking
    /// `&u->base` / `&ctx->field` do not produce false `Unknown` refusals,
    /// while mutating, escaping, non-atomic out-param, and unmodeled callees
    /// stay fail-closed (`Unknown` or `Unsafe`).
    #[test]
    fn address_taking_sync_atomic_and_readonly_callees_are_precise_and_fail_closed() {
        let contracts = qcore_contract::parallel_contract::builtin_parallel_contracts().unwrap();
        let guarded = contracts_with_worker(GUARDED_JOB);

        // 1. Standard synchronizing & atomic address-taking callees without a lock -> Safe.
        let make_sync_src = |worker_body: &str, master_body: &str| {
            format!(
                r#"
struct sync_ctx {{
    int cv;
    int mtx;
    int n;
    int out;
    int exp;
    int val;
}};
void *worker_fn(void *arg) {{
    struct sync_ctx *ctx = arg;
    {worker_body}
    return 0;
}}
int run_master(struct sync_ctx *ctx) {{
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    {master_body}
    pthread_join(tid, 0);
    return 0;
}}
"#
            )
        };

        for (worker_stmt, master_stmt) in [
            ("pthread_cond_signal(&ctx->cv);", ""),
            ("pthread_cond_broadcast(&ctx->cv);", ""),
            ("pthread_cond_wait(&ctx->cv, &ctx->mtx);", ""),
            ("pthread_cond_destroy(&ctx->cv);", ""),
            ("pthread_mutex_destroy(&ctx->mtx);", ""),
            (
                "__atomic_store_n(&ctx->n, 1, 5);",
                "int r = __atomic_load_n(&ctx->n, 5);",
            ),
            ("__atomic_load_n(&ctx->n, 5);", ""),
            ("__atomic_fetch_add(&ctx->n, 1, 5);", ""),
            ("atomic_store(&ctx->n, 1);", "int r = atomic_load(&ctx->n);"),
            ("atomic_fetch_add(&ctx->n, 1);", ""),
            ("__atomic_store(&ctx->n, &ctx->val, 5);", ""),
        ] {
            let report = analyze_c_units_parallel(
                &[(
                    "sync_atomic.c".into(),
                    make_sync_src(worker_stmt, master_stmt),
                )],
                &contracts,
            );
            assert_eq!(
                report.verdict,
                ParallelVerdict::Safe,
                "synchronizing/atomic call `{worker_stmt}` must be Safe: {:?}",
                report.diagnostics
            );
        }

        // Non-atomic out-parameters of atomic builtins must remain fail-closed Unknown.
        for stmt in [
            "__atomic_load(&ctx->n, &ctx->out, 5);",
            "__atomic_compare_exchange_n(&ctx->n, &ctx->exp, 1, 0, 5, 5);",
            "atomic_compare_exchange_strong(&ctx->n, &ctx->exp, 1);",
        ] {
            let report = analyze_c_units_parallel(
                &[("atomic_outparam.c".into(), make_sync_src(stmt, ""))],
                &contracts,
            );
            assert_eq!(
                report.verdict,
                ParallelVerdict::Unknown,
                "non-atomic out-parameter in `{stmt}` must stay fail-closed Unknown: {:?}",
                report.diagnostics
            );
        }

        // 2. Same-TU read-only helpers taking `&u->base` or `&ctx->count`.
        let make_helper_src = |helper_defs: &str, worker_body: &str, master_body: &str| {
            format!(
                r#"
struct flb_stream {{
    int flags;
}};
struct flb_upstream {{
    struct flb_stream base;
    int count;
    pthread_mutex_t lock;
}};
{helper_defs}
void *worker_fn(void *arg) {{
    struct flb_upstream *u = arg;
    {worker_body}
    return 0;
}}
int run_master(struct flb_upstream *u) {{
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, u);
    {master_body}
    pthread_join(tid, 0);
    return 0;
}}
"#
            )
        };

        let ro_helpers = r#"
int flb_stream_is_async(struct flb_stream *stream) {
    if (!stream) {
        return 0;
    }
    return (stream->flags & 1) != 0;
}
int flb_stream_is_async_wrapper(struct flb_stream *stream) {
    return flb_stream_is_async(stream);
}
int read_count(const int *p) {
    return *p;
}
"#;

        for worker_stmt in [
            "int a = flb_stream_is_async(&u->base);",
            "int a = flb_stream_is_async_wrapper(&u->base);",
            "int c = read_count(&u->count);",
        ] {
            let report = analyze_c_units_parallel(
                &[(
                    "ro_helper.c".into(),
                    make_helper_src(ro_helpers, worker_stmt, ""),
                )],
                &contracts,
            );
            assert_eq!(
                report.verdict,
                ParallelVerdict::Safe,
                "same-TU read-only helper `{worker_stmt}` must be Safe: {:?}",
                report.diagnostics
            );
        }

        // Read-only helper still records a `Read` on the field, so a concurrent
        // master write to `u->count` is caught as `Unsafe`.
        let ro_vs_write = analyze_c_units_parallel(
            &[(
                "ro_vs_write.c".into(),
                make_helper_src(
                    ro_helpers,
                    "int c = read_count(&u->count);",
                    "u->count = 42;",
                ),
            )],
            &contracts,
        );
        assert_eq!(
            ro_vs_write.verdict,
            ParallelVerdict::Unsafe,
            "same-TU read-only helper racing with master write must be Unsafe: {:?}",
            ro_vs_write.diagnostics
        );

        // Read-only helper on a `guarded_by` field without its lock is still Unsafe,
        // and Safe once the lock is held.
        let guarded_ro_unlocked = analyze_c_units_parallel(
            &[(
                "guarded_ro.c".into(),
                r#"
struct job { int count; pthread_mutex_t lock; };
int read_count(const int *p) { return *p; }
void *worker_fn(void *arg) {
    struct job *ctx = arg;
    int v = read_count(&ctx->count);
    return 0;
}
int run_master(struct job *ctx) {
    pthread_t tid;
    pthread_create(&tid, 0, worker_fn, ctx);
    pthread_join(tid, 0);
    return 0;
}
"#
                .into(),
            )],
            &guarded,
        );
        assert_eq!(
            guarded_ro_unlocked.verdict,
            ParallelVerdict::Unsafe,
            "read-only helper reading guarded_by field without lock must be Unsafe: {:?}",
            guarded_ro_unlocked.diagnostics
        );

        // 3. Mutating, escaping, and unmodeled helpers must still fail-closed!
        let bad_helpers = r#"
struct flb_stream *g_saved;
void mutate_stream(struct flb_stream *stream) {
    stream->flags = 1;
}
void bump_count(int *p) {
    *p = *p + 1;
}
void bump_count_postinc(int *p) {
    (*p)++;
}
void escape_stream(struct flb_stream *stream) {
    g_saved = stream;
}
struct flb_stream *return_stream(struct flb_stream *stream) {
    return stream;
}
void forward_unmodeled(struct flb_stream *stream) {
    external_unknown_fn(stream);
}
"#;

        for worker_stmt in [
            "mutate_stream(&u->base);",
            "bump_count(&u->count);",
            "bump_count_postinc(&u->count);",
            "escape_stream(&u->base);",
            "struct flb_stream *s = return_stream(&u->base);",
            "forward_unmodeled(&u->base);",
            "external_unknown_fn(&u->base);",
        ] {
            let report = analyze_c_units_parallel(
                &[(
                    "bad_helper.c".into(),
                    make_helper_src(bad_helpers, worker_stmt, ""),
                )],
                &contracts,
            );
            assert_ne!(
                report.verdict,
                ParallelVerdict::Safe,
                "mutating/escaping/unmodeled helper `{worker_stmt}` must NEVER be Safe: {:?}",
                report.diagnostics
            );
        }
    }

    /// Card PARALLEL-RACE-UNREAD-BASE-PRECISION: chained, element, and
    /// compatible-cast member accesses rooted at a known shared context
    /// discharge to `Safe` when all concurrent accesses hold a common mutex
    /// lock, report `Unsafe` on unlocked or disjoint-lock conflicting accesses,
    /// and stay fail-closed `Unknown` on genuinely unreadable bases.
    #[test]
    fn chained_and_element_bases_discharge_under_common_lock_and_catch_races() {
        let contracts = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
};
"#,
        );
        let guarded = contracts_with_worker(GUARDED_JOB);
        let confined = contracts_with_worker(
            r#"
module contract;
#import std.contract.parallel;

extern fn worker_fn(ctx: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires parallel_contract_v1;
    quant #parallel for #ctx;
    quant #parallel thread_confined #ctx;
};
"#,
        );

        let run_pair = |tbl: &ParallelContractTable, worker_body: &str, master_body: &str| {
            let source = format!(
                r#"
struct leaf {{
    int f;
}};
struct part {{
    int f;
    struct leaf *b;
    pthread_mutex_t lock;
}};
struct other {{
    int count;
}};
struct job {{
    int count;
    struct part *a;
    struct part in;
    struct part items[4];
    struct part *ptrs[4];
    struct part *b;
    pthread_mutex_t lock;
    pthread_mutex_t lock_a;
    pthread_mutex_t lock_b;
}};
struct part *get_part(struct job *j);
void *worker_fn(void *arg) {{
    struct job *ctx = arg;
    struct job *other = 0;
    int i = 0;
    int flag = 1;
    {worker_body}
    return 0;
}}
int run_master(struct job *ctx) {{
    pthread_t tid;
    int j = 0;
    pthread_create(&tid, 0, worker_fn, ctx);
    {master_body}
    pthread_join(tid, 0);
    return 0;
}}
"#
            );
            analyze_c_units_parallel(&[("chain_precision.c".into(), source)], tbl)
        };

        // 1. Common-lock guarded chained, element, and compatible-cast accesses -> Safe.
        for (label, worker_body, master_body) in [
            (
                "chained pointer under common lock",
                "pthread_mutex_lock(&ctx->lock); ctx->a->f = 1; pthread_mutex_unlock(&ctx->lock);",
                "pthread_mutex_lock(&ctx->lock); int x = ctx->a->f; pthread_mutex_unlock(&ctx->lock);",
            ),
            (
                "multi-hop chain under common lock",
                "pthread_mutex_lock(&ctx->lock); ctx->a->b->f = 1; pthread_mutex_unlock(&ctx->lock);",
                "pthread_mutex_lock(&ctx->lock); int x = ctx->a->b->f; pthread_mutex_unlock(&ctx->lock);",
            ),
            (
                "embedded struct chain under common lock",
                "pthread_mutex_lock(&ctx->lock); ctx->in.f = 1; pthread_mutex_unlock(&ctx->lock);",
                "pthread_mutex_lock(&ctx->lock); int x = ctx->in.f; pthread_mutex_unlock(&ctx->lock);",
            ),
            (
                "element member access under common lock",
                "pthread_mutex_lock(&ctx->lock); ctx->items[i].f = 1; pthread_mutex_unlock(&ctx->lock);",
                "pthread_mutex_lock(&ctx->lock); int x = ctx->items[j].f; pthread_mutex_unlock(&ctx->lock);",
            ),
            (
                "element pointer member access under common lock",
                "pthread_mutex_lock(&ctx->lock); ctx->ptrs[i]->f = 1; pthread_mutex_unlock(&ctx->lock);",
                "pthread_mutex_lock(&ctx->lock); int x = ctx->ptrs[j]->f; pthread_mutex_unlock(&ctx->lock);",
            ),
            (
                "chained sub-object lock guarding chained member",
                "pthread_mutex_lock(&ctx->a->lock); ctx->a->f = 1; pthread_mutex_unlock(&ctx->a->lock);",
                "pthread_mutex_lock(&ctx->a->lock); int x = ctx->a->f; pthread_mutex_unlock(&ctx->a->lock);",
            ),
            (
                "compatible void* cast chain under common lock",
                "pthread_mutex_lock(&ctx->lock); ((struct job *) arg)->a->f = 1; pthread_mutex_unlock(&ctx->lock);",
                "pthread_mutex_lock(&ctx->lock); int x = ctx->a->f; pthread_mutex_unlock(&ctx->lock);",
            ),
            (
                "worker-only locked chain access",
                "pthread_mutex_lock(&ctx->lock); ctx->a->f = 1; pthread_mutex_unlock(&ctx->lock);",
                "",
            ),
        ] {
            let report = run_pair(&contracts, worker_body, master_body);
            assert_eq!(
                report.verdict,
                ParallelVerdict::Safe,
                "{label} must be Safe: {:?}",
                report.diagnostics
            );
        }

        // Compatible cast under guarded_by discipline with required lock -> Safe;
        // with wrong lock -> Unsafe.
        let cast_guarded_ok = run_pair(
            &guarded,
            "pthread_mutex_lock(&ctx->lock); ((struct job *) ctx)->count = 1; pthread_mutex_unlock(&ctx->lock);",
            "",
        );
        assert_eq!(
            cast_guarded_ok.verdict,
            ParallelVerdict::Safe,
            "compatible cast under guarded_by required lock must be Safe: {:?}",
            cast_guarded_ok.diagnostics
        );
        let cast_guarded_wrong = run_pair(
            &guarded,
            "pthread_mutex_lock(&ctx->lock_b); ((struct job *) ctx)->count = 1; pthread_mutex_unlock(&ctx->lock_b);",
            "",
        );
        assert_eq!(
            cast_guarded_wrong.verdict,
            ParallelVerdict::Unsafe,
            "compatible cast under wrong lock for guarded_by must be Unsafe: {:?}",
            cast_guarded_wrong.diagnostics
        );

        // Multi-worker + transitive helper with caller-propagated lock -> Safe.
        let multi_helper_src = r#"
struct part { int f; };
struct job { struct part *a; struct part items[4]; pthread_mutex_t lock; };
void helper(struct job *j, int idx) {
    j->a->f = 1;
    j->items[idx].f = 2;
}
void *worker_fn(void *arg) {
    struct job *ctx = arg;
    pthread_mutex_lock(&ctx->lock);
    helper(ctx, 0);
    pthread_mutex_unlock(&ctx->lock);
    return 0;
}
int run_master(struct job *ctx) {
    pthread_t t1;
    pthread_t t2;
    pthread_create(&t1, 0, worker_fn, ctx);
    pthread_create(&t2, 0, worker_fn, ctx);
    pthread_join(t1, 0);
    pthread_join(t2, 0);
    return 0;
}
"#;
        let multi_helper_report = analyze_c_units_parallel(
            &[("multi_helper.c".into(), multi_helper_src.into())],
            &contracts,
        );
        assert_eq!(
            multi_helper_report.verdict,
            ParallelVerdict::Safe,
            "multi-worker helper with caller-propagated lock must be Safe: {:?}",
            multi_helper_report.diagnostics
        );

        // 2. Conflicting unlocked or disjoint-lock accesses -> Unsafe (never weakened!).
        for (label, worker_body, master_body) in [
            (
                "locked worker write vs unlocked master read on chain",
                "pthread_mutex_lock(&ctx->lock); ctx->a->f = 1; pthread_mutex_unlock(&ctx->lock);",
                "int x = ctx->a->f;",
            ),
            (
                "locked worker read vs unlocked master write on chain",
                "pthread_mutex_lock(&ctx->lock); int x = ctx->a->f; pthread_mutex_unlock(&ctx->lock);",
                "ctx->a->f = 1;",
            ),
            (
                "disjoint locks on chain write vs read",
                "pthread_mutex_lock(&ctx->lock_a); ctx->a->f = 1; pthread_mutex_unlock(&ctx->lock_a);",
                "pthread_mutex_lock(&ctx->lock_b); int x = ctx->a->f; pthread_mutex_unlock(&ctx->lock_b);",
            ),
            (
                "disjoint chained sub-object locks on same path",
                "pthread_mutex_lock(&ctx->a->lock); ctx->a->f = 1; pthread_mutex_unlock(&ctx->a->lock);",
                "pthread_mutex_lock(&ctx->b->lock); ctx->a->f = 2; pthread_mutex_unlock(&ctx->b->lock);",
            ),
            (
                "locked worker element write vs unlocked master element read",
                "pthread_mutex_lock(&ctx->lock); ctx->items[i].f = 1; pthread_mutex_unlock(&ctx->lock);",
                "int x = ctx->items[j].f;",
            ),
            (
                "disjoint locks on element write vs write",
                "pthread_mutex_lock(&ctx->lock_a); ctx->items[i].f = 1; pthread_mutex_unlock(&ctx->lock_a);",
                "pthread_mutex_lock(&ctx->lock_b); ctx->items[j].f = 2; pthread_mutex_unlock(&ctx->lock_b);",
            ),
            (
                "locked cast write vs unlocked plain read",
                "pthread_mutex_lock(&ctx->lock); ((struct job *) ctx)->count = 1; pthread_mutex_unlock(&ctx->lock);",
                "int x = ctx->count;",
            ),
        ] {
            let report = run_pair(&contracts, worker_body, master_body);
            assert_eq!(
                report.verdict,
                ParallelVerdict::Unsafe,
                "{label} must be Unsafe: {:?}",
                report.diagnostics
            );
        }

        // Thread-confined master accessing chain before join even under lock -> Unsafe.
        let confined_report = run_pair(
            &confined,
            "pthread_mutex_lock(&ctx->lock); ctx->a->f = 1; pthread_mutex_unlock(&ctx->lock);",
            "pthread_mutex_lock(&ctx->lock); int x = ctx->a->f; pthread_mutex_unlock(&ctx->lock);",
        );
        assert_eq!(
            confined_report.verdict,
            ParallelVerdict::Unsafe,
            "thread_confined master access through chain before join must be Unsafe: {:?}",
            confined_report.diagnostics
        );

        // 3. Genuinely unreadable bases stay fail-closed Unknown even when a lock is held.
        for (label, worker_body, master_body) in [
            (
                "pointer arithmetic base under lock",
                "pthread_mutex_lock(&ctx->lock); (ctx + 1)->count = 1; pthread_mutex_unlock(&ctx->lock);",
                "",
            ),
            (
                "function call return base under lock",
                "pthread_mutex_lock(&ctx->lock); get_part(ctx)->f = 1; pthread_mutex_unlock(&ctx->lock);",
                "",
            ),
            (
                "conditional expression base under lock",
                "pthread_mutex_lock(&ctx->lock); (flag ? ctx : other)->count = 1; pthread_mutex_unlock(&ctx->lock);",
                "",
            ),
            (
                "cast to unrelated record type under lock",
                "pthread_mutex_lock(&ctx->lock); ((struct other *) ctx)->count = 1; pthread_mutex_unlock(&ctx->lock);",
                "",
            ),
            (
                "kept address escape of chained member under lock",
                "pthread_mutex_lock(&ctx->lock); int *u = &ctx->a->f; *u = 1; pthread_mutex_unlock(&ctx->lock);",
                "",
            ),
            (
                "direct root subscript under lock",
                "pthread_mutex_lock(&ctx->lock); ctx[0].count = 1; pthread_mutex_unlock(&ctx->lock);",
                "",
            ),
            (
                "concurrent reads under disjoint locks stay fail-closed Unknown",
                "pthread_mutex_lock(&ctx->lock_a); int x = ctx->a->f; pthread_mutex_unlock(&ctx->lock_a);",
                "pthread_mutex_lock(&ctx->lock_b); int y = ctx->a->f; pthread_mutex_unlock(&ctx->lock_b);",
            ),
        ] {
            let report = run_pair(&contracts, worker_body, master_body);
            assert_eq!(
                report.verdict,
                ParallelVerdict::Unknown,
                "{label} must stay fail-closed Unknown: {:?}",
                report.diagnostics
            );
        }
    }

    /// Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: `is_write_context`
    /// catches parenthesised writes `(x) = v`, `(b->f) = v`, `(b->f)++`,
    /// `++(b->f)`, `(b->f) += 1`, `(b->f) <<= 1`, `(p[0]) = v` while leaving
    /// plain reads admitted.
    #[test]
    fn is_write_context_catches_parenthesised_writes_and_keeps_plain_reads() {
        let check = |src: &str, needle: &str, len: usize| {
            let tokens = crate::legacy_c::tokenize(src);
            let start = tokens
                .iter()
                .position(|t| t.text == needle)
                .unwrap_or_else(|| panic!("missing `{needle}` in `{src}`"));
            is_write_context(&tokens, start, start + len)
        };
        for (src, needle, len) in [
            ("(x) = 1;", "x", 1),
            ("((x)) = 1;", "x", 1),
            ("(x)++;", "x", 1),
            ("++(x);", "x", 1),
            ("(x) += 1;", "x", 1),
            ("(x) <<= 1;", "x", 1),
            ("if (c) (x)++;", "x", 1),
            ("(b->f) = 1;", "b", 4),
            ("((b->f)) = 1;", "b", 4),
            ("(b->f)++;", "b", 4),
            ("++(b->f);", "b", 4),
            ("(b->f) += 1;", "b", 4),
            ("(b->f) <<= 1;", "b", 4),
            ("(p[0]) = 1;", "p", 4),
        ] {
            assert!(check(src, needle, len), "expected write in `{src}`");
        }
        for (src, needle, len) in [
            ("f(x);", "x", 1),
            ("if (x) ++y;", "x", 1),
            ("if ((x) >= 1) y = 1;", "x", 1),
            ("y = (x) - -1;", "x", 1),
            ("f(b->f);", "b", 4),
            ("if (b->f) ++y;", "b", 4),
            ("y = (b->f) + 1;", "b", 4),
        ] {
            assert!(!check(src, needle, len), "expected read in `{src}`");
        }
    }
}
