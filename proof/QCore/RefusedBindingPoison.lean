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
# Refused-statement binding poison frame (gateway rule 10a)

The abstract rule implemented by `crates/qcore-c-gateway/src/legacy_c.rs`:
`RefusedWrites::poisons`, `is_plain_name_place`, `frame_protected_locals`,
and `may_write_names` (card `AOM-BINDING-POISON`, `c-gateway-wave`; amended
for `&NAME->F` by rule 74c / `QCore.AddressArrowPlace` and for `&`-run parity
by rule 74d / `QCore.AmpersandRunParity`).

## What is proved

* **Frame-protected local eligibility (`isFrameProtected`).** A place is
  frame-protected only when it is a plain name, declared by this body or a
  formal, neither `static`/`_Thread_local` nor a file-scope object (applied
  unconditionally, without shadowing exemption), and never address-taken
  (`non_plain_not_protected`, `static_local_not_protected`,
  `file_scope_unconditionally_not_protected`, `address_taken_not_protected`,
  `undeclared_not_protected`).
* **Storage duration (`hasStaticDuration`, card FQ-42).** A `static`,
  `_Thread_local` or block-scope `extern` run reads as static duration, so a
  block-scope `extern` object is never frame-protected
  (`block_scope_extern_has_static_duration`, `block_scope_extern_not_protected`,
  `automatic_iff_no_storage_class`).
* **Write-position recognition (`isWritePosition`).** Prefix `++`/`--`
  (including through parentheses), postfix `++`/`--` (including through `)`),
  a `.` member selection, and any non-comparison operator run containing `=`
  are all read as writes (`prefix_inc_dec_is_write`, `postfix_inc_dec_is_write`,
  `dot_member_is_write`, `assign_op_is_write`), while comparisons and
  non-`=` runs without prefix inc/dec or `.` are reads
  (`comparison_without_prefix_or_dot_is_read`).
* **Fail-closed poison (`poisons`).** An unbounded refusal (such as a
  structural control-flow failure without complete expression text) poisons
  every binding (`unbounded_always_poisons`); a bounded refusal poisons every
  binding that is not frame-protected or that appears in a write position
  (`unprotected_always_poisons`, `written_always_poisons`); a binding is
  spared if and only if all three positive premises hold
  (`spared_iff_all_three_premises`).

## What this is not

A model of the decision, not an extraction of the Rust lexer or scanner
(trust boundary 28; no-UB C object model premise `AOM-POISON-NO-UB`).
Single-source decision vectors in
`crates/qcore-c-gateway/tests/vectors/refused_binding_poison.vectors.json`
bind each table directly to `frame_protected_locals`, `may_write_names`,
and `RefusedWrites::poisons`; the `static_duration` table binds
`hasStaticDuration` to `frame_protected_locals` over the storage class alone.
-/

namespace QCore.RefusedBindingPoison

/-- The operator run immediately following an identifier (after any `)`). -/
inductive AfterOp where
  | incDec
  | comparison
  | otherWithEq
  | otherNoEq
  deriving DecidableEq, Repr

/-- `frame_protected_locals`: positive recognition of an automatic local or
    formal whose slot no other lvalue can designate. File-scope exclusion is
    unconditional (`AOM-POISON-DECLARATION-READER`). -/
def isFrameProtected
    (isPlainName declaredOrFormal isStaticDuration isFileScope addressTaken : Bool) : Bool :=
  isPlainName && declaredOrFormal && !isStaticDuration && !isFileScope && !addressTaken

/-- Card FQ-42: the storage-class reading of one body declaration run. A
    `static` or `_Thread_local` specifier gives the object static storage
    duration, and so does a block-scope `extern`: the object it declares has
    linkage (C11 6.2.2p4) and therefore static storage duration (6.2.4p3), so
    any function of the program can reach it by name. `extern` was previously
    left to the file-scope reading, which misses an object this unit declares
    only at block scope. The result is the `isStaticDuration` input of
    `isFrameProtected`. -/
def hasStaticDuration (staticSpec threadLocalSpec externSpec : Bool) : Bool :=
  staticSpec || threadLocalSpec || externSpec

/-- `may_write_names`: positive recognition of C write positions, defaulting
    unknown `=`-carrying operator runs toward written. -/
