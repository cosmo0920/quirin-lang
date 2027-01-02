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
# Struct-by-value results (`mpack_read_tag` / `mpack_peek_tag`, card `MPACK-STRUCT-RESULT-BY-VALUE`)

Formalizes the fail-closed contract-loader and declared-ABI agreement rules
for C functions returning a `struct`/`union` by value (such as
`mpack_tag_t mpack_read_tag(mpack_reader_t *reader)` and
`mpack_tag_t mpack_peek_tag(mpack_reader_t *reader)`):

1. **Loader custody restriction on `-> record`** (`contract_loader.rs`):
   - A by-value record result (`RECORD_ABI_TYPE = "record"`) admits **only**
     `resource_return_none()` with no `resource_return_kind(...)`.
   - Any custody-bearing return mode (`owned`, `reallocated`, `derived`,
     `slotPointee`, or any non-heap kind) on `-> record` is rejected at load
     time.
2. **Declared-ABI projection for by-value struct returns** (`legacy_declared_abi.rs`,
   `aggregate_value.rs`):
   - A C by-value `struct`/`union` return type projects to `some .record`
     **only** when the analysed unit's Clang AST verifies the record is
     complete and transitively scalar-only (`TypeClass::CustodyFree`).
   - Any pointer-bearing or incomplete/unread struct return projects to `none`
     and is withdrawn with `AbiRefusal.unreadableDeclaration`, regardless of
     the declared v1 return spelling.
   - Any attempt to declare a scalar, pointer, or `unit` v1 return spelling
     for a C function returning a struct by value never agrees: it is
     ABI-withdrawn (`returnTypeDisagreement` for a custody-free struct, or
     `unreadableDeclaration` for a pointer-bearing/incomplete struct) and
     fails closed to `AnalysisStatus.unknown`.
3. **Undeclared struct-by-value callee fail-closed soundness**:
   - Calling an undeclared `mpack_read_tag` / `mpack_peek_tag` fails closed
     to `AnalysisStatus.unknown` and blocks `AnalysisStatus.safe` in any
     enclosing caller.
