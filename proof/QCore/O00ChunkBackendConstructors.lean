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
# Card `O00-CHUNK-BACKEND-CONSTRUCTORS`: fail-closed backend constructor dispatch for `cio_chunk_open`

Formalizes the fail-closed gateway semantics for `cio_chunk_open`'s multi-backend
constructor dispatch (`cio_file_open` / `cio_memfs_open`), published-result
discipline (`resource_result_published`, gateway rule 126, `QCore.PublishedResult`),
member-type admission (`struct cio_backend *` vs `void *`), shared-local join
refusal (O00 R15), and error-path custody cleanup.

## Summary of modeled invariants (O00 B04, R15-R18)

1. **Undeclared backend constructors fail closed:** if either `cio_file_open` or
   `cio_memfs_open` lacks a contract in force, `cio_chunk_open` stays `Unknown`
   (never optimistically `Safe`).
2. **Published-result discipline (B04 / R16, rule 126):** when `cio_file_open`
   declares `resource_result_published(ch, cio_chunk.backend, cio_file_close,
   cio_memfs_close)`, any caller path that reads `ch->backend` after a `NULL`
   result, invokes a closer on `ch` after `NULL`, or exits on `NULL` without
   flat-releasing `ch` is refused (`published-result-undecided`, `Unknown`).
3. **Opaque `void *` member store refuses (item 4):** storing an owned backend
   pointer into a `void *` field (`ch->backend`) is outside the typed resource
   projection (`Unknown`); a typed `struct cio_backend *` field is admitted.
4. **Shared multi-constructor local join refuses (R15):** assigning two distinct
   backend constructors into the same `backend` local across branches produces an
   unresolved alias join (`Unknown`); per-branch locals resolve cleanly.
5. **Balanced cleanup certifies `Safe`; missing error-path cleanup is `Unsafe`:**
   with declared backends, typed member store, per-branch locals, and flat
   release (`cio_mem_free(ch)`) on every error arm, `cio_chunk_open` certifies
   `Safe`; omitting `cio_mem_free(ch)` on a `!backend` error arm is reported
   `Unsafe` (`Leak`).

Paired with:
* `crates/qcore-c-gateway/src/published_result.rs` (gateway rule 126),
* `crates/qcore-c-gateway/src/legacy_retained_by.rs` (retaining/published hook),
* `proof/QCore/PublishedResult.lean` (rule 126 state machine),
* `crates/qcore-c-gateway/tests/o00_chunk_backend_constructors.rs`
  (LLP64-safe conformance integration tests).
-/

namespace QCore.O00ChunkBackendConstructors

/-! ## 1. Four-value verdict lattice (§L21.2) -/

