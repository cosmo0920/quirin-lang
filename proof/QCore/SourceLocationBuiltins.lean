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
semantics above are the trusted frontend facts this model does not re-derive.

Card `CONF-11` (`CONF-GATEWAY-SOURCE-LINE-BUILTINS`): `__builtin_LINE` and
`__builtin_COLUMN` survive preprocessing too, and the standard-input frontend
answers them from the coordinates of the `-E -P` text, which drops blank lines,
comments and markers. No prefix map rewrites a coordinate, so `admission`
refuses any unit holding one (`lineColumnOccurs`) on every route but the pinned
historical one, ahead of every other check. `Coordinate` below models why: the
analysed and presumed coordinates are distinct measurements, and the measured
Clang 21.1.8 witness (line 4 answered 2) shows they disagree.

Card `CONF-17` (`CONF-GATEWAY-FILE-TRANSPORT-MARKED-FRONTEND`, first slice): the
map's target is no longer always the whole spelling. When the text a launch
reads names only `__builtin_FILE_NAME` (`fileNameOnly`, Rust's substring test
`file_name_only`, which the admission and every launch read over the same
text) and the spelled input's last component is the same on every host
(`lastComponentPortable`), the target is that last component
(`answerSpelling`), so `__builtin_FILE_NAME` against a directory part is
answered. A text naming both builtins against a directory part still refuses:
one map cannot answer both. `answered_agrees_with_direct` is restated over
`answerSpelling`; the CONF-08 target is its `fileNameOnly = false` case
(`answer_spelling_without_file_name_only`).

Card `CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND`: when every occurrence is
presumed in one file (`onePresumedFile`) and the map does not answer the unit,
its frontend phases read a copy of the same text that Clang opens as that file,
with no map (`answeredByCopy`). `copied_answered_agrees_with_direct` states
that the copy frontend and the direct compile agree on every occurrence;
`several_presumed_files_are_refused` that two presumed files still refuse;
`mapped_units_keep_standard_input` that no unit the map answers changes
transport. `escapeLevels` is the lexical walk that keeps a copy inside its
private directory whatever the presumed path spells. That Clang names a main
file by its operand, that a remapped file is presumed under its own name, and
that a fresh private directory holds no symlink are trusted, and measured by
the Clang controls of the Rust module. -/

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
  | answeredByCopy
  | answeredByMarkedCopy
  | refusedAnonymousText
  | refusedForgedMarker
  | refusedUnpairedStreams
  | refusedPresumedElsewhere
  | refusedFileNameWithDirectory
  | refusedLineColumnCoordinates
  deriving DecidableEq, Repr

/-- `source_location::Facts`. -/
structure Facts where
  input : InputClass
  occurs : Bool
  /-- Card `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: an occurrence is
  `__builtin_LINE`. -/
  lineOccurs : Bool
  /-- Card `CONF-11`: an occurrence is `__builtin_COLUMN`. -/
  columnOccurs : Bool
  forgedMarker : Bool
  streamsPair : Bool
  allPresumedMain : Bool
  fileNameOccurs : Bool
  spelledHasDirectory : Bool
  /-- Card `CONF-17`: the text names only `__builtin_FILE_NAME`. -/
  fileNameOnly : Bool
  /-- Card `CONF-17`: the spelled input's last component is host-independent. -/
  lastComponentPortable : Bool
  /-- Every occurrence is presumed in one and the same file. -/
  onePresumedFile : Bool
  /-- The copy transport can present the text as that file. -/
  copyTransportable : Bool
  /-- Card `CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES` and
  `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: every occurrence is attributed to
  a presentable presumed file and non-zero presumed line and can be placed in a
  `#line`-marked copy. -/
  allPresumedTransportable : Bool
  deriving DecidableEq, Repr

/-- `source_location::decide`. -/
def admission (f : Facts) : Decision :=
  if !f.occurs then .noOccurrence
  else
    match f.input with
    | .historicalStdin => .historicalExemption
    | .anonymousText =>
      if f.columnOccurs || f.lineOccurs then .refusedLineColumnCoordinates
      else .refusedAnonymousText
    | .declaredFile =>
      if f.columnOccurs then .refusedLineColumnCoordinates
      else if f.forgedMarker then .refusedForgedMarker
      else if !f.streamsPair then .refusedUnpairedStreams
      else if f.lineOccurs then
        if f.allPresumedTransportable then .answeredByMarkedCopy
        else .refusedLineColumnCoordinates
      else if !f.allPresumedMain then
        if f.onePresumedFile && f.copyTransportable then .answeredByCopy
        else if f.allPresumedTransportable then .answeredByMarkedCopy
        else .refusedPresumedElsewhere
      else if f.fileNameOccurs && f.spelledHasDirectory
          && !(f.fileNameOnly && f.lastComponentPortable) then
        if f.onePresumedFile && f.copyTransportable then .answeredByCopy
        else if f.allPresumedTransportable then .answeredByMarkedCopy
        else .refusedFileNameWithDirectory
      else .answered

/-- `Decision::admits`. -/
def admits : Decision → Bool
  | .noOccurrence | .historicalExemption | .answered | .answeredByCopy
  | .answeredByMarkedCopy => true
  | _ => false

/-- Card `CONF-17`: the map's target, `source_location::answer_spelling`: the
last component when the text names only `__builtin_FILE_NAME` and that
component is portable, else the whole spelling (card `CONF-08`). -/
def answerSpelling (spelled : Path) (fileNameOnly portable : Bool) : Path :=
  if fileNameOnly && portable then lastComponent spelled else spelled

