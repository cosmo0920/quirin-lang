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

import QCore.CopyBindSocketShape

-- Card `COPY-BIND-SOCKET-SHAPE-COLLISION`: the copy bind and the socket
-- creation form told apart by a token, whatever route a module reaches.

-- The reader half: the socket reader and the copy reader claim disjoint,
-- covering sets of sources.
#print axioms QCore.CopyBindSocketShape.the_readers_claim_disjoint_sources
#print axioms QCore.CopyBindSocketShape.every_source_is_claimed_by_exactly_one_reader
#print axioms QCore.CopyBindSocketShape.a_transport_word_is_never_a_copy_source

-- The module half: a created word is bound nowhere, so no reader on any route
-- resolves it, and no route admits a creation as a copy.
#print axioms QCore.CopyBindSocketShape.a_created_word_is_never_bound
#print axioms QCore.CopyBindSocketShape.no_reader_resolves_a_created_word
#print axioms QCore.CopyBindSocketShape.whatever_the_route_a_creation_is_never_an_admitted_copy

-- The measured collision is refused, and a socket program is not (non-vacuity).
#print axioms QCore.CopyBindSocketShape.binding_a_created_word_is_refused
#print axioms QCore.CopyBindSocketShape.a_socket_program_passes
