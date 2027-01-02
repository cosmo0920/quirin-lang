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
# Fail-closed byte-writer contract and custody boundary (`RSCM-BYTE-WRITER-CLAUSE`)

Formalizes the fail-closed conformance boundary for card
**RSCM-BYTE-WRITER-CLAUSE** (byte-writing callees across gateway modules:
`memcpy`, `memmove`, `memset`, `bcopy`, `bzero`, `explicit_bzero`, buffer
writers, and compiler builtins):

1. **Distinct byte-writer readings and consumer narrowing (`ByteWriterKind`,
   `Consumer`)**:
   * Reconciled byte-writing callees carry distinct destination-argument
     semantics: copying into argument 0 (`memcpy`, `memmove`), copying into
     argument 1 (`bcopy`), filling argument 0 (`memset`, `bzero`,
     `explicit_bzero`), and general buffer writes (`memccpy`, `strcpy`,
     `strncpy`, `read`, `fread`, `recv`).
   * Each gateway consumer (`callbackCopiers`, `callbackFillers`,
     `wholeWriters`, `nullDerefObjectFill`, `loopBufferWriters`) preserves its
     own narrowing: moving callee facts does not widen narrower consumers.
2. **Contract and custody fail-closed boundary (`byteWriterVerdict`)**:
   * An uncontracted custom byte-writer (`my_memcpy`, `my_memset`) always
     produces `Verdict.unknown`, never `Verdict.safe`.
   * A contracted byte-writer (`memset`/`memcpy`/`memmove` with
     `resource_borrowed`) invoked on a released buffer produces
     `Verdict.unsafe_` (`UseAfterRelease`), never `Verdict.safe`.
   * A byte-writer whose destination reaches an active out-slot after store
     (directly via `out` or via a mutable pointer that may alias caller memory)
     or takes the address of a live tracked pointer local (`&p`) produces
     `Verdict.unknown`, never `Verdict.safe`.
   * A contracted borrowed byte-writer on a live allocated buffer (or scalar
     buffer) with no clobbered out-slot or tracked pointer local certifies
     `Verdict.safe`, and remains `Verdict.safe` when followed by `q_free`.
