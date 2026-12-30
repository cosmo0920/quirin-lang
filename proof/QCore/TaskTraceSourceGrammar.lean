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

import QCore.SourceTaskTrace

/-! Card `TASK-TRACE-SOURCE-GRAMMAR` (row R02, task route step 5): a Lean token
grammar, printer (`printProgram`), and recursive-descent parser (`parseProgram`)
targeting `QCore.SourceTaskTrace.Program`, together with alpha-renaming of
shadowed binders in nested success arms (`renameShadowed`).

Main theorems:
* `parseProgram_printProgram`: `parseProgram (printProgram p) = some p` for
  every fragment program `p`.
* `parseProgram_eq_some_iff`: `parseProgram tokens = some p ↔ tokens = printProgram p`.
* `printProgram_injective`: distinct programs print to distinct token lists.
* `lower_renameShadowed_eq_lowerShadowed`: `lower (renameShadowed p) = lowerShadowed p`
  for every fragment program `p`, showing alpha-renaming of shadowed non-live
  binders preserves lowering and acceptance identically.
* `renameShadowed_preserves_lower`: `lower p = some t → lower (renameShadowed p) = some t`.
* `parsed_renamed_trace_is_ordered`: end-to-end from tokens through
  `parseProgram`, `renameShadowed`, and `lower` to `checkOrder t = 0`. -/

namespace QCore.TaskTraceSourceGrammar

open QCore.TaskTraceRelation QCore.TaskTraceMonitor QCore.SourceTaskTrace

/-! ## Token alphabet -/

/-- Source tokens of the scoped-task fragment. -/
inductive Token where
  | kwFn
  | kwMain
  | kwThread
  | kwScope
  | kwScopeName
  | kwMatch
  | kwLet
  | kwDrop
  | kwReturn
  | kwMove
  | kwSpawn
  | kwJoin
  | kwBufferNew
  | kwBufferRead
  | kwBuffer
  | kwBufferTy
  | kwOwn
  | kwUnit
  | kwI32
  | kwResultOk
  | kwResultErr
  | kwValue
  | kwError
  | lParen
  | rParen
  | lBrace
  | rBrace
  | lAngle
  | rAngle
  | colon
  | semi
  | eq
  | arrow
  | fatArrow
  | question
  | var (id : Nat)
  | worker (id : Nat)
  | tmp (id : Nat)
  | errVar (id : Nat)
  | nat (value : Nat)
  | other
  deriving DecidableEq, BEq, Repr

/-! ## Printer -/

def printWorkerRead (idx : Nat) : List Token :=
  [.kwLet, .tmp idx, .eq, .kwBufferRead, .lParen, .kwBuffer, .rParen, .semi]

def printWorkerReads : Nat → Nat → List Token
  | _, 0 => []
  | idx, n + 1 => printWorkerRead idx ++ printWorkerReads (idx + 1) n

def printWorker (idx : Nat) : Worker → List Token
  | .leaf reads .keep =>
      [.kwFn, .worker idx, .lParen, .kwBuffer, .colon, .kwOwn, .lAngle, .kwBufferTy, .rAngle,
        .rParen, .arrow, .kwOwn, .lAngle, .kwBufferTy, .rAngle, .lBrace] ++
        printWorkerReads 0 reads ++
        [.kwReturn, .kwMove, .kwBuffer, .semi, .rBrace]
  | .leaf reads .release =>
      [.kwFn, .worker idx, .lParen, .kwBuffer, .colon, .kwOwn, .lAngle, .kwBufferTy, .rAngle,
        .rParen, .arrow, .kwUnit, .lBrace] ++
        printWorkerReads 0 reads ++
        [.kwDrop, .kwBuffer, .semi, .kwReturn, .semi, .rBrace]
  | .leaf reads .yield =>
      [.kwFn, .worker idx, .lParen, .kwBuffer, .colon, .kwOwn, .lAngle, .kwBufferTy, .rAngle,
        .rParen, .arrow, .kwI32, .lBrace] ++
        printWorkerReads 0 (reads + 1) ++
        [.kwDrop, .kwBuffer, .semi, .kwReturn, .tmp reads, .semi, .rBrace]

def printWorkers : Nat → List Worker → List Token
  | _, [] => []
  | idx, w :: ws => printWorker idx w ++ printWorkers (idx + 1) ws

def printRet : Ret → List Token
  | .lit value => [.kwReturn, .nat value, .semi]
  | .var x => [.kwReturn, .var x, .semi]

def printBody : List Stmt → Ret → List Token
  | [], ret => printRet ret
  | .alloc x value :: rest, ret =>
      [.kwMatch, .kwBufferNew, .lParen, .nat value, .rParen, .lBrace,
        .kwResultOk, .lBrace, .kwValue, .colon, .var x, .rBrace, .fatArrow, .lBrace] ++
        printBody rest ret ++
        [.rBrace, .kwResultErr, .lBrace, .kwError, .colon, .errVar x, .rBrace,
          .fatArrow, .lBrace, .kwReturn, .nat 0, .semi, .rBrace, .rBrace]
  | .spawn h w x :: rest, ret =>
      [.kwMatch, .kwSpawn, .kwScopeName, .worker w, .lParen, .kwMove, .var x, .rParen, .lBrace,
        .kwResultOk, .lBrace, .kwValue, .colon, .var h, .rBrace, .fatArrow, .lBrace] ++
        printBody rest ret ++
        [.rBrace, .kwResultErr, .lBrace, .kwError, .colon, .errVar h, .rBrace,
          .fatArrow, .lBrace, .kwReturn, .nat 0, .semi, .rBrace, .rBrace]
  | .join y h :: rest, ret =>
      [.kwLet, .var y, .eq, .kwJoin, .kwMove, .var h, .question, .semi] ++
        printBody rest ret
  | .read y x :: rest, ret =>
      [.kwLet, .var y, .eq, .kwBufferRead, .lParen, .var x, .rParen, .semi] ++
        printBody rest ret
  | .drop x :: rest, ret =>
      [.kwDrop, .var x, .semi] ++ printBody rest ret

def printProgram (p : Program) : List Token :=
  printWorkers 0 p.workers ++
    [.kwFn, .kwMain, .lParen, .rParen, .arrow, .kwI32, .lBrace,
      .kwThread, .kwScope, .kwScopeName, .lBrace] ++
    printBody p.body p.result ++
    [.rBrace, .rBrace]

/-! ## Recursive-descent parser -/

