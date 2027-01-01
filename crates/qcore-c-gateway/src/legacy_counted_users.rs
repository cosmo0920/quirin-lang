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

//! Card **W45-FB-RETRY-LIFETIME**: counted users (contract specification
//! §C04.7, gateway constraint 10e).
//!
//! A *counted user* is a reference an object holds on itself through a counter
//! member (`task->users`): an addition is an obligation, a drop discharges it,
//! and a drop without the release check leaves the object possibly
//! unreferenced until some caller runs the check. The resource projection does
//! not see any of this — the counter is a scalar — so a failure path that adds
//! a user and forgets to drop it was never accused (C2), and a path that drops
//! the last user without the check (C3) never either.
//!
//! This pass reads the declarations of the counter operations and of the
//! functions whose exits are specified, and checks each function the unit
//! reports:
//!
//! * **Operations.** A call whose contract in force declares
//!   `resource_user_added|dropped|dropped_checked|release_check(p, COUNTER)`
//!   applies that operation to the object its actual at `p` designates. A
//!   direct write to `B->COUNTER` (`++`, `--`) is the same operation, whatever
//!   spells `B` ([`crate::declared_member_write`]). The operation is
//!   **attributed** only when that actual is a formal of this function, in any
//!   number of parentheses, that no statement rebinds; any other operation is unattributed,
//!   and every tracked count becomes undecided.
//!   A use of the counter's address the pass cannot follow
//!   ([`super::declared_member_address`]), and an assignment of a whole record
//!   that holds one, undecide every count of the body.
//! * **Exit clauses.** `resource_user_exit(p, R, D)` states that every return
//!   of the value `R` has added `D` users to `p`'s object. A caller applies it,
//!   forking on the value when the result is stored in a local that a later
//!   condition compares; the body defined here is checked against it.
//! * **Neutrality.** A call adds, drops and checks nothing when its contract
//!   says so (`resource_user_neutral()`), when its body is defined in this unit
//!   and, recursively, writes no counter and calls nothing that is not
//!   neutral, or when its contract in force is a declaration with no counted-
//!   user clause and no body is defined here (premise **UC-FRAME**: a
//!   declaration is complete for the counted-user vocabulary). A call with no
//!   contract and no body, or through an expression, is **opaque**: every
//!   tracked count becomes undecided.
//!
//! Every path of a body is enumerated (branches whose condition this pass
//! decides are pruned: a comparison of a stored call result or of a formal a
//! literal premise fixes). A `switch`, `goto` or label leaves every clause of
//! the function undecided. A loop does too, unless card CG27's loop summary
//! ([`loops`], gateway rule 11x) checks that no token of it performs a
//! counted-user operation, in which case it leaves every count as it found
//! it. At each exit the net count of every tracked formal is compared with the
//! clauses:
//!
//! * a known count that contradicts a clause on an exit that definitely
//!   returns the clause's value **refutes** it: a provisional `Unsafe`
//!   candidate, never an upstream defect, because branch feasibility beyond
//!   what is decided here is not proved;
//! * an undecided count, or an exit whose value is not decided, leaves it
//!   **undecided** (`Unknown`, with the blocker);
//! * otherwise it **holds** for that function under this pass's premises.
//!
//! An exit no clause covers must restore every tracked count; a known nonzero
//! count there is an undeclared residual, and an unchecked drop that reaches
//! an exit without a re-addition or a release check is the C3 shape. Both are
//! violation candidates.
//!
//! The Lean model is `QCore.CountedUsers`.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, UserEffect, UserExitClause, UserExitGuard,
};

use super::{
    LegacyDiagnostic, LegacyDiagnosticKind, LegacyFunctionSummary, Token, find_function_body,
    function_parameters, is_identifier, literal_premise, matching,
};

/// Card **CG27-LOOPS-RECURSION-BUDGETS** (gateway rule 11x): the loop
/// summary whose invariant is that every count stays as the loop found it.
#[path = "legacy_counted_loops.rs"]
mod loops;

use super::cell_write_floor::{segments, visit};
use super::declared_member_address::{
    addresses, counter_of, counters_overwritten, declared_position, may_count, type_text,
};
use super::declared_member_fill::fills;
use super::declared_member_object::Objects;
use super::declared_member_view::views;
use crate::declared_member_write::{
    Reading, member_write, reading, token_addresses, zero_comparisons,
};
use crate::typed_access_path::StatementIndex;

/// The per-clause result the audit report publishes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClauseRecord {
    /// The clause, as a declaration spells it, or `implicit: …` for the
    /// obligation every exit no clause covers carries.
    pub clause: String,
    pub verdict: ClauseVerdict,
    /// Input line of the exit that decides a refutation, or 0.
    pub line: usize,
    /// Why the clause is undecided, or what refutes it.
    pub reason: String,
}

/// A clause's verdict under this pass's premises.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClauseVerdict {
    Held,
    Refuted,
    Undecided,
}

impl ClauseVerdict {
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Held => "held",
            Self::Refuted => "refuted",
            Self::Undecided => "undecided",
        }
    }
}

/// The most paths one body is enumerated along. Beyond it every clause of the
/// function is undecided.
const PATH_BOUND: usize = 512;

/// A net count, or why it is not known.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Count {
    Known(i32),
    Undecided(String),
}

/// What a scalar local may hold on one path.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    OneOf(BTreeSet<i64>),
    NoneOf(BTreeSet<i64>),
}

impl Value {
    fn may_be(&self, value: i64) -> bool {
        match self {
            Self::OneOf(values) => values.contains(&value),
            Self::NoneOf(values) => !values.contains(&value),
        }
    }

    fn is_exactly(&self, value: i64) -> bool {
        matches!(self, Self::OneOf(values) if values.len() == 1 && values.contains(&value))
    }
}

#[derive(Clone, Debug, Default)]
struct PathState {
    counts: BTreeMap<String, Count>,
    /// Formals dropped without a release check and not re-added since, with
    /// the line of the drop.
    pending: BTreeMap<String, usize>,
    /// Formals a release check may have destroyed.
    checked: BTreeSet<String>,
    values: BTreeMap<String, Value>,
    /// Entry-state member facts (`base->member == K` / `!= K`) observed before
    /// any non-neutral or opaque call on this path.
    entry_members: BTreeMap<String, Value>,
    /// Set once a non-neutral or opaque call runs on this path; further member
    /// tests are not recorded as entry-state facts.
    entry_frozen: bool,
}

impl PathState {
    fn undecide_all(&mut self, reason: &str) {
        for count in self.counts.values_mut() {
            if matches!(count, Count::Known(_)) {
                *count = Count::Undecided(reason.to_owned());
            }
        }
        self.pending.clear();
    }

    fn apply(&mut self, formal: &str, effect: UserEffect, line: usize, what: &str) {
        let Some(count) = self.counts.get_mut(formal) else {
            return;
        };
        if self.checked.contains(formal) {
            *count = Count::Undecided(format!(
                "{what} after a release check that may have destroyed `{formal}`"
            ));
            return;
        }
        let step = match effect {
            UserEffect::Added => 1,
            UserEffect::Dropped | UserEffect::DroppedChecked => -1,
            UserEffect::ReleaseCheck => 0,
        };
        if let Count::Known(value) = count {
            *value += step;
        }
        match effect {
            UserEffect::Added => {
                self.pending.remove(formal);
            }
            // A drop that only rolls back an addition this path made leaves
            // the object as it was at entry, so it owes no release check of
            // its own; a drop below the entry count does.
            UserEffect::Dropped => {
                if !matches!(self.counts.get(formal), Some(Count::Known(value)) if *value >= 0) {
                    self.pending.insert(formal.to_owned(), line);
                }
            }
            UserEffect::DroppedChecked | UserEffect::ReleaseCheck => {
                self.pending.remove(formal);
                self.checked.insert(formal.to_owned());
            }
        }
    }
}

/// The value a `return` hands back.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Returned {
    Void,
    Value(Value),
    Undecided,
}

/// What one path leaves at one exit.
#[derive(Clone, Debug)]
struct Exit {
    line: usize,
    returned: Returned,
    state: PathState,
}

/// One statement of the body.
#[derive(Clone, Debug)]
enum Stmt {
    Block(Vec<Stmt>),
    If {
        condition: (usize, usize),
        then: Box<Stmt>,
        otherwise: Option<Box<Stmt>>,
    },
    Return {
        expression: (usize, usize),
        line: usize,
    },
    Expression((usize, usize)),
    /// Card CG27: a `while`, `for` or `do` (other than `do … while (0)`)
    /// whose extent was read. The walker summarizes it only when [`loops`]
    /// checks its invariant; otherwise it is refused as before.
    Loop((usize, usize)),
    Unsupported(String),
}

/// A call's effect on the counted users, as this pass reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CallEffect {
    Neutral,
    Opaque(String),
}

/// Card **W47-COUNTED-USER-MEMBER-NAME-MATCH**: the result of matching a
/// direct counter write's base record type against the counter declaration's
/// record type(s).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CounterRecordMatch {
    /// Both the counter's declared record type(s) and the base's record type
    /// are resolved and match: the write is a counted-user operation.
    Matched,
    /// Both the counter's declared record type(s) and the base's record type
    /// are resolved and distinct (e.g. `struct flb_tail_file_budget` vs
    /// `struct flb_task`): ordinary scalar write, not a counted-user operation.
    Distinct,
    /// Either the counter's declared record type or the base's record type is
    /// unresolved (`void *`, complex expression, opaque typedef without Clang,
    /// or missing C prototype): fail-closed (`Unknown`, never `Safe` and never
    /// a spurious `Unsafe` accusation).
    Unresolved,
}

/// Resolved pointee record types for formals and uniquely declared locals of
/// one function (`None` = known non-record / `void *` / ambiguous).
#[derive(Clone, Debug, Default)]
pub(super) struct BaseRecordTypes {
    by_name: BTreeMap<String, Option<String>>,
}

/// The environment one unit's check reads.
struct Unit<'a> {
    tokens: &'a [Token],
    contracts: &'a ResourceContracts,
    counters: BTreeSet<String>,
    /// Card W47-COUNTED-USER-MEMBER-NAME-MATCH: top-level `typedef struct/union`
    /// aliases (`None` when conflicting).
    typedefs: BTreeMap<String, Option<String>>,
    /// Card W47-COUNTED-USER-MEMBER-NAME-MATCH: declared C record type(s) for
    /// each counter member (`None` when unresolved — fail-closed).
    counter_records: BTreeMap<String, Option<BTreeSet<String>>>,
    premises: literal_premise::LiteralPremises,
    derived: std::cell::RefCell<BTreeMap<String, CallEffect>>,
    /// The declared callees whose bodies this unit defines, and whether their
    /// clauses hold against them.
    verified: std::cell::RefCell<BTreeMap<String, Result<(), String>>>,
    /// The records of every declared callee a verification consulted.
    consulted: std::cell::RefCell<BTreeMap<String, Vec<ClauseRecord>>>,
    /// Card UNREAD-MEMBER-SPELLINGS: the writes of a counter each body may
    /// make without naming it.
    unnamed: std::cell::RefCell<BTreeMap<String, Vec<UnnamedWrite>>>,
}

/// A use of a declared counter that may write it without naming it at the
/// store: its line and its description.
type UnnamedWrite = (usize, String);

const KEYWORDS: [&str; 16] = [
    "if",
    "while",
    "for",
    "switch",
    "return",
    "sizeof",
    "_Alignof",
    "__alignof__",
    "_Generic",
    "__typeof__",
    "typeof",
    "__builtin_offsetof",
    "__extension__",
    "__attribute__",
    "do",
    "else",
];

const TYPE_WORDS: [&str; 18] = [
    "struct", "union", "enum", "void", "char", "short", "int", "long", "float", "double", "signed",
    "unsigned", "const", "volatile", "_Bool", "size_t", "uint64_t", "uint32_t",
];