/-- Four-value analysis verdict ordered `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def verdictRank : Verdict → Nat
  | .safe    => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Lattice join of two verdicts (`Safe < Pending < Unknown < Unsafe`). -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

theorem joinVerdict_unknown_never_safe (b : Verdict) :
    joinVerdict .unknown b ≠ .safe := by
  cases b <;> decide

theorem joinVerdict_right_unknown_never_safe (a : Verdict) :
    joinVerdict a .unknown ≠ .safe := by
  cases a <;> decide

theorem joinVerdict_unsafe_dominates_left (b : Verdict) :
    joinVerdict .unsafe_ b = .unsafe_ := by
  cases b <;> decide

theorem joinVerdict_unsafe_dominates_right (a : Verdict) :
    joinVerdict a .unsafe_ = .unsafe_ := by
  cases a <;> decide

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

/-! ## 2. Backend constructor standing, member store, dispatch shape, and cleanup -/

/-- Contract standing of a backend constructor (`cio_file_open` / `cio_memfs_open`). -/
inductive BackendStanding where
  /-- No contract in force in the active provider/contract environment. -/
  | undeclared
  /-- Contract carries `resource_result_published` and rule 126 refuses the caller. -/
  | refusedPublishedResult
  /-- Plain `resource_return_owned(nullable)` contract in force. -/
  | declaredPlain
  /-- `resource_result_published` contract in force and admitted by rule 126. -/
  | declaredPublishedAdmitted
  deriving DecidableEq, Repr

/-- Type of the `cio_chunk.backend` destination member. -/
inductive MemberStoreKind where
  /-- Typed pointer member (`struct cio_backend *backend`). -/
  | typedPointer
  /-- Opaque `void *backend` member (refused as indirect memory access). -/
  | voidPointer
  deriving DecidableEq, Repr

/-- How `cio_chunk_open` binds the backend constructor results across arms. -/
inductive DispatchShape where
  /-- Each backend arm binds its own local and handles error/return locally. -/
  | perBranchLocal
  /-- Two distinct backend constructors assign one shared `backend` local (R15). -/
  | sharedMultiConstructorLocal
  deriving DecidableEq, Repr

/-- Error-path custody behavior when a backend constructor returns `NULL`. -/
inductive ErrorPathCustody where
  /-- Flat-releases `ch` (`cio_mem_free(ch)`) on `NULL`, stores `ch->backend = b` on live. -/
  | balancedCleanup
  /-- Omits `cio_mem_free(ch)` on a `NULL` error arm, leaking owned `ch`. -/
  | missingCleanupLeak
  /-- Reads `ch->backend` or calls a closer on `ch` after a `NULL` result. -/
  | postNullMemberReadOrClose
  deriving DecidableEq, Repr

/-- Configuration of a `cio_chunk_open` multi-backend dispatch site. -/
structure DispatchSite where
  fileBackend  : BackendStanding
  memfsBackend : BackendStanding
  memberStore  : MemberStoreKind
  dispatch     : DispatchShape
  errorPath    : ErrorPathCustody
  deriving DecidableEq, Repr

/-! ## 3. Fail-closed evaluation semantics -/

/-- Whether a backend constructor standing is admitted by contract/rule checks. -/
def backendAdmitted : BackendStanding → Bool
  | .undeclared                => false
  | .refusedPublishedResult    => false
  | .declaredPlain             => true
  | .declaredPublishedAdmitted => true

/-- Per-backend call verdict before custody join. -/
def evalBackendStanding (s : BackendStanding) : Verdict :=
  if backendAdmitted s then .safe else .unknown

/-- Member store admission verdict (`void *` fails closed to `Unknown`). -/
def evalMemberStore : MemberStoreKind → Verdict
  | .typedPointer => .safe
  | .voidPointer  => .unknown

/-- Multi-constructor join verdict (shared local fails closed to `Unknown`). -/
def evalDispatchShape : DispatchShape → Verdict
  | .perBranchLocal              => .safe
  | .sharedMultiConstructorLocal => .unknown

/-- Error-path custody verdict: balanced is `Safe`, missing cleanup is `Unsafe`,
    and post-NULL member read/close under published-result discipline is `Unknown`. -/
def evalErrorPath (fileS : BackendStanding) : ErrorPathCustody → Verdict
  | .balancedCleanup           => .safe
  | .missingCleanupLeak        =>
      match fileS with
      | .declaredPublishedAdmitted | .refusedPublishedResult => .unknown
      | .undeclared | .declaredPlain => .unsafe_
  | .postNullMemberReadOrClose => .unknown

/-- Whole-function verdict for `cio_chunk_open` dispatch, formed by lattice join. -/
def evalChunkOpenDispatch (site : DispatchSite) : Verdict :=
  let vFile   := evalBackendStanding site.fileBackend
  let vMemfs  := evalBackendStanding site.memfsBackend
  let vMember := evalMemberStore site.memberStore
  let vShape  := evalDispatchShape site.dispatch
  let vError  := evalErrorPath site.fileBackend site.errorPath
  joinVerdict
    (joinVerdict (joinVerdict vFile vMemfs) (joinVerdict vMember vShape))
    vError

/-! ## 4. Fail-closed and conformance theorems -/

theorem undeclared_file_backend_never_safe
    (memfs : BackendStanding) (m : MemberStoreKind)
    (d : DispatchShape) (e : ErrorPathCustody) :
    evalChunkOpenDispatch ⟨.undeclared, memfs, m, d, e⟩ ≠ .safe := by
  cases memfs <;> cases m <;> cases d <;> cases e <;> decide

theorem undeclared_memfs_backend_never_safe
    (file : BackendStanding) (m : MemberStoreKind)
    (d : DispatchShape) (e : ErrorPathCustody) :
    evalChunkOpenDispatch ⟨file, .undeclared, m, d, e⟩ ≠ .safe := by
  cases file <;> cases m <;> cases d <;> cases e <;> decide

theorem refused_published_result_never_safe
    (memfs : BackendStanding) (m : MemberStoreKind)
    (d : DispatchShape) (e : ErrorPathCustody) :
    evalChunkOpenDispatch ⟨.refusedPublishedResult, memfs, m, d, e⟩ ≠ .safe := by
  cases memfs <;> cases m <;> cases d <;> cases e <;> decide

theorem void_member_store_never_safe
    (file memfs : BackendStanding) (d : DispatchShape) (e : ErrorPathCustody) :
    evalChunkOpenDispatch ⟨file, memfs, .voidPointer, d, e⟩ ≠ .safe := by
  cases file <;> cases memfs <;> cases d <;> cases e <;> decide

theorem shared_multi_constructor_local_never_safe
    (file memfs : BackendStanding) (m : MemberStoreKind) (e : ErrorPathCustody) :
    evalChunkOpenDispatch ⟨file, memfs, m, .sharedMultiConstructorLocal, e⟩ ≠ .safe := by
  cases file <;> cases memfs <;> cases m <;> cases e <;> decide

theorem post_null_member_read_or_close_never_safe
    (file memfs : BackendStanding) (m : MemberStoreKind) (d : DispatchShape) :
    evalChunkOpenDispatch ⟨file, memfs, m, d, .postNullMemberReadOrClose⟩ ≠ .safe := by
  cases file <;> cases memfs <;> cases m <;> cases d <;> decide

theorem declared_plain_backends_balanced_cleanup_certifies_safe :
    evalChunkOpenDispatch
      ⟨.declaredPlain, .declaredPlain, .typedPointer, .perBranchLocal, .balancedCleanup⟩ =
      .safe := by
  decide

theorem declared_published_file_backend_balanced_cleanup_certifies_safe :
    evalChunkOpenDispatch
      ⟨.declaredPublishedAdmitted, .declaredPlain, .typedPointer, .perBranchLocal,
       .balancedCleanup⟩ = .safe := by
  decide

theorem declared_backends_missing_cleanup_is_unsafe :
    evalChunkOpenDispatch
      ⟨.declaredPlain, .declaredPlain, .typedPointer, .perBranchLocal, .missingCleanupLeak⟩ =
      .unsafe_ := by
  decide

theorem published_result_missing_cleanup_stays_unknown :
    evalChunkOpenDispatch
      ⟨.declaredPublishedAdmitted, .declaredPlain, .typedPointer, .perBranchLocal,
       .missingCleanupLeak⟩ = .unknown := by
  decide

/-- Soundness summary: `Safe` requires both backends admitted, typed member
    store, per-branch locals, and balanced error-path cleanup. -/
theorem safe_implies_all_obligations_discharged (site : DispatchSite)
    (h : evalChunkOpenDispatch site = .safe) :
    backendAdmitted site.fileBackend = true ∧
    backendAdmitted site.memfsBackend = true ∧
    site.memberStore = .typedPointer ∧
    site.dispatch = .perBranchLocal ∧
    site.errorPath = .balancedCleanup := by
  rcases site with ⟨f, m, s, d, e⟩
  cases f <;> cases m <;> cases s <;> cases d <;> cases e <;> simp_all [evalChunkOpenDispatch,
    evalBackendStanding, backendAdmitted, evalMemberStore, evalDispatchShape, evalErrorPath,
    joinVerdict, verdictRank]

end QCore.O00ChunkBackendConstructors
