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
# Descriptor and handle refused callee shapes (card `W43-DESCRIPTOR-REFUSED-SHAPES`)

Formalizes the fail-closed conformance boundary for
`W43-DESCRIPTOR-REFUSED-SHAPES`: unmodeled descriptor/handle callee shapes —
array out-slot descriptor creation (`pipe(int fds[2])`, `socketpair`),
command-dependent creators (`fcntl` outside a single declared literal-argument
premise such as `F_SETFD = 2`, including `F_DUPFD`, `F_GETFL`, `F_SETFL`, or a
non-literal command), status-conditioned out-lists without a matching kinded
contract (`getaddrinfo`/`freeaddrinfo`), success-only transfer (`fdopen`),
in-place lifecycle (`glob`/`globfree`), pointer-sentinel mappings
(`mmap`/`munmap` with `MAP_FAILED`), unreadable prototypes (`accept4`,
`fts_open`), ancillary-data descriptor creation (`recvmsg` / `SCM_RIGHTS`), and
uncontracted descriptor wrappers — stay refused fail-closed (`Unknown`, never
`Safe`), while explicitly contracted single-descriptor open/close pairs with a
validity guard (`fd >= 0` / `fd < 0`) certify `Safe` and unclosed or unguarded
descriptors fail as `Unsafe`.

Corresponds to:
* `crates/qcore-contract/src/contract_loader.rs` (`descriptor` kind carried on
  `i32` with `resource_return_owned(sentinel)` + `resource_return_kind(descriptor)`
  and `resource_released(fd, valid)` + `resource_kind(fd, descriptor)`; no array
  out-slot for descriptors)
* `crates/qcore-c-gateway/src/legacy_literal_premise.rs` (literal-argument
  premise enforcement for command-dependent callees such as `fcntl` at `F_SETFD`)
* `crates/qcore-c-gateway/tests/descriptor_refused_shapes.rs` (standalone
  integration test suite with negative fail-closed controls and positive controls)

Key invariants proved:
1. **Shape admissibility:** only explicitly contracted single-descriptor shapes
   (`singleOpen`, `singleClose`, `singleBorrow`) and a literal-premise callee
   called with its exact declared literal command (`literalPremiseUse req (some req)`)
   are admitted; every refused descriptor/handle shape and every unmet or
   non-literal command premise is refused (`isAdmittedShape = false`).
2. **Fail-closed callee classification:** every refused shape yields
   `Verdict.unknown` (never `Verdict.safe`).
3. **Single-descriptor lifecycle soundness:** an explicitly contracted
   `singleOpen` followed by a `>= 0` sentinel guard and `singleClose` certifies
   `Verdict.safe`, whereas omitting the close (leak) or omitting the sentinel
   guard (invalid release) yields `Verdict.unsafe` (never `Verdict.safe`).
4. **Program composition:** composing a valid single-descriptor lifecycle with
   any refused descriptor/handle callee shape via the four-valued verdict join
   (`Safe < Pending < Unknown < Unsafe`, §L21.2) always yields `Verdict.unknown`
   (never `Verdict.safe`), whereas composing it with an admitted borrow or
   matching literal-premise call preserves `Verdict.safe`.
-/

namespace QCore.DescriptorRefusedShapes

/-! ## 1. Descriptor and handle callee shapes -/

/-- Callee shapes in the descriptor/handle family audited by
    `W43-DESCRIPTOR-REFUSED-SHAPES`. -/