def parseWorkerReads : Nat → Nat → List Token → Nat × List Token
  | 0, _, tokens => (0, tokens)
  | fuel + 1, idx,
      .kwLet :: .tmp k :: .eq :: .kwBufferRead :: .lParen :: .kwBuffer :: .rParen :: .semi :: rest =>
      if k = idx then
        let (n, rest') := parseWorkerReads fuel (idx + 1) rest
        (n + 1, rest')
      else
        (0, .kwLet :: .tmp k :: .eq :: .kwBufferRead :: .lParen :: .kwBuffer :: .rParen :: .semi :: rest)
  | _ + 1, _, tokens => (0, tokens)

def parseWorker (idx : Nat) : List Token → Option (Worker × List Token)
  | .kwFn :: .worker k :: .lParen :: .kwBuffer :: .colon :: .kwOwn :: .lAngle :: .kwBufferTy ::
      .rAngle :: .rParen :: .arrow :: afterArrow =>
      if k = idx then
        match afterArrow with
        | .kwOwn :: .lAngle :: .kwBufferTy :: .rAngle :: .lBrace :: afterBrace =>
            let (reads, afterReads) := parseWorkerReads afterBrace.length 0 afterBrace
            match afterReads with
            | .kwReturn :: .kwMove :: .kwBuffer :: .semi :: .rBrace :: rest =>
                some (.leaf reads .keep, rest)
            | _ => none
        | .kwUnit :: .lBrace :: afterBrace =>
            let (reads, afterReads) := parseWorkerReads afterBrace.length 0 afterBrace
            match afterReads with
            | .kwDrop :: .kwBuffer :: .semi :: .kwReturn :: .semi :: .rBrace :: rest =>
                some (.leaf reads .release, rest)
            | _ => none
        | .kwI32 :: .lBrace :: afterBrace =>
            let (count, afterReads) := parseWorkerReads afterBrace.length 0 afterBrace
            match count, afterReads with
            | reads + 1,
                .kwDrop :: .kwBuffer :: .semi :: .kwReturn :: .tmp r :: .semi :: .rBrace :: rest =>
                if r = reads then some (.leaf reads .yield, rest) else none
            | _, _ => none
        | _ => none
      else none
  | _ => none

def parseWorkers : Nat → Nat → List Token → Option (List Worker × List Token)
  | _, _, .kwFn :: .kwMain :: rest => some ([], .kwFn :: .kwMain :: rest)
  | 0, _, _ => none
  | fuel + 1, idx, tokens =>
      match parseWorker idx tokens with
      | none => none
      | some (w, rest) =>
          match parseWorkers fuel (idx + 1) rest with
          | none => none
          | some (ws, rest') => some (w :: ws, rest')

def parseBody : Nat → List Token → Option (List Stmt × Ret × List Token)
  | 0, _ => none
  | fuel + 1, tokens =>
      match tokens with
      | .kwMatch :: .kwBufferNew :: .lParen :: .nat value :: .rParen :: .lBrace ::
          .kwResultOk :: .lBrace :: .kwValue :: .colon :: .var x :: .rBrace ::
          .fatArrow :: .lBrace :: afterOpen =>
          match parseBody fuel afterOpen with
          | some (stmts, ret,
              .rBrace :: .kwResultErr :: .lBrace :: .kwError :: .colon :: .errVar e ::
              .rBrace :: .fatArrow :: .lBrace :: .kwReturn :: .nat 0 :: .semi ::
              .rBrace :: .rBrace :: rest) =>
              if e = x then some (.alloc x value :: stmts, ret, rest) else none
          | _ => none
      | .kwMatch :: .kwSpawn :: .kwScopeName :: .worker w :: .lParen :: .kwMove ::
          .var x :: .rParen :: .lBrace :: .kwResultOk :: .lBrace :: .kwValue ::
          .colon :: .var h :: .rBrace :: .fatArrow :: .lBrace :: afterOpen =>
          match parseBody fuel afterOpen with
          | some (stmts, ret,
              .rBrace :: .kwResultErr :: .lBrace :: .kwError :: .colon :: .errVar e ::
              .rBrace :: .fatArrow :: .lBrace :: .kwReturn :: .nat 0 :: .semi ::
              .rBrace :: .rBrace :: rest) =>
              if e = h then some (.spawn h w x :: stmts, ret, rest) else none
          | _ => none
      | .kwLet :: .var y :: .eq :: .kwJoin :: .kwMove :: .var h :: .question :: .semi :: rest =>
          match parseBody fuel rest with
          | some (stmts, ret, rest') => some (.join y h :: stmts, ret, rest')
          | none => none
      | .kwLet :: .var y :: .eq :: .kwBufferRead :: .lParen :: .var x :: .rParen :: .semi :: rest =>
          match parseBody fuel rest with
          | some (stmts, ret, rest') => some (.read y x :: stmts, ret, rest')
          | none => none
      | .kwDrop :: .var x :: .semi :: rest =>
          match parseBody fuel rest with
          | some (stmts, ret, rest') => some (.drop x :: stmts, ret, rest')
          | none => none
      | .kwReturn :: .nat value :: .semi :: rest =>
          some ([], .lit value, rest)
      | .kwReturn :: .var x :: .semi :: rest =>
          some ([], .var x, rest)
      | _ => none

def parseProgram (tokens : List Token) : Option Program :=
  match parseWorkers tokens.length 0 tokens with
  | some (workers,
      .kwFn :: .kwMain :: .lParen :: .rParen :: .arrow :: .kwI32 :: .lBrace ::
      .kwThread :: .kwScope :: .kwScopeName :: .lBrace :: bodyTokens) =>
      match parseBody bodyTokens.length bodyTokens with
      | some (body, result, [.rBrace, .rBrace]) => some ⟨workers, body, result⟩
      | _ => none
  | _ => none

/-! ## Parser inverts printer -/

private theorem printWorkerReads_length (idx n : Nat) :
    (printWorkerReads idx n).length = 8 * n := by
  induction n generalizing idx with
  | zero => simp [printWorkerReads]
  | succ n ih =>
      simp only [printWorkerReads, printWorkerRead, List.length_append, List.length_cons,
        List.length_nil, ih]
      omega

private theorem parseWorkerReads_printWorkerReads {fuel idx n : Nat} {rest : List Token}
    (enough : n < fuel) (stop : rest.head? ≠ some .kwLet) :
    parseWorkerReads fuel idx (printWorkerReads idx n ++ rest) = (n, rest) := by
  induction n generalizing fuel idx with
  | zero =>
      cases fuel with
      | zero => omega
      | succ fuel =>
          cases rest with
          | nil => simp [printWorkerReads, parseWorkerReads]
          | cons tok tail =>
              cases tok <;> simp [printWorkerReads, parseWorkerReads] at stop ⊢
  | succ n ih =>
      cases fuel with
      | zero => omega
      | succ fuel =>
          simp only [printWorkerReads, printWorkerRead, List.cons_append, List.nil_append,
            parseWorkerReads, ite_true]
          rw [ih (by omega)]

private theorem parseWorkerReads_sound :
    ∀ {fuel idx n : Nat} {tokens rest : List Token},
      parseWorkerReads fuel idx tokens = (n, rest) →
      tokens = printWorkerReads idx n ++ rest := by
  intro fuel
  induction fuel with
  | zero =>
      intro idx n tokens rest h
      simp [parseWorkerReads] at h
      obtain ⟨rfl, rfl⟩ := h
      simp [printWorkerReads]
  | succ fuel ih =>
      intro idx n tokens rest h
      cases tokens with
      | nil =>
          simp [parseWorkerReads] at h
          obtain ⟨rfl, rfl⟩ := h
          simp [printWorkerReads]
      | cons t1 r1 =>
          cases t1 <;> try (simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads])
          cases r1 with
          | nil => simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads]
          | cons t2 r2 =>
              cases t2 <;> try (simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads])
              cases r2 with
              | nil => simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads]
              | cons t3 r3 =>
                  cases t3 <;> try (simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads])
                  cases r3 with
                  | nil => simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads]
                  | cons t4 r4 =>
                      cases t4 <;> try (simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads])
                      cases r4 with
                      | nil => simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads]
                      | cons t5 r5 =>
                          cases t5 <;> try (simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads])
                          cases r5 with
                          | nil => simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads]
                          | cons t6 r6 =>
                              cases t6 <;> try (simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads])
                              cases r6 with
                              | nil => simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads]
                              | cons t7 r7 =>
                                  cases t7 <;> try (simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads])
                                  cases r7 with
                                  | nil => simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads]
                                  | cons t8 r8 =>
                                      cases t8 <;> try (simp [parseWorkerReads] at h; obtain ⟨rfl, rfl⟩ := h; simp [printWorkerReads])
                                      rename_i k
                                      simp only [parseWorkerReads] at h
                                      split at h
                                      · rename_i hk
                                        subst hk
                                        cases hr : parseWorkerReads fuel (k + 1) r8 with
                                        | mk m rem =>
                                            rw [hr] at h
                                            cases h
                                            have hsub := ih hr
                                            simp [printWorkerReads, printWorkerRead, hsub]
                                      · cases h
                                        simp [printWorkerReads]

theorem parseWorker_printWorker (idx : Nat) (w : Worker) (rest : List Token) :
    parseWorker idx (printWorker idx w ++ rest) = some (w, rest) := by
  obtain ⟨reads, finish⟩ := w
  cases finish with
  | keep =>
      simp only [printWorker, List.append_assoc, List.cons_append, List.nil_append,
        parseWorker, ite_true]
      have hlen : reads < (printWorkerReads 0 reads ++
          (.kwReturn :: .kwMove :: .kwBuffer :: .semi :: .rBrace :: rest)).length := by
        rw [List.length_append, printWorkerReads_length]
        simp
        omega
      rw [parseWorkerReads_printWorkerReads hlen (by simp)]
  | release =>
      simp only [printWorker, List.append_assoc, List.cons_append, List.nil_append,
        parseWorker, ite_true]
      have hlen : reads < (printWorkerReads 0 reads ++
          (.kwDrop :: .kwBuffer :: .semi :: .kwReturn :: .semi :: .rBrace :: rest)).length := by
        rw [List.length_append, printWorkerReads_length]
        simp
        omega
      rw [parseWorkerReads_printWorkerReads hlen (by simp)]
  | yield =>
      simp only [printWorker, List.append_assoc, List.cons_append, List.nil_append,
        parseWorker, ite_true]
      have hlen : reads + 1 < (printWorkerReads 0 (reads + 1) ++
          (.kwDrop :: .kwBuffer :: .semi :: .kwReturn :: .tmp reads :: .semi :: .rBrace :: rest)).length := by
        rw [List.length_append, printWorkerReads_length]
        simp
        omega
      rw [parseWorkerReads_printWorkerReads hlen (by simp)]
      simp

theorem parseWorker_sound {idx : Nat} {tokens rest : List Token} {w : Worker}
    (h : parseWorker idx tokens = some (w, rest)) :
    tokens = printWorker idx w ++ rest := by
  unfold parseWorker at h
  split at h
  · rename_i k afterArrow
    split at h
    · rename_i hk
      subst hk
      split at h
      · rename_i afterBrace
        cases hr : parseWorkerReads afterBrace.length 0 afterBrace with
        | mk reads afterReads =>
            simp only [hr] at h
            have hreads := parseWorkerReads_sound hr
            split at h
            · rename_i rem
              cases h
              simp [printWorker, hreads]
            · cases h
      · rename_i afterBrace
        cases hr : parseWorkerReads afterBrace.length 0 afterBrace with
        | mk reads afterReads =>
            simp only [hr] at h
            have hreads := parseWorkerReads_sound hr
            split at h
            · rename_i rem
              cases h
              simp [printWorker, hreads]
            · cases h
      · rename_i afterBrace
        cases hr : parseWorkerReads afterBrace.length 0 afterBrace with
        | mk count afterReads =>
            simp only [hr] at h
            have hreads := parseWorkerReads_sound hr
            split at h
            · rename_i reads r rem
              split at h
              · rename_i hreq
                subst hreq
                cases h
                simp [printWorker, hreads]
              · cases h
            · cases h
      · cases h
    · cases h
  · cases h

private theorem printWorker_length (idx : Nat) (w : Worker) :
    1 ≤ (printWorker idx w).length := by
  obtain ⟨reads, finish⟩ := w
  cases finish <;> simp [printWorker]

private theorem parseWorkers_printWorkers {fuel idx : Nat} {ws : List Worker} {tail : List Token}
    (enough : ws.length ≤ fuel) :
    parseWorkers fuel idx (printWorkers idx ws ++ .kwFn :: .kwMain :: tail) =
      some (ws, .kwFn :: .kwMain :: tail) := by
  induction ws generalizing fuel idx with
  | nil =>
      cases fuel <;> simp [printWorkers, parseWorkers]
  | cons w ws ih =>
      cases fuel with
      | zero => simp at enough
      | succ fuel =>
          have hp := parseWorker_printWorker idx w
            (printWorkers (idx + 1) ws ++ .kwFn :: .kwMain :: tail)
          obtain ⟨reads, finish⟩ := w
          cases finish <;>
            · simp only [printWorkers, printWorker, List.append_assoc, List.cons_append,
                List.nil_append] at hp ⊢
              simp only [parseWorkers, hp, ih (by simp at enough; omega)]

private theorem parseWorkers_cons_not_main (fuel idx : Nat) (t2 : Token) (r2 : List Token)
    (hne : t2 ≠ .kwMain) :
    parseWorkers (fuel + 1) idx (.kwFn :: t2 :: r2) =
      match parseWorker idx (.kwFn :: t2 :: r2) with
      | none => none
      | some (w, rest) =>
          match parseWorkers fuel (idx + 1) rest with
          | none => none
          | some (ws, rest') => some (w :: ws, rest') := by
  cases t2 <;> try rfl
  exact absurd rfl hne

