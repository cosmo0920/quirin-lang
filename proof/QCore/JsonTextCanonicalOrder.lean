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
# Canonical ordered JSON rendering parity (card W45-JSON-TEXT-DUPLICATE)

`crates/qcore-audit/src/prepare_json.rs` (`PyJson`, card
`W44-QUIRIN-AUDIT-PREPARE`) and `crates/quirin-audit-plugin/src/json_text.rs`
(`JsonText`, card `W45-AUDIT-SUBCOMMAND-PLUGINS`) implemented the same ordered
JSON writer. Discharging `W45-JSON-TEXT-DUPLICATE` retires `prepare_json.rs`
and routes `qcore-audit` through `quirin_audit_plugin::json_text::JsonText`.

This module models both the unified `JsonText` writer and the retired `PyJson`
duplicate and proves:
* **Bijection & byte-for-byte rendering equivalence**: `toUnified` / `toRetired`
  are mutual inverses, and `renderIndented (toUnified v) = retiredRenderIndented v`
  (and symmetrically for `toRetired`).
* **Key-order preservation**: `objSet` replaces an existing key in place without
  changing the key sequence, appends a new key at the end, and `objRemove`
  preserves the relative order of remaining keys while failing closed on absent
  keys.
* **Determinism & fail-closed float refusal**: `renderIndented` is deterministic,
  always terminates with a trailing `"\n"`, refuses non-integer floats (`none`),
  and distinguishes objects whose key order differs.
* **Concrete parity vectors**: exact byte-for-byte rendering of ordered objects,
  nested arrays, empty containers, ASCII/Unicode/surrogate escapes, integers,
  booleans, and nulls.
-/

namespace QCore.JsonTextCanonicalOrder

/-- Unified ordered JSON value (`quirin_audit_plugin::json_text::JsonText`). -/
inductive JsonVal where
  | jnull : JsonVal
  | jbool : Bool → JsonVal
  | jint : Int → JsonVal
  | jfloat : JsonVal
  | jstr : String → JsonVal
  | jarr : List JsonVal → JsonVal
  | jobj : List (String × JsonVal) → JsonVal
  deriving Repr

/-- Retired duplicate (`crates/qcore-audit/src/prepare_json.rs::PyJson`). -/
inductive RetiredPyJson where
  | rnull : RetiredPyJson
  | rbool : Bool → RetiredPyJson
  | rint : Int → RetiredPyJson
  | rfloat : RetiredPyJson
  | rstr : String → RetiredPyJson
  | rarr : List RetiredPyJson → RetiredPyJson
  | robj : List (String × RetiredPyJson) → RetiredPyJson
  deriving Repr

/-! ## Bijection between `RetiredPyJson` and `JsonVal` -/

mutual
  def toUnified : RetiredPyJson → JsonVal
    | .rnull => .jnull
    | .rbool b => .jbool b
    | .rint n => .jint n
    | .rfloat => .jfloat
    | .rstr s => .jstr s
    | .rarr xs => .jarr (toUnifiedList xs)
    | .robj es => .jobj (toUnifiedEntries es)

  def toUnifiedList : List RetiredPyJson → List JsonVal
    | [] => []
    | x :: xs => toUnified x :: toUnifiedList xs

  def toUnifiedEntries : List (String × RetiredPyJson) → List (String × JsonVal)
    | [] => []
    | (k, v) :: es => (k, toUnified v) :: toUnifiedEntries es
end

mutual
  def toRetired : JsonVal → RetiredPyJson
    | .jnull => .rnull
    | .jbool b => .rbool b
    | .jint n => .rint n
    | .jfloat => .rfloat
    | .jstr s => .rstr s
    | .jarr xs => .rarr (toRetiredList xs)
    | .jobj es => .robj (toRetiredEntries es)

  def toRetiredList : List JsonVal → List RetiredPyJson
    | [] => []
    | x :: xs => toRetired x :: toRetiredList xs

  def toRetiredEntries : List (String × JsonVal) → List (String × RetiredPyJson)
    | [] => []
    | (k, v) :: es => (k, toRetired v) :: toRetiredEntries es
end

