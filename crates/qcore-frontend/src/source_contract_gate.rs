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

//! The unenforced source-contract gate, one code on every route (card
//! `CONF-Q020-Q021-SPLIT`, spec §L21 `OrdinaryTypes`).
//!
//! No route consumes an inline `contract { … }` block written on a source
//! function (`fn NAME(…) … contract { … } { BODY }`): the clauses are parsed
//! and retained, and nothing checks the body against them. Such a block is
//! therefore refused, at `Q021`, on every route.
//!
//! Before this card the refusal was split. The sequential whole-program route
//! and `source.scalar-calls.v1` refused only a nonempty block (`Q021`), the
//! scoped-task route refused every block at `Q020`, `source.resource-calls.v1`
//! refused an empty block at `Q020` and a nonempty one at `Q021`, the mutex
//! and flat-epoch profiles refused every block at `Q600`, and nine routes
//! (`source.ffi.v1`, `source.bitfield-concurrency.v1`, `source.socket.v1`,
//! `source.event.v1`, `source.string.v1`, `source.rc.v1`, `source.buffer.v1`,
//! `source.http.v1` and `source.std-io.v1`) admitted even a nonempty block
//! unread (measured; the card report's probe table).
//!
//! **The empty block is decided explicitly: it refuses.** An empty
//! `contract { }` still declares that the function has a contract. What that
//! contract means (vacuous, or the restrictive "no premise, no resource
//! effect, no failure" reading a clause-free `extern fn … contract { };`
//! carries in a contract module) is fixed only by a consumer that checks the
//! body against it, and none exists. The extern routes already refuse an
//! empty inline block on an `extern fn` (`Q027`, `Q034`), and the task,
//! resource-call, mutex and epoch routes refused it; the sequential and
//! scalar routes were the two that admitted it unread. Refusing it everywhere
//! is the fail-closed choice: it moves no admitted program toward a result,
//! and a future consumer can admit the block once it states and checks its
//! meaning.
//!
//! The gate reads source functions only (`DeclarationKind::Function`). An
//! `extern fn`'s inline block is the extern-call routes' concern (`Q027`,
//! `Q034`, `source.extern-call.v1`) and a library's `quant variant` map is
//! read by `source.quant-variant.v1`; neither is a source function's block.

use crate::frontend::{
    DeclarationKind, SemanticPass, SourceDiagnostic, SourceFunctionContract, SourceProgram,
};

/// The one code every route refuses an unenforced source contract at.
pub const UNENFORCED_SOURCE_CONTRACT: &str = "Q021";

/// The message of a refused clause; unchanged from the sequential gate.
pub const CLAUSE_MESSAGE: &str =
    "source function contract clauses are not yet enforced; refusing unchecked contract";

/// The message of a refused empty block.
pub const EMPTY_BLOCK_MESSAGE: &str = "an empty source function `contract { }` block declares a \
     contract no route enforces; refusing unchecked contract";

/// What the gate decides for one source function, by the shape of its
/// contract block. The decision table of `QCore.SourceContractGate`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContractBlock {
    /// No `contract` block.
    Absent,
    /// `contract { }`.
    Empty,
    /// `contract { CLAUSE; … }`, with at least one clause.
    Clauses,
}

impl ContractBlock {
    /// The shape of a declaration's block.
    #[must_use]
    pub fn of(contract: Option<&SourceFunctionContract>) -> Self {
        match contract {
            None => Self::Absent,
            Some(contract) if contract.clauses.is_empty() => Self::Empty,
            Some(_) => Self::Clauses,
        }
    }

    /// Whether the gate admits the function. Route-independent by
    /// construction: no route is an argument.
    #[must_use]
    pub const fn admits(self) -> bool {
        matches!(self, Self::Absent)
    }
}

/// The refusals of one source function's contract block: one per clause at
/// the clause, or one at the block for an empty block; none without a block.
#[must_use]
pub fn refusals(contract: Option<&SourceFunctionContract>) -> Vec<SourceDiagnostic> {
    let Some(contract) = contract else {
        return Vec::new();
    };
    if contract.clauses.is_empty() {
        return vec![refusal(contract.span, EMPTY_BLOCK_MESSAGE)];
    }
    contract
        .clauses
        .iter()
        .map(|clause| refusal(clause.span, CLAUSE_MESSAGE))
        .collect()
}

/// The first refusal of a block, for a route that reports one refusal.
#[must_use]
pub fn first_refusal(contract: Option<&SourceFunctionContract>) -> Option<SourceDiagnostic> {
    refusals(contract).into_iter().next()
}

/// Every refusal of a module: each source function's block, in source order.
/// The driver applies this before any route lowers the module, so every
/// route refuses the same blocks at the same code.
#[must_use]
pub fn module_refusals(program: &SourceProgram) -> Vec<SourceDiagnostic> {
    program
        .declarations
        .iter()
        .filter(|declaration| declaration.value.kind == DeclarationKind::Function)
        .flat_map(|declaration| refusals(declaration.value.function_contract.as_ref()))
        .collect()
}

fn refusal(span: crate::lexer::Span, message: &str) -> SourceDiagnostic {
    SourceDiagnostic {
        code: UNENFORCED_SOURCE_CONTRACT,
        pass: SemanticPass::OrdinaryTypes,
        span,
        message: message.to_owned(),
    }
}
