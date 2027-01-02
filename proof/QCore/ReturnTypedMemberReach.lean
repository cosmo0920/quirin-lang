-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

import QCore.ReturnStrictMemberNull
import QCore.IndirectChainAccess

/-!
# Return-position typed member reach conformance boundary
(card `RETURN-POSITION-TYPED-MEMBER-REACH`, gateway return routes)

Formalizes the fail-closed conformance boundary for field-chain returns
(`return s->a;`, `return s->in.x;`, `return s->next->a;`) and their negative
controls, corresponding to:

* `crates/qcore-c-gateway/src/legacy_return_routes.rs`
  (`return_expression_instruction`, `opaque_member_read_return`,
  `member_read_base`, rule 74v)
* `crates/qcore-c-gateway/src/indirect_chain_access.rs`
  (`parse_chain`, `chain_condition`, `chain_owner`, `chain_resolves`,
  `admits_chain_non_scalar_member`)
* `crates/qcore-c-gateway/src/typed_access_path.rs`
  (`Reader::path`, `Reader::saw_union`, `void_view` root restrictions)
* `crates/qcore-c-gateway/src/typed_access_positions.rs`
  (`StatementIndex::returned`, union pointer and tracked-root refusal)
* `crates/qcore-c-gateway/src/legacy_return_family.rs`
  (`return_family_decision`, scalar read and Part C chained member reads)

Key invariants proved:
1. **Freed base refusal / UAF detection**: returning a member from a freed
   struct (`q_free(s); return s->a;`) faults with use-after-free in concrete
   execution and never certifies `Safe`.
2. **Unchecked nullable base refusal**: returning a member from an unchecked
   nullable allocation (`struct S *s = q_nullable_alloc(); return s->a;`)
   risks null dereference in concrete execution and stays `Unknown` (never
   `Safe`).
3. **Tracked pointer-field return refusal**: returning a pointer field
   (`return s->next;`) on tracked `s` without release leaks/escapes custody
   in concrete execution and stays `Unknown` (never `Safe`).
4. **Union-punned pointer member refusal**: returning a pointer member
   through a union (`return u->p;`) stays `Unknown` (never `Safe`) for every
   base state (`reader.saw_union`).
5. **Incomplete or untyped pointer chain refusal**: returning through an
   incomplete record or `void *` intermediate link stays `Unknown` (never
   `Safe`) for every base state.
6. **Void cast-offset refusal**: returning through a `void *` cast-offset
   (`return *(int *)((char *)p + 4);`) stays `Unknown` (never `Safe`) for
   every base state.
7. **Positive controls**: returning a typed scalar member (`return s->a;`),
   a nested value member (`return s->in.x;`), or a typed scalar member chain
   (`return s->next->a;`) from an untracked formal `struct S *s` executes
   cleanly (`ok`) and certifies `Safe`.
8. **Master fail-closed soundness**: whenever the gateway certifies `Safe`,
   concrete execution produces `ok` (no use-after-free, null dereference,
   leak/unmodeled escape, union-punning escape, or untyped memory access).
-/

namespace QCore.ReturnTypedMemberReach

open QCore.ReturnStrictMemberNull
open QCore.IndirectChainAccess

/-! ## Verdict, base states, member expressions, and concrete outcomes -/

/-- Three-valued gateway verdict for a function body. -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Custody and liveness state of the base pointer at the `return` statement. -/
inductive BaseState where
  /-- Untracked formal parameter `struct S *s` (live, non-null by caller). -/
  | untrackedFormal
  /-- Tracked caller-owned allocation `struct S *s = q_alloc();` still live
      and unreleased at the `return`. -/
  | trackedLive
  /-- Released base `q_free(s);` (freed prior to the `return`). -/
  | freed
  /-- Unchecked nullable allocation `struct S *s = q_nullable_alloc();`. -/
  | nullableUnchecked
  deriving DecidableEq, Repr

