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
# Cached memory invalidation on variable assignment (gateway rule 15u)

The abstract rule implemented by `crates/qcore-c-gateway/src/null_deref/witness.rs`
(`mentions`, `retain_memory_entry`, `Run::forget_mentions`; card
`NULL-TRIAGE-UNRESOLVED-PATHS`).

## What is proved

* **Identifier token matching (`mentions`).** Matches `name` only when `name`
  is non-empty and occurs as a whole ASCII-alphanumeric-or-`_` token in
  `text` (`mentions_empty_false`).
* **Fail-closed untracked invalidation (`retainAfterAssign`, `forgetMentions`).**
  When the assigned variable has no tracked name (`untracked`), every cached
  memory entry is forgotten (`untracked_forgets_entry`,
  `untracked_clears_cache`).
* **Sound invalidation of mentioned spellings.** Whenever a cached spelling
  mentions the assigned tracked variable, it is never retained
  (`mentioned_entry_forgotten`, `mentioned_entry_not_in_cache`).
* **Precision on disjoint spellings.** When the assigned variable is tracked
  and a cached spelling does not mention it, the entry is retained
  (`disjoint_entry_retained`), and invalidation never invents new entries
  (`forget_mentions_subset`).

## What this is not

A model of the cache-invalidation decision, not an extraction of the path
explorer (trust boundary 28). Single-source decision vectors in
`crates/qcore-c-gateway/tests/vectors/cached_memory_invalidation.vectors.json`
bind both tables directly to `mentions` and `retain_memory_entry` in
`crates/qcore-c-gateway/src/null_deref/witness.rs`.
-/

namespace QCore.CachedMemoryInvalidation

/-- Whether `c` is an ASCII identifier character (`[A-Za-z0-9_]`), matching
    Rust's `c.is_ascii_alphanumeric() || c == '_'`. -/
def isIdentChar (c : Char) : Bool :=
  ('a' ≤ c && c ≤ 'z') || ('A' ≤ c && c ≤ 'Z') || ('0' ≤ c && c ≤ '9') || c == '_'

/-- Split `text` on every non-identifier character, matching Rust's
    `text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))`. -/
def splitIdentTokens (text : String) : List String :=
  text.splitOn "" |> fun _ =>
    let rec go (cs : List Char) (cur : List Char) (acc : List String) : List String :=
      match cs with
      | [] => (String.ofList cur.reverse :: acc).reverse
      | c :: rest =>
        if isIdentChar c then
          go rest (c :: cur) acc
        else
          go rest [] (String.ofList cur.reverse :: acc)
    go text.toList [] []

/-- `witness::mentions`: whether `text` names `name` as a whole identifier
    token. -/
def mentions (text name : String) : Bool :=
  !name.isEmpty && (splitIdentTokens text).contains name

/-- `witness::retain_memory_entry`: whether a cached memory spelling survives
    an assignment to a variable (`isTracked = false` models an untracked
    variable, failing closed by forgetting every entry). -/
def retainAfterAssign (isTracked : Bool) (assignedName spelling : String) : Bool :=
  if isTracked then !mentions spelling assignedName else false

/-- `Run::forget_mentions`: filter the cached memory spellings. -/
def forgetMentions (isTracked : Bool) (assignedName : String) (cache : List String) : List String :=
  cache.filter (retainAfterAssign isTracked assignedName)

/-! ## Theorems -/

theorem mentions_empty_false (text : String) :
    mentions text "" = false := by
  simp [mentions]

theorem untracked_forgets_entry (assignedName spelling : String) :
    retainAfterAssign false assignedName spelling = false := rfl

theorem untracked_clears_cache (assignedName : String) (cache : List String) :
    forgetMentions false assignedName cache = [] := by
  induction cache with
  | nil => rfl
  | cons x xs ih => simp [forgetMentions, retainAfterAssign]

theorem mentioned_entry_forgotten (name spelling : String)
    (h : mentions spelling name = true) :
    retainAfterAssign true name spelling = false := by
  simp [retainAfterAssign, h]

theorem mentioned_entry_not_in_cache (name spelling : String) (cache : List String)
    (h : mentions spelling name = true) :
    spelling ∉ forgetMentions true name cache := by
  intro hmem
  have hret := (List.mem_filter.mp hmem).2
  rw [mentioned_entry_forgotten name spelling h] at hret
  cases hret

theorem disjoint_entry_retained (name spelling : String)
    (h : mentions spelling name = false) :
    retainAfterAssign true name spelling = true := by
  simp [retainAfterAssign, h]

theorem forget_mentions_subset (isTracked : Bool) (assignedName : String)
    (cache : List String) (x : String)
    (h : x ∈ forgetMentions isTracked assignedName cache) :
    x ∈ cache :=
  (List.mem_filter.mp h).1

end QCore.CachedMemoryInvalidation
