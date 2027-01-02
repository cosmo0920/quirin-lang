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
# Card `TYPEDEF-ANONYMOUS-AGGREGATE-UNREACHED`: fail-closed treatment of anonymous aggregate typedefs

Formalizes the fail-closed gateway semantics for anonymous aggregate typedefs
(`typedef struct { ... } anon_t;`, `typedef union { ... } anon_u_t;`,
multi-declarator and disagreeing definitions) versus tagged struct typedefs
(`typedef struct foo_s { ... } foo_t;`).

## Background (from `BASE-TYPE-READER-CENSUS`, wave 37)

The tag-resolving reader (`W44-CHAIN-TYPEDEF-ROOT`) resolves
`TypedefTarget::Aggregate("struct TAG")` to `DeclaredType::Record(TAG)`.
In the wave-37 census of `TypedefDefinesAggregate` (3,220 leaves):

* 158 leaves (4.9%) carry the head `struct` with **no tag**
  (`typedef struct { ... } t;`), so no tag-resolving reader change can reach
  them without introducing a synthetic tag identity that W4 derivation,
  W4 validation, and certificate rechecking must all reproduce.
* 33 leaves (1.0%) carry `union`, which must stay `Opaque` by construction
  because a union member may overlap a pointer.
* 4 leaves (0.1%) carry `enum`.

Under hard invariant 1 (fail-closed):

1. **Never fail open to scalar.** Neither an anonymous `struct` typedef nor an
   anonymous `union` typedef is ever admitted as a builtin scalar
   (`typed_access_path::is_scalar` uses a positive builtin whitelist).
2. **Tag-resolving reader boundary.** A tag-resolving reader resolves ONLY
   `typedef struct TAG { ... } t;` to `DeclaredType::Record(TAG)`; anonymous
   structs, tagged/untagged unions, defining enums, multi-declarator anonymous
   structs, and disagreeing redeclarations all resolve to `DeclaredType::Opaque`.
3. **View-pointee cast boundary (`typedef_view_pointee.rs`).** Casting `void *`
   to `(T *)` at a borrowed call actual admits `T` ONLY when `T` resolves to a
   builtin scalar or a `struct TAG` with a declared `RecordDecl` tag in the
   unit. An anonymous `typedef struct { ... } anon_t;` or
   `typedef union { ... } anon_u_t;` has no declared tag and stays `Unknown`.
4. **Aggregate-value copy & by-value result boundary (`aggregate_value.rs`,
   `legacy_declared_abi.rs`).** Copying or returning by value a pointer-bearing
   anonymous struct or union stays fail-closed `Unknown`.
5. **Tagged struct positive control & custody leak preservation.** A tagged
   `typedef struct foo_s { int x; } foo_t;` with clean custody certifies `Safe`
   (including scalar field access and `(foo_t *)` borrowed view casts), while a
   leaked owned allocation is reported `Unsafe` (`Leak`).

Paired with:
* `crates/qcore-c-gateway/src/typed_field_access.rs` (tag-resolving reader,
  `TypedefTarget`, `DeclaredType`),
* `crates/qcore-c-gateway/src/typed_access_path.rs` (`is_scalar` positive
  builtin whitelist, `is_custody_free_record`),
* `crates/qcore-c-gateway/src/typedef_view_pointee.rs` (`ViewPointees` requiring
  declared `struct` tags),
* `crates/qcore-c-gateway/src/aggregate_value.rs` and `legacy_declared_abi.rs`
  (custody-free copy and by-value result checks),
* `crates/qcore-c-gateway/tests/typedef_anonymous_aggregate_unreached.rs`
  (LLP64-safe integration test).
-/

namespace QCore.TypedefAnonymousAggregateUnreached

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

/-! ## 2. Aggregate typedef heads and the tag-resolving reader -/

