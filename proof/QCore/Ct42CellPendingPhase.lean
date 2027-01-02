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

/-!
# Card `CT42-CELL-PENDING-PHASE`: fail-closed refusal of surviving pending-connect phases

Formalizes the fail-closed conformance boundary for `CT42-CELL-PENDING-PHASE`,
corresponding to:

* `crates/qcore-core/src/socket_footprint.rs` (`derive_cells_of_admitted`,
  `SocketCellError::SurvivingPendingConnect`),
* `crates/qcore-c-gateway/tests/ct42_cell_pending_phase.rs` (non-blocking
  `connect` / `EINPROGRESS` custody controls and protocol-cell derivation
  controls).

## What this module proves

1. **Protocol-cell derivation boundary (`deriveFinal`)**:
   - `QCore.SocketFootprint.run` tracks queued `(listener, client)` pairs in
     `s.pending`. Without a post-walk check, a program with a surviving pending
     `connect` (no matching `accept`) leaves `client` and `listener` in distinct
     singleton cells, which `QCore.SocketCellRoute.question` would judge
     `.disjoint`.
   - `deriveFinal` refuses any final state with non-empty `s.pending` as
     `.error (.survivingPendingConnect listener client)`.
   - Every admitted `deriveFinal` outcome has `s'.pending = []`, while an
     unaccepted connect program is refused fail-closed (`unaccepted_connect_program_refused`),
     and a completed connect+accept program is admitted with `client` and
     `server` sharing one protocol cell (`accepted_connect_program_admitted_and_shared_cell`).

2. **Non-blocking connect / socket phase custody boundary (`SocketPhase`, `verdictOfExit`)**:
   - Across a non-blocking `connect` (`EINPROGRESS`), a socket left open in an
     unmodeled pending-connect phase (or any other open phase) is never certified
     `Safe` (`surviving_pending_phase_never_safe`, `open_phase_never_safe`).
   - An uncontracted `connect` fails closed to `Unknown` regardless of whether
     the socket is later closed (`uncontracted_connect_never_safe`).
   - A contracted flow that checks acquisition (`>= 0`) and closes the socket on
     every branch (connected, pending-then-closed, and failed-and-closed)
     certifies `Safe` (`closed_connected_and_failed_phases_safe`).
   - Branch join is `Safe` if and only if both branches are `Safe`
     (`branch_join_safe_iff_both_safe`), so leaving the socket open on a single
     pending-connect branch makes the whole function non-`Safe`.
-/

namespace QCore.Ct42CellPendingPhase

open QCore.DisjointFootprint
open QCore.SocketFootprint
open QCore.SocketCellRoute

/-! ## 1. Protocol-cell derivation refusal for surviving pending connects -/

/-- Errors returned by the guarded protocol-cell derivation `deriveFinal`. -/
inductive DerivationError where
  /-- An unresolved `connect` or unqueued `accept` rejected inside `step`. -/
  | unpairedStep
  /-- A queued `(listener, client)` connect that survived without a matching
      `accept` at the end of the program (`SocketCellError::SurvivingPendingConnect`). -/
  | survivingPendingConnect (listener client : String)
  deriving DecidableEq, Repr

/-- Guarded protocol-cell derivation: runs `SocketFootprint.run` and refuses
    fail-closed whenever any pending connect survives in `s'.pending`. -/
def deriveFinal (s : State) (stmts : List Statement) : Except DerivationError State :=
  match run s stmts with
  | none => .error .unpairedStep
  | some s' =>
      match s'.pending with
      | [] => .ok s'
      | (listener, client) :: _ => .error (.survivingPendingConnect listener client)

