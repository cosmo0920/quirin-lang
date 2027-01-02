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
# Fail-closed compiler builtins provider boundary (`RSCM-COMPILER-BUILTINS-PROVIDER`)

Formalizes the fail-closed conformance boundary for card
**RSCM-COMPILER-BUILTINS-PROVIDER**: compiler builtins (such as
`__builtin_alloca`, `__builtin_object_size`, `__builtin_unreachable`,
`__builtin_trap`, `__builtin_return_address`, atomic builtins, and `va_list`
builtins) have no owning provider crate for general resource custody, whereas
explicitly modeled pure builtins (`__builtin_expect` bound from
`quirin-provider-shared/contracts/language/value_identity_builtins.qv`, and
explicitly contracted pure scalar builtins such as `__builtin_bswap32`) are
custody-neutral when their premises hold.

This module models:
1. **Four-value verdict lattice (`§L21.2`)**: `Safe < Pending < Unknown < Unsafe`
   with monotone join (`joinStatus`).
2. **Compiler builtin classification & provider standing (`BuiltinClass`,
   `ProviderStanding`, `CustodyContext`, `classifyBuiltin`)**:
   - Unmodeled / non-provider builtins (`__builtin_return_address`,
     `__builtin_alloca`, `__builtin_object_size`, uncontracted
     `__builtin_unreachable` / `__builtin_trap`, and any unknown `__builtin_*`)
     have no resource contract and stay fail-closed (`AnalysisStatus.unknown`,
     never `Safe`).
   - Stack-frame allocation (`__builtin_alloca`) passed to heap `q_free`
     (`CustodyContext.framePtrToHeapFree`) never certifies `Safe`.
   - Uncontracted `__builtin_unreachable` / `__builtin_trap` after a live
     `q_alloc` without `q_free` (`CustodyContext.liveUnfreed`) stays
     fail-closed (`Unknown`, never `Safe`) and never discharges a live
     allocation.
   - Explicitly modeled pure builtins (`__builtin_expect` with a literal hint,
     and explicitly contracted `__builtin_bswap32`) preserve the surrounding
     custody context: balanced `q_alloc`/`q_free` certifies `Safe`, while a
     missing `q_free` stays `Unsafe` (never `Safe`).
   - A non-literal hint on `__builtin_expect` or a refused provider binding
     stays fail-closed (`Unknown`, never `Safe`).
3. **Tie-in to existing Lean models (`QCore.ValueIdentityBinding`, `QCore.AtomicSourceRoute`)**:
   - Models the value-identity provider binding discipline (empty or refused
     binding admits nothing) and the atomic builtin refusal boundary (legacy
     `__sync_*`, by-pointer, and unlisted atomic builtins are refused).
4. **Full characterization & concrete conformance witness**:
   - `safe_iff_modeled_pure_and_balanced` characterizes every `Safe` verdict.
   - `concrete_rscm_compiler_builtins_provider_witness` checks all negative and
     positive conformance scenarios by `decide`.

Corresponds to:
* `crates/qcore-c-gateway/src/legacy_classify.rs` (uncontracted call refusal)
* `crates/qcore-c-gateway/src/call_exits.rs` (no-return requires explicit contract)
* `crates/qcore-c-gateway/src/value_identity_builtins.rs` & `builtin_expect_root.rs`
* `crates/qcore-c-gateway/src/atomic_source_route.rs`
* `crates/qcore-c-gateway/src/va_list_protocol.rs`
* `crates/qcore-c-gateway/tests/rscm_compiler_builtins_provider.rs`
-/

namespace QCore.RscmCompilerBuiltinsProvider

/-! ## 1. Four-value verdict lattice (`§L21.2`) -/

/-- Mirror of `AnalysisStatus` / `Safe < Pending < Unknown < Unsafe`. -/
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

/-- Monotone join on the four-value verdict lattice. -/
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

theorem joinStatus_non_safe_with_trailing_safe (a : AnalysisStatus) (h : a ≠ .safe) :
    joinStatus a .safe ≠ .safe := by
  rw [joinStatus_safe_right]
  exact h

/-! ## 2. Compiler builtin families, provider standing, and custody context -/