mutual
  theorem toUnified_toRetired_eq : ∀ v : JsonVal, toUnified (toRetired v) = v
    | .jnull => rfl
    | .jbool _ => rfl
    | .jint _ => rfl
    | .jfloat => rfl
    | .jstr _ => rfl
    | .jarr xs => by simp [toRetired, toUnified, toUnified_toRetiredList_eq xs]
    | .jobj es => by simp [toRetired, toUnified, toUnified_toRetiredEntries_eq es]

  theorem toUnified_toRetiredList_eq : ∀ xs : List JsonVal, toUnifiedList (toRetiredList xs) = xs
    | [] => rfl
    | x :: xs => by
        simp [toRetiredList, toUnifiedList, toUnified_toRetired_eq x,
          toUnified_toRetiredList_eq xs]

  theorem toUnified_toRetiredEntries_eq :
      ∀ es : List (String × JsonVal), toUnifiedEntries (toRetiredEntries es) = es
    | [] => rfl
    | (k, v) :: es => by
        simp [toRetiredEntries, toUnifiedEntries, toUnified_toRetired_eq v,
          toUnified_toRetiredEntries_eq es]
end

mutual
  theorem toRetired_toUnified_eq : ∀ v : RetiredPyJson, toRetired (toUnified v) = v
    | .rnull => rfl
    | .rbool _ => rfl
    | .rint _ => rfl
    | .rfloat => rfl
    | .rstr _ => rfl
    | .rarr xs => by simp [toUnified, toRetired, toRetired_toUnifiedList_eq xs]
    | .robj es => by simp [toUnified, toRetired, toRetired_toUnifiedEntries_eq es]

  theorem toRetired_toUnifiedList_eq :
      ∀ xs : List RetiredPyJson, toRetiredList (toUnifiedList xs) = xs
    | [] => rfl
    | x :: xs => by
        simp [toUnifiedList, toRetiredList, toRetired_toUnified_eq x,
          toRetired_toUnifiedList_eq xs]

  theorem toRetired_toUnifiedEntries_eq :
      ∀ es : List (String × RetiredPyJson), toRetiredEntries (toUnifiedEntries es) = es
    | [] => rfl
    | (k, v) :: es => by
        simp [toUnifiedEntries, toRetiredEntries, toRetired_toUnified_eq v,
          toRetired_toUnifiedEntries_eq es]
end

/-! ## Ordered object operations (`get`, `set`, `remove`) -/

def objKeys (entries : List (String × JsonVal)) : List String :=
  entries.map Prod.fst

def objGet : List (String × JsonVal) → String → Option JsonVal
  | [], _ => none
  | (name, value) :: rest, key =>
      if name == key then some value else objGet rest key

/-- `JsonText::set`: replace value in place at first matching key, or append. -/
def objSet : List (String × JsonVal) → String → JsonVal → List (String × JsonVal)
  | [], key, value => [(key, value)]
  | (name, existing) :: rest, key, value =>
      if name == key then (name, value) :: rest
      else (name, existing) :: objSet rest key value

/-- `JsonText::remove`: remove matching key; absent key fails closed (`none`). -/
def objRemove (entries : List (String × JsonVal)) (key : String) :
    Option (List (String × JsonVal)) :=
  let kept := entries.filter (fun entry => entry.fst != key)
  if kept.length == entries.length then none else some kept

theorem objSet_preserves_existing_key_order (entries : List (String × JsonVal))
    (key : String) (value : JsonVal) (hmem : key ∈ objKeys entries) :
    objKeys (objSet entries key value) = objKeys entries := by
  induction entries with
  | nil => simp [objKeys] at hmem
  | cons entry rest ih =>
      rcases entry with ⟨name, existing⟩
      simp only [objKeys, List.map_cons, List.mem_cons] at hmem
      unfold objSet
      by_cases h : name = key
      · subst h
        simp [objKeys]
      · have hne : (name == key) = false := beq_false_of_ne h
        have hrest : key ∈ objKeys rest := by
          cases hmem with
          | inl heq => exact absurd heq.symm h
          | inr htail => exact htail
        have hih := ih hrest
        simp only [hne, objKeys, List.map_cons] at hih ⊢
        exact congrArg (name :: ·) hih

theorem objSet_appends_new_key (entries : List (String × JsonVal))
    (key : String) (value : JsonVal) (hnotmem : key ∉ objKeys entries) :
    objKeys (objSet entries key value) = objKeys entries ++ [key] := by
  induction entries with
  | nil => rfl
  | cons entry rest ih =>
      rcases entry with ⟨name, existing⟩
      simp only [objKeys, List.map_cons, List.mem_cons, not_or] at hnotmem
      have hne : (name == key) = false := beq_false_of_ne (Ne.symm hnotmem.1)
      have hih := ih hnotmem.2
      simp only [objSet, hne, objKeys, List.map_cons, List.cons_append] at hih ⊢
      exact congrArg (name :: ·) hih