inductive DescriptorCalleeShape where
  /-- Contracted single-descriptor creator returning `i32` with
      `resource_return_owned(sentinel)` and `resource_return_kind(descriptor)`. -/
  | singleOpen
  /-- Contracted single-descriptor release taking `i32` with
      `resource_released(fd, valid)` and `resource_kind(fd, descriptor)`. -/
  | singleClose
  /-- Contracted single-descriptor borrow taking `i32` with
      `resource_borrowed(fd)` and `resource_return_none()`. -/
  | singleBorrow
  /-- Command-dependent callee declared only under a single literal-argument
      premise `requires resource_literal_argument(cmd, requiredCmd)` (e.g.
      `fcntl` at `F_SETFD = 2`). `actualCmd = some c` models a literal integer
      argument; `actualCmd = none` models a non-literal expression. -/
  | literalPremiseUse (requiredCmd : Nat) (actualCmd : Option Nat)
  /-- Array out-slot descriptor creator (`pipe(int fds[2])`, `socketpair`). -/
  | arrayOutSlot
  /-- Command-dependent creator without a matching premise (`fcntl` at
      `F_DUPFD` / `F_DUPFD_CLOEXEC`). -/
  | commandDependentCreator
  /-- Status-conditioned out-list without a matching kinded contract
      (`getaddrinfo` / `freeaddrinfo`). -/
  | statusConditionedOutList
  /-- Conditional transfer on success of a pointer result (`fdopen`). -/
  | successOnlyTransfer
  /-- In-place lifecycle of a caller aggregate plus callback (`glob`/`globfree`). -/
  | inPlaceLifecycle
  /-- Pointer-sentinel lifecycle (`mmap`/`munmap` with `MAP_FAILED`). -/
  | pointerSentinel
  /-- ABI-withdrawn or unreadable prototype (`accept4`, `fts_open`). -/
  | unreadablePrototype
  /-- Ancillary-data descriptor creation (`recvmsg` with `SCM_RIGHTS`). -/
  | ancillaryCreation
  /-- Uncontracted descriptor helper or wrapper (`k_open_wrapper`). -/
  | uncontractedWrapper
  deriving DecidableEq, Repr

/-- Whether a descriptor/handle callee shape is admitted by the contracted
    single-descriptor vocabulary. -/
def isAdmittedShape : DescriptorCalleeShape → Bool
  | .singleOpen => true
  | .singleClose => true
  | .singleBorrow => true
  | .literalPremiseUse req (some act) => req == act
  | .literalPremiseUse _ none => false
  | .arrayOutSlot => false
  | .commandDependentCreator => false
  | .statusConditionedOutList => false
  | .successOnlyTransfer => false
  | .inPlaceLifecycle => false
  | .pointerSentinel => false
  | .unreadablePrototype => false
  | .ancillaryCreation => false
  | .uncontractedWrapper => false

theorem singleOpen_admitted : isAdmittedShape .singleOpen = true := rfl
theorem singleClose_admitted : isAdmittedShape .singleClose = true := rfl
theorem singleBorrow_admitted : isAdmittedShape .singleBorrow = true := rfl

theorem literalPremiseUse_matching_admitted (req : Nat) :
    isAdmittedShape (.literalPremiseUse req (some req)) = true := by
  simp [isAdmittedShape]

theorem literalPremiseUse_mismatch_refused (req act : Nat) (h : req ≠ act) :
    isAdmittedShape (.literalPremiseUse req (some act)) = false := by
  simp [isAdmittedShape, h]

theorem literalPremiseUse_nonLiteral_refused (req : Nat) :
    isAdmittedShape (.literalPremiseUse req none) = false := rfl

theorem arrayOutSlot_refused : isAdmittedShape .arrayOutSlot = false := rfl
theorem commandDependentCreator_refused : isAdmittedShape .commandDependentCreator = false := rfl
theorem statusConditionedOutList_refused : isAdmittedShape .statusConditionedOutList = false := rfl
theorem successOnlyTransfer_refused : isAdmittedShape .successOnlyTransfer = false := rfl
theorem inPlaceLifecycle_refused : isAdmittedShape .inPlaceLifecycle = false := rfl
theorem pointerSentinel_refused : isAdmittedShape .pointerSentinel = false := rfl
theorem unreadablePrototype_refused : isAdmittedShape .unreadablePrototype = false := rfl
theorem ancillaryCreation_refused : isAdmittedShape .ancillaryCreation = false := rfl
theorem uncontractedWrapper_refused : isAdmittedShape .uncontractedWrapper = false := rfl

/-! ## 2. Four-valued verdict lattice (§L21.2) -/

/-- Four-valued QCore verdict ordered `safe < pending < unknown < unsafe`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Lattice rank of a verdict. -/
def Verdict.rank : Verdict → Nat
  | .safe => 0
  | .pending => 1
  | .unknown => 2
  | .unsafeVerdict => 3

/-- Composition of verdicts is the join in `safe < pending < unknown < unsafe`. -/
def joinVerdict (a b : Verdict) : Verdict :=
  if a.rank ≥ b.rank then a else b

theorem joinVerdict_safe_safe : joinVerdict .safe .safe = .safe := rfl

theorem joinVerdict_safe_left (v : Verdict) : joinVerdict .safe v = v := by
  cases v <;> rfl

