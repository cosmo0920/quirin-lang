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

/-! Card `D02-BUCKETS-STALE` (sole remaining residual `D02-B00-LEDGER-SNAPSHOT`):
the live per-directory contract-module tally and clause-pin coverage check
published by `docs/reports/remaining-d02/build_matrix.py` through
`scripts/contract_corpus.py`.

Previously, `corpus.contract_modules` was derived live from disk while
`corpus.contract_modules_per_directory` and `corpus.contract_clause_pin` were
read verbatim from card B00's frozen 59-module ledger, juxtaposing a stale
59-module snapshot beside the live module count (violating `docs/agents/evidence.md`
constraint 25).

This module models the live per-directory bucketing and fail-closed sum checks
and proves:

* **Live per-directory counts sum strictly to `contract_modules`.**
  `tallyDirs_sum_eq_length` proves that bucketing every canonical contract
  module into its directory yields a map whose sum equals the live module count,
  and `live_tally_always_passes_check` proves it always passes the fail-closed
  validator.
* **Any stale snapshot whose sum disagrees with the live count is refused.**
  `stale_snapshot_refused` and `strictly_smaller_snapshot_refused` prove that
  any per-directory map whose sum differs from `contract_modules` (in particular
  B00's frozen 59-module table against any larger live corpus) is rejected
  fail-closed (`none`).
* **Clause-pin lock coverage must equal the live module count.**
  `stale_lock_coverage_refused` proves that a lock table covering a different
  number of modules than the live corpus is rejected fail-closed.
* **Non-vacuous transcribed instances.** Concrete `decide` proofs verify B00's
  frozen 59-module table sums to 59, is refused against 247 and 621, and the
  live 621-module table passes.

What is **not** proved here. That `scripts/contract_corpus.py` and
`docs/reports/remaining-d02/build_matrix.py` implement these functions is a
transcription premise, checked by `scripts/tests/test_build_matrix_sections.py`
rather than by extraction. -/
namespace QCore.CorpusModuleTally

/-- A top-level contract directory name, e.g. `chunkio` or `fluent_bit`. -/
abbrev DirName := String

/-- A logical contract module path, e.g. `chunkio/chunk_destructor.qv`. -/
abbrev ModulePath := String

/-- A canonical contract module with its logical path and top-level directory. -/
structure CorpusModule where
  path : ModulePath
  dir : DirName
  deriving DecidableEq, Repr

/-- Increment the count for `dir` in a per-directory association list. -/
def bump : List (DirName × Nat) → DirName → List (DirName × Nat)
  | [], d => [(d, 1)]
  | (key, count) :: rest, d =>
    if key = d then (key, count + 1) :: rest else (key, count) :: bump rest d

/-- Live per-directory tally computed from the canonical contract module list. -/
def tallyDirs : List CorpusModule → List (DirName × Nat)
  | [] => []
  | m :: rest => bump (tallyDirs rest) m.dir

/-- Sum of all per-directory module counts. -/
def dirSum : List (DirName × Nat) → Nat
  | [] => 0
  | (_, count) :: rest => count + dirSum rest

/-- Fail-closed check matching `contract_corpus.verify_modules_per_directory`:
accepts `perDir` iff its counts sum strictly to `liveCount`. -/
def checkPerDirectory (perDir : List (DirName × Nat)) (liveCount : Nat) :
    Option (List (DirName × Nat)) :=
  if dirSum perDir = liveCount then some perDir else none

/-- One locked contract module entry from a provider `contract-inventory.lock`. -/
structure LockEntry where
  path : ModulePath
  dir : DirName
  externDecls : Nat
  clauses : Nat
  deriving DecidableEq, Repr

/-- Total pinned clauses across all lock entries. -/
def totalClauses : List LockEntry → Nat
  | [] => 0
  | e :: rest => e.clauses + totalClauses rest

/-- Total `extern fn` declarations across all lock entries. -/
def totalExternDecls : List LockEntry → Nat
  | [] => 0
  | e :: rest => e.externDecls + totalExternDecls rest

/-- Count of locked modules declaring at least one `extern fn`. -/
def filesWithExtern : List LockEntry → Nat
  | [] => 0
  | e :: rest => (if e.externDecls > 0 then 1 else 0) + filesWithExtern rest

/-- Fail-closed check that provider inventory locks cover exactly `liveCount`
modules before publishing `contract_clause_pin`. -/
def checkLockCoverage (locks : List LockEntry) (liveCount : Nat) : Option Nat :=
  if locks.length = liveCount then some (totalClauses locks) else none

theorem dirSum_bump (counts : List (DirName × Nat)) (d : DirName) :
    dirSum (bump counts d) = dirSum counts + 1 := by
  induction counts with
  | nil => rfl
  | cons head rest ih =>
    obtain ⟨key, count⟩ := head
    by_cases h : key = d
    · simp [bump, dirSum, h]
      omega
    · simp [bump, dirSum, h, ih]
      omega

/-- **Live per-directory counts sum strictly to `contract_modules`.** -/
theorem tallyDirs_sum_eq_length (modules : List CorpusModule) :
    dirSum (tallyDirs modules) = modules.length := by
  induction modules with
  | nil => rfl
  | cons _ rest ih => simp [tallyDirs, dirSum_bump, ih]

/-- **The live per-directory derivation always passes the fail-closed check.** -/
theorem live_tally_always_passes_check (modules : List CorpusModule) :
    checkPerDirectory (tallyDirs modules) modules.length = some (tallyDirs modules) := by
  simp [checkPerDirectory, tallyDirs_sum_eq_length]

/-- **Any stale snapshot whose sum disagrees with `liveCount` is refused fail-closed.** -/
theorem stale_snapshot_refused (snapshot : List (DirName × Nat)) (liveCount : Nat)
    (h : dirSum snapshot ≠ liveCount) :
    checkPerDirectory snapshot liveCount = none := by
  simp [checkPerDirectory, h]

/-- **Any historical snapshot with strictly fewer modules than the live corpus is refused.** -/
theorem strictly_smaller_snapshot_refused (snapshot : List (DirName × Nat)) (liveCount : Nat)
    (h : dirSum snapshot < liveCount) :
    checkPerDirectory snapshot liveCount = none := by
  apply stale_snapshot_refused
  omega

/-- Adding a contract module to the corpus increments the live per-directory sum by 1. -/
theorem adding_module_increments_dirSum (m : CorpusModule) (rest : List CorpusModule) :
    dirSum (tallyDirs (m :: rest)) = dirSum (tallyDirs rest) + 1 := by
  simp [tallyDirs, dirSum_bump]

/-- **Any lock table whose module count disagrees with `liveCount` is refused fail-closed.** -/
theorem stale_lock_coverage_refused (locks : List LockEntry) (liveCount : Nat)
    (h : locks.length ≠ liveCount) :
    checkLockCoverage locks liveCount = none := by
  simp [checkLockCoverage, h]

/-- A lock table covering every live module passes the coverage check and publishes
the exact sum of its pinned clauses. -/
theorem live_lock_coverage_accepted (locks : List LockEntry) :
    checkLockCoverage locks locks.length = some (totalClauses locks) := by
  simp [checkLockCoverage]

/-- The number of files carrying extern contracts never exceeds the locked module count. -/
theorem filesWithExtern_le_length (locks : List LockEntry) :
    filesWithExtern locks ≤ locks.length := by
  induction locks with
  | nil => simp [filesWithExtern]
  | cons e rest ih =>
    simp only [filesWithExtern, List.length_cons]
    split <;> omega

/-! ### Transcribed concrete instances -/

/-- Card B00's frozen 59-module per-directory table from `docs/reports/remaining-b00/ledger.json`. -/
def b00FrozenPerDirectory : List (DirName × Nat) :=
  [("cfl", 2), ("chunkio", 40), ("cmetrics", 1), ("fluent_bit", 3),
   ("language", 1), ("libc", 1), ("library", 2), ("librdkafka", 4), ("monkey", 5)]

/-- Live 621-module per-directory table derived from `contract/corpus.json` roots. -/
def livePerDirectory621 : List (DirName × Nat) :=
  [("cfl", 23), ("chunkio", 59), ("fluent_bit", 439), ("fluent_otel_proto", 3),
   ("language", 2), ("libc", 27), ("library", 3), ("librdkafka", 19),
   ("monkey", 41), ("mpack", 2), ("msgpack", 3)]

/-- B00's frozen ledger sums to 59 modules. -/
theorem b00_frozen_sum_is_59 : dirSum b00FrozenPerDirectory = 59 := by
  decide

/-- B00's frozen 59-module snapshot is refused against the 247-module FT-1 count. -/
theorem b00_frozen_refused_against_247 :
    checkPerDirectory b00FrozenPerDirectory 247 = none := by
  decide

/-- B00's frozen 59-module snapshot is refused against the live 621-module corpus. -/
theorem b00_frozen_refused_against_621 :
    checkPerDirectory b00FrozenPerDirectory 621 = none := by
  decide

/-- The live 621-module per-directory table passes the fail-closed check. -/
theorem live_621_passes_check :
    checkPerDirectory livePerDirectory621 621 = some livePerDirectory621 := by
  decide

end QCore.CorpusModuleTally
