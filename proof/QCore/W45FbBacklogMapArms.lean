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
# Three-disposition `flb_input_chunk_map` ambiguity & fail-closed refusal (card `W45-FB-BACKLOG-MAP-ARMS`)

Formalizes the fail-closed refusal for `flb_input_chunk_map` (and its backlog
caller `cb_queue_chunks`, obligations OB-4 / OB-5) across
`crates/qcore-contract/src/contract_loader.rs` (§C04.13 return-code
dispositions) and `crates/qcore-c-gateway/src/legacy_c.rs` /
`legacy_relational_post.rs`:

1. **Three dispositions of `chunk` in `flb_input_chunk_map`:**
   * Success arm (non-NULL return): `chunk` is stored into the returned
     `flb_input_chunk` (`storedIntoResult` / consumed).
   * `routes_mask` allocation failure arm (NULL return): `chunk` is closed
     (`closedOnFailure` / released).
   * Other failure arms (NULL return): `chunk` is left open
     (`leftOpenOnFailure` / owned by caller).
   No single v1 parameter mode (`borrowed`, `owned`, `consumed`, `released`,
   `out`) is faithful to all three arms.
2. **C04.13 rejects pointer-result dispositions:**
   `resource_on_return` requires `resource_return_none()` over a signed (or
   non-negative unsigned) integer return type. Any declaration attempting
   `resource_on_return` over a pointer return type (`ptr<mut, u8>`) or an
   owned pointer result is rejected at load time.
3. **Indistinguishable NULL failure arms refuse OB-4 / OB-5:**
   Even hypothetically partitioning on pointer return nullability (`nonNull`
   vs `null`), the `null` class contains both `closedOnFailure` and
   `leftOpenOnFailure`, which disagree. Therefore no pointer-return partition
   can decide whether `cb_queue_chunks` must close `chunk` on `NULL`, and
   OB-4 / OB-5 stay fail-closed (`AnalysisStatus.unknown`), never `.safe`.
4. **Positive control under signed integer return separation:**
   When the three dispositions are separated onto disjoint signed integer
   exit classes (`ge 0` -> stored, `eq -1` -> closed, `le -2` -> left open),
   C04.13 admits the declaration (`disjoint` and `total` over `Int`). Each
   individual class selects cleanly via `QCore.RelationalPost.select`, while
   an untested call (`join = none`) or a coarse test grouping `-1` and `-2`
   (`select ⟨.lt, 0⟩ = none`) still fails closed (`AnalysisStatus.unknown`).
   When a two-way signed integer contract unambiguously separates success
   (`eq 0`) from a uniform failure disposition (`ne 0`), a caller testing
   `rc == 0` / `rc != 0` decides `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs` (§C04.13 return-type check)
* `crates/qcore-contract/src/contract_relational.rs` (`SIGNED_RESULTS`, `entry_requirement`)
* `crates/qcore-schemas/src/relational_post.rs` (`RelationalContract::select`, `join`)
* `crates/qcore-c-gateway/tests/w45_fb_backlog_map_arms.rs`
-/

namespace QCore.W45FbBacklogMapArms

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

theorem joinStatus_unsafe_absorbs_right (a : AnalysisStatus) :
    joinStatus a .unsafe_ = .unsafe_ := by
  cases a <;> rfl

theorem joinStatus_unsafe_absorbs_left (b : AnalysisStatus) :
    joinStatus .unsafe_ b = .unsafe_ := by
  cases b <;> rfl

/-! ## 2. Three dispositions of `chunk` and v1 single-mode unfaithfulness -/

/-- The three custody dispositions of `chunk` across `flb_input_chunk_map`'s
    return arms. -/
inductive ChunkDisposition where
  /-- Success arm: `chunk` is stored into the returned `flb_input_chunk`
      (custody transferred / consumed). -/
  | storedIntoResult
  /-- `routes_mask` allocation failure arm: `chunk` is closed/released before
      returning `NULL`. -/
  | closedOnFailure
  /-- Other `NULL` failure arms: `chunk` is left open and remains owned by
      the caller. -/
  | leftOpenOnFailure
  deriving DecidableEq, Repr

/-- Plain single-mode v1 parameter custody modes (`§C04.2`). -/
inductive V1SingleMode where
  | borrowed
  | owned
  | consumed
  | released
  | out
  deriving DecidableEq, Repr

