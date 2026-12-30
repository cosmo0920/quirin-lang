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

//! Card GATEWAY-ANALYSIS-PATH-OPTIMIZATION: the CFG builder: parsed
//! statements compiled to `LegacyCfg` nodes, with each condition's compile
//! precedence (ROUTE-MAP section 3).
//!
//! Moved verbatim from `legacy_c.rs` (only visibility widened to
//! `pub(super)` where the parent or a sibling module reads an item).

use super::*;

pub(super) struct CfgBuilder {
    pub(super) nodes: Vec<LegacyCfgNode>,
    pub(super) labels: BTreeMap<String, LegacyNodeId>,
    pub(super) pending_gotos: Vec<(LegacyNodeId, String, LegacyNodeId)>,
    pub(super) break_targets: Vec<LegacyNodeId>,
    pub(super) continue_targets: Vec<LegacyNodeId>,
    pub(super) switch_cases: Vec<SwitchTargets>,
    /// Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c): the branch nodes whose
    /// condition is a declared cell protocol's guard test.
    pub(super) cell_tests: BTreeMap<LegacyNodeId, descriptor_cells_route::ProtocolStep>,
    /// Card CB-2 (rule 11qc): the branch node of each `if` whose condition
    /// the parser read as a pure conjunction, keyed by its `if` token.
    pub(super) guard_nodes: BTreeMap<usize, correlated_guard_route::GuardNode>,
    /// Card CB-5 (rule 5h): the scalar observations' decision nodes.
    pub(super) scalar_observations:
        BTreeMap<LegacyNodeId, crate::scalar_accessor_condition::Observation>,
    /// Card **MAY-ALIAS-ONE-LINE-PLACEMENT**: byte offset of the statement
    /// currently being compiled, attached to every node pushed for it.
    pub(super) current_offset: Option<usize>,
}

#[derive(Default)]
pub(super) struct SwitchTargets {
    pub(super) entries: Vec<LegacyNodeId>,
    pub(super) has_default: bool,
}

impl CfgBuilder {
    /// The CFG, and the branch node of every guarded test (card CB-2, rule
    /// 11qc).
    pub(super) fn build(
        function: &str,
        statements: &[Statement],
        publications: PublicationFacts,
    ) -> (
        LegacyCfg,
        BTreeMap<usize, correlated_guard_route::GuardNode>,
    ) {
        let mut builder = Self {
            nodes: Vec::new(),
            labels: BTreeMap::new(),
            pending_gotos: Vec::new(),
            break_targets: Vec::new(),
            continue_targets: Vec::new(),
            switch_cases: Vec::new(),
            cell_tests: BTreeMap::new(),
            guard_nodes: BTreeMap::new(),
            scalar_observations: BTreeMap::new(),
            current_offset: None,
        };
        let exit = builder.push(LegacyInstruction::NoOp, Vec::new(), 0, true);
        let entry = builder.compile_sequence(statements, exit);
        for (node, label, fallback) in std::mem::take(&mut builder.pending_gotos) {
            if let Some(target) = builder.labels.get(&label).copied() {
                builder.nodes[node].successors = vec![target];
            } else {
                builder.nodes[node].instruction = LegacyInstruction::Unknown {
                    description: format!("goto to unresolved label `{label}`"),
                    writes: RefusedWrites::Unbounded,
                };
                builder.nodes[node].successors = vec![fallback];
            }
        }
        let cfg = LegacyCfg {
            function: function.to_owned(),
            entry,
            nodes: builder.nodes,
            publications,
            conditional_names: BTreeSet::new(),
            tie_names: BTreeSet::new(),
            traversal: TraversalNames::default(),
            cell_tests: builder.cell_tests,
            cell_frames: Default::default(),
            unread_cell_writes: Default::default(),
            new_record_guards: Default::default(),
            thread_local_reads: Default::default(),
            owned_unless: Default::default(),
            bound_untracked_roots: Default::default(),
            correlated_guards: Default::default(),
            untracked_member_stores: Default::default(),
            scalar_observations: builder.scalar_observations,
            pass_guarded_sites: Default::default(),
            nonzero_scalar_writes: Default::default(),
            scalar_eq_one_branches: Default::default(),
        };
        (cfg, builder.guard_nodes)
    }

