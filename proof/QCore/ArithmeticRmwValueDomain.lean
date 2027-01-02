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

import QCore.AtomicSourceRoute
import QCore.ExecutionCoverage

/-!
# Arithmetic RMW value-domain fail-closed boundary (card CG29-ARITHMETIC-RMW-VALUE-DOMAIN)

Formalizes the fail-closed conformance boundary between:

* `crates/qcore-core/src/execution_coverage.rs` (`QCore.ExecutionCoverage`),
  whose `Instr` vocabulary enumerates only literal-writing atomic operations
  (`store`, `xchg`, `cas`) and no arithmetic read-modify-write (`fetch_add`,
  `fetch_sub`, etc.), so every location's value domain is its syntactic
  literals (`QCore.ExecutionCoverage.read_values_are_literals`); and
* `crates/qcore-c-gateway/src/atomic_publication_source.rs` (`route_flag_access`,
  `match_publisher`, `match_consumer`), which refuses every read-modify-write,
  compare-exchange, fence, and legacy `__sync` builtin by name and admits only
  plain release/seq_cst stores in the publisher and plain acquire/seq_cst loads
  in the consumer.

Faithful Clang AST extraction and Rust-to-Lean correspondence remain stated
review premises (trust boundary 28).
-/

namespace QCore.ArithmeticRmwValueDomain

open QCore.AtomicSourceRoute (FormClass Operation lookup)
open QCore.AtomicPublication (StoreOrder LoadOrder releases acquires)

/-- Which half of the one-flag / one-payload publication protocol is being
checked (`match_publisher` vs. `match_consumer`). -/
inductive PublicationRole where
  | publisher
  | consumer
deriving DecidableEq, Repr

/-- Decision of `atomic_publication_source::route_flag_access` followed by the
role check in `match_publisher` / `match_consumer`. -/
inductive FlagAccessDecision where
  | admittedStore (form : String)
  | admittedLoad (form : String)
  | namedAtomicRefusal (form : String)
  | unsupportedShape
deriving DecidableEq, Repr

/-- Whether a `FlagAccessDecision` admits the flag access. -/
def FlagAccessDecision.isAdmitted : FlagAccessDecision → Bool
  | .admittedStore _ | .admittedLoad _ => true
  | .namedAtomicRefusal _ | .unsupportedShape => false

/-- Route a classified `QCore.AtomicSourceRoute.Operation` through
`atomic_publication_source::route_flag_access` and the publisher/consumer role
check. -/
def decideFlagOperation (role : PublicationRole) (form : String) :
    Operation → FlagAccessDecision
  | .store =>
      match role with
      | .publisher => .admittedStore form
      | .consumer => .unsupportedShape
  | .load =>
      match role with
      | .consumer => .admittedLoad form
      | .publisher => .unsupportedShape
  | .init => .unsupportedShape
  | .readModifyWrite | .compareExchange | .threadFence | .signalFence =>
      .namedAtomicRefusal form

/-- Route a builtin name through `QCore.AtomicSourceRoute.lookup` and the
publication flag-access gate. -/
def decideBuiltinForPublication (role : PublicationRole) (name : String) :
    FlagAccessDecision :=
  match lookup name with
  | some .load => decideFlagOperation role name .load
  | some .store => decideFlagOperation role name .store
  | some .init => decideFlagOperation role name .init
  | some .readModifyWrite => decideFlagOperation role name .readModifyWrite
  | some .compareExchange => decideFlagOperation role name .compareExchange
  | some .fence => decideFlagOperation role name .threadFence
  | some .signalFence => decideFlagOperation role name .signalFence
  | some .legacySync => .namedAtomicRefusal name
  | some .byPointer => .unsupportedShape
  | none => .unsupportedShape

/-- Refusal reason for a publication candidate checked at the arithmetic-RMW
value-domain boundary. -/
inductive PublicationRefusal where
  | publisherRefused (d : FlagAccessDecision)
  | consumerRefused (d : FlagAccessDecision)
  | nonSynchronizingOrder
deriving DecidableEq, Repr

/-- Witness returned when a publication candidate is admitted: plain store in
the publisher and plain load in the consumer, with synchronizing orders. -/
structure AdmittedPublication where
  publisherForm : String
  consumerForm : String
  storeOrder : StoreOrder
  loadOrder : LoadOrder
deriving DecidableEq, Repr

def storeOrderSynchronizes : StoreOrder → Bool
  | .release | .seqCst => true
  | .relaxed => false

def loadOrderSynchronizes : LoadOrder → Bool
  | .acquire | .seqCst => true
  | .relaxed => false

