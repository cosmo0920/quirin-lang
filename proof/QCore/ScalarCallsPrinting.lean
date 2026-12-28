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
import QCore.ScalarCallsConstructs

/-! `print(EXPR);`, the line statements `print dec|hex X;` and `log LEVEL dec|hex X;`,
`flush;` and the `io` row in `QCore.ScalarCallsTyping` (card
SCALAR-CALLS-TYPE-SOUNDNESS): the decision that `scalar_calls_printing.vectors.json`
compares, which is an outcome and the lines the run wrote, and what goes wrong without
each rule. The theorems about every program are in `QCore.ScalarCallsTyping`:
`checked_program_is_sound`, `undeclared_output_cannot_happen` and `run_output`. -/
namespace QCore.ScalarCallsPrinting

open QCore.ScalarCallsTyping QCore.ScalarCallsConstructs
open QCore.ScalarCallsOutput (Line Event)

/-- The outcome of a run and its lines: those of a run that a fault or a bound ends are
lost. -/
structure Observed where
  outcome : Outcome
  output : List Event
  deriving DecidableEq, Repr

def written : Run Value → List Event
  | .ok (_, rest) => rest.output
  | .error (.raised _ rest) => rest.output
  | _ => []

/-- `decideModule`, and the lines of the run it decided. -/
def observe (c : Module) : Observed :=
  ⟨decideModule c,
    match check ⟨c.target, c.records⟩ c.program with
    | none => []
    | some tp =>
      match tp[c.entry]? with
      | none => []
      | some tf =>
        let args := supply c.arguments tf.sig.params
        if c.arguments.length = tf.sig.params.length ∧
            valuesAre ⟨c.target, c.records⟩ args tf.sig.params = true then
          written (run ⟨c.target, c.records⟩ tp c.entry args .route)
        else []⟩

theorem observe_never_stuck (c : Module) : (observe c).outcome ≠ .stuck :=
  (decideModule_never_stuck c).1

theorem written_quiet : ∀ {r : Run Value}, Quiet .route r → written r = []
  | .ok _, h => h
  | .error (.raised _ _), h => h
  | .error (.fault _), _ | .error .steps, _ | .error .calls, _ | .error .depth, _
  | .error .stuck, _ => rfl

/-- An entry whose row is there and does not list `io` has no output. -/
theorem observe_silent (c : Module) {fn : Function} (hf : c.program[c.entry]? = some fn)
    (undeclared : fn.row.permitsIo = false) : (observe c).output = [] := by
  simp only [observe]
  split
  · rfl
  · rename_i tp hc
    split
    · rfl
    · split
      · exact written_quiet (undeclared_output_cannot_happen hc hf undeclared _ .route)
      · rfl

/-! ## The rules are needed, and the statements are not vacuous -/

def printing (mayThrow : Bool) : Row := .listed mayThrow false true

/-- `half` prints its argument and then divides; `main` handles its error, prints
between, and flushes. -/
def report : List Function :=
  [⟨printing true, [i32, i32], i32,
      .ret [.line (.print .dec) (.slot 0)] (some (.binary .div (.slot 0) (.slot 1)))⟩,
    ⟨printing false, [i32], i32,
      .handle [.line (.log .info .hex) (.slot 0)] 0 (.cons (.int 7) (.cons (.slot 0) .nil)) true
        (.ret [.line (.print .dec) (.slot 1), .flush] (some (.slot 1)))
        (.ret [.line (.log .error .dec) (.bool false), .flush] (some (.neg (.int 1))))⟩]

/-- Lines come in the order the statements run, those of a callee in between, and
those before a raised error are kept. -/
theorem output_is_ordered_and_kept :
    observe ⟨none, [], report, 1, [2]⟩ = ⟨.value 3, [
        .text (some .info) [48, 120, 48, 48, 48, 48, 48, 48, 48, 50], .text none [55],
        .text none [51]]⟩ ∧
      observe ⟨none, [], report, 1, [0]⟩ = ⟨.value (-1), [
        .text (some .info) [48, 120, 48, 48, 48, 48, 48, 48, 48, 48], .text none [55],
        .text (some .error) [102, 97, 108, 115, 101]]⟩ ∧
      observe ⟨none, [], report, 0, [7, 0]⟩ = ⟨.raised .divisionByZero, [.text none [55]]⟩ := by
  decide

