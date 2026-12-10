/-
  QCore.ConstScalarCursor — Read-Only Const Byte-Pointer Cursor Custody Invariance

  Models local read-only cursors (`const char *p = s`, `const char *end = buf + len`)
  derived from an unbound borrowed `const` scalar byte-pointer formal (`const char *`,
  `const uint8_t *`) that are never address-taken, never stored into memory, and
  never passed to any custody-taking callee.

  Proves:
  1. Copying an unbound borrowed `const` byte-pointer formal into an automatic
     local cursor preserves the custody state identically (zero handles created
     or transferred).
  2. Cursor stepping (`p++`, `p += n`), pointer arithmetic (`p + i`, `end - p`),
     comparisons (`p < end`), read-only dereferences (`*p`, `p[i]`), and
     borrowed-only calls preserve the custody state identically.
  3. Any address-taking (`&p`), non-const pointee, or custody-taking use fails
     closed (`none` / withheld).
-/

namespace QCore.ConstScalarCursor

/-- Pointee qualification category. -/
inductive PointeeKind where
  | constScalarByte
  | mutableOrAggregate
  deriving DecidableEq, Repr

/-- Use category of a const-scalar cursor. -/
inductive CursorUse where
  | copyToLocal
  | nullTest
  | derefRead
  | borrowedCallArg
  | stepOrArith
  | returnBorrowed
  | addrTaken
  | storeToMemory
  | custodyCallArg
  deriving DecidableEq, Repr

/-- Whether a cursor use is admitted for a local cursor (`isFormal = false`)
    or for the root formal (`isFormal = true`). -/
def useAdmitted (isFormal : Bool) (u : CursorUse) : Bool :=
  match u with
  | CursorUse.copyToLocal => true
  | CursorUse.nullTest => true
  | CursorUse.derefRead => true
  | CursorUse.borrowedCallArg => true
  | CursorUse.stepOrArith => true
  | CursorUse.returnBorrowed => !isFormal
  | CursorUse.addrTaken => false
  | CursorUse.storeToMemory => false
  | CursorUse.custodyCallArg => false

/-- Admission predicate for a read-only const-scalar cursor over an unbound formal. -/
def cursorAdmitted (pt : PointeeKind) (neverBound : Bool)
    (uses : List (Bool × CursorUse)) : Bool :=
  match pt with
  | PointeeKind.mutableOrAggregate => false
  | PointeeKind.constScalarByte =>
    neverBound && uses.all (fun (isFormal, u) => useAdmitted isFormal u)

/-- Abstract custody state (list of live owned resource IDs). -/
abbrev CustodyState := List Nat

/-- Stepping an admitted const-scalar cursor copy/use leaves custody unchanged. -/
def stepCursor (pt : PointeeKind) (neverBound : Bool)
    (uses : List (Bool × CursorUse)) (st : CustodyState) : Option CustodyState :=
  if cursorAdmitted pt neverBound uses then some st else none

/-- Theorem 1: Mutable or aggregate pointees are unconditionally refused. -/
theorem mutable_or_aggregate_refused (neverBound : Bool)
    (uses : List (Bool × CursorUse)) :
    cursorAdmitted PointeeKind.mutableOrAggregate neverBound uses = false := rfl

/-- Theorem 2: Taking the address of a cursor fails closed. -/
theorem addr_taken_refused (isFormal : Bool) :
    useAdmitted isFormal CursorUse.addrTaken = false := rfl

/-- Theorem 3: Storing a cursor into memory or passing it to a custody call fails closed. -/
theorem store_or_custody_refused (isFormal : Bool) :
    useAdmitted isFormal CursorUse.storeToMemory = false ∧
    useAdmitted isFormal CursorUse.custodyCallArg = false := ⟨rfl, rfl⟩

/-- Theorem 4 (Custody Invariance): Any admitted const-scalar cursor operation
    preserves the custody state identically. -/
theorem admitted_cursor_preserves_custody
    (pt : PointeeKind) (neverBound : Bool) (uses : List (Bool × CursorUse))
    (st st' : CustodyState)
    (hStep : stepCursor pt neverBound uses st = some st') :
    st' = st := by
  unfold stepCursor at hStep
  split at hStep
  · injection hStep with hEq
    exact hEq.symm
  · cases hStep

end QCore.ConstScalarCursor
