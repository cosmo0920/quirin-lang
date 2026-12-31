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
# Build-time FFI header digest identity

Card **W48-QR-FFI-HEADER-IDENTITY-AT-BUILD**: closes the gap where the header
read at check time and the header compiled against at build time were bound only
by emitted `_Static_assert`s (struct size, listed member offsets, listed member
types) rather than by the header's SHA-256 digest.

## What is proved

* **Exact digest characterization (`admitBuildHeaders_iff`).** Build admission
  succeeds if and only if every checked header recorded in the FFI certificate
  is present on disk and its on-disk SHA-256 equals the checked SHA-256.
* **Layout-preserving edits are refused (`layout_preserving_edit_refused`,
  `static_asserts_pass_but_digest_refused`).** An on-disk header whose struct
  layout facts (`sizeof`, listed offsets, listed types) remain identical to the
  checked layout — so every emitted `_Static_assert` still holds — is refused
  fail-closed whenever its SHA-256 digest differs from the checked digest.
* **Missing / unreadable headers are refused (`missing_header_refused`).** If
  any checked header is absent or unreadable on disk at build time, build
  admission refuses fail-closed (`HeaderBuildDecision.refusedUnreadable`).
* **Unmodified headers are admitted (`unmodified_headers_admitted`).** When
  every checked header is present on disk with its exact checked SHA-256, build
  admission succeeds.
-/

namespace QCore.FfiHeaderBuildIdentity

/-- Abstract structural layout facts asserted by emitted `_Static_assert`s
(struct size, listed member offsets, listed member types). -/
structure LayoutFacts where
  structSize : Nat
  listedOffsets : List (String × Nat)
  deriving DecidableEq, Repr

/-- A checked header identity recorded in an `FfiCertificate` at check time. -/
structure CheckedHeader where
  headerRef : String
  resolvedPath : String
  checkedSha256 : String
  layout : LayoutFacts
  deriving DecidableEq, Repr

/-- An on-disk header observed immediately before invoking the C compiler. -/
structure OnDiskHeader where
  measuredSha256 : String
  layout : LayoutFacts
  deriving DecidableEq, Repr

/-- The build-time filesystem view mapping a header reference/path to either
`some onDisk` (readable) or `none` (missing / unreadable). -/
abbrev DiskView := String → Option OnDiskHeader

/-- Legacy static-assertion-only check: passes whenever the on-disk header is
present and its struct layout facts match, ignoring the SHA-256 digest. -/
def staticAssertsPass (h : CheckedHeader) (disk : DiskView) : Bool :=
  match disk h.resolvedPath with
  | none => false
  | some onDisk => onDisk.layout == h.layout

/-- Result of build-time FFI header digest verification. -/
inductive HeaderBuildDecision where
  | admitted
  | refusedUnreadable (headerRef : String) (path : String)
  | refusedDigestChanged (headerRef : String) (path : String)
      (checked : String) (measured : String)
  deriving DecidableEq, Repr

/-- Fail-closed build-time verification of every checked FFI header recorded in
an `FfiCertificate` against the on-disk file the C compiler will `#include`. -/
def admitBuildHeaders : List CheckedHeader → DiskView → HeaderBuildDecision
  | [], _ => .admitted
  | h :: rest, disk =>
    match disk h.resolvedPath with
    | none => .refusedUnreadable h.headerRef h.resolvedPath
    | some onDisk =>
      if onDisk.measuredSha256 == h.checkedSha256 then
        admitBuildHeaders rest disk
      else
        .refusedDigestChanged h.headerRef h.resolvedPath h.checkedSha256 onDisk.measuredSha256

/-- Build admission succeeds iff every checked header is readable on disk and
has exact SHA-256 agreement with the certificate's checked digest. -/
theorem admitBuildHeaders_iff (headers : List CheckedHeader) (disk : DiskView) :
    admitBuildHeaders headers disk = .admitted ↔
      ∀ h ∈ headers, ∃ onDisk, disk h.resolvedPath = some onDisk ∧
        onDisk.measuredSha256 = h.checkedSha256 := by
  induction headers with
  | nil =>
    simp [admitBuildHeaders]
  | cons h rest ih =>
    constructor
    · intro hadmit
      unfold admitBuildHeaders at hadmit
      cases hdisk : disk h.resolvedPath with
      | none =>
        rw [hdisk] at hadmit
        cases hadmit
      | some onDisk =>
        simp only [hdisk] at hadmit
        by_cases heq : (onDisk.measuredSha256 == h.checkedSha256) = true
        · simp only [heq, ↓reduceIte] at hadmit
          intro x hx
          rcases List.mem_cons.mp hx with rfl | hmem
          · exact ⟨onDisk, hdisk, eq_of_beq heq⟩
          · exact (ih.mp hadmit) x hmem
        · simp only [heq] at hadmit
          cases hadmit
    · intro hall
      have hhead := hall h (List.mem_cons_self)
      rcases hhead with ⟨onDisk, hdisk, hsha⟩
      unfold admitBuildHeaders
      rw [hdisk]
      have hbeq : (onDisk.measuredSha256 == h.checkedSha256) = true := beq_iff_eq.mpr hsha
      simp only [hbeq, ↓reduceIte]
      exact ih.mpr (fun x hx => hall x (List.mem_cons_of_mem h hx))

