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
# Artifact shapes refused or bounded by the `.qrlib` symbol readers

Card **W48-QRLIB-READER-SHAPES** (specification §L14.8, limitation 9). Models
the 6 artifact shapes handled by `crates/qcore-c-gateway/src/linkage`:

1. ELF shared objects without section headers (`e_shnum == 0`), read via
   `PT_DYNAMIC` + `PT_LOAD` (`DT_SYMTAB`, `DT_STRTAB`, `DT_STRSZ`,
   `DT_HASH`/`DT_GNU_HASH`), failing closed if any segment/table is missing or
   out of bounds;
2. universal (fat) Mach-O files and archives (`0xCAFEBABE`, `0xBEBAFECA`,
   `0xCAFEBABF`, `0xBFBAFECA`), refused fail-closed;
3. COFF `/bigobj` and anonymous LTCG objects (`0x0000 0xFFFF`, `Version >= 1`),
   refused fail-closed;
4. thin archives (`!<thin>\n`), refused fail-closed;
5. LLVM bitcode archive members (`BC\xc0\xde` / wrapper `0x0B17C0DE`),
   refused fail-closed;
6. GNU `ld` scripts nested up to `maxLdScriptDepth` (4) with cycle detection,
   refusing cycles and over-depth nesting fail-closed.

## What is proved

* **No silent admission or partial symbol set.** Every refused shape produces a
  `.refused` outcome and never an `.admitted` symbol list
  (`refused_shape_never_admitted`, `refused_outcome_yields_no_symbols`).
* **Distinct refusal reasons.** Each refused shape maps to its own distinct
  `ShapeRefusal` variant (`distinct_refusal_per_shape`).
* **Strict admission criteria for the two newly supported shapes.**
  `elfNoSectionsDynamic` is admitted iff its dynamic tables are valid
  (`elf_no_sections_admitted_iff_valid`), and `ldScript` is admitted iff
  acyclic and within `maxLdScriptDepth`
  (`ld_script_admitted_iff_acyclic_and_bounded`).
* **Bounded `ld` script traversal terminates and refuses cycles/over-depth.**
  `followScript` is structurally terminating on remaining depth budget,
  refuses any cycle with `.ldScriptCycle` (`followScript_refuses_cycle`), and
  refuses any path exceeding `maxLdScriptDepth` with `.ldScriptDepthExceeded`
  (`followScript_refuses_depth_exceeded`).
-/

namespace QCore.QrlibReaderShapes

/-- Maximum nesting depth for GNU `ld` scripts (`MAX_LD_SCRIPT_DEPTH` in Rust). -/
def maxLdScriptDepth : Nat := 4

/-- Classification of the 6 artifact shapes from §L14.8 limitation 9 (plus
standard ELF with section headers). -/
inductive ArtifactShape where
  | elfSectionHeaders
  | elfNoSectionsDynamic (tablesValid : Bool)
  | fatMachO
  | coffBigObjOrLtcg
  | thinArchive
  | llvmBitcodeMember
  | ldScript (depth : Nat) (cyclic : Bool)
  deriving DecidableEq, Repr

/-- Explicit, distinct fail-closed refusal reasons matching `ArtifactRefusal`. -/
inductive ShapeRefusal where
  | malformedDynamicSegment
  | fatMachO
  | coffBigObjOrLtcg
  | thinArchive
  | llvmBitcodeMember
  | ldScriptDepthExceeded
  | ldScriptCycle
  deriving DecidableEq, Repr

/-- Outcome of reading an artifact shape: either a full symbol set or a
fail-closed refusal (never a partial symbol set). -/
inductive ReadOutcome where
  | admitted (symbols : List String)
  | refused (reason : ShapeRefusal)
  deriving DecidableEq, Repr

/-- Extract symbols only from an admitted outcome; refusals yield `none`. -/
def ReadOutcome.symbols? : ReadOutcome → Option (List String)
  | .admitted syms => some syms
  | .refused _ => none

/-- Whether a shape is required to be refused fail-closed. -/
def isRefusedShape : ArtifactShape → Bool
  | .elfSectionHeaders => false
  | .elfNoSectionsDynamic valid => !valid
  | .fatMachO => true
  | .coffBigObjOrLtcg => true
  | .thinArchive => true
  | .llvmBitcodeMember => true
  | .ldScript depth cyclic => cyclic || decide (depth > maxLdScriptDepth)