/-- Of a run that faults no line is left. -/
theorem a_fault_loses_the_output :
    observe ⟨none, [], [.fn [i32] i32 [.print (.slot 0)] (some (.binary .div (.int 1) (.slot 0)))],
        0, [0]⟩ = ⟨.fault .divisionByZero, []⟩ ∧
      observe ⟨none, [], [.fn [i32] i32 [.print (.slot 0)] (some (.binary .div (.int 1) (.slot 0)))],
        0, [1]⟩ = ⟨.value 1, [.number 1]⟩ := by decide

/-- Each form is `stuck` under a row that does not list `io`, in the function itself or
in a callee, and runs without the row. -/
theorem a_forbidden_print_gets_stuck :
    let one : TExpr := .int .i32 1
    let run := fun (tp : List TFunction) => outcome (run bare tp 0 [] .unlimited)
    let quiet : Row := .listed false false
    ([.print one, .line (.print .dec) one, .line (.log .warn .hex) one, .flush] : List TStmt).all
      fun s =>
        decide (run [⟨⟨[], .unit, false⟩, .absent, .ret [s] none⟩] = .unit ∧
          run [⟨⟨[], .unit, false⟩, quiet, .ret [s] none⟩] = .stuck ∧
          run [⟨⟨[], .unit, false⟩, quiet, .ret [.discard (.call 1 .nil)] none⟩,
            ⟨⟨[], .unit, false⟩, .absent, .ret [s] none⟩] = .stuck) := by decide

/-- A value without the rendering is `stuck` too. -/
theorem an_unprintable_value_gets_stuck :
    let run := fun (s : TStmt) => outcome (run bare [⟨⟨[], .unit, false⟩, .absent, .ret [s] none⟩,
      ⟨⟨[], .unit, false⟩, .absent, .ret [] none⟩] 0 [] .unlimited)
    run (.line (.print .hex) (.bool true)) = .stuck ∧
      run (.line (.print .dec) (.bool true)) = .unit ∧
      run (.line (.print .dec) (.call 1 .nil)) = .stuck ∧
      run (.print (.int .u8 1)) = .stuck := by decide

/-- One refused program per rule: a row without `io` over a print, a line, a `flush`,
or a callee that prints; `print(EXPR);` of a `u8`; `hex` of a `bool`; a line of `unit`;
and `print(EXPR);` in a module that uses something newer. -/
theorem defective_prints_are_refused :
    let quiet : Row := .listed false false
    let unit := fun (row : Row) (s : Stmt) => (⟨row, [], .unit, .ret [s] none⟩ : Function)
    ([ [unit quiet (.print (.int 1))],
       [unit quiet (.line (.print .dec) (.int 1))],
       [unit quiet .flush],
       [unit quiet (.discard (.call 1 .nil)), unit .absent (.print (.int 1))],
       [.fn [.scalar .u8] .unit [.print (.slot 0)] none],
       [.fn [boolTy] .unit [.line (.print .hex) (.slot 0)] none],
       [.fn [] .unit [.line (.print .dec) (.call 1 .nil)] none, .fn [] .unit [] none],
       [.fn [] .unit [.print (.int 1), .flush] none],
       [.fn [] .unit [.print (.int 1)] none, .fn [boolTy] .unit [] none] ] :
      List (List Function)).all (fun p => (check bare p).isNone) = true ∧
    ([ [unit (printing false) (.print (.int 1))],
       [unit (printing false) (.discard (.call 1 .nil)), unit .absent (.print (.int 1))],
       [unit .absent .flush] ] : List (List Function)).all
      (fun p => (check bare p).isSome) = true := by decide

end QCore.ScalarCallsPrinting
