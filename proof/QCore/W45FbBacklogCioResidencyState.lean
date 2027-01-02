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

import QCore.RelationalPost

/-!
# ChunkIO residency post-states by return code & OB-9 fail-closed soundness (card `W45-FB-BACKLOG-CIO-RESIDENCY-STATE`)

Formalizes the ChunkIO residency state machine (`up` / `down` / `closed` /
`indeterminate`) by return code (`CIO_OK = 0`, `CIO_ERROR = -1`,
`CIO_RETRY = -2`, `CIO_CORRUPTED = -3`) for `cio_chunk_up_force`,
`cio_chunk_down`, and `cio_chunk_close` (Fluent Bit `046accf6`, `lib/chunkio`
`66910c10`), and proves fail-closed soundness for backlog obligation OB-9
("each chunk ends the pass in exactly one state") under `resource_contract_v1`:

1. **ChunkIO residency by return code:**
   * `cio_chunk_up_force` returning `CIO_OK` (`0`) leaves a live chunk `.up`
     for both memory and file stores (the single residency fact decided by the
     return code alone).
   * `CIO_ERROR` (`-1`) leaves residency `.indeterminate` (refusal arms leave
     residency unchanged; size/resize/map failures leave `fd` open or store
     `MAP_FAILED` so `cio_chunk_is_up` may read either `TRUE` or `FALSE`).
   * `CIO_RETRY` (`-2`) is never returned at `046accf6` and yields
     `.indeterminate`.
   * `CIO_CORRUPTED` (`-3`) yields `.down` only under the syscall premise that
     `munmap(2)` and `close(2)` succeed (both return values are ignored in
     `lib/chunkio`); without that premise it yields `.indeterminate`.
   * `cio_chunk_down` returning `CIO_OK` (`0`) leaves a `.file` chunk `.down`
     and a `.memory` chunk `.up` (store-type dependent via `ch->st->type`).
   * `error_n` is exact: `0` on `CIO_OK` and `CIO_ERROR`, nonzero
     (`CIO_ERR_PERMISSION` / `_BAD_LAYOUT` / `_BAD_FILE_SIZE` /
     `_BAD_CHECKSUM`) on `CIO_CORRUPTED`.
2. **C04.13 invariant 5 rejects uniform-borrowed return-code dispositions:**
   Every return code of `cio_chunk_up_force` and `cio_chunk_down` leaves the
   chunk borrowed (`ChunkCustodyMode.borrowed`). Because `join` over uniform
   exit classes is `some .borrowed`, §C04.13 invariant 5 rejects any
   `resource_on_return` disposition whose classes all state the same custody
   mode.
3. **Return-code-conditioned custody separation:**
   When a wrapper genuinely separates custody by ChunkIO return code (e.g.,
   `ge 0` / `eq -1` / `eq -2` => `owned`, `le -3` => `released`), the exit
   classes are pairwise disjoint, total over `Int`, and have `join = none`
   (admitted by §C04.13). Exact tests (`eq -3`, `ge 0`) select uniquely, while
   a coarse test (`lt 0`) that conflates `-1`/`-2` with `-3` refuses
   (`select = none`).
4. **Fail-closed OB-9 soundness in `resource_contract_v1`:**
   Because `resource_contract_v1` has neither a residency post-state clause
   nor a per-element end-state relation over `stream->chunks`, OB-9 never
   silently discharges as `AnalysisStatus.safe` (it stays `.unknown` when
   custody is clean), while custody violations (`leak`, `doubleClose`,
   `useAfterClose`) are always preserved as `AnalysisStatus.unsafe_`. Even if
   both clauses are introduced, an `.indeterminate` residency state still fails
   closed as `.unknown`.

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs` (§C04.13 invariant 5)
* `crates/qcore-c-gateway/src/legacy_relational_post.rs`
* `crates/qcore-c-gateway/src/legacy_c.rs`
* `crates/qcore-c-gateway/tests/w45_fb_backlog_cio_residency_state.rs`
-/

namespace QCore.W45FbBacklogCioResidencyState

open QCore.RelationalPost

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` (`Safe < Pending < Unknown < Unsafe`). -/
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

