/-
  QCore.SimdVectorValue — Scalar-Lane SIMD Vector Custody Invariance

  Models fixed-width scalar-lane SIMD vector values (`flb_vector8`, `flb_vector32`,
  `__m128i`, `uint8x16_t`) used exclusively through contracted pure-borrowed SIMD
  operations (`flb_simd.h`).

  Proves:
  1. A scalar-lane SIMD vector carries zero resource handles.
  2. Every contracted pure-borrowed SIMD operation (`Borrowed` parameters,
     `ReturnNone` result, no container/out/callback effects) leaves the resource
     custody state identically unchanged.
  3. Any uncontracted vector operation, pointer-lane vector, or vector arithmetic
     fails closed (`none` / `Unknown`), matching CG30 refusal semantics.
-/

namespace QCore.SimdVectorValue

/-- Lane element category of a SIMD vector type. -/
inductive LaneKind where
  | scalar
  | pointer
  deriving DecidableEq, Repr

/-- Parameter custody mode for a SIMD call boundary. -/
inductive ParamMode where
  | borrowed
  | owned
  | released
  deriving DecidableEq, Repr

/-- Return custody mode for a SIMD call boundary. -/
inductive ReturnMode where
  | none
  | owned
  deriving DecidableEq, Repr

/-- AST node category for a vector-typed expression or declaration. -/
inductive SimdAstNode where
  | sizeOfExpr
  | localVarDecl (initCallee : Option String)
  | localVarRef
  | contractedCalleeRef (callee : String)
  | implicitDecayOrL2R
  | addrOfLocal
  | directCall (callee : String)
  | vectorArithOrSubscript
  | paramOrReturnDecl
  deriving DecidableEq, Repr

/-- Pure-borrowed contract summary for a callee, with optional weak
    interior-boundary byte-alignment multiple (`quant #align N multiple;`). -/
structure PureSimdContract where
  params : List ParamMode
  ret : ReturnMode
  alignBytes : Option Nat := none
  deriving DecidableEq, Repr

/-- Whether an alignment/stride multiple `n` is a positive power of two
    (e.g. `16` for 128-bit SSE2/NEON SIMD lanes). -/
def validAlign (n : Nat) : Bool :=
  n > 0 && (n &&& (n - 1)) == 0

/-- Weak interior-boundary alignment validity: `none` (unconstrained scalar
    helper) or `some n` with positive power-of-two `n`. -/
def validAlignOpt : Option Nat → Bool
  | none => true
  | some n => validAlign n

/-- A contract is pure-borrowed iff every parameter is `borrowed`, return is
    `none`, and any declared `quant #align N multiple;` has a valid positive
    power-of-two byte alignment. -/
def PureSimdContract.isPureBorrowed (c : PureSimdContract) : Bool :=
  c.ret == ReturnMode.none && c.params.all (· == ParamMode.borrowed) && validAlignOpt c.alignBytes

/-- Resource handles carried by a SIMD vector of lane kind `k`.
    A scalar-lane SIMD vector carries zero resource handles. -/
def carriedHandles : LaneKind → Option Nat
  | LaneKind.scalar => some 0
  | LaneKind.pointer => none

/-- Gateway admission predicate for a vector-typed AST node given a contract table. -/
def admittedSimdNode (contracts : String → Option PureSimdContract)
    (lane : LaneKind) (node : SimdAstNode) : Bool :=
  match lane with
  | LaneKind.pointer => false
  | LaneKind.scalar =>
    match node with
    | SimdAstNode.sizeOfExpr => true
    | SimdAstNode.localVarDecl none => true
    | SimdAstNode.localVarDecl (some callee) =>
      match contracts callee with
      | some c => c.isPureBorrowed
      | none => false
    | SimdAstNode.localVarRef => true
    | SimdAstNode.contractedCalleeRef callee =>
      match contracts callee with
      | some c => c.isPureBorrowed
      | none => false
    | SimdAstNode.implicitDecayOrL2R => true
    | SimdAstNode.addrOfLocal => true
    | SimdAstNode.directCall callee =>
      match contracts callee with
      | some c => c.isPureBorrowed
      | none => false
    | SimdAstNode.vectorArithOrSubscript => false
    | SimdAstNode.paramOrReturnDecl => false

/-- Abstract custody state (list of live owned resource IDs). -/
abbrev CustodyState := List Nat

/-- Stepping a contracted pure-borrowed SIMD operation over custody state `st`. -/
def stepSimdNode (contracts : String → Option PureSimdContract)
    (lane : LaneKind) (node : SimdAstNode) (st : CustodyState) : Option CustodyState :=
  if admittedSimdNode contracts lane node then some st else none