/-- Classification of compiler builtins encountered in C translation units. -/
inductive BuiltinClass where
  /-- Value-identity branch hint (`__builtin_expect`, `__builtin_expect_with_probability`). -/
  | valueIdentity
  /-- Pure scalar computation (`__builtin_bswap32`, `__builtin_bswap64`, ...). -/
  | pureScalar
  /-- Stack frame allocation (`__builtin_alloca`, `__builtin_alloca_with_align`). -/
  | frameAlloc
  /-- Non-returning compiler builtin (`__builtin_unreachable`, `__builtin_trap`). -/
  | noReturnBuiltin
  /-- Compile-time / object-size query (`__builtin_object_size`, `__builtin_constant_p`,
      `__builtin_classify_type`). -/
  | objectQuery
  /-- Variadic argument list builtin (`__builtin_va_start`, `__builtin_va_end`,
      `__builtin_va_copy`, `__builtin_va_arg`). -/
  | vaListBuiltin
  /-- Any other unmodeled compiler builtin (e.g. `__builtin_return_address`). -/
  | unmodeledBuiltin
  deriving DecidableEq, Repr

/-- Classify a builtin name into its compiler-builtin family. -/
def classifyBuiltin (name : String) : BuiltinClass :=
  match name with
  | "__builtin_expect" | "__builtin_expect_with_probability" => .valueIdentity
  | "__builtin_bswap16" | "__builtin_bswap32" | "__builtin_bswap64" => .pureScalar
  | "__builtin_alloca" | "__builtin_alloca_with_align" => .frameAlloc
  | "__builtin_unreachable" | "__builtin_trap" => .noReturnBuiltin
  | "__builtin_object_size" | "__builtin_dynamic_object_size"
  | "__builtin_constant_p" | "__builtin_classify_type" => .objectQuery
  | "__builtin_va_start" | "__builtin_va_end"
  | "__builtin_va_copy" | "__builtin_va_arg" => .vaListBuiltin
  | _ => .unmodeledBuiltin

/-- Provider / contract standing for a compiler builtin call site. -/
inductive ProviderStanding where
  /-- Explicitly modeled as a custody-neutral pure builtin (via provider
      literal-fact binding for value-identity builtins or an explicit resource
      contract for pure scalar builtins). -/
  | modeledPure
  /-- No provider owns this builtin and no resource contract covers it. -/
  | noProvider
  /-- The provider binding was refused (fail-closed, admits nothing). -/
  | refusedBinding
  deriving DecidableEq, Repr

/-- Surrounding resource custody state at the builtin call site. -/
inductive CustodyContext where
  /-- All heap allocations are properly released on every path. -/
  | balanced
  /-- At least one live heap allocation has not been released (`Leak`). -/
  | liveUnfreed
  /-- A stack-frame pointer from `__builtin_alloca` is passed to heap `q_free`. -/
  | framePtrToHeapFree
  deriving DecidableEq, Repr

/-- Whether a builtin class is eligible for pure custody-neutral admission when
backed by `ProviderStanding.modeledPure` and (for `valueIdentity`) a literal
hint operand. -/
def isPureAdmissible (cls : BuiltinClass) (literalHint : Bool) : Bool :=
  match cls with
  | .valueIdentity => literalHint
  | .pureScalar => true
  | .frameAlloc | .noReturnBuiltin | .objectQuery
  | .vaListBuiltin | .unmodeledBuiltin => false

/-- Fail-closed verdict for a compiler builtin call site given its family,
provider standing, whether a value-identity hint is a literal, and the
surrounding custody context. -/
def evalBuiltinSite
    (cls : BuiltinClass)
    (standing : ProviderStanding)
    (literalHint : Bool)
    (custody : CustodyContext) : AnalysisStatus :=
  match standing with
  | .noProvider | .refusedBinding => .unknown
  | .modeledPure =>
    if isPureAdmissible cls literalHint then
      match custody with
      | .balanced => .safe
      | .liveUnfreed => .unsafe_
      | .framePtrToHeapFree => .unknown
    else
      .unknown

/-! ## 3. Fail-closed boundary theorems (negative controls) -/

/-- Any compiler builtin without an owning provider stays `Unknown` (never `Safe`). -/
theorem no_provider_builtin_is_unknown
    (cls : BuiltinClass) (literalHint : Bool) (custody : CustodyContext) :
    evalBuiltinSite cls .noProvider literalHint custody = .unknown ∧
      evalBuiltinSite cls .noProvider literalHint custody ≠ .safe := by
  simp [evalBuiltinSite]