/-- Classification of a defining aggregate `typedef` head in a translation unit. -/
inductive TypedefAggregateHead where
  /-- `typedef struct TAG { ... } t;` (named struct tag). -/
  | taggedStruct (tag : String)
  /-- `typedef struct { ... } t;` (anonymous struct — 158 leaves / 4.9% of
      `TypedefDefinesAggregate`). -/
  | anonymousStruct
  /-- `typedef union TAG { ... } t;` (named union — must stay `Opaque`). -/
  | taggedUnion (tag : String)
  /-- `typedef union { ... } t;` (anonymous union — 33 leaves; must stay `Opaque`). -/
  | anonymousUnion
  /-- `typedef enum TAG { ... } t;` (defining named enum). -/
  | taggedEnum (tag : String)
  /-- `typedef enum { ... } t;` (defining anonymous enum — 4 leaves). -/
  | anonymousEnum
  /-- Multi-declarator anonymous struct (`typedef struct { ... } a, *b;`). -/
  | multiDeclaratorAnonymousStruct
  /-- Conflicting / disagreeing typedef redeclarations in the unit. -/
  | disagreeingRedeclaration
  deriving DecidableEq, Repr

/-- Declared type classification produced by the tag-resolving reader
    (mirrors `typed_field_access::DeclaredType`). -/
inductive DeclaredType where
  | scalar
  | record (tag : String)
  | opaque
  deriving DecidableEq, Repr

/-- Pure tag-resolving reader (`W44-CHAIN-TYPEDEF-ROOT` Rank 1): resolves ONLY
    `taggedStruct tag` to `DeclaredType.record tag`; every anonymous aggregate,
    union, defining enum, multi-declarator form, and disagreeing redeclaration
    stays `DeclaredType.opaque`. -/
def resolveTagOnly : TypedefAggregateHead → DeclaredType
  | .taggedStruct tag               => .record tag
  | .anonymousStruct                => .opaque
  | .taggedUnion _                  => .opaque
  | .anonymousUnion                 => .opaque
  | .taggedEnum _                   => .opaque
  | .anonymousEnum                  => .opaque
  | .multiDeclaratorAnonymousStruct => .opaque
  | .disagreeingRedeclaration       => .opaque

theorem resolveTagOnly_never_scalar (h : TypedefAggregateHead) :
    resolveTagOnly h ≠ .scalar := by
  cases h <;> simp [resolveTagOnly]

theorem anonymousStruct_unreached_by_tag_reader :
    resolveTagOnly .anonymousStruct = .opaque := rfl

theorem anonymousUnion_always_opaque :
    resolveTagOnly .anonymousUnion = .opaque := rfl

theorem taggedUnion_always_opaque (tag : String) :
    resolveTagOnly (.taggedUnion tag) = .opaque := rfl

theorem multiDeclaratorAnonymousStruct_always_opaque :
    resolveTagOnly .multiDeclaratorAnonymousStruct = .opaque := rfl

theorem disagreeingRedeclaration_always_opaque :
    resolveTagOnly .disagreeingRedeclaration = .opaque := rfl

theorem taggedStruct_resolves_to_record (tag : String) :
    resolveTagOnly (.taggedStruct tag) = .record tag := rfl

theorem resolveTagOnly_record_iff_taggedStruct (h : TypedefAggregateHead) (tag : String) :
    resolveTagOnly h = .record tag ↔ h = .taggedStruct tag := by
  cases h <;> simp [resolveTagOnly]

/-! ## 3. Positive scalar whitelist (`typed_access_path::is_scalar`) -/

/-- Type spelling category seen on a Clang AST node. -/
inductive AstTypeSpelling where
  /-- Builtin arithmetic scalar (`int`, `unsigned char`, `double`, ...). -/
  | builtinScalar
  /-- Typedef resolving to an anonymous `struct` or `union` (Clang may leave
      the typedef alias name unexpanded in `desugaredQualType`). -/
  | anonymousAggregateTypedef (head : TypedefAggregateHead)
  /-- Tagged `struct TAG` or `union TAG`. -/
  | taggedAggregate (isUnion : Bool) (tag : String)
  /-- Missing or opaque spelling. -/
  | missingOrOpaque
  deriving DecidableEq, Repr

/-- Positive builtin scalar predicate (`typed_access_path::is_scalar`). -/
def isBuiltinScalar : AstTypeSpelling → Bool
  | .builtinScalar => true
  | _              => false