    pub(super) fn compile_sequence(
        &mut self,
        statements: &[Statement],
        continuation: LegacyNodeId,
    ) -> LegacyNodeId {
        statements
            .iter()
            .rev()
            .fold(continuation, |next, statement| {
                self.compile(statement, next)
            })
    }

    /// Card **FQ-55** (TOKEN-ROUTE-ELSE-IF-RECURSION-STACK): an `if` and
    /// every `if` that is the one statement of its predecessor's else-body,
    /// compiled in a loop.
    ///
    /// The recursion this replaces compiled arm `k`'s then-body, then its
    /// else-body (which is arm `k + 1`, in full), then arm `k`'s own nodes.
    /// So the nodes are pushed in this order: every arm's then-body in chain
    /// order, the last arm's else-body, then each arm's own nodes from the
    /// last arm back to the first, each branching to its then-entry and to
    /// the entry of the arm after it. The loop pushes them in that order,
    /// so every node keeps its index and its successors.
    #[inline(never)]
    fn compile_if_chain(
        &mut self,
        statement: &Statement,
        continuation: LegacyNodeId,
    ) -> LegacyNodeId {
        #[cfg(test)]
        if if_chain_reference::recursive() {
            return self.compile_if_recursively(statement, continuation);
        }
        let mut arms: Vec<(Option<usize>, &Statement)> = vec![(self.current_offset, statement)];
        let mut tail: &[Statement] = &[];
        while let Some((_, Statement::If { else_body, .. })) = arms.last() {
            match else_body.as_slice() {
                [next @ Statement::If { .. }] => arms.push((None, next)),
                [Statement::Located { offset, inner }]
                    if matches!(inner.as_ref(), Statement::If { .. }) =>
                {
                    arms.push((Some(*offset), inner.as_ref()))
                }
                other => {
                    tail = other;
                    break;
                }
            }
        }
        let then_entries = arms
            .iter()
            .map(|(_, arm)| match arm {
                Statement::If { then_body, .. } => self.compile_sequence(then_body, continuation),
                _ => unreachable!("every arm is an `if` statement"),
            })
            .collect::<Vec<_>>();
        let mut entry = self.compile_sequence(tail, continuation);
        for ((arm_offset, arm), then_entry) in arms.iter().zip(then_entries).rev() {
            let previous = self.current_offset;
            self.current_offset = *arm_offset;
            entry = self.compile_if_node(arm, then_entry, entry);
            self.current_offset = previous;
        }
        entry
    }

    /// The recursive compilation this card replaced (the differential test's
    /// reference only).
    #[cfg(test)]
    #[inline(never)]
    fn compile_if_recursively(
        &mut self,
        statement: &Statement,
        continuation: LegacyNodeId,
    ) -> LegacyNodeId {
        let Statement::If {
            then_body,
            else_body,
            ..
        } = statement
        else {
            unreachable!("compile_if_recursively is handed an `if` statement")
        };
        let then_entry = self.compile_sequence(then_body, continuation);
        let else_entry = self.compile_sequence(else_body, continuation);
        self.compile_if_node(statement, then_entry, else_entry)
    }