/-- Syntactic and typing class of the returned member expression. -/
inductive MemberExprKind where
  /-- Direct typed scalar member `return s->a;`. -/
  | scalarField
  /-- Nested embedded value scalar member `return s->in.x;`. -/
  | nestedValueScalar
  /-- Typed record-pointer chain ending in a scalar `return s->next->a;`. -/
  | typedChainScalar
  /-- Pointer-valued member `return s->next;`. -/
  | pointerField
  /-- Union-punned pointer member `return u->p;`. -/
  | unionPunnedPointer
  /-- Incomplete record or untyped (`void *`) intermediate pointer chain. -/
  | incompleteOrUntypedChain
  /-- Pointer-arithmetic `void *` cast-offset `return *(int *)((char *)p + 4);`. -/
  | voidCastOffset
  deriving DecidableEq, Repr

/-- Concrete runtime outcome of evaluating the returned member expression and
    exiting the function body. -/
inductive ConcreteOutcome where
  | ok
  | useAfterFree
  | nullDeref
  | leakOrEscapedPointer
  | unionPunningEscape
  | untypedMemoryAccess
  deriving DecidableEq, Repr

/-! ## Concrete semantics of return-position member reads -/

/-- Concrete runtime outcome of evaluating `m` on base state `b` and exiting. -/
def concreteOutcome (b : BaseState) (m : MemberExprKind) : ConcreteOutcome :=
  match b, m with
  | .freed, _ => .useAfterFree
  | .nullableUnchecked, _ => .nullDeref
  | _, .unionPunnedPointer => .unionPunningEscape
  | _, .incompleteOrUntypedChain => .untypedMemoryAccess
  | _, .voidCastOffset => .untypedMemoryAccess
  | .trackedLive, .scalarField => .leakOrEscapedPointer
  | .trackedLive, .nestedValueScalar => .leakOrEscapedPointer
  | .trackedLive, .typedChainScalar => .leakOrEscapedPointer
  | .trackedLive, .pointerField => .leakOrEscapedPointer
  | .untrackedFormal, .scalarField => .ok
  | .untrackedFormal, .nestedValueScalar => .ok
  | .untrackedFormal, .typedChainScalar => .ok
  | .untrackedFormal, .pointerField => .ok

/-! ## Gateway decision model -/

/-- Whether the gateway's return-position member routes
    (`opaque_member_read_return`, `return_family_decision`, `parse_chain`,
    `StatementIndex::returned`) admit the syntactic/typing shape `(b, m)`
    for flow checking. -/
def returnMemberAdmitsShape (b : BaseState) (m : MemberExprKind) : Bool :=
  match b, m with
  | _, .unionPunnedPointer => false
  | _, .incompleteOrUntypedChain => false
  | _, .voidCastOffset => false
  | .untrackedFormal, .pointerField => true
  | _, .pointerField => false
  | _, .scalarField => true
  | _, .nestedValueScalar => true
  | _, .typedChainScalar => true

/-- Gateway verdict for a return-position member expression `(b, m)`,
    matching `legacy_return_routes.rs`, `indirect_chain_access.rs`,
    `typed_access_path.rs`, and `typed_access_positions.rs`. -/
def gatewayVerdict (b : BaseState) (m : MemberExprKind) : Verdict :=
  if !returnMemberAdmitsShape b m then
    .unknown
  else
    match b with
    | .untrackedFormal => .safe
    | .freed => .unsafe_
    | .trackedLive => .unsafe_
    | .nullableUnchecked => .unknown

/-! ## Negative fail-closed control theorems -/

/-- Returning a member through a freed base (`q_free(s); return s->a;`,
    nested value, chain, pointer, or cast-offset) faults with use-after-free
    in concrete execution and never certifies `Safe`. -/
theorem freed_base_return_is_not_safe (m : MemberExprKind) :
    concreteOutcome .freed m = .useAfterFree ∧
      gatewayVerdict .freed m ≠ .safe := by
  cases m <;> decide