theorem anonymousAggregate_never_scalar (h : TypedefAggregateHead) :
    isBuiltinScalar (.anonymousAggregateTypedef h) = false := rfl

theorem taggedAggregate_never_scalar (isUnion : Bool) (tag : String) :
    isBuiltinScalar (.taggedAggregate isUnion tag) = false := rfl

/-! ## 4. View-pointee resolution (`typedef_view_pointee::ViewPointees`) -/

/-- Whether a `void *` -> `(T *)` view cast at a borrowed call actual is
    admitted by `ViewPointees`. Requires either a builtin scalar or a tagged
    `struct TAG` whose `RecordDecl` tag is declared in the translation unit
    (`hasDeclaredTag = true`), with no hidden `volatile`/`_Atomic`. -/
def viewPointeeAdmitted (h : TypedefAggregateHead) (hasDeclaredTag : Bool)
    (hiddenVolatileOrAtomic : Bool) : Bool :=
  if hiddenVolatileOrAtomic then
    false
  else
    match h with
    | .taggedStruct _ => hasDeclaredTag
    | _               => false

theorem anonymousStruct_view_pointee_refused (hasTag : Bool) (vol : Bool) :
    viewPointeeAdmitted .anonymousStruct hasTag vol = false := by
  cases vol <;> rfl

theorem anonymousUnion_view_pointee_refused (hasTag : Bool) (vol : Bool) :
    viewPointeeAdmitted .anonymousUnion hasTag vol = false := by
  cases vol <;> rfl

theorem taggedUnion_view_pointee_refused (tag : String) (hasTag : Bool) (vol : Bool) :
    viewPointeeAdmitted (.taggedUnion tag) hasTag vol = false := by
  cases vol <;> rfl

theorem taggedStruct_declared_view_pointee_admitted (tag : String) :
    viewPointeeAdmitted (.taggedStruct tag) true false = true := rfl

theorem taggedStruct_volatile_view_pointee_refused (tag : String) (hasTag : Bool) :
    viewPointeeAdmitted (.taggedStruct tag) hasTag true = false := rfl

/-! ## 5. Aggregate-value copy, by-value result, and custody composition -/

/-- Transitive member custody class of a record (`aggregate_value::TypeClass`). -/
inductive MemberCustodyClass where
  /-- Every member is transitively a builtin scalar or enum (no pointer members). -/
  | custodyFree
  /-- Contains at least one pointer member (cannot be copied or returned by value). -/
  | containsPointer
  /-- Incomplete, ambiguous, union-overlapping-pointer, or unread. -/
  | unreadOrUnionPointer
  deriving DecidableEq, Repr

/-- Operation performed using a typedef aggregate in a function body. -/
inductive AggregateOp where
  /-- Tagged-struct scalar member read/write (`f->x = 42;`). -/
  | scalarMemberAccess
  /-- Borrowed call-actual view cast (`observe_ptr((T *)data)`). -/
  | borrowedViewCast (hasDeclaredTag : Bool) (hiddenVolatileOrAtomic : Bool)
  /-- Whole-record copy (`h->value = h->value;`). -/
  | aggregateValueCopy (custodyClass : MemberCustodyClass)
  /-- By-value return from a callee (`T r = make_t();`). -/
  | byValueCalleeReturn (custodyClass : MemberCustodyClass) (calleeContracted : Bool)
  /-- Member release through an aggregate pointer (`release_handle(u->p);`). -/
  | memberPointerRelease
  deriving DecidableEq, Repr

/-- Custody status of the surrounding function body. -/
inductive CustodyStatus where
  | clean
  | leaked
  deriving DecidableEq, Repr

def custodyVerdict : CustodyStatus → Verdict
  | .clean  => .safe
  | .leaked => .unsafe_

