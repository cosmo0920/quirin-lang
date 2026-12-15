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
# The two backlog signedness sites (card FQ-45, FB-LEDGER-SIGNEDNESS-SITES)

Card FB-BACKLOG-ACCOUNTING recorded two `size_t`/`ssize_t` conversions in
Fluent Bit 046accf6 as premises. This module states the arithmetic of both,
over a modulus `M = 2^w` (`size_t` and `ssize_t` share the width `w` on LP64,
LLP64, where chunkio's `ssize_t` is `SSIZE_T`, and 32-bit targets). The
checked reading of the pinned bodies is
`docs/reports/fq-45-fb-ledger-signedness-sites/scripts/signedness.py`.

1. **The store-type premise** (`plugins/in_storage_backlog/sb.c:299-324`,
   `lib/chunkio/src/cio_chunk.c:30-109`, `:336-361`). `chunk_size` is a
   `size_t`, so its `< 0` test never fires (`negative_test_dead`); the `-1`
   arm of `cio_chunk_get_real_size` would be charged as `SIZE_MAX`
   (`unknown_type_charges_max`). `cio_chunk_open` returns a chunk only when
   its stream's type opened a backend, which only the file-system and memory
   types do (`opened_type_known`), so every chunk it returns is charged
   exactly its backend's `size_t` size (`opened_charge_exact`).
2. **The release requirement** (`sb.c:525-578`, its only call
   `src/flb_input_chunk.c:1127-1130`). `released_space >= *required_space`
   converts the `ssize_t` to `size_t`. For a positive requirement it is the
   arithmetic comparison (`breaks_exact`) and the remainder written back is
   exact while the released bytes stay below `2^(w-1)`
   (`remainder_exact`); for a zero requirement the loop evicts a chunk it
   did not need to (`zero_required_evicts_one`), and for a negative one it
   evicts every chunk (`negative_required_evicts_all`). The only caller
   passes an `ssize_t` remainder only after testing it `> 0`
   (`caller_precondition`, `sb_call_exact`).

## What this is not

The conversions `size_t -> ssize_t` out of range are implementation-defined
in C; GCC and Clang define them modulo `2^w`, which `toS` models (trust
boundary 28 with P-LEDGER-ABI). That no code writes a stream's `type` or a
chunk's `st` other than the named assignments is the script's census over the
pinned tree, not a theorem here. The released bytes staying below `2^(w-1)`
is a physical premise (P-LEDGER-PHYSICAL's reading for one output's backlog).
-/

namespace QCore.LedgerSignedness

/-! ## Conversions at modulus `M` -/

/-- A C integer value converted to `size_t` (modulo `M`). -/
def toU (M : Nat) (z : Int) : Nat := (z % (M : Int)).toNat

/-- A `size_t` value converted to `ssize_t` (two's complement, modulo `M`). -/
def toS (M : Nat) (n : Nat) : Int :=
  if n % M < M / 2 then ((n % M : Nat) : Int) else ((n % M : Nat) : Int) - M

theorem toU_ofNat (M n : Nat) (h : n < M) : toU M n = n := by
  unfold toU
  rw [Int.emod_eq_of_lt (by omega) (by omega)]
  simp

/-- `size_t -> ssize_t -> size_t` is the identity: the file-system and memory
    arms of `cio_chunk_get_real_size` reach `chunk_size` unchanged. -/
theorem roundtrip (M n : Nat) (h : n < M) : toU M (toS M n) = n := by
  unfold toS
  rw [Nat.mod_eq_of_lt h]
  split
  · exact toU_ofNat M n h
  · unfold toU
    have hsub : ((n : Int) - M) % (M : Int) = n := by
      rw [Int.sub_emod_right]
      exact Int.emod_eq_of_lt (by omega) (by omega)
    rw [hsub]
    simp

/-- `(size_t) -1 == SIZE_MAX`. -/
theorem toU_minus_one (M : Nat) (h : 0 < M) : toU M (-1) = M - 1 := by
  unfold toU
  have hm : (-1 : Int) % (M : Int) = (M : Int) - 1 := by
    have h2 : (-1 : Int) = ((M : Int) - 1) + (-1) * (M : Int) := by omega
    rw [h2, Int.add_mul_emod_self_right]
    exact Int.emod_eq_of_lt (by omega) (by omega)
  rw [hm]
  omega

/-- Every `ssize_t` value lies below `2^(w-1)`. -/
theorem toS_lt_half (H n : Nat) (hH : 0 < H) : toS (2 * H) n < H := by
  unfold toS
  have hlt : n % (2 * H) < 2 * H := Nat.mod_lt _ (by omega)
  have hhalf : 2 * H / 2 = H := by omega
  rw [hhalf]
  split <;> omega

/-! ## 1. The store-type premise -/

/-- A chunkio stream's store type: `CIO_STORE_FS`, `CIO_STORE_MEM`, or any
    other `int` (`cio_stream_create` copies its argument unchecked,
    `cio_stream.c:162`). -/
inductive StoreType where
  | fs
  | mem
  | unknown
  deriving DecidableEq, Repr

/-- `cio_chunk_get_real_size` (`cio_chunk.c:336-361`): the backend's `size_t`
    size (`buf_len`, `fs_size` or `cio_file_real_size`, which is `0` on a
    failed size read) returned as `ssize_t`; `-1` for any other type. -/
def realSize (M : Nat) : StoreType → Nat → Int
  | .fs, n => toS M n
  | .mem, n => toS M n
  | .unknown, _ => -1

/-- `sb.c:317`: `chunk_size = cio_chunk_get_real_size(target_chunk)`, stored
    in a `size_t`. -/
def charge (M : Nat) (t : StoreType) (n : Nat) : Nat := toU M (realSize M t n)

/-- `sb.c:319`: `chunk_size < 0`, an unsigned comparison with `0`. -/
def negativeTest (chunkSize : Nat) : Bool := decide (chunkSize < 0)

/-- The `< 0` test never fires, whatever the store type and size. -/
theorem negative_test_dead (M : Nat) (t : StoreType) (n : Nat) :
    negativeTest (charge M t n) = false := by
  simp [negativeTest]

/-- An unknown store type is charged `SIZE_MAX`. -/
theorem unknown_type_charges_max (M n : Nat) (h : 0 < M) :
    charge M .unknown n = M - 1 := by
  simp [charge, realSize, toU_minus_one M h]

/-- `cio_chunk_open` (`cio_chunk.c:79-93`): a backend is opened only under
    the file-system and memory branches; otherwise `backend` stays `NULL`
    and the chunk is freed and `NULL` returned. -/
def openChunk : StoreType → Option StoreType
  | .fs => some .fs
  | .mem => some .mem
  | .unknown => none

theorem opened_type_known (t t' : StoreType) (h : openChunk t = some t') :
    t' = .fs ∨ t' = .mem := by
  cases t <;> simp [openChunk] at h <;> simp [← h]

/-- Every chunk `cio_chunk_open` returns is charged exactly its backend size:
    the `-1` arm is unreachable for it. -/
theorem opened_charge_exact (M n : Nat) (t t' : StoreType)
    (h : openChunk t = some t') (hn : n < M) : charge M t' n = n := by
  rcases opened_type_known t t' h with rfl | rfl <;>
    simp [charge, realSize, roundtrip M n hn]

/-- Width-indexed forms for the decision vectors. -/
def chargeAt (w : Nat) (t : StoreType) (n : Nat) : Nat := charge (2 ^ w) t n

/-! ## 2. The release requirement -/

/-- `sb.c:570`: `released_space >= *required_space`, the `ssize_t` operand
    converted to `size_t`. -/
def breaks (M : Nat) (req : Int) (released : Nat) : Bool := decide (toU M req ≤ released)

/-- `sb.c:575`: `*required_space -= released_space`, computed in `size_t`
    and stored back into the `ssize_t`. -/
def remainder (M : Nat) (req : Int) (released : Nat) : Int :=
  toS M ((toU M req + (M - released % M)) % M)

/-- The loop `sb.c:551-573` over the backlog's chunk sizes: the chunks it
    evicts and the bytes it releases (`size_t` addition). -/
def evict (M : Nat) (req : Int) : Nat → List Nat → Nat × Nat
  | released, [] => (0, released)
  | released, c :: cs =>
    if breaks M req ((released + c) % M) then (1, (released + c) % M)
    else ((evict M req ((released + c) % M) cs).1 + 1, (evict M req ((released + c) % M) cs).2)

def breaksAt (w : Nat) (req : Int) (released : Nat) : Bool := breaks (2 ^ w) req released

def remainderAt (w : Nat) (req : Int) (released : Nat) : Int := remainder (2 ^ w) req released

/-- For a positive requirement the converted comparison is the arithmetic
    one. -/
theorem breaks_exact (M : Nat) (req : Int) (released : Nat) (hpos : 0 < req)
    (hlt : req < M) : breaks M req released = true ↔ req ≤ released := by
  have hreq : toU M req = req.toNat := by
    have h := toU_ofNat M req.toNat (by omega)
    rw [Int.toNat_of_nonneg (by omega)] at h
    exact h
  simp [breaks, hreq]

/-- For a positive requirement and released bytes below `2^(w-1)`, the
    remainder written back is `required - released`, negative when the last
    chunk overshot. -/
theorem remainder_exact (H : Nat) (req : Int) (released : Nat) (hpos : 0 < req)
    (hreq : req < H) (hrel : released < H) :
    remainder (2 * H) req released = req - released := by
  have hreqU : toU (2 * H) req = req.toNat := by
    have h := toU_ofNat (2 * H) req.toNat (by omega)
    rw [Int.toNat_of_nonneg (by omega)] at h
    exact h
  have hrelm : released % (2 * H) = released := Nat.mod_eq_of_lt (by omega)
  unfold remainder toS
  rw [hreqU, hrelm]
  have hhalf : 2 * H / 2 = H := by omega
  rw [hhalf]
  by_cases hge : released ≤ req.toNat
  · have hm : (req.toNat + (2 * H - released)) % (2 * H) = req.toNat - released := by
      have e : req.toNat + (2 * H - released) = (req.toNat - released) + 2 * H := by omega
      rw [e, Nat.add_mod_right, Nat.mod_eq_of_lt (by omega)]
    rw [hm, Nat.mod_eq_of_lt (by omega)]
    split <;> omega
  · have hm : (req.toNat + (2 * H - released)) % (2 * H)
        = req.toNat + (2 * H - released) := Nat.mod_eq_of_lt (by omega)
    rw [hm, Nat.mod_eq_of_lt (by omega)]
    split <;> omega

/-- A zero requirement breaks after the first chunk: one eviction that was
    not needed. -/
theorem zero_required_evicts_one (M c : Nat) (cs : List Nat) (hM : 0 < M) :
    (evict M 0 0 (c :: cs)).1 = 1 := by
  have h0 : toU M 0 = 0 := toU_ofNat M 0 hM
  simp [evict, breaks, h0]

/-- A negative requirement (`-1`, read as `SIZE_MAX`) never breaks while the
    released bytes stay below `SIZE_MAX`: every chunk is evicted. -/
theorem negative_required_evicts_all (M : Nat) (hM : 0 < M) :
    ∀ (cs : List Nat) (released : Nat), released + cs.sum < M - 1 →
      (evict M (-1) released cs).1 = cs.length := by
  intro cs
  induction cs with
  | nil => intro released _; simp [evict]
  | cons c cs ih =>
    intro released hsum
    simp only [List.sum_cons] at hsum
    have hmod : (released + c) % M = released + c := Nat.mod_eq_of_lt (by omega)
    have hnb : breaks M (-1) ((released + c) % M) = false := by
      simp [breaks, toU_minus_one M hM, hmod]
      omega
    simp only [evict, hnb]
    rw [hmod, ih (released + c) (by omega)]
    simp

/-- For a positive requirement the loop either covers it or evicts every
    chunk. -/
theorem evict_covers_or_exhausts (M : Nat) (req : Int) (hpos : 0 < req) (hlt : req < M) :
    ∀ (cs : List Nat) (released : Nat), released + cs.sum < M →
      (evict M req released cs).1 = cs.length ∨ req ≤ (evict M req released cs).2 := by
  intro cs
  induction cs with
  | nil => intro released _; simp [evict]
  | cons c cs ih =>
    intro released hsum
    simp only [List.sum_cons] at hsum
    have hmod : (released + c) % M = released + c := Nat.mod_eq_of_lt (by omega)
    by_cases hb : breaks M req ((released + c) % M) = true
    · right
      simp only [evict, hb, ↓reduceIte]
      exact (breaks_exact M req _ hpos hlt).mp hb
    · have hb' : breaks M req ((released + c) % M) = false := by simpa using hb
      simp only [evict, hb']
      rw [hmod]
      rcases ih (released + c) (by omega) with h | h
      · left; simp [h]
      · right; simpa using h

/-! ## The caller -/

/-- `flb_input_chunk_release_space_compound` (`flb_input_chunk.c:1127-1130`):
    `sb_release_output_queue_space` receives the `ssize_t` remainder only when
    it is `> 0`. -/
def sbArgument (remainderValue : Int) : Option Int :=
  if 0 < remainderValue then some remainderValue else none

/-- Every call receives a requirement in `(0, 2^(w-1))`. -/
theorem caller_precondition (H x : Nat) (r : Int) (hH : 0 < H)
    (h : sbArgument (toS (2 * H) x) = some r) : 0 < r ∧ r < H := by
  unfold sbArgument at h
  split at h
  · cases h
    exact ⟨by assumption, toS_lt_half H x hH⟩
  · cases h

/-- At every call the comparison is exact and, below the physical bound, so
    is the remainder. -/
theorem sb_call_exact (H x released : Nat) (r : Int) (hH : 0 < H)
    (h : sbArgument (toS (2 * H) x) = some r) (hrel : released < H) :
    (breaks (2 * H) r released = true ↔ r ≤ released) ∧
      remainder (2 * H) r released = r - released := by
  obtain ⟨hpos, hlt⟩ := caller_precondition H x r hH h
  exact ⟨breaks_exact (2 * H) r released hpos (by omega),
    remainder_exact H r released hpos hlt hrel⟩

end QCore.LedgerSignedness