/// Check one reported function. Every environment without a counted-user
/// clause, and every body that touches no declared counter operation, leaves
/// `summary` unchanged.
pub(super) fn check(
    tokens: &[Token],
    function: &str,
    contracts: &ResourceContracts,
    summary: &mut LegacyFunctionSummary,
) {
    let Some((mut records, diagnostics, consulted)) =
        evaluate_function(tokens, function, contracts)
    else {
        return;
    };
    // The declared operations this body relies on, as their own bodies here
    // decided them.
    for (callee, callee_records) in &consulted {
        for record in callee_records {
            records.push(ClauseRecord {
                clause: format!("callee `{callee}`: {}", record.clause),
                ..record.clone()
            });
        }
    }
    if records.is_empty() && diagnostics.is_empty() {
        return;
    }
    summary.diagnostics.extend(diagnostics);
    summary.diagnostics.sort();
    summary.diagnostics.dedup();
    summary.status = super::classify_diagnostics(&summary.diagnostics);
    records.sort();
    records.dedup();
    summary.counted_users = records;
}

/// Card **W45-REFUTED-CONTRACT-WITHDRAWAL**: the refuted records of
/// `function`'s *own* clauses (declared and implicit, never a consulted
/// callee's), exactly as [`check`] decides them over the same stream and
/// environment, with nothing reported. Empty in every environment without a
/// counted-user clause.
pub(super) fn refuted_own_clauses(
    tokens: &[Token],
    function: &str,
    contracts: &ResourceContracts,
) -> Vec<ClauseRecord> {
    evaluate_function(tokens, function, contracts)
        .map(|(records, _, _)| {
            records
                .into_iter()
                .filter(|record| record.verdict == ClauseVerdict::Refuted)
                .collect()
        })
        .unwrap_or_default()
}

type Evaluated = (
    Vec<ClauseRecord>,
    Vec<LegacyDiagnostic>,
    BTreeMap<String, Vec<ClauseRecord>>,
);

/// Every member a contract declares as a user counter.
pub(super) fn declared_counters(contracts: &ResourceContracts) -> BTreeSet<String> {
    contracts
        .functions()
        .values()
        .flat_map(|contract| contract.counted_users.effects.values())
        .map(|operation| operation.counter.clone())
        .collect()
}

/// The shared body of [`check`] and [`refuted_own_clauses`]: the function's
/// own records, its diagnostics and the records of every declared callee a
/// verification consulted, or `None` when the pass leaves it alone.
fn evaluate_function(
    tokens: &[Token],
    function: &str,
    contracts: &ResourceContracts,
) -> Option<Evaluated> {
    let counters = declared_counters(contracts);
    let any_exit_or_neutral = contracts
        .functions()
        .values()
        .any(|contract| !contract.counted_users.is_empty());
    if counters.is_empty() && !any_exit_or_neutral {
        return None;
    }
    let premises = literal_premise::LiteralPremises::read(contracts);
    let restricted =
        literal_premise::restrict_to_declared_literals(tokens, function, contracts, &premises);
    let tokens = restricted.as_deref().unwrap_or(tokens);
    let typedefs = collect_typedef_records(tokens);
    let counter_records = declared_counter_records(tokens, contracts, &typedefs);
    let unit = Unit {
        tokens,
        contracts,
        counters,
        typedefs,
        counter_records,
        premises,
        derived: std::cell::RefCell::default(),
        verified: std::cell::RefCell::default(),
        consulted: std::cell::RefCell::default(),
        unnamed: std::cell::RefCell::default(),
    };
    let (records, diagnostics) = unit.evaluate(function)?;
    let consulted = unit.consulted.into_inner();
    Some((records, diagnostics, consulted))
}

impl Unit<'_> {
    /// Evaluate one function's counted-user obligations: its records and
    /// diagnostics, or `None` when it touches no counted user at all.
    #[allow(clippy::too_many_lines)]
    fn evaluate(&self, function: &str) -> Option<(Vec<ClauseRecord>, Vec<LegacyDiagnostic>)> {
        let unit = self;
        let tokens = self.tokens;
        let contracts = self.contracts;
        let body = unit.body(function)?;
        let own = contracts
            .contract(function)
            .filter(|contract| !contract.counted_users.is_empty());
        let (owned, origins) = unit.fused(body);
        let texts = owned.iter().map(String::as_str).collect::<Vec<_>>();
        let formals = function_parameters(tokens, function).unwrap_or_default();
        let base_types = unit.base_record_types(function);
        // JUMPED-SHADOW-FORMAL-READINGS hook (rule 86): one declaration each.
        let mut stable = super::formal_declaration::one_declaration_formals(
            function,
            stable_formals(&texts, &formals),
        );
        // The formals a clause names or a body operation attributes.
        let mut tracked = BTreeSet::new();
        let mut exit_formals = BTreeSet::new();
        if let Some(own) = own {
            for exit in &own.counted_users.exits {
                if let Some(Some(name)) = formals.get(exit.parameter) {
                    tracked.insert(name.clone());
                    exit_formals.insert(name.clone());
                }
            }
            for &index in own.counted_users.effects.keys() {
                if let Some(Some(name)) = formals.get(index) {
                    tracked.insert(name.clone());
                }
            }
        }
        // Rule 10o's reader takes `++t->users` for a step of `t`, so that
        // spelling is undecided. `++(t)->users` is the same expression.
        for index in 0..texts.len() {
            if matches!(texts[index], "++" | "--")
                && let Some((write, _)) =
                    unit.direct_counter_write(&texts, index, &base_types, &exit_formals)
                && write.start == index
                && let Some(base) = &write.base
            {
                stable.remove(base);
            }
        }
        let operations = unit.operations(&texts, body.0 + 1, &origins, &base_types, &exit_formals);
        let unnamed = unit.unnamed_writes(function);
        if own.is_none() && operations.is_empty() && unnamed.is_empty() {
            return None;
        }
        for operation in &operations {
            if operation.record_match == CounterRecordMatch::Matched
                && let Some(formal) = &operation.formal
                && stable.contains(formal)
            {
                tracked.insert(formal.clone());
            }
        }
        let mut records = Vec::new();
        let mut diagnostics = Vec::new();
        let line = |index: usize| unit.tokens.get(index).map_or(0, |token| token.line);
        let function_line = line(body.0);
        // Unattributed or unresolved-record-type operations are reported once
        // each, fail-closed (`Unsupported` -> `Unknown`, never `Unsafe`).
        for operation in &operations {
            if operation.record_match == CounterRecordMatch::Unresolved {
                let description = if operation.formal.is_none() {
                    format!(
                        "counted-user operation {} on `{}`, which is not a formal this function never rebinds",
                        operation.what, operation.actual
                    )
                } else {
                    format!(
                        "counted-user operation {} on `{}` has an unresolved record type",
                        operation.what, operation.actual
                    )
                };
                diagnostics.push(LegacyDiagnostic {
                    function: function.to_owned(),
                    line: operation.line,
                    kind: LegacyDiagnosticKind::Unsupported { description },
                });
            } else if operation
                .formal
                .as_ref()
                .is_none_or(|formal| !stable.contains(formal))
            {
                diagnostics.push(LegacyDiagnostic {
                function: function.to_owned(),
                line: operation.line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: format!(
                        "counted-user operation {} on `{}`, which is not a formal this function never rebinds",
                        operation.what, operation.actual
                    ),
                },
            });
            }
        }
        for (line, what) in &unnamed {
            diagnostics.push(LegacyDiagnostic {
                function: function.to_owned(),
                line: *line,
                kind: LegacyDiagnosticKind::Unsupported {
                    description: format!("counted users undecided: {what}"),
                },
            });
        }
        // A neutral declaration is checked by the derivation of the body.
        if let Some(own) = own
            && own.counted_users.neutral
        {
            let derived = unit.derive_body(function, &mut BTreeSet::new());
            let (verdict, reason) = match derived {
                CallEffect::Neutral => (ClauseVerdict::Held, String::new()),
                CallEffect::Opaque(reason) => (ClauseVerdict::Undecided, reason),
            };
            records.push(ClauseRecord {
                clause: "resource_user_neutral()".into(),
                verdict,
                line: 0,
                reason,
            });
        }
        if !tracked.is_empty() {
            let statements = parse_block(&texts, 0, texts.len());
            let mut initial = PathState::default();
            for formal in &tracked {
                initial.counts.insert(formal.clone(), Count::Known(0));
            }
            // A literal premise of this function's own declaration fixes the
            // formal's value for the body it is checked against.
            for premise in unit.premises.declared(function) {
                if let (Some(Some(name)), Some(value)) =
                    (formals.get(premise.index), literal_value(&premise.literal))
                {
                    initial
                        .values
                        .insert(name.clone(), Value::OneOf(BTreeSet::from([value])));
                }
            }
            let walker = Walker {
                unit,
                texts: &texts,
                offset: body.0 + 1,
                origins: &origins,
                stable: &stable,
                base_types: &base_types,
                exit_formals: &exit_formals,
            };
            let mut exits = Vec::new();
            let mut abandoned = None;
            walker.run(
                &statements,
                vec![initial],
                &mut exits,
                &mut abandoned,
                function_line,
            );
            // Where the write happens is not known, so no exit's count is.
            if let Some((_, what)) = unnamed.first() {
                for exit in &mut exits {
                    exit.state.undecide_all(what);
                }
            }
            let clauses = own.map(|own| own.counted_users.clone()).unwrap_or_default();
            decide(
                function,
                &formals,
                &tracked,
                &clauses,
                &exits,
                abandoned.as_deref(),
                &mut records,
                &mut diagnostics,
                function_line,
            );
        }
        Some((records, diagnostics))
    }

    /// Whether the declared counted-user clauses of `callee`, whose body is
    /// defined in this unit, hold against that body. A declaration is applied
    /// at a call only when they do: a body here is checked, never replaced.
    fn verify_declared(&self, callee: &str) -> Result<(), String> {
        if let Some(known) = self.verified.borrow().get(callee) {
            return known.clone();
        }
        // A cycle through declared operations is not verified.
        self.verified.borrow_mut().insert(
            callee.to_owned(),
            Err(format!("`{callee}` is verified through itself")),
        );
        let result = match self.evaluate(callee) {
            Some((records, _)) => {
                let result = records
                    .iter()
                    .find(|record| record.verdict != ClauseVerdict::Held)
                    .map_or(Ok(()), |record| {
                        Err(format!(
                            "the declaration of `{callee}` does not hold against its body here \
                             (`{}` {}: {})",
                            record.clause,
                            record.verdict.spelling(),
                            record.reason
                        ))
                    });
                self.consulted
                    .borrow_mut()
                    .insert(callee.to_owned(), records);
                result
            }
            None => Err(format!(
                "`{callee}` states no clause its body can be checked against"
            )),
        };
        self.verified
            .borrow_mut()
            .insert(callee.to_owned(), result.clone());
        result
    }
}

fn literal_value(literal: &[String]) -> Option<i64> {
    match literal {
        [digits] => digits.parse().ok(),
        [minus, digits] if minus == "-" => digits.parse::<i64>().ok().map(|value| -value),
        _ => None,
    }
}

/// The formals no statement rebinds (the reading of card
/// W45-FB-RETRY-LIFETIME's container rule, reused).
fn stable_formals(texts: &[&str], formals: &[Option<String>]) -> BTreeSet<String> {
    let names = formals.iter().flatten().cloned().collect::<BTreeSet<_>>();
    let read = super::container_publication::CallerFormals::read(texts, &names);
    names
        .into_iter()
        .filter(|name| read.contains(name))
        .collect()
}

/// One counter operation the body performs, found lexically.
struct Operation {
    line: usize,
    what: String,
    actual: String,
    formal: Option<String>,
    record_match: CounterRecordMatch,
}

