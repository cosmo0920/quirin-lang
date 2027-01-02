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
# Dispatch-table callback slot registration (card `OPENSSL-DISPATCH-TABLE-SLOT-REGISTRATION`)

Formalizes the fail-closed contract vocabulary boundary, dispatch-table
initializer candidate extraction, and gateway rule 12n opaque-slot decision
semantics for `SSL_set_quic_tls_cbs` / `OSSL_DISPATCH` struct-array
initializers (`C04.19.3`, gateway rule `12n`):

1. **Contract vocabulary boundary (`C04.19.3`)**:
   - `resource_callback_slot_registered(P, TAG.FIELD, F)` requires an opaque
     record holder `P`, a single-level slot path `TAG.FIELD`, and a direct
     function-pointer parameter `F` (`fnptr`).
   - `SSL_set_quic_tls_cbs(SSL *ssl, const OSSL_DISPATCH *cbs, void *arg)`
     passes a pointer to an `OSSL_DISPATCH` struct array (`ptr<const, u8>`),
     not a function pointer; `C04.19.3` therefore refuses declaring it with
     `resource_callback_slot_registered`, keeping `SSL_set_quic_tls_cbs`
     undeclared and `ssl_st.quic_crypto_release_rcd` unregistered.
2. **Dispatch-table initializer candidate extraction**:
   - An `OSSL_DISPATCH` table is a `{ function_id, function }` array terminated
     by `{ 0, NULL }`.
   - Only a constant struct-array initializer whose entries before the null
     terminator are constant function pointers yields a closed candidate set
     for a given `function_id`.
   - Any non-constant table, external pointer, mutated table, or entry holding
     a dynamic or casted non-constant function expression yields an open set
     (`SlotCandidateSet.openSet`), which fails closed.
3. **Gateway rule `12n` opaque-slot decision (`RunMemberFacts::decides` &
   `legacy_callback_route::member_candidates`)**:
   - An opaque slot invocation (`resource_callback_slot_invoked`) is decided
     only when run-level member facts are installed, no unit defines the opaque
     record `struct TAG`, at least one declaration registers the slot, the
     run's closure is closed, and every candidate has a neutral (identity)
     contract.
   - Missing run facts, a defined record, an unregistered slot (such as
     `SSL_free`'s `quic_crypto_release_rcd` while `SSL_set_quic_tls_cbs` is
     undeclared), an open dispatch-table closure, an uncontracted candidate,
     or an effectful candidate all fail closed to `AnalysisStatus.unknown`
     (never `AnalysisStatus.safe`).
   - A closed neutral registration (or a run-closed empty registered slot)
     certifies `AnalysisStatus.safe`.

Corresponds to:
* `crates/qcore-contract/src/contract_callback.rs` (`SLOT_REGISTERED`,
  `function_pointer`, `slot_member`)
* `crates/qcore-c-gateway/src/member_run_facts.rs` (`RunMemberFacts::decides`,
  `RunMemberFacts::closure`, `declarations_unit`)
* `crates/qcore-c-gateway/src/legacy_callback_route.rs`
  (`Parser::member_candidates`)
* `crates/qcore-c-gateway/tests/openssl_dispatch_table_slot_registration.rs`
-/

namespace QCore.OpensslDispatchTableSlotRegistration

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

/-! ## 2. Contract vocabulary boundary (`C04.19.3`) -/

/-- Kind of the callback parameter in a slot-registration declaration. -/
inductive CallbackParamKind where
  | fnptr
  | dispatchTablePtr
  | opaqueDataPtr
  deriving DecidableEq, Repr

/-- Shape of a `resource_callback_slot_registered(P, TAG.FIELD, F)` clause. -/
structure SlotDeclForm where
  holderOpaque : Bool
  paramKind : CallbackParamKind
  singleFieldPath : Bool
  deriving DecidableEq, Repr

/-- `C04.19.3` admission predicate for `resource_callback_slot_registered`. -/
def admitSlotRegistrationDecl (d : SlotDeclForm) : Bool :=
  d.holderOpaque && (d.paramKind == .fnptr) && d.singleFieldPath

