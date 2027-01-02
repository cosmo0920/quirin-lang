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
# Card `W48-LIBCURL-TYPECHECK-STUBS`: fail-closed treatment of libcurl `typecheck-gcc.h` warning stubs

Formalizes the fail-closed gateway semantics for libcurl's `typecheck-gcc.h`
compile-time warning stubs (`_curl_easy_setopt_err_*`,
`Wcurl_easy_setopt_err_*`, `Wcurl_easy_getinfo_err_*`) and the
`curl_easy_setopt` / `curl_easy_getinfo` GCC statement-expression (`({ ... })`)
macro wrappers.

## Background (from `W48-LIBCURL-CONTRACT-PLUGIN`)

In pinned libcurl 8.18.0 (`include/curl/typecheck-gcc.h:271-274`), `CURLWARNING`
defines 52 `static void` stubs (a superset of the 44 names observed in the
Fluent Bit `046accf6` librdkafka census) with
`__attribute__((__warning__(...))) __attribute__((__unused__)) __attribute__((__noinline__))`
whose entire body is `__asm__("");`. The `curl_easy_setopt` macro (lines 44–46)
expands to `__extension__({ if (__builtin_constant_p(option)) { ... } ... })`
and invokes those warning stubs inside compiler-folded type checks.

Because these stubs are not libcurl runtime calls, the libcurl contract plugin
binds none of them and gives none a contract. Under hard invariant 1
(fail-closed):

1. Inline assembly (`__asm__("")`, `GCCAsmStmt`) is outside the custody
   projection, so W4 bottom-up summary derivation publishes **no** summary for
   any `CURLWARNING` stub body, and undeclared stubs likewise have no summary.
2. Calls to uncontracted warning stubs — whether direct or nested inside a
   `typecheck-gcc.h` `({ ... })` macro wrapper (in either an admitted Route G
   position or an unadmitted position) — stay `Unknown` without optimistic
   fallback, even when `__builtin_constant_p(option)` would fold the branch
   away during compilation.
3. Direct calls to a contracted `curl_easy_setopt` / `curl_easy_getinfo`
   (e.g., under `-DCURL_DISABLE_TYPECHECK` or parenthesized function calls
   suppressing macro expansion) certify `Safe` when custody obligations hold,
   while preserving `Unsafe` leak detection when custody is violated.

Paired with:
* `crates/qcore-c-gateway/src/legacy_c.rs` (inline assembly unsupported ->
  `Unknown`; uncontracted calls -> `Unknown`),
* `crates/qcore-c-gateway/src/legacy_callee_scope.rs` and `legacy_summary.rs`
  (W4 derivation only publishes validated `Safe` internal-linkage summaries),
* `crates/qcore-c-gateway/src/legacy_statement_expression.rs` (Route G lowers
  admitted `StmtExpr` blocks through the ordinary statement walker and refuses
  unadmitted positions),
* `crates/qcore-c-gateway/tests/w48_libcurl_typecheck_stubs.rs`
  (LLP64-safe integration test).
-/

namespace QCore.W48LibcurlTypecheckStubs

/-! ## 1. Four-value verdict lattice (§L21.2) -/

/-- Four-value analysis verdict ordered `safe < pending < unknown < unsafe_`. -/
inductive Verdict where
  | safe
  | pending
  | unknown
  | unsafe_
  deriving DecidableEq, Repr

def verdictRank : Verdict → Nat
  | .safe    => 0
  | .pending => 1
  | .unknown => 2
  | .unsafe_ => 3

/-- Lattice join of two verdicts (`Safe < Pending < Unknown < Unsafe`). -/
def joinVerdict (a b : Verdict) : Verdict :=
  if verdictRank a ≥ verdictRank b then a else b

/-! ## 2. Warning stub bodies, contract standing, and call-site shapes -/