4. **Out-pointer positive control**:
   - Passing `mpack_tag_t *` as a borrowed `ptr<mut, u8>` out-pointer
     parameter with a scalar (`i32`) or `unit` return type agrees with the C
     ABI and certifies `AnalysisStatus.safe` when local obligations are
     balanced (while still catching local leaks as `AnalysisStatus.unsafe_`).

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs` (`RECORD_ABI_TYPE`, `result_abi_types`)
* `crates/qcore-c-gateway/src/legacy_declared_abi.rs` (`project_scalar`, `AbiRefusal`)
* `crates/qcore-c-gateway/src/aggregate_value.rs` (`is_custody_free_record_spelling`)
* `crates/qcore-c-gateway/tests/mpack_struct_result_by_value.rs`
-/

namespace QCore.MpackStructResultByValue

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / the four-value verdict lattice
    `Safe < Pending < Unknown < Unsafe`. -/
inductive AnalysisStatus where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

/-- Lattice rank for `Safe < Pending < Unknown < Unsafe`. -/
def statusRank : AnalysisStatus → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Monotone join on the four-value verdict lattice (`§L21.2`). -/
def joinStatus (a b : AnalysisStatus) : AnalysisStatus :=
  if statusRank a ≥ statusRank b then a else b

theorem joinStatus_safe_left (b : AnalysisStatus) :
    joinStatus .safe b = b := by
  cases b <;> rfl

theorem joinStatus_safe_right (a : AnalysisStatus) :
    joinStatus a .safe = a := by
  cases a <;> rfl

theorem joinStatus_unknown_never_safe (a : AnalysisStatus) :
    joinStatus a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinStatus_unsafe_never_safe (a : AnalysisStatus) :
    joinStatus a .unsafe_ ≠ .safe := by
  cases a <;> decide

theorem joinStatus_comm (a b : AnalysisStatus) :
    joinStatus a b = joinStatus b a := by
  cases a <;> cases b <;> rfl

theorem joinStatus_idem (a : AnalysisStatus) :
    joinStatus a a = a := by
  cases a <;> rfl

/-! ## 2. Declared v1 result ABI vocabulary and loader custody gate -/

/-- Result ABI classes in the resource-contract v1 vocabulary. -/
inductive DeclaredResultAbi where
  /-- `-> unit` (C `void`). -/
  | unit
  /-- Scalar arithmetic return (`-> i32`, `-> u64`, `-> usize`, ...). -/
  | scalar
  /-- Pointer return (`-> ptr<mut, u8>`, `-> ptr<const, u8>`, ...). -/
  | pointer
  /-- By-value record projection (`-> record`, `RECORD_ABI_TYPE`). -/
  | record
  deriving DecidableEq, Repr

/-- Return custody modes expressible in resource-contract v1. -/
inductive ReturnCustodyMode where
  /-- `resource_return_none()` with no `resource_return_kind`. -/
  | none
  /-- `resource_return_owned(nullable|nonnull)`. -/
  | owned
  /-- `resource_return_reallocated(p, ...)`. -/
  | reallocated
  /-- `resource_return_alias` / `resource_return_interior` / `resource_return_borrowed_from`. -/
  | derived
  /-- `resource_return_slot_pointee(p)`. -/
  | slotPointee
  /-- Any `resource_return_kind(KIND)` annotation. -/
  | nonHeapKind
  deriving DecidableEq, Repr

/-- Loader admissibility gate for `(return_type, return_mode)` matching
    `contract_loader.rs`: `-> record` and `-> unit` admit only
    `resource_return_none()`; plain scalars admit `none` (descriptor integers
    carry a separate `i32` + `descriptor` kind gate); pointers admit all
    pointer return modes. -/
def loaderAdmitsReturn (abi : DeclaredResultAbi) (mode : ReturnCustodyMode) : Bool :=
  match abi, mode with
  | .record, .none => true
  | .record, _ => false
  | .unit, .none => true
  | .unit, _ => false
  | .scalar, .none => true
  | .scalar, _ => false
  | .pointer, _ => true

theorem loader_record_admits_only_none (mode : ReturnCustodyMode) :
    loaderAdmitsReturn .record mode = true ↔ mode = .none := by
  cases mode <;> simp [loaderAdmitsReturn]

theorem loader_record_rejects_owned :
    loaderAdmitsReturn .record .owned = false := rfl

theorem loader_record_rejects_reallocated :
    loaderAdmitsReturn .record .reallocated = false := rfl

theorem loader_record_rejects_derived :
    loaderAdmitsReturn .record .derived = false := rfl

theorem loader_record_rejects_slotPointee :
    loaderAdmitsReturn .record .slotPointee = false := rfl

theorem loader_record_rejects_nonHeapKind :
    loaderAdmitsReturn .record .nonHeapKind = false := rfl

/-! ## 3. C return-type classification and declared-ABI comparison -/

/-- Clang AST classification of a C `struct`/`union` type
    (`aggregate_value.rs::is_custody_free_record_spelling`). -/
inductive RecordCustodyClass where
  /-- Complete record whose members are transitively scalar-only
      (`TypeClass::CustodyFree`, e.g. `mpack_tag_t`). -/
  | custodyFree
  /-- Record containing at least one pointer member (directly or nested). -/
  | pointerBearing
  /-- Incomplete, forward-only, volatile/`_Atomic`, or unread record. -/
  | incompleteOrUnread
  deriving DecidableEq, Repr

/-- C return type of a callee declaration in the analysed translation unit. -/
inductive CReturnType where
  | cVoid
  | cScalar
  | cPointer
  | cStructByValue (cls : RecordCustodyClass)
  deriving DecidableEq, Repr

/-- Mirror of `legacy_declared_abi.rs::project_scalar` at `result = true`:
    a by-value struct/union result projects to `some .record` iff Clang's AST
    verifies `RecordCustodyClass.custodyFree`. -/
def projectCReturn : CReturnType → Option DeclaredResultAbi
  | .cVoid => some .unit
  | .cScalar => some .scalar
  | .cPointer => some .pointer
  | .cStructByValue .custodyFree => some .record
  | .cStructByValue .pointerBearing => none
  | .cStructByValue .incompleteOrUnread => none

/-- Refusal reasons relevant to return-type ABI agreement
    (`legacy_declared_abi.rs::AbiRefusal`). -/
inductive AbiRefusal where
  | returnTypeDisagreement
  | unreadableDeclaration
  deriving DecidableEq, Repr

/-- Outcome of comparing a C declaration's return type against a declared v1
    contract result spelling (`legacy_declared_abi.rs::AbiOutcome`). -/
inductive AbiOutcome where
  | agreed
  | withdrawn (refusal : AbiRefusal)
  deriving DecidableEq, Repr

/-- Compare the C return type against the declared v1 result ABI spelling. -/
def compareReturnAbi (cRet : CReturnType) (decl : DeclaredResultAbi) : AbiOutcome :=
  match projectCReturn cRet with
  | none => .withdrawn .unreadableDeclaration
  | some proj =>
      if proj == decl then .agreed else .withdrawn .returnTypeDisagreement

theorem struct_by_value_never_agrees_with_scalar (cls : RecordCustodyClass) :
    compareReturnAbi (.cStructByValue cls) .scalar ≠ .agreed := by
  cases cls <;> decide

theorem struct_by_value_never_agrees_with_pointer (cls : RecordCustodyClass) :
    compareReturnAbi (.cStructByValue cls) .pointer ≠ .agreed := by
  cases cls <;> decide

theorem struct_by_value_never_agrees_with_unit (cls : RecordCustodyClass) :
    compareReturnAbi (.cStructByValue cls) .unit ≠ .agreed := by
  cases cls <;> decide

theorem custody_free_struct_mismatched_decl_is_return_type_disagreement
    (decl : DeclaredResultAbi) (h : decl ≠ .record) :
    compareReturnAbi (.cStructByValue .custodyFree) decl =
      .withdrawn .returnTypeDisagreement := by
  cases decl <;> simp_all [compareReturnAbi, projectCReturn]

theorem pointer_bearing_struct_always_unreadable (decl : DeclaredResultAbi) :
    compareReturnAbi (.cStructByValue .pointerBearing) decl =
      .withdrawn .unreadableDeclaration := by
  cases decl <;> rfl

theorem incomplete_struct_always_unreadable (decl : DeclaredResultAbi) :
    compareReturnAbi (.cStructByValue .incompleteOrUnread) decl =
      .withdrawn .unreadableDeclaration := by
  cases decl <;> rfl

theorem custody_free_struct_agrees_iff_record (decl : DeclaredResultAbi) :
    compareReturnAbi (.cStructByValue .custodyFree) decl = .agreed ↔
      decl = .record := by
  cases decl <;> simp [compareReturnAbi, projectCReturn]

theorem out_pointer_scalar_control_agrees :
    compareReturnAbi .cScalar .scalar = .agreed := rfl

theorem out_pointer_unit_control_agrees :
    compareReturnAbi .cVoid .unit = .agreed := rfl

/-! ## 4. End-to-end fail-closed call and caller verdicts -/

/-- Contract standing for a callee in the analysed translation unit. -/
inductive CalleeContract where
  /-- No contract declared for the callee. -/
  | undeclared
  /-- Declared contract with result ABI spelling `abi` and return mode `mode`. -/
  | declared (abi : DeclaredResultAbi) (mode : ReturnCustodyMode)
  deriving DecidableEq, Repr

/-- Verdict of a single call to a callee with C return type `cRet` under
    contract standing `contract`. Every undeclared callee, loader-rejected
    return mode, or ABI-withdrawn declaration fails closed to `unknown`. -/
def callVerdict (cRet : CReturnType) (contract : CalleeContract) : AnalysisStatus :=
  match contract with
  | .undeclared => .unknown
  | .declared abi mode =>
      if loaderAdmitsReturn abi mode && (compareReturnAbi cRet abi == .agreed) then
        .safe
      else
        .unknown

/-- Verdict of an enclosing caller with local custody status `localStatus`
    (e.g. `safe` for a balanced local allocation, `unsafe_` for a leaked local
    allocation) that invokes the callee. -/
def callerVerdict (localStatus : AnalysisStatus) (cRet : CReturnType)
    (contract : CalleeContract) : AnalysisStatus :=
  joinStatus localStatus (callVerdict cRet contract)

/-- Undeclared `mpack_read_tag` / `mpack_peek_tag` fails closed to `unknown`. -/
theorem undeclared_struct_by_value_fails_closed (cls : RecordCustodyClass) :
    callVerdict (.cStructByValue cls) .undeclared = .unknown := rfl

/-- An enclosing caller invoking an undeclared struct-by-value callee never
    certifies `safe`. -/
theorem undeclared_struct_by_value_caller_never_safe
    (localStatus : AnalysisStatus) (cls : RecordCustodyClass) :
    callerVerdict localStatus (.cStructByValue cls) .undeclared ≠ .safe := by
  simp [callerVerdict, undeclared_struct_by_value_fails_closed]
  exact joinStatus_unknown_never_safe localStatus

/-- Any non-`record` v1 contract declaration (`unit`, `scalar`, `pointer`) on a
    C function returning a struct by value is ABI-withdrawn fail-closed to
    `unknown`. -/
theorem mismatched_v1_decl_on_struct_by_value_fails_closed
    (cls : RecordCustodyClass) (abi : DeclaredResultAbi) (mode : ReturnCustodyMode)
    (h : abi ≠ .record) :
    callVerdict (.cStructByValue cls) (.declared abi mode) = .unknown := by
  cases cls <;> cases abi <;> cases mode <;> simp_all [callVerdict, loaderAdmitsReturn, compareReturnAbi, projectCReturn]

/-- An enclosing caller invoking a struct-by-value callee with a mismatched
    scalar/pointer/unit v1 contract never certifies `safe`. -/
theorem mismatched_v1_decl_on_struct_by_value_caller_never_safe
    (localStatus : AnalysisStatus) (cls : RecordCustodyClass)
    (abi : DeclaredResultAbi) (mode : ReturnCustodyMode)
    (h : abi ≠ .record) :
    callerVerdict localStatus (.cStructByValue cls) (.declared abi mode) ≠ .safe := by
  rw [callerVerdict, mismatched_v1_decl_on_struct_by_value_fails_closed cls abi mode h]
  exact joinStatus_unknown_never_safe localStatus

/-- A pointer-bearing struct returned by value always fails closed to `unknown`,
    even under `-> record` + `resource_return_none()`. -/
theorem pointer_bearing_struct_by_value_always_unknown (contract : CalleeContract) :
    callVerdict (.cStructByValue .pointerBearing) contract = .unknown := by
  cases contract with
  | undeclared => rfl
  | declared abi mode =>
      cases abi <;> cases mode <;> rfl

/-- An incomplete or unread struct returned by value always fails closed to
    `unknown`. -/
theorem incomplete_struct_by_value_always_unknown (contract : CalleeContract) :
    callVerdict (.cStructByValue .incompleteOrUnread) contract = .unknown := by
  cases contract with
  | undeclared => rfl
  | declared abi mode =>
      cases abi <;> cases mode <;> rfl

/-- A custody-free struct returned by value (such as `mpack_tag_t`) certifies
    `safe` iff declared with `-> record` and `resource_return_none()`. -/
theorem custody_free_struct_by_value_safe_iff_record_none
    (abi : DeclaredResultAbi) (mode : ReturnCustodyMode) :
    callVerdict (.cStructByValue .custodyFree) (.declared abi mode) = .safe ↔
      (abi = .record ∧ mode = .none) := by
  cases abi <;> cases mode <;> simp [callVerdict, loaderAdmitsReturn, compareReturnAbi, projectCReturn]

/-- Out-pointer positive control returning a scalar (`int`) with
    `resource_return_none()` certifies `safe`. -/
theorem out_pointer_scalar_positive_control_safe :
    callVerdict .cScalar (.declared .scalar .none) = .safe := rfl

/-- Out-pointer positive control returning `void` (`-> unit`) with
    `resource_return_none()` certifies `safe`. -/
theorem out_pointer_unit_positive_control_safe :
    callVerdict .cVoid (.declared .unit .none) = .safe := rfl

/-- Balanced local allocation alongside an out-pointer positive control
    certifies `safe`. -/
theorem balanced_local_alloc_with_out_pointer_safe :
    callerVerdict .safe .cScalar (.declared .scalar .none) = .safe := rfl

/-- A leaked local allocation alongside an out-pointer positive control still
    fails closed as `unsafe_`. -/
theorem leaked_local_alloc_with_out_pointer_unsafe :
    callerVerdict .unsafe_ .cScalar (.declared .scalar .none) = .unsafe_ := rfl

/-! ## 5. Concrete conformance witness -/

/-- End-to-end concrete witness matching
    `crates/qcore-c-gateway/tests/mpack_struct_result_by_value.rs`. -/
theorem concrete_mpack_struct_result_by_value_witness :
    -- 1. Undeclared mpack_read_tag / mpack_peek_tag -> Unknown.
    callVerdict (.cStructByValue .custodyFree) .undeclared = .unknown ∧
    -- 2. Mismatched scalar / pointer / unit v1 contracts -> ABI-withdrawn Unknown.
    compareReturnAbi (.cStructByValue .custodyFree) .scalar =
      .withdrawn .returnTypeDisagreement ∧
    compareReturnAbi (.cStructByValue .custodyFree) .pointer =
      .withdrawn .returnTypeDisagreement ∧
    compareReturnAbi (.cStructByValue .custodyFree) .unit =
      .withdrawn .returnTypeDisagreement ∧
    callVerdict (.cStructByValue .custodyFree) (.declared .scalar .none) = .unknown ∧
    callVerdict (.cStructByValue .custodyFree) (.declared .pointer .owned) = .unknown ∧
    callVerdict (.cStructByValue .custodyFree) (.declared .unit .none) = .unknown ∧
    -- 3. Pointer-bearing struct return -> UnreadableDeclaration, Unknown even under -> record.
    compareReturnAbi (.cStructByValue .pointerBearing) .record =
      .withdrawn .unreadableDeclaration ∧
    callVerdict (.cStructByValue .pointerBearing) (.declared .record .none) = .unknown ∧
    -- 4. Custody-free mpack_tag_t under -> record + resource_return_none() -> Safe,
    --    while -> record + owned is rejected at load time.
    callVerdict (.cStructByValue .custodyFree) (.declared .record .none) = .safe ∧
    callVerdict (.cStructByValue .custodyFree) (.declared .record .owned) = .unknown ∧
    -- 5. Out-pointer positive controls (scalar and unit) -> Safe; local leak -> Unsafe.
    callerVerdict .safe .cScalar (.declared .scalar .none) = .safe ∧
    callerVerdict .safe .cVoid (.declared .unit .none) = .safe ∧
    callerVerdict .unsafe_ .cScalar (.declared .scalar .none) = .unsafe_ := by
  decide

end QCore.MpackStructResultByValue
