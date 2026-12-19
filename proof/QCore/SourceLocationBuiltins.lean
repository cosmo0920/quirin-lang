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

namespace QCore.SourceLocationBuiltins

/-! Card `CONF-08` (`CONF-GATEWAY-FILE-TRANSPORT`): `__builtin_FILE` and
`__builtin_FILE_NAME` answered from the compile-task identity.

Model of `qcore_c_gateway::legacy_c::source_location`: `admission` is
`source_location::decide`, bound to Rust by the `decision-vectors/1` rows of
`crates/qcore-c-gateway/tests/vectors/source_location_builtins.vectors.json`.

The frontend reads the analysed `-E -P` text from standard input, so Clang's
presumed file for every location is `<stdin>`. A declared-file unit's frontend
phases carry `-fmacro-prefix-map=<stdin>=<spelled>`, which rewrites a presumed
name that starts with `<stdin>` to the spelled input. Clang applies the map to
the whole presumed name for `__builtin_FILE` and to its last component for
`__builtin_FILE_NAME`; `<stdin>` has one component, so both builtins answer the
spelled input. A direct compile answers the occurrence's presumed file, or its
last component. The theorems state when the two agree, and that the decision
admits a declared-file occurrence only then.

Paths are modelled as lists of components, so the last component is the list's
last element; a spelling with no directory part has at most one component.
Clang's own escaping of marker names, the correspondence of the `-E -P` and
line-marked streams (checked, not assumed: `streamsPair`), and the macro-map
semantics above are the trusted frontend facts this model does not re-derive. -/

/-- A path, as its components. -/
abbrev Path := List String

/-- The last component, as Clang's `llvm::sys::path::filename` takes it. -/
def lastComponent (p : Path) : Path :=
  match p.getLast? with
  | some s => [s]
  | none => []

/-- The name Clang gives standard input. -/
def stdinName : Path := ["<stdin>"]

inductive Builtin where
  | file
  | fileName
  deriving DecidableEq, Repr

/-- One occurrence and the file Clang presumes it in. -/
structure Occurrence where
  builtin : Builtin
  presumed : Path
  deriving DecidableEq, Repr

/-- What a direct compile of the declared input answers. -/
def directAnswer (o : Occurrence) : Path :=
  match o.builtin with
  | .file => o.presumed
  | .fileName => lastComponent o.presumed

/-- `-fmacro-prefix-map=<stdin>=<spelled>`: a presumed name equal to `<stdin>`
is rewritten to the spelled input; anything else is left. -/
def remap (spelled : Path) (p : Path) : Path :=
  if p = stdinName then spelled else p

/-- What the standard-input frontend answers, with the declared map. -/
def mappedAnswer (spelled : Path) : Builtin → Path
  | .file => remap spelled stdinName
  | .fileName => remap spelled (lastComponent stdinName)

/-- What the standard-input frontend answers with no map (every other
transport). -/
def unmappedAnswer : Builtin → Path
  | .file => stdinName
  | .fileName => lastComponent stdinName

/-! ### The decision -/

inductive InputClass where
  | anonymousText
  | declaredFile
  | historicalStdin
  deriving DecidableEq, Repr

inductive Decision where
  | noOccurrence
  | historicalExemption
  | answered
  | refusedAnonymousText
  | refusedForgedMarker
  | refusedUnpairedStreams
  | refusedPresumedElsewhere
  | refusedFileNameWithDirectory
  deriving DecidableEq, Repr

/-- `source_location::Facts`. -/
structure Facts where
  input : InputClass
  occurs : Bool
  forgedMarker : Bool
  streamsPair : Bool
  allPresumedMain : Bool
  fileNameOccurs : Bool
  spelledHasDirectory : Bool
  deriving DecidableEq, Repr

/-- `source_location::decide`. -/
def admission (f : Facts) : Decision :=
  if !f.occurs then .noOccurrence
  else
    match f.input with
    | .historicalStdin => .historicalExemption
    | .anonymousText => .refusedAnonymousText
    | .declaredFile =>
      if f.forgedMarker then .refusedForgedMarker
      else if !f.streamsPair then .refusedUnpairedStreams
      else if !f.allPresumedMain then .refusedPresumedElsewhere
      else if f.fileNameOccurs && f.spelledHasDirectory then .refusedFileNameWithDirectory
      else .answered

/-- `Decision::admits`. -/
def admits : Decision → Bool
  | .noOccurrence | .historicalExemption | .answered => true
  | _ => false

/-- The facts `declared_file_facts` measures for a declared-file unit whose
streams pair, with no forged marker: the occurrences' presumed files are read
from the line-marked stream. -/
def declaredFacts (spelled : Path) (occurrences : List Occurrence) : Facts where
  input := .declaredFile
  occurs := !occurrences.isEmpty
  forgedMarker := false
  streamsPair := true
  allPresumedMain := occurrences.all (fun o => o.presumed == spelled)
  fileNameOccurs := occurrences.any (fun o => o.builtin == .fileName)
  spelledHasDirectory := Decidable.decide (1 < spelled.length)

/-! ### Why the map is needed -/

/-- Without the map, every occurrence is answered `<stdin>`, which is never
the direct answer for an occurrence presumed in a declared input that is not
itself named `<stdin>`. -/
theorem unmapped_file_is_wrong (spelled : Path) (h : spelled ≠ stdinName) :
    unmappedAnswer .file ≠ directAnswer ⟨.file, spelled⟩ := by
  simp [unmappedAnswer, directAnswer]
  exact fun e => h e.symm