/-- `source_location::one_presumed_file`: the first occurrence's presumed file,
when every occurrence has the same one. -/
def onePresumed (occurrences : List Occurrence) : Option Path :=
  match occurrences with
  | [] => none
  | o :: rest => if rest.all (fun r => r.presumed == o.presumed) then some o.presumed else none

/-- The facts `declared_file_facts` measures for a declared-file unit whose
streams pair, with no forged marker: the occurrences' presumed files are read
from the line-marked stream. The modelled occurrences are the FILE builtins
(`Builtin`), so no coordinate builtin occurs. `fileNameOnly` and `portable`
are the substring test and the portability check, and `transportable` whether
the copy transport can present the one presumed file; all measured by Rust. -/
def declaredFacts (spelled : Path) (occurrences : List Occurrence)
    (fileNameOnly portable transportable allTransportable : Bool) : Facts where
  input := .declaredFile
  occurs := !occurrences.isEmpty
  lineOccurs := false
  columnOccurs := false
  forgedMarker := false
  streamsPair := true
  allPresumedMain := occurrences.all (fun o => o.presumed == spelled)
  fileNameOccurs := occurrences.any (fun o => o.builtin == .fileName)
  spelledHasDirectory := Decidable.decide (1 < spelled.length)
  fileNameOnly := fileNameOnly
  lastComponentPortable := portable
  onePresumedFile := (onePresumed occurrences).isSome
  copyTransportable := (onePresumed occurrences).isSome && transportable
  allPresumedTransportable := !occurrences.isEmpty && allTransportable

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

/-- The CONF-08 target is the `fileNameOnly = false` case. -/
theorem answer_spelling_without_file_name_only (spelled : Path) (portable : Bool) :
    answerSpelling spelled false portable = spelled := by
  simp [answerSpelling]

/-- **Every answered occurrence is answered as the direct compile answers
it.** When the decision on a declared-file unit's measured facts is
`answered`, the standard-input frontend mapped to `answerSpelling` and the
direct compile agree on every occurrence. `hfo` is the substring test's
guarantee: a text it reads as naming only `__builtin_FILE_NAME` holds no
`__builtin_FILE` occurrence. -/
theorem answered_agrees_with_direct (spelled : Path) (occurrences : List Occurrence)
    (fo portable tr allTr : Bool) (hfo : fo = true → ∀ o ∈ occurrences, o.builtin = .fileName)
    (h : admission (declaredFacts spelled occurrences fo portable tr allTr) = .answered) :
    ∀ o ∈ occurrences,
      mappedAnswer (answerSpelling spelled fo portable) o.builtin = directAnswer o := by
  intro o mem
  have hMain : occurrences.all (fun o => o.presumed == spelled) = true := by
    cases hm : occurrences.all (fun o => o.presumed == spelled) with
    | true => rfl
    | false =>
      simp only [admission, declaredFacts, hm] at h
      repeat' split at h
      all_goals simp_all
  have hName : ¬ (occurrences.any (fun o => o.builtin == .fileName) = true
      ∧ 1 < spelled.length ∧ (fo && portable) = false) := by
    intro ⟨hn, hd, hfp⟩
    simp only [admission, declaredFacts, hMain, hn] at h
    repeat' split at h
    all_goals simp_all
  have hp : o.presumed = spelled := by
    have := List.all_eq_true.mp hMain o mem
    simpa using this
  rw [mapped_answer_is_spelled]
  cases hb : o.builtin with
  | file =>
    have hfp : (fo && portable) = false := by
      cases hf : fo
      · rfl
      · have := hfo hf o mem
        rw [hb] at this
        cases this
    simp [directAnswer, hb, hp, answerSpelling, hfp]
  | fileName =>
    have hAny : occurrences.any (fun o => o.builtin == .fileName) = true :=
      List.any_eq_true.mpr ⟨o, mem, by simp [hb]⟩
    cases hfp : (fo && portable) with
    | true => simp [directAnswer, hb, hp, answerSpelling, hfp]
    | false =>
      have hLen : spelled.length ≤ 1 :=
        Nat.not_lt.mp (fun hd => hName ⟨hAny, hd, hfp⟩)
      simp [directAnswer, hb, hp, answerSpelling, hfp, last_component_of_bare spelled hLen]

/-- **Card `CONF-17`: `__builtin_FILE_NAME` against a directory part is
answered** when the text names only it, the component is portable, and every
occurrence is presumed in the spelled input. -/
theorem file_name_only_with_directory_is_answered (spelled : Path)
    (occurrences : List Occurrence) (hne : occurrences ≠ [])
    (hMain : ∀ o ∈ occurrences, o.presumed = spelled) (tr allTr : Bool) :
    admission (declaredFacts spelled occurrences true true tr allTr) = .answered := by
  have hAll : occurrences.all (fun o => o.presumed == spelled) = true :=
    List.all_eq_true.mpr (fun o mem => by simp [hMain o mem])
  have hOcc : (!occurrences.isEmpty) = true := by
    cases occurrences with
    | nil => exact absurd rfl hne
    | cons _ _ => rfl
  simp [admission, declaredFacts, hAll, hOcc]

