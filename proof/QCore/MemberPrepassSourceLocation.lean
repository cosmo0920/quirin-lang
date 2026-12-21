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

import QCore.OpCallbacks
import QCore.SourceLocationBuiltins

/-!
# The pre-pass fallback text and the source-location admission (card CONF-16)

Tracker `MEMBER-PREPASS-SOURCE-LOCATION-FALLBACK`, gateway rule 12n (amended in
place) and rule 31's record graph. Abstract rule theorems, not an extraction
of the Rust analyzer (`crates/qcore-audit/src/member_prepass.rs`:
`read_unit_text`, `fallback_route`, `names_source_location_builtin`;
`crates/qcore-audit/src/outer_selection.rs`: `read_graph`).

The member pre-pass and the outer selection's record graph read a unit through
the gateway's own preprocessing, which applies the source-location admission
(rule 11ab, `QCore.SourceLocationBuiltins.admission`). Where the gateway does
not read the unit, they fall back to the unit's own `-E -P` text, read as an
anonymous text by a frontend on standard input, which answers a deferred
source-location builtin from that text's coordinates or with `<stdin>`
(`QCore.SourceLocationBuiltins.stdin_line_disagrees_with_direct`). The
fallback now refuses a text that names one (`route`), so:

* **the fallback reads only what the gateway would admit**: a text the
  fallback reads holds no occurrence, so the gateway's admission of it as an
  anonymous text is `noOccurrence` (`own_text_is_admitted_by_the_gateway`);
* **it never reads what the gateway refuses**
  (`fallback_never_reads_what_the_gateway_refuses`);
* **a refused unit is unread**: it opens every member of the run
  (`a_refused_fallback_keeps_the_member_open`) and its loader reaches every
  record (`a_refused_fallback_reaches_every_record`).

The scan premise `f.occurs = true → names = true` is the Rust substring test:
it is true of every text in which the gateway's identifier scan finds an
occurrence, literals and longer identifiers included. `route` is bound to
`member_prepass::fallback_route` by the `decision-vectors/1` rows of
`crates/qcore-audit/tests/vectors/member_prepass_source_location.vectors.json`.
-/

namespace QCore.MemberPrepassSourceLocation

open QCore.SourceLocationBuiltins (Facts InputClass Decision admission admits)
open QCore.OpCallbacks (Closure UnitReading runClosure)

/-- `member_prepass::FallbackRoute`. -/
inductive Route where
  | gateway
  | ownText
  | refused
  deriving DecidableEq, Repr

/-- `member_prepass::fallback_route`: the gateway's reading when it read the
unit, otherwise the own text unless it names a source-location builtin. -/
def route (gatewayRead namesSourceLocation : Bool) : Route :=
  if gatewayRead then .gateway
  else if namesSourceLocation then .refused
  else .ownText

/-- The own-text route is taken only when the gateway did not read the unit
and the text names no source-location builtin. -/
theorem own_text_route_iff (g n : Bool) :
    route g n = .ownText ↔ g = false ∧ n = false := by
  cases g <;> cases n <;> simp [route]

/-- **A fallback text naming a builtin is refused.** -/
theorem a_named_builtin_is_refused : route false true = .refused := rfl

/-- **The fallback reads only what the gateway would admit**: read as an
anonymous text, a text the fallback reads holds no occurrence, so the
gateway's admission answers `noOccurrence`. -/
theorem own_text_is_admitted_by_the_gateway {g n : Bool} {f : Facts}
    (hscan : f.occurs = true → n = true) (h : route g n = .ownText) :
    admission f = .noOccurrence ∧ admits (admission f) = true := by
  obtain ⟨_, hn⟩ := (own_text_route_iff g n).mp h
  have ho : f.occurs = false := by
    cases hf : f.occurs with
    | false => rfl
    | true => exact absurd (hscan hf) (by simp [hn])
  simp [admission, ho, admits]

/-- **The fallback never reads what the gateway refuses**: when the gateway's
admission refuses the text as an anonymous text, the fallback refuses it. -/
theorem fallback_never_reads_what_the_gateway_refuses {n : Bool} {f : Facts}
    (hscan : f.occurs = true → n = true) (hr : admits (admission f) = false) :
    route false n = .refused := by
  have ho : f.occurs = true := by
    cases hf : f.occurs with
    | true => rfl
    | false => simp [admission, hf, admits] at hr
  simp [route, hscan ho]

/-- An anonymous text holding an occurrence is refused on both readings. -/
theorem an_anonymous_occurrence_is_refused_on_both {n : Bool} {f : Facts}
    (hi : f.input = .anonymousText) (ho : f.occurs = true)
    (hscan : f.occurs = true → n = true) :
    admits (admission f) = false ∧ route false n = .refused :=
  ⟨QCore.SourceLocationBuiltins.anonymous_text_is_refused f hi ho,
   by simp [route, hscan ho]⟩

/-- What a unit contributes to the member pre-pass's run set: its facts'
closure on a route that reads it, nothing read (`none`) when refused. -/
def reading (r : Route) (read : Closure) : UnitReading :=
  match r with
  | .refused => none
  | .gateway | .ownText => some read

/-- **A refused fallback keeps the member open**: whatever the other units
read, the run set is open, so no row rests on a fact of the refused text. -/
theorem a_refused_fallback_keeps_the_member_open (read : Closure)
    (before after : List UnitReading) :
    runClosure (before ++ reading (route false true) read :: after) = .opened := by
  apply QCore.OpCallbacks.an_unread_unit_keeps_the_member_open
  simp [reading, route]

/-- A loader unit's record reach (`outer_record_graph::Reach`): every record,
or the tags its graph reaches. -/
inductive GraphReach where
  | all
  | records (tags : List String)
  deriving DecidableEq, Repr

/-- `outer_selection::read_graph` and its caller: an unread unit reaches every
record. -/
def graphReach (r : Route) (read : List String) : GraphReach :=
  match r with
  | .refused => .all
  | .gateway | .ownText => .records read

/-- **A refused fallback reaches every record.** -/
theorem a_refused_fallback_reaches_every_record (read : List String) :
    graphReach (route false true) read = .all := rfl

/-- The gateway route is unchanged by the card: it is taken whenever the
gateway read the unit, whatever the text names. -/
theorem the_gateway_route_is_unchanged (n : Bool) : route true n = .gateway := rfl

end QCore.MemberPrepassSourceLocation