/-- End-to-end decision for a publication candidate's flag builtins and memory
orders. -/
def decidePublication (pubBuiltin consBuiltin : String)
    (storeOrd : StoreOrder) (loadOrd : LoadOrder) :
    Except PublicationRefusal AdmittedPublication :=
  match decideBuiltinForPublication .publisher pubBuiltin with
  | .admittedStore pubForm =>
      match decideBuiltinForPublication .consumer consBuiltin with
      | .admittedLoad consForm =>
          if storeOrderSynchronizes storeOrd && loadOrderSynchronizes loadOrd then
            .ok {
              publisherForm := pubForm
              consumerForm := consForm
              storeOrder := storeOrd
              loadOrder := loadOrd
            }
          else
            .error .nonSynchronizingOrder
      | other => .error (.consumerRefused other)
  | other => .error (.publisherRefused other)

/-- Fail-closed: every `Operation.readModifyWrite` is refused by name in both
publisher and consumer roles. -/
theorem rmw_operation_refused (role : PublicationRole) (form : String) :
    decideFlagOperation role form .readModifyWrite = .namedAtomicRefusal form ∧
      (decideFlagOperation role form .readModifyWrite).isAdmitted = false :=
  ⟨rfl, rfl⟩

/-- Fail-closed: compare-exchange and fences are refused by name in both
publisher and consumer roles. -/
theorem cas_and_fence_operations_refused (role : PublicationRole) (form : String) :
    decideFlagOperation role form .compareExchange = .namedAtomicRefusal form ∧
      decideFlagOperation role form .threadFence = .namedAtomicRefusal form ∧
      decideFlagOperation role form .signalFence = .namedAtomicRefusal form :=
  ⟨rfl, rfl, rfl⟩

/-- Fail-closed: every listed RMW builtin (including `__c11_atomic_fetch_add`,
`__atomic_fetch_add`, `__c11_atomic_fetch_sub`, `__c11_atomic_exchange`) is
refused by name in the publisher role. -/
theorem all_rmw_builtins_refused_in_publisher (name : String)
    (h : lookup name = some .readModifyWrite) :
    decideBuiltinForPublication .publisher name = .namedAtomicRefusal name := by
  simp [decideBuiltinForPublication, h, decideFlagOperation]

/-- Fail-closed: every listed RMW builtin is refused by name in the consumer
role. -/
theorem all_rmw_builtins_refused_in_consumer (name : String)
    (h : lookup name = some .readModifyWrite) :
    decideBuiltinForPublication .consumer name = .namedAtomicRefusal name := by
  simp [decideBuiltinForPublication, h, decideFlagOperation]

/-- Fail-closed: every listed compare-exchange builtin (including
`__atomic_compare_exchange_n`) is refused by name in both roles. -/
theorem all_cas_builtins_refused (role : PublicationRole) (name : String)
    (h : lookup name = some .compareExchange) :
    decideBuiltinForPublication role name = .namedAtomicRefusal name := by
  simp [decideBuiltinForPublication, h, decideFlagOperation]

/-- Fail-closed: every legacy `__sync` builtin is refused by name in both
roles. -/
theorem legacy_sync_builtins_refused (role : PublicationRole) (name : String)
    (h : lookup name = some .legacySync) :
    decideBuiltinForPublication role name = .namedAtomicRefusal name := by
  simp [decideBuiltinForPublication, h]

/-- Fail-closed: every unlisted builtin is refused as `unsupportedShape`. -/
theorem unlisted_builtin_refused (role : PublicationRole) (name : String)
    (h : lookup name = none) :
    decideBuiltinForPublication role name = .unsupportedShape := by
  simp [decideBuiltinForPublication, h]

/-- Soundness of the publication gate: an admitted candidate necessarily uses a
listed plain `store` in the publisher, a listed plain `load` in the consumer,
a releasing store order, and an acquiring load order. -/
theorem admitted_publication_uses_plain_store_and_load
    (pubBuiltin consBuiltin : String) (storeOrd : StoreOrder) (loadOrd : LoadOrder)
    (adm : AdmittedPublication)
    (h : decidePublication pubBuiltin consBuiltin storeOrd loadOrd = .ok adm) :
    lookup pubBuiltin = some .store ∧
      lookup consBuiltin = some .load ∧
      releases storeOrd ∧
      acquires loadOrd := by
  unfold decidePublication at h
  cases hPub : lookup pubBuiltin with
  | none =>
      simp [decideBuiltinForPublication, hPub] at h
  | some pubClass =>
      cases pubClass <;> simp [decideBuiltinForPublication, hPub, decideFlagOperation] at h
      cases hCons : lookup consBuiltin with
      | none =>
          simp [hCons] at h
      | some consClass =>
          cases consClass <;> simp [hCons] at h
          cases storeOrd <;> cases loadOrd <;>
            simp [storeOrderSynchronizes, loadOrderSynchronizes] at h
          all_goals exact ⟨rfl, rfl, by simp [releases], by simp [acquires]⟩

