#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Mutants of card ARRAY-BOUNDS-INDEX-INVALIDATION.

Each mutant is one edit of one source file, whose old text must occur exactly
once. The card's tests are built and run on it; the file's bytes are written
back before the next. A mutant that does not compile is an error, not a kill.
Usage, from the repository root: python3 mutants.py OUT_DIR [ID...]
"""

import json
import re
import subprocess
import sys
from pathlib import Path

GATEWAY = Path("crates/qcore-c-gateway/src")
SHARED = GATEWAY / "index_invalidation.rs"
EVENTS = GATEWAY / "array_bounds/events.rs"
TOKENS = GATEWAY / "array_bounds.rs"
REVIEW = GATEWAY / "index_extent/source_observations.rs"
PREFIX = GATEWAY / "array_bounds/events/validated_prefix.rs"
BOUNDS = GATEWAY / "index_extent.rs"

MUTANTS = [
    ("m01-calls-keep-every-range", SHARED,
     "Event::PointerStore | Event::Call => status_witness::guard_admitted(decl, through_pointer),",
     "Event::PointerStore | Event::Call => { let _ = status_witness::guard_admitted(decl, through_pointer); true }"),
    ("m02-labels-and-assembly-keep-ranges", SHARED,
     "Event::Asm | Event::Entry => false,", "Event::Asm | Event::Entry => true,"),
    ("m03-conversion-keeps-the-range", SHARED,
     "    to.range()\n}", "    let _ = to.range();\n    value.clone()\n}"),
    ("m04-unsigned-arithmetic-never-wraps", SHARED,
     "Some(ty) => converted(value, None, ty),", "Some(_) => value.clone(),"),
    ("m05-token-second-return-ignored", EVENTS,
     "self.entry |= index_invalidation::returns_again(callee);",
     "let _ = index_invalidation::returns_again(callee);"),
    ("m06-token-macro-bodies-unread", EVENTS,
     "let body = &self.macros.get(name)?.body;",
     "let body = &self.macros.get(name).filter(|_| false)?.body;"),
    ("m07-token-loop-read-from-the-entry", EVENTS,
     "        if joined.same_facts(&head) {", "        if joined.same_facts(&head) || round == 0 {"),
    ("m08-token-breaks-carry-no-state", EVENTS,
     "    if let Some(exit) = exit {\n", "    if let Some(exit) = exit.filter(|_| false) {\n"),
    ("m09-token-loose-operators-ignored", EVENTS,
     "pub(super) fn is_loose_operation(slice: &[Token]) -> bool {\n",
     "pub(super) fn is_loose_operation(slice: &[Token]) -> bool {\n    if slice.len() > 1 {\n        return false;\n    }\n"),
    ("m10-token-case-entered-from-above-only", TOKENS,
     "Some(entry) => self.join_with(&entry),", "Some(entry) => drop(entry),"),
    ("m11-token-members-outlive-their-pointer", EVENTS,
     "        self.vars.retain(|key, _| !key.starts_with(&members));\n    }\n",
     "        let _ = members;\n    }\n"),
    ("m12-review-events-ignored", REVIEW,
     "index_invalidation::range_survives(self.key_decl(key), key.contains(\"->\"), event)",
     "index_invalidation::range_survives(self.key_decl(key), key.contains(\"->\"), event) || true"),
    ("m13-review-pointer-stores-ignored", REVIEW,
     "            None => {\n                self.range_event(Event::PointerStore, state);\n                self.buffer_event(Event::PointerStore, state);\n",
     "            None => {\n"),
    ("m14-bounds-unread-statement-keeps-facts", BOUNDS,
     "                // (assembly with outputs) may write any variable.\n                *state = self.top_state();",
     "                // (assembly with outputs) may write any variable.\n                state.definite = false;"),
    ("m15-bounds-second-return-keeps-facts", BOUNDS,
     "if calls && has_second_return(node) {", "if false && calls && has_second_return(node) {"),
    ("m16-bounds-right-operand-writes-ignored", BOUNDS,
     "for id in &self.written(right) {", "for id in self.written(right).iter().take(0) {"),
    ("m17-token-goto-states-dropped", EVENTS,
     "                self.join_with(&carried);", "                drop(carried);"),
    ("m18-token-every-label-is-forward", EVENTS,
     "            at < *label && text_before(body, at) == Some(\"goto\")",
     "            text_before(body, at) == Some(\"goto\")"),
    ("m19-token-inner-scope-overwrites-outer", EVENTS,
     "                carried.restore_outer(name, outer);", "                let _ = (&carried, name, outer);"),
    ("m20-review-increment-read-without-the-condition", REVIEW,
     "                self.on_edge(condition, true, &mut after_increment);\n", ""),
    ("m21-review-condition-holds-after-the-loop", REVIEW,
     "                    state.join(entry);\n                    state.join(after_init);\n",
     "                    let _ = (entry, after_init);\n"),
    ("m22-token-steps-midway-read-as-last", EVENTS,
     "    effects.sequenced\n        || effects.conditional\n        || (0..stmt.len())",
     "    effects.sequenced\n        || (0..0)"),
    ("m23-review-post-loop-bound-of-a-written-counter", REVIEW,
     "&& self.unchanged_by(&key, &[condition_variable, condition, body])", ""),
    ("m24-review-post-loop-bound-never-wraps", REVIEW,
     "let post = index_invalidation::converted(&post, None, int_type);", "let _ = int_type;"),
    ("m25-review-second-pass-ignores-the-back-edge", REVIEW,
     "let mut header = pre.join(back);", "let mut header = pre.join(pre);\n                            let _ = back;"),
    ("m26-review-array-pointers-unseen", REVIEW,
     "decl.address_taken |= self.handed_out.contains(id);", "decl.address_taken |= self.handed_out.is_empty() && false;"),
    ("m27-review-buffer-store-keeps-the-length", REVIEW,
     "                state.nul_terminated_max.remove(id);\n", ""),
    ("m28-review-unsigned-sum-read-as-exact", REVIEW,
     ".is_some_and(|ty| ty.signed == Some(true) && ty.min_bits >= 32)", ".is_some()"),
    ("m29-review-pointer-pair-outlives-a-loop-write", REVIEW,
     ".retain(|(ptr, base)| !assigned.contains(ptr) && !assigned.contains(base));",
     ".retain(|(ptr, _)| !assigned.contains(ptr));"),
    ("m30-callers-moved-argument-unseen", REVIEW,
     "result != id && !record.arg_var_ids.iter().flatten().any(|arg| arg == id)",
     "result != id && !record.producer.is_empty()"),
    ("m31-consumer-in-a-table-unseen", REVIEW,
     "|| named_elsewhere.contains(consumer)", "|| named_elsewhere.contains(\"\")"),
    ("m32-consumer-called-through-a-pointer-unseen", REVIEW,
     "sites > 0 && sites == references && !violated", "sites > 0 && references > 0 && !violated"),
    ("m33-unit-definitions-taken-for-the-library", REVIEW,
     "callee_name(call).filter(|name| !self.defined.contains(name))",
     "callee_name(call).filter(|name| !self.defined.contains(name) || true)"),
    ("m34-review-index-read-after-the-value-only", REVIEW,
     "                    self.record_write(offset, before_value);\n",
     "                    let _ = before_value;\n"),
    ("m35-review-unsigned-status-read-as-signed", REVIEW,
     "if IntType::of_spelling(&qual(node))?.signed != Some(true) {",
     "if IntType::of_spelling(&qual(node))?.signed.is_none() {"),
    ("m36-review-guard-through-any-conversion", REVIEW,
     "                    None => to.min_bits >= 32,\n                }\n            }\n            _ => false,\n        };\n        if !kept {\n            return None;\n        }\n        node = inner;",
     "                    None => to.min_bits >= 32,\n                }\n            }\n            _ => false,\n        };\n        let _ = kept;\n        node = inner;"),
    ("m37-review-saved-status-of-an-exposed-flag", REVIEW,
     "if !flag.fields.is_empty() || self.address_taken_so_far.contains(&flag.base_id) {",
     "if !flag.fields.is_empty() {"),
    ("m38-review-entry-keeps-correlations", REVIEW,
     "if matches!(event, Event::Asm | Event::Entry) {",
     "if matches!(event, Event::Asm) {"),
    ("m39-review-assembly-keeps-correlations", REVIEW,
     "if matches!(event, Event::Asm | Event::Entry) {",
     "if matches!(event, Event::Entry) {"),
    ("m40-review-bit-field-keeps-a-constant", REVIEW,
     "&& !(truth && bit_field)",
     "&& (truth || !bit_field || !truth)"),
    ("m41-review-flag-reads-the-unconverted-literal", REVIEW,
     "        let truth = stored_literal(value)\n",
     "        let truth = signed_int_literal(value)\n"),
    ("m42-review-decayed-member-not-exposed", REVIEW,
     "address_taken_so_far: review.decayed.clone(),",
     "address_taken_so_far: BTreeSet::new(),"),
    ("m43-review-moved-formal-kept", REVIEW,
     ".filter(|id| !reassigned.contains(*id))",
     ".filter(|id| !reassigned.contains(*id) || true)"),
    ("m44-review-any-unequal-constant-trims", REVIEW,
     "(RelationOp::Ne, Some(lo), Some(hi)) if lo == hi => {\n                let mut trimmed = current;\n                if trimmed.lo == Some(lo) {",
     "(RelationOp::Ne, Some(lo), Some(hi)) if lo == hi => {\n                let mut trimmed = current;\n                if trimmed.hi.is_some() {\n                    trimmed = trimmed.narrow_lt(hi);\n                }\n                if trimmed.lo == Some(lo) {"),
    ("m45-review-inexact-addend", REVIEW,
     "range.lo.filter(|lo| range.hi == Some(*lo))",
     "range.lo"),
    ("m46-review-step-count-outlives-events", REVIEW,
     "&& self.survives_events(id, children)\n",
     "\n"),
    ("m47-review-step-count-never-wraps", REVIEW,
     ".is_some_and(|ty| ty.holds(pre_lo) && ty.holds(exit_hi))",
     ".is_some()"),
    ("m48-review-division-through-any-conversion", REVIEW,
     "&& guard_operand(rl, GuardRead::Value)\n                    .and_then(decl_ref)",
     "&& decl_ref(operand(rl))"),
    ("m49-review-compound-division-in-any-type", REVIEW,
     ".is_some_and(|(own, computed)| own.embeds(computed))",
     ".is_some()"),
    ("m50-review-out-range-through-a-cast", REVIEW,
     "            && uncast_address(arg)\n            && let Some(id) = address_actual(arg)\n            && args",
     "            && let Some(id) = address_actual(arg)\n            && args"),
    ("m51-review-out-range-of-a-volatile", REVIEW,
     ".is_some_and(|decl| decl.automatic && !decl.volatile)\n            && let Some(&ty)",
     ".is_some()\n            && let Some(&ty)"),
    ("m52-review-constant-past-a-label", REVIEW,
     "            // past the initializer of a `const` local.\n            self.const_locals.clear();\n",
     "            // past the initializer of a `const` local.\n"),
    ("m53-review-constant-past-a-case", REVIEW,
     "self.const_locals.clone_from(&consts);",
     "let _ = &consts;"),
    ("m54-review-first-state-decides-a-write", REVIEW,
     "                    *known = RefinementVerdict::Unknown;\n",
     "                    let _ = known;\n"),
    ("m55-review-condition-writes-before-a-guard", REVIEW,
     "&& !has_effect(condition)",
     "&& !may_write_memory(condition, &self.witnesses)"),
    ("m56-review-accumulated-by-any-definition", REVIEW,
     "let Some(callee) = self.library_callee(call) else {\n                continue;",
     "let Some(callee) = callee_name(call) else {\n                continue;"),
    ("m57-review-compared-literal-unconverted", REVIEW,
     "\"IntegralCast\" => in_own_type(node, value),\n            _ => None,\n        };\n    }\n    if kind(node) == \"IntegerLiteral\" {\n        return node",
     "\"IntegralCast\" => Some(value),\n            _ => None,\n        };\n    }\n    if kind(node) == \"IntegerLiteral\" {\n        return node"),
    ("m58-summary-two-parameters-never-one-object", REVIEW,
     "                state.end_consts();\n                if let Some(c) = stored_literal(right) {",
     "                if let Some(c) = stored_literal(right) {"),
    ("m59-summary-constant-unconverted", REVIEW,
     "if let Some(c) = stored_literal(right) {",
     "if let Some(c) = signed_int_literal(right) {"),
    ("m60-summary-step-keeps-the-result", REVIEW,
     "Some((id, _, _)) if state.admitted.contains(id) => state.forget(id),",
     "Some((id, _, _)) if state.admitted.contains(id) => {}"),
    ("m61-summary-step-through-a-parameter", REVIEW,
     "                _ => state.end_consts(),\n",
     "                _ => {}\n"),
    ("m62-summary-loop-keeps-the-result", REVIEW,
     "        for id in &assigned {\n            self.forget(id);\n        }\n        self.end_consts();",
     "        let _ = &assigned;\n        self.end_consts();"),
    ("m63-summary-exposed-result-kept", REVIEW,
     "if kind(call) != \"CallExpr\" || !state.admitted.contains(id) {",
     "if kind(call) != \"CallExpr\" {"),
    ("m64-summary-skipped-operand-credited", REVIEW,
     "                state.join(skipped);\n            }\n        }\n        (\"ConditionalOperator\", [test, yes, no]) => {",
     "                let _ = skipped;\n            }\n        }\n        (\"ConditionalOperator\", [test, yes, no]) => {"),
    ("m65-summary-returned-literal-unconverted", REVIEW,
     "let ret_val = stored_literal(expr)",
     "let ret_val = signed_int_literal(expr)"),
    ("m66-summary-assembly-keeps-the-result", REVIEW,
     "                if event == Event::Asm {\n                    state.var_guarded.clear();\n                }\n",
     "                let _ = event == Event::Asm;\n"),
    ("m67-token-cast-over-an-operation", TOKENS,
     "                && events::is_unary_expression(&slice[close + 1..])\n",
     ""),
    ("m68-token-shift-of-any-value", TOKENS,
     "if let Some(lo) = value.lo.filter(|lo| *lo >= 0) {",
     "if let Some(lo) = value.lo.or(Some(0)) {"),
    ("m69-token-member-unconverted", TOKENS,
     "let val = index_invalidation::converted(&val, state.expr_type(rhs), ty);",
     "let _ = (ty, rhs);"),
    ("m70-token-member-of-unknown-type", TOKENS,
     "                        state.vars.remove(&member_key);\n",
     "                        state.vars.insert(member_key, val);\n"),
    ("m71-token-contract-of-a-defined-name", EVENTS,
     "                    library.functions.remove(name);\n",
     "                    let _ = name;\n"),
    ("m72-summary-part-of-a-parameter", REVIEW,
     "    while kind(node) == \"ImplicitCastExpr\" {\n        node = strip(kids(node).next()?);\n    }\n    let (id, _, _) = decl_ref(node)?;\n    ptr_params",
     "    node = operand(node);\n    let (id, _, _) = decl_ref(node)?;\n    ptr_params"),
    ("m73-token-events-keep-elements", EVENTS,
     "        if is_memory_path(key) {\n            return false;\n        }\n", ""),
    ("m74-token-pointer-stores-keep-elements", EVENTS,
     "    fn drop_through_pointers(&mut self) {\n        self.invalidate_all_mem_paths();\n",
     "    fn drop_through_pointers(&mut self) {\n"),
    ("m75-token-element-stores-keep-elements", EVENTS,
     "        for name in &effects.elements {\n            self.invalidate_paths_using(name);\n        }\n", ""),
    ("m76-token-unstable-elements-cached", EVENTS,
     "return path_names(key).any(|name| self.unstable(name) || self.unit.reads_names(name));",
     "return path_names(key).any(|name| self.unit.reads_names(name));"),
    ("m77-token-macro-in-an-element-path", EVENTS,
     "return path_names(key).any(|name| self.unstable(name) || self.unit.reads_names(name));",
     "return path_names(key).any(|name| self.unstable(name));"),
    ("m78-token-element-type-outlives-its-scope", EVENTS,
     "        put(&mut self.ptr_elem_types, &outer.ptr_elem_types, name);\n", ""),
    ("m79-token-redeclared-element-type-kept", EVENTS,
     "            state.ptr_elem_types.remove(name);\n", ""),
    ("m80-token-step-keeps-its-elements", EVENTS,
     "        self.invalidate_paths_using(name);\n        let after = if after", "        let after = if after"),
    ("m81-token-assignment-keeps-its-elements", EVENTS,
     "            state.invalidate_paths_using(name);\n            continue;", "            continue;"),
    ("m82-token-last-store-never-applied", EVENTS,
     "        after.apply_unnamed(effects, contracts);\n        state.vars = after.vars;",
     "        after.apply_unnamed(effects, contracts);\n        drop(after);"),
    ("m83-token-any-store-read-as-last", EVENTS,
     "                effects.named.clear();\n                effects.changes_nothing()",
     "                effects.named.clear();\n                let _ = effects.changes_nothing();\n                true"),
    ("m84-token-array-of-another-scope", EVENTS,
     "self.facts.arrays.contains(name) && !self.facts.not_arrays.contains(name)",
     "self.facts.arrays.contains(name)"),
    ("m85-token-handed-out-array-has-one-name", EVENTS,
     "            self.facts.addressed.contains(&format!(\"*{name}\"))\n                || !self.facts.survives(name, Event::PointerStore)",
     "            !self.facts.survives(name, Event::PointerStore)"),
    ("m86-token-cast-read-as-a-declaration", TOKENS,
     "            && events::declares(stmt, &stmt[stmt.len() - 1].text)\n", ""),
    ("m87-token-mask-bounded-by-a-negative", TOKENS,
     ".filter(|_| other.lo.is_some_and(|lo| lo >= 0))", ".filter(|_| true)"),
    ("m88-token-elements-outlive-a-join", TOKENS,
     "            } else if events::is_memory_path(&k) {\n                self.vars.remove(&k);\n",
     "            } else if events::is_memory_path(&k) {\n"),
    ("m89-review-entry-keeps-guarded-statuses", REVIEW,
     "        self.guarded_statuses.clear();\n        self.known_bool.clear();", "        self.known_bool.clear();"),
    ("m90-review-condition-writes-before-a-status", REVIEW,
     ".filter(|(id, _, _)| !effects && self.witnesses.contains(*id))",
     ".filter(|(id, _, _)| self.witnesses.contains(*id))"),
    ("m91-summary-least-of-any-variable", REVIEW,
     "            && own.contains(id)\n            && nonneg_candidates.contains(id)", "            && nonneg_candidates.contains(id)"),
    ("m92-summary-least-counter-never-wraps", REVIEW,
     ".is_some_and(|ty| ty.lower_after_increments(0) == Some(0))", ".is_some()"),
    ("m93-summary-least-through-any-conversion", REVIEW,
     "to.is_unsigned() || IntType::of_spelling(&qual(inner))?.embeds(to)", "{ let _ = to; true }"),
    ("m94-summary-least-sum-in-any-type", REVIEW,
     ".is_some_and(|(addend, own)| {\n                                            own.is_unsigned() || addend.embeds(own)\n                                        })",
     ".is_some()"),
    ("m95-summary-least-past-assembly", REVIEW,
     "    if ends_values(body) {\n        return None;\n    }\n", ""),
    ("m96-summary-least-literal-unconverted", REVIEW,
     "let bound = if let Some(v) = stored_literal(expr) {", "let bound = if let Some(v) = signed_int_literal(expr) {"),
    ("m97-review-unsigned-comparison-read-as-exact", REVIEW,
     "    if unsigned(own) {\n        constant >= 0\n    } else {\n        matches!(op, RelationOp::Eq | RelationOp::Ne)\n    }\n",
     "    let _ = (unsigned(own), op, constant);\n    true\n"),
    ("m98-prefix-outlives-events", EVENTS,
     "        // Elements are any object the event reaches.\n        self.validated_prefixes.clear();\n", ""),
    ("m99-prefix-outlives-its-names", TOKENS,
     "            .retain(|pointer, (length, _)| pointer != var && length != var);",
     "            .retain(|pointer, (length, _)| pointer != var || length != var);"),
    ("m100-prefix-first-loop-may-store", PREFIX,
     "        || !keeps_memory(&effects(parts.body), state)\n", ""),
    ("m101-prefix-second-loop-may-store", PREFIX,
     "if parts.body_first || !keeps_memory(effects, entry) {", "if parts.body_first {"),
    ("m102-prefix-starts-anywhere", PREFIX,
     "        || !starts_at_zero(init, counter)\n", "        || !starts_at_zero(init, counter) && false\n"),
    ("m103-prefix-skips-any-constant", PREFIX,
     "tested.filter(|max| skipped <= *max)", "tested.filter(|_| skipped >= 0)"),
    ("m104-prefix-test-before-a-skip-counts", PREFIX,
     "                    tested = None;\n", ""),
    ("m105-prefix-skip-for-either-operand", PREFIX,
     ".try_fold(0, |most, one| Some(most.max(one?)));", ".flatten()\n                .max();"),
    ("m106-prefix-macro-jumps-unread", PREFIX,
     "        || hides_control(facts, parts.body)\n", ""),
    ("m107-prefix-inner-names-unread", PREFIX,
     "fn declares_inside(body: &[Token], name: &str) -> bool {\n",
     "fn declares_inside(body: &[Token], name: &str) -> bool {\n    if !body.is_empty() {\n        return false;\n    }\n"),
    ("m108-prefix-any-second-condition", PREFIX,
     "        && condition == [length.as_str(), \">\", \"0\"]\n",
     "        && condition.first() == Some(&length.as_str())\n"),
    ("m109-prefix-exposed-names", PREFIX,
     "    state.facts.survives(name, Event::Call) && !state.facts.unit.macro_mentions(name)",
     "    state.facts.survives(name, Event::Call) || !state.facts.unit.macro_mentions(name)"),
    ("m110-prefix-signed-elements", PREFIX,
     "            element.lo == Some(0)\n                && is_plain", "            element.lo != Some(1)\n                && is_plain"),
    ("m111-prefix-unknown-constant-skipped", PREFIX,
     "                    _ => known.1 = None,", "                    _ => {}"),
    ("m112-truth-value-under-a-mask", EVENTS,
     "        || !bitwise && comparison\n", "        || comparison\n"),
    ("m113-truth-value-of-a-negated-sum", EVENTS,
     "text_at(tokens, 0) == Some(\"!\") && is_unary_expression(tokens)", "text_at(tokens, 0) == Some(\"!\")"),
    ("m114-truth-value-macros-unread", EVENTS,
     ".expands_to(text, &mut BTreeSet::new(), &hides)",
     ".expands_to(text, &mut BTreeSet::new(), &|_| false)"),
    ("m115-truth-value-of-a-choice", EVENTS,
     "\"=\" | \"?\" | \",\" | \":\" | \"{\" | \";\" => return false,", "\"=\" | \"?\" | \",\" | \":\" | \"{\" | \";\" => 1,"),
    ("m116-value-casts-stripped", TOKENS,
     "} else if close >= 2 && slice[close - 1].text == \"*\" {", "} else if close >= 2 {"),
    ("m117-relation-outlives-its-base", EVENTS,
     "relation.retain(|k, v| k != name && v != name);", "relation.retain(|k, _| k != name);"),
    ("m118-relation-of-a-volatile", EVENTS,
     "relation.retain(|k, v| !facts.unstable(k) && !facts.unstable(v));", "relation.retain(|k, _| !facts.unstable(k));"),
    ("m119-relation-base-outlives-events", EVENTS,
     ".flat_map(|(key, value)| [key, value]),", ".map(|(key, _)| key),"),
    ("m120-generic-arms-may-differ", TOKENS,
     "                                        _ => all_ptr_within = false,\n", "                                        _ => {}\n"),
]

# Removing one of these alone changes no answer: with a control aimed at it,
# another check still refuses. They stay, and are listed as survivors.
SECOND_CHECKS = {
    "m37-review-saved-status-of-an-exposed-flag",
    "m40-review-bit-field-keeps-a-constant",
    "m42-review-decayed-member-not-exposed",
    "m51-review-out-range-of-a-volatile",
    "m55-review-condition-writes-before-a-guard",
    "m73-token-events-keep-elements",
    "m81-token-assignment-keeps-its-elements",
    "m90-review-condition-writes-before-a-status",
    "m97-review-unsigned-comparison-read-as-exact",
    "m107-prefix-inner-names-unread",
    "m109-prefix-exposed-names",
}

COMMAND = ["cargo", "test", "--offline", "-p", "qcore-c-gateway",
           "--lib", "--test", "array_index_invalidation", "--test", "array_index_facts",
           "--test", "out_param_on_return_writers_2", "--", "index_invalidation",
           "proves_no", "keeps_every", "measured_shapes", "every_control",
           # The word "keeps_every" is also in this leak test's name; it does not
           # read an index and fails on main 5a097ae38 by itself.
           "--skip", "a_null_constant_arena_is_the_heap_arm"]


def run(log):
    done = subprocess.run(COMMAND, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    text = done.stdout.replace(str(Path.cwd()), "<worktree>")
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))
    keep = [line for line in text.splitlines()
            if re.match(r"test |error|proved Safe|changed: |assertion|  left|thread ", line)]
    log.write_text("\n".join([" ".join(COMMAND), f"exit {done.returncode}", *keep]) + "\n")
    if "could not compile" in text:
        return "does-not-compile", failed
    return ("killed" if failed else "survived" if done.returncode == 0 else "error"), failed


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    wanted = sys.argv[2:]
    rows = []
    # --no-fail-fast so every failing test of a mutant is named.
    COMMAND.insert(2, "--no-fail-fast")
    status, failed = run(out / "baseline.log")
    if status != "survived":
        sys.exit(f"baseline is {status}: {failed}")
    for name, path, old, new in MUTANTS:
        if wanted and not any(name.startswith(w) for w in wanted):
            continue
        original = path.read_bytes()
        text = original.decode()
        if text.count(old) != 1:
            sys.exit(f"{name}: old text occurs {text.count(old)} times in {path}")
        try:
            path.write_text(text.replace(old, new))
            status, failed = run(out / f"{name}.log")
        finally:
            path.write_bytes(original)
        rows.append({"id": name, "file": str(path), "status": status, "failed": failed})
        print(name, status, failed, flush=True)
    if not wanted:
        (out / "summary.json").write_text(json.dumps(rows, indent=1) + "\n")
    bad = [row["id"] for row in rows if row["status"] != "killed"]
    print(f"{len(rows) - len(bad)} of {len(rows)} killed; not killed: {bad}")
    sys.exit(1 if set(bad) - SECOND_CHECKS else 0)


if __name__ == "__main__":
    main()