theorem objGet_objSet_eq (entries : List (String × JsonVal))
    (key : String) (value : JsonVal) :
    objGet (objSet entries key value) key = some value := by
  induction entries with
  | nil => simp [objSet, objGet]
  | cons entry rest ih =>
      rcases entry with ⟨name, existing⟩
      by_cases h : name = key
      · subst h
        simp [objSet, objGet]
      · have hne : (name == key) = false := beq_false_of_ne h
        simp [objSet, objGet, hne, ih]

theorem objGet_objSet_ne (entries : List (String × JsonVal))
    (key other : String) (value : JsonVal) (hne : other ≠ key) :
    objGet (objSet entries key value) other = objGet entries other := by
  induction entries with
  | nil =>
      have hba : (key == other) = false := beq_false_of_ne (Ne.symm hne)
      simp [objSet, objGet, hba]
  | cons entry rest ih =>
      rcases entry with ⟨name, existing⟩
      by_cases hnk : name = key
      · subst hnk
        have hba : (name == other) = false := beq_false_of_ne (Ne.symm hne)
        simp [objSet, objGet, hba]
      · have hnkf : (name == key) = false := beq_false_of_ne hnk
        by_cases hno : name = other
        · subst hno
          simp [objSet, objGet, hnkf]
        · have hnof : (name == other) = false := beq_false_of_ne hno
          simp [objSet, objGet, hnkf, hnof, ih]

theorem objRemove_preserves_remaining_key_order (entries : List (String × JsonVal))
    (key : String) (out : List (String × JsonVal))
    (hrem : objRemove entries key = some out) :
    objKeys out = (objKeys entries).filter (fun k => k != key) := by
  simp only [objRemove] at hrem
  split at hrem
  · cases hrem
  · rename_i hne
    clear hne
    cases hrem
    induction entries with
    | nil => rfl
    | cons entry rest ih =>
        rcases entry with ⟨name, existing⟩
        by_cases h : (name != key) = true
        · simp only [objKeys, List.filter_cons, h, List.map_cons] at ih ⊢
          exact congrArg (name :: ·) ih
        · have hf : (name != key) = false := Bool.eq_false_iff.mpr h
          simp only [objKeys, List.filter_cons, hf, List.map_cons] at ih ⊢
          exact ih

/-! ## Canonical indented rendering (unified and retired) -/

def indent : Nat → String
  | 0 => ""
  | n + 1 => "  " ++ indent n

def hexDigit (n : Nat) : Char :=
  match n % 16 with
  | 0 => '0' | 1 => '1' | 2 => '2' | 3 => '3'
  | 4 => '4' | 5 => '5' | 6 => '6' | 7 => '7'
  | 8 => '8' | 9 => '9' | 10 => 'a' | 11 => 'b'
  | 12 => 'c' | 13 => 'd' | 14 => 'e' | _ => 'f'

def hex4 (n : Nat) : String :=
  String.ofList [
    hexDigit (n / 4096),
    hexDigit (n / 256),
    hexDigit (n / 16),
    hexDigit n
  ]

def escapeChar (c : Char) : String :=
  if c == '"' then "\\\""
  else if c == '\\' then "\\\\"
  else if c == '\n' then "\\n"
  else if c == '\r' then "\\r"
  else if c == '\t' then "\\t"
  else if c.toNat == 0x08 then "\\b"
  else if c.toNat == 0x0c then "\\f"
  else if 0x20 ≤ c.toNat && c.toNat ≤ 0x7e then String.singleton c
  else if c.toNat ≤ 0xffff then "\\u" ++ hex4 c.toNat
  else
    let cp := c.toNat - 0x10000
    let hi := 0xd800 + (cp / 0x400)
    let lo := 0xdc00 + (cp % 0x400)
    "\\u" ++ hex4 hi ++ "\\u" ++ hex4 lo

def escapeAscii (s : String) : String :=
  "\"" ++ String.join (s.toList.map escapeChar) ++ "\""