3. **Monotone sequence composition (`joinVerdict`)**:
   * Following any non-`Safe` byte-writer call with a valid `q_free` or other
     safe step never upgrades the verdict to `Verdict.safe`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_classify.rs` (uncontracted call refusal &
  address-of lexical gate)
* `crates/qcore-c-gateway/src/legacy_transfer.rs` (`Borrowed` liveness check)
* `crates/qcore-c-gateway/src/legacy_out_slot_call_write.rs` (out-slot call
  write aliasing / poisoning)
* `crates/qcore-c-gateway/src/callback_member_closure.rs` (`COPIERS`, `FILLERS`)
* `crates/qcore-c-gateway/src/constructed_state.rs` (`WHOLE_WRITERS`)
* `crates/qcore-c-gateway/src/null_deref/scope.rs` (`is_object_fill`)
* `crates/qcore-c-gateway/tests/rscm_byte_writer_clause.rs`
-/

namespace QCore.RscmByteWriterClause

/-! ## 1. Byte-writer readings and consumer narrowing -/

/-- Distinct byte-writing callee readings reconciled by
    `RUST-SIDE-CONTRACT-MIGRATION` phase 3. -/
inductive ByteWriterKind where
  /-- Copies bytes into argument 0 (`memcpy`, `memmove`, and builtins). -/
  | copyIntoArg0
  /-- Copies bytes into argument 1 (`bcopy`). -/
  | copyIntoArg1
  /-- Fills argument 0 with a single byte value (`memset`, `bzero`, `explicit_bzero`, and builtins). -/
  | fillArg0
  /-- Writes into a buffer at argument 0 without whole-object copy/fill (`memccpy`, `strcpy`, `strncpy`, `read`, `fread`, `recv`). -/
  | bufferWriteArg0
  deriving DecidableEq, Repr

/-- Zero-based destination argument index of each byte-writer reading. -/
def destinationArg : ByteWriterKind → Nat
  | .copyIntoArg0 => 0
  | .copyIntoArg1 => 1
  | .fillArg0 => 0
  | .bufferWriteArg0 => 0

theorem bcopy_arg_position_is_one :
    destinationArg .copyIntoArg1 = 1 := rfl

theorem arg0_writers_have_position_zero (k : ByteWriterKind)
    (h : k ≠ .copyIntoArg1) :
    destinationArg k = 0 := by
  cases k <;> simp_all [destinationArg]

/-- Gateway consumers that read byte-writer callee facts. -/
inductive Consumer where
  /-- `callback_member_closure::COPIERS` -/
  | callbackCopiers
  /-- `callback_member_closure::FILLERS` -/
  | callbackFillers
  /-- `constructed_state::WHOLE_WRITERS` -/
  | wholeWriters
  /-- `null_deref::scope::is_object_fill` -/
  | nullDerefObjectFill
  /-- `loop_owner_premises_instance::byte_functions` -/
  | loopBufferWriters
  deriving DecidableEq, Repr

/-- Narrowing predicate: whether `consumer` admits a callee of reading `k`. -/
def consumerAdmits : Consumer → ByteWriterKind → Bool
  | .callbackCopiers, .copyIntoArg0 => true
  | .callbackCopiers, .copyIntoArg1 => true
  | .callbackCopiers, _ => false
  | .callbackFillers, .fillArg0 => true
  | .callbackFillers, _ => false
  | .wholeWriters, .copyIntoArg0 => true
  | .wholeWriters, .copyIntoArg1 => true
  | .wholeWriters, .fillArg0 => true
  | .wholeWriters, .bufferWriteArg0 => false
  | .nullDerefObjectFill, .copyIntoArg0 => true
  | .nullDerefObjectFill, .fillArg0 => true
  | .nullDerefObjectFill, _ => false
  | .loopBufferWriters, _ => true

theorem buffer_write_not_callback_copier :
    consumerAdmits .callbackCopiers .bufferWriteArg0 = false := rfl

theorem buffer_write_not_whole_writer :
    consumerAdmits .wholeWriters .bufferWriteArg0 = false := rfl

theorem bcopy_not_null_deref_object_fill :
    consumerAdmits .nullDerefObjectFill .copyIntoArg1 = false := rfl

theorem callback_copier_disjoint_from_filler (k : ByteWriterKind) :
    ¬ (consumerAdmits .callbackCopiers k = true ∧ consumerAdmits .callbackFillers k = true) := by
  cases k <;> simp [consumerAdmits]

theorem whole_writers_exact_union_of_copiers_and_fillers (k : ByteWriterKind) :
    consumerAdmits .wholeWriters k =
      (consumerAdmits .callbackCopiers k || consumerAdmits .callbackFillers k) := by
  cases k <;> rfl

/-! ## 2. Contract, buffer custody, and out-slot / pointer-slot clobbering -/

/-- Four-value-compatible verdict domain (`Safe < Unknown < Unsafe`). -/
inductive Verdict where
  | safe
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Join in the verdict lattice (`Safe < Unknown < Unsafe`). -/
def joinVerdict : Verdict → Verdict → Verdict
  | .unsafe_, _ => .unsafe_
  | _, .unsafe_ => .unsafe_
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Contract standing of the byte-writing callee. -/
inductive CalleeContract where
  /-- No contract in force (e.g. custom `my_memcpy`, `my_memset`). -/
  | uncontracted
  /-- Contracted with `resource_borrowed` on its destination parameter. -/
  | contractedBorrowed (kind : ByteWriterKind)
  deriving DecidableEq, Repr

/-- Custody state of the destination buffer at the byte-writer call site. -/
inductive BufferState where
  /-- Live owned heap allocation. -/
  | liveOwned
  /-- Already released allocation (`UseAfterRelease` on any borrowed use). -/
  | released
  /-- Non-tracked scalar / stack byte buffer. -/
  | unownedScalar
  deriving DecidableEq, Repr

/-- Interaction of the byte-writer call with active out-slots and tracked
    pointer locals. -/
inductive PointerSlotEffect where
  /-- No active out-slot or tracked pointer local is reachable by the write. -/
  | noPointerSlotClobber
  /-- An active out-slot exists, but the byte-writer destination is provably
      disjoint (e.g. fresh local scalar buffer or fresh buffer before store). -/
  | activeOutSlotDisjoint
  /-- The byte-writer destination is an active out-slot (`out`) or a mutable
      pointer that may alias caller memory after an out-slot store. -/
  | activeOutSlotReached
  /-- The byte-writer destination takes the address of a live tracked pointer
      local (`&p`), which may overwrite the tracked pointer's bytes. -/
  | trackedPointerLocalAddressed
  deriving DecidableEq, Repr

/-- Fail-closed verdict for a byte-writer call site. -/
def byteWriterVerdict
    (callee : CalleeContract)
    (buf : BufferState)
    (slot : PointerSlotEffect) : Verdict :=
  match callee with
  | .uncontracted => .unknown
  | .contractedBorrowed _ =>
    match buf with
    | .released => .unsafe_
    | .liveOwned | .unownedScalar =>
      match slot with
      | .noPointerSlotClobber | .activeOutSlotDisjoint => .safe
      | .activeOutSlotReached | .trackedPointerLocalAddressed => .unknown

/-! ## 3. Negative fail-closed boundary theorems -/

theorem uncontracted_byte_writer_is_unknown
    (buf : BufferState) (slot : PointerSlotEffect) :
    byteWriterVerdict .uncontracted buf slot = .unknown := rfl

theorem uncontracted_byte_writer_never_safe
    (buf : BufferState) (slot : PointerSlotEffect) :
    byteWriterVerdict .uncontracted buf slot ≠ .safe := by
  simp [byteWriterVerdict]

theorem released_buffer_byte_write_is_unsafe
    (k : ByteWriterKind) (slot : PointerSlotEffect) :
    byteWriterVerdict (.contractedBorrowed k) .released slot = .unsafe_ := rfl

theorem released_buffer_byte_write_never_safe
    (callee : CalleeContract) (slot : PointerSlotEffect) :
    byteWriterVerdict callee .released slot ≠ .safe := by
  cases callee <;> simp [byteWriterVerdict]

theorem active_out_slot_clobber_is_unknown
    (k : ByteWriterKind) (buf : BufferState) (hLive : buf ≠ .released) :
    byteWriterVerdict (.contractedBorrowed k) buf .activeOutSlotReached = .unknown := by
  cases buf <;> simp_all [byteWriterVerdict]

theorem active_out_slot_clobber_never_safe
    (callee : CalleeContract) (buf : BufferState) :
    byteWriterVerdict callee buf .activeOutSlotReached ≠ .safe := by
  cases callee with
  | uncontracted => simp [byteWriterVerdict]
  | contractedBorrowed k => cases buf <;> simp [byteWriterVerdict]

theorem tracked_pointer_local_clobber_is_unknown
    (k : ByteWriterKind) (buf : BufferState) (hLive : buf ≠ .released) :
    byteWriterVerdict (.contractedBorrowed k) buf .trackedPointerLocalAddressed = .unknown := by
  cases buf <;> simp_all [byteWriterVerdict]

theorem tracked_pointer_local_clobber_never_safe
    (callee : CalleeContract) (buf : BufferState) :
    byteWriterVerdict callee buf .trackedPointerLocalAddressed ≠ .safe := by
  cases callee with
  | uncontracted => simp [byteWriterVerdict]
  | contractedBorrowed k => cases buf <;> simp [byteWriterVerdict]

/-! ## 4. Positive controls and full characterization -/

theorem contracted_borrowed_live_buffer_certifies_safe
    (k : ByteWriterKind) :
    byteWriterVerdict (.contractedBorrowed k) .liveOwned .noPointerSlotClobber = .safe := rfl

theorem contracted_borrowed_fresh_buffer_disjoint_out_slot_certifies_safe
    (k : ByteWriterKind) :
    byteWriterVerdict (.contractedBorrowed k) .liveOwned .activeOutSlotDisjoint = .safe := rfl

theorem contracted_borrowed_scalar_buffer_certifies_safe
    (k : ByteWriterKind) :
    byteWriterVerdict (.contractedBorrowed k) .unownedScalar .noPointerSlotClobber = .safe := rfl

theorem safe_iff_contracted_non_released_non_clobbering
    (callee : CalleeContract) (buf : BufferState) (slot : PointerSlotEffect) :
    byteWriterVerdict callee buf slot = .safe ↔
      (∃ k, callee = .contractedBorrowed k) ∧
      (buf = .liveOwned ∨ buf = .unownedScalar) ∧
      (slot = .noPointerSlotClobber ∨ slot = .activeOutSlotDisjoint) := by
  cases callee with
  | uncontracted =>
    simp [byteWriterVerdict]
  | contractedBorrowed k =>
    cases buf <;> cases slot <;> simp [byteWriterVerdict]

/-! ## 5. Sequence composition with trailing release (`q_free`) -/

theorem joinVerdict_safe_right (v : Verdict) :
    joinVerdict v .safe = v := by
  cases v <;> rfl

theorem non_safe_byte_writer_with_trailing_free_never_safe
    (callee : CalleeContract) (buf : BufferState) (slot : PointerSlotEffect)
    (hNonSafe : byteWriterVerdict callee buf slot ≠ .safe) :
    joinVerdict (byteWriterVerdict callee buf slot) .safe ≠ .safe := by
  rw [joinVerdict_safe_right]
  exact hNonSafe

theorem contracted_live_byte_writer_then_free_certifies_safe
    (k : ByteWriterKind) :
    joinVerdict (byteWriterVerdict (.contractedBorrowed k) .liveOwned .noPointerSlotClobber) .safe =
      .safe := rfl

end QCore.RscmByteWriterClause