/-- Classify an artifact shape and either admit its full symbol list or refuse
fail-closed with a distinct reason. -/
def classifyShape (s : ArtifactShape) (syms : List String) : ReadOutcome :=
  match s with
  | .elfSectionHeaders => .admitted syms
  | .elfNoSectionsDynamic true => .admitted syms
  | .elfNoSectionsDynamic false => .refused .malformedDynamicSegment
  | .fatMachO => .refused .fatMachO
  | .coffBigObjOrLtcg => .refused .coffBigObjOrLtcg
  | .thinArchive => .refused .thinArchive
  | .llvmBitcodeMember => .refused .llvmBitcodeMember
  | .ldScript depth cyclic =>
    if cyclic then .refused .ldScriptCycle
    else if depth > maxLdScriptDepth then .refused .ldScriptDepthExceeded
    else .admitted syms

theorem refused_shape_never_admitted (s : ArtifactShape) (syms : List String)
    (h : isRefusedShape s = true) :
    ∃ r, classifyShape s syms = .refused r := by
  cases s with
  | elfSectionHeaders => simp [isRefusedShape] at h
  | elfNoSectionsDynamic valid =>
    cases valid with
    | true => simp [isRefusedShape] at h
    | false => exact ⟨.malformedDynamicSegment, rfl⟩
  | fatMachO => exact ⟨.fatMachO, rfl⟩
  | coffBigObjOrLtcg => exact ⟨.coffBigObjOrLtcg, rfl⟩
  | thinArchive => exact ⟨.thinArchive, rfl⟩
  | llvmBitcodeMember => exact ⟨.llvmBitcodeMember, rfl⟩
  | ldScript depth cyclic =>
    simp only [isRefusedShape, Bool.or_eq_true, decide_eq_true_eq] at h
    cases cyclic with
    | true => exact ⟨.ldScriptCycle, rfl⟩
    | false =>
      have hd : depth > maxLdScriptDepth := by
        cases h with
        | inl hc => simp at hc
        | inr hgt => exact hgt
      exact ⟨.ldScriptDepthExceeded, by simp [classifyShape, hd]⟩

theorem refused_outcome_yields_no_symbols (s : ArtifactShape) (syms : List String)
    (h : isRefusedShape s = true) :
    (classifyShape s syms).symbols? = none := by
  obtain ⟨r, hr⟩ := refused_shape_never_admitted s syms h
  simp [hr, ReadOutcome.symbols?]

theorem elf_no_sections_admitted_iff_valid (valid : Bool) (syms : List String) :
    classifyShape (.elfNoSectionsDynamic valid) syms = .admitted syms ↔ valid = true := by
  cases valid <;> simp [classifyShape]

theorem ld_script_admitted_iff_acyclic_and_bounded (depth : Nat) (cyclic : Bool)
    (syms : List String) :
    classifyShape (.ldScript depth cyclic) syms = .admitted syms ↔
      cyclic = false ∧ depth ≤ maxLdScriptDepth := by
  cases cyclic with
  | true => simp [classifyShape]
  | false =>
    simp only [classifyShape, Bool.false_eq_true, ↓reduceIte, true_and]
    by_cases h : depth > maxLdScriptDepth
    · have hle : ¬ depth ≤ maxLdScriptDepth := Nat.not_le_of_gt h
      simp [h, hle]
    · have hle : depth ≤ maxLdScriptDepth := Nat.le_of_not_lt h
      simp [h, hle]

theorem distinct_refusal_per_shape (syms : List String) :
    classifyShape .fatMachO syms = .refused .fatMachO ∧
    classifyShape .coffBigObjOrLtcg syms = .refused .coffBigObjOrLtcg ∧
    classifyShape .thinArchive syms = .refused .thinArchive ∧
    classifyShape .llvmBitcodeMember syms = .refused .llvmBitcodeMember ∧
    classifyShape (.ldScript (maxLdScriptDepth + 1) false) syms = .refused .ldScriptDepthExceeded ∧
    classifyShape (.ldScript 1 true) syms = .refused .ldScriptCycle ∧
    classifyShape (.elfNoSectionsDynamic false) syms = .refused .malformedDynamicSegment := by
  refine ⟨rfl, rfl, rfl, rfl, ?_, rfl, rfl⟩
  simp [classifyShape, maxLdScriptDepth]

/-! ### Bounded nested `ld` script traversal with cycle detection -/

/-- A node in the `ld` script graph is either a script naming child references
or a leaf artifact carrying its symbol list. -/
inductive ScriptNode where
  | script (children : List String)
  | leaf (symbols : List String)
  deriving DecidableEq, Repr

