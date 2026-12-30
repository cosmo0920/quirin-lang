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

//! Card **OUT-SLOT-DIRECT-GLOBAL-STORE**: a direct by-name mention of a
//! non-automatic object (file-scope, block-scope `static`, or block-scope
//! `extern`) other than a pointer-free read in the slot's own body poisons
//! every bound sanctioned out slot.
//!
//! # Why
//!
//! Rule 11ra (`legacy_out_slot_global_reach.rs`) reads only calls. In
//! `static char *g; static int r(char **buf) { char *data = x_alloc(8);
//! if (!data) return -1; *buf = data; g = 0; return 0; }` no call occurs
//! after `*buf = data`, so the bound slot kept its binding and `r` was
//! `Safe`, even though a caller may pass `&g` (`r(&g)`) and `g = 0` then
//! overwrites the slot (`data` leaks and the caller reads null).
//!
//! # The decision
//!
//! Applies rule 11ra's [`Mention`] reading directly to the statements of the
//! function's own body:
//!
//! * **kept** ([`keeps`]): the function's Clang AST was read (every
//!   non-excluded mention located on a statement line covered by the CFG)
//!   **and** every variable mention on the statement is excluded
//!   ([`Mention::Automatic`] or [`Mention::PointerFreeStaticRead`]);
//! * **poisoned**: any statement holding a [`Mention::StaticOther`] (a write,
//!   increment, compound assignment, address-of, member/element access, or
//!   pointer-typed read of a file-scope, `static`, or `extern` object), any
//!   non-excluded mention whose line the AST or CFG does not cover, and an
//!   unread AST (`Frame::Unread`).
//!
//! The Lean model is `QCore.OutSlotDirectGlobalStore`, bound by the
//! single-source vectors
//! `tests/vectors/out_slot_direct_global_store.vectors.json`.

use std::collections::BTreeSet;

use serde_json::Value;

use super::global_reach::{self, Mention, mention_excluded};

/// Whether a bound out slot is kept across a statement of the function's own
/// body: only when the AST was read and every mention on the statement is
/// excluded.
pub(crate) fn keeps(ast_read: bool, mentions: &[Mention]) -> bool {
    ast_read && mentions.iter().copied().all(mention_excluded)
}

/// Non-excluded direct static mentions in a function's own body, indexed by
/// their enclosing statement's line range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DirectGlobalFrame {
    /// Statement line ranges `(first, last)` containing at least one
    /// non-excluded static mention (`Mention::StaticOther`).
    mention_lines: Vec<(usize, usize)>,
    /// True if a non-excluded static mention had no AST line or no matching
    /// CFG node: fail closed and poison every node.
    unlocated: bool,
}

impl DirectGlobalFrame {
    /// Collect every non-excluded direct variable mention in `ast`'s own
    /// statements, verifying each is covered by at least one CFG node in
    /// `cfg_lines`.
    pub(crate) fn collect(
        ast: &Value,
        line: &dyn Fn(&Value) -> Option<usize>,
        cfg_lines: &BTreeSet<usize>,
    ) -> Self {
        let automatic = global_reach::automatic_ids(ast);
        let mut mention_lines = Vec::new();
        let mut unlocated = false;
        walk_statements(ast, None, None, line, &mut |node, parent, statement| {
            let Some(mention) = global_reach::classify_decl_ref(node, parent, &automatic) else {
                return;
            };
            if mention_excluded(mention) {
                return;
            }
            let node_line = line(node);
            let Some(first) = statement.or(node_line) else {
                unlocated = true;
                return;
            };
            let last = node_line.map_or(first, |n| first.max(n));
            let range = (first.min(last), last);
            if !cfg_lines
                .iter()
                .any(|&cfg_line| range.0 <= cfg_line && cfg_line <= range.1)
            {
                unlocated = true;
            }
            mention_lines.push(range);
        });
        Self {
            mention_lines,
            unlocated,
        }
    }

    /// Whether the CFG node at `node_line` executes a direct non-excluded
    /// static mention (or the frame is unlocated and fails closed).
    pub(crate) fn writes(&self, node_line: usize) -> bool {
        if self.unlocated {
            return !keeps(false, &[]);
        }
        if self
            .mention_lines
            .iter()
            .any(|&(first, last)| first <= node_line && node_line <= last)
        {
            return !keeps(true, &[Mention::StaticOther]);
        }
        !keeps(true, &[])
    }
}

/// Visit every node with its parent and the first line of the innermost
/// statement holding it.
fn walk_statements<'a>(
    node: &'a Value,
    parent: Option<&'a Value>,
    statement: Option<usize>,
    line: &dyn Fn(&Value) -> Option<usize>,
    visit: &mut dyn FnMut(&'a Value, Option<&'a Value>, Option<usize>),
) {
    visit(node, parent, statement);
    let container = matches!(
        node["kind"].as_str(),
        Some(
            "CompoundStmt"
                | "IfStmt"
                | "WhileStmt"
                | "DoStmt"
                | "ForStmt"
                | "SwitchStmt"
                | "CaseStmt"
                | "DefaultStmt"
                | "LabelStmt"
        )
    );
    if let Some(children) = node["inner"].as_array() {
        for child in children {
            let inner = if container {
                line(child).or(statement)
            } else {
                statement
            };
            walk_statements(child, Some(node), inner, line, visit);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_out_slot_direct_global_store.rs"]
mod tests;