/-- Fail-closed corollary: no publication candidate whose publisher or consumer
uses a read-modify-write or compare-exchange builtin can ever be admitted. -/
theorem rmw_or_cas_never_admitted
    (pubBuiltin consBuiltin : String) (storeOrd : StoreOrder) (loadOrd : LoadOrder)
    (h : lookup pubBuiltin = some .readModifyWrite ∨
         lookup pubBuiltin = some .compareExchange ∨
         lookup consBuiltin = some .readModifyWrite ∨
         lookup consBuiltin = some .compareExchange)
    (adm : AdmittedPublication) :
    decidePublication pubBuiltin consBuiltin storeOrd loadOrd ≠ .ok adm := by
  intro hOk
  obtain ⟨hPub, hCons, _, _⟩ :=
    admitted_publication_uses_plain_store_and_load pubBuiltin consBuiltin storeOrd loadOrd adm hOk
  rcases h with h | h | h | h
  · rw [h] at hPub; cases hPub
  · rw [h] at hPub; cases hPub
  · rw [h] at hCons; cases hCons
  · rw [h] at hCons; cases hCons

/-- Connection to `QCore.ExecutionCoverage`: every `QCore.ExecutionCoverage`
fragment's read values lie in its literal value domain (no arithmetic RMW
instruction exists in `QCore.ExecutionCoverage.Instr`). -/
theorem execution_coverage_reads_stay_in_literal_domain
    {F : QCore.ExecutionCoverage.Frag} {ps : List (List QCore.WeakMemory.Kind)}
    (hruns : QCore.ExecutionCoverage.AllRun F.threads ps)
    {srcs : List Nat} {mos : List (List Nat)} {sc : List Nat}
    (hrf : (QCore.ExecutionCoverage.encode (QCore.ExecutionCoverage.assemble F ps) srcs mos sc).rfValid = true)
    {e : QCore.WeakMemory.Event} (he : e ∈ QCore.ExecutionCoverage.assemble F ps)
    {l v : Nat} {o : QCore.WeakMemory.Order}
    (hr : e.kind.read? = some (l, v, o)) :
    v ∈ F.literals l :=
  QCore.ExecutionCoverage.read_values_are_literals hruns hrf he hr

/-- Concrete negative controls: `__c11_atomic_fetch_add`, `__atomic_fetch_add`,
`__c11_atomic_fetch_sub`, `__atomic_fetch_sub`, `__c11_atomic_exchange`, and
`__atomic_compare_exchange_n` are all refused by name. -/
theorem concrete_rmw_controls_refused :
    decidePublication "__c11_atomic_fetch_add" "__c11_atomic_load" .release .acquire =
        .error (.publisherRefused (.namedAtomicRefusal "__c11_atomic_fetch_add")) ∧
      decidePublication "__atomic_fetch_add" "__atomic_load_n" .release .acquire =
        .error (.publisherRefused (.namedAtomicRefusal "__atomic_fetch_add")) ∧
      decidePublication "__c11_atomic_store" "__c11_atomic_fetch_sub" .release .acquire =
        .error (.consumerRefused (.namedAtomicRefusal "__c11_atomic_fetch_sub")) ∧
      decidePublication "__atomic_store_n" "__atomic_fetch_sub" .release .acquire =
        .error (.consumerRefused (.namedAtomicRefusal "__atomic_fetch_sub")) ∧
      decidePublication "__c11_atomic_exchange" "__c11_atomic_load" .release .acquire =
        .error (.publisherRefused (.namedAtomicRefusal "__c11_atomic_exchange")) ∧
      decidePublication "__atomic_compare_exchange_n" "__atomic_load_n" .release .acquire =
        .error (.publisherRefused (.namedAtomicRefusal "__atomic_compare_exchange_n")) :=
  ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- Concrete positive controls: canonical C11 (`__c11_atomic_store` /
`__c11_atomic_load`) and GNU (`__atomic_store_n` / `__atomic_load_n`)
release-acquire publication candidates are admitted. -/
theorem canonical_release_acquire_admitted :
    decidePublication "__c11_atomic_store" "__c11_atomic_load" .release .acquire =
        .ok ⟨"__c11_atomic_store", "__c11_atomic_load", .release, .acquire⟩ ∧
      decidePublication "__atomic_store_n" "__atomic_load_n" .release .acquire =
        .ok ⟨"__atomic_store_n", "__atomic_load_n", .release, .acquire⟩ :=
  ⟨rfl, rfl⟩

end QCore.ArithmeticRmwValueDomain