theorem joinStatus_unsafe_absorbs_left (b : AnalysisStatus) :
    joinStatus .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

theorem joinStatus_unsafe_absorbs_right (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

/-! ## 2. ChunkIO return codes, store kinds, residency states, and `error_n` -/

/-- ChunkIO return codes (`cio_chunk_up_force` / `cio_chunk_down`). -/
inductive CioReturnCode where
  | cioOk        -- 0
  | cioError     -- -1
  | cioRetry     -- -2
  | cioCorrupted -- -3
  deriving DecidableEq, Repr

/-- Integer value of each ChunkIO return code. -/
def CioReturnCode.toInt : CioReturnCode → Int
  | .cioOk => 0
  | .cioError => -1
  | .cioRetry => -2
  | .cioCorrupted => -3

/-- Runtime store kind (`ch->st->type`). -/
inductive CioStoreKind where
  | memory
  | file
  deriving DecidableEq, Repr

/-- Chunk residency state machine (`up` / `down` / `closed` / `indeterminate`). -/
inductive ChunkResidency where
  | up
  | down
  | closed
  | indeterminate
  deriving DecidableEq, Repr

/-- Whether `munmap(2)` and `close(2)` succeed on the `CIO_CORRUPTED` cleanup path. -/
inductive SyscallOutcome where
  | allSucceed
  | unmapOrCloseFails
  deriving DecidableEq, Repr

/-- Chunk `error_n` post-state (`cio_error_get`). -/
inductive ErrorNState where
  | zero
  | corruptedCode
  deriving DecidableEq, Repr

/-- Residency post-state of `cio_chunk_up_force(ch)` by store kind, prior
    residency, return code, and POSIX cleanup syscall outcome. -/
def upForcePostResidency
    (_store : CioStoreKind)
    (prev : ChunkResidency)
    (rc : CioReturnCode)
    (sys : SyscallOutcome) : ChunkResidency :=
  match prev with
  | .closed => .closed
  | _ =>
    match rc with
    | .cioOk => .up
    | .cioError => .indeterminate
    | .cioRetry => .indeterminate
    | .cioCorrupted =>
      match sys with
      | .allSucceed => .down
      | .unmapOrCloseFails => .indeterminate

/-- Residency post-state of `cio_chunk_down(ch)` by store kind, prior
    residency, and return code. -/
def downPostResidency
    (store : CioStoreKind)
    (prev : ChunkResidency)
    (rc : CioReturnCode) : ChunkResidency :=
  match prev with
  | .closed => .closed
  | _ =>
    match rc, store with
    | .cioOk, .file => .down
    | .cioOk, .memory => .up
    | _, _ => .indeterminate

/-- Residency post-state of `cio_chunk_close(ch)`. -/
def closePostResidency (_store : CioStoreKind) (_prev : ChunkResidency) : ChunkResidency :=
  .closed

/-- Exact `error_n` post-state of `cio_chunk_up_force(ch)`. -/
def upForceErrorN : CioReturnCode → ErrorNState
  | .cioOk => .zero
  | .cioError => .zero
  | .cioRetry => .zero
  | .cioCorrupted => .corruptedCode

/-- **Single return-code-decided residency fact:** `cio_chunk_up_force`
    returning `CIO_OK` (`0`) leaves any live chunk `.up` for both memory and
    file stores, independent of syscall cleanup outcomes. -/
theorem cio_chunk_up_force_ok_always_up
    (store : CioStoreKind) (prev : ChunkResidency) (sys : SyscallOutcome)
    (hlive : prev ≠ .closed) :
    upForcePostResidency store prev .cioOk sys = .up := by
  cases prev with
  | closed => exact absurd rfl hlive
  | up => rfl
  | down => rfl
  | indeterminate => rfl

/-- `cio_chunk_up_force` returning `CIO_ERROR` (`-1`) leaves residency
    `.indeterminate` for any live chunk. -/
theorem cio_chunk_up_force_error_indeterminate
    (store : CioStoreKind) (prev : ChunkResidency) (sys : SyscallOutcome)
    (hlive : prev ≠ .closed) :
    upForcePostResidency store prev .cioError sys = .indeterminate := by
  cases prev with
  | closed => exact absurd rfl hlive
  | up => rfl
  | down => rfl
  | indeterminate => rfl

/-- `cio_chunk_up_force` returning `CIO_CORRUPTED` (`-3`) yields `.down` only
    when `munmap(2)` and `close(2)` succeed; otherwise it is `.indeterminate`. -/
theorem cio_chunk_up_force_corrupted_depends_on_syscalls
    (store : CioStoreKind) (prev : ChunkResidency) (hlive : prev ≠ .closed) :
    upForcePostResidency store prev .cioCorrupted .allSucceed = .down ∧
    upForcePostResidency store prev .cioCorrupted .unmapOrCloseFails = .indeterminate := by
  cases prev with
  | closed => exact absurd rfl hlive
  | up => exact ⟨rfl, rfl⟩
  | down => exact ⟨rfl, rfl⟩
  | indeterminate => exact ⟨rfl, rfl⟩

/-- `cio_chunk_down` returning `CIO_OK` (`0`) depends on the runtime store
    kind: `.down` for a `.file` chunk, `.up` for a `.memory` chunk. -/
theorem cio_chunk_down_ok_depends_on_store
    (prev : ChunkResidency) (hlive : prev ≠ .closed) :
    downPostResidency .file prev .cioOk = .down ∧
    downPostResidency .memory prev .cioOk = .up := by
  cases prev with
  | closed => exact absurd rfl hlive
  | up => exact ⟨rfl, rfl⟩
  | down => exact ⟨rfl, rfl⟩
  | indeterminate => exact ⟨rfl, rfl⟩

/-- `error_n` after `cio_chunk_up_force` is exact per return code. -/
theorem cio_chunk_up_force_error_n_exact :
    upForceErrorN .cioOk = .zero ∧
    upForceErrorN .cioError = .zero ∧
    upForceErrorN .cioCorrupted = .corruptedCode := by
  exact ⟨rfl, rfl, rfl⟩

/-! ## 3. C04.13 invariant 5 and return-code-conditioned custody -/

/-- Coarse v1 parameter custody modes relevant to ChunkIO calls. -/
inductive ChunkCustodyMode where
  | borrowed
  | owned
  | released
  deriving DecidableEq, Repr

/-- Mirror of §C04.13 invariant 5 (`contract_loader.rs`): a return-code
    disposition is admitted only when its exit classes do NOT all state the
    same custody mode (`join classes = none`). -/
def c04_13_admits_relational (classes : List (Rel × ChunkCustodyMode)) : Bool :=
  (join classes).isNone

/-- Uniform-borrowed ChunkIO exit classes for `cio_chunk_up_force` /
    `cio_chunk_down`: every return code leaves `chunk` borrowed. -/
def uniformBorrowedCioClasses : List (Rel × ChunkCustodyMode) :=
  [ (⟨.ge, 0⟩, .borrowed),
    (⟨.eq, -1⟩, .borrowed),
    (⟨.eq, -2⟩, .borrowed),
    (⟨.le, -3⟩, .borrowed) ]

/-- Every integer falls into at least one of the four ChunkIO return classes. -/
theorem cioClasses_total (x : Int) :
    (Rel.mk .ge 0).sat x = true ∨
    (Rel.mk .eq (-1)).sat x = true ∨
    (Rel.mk .eq (-2)).sat x = true ∨
    (Rel.mk .le (-3)).sat x = true := by
  simp only [Rel.sat, holds, decide_eq_true_eq]
  omega

/-- The four ChunkIO return classes are pairwise disjoint. -/
theorem cioClasses_disjoint :
    meets ⟨.ge, 0⟩ ⟨.eq, -1⟩ = false ∧
    meets ⟨.ge, 0⟩ ⟨.eq, -2⟩ = false ∧
    meets ⟨.ge, 0⟩ ⟨.le, -3⟩ = false ∧
    meets ⟨.eq, -1⟩ ⟨.eq, -2⟩ = false ∧
    meets ⟨.eq, -1⟩ ⟨.le, -3⟩ = false ∧
    meets ⟨.eq, -2⟩ ⟨.le, -3⟩ = false := by
  decide

/-- **C04.13 invariant 5 rejects uniform-borrowed ChunkIO dispositions:**
    because all four classes agree on `.borrowed`, `join` returns
    `some .borrowed`, so the relational declaration is inadmissible. -/
theorem c04_13_rejects_uniform_borrowed_cio_up_force :
    join uniformBorrowedCioClasses = some .borrowed ∧
    c04_13_admits_relational uniformBorrowedCioClasses = false := by
  decide

/-- Return-code-conditioned custody wrapper where `CIO_CORRUPTED` (`le -3`)
    releases the chunk and `CIO_OK`/`CIO_ERROR`/`CIO_RETRY` leave it owned. -/
def corruptedReleaseCioClasses : List (Rel × ChunkCustodyMode) :=
  [ (⟨.ge, 0⟩, .owned),
    (⟨.eq, -1⟩, .owned),
    (⟨.eq, -2⟩, .owned),
    (⟨.le, -3⟩, .released) ]

/-- When `CIO_CORRUPTED` genuinely releases the chunk while other codes keep
    it owned, §C04.13 admits the disposition (`join = none`), exact tests
    select cleanly, and a coarse `rc < 0` test fails closed (`select = none`). -/
theorem corrupted_release_classes_selection :
    c04_13_admits_relational corruptedReleaseCioClasses = true ∧
    select corruptedReleaseCioClasses ⟨.ge, 0⟩ = some .owned ∧
    select corruptedReleaseCioClasses ⟨.eq, -1⟩ = some .owned ∧
    select corruptedReleaseCioClasses ⟨.eq, -2⟩ = some .owned ∧
    select corruptedReleaseCioClasses ⟨.le, -3⟩ = some .released ∧
    select corruptedReleaseCioClasses ⟨.eq, -3⟩ = some .released ∧
    select corruptedReleaseCioClasses ⟨.lt, 0⟩ = none := by
  decide

/-! ## 4. Fail-closed OB-9 soundness in `resource_contract_v1` -/

/-- Custody verdict of a backlog pass over a chunk. -/
inductive CustodyStatus where
  | validCustody
  | leak
  | doubleClose
  | useAfterClose
  deriving DecidableEq, Repr

/-- Whether a chunk residency state is definite (a single known state for OB-9). -/
def isDefiniteResidency : ChunkResidency → Bool
  | .up => true
  | .down => true
  | .closed => true
  | .indeterminate => false

/-- Evaluate backlog OB-9 ("each chunk ends the pass in exactly one state")
    given whether the active contract vocabulary has a residency post-state
    clause and a per-element end-state relation, the chunk's custody status,
    and its abstract residency state. -/
def evaluateOb9
    (hasResidencyClause : Bool)
    (hasEndStateRelation : Bool)
    (custody : CustodyStatus)
    (residency : ChunkResidency) : AnalysisStatus :=
  match custody with
  | .leak | .doubleClose | .useAfterClose => .unsafe_
  | .validCustody =>
    if hasResidencyClause && hasEndStateRelation && isDefiniteResidency residency then
      .safe
    else
      .unknown

/-- **v1 fail-closed soundness:** without a residency post-state clause or a
    per-element end-state relation, OB-9 NEVER discharges as `.safe`. -/
theorem v1_never_discharges_ob9_safe
    (hasResidencyClause hasEndStateRelation : Bool)
    (custody : CustodyStatus)
    (residency : ChunkResidency)
    (hmissing : hasResidencyClause = false ∨ hasEndStateRelation = false) :
    evaluateOb9 hasResidencyClause hasEndStateRelation custody residency ≠ .safe := by
  cases custody <;> cases hasResidencyClause <;> cases hasEndStateRelation <;> cases residency <;>
    simp [evaluateOb9, isDefiniteResidency] at hmissing ⊢

/-- Under `resource_contract_v1` (`false, false`), a custody-clean pass stays
    fail-closed `.unknown` for every residency state. -/
theorem v1_custody_clean_ob9_stays_unknown (residency : ChunkResidency) :
    evaluateOb9 false false .validCustody residency = .unknown := by
  cases residency <;> rfl

/-- Custody violations (`leak`, `doubleClose`, `useAfterClose`) are always
    preserved as `.unsafe_`, regardless of residency clauses or states. -/
theorem custody_violation_always_unsafe
    (hasResidencyClause hasEndStateRelation : Bool)
    (residency : ChunkResidency) :
    evaluateOb9 hasResidencyClause hasEndStateRelation .leak residency = .unsafe_ ∧
    evaluateOb9 hasResidencyClause hasEndStateRelation .doubleClose residency = .unsafe_ ∧
    evaluateOb9 hasResidencyClause hasEndStateRelation .useAfterClose residency = .unsafe_ := by
  exact ⟨rfl, rfl, rfl⟩

/-- Even with both residency and end-state clauses enabled, an `.indeterminate`
    residency post-state (such as `CIO_ERROR` or unguarded `CIO_CORRUPTED`)
    still fails closed as `.unknown`. -/
theorem indeterminate_residency_never_safe :
    evaluateOb9 true true .validCustody .indeterminate = .unknown := rfl

/-- Definite residency states (`up`, `down`, `closed`) discharge OB-9 as `.safe`
    only when custody is valid and both required clauses are present. -/
theorem definite_residency_with_clauses_discharges_safe :
    evaluateOb9 true true .validCustody .up = .safe ∧
    evaluateOb9 true true .validCustody .down = .safe ∧
    evaluateOb9 true true .validCustody .closed = .safe := by
  exact ⟨rfl, rfl, rfl⟩

/-! ## 5. Concrete conformance witness -/

/-- End-to-end concrete witness for card `W45-FB-BACKLOG-CIO-RESIDENCY-STATE`. -/
theorem concrete_w45_fb_backlog_cio_residency_state_witness :
    upForcePostResidency .file .down .cioOk .allSucceed = .up ∧
    upForcePostResidency .memory .down .cioOk .unmapOrCloseFails = .up ∧
    upForcePostResidency .file .down .cioError .allSucceed = .indeterminate ∧
    upForcePostResidency .file .up .cioCorrupted .allSucceed = .down ∧
    upForcePostResidency .file .up .cioCorrupted .unmapOrCloseFails = .indeterminate ∧
    downPostResidency .file .up .cioOk = .down ∧
    downPostResidency .memory .up .cioOk = .up ∧
    closePostResidency .file .up = .closed ∧
    c04_13_admits_relational uniformBorrowedCioClasses = false ∧
    c04_13_admits_relational corruptedReleaseCioClasses = true ∧
    select corruptedReleaseCioClasses ⟨.eq, -3⟩ = some .released ∧
    select corruptedReleaseCioClasses ⟨.lt, 0⟩ = none ∧
    evaluateOb9 false false .validCustody .up = .unknown ∧
    evaluateOb9 false false .leak .up = .unsafe_ ∧
    evaluateOb9 true true .validCustody .indeterminate = .unknown ∧
    evaluateOb9 true true .validCustody .down = .safe := by
  decide

end QCore.W45FbBacklogCioResidencyState