/-- Whether a single v1 parameter mode faithfully describes one chunk arm. -/
def modeMatchesDisposition : V1SingleMode → ChunkDisposition → Bool
  | .consumed, .storedIntoResult => true
  | .released, .closedOnFailure => true
  | .owned, .leftOpenOnFailure => true
  | _, _ => false

/-- A single v1 parameter mode is faithful to a callee iff it matches every
    arm's disposition. -/
def modeFaithfulToArms (m : V1SingleMode) (arms : List ChunkDisposition) : Bool :=
  arms.all (modeMatchesDisposition m)

/-- The three dispositions of `flb_input_chunk_map`. -/
def flbInputChunkMapArms : List ChunkDisposition :=
  [.storedIntoResult, .closedOnFailure, .leftOpenOnFailure]

/-- **No single v1 parameter mode is faithful to `flb_input_chunk_map`.** -/
theorem no_v1_single_mode_faithful_to_map_arms (m : V1SingleMode) :
    modeFaithfulToArms m flbInputChunkMapArms = false := by
  cases m <;> rfl

/-! ## 3. C04.13 return-type admission and pointer-result refusal -/

/-- Coarse return-type classification checked by `contract_loader.rs`
    for `resource_on_return` (`§C04.13`). -/
inductive V1ReturnType where
  | signedInt
  | unsignedInt
  | pointer
  | unitType
  deriving DecidableEq, Repr

/-- Result-mode classification checked by `contract_loader.rs` (`§C04.3`). -/
inductive V1ResultMode where
  | returnNone
  | returnOwnedNullable
  | returnOwnedNonnull
  deriving DecidableEq, Repr

/-- Mirror of `contract_loader.rs`'s §C04.13 return-type/result-mode gate:
    `resource_on_return` requires `resource_return_none()` over an integer
    result (signed, or unsigned with non-negative constants). -/
def admitsRelationalReturn (retTy : V1ReturnType) (retMode : V1ResultMode) : Bool :=
  match retTy, retMode with
  | .signedInt, .returnNone => true
  | .unsignedInt, .returnNone => true
  | _, _ => false

/-- **C04.13 unconditionally refuses pointer-result dispositions**, regardless
    of the declared result mode. -/
theorem c04_13_refuses_pointer_return (retMode : V1ResultMode) :
    admitsRelationalReturn .pointer retMode = false := by
  cases retMode <;> rfl

/-- **C04.13 refuses any owned pointer result mode**, regardless of return type. -/
theorem c04_13_refuses_owned_result (retTy : V1ReturnType) :
    admitsRelationalReturn retTy .returnOwnedNullable = false ∧
    admitsRelationalReturn retTy .returnOwnedNonnull = false := by
  cases retTy <;> exact ⟨rfl, rfl⟩

/-- **C04.13 admits signed integer `resource_return_none()`.** -/
theorem c04_13_admits_signed_int_return_none :
    admitsRelationalReturn .signedInt .returnNone = true := rfl

/-! ## 4. Indistinguishable NULL failure arms refuse OB-4 / OB-5 -/

/-- Observable pointer return value at the caller (`if (!ic)` vs non-NULL). -/
inductive PointerReturn where
  | nonNull
  | null
  deriving DecidableEq, Repr

/-- Observable `(return value, chunk disposition)` arms of
    `flb_input_chunk_map`. Both the `routes_mask` failure arm and the other
    failure arms return `.null`. -/
def flbInputChunkMapPointerArms : List (PointerReturn × ChunkDisposition) :=
  [ (.nonNull, .storedIntoResult),
    (.null, .closedOnFailure),
    (.null, .leftOpenOnFailure) ]

/-- Extract the unique disposition agreed upon by every arm returning `v`,
    or `none` if no arm returns `v` or two arms returning `v` disagree. -/
def pointerArmsAgreeOn
    (arms : List (PointerReturn × ChunkDisposition))
    (v : PointerReturn) : Option ChunkDisposition :=
  let matching := (arms.filter (fun p => p.1 == v)).map Prod.snd
  match matching with
  | [] => none
  | d :: rest => if rest.all (· == d) then some d else none

/-- The non-NULL arm uniquely stores the chunk. -/
theorem nonnull_return_arm_agrees :
    pointerArmsAgreeOn flbInputChunkMapPointerArms .nonNull = some .storedIntoResult := rfl