/-- Returning a scalar field from a freed struct (`q_free(s); return s->a;`)
    specifically reports `Unsafe` (use-after-release). -/
theorem freed_base_scalar_field_is_unsafe :
    concreteOutcome .freed .scalarField = .useAfterFree ∧
      gatewayVerdict .freed .scalarField = .unsafe_ := by
  decide

/-- Returning a member from an unchecked nullable allocation
    (`struct S *s = q_nullable_alloc(); return s->a;`) risks null dereference
    in concrete execution and stays `Unknown` (never `Safe`). -/
theorem nullable_base_return_is_not_safe (m : MemberExprKind) :
    concreteOutcome .nullableUnchecked m = .nullDeref ∧
      gatewayVerdict .nullableUnchecked m = .unknown ∧
      gatewayVerdict .nullableUnchecked m ≠ .safe := by
  cases m <;> decide

/-- Returning a pointer field (`return s->next;`) on tracked `s` without
    release leaks/escapes in concrete execution and stays `Unknown`
    (never `Safe`). -/
theorem tracked_pointer_field_return_is_not_safe :
    concreteOutcome .trackedLive .pointerField = .leakOrEscapedPointer ∧
      gatewayVerdict .trackedLive .pointerField = .unknown ∧
      gatewayVerdict .trackedLive .pointerField ≠ .safe := by
  decide

/-- Returning a union-punned pointer member (`return u->p;`) stays `Unknown`
    (never `Safe`) for every base state (`reader.saw_union`). -/
theorem union_punned_pointer_return_always_unknown (b : BaseState) :
    gatewayVerdict b .unionPunnedPointer = .unknown ∧
      gatewayVerdict b .unionPunnedPointer ≠ .safe := by
  cases b <;> decide

/-- Returning through an incomplete or untyped (`void *`) pointer chain
    stays `Unknown` (never `Safe`) for every base state. -/
theorem incomplete_or_untyped_chain_always_unknown (b : BaseState) :
    gatewayVerdict b .incompleteOrUntypedChain = .unknown ∧
      gatewayVerdict b .incompleteOrUntypedChain ≠ .safe := by
  cases b <;> decide

/-- Returning through a `void *` cast-offset
    (`return *(int *)((char *)p + 4);`) stays `Unknown` (never `Safe`) for
    every base state. -/
theorem void_cast_offset_return_always_unknown (b : BaseState) :
    gatewayVerdict b .voidCastOffset = .unknown ∧
      gatewayVerdict b .voidCastOffset ≠ .safe := by
  cases b <;> decide

/-! ## Positive control theorems -/

/-- Returning a typed scalar member (`return s->a;`) from an untracked formal
    `struct S *s` executes cleanly (`ok`) and certifies `Safe`. -/
theorem untracked_formal_scalar_field_is_safe :
    concreteOutcome .untrackedFormal .scalarField = .ok ∧
      gatewayVerdict .untrackedFormal .scalarField = .safe := by
  decide

/-- Returning a nested value member (`return s->in.x;`) from an untracked
    formal `struct S *s` executes cleanly (`ok`) and certifies `Safe`. -/
theorem untracked_formal_nested_value_is_safe :
    concreteOutcome .untrackedFormal .nestedValueScalar = .ok ∧
      gatewayVerdict .untrackedFormal .nestedValueScalar = .safe := by
  decide

/-- Returning a typed scalar member chain (`return s->next->a;`) from an
    untracked formal `struct S *s` executes cleanly (`ok`) and certifies
    `Safe`. -/
theorem untracked_formal_typed_chain_is_safe :
    concreteOutcome .untrackedFormal .typedChainScalar = .ok ∧
      gatewayVerdict .untrackedFormal .typedChainScalar = .safe := by
  decide

/-! ## Master fail-closed soundness and corollaries -/

/-- **Master fail-closed soundness**: whenever the gateway certifies `Safe`
    for a return-position member expression, concrete execution produces
    `ok`. -/
