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

/-!
# Union member interior address actual (`&P->member`) (card K7-UNION-MEMBER-ADDRESS-ACTUAL)

The abstract rule implemented by
`crates/qcore-c-gateway/src/union_member_address_actual.rs`, hooked in
`legacy_call_argument_access.rs` (`union_member_address_argument`) after older
lexical and typed call-argument routes decline, with `typed_position_shapes.rs`
routing union-member address actuals handed to callees through this rule.

## Shape and admission

For a call actual `&P->member` (modulo parentheses and Clang's implicit `NoOp`
or `T * -> [const] void *` conversion), e.g.,
`LZ4_prepareTable(&ctx->internal_donotuse, …)` in `LZ4_resetStream_fast` and
`LZ4HC_init_internal(&state->internal_donotuse, …)` in `LZ4_createHC`:

1. `borrowedFormal`: the actual sits at a `Borrowed` formal of a callee with a
   contract or `Safe` same-unit summary in force (never releasing, consuming,
   owned, out, stored, removed, beyond-arity, or uncontracted);
2. `uncastUnionArrowAddress`: the actual is `&P->member` with no explicit
   `CStyleCastExpr`, and `P` is a local variable or formal parameter (cast
   spellings such as `&((LZ4_streamHC_t *)p)->internal_donotuse` and
   `(void *)&ctx->internal_donotuse` stay refused);
3. `completeNonVolatileUnion`: `member` is a non-bit-field member of a complete
   `union` (`MemberStorage::Union`), and neither base nor member is `volatile`
   or `_Atomic`;
4. `addressableMemberType`: `member` is a non-pointer, non-array, non-function
   object (e.g. a struct arm such as `LZ4_stream_t_internal` or a scalar arm);
5. `notPunned`: rule 10w's union punning check passes — the enclosing function
   neither writes/increments/addresses another member of that union nor writes
   or addresses a whole object of the union's type;
6. `siblingsCustodyFree`: every sibling arm of the union (every member other
   than `member`) is custody-free (transitively scalar, enumeration, or array
   thereof), so a write through `&P->member` cannot clobber a custody-bearing
   sibling arm.

## C11 6.7.2.1p16 and custody soundness

By C11 6.7.2.1p16, a pointer to a union object points to each of its members,
so `&P->member` designates the same base object address as `P`. Lowering the
actual with `IndirectScalarAccess(P)` and `ArgumentReads(pointer_bases=[P])`
before the `Borrowed` call checks liveness and non-nullness of `P` (catching
null and use-after-release) and refuses if `P` owns sub-custody, while the
`Borrowed` call preserves the abstract custody state of `P` and every sibling
object.

## What this is not

Faithful Clang AST extraction, token matching, contract-environment resolution,
and the Rust-to-Lean correspondence are premises (trust boundary 28), not
proved here.
-/

namespace QCore.UnionMemberAddressActual

/-! ## The admission decision -/

inductive Decision where
  | admit
  | decline
  deriving DecidableEq, Repr

/-- `union_member_address_actual::decide`: admitted iff all six premises hold. -/
def decide (borrowedFormal uncastUnionArrowAddress completeNonVolatileUnion
    addressableMemberType notPunned siblingsCustodyFree : Bool) : Decision :=
  if borrowedFormal && uncastUnionArrowAddress && completeNonVolatileUnion &&
     addressableMemberType && notPunned && siblingsCustodyFree then
    .admit
  else
    .decline

/-- The decision vectors, row for row with
    `union_member_address_actual::DECISION_VECTORS`. -/
def decisionVectors :
    List (Bool × Bool × Bool × Bool × Bool × Bool × Decision) :=
  [ (true,  true,  true,  true,  true,  true,  .admit)
  , (false, true,  true,  true,  true,  true,  .decline)
  , (true,  false, true,  true,  true,  true,  .decline)
  , (true,  true,  false, true,  true,  true,  .decline)
  , (true,  true,  true,  false, true,  true,  .decline)
  , (true,  true,  true,  true,  false, true,  .decline)
  , (true,  true,  true,  true,  true,  false, .decline) ]

theorem decision_vectors_hold :
    decisionVectors.all
      (fun (bf, ua, cnv, amt, np, scf, r) => decide bf ua cnv amt np scf == r) = true := by
  decide

theorem admitted_iff_all_premises (bf ua cnv amt np scf : Bool) :
    decide bf ua cnv amt np scf = .admit ↔
      bf = true ∧ ua = true ∧ cnv = true ∧ amt = true ∧ np = true ∧ scf = true := by
  cases bf <;> cases ua <;> cases cnv <;> cases amt <;> cases np <;> cases scf <;>
    simp [decide]

/-- A non-`Borrowed` formal (releasing, consuming, owned, out, stored, removed,
    beyond-arity, or uncontracted) is refused. -/