theorem dispatch_table_param_refused (opaqueHolder singleField : Bool) :
    admitSlotRegistrationDecl
      { holderOpaque := opaqueHolder
        paramKind := .dispatchTablePtr
        singleFieldPath := singleField } = false := by
  cases opaqueHolder <;> cases singleField <;> rfl

theorem opaque_data_param_refused (opaqueHolder singleField : Bool) :
    admitSlotRegistrationDecl
      { holderOpaque := opaqueHolder
        paramKind := .opaqueDataPtr
        singleFieldPath := singleField } = false := by
  cases opaqueHolder <;> cases singleField <;> rfl

theorem nested_slot_path_refused (opaqueHolder : Bool) (pk : CallbackParamKind) :
    admitSlotRegistrationDecl
      { holderOpaque := opaqueHolder
        paramKind := pk
        singleFieldPath := false } = false := by
  cases opaqueHolder <;> cases pk <;> rfl

theorem direct_fnptr_slot_registration_admitted :
    admitSlotRegistrationDecl
      { holderOpaque := true
        paramKind := .fnptr
        singleFieldPath := true } = true := rfl

/-! ## 3. Dispatch-table initializer model (`OSSL_DISPATCH`) -/

/-- Value form of one `{ function_id, function }` entry in an `OSSL_DISPATCH`
    table initializer. -/
inductive DispatchEntryValue where
  | constantFn (fnId : Nat)
  | nullTerminator
  | dynamicExpr
  | castedNonConst
  deriving DecidableEq, Repr

/-- One `{ function_id, function }` row of an `OSSL_DISPATCH` array. -/
structure DispatchEntry where
  funcId : Nat
  value : DispatchEntryValue
  deriving DecidableEq, Repr

/-- How a dispatch table argument to `SSL_set_quic_tls_cbs` is initialized. -/
inductive DispatchTableInit where
  | constantArray (entries : List DispatchEntry)
  | nonConstantTable
  | externalPointer
  | mutatedTable
  deriving DecidableEq, Repr

/-- Closure of candidate function IDs for a callback slot. -/
inductive SlotCandidateSet where
  | closed (candidates : List Nat)
  | openSet
  deriving DecidableEq, Repr

/-- Scan an `OSSL_DISPATCH` entry list up to the `{ 0, NULL }` terminator,
    collecting constant function IDs matching `targetFuncId`. Any non-constant
    entry opens the candidate set (fail-closed). -/
def scanDispatchEntries (targetFuncId : Nat) : List DispatchEntry → SlotCandidateSet
  | [] => .closed []
  | e :: rest =>
      if e.funcId == 0 && e.value == .nullTerminator then
        .closed []
      else
        match e.value with
        | .constantFn fnId =>
            match scanDispatchEntries targetFuncId rest with
            | .openSet => .openSet
            | .closed tail =>
                if e.funcId == targetFuncId then
                  .closed (fnId :: tail)
                else
                  .closed tail
        | .nullTerminator =>
            -- Non-zero function_id with null function: no candidate added, continue scan.
            scanDispatchEntries targetFuncId rest
        | .dynamicExpr => .openSet
        | .castedNonConst => .openSet

/-- Extract slot candidates for `targetFuncId` from a dispatch-table initializer.
    Only constant arrays of constant entries close the slot; every other form
    fails closed to `.openSet`. -/
def extractDispatchSlotCandidates (targetFuncId : Nat) : DispatchTableInit → SlotCandidateSet
  | .constantArray entries => scanDispatchEntries targetFuncId entries
  | .nonConstantTable => .openSet
  | .externalPointer => .openSet
  | .mutatedTable => .openSet

theorem non_constant_dispatch_table_opens_slot (targetFuncId : Nat) :
    extractDispatchSlotCandidates targetFuncId .nonConstantTable = .openSet := rfl

