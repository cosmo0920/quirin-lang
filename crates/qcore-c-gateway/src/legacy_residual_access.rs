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

//! Card **CG10-INDIRECT-ACCESS-SOLE-RESIDUALS** round 2 (gateway rules 14a and
//! 14b): two statement shapes the lexical gate refused and no older route
//! read, asked after every statement fallback and before rule 12k, only for
//! exactly the gate's refusal of a statement with no braces that reads no
//! tracked descriptor. The Clang readings are
//! [`crate::residual_access_reading`]'s.
//!
//! * **Rule 14a.** A scalar statement whose value holds exactly one call is
//!   lowered as the call alone (classified as the statement `f(args)`, and
//!   when the gate refuses its actuals, rule W44's block: the typed reads of
//!   the bases its actuals dereference, their second obligation, the call),
//!   then the statement's own typed reads and store with the call's value an
//!   opaque scalar. Only when the callee's contract in force (no review, pin
//!   or refutation hold) has a `None` result and every declared parameter
//!   `Borrowed`, and the call lowers to exactly that contracted call with no
//!   destination: the call then takes and releases no custody and binds
//!   nothing, so no read the statement makes can be decided differently on
//!   either side of it, which is all C's unspecified operand order could
//!   change. Every other answer keeps the gate's refusal byte for byte, with
//!   the counters the lowering advanced restored.
//! * **Rule 14b.** A pointer local given an interior pointer of a path whose
//!   every root is never bound is the target-free borrowed alias a pointer
//!   read binds, with the path's per-hop obligations.
//!
//! The Lean model is `QCore.ResidualAccessReadings`.

use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};

use super::{
    LegacyInstruction, Parser, Statement, Token, contains_braces, pin_hold, refuted_contract,
    return_call_access::is_gate_refusal, review_hold,
};
use crate::residual_access_reading::{InteriorForm, NestedArgPlan, SyntheticArg};
use crate::typed_access_path::StatementPlan;

/// One call to lower in `residual_access_statement`, in post-order.
struct LowerableCall {
    callee: String,
    /// Exact tokens of a leaf call (for slicing `tokens`), or `None` when
    /// `synthetic_args` builds the outer call's token stream.
    call_texts: Option<Vec<String>>,
    synthetic_args: Option<Vec<SyntheticArg>>,
    arg_plans: Vec<NestedArgPlan>,
}

/// Complete reading returned by `Parser::residual_reading`.
struct ResidualReading {
    plan: StatementPlan,
    answer: Answer,
    calls: Vec<LowerableCall>,
    depth: usize,
    bare_call: bool,
}

/// What rule 14a, 14b or 67 answered, for the parity row.
enum Answer {
    Interior(InteriorForm),
    /// The callees, in source order: one under rule 14a, several under 67.
    ScalarCall(Vec<String>),
}