/-- The map answers the spelled input for both builtins. -/
theorem mapped_answer_is_spelled (spelled : Path) (b : Builtin) :
    mappedAnswer spelled b = spelled := by
  cases b <;> simp [mappedAnswer, remap, lastComponent, stdinName]

/-- A spelling with no directory part is its own last component. -/
theorem last_component_of_bare (p : Path) (h : p.length ≤ 1) :
    lastComponent p = p := by
  match p, h with
  | [], _ => rfl
  | [s], _ => rfl

/-! ### Soundness of the admission -/

/-- **Every answered occurrence is answered as the direct compile answers
it.** When the decision on a declared-file unit's measured facts is
`answered`, the mapped standard-input frontend and the direct compile agree on
every occurrence. -/
theorem answered_agrees_with_direct (spelled : Path) (occurrences : List Occurrence)
    (h : admission (declaredFacts spelled occurrences) = .answered) :
    ∀ o ∈ occurrences, mappedAnswer spelled o.builtin = directAnswer o := by
  intro o mem
  have hMain : occurrences.all (fun o => o.presumed == spelled) = true := by
    cases hm : occurrences.all (fun o => o.presumed == spelled) with
    | true => rfl
    | false =>
      simp only [admission, declaredFacts, hm] at h
      split at h <;> simp_all
  have hName : ¬ (occurrences.any (fun o => o.builtin == .fileName) = true
      ∧ 1 < spelled.length) := by
    intro ⟨hn, hd⟩
    simp only [admission, declaredFacts, hMain, hn] at h
    split at h <;> simp_all
  have hp : o.presumed = spelled := by
    have := List.all_eq_true.mp hMain o mem
    simpa using this
  rw [mapped_answer_is_spelled]
  cases hb : o.builtin with
  | file => simp [directAnswer, hb, hp]
  | fileName =>
    have hAny : occurrences.any (fun o => o.builtin == .fileName) = true :=
      List.any_eq_true.mpr ⟨o, mem, by simp [hb]⟩
    have hLen : spelled.length ≤ 1 := Nat.not_lt.mp (fun hd => hName ⟨hAny, hd⟩)
    simp [directAnswer, hb, hp, last_component_of_bare spelled hLen]

/-- An occurrence presumed in any other file (a header, a `#line` rename) is
never answered. -/
theorem presumed_elsewhere_is_refused (spelled : Path) (occurrences : List Occurrence)
    (o : Occurrence) (mem : o ∈ occurrences) (h : o.presumed ≠ spelled) :
    admission (declaredFacts spelled occurrences) ≠ .answered := by
  intro hd
  have hAll : occurrences.all (fun o => o.presumed == spelled) = true := by
    cases hm : occurrences.all (fun o => o.presumed == spelled) with
    | true => rfl
    | false =>
      simp only [admission, declaredFacts, hm] at hd
      split at hd <;> simp_all
  exact h (by simpa using List.all_eq_true.mp hAll o mem)

/-- **Fail-closed: a stdin-transported anonymous unit is refused** whenever it
holds an occurrence, whatever the other facts say. -/
theorem anonymous_text_is_refused (f : Facts) (hi : f.input = .anonymousText)
    (ho : f.occurs = true) : admits (admission f) = false := by
  simp [admission, hi, ho, admits]

/-- `answered` is reached only on a declared file, with no forged marker,
paired streams, every occurrence presumed in the spelled input, and no
`__builtin_FILE_NAME` against a directory part. -/
theorem answered_requires_every_check (f : Facts) (h : admission f = .answered) :
    f.input = .declaredFile ∧ f.occurs = true ∧ f.forgedMarker = false
      ∧ f.streamsPair = true ∧ f.allPresumedMain = true
      ∧ (f.fileNameOccurs && f.spelledHasDirectory) = false := by
  unfold admission at h
  cases ho : f.occurs <;> simp [ho] at h
  cases hi : f.input <;> simp [hi] at h
  cases hf : f.forgedMarker <;> simp [hf] at h
  cases hs : f.streamsPair <;> simp [hs] at h
  cases hm : f.allPresumedMain <;> simp [hm] at h
  cases hn : f.fileNameOccurs <;> cases hd : f.spelledHasDirectory <;> simp_all

/-- Every declared-file refusal is a refusal: none admits. -/
theorem declared_file_admits_only_when_answered (f : Facts)
    (hi : f.input = .declaredFile) (ho : f.occurs = true) :
    admits (admission f) = true ↔ admission f = .answered := by
  unfold admission
  cases hf : f.forgedMarker <;> cases hs : f.streamsPair <;> cases hm : f.allPresumedMain <;>
    cases hn : f.fileNameOccurs <;> cases hd : f.spelledHasDirectory <;>
    simp [hi, ho, admits]

/-- The pinned historical route's exemption is unchanged (constraint 11): it
admits whatever its facts, and it is the only route that admits without an
answer. -/
theorem historical_exemption_only_on_historical (f : Facts)
    (h : admission f = .historicalExemption) : f.input = .historicalStdin := by
  unfold admission at h
  cases ho : f.occurs <;> simp [ho] at h
  cases hi : f.input <;> simp [hi] at h
  · split at h <;> (try split at h) <;> (try split at h) <;> (try split at h) <;> simp at h
  · rfl

end QCore.SourceLocationBuiltins