/-- Body form of a `typecheck-gcc.h` warning stub in the translation unit. -/
inductive StubBodyKind where
  /-- No definition in the translation unit (forward-declared or absent). -/
  | undeclared
  /-- `CURLWARNING` form: `static void ... id(void) { __asm__(""); }`. -/
  | curlWarningEmptyAsm
  /-- Any other inline assembly (`GCCAsmStmt` / `MSAsmStmt`) body. -/
  | otherInlineAsm
  /-- Empty C compound body `{}` with no inline assembly. -/
  | emptyBodyNoAsm
  deriving DecidableEq, Repr

/-- Whether a callee carries an explicit contract in the active environment. -/
inductive ContractStanding where
  /-- No contract (e.g. all 52 `Wcurl_*_err_*` stubs in libcurl 8.18.0). -/
  | uncontracted
  /-- Validated/active contract (e.g. direct `curl_easy_setopt` under test). -/
  | contracted
  deriving DecidableEq, Repr

/-- Summary published by W4 bottom-up derivation for a helper body. -/
inductive DerivedSummary where
  /-- Validated no-custody-effect summary (0-arg void helper with no asm). -/
  | noEffect
  deriving DecidableEq, Repr

/-- Call-site expansion shape at a `curl_easy_setopt` / `curl_easy_getinfo` site. -/
inductive CallSiteShape where
  /-- Direct function call without `typecheck-gcc.h` macro expansion
      (e.g. `-DCURL_DISABLE_TYPECHECK` or `(curl_easy_setopt)(...)`). -/
  | directCall
  /-- `typecheck-gcc.h` `__extension__({ if (__builtin_constant_p(...)) { stub(); } real(...); })`
      in a Route G admitted position (discarded, initializer, assigned, returned). -/
  | typecheckStmtExprAdmittedPos
  /-- `typecheck-gcc.h` `({ ... })` macro in an unadmitted position
      (e.g. condition operand `if (curl_easy_setopt(...) != 0)`). -/
  | typecheckStmtExprUnadmittedPos
  deriving DecidableEq, Repr

/-! ## 3. W4 derivation and fail-closed call-site evaluation -/

/-- W4 bottom-up summary derivation for a warning stub definition.
    `internalLinkage = true` iff `static` is present and `extern` is absent.
    Any inline assembly (`__asm__("")` or other `GCCAsmStmt`) fails closed and
    publishes no summary; undeclared or external-linkage definitions likewise
    publish no summary. -/
def deriveStubSummary (body : StubBodyKind) (internalLinkage : Bool) : Option DerivedSummary :=
  match body, internalLinkage with
  | .undeclared, _          => none
  | .curlWarningEmptyAsm, _ => none
  | .otherInlineAsm, _      => none
  | .emptyBodyNoAsm, false  => none
  | .emptyBodyNoAsm, true   => some .noEffect

/-- Verdict of invoking a single warning stub, given its contract standing,
    body form, and linkage. Uncontracted stubs without a W4 summary stay
    fail-closed `unknown`. -/
def evalStubCall
    (standing : ContractStanding)
    (body : StubBodyKind)
    (internalLinkage : Bool) : Verdict :=
  match standing with
  | .contracted => .safe
  | .uncontracted =>
    match deriveStubSummary body internalLinkage with
    | some .noEffect => .safe
    | none           => .unknown

/-- Verdict of a `curl_easy_setopt` / `curl_easy_getinfo` call site.
    `builtinConstantPDead` records whether the compiler would fold the
    `__builtin_constant_p` guard to false; the gateway does **not** use this
    for optimistic branch elimination, so it never discharges an uncontracted
    stub call inside `({ ... })`. -/