/-- Any compiler builtin under a refused provider binding stays `Unknown` (never `Safe`). -/
theorem refused_binding_builtin_is_unknown
    (cls : BuiltinClass) (literalHint : Bool) (custody : CustodyContext) :
    evalBuiltinSite cls .refusedBinding literalHint custody = .unknown ∧
      evalBuiltinSite cls .refusedBinding literalHint custody ≠ .safe := by
  simp [evalBuiltinSite]

/-- An unmodeled compiler builtin (such as `__builtin_return_address`) never
certifies `Safe` under any provider standing or custody context. -/
theorem unmodeled_builtin_never_safe
    (standing : ProviderStanding) (literalHint : Bool) (custody : CustodyContext) :
    evalBuiltinSite .unmodeledBuiltin standing literalHint custody = .unknown ∧
      evalBuiltinSite .unmodeledBuiltin standing literalHint custody ≠ .safe := by
  cases standing <;> simp [evalBuiltinSite, isPureAdmissible]

/-- Stack-frame `__builtin_alloca` never certifies `Safe`, including when its
result is passed to `q_free`. -/
theorem alloca_passed_to_free_never_safe
    (standing : ProviderStanding) (literalHint : Bool) :
    evalBuiltinSite .frameAlloc standing literalHint .framePtrToHeapFree = .unknown ∧
      evalBuiltinSite .frameAlloc standing literalHint .framePtrToHeapFree ≠ .safe := by
  cases standing <;> simp [evalBuiltinSite, isPureAdmissible]

/-- Uncontracted `__builtin_unreachable` / `__builtin_trap` after a live
`q_alloc` without `q_free` stays `Unknown` (never `Safe`) and never discharges
the live allocation. -/
theorem uncontracted_unreachable_with_live_resource_never_safe
    (standing : ProviderStanding) (literalHint : Bool) :
    evalBuiltinSite .noReturnBuiltin standing literalHint .liveUnfreed = .unknown ∧
      evalBuiltinSite .noReturnBuiltin standing literalHint .liveUnfreed ≠ .safe := by
  cases standing <;> simp [evalBuiltinSite, isPureAdmissible]

/-- `__builtin_expect` with a non-literal hint stays fail-closed (`Unknown`),
matching `builtin_expect_root.rs`. -/
theorem non_literal_expect_hint_never_safe
    (standing : ProviderStanding) (custody : CustodyContext) :
    evalBuiltinSite .valueIdentity standing false custody = .unknown ∧
      evalBuiltinSite .valueIdentity standing false custody ≠ .safe := by
  cases standing <;> simp [evalBuiltinSite, isPureAdmissible]

/-- Passing a frame-allocated pointer to heap `q_free` never certifies `Safe`,
even in the presence of a modeled pure builtin. -/
theorem frame_ptr_to_heap_free_never_safe
    (cls : BuiltinClass) (standing : ProviderStanding) (literalHint : Bool) :
    evalBuiltinSite cls standing literalHint .framePtrToHeapFree ≠ .safe := by
  cases standing <;> cases cls <;> cases literalHint <;> simp [evalBuiltinSite, isPureAdmissible]

/-! ## 4. Positive controls and full characterization -/

/-- Positive control: modeled `__builtin_expect` with a literal hint guarding
balanced `q_alloc`/`q_free` certifies `Safe`. -/
theorem modeled_expect_balanced_certifies_safe :
    evalBuiltinSite (classifyBuiltin "__builtin_expect") .modeledPure true .balanced = .safe := rfl

/-- Positive control: explicitly modeled pure `__builtin_bswap32` alongside
balanced `q_alloc`/`q_free` certifies `Safe`. -/
theorem modeled_bswap32_balanced_certifies_safe :
    evalBuiltinSite (classifyBuiltin "__builtin_bswap32") .modeledPure false .balanced = .safe := rfl

/-- Soundness control: modeled pure builtins (`__builtin_expect`,
`__builtin_bswap32`) never hide a missing `q_free`; an unfreed allocation stays
`Unsafe`. -/
theorem modeled_pure_builtin_preserves_leak_as_unsafe
    (cls : BuiltinClass) (literalHint : Bool)
    (hPure : isPureAdmissible cls literalHint = true) :
    evalBuiltinSite cls .modeledPure literalHint .liveUnfreed = .unsafe_ ∧
      evalBuiltinSite cls .modeledPure literalHint .liveUnfreed ≠ .safe := by
  simp [evalBuiltinSite, hPure]