impl Unit<'_> {
    fn body(&self, function: &str) -> Option<(usize, usize)> {
        let (start, _) = find_function_body(self.tokens, function)?;
        let end = matching(self.tokens, start, "{", "}")?;
        Some((start, end))
    }

    /// The body's tokens with C's multi-character punctuators fused, and the
    /// body-relative index of each fused token's first token.
    fn fused(&self, body: (usize, usize)) -> (Vec<String>, Vec<usize>) {
        let raw = self.tokens[body.0 + 1..body.1]
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        super::container_publication::fuse(&raw).into_iter().unzip()
    }

    fn line(&self, index: usize) -> usize {
        self.tokens.get(index).map_or(0, |token| token.line)
    }

    /// The counter operations a body spells: declared operations at their
    /// declared positions, exit-clause calls at their clause positions, and
    /// direct writes to a declared counter member (keyed by record type).
    fn operations(
        &self,
        texts: &[&str],
        offset: usize,
        origins: &[usize],
        base_types: &BaseRecordTypes,
        exit_formals: &BTreeSet<String>,
    ) -> Vec<Operation> {
        let mut found = Vec::new();
        for index in 0..texts.len() {
            if let Some((write, record_match)) =
                self.direct_counter_write(texts, index, base_types, exit_formals)
            {
                found.push(Operation {
                    line: self.line(offset + origins[write.start]),
                    what: format!("`{}`", write.spelling),
                    actual: write.actual,
                    formal: write.base,
                    record_match,
                });
                continue;
            }
            if !(is_identifier(texts[index]) && texts.get(index + 1) == Some(&"(")) {
                continue;
            }
            let Some(contract) = self.contracts.contract(texts[index]) else {
                continue;
            };
            let Some(close) = close_of(texts, index + 1) else {
                continue;
            };
            let arguments = split_arguments(&texts[index + 2..close]);
            let positions = contract
                .counted_users
                .effects
                .keys()
                .copied()
                .chain(
                    contract
                        .counted_users
                        .exits
                        .iter()
                        .map(|exit| exit.parameter),
                )
                .collect::<BTreeSet<_>>();
            for position in positions {
                let actual = arguments.get(position).copied().unwrap_or(&[]);
                found.push(Operation {
                    line: self.line(offset + origins[index]),
                    what: format!("by `{}`", texts[index]),
                    actual: actual.join(" "),
                    formal: match actual {
                        [name] if is_identifier(name) => Some((*name).to_owned()),
                        _ => None,
                    },
                    record_match: CounterRecordMatch::Matched,
                });
            }
        }
        found
    }

    /// Card **W47-COUNTED-USER-MEMBER-NAME-MATCH**: match a counter write's
    /// base record type against the counter declaration's record type(s).
    pub(super) fn match_counter_record(
        &self,
        base_types: &BaseRecordTypes,
        member: &str,
        base: Option<&str>,
    ) -> CounterRecordMatch {
        let Some(Some(expected_records)) = self.counter_records.get(member) else {
            return CounterRecordMatch::Unresolved;
        };
        let Some(base_name) = base else {
            return CounterRecordMatch::Unresolved;
        };
        let Some(Some(base_record)) = base_types.by_name.get(base_name) else {
            return CounterRecordMatch::Unresolved;
        };
        if expected_records.contains(base_record) {
            CounterRecordMatch::Matched
        } else {
            CounterRecordMatch::Distinct
        }
    }

    /// Whether `record` has at least one declared counter member in
    /// `self.counter_records`.
    fn has_declared_counter_for_record(&self, record: &str) -> bool {
        self.counter_records
            .values()
            .any(|records| records.as_ref().is_some_and(|set| set.contains(record)))
    }

    /// Whether `base`'s resolved pointee record type has a declared counter
    /// member in `self.counter_records`.
    fn base_has_declared_counter(&self, base_types: &BaseRecordTypes, base: &str) -> bool {
        base_types
            .by_name
            .get(base)
            .and_then(Option::as_deref)
            .is_some_and(|record| self.has_declared_counter_for_record(record))
    }

    /// Card **FP-PLUG-COUNTED-USER-DIRECT-MEMBER-INC**: match a direct member
    /// write at `index` in a function whose `exit_formals` are named by
    /// `resource_user_exit` clauses.
    ///
    /// When a write targets a declared counter member (`self.counters`) on a
    /// formal named by `resource_user_exit` whose record type has no declared
    /// counter in `self.counter_records`, fail closed to `Unresolved` instead
    /// of dismissing the write as `Distinct` (never promoting to `Safe` and
    /// never emitting a false `Unsafe` refutation). Likewise, when a direct
    /// step write (`++` or `--`) targets any member of such an exit-tracked
    /// formal whose record type has no declared counter, fail closed to
    /// `Unresolved`.
    fn direct_counter_write(
        &self,
        texts: &[&str],
        index: usize,
        base_types: &BaseRecordTypes,
        exit_formals: &BTreeSet<String>,
    ) -> Option<(CounterWrite, CounterRecordMatch)> {
        if let Some(write) = counter_write(texts, index, &self.counters) {
            let mut record_match =
                self.match_counter_record(base_types, &write.member, write.base.as_deref());
            if record_match == CounterRecordMatch::Distinct
                && let Some(base) = write.base.as_deref()
                && exit_formals.contains(base)
                && !self.base_has_declared_counter(base_types, base)
            {
                record_match = CounterRecordMatch::Unresolved;
            }
            return (record_match != CounterRecordMatch::Distinct).then_some((write, record_match));
        }
        if exit_formals.is_empty() {
            return None;
        }
        let write = member_write(texts, index, &|_| true)?;
        write.step?;
        let base = write.base?;
        if !exit_formals.contains(base) || self.base_has_declared_counter(base_types, base) {
            return None;
        }
        let place = &texts[write.start..write.end];
        let write = CounterWrite {
            start: write.start,
            end: write.end,
            member: write.member.to_owned(),
            base: Some(base.to_owned()),
            actual: base.to_owned(),
            spelling: place.join(" "),
            reading: reading(true, write.step),
        };
        Some((write, CounterRecordMatch::Unresolved))
    }

    /// Card **W47-COUNTED-USER-MEMBER-NAME-MATCH**: resolve pointee record
    /// types of `function`'s formals (and uniquely declared locals when Clang's
    /// AST is available).
    fn base_record_types(&self, function: &str) -> BaseRecordTypes {
        let mut by_name = BTreeMap::new();
        for (index, token) in self.tokens.iter().enumerate() {
            if token.text != function
                || self.tokens.get(index + 1).map(|t| t.text.as_str()) != Some("(")
            {
                continue;
            }
            let Some(close) = matching(self.tokens, index + 1, "(", ")") else {
                continue;
            };
            if self.tokens.get(close + 1).map(|t| t.text.as_str()) != Some("{") {
                continue;
            }
            let param_texts = self.tokens[index + 2..close]
                .iter()
                .map(|t| t.text.as_str())
                .collect::<Vec<_>>();
            for group in split_parameter_groups(&param_texts) {
                if let Some(name) = parameter_declarator_name(group) {
                    let record = extract_pointee_record_from_declarator(group, &self.typedefs);
                    by_name.insert(name.to_owned(), record);
                }
            }
            break;
        }
        if let Some(index) = StatementIndex::read(function) {
            let mut locals: BTreeMap<String, Option<String>> = BTreeMap::new();
            collect_ast_record_types(&index.function, &mut by_name, &mut locals);
            for (name, record) in locals {
                by_name.entry(name).or_insert(record);
            }
        }
        BaseRecordTypes { by_name }
    }

    /// Card UNREAD-MEMBER-SPELLINGS: the uses in `function`'s body that may
    /// write a declared counter without naming it at the store.
    fn unnamed_writes(&self, function: &str) -> Vec<UnnamedWrite> {
        if let Some(known) = self.unnamed.borrow().get(function) {
            return known.clone();
        }
        let found = self.read_unnamed_writes(function);
        self.unnamed
            .borrow_mut()
            .insert(function.to_owned(), found.clone());
        found
    }

    fn read_unnamed_writes(&self, function: &str) -> Vec<UnnamedWrite> {
        let Some(body) = self.body(function) else {
            return Vec::new();
        };
        let counter = |name: &str| self.counters.contains(name);
        // No token has to name a counter or an operator: `return t;` converts.
        if self.counters.is_empty() {
            return Vec::new();
        }
        let describe = |(line, member): (usize, String)| {
            (
                line,
                format!("the address of the counter `{member}` is kept or handed on"),
            )
        };
        if let Some(index) = StatementIndex::read(function) {
            let holds = |_: Option<&str>, name: &str, ty: &serde_json::Value| {
                counter(name) && may_count(type_text(ty))
            };
            let shared = |place: &serde_json::Value| {
                segments(place)
                    .into_iter()
                    .find(|segment| index.aggregates.peer_reaches(&segment.field, &holds))
                    .map(|segment| segment.name)
            };
            let reached =
                |place: &serde_json::Value| counter_of(place, &counter).or_else(|| shared(place));
            let mut kept = addresses(
                &index,
                self.contracts,
                &|place| counter_of(place, &counter),
                false,
            );
            // `shared` reads the element of an array member.
            kept.extend(addresses(&index, self.contracts, &shared, true));
            let overwritten = counters_overwritten(&index, &counter);
            let objects = Objects {
                facts: &index.aggregates,
                member: &|place| reached(place).is_some(),
                holds: &holds,
                contents: false,
            };
            let mut beside = Vec::new();
            visit(&index.function, None, &mut |node, place, _| {
                if let Some(member) = shared(place) {
                    beside.push((index.node_line(node).unwrap_or(0), member));
                }
            });
            let viewed = views(&index, self.contracts, &objects);
            let filled = fills(
                &index,
                self.contracts,
                &objects,
                &|_, contract, position| {
                    let clauses = &contract.counted_users;
                    clauses.neutral
                        || clauses.effects.contains_key(&position)
                        || clauses.exits.iter().any(|exit| exit.parameter == position)
                },
            );
            return kept
                .into_iter()
                .map(describe)
                .chain(overwritten.into_iter().map(|(line, record)| {
                    let what = format!("a store of a whole `{record}` may overwrite a counter");
                    (line, what)
                }))
                .chain(filled.into_iter().map(|(line, actual)| {
                    let what = format!("a counter may be written through {actual}");
                    (line, what)
                }))
                .chain(beside.into_iter().map(|(line, member)| {
                    let what = format!("a store to `{member}` writes a union that holds a counter");
                    (line, what)
                }))
                .chain(viewed.into_iter().map(|(line, view)| {
                    let what = format!("a counter may be written through `{view}`");
                    (line, what)
                }))
                .collect();
        }
        // A whole-record store needs Clang's types: without its tree rule 11f
        // admits no aggregate copy.
        let (owned, origins) = self.fused(body);
        let texts = owned.iter().map(String::as_str).collect::<Vec<_>>();
        token_addresses(&texts, &counter, &|_| false, &|callee, position| {
            declared_position(
                self.contracts,
                callee,
                position,
                self.body(callee).is_some(),
            )
        })
        .into_iter()
        .map(|(at, member)| (self.line(body.0 + 1 + origins[at]), member.to_owned()))
        .map(describe)
        .collect()
    }

    /// The effect of calling `callee` as far as neutrality goes: the declared
    /// effects and exit clauses are applied by the walker before this is asked.
    fn call_effect(&self, callee: &str, visiting: &mut BTreeSet<String>) -> CallEffect {
        let contract = self.contracts.contract(callee);
        if contract.is_some_and(|contract| contract.counted_users.neutral) {
            // Card W45-SR5-SOUNDNESS (`DECLARED-NEUTRAL-UNVERIFIED-AT-CALL`):
            // a declared neutrality of a body this unit defines is applied
            // only when that body verifies it, as every other declared clause
            // is; before, it was applied before the body was examined.
            if self.body(callee).is_some() {
                return match self.verify_declared(callee) {
                    Ok(()) => CallEffect::Neutral,
                    Err(reason) => CallEffect::Opaque(reason),
                };
            }
            return CallEffect::Neutral;
        }
        if self.body(callee).is_some() {
            return self.derive_body(callee, visiting);
        }
        match contract {
            Some(contract) if contract.counted_users.is_empty() => CallEffect::Neutral,
            Some(_) => CallEffect::Opaque(format!(
                "`{callee}` declares counted-user clauses this position does not apply"
            )),
            None => CallEffect::Opaque(format!(
                "call to `{callee}`, which has no contract in force and no body in this unit"
            )),
        }
    }

    /// Flow-insensitive derivation of a body defined in this unit: neutral
    /// when it writes no declared counter and every call it makes is neutral.
    fn derive_body(&self, callee: &str, visiting: &mut BTreeSet<String>) -> CallEffect {
        if let Some(known) = self.derived.borrow().get(callee) {
            return known.clone();
        }
        if !visiting.insert(callee.to_owned()) {
            return CallEffect::Opaque(format!("recursive call to `{callee}`"));
        }
        let Some(body) = self.body(callee) else {
            return CallEffect::Opaque(format!("no body for `{callee}`"));
        };
        let (owned, _) = self.fused(body);
        let texts = owned.iter().map(String::as_str).collect::<Vec<_>>();
        let base_types = self.base_record_types(callee);
        let mut result = self
            .unnamed_writes(callee)
            .first()
            .map_or(CallEffect::Neutral, |(_, what)| {
                CallEffect::Opaque(format!("in `{callee}`, {what}"))
            });
        for index in 0..texts.len() {
            if result != CallEffect::Neutral {
                break;
            }
            if let Some(write) = counter_write(&texts, index, &self.counters) {
                match self.match_counter_record(&base_types, &write.member, write.base.as_deref()) {
                    CounterRecordMatch::Distinct => {}
                    CounterRecordMatch::Matched => {
                        result = CallEffect::Opaque(format!(
                            "`{callee}` writes the counter (`{}`)",
                            write.spelling
                        ));
                        break;
                    }
                    CounterRecordMatch::Unresolved => {
                        result = CallEffect::Opaque(format!(
                            "`{callee}` writes `{}` with an unresolved record type",
                            write.spelling
                        ));
                        break;
                    }
                }
            }
            if let Some(reason) = opaque_callee(&texts, index) {
                result = CallEffect::Opaque(format!("`{callee}` {reason}"));
                break;
            }
            if !(is_identifier(texts[index])
                && texts.get(index + 1) == Some(&"(")
                && !KEYWORDS.contains(&texts[index]))
            {
                continue;
            }
            let inner = texts[index];
            if let Some(contract) = self.contracts.contract(inner)
                && (!contract.counted_users.effects.is_empty()
                    || !contract.counted_users.exits.is_empty())
            {
                result = CallEffect::Opaque(format!(
                    "`{callee}` performs a counted-user operation through `{inner}`"
                ));
                break;
            }
            if let CallEffect::Opaque(reason) = self.call_effect(inner, visiting) {
                result = CallEffect::Opaque(if inner == callee {
                    reason
                } else {
                    format!("`{callee}` calls `{inner}`: {reason}")
                });
                break;
            }
        }
        visiting.remove(callee);
        self.derived
            .borrow_mut()
            .insert(callee.to_owned(), result.clone());
        result
    }
}