def evalCallSite
    (shape : CallSiteShape)
    (realCallStanding : ContractStanding)
    (stubStanding : ContractStanding)
    (stubBody : StubBodyKind)
    (stubInternalLinkage : Bool)
    (_builtinConstantPDead : Bool) : Verdict :=
  let realVerdict :=
    match realCallStanding with
    | .contracted   => .safe
    | .uncontracted => .unknown
  match shape with
  | .directCall => realVerdict
  | .typecheckStmtExprAdmittedPos =>
    -- Route G lowers the block's statements in order; `__builtin_constant_p`
    -- is an unmodeled condition and the stub call is evaluated conservatively.
    let stubVerdict := evalStubCall stubStanding stubBody stubInternalLinkage
    joinVerdict .unknown (joinVerdict stubVerdict realVerdict)
  | .typecheckStmtExprUnadmittedPos =>
    -- Route G refuses statement expressions outside admitted positions.
    .unknown

/-- Caller verdict combining the call-site verdict with the caller's own
    resource custody check (`custodyOk = false` models a detected leak or
    double-free -> `unsafe_`). -/
def evalCaller
    (shape : CallSiteShape)
    (realCallStanding : ContractStanding)
    (stubStanding : ContractStanding)
    (stubBody : StubBodyKind)
    (stubInternalLinkage : Bool)
    (builtinConstantPDead : Bool)
    (custodyOk : Bool) : Verdict :=
  let callVerdict :=
    evalCallSite shape realCallStanding stubStanding stubBody stubInternalLinkage builtinConstantPDead
  let custodyVerdict := if custodyOk then .safe else .unsafe_
  joinVerdict callVerdict custodyVerdict

/-! ## 4. Lattice properties -/

theorem joinVerdict_unknown_never_safe (v : Verdict) :
    joinVerdict .unknown v ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_right_unknown_never_safe (v : Verdict) :
    joinVerdict v .unknown ≠ .safe := by
  cases v <;> decide

theorem joinVerdict_unsafe_dominates_left (v : Verdict) :
    joinVerdict .unsafe_ v = .unsafe_ := by
  cases v <;> rfl

theorem joinVerdict_unsafe_dominates_right (v : Verdict) :
    joinVerdict v .unsafe_ = .unsafe_ := by
  cases v <;> rfl

theorem joinVerdict_safe_iff (a b : Verdict) :
    joinVerdict a b = .safe ↔ a = .safe ∧ b = .safe := by
  cases a <;> cases b <;> decide

/-! ## 5. W4 derivation and fail-closed stub theorems -/

/-- `CURLWARNING`'s `{ __asm__(""); }` body never publishes a W4 summary,
    even with `static` internal linkage. -/
theorem curlWarning_empty_asm_derives_no_summary (il : Bool) :
    deriveStubSummary .curlWarningEmptyAsm il = none := by
  cases il <;> rfl

/-- An undeclared warning stub never publishes a W4 summary. -/
theorem undeclared_stub_derives_no_summary (il : Bool) :
    deriveStubSummary .undeclared il = none := by
  cases il <;> rfl

/-- Any inline-assembly body never publishes a W4 summary. -/
theorem other_inline_asm_derives_no_summary (il : Bool) :
    deriveStubSummary .otherInlineAsm il = none := by
  cases il <;> rfl

/-- A non-`static` (external linkage) empty body never publishes a W4 summary. -/
theorem external_linkage_empty_body_derives_no_summary :
    deriveStubSummary .emptyBodyNoAsm false = none := rfl

/-- Calling an uncontracted `CURLWARNING` (`__asm__("")`) stub stays `unknown`. -/
theorem uncontracted_curlWarning_stub_stays_unknown (il : Bool) :
    evalStubCall .uncontracted .curlWarningEmptyAsm il = .unknown := by
  cases il <;> rfl

/-- Calling an uncontracted undeclared warning stub stays `unknown`. -/
theorem uncontracted_undeclared_stub_stays_unknown (il : Bool) :
    evalStubCall .uncontracted .undeclared il = .unknown := by
  cases il <;> rfl

/-! ## 6. `typecheck-gcc.h` macro wrapper vs. direct call theorems -/

/-- A `typecheck-gcc.h` `({ ... })` macro wrapper in an admitted position stays
    `unknown` (never `safe`), even when the underlying `curl_easy_setopt` is
    contracted and the compiler would fold `__builtin_constant_p` dead. -/