theorem external_dispatch_table_opens_slot (targetFuncId : Nat) :
    extractDispatchSlotCandidates targetFuncId .externalPointer = .openSet := rfl

theorem mutated_dispatch_table_opens_slot (targetFuncId : Nat) :
    extractDispatchSlotCandidates targetFuncId .mutatedTable = .openSet := rfl

theorem dynamic_entry_opens_slot (targetFuncId fid : Nat) (rest : List DispatchEntry) :
    extractDispatchSlotCandidates targetFuncId
      (.constantArray ({ funcId := fid, value := .dynamicExpr } :: rest)) = .openSet := by
  simp [extractDispatchSlotCandidates, scanDispatchEntries]

theorem casted_non_const_entry_opens_slot (targetFuncId fid : Nat) (rest : List DispatchEntry) :
    extractDispatchSlotCandidates targetFuncId
      (.constantArray ({ funcId := fid, value := .castedNonConst } :: rest)) = .openSet := by
  simp [extractDispatchSlotCandidates, scanDispatchEntries]

theorem terminator_stops_dispatch_scan (targetFuncId : Nat) (rest : List DispatchEntry) :
    extractDispatchSlotCandidates targetFuncId
      (.constantArray ({ funcId := 0, value := .nullTerminator } :: rest)) = .closed [] := by
  simp [extractDispatchSlotCandidates, scanDispatchEntries]

/-! ## 4. Gateway rule `12n` opaque-slot decision -/

/-- Contract classification of a callback candidate function. -/
inductive CandidateContract where
  | neutralIdentity
  | effectfulReleasesArg
  | uncontracted
  deriving DecidableEq, Repr

/-- Run-level context for deciding an opaque callback slot invocation
    (`RunMemberFacts::decides` + `legacy_callback_route::member_candidates`). -/
structure RunSlotContext where
  hasRunFacts : Bool
  recordDefinedInUnit : Bool
  slotRegisteredByDecl : Bool
  candidates : SlotCandidateSet
  contractOf : Nat → CandidateContract

/-- Check whether every candidate in a closed list has a neutral identity contract. -/
def allNeutral (contractOf : Nat → CandidateContract) : List Nat → Bool
  | [] => true
  | c :: cs => (contractOf c == .neutralIdentity) && allNeutral contractOf cs

/-- Gateway rule `12n` decision for an opaque slot invocation
    (`resource_callback_slot_invoked`). -/
def decideSlotInvocation (ctx : RunSlotContext) : AnalysisStatus :=
  if !ctx.hasRunFacts then
    .unknown
  else if ctx.recordDefinedInUnit then
    .unknown
  else if !ctx.slotRegisteredByDecl then
    .unknown
  else
    match ctx.candidates with
    | .openSet => .unknown
    | .closed cands =>
        if allNeutral ctx.contractOf cands then .safe else .unknown

theorem missing_run_facts_fails_closed (ctx : RunSlotContext)
    (h : ctx.hasRunFacts = false) :
    decideSlotInvocation ctx = .unknown := by
  simp [decideSlotInvocation, h]

theorem defined_opaque_record_fails_closed (ctx : RunSlotContext)
    (h : ctx.recordDefinedInUnit = true) :
    decideSlotInvocation ctx = .unknown := by
  cases hrf : ctx.hasRunFacts <;> simp [decideSlotInvocation, hrf, h]

theorem unregistered_slot_fails_closed (ctx : RunSlotContext)
    (h : ctx.slotRegisteredByDecl = false) :
    decideSlotInvocation ctx = .unknown := by
  cases hrf : ctx.hasRunFacts <;> cases hdef : ctx.recordDefinedInUnit <;>
    simp [decideSlotInvocation, hrf, hdef, h]

theorem open_dispatch_table_slot_fails_closed (ctx : RunSlotContext)
    (h : ctx.candidates = .openSet) :
    decideSlotInvocation ctx = .unknown := by
  cases hrf : ctx.hasRunFacts <;> cases hdef : ctx.recordDefinedInUnit <;>
    cases hreg : ctx.slotRegisteredByDecl <;>
    simp [decideSlotInvocation, hrf, hdef, hreg, h]

