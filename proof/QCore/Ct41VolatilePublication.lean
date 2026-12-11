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

import QCore.AtomicPublication

/-! CT41 case-bound proof leg (card `CTP-4`, route (b) — atomic-publication
C-artifact binding, discharging `CT41-PROOF-NOT-BOUND-TO-THE-CASE-ARTIFACT`).

CT41's scenario is a volatile completion flag (`static volatile int done = 0;`)
guarding a static payload (`static int payload;`), expected "No synchronization
proof". `QCore.AtomicPublication.non_atomic_completion_has_no_payload_path`
already proves that any program with `flagKind = .plain ∨ flagKind = .volatile`
has no `HappensBefore .payloadWrite .payloadRead` path.

This module binds `CT41/case.c`'s exact extracted `Program` term to that
theorem with a cross-checked digest pin, alongside the four attribution
controls (`plain.c`, `release_acquire.c`, `relaxed_store.c`, `relaxed_load.c`).

**Explicit premises.** Caller-declared one-shot bounds (`bounds = ⟨1, 1⟩`,
`CT41-BOUNDS-ARE-CALLER-DECLARED-PREMISES`), faithful Clang AST extraction,
and Lean-to-Rust correspondence (constraint 28). -/
namespace QCore.Ct41VolatilePublication

open QCore.AtomicPublication

def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003
def digestMod : Nat := 2 ^ 64

def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * digestMul + x + 1) % digestMod) digestSeed

def encodeFlagKind : FlagKind → Nat
  | .plain => 0
  | .volatile => 1
  | .atomic => 2

def encodeStoreOrder : StoreOrder → Nat
  | .relaxed => 0
  | .release => 1
  | .seqCst => 2

def encodeLoadOrder : LoadOrder → Nat
  | .relaxed => 0
  | .acquire => 1
  | .seqCst => 2

def mixCt41 (p : Program) : Nat :=
  mixNats [encodeFlagKind p.flagKind, p.initial.toNat, p.published.toNat, p.observed.toNat,
    encodeStoreOrder p.storeOrder, encodeLoadOrder p.loadOrder,
    p.bounds.publisherInvocations, p.bounds.successfulConsumers]

/-- `CT41/case.c`: `static volatile int done = 0;`, `done = 1;`, `seen != 1`,
under caller-declared one-shot bounds `⟨1, 1⟩`. -/
def ct41Program : Program where
  flagKind := .volatile
  initial := 0
  published := 1
  observed := 1
  storeOrder := .relaxed
  loadOrder := .relaxed
  bounds := ⟨1, 1⟩

/-- Transcription pin cross-checked by `compiler/tests/proof_leg_digests.rs`. -/
theorem ct41_program_digest : mixCt41 ct41Program = 10852862239587479622 := by decide

/-- CT41's own volatile program has no `synchronizesWith` edge. -/
theorem ct41_has_no_synchronizes_with_edge : ¬ synchronizesWith ct41Program := by
  exact volatile_has_no_synchronizes_with_edge ct41Program rfl

/-- CT41's own volatile program has no payload happens-before path, instantiating
`QCore.AtomicPublication.non_atomic_completion_has_no_payload_path`. -/
theorem ct41_has_no_payload_happens_before_path :
    ¬ HappensBefore ct41Program .payloadWrite .payloadRead := by
  exact non_atomic_completion_has_no_payload_path ct41Program (Or.inr rfl)

/-- Control (`plain.c`): removing `volatile` leaves a plain flag, which still
has no payload happens-before path. -/
theorem ct41_plain_control_has_no_payload_path :
    ¬ HappensBefore { ct41Program with flagKind := .plain } .payloadWrite .payloadRead := by
  exact non_atomic_completion_has_no_payload_path { ct41Program with flagKind := .plain }
    (Or.inl rfl)

/-- Control (`release_acquire.c`): replacing the flag protocol with `_Atomic`
release/acquire establishes the three-edge happens-before path. -/
theorem ct41_release_acquire_control_orders_payload :
    HappensBefore
      { ct41Program with flagKind := .atomic, storeOrder := .release, loadOrder := .acquire }
      .payloadWrite .payloadRead := by
  exact fixture_has_a_real_three_edge_path.2

/-- Control (`relaxed_store.c`): a relaxed atomic store has no synchronization
edge and therefore no payload happens-before path. -/
theorem ct41_relaxed_store_control_has_no_payload_path :
    ¬ HappensBefore
      { ct41Program with flagKind := .atomic, storeOrder := .relaxed, loadOrder := .acquire }
      .payloadWrite .payloadRead := by
  intro path
  exact relaxed_store_has_no_synchronizes_with_edge _ rfl
    (payload_path_requires_synchronization _ path)

/-- Control (`relaxed_load.c`): a relaxed atomic load has no synchronization
edge and therefore no payload happens-before path. -/
theorem ct41_relaxed_load_control_has_no_payload_path :
    ¬ HappensBefore
      { ct41Program with flagKind := .atomic, storeOrder := .release, loadOrder := .relaxed }
      .payloadWrite .payloadRead := by
  intro path
  exact relaxed_load_has_no_synchronizes_with_edge _ rfl
    (payload_path_requires_synchronization _ path)

end QCore.Ct41VolatilePublication