mutual
  def renderAt (level : Nat) : JsonVal → Option String
    | .jnull => some "null"
    | .jbool true => some "true"
    | .jbool false => some "false"
    | .jint n => some (toString n)
    | .jfloat => none
    | .jstr s => some (escapeAscii s)
    | .jarr [] => some "[]"
    | .jarr (x :: xs) =>
        match renderArrayElems (level + 1) true (x :: xs) with
        | some body => some ("[" ++ body ++ "\n" ++ indent level ++ "]")
        | none => none
    | .jobj [] => some "{}"
    | .jobj (e :: es) =>
        match renderObjectEntries (level + 1) true (e :: es) with
        | some body => some ("{" ++ body ++ "\n" ++ indent level ++ "}")
        | none => none

  def renderArrayElems (level : Nat) (first : Bool) : List JsonVal → Option String
    | [] => some ""
    | x :: xs =>
        let sep := if first then "\n" else ",\n"
        match renderAt level x, renderArrayElems level false xs with
        | some head, some tail => some (sep ++ indent level ++ head ++ tail)
        | _, _ => none

  def renderObjectEntries (level : Nat) (first : Bool) :
      List (String × JsonVal) → Option String
    | [] => some ""
    | (k, v) :: es =>
        let sep := if first then "\n" else ",\n"
        match renderAt level v, renderObjectEntries level false es with
        | some head, some tail =>
            some (sep ++ indent level ++ escapeAscii k ++ ": " ++ head ++ tail)
        | _, _ => none
end

/-- Unified writer: `JsonText::to_indented_text`. -/
def renderIndented (v : JsonVal) : Option String :=
  match renderAt 0 v with
  | some s => some (s ++ "\n")
  | none => none

mutual
  def retiredRenderAt (level : Nat) : RetiredPyJson → Option String
    | .rnull => some "null"
    | .rbool true => some "true"
    | .rbool false => some "false"
    | .rint n => some (toString n)
    | .rfloat => none
    | .rstr s => some (escapeAscii s)
    | .rarr [] => some "[]"
    | .rarr (x :: xs) =>
        match retiredRenderArrayElems (level + 1) true (x :: xs) with
        | some body => some ("[" ++ body ++ "\n" ++ indent level ++ "]")
        | none => none
    | .robj [] => some "{}"
    | .robj (e :: es) =>
        match retiredRenderObjectEntries (level + 1) true (e :: es) with
        | some body => some ("{" ++ body ++ "\n" ++ indent level ++ "}")
        | none => none

  def retiredRenderArrayElems (level : Nat) (first : Bool) :
      List RetiredPyJson → Option String
    | [] => some ""
    | x :: xs =>
        let sep := if first then "\n" else ",\n"
        match retiredRenderAt level x, retiredRenderArrayElems level false xs with
        | some head, some tail => some (sep ++ indent level ++ head ++ tail)
        | _, _ => none

  def retiredRenderObjectEntries (level : Nat) (first : Bool) :
      List (String × RetiredPyJson) → Option String
    | [] => some ""
    | (k, v) :: es =>
        let sep := if first then "\n" else ",\n"
        match retiredRenderAt level v, retiredRenderObjectEntries level false es with
        | some head, some tail =>
            some (sep ++ indent level ++ escapeAscii k ++ ": " ++ head ++ tail)
        | _, _ => none
end

/-- Retired duplicate writer: `PyJson::dumps_indent2`. -/
def retiredRenderIndented (v : RetiredPyJson) : Option String :=
  match retiredRenderAt 0 v with
  | some s => some (s ++ "\n")
  | none => none

/-! ## Equivalence between unified `JsonText` and retired `PyJson` -/