/// A direct write to a declared counter member.
struct CounterWrite {
    /// The first token of the write and one past its last.
    start: usize,
    end: usize,
    /// The counter member name (e.g. `users`).
    member: String,
    /// The name the counter is reached through, `None` when the base is no one
    /// name: the write is then of an unknown object's counter.
    base: Option<String>,
    /// The base as spelled.
    actual: String,
    spelling: String,
    reading: Reading,
}

/// The write of a declared counter member whose operator stands at `index`:
/// a step (`B->C++`, `--B->C`) or any other assignment (an undecided write).
/// Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE: the base may be
/// spelled any way ([`crate::declared_member_write`]).
fn counter_write(
    texts: &[&str],
    index: usize,
    counters: &BTreeSet<String>,
) -> Option<CounterWrite> {
    let write = member_write(texts, index, &|member| counters.contains(member))?;
    let place = &texts[write.start..write.end];
    Some(CounterWrite {
        start: write.start,
        end: write.end,
        member: write.member.to_owned(),
        base: write.base.map(str::to_owned),
        actual: write.base.map_or_else(|| place.join(" "), str::to_owned),
        spelling: place.join(" "),
        reading: reading(write.base.is_some(), write.step),
    })
}

const RECORD_QUALIFIERS: [&str; 6] = [
    "const",
    "volatile",
    "restrict",
    "__restrict",
    "__restrict__",
    "_Atomic",
];

const PARAM_SPECIFIERS: [&str; 22] = [
    "void",
    "char",
    "short",
    "int",
    "long",
    "float",
    "double",
    "signed",
    "unsigned",
    "_Bool",
    "bool",
    "const",
    "volatile",
    "restrict",
    "__restrict",
    "__restrict__",
    "_Atomic",
    "register",
    "struct",
    "union",
    "enum",
    "typedef",
];

