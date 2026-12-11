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

import QCore.SocketCellRoute

/-! CT42 case-bound proof leg (card `CTP-4`, route (b) — sequential socket
protocol-cell derivation binding).

CT42's scenario is "Two descriptors share an underlying logical state", expected
"Preserve shared protocol-cell identity". In `CT42/case.qr`:
- `let listener = tcp; bind listener; listen listener;`
- `let client = tcp; connect client listener; let server = accept listener;`
- `disjoint client server;` — refused at `Q664` (`SharedProtocolCell`) because
  `client` and `server` share the accepted connection's derived protocol cell.

**Scope boundary.** Covers the connection-cell reading (`CT42-CELL-ROUTE`,
wave 39) over one flat single-threaded sequence; dup-like aliasing over one
open description (`CT42-CELL-DUP-SOURCE`) and the C-twin arm
(`CT-CTWIN-DESCRIPTOR`) remain outside scope. -/
namespace QCore.Ct42SharedProtocolCell

open QCore.DisjointFootprint
open QCore.SocketFootprint
open QCore.SocketCellRoute

def digestSeed : Nat := 1469598103934665603
def digestMul : Nat := 1000003
def digestMod : Nat := 2 ^ 64

def mixNats (xs : List Nat) : Nat :=
  xs.foldl (fun acc x => (acc * digestMul + x + 1) % digestMod) digestSeed

def mixStr (s : String) : Nat :=
  mixNats (s.toList.map Char.toNat)

def encodeStatement : Statement → Nat
  | .create name => mixNats [1, mixStr name]
  | .connect client none => mixNats [2, mixStr client]
  | .connect client (some listener) => mixNats [2, mixStr client, mixStr listener]
  | .accept binding listener => mixNats [3, mixStr binding, mixStr listener]

def mixCt42 (program : List Statement) (left right : String) : Nat :=
  mixNats (program.map encodeStatement ++ [mixStr left, mixStr right])

/-- The connection-building statements derived from `CT42/case.qr`. -/
def ct42Program : List Statement :=
  [ .create "listener",
    .create "client",
    .connect "client" (some "listener"),
    .accept "server" "listener" ]

/-- Transcription pin cross-checked by `compiler/tests/proof_leg_digests.rs`. -/
theorem ct42_cell_digest : mixCt42 ct42Program "client" "server" = 15347347565149455319 := by decide

/-- Asking `disjoint client server;` on `CT42/case.qr`'s derived cell state is
refused as `sharedProtocolCell`. -/
theorem ct42_accepted_pair_is_refused :
    (run State.initial ct42Program).map (fun s => question s "client" "server")
      = some (some (.refused .sharedProtocolCell)) := by
  decide

/-- Symmetry: `disjoint server client;` gives the same refusal, by
`QCore.SocketCellRoute.the_question_is_symmetric`. -/
theorem ct42_reversed_question_is_refused :
    (run State.initial ct42Program).map (fun s => question s "server" "client")
      = some (some (.refused .sharedProtocolCell)) := by
  have hSym : ∀ s, question s "server" "client" = question s "client" "server" :=
    fun s => the_question_is_symmetric s "server" "client"
  simpa [hSym] using ct42_accepted_pair_is_refused

/-- The derived-cell projection stamps no `DeclaredProtocolCellIdentity`
premise (`CT42-CELL-DERIVED-PREMISE`). -/
theorem ct42_projection_stamps_no_declared_identity :
    (run State.initial ct42Program).map (fun s => carriesDeclaredIdentity (projection s.cells))
      = some false := by
  decide

/-- Control (`listener_question.qr`): `disjoint client listener;` is admitted
because the listener holds a distinct cell. -/
theorem ct42_listener_control_is_admitted :
    (run State.initial ct42Program).map (fun s => question s "client" "listener")
      = some (some .disjoint) := by
  decide

/-- Control (`two_connections.qr`): ends of two distinct accepted connections
hold distinct cells and are admitted. -/
theorem ct42_two_connections_control_is_admitted :
    Option.map (fun s => question s "client_a" "client_b")
      (run State.initial
        [ .create "listener",
          .create "client_a", .connect "client_a" (some "listener"), .accept "server_a" "listener",
          .create "client_b", .connect "client_b" (some "listener"), .accept "server_b" "listener" ])
      = some (some .disjoint) := by
  decide

/-- Control (`datagram_pair.qr`): two unpaired sockets hold distinct cells and
are admitted. -/
theorem ct42_datagram_pair_control_is_admitted :
    Option.map (fun s => question s "sender" "receiver")
      (run State.initial [.create "sender", .create "receiver"])
      = some (some .disjoint) := by
  decide

end QCore.Ct42SharedProtocolCell