/-- **Indistinguishable NULL failure arms disagree:** `closedOnFailure` (the
    `routes_mask` arm) and `leftOpenOnFailure` (other `NULL` arms) collide on
    `.null`, so no unique disposition exists for `if (!ic)`. -/
theorem null_return_arms_disagree :
    pointerArmsAgreeOn flbInputChunkMapPointerArms .null = none := rfl

/-- Caller action on a failure branch after calling the map function. -/
inductive CallerFailureAction where
  | closeChunk
  | keepChunkOpen
  deriving DecidableEq, Repr

/-- Evaluate OB-5 (chunk closed exactly once on failure) given the resolved
    callee failure disposition (`none` = uncontracted / ambiguous -> fail
    closed `.unknown`). -/
def evaluateFailureBranch
    (calleeFailureDisp : Option ChunkDisposition)
    (action : CallerFailureAction) : AnalysisStatus :=
  match calleeFailureDisp, action with
  | none, _ => .unknown
  | some .leftOpenOnFailure, .closeChunk => .safe
  | some .leftOpenOnFailure, .keepChunkOpen => .unsafe_   -- leak
  | some .closedOnFailure, .keepChunkOpen => .safe
  | some .closedOnFailure, .closeChunk => .unsafe_        -- double close (BC-1)
  | some .storedIntoResult, .keepChunkOpen => .safe
  | some .storedIntoResult, .closeChunk => .unsafe_       -- use-after-move / double close

/-- **Fail-closed OB-5 refusal on `flb_input_chunk_map`:** because the `NULL`
    arms disagree (`none`), every caller failure strategy evaluates to
    `.unknown`, never `.safe`. -/
theorem indistinguishable_null_arms_keep_ob5_unknown (action : CallerFailureAction) :
    evaluateFailureBranch (pointerArmsAgreeOn flbInputChunkMapPointerArms .null) action =
      .unknown := by
  cases action <;> rfl

/-- Caller verdict when `flb_input_chunk_map` is undeclared (or its pointer
    disposition is rejected by C04.13): fail-closed `.unknown`. -/
theorem undeclared_map_caller_stays_unknown (action : CallerFailureAction) :
    evaluateFailureBranch none action = .unknown := by
  cases action <;> rfl

/-! ## 5. Positive control: signed integer exit classes (`QCore.RelationalPost`) -/

/-- Three-class signed integer disposition separating all three arms:
    * `rc >= 0`: `storedIntoResult` (consumed)
    * `rc == -1`: `closedOnFailure` (released)
    * `rc <= -2`: `leftOpenOnFailure` (owned) -/
def separatedIntClasses : List (Rel × ChunkDisposition) :=
  [ (⟨.ge, 0⟩, .storedIntoResult),
    (⟨.eq, -1⟩, .closedOnFailure),
    (⟨.le, -2⟩, .leftOpenOnFailure) ]

/-- Every integer falls into at least one class of `separatedIntClasses`. -/
theorem separatedIntClasses_total (x : Int) :
    (Rel.mk .ge 0).sat x = true ∨
    (Rel.mk .eq (-1)).sat x = true ∨
    (Rel.mk .le (-2)).sat x = true := by
  simp only [Rel.sat, holds, decide_eq_true_eq]
  omega

/-- The three classes of `separatedIntClasses` are pairwise disjoint. -/
theorem separatedIntClasses_disjoint :
    meets ⟨.ge, 0⟩ ⟨.eq, -1⟩ = false ∧
    meets ⟨.ge, 0⟩ ⟨.le, -2⟩ = false ∧
    meets ⟨.eq, -1⟩ ⟨.le, -2⟩ = false := by
  decide

/-- Each individual exit class selects its unique disposition via
    `QCore.RelationalPost.select`. -/
theorem separatedIntClasses_select_each :
    select separatedIntClasses ⟨.ge, 0⟩ = some .storedIntoResult ∧
    select separatedIntClasses ⟨.eq, -1⟩ = some .closedOnFailure ∧
    select separatedIntClasses ⟨.le, -2⟩ = some .leftOpenOnFailure := by
  decide

/-- An untested call refuses (`join = none`, corresponding to
    `relational-untested`). -/
theorem separatedIntClasses_untested_refuses :
    join separatedIntClasses = none := by
  decide