/-- **The map never answers both builtins against a directory part.** A
unit holding a `__builtin_FILE` and a `__builtin_FILE_NAME` occurrence, with a
spelled input that has a directory part, is never `answered` (only
`answeredByCopy` admits it), whatever the
measured `fileNameOnly` the substring test may give (it cannot be `true`). -/
theorem both_builtins_with_directory_are_refused (spelled : Path)
    (occurrences : List Occurrence) (fo portable tr allTr : Bool)
    (hfo : fo = true → ∀ o ∈ occurrences, o.builtin = .fileName)
    (f n : Occurrence) (hf : f ∈ occurrences) (hfb : f.builtin = .file)
    (hn : n ∈ occurrences) (hnb : n.builtin = .fileName) (hd : 1 < spelled.length) :
    admission (declaredFacts spelled occurrences fo portable tr allTr) ≠ .answered := by
  intro h
  have hfo' : fo = false := by
    cases hc : fo
    · rfl
    · have := hfo hc f hf
      rw [hfb] at this
      cases this
  have hAny : occurrences.any (fun o => o.builtin == .fileName) = true :=
    List.any_eq_true.mpr ⟨n, hn, by simp [hnb]⟩
  have hOcc : (!occurrences.isEmpty) = true := by
    cases occurrences with
    | nil => cases hf
    | cons _ _ => rfl
  simp only [admission, declaredFacts, hAny, hfo', hOcc] at h
  repeat' split at h
  all_goals simp_all

/-- An occurrence presumed in any other file (a header, a `#line` rename) is
never answered through the map. -/
theorem presumed_elsewhere_is_refused (spelled : Path) (occurrences : List Occurrence)
    (fo portable tr allTr : Bool)
    (o : Occurrence) (mem : o ∈ occurrences) (h : o.presumed ≠ spelled) :
    admission (declaredFacts spelled occurrences fo portable tr allTr) ≠ .answered := by
  intro hd
  have hAll : occurrences.all (fun o => o.presumed == spelled) = true := by
    cases hm : occurrences.all (fun o => o.presumed == spelled) with
    | true => rfl
    | false =>
      simp only [admission, declaredFacts, hm] at hd
      repeat' split at hd
      all_goals simp_all
  exact h (by simpa using List.all_eq_true.mp hAll o mem)

/-- **Fail-closed: a stdin-transported anonymous unit is refused** whenever it
holds an occurrence, whatever the other facts say. -/
theorem anonymous_text_is_refused (f : Facts) (hi : f.input = .anonymousText)
    (ho : f.occurs = true) : admits (admission f) = false := by
  cases hc : f.columnOccurs <;> cases hl : f.lineOccurs <;>
    simp [admission, hi, ho, hc, hl, admits]

/-- `answered` is reached only on a declared file, with no coordinate builtin,
no forged marker, paired streams, every occurrence presumed in the spelled
input, and no `__builtin_FILE_NAME` against a directory part. -/
theorem answered_requires_every_check (f : Facts) (h : admission f = .answered) :
    f.input = .declaredFile ∧ f.occurs = true ∧ f.lineOccurs = false ∧ f.columnOccurs = false
      ∧ f.forgedMarker = false
      ∧ f.streamsPair = true ∧ f.allPresumedMain = true
      ∧ (f.fileNameOccurs && f.spelledHasDirectory
          && !(f.fileNameOnly && f.lastComponentPortable)) = false := by
  unfold admission at h
  repeat' split at h
  all_goals simp_all

/-- Every declared-file refusal is a refusal: none admits. A declared unit is
admitted only by the map, by the single-file copy, or by the marked copy. -/
theorem declared_file_admits_only_when_answered (f : Facts)
    (hi : f.input = .declaredFile) (ho : f.occurs = true) :
    admits (admission f) = true ↔
      admission f = .answered ∨ admission f = .answeredByCopy
        ∨ admission f = .answeredByMarkedCopy := by
  unfold admission
  simp only [hi, ho]
  repeat' split
  all_goals simp_all [admits]

/-- The pinned historical route's exemption is unchanged (constraint 11): it
admits whatever its facts, and it is the only route that admits without an
answer. -/
theorem historical_exemption_only_on_historical (f : Facts)
    (h : admission f = .historicalExemption) : f.input = .historicalStdin := by
  unfold admission at h
  repeat' split at h
  all_goals simp_all

/-! ### Card `CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND`: the copy transport -/

/-- What the frontend answers when it reads a copy Clang opens as `p`, with no
map: `p` for `__builtin_FILE`, its last component for `__builtin_FILE_NAME`. -/
def copyAnswer (p : Path) : Builtin → Path
  | .file => p
  | .fileName => lastComponent p

/-- A one-file unit's occurrences are all presumed in that file. -/
theorem one_presumed_covers (occurrences : List Occurrence) (p : Path)
    (h : onePresumed occurrences = some p) : ∀ o ∈ occurrences, o.presumed = p := by
  cases occurrences with
  | nil => simp [onePresumed] at h
  | cons first rest =>
    simp only [onePresumed] at h
    split at h
    · rename_i hall
      injection h with hp
      intro o mem
      cases mem with
      | head => exact hp
      | tail _ mem =>
        have := List.all_eq_true.mp hall o mem
        rw [← hp]
        simpa using this
    · cases h

/-- `answeredByCopy` is reached only on a declared file with no coordinate
builtin, every stream check passed, one presumed file and a transportable
spelling, and only where the map does not answer. -/
theorem answered_by_copy_requires_every_check (f : Facts)
    (h : admission f = .answeredByCopy) :
    f.input = .declaredFile ∧ f.occurs = true ∧ f.lineOccurs = false ∧ f.columnOccurs = false
      ∧ f.forgedMarker = false ∧ f.streamsPair = true
      ∧ f.onePresumedFile = true ∧ f.copyTransportable = true := by
  unfold admission at h
  repeat' split at h
  all_goals simp_all

/-- **Every occurrence of a copied unit is answered as the direct compile
answers it.** The unit has one presumed file, and the frontend reading the
copy as that file agrees with the direct compile on both builtins. -/
theorem copied_answered_agrees_with_direct (spelled : Path)
    (occurrences : List Occurrence) (fo portable tr allTr : Bool)
    (h : admission (declaredFacts spelled occurrences fo portable tr allTr) = .answeredByCopy) :
    ∃ p, onePresumed occurrences = some p ∧
      ∀ o ∈ occurrences, copyAnswer p o.builtin = directAnswer o := by
  obtain ⟨_, _, _, _, _, _, hone, _⟩ := answered_by_copy_requires_every_check _ h
  cases hp : onePresumed occurrences with
  | none => simp [declaredFacts, hp] at hone
  | some p =>
    refine ⟨p, rfl, fun o mem => ?_⟩
    have := one_presumed_covers occurrences p hp o mem
    cases hb : o.builtin <;> simp [copyAnswer, directAnswer, hb, this]

/-- Card `CONF-GATEWAY-FILE-SEVERAL-PRESUMED-FILES` and
`CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: `answeredByMarkedCopy` is reached
only on a declared file with no `__builtin_COLUMN`, every stream check passed,
and every presumed location transportable. -/
theorem answered_by_marked_copy_requires_every_check (f : Facts)
    (h : admission f = .answeredByMarkedCopy) :
    f.input = .declaredFile ∧ f.occurs = true ∧ f.columnOccurs = false
      ∧ f.forgedMarker = false ∧ f.streamsPair = true
      ∧ f.allPresumedTransportable = true := by
  unfold admission at h
  repeat' split at h
  all_goals simp_all

/-- **Every occurrence of a `#line`-marked copied unit is answered as the direct
compile answers it.** Each occurrence is preceded by a `#line` naming its own
presumed file, so Clang answers `copyAnswer o.presumed o.builtin`. -/
theorem marked_copy_answered_agrees_with_direct (spelled : Path)
    (occurrences : List Occurrence) (fo portable tr allTr : Bool)
    (_h : admission (declaredFacts spelled occurrences fo portable tr allTr)
      = .answeredByMarkedCopy) :
    ∀ o ∈ occurrences, copyAnswer o.presumed o.builtin = directAnswer o := by
  intro o _
  cases hb : o.builtin <;> simp [copyAnswer, directAnswer, hb]

/-- **Fail-closed: occurrences presumed in two files where not every presumed
file is transportable are refused.** -/
theorem several_presumed_files_with_untransportable_are_refused (spelled : Path)
    (occurrences : List Occurrence) (fo portable tr : Bool) (a b : Occurrence)
    (ha : a ∈ occurrences) (hb : b ∈ occurrences) (hne : a.presumed ≠ b.presumed) :
    admits (admission (declaredFacts spelled occurrences fo portable tr false)) = false := by
  have hOcc : (declaredFacts spelled occurrences fo portable tr false).occurs = true := by
    cases occurrences with
    | nil => cases ha
    | cons _ _ => rfl
  cases hadm : admits (admission (declaredFacts spelled occurrences fo portable tr false)) with
  | false => rfl
  | true =>
    exfalso
    rcases (declared_file_admits_only_when_answered _ rfl hOcc).mp hadm with
      hans | hcopy | hmarked
    · obtain ⟨_, _, _, _, _, _, hAll, _⟩ := answered_requires_every_check _ hans
      have eqs : ∀ o ∈ occurrences, o.presumed = spelled := fun o mem => by
        have := List.all_eq_true.mp hAll o mem
        simpa using this
      exact hne ((eqs a ha).trans (eqs b hb).symm)
    · obtain ⟨p, hp, _⟩ :=
        copied_answered_agrees_with_direct spelled occurrences fo portable tr false hcopy
      have eqs := one_presumed_covers occurrences p hp
      exact hne ((eqs a ha).trans (eqs b hb).symm)
    · obtain ⟨_, _, _, _, _, hAllTr⟩ := answered_by_marked_copy_requires_every_check _ hmarked
      simp [declaredFacts] at hAllTr

/-- **Fail-closed: an untransportable presumed file keeps its refusal**: with
no copy transport available, a unit is admitted exactly when the map answers it. -/
theorem without_a_copy_only_the_map_answers (f : Facts) (hi : f.input = .declaredFile)
    (ho : f.occurs = true) (ht : f.copyTransportable = false)
    (hat : f.allPresumedTransportable = false) :
    admits (admission f) = true ↔ admission f = .answered := by
  constructor
  · intro h
    rcases (declared_file_admits_only_when_answered f hi ho).mp h with h | h | h
    · exact h
    · obtain ⟨_, _, _, _, _, _, _, htr⟩ := answered_by_copy_requires_every_check f h
      rw [ht] at htr
      cases htr
    · obtain ⟨_, _, _, _, _, htr⟩ := answered_by_marked_copy_requires_every_check f h
      rw [hat] at htr
      cases htr
  · intro h
    simp [h, admits]

/-- **The copy changes no unit the map answers**: whatever the copy facts say,
the decision is `answered` for exactly the same units, so they keep standard
input and their launch identity. -/
theorem mapped_units_keep_standard_input (f : Facts) (one transportable allTransportable : Bool) :
    admission f = .answered ↔
      admission { f with
        onePresumedFile := one,
        copyTransportable := transportable,
        allPresumedTransportable := allTransportable }
        = .answered := by
  cases f with
  | mk inp occ l c fm sp am fn sd fo lc op ct atp =>
    cases inp <;> simp [admission]
    cases occ <;> simp
    cases l <;> cases c <;> simp
    · cases fm <;> cases sp <;> simp
      cases am <;> cases fn <;> cases sd <;> cases fo <;> cases lc <;> simp
      all_goals (repeat' split) <;> simp
    · cases fm <;> cases sp <;> simp
      (repeat' split) <;> simp

/-- One step of a relative path, as the lexical walk reads it. -/
inductive Step where
  | down
  | up
  deriving DecidableEq, Repr

/-- `frontend_copy::escape_levels`: how far the walk climbs above its start. -/
def escapeLevels : List Step → Nat
  | [] => 0
  | .down :: rest => escapeLevels rest - 1
  | .up :: rest => escapeLevels rest + 1

/-- The depth below the private root after a walk from depth `d`; `none` once
the walk has left the root. -/
def walk (d : Nat) : List Step → Option Nat
  | [] => some d
  | .down :: rest => walk (d + 1) rest
  | .up :: rest => if d = 0 then none else walk (d - 1) rest

/-- **A copy never leaves its private directory**: from a working directory
`escapeLevels` below the root (or deeper), no prefix of the walk leaves it. -/
theorem the_walk_stays_inside_the_root (steps : List Step) :
    ∀ d, escapeLevels steps ≤ d → (walk d steps).isSome = true := by
  induction steps with
  | nil => intro d _; rfl
  | cons step rest ih =>
    intro d h
    cases step with
    | down =>
      simp only [escapeLevels] at h
      simp only [walk]
      exact ih (d + 1) (by omega)
    | up =>
      simp only [escapeLevels] at h
      have hd : d ≠ 0 := by omega
      simp only [walk, hd, ite_false]
      exact ih (d - 1) (by omega)

/-- One level fewer would leave the root: the working directory is no deeper
than the path needs. -/
theorem one_level_fewer_leaves_the_root (steps : List Step) :
    ∀ d, d < escapeLevels steps → walk d steps = none := by
  induction steps with
  | nil => intro d h; simp [escapeLevels] at h
  | cons step rest ih =>
    intro d h
    cases step with
    | down =>
      simp only [escapeLevels] at h
      simp only [walk]
      exact ih (d + 1) (by omega)
    | up =>
      simp only [escapeLevels] at h
      simp only [walk]
      split
      · rfl
      · exact ih (d - 1) (by omega)

/-! ### Card `CONF-11`: the coordinate builtins -/

/-- A coordinate builtin's two answers: the line (or column) of the occurrence
in the analysed `-E -P` text, which the standard-input frontend answers, and
its presumed line (or column) in the source file, which a direct compile
answers. Nothing in the analysed text determines the second. -/
structure Coordinate where
  analysed : Nat
  presumed : Nat
  deriving DecidableEq, Repr

def stdinCoordinateAnswer (c : Coordinate) : Nat := c.analysed

def directCoordinateAnswer (c : Coordinate) : Nat := c.presumed

/-- The CONF-08 measurement (Clang 21.1.8): `#include "h.h"`, two blank lines,
then `__builtin_LINE()` on line 4, which the `-E -P` text puts on line 2. -/
def measuredLine : Coordinate := ⟨2, 4⟩

/-- The CONF-11 measurement: `__builtin_COLUMN()` at column 32 after a comment
`-E -P` drops, analysed at column 17. -/
def measuredColumn : Coordinate := ⟨17, 32⟩

/-- **The standard-input answer is not the direct compile's.** -/
theorem stdin_line_disagrees_with_direct :
    stdinCoordinateAnswer measuredLine ≠ directCoordinateAnswer measuredLine := by
  decide

theorem stdin_column_disagrees_with_direct :
    stdinCoordinateAnswer measuredColumn ≠ directCoordinateAnswer measuredColumn := by
  decide

/-- The two answers agree exactly when the coordinates coincide, which the
gateway does not measure; so it cannot admit on them. -/
theorem stdin_coordinate_agrees_iff (c : Coordinate) :
    stdinCoordinateAnswer c = directCoordinateAnswer c ↔ c.analysed = c.presumed := by
  simp [stdinCoordinateAnswer, directCoordinateAnswer]

/-- What a `#line`-marked copy frontend answers for `__builtin_LINE`:
each occurrence is preceded by `#line <presumed> "<file>"`, so Clang answers
the presumed line from the line-marked stream. -/
def markedCopyLineAnswer (c : Coordinate) : Nat := c.presumed

/-- **Card `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: the `#line`-marked copy
frontend answers `__builtin_LINE` with the presumed line**, agreeing with the
direct compile on every coordinate. -/
theorem marked_copy_line_agrees_with_direct (c : Coordinate) :
    markedCopyLineAnswer c = directCoordinateAnswer c := rfl

/-- On the measured Clang 21.1.8 line-4 witness, the marked copy agrees with
the direct compile (answering 4, not the `-E -P` line 2). -/
theorem marked_copy_line_witness_agrees :
    markedCopyLineAnswer measuredLine = directCoordinateAnswer measuredLine := by
  decide

/-- **Fail-closed: `__builtin_COLUMN` refuses on every route but the historical
one**, whatever every other fact says (including `allPresumedTransportable`),
because `-E` drops comments and reflows spacing with or without markers. -/
theorem column_is_refused (f : Facts) (hi : f.input ≠ .historicalStdin)
    (ho : f.occurs = true) (hc : f.columnOccurs = true) :
    admission f = .refusedLineColumnCoordinates ∧ admits (admission f) = false := by
  unfold admission
  cases hin : f.input
  · simp [ho, hc, admits]
  · simp [ho, hc, admits]
  · exact absurd hin hi

/-- A unit holding `__builtin_COLUMN` is admitted only on the pinned historical
route (constraint 11). -/
theorem column_admitted_only_on_historical (f : Facts) (ho : f.occurs = true)
    (hc : f.columnOccurs = true) (ha : admits (admission f) = true) :
    f.input = .historicalStdin := by
  cases hin : f.input
  · have := (column_is_refused f (by simp [hin]) ho hc).2
    simp_all
  · have := (column_is_refused f (by simp [hin]) ho hc).2
    simp_all
  · rfl

/-- **Fail-closed: `__builtin_LINE` on an anonymous text is refused** with
`refusedLineColumnCoordinates`. -/
theorem line_on_anonymous_is_refused (f : Facts) (hi : f.input = .anonymousText)
    (ho : f.occurs = true) (hl : f.lineOccurs = true) :
    admission f = .refusedLineColumnCoordinates ∧ admits (admission f) = false := by
  cases hc : f.columnOccurs <;> simp [admission, hi, ho, hl, hc, admits]

/-- **A unit holding `__builtin_LINE` is never answered through standard input
or an unmarked copy**: it is admitted only by a `#line`-marked copy or the
pinned historical route. -/
theorem line_admitted_only_by_marked_copy_or_historical (f : Facts)
    (ho : f.occurs = true) (hl : f.lineOccurs = true) (ha : admits (admission f) = true) :
    admission f = .answeredByMarkedCopy ∨ admission f = .historicalExemption := by
  unfold admission at ha ⊢
  cases hin : f.input
  · cases hc : f.columnOccurs <;> simp [ho, hl, hin, hc, admits] at ha
  · cases hc : f.columnOccurs
    · cases hf : f.forgedMarker
      · cases hs : f.streamsPair
        · simp [ho, hin, hc, hf, hs, admits] at ha
        · cases hat : f.allPresumedTransportable
          · simp [ho, hl, hin, hc, hf, hs, hat, admits] at ha
          · simp [ho, hl]
      · simp [ho, hin, hc, hf, admits] at ha
    · simp [ho, hin, hc, admits] at ha
  · simp [ho]

/-- **A declared-file `__builtin_LINE` unit is answered by a `#line`-marked
copy when every check passes** (no `__builtin_COLUMN`, no forged marker, paired
streams, and every presumed location transportable). -/
theorem line_with_marked_copy_is_answered (f : Facts) (hi : f.input = .declaredFile)
    (ho : f.occurs = true) (hl : f.lineOccurs = true) (hc : f.columnOccurs = false)
    (hf : f.forgedMarker = false) (hs : f.streamsPair = true)
    (hat : f.allPresumedTransportable = true) :
    admission f = .answeredByMarkedCopy := by
  simp [admission, hi, ho, hl, hc, hf, hs, hat]

/-- **Fail-closed: a declared-file `__builtin_LINE` unit without a transportable
marked-copy plan is refused** (never falls back to standard input or an unmarked
copy). -/
theorem unmarked_line_is_refused (f : Facts) (hi : f.input = .declaredFile)
    (ho : f.occurs = true) (hl : f.lineOccurs = true)
    (hat : f.allPresumedTransportable = false) :
    admits (admission f) = false := by
  cases hc : f.columnOccurs <;> cases hf : f.forgedMarker <;> cases hs : f.streamsPair <;>
    simp [admission, hi, ho, hl, hc, hf, hs, hat, admits]

/-- `answered` never carries a coordinate builtin. -/
theorem answered_has_no_coordinate (f : Facts) (h : admission f = .answered) :
    f.lineOccurs = false ∧ f.columnOccurs = false := by
  obtain ⟨_, _, hl, hc, _⟩ := answered_requires_every_check f h
  exact ⟨hl, hc⟩

/-- `answeredByCopy` (unmarked copy) never carries a coordinate builtin. -/
theorem answered_by_copy_has_no_coordinate (f : Facts) (h : admission f = .answeredByCopy) :
    f.lineOccurs = false ∧ f.columnOccurs = false := by
  obtain ⟨_, _, hl, hc, _⟩ := answered_by_copy_requires_every_check f h
  exact ⟨hl, hc⟩

/-! ### Coordinate remapping for `#line`-marked copies

Inserting `#line <presumed> "<file>"\n` directives shifts physical byte offsets
and physical line numbers in the temporary copy Clang parses. `MarkedSourceMap`
records the cumulative byte/line shift after each insertion and subtracts the
matching entry's shift when remapping Clang JSON AST `"offset"` and `"line"`
fields, recovering the exact analysed `-E -P` coordinates. -/

/-- One `#line` directive insertion at original `-E -P` coordinate `atOrig`
(byte offset or 1-based line), adding `added` bytes or newlines. -/
structure MarkedInsertion where
  atOrig : Nat
  added : Nat
  deriving DecidableEq, Repr

/-- The coordinate in the `#line`-marked copy of an original `-E -P` coordinate
`orig`, shifted by every insertion at or before `orig`. -/
def shiftCoord : List MarkedInsertion → Nat → Nat
  | [], orig => orig
  | i :: rest, orig =>
      if i.atOrig ≤ orig then shiftCoord rest orig + i.added
      else shiftCoord rest orig

/-- Non-decreasing insertion positions (`atOrig`) starting at or above `lo`. -/
def SortedInsertions (lo : Nat) : List MarkedInsertion → Prop
  | [] => True
  | i :: rest => lo ≤ i.atOrig ∧ SortedInsertions i.atOrig rest

/-- One cumulative entry of `frontend_copy::MarkedSourceMap`. -/
structure RemapEntry where
  markedEnd : Nat
  cumAdded : Nat
  deriving DecidableEq, Repr

/-- Build the cumulative remap table from insertions in original order. -/
def buildRemapTable (cum : Nat) : List MarkedInsertion → List RemapEntry
  | [] => []
  | i :: rest =>
      let cum' := cum + i.added
      ⟨i.atOrig + cum', cum'⟩ :: buildRemapTable cum' rest

/-- Remap a physical coordinate from the `#line`-marked copy back to the
analysed `-E -P` text. -/
def remapCoordGo (marked lastShift : Nat) : List RemapEntry → Nat
  | [] => marked - lastShift
  | e :: rest =>
      if e.markedEnd ≤ marked then remapCoordGo marked e.cumAdded rest
      else marked - lastShift

def remapCoord (table : List RemapEntry) (marked : Nat) : Nat :=
  remapCoordGo marked 0 table

private theorem shiftCoord_ge (ins : List MarkedInsertion) (orig : Nat) :
    orig ≤ shiftCoord ins orig := by
  induction ins with
  | nil => exact Nat.le_refl _
  | cons i rest ih =>
      simp only [shiftCoord]
      split <;> omega

private theorem shiftCoord_of_lt (ins : List MarkedInsertion) (lo orig : Nat)
    (hsort : SortedInsertions lo ins) (hlt : orig < lo) :
    shiftCoord ins orig = orig := by
  induction ins generalizing lo with
  | nil => rfl
  | cons i rest ih =>
      rcases hsort with ⟨hle, hrest⟩
      have hnot : ¬ (i.atOrig ≤ orig) := by omega
      simp only [shiftCoord, hnot, ite_false]
      exact ih i.atOrig hrest (by omega)

private theorem remapCoordGo_shift (ins : List MarkedInsertion) (lo cum orig : Nat)
    (hsort : SortedInsertions lo ins) :
    remapCoordGo (shiftCoord ins orig + cum) cum (buildRemapTable cum ins) = orig := by
  induction ins generalizing lo cum with
  | nil =>
      simp [shiftCoord, buildRemapTable, remapCoordGo]
  | cons i rest ih =>
      rcases hsort with ⟨_, hrest⟩
      simp only [shiftCoord, buildRemapTable, remapCoordGo]
      by_cases hle : i.atOrig ≤ orig
      · have hge := shiftCoord_ge rest orig
        have hcond : i.atOrig + (cum + i.added) ≤ shiftCoord rest orig + i.added + cum := by
          omega
        simp only [hle, ite_true, hcond]
        have heq : shiftCoord rest orig + i.added + cum =
            shiftCoord rest orig + (cum + i.added) := by omega
        rw [heq]
        exact ih i.atOrig (cum + i.added) hrest
      · have hrest_eq := shiftCoord_of_lt rest i.atOrig orig hrest (by omega)
        have hcond : ¬ (i.atOrig + (cum + i.added) ≤ shiftCoord rest orig + cum) := by
          omega
        simp only [hle, ite_false, hcond]
        omega

/-- **Card `CONF-GATEWAY-SOURCE-LINE-MARKED-FRONTEND`: JSON AST coordinate
remapping is the exact inverse of `#line`-directive shifting**, so byte offsets
and physical lines in Clang's JSON AST always index the analysed `-E -P` text. -/
theorem remap_shift_coord_inverse (ins : List MarkedInsertion) (orig : Nat)
    (hsort : SortedInsertions 0 ins) :
    remapCoord (buildRemapTable 0 ins) (shiftCoord ins orig) = orig := by
  simpa [remapCoord] using remapCoordGo_shift ins 0 0 orig hsort

/-! ### Card `FIX-WIN-BUILTIN-FILE`: Clang's path processing after the remap

Clang answers both FILE builtins through `Preprocessor::processPathForFileMacro`
(Clang 21.1.8 `PPMacroExpansion.cpp`): the macro prefix map first, then, when
`LangOptions::UseTargetPathSeparator` is on, `llvm::sys::path::remove_dots` in
the target's style, which writes every separator as `\` under a Windows target
and drops `.` components and doubled separators under a POSIX one.
`CompilerInvocation.cpp` turns that option on when `-ffile-compilation-dir`,
`-fmacro-prefix-map` or `-ffile-reproducible` is given and
`-fno-file-reproducible` is not. CONF-08 gave the frontend the map alone, so
under a Windows target it answered `src\unit.c` for a spelled `src/unit.c`,
while the direct compile, given none of those flags (the closed frontend-flag
vocabulary admits none), answers `src/unit.c`. The gateway now adds
`-fno-file-reproducible`. The rewrite is a parameter `norm` here: the theorems
hold for every rewrite, so they cover both targets' styles. -/

/-- `UseTargetPathSeparator`, as `CompilerInvocation.cpp` computes it. -/
def useTargetPathSeparator (noFileReproducible fileCompilationDir macroPrefixMap
    fileReproducible : Bool) : Bool :=
  !noFileReproducible && (fileCompilationDir || macroPrefixMap || fileReproducible)

/-- The direct compile: none of the four flags. -/
def directUsesTargetSeparator : Bool := useTargetPathSeparator false false false false

/-- The frontend as CONF-08 landed it: the map alone. -/
def mapAloneUsesTargetSeparator : Bool := useTargetPathSeparator false false true false

/-- The frontend now: the map and `-fno-file-reproducible`. -/
def gatewayUsesTargetSeparator : Bool := useTargetPathSeparator true false true false

/-- `processPathForFileMacro` after the remap: the target-style rewrite `norm`
when the option is on, the name unchanged otherwise. -/
def processPath (useTarget : Bool) (norm : Path → Path) (p : Path) : Path :=
  if useTarget then norm p else p

theorem direct_keeps_the_presumed_name : directUsesTargetSeparator = false := by decide

theorem the_map_alone_turns_the_rewrite_on : mapAloneUsesTargetSeparator = true := by decide

theorem the_gateway_keeps_the_rewrite_off : gatewayUsesTargetSeparator = false := by decide

/-- `-fno-file-reproducible` turns the rewrite off whatever else is given. -/
theorem no_file_reproducible_wins (a b c : Bool) :
    useTargetPathSeparator true a b c = false := by
  simp [useTargetPathSeparator]

/-- **Every answered occurrence is answered as the direct compile answers it,
after Clang's path processing**, for every target-style rewrite: the gateway's
frontend and the direct compile both leave the name unprocessed. -/
theorem processed_answered_agrees_with_direct (norm : Path → Path) (spelled : Path)
    (occurrences : List Occurrence) (fo portable tr allTr : Bool)
    (hfo : fo = true → ∀ o ∈ occurrences, o.builtin = .fileName)
    (h : admission (declaredFacts spelled occurrences fo portable tr allTr) = .answered) :
    ∀ o ∈ occurrences,
      processPath gatewayUsesTargetSeparator norm
          (mappedAnswer (answerSpelling spelled fo portable) o.builtin)
        = processPath directUsesTargetSeparator norm (directAnswer o) := by
  intro o mem
  simp only [processPath, the_gateway_keeps_the_rewrite_off,
    direct_keeps_the_presumed_name]
  exact answered_agrees_with_direct spelled occurrences fo portable tr allTr hfo h o mem

/-- **The same for a copied unit**: it carries none of the four flags, so its
frontend and the direct compile process a name alike. -/
theorem processed_copied_agrees_with_direct (norm : Path → Path) (spelled : Path)
    (occurrences : List Occurrence) (fo portable tr allTr : Bool)
    (h : admission (declaredFacts spelled occurrences fo portable tr allTr) = .answeredByCopy) :
    ∃ p, onePresumed occurrences = some p ∧ ∀ o ∈ occurrences,
      processPath (useTargetPathSeparator false false false false) norm (copyAnswer p o.builtin)
        = processPath directUsesTargetSeparator norm (directAnswer o) := by
  obtain ⟨p, hp, hagree⟩ :=
    copied_answered_agrees_with_direct spelled occurrences fo portable tr allTr h
  exact ⟨p, hp, fun o mem => by rw [hagree o mem]; rfl⟩

/-- **The same for a `#line`-marked copied unit**: it carries none of the four
flags, so its frontend and the direct compile process each presumed name alike. -/
theorem processed_marked_copy_agrees_with_direct (norm : Path → Path) (spelled : Path)
    (occurrences : List Occurrence) (fo portable tr allTr : Bool)
    (h : admission (declaredFacts spelled occurrences fo portable tr allTr)
      = .answeredByMarkedCopy) :
    ∀ o ∈ occurrences,
      processPath (useTargetPathSeparator false false false false) norm
          (copyAnswer o.presumed o.builtin)
        = processPath directUsesTargetSeparator norm (directAnswer o) := by
  have hagree := marked_copy_answered_agrees_with_direct spelled occurrences fo portable tr allTr h
  exact fun o mem => by rw [hagree o mem]; rfl

/-- POSIX `remove_dots` on components: `.` components are dropped. -/
def posixRemoveDots (p : Path) : Path := p.filter (· ≠ ".")

/-- The measured POSIX witness (Clang 21.1.8): spelled `./src/unit.c`. -/
def dotSpelled : Path := [".", "src", "unit.c"]

/-- **Why the map alone was unsound**: with the rewrite on, the frontend
answered `src/unit.c` where the direct compile answers `./src/unit.c`. -/
theorem the_map_alone_disagrees_with_direct :
    processPath mapAloneUsesTargetSeparator posixRemoveDots (mappedAnswer dotSpelled .file)
      ≠ processPath directUsesTargetSeparator posixRemoveDots
          (directAnswer ⟨.file, dotSpelled⟩) := by
  simp [processPath, the_map_alone_turns_the_rewrite_on, direct_keeps_the_presumed_name,
    mapped_answer_is_spelled, directAnswer, posixRemoveDots, dotSpelled]

end QCore.SourceLocationBuiltins