theorem soundness_fail_closed
    (b : BaseState) (m : MemberExprKind)
    (hsafe : gatewayVerdict b m = .safe) :
    concreteOutcome b m = .ok := by
  cases b <;> cases m <;>
    simp_all [gatewayVerdict, returnMemberAdmitsShape, concreteOutcome]

/-- Corollary: no concrete use-after-free can ever be certified `Safe`. -/
theorem use_after_free_is_never_safe
    (b : BaseState) (m : MemberExprKind)
    (huaf : concreteOutcome b m = .useAfterFree) :
    gatewayVerdict b m ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed b m hsafe
  rw [huaf] at hok
  cases hok

/-- Corollary: no concrete null dereference can ever be certified `Safe`. -/
theorem null_deref_is_never_safe
    (b : BaseState) (m : MemberExprKind)
    (hnull : concreteOutcome b m = .nullDeref) :
    gatewayVerdict b m ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed b m hsafe
  rw [hnull] at hok
  cases hok

/-- Corollary: no concrete leak or unmodeled pointer escape can ever be
    certified `Safe`. -/
theorem leak_or_escape_is_never_safe
    (b : BaseState) (m : MemberExprKind)
    (hleak : concreteOutcome b m = .leakOrEscapedPointer) :
    gatewayVerdict b m ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed b m hsafe
  rw [hleak] at hok
  cases hok

/-- Corollary: no union-punning pointer escape can ever be certified `Safe`. -/
theorem union_punning_is_never_safe
    (b : BaseState) (m : MemberExprKind)
    (hunion : concreteOutcome b m = .unionPunningEscape) :
    gatewayVerdict b m ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed b m hsafe
  rw [hunion] at hok
  cases hok

/-- Corollary: no untyped memory access can ever be certified `Safe`. -/
theorem untyped_memory_access_is_never_safe
    (b : BaseState) (m : MemberExprKind)
    (huntyped : concreteOutcome b m = .untypedMemoryAccess) :
    gatewayVerdict b m ≠ .safe := by
  intro hsafe
  have hok := soundness_fail_closed b m hsafe
  rw [huntyped] at hok
  cases hok

/-! ## Bridges to `QCore.ReturnStrictMemberNull` and `QCore.IndirectChainAccess` -/

/-- Bridge to `QCore.ReturnStrictMemberNull` (rule 74v): a bare `r->f` read
    under B01 keeps family S's base obligation on `r`, so an undischarged
    (freed or nullable) base is never silently admitted. -/
theorem bridge_bare_member_read_keeps_base_obligation
    (r f : String) (ok : String → Bool) (later : Bool) :
    tipAdmits true [.ident r, .minus, .gt, .ident f] ok later = familySAdmits r ok :=
  the_bare_read_gets_family_s_verdict r f ok later

/-- Bridge to `QCore.IndirectChainAccess`: a chain whose final member is a
    pointer is refused by the scalar-chain reader. -/
theorem bridge_pointer_final_member_refused_by_scalar_chain
    (c : ChainedAccess.Chain) (l : ChainedAccess.Link)
    (last : c.links.getLast? = some l)
    (pointer : l.member = TypedFieldAccess.MemberType.pointer) :
    admitsScalarChain c = false :=
  a_pointer_final_member_refuses c l last pointer

/-- Bridge to `QCore.IndirectChainAccess`: a chain containing a non-continuable
    (incomplete or `void *` / untyped) intermediate link is refused by the
    scalar-chain reader. -/
theorem bridge_non_continuable_link_refused
    (c : ChainedAccess.Chain) (l : ChainedAccess.Link)
    (rest : List ChainedAccess.Link) (shape : c.links = l :: rest)
    (nonEmpty : rest ≠ []) (notTyped : l.continuable = false) :
    admitsScalarChain c = false :=
  a_non_continuable_intermediate_refuses c l rest shape nonEmpty notTyped

end QCore.ReturnTypedMemberReach