theorem non_borrowed_formal_refused (ua cnv amt np scf : Bool) :
    decide false ua cnv amt np scf = .decline := by
  simp [decide]

/-- A cast spelling (`&((T *)p)->m`, `(void *)&p->m`) or non-arrow address is
    refused. -/
theorem cast_or_non_arrow_address_refused (bf cnv amt np scf : Bool) :
    decide bf false cnv amt np scf = .decline := by
  simp [decide]

/-- An incomplete, non-union, bit-field, `volatile`, or `_Atomic` union step is
    refused. -/
theorem incomplete_or_volatile_union_refused (bf ua amt np scf : Bool) :
    decide bf ua false amt np scf = .decline := by
  simp [decide]

/-- A pointer, array, or function-typed union member is refused. -/
theorem non_addressable_member_refused (bf ua cnv np scf : Bool) :
    decide bf ua cnv false np scf = .decline := by
  simp [decide]

/-- A union punned in the enclosing function (rule 10w) is refused. -/
theorem punned_union_refused (bf ua cnv amt scf : Bool) :
    decide bf ua cnv amt false scf = .decline := by
  simp [decide]

/-- A union with any custody-bearing sibling arm is refused. -/
theorem custody_bearing_sibling_refused (bf ua cnv amt np : Bool) :
    decide bf ua cnv amt np false = .decline := by
  simp [decide]

/-! ## C11 6.7.2.1p16 address identity and custody soundness -/

/-- Abstract pointer/custody state of the base pointer `P`. -/
inductive BaseStatus where
  /-- Unbound formal or live non-null allocation with no sub-custody. -/
  | liveNonNull
  /-- Null or possibly-null unchecked allocation. -/
  | maybeNull
  /-- Already released (`use_after_release`). -/
  | released
  /-- Live allocation owning sub-custody (field links / contained / collection). -/
  | ownsSubCustody
  deriving DecidableEq, Repr

/-- Abstract outcome of checking a base pointer before a `Borrowed` call. -/
inductive CheckOutcome where
  | ok
  | useAfterRelease
  | refused
  deriving DecidableEq, Repr

/-- Pre-call check (`IndirectScalarAccess(P)` followed by
    `ArgumentReads(pointer_bases=[P])`). -/
def checkBase (status : BaseStatus) : CheckOutcome :=
  match status with
  | .liveNonNull => .ok
  | .released => .useAfterRelease
  | .maybeNull => .refused
  | .ownsSubCustody => .refused

/-- C11 6.7.2.1p16: every member of a union object begins at offset 0 of that
    union object, so `&P->member` has the same base address as `P`. -/
def unionMemberOffset : Nat := 0

def unionMemberAddress (baseAddr : Nat) : Nat := baseAddr + unionMemberOffset

theorem unionMemberAddress_eq_base (baseAddr : Nat) :
    unionMemberAddress baseAddr = baseAddr := by
  simp [unionMemberAddress, unionMemberOffset]

/-- A `Borrowed` formal does not change the base pointer's custody status. -/
def borrowedCallEffect (status : BaseStatus) : BaseStatus := status

/-- Lowered execution of `callee(&P->member)` at a `Borrowed` formal when
    admitted: first `checkBase status`, then `borrowedCallEffect status`. -/
def runAdmittedBorrowed (status : BaseStatus) : CheckOutcome × BaseStatus :=
  (checkBase status, borrowedCallEffect status)

/-- On a live, non-null, sub-custody-free base, the lowered call succeeds and
    preserves the custody state. -/
theorem live_base_admitted_and_preserved :
    runAdmittedBorrowed .liveNonNull = (.ok, .liveNonNull) := rfl

/-- On a released base, the pre-call check reports `useAfterRelease` (never
    `ok`). -/
theorem released_base_caught_as_uaf :
    (runAdmittedBorrowed .released).1 = .useAfterRelease := rfl

/-- On a null or possibly-null base, the pre-call check fails closed
    (`refused`, never `ok`). -/
theorem maybe_null_base_refused :
    (runAdmittedBorrowed .maybeNull).1 = .refused := rfl

/-- On a base owning sub-custody, `ArgumentReads` fails closed (`refused`,
    never `ok`). -/
theorem sub_custody_base_refused :
    (runAdmittedBorrowed .ownsSubCustody).1 = .refused := rfl

/-- The `Borrowed` call never alters the base's custody status. -/
theorem borrowed_call_preserves_status (status : BaseStatus) :
    (runAdmittedBorrowed status).2 = status := rfl

/-- A check succeeds if and only if the base is live, non-null, and owns no
    sub-custody. -/
theorem check_ok_iff_live_non_null (status : BaseStatus) :
    checkBase status = .ok ↔ status = .liveNonNull := by
  cases status <;> simp [checkBase]

end QCore.UnionMemberAddressActual