impl Parser<'_> {
    /// Rules 14a and 14b: the statement's lowering, or `None` (the gate's
    /// refusal stands and every counter is as before).
    pub(super) fn residual_access_statement(
        &mut self,
        tokens: &[Token],
        line: usize,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        if !is_gate_refusal(instruction) || contains_braces(tokens) {
            return None;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !self.descriptor_names.is_empty()
            && super::descriptor_custody::statement_reads_descriptor(&texts, &self.descriptor_names)
                .is_some()
        {
            return None;
        }
        let first_line = tokens.first()?.line;
        let decisions = crate::consultation_decisions::Decisions::new();
        let reading = self.residual_reading(tokens, &texts, first_line, &decisions);
        decisions.record_places(
            &self.typed_path_function,
            first_line,
            &texts,
            "residual-access",
            reading.is_some(),
        );
        let ResidualReading {
            plan,
            answer,
            calls,
            depth,
            bare_call,
        } = reading?;
        let mut block = Vec::new();
        // Rules 14a, 67, and AG1-TWO-BORROWED-CALLS: each call is lowered in
        // post-order (innermost-first); any failure restores every counter.
        let saved = self.probe_state();
        let total_calls = calls.len();
        for call in calls {
            for arg_plan in call.arg_plans {
                if arg_plan.plan.accesses > 0 {
                    let bases = arg_plan.plan.scalar.bases.clone();
                    block.push(self.plan_instruction(arg_plan.plan));
                    if arg_plan.pointer_valued && !bases.is_empty() {
                        block.push(LegacyInstruction::ArgumentReads {
                            names: bases.clone(),
                            pointer_bases: bases,
                            pointer_places: Vec::new(),
                        });
                    }
                }
            }
            let Some(lowered) = self.lowered_scalar_call(
                tokens,
                line,
                &call.callee,
                call.call_texts.as_deref(),
                call.synthetic_args.as_deref(),
                total_calls,
                depth,
                bare_call,
            ) else {
                self.restore_probe_state(&saved);
                self.record_residual_access(&texts, line, &answer, false);
                return None;
            };
            block.extend(lowered);
        }
        if !bare_call {
            block.push(self.plan_instruction(plan));
        }
        self.record_residual_access(&texts, line, &answer, true);
        Some(Statement::Block(
            block
                .into_iter()
                .map(|instruction| Statement::Instruction(instruction, line))
                .collect(),
        ))
    }

    /// The Clang reading: rule 14b's plan, or rule 14a's (rule 67 / AG1's) plan
    /// with each call's callee, token text, and optional synthetic arguments.
    fn residual_reading(
        &self,
        tokens: &[Token],
        texts: &[&str],
        line: usize,
        decisions: &crate::consultation_decisions::Decisions,
    ) -> Option<ResidualReading> {
        let index = self.typed_positions_index()?;
        let occurrence =
            || crate::typed_place::occurrence(self.tokens, self.typed_place_origin.get(), tokens);
        let node = index.statement_node(texts, line, &occurrence)?;
        let never_bound = |name: &str| self.joined_never_bound(name);
        if let Some((plan, form)) =
            index.interior_pointer_statement(node, &never_bound, Some(decisions))
        {
            return Some(ResidualReading {
                plan,
                answer: Answer::Interior(form),
                calls: Vec::new(),
                depth: 0,
                bare_call: false,
            });
        }
        let reading = index.scalar_call_statement(node, &never_bound, Some(decisions))?;
        let mut calls = Vec::with_capacity(reading.calls.len());
        let mut callees = Vec::with_capacity(reading.calls.len());
        for entry in reading.calls {
            let call_texts = if entry.synthetic_args.is_none() {
                Some(index.node_tokens(entry.node)?)
            } else {
                None
            };
            callees.push(entry.callee.clone());
            calls.push(LowerableCall {
                callee: entry.callee,
                call_texts,
                synthetic_args: entry.synthetic_args,
                arg_plans: entry.arg_plans,
            });
        }
        Some(ResidualReading {
            plan: reading.plan,
            answer: Answer::ScalarCall(callees),
            calls,
            depth: reading.depth,
            bare_call: reading.bare_call,
        })
    }

    /// Rule 14a's call: the contracted call with no destination, after rule
    /// W44's reads when the gate refused its actuals; `None` restores every
    /// counter.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lowered_scalar_call(
        &mut self,
        tokens: &[Token],
        line: usize,
        callee: &str,
        call_texts: Option<&[String]>,
        synthetic_args: Option<&[SyntheticArg]>,
        calls: usize,
        depth: usize,
        bare_call: bool,
    ) -> Option<Vec<LegacyInstruction>> {
        let contract = self.contracts.contract(callee)?;
        let all_borrowed = contract
            .parameters
            .iter()
            .all(|mode| matches!(mode, ResourceParameterMode::Borrowed));
        let custody_neutral = !contract.has_container_effect()
            && contract.counted_users.is_empty()
            && contract.interior_limited.is_empty()
            && self.contracts.retaining_contract(callee).is_none()
            && self.contracts.relational_contract(callee).is_none()
            && self.contracts.quant_variant_contract(callee).is_none()
            && review_hold::held_callee(callee).is_none()
            && pin_hold::held_callee(callee).is_none()
            && refuted_contract::held_callee(callee).is_none()
            && super::caller_frame_hold::held_callee(callee).is_none()
            && super::conflict_hold::held_callee(callee).is_none();
        if !crate::residual_access_reading::nested_scalar_call_admitted(
            calls,
            depth,
            bare_call,
            contract.result == ResourceReturnMode::None,
            all_borrowed,
            custody_neutral,
        ) {
            return None;
        }
        let owned_tokens;
        let call_tokens: &[Token] = if let Some(args) = synthetic_args {
            let tok = |text: &str, tok_line: usize| Token {
                text: text.to_owned(),
                line: tok_line,
                separated_sign: false,
                offset: None,
            };
            let mut built = vec![tok(callee, line), tok("(", line)];
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    built.push(tok(",", line));
                }
                match arg {
                    SyntheticArg::Plain(arg_texts, arg_line) => {
                        for text in arg_texts {
                            built.push(tok(text, *arg_line));
                        }
                    }
                    SyntheticArg::Placeholder => built.push(tok("0", line)),
                }
            }
            built.push(tok(")", line));
            owned_tokens = built;
            &owned_tokens
        } else {
            let call_texts = call_texts?;
            let start = (0..tokens.len()).find(|&start| {
                tokens.len() - start >= call_texts.len()
                    && tokens[start..start + call_texts.len()]
                        .iter()
                        .zip(call_texts)
                        .all(|(token, text)| token.text == *text)
            })?;
            &tokens[start..start + call_texts.len()]
        };
        let saved = self.probe_state();
        let instruction = self.classify_simple(call_tokens);
        let accepted = |call: &LegacyInstruction| {
            matches!(call, LegacyInstruction::ContractCall { function, destination: None, contract, .. }
                if function == callee && contract.result == ResourceReturnMode::None)
        };
        let lowered = if accepted(&instruction) {
            Some(vec![instruction])
        } else if is_gate_refusal(&instruction) {
            self.call_argument_access(call_tokens, &instruction)
                .filter(|sequence| sequence.last().is_some_and(accepted))
        } else {
            None
        };
        if lowered.is_none() {
            self.restore_probe_state(&saved);
        }
        lowered
    }

    /// The plan's typed reads and store, as the typed statement route lowers
    /// a plan with no pointer store and no readback.
    pub(super) fn plan_instruction(&self, plan: StatementPlan) -> LegacyInstruction {
        if plan.accesses == 0 {
            return match plan.scalar.destination {
                Some(destination) => LegacyInstruction::ForgetScalar { destination },
                None => LegacyInstruction::NoOp,
            };
        }
        LegacyInstruction::IndirectScalarAccess {
            typed_alternative: None,
            alias_reads: plan
                .scalar
                .record_bases
                .iter()
                .filter_map(|base| self.read_alias(Some(base)))
                .collect(),
            bases: plan.scalar.bases,
            destination: plan.scalar.destination,
            frame: plan
                .scalar
                .writes_through_pointer
                .then(|| super::RefusedWrites::Sparing(self.frame_protected.clone())),
            chains: plan.chains,
            borrowed_destination: plan.borrowed_destination,
            readback: None,
        }
    }

    /// Parity only: one row per reading that matched a shape.
    fn record_residual_access(&self, texts: &[&str], line: usize, answer: &Answer, admitted: bool) {
        if !crate::typed_access_path::parity_enabled() {
            return;
        }
        let (rule, form, callee) = match answer {
            Answer::Interior(form) => ("14b", form.code(), None),
            Answer::ScalarCall(callees) if callees.len() == 1 => {
                ("14a", "scalar-call", Some(callees[0].clone()))
            }
            Answer::ScalarCall(callees) => ("67", "scalar-calls", Some(callees.join(","))),
        };
        crate::typed_access_path::record_row(serde_json::json!({
            "function": self.typed_path_function,
            "line": line,
            "texts": texts,
            "position": "residual-access",
            "rule": rule,
            "form": form,
            "callee": callee,
            "old_route": "old_refusal",
            "old_admitted": false,
            "new_admitted": admitted,
            "disagreement": admitted,
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::legacy_c::{
        C11TranslationUnit, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
        check_legacy_safety_certificate,
    };

    const CONTRACTS: &str = "\
module contract;\n\
extern fn x_box_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_dup(s: ptr<const, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_len(s: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_load(p: ptr<const, u8>) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_store(dst: ptr<mut, u8>, val: u64) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(dst);\n\
           ensures normal resource_borrowed(val);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_to_d64(val: u64) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(val);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_combine(a: u64, b: u64) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(a);\n\
           ensures normal resource_borrowed(b);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_pack_array(writer: ptr<mut, u8>, count: usize) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(writer);\n\
           ensures normal resource_borrowed(count);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_list_size(head: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(head);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_release_ret(p: ptr<mut, u8>) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_cb_invoke(ctx: ptr<mut, u8>) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(ctx);\n\
           ensures normal resource_callback_registry_invoked(ctx);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_retain(dst: ptr<mut, u8>, src: ptr<const, u8>) -> u64\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(dst);\n\
           ensures normal resource_borrowed(src);\n\
           ensures normal resource_retained_by(src, dst);\n\
           ensures normal resource_return_none(); };";

    const DECLS: &str = "\
struct x_list_head { int count; };\n\
struct x_list_wrap { struct x_list_head head; };\n\
struct x_box { char *p; char *q; unsigned long long val; unsigned long long *counts; struct x_list_wrap *list; };\n\
struct x_box *x_box_new(void);\n\
char *x_dup(const char *s);\n\
void x_free(void *p);\n\
__SIZE_TYPE__ x_len(const char *s);\n\
unsigned long long x_load(const unsigned long long *p);\n\
void x_store(unsigned long long *dst, unsigned long long val);\n\
unsigned long long x_to_d64(unsigned long long val);\n\
unsigned long long x_combine(unsigned long long a, unsigned long long b);\n\
void x_pack_array(void *writer, __SIZE_TYPE__ count);\n\
__SIZE_TYPE__ x_list_size(const struct x_list_head *head);\n\
unsigned long long x_release_ret(void *p);\n\
unsigned long long x_cb_invoke(void *ctx);\n\
unsigned long long x_retain(void *dst, const void *src);\n\
__SIZE_TYPE__ y_uncontracted(const char *s);\n\
unsigned long long y_uncontracted_load(const unsigned long long *p);\n\
void y_uncontracted_store(unsigned long long *dst, unsigned long long val);";

    fn contracts() -> ResourceContracts {
        qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
            "ag1_two_borrowed_calls_unit.qv".to_owned(),
            CONTRACTS.to_owned(),
        )]))
        .expect("synthetic contracts load")
    }

    fn analyze(body: &str) -> UnrestrictedLegacyResult {
        let source = format!("{DECLS}\n{body}");
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "w",
            &contracts(),
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
    }

    #[test]
    fn ag1_two_borrowed_calls_end_to_end() {
        for (label, body) in [
            (
                "two sibling calls",
                "__SIZE_TYPE__ w(struct x_box *a, struct x_box *b) { \
                 __SIZE_TYPE__ len = x_len(a->p) + x_len(b->q) + 2; return len; }",
            ),
            (
                "bare nested call store(&d->val, load(&s->val))",
                "void w(struct x_box *d, struct x_box *s) { x_store(&d->val, x_load(&s->val)); }",
            ),
            (
                "nested call in scalar decl",
                "unsigned long long w(struct x_box *s) { \
                 unsigned long long d = x_to_d64(x_load(&s->val)); return d; }",
            ),
            (
                "nested call in subscript of address actual",
                "void w(struct x_box *s) { s->val = x_load(&s->counts[x_load(&s->val)]); }",
            ),
            (
                "multi-nested and sibling with outer indirect read",
                "unsigned long long w(struct x_box *a, struct x_box *b, struct x_box *s) { \
                 unsigned long long z = x_combine(a->val + x_load(&b->val), x_to_d64(x_load(&s->val))) + x_len(a->p); \
                 return z; }",
            ),
            (
                "bare nested call with plain pointer first arg",
                "void w(void *writer, struct x_box *c) { x_pack_array(writer, x_list_size(&c->list->head)); }",
            ),
        ] {
            match analyze(body) {
                UnrestrictedLegacyResult::Safe(cert) => {
                    check_legacy_safety_certificate(&cert)
                        .unwrap_or_else(|e| panic!("{label}: cert recheck failed: {e:?}"));
                }
                other => panic!("{label}: expected Safe, got {other:?}"),
            }
        }

        for (label, body) in [
            (
                "uncontracted second sibling",
                "__SIZE_TYPE__ w(struct x_box *a, struct x_box *b) { \
                 __SIZE_TYPE__ len = x_len(a->p) + y_uncontracted(b->q); return len; }",
            ),
            (
                "uncontracted inner nested",
                "void w(struct x_box *d, struct x_box *s) { x_store(&d->val, y_uncontracted_load(&s->val)); }",
            ),
            (
                "uncontracted outer nested",
                "void w(struct x_box *d, struct x_box *s) { y_uncontracted_store(&d->val, x_load(&s->val)); }",
            ),
            (
                "releasing second sibling",
                "unsigned long long w(struct x_box *a, struct x_box *b) { \
                 unsigned long long n = x_len(a->p) + x_release_ret(b->q); return n; }",
            ),
            (
                "releasing inner nested",
                "void w(struct x_box *d, struct x_box *s) { x_store(&d->val, x_release_ret(s->p)); }",
            ),
            (
                "owning-result second sibling",
                "unsigned long long w(struct x_box *a, struct x_box *b) { \
                 unsigned long long n = x_len(a->p) + (unsigned long long)x_dup(b->q); return n; }",
            ),
            (
                "callback-invoking second sibling",
                "unsigned long long w(struct x_box *a, struct x_box *b) { \
                 unsigned long long n = x_len(a->p) + x_cb_invoke(b->q); return n; }",
            ),
            (
                "retaining inner nested",
                "void w(struct x_box *d, struct x_box *s) { x_store(&d->val, x_retain(d->p, s->p)); }",
            ),
        ] {
            let result = analyze(body);
            assert!(
                matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
                "{label}: expected Unknown, got {result:?}"
            );
        }

        for (label, body) in [
            (
                "UAF in second sibling",
                "__SIZE_TYPE__ w(struct x_box *a, const char *s) { \
                 char *p = x_dup(s); if (!p) return 0; x_free(p); \
                 __SIZE_TYPE__ n = x_len(a->p) + x_len(p); return n; }",
            ),
            (
                "UAF on dereferenced base in nested inner call",
                "void w(struct x_box *d) { \
                 struct x_box *s = x_box_new(); x_free(s); \
                 x_store(&d->val, x_len(s->p)); }",
            ),
            (
                "UAF on dereferenced base in nested inner call inside scalar decl",
                "unsigned long long w(struct x_box *d) { \
                 struct x_box *s = x_box_new(); x_free(s); \
                 unsigned long long n = x_to_d64(x_len(s->p)) + d->val; return n; }",
            ),
            (
                "null base in second sibling",
                "__SIZE_TYPE__ w(struct x_box *a) { \
                 struct x_box *b = 0; \
                 __SIZE_TYPE__ n = x_len(a->p) + x_len(b->q); return n; }",
            ),
            (
                "null base in nested inner call",
                "void w(struct x_box *d) { \
                 struct x_box *s = 0; \
                 x_store(&d->val, x_len(s->p)); }",
            ),
            (
                "null base in nested outer call",
                "void w(struct x_box *s) { \
                 struct x_box *d = 0; \
                 x_store(&d->counts[0], x_load(&s->val)); }",
            ),
            (
                "null base in outer arg mixing indirect read + nested call",
                "unsigned long long w(struct x_box *b, struct x_box *s) { \
                 struct x_box *a = 0; \
                 unsigned long long z = x_combine(a->val + x_load(&b->val), x_load(&s->val)); \
                 return z; }",
            ),
        ] {
            let result = analyze(body);
            assert!(
                !matches!(result, UnrestrictedLegacyResult::Safe(_)),
                "{label}: must NOT be Safe, got {result:?}"
            );
            let summary = match &result {
                UnrestrictedLegacyResult::Unsafe(s) => s,
                UnrestrictedLegacyResult::Unknown {
                    partial: Some(s), ..
                } => s,
                other => panic!(
                    "{label}: expected Unsafe or Unknown with partial summary, got {other:?}"
                ),
            };
            let diags = &summary.functions.get("w").expect("function w").diagnostics;
            assert!(
                !diags.is_empty(),
                "{label}: expected non-empty diagnostics for UAF/null-base"
            );
        }
    }
}