def isWritePosition (prefixIncDec dotFollows : Bool) (afterOp : AfterOp) : Bool :=
  prefixIncDec || dotFollows ||
    match afterOp with
    | .incDec => true
    | .comparison => false
    | .otherWithEq => true
    | .otherNoEq => false

/-- `RefusedWrites::poisons`: whether a refused statement poisons a binding.
    `bounded = false` models `RefusedWrites::Unbounded`. -/
def poisons (bounded frameProtected writtenInRefused : Bool) : Bool :=
  !bounded || !frameProtected || writtenInRefused

/-! ## Frame-protection theorems -/

theorem non_plain_not_protected (df sd fs at_ : Bool) :
    isFrameProtected false df sd fs at_ = false := by
  simp [isFrameProtected]

theorem undeclared_not_protected (pn sd fs at_ : Bool) :
    isFrameProtected pn false sd fs at_ = false := by
  cases pn <;> simp [isFrameProtected]

theorem static_local_not_protected (pn df fs at_ : Bool) :
    isFrameProtected pn df true fs at_ = false := by
  cases pn <;> cases df <;> simp [isFrameProtected]

theorem file_scope_unconditionally_not_protected (pn df sd at_ : Bool) :
    isFrameProtected pn df sd true at_ = false := by
  cases pn <;> cases df <;> cases sd <;> simp [isFrameProtected]

theorem address_taken_not_protected (pn df sd fs : Bool) :
    isFrameProtected pn df sd fs true = false := by
  cases pn <;> cases df <;> cases sd <;> cases fs <;> rfl

/-- Card FQ-42: a block-scope `extern` declaration has static storage
    duration, whatever else the run spells. -/
theorem block_scope_extern_has_static_duration (st tl : Bool) :
    hasStaticDuration st tl true = true := by
  cases st <;> cases tl <;> rfl

/-- Card FQ-42: so a block-scope `extern` object is never frame-protected — the
    fail-closed consequence the call-frame rule and the rule-10a sparing frame
    both read. -/
theorem block_scope_extern_not_protected (pn df fs at_ st tl : Bool) :
    isFrameProtected pn df (hasStaticDuration st tl true) fs at_ = false := by
  rw [block_scope_extern_has_static_duration]
  exact static_local_not_protected pn df fs at_

/-- Card FQ-42: only a run spelling none of the three storage classes reads as
    automatic, so the reading is the positive one the frame needs. -/
theorem automatic_iff_no_storage_class (st tl ex : Bool) :
    hasStaticDuration st tl ex = false ↔ st = false ∧ tl = false ∧ ex = false := by
  cases st <;> cases tl <;> cases ex <;> decide

/-! ## Write-position theorems -/

theorem prefix_inc_dec_is_write (dot : Bool) (op : AfterOp) :
    isWritePosition true dot op = true := by
  simp [isWritePosition]

theorem dot_member_is_write (pre : Bool) (op : AfterOp) :
    isWritePosition pre true op = true := by
  cases pre <;> simp [isWritePosition]

theorem postfix_inc_dec_is_write (pre dot : Bool) :
    isWritePosition pre dot .incDec = true := by
  cases pre <;> cases dot <;> rfl

theorem assign_op_is_write (pre dot : Bool) :
    isWritePosition pre dot .otherWithEq = true := by
  cases pre <;> cases dot <;> rfl

theorem comparison_without_prefix_or_dot_is_read :
    isWritePosition false false .comparison = false := rfl

/-! ## Poison fail-closed theorems -/

theorem unbounded_always_poisons (fp written : Bool) :
    poisons false fp written = true := by
  simp [poisons]

theorem unprotected_always_poisons (bounded written : Bool) :
    poisons bounded false written = true := by
  cases bounded <;> simp [poisons]

theorem written_always_poisons (bounded fp : Bool) :
    poisons bounded fp true = true := by
  cases bounded <;> cases fp <;> rfl

theorem spared_iff_all_three_premises (bounded fp written : Bool) :
    poisons bounded fp written = false ↔
      bounded = true ∧ fp = true ∧ written = false := by
  cases bounded <;> cases fp <;> cases written <;> decide

end QCore.RefusedBindingPoison