/-- Theorem 1: A scalar-lane SIMD vector carries exactly zero resource handles. -/
theorem scalar_lane_carries_zero_handles :
    carriedHandles LaneKind.scalar = some 0 := rfl

/-- Theorem 2: Pointer-lane SIMD vectors are unconditionally refused (fail-closed). -/
theorem pointer_lane_always_refused
    (contracts : String → Option PureSimdContract) (node : SimdAstNode) :
    admittedSimdNode contracts LaneKind.pointer node = false := rfl

/-- Theorem 3: Vector arithmetic, lane subscripting, and vector parameters/returns
    are always refused (preserving CG30 refusal). -/
theorem vector_arith_always_refused
    (contracts : String → Option PureSimdContract) (lane : LaneKind) :
    admittedSimdNode contracts lane SimdAstNode.vectorArithOrSubscript = false := by
  cases lane <;> rfl

theorem vector_param_or_return_always_refused
    (contracts : String → Option PureSimdContract) (lane : LaneKind) :
    admittedSimdNode contracts lane SimdAstNode.paramOrReturnDecl = false := by
  cases lane <;> rfl

/-- Theorem 4: An uncontracted direct call is always refused (fail-closed). -/
theorem uncontracted_call_refused
    (contracts : String → Option PureSimdContract) (lane : LaneKind) (callee : String)
    (hNone : contracts callee = none) :
    admittedSimdNode contracts lane (SimdAstNode.directCall callee) = false := by
  cases lane with
  | pointer => rfl
  | scalar => simp [admittedSimdNode, hNone]

/-- Theorem 5 (Custody Invariance): Any admitted SIMD node preserves the custody state
    identically — it neither acquires nor releases nor leaks any resource handle. -/
theorem admitted_simd_preserves_custody
    (contracts : String → Option PureSimdContract)
    (lane : LaneKind) (node : SimdAstNode) (st st' : CustodyState)
    (hStep : stepSimdNode contracts lane node st = some st') :
    st' = st := by
  unfold stepSimdNode at hStep
  split at hStep
  · injection hStep with hEq
    exact hEq.symm
  · cases hStep

/-- Theorem 6 (Sequence Invariance): Any finite trace of admitted SIMD operations
    preserves the custody state identically. -/
def stepSimdTrace (contracts : String → Option PureSimdContract)
    (ops : List (LaneKind × SimdAstNode)) (st : CustodyState) : Option CustodyState :=
  match ops with
  | [] => some st
  | (lane, node) :: rest =>
    match stepSimdNode contracts lane node st with
    | some st1 => stepSimdTrace contracts rest st1
    | none => none

theorem simd_trace_preserves_custody
    (contracts : String → Option PureSimdContract)
    (ops : List (LaneKind × SimdAstNode)) (st st' : CustodyState)
    (hTrace : stepSimdTrace contracts ops st = some st') :
    st' = st := by
  induction ops generalizing st with
  | nil =>
    simp [stepSimdTrace] at hTrace
    exact hTrace.symm
  | cons hd tl ih =>
    rcases hd with ⟨lane, node⟩
    simp only [stepSimdTrace] at hTrace
    cases hStep : stepSimdNode contracts lane node st with
    | none => simp [hStep] at hTrace
    | some st1 =>
      simp [hStep] at hTrace
      have hEq := admitted_simd_preserves_custody contracts lane node st st1 hStep
      rw [hEq] at hTrace
      exact ih st hTrace

/-- Theorem 7: 16-byte SIMD alignment (`quant #align 16 multiple;`) is valid. -/
theorem align_16_valid : validAlign 16 = true := by decide

/-- Theorem 8: Zero alignment fails closed (`validAlign 0 = false`), and any
    contract declaring `alignBytes = some 0` is rejected. -/
theorem zero_align_refused (params : List ParamMode) (ret : ReturnMode) :
    (PureSimdContract.mk params ret (some 0)).isPureBorrowed = false := by
  simp [PureSimdContract.isPureBorrowed, validAlignOpt, validAlign]

/-- Theorem 9 (Weak Interior Boundary): Stepping a buffer of length `len ≥ n`
    by a positive alignment multiple `n` strictly decreases the remaining length
    while preserving the interior boundary `0 ≤ len - n < len`. -/
theorem weak_interior_stride_progress (len n : Nat) (hPos : 0 < n) (hGe : n ≤ len) :
    len - n < len := Nat.sub_lt (Nat.lt_of_lt_of_le hPos hGe) hPos

end QCore.SimdVectorValue
