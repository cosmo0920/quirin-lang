/-
  QCore.PlatformSymbolAlias — Platform-Aware Extern Function Symbol Alias Soundness

  Models `[[quant [not] #platform NT|Windows|Linux|Darwin|FreeBSD|LP64|LLP64]]
  alias extern fn NAME = TARGET;` elaboration in contract modules (64-bit
  targets only; 32-bit x86/ILP32 is out of scope).

  Proves:
  1. Self-aliases, name collisions, and dangling targets are refused (fail-closed).
  2. An elaborated alias preserves the target's exact ABI signature and custody contract.
  3. The declared-ABI gate (gateway constraint 8) remains fail-closed on every
     elaborated alias: any mismatch between the translation unit's C prototype
     and the target's ABI signature withdraws the contract.
  4. An empty platform list applies on every platform; a negated platform scope
     (`quant not #platform ...`) excludes every listed tag and admits unlisted tags;
     `LP64` and `LLP64` are disjoint data-model widths.
-/

namespace QCore.PlatformSymbolAlias

/-- Closed set of 64-bit OS and data-model platform tags for `[[quant [not] #platform ...]]`. -/
inductive Platform where
  | linux
  | darwin
  | nt
  | freebsd
  | lp64
  | llp64
  deriving DecidableEq, Repr

/-- Data-model width tied to each 64-bit platform tag:
    `Linux | Darwin | FreeBSD` -> `LP64`, `NT` -> `LLP64`. -/
def dataModelOf (p : Platform) : Platform :=
  match p with
  | Platform.linux | Platform.darwin | Platform.freebsd | Platform.lp64 => Platform.lp64
  | Platform.nt | Platform.llp64 => Platform.llp64

/-- Polarity-aware platform scope (`[[quant #platform ...]]` vs
    `[[quant not #platform ...]]`). -/
structure PlatformScope where
  negated : Bool
  tags : List Platform
  deriving DecidableEq, Repr

/-- Whether a platform scope applies on platform/width tag `p`.
    An empty tag list denotes platform-independent (all platforms). -/
def platformApplies (scope : PlatformScope) (p : Platform) : Bool :=
  if scope.tags.isEmpty then
    true
  else if scope.negated then
    !scope.tags.contains p
  else
    scope.tags.contains p

/-- Minimal representation of an elaborated `extern fn` contract entry. -/
structure ContractEntry where
  name : String
  abiSig : Nat
  custodyHash : Nat
  scope : PlatformScope
  aliasOf : Option String
  deriving DecidableEq, Repr

/-- One `alias extern fn NAME = TARGET;` declaration with platform scope. -/
structure ExternFnAlias where
  name : String
  target : String
  scope : PlatformScope
  deriving DecidableEq, Repr

/-- Lookup a non-alias `extern fn` target by name in a module's declarations. -/
def findTarget (decls : List ContractEntry) (target : String) : Option ContractEntry :=
  decls.find? (fun d => d.name == target && d.aliasOf.isNone)

/-- Whether any declaration in `decls` already uses `name`. -/
def hasName (decls : List ContractEntry) (name : String) : Bool :=
  decls.any (fun d => d.name == name)

/-- Fail-closed elaboration of one `alias extern fn` declaration. -/
def elaborateAlias (decls : List ContractEntry) (a : ExternFnAlias) : Option ContractEntry :=
  if a.name == a.target then
    none
  else if hasName decls a.name then
    none
  else
    match findTarget decls a.target with
    | none => none
    | some t =>
      some {
        name := a.name
        abiSig := t.abiSig
        custodyHash := t.custodyHash
        scope := a.scope
        aliasOf := some a.target
      }

/-- Gateway constraint 8 (declared-ABI gate): a contract entry is admitted at a
    call site only when the translation unit's declared C prototype matches its
    ABI signature. -/
def abiGateAdmits (entry : ContractEntry) (tuAbi : Nat) : Bool :=
  entry.abiSig == tuAbi

/-- Theorem 1: A self-alias is always refused. -/
theorem self_alias_refused (decls : List ContractEntry) (a : ExternFnAlias)
    (h : a.name = a.target) :
    elaborateAlias decls a = none := by
  simp [elaborateAlias, h]

