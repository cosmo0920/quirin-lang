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
# Fail-closed refusal for returning an already-consumed pointer

Models the return-site transfer (`EscapeIfOwned`) for a single resolved,
identity-derived pointer binding whose target site was already consumed by a
callee (`status == ESCAPED`), without being published in a container or
forget-marked by `ElementsReleased`:

1. **Consumed return refuses, never accuses or certifies:** returning a
   purely `escaped` (non-published, non-forget-marked) object yields
   `refuseUnknown` (not `accuseConflict`, not `transferSafe`).
2. **Dangling / forget-marked / released returns stay accused:** returning a
   `released` or `forgetMarked` object still yields `accuseConflict`.
3. **Call-site double-consumption stays accused:** passing an `escaped`
   object to a `resource_consumed` call argument (`ActionSite.consumedArg`)
   still yields `accuseConflict`.
4. **Live returns still transfer ownership:** returning a `live` object
   still yields `transferSafe`.
-/

namespace QCore.ConsumedReturnRefusal

/-- Whether the escape action occurs at a `return` statement (`EscapeIfOwned`)
or at an explicit `resource_consumed` call argument. -/
inductive ActionSite where
  | returnStmt
  | consumedArg
  deriving DecidableEq, Repr

/-- Abstract custody status of a resolved target site. -/
inductive SiteStatus where
  | live
  | escaped
  | released
  | contained
  | mixed
  deriving DecidableEq, Repr

/-- Classification of the escape action on one resolved identity site. -/
inductive Outcome where
  | transferSafe
  | refusePublished
  | refuseConsumedReturn
  | accuseConflict
  deriving DecidableEq, Repr

/-- Classify an escape action on a single resolved, identity-derived site. -/
def classifyEscape
    (site : ActionSite)
    (status : SiteStatus)
    (published : Bool)
    (forgetMarked : Bool) : Outcome :=
  if published then
    .refusePublished
  else
    match site, status, forgetMarked with
    | .returnStmt, .escaped, false => .refuseConsumedReturn
    | _, .live, _ => .transferSafe
    | _, _, _ => .accuseConflict

/-- **Consumed return refuses fail-closed:** returning an already-consumed,
non-published, non-forget-marked object refuses (`refuseConsumedReturn`),
never accusing `accuseConflict` and never certifying `transferSafe`. -/
theorem consumed_return_refuses_not_accuses :
    classifyEscape .returnStmt .escaped false false = .refuseConsumedReturn := by
  rfl

/-- **No false Safe:** `refuseConsumedReturn` is never `transferSafe`, and
any `escaped` site never yields `transferSafe` regardless of action site or
flags. -/
theorem escaped_never_transfers_safe
    (site : ActionSite) (published forgetMarked : Bool) :
    classifyEscape site .escaped published forgetMarked ≠ .transferSafe := by
  cases published <;> cases site <;> cases forgetMarked <;> decide

/-- **Forget-marked returns stay accused:** returning a drained /
forget-marked object (e.g. `ElementsReleased`) still yields `accuseConflict`. -/
theorem forget_marked_return_accuses :
    classifyEscape .returnStmt .escaped false true = .accuseConflict := by
  rfl

/-- **Released returns stay accused:** returning a freed object still yields
`accuseConflict`. -/
theorem released_return_accuses (forgetMarked : Bool) :
    classifyEscape .returnStmt .released false forgetMarked = .accuseConflict := by
  cases forgetMarked <;> rfl

/-- **Consumed-argument double-consumption stays accused:** passing an
already-consumed object to a `resource_consumed` parameter still yields
`accuseConflict`. -/
theorem consumed_arg_double_consume_accuses (forgetMarked : Bool) :
    classifyEscape .consumedArg .escaped false forgetMarked = .accuseConflict := by
  cases forgetMarked <;> rfl

/-- **Published objects keep their publication refusal:** a published site
always yields `refusePublished` on both return and consumed-argument sites. -/
theorem published_keeps_publication_refusal
    (site : ActionSite) (status : SiteStatus) (forgetMarked : Bool) :
    classifyEscape site status true forgetMarked = .refusePublished := by
  rfl

/-- **Live ownership transfer preserved:** a non-published `live` site still
transfers ownership (`transferSafe`). -/
theorem live_transfers_safe (site : ActionSite) (forgetMarked : Bool) :
    classifyEscape site .live false forgetMarked = .transferSafe := by
  cases site <;> cases forgetMarked <;> rfl

end QCore.ConsumedReturnRefusal