theorem typecheck_wrapper_admitted_pos_stays_unknown
    (realStanding stubStanding : ContractStanding)
    (stubBody : StubBodyKind) (il dead : Bool) :
    evalCallSite .typecheckStmtExprAdmittedPos realStanding stubStanding stubBody il dead =
      .unknown := by
  cases realStanding <;> cases stubStanding <;> cases stubBody <;> cases il <;> rfl

/-- A `typecheck-gcc.h` `({ ... })` macro wrapper in an unadmitted position
    (e.g. condition operand) always stays `unknown`. -/
theorem typecheck_wrapper_unadmitted_pos_stays_unknown
    (realStanding stubStanding : ContractStanding)
    (stubBody : StubBodyKind) (il dead : Bool) :
    evalCallSite .typecheckStmtExprUnadmittedPos realStanding stubStanding stubBody il dead =
      .unknown := rfl

/-- A caller invoking `curl_easy_setopt` through the `typecheck-gcc.h` macro
    never certifies `safe`, regardless of stub shape or dead-branch folding. -/
theorem typecheck_wrapper_caller_never_safe
    (realStanding stubStanding : ContractStanding)
    (stubBody : StubBodyKind) (il dead custodyOk : Bool) :
    evalCaller .typecheckStmtExprAdmittedPos realStanding stubStanding stubBody il dead custodyOk ≠
      .safe ∧
    evalCaller .typecheckStmtExprUnadmittedPos realStanding stubStanding stubBody il dead custodyOk ≠
      .safe := by
  cases realStanding <;> cases stubStanding <;> cases stubBody <;>
    cases il <;> cases dead <;> cases custodyOk <;> decide

/-- A direct call (e.g. under `CURL_DISABLE_TYPECHECK`) to a contracted
    `curl_easy_setopt` with clean custody certifies `safe`. -/
theorem direct_contracted_call_certifies_safe
    (stubStanding : ContractStanding) (stubBody : StubBodyKind) (il dead : Bool) :
    evalCaller .directCall .contracted stubStanding stubBody il dead true = .safe := rfl

/-- A direct call to an uncontracted `curl_easy_setopt` with clean custody
    stays fail-closed `unknown`. -/
theorem direct_uncontracted_call_stays_unknown
    (stubStanding : ContractStanding) (stubBody : StubBodyKind) (il dead : Bool) :
    evalCaller .directCall .uncontracted stubStanding stubBody il dead true = .unknown := rfl

/-- Custody leak detection is preserved: a caller with `custodyOk = false`
    always reports `unsafe_` (never `safe`), even when the direct call is
    contracted. -/
theorem custody_leak_preserved
    (shape : CallSiteShape)
    (realStanding stubStanding : ContractStanding)
    (stubBody : StubBodyKind) (il dead : Bool) :
    evalCaller shape realStanding stubStanding stubBody il dead false = .unsafe_ := by
  cases shape <;> cases realStanding <;> cases stubStanding <;>
    cases stubBody <;> cases il <;> rfl

/-- No-optimistic-fallback soundness: a caller certifies `safe` **only** when
    the call site is a direct call (no `typecheck-gcc.h` wrapper), the real
    callee is contracted, and custody obligations hold. -/
theorem safe_implies_direct_contracted_and_custody_ok
    (shape : CallSiteShape)
    (realStanding stubStanding : ContractStanding)
    (stubBody : StubBodyKind) (il dead custodyOk : Bool)
    (h : evalCaller shape realStanding stubStanding stubBody il dead custodyOk = .safe) :
    shape = .directCall ∧ realStanding = .contracted ∧ custodyOk = true := by
  cases shape <;> cases realStanding <;> cases stubStanding <;>
    cases stubBody <;> cases il <;> cases custodyOk <;> simp_all [evalCaller, evalCallSite, evalStubCall, deriveStubSummary, joinVerdict, verdictRank]

end QCore.W48LibcurlTypecheckStubs