/-- Exact characterization: a builtin site certifies `Safe` if and only if it
has `ProviderStanding.modeledPure`, is an admissible pure builtin (`valueIdentity`
with a literal hint or `pureScalar`), and has a balanced custody context. -/
theorem safe_iff_modeled_pure_and_balanced
    (cls : BuiltinClass) (standing : ProviderStanding)
    (literalHint : Bool) (custody : CustodyContext) :
    evalBuiltinSite cls standing literalHint custody = .safe ↔
      standing = .modeledPure ∧
      isPureAdmissible cls literalHint = true ∧
      custody = .balanced := by
  cases standing <;> cases cls <;> cases literalHint <;> cases custody <;>
    simp [evalBuiltinSite, isPureAdmissible]

/-! ## 5. Provider binding and atomic builtin refusal boundary -/

/-- Minimal model of a value-identity provider binding table
(`QCore.ValueIdentityBinding`): an empty or malformed table refuses fail-closed
and admits no callee. -/
def bindValueIdentity (decls : List (String × Nat × Nat)) : Option (List (String × Nat × Nat)) :=
  if decls.isEmpty then none
  else if decls.all (fun (_, argIdx, arity) => argIdx < arity) then some decls
  else none

/-- An empty value-identity provider binding refuses (admits nothing). -/
theorem empty_value_identity_binding_refuses :
    bindValueIdentity [] = none := rfl

/-- Atomic builtin form classes relevant to provider refusal
(`QCore.AtomicSourceRoute`): legacy `__sync_*` and by-pointer forms are refused. -/
inductive AtomicBuiltinClass where
  | c11OrGnuScalar
  | byPointer
  | legacySync
  | unlisted
  deriving DecidableEq, Repr

/-- Classify an atomic builtin name (`QCore.AtomicSourceRoute.formTable` boundary). -/
def classifyAtomicBuiltin (name : String) : AtomicBuiltinClass :=
  match name with
  | "__c11_atomic_load" | "__atomic_load_n"
  | "__c11_atomic_store" | "__atomic_store_n" => .c11OrGnuScalar
  | "__atomic_load" | "__atomic_store" | "__atomic_exchange" => .byPointer
  | "__sync_synchronize" | "__sync_fetch_and_add"
  | "__sync_bool_compare_and_swap" => .legacySync
  | _ => .unlisted

/-- Legacy `__sync_*`, by-pointer, and unlisted atomic builtins are refused
(`≠ .c11OrGnuScalar`). -/
theorem legacy_sync_atomic_is_refused_class :
    classifyAtomicBuiltin "__sync_synchronize" = .legacySync ∧
      classifyAtomicBuiltin "__sync_fetch_and_add" = .legacySync ∧
      classifyAtomicBuiltin "__atomic_load" = .byPointer ∧
      classifyAtomicBuiltin "__atomic_unknown_op" = .unlisted := by
  decide

/-! ## 6. Concrete conformance witness -/

theorem concrete_rscm_compiler_builtins_provider_witness :
    evalBuiltinSite (classifyBuiltin "__builtin_alloca") .noProvider false .framePtrToHeapFree = .unknown ∧
      evalBuiltinSite (classifyBuiltin "__builtin_unreachable") .noProvider false .liveUnfreed = .unknown ∧
      evalBuiltinSite (classifyBuiltin "__builtin_trap") .noProvider false .liveUnfreed = .unknown ∧
      evalBuiltinSite (classifyBuiltin "__builtin_return_address") .noProvider false .balanced = .unknown ∧
      evalBuiltinSite (classifyBuiltin "__builtin_object_size") .noProvider false .balanced = .unknown ∧
      evalBuiltinSite (classifyBuiltin "__builtin_bswap32") .noProvider false .balanced = .unknown ∧
      evalBuiltinSite (classifyBuiltin "__builtin_expect") .modeledPure false .balanced = .unknown ∧
      evalBuiltinSite (classifyBuiltin "__builtin_expect") .modeledPure true .balanced = .safe ∧
      evalBuiltinSite (classifyBuiltin "__builtin_bswap32") .modeledPure false .balanced = .safe ∧
      evalBuiltinSite (classifyBuiltin "__builtin_expect") .modeledPure true .liveUnfreed = .unsafe_ := by
  decide

end QCore.RscmCompilerBuiltinsProvider