/-- A coarse failure test (`rc < 0`) that fails to distinguish `-1` (closed)
    from `-2` (left open) still refuses fail-closed (`select = none`). -/
theorem separatedIntClasses_coarse_negative_test_refuses :
    select separatedIntClasses ⟨.lt, 0⟩ = none := by
  decide

/-- Two-way signed integer disposition where all failure arms agree on leaving
    `chunk` open (`eq 0` -> stored, `ne 0` -> left open). -/
def twoWayOpenOnFailureClasses : List (Rel × ChunkDisposition) :=
  [ (⟨.eq, 0⟩, .storedIntoResult),
    (⟨.ne, 0⟩, .leftOpenOnFailure) ]

/-- Two-way signed integer disposition where all failure arms agree on closing
    `chunk` (`eq 0` -> stored, `ne 0` -> closed). -/
def twoWayClosedOnFailureClasses : List (Rel × ChunkDisposition) :=
  [ (⟨.eq, 0⟩, .storedIntoResult),
    (⟨.ne, 0⟩, .closedOnFailure) ]

/-- Positive control 1: when failure arms uniformly leave `chunk` open
    (`ne 0`), closing `chunk` on `rc != 0` discharges OB-5 as `.safe`. -/
theorem positive_control_open_on_failure_close_is_safe :
    evaluateFailureBranch (select twoWayOpenOnFailureClasses ⟨.ne, 0⟩) .closeChunk =
      .safe := by
  decide

/-- Positive control 2: when failure arms uniformly close `chunk` (`ne 0`),
    leaving `chunk` untouched on `rc != 0` is `.safe`, while closing it again
    is `.unsafe_` (BC-1 double close). -/
theorem positive_control_closed_on_failure_verdicts :
    evaluateFailureBranch (select twoWayClosedOnFailureClasses ⟨.ne, 0⟩) .keepChunkOpen = .safe ∧
    evaluateFailureBranch (select twoWayClosedOnFailureClasses ⟨.ne, 0⟩) .closeChunk = .unsafe_ := by
  decide

/-- Positive control 3: under the three-class signed integer contract,
    separating `rc == -1` (keep untouched) from `rc <= -2` (close) discharges
    both failure branches as `.safe`, while a coarse `rc < 0` test stays
    `.unknown`. -/
theorem positive_control_three_class_separated_arms :
    evaluateFailureBranch (select separatedIntClasses ⟨.eq, -1⟩) .keepChunkOpen = .safe ∧
    evaluateFailureBranch (select separatedIntClasses ⟨.le, -2⟩) .closeChunk = .safe ∧
    evaluateFailureBranch (select separatedIntClasses ⟨.lt, 0⟩) .closeChunk = .unknown := by
  decide

/-! ## 6. Concrete conformance witness -/

/-- End-to-end concrete witness for card `W45-FB-BACKLOG-MAP-ARMS`. -/
theorem concrete_w45_fb_backlog_map_arms_witness :
    modeFaithfulToArms .borrowed flbInputChunkMapArms = false ∧
    modeFaithfulToArms .owned flbInputChunkMapArms = false ∧
    modeFaithfulToArms .consumed flbInputChunkMapArms = false ∧
    modeFaithfulToArms .released flbInputChunkMapArms = false ∧
    modeFaithfulToArms .out flbInputChunkMapArms = false ∧
    admitsRelationalReturn .pointer .returnNone = false ∧
    admitsRelationalReturn .pointer .returnOwnedNullable = false ∧
    admitsRelationalReturn .signedInt .returnNone = true ∧
    pointerArmsAgreeOn flbInputChunkMapPointerArms .null = none ∧
    evaluateFailureBranch (pointerArmsAgreeOn flbInputChunkMapPointerArms .null) .closeChunk =
      .unknown ∧
    evaluateFailureBranch (select separatedIntClasses ⟨.lt, 0⟩) .closeChunk = .unknown ∧
    evaluateFailureBranch (select separatedIntClasses ⟨.eq, -1⟩) .keepChunkOpen = .safe ∧
    evaluateFailureBranch (select separatedIntClasses ⟨.le, -2⟩) .closeChunk = .safe ∧
    evaluateFailureBranch (select twoWayOpenOnFailureClasses ⟨.ne, 0⟩) .closeChunk = .safe := by
  decide

end QCore.W45FbBacklogMapArms