theorem allNeutral_false_of_mem_non_neutral (contractOf : Nat → CandidateContract)
    (cands : List Nat) (c : Nat) (hmem : c ∈ cands) (hne : contractOf c ≠ .neutralIdentity) :
    allNeutral contractOf cands = false := by
  induction cands with
  | nil => cases hmem
  | cons x xs ih =>
      simp only [List.mem_cons] at hmem
      cases hmem with
      | inl heq =>
          subst heq
          have hbeq : (contractOf c == .neutralIdentity) = false := by
            cases hc : contractOf c <;> simp_all
          simp [allNeutral, hbeq]
      | inr htail =>
          have hrest := ih htail
          simp [allNeutral, hrest]

theorem non_neutral_candidate_fails_closed (ctx : RunSlotContext) (cands : List Nat) (c : Nat)
    (hcands : ctx.candidates = .closed cands)
    (hmem : c ∈ cands)
    (hne : ctx.contractOf c ≠ .neutralIdentity) :
    decideSlotInvocation ctx = .unknown := by
  have hall := allNeutral_false_of_mem_non_neutral ctx.contractOf cands c hmem hne
  cases hrf : ctx.hasRunFacts <;> cases hdef : ctx.recordDefinedInUnit <;>
    cases hreg : ctx.slotRegisteredByDecl <;>
    simp [decideSlotInvocation, hrf, hdef, hreg, hcands, hall]

theorem uncontracted_candidate_fails_closed (ctx : RunSlotContext) (cands : List Nat) (c : Nat)
    (hcands : ctx.candidates = .closed cands)
    (hmem : c ∈ cands)
    (hunc : ctx.contractOf c = .uncontracted) :
    decideSlotInvocation ctx = .unknown := by
  apply non_neutral_candidate_fails_closed ctx cands c hcands hmem
  rw [hunc]
  decide

theorem effectful_candidate_fails_closed (ctx : RunSlotContext) (cands : List Nat) (c : Nat)
    (hcands : ctx.candidates = .closed cands)
    (hmem : c ∈ cands)
    (heff : ctx.contractOf c = .effectfulReleasesArg) :
    decideSlotInvocation ctx = .unknown := by
  apply non_neutral_candidate_fails_closed ctx cands c hcands hmem
  rw [heff]
  decide

theorem closed_neutral_slot_certifies_safe (ctx : RunSlotContext) (cands : List Nat)
    (hrf : ctx.hasRunFacts = true)
    (hdef : ctx.recordDefinedInUnit = false)
    (hreg : ctx.slotRegisteredByDecl = true)
    (hcands : ctx.candidates = .closed cands)
    (hneutral : allNeutral ctx.contractOf cands = true) :
    decideSlotInvocation ctx = .safe := by
  simp [decideSlotInvocation, hrf, hdef, hreg, hcands, hneutral]

theorem empty_closed_registered_slot_certifies_safe (ctx : RunSlotContext)
    (hrf : ctx.hasRunFacts = true)
    (hdef : ctx.recordDefinedInUnit = false)
    (hreg : ctx.slotRegisteredByDecl = true)
    (hcands : ctx.candidates = .closed []) :
    decideSlotInvocation ctx = .safe := by
  simp [decideSlotInvocation, hrf, hdef, hreg, hcands, allNeutral]

/-- Composing a caller's own custody verdict with an unclosed or unregistered
    QUIC TLS slot invocation on `SSL_free` never certifies `Safe`. -/
theorem ssl_free_with_unclosed_quic_slot_never_safe
    (callerStatus : AnalysisStatus) (ctx : RunSlotContext)
    (hunk : decideSlotInvocation ctx = .unknown) :
    joinStatus callerStatus (decideSlotInvocation ctx) ≠ .safe := by
  rw [hunk]
  exact joinStatus_unknown_never_safe callerStatus