mutual
  theorem renderAt_toUnified_eq (level : Nat) :
      ∀ v : RetiredPyJson, renderAt level (toUnified v) = retiredRenderAt level v
    | .rnull => rfl
    | .rbool true => rfl
    | .rbool false => rfl
    | .rint _ => rfl
    | .rfloat => rfl
    | .rstr _ => rfl
    | .rarr [] => rfl
    | .rarr (x :: xs) => by
        simp only [toUnified, toUnifiedList, renderAt, retiredRenderAt]
        have h := renderArrayElems_toUnified_eq (level + 1) true (x :: xs)
        simp only [toUnifiedList] at h
        rw [h]
    | .robj [] => rfl
    | .robj (e :: es) => by
        rcases e with ⟨k, v⟩
        simp only [toUnified, toUnifiedEntries, renderAt, retiredRenderAt]
        have h := renderObjectEntries_toUnified_eq (level + 1) true ((k, v) :: es)
        simp only [toUnifiedEntries] at h
        rw [h]

  theorem renderArrayElems_toUnified_eq (level : Nat) (first : Bool) :
      ∀ xs : List RetiredPyJson,
        renderArrayElems level first (toUnifiedList xs) = retiredRenderArrayElems level first xs
    | [] => rfl
    | x :: xs => by
        simp only [toUnifiedList, renderArrayElems, retiredRenderArrayElems]
        rw [renderAt_toUnified_eq level x, renderArrayElems_toUnified_eq level false xs]

  theorem renderObjectEntries_toUnified_eq (level : Nat) (first : Bool) :
      ∀ es : List (String × RetiredPyJson),
        renderObjectEntries level first (toUnifiedEntries es) =
          retiredRenderObjectEntries level first es
    | [] => rfl
    | (k, v) :: es => by
        simp only [toUnifiedEntries, renderObjectEntries, retiredRenderObjectEntries]
        rw [renderAt_toUnified_eq level v, renderObjectEntries_toUnified_eq level false es]
end

/-- The unified `JsonText` writer produces the exact same output as the retired
`PyJson` writer on every value. -/
theorem unified_matches_retired (v : RetiredPyJson) :
    renderIndented (toUnified v) = retiredRenderIndented v := by
  unfold renderIndented retiredRenderIndented
  rw [renderAt_toUnified_eq 0 v]

/-- Symmetric direction: translating any unified `JsonText` value back to
`RetiredPyJson` produces the exact same output. -/
theorem retired_matches_unified (v : JsonVal) :
    retiredRenderIndented (toRetired v) = renderIndented v := by
  rw [← unified_matches_retired (toRetired v), toUnified_toRetired_eq v]

/-! ## Determinism, trailing newline, fail-closed float refusal, key order -/

theorem render_deterministic (v : JsonVal) (s₁ s₂ : String)
    (h₁ : renderIndented v = some s₁) (h₂ : renderIndented v = some s₂) :
    s₁ = s₂ := by
  rw [h₁] at h₂
  exact Option.some.inj h₂

theorem float_refused : renderIndented .jfloat = none := rfl

theorem render_ends_with_newline (v : JsonVal) (s : String)
    (h : renderIndented v = some s) :
    ∃ body, s = body ++ "\n" := by
  unfold renderIndented at h
  cases h0 : renderAt 0 v with
  | none => rw [h0] at h; cases h
  | some body =>
      rw [h0] at h
      cases h
      exact ⟨body, rfl⟩

/-- Reordering object keys changes the canonical rendered output. -/
theorem key_order_distinguishes_rendering :
    renderIndented (.jobj [("b", .jint 1), ("a", .jint 2)]) ≠
      renderIndented (.jobj [("a", .jint 2), ("b", .jint 1)]) := by
  decide

/-! ## Concrete parity vectors matching Rust unit tests -/

def rustParitySample : JsonVal :=
  .jobj [
    ("b", .jarr [.jbool true, .jnull, .jint (-2)]),
    ("a", .jarr []),
    ("c", .jobj []),
    ("s", .jstr (String.ofList [
      'q', '"', '\\', '\n', '\t', Char.ofNat 0x01,
      Char.ofNat 0xe9, Char.ofNat 0x1f600, '~', Char.ofNat 0x7f, '/'
    ]))
  ]

def rustParityExpected : String :=
  "{\n  \"b\": [\n    true,\n    null,\n    -2\n  ],\n  \"a\": [],\n  \"c\": {},\n  \"s\": \"q\\\"\\\\\\n\\t\\u0001\\u00e9\\ud83d\\ude00~\\u007f/\"\n}\n"

theorem rust_parity_vector_holds :
    renderIndented rustParitySample = some rustParityExpected := by
  decide

theorem rust_set_order_vector_holds :
    renderIndented (.jobj (objSet (objSet [("x", .jint 1), ("y", .jint 2)] "x" (.jstr "one")) "z" (.jint 3))) =
      some "{\n  \"x\": \"one\",\n  \"y\": 2,\n  \"z\": 3\n}\n" := by
  decide

end QCore.JsonTextCanonicalOrder