/-- Operation-level verdict before joining with surrounding custody obligations. -/
def opVerdict (h : TypedefAggregateHead) : AggregateOp → Verdict
  | .scalarMemberAccess =>
      match resolveTagOnly h with
      | .record _ => .safe
      | _         => .unknown
  | .borrowedViewCast hasTag vol =>
      if viewPointeeAdmitted h hasTag vol then .safe else .unknown
  | .aggregateValueCopy cls =>
      match h, cls with
      | .taggedStruct _, .custodyFree => .safe
      | .anonymousStruct, .custodyFree => .safe
      | _, _ => .unknown
  | .byValueCalleeReturn cls contracted =>
      match h, cls, contracted with
      | .taggedStruct _, .custodyFree, true => .safe
      | .anonymousStruct, .custodyFree, true => .safe
      | _, _, _ => .unknown
  | .memberPointerRelease =>
      match resolveTagOnly h with
      | .record _ => .safe
      | _         => .unknown

/-- Combined function verdict for an aggregate operation and surrounding custody. -/
def analyzeAggregateFunction (h : TypedefAggregateHead) (op : AggregateOp)
    (custody : CustodyStatus) : Verdict :=
  joinVerdict (opVerdict h op) (custodyVerdict custody)

theorem anonymousStruct_borrowed_view_stays_unknown
    (hasTag : Bool) (vol : Bool) :
    analyzeAggregateFunction .anonymousStruct (.borrowedViewCast hasTag vol) .clean = .unknown := by
  cases vol <;> rfl

theorem anonymousStruct_pointer_copy_stays_unknown :
    analyzeAggregateFunction .anonymousStruct (.aggregateValueCopy .containsPointer) .clean = .unknown :=
  rfl

theorem anonymousStruct_pointer_by_value_return_stays_unknown (contracted : Bool) :
    analyzeAggregateFunction .anonymousStruct
      (.byValueCalleeReturn .containsPointer contracted) .clean = .unknown := by
  cases contracted <;> rfl

theorem anonymousUnion_member_release_stays_unknown :
    analyzeAggregateFunction .anonymousUnion .memberPointerRelease .clean = .unknown :=
  rfl

theorem anonymousUnion_borrowed_view_stays_unknown (hasTag : Bool) (vol : Bool) :
    analyzeAggregateFunction .anonymousUnion (.borrowedViewCast hasTag vol) .clean = .unknown := by
  cases vol <;> rfl

theorem anonymousUnion_copy_stays_unknown (cls : MemberCustodyClass) :
    analyzeAggregateFunction .anonymousUnion (.aggregateValueCopy cls) .clean = .unknown := by
  cases cls <;> rfl

theorem taggedStruct_scalar_access_certifies_safe (tag : String) :
    analyzeAggregateFunction (.taggedStruct tag) .scalarMemberAccess .clean = .safe :=
  rfl

theorem taggedStruct_borrowed_view_certifies_safe (tag : String) :
    analyzeAggregateFunction (.taggedStruct tag) (.borrowedViewCast true false) .clean = .safe :=
  rfl

theorem taggedStruct_custody_leak_preserved_unsafe (tag : String) (op : AggregateOp) :
    analyzeAggregateFunction (.taggedStruct tag) op .leaked = .unsafe_ := by
  unfold analyzeAggregateFunction custodyVerdict
  exact joinVerdict_unsafe_dominates_right _

theorem anonymousAggregate_unmodeled_ops_never_safe
    (op : AggregateOp) (custody : CustodyStatus)
    (h_op : opVerdict .anonymousUnion op = .unknown) :
    analyzeAggregateFunction .anonymousUnion op custody ≠ .safe := by
  unfold analyzeAggregateFunction
  rw [h_op]
  exact joinVerdict_unknown_never_safe _

theorem safe_implies_op_admitted_and_custody_clean
    (h : TypedefAggregateHead) (op : AggregateOp) (custody : CustodyStatus)
    (h_safe : analyzeAggregateFunction h op custody = .safe) :
    opVerdict h op = .safe ∧ custody = .clean := by
  unfold analyzeAggregateFunction at h_safe
  rw [joinVerdict_safe_iff] at h_safe
  rcases h_safe with ⟨h1, h2⟩
  refine ⟨h1, ?_⟩
  cases custody with
  | clean => rfl
  | leaked => simp [custodyVerdict] at h2

end QCore.TypedefAnonymousAggregateUnreached