/-- Composing a `Safe` caller with a closed neutral slot invocation certifies `Safe`. -/
theorem ssl_free_with_closed_neutral_slot_certifies_safe
    (ctx : RunSlotContext) (cands : List Nat)
    (hrf : ctx.hasRunFacts = true)
    (hdef : ctx.recordDefinedInUnit = false)
    (hreg : ctx.slotRegisteredByDecl = true)
    (hcands : ctx.candidates = .closed cands)
    (hneutral : allNeutral ctx.contractOf cands = true) :
    joinStatus .safe (decideSlotInvocation ctx) = .safe := by
  rw [joinStatus_safe_left]
  exact closed_neutral_slot_certifies_safe ctx cands hrf hdef hreg hcands hneutral

/-! ## 5. Concrete conformance witness -/

/-- Sample `OSSL_FUNC_SSL_QUIC_TLS_CRYPTO_RELEASE_RCD` function ID. -/
def quicCryptoReleaseRcdId : Nat := 2005

/-- Sample neutral callback ID (`quic_release_ok`). -/
def fnQuicReleaseOk : Nat := 1

/-- Sample effectful callback ID (`quic_release_effectful`). -/
def fnQuicReleaseEffectful : Nat := 2

/-- Sample uncontracted callback ID (`quic_release_uncontracted`). -/
def fnQuicReleaseUncontracted : Nat := 3

def sampleContracts : Nat → CandidateContract
  | 1 => .neutralIdentity
  | 2 => .effectfulReleasesArg
  | _ => .uncontracted

def sampleConstantTable : DispatchTableInit :=
  .constantArray
    [ { funcId := 2001, value := .constantFn 10 }
    , { funcId := quicCryptoReleaseRcdId, value := .constantFn fnQuicReleaseOk }
    , { funcId := 0, value := .nullTerminator }
    ]

def sampleDynamicTable : DispatchTableInit :=
  .constantArray
    [ { funcId := quicCryptoReleaseRcdId, value := .castedNonConst }
    , { funcId := 0, value := .nullTerminator }
    ]

/-- Concrete end-to-end witness covering C04.19.3 refusal, dispatch-table
    extraction, fail-closed arms, and closed neutral positive control. -/
theorem concrete_openssl_dispatch_table_slot_registration_witness :
    admitSlotRegistrationDecl
      { holderOpaque := true, paramKind := .dispatchTablePtr, singleFieldPath := true } = false ∧
    admitSlotRegistrationDecl
      { holderOpaque := true, paramKind := .fnptr, singleFieldPath := true } = true ∧
    extractDispatchSlotCandidates quicCryptoReleaseRcdId sampleConstantTable =
      .closed [fnQuicReleaseOk] ∧
    extractDispatchSlotCandidates quicCryptoReleaseRcdId sampleDynamicTable = .openSet ∧
    decideSlotInvocation
      { hasRunFacts := true
        recordDefinedInUnit := false
        slotRegisteredByDecl := false
        candidates := .closed [fnQuicReleaseOk]
        contractOf := sampleContracts } = .unknown ∧
    decideSlotInvocation
      { hasRunFacts := true
        recordDefinedInUnit := false
        slotRegisteredByDecl := true
        candidates := .openSet
        contractOf := sampleContracts } = .unknown ∧
    decideSlotInvocation
      { hasRunFacts := true
        recordDefinedInUnit := false
        slotRegisteredByDecl := true
        candidates := .closed [fnQuicReleaseEffectful]
        contractOf := sampleContracts } = .unknown ∧
    decideSlotInvocation
      { hasRunFacts := true
        recordDefinedInUnit := false
        slotRegisteredByDecl := true
        candidates := .closed [fnQuicReleaseUncontracted]
        contractOf := sampleContracts } = .unknown ∧
    decideSlotInvocation
      { hasRunFacts := true
        recordDefinedInUnit := false
        slotRegisteredByDecl := true
        candidates := .closed [fnQuicReleaseOk]
        contractOf := sampleContracts } = .safe := by
  decide

end QCore.OpensslDispatchTableSlotRegistration