/-- Follow a chain of `ld` script inclusions with remaining depth budget `fuel`
and active recursion stack `active`. Structurally terminating on `fuel`. -/
def followScript (lookup : String → ScriptNode) :
    Nat → List String → String → Except ShapeRefusal (List String)
  | fuel, active, ref =>
    if ref ∈ active then
      .error .ldScriptCycle
    else
      match lookup ref with
      | .leaf syms => .ok syms
      | .script children =>
        match fuel with
        | 0 => .error .ldScriptDepthExceeded
        | fuel' + 1 =>
          followChildren lookup fuel' (ref :: active) children
where
  followChildren (lookup : String → ScriptNode) (fuel : Nat) (active : List String) :
      List String → Except ShapeRefusal (List String)
    | [] => .ok []
    | c :: cs => do
      let headSyms ← followScript lookup fuel active c
      let tailSyms ← followChildren lookup fuel active cs
      pure (headSyms ++ tailSyms)

/-- Top-level entry point using `maxLdScriptDepth`. -/
def readScriptGraph (lookup : String → ScriptNode) (root : String) :
    Except ShapeRefusal (List String) :=
  followScript lookup maxLdScriptDepth [] root

theorem followScript_refuses_cycle (lookup : String → ScriptNode) (fuel : Nat)
    (active : List String) (ref : String) (h : ref ∈ active) :
    followScript lookup fuel active ref = .error .ldScriptCycle := by
  unfold followScript
  simp [h]

theorem followScript_refuses_depth_exceeded (lookup : String → ScriptNode)
    (active : List String) (ref : String) (children : List String)
    (hnot : ref ∉ active) (hlook : lookup ref = .script children) :
    followScript lookup 0 active ref = .error .ldScriptDepthExceeded := by
  unfold followScript
  simp [hnot, hlook]

theorem followScript_admits_leaf (lookup : String → ScriptNode) (fuel : Nat)
    (active : List String) (ref : String) (syms : List String)
    (hnot : ref ∉ active) (hlook : lookup ref = .leaf syms) :
    followScript lookup fuel active ref = .ok syms := by
  unfold followScript
  simp [hnot, hlook]

/-! ### Non-vacuity witnesses -/

/-- A 4-level nested script chain succeeds under `maxLdScriptDepth = 4`. -/
def fourDeepLookup : String → ScriptNode
  | "/lib/s1.ld" => .script ["/lib/s2.ld"]
  | "/lib/s2.ld" => .script ["/lib/s3.ld"]
  | "/lib/s3.ld" => .script ["/lib/s4.ld"]
  | "/lib/s4.ld" => .script ["/lib/libqr.so"]
  | "/lib/libqr.so" => .leaf ["qr_dyn_add"]
  | _ => .leaf []

theorem four_deep_script_succeeds :
    readScriptGraph fourDeepLookup "/lib/s1.ld" = .ok ["qr_dyn_add"] := by
  simp [readScriptGraph, maxLdScriptDepth, followScript, followScript.followChildren,
    fourDeepLookup]
  rfl

/-- A 5-level nested script chain is refused with `.ldScriptDepthExceeded`. -/
def fiveDeepLookup : String → ScriptNode
  | "/lib/s1.ld" => .script ["/lib/s2.ld"]
  | "/lib/s2.ld" => .script ["/lib/s3.ld"]
  | "/lib/s3.ld" => .script ["/lib/s4.ld"]
  | "/lib/s4.ld" => .script ["/lib/s5.ld"]
  | "/lib/s5.ld" => .script ["/lib/libqr.so"]
  | "/lib/libqr.so" => .leaf ["qr_dyn_add"]
  | _ => .leaf []

theorem five_deep_script_refuses_depth :
    readScriptGraph fiveDeepLookup "/lib/s1.ld" = .error .ldScriptDepthExceeded := by
  simp [readScriptGraph, maxLdScriptDepth, followScript, followScript.followChildren,
    fiveDeepLookup]
  rfl

/-- A cyclic script chain `a -> b -> a` is refused with `.ldScriptCycle`. -/
def cyclicLookup : String → ScriptNode
  | "/lib/a.ld" => .script ["/lib/b.ld"]
  | "/lib/b.ld" => .script ["/lib/a.ld"]
  | _ => .leaf []

theorem cyclic_script_refuses_cycle :
    readScriptGraph cyclicLookup "/lib/a.ld" = .error .ldScriptCycle := by
  simp [readScriptGraph, maxLdScriptDepth, followScript, followScript.followChildren,
    cyclicLookup]
  rfl

end QCore.QrlibReaderShapes
