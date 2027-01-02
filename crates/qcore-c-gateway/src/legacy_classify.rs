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

//! Card GATEWAY-ANALYSIS-PATH-OPTIMIZATION: the statement classifier
//! (ROUTE-MAP section 2.2): `classify_simple` and its guards, the typed
//! fallbacks of `classify_simple_unguarded`, the element, sub-object and
//! stepped routes and `classify_simple_base`.
//!
//! Moved verbatim from `legacy_c.rs` (only visibility widened to
//! `pub(super)` where the parent or a sibling module reads an item).

use super::*;

impl Parser<'_> {
    /// Classify one complete statement, then apply card
    /// **W43-DESCRIPTOR-RESOURCE-TRACKING**'s guard: a statement that reads a
    /// tracked descriptor is admitted only by an instruction that states that
    /// read's custody effect exactly
    /// ([`descriptor_custody::admits_descriptor_read`]), and a descriptor
    /// handed to a callee no declaration covers is refused. With no descriptor
    /// name in the body the guard is skipped, so every heap-only body keeps
    /// exactly the classification it had.
    ///
    /// Card **W45-PARENTHESISED-CALLEE** wraps it: an admitted statement that
    /// applies a call to a callee expression that is not a name refuses.
    ///
    /// Card **GAPO-RETURN-CORRECTNESS** (rule 15x): every guard that replaces
    /// an admission by a refusal hands back the whole probe state the
    /// admission moved ([`probe_state::ParserProbeState`]), not only the site
    /// and element counters, and the descriptor guard, which restored
    /// nothing, does too.
    pub(super) fn classify_simple(&mut self, tokens: &[Token]) -> LegacyInstruction {
        let instruction = self.classify_simple_recorded(tokens);
        // Card SCALAR-STATEMENT-FORMS: measurement only (feature
        // `scalar-form-census`, off by default).
        #[cfg(feature = "scalar-form-census")]
        if let LegacyInstruction::Unknown { description, .. } = &instruction {
            let texts = tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>();
            crate::scalar_form_census::record(
                &self.typed_path_function,
                tokens.first().map_or(0, |token| token.line),
                &texts,
                description,
                "classified",
                None,
            );
        }
        instruction
    }

    fn classify_simple_recorded(&mut self, tokens: &[Token]) -> LegacyInstruction {
        let saved = self.probe_state();
        let instruction = self.classify_simple_descriptors(tokens, &saved);
        let instruction = self.refuse_opaque_call(tokens, instruction, &saved);
        // Card CG25-RESOURCE-KINDS (rule 11v): a tracked in-place object is
        // custody, never data.
        let instruction = self.in_place_guard(tokens, instruction, &saved);
        // Rule 36a: only an old refusal in a complete checked caller.
        let instruction = self.self_init_call(tokens, instruction);
        let instruction = self.tracked_self_init_call(tokens, instruction);
        // Card CHAINED-ASSIGNMENT-INNER-DESTINATION (rule 5i, amended): an
        // admission that would drop a write inside an assigned value is
        // replaced by the refusal; a refusal stays itself.
        let instruction = self.chained_assignment_guard(tokens, instruction, &saved);
        // Card W45-FB-BACKLOG-CUSTODY, rule 4: an admission that hands an
        // iteration's protected node or element to a position that may unlink
        // or release it is replaced by the refusal; a refusal stays itself.
        if self.list_frames.is_empty() || matches!(instruction, LegacyInstruction::Unknown { .. }) {
            return instruction;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let Some(description) = self.list_iteration_refusal(&texts) else {
            return instruction;
        };
        self.restore_probe_state(&saved);
        LegacyInstruction::Unknown {
            description: description.to_owned(),
            writes: self.refused_writes(&texts),
        }
    }

    /// The W43 descriptor guard; a refusal of an admission hands back
    /// `saved` (rule 15x).
    pub(super) fn classify_simple_descriptors(
        &mut self,
        tokens: &[Token],
        saved: &probe_state::ParserProbeState,
    ) -> LegacyInstruction {
        let instruction = self.classify_simple_unguarded(tokens);
        let instruction = self.scalar_statement_alternative(tokens, instruction);
        if self.descriptor_names.is_empty() {
            return instruction;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let Some(read) =
            descriptor_custody::statement_reads_descriptor(&texts, &self.descriptor_names)
        else {
            return instruction;
        };
        if !descriptor_custody::admits_descriptor_read(&instruction, &self.descriptor_names) {
            if !matches!(instruction, LegacyInstruction::Unknown { .. }) {
                self.restore_probe_state(saved);
            }
            return LegacyInstruction::Unknown {
                description: format!(
                    "tracked descriptor `{read}` read by a custody-neutral scalar route is \
                     outside the resource projection"
                ),
                writes: self.refused_writes(&texts),
            };
        }
        if let LegacyInstruction::ContractCall {
            function,
            arguments,
            contract,
            nested,
            ..
        } = &instruction
            && let Some(callee) = std::iter::once((
                function.as_str(),
                arguments.as_slice(),
                contract.parameters.as_slice(),
            ))
            .chain(nested.iter().map(|nested| {
                (
                    nested.function.as_str(),
                    nested.arguments.as_slice(),
                    nested.contract.parameters.as_slice(),
                )
            }))
            // Card RETAINING-CALL-DESCRIPTOR-BORROW (generalising card FQ-34,
            // rule 12t): a retaining call carries its callee's minted name
            // (`qcore_retained__NAME`), which is never in `declared_callees`.
            // Resolve to the callee's own name only when the callee has a
            // retaining contract, is declared, and every tracked descriptor
            // argument sits at a declared `Borrowed` position (including
            // descriptor-retaining declarations such as `SSL_set_fd`, whose
            // descriptor position is `Borrowed` and decided by rule 12t).
            // Non-borrowed, variadic-tail, and undeclared/derived retaining
            // calls keep their minted name and refuse fail-closed.
            .map(|(callee, args, params)| {
                crate::retention_descriptor::guard_callee_name(
                    callee,
                    |declared| self.contracts.retaining_contract(declared).is_some(),
                    |declared| self.declared_callees.contains(declared),
                    crate::retention_descriptor::descriptor_arguments_borrowed(
                        args,
                        params,
                        |name| self.descriptor_names.contains(name),
                    ),
                )
            })
            .find(|callee| !self.declared_callees.contains(*callee))
        {
            self.restore_probe_state(saved);
            return LegacyInstruction::Unknown {
                description: format!(
                    "tracked descriptor `{read}` passed to `{callee}`, whose effect on it no \
                     declaration states"
                ),
                writes: self.refused_writes(&texts),
            };
        }
        instruction
    }

    /// Card **W43-DESCRIPTOR-RESOURCE-TRACKING**: the classifier the descriptor
    /// guard above wraps. Card W43-INDIRECT-ACCESS-GENERAL's typed-scalar route
    /// is inside the guard, so every instruction it admits is checked by
    /// [`descriptor_custody::admits_descriptor_read`] like any other.
    ///
    /// Card **W43-INDIRECT-ACCESS-GENERAL**: the statement classifier, with
    /// one route consulted only after the existing classifier has refused.
    ///
    /// The route is tried for exactly the refusals whose cause is the access
    /// itself — the lexical indirect-access gate, an unsupported assignment
    /// expression, an unrecognized destination, an unmodeled increment — and
    /// for a `*B` store the existing classifier named for an out-parameter
    /// slot. Every statement the existing classifier admits keeps its exact
    /// lowering, so the route can only replace a refusal (or an unsanctioned
    /// `*B` store, itself refused in transfer) by a statement whose own
    /// obligations the flow analysis then checks.
    /// Card **W43-INDEX-TRAVERSAL-FORMAL-STEP**: whether a recognised pointer
    /// step (`destination = source ± offset`) is permitted when `destination`
    /// is a formal parameter.
    ///
    /// A local destination is always permitted by this check. A formal
    /// destination is permitted ONLY when it is a self-step
    /// (`destination == source`) of a scalar-pointer formal with no entry
    /// custody or out-slot contract (`!fixed_formals`) whose AST body frame
    /// uses the formal exclusively in read-only observations and discarded
    /// self-steps (`read_only_formal`). Arbitrary reassignments to other
    /// pointers (`s = other + 1`), out-parameter formals, custody-taking
    /// formals, written-through formals, and released/escaped formals all
    /// remain strictly fail-closed (`false`).
    pub(super) fn formal_pointer_step_permitted(&self, destination: &str, source: &str) -> bool {
        if !self.formal_parameters.contains(destination) {
            return true;
        }
        // An unprotected, non-fixed formal (never dereferenced, never passed to
        // a resource call, no custody/out-slot contract) has no formal identity
        // to protect on a self-step (`s += k`); arbitrary reassignment to
        // another pointer (`s = other + k`) still refuses below.
        if destination == source
            && !self.protected_formals.contains(destination)
            && !self.fixed_formals.contains(destination)
        {
            return true;
        }
        destination == source
            && crate::index_traversal::formal_step_eligible(
                matches!(
                    self.typed_types
                        .pointer_kind(source)
                        .or_else(|| self.typed_types.step_pointer_kind(source)),
                    Some(crate::typed_field_access::PointerKind::Scalar)
                ),
                self.fixed_formals.contains(source),
                self.typed_positions_index().is_some_and(|index| {
                    crate::index_traversal::read_only_formal(&index.function, source)
                }),
            )
    }

    pub(super) fn classify_simple_unguarded(&mut self, tokens: &[Token]) -> LegacyInstruction {
        let instruction = self.classify_simple_base(tokens);
        // Card W43-INDEXED-RESOURCE-COLLECTIONS: an element store or release
        // the classifier refused, over a pointer-to-pointer base. The refusal
        // is carried as the node's fallback, byte for byte.
        if matches!(instruction, LegacyInstruction::Unknown { .. })
            && let Some(element) = self.element_statement(tokens, &instruction)
        {
            self.element_lowerings += 1;
            self.record_legacy_typed_parity(tokens, "indexed_element", &element);
            return element;
        }
        // Card W43-INDEX-TRAVERSAL / W43-INDEX-TRAVERSAL-FORMAL-STEP: the
        // formal-mutation gate refuses `q++` for every protected name, and
        // protection reaches a *local* through a copy (`q = p;` with `p` later
        // released). A step of a local changes no caller slot and no entry
        // identity: the flow rule derives `q` from its own binding and refuses
        // a step that would lose a live object's only name. A self-step of a
        // scalar-pointer formal (`s++`, `++s`, `s += k`, `s = s + k`) is
        // admitted only when `formal_pointer_step_permitted` holds (no out-slot
        // or custody contract, read-only scalar dereferences/comparisons and
        // discarded self-steps only). Every other formal and shape keeps the
        // gate.
        if let LegacyInstruction::Unknown { description, .. } = &instruction
            && description == FORMAL_MUTATION_REFUSAL
            && !contains_call(tokens)
            && !contains_braces(tokens)
        {
            let texts = tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>();
            if let Some(step) =
                crate::index_traversal::pointer_step(&texts, &self.typed_model, &self.typed_types)
                    .or_else(|| {
                        crate::index_traversal::pointer_step_untyped(
                            tokens,
                            &self.typed_model,
                            &self.typed_types,
                        )
                    })
                && ((!self.formal_parameters.contains(&step.destination)
                    && !self.formal_parameters.contains(&step.source))
                    || (self.formal_parameters.contains(&step.destination)
                        && self.formal_pointer_step_permitted(&step.destination, &step.source)))
            {
                let instruction = LegacyInstruction::PointerStep {
                    destination: step.destination,
                    source: step.source,
                    offset: step.offset,
                };
                self.record_legacy_typed_parity(tokens, "index_traversal", &instruction);
                return instruction;
            }
            return instruction;
        }
        let consulted = match &instruction {
            LegacyInstruction::Unknown { description, .. } => {
                TYPED_SCALAR_CONSULTED.contains(&description.as_str())
            }
            LegacyInstruction::Alias { destination, .. }
            | LegacyInstruction::Clear { destination } => is_indirect_place(destination),
            _ => false,
        };
        // Card W45-SUB-OBJECT-STORES: a sub-object store whose value is one
        // whole call; the typed routes below never read a call.
        if contains_call(tokens)
            && let Some(store) = self.sub_object_store_statement(tokens, &instruction)
        {
            self.record_legacy_typed_parity(tokens, "sub_object_store_call", &store);
            return store;
        }
        // Card K7-CTYPE-TABLE-READS: read-only `<ctype.h>` table scalar
        // observations in statements (`int ws = (*__ctype_b_loc())[c] & ...;`,
        // `out[i] = (*__ctype_tolower_loc())[x];`). Asked only after every
        // older route refused; `Reader::statement` admits only read-only table
        // subscripts and keeps writes, escapes and uncontracted calls refused.
        if matches!(instruction, LegacyInstruction::Unknown { .. })
            && !contains_braces(tokens)
            && crate::ctype_table_read::mentions_accessor(tokens)
            && let Some(typed) = self.typed_path_statement(tokens, &instruction)
        {
            return typed;
        }
        if !consulted || contains_call(tokens) || contains_braces(tokens) {
            return instruction;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let Some(plan) = crate::typed_field_access::typed_scalar_statement_tokens(
            tokens,
            &self.typed_model,
            &self.typed_types,
        ) else {
            // Card W44-INDIRECT-CHAIN-ACCESS: the same typed route with
            // record-pointer member chains as accesses, in the same position
            // and for the same refusals. See `crate::indirect_chain_access`.
            if let Some(mut chained) = crate::indirect_chain_access::chain_statement(
                &texts,
                &self.typed_model,
                &self.typed_types,
                &self.typed_bases,
            ) {
                super::bound_untracked_store_address_route::mark_scalar_chains(
                    self,
                    &mut chained.chains,
                );
                if crate::typed_access_path::parity_enabled() {
                    let new = self.typed_path_plan(tokens);
                    crate::typed_access_path::record_parity(
                        &self.typed_path_function,
                        tokens.first().map_or(0, |token| token.line),
                        &texts,
                        "chain",
                        Some((&chained.plan, &chained.chains)),
                        new.as_ref(),
                    );
                }
                return self.chain_access_instruction(chained, true);
            }
            // Card CG10-MEMBER-STORE-RETAINED-BY: when a statement is a rule-70
            // formal-retention store through an unrebound local alias and/or
            // object-pointer cast (`void *alias = q; c->next = (struct C *) alias;`),
            // admit it before `sub_object_store_statement` (which otherwise
            // claims typed pointer-member stores of local names and falls back
            // to the indirect-access refusal when the local is not a tracked
            // allocation).
            if matches!(&instruction, LegacyInstruction::Unknown { description, .. }
                if TYPED_SCALAR_CONSULTED.contains(&description.as_str()))
                && let Some(typed) = self.typed_path_statement(tokens, &instruction)
                && matches!(
                    &typed,
                    LegacyInstruction::PointerStore { store, .. }
                        if store.value == crate::member_store_retention::RETAINED
                )
            {
                return typed;
            }
            // Card W45-SUB-OBJECT-STORES: a sub-object store through a
            // resolved, typed base, after both typed access routes declined.
            if let Some(store) = self.sub_object_store_statement(tokens, &instruction) {
                self.record_legacy_typed_parity(tokens, "sub_object_store", &store);
                return store;
            }
            // Card W43-INDEX-TRAVERSAL / W43-INDEX-TRAVERSAL-FORMAL-STEP: a
            // statement that moves a declared pointer (`p++`, `p += k`,
            // `p = q + k`) is consulted in the same position and for the same
            // refusals, after the typed access route. It binds nothing new: the
            // flow analysis derives the result from the source's own binding
            // (see `LegacyInstruction::PointerStep`). When `destination` is a
            // formal parameter, `formal_pointer_step_permitted` enforces the
            // self-step, no-custody/out-slot, and read-only frame invariant.
            if matches!(instruction, LegacyInstruction::Unknown { .. })
                && let Some(step) = crate::index_traversal::pointer_step(
                    &texts,
                    &self.typed_model,
                    &self.typed_types,
                )
                .or_else(|| {
                    crate::index_traversal::pointer_step_untyped(
                        tokens,
                        &self.typed_model,
                        &self.typed_types,
                    )
                })
                && self.formal_pointer_step_permitted(&step.destination, &step.source)
            {
                let instruction = LegacyInstruction::PointerStep {
                    destination: step.destination,
                    source: step.source,
                    offset: step.offset,
                };
                self.record_legacy_typed_parity(tokens, "index_traversal", &instruction);
                return instruction;
            }
            // Card W43-INDEX-TRAVERSAL-STEP-UNTYPED: a clean declared scalar
            // counter step (`i++`, `++i`, `i--`, `--i`, `i += k`, `i -= k`)
            // when the stepped variable itself is cleanly typed as a
            // non-`volatile`, non-`_Atomic` scalar (including typedef'd
            // scalars and defining `enum` typedefs), even if an unrelated
            // sibling declaration made `FunctionTypes::is_readable()` false.
            // Descriptors and protected formals stay strictly refused.
            if matches!(instruction, LegacyInstruction::Unknown { .. })
                && let Some(destination) = crate::index_traversal::counter_step(
                    tokens,
                    &self.typed_model,
                    &self.typed_types,
                )
                && !self.descriptor_names.contains(&destination)
                && !self.protected_formals.contains(&destination)
            {
                let instruction = LegacyInstruction::ForgetScalar { destination };
                self.record_legacy_typed_parity(tokens, "index_traversal_counter", &instruction);
                return instruction;
            }
            // W46-ACCESS-PATH-STATEMENTS: only a residual access refusal
            // reaches Clang. Every established admitting shape route above
            // remains authoritative until its pinned parity is measured.
            if matches!(&instruction, LegacyInstruction::Unknown { description, .. }
                if TYPED_SCALAR_CONSULTED.contains(&description.as_str()))
                && let Some(typed) = self.typed_path_statement(tokens, &instruction)
            {
                return typed;
            }
            // Card OUT-PARAMETER-BODY-SUMMARY (rule 10k(5)): a `*B = V` store
            // the importer named for an out slot, after every lexical route
            // above declined, whose AST reading is a scalar store (the
            // destination's type a scalar, the owner-aware enum arm
            // included). Only that lowering replaces the store: a pointer
            // store, a refusal or a plan with no access keeps the out-slot
            // reading, which transfer refuses unless a contract sanctions it.
            if matches!(&instruction,
                    LegacyInstruction::Alias { destination, .. }
                    | LegacyInstruction::Clear { destination } if is_indirect_place(destination))
                && let Some(typed) = self.typed_path_statement(tokens, &instruction)
                && (matches!(typed, LegacyInstruction::IndirectScalarAccess { .. })
                    || (matches!(typed, LegacyInstruction::ForgetScalar { .. })
                        && texts.iter().any(|text| self.is_local_address_pointer(text))))
            {
                return typed;
            }
            return instruction;
        };
        // Card SCALAR-FORMS-LOCAL-ADDRESS-POINTER: when the lexical scalar
        // access plan names a verified frame-local scalar-address pointer
        // (`T *_vp = &_uva;`), defer to the Clang typed reader so `*_vp`
        // lowers to `_uva`'s own scalar place without a bogus `_vp` base or
        // pointer-write frame.
        if plan
            .bases
            .iter()
            .any(|base| self.is_local_address_pointer(base))
            && let Some(typed) = self.typed_path_statement(tokens, &instruction)
        {
            return typed;
        }
        if crate::typed_access_path::parity_enabled() {
            let new = self.typed_path_plan(tokens);
            crate::typed_access_path::record_parity(
                &self.typed_path_function,
                tokens.first().map_or(0, |token| token.line),
                &texts,
                "scalar",
                Some((&plan, &[])),
                new.as_ref(),
            );
        }
        let member_write =
            !plan.writes_through_pointer && plan.destination.is_none() && !plan.bases.is_empty();
        LegacyInstruction::IndirectScalarAccess {
            typed_alternative: None,
            alias_reads: plan
                .record_bases
                .iter()
                .filter_map(|base| self.read_alias(Some(base)))
                .collect(),
            bases: plan.bases,
            destination: plan.destination,
            // The statement's only writes are its typed destination: the
            // object `*B`/`B[I]` designates, never the slot of `B` itself, and
            // a declared scalar, which binds nothing. So every name whose slot
            // no other lvalue designates is spared, and every other binding is
            // poisoned exactly as the refusal's frame would have poisoned it.
            // (`may_write_names` would read `* p =` as a write of `p`, which is
            // right for an unparsed refusal and wrong for this parsed store.)
            frame: if plan.writes_through_pointer {
                Some(RefusedWrites::Sparing(self.frame_protected.clone()))
            } else if member_write {
                Some(RefusedWrites::MemberWrite)
            } else {
                None
            },
            chains: Vec::new(),
            borrowed_destination: false,
            readback: None,
        }
    }

    /// Card **W45-SUB-OBJECT-STORES**: a statement the lexical gate refused as
    /// a store into a sub-object, read through a resolved, typed base; see
    /// [`sub_object_store`]. Consulted only for exactly the gate's refusal,
    /// only after every older route declined, and never for a statement that
    /// reads a tracked descriptor (a descriptor is custody, never data: the
    /// store keeps its refusal byte for byte). `None` keeps the refusal.
    pub(super) fn sub_object_store_statement(
        &mut self,
        tokens: &[Token],
        instruction: &LegacyInstruction,
    ) -> Option<LegacyInstruction> {
        let LegacyInstruction::Unknown { description, .. } = instruction else {
            return None;
        };
        if !(description == "indirect memory access is outside the resource projection"
            || description == "unrecognized assignment destination")
            || contains_braces(tokens)
        {
            return None;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !self.descriptor_names.is_empty()
            && descriptor_custody::statement_reads_descriptor(&texts, &self.descriptor_names)
                .is_some()
        {
            return None;
        }
        let (equal, operator) = crate::typed_field_access::statement_assignment(&texts)?;
        let left = &texts[..equal - operator];
        let right = &texts[equal + 1..];
        let destination = sub_object_store::read_destination(
            left,
            &self.typed_model,
            &self.typed_types,
            &self.sub_object_roots,
        )
        .ok()?;
        // Card W45-SUB-OBJECT-STORE-PREFIX: a `void *` cast root is admitted
        // only over a never-bound (untracked) base, preserving rule 11j's
        // refusal of views over tracked `void *` identities.
        if destination.prefix == sub_object_store::RootPrefix::VoidCast
            && !self.typed_bases.never_bound(destination.root_name())
        {
            return None;
        }
        if operator > 0 && destination.member != sub_object_store::MemberKind::Scalar {
            return None;
        }
        // Card W45-SUB-OBJECT-STORE-MEMBER-UNRESOLVED: for incomplete records
        // newly admitted by per-member resolution, defer bound-root scalar
        // stores to `typed_path_statement` when it already handles them so
        // bound-untracked root refusal diagnostics (e.g. rule 118) stay pinned.
        let root_is_incomplete = matches!(
            self.typed_types.declared_type(destination.root_name()),
            Some(
                crate::typed_field_access::DeclaredType::RecordPointer(tag)
                    | crate::typed_field_access::DeclaredType::Record(tag)
            ) if !self.typed_model.record_definition_is_complete(tag)
        );
        if root_is_incomplete
            && destination.member == sub_object_store::MemberKind::Scalar
            && !self.typed_bases.never_bound(destination.root_name())
            && self.typed_path_statement(tokens, instruction).is_some()
        {
            return None;
        }
        let mut chains = Vec::new();
        if !destination.links.is_empty() {
            let root = destination.root_name().to_owned();
            chains.push(crate::indirect_chain_access::AccessChain {
                root_never_bound: self.typed_bases.never_bound(&root),
                root_bound_untracked: false,
                root_untracked_only: false,
                root,
                dereferenced_root: destination.base.is_some(),
                links: destination.links.clone(),
                member: destination.place.clone(),
            });
        }
        let syntax = match sub_object_store::read_value(
            right,
            destination.member,
            &self.typed_model,
            &self.typed_types,
        ) {
            Ok(syntax) => syntax,
            Err(_) if destination.member == sub_object_store::MemberKind::Scalar => {
                // Card W45-SUB-OBJECT-STORE-CHAIN: admit scalar chains on the
                // RHS too, attaching their W44 link obligations.
                let extension = |t: &[&str], i: usize| {
                    crate::indirect_chain_access::scalar_chain_end(
                        t,
                        i,
                        &self.typed_model,
                        &self.typed_types,
                    )
                };
                let mut plan = crate::typed_field_access::typed_scalar_value_with(
                    right,
                    &self.typed_model,
                    &self.typed_types,
                    &extension,
                )?;
                let rhs_chains = crate::indirect_chain_access::scalar_chains(
                    right,
                    &self.typed_model,
                    &self.typed_types,
                    &self.typed_bases,
                );
                for chain in rhs_chains.iter().filter(|chain| chain.dereferenced_root) {
                    if !plan.bases.contains(&chain.root) {
                        plan.bases.push(chain.root.clone());
                    }
                }
                chains.extend(rhs_chains);
                sub_object_store::ValueSyntax::Scalar(plan.bases)
            }
            Err(_) if destination.local_array => {
                // Card W45-LOCAL-POINTER-ARRAY-STORE: admit non-owning pointer
                // member reads (`ctx->owner`, `ins->pu->name`, `ctx->stage`)
                // and string-literal ternaries into a function-local pointer
                // array, attaching all W43/W44 base and chain obligations.
                let (rhs_bases, rhs_chains) = sub_object_store::read_local_pointer_array_rhs(
                    right,
                    &self.typed_model,
                    &self.typed_types,
                    &self.sub_object_roots,
                    &self.typed_bases,
                )?;
                chains.extend(rhs_chains);
                sub_object_store::ValueSyntax::Scalar(rhs_bases)
            }
            Err(_) if destination.member == sub_object_store::MemberKind::Pointer => {
                // Card W45-SUB-OBJECT-STORE-VALUE-SHAPES: admit non-owning
                // pointer-member reads (`x->f = y->g`) and pointer + scalar
                // offset arithmetic (`w->op_limit = w->op + len`,
                // `w->end = buf + len`), checking all W43/W44 base and
                // non-tracking obligations at transfer time.
                let shape = sub_object_store::read_pointer_value_shape(
                    right,
                    &self.typed_model,
                    &self.typed_types,
                    &self.sub_object_roots,
                    &self.typed_bases,
                    &self.formal_parameters,
                )?;
                chains.extend(shape.chains);
                sub_object_store::ValueSyntax::PointerExpr {
                    bases: shape.bases,
                    untracked_places: shape.untracked_places,
                }
            }
            Err(_) => return None,
        };
        if matches!(syntax, sub_object_store::ValueSyntax::Call(_))
            && destination.member == sub_object_store::MemberKind::Scalar
            && !self.typed_bases.never_bound(destination.root_name())
            && destination.place.contains('.')
        {
            return None;
        }
        if root_is_incomplete
            && destination.member == sub_object_store::MemberKind::Pointer
            && destination.base.is_some()
            && (matches!(
                syntax,
                sub_object_store::ValueSyntax::Name(_)
                    | sub_object_store::ValueSyntax::PointerExpr { .. }
            ) || !super::value_connective_route::idle())
        {
            return None;
        }
        let (value, value_bases) = match syntax {
            sub_object_store::ValueSyntax::PointerExpr {
                bases,
                untracked_places,
            } => (
                sub_object_store::StoredValue::PointerExpr { untracked_places },
                bases,
            ),
            sub_object_store::ValueSyntax::Scalar(bases) if destination.local_array => {
                (sub_object_store::StoredValue::Untracked, bases)
            }
            sub_object_store::ValueSyntax::Scalar(bases) => (
                sub_object_store::StoredValue::Scalar {
                    bases: bases.clone(),
                },
                bases,
            ),
            sub_object_store::ValueSyntax::Untracked => {
                (sub_object_store::StoredValue::Untracked, Vec::new())
            }
            // A formal's pointer is the caller's object: storing it into a
            // record hands that object on in a way no summary mode states
            // (the derived summary would call the formal borrowed), so the
            // store keeps its refusal. A function-local pointer array
            // (`destination.local_array`) is stack storage, not a caller
            // record, and still runs `stores_no_identity` at transfer time.
            sub_object_store::ValueSyntax::Name(name)
                if !destination.local_array && self.formal_parameters.contains(&name) =>
            {
                return None;
            }
            sub_object_store::ValueSyntax::Name(name) => {
                (sub_object_store::StoredValue::Name(name), Vec::new())
            }
            sub_object_store::ValueSyntax::Call(length) => {
                let line = tokens.first().map_or(0, |token| token.line);
                let mut rewritten = vec![
                    Token {
                        text: sub_object_store::STORE_TEMPORARY.to_owned(),
                        line,
                        separated_sign: false,
                        offset: None,
                    },
                    Token {
                        text: "=".to_owned(),
                        line,
                        separated_sign: false,
                        offset: None,
                    },
                ];
                rewritten.extend(tokens[tokens.len() - length..].iter().cloned());
                let saved = self.probe_state();
                let call = self.classify_simple_base(&rewritten);
                // A call whose every parameter is borrowed and whose result
                // carries no custody. Every other call keeps the refusal.
                let admitted = matches!(
                    &call,
                    LegacyInstruction::ContractCall {
                        function,
                        destination: Some(temporary),
                        contract,
                        nested,
                        aggregate_reads,
                        aggregate_addresses,
                        ..
                    } if temporary == sub_object_store::STORE_TEMPORARY
                        && nested.is_empty()
                        && aggregate_reads.is_empty()
                        && aggregate_addresses.is_empty()
                        && crate::pointer_store_static_call::contract_is_static_none(
                            contract,
                            function,
                            self.contracts,
                        )
                );
                if !admitted {
                    self.restore_probe_state(&saved);
                    return None;
                }
                (
                    sub_object_store::StoredValue::Call(Box::new(call)),
                    Vec::new(),
                )
            }
        };
        // Card W44-CHAIN-BOUND-ROOT: populate `root_bound_untracked` on
        // dereferenced chains in sub-object store destinations and RHS values.
        super::bound_untracked_store_address_route::mark_scalar_chains(self, &mut chains);
        Some(LegacyInstruction::SubObjectStore {
            alias_read: self.read_alias(destination.base.as_deref()),
            destination,
            value,
            value_bases,
            fallback: Box::new(instruction.clone()),
            chains,
        })
    }

    /// Card **W44-INDIRECT-CHAIN-ACCESS**: the typed access an admitted chain
    /// statement or condition lowers to — card W43-INDIRECT-ACCESS-GENERAL's
    /// instruction, built exactly as `classify_simple_unguarded` builds it,
    /// with the chains' link obligations attached. `statement` selects the
    /// write frame, which a condition never has.
    pub(super) fn chain_access_instruction(
        &self,
        chained: crate::indirect_chain_access::ChainPlan,
        statement: bool,
    ) -> LegacyInstruction {
        let plan = chained.plan;
        LegacyInstruction::IndirectScalarAccess {
            typed_alternative: None,
            alias_reads: plan
                .record_bases
                .iter()
                .filter_map(|base| self.read_alias(Some(base)))
                .collect(),
            bases: plan.bases,
            destination: plan.destination,
            frame: (statement && plan.writes_through_pointer)
                .then(|| RefusedWrites::Sparing(self.frame_protected.clone())),
            chains: chained.chains,
            borrowed_destination: false,
            readback: None,
        }
    }

    /// Card **W43-INDEX-TRAVERSAL**: a refused statement that is one typed
    /// scalar access over the old value of a pointer it steps (`*p++ = c`,
    /// `c = *p++`) or of an index it steps (`buf[n++] = c`), lowered to the
    /// access followed by the step or the index's forgotten fact — the order C
    /// sequences them in. Consulted only for the refusals the typed access
    /// route is consulted for, and only for a statement carrying no call and
    /// no brace; see [`crate::index_traversal::stepped_access`] for the shape.
    /// `None` keeps the refusal.
    pub(super) fn stepped_access(
        &self,
        tokens: &[Token],
        instruction: &LegacyInstruction,
    ) -> Option<Vec<LegacyInstruction>> {
        let LegacyInstruction::Unknown { description, .. } = instruction else {
            return None;
        };
        let gated = description == FORMAL_MUTATION_REFUSAL;
        if !(gated || TYPED_SCALAR_CONSULTED.contains(&description.as_str()))
            || contains_call(tokens)
            || contains_braces(tokens)
        {
            return None;
        }
        let (plan, effects) = crate::index_traversal::stepped_access_tokens(
            tokens,
            &self.typed_model,
            &self.typed_types,
        )?;
        // Past the formal-mutation gate only when nothing the statement writes
        // is a formal: every step and forget names a local, and so does the
        // scalar destination. A write through a formal's object is not a
        // write of the formal.
        if gated
            && (effects.iter().any(|effect| match effect {
                crate::index_traversal::TraversalEffect::Step(step) => {
                    self.formal_parameters.contains(&step.destination)
                }
                crate::index_traversal::TraversalEffect::Forget(name) => {
                    self.formal_parameters.contains(name)
                }
            }) || plan
                .destination
                .as_ref()
                .is_some_and(|name| self.formal_parameters.contains(name)))
        {
            return None;
        }
        let member_write =
            !plan.writes_through_pointer && plan.destination.is_none() && !plan.bases.is_empty();
        let mut sequence = vec![LegacyInstruction::IndirectScalarAccess {
            typed_alternative: None,
            alias_reads: plan
                .record_bases
                .iter()
                .filter_map(|base| self.read_alias(Some(base)))
                .collect(),
            bases: plan.bases,
            destination: plan.destination,
            // Exactly the typed route's frame: the access writes only its
            // typed destination, and the steps below write only their names.
            frame: if plan.writes_through_pointer {
                Some(RefusedWrites::Sparing(self.frame_protected.clone()))
            } else if member_write {
                Some(RefusedWrites::MemberWrite)
            } else {
                None
            },
            chains: Vec::new(),
            borrowed_destination: false,
            readback: None,
        }];
        sequence.extend(effects.into_iter().map(|effect| match effect {
            crate::index_traversal::TraversalEffect::Step(step) => LegacyInstruction::PointerStep {
                destination: step.destination,
                source: step.source,
                offset: step.offset,
            },
            crate::index_traversal::TraversalEffect::Forget(name) => {
                LegacyInstruction::ForgetScalar { destination: name }
            }
        }));
        Some(sequence)
    }

    /// Card **W43-INDEX-TRAVERSAL-STEP-COMPUTED**: lower a refused pointer
    /// step (`p += E`, `p -= E`, `p = q ± E`, `T *p = q ± E`, or
    /// address-of-subscript formation `end = &buf[E]`) whose offset `E` is:
    /// - a plain scalar value (for `&buf[E]`),
    /// - a typed scalar access (`hdr->len`, `arr[i]`), or
    /// - a contracted custody-free `ResourceReturnMode::None` scalar call
    ///   (`strlen(s)`, `measure(ctx)`) whose parameters are all `Borrowed`,
    ///
    /// emitting the offset's own dereference/call obligations BEFORE the
    /// pointer step's derived-binding update. Any uncontracted, held,
    /// withdrawn, or custody-transferring offset call, or any formal mutation
    /// outside the read-only formal self-step rule, returns `None` so the
    /// original refusal stays untouched.
    pub(super) fn computed_pointer_step_statement(
        &mut self,
        tokens: &[Token],
        line: usize,
        instruction: &LegacyInstruction,
    ) -> Option<Statement> {
        let LegacyInstruction::Unknown { .. } = instruction else {
            return None;
        };
        if contains_braces(tokens) {
            return None;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !self.descriptor_names.is_empty()
            && descriptor_custody::statement_reads_descriptor(&texts, &self.descriptor_names)
                .is_some()
        {
            return None;
        }
        let plan = crate::index_traversal::computed_pointer_step(
            tokens,
            &self.typed_model,
            &self.typed_types,
        )?;
        if !self.formal_pointer_step_permitted(&plan.destination, &plan.source) {
            return None;
        }
        let step_instruction = LegacyInstruction::PointerStep {
            destination: plan.destination,
            source: plan.source,
            offset: plan.offset,
        };
        let mut sequence = match plan.offset_kind {
            crate::index_traversal::ComputedOffsetKind::PlainScalar => Vec::new(),
            crate::index_traversal::ComputedOffsetKind::TypedScalarAccess(access) => {
                vec![LegacyInstruction::IndirectScalarAccess {
                    typed_alternative: None,
                    alias_reads: access
                        .record_bases
                        .iter()
                        .filter_map(|base| self.read_alias(Some(base)))
                        .collect(),
                    bases: access.bases,
                    destination: None,
                    frame: None,
                    chains: Vec::new(),
                    borrowed_destination: false,
                    readback: None,
                }]
            }
            crate::index_traversal::ComputedOffsetKind::DirectCall {
                callee,
                call_start,
                call_end,
            } => {
                let contract = self.contracts.contract(callee)?;
                if !crate::pointer_store_static_call::contract_is_static_none(
                    contract,
                    callee,
                    self.contracts,
                ) {
                    return None;
                }
                let call_tokens = &tokens[call_start..call_end];
                let saved = self.probe_state();
                let classified = self.classify_simple(call_tokens);
                let call_seq = match classified {
                    LegacyInstruction::ContractCall { .. } => vec![classified],
                    ref refused if return_call_access::is_gate_refusal(refused) => self
                        .call_argument_access(call_tokens, refused)
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                let call_ok = matches!(
                    call_seq.last(),
                    Some(LegacyInstruction::ContractCall {
                        function,
                        destination: None,
                        contract,
                        produced_sites,
                        aggregate_consumed,
                        nested,
                        container: None,
                        retention: None,
                        ..
                    }) if function == callee
                        && produced_sites.is_empty()
                        && aggregate_consumed.is_empty()
                        && nested.is_empty()
                        && crate::pointer_store_static_call::contract_is_static_none(
                            contract,
                            function,
                            self.contracts,
                        )
                );
                if !call_ok {
                    self.restore_probe_state(&saved);
                    return None;
                }
                call_seq
            }
        };
        sequence.push(step_instruction);
        if sequence.len() == 1 {
            Some(Statement::Instruction(
                sequence.into_iter().next().expect("non-empty"),
                line,
            ))
        } else {
            Some(Statement::Block(
                sequence
                    .into_iter()
                    .map(|instruction| Statement::Instruction(instruction, line))
                    .collect(),
            ))
        }
    }

    /// Card **W43-INDEX-TRAVERSAL-COMPUTED-POINTER-ACCESS**: statement-fallback
    /// entry point for [`Self::stepped_access`] plus stores of a custody-free
    /// contracted scalar call (`*(p++) = f(x)`, `*p++ = f(x)`, `B[i++] = f(x)`,
    /// `*(p + i) = f(x)`, `*(p - 1) = f(x)`).
    ///
    /// A call RHS is admitted only when:
    /// 1. The RHS (under optional enclosing parentheses) is a single direct
    ///    call `callee(args...)` carrying no step (`++`/`--`) or nested `=`;
    /// 2. The LHS is a stepped or typed scalar access (never a plain variable,
    ///    never a pointer-valued store, never `volatile`/`_Atomic` or `union`),
    ///    with no formal mutated under `FORMAL_MUTATION_REFUSAL` and no stepped
    ///    name mentioned in the RHS (C11 6.5p2 sequencing);
    /// 3. `callee` classifies as a `ContractCall` with strictly
    ///    `StaticNone` contract (`ResourceReturnMode::None`, all parameters
    ///    `Borrowed`, no custody-transferring side clauses), keeping every
    ///    argument's liveness and non-null obligations.
    pub(super) fn stepped_access_statement(
        &mut self,
        tokens: &[Token],
        instruction: &LegacyInstruction,
    ) -> Option<Vec<LegacyInstruction>> {
        if !contains_call(tokens) {
            return self.stepped_access(tokens, instruction);
        }
        let LegacyInstruction::Unknown { description, .. } = instruction else {
            return None;
        };
        let gated = description == FORMAL_MUTATION_REFUSAL;
        if !(gated
            || TYPED_SCALAR_CONSULTED.contains(&description.as_str())
            || description.starts_with("resource call"))
            || contains_braces(tokens)
        {
            return None;
        }
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !self.descriptor_names.is_empty()
            && descriptor_custody::statement_reads_descriptor(&texts, &self.descriptor_names)
                .is_some()
        {
            return None;
        }
        // Locate top-level simple `=` (not `==`, `!=`, `<=`, `>=`, or compound).
        let mut depth = 0usize;
        let mut equal_pos = None;
        for (index, &text) in texts.iter().enumerate() {
            match text {
                "(" | "[" => depth += 1,
                ")" | "]" => depth = depth.checked_sub(1)?,
                "=" if depth == 0 => {
                    let prev = index.checked_sub(1).map(|i| texts[i]);
                    let next = texts.get(index + 1).copied();
                    if next == Some("=")
                        || matches!(
                            prev,
                            Some(
                                "=" | "!"
                                    | "<"
                                    | ">"
                                    | "+"
                                    | "-"
                                    | "*"
                                    | "/"
                                    | "%"
                                    | "&"
                                    | "|"
                                    | "^"
                            )
                        )
                    {
                        return None;
                    }
                    equal_pos = Some(index);
                    break;
                }
                _ => {}
            }
        }
        let equal = equal_pos?;
        let left_tokens = &tokens[..equal];
        let mut right_tokens = &tokens[equal + 1..];
        if left_tokens.is_empty() || right_tokens.is_empty() || contains_call(left_tokens) {
            return None;
        }
        // Strip enclosing parentheses and leading scalar casts `(char)` around the RHS call.
        loop {
            if right_tokens.len() >= 2 && right_tokens[0].text == "(" {
                let mut d = 0usize;
                let mut close_idx = None;
                for (i, tok) in right_tokens.iter().enumerate() {
                    match tok.text.as_str() {
                        "(" => d += 1,
                        ")" => {
                            d = d.checked_sub(1)?;
                            if d == 0 {
                                close_idx = Some(i);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let close = close_idx?;
                if close + 1 == right_tokens.len() {
                    right_tokens = &right_tokens[1..right_tokens.len() - 1];
                    continue;
                }
                let cast_inner = right_tokens[1..close]
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<Vec<_>>();
                if !cast_inner.is_empty() && self.typed_model.scalar_type_name(&cast_inner) {
                    right_tokens = &right_tokens[close + 1..];
                    continue;
                }
            }
            break;
        }
        // Verify RHS is a single direct call `callee(args...)` with no steps.
        if right_tokens.len() < 3
            || !is_identifier(&right_tokens[0].text)
            || right_tokens[1].text != "("
            || right_tokens.last().map(|t| t.text.as_str()) != Some(")")
            || Token::contains_step(right_tokens)
        {
            return None;
        }
        {
            let mut d = 0usize;
            for (i, tok) in right_tokens[1..].iter().enumerate() {
                match tok.text.as_str() {
                    "(" => d += 1,
                    ")" => {
                        d = d.checked_sub(1)?;
                        if d == 0 && i + 2 != right_tokens.len() {
                            return None;
                        }
                    }
                    "=" => return None,
                    _ => {}
                }
            }
            if d != 0 {
                return None;
            }
        }
        // Validate the LHS as a stepped or typed scalar access by substituting
        // a neutral scalar literal `0` for the call RHS.
        let line = tokens.first().map_or(0, |token| token.line);
        let mut synthetic = Vec::with_capacity(left_tokens.len() + 2);
        synthetic.extend_from_slice(left_tokens);
        synthetic.push(Token {
            text: "=".to_owned(),
            line,
            separated_sign: false,
            offset: None,
        });
        synthetic.push(Token {
            text: "0".to_owned(),
            line,
            separated_sign: false,
            offset: None,
        });
        let (plan, effects) = if let Some((plan, effects)) =
            crate::index_traversal::stepped_access_tokens(
                &synthetic,
                &self.typed_model,
                &self.typed_types,
            ) {
            (plan, effects)
        } else if !gated {
            let plan = crate::typed_field_access::typed_scalar_statement_tokens(
                &synthetic,
                &self.typed_model,
                &self.typed_types,
            )?;
            (plan, Vec::new())
        } else {
            return None;
        };
        // Only indirect scalar stores (never plain scalar variable destinations).
        if plan.destination.is_some() || plan.bases.is_empty() {
            return None;
        }
        // Enforce formal-mutation gate and C11 6.5p2 sequencing on stepped names.
        for effect in &effects {
            let stepped_name = match effect {
                crate::index_traversal::TraversalEffect::Step(step) => step.destination.as_str(),
                crate::index_traversal::TraversalEffect::Forget(name) => name.as_str(),
            };
            if gated && self.formal_parameters.contains(stepped_name) {
                return None;
            }
            if right_tokens.iter().any(|t| t.text == stepped_name) {
                return None;
            }
        }
        // Classify the RHS call through the ordinary classifier and require a
        // strictly custody-free `StaticNone` contract.
        let mut rewritten_call = Vec::with_capacity(right_tokens.len() + 2);
        rewritten_call.push(Token {
            text: sub_object_store::STORE_TEMPORARY.to_owned(),
            line,
            separated_sign: false,
            offset: None,
        });
        rewritten_call.push(Token {
            text: "=".to_owned(),
            line,
            separated_sign: false,
            offset: None,
        });
        rewritten_call.extend_from_slice(right_tokens);
        let saved = self.probe_state();
        let mut call = self.classify_simple_base(&rewritten_call);
        let admitted = matches!(
            &call,
            LegacyInstruction::ContractCall {
                function,
                destination: Some(temporary),
                contract,
                nested,
                aggregate_reads,
                aggregate_addresses,
                ..
            } if temporary == sub_object_store::STORE_TEMPORARY
                && nested.is_empty()
                && aggregate_reads.is_empty()
                && aggregate_addresses.is_empty()
                && crate::pointer_store_static_call::contract_is_static_none(
                    contract,
                    function,
                    self.contracts,
                )
        );
        if !admitted {
            self.restore_probe_state(&saved);
            return None;
        }
        if let LegacyInstruction::ContractCall { destination, .. } = &mut call {
            *destination = None;
        }
        let member_write =
            !plan.writes_through_pointer && plan.destination.is_none() && !plan.bases.is_empty();
        let mut sequence = vec![
            call,
            LegacyInstruction::IndirectScalarAccess {
                typed_alternative: None,
                alias_reads: plan
                    .record_bases
                    .iter()
                    .filter_map(|base| self.read_alias(Some(base)))
                    .collect(),
                bases: plan.bases,
                destination: plan.destination,
                frame: if plan.writes_through_pointer {
                    Some(RefusedWrites::Sparing(self.frame_protected.clone()))
                } else if member_write {
                    Some(RefusedWrites::MemberWrite)
                } else {
                    None
                },
                chains: Vec::new(),
                borrowed_destination: false,
                readback: None,
            },
        ];
        sequence.extend(effects.into_iter().map(|effect| match effect {
            crate::index_traversal::TraversalEffect::Step(step) => LegacyInstruction::PointerStep {
                destination: step.destination,
                source: step.source,
                offset: step.offset,
            },
            crate::index_traversal::TraversalEffect::Forget(name) => {
                LegacyInstruction::ForgetScalar { destination: name }
            }
        }));
        Some(sequence)
    }

    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: the syntactic premises of
    /// every element operation. The base is declared `T **BASE` at every
    /// declaration and is a slot no other lvalue designates (so no callee can
    /// rebind it); a named index is a declared integer with the same slot
    /// premise, and a `name++` index is additionally a counter that cannot
    /// wrap. Everything flow-sensitive is decided by `transfer`.
    pub(super) fn element_premises(
        &self,
        base: &str,
        index: &crate::indexed_collection::IndexSpelling,
    ) -> bool {
        self.element_index_premises(base, index)
            && self.collection_types.pointer_collection_base(base)
    }

    pub(super) fn descriptor_element_premises(
        &self,
        base: &str,
        index: &crate::indexed_collection::IndexSpelling,
    ) -> bool {
        self.element_index_premises(base, index)
            && self.collection_types.descriptor_collection_base(base)
    }

    fn element_index_premises(
        &self,
        base: &str,
        index: &crate::indexed_collection::IndexSpelling,
    ) -> bool {
        use crate::indexed_collection::IndexSpelling;
        // W43-DESCRIPTOR-RESOURCE-TRACKING integration: an index that may hold
        // a tracked descriptor would be read as custody-neutral data.
        let neutral = |name: &str| !self.descriptor_names.contains(name);
        self.frame_protected.contains(base)
            && neutral(base)
            && match index {
                IndexSpelling::Literal(_) => true,
                IndexSpelling::Name(name) => {
                    self.collection_types.integer(name).is_some()
                        && self.frame_protected.contains(name)
                        && neutral(name)
                }
                IndexSpelling::PostIncrement(name) => {
                    self.collection_types.counter(name)
                        && self.frame_protected.contains(name)
                        && neutral(name)
                }
            }
    }

    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: lower a refused
    /// `BASE[INDEX] = CALL(...)`, `BASE[INDEX] = NULL` or `RELEASE(BASE[INDEX])`.
    ///
    /// The call is classified by the ordinary classifier with the element
    /// place renamed to a plain temporary, so every premise of a contracted
    /// call — the declared-ABI and literal-premise withdrawals, the borrowed
    /// actuals, the nested-call rule — is the one it always was. Only an
    /// acquiring call whose every parameter is `Borrowed`, or a
    /// one-parameter release with no result, is taken; anything else keeps
    /// the refusal, with the site counter restored.
    pub(super) fn element_statement(
        &mut self,
        tokens: &[Token],
        fallback: &LegacyInstruction,
    ) -> Option<LegacyInstruction> {
        use crate::indexed_collection::IndexSpelling;
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        // W43-DESCRIPTOR-RESOURCE-TRACKING integration: a statement that reads
        // a tracked descriptor keeps the classifier's refusal, which the
        // descriptor guard then sees exactly as it did before this card.
        if !self.descriptor_names.is_empty()
            && descriptor_custody::statement_reads_descriptor(&texts, &self.descriptor_names)
                .is_some()
        {
            return None;
        }
        let line = tokens.first().map_or(0, |token| token.line);
        let synthetic = |text: &str| Token {
            text: text.to_owned(),
            line,
            separated_sign: false,
            offset: None,
        };
        if let Some(((base, index), value)) = crate::indexed_collection::store_statement(&texts) {
            let is_pointer_base = self.element_premises(&base, &index);
            let is_descriptor_base =
                !is_pointer_base && self.descriptor_element_premises(&base, &index);
            if !is_pointer_base && !is_descriptor_base {
                return None;
            }
            if let IndexSpelling::PostIncrement(counter) = &index
                && value.contains(&counter.as_str())
            {
                return None;
            }
            let place = crate::indexed_collection::place_spelling(&base, &index.term());
            let (call, source) = if (is_pointer_base
                && crate::indexed_collection::is_null_value(value))
                || (is_descriptor_base && crate::indexed_collection::is_sentinel_value(value))
            {
                (None, None)
            } else if is_pointer_base
                && let Some(name) = crate::indexed_collection::named_store_value(value)
            {
                // Card W43-COLLECTION-NAME-STORE: admit `v[i] = p` into
                // `ElementStore`; transfer time validates that `p` is a
                // single live, non-aliased, frame-acquired pointer-carried
                // identity and falls back to `fallback` otherwise.
                (None, Some(name))
            } else {
                let mut rewritten = vec![synthetic(ELEMENT_TEMPORARY), synthetic("=")];
                rewritten.extend(tokens[texts.len() - value.len()..].iter().cloned());
                let saved = self.probe_state();
                let mut instruction = self.classify_simple_base(&rewritten);
                let admitted = matches!(
                    &instruction,
                    LegacyInstruction::ContractCall {
                        destination: Some(destination),
                        contract,
                        ..
                    } if destination == ELEMENT_TEMPORARY
                        && matches!(contract.result, ResourceReturnMode::Owned { .. })
                        // Card W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS:
                        // pointer collections admit pointer-carried owned kinds
                        // (Heap, Stream, Directory, ...; not Reference);
                        // descriptor collections admit integer-carried Descriptor.
                        && if is_pointer_base {
                            contract.result_kind.carrier()
                                == qcore_schemas::contract::ResourceCarrier::Pointer
                                && contract.result_kind != ResourceKind::Reference
                        } else {
                            contract.result_kind == ResourceKind::Descriptor
                        }
                        && contract
                            .parameters
                            .iter()
                            .all(|mode| matches!(mode, ResourceParameterMode::Borrowed))
                );
                if !admitted {
                    self.restore_probe_state(&saved);
                    return None;
                }
                if let LegacyInstruction::ContractCall { destination, .. } = &mut instruction {
                    *destination = Some(place);
                }
                (Some(Box::new(instruction)), None)
            };
            return Some(LegacyInstruction::ElementStore {
                base,
                index,
                call,
                source,
                fallback: Box::new(fallback.clone()),
            });
        }
        let (callee, (base, index)) = crate::indexed_collection::release_statement(&texts)?;
        let is_pointer_base = self.element_premises(&base, &index);
        let is_descriptor_base =
            !is_pointer_base && self.descriptor_element_premises(&base, &index);
        if !is_pointer_base && !is_descriptor_base {
            return None;
        }
        let rewritten = [
            synthetic(&callee),
            synthetic("("),
            synthetic(ELEMENT_TEMPORARY),
            synthetic(")"),
        ];
        let saved = self.probe_state();
        let instruction = self.classify_simple_base(&rewritten);
        self.restore_probe_state(&saved);
        let LegacyInstruction::ContractCall {
            function,
            destination: None,
            arguments,
            contract,
            nested,
            ..
        } = instruction
        else {
            return None;
        };
        let [ResourceParameterMode::Released { nullable }] = contract.parameters.as_slice() else {
            return None;
        };
        // Card W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS: pointer
        // collections admit pointer-carried release kinds; descriptor
        // collections admit integer-carried Descriptor releases. Cross-kind
        // mismatches (e.g. `fclose` on a heap element or `free` on a stream
        // element) are checked against the slot's recorded kind in transfer.
        let release_kind = contract.parameter_kind(0);
        let kind_carrier_ok = if is_pointer_base {
            release_kind.carrier() == qcore_schemas::contract::ResourceCarrier::Pointer
                && release_kind != ResourceKind::Reference
        } else {
            release_kind == ResourceKind::Descriptor
        };
        if !kind_carrier_ok {
            return None;
        }
        (function == callee
            && arguments == [Some(ELEMENT_TEMPORARY.to_owned())]
            && matches!(contract.result, ResourceReturnMode::None)
            && nested.is_empty())
        .then(|| LegacyInstruction::ElementRelease {
            base,
            index,
            callee,
            nullable: *nullable,
            kind: release_kind,
            fallback: Box::new(fallback.clone()),
        })
    }

    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS** & **W43-COLLECTION-LOOP-SHAPES**:
    /// validate the bound premises for a counted `for` or `while` loop (`index`
    /// and `bound`), returning `(bound_name, member_bound)` for body checking.
    #[allow(clippy::type_complexity)]
    fn counted_bound_premises<'a>(
        &self,
        index: &str,
        bound: &'a crate::indexed_collection::BoundSpelling,
        condition_supported: bool,
        condition_access_present: bool,
    ) -> Option<(Option<&'a str>, Option<(&'a str, &'a str)>)> {
        if !self.frame_protected.contains(index) {
            return None;
        }
        match bound {
            crate::indexed_collection::BoundSpelling::Name(name) => {
                if !condition_supported
                    || !self.frame_protected.contains(name)
                    || !self.collection_types.counted(index, bound)
                {
                    return None;
                }
                Some((Some(name.as_str()), None))
            }
            crate::indexed_collection::BoundSpelling::Literal(_) => {
                if !condition_supported || !self.collection_types.counted(index, bound) {
                    return None;
                }
                Some((None, None))
            }
            crate::indexed_collection::BoundSpelling::Member { base, field } => {
                if !condition_access_present
                    || !self.frame_protected.contains(base)
                    || !self.collection_types.member_field_immutable(field)
                {
                    return None;
                }
                let Some(crate::typed_field_access::DeclaredType::RecordPointer(tag)) =
                    self.typed_types.declared_type(base)
                else {
                    return None;
                };
                let bound_class = self.typed_model.integer_field(tag, field)?;
                if !self.collection_types.counted_member(index, bound_class) {
                    return None;
                }
                Some((None, Some((base.as_str(), field.as_str()))))
            }
        }
    }

    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS** & **W43-COLLECTION-LOOP-SHAPES**:
    /// whether a `for` loop is a counted loop whose exit leaves
    /// `INDEX = max(0, BOUND)`: the header spells `INDEX = 0; INDEX < BOUND;
    /// INDEX++` (with `BOUND` a literal, a plain scalar, or an immutable
    /// record-pointer member `S->F`), the init and increment clauses were
    /// lowered to exactly `INDEX = 0` and a forget of `INDEX`, both names are
    /// declared integers whose slot no other lvalue designates, an unsigned
    /// index cannot wrap before the bound, and the body neither writes either
    /// name nor leaves or enters except through the header.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn counted_loop(
        &self,
        init: Option<&(LegacyInstruction, usize)>,
        condition: &[Token],
        increment: &[Token],
        lowered_increment: Option<&(LegacyInstruction, usize)>,
        condition_supported: bool,
        condition_access_present: bool,
        body: &[Token],
    ) -> Option<(String, crate::indexed_collection::Term)> {
        let texts = |tokens: &[Token]| {
            tokens
                .iter()
                .map(|token| token.text.clone())
                .collect::<Vec<_>>()
        };
        let (condition_texts, increment_texts, body_texts) =
            (texts(condition), texts(increment), texts(body));
        let (Some((LegacyInstruction::Clear { destination }, _)), Some((step, _))) =
            (init, lowered_increment)
        else {
            return None;
        };
        let init_view = [destination.as_str(), "=", "0"];
        let condition_view = condition_texts
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let increment_view = increment_texts
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let (index, bound) = crate::indexed_collection::counted_header(
            &init_view,
            &condition_view,
            &increment_view,
        )?;
        if index != *destination
            || !matches!(step, LegacyInstruction::ForgetScalar { destination } if *destination == index)
        {
            return None;
        }
        let (bound_name, member_bound) = self.counted_bound_premises(
            &index,
            &bound,
            condition_supported,
            condition_access_present,
        )?;
        let body_view = body_texts.iter().map(String::as_str).collect::<Vec<_>>();
        crate::indexed_collection::body_keeps_exit_equation_with_options(
            &body_view,
            &index,
            bound_name,
            member_bound,
            true,
        )
        .then(|| (index.clone(), bound.term()))
    }

    /// Card **W43-COLLECTION-LOOP-SHAPES**: whether a `while` loop is a
    /// counted loop `while (INDEX < BOUND) { ...; INDEX++; }`. Requires
    /// `INDEX = 0` at loop entry (enforced flow-sensitively by
    /// `CountedLoopEntry`), refuses `continue` (which would skip `INDEX++`),
    /// and replaces the trailing `ForgetScalar { destination: INDEX }` with
    /// `CountedLoopStep { index }`.
    pub(super) fn counted_while_loop(
        &self,
        condition: &[Token],
        condition_supported: bool,
        condition_access_present: bool,
        body_tokens: &[Token],
        body: &mut [Statement],
    ) -> Option<(String, crate::indexed_collection::Term)> {
        let condition_view: Vec<&str> = condition.iter().map(|t| t.text.as_str()).collect();
        let (index, bound) = crate::indexed_collection::counted_while_condition(&condition_view)?;
        let (bound_name, member_bound) = self.counted_bound_premises(
            &index,
            &bound,
            condition_supported,
            condition_access_present,
        )?;
        let body_view: Vec<&str> = body_tokens.iter().map(|t| t.text.as_str()).collect();
        let prefix = crate::indexed_collection::strip_trailing_while_increment(&body_view, &index)?;
        if !crate::indexed_collection::body_keeps_exit_equation_with_options(
            prefix,
            &index,
            bound_name,
            member_bound,
            false,
        ) {
            return None;
        }
        if !replace_trailing_forget_with_step(body, &index) {
            return None;
        }
        Some((index, bound.term()))
    }

    /// Card **W43-COLLECTION-LOOP-SHAPES**: whether a `while` loop is a
    /// decrementing release sweep `while (INDEX-- > 0) { ... }`.
    pub(super) fn decrement_while_loop(
        &self,
        condition: &[Token],
        body_tokens: &[Token],
    ) -> Option<String> {
        let condition_view: Vec<&str> = condition.iter().map(|t| t.text.as_str()).collect();
        let index = crate::indexed_collection::decrement_while_condition(&condition_view)?;
        if !self.frame_protected.contains(&index) || !self.collection_types.decrement_index(&index)
        {
            return None;
        }
        let body_view: Vec<&str> = body_tokens.iter().map(|t| t.text.as_str()).collect();
        crate::indexed_collection::body_keeps_exit_equation_with_options(
            &body_view, &index, None, None, false,
        )
        .then_some(index)
    }

    /// Card **W43-COLLECTION-AUTOMATIC-AND-DESCRIPTOR-ARRAYS**: an `if`
    /// condition testing one element of a descriptor collection (`int *fds` or
    /// `int fds[N]`) against the `-1` / `0` validity boundary.
    pub(super) fn descriptor_element_condition(
        &self,
        condition: &[Token],
    ) -> Option<(String, crate::indexed_collection::IndexSpelling, bool)> {
        if self.opaque_callee(condition) {
            return None;
        }
        let texts = condition
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let ((base, index), true_is_invalid) =
            crate::indexed_collection::descriptor_validity_condition(&texts)?;
        self.descriptor_element_premises(&base, &index)
            .then_some((base, index, true_is_invalid))
    }

    /// Card **W43-INDEXED-RESOURCE-COLLECTIONS**: a refused `if` condition that
    /// tests one element of a pointer collection base against the null
    /// constant.
    pub(super) fn element_condition(
        &self,
        condition: &[Token],
    ) -> Option<(String, crate::indexed_collection::IndexSpelling, bool)> {
        // Card W45-PARENTHESISED-CALLEE.
        if self.opaque_callee(condition) {
            return None;
        }
        let texts = condition
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let ((base, index), true_is_null) = crate::indexed_collection::null_condition(&texts)?;
        self.element_premises(&base, &index)
            .then_some((base, index, true_is_null))
    }

    pub(super) fn classify_simple_base(&mut self, tokens: &[Token]) -> LegacyInstruction {
        // Retain the enclosing function and subsequent cleanup, but never
        // mistake nested initializers or GNU statement expressions for a
        // single modeled call/assignment. Their custody effects are unknown.
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        // Card W45-FB-BACKLOG-CUSTODY: an element statement expression
        // (`container_of`) over list memory is rule 3's, before the braces
        // refuse it.
        if let Some(instruction) = self.list_element_binding(&texts) {
            return instruction;
        }
        if contains_braces(tokens) {
            return LegacyInstruction::Unknown {
                description: "braced initializer, expression, or declaration is not modeled".into(),
                // A GNU statement expression's inner statements are inside this
                // same token run — `consume_to_semicolon` tracks delimiters —
                // so the mention set covers them too.
                writes: self.refused_writes(&texts),
            };
        }
        // Card W44-FIRST-EQUAL-IS-A-COMPARISON: locate only the first top-level
        // simple assignment `=`, skipping comparisons (`==`, `!=`, `<=`, `>=`),
        // compound assignments (`+=`, `-=`, ..., `<<=`, `>>=`), and tokens
        // inside `(...)`, `[...]`, `{...}` (mirroring
        // `publication::simple_assignment`).
        let assignment = top_level_simple_assignment(&texts);
        let mentions_formal = texts
            .iter()
            .any(|name| self.protected_formals.contains(*name));
        // TOKENIZER-NEGATIVE-OPERAND-DECREMENT: a same-sign pair is a step
        // unless the tokenizer saw white space or a comment between the two
        // signs (`a - -2000`); synthetic tokens keep the pair a step.
        let has_increment = tokens.windows(2).any(Token::is_step_pair);
        let mut expression_depth = 0usize;
        let nested_assignment = texts.iter().enumerate().any(|(index, text)| match *text {
            "(" | "[" | "{" => {
                expression_depth += 1;
                false
            }
            ")" | "]" | "}" => {
                expression_depth = expression_depth.saturating_sub(1);
                false
            }
            "=" => expression_depth > 0 && is_assignment_equal(&texts, index),
            _ => false,
        });
        if mentions_formal && (has_increment || nested_assignment) {
            return LegacyInstruction::Unknown {
                description: FORMAL_MUTATION_REFUSAL.into(),
                writes: self.refused_writes(&texts),
            };
        }
        // Resource places currently use names, without lexical binding IDs.
        // A local declaration must not reuse a formal's entry custody or Out
        // slot. Conservatively reject ambiguous declaration prefixes too;
        // initializer references to a formal remain outside this prefix.
        let declaration = &texts[..assignment.unwrap_or(texts.len())];
        let declaration_like = declaration.first().is_some_and(|first| {
            DECLARATION_SPECIFIERS.contains(first)
                || (is_identifier(first)
                    && declaration.get(1).is_some_and(|second| {
                        is_identifier(second)
                            || *second == "*"
                            || (*second == "("
                                && declaration.get(2) == Some(&"*")
                                // Rule 89: unless Clang reads a call.
                                && self.paren_star_declarator(tokens))
                    }))
        });
        let mut nesting = 0usize;
        let mut initializer = false;
        let mut may_shadow_formal = false;
        let mut top_level_comma = false;
        if declaration_like {
            for text in &texts {
                match *text {
                    "(" | "[" => nesting += 1,
                    ")" | "]" => nesting = nesting.saturating_sub(1),
                    "=" if nesting == 0 => initializer = true,
                    "," if nesting == 0 => {
                        initializer = false;
                        top_level_comma = true;
                    }
                    name if !initializer && self.formal_parameters.contains(name) => {
                        may_shadow_formal = true;
                    }
                    _ => {}
                }
            }
        }
        if may_shadow_formal {
            // JUMPED-SHADOW-FORMAL-READINGS hook (rule 86): recorded for the
            // entry guard.
            self.shadow_guard_refused.set(true);
            return LegacyInstruction::Unknown {
                description: "local declaration may shadow a formal resource identity".into(),
                writes: self.refused_writes(&texts),
            };
        }
        // AOM-POISON-NOOP-INCREMENT: even a custody-neutral scalar write
        // must forget its old value. Otherwise `n = 0; n++; if (n)` drops
        // a reachable branch. Admit only a complete unary statement over a
        // declared scalar; nested writes and pointer arithmetic stay refused.
        if has_increment {
            let expression = Token::strip_parentheses(tokens);
            let operand = if expression.len() >= 2 && Token::is_step_pair(&expression[..2]) {
                Some(&expression[2..])
            } else if expression.len() >= 2
                && Token::is_step_pair(&expression[expression.len() - 2..])
            {
                Some(&expression[..expression.len() - 2])
            } else {
                None
            };
            if let Some([name]) = operand.map(Token::strip_parentheses)
                && crate::typed_field_access::is_scalar_initializer(
                    name.text.as_str(),
                    &["1"],
                    &self.typed_model,
                    &self.typed_types,
                )
            {
                return LegacyInstruction::ForgetScalar {
                    destination: name.text.clone(),
                };
            }
            // Pure-borrowed variadic data-tail call (e.g. `printf("[%zd] ", cnt++)`)
            // whose only increment/decrement is a single unary step on a declared
            // non-formal scalar: the call transfers no custody and forgets that
            // scalar's value fact.
            if let Some(scalar) = self.variadic_data_call_scalar_increment(tokens) {
                return LegacyInstruction::ForgetScalar {
                    destination: scalar,
                };
            }
            return LegacyInstruction::Unknown {
                description: "unmodeled increment or decrement expression".into(),
                writes: self.refused_writes(&texts),
            };
        }
        // Card CG22-INLINE-FNPTR-LOCAL-DECLARATION: a local declared with an
        // inline function-pointer declarator (`void (*f)(void *) = 0;`,
        // `int (*cb)(int);`, `void (*f)(void *) = g;`) is not a call to its
        // leading type keyword (`void`/`int`/etc.). Lower custody-neutral
        // initializers to `NoOp`; refuse any other initializer fail-closed.
        if !nested_assignment
            && let Some(instruction) = self.inline_fnptr_local_decl(tokens, &texts, assignment)
        {
            return instruction;
        }
        // Fixed scalar queries are data, but their numerical result is not
        // modeled. Overwrite any old scalar/null fact with OpaqueValue rather
        // than leaving it stale or binding the predicate's marker as a value.
        if let Some(equal) = assignment
            && let Some(destination) = direct_assignment_destination(&texts[..equal])
            && let Some(right) = crate::type_query::scalar_operands(
                &texts[equal + 1..],
                &self.typed_model,
                &self.typed_types,
            )
            && !right.contains(&"=")
            && !Token::contains_step(&tokens[equal + 1..])
            && crate::typed_field_access::is_scalar_initializer(
                &destination,
                &right,
                &self.typed_model,
                &self.typed_types,
            )
        {
            return LegacyInstruction::OpaqueValue {
                destination,
                alias_read: None,
            };
        }
        // W42-INDIRECT-ACCESS: the bounded counterpart of the scalar-field
        // no-op below.  A base this function may bind cannot be erased under
        // premise 8; lower it to an explicit instruction so transfer can
        // require the identity to be settled and live at this program point.
        if !contains_call(tokens)
            && let Some(base) = crate::typed_field_access::scalar_member_store_base_tokens(
                tokens,
                &self.typed_model,
                &self.typed_types,
            )
        {
            let instruction = LegacyInstruction::ScalarMemberStore {
                typed_alternative: None,
                base: base.to_owned(),
                alias_read: self.read_alias(Some(base)),
            };
            self.record_legacy_typed_parity(tokens, "scalar_member_store", &instruction);
            return instruction;
        }
        // Frame-interior custody (`QCore.FrameInteriorCustody`):
        // - `*out_buf = mp_sbuf.data;` moves a tracked frame-container
        //   interior owned member into a declared `Out` formal slot.
        // - `*out_size = mp_sbuf.size;` stores a scalar member of a local
        //   automatic struct through a borrowed scalar-pointer formal
        //   (placed before `scalar_field_noop` so an untracked scalar-pointer
        //   formal is not routed into a bound-pointer alias check).
        if let Some(equal) = assignment
            && !contains_call(tokens)
            && let ["*", lhs] = &texts[..equal]
            && let [container, ".", member] = &texts[equal + 1..]
            && is_identifier(lhs)
            && is_identifier(container)
            && is_identifier(member)
            && self.typed_positions_index().is_some_and(|index| {
                super::in_place_custody::one_automatic_object(&index.function, container)
            })
        {
            if self.own_out_formals.contains(*lhs) {
                let site = self.next_site;
                self.next_site += 1;
                return LegacyInstruction::InteriorMoveOut {
                    container: (*container).to_owned(),
                    member: (*member).to_owned(),
                    destination: format!("*{lhs}"),
                    site,
                };
            }
            let rhs_is_scalar_field = matches!(
                self.typed_types.declared_type(container),
                Some(crate::typed_field_access::DeclaredType::Record(tag))
                    if self.typed_model.scalar_field(tag, member)
            );
            if self.formal_parameters.contains(*lhs)
                && self.typed_types.scalar_element(lhs).is_some()
                && rhs_is_scalar_field
            {
                return LegacyInstruction::NoOp;
            }
        }
        // Frame-interior custody (`QCore.FrameInteriorCustody`):
        // `buf = sbuf.data;` moves a tracked frame-container interior owned
        // member into a local pointer variable (e.g. `tokens_to_msgpack`
        // returning `buf` after `msgpack_sbuffer_init(&sbuf)`).
        if let Some(equal) = assignment
            && !contains_call(tokens)
            && let [lhs] = &texts[..equal]
            && let [container, ".", member] = &texts[equal + 1..]
            && is_identifier(lhs)
            && is_identifier(container)
            && is_identifier(member)
            && self.typed_types.may_bind(lhs)
            && self.is_interior_limited_move_out(container, member)
        {
            let site = self.next_site;
            self.next_site += 1;
            return LegacyInstruction::InteriorMoveOut {
                container: (*container).to_owned(),
                member: (*member).to_owned(),
                destination: (*lhs).to_owned(),
                site,
            };
        }
        // One typed exception to the lexical indirect-access gate below: a
        // direct scalar-field access whose declared types make it
        // custody-neutral. Scalar destinations still lose their old facts. The whitelist is
        // conjunctive and every one of its premises is checked against
        // declarations read from this same translation unit; see
        // [`crate::typed_field_access`]. It runs after the formal-mutation and
        // shadowing gates, which still govern, and never for a statement
        // carrying a call, whose own rules continue to apply.
        if !contains_call(tokens)
            && let Some(bases) = crate::typed_field_access::scalar_field_noop_pointer_bases(
                &texts,
                &self.typed_model,
                &self.typed_types,
            )
        {
            let effect = self.scalar_effect(tokens);
            let destination = match &effect {
                LegacyInstruction::ForgetScalar { destination } => Some(destination.clone()),
                _ => None,
            };
            let instruction = match effect {
                LegacyInstruction::NoOp | LegacyInstruction::ForgetScalar { .. } => {
                    LegacyInstruction::IndirectScalarAccess {
                        typed_alternative: None,
                        alias_reads: bases
                            .iter()
                            .filter_map(|base| self.read_alias(Some(base)))
                            .collect(),
                        bases,
                        destination,
                        frame: None,
                        chains: Vec::new(),
                        borrowed_destination: false,
                        readback: None,
                    }
                }
                other => other,
            };
            self.record_legacy_typed_parity(tokens, "scalar_field_noop", &instruction);
            return instruction;
        }
        // O04/C02-P: the borrowed pointer-field actuals of a contracted call,
        // and an assignment whose whole right-hand side is one admitted direct
        // member read. Both are *reads*; the destination side of the lexical
        // gate below is untouched, which is what keeps such a place from ever
        // being bound. See [`crate::borrowed_actual`].
        //
        // Card FQ-05 (RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT, gateway rule
        // 74va): every C02-P admitted `ROOT -> ...` actual records `ROOT` for
        // family S's base obligation on the resulting `ContractCall`; a `.`
        // record-value read records nothing, and any unexpected spelling
        // declines fail-closed.
        let mut borrowed_actuals = Vec::new();
        let mut borrowed_actual_bases = Vec::new();
        let mut push_c02p_actuals =
            |spans: Vec<(usize, usize)>, target: &mut Vec<(usize, usize)>| {
                for (start, end) in spans {
                    let Some(slice) = texts.get(start..end) else {
                        continue;
                    };
                    match crate::borrowed_actual::borrowed_actual_base(slice) {
                        crate::borrowed_actual::BorrowedActualBase::Value => {
                            target.push((start, end));
                        }
                        crate::borrowed_actual::BorrowedActualBase::Root(root) => {
                            target.push((start, end));
                            if !borrowed_actual_bases.iter().any(|known| known == root) {
                                borrowed_actual_bases.push(root.to_owned());
                            }
                        }
                        crate::borrowed_actual::BorrowedActualBase::Declined => {}
                    }
                }
            };
        push_c02p_actuals(
            crate::borrowed_actual::borrowed_actual_spans(
                &texts,
                self.contracts,
                &self.typed_model,
                &self.typed_types,
                &self.typed_bases,
            ),
            &mut borrowed_actuals,
        );
        // O04-READ-BOUND: the complementary read half of B08's premise set — a
        // whole `Borrowed` actual `BASE - > FIELD` on an aggregate base *this*
        // body bound. Its span leaves the lexical gate exactly as a C02-P
        // borrowed actual does; unlike one, it names a place the projection
        // binds, so [`transfer`] revalidates it flow-sensitively before the call
        // takes effect. The call index is this function's own `find_call`
        // result, so the arguments read here are exactly the arguments the
        // `ContractCall` below will read.
        let bound_reads = find_call(&texts).map_or_else(Vec::new, |(call_index, _)| {
            crate::aggregate_store::bound_read_actuals(
                &texts,
                call_index,
                self.contracts,
                &self.typed_model,
                &self.typed_types,
                &self.store_bases,
            )
        });
        borrowed_actuals.extend(bound_reads.iter().map(|read| (read.start, read.end)));
        // O04-B09B10: the member-address half of the same premise set — a whole
        // `Borrowed` actual `& BASE - > FIELD` whose member is declared with no
        // `*`. Its span leaves the lexical gate exactly as a bound read does;
        // when the base is one this body bound, [`transfer`] additionally
        // requires the aggregate to be live here. See
        // [`crate::aggregate_store::member_address_actuals`].
        let member_addresses = find_call(&texts).map_or_else(Vec::new, |(call_index, _)| {
            crate::aggregate_store::member_address_actuals(
                &texts,
                call_index,
                self.contracts,
                &self.typed_model,
                &self.typed_types,
                &self.store_bases,
                &self.typed_bases,
            )
        });
        borrowed_actuals.extend(
            member_addresses
                .iter()
                .map(|address| (address.start, address.end)),
        );
        // Card NEIGHBOURS-CHAINED-TAIL: an actual beyond the declared parameter
        // vector of a callee whose declaration carries
        // `resource_variadic_data_tail()`, when that actual is exactly one
        // admitted bounded typed access chain. Its span leaves the lexical gate
        // exactly as a C02-P borrowed actual does, and for the same reason: the
        // premises are the same predicate over the same declaration facts, and
        // the position is decided by the callee's declaration alone. Without
        // this the gate reports `indirect memory access` before
        // `tail_arguments_are_data` is ever consulted, which is the state card
        // NEIGHBOURS measured at `flb_input_chunk.c` L19581.
        //
        // Exempting the span is never on its own an admission: the tail rule
        // below still requires EVERY tail actual of this call to be data, so a
        // sibling actual carrying a tracked identity still refuses the whole
        // statement.
        let tail_accesses = find_call(&texts).map_or_else(Vec::new, |(call_index, function)| {
            let Some(contract) = self.contracts.contract(function) else {
                return Vec::new();
            };
            call_argument_spans(&texts, call_index).map_or_else(Vec::new, |spans| {
                crate::variadic_nested::tail_access_spans(
                    &texts,
                    &spans,
                    contract.parameters.len(),
                    self.variadic_tails.contains(function),
                    &self.typed_model,
                    &self.typed_types,
                    &self.typed_bases,
                )
            })
        });
        push_c02p_actuals(tail_accesses, &mut borrowed_actuals);
        // Card CONSTRUCTOR-RESIDUALS: an outer argument that is exactly a
        // dereference of an admitted nested call's result — `errno`, spelled
        // `(*__errno_location ())` after preprocessing. Its span leaves the
        // lexical gate exactly as a C02-P borrowed actual does; the decision is
        // [`crate::variadic_nested::admitted_nested_calls`]' own, premises N1-N10,
        // and exempting the span is never on its own an admission: the nested
        // rule below is consulted again and still governs the statement.
        let dereferenced = find_call(&texts).map_or_else(Vec::new, |(call_index, function)| {
            let Some(contract) = self.contracts.contract(function) else {
                return Vec::new();
            };
            let Some(spans) = call_argument_spans(&texts, call_index) else {
                return Vec::new();
            };
            let mut found = crate::variadic_nested::dereferenced_argument_spans(
                &texts,
                call_index,
                &spans,
                contract,
                self.variadic_tails.contains(function),
                self.contracts,
                &self.typed_model,
                &self.typed_types,
                &self.typed_bases,
            );
            if found.is_empty() {
                found = super::nested_call_route::borrowed_view_argument_spans(
                    &texts,
                    call_index,
                    &spans,
                    contract,
                    self.variadic_tails.contains(function),
                    self.contracts,
                    &self.typed_model,
                    &self.typed_types,
                    &self.typed_bases,
                );
            }
            found
        });
        borrowed_actuals.extend(dereferenced);
        // Card W44-INDIRECT-CALL-ARGUMENT-ACCESS: the whole actuals the call
        // argument rule admitted for this statement, when no route above
        // already exempted them. Empty outside that rule's probe.
        let admitted_arguments = self.admitted_argument_spans(&texts, &borrowed_actuals);
        borrowed_actuals.extend(admitted_arguments);
        // Card SLOT-MOVE-AND-INTERIOR-BORROW: a cast slot address such as
        // `(void **) &native` at a declared `slot_move` / `derived_outs`
        // position is decided by `slot_operands`, not the lexical `*` gate.
        // Likewise, a C-style pointer cast `(const uint8_t *)buffer` of a plain
        // variable at a declared `Borrowed` position converts the pointer's
        // type without dereferencing memory (C11 6.3.2.3p7) and preserves
        // `buffer` as the borrowed place for transfer checking.
        if let Some((call_index, function)) = find_call(&texts)
            && let Some(spans) = call_argument_spans(&texts, call_index)
        {
            let contract = self.contracts.contract(function);
            for (index, (start, end)) in spans.into_iter().enumerate() {
                let is_borrowed_cast = contract.is_some_and(|c| {
                    matches!(
                        c.parameters.get(index),
                        Some(ResourceParameterMode::Borrowed)
                    )
                }) && cast_place(&texts[start..end])
                    .is_some_and(|place| !place.contains(['.', '[', '*']) && !place.contains("->"));
                let is_borrowed_record =
                    self.is_borrowed_record_actual(function, index, &texts[start..end]);
                let is_borrowed_offset =
                    self.is_borrowed_pointer_offset(function, index, &texts[start..end]);
                if self.slot_address(function, index, &texts[start..end])
                    || is_borrowed_cast
                    || is_borrowed_record
                    || is_borrowed_offset
                {
                    borrowed_actuals.push((start, end));
                }
            }
        }
        if let Some(equal) = assignment
            && !contains_call(tokens)
            && let Some(destination) = direct_assignment_destination(&texts[..equal])
            && !destination.contains(['.', '[', '*'])
            && !destination.contains("->")
            && crate::borrowed_actual::is_opaque_field_read(
                &texts[equal + 1..],
                &self.typed_model,
                &self.typed_types,
                &self.typed_bases,
            )
        {
            // Rule 119 (card R135-3): on the derived-return CFG only, preserve
            // the base of `local = root->field;` so a subsequent
            // `return local->member;` traces back to `root`.
            if self.admit_derived_returns
                && destination != return_call::RETURN_RESULT_PLACE
                && let Some(shape) =
                    super::derived_member_return::parse_return_shape(&texts[equal + 1..])
                && matches!(
                    shape.kind,
                    super::derived_member_return::DerivedMemberKind::Member1
                )
            {
                return LegacyInstruction::IndirectScalarAccess {
                    typed_alternative: None,
                    alias_reads: self.read_alias(Some(&shape.base)).into_iter().collect(),
                    bases: vec![shape.base],
                    destination: Some(destination),
                    frame: None,
                    chains: Vec::new(),
                    borrowed_destination: true,
                    readback: None,
                };
            }
            return LegacyInstruction::OpaqueValue {
                destination,
                alias_read: self.read_alias(texts.get(equal + 1).copied()),
            };
        }
        // O00 blocker B08: one destination shape leaves the lexical gate — a
        // single `->` selection naming an admitted member of a local aggregate
        // pointer this body acquired. Every premise is typed and checked
        // against declarations from this same token stream; see
        // [`crate::aggregate_store`]. The *value* side is classified below and
        // the aggregate's liveness is required flow-sensitively by [`transfer`].
        let admitted_store = assignment.and_then(|equal| {
            let store = crate::aggregate_store::admitted_store(
                &texts[..equal],
                &self.store_bases,
                &self.typed_model,
                &self.typed_types,
            )?;
            // The importer's own canonical place must be exactly the admitted
            // one, or the destination this statement writes is not the one the
            // premises were checked against.
            (direct_assignment_destination(&texts[..equal]).as_deref() == Some(&store.place))
                .then_some(store)
        });
        // Card W44-COLLECTION-ALLOCATION: a `sizeof` dereference operand whose
        // type cannot be variably modified is never evaluated (C11 6.5.3.4p2),
        // so the gate below sees it as the scalar marker. Only for a statement
        // whose first call is an ordinary callee; everything after the gate
        // reads the original tokens. Empty (the gate unchanged) otherwise.
        let unevaluated = if find_call(&texts)
            .is_some_and(|(_, callee)| !TYPE_OPERATORS.contains(&callee))
        {
            let mut spans = crate::sizeof_operand::unevaluated_spans(&texts, &self.sizeof_operands);
            // Card CG08-CASTS-AND-TYPE-QUERIES (rule 11b): operands Clang
            // shows unevaluated join the lexically admitted ones.
            let confirmed = self.clang_unevaluated_spans(tokens, &spans);
            spans.extend(confirmed);
            spans.sort_unstable();
            spans
        } else {
            Vec::new()
        };
        let gate_view = |from: usize| {
            if unevaluated.is_empty() {
                outside_spans(&texts, &borrowed_actuals, from)
            } else {
                crate::sizeof_operand::gate_view(&texts, &borrowed_actuals, &unevaluated, from)
            }
        };
        // Explicit Out stores remain a separate modeled instruction. Reading
        // through a pointer, member or subscript has no heap/liveness model and
        // must never disappear into scalar NoOp or borrowed-call argument erasure.
        //
        // A compound assignment (`*pp += n`) is read here as an assignment
        // too, its destination judged by the checks below the gate; only the
        // simple-assignment forms bind `assignment` itself.
        let gate_assignment = assignment.or_else(|| top_level_assignment(&texts));
        let unsupported_access = if let Some(equal) = gate_assignment {
            let destination = direct_assignment_destination(&texts[..equal]);
            // Card W44-ASSIGNMENT-DESTINATION-SUFFIX-PLACE: a store into a
            // sub-object the reader no longer names is refused here too.
            (admitted_store.is_none()
                && (destination.as_deref().is_some_and(|place| {
                    place.contains('.') || place.contains('[') || place.contains("->")
                }) || names_a_sub_object(&texts[..equal])))
                || contains_unmodeled_access(&gate_view(equal + 1))
        } else if declaration_like
            && texts
                .first()
                .is_some_and(|first| DECLARATION_SPECIFIERS.contains(first))
        {
            // Declarator stars do not evaluate a pointer. A plain object
            // declaration with constant array bounds and no initializer
            // acquires nothing and evaluates nothing, so it is custody-neutral;
            // every other bracketed or dotted declaration still needs an
            // importer we do not have.
            let old = (texts.contains(&"[") && !constant_array_declaration(&texts))
                || texts.contains(&".");
            // Card MEMBER-ACCESS-PROJECTION (rule 38h): or Clang's AST shows
            // the same declaration with a constant-expression bound.
            self.typed_declaration_gate(tokens, old, declaration_like)
        } else {
            // Rule 38h: a typedef-specified declaration the token test reads
            // as an access, when Clang's AST shows it is one.
            self.typed_declaration_gate(
                tokens,
                contains_unmodeled_access(&gate_view(0)),
                declaration_like,
            )
        };
        // Card W45-CONTRACT-DEFERRED-REVIEW: a held call is refused before the
        // lexical access gate too, and ahead of every withdrawal, so the
        // statement names the pending review rather than an access.
        if let Some(callee) =
            find_call(&texts).and_then(|(_, function)| review_hold::held_callee(function))
        {
            return LegacyInstruction::Unknown {
                description: review_hold::hold_description(callee),
                writes: self.refused_writes(&texts),
            };
        }
        // Card W45-CONTRACT-REVISION-MODE: likewise for a pin mismatch.
        if let Some(callee) =
            find_call(&texts).and_then(|(_, function)| pin_hold::held_callee(function))
        {
            return LegacyInstruction::Unknown {
                description: pin_hold::hold_description_for(callee, self.contracts),
                writes: self.refused_writes(&texts),
            };
        }
        // Card W45-REFUTED-CONTRACT-WITHDRAWAL: likewise for a declaration its
        // own analysed body refutes.
        if let Some(callee) =
            find_call(&texts).and_then(|(_, function)| refuted_contract::held_callee(function))
        {
            return LegacyInstruction::Unknown {
                description: refuted_contract::hold_description(callee),
                writes: self.refused_writes(&texts),
            };
        }
        // Card W48-RK-LOG-CALLER-FRAME (rule 32a): likewise for a call inside
        // its own caller frame.
        if let Some(callee) =
            find_call(&texts).and_then(|(_, function)| caller_frame_hold::held_callee(function))
        {
            return LegacyInstruction::Unknown {
                description: caller_frame_hold::hold_description(callee),
                writes: self.refused_writes(&texts),
            };
        }
        // Card CONTRACT-SUPERSESSION: likewise for a function whose contract
        // bundles conflict.
        if let Some(callee) =
            find_call(&texts).and_then(|(_, function)| super::conflict_hold::held_callee(function))
        {
            return LegacyInstruction::Unknown {
                description: super::conflict_hold::hold_description(callee),
                writes: self.refused_writes(&texts),
            };
        }
        // Card W45-SR5-SOUNDNESS: a name the source spelled with a reserved
        // prefix, escaped, refuses as an uncontracted call under its own name.
        if let Some(callee) =
            find_call(&texts).and_then(|(_, function)| reserved_spelling::escaped_callee(function))
        {
            return LegacyInstruction::Unknown {
                description: reserved_spelling::escaped_call_description(callee),
                writes: self.refused_writes(&texts),
            };
        }
        // Card HASH-CONTRACTS. A call the premise rewrite withdrew is refused
        // *before* the lexical access gate, so the statement reports why the
        // declaration did not cover it rather than the access the withdrawn
        // declaration would have admitted. Both are the same `Unknown`; only
        // the attribution differs, and the informative one is the premise.
        if let Some(description) =
            find_call(&texts).and_then(|(_, function)| literal_premise::unmet_description(function))
        {
            return LegacyInstruction::Unknown {
                description,
                writes: self.refused_writes(&texts),
            };
        }
        // Card LOADER-ABI, for the same reason: a withdrawn declaration is the
        // informative attribution, and the access the withdrawn declaration
        // would have admitted is not.
        if let Some((refusal, callee)) =
            find_call(&texts).and_then(|(_, function)| declared_abi::withdrawn_callee(function))
        {
            return LegacyInstruction::Unknown {
                description: format!(
                    "call to `{callee}` whose declared contract was withdrawn against its C \
                     declaration in this translation unit ({})",
                    refusal.as_str()
                ),
                writes: self.refused_writes(&texts),
            };
        }
        // Card LOADER-ABI-MODES, in the same position and for the same reason:
        // a declaration the callee's own body contradicts is the informative
        // attribution.
        if let Some((refusal, callee)) =
            find_call(&texts).and_then(|(_, function)| declared_modes::withdrawn_callee(function))
        {
            return LegacyInstruction::Unknown {
                description: declared_modes::hold_description(callee, refusal),
                writes: self.refused_writes(&texts),
            };
        }
        // Card CG10-CALLED-FUNCTION-POINTER-FORMALS: intercept direct calls
        // through a function-pointer formal (`f(...)` or `(*f)(...)`) before
        // the lexical access gate (so `(*f)(...)` is not misattributed as an
        // indirect memory access) and before contract lookup (so a formal
        // named like a contracted function is never read as that function).
        if let Some(parsed) =
            super::called_function_pointer_formal::parse_statement(&texts, &self.called_fp_formals)
        {
            let writes = self.refused_writes(&texts);
            return match parsed {
                super::called_function_pointer_formal::ParsedCallbackCall::Admitted {
                    formal,
                    dereferenced,
                    destination,
                    argument_names,
                } => LegacyInstruction::CallbackFormalCall {
                    formal,
                    dereferenced,
                    destination,
                    argument_names,
                    writes,
                },
                super::called_function_pointer_formal::ParsedCallbackCall::Refused {
                    description,
                } => LegacyInstruction::Unknown {
                    description,
                    writes,
                },
            };
        }
        if unsupported_access {
            #[cfg(feature = "indirect-census")]
            {
                // Which arm of the gate's disjunction fired, recomputed from the
                // same locals it was computed from. Measurement only.
                let position = if let Some(equal) = gate_assignment {
                    if admitted_store.is_none()
                        && (direct_assignment_destination(&texts[..equal])
                            .as_deref()
                            .is_some_and(|place| {
                                place.contains('.') || place.contains('[') || place.contains("->")
                            })
                            || names_a_sub_object(&texts[..equal]))
                    {
                        crate::indirect_census::Position::AssignmentDestination
                    } else {
                        crate::indirect_census::Position::AssignmentValue
                    }
                } else if declaration_like
                    && texts
                        .first()
                        .is_some_and(|first| DECLARATION_SPECIFIERS.contains(first))
                {
                    crate::indirect_census::Position::Declaration
                } else if find_call(&texts).is_some() {
                    crate::indirect_census::Position::CallArgument
                } else {
                    crate::indirect_census::Position::ExpressionStatement
                };
                self.census_indirect(
                    &texts,
                    &borrowed_actuals,
                    &crate::indirect_census::Refusal {
                        from: gate_assignment.map_or(0, |equal| equal + 1),
                        assignment: gate_assignment,
                        line: tokens.first().map_or(0, |token| token.line),
                        site: crate::indirect_census::RefusalSite::LexicalGate,
                        position,
                        call_contracted: find_call(&texts)
                            .map(|(_, function)| self.contracts.contract(function).is_some()),
                    },
                );
            }
            return LegacyInstruction::Unknown {
                description: "indirect memory access is outside the resource projection".into(),
                writes: self.refused_writes(&texts),
            };
        }
        let call = find_call(&texts);

        if let Some((call_index, function)) = call {
            if matches!(
                function,
                "sizeof" | "_Alignof" | "alignof" | "typeof" | "__typeof" | "__typeof__"
            ) {
                return LegacyInstruction::Unknown {
                    description: format!("C operator `{function}` requires type/operand analysis"),
                    writes: self.refused_writes(&texts),
                };
            }
            // Card O04-B09B10, a fail-closed repair of a pre-existing hole this
            // card's own subject made reachable. `find_call` returns the
            // *first* call of a statement, and everything below models exactly
            // that one. A second call nested inside an argument was therefore
            // dropped without a diagnostic: `k_borrow(k_take(1))` reported
            // `Safe` with no leak, discarding an owned non-null result the
            // top-level form `k_take(1);` refuses. Every nested call now
            // refuses. The C type operators keep their exemption — they
            // evaluate no operand and appear inside admitted arguments such as
            // `flb_calloc(n, sizeof(T))` — and an *outer* call this analyzer
            // does not model already refuses on its own.
            // Card CG10-CALLED-FUNCTION-POINTER-FORMALS: defense-in-depth —
            // a function-pointer formal of this body must never resolve to a
            // contracted function of the same spelling in any call position.
            if self.called_fp_formals.contains(function) {
                return LegacyInstruction::Unknown {
                    description: format!(
                        "call through function-pointer formal `{function}` in unmodeled expression"
                    ),
                    writes: self.refused_writes(&texts),
                };
            }
            if let Some(contract) = self.contracts.contract(function).cloned() {
                // Card CG14-DECLARATION-FORMS: an initialized multi-declarator
                // declaration (`T a = ..., b = ...;`) cannot be lowered as a
                // single call/assignment without dropping or misattributing
                // sibling declarators.
                if declaration_like && assignment.is_some() && top_level_comma {
                    return LegacyInstruction::Unknown {
                        description: "initialized multi-declarator declaration is outside the resource projection"
                            .into(),
                        writes: self.refused_writes(&texts),
                    };
                }
                // Card O04-TRACE, the two halves of card O04-B09B10's measured
                // residual, decided together because the subject needs both:
                // sibling nested calls may be admitted, and a declared variadic
                // tail may cover actuals beyond the declared parameter vector.
                let argument_spans = call_argument_spans(&texts, call_index);
                let variadic_tail = self.variadic_tails.contains(function);
                let nested = argument_spans.as_ref().and_then(|spans| {
                    crate::variadic_nested::admitted_nested_calls(
                        &texts,
                        call_index,
                        spans,
                        &contract,
                        variadic_tail,
                        self.contracts,
                        &self.typed_model,
                        &self.typed_types,
                        &self.typed_bases,
                    )
                    .or_else(|| {
                        super::nested_call_route::admitted_borrowed_view_nested_calls(
                            &texts,
                            call_index,
                            spans,
                            &contract,
                            variadic_tail,
                            self.contracts,
                            &self.typed_model,
                            &self.typed_types,
                            &self.typed_bases,
                        )
                    })
                });
                // Every nested call the premises do not admit keeps card
                // O04-B09B10's refusal, with its exact existing wording.
                if nested.is_none()
                    && let Some(other) = nested_call(&texts, call_index)
                {
                    return LegacyInstruction::Unknown {
                        description: format!(
                            "nested call `{other}` inside a modeled call is outside the resource projection"
                        ),
                        writes: self.refused_writes(&texts),
                    };
                }
                if nested_assignment {
                    return LegacyInstruction::Unknown {
                        description: "nested assignment inside a modeled call is outside the resource projection"
                            .into(),
                        writes: self.refused_writes(&texts),
                    };
                }
                let mut call_depth = 0usize;
                let call_end =
                    texts
                        .iter()
                        .enumerate()
                        .skip(call_index + 1)
                        .find_map(|(index, text)| {
                            match *text {
                                "(" => call_depth += 1,
                                ")" => {
                                    call_depth = call_depth.saturating_sub(1);
                                    if call_depth == 0 {
                                        return Some(index);
                                    }
                                }
                                _ => {}
                            }
                            None
                        });
                let direct_call = call_index == 0
                    || assignment.is_some_and(|equal| {
                        call_index == equal + 1
                            && direct_assignment_destination(&texts[..equal]).is_some()
                    });
                // O00 blocker B08, two refinements that fire **only** for a
                // destination [`crate::aggregate_store`] admitted, so no other
                // statement in the corpus can move:
                //
                // 1. The aggregate's own name is the modeled destination, not
                //    "a formal embedded in an unmodeled expression". Its
                //    liveness and single identity are required flow-sensitively
                //    by [`transfer`], which is a stronger check than the
                //    syntactic one this gate performs. A protected name in the
                //    *right-hand side* still refuses.
                // 2. One leading parenthesized cast between `=` and the call
                //    does not break the direct flow of the call's result into
                //    the member: it converts the result's declared type, and
                //    this projection tracks identities, not types. The call
                //    must still be the whole remainder of the statement.
                let (mentions_formal, direct_call) = match (&admitted_store, assignment) {
                    (Some(_), Some(equal)) => (
                        texts[equal + 1..]
                            .iter()
                            .any(|name| self.protected_formals.contains(*name)),
                        call_index == equal + 1 || is_leading_cast(&texts[equal + 1..call_index]),
                    ),
                    _ => (mentions_formal, direct_call),
                };
                if mentions_formal && (!direct_call || call_end != Some(texts.len() - 1)) {
                    return LegacyInstruction::Unknown {
                        description:
                            "resource call with a formal embedded in an unmodeled expression".into(),
                        writes: self.refused_writes(&texts),
                    };
                }
                let destination =
                    assignment.and_then(|equal| direct_assignment_destination(&texts[..equal]));
                // A call result carrying custody may only be stored into a
                // member declared with exactly one `*`; a scalar member cannot
                // hold an identity, and no other member shape is admitted.
                // Card W43-LIBC-RESULT-ALIAS: a derived result is never stored
                // into a member either. A field link would make an escape of
                // the aggregate cascade to the *base*, which the derived
                // pointer does not own.
                if let Some(store) = &admitted_store
                    && (!matches!(contract.result, ResourceReturnMode::None)
                        || contract.multi_parent_borrow.is_some())
                    && (!store.pointer_field
                        || matches!(contract.result, ResourceReturnMode::Derived { .. })
                        || contract.multi_parent_borrow.is_some())
                {
                    #[cfg(feature = "indirect-census")]
                    self.census_indirect(
                        &texts,
                        &borrowed_actuals,
                        &crate::indirect_census::Refusal {
                            from: 0,
                            assignment,
                            line: tokens.first().map_or(0, |token| token.line),
                            site: crate::indirect_census::RefusalSite::NonPointerResultStore,
                            position: crate::indirect_census::Position::AssignmentDestination,
                            // This arm is only reached through a contracted
                            // call, so the answer is fixed.
                            call_contracted: Some(true),
                        },
                    );
                    return LegacyInstruction::Unknown {
                        description: "indirect memory access is outside the resource projection"
                            .into(),
                        writes: self.refused_writes(&texts),
                    };
                }
                // Card W43-LIBC-RESULT-ALIAS: a discarded derived result is
                // exactly a discarded `None` — it owns nothing, and no later
                // statement can use a value nothing holds (`memcpy(d, s, n);`).
                if !matches!(
                    contract.result,
                    ResourceReturnMode::None | ResourceReturnMode::Derived { .. }
                ) && destination.is_none()
                {
                    return LegacyInstruction::Unknown {
                        description: format!("discarded owned result of resource API `{function}`"),
                        writes: self.refused_writes(&texts),
                    };
                }
                let nested = nested.unwrap_or_default();
                let raw_arguments = argument_spans.as_ref().map(|spans| {
                    spans
                        .iter()
                        .map(|&(start, end)| &texts[start..end])
                        .collect::<Vec<_>>()
                });
                // Card O04-TRACE, a fail-closed repair. Everything below zips
                // the declared parameter vector against the actuals, so an
                // actual *beyond* that vector was silently dropped — the same
                // class of hole card O04-B09B10 found for a nested call, and
                // the reason card O04-ARMS had to declare `flb_error` at one
                // arity. An excess actual is now admitted only under a declared
                // variadic data tail, and only when this call site's own tail
                // actuals are data. Under-supply is unchanged: a missing
                // custody-bearing actual already reports on its own.
                let mut widened_tail = None;
                if let Some(arguments) = &raw_arguments
                    && arguments.len() > contract.parameters.len()
                    && !(variadic_tail
                        && crate::variadic_nested::tail_arguments_are_data_with_nested(
                            // Card W44-INDIRECT-CALL-ARGUMENT-ACCESS: an admitted
                            // tail read is data; every other actual is unchanged.
                            &self.tail_view(function, arguments),
                            contract.parameters.len(),
                            &nested,
                            &self.typed_model,
                            &self.typed_types,
                            &self.typed_bases,
                        ))
                {
                    // Card CG26-VARIADICS (rule 11w): only under the statement
                    // fallback's widening, each trailing actual read as a
                    // declared `Borrowed` one (T7, T8).
                    if variadic_tail
                        && self.variadic_tail_widening.get()
                        && self.tail_widened(
                            function,
                            arguments,
                            contract.parameters.len(),
                            &nested,
                        )
                    {
                        widened_tail = Some(arguments.len() - contract.parameters.len());
                    } else {
                        return LegacyInstruction::Unknown {
                            description: format!(
                                "arguments beyond the declared parameters of `{function}` are outside the resource projection"
                            ),
                            writes: self.refused_writes(&texts),
                        };
                    }
                }
                let contract = match widened_tail {
                    Some(tail) => crate::variadic_tail::borrowed_tail_contract(&contract, tail),
                    None => contract,
                };
                // O04-B09B10: an argument this statement's member-address rule
                // admitted is not "an unmodeled formal address". Its premises —
                // a complete `struct` base, a member declared with no `*`, a
                // declared `Borrowed` position, and a live aggregate required
                // flow-sensitively — are exactly the frame condition this gate
                // otherwise has no way to establish. Every other `&` argument
                // mentioning a protected name keeps its refusal.
                let admitted_addresses = member_addresses
                    .iter()
                    .map(|address| &texts[address.start..address.end])
                    .collect::<Vec<_>>();
                // Card O04-TRACE: likewise, an *admitted nested call* is no
                // longer "an unmodeled borrowed expression" — its declared
                // effects are applied below, in order, before the outer call's.
                // Every other call-bearing argument keeps its refusal, because
                // every other one was refused outright above.
                if raw_arguments.as_ref().is_some_and(|arguments| {
                    contract.parameters.iter().zip(arguments).enumerate().any(
                        |(index, (mode, argument))| {
                            !nested.iter().any(|nested| nested.argument == index)
                                && !admitted_addresses.contains(argument)
                                // Card W44-INDIRECT-CALL-ARGUMENT-ACCESS: an
                                // admitted read keeps its base's obligation.
                                && !self.argument_admitted(function, index, argument)
                                // Card CG25-RESOURCE-KINDS (rule 11v): `&NAME`
                                // of a tracked object at an in-place position
                                // is that position's place, decided by
                                // `in_place_actuals` below.
                                && !self.in_place_address(&contract, index, argument)
                                // Card SLOT-MOVE-AND-INTERIOR-BORROW (rules
                                // 12x, 12z): `&NAME` at a slot position is
                                // decided by the slot's own rule.
                                && !self.slot_address(function, index, argument)
                                && !self.is_borrowed_record_actual(function, index, argument)
                                && !self.is_borrowed_pointer_offset(function, index, argument)
                                && !self.interior_limited_address(&contract, index, argument)
                                && !self.member_slot_out_address(&contract, index, argument)
                                && !contract
                                    .callback_return_outs
                                    .iter()
                                    .any(|effect| effect.out_param == index)
                                && (((!matches!(mode, ResourceParameterMode::Out { .. })
                                    && argument.contains(&"&"))
                                    || (matches!(mode, ResourceParameterMode::Borrowed)
                                        && contract_argument_place(argument, *mode).is_none()))
                                    // Card W44-COLLECTION-ALLOCATION: a name in
                                    // an unevaluated `sizeof` operand is passed
                                    // nowhere; with no operand this is every
                                    // token of the argument, as before.
                                    && crate::sizeof_operand::evaluated(
                                        argument,
                                        argument_spans
                                            .as_ref()
                                            .and_then(|spans| spans.get(index))
                                            .map_or(0, |span| span.0),
                                        &unevaluated,
                                    )
                                    .any(|name| self.protected_formals.contains(name)))
                        },
                    )
                }) {
                    return LegacyInstruction::Unknown {
                        description: "call has an unmodeled formal address or borrowed expression"
                            .into(),
                        writes: self.refused_writes(&texts),
                    };
                }
                let mut arguments = contract
                    .parameters
                    .iter()
                    .enumerate()
                    .map(|(index, mode)| {
                        raw_arguments
                            .as_ref()
                            .and_then(|arguments| arguments.get(index))
                            .and_then(|argument| {
                                if (self.interior_limited_address(&contract, index, argument)
                                    || self.member_slot_out_address(&contract, index, argument))
                                    && let ["&", name] = *argument
                                {
                                    return Some(format!("&{name}"));
                                }
                                // Card U2 (§C04.25): structural non-heap addresses at a
                                // `resource_released_if_heap` position (`&local`, `&parent->field`,
                                // `&local.field`) carry their `&` prefix into transfer so the
                                // origin dispatch distinguishes them from heap handles and
                                // unproved pointers.
                                if matches!(mode, ResourceParameterMode::ReleasedIfHeap { .. }) {
                                    let stripped = strip_parentheses(argument);
                                    if let ["&", name] = stripped
                                        && is_identifier(name)
                                        && !self.protected_formals.contains(*name)
                                    {
                                        return Some(format!("&{name}"));
                                    }
                                    if admitted_addresses.contains(argument) {
                                        if let ["&", base, "-", ">", field] = *argument {
                                            return Some(format!("&{base}->{field}"));
                                        }
                                        if let ["&", base, ".", field] = *argument {
                                            return Some(format!("&{base}.{field}"));
                                        }
                                    }
                                }
                                contract_argument_place(argument, *mode)
                            })
                    })
                    .collect::<Vec<_>>();
                // Card CG25-RESOURCE-KINDS (rule 11v): an in-place position's
                // place is the automatic object its `&NAME` actual designates.
                let static_held = match self.in_place_actuals(
                    &contract,
                    raw_arguments.as_ref(),
                    destination.as_deref(),
                    &mut arguments,
                ) {
                    Ok(static_held) => static_held,
                    Err(description) => {
                        return LegacyInstruction::Unknown {
                            description,
                            writes: self.refused_writes(&texts),
                        };
                    }
                };
                // Card CURRENT-CONTEXT-NEW-TRIAGE (D3, rule 11v): a key created
                // into static storage is the static holder's
                // (P-THREAD-KEY-STATIC). The position binds no frame
                // obligation, so it is read as borrowed and produces no site.
                let contract = if static_held.is_empty() {
                    contract
                } else {
                    let mut held = contract;
                    for position in static_held {
                        held.parameters[position] = ResourceParameterMode::Borrowed;
                    }
                    held
                };
                // Card FQ-25 (rule 122): a §C04.5.1 null pointer constant at
                // a plain `resource_owned(p, nullable)` heap position
                // designates no object, so the position checks nothing and
                // moves nothing: it is read as borrowed, with no place. Only
                // a declaration of the plain function map under its own name:
                // a minted callee (a retaining declaration's custody contract,
                // a disposition class, a hold) keeps its positions.
                let null_owned = if reserved_spelling::is_reserved(function) {
                    Vec::new()
                } else {
                    crate::owned_null_constant::null_positions(
                        &contract,
                        raw_arguments.as_deref(),
                        literal_premise::null_pointer_constant_spelling,
                    )
                };
                for &position in &null_owned {
                    arguments[position] = None;
                }
                let contract = crate::owned_null_constant::borrowed_at(contract, &null_owned);
                // A proved null actual of the removed result is a value,
                // not a missing argument. `0` cannot name a C object. Raw
                // NULL identifiers are excluded: preprocessing must establish
                // their value before this new route interprets them.
                if let ResourceReturnMode::Removed { parameter, .. } = contract.result
                    && raw_arguments
                        .as_ref()
                        .and_then(|args| args.get(parameter))
                        .is_some_and(|argument| {
                            !argument
                                .iter()
                                .any(|word| matches!(*word, "NULL" | "nullptr"))
                                && return_call::is_null_pointer_constant(argument)
                        })
                {
                    arguments[parameter] = Some("0".to_owned());
                }
                // Card U3 (§C04.24) & Card U11 / Z1 (§C04.24.2 / §C04.32):
                // preserve null pointer constants and structural non-heap
                // addresses (`&local`, `&parent->field`, `&local.field`) at
                // `arena_param` / `base_param` so transfer can dispatch cleanly
                // between heap-owned, region-borrowed, and fail-closed
                // `Unknown`.
                let arena_base_param = match contract.result {
                    ResourceReturnMode::ArenaOrOwned { arena_param, .. } => Some(arena_param),
                    _ => contract
                        .struct_field_arena_return
                        .as_ref()
                        .map(|effect| effect.base_param),
                };
                if let Some(arena_param) = arena_base_param
                    && let Some(raw_arg) = raw_arguments
                        .as_ref()
                        .and_then(|args| args.get(arena_param))
                {
                    let stripped = strip_parentheses(raw_arg);
                    if return_call::is_null_pointer_constant(raw_arg) {
                        arguments[arena_param] = Some("0".to_owned());
                    } else if let ["&", name] = stripped
                        && is_identifier(name)
                    {
                        arguments[arena_param] = Some(format!("&{name}"));
                    } else if let ["&", base, "-", ">", field] = stripped
                        && is_identifier(base)
                        && is_identifier(field)
                    {
                        arguments[arena_param] = Some(format!("&{base}->{field}"));
                    } else if let ["&", base, ".", field] = stripped
                        && is_identifier(base)
                        && is_identifier(field)
                    {
                        arguments[arena_param] = Some(format!("&{base}.{field}"));
                    }
                }
                // Card U12 (§C04.14.3 / §C04.28): preserve null pointer
                // constants at `resource_consumed_on_nonnull_result` positions
                // so transfer can distinguish `ParamState::NullPtr` (`NoOp`
                // under `nullable`, `UnsafePrecondition` under `nonnull`) from
                // `ParamState::Unknown`.
                for effect in &contract.ptr_nullness_handoffs {
                    if let Some(raw_arg) = raw_arguments
                        .as_ref()
                        .and_then(|args| args.get(effect.param_index))
                        && return_call::is_null_pointer_constant(raw_arg)
                    {
                        arguments[effect.param_index] = Some("0".to_owned());
                    }
                }
                // Card U15 / Y1 (§C04.25.2 / §C04.31): preserve null pointer
                // constants at `resource_released_on_return` positions so
                // transfer can distinguish `ParamState::NullPtr` (`NoOp` under
                // `nullable`, `UnsafeViolation` under `nonnull`) from
                // `ParamState::Unknown`.
                for effect in &contract.conditional_releases {
                    if let Some(raw_arg) = raw_arguments
                        .as_ref()
                        .and_then(|args| args.get(effect.param_index))
                        && return_call::is_null_pointer_constant(raw_arg)
                    {
                        arguments[effect.param_index] = Some("0".to_owned());
                    }
                }
                // Card W47-SUMMARY-ARGUMENT-CONDITIONAL-NULL: preserve null
                // pointer constants at inferred `null_when_param_null` borrowed
                // positions so transfer can bind the destination as definitely
                // `NULL` without creating a fresh owned allocation.
                for &param_index in &contract.null_when_param_null {
                    if contract.parameters.get(param_index)
                        == Some(&ResourceParameterMode::Borrowed)
                        && let Some(raw_arg) = raw_arguments
                            .as_ref()
                            .and_then(|args| args.get(param_index))
                        && return_call::is_null_pointer_constant(raw_arg)
                    {
                        arguments[param_index] = Some("0".to_owned());
                    }
                }
                // Card U14 / X2 (§C04.19.5 / §C04.30): extract the out-slot
                // destination name (e.g. `&out_buf` -> `out_buf`) at
                // `callback_return_outs` out-parameter positions.
                for effect in &contract.callback_return_outs {
                    if let Some(raw_arg) = raw_arguments
                        .as_ref()
                        .and_then(|args| args.get(effect.out_param))
                    {
                        arguments[effect.out_param] = contract_argument_place(
                            raw_arg,
                            ResourceParameterMode::Out {
                                nullable: effect.nullable,
                            },
                        );
                    }
                }
                // Card W43-LIBC-RESULT-ALIAS: a derived result names its base,
                // and the base must be something this projection can look up.
                // `derived_base` reads a place, a place plus or minus one
                // offset token (which stays inside the same object), or a base
                // no tracked identity can stand for. Any other expression (a
                // cast, a call, a member address) could denote a tracked object
                // under a name the binding would lose, so a later release of
                // that object would not invalidate the result: a *bound* result
                // over one is refused rather than bound to nothing. A discarded
                // result binds nothing and keeps its ordinary argument places.
                let mut offset_base = false;
                if let ResourceReturnMode::Derived {
                    parameter, extent, ..
                } = contract.result
                {
                    match raw_arguments
                        .as_ref()
                        .and_then(|arguments| arguments.get(parameter))
                        .map(|argument| match derived_base(argument) {
                            // Card SLOT-MOVE-AND-INTERIOR-BORROW, amended by card
                            // DERIVED-BASE-CAST-READING (rule 12y): a pointer cast
                            // of a place, and for a borrowed result a member
                            // address.
                            DerivedBase::Unmodeled => {
                                derived_base_reading::widened_derived_base(argument, extent)
                            }
                            base => base,
                        }) {
                        Some(DerivedBase::Place { place, offset }) => {
                            arguments[parameter] = Some(place);
                            offset_base = offset;
                        }
                        Some(DerivedBase::Untracked) => arguments[parameter] = None,
                        Some(DerivedBase::Unmodeled) | None if destination.is_some() => {
                            return LegacyInstruction::Unknown {
                                description: format!(
                                    "derived result of `{function}` from an unmodeled base expression"
                                ),
                                writes: self.refused_writes(&texts),
                            };
                        }
                        Some(DerivedBase::Unmodeled) | None => {}
                    }
                }
                // Card U13 / AA1 (§C04.15.2 / §C04.33): resolve every listed
                // candidate parent of `resource_return_borrowed_from_any` with
                // the same `derived_base` reading used for single-parent
                // `Derived { extent: Borrowed }`. Any unmodeled parent
                // expression on a bound result is refused fail-closed.
                if let Some(effect) = &contract.multi_parent_borrow {
                    for &parameter in &effect.parent_params {
                        match raw_arguments
                            .as_ref()
                            .and_then(|arguments| arguments.get(parameter))
                            .map(|argument| match derived_base(argument) {
                                DerivedBase::Unmodeled => {
                                    derived_base_reading::widened_derived_base(
                                        argument,
                                        qcore_schemas::contract::DerivedExtent::Borrowed,
                                    )
                                }
                                base => base,
                            }) {
                            Some(DerivedBase::Place { place, .. }) => {
                                arguments[parameter] = Some(place);
                            }
                            Some(DerivedBase::Untracked) => arguments[parameter] = None,
                            Some(DerivedBase::Unmodeled) | None if destination.is_some() => {
                                return LegacyInstruction::Unknown {
                                    description: format!(
                                        "multi-parent borrowed result of `{function}` from an unmodeled parent expression"
                                    ),
                                    writes: self.refused_writes(&texts),
                                };
                            }
                            Some(DerivedBase::Unmodeled) | None => {}
                        }
                    }
                }
                // Card W43-RESULT-ALIAS-RETURNED: `memcpy(p + n, …)` returns
                // `p + n`, not `p`. A pointer offset from its base still points
                // into the base's object (C11 6.5.6p8), so it is derived with
                // the *interior* extent, never as an exact alias of the base.
                let contract = if offset_base {
                    interior_extent(contract)
                } else {
                    contract
                };
                let produced_count = usize::from(!matches!(
                    contract.result,
                    ResourceReturnMode::None
                        | ResourceReturnMode::Derived { .. }
                        | ResourceReturnMode::Removed { .. }
                )) + usize::from(contract.struct_field_arena_return.is_some())
                    + contract
                        .parameters
                        .iter()
                        .filter(|mode| matches!(mode, ResourceParameterMode::Out { .. }))
                        .count()
                    + contract.callback_return_outs.len();
                let produced_sites = (0..produced_count)
                    .map(|_| {
                        let site = self.next_site;
                        self.next_site += 1;
                        site
                    })
                    .collect();
                let mut alias_reads = self.call_alias_reads(&arguments, &contract);
                // The admitted nested call's own reads carry the same
                // may-alias obligation the outer call's reads do.
                for nested in &nested {
                    let inner = self.call_alias_reads(&nested.arguments, &nested.contract);
                    for read in inner {
                        if !alias_reads
                            .iter()
                            .any(|existing| existing.place == read.place)
                        {
                            alias_reads.push(read);
                        }
                    }
                }
                // Card W45-FB-RETRY-LIFETIME: a declared container effect's
                // operands, read from the actuals as spelled.
                let container = container_publication::operands(
                    &contract,
                    raw_arguments.as_deref(),
                    &self.caller_formals,
                );
                // Capture only the final accepted local fragment. These records
                // do not assert that a later whole-function projection succeeds.
                for selected in &nested {
                    if selected.function == "strerror"
                        || (selected.function == "__errno_location" && selected.dereferenced)
                    {
                        use crate::reading_site_evidence::{Capture, Route, Sibling, Span};
                        crate::reading_site_evidence::capture(Capture {
                            function: &self.typed_path_function,
                            declaration: &selected.function,
                            route: Route::NestedArgument,
                            full: self.tokens,
                            statement: tokens,
                            call: Span {
                                start: selected.start,
                                end: selected.end,
                            },
                            outer_argument: Some(Span {
                                start: selected.argument_start,
                                end: selected.argument_end,
                            }),
                            siblings: nested
                                .iter()
                                .map(|n| Sibling {
                                    function: n.function.clone(),
                                    argument: n.argument,
                                    call: Span {
                                        start: n.start,
                                        end: n.end,
                                    },
                                    outer_argument: Span {
                                        start: n.argument_start,
                                        end: n.argument_end,
                                    },
                                    dereferenced: n.dereferenced,
                                })
                                .collect(),
                            contract: &selected.contract,
                            environment: self.contracts,
                            checked_predicates: [
                                "whole-argument-or-checked-dereference",
                                "all-sibling-nested-sites-accepted",
                                "one-level-no-inner-call",
                                "in-force-loaded-contract",
                                "declared-no-custody-result",
                                "declared-all-parameters-borrowed-no-container-effect",
                                "outer-position-borrowed-or-declared-tail",
                                "inner-arity-and-data-actuals-accepted",
                                "enclosing-call-final-local-checks-accepted",
                            ]
                            .into_iter()
                            .map(|id| (id.to_owned(), true))
                            .collect(),
                        });
                    }
                }
                // Card LINK-RECORD-KILL-POLICY-SCALAR-CALLS (rule 46's kill
                // policy): the actuals that denote no object.
                let raw_token_arguments = argument_spans.as_ref().map(|spans| {
                    spans
                        .iter()
                        .map(|&(start, end)| &tokens[start..end])
                        .collect::<Vec<_>>()
                });
                let scalar_actuals = container_publication::link_member::scalar_token_actuals(
                    raw_token_arguments.as_deref(),
                    &arguments,
                    &nested,
                );
                // Card FLB-SDS-REALLOC-CONTRACTS (rule 109): a reallocating
                // call's other actuals, read at transfer; unread, refused.
                let Some(reallocation_reads) =
                    crate::realloc_co_actual::reads(raw_arguments.as_deref(), &contract)
                else {
                    return LegacyInstruction::Unknown {
                        description: format!(
                            "call to `{function}`: {}: the actuals are not read",
                            crate::realloc_co_actual::CO_ACTUAL
                        ),
                        writes: self.refused_writes(&texts),
                    };
                };
                return LegacyInstruction::ContractCall {
                    reallocation_reads,
                    member_release_actuals: Vec::new(),
                    characterised_touched: None,
                    borrowed_actual_bases,
                    scalar_actuals,
                    container,
                    retention: None,
                    function: function.to_owned(),
                    destination,
                    arguments,
                    contract,
                    produced_sites,
                    aggregate_reads: bound_reads.iter().map(|read| read.place.clone()).collect(),
                    aggregate_consumed: bound_reads
                        .iter()
                        .filter(|read| read.custody)
                        .map(|read| read.place.clone())
                        .collect(),
                    aggregate_addresses: member_addresses
                        .iter()
                        .filter_map(|address| address.bound_owner.clone())
                        .collect(),
                    alias_reads,
                    nested: nested
                        .into_iter()
                        .map(|nested| NestedContractCall {
                            function: nested.function,
                            contract: nested.contract,
                            arguments: nested.arguments,
                        })
                        .collect(),
                };
            }
            // Card GATEWAY-ANALYSIS-PATH-OPTIMIZATION: the seven call holds
            // (review, pin and refutation holds, escaped spelling, literal
            // premise, ABI and mode withdrawals) are answered before the
            // lexical gate above, for this same `function` (`find_call` over
            // the same texts) by the same pure name readers, so a held callee
            // never reaches this arm; the repeated checks that stood here were
            // unreachable and are removed.
            // Card CG21-CALL-EXITS-AND-BOUNDARIES (rule 11o): an extension
            // node, a returns-twice call or a non-local exit is named; only the
            // wording changes.
            if let Some(description) = crate::call_exits::undeclarable_call(function) {
                return LegacyInstruction::Unknown {
                    description,
                    writes: self.refused_writes(&texts),
                };
            }
            // Card CALLEE-RETENTION-CLASS1 (rule 12t): a retaining callee,
            // classified under its custody contract where its retentions can
            // be decided, refused where they cannot.
            if let Some(instruction) = self.retaining_call(tokens, &texts, call_index, function) {
                return instruction;
            }
            // Card CG23-RELATIONAL-POSTCONDITIONS (rule 11r): a callee whose
            // return-code disposition this use selects no class of.
            if let Some(description) = relational_route::untested(self.contracts, function) {
                return LegacyInstruction::Unknown {
                    description,
                    writes: self.refused_writes(&texts),
                };
            }
            return LegacyInstruction::Unknown {
                description: format!("call to uncontracted function `{function}`"),
                writes: self.refused_writes(&texts),
            };
        }

        // O04: a statement over declared scalars, enumeration constants and
        // numeric literals alone is custody-neutral — this projection tracks
        // pointer identities, and a declared scalar is never bound to one. It
        // retains explicit zero assignments and variable-to-variable aliases;
        // every other admitted scalar write forgets its old branch fact.
        let scalar_only = !contains_call(tokens)
            && crate::typed_field_access::is_scalar_only_noop(
                &texts,
                &self.typed_model,
                &self.typed_types,
            );
        if let Some(store) = &admitted_store
            && let Some(equal) = assignment
        {
            let right = &texts[equal + 1..];
            let Some(value) = crate::aggregate_store::classify_value(
                store,
                right,
                &self.typed_model,
                &self.typed_types,
                &self.typed_bases,
                is_null_constant,
            ) else {
                // A value shape the premises do not cover keeps the existing
                // refusal and the existing diagnostic.
                #[cfg(feature = "indirect-census")]
                self.census_indirect(
                    &texts,
                    &borrowed_actuals,
                    &crate::indirect_census::Refusal {
                        from: equal + 1,
                        assignment,
                        line: tokens.first().map_or(0, |token| token.line),
                        site: crate::indirect_census::RefusalSite::UnclassifiedStoreValue,
                        position: crate::indirect_census::Position::AssignmentValue,
                        call_contracted: find_call(&texts)
                            .map(|(_, function)| self.contracts.contract(function).is_some()),
                    },
                );
                return LegacyInstruction::Unknown {
                    description: "indirect memory access is outside the resource projection".into(),
                    writes: self.refused_writes(&texts),
                };
            };
            return match value {
                crate::aggregate_store::StoredValue::Untracked => {
                    LegacyInstruction::AggregateStore {
                        place: store.place.clone(),
                    }
                }
                crate::aggregate_store::StoredValue::Null => LegacyInstruction::Clear {
                    destination: store.place.clone(),
                },
                crate::aggregate_store::StoredValue::Tracked(source) => LegacyInstruction::Alias {
                    destination: store.place.clone(),
                    source,
                },
            };
        }
        if let Some(equal) = assignment {
            let Some(destination) = direct_assignment_destination(&texts[..equal]) else {
                if scalar_only {
                    return self.scalar_effect(tokens);
                }
                return LegacyInstruction::Unknown {
                    description: "unrecognized assignment destination".to_owned(),
                    writes: self.refused_writes(&texts),
                };
            };
            let right = &texts[equal + 1..];
            if is_null_constant_tokens(&tokens[equal + 1..]) {
                return LegacyInstruction::Clear {
                    destination: destination.to_owned(),
                };
            }
            // The declaration form `int flag = FLAG_OFF;`, whose leading type
            // specifiers the statement walker refuses.
            let scalar_only = scalar_only
                || (!contains_call(tokens)
                    && crate::typed_field_access::is_scalar_initializer(
                        &destination,
                        right,
                        &self.typed_model,
                        &self.typed_types,
                    ));
            if let Some(source) = canonical_place(right) {
                // An enumeration constant, or a non-descriptor local/formal
                // scalar assigned to an unshadowed file-scope scalar
                // (`QCore.ScalarGlobalAndMemberAddr.scalarGlobalCopy`), carries
                // no pointer custody; aliasing it only reports a spurious
                // unresolved alias. Indirect targets (`*p`), local-to-local
                // scalar copies, and reads of file-scope objects into locals
                // keep their existing routes.
                let source_is_local_scalar =
                    is_identifier(&source) && self.typed_types.declared_is_scalar(&source);
                let dest_is_file_scope_scalar = is_identifier(&destination)
                    && self.typed_types.declared_type(&destination).is_none()
                    && self.file_scope_scalars.is_file_scope_scalar(&destination);
                let file_scope_scalar_copy = source_is_local_scalar
                    && dest_is_file_scope_scalar
                    && !self.descriptor_names.contains(&source)
                    && !self.descriptor_names.contains(&destination);
                if (scalar_only && self.typed_model.is_enum_constant(&source))
                    || file_scope_scalar_copy
                {
                    return self.scalar_effect(tokens);
                }
                return LegacyInstruction::Alias {
                    destination: destination.to_owned(),
                    source,
                };
            }
            if scalar_only {
                return self.scalar_effect(tokens);
            }
            return LegacyInstruction::Unknown {
                description: "unsupported assignment expression".to_owned(),
                writes: self.refused_writes(&texts),
            };
        }
        // Fail-closed on any remaining non-simple assignment (compound
        // assignments `+=`, `-=`, `<<=`, `>>=`, nested assignments `(p = q)`,
        // or malformed leading `=`) that `top_level_simple_assignment` did not
        // bind as a simple `=`: scalar-only forms still forget their scalar
        // destination, and every other form stays refused rather than falling
        // through to `NoOp`.
        if (0..texts.len()).any(|index| is_assignment_equal(&texts, index)) {
            if scalar_only {
                return self.scalar_effect(tokens);
            }
            return LegacyInstruction::Unknown {
                description: "unrecognized assignment destination".to_owned(),
                writes: self.refused_writes(&texts),
            };
        }

        LegacyInstruction::NoOp
    }

    /// Whether `argument` at parameter `index` of `function` is a by-value
    /// record copy (`RECORD_ABI_TYPE`, e.g. `*log_event->body` passed to
    /// `msgpack_pack_object`), which is borrowed-only and transfers no custody.
    fn is_borrowed_record_actual(&self, function: &str, index: usize, argument: &[&str]) -> bool {
        let arg = strip_parentheses(argument);
        if arg.contains(&"&") || arg.contains(&"=") || arg.contains(&"(") {
            return false;
        }
        let shape_ok = match arg {
            ["*", base, "->", member] | ["*", base, "-", ">", member]
                if is_identifier(base)
                    && is_identifier(member)
                    && self.formal_parameters.contains(*base) =>
            {
                true
            }
            ["*", base] if is_identifier(base) && self.formal_parameters.contains(*base) => true,
            [base, ".", member] | [base, "->", member] | [base, "-", ">", member]
                if is_identifier(base) && is_identifier(member) =>
            {
                true
            }
            [base] if is_identifier(base) => true,
            _ => false,
        };
        if !shape_ok {
            return false;
        }
        let Ok(abis) =
            qcore_contract::contract_loader::declared_abi_signatures_of_cached(self.contracts)
        else {
            return false;
        };
        let abi_name = crate::retained_by::retained_callee(function).unwrap_or(function);
        let Some(abi) = abis.get(abi_name) else {
            return false;
        };
        abi.parameters.get(index).map(String::as_str)
            == Some(qcore_contract::contract_loader::RECORD_ABI_TYPE)
    }

    /// Whether `argument` is `&NAME` of one automatic stack object at a
    /// parameter position carrying a `resource_interior_limited_*` clause.
    fn interior_limited_address(
        &self,
        contract: &ResourceFunctionContract,
        index: usize,
        argument: &[&str],
    ) -> bool {
        let ["&", name] = argument else {
            return false;
        };
        is_identifier(name)
            && contract
                .interior_limited
                .iter()
                .any(|effect| effect.parameter() == index)
            && self.typed_positions_index().is_some_and(|idx| {
                super::in_place_custody::one_automatic_object(&idx.function, name)
                    && super::in_place_custody::every_reference_is(&idx.function, name)
            })
    }

    /// Card U5 (§C04.26, `QCore.MemberSlotOutParam`): whether `argument` is
    /// `&NAME` of a non-formal automatic local object at a parameter position
    /// carrying a `resource_member_out` clause.
    fn member_slot_out_address(
        &self,
        contract: &ResourceFunctionContract,
        index: usize,
        argument: &[&str],
    ) -> bool {
        let ["&", name] = argument else {
            return false;
        };
        is_identifier(name)
            && !self.protected_formals.contains(*name)
            && contract
                .member_slot_outs
                .iter()
                .any(|effect| effect.parameter == index)
    }

    /// Whether `argument` at `Borrowed` parameter `index` of `function` is
    /// pointer arithmetic over a never-bound pointer base plus/minus a scalar
    /// or dereferenced never-bound scalar pointer (e.g. `buf + *off` in
    /// `memcpy(buf + *off, str, str_len)`), which carries no custody.
    fn is_borrowed_pointer_offset(&self, function: &str, index: usize, argument: &[&str]) -> bool {
        let Some(contract) = self.contracts.contract(function) else {
            return false;
        };
        if !matches!(
            contract.parameters.get(index),
            Some(ResourceParameterMode::Borrowed)
        ) {
            return false;
        }
        match strip_parentheses(argument) {
            [base, "+" | "-", "*", scalar_ptr]
                if is_identifier(base)
                    && is_identifier(scalar_ptr)
                    && self.typed_bases.never_bound(base)
                    && (self.typed_bases.never_bound(scalar_ptr)
                        || self.formal_parameters.contains(*scalar_ptr))
                    && self.typed_types.scalar_element(scalar_ptr).is_some() =>
            {
                true
            }
            [base, "+" | "-", scalar]
                if is_identifier(base)
                    && is_identifier(scalar)
                    && self.typed_bases.never_bound(base)
                    && self.typed_types.declared_is_scalar(scalar)
                    && !self.descriptor_names.contains(scalar) =>
            {
                true
            }
            _ => false,
        }
    }

    /// Whether `container.member` is the tracked interior-owned member of a
    /// local automatic object initialized by a `resource_interior_limited_init`
    /// contract in this function.
    fn is_interior_limited_move_out(&self, container: &str, member: &str) -> bool {
        let is_auto = self.typed_positions_index().is_some_and(|idx| {
            super::in_place_custody::one_automatic_object(&idx.function, container)
        });
        if !is_auto {
            return false;
        }
        self.tokens.windows(4).any(|w| {
            w[1].text == "("
                && w[2].text == "&"
                && w[3].text == container
                && self
                    .contracts
                    .function_entry(&w[0].text)
                    .is_some_and(|contract| {
                        contract.interior_limited.iter().any(|effect| {
                            matches!(
                                effect,
                                qcore_schemas::contract::InteriorLimitedEffect::Init {
                                    member: init_member,
                                    ..
                                } if init_member == member
                            )
                        })
                    })
        })
    }

    /// Pure-borrowed variadic data-tail call (e.g. `printf("[%zd] ", cnt++)`)
    /// whose only increment/decrement is a single unary `++`/`--` on one
    /// declared non-formal scalar variable. Returns that scalar's name so the
    /// transfer forgets its scalar value fact while admitting the custody-neutral
    /// call.
    fn variadic_data_call_scalar_increment(&self, tokens: &[Token]) -> Option<String> {
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let [callee, "(", .., ")"] = texts.as_slice() else {
            return None;
        };
        if !self.variadic_tails.contains(*callee) && !self.variadic_borrowed_tails.contains(*callee)
        {
            return None;
        }
        let contract = self.contracts.contract(callee)?;
        if contract.result != ResourceReturnMode::None
            || contract.has_container_effect()
            || !contract
                .parameters
                .iter()
                .all(|mode| matches!(mode, ResourceParameterMode::Borrowed))
        {
            return None;
        }
        let spans = super::call_argument_spans(&texts, 0)?;
        if spans.len() < contract.parameters.len() {
            return None;
        }
        let mut incremented: Option<String> = None;
        for &(start, end) in &spans {
            let arg = Token::strip_parentheses(&tokens[start..end]);
            let has_inc = Token::contains_step(arg);
            if has_inc {
                let operand = if arg.len() >= 2 && Token::is_step_pair(&arg[..2]) {
                    Some(&arg[2..])
                } else if arg.len() >= 2 && Token::is_step_pair(&arg[arg.len() - 2..]) {
                    Some(&arg[..arg.len() - 2])
                } else {
                    None
                };
                let [name] = operand.map(Token::strip_parentheses)? else {
                    return None;
                };
                let name = name.text.as_str();
                if self.formal_parameters.contains(name)
                    || !crate::typed_field_access::is_scalar_initializer(
                        name,
                        &["1"],
                        &self.typed_model,
                        &self.typed_types,
                    )
                {
                    return None;
                }
                if incremented.is_some() {
                    return None;
                }
                incremented = Some(name.to_owned());
            } else if arg
                .iter()
                .any(|t| matches!(t.text.as_str(), "(" | ")" | "*" | "&" | "->"))
            {
                return None;
            }
        }
        incremented
    }
}

/// Heads that make a following `=` a comparison or a compound assignment.
const ASSIGNMENT_COMPOUND_HEADS: &[&str] =
    &["=", "!", "<", ">", "+", "-", "*", "/", "%", "&", "|", "^"];

/// Whether the token at `index` is a `=` belonging to a comparison operator
/// (`==`, `!=`, `<=`, `>=`, excluding shift-assigns `<<=` and `>>=`).
pub(crate) fn is_comparison_equal(texts: &[&str], index: usize) -> bool {
    if texts.get(index) != Some(&"=") {
        return false;
    }
    if texts.get(index + 1) == Some(&"=") {
        return true;
    }
    let previous = index.checked_sub(1).and_then(|at| texts.get(at)).copied();
    match previous {
        Some("=" | "!") => true,
        Some("<" | ">") => {
            let before = index.checked_sub(2).and_then(|at| texts.get(at)).copied();
            before != previous
        }
        _ => false,
    }
}

/// Whether the token at `index` is a `=` belonging to an assignment operator
/// (simple `=` or compound `+=`, `-=`, ..., `<<=`, `>>=`), as opposed to a
/// comparison (`==`, `!=`, `<=`, `>=`).
pub(crate) fn is_assignment_equal(texts: &[&str], index: usize) -> bool {
    texts.get(index) == Some(&"=") && !is_comparison_equal(texts, index)
}

/// The index of a statement's first top-level assignment `=`, simple or
/// compound; comparisons and nested tokens are skipped.
fn top_level_assignment(texts: &[&str]) -> Option<usize> {
    let mut depth = 0usize;
    (0..texts.len()).find(|&index| {
        match texts[index] {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && is_assignment_equal(texts, index)
    })
}

/// The index of a statement's first top-level **simple** assignment `=`.
///
/// Mirrors [`crate::publication::simple_assignment`]: every punctuator is one
/// token, so `==`, `!=`, `<=`, `>=` and every compound assignment (`+=`, `-=`,
/// `<<=`, `>>=`, …) are excluded by checking the adjacent tokens, and tokens
/// nested inside `(...)`, `[...]`, or `{...}` are skipped.
pub(crate) fn top_level_simple_assignment(texts: &[&str]) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth = depth.saturating_sub(1),
            "=" if depth == 0
                && texts.get(index + 1) != Some(&"=")
                && index > 0
                && !ASSIGNMENT_COMPOUND_HEADS.contains(&texts[index - 1]) =>
            {
                return Some(index);
            }
            _ => {}
        }
    }
    None
}

/// Card **W43-COLLECTION-LOOP-SHAPES**: replace the trailing
/// `ForgetScalar { destination: index }` statement of a counted `while` loop
/// body with `CountedLoopStep { index }`. Unwraps `Statement::Located` and
/// trailing `Statement::Block`.
fn replace_trailing_forget_with_step(body: &mut [Statement], index: &str) -> bool {
    let Some(last) = body.last_mut() else {
        return false;
    };
    let mut current = last;
    loop {
        match current {
            Statement::Located { inner, .. } => current = inner.as_mut(),
            Statement::Block(statements) => {
                let Some(tail) = statements.last_mut() else {
                    return false;
                };
                current = tail;
            }
            Statement::Instruction(instruction, _) => {
                if matches!(
                    instruction,
                    LegacyInstruction::ForgetScalar { destination } if destination == index
                ) {
                    *instruction = LegacyInstruction::CountedLoopStep {
                        index: index.to_owned(),
                    };
                    return true;
                }
                return false;
            }
            _ => return false,
        }
    }
}

#[cfg(test)]
mod top_level_assignment_scan_tests {
    use super::{is_assignment_equal, is_comparison_equal, top_level_simple_assignment};

    #[test]
    fn comparisons_are_never_top_level_simple_assignments() {
        for tokens in [
            &["f", "(", "a", ",", "i", "=", "=", "0", ")"][..],
            &["f", "(", "a", ",", "i", "!", "=", "0", ")"][..],
            &["f", "(", "a", ",", "i", "<", "=", "0", ")"][..],
            &["f", "(", "a", ",", "i", ">", "=", "0", ")"][..],
            &["(", "void", ")", "sizeof", "(", "x", "=", "=", "y", ")"][..],
            &["a", "=", "=", "b"][..],
            &["a", "!", "=", "b"][..],
            &["a", "<", "=", "b"][..],
            &["a", ">", "=", "b"][..],
        ] {
            assert_eq!(
                top_level_simple_assignment(tokens),
                None,
                "unexpected assignment in {tokens:?}"
            );
            for (index, text) in tokens.iter().enumerate() {
                if *text == "=" {
                    assert!(
                        is_comparison_equal(tokens, index),
                        "expected comparison `=` at {index} in {tokens:?}"
                    );
                    assert!(
                        !is_assignment_equal(tokens, index),
                        "comparison `=` must not be an assignment at {index} in {tokens:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn nested_assignments_are_skipped_by_top_level_scan_but_marked_as_assignments() {
        for (tokens, eq_idx) in [
            (&["f", "(", "a", ",", "i", "=", "0", ")"][..], 5usize),
            (&["(", "x", "=", "1", ")"][..], 2),
            (&["a", "[", "i", "=", "0", "]"][..], 3),
            (&["{", "x", "=", "1", "}"][..], 2),
        ] {
            assert_eq!(top_level_simple_assignment(tokens), None);
            assert!(!is_comparison_equal(tokens, eq_idx));
            assert!(is_assignment_equal(tokens, eq_idx));
        }
    }

    #[test]
    fn compound_and_shift_assignments_are_marked_as_assignments_not_simple() {
        for (tokens, eq_idx) in [
            (&["x", "+", "=", "1"][..], 2usize),
            (&["x", "-", "=", "1"][..], 2),
            (&["x", "*", "=", "2"][..], 2),
            (&["x", "<", "<", "=", "1"][..], 3),
            (&["x", ">", ">", "=", "1"][..], 3),
        ] {
            assert_eq!(top_level_simple_assignment(tokens), None);
            assert!(!is_comparison_equal(tokens, eq_idx));
            assert!(is_assignment_equal(tokens, eq_idx));
        }
    }

    #[test]
    fn genuine_top_level_simple_assignments_are_found_at_exact_index() {
        assert_eq!(
            top_level_simple_assignment(&["x", "=", "(", "a", "=", "=", "b", ")"]),
            Some(1)
        );
        assert_eq!(
            top_level_simple_assignment(&["x", "=", "y", "=", "=", "0"]),
            Some(1)
        );
        assert_eq!(
            top_level_simple_assignment(&[
                "p", "-", ">", "a", "=", "f", "(", "b", "=", "=", "c", ")"
            ]),
            Some(4)
        );
        assert_eq!(
            top_level_simple_assignment(&["a", "[", "i", "=", "=", "0", "]", "=", "v"]),
            Some(7)
        );
        assert_eq!(top_level_simple_assignment(&["=", "x"]), None);
        assert!(is_assignment_equal(&["=", "x"], 0));
    }
}