/-- Unmodified headers (every checked header present on disk with its exact
checked SHA-256) are admitted at build time. -/
theorem unmodified_headers_admitted (headers : List CheckedHeader) (disk : DiskView)
    (hunmod : ∀ h ∈ headers, ∃ onDisk, disk h.resolvedPath = some onDisk ∧
      onDisk.measuredSha256 = h.checkedSha256) :
    admitBuildHeaders headers disk = .admitted :=
  (admitBuildHeaders_iff headers disk).mpr hunmod

/-- A missing or unreadable header on disk is refused fail-closed at build time. -/
theorem missing_header_refused (headers : List CheckedHeader) (disk : DiskView)
    (h : CheckedHeader) (hmem : h ∈ headers)
    (hmiss : disk h.resolvedPath = none) :
    admitBuildHeaders headers disk ≠ .admitted := by
  intro hadmit
  rcases (admitBuildHeaders_iff headers disk).mp hadmit h hmem with ⟨onDisk, hdisk, _⟩
  rw [hmiss] at hdisk
  cases hdisk

/-- Any header whose on-disk SHA-256 changed after checking is refused
fail-closed at build time, regardless of whether its layout is unchanged. -/
theorem layout_preserving_edit_refused (headers : List CheckedHeader) (disk : DiskView)
    (h : CheckedHeader) (hmem : h ∈ headers) (onDisk : OnDiskHeader)
    (hdisk : disk h.resolvedPath = some onDisk)
    (_hlayout : onDisk.layout = h.layout)
    (hdiff : onDisk.measuredSha256 ≠ h.checkedSha256) :
    admitBuildHeaders headers disk ≠ .admitted := by
  intro hadmit
  rcases (admitBuildHeaders_iff headers disk).mp hadmit h hmem with ⟨onDisk', hdisk', hsha⟩
  rw [hdisk] at hdisk'
  injection hdisk' with hEq
  subst hEq
  exact hdiff hsha

/-- Strict strengthening over `_Static_assert`-only binding: a layout-preserving
edit that changes the digest passes `staticAssertsPass` yet is refused by
`admitBuildHeaders`. -/
theorem static_asserts_pass_but_digest_refused (headers : List CheckedHeader) (disk : DiskView)
    (h : CheckedHeader) (hmem : h ∈ headers) (onDisk : OnDiskHeader)
    (hdisk : disk h.resolvedPath = some onDisk)
    (hlayout : onDisk.layout = h.layout)
    (hdiff : onDisk.measuredSha256 ≠ h.checkedSha256) :
    staticAssertsPass h disk = true ∧ admitBuildHeaders headers disk ≠ .admitted := by
  refine ⟨?_, layout_preserving_edit_refused headers disk h hmem onDisk hdisk hlayout hdiff⟩
  unfold staticAssertsPass
  rw [hdisk]
  exact beq_iff_eq.mpr hlayout

-- Non-vacuity witnesses

private def sampleLayout : LayoutFacts :=
  { structSize := 24, listedOffsets := [("len", 0), ("flags", 4), ("id", 8), ("valid", 16)] }

private def sampleChecked : CheckedHeader :=
  { headerRef := "qr_packet.h"
    resolvedPath := "/build/qr_packet.h"
    checkedSha256 := "sha256:aaaa"
    layout := sampleLayout }

private def diskUnmodified : DiskView :=
  fun p => if p == "/build/qr_packet.h"
    then some { measuredSha256 := "sha256:aaaa", layout := sampleLayout }
    else none

private def diskLayoutPreservingEdit : DiskView :=
  fun p => if p == "/build/qr_packet.h"
    then some { measuredSha256 := "sha256:bbbb", layout := sampleLayout }
    else none

private def diskRemoved : DiskView :=
  fun _ => none

/-- Witness: unmodified header is admitted. -/
theorem witness_unmodified_admitted :
    admitBuildHeaders [sampleChecked] diskUnmodified = .admitted := rfl

/-- Witness: layout-preserving edit passes `_Static_assert`s but is refused by digest check. -/
theorem witness_layout_preserving_edit_refused :
    staticAssertsPass sampleChecked diskLayoutPreservingEdit = true ∧
    admitBuildHeaders [sampleChecked] diskLayoutPreservingEdit =
      .refusedDigestChanged "qr_packet.h" "/build/qr_packet.h" "sha256:aaaa" "sha256:bbbb" :=
  ⟨rfl, rfl⟩

/-- Witness: missing header on disk is refused as unreadable. -/
theorem witness_missing_header_refused :
    admitBuildHeaders [sampleChecked] diskRemoved =
      .refusedUnreadable "qr_packet.h" "/build/qr_packet.h" := rfl

end QCore.FfiHeaderBuildIdentity
