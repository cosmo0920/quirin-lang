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

import QCore.CustodyTrait

#print axioms QCore.CustodyTrait.pick_ok_cases
#print axioms QCore.CustodyTrait.resolveItem_ok
#print axioms QCore.CustodyTrait.resolveAll_ok
#print axioms QCore.CustodyTrait.resolve_ok_sound
#print axioms QCore.CustodyTrait.override_admitted_only_for_marked
#print axioms QCore.CustodyTrait.sealed_override_refused
#print axioms QCore.CustodyTrait.required_item_supplied
#print axioms QCore.CustodyTrait.missing_required_item_invalidates
#print axioms QCore.CustodyTrait.marked_default_applies
#print axioms QCore.CustodyTrait.every_resolved_impl_is_lawful
#print axioms QCore.CustodyTrait.soundness_for_every_lawful_impl
#print axioms QCore.CustodyTrait.resolved_kept_parameter_is_retained
#print axioms QCore.CustodyTrait.a_safe_path_never_releases_kept_data
#print axioms QCore.CustodyTrait.registration_controls
#print axioms QCore.CustodyTrait.instance_registry_defaults_are_lawful
#print axioms QCore.CustodyTrait.instance_registry_impls_resolve
#print axioms QCore.CustodyTrait.instance_registry_sealed_override_refused
#print axioms QCore.CustodyTrait.instance_registry_missing_item_refused
#print axioms QCore.CustodyTrait.override_needs_an_opening
#print axioms QCore.CustodyTrait.sealed_supply_closes_nothing
#print axioms QCore.CustodyTrait.sealed_override_closes
#print axioms QCore.CustodyTrait.override_sets_the_value
#print axioms QCore.CustodyTrait.no_override_of_a_sealed_item
#print axioms QCore.CustodyTrait.sealed_then_overridden_is_refused
#print axioms QCore.CustodyTrait.the_later_open_layer_wins
#print axioms QCore.CustodyTrait.a_sealed_trait_item_is_refused
#print axioms QCore.CustodyTrait.injectedClauses_dropNotes
#print axioms QCore.CustodyTrait.notes_are_inert
#print axioms QCore.CustodyTrait.injections_keep_the_lowering
#print axioms QCore.CustodyTrait.injected_clause_is_loaded