private theorem parseWorkers_sound :
    ∀ {fuel idx : Nat} {tokens rest : List Token} {ws : List Worker},
      parseWorkers fuel idx tokens = some (ws, rest) →
      tokens = printWorkers idx ws ++ rest := by
  intro fuel
  induction fuel with
  | zero =>
      intro idx tokens rest ws h
      cases tokens with
      | nil => simp [parseWorkers] at h
      | cons t1 r1 =>
          cases t1 <;> try simp [parseWorkers] at h
          cases r1 with
          | nil => simp [parseWorkers] at h
          | cons t2 r2 =>
              cases t2 <;> simp [parseWorkers] at h
              obtain ⟨rfl, rfl⟩ := h
              simp [printWorkers]
  | succ fuel ih =>
      intro idx tokens rest ws h
      cases tokens with
      | nil => simp [parseWorkers, parseWorker] at h
      | cons t1 r1 =>
          cases t1 with
          | kwFn =>
              cases r1 with
              | nil => simp [parseWorkers, parseWorker] at h
              | cons t2 r2 =>
                  by_cases h2 : t2 = .kwMain
                  · subst h2
                    simp [parseWorkers] at h
                    obtain ⟨rfl, rfl⟩ := h
                    simp [printWorkers]
                  · rw [parseWorkers_cons_not_main fuel idx t2 r2 h2] at h
                    cases hp : parseWorker idx (.kwFn :: t2 :: r2) with
                    | none => simp only [hp] at h; cases h
                    | some wr =>
                        simp only [hp] at h
                        cases wr with
                        | mk w mid =>
                            cases hw : parseWorkers fuel (idx + 1) mid with
                            | none => simp only [hw] at h; cases h
                            | some wsr =>
                                simp only [hw] at h
                                cases wsr with
                                | mk ws' rest' =>
                                    cases h
                                    have h1 := parseWorker_sound hp
                                    have h2 := ih hw
                                    simp [printWorkers, h1, h2]
          | _ =>
              simp [parseWorkers, parseWorker] at h

private theorem printBody_length (body : List Stmt) (ret : Ret) :
    body.length + 1 ≤ (printBody body ret).length := by
  induction body with
  | nil =>
      cases ret <;> simp [printBody, printRet]
  | cons s rest ih =>
      cases s <;> simp [printBody] <;> omega

private theorem parseBody_printBody {fuel : Nat} {body : List Stmt} {ret : Ret}
    {rest : List Token} (enough : body.length < fuel) :
    parseBody fuel (printBody body ret ++ rest) = some (body, ret, rest) := by
  induction body generalizing fuel rest with
  | nil =>
      cases fuel with
      | zero => omega
      | succ fuel =>
          cases ret <;> simp [printBody, printRet, parseBody]
  | cons s stmts ih =>
      cases fuel with
      | zero => omega
      | succ fuel =>
          have hlt : stmts.length < fuel := by simp at enough; omega
          cases s with
          | alloc x value =>
              simp only [printBody, List.append_assoc, List.cons_append, List.nil_append, parseBody]
              rw [ih hlt]
              simp
          | spawn h w x =>
              simp only [printBody, List.append_assoc, List.cons_append, List.nil_append, parseBody]
              rw [ih hlt]
              simp
          | join y h =>
              simp only [printBody, List.cons_append, List.nil_append, parseBody]
              rw [ih hlt]
          | read y x =>
              simp only [printBody, List.cons_append, List.nil_append, parseBody]
              rw [ih hlt]
          | drop x =>
              simp only [printBody, List.cons_append, List.nil_append, parseBody]
              rw [ih hlt]

private theorem parseBody_sound :
    ∀ {fuel : Nat} {tokens rest : List Token} {body : List Stmt} {ret : Ret},
      parseBody fuel tokens = some (body, ret, rest) →
      tokens = printBody body ret ++ rest := by
  intro fuel
  induction fuel with
  | zero =>
      intro tokens rest body ret h
      simp [parseBody] at h
  | succ fuel ih =>
      intro tokens rest body ret h
      unfold parseBody at h
      split at h
      · rename_i value x afterOpen
        split at h
        · rename_i stmts ret' e rem hb
          split at h
          · rename_i heq
            subst heq
            cases h
            have hsub := ih hb
            simp [printBody, hsub]
          · cases h
        · cases h
      · rename_i w x hvar afterOpen
        split at h
        · rename_i stmts ret' e rem hb
          split at h
          · rename_i heq
            subst heq
            cases h
            have hsub := ih hb
            simp [printBody, hsub]
          · cases h
        · cases h
      · rename_i y hvar rem
        split at h
        · rename_i stmts ret' rem' hb
          cases h
          have hsub := ih hb
          simp [printBody, hsub]
        · cases h
      · rename_i y x rem
        split at h
        · rename_i stmts ret' rem' hb
          cases h
          have hsub := ih hb
          simp [printBody, hsub]
        · cases h
      · rename_i x rem
        split at h
        · rename_i stmts ret' rem' hb
          cases h
          have hsub := ih hb
          simp [printBody, hsub]
        · cases h
      · rename_i value rem
        cases h
        simp [printBody, printRet]
      · rename_i x rem
        cases h
        simp [printBody, printRet]
      · cases h

private theorem printWorkers_length (idx : Nat) (ws : List Worker) :
    ws.length ≤ (printWorkers idx ws).length := by
  induction ws generalizing idx with
  | nil => simp [printWorkers]
  | cons w ws ih =>
      simp only [printWorkers, List.length_append, List.length_cons]
      have hw := printWorker_length idx w
      have hws := ih (idx + 1)
      omega

/-- **Parser inverts printer**: for every fragment program `p`, parsing its
printed token stream recovers `p`. -/
theorem parseProgram_printProgram (p : Program) :
    parseProgram (printProgram p) = some p := by
  obtain ⟨workers, body, result⟩ := p
  unfold parseProgram printProgram
  let tail : List Token :=
    .lParen :: .rParen :: .arrow :: .kwI32 :: .lBrace ::
      .kwThread :: .kwScope :: .kwScopeName :: .lBrace ::
      (printBody body result ++ [.rBrace, .rBrace])
  have hwlen : workers.length ≤
      (printWorkers 0 workers ++ .kwFn :: .kwMain :: tail).length := by
    have h1 := printWorkers_length 0 workers
    simp only [List.length_append]
    omega
  have hrew : printWorkers 0 workers ++
      [.kwFn, .kwMain, .lParen, .rParen, .arrow, .kwI32, .lBrace,
        .kwThread, .kwScope, .kwScopeName, .lBrace] ++
      printBody body result ++ [.rBrace, .rBrace] =
      printWorkers 0 workers ++ .kwFn :: .kwMain :: tail := by
    simp [tail, List.append_assoc]
  rw [hrew, parseWorkers_printWorkers hwlen]
  have hblen : body.length < (printBody body result ++ [Token.rBrace, Token.rBrace]).length := by
    have h1 := printBody_length body result
    simp only [List.length_append, List.length_cons, List.length_nil]
    omega
  dsimp only [tail]
  rw [parseBody_printBody hblen]

/-- **Exact grammar characterization**: a token stream parses to `p` if and only
if it is the printed token stream of `p`. -/
theorem parseProgram_eq_some_iff (tokens : List Token) (p : Program) :
    parseProgram tokens = some p ↔ tokens = printProgram p := by
  constructor
  · intro h
    unfold parseProgram at h
    split at h
    · rename_i workers bodyTokens hw
      split at h
      · rename_i body result hb
        cases h
        have h1 := parseWorkers_sound hw
        have h2 := parseBody_sound hb
        simp [printProgram, h1, h2]
      · cases h
    · cases h
  · rintro rfl
    exact parseProgram_printProgram p

/-- Two programs with the same printed token stream are equal. -/
theorem printProgram_injective {p₁ p₂ : Program} (h : printProgram p₁ = printProgram p₂) :
    p₁ = p₂ := by
  have h1 := parseProgram_printProgram p₁
  rw [h, parseProgram_printProgram p₂] at h1
  cases h1
  rfl

/-! ## Shadowing-aware lowering and alpha-renaming (`renameShadowed`) -/

/-- Statement lowering that permits rebinding a non-live (consumed, unit, or
integer) name in a nested success arm, matching the compiler's shadowing rule. -/
def lowerStmtShadowed (workers : List Worker) (st : State) :
    Stmt → Option (State × List Event)
  | .alloc x value =>
      if !(st.env x).live ∧ value < literalLimit then
        some (⟨x :: st.names, SourceTaskTrace.bind st.env x (.buffer st.nextGeneration value),
            st.nextGeneration + 1, st.nextChild⟩,
          [.allocated 0 st.nextGeneration value])
      else none
  | .spawn h worker x =>
      match workers[worker]?, st.env x with
      | some code, .buffer generation value =>
          let env1 := SourceTaskTrace.bind st.env x .spent
          if !(env1 h).live then
            some (⟨h :: st.names,
                SourceTaskTrace.bind env1 h (.handle st.nextChild code generation value),
                st.nextGeneration, st.nextChild + 1⟩,
              [.spawned st.nextChild worker])
          else none
      | _, _ => none
  | .join y h =>
      match st.env h with
      | .handle child code generation value =>
          let env1 := SourceTaskTrace.bind st.env h .spent
          if !(env1 y).live then
            some (⟨y :: st.names,
                SourceTaskTrace.bind env1 y (workerResult code generation value),
                st.nextGeneration, st.nextChild⟩,
              workerEvents code child generation value ++ [.joined child])
          else none
      | _ => none
  | .read y x =>
      match st.env x with
      | .buffer generation value =>
          if !(st.env y).live then
            some (⟨y :: st.names, SourceTaskTrace.bind st.env y (.int value),
                st.nextGeneration, st.nextChild⟩,
              [.read 0 generation value])
          else none
      | _ => none
  | .drop x =>
      match st.env x with
      | .buffer generation _ =>
          some (⟨st.names, SourceTaskTrace.bind st.env x .spent, st.nextGeneration, st.nextChild⟩,
            [.dropped 0 generation])
      | _ => none

