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

import QCore.SourceLocationBuiltins
import QCore.Vectors.SourceLocationBuiltinsVectors

-- Card `CONF-08` (`CONF-GATEWAY-FILE-TRANSPORT`): `__builtin_FILE` and
-- `__builtin_FILE_NAME` answered from the compile-task identity. Model of
-- `qcore_c_gateway::legacy_c::source_location`; the decision is bound to Rust
-- by `crates/qcore-c-gateway/tests/vectors/source_location_builtins.vectors.json`.

#print axioms QCore.SourceLocationBuiltins.unmapped_file_is_wrong
#print axioms QCore.SourceLocationBuiltins.mapped_answer_is_spelled
#print axioms QCore.SourceLocationBuiltins.last_component_of_bare
#print axioms QCore.SourceLocationBuiltins.answer_spelling_without_file_name_only
#print axioms QCore.SourceLocationBuiltins.answered_agrees_with_direct
#print axioms QCore.SourceLocationBuiltins.file_name_only_with_directory_is_answered
#print axioms QCore.SourceLocationBuiltins.both_builtins_with_directory_are_refused
#print axioms QCore.SourceLocationBuiltins.presumed_elsewhere_is_refused
#print axioms QCore.SourceLocationBuiltins.anonymous_text_is_refused
#print axioms QCore.SourceLocationBuiltins.answered_requires_every_check
#print axioms QCore.SourceLocationBuiltins.declared_file_admits_only_when_answered
#print axioms QCore.SourceLocationBuiltins.historical_exemption_only_on_historical
#print axioms QCore.SourceLocationBuiltins.stdin_line_disagrees_with_direct
#print axioms QCore.SourceLocationBuiltins.stdin_column_disagrees_with_direct
#print axioms QCore.SourceLocationBuiltins.stdin_coordinate_agrees_iff
#print axioms QCore.SourceLocationBuiltins.marked_copy_line_agrees_with_direct
#print axioms QCore.SourceLocationBuiltins.marked_copy_line_witness_agrees
#print axioms QCore.SourceLocationBuiltins.column_is_refused
#print axioms QCore.SourceLocationBuiltins.column_admitted_only_on_historical
#print axioms QCore.SourceLocationBuiltins.line_on_anonymous_is_refused
#print axioms QCore.SourceLocationBuiltins.line_admitted_only_by_marked_copy_or_historical
#print axioms QCore.SourceLocationBuiltins.line_with_marked_copy_is_answered
#print axioms QCore.SourceLocationBuiltins.unmarked_line_is_refused
#print axioms QCore.SourceLocationBuiltins.answered_has_no_coordinate
#print axioms QCore.SourceLocationBuiltins.answered_by_copy_has_no_coordinate
#print axioms QCore.SourceLocationBuiltins.remap_shift_coord_inverse
#print axioms QCore.SourceLocationBuiltins.direct_keeps_the_presumed_name
#print axioms QCore.SourceLocationBuiltins.the_map_alone_turns_the_rewrite_on
#print axioms QCore.SourceLocationBuiltins.the_gateway_keeps_the_rewrite_off
#print axioms QCore.SourceLocationBuiltins.no_file_reproducible_wins
#print axioms QCore.SourceLocationBuiltins.processed_answered_agrees_with_direct
#print axioms QCore.SourceLocationBuiltins.the_map_alone_disagrees_with_direct
#print axioms QCore.SourceLocationBuiltins.one_presumed_covers
#print axioms QCore.SourceLocationBuiltins.answered_by_copy_requires_every_check
#print axioms QCore.SourceLocationBuiltins.copied_answered_agrees_with_direct
#print axioms QCore.SourceLocationBuiltins.answered_by_marked_copy_requires_every_check
#print axioms QCore.SourceLocationBuiltins.marked_copy_answered_agrees_with_direct
#print axioms QCore.SourceLocationBuiltins.several_presumed_files_with_untransportable_are_refused
#print axioms QCore.SourceLocationBuiltins.without_a_copy_only_the_map_answers
#print axioms QCore.SourceLocationBuiltins.mapped_units_keep_standard_input
#print axioms QCore.SourceLocationBuiltins.the_walk_stays_inside_the_root
#print axioms QCore.SourceLocationBuiltins.one_level_fewer_leaves_the_root
#print axioms QCore.SourceLocationBuiltins.processed_copied_agrees_with_direct
#print axioms QCore.SourceLocationBuiltins.processed_marked_copy_agrees_with_direct
#print axioms QCore.Vectors.SourceLocationBuiltinsVectors.decide_vectors_hold
#print axioms QCore.Vectors.SourceLocationBuiltinsVectors.decide_vectors_count
#print axioms QCore.Vectors.SourceLocationBuiltinsVectors.escape_levels_vectors_hold
#print axioms QCore.Vectors.SourceLocationBuiltinsVectors.escape_levels_vectors_count