/-- Any surviving pending connect is refused fail-closed by `deriveFinal`. -/
theorem surviving_pending_connect_refused (s s' : State) (stmts : List Statement)
    (listener client : String) (rest : List (String × String))
    (hRun : run s stmts = some s')
    (hPending : s'.pending = (listener, client) :: rest) :
    deriveFinal s stmts = .error (.survivingPendingConnect listener client) := by
  simp [deriveFinal, hRun, hPending]

/-- Every state admitted by `deriveFinal` has an empty pending-connect queue. -/
theorem admitted_derivation_has_no_surviving_pending (s s' : State) (stmts : List Statement)
    (hOk : deriveFinal s stmts = .ok s') :
    s'.pending = [] := by
  unfold deriveFinal at hOk
  cases hRun : run s stmts with
  | none => simp [hRun] at hOk
  | some st =>
      rw [hRun] at hOk
      cases hPend : st.pending with
      | nil =>
          simp [hPend] at hOk
          subst hOk
          exact hPend
      | cons head tail =>
          simp [hPend] at hOk

/-- A program with a surviving pending connect (no `accept` consumes it). -/
def survivingPendingProgram : List Statement :=
  [ .create "listener",
    .create "client",
    .connect "client" (some "listener") ]

/-- A completed stream connection program (`connect` paired by `accept`). -/
def acceptedConnectionProgram : List Statement :=
  [ .create "listener",
    .create "client",
    .connect "client" (some "listener"),
    .accept "server" "listener" ]

/-- Non-vacuity: the unguarded `run` alone returns `some s'` on
    `survivingPendingProgram` and assigns distinct singleton cells to `client`
    and `listener` (which `question` judges `.disjoint`), whereas `deriveFinal`
    refuses it fail-closed as `survivingPendingConnect`. -/
theorem unaccepted_connect_program_refused :
    deriveFinal State.initial survivingPendingProgram
      = .error (.survivingPendingConnect "listener" "client") ∧
    (run State.initial survivingPendingProgram).map (fun s => question s "client" "listener")
      = some (some .disjoint) := by
  exact ⟨rfl, rfl⟩

/-- Positive control: once `accept` drains the pending connect, `deriveFinal`
    succeeds with `pending = []`, refuses `disjoint client server` as
    `sharedProtocolCell`, and admits `disjoint client listener`. -/
theorem accepted_connect_program_admitted_and_shared_cell :
    ∃ s',
      deriveFinal State.initial acceptedConnectionProgram = .ok s' ∧
      s'.pending = [] ∧
      question s' "client" "server" = some (.refused .sharedProtocolCell) ∧
      question s' "client" "listener" = some .disjoint := by
  exact ⟨⟨[("server", 1), ("client", 1), ("listener", 0)], [], 2⟩, rfl, rfl, rfl, rfl⟩

/-! ## 2. Non-blocking connect / socket-phase custody boundary -/

/-- Lifecycle phase of a socket descriptor at function exit across a
    non-blocking `connect` (`EINPROGRESS`) flow. -/
inductive SocketPhase where
  /-- Acquisition failed (`fd < 0`); no live descriptor is held. -/
  | unopened
  /-- Descriptor acquired (`fd >= 0`), not yet connected or closed. -/
  | openFresh
  /-- Non-blocking `connect` returned `-1` with `EINPROGRESS`; unmodeled
      pending-connect phase still holding an open descriptor. -/
  | pendingConnect
  /-- `connect` succeeded immediately; descriptor still open. -/
  | connected
  /-- `connect` failed with a hard error; descriptor still open. -/
  | connectFailed
  /-- Descriptor explicitly closed (`close(fd)`) on this path. -/
  | closed
  deriving DecidableEq, Repr

/-- Whether `connect` carries a resource contract in the analysis environment. -/
inductive ContractCoverage where
  | contracted
  | uncontracted
  deriving DecidableEq, Repr

/-- Three-value verdict for the socket custody boundary (`Safe < Unknown < Unsafe`). -/
inductive PhaseVerdict where
  | safe
  | unknown
  | unsafeVerdict
  deriving DecidableEq, Repr

/-- Fail-closed verdict at function exit for a single branch. -/
def verdictOfExit (cov : ContractCoverage) (phase : SocketPhase) : PhaseVerdict :=
  match cov, phase with
  | .uncontracted, _ => .unknown
  | .contracted, .unopened => .safe
  | .contracted, .closed => .safe
  | .contracted, .openFresh => .unsafeVerdict
  | .contracted, .pendingConnect => .unsafeVerdict
  | .contracted, .connected => .unsafeVerdict
  | .contracted, .connectFailed => .unsafeVerdict

/-- Fail-closed lattice join across control-flow branches (`safe < unknown < unsafeVerdict`). -/
def joinVerdict : PhaseVerdict → PhaseVerdict → PhaseVerdict
  | .unsafeVerdict, _ => .unsafeVerdict
  | _, .unsafeVerdict => .unsafeVerdict
  | .unknown, _ => .unknown
  | _, .unknown => .unknown
  | .safe, .safe => .safe

/-- Transition modeling an explicit `close(fd)` on an open socket phase. -/
def closeSocket : SocketPhase → SocketPhase
  | .unopened => .unopened
  | .openFresh => .closed
  | .pendingConnect => .closed
  | .connected => .closed
  | .connectFailed => .closed
  | .closed => .closed

/-- An uncontracted `connect` always fails closed to `Unknown` (never `Safe`),
    regardless of the socket phase at exit. -/
theorem uncontracted_connect_never_safe (phase : SocketPhase) :
    verdictOfExit .uncontracted phase = .unknown ∧
    verdictOfExit .uncontracted phase ≠ .safe := by
  cases phase <;> simp [verdictOfExit]

/-- A surviving unmodeled pending-connect phase (`EINPROGRESS` without close)
    is never certified `Safe` under any contract coverage. -/
theorem surviving_pending_phase_never_safe (cov : ContractCoverage) :
    verdictOfExit cov .pendingConnect ≠ .safe := by
  cases cov <;> simp [verdictOfExit]

/-- Any non-closed open socket phase (fresh, pending-connect, connected, or
    connect-failed) is never certified `Safe`. -/
theorem open_phase_never_safe (cov : ContractCoverage) (phase : SocketPhase)
    (hNotUnopened : phase ≠ .unopened) (hNotClosed : phase ≠ .closed) :
    verdictOfExit cov phase ≠ .safe := by
  cases cov <;> cases phase <;> simp_all [verdictOfExit]

/-- Branch join is `Safe` if and only if both branches are `Safe`. -/
theorem branch_join_safe_iff_both_safe (v1 v2 : PhaseVerdict) :
    joinVerdict v1 v2 = .safe ↔ v1 = .safe ∧ v2 = .safe := by
  cases v1 <;> cases v2 <;> simp [joinVerdict]

/-- Positive control: when `connect` is contracted, closing the socket on the
    connected, pending-connect, and failed-connect branches (plus the `fd < 0`
    unopened branch) certifies `Safe` across the joined control flow. -/
theorem closed_connected_and_failed_phases_safe :
    joinVerdict
      (joinVerdict
        (verdictOfExit .contracted .unopened)
        (verdictOfExit .contracted (closeSocket .connected)))
      (joinVerdict
        (verdictOfExit .contracted (closeSocket .pendingConnect))
        (verdictOfExit .contracted (closeSocket .connectFailed)))
      = .safe := by
  decide

/-- Direct contrast: leaving the socket open on the pending-connect branch
    makes the joined verdict non-`Safe` (`unsafeVerdict`), even when the unopened,
    connected, and hard-failure branches all handle the descriptor cleanly. -/
theorem pending_vs_closed_contrast :
    joinVerdict
      (joinVerdict
        (verdictOfExit .contracted .unopened)
        (verdictOfExit .contracted (closeSocket .connected)))
      (joinVerdict
        (verdictOfExit .contracted .pendingConnect)
        (verdictOfExit .contracted (closeSocket .connectFailed)))
      = .unsafeVerdict ∧
    joinVerdict
      (joinVerdict
        (verdictOfExit .contracted .unopened)
        (verdictOfExit .contracted (closeSocket .connected)))
      (joinVerdict
        (verdictOfExit .contracted (closeSocket .pendingConnect))
        (verdictOfExit .contracted (closeSocket .connectFailed)))
      = .safe := by
  exact ⟨rfl, rfl⟩

end QCore.Ct42CellPendingPhase