/-- Theorem 2: An alias colliding with an existing declaration name is refused. -/
theorem collision_refused (decls : List ContractEntry) (a : ExternFnAlias)
    (h : hasName decls a.name = true) :
    elaborateAlias decls a = none := by
  unfold elaborateAlias
  by_cases hself : (a.name == a.target) = true
  · simp [hself]
  · simp [hself, h]

/-- Theorem 3: An alias targeting an unknown (or non-canonical) extern fn is refused. -/
theorem dangling_target_refused (decls : List ContractEntry) (a : ExternFnAlias)
    (h : findTarget decls a.target = none) :
    elaborateAlias decls a = none := by
  unfold elaborateAlias
  by_cases hself : (a.name == a.target) = true
  · simp [hself]
  · by_cases hcol : hasName decls a.name = true
    · simp [hself, hcol]
    · simp [hself, hcol, h]

/-- Theorem 4: Every elaborated alias preserves the target's exact ABI signature
    and custody contract hash. -/
theorem elaborated_preserves_abi_and_custody
    (decls : List ContractEntry) (a : ExternFnAlias) (t e : ContractEntry)
    (ht : findTarget decls a.target = some t)
    (he : elaborateAlias decls a = some e) :
    e.abiSig = t.abiSig ∧ e.custodyHash = t.custodyHash := by
  unfold elaborateAlias at he
  by_cases hself : (a.name == a.target) = true
  · simp [hself] at he
  · by_cases hcol : hasName decls a.name = true
    · simp [hself, hcol] at he
    · simp [hself, hcol, ht] at he
      cases he
      exact ⟨rfl, rfl⟩

/-- Theorem 5: The declared-ABI gate stays fail-closed on elaborated aliases:
    any mismatch between the TU's prototype and the target's ABI withdraws the
    contract. -/
theorem abi_gate_fail_closed
    (decls : List ContractEntry) (a : ExternFnAlias) (t e : ContractEntry) (tuAbi : Nat)
    (ht : findTarget decls a.target = some t)
    (he : elaborateAlias decls a = some e)
    (hmismatch : t.abiSig ≠ tuAbi) :
    abiGateAdmits e tuAbi = false := by
  have ⟨habi, _⟩ := elaborated_preserves_abi_and_custody decls a t e ht he
  simp [abiGateAdmits, habi, hmismatch]

/-- Theorem 6: An empty platform tag list applies on every platform. -/
theorem empty_platform_applies_all (neg : Bool) (p : Platform) :
    platformApplies { negated := neg, tags := [] } p = true := by
  simp [platformApplies]

/-- Theorem 7: A negated platform scope (`quant not #platform ...`) excludes
    every listed tag. -/
theorem negated_excludes_listed (tags : List Platform) (p : Platform)
    (hne : tags.isEmpty = false) (hmem : tags.contains p = true) :
    platformApplies { negated := true, tags := tags } p = false := by
  unfold platformApplies
  simp only [hne, hmem]
  rfl

/-- Theorem 8: A negated platform scope admits any unlisted tag. -/
theorem negated_admits_unlisted (tags : List Platform) (p : Platform)
    (hne : tags.isEmpty = false) (hmem : tags.contains p = false) :
    platformApplies { negated := true, tags := tags } p = true := by
  unfold platformApplies
  simp only [hne, hmem]
  rfl

/-- Theorem 9: `LP64` and `LLP64` are disjoint data-model widths. -/
theorem lp64_excludes_llp64 :
    platformApplies { negated := false, tags := [Platform.lp64] } Platform.llp64 = false := by
  rfl

/-- Theorem 10: 64-bit Unix OS tags (`Linux`, `Darwin`, `FreeBSD`) map to `LP64`
    and `NT` maps to `LLP64`. -/
theorem os_data_model_partition :
    dataModelOf Platform.linux = Platform.lp64 ∧
    dataModelOf Platform.darwin = Platform.lp64 ∧
    dataModelOf Platform.freebsd = Platform.lp64 ∧
    dataModelOf Platform.nt = Platform.llp64 := by
  exact ⟨rfl, rfl, rfl, rfl⟩

end QCore.PlatformSymbolAlias