    /// One `if` statement's own nodes, given its two compiled bodies' entries
    /// (card FQ-55: moved unchanged from [`Self::compile`]).
    #[inline(never)]
    fn compile_if_node(
        &mut self,
        statement: &Statement,
        then_entry: LegacyNodeId,
        else_entry: LegacyNodeId,
    ) -> LegacyNodeId {
        let Statement::If {
            line,
            writes,
            condition_supported,
            condition_call,
            condition_access,
            null_condition,
            distinct_condition,
            element_condition,
            condition_plan,
            cell_test,
            correlation,
            then_body: _,
            else_body: _,
        } = statement
        else {
            unreachable!("compile_if_node is handed an `if` statement")
        };
        // Card W44-BRANCH-CONDITION-CALLS: present only where the arm
        // below would have pushed the refusal.
        if let Some(plan) = condition_plan {
            // The plan's nodes are pushed in order from here.
            let first = self.nodes.len();
            let entry = self.compile_planned_if(plan, *line, then_entry, else_entry);
            // Cards CB2-PLANNED-GUARD-NODES & CB2-PLANNED-NEGATED-DECIDER
            // (rule 11qc amended): a pure conjunction lowered through a plan
            // is a guard on the node whose unique true-exit edge (edge 0 or
            // edge 1) pairs with the false exit on its other edge; any other
            // plan declines.
            if let Some(span) = correlation
                && condition_call.is_none()
                && let Some(guard) = correlated_guard_route::planned_guard(plan, first)
            {
                self.guard_nodes.insert(span.key, guard);
            }
            // Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c): a guard
            // test is read on the plan's one node that branches to
            // both exits (none when there is not exactly one).
            if let Some(step) = cell_test {
                use condition_desugar::Target;
                let deciding = plan
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| {
                        node.successors
                            .iter()
                            .any(|t| matches!(t, Target::True | Target::False))
                    })
                    .collect::<Vec<_>>();
                if let [(index, node)] = deciding.as_slice() {
                    match node.successors.as_slice() {
                        [Target::True, Target::False] => {
                            self.cell_tests.insert(first + index, (**step).clone());
                        }
                        [Target::False, Target::True] => {
                            self.cell_tests.insert(first + index, step.flipped());
                        }
                        _ => {}
                    }
                }
            }
            return entry;
        }
        let instruction = if let Some((base, index, true_is_null)) = element_condition {
            // W43-INDEXED-RESOURCE-COLLECTIONS: the condition was
            // refused (see its parse), so the fallback is exactly the
            // refusal the arm below would have pushed.
            LegacyInstruction::BranchOnElementNull {
                base: base.clone(),
                index: index.clone(),
                true_is_null: *true_is_null,
                fallback: Box::new(LegacyInstruction::Unknown {
                    description: "unmodeled call, aggregate or indirect access in branch condition"
                        .to_owned(),
                    writes: writes.clone(),
                }),
            }
        } else if let Some(condition) = null_condition {
            condition.branch()
        } else if let Some(condition) = distinct_condition {
            // C02-P-ALIAS. A supported neutral condition would have
            // become `NoOp`; this carries the same absence of custody
            // effect and additionally lets the distinct edge discharge
            // one may-alias obligation.
            LegacyInstruction::BranchOnDistinct {
                left: condition.left.clone(),
                right: condition.right.clone(),
                true_is_distinct: condition.true_is_distinct,
            }
        } else if *condition_supported || condition_call.is_some() {
            LegacyInstruction::NoOp
        } else if let Some(access) = condition_access {
            // Card W43-INDEX-TRAVERSAL: the typed read, with each
            // base's dereference obligation at the branch.
            (**access).clone()
        } else {
            LegacyInstruction::Unknown {
                description: "unmodeled call, aggregate or indirect access in branch condition"
                    .to_owned(),
                writes: writes.clone(),
            }
        };
        let branch = self.push(instruction, vec![then_entry, else_entry], *line, false);
        // Card CB-2 (rule 11qc): the branch node of a pure
        // conjunction, which carries no condition call.
        if let Some(span) = correlation
            && condition_call.is_none()
        {
            self.guard_nodes
                .insert(span.key, correlated_guard_route::GuardNode::branch(branch));
        }
        // Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c): the branch's
        // edges read the protocol test; its instruction is unchanged.
        if let Some(step) = cell_test {
            self.cell_tests.insert(branch, (**step).clone());
        }
        condition_call.as_ref().map_or(branch, |call| {
            self.push((**call).clone(), vec![branch], *line, false)
        })
    }

    pub(super) fn compile(
        &mut self,
        statement: &Statement,
        continuation: LegacyNodeId,
    ) -> LegacyNodeId {
        match statement {
            Statement::Located { offset, inner } => {
                let previous = self.current_offset;
                self.current_offset = Some(*offset);
                let entry = self.compile(inner, continuation);
                self.current_offset = previous;
                entry
            }
            Statement::Instruction(instruction, line) => {
                self.push(instruction.clone(), vec![continuation], *line, false)
            }
            // Card CG21-CALL-EXITS-AND-BOUNDARIES (rule 11o).
            Statement::PathEnd(instruction, line) => {
                self.push(instruction.clone(), Vec::new(), *line, false)
            }
            Statement::Block(statements) => self.compile_sequence(statements, continuation),
            Statement::Return {
                line,
                writes,
                expression_supported,
                returned_place,
                returned_evaluation,
                returned_evaluation_escapes,
                returns_null_constant,
            } => {
                // Card C-GATEWAY-RETURN-CALL-W4. `return f(args);` becomes the
                // two nodes `PLACE = f(args);` and `return PLACE;` — the same C,
                // and the pair the analyzer has decided since Cycle 9. The call
                // node is an ordinary interior node; the exit is an ordinary
                // `EscapeIfOwned`, so `observe_exit` needs no arm for a call
                // result.
                if let Some(call) = returned_evaluation {
                    if matches!(
                        **call,
                        LegacyInstruction::ExactFormalReturn { .. }
                            | LegacyInstruction::DerivedMemberReturn { .. }
                            | LegacyInstruction::OffsetReturn { .. }
                    ) {
                        return self.push((**call).clone(), Vec::new(), *line, true);
                    }
                    let exit_instruction = if *returned_evaluation_escapes {
                        LegacyInstruction::EscapeIfOwned {
                            source: return_call::RETURN_RESULT_PLACE.to_owned(),
                        }
                    } else {
                        LegacyInstruction::NoOp
                    };
                    let exit = self.push(exit_instruction, Vec::new(), *line, true);
                    return self.push((**call).clone(), vec![exit], *line, false);
                }
                let instruction = if !*expression_supported {
                    LegacyInstruction::Unknown {
                        description: super::RETURN_EXPRESSION_REFUSAL.to_owned(),
                        writes: writes.clone(),
                    }
                } else if let Some(source) = returned_place {
                    LegacyInstruction::EscapeIfOwned {
                        source: source.clone(),
                    }
                } else if *returns_null_constant {
                    // Card W43-RESULT-ALIAS-RETURNED. The place can never be
                    // bound, so the transfer is the `NoOp` it replaces; only
                    // `observe_exit` reads the name.
                    LegacyInstruction::EscapeIfOwned {
                        source: return_call::NULL_RETURN_PLACE.to_owned(),
                    }
                } else {
                    LegacyInstruction::NoOp
                };
                self.push(instruction, Vec::new(), *line, true)
            }
            // Card FQ-55 (TOKEN-ROUTE-ELSE-IF-RECURSION-STACK).
            Statement::If { .. } => self.compile_if_chain(statement, continuation),
            Statement::While {
                line,
                writes,
                condition_supported,
                condition_call,
                condition_access,
                null_condition,
                condition_plan,
                body,
            } => {
                // Card W44-BRANCH-CONDITION-CALLS.
                if let Some(plan) = condition_plan {
                    let plan_start = self.nodes.len();
                    let entry = self.compile_planned_while(plan, *line, body, continuation);
                    super::bare_connective_null_leaf_route::mark_indirect_loop_exit_edges(
                        plan,
                        &mut self.nodes,
                        plan_start,
                    );
                    return entry;
                }
                let instruction = if let Some(condition) = null_condition {
                    condition.branch()
                } else if let Some(call) = condition_call {
                    (**call).clone()
                } else if *condition_supported {
                    LegacyInstruction::NoOp
                } else if let Some(access) = condition_access {
                    (**access).clone()
                } else {
                    LegacyInstruction::Unknown {
                        description:
                            "unmodeled call, aggregate or indirect access in loop condition"
                                .to_owned(),
                        writes: writes.clone(),
                    }
                };
                let header = self.push(instruction, Vec::new(), *line, false);
                self.break_targets.push(continuation);
                self.continue_targets.push(header);
                let body_entry = self.compile_sequence(body, header);
                self.continue_targets.pop();
                self.break_targets.pop();
                self.nodes[header].successors = vec![body_entry, continuation];
                // SCALAR-ROUTE-EXIT-EDGE: index 1 is the successor that leaves
                // the loop.
                self.nodes[header].loop_exit_edge = Some(1);
                header
            }
            Statement::For {
                line,
                counted,
                first_iteration_guaranteed,
                writes,
                init,
                condition_always_true,
                condition_supported,
                condition_call,
                condition_access,
                null_condition,
                condition_plan,
                increment,
                list_step,
                init_rest,
                increment_rest,
                body,
            } => {
                // Card W44-BRANCH-CONDITION-CALLS. A counted loop requires a
                // supported condition, so it never carries a plan. Card
                // W45-FB-BACKLOG-CUSTODY: neither does a list iteration, whose
                // condition is supported, so a plan never has a `list_step`.
                debug_assert!(condition_plan.is_none() || list_step.is_none());
                // Card FQ-20: a counted loop never has a comma clause.
                debug_assert!(
                    counted.is_none() || (init_rest.is_empty() && increment_rest.is_empty())
                );
                if let Some(plan) = condition_plan {
                    let plan_start = self.nodes.len();
                    let entry = self.compile_planned_for(
                        plan,
                        *line,
                        (init.as_deref(), init_rest),
                        (increment.as_deref(), increment_rest),
                        body,
                        continuation,
                    );
                    super::bare_connective_null_leaf_route::mark_indirect_loop_exit_edges(
                        plan,
                        &mut self.nodes,
                        plan_start,
                    );
                    return entry;
                }
                let instruction = condition_call.as_ref().map_or_else(
                    || {
                        branch_instruction(
                            *condition_supported,
                            null_condition,
                            condition_access.as_deref(),
                            writes,
                            "unmodeled call, aggregate or indirect access in for-loop condition",
                        )
                    },
                    |call| (**call).clone(),
                );
                // W43-INDEXED-RESOURCE-COLLECTIONS: a recognised counted loop's
                // header and step replace exactly a `NoOp` and a forget of the
                // index (see `counted_loop`), with the same effect on every map
                // but the collections.
                let instruction = match counted {
                    Some((index, bound)) => LegacyInstruction::CountedLoopHeader {
                        index: index.clone(),
                        bound: bound.clone(),
                    },
                    None => instruction,
                };
                let header = self.push(instruction.clone(), Vec::new(), *line, false);
                // Card W45-FB-BACKLOG-CUSTODY: the second increment node, when
                // there is one, leads to the header; the first leads to it.
                let step_target = list_step.as_ref().map_or(header, |clause| {
                    let (instruction, line) = clause.as_ref();
                    self.push(instruction.clone(), vec![header], *line, false)
                });
                let increment_entry = increment.as_ref().map_or(step_target, |clause| {
                    let (instruction, line) = clause.as_ref();
                    let instruction = match counted {
                        Some((index, _)) => LegacyInstruction::CountedLoopStep {
                            index: index.clone(),
                        },
                        None => instruction.clone(),
                    };
                    let rest_entry = self.push_clause_rest(increment_rest, *line, step_target);
                    self.push(instruction, vec![rest_entry], *line, false)
                });
                self.break_targets.push(continuation);
                self.continue_targets.push(increment_entry);
                let body_entry = self.compile_sequence(body, increment_entry);
                self.continue_targets.pop();
                self.break_targets.pop();
                self.nodes[header].successors = if *condition_always_true {
                    vec![body_entry]
                } else {
                    vec![body_entry, continuation]
                };
                // SCALAR-ROUTE-EXIT-EDGE. A `for (;;)` header has no exit
                // successor to protect — that route removes it at construction
                // and is a different, unowned neighbour
                // (`FOREVER-FOR-EXIT-EDGE-UNOWNED`), deliberately untouched.
                self.nodes[header].loop_exit_edge = (!*condition_always_true).then_some(1);
                // Card COUNTED-LOOP-CONSTANT-FIRST-ITERATION: when the init
                // and bound statically satisfy the entry condition, the entry
                // path enters `body_entry` directly (carrying the same header
                // instruction on edge 0, e.g. `NoOp` or `CountedLoopHeader`),
                // suppressing the unreachable zero-iteration exit to
                // `continuation`. Back edges still reach `header` with both
                // successors intact.
                let loop_entry = if *first_iteration_guaranteed && !*condition_always_true {
                    self.push(instruction, vec![body_entry], *line, false)
                } else {
                    header
                };
                init.as_ref().map_or(loop_entry, |clause| {
                    let (instruction, line) = clause.as_ref();
                    let rest_entry = self.push_clause_rest(init_rest, *line, loop_entry);
                    self.push(instruction.clone(), vec![rest_entry], *line, false)
                })
            }
            Statement::DoWhile {
                line,
                writes,
                condition_supported,
                condition_call,
                condition_access,
                condition_is_literal_zero,
                null_condition,
                condition_plan,
                body,
            } => {
                // Card W44-BRANCH-CONDITION-CALLS. A call-bearing condition is
                // never the literal `0`, so the constant rule never applies.
                if let Some(plan) = condition_plan {
                    let plan_start = self.nodes.len();
                    let entry = self.compile_planned_do_while(plan, *line, body, continuation);
                    super::bare_connective_null_leaf_route::mark_indirect_loop_exit_edges(
                        plan,
                        &mut self.nodes,
                        plan_start,
                    );
                    return entry;
                }
                let instruction = condition_call.as_ref().map_or_else(
                    || {
                        branch_instruction(
                            *condition_supported,
                            null_condition,
                            condition_access.as_deref(),
                            writes,
                            "unmodeled call, aggregate or indirect access in do-while condition",
                        )
                    },
                    |call| (**call).clone(),
                );
                let header = self.push(instruction, Vec::new(), *line, false);
                self.break_targets.push(continuation);
                self.continue_targets.push(header);
                let body_entry = self.compile_sequence(body, header);
                self.continue_targets.pop();
                self.break_targets.pop();
                // `do S while (0)` executes S exactly once (C11 §6.8.5.2), so
                // the controlling expression has the single successor
                // `continuation`: the CFG is sequential composition, and the
                // back edge to `body_entry` would be a path the C does not
                // have. Removing it is the admitting direction (invariant 1),
                // which is why the key is the literal token and the rule is
                // proved in `QCore.ConstantDoWhile`. A `continue` in the body
                // still targets `header`, which is exactly C's "jump to the
                // controlling expression", and so now exits.
                self.nodes[header].successors = if *condition_is_literal_zero {
                    vec![continuation]
                } else {
                    vec![body_entry, continuation]
                };
                // SCALAR-ROUTE-EXIT-EDGE. Under card
                // `C-GATEWAY-CONSTANT-DO-WHILE`'s rule the continuation is the
                // header's only successor, so it is index 0; otherwise index 1,
                // as for `while`. Either way it is the edge that leaves.
                self.nodes[header].loop_exit_edge = Some(usize::from(!*condition_is_literal_zero));
                body_entry
            }
            Statement::Switch {
                line,
                writes,
                expression_supported,
                expression_call,
                expression_access,
                expression_plan,
                body,
            } => {
                // Card W44-BRANCH-CONDITION-CALLS.
                if let Some(plan) = expression_plan {
                    return self.compile_planned_switch(plan, *line, body, continuation);
                }
                self.break_targets.push(continuation);
                self.switch_cases.push(SwitchTargets::default());
                let _body_entry = self.compile_sequence(body, continuation);
                let targets = self.switch_cases.pop().expect("switch target scope");
                self.break_targets.pop();
                let mut successors = targets.entries;
                if !targets.has_default || successors.is_empty() {
                    successors.push(continuation);
                }
                successors.sort_unstable();
                successors.dedup();
                let instruction = if let Some(call) = expression_call {
                    (**call).clone()
                } else if *expression_supported {
                    LegacyInstruction::NoOp
                } else if let Some(access) = expression_access {
                    (**access).clone()
                } else {
                    LegacyInstruction::Unknown {
                        description:
                            "unmodeled call, aggregate or indirect access in switch expression"
                                .to_owned(),
                        writes: writes.clone(),
                    }
                };
                self.push(instruction, successors, *line, false)
            }
            Statement::Case {
                line,
                writes,
                expression_supported,
                is_default,
            } => {
                let instruction = if *expression_supported {
                    LegacyInstruction::NoOp
                } else {
                    LegacyInstruction::Unknown {
                        description:
                            "unmodeled call, aggregate or indirect access in case expression"
                                .to_owned(),
                        writes: writes.clone(),
                    }
                };
                let entry = self.push(instruction, vec![continuation], *line, false);
                if let Some(targets) = self.switch_cases.last_mut() {
                    targets.entries.push(entry);
                    targets.has_default |= *is_default;
                } else {
                    self.nodes[entry].instruction = LegacyInstruction::Unknown {
                        description: "case label outside switch".to_owned(),
                        writes: RefusedWrites::Unbounded,
                    };
                }
                entry
            }
            Statement::Label { line, name } => {
                let entry = self.push(LegacyInstruction::NoOp, vec![continuation], *line, false);
                if self.labels.insert(name.clone(), entry).is_some() {
                    self.nodes[entry].instruction = LegacyInstruction::Unknown {
                        description: format!("duplicate label `{name}`"),
                        writes: RefusedWrites::Unbounded,
                    };
                }
                entry
            }
            Statement::Goto { line, label } => {
                let node = self.push(LegacyInstruction::NoOp, Vec::new(), *line, false);
                if let Some(target) = self.labels.get(label).copied() {
                    self.nodes[node].successors = vec![target];
                } else {
                    self.pending_gotos.push((node, label.clone(), continuation));
                }
                node
            }
            Statement::Break { line } => {
                if let Some(target) = self.break_targets.last().copied() {
                    self.push(LegacyInstruction::NoOp, vec![target], *line, false)
                } else {
                    self.push(
                        LegacyInstruction::Unknown {
                            description: "break outside loop or switch".to_owned(),
                            writes: RefusedWrites::Unbounded,
                        },
                        vec![continuation],
                        *line,
                        false,
                    )
                }
            }
            Statement::Continue { line } => {
                if let Some(target) = self.continue_targets.last().copied() {
                    self.push(LegacyInstruction::NoOp, vec![target], *line, false)
                } else {
                    self.push(
                        LegacyInstruction::Unknown {
                            description: "continue outside loop".to_owned(),
                            writes: RefusedWrites::Unbounded,
                        },
                        vec![continuation],
                        *line,
                        false,
                    )
                }
            }
        }
    }

    /// Card FQ-20 (`SCALAR-FORMS-FOR-CLAUSE-COMMA`): the further operands of
    /// a comma clause, one node each, in order, the last leading to
    /// `target`; the entry of the chain (`target` when there are none).
    pub(super) fn push_clause_rest(
        &mut self,
        rest: &[LegacyInstruction],
        line: usize,
        target: LegacyNodeId,
    ) -> LegacyNodeId {
        rest.iter().rev().fold(target, |next, instruction| {
            self.push(instruction.clone(), vec![next], line, false)
        })
    }

    pub(super) fn push(
        &mut self,
        instruction: LegacyInstruction,
        successors: Vec<LegacyNodeId>,
        line: usize,
        is_exit: bool,
    ) -> LegacyNodeId {
        let id = self.nodes.len();
        self.nodes.push(LegacyCfgNode {
            lookup: None,
            lookup_read: None,
            source_reads: Vec::new(),
            source_releases: Vec::new(),
            instruction,
            successors,
            line,
            source_offset: self.current_offset,
            is_exit,
            // Set only by the three loop headers, where the successors are
            // assigned after the body is compiled.
            loop_exit_edge: None,
        });
        id
    }
}

pub(super) fn branch_instruction(
    condition_supported: bool,
    null_condition: &Option<PointerNullCondition>,
    condition_access: Option<&LegacyInstruction>,
    writes: &RefusedWrites,
    unsupported_description: &str,
) -> LegacyInstruction {
    if let Some(condition) = null_condition {
        condition.branch()
    } else if condition_supported {
        LegacyInstruction::NoOp
    } else if let Some(access) = condition_access {
        // Card W43-INDEX-TRAVERSAL: the typed read of a refused condition.
        access.clone()
    } else {
        LegacyInstruction::Unknown {
            description: unsupported_description.to_owned(),
            writes: writes.clone(),
        }
    }
}

// `pub(crate)` since card HYGIENE-14 so `borrow_liveness` classifies the
// analyzer's own status bits rather than restating their numeric values. The
// values, the join and every use here are unchanged.
pub(crate) const LIVE: u8 = 1;
pub(crate) const RELEASED: u8 = 2;
pub(crate) const ESCAPED: u8 = 4;
pub(crate) const CONTAINED: u8 = 8;