def lowerBodyShadowed (workers : List Worker) (st : State) :
    List Stmt → Option (State × List Event)
  | [] => some (st, [])
  | stmt :: rest =>
      match lowerStmtShadowed workers st stmt with
      | none => none
      | some (st', events) =>
          match lowerBodyShadowed workers st' rest with
          | none => none
          | some (final, more) => some (final, events ++ more)

def lowerShadowed (program : Program) : Option (List Event) :=
  match lowerBodyShadowed program.workers initial program.body with
  | none => none
  | some (st, events) =>
      if st.names.all (fun x => !(st.env x).live) then
        match resultValue st program.result with
        | none => none
        | some value => some (events ++ [.completed 0 (.i32 value)])
      else none

/-! ### Alpha-renaming of shadowed binders -/

def maxStmtVar : Stmt → Nat
  | .alloc x _ => x
  | .spawn h _ x => max h x
  | .join y h => max y h
  | .read y x => max y x
  | .drop x => x

def maxRetVar : Ret → Nat
  | .lit _ => 0
  | .var x => x

def maxBodyVar : List Stmt → Nat
  | [] => 0
  | s :: rest => max (maxStmtVar s) (maxBodyVar rest)

def maxProgramVar (p : Program) : Nat :=
  max (maxBodyVar p.body) (maxRetVar p.result)

def updateSubst (subst : Nat → Nat) (x fresh : Nat) : Nat → Nat :=
  fun y => if y = x then fresh else subst y

def allocBinder (seen : List Nat) (subst : Nat → Nat) (nextFresh : Nat) (x : Nat) :
    Nat × List Nat × (Nat → Nat) × Nat :=
  if x ∈ seen then
    (nextFresh, seen, updateSubst subst x nextFresh, nextFresh + 1)
  else
    (x, x :: seen, subst, nextFresh)

def renameBody (seen : List Nat) (subst : Nat → Nat) (nextFresh : Nat) :
    List Stmt → Ret → List Stmt × Ret
  | [], .lit v => ([], .lit v)
  | [], .var x => ([], .var (subst x))
  | .alloc x v :: rest, ret =>
      let (x', seen', subst', nextFresh') := allocBinder seen subst nextFresh x
      let (rest', ret') := renameBody seen' subst' nextFresh' rest ret
      (.alloc x' v :: rest', ret')
  | .spawn h w x :: rest, ret =>
      let x' := subst x
      let (h', seen', subst', nextFresh') := allocBinder seen subst nextFresh h
      let (rest', ret') := renameBody seen' subst' nextFresh' rest ret
      (.spawn h' w x' :: rest', ret')
  | .join y h :: rest, ret =>
      let h' := subst h
      let (y', seen', subst', nextFresh') := allocBinder seen subst nextFresh y
      let (rest', ret') := renameBody seen' subst' nextFresh' rest ret
      (.join y' h' :: rest', ret')
  | .read y x :: rest, ret =>
      let x' := subst x
      let (y', seen', subst', nextFresh') := allocBinder seen subst nextFresh y
      let (rest', ret') := renameBody seen' subst' nextFresh' rest ret
      (.read y' x' :: rest', ret')
  | .drop x :: rest, ret =>
      let x' := subst x
      let (rest', ret') := renameBody seen subst nextFresh rest ret
      (.drop x' :: rest', ret')

/-- Alpha-rename every shadowed binder in `p` to a fresh name above all names
appearing in `p`. Non-shadowing programs are left unchanged. -/
def renameShadowed (p : Program) : Program :=
  let startFresh := maxProgramVar p + 1
  let (body', ret') := renameBody [] id startFresh p.body p.result
  ⟨p.workers, body', ret'⟩

/-- Convenience entry points for decision vectors. -/
def lowerRenamed (p : Program) : Option (List Event) :=
  lower (renameShadowed p)

def lowerTokens (tokens : List Token) : Option (List Event) :=
  (parseProgram tokens).bind lowerRenamed

/-! ## Proof that `renameShadowed` preserves lowering and acceptance -/

private def stmtMentions (k : Nat) : Stmt → Prop
  | .alloc x _ => k = x
  | .spawn h _ x => k = h ∨ k = x
  | .join y h => k = y ∨ k = h
  | .read y x => k = y ∨ k = x
  | .drop x => k = x

private theorem lowerStmt_preserves_unmentioned {workers : List Worker} {st st' : State}
    {s : Stmt} {events : List Event} {k : Nat}
    (h : lowerStmt workers st s = some (st', events))
    (hnot : ¬ stmtMentions k s) :
    st'.env k = st.env k ∧ (k ∈ st.names → k ∈ st'.names) := by
  cases s with
  | alloc x value =>
      simp only [stmtMentions] at hnot
      simp only [lowerStmt] at h
      split at h
      · cases h
        exact ⟨by simp [SourceTaskTrace.bind, hnot], fun hm => List.mem_cons_of_mem _ hm⟩
      · cases h
  | spawn hvar w x =>
      simp only [stmtMentions, not_or] at hnot
      simp only [lowerStmt] at h
      split at h
      · split at h
        · cases h
          exact ⟨by simp [SourceTaskTrace.bind, hnot.1, hnot.2], fun hm => List.mem_cons_of_mem _ hm⟩
        · cases h
      · cases h
  | join y hvar =>
      simp only [stmtMentions, not_or] at hnot
      simp only [lowerStmt] at h
      split at h
      · split at h
        · cases h
          exact ⟨by simp [SourceTaskTrace.bind, hnot.1, hnot.2], fun hm => List.mem_cons_of_mem _ hm⟩
        · cases h
      · cases h
  | read y x =>
      simp only [stmtMentions, not_or] at hnot
      simp only [lowerStmt] at h
      split at h
      · split at h
        · cases h
          exact ⟨by simp [SourceTaskTrace.bind, hnot.1], fun hm => List.mem_cons_of_mem _ hm⟩
        · cases h
      · cases h
  | drop x =>
      simp only [stmtMentions] at hnot
      simp only [lowerStmt] at h
      split at h
      · cases h
        exact ⟨by simp [SourceTaskTrace.bind, hnot], id⟩
      · cases h

private theorem lowerBody_preserves_unmentioned {workers : List Worker} :
    ∀ {body : List Stmt} {st st' : State} {events : List Event} {k : Nat},
      lowerBody workers st body = some (st', events) →
      (∀ s ∈ body, ¬ stmtMentions k s) →
      st'.env k = st.env k ∧ (k ∈ st.names → k ∈ st'.names) := by
  intro body
  induction body with
  | nil =>
      intro st st' events k h _
      simp only [lowerBody] at h
      cases h
      exact ⟨rfl, id⟩
  | cons s rest ih =>
      intro st st' events k h hnot
      simp only [lowerBody] at h
      split at h
      · cases h
      · rename_i st1 ev1 h1
        split at h
        · cases h
        · rename_i st2 ev2 h2
          cases h
          have hs := lowerStmt_preserves_unmentioned h1 (hnot s List.mem_cons_self)
          have hr := ih h2 (fun s' hs' => hnot s' (List.mem_cons_of_mem _ hs'))
          exact ⟨hr.1.trans hs.1, fun hm => hr.2 (hs.2 hm)⟩

private theorem renameBody_avoids {startFresh k : Nat} :
    ∀ {body : List Stmt} {ret : Ret} {seen : List Nat} {subst : Nat → Nat} {nextFresh : Nat},
      startFresh ≤ nextFresh →
      maxBodyVar body < startFresh →
      k < nextFresh →
      (∀ v < startFresh, subst v ≠ k) →
      (k < startFresh → k ∈ seen) →
      ∀ s ∈ (renameBody seen subst nextFresh body ret).1, ¬ stmtMentions k s := by
  intro body
  induction body with
  | nil =>
      intro ret seen subst nextFresh _ _ _ _ _ s hs
      cases ret <;> simp [renameBody] at hs
  | cons stmt rest ih =>
      intro ret seen subst nextFresh hle hmax hk hsub hseen s hs
      have hmaxStmt : maxStmtVar stmt < startFresh := by
        simp only [maxBodyVar] at hmax
        omega
      have hmaxRest : maxBodyVar rest < startFresh := by
        simp only [maxBodyVar] at hmax
        omega
      have halloc : ∀ (x : Nat), x < startFresh →
          let (x', seen', subst', nextFresh') := allocBinder seen subst nextFresh x
          k ≠ x' ∧ startFresh ≤ nextFresh' ∧ k < nextFresh' ∧
          (∀ v < startFresh, subst' v ≠ k) ∧ (k < startFresh → k ∈ seen') := by
        intro x hx
        by_cases hin : x ∈ seen
        · simp only [allocBinder, hin, ite_true]
          refine ⟨by omega, by omega, by omega, ?_, hseen⟩
          intro v hv
          simp only [updateSubst]
          split
          · omega
          · exact hsub v hv
        · simp only [allocBinder, hin, ite_false]
          refine ⟨?_, hle, hk, hsub, fun hlt => List.mem_cons_of_mem _ (hseen hlt)⟩
          rintro rfl
          exact hin (hseen hx)
      cases stmt with
      | alloc x v =>
          simp only [maxStmtVar] at hmaxStmt
          obtain ⟨hne, hle', hk', hsub', hseen'⟩ := halloc x hmaxStmt
          simp only [renameBody] at hs
          rcases List.mem_cons.mp hs with rfl | hs'
          · exact hne
          · exact ih hle' hmaxRest hk' hsub' hseen' s hs'
      | spawn hvar w x =>
          simp only [maxStmtVar] at hmaxStmt
          have hh : hvar < startFresh := by omega
          have hx : x < startFresh := by omega
          obtain ⟨hne, hle', hk', hsub', hseen'⟩ := halloc hvar hh
          simp only [renameBody] at hs
          rcases List.mem_cons.mp hs with rfl | hs'
          · simp only [stmtMentions, not_or]
            exact ⟨hne, (hsub x hx).symm⟩
          · exact ih hle' hmaxRest hk' hsub' hseen' s hs'
      | join y hvar =>
          simp only [maxStmtVar] at hmaxStmt
          have hy : y < startFresh := by omega
          have hh : hvar < startFresh := by omega
          obtain ⟨hne, hle', hk', hsub', hseen'⟩ := halloc y hy
          simp only [renameBody] at hs
          rcases List.mem_cons.mp hs with rfl | hs'
          · simp only [stmtMentions, not_or]
            exact ⟨hne, (hsub hvar hh).symm⟩
          · exact ih hle' hmaxRest hk' hsub' hseen' s hs'
      | read y x =>
          simp only [maxStmtVar] at hmaxStmt
          have hy : y < startFresh := by omega
          have hx : x < startFresh := by omega
          obtain ⟨hne, hle', hk', hsub', hseen'⟩ := halloc y hy
          simp only [renameBody] at hs
          rcases List.mem_cons.mp hs with rfl | hs'
          · simp only [stmtMentions, not_or]
            exact ⟨hne, (hsub x hx).symm⟩
          · exact ih hle' hmaxRest hk' hsub' hseen' s hs'
      | drop x =>
          simp only [maxStmtVar] at hmaxStmt
          simp only [renameBody] at hs
          rcases List.mem_cons.mp hs with rfl | hs'
          · exact (hsub x hmaxStmt).symm
          · exact ih hle hmaxRest hk hsub hseen s hs'

/-- Simulation invariant between the shadowing-aware state `stS` and the
renamed non-shadowing state `stR`. -/
private structure RenameSim (startFresh : Nat) (seen : List Nat) (subst : Nat → Nat)
    (nextFresh : Nat) (stS stR : State) : Prop where
  freshGe : startFresh ≤ nextFresh
  genEq : stR.nextGeneration = stS.nextGeneration
  childEq : stR.nextChild = stS.nextChild
  substLt : ∀ v < startFresh, subst v < nextFresh
  substInj : ∀ v < startFresh, ∀ w < startFresh, subst v = subst w → v = w
  unseenUnbound : ∀ v < startFresh, v ∉ seen →
    subst v = v ∧ stS.env v = .unbound ∧ stR.env v = .unbound
  envEq : ∀ v < startFresh, stR.env (subst v) = stS.env v
  freshUnbound : ∀ k, nextFresh ≤ k → stR.env k = .unbound
  shadowedDead : ∀ k, (∀ v < startFresh, subst v ≠ k) → (stR.env k).live = false
  namedS : ∀ x, stS.env x ≠ .unbound → x ∈ stS.names ∧ x < startFresh
  namedR : ∀ k, stR.env k ≠ .unbound → k ∈ stR.names

private theorem renameSim_initial (startFresh : Nat) :
    RenameSim startFresh [] id startFresh initial initial where
  freshGe := Nat.le_refl _
  genEq := rfl
  childEq := rfl
  substLt := fun _ hv => hv
  substInj := fun _ _ _ _ h => h
  unseenUnbound := fun _ _ _ => ⟨rfl, rfl, rfl⟩
  envEq := fun _ _ => rfl
  freshUnbound := fun _ _ => rfl
  shadowedDead := fun _ _ => rfl
  namedS := fun _ h => absurd rfl h
  namedR := fun _ h => absurd rfl h

private theorem renameSim_bind_fresh {startFresh : Nat} {seen : List Nat} {subst : Nat → Nat}
    {nextFresh : Nat} {stS stR : State} (sim : RenameSim startFresh seen subst nextFresh stS stR)
    {x : Nat} (hx : x < startFresh) (hdead : (stS.env x).live = false)
    {b : Binding} {gen child : Nat} :
    stR.env (allocBinder seen subst nextFresh x).1 = .unbound ∧
    RenameSim startFresh (allocBinder seen subst nextFresh x).2.1
      (allocBinder seen subst nextFresh x).2.2.1
      (allocBinder seen subst nextFresh x).2.2.2
      ⟨x :: stS.names, SourceTaskTrace.bind stS.env x b, gen, child⟩
      ⟨(allocBinder seen subst nextFresh x).1 :: stR.names,
        SourceTaskTrace.bind stR.env (allocBinder seen subst nextFresh x).1 b, gen, child⟩ := by
  by_cases hin : x ∈ seen
  · simp only [allocBinder, hin, ite_true]
    refine ⟨sim.freshUnbound nextFresh (Nat.le_refl _), ?_⟩
    exact {
      freshGe := by have := sim.freshGe; omega
      genEq := rfl
      childEq := rfl
      substLt := by
        intro v hv
        simp only [updateSubst]
        split
        · omega
        · have := sim.substLt v hv; omega
      substInj := by
        intro v hv w hw heq
        simp only [updateSubst] at heq
        split at heq <;> split at heq
        · subst_vars; rfl
        · have := sim.substLt w hw; omega
        · have := sim.substLt v hv; omega
        · exact sim.substInj v hv w hw heq
      unseenUnbound := by
        intro v hv hnotin
        have hne : v ≠ x := fun h => hnotin (h ▸ hin)
        obtain ⟨hs, hS, hR⟩ := sim.unseenUnbound v hv hnotin
        have hvne : v ≠ nextFresh := by have := sim.freshGe; omega
        exact ⟨by simp [updateSubst, hne, hs],
          by simp [SourceTaskTrace.bind, hne, hS],
          by simp [SourceTaskTrace.bind, hvne, hR]⟩
      envEq := by
        intro v hv
        by_cases hvx : v = x
        · subst hvx; simp [updateSubst, SourceTaskTrace.bind]
        · have hne : subst v ≠ nextFresh := by have := sim.substLt v hv; omega
          simp [updateSubst, hvx, SourceTaskTrace.bind, hne, sim.envEq v hv]
      freshUnbound := by
        intro k hk
        have hne : k ≠ nextFresh := by omega
        simp [SourceTaskTrace.bind, hne, sim.freshUnbound k (by omega)]
      shadowedDead := by
        intro k hk
        have hne : k ≠ nextFresh := by
          have := hk x hx
          simp [updateSubst] at this
          exact Ne.symm this
        simp only [SourceTaskTrace.bind, hne, ite_false]
        by_cases hkx : k = subst x
        · subst hkx
          rw [sim.envEq x hx]
          exact hdead
        · apply sim.shadowedDead k
          intro v hv
          by_cases hvx : v = x
          · subst hvx; exact Ne.symm hkx
          · have := hk v hv
            simpa [updateSubst, hvx] using this
      namedS := by
        intro v hv
        by_cases hvx : v = x
        · subst hvx; exact ⟨List.mem_cons_self, hx⟩
        · simp only [SourceTaskTrace.bind, hvx, ite_false] at hv
          obtain ⟨hm, hlt⟩ := sim.namedS v hv
          exact ⟨List.mem_cons_of_mem _ hm, hlt⟩
      namedR := by
        intro k hk
        by_cases hkn : k = nextFresh
        · subst hkn; exact List.mem_cons_self
        · simp only [SourceTaskTrace.bind, hkn, ite_false] at hk
          exact List.mem_cons_of_mem _ (sim.namedR k hk)
    }
  · simp only [allocBinder, hin, ite_false]
    obtain ⟨hsubx, hSx, hRx⟩ := sim.unseenUnbound x hx hin
    refine ⟨hRx, ?_⟩
    exact {
      freshGe := sim.freshGe
      genEq := rfl
      childEq := rfl
      substLt := sim.substLt
      substInj := sim.substInj
      unseenUnbound := by
        intro v hv hnot'
        have hne : v ≠ x := fun h => hnot' (h ▸ List.mem_cons_self)
        have hnot : v ∉ seen := fun h => hnot' (List.mem_cons_of_mem _ h)
        obtain ⟨hs, hS, hR⟩ := sim.unseenUnbound v hv hnot
        exact ⟨hs, by simp [SourceTaskTrace.bind, hne, hS], by simp [SourceTaskTrace.bind, hne, hR]⟩
      envEq := by
        intro v hv
        by_cases hvx : v = x
        · subst hvx; simp [hsubx, SourceTaskTrace.bind]
        · have hne : subst v ≠ x := by
            intro heq
            exact hvx (sim.substInj v hv x hx (heq.trans hsubx.symm))
          simp [SourceTaskTrace.bind, hvx, hne, sim.envEq v hv]
      freshUnbound := by
        intro k hk
        have hne : k ≠ x := by have := sim.freshGe; omega
        simp [SourceTaskTrace.bind, hne, sim.freshUnbound k hk]
      shadowedDead := by
        intro k hk
        have hne : k ≠ x := by
          have := hk x hx
          rw [hsubx] at this
          exact this.symm
        simp only [SourceTaskTrace.bind, hne, ite_false]
        exact sim.shadowedDead k hk
      namedS := by
        intro v hv
        by_cases hvx : v = x
        · subst hvx; exact ⟨List.mem_cons_self, hx⟩
        · simp only [SourceTaskTrace.bind, hvx, ite_false] at hv
          obtain ⟨hm, hlt⟩ := sim.namedS v hv
          exact ⟨List.mem_cons_of_mem _ hm, hlt⟩
      namedR := by
        intro k hk
        by_cases hkx : k = x
        · subst hkx; exact List.mem_cons_self
        · simp only [SourceTaskTrace.bind, hkx, ite_false] at hk
          exact List.mem_cons_of_mem _ (sim.namedR k hk)
    }

private theorem renameSim_spend {startFresh : Nat} {seen : List Nat} {subst : Nat → Nat}
    {nextFresh : Nat} {stS stR : State} (sim : RenameSim startFresh seen subst nextFresh stS stR)
    {x : Nat} (hx : x < startFresh) (hbound : stS.env x ≠ .unbound) :
    RenameSim startFresh seen subst nextFresh
      ⟨stS.names, SourceTaskTrace.bind stS.env x .spent, stS.nextGeneration, stS.nextChild⟩
      ⟨stR.names, SourceTaskTrace.bind stR.env (subst x) .spent, stR.nextGeneration, stR.nextChild⟩ where
  freshGe := sim.freshGe
  genEq := sim.genEq
  childEq := sim.childEq
  substLt := sim.substLt
  substInj := sim.substInj
  unseenUnbound := by
    intro v hv hnotin
    obtain ⟨hs, hS, hR⟩ := sim.unseenUnbound v hv hnotin
    have hne : v ≠ x := fun h => hbound (h ▸ hS)
    have hne' : v ≠ subst x := by
      intro heq
      exact hne (sim.substInj v hv x hx (hs.trans heq))
    exact ⟨hs, by simp [SourceTaskTrace.bind, hne, hS], by simp [SourceTaskTrace.bind, hne', hR]⟩
  envEq := by
    intro v hv
    by_cases hvx : v = x
    · subst hvx; simp [SourceTaskTrace.bind]
    · have hne : subst v ≠ subst x := fun heq => hvx (sim.substInj v hv x hx heq)
      simp [SourceTaskTrace.bind, hvx, hne, sim.envEq v hv]
  freshUnbound := by
    intro k hk
    have hne : k ≠ subst x := by have := sim.substLt x hx; omega
    simp [SourceTaskTrace.bind, hne, sim.freshUnbound k hk]
  shadowedDead := by
    intro k hk
    have hne : k ≠ subst x := (hk x hx).symm
    simp only [SourceTaskTrace.bind, hne, ite_false]
    exact sim.shadowedDead k hk
  namedS := by
    intro v hv
    by_cases hvx : v = x
    · subst hvx; exact sim.namedS v hbound
    · simp only [SourceTaskTrace.bind, hvx, ite_false] at hv
      exact sim.namedS v hv
  namedR := by
    intro k hk
    by_cases hkx : k = subst x
    · subst hkx
      apply sim.namedR (subst x)
      rw [sim.envEq x hx]
      exact hbound
    · simp only [SourceTaskTrace.bind, hkx, ite_false] at hk
      exact sim.namedR k hk

private theorem lower_tail_none_of_live_shadowed {workers : List Worker} {startFresh : Nat}
    {seen : List Nat} {subst : Nat → Nat} {nextFresh : Nat} {stS stR : State}
    (sim : RenameSim startFresh seen subst nextFresh stS stR)
    {x : Nat} (hx : x < startFresh) (hlive : (stS.env x).live = true)
    {body : List Stmt} {ret : Ret} (hmax : maxBodyVar body < startFresh)
    {stR1 : State}
    (hstep : stR1.env (subst x) = stS.env x ∧ subst x ∈ stR1.names) :
    ∀ stFinal more,
      lowerBody workers stR1
        (renameBody seen (updateSubst subst x nextFresh) (nextFresh + 1) body ret).1 =
        some (stFinal, more) →
      stFinal.names.all (fun z => !(stFinal.env z).live) = false := by
  have hbound : stS.env x ≠ .unbound := by
    intro h
    rw [h] at hlive
    cases hlive
  intro stFinal more hbody
  have havoid : ∀ s ∈ (renameBody seen (updateSubst subst x nextFresh) (nextFresh + 1) body ret).1,
      ¬ stmtMentions (subst x) s := by
    apply renameBody_avoids (startFresh := startFresh)
    · have := sim.freshGe; omega
    · exact hmax
    · have := sim.substLt x hx; omega
    · intro v hv
      simp only [updateSubst]
      split
      · have := sim.substLt x hx; omega
      · rename_i hne
        intro heq
        exact hne (sim.substInj v hv x hx heq)
    · intro hlt
      by_cases hmem : subst x ∈ seen
      · exact hmem
      · exfalso
        have hsub := (sim.unseenUnbound (subst x) hlt hmem).1
        have hSx := (sim.unseenUnbound (subst x) hlt hmem).2.1
        have hxeq : subst x = x := sim.substInj (subst x) hlt x hx hsub
        rw [hxeq] at hSx
        exact hbound hSx
  obtain ⟨henv, hmem⟩ := lowerBody_preserves_unmentioned hbody havoid
  have hfinalLive : (stFinal.env (subst x)).live = true := by
    rw [henv, hstep.1]
    exact hlive
  have hfinalMem : subst x ∈ stFinal.names := hmem hstep.2
  cases hall : stFinal.names.all (fun z => !(stFinal.env z).live) with
  | false => rfl
  | true =>
      have hfalse := List.all_eq_true.mp hall (subst x) hfinalMem
      simp [hfinalLive] at hfalse

private theorem prepend_events_eq (evs : List Event)
    (f1 f2 : Option (State × List Event)) (r1 r2 : Ret)
    (h : (match f1 with
          | none => none
          | some (st, more) =>
              if st.names.all (fun x => !(st.env x).live) then
                match resultValue st r1 with
                | none => none
                | some value => some (more ++ [Event.completed 0 (.i32 value)])
              else none) =
         (match f2 with
          | none => none
          | some (st, more) =>
              if st.names.all (fun x => !(st.env x).live) then
                match resultValue st r2 with
                | none => none
                | some value => some (more ++ [Event.completed 0 (.i32 value)])
              else none)) :
    (match (match f1 with | none => none | some (st, more) => some (st, evs ++ more)) with
     | none => none
     | some (st, events) =>
         if st.names.all (fun x => !(st.env x).live) then
           match resultValue st r1 with
           | none => none
           | some value => some (events ++ [Event.completed 0 (.i32 value)])
         else none) =
    (match (match f2 with | none => none | some (st, more) => some (st, evs ++ more)) with
     | none => none
     | some (st, events) =>
         if st.names.all (fun x => !(st.env x).live) then
           match resultValue st r2 with
           | none => none
           | some value => some (events ++ [Event.completed 0 (.i32 value)])
         else none) := by
  have hstep : ∀ (f : Option (State × List Event)) (r : Ret),
      (match (match f with | none => none | some (st, more) => some (st, evs ++ more)) with
       | none => none
       | some (st, events) =>
           if st.names.all (fun x => !(st.env x).live) then
             match resultValue st r with
             | none => none
             | some value => some (events ++ [Event.completed 0 (.i32 value)])
           else none) =
      Option.map (evs ++ ·)
        (match f with
         | none => none
         | some (st, more) =>
             if st.names.all (fun x => !(st.env x).live) then
               match resultValue st r with
               | none => none
               | some value => some (more ++ [Event.completed 0 (.i32 value)])
             else none) := by
    intro f r
    cases f with
    | none => rfl
    | some p =>
        cases p with | mk st more =>
        cases ha : st.names.all (fun x => !(st.env x).live) with
        | false => simp [ha]
        | true =>
            cases hr : resultValue st r with
            | none => simp [ha, hr]
            | some value => simp [ha, hr, List.append_assoc]
  rw [hstep f1 r1, hstep f2 r2, h]

private theorem lower_renameBody_eq {workers : List Worker} {startFresh : Nat} :
    ∀ {body : List Stmt} {ret : Ret} {seen : List Nat} {subst : Nat → Nat} {nextFresh : Nat}
      {stS stR : State},
      RenameSim startFresh seen subst nextFresh stS stR →
      maxBodyVar body < startFresh →
      maxRetVar ret < startFresh →
      (match lowerBody workers stR (renameBody seen subst nextFresh body ret).1 with
       | none => none
       | some (st, events) =>
           if st.names.all (fun x => !(st.env x).live) then
             match resultValue st (renameBody seen subst nextFresh body ret).2 with
             | none => none
             | some value => some (events ++ [Event.completed 0 (.i32 value)])
           else none) =
      (match lowerBodyShadowed workers stS body with
       | none => none
       | some (st, events) =>
           if st.names.all (fun x => !(st.env x).live) then
             match resultValue st ret with
             | none => none
             | some value => some (events ++ [Event.completed 0 (.i32 value)])
           else none) := by
  intro body
  induction body with
  | nil =>
      intro ret seen subst nextFresh stS stR sim _ hret
      have hall : stR.names.all (fun k => !(stR.env k).live) =
          stS.names.all (fun v => !(stS.env v).live) := by
        cases hR : stR.names.all (fun k => !(stR.env k).live) <;>
          cases hS : stS.names.all (fun v => !(stS.env v).live)
        · rfl
        · exfalso
          have hnotR : ∃ k ∈ stR.names, (stR.env k).live = true := by
            rw [List.all_eq_false] at hR
            rcases hR with ⟨k, hk, hlive⟩
            exact ⟨k, hk, by simpa using hlive⟩
          rcases hnotR with ⟨k, _, hlive⟩
          have hex : ∃ v, v < startFresh ∧ subst v = k := by
            apply Classical.byContradiction
            intro hno
            have hall' : ∀ v < startFresh, subst v ≠ k := fun v hv heq => hno ⟨v, hv, heq⟩
            have hdead := sim.shadowedDead k hall'
            rw [hlive] at hdead
            cases hdead
          rcases hex with ⟨v, hv, rfl⟩
          have hliveS : (stS.env v).live = true := by rw [← sim.envEq v hv]; exact hlive
          have hboundS : stS.env v ≠ .unbound := by intro h; rw [h] at hliveS; cases hliveS
          have hvmem : v ∈ stS.names := (sim.namedS v hboundS).1
          have hfalse := List.all_eq_true.mp hS v hvmem
          simp [hliveS] at hfalse
        · exfalso
          have hnotS : ∃ v ∈ stS.names, (stS.env v).live = true := by
            rw [List.all_eq_false] at hS
            rcases hS with ⟨v, hv, hlive⟩
            exact ⟨v, hv, by simpa using hlive⟩
          rcases hnotS with ⟨v, _, hlive⟩
          have hboundS : stS.env v ≠ .unbound := by intro h; rw [h] at hlive; cases hlive
          have hvlt : v < startFresh := (sim.namedS v hboundS).2
          have hliveR : (stR.env (subst v)).live = true := by rw [sim.envEq v hvlt]; exact hlive
          have hboundR : stR.env (subst v) ≠ .unbound := by intro h; rw [h] at hliveR; cases hliveR
          have hkmem : subst v ∈ stR.names := sim.namedR (subst v) hboundR
          have hfalse := List.all_eq_true.mp hR (subst v) hkmem
          simp [hliveR] at hfalse
        · rfl
      cases ret with
      | lit v =>
          simp only [renameBody, lowerBody, lowerBodyShadowed, resultValue, hall]
      | var x =>
          simp only [maxRetVar] at hret
          simp only [renameBody, lowerBody, lowerBodyShadowed, resultValue, hall, sim.envEq x hret]
  | cons stmt rest ih =>
      intro ret seen subst nextFresh stS stR sim hmax hret
      have hmaxStmt : maxStmtVar stmt < startFresh := by simp only [maxBodyVar] at hmax; omega
      have hmaxRest : maxBodyVar rest < startFresh := by simp only [maxBodyVar] at hmax; omega
      cases stmt with
      | alloc x value =>
          simp only [maxStmtVar] at hmaxStmt
          simp only [renameBody, lowerBody, lowerBodyShadowed, lowerStmt, lowerStmtShadowed]
          cases hlive : (stS.env x).live with
          | false =>
              obtain ⟨hunb, sim'⟩ := renameSim_bind_fresh sim hmaxStmt hlive
                (b := .buffer stS.nextGeneration value)
                (gen := stS.nextGeneration + 1) (child := stS.nextChild)
              by_cases hval : value < literalLimit
              · simp only [Bool.not_false, hval, and_self, ite_true, hunb, sim.genEq, sim.childEq]
                exact prepend_events_eq [.allocated 0 stS.nextGeneration value] _ _ _ _
                  (ih sim' hmaxRest hret)
              · simp [hval]
          | true =>
              simp only [Bool.not_true]
              have hbound : stS.env x ≠ .unbound := by intro h; rw [h] at hlive; cases hlive
              have hxin : x ∈ seen := by
                by_cases hm : x ∈ seen
                · exact hm
                · exact absurd (sim.unseenUnbound x hmaxStmt hm).2.1 hbound
              by_cases hval : value < literalLimit
              · have hunb : stR.env nextFresh = .unbound := sim.freshUnbound nextFresh (Nat.le_refl _)
                have hne : subst x ≠ nextFresh := by have := sim.substLt x hmaxStmt; omega
                have hmem : subst x ∈ stR.names := sim.namedR (subst x) (by rw [sim.envEq x hmaxStmt]; exact hbound)
                simp only [allocBinder, hxin, ite_true, hunb, hval, and_self, Bool.false_eq_true,
                  false_and, ite_false]
                cases h1 : lowerBody workers
                    ⟨nextFresh :: stR.names, SourceTaskTrace.bind stR.env nextFresh (.buffer stR.nextGeneration value),
                      stR.nextGeneration + 1, stR.nextChild⟩
                    (renameBody seen (updateSubst subst x nextFresh) (nextFresh + 1) rest ret).1 with
                | none => rfl
                | some p1 =>
                    cases p1 with | mk stFinal more =>
                    have hfail := lower_tail_none_of_live_shadowed (workers := workers) (ret := ret)
                      sim hmaxStmt hlive hmaxRest
                      (stR1 := ⟨nextFresh :: stR.names,
                        SourceTaskTrace.bind stR.env nextFresh (.buffer stR.nextGeneration value),
                        stR.nextGeneration + 1, stR.nextChild⟩)
                      ⟨by simp [SourceTaskTrace.bind, hne, sim.envEq x hmaxStmt], List.mem_cons_of_mem _ hmem⟩
                    simp [hfail stFinal more h1]
              · simp [hval]
      | spawn hvar w x =>
          simp only [maxStmtVar] at hmaxStmt
          have hh : hvar < startFresh := by omega
          have hx : x < startFresh := by omega
          simp only [renameBody, lowerBody, lowerBodyShadowed, lowerStmt, lowerStmtShadowed,
            sim.envEq x hx]
          cases hw : workers[w]? with
          | none => rfl
          | some code =>
              cases hbuf : stS.env x with
              | unbound | spent | unit | int _ | handle _ _ _ _ => rfl
              | buffer gen val =>
                  have hboundx : stS.env x ≠ .unbound := by simp [hbuf]
                  have sim1 := renameSim_spend sim hx hboundx
                  cases hlive : (SourceTaskTrace.bind stS.env x .spent hvar).live with
                  | false =>
                      obtain ⟨hunb, sim2⟩ := renameSim_bind_fresh sim1 hh hlive
                        (b := .handle stS.nextChild code gen val)
                        (gen := stS.nextGeneration) (child := stS.nextChild + 1)
                      have hunb' : stR.env (allocBinder seen subst nextFresh hvar).1 = .unbound := by
                        dsimp only at hunb
                        by_cases hne : (allocBinder seen subst nextFresh hvar).1 = subst x
                        · exfalso
                          have hsp : (SourceTaskTrace.bind stR.env (subst x) .spent)
                              (allocBinder seen subst nextFresh hvar).1 = .spent := by
                            simp [SourceTaskTrace.bind, hne]
                          rw [hunb] at hsp
                          cases hsp
                        · simpa [SourceTaskTrace.bind, hne] using hunb
                      simp only [Bool.not_false, ite_true, hunb', sim.genEq, sim.childEq]
                      exact prepend_events_eq [.spawned stS.nextChild w] _ _ _ _
                        (ih sim2 hmaxRest hret)
                  | true =>
                      simp only [Bool.not_true]
                      have hboundh : SourceTaskTrace.bind stS.env x .spent hvar ≠ .unbound := by
                        intro h; rw [h] at hlive; cases hlive
                      have hhin : hvar ∈ seen := by
                        by_cases hm : hvar ∈ seen
                        · exact hm
                        · exact absurd (sim1.unseenUnbound hvar hh hm).2.1 hboundh
                      have hunb : stR.env nextFresh = .unbound := sim.freshUnbound nextFresh (Nat.le_refl _)
                      have hne : subst hvar ≠ nextFresh := by have := sim.substLt hvar hh; omega
                      have hmem : subst hvar ∈ stR.names :=
                        sim1.namedR (subst hvar) (by rw [sim1.envEq hvar hh]; exact hboundh)
                      simp only [allocBinder, hhin, ite_true, hunb, Bool.false_eq_true, ite_false]
                      cases h1 : lowerBody workers
                          ⟨nextFresh :: stR.names,
                            SourceTaskTrace.bind (SourceTaskTrace.bind stR.env (subst x) .spent) nextFresh
                              (.handle stR.nextChild code gen val),
                            stR.nextGeneration, stR.nextChild + 1⟩
                          (renameBody seen (updateSubst subst hvar nextFresh) (nextFresh + 1) rest ret).1 with
                      | none => rfl
                      | some p1 =>
                          cases p1 with | mk stFinal more =>
                          have hfail := lower_tail_none_of_live_shadowed (workers := workers) (ret := ret)
                            sim1 hh hlive hmaxRest
                            (stR1 := ⟨nextFresh :: stR.names,
                              SourceTaskTrace.bind (SourceTaskTrace.bind stR.env (subst x) .spent) nextFresh
                                (.handle stR.nextChild code gen val),
                              stR.nextGeneration, stR.nextChild + 1⟩)
                            ⟨by
                              have heq1 := sim1.envEq hvar hh
                              simp only [SourceTaskTrace.bind, hne, ite_false]
                              exact heq1,
                             List.mem_cons_of_mem _ hmem⟩
                          simp [hfail stFinal more h1]
      | join y hvar =>
          simp only [maxStmtVar] at hmaxStmt
          have hy : y < startFresh := by omega
          have hh : hvar < startFresh := by omega
          simp only [renameBody, lowerBody, lowerBodyShadowed, lowerStmt, lowerStmtShadowed,
            sim.envEq hvar hh]
          cases hhan : stS.env hvar with
          | unbound | spent | unit | int _ | buffer _ _ => rfl
          | handle child code gen val =>
              have hboundh : stS.env hvar ≠ .unbound := by simp [hhan]
              have sim1 := renameSim_spend sim hh hboundh
              cases hlive : (SourceTaskTrace.bind stS.env hvar .spent y).live with
              | false =>
                  obtain ⟨hunb, sim2⟩ := renameSim_bind_fresh sim1 hy hlive
                    (b := workerResult code gen val)
                    (gen := stS.nextGeneration) (child := stS.nextChild)
                  have hunb' : stR.env (allocBinder seen subst nextFresh y).1 = .unbound := by
                    dsimp only at hunb
                    by_cases hne : (allocBinder seen subst nextFresh y).1 = subst hvar
                    · exfalso
                      have hsp : (SourceTaskTrace.bind stR.env (subst hvar) .spent)
                          (allocBinder seen subst nextFresh y).1 = .spent := by
                        simp [SourceTaskTrace.bind, hne]
                      rw [hunb] at hsp
                      cases hsp
                    · simpa [SourceTaskTrace.bind, hne] using hunb
                  simp only [Bool.not_false, ite_true, hunb', sim.genEq, sim.childEq]
                  exact prepend_events_eq (workerEvents code child gen val ++ [.joined child]) _ _ _ _
                    (ih sim2 hmaxRest hret)
              | true =>
                  simp only [Bool.not_true]
                  have hboundy : SourceTaskTrace.bind stS.env hvar .spent y ≠ .unbound := by
                    intro h; rw [h] at hlive; cases hlive
                  have hyin : y ∈ seen := by
                    by_cases hm : y ∈ seen
                    · exact hm
                    · exact absurd (sim1.unseenUnbound y hy hm).2.1 hboundy
                  have hunb : stR.env nextFresh = .unbound := sim.freshUnbound nextFresh (Nat.le_refl _)
                  have hne : subst y ≠ nextFresh := by have := sim.substLt y hy; omega
                  have hmem : subst y ∈ stR.names :=
                    sim1.namedR (subst y) (by rw [sim1.envEq y hy]; exact hboundy)
                  simp only [allocBinder, hyin, ite_true, hunb, Bool.false_eq_true, ite_false]
                  cases h1 : lowerBody workers
                      ⟨nextFresh :: stR.names,
                        SourceTaskTrace.bind (SourceTaskTrace.bind stR.env (subst hvar) .spent) nextFresh
                          (workerResult code gen val),
                        stR.nextGeneration, stR.nextChild⟩
                      (renameBody seen (updateSubst subst y nextFresh) (nextFresh + 1) rest ret).1 with
                  | none => rfl
                  | some p1 =>
                      cases p1 with | mk stFinal more =>
                      have hfail := lower_tail_none_of_live_shadowed (workers := workers) (ret := ret)
                        sim1 hy hlive hmaxRest
                        (stR1 := ⟨nextFresh :: stR.names,
                          SourceTaskTrace.bind (SourceTaskTrace.bind stR.env (subst hvar) .spent) nextFresh
                            (workerResult code gen val),
                          stR.nextGeneration, stR.nextChild⟩)
                        ⟨by
                          have heq1 := sim1.envEq y hy
                          simp only [SourceTaskTrace.bind, hne, ite_false]
                          exact heq1,
                         List.mem_cons_of_mem _ hmem⟩
                      simp [hfail stFinal more h1]
      | read y x =>
          simp only [maxStmtVar] at hmaxStmt
          have hy : y < startFresh := by omega
          have hx : x < startFresh := by omega
          simp only [renameBody, lowerBody, lowerBodyShadowed, lowerStmt, lowerStmtShadowed,
            sim.envEq x hx]
          cases hbuf : stS.env x with
          | unbound | spent | unit | int _ | handle _ _ _ _ => rfl
          | buffer gen val =>
              cases hlive : (stS.env y).live with
              | false =>
                  obtain ⟨hunb, sim'⟩ := renameSim_bind_fresh sim hy hlive
                    (b := .int val)
                    (gen := stS.nextGeneration) (child := stS.nextChild)
                  simp only [Bool.not_false, ite_true, hunb, sim.genEq, sim.childEq]
                  exact prepend_events_eq [.read 0 gen val] _ _ _ _
                    (ih sim' hmaxRest hret)
              | true =>
                  simp only [Bool.not_true]
                  have hboundy : stS.env y ≠ .unbound := by intro h; rw [h] at hlive; cases hlive
                  have hyin : y ∈ seen := by
                    by_cases hm : y ∈ seen
                    · exact hm
                    · exact absurd (sim.unseenUnbound y hy hm).2.1 hboundy
                  have hunb : stR.env nextFresh = .unbound := sim.freshUnbound nextFresh (Nat.le_refl _)
                  have hne : subst y ≠ nextFresh := by have := sim.substLt y hy; omega
                  have hmem : subst y ∈ stR.names :=
                    sim.namedR (subst y) (by rw [sim.envEq y hy]; exact hboundy)
                  simp only [allocBinder, hyin, ite_true, hunb, Bool.false_eq_true, ite_false]
                  cases h1 : lowerBody workers
                      ⟨nextFresh :: stR.names, SourceTaskTrace.bind stR.env nextFresh (.int val),
                        stR.nextGeneration, stR.nextChild⟩
                      (renameBody seen (updateSubst subst y nextFresh) (nextFresh + 1) rest ret).1 with
                  | none => rfl
                  | some p1 =>
                      cases p1 with | mk stFinal more =>
                      have hfail := lower_tail_none_of_live_shadowed (workers := workers) (ret := ret)
                        sim hy hlive hmaxRest
                        (stR1 := ⟨nextFresh :: stR.names, SourceTaskTrace.bind stR.env nextFresh (.int val),
                          stR.nextGeneration, stR.nextChild⟩)
                        ⟨by simp [SourceTaskTrace.bind, hne, sim.envEq y hy], List.mem_cons_of_mem _ hmem⟩
                      simp [hfail stFinal more h1]
      | drop x =>
          simp only [maxStmtVar] at hmaxStmt
          simp only [renameBody, lowerBody, lowerBodyShadowed, lowerStmt, lowerStmtShadowed,
            sim.envEq x hmaxStmt]
          cases hbuf : stS.env x with
          | unbound | spent | unit | int _ | handle _ _ _ _ => rfl
          | buffer gen val =>
              have hboundx : stS.env x ≠ .unbound := by simp [hbuf]
              have sim' := renameSim_spend sim hmaxStmt hboundx
              exact prepend_events_eq [.dropped 0 gen] _ _ _ _ (ih sim' hmaxRest hret)

/-- **Alpha-renaming equivalence**: lowering the renamed program via the
non-shadowing `SourceTaskTrace.lower` computes the exact same result as
shadowing-aware lowering `lowerShadowed`. -/
theorem lower_renameShadowed_eq_lowerShadowed (p : Program) :
    lower (renameShadowed p) = lowerShadowed p := by
  unfold lower lowerShadowed renameShadowed
  exact lower_renameBody_eq (renameSim_initial (maxProgramVar p + 1))
    (by unfold maxProgramVar; omega) (by unfold maxProgramVar; omega)

private theorem lowerStmtShadowed_of_lowerStmt {workers : List Worker} {st st' : State}
    {s : Stmt} {events : List Event}
    (h : lowerStmt workers st s = some (st', events)) :
    lowerStmtShadowed workers st s = some (st', events) := by
  cases s with
  | alloc x value =>
      simp only [lowerStmt] at h
      split at h
      · rename_i hok
        cases h
        simp [lowerStmtShadowed, hok.1, hok.2, Binding.live]
      · cases h
  | spawn hvar w x =>
      simp only [lowerStmt] at h
      split at h
      · rename_i code gen val hw hx
        split at h
        · rename_i hunb
          cases h
          have hne : hvar ≠ x := by intro heq; rw [heq, hx] at hunb; cases hunb
          simp [lowerStmtShadowed, hw, hx, SourceTaskTrace.bind, hne, hunb, Binding.live]
        · cases h
      · cases h
  | join y hvar =>
      simp only [lowerStmt] at h
      split at h
      · rename_i child code gen val hh
        split at h
        · rename_i hunb
          cases h
          have hne : y ≠ hvar := by intro heq; rw [heq, hh] at hunb; cases hunb
          simp [lowerStmtShadowed, hh, SourceTaskTrace.bind, hne, hunb, Binding.live]
        · cases h
      · cases h
  | read y x =>
      simp only [lowerStmt] at h
      split at h
      · rename_i gen val hx
        split at h
        · rename_i hunb
          cases h
          simp [lowerStmtShadowed, hx, hunb, Binding.live]
        · cases h
      · cases h
  | drop x =>
      exact h

private theorem lowerBodyShadowed_of_lowerBody {workers : List Worker} :
    ∀ {body : List Stmt} {st st' : State} {events : List Event},
      lowerBody workers st body = some (st', events) →
      lowerBodyShadowed workers st body = some (st', events) := by
  intro body
  induction body with
  | nil =>
      intro st st' events h
      simpa [lowerBody, lowerBodyShadowed] using h
  | cons s rest ih =>
      intro st st' events h
      simp only [lowerBody] at h
      split at h
      · cases h
      · rename_i st1 ev1 h1
        split at h
        · cases h
        · rename_i st2 ev2 h2
          cases h
          simp [lowerBodyShadowed, lowerStmtShadowed_of_lowerStmt h1, ih h2]

theorem lowerShadowed_of_lower {p : Program} {t : List Event}
    (h : lower p = some t) : lowerShadowed p = some t := by
  unfold lower at h
  unfold lowerShadowed
  split at h
  · cases h
  · rename_i st events hb
    rw [lowerBodyShadowed_of_lowerBody hb]
    exact h

/-- **Alpha-renaming preserves lowering/acceptance**: every program accepted by
`SourceTaskTrace.lower` is still accepted with the exact same trace after
`renameShadowed`. -/
theorem renameShadowed_preserves_lower {p : Program} {t : List Event}
    (h : lower p = some t) : lower (renameShadowed p) = some t := by
  rw [lower_renameShadowed_eq_lowerShadowed]
  exact lowerShadowed_of_lower h

/-- Every program accepted under shadowing lowers (via `renameShadowed`) to an
F02-ordered trace. -/
theorem lowerShadowed_trace_is_ordered {p : Program} {t : List Event}
    (h : lowerShadowed p = some t) : checkOrder t = 0 := by
  rw [← lower_renameShadowed_eq_lowerShadowed] at h
  exact accepted_program_trace_is_ordered h

/-- End-to-end from source tokens: any token stream that parses to `p` and
lowers after alpha-renaming yields an F02-ordered trace. -/
theorem parsed_renamed_trace_is_ordered {tokens : List Token} {p : Program} {t : List Event}
    (hp : parseProgram tokens = some p) (hl : lower (renameShadowed p) = some t) :
    checkOrder t = 0 := by
  have _ := (parseProgram_eq_some_iff tokens p).mp hp
  exact accepted_program_trace_is_ordered hl

/-- End-to-end with single reads: the F02 reference check admits the trace. -/
theorem parsed_renamed_trace_is_declared {tokens : List Token} {p : Program} {t : List Event}
    (hp : parseProgram tokens = some p) (hl : lower (renameShadowed p) = some t)
    (single : readsOnce t = true) : declare t = 0 := by
  have _ := (parseProgram_eq_some_iff tokens p).mp hp
  exact accepted_program_trace_is_declared hl single

/-! ## Concrete witnesses (non-vacuity and shadowing boundary) -/

/-- The shadowing example from `shadowing_in_a_nested_arm_is_outside_the_fragment`:
refused by `lower`, accepted after `renameShadowed` with the expected trace. -/
def shadowedNestedArmProgram : Program :=
  ⟨[], [.alloc 0 5, .drop 0, .alloc 0 6, .drop 0], .lit 1⟩

theorem shadowing_example_renamed_and_accepted :
    lower shadowedNestedArmProgram = none ∧
    lower (renameShadowed shadowedNestedArmProgram) =
      some [.allocated 0 1 5, .dropped 0 1, .allocated 0 2 6, .dropped 0 2,
        .completed 0 (.i32 1)] := by
  decide

/-- Round-trip witness on CT01's program from tokens through parsing and lowering. -/
theorem ct01_tokens_roundtrip :
    parseProgram (printProgram ct01Program) = some ct01Program ∧
    lowerTokens (printProgram ct01Program) = some roundTrip := by
  decide

end QCore.TaskTraceSourceGrammar