theorem joinVerdict_safe_right (v : Verdict) : joinVerdict v .safe = v := by
  cases v <;> rfl

theorem joinVerdict_unknown_never_safe_left (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unknown_never_safe_right (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unsafe_left (v : Verdict) :
    joinVerdict .unsafeVerdict v = .unsafeVerdict := by
  cases v <;> rfl

theorem joinVerdict_unsafe_right (v : Verdict) :
    joinVerdict v .unsafeVerdict = .unsafeVerdict := by
  cases v <;> rfl

/-! ## 3. Fail-closed callee classification -/

/-- Fail-closed verdict for a single callee site: admitted shapes contribute
    `safe`; every unmodeled or premise-unmet shape contributes `unknown`. -/
def classifyCallee (shape : DescriptorCalleeShape) : Verdict :=
  if isAdmittedShape shape then .safe else .unknown

theorem refused_shape_is_unknown (shape : DescriptorCalleeShape)
    (h : isAdmittedShape shape = false) :
    classifyCallee shape = .unknown := by
  simp [classifyCallee, h]

theorem refused_shape_never_safe (shape : DescriptorCalleeShape)
    (h : isAdmittedShape shape = false) :
    classifyCallee shape ≠ .safe := by
  rw [refused_shape_is_unknown shape h]
  decide

theorem admitted_shape_is_safe (shape : DescriptorCalleeShape)
    (h : isAdmittedShape shape = true) :
    classifyCallee shape = .safe := by
  simp [classifyCallee, h]

theorem arrayOutSlot_is_unknown : classifyCallee .arrayOutSlot = .unknown := rfl
theorem commandDependentCreator_is_unknown :
    classifyCallee .commandDependentCreator = .unknown := rfl
theorem statusConditionedOutList_is_unknown :
    classifyCallee .statusConditionedOutList = .unknown := rfl
theorem successOnlyTransfer_is_unknown :
    classifyCallee .successOnlyTransfer = .unknown := rfl
theorem inPlaceLifecycle_is_unknown :
    classifyCallee .inPlaceLifecycle = .unknown := rfl
theorem pointerSentinel_is_unknown :
    classifyCallee .pointerSentinel = .unknown := rfl
theorem unreadablePrototype_is_unknown :
    classifyCallee .unreadablePrototype = .unknown := rfl
theorem ancillaryCreation_is_unknown :
    classifyCallee .ancillaryCreation = .unknown := rfl
theorem uncontractedWrapper_is_unknown :
    classifyCallee .uncontractedWrapper = .unknown := rfl

/-! ## 4. Single-descriptor lifecycle model -/

/-- Abstract custody state of a single integer descriptor local. -/
inductive DescriptorState where
  /-- No descriptor held (or failed open with sentinel `-1`). -/
  | empty
  /-- Fresh descriptor returned by `singleOpen` before sentinel guard (`>= 0`). -/
  | maybeValid
  /-- Descriptor proved valid (`>= 0`) and currently owned. -/
  | valid
  /-- Descriptor explicitly released by `singleClose`. -/
  | closed
  deriving DecidableEq, Repr

/-- Lifecycle pattern for a single-descriptor function body. -/
structure SingleDescriptorLifecycle where
  /-- Whether the function acquires a descriptor via contracted `singleOpen`. -/
  acquired : Bool
  /-- Whether the descriptor is validity-guarded (`fd >= 0` / `fd < 0`). -/
  sentinelGuarded : Bool
  /-- Whether the valid branch releases the descriptor via contracted `singleClose`. -/
  released : Bool
  deriving DecidableEq, Repr

/-- Verdict of a single-descriptor lifecycle without extra callees:
    - If not acquired: `safe`.
    - If acquired, guarded, and released: `safe`.
    - If acquired and released WITHOUT a sentinel guard: `unsafe` (invalid release
      of potential `-1` sentinel).
    - If acquired and not released: `unsafe` (descriptor leak). -/
def evaluateLifecycle (lc : SingleDescriptorLifecycle) : Verdict :=
  if !lc.acquired then
    .safe
  else if !lc.released then
    .unsafeVerdict
  else if !lc.sentinelGuarded then
    .unsafeVerdict
  else
    .safe

theorem guarded_open_close_is_safe :
    evaluateLifecycle { acquired := true, sentinelGuarded := true, released := true } = .safe := rfl

theorem leaked_descriptor_is_unsafe (guarded : Bool) :
    evaluateLifecycle { acquired := true, sentinelGuarded := guarded, released := false } = .unsafeVerdict := by
  cases guarded <;> rfl

theorem unguarded_close_is_unsafe :
    evaluateLifecycle { acquired := true, sentinelGuarded := false, released := true } = .unsafeVerdict := rfl

/-! ## 5. Program-level composition -/

/-- Overall verdict of a function that runs a single-descriptor lifecycle
    alongside an additional descriptor/handle callee site. -/
def programVerdict (lc : SingleDescriptorLifecycle) (extra : DescriptorCalleeShape) : Verdict :=
  joinVerdict (evaluateLifecycle lc) (classifyCallee extra)

theorem program_with_refused_shape_never_safe
    (lc : SingleDescriptorLifecycle) (shape : DescriptorCalleeShape)
    (h : isAdmittedShape shape = false) :
    programVerdict lc shape ≠ .safe := by
  unfold programVerdict
  rw [refused_shape_is_unknown shape h]
  exact joinVerdict_unknown_never_safe_right (evaluateLifecycle lc)

theorem guarded_lifecycle_with_refused_shape_is_unknown
    (shape : DescriptorCalleeShape) (h : isAdmittedShape shape = false) :
    programVerdict { acquired := true, sentinelGuarded := true, released := true } shape = .unknown := by
  unfold programVerdict
  rw [guarded_open_close_is_safe, refused_shape_is_unknown shape h]
  rfl

theorem guarded_lifecycle_with_admitted_callee_is_safe
    (shape : DescriptorCalleeShape) (h : isAdmittedShape shape = true) :
    programVerdict { acquired := true, sentinelGuarded := true, released := true } shape = .safe := by
  unfold programVerdict
  rw [guarded_open_close_is_safe, admitted_shape_is_safe shape h]
  rfl

theorem leaked_lifecycle_never_safe (guarded : Bool) (shape : DescriptorCalleeShape) :
    programVerdict { acquired := true, sentinelGuarded := guarded, released := false } shape ≠ .safe := by
  unfold programVerdict
  rw [leaked_descriptor_is_unsafe guarded, joinVerdict_unsafe_left]
  decide

/-! ## 6. Concrete conformance witness -/

/-- Concrete witness exercising every refused descriptor/handle callee shape,
    unmet and non-literal `fcntl`-style command premises, descriptor leak, and
    unguarded close alongside the positive single-descriptor open/guard/close
    and matching `F_SETFD` (command 2) literal-premise controls. -/
theorem concrete_descriptor_refused_shapes_witness :
    let validLc : SingleDescriptorLifecycle :=
      { acquired := true, sentinelGuarded := true, released := true }
    let leakedLc : SingleDescriptorLifecycle :=
      { acquired := true, sentinelGuarded := true, released := false }
    let unguardedLc : SingleDescriptorLifecycle :=
      { acquired := true, sentinelGuarded := false, released := true }
    -- Refused descriptor/handle shapes stay Unknown (never Safe)
    programVerdict validLc .arrayOutSlot = .unknown ∧
    programVerdict validLc .commandDependentCreator = .unknown ∧
    programVerdict validLc (.literalPremiseUse 2 (some 0)) = .unknown ∧
    programVerdict validLc (.literalPremiseUse 2 (some 3)) = .unknown ∧
    programVerdict validLc (.literalPremiseUse 2 none) = .unknown ∧
    programVerdict validLc .statusConditionedOutList = .unknown ∧
    programVerdict validLc .successOnlyTransfer = .unknown ∧
    programVerdict validLc .inPlaceLifecycle = .unknown ∧
    programVerdict validLc .pointerSentinel = .unknown ∧
    programVerdict validLc .unreadablePrototype = .unknown ∧
    programVerdict validLc .ancillaryCreation = .unknown ∧
    programVerdict validLc .uncontractedWrapper = .unknown ∧
    -- Leaked and unguarded lifecycles stay Unsafe (never Safe)
    programVerdict leakedLc .singleBorrow = .unsafeVerdict ∧
    programVerdict unguardedLc .singleBorrow = .unsafeVerdict ∧
    -- Positive controls certify Safe
    programVerdict validLc .singleBorrow = .safe ∧
    programVerdict validLc (.literalPremiseUse 2 (some 2)) = .safe := by
  decide

end QCore.DescriptorRefusedShapes