fn split_parameter_groups<'a>(texts: &'a [&'a str]) -> Vec<&'a [&'a str]> {
    if texts.is_empty() || texts == ["void"] {
        return Vec::new();
    }
    let mut groups = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                groups.push(&texts[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    groups.push(&texts[start..]);
    groups
}

fn parameter_declarator_name<'a>(mut group: &'a [&'a str]) -> Option<&'a str> {
    if group
        .iter()
        .any(|text| matches!(*text, "(" | ")" | "{" | "}" | "."))
    {
        return None;
    }
    while group.last() == Some(&"]") {
        let open = group.iter().rposition(|text| *text == "[")?;
        group = &group[..open];
    }
    let last = *group.last()?;
    if !is_identifier(last) || PARAM_SPECIFIERS.contains(&last) || group.len() < 2 {
        return None;
    }
    if matches!(group[group.len() - 2], "struct" | "union" | "enum") {
        return None;
    }
    Some(last)
}

fn extract_pointee_record_from_declarator(
    group: &[&str],
    typedefs: &BTreeMap<String, Option<String>>,
) -> Option<String> {
    if group
        .iter()
        .any(|text| matches!(*text, "(" | ")" | "[" | "]" | "{" | "}" | "."))
    {
        return None;
    }
    let mut star_pos = None;
    for (index, text) in group.iter().enumerate() {
        if *text == "*" {
            if star_pos.is_some() {
                return None;
            }
            star_pos = Some(index);
        }
    }
    let star = star_pos?;
    let before_star = group[..star]
        .iter()
        .copied()
        .filter(|text| !RECORD_QUALIFIERS.contains(text))
        .collect::<Vec<_>>();
    match before_star.as_slice() {
        [kind @ ("struct" | "union"), tag] if is_identifier(tag) => Some(format!("{kind} {tag}")),
        [alias] if is_identifier(alias) => typedefs.get(*alias).and_then(Clone::clone),
        _ => None,
    }
}

fn parse_pointee_record_from_clang_type(ty: &str) -> Option<String> {
    let mut stars = 0usize;
    let mut before_star = String::new();
    for ch in ty.chars() {
        if ch == '*' {
            stars += 1;
        } else if stars == 0 {
            before_star.push(ch);
        }
    }
    if stars != 1 {
        return None;
    }
    let words = before_star
        .split_whitespace()
        .filter(|word| !RECORD_QUALIFIERS.contains(word))
        .collect::<Vec<_>>();
    match words.as_slice() {
        [kind @ ("struct" | "union"), tag] if is_identifier(tag) => Some(format!("{kind} {tag}")),
        _ => None,
    }
}

fn collect_typedef_records(tokens: &[Token]) -> BTreeMap<String, Option<String>> {
    let mut map: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut depth = 0usize;
    let mut index = 0usize;
    while index < tokens.len() {
        let text = tokens[index].text.as_str();
        if text == "{" {
            depth += 1;
            index += 1;
            continue;
        }
        if text == "}" {
            depth = depth.saturating_sub(1);
            index += 1;
            continue;
        }
        if depth == 0 && text == "typedef" {
            let kind = tokens.get(index + 1).map(|t| t.text.as_str());
            let tag = tokens.get(index + 2).map(|t| t.text.as_str());
            if let (Some(kind @ ("struct" | "union")), Some(tag)) = (kind, tag)
                && is_identifier(tag)
            {
                let after = match tokens.get(index + 3).map(|t| t.text.as_str()) {
                    Some("{") => matching(tokens, index + 3, "{", "}").map(|close| close + 1),
                    Some(_) => Some(index + 3),
                    None => None,
                };
                if let Some(after) = after
                    && let Some(alias) = tokens.get(after).map(|t| t.text.as_str())
                    && is_identifier(alias)
                    && tokens.get(after + 1).map(|t| t.text.as_str()) == Some(";")
                {
                    let target = format!("{kind} {tag}");
                    map.entry(alias.to_owned())
                        .and_modify(|existing| {
                            if existing.as_deref() != Some(target.as_str()) {
                                *existing = None;
                            }
                        })
                        .or_insert(Some(target));
                    index = after + 2;
                    continue;
                }
            }
        }
        index += 1;
    }
    map
}

fn declared_parameter_record_type(
    tokens: &[Token],
    function: &str,
    position: usize,
    typedefs: &BTreeMap<String, Option<String>>,
) -> Option<Option<String>> {
    let mut brace_depth = 0usize;
    let mut found: Option<Option<String>> = None;
    for index in 0..tokens.len() {
        let text = tokens[index].text.as_str();
        if text == "{" {
            brace_depth += 1;
            continue;
        }
        if text == "}" {
            brace_depth = brace_depth.saturating_sub(1);
            continue;
        }
        if brace_depth != 0
            || text != function
            || tokens.get(index + 1).map(|t| t.text.as_str()) != Some("(")
        {
            continue;
        }
        if index == 0
            || matches!(
                tokens[index - 1].text.as_str(),
                "=" | "," | "(" | ";" | "{" | "}"
            )
        {
            continue;
        }
        let Some(close) = matching(tokens, index + 1, "(", ")") else {
            continue;
        };
        let mut after = close + 1;
        while tokens.get(after).map(|t| t.text.as_str()) == Some("__attribute__") {
            let Some(attr_close) = matching(tokens, after + 1, "(", ")") else {
                break;
            };
            after = attr_close + 1;
        }
        if !matches!(tokens.get(after).map(|t| t.text.as_str()), Some(";" | "{")) {
            continue;
        }
        let param_texts = tokens[index + 2..close]
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>();
        let groups = split_parameter_groups(&param_texts);
        let record = groups
            .get(position)
            .and_then(|group| extract_pointee_record_from_declarator(group, typedefs));
        match &mut found {
            None => found = Some(record),
            Some(existing) => {
                if *existing != record {
                    *existing = None;
                }
            }
        }
    }
    found
}

fn declared_counter_records(
    tokens: &[Token],
    contracts: &ResourceContracts,
    typedefs: &BTreeMap<String, Option<String>>,
) -> BTreeMap<String, Option<BTreeSet<String>>> {
    let mut per_counter: BTreeMap<String, (BTreeSet<String>, bool)> = BTreeMap::new();
    for (fn_name, contract) in contracts.functions() {
        for (&position, operation) in &contract.counted_users.effects {
            let entry = per_counter.entry(operation.counter.clone()).or_default();
            if let Some(resolved) =
                declared_parameter_record_type(tokens, fn_name, position, typedefs)
            {
                match resolved {
                    Some(record) => {
                        entry.0.insert(record);
                    }
                    None => {
                        entry.1 = true;
                    }
                }
            }
        }
    }
    per_counter
        .into_iter()
        .map(|(counter, (records, any_unresolved))| {
            let resolved = (!any_unresolved && !records.is_empty()).then_some(records);
            (counter, resolved)
        })
        .collect()
}

fn collect_ast_record_types(
    node: &serde_json::Value,
    by_name: &mut BTreeMap<String, Option<String>>,
    locals: &mut BTreeMap<String, Option<String>>,
) {
    let kind = node["kind"].as_str().unwrap_or("");
    if kind == "ParmVarDecl"
        && let Some(name) = node["name"].as_str()
    {
        let ty = node["type"]["desugaredQualType"]
            .as_str()
            .or_else(|| node["type"]["qualType"].as_str());
        let parsed = ty.and_then(parse_pointee_record_from_clang_type);
        if parsed.is_some() && by_name.get(name).is_none_or(std::option::Option::is_none) {
            by_name.insert(name.to_owned(), parsed);
        }
    } else if kind == "VarDecl"
        && let Some(name) = node["name"].as_str()
    {
        let ty = node["type"]["desugaredQualType"]
            .as_str()
            .or_else(|| node["type"]["qualType"].as_str());
        let parsed = ty.and_then(parse_pointee_record_from_clang_type);
        if by_name.contains_key(name) {
            by_name.insert(name.to_owned(), None);
        } else {
            locals
                .entry(name.to_owned())
                .and_modify(|existing| {
                    if *existing != parsed {
                        *existing = None;
                    }
                })
                .or_insert(parsed);
        }
    }
    if let Some(inner) = node["inner"].as_array() {
        for child in inner {
            collect_ast_record_types(child, by_name, locals);
        }
    }
}

/// Card W45-SR5-SOUNDNESS: the reason an event behind a conditional operator
/// undecides the counts.
const CONDITIONAL_EVENT: &str = "a call or counter write C may skip behind `?:`, `&&` or `||`, which this pass does not fork on";

/// Card W45-SR5-SOUNDNESS: the token indices C may skip in one fused
/// expression: every token after a `?`, `&&` or `||` up to the end of the
/// group that operator is in. A superset of the conditionally evaluated
/// tokens (the second and third operands of `?:` both count).
fn conditional_positions(texts: &[&str]) -> Vec<bool> {
    let mut conditional = vec![false; texts.len()];
    let mut depth = 0usize;
    let mut starts: Vec<usize> = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                depth = depth.saturating_sub(1);
                starts.retain(|start| *start <= depth);
            }
            _ => {}
        }
        if matches!(*text, "?" | "&&" | "||") {
            starts.push(depth);
        }
        conditional[index] = starts.iter().any(|start| *start <= depth);
    }
    conditional
}

/// A call through something that is not a name: `) (` after a group that is
/// not a cast, or `] (`. Card W45-SR5-SOUNDNESS: a group that is a call's
/// argument list, followed by `(`, calls the call's result (`f(a)(b)`), which
/// is not a name either (gateway constraint 10c, rule 2).
fn opaque_callee(texts: &[&str], index: usize) -> Option<String> {
    if texts.get(index + 1) != Some(&"(") {
        return None;
    }
    match texts[index] {
        "]" => Some("calls through a subscripted expression".into()),
        ")" => {
            let open = open_of(texts, index)?;
            let first = texts.get(open + 1).copied().unwrap_or("");
            let before = open.checked_sub(1).map(|at| texts[at]);
            let argument_list = before.is_some_and(|word| {
                is_identifier(word) && !KEYWORDS.contains(&word) || word == ")" || word == "]"
            });
            if argument_list {
                Some("calls through a call's result".into())
            } else if TYPE_WORDS.contains(&first) {
                None
            } else {
                Some("calls through an expression".into())
            }
        }
        _ => None,
    }
}

fn close_of(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn open_of(texts: &[&str], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for index in (0..=close).rev() {
        match texts[index] {
            ")" | "]" | "}" => depth += 1,
            "(" | "[" | "{" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn split_arguments<'a>(texts: &'a [&'a str]) -> Vec<&'a [&'a str]> {
    if texts.is_empty() {
        return Vec::new();
    }
    let mut arguments = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                arguments.push(&texts[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    arguments.push(&texts[start..]);
    arguments
}

/// The end (exclusive) of the statement starting at `start`: its `;` at depth
/// zero, or the end of the range.
fn statement_end(texts: &[&str], start: usize, end: usize) -> usize {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().take(end).skip(start) {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            ";" if depth == 0 => return index + 1,
            _ => {}
        }
    }
    end
}

fn parse_block(texts: &[&str], start: usize, end: usize) -> Vec<Stmt> {
    let mut statements = Vec::new();
    let mut cursor = start;
    while cursor < end {
        let (statement, next) = parse_statement(texts, cursor, end);
        statements.push(statement);
        if next <= cursor {
            statements.push(Stmt::Unsupported("unparsed statement".into()));
            break;
        }
        cursor = next;
    }
    statements
}

fn parse_statement(texts: &[&str], start: usize, end: usize) -> (Stmt, usize) {
    match texts[start] {
        ";" => (Stmt::Block(Vec::new()), start + 1),
        "{" => match close_of(texts, start) {
            Some(close) if close < end => {
                (Stmt::Block(parse_block(texts, start + 1, close)), close + 1)
            }
            _ => (Stmt::Unsupported("unbalanced block".into()), end),
        },
        "if" => {
            let Some(close) = texts
                .get(start + 1)
                .filter(|text| **text == "(")
                .and_then(|_| close_of(texts, start + 1))
            else {
                return (Stmt::Unsupported("malformed if".into()), end);
            };
            let (then, next) = parse_statement(texts, close + 1, end);
            if texts.get(next) == Some(&"else") {
                let (otherwise, after) = parse_statement(texts, next + 1, end);
                (
                    Stmt::If {
                        condition: (start + 2, close),
                        then: Box::new(then),
                        otherwise: Some(Box::new(otherwise)),
                    },
                    after,
                )
            } else {
                (
                    Stmt::If {
                        condition: (start + 2, close),
                        then: Box::new(then),
                        otherwise: None,
                    },
                    next,
                )
            }
        }
        "return" => {
            let stop = statement_end(texts, start, end);
            (
                Stmt::Return {
                    expression: (start + 1, stop.saturating_sub(1).max(start + 1)),
                    line: start,
                },
                stop,
            )
        }
        // `do S while (0);` is S, exactly once (constraint 5c's spelling).
        "do" => {
            let (body, next) = parse_statement(texts, start + 1, end);
            if texts.get(next..next + 5) == Some(&["while", "(", "0", ")", ";"][..]) {
                (body, next + 5)
            } else {
                loop_statement(texts, start, end)
            }
        }
        "while" | "for" => loop_statement(texts, start, end),
        "switch" => (Stmt::Unsupported("a `switch`".into()), end),
        "goto" | "case" | "default" => (Stmt::Unsupported("a jump or label".into()), end),
        "break" | "continue" => (Stmt::Unsupported("a jump or label".into()), end),
        _ => {
            if texts.get(start + 1) == Some(&":") && is_identifier(texts[start]) {
                return (Stmt::Unsupported("a jump or label".into()), end);
            }
            let stop = statement_end(texts, start, end);
            (Stmt::Expression((start, stop)), stop)
        }
    }
}

/// Card CG27: a loop statement whose extent is read, or the pre-existing
/// refusal when it is not.
fn loop_statement(texts: &[&str], start: usize, end: usize) -> (Stmt, usize) {
    match loops::statement_extent(texts, start, end) {
        Some(stop) => (Stmt::Loop((start, stop)), stop),
        None => (Stmt::Unsupported("a loop".into()), end),
    }
}

/// The path enumerator.
struct Walker<'a> {
    unit: &'a Unit<'a>,
    texts: &'a [&'a str],
    offset: usize,
    origins: &'a [usize],
    stable: &'a BTreeSet<String>,
    base_types: &'a BaseRecordTypes,
    exit_formals: &'a BTreeSet<String>,
}

impl Walker<'_> {
    fn line(&self, index: usize) -> usize {
        let origin = self.origins.get(index).copied().unwrap_or(index);
        self.unit.line(self.offset + origin)
    }

    fn run(
        &self,
        statements: &[Stmt],
        states: Vec<PathState>,
        exits: &mut Vec<Exit>,
        abandoned: &mut Option<String>,
        function_line: usize,
    ) {
        let falling = self.block(statements, states, exits, abandoned);
        // Falling off the end of the body returns no value.
        for state in falling {
            exits.push(Exit {
                line: function_line,
                returned: Returned::Void,
                state,
            });
        }
    }

    fn block(
        &self,
        statements: &[Stmt],
        mut states: Vec<PathState>,
        exits: &mut Vec<Exit>,
        abandoned: &mut Option<String>,
    ) -> Vec<PathState> {
        for statement in statements {
            if states.is_empty() || abandoned.is_some() {
                return Vec::new();
            }
            states = self.statement(statement, states, exits, abandoned);
            if states.len() + exits.len() > PATH_BOUND {
                *abandoned = Some(format!("more than {PATH_BOUND} paths"));
                return Vec::new();
            }
        }
        states
    }

    fn statement(
        &self,
        statement: &Stmt,
        states: Vec<PathState>,
        exits: &mut Vec<Exit>,
        abandoned: &mut Option<String>,
    ) -> Vec<PathState> {
        match statement {
            Stmt::Block(inner) => self.block(inner, states, exits, abandoned),
            Stmt::Unsupported(what) => {
                *abandoned = Some(format!(
                    "the body contains {what}, which this pass does not model"
                ));
                Vec::new()
            }
            // Card CG27 (rule 11x): a loop whose every token keeps the counts
            // as it found them is summarized by the identity on the counts,
            // forgetting the values of the names it spells; any other loop is
            // refused with the pre-existing wording, never assumed.
            Stmt::Loop(range) => {
                match loops::neutral_loop(self.unit, self.base_types, self.texts, *range) {
                    Ok(names) => states
                        .into_iter()
                        .map(|mut state| {
                            for name in &names {
                                state.values.remove(name);
                            }
                            state
                        })
                        .collect(),
                    Err(_) => {
                        *abandoned =
                            Some("the body contains a loop, which this pass does not model".into());
                        Vec::new()
                    }
                }
            }
            Stmt::Expression(range) => states
                .into_iter()
                .flat_map(|state| {
                    self.expression(*range, state)
                        .into_iter()
                        .map(|(state, _)| state)
                })
                .collect(),
            Stmt::Return { expression, line } => {
                for state in states {
                    for (state, returned) in self.expression(*expression, state) {
                        exits.push(Exit {
                            line: self.line(*line),
                            returned,
                            state,
                        });
                    }
                }
                Vec::new()
            }
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                let mut taken = Vec::new();
                let mut skipped = Vec::new();
                let cond_texts = &self.texts[condition.0..condition.1];
                let member_cmp = member_comparison(cond_texts);
                let zero_checked = open_coded_zero_checks(cond_texts, &self.unit.counters)
                    .into_iter()
                    .filter(|(formal, counter)| {
                        self.unit
                            .match_counter_record(self.base_types, counter, Some(formal))
                            == CounterRecordMatch::Matched
                    })
                    .collect::<Vec<_>>();
                for state in states {
                    for (mut state, _) in self.expression(*condition, state) {
                        for (formal, counter) in &zero_checked {
                            if state.pending.remove(*formal).is_some() {
                                state.counts.insert(
                                    (*formal).to_owned(),
                                    Count::Undecided(format!(
                                        "open-coded zero check on `{formal}->{counter}`"
                                    )),
                                );
                            }
                        }
                        let (may_true, may_false) = self.decide(*condition, &state);
                        if may_true {
                            if !state.entry_frozen
                                && let Some((member, k, equal)) = member_cmp
                            {
                                if let Some(refined) =
                                    refine_member_value(state.entry_members.get(member), k, equal)
                                {
                                    let mut next = state.clone();
                                    next.entry_members.insert(member.to_owned(), refined);
                                    taken.push(next);
                                }
                            } else {
                                taken.push(state.clone());
                            }
                        }
                        if may_false {
                            if !state.entry_frozen
                                && let Some((member, k, equal)) = member_cmp
                            {
                                if let Some(refined) =
                                    refine_member_value(state.entry_members.get(member), k, !equal)
                                {
                                    let mut next = state;
                                    next.entry_members.insert(member.to_owned(), refined);
                                    skipped.push(next);
                                }
                            } else {
                                skipped.push(state);
                            }
                        }
                    }
                }
                let mut after = self.statement(then, taken, exits, abandoned);
                match otherwise {
                    Some(otherwise) => {
                        after.extend(self.statement(otherwise, skipped, exits, abandoned))
                    }
                    None => after.extend(skipped),
                }
                after
            }
        }
    }

    /// Whether a condition may be true and may be false on this path. Only a
    /// comparison of a name with a known value set against a literal, a
    /// negated name and a bare name are decided.
    fn decide(&self, (start, end): (usize, usize), state: &PathState) -> (bool, bool) {
        let texts = strip_parentheses(&self.texts[start..end]);
        let literal = |spelling: &[&str]| -> Option<i64> {
            match spelling {
                [digits] => digits.parse().ok(),
                ["-", digits] => digits.parse::<i64>().ok().map(|value| -value),
                _ => None,
            }
        };
        let compare = |name: &str, value: i64, equal: bool| match state.values.get(name) {
            Some(known) => {
                let may_equal = known.may_be(value);
                let must_equal = known.is_exactly(value);
                if equal {
                    (may_equal, !must_equal)
                } else {
                    (!must_equal, may_equal)
                }
            }
            None => (true, true),
        };
        match texts {
            [name, op @ ("==" | "!="), rest @ ..] if is_identifier(name) => {
                literal(rest).map_or((true, true), |value| compare(name, value, *op == "=="))
            }
            [first @ .., op @ ("==" | "!="), name] if is_identifier(name) && !first.is_empty() => {
                literal(first).map_or((true, true), |value| compare(name, value, *op == "=="))
            }
            ["!", name] if is_identifier(name) => compare(name, 0, true),
            [name] if is_identifier(name) => compare(name, 0, false),
            _ => (true, true),
        }
    }

    /// Evaluate the calls and writes of one expression, forking where a stored
    /// call result has declared exit values, and read what it returns.
    fn expression(
        &self,
        (start, end): (usize, usize),
        state: PathState,
    ) -> Vec<(PathState, Returned)> {
        let texts = &self.texts[start..end.min(self.texts.len())];
        let texts = texts.strip_suffix(&[";"]).unwrap_or(texts);
        // `NAME = …`: the destination whose value this expression decides.
        let (destination, value_start) = match texts {
            [name, "=", ..] if is_identifier(name) => (Some(*name), 2),
            // A declaration with an initialiser: `T … NAME = …`.
            _ => match texts.iter().position(|text| *text == "=") {
                Some(at)
                    if at >= 2
                        && is_identifier(texts[at - 1])
                        && texts[..at - 1]
                            .iter()
                            .all(|text| is_identifier(text) || *text == "*") =>
                {
                    (Some(texts[at - 1]), at + 1)
                }
                _ => (None, 0),
            },
        };
        let mut states = vec![state];
        // Card W45-SR5-SOUNDNESS (`COUNTED-USER-CONDITIONAL-OPERAND`): C may
        // skip a call or a counter write behind `?:`, `&&` or `||`, which this
        // pass does not fork on, so such an event undecides every count
        // rather than applying on every path.
        let conditional = conditional_positions(texts);
        // Calls and counter writes, innermost and leftmost first.
        let mut events = Vec::new();
        for index in 0..texts.len() {
            let write =
                self.unit
                    .direct_counter_write(texts, index, self.base_types, self.exit_formals);
            if write
                .as_ref()
                .is_some_and(|(write, _)| conditional[write.start])
                || (conditional[index]
                    && is_identifier(texts[index])
                    && texts.get(index + 1) == Some(&"(")
                    && !KEYWORDS.contains(&texts[index]))
            {
                events.push((index, Event::Opaque(CONDITIONAL_EVENT.into())));
            } else if let Some((write, record_match)) = write {
                events.push((write.end, Event::Write(write, record_match)));
            } else if let Some(reason) = opaque_callee(texts, index) {
                events.push((index, Event::Opaque(reason)));
            } else if is_identifier(texts[index])
                && texts.get(index + 1) == Some(&"(")
                && !KEYWORDS.contains(&texts[index])
                && let Some(close) = close_of(texts, index + 1)
            {
                events.push((
                    close,
                    Event::Call {
                        callee: index,
                        close,
                    },
                ));
            }
        }
        events.sort_by_key(|(order, _)| *order);
        let whole_call = |callee: usize, close: usize| {
            destination.is_some() && callee == value_start && close + 1 == texts.len()
        };
        for (_, event) in events {
            match event {
                Event::Write(write, record_match) => {
                    for state in &mut states {
                        if record_match != CounterRecordMatch::Matched {
                            state.undecide_all(&format!(
                                "a direct counter write `{}` with an unresolved record type",
                                write.spelling
                            ));
                            continue;
                        }
                        let effect = match write.reading {
                            Reading::Added => Some(UserEffect::Added),
                            Reading::Dropped => Some(UserEffect::Dropped),
                            Reading::Undecided => None,
                        };
                        match (effect, &write.base) {
                            (Some(effect), Some(base))
                                if self.stable.contains(base)
                                    && state.counts.contains_key(base) =>
                            {
                                state.apply(base, effect, self.line(start), "a counter write");
                            }
                            _ => state.undecide_all(&format!(
                                "a direct counter write `{}`",
                                write.spelling
                            )),
                        }
                    }
                }
                Event::Opaque(reason) => {
                    for state in &mut states {
                        state.undecide_all(&reason);
                    }
                }
                Event::Call { callee, close } => {
                    let name = texts[callee];
                    let arguments = split_arguments(&texts[callee + 2..close]);
                    states = self.call(
                        name,
                        &arguments,
                        whole_call(callee, close).then_some(destination).flatten(),
                        self.line(start + callee),
                        states,
                    );
                }
            }
        }
        // The destination's value, when it is not a forked call result.
        if let Some(destination) = destination {
            let value = &texts[value_start..];
            let is_call = value.first().is_some_and(|word| is_identifier(word))
                && value.get(1) == Some(&"(")
                && close_of(value, 1).is_some_and(|close| close + 1 == value.len());
            if !is_call {
                for state in &mut states {
                    match literal_of(value) {
                        Some(literal) => {
                            state.values.insert(
                                destination.to_owned(),
                                Value::OneOf(BTreeSet::from([literal])),
                            );
                        }
                        None => {
                            state.values.remove(destination);
                        }
                    }
                }
            }
        }
        // Any other write to a name forgets its value.
        for (index, text) in texts.iter().enumerate() {
            if matches!(*text, "++" | "--") {
                for neighbour in [index.checked_sub(1), Some(index + 1)]
                    .into_iter()
                    .flatten()
                {
                    if let Some(name) = texts.get(neighbour) {
                        for state in &mut states {
                            state.values.remove(*name);
                        }
                    }
                }
            } else if matches!(
                *text,
                "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="
            ) && let Some(name) = index.checked_sub(1).and_then(|at| texts.get(at))
            {
                for state in &mut states {
                    state.values.remove(*name);
                }
            }
        }
        // Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: parenthesised writes
        // (`(x) = v`, `(x)++`, `--(x)`, `(x) += 1`, `&(x)`) also forget `x`'s
        // cached value.
        let unfused = crate::lexical_nested_assignment::unfused(texts);
        for name in crate::lexical_nested_assignment::written_in_parentheses(&unfused) {
            for state in &mut states {
                state.values.remove(&name);
            }
        }
        let returned = |state: &PathState| -> Returned {
            if texts.is_empty() {
                return Returned::Void;
            }
            let value = strip_parentheses(texts);
            if let Some(literal) = literal_of(value) {
                return Returned::Value(Value::OneOf(BTreeSet::from([literal])));
            }
            if let [name] = value
                && let Some(known) = state.values.get(*name)
            {
                return Returned::Value(known.clone());
            }
            Returned::Undecided
        };
        states
            .into_iter()
            .map(|state| {
                let value = returned(&state);
                (state, value)
            })
            .collect()
    }

    /// Apply one call.
    fn call(
        &self,
        name: &str,
        arguments: &[&[&str]],
        destination: Option<&str>,
        line: usize,
        mut states: Vec<PathState>,
    ) -> Vec<PathState> {
        let contract: Option<&ResourceFunctionContract> = self.unit.contracts.contract(name);
        // A declared counter operation or exit clause whose body this unit
        // defines is applied only when it holds against that body.
        if contract.is_some_and(|contract| {
            !contract.counted_users.effects.is_empty() || !contract.counted_users.exits.is_empty()
        }) && self.unit.body(name).is_some()
            && let Err(reason) = self.unit.verify_declared(name)
        {
            for state in &mut states {
                state.undecide_all(&reason);
            }
            return states;
        }
        let attributed = |position: usize| -> Option<String> {
            match arguments.get(position).copied().unwrap_or(&[]) {
                [actual] if self.stable.contains(*actual) => Some((*actual).to_owned()),
                _ => None,
            }
        };
        if let Some(contract) = contract
            && !contract.counted_users.effects.is_empty()
        {
            for (&position, operation) in &contract.counted_users.effects {
                let what = format!("`{name}`");
                for state in &mut states {
                    match attributed(position) {
                        Some(formal) if state.counts.contains_key(&formal) => {
                            state.apply(&formal, operation.effect, line, &what);
                        }
                        _ => state.undecide_all(&format!(
                            "an unattributed counted-user operation by `{name}`"
                        )),
                    }
                }
            }
            return states;
        }
        if let Some(contract) = contract
            && !contract.counted_users.exits.is_empty()
        {
            return self.exit_call(
                name,
                &contract.counted_users.exits,
                destination,
                &attributed,
                states,
            );
        }
        if let CallEffect::Opaque(reason) = self.unit.call_effect(name, &mut BTreeSet::new()) {
            for state in &mut states {
                state.entry_frozen = true;
                state.undecide_all(&reason);
            }
        }
        if let Some(destination) = destination {
            for state in &mut states {
                state.values.remove(destination);
            }
        }
        states
    }

    /// A call whose declaration states exit clauses.
    fn exit_call(
        &self,
        name: &str,
        exits: &[UserExitClause],
        destination: Option<&str>,
        attributed: &dyn Fn(usize) -> Option<String>,
        states: Vec<PathState>,
    ) -> Vec<PathState> {
        let values = exits
            .iter()
            .map(|exit| exit.returned)
            .collect::<BTreeSet<_>>();
        let positions = exits
            .iter()
            .map(|exit| exit.parameter)
            .collect::<BTreeSet<_>>();
        // The `(delta, unchecked_drop)` of `position` for one returned value;
        // if multiple guarded clauses disagree for the same `(position, value)`
        // or no clause covers it, leave the count undecided (fail-closed).
        let clause_effect = |position: usize, returned: Option<i64>| -> Option<(i8, bool)> {
            let value = returned?;
            let matching = exits
                .iter()
                .filter(|exit| exit.parameter == position && exit.returned == value)
                .map(|exit| (exit.delta, exit.unchecked_drop))
                .collect::<BTreeSet<_>>();
            (matching.len() == 1).then(|| *matching.first().expect("one"))
        };
        let mut forked = Vec::new();
        for mut state in states {
            state.entry_frozen = true;
            // Without a stored result the value is never compared: one path,
            // decided only when every clause of a position agrees.
            let alternatives: Vec<Option<i64>> = if destination.is_some() {
                values.iter().copied().map(Some).chain([None]).collect()
            } else {
                vec![None]
            };
            for alternative in alternatives {
                let mut state = state.clone();
                for &position in &positions {
                    match attributed(position) {
                        Some(formal) if state.counts.contains_key(&formal) => {
                            let agreed = if alternative.is_none() && destination.is_none() {
                                let effects = exits
                                    .iter()
                                    .filter(|exit| exit.parameter == position)
                                    .map(|exit| (exit.delta, exit.unchecked_drop))
                                    .collect::<BTreeSet<_>>();
                                (effects.len() == 1).then(|| *effects.first().expect("one"))
                            } else {
                                clause_effect(position, alternative)
                            };
                            match agreed {
                                Some((step, unchecked_drop)) => {
                                    let effect = match step {
                                        1 => Some(UserEffect::Added),
                                        -1 => Some(UserEffect::Dropped),
                                        _ => None,
                                    };
                                    if let Some(effect) = effect {
                                        state.apply(&formal, effect, 0, &format!("`{name}`"));
                                        // A checked drop through an exit clause
                                        // states only the count; an unchecked
                                        // drop (`dropped_unchecked`) transfers
                                        // the release-check obligation to the
                                        // caller.
                                        if !unchecked_drop {
                                            state.pending.remove(&formal);
                                        }
                                    }
                                }
                                None => {
                                    if let Some(count) = state.counts.get_mut(&formal) {
                                        *count = Count::Undecided(format!(
                                            "`{name}` returned a value its exit clauses do not cover"
                                        ));
                                    }
                                }
                            }
                        }
                        Some(_) => {}
                        None => state.undecide_all(&format!(
                            "an unattributed counted-user operation by `{name}`"
                        )),
                    }
                }
                if let Some(destination) = destination {
                    let value = match alternative {
                        Some(value) => Value::OneOf(BTreeSet::from([value])),
                        None => Value::NoneOf(values.clone()),
                    };
                    state.values.insert(destination.to_owned(), value);
                }
                forked.push(state);
            }
        }
        forked
    }
}

/// One event of an expression, in evaluation order.
enum Event {
    Write(CounterWrite, CounterRecordMatch),
    Opaque(String),
    Call { callee: usize, close: usize },
}

fn strip_parentheses<'a>(texts: &'a [&'a str]) -> &'a [&'a str] {
    crate::composable_syntax::strip_outer_parens_in(
        texts,
        |tok| *tok,
        crate::composable_syntax::SyntaxBudget::default(),
    )
    .unwrap_or(texts)
}

fn literal_of(texts: &[&str]) -> Option<i64> {
    match strip_parentheses(texts) {
        [digits] if digits.bytes().all(|byte| byte.is_ascii_digit()) => digits.parse().ok(),
        ["-", digits] if digits.bytes().all(|byte| byte.is_ascii_digit()) => {
            digits.parse::<i64>().ok().map(|value| -value)
        }
        _ => None,
    }
}

fn member_comparison<'a>(texts: &'a [&'a str]) -> Option<(&'a str, i64, bool)> {
    let texts = strip_parentheses(texts);
    match texts {
        [base, "->" | ".", member, op @ ("==" | "!="), rest @ ..]
            if is_identifier(base) && is_identifier(member) =>
        {
            literal_of(rest).map(|value| (*member, value, *op == "=="))
        }
        [first @ .., op @ ("==" | "!="), base, "->" | ".", member]
            if !first.is_empty() && is_identifier(base) && is_identifier(member) =>
        {
            literal_of(first).map(|value| (*member, value, *op == "=="))
        }
        _ => None,
    }
}

fn refine_member_value(existing: Option<&Value>, k: i64, equal: bool) -> Option<Value> {
    if equal {
        if let Some(current) = existing
            && !current.may_be(k)
        {
            return None;
        }
        Some(Value::OneOf(BTreeSet::from([k])))
    } else {
        match existing {
            Some(current) if current.is_exactly(k) => None,
            Some(Value::OneOf(set)) => {
                let mut next = set.clone();
                next.remove(&k);
                (!next.is_empty()).then_some(Value::OneOf(next))
            }
            Some(Value::NoneOf(set)) => {
                let mut next = set.clone();
                next.insert(k);
                Some(Value::NoneOf(next))
            }
            None => Some(Value::NoneOf(BTreeSet::from([k]))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GuardMatch {
    Definitely,
    Impossible,
    Undecided,
}

fn guard_matches(guard: Option<&UserExitGuard>, members: &BTreeMap<String, Value>) -> GuardMatch {
    let Some(guard) = guard else {
        return GuardMatch::Definitely;
    };
    match members.get(&guard.member) {
        Some(value) if value.is_exactly(guard.value) => GuardMatch::Definitely,
        Some(value) if !value.may_be(guard.value) => GuardMatch::Impossible,
        _ => GuardMatch::Undecided,
    }
}

fn spell_exit(formal: &str, clause: &UserExitClause) -> String {
    let delta = match (clause.delta, clause.unchecked_drop) {
        (1, _) => "added",
        (-1, true) => "dropped_unchecked",
        (-1, false) => "dropped",
        _ => "restored",
    };
    match &clause.guard {
        Some(guard) => format!(
            "resource_user_exit({formal}, {}, {delta}, when({} == {}))",
            clause.returned, guard.member, guard.value
        ),
        None => format!("resource_user_exit({formal}, {}, {delta})", clause.returned),
    }
}

/// Compare every exit with the clauses and publish the verdicts.
#[allow(clippy::too_many_arguments)]
fn decide(
    function: &str,
    formals: &[Option<String>],
    tracked: &BTreeSet<String>,
    clauses: &qcore_schemas::contract::CountedUserClauses,
    exits: &[Exit],
    abandoned: Option<&str>,
    records: &mut Vec<ClauseRecord>,
    diagnostics: &mut Vec<LegacyDiagnostic>,
    function_line: usize,
) {
    let name_of = |position: usize| formals.get(position).cloned().flatten();
    let violation = |line: usize, description: String| LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::CountedUser { description },
    };
    let undecided = |line: usize, description: String| LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported {
            description: format!("counted users undecided: {description}"),
        },
    };
    // Declared operations of the function itself: its body is the operation.
    let mut declared_effects = BTreeMap::new();
    for (&position, operation) in &clauses.effects {
        if let Some(formal) = name_of(position) {
            declared_effects.insert(formal, operation.clone());
        }
    }
    for formal in tracked {
        let formal_exits = clauses
            .exits
            .iter()
            .filter(|clause| name_of(clause.parameter).as_deref() == Some(formal.as_str()))
            .collect::<Vec<_>>();
        if let Some(abandoned) = abandoned {
            let spelled = if let Some(operation) = declared_effects.get(formal) {
                vec![format!(
                    "{:?}({formal}, {})",
                    operation.effect, operation.counter
                )]
            } else if formal_exits.is_empty() {
                vec![format!(
                    "implicit: every exit restores the users of `{formal}`"
                )]
            } else {
                formal_exits
                    .iter()
                    .map(|clause| spell_exit(formal, clause))
                    .collect()
            };
            for clause in spelled {
                records.push(ClauseRecord {
                    clause,
                    verdict: ClauseVerdict::Undecided,
                    line: 0,
                    reason: abandoned.to_owned(),
                });
            }
            diagnostics.push(undecided(function_line, abandoned.to_owned()));
            continue;
        }
        if let Some(operation) = declared_effects.get(formal) {
            // The body of a declared operation is checked against it.
            let (expected, pending_expected) = match operation.effect {
                UserEffect::Added => (1, false),
                UserEffect::Dropped => (-1, true),
                UserEffect::DroppedChecked => (-1, false),
                UserEffect::ReleaseCheck => (0, false),
            };
            let mut verdict = ClauseVerdict::Held;
            let mut reason = String::new();
            let mut line = 0;
            for exit in exits {
                match exit.state.counts.get(formal) {
                    Some(Count::Known(found))
                        if *found == expected
                            && exit.state.pending.contains_key(formal) == pending_expected
                            && (expected != -1
                                || pending_expected
                                || exit.state.checked.contains(formal)) => {}
                    Some(Count::Known(found)) => {
                        verdict = ClauseVerdict::Refuted;
                        line = exit.line;
                        reason = format!("an exit adds {found} users of `{formal}`");
                        diagnostics.push(violation(exit.line, format!(
                            "the body contradicts its declared counted-user operation on `{formal}`: {reason}"
                        )));
                        break;
                    }
                    other => {
                        if verdict == ClauseVerdict::Held {
                            verdict = ClauseVerdict::Undecided;
                            reason = why_of(other);
                        }
                    }
                }
            }
            if verdict == ClauseVerdict::Undecided {
                diagnostics.push(undecided(
                    function_line,
                    format!("declared operation on `{formal}`: {reason}"),
                ));
            }
            records.push(ClauseRecord {
                clause: format!(
                    "resource_user_{}({formal}, {})",
                    match operation.effect {
                        UserEffect::Added => "added",
                        UserEffect::Dropped => "dropped",
                        UserEffect::DroppedChecked => "dropped_checked",
                        UserEffect::ReleaseCheck => "release_check",
                    },
                    operation.counter
                ),
                verdict,
                line,
                reason,
            });
            continue;
        }
        let covered = formal_exits
            .iter()
            .map(|clause| clause.returned)
            .collect::<BTreeSet<_>>();
        // Each exit clause.
        for clause in &formal_exits {
            let mut verdict = ClauseVerdict::Held;
            let mut reason = String::new();
            let mut line = 0;
            for exit in exits {
                let (ret_applies, ret_definitely) = match &exit.returned {
                    Returned::Void => (false, false),
                    Returned::Undecided => (true, false),
                    Returned::Value(value) => (
                        value.may_be(clause.returned),
                        value.is_exactly(clause.returned),
                    ),
                };
                if !ret_applies {
                    continue;
                }
                let guard_match = guard_matches(clause.guard.as_ref(), &exit.state.entry_members);
                if guard_match == GuardMatch::Impossible {
                    continue;
                }
                let definitely = ret_definitely && guard_match == GuardMatch::Definitely;
                match exit.state.counts.get(formal) {
                    Some(Count::Known(found)) if *found == i32::from(clause.delta) => {}
                    Some(Count::Known(found)) if definitely => {
                        verdict = ClauseVerdict::Refuted;
                        line = exit.line;
                        reason = format!(
                            "a path returning {} has added {found} users of `{formal}`",
                            clause.returned
                        );
                        break;
                    }
                    Some(Count::Known(found)) => {
                        if verdict == ClauseVerdict::Held {
                            verdict = ClauseVerdict::Undecided;
                            line = exit.line;
                            reason = if guard_match == GuardMatch::Undecided {
                                format!(
                                    "an exit whose entry-state guard is not decided has added {found} users of `{formal}`"
                                )
                            } else {
                                format!(
                                    "an exit whose value is not decided has added {found} users of `{formal}`"
                                )
                            };
                        }
                    }
                    other => {
                        if verdict == ClauseVerdict::Held {
                            verdict = ClauseVerdict::Undecided;
                            line = exit.line;
                            reason = why_of(other);
                        }
                    }
                }
            }
            let spelled = spell_exit(formal, clause);
            match verdict {
                ClauseVerdict::Refuted => {
                    diagnostics.push(violation(line, format!("`{spelled}` is refuted: {reason}")))
                }
                ClauseVerdict::Undecided => {
                    diagnostics.push(undecided(line, format!("`{spelled}`: {reason}")))
                }
                ClauseVerdict::Held => {}
            }
            records.push(ClauseRecord {
                clause: spelled,
                verdict,
                line,
                reason,
            });
        }
        // Exits no clause covers must restore the count, and no exit may
        // leave an unchecked drop behind unless discharged by a matching
        // `dropped_unchecked` exit clause (which transfers the obligation to
        // callers).
        let mut verdict = ClauseVerdict::Held;
        let mut reason = String::new();
        let mut line = 0;
        for exit in exits {
            if let Some(drop_line) = exit.state.pending.get(formal)
                && let Some(Count::Known(found)) = exit.state.counts.get(formal)
            {
                let discharged_by_clause = formal_exits.iter().any(|clause| {
                    clause.unchecked_drop
                        && *found == i32::from(clause.delta)
                        && matches!(
                            &exit.returned,
                            Returned::Value(value) if value.is_exactly(clause.returned)
                        )
                        && guard_matches(clause.guard.as_ref(), &exit.state.entry_members)
                            == GuardMatch::Definitely
                });
                if !discharged_by_clause {
                    verdict = ClauseVerdict::Refuted;
                    line = exit.line;
                    reason = format!(
                        "a user of `{formal}` dropped without a release check (line {drop_line}) reaches this exit with none re-added"
                    );
                    diagnostics.push(violation(exit.line, reason.clone()));
                    break;
                }
            }
            let uncovered = match &exit.returned {
                Returned::Void => true,
                Returned::Undecided => covered.is_empty(),
                Returned::Value(value) => !formal_exits.iter().any(|clause| {
                    value.may_be(clause.returned)
                        && guard_matches(clause.guard.as_ref(), &exit.state.entry_members)
                            != GuardMatch::Impossible
                }),
            };
            if !uncovered {
                continue;
            }
            match exit.state.counts.get(formal) {
                Some(Count::Known(0)) => {}
                Some(Count::Known(found)) => {
                    verdict = ClauseVerdict::Refuted;
                    line = exit.line;
                    reason =
                        format!("an exit no clause covers has added {found} users of `{formal}`");
                    diagnostics.push(violation(exit.line, reason.clone()));
                    break;
                }
                other => {
                    if verdict == ClauseVerdict::Held {
                        verdict = ClauseVerdict::Undecided;
                        line = exit.line;
                        reason = why_of(other);
                        diagnostics.push(undecided(
                            exit.line,
                            format!("an exit no clause covers, for `{formal}`: {reason}"),
                        ));
                    }
                }
            }
        }
        records.push(ClauseRecord {
            clause: format!("implicit: every uncovered exit restores the users of `{formal}`"),
            verdict,
            line,
            reason,
        });
    }
}

fn why_of(count: Option<&Count>) -> String {
    match count {
        Some(Count::Undecided(reason)) => reason.clone(),
        Some(Count::Known(_)) => String::new(),
        None => "the count is not tracked".into(),
    }
}

/// Detect open-coded zero checks on a declared counter member inside an `if`
/// condition (e.g. `buffer->users == 0`, `buffer->users <= 0`, `0 == buffer->users`),
/// returning `(formal, counter)` pairs. Used to transition a pending drop to
/// `Count::Undecided` (`Unknown`, never `Safe`) rather than accusing an
/// unchecked-drop `Unsafe` violation when the body performs its own release check.
fn open_coded_zero_checks<'a>(
    texts: &[&'a str],
    counters: &BTreeSet<String>,
) -> Vec<(&'a str, &'a str)> {
    let mut found = Vec::new();
    for i in 0..texts.len() {
        if i + 4 < texts.len()
            && is_identifier(texts[i])
            && texts[i + 1] == "->"
            && counters.contains(texts[i + 2])
            && matches!(texts[i + 3], "==" | "<=")
            && texts[i + 4] == "0"
        {
            found.push((texts[i], texts[i + 2]));
        } else if i + 4 < texts.len()
            && texts[i] == "0"
            && matches!(texts[i + 1], "==" | ">=")
            && is_identifier(texts[i + 2])
            && texts[i + 3] == "->"
            && counters.contains(texts[i + 4])
        {
            found.push((texts[i + 2], texts[i + 4]));
        }
    }
    // Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE: a drop spelled
    // `(t)->users--` is read now, so its open-coded check must be too.
    for check in zero_comparisons(texts, &|member| counters.contains(member)) {
        if !found.contains(&check) {
            found.push(check);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(source: &str) -> Vec<&str> {
        source.split_whitespace().collect()
    }

    #[test]
    fn counter_writes_are_read_in_both_positions() {
        let counters = BTreeSet::from(["users".to_owned()]);
        let texts = words("t -> users ++ ; -- t -> users ; t -> users = 0 ; t -> other ++");
        let write = counter_write(&texts, 3, &counters).unwrap();
        assert_eq!(
            (write.base.as_deref(), write.reading, write.spelling),
            (Some("t"), Reading::Added, "t -> users ++".to_owned())
        );
        let write = counter_write(&texts, 5, &counters).unwrap();
        assert_eq!(
            (write.base.as_deref(), write.reading),
            (Some("t"), Reading::Dropped)
        );
        let write = counter_write(&texts, 13, &counters).unwrap();
        assert_eq!(write.reading, Reading::Undecided);
        assert!(counter_write(&texts, 19, &counters).is_none());
    }

    /// Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: parenthesised counter
    /// writes are caught while plain reads return `None`.
    #[test]
    fn counter_writes_catch_parenthesised_forms_and_ignore_plain_reads() {
        let counters = BTreeSet::from(["users".to_owned()]);
        for (source, op_index, expected) in [
            ("( t -> users ) = 0 ;", 5, Reading::Undecided),
            ("( ( t -> users ) ) = 0 ;", 7, Reading::Undecided),
            ("( t -> users ) ++ ;", 5, Reading::Added),
            ("++ ( t -> users ) ;", 0, Reading::Added),
            ("( t -> users ) += 1 ;", 5, Reading::Undecided),
            ("( t -> users ) <<= 1 ;", 5, Reading::Undecided),
        ] {
            let texts = words(source);
            let write = counter_write(&texts, op_index, &counters)
                .unwrap_or_else(|| panic!("expected write in `{source}`"));
            assert_eq!(write.reading, expected, "{source}");
        }
        for plain in [
            "x = ( t -> users ) ;",
            "if ( t -> users ) ++ x ;",
            "if ( ( t -> users ) >= 1 ) x = 1 ;",
        ] {
            let texts = words(plain);
            assert!(
                (0..texts.len()).all(|at| counter_write(&texts, at, &counters).is_none()),
                "{plain}"
            );
        }
    }

    /// Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: parenthesised and
    /// compound writes to a tracked local forget its cached constant value,
    /// while plain reads keep it.
    #[test]
    fn expression_forgets_cached_value_on_parenthesised_and_compound_writes() {
        let contracts = ResourceContracts::default();
        let make_eval = |body_src: &str| {
            let source = format!("int f(void) {{ {body_src} }}");
            let tokens = super::super::tokenize(&source);
            (source, tokens)
        };
        let eval_after = |stmt: &str| -> Option<Value> {
            let (_, tokens) = make_eval(stmt);
            let unit = Unit {
                tokens: &tokens,
                contracts: &contracts,
                counters: BTreeSet::new(),
                typedefs: BTreeMap::new(),
                counter_records: BTreeMap::new(),
                premises: literal_premise::LiteralPremises::default(),
                derived: std::cell::RefCell::new(BTreeMap::new()),
                verified: std::cell::RefCell::new(BTreeMap::new()),
                consulted: std::cell::RefCell::new(BTreeMap::new()),
                unnamed: std::cell::RefCell::new(BTreeMap::new()),
            };
            let body = unit.body("f").unwrap();
            let (owned, origins) = unit.fused(body);
            let texts = owned.iter().map(String::as_str).collect::<Vec<_>>();
            let inner = (0, texts.len());
            let stable = BTreeSet::new();
            let base_types = BaseRecordTypes::default();
            let exit_formals = BTreeSet::new();
            let walker = Walker {
                unit: &unit,
                offset: body.0,
                origins: &origins,
                texts: &texts,
                stable: &stable,
                base_types: &base_types,
                exit_formals: &exit_formals,
            };
            let mut state = PathState {
                counts: BTreeMap::new(),
                pending: BTreeMap::new(),
                checked: BTreeSet::new(),
                values: BTreeMap::from([("rc".to_owned(), Value::OneOf(BTreeSet::from([0])))]),
                entry_members: BTreeMap::new(),
                entry_frozen: false,
            };
            let outcomes = walker.expression(inner, state);
            state = outcomes.into_iter().next().unwrap().0;
            state.values.get("rc").cloned()
        };
        for write in [
            "(rc) = 1;",
            "(rc)++;",
            "--(rc);",
            "(rc) += 1;",
            "(rc) <<= 1;",
            "rc += 1;",
            "rc <<= 1;",
        ] {
            assert!(
                eval_after(write).is_none(),
                "expected `{write}` to forget cached value of `rc`"
            );
        }
        for plain in ["if (rc) ++other;", "other = (rc) + 1;"] {
            assert!(
                eval_after(plain).is_some(),
                "expected plain read `{plain}` to preserve cached value of `rc`"
            );
        }
    }

    #[test]
    fn a_cast_is_not_an_opaque_callee() {
        let texts = words("( struct t * ) ( p )");
        assert!(opaque_callee(&texts, 4).is_none());
        let texts = words("( f ? g : h ) ( p )");
        assert!(opaque_callee(&texts, 6).is_some());
        // Card W45-SR5-SOUNDNESS: this pin read `f(a)(b)` as a named call,
        // against constraint 10c's rule 2; the call of `f`'s result is opaque.
        let texts = words("f ( a ) ( b )");
        assert!(opaque_callee(&texts, 3).is_some());
    }

    #[test]
    fn statements_parse_into_branches_and_exits() {
        let texts = words("f ( t ) ; if ( r == - 1 ) { return - 1 ; } else return 0 ;");
        let statements = parse_block(&texts, 0, texts.len());
        assert_eq!(statements.len(), 2);
        assert!(matches!(
            statements[1],
            Stmt::If {
                otherwise: Some(_),
                ..
            }
        ));
        // Card CG27: a loop whose extent is read is a `Loop` for the walker
        // to summarize or refuse; an unreadable one keeps the refusal.
        let texts = words("do { f ( t ) ; } while ( 0 ) ; for ( ; ; ) ;");
        let statements = parse_block(&texts, 0, texts.len());
        assert!(matches!(statements[0], Stmt::Block(_)));
        assert!(matches!(statements[1], Stmt::Loop((13, 19))));
        let texts = words("while ( x ) { f ( t ) ;");
        let statements = parse_block(&texts, 0, texts.len());
        assert!(matches!(statements[0], Stmt::Unsupported(_)));
    }

    #[test]
    fn literal_values_are_read_through_parentheses() {
        assert_eq!(literal_of(&words("( - 1 )")), Some(-1));
        assert_eq!(literal_of(&words("0")), Some(0));
        assert_eq!(literal_of(&words("x")), None);
    }

    #[test]
    fn open_coded_zero_check_detects_counter_release_guard() {
        let counters = BTreeSet::from(["users".to_owned()]);
        assert_eq!(
            open_coded_zero_checks(
                &words("buffer -> users == 0 && buffer -> pending_free == 1"),
                &counters
            ),
            vec![("buffer", "users")]
        );
        assert_eq!(
            open_coded_zero_checks(&words("0 == buffer -> users"), &counters),
            vec![("buffer", "users")]
        );
        assert_eq!(
            open_coded_zero_checks(&words("( buffer ) -> users <= 0"), &counters),
            vec![("buffer", "users")]
        );
        assert!(open_coded_zero_checks(&words("buffer -> users > 0"), &counters).is_empty());
    }

    /// Card W47-COUNTED-USER-MEMBER-NAME-MATCH: record-type-keyed counter
    /// matching distinguishes matching, distinct, and unresolved record types.
    #[test]
    fn record_type_keyed_counter_matching() {
        let source = "\
            typedef struct flb_task flb_task_t;\n\
            void flb_task_users_inc(struct flb_task *task);\n\
            void drop_task(struct flb_task *task) { task->users--; }\n\
            void drop_budget(struct flb_tail_file_budget *budget) { budget->users--; }\n\
            void drop_void(void *p) { p->users--; }\n\
            void drop_typedef(flb_task_t *task) { task->users--; }\n";
        let tokens = super::super::tokenize(source);
        let typedefs = collect_typedef_records(&tokens);
        assert_eq!(
            typedefs.get("flb_task_t").and_then(Clone::clone).as_deref(),
            Some("struct flb_task")
        );
        assert_eq!(
            declared_parameter_record_type(&tokens, "flb_task_users_inc", 0, &typedefs),
            Some(Some("struct flb_task".to_owned()))
        );
        assert_eq!(
            parse_pointee_record_from_clang_type("const struct flb_task *"),
            Some("struct flb_task".to_owned())
        );
        assert_eq!(parse_pointee_record_from_clang_type("void *"), None);

        let contracts = ResourceContracts::default();
        let unit = Unit {
            tokens: &tokens,
            contracts: &contracts,
            counters: BTreeSet::from(["users".to_owned()]),
            typedefs,
            counter_records: BTreeMap::from([(
                "users".to_owned(),
                Some(BTreeSet::from(["struct flb_task".to_owned()])),
            )]),
            premises: literal_premise::LiteralPremises::default(),
            derived: std::cell::RefCell::new(BTreeMap::new()),
            verified: std::cell::RefCell::new(BTreeMap::new()),
            consulted: std::cell::RefCell::new(BTreeMap::new()),
            unnamed: std::cell::RefCell::new(BTreeMap::new()),
        };

        let task_types = unit.base_record_types("drop_task");
        assert_eq!(
            unit.match_counter_record(&task_types, "users", Some("task")),
            CounterRecordMatch::Matched
        );
        let typedef_types = unit.base_record_types("drop_typedef");
        assert_eq!(
            unit.match_counter_record(&typedef_types, "users", Some("task")),
            CounterRecordMatch::Matched
        );
        let budget_types = unit.base_record_types("drop_budget");
        assert_eq!(
            unit.match_counter_record(&budget_types, "users", Some("budget")),
            CounterRecordMatch::Distinct
        );
        let void_types = unit.base_record_types("drop_void");
        assert_eq!(
            unit.match_counter_record(&void_types, "users", Some("p")),
            CounterRecordMatch::Unresolved
        );
        assert_eq!(
            unit.match_counter_record(&task_types, "users", None),
            CounterRecordMatch::Unresolved
        );
    }
}
